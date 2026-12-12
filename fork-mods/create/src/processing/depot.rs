//! The depot (`DepotBehaviour`): one held stack on top and an output buffer the press fills, a
//! right-click to put the hand's stack down or take everything back
//! (`SharedDepotBlockMethods.onUse`).

use mod_api::{
    Compound, HostTransaction, InteractionResult, ItemStack, LevelRef, ModContainer, ServerHost,
};

use super::items;

/// Slot 0 holds the stack on top; 1 to 8 are the output buffer.
pub const SLOTS: usize = 9;
pub const HELD: usize = 0;
pub const OUTPUTS: std::ops::Range<usize> = 1..9;

/// Hoppers and funnels put into the held slot and take from all of them.
pub fn container() -> ModContainer {
    let all: Vec<usize> = (0..SLOTS).collect();
    ModContainer {
        slots: SLOTS,
        faces: std::array::from_fn(|_| all.clone()),
        inputs: vec![HELD],
        outputs: all,
        menu: None,
    }
}

/// Read a block entity's slots outside its own tick.
pub fn read_slots(
    host: &dyn mod_api::Host,
    level: LevelRef,
    pos: [i32; 3],
    n: usize,
) -> Option<Vec<Option<ItemStack>>> {
    let entity = host.block_entity(level, pos)?;
    Some(
        (0..n)
            .map(|i| entity.item_slot(host, i as u32).ok().flatten())
            .collect(),
    )
}

/// Write slots back and refresh what clients draw.
pub fn write_slots(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    slots: &[Option<ItemStack>],
) -> bool {
    let Some(entity) = host.block_entity(level, pos) else {
        return false;
    };
    let ok = host
        .transaction(|host, tx| {
            for (i, s) in slots.iter().enumerate() {
                entity
                    .set_item_slot(host, tx, i as u32, s.clone())
                    .map_err(|_| ())?;
            }
            Ok::<_, ()>(())
        })
        .is_ok();
    refresh_display(host, level, pos, slots);
    ok
}

/// Put the stacks into the entity's `Display` for clients (and send it).
pub fn refresh_display(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    slots: &[Option<ItemStack>],
) {
    let Some(entity) = host.block_entity(level, pos) else {
        return;
    };
    let mut data = Compound::new();
    data.insert(items::DISPLAY.into(), items::display(&*host, slots));
    let _ = entity.merge_data(host, data);
}

/// `SharedDepotBlockMethods.onLanded`: a dropped stack lying on the depot (its block position is
/// the depot's) goes onto an empty depot whole. True when one did.
pub fn catch_landed(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    slots: &mut [Option<ItemStack>],
) -> bool {
    if slots[HELD].is_some() {
        return false;
    }
    let lo = [pos[0] as f64, pos[1] as f64, pos[2] as f64];
    let hi = [lo[0] + 1.0, lo[1] + 1.0, lo[2] + 1.0];
    let Some(entities) = level.entities_in(&*host, lo, hi) else {
        return false;
    };
    for entity in entities {
        let Some(item) = host.item_entity(entity) else {
            continue;
        };
        // An item goes in as it lands (`updateEntityAfterFallOn`).
        if entity.on_ground(&*host) != Some(true) {
            continue;
        }
        let Some(at) = entity.position(&*host) else {
            continue;
        };
        if at.map(|v| v.floor() as i32) != pos {
            continue;
        }
        let Some(stack) = item.stack(&*host) else {
            continue;
        };
        slots[HELD] = Some(stack);
        let _ = entity.discard(host);
        // `DepotBehaviour.insert` from above: the plop.
        crate::fx::play_at_block(host, level, crate::fx::sounds::DEPOT_PLOP, pos, 1.0, 1.0);
        return true;
    }
    false
}

/// A right-click on the depot's top.
pub fn on_use(
    host: &mut dyn ServerHost,
    click: &mod_api::BlockClick<'_>,
) -> Option<InteractionResult> {
    if click.hit.face != [0, 1, 0] {
        return None;
    }
    let player = host.players().acting_player()?;
    let level = player.level(&*host)?;
    let pos = click.pos;
    let mut slots = read_slots(&*host, level, pos, SLOTS)?;
    // Everything on the depot goes back to the player.
    for s in slots.iter_mut() {
        if let Some(stack) = s.take() {
            let _ = player.give_stack(host, stack);
        }
    }
    // The hand's stack goes on top and the hand is emptied, in creative too (`setItemInHand(hand,
    // EMPTY)`). Giving back may have topped the hand's own stack up first
    // (`placeItemBackInInventory` tries the selected slot first): Create puts that grown stack down.
    // A mechanical arm is never put down (`shouldntPlaceItem`).
    if let Some(held) = click.stack
        && items::item_id(&*host, held) != "create:mechanical_arm"
    {
        let living = mod_api::LivingRef::new(player.entity());
        if let Some(stack) = living.hand_item(&*host, click.hand).or_else(|| Some(held.clone())) {
            slots[HELD] = Some(stack);
            let _ = living.set_hand_item(host, click.hand, None);
            crate::fx::play_at_block(host, level, crate::fx::sounds::DEPOT_SLIDE, pos, 1.0, 1.0);
        }
    }
    write_slots(host, level, pos, &slots);
    Some(InteractionResult::Success)
}

/// `DepotBehaviour.handleProcessingOnItem` with `convertToAndLeaveHeld(outputs, left)`: the held
/// stack becomes `left` and the outputs go to the output buffer; with nothing left, the first
/// output is held instead. False (nothing changed) when the outputs don't fit.
pub fn replace_held(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    left: Option<ItemStack>,
    outputs: Vec<ItemStack>,
) -> bool {
    let Some(mut slots) = read_slots(&*host, level, pos, SLOTS) else {
        return false;
    };
    let mut rest = outputs.into_iter();
    match left {
        Some(l) => {
            let rest: Vec<_> = rest.collect();
            if !items::fits(&*host, &slots, OUTPUTS, &rest) {
                return false;
            }
            slots[HELD] = Some(l);
            for r in rest {
                let _ = items::insert(&*host, &mut slots, OUTPUTS, r);
            }
        }
        None => {
            slots[HELD] = rest.next();
            for r in rest {
                let _ = items::insert(&*host, &mut slots, OUTPUTS, r);
            }
        }
    }
    write_slots(host, level, pos, &slots)
}
