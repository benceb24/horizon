//! The cuckoo clock (`kinetics/clock`): `CuckooClockBlock`, `CuckooClockBlockEntity`,
//! `CuckooClockRenderer`.
//!
//! - A kinetic block with one shaft at its back (`hasShaftTowards`: the facing's opposite) and a
//!   stress impact of 1.
//! - While turning, its hands show the time of day (`moveHands`): `hours = (dayTime / 1000 + 6) % 24`.
//!   Outside natural dimensions the time is the day time times 24, so the hands spin.
//! - In a natural dimension a pig comes out at noon (12:00–12:04) and a creeper at dusk
//!   (18:32–18:35). The mysterious clock's creeper is a surprise: at step 50 it breaks the clock
//!   and explodes (power 3).
//!
//! Differences: Create chases the hands to their target (`chase(0.2, EXP)`); here they sit on
//! it, and a stopped clock shows 12:00 instead of the time it stopped at. The server plays the ticking and the show's sounds, so everyone near hears them.

use mod_api::{
    BlockEntitySubmitEvent, BlockEntityTickEvent, BlockUpdateFlags, ClientHost, ExplosionInteraction, ServerHost,
    SoundSource, Tag, TerrainModelOptions,
};

use crate::features::{KineticBlock, Part};
use crate::kinetics::geometry::{Axis, Dir};
use crate::kinetics::kinds::{Desc, Look};
use crate::kinetics::world::{self as kw, SPEED};

/// The show playing (`Animation`): 0 none, 1 pig, 2 creeper, 3 surprise.
pub const ANIMATION: &str = "HorizonAnimation";
/// The game time the show started (for the client's drawing).
pub const START: &str = "HorizonAnimationStart";
/// The show's step on the server (`animationProgress`), counted each tick.
pub const PROGRESS: &str = "HorizonAnimationProgress";

const NONE: i32 = 0;
const PIG: i32 = 1;
const CREEPER: i32 = 2;
const SURPRISE: i32 = 3;

pub static KINETIC: [KineticBlock; 2] = [clock("cuckoo_clock"), clock("mysterious_cuckoo_clock")];

const fn clock(path: &'static str) -> KineticBlock {
    KineticBlock { path, describe, ticks: true, tick: Some(tick), sync: &[ANIMATION, START], draw: Some(draw) }
}

/// The hands, doors and figures (`AllPartialModels.CUCKOO_*`), facing east in their files.
pub const PARTS: [Part; 6] = [
    ("cuckoo_hour_hand", "create:block/cuckoo_clock/hour_hand", Dir::East),
    ("cuckoo_minute_hand", "create:block/cuckoo_clock/minute_hand", Dir::East),
    ("cuckoo_left_door", "create:block/cuckoo_clock/left_door", Dir::East),
    ("cuckoo_right_door", "create:block/cuckoo_clock/right_door", Dir::East),
    ("cuckoo_pig", "create:block/cuckoo_clock/pig", Dir::East),
    ("cuckoo_creeper", "create:block/cuckoo_clock/creeper", Dir::East),
];

fn describe(prop: &dyn Fn(&str) -> Option<String>) -> Option<Desc> {
    let facing = Dir::parse(&prop("facing")?)?;
    let axis: Axis = facing.axis();
    Some(Desc { look: Look::ShaftHalves, impact: 1.0, ..Desc::new(axis, facing.opposite().bit()) })
}

/// The hour and minute of the day (`tick`): `natural` is whether the dimension is.
fn time(day_time: i64, natural: bool) -> (i32, i32) {
    let day = (day_time * if natural { 1 } else { 24 }).rem_euclid(24000) as i32;
    ((day / 1000 + 6) % 24, day % 1000 * 60 / 1000)
}

/// The natural dimensions (`dimensionType().natural()`): the overworld.
fn natural(dim: &str) -> bool {
    dim == "minecraft:overworld"
}

fn tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
    *event.reply = mod_api::BlockEntityTickReply::Unchanged;
    if kw::get_f32(&event.entity.nbt, SPEED) == 0.0 {
        return;
    }
    let Some(level) = host.level(host.dimension()) else { return };
    let dim = level.dimension_id();
    if !natural(&dim) {
        return;
    }
    let pos = event.pos;
    let now = level.game_time(&*host).unwrap_or_default();
    let (hours, minutes) = time(level.day_time(&*host).unwrap_or_default(), true);
    let at = pos.map(|v| f64::from(v) + 0.5);
    let sound = |host: &mut dyn ServerHost, id: &str, volume: f32, pitch: f32| {
        let _ = level.play_sound(host, id, at, SoundSource::Blocks, volume, pitch);
    };
    let nbt = &mut event.entity.nbt;
    let animation = kw::get_i32(nbt, ANIMATION);
    if animation == NONE {
        if now % 32 == 0 {
            sound(host, "minecraft:block.note_block.hat", 0.0625, 2.0);
        } else if now % 16 == 0 {
            sound(host, "minecraft:block.note_block.hat", 0.0625, 1.5);
        }
        let start = if hours == 12 && minutes < 5 {
            PIG
        } else if hours == 18 && minutes < 36 && minutes > 31 {
            CREEPER
        } else {
            return;
        };
        let id = level
            .block_state(&*host, pos)
            .and_then(|s| host.block_state_string(s))
            .and_then(|s| s.split('[').next().map(str::to_owned))
            .unwrap_or_default();
        let start = if start == CREEPER && id == "create:mysterious_cuckoo_clock" { SURPRISE } else { start };
        nbt.insert(ANIMATION.into(), Tag::Int(start));
        nbt.insert(START.into(), Tag::Long(now));
        nbt.insert(PROGRESS.into(), Tag::Int(0));
        *event.reply = mod_api::BlockEntityTickReply::Changed;
        crate::features::shared().kinetics.sync(&dim, pos);
        return;
    }
    let value = i64::from(kw::get_i32(nbt, PROGRESS)) + 1;
    nbt.insert(PROGRESS.into(), Tag::Int(value as i32));
    *event.reply = mod_api::BlockEntityTickReply::Changed;
    if value > 100 {
        // 100 ticks outlast the 5 minutes (83 ticks) a show can start in, so it doesn't restart.
        nbt.insert(ANIMATION.into(), Tag::Int(NONE));
        *event.reply = mod_api::BlockEntityTickReply::Changed;
        crate::features::shared().kinetics.sync(&dim, pos);
        return;
    }
    let surprise = animation == SURPRISE;
    if value == 1 {
        sound(host, "minecraft:block.note_block.chime", 2.0, 0.5);
    }
    if value == 21 {
        sound(host, "minecraft:block.note_block.chime", 2.0, 0.793701);
    }
    if value == 40 && surprise {
        sound(host, "minecraft:entity.tnt.primed", 1.0, 1.0);
    }
    let step = if surprise { 3 } else { 15 };
    let mut phase = 30;
    while phase <= 60 {
        if value == phase - step / 3 {
            sound(host, "minecraft:block.chest.open", 0.0625, 2.0);
        }
        if value == phase {
            if animation == PIG {
                sound(host, "minecraft:entity.pig.ambient", 0.25, 1.0);
            } else {
                sound(host, "minecraft:entity.creeper.hurt", 0.25, 3.0);
            }
        }
        if value == phase + step / 3 {
            sound(host, "minecraft:block.chest.close", 0.0625, 2.0);
        }
        phase += step;
    }
    if surprise && value == 50 {
        let air = host.block_state_id("minecraft:air");
        if let Some(air) = air {
            let _ = level.set_block(host, pos, air, BlockUpdateFlags::CLIENTS | BlockUpdateFlags::NEIGHBORS);
        }
        let _ = level.explode(host, None, at, 3.0, false, ExplosionInteraction::Block, Default::default());
    }
}

/// `AngleHelper.horizontalAngle(facing.getCounterClockWise())` (south 0, west -90, north 180,
/// east 90 for the counter-clockwise side).
fn ccw_angle(facing: Dir) -> f32 {
    match facing {
        Dir::North => -90.0, // west
        Dir::West => 0.0,    // south
        Dir::South => 90.0,  // east
        Dir::East => 180.0,  // north
        _ => 0.0,
    }
}

fn draw(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    let Some(facing) = crate::redstone::state::prop(host, event.state, "facing").and_then(|f| Dir::parse(&f)) else { return };
    let nbt = &event.entity.nbt;
    let turning = kw::get_f32(nbt, SPEED) != 0.0;
    let models = &crate::features::shared().models;
    let draw = &mut *event.draw;
    let base = ccw_angle(facing);
    // Hands (`rotateHand`): about (0.125, 0.375, 0.5) on the east axis, after turning the clock.
    let dim = host.dimension();
    let (hours, minutes) = if turning {
        let day = host.level(&dim).and_then(|l| l.day_time(host)).unwrap_or_default();
        time(day, natural(&dim))
    } else {
        // A clock that has never turned shows 12 o'clock, its hands' starting value.
        (0, 0)
    };
    let hands = [("cuckoo_hour_hand", 30.0 * (hours % 12) as f32), ("cuckoo_minute_hand", 6.0 * minutes as f32)];
    for (name, angle) in hands {
        let Some(model) = models.get(name, Dir::East) else { continue };
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], base, [0.5, 0.5, 0.5]);
        draw.rotate_about([1.0, 0.0, 0.0], angle, [0.125, 0.375, 0.5]);
        let _ = draw.terrain_model(model, TerrainModelOptions::default());
        draw.pop();
    }
    // Doors (`rotateDoor`) and the figure, from the show's step.
    let animation = kw::get_i32(nbt, ANIMATION);
    let value = if animation == NONE {
        -1.0
    } else {
        (draw.game_time() - get_i64(nbt, START)) as f32 + draw.partial()
    };
    let mut angle = 0.0f32;
    if animation != NONE && value <= 101.0 {
        let step = if animation == SURPRISE { 3 } else { 15 };
        let mut phase = 30;
        while phase <= 60 {
            let local = value - phase as f32;
            if local >= (-step / 3) as f32 {
                if local < 0.0 {
                    angle = lerp((value - (phase - 5) as f32) / 5.0, 0.0, 135.0);
                } else if local < (step / 3) as f32 {
                    angle = 135.0;
                } else if local < (2 * step / 3) as f32 {
                    angle = lerp((value - (phase + 5) as f32) / 5.0, 135.0, 0.0);
                }
            }
            phase += step;
        }
    }
    for (name, left) in [("cuckoo_left_door", true), ("cuckoo_right_door", false)] {
        let Some(model) = models.get(name, Dir::East) else { continue };
        let z = if left { 6.0 } else { 10.0 } / 16.0;
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], base, [0.5, 0.5, 0.5]);
        draw.rotate_about([0.0, 1.0, 0.0], if left { -angle } else { angle }, [0.125, 0.0, z]);
        let _ = draw.terrain_model(model, TerrainModelOptions::default());
        draw.pop();
    }
    if animation != NONE && value <= 101.0 {
        let figure = if animation == PIG { "cuckoo_pig" } else { "cuckoo_creeper" };
        if let Some(model) = models.get(figure, Dir::East) {
            let offset = -(angle / 135.0) / 2.0 + 0.625;
            draw.push();
            draw.rotate_about([0.0, 1.0, 0.0], base, [0.5, 0.5, 0.5]);
            draw.translate([offset, 0.0, 0.0]);
            let _ = draw.terrain_model(model, TerrainModelOptions::default());
            draw.pop();
        }
    }
}

fn get_i64(nbt: &mod_api::Compound, key: &str) -> i64 {
    match nbt.get(&key.into()) {
        Some(Tag::Long(v)) => *v,
        Some(Tag::Int(v)) => i64::from(*v),
        _ => 0,
    }
}

/// `Mth.lerp`.
fn lerp(t: f32, a: f32, b: f32) -> f32 {
    a + t * (b - a)
}

#[cfg(test)]
mod tests {
    use super::time;

    #[test]
    fn day_time_reads_as_the_clock_face() {
        // Day time 0 is 6:00; 6000 is noon; 18000 is midnight.
        assert_eq!(time(0, true), (6, 0));
        assert_eq!(time(6000, true), (12, 0));
        assert_eq!(time(12500, true), (18, 30));
        assert_eq!(time(18000, true), (0, 0));
        assert_eq!(time(24000 + 6083, true), (12, 4));
    }
}
