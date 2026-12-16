//! Gantries (`GantryCarriageBlockEntity`, `GantryContraptionEntity`, `GantryShaftBlockEntity`):
//! a carriage on a turning gantry shaft takes itself, the block in front of it and everything
//! stuck, attached or glued to them along the shaft, `clamp(-rpm / 512, ±0.49)` blocks a tick
//! towards the shaft's facing (`getPinionMovementSpeed`), until the shaft under it ends, stops
//! turning or is powered, or the blocks would run into a block; then it puts them down.
//!
//! The carriage assembles when the shaft behind it changes speed and can carry it
//! (`canAssembleOn`: a start part moving forward, an end part moving back, any middle part).
//! Once moving, the gantry is no block entity's: the mod drives every `create:gantry`
//! structure from its level's tick (`GantryContraptionEntity.tick`). Not ported: a powered
//! shaft passing rotation through the carriage's pinion, sequenced gantries.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use mod_api::{Compound, LevelRef, MovingStructureId, ServerHost, StructureAssembly, StructurePose, Tag};

use super::{STRUCTURE, add, glue::Glue, id_at, search};
use crate::kinetics::geometry::Dir;
use crate::kinetics::world::{SPEED, block_data, f32_tag, get_f32};

pub const KIND: &str = "create:gantry";
const PREV_SHAFT_SPEED: &str = "HorizonShaftSpeed";

/// The controller data each moving gantry keeps here (its actors, its age, the game time it
/// last moved at), by structure number. Not saved: after a load its actors start afresh.
static MOVING: Mutex<Option<HashMap<u64, Compound>>> = Mutex::new(None);

/// Forgets the moving gantries' controller data when the world closes (`cart::forget`).
pub fn forget() {
    *MOVING.lock().unwrap() = None;
}

fn is_shaft(id: &str) -> bool {
    id == "create:gantry_shaft"
}

fn dir_at(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> Option<Dir> {
    level
        .block_property(host, pos, "facing")
        .and_then(|f| Dir::parse(&f))
}

/// `getPinionMovementSpeed`.
pub fn pinion_speed(speed: f32) -> f32 {
    (-speed / 512.0).clamp(-0.49, 0.49)
}

/// The shaft at `pos`: its facing, whether it is powered, its part and its pinion speed.
fn shaft(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> Option<(Dir, bool, String, f32)> {
    if !is_shaft(&id_at(host, level, pos)) {
        return None;
    }
    let facing = dir_at(host, level, pos)?;
    let powered = level.block_property(host, pos, "powered").as_deref() == Some("true");
    let part = level.block_property(host, pos, "part").unwrap_or_default();
    let speed = block_data(host, level, pos).map_or(0.0, |n| get_f32(&n, SPEED));
    Some((facing, powered, part, pinion_speed(speed)))
}

/// `canAssembleOn`.
fn can_assemble_on(powered: bool, part: &str, pinion: f32) -> bool {
    !powered
        && match part {
            "end" => pinion < 0.0,
            "middle" => pinion != 0.0,
            "start" => pinion > 0.0,
            _ => false,
        }
}

fn collides_at(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> bool {
    let id = id_at(host, level, pos);
    if crate::fluids::pipes::replaceable(host, level, pos, &id) {
        return false;
    }
    level
        .block_state(host, pos)
        .and_then(|s| level.block_shape(host, s, pos, mod_api::BlockShapeKind::Collision))
        .is_some_and(|b| !b.is_empty())
}

/// `ContraptionCollider.collideBlocks` for blocks at `cells` (with whether they collide)
/// moved to have their anchor at `anchor` (a whole block), heading `d`.
fn colliding(host: &dyn mod_api::Host, level: LevelRef, cells: &[([i32; 3], bool, i32)], anchor: [i32; 3], d: Dir) -> bool {
    let solid: HashMap<[i32; 3], i32> = cells.iter().filter(|c| c.1).map(|c| (c.0, c.2)).collect();
    solid.iter().any(|(q, &code)| {
        !solid.contains_key(&add(*q, d, 1)) && {
            let w = [anchor[0] + q[0], anchor[1] + q[1], anchor[2] + q[2]];
            super::actors::blocks_move(host, level, code, w)
                .unwrap_or_else(|| collides_at(host, level, w))
        }
    })
}

/// One tick of a carriage's block entity: it assembles when the shaft behind it starts
/// turning (`checkAttachedCarriageBlocks`, `tryAssemble`). True when its data changed.
pub fn tick_carriage(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    nbt: &mut Compound,
    glue: &[Glue],
) -> bool {
    let Some(facing) = dir_at(&*host, level, pos) else {
        return false;
    };
    let behind = add(pos, facing, -1);
    let Some((shaft_facing, powered, part, pinion)) = shaft(&*host, level, behind) else {
        return false;
    };
    let speed = block_data(&*host, level, behind).map_or(0.0, |n| get_f32(&n, SPEED));
    let prev = get_f32(nbt, PREV_SHAFT_SPEED);
    if speed == prev {
        return false;
    }
    nbt.insert(PREV_SHAFT_SPEED.into(), f32_tag(speed));
    if !can_assemble_on(powered, &part, pinion) {
        return true;
    }
    let moving = if pinion < 0.0 {
        shaft_facing.opposite()
    } else {
        shaft_facing
    };
    // `GantryContraption.assemble`: the carriage, the block in front, gantry shafts beside it on
    // its own axis (`moveGantryPinion`), and what sticks to them; never the shaft it runs on.
    let along = level.block_property(&*host, pos, "axis_along_first").as_deref() == Some("true");
    let axis = crate::kinetics::kinds::gauge_axis(facing, along);
    let mut frontier = vec![pos, add(pos, facing, 1)];
    for d in Dir::ALL.into_iter().filter(|d| d.axis() == axis) {
        let p = add(pos, d, 1);
        if is_shaft(&id_at(&*host, level, p)) && dir_at(&*host, level, p).is_some_and(|f| f.axis() == axis) {
            frontier.push(p);
        }
    }
    let mut exclude = HashSet::new();
    exclude.insert(behind);
    let Some(blocks) = search(&*host, level, frontier, &exclude, glue) else {
        return true;
    };
    let cells: Vec<([i32; 3], bool, i32)> = blocks
        .iter()
        .map(|b| {
            let q = [b[0] - pos[0], b[1] - pos[1], b[2] - pos[2]];
            (q, collides_at(&*host, level, *b), super::actors::code_at(&*host, level, *b))
        })
        .collect();
    if colliding(&*host, level, &cells, add(pos, moving, 1), moving) {
        return true;
    }
    let mut data = Compound::new();
    data.insert("Facing".into(), Tag::String(facing.name().into()));
    let assembly = StructureAssembly::new(pos, blocks.clone(), [0.5, 0.5, 0.5])
        .with_kind(KIND)
        .with_data(data);
    let Ok(id) = host.assemble_structure(level, &assembly) else {
        return true;
    };
    crate::fx::machines::contraption_assembled(host, level, pos);
    // The carriage's own data is checked out while it ticks, so the structure took it without
    // any: it rides with what it has now, as Create's contraption carries its block entity
    // (clients draw its shaft and cogs from it).
    let mut carried = nbt.clone();
    carried.insert("id".into(), Tag::String("create:kinetic".into()));
    let _ = host.set_structure_block_entity(id, [0, 0, 0], Some(carried));
    let mut state = Compound::new();
    state.insert(STRUCTURE.into(), Tag::Long(id.raw() as i64));
    crate::GLUE.take(&*host, level.dimension_id(), &blocks, pos, &mut state);
    super::actors::start(host, id, &mut state);
    let cells: Vec<Tag> = cells
        .iter()
        .map(|(q, c, a)| Tag::IntArray(vec![q[0], q[1], q[2], *c as i32, *a].into()))
        .collect();
    state.insert("HorizonBlocks".into(), Tag::List(cells.into()));
    MOVING.lock().unwrap().get_or_insert_with(HashMap::new).insert(id.raw(), state);
    true
}

fn cells_of(state: &Compound) -> Vec<([i32; 3], bool, i32)> {
    match state.get(&"HorizonBlocks".into()) {
        Some(Tag::List(l)) => l
            .iter()
            .filter_map(|t| match t {
                Tag::IntArray(v) if v.len() == 5 => Some(([v[0], v[1], v[2]], v[3] != 0, v[4])),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// Every moving gantry of `level` for one tick of it (`GantryContraptionEntity.tick`).
pub fn tick_level(host: &mut dyn ServerHost, level: LevelRef) {
    let time = level.game_time(&*host).unwrap_or(0);
    for id in host.level_structures(level) {
        let Some(info) = host.structure_info(id) else {
            continue;
        };
        if info.kind != KIND {
            continue;
        }
        let mut state = MOVING
            .lock()
            .unwrap()
            .get_or_insert_with(HashMap::new)
            .remove(&id.raw())
            .unwrap_or_else(|| {
                let mut c = Compound::new();
                c.insert(STRUCTURE.into(), Tag::Long(id.raw() as i64));
                c
            });
        // A frozen level still runs this hook: only real ticks move it.
        if matches!(state.get(&"HorizonTime".into()), Some(Tag::Long(t)) if *t == time) {
            MOVING.lock().unwrap().get_or_insert_with(HashMap::new).insert(id.raw(), state);
            continue;
        }
        state.insert("HorizonTime".into(), Tag::Long(time));
        if tick_one(host, level, id, &info, &mut state) {
            MOVING.lock().unwrap().get_or_insert_with(HashMap::new).insert(id.raw(), state);
        }
    }
}

/// False when it was put down.
fn tick_one(
    host: &mut dyn ServerHost,
    level: LevelRef,
    id: MovingStructureId,
    info: &mod_api::MovingStructureInfo,
    state: &mut Compound,
) -> bool {
    let facing = match info.data.get(&"Facing".into()) {
        Some(Tag::String(s)) => Dir::parse(&s.to_string_lossy()).unwrap_or(Dir::Up),
        _ => Dir::Up,
    };
    let age = crate::kinetics::world::get_i32(state, "HorizonAge") + 1;
    state.insert("HorizonAge".into(), Tag::Int(age));
    let centre = info.pose.position;
    let cell = centre.map(|v| v.floor() as i32);
    let shaft_pos = add(cell, facing, -1);
    // `checkPinionShaft`.
    let Some((shaft_facing, powered, part, pinion)) = shaft(&*host, level, shaft_pos) else {
        put_down(host, level, id, state);
        return false;
    };
    if powered || pinion == 0.0 {
        put_down(host, level, id, state);
        return false;
    }
    let n = shaft_facing.normal();
    let step = [n[0] as f64 * pinion as f64, n[1] as f64 * pinion as f64, n[2] as f64 * pinion as f64];
    let current = centre[axis_index(shaft_facing)];
    let next = current + step[axis_index(shaft_facing)];
    let positive = if shaft_facing.positive() { 1.0 } else { -1.0 };
    if ((current.floor() + 0.5) < next) != (pinion * positive < 0.0) && !can_assemble_on(powered, &part, pinion) {
        put_down(host, level, id, state);
        return false;
    }
    let stalled = super::actors::tick(host, level, state, super::actors::Drive { bearing: None, mounted: false });
    // `collideBlocks`, then the move (not in its first ticks, nor while stalled).
    let moving = if pinion < 0.0 { shaft_facing.opposite() } else { shaft_facing };
    let mut anchor = [0; 3];
    for i in 0..3 {
        anchor[i] = (centre[i] + step[i] - 0.5).floor() as i32;
    }
    if moving.positive() {
        anchor = add(anchor, moving, 1);
    }
    if colliding(&*host, level, &cells_of(state), anchor, moving) {
        put_down(host, level, id, state);
        return false;
    }
    if !stalled && age > 2 {
        let position = [centre[0] + step[0], centre[1] + step[1], centre[2] + step[2]];
        let _ = host.set_structure_pose(id, StructurePose { position, rotation: [0.0, 0.0, 0.0, 1.0] });
    }
    true
}

fn axis_index(d: Dir) -> usize {
    match d.axis() {
        crate::kinetics::geometry::Axis::X => 0,
        crate::kinetics::geometry::Axis::Y => 1,
        crate::kinetics::geometry::Axis::Z => 2,
    }
}

fn put_down(host: &mut dyn ServerHost, level: LevelRef, id: MovingStructureId, state: &mut Compound) {
    super::actors::stop(host, level, state);
    if let Ok(report) = host.disassemble_structure(id) {
        crate::fx::machines::contraption_disassembled(host, level, &report);
        crate::GLUE.restore(&*host, level.dimension_id(), state, &report);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shaft_turning_forward_carries_from_its_start_and_middle_only() {
        assert!(can_assemble_on(false, "start", 0.1));
        assert!(!can_assemble_on(false, "end", 0.1));
        assert!(can_assemble_on(false, "middle", -0.1));
        assert!(!can_assemble_on(true, "middle", 0.1));
        assert_eq!(pinion_speed(16.0), -0.03125);
    }
}
