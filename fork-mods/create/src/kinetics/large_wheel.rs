//! The large water wheel's 3x3 (`LargeWaterWheelBlock.tick`, `WaterWheelStructuralBlock`): the
//! eight blocks around the wheel in its plane are `water_wheel_structure`s pointing (`facing`) at
//! the wheel, or at the structure block between them and the wheel for the corners. A wheel with
//! a block in the way of its structure breaks (no drops, as Create; placement checks the space
//! first, `LargeWaterWheelBlockItem`). Breaking a structure block breaks the wheel with its drops
//! (`onRemove`); a wheel that goes takes its structure blocks with it.

use mod_api::{Host, LevelRef, ServerHost};

use super::geometry::{Axis, Dir, add};
use crate::wrench::clockwise;

pub const STRUCTURE: &str = "create:water_wheel_structure";
pub const WHEEL: &str = "create:large_water_wheel";

/// The structure blocks of a wheel at the origin on `axis`, with the facing each one has.
pub fn structure(axis: Axis) -> Vec<([i32; 3], Dir)> {
    let mut out = Vec::new();
    for side in Dir::ALL {
        if side.axis() == axis {
            continue;
        }
        for secondary in [false, true] {
            let target = if secondary {
                clockwise(side, axis)
            } else {
                side
            };
            let from = if secondary { side.normal() } else { [0, 0, 0] };
            out.push((add(from, target.normal()), target.opposite()));
        }
    }
    out
}

/// Where a structure block's `facing` chain ends (`getMaster`), at most two steps.
pub fn master(host: &dyn Host, level: LevelRef, pos: [i32; 3], facing: Dir) -> [i32; 3] {
    let mut at = add(pos, facing.normal());
    for _ in 0..2 {
        if level.block(host, at).map(|b| b.id(host)).as_deref() != Some(STRUCTURE) {
            break;
        }
        let Some(next) = level
            .block_property(host, at, "facing")
            .and_then(|f| Dir::parse(&f))
        else {
            break;
        };
        at = add(at, next.normal());
    }
    at
}

fn replaceable(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    let Some(block) = level.block(host, pos) else {
        return false;
    };
    let id = block.id(host);
    matches!(
        id.as_str(),
        "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
    ) || host.block_in_tag(block, "minecraft:replaceable") == Some(true)
}

/// Whether a wheel on `axis` at `pos` has room for its structure (`LargeWaterWheelBlockItem`).
pub fn has_room(host: &dyn Host, level: LevelRef, pos: [i32; 3], axis: Axis) -> bool {
    structure(axis).into_iter().all(|(off, facing)| {
        let at = add(pos, off);
        replaceable(host, level, at) || is_structure(host, level, at, facing)
    })
}

fn is_structure(host: &dyn Host, level: LevelRef, pos: [i32; 3], facing: Dir) -> bool {
    level.block(host, pos).map(|b| b.id(host)).as_deref() == Some(STRUCTURE)
        && level.block_property(host, pos, "facing").as_deref() == Some(facing.name())
}

/// A wheel appeared (or its block changed): put its structure in place, or break it.
pub fn placed(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], axis: Axis) {
    if level.block(&*host, pos).map(|b| b.id(&*host)).as_deref() != Some(WHEEL) {
        return;
    }
    for (off, facing) in structure(axis) {
        let at = add(pos, off);
        if is_structure(&*host, level, at, facing) {
            continue;
        }
        if !replaceable(&*host, level, at) {
            let _ = level.destroy_block(host, pos, false, None, false);
            return;
        }
        let Some(state) = host.block_state_id(&format!("{STRUCTURE}[facing={}]", facing.name()))
        else {
            return;
        };
        let _ = level.set_block(
            host,
            at,
            state,
            mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS,
        );
    }
}

/// A wheel went: its structure blocks go too.
pub fn removed(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], axis: Axis) {
    if level.block(&*host, pos).map(|b| b.id(&*host)).as_deref() == Some(WHEEL) {
        return;
    }
    let Some(air) = host.block_state_id("minecraft:air") else {
        return;
    };
    for (off, facing) in structure(axis) {
        let at = add(pos, off);
        if is_structure(&*host, level, at, facing) {
            let _ = level.set_block(
                host,
                at,
                air,
                mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS,
            );
        }
    }
}

/// A structure block that pointed at `master` went: the wheel breaks, with its drops.
pub fn structure_removed(host: &mut dyn ServerHost, level: LevelRef, master: [i32; 3]) {
    if level.block(&*host, master).map(|b| b.id(&*host)).as_deref() == Some(WHEEL) {
        let _ = level.destroy_block(host, master, true, None, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eight_blocks_around_the_wheel_point_inwards() {
        let s = structure(Axis::Z);
        assert_eq!(s.len(), 8);
        let mut offs: Vec<_> = s.iter().map(|(o, _)| *o).collect();
        offs.sort();
        offs.dedup();
        assert_eq!(offs.len(), 8);
        assert!(offs.iter().all(|o| o[2] == 0 && *o != [0, 0, 0]));
        // An edge points straight at the wheel; a corner at the edge beside it.
        for (o, f) in &s {
            let next = add(*o, f.normal());
            let edge = o[0].abs() + o[1].abs() == 1;
            if edge {
                assert_eq!(next, [0, 0, 0]);
            } else {
                assert_eq!(next[0].abs() + next[1].abs(), 1, "{o:?} -> {next:?}");
            }
        }
    }
}
