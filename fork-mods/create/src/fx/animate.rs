//! `Block.animateTick` of Create's blocks that have one, on the client:
//!
//! - the lit blaze burner (`LitBlazeBurnerBlock`): smoke rising, a crackle now and then, lava
//!   sparks (soul specks for a soul flame);
//! - the blaze burner (`BlazeBurnerBlock`): a crackle now and then once it holds a blaze;
//! - the crushing wheels' gap (`CrushingWheelControllerBlock`, `valid`): crits.
//!
//! Vanilla's `ClientLevel.animateTick` picks 667 random blocks within 16 and 667 within 32 of the
//! player each tick, nearer ones more often, and animates what it lands on. The game has no hook
//! for it (ENGINE_REQUESTS P1b-1), so the port finds these blocks itself: one layer of the 33³
//! cube around the camera a tick ([`tick`]), and each block it knows is animated as often as
//! vanilla's picks would land on it.

use std::sync::Mutex;

use mod_api::{BlockState, ClientHost, SoundPlay, SoundSource};

use super::rand::{self, centre};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Lit,
    Burner,
    Gap,
}

#[derive(Default)]
struct State {
    /// The blocks found: position and kind.
    found: Vec<([i32; 3], Kind)>,
    /// The layer scanned next (0..33, from the bottom).
    layer: i32,
    keys: Option<[Option<mod_api::BlockKey>; 3]>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

const R: i32 = 16;

fn kind_of(keys: &[Option<mod_api::BlockKey>; 3], state: BlockState) -> Option<Kind> {
    let b = state.block();
    if Some(b) == keys[0] {
        Some(Kind::Lit)
    } else if Some(b) == keys[1] {
        Some(Kind::Burner)
    } else if Some(b) == keys[2] {
        Some(Kind::Gap)
    } else {
        None
    }
}

/// How many times vanilla's picks land on a block `d` away from the player's block in a tick, on
/// average: `nextInt(r) - nextInt(r)` on each axis, 667 picks within 16 and 667 within 32.
fn picks(d: [i32; 3]) -> f64 {
    let p = |r: i32| -> f64 { d.iter().map(|v| f64::from((r - v.abs()).max(0)) / f64::from(r * r)).product() };
    667.0 * (p(16) + p(32))
}

/// Every client tick: scan a layer, then animate what is known.
pub fn tick(host: &mut dyn ClientHost) {
    let Some(camera) = host.camera() else { return };
    let Some(level) = host.level(host.dimension()) else { return };
    let eye = camera.position.map(|v| v.floor() as i32);
    let found = {
        let mut guard = STATE.lock().unwrap();
        let state = guard.get_or_insert_with(State::default);
        let keys = *state.keys.get_or_insert_with(|| {
            ["create:lit_blaze_burner", "create:blaze_burner", "create:crushing_wheel_controller"]
                .map(|id| host.block_state_id(id).map(|s| s.block()))
        });
        let y = eye[1] - R + state.layer;
        state.layer = (state.layer + 1) % (2 * R + 1);
        state.found.retain(|(p, _)| p[1] != y && (0..3).all(|i| (p[i] - eye[i]).abs() <= R));
        for x in eye[0] - R..=eye[0] + R {
            for z in eye[2] - R..=eye[2] + R {
                let pos = [x, y, z];
                if let Some(kind) = level.block_state(&*host, pos).and_then(|s| kind_of(&keys, s))
                    && state.found.len() < 256
                {
                    state.found.push((pos, kind));
                }
            }
        }
        state.found.clone()
    };
    for (pos, kind) in found {
        let mut times = picks([pos[0] - eye[0], pos[1] - eye[1], pos[2] - eye[2]]);
        while times > 0.0 {
            if times >= 1.0 || f64::from(rand::f32()) < times {
                animate(host, level, pos, kind);
            }
            times -= 1.0;
        }
    }
}

fn crackle(host: &mut dyn ClientHost, pos: [i32; 3], volume: f32) {
    let play = SoundPlay::at("minecraft:block.campfire.crackle", SoundSource::Blocks, centre(pos))
        .with_volume(volume)
        .with_pitch(rand::f32() * 0.7 + 0.6);
    let _ = host.play_local_sound(&play, 0);
    super::probe::client_sound("minecraft:block.campfire.crackle");
}

fn particle(host: &mut dyn ClientHost, id: &'static str, at: [f64; 3], v: [f64; 3]) {
    if let Some(options) = super::options(id)
        && host.add_particle(&options, at, v)
    {
        super::probe::client_particle(id);
    }
}

/// `random.nextBoolean() ? 1 : -1`.
fn sign() -> f64 {
    if rand::int(2) == 0 { 1.0 } else { -1.0 }
}

fn animate(host: &mut dyn ClientHost, level: mod_api::LevelRef, pos: [i32; 3], kind: Kind) {
    let p = pos.map(f64::from);
    match kind {
        Kind::Lit => {
            // `addAlwaysVisibleParticle(LARGE_SMOKE)` rising out of the cage.
            let at = [
                p[0] + 0.5 + rand::f64() / 3.0 * sign(),
                p[1] + rand::f64() + rand::f64(),
                p[2] + 0.5 + rand::f64() / 3.0 * sign(),
            ];
            particle(host, "minecraft:large_smoke", at, [0.0, 0.07, 0.0]);
            if rand::int(10) == 0 {
                crackle(host, pos, 0.25 + rand::f32() * 0.25);
            }
            let soul = level.block_property(&*host, pos, "flame_type").as_deref() == Some("soul");
            if soul {
                if rand::int(8) == 0 {
                    let at = [p[0] + 0.5 + rand::f64() / 4.0 * sign(), p[1] + 0.3 + rand::f64() / 2.0, p[2] + 0.5 + rand::f64() / 4.0 * sign()];
                    particle(host, "minecraft:soul", at, [0.0, rand::f64() * 0.04 + 0.04, 0.0]);
                }
            } else if rand::int(5) == 0 {
                let v = [f64::from(rand::f32() / 2.0), 5.0e-5, f64::from(rand::f32() / 2.0)];
                particle(host, "minecraft:lava", centre(pos), v);
            }
        }
        Kind::Burner => {
            // `BlazeBurnerBlock.animateTick`: at least smouldering.
            if rand::int(10) == 0 {
                let heat = level.block_property(&*host, pos, "blaze").unwrap_or_default();
                if !heat.is_empty() && heat != "none" {
                    crackle(host, pos, 0.5 + rand::f32());
                }
            }
        }
        Kind::Gap => {
            // `CrushingWheelControllerBlock.animateTick`: a crit anywhere in the gap while valid.
            if level.block_property(&*host, pos, "valid").as_deref() == Some("true") {
                let at = [p[0] + f64::from(rand::f32()), p[1] + f64::from(rand::f32()), p[2] + f64::from(rand::f32())];
                particle(host, "minecraft:crit", at, [0.0; 3]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::picks;

    #[test]
    fn vanilla_picks_the_players_own_block_most() {
        // 667 / 16³ + 667 / 32³ at the player; nothing 32 blocks off on an axis.
        assert!((picks([0, 0, 0]) - (667.0 / 4096.0 + 667.0 / 32768.0)).abs() < 1e-9);
        assert!(picks([5, 0, 0]) < picks([1, 0, 0]));
        assert_eq!(picks([32, 0, 0]), 0.0);
    }
}
