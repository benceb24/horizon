//! Create's recipes for players to look up (Create's JEI plugin, `CreateJEI`): the game's item
//! panel beside container screens lists Create's items; a click (or `R` over any item) shows the
//! recipes that make it, a right click (or `U`) what it is used for, one tab per category with
//! the machine that does it as the tab's icon (`CreateJEI`'s catalysts). Looking up a machine's
//! uses shows the categories it runs first, as JEI does.
//!
//! Categories, as Create's: crushing, milling, bulk washing, smoking, blasting and haunting
//! (fans), pressing, mixing (heated and superheated noted), automated shapeless crafting,
//! compacting, automated packing, deploying (item application included), spout filling, item
//! draining, sawing, block cutting, manual item application, sandpaper polishing, mechanical
//! crafting and sequenced assembly; and the crafting table, furnace and stonecutter recipes of
//! Create's own data so every Create item shows how it is made.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use mod_api::serde_json::Value;
use mod_api::{
    ClientHost, FluidStack, Host, PanelEvent, RecipeLayout, RecipeResult, RecipeView, Stack, Text,
};

use crate::processing::assembly;
use crate::processing::items::{HostTags, ident};
use crate::processing::recipes::{self, FluidIngredient, Heat, Ingredient, Recipe, TagCheck};

/// The mod's id, the panel's owner.
const MOD: &str = "create";
/// Recipes one tab shows at most (the panel's limit).
const PER_TAB: usize = 256;
/// Stacks a slot cycles through.
const CYCLE: usize = 64;

/// The creative tabs' items, Create's order (prepared from Create's jar).
const TABS: [&str; 2] = [
    include_str!("../data/create/horizon/creative_tab/base.json"),
    include_str!("../data/create/horizon/creative_tab/palettes.json"),
];

/// A recipe category: its title (Create's lang key), its icon and the machines that run it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Cat {
    Crushing,
    Milling,
    Washing,
    Smoking,
    Blasting,
    Haunting,
    Pressing,
    Mixing,
    Shapeless,
    Compacting,
    Packing,
    Deploying,
    Filling,
    Draining,
    Sawing,
    BlockCutting,
    Application,
    Sandpaper,
    MechanicalCrafting,
    Sequenced,
    Crafting,
    Smelting,
    Stonecutting,
}

impl Cat {

    fn title(self) -> &'static str {
        match self {
            Cat::Crushing => "create.recipe.crushing",
            Cat::Milling => "create.recipe.milling",
            Cat::Washing => "create.recipe.fan_washing",
            Cat::Smoking => "create.recipe.fan_smoking",
            Cat::Blasting => "create.recipe.fan_blasting",
            Cat::Haunting => "create.recipe.fan_haunting",
            Cat::Pressing => "create.recipe.pressing",
            Cat::Mixing => "create.recipe.mixing",
            Cat::Shapeless => "create.recipe.automatic_shapeless",
            Cat::Compacting => "create.recipe.packing",
            Cat::Packing => "create.recipe.automatic_packing",
            Cat::Deploying => "create.recipe.deploying",
            Cat::Filling => "create.recipe.spout_filling",
            Cat::Draining => "create.recipe.draining",
            Cat::Sawing => "create.recipe.sawing",
            Cat::BlockCutting => "create.recipe.block_cutting",
            Cat::Application => "create.recipe.item_application",
            Cat::Sandpaper => "create.recipe.sandpaper_polishing",
            Cat::MechanicalCrafting => "create.recipe.mechanical_crafting",
            Cat::Sequenced => "create.recipe.sequenced_assembly",
            Cat::Crafting => "container.crafting",
            Cat::Smelting => "container.furnace",
            Cat::Stonecutting => "container.stonecutter",
        }
    }

    /// The machines (`CreateJEI`'s catalysts), the first the tab's icon.
    fn machines(self) -> &'static [&'static str] {
        match self {
            Cat::Crushing => &["create:crushing_wheel"],
            Cat::Milling => &["create:millstone", "create:crushing_wheel"],
            Cat::Washing | Cat::Smoking | Cat::Blasting | Cat::Haunting => &["create:encased_fan"],
            Cat::Pressing => &["create:mechanical_press"],
            Cat::Mixing | Cat::Shapeless => &["create:mechanical_mixer", "create:basin"],
            Cat::Compacting | Cat::Packing => &["create:mechanical_press", "create:basin"],
            Cat::Deploying => &["create:deployer"],
            Cat::Filling => &["create:spout"],
            Cat::Draining => &["create:item_drain"],
            Cat::Sawing | Cat::BlockCutting => &["create:mechanical_saw"],
            Cat::Application => &["create:brass_hand"],
            Cat::Sandpaper => &["create:sand_paper", "create:red_sand_paper"],
            Cat::MechanicalCrafting => &["create:mechanical_crafter"],
            Cat::Sequenced => &["create:precision_mechanism"],
            Cat::Crafting => &["minecraft:crafting_table"],
            Cat::Smelting => &["minecraft:furnace"],
            Cat::Stonecutting => &["minecraft:stonecutter"],
        }
    }

    /// A fan category: its title names the catalyst in front of the fan.
    fn fan(self) -> bool {
        matches!(self, Cat::Washing | Cat::Smoking | Cat::Blasting | Cat::Haunting)
    }
}

/// One recipe as the panel draws it, before its stacks are looked up.
#[derive(Clone, Debug)]
struct Entry {
    layout: RecipeLayout,
    width: u32,
    height: u32,
    /// The input slots, `None` an empty grid cell; a `Fixed` slot shows one item (a machine
    /// in a sequence).
    slots: Vec<Slot>,
    results: Vec<(String, u32, Option<f32>)>,
    fluids_in: Vec<FluidIngredient>,
    fluids_out: Vec<FluidIngredient>,
    /// Lang keys and their arguments for the note, joined by ", ".
    note: Vec<(&'static str, Vec<String>)>,
}

#[derive(Clone, Debug)]
enum Slot {
    Empty,
    Of(Ingredient),
    Fixed(String),
}

impl Entry {
    fn new(layout: RecipeLayout, slots: Vec<Slot>, results: Vec<(String, u32, Option<f32>)>) -> Self {
        Entry {
            layout,
            width: 1,
            height: 1,
            slots,
            results,
            fluids_in: Vec::new(),
            fluids_out: Vec::new(),
            note: Vec::new(),
        }
    }

    fn grid(mut self, width: usize, height: usize) -> Self {
        self.layout = RecipeLayout::Grid;
        self.width = width.clamp(1, 9) as u32;
        self.height = height.clamp(1, 9) as u32;
        self
    }

    fn makes(&self, item: &str) -> bool {
        self.results.iter().any(|(r, _, _)| r == item)
    }

    fn takes(&self, item: &str, tags: &dyn TagCheck) -> bool {
        self.slots.iter().any(|s| match s {
            Slot::Of(i) => i.test(item, tags),
            Slot::Fixed(f) => f == item,
            Slot::Empty => false,
        })
    }
}

/// A processing recipe's results: chances below one as percents.
fn outputs(r: &Recipe) -> Vec<(String, u32, Option<f32>)> {
    r.results
        .iter()
        .map(|o| {
            let chance = (o.chance < 1.0).then_some(o.chance * 100.0);
            (o.item.clone(), o.count, chance)
        })
        .collect()
}

/// A shapeless list of ingredients in a grid three wide.
fn shapeless(r: &Recipe) -> Entry {
    let n = r.ingredients.len().max(1);
    let slots = r.ingredients.iter().cloned().map(Slot::Of).collect();
    Entry::new(RecipeLayout::Grid, slots, outputs(r)).grid(n.min(3), n.div_ceil(3))
}

fn heat_note(e: &mut Entry, heat: Heat) {
    match heat {
        Heat::Heated => e.note.push(("create.recipe.heat_requirement.heated", Vec::new())),
        Heat::Superheated => e.note.push(("create.recipe.heat_requirement.superheated", Vec::new())),
        Heat::None => {}
    }
}

fn single(r: &Recipe) -> Option<Entry> {
    let first = r.ingredients.first()?.clone();
    let mut e = Entry::new(RecipeLayout::Single, vec![Slot::Of(first)], outputs(r));
    e.fluids_in = r.fluids.clone();
    e.fluids_out = r.fluid_results.clone();
    Some(e)
}

/// Deploying and item application: the item under the deployer and the held one.
fn applied(r: &Recipe) -> Option<Entry> {
    if r.ingredients.len() < 2 {
        return None;
    }
    let slots = r.ingredients.iter().take(2).cloned().map(Slot::Of).collect();
    let mut e = Entry::new(RecipeLayout::Grid, slots, outputs(r)).grid(2, 1);
    if r.keep_held {
        e.note.push(("create.recipe.deploying.not_consumed", Vec::new()));
    }
    Some(e)
}

fn shaped(json: &Value) -> Option<Entry> {
    let (w, h, cells) = crate::processing::crafter::pattern(json)?;
    let result = json.get("result")?;
    let item = result.get("id")?.as_str()?.to_owned();
    let count = result.get("count").and_then(Value::as_u64).unwrap_or(1) as u32;
    let slots = cells.into_iter().map(|c| c.map_or(Slot::Empty, Slot::Of)).collect();
    Some(Entry::new(RecipeLayout::Grid, slots, vec![(item, count, None)]).grid(w, h))
}

/// `SequencedAssemblyCategory`: the input, then each step's machine or the item it adds
/// (`create.recipe.assembly.*`), the loops in the note, the weighted results as chances.
fn sequenced(s: &assembly::Sequenced) -> Entry {
    let mut slots = vec![Slot::Of(s.ingredient.clone())];
    let mut fluids = Vec::new();
    for step in &s.sequence {
        let slot = match step.kind.as_str() {
            "create:deploying" => step.ingredients.get(1).cloned().map(Slot::Of),
            "create:pressing" => Some(Slot::Fixed("create:mechanical_press".into())),
            "create:cutting" => Some(Slot::Fixed("create:mechanical_saw".into())),
            "create:filling" => {
                fluids.extend(step.fluids.iter().cloned());
                Some(Slot::Fixed("create:spout".into()))
            }
            _ => None,
        };
        slots.extend(slot);
    }
    let total: f32 = s.results.iter().map(|o| o.chance).sum::<f32>().max(f32::MIN_POSITIVE);
    let mut results: Vec<(String, u32, Option<f32>)> = s
        .results
        .iter()
        .map(|o| (o.item.clone(), o.count, Some(o.chance / total * 100.0)))
        .collect();
    // The main result, then the likeliest salvage: two fit the panel beside the steps.
    results[1..].sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal));
    results.truncate(2);
    let n = slots.len();
    let mut e = Entry::new(RecipeLayout::Grid, slots, results).grid(n.min(3), n.div_ceil(3));
    e.fluids_in = fluids;
    e.note.push(("create.recipe.assembly.repeat", vec![s.loops.to_string()]));
    e
}

/// Every category's entries, built once per recipe table.
#[derive(Default)]
struct Index {
    /// The next category to build (`STEPS`: all built).
    step: usize,
    cats: Vec<(Cat, Vec<Entry>)>,
}

fn of_type(host: &dyn Host, kind: &str) -> Vec<(String, Arc<Value>)> {
    host.recipes_of_type(kind)
        .iter()
        .map(|r| (r.id.clone(), Arc::clone(&r.json)))
        .collect()
}

fn parsed(host: &dyn Host, kind: &str) -> Vec<Recipe> {
    of_type(host, kind)
        .iter()
        .filter_map(|(id, json)| recipes::parse(id, json))
        .collect()
}

/// Categories built one a tick (`build`): a whole index at once runs past the hook's budget.
const STEPS: usize = 23;

/// Category `step` of the index, `None` past the last.
fn build(host: &dyn Host, step: usize) -> Option<(Cat, Vec<Entry>)> {
    let singles = |kind: &str| -> Vec<Entry> { parsed(host, kind).iter().filter_map(single).collect() };
    let own = |id: &str| id.starts_with("create:");
    let basin = |kind: &str| -> Vec<Entry> {
        parsed(host, kind)
            .iter()
            .map(|r| {
                let mut e = shapeless(r);
                e.fluids_in = r.fluids.clone();
                e.fluids_out = r.fluid_results.clone();
                heat_note(&mut e, r.heat);
                e
            })
            .collect()
    };
    Some(match step {
        0 => (Cat::Crushing, singles("create:crushing")),
        1 => (Cat::Milling, singles("create:milling")),
        2 => (Cat::Washing, singles("create:splashing")),
        3 => (Cat::Smoking, singles("minecraft:smoking")),
        4 => {
            // `BlastingType`: smelting, else blasting, unless smoking gives the item already.
            let smokable: Vec<Ingredient> = parsed(host, "minecraft:smoking")
                .iter()
                .filter_map(|r| r.ingredients.first().cloned())
                .collect();
            let mut blasting: Vec<Entry> = Vec::new();
            let mut seen: Vec<Ingredient> = Vec::new();
            for r in parsed(host, "minecraft:smelting").iter().chain(parsed(host, "minecraft:blasting").iter()) {
                let Some(input) = r.ingredients.first() else { continue };
                if seen.contains(input) || smokable.contains(input) {
                    continue;
                }
                seen.push(input.clone());
                blasting.extend(single(r));
            }
            (Cat::Blasting, blasting)
        }
        5 => (Cat::Haunting, singles("create:haunting")),
        6 => (Cat::Pressing, singles("create:pressing")),
        7 => (Cat::Mixing, basin("create:mixing")),
        // The crafting table's recipes the basin machines take (`MixingRecipe.convertShapeless`).
        8 => (
            Cat::Shapeless,
            parsed(host, "minecraft:crafting")
                .iter()
                .filter(|r| r.kind == "minecraft:crafting_shapeless" && r.ingredients.len() > 1 && !r.manual_only())
                .map(shapeless)
                .collect(),
        ),
        9 => (Cat::Compacting, basin("create:compacting")),
        // `canCompress`: four or nine of one ingredient, as the crafting grid holds them.
        10 => (
            Cat::Packing,
            parsed(host, "minecraft:crafting")
                .iter()
                .filter(|r| r.can_compress() && !r.manual_only())
                .map(|r| {
                    let side = if r.ingredients.len() == 4 { 2 } else { 3 };
                    let slots = r.ingredients.iter().cloned().map(Slot::Of).collect();
                    Entry::new(RecipeLayout::Grid, slots, outputs(r)).grid(side, side)
                })
                .collect(),
        ),
        11 => (
            Cat::Deploying,
            parsed(host, "create:deploying")
                .iter()
                .chain(parsed(host, "create:item_application").iter())
                .filter_map(applied)
                .collect(),
        ),
        12 => (Cat::Filling, singles("create:filling")),
        13 => (Cat::Draining, singles("create:emptying")),
        14 => (Cat::Sawing, singles("create:cutting")),
        15 => (Cat::BlockCutting, singles("minecraft:stonecutting")),
        16 => (Cat::Application, parsed(host, "create:item_application").iter().filter_map(applied).collect()),
        17 => (Cat::Sandpaper, singles("create:sandpaper_polishing")),
        18 => (
            Cat::MechanicalCrafting,
            of_type(host, "create:mechanical_crafting").iter().filter_map(|(_, json)| shaped(json)).collect(),
        ),
        19 => (Cat::Sequenced, assembly::all(host).iter().map(sequenced).collect()),
        // Create's own recipes for the crafting table, furnace and stonecutter.
        20 => (
            Cat::Crafting,
            of_type(host, "minecraft:crafting")
                .iter()
                .filter(|(id, _)| own(id))
                .filter_map(|(id, json)| match json.get("type").and_then(Value::as_str) {
                    Some("minecraft:crafting_shaped") => shaped(json),
                    Some("minecraft:crafting_shapeless") => recipes::parse(id, json).map(|r| shapeless(&r)),
                    _ => None,
                })
                .collect(),
        ),
        21 => (
            Cat::Smelting,
            parsed(host, "minecraft:smelting")
                .iter()
                .chain(parsed(host, "minecraft:blasting").iter())
                .filter(|r| own(&r.id))
                .filter_map(|r| {
                    let mut e = single(r)?;
                    e.layout = RecipeLayout::Cooking;
                    Some(e)
                })
                .collect(),
        ),
        22 => (
            Cat::Stonecutting,
            parsed(host, "minecraft:stonecutting").iter().filter(|r| own(&r.id)).filter_map(single).collect(),
        ),
        _ => return None,
    })
}

/// Tag answers for one item, asked once each (a lookup tests hundreds of recipes).
struct CachedTags<'a>(HostTags<'a>, std::cell::RefCell<HashMap<(String, String), bool>>);

impl TagCheck for CachedTags<'_> {
    fn item_in_tag(&self, item: &str, tag: &str) -> bool {
        let key = (item.to_owned(), tag.to_owned());
        if let Some(&hit) = self.1.borrow().get(&key) {
            return hit;
        }
        let hit = self.0.item_in_tag(item, tag);
        self.1.borrow_mut().insert(key, hit);
        hit
    }
}

/// What the player is looking at.
#[derive(Clone, Debug, PartialEq)]
struct Look {
    item: String,
    uses: bool,
    tab: usize,
}

#[derive(Default)]
struct Viewer {
    index: Index,
    /// The panel's items (search applied).
    items: Vec<String>,
    /// Pages looked at, the current last.
    history: Vec<Look>,
    /// The tabs of the current look: category and entry indices.
    tabs: Vec<(usize, Vec<usize>)>,
    /// Ingredient JSON to the items it shows.
    stacks: HashMap<String, Vec<String>>,
}

static VIEWER: Mutex<Option<Viewer>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut Viewer) -> R) -> R {
    let mut guard = VIEWER.lock().unwrap();
    f(guard.get_or_insert_with(Viewer::default))
}


/// Every item Create's creative tabs list.
fn all_items() -> Vec<String> {
    let mut out = Vec::new();
    for tab in TABS {
        let Ok(json) = mod_api::serde_json::from_str::<Value>(tab) else { continue };
        for v in json.get("items").and_then(Value::as_array).into_iter().flatten() {
            if let Some(id) = v.as_str()
                && !out.iter().any(|o| o == id)
            {
                out.push(id.to_owned());
            }
        }
    }
    out
}

fn stack(host: &dyn Host, id: &str, count: u32) -> Option<Stack> {
    Some(Stack {
        item: host.item_key(&ident(id)?)?,
        count,
        components: String::new(),
    })
}

fn tr(host: &dyn ClientHost, key: &str, args: &[String]) -> String {
    let args = args.iter().map(|a| Text::literal(a.clone())).collect();
    host.text_string(&Text::translate(key.to_owned(), args)).unwrap_or_else(|_| key.to_owned())
}

/// An item's name as the panel's search matches it.
fn name_of(host: &dyn ClientHost, id: &str) -> String {
    let Some((ns, path)) = id.split_once(':') else { return id.to_owned() };
    let item = format!("item.{ns}.{path}");
    let name = tr(host, &item, &[]);
    if name != item {
        return name;
    }
    tr(host, &format!("block.{ns}.{path}"), &[])
}

fn ingredient_json(i: &Ingredient) -> Value {
    match i {
        // The 26.3 form: an id, or `#tag`.
        Ingredient::Item(id) => Value::String(id.clone()),
        Ingredient::Tag(t) => Value::String(format!("#{t}")),
        Ingredient::Any(list) => Value::Array(list.iter().map(ingredient_json).collect()),
    }
}

impl Viewer {
    /// Forgets the index: another world, or recipes reloaded.
    fn reset(&mut self) {
        self.index = Index::default();
        self.stacks.clear();
        self.history.clear();
    }

    fn ready(&self) -> bool {
        self.index.step >= STEPS
    }

    /// The items an ingredient shows, in its tag's order.
    fn items_of(&mut self, host: &dyn Host, i: &Ingredient) -> Vec<String> {
        let json = ingredient_json(i).to_string();
        if let Some(list) = self.stacks.get(&json) {
            return list.clone();
        }
        let list = match host.recipe_ingredient(&json) {
            Ok(Some(ing)) => ing.order.into_iter().take(CYCLE).collect(),
            _ => match i {
                Ingredient::Item(id) => vec![id.clone()],
                _ => Vec::new(),
            },
        };
        self.stacks.insert(json, list.clone());
        list
    }

    /// The tabs for `look`: the categories a machine runs (its uses), then the recipes that
    /// make or take the item.
    fn tabs_for(&self, host: &dyn Host, look: &Look) -> Vec<(usize, Vec<usize>)> {
        let tags = CachedTags(HostTags(host), std::cell::RefCell::new(HashMap::new()));
        let mut tabs = Vec::new();
        if look.uses {
            for (c, (cat, list)) in self.index.cats.iter().enumerate() {
                if cat.machines().contains(&look.item.as_str()) && !list.is_empty() {
                    tabs.push((c, (0..list.len().min(PER_TAB)).collect()));
                }
            }
        }
        for (c, (_, list)) in self.index.cats.iter().enumerate() {
            if tabs.iter().any(|(t, _)| *t == c) {
                continue;
            }
            let hits: Vec<usize> = list
                .iter()
                .enumerate()
                .filter(|(_, e)| if look.uses { e.takes(&look.item, &tags) } else { e.makes(&look.item) })
                .map(|(i, _)| i)
                .take(PER_TAB)
                .collect();
            if !hits.is_empty() {
                tabs.push((c, hits));
            }
        }
        tabs
    }

    fn view(&mut self, host: &dyn ClientHost, entry: &Entry) -> RecipeView {
        let mut slots = Vec::new();
        for s in &entry.slots {
            let ids = match s {
                Slot::Empty => Vec::new(),
                Slot::Fixed(id) => vec![id.clone()],
                Slot::Of(i) => self.items_of(host, i),
            };
            slots.push(ids.iter().filter_map(|id| stack(host, id, 1)).collect());
        }
        let results = entry
            .results
            .iter()
            .filter_map(|(id, n, chance)| {
                let mut r = RecipeResult::new(vec![stack(host, id, *n)?]);
                r.chance = *chance;
                Some(r)
            })
            .collect();
        let mut v = RecipeView::new(entry.layout, slots, results);
        v.width = entry.width;
        v.height = entry.height;
        v.fluid_inputs = entry.fluids_in.iter().filter_map(|f| fluid(host, f)).collect();
        v.fluid_outputs = entry.fluids_out.iter().filter_map(|f| fluid(host, f)).collect();
        v.note = entry
            .note
            .iter()
            .map(|(k, args)| tr(host, k, args))
            .collect::<Vec<_>>()
            .join(", ");
        v
    }

    /// Shows the last look, or the items when there is none.
    fn show(&mut self, host: &mut dyn ClientHost) {
        let Some(look) = self.history.last().cloned() else {
            host.panel_recipes(MOD, "", Vec::new(), 0, Vec::new());
            return;
        };
        self.tabs = self.tabs_for(&*host, &look);
        let tab = look.tab.min(self.tabs.len().saturating_sub(1));
        let Some((cat_index, entries)) = self.tabs.get(tab).cloned() else {
            return;
        };
        let cat = self.index.cats[cat_index].0;
        let icons = self
            .tabs
            .iter()
            .filter_map(|(c, _)| stack(&*host, self.index.cats[*c].0.machines()[0], 1))
            .collect();
        let mut title = tr(&*host, cat.title(), &[]);
        if cat.fan() {
            // "Bulk Washing: Fan behind Flowing Water".
            let fan = tr(&*host, &format!("{}.fan", cat.title()), &[]);
            title = format!("{title}: {fan}");
        }
        let list: Vec<Entry> = entries
            .iter()
            .filter_map(|&i| self.index.cats[cat_index].1.get(i).cloned())
            .collect();
        let views = list.iter().map(|e| self.view(&*host, e)).collect();
        host.panel_recipes(MOD, &title, icons, tab as u32, views);
    }

    /// Opens the recipes (or uses) of `item`, when it has any.
    fn open(&mut self, host: &mut dyn ClientHost, item: String, uses: bool) {
        let look = Look { item, uses, tab: 0 };
        if self.history.last() == Some(&look) || self.tabs_for(&*host, &look).is_empty() {
            return;
        }
        self.history.push(look);
        self.show(host);
    }

    fn set_items(&mut self, host: &mut dyn ClientHost, query: &str) {
        let query = query.trim().to_lowercase();
        let items: Vec<String> = all_items()
            .into_iter()
            .filter(|id| {
                query.is_empty()
                    || id.contains(&query)
                    || name_of(&*host, id).to_lowercase().contains(&query)
            })
            .collect();
        let stacks = items.iter().filter_map(|id| stack(&*host, id, 1)).collect();
        self.items = items;
        host.panel_items(MOD, stacks);
    }
}

/// A recipe's fluid as the panel's well shows it; a fluid tag by its usual fluid.
fn fluid(host: &dyn Host, f: &FluidIngredient) -> Option<FluidStack> {
    let id = match f.fluid.strip_prefix('#') {
        None => f.fluid.clone(),
        Some(tag) => {
            let name = tag.rsplit(['/', ':']).next().unwrap_or(tag);
            let candidates = [format!("minecraft:{name}"), format!("create:{name}")];
            candidates.into_iter().find(|c| host.fluid_key(c).is_some())?
        }
    };
    Some(FluidStack::new(host.fluid_key(&id)?, f.amount))
}

/// Builds the index a category a tick once a world is open, then shows the panel's items.
pub fn client_tick(host: &mut dyn ClientHost) {
    with(|v| {
        if host.local_player().is_none() {
            if v.index.step > 0 {
                v.reset();
            }
            return;
        }
        if v.ready() {
            return;
        }
        if let Some(cat) = build(&*host, v.index.step) {
            v.index.cats.push(cat);
        }
        v.index.step += 1;
        if v.ready() {
            host.panel_style(MOD, mod_api::PanelStyle::Viewer);
            v.set_items(host, "");
        }
    });
}

/// The server sent its recipes (or stopped): build the index again.
pub fn recipes_received() {
    with(Viewer::reset);
}

/// The player's clicks, keys and searches on the panel.
pub fn panel_event(host: &mut dyn ClientHost, mod_id: &str, event: &PanelEvent) {
    let key_item = |host: &dyn ClientHost, s: &Stack| s.item.id(host);
    if mod_id != MOD {
        // Keys over the screen's own slots come to whoever owns the panel; only ours.
        return;
    }
    with(|v| {
        if !v.ready() {
            return;
        }
        match event {
            PanelEvent::Clicked { index, right } => {
                if let Some(id) = v.items.get(*index as usize).cloned() {
                    v.open(host, id, *right);
                }
            }
            PanelEvent::Search(text) => v.set_items(host, text),
            PanelEvent::Key { key, stack } => {
                let uses = match key.as_str() {
                    "key.keyboard.r" => false,
                    "key.keyboard.u" => true,
                    _ => return,
                };
                let id = key_item(&*host, stack);
                v.open(host, id, uses);
            }
            PanelEvent::SlotClicked { stack, right, .. } => {
                let id = key_item(&*host, stack);
                v.open(host, id, *right);
            }
            PanelEvent::Back => {
                v.history.pop();
                v.show(host);
            }
            PanelEvent::Tab(t) => {
                if let Some(look) = v.history.last_mut() {
                    look.tab = *t as usize;
                }
                v.show(host);
            }
            _ => {}
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sequence_shows_its_steps_and_weighted_results() {
        let json: Value = mod_api::serde_json::from_str(
            r#"{"type":"create:sequenced_assembly","ingredient":{"tag":"c:plates/gold"},"loops":5,
            "transitional_item":{"id":"create:incomplete_precision_mechanism"},
            "results":[{"chance":120.0,"id":"create:precision_mechanism"},{"chance":8.0,"id":"create:golden_sheet"},
            {"chance":2.0,"id":"create:shaft"}],
            "sequence":[
             {"type":"create:deploying","ingredients":[{"item":"create:incomplete_precision_mechanism"},{"item":"create:cogwheel"}],"results":[{"id":"create:incomplete_precision_mechanism"}]},
             {"type":"create:pressing","ingredients":[{"item":"create:incomplete_precision_mechanism"}],"results":[{"id":"create:incomplete_precision_mechanism"}]}]}"#,
        )
        .unwrap();
        let s = assembly::parse("create:precision_mechanism", &json).unwrap();
        let e = sequenced(&s);
        assert!(matches!(&e.slots[1], Slot::Of(Ingredient::Item(i)) if i == "create:cogwheel"));
        assert!(matches!(&e.slots[2], Slot::Fixed(m) if m == "create:mechanical_press"));
        // 120 of 130.
        let main = e.results[0].2.unwrap();
        assert!((main - 92.307).abs() < 0.01, "{main}");
        assert_eq!(e.note, vec![("create.recipe.assembly.repeat", vec!["5".to_owned()])]);
        assert!(e.makes("create:precision_mechanism"));
    }
}
