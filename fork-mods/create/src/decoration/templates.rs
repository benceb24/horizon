//! Create's rules on blocks that are otherwise vanilla templates: metal scaffolding
//! (`MetalScaffoldingBlock`) and metal ladders (`MetalLadderBlock`).

use mod_api::{BlockPart, BlockState, Flow, LevelHost};

/// `MetalScaffoldingBlock`: it never falls or breaks for lack of support (`canSurvive` true, an
/// empty `tick`); only its `bottom` follows the block below (`updateShape`).
pub struct MetalScaffolding;

fn air_like(level: &dyn LevelHost, pos: [i32; 3]) -> bool {
    level
        .block_state(pos)
        .and_then(|s| level.state_block(s))
        .is_none_or(|b| matches!(b, "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air" | "minecraft:water" | "minecraft:lava"))
}

#[mod_api::horizon_part]
impl BlockPart for MetalScaffolding {
    fn can_survive(&self, _level: &dyn LevelHost, _event: &mut mod_api::CanSurviveEvent) -> Option<bool> {
        Some(true)
    }

    fn tick_block(&self, _level: &mut dyn mod_api::LevelWriteHost, _event: &mut mod_api::TickBlockEvent) -> Flow {
        Flow::Cancel
    }

    /// `bottom = !below.is(this) && !below.isFaceSturdy(UP)` on a change below (sturdiness read as
    /// "something that isn't air or a fluid": the level view here can't tell faces).
    fn update_shape(&self, level: &mut dyn mod_api::LevelTicksHost, event: &mut mod_api::UpdateShapeEvent) -> Option<BlockState> {
        if event.direction != mod_api::Direction::Down {
            return None;
        }
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let below = [pos[0], pos[1] - 1, pos[2]];
        let me = level.state_block(event.state).map(str::to_owned);
        let same = level.block_state(below).and_then(|s| level.state_block(s)).map(str::to_owned) == me;
        let bottom = !same && air_like(&*level, below);
        level.state_with_property(event.state, "bottom", if bottom { "true" } else { "false" }).or(Some(event.state))
    }
}

/// `MetalLadderBlock.canSurvive`: a ladder also holds under another of its kind facing the same way.
pub struct MetalLadder;

#[mod_api::horizon_part]
impl BlockPart for MetalLadder {
    fn can_survive(&self, level: &dyn LevelHost, event: &mut mod_api::CanSurviveEvent) -> Option<bool> {
        let above = [event.pos.x, event.pos.y + 1, event.pos.z];
        let other = level.block_state(above)?;
        let same = level.state_block(other) == level.state_block(event.state);
        let facing = level.state_property(event.state, "facing");
        (same && facing.is_some() && level.state_property(other, "facing") == facing).then_some(true)
    }
}

pub fn register(registrar: &mut dyn mod_api::Registrar) {
    for metal in ["andesite", "brass", "copper"] {
        let key = registrar.block_key(&format!("create:{metal}_scaffolding"));
        registrar.block_part(key, MetalScaffolding);
        let key = registrar.block_key(&format!("create:{metal}_ladder"));
        registrar.block_part(key, MetalLadder);
    }
}
