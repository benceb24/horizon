//! The basin (`BasinBlockEntity`) and the blaze burner under it (`BlazeBurnerBlockEntity`).
//!
//! The basin has nine input and nine output slots. A mixer or a press two blocks above runs a
//! recipe of its type (`create:mixing`, `create:compacting`) when the inputs hold every ingredient,
//! the burner below gives the heat it needs (`HeatCondition`) and the results fit the outputs
//! (`BasinRecipe.apply`), fluids included: two input tanks pipes fill and two output tanks they
//! drain, a bucket each, no two holding the same fluid (`SmartFluidTankBehaviour`, enforcing
//! variety).
//!
//! A blaze burner is kindled while it burns fuel given by hand (`tryUpdateFuel`: up to 10000
//! ticks, topped up below 500) and seething while it burns a blaze cake.

use mod_api::{
    HostTransaction, InteractionResult, ItemPlace, ItemResource, ItemStack, LevelRef, ModContainer,
    ServerHost,
};

use super::depot;
use super::items::{self, HostTags};
use super::recipes::{Book, Heat, Recipe};

pub const SLOTS: usize = 18;
/// The basin's tanks in its handler's order (`CombinedTankWrapper(output, input)`).
pub const TANKS: usize = 4;
pub const FLUID_OUTPUTS: std::ops::Range<usize> = 0..2;
pub const FLUID_INPUTS: std::ops::Range<usize> = 2..4;
pub const FLUIDS: &str = "Fluids";

/// The basin's `FLUIDS` handler.
pub fn fluid_handler(level: LevelRef, pos: [i32; 3]) -> crate::fluids::tanks::NbtTanks {
    use crate::fluids::tanks::{Access, NbtTanks};
    let out = Access {
        fill: false,
        drain: true,
    };
    NbtTanks {
        level,
        at: pos,
        key: FLUIDS,
        capacities: vec![1000; TANKS],
        access: vec![
            out,
            out,
            crate::fluids::tanks::BOTH,
            crate::fluids::tanks::BOTH,
        ],
        creative: false,
    }
}

/// Puts `stack` in one of `tanks[range]`: the one holding it, else an empty one if no other
/// holds it (`enforceVariety`). What didn't fit.
pub fn fill_tanks(
    tanks: &mut [Option<mod_api::FluidStack>],
    range: std::ops::Range<usize>,
    stack: mod_api::FluidStack,
) -> u32 {
    use crate::fluids::same;
    let target = range
        .clone()
        .find(|&i| tanks[i].as_ref().is_some_and(|t| same(t, &stack)))
        .or_else(|| range.clone().find(|&i| tanks[i].is_none()));
    let Some(i) = target else {
        return stack.amount;
    };
    let have = tanks[i].as_ref().map_or(0, |t| t.amount);
    let went = stack.amount.min(1000 - have);
    if went > 0 {
        tanks[i] = Some(stack.with_amount(have + went));
    }
    stack.amount - went
}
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
    fluids: &mut [Option<mod_api::FluidStack>],
    heat: Heat,
    rng: &mut items::Rng,
) -> bool {
    if recipe.ingredients.is_empty() && recipe.fluids.is_empty() {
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
    let mut tanks: Vec<Option<mod_api::FluidStack>> = fluids.to_vec();
    for need in &recipe.fluids {
        let found = FLUID_INPUTS.into_iter().find(|&i| {
            tanks[i].as_ref().is_some_and(|t| {
                t.amount >= need.amount && crate::fluids::spout::fluid_matches(host, need, t)
            })
        });
        let Some(i) = found else { return false };
        let t = tanks[i].as_ref().unwrap();
        let left = t.amount - need.amount;
        tanks[i] = (left > 0).then(|| t.with_amount(left));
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
    for out in &recipe.fluid_results {
        let Some(stack) = crate::fluids::stack_of(host, &out.fluid, out.amount) else {
            return false;
        };
        if fill_tanks(&mut tanks, FLUID_OUTPUTS, stack) > 0 {
            return false;
        }
    }
    slots.clone_from_slice(&work);
    fluids.clone_from_slice(&tanks);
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
    let slots = depot::read_slots(&*host, level, pos, SLOTS)?;
    let fluids = crate::fluids::tanks::read(&*host, level, pos, FLUIDS, TANKS);
    let h = heat(&*host, level, pos);
    // The basin's recipe filter (`BasinValueBox`, `forRecipes`): its change counts as a change of
    // contents (`withCallback(contentsChanged = true)`).
    let filter = crate::logistics::filter::of(&*host, level, pos);
    // A check is a function of the basin's contents, its heat and the recipes in force: one that
    // found nothing finds nothing again until one of them changes (Create checks again only on
    // a change too, `BasinOperatingBlockEntity.basinChecker`).
    let key = (kind.to_owned(), level.dimension_id().to_owned(), pos);
    let fingerprint = {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        format!("{slots:?}{fluids:?}{h:?}{filter:?}").hash(&mut hasher);
        (crate::processing::recipes::data_load(), hasher.finish())
    };
    if !apply && FOUND_NOTHING.lock().unwrap().get(&key) == Some(&fingerprint) {
        return None;
    }
    let recipes = candidates(&*host, book, kind);
    let mut rng = items::Rng::new(seed);
    for recipe in recipes.iter() {
        if let Some(f) = &filter
            && !filter_passes(host, f, recipe)
        {
            continue;
        }
        let mut trial = slots.clone();
        let mut trial_fluids = fluids.clone();
        if run(&*host, recipe, &mut trial, &mut trial_fluids, h, &mut rng) {
            if apply {
                depot::write_slots(host, level, pos, &trial);
                if trial_fluids != fluids {
                    crate::fluids::tanks::write(host, level, pos, FLUIDS, &trial_fluids);
                }
            }
            FOUND_NOTHING.lock().unwrap().remove(&key);
            return Some(recipe.processing_time);
        }
    }
    if !apply {
        FOUND_NOTHING.lock().unwrap().insert(key, fingerprint);
    }
    None
}

/// `BasinRecipe.match`'s filter test: the recipe's result item (`getResultItem`: its first
/// result, or nothing), or its first fluid result when it rolls no items.
fn filter_passes(host: &mut dyn ServerHost, filter: &mod_api::Compound, recipe: &Recipe) -> bool {
    if recipe.results.is_empty()
        && let Some(out) = recipe.fluid_results.first()
    {
        return crate::fluids::stack_of(&*host, &out.fluid, out.amount)
            .is_some_and(|f| crate::logistics::filter::test_fluid(host, filter, &f));
    }
    recipe
        .results
        .first()
        .and_then(|o| items::stack_of(&*host, &o.item, o.count))
        .is_some_and(|s| crate::logistics::filter::test(&*host, filter, &s))
}

/// The last check of each basin that found no recipe: kind, dimension and position, with the
/// data load and contents it saw.
type Checked = std::collections::HashMap<(String, String, [i32; 3]), (u64, u64)>;
static FOUND_NOTHING: std::sync::LazyLock<std::sync::Mutex<Checked>> =
    std::sync::LazyLock::new(Default::default);

/// [`candidates`] of each kind for the current data load.
type Candidates = std::collections::HashMap<String, (u64, std::sync::Arc<Vec<Recipe>>)>;
static CANDIDATES: std::sync::LazyLock<std::sync::Mutex<Candidates>> =
    std::sync::LazyLock::new(Default::default);

/// The recipes a mixer (`create:mixing`) or a press (`create:compacting`) runs in a basin
/// (`matchStaticFilters`): its own type's, and crafting recipes: shapeless ones of more than one
/// ingredient that don't compress for the mixer, the ones of 4 or 9 of one ingredient for the
/// press. Most item ingredients first (`getMatchingRecipes`).
pub fn candidates(
    host: &dyn mod_api::Host,
    book: &Book,
    kind: &str,
) -> std::sync::Arc<Vec<Recipe>> {
    let load = crate::processing::recipes::data_load();
    if let Some((l, cached)) = CANDIDATES.lock().unwrap().get(kind)
        && *l == load
    {
        return std::sync::Arc::clone(cached);
    }
    let out = std::sync::Arc::new(collect_candidates(host, book, kind));
    if !out.is_empty() {
        CANDIDATES
            .lock()
            .unwrap()
            .insert(kind.to_owned(), (load, std::sync::Arc::clone(&out)));
    }
    out
}

fn collect_candidates(host: &dyn mod_api::Host, book: &Book, kind: &str) -> Vec<Recipe> {
    let mut out: Vec<Recipe> = book.of(host, kind).iter().cloned().collect();
    for r in book.of(host, "minecraft:crafting").iter() {
        if r.manual_only() {
            continue;
        }
        let take = match kind {
            "create:mixing" => {
                r.kind == "minecraft:crafting_shapeless"
                    && r.ingredients.len() > 1
                    && !r.can_compress()
            }
            "create:compacting" => r.can_compress(),
            _ => false,
        };
        if take {
            out.push(r.clone());
        }
    }
    out.sort_by_key(|r| std::cmp::Reverse(r.ingredients.len()));
    out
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
