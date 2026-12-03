//! The mechanical drill standing in the level (`DrillBlockEntity`, a
//! `BlockBreakingKineticBlockEntity`): it breaks the block in front of it at `|rpm| / 100`
//! against the block's hardness, in ten steps (`destroyProgress`, the crack clients see), drops
//! what the block drops at its centre, and after a break waits for its next lazy tick (every
//! 11th tick, `SmartBlockEntity`) before it starts on the next one. Not ported: the cobblestone
//! generator shortcut (`CobbleGenOptimisation`), which only skips the block's placement.

use mod_api::{Compound, Host, HostBlockStates, LevelRef, ServerHost, Tag};

use crate::kinetics::geometry::Dir;
use crate::kinetics::world::get_i32;
use crate::processing::tree_saw::{BREAKING, NEXT, PROGRESS, breaker_id};

/// Port key: `SmartBlockEntity.lazyTickCounter` (absent: not initialized yet).
const LAZY: &str = "HorizonLazy";

fn in_block_tag(host: &dyn Host, id: &str, tag: &str) -> bool {
    let (Some(reg), Some(i)) = (
        crate::processing::items::ident("minecraft:block"),
        crate::processing::items::ident(id),
    ) else {
        return false;
    };
    host.registry_entry_in_tag(&mod_api::RegistryEntry::new(reg, i), tag)
        .unwrap_or(false)
}

/// `BlockBreakingKineticBlockEntity.isBreakable`: not a fluid, not air, not unbreakable, not
/// `#create:non_breakable`.
pub fn breakable(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<f32> {
    let state = level.block_state(host, pos)?;
    let id = level.block(host, pos).map(|b| b.id(host)).unwrap_or_default();
    let hardness = host.block_states().destroy_speed(state).unwrap_or(-1.0);
    // `BlockState.liquid()`: a fluid's own block (not a waterlogged one).
    let liquid = level.fluid_state(host, pos).is_some_and(|f| !f.is_empty())
        && host
            .block_state_string(state)
            .is_some_and(|s| !s.contains("waterlogged"));
    if liquid
        || id.is_empty()
        || matches!(
            id.as_str(),
            "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
        )
        || hardness == -1.0
        || in_block_tag(host, &id, "create:non_breakable")
    {
        return None;
    }
    Some(hardness)
}

/// One server tick of the drill at `pos` facing `facing` turning at `speed`; true when its
/// data changed.
pub fn tick(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    facing: Dir,
    speed: f32,
    nbt: &mut Compound,
) -> bool {
    let mut next = get_i32(nbt, NEXT);
    // `SmartBlockEntity.tick`: `initialize` lazy-ticks at once, then every 11th tick.
    let lazy = match nbt.get(&LAZY.into()) {
        Some(Tag::Int(v)) => *v,
        _ => {
            if next == -1 {
                next = 1;
            }
            10
        }
    };
    let lazy = if lazy <= 0 {
        if next == -1 {
            next = 1;
        }
        10
    } else {
        lazy - 1
    };
    nbt.insert(LAZY.into(), Tag::Int(lazy));
    if speed == 0.0 {
        nbt.insert(NEXT.into(), Tag::Int(next));
        return true;
    }
    let n = facing.normal();
    let at = [pos[0] + n[0], pos[1] + n[1], pos[2] + n[2]];
    nbt.insert(BREAKING.into(), Tag::IntArray(at.to_vec().into()));
    if next < 0 {
        nbt.insert(NEXT.into(), Tag::Int(next));
        return true;
    }
    let left = next;
    next -= 1;
    nbt.insert(NEXT.into(), Tag::Int(next));
    if left > 0 {
        return true;
    }
    let mut progress = get_i32(nbt, PROGRESS);
    let Some(hardness) = breakable(&*host, level, at) else {
        if progress != 0 {
            let _ = level.set_break_progress(host, breaker_id(pos), at, -1);
        }
        nbt.insert(PROGRESS.into(), Tag::Int(0));
        return true;
    };
    let break_speed = speed.abs() / 100.0;
    let step = if hardness == 0.0 {
        10 - progress
    } else {
        ((break_speed / hardness) as i32).clamp(1, (10 - progress).max(1))
    };
    progress += step;
    if progress >= 10 {
        // `onBlockBroken`: the drops come out at the block's centre, still.
        if let Ok(Some(drops)) = level.destroy_block(host, at, true, None, true) {
            for stack in drops {
                let _ = level.spawn_item_with_motion(
                    host,
                    at[0] as f64 + 0.5,
                    at[1] as f64 + 0.5,
                    at[2] as f64 + 0.5,
                    stack,
                    [0.0, 0.0, 0.0],
                    10,
                );
            }
        }
        nbt.insert(PROGRESS.into(), Tag::Int(0));
        nbt.insert(NEXT.into(), Tag::Int(-1));
        let _ = level.set_break_progress(host, breaker_id(pos), at, -1);
        return true;
    }
    nbt.insert(PROGRESS.into(), Tag::Int(progress));
    let _ = level.set_break_progress(host, breaker_id(pos), at, progress);
    let wait = if break_speed == 0.0 {
        0
    } else {
        (hardness / break_speed) as i32
    };
    nbt.insert(NEXT.into(), Tag::Int(wait));
    true
}
