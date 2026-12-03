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
    HostTransaction, InteractionResult, ItemPlace, ItemResource, ItemStack, LevelRef,
    ModContainer, ServerHost,
};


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

/// The heat a basin at `pos` gets from the blaze burner below (`HeatCondition.testBlazeBurner`:
/// heated from fading up, superheated when seething).
pub fn heat(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> Heat {
    let under = [pos[0], pos[1] - 1, pos[2]];
    if level.block(host, under).map(|b| b.id(host)).as_deref() != Some("create:blaze_burner") {
        return Heat::None;
    }
    let heat = level
        .block_property(host, under, "blaze")
        .map(|b| super::burner::HeatLevel::parse(&b))
        .unwrap_or(super::burner::HeatLevel::None);
    use super::burner::HeatLevel as H;
    match heat {
        H::Seething => Heat::Superheated,
        H::Fading | H::Kindled => Heat::Heated,
        H::None | H::Smouldering => Heat::None,
    }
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
    matching(host, book, level, pos, kind, apply, seed).is_some()
}

/// The first `kind` recipe the basin at `pos` can run (`getMatchingRecipes`), by its
/// `processing_time`; with `apply`, run it (`BasinRecipe.apply`).
pub fn matching(
    host: &mut dyn ServerHost,
    book: &Book,
    level: LevelRef,
    pos: [i32; 3],
    kind: &str,
    apply: bool,
    seed: u64,
) -> Option<u32> {
    let mut slots = depot::read_slots(&*host, level, pos, SLOTS)?;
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
            return Some(recipe.processing_time);
        }
    }
    None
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
        // `updateEntityAfterFallOn`: an item goes in when it lands, not while it falls.
        if entity.on_ground(&*host) != Some(true) {
            continue;
        }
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
