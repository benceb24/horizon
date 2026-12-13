//! The client's side of track (`TrackBlockOutline`, `CurvedTrackInteraction`,
//! `TrackPlacement.clientTick`): the curve segment under the view (picked against each
//! segment's track box), breaking a curve by holding attack on it
//! (`create:curved_track_destroy`), the placement preview while a selection is held, and the
//! extended-curve flag (`create:place_extended_curve`, sprint held while connecting).

use std::sync::{Mutex, OnceLock};

use mod_api::text::TextStyle;
use mod_api::{
    ClientHost, Flow, Hand, HostSide, InteractionAttempt, InteractionKey, LevelRef, LivingRef, PayloadCodec,
    PayloadId, Registrar, ServerHost, SoundPlay, SoundSource, Text, ToServer, WorldDepth, WorldLine,
};

use super::block;
use super::draw;
use super::mth::{self, V3};
use super::placement::{self, LevelView, View, TRACK};
use super::shape::{self, Bezier};

/// `CurvedTrackDestroyPacket`: `x y z` of the block entity, the curve's other end and where
/// the sound plays, then `1` for a wrench.
#[derive(Debug, Clone, PayloadCodec)]
pub struct Destroy {
    pub data: String,
}

/// `PlaceExtendedCurvePacket`: the next connection maximises its turn.
#[derive(Debug, Clone, PayloadCodec)]
pub struct Extend {
    pub on: String,
}

static DESTROY: OnceLock<ToServer<Destroy>> = OnceLock::new();
static EXTEND: OnceLock<ToServer<Extend>> = OnceLock::new();

pub fn register(registrar: &mut dyn Registrar) {
    let mut payloads = registrar.payload_handlers();
    let mut view = payloads.registrar("1");
    let token = view.play_to_server_typed::<Destroy>(PayloadId("create:curved_track_destroy".into()), |packet, cx| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
        let n: Vec<i32> = packet.data.split_whitespace().filter_map(|v| v.parse().ok()).collect();
        if n.len() >= 10 {
            destroy(host, player, [n[0], n[1], n[2]], [n[3], n[4], n[5]], [n[6], n[7], n[8]], n[9] == 1);
        }
        Ok(())
    });
    let _ = DESTROY.set(token);
    let token = view.play_to_server_typed::<Extend>(PayloadId("create:place_extended_curve".into()), |_packet, cx| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        placement::set_extend(player.uuid());
        Ok(())
    });
    let _ = EXTEND.set(token);
}

/// `CurvedTrackDestroyPacket.applySettings`: the curve goes at both ends; its items drop (a
/// wrench gives them to the player), with the break sound.
fn destroy(host: &mut dyn ServerHost, player: mod_api::PlayerRef, pos: [i32; 3], target: [i32; 3], sound: [i32; 3], wrench: bool) {
    let Some(level) = player.level(&*host) else { return };
    // `AbstractBlockEntityConfigurationPacket`: within reach (Create's 20 blocks).
    if let Some(at) = player.entity().position(&*host)
        && mth::distance_sqr(at, mth::center(pos)) > 32.0 * 32.0
    {
        return;
    }
    if placement::shape_of(&*host, match level.block_state(&*host, pos) {
        Some(s) => s,
        None => return,
    })
    .is_none()
    {
        return;
    }
    let shape_before = level.block_property(&*host, pos, "shape");
    let Some(curve) = block::remove_curve(host, level, pos, target) else { return };
    // `TrackPropagator.onRailRemoved(level, pos, blockState)`.
    if let Some(shape) = shape_before {
        let here = if curve.be_positions[0] == pos { curve.clone() } else { curve.secondary() };
        crate::trains::graph::rail_removed(level.dimension_id(), pos, &shape, vec![std::sync::Arc::new(here)]);
    }
    let creative = player.is_creative(&*host).unwrap_or(false);
    let state = level.block_state(&*host, pos);
    if !creative {
        for stack in block::curve_items(&*host, &curve) {
            if wrench {
                if let Some(at) = player.entity().position(&*host) {
                    let _ = level.spawn_item(host, at[0], at[1], at[2], stack, 0);
                }
            } else {
                let at = mth::center(sound);
                let _ = level.spawn_item(host, at[0], at[1], at[2], stack, 10);
            }
        }
    }
    if let (Some(options), Some(state)) = (crate::fx::options("minecraft:block"), state) {
        for p in block::aim_points(&curve).into_iter().step_by(2) {
            crate::fx::send(host, level, &options, Some(state), p, [0.2, 0.2, 0.2], 0.0, 3);
        }
    }
    let at = mth::center(sound);
    let _ = level.play_sound(host, "minecraft:block.metal.break", at, SoundSource::Blocks, 1.0, 0.8);
}

// ---------------------------------------------------------------------------------------------
// Client.

/// Curves the client has drawn lately (`TRACKS_WITH_TURNS`): block, curves, frame seen.
static SEEN: Mutex<Vec<([i32; 3], Vec<Bezier>, u64)>> = Mutex::new(Vec::new());
static STATE: Mutex<Client> = Mutex::new(Client::new());

/// `TrackBlockOutline.BezierPointSelection`.
#[derive(Clone, Debug)]
pub struct Selection {
    pub pos: [i32; 3],
    pub target: [i32; 3],
    pub segment: i32,
    pub anchor: V3,
    pub angles: V3,
    pub direction: V3,
}

struct Client {
    tick: u64,
    selection: Option<Selection>,
    /// Attack events heard this tick and last (the held attack while aiming at a curve).
    attack: u8,
    break_pos: Option<[i32; 3]>,
    progress: f32,
    break_ticks: u32,
    timeout: u32,
    /// The preview this tick: lines and the action bar.
    preview: Vec<WorldLine>,
    animation: f32,
}

impl Client {
    const fn new() -> Client {
        Client {
            tick: 0,
            selection: None,
            attack: 0,
            break_pos: None,
            progress: 0.0,
            break_ticks: 0,
            timeout: 0,
            preview: Vec::new(),
            animation: 0.0,
        }
    }
}

/// The curve under the view, for targeting items (T2's `CurvedTrackSelectionPacket`).
pub fn selection() -> Option<Selection> {
    STATE.lock().unwrap().selection.clone()
}

/// A track block entity drew these curves this frame.
pub fn seen(pos: [i32; 3], curves: Vec<Bezier>) {
    let tick = STATE.lock().unwrap().tick;
    let mut s = SEEN.lock().unwrap();
    s.retain(|(p, _, _)| *p != pos);
    if !curves.is_empty() && s.len() < 4096 {
        s.push((pos, curves, tick));
    }
}

fn level(host: &dyn ClientHost) -> Option<LevelRef> {
    host.level(&host.dimension())
}

fn held(host: &dyn ClientHost, hand: Hand) -> Option<mod_api::ItemStack> {
    let p = host.local_player()?;
    LivingRef::new(p.entity()).hand_item(host, hand)
}

fn holds_track(host: &dyn ClientHost) -> bool {
    held(host, Hand::Main).is_some_and(|s| s.item().id(host) == TRACK)
}

fn eye(host: &dyn ClientHost) -> Option<(V3, V3)> {
    let camera = host.camera()?;
    Some((camera.position, placement::view_vector(camera.yaw, camera.pitch)))
}

/// `AABB.clip`: where the segment from `a` to `b` enters the box.
fn clip(lo: V3, hi: V3, a: V3, b: V3) -> Option<V3> {
    let d = mth::sub(b, a);
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for i in 0..3 {
        if d[i].abs() < 1e-12 {
            if a[i] < lo[i] || a[i] > hi[i] {
                return None;
            }
            continue;
        }
        let (mut u, mut v) = ((lo[i] - a[i]) / d[i], (hi[i] - a[i]) / d[i]);
        if u > v {
            std::mem::swap(&mut u, &mut v);
        }
        t0 = t0.max(u);
        t1 = t1.min(v);
        if t0 > t1 {
            return None;
        }
    }
    Some(mth::add(a, mth::scale(d, t0)))
}

/// `TRACK_ORTHO.get(SOUTH)` in blocks, and its bounds moved to centre (`segmentBounds`).
const ORTHO: (V3, V3) = ([-0.875, 0.0, 0.0], [1.875, 0.25, 1.0]);
const SEGMENT: (V3, V3) = ([-1.375, -0.125, -0.5], [1.375, 0.125, 0.5]);

fn deg(r: f64) -> f64 {
    f64::from((r * 180.0 / std::f64::consts::PI) as f32)
}

/// `TrackBlockOutline.pickCurves`.
fn pick(host: &dyn ClientHost, tick: u64) -> Option<Selection> {
    let (origin, look) = eye(host)?;
    let player = host.local_player()?;
    let _ = player;
    let range = 4.5;
    let mut max_range = match host.crosshair_target() {
        Some(mod_api::CrosshairTarget::Block { hit, .. }) => mth::distance_sqr(hit.point, origin),
        _ => f64::MAX,
    };
    let target = mth::add(origin, mth::scale(look, max_range.sqrt().min(range) + 1.0));
    let mut seen = SEEN.lock().unwrap();
    seen.retain(|(_, _, t)| tick.saturating_sub(*t) < 40);
    let mut result = None;
    for (pos, curves, _) in seen.iter() {
        for bc in curves.iter().filter(|c| c.primary) {
            let r = bc.runtime();
            let (lo, hi) = r.bounds;
            let inside = (0..3).all(|i| origin[i] >= lo[i] && origin[i] <= hi[i]);
            if !inside && clip(lo, hi, origin, target).is_none() {
                continue;
            }
            let segments = r.segments;
            let mut best = -1;
            let mut best_distance = f64::MAX;
            let mut new_max = max_range;
            let lut = &r.step_lut;
            for i in 0..lut.len().saturating_sub(2) {
                let ts = |k: usize| f64::from(lut[k] * k as f32 / segments as f32);
                let (t, t1, t2) = (ts(i), ts(i + 1), ts(i + 2));
                let v1 = bc.position(t);
                let v2 = bc.position(t2);
                let diff = mth::sub(v2, v1);
                let angles = draw::model_angles(bc.normal(t1), diff);
                let anchor = mth::add(v1, mth::scale(diff, 0.5));
                let mut lo = mth::sub(origin, anchor);
                let mut dir = mth::sub(target, origin);
                lo = mth::rotate_y(draw::rotate_x(lo, deg(-angles[0])), deg(-angles[1]));
                dir = mth::rotate_y(draw::rotate_x(dir, deg(-angles[0])), deg(-angles[1]));
                let Some(hit) = clip(SEGMENT.0, SEGMENT.1, lo, mth::add(lo, dir)) else { continue };
                let to_mid = mth::distance_sqr(hit, [0.0, 0.25, 0.0]);
                if best != -1 && best_distance < to_mid {
                    continue;
                }
                let d = mth::distance_sqr(hit, lo);
                if d > max_range {
                    continue;
                }
                best = i as i32;
                new_max = d;
                best_distance = to_mid;
                result = Some(Selection {
                    pos: *pos,
                    target: bc.key(),
                    segment: i as i32,
                    anchor,
                    angles,
                    direction: mth::normalize(diff),
                });
            }
            if best != -1 {
                max_range = new_max;
            }
        }
    }
    result
}

fn sound(host: &dyn ClientHost, id: &str, at: V3, volume: f32, pitch: f32) {
    let play = SoundPlay::at(id, SoundSource::Blocks, at).with_volume(volume).with_pitch(pitch);
    let _ = host.play_local_sound(&play, 0);
}

fn send_destroy(host: &mut dyn ClientHost, s: &Selection, wrench: bool) {
    let at = mth::containing(s.anchor);
    let n = [s.pos, s.target, at];
    let mut data: Vec<String> = n.iter().flatten().map(|v| v.to_string()).collect();
    data.push(if wrench { "1" } else { "0" }.into());
    if let Some(token) = DESTROY.get() {
        let _ = token.send(host, &Destroy { data: data.join(" ") });
    }
}

/// `level.destroyBlockProgress(player.getId(), breakPos, stage)` on this client.
fn crack(host: &mut dyn ClientHost, pos: [i32; 3], stage: i32) {
    let Some(id) = host.local_player().map(|p| p.entity().id() as i32) else { return };
    if let Some(level) = level(&*host) {
        let _ = level.set_client_break_progress(host, id, pos, stage);
    }
}

/// `resetBreakProgress`: clears the crack too.
fn reset_break_crack(host: &mut dyn ClientHost, s: &mut Client) {
    if let Some(pos) = s.break_pos {
        crack(host, pos, -1);
    }
    reset_break(s);
}

fn reset_break(s: &mut Client) {
    s.progress = 0.0;
    s.break_ticks = 0;
    s.break_pos = None;
}

pub fn client_tick(host: &mut dyn ClientHost) {
    let mut s = STATE.lock().unwrap();
    s.tick += 1;
    let tick = s.tick;
    s.selection = pick(&*host, tick);
    // `pickCurves` sets `mc.hitResult` to a miss while a curve is under the view: no outline,
    // break or use of the block behind it.
    let _ = host.set_block_pick_miss(s.selection.is_some());
    // `CurvedTrackInteraction.clientTick`: `keyAttack.isDown()`.
    let held = host.mapping("key.attack").ok().flatten().is_some_and(|m| m.down);
    let attacking = held || s.attack > 0;
    s.attack = s.attack.saturating_sub(1);
    let may_build = host.local_player().is_some_and(|p| !p.is_spectator(&*host).unwrap_or(false));
    if may_build {
        if let (true, Some(sel)) = (attacking, s.selection.clone()) {
            let creative = host.local_player().and_then(|p| p.is_creative(&*host)).unwrap_or(false);
            let lvl = level(&*host);
            let state = lvl.and_then(|l| l.block_state(&*host, sel.pos));
            let is_air = state.and_then(|st| host.block_state_string(st)).is_none_or(|s| s.starts_with("minecraft:air"));
            if s.break_pos.is_some_and(|p| p != sel.pos) {
                reset_break_crack(host, &mut s);
            }
            s.break_pos = Some(sel.pos);
            if is_air {
                reset_break_crack(host, &mut s);
            } else {
                if s.break_ticks % 4 == 0 {
                    // The iron block sound type's hit sound: (1 + 1) / 8, pitch 1 * 0.5.
                    sound(&*host, "minecraft:block.metal.hit", mth::center(mth::containing(sel.anchor)), 0.25, 0.5);
                }
                s.break_ticks += 1;
                s.timeout = 2;
                // `getDestroyProgress` for 0.8 hardness, no tool needed: 1 / 0.8 / 30.
                let step = if creative { 0.125 } else { 1.0 / 0.8 / 30.0 / 8.0 };
                s.progress += step;
                crack(host, sel.pos, (s.progress * 10.0) as i32 - 1);
                if s.progress >= 1.0 {
                    send_destroy(host, &sel, false);
                    reset_break_crack(host, &mut s);
                }
            }
        } else if s.timeout != 0 {
            s.timeout -= 1;
            if s.timeout == 0 {
                reset_break_crack(host, &mut s);
            }
        }
    }
    preview(host, &mut s);
}

/// `TrackPlacement.clientTick`: while the held track has a selection, the connection to the
/// block under the crosshair is drawn and its verdict shown.
fn preview(host: &mut dyn ClientHost, s: &mut Client) {
    s.preview.clear();
    let Some(stack) = held(&*host, Hand::Main).filter(|st| st.item().id(&*host) == TRACK) else { return };
    let Some(from) = placement::From::of_stack(&stack) else { return };
    let Some(mod_api::CrosshairTarget::Block { pos, hit, .. }) = host.crosshair_target() else { return };
    let Some(lvl) = level(&*host) else { return };
    let Some((_, look)) = eye(&*host) else { return };
    let mut pos = [pos.x, pos.y, pos.z];
    let player = host.local_player();
    let creative = player.and_then(|p| p.is_creative(&*host)).unwrap_or(false);
    let sprint = host.is_key_down("key.keyboard.left.control");
    let girder = held(&*host, Hand::Off).is_some_and(|st| st.item().id(&*host) == placement::GIRDER);
    let info = {
        let view = LevelView { host: &*host, level: lvl };
        let shape2 = match view.shape(pos) {
            Some(sh) => sh,
            None => {
                if !view.replaceable(pos) {
                    pos = mth::ipos_add(pos, hit.face);
                }
                let yaw = host.camera().map_or(0.0, |c| c.yaw);
                placement::shape_by_look(look, yaw)
            }
        };
        let stock = placement::Stock {
            creative,
            tracks: count(&*host, TRACK),
            pavement: i32::MAX,
        };
        placement::try_connect(&view, look, pos, shape2, &from, girder, sprint, stock, None)
    };
    // The action bar.
    let (key, color) = if info.valid {
        ("valid_connection", 0x55FF55)
    } else if let Some(m) = info.message {
        (m, if m == "second_point" { 0xFFFFFF } else { 0xFF5555 })
    } else {
        ("", 0)
    };
    if !key.is_empty() {
        let mut style = TextStyle::default();
        style.color = Some(format!("#{color:06X}"));
        let _ = host.show_action_bar(Text::translate(format!("create.track.{key}"), Vec::new()).with_style(style));
    }
    // `animation.chase(valid, 0.25, EXP)`.
    let target = if info.valid { 1.0 } else { 0.0 };
    s.animation += (target - s.animation) * 0.25;
    let a = s.animation;
    let color = mix(15359019, 9817409, a);
    let up = [0.0, 0.25, 0.0];
    let (e1, e2) = if info.valid { (info.end1_extent, info.end2_extent) } else { (0, 0) };
    let mut ends = Vec::new();
    for first in [true, false] {
        let (v, axis, normal, ext) = if first {
            (info.end1, info.axis1, info.normal1, e1 - if info.curve.is_none() && e1 > 0 { 2 } else { 0 })
        } else {
            (info.end2, info.axis2, info.normal2, e2)
        };
        if mth::length(axis) == 0.0 {
            continue;
        }
        let a1 = mth::normalize(axis);
        let n1 = mth::scale(mth::cross(normal, a1), 0.9375);
        let o1 = mth::scale(a1, 0.125);
        let ex = mth::scale(a1, f64::from(ext) * mth::length(axis));
        for side in [n1, mth::scale(n1, -1.0)] {
            let base = mth::add(mth::add(v, side), up);
            ends.push(WorldLine::new(mth::sub(base, o1), mth::add(base, ex), color, 3.0, WorldDepth::Tested));
        }
    }
    s.preview.extend(ends);
    if let Some(bc) = &info.curve {
        let r = bc.runtime();
        let seg = r.segments;
        let sc = a * 7.0 / 8.0 + 0.125;
        let lw = 1.5 + a * 1.5;
        let (st1, st2) = (bc.starts[0], bc.starts[1]);
        let f1 = mth::add(st1, mth::scale(bc.axes[0], r.handle_length));
        let f2 = mth::add(st2, mth::scale(bc.axes[1], r.handle_length));
        let mut prev: Option<(V3, V3)> = None;
        for i in 0..=seg {
            let t = i as f32 / seg as f32;
            let result = mth::bezier(st1, st2, f1, f2, t);
            let deriv = mth::normalize(mth::bezier_derivative(st1, st2, f1, f2, t));
            let normal = mth::scale(mth::cross(bc.normal(f64::from(t)), deriv), 0.9375);
            let rail1 = mth::add(mth::add(result, normal), up);
            let rail2 = mth::add(mth::sub(result, normal), up);
            if let Some((p1, p2)) = prev {
                for (from, to) in [(p1, rail1), (p2, rail2)] {
                    let mid = mth::scale(mth::add(to, from), 0.5);
                    s.preview.push(WorldLine::new(
                        mth::lerp(sc, mid, from),
                        mth::lerp(sc, mid, to),
                        color,
                        lw,
                        WorldDepth::Tested,
                    ));
                }
            }
            prev = Some((rail1, rail2));
        }
    }
    let _ = shape::ANDESITE;
}

/// Tracks in the local player's inventory.
fn count(host: &dyn ClientHost, id: &str) -> i32 {
    let Some(p) = host.local_player() else { return 0 };
    p.inventory(host)
        .unwrap_or_default()
        .into_iter()
        .filter(|s| s.item().id(host) == id)
        .map(|s| s.count() as i32)
        .sum()
}

/// `Color.mixColors(a, b, t)` as an opaque ARGB colour.
fn mix(a: u32, b: u32, t: f32) -> u32 {
    let ch = |c: u32, s: u32| ((c >> s) & 0xFF) as f32;
    let m = |s: u32| ((ch(a, s) + (ch(b, s) - ch(a, s)) * t) as u32 & 0xFF) << s;
    0xFF00_0000 | m(16) | m(8) | m(0)
}

pub fn world_draw(host: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
    let s = STATE.lock().unwrap();
    let mut lines = s.preview.clone();
    // `drawCurveSelection`.
    if let Some(sel) = &s.selection {
        let holding = holds_track(host);
        let color = if holding { 0x66FF_4020 } else { 0x6600_0000 };
        let (lo, hi) = ORTHO;
        let place = |p: V3| {
            let q = mth::sub(p, [0.5, 0.125, 0.5]);
            let q = draw::rotate_x(q, deg(sel.angles[0]));
            let q = mth::rotate_y(q, deg(sel.angles[1]));
            mth::add(mth::add(sel.anchor, [0.0, 0.125, 0.0]), q)
        };
        let c = |i: usize| {
            place([
                if i & 1 == 0 { lo[0] } else { hi[0] },
                if i & 2 == 0 { lo[1] } else { hi[1] },
                if i & 4 == 0 { lo[2] } else { hi[2] },
            ])
        };
        for a in 0..8usize {
            for bit in [1usize, 2, 4] {
                if a & bit == 0 {
                    lines.push(WorldLine::new(c(a), c(a | bit), color, 2.0, WorldDepth::Tested));
                }
            }
        }
    }
    if !lines.is_empty() {
        let _ = event.draw.lines(&lines);
    }
}

/// `CurvedTrackInteraction.onClickInput`: with a curve under the view, attacks break it (not
/// the block behind) and a use with track says it can't start there.
pub fn interaction_key(host: &mut dyn ClientHost, event: &mut mod_api::InteractionKeyMappingTriggeredEvent) -> Flow {
    let mut s = STATE.lock().unwrap();
    let Some(sel) = s.selection.clone() else { return Flow::Continue };
    match event.key {
        InteractionKey::Attack => {
            s.attack = 2;
            if event.attempt == InteractionAttempt::Press && s.break_ticks == 0 {
                s.timeout = 2;
            }
            Flow::Cancel
        }
        InteractionKey::Use => {
            if event.hand != Hand::Main {
                return Flow::Continue;
            }
            if holds_track(&*host) {
                let mut style = TextStyle::default();
                style.color = Some("#FF5555".into());
                let _ = host.show_action_bar(Text::translate("create.track.turn_start".to_string(), Vec::new()).with_style(style));
                return Flow::Cancel;
            }
            let wrench = held(&*host, Hand::Main).is_some_and(|st| st.item().id(&*host) == "create:wrench");
            let sneaking = host.local_player().and_then(|p| p.entity().is_shift_key_down(&*host)).unwrap_or(false);
            if wrench && sneaking {
                send_destroy(host, &sel, true);
                reset_break_crack(host, &mut s);
                return Flow::Cancel;
            }
            Flow::Continue
        }
        _ => Flow::Continue,
    }
}

/// The client's half of a track item's use: sprint sends the extended-curve flag first.
pub fn use_item_on_block(host: HostSide, event: &mut mod_api::UseItemOnBlockEvent<'_>) -> Flow {
    let HostSide::Client(host) = host else { return Flow::Continue };
    let Some(stack) = event.click.stack else { return Flow::Continue };
    if stack.item().id(&*host) != TRACK || placement::From::of_stack(stack).is_none() {
        return Flow::Continue;
    }
    if host.is_key_down("key.keyboard.left.control")
        && let Some(token) = EXTEND.get()
    {
        let _ = token.send(host, &Extend { on: "1".into() });
    }
    Flow::Continue
}
