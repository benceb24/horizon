//! The client's side of super glue (`SuperGlueSelectionHandler`). While a player holds super
//! glue in the main hand, every glued area near them is outlined (`PASSIVE`, the one the view
//! reaches `HIGHLIGHT`). A use on a block picks the first corner; the box from it to the block
//! under the crosshair is outlined with the blocks it would join, and the action bar says
//! whether a use there confirms it. A use on a block those reach confirms: the client sends
//! the corners (`create:glue_in_area`) and the server applies them. Sneak-using discards the
//! selection; punching an outlined area removes it (`create:glue_removed`). The server sends
//! each level's areas to its players (`create:glue_boxes`) when they change and every two
//! seconds.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use mod_api::{
    ClientHost, Hand, InteractionKey, LevelRef, LivingRef, PayloadCodec, PayloadId, Registrar,
    ServerHost, SoundPlay, SoundSource, Text, ToClient, ToServer, WorldDepth,
    WorldDrawContext, WorldLine,
};

use mod_api::text::TextStyle;

use super::glue::{self, Glue};

#[derive(Debug, Clone, PayloadCodec)]
pub struct Boxes {
    pub dimension: String,
    /// `lo hi` per area, `;` between areas.
    pub boxes: String,
}

/// `SuperGlueSelectionPacket`.
#[derive(Debug, Clone, PayloadCodec)]
pub struct Selection {
    /// `x y z x y z`: from, to.
    pub corners: String,
}

/// `SuperGlueRemovalPacket`: the area by its corners, and where the sound plays.
#[derive(Debug, Clone, PayloadCodec)]
pub struct Removal {
    /// `x y z` three times: lo, hi, sound.
    pub corners: String,
}

static SEND: OnceLock<ToClient<Boxes>> = OnceLock::new();
static SELECT: OnceLock<ToServer<Selection>> = OnceLock::new();
static REMOVE: OnceLock<ToServer<Removal>> = OnceLock::new();
static DIRTY: AtomicBool = AtomicBool::new(true);
/// The client's copy of the areas: its level and areas.
static SEEN: Mutex<(String, Vec<Glue>)> = Mutex::new((String::new(), Vec::new()));
static STATE: Mutex<Selector> = Mutex::new(Selector::new());

/// `SuperGlueSelectionHandler.PASSIVE`, `HIGHLIGHT`, `FAIL`, and the colour of a cluster just
/// glued.
const PASSIVE: u32 = 0xFF4D_9162;
const HIGHLIGHT: u32 = 0xFF68_C586;
const FAIL: u32 = 0xFFC5_B548;
const CONFIRMED: u32 = 0xFFB5_F2C6;
/// `player.getBoundingBox().inflate(32, 16, 32)`: the areas the handler looks at.
const SCAN: [f64; 3] = [32.0, 16.0, 32.0];

/// `SuperGlueSelectionHandler`'s fields.
struct Selector {
    first: Option<[i32; 3]>,
    hovered: Option<[i32; 3]>,
    cluster: Option<HashSet<[i32; 3]>>,
    /// The area the view reaches (`selected`), and the block where the ray met it.
    selected: Option<(Glue, [i32; 3])>,
    /// Ticks the confirmed cluster stays highlighted (`clusterCooldown`).
    cooldown: u32,
    /// The box outlined this tick and whether it is good (`bbOutlineSlot`).
    selection: Option<(Glue, bool)>,
    /// The cluster last outlined (`clusterOutlineSlot`), and whether it is the confirmed one.
    shown: Option<(HashSet<[i32; 3]>, bool)>,
}

impl Selector {
    const fn new() -> Selector {
        Selector {
            first: None,
            hovered: None,
            cluster: None,
            selected: None,
            cooldown: 0,
            selection: None,
            shown: None,
        }
    }
}

pub fn register(registrar: &mut dyn Registrar) {
    let mut payloads = registrar.payload_handlers();
    let mut view = payloads.registrar("1");
    let token = view.play_to_client_typed::<Boxes>(
        PayloadId("create:glue_boxes".into()),
        |packet, _cx| {
            *SEEN.lock().unwrap() = (packet.dimension.clone(), parse(&packet.boxes));
            Ok(())
        },
    );
    let _ = SEND.set(token);
    let token = view.play_to_server_typed::<Selection>(
        PayloadId("create:glue_in_area".into()),
        |packet, cx| {
            let player = cx.player().map_err(|e| format!("{e:?}"))?;
            let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
            let [from, to, _] = ints(&packet.corners);
            crate::GLUE.select(host, player, from, to);
            Ok(())
        },
    );
    let _ = SELECT.set(token);
    let token = view.play_to_server_typed::<Removal>(
        PayloadId("create:glue_removed".into()),
        |packet, cx| {
            let player = cx.player().map_err(|e| format!("{e:?}"))?;
            let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
            let [lo, hi, sound] = ints(&packet.corners);
            crate::GLUE.remove_by(host, player, Glue::new(lo, hi), sound);
            Ok(())
        },
    );
    let _ = REMOVE.set(token);
}

/// Up to three positions from `x y z ...` (missing ones are zero).
fn ints(s: &str) -> [[i32; 3]; 3] {
    let n: Vec<i32> = s.split_whitespace().filter_map(|v| v.parse().ok()).collect();
    let at = |i: usize| n.get(i).copied().unwrap_or(0);
    [0, 1, 2].map(|k| [at(3 * k), at(3 * k + 1), at(3 * k + 2)])
}

fn text(ps: &[[i32; 3]]) -> String {
    ps.iter().flatten().map(|v| v.to_string()).collect::<Vec<_>>().join(" ")
}

pub fn changed() {
    DIRTY.store(true, Ordering::Relaxed);
}

fn parse(s: &str) -> Vec<Glue> {
    s.split(';')
        .filter_map(|b| {
            let n: Vec<i32> = b.split_whitespace().filter_map(|v| v.parse().ok()).collect();
            (n.len() == 6).then(|| Glue::new([n[0], n[1], n[2]], [n[3], n[4], n[5]]))
        })
        .collect()
}

/// Sends the level's areas to its players when they changed, else every 40 ticks.
pub fn tick(host: &mut dyn ServerHost, level: LevelRef, glues: &super::glue::Glues) {
    let time = level.game_time(&*host).unwrap_or(0);
    if !DIRTY.load(Ordering::Relaxed) && time % 40 != 0 {
        return;
    }
    let Some(token) = SEND.get() else { return };
    let players = level.online_players(&*host).unwrap_or_default();
    let packet = Boxes {
        dimension: level.dimension_id().to_owned(),
        boxes: glues.encoded(&*host, level.dimension_id()),
    };
    for p in players {
        let _ = token.send(host, p, &packet);
    }
    if level.dimension_id() == "minecraft:overworld" {
        DIRTY.store(false, Ordering::Relaxed);
    }
}

/// `isGlue(player.getMainHandItem())`: only the main hand selects.
fn holds_glue(host: &dyn ClientHost) -> bool {
    let Some(player) = host.local_player() else {
        return false;
    };
    LivingRef::new(player.entity())
        .hand_item(host, Hand::Main)
        .is_some_and(|s| s.item().id(host) == glue::ITEM)
}

fn sneaking(host: &dyn ClientHost) -> bool {
    host.local_player()
        .and_then(|p| p.entity().is_shift_key_down(host))
        .unwrap_or(false)
}

/// `CreateLang.translate("super_glue.<key>").color(color).sendStatus(player)`.
fn status(host: &mut dyn ClientHost, key: &str, color: Option<u32>) {
    let mut text = Text::translate(format!("create.super_glue.{key}"), Vec::new());
    if let Some(c) = color {
        let mut style = TextStyle::default();
        style.color = Some(format!("#{:06X}", c & 0xFF_FFFF));
        text = text.with_style(style);
    }
    let _ = host.show_action_bar(text);
}

fn sound(host: &dyn ClientHost, id: &str, at: [i32; 3], volume: f32, pitch: f32) {
    let at = [at[0] as f64 + 0.5, at[1] as f64 + 0.5, at[2] as f64 + 0.5];
    let play = SoundPlay::at(id, SoundSource::Blocks, at)
        .with_volume(volume)
        .with_pitch(pitch);
    let _ = host.play_local_sound(&play, 0);
}

fn level(host: &dyn ClientHost) -> Option<LevelRef> {
    host.level(&host.dimension())
}

fn areas(host: &dyn ClientHost) -> Vec<Glue> {
    let (dim, areas) = SEEN.lock().unwrap().clone();
    if dim == host.dimension() { areas } else { Vec::new() }
}

/// The view's direction from yaw and pitch (`Entity.calculateViewVector`).
fn view_vector(yaw: f32, pitch: f32) -> [f64; 3] {
    let (y, p) = ((yaw as f64).to_radians(), (pitch as f64).to_radians());
    [-y.sin() * p.cos(), -p.sin(), y.cos() * p.cos()]
}

fn discard(host: &mut dyn ClientHost, s: &mut Selector) {
    s.cluster = None;
    s.first = None;
    s.cooldown = 0;
    status(host, "abort", None);
}

/// `SuperGlueSelectionHandler.tick`, once a client tick.
pub fn client_tick(host: &mut dyn ClientHost) {
    let mut s = STATE.lock().unwrap();
    s.selection = None;
    if !holds_glue(&*host) {
        if s.first.is_some() {
            discard(host, &mut s);
        }
        s.selected = None;
        s.shown = None;
        return;
    }
    if s.cooldown > 0 {
        if s.cooldown == 25 {
            let _ = host.show_action_bar(Text::literal(""));
        }
        s.cooldown -= 1;
    }
    // The confirmed cluster stays while the cooldown runs (`Outliner.keep`); the hovered one
    // is shown again each tick.
    if s.cooldown == 0 || s.shown.as_ref().is_some_and(|(_, confirmed)| !*confirmed) {
        s.shown = None;
    }
    s.selected = None;
    let areas = areas(&*host);
    if s.first.is_none()
        && let Some(camera) = host.camera()
    {
        // `RaycastHelper.getTraceTarget`: the reach and one more block.
        let range = 5.0 + 1.0;
        let eye = camera.position;
        let dir = view_vector(camera.yaw, camera.pitch);
        let mut best = f64::MAX;
        for g in &areas {
            let lo = g.lo.map(f64::from);
            let hi = g.hi.map(|v| v as f64 + 1.0);
            if let Some(t) = glue::enter_aabb(eye, dir, lo, hi)
                && t <= range
                && t <= best
            {
                let hit = [0, 1, 2].map(|i| (eye[i] + dir[i] * t).floor() as i32);
                s.selected = Some((*g, hit));
                best = t;
            }
        }
    }
    let hovered = match host.crosshair_target() {
        Some(mod_api::CrosshairTarget::Block { pos, .. }) => Some([pos.x, pos.y, pos.z]),
        _ => None,
    };
    let Some(hovered) = hovered else {
        s.hovered = None;
        return;
    };
    if let Some(first) = s.first
        && !glue::closer_than(first, hovered, glue::MAX_SPAN)
    {
        status(host, "too_far", Some(FAIL));
        return;
    }
    let cancel = sneaking(&*host);
    if cancel && s.first.is_none() {
        return;
    }
    if s.hovered != Some(hovered) {
        s.hovered = Some(hovered);
        s.cluster = match (s.first, level(&*host)) {
            (Some(first), Some(level)) => {
                glue::search_group(&*host, level, first, hovered, Some(&areas))
            }
            _ => None,
        };
    }
    let Some(cluster) = s.cluster.clone() else {
        return;
    };
    let can_reach = cluster.contains(&hovered);
    let (color, key) = if !can_reach {
        (FAIL, "cannot_reach")
    } else if cancel {
        (FAIL, "click_to_discard")
    } else {
        (HIGHLIGHT, "click_to_confirm")
    };
    status(host, key, Some(color));
    if let Some(first) = s.first {
        s.selection = Some((Glue::new(first, hovered), can_reach && !cancel));
    }
    s.shown = Some((cluster, false));
}

/// `SuperGlueSelectionHandler.onMouseInput`: true when the click was the glue's (the hook
/// cancels it, so the server never sees it).
pub fn mouse_input(host: &mut dyn ClientHost, key: InteractionKey, hand: Hand) -> bool {
    if !holds_glue(&*host) {
        return false;
    }
    let mut s = STATE.lock().unwrap();
    if key == InteractionKey::Attack {
        // `SuperGlueItem.canAttackBlock` is false: no block is ever dug with glue in hand.
        let on_block = matches!(host.crosshair_target(), Some(mod_api::CrosshairTarget::Block { .. }));
        let Some((g, at)) = s.selected.take() else {
            return on_block;
        };
        if let Some(token) = REMOVE.get() {
            let packet = Removal { corners: text(&[g.lo, g.hi, at]) };
            let _ = token.send(host, &packet);
        }
        // The client's copy drops it now; the server's next list confirms.
        SEEN.lock().unwrap().1.retain(|a| *a != g);
        s.cooldown = 0;
        return true;
    }
    if key != InteractionKey::Use {
        return false;
    }
    if hand != Hand::Main {
        // The main hand's click already ended (or the glue didn't take it).
        return false;
    }
    if sneaking(&*host) {
        if s.first.is_some() {
            discard(host, &mut s);
            return true;
        }
        return false;
    }
    let Some(hovered) = s.hovered else {
        return false;
    };
    // A chassis' glueable face takes the glue as slime (`AbstractChassisBlock.useItemOn`).
    if let Some(mod_api::CrosshairTarget::Block { hit, .. }) = host.crosshair_target()
        && let Some(level) = level(&*host)
        && let Some(face) = crate::kinetics::geometry::Dir::from_offset(hit.face)
    {
        let id = super::id_at(&*host, level, hovered);
        if super::chassis::is_chassis(&id)
            && super::chassis::axis_at(&*host, level, hovered)
                .and_then(|axis| super::chassis::glueable_side(&id, axis, face))
                .is_some()
        {
            return false;
        }
    }
    if let (Some(first), Some(cluster)) = (s.first, s.cluster.clone()) {
        if cluster.contains(&hovered) {
            confirm(host, &mut s, first, hovered, cluster);
        }
        return true;
    }
    s.first = Some(hovered);
    status(host, "first_pos", None);
    sound(&*host, "create:slime_added", hovered, 0.5, 0.85);
    sound(&*host, "minecraft:entity.item_frame.add_item", hovered, 0.75, 1.0);
    true
}

fn confirm(
    host: &mut dyn ClientHost,
    s: &mut Selector,
    first: [i32; 3],
    hovered: [i32; 3],
    cluster: HashSet<[i32; 3]>,
) {
    if let Some(token) = SELECT.get() {
        let packet = Selection { corners: text(&[first, hovered]) };
        let _ = token.send(host, &packet);
    }
    sound(&*host, "create:slime_added", hovered, 0.5, 0.95);
    sound(&*host, "minecraft:entity.item_frame.add_item", hovered, 0.75, 1.0);
    discard(host, s);
    status(host, "success", None);
    s.shown = Some((cluster, true));
    s.cooldown = 40;
}

fn outline(lines: &mut Vec<WorldLine>, lo: [f64; 3], hi: [f64; 3], color: u32, width: f32) {
    let c = |i: usize| {
        [
            if i & 1 == 0 { lo[0] } else { hi[0] },
            if i & 2 == 0 { lo[1] } else { hi[1] },
            if i & 4 == 0 { lo[2] } else { hi[2] },
        ]
    };
    for a in 0..8usize {
        for bit in [1usize, 2, 4] {
            if a & bit == 0 {
                lines.push(WorldLine::new(c(a), c(a | bit), color, width, WorldDepth::Tested));
            }
        }
    }
}

/// `Outliner.showCluster`: the edges of the faces a cluster shows outward.
fn cluster_outline(lines: &mut Vec<WorldLine>, cluster: &HashSet<[i32; 3]>, color: u32, width: f32) {
    use crate::kinetics::geometry::Dir;
    for p in cluster {
        for d in Dir::ALL {
            let n = d.normal();
            if cluster.contains(&[p[0] + n[0], p[1] + n[1], p[2] + n[2]]) {
                continue;
            }
            let axis = d.axis().index();
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            let plane = p[axis] as f64 + if d.positive() { 1.0 } else { 0.0 };
            let corner = |a: f64, b: f64| {
                let mut c = [0.0; 3];
                c[axis] = plane;
                c[u] = p[u] as f64 + a;
                c[v] = p[v] as f64 + b;
                c
            };
            let quad = [corner(0.0, 0.0), corner(1.0, 0.0), corner(1.0, 1.0), corner(0.0, 1.0)];
            for i in 0..4 {
                lines.push(WorldLine::new(quad[i], quad[(i + 1) % 4], color, width, WorldDepth::Tested));
            }
        }
    }
}

/// Outlines the areas near the player and the selection while they hold super glue.
pub fn draw(host: &dyn ClientHost, draw: &mut dyn WorldDrawContext) {
    if !holds_glue(host) {
        return;
    }
    let Some(camera) = host.camera() else { return };
    let eye = camera.position;
    let s = STATE.lock().unwrap();
    let mut lines = Vec::new();
    if s.first.is_none() {
        let selected = s.selected.map(|(g, _)| g);
        for g in areas(host) {
            let lo = g.lo.map(|v| v as f64);
            let hi = g.hi.map(|v| v as f64 + 1.0);
            let near = (0..3).all(|i| eye[i] > lo[i] - SCAN[i] && eye[i] < hi[i] + SCAN[i]);
            if !near {
                continue;
            }
            let h = s.cooldown == 0 && selected == Some(g);
            let (color, width) = if h { (HIGHLIGHT, 3.0) } else { (PASSIVE, 1.5) };
            let pad = 1.0 / 128.0;
            outline(&mut lines, lo.map(|v| v - pad), hi.map(|v| v + pad), color, width);
        }
    }
    if let Some((g, good)) = s.selection {
        outline(
            &mut lines,
            g.lo.map(|v| v as f64 - 1.0 / 64.0),
            g.hi.map(|v| v as f64 + 1.0 + 1.0 / 64.0),
            if good { HIGHLIGHT } else { FAIL },
            3.0,
        );
    }
    if let Some((cluster, confirmed)) = &s.shown {
        let (color, width) = if *confirmed { (CONFIRMED, 2.5) } else { (PASSIVE, 1.5) };
        cluster_outline(&mut lines, cluster, color, width);
    }
    if !lines.is_empty() {
        let _ = draw.lines(&lines);
    }
}
