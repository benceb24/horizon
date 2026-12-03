//! The item drain (`ItemDrainBlockEntity`): one item at a time crosses it at 1/8 of a block a
//! tick in the direction it came in; one that can be emptied stops in the middle for 20 ticks
//! (`FILLING_TIME`) and gives its fluid to the drain's 1.5 bucket tank (waiting while it
//! wouldn't fit), then goes on and leaves on the far side: into a depot, belt or other drain
//! there, else dropped unless a solid face is in the way. Pipes drain the tank; nothing fills it
//! from outside. Emptying follows Create's `create:emptying` recipes, then `GenericItemEmptying`
//! (buckets, potions).

use mod_api::{Compound, Direction, FluidStack, Host, ItemStack, LevelRef, ServerHost, Tag};

use super::tanks::{self, NbtTanks};
use super::{Pos, dir_name, dir_vec, get_int, parse_dir, stack_of};
use crate::kinetics::world::{f32_tag, get_f32};
use crate::processing::items::{self, HostTags, Rng};
use crate::processing::recipes::Book;

pub const CAPACITY: u32 = 1500;
pub const FILLING_TIME: i32 = 20;
pub const FLUIDS: &str = "Fluids";
pub const HELD: &str = "HeldItem";
pub const POSITION: &str = "BeltPosition";
pub const SIDE: &str = "InsertedFrom";
pub const PROCESSING: &str = "ProcessingTicks";

/// `internalTank.allowInsertion()`: set while a player's click empties a container into the
/// drain (`ItemDrainBlock.tryExchange`); otherwise its tank only drains.
pub static ALLOW_INSERTION: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn handler(level: LevelRef, pos: Pos) -> NbtTanks {
    let insert = ALLOW_INSERTION.load(std::sync::atomic::Ordering::Relaxed);
    NbtTanks {
        level,
        at: pos,
        key: FLUIDS,
        capacities: vec![CAPACITY],
        access: vec![if insert { super::tanks::BOTH } else { super::spout::DRAIN_ONLY }],
        creative: false,
    }
}

/// What emptying `item` gives: its fluid and what is left of the item
/// (`GenericItemEmptying.emptyItem`).
pub fn emptying(
    host: &dyn Host,
    book: &Book,
    item: &ItemStack,
) -> Option<(FluidStack, Option<ItemStack>)> {
    let id = items::item_id(host, item);
    let tags = HostTags(host);
    for recipe in book.of(host, "create:emptying").iter() {
        if recipe.ingredients.len() != 1 || !recipe.ingredients[0].test(&id, &tags) {
            continue;
        }
        let Some(f) = recipe.fluid_results.first() else {
            continue;
        };
        let fluid = stack_of(host, &f.fluid, f.amount)?;
        let out = items::roll(&recipe.results, &mut Rng::new(0))
            .into_iter()
            .find_map(|(i, n)| items::stack_of(host, &i, n));
        return Some((fluid, out));
    }
    empty_container(host, item)
}

pub fn empty_container(host: &dyn Host, item: &ItemStack) -> Option<(FluidStack, Option<ItemStack>)> {
    let id = items::item_id(host, item);
    match id.as_str() {
        "minecraft:potion" => {
            let contents = item
                .components()
                .and_then(|c| c.as_nbt().get(&"minecraft:potion_contents".into()).cloned());
            let water = matches!(&contents, Some(Tag::Compound(c))
                if matches!(c.get(&"potion".into()), Some(Tag::String(p)) if p.to_string_lossy() == "minecraft:water")
                    && c.len() == 1);
            let fluid = if water {
                stack_of(host, "minecraft:water", 250)?
            } else {
                let mut f = stack_of(host, "create:potion", 250)?;
                let mut patch = Compound::new();
                patch.insert("minecraft:potion_contents".into(), contents?);
                f.components = Some(Box::new(patch.into()));
                f
            };
            Some((fluid, items::stack_of(host, "minecraft:glass_bottle", 1)))
        }
        "minecraft:water_bucket" | "minecraft:lava_bucket" | "minecraft:milk_bucket" => {
            let fluid = match id.as_str() {
                "minecraft:water_bucket" => "minecraft:water",
                "minecraft:lava_bucket" => "minecraft:lava",
                _ => "create:milk",
            };
            Some((
                stack_of(host, fluid, 1000)?,
                items::stack_of(host, "minecraft:bucket", 1),
            ))
        }
        other => {
            let fluid = other.strip_suffix("_bucket")?;
            host.fluid_bucket(fluid)?;
            Some((
                stack_of(host, fluid, 1000)?,
                items::stack_of(host, "minecraft:bucket", 1),
            ))
        }
    }
}

fn held(host: &dyn Host, nbt: &Compound) -> Option<ItemStack> {
    match nbt.get(&HELD.into()) {
        Some(Tag::Compound(c)) => ItemStack::from_nbt(host, c),
        _ => None,
    }
}

fn set_held(host: &dyn Host, nbt: &mut Compound, stack: Option<&ItemStack>) {
    match stack.and_then(|s| s.to_nbt(host)) {
        Some(c) => {
            nbt.insert(HELD.into(), Tag::Compound(c));
        }
        None => {
            nbt.remove(&HELD.into());
        }
    }
}

/// `tryInsertingFromSide`: an item arriving moving `side`; what is left of it. One item of a
/// stack that can be emptied goes in at a time.
pub fn insert(
    host: &dyn Host,
    book: &Book,
    nbt: &mut Compound,
    stack: ItemStack,
    side: Direction,
) -> Option<ItemStack> {
    if held(host, nbt).is_some() {
        return Some(stack);
    }
    let mut rest = None;
    let mut inserted = stack.clone();
    if stack.count() > 1 && emptying(host, book, &stack).is_some() {
        let mut r = stack.clone();
        let _ = r.set_count(stack.count() - 1);
        rest = Some(r);
        let _ = inserted.set_count(1);
    }
    set_held(host, nbt, Some(&inserted));
    let start = if matches!(side, Direction::Up | Direction::Down) {
        0.5
    } else {
        0.0
    };
    nbt.insert(POSITION.into(), f32_tag(start));
    nbt.insert(SIDE.into(), Tag::String(dir_name(side).into()));
    nbt.insert(PROCESSING.into(), Tag::Int(0));
    rest
}

/// One tick of the drain at `pos`. True when its data changed.
pub fn tick(
    host: &mut dyn ServerHost,
    book: &Book,
    level: LevelRef,
    pos: Pos,
    nbt: &mut Compound,
) -> bool {
    let Some(item) = held(&*host, nbt) else {
        if get_int(nbt, PROCESSING) != 0 {
            nbt.insert(PROCESSING.into(), Tag::Int(0));
            return true;
        }
        return pull_landed(host, book, level, pos, nbt);
    };
    let mut ticks = get_int(nbt, PROCESSING);
    if ticks > 0 {
        ticks -= 1;
        nbt.insert(PROCESSING.into(), Tag::Int(ticks));
        // `continueProcessing`.
        if ticks < 5 {
            return true;
        }
        let Some((fluid, out)) = emptying(&*host, book, &item) else {
            nbt.insert(PROCESSING.into(), Tag::Int(0));
            return true;
        };
        let tank = tanks::read_from(&*host, nbt, FLUIDS, 1).pop().flatten();
        let fits = match &tank {
            None => fluid.amount <= CAPACITY,
            Some(t) => super::same(t, &fluid) && t.amount + fluid.amount <= CAPACITY,
        };
        if ticks > 5 {
            if !fits {
                nbt.insert(PROCESSING.into(), Tag::Int(FILLING_TIME));
            }
            return true;
        }
        if !fits {
            nbt.insert(PROCESSING.into(), Tag::Int(FILLING_TIME));
            return true;
        }
        let total = tank.map_or(0, |t| t.amount) + fluid.amount;
        nbt.insert(
            FLUIDS.into(),
            tanks::tag(&*host, &[Some(fluid.with_amount(total))]),
        );
        set_held(&*host, nbt, out.as_ref());
        return true;
    }
    let before = get_f32(nbt, POSITION);
    let mut position = before + 1.0 / 8.0;
    let side = match nbt.get(&SIDE.into()) {
        Some(Tag::String(s)) => parse_dir(&s.to_string_lossy()).unwrap_or(Direction::North),
        _ => Direction::North,
    };
    if position > 1.0 {
        nbt.insert(POSITION.into(), f32_tag(1.0));
        return eject(host, book, level, pos, nbt, item, side);
    }
    if before < 0.5 && position >= 0.5 && emptying(&*host, book, &item).is_some() {
        position = 0.5;
        nbt.insert(PROCESSING.into(), Tag::Int(FILLING_TIME));
    }
    nbt.insert(POSITION.into(), f32_tag(position));
    true
}

/// The item leaves on side `side`: into another drain or a depot there, else dropped when no
/// solid face is in the way.
fn eject(
    host: &mut dyn ServerHost,
    book: &Book,
    level: LevelRef,
    pos: Pos,
    nbt: &mut Compound,
    item: ItemStack,
    side: Direction,
) -> bool {
    let next = super::offset(pos, side);
    let next_id = level.block(&*host, next).map(|b| b.id(&*host));
    match next_id.as_deref() {
        Some("create:item_drain") => {
            let Some(entity) = host.block_entity(level, next) else {
                return false;
            };
            let mut data = entity.data(&*host).unwrap_or_default();
            let rest = insert(&*host, book, &mut data, item.clone(), side);
            if rest.as_ref().is_some_and(|r| r.count() == item.count()) {
                return false;
            }
            let _ = entity.merge_data(host, data);
            set_held(&*host, nbt, rest.as_ref());
            true
        }
        Some("create:depot") => {
            let Some(mut slots) = crate::processing::depot::read_slots(
                &*host,
                level,
                next,
                crate::processing::depot::SLOTS,
            ) else {
                return false;
            };
            if slots[crate::processing::depot::HELD].is_some() {
                return false;
            }
            slots[crate::processing::depot::HELD] = Some(item);
            crate::processing::depot::write_slots(host, level, next, &slots);
            set_held(&*host, nbt, None);
            true
        }
        _ => {
            if super::pipes::solid_face(&*host, level, next, super::opposite(side)) {
                return false;
            }
            let [dx, _, dz] = dir_vec(side);
            let x = pos[0] as f64 + 0.5 + dx as f64 * 0.75;
            let z = pos[2] as f64 + 0.5 + dz as f64 * 0.75;
            let y = pos[1] as f64 + 0.5 + 6.0 / 16.0;
            let _ = level.spawn_item(host, x, y, z, item, 10);
            set_held(&*host, nbt, None);
            true
        }
    }
}

/// `ItemDrainBlock.updateEntityAfterFallOn`: an item landing on the drain goes in, moving the
/// way it moved.
fn pull_landed(
    host: &mut dyn ServerHost,
    book: &Book,
    level: LevelRef,
    pos: Pos,
    nbt: &mut Compound,
) -> bool {
    let lo = [pos[0] as f64, pos[1] as f64, pos[2] as f64];
    let hi = [
        pos[0] as f64 + 1.0,
        pos[1] as f64 + 1.0,
        pos[2] as f64 + 1.0,
    ];
    let Some(entities) = level.entities_in(&*host, lo, hi) else {
        return false;
    };
    for entity in entities {
        let Some(item) = host.item_entity(entity) else {
            continue;
        };
        if entity.on_ground(&*host) != Some(true) {
            continue;
        }
        let Some(stack) = item.stack(&*host) else {
            continue;
        };
        let v = entity.velocity(&*host).unwrap_or([0.0; 3]);
        let side = if v[0].abs() < 1e-4 && v[2].abs() < 1e-4 {
            Direction::North
        } else if v[0].abs() > v[2].abs() {
            if v[0] > 0.0 {
                Direction::East
            } else {
                Direction::West
            }
        } else if v[2] > 0.0 {
            Direction::South
        } else {
            Direction::North
        };
        match insert(&*host, book, nbt, stack.clone(), side) {
            None => {
                let _ = entity.discard(host);
            }
            Some(rest) if rest.count() != stack.count() => {
                let _ = item.set_stack(host, rest);
            }
            Some(_) => continue,
        }
        return true;
    }
    false
}

/// A click with an empty hand takes the held item.
pub fn take_held(host: &dyn Host, nbt: &mut Compound) -> Option<ItemStack> {
    let h = held(host, nbt)?;
    set_held(host, nbt, None);
    nbt.insert(PROCESSING.into(), Tag::Int(0));
    Some(h)
}

pub fn shown(host: &dyn Host, nbt: &Compound) -> Option<(ItemStack, f32, Direction)> {
    let item = held(host, nbt)?;
    let side = match nbt.get(&SIDE.into()) {
        Some(Tag::String(s)) => parse_dir(&s.to_string_lossy()).unwrap_or(Direction::North),
        _ => Direction::North,
    };
    Some((item, get_f32(nbt, POSITION), side))
}
