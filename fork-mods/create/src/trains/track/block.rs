//! The track block and its block entity (`TrackBlock`, `TrackBlockEntity`, `FakeTrackBlock`):
//! placement by look, the "nothing on top of track" rule, the curves a track block holds
//! (`Connections`, keyed by the other end) and their removal with the block.
//!
//! A track block gets a block entity only with `turn=true` (Create's `HAS_BE`). Curves are
//! stored at both ends; the primary one is drawn. Removing a track removes the curve's other end
//! on the next level tick (the removal hooks may not change the world) and drops the curve's
//! tracks (none for a creative player).

use std::sync::Mutex;

use mod_api::{
    BlockEntityPart, BlockPart, BlockUpdateFlags, ClientHost, Compound, Host, HostBlockStates, ItemStack, LevelHost,
    LevelRef, LevelSide, ServerHost,
};

use super::mth::{self, V3};
use super::placement::{self, TRACK};
use super::shape::{self, Bezier, Shape};

pub const FAKE_TRACK: &str = "create:fake_track";

/// A property of a track state, from its string (some level hosts lack `state_property`:
/// ENGINE_REQUESTS R1-1).
fn prop(level: &dyn LevelHost, state: mod_api::BlockState, key: &str) -> Option<String> {
    let full = level.state_string(state)?;
    let (name, props) = full.split_once('[')?;
    if name != TRACK {
        return None;
    }
    let want = format!("{key}=");
    props.trim_end_matches(']').split(',').find_map(|kv| kv.strip_prefix(want.as_str())).map(str::to_owned)
}

/// The track shape of a state, read through a level host.
pub fn shape_in(level: &dyn LevelHost, pos: [i32; 3]) -> Option<Shape> {
    let state = level.block_state(pos)?;
    Shape::parse(&prop(level, state, "shape")?)
}

pub struct TrackBlock;

#[mod_api::horizon_part]
impl BlockPart for TrackBlock {
    /// `getStateForPlacement` without its step check, which needs sturdy faces the level host
    /// can't tell; [`placement::TrackItem::on_block_placed_by`] makes the slope.
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut mod_api::StateForPlacementEvent<'_>,
    ) -> Option<Option<mod_api::BlockState>> {
        let c = event.context;
        let look = placement::view_vector(c.yaw, c.pitch);
        let shape = placement::shape_by_look(look, c.yaw);
        let state = level.state_with_property(event.state, "shape", shape.id())?;
        let state = level.state_with_property(state, "turn", "false").unwrap_or(state);
        crate::placement::with_water(level, event, Some(Some(state)))
    }

    /// `canSurvive`: not on top of another track.
    fn can_survive(&self, level: &dyn LevelHost, event: &mut mod_api::CanSurviveEvent) -> Option<bool> {
        let p = event.pos;
        Some(shape_in(level, [p.x, p.y - 1, p.z]).is_none())
    }

    /// A creative player's break drops no curve tracks (`cancelDrops`).
    fn on_destroyed_by_player(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::OnDestroyedByPlayerEvent<'_>,
    ) -> Option<bool> {
        let creative = host.player(event.player).and_then(|p| p.is_creative(&*host)).unwrap_or(false);
        if creative {
            NO_DROPS.lock().unwrap().push(event.pos);
        }
        None
    }
}

/// Positions broken by a creative player this tick.
static NO_DROPS: Mutex<Vec<[i32; 3]>> = Mutex::new(Vec::new());

/// A removed track's curves whose other ends still hold them, with the ticks left to find them.
struct Removed {
    pos: [i32; 3],
    curves: Vec<Bezier>,
    ticks: u8,
    /// Drop each curve's items where it was (not for a creative player's break).
    drops: bool,
}

static REMOVED: Mutex<Vec<Removed>> = Mutex::new(Vec::new());

/// A track holding `curves` went without its block entity's side effects (`/setblock`, `/fill`
/// skip `preRemoveSideEffects` on 26.3, while Create's `onRemove` always runs
/// `removeInboundConnections(true)`): its curves' other ends let go on the next level tick, as
/// for a broken track. Nothing happens for a position already pending or ends that let go.
pub fn removed_without_side_effects(pos: [i32; 3], curves: Vec<Bezier>) {
    if curves.is_empty() {
        return;
    }
    let mut r = REMOVED.lock().unwrap();
    if r.iter().any(|x| x.pos == pos) {
        return;
    }
    r.push(Removed { pos, curves, ticks: 4, drops: true });
}

pub struct TrackEntity;

#[mod_api::horizon_part]
impl BlockPart for TrackEntity {}

#[mod_api::horizon_part]
impl BlockEntityPart for TrackEntity {
    fn stateful_block_entity(&self, _: &dyn Host, event: &mut mod_api::StatefulBlockEntityEvent<'_>) {
        if event.block == TRACK {
            event.stateful = true;
        }
    }

    /// A block entity only with `turn=true` (`HAS_BE`).
    fn block_entity(&self, level: LevelSide, event: &mut mod_api::BlockEntityEvent<'_>) -> Option<Compound> {
        if event.block != TRACK {
            return None;
        }
        let host: &dyn LevelHost = match level {
            LevelSide::Server(h) | LevelSide::Client(h) => h,
        };
        (prop(host, event.state, "turn").as_deref() == Some("true")).then(Compound::new)
    }

    fn block_entity_update_tag(&self, event: &mut mod_api::BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        Some(event.entity.nbt.clone())
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut mod_api::BlockEntitySubmitEvent<'_>) {
        let curves = shape::connections(&event.entity.nbt, event.pos);
        for c in &curves {
            super::draw::curve(host, c, event.draw);
        }
        super::outline::seen(event.pos, curves);
    }

    /// Create's `INFINITE_EXTENT_AABB`, narrowed to the curves.
    fn block_entity_render_bounding_box(
        &self,
        _: &dyn ClientHost,
        event: &mut mod_api::BlockEntityRenderBoundingBoxEvent<'_>,
    ) {
        let curves = shape::connections(&event.entity.nbt, event.pos);
        if curves.is_empty() {
            return;
        }
        let o = mth::corner(event.pos);
        let mut b = [0.0f64, 0.0, 0.0, 1.0, 1.0, 1.0];
        for c in &curves {
            let r = c.runtime();
            for p in [c.starts[0], c.starts[1], mth::add(c.starts[0], mth::scale(c.axes[0], r.handle_length)), mth::add(c.starts[1], mth::scale(c.axes[1], r.handle_length))] {
                let q = mth::sub(p, o);
                for i in 0..3 {
                    b[i] = b[i].min(q[i] - 2.0);
                    b[i + 3] = b[i + 3].max(q[i] + 2.0);
                }
            }
        }
        for (dst, src) in event.bounds.iter_mut().zip(b) {
            *dst = src as f32;
        }
    }

    fn block_entity_view_distance(&self, _: &dyn ClientHost, event: &mut mod_api::BlockEntityViewDistanceEvent<'_>) {
        if event.block == TRACK {
            event.distance = event.distance.max(192.0);
        }
    }

    /// `removeInboundConnections(true)`: the curve's tracks drop here; its other ends let go
    /// on the next level tick.
    fn pre_remove_side_effects(
        &self,
        level: &mut dyn mod_api::LevelRandomHost,
        event: &mut mod_api::PreRemoveSideEffectsEvent<'_>,
    ) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let curves = shape::connections(&event.entity.nbt, pos);
        if curves.is_empty() {
            return;
        }
        let creative = {
            let mut n = NO_DROPS.lock().unwrap();
            let had = n.contains(&pos);
            n.retain(|p| *p != pos);
            had
        };
        let _ = level;
        REMOVED.lock().unwrap().push(Removed { pos, curves, ticks: 4, drops: !creative });
    }
}

/// `BezierConnection.spawnItems`'s stacks: its tracks, and girders when it has them.
pub fn curve_items(host: &dyn Host, c: &Bezier) -> Vec<ItemStack> {
    let mut out = Vec::new();
    let mut add = |id: &str, n: i32| {
        let mut left = n;
        while left > 0 {
            let k = left.min(64);
            if let Some(s) = crate::processing::items::stack_of(host, id, k as u32) {
                out.push(s);
            }
            left -= k;
        }
    };
    add(TRACK, c.track_cost());
    if c.girder {
        add(placement::GIRDER, c.girder_cost());
    }
    out
}

/// The level tick's share: the other ends of removed curves let go.
pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef) {
    NO_DROPS.lock().unwrap().clear();
    let pending: Vec<Removed> = std::mem::take(&mut *REMOVED.lock().unwrap());
    let mut keep = Vec::new();
    for mut r in pending {
        // A track there again (replaced by the same block) keeps its curves.
        if shape_at(host, level, r.pos).is_some() && has_entity(host, level, r.pos) {
            continue;
        }
        let mut left = Vec::new();
        for c in r.curves {
            let other = c.key();
            if holds(host, level, other, r.pos) {
                remove_connection(host, level, other, r.pos);
                if r.drops {
                    let at = mth::center(r.pos);
                    for stack in curve_items(&*host, &c) {
                        let _ = level.spawn_item(host, at[0], at[1], at[2], stack, 10);
                    }
                }
                fake_tracks(host, level, &if c.primary { c.clone() } else { c.secondary() }, true);
            } else {
                left.push(c);
            }
        }
        r.ticks = r.ticks.saturating_sub(1);
        if !left.is_empty() && r.ticks > 0 {
            r.curves = left;
            keep.push(r);
        }
    }
    REMOVED.lock().unwrap().extend(keep);
}

fn shape_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<Shape> {
    placement::shape_of(host, level.block_state(host, pos)?)
}

fn has_entity(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    host.block_entity(level, pos).is_some()
}

fn data(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Compound {
    host.block_entity(level, pos).and_then(|e| e.data(host)).unwrap_or_default()
}

/// The track at `pos` holds a curve to `to`.
pub fn holds(host: &dyn Host, level: LevelRef, pos: [i32; 3], to: [i32; 3]) -> bool {
    shape::connections(&data(host, level, pos), pos).iter().any(|c| c.key() == to)
}

fn set_turn(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], turn: bool) {
    let Some(state) = level.block_state(&*host, pos) else { return };
    let Some(full) = host.block_state_string(state) else { return };
    if !full.starts_with(TRACK) {
        return;
    }
    let want = format!("turn={turn}");
    if full.contains(&want) {
        return;
    }
    let next = full.replace(&format!("turn={}", !turn), &want);
    if let Some(s) = host.block_state_id(&next) {
        let _ = level.set_block(host, pos, s, BlockUpdateFlags::CLIENTS);
    }
}

fn write(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], curves: &[Bezier]) {
    let mut patch = Compound::new();
    shape::write_connections(&mut patch, pos, curves);
    if let Some(e) = host.block_entity(level, pos) {
        let _ = e.merge_data(host, patch);
    }
}

/// `TrackBlockEntity.addConnection`: the curve joins the track at its first block (which gets a
/// block entity), with the fake tracks along a primary curve.
pub fn add_connection(host: &mut dyn ServerHost, level: LevelRef, curve: Bezier) {
    let pos = curve.be_positions[0];
    set_turn(host, level, pos, true);
    let mut curves = shape::connections(&data(&*host, level, pos), pos);
    match curves.iter().position(|c| c.key() == curve.key()) {
        Some(i) => curves[i] = curve.clone(),
        None => curves.push(curve.clone()),
    }
    write(host, level, pos, &curves);
    if curve.primary {
        fake_tracks(host, level, &curve, false);
    }
    // `addConnection` schedules the block's tick: `TrackPropagator.onRailAdded`.
    crate::trains::graph::schedule(level.dimension_id(), pos);
}

/// `TrackBlockEntity.removeConnection`: the curve to `to` leaves the track at `pos`; with none
/// left the block drops its block entity (`HAS_BE` false).
pub fn remove_connection(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], to: [i32; 3]) -> Option<Bezier> {
    let mut curves = shape::connections(&data(&*host, level, pos), pos);
    let i = curves.iter().position(|c| c.key() == to)?;
    let gone = curves.remove(i);
    write(host, level, pos, &curves);
    if curves.is_empty() {
        set_turn(host, level, pos, false);
    }
    Some(gone)
}

/// Removes the curve between `a` and `b` at both ends; the removed curve's primary half.
pub fn remove_curve(host: &mut dyn ServerHost, level: LevelRef, a: [i32; 3], b: [i32; 3]) -> Option<Bezier> {
    let first = remove_connection(host, level, a, b);
    let second = remove_connection(host, level, b, a);
    let primary = match (&first, &second) {
        (Some(f), _) if f.primary => f.clone(),
        (_, Some(s)) if s.primary => s.clone(),
        (Some(f), _) => f.secondary(),
        (None, Some(s)) => s.secondary(),
        (None, None) => return None,
    };
    fake_tracks(host, level, &primary, true);
    Some(primary)
}

/// `manageFakeTracksAlong`: fake tracks in the free blocks under a primary curve (placed once;
/// Create keeps them alive with a timer instead).
pub fn fake_tracks(host: &mut dyn ServerHost, level: LevelRef, curve: &Bezier, remove: bool) {
    let Some(fake) = host.block_state_id(FAKE_TRACK) else { return };
    let air = host.block_state_id("minecraft:air");
    let origin = curve.be_positions[0];
    for ((x, z), y) in curve.rasterise() {
        let at = [origin[0] + x, origin[1] + y.floor() as i32, origin[2] + z];
        let Some(state) = level.block_state(&*host, at) else { continue };
        let present = state == fake;
        if remove {
            if present && let Some(air) = air {
                let _ = level.set_block(host, at, air, BlockUpdateFlags::CLIENTS);
            }
            continue;
        }
        if !present && host.block_states().replaceable(state) == Some(true) && host.block_state_string(state).is_some_and(|s| s.starts_with("minecraft:air") || s.starts_with("minecraft:cave_air")) {
            let _ = level.set_block(host, at, fake, BlockUpdateFlags::CLIENTS);
        }
    }
}

/// The curve between the track at `pos` and `to`, as stored at `pos`.
pub fn curve_between(host: &dyn Host, level: LevelRef, pos: [i32; 3], to: [i32; 3]) -> Option<Bezier> {
    shape::connections(&data(host, level, pos), pos).into_iter().find(|c| c.key() == to)
}

/// Every primary curve's points, to aim at (`V3` relative to nothing: absolute).
pub fn aim_points(c: &Bezier) -> Vec<V3> {
    let o = mth::corner(c.be_positions[0]);
    c.segments().into_iter().map(|s| mth::add(o, s.position)).collect()
}
