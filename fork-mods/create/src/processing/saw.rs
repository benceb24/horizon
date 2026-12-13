//! The mechanical saw facing up (`SawBlockEntity`): an item landing on a turning saw goes in
//! (`insertItem`), one item at a time (`bulkCutting` is off), is cut by Create's `create:cutting`
//! recipes (with the wood recipes Create makes at start, `tools/prepare.py`) (cycling through them when several
//! fit, `recipeIndex`) in `processing_time` times the stack's fifths, sped up by `|rpm| / 24`
//! (1 to 128), and its results leave the way the blade turns: into a depot, belt or drain there,
//! else thrown out. Sideways saws cut blocks (`tree_saw`).

use mod_api::{Compound, Host, ItemStack, LevelRef, ServerHost, Tag};

use super::items::{self, HostTags, Rng};
use super::recipes::{Book, Recipe};
use crate::kinetics::world::{bool_tag, f32_tag, get_bool, get_f32, get_i32};

pub const ITEMS: &str = "SawItems";
pub const REMAINING: &str = "RemainingTime";
pub const DURATION: &str = "RecipeDuration";
pub const APPLIED: &str = "AppliedRecipe";
pub const INDEX: &str = "RecipeIndex";

pub fn read(host: &dyn Host, nbt: &Compound) -> Vec<ItemStack> {
    match nbt.get(&ITEMS.into()) {
        Some(Tag::List(l)) => l
            .iter()
            .filter_map(|t| match t {
                Tag::Compound(c) => ItemStack::from_nbt(host, c),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn write(host: &dyn Host, nbt: &mut Compound, stacks: &[ItemStack]) {
    let list = stacks
        .iter()
        .filter_map(|s| s.to_nbt(host).map(Tag::Compound))
        .collect();
    nbt.insert(ITEMS.into(), Tag::List(list));
}

/// The cutting and stonecutting recipes for `stack` (`getRecipes`), in the book's order, those whose result the
/// saw's filter lets through (`outputMatchesFilter`).
fn recipes(host: &dyn Host, book: &Book, nbt: &Compound, stack: &ItemStack) -> Vec<Recipe> {
    let id = items::item_id(host, stack);
    let tags = HostTags(host);
    let filter = crate::logistics::filter::of_nbt(nbt);
    if let Some(step) = crate::processing::assembly::step_for(host, stack, "create:cutting") {
        return vec![step];
    }
    // `allowStonecuttingOnSaw` (on by default): vanilla's stonecutting recipes too.
    let cutting = book.of(host, "create:cutting");
    let stonecutting = book.of(host, "minecraft:stonecutting");
    cutting
        .iter()
        .chain(stonecutting.iter())
        .filter(|r| !r.manual_only() && r.ingredients.first().is_some_and(|i| i.test(&id, &tags)))
        .filter(|r| {
            filter.as_ref().is_none_or(|f| {
                r.results
                    .first()
                    .and_then(|o| items::stack_of(host, &o.item, o.count))
                    .is_some_and(|out| crate::logistics::filter::test(host, f, &out))
            })
        })
        .cloned()
        .collect()
}

/// `getItemMovementVec`: along x unless `axis_along_first`, flipped by the speed's sign.
fn movement(host: &dyn Host, level: LevelRef, pos: [i32; 3], speed: f32) -> [i32; 3] {
    let along_x = level
        .block_property(host, pos, "axis_along_first")
        .as_deref()
        != Some("true");
    let o = if speed < 0.0 { -1 } else { 1 };
    if along_x { [o, 0, 0] } else { [0, 0, -o] }
}

/// One tick of the saw at `pos`; true when its data changed.
pub fn tick(
    host: &mut dyn ServerHost,
    book: &Book,
    level: LevelRef,
    pos: [i32; 3],
    nbt: &mut Compound,
) -> bool {
    if level.block_property(&*host, pos, "facing").as_deref() != Some("up") {
        return false;
    }
    let speed = get_f32(nbt, crate::kinetics::world::SPEED);
    if speed == 0.0 {
        return false;
    }
    let mut stacks = read(&*host, nbt);
    let mut changed = false;
    if stacks.is_empty() && take_landed(host, level, pos, &mut stacks) {
        write(&*host, nbt, &stacks);
        nbt.insert(REMAINING.into(), f32_tag(-1.0));
        changed = true;
    }
    let mut remaining = if nbt.get(&REMAINING.into()).is_some() {
        get_f32(nbt, REMAINING)
    } else {
        -1.0
    };
    let applied = get_bool(nbt, APPLIED);
    if remaining == -1.0 {
        if let Some(first) = stacks.first().cloned()
            && !applied
        {
            start(&*host, book, nbt, &first);
            return true;
        }
        return changed;
    }
    remaining -= (speed.abs() / 24.0).clamp(1.0, 128.0);
    nbt.insert(REMAINING.into(), f32_tag(remaining));
    if remaining < 5.0 && !applied {
        if let Some(first) = stacks.first() {
            crate::fx::machines::saw_cut(host, level, pos, first);
        }
        let seed =
            level.game_time(&*host).unwrap_or(0) as u64 ^ ((pos[0] as u64) << 20) ^ pos[2] as u64;
        apply(&*host, book, nbt, &mut stacks, &mut Rng::new(seed));
        write(&*host, nbt, &stacks);
        nbt.insert(APPLIED.into(), bool_tag(true));
        nbt.insert(DURATION.into(), f32_tag(20.0));
        nbt.insert(REMAINING.into(), f32_tag(20.0));
        return true;
    }
    if remaining > 0.0 {
        if let Some(first) = stacks.first() {
            let duration = get_f32(nbt, DURATION);
            let m = movement(&*host, level, pos, speed);
            crate::fx::machines::sawing(host, level, pos, first, m, remaining, duration, applied);
        }
        return true;
    }
    nbt.insert(REMAINING.into(), f32_tag(0.0));
    let m = movement(&*host, level, pos, speed);
    let next = [pos[0] + m[0], pos[1] + m[1], pos[2] + m[2]];
    if crate::logistics::belt::accepts(&*host, level, next) {
        let mut left = Vec::new();
        for s in stacks {
            if let Some(rest) = crate::logistics::belt::insert_into(host, book, level, next, m, s) {
                left.push(rest);
            }
        }
        write(&*host, nbt, &left);
        if left.is_empty() {
            nbt.insert(REMAINING.into(), f32_tag(-1.0));
            nbt.insert(APPLIED.into(), bool_tag(false));
        }
        return true;
    }
    let out = [
        pos[0] as f64 + 0.5 + m[0] as f64 * 0.5,
        pos[1] as f64 + 1.0,
        pos[2] as f64 + 0.5 + m[2] as f64 * 0.5,
    ];
    for s in stacks {
        if let Ok(Some(e)) = level.spawn_item(host, out[0], out[1], out[2], s, 10) {
            let _ = e.set_velocity(host, [m[0] as f64 * 0.0625, 0.125, m[2] as f64 * 0.0625]);
        }
    }
    write(&*host, nbt, &[]);
    nbt.insert(REMAINING.into(), f32_tag(-1.0));
    nbt.insert(APPLIED.into(), bool_tag(false));
    true
}

/// `start`: the time the stack takes, or 10 ticks for one no recipe cuts.
fn start(host: &dyn Host, book: &Book, nbt: &mut Compound, inserted: &ItemStack) {
    let found = recipes(host, book, nbt, inserted);
    let mut time = 50.0;
    if found.is_empty() {
        nbt.insert(REMAINING.into(), f32_tag(10.0));
        nbt.insert(DURATION.into(), f32_tag(10.0));
        nbt.insert(APPLIED.into(), bool_tag(false));
        return;
    }
    let mut index = get_i32(nbt, INDEX) + 1;
    if index as usize >= found.len() {
        index = 0;
    }
    nbt.insert(INDEX.into(), Tag::Int(index));
    if found[index as usize].processing_time > 0 {
        time = found[index as usize].processing_time as f32;
    }
    let t = time * (inserted.count() / 5).max(1) as f32;
    nbt.insert(REMAINING.into(), f32_tag(t));
    nbt.insert(DURATION.into(), f32_tag(t));
    nbt.insert(APPLIED.into(), bool_tag(false));
}

/// `applyRecipe`: every item of the stack rolled, the results merged.
fn apply(host: &dyn Host, book: &Book, nbt: &Compound, stacks: &mut Vec<ItemStack>, rng: &mut Rng) {
    let Some(input) = stacks.first().cloned() else {
        return;
    };
    let found = recipes(host, book, nbt, &input);
    if found.is_empty() {
        return;
    }
    let index = (get_i32(nbt, INDEX).max(0) as usize).min(found.len() - 1);
    let recipe = &found[index];
    stacks.clear();
    for _ in 0..input.count() {
        for (id, n) in items::roll(&recipe.results, rng) {
            let Some(s) = items::stack_of(host, &id, n) else {
                continue;
            };
            match stacks
                .iter_mut()
                .find(|o| o.is_stackable_with(&s) && o.count() < 64)
            {
                Some(o) => {
                    let room = 64 - o.count();
                    let add = room.min(s.count());
                    let _ = o.set_count(o.count() + add);
                    if add < s.count() {
                        let mut r = s.clone();
                        let _ = r.set_count(s.count() - add);
                        stacks.push(r);
                    }
                }
                None => stacks.push(s),
            }
        }
    }
}

/// `SawBlock.updateEntityAfterFallOn`: an item on the turning saw goes in.
fn take_landed(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    stacks: &mut Vec<ItemStack>,
) -> bool {
    let lo = [pos[0] as f64, pos[1] as f64, pos[2] as f64];
    let hi = [
        pos[0] as f64 + 1.0,
        pos[1] as f64 + 1.25,
        pos[2] as f64 + 1.0,
    ];
    let Some(entities) = level.entities_in(&*host, lo, hi) else {
        return false;
    };
    for entity in entities {
        let Some(item) = host.item_entity(entity) else {
            continue;
        };
        // `updateEntityAfterFallOn`: as it lands, not while thrown out.
        if entity.on_ground(&*host) != Some(true) {
            continue;
        }
        let Some(stack) = item.stack(&*host) else {
            continue;
        };
        // `withSlotLimit(!bulkCutting)`: one item at a time, the rest stays where it lies.
        if stack.count() > 1 {
            let mut one = stack.clone();
            let _ = one.set_count(1);
            let mut rest = stack;
            let _ = rest.set_count(rest.count() - 1);
            let _ = item.set_stack(host, rest);
            stacks.push(one);
        } else {
            stacks.push(stack);
            let _ = entity.discard(host);
        }
        return true;
    }
    false
}
