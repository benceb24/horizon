//! The millstone (`MillstoneBlockEntity`): one input slot and nine outputs. A recipe's
//! `processing_time` counts down by `clamp(|rpm| / 16, 1, 512)` a tick; a stack with no milling
//! recipe waits 100. Items dropped on top go in as they land (`updateEntityAfterFallOn`: stacked onto
//! the input, only items with a milling recipe), an empty hand takes the outputs, or the input when
//! there are none.

use mod_api::{
    Compound, HostTransaction, InteractionResult, ItemStack, LevelRef, ModContainer, ServerHost,
    Tag,
};

use crate::kinetics::world::{SPEED, get_f32, get_i32};

use super::depot;
use super::items::{self, HostTags, Rng};
use super::recipes::Book;

pub const SLOTS: usize = 10;
pub const INPUT: usize = 0;
pub const OUTPUTS: std::ops::Range<usize> = 1..10;
const TIMER: &str = "Timer";

pub fn container() -> ModContainer {
    let mut faces: [Vec<usize>; 6] = std::array::from_fn(|_| OUTPUTS.collect());
    // The top (Direction::Up = 1) takes input.
    faces[1] = vec![INPUT];
    ModContainer {
        slots: SLOTS,
        faces,
        inputs: vec![INPUT],
        outputs: OUTPUTS.collect(),
        menu: None,
    }
}

/// `getProcessingSpeed`.
pub fn processing_speed(speed: f32) -> i32 {
    ((speed / 16.0).abs() as i32).clamp(1, 512)
}

/// One server tick; true when the entity changed.
pub fn tick(
    host: &mut dyn ServerHost,
    book: &Book,
    level: LevelRef,
    pos: [i32; 3],
    nbt: &mut Compound,
    slots: &mut [Option<ItemStack>],
) -> bool {
    if slots.len() < SLOTS {
        return false;
    }
    let speed = get_f32(nbt, SPEED);
    // Items dropped on top go in whether it turns or not (`MillstoneBlock.updateEntityAfterFallOn`).
    let changed = pull_from_above(host, book, level, pos, slots);
    if speed == 0.0 {
        return changed;
    }
    if OUTPUTS
        .into_iter()
        .any(|i| slots[i].as_ref().is_some_and(|s| s.count() >= 64))
    {
        return changed;
    }
    let mut timer = get_i32(nbt, TIMER);
    let Some(input) = slots[INPUT].clone() else {
        return changed;
    };
    let tags = HostTags(&*host);
    let id = items::item_id(&*host, &input);
    let recipes = book.of(&*host, "create:milling");
    let recipe = recipes.iter().find(|r| r.takes_one(&id, &tags));
    if timer > 0 {
        timer -= processing_speed(speed);
        crate::fx::machines::milling(host, level, pos, speed, &input);
        if timer <= 0
            && let Some(recipe) = recipe
        {
            let seed =
                level.game_time(&*host).unwrap_or(0) as u64 ^ (pos[0] as u64) << 16 ^ pos[2] as u64;
            let results: Vec<_> = items::roll(&recipe.results, &mut Rng::new(seed))
                .into_iter()
                .filter_map(|(id, n)| items::stack_of(&*host, &id, n))
                .collect();
            let mut left = input;
            if left.count() == 1 {
                slots[INPUT] = None;
            } else {
                let _ = left.set_count(left.count() - 1);
                slots[INPUT] = Some(left);
            }
            for r in results {
                let _ = items::insert(&*host, slots, OUTPUTS, r);
            }
            timer = 0;
        }
    } else {
        timer = recipe
            .map(|r| r.processing_time.max(1) as i32)
            .unwrap_or(100);
    }
    nbt.insert(TIMER.into(), Tag::Int(timer));
    true
}

/// `MillstoneBlock.updateEntityAfterFallOn` through `MillstoneInventoryHandler.insertItem(0, ..)`:
/// a landed item stacks onto the input slot when it has a milling recipe (`canProcess`); what
/// doesn't fit stays on top.
fn pull_from_above(
    host: &mut dyn ServerHost,
    book: &Book,
    level: LevelRef,
    pos: [i32; 3],
    slots: &mut [Option<ItemStack>],
) -> bool {
    let lo = [pos[0] as f64, pos[1] as f64 + 0.5, pos[2] as f64];
    let hi = [
        pos[0] as f64 + 1.0,
        pos[1] as f64 + 1.5,
        pos[2] as f64 + 1.0,
    ];
    let Some(entities) = level.entities_in(&*host, lo, hi) else {
        return false;
    };
    let mut changed = false;
    for entity in entities {
        let Some(item) = host.item_entity(entity) else {
            continue;
        };
        // An item goes in as it lands (`updateEntityAfterFallOn`).
        if entity.on_ground(&*host) != Some(true) {
            continue;
        }
        let Some(stack) = item.stack(&*host) else {
            continue;
        };
        let id = items::item_id(&*host, &stack);
        let tags = HostTags(&*host);
        if !book
            .of(&*host, "create:milling")
            .iter()
            .any(|r| r.takes_one(&id, &tags))
        {
            continue;
        }
        let count = stack.count();
        match items::insert(&*host, slots, INPUT..INPUT + 1, stack) {
            None => {
                let _ = entity.discard(host);
                changed = true;
            }
            Some(rest) if rest.count() < count => {
                let _ = item.set_stack(host, rest);
                changed = true;
            }
            Some(_) => {}
        }
    }
    changed
}

/// An empty hand takes the outputs, or the input when there are none.
pub fn on_use(
    host: &mut dyn ServerHost,
    click: &mod_api::BlockClick<'_>,
) -> Option<InteractionResult> {
    if click.stack.is_some() {
        return None;
    }
    let player = host.players().acting_player()?;
    let level = player.level(&*host)?;
    let mut slots = depot::read_slots(&*host, level, click.pos, SLOTS)?;
    let mut any = false;
    for i in OUTPUTS {
        if let Some(s) = slots[i].take() {
            any = true;
            let _ = player.give_stack(host, s);
        }
    }
    if !any && let Some(s) = slots[INPUT].take() {
        let _ = player.give_stack(host, s);
    }
    let entity = host.block_entity(level, click.pos)?;
    let _ = host.transaction(|host, tx| {
        for (i, s) in slots.iter().enumerate() {
            entity
                .set_item_slot(host, tx, i as u32, s.clone())
                .map_err(|_| ())?;
        }
        Ok::<_, ()>(())
    });
    Some(InteractionResult::Success)
}
