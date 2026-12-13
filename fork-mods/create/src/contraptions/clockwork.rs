//! Clockwork bearings (`ClockworkBearingBlockEntity`, `ClockworkContraption`).
//!
//! Assembles when its speed changes, as the mechanical bearing: the hour hand is the block in
//! front and what sticks, is attached or glued to it; when the hour hand reaches `n` blocks
//! straight out from the bearing, the block after them starts the minute hand (what the hour
//! hand took is left out of its search). Each hand turns towards the time of day at
//! `|rpm| * 0.3` degrees a tick (the hour hand at half that), negative on a bearing facing a
//! positive direction (`getHourTarget`, `getMinuteTarget`): hours on a 12- or 24-hour dial, or
//! minutes first, by its `ScrollValue` (`ClockHands`). It puts both hands back when its speed
//! drops to 0.
//!
//! Block entity keys as Create's: `Running`, `HourAngle`, `MinuteAngle`; the hour hand's
//! structure in the port's `HorizonStructure` (its actors work as a bearing's), the minute
//! hand's in `HorizonMinuteStructure`.

use std::collections::HashSet;

use mod_api::{
    Compound, LevelRef, MovingStructureId, ServerHost, StructureAssembly, StructurePose, Tag,
    quaternion_axis_angle,
};

use super::{STRUCTURE, add, glue::Glue, search};
use crate::kinetics::geometry::Dir;
use crate::kinetics::world::{SCROLL_VALUE, SPEED, bool_tag, f32_tag, get_bool, get_f32, get_i32};

pub const RUNNING: &str = "Running";
pub const HOUR_ANGLE: &str = "HourAngle";
pub const MINUTE_ANGLE: &str = "MinuteAngle";
/// Port keys: the minute hand's structure, the speed last seen, a pending assembly, the
/// degrees each hand turned last tick (clients turn the bearing's top at the hour hand's).
pub const MINUTE_STRUCTURE: &str = "HorizonMinuteStructure";
const PREV_SPEED: &str = "HorizonPrevSpeed";
const ASSEMBLE: &str = "HorizonAssemble";
/// A player's empty-hand click waiting for the bearing's next tick (its data is its own there).
const TOGGLE: &str = "HorizonToggle";

/// `ClockworkBearingBlock.useItemOn` with an empty hand: a running bearing disassembles, a
/// stopped one assembles (`assembleNextTick`). Done on the bearing's next tick.
pub fn use_clockwork(nbt: &mut Compound) {
    nbt.insert(TOGGLE.into(), bool_tag(true));
}
pub const HOUR_RATE: &str = "HorizonHourRate";
pub const MINUTE_RATE: &str = "HorizonMinuteRate";
const MINUTE_GLUE: &str = "HorizonMinuteGlue";

/// `AngleHelper.getShortestAngleDiff`.
pub fn shortest_angle_diff(current: f64, target: f64) -> f32 {
    let current = current % 360.0;
    let target = target % 360.0;
    ((((target - current) % 360.0) + 540.0) % 360.0 - 180.0) as f32
}

/// `getHourTarget(cycle24)`: `day` is `level.getDayTime()` (times 24 off the overworld's
/// natural clock), `sign` the facing's axis direction.
pub fn hour_target(day: i64, natural: bool, sign: i32, cycle24: bool) -> f32 {
    let day_time = ((day * if natural { 1 } else { 24 }) % 24000) as i32;
    let hours = (day_time / 1000 + 6) % 24;
    let (dial, cycle) = if cycle24 { (24.0, 24) } else { (12.0, 12) };
    (sign * -360) as f32 / dial * (hours % cycle) as f32
}

/// `getMinuteTarget`.
pub fn minute_target(day: i64, natural: bool, sign: i32) -> f32 {
    let day_time = ((day * if natural { 1 } else { 24 }) % 24000) as i32;
    let minutes = (day_time % 1000) * 60 / 1000;
    (sign * -360) as f32 / 60.0 * minutes as f32
}

/// `getHourArmSpeed` / `getMinuteArmSpeed`: at most `speed` degrees towards `target`.
pub fn arm_speed(speed: f32, angle: f32, target: f32) -> f32 {
    if speed == 0.0 {
        return 0.0;
    }
    let diff = shortest_angle_diff(angle as f64, target as f64);
    if diff < 0.0 {
        speed.max(diff)
    } else {
        (-speed).min(diff)
    }
}

fn structure(nbt: &Compound, key: &str) -> Option<MovingStructureId> {
    match nbt.get(&key.into()) {
        Some(Tag::Long(v)) if *v > 0 => Some(MovingStructureId::from_raw(*v as u64)),
        _ => None,
    }
}

fn turn(host: &mut dyn ServerHost, id: Option<MovingStructureId>, facing: Dir, angle: f32) {
    let Some(id) = id else {
        return;
    };
    let Some(info) = host.structure_info(id) else {
        return;
    };
    let axis = facing.axis().unit();
    let o = info.origin;
    let _ = host.set_structure_pose(
        id,
        StructurePose {
            position: [o[0] as f64 + 0.5, o[1] as f64 + 0.5, o[2] as f64 + 0.5],
            rotation: quaternion_axis_angle(
                [axis[0] as f64, axis[1] as f64, axis[2] as f64],
                angle as f64,
            ),
        },
    );
}

/// `ClockworkContraption.assembleClockworkAt`: the hour hand's blocks, and the minute hand's
/// start and blocks.
pub fn gather(
    host: &dyn mod_api::Host,
    level: LevelRef,
    pos: [i32; 3],
    facing: Dir,
    glue: &[Glue],
) -> Option<(Vec<[i32; 3]>, Option<([i32; 3], Vec<[i32; 3]>)>)> {
    let mut exclude = HashSet::new();
    exclude.insert(pos);
    let hour = search(host, level, vec![add(pos, facing, 1)], &exclude, glue)?;
    let set: HashSet<[i32; 3]> = hour.iter().copied().collect();
    // `hourArmBlocks`: the first of 16 cells straight out the hour hand doesn't hold.
    let mut arm = 0;
    for i in 0..16 {
        if !set.contains(&add(pos, facing, i + 1)) {
            arm = i;
            break;
        }
    }
    let mut minute = None;
    if arm > 0 {
        exclude.extend(set.iter().copied());
        let start = add(pos, facing, arm + 1);
        let blocks = search(host, level, vec![start], &exclude, glue)?;
        if !blocks.is_empty() {
            minute = Some((start, blocks));
        }
    }
    Some((hour, minute))
}

fn assemble(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    facing: Dir,
    nbt: &mut Compound,
    glue: &[Glue],
) -> bool {
    let Some((hour, minute)) = gather(&*host, level, pos, facing, glue) else {
        return false;
    };
    if hour.is_empty() {
        return false;
    }
    let front = add(pos, facing, 1);
    let assembly = StructureAssembly::new(front, hour.clone(), [0.5, 0.5, 0.5])
        .with_kind("create:clockwork")
        .with_data(super::more::removed::owner_data(pos));
    let Ok(id) = host.assemble_structure(level, &assembly) else {
        return false;
    };
    crate::GLUE.take(&*host, level.dimension_id(), &hour, front, nbt);
    nbt.insert(STRUCTURE.into(), Tag::Long(id.raw() as i64));
    super::actors::start(host, id, nbt);
    nbt.remove(&MINUTE_STRUCTURE.into());
    if let Some((start, blocks)) = minute {
        let assembly = StructureAssembly::new(start, blocks.clone(), [0.5, 0.5, 0.5])
            .with_kind("create:clockwork")
            .with_data(super::more::removed::owner_data(pos));
        if let Ok(mid) = host.assemble_structure(level, &assembly) {
            crate::GLUE.take_as(&*host, level.dimension_id(), &blocks, start, nbt, MINUTE_GLUE);
            nbt.insert(MINUTE_STRUCTURE.into(), Tag::Long(mid.raw() as i64));
        }
    }
    nbt.insert(RUNNING.into(), bool_tag(true));
    nbt.insert(HOUR_ANGLE.into(), f32_tag(0.0));
    nbt.insert(MINUTE_ANGLE.into(), f32_tag(0.0));
    true
}

fn disassemble(host: &mut dyn ServerHost, level: LevelRef, nbt: &mut Compound, facing: Dir) {
    // `disassemble`: both hands back to 0 first.
    turn(host, structure(nbt, STRUCTURE), facing, 0.0);
    turn(host, structure(nbt, MINUTE_STRUCTURE), facing, 0.0);
    super::actors::stop(host, level, nbt);
    let dim = level.dimension_id().to_owned();
    if let Some(id) = structure(nbt, STRUCTURE)
        && let Ok(report) = host.disassemble_structure(id)
    {
        crate::fx::machines::contraption_disassembled(host, level, &report);
        crate::GLUE.restore(&*host, &dim, nbt, &report);
    }
    if let Some(id) = structure(nbt, MINUTE_STRUCTURE)
        && let Ok(report) = host.disassemble_structure(id)
    {
        crate::fx::machines::contraption_disassembled(host, level, &report);
        crate::GLUE.restore_as(&*host, &dim, nbt, &report, MINUTE_GLUE);
    }
    nbt.remove(&STRUCTURE.into());
    nbt.remove(&MINUTE_STRUCTURE.into());
    nbt.insert(RUNNING.into(), bool_tag(false));
    nbt.insert(HOUR_ANGLE.into(), f32_tag(0.0));
    nbt.insert(MINUTE_ANGLE.into(), f32_tag(0.0));
    nbt.insert(HOUR_RATE.into(), f32_tag(0.0));
    nbt.insert(MINUTE_RATE.into(), f32_tag(0.0));
}

pub struct Out {
    pub changed: bool,
    /// Clients need the angles again (assembled, stopped, a hand's rate changed).
    pub sync: bool,
}

/// One server tick of the clockwork bearing at `pos`.
pub fn tick(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    nbt: &mut Compound,
    glue: &[Glue],
) -> Out {
    let mut out = Out {
        changed: false,
        sync: false,
    };
    let Some(facing) = level
        .block_property(&*host, pos, "facing")
        .and_then(|f| Dir::parse(&f))
    else {
        return out;
    };
    if nbt.get(&RUNNING.into()).is_none() {
        nbt.insert(RUNNING.into(), bool_tag(false));
        nbt.insert(HOUR_ANGLE.into(), f32_tag(0.0));
        nbt.insert(MINUTE_ANGLE.into(), f32_tag(0.0));
        out.changed = true;
    }
    if get_bool(nbt, TOGGLE) {
        nbt.remove(&TOGGLE.into());
        out.changed = true;
        out.sync = true;
        if get_bool(nbt, RUNNING) {
            disassemble(host, level, nbt, facing);
            return out;
        }
        nbt.insert(ASSEMBLE.into(), bool_tag(true));
    }
    let speed = get_f32(nbt, SPEED);
    let prev = get_f32(nbt, PREV_SPEED);
    let running = get_bool(nbt, RUNNING);
    // The hour hand's actors, as a bearing's (on the angle it turned last tick).
    let stalled = running && {
        let drive = super::actors::Drive {
            bearing: Some((facing, get_f32(nbt, HOUR_RATE))),
            mounted: false,
        };
        super::actors::tick(host, level, nbt, drive)
    };
    if speed != prev {
        // `onSpeedChanged`: `assembleNextTick`.
        nbt.insert(PREV_SPEED.into(), f32_tag(speed));
        nbt.insert(ASSEMBLE.into(), bool_tag(true));
        out.changed = true;
    }
    if get_bool(nbt, ASSEMBLE) {
        nbt.insert(ASSEMBLE.into(), bool_tag(false));
        out.changed = true;
        out.sync = true;
        if running {
            if speed == 0.0 {
                disassemble(host, level, nbt, facing);
            }
        } else {
            assemble(host, level, pos, facing, nbt, glue);
        }
        return out;
    }
    if !running {
        return out;
    }
    // `getAngularSpeed`: `-|rpm * 0.3|`.
    let angular = -(speed * 3.0 / 10.0).abs();
    let day = level.day_time(&*host).unwrap_or(0);
    let natural = level.dimension_id() == "minecraft:overworld";
    let sign = facing.normal().iter().sum::<i32>();
    let mode = get_i32(nbt, SCROLL_VALUE);
    let hour = get_f32(nbt, HOUR_ANGLE);
    let minute = get_f32(nbt, MINUTE_ANGLE);
    let hour_target = match mode {
        1 => minute_target(day, natural, sign),
        2 => hour_target(day, natural, sign, true),
        _ => hour_target(day, natural, sign, false),
    };
    let minute_target = if mode == 1 {
        self::hour_target(day, natural, sign, false)
    } else {
        self::minute_target(day, natural, sign)
    };
    let mut hour_rate = arm_speed(angular / 2.0, hour, hour_target);
    let minute_rate = arm_speed(angular, minute, minute_target);
    if stalled {
        hour_rate = 0.0;
    }
    let new_hour = (hour + hour_rate) % 360.0;
    let new_minute = (minute + minute_rate) % 360.0;
    if hour_rate != get_f32(nbt, HOUR_RATE) || minute_rate != get_f32(nbt, MINUTE_RATE) {
        out.sync = true;
        out.changed = true;
    }
    nbt.insert(HOUR_RATE.into(), f32_tag(hour_rate));
    nbt.insert(MINUTE_RATE.into(), f32_tag(minute_rate));
    if new_hour != hour || new_minute != minute {
        nbt.insert(HOUR_ANGLE.into(), f32_tag(new_hour));
        nbt.insert(MINUTE_ANGLE.into(), f32_tag(new_minute));
        out.changed = true;
    }
    turn(host, structure(nbt, STRUCTURE), facing, new_hour);
    turn(host, structure(nbt, MINUTE_STRUCTURE), facing, new_minute);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noon_points_the_hour_hand_up_and_hands_take_the_short_way() {
        // Day time 6000 is noon: 12 o'clock, on a 12-hour dial 0 degrees, on a 24-hour dial
        // half a turn.
        assert_eq!(hour_target(6000, true, 1, false), 0.0);
        assert_eq!(hour_target(6000, true, 1, true), -180.0);
        // 1500 is 7:30: the minute hand at half a turn, the hour hand at 7 hours.
        assert_eq!(minute_target(1500, true, -1), 180.0);
        assert_eq!(hour_target(1500, true, -1, false), 210.0);
        // From 350 degrees, 10 degrees on is closest.
        assert_eq!(shortest_angle_diff(350.0, 0.0), 10.0);
        assert_eq!(arm_speed(-4.5, 350.0, 0.0), 4.5);
        assert_eq!(arm_speed(-4.5, 0.0, -2.0), -2.0);
    }
}
