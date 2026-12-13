//! Rotation indicators (`KineticEffectHandler.spawnRotationIndicators`, `RotationIndicatorParticle`):
//! two ticks after a player places a turning kinetic block (`KineticBlock.setPlacedBy`), twenty
//! sparks circle its axis, shrinking or growing from the block's initial radius to its target
//! one, in the colour of its speed level; only a player wearing goggles sees them.
//!
//! Create's server sends them as particles with their own data; a mod's particle type can't go
//! over the network here, so the server stamps the block entity's synced data instead
//! ([`INDICATE`], the game time) and each client that sees the stamp change spawns the sparks.
//! A spark's `RotationIndicatorParticleData` (speed, radii, axis) can't ride in its spawn velocity
//! (the game scales that as vanilla's `Particle` constructor does): the client notes it by spawn
//! position ([`SPAWNED`], cleared each client tick, as the air stream does) and the provider packs
//! it into its state on the first tick: `[x * 256 + axis * 64 + speed + 30, y * 4 + target, z,
//! radius]` with the block's coordinates, the target radius's index and the current radius.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use mod_api::{LevelRef, ModParticle, ParticleProvider, ServerHost};

use crate::kinetics::geometry::Axis;
use crate::kinetics::world as kw;

/// Sparks waiting for their block's second tick: (dimension, position, game time due).
static PENDING: Mutex<Vec<(String, [i32; 3], i64)>> = Mutex::new(Vec::new());
/// The client's tick count (`AnimationTickHolder.getTicks`), set by the client tick.
pub static CLIENT_TICKS: AtomicU64 = AtomicU64::new(0);
/// Whether the local player wears goggles, set by the client tick.
pub static GOGGLES: AtomicBool = AtomicBool::new(false);
/// The sparks the client added lately: spawn position, (particle speed, initial radius, target
/// radius index, axis), client tick. A spark's first tick can come a client tick or two after it
/// was added, so entries stay for a few ticks.
pub static SPAWNED: Mutex<Vec<([f64; 3], (f64, f64, f64, f64), u64)>> = Mutex::new(Vec::new());

/// Drop the entries older than a few client ticks (the client tick calls it).
pub fn forget_spawned(now: u64) {
    SPAWNED.lock().unwrap().retain(|e| e.2 + 4 >= now);
}

/// `getParticleTargetRadius` values, by the index a spark keeps.
const TARGETS: [f64; 4] = [0.35, 0.65, 0.85, 1.125];

/// `KineticBlock.setPlacedBy` → `queueRotationIndicators`: spawn in two ticks.
pub fn placed(host: &mut dyn ServerHost, event: &mod_api::EntityPlaceEvent) {
    if event.placer.is_none() {
        return;
    }
    let Some(player) = host.players().acting_player() else { return };
    let Some(level) = player.level(&*host) else { return };
    // The block may not be in the level yet: the spawn checks it is a turning kinetic one.
    queue(host, level, [event.pos.x, event.pos.y, event.pos.z]);
}

/// `KineticEffectHandler.queueRotationIndicators`: the sparks in two ticks (a block queued again
/// before then waits from now, as Create's countdown restarts).
pub fn queue(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) {
    let due = level.game_time(host).unwrap_or(0) + 2;
    let dim = level.dimension_id();
    let mut pending = PENDING.lock().unwrap();
    pending.retain(|(d, p, _)| !(d == dim && *p == pos));
    if pending.len() < 256 {
        pending.push((dim.to_owned(), pos, due));
    }
}

/// A block's speed is written (`kinetics::world`): a generator turning on its own whose speed
/// changes level (`GeneratingKineticBlockEntity.updateGeneratedRotation`: `!hasSource()` and the
/// `SpeedLevel` differs) queues its sparks.
pub fn speed_written(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3], before: f32, after: f32, own_source: bool) {
    if !own_source || before == after || speed_level(before) == speed_level(after) {
        return;
    }
    // Only a generator's own speed (`GeneratingKineticBlockEntity`): a block just put down is
    // written once without a source before the network reaches it.
    let generator = level
        .block_state(host, pos)
        .and_then(|s| crate::kinetics::world::describe_state(host, s))
        .is_some_and(|d| d.generator != crate::kinetics::kinds::Generator::None);
    if generator {
        queue(host, level, pos);
    }
}

/// The level's tick: the sparks now due.
pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef) {
    let now = level.game_time(&*host).unwrap_or(0);
    let due: Vec<[i32; 3]> = {
        let mut pending = PENDING.lock().unwrap();
        if pending.is_empty() {
            return;
        }
        let dim = level.dimension_id();
        let mut out = Vec::new();
        pending.retain(|(d, pos, at)| {
            if d != dim {
                return true;
            }
            if *at <= now {
                out.push(*pos);
            }
            *at > now
        });
        out
    };
    for pos in due {
        spawn(host, level, pos);
    }
}

/// `IRotate.SpeedLevel`: (colour, particle speed) of a speed (Create's default thresholds: medium
/// 30 rpm, fast 100).
pub fn speed_level(speed: f32) -> Option<(u32, f32)> {
    let s = speed.abs();
    if s >= 100.0 {
        Some((0xFF55FF, 30.0))
    } else if s >= 30.0 {
        Some((0x0084FF, 20.0))
    } else if s >= 1.0 {
        Some((0x22FF22, 10.0))
    } else {
        None
    }
}

/// `getParticleInitialRadius`, `getParticleTargetRadius` of the block.
fn radii(id: &str, desc: &crate::kinetics::kinds::Desc) -> (f32, f32) {
    if desc.is_large_cog() {
        (1.0, 1.125)
    } else if id == "create:crushing_wheel" {
        (0.75, 1.125)
    } else if id == "create:mechanical_crafter" {
        (0.75, 0.85)
    } else if id == "create:gantry_shaft" {
        (0.25, 0.35)
    } else {
        (0.75, 0.65)
    }
}

fn axis_index(a: Axis) -> f64 {
    match a {
        Axis::X => 0.0,
        Axis::Y => 1.0,
        Axis::Z => 2.0,
    }
}

/// The block entity key the server stamps (synced to clients).
pub const INDICATE: &str = "HorizonIndicate";

/// `spawnRotationIndicators` on the server: stamp the block entity for its clients.
fn spawn(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    let Some(speed) = kw::block_data(&*host, level, pos).map(|d| kw::get_f32(&d, kw::SPEED)) else { return };
    if speed_level(speed).is_none() {
        return;
    }
    let Some(entity) = host.block_entity(level, pos) else { return };
    let mut data = mod_api::Compound::new();
    data.insert(INDICATE.into(), mod_api::Tag::Long(level.game_time(&*host).unwrap_or(0).max(1)));
    if entity.merge_data(host, data).is_ok() {
        crate::features::shared().kinetics.sync(level.dimension_id(), pos);
        super::probe::server_particle("create:rotation_indicator", 20);
    }
}

/// The client's sparks for a stamp it just saw: twenty at the block's centre.
pub fn sparks(host: &mut dyn mod_api::ClientHost, pos: [i32; 3], speed: f32) {
    let Some((_, particle_speed)) = speed_level(speed) else { return };
    let Some(level) = host.level(host.dimension()) else { return };
    let id = level.block(&*host, pos).map(|b| b.id(&*host)).unwrap_or_default();
    let desc = {
        let prop = |k: &str| level.block_property(&*host, pos, k);
        crate::kinetics::kinds::describe(id.strip_prefix("create:").unwrap_or(&id), &prop)
    };
    let Some(desc) = desc else { return };
    let (r1, r2) = radii(&id, &desc);
    let Some(options) = super::options("create:rotation_indicator") else { return };
    let target = TARGETS.iter().position(|t| (t - f64::from(r2)).abs() < 1e-3).unwrap_or(1) as f64;
    let at = super::rand::centre(pos);
    let now = CLIENT_TICKS.load(Ordering::Relaxed);
    SPAWNED.lock().unwrap().push((at, (f64::from(particle_speed * speed.signum()), f64::from(r1), target, axis_index(desc.axis)), now));
    for _ in 0..20 {
        if host.add_particle(&options, at, [0.0; 3]) {
            super::probe::client_particle("create:rotation_indicator");
        }
    }
}

fn mix(a: u32, b: u32, t: f32) -> [f32; 3] {
    super::rand::mix_colors(a, b, t)
}

fn rgb(c: u32) -> [f32; 3] {
    [((c >> 16) & 255) as f32 / 255.0, ((c >> 8) & 255) as f32 / 255.0, (c & 255) as f32 / 255.0]
}

/// `VecHelper.rotate(v, degrees, axis)`.
fn rotate(v: [f64; 3], degrees: f64, axis: u8) -> [f64; 3] {
    let (s, c) = degrees.to_radians().sin_cos();
    match axis {
        0 => [v[0], v[1] * c - v[2] * s, v[2] * c + v[1] * s],
        1 => [v[0] * c + v[2] * s, v[1], v[2] * c - v[0] * s],
        _ => [v[0] * c - v[1] * s, v[0] * s + v[1] * c, v[2]],
    }
}

/// `RotationIndicatorParticle`.
pub struct Indicator;

impl ParticleProvider for Indicator {
    fn tick(&self, p: &mut ModParticle) {
        if p.age == 1 {
            if !GOGGLES.load(Ordering::Relaxed) {
                // `isVisible`: drawn only for a player wearing goggles.
                super::probe::client_particle("create:rotation_indicator.hidden");
                p.removed = true;
                return;
            }
            let found = SPAWNED.lock().unwrap().iter().rev().find(|e| e.0 == p.position).map(|e| e.1);
            let Some((speed, r1, target, axis)) = found else {
                super::probe::client_particle("create:rotation_indicator.lost");
                p.removed = true;
                return;
            };
            super::probe::client_particle("create:rotation_indicator.ticked");
            let b = p.position.map(|c| c.floor());
            p.state = [b[0] * 256.0 + axis * 64.0 + speed + 30.0, b[1] * 4.0 + target, b[2], r1];
            // `quadSize *= 0.75` (SimpleAnimatedParticle's 0.1 to 0.2), lifetime 10 + 0..31. Each
            // spark draws its own: the lifetime is what spreads the twenty along the arc (the
            // angle slows by `age * age / lifetime`), so they are seeded from the random start
            // the engine gave each one (velocity and lifetime), not from the shared spawn point.
            let seed = p.velocity[0] * 12.9898 + p.velocity[1] * 78.233 + p.velocity[2] * 37.719 + f64::from(p.lifetime) * 0.618;
            let r = |k: f64| ((seed * 1000.0 + k).sin() * 43758.5453).fract().abs();
            p.size = 0.1 * (r(1.0) as f32 * 0.5 + 0.5) * 2.0 * 0.75;
            p.lifetime = 10 + (r(2.0) * 32.0) as i32;
        }
        // Unpack the state (`div_euclid`: negative coordinates too).
        let code = p.state[0].rem_euclid(256.0);
        let origin = [
            p.state[0].div_euclid(256.0) + 0.5,
            p.state[1].div_euclid(4.0) + 0.5,
            p.state[2] + 0.5,
        ];
        let axis = (code / 64.0).floor() as u8;
        let speed = code.rem_euclid(64.0).round() - 30.0;
        let r2 = TARGETS[(p.state[1].rem_euclid(4.0).round() as usize).min(3)];
        p.velocity = [0.0; 3];
        let level = speed.abs();
        let colour = if level >= 30.0 { 0xFF55FF } else if level >= 20.0 { 0x0084FF } else { 0x22FF22 };
        // `move`: the angle by the client's clock, slowing over its life.
        let time = CLIENT_TICKS.load(Ordering::Relaxed) as f64;
        let (age, life) = (f64::from(p.age), f64::from(p.lifetime.max(1)));
        let mut angle = (time * speed) % 360.0 - speed / 2.0 * age * (age / life);
        if speed < 0.0 && axis == 1 {
            angle += 180.0;
        }
        let radius = p.state[3];
        let offset = if axis == 1 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
        let v = rotate([offset[0] * radius, offset[1] * radius, offset[2] * radius], angle, axis);
        p.position = [origin[0] + v[0], origin[1] + v[1], origin[2] + v[2]];
        if p.age == 1 {
            p.previous = p.position;
        }
        if p.age == 5 {
            let d = (0..3).map(|i| (p.position[i] - origin[i]).powi(2)).sum::<f64>().sqrt();
            super::probe::client_particle(if d < 1.5 { "create:rotation_indicator.near" } else { "create:rotation_indicator.far" });
        }
        // `tick`: the radius eases to the target.
        p.state[3] = radius + (r2 - radius) * 0.1;
        // `SimpleAnimatedParticle`: half white at first; past half its life it fades out and
        // its colour eases to the speed's.
        if p.age == 1 {
            let c = mix(colour, 0xFFFFFF, 0.5);
            p.rgba = [c[0], c[1], c[2], 1.0];
        }
        let half = p.lifetime / 2;
        if p.age > half {
            p.rgba[3] = 1.0 - (p.age - half) as f32 / p.lifetime as f32;
            let f = rgb(colour);
            for i in 0..3 {
                p.rgba[i] += (f[i] - p.rgba[i]) * 0.2;
            }
        }
        // `setSpriteFromAge`.
        p.frame = (p.age.max(0) as u32 * 7) / p.lifetime.max(1) as u32;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speed_levels_follow_creates_thresholds() {
        assert_eq!(speed_level(0.5), None);
        assert_eq!(speed_level(16.0), Some((0x22FF22, 10.0)));
        assert_eq!(speed_level(-32.0), Some((0x0084FF, 20.0)));
        assert_eq!(speed_level(128.0), Some((0xFF55FF, 30.0)));
    }

    #[test]
    fn a_quarter_turn_about_x_takes_up_to_south() {
        let v = rotate([0.0, 1.0, 0.0], 90.0, 0);
        assert!((v[1]).abs() < 1e-9 && (v[2] - 1.0).abs() < 1e-9);
    }
}
