//! Crafting in the request screen: `CraftableBigItemStack` and the screen's recipe maths
//! (`requestCraftable`, `updateCraftableAmounts`, `maxCraftable`, `removeLeastEssentialItemStack`,
//! `resolveIngredientAmounts`), and the crafting list `sendIt` builds with
//! `FactoryPanelScreen.convertRecipeToPackageOrderContext`.
//!
//! Create adds a recipe from a recipe viewer (`StockKeeperTransferHandler`). The engine's recipe
//! panel isn't shown beside mod screens, so the screen offers the crafting recipes whose result
//! matches a search that finds nothing in stock instead (`offers`); a click on one does what the transfer handler does.
//!
//! Recipes are read from the client's crafting recipes (shaped and shapeless only); ingredients
//! are tested by item id and tag.

use mod_api::serde_json::Value;
use mod_api::{Host, ItemStack};

use crate::packages::boxes::summary::{Big, same};
use crate::processing::items::HostTags;
use crate::processing::recipes::{self, Ingredient};

/// `CraftableBigItemStack`: the result and how many are being crafted, with its recipe.
#[derive(Clone, Debug)]
pub struct Craftable {
    pub stack: ItemStack,
    pub count: i32,
    pub recipe: String,
    /// `getOutputCount`.
    pub output: i32,
    /// The recipe's grid width and height, and its ingredients in order (`getIngredients`;
    /// None for an empty cell of a shaped recipe).
    pub w: usize,
    pub h: usize,
    pub cells: Vec<Option<Ingredient>>,
}

/// A crafting recipe's result: its item and count.
fn result_of(json: &Value) -> Option<(String, i32)> {
    let r = json.get("result")?;
    let id = r.get("id").or_else(|| r.get("item")).and_then(Value::as_str)?.to_owned();
    let count = r.get("count").and_then(Value::as_i64).unwrap_or(1) as i32;
    Some((id, count))
}

fn stack_of(host: &dyn Host, id: &str) -> Option<ItemStack> {
    let mut nbt = mod_api::Compound::new();
    nbt.insert("id".into(), mod_api::Tag::String(id.into()));
    nbt.insert("count".into(), mod_api::Tag::Int(1));
    ItemStack::from_nbt(host, &nbt)
}

/// The crafting recipes whose result `matches`, at most `limit`, in recipe order.
pub fn recipes_for(host: &dyn Host, matches: &dyn Fn(&ItemStack) -> bool, limit: usize) -> Vec<Craftable> {
    let mut out = Vec::new();
    for r in host.recipes_of_type("minecraft:crafting").iter() {
        if out.len() >= limit {
            break;
        }
        let Some((result, output)) = result_of(&r.json) else { continue };
        let Some(stack) = stack_of(host, &result) else { continue };
        if !matches(&stack) {
            continue;
        }
        let kind = r.json.get("type").and_then(Value::as_str).unwrap_or("");
        let (w, h, cells): (usize, usize, Vec<Option<Ingredient>>) = match kind {
            "minecraft:crafting_shaped" => match crate::processing::crafter::pattern(&r.json) {
                Some(p) => p,
                None => continue,
            },
            "minecraft:crafting_shapeless" => {
                let Some(parsed) = recipes::parse(&r.id, &r.json) else { continue };
                let n = parsed.ingredients.len();
                (n.min(3), (n / 3 + 1).min(3), parsed.ingredients.into_iter().map(Some).collect())
            }
            _ => continue,
        };
        // `transferRecipeOnClient`: more than nine ingredients can't be ordered.
        if cells.len() > 9 || output <= 0 {
            continue;
        }
        out.push(Craftable { stack, count: 0, recipe: r.id.clone(), output, w, h, cells });
    }
    out
}

/// One `BigItemStack` of `maxCraftable`'s lists; entries shared between ingredients (Create
/// reuses the same object) are the same index into the pool.
struct Pool {
    stacks: Vec<Big>,
}

/// `maxCraftable`: how many results the stock allows, and for each ingredient the stacks that
/// would be used (`resolveIngredientAmounts`).
fn max_craftable(
    host: &dyn Host,
    c: &Craftable,
    summary: &[Big],
    modifier: &dyn Fn(&ItemStack) -> i32,
    new_type_limit: i32,
    ordered: &dyn Fn(&ItemStack) -> bool,
) -> (i32, Vec<Vec<Big>>) {
    let tags = HostTags(host);
    let mut pool = Pool { stacks: Vec::new() };
    let mut valid_by: Vec<Vec<usize>> = Vec::new();
    let count_in = |s: &ItemStack| summary.iter().filter(|b| same(&b.stack, s)).map(|b| b.count).sum::<i32>();
    for ing in c.cells.iter().flatten() {
        let mut valid: Vec<usize> = Vec::new();
        for entry in summary {
            if !ing.test(&entry.stack.item().id(host), &tags) {
                continue;
            }
            if let Some(i) = pool.stacks.iter().position(|b| same(&b.stack, &entry.stack)) {
                valid.push(i);
                continue;
            }
            let n = count_in(&entry.stack).saturating_add(modifier(&entry.stack));
            if n > 0 {
                pool.stacks.push(Big { stack: entry.stack.clone(), count: n });
                valid.push(pool.stacks.len() - 1);
            }
        }
        if valid.is_empty() {
            return (0, Vec::new());
        }
        valid.sort_by(|a, b| count_in(&pool.stacks[*b].stack).cmp(&count_in(&pool.stacks[*a].stack)));
        valid_by.push(valid);
    }
    if new_type_limit != -1 {
        let mut distinct: Vec<usize> = valid_by.iter().flatten().copied().filter(|i| !ordered(&pool.stacks[*i].stack)).collect();
        distinct.sort_unstable();
        distinct.dedup();
        let to_remove = distinct.len() as i32 - new_type_limit;
        for _ in 0..to_remove.max(0) {
            remove_least_essential(&mut valid_by, &pool, ordered);
        }
    }
    // `resolveIngredientAmounts`: one at a time, round robin over the ingredients.
    let mut resolved: Vec<Vec<(usize, i32)>> = vec![Vec::new(); valid_by.len()];
    loop {
        let mut taken = false;
        for (i, list) in valid_by.iter().enumerate() {
            if let Some(&k) = list.iter().find(|k| pool.stacks[**k].count != 0) {
                pool.stacks[k].count -= 1;
                taken = true;
                match resolved[i].iter_mut().find(|(r, _)| *r == k) {
                    Some(r) => r.1 += 1,
                    None => resolved[i].push((k, 1)),
                }
            }
        }
        if !taken {
            break;
        }
    }
    let lists: Vec<Vec<Big>> = resolved
        .into_iter()
        .map(|l| l.into_iter().map(|(k, n)| Big { stack: pool.stacks[k].stack.clone(), count: n }).collect())
        .collect();
    let min = lists.iter().map(|l| l.iter().map(|b| b.count).sum::<i32>()).min().unwrap_or(0);
    if min == 0 {
        return (0, Vec::new());
    }
    (min.saturating_mul(c.output), lists)
}

/// `removeLeastEssentialItemStack` (its `most` is never raised: the last list holding an
/// unordered stack is picked).
fn remove_least_essential(valid_by: &mut [Vec<usize>], pool: &Pool, ordered: &dyn Fn(&ItemStack) -> bool) {
    let mut longest: Option<usize> = None;
    for (i, list) in valid_by.iter().enumerate() {
        let count = list.iter().filter(|k| !ordered(&pool.stacks[**k].stack)).count();
        if longest.is_none() || count > 0 {
            longest = Some(i);
        }
    }
    let Some(li) = longest else { return };
    let Some(&chosen) = valid_by[li].iter().rev().find(|k| !ordered(&pool.stacks[**k].stack)) else { return };
    for list in valid_by.iter_mut() {
        list.retain(|k| *k != chosen);
    }
}

fn order_index(orders: &[Big], s: &ItemStack) -> Option<usize> {
    orders.iter().position(|o| same(&o.stack, s))
}

/// `requestCraftable`.
pub fn request(host: &dyn Host, c: &mut Craftable, mut diff: i32, stock: &[Big], orders: &mut Vec<Big>) {
    let take_away = diff < 0;
    if take_away {
        diff = diff.max(-c.count);
    }
    if diff == 0 {
        return;
    }
    let ordered_now = orders.clone();
    let ordered = |s: &ItemStack| order_index(&ordered_now, s).is_some();
    let result = if take_away {
        max_craftable(host, c, &ordered_now, &|_| 0, -1, &ordered)
    } else {
        let modifier = |s: &ItemStack| order_index(&ordered_now, s).map_or(0, |i| -ordered_now[i].count);
        max_craftable(host, c, stock, &modifier, 9 - ordered_now.len() as i32, &ordered)
    };
    let adjust = ((diff.abs() + c.output - 1) / c.output) * c.output;
    let max = adjust.min(result.0);
    if max == 0 {
        return;
    }
    c.count += if take_away { -max } else { max };
    for list in &result.1 {
        let mut remaining = max / c.output;
        for entry in list {
            if remaining <= 0 {
                break;
            }
            let transfer = remaining.min(entry.count);
            match order_index(orders, &entry.stack) {
                Some(i) if take_away => {
                    orders[i].count -= transfer;
                    if orders[i].count == 0 {
                        orders.remove(i);
                    }
                }
                None if take_away => {}
                Some(i) => orders[i].count += transfer,
                None => {
                    let mut one = entry.stack.clone();
                    let _ = one.set_count(1);
                    orders.push(Big { stack: one, count: transfer });
                }
            }
            remaining -= entry.count;
        }
    }
}

/// `updateCraftableAmounts`: each recipe's count trimmed to what the order holds; true
/// (`canRequestCraftingPackage`) when the recipes use up the order exactly.
pub fn update_amounts(host: &dyn Host, recipes: &mut [Craftable], orders: &[Big]) -> bool {
    let mut used: Vec<Big> = Vec::new();
    let ordered = |s: &ItemStack| order_index(orders, s).is_some();
    for c in recipes.iter_mut() {
        let used_now = used.clone();
        let modifier = move |s: &ItemStack| -order_index(&used_now, s).map_or(0, |i| used_now[i].count);
        let (max, lists) = max_craftable(host, c, orders, &modifier, -1, &ordered);
        c.count = c.count.min(max);
        for list in &lists {
            let mut remaining = c.count / c.output;
            for entry in list {
                if remaining <= 0 {
                    break;
                }
                let n = remaining.min(entry.count);
                match order_index(&used, &entry.stack) {
                    Some(i) => used[i].count += n,
                    None => used.push(Big { stack: entry.stack.clone(), count: n }),
                }
                remaining -= entry.count;
            }
        }
    }
    orders.iter().all(|o| order_index(&used, &o.stack).map_or(0, |i| used[i].count) == o.count)
}

/// How many results the stock allows for a fresh recipe (the transfer handler's "not in stock").
pub fn in_stock(host: &dyn Host, c: &Craftable, stock: &[Big]) -> bool {
    max_craftable(host, c, stock, &|_| 0, -1, &|_| false).0 > 0
}

/// `convertRecipeToPackageOrderContext(recipe, inputs, respectAmounts = true)`: the nine grid
/// slots (None for empty), taking each ingredient from a copy of `inputs`.
fn pattern_of(host: &dyn Host, c: &Craftable, inputs: &[Big]) -> Vec<Option<Big>> {
    let tags = HostTags(host);
    let mut inputs = inputs.to_vec();
    let mut grid: Vec<Option<Big>> = Vec::new();
    if c.h == 1 {
        grid.extend([None, None, None]);
    }
    if c.w == 1 {
        grid.push(None);
    }
    for (i, cell) in c.cells.iter().enumerate() {
        let mut slot = None;
        if let Some(ing) = cell {
            for b in inputs.iter_mut() {
                if b.count > 0 && ing.test(&b.stack.item().id(host), &tags) {
                    let mut one = b.stack.clone();
                    let _ = one.set_count(1);
                    slot = Some(Big { stack: one, count: 1 });
                    b.count -= 1;
                    break;
                }
            }
        }
        grid.push(slot);
        if c.w < 3 && (i + 1) % c.w.max(1) == 0 {
            for _ in 0..3 - c.w {
                if grid.len() < 9 {
                    grid.push(None);
                }
            }
        }
    }
    grid
}

/// `sendIt`'s crafting list: for each recipe, patterns and how many times each is crafted.
pub fn crafts(host: &dyn Host, recipes: &[Craftable], orders: &[Big]) -> Vec<(Vec<Option<Big>>, i32)> {
    let mut list = Vec::new();
    for c in recipes {
        let target = c.count / c.output;
        let mut crafted = 0;
        let mut mutable: Vec<Big> = orders.to_vec();
        while crafted < target {
            let pattern = pattern_of(host, c, &mutable);
            let max = target - crafted;
            let mut available = 0;
            let mut exhausted = false;
            'outer: while available < max && !exhausted {
                let previous = mutable.clone();
                exhausted = true;
                for p in pattern.iter().flatten() {
                    match mutable.iter_mut().find(|o| same(&o.stack, &p.stack) && o.count != 0) {
                        Some(o) => {
                            o.count -= 1;
                            exhausted = false;
                        }
                        None => {
                            mutable = previous;
                            break 'outer;
                        }
                    }
                }
                available += 1;
            }
            if available == 0 {
                break;
            }
            list.push((pattern, available));
            crafted += available;
        }
    }
    list
}
