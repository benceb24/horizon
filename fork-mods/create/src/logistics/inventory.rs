//! Moving stacks in and out of whatever block holds items (chests, hoppers, Create's own blocks
//! with a container), through the item capability as Create reaches `IItemHandler`s
//! (`ItemHandlerHelper.insertItemStacked`, `ItemHelper.extract`).

use mod_api::{Direction, HostTransaction, ITEMS, ItemResource, ItemStack, LevelRef, ServerHost};

/// Whether the block at `pos` holds items as seen from `side`.
pub fn has_items(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    side: Option<Direction>,
) -> bool {
    level.capability(host, &ITEMS, pos, side).is_some()
}

/// `insertItemStacked`: `stack` into the block at `pos` (merging into equal stacks first);
/// what didn't fit, None when all of it went in. Returns the stack untouched without a handler.
pub fn insert(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    side: Option<Direction>,
    stack: ItemStack,
) -> Option<ItemStack> {
    let Some(handler) = level.capability(host, &ITEMS, pos, side) else {
        return Some(stack);
    };
    let resource = ItemResource::of(&stack);
    let count = stack.count();
    let left = host
        .transaction(|host, tx| {
            let size = handler.size(host);
            let mut left = count;
            // Equal stacks first, then empty slots.
            for pass in 0..2 {
                for i in 0..size {
                    if left == 0 {
                        break;
                    }
                    let here = handler.amount(host, i);
                    let same = handler.resource(host, i).is_some_and(|r| r == resource);
                    if (pass == 0 && here > 0 && same) || (pass == 1 && here == 0) {
                        left -= handler.insert(host, tx, i, &resource, left).min(left);
                    }
                }
            }
            Ok::<_, ()>(left)
        })
        .unwrap_or(count);
    if left == 0 {
        return None;
    }
    let mut rest = stack;
    let _ = rest.set_count(left);
    Some(rest)
}

/// `ItemHelper.extract` in `UPTO` mode: up to `max` of the first item kind `accept` takes, from
/// every slot holding it.
pub fn extract(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    side: Option<Direction>,
    max: u32,
    accept: impl Fn(&dyn mod_api::Host, &ItemStack) -> bool,
) -> Option<ItemStack> {
    let handler = level.capability(host, &ITEMS, pos, side)?;
    let size = handler.size(host);
    let resource = (0..size).find_map(|i| {
        let r = handler.resource(host, i)?;
        (handler.amount(host, i) > 0 && accept(&*host, r.as_stack())).then_some(r)
    })?;
    let taken = host
        .transaction(|host, tx| {
            let mut taken = 0;
            for i in 0..size {
                if taken >= max {
                    break;
                }
                if handler.resource(host, i).is_some_and(|r| r == resource) {
                    taken += handler.extract(host, tx, i, &resource, max - taken);
                }
            }
            Ok::<_, ()>(taken)
        })
        .unwrap_or(0);
    if taken == 0 {
        return None;
    }
    let mut out = resource.as_stack().clone();
    let _ = out.set_count(taken);
    Some(out)
}

/// The number of slots the block at `pos` shows `side` (`IItemHandler.getSlots`); 0 without one.
pub fn slots(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], side: Option<Direction>) -> usize {
    level
        .capability(host, &ITEMS, pos, side)
        .map_or(0, |h| h.size(host))
}

/// `IItemHandler.extractItem(slot, amount, simulate)`.
pub fn extract_slot(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    side: Option<Direction>,
    slot: usize,
    amount: u32,
    simulate: bool,
) -> Option<ItemStack> {
    let handler = level.capability(host, &ITEMS, pos, side)?;
    if slot >= handler.size(host) || handler.amount(host, slot) == 0 {
        return None;
    }
    let resource = handler.resource(host, slot)?;
    let run = |host: &mut dyn ServerHost, tx: &mod_api::Transaction| {
        handler.extract(host, tx, slot, &resource, amount)
    };
    let taken = if simulate {
        match host.transaction(|host, tx| Err::<(), _>(run(host, tx))) {
            Err(n) => n,
            Ok(()) => 0,
        }
    } else {
        host.transaction(|host, tx| Ok::<_, ()>(run(host, tx)))
            .unwrap_or(0)
    };
    if taken == 0 {
        return None;
    }
    let mut out = resource.as_stack().clone();
    let _ = out.set_count(taken);
    Some(out)
}

/// `ItemHandlerHelper.insertItem`: `stack` into the slots in order; what is left (None: all of
/// it went in). Without a handler, all of it is left.
pub fn insert_in_order(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    side: Option<Direction>,
    stack: ItemStack,
    simulate: bool,
) -> Option<ItemStack> {
    let Some(handler) = level.capability(host, &ITEMS, pos, side) else {
        return Some(stack);
    };
    let resource = ItemResource::of(&stack);
    let count = stack.count();
    let run = |host: &mut dyn ServerHost, tx: &mod_api::Transaction| {
        let mut left = count;
        for i in 0..handler.size(host) {
            if left == 0 {
                break;
            }
            left -= handler.insert(host, tx, i, &resource, left).min(left);
        }
        left
    };
    let left = if simulate {
        match host.transaction(|host, tx| Err::<(), _>(run(host, tx))) {
            Err(n) => n,
            Ok(()) => count,
        }
    } else {
        host.transaction(|host, tx| Ok::<_, ()>(run(host, tx)))
            .unwrap_or(count)
    };
    if left == 0 {
        return None;
    }
    let mut rest = stack;
    let _ = rest.set_count(left);
    Some(rest)
}
