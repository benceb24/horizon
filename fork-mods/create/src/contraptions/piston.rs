//! The mechanical piston (`MechanicalPistonBlockEntity`, `LinearActuatorBlockEntity`,
//! `PistonContraption`).
//!
//! When its speed changes the piston assembles the next tick (`assembleNextTick`): its extension
//! poles in front (with the head, when extended) and behind it give the range, and the line of
//! blocks in front of the head (up to 16, `maxChassisRange`) with everything stuck, attached or
//! glued to them is carried (a sticky piston pulls the one block in front when retracting).
//! It then moves `clamp(rpm / 512, ±0.49)` blocks a tick, out or in by the speed's sign and its
//! facing, until it reaches either end or the blocks it carries would run into a block, and puts
//! everything back (`MOVE_PLACE`): the head where it stopped, poles between, the rest behind.
//!
//! The pushed blocks ride on one engine structure; the poles and the head are taken out of the
//! level while it moves and drawn by the piston's renderer (Create draws them as part of the
//! contraption). Block entity keys as Create's: `Running`, `Offset`, `ExtensionLength`.

use std::collections::HashSet;

use mod_api::{
    BlockUpdateFlags, Compound, LevelRef, MovingStructureId, ServerHost, StructureAssembly,
    StructurePose, Tag,
};

use super::{STRUCTURE, add, glue::Glue, id_at, movement_allowed, movement_necessary};
use crate::kinetics::geometry::{Axis, Dir};
use crate::kinetics::world::{SPEED, bool_tag, f32_tag, get_bool, get_f32, get_i32};

pub const RUNNING: &str = "Running";
pub const OFFSET: &str = "Offset";
pub const LENGTH: &str = "ExtensionLength";
/// Port keys: the extension at assembly, the speed last seen, the carried blocks' offsets from
/// the head with whether they collide, and the structure's anchor offset from the head.
const INITIAL: &str = "HorizonInitial";
const PREV_SPEED: &str = "HorizonPrevSpeed";
const ASSEMBLE: &str = "HorizonAssemble";
const BLOCKS: &str = "HorizonBlocks";
const ANCHOR: &str = "HorizonAnchor";
/// Port key: `waitingForSpeedChange` (a mode that keeps the contraption held it stopped).
const WAITING: &str = "HorizonWaiting";

/// `tryDisassemble` at the whole offset `at`: the movement mode (`ScrollValue`: place, place
/// only where it started, never place) decides; a contraption kept waits for the next change
/// of speed. True when it was put down.
fn try_disassemble(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    facing: Dir,
    nbt: &mut Compound,
    at: i32,
) -> bool {
    let mode = get_i32(nbt, crate::kinetics::world::SCROLL_VALUE);
    if mode == 2 || mode == 1 && at != get_i32(nbt, INITIAL) {
        nbt.insert(WAITING.into(), bool_tag(true));
        nbt.insert(OFFSET.into(), f32_tag(at as f32));
        pose(host, nbt, facing, at as f32);
        return false;
    }
    disassemble(host, level, pos, facing, nbt, at);
    true
}

pub fn is_piston(id: &str) -> bool {
    matches!(
        id,
        "create:mechanical_piston" | "create:sticky_mechanical_piston"
    )
}

fn is_pole(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3], axis: Axis) -> bool {
    id_at(host, level, pos) == "create:piston_extension_pole"
        && level
            .block_property(host, pos, "facing")
            .and_then(|f| Dir::parse(&f))
            .is_some_and(|f| f.axis() == axis)
}

fn is_head(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> bool {
    id_at(host, level, pos) == "create:mechanical_piston_head"
}

/// `getMovementSpeed` before the clamp to the range: out (positive) or in.
pub fn movement_speed(speed: f32, facing: Dir) -> f32 {
    let s = (speed / 512.0).max(-0.49).min(0.49);
    let step = if facing.positive() { 1.0 } else { -1.0 };
    let modifier = step * if facing.axis() == Axis::Z { -1.0 } else { 1.0 };
    s * -modifier
}

/// `Mth.clamp` (no panic when the bounds cross).
fn clampf(v: f32, lo: f32, hi: f32) -> f32 {
    if v < lo { lo } else { v.min(hi) }
}

fn grid(offset: f32, len: i32) -> i32 {
    ((offset + 0.5) as i32).clamp(0, len)
}

fn sub(a: [i32; 3], b: [i32; 3]) -> [i32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn plus(a: [i32; 3], b: [i32; 3]) -> [i32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn collides_at(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> bool {
    let id = id_at(host, level, pos);
    if id == "minecraft:cocoa" {
        return false;
    }
    if crate::fluids::pipes::replaceable(host, level, pos, &id) {
        return false;
    }
    let Some(state) = level.block_state(host, pos) else {
        return true;
    };
    !level
        .block_shape(host, state, pos, mod_api::BlockShapeKind::Collision)
        .unwrap_or_default()
        .is_empty()
}

/// The carried shape in offsets from the head (`q`): the pole line from `-len` to the head, and
/// the pushed blocks with whether they collide.
struct Shape {
    cells: Vec<([i32; 3], bool)>,
    /// The actors among them (`actors::code_at`).
    actors: std::collections::HashMap<[i32; 3], i32>,
}

impl Shape {
    fn read(nbt: &Compound, facing: Dir, len: i32) -> Shape {
        let mut cells: Vec<([i32; 3], bool)> =
            (0..=len).map(|k| (add([0; 3], facing, -k), true)).collect();
        let mut actors = std::collections::HashMap::new();
        if let Some(Tag::List(list)) = nbt.get(&BLOCKS.into()) {
            for t in list.iter() {
                if let Tag::IntArray(v) = t
                    && v.len() >= 4
                {
                    cells.push(([v[0], v[1], v[2]], v[3] != 0));
                    if v.len() > 4 && v[4] != 0 {
                        actors.insert([v[0], v[1], v[2]], v[4]);
                    }
                }
            }
        }
        Shape { cells, actors }
    }

    /// `createColliders`: blocks with a collision box whose neighbour towards `d` isn't one.
    fn colliders(&self, d: Dir) -> Vec<[i32; 3]> {
        let solid: HashSet<[i32; 3]> = self.cells.iter().filter(|c| c.1).map(|c| c.0).collect();
        solid
            .iter()
            .copied()
            .filter(|q| !solid.contains(&add(*q, d, 1)))
            .collect()
    }
}

/// `ContraptionCollider.isCollidingWithWorld` for the shape with its head at `head` (a whole
/// block position) moving towards `d`.
fn colliding(
    host: &dyn mod_api::Host,
    level: LevelRef,
    shape: &Shape,
    head: [i32; 3],
    d: Dir,
) -> bool {
    shape.colliders(d).into_iter().any(|q| {
        let at = plus(head, q);
        match shape.actors.get(&q) {
            Some(&code) => super::actors::blocks_move(host, level, code, at).unwrap_or(true),
            None => collides_at(host, level, at),
        }
    })
}

/// The head's block once moved `o` from the piston, as `BlockPos.containing` of the contraption's
/// position, stepped on when it moves towards a positive axis (`collideBlocks`).
fn grid_head(piston: [i32; 3], facing: Dir, o: f32, moving: Dir) -> [i32; 3] {
    let n = facing.normal();
    let mut p = [0; 3];
    for i in 0..3 {
        p[i] = (piston[i] as f32 + n[i] as f32 * o).floor() as i32;
    }
    if moving.positive() {
        p = add(p, moving, 1);
    }
    p
}

pub struct Out {
    pub changed: bool,
    pub sync: bool,
}

fn set_state(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], value: &str) {
    crate::kinetics::world::set_property(host, level, pos, "state", value);
}

/// One server tick of the piston at `pos`.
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
        nbt.insert(OFFSET.into(), f32_tag(0.0));
        nbt.insert(LENGTH.into(), Tag::Int(0));
        out.changed = true;
    }
    let speed = get_f32(nbt, SPEED);
    let prev = get_f32(nbt, PREV_SPEED);
    let running = get_bool(nbt, RUNNING);
    // The contraption's actors tick before its controller (entities before block entities).
    let stalled =
        running && super::actors::tick(host, level, nbt, super::actors::Drive { bearing: None, mounted: false });
    let mut offset = get_f32(nbt, OFFSET);
    let len = get_i32(nbt, LENGTH);
    if speed != prev {
        // `onSpeedChanged`.
        nbt.insert(PREV_SPEED.into(), f32_tag(speed));
        nbt.insert(ASSEMBLE.into(), bool_tag(true));
        nbt.remove(&WAITING.into());
        // A turn the other way puts it on a whole block first; losing its source (speed 0)
        // doesn't (Create's `removeSource` path keeps the offset).
        if running && prev != 0.0 && speed != 0.0 && speed.signum() != prev.signum() {
            offset = ((offset * 16.0).round() as i32 / 16) as f32;
            nbt.insert(OFFSET.into(), f32_tag(offset));
            pose(host, nbt, facing, offset);
        }
        out.changed = true;
    }
    if get_bool(nbt, ASSEMBLE) {
        nbt.insert(ASSEMBLE.into(), bool_tag(false));
        out.changed = true;
        if running {
            if speed == 0.0 {
                try_disassemble(host, level, pos, facing, nbt, grid(offset, len));
                out.sync = true;
            }
        } else if speed != 0.0 {
            out.sync |= assemble(host, level, pos, facing, nbt, speed, glue);
        }
        return out;
    }
    if !running {
        return out;
    }
    if get_bool(nbt, WAITING) {
        return out;
    }
    if stalled {
        // An actor is breaking a block: the contraption holds still.
        out.changed = true;
        return out;
    }
    let m = clampf(movement_speed(speed, facing), -offset, len as f32 - offset);
    // A sequenced gearshift's TURN_DISTANCE stops it at the distance (`sequencedOffsetLimit`).
    let m = crate::kinetics::more::sequencer::piston_step(nbt, m);
    let new = offset + m;
    if m != 0.0 {
        let moving = if m > 0.0 { facing } else { facing.opposite() };
        let shape = Shape::read(nbt, facing, len);
        if colliding(
            &*host,
            level,
            &shape,
            grid_head(pos, facing, new, moving),
            moving,
        ) {
            // `collided`: back to the grid, then put down.
            let g = grid(offset, len) as f32;
            let at = grid(g - m, len);
            nbt.insert(OFFSET.into(), f32_tag(at as f32));
            if try_disassemble(host, level, pos, facing, nbt, at) && m > 0.0 {
                nbt.insert(ASSEMBLE.into(), bool_tag(true));
            }
            out.changed = true;
            out.sync = true;
            return out;
        }
    }
    offset = new;
    nbt.insert(OFFSET.into(), f32_tag(offset));
    out.changed = true;
    if offset <= 0.0 || offset >= len as f32 {
        let at = if offset <= 0.0 { 0 } else { len };
        nbt.insert(OFFSET.into(), f32_tag(at as f32));
        try_disassemble(host, level, pos, facing, nbt, at);
        out.sync = true;
        return out;
    }
    pose(host, nbt, facing, offset);
    // Clients draw the poles and head from the offset: send it every tick while moving.
    out.sync = true;
    out
}

/// Moves the carried blocks to `offset` (`resetContraptionToOffset`).
fn pose(host: &mut dyn ServerHost, nbt: &Compound, facing: Dir, offset: f32) {
    let Some(id) = super::structure_id(nbt) else {
        return;
    };
    let Some(info) = host.structure_info(id) else {
        return;
    };
    let initial = get_i32(nbt, INITIAL) as f32;
    let origin = info.origin;
    let n = facing.normal();
    let d = (offset - initial) as f64;
    let position = [
        origin[0] as f64 + 0.5 + n[0] as f64 * d,
        origin[1] as f64 + 0.5 + n[1] as f64 * d,
        origin[2] as f64 + 0.5 + n[2] as f64 * d,
    ];
    let _ = host.set_structure_pose(
        id,
        StructurePose {
            position,
            rotation: [0.0, 0.0, 0.0, 1.0],
        },
    );
}

/// `assemble`: true when it started moving.
fn assemble(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    facing: Dir,
    nbt: &mut Compound,
    speed: f32,
    glue: &[Glue],
) -> bool {
    let id = id_at(&*host, level, pos);
    let sticky = id == "create:sticky_mechanical_piston";
    let axis = facing.axis();
    // `collectExtensions`.
    let mut front = 0;
    if level.block_property(&*host, pos, "state").as_deref() == Some("extended") {
        loop {
            let next = add(pos, facing, front + 1);
            let head = is_head(&*host, level, next)
                && level
                    .block_property(&*host, next, "facing")
                    .and_then(|f| Dir::parse(&f))
                    == Some(facing);
            if !(is_pole(&*host, level, next, axis) || head) {
                break;
            }
            front += 1;
            if head || front > 64 {
                break;
            }
        }
    }
    let mut back = 0;
    while is_pole(&*host, level, add(pos, facing, -(back + 1)), axis) && front + back < 64 {
        back += 1;
    }
    let len = front + back;
    if len == 0 {
        return false;
    }
    // `getMovementSpeed` clamps by the offset and range the block entity still has from its last
    // run (a fresh piston: 0 and 0), so a piston placed extended can't start pulling back.
    let m = movement_speed(speed, facing);
    let old_offset = get_f32(nbt, OFFSET);
    let old_len = get_i32(nbt, LENGTH) as f32;
    let retract = clampf(m, -old_offset, old_len - old_offset) < 0.0;
    // `addToInitialFrontier`.
    let mut frontier = Vec::new();
    if !retract || sticky {
        for k in 0..=super::MAX_CHASSIS_RANGE {
            if k == 1 && retract {
                break;
            }
            let p = add(pos, facing, front + 1 + k);
            if !movement_necessary(&*host, level, p) {
                break;
            }
            let pid = id_at(&*host, level, p);
            if pid == "create:mechanical_piston_head"
                && level
                    .block_property(&*host, p, "facing")
                    .and_then(|f| Dir::parse(&f))
                    == Some(if retract { facing } else { facing.opposite() })
            {
                break;
            }
            if !movement_allowed(&pid) {
                if retract {
                    break;
                }
                return false;
            }
            if retract && pid.ends_with("_glazed_terracotta") {
                break;
            }
            frontier.push(p);
            if super::not_supportive(&*host, level, p, if retract { facing.opposite() } else { facing }) {
                break;
            }
        }
    }
    let mut exclude: HashSet<[i32; 3]> = HashSet::new();
    for k in -back..=front {
        exclude.insert(add(pos, facing, k));
    }
    let forced = if retract { facing.opposite() } else { facing };
    let Some(blocks) = super::search_forced(&*host, level, frontier, &exclude, glue, Some(forced))
    else {
        return false;
    };
    // The shape, from the head at `pos + facing * front`.
    let head = add(pos, facing, front);
    let mut cells = Vec::new();
    for b in &blocks {
        let collides = level
            .block_state(&*host, *b)
            .and_then(|s| level.block_shape(&*host, s, *b, mod_api::BlockShapeKind::Collision))
            .is_some_and(|boxes| !boxes.is_empty());
        let q = sub(*b, head);
        let actor = super::actors::code_at(&*host, level, *b);
        cells.push(Tag::IntArray(
            vec![q[0], q[1], q[2], collides as i32, actor].into(),
        ));
    }
    nbt.insert(BLOCKS.into(), Tag::List(cells.into()));
    let shape = Shape::read(nbt, facing, len);
    let moving = if m > 0.0 { facing } else { facing.opposite() };
    if colliding(&*host, level, &shape, add(head, moving, 1), moving) {
        nbt.remove(&BLOCKS.into());
        return false;
    }
    nbt.insert(LENGTH.into(), Tag::Int(len));
    let clamped = clampf(m, -old_offset, len as f32 - old_offset);
    let sign = if clamped == 0.0 {
        0.0
    } else {
        clamped.signum()
    };
    let resulting = front as f32 + sign * 0.5;
    if resulting <= 0.0 || resulting >= len as f32 {
        nbt.remove(&BLOCKS.into());
        return false;
    }
    // Run: the poles and the head leave the level, the pushed blocks become a structure.
    let air = host.block_state_id("minecraft:air");
    for k in (-back..=front).filter(|k| *k != 0) {
        if let Some(air) = air {
            let _ = level.set_block(
                host,
                add(pos, facing, k),
                air,
                BlockUpdateFlags::CLIENTS | BlockUpdateFlags::MOVE_BY_PISTON,
            );
        }
    }
    set_state(host, level, pos, "moving");
    nbt.remove(&STRUCTURE.into());
    if let Some(first) = blocks.first() {
        let sticky = id_at(&*host, level, pos) == "create:sticky_mechanical_piston";
        let assembly = StructureAssembly::new(*first, blocks.clone(), [0.5, 0.5, 0.5])
            .with_kind("create:piston")
            .with_data(super::more::removed::piston_data(pos, facing, sticky, len, front));
        if let Ok(id) = host.assemble_structure(level, &assembly) {
            nbt.insert(STRUCTURE.into(), Tag::Long(id.raw() as i64));
            crate::fx::machines::contraption_assembled(host, level, pos);
            super::actors::start(host, id, nbt);
            crate::GLUE.take(&*host, level.dimension_id(), &blocks, *first, nbt);
            let a = sub(*first, head);
            nbt.insert(ANCHOR.into(), Tag::IntArray(a.to_vec().into()));
        }
    }
    nbt.insert(RUNNING.into(), bool_tag(true));
    nbt.insert(OFFSET.into(), f32_tag(front as f32));
    nbt.insert(LENGTH.into(), Tag::Int(len));
    nbt.insert(INITIAL.into(), Tag::Int(front));
    true
}

/// `disassemble` at the whole offset `at`: the carried blocks go down there, the head and poles
/// are put back around the piston.
fn disassemble(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    facing: Dir,
    nbt: &mut Compound,
    at: i32,
) {
    let len = get_i32(nbt, LENGTH);
    pose(host, nbt, facing, at as f32);
    super::actors::stop(host, level, nbt);
    if let Some(id) = super::structure_id(nbt)
        && let Ok(report) = host.disassemble_structure(id)
    {
        crate::fx::machines::controlled_disassembled(host, level, &report);
        crate::GLUE.restore(&*host, level.dimension_id(), nbt, &report);
    }
    let sticky = id_at(&*host, level, pos) == "create:sticky_mechanical_piston";
    let pole = host.block_state_id(&format!(
        "create:piston_extension_pole[facing={}]",
        facing.name()
    ));
    let head = host.block_state_id(&format!(
        "create:mechanical_piston_head[facing={},type={}]",
        facing.name(),
        if sticky { "sticky" } else { "normal" }
    ));
    let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
    if let Some(pole) = pole {
        for k in 1..at {
            let _ = level.set_block(host, add(pos, facing, k), pole, flags);
        }
        for k in 1..=(len - at) {
            let _ = level.set_block(host, add(pos, facing, -k), pole, flags);
        }
    }
    if at > 0
        && let Some(head) = head
    {
        let _ = level.set_block(host, add(pos, facing, at), head, flags);
    }
    set_state(
        host,
        level,
        pos,
        if at > 0 { "extended" } else { "retracted" },
    );
    nbt.insert(RUNNING.into(), bool_tag(false));
    nbt.remove(&WAITING.into());
    nbt.remove(&STRUCTURE.into());
    nbt.remove(&BLOCKS.into());
    nbt.remove(&ANCHOR.into());
}

/// The structure a piston drives, for the renderer: its id, if running.
pub fn structure(nbt: &Compound) -> Option<MovingStructureId> {
    super::structure_id(nbt)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positive_speed_extends_south_and_retracts_east() {
        assert!(movement_speed(16.0, Dir::South) > 0.0);
        assert!(movement_speed(16.0, Dir::East) < 0.0);
        assert_eq!(movement_speed(512.0, Dir::South), 0.49);
    }

    #[test]
    fn grid_rounds_half_up_within_range() {
        assert_eq!(grid(1.5, 3), 2);
        assert_eq!(grid(1.49, 3), 1);
        assert_eq!(grid(7.0, 3), 3);
    }
}
