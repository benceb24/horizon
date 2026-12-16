//! `ChainConveyorRenderer` and `FrogportRenderer`.
//!
//! The conveyor: its shaft turns, the wheel stands, a guard and a chain for each of its
//! connections (the chain's texture runs with the speed), and its packages hanging from their
//! rigging. Clients move the packages on from the last update (`HorizonSent`) at the conveyor's
//! speed; Create's dangle physics are left out (packages hang straight).
//!
//! The frogport: body and head turned to the target, the head opening, the tongue reaching out
//! and the package on it, from the animation's game times ([`super::port`]).

use mod_api::{BlockEntityDrawContext, ClientHost, Compound, Tag, TerrainModelOptions};

use super::chain::{self, Conveyor, Pos, Stats};
use super::port;
use crate::features::Part;
use crate::kinetics::geometry::Dir;
use crate::kinetics::world::{get_bool, get_f32};
use crate::packages::boxes::package;

const UP: Dir = Dir::Up;

pub const PARTS: &[Part] = &[
    ("chain_conveyor_wheel", "create:block/chain_conveyor/wheel", UP),
    ("chain_conveyor_guard", "create:block/chain_conveyor/guard", UP),
    ("chain_conveyor_shaft", "create:block/chain_conveyor/shaft", UP),
    ("frogport_body", "create:block/package_frogport/body", UP),
    ("frogport_head", "create:block/package_frogport/head", UP),
    ("frogport_head_goggles", "create:block/package_frogport/head_goggles", UP),
    ("frogport_tongue", "create:block/package_frogport/tongue", UP),
    ("cardboard_package_12x12", "create:item/package/cardboard_12x12", UP),
    ("cardboard_package_10x12", "create:item/package/cardboard_10x12", UP),
    ("cardboard_package_10x8", "create:item/package/cardboard_10x8", UP),
    ("cardboard_package_12x10", "create:item/package/cardboard_12x10", UP),
    ("rare_creeper_package", "create:item/rare_creeper_package", UP),
    ("rare_darcy_package", "create:item/rare_darcy_package", UP),
    ("rare_evan_package", "create:item/rare_evan_package", UP),
    ("rare_jinx_package", "create:item/rare_jinx_package", UP),
    ("rare_kryppers_package", "create:item/rare_kryppers_package", UP),
    ("rare_simi_package", "create:item/rare_simi_package", UP),
    ("rare_starlotte_package", "create:item/rare_starlotte_package", UP),
    ("rare_thunder_package", "create:item/rare_thunder_package", UP),
    ("rare_up_package", "create:item/rare_up_package", UP),
    ("rare_vector_package", "create:item/rare_vector_package", UP),
    ("rigging_12x12", "create:item/package/rigging_12x12", UP),
    ("rigging_10x12", "create:item/package/rigging_10x12", UP),
    ("rigging_10x8", "create:item/package/rigging_10x8", UP),
    ("rigging_12x10", "create:item/package/rigging_12x10", UP),
];

/// The box's part name: its item path. A part name goes into the model id
/// (`create:port/<part>/<dir>`), so it can't hold the item id's `create:`.
fn box_part(id: &str) -> &str {
    id.trim_start_matches("create:")
}

fn rigging_part(width: u32, height: u32) -> &'static str {
    match (width, height) {
        (12, 12) => "rigging_12x12",
        (10, 12) => "rigging_10x12",
        (10, 8) => "rigging_10x8",
        _ => "rigging_12x10",
    }
}

fn part(draw: &mut dyn BlockEntityDrawContext, name: &str) {
    if let Some(model) = crate::features::shared().models.get(name, UP) {
        let _ = draw.terrain_model(model, TerrainModelOptions::default());
    }
}

fn item_id(item: &Compound) -> Option<String> {
    match item.get(&"id".into()) {
        Some(Tag::String(s)) => Some(s.to_string_lossy()),
        _ => None,
    }
}

/// A package hanging at `at` (world), turned `yaw`: its box and rigging
/// (`ChainConveyorRenderer.renderBox`, hanging straight).
fn hanging_package(draw: &mut dyn BlockEntityDrawContext, pos: Pos, at: [f64; 3], yaw: f32, item: &Compound) {
    let Some(id) = item_id(item) else { return };
    let Some(style) = package::style(&id) else { return };
    let hook = style.rigging / 16.0;
    let off = [(at[0] - pos[0] as f64) as f32, (at[1] - pos[1] as f64) as f32, (at[2] - pos[2] as f64) as f32];
    for name in [box_part(style.id), rigging_part(style.width, style.height)] {
        draw.push();
        draw.translate([off[0], off[1] + 0.625, off[2]]);
        draw.rotate_about([0.0, 1.0, 0.0], yaw, [0.0, 0.0, 0.0]);
        draw.translate([-0.5, -0.5 - hook + 0.4375, -0.5]);
        part(draw, name);
        draw.pop();
    }
}

/// The conveyor's drawing after the kinetic one (which draws nothing for it: `Look::None`).
pub fn draw_conveyor(host: &dyn ClientHost, event: &mut mod_api::BlockEntitySubmitEvent<'_>) {
    let pos = event.pos;
    let nbt = &event.entity.nbt;
    let draw = &mut *event.draw;
    let speed = get_f32(nbt, crate::kinetics::world::SPEED);
    let c = Conveyor::load(nbt);
    let reversed = super::conveyor::reversed_now(nbt, c.reversed);

    // The shaft turns with the network; the wheel stands.
    draw.spin([0.0, 1.0, 0.0], [0.5, 0.5, 0.5], crate::render::degrees_per_tick(speed), 0.0);
    part(draw, "chain_conveyor_shaft");
    draw.still();
    part(draw, "chain_conveyor_wheel");

    // `renderChains`.
    let render_time = draw.animation_time() as f32;
    let mut time = if speed == 0.0 { 0.0 } else { (render_time / (360.0 / speed.abs())) % 1.0 };
    if time < 0.0 {
        time += 1.0;
    }
    let animation = time - 0.5;
    let stats: Vec<(Pos, Stats)> = c.connections.iter().map(|o| (*o, chain::stats(pos, *o, reversed))).collect();
    for (_, s) in &stats {
        let d = [s.end[0] - s.start[0], s.end[1] - s.start[1], s.end[2] - s.start[2]];
        let yaw = (d[0].atan2(d[2])).to_degrees() as f32;
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], yaw, [0.5, 0.5, 0.5]);
        part(draw, "chain_conveyor_guard");
        draw.pop();
        let a = [(s.start[0] - pos[0] as f64) as f32, (s.start[1] - pos[1] as f64) as f32, (s.start[2] - pos[2] as f64) as f32];
        let b = [(s.end[0] - pos[0] as f64) as f32, (s.end[1] - pos[1] as f64) as f32, (s.end[2] - pos[2] as f64) as f32];
        chain_quads(draw, a, b, animation);
    }

    // The packages, moved on from the last update.
    let sent = match nbt.get(&chain::SENT.into()) {
        Some(Tag::Long(t)) => *t,
        _ => draw.game_time(),
    };
    let dt = ((draw.game_time() - sent) as f32 + draw.partial()).clamp(0.0, 40.0);
    let per_tick = speed / 360.0;
    let degrees = per_tick / (std::f32::consts::PI * 1.5) * 360.0;
    let mut seen = Vec::new();
    for p in &c.looping {
        let angle = chain::wrap_angle(p.pos + degrees * dt);
        let at = chain::package_position(pos, angle, None);
        hanging_package(draw, pos, at, angle, &p.item);
        seen.push(([at[0], at[1] + 0.625 - 0.5, at[2]], None, p.pos));
    }
    for (target, list) in &c.travelling {
        let Some((_, s)) = stats.iter().find(|(o, _)| o == target) else { continue };
        let d = [s.end[0] - s.start[0], s.end[2] - s.start[2]];
        let along = (d[0].atan2(d[1])).to_degrees() as f32;
        for p in list {
            let t = (p.pos + per_tick.abs() * dt).min(s.length);
            let at = chain::package_position(pos, t, Some(s));
            hanging_package(draw, pos, at, along, &p.item);
            seen.push(([at[0], at[1] + 0.625 - 0.5, at[2]], Some(*target), p.pos));
        }
    }
    let _ = host;
    super::select::seen(
        pos,
        super::select::Seen { connections: c.connections.clone(), reversed, packages: seen, at: draw.game_time() },
    );
}

/// `renderChain`: two crossed strips from `a` to `b` (block-local), the chain texture's two
/// halves, scrolled by `animation` blocks; split where the texture repeats (the sprite can't
/// wrap on the atlas).
fn chain_quads(draw: &mut dyn BlockEntityDrawContext, a: [f32; 3], b: [f32; 3], animation: f32) {
    let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let length = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    if length < 1e-3 {
        return;
    }
    let dir = [d[0] / length, d[1] / length, d[2] / length];
    // Perpendiculars: one level, one from their cross product; the strips cross at 45°.
    let mut e1 = [-dir[2], 0.0, dir[0]];
    let l1 = (e1[0] * e1[0] + e1[2] * e1[2]).sqrt();
    if l1 < 1e-4 {
        e1 = [1.0, 0.0, 0.0];
    } else {
        e1 = [e1[0] / l1, 0.0, e1[2] / l1];
    }
    let e2 = [dir[1] * e1[2] - dir[2] * e1[1], dir[2] * e1[0] - dir[0] * e1[2], dir[0] * e1[1] - dir[1] * e1[0]];
    let r = 0.09375f32;
    let k = std::f32::consts::FRAC_1_SQRT_2;
    let w1 = [(e1[0] + e2[0]) * k * r, (e1[1] + e2[1]) * k * r, (e1[2] + e2[2]) * k * r];
    let w2 = [(e1[0] - e2[0]) * k * r, (e1[1] - e2[1]) * k * r, (e1[2] - e2[2]) * k * r];
    let point = |t: f32, w: [f32; 3], s: f32| {
        [a[0] + dir[0] * t + w[0] * s, a[1] + dir[1] * t + w[1] * s, a[2] + dir[2] * t + w[2] * s]
    };
    // V runs `animation + t` blocks; cut at each whole block.
    let mut t0 = 0.0f32;
    let mut guard = 0;
    while t0 < length && guard < 64 {
        guard += 1;
        let v0 = animation + t0;
        let next_whole = v0.floor() + 1.0;
        let t1 = (t0 + (next_whole - v0)).min(length);
        let fv0 = (v0 - v0.floor()) * 16.0;
        let fv1 = fv0 + (t1 - t0) * 16.0;
        for (w, u0, u1) in [(w1, 0.0f32, 3.0f32), (w2, 3.0, 6.0)] {
            let quad = [point(t1, w, -1.0), point(t0, w, -1.0), point(t0, w, 1.0), point(t1, w, 1.0)];
            let _ = draw.quad("block/iron_chain", quad, [u0, fv1, u1, fv0], 0xFFFFFF);
            let back = [quad[3], quad[2], quad[1], quad[0]];
            let _ = draw.quad("block/iron_chain", back, [u1, fv1, u0, fv0], 0xFFFFFF);
        }
        t0 = t1;
    }
}

fn long(nbt: &Compound, key: &str) -> Option<i64> {
    match nbt.get(&key.into()) {
        Some(Tag::Long(v)) => Some(*v),
        _ => None,
    }
}

/// A `LerpedFloat` chased linearly at `speed` a tick from 0 since `start`.
fn chase(start: Option<i64>, now: f32, speed: f32) -> f32 {
    start.map_or(0.0, |s| ((now - s as f32) * speed).clamp(0.0, 1.0))
}

/// `FrogportRenderer.renderSafe`.
pub fn draw_port(host: &dyn ClientHost, pos: Pos, nbt: &Compound, draw: &mut dyn BlockEntityDrawContext) {
    let Some(level) = host.level(host.dimension()) else { return };
    let now = draw.game_time() as f32 + draw.partial();
    let target = port::Target::read(nbt);
    let point = target
        .as_ref()
        .and_then(|t| super::conveyor::point(host, level, t.conveyor(pos), t.chain_pos, t.connection));
    let yaw = port::yaw(pos, nbt, point);
    let mut head_pitch = 80.0f32;
    let mut tongue_pitch = 0.0f32;
    let mut tongue_length = 0.0f32;
    let head_modifier;
    let animating = nbt.contains_key(&port::ANIM.into());
    let depositing = animating && get_bool(nbt, port::DEPOSIT);
    let mut diff = [0.0f64; 3];
    if let Some(p) = point {
        diff = [
            p[0] - (pos[0] as f64 + 0.5),
            p[1] - if depositing { 0.0 } else { 0.75 } - (pos[1] as f64 + 0.5),
            p[2] - (pos[2] as f64 + 0.5),
        ];
        let flat = (diff[0] * diff[0] + diff[2] * diff[2]).sqrt();
        tongue_pitch = diff[1].atan2(flat + 0.1875).to_degrees() as f32;
        tongue_length = ((diff[0] * diff[0] + diff[1] * diff[1] + diff[2] * diff[2]).sqrt() as f32).max(1.0);
        head_pitch = (tongue_pitch * 2.0).clamp(60.0, 100.0);
    }
    if animating {
        let progress = chase(long(nbt, port::ANIM), now, 0.1);
        let (scale, item_distance);
        if depositing {
            let modifier = (1.0 - ((progress as f64 - 0.25) * 4.0 - 1.0).powi(4)).max(0.0) as f32;
            item_distance = (tongue_length * (((progress - 0.25) * 3.0).min(1.0))).max(tongue_length * modifier);
            tongue_length *= (1.0 - ((progress * 1.25 - 0.25) * 4.0 - 1.0).powi(4)).max(0.0);
            head_modifier = (1.0 - (progress * 1.25 * 2.0 - 1.0).powi(4)).max(0.0);
            scale = 0.25 + progress * 3.0 / 4.0;
        } else {
            tongue_length *= (1.0 - progress * 1.25).max(0.0).powi(5);
            head_modifier = 1.0 - (((progress * 1.5).powi(2) - 0.5) * 2.0).clamp(0.0, 1.0);
            scale = (1.0 - progress * 1.25).max(0.5);
            item_distance = tongue_length;
        }
        // `renderPackage`: hidden while it is in the frog's mouth (or on the chain).
        let shown = !(depositing && progress > 0.7) && scale >= 0.45;
        if shown && let Some(Tag::Compound(item)) = nbt.get(&port::ANIMATED.into()) {
            animated_package(draw, item, diff, scale, item_distance, depositing);
        }
    } else {
        tongue_length = 0.0;
        let anticipation = chase(long(nbt, port::ANTICIPATE), now, 0.1);
        let anticipation = if anticipation >= 1.0 { 0.0 } else { anticipation };
        head_modifier = if anticipation > 0.0 { (1.0 - (anticipation * 1.25 * 2.0 - 1.0).powi(4)).max(0.0) } else { 0.0 };
    }
    head_pitch *= head_modifier;
    // `manualOpenAnimationProgress`: chases 1 while the menu is open, 0 after, at 0.35 a tick.
    let since = chase(long(nbt, port::OPEN_AT), now, 0.35);
    let open = if get_bool(nbt, port::OPEN) { since } else if long(nbt, port::OPEN_AT).is_some() { 1.0 - since } else { 0.0 };
    head_pitch = head_pitch.max(open * 60.0);
    tongue_length = tongue_length.max(open * 0.25);

    draw.push();
    draw.rotate_about([0.0, 1.0, 0.0], yaw, [0.5, 0.5, 0.5]);
    part(draw, "frogport_body");
    let pivot = [0.5, 0.625, 0.6875];
    draw.push();
    draw.rotate_about([1.0, 0.0, 0.0], head_pitch, pivot);
    part(draw, if get_bool(nbt, port::GOGGLES) { "frogport_head_goggles" } else { "frogport_head" });
    draw.pop();
    if tongue_length > 0.0 {
        draw.push();
        draw.rotate_about([1.0, 0.0, 0.0], tongue_pitch, pivot);
        draw.translate(pivot);
        draw.scale([1.0, 1.0, tongue_length / 0.4375]);
        draw.translate([-pivot[0], -pivot[1], -pivot[2]]);
        part(draw, "frogport_tongue");
        draw.pop();
    }
    draw.pop();
}

/// `renderPackage`: the package along the tongue (`diff` from the frog's centre).
fn animated_package(draw: &mut dyn BlockEntityDrawContext, item: &Compound, diff: [f64; 3], scale: f32, distance: f32, depositing: bool) {
    let Some(id) = item_id(item) else { return };
    let Some(style) = package::style(&id) else { return };
    let l = (diff[0] * diff[0] + diff[1] * diff[1] + diff[2] * diff[2]).sqrt().max(1e-6);
    let n = [(diff[0] / l) as f32, (diff[1] / l) as f32, (diff[2] / l) as f32];
    let names = if depositing { vec![box_part(style.id), rigging_part(style.width, style.height)] } else { vec![box_part(style.id)] };
    for name in names {
        draw.push();
        draw.translate([
            n[0] * distance,
            0.1875 + n[1] * distance - if depositing { 0.75 } else { 0.0 },
            n[2] * distance,
        ]);
        draw.translate([0.5, 0.5, 0.5]);
        draw.scale([scale, scale, scale]);
        draw.translate([-0.5, -0.5, -0.5]);
        part(draw, name);
        draw.pop();
    }
}

/// How far the conveyor's drawing reaches (its chains), for the render bounds.
pub fn reach(nbt: &Compound) -> f32 {
    chain::connections(nbt)
        .iter()
        .flat_map(|c| c.iter())
        .map(|v| v.abs() as f32)
        .fold(0.0, f32::max)
        + 2.0
}
