//! A fan's air stream (`AirCurrent.tick` on the client, `AirFlowParticle`): pale wisps drift
//! along the current, slowing towards its end, coloured and trailing smoke, flames or bubbles
//! where a catalyst makes the air process items (`FanProcessingType.morphAirFlow`).
//!
//! The server keeps each fan's current in its block entity data ([`AIR`]: pushing or not, then
//! one processing kind per block, synced when it changes). The client spawns `create:air_flow`
//! particles at the fan, and their provider moves them along the fan they came from: a
//! provider tick has no world, so the fans' currents are kept in [`FANS`] by the client tick, a
//! new particle finds its fan by where it was spawned ([`PENDING`]), and the extra particles a
//! wisp throws off go through [`EXTRA`] for the client tick to add.

use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::{Compound, ModParticle, ParticleProvider, Tag};

use crate::processing::fan::Kind;

/// The fan's current in its data: `[pushing, kind of block 1, kind of block 2, ...]` (0 none,
/// 1 splashing, 2 smoking, 3 blasting, 4 haunting).
pub const AIR: &str = "HorizonAir";

fn code(k: Option<Kind>) -> i32 {
    match k {
        None => 0,
        Some(Kind::Splashing) => 1,
        Some(Kind::Smoking) => 2,
        Some(Kind::Blasting) => 3,
        Some(Kind::Haunting) => 4,
    }
}

fn kind(code: i32) -> Option<Kind> {
    match code {
        1 => Some(Kind::Splashing),
        2 => Some(Kind::Smoking),
        3 => Some(Kind::Blasting),
        4 => Some(Kind::Haunting),
        _ => None,
    }
}

/// Keeps the fan's current in its data; true when it changed (the caller syncs it).
pub fn store(nbt: &mut Compound, pushing: bool, kinds: &[Option<Kind>]) -> bool {
    let mut v = Vec::with_capacity(kinds.len() + 1);
    v.push(i32::from(pushing));
    v.extend(kinds.iter().map(|k| code(*k)));
    let tag = Tag::IntArray(v);
    if nbt.get(&AIR.into()) == Some(&tag) {
        return false;
    }
    nbt.insert(AIR.into(), tag);
    true
}

/// A fan stopped: its current is gone. True when it had one.
pub fn clear(nbt: &mut Compound) -> bool {
    nbt.remove(&AIR.into()).is_some()
}

/// A fan's current as the client reads it.
#[derive(Clone, Debug, PartialEq)]
pub struct Fan {
    /// The fan's facing (`AirCurrent.direction`).
    pub dir: [i32; 3],
    pub pushing: bool,
    /// One per block of the current, nearest first.
    pub kinds: Vec<Option<Kind>>,
}

/// Reads a fan's current from its synced data and facing.
pub fn read(nbt: &Compound, dir: [i32; 3]) -> Option<Fan> {
    let Some(Tag::IntArray(v)) = nbt.get(&AIR.into()) else { return None };
    let (&pushing, rest) = v.split_first()?;
    if rest.is_empty() {
        return None;
    }
    Some(Fan { dir, pushing: pushing != 0, kinds: rest.iter().map(|c| kind(*c)).collect() })
}

/// Every fan the client knows a current of, by position.
pub static FANS: Mutex<Option<HashMap<[i32; 3], Fan>>> = Mutex::new(None);
/// Particles spawned this tick and not ticked yet: where, and which fan.
pub static PENDING: Mutex<Vec<([f64; 3], [i32; 3])>> = Mutex::new(Vec::new());
/// Particles wisps threw off (`spawnExtraParticle`): type, position, velocity.
pub static EXTRA: Mutex<Vec<(&'static str, [f64; 3], [f64; 3])>> = Mutex::new(Vec::new());

/// Where a fan's wisps start (`AirCurrent.tick`): half a block out when pushing, past the far end
/// when pulling.
pub fn spawn_point(pos: [i32; 3], fan: &Fan) -> [f64; 3] {
    let offset = if fan.pushing { 0.5 } else { fan.kinds.len() as f64 + 0.5 };
    std::array::from_fn(|i| f64::from(pos[i]) + 0.5 + f64::from(fan.dir[i]) * offset)
}

/// A number in [0, 1) from a particle's own state, so its randomness needs no host.
fn rand01(p: &mut ModParticle) -> f32 {
    // Kept in state[3]'s low bits: an xorshift seeded from the spawn position.
    let mut x = p.state[3].to_bits() | 1;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    p.state[3] = f64::from_bits(x & 0x000F_FFFF_FFFF_FFFF | 0x3FF0_0000_0000_0000);
    ((x >> 40) as f32) / (1u64 << 24) as f32
}

/// `AirFlowParticle`.
pub struct AirFlow;

impl ParticleProvider for AirFlow {
    fn tick(&self, p: &mut ModParticle) {
        if p.age <= 1 {
            // The constructor: find the fan, nudge the wisp off its spawn point by up to a
            // quarter, pale and faint, the last frame, 40 ticks.
            let fan_pos = {
                let mut pending = PENDING.lock().unwrap();
                match pending.iter().position(|(at, _)| *at == p.position) {
                    Some(i) => Some(pending.swap_remove(i).1),
                    None => None,
                }
            };
            let Some(fan_pos) = fan_pos else {
                p.removed = true;
                return;
            };
            p.state[0] = f64::from(fan_pos[0]);
            p.state[1] = f64::from(fan_pos[1]);
            p.state[2] = f64::from(fan_pos[2]);
            p.state[3] = f64::from_bits((p.position[0].to_bits() ^ p.position[2].to_bits().rotate_left(17)) | 1);
            let jitter: [f64; 3] = std::array::from_fn(|_| (f64::from(rand01(p)) - 0.5) * 0.5);
            p.position = std::array::from_fn(|i| p.position[i] + jitter[i]);
            p.previous = p.position;
            p.size = 0.1 * (rand01(p) * 0.5 + 0.5) * 2.0 * 0.75;
            p.lifetime = 40;
            p.rgba = [0xEE as f32 / 255.0, 0xEE as f32 / 255.0, 0xEE as f32 / 255.0, 0.25];
            p.frame = 7 * 7 / 8;
            return;
        }
        let fan_pos = [p.state[0] as i32, p.state[1] as i32, p.state[2] as i32];
        let fan = FANS.lock().unwrap().as_ref().and_then(|f| f.get(&fan_pos).cloned());
        let Some(fan) = fan else {
            p.removed = true;
            return;
        };
        let max = fan.kinds.len() as f64;
        let dir = fan.dir.map(f64::from);
        let centre = fan_pos.map(|v| f64::from(v) + 0.5);
        // `airCurrent.bounds.inflate(0.25)`: the fan's face out to the current's end.
        let ends: [[f64; 3]; 2] = [
            std::array::from_fn(|i| centre[i] + dir[i] * 0.5),
            std::array::from_fn(|i| centre[i] + dir[i] * (0.5 + max)),
        ];
        let inside = (0..3).all(|i| {
            let (lo, hi) = if dir[i] != 0.0 {
                (ends[0][i].min(ends[1][i]), ends[0][i].max(ends[1][i]))
            } else {
                (centre[i] - 0.5, centre[i] + 0.5)
            };
            p.position[i] >= lo - 0.25 && p.position[i] <= hi + 0.25
        });
        if !inside {
            p.removed = true;
            return;
        }
        let sign = if fan.pushing { 1.0 } else { -1.0 };
        let distance = (0..3).map(|i| ((p.position[i] - centre[i]) * dir[i]).powi(2)).sum::<f64>().sqrt() - 0.5;
        if distance > max + 1.0 || distance < -0.25 {
            p.removed = true;
            return;
        }
        let k = (max - (distance - 1.0)) * 0.5;
        let motion: [f64; 3] = std::array::from_fn(|i| dir[i] * 0.125 * sign * k);
        let at = distance.floor().max(0.0) as usize;
        match fan.kinds.get(at.min(fan.kinds.len().saturating_sub(1))).copied().flatten() {
            None => {
                p.rgba = [0xEE as f32 / 255.0, 0xEE as f32 / 255.0, 0xEE as f32 / 255.0, 0.25];
                let index = (distance / max * 8.0 + f64::from((rand01(p) * 4.0).floor())).clamp(0.0, 7.0) as u32;
                p.frame = index * 7 / 8;
            }
            Some(kind) => {
                morph(p, kind, motion);
                p.frame = ((rand01(p) * 3.0) as u32) * 7 / 8;
            }
        }
        p.velocity = motion;
        p.position = std::array::from_fn(|i| p.position[i] + motion[i]);
    }
}

/// `FanProcessingType.morphAirFlow`: the colour of processing air and what it throws off.
fn morph(p: &mut ModParticle, kind: Kind, motion: [f64; 3]) {
    let (a, b, alpha, extras): (u32, u32, f32, [(&'static str, f32, f64); 2]) = match kind {
        Kind::Blasting => (0xFF_4400, 0xFF_8855, 0.5, [("minecraft:flame", 0.03125, 0.25), ("lava", 0.0625, 0.25)]),
        Kind::Haunting => (0x00_0000, 0x12_6568, 1.0, [("minecraft:soul_fire_flame", 0.0078125, 0.125), ("minecraft:smoke", 0.03125, 0.125)]),
        Kind::Smoking => (0x00_0000, 0x55_5555, 1.0, [("minecraft:smoke", 0.03125, 0.125), ("minecraft:large_smoke", 0.03125, 0.125)]),
        Kind::Splashing => (0x44_99FF, 0x22_77FF, 1.0, [("minecraft:bubble", 0.03125, 0.125), ("minecraft:bubble_pop", 0.03125, 0.125)]),
    };
    let rgb = super::rand::mix_colors(a, b, rand01(p));
    p.rgba = [rgb[0], rgb[1], rgb[2], alpha];
    for (id, chance, speed) in extras {
        if rand01(p) < chance {
            let mut extra = EXTRA.lock().unwrap();
            if extra.len() < 256 {
                // `spawnExtraParticle` moves with the wisp's velocity of the last tick.
                let v = if p.velocity == [0.0; 3] { motion } else { p.velocity };
                extra.push((id, p.position, v.map(|c| c * speed)));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fan_current_round_trips_through_its_data() {
        let mut nbt = Compound::new();
        let kinds = [None, Some(Kind::Smoking), Some(Kind::Smoking)];
        assert!(store(&mut nbt, false, &kinds));
        assert!(!store(&mut nbt, false, &kinds), "unchanged data isn't synced again");
        let fan = read(&nbt, [0, 0, 1]).unwrap();
        assert!(!fan.pushing);
        assert_eq!(fan.kinds, kinds);
        // Pulling: wisps start beyond the current's end, 3.5 blocks out.
        assert_eq!(spawn_point([0, 0, 0], &fan), [0.5, 0.5, 4.0]);
    }
}
