//! `Block.animateTick` of Create's blocks that have one, on the client:
//!
//! - the lit blaze burner (`LitBlazeBurnerBlock`): smoke rising, a crackle now and then, lava
//!   sparks (soul specks for a soul flame);
//! - the blaze burner (`BlazeBurnerBlock`): a crackle now and then once it holds a blaze;
//! - the crushing wheels' gap (`CrushingWheelControllerBlock`, `valid`): crits.
//!
//! The engine's `block_animate_tick` hook hears each of vanilla's `ClientLevel.animateTick` picks
//! (667 random blocks within 16 and 667 within 32 of the camera's block a tick) that lands on one
//! of these blocks, so each is animated as often as vanilla would: [`AnimatePart`], attached to the
//! three blocks by [`register`].

use mod_api::{BlockAnimateTickEvent, BlockPart, ClientHost, Registrar, SoundPlay, SoundSource};

use super::rand::{self, centre};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Lit,
    Burner,
    Gap,
}

/// `Block.animateTick` of one of the three blocks.
struct AnimatePart(Kind);

#[mod_api::horizon_part]
impl BlockPart for AnimatePart {
    fn block_animate_tick(&self, host: &mut dyn ClientHost, event: &mut BlockAnimateTickEvent) {
        let Some(level) = host.level(host.dimension()) else { return };
        let p = event.pos;
        animate(host, level, [p.x, p.y, p.z], self.0);
    }
}

/// Attaches [`AnimatePart`] to the lit burner, the burner and the crushing wheels' gap.
pub fn register(registrar: &mut dyn Registrar) {
    for (id, kind) in [
        ("create:lit_blaze_burner", Kind::Lit),
        ("create:blaze_burner", Kind::Burner),
        ("create:crushing_wheel_controller", Kind::Gap),
    ] {
        let key = registrar.block_key(id);
        registrar.block_part(key, AnimatePart(kind));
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
