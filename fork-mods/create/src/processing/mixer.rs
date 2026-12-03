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
const SCAN: &str = "Scan";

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

pub fn tick(
    host: &mut dyn ServerHost,
    book: &Book,
    level: LevelRef,
    pos: [i32; 3],
    nbt: &mut Compound,
) -> Outcome {
    let speed = get_f32(nbt, SPEED);
    let basin_pos = [pos[0], pos[1] - 2, pos[2]];
    let now = level.game_time(&*host).unwrap_or(0);
    if !get_bool(nbt, RUNNING) {
        if speed == 0.0 {
            return Outcome {
                changed: false,
                sync: false,
            };
        }
        let scan = get_i32(nbt, SCAN);
        if scan > 0 {
            nbt.insert(SCAN.into(), Tag::Int(scan - 1));
            return Outcome {
                changed: true,
                sync: false,
            };
        }
        nbt.insert(SCAN.into(), Tag::Int(10));
        if basin::process(host, book, level, basin_pos, "create:mixing", false, 0) {
            nbt.insert(RUNNING.into(), bool_tag(true));
            nbt.insert(RUNNING_TICKS.into(), Tag::Int(0));
            nbt.insert(PROCESSING.into(), Tag::Int(-1));
            nbt.insert(START.into(), Tag::Long(now));
            nbt.insert(RESUME.into(), Tag::Long(0));
            return Outcome {
                changed: true,
                sync: true,
            };
        }
        return Outcome {
            changed: true,
            sync: false,
        };
    }
    let mut ticks = get_i32(nbt, RUNNING_TICKS);
    let mut sync = false;
    if ticks >= 40 {
        nbt.insert(RUNNING.into(), bool_tag(false));
        nbt.insert(RUNNING_TICKS.into(), Tag::Int(0));
        return Outcome {
            changed: true,
            sync: true,
        };
    }
    if speed == 0.0 && ticks < 20 {
        ticks = 40 - ticks;
    }
    if ticks == 20 {
        let processing = get_i32(nbt, PROCESSING);
        if processing < 0 {
            nbt.insert(
                PROCESSING.into(),
                Tag::Int(processing_ticks(speed.max(1.0), 0)),
            );
        } else if processing <= 1 {
            ticks += 1;
            nbt.insert(PROCESSING.into(), Tag::Int(-1));
            let seed = now as u64 ^ ((pos[0] as u64) << 16) ^ pos[2] as u64;
            basin::process(host, book, level, basin_pos, "create:mixing", true, seed);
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
