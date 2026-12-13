//! The mechanical mixer (`MechanicalMixerBlockEntity`): two blocks above a basin, it lowers its
//! whisk over 20 running ticks, mixes for `max(log2(512 / rpm) * ceil(t / 100 * 15) + 1, 1)` ticks
//! (`t` the recipe's `processing_time`, 100 when unset), applies the recipe, and rises over 20
//! more.

use mod_api::{Compound, LevelRef, ServerHost, Tag};

use crate::kinetics::world::{SPEED, bool_tag, get_bool, get_f32, get_i32};

use super::basin;
use super::recipes::Book;

pub const RUNNING: &str = "Running";
pub const RUNNING_TICKS: &str = "RunningTicks";
pub const PROCESSING: &str = "ProcessingTicks";
pub const START: &str = "Start";
pub const RESUME: &str = "Resume";

/// `processingTicks` for a recipe of `time` ticks at `speed` rpm.
pub fn processing_ticks(speed: f32, time: u32) -> i32 {
    let recipe_speed = if time == 0 { 1.0 } else { time as f32 / 100.0 };
    let ratio = (512.0 / speed.abs()) as i32;
    let log2 = if ratio <= 0 {
        0
    } else {
        31 - ratio.leading_zeros() as i32
    };
    (log2 * (recipe_speed * 15.0).ceil() as i32 + 1).max(1)
}

/// `getRenderedHeadOffset`, from the running ticks (fractional).
pub fn head_offset(running: bool, ticks: f32) -> f32 {
    let mut offset = 0.0;
    if running {
        if ticks < 20.0 {
            let num = (2.0 - (ticks / 20.0 * std::f32::consts::PI).cos()) / 2.0;
            offset = num - 0.5;
        } else if ticks <= 21.0 {
            offset = 1.0;
        } else {
            let num = (2.0 - ((40.0 - ticks) / 20.0 * std::f32::consts::PI).cos()) / 2.0;
            offset = num - 0.5;
        }
    }
    offset + 7.0 / 16.0
}

pub struct Outcome {
    pub changed: bool,
    pub sync: bool,
}

/// `IRotate.SpeedLevel.MEDIUM` (`kinetics.mediumSpeed`): the mixer's minimum speed.
pub const MIN_SPEED: f32 = 30.0;
const RECIPE_TIME: &str = "RecipeTime";

/// One tick of a mixer (`MechanicalMixerBlockEntity.tick`, after `BasinOperatingBlockEntity`'s
/// `updateBasin`, which here looks every tick while the mixer is idle).
pub fn tick(
    host: &mut dyn ServerHost,
    book: &Book,
    level: LevelRef,
    pos: [i32; 3],
    nbt: &mut Compound,
) -> Outcome {
    let speed = get_f32(nbt, SPEED);
    let fast_enough = speed.abs() >= MIN_SPEED;
    let basin_pos = [pos[0], pos[1] - 2, pos[2]];
    let now = level.game_time(&*host).unwrap_or(0);
    let mut sync = false;
    let mut changed = false;
    // `updateBasin`: a turning mixer that isn't running starts on a matching recipe.
    if !get_bool(nbt, RUNNING)
        && fast_enough
        && let Some(time) = basin::matching(host, book, level, basin_pos, "create:mixing", false, 0)
    {
        {
            nbt.insert(RUNNING.into(), bool_tag(true));
            nbt.insert(RUNNING_TICKS.into(), Tag::Int(0));
            nbt.insert(PROCESSING.into(), Tag::Int(-1));
            nbt.insert(RECIPE_TIME.into(), Tag::Int(time as i32));
            nbt.insert(START.into(), Tag::Long(now));
            nbt.insert(RESUME.into(), Tag::Long(0));
            sync = true;
            changed = true;
        }
    }
    let mut ticks = get_i32(nbt, RUNNING_TICKS);
    if ticks >= 40 {
        nbt.insert(RUNNING.into(), bool_tag(false));
        nbt.insert(RUNNING_TICKS.into(), Tag::Int(0));
        return Outcome {
            changed: true,
            sync: true,
        };
    }
    if !get_bool(nbt, RUNNING) {
        return Outcome { changed, sync };
    }
    if speed == 0.0 || !fast_enough {
        if ticks < 20 {
            ticks = 40 - ticks;
        } else if ticks == 20 {
            ticks += 1;
        }
        sync = true;
    }
    if ticks == 20 {
        let processing = get_i32(nbt, PROCESSING);
        crate::fx::machines::mixing(host, level, pos, speed);
        if processing < 0 {
            crate::fx::machines::mixing_started(host, level, pos, speed);
            let time = get_i32(nbt, RECIPE_TIME).max(0) as u32;
            nbt.insert(
                PROCESSING.into(),
                Tag::Int(processing_ticks(speed.abs().max(1.0), time)),
            );
        } else if processing <= 1 {
            ticks += 1;
            nbt.insert(PROCESSING.into(), Tag::Int(-1));
            let seed = now as u64 ^ ((pos[0] as u64) << 16) ^ pos[2] as u64;
            basin::matching(host, book, level, basin_pos, "create:mixing", true, seed);
            // `applyBasinRecipe`: with the recipe matching again (`canContinueProcessing`: the
            // port's basin has no side output buffer), keep mixing at the bottom
            // (`continueWithPreviousRecipe`).
            if let Some(time) =
                basin::matching(host, book, level, basin_pos, "create:mixing", false, 0)
            {
                ticks = 20;
                nbt.insert(RECIPE_TIME.into(), Tag::Int(time as i32));
            }
            nbt.insert(RESUME.into(), Tag::Long(now));
            sync = true;
        } else {
            nbt.insert(PROCESSING.into(), Tag::Int(processing - 1));
        }
    }
    if ticks != 20 {
        ticks += 1;
    }
    nbt.insert(RUNNING_TICKS.into(), Tag::Int(ticks));
    Outcome {
        changed: true,
        sync,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faster_mixers_mix_sooner() {
        // 512 / 32 = 16, log2 16 = 4: 4 * 15 + 1.
        assert_eq!(processing_ticks(32.0, 0), 61);
        assert_eq!(processing_ticks(256.0, 0), 16);
        assert_eq!(processing_ticks(32.0, 200), 121);
    }

    #[test]
    fn the_whisk_rests_above_and_dips_at_the_middle() {
        assert_eq!(head_offset(false, 0.0), 7.0 / 16.0);
        assert!((head_offset(true, 20.0) - (1.0 + 7.0 / 16.0)).abs() < 1e-6);
    }
}
