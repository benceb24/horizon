//! `ItemRequirement` (what a block or entity costs the schematicannon) and `MaterialChecklist`
//! (the totals, written into a book).

use std::collections::BTreeMap;

use mod_api::{Compound, Host, ItemKey, ItemStack, ServerHost, Tag, Text};

use crate::schematics::core::template::State;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Usage {
    Consume,
    #[allow(dead_code)]
    Damage,
}

/// One item a requirement takes (`StackRequirement`); `strict` compares components too
/// (`StrictNbtStackRequirement`).
#[derive(Clone, Debug)]
pub struct Need {
    pub stack: ItemStack,
    pub usage: Usage,
    pub strict: bool,
}

impl Need {
    pub fn matches(&self, other: &ItemStack) -> bool {
        if !self.stack.same_item(other) {
            return false;
        }
        !self.strict || self.stack.same_components(other)
    }
}

#[derive(Clone, Debug)]
pub enum Requirement {
    /// `NONE`: costs nothing (air).
    None,
    /// `INVALID`: the cannon can't place it.
    Invalid,
    Items(Vec<Need>),
}

impl Requirement {
    pub fn is_empty(&self) -> bool {
        matches!(self, Requirement::None)
    }

    pub fn is_invalid(&self) -> bool {
        matches!(self, Requirement::Invalid)
    }

    pub fn items(&self) -> &[Need] {
        match self {
            Requirement::Items(v) => v,
            _ => &[],
        }
    }
}

fn key(host: &dyn Host, id: &str) -> Option<ItemKey> {
    host.item_key(&mod_api::Identifier::parse(id).ok()?)
}

fn consume(host: &dyn Host, id: &str, count: u32) -> Requirement {
    match key(host, id).and_then(|k| ItemStack::new(k, count)) {
        Some(stack) => Requirement::Items(vec![Need { stack, usage: Usage::Consume, strict: false }]),
        None => Requirement::Invalid,
    }
}

fn int_prop(s: &State, k: &str) -> u32 {
    s.get(k).and_then(|v| v.parse().ok()).unwrap_or(1)
}

/// The item a block drops as itself (`Block.asItem`), None for a block without one.
pub fn block_item(host: &dyn Host, block: &str) -> Option<ItemKey> {
    let b = host.block_key(block)?;
    let item = host.block_item(b)?;
    (item.id(host) != "minecraft:air").then_some(item)
}

/// `ItemRequirement.of(state, be)` (`defaultOf` and the special blocks the port knows).
pub fn of_block(host: &dyn Host, state: &State, nbt: Option<&Compound>) -> Requirement {
    let name = state.name.as_str();
    if state.is_air() {
        return Requirement::None;
    }
    // Create's own `SpecialBlockItemRequirement`s that change what a block costs.
    if let Some(r) = special(host, state) {
        return r;
    }
    let Some(item) = block_item(host, name) else { return Requirement::Invalid };
    let id = item.id(host);
    let count = if state.get("type") == Some("double") && name.ends_with("_slab") {
        2
    } else if name == "minecraft:turtle_egg" {
        int_prop(state, "eggs")
    } else if name == "minecraft:sea_pickle" {
        int_prop(state, "pickles")
    } else if name == "minecraft:snow" {
        int_prop(state, "layers")
    } else if name == "minecraft:farmland" || name == "minecraft:dirt_path" {
        return consume(host, "minecraft:dirt", 1);
    } else if name == "minecraft:tall_grass" {
        return consume(host, "minecraft:short_grass", 2);
    } else if name == "minecraft:large_fern" {
        return consume(host, "minecraft:fern", 2);
    } else {
        1
    };
    let _ = nbt;
    consume(host, &id, count)
}

/// Create blocks whose requirement isn't their own item (`SpecialBlockItemRequirement`).
fn special(host: &dyn Host, state: &State) -> Option<Requirement> {
    let name = state.name.as_str();
    let path = name.strip_prefix("create:")?;
    // `EncasedShaftBlock`, `EncasedCogwheelBlock`, `EncasedPipeBlock`, `GlassFluidPipeBlock`:
    // what's inside.
    if path.ends_with("_encased_shaft") {
        return Some(consume(host, "create:shaft", 1));
    }
    if path.ends_with("_encased_large_cogwheel") {
        return Some(consume(host, "create:large_cogwheel", 1));
    }
    if path.ends_with("_encased_cogwheel") {
        return Some(consume(host, "create:cogwheel", 1));
    }
    if path == "encased_fluid_pipe" || path == "glass_fluid_pipe" {
        return Some(consume(host, "create:fluid_pipe", 1));
    }
    // `BlazeBurnerBlock`: lit or empty.
    if path == "blaze_burner" {
        let lit = state.get("blaze").is_some_and(|v| v != "none");
        return Some(consume(host, if lit { "create:blaze_burner" } else { "create:empty_blaze_burner" }, 1));
    }
    // `BeltBlock`: a shaft at each end, the belt connector at the start.
    if path == "belt" {
        let part = state.get("part").unwrap_or("middle");
        let mut v = Vec::new();
        if part != "middle" {
            v.push("create:shaft");
        }
        if part == "start" {
            v.push("create:belt_connector");
        }
        return Some(match v.as_slice() {
            [] => Requirement::None,
            [a] => consume(host, a, 1),
            [a, b] => both(host, a, b),
            _ => Requirement::Invalid,
        });
    }
    None
}

fn both(host: &dyn Host, a: &str, b: &str) -> Requirement {
    let mut v = Vec::new();
    for id in [a, b] {
        match key(host, id).and_then(|k| ItemStack::new(k, 1)) {
            Some(stack) => v.push(Need { stack, usage: Usage::Consume, strict: false }),
            None => return Requirement::Invalid,
        }
    }
    Requirement::Items(v)
}

/// `ItemRequirement.of(entity)`: item frames and armour stands; anything else can't be placed.
pub fn of_entity(host: &dyn Host, nbt: &Compound) -> Requirement {
    let id = match nbt.get(&"id".into()) {
        Some(Tag::String(s)) => s.to_string_lossy(),
        _ => return Requirement::Invalid,
    };
    let mut needs = Vec::new();
    let mut add = |stack: Option<ItemStack>, strict: bool| {
        if let Some(stack) = stack {
            needs.push(Need { stack, usage: Usage::Consume, strict });
        }
    };
    match id.as_str() {
        "minecraft:item_frame" | "minecraft:glow_item_frame" => {
            add(key(host, &id).and_then(|k| ItemStack::new(k, 1)), false);
            if let Some(Tag::Compound(item)) = nbt.get(&"Item".into()) {
                add(ItemStack::from_nbt(host, item), true);
            }
        }
        "minecraft:armor_stand" => {
            add(key(host, "minecraft:armor_stand").and_then(|k| ItemStack::new(k, 1)), false);
            if let Some(Tag::Compound(eq)) = nbt.get(&"equipment".into()) {
                for v in eq.values() {
                    if let Tag::Compound(item) = v {
                        add(ItemStack::from_nbt(host, item), true);
                    }
                }
            }
        }
        _ => return Requirement::Invalid,
    }
    if needs.is_empty() { Requirement::Invalid } else { Requirement::Items(needs) }
}

/// `MaterialChecklist`: what the print still needs, by item id, and what the attached
/// inventories hold of it.
#[derive(Default, Clone, Debug)]
pub struct Checklist {
    pub required: BTreeMap<String, u32>,
    pub damage_required: BTreeMap<String, u32>,
    pub gathered: BTreeMap<String, u32>,
    pub blocks_not_loaded: bool,
}

impl Checklist {
    pub fn require(&mut self, host: &dyn Host, r: &Requirement) {
        for need in r.items() {
            let id = need.stack.item().id(host);
            if id == "minecraft:air" {
                continue;
            }
            let map = match need.usage {
                Usage::Consume => &mut self.required,
                Usage::Damage => &mut self.damage_required,
            };
            *map.entry(id).or_insert(0) += need.stack.count();
        }
    }

    pub fn collect(&mut self, host: &dyn Host, stack: &ItemStack) {
        let id = stack.item().id(host);
        if self.required.contains_key(&id) || self.damage_required.contains_key(&id) {
            *self.gathered.entry(id).or_insert(0) += stack.count();
        }
    }

    pub fn required_amount(&self, host: &dyn Host, id: &str) -> u32 {
        let mut amount = self.required.get(id).copied().unwrap_or(0);
        if let Some(d) = self.damage_required.get(id) {
            let max = key(host, id).and_then(|k| host.max_damage(k)).unwrap_or(1).max(1);
            amount += (*d as f32 / max as f32).ceil() as u32;
        }
        amount
    }

    /// `createWrittenBook`: five entries a page, the missing ones first, sorted by name.
    pub fn written_book(&self, host: &dyn ServerHost) -> Option<ItemStack> {
        let book = key(host, "minecraft:written_book")?;
        let mut stack = ItemStack::new(book, 1)?;
        let mut pages: Vec<Tag> = Vec::new();
        if self.blocks_not_loaded {
            pages.push(page(vec![literal("\n"), color(translate("create.materialChecklist.blocksNotLoaded", vec![]), "red")]));
        }
        let mut keys: Vec<&String> = self.required.keys().chain(self.damage_required.keys()).collect();
        keys.sort();
        keys.dedup();
        let name_of = |id: &str| Text::translate(description_id(host, id), Vec::new()).render(host).to_lowercase();
        keys.sort_by_key(|id| name_of(id));
        let mut current: Vec<Tag> = Vec::new();
        let mut written = 0;
        let mut completed = Vec::new();
        for id in &keys {
            let mut amount = self.required_amount(host, id) as i64;
            amount -= self.gathered.get(*id).copied().unwrap_or(0) as i64;
            if amount <= 0 {
                completed.push(*id);
                continue;
            }
            if written == super::MAX_ENTRIES_PER_PAGE {
                written = 0;
                current.push(color(literal("\n >>>"), "blue"));
                pages.push(page(std::mem::take(&mut current)));
            }
            written += 1;
            current.extend(entry(host, id, amount as u32, true));
        }
        for id in completed {
            if written == super::MAX_ENTRIES_PER_PAGE {
                written = 0;
                current.push(color(literal("\n >>>"), "dark_green"));
                pages.push(page(std::mem::take(&mut current)));
            }
            written += 1;
            current.extend(entry(host, id, self.required_amount(host, id), false));
        }
        pages.push(page(current));
        let mut content = Compound::new();
        let mut title = Compound::new();
        title.insert("raw".into(), Tag::String("\u{a7}9Material Checklist".into()));
        content.insert("title".into(), Tag::Compound(title));
        content.insert("author".into(), Tag::String("Schematicannon".into()));
        content.insert("generation".into(), Tag::Int(0));
        content.insert("pages".into(), Tag::List(pages));
        content.insert("resolved".into(), Tag::Byte(1));
        let mut patch = Compound::new();
        patch.insert("minecraft:written_book_content".into(), Tag::Compound(content));
        let mut name = match translate("create.materialChecklist", vec![]) {
            Tag::Compound(c) => c,
            _ => Compound::new(),
        };
        name.insert("color".into(), Tag::String("blue".into()));
        name.insert("italic".into(), Tag::Byte(0));
        patch.insert("minecraft:custom_name".into(), Tag::Compound(name));
        let _ = stack.set_components(patch);
        Some(stack)
    }
}

impl Checklist {
    /// `createWrittenClipboard`: a read-only written clipboard, 7 entries a page, each line with
    /// the item as its icon (and the amount still missing), finished ones ticked.
    pub fn written_clipboard(&self, host: &dyn ServerHost) -> Option<ItemStack> {
        use crate::equipment::storage::clipboard::{self, Content, Entry, Type};
        let stack = ItemStack::new(key(host, clipboard::ID)?, 1)?;
        let mut pages: Vec<Vec<Entry>> = Vec::new();
        let mut current: Vec<Entry> = Vec::new();
        let line = |checked: bool, raw: Tag, text: String, icon: Option<(&str, u32)>| {
            let mut e = Entry::new(checked, &text);
            e.raw = Some(raw);
            if let Some((id, amount)) = icon {
                let mut c = Compound::new();
                c.insert("id".into(), Tag::String(id.into()));
                c.insert("count".into(), Tag::Int(1));
                e.icon = Some(c);
                e.item_amount = amount as i32;
            }
            e
        };
        if self.blocks_not_loaded {
            let raw = color(translate("create.materialChecklist.blocksNotLoaded", vec![]), "red");
            current.push(line(false, raw, "Blocks not loaded".into(), None));
        }
        let mut keys: Vec<&String> = self.required.keys().chain(self.damage_required.keys()).collect();
        keys.sort();
        keys.dedup();
        let name_of = |id: &str| Text::translate(description_id(host, id), Vec::new()).render(host);
        keys.sort_by_key(|id| name_of(id).to_lowercase());
        let mut written = 0;
        let mut completed = Vec::new();
        for id in &keys {
            let mut amount = self.required_amount(host, id) as i64;
            amount -= self.gathered.get(*id).copied().unwrap_or(0) as i64;
            if amount <= 0 {
                completed.push(*id);
                continue;
            }
            if written == 7 {
                written = 0;
                current.push(line(false, color(literal(">>>"), "dark_gray"), ">>>".into(), None));
                pages.push(std::mem::take(&mut current));
            }
            written += 1;
            let raw = clipboard_entry(host, id, amount as u32, true);
            current.push(line(false, raw, format!("{} x{amount}", name_of(id)), Some((id.as_str(), amount as u32))));
        }
        for id in completed {
            if written == 7 {
                written = 0;
                current.push(line(true, color(literal(">>>"), "dark_green"), ">>>".into(), None));
                pages.push(std::mem::take(&mut current));
            }
            written += 1;
            let amount = self.required_amount(host, id);
            let raw = clipboard_entry(host, id, amount, false);
            current.push(line(true, raw, format!("{} x{amount}", name_of(id)), Some((id.as_str(), 0))));
        }
        pages.push(current);
        let content = Content { kind: Type::Written, pages, read_only: true, ..Content::default() };
        let mut stack = clipboard::with_content(&stack, Some(&content));
        let mut patch = Compound::new();
        let mut name = match translate("create.materialChecklist", vec![]) {
            Tag::Compound(c) => c,
            _ => Compound::new(),
        };
        name.insert("italic".into(), Tag::Byte(0));
        patch.insert("minecraft:custom_name".into(), Tag::Compound(name));
        let _ = stack.apply_components(&patch);
        Some(stack)
    }
}

/// `MaterialChecklist.entry(item, amount, unfinished, false)`: the name (green when finished),
/// then the amount and the stacks on their own line.
fn clipboard_entry(host: &dyn Host, id: &str, amount: u32, unfinished: bool) -> Tag {
    let name = translate(&description_id(host, id), vec![]);
    let mut root = match literal("") {
        Tag::Compound(c) => c,
        _ => Compound::new(),
    };
    root.insert(
        "extra".into(),
        Tag::List(vec![
            name,
            color(literal(&format!("\n x{amount}")), "black"),
            color(literal(&format!(" | {}\u{25a4} +{}", amount / 64, amount % 64)), "gray"),
        ]),
    );
    let root = Tag::Compound(root);
    if unfinished { root } else { color(root, "dark_green") }
}

/// An item's translation key (`getDescriptionId`): `block.` for a block's own item.
pub fn description_id(host: &dyn Host, id: &str) -> String {
    let (ns, path) = id.split_once(':').unwrap_or(("minecraft", id));
    let is_block = key(host, id).and_then(|k| host.item_block(k)).is_some_and(|b| {
        host.block_state_default(b).and_then(|s| host.block_state_string(s)).is_some_and(|s| s.split('[').next() == Some(id))
    });
    format!("{}.{ns}.{path}", if is_block { "block" } else { "item" })
}

fn literal(s: &str) -> Tag {
    let mut c = Compound::new();
    c.insert("text".into(), Tag::String(s.into()));
    Tag::Compound(c)
}

fn translate(k: &str, with: Vec<Tag>) -> Tag {
    let mut c = Compound::new();
    c.insert("translate".into(), Tag::String(k.into()));
    if !with.is_empty() {
        c.insert("with".into(), Tag::List(with));
    }
    Tag::Compound(c)
}

fn color(mut t: Tag, color: &str) -> Tag {
    if let Tag::Compound(c) = &mut t {
        c.insert("color".into(), Tag::String(color.into()));
    }
    t
}

fn page(parts: Vec<Tag>) -> Tag {
    let mut root = match literal("") {
        Tag::Compound(c) => c,
        _ => Compound::new(),
    };
    if !parts.is_empty() {
        root.insert("extra".into(), Tag::List(parts));
    }
    let mut f = Compound::new();
    f.insert("raw".into(), Tag::Compound(root));
    Tag::Compound(f)
}

/// `MaterialChecklist.entry` for the book: the item's name (blue, or dark green with a check
/// when done), then ` x<amount>` and ` | <stacks>▤ +<rest>`.
fn entry(host: &dyn Host, id: &str, amount: u32, unfinished: bool) -> Vec<Tag> {
    let stacks = amount / 64;
    let rest = amount % 64;
    let mut name = translate(&description_id(host, id), vec![]);
    if let Tag::Compound(c) = &mut name {
        let mut extra = Vec::new();
        if !unfinished {
            extra.push(literal(" \u{2714}"));
        }
        if !extra.is_empty() {
            c.insert("extra".into(), Tag::List(extra));
        }
    }
    let name = color(name, if unfinished { "blue" } else { "dark_green" });
    vec![
        name,
        color(literal(&format!("\n x{amount}")), "black"),
        color(literal(&format!(" | {stacks}\u{25a4} +{rest}\n")), "gray"),
    ]
}
