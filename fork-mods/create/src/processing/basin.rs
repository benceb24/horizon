//! The basin (`BasinBlockEntity`) and the blaze burner under it (`BlazeBurnerBlockEntity`).
//!
//! The basin has nine input and nine output slots. A mixer or a press two blocks above runs a
//! recipe of its type (`create:mixing`, `create:compacting`) when the inputs hold every ingredient,
//! the burner below gives the heat it needs (`HeatCondition`) and the results fit the outputs
//! (`BasinRecipe.apply`). Fluid ingredients and results are not carried yet: such recipes don't
//! match.
//!
//! A blaze burner is kindled while it burns fuel given by hand (`tryUpdateFuel`: up to 10000
//! ticks, topped up below 500) and seething while it burns a blaze cake.

use mod_api::{
    Compound, HostTransaction, InteractionResult, ItemPlace, ItemResource, ItemStack, LevelRef,
    ModContainer, ServerHost, Tag,
};

use crate::kinetics::world::{get_bool, get_i32};

use super::depot;
use super::items::{self, HostTags};
use super::recipes::{Book, Heat, Recipe};

pub const SLOTS: usize = 18;
pub const INPUTS: std::ops::Range<usize> = 0..9;
pub const OUTPUTS: std::ops::Range<usize> = 9..18;

pub fn container() -> ModContainer {
    let all: Vec<usize> = (0..SLOTS).collect();
    ModContainer {
        slots: SLOTS,
        faces: std::array::from_fn(|_| all.clone()),
        inputs: INPUTS.collect(),
        outputs: OUTPUTS.collect(),
        menu: None,
    }
}

pub const BURN_TIME: &str = "BurnTime";
pub const SEETHING: &str = "Seething";
const MAX_HEAT: i32 = 10_000;
const INSERTION_THRESHOLD: i32 = 500;

/// Furnace burn times of the common fuels (`AbstractFurnaceBlockEntity.getFuel`).
fn fuel_ticks(id: &str) -> Option<i32> {
    Some(match id {
        "minecraft:coal" | "minecraft:charcoal" => 1600,
        "minecraft:coal_block" => 16000,
        "minecraft:blaze_rod" => 2400,
        "minecraft:dried_kelp_block" => 4001,
        "minecraft:stick" | "minecraft:bamboo" => 100,
        id if id.ends_with("_planks")
            || id.ends_with("_log")
            || id.ends_with("_wood")
            || id.ends_with("_stem") =>
        {
            300
        }
        _ => return None,
    })
}

/// The heat a basin at `pos` gets from below.
pub fn heat(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> Heat {
    let under = [pos[0], pos[1] - 1, pos[2]];
    let Some(data) = crate::kinetics::world::block_data(host, level, under) else {
        return Heat::None;
    };
    if get_i32(&data, BURN_TIME) <= 0 {
        return Heat::None;
    }
    if get_bool(&data, SEETHING) {
        Heat::Superheated
    } else {
        Heat::Heated
    }
}

/// Feeding a blaze burner by hand.
pub fn feed_burner(
    host: &mut dyn ServerHost,
    click: &mod_api::BlockClick<'_>,
) -> Option<InteractionResult> {
    let stack = click.stack?;
    let id = items::item_id(&*host, stack);
    let cake = id == "create:blaze_cake";
    let ticks = if cake { 1000 } else { fuel_ticks(&id)? };
    let player = host.players().acting_player()?;
    let level = player.level(&*host)?;
    let entity = host.block_entity(level, click.pos)?;
    let data = entity.data(&*host).unwrap_or_default();
    let burn = get_i32(&data, BURN_TIME);
    let seething = get_bool(&data, SEETHING);
    if !cake && (seething || burn > INSERTION_THRESHOLD) {
        return Some(InteractionResult::Pass);
    }
    let place = ItemPlace::PlayerHand {
        player: click.player,
        hand: click.hand,
    };
    let resource = ItemResource::of(stack);
    let _ = host.transaction(|host, tx| Ok::<_, ()>(place.extract(host, tx, &resource, 1)));
    let mut out = Compound::new();
    out.insert(BURN_TIME.into(), Tag::Int((burn + ticks).min(MAX_HEAT)));
    out.insert(SEETHING.into(), Tag::Byte(cake as i8));
    let _ = entity.merge_data(host, out);
    Some(InteractionResult::Success)
}

/// One tick of a burner: its fuel burns down.
pub fn tick_burner(nbt: &mut Compound) -> bool {
    let burn = get_i32(nbt, BURN_TIME);
    if burn <= 0 {
        return false;
    }
    nbt.insert(BURN_TIME.into(), Tag::Int(burn - 1));
    if burn == 1 {
        nbt.insert(SEETHING.into(), Tag::Byte(0));
    }
    true
}

/// Whether `recipe` can run on `slots` with `heat`; with `apply`, run it.
fn run(
    host: &dyn mod_api::Host,
    recipe: &Recipe,
    slots: &mut [Option<ItemStack>],
    heat: Heat,
    rng: &mut items::Rng,
) -> bool {
    if !recipe.fluids.is_empty()
        || !recipe.fluid_results.is_empty()
        || recipe.ingredients.is_empty()
    {
        return false;
    }
    if heat < recipe.heat {
        return false;
    }
    let tags = HostTags(host);
    let mut work: Vec<Option<ItemStack>> = slots.to_vec();
    for ingredient in &recipe.ingredients {
        let found = INPUTS.into_iter().find(|&i| {
            work[i]
                .as_ref()
                .is_some_and(|s| ingredient.test(&items::item_id(host, s), &tags))
        });
        let Some(i) = found else { return false };
        let s = work[i].as_mut().unwrap();
        if s.count() == 1 {
            work[i] = None;
        } else {
            let _ = s.set_count(s.count() - 1);
        }
    }
    let results: Vec<ItemStack> = items::roll(&recipe.results, rng)
        .into_iter()
        .filter_map(|(id, n)| items::stack_of(host, &id, n))
        .collect();
    for r in results {
        if items::insert(host, &mut work, OUTPUTS, r).is_some() {
            return false;
        }
    }
    slots.clone_from_slice(&work);
    true
}

/// Find a recipe of `kind` the basin at `pos` can run now; with `apply`, run it and store the
/// slots. True when one matched.
pub fn process(
    host: &mut dyn ServerHost,
    book: &Book,
    level: LevelRef,
    pos: [i32; 3],
    kind: &str,
    apply: bool,
    seed: u64,
) -> bool {
    let Some(mut slots) = depot::read_slots(&*host, level, pos, SLOTS) else {
        return false;
    };
    let h = heat(&*host, level, pos);
    let recipes = book.of(&*host, kind);
    let mut rng = items::Rng::new(seed);
    for recipe in recipes.iter() {
        let mut trial = slots.clone();
        if run(&*host, recipe, &mut trial, h, &mut rng) {
            if apply {
                slots = trial;
                depot::write_slots(host, level, pos, &slots);
            }
            return true;
        }
    }
    false
}

/// Items thrown into the basin go in (`BasinBlock.updateEntityAfterFallOn`); true when any did.
pub fn pull_items(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    slots: &mut [Option<ItemStack>],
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
    let mut any = false;
    for entity in entities {
        let Some(item) = host.item_entity(entity) else {
            continue;
        };
        let Some(stack) = item.stack(&*host) else {
            continue;
        };
        match items::insert(&*host, slots, INPUTS, stack) {
            None => {
                let _ = entity.discard(host);
                any = true;
            }
            Some(rest) => {
                let _ = item.set_stack(host, rest);
            }
        }
    }
    any
}

/// A click: the hand's stack goes in, an empty hand takes the outputs (or the inputs).
pub fn on_use(
    host: &mut dyn ServerHost,
    click: &mod_api::BlockClick<'_>,
) -> Option<InteractionResult> {
    let player = host.players().acting_player()?;
    let level = player.level(&*host)?;
    let mut slots = depot::read_slots(&*host, level, click.pos, SLOTS)?;
    if let Some(held) = click.stack.cloned() {
        let place = ItemPlace::PlayerHand {
            player: click.player,
            hand: click.hand,
        };
        let resource = ItemResource::of(&held);
        let mut copy = slots.clone();
        if items::insert(&*host, &mut copy, INPUTS, held.clone()).is_some() {
            return Some(InteractionResult::Pass);
        }
        let taken = host
            .transaction(|host, tx| Ok::<_, ()>(place.extract(host, tx, &resource, held.count())))
            .unwrap_or(0);
        if taken == held.count() {
            slots = copy;
        }
    } else {
        let mut any = false;
        for i in OUTPUTS {
            if let Some(s) = slots[i].take() {
                any = true;
                let _ = player.give_stack(host, s);
            }
        }
        if !any {
            for i in INPUTS {
                if let Some(s) = slots[i].take() {
                    let _ = player.give_stack(host, s);
                }
            }
        }
    }
    depot::write_slots(host, level, click.pos, &slots);
    Some(InteractionResult::Success)
}
