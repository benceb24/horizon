//! The spout (`SpoutBlockEntity`): a one-bucket tank filled through pipes from any side but
//! its bottom, filling the item held on a depot two blocks below (`BeltProcessingBehaviour`)
//! with Create's filling recipes, or as `GenericItemFilling` fills bottles and buckets. A fill
//! starts when the fluid is there (`FILLING_TIME`, 20 ticks) and happens at 5 ticks left.

use mod_api::{Compound, FluidStack, Host, ItemStack, LevelRef, ServerHost, Tag};

use super::tanks::{self, Access, NbtTanks};
use super::{Pos, fluid_id, get_int};
use crate::processing::depot;
use crate::processing::items::{self, HostTags, Rng};
use crate::processing::recipes::{Book, FluidIngredient};

pub const CAPACITY: u32 = 1000;
pub const FILLING_TIME: i32 = 20;
pub const PROCESSING: &str = "ProcessingTicks";
pub const FLUIDS: &str = "Fluids";

pub fn handler(level: LevelRef, pos: Pos, side: Option<mod_api::Direction>) -> Option<NbtTanks> {
    if side == Some(mod_api::Direction::Down) {
        return None;
    }
    Some(NbtTanks {
        level,
        at: pos,
        key: FLUIDS,
        capacities: vec![CAPACITY],
        access: vec![tanks::BOTH],
        creative: false,
    })
}

/// Whether `stack`'s fluid is what `ingredient` asks for (a fluid id or a `#tag`).
pub fn fluid_matches(host: &dyn Host, ingredient: &FluidIngredient, stack: &FluidStack) -> bool {
    let Some(id) = fluid_id(host, stack) else {
        return false;
    };
    let fluid = match ingredient.fluid.strip_prefix('#') {
        Some(tag) => host.fluid_in_tag(&id, tag).unwrap_or(false),
        None => super::still_id(&ingredient.fluid) == super::still_id(&id),
    };
    // `neoforge:components`: the stack's potion is the one asked for.
    fluid
        && ingredient.potion.as_deref().is_none_or(|want| {
            let potion = stack
                .components
                .as_deref()
                .and_then(|c| c.as_nbt().get(&"minecraft:potion_contents".into()).cloned());
            matches!(potion, Some(Tag::Compound(c))
                if matches!(c.get(&"potion".into()), Some(Tag::String(p)) if p.to_string_lossy() == want))
        })
}

/// What filling `item` takes of `fluid` and gives: Create's `create:filling` recipes first
/// (`FillingBySpout.getRequiredAmountForItem`, `fillItem`), then `GenericItemFilling`.
pub fn filling(
    host: &dyn Host,
    book: &Book,
    item: &ItemStack,
    fluid: &FluidStack,
    rng: &mut Rng,
) -> Option<(u32, Option<ItemStack>)> {
    let id = items::item_id(host, item);
    let tags = HostTags(host);
    let step = crate::processing::assembly::step_for(host, item, "create:filling");
    for recipe in step.iter().chain(book.of(host, "create:filling").iter()) {
        if recipe.ingredients.len() != 1 || !recipe.ingredients[0].test(&id, &tags) {
            continue;
        }
        let Some(need) = recipe.fluids.first() else {
            continue;
        };
        if !fluid_matches(host, need, fluid) {
            continue;
        }
        let out = items::roll(&recipe.results, rng)
            .into_iter()
            .find_map(|(i, n)| items::stack_of(host, &i, n));
        return Some((need.amount, out));
    }
    generic_fill(host, &id, fluid)
}

/// Whether any recipe or `GenericItemFilling` fills `item` at all (`canItemBeFilled`).
pub fn can_be_filled(host: &dyn Host, book: &Book, item: &ItemStack) -> bool {
    let id = items::item_id(host, item);
    let tags = HostTags(host);
    crate::processing::assembly::step_for(host, item, "create:filling").is_some()
        || book.of(host, "create:filling")
        .iter()
        .any(|r| r.ingredients.len() == 1 && r.ingredients[0].test(&id, &tags))
        || matches!(id.as_str(), "minecraft:glass_bottle" | "minecraft:bucket")
}

/// `GenericItemFilling`: a glass bottle takes 250 mB of water (a water bottle) or of a potion; a
/// bucket takes a bucket of a fluid that has one.
fn generic_fill(
    host: &dyn Host,
    item: &str,
    fluid: &FluidStack,
) -> Option<(u32, Option<ItemStack>)> {
    let fid = fluid_id(host, fluid)?;
    match item {
        "minecraft:glass_bottle" => {
            let mut out = items::stack_of(host, "minecraft:potion", 1)?;
            let contents = match fid.as_str() {
                "minecraft:water" => {
                    let mut c = Compound::new();
                    c.insert("potion".into(), Tag::String("minecraft:water".into()));
                    Tag::Compound(c)
                }
                "create:potion" => fluid
                    .components
                    .as_deref()
                    .and_then(|c| c.as_nbt().get(&"minecraft:potion_contents".into()).cloned())?,
                _ => return None,
            };
            let mut patch = Compound::new();
            patch.insert("minecraft:potion_contents".into(), contents);
            out.set_components(patch).ok()?;
            Some((250, Some(out)))
        }
        "minecraft:bucket" => {
            let bucket = match fid.as_str() {
                "minecraft:water" => "minecraft:water_bucket".to_owned(),
                "minecraft:lava" => "minecraft:lava_bucket".to_owned(),
                "create:milk" => "minecraft:milk_bucket".to_owned(),
                other => host.fluid_bucket(other)?.id(host),
            };
            Some((1000, items::stack_of(host, &bucket, 1)))
        }
        _ => None,
    }
}

/// What a spout's block entity keeps: its tank and its processing ticks.
pub fn tank(host: &dyn Host, nbt: &Compound) -> Option<FluidStack> {
    tanks::read_from(host, nbt, FLUIDS, 1).pop().flatten()
}

/// One tick of the spout at `pos`: the processing countdown, and the item on a depot two blocks
/// below (`whenItemHeld`). True when its data changed.
pub fn tick(
    host: &mut dyn ServerHost,
    book: &Book,
    level: LevelRef,
    pos: Pos,
    nbt: &mut Compound,
) -> bool {
    let mut ticks = if nbt.get(&PROCESSING.into()).is_some() {
        get_int(nbt, PROCESSING)
    } else {
        -1
    };
    let before = ticks;
    if ticks >= 0 {
        ticks -= 1;
    }
    let below = [pos[0], pos[1] - 2, pos[2]];
    let below_id = level.block(&*host, below).map(|b| b.id(&*host));
    let depot = below_id.as_deref() == Some("create:depot");
    let mut changed = false;
    // On a belt: the stack the belt holds still under the spout.
    if below_id.as_deref() == Some("create:belt")
        && (ticks == -1 || ticks == 5)
        && let Some(fluid) = tank(&*host, nbt)
        && let Some(held) = crate::logistics::belt::held_stack(&*host, level, below)
        && can_be_filled(&*host, book, &held)
    {
        let seed =
            level.game_time(&*host).unwrap_or(0) as u64 ^ ((pos[0] as u64) << 20) ^ pos[2] as u64;
        if let Some((need, out)) = filling(&*host, book, &held, &fluid, &mut Rng::new(seed))
            && need <= fluid.amount
        {
            if ticks == -1 {
                ticks = FILLING_TIME;
                crate::fx::machines::spout_start(host, level, pos);
            } else {
                crate::fx::machines::spout_splash(host, level, pos, &fluid);
                let rest = held.count() - 1;
                let left_stack = (rest > 0).then(|| {
                    let mut l = held.clone();
                    let _ = l.set_count(rest);
                    l
                });
                crate::logistics::belt::convert_held(
                    host,
                    level,
                    below,
                    left_stack,
                    out.into_iter().collect(),
                );
                let left = fluid.amount - need;
                nbt.insert(
                    FLUIDS.into(),
                    tanks::tag(&*host, &[(left > 0).then(|| fluid.with_amount(left))]),
                );
                changed = true;
            }
        }
    }
    if depot
        && (ticks == -1 || ticks == 5)
        && let Some(fluid) = tank(&*host, nbt)
        && let Some(mut slots) = depot::read_slots(&*host, level, below, depot::SLOTS)
        && let Some(held) = slots[depot::HELD].clone()
        && can_be_filled(&*host, book, &held)
    {
        let seed =
            level.game_time(&*host).unwrap_or(0) as u64 ^ ((pos[0] as u64) << 20) ^ pos[2] as u64;
        if let Some((need, out)) = filling(&*host, book, &held, &fluid, &mut Rng::new(seed))
            && need <= fluid.amount
        {
            if ticks == -1 {
                ticks = FILLING_TIME;
                crate::fx::machines::spout_start(host, level, pos);
            } else {
                crate::fx::machines::spout_splash(host, level, pos, &fluid);
                // `handleProcessingOnItem` with `convertToAndLeaveHeld`: the rest of the stack
                // stays held, the filled item goes to the outputs (or is held, from the last).
                let rest = held.count() - 1;
                if rest > 0 {
                    let mut left = held.clone();
                    let _ = left.set_count(rest);
                    if let Some(out) = out
                        && items::insert(&*host, &mut slots, depot::OUTPUTS, out).is_some()
                    {
                        return false;
                    }
                    slots[depot::HELD] = Some(left);
                } else {
                    slots[depot::HELD] = out;
                }
                depot::write_slots(host, level, below, &slots);
                let left = fluid.amount - need;
                nbt.insert(
                    FLUIDS.into(),
                    tanks::tag(&*host, &[(left > 0).then(|| fluid.with_amount(left))]),
                );
                changed = true;
            }
        }
    }
    if ticks >= 8
        && let Some(fluid) = tank(&*host, nbt)
    {
        crate::fx::machines::spout_pouring(host, level, pos, &fluid);
    }
    if ticks != before {
        nbt.insert(PROCESSING.into(), Tag::Int(ticks));
        changed = true;
    }
    changed
}

/// The access a tank of the drain has: pipes drain it, nothing fills it from outside.
pub const DRAIN_ONLY: Access = Access {
    fill: false,
    drain: true,
};
