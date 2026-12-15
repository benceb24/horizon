//! The rope pulley (`PulleyBlockEntity`, `PulleyContraption`).
//!
//! When its speed changes the pulley assembles the next tick: its rope and magnet below give its
//! offset, the block under the magnet and everything stuck, attached or glued to it is carried
//! (the rope column itself never is). Positive speed lowers it `clamp(rpm / 512, ±0.49)` blocks a
//! tick, negative raises it, until the top (offset 0), its range (down to the world's bottom,
//! at most 384) or the blocks would run into something; then the blocks go down with rope above
//! them and the magnet on top (`MOVE_PLACE`). A pulley with nothing hanging lowers its bare rope
//! and picks up the first block it reaches (`visitNewPosition`). Not ported: mirrored pulleys
//! side by side. Block entity keys as Create's: `Running`, `Offset`, `InitialOffset`.

use std::collections::HashSet;

use mod_api::{
    BlockUpdateFlags, Compound, LevelRef, ServerHost, StructureAssembly, StructurePose, Tag,
};

use super::{STRUCTURE, glue::Glue, id_at, movement_necessary, search};
use crate::kinetics::world::{SPEED, bool_tag, f32_tag, get_bool, get_f32, get_i32};

pub const RUNNING: &str = "Running";
pub const OFFSET: &str = "Offset";
pub const INITIAL: &str = "InitialOffset";
const PREV_SPEED: &str = "HorizonPrevSpeed";
const ASSEMBLE: &str = "HorizonAssemble";
const BLOCKS: &str = "HorizonBlocks";
/// Port key: `waitingForSpeedChange`.
const WAITING: &str = "HorizonWaiting";

/// `tryDisassemble`: as the movement mode (`ScrollValue`) lets it; true when put down.
fn try_disassemble(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    nbt: &mut Compound,
    range: i32,
) -> bool {
    let mode = get_i32(nbt, crate::kinetics::world::SCROLL_VALUE);
    let at = grid(get_f32(nbt, OFFSET), range);
    if mode == 2 || mode == 1 && at != get_i32(nbt, INITIAL) {
        nbt.insert(WAITING.into(), bool_tag(true));
        nbt.insert(OFFSET.into(), f32_tag(at as f32));
        pose(host, nbt, at as f32);
        return false;
    }
    disassemble(host, level, pos, nbt, range);
    true
}

/// `kinetics.maxRopeLength`.
pub const MAX_ROPE: i32 = 384;

fn below(p: [i32; 3], n: i32) -> [i32; 3] {
    [p[0], p[1] - n, p[2]]
}

fn clampf(v: f32, lo: f32, hi: f32) -> f32 {
    if v < lo { lo } else { v.min(hi) }
}

/// `getMovementSpeed`: down for positive speed.
pub fn movement_speed(speed: f32) -> f32 {
    clampf(speed / 512.0, -0.49, 0.49)
}

/// `getExtensionRange`: down to the world's bottom, at most `MAX_ROPE`.
fn range(pos: [i32; 3], min_y: i32) -> i32 {
    ((pos[1] - 1) - min_y).clamp(0, MAX_ROPE)
}

fn grid(offset: f32, range: i32) -> i32 {
    ((offset + 0.5) as i32).clamp(0, range)
}

fn collides_at(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> bool {
    let id = id_at(host, level, pos);
    if crate::fluids::pipes::replaceable(host, level, pos, &id) || id == "minecraft:cocoa" {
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

/// The carried blocks' offsets from the anchor, those with a collision box.
fn cells(nbt: &Compound) -> std::collections::HashMap<[i32; 3], i32> {
    let mut out = std::collections::HashMap::new();
    if let Some(Tag::List(list)) = nbt.get(&BLOCKS.into()) {
        for t in list.iter() {
            if let Tag::IntArray(v) = t
                && v.len() >= 4
                && v[3] != 0
            {
                out.insert([v[0], v[1], v[2]], v.get(4).copied().unwrap_or(0));
            }
        }
    }
    out
}

/// `isCollidingWithWorld` with the anchor at `anchor`, moving down or up.
fn colliding(
    host: &dyn mod_api::Host,
    level: LevelRef,
    cells: &std::collections::HashMap<[i32; 3], i32>,
    anchor: [i32; 3],
    down: bool,
) -> bool {
    let dy = if down { -1 } else { 1 };
    cells
        .iter()
        .filter(|(q, _)| !cells.contains_key(&[q[0], q[1] + dy, q[2]]))
        .any(|(q, &code)| {
            let at = [anchor[0] + q[0], anchor[1] + q[1], anchor[2] + q[2]];
            // The anchor going up may enter its own magnet's place.
            if !down && *q == [0, 0, 0] && id_at(host, level, at) == "create:pulley_magnet" {
                return false;
            }
            super::actors::blocks_move(host, level, code, at)
                .unwrap_or_else(|| collides_at(host, level, at))
        })
}

pub struct Out {
    pub changed: bool,
    pub sync: bool,
}

/// One server tick of the pulley at `pos` in a level whose lowest block is `min_y`.
pub fn tick(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    min_y: i32,
    nbt: &mut Compound,
    glue: &[Glue],
) -> Out {
    let mut out = Out {
        changed: false,
        sync: false,
    };
    if nbt.get(&RUNNING.into()).is_none() {
        nbt.insert(RUNNING.into(), bool_tag(false));
        nbt.insert(OFFSET.into(), f32_tag(0.0));
        nbt.insert(INITIAL.into(), Tag::Int(0));
        out.changed = true;
    }
    let speed = get_f32(nbt, SPEED);
    let prev = get_f32(nbt, PREV_SPEED);
    let running = get_bool(nbt, RUNNING);
    // The contraption's actors tick before its controller (entities before block entities).
    let stalled =
        running && super::actors::tick(host, level, nbt, super::actors::Drive { bearing: None, mounted: false });
    let mut offset = get_f32(nbt, OFFSET);
    let range = range(pos, min_y);
    if speed != prev {
        nbt.insert(PREV_SPEED.into(), f32_tag(speed));
        nbt.insert(ASSEMBLE.into(), bool_tag(true));
        nbt.remove(&WAITING.into());
        if running && prev != 0.0 && speed != 0.0 && speed.signum() != prev.signum() {
            offset = ((offset * 16.0).round() as i32 / 16) as f32;
            nbt.insert(OFFSET.into(), f32_tag(offset));
            pose(host, nbt, offset);
        }
        out.changed = true;
    }
    if get_bool(nbt, ASSEMBLE) {
        nbt.insert(ASSEMBLE.into(), bool_tag(false));
        out.changed = true;
        out.sync = true;
        if running {
            if speed == 0.0 {
                try_disassemble(host, level, pos, nbt, range);
            }
        } else if speed != 0.0 {
            assemble(host, level, pos, nbt, speed, range, glue);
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
    let m = movement_speed(speed);
    let new = offset + m;
    let carrying = super::structure_id(nbt).is_some();
    if new as i32 != offset as i32 && !carrying && speed > 0.0 {
        // `visitNewPosition`: bare rope reaching a block takes it.
        let at = below(pos, (offset + m) as i32 + 1);
        if movement_necessary(&*host, level, at) {
            disassemble(host, level, pos, nbt, range);
            nbt.insert(ASSEMBLE.into(), bool_tag(true));
            nbt.insert(OFFSET.into(), f32_tag(new));
            out.changed = true;
            out.sync = true;
            return out;
        }
    }
    if carrying && m != 0.0 {
        let anchor = anchor_at(nbt, pos, new, m < 0.0);
        if colliding(&*host, level, &cells(nbt), anchor, m > 0.0) {
            let g = grid(offset, range) as f32;
            offset = grid(g - m, range) as f32;
            nbt.insert(OFFSET.into(), f32_tag(offset));
            try_disassemble(host, level, pos, nbt, range);
            out.changed = true;
            out.sync = true;
            return out;
        }
    }
    offset = new;
    nbt.insert(OFFSET.into(), f32_tag(offset));
    out.changed = true;
    out.sync = true;
    if offset <= 0.0 || offset >= range as f32 {
        let at = if offset <= 0.0 { 0.0 } else { range as f32 };
        nbt.insert(OFFSET.into(), f32_tag(at));
        try_disassemble(host, level, pos, nbt, range);
        return out;
    }
    pose(host, nbt, offset);
    out
}

/// The block the carried anchor is in at `offset`, stepped up when moving up (`collideBlocks`).
fn anchor_at(nbt: &Compound, pos: [i32; 3], offset: f32, up: bool) -> [i32; 3] {
    let initial = get_i32(nbt, INITIAL);
    // The anchor starts `initial + 1` below the pulley.
    let y = pos[1] as f32 - (initial + 1) as f32 + (initial as f32 - offset);
    let mut cell = [pos[0], y.floor() as i32, pos[2]];
    if up {
        cell[1] += 1;
    }
    cell
}

fn pose(host: &mut dyn ServerHost, nbt: &Compound, offset: f32) {
    let Some(id) = super::structure_id(nbt) else {
        return;
    };
    let Some(info) = host.structure_info(id) else {
        return;
    };
    let initial = get_i32(nbt, INITIAL) as f32;
    let o = info.origin;
    let _ = host.set_structure_pose(
        id,
        StructurePose {
            position: [
                o[0] as f64 + 0.5,
                o[1] as f64 + 0.5 + (initial - offset) as f64,
                o[2] as f64 + 0.5,
            ],
            rotation: [0.0, 0.0, 0.0, 1.0],
        },
    );
}

fn assemble(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    nbt: &mut Compound,
    speed: f32,
    range: i32,
    glue: &[Glue],
) {
    let mut i = 1;
    while i <= MAX_ROPE {
        let id = id_at(&*host, level, below(pos, i));
        if id != "create:rope" && id != "create:pulley_magnet" {
            break;
        }
        i += 1;
    }
    let offset = i - 1;
    if offset >= range && speed > 0.0 || offset <= 0 && speed < 0.0 {
        return;
    }
    let anchor = below(pos, offset + 1);
    let initial = offset;
    let mut exclude = HashSet::new();
    for y in (anchor[1] + 1)..=(anchor[1] + initial + 1) {
        exclude.insert([anchor[0], y, anchor[2]]);
    }
    let found = search(&*host, level, vec![anchor], &exclude, glue);
    let mut can = found.is_some();
    let blocks = found.unwrap_or_default();
    let mut list = Vec::new();
    for b in &blocks {
        let collides = level
            .block_state(&*host, *b)
            .and_then(|s| level.block_shape(&*host, s, *b, mod_api::BlockShapeKind::Collision))
            .is_some_and(|boxes| !boxes.is_empty());
        let q = [b[0] - anchor[0], b[1] - anchor[1], b[2] - anchor[2]];
        let actor = super::actors::code_at(&*host, level, *b);
        list.push(Tag::IntArray(
            vec![q[0], q[1], q[2], collides as i32, actor].into(),
        ));
    }
    nbt.insert(BLOCKS.into(), Tag::List(list.into()));
    if can {
        let down = speed > 0.0;
        let step = [anchor[0], anchor[1] + if down { -1 } else { 1 }, anchor[2]];
        if colliding(&*host, level, &cells(nbt), step, down) {
            can = false;
        }
    }
    if !can && speed > 0.0 {
        nbt.remove(&BLOCKS.into());
        return;
    }
    // `removeRopes`.
    if let Some(air) = host.block_state_id("minecraft:air") {
        for k in 1..=offset {
            let _ = level.set_block(
                host,
                below(pos, k),
                air,
                BlockUpdateFlags::CLIENTS | BlockUpdateFlags::MOVE_BY_PISTON,
            );
        }
    }
    nbt.remove(&STRUCTURE.into());
    if can && !blocks.is_empty() {
        let assembly = StructureAssembly::new(anchor, blocks.clone(), [0.5, 0.5, 0.5])
            .with_kind("create:pulley")
            .with_data(super::more::removed::owner_data(pos));
        if let Ok(id) = host.assemble_structure(level, &assembly) {
            nbt.insert(STRUCTURE.into(), Tag::Long(id.raw() as i64));
            super::actors::start(host, id, nbt);
            crate::GLUE.take(&*host, level.dimension_id(), &blocks, anchor, nbt);
        }
    } else {
        nbt.remove(&BLOCKS.into());
    }
    nbt.insert(RUNNING.into(), bool_tag(true));
    nbt.insert(OFFSET.into(), f32_tag(offset as f32));
    nbt.insert(INITIAL.into(), Tag::Int(initial));
}

fn disassemble(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    nbt: &mut Compound,
    range: i32,
) {
    let offset = grid(get_f32(nbt, OFFSET), range);
    nbt.insert(OFFSET.into(), f32_tag(offset as f32));
    pose(host, nbt, offset as f32);
    let flags = BlockUpdateFlags::CLIENTS | BlockUpdateFlags::MOVE_BY_PISTON;
    if offset > 0
        && let Some(magnet) = host.block_state_id("create:pulley_magnet")
    {
        let _ = level.set_block(host, below(pos, offset), magnet, flags);
    }
    if let Some(rope) = host.block_state_id("create:rope") {
        for k in 1..offset {
            let _ = level.set_block(host, below(pos, k), rope, flags);
        }
    }
    super::actors::stop(host, level, nbt);
    if let Some(id) = super::structure_id(nbt)
        && let Ok(report) = host.disassemble_structure(id)
    {
        crate::fx::machines::contraption_disassembled(host, level, &report);
        crate::GLUE.restore(&*host, level.dimension_id(), nbt, &report);
    }
    nbt.remove(&STRUCTURE.into());
    nbt.remove(&BLOCKS.into());
    nbt.insert(RUNNING.into(), bool_tag(false));
    nbt.remove(&WAITING.into());
    nbt.insert(INITIAL.into(), Tag::Int(0));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positive_speed_lowers_up_to_half_a_block() {
        assert!(movement_speed(16.0) > 0.0);
        assert_eq!(movement_speed(-512.0), -0.49);
    }
}
