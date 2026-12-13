//! `PackagerRenderer`: the hatch (open while the tray moves), the tray sliding into the
//! inventory and back, and the package on it.
//!
//! The server sends the animation's start (`HorizonAnimStart`) with each change, and clients
//! count it down from their own game time (Create counts `animationTicks` down on both sides).

use mod_api::{BlockEntityDrawContext, ClientHost, Compound, ItemDisplayContext, Tag, TerrainModelOptions};

use super::package;
use super::packager::{ANIM_START, CYCLE};
use crate::features::Part;
use crate::kinetics::geometry::Dir;

pub const PARTS: &[Part] = &[
    ("packager_tray", "create:block/packager/tray", Dir::South),
    ("repackager_tray", "create:block/repackager/tray", Dir::South),
    ("packager_hatch_open", "create:block/packager/hatch_open", Dir::South),
    ("packager_hatch_closed", "create:block/packager/hatch_closed", Dir::South),
];

fn flag(c: &Compound, k: &str) -> bool {
    matches!(c.get(&k.into()), Some(Tag::Byte(b)) if *b != 0)
}

/// `Direction.toYRot`.
fn y_rot(d: Dir) -> f32 {
    match d {
        Dir::South => 0.0,
        Dir::West => 90.0,
        Dir::North => 180.0,
        Dir::East => 270.0,
        // `data2d` -1: `(-1 & 3) * 90`.
        Dir::Up | Dir::Down => 270.0,
    }
}

/// `AngleHelper.horizontalAngle`: `toYRot`, negated on the X axis.
fn horizontal_angle(d: Dir) -> f32 {
    match d {
        Dir::East | Dir::West => -y_rot(d),
        _ => y_rot(d),
    }
}

/// `AngleHelper.verticalAngle`.
fn vertical_angle(d: Dir) -> f32 {
    match d {
        Dir::Up => -90.0,
        Dir::Down => 90.0,
        _ => 0.0,
    }
}

/// The animation's ticks left, with the frame's fraction (`animationTicks - partialTicks`
/// as Create's renderer reads it), and whether it runs inward.
fn animation(nbt: &Compound, draw: &dyn BlockEntityDrawContext) -> (f32, i32, bool) {
    let inward = flag(nbt, "AnimationInward");
    let start = match nbt.get(&ANIM_START.into()) {
        Some(Tag::Long(l)) => *l,
        _ => i64::MIN / 2,
    };
    let elapsed = draw.game_time().saturating_sub(start);
    let left = (i64::from(CYCLE) - elapsed).clamp(0, i64::from(CYCLE)) as i32;
    (left as f32, left, inward)
}

/// `getTrayOffset`.
fn tray_offset(ticks: f32, partial: f32, inward: bool) -> f32 {
    if ticks <= 0.0 {
        return 0.0;
    }
    let cycle = if inward { ticks - partial } else { ticks - 5.0 - partial };
    let p = (cycle / 15.0 * 2.0 - 1.0).clamp(-1.0, 1.0);
    let p = 1.0 - p * p;
    p * p
}

pub fn draw(host: &dyn ClientHost, pos: [i32; 3], nbt: &Compound, draw: &mut dyn BlockEntityDrawContext) {
    let Some(level) = host.level(host.dimension()) else { return };
    let Some(id) = level.block(host, pos).map(|b| b.id(host)) else { return };
    let block_facing = level.block_property(host, pos, "facing").and_then(|f| Dir::parse(&f)).unwrap_or(Dir::Up);
    let facing = block_facing.opposite();
    let partial = draw.partial();
    let (ticks, left, inward) = animation(nbt, draw);
    let offset = tray_offset(ticks, partial, inward);
    let models = &crate::features::shared().models;
    let n = facing.normal().map(|v| v as f32);
    // `isHatchOpen`.
    let open = left > if inward { 1 } else { 5 } && left < CYCLE - if inward { 5 } else { 1 };
    let hatch = if open { "packager_hatch_open" } else { "packager_hatch_closed" };
    if let Some(model) = models.get(hatch, Dir::South) {
        draw.push();
        draw.translate([n[0] * 0.49999, n[1] * 0.49999, n[2] * 0.49999]);
        draw.rotate_about([0.0, 1.0, 0.0], horizontal_angle(facing), [0.5, 0.5, 0.5]);
        draw.rotate_about([1.0, 0.0, 0.0], vertical_angle(facing), [0.5, 0.5, 0.5]);
        let _ = draw.terrain_model(model, TerrainModelOptions::default());
        draw.pop();
    }
    let tray = if id == super::packager::PACKAGER { "packager_tray" } else { "repackager_tray" };
    if let Some(model) = models.get(tray, Dir::South) {
        draw.push();
        draw.translate([n[0] * offset, n[1] * offset, n[2] * offset]);
        draw.rotate_about([0.0, 1.0, 0.0], y_rot(facing), [0.5, 0.5, 0.5]);
        let _ = draw.terrain_model(model, TerrainModelOptions::default());
        draw.pop();
    }
    // `getRenderedBox`.
    let shown = if inward {
        if left <= 10 { None } else { package::load(host, nbt.get(&"InsertedBox".into())) }
    } else if left >= 10 {
        None
    } else {
        package::load(host, nbt.get(&"HeldBox".into()))
    };
    if let Some(stack) = shown {
        draw.push();
        draw.translate([n[0] * offset + 0.5, n[1] * offset + 0.5, n[2] * offset + 0.5]);
        draw.rotate_about([0.0, 1.0, 0.0], y_rot(facing), [0.0, 0.0, 0.0]);
        draw.translate([0.0, 0.125, 0.0]);
        draw.scale([1.49, 1.49, 1.49]);
        draw.item(&stack, ItemDisplayContext::Fixed, None, 0);
        draw.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::tray_offset;

    #[test]
    fn the_tray_reaches_the_inventory_mid_cycle_and_returns() {
        assert_eq!(tray_offset(0.0, 0.0, true), 0.0);
        // Inward: tickCycle 7.5 is the middle (progress 0, offset 1).
        assert!((tray_offset(7.5, 0.0, true) - 1.0).abs() < 1e-6);
        // Outward runs 5 ticks later.
        assert!((tray_offset(12.5, 0.0, false) - 1.0).abs() < 1e-6);
        assert_eq!(tray_offset(20.0, 0.0, false), 0.0);
    }
}
