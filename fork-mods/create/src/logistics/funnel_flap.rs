//! The funnel's flap (`FunnelBlockEntity.flap`, `FunnelFlapPacket`, `FunnelRenderer`,
//! `FlapStuffs.renderFlaps`): four strips across a sideways funnel's opening that swing when an
//! item goes through, outward when the funnel puts one out, inward when it takes one in.
//!
//! Create sends the swing as a packet and the client chases the flap's value from ±1 back to 0
//! (`LerpedFloat.linear().chase(0, 0.05, EXP)`: 5% of the way a tick). The port keeps the game time
//! of the last swing and its way in the block entity (`HorizonFlap`, `HorizonFlapInward`), sent to
//! clients, which work the value out from the time since. Ponder scenes write the same keys with
//! the scene's time (`flapFunnel`).

use mod_api::{BlockEntityDrawContext, ClientHost, Compound, LevelRef, ServerHost, Tag, TerrainModelOptions};

use crate::kinetics::geometry::Dir;
use crate::render::Models;

/// The game time of the last swing (a long).
pub const FLAP: &str = "HorizonFlap";
/// Whether the last swing went inward (a byte).
pub const INWARD: &str = "HorizonFlapInward";

/// `FlapStuffs` constants.
const X_OFFSET: f32 = 0.0046875;
const SEGMENT_STEP: f32 = -0.190625;
/// `FlapStuffs.FUNNEL_PIVOT`: (0, 10, 9.5) in pixels.
const PIVOT: [f32; 3] = [0.0, 10.0 / 16.0, 9.5 / 16.0];

/// Writes a swing into `nbt` at `time` (`flap(inward)` on the client).
pub fn write(nbt: &mut Compound, time: i64, inward: bool) {
    nbt.insert(FLAP.into(), Tag::Long(time));
    nbt.insert(INWARD.into(), Tag::Byte(inward as i8));
}

/// A swing from inside the funnel's own tick: the data goes to clients at the start of the next tick.
pub fn flap_in_tick(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], nbt: &mut Compound, inward: bool) {
    let time = level.game_time(&*host).unwrap_or(0);
    write(nbt, time, inward);
    host.block_entity_sync(pos);
}

/// A swing from outside the funnel's tick (a belt handing it an item).
pub fn flap_at(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], inward: bool) {
    let time = level.game_time(&*host).unwrap_or(0);
    let mut data = Compound::new();
    write(&mut data, time, inward);
    if let Some(entity) = host.block_entity(level, pos) {
        let _ = entity.merge_data(host, data);
    }
}

/// The keys clients are sent.
pub const KEYS: [&str; 2] = [FLAP, INWARD];

/// `flap.getValue(partialTicks)`: ±1 at the swing, then 0.95 times the last value each tick,
/// drawn between the last two ticks' values.
pub fn value(nbt: &Compound, game_time: i64, partial: f32) -> Option<f32> {
    let Some(Tag::Long(at)) = nbt.get(&FLAP.into()) else { return None };
    let inward = matches!(nbt.get(&INWARD.into()), Some(Tag::Byte(b)) if *b != 0);
    let ticks = (game_time - *at).max(0);
    let sign = if inward { -1.0 } else { 1.0 };
    let now = 0.95f32.powi(ticks.min(i32::MAX as i64) as i32);
    let before = if ticks == 0 { 1.0 } else { now / 0.95 };
    Some(sign * (before + (now - before) * partial))
}

/// `FlapStuffs.flapAngle`.
pub fn angle(flapness: f32, segment: usize) -> f32 {
    let intensity = if segment == 3 { 1.5 } else { (segment + 1) as f32 };
    let abs = flapness.abs();
    let mut a = (((1.0 - abs) as f64 * std::f64::consts::PI * intensity as f64) as f32).sin() * 30.0 * flapness;
    if flapness < 0.0 {
        a *= 0.5;
    }
    a
}

/// `AngleHelper.horizontalAngle`.
fn horizontal_angle(facing: Dir) -> f32 {
    match facing {
        Dir::South => 0.0,
        Dir::North => 180.0,
        Dir::West => -90.0,
        Dir::East => 90.0,
        _ => 0.0,
    }
}

fn prop<'a>(state: &'a str, key: &str) -> Option<&'a str> {
    let inner = state.split_once('[')?.1.trim_end_matches(']');
    inner.split(',').find_map(|kv| kv.split_once('=').filter(|(k, _)| *k == key).map(|(_, v)| v))
}

/// `FunnelRenderer.renderSafe`: true when the funnel has a flap. Its drawing is then never kept: a
/// ponder scene doesn't draw a kept block entity again when the scene writes a swing into it.
pub fn draw(host: &dyn ClientHost, models: &Models, state: mod_api::BlockState, nbt: &Compound, draw: &mut dyn BlockEntityDrawContext) -> bool {
    let Some(state) = host.block_state_string(state) else { return false };
    let belt = state.contains("_belt_funnel");
    // `hasFlap`: facing sideways.
    let Some(facing) = prop(&state, "facing").and_then(Dir::parse).filter(|d| !matches!(d, Dir::Up | Dir::Down)) else {
        return false;
    };
    // `getFlapOffset`.
    let offset = if belt {
        match prop(&state, "shape") {
            Some("extended") => 0.5,
            Some("pulling") | Some("pushing") => -0.125,
            _ => 0.0,
        }
    } else {
        -0.0625
    };
    let flapness = value(nbt, draw.game_time(), draw.partial()).unwrap_or(0.0);
    let Some(model) = models.get(if belt { "belt_funnel_flap" } else { "funnel_flap" }, Dir::Up) else {
        return false;
    };
    let c = [0.5, 0.5, 0.5];
    draw.push();
    draw.rotate_about([0.0, 1.0, 0.0], horizontal_angle(facing.opposite()), c);
    draw.translate([X_OFFSET, 0.0, -offset]);
    for segment in 0..4 {
        draw.push();
        draw.rotate_about([1.0, 0.0, 0.0], angle(flapness, segment), PIVOT);
        let _ = draw.terrain_model(model, TerrainModelOptions::default());
        draw.pop();
        draw.translate([SEGMENT_STEP, 0.0, 0.0]);
    }
    draw.pop();
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_flap_settles_by_five_percent_a_tick() {
        let mut nbt = Compound::new();
        write(&mut nbt, 100, false);
        assert_eq!(value(&nbt, 100, 0.5), Some(1.0));
        let v = value(&nbt, 101, 0.0).unwrap();
        assert!((v - 1.0).abs() < 1e-6);
        let v = value(&nbt, 101, 1.0).unwrap();
        assert!((v - 0.95).abs() < 1e-6);
        write(&mut nbt, 100, true);
        let v = value(&nbt, 102, 1.0).unwrap();
        assert!((v + 0.9025).abs() < 1e-6);
    }

    #[test]
    fn flap_angles_follow_flapstuffs() {
        // Still at ±1 and 0; at 0.5 the first strip is at sin(π/2)·30·0.5 = 15°, inward halved.
        assert_eq!(angle(1.0, 0), 0.0);
        assert!(angle(0.0, 2).abs() < 1e-6);
        assert!((angle(0.5, 0) - 15.0).abs() < 1e-4);
        assert!((angle(-0.5, 0) + 7.5).abs() < 1e-4);
    }
}
