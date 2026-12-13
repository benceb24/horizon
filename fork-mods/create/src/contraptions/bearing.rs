//! Mechanical and windmill bearings (`MechanicalBearingBlockEntity`,
//! `WindmillBearingBlockEntity`, `BearingContraption`).
//!
//! A mechanical bearing assembles the tick after its speed changes (`assembleNextTick`): the
//! block in front of it and everything stuck, attached (sails attach to whatever is beside them
//! in their plane) or glued to it. It turns `rpm * 0.3` degrees a tick about its facing's axis
//! (`convertToAngular`), the angle kept modulo 360, and puts the blocks back turned to the
//! nearest quarter turn when its speed drops to 0 (`ROTATE_PLACE`).
//!
//! A windmill bearing assembles and disassembles when a player uses it with an empty hand. It
//! needs 8 sail blocks (`minimumWindmillSails`) and generates `clamp(sails / 8, 1, 16)` rpm
//! (`windmillSailsPerRPM`), turning its own blocks at that speed.
//!
//! The blocks ride on an engine structure turning about the front block's centre. Block entity
//! keys as Create's: `Running`, `Angle`.

use std::collections::HashSet;

use mod_api::{
    Compound, LevelRef, ServerHost, StructureAssembly, StructurePose, Tag, quaternion_axis_angle,
};

use super::{STRUCTURE, add, glue::Glue, search};
use crate::kinetics::geometry::Dir;
use crate::kinetics::world::{SPEED, bool_tag, f32_tag, get_bool, get_f32, get_i32};

pub const RUNNING: &str = "Running";
pub const ANGLE: &str = "Angle";
/// Port keys: the speed last seen, a pending assembly, the sail count of a windmill.
const PREV_SPEED: &str = "HorizonPrevSpeed";
const ASSEMBLE: &str = "HorizonAssemble";
/// Port key: a player used a mechanical bearing with an empty hand (handled on its next tick).
const TOGGLE: &str = "HorizonToggle";
pub const SAILS: &str = "HorizonSails";
/// Port key: the angle the actors last saw (the contraption entity's `prevAngle`).
const ACTOR_ANGLE: &str = "HorizonActorAngle";
/// Port key: an actor holds the contraption still (clients stop turning the top).
pub const STALLED: &str = "HorizonStalled";

/// The structure kind of a bearing's blocks, and the key of its data naming the bearing that
/// owns it (written at assembly; structures from before it have none).
pub const KIND: &str = "create:bearing";
const OWNER: &str = "Owner";

/// `minimumWindmillSails`, `windmillSailsPerRPM`.
pub const MIN_SAILS: i32 = 8;
pub const SAILS_PER_RPM: i32 = 8;

pub fn is_sail(id: &str) -> bool {
    id.ends_with("_sail") || id == "create:sail_frame"
}

/// `WindmillBearingBlockEntity.getGeneratedSpeed` for `sails` sail blocks (running).
pub fn windmill_speed(sails: i32) -> f32 {
    (sails / SAILS_PER_RPM).clamp(1, 16) as f32
}

/// The blocks a bearing at `pos` facing `facing` carries.
pub fn gather(
    host: &dyn mod_api::Host,
    level: LevelRef,
    pos: [i32; 3],
    facing: Dir,
    glue: &[Glue],
) -> Option<Vec<[i32; 3]>> {
    let front = add(pos, facing, 1);
    let mut exclude = HashSet::new();
    exclude.insert(pos);
    search(host, level, vec![front], &exclude, glue)
}

/// Turns the structure to `angle` about the bearing's axis.
fn apply(host: &mut dyn ServerHost, nbt: &Compound, facing: Dir, angle: f32) {
    let Some(id) = super::structure_id(nbt) else {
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

/// `assemble`: true when it now runs.
fn assemble(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    facing: Dir,
    nbt: &mut Compound,
    windmill: bool,
    glue: &[Glue],
) -> bool {
    let Some(blocks) = gather(&*host, level, pos, facing, glue) else {
        return false;
    };
    if blocks.is_empty() {
        return false;
    }
    // `WindmillBearingBlockEntity`: blocks in `#create:windmill_sails` (sails and wool).
    let sails = blocks
        .iter()
        .filter(|b| {
            level.block(&*host, **b).is_some_and(|k| {
                host.block_in_tag(k, "create:windmill_sails") == Some(true)
                    || is_sail(&k.id(&*host))
            })
        })
        .count() as i32;
    if windmill && sails < MIN_SAILS {
        return false;
    }
    let front = add(pos, facing, 1);
    let mut data = Compound::new();
    data.insert(OWNER.into(), Tag::IntArray(pos.to_vec().into()));
    let assembly = StructureAssembly::new(front, blocks.clone(), [0.5, 0.5, 0.5])
        .with_kind(KIND)
        .with_data(data);
    let Ok(id) = host.assemble_structure(level, &assembly) else {
        return false;
    };
    crate::fx::machines::contraption_assembled(host, level, pos);
    crate::GLUE.take(&*host, level.dimension_id(), &blocks, front, nbt);
    nbt.insert(STRUCTURE.into(), Tag::Long(id.raw() as i64));
    super::actors::start(host, id, nbt);
    nbt.remove(&ACTOR_ANGLE.into());
    nbt.insert(RUNNING.into(), bool_tag(true));
    nbt.insert(ANGLE.into(), f32_tag(0.0));
    nbt.insert(SAILS.into(), Tag::Int(sails));
    true
}

fn disassemble(
    host: &mut dyn ServerHost,
    level: LevelRef,
    nbt: &mut Compound,
    facing: Dir,
    windmill: bool,
) {
    if windmill {
        apply(host, nbt, facing, 0.0);
    }
    super::actors::stop(host, level, nbt);
    if let Some(id) = super::structure_id(nbt)
        && let Ok(report) = host.disassemble_structure(id)
    {
        crate::fx::machines::controlled_disassembled(host, level, &report);
        crate::GLUE.restore(&*host, level.dimension_id(), nbt, &report);
    }
    nbt.remove(&STRUCTURE.into());
    nbt.insert(RUNNING.into(), bool_tag(false));
    nbt.insert(ANGLE.into(), f32_tag(0.0));
    nbt.insert(SAILS.into(), Tag::Int(0));
}

fn is_bearing(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> bool {
    level.block(host, pos).is_some_and(|b| {
        matches!(
            b.id(host).as_str(),
            "create:mechanical_bearing" | "create:windmill_bearing"
        )
    })
}

/// The bearing that owns a structure, from its data.
fn owner(info: &mod_api::MovingStructureInfo) -> Option<[i32; 3]> {
    match info.data.get(&OWNER.into()) {
        Some(Tag::IntArray(v)) if v.len() == 3 => Some([v[0], v[1], v[2]]),
        _ => None,
    }
}

/// Where the bearing owning `info` may stand: its owner, or for a structure saved before owners
/// were written, next to its anchor.
fn owner_places(info: &mod_api::MovingStructureInfo) -> Vec<[i32; 3]> {
    match owner(info) {
        Some(p) => vec![p],
        None => Dir::ALL.iter().map(|d| add(info.origin, *d, 1)).collect(),
    }
}

/// Whether the bearing at `pos` says it runs structure `id`.
fn claims(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3], id: mod_api::MovingStructureId) -> bool {
    is_bearing(host, level, pos)
        && host
            .block_entity(level, pos)
            .and_then(|e| e.data(host))
            .and_then(|n| super::structure_id(&n))
            == Some(id)
}

/// `MechanicalBearingBlockEntity.remove`: a bearing that is gone puts its blocks back (turned to
/// the nearest quarter, as when it stops), or they would hang frozen where it left them. The
/// bearing's data is gone with it (a `/setblock` removal keeps none), so its structure is the
/// one whose owner stood at `pos`; for one saved before owners were written, the bearing kind's
/// next to where it stood that no other bearing runs.
pub fn removed(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    for id in host.level_structures(level) {
        let Some(info) = host.structure_info(id) else {
            continue;
        };
        if info.kind != KIND || !owner_places(&info).contains(&pos) {
            continue;
        }
        let others = owner_places(&info)
            .into_iter()
            .any(|p| claims(&*host, level, p, id));
        if !others {
            let _ = host.disassemble_structure(id);
        }
    }
}

/// Bearing structures no bearing runs, for `sweep`: seen once, put back the next time.
static UNOWNED: std::sync::Mutex<Vec<(String, u64)>> = std::sync::Mutex::new(Vec::new());

/// Puts back what no bearing runs any more: structures left in the air by a bearing broken in an
/// earlier version (they were saved with the world and never put back), or whose bearing's data
/// lost them. One is put back after two sweeps in a row find it unowned (a bearing that only now
/// assembled has written its data by then), and only while the places its bearing could stand
/// are loaded. The level's tick calls it every second.
pub fn sweep(host: &mut dyn ServerHost, level: LevelRef) {
    let dimension = level.dimension_id().to_string();
    let mut unowned = Vec::new();
    for id in host.level_structures(level) {
        let Some(info) = host.structure_info(id) else {
            continue;
        };
        if info.kind != KIND {
            continue;
        }
        let places = owner_places(&info);
        if places.iter().any(|p| !level.is_loaded(&*host, *p)) {
            continue;
        }
        if places.iter().any(|p| claims(&*host, level, *p, id)) {
            continue;
        }
        unowned.push(id.raw());
    }
    let mut seen = UNOWNED.lock().unwrap();
    let before: Vec<u64> = seen
        .iter()
        .filter(|(d, _)| *d == dimension)
        .map(|(_, id)| *id)
        .collect();
    seen.retain(|(d, _)| *d != dimension);
    for id in unowned {
        if before.contains(&id) {
            let _ = host.disassemble_structure(mod_api::MovingStructureId::from_raw(id));
        } else {
            seen.push((dimension.clone(), id));
        }
    }
}

/// A bearing whose saved data says it runs a structure that isn't its own (gone, or another
/// bearing's: a world saved by an earlier version, or saved without its structures) forgets it
/// and stands stopped, or it would turn nothing, fight another bearing over its blocks, and take
/// clicks to get going. A structure from before owners were written becomes its own.
fn check_owned(host: &mut dyn ServerHost, pos: [i32; 3], facing: Dir, nbt: &mut Compound) -> bool {
    let running = get_bool(nbt, RUNNING);
    let id = super::structure_id(nbt);
    if !running && id.is_none() {
        return true;
    }
    let info = id.and_then(|id| host.structure_info(id));
    let mine = info.as_ref().is_some_and(|i| {
        i.kind == KIND && i.origin == add(pos, facing, 1) && owner(i).is_none_or(|o| o == pos)
    });
    if mine {
        if let (Some(id), Some(info)) = (id, info)
            && running
            && owner(&info).is_none()
        {
            let mut data = info.data.clone();
            data.insert(OWNER.into(), Tag::IntArray(pos.to_vec().into()));
            let _ = host.set_structure_data(id, data);
        }
        if running {
            return true;
        }
        // Stopped with a structure it does own: an older version left it; put it back.
        if let Some(id) = id {
            let _ = host.disassemble_structure(id);
        }
    }
    nbt.remove(&STRUCTURE.into());
    nbt.remove(&ACTOR_ANGLE.into());
    nbt.remove(&STALLED.into());
    nbt.insert(RUNNING.into(), bool_tag(false));
    nbt.insert(ANGLE.into(), f32_tag(0.0));
    nbt.insert(SAILS.into(), Tag::Int(0));
    false
}

pub struct Out {
    pub changed: bool,
    /// Clients need the angle again (an actor stalled it or let it go).
    pub sync: bool,
    /// The bearing started or stopped: a windmill's generated speed changed.
    pub toggled: bool,
}

/// A player used a windmill bearing with an empty hand: it toggles the next tick.
pub fn use_windmill(nbt: &mut Compound) {
    nbt.insert(ASSEMBLE.into(), bool_tag(true));
}

/// `MechanicalBearingBlock.useItemOn` with an empty hand: a running bearing disassembles, a
/// stopped one assembles (`assembleNextTick`). Done on the bearing's next tick, where its data
/// is its own.
pub fn use_mechanical(nbt: &mut Compound) {
    nbt.insert(TOGGLE.into(), bool_tag(true));
}

/// One server tick of the bearing at `pos`.
pub fn tick(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    nbt: &mut Compound,
    windmill: bool,
    glue: &[Glue],
) -> Out {
    let mut out = Out {
        changed: false,
        sync: false,
        toggled: false,
    };
    let Some(facing) = level
        .block_property(&*host, pos, "facing")
        .and_then(|f| Dir::parse(&f))
    else {
        return out;
    };
    if nbt.get(&RUNNING.into()).is_none() {
        nbt.insert(RUNNING.into(), bool_tag(false));
        nbt.insert(ANGLE.into(), f32_tag(0.0));
        out.changed = true;
    }
    if !check_owned(host, pos, facing, nbt) {
        out.changed = true;
        out.toggled = true;
    }
    let speed = get_f32(nbt, SPEED);
    let prev = get_f32(nbt, PREV_SPEED);
    if get_bool(nbt, TOGGLE) {
        nbt.remove(&TOGGLE.into());
        out.changed = true;
        if get_bool(nbt, RUNNING) {
            disassemble(host, level, nbt, facing, windmill);
            out.toggled = true;
            return out;
        }
        nbt.insert(ASSEMBLE.into(), bool_tag(true));
    }
    let running = get_bool(nbt, RUNNING);
    let mut angle = get_f32(nbt, ANGLE);
    // The contraption's actors tick before the bearing, with the angle it turned last tick
    // (`ControlledContraptionEntity.angleDelta`).
    let stalled = running && {
        let last = match nbt.get(&ACTOR_ANGLE.into()) {
            Some(Tag::Float(_)) => get_f32(nbt, ACTOR_ANGLE),
            _ => angle,
        };
        nbt.insert(ACTOR_ANGLE.into(), f32_tag(angle));
        let drive = super::actors::Drive {
            bearing: Some((facing, angle - last)),
            mounted: false,
        };
        super::actors::tick(host, level, nbt, drive)
    };
    if stalled != get_bool(nbt, STALLED) {
        nbt.insert(STALLED.into(), bool_tag(stalled));
        out.sync = true;
    }
    if speed != prev {
        nbt.insert(PREV_SPEED.into(), f32_tag(speed));
        if !windmill {
            nbt.insert(ASSEMBLE.into(), bool_tag(true));
        }
        if running && prev != 0.0 && speed != 0.0 && speed.signum() != prev.signum() {
            angle = angle.round();
            nbt.insert(ANGLE.into(), f32_tag(angle));
            apply(host, nbt, facing, angle);
        }
        out.changed = true;
    }
    if get_bool(nbt, ASSEMBLE) {
        nbt.insert(ASSEMBLE.into(), bool_tag(false));
        out.changed = true;
        if running {
            // A windmill toggles off; a mechanical bearing stops when its speed is 0, as its
            // movement mode (`ScrollValue`) lets it: always, near where it started, never.
            let mode = get_i32(nbt, crate::kinetics::world::SCROLL_VALUE);
            let near = angle.abs() < 22.5 || angle.abs() > 337.5;
            let may = mode == 0 || mode == 1 && near;
            if windmill || speed == 0.0 && may {
                disassemble(host, level, nbt, facing, windmill);
                out.toggled = true;
                return out;
            }
        } else if speed != 0.0 || windmill {
            out.toggled = assemble(host, level, pos, facing, nbt, windmill, glue);
            // `assemble` returns before turning this tick.
            if !out.toggled {
                return out;
            }
        } else {
            return out;
        }
    }
    if !get_bool(nbt, RUNNING) {
        return out;
    }
    // `getAngularSpeed`: a windmill turns at what it generates.
    let rpm = if windmill {
        if speed == 0.0 {
            0.0
        } else {
            windmill_speed(get_i32(nbt, SAILS)) * speed.signum()
        }
    } else {
        speed
    };
    if !stalled {
        let new = angle + crate::kinetics::more::sequencer::bearing_step(nbt, rpm * 0.3);
        angle = new % 360.0;
    }
    nbt.insert(ANGLE.into(), f32_tag(angle));
    apply(host, nbt, facing, angle);
    out.changed = true;
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windmills_turn_one_rpm_per_eight_sails_up_to_sixteen() {
        assert_eq!(windmill_speed(8), 1.0);
        assert_eq!(windmill_speed(23), 2.0);
        assert_eq!(windmill_speed(500), 16.0);
    }
}
