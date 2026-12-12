//! What a click on one of Create's blocks answers on the clicking client.
//!
//! Create's `useItemOn`/`useWithoutItem` run on both sides and answer `SUCCESS` on the client
//! (`if (level.isClientSide) return SUCCESS`) wherever the server acts. Horizon runs a block's
//! Parts on the server only, so without this the client predicts the template's `PASS`, goes on
//! to the item's own use (a bucket empties in front of a tank) and then sends the same click for
//! the off hand, whose empty hand takes everything back off a depot. The answers below are
//! Create's client answers, read from what the client knows (the block, its state, the held item,
//! the block entity data the server sends).

use mod_api::{ClientHost, Compound, Host, InteractionResult, LevelRef, Tag, UsePhase};

use crate::kinetics::geometry::Dir;
use crate::processing::items;

/// `Some(answer)` when the client should end the click with it (the hook cancels with it): the
/// port's own answer, then the features' (`Feature::client_use`).
pub fn answer(host: &dyn ClientHost, event: &mod_api::UseItemOnBlockEvent<'_>) -> Option<InteractionResult> {
    own_answer(host, event).or_else(|| crate::features::FEATURES.iter().find_map(|f| f.client_use(host, event)))
}

fn own_answer(host: &dyn ClientHost, event: &mod_api::UseItemOnBlockEvent<'_>) -> Option<InteractionResult> {
    if event.phase != UsePhase::Block {
        return None;
    }
    let click = event.click;
    let level = host.level(click.dimension.key().id())?;
    let block = level.block(host, click.pos)?.id(host);
    let path = block.strip_prefix("create:")?;
    let held = click.stack.map(|s| items::item_id(host, s));
    let held = held.as_deref();
    let main = click.hand == mod_api::Hand::Main;
    let sneaking = crate::wrench::sneaking(host, click.player_entity_id);
    let face = Dir::from_offset(click.hit.face)?;
    let success = Some(InteractionResult::Success);
    // `WrenchItem.useOn` turns or picks up Create's blocks (`IWrenchable`): it answers on the
    // client too.
    if held == Some("create:wrench") && path != "deployer" {
        return success;
    }
    if is_fluid_item(held)
        && matches!(path, "fluid_tank" | "creative_fluid_tank" | "basin" | "spout" | "item_drain")
    {
        return success;
    }
    match path {
        // `SharedDepotBlockMethods.onUse`: the top face, whatever the hand holds.
        "depot" if face == Dir::Up => success,
        // `BasinBlock.useItemOn` with an empty hand takes its items.
        "basin" if held.is_none() => success,
        // `MillstoneBlock.useItemOn`, `ItemDrainBlock.useItemOn` (no block item).
        "millstone" if held.is_none() => success,
        "item_drain" if held.is_none() || !is_block_item(host, click.stack) => success,
        // `HandCrankBlock.useItemOn`: any hand, any item.
        "hand_crank" => success,
        // `ValveHandleBlock.clickedValveHandle`: an empty main hand.
        p if p.ends_with("valve_handle") && held.is_none() && main => success,
        // `WindmillBearingBlock.useItemOn`: an empty hand toggles it.
        "windmill_bearing" if held.is_none() && !sneaking => success,
        // `MechanicalBearingBlock.useItemOn`: an empty hand assembles or disassembles it.
        "mechanical_bearing" if held.is_none() && !sneaking => success,
        // `DeployerBlock.useItemOn`: a click on its front swaps items.
        "deployer" if held != Some("create:wrench") && deployer_front(host, level, click) => success,
        // `ArmBlock.useItemOn`: holding something, it hands it over.
        "mechanical_arm" if holds_item(host, level, click.pos) => success,
        // `BlazeBurnerBlock.useItemOn`: flint and steel lights an empty burner.
        "blaze_burner"
            if level.block_property(host, click.pos, "blaze").as_deref() == Some("none")
                && held == Some("minecraft:flint_and_steel") =>
        {
            success
        }
        // `BlazeBurnerBlock.useItemOn`: fuel it takes (`tryInsert` answers on both sides).
        "blaze_burner"
            if level.block_property(host, click.pos, "blaze").as_deref() != Some("none")
                && held.is_some_and(|id| {
                    crate::processing::burner::fuel_of(id, &items::HostTags(host)).is_some()
                }) =>
        {
            success
        }
        // `BeltBlock.useItemOn`: casings go on (`BeltBlock` with a casing in hand).
        "belt" if matches!(held, Some("create:andesite_casing" | "create:brass_casing")) => success,
        // `EncasedBlock.handleEncasing`: a casing on a shaft or cogwheel.
        "shaft" | "cogwheel" | "large_cogwheel"
            if !sneaking && matches!(held, Some("create:andesite_casing" | "create:brass_casing")) =>
        {
            success
        }
        // `MechanicalCrafterBlock.useItemOn` on its front (not the wrench or an arm).
        "mechanical_crafter"
            if level.block_property(host, click.pos, "facing").and_then(|f| Dir::parse(&f)) == Some(face)
                && held != Some("create:mechanical_arm") =>
        {
            success
        }
        // `BeltConnectorItem.useOn` on a shaft.
        "shaft" if held == Some("create:belt_connector") => success,
        _ => None,
    }
}

/// Buckets, bottles and potions: what `GenericItemEmptying`/`GenericItemFilling` and the fluid
/// capability of an item take.
fn is_fluid_item(held: Option<&str>) -> bool {
    held.is_some_and(|id| {
        id.ends_with("_bucket")
            || matches!(
                id,
                "minecraft:bucket" | "minecraft:glass_bottle" | "minecraft:potion" | "minecraft:honey_bottle"
            )
    })
}

fn is_block_item(host: &dyn Host, stack: Option<&mod_api::ItemStack>) -> bool {
    stack.is_some_and(|s| {
        let id = items::item_id(host, s);
        host.block_key(&id).is_some()
    })
}

/// `DeployerBlock.useItemOn`: the hit, measured from the back face along the facing, is at least
/// 0.75 out (the front).
fn deployer_front(host: &dyn Host, level: LevelRef, click: &mod_api::BlockClick<'_>) -> bool {
    let Some(facing) = level
        .block_property(host, click.pos, "facing")
        .and_then(|f| Dir::parse(&f))
    else {
        return false;
    };
    let n = facing.normal().map(f64::from);
    let p = click.pos.map(f64::from);
    let along: f64 = (0..3)
        .map(|i| (click.hit.point[i] - (p[i] + 0.5 - n[i] * 0.5)) * n[i])
        .sum();
    along.abs() >= 0.75
}

fn holds_item(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    let data: Option<Compound> = host.block_entity(level, pos).and_then(|e| e.data(host));
    matches!(
        data.as_ref().and_then(|d| d.get(&crate::logistics::arm::HELD.into())),
        Some(Tag::Compound(c)) if !c.is_empty()
    )
}
