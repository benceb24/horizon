//! Steam engines' puffs (`SteamEngineBlockEntity.spawnParticles`, `SteamJetParticle`) and the
//! boiler's hiss (`BoilerData`'s `SoundPool`s), on the client.
//!
//! Each frame an engine is drawn ([`seen_engine`], from its block entity's submit) it reads the
//! angle of the shaft it drives as Create's `getTargetAngle` does; once a turn, where Create's
//! client tick sees the angle wrap, the engine puffs a jet of steam out of its cylinder and queues
//! a hiss on its boiler's side. The client tick ([`tick`]) adds the jets and plays each side's
//! pool every 2 ticks, at most 4 hisses at once (`SoundPool(4, 2)`).
//!
//! `SteamJetParticle` draws one quad along the jet; a mod particle is a billboard, so the port
//! puts its billboard at the middle of where Create's quad reaches (0.375 out along the jet, half
//! a block across) and keeps Create's 21 ticks and its 23 frames.

use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::{ClientHost, ModParticle, ParticleProvider, SoundPlay, SoundSource};

use super::rand::{self, add, centre, mul, normalize, offset, rotate_y, scale, sub};
use crate::kinetics::geometry::{Axis, Dir};

/// The client tick an engine was last drawn on, and its last angle (`prevAngle`).
struct Engine {
    prev: f32,
    drawn: u64,
}

#[derive(Default)]
struct State {
    engines: HashMap<[i32; 3], Engine>,
    /// Jets due: where, and the boiler side to hiss on (controller, facing).
    jets: Vec<([f64; 3], [i32; 3], Dir, [i32; 3])>,
    /// `BoilerData.pools`: per boiler and side, the engines queued and the ticks waited.
    pools: HashMap<([i32; 3], Dir), (Vec<[i32; 3]>, u32)>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

/// `AngleHelper.verticalAngle`.
fn vertical_angle(d: Dir) -> f64 {
    match d {
        Dir::Up => -90.0,
        Dir::Down => 90.0,
        _ => 0.0,
    }
}

/// `AngleHelper.horizontalAngle`: `toYRot`, negated on the X axis.
fn horizontal_angle(d: Dir) -> f64 {
    match d {
        Dir::South => 0.0,
        Dir::West => -90.0,
        Dir::North => 180.0,
        Dir::East => -270.0,
        _ => 0.0,
    }
}

/// `VecHelper.rotate(v, degrees, Axis.X)`.
fn rotate_x(v: [f64; 3], degrees: f64) -> [f64; 3] {
    let (s, c) = degrees.to_radians().sin_cos();
    [v[0], v[1] * c - v[2] * s, v[2] * c + v[1] * s]
}

/// `getTargetAngle` in degrees (Java's `%`: negative when the shaft turns backwards), or None
/// when the engine drives nothing that turns: its shaft isn't a powered shaft it powers, or runs
/// along the engine's facing.
fn target_angle(host: &dyn ClientHost, level: mod_api::LevelRef, pos: [i32; 3], facing: Dir, time: f64) -> Option<(f32, [i32; 3])> {
    let step = facing.normal();
    let shaft = [pos[0] + 2 * step[0], pos[1] + 2 * step[1], pos[2] + 2 * step[2]];
    if level.block(host, shaft).is_none_or(|b| b.id(host) != "create:powered_shaft") {
        return None;
    }
    let data = crate::kinetics::world::block_data(host, level, shaft)?;
    // `isPoweredBy(worldPosition) && engineEfficiency != 0`: the shaft's engine keys aren't in its
    // update tag, so on the client they count only when present; a turning shaft stands in.
    if data.get(&"EnginePos".into()).is_some()
        && (crate::fluids::get_pos(&data, "EnginePos") != Some(pos) || crate::kinetics::world::get_f32(&data, crate::fluids::steam::CAPACITY) == 0.0)
    {
        return None;
    }
    let speed = crate::kinetics::world::get_f32(&data, crate::kinetics::world::SPEED);
    if speed == 0.0 {
        return None;
    }
    let desc = crate::kinetics::world::describe_state(host, level.block_state(host, shaft)?)?;
    let axis = desc.axis;
    if axis == facing.axis() {
        return None;
    }
    let offset = crate::render::rotation_offset(&desc, axis, shaft);
    let mut angle = ((time * f64::from(crate::render::degrees_per_tick(speed)) + f64::from(offset)) % 360.0) as f32;
    if axis != Axis::Y && ((facing.axis() == Axis::X) ^ facing.positive()) {
        angle = -angle;
    }
    if axis == Axis::X && facing == Dir::Down {
        angle = -angle;
    }
    Some((angle, shaft))
}

/// A steam engine was drawn this frame (`time`: the animation clock in ticks).
pub fn seen_engine(host: &dyn ClientHost, pos: [i32; 3], time: f64) {
    let Some(level) = host.level(host.dimension()) else { return };
    let Some((normal, _)) = crate::fluids::steam::attachment(host, level, pos) else { return };
    let ticks = super::indicators::CLIENT_TICKS.load(std::sync::atomic::Ordering::Relaxed);
    let target = target_angle(host, level, pos, normal, time);
    let mut guard = STATE.lock().unwrap();
    let state = guard.get_or_insert_with(State::default);
    if state.engines.len() > 512 && !state.engines.contains_key(&pos) {
        return;
    }
    let engine = state.engines.entry(pos).or_insert(Engine { prev: 0.0, drawn: ticks });
    engine.drawn = ticks;
    let Some((target, _)) = target else { return };
    // `spawnParticles`: the angle a quarter turn on, wrapped (Java's `%`).
    let mut angle = target + if target < 0.0 { -105.0 } else { 285.0 };
    angle %= 360.0;
    let prev = engine.prev;
    engine.prev = angle;
    let wrapped = if angle >= 0.0 { prev > 180.0 && angle < 180.0 } else { prev < -180.0 && angle > -180.0 };
    if !wrapped {
        return;
    }
    let tank = [pos[0] - normal.normal()[0], pos[1] - normal.normal()[1], pos[2] - normal.normal()[2]];
    let Some(part) = crate::fluids::tank::controller_of(host, level, tank) else { return };
    let o = normalize(mul(offset([0.0; 3], 1.0), [1.0, 1.0, 0.0]));
    let jet = rotate_y(rotate_x(add([0.0, 0.0, 1.0], scale(o, 0.5)), vertical_angle(normal)), horizontal_angle(normal));
    let v = add(scale(jet, 0.5), centre(pos));
    let m = normalize(sub(jet, scale(normal.normal().map(f64::from), 0.75)));
    if state.jets.len() < 64 {
        state.jets.push((add(v, scale(m, 0.375)), part.pos, normal, pos));
    }
}

/// Every client tick: the jets due, the boilers' hisses, and forgetting engines not drawn lately.
pub fn tick(host: &mut dyn ClientHost) {
    let ticks = super::indicators::CLIENT_TICKS.load(std::sync::atomic::Ordering::Relaxed);
    let (jets, play) = {
        let mut guard = STATE.lock().unwrap();
        let state = guard.get_or_insert_with(State::default);
        state.engines.retain(|_, e| ticks.saturating_sub(e.drawn) <= 20);
        let jets = std::mem::take(&mut state.jets);
        for (_, controller, side, engine) in &jets {
            state.pools.entry((*controller, *side)).or_insert_with(|| (Vec::new(), 0)).0.push(*engine);
        }
        // `SoundPool.play`: every 2 ticks while something is queued, all of it when at most 4,
        // else 4 picked at random.
        let mut play = Vec::new();
        for ((controller, _), (queued, waited)) in state.pools.iter_mut() {
            if queued.is_empty() {
                continue;
            }
            *waited += 1;
            if *waited < 2 {
                continue;
            }
            *waited = 0;
            while queued.len() > 4 {
                queued.swap_remove(rand::int(queued.len() as u32) as usize);
            }
            play.extend(queued.drain(..).map(|e| (*controller, e)));
        }
        state.pools.retain(|_, (q, _)| !q.is_empty());
        (jets, play)
    };
    if let Some(options) = super::options("create:steam_jet") {
        for (at, ..) in jets {
            if host.add_particle(&options, at, [0.0; 3]) {
                super::probe::client_particle("create:steam_jet");
            }
        }
    }
    let Some(level) = host.level(host.dimension()) else { return };
    for (controller, engine) in play {
        // `BoilerData.sound`: louder alone, quieter with many engines (`attachedEngines`).
        let engines = crate::kinetics::world::block_data(&*host, level, controller)
            .as_ref()
            .and_then(crate::fluids::boiler::data)
            .map_or(1, |b| crate::kinetics::world::get_i32(b, "Engines"));
        let volume = 3.0 / (engines / 6).max(2) as f32;
        let pitch = 1.18 - rand::f32() * 0.25;
        let corner = engine.map(f64::from);
        let play = SoundPlay::at("minecraft:block.candle.extinguish", SoundSource::Blocks, corner).with_volume(volume).with_pitch(pitch);
        let _ = host.play_local_sound(&play, 0);
        super::probe::client_sound("minecraft:block.candle.extinguish");
        super::play_local(&*host, super::sounds::STEAM, centre(engine), volume / 16.0, 0.8);
        super::probe::client_sound("create:steam");
    }
}

/// `SteamJetParticle`: still, half a block across, its 23 frames over 21 ticks.
pub struct SteamJet;

impl ParticleProvider for SteamJet {
    fn tick(&self, p: &mut ModParticle) {
        if p.age == 1 {
            p.lifetime = 21;
            p.size = 0.375;
            p.rgba = [1.0; 4];
            p.previous = p.position;
        }
        p.velocity = [0.0; 3];
        // `setSpriteFromAge`: `age * (frames - 1) / lifetime`.
        p.frame = (p.age.max(0) as u32 * 22) / p.lifetime.max(1) as u32;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_jet_points_out_of_the_engine_the_way_it_faces() {
        // No random spread: (0, 0, 1) turned to face east points east, up points up.
        let east = rotate_y(rotate_x([0.0, 0.0, 1.0], vertical_angle(Dir::East)), horizontal_angle(Dir::East));
        assert!((east[0] - 1.0).abs() < 1e-9 && east[1].abs() < 1e-9 && east[2].abs() < 1e-9);
        let up = rotate_y(rotate_x([0.0, 0.0, 1.0], vertical_angle(Dir::Up)), horizontal_angle(Dir::Up));
        assert!((up[1] - 1.0).abs() < 1e-9);
    }
}
