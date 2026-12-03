//! Funnels on inventories (`FunnelBlock`, `FunnelBlockEntity`): the inventory is behind the
//! funnel, its `facing` points away from it.
//!
//! - `extracting`: one item every 8 ticks (`defaultExtractionTimer`; a funnel without a filter
//!   takes 1) out of the inventory, dropped in front of the funnel (`activateExtractor`), unless an
//!   item still lies in the way.
//! - not extracting: an item entering the funnel's front goes into the inventory
//!   (`entityInside`, `tryInsert`).
//!
//! A powered funnel does neither. Not ported: belt funnels, filters, the flap's animation.

use mod_api::{Compound, Direction, LevelRef, ServerHost, Tag};

use crate::kinetics::geometry::{Dir, add};
use crate::kinetics::world::get_i32;

use super::inventory;

const COOLDOWN: &str = "TransferCooldown";
/// `logistics.defaultExtractionTimer`.
pub const EXTRACTION_TIMER: i32 = 8;

fn api_dir(d: Dir) -> Direction {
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

/// One server tick; true when the block entity changed.
pub fn tick(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], nbt: &mut Compound) -> bool {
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
        return collect(host, level, pos, facing, behind, side);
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
    let Some(stack) = inventory::extract(host, level, behind, side, 1, |_| true) else {
        return false;
    };
    let (at, motion) = output_at(pos, facing);
    let _ = level.spawn_item_with_motion(host, at[0], at[1], at[2], stack, motion, 10);
    nbt.insert(COOLDOWN.into(), Tag::Int(EXTRACTION_TIMER));
    true
}

/// `FunnelBlock.entityInside`: items in the funnel's front half go into the inventory.
fn collect(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    facing: Dir,
    behind: [i32; 3],
    side: Option<Direction>,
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
        // Only from the front: the projected distance past the opening.
        let projected: f64 = (0..3).map(|i| (at[i] - open[i]) * n[i]).sum();
        if projected < 0.0 {
            continue;
        }
        let before = stack.count();
        match inventory::insert(host, level, behind, side, stack) {
            None => {
                let _ = entity.discard(host);
                any = true;
            }
            Some(rest) if rest.count() < before => {
                let _ = item.set_stack(host, rest);
                any = true;
            }
            Some(_) => {}
        }
    }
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
