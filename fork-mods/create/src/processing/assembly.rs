//! `create:sequenced_assembly` (`SequencedAssemblyRecipe`): an item goes through a sequence of
//! deploying, pressing, filling and cutting steps, `loops` times over, as its transitional item
//! (an incomplete precision mechanism) carrying `create:sequenced_assembly` (`{id, step,
//! progress}`), and comes out as one of the weighted results.
//!
//! Each machine asks [`step_for`] with the item and its own recipe type: the answer is the
//! sequence's next step as a recipe of that type whose result is the advanced item (or the final
//! result), written as `item|recipe|step|progress` for [`super::items::stack_of`].

use std::sync::{Arc, Mutex};

use mod_api::serde_json::Value;
use mod_api::{Compound, Host, ItemStack, Tag};

use super::items::{self, HostTags};
use super::recipes::{self, Ingredient, Output, Recipe};

/// The data component on a transitional item.
pub const COMPONENT: &str = "create:sequenced_assembly";

#[derive(Clone, Debug)]
pub struct Sequenced {
    pub id: String,
    pub ingredient: Ingredient,
    pub transitional: String,
    pub loops: u32,
    pub results: Vec<Output>,
    pub sequence: Vec<Recipe>,
}

pub(crate) fn parse(id: &str, json: &Value) -> Option<Sequenced> {
    // The ingredient parses as a one-ingredient recipe would.
    let one = mod_api::serde_json::json!({"type": "x", "ingredients": [json.get("ingredient")?]});
    let ingredient = recipes::parse(id, &one)?.ingredients.into_iter().next()?;
    let transitional = json.get("transitional_item")?.get("id")?.as_str()?.to_owned();
    let loops = json.get("loops").and_then(Value::as_u64).unwrap_or(1).max(1) as u32;
    let results = recipes::parse(id, &mod_api::serde_json::json!({"type": "x", "ingredients": [], "results": json.get("results")?}))?.results;
    let mut sequence = Vec::new();
    for (i, step) in json.get("sequence")?.as_array()?.iter().enumerate() {
        sequence.push(recipes::parse(&format!("{id}#{i}"), step)?);
    }
    if sequence.is_empty() {
        return None;
    }
    Some(Sequenced { id: id.to_owned(), ingredient, transitional, loops, results, sequence })
}

static PARSED: Mutex<Option<(usize, Arc<Vec<Sequenced>>)>> = Mutex::new(None);

pub fn all(host: &dyn Host) -> Arc<Vec<Sequenced>> {
    let raw = host.recipes_of_type("create:sequenced_assembly");
    let stamp = raw.as_ptr() as usize ^ raw.len();
    let mut cache = PARSED.lock().unwrap();
    if let Some((s, p)) = cache.as_ref()
        && *s == stamp
    {
        return Arc::clone(p);
    }
    let parsed: Arc<Vec<Sequenced>> = Arc::new(raw.iter().filter_map(|r| parse(&r.id, &r.json)).collect());
    *cache = Some((stamp, Arc::clone(&parsed)));
    parsed
}

/// The `create:sequenced_assembly` component of a stack: its recipe id and step.
pub fn state(host: &dyn Host, stack: &ItemStack) -> Option<(String, u32)> {
    let nbt = stack.to_nbt(host)?;
    let Some(Tag::Compound(comps)) = nbt.get(&"components".into()) else {
        return None;
    };
    let Some(Tag::Compound(c)) = comps.get(&COMPONENT.into()) else {
        return None;
    };
    let id = match c.get(&"id".into()) {
        Some(Tag::String(s)) => s.to_string_lossy().to_string(),
        _ => return None,
    };
    let step = match c.get(&"step".into()) {
        Some(Tag::Int(s)) => *s as u32,
        _ => 0,
    };
    Some((id, step))
}

impl Sequenced {
    /// `appliesTo`.
    fn applies_to(&self, host: &dyn Host, stack: &ItemStack) -> bool {
        let id = items::item_id(host, stack);
        match state(host, stack) {
            Some((recipe, _)) => id == self.transitional && recipe == self.id,
            None => self.ingredient.test(&id, &HostTags(host)),
        }
    }

    /// `advance`: the next transitional item, or the rolled result after the last step.
    fn advance(&self, step: u32, rng: &mut items::Rng) -> String {
        let len = self.sequence.len() as u32;
        if (step + 1) / len >= self.loops {
            // `rollResult`: weighted by chance.
            let total: f32 = self.results.iter().map(|r| r.chance).sum();
            let mut n = rng.next_f32() * total;
            for r in &self.results {
                n -= r.chance;
                if n < 0.0 {
                    return r.item.clone();
                }
            }
            return self.results.first().map(|r| r.item.clone()).unwrap_or_default();
        }
        let progress = (step + 1) as f32 / (len * self.loops) as f32;
        format!("{}|{}|{}|{}", self.transitional, self.id, step + 1, progress)
    }
}

static ROLLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// `SequencedAssemblyRecipe.getRecipe(level, item, type)`: the sequence's next step for `stack`
/// when it is a recipe of `kind`, its result the advanced item.
pub fn step_for(host: &dyn Host, stack: &ItemStack, kind: &str) -> Option<Recipe> {
    for seq in all(host).iter() {
        if !seq.applies_to(host, stack) {
            continue;
        }
        let step = state(host, stack).map_or(0, |(_, s)| s);
        let next = &seq.sequence[(step as usize) % seq.sequence.len()];
        if next.kind != kind {
            continue;
        }
        let mut recipe = next.clone();
        // `initFromSequencedAssembly`: the first ingredient is the transitional item (or, first,
        // the sequence's ingredient): what `appliesTo` checked.
        if let Some(first) = recipe.ingredients.first_mut() {
            *first = Ingredient::Item(items::item_id(host, stack));
        }
        let mut rng = items::Rng::new(ROLLS.fetch_add(0x9E37, std::sync::atomic::Ordering::Relaxed));
        recipe.results = vec![Output { item: seq.advance(step, &mut rng), count: 1, chance: 1.0 }];
        recipe.id = seq.id.clone();
        return Some(recipe);
    }
    None
}

/// The stack an encoded `item|recipe|step|progress` result names.
pub fn decode(host: &dyn Host, encoded: &str, count: u32) -> Option<ItemStack> {
    let mut parts = encoded.split('|');
    let item = parts.next()?;
    let recipe = parts.next()?;
    let step: i32 = parts.next()?.parse().ok()?;
    let progress: f32 = parts.next()?.parse().ok()?;
    let stack = ItemStack::new(host.item_key(&items::ident(item)?)?, count)?;
    let mut nbt = stack.to_nbt(host)?;
    let mut comps = match nbt.get(&"components".into()) {
        Some(Tag::Compound(c)) => c.clone(),
        _ => Compound::new(),
    };
    let mut c = Compound::new();
    c.insert("id".into(), Tag::String(recipe.into()));
    c.insert("step".into(), Tag::Int(step));
    c.insert("progress".into(), crate::kinetics::world::f32_tag(progress));
    comps.insert(COMPONENT.into(), Tag::Compound(c));
    nbt.insert("components".into(), Tag::Compound(comps));
    ItemStack::from_nbt(host, &nbt)
}

/// The deployer's step: a deploying step whose held ingredient `held` matches.
pub fn deploying_step(host: &dyn Host, stack: &ItemStack, held: &ItemStack) -> Option<Recipe> {
    let r = step_for(host, stack, "create:deploying")?;
    let hand = items::item_id(host, held);
    r.ingredients.get(1).is_some_and(|i| i.test(&hand, &HostTags(host))).then_some(r)
}
