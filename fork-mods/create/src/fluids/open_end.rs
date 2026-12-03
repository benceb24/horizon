//! What an open pipe end (`OpenEndedPipe`) does to the block in front of it: takes a source
//! block (`removeFluidFromSpace`; an endless water source stays), a full cauldron or a full
//! beehive's honey (`VanillaFluidTargets.drainBlock`), and places a source block of what it
//! pushes (`provideFluidToSpace`), or lets a fluid with no block vanish.

use mod_api::{FluidStack, Host, LevelRef, ServerHost};

use super::pipes::{replaceable, state_at};
use super::{Pos, fluid_id, stack_of, still_id};

/// Whether `stack`'s fluid can be a block in the world.
pub fn has_world_form(host: &dyn Host, stack: &FluidStack) -> bool {
    fluid_id(host, stack).is_some_and(|id| {
        matches!(id.as_str(), "minecraft:water" | "minecraft:lava")
            || host.fluid_bucket(&id).is_some()
    })
}

pub(super) fn set(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, state: &str) -> bool {
    let Some(s) = host.block_state_id(state) else {
        return false;
    };
    level
        .set_block(
            host,
            pos,
            s,
            mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS,
        )
        .is_ok()
}

/// `FlowingFluid.getNewLiquid` keeping a water source: two water sources beside it and a solid
/// block or a water source under it (`water_source_conversion` is on by default).
fn endless(host: &dyn Host, level: LevelRef, pos: Pos, id: &str) -> bool {
    if id != "minecraft:water" {
        return false;
    }
    let source = |p: Pos| {
        level.fluid_state(host, p).is_some_and(|f| {
            f.source && fluid_id_of(host, &f).as_deref() == Some("minecraft:water")
        })
    };
    let sides = [[1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]]
        .iter()
        .filter(|o| source([pos[0] + o[0], pos[1], pos[2] + o[2]]))
        .count();
    let below = [pos[0], pos[1] - 1, pos[2]];
    sides >= 2
        && (source(below) || super::pipes::solid_face(host, level, below, mod_api::Direction::Up))
}

pub(super) fn fluid_id_of(host: &dyn Host, f: &mod_api::FluidState) -> Option<String> {
    Some(still_id(&mod_api::backend_of(host)?.fluid_key_id(f.fluid)))
}

/// `removeFluidFromSpace`.
pub fn remove_from_space(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    simulate: bool,
) -> Option<FluidStack> {
    if !level.is_loaded(&*host, pos) {
        return None;
    }
    let (id, props) = state_at(&*host, level, pos)?;
    // `VanillaFluidTargets.drainBlock`.
    if let Some(honey) = props.get("honey_level")
        && honey.parse::<i32>().unwrap_or(0) >= 5
    {
        if !simulate {
            let text = host
                .block_state_string(level.block_state(&*host, pos)?)?
                .replace(&format!("honey_level={honey}"), "honey_level=0");
            set(host, level, pos, &text);
        }
        return stack_of(&*host, "create:honey", 250);
    }
    match id.as_str() {
        "minecraft:lava_cauldron" => {
            if !simulate {
                set(host, level, pos, "minecraft:cauldron");
            }
            return stack_of(&*host, "minecraft:lava", 1000);
        }
        "minecraft:water_cauldron" => {
            if props.get("level").map(String::as_str) != Some("3") {
                return None;
            }
            if !simulate {
                set(host, level, pos, "minecraft:cauldron");
            }
            return stack_of(&*host, "minecraft:water", 1000);
        }
        _ => {}
    }
    let waterlog = props.contains_key("waterlogged");
    if !waterlog && !replaceable(&*host, level, pos, &id) {
        return None;
    }
    let fluid = level.fluid_state(&*host, pos)?;
    if fluid.is_empty() || !fluid.source {
        return None;
    }
    let fid = fluid_id_of(&*host, &fluid)?;
    let stack = stack_of(&*host, &fid, 1000)?;
    if simulate || endless(&*host, level, pos, &fid) {
        return Some(stack);
    }
    let taken = super::transport::commit(host, |h, tx| level.pickup_fluid(h, pos, None, tx));
    taken.map(|_| stack)
}

/// `provideFluidToSpace`.
pub fn provide_to_space(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    fluid: &FluidStack,
    simulate: bool,
) -> bool {
    if !level.is_loaded(&*host, pos) || fluid.amount == 0 {
        return false;
    }
    let Some((id, props)) = state_at(&*host, level, pos) else {
        return false;
    };
    let waterlog = props.contains_key("waterlogged");
    if !waterlog && !replaceable(&*host, level, pos, &id) {
        return false;
    }
    if !has_world_form(&*host, fluid) {
        return true;
    }
    let Some(fid) = fluid_id(&*host, fluid) else {
        return false;
    };
    if let Some(here) = level.fluid_state(&*host, pos)
        && !here.is_empty()
    {
        let outside = fluid_id_of(&*host, &here);
        if outside.as_deref() != Some(fid.as_str()) {
            // Create reacts even on the acceptance probe. It does not drain the source tank
            // for the reaction, and the resulting solid blocks the next insertion probe.
            let product = match (fid.as_str(), outside.as_deref(), here.source) {
                ("minecraft:water", Some("minecraft:lava"), true) => Some("minecraft:obsidian"),
                ("minecraft:lava", Some("minecraft:water"), true) => Some("minecraft:stone"),
                ("minecraft:water", Some("minecraft:lava"), false)
                | ("minecraft:lava", Some("minecraft:water"), false) => Some("minecraft:cobblestone"),
                _ => None,
            };
            if let Some(product) = product {
                set(host, level, pos, product);
            }
            return false;
        }
        if here.source {
            return false;
        }
    }
    if waterlog && fid != "minecraft:water" {
        return false;
    }
    if simulate {
        return true;
    }
    let Some(key) = fluid.key() else {
        return false;
    };
    super::transport::commit(host, |h, tx| {
        level.place_fluid(h, pos, key, None, false, tx)
    })
}
