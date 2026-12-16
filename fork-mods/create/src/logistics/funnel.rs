//! Funnels on inventories (`FunnelBlock`, `FunnelBlockEntity`): the inventory is behind the
//! funnel, its `facing` points away from it.
//!
//! - `extracting`: one item every 8 ticks (`defaultExtractionTimer`; a funnel without a filter
//!   takes 1) out of the inventory, dropped in front of the funnel (`activateExtractor`), unless an
//!   item still lies in the way.
//! - not extracting: an item entering the funnel's front goes into the inventory
//!   (`entityInside`, `tryInsert`).
//!
//! A powered funnel does neither.
//!
//! Belt funnels (`BeltFunnelBlock`): a funnel placed against an inventory over a belt or depot.
//! `pushing` (or `retracted`/`extended` facing the way the belt moves) puts one item every 8
//! ticks onto the part under it, from the side it faces (`activateExtractingBeltFunnel`);
//! otherwise items crossing the middle of the part under it go into the inventory, the whole
//! stack, what doesn't fit staying on the belt (`BeltFunnelInteractionHandler`); one facing
//! against the belt's movement holds items it can't take. The flap: `funnel_flap.rs`.

use mod_api::{Compound, Direction, LevelRef, ServerHost, Tag};

use crate::kinetics::geometry::{Dir, add};
use crate::kinetics::world::get_i32;

use super::inventory;

const COOLDOWN: &str = "TransferCooldown";
/// `logistics.defaultExtractionTimer`.
pub const EXTRACTION_TIMER: i32 = 8;

pub fn api_dir(d: Dir) -> Direction {
    match d {
        Dir::Down => Direction::Down,
        Dir::Up => Direction::Up,
        Dir::North => Direction::North,
        Dir::South => Direction::South,
        Dir::West => Direction::West,
        Dir::East => Direction::East,
    }
}

/// Where an extracted item is dropped and how it moves.
pub fn output_at(pos: [i32; 3], facing: Dir) -> ([f64; 3], [f64; 3]) {
    let n = facing.normal().map(|v| v as f64);
    let vertical = facing.axis() == crate::kinetics::geometry::Axis::Y;
    let up = facing == Dir::Up;
    let reach = if vertical {
        if up { 0.15 } else { 0.5 }
    } else {
        0.25
    };
    let mut at = [
        pos[0] as f64 + 0.5 + n[0] * reach,
        pos[1] as f64 + 0.5 + n[1] * reach,
        pos[2] as f64 + 0.5 + n[2] * reach,
    ];
    if !vertical {
        at[1] -= 0.45;
    }
    let motion = if up { [0.0, 0.25, 0.0] } else { [0.0; 3] };
    (at, motion)
}

/// Whether `id` is a belt funnel.
pub fn is_belt_funnel(id: &str) -> bool {
    matches!(
        id,
        "create:andesite_belt_funnel" | "create:brass_belt_funnel"
    )
}

/// `BeltFunnelBlock.getShapeForPosition`: the shape a belt funnel facing `facing` takes over the
/// block below (`below_facing`: a belt part's facing, None for a depot).
pub fn belt_funnel_shape(below_facing: Option<Dir>, facing: Dir, extracting: bool) -> &'static str {
    let perpendicular = if extracting { "pushing" } else { "pulling" };
    match below_facing {
        Some(f) if f.axis() == facing.axis() => "retracted",
        _ => perpendicular,
    }
}

/// What a belt funnel does with an item moving along the belt under it.
pub enum OnBelt {
    /// Not taken: it moves on.
    Pass,
    /// Held where it is this tick.
    Stop,
    /// Taken entirely.
    Gone,
}

/// `BeltFunnelInteractionHandler.checkForFunnels` for one item about to move to `next`.
pub fn belt_funnels(
    host: &mut dyn ServerHost,
    level: LevelRef,
    line: &crate::logistics::belt::Line,
    positive: bool,
    moving: Dir,
    t: &mut crate::logistics::belt::Transported,
    next: f32,
) -> OnBelt {
    let first = (t.pos.floor() as i32).clamp(0, line.len - 1);
    let step = if positive { 1 } else { -1 };
    let mut segment = first;
    while if positive {
        segment as f32 <= next
    } else {
        segment as f32 + 1.0 >= next
    } {
        if segment < 0 || segment >= line.len {
            break;
        }
        let at = line.segment(segment);
        let funnel = [at[0], at[1] + 1, at[2]];
        let id = level
            .block(&*host, funnel)
            .map(|b| b.id(&*host))
            .unwrap_or_default();
        segment += step;
        if !is_belt_funnel(&id) {
            continue;
        }
        let prop = |host: &dyn mod_api::Host, k: &str| level.block_property(host, funnel, k);
        let Some(facing) = prop(&*host, "facing").and_then(|f| Dir::parse(&f)) else {
            continue;
        };
        let shape = prop(&*host, "shape").unwrap_or_default();
        let blocking = facing == moving.opposite();
        if facing == moving || shape == "pushing" {
            continue;
        }
        let mut entry = (segment - step) as f32 + 0.5;
        if shape == "extended" {
            entry += 0.499 * if positive { -1.0 } else { 1.0 };
        }
        let crossed = (next > entry && positive) || (next < entry && !positive);
        if !crossed {
            return OnBelt::Pass;
        }
        if blocking {
            t.pos = entry;
        }
        let hold = if blocking { OnBelt::Stop } else { OnBelt::Pass };
        if prop(&*host, "powered").as_deref() == Some("true") {
            if blocking {
                return OnBelt::Stop;
            }
            continue;
        }
        // `BeltFunnelInteractionHandler`: a brass funnel's filter.
        if !crate::logistics::filter::accepts(&*host, level, funnel, &t.stack) {
            if blocking {
                return OnBelt::Stop;
            }
            continue;
        }
        let behind = add(funnel, facing.opposite().normal());
        let side = Some(api_dir(facing));
        let before = t.stack.count();
        let rest = inventory::insert(host, level, behind, side, t.stack.clone());
        if rest.as_ref().is_none_or(|r| r.count() < before) {
            // `funnelBE.flap(true)`.
            crate::fx::machines::funnel_flap(host, level, funnel);
            crate::redstone::logic::observer::funnel_transfer(&*host, level, funnel, &t.stack);
            super::funnel_flap::flap_at(host, level, funnel, true);
        }
        match rest {
            None => return OnBelt::Gone,
            Some(rest) if rest.count() < before => t.stack = rest,
            Some(_) => {}
        }
        if blocking {
            return hold;
        }
    }
    OnBelt::Pass
}

/// A belt funnel's tick: `PUSHING_TO_BELT` puts an item from the inventory onto the belt.
fn belt_funnel_tick(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    nbt: &mut Compound,
) -> bool {
    let prop = |host: &dyn mod_api::Host, k: &str| level.block_property(host, pos, k);
    let Some(facing) = prop(&*host, "facing").and_then(|f| Dir::parse(&f)) else {
        return false;
    };
    let below = [pos[0], pos[1] - 1, pos[2]];
    if prop(&*host, "powered").as_deref() == Some("true") {
        if get_i32(nbt, COOLDOWN) != 0 {
            nbt.insert(COOLDOWN.into(), Tag::Int(0));
            return true;
        }
        return false;
    }
    let shape = prop(&*host, "shape").unwrap_or_default();
    let below_id = level
        .block(&*host, below)
        .map(|b| b.id(&*host))
        .unwrap_or_default();
    let pushing = match shape.as_str() {
        "pushing" => true,
        "pulling" => false,
        _ => {
            if below_id != "create:belt" {
                return false;
            }
            let speed = crate::kinetics::world::block_data(&*host, level, below).map_or(0.0, |d| {
                crate::kinetics::world::get_f32(&d, crate::kinetics::world::SPEED)
            });
            let f = level
                .block_property(&*host, below, "facing")
                .and_then(|f| Dir::parse(&f))
                .unwrap_or(Dir::North);
            crate::logistics::belt::movement(f, speed) == facing
        }
    };
    if !pushing {
        return false;
    }
    let cooldown = get_i32(nbt, COOLDOWN);
    if cooldown > 0 {
        nbt.insert(COOLDOWN.into(), Tag::Int(cooldown - 1));
        return true;
    }
    let behind = add(pos, facing.opposite().normal());
    let side = Some(api_dir(facing));
    // The part below must take an item from this side.
    let probe =
        |host: &mut dyn ServerHost, stack: mod_api::ItemStack| -> Option<mod_api::ItemStack> {
            match below_id.as_str() {
                "create:belt" => crate::logistics::belt::insert_from_side(
                    host, level, below, facing, stack, 0.0, true,
                ),
                "create:depot" => {
                    let slots = crate::processing::depot::read_slots(
                        &*host,
                        level,
                        below,
                        crate::processing::depot::SLOTS,
                    )?;
                    if slots[crate::processing::depot::HELD].is_some() {
                        Some(stack)
                    } else {
                        None
                    }
                }
                _ => Some(stack),
            }
        };
    let Some(sample) = crate::processing::items::stack_of(&*host, "minecraft:stone", 1) else {
        return false;
    };
    if probe(host, sample).is_some() {
        return false;
    }
    let (amount, exact) = extract_amount(&*host, level, pos, nbt);
    let Some(stack) = extract_filtered(host, level, nbt, behind, side, amount, exact) else {
        return false;
    };
    crate::fx::machines::funnel_flap(host, level, pos);
    super::funnel_flap::flap_in_tick(host, level, pos, nbt, false);
    crate::redstone::logic::observer::funnel_transfer(&*host, level, pos, &stack);
    let rest = match below_id.as_str() {
        "create:belt" => {
            crate::logistics::belt::insert_from_side(host, level, below, facing, stack, 0.0, false)
        }
        _ => {
            let book = crate::processing::recipes::Book::default();
            crate::logistics::belt::insert_into(host, &book, level, below, facing.normal(), stack)
        }
    };
    if let Some(rest) = rest {
        let _ = inventory::insert(host, level, behind, side, rest);
    }
    nbt.insert(COOLDOWN.into(), Tag::Int(EXTRACTION_TIMER));
    true
}

/// One server tick; true when the block entity changed.
pub fn tick(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], nbt: &mut Compound) -> bool {
    let id = level
        .block(&*host, pos)
        .map(|b| b.id(&*host))
        .unwrap_or_default();
    if is_belt_funnel(&id) {
        return belt_funnel_tick(host, level, pos, nbt);
    }
    let prop = |host: &dyn mod_api::Host, k: &str| level.block_property(host, pos, k);
    let Some(facing) = prop(&*host, "facing").and_then(|f| Dir::parse(&f)) else {
        return false;
    };
    let behind = add(pos, facing.opposite().normal());
    let side = Some(api_dir(facing));
    if prop(&*host, "powered").as_deref() == Some("true") {
        // Redstone resets the cooldown.
        if get_i32(nbt, COOLDOWN) != 0 {
            nbt.insert(COOLDOWN.into(), Tag::Int(0));
            return true;
        }
        return false;
    }
    if prop(&*host, "extracting").as_deref() != Some("true") {
        let filter = crate::logistics::filter::of_nbt(nbt);
        let moved = collect(host, level, pos, facing, behind, side, filter.as_ref());
        // `entityInside`: a funnel with a flap swings it inward.
        if moved && !matches!(facing, Dir::Up | Dir::Down) {
            super::funnel_flap::flap_in_tick(host, level, pos, nbt, true);
        }
        return moved;
    }
    let cooldown = get_i32(nbt, COOLDOWN);
    if cooldown > 0 {
        nbt.insert(COOLDOWN.into(), Tag::Int(cooldown - 1));
        return true;
    }
    if !inventory::has_items(host, level, behind, side) {
        return false;
    }
    // An item still in the way (`getEntityOverflowScanningArea`: the block, and the one under it
    // unless the funnel faces up) blocks the next one.
    let lo = [
        pos[0] as f64,
        pos[1] as f64 - if facing == Dir::Up { 0.0 } else { 1.0 },
        pos[2] as f64,
    ];
    let hi = [
        pos[0] as f64 + 1.0,
        pos[1] as f64 + 1.0,
        pos[2] as f64 + 1.0,
    ];
    if level
        .entities_in(&*host, lo, hi)
        .is_some_and(|es| es.into_iter().any(|e| host.item_entity(e).is_some()))
    {
        return false;
    }
    let (amount, exact) = extract_amount(&*host, level, pos, nbt);
    let Some(stack) = extract_filtered(host, level, nbt, behind, side, amount, exact) else {
        return false;
    };
    crate::fx::machines::funnel_flap(host, level, pos);
    super::funnel_flap::flap_in_tick(host, level, pos, nbt, false);
    crate::redstone::logic::observer::funnel_transfer(&*host, level, pos, &stack);
    let (at, motion) = output_at(pos, facing);
    let _ = level.spawn_item_with_motion(host, at[0], at[1], at[2], stack, motion, 10);
    nbt.insert(COOLDOWN.into(), Tag::Int(EXTRACTION_TIMER));
    true
}

/// `getAmountToExtract`, `getModeToExtract`: a brass funnel takes its filter's amount (up to it,
/// or exactly), an andesite one a single item.
fn extract_amount(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3], nbt: &Compound) -> (u32, bool) {
    let brass = level
        .block(host, pos)
        .is_some_and(|b| b.id(host).starts_with("create:brass"));
    if !brass {
        return (1, false);
    }
    let (n, up_to) = crate::logistics::filter::amount(nbt);
    (n, !up_to)
}

/// `InvManipulationBehaviour.extract` with the funnel's filter: in exact mode, nothing unless
/// that many are there.
fn extract_filtered(
    host: &mut dyn ServerHost,
    level: LevelRef,
    nbt: &Compound,
    behind: [i32; 3],
    side: Option<Direction>,
    amount: u32,
    exact: bool,
) -> Option<mod_api::ItemStack> {
    let filter = crate::logistics::filter::of_nbt(nbt);
    let stack = inventory::extract(host, level, behind, side, amount, |host, s| {
        filter
            .as_ref()
            .is_none_or(|f| crate::logistics::filter::test(host, f, s))
    })?;
    if exact && stack.count() < amount {
        let _ = inventory::insert(host, level, behind, side, stack);
        return None;
    }
    Some(stack)
}

/// `FunnelBlock.entityInside`: items in the funnel's front half go into the inventory.
fn collect(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    facing: Dir,
    behind: [i32; 3],
    side: Option<Direction>,
    filter: Option<&Compound>,
) -> bool {
    let lo = [pos[0] as f64, pos[1] as f64, pos[2] as f64];
    let hi = [lo[0] + 1.0, lo[1] + 1.0, lo[2] + 1.0];
    let Some(entities) = level.entities_in(&*host, lo, hi) else {
        return false;
    };
    let n = facing.normal().map(|v| v as f64);
    let open = [
        lo[0] + 0.5 - n[0] * 0.25,
        lo[1] + 0.5 - n[1] * 0.25,
        lo[2] + 0.5 - n[2] * 0.25,
    ];
    let mut any = false;
    for entity in entities {
        let Some(item) = host.item_entity(entity) else {
            continue;
        };
        let (Some(at), Some(stack)) = (entity.position(&*host), item.stack(&*host)) else {
            continue;
        };
        if filter.is_some_and(|f| !crate::logistics::filter::test(&*host, f, &stack)) {
            continue;
        }
        // Only from the front: the projected distance past the opening.
        let projected: f64 = (0..3).map(|i| (at[i] - open[i]) * n[i]).sum();
        if projected < 0.0 {
            continue;
        }
        let before = stack.count();
        match inventory::insert(host, level, behind, side, stack.clone()) {
            None => {
                let _ = entity.discard(host);
                crate::redstone::logic::observer::funnel_transfer(&*host, level, pos, &stack);
                any = true;
            }
            Some(rest) if rest.count() < before => {
                crate::redstone::logic::observer::funnel_transfer(&*host, level, pos, &stack);
                let _ = item.set_stack(host, rest);
                any = true;
            }
            Some(_) => {}
        }
    }
    crate::fx::machines::funnel_collected(host, level, pos, facing, any);
    any
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracted_items_drop_in_front_and_low() {
        let (at, motion) = output_at([0, 0, 0], Dir::North);
        assert_eq!(at, [0.5, 0.5 - 0.45, 0.25]);
        assert_eq!(motion, [0.0; 3]);
        let (at, motion) = output_at([0, 0, 0], Dir::Up);
        assert_eq!(at, [0.5, 0.65, 0.5]);
        assert_eq!(motion, [0.0, 0.25, 0.0]);
    }
}

/// Whether `id` is a funnel on an inventory (`FunnelBlock`, not a belt funnel).
fn is_plain_funnel(id: &str) -> bool {
    matches!(id, "create:andesite_funnel" | "create:brass_funnel")
}

/// `FunnelBlock.tryInsert`: `stack` through the funnel at `pos` into the inventory behind it (a
/// brass funnel's filter first); what is left (None: all of it). A transfer flaps the funnel.
fn try_insert(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    facing: Dir,
    stack: mod_api::ItemStack,
    simulate: bool,
) -> Option<mod_api::ItemStack> {
    if !crate::logistics::filter::accepts(&*host, level, pos, &stack) {
        return Some(stack);
    }
    let behind = add(pos, facing.opposite().normal());
    let side = Some(api_dir(facing));
    let before = stack.count();
    let rest = if simulate {
        inventory::insert_in_order(host, level, behind, side, stack.clone(), true)
    } else {
        inventory::insert(host, level, behind, side, stack.clone())
    };
    if !simulate && rest.as_ref().is_none_or(|r| r.count() < before) {
        // `onTransfer`, `flap(true)`.
        crate::redstone::logic::observer::funnel_transfer(&*host, level, pos, &stack);
        if !matches!(facing, Dir::Up | Dir::Down) {
            crate::fx::machines::funnel_flap(host, level, pos);
            super::funnel_flap::flap_at(host, level, pos, true);
        }
    }
    rest
}

/// `FunnelBlockEntity`'s `DirectBeltInputBehaviour` (an ejector's target, from above): a funnel
/// facing up that isn't extracting takes `stack` into the inventory under it, unless powered
/// (`Mode.PAUSED`). Outer None: the block takes nothing handed to it; inner: what is left.
pub fn direct_input(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    stack: mod_api::ItemStack,
    simulate: bool,
) -> Option<Option<mod_api::ItemStack>> {
    let id = level.block(&*host, pos).map(|b| b.id(&*host))?;
    let prop = |host: &dyn mod_api::Host, k: &str| level.block_property(host, pos, k);
    if !is_plain_funnel(&id)
        || prop(&*host, "facing").as_deref() != Some("up")
        || prop(&*host, "extracting").as_deref() == Some("true")
    {
        return None;
    }
    if prop(&*host, "powered").as_deref() == Some("true") {
        return Some(Some(stack));
    }
    Some(try_insert(host, level, pos, Dir::Up, stack, simulate))
}

/// `DirectBeltInputBehaviour.tryExportingToBeltFunnel`: a pulling belt funnel on top of the depot
/// or ejector at `pos`, facing `side`, takes `stack`. Outer None: no such funnel (Java's null);
/// a powered one takes nothing; inner: what is left.
pub fn export_to_belt_funnel(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    stack: mod_api::ItemStack,
    side: Dir,
    simulate: bool,
) -> Option<Option<mod_api::ItemStack>> {
    let funnel = [pos[0], pos[1] + 1, pos[2]];
    let id = level.block(&*host, funnel).map(|b| b.id(&*host))?;
    let prop = |host: &dyn mod_api::Host, k: &str| level.block_property(host, funnel, k);
    if !is_belt_funnel(&id) || prop(&*host, "shape").as_deref() != Some("pulling") {
        return None;
    }
    if prop(&*host, "facing").and_then(|f| Dir::parse(&f)) != Some(side) {
        return None;
    }
    if prop(&*host, "powered").as_deref() == Some("true") {
        return Some(Some(stack));
    }
    Some(try_insert(host, level, funnel, side, stack, simulate))
}
