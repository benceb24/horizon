//! `FactoryPanelRenderer` and `FactoryPanelModel`: each active panel (with a bulb once it has a
//! target), the bulb (green, or red when paused or missing an address; full bright while it
//! glows), the item it watches, and a path from each input to it: an arrow at the gauge, tinted
//! by how the panel stands, animated while it waits for its inputs.

use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::{BlockEntitySubmitEvent, BlockEntityDrawContext, ClientHost, Host, ItemDisplayContext, LevelRef};

use super::panel::{Conn, Orientation, Panel, PanelPos, Panels, Slot};
use crate::kinetics::geometry::Dir;

/// Each panel's bulb (`bulb`, a `LerpedFloat`): its value and the game time it was last moved.
static BULBS: Mutex<Option<HashMap<PanelPos, (f32, i64)>>> = Mutex::new(None);
/// `FactoryPanelConnection.success`, by (panel, input).
static SUCCESS: Mutex<Option<HashMap<(PanelPos, PanelPos), bool>>> = Mutex::new(None);

/// `FactoryPanelEffectPacket.handle`: the bulb lights and the connection takes the outcome.
pub fn effect(from: PanelPos, to: PanelPos, success: bool) {
    let mut b = BULBS.lock().unwrap();
    let map = b.get_or_insert_with(HashMap::new);
    let e = map.entry(to).or_insert((0.0, 0));
    e.0 = 1.0;
    SUCCESS.lock().unwrap().get_or_insert_with(HashMap::new).insert((to, from), success);
}

/// `bulb.updateChaseTarget(powered || satisfied ? 1 : 0)` + `tickChaser` (exponential, 0.175 a
/// tick), caught up to `now`.
fn bulb(at: PanelPos, target: f32, now: i64) -> f32 {
    let mut b = BULBS.lock().unwrap();
    let map = b.get_or_insert_with(HashMap::new);
    let e = map.entry(at).or_insert((target, now));
    let ticks = (now - e.1).clamp(0, 200);
    for _ in 0..ticks {
        e.0 += (target - e.0) * 0.175;
    }
    e.1 = now;
    e.0
}

fn success(to: PanelPos, from: PanelPos) -> bool {
    SUCCESS.lock().unwrap().as_ref().and_then(|m| m.get(&(to, from)).copied()).unwrap_or(false)
}

/// The panel frame: `rotateCentered(yRot, UP)`, `(xRot + 90, EAST)`, `(180, UP)`.
fn panel_frame(draw: &mut dyn BlockEntityDrawContext, o: Orientation) {
    let c = [0.5, 0.5, 0.5];
    draw.rotate_about([0.0, 1.0, 0.0], o.y_rot(), c);
    draw.rotate_about([1.0, 0.0, 0.0], o.x_rot() + 90.0, c);
    draw.rotate_about([0.0, 1.0, 0.0], 180.0, c);
}

fn model(draw: &mut dyn BlockEntityDrawContext, name: &str) {
    if let Some(m) = crate::features::shared().models.get(name, Dir::Up) {
        let _ = draw.terrain_model(m, mod_api::TerrainModelOptions::default());
    }
}

pub fn draw(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    let Some(level) = host.level(host.dimension()) else { return };
    let pos = event.pos;
    let ps = Panels::load(&event.entity.nbt);
    if ps.active() == 0 {
        return;
    }
    let o = Orientation::of(host, level, pos);
    let draw = &mut *event.draw;
    let now = draw.game_time();
    let partial = draw.partial();
    let light = draw.light();
    for slot in Slot::ALL {
        let p = ps.get(slot);
        if !p.active {
            continue;
        }
        let at = PanelPos { pos, slot };
        let glow_target = if p.redstone_powered || p.satisfied { 1.0 } else { 0.0 };
        let glow = bulb(at, glow_target, now);
        let glow = glow + (glow_target - glow) * 0.175 * partial;
        // `FactoryPanelModel.addPanel`.
        let name = match (ps.restocker, p.count != 0) {
            (false, false) => "factory_panel",
            (false, true) => "factory_panel_with_bulb",
            (true, false) => "factory_panel_restocker",
            (true, true) => "factory_panel_restocker_with_bulb",
        };
        draw.push();
        panel_frame(draw, o);
        draw.translate([slot.x() as f32 * 0.5, 0.0, slot.y() as f32 * 0.5]);
        model(draw, name);
        // `renderBulb`.
        if p.count > 0 {
            let red = p.redstone_powered || p.missing_address(ps.restocker);
            if glow > 0.125 {
                draw.set_light(0xF0F0);
            }
            model(draw, if red { "factory_panel_red_light" } else { "factory_panel_light" });
            draw.set_light(light);
        }
        draw.pop();
        // The item (`FilteringRenderer` with `FactoryPanelSlotPositioning`).
        if let Some(stack) = p.filter_stack(host) {
            let c = super::panel::slot_centre(o, slot);
            draw.push();
            draw.translate([c[0] as f32, c[1] as f32, c[2] as f32]);
            draw.rotate_about([0.0, 1.0, 0.0], o.y_rot() + 180.0, [0.0; 3]);
            draw.rotate_about([1.0, 0.0, 0.0], -o.x_rot(), [0.0; 3]);
            draw.scale([0.5, 0.5, 0.5]);
            let block_item = host.block_key(&stack.item().id(host)).is_some();
            let s = if block_item { 1.0 } else { 0.5 } + 1.0 / 64.0;
            draw.scale([s, s, s]);
            if !block_item {
                draw.translate([0.0, 0.0, -0.15]);
            }
            draw.item(&stack, ItemDisplayContext::Fixed, None, 0);
            draw.pop();
        }
        for c in &p.targeted_by {
            draw_path(host, level, draw, o, at, p, ps.restocker, c, glow);
        }
        for c in &p.targeted_by_links {
            draw_link_path(host, level, draw, o, at, p, c);
        }
    }
    draw.keep();
}

/// `Color.mixColors(a, b, t)`.
fn mix(a: u32, b: u32, t: f32) -> u32 {
    (0..3)
        .map(|i| {
            let sh = 16 - 8 * i;
            let (ca, cb) = (((a >> sh) & 0xFF) as f32, ((b >> sh) & 0xFF) as f32);
            ((ca + (cb - ca) * t).round().clamp(0.0, 255.0) as u32) << sh
        })
        .sum()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum D {
    S,
    W,
    N,
    E,
}

impl D {
    fn step(self) -> (i32, i32) {
        match self {
            D::S => (0, 1),
            D::N => (0, -1),
            D::W => (-1, 0),
            D::E => (1, 0),
        }
    }
    fn opposite(self) -> D {
        match self {
            D::S => D::N,
            D::N => D::S,
            D::W => D::E,
            D::E => D::W,
        }
    }
    /// `get2DDataValue`.
    fn data(self) -> i32 {
        match self {
            D::S => 0,
            D::W => 1,
            D::N => 2,
            D::E => 3,
        }
    }
}

/// `calculatePathDiff`: from the input to the panel, in the panel's frame (y dropped).
pub(super) fn path_diff(o: Orientation, to: PanelPos, from: PanelPos) -> [f64; 2] {
    let d = [0, 1, 2].map(|i| f64::from(to.pos[i] - from.pos[i]));
    let d = o.dir_to_panel(d);
    [d[0] + f64::from(to.slot.x() - from.slot.x()) * 0.5, d[2] + f64::from(to.slot.y() - from.slot.y()) * 0.5]
}

fn floor_div(a: i32, b: i32) -> i32 {
    a.div_euclid(b)
}

fn ceil_div(a: i32, b: i32) -> i32 {
    -(-a).div_euclid(b)
}

/// A point the path passes is clear (`noCollision` of a tiny box): no block with collision
/// there. The port reads the block: air, fluids and gauges are clear.
fn clear(host: &dyn Host, level: LevelRef, v: [f64; 3]) -> bool {
    let p = v.map(|c| c.floor() as i32);
    let Some(b) = level.block(host, p) else { return true };
    let id = b.id(host);
    matches!(id.as_str(), "minecraft:air" | "minecraft:cave_air" | "minecraft:water" | "minecraft:lava" | super::panel::GAUGE)
        || id.contains("button")
        || id.contains("torch")
}

/// `FactoryPanelConnection.getPath`.
fn path(host: &dyn Host, level: LevelRef, o: Orientation, to: PanelPos, conn: &Conn) -> Vec<D> {
    let find_suitable = conn.arrow_bending == -1;
    let diff = path_diff(o, to, conn.from);
    let start = super::panel::slot_centre(o, to.slot);
    let start = [0, 1, 2].map(|i| start[i] + f64::from(to.pos[i]));
    let mut out = Vec::new();
    'modes: for mode in 0..=4 {
        out.clear();
        if !(find_suitable || mode == conn.arrow_bending) {
            continue;
        }
        let desperate = mode == 4;
        let mut first = (0, 0);
        let mut last = ((diff[0] * 2.0 + 0.1).floor() as i32, (diff[1] * 2.0 + 0.1).floor() as i32);
        if mode > 1 {
            let flip_x = (diff[0] > 0.0) ^ (mode % 2 == 1);
            let flip_z = (diff[1] > 0.0) ^ (mode % 2 == 0);
            let (cx, cz, fx, fz) = (ceil_div(last.0, 2), ceil_div(last.1, 2), floor_div(last.0, 2), floor_div(last.1, 2));
            first = (if flip_x { fx } else { cx }, if flip_z { fz } else { cz });
            last = (if !flip_x { fx } else { cx }, if !flip_z { fz } else { cz });
        }
        let mut last_dir: Option<D> = None;
        let mut current: Option<D> = None;
        for mut travel in [first, last] {
            let z_farther = travel.1.abs() > travel.0.abs();
            let z_preferred = if desperate { z_farther } else { mode % 2 == 1 };
            let order = if z_preferred { [D::S, D::N, D::W, D::E] } else { [D::W, D::E, D::S, D::N] };
            let manhattan = |p: (i32, i32)| p.0.abs() + p.1.abs();
            let mut i = 0;
            while i < 100 && travel != (0, 0) {
                for d in order {
                    let next = (travel.0 + d.step().0, travel.1 + d.step().1);
                    let better = match current {
                        None => true,
                        Some(c) => manhattan(next) < manhattan((travel.0 + c.step().0, travel.1 + c.step().1)),
                    };
                    if last_dir.is_none_or(|l| d != l.opposite()) && better {
                        current = Some(d);
                    }
                }
                let Some(c) = current else { break };
                last_dir = Some(c);
                travel = (travel.0 + c.step().0, travel.1 + c.step().1);
                out.push(c);
                i += 1;
            }
        }
        if !find_suitable || desperate {
            break;
        }
        let mut travelled = (0, 0);
        for d in out.iter().take(out.len().saturating_sub(1)) {
            travelled = (travelled.0 + d.step().0, travelled.1 + d.step().1);
            let off = o.dir_to_block([f64::from(travelled.0) * 0.5, 0.0, f64::from(travelled.1) * 0.5]);
            let v = [0, 1, 2].map(|i| start[i] + off[i]);
            if !clear(host, level, v) {
                continue 'modes;
            }
        }
        break;
    }
    out
}

/// One segment's quad (the `connections/<kind>_<dir>` models: 4 pixels wide, 8 long, 0.15
/// pixels up, the up face turned half a turn), in pixels.
fn segment(dir: D, arrow: bool) -> ([f32; 4], [f32; 4]) {
    // x0, z0, x1, z1 and the UV.
    match (dir, arrow) {
        (D::E, true) => ([0.0, -2.0, 8.0, 2.0], [8.0, 8.0, 16.0, 12.0]),
        (D::E, false) => ([0.0, -2.0, 8.0, 2.0], [0.0, 8.0, 8.0, 12.0]),
        (D::N, true) => ([-2.0, -8.0, 2.0, 0.0], [12.0, 0.0, 16.0, 8.0]),
        (D::N, false) => ([-2.0, -8.0, 2.0, 0.0], [4.0, 0.0, 8.0, 8.0]),
        (D::S, true) => ([-2.0, 0.0, 2.0, 8.0], [8.0, 0.0, 12.0, 8.0]),
        (D::S, false) => ([-2.0, 0.0, 2.0, 8.0], [0.0, 0.0, 4.0, 8.0]),
        (D::W, true) => ([-8.0, -2.0, 0.0, 2.0], [8.0, 12.0, 16.0, 16.0]),
        (D::W, false) => ([-8.0, -2.0, 0.0, 2.0], [0.0, 12.0, 8.0, 16.0]),
    }
}

/// `renderPath` for an input (`targetedBy`).
#[allow(clippy::too_many_arguments)]
fn draw_path(host: &dyn Host, level: LevelRef, draw: &mut dyn BlockEntityDrawContext, o: Orientation, at: PanelPos, p: &Panel, restocker: bool, conn: &Conn, glow: f32) {
    let dirs = path(host, level, o, at, conn);
    let mut color = p.ingredient_color(restocker);
    let mut y_offset = 1.0 + if p.promised_satisfied { 1.0 } else if p.satisfied { 0.0 } else { 2.0 };
    let ok = success(at, conn.from);
    if !p.redstone_powered && !p.waiting && glow > 0.0 && !p.satisfied {
        let t = 1.0 - (1.0 - glow) * (1.0 - glow);
        color = mix(color, if ok { 0xEAF2EC } else { 0xE5654B }, t);
        if !p.promised_satisfied {
            y_offset += if ok { 1.0 } else { 2.0 } * t;
        }
    }
    let animated = !p.missing_address(restocker) && !p.waiting && !p.satisfied && !p.redstone_powered;
    let sprite = if animated { "create:block/factory_panel_connections_animated" } else { "create:block/factory_panel_connections" };
    let (mut cx, mut cz) = (0.0f32, 0.0f32);
    for (i, d) in dirs.iter().enumerate() {
        cx += d.step().0 as f32 * 0.5;
        cz += d.step().1 as f32 * 0.5;
        let arrow = i == 0;
        let shown = d.opposite();
        let (r, uv) = segment(shown, arrow);
        let y = (y_offset + (d.data() % 2) as f32 * 0.125) / 512.0 + 0.15 / 16.0;
        let base = [at.slot.x() as f32 * 0.5 + 0.25 + cx, at.slot.y() as f32 * 0.5 + 0.25 + cz];
        let (x0, z0, x1, z1) = (base[0] + r[0] / 16.0, base[1] + r[1] / 16.0, base[0] + r[2] / 16.0, base[1] + r[3] / 16.0);
        let tl = [x0, y, z0];
        let bl = [x0, y, z1];
        let br = [x1, y, z1];
        let tr = [x1, y, z0];
        draw.push();
        panel_frame(draw, o);
        // The up face, turned half a turn.
        let _ = draw.quad(sprite, [br, tr, tl, bl], uv, 0xFF00_0000 | color);
        draw.pop();
    }
}

/// `renderPath` for a link (`targetedByLinks`, F6): dotted green to a display link; to a redstone
/// link bright red while it acts (a satisfied gauge sending, a powered receiver pausing), dark red
/// otherwise. A path from a link the gauge feeds runs the other way, its arrow at the link.
fn draw_link_path(host: &dyn Host, level: LevelRef, draw: &mut dyn BlockEntityDrawContext, o: Orientation, at: PanelPos, p: &Panel, conn: &Conn) {
    let id = level.block(host, conn.from.pos).map(|b| b.id(host)).unwrap_or_default();
    let display = id == super::support::DISPLAY_LINK;
    let redstone = id == super::support::REDSTONE_LINK;
    if !display && !redstone {
        return;
    }
    let receiver = redstone && level.block_property(host, conn.from.pos, "receiver").as_deref() == Some("true");
    let reversed = !receiver;
    let (color, y_offset) = if display {
        (0x3C9852, 0.0)
    } else if reversed {
        (if p.count == 0 { 0x888888 } else if p.satisfied { 0xEF0000 } else { 0x580101 }, 0.5)
    } else {
        (if p.redstone_powered { 0xEF0000 } else { 0x580101 }, 0.5)
    };
    let dirs = path(host, level, o, at, conn);
    let sprite = if display { "create:block/factory_panel_dotted_connections" } else { "create:block/factory_panel_connections" };
    let (mut cx, mut cz) = (0.0f32, 0.0f32);
    let n = dirs.len();
    for (i, d) in dirs.iter().enumerate() {
        if !reversed {
            cx += d.step().0 as f32 * 0.5;
            cz += d.step().1 as f32 * 0.5;
        }
        let arrow = !display && if reversed { i + 1 == n } else { i == 0 };
        let shown = if reversed { *d } else { d.opposite() };
        let (r, uv) = segment(shown, arrow);
        let y = (y_offset + (d.data() % 2) as f32 * 0.125) / 512.0 + 0.15 / 16.0;
        let base = [at.slot.x() as f32 * 0.5 + 0.25 + cx, at.slot.y() as f32 * 0.5 + 0.25 + cz];
        let (x0, z0, x1, z1) = (base[0] + r[0] / 16.0, base[1] + r[1] / 16.0, base[0] + r[2] / 16.0, base[1] + r[3] / 16.0);
        draw.push();
        panel_frame(draw, o);
        let _ = draw.quad(sprite, [[x1, y, z1], [x1, y, z0], [x0, y, z0], [x0, y, z1]], uv, 0xFF00_0000 | color);
        draw.pop();
        if reversed {
            cx += d.step().0 as f32 * 0.5;
            cz += d.step().1 as f32 * 0.5;
        }
    }
}
