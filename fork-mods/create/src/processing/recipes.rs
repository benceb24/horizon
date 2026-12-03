//! Create's processing recipes (`ProcessingRecipe`), read from the JSON the game keeps for the
//! types `crate::recipes` registered, and matched in the mod.
//!
//! The files are Create's 1.21.1 shape carried to 26.3: item ingredients `{"item": id}` or
//! `{"tag": name}` (or a list of them, any of which matches), fluid ingredients
//! `{"type": "neoforge:single", "fluid": id, "amount": mb}` (or `neoforge:components` with `fluids` and a
//! potion's `minecraft:potion_contents`), results
//! `{"id": item, "count": n, "chance": p}` or fluid results `{"id": fluid, "amount": mb}`,
//! `processing_time` in ticks and `heat_requirement`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use mod_api::serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
pub enum Ingredient {
    Item(String),
    Tag(String),
    Any(Vec<Ingredient>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct FluidIngredient {
    /// A fluid id or `#tag`.
    pub fluid: String,
    pub amount: u32,
    /// The potion a `neoforge:components` ingredient asks for (its `minecraft:potion_contents`):
    /// Create's potion fluid upgrades (`filling/glowstone`...).
    pub potion: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Output {
    pub item: String,
    pub count: u32,
    pub chance: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Heat {
    None,
    Heated,
    Superheated,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Recipe {
    pub id: String,
    /// The file's `type`: `create:mixing`, `minecraft:crafting_shapeless`...
    pub kind: String,
    pub ingredients: Vec<Ingredient>,
    pub fluids: Vec<FluidIngredient>,
    pub results: Vec<Output>,
    pub fluid_results: Vec<FluidIngredient>,
    pub processing_time: u32,
    pub heat: Heat,
    /// `ItemApplicationRecipe.shouldKeepHeldItem` (`keep_held_item`).
    pub keep_held: bool,
}

fn ingredient(v: &Value) -> Option<Ingredient> {
    match v {
        Value::String(s) => Some(match s.strip_prefix('#') {
            Some(tag) => Ingredient::Tag(tag.to_owned()),
            None => Ingredient::Item(s.clone()),
        }),
        Value::Array(list) => Some(Ingredient::Any(
            list.iter().filter_map(ingredient).collect(),
        )),
        Value::Object(o) => {
            if let Some(item) = o.get("item").and_then(Value::as_str) {
                Some(Ingredient::Item(item.to_owned()))
            } else if let Some(tag) = o.get("tag").and_then(Value::as_str) {
                Some(Ingredient::Tag(tag.to_owned()))
            } else if let Some(children) = o.get("children").or_else(|| o.get("items")) {
                ingredient(children)
            } else {
                None
            }
        }
        _ => None,
    }
}

fn fluid(o: &serde_json::Map<String, Value>) -> Option<FluidIngredient> {
    let amount = o.get("amount").and_then(Value::as_u64)? as u32;
    let fluid = if let Some(f) = o
        .get("fluid")
        .or_else(|| o.get("fluids"))
        .and_then(Value::as_str)
    {
        f.to_owned()
    } else if let Some(t) = o
        .get("tag")
        .or_else(|| o.get("fluid_tag"))
        .and_then(Value::as_str)
    {
        format!("#{t}")
    } else {
        o.get("id").and_then(Value::as_str)?.to_owned()
    };
    let potion = o
        .get("components")
        .and_then(|c| c.get("minecraft:potion_contents"))
        .and_then(|c| c.get("potion"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    Some(FluidIngredient {
        fluid,
        amount,
        potion,
    })
}

use mod_api::serde_json;

/// A crafting recipe's `result`.
fn crafting_result(json: &Value) -> Option<Output> {
    let result = json.get("result")?;
    Some(Output {
        item: result.get("id").and_then(Value::as_str)?.to_owned(),
        count: result.get("count").and_then(Value::as_u64).unwrap_or(1) as u32,
        chance: 1.0,
    })
}

/// Parse one recipe file.
pub fn parse(id: &str, json: &Value) -> Option<Recipe> {
    let mut ingredients = Vec::new();
    let mut fluids = Vec::new();
    let kind = json
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    if kind == "minecraft:crafting_shaped" {
        // The pattern's keys, row by row: what `ShapedRecipe.getIngredients` lists.
        let key = json.get("key")?.as_object()?;
        for row in json.get("pattern")?.as_array()? {
            for c in row.as_str()?.chars() {
                if c != ' ' {
                    ingredients.push(ingredient(key.get(&c.to_string())?)?);
                }
            }
        }
        return Some(Recipe {
            id: id.to_owned(),
            kind,
            ingredients,
            fluids,
            results: vec![crafting_result(json)?],
            fluid_results: Vec::new(),
            processing_time: 0,
            heat: Heat::None,
            keep_held: false,
        });
    }
    if json.get("ingredients").is_none() {
        // A vanilla cooking or stonecutting file: one `ingredient`, one `result`.
        let ingredient = ingredient(json.get("ingredient")?)?;
        let result = json.get("result")?;
        let item = result.get("id").and_then(Value::as_str)?.to_owned();
        let count = result.get("count").and_then(Value::as_u64).unwrap_or(1) as u32;
        return Some(Recipe {
            id: id.to_owned(),
            kind: kind.clone(),
            ingredients: vec![ingredient],
            fluids: Vec::new(),
            results: vec![Output {
                item,
                count,
                chance: 1.0,
            }],
            fluid_results: Vec::new(),
            processing_time: 0,
            heat: Heat::None,
            keep_held: false,
        });
    }
    for v in json.get("ingredients")?.as_array()? {
        let is_fluid = v.get("amount").is_some()
            && (v.get("fluid").is_some()
                || v.get("type")
                    .and_then(Value::as_str)
                    .is_some_and(|t| t.contains("fluid") || t.starts_with("neoforge:")));
        if is_fluid {
            fluids.push(fluid(v.as_object()?)?);
        } else {
            ingredients.push(ingredient(v)?);
        }
    }
    let mut results = Vec::new();
    let mut fluid_results = Vec::new();
    if json.get("results").is_none()
        && let Some(r) = crafting_result(json)
    {
        results.push(r);
    }
    for v in json
        .get("results")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let o = v.as_object()?;
        if o.contains_key("amount") {
            fluid_results.push(fluid(o)?);
            continue;
        }
        let item = o
            .get("id")
            .or_else(|| o.get("item"))
            .and_then(Value::as_str)?
            .to_owned();
        let count = o.get("count").and_then(Value::as_u64).unwrap_or(1) as u32;
        let chance = o.get("chance").and_then(Value::as_f64).unwrap_or(1.0) as f32;
        results.push(Output {
            item,
            count,
            chance,
        });
    }
    let processing_time = json
        .get("processing_time")
        .and_then(Value::as_u64)
        .unwrap_or(0) as u32;
    let heat = match json.get("heat_requirement").and_then(Value::as_str) {
        Some("heated") => Heat::Heated,
        Some("superheated") => Heat::Superheated,
        _ => Heat::None,
    };
    Some(Recipe {
        id: id.to_owned(),
        kind,
        ingredients,
        fluids,
        results,
        fluid_results,
        processing_time,
        heat,
        keep_held: json
            .get("keep_held_item")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    })
}

/// How to ask whether an item is in a tag.
pub trait TagCheck {
    fn item_in_tag(&self, item: &str, tag: &str) -> bool;
}

impl Ingredient {
    pub fn test(&self, item: &str, tags: &dyn TagCheck) -> bool {
        match self {
            Ingredient::Item(i) => i == item,
            Ingredient::Tag(t) => tags.item_in_tag(item, t),
            Ingredient::Any(list) => list.iter().any(|i| i.test(item, tags)),
        }
    }
}

impl Recipe {
    /// `MechanicalPressBlockEntity.canCompress`: a crafting recipe of 4 or 9 of one ingredient.
    pub fn can_compress(&self) -> bool {
        self.kind.starts_with("minecraft:crafting_")
            && matches!(self.ingredients.len(), 4 | 9)
            && self.ingredients.iter().all(|i| *i == self.ingredients[0])
    }

    /// `AllRecipeTypes.shouldIgnoreInAutomation`, as Create's own data marks it.
    pub fn manual_only(&self) -> bool {
        self.id.ends_with("_manual_only")
    }

    /// A one-ingredient recipe (pressing, milling, crushing, splashing...) for `item`.
    pub fn takes_one(&self, item: &str, tags: &dyn TagCheck) -> bool {
        self.ingredients.len() == 1
            && self.fluids.is_empty()
            && self.ingredients[0].test(item, tags)
    }
}

/// One type's parsed recipes and the data load they came from.
type Parsed = (u64, Arc<Vec<Recipe>>);

/// Bumped on every server data load (`add_server_reload_listeners`): the recipes in force may
/// have changed, so every cached table is read again.
static DATA_LOADS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The parsed recipes of each type, shared by every [`Book`], read once per data load.
static PARSED: std::sync::LazyLock<Mutex<HashMap<String, Parsed>>> =
    std::sync::LazyLock::new(Default::default);

/// A server data load started (world opened, `/reload`): recipes are read again on next use.
pub fn data_loaded() {
    DATA_LOADS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

/// Which data load the cached recipes belong to.
pub fn data_load() -> u64 {
    DATA_LOADS.load(std::sync::atomic::Ordering::Relaxed)
}

/// The parsed recipes of each type. Reading a type's table copies every recipe, JSON
/// included, into the mod, so it is read once per data load, not on each use.
#[derive(Default)]
pub struct Book;

impl Book {
    /// The recipes of `kind` in force.
    pub fn of(&self, host: &dyn mod_api::Host, kind: &str) -> Arc<Vec<Recipe>> {
        let load = data_load();
        if let Some((l, parsed)) = PARSED.lock().unwrap().get(kind)
            && *l == load
        {
            return Arc::clone(parsed);
        }
        let raw = host.recipes_of_type(kind);
        let parsed: Arc<Vec<Recipe>> =
            Arc::new(raw.iter().filter_map(|r| parse(&r.id, &r.json)).collect());
        // Outside a world the table is empty: not worth keeping.
        if !raw.is_empty() {
            PARSED
                .lock()
                .unwrap()
                .insert(kind.to_owned(), (load, Arc::clone(&parsed)));
        }
        parsed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct NoTags;
    impl TagCheck for NoTags {
        fn item_in_tag(&self, item: &str, tag: &str) -> bool {
            tag == "c:ingots/iron" && item == "minecraft:iron_ingot"
        }
    }

    #[test]
    fn a_milling_recipe_reads_its_chances_and_time() {
        let json: Value = serde_json::from_str(
            r#"{"type":"create:milling","ingredients":[{"item":"minecraft:allium"}],"processing_time":50,
            "results":[{"count":2,"id":"minecraft:magenta_dye"},{"chance":0.1,"id":"minecraft:pink_dye"}]}"#,
        )
        .unwrap();
        let r = parse("create:milling/allium", &json).unwrap();
        assert_eq!(r.processing_time, 50);
        assert_eq!(
            r.results[0],
            Output {
                item: "minecraft:magenta_dye".into(),
                count: 2,
                chance: 1.0
            }
        );
        assert_eq!(r.results[1].chance, 0.1);
        assert!(r.takes_one("minecraft:allium", &NoTags));
    }

    #[test]
    fn fluids_and_tags_are_told_apart() {
        let json: Value = serde_json::from_str(
            r#"{"type":"create:compacting","ingredients":[{"tag":"c:ingots/iron"},
            {"type":"neoforge:single","amount":100,"fluid":"minecraft:lava"}],"results":[{"id":"minecraft:andesite"}],
            "heat_requirement":"heated"}"#,
        )
        .unwrap();
        let r = parse("x", &json).unwrap();
        assert_eq!(
            r.fluids,
            vec![FluidIngredient {
                fluid: "minecraft:lava".into(),
                amount: 100,
                potion: None,
            }]
        );
        assert!(r.ingredients[0].test("minecraft:iron_ingot", &NoTags));
        assert_eq!(r.heat, Heat::Heated);
    }

    #[test]
    fn a_potion_fluid_ingredient_names_its_potion() {
        // Create's `filling/glowstone.json`.
        let json: Value = serde_json::from_str(
            r#"{"type":"create:filling","ingredients":[{"item":"create:cinder_flour"},
            {"type":"neoforge:components","amount":25,"components":{"create:potion_fluid_bottle_type":"regular",
            "minecraft:potion_contents":{"potion":"minecraft:night_vision"}},"fluids":"create:potion"}],
            "results":[{"id":"minecraft:glowstone_dust"}]}"#,
        )
        .unwrap();
        let r = parse("create:filling/glowstone", &json).unwrap();
        assert_eq!(
            r.fluids,
            vec![FluidIngredient {
                fluid: "create:potion".into(),
                amount: 25,
                potion: Some("minecraft:night_vision".into()),
            }]
        );
    }
}
