//! Lava meeting Create's honey or chocolate (`AllFluids.registerFluidInteractions`, NeoForge's
//! `FluidInteractionRegistry`): lava with honey above or beside it turns into limestone, with
//! chocolate into scoria; a lava source turns into obsidian either way, with lava's fizz.
//!
//! The game asks before lava's scheduled tick (`fluid_tick`), the tick lava gets when it is
//! placed or a neighbour changes; the change is made after the level's tick, as the hook may
//! only read. Create's happens in `LiquidBlock.shouldSpreadLiquid`, without waiting for the tick.

use std::sync::Mutex;

use mod_api::{BlockUpdateFlags, LevelHost, LevelRef, ServerHost};

/// Lava blocks to replace: dimension, position and the block they become.
static PENDING: Mutex<Vec<(String, [i32; 3], &'static str)>> = Mutex::new(Vec::new());

/// What lava (a source or not) becomes beside `fluid`'s block, if it reacts.
pub fn reaction(neighbour: &str, source: bool) -> Option<&'static str> {
    let stone = match neighbour {
        "create:honey" => "create:limestone",
        "create:chocolate" => "create:scoria",
        _ => return None,
    };
    Some(if source { "minecraft:obsidian" } else { stone })
}

/// `fluid_tick` for lava: true (cancel the tick) when it meets honey or chocolate.
pub fn lava_tick(level: &dyn LevelHost, dimension: &str, pos: [i32; 3], fluid: &str) -> bool {
    if !matches!(fluid, "lava" | "minecraft:lava" | "flowing_lava" | "minecraft:flowing_lava") {
        return false;
    }
    let Some(state) = level.block_state(pos) else { return false };
    if level.state_block(state) != Some("minecraft:lava") {
        return false;
    }
    let source = level.state_property(state, "level").is_none_or(|l| l == "0");
    // `POSSIBLE_FLOW_DIRECTIONS`, each looked at from the other side: up and the four sides.
    for d in [[0, 1, 0], [0, 0, -1], [0, 0, 1], [1, 0, 0], [-1, 0, 0]] {
        let at = [pos[0] + d[0], pos[1] + d[1], pos[2] + d[2]];
        let Some(n) = level.block_state(at) else { continue };
        let Some(block) = level.state_block(n) else { continue };
        if let Some(result) = reaction(block, source) {
            PENDING.lock().unwrap().push((dimension.to_owned(), pos, result));
            return true;
        }
    }
    false
}

/// Replaces the lava that met honey or chocolate in `level` this tick.
pub fn apply(host: &mut dyn ServerHost, level: LevelRef) {
    let mine: Vec<_> = {
        let mut all = PENDING.lock().unwrap();
        if all.is_empty() {
            return;
        }
        let (mine, rest) = all.drain(..).partition(|(d, _, _)| d == level.dimension_id());
        *all = rest;
        mine
    };
    for (_, pos, result) in mine {
        // Still lava: something else may have changed it since.
        if level.block(&*host, pos).map(|b| b.id(&*host)).as_deref() != Some("minecraft:lava") {
            continue;
        }
        let Some(state) = host.block_state_id(result) else { continue };
        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
        let _ = level.set_block(host, pos, state, flags);
        // `LiquidBlock.fizz`: `LevelEvent.LAVA_FIZZ`.
        let _ = level.level_event(host, 1501, pos, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn honey_and_chocolate_harden_lava_as_create_does() {
        assert_eq!(reaction("create:honey", false), Some("create:limestone"));
        assert_eq!(reaction("create:chocolate", false), Some("create:scoria"));
        assert_eq!(reaction("create:chocolate", true), Some("minecraft:obsidian"));
        assert_eq!(reaction("minecraft:water", false), None);
    }
}
