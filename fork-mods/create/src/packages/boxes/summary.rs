//! `InventorySummary` and `BigItemStack`: counts of item kinds (same item, same components),
//! and the order context packages of a logistics order carry (`PackageOrderWithCrafts`).
//!
//! NBT as Create's codecs write them:
//! - `BigItemStack`: `{item_stack: {id, count, components}, count: int}`.
//! - `InventorySummary`: a list of `BigItemStack`.
//! - `PackageOrderWithCrafts`: `{ordered_stacks: {entries: [BigItemStack]}, ordered_crafts:
//!   [{pattern: {entries: [BigItemStack]}, count: int}]}`, or the older `{entries: [..]}`.
//!
//! Entries keep the order items were first added (Create's summary is a hash map by item, so
//! its order is the JVM's; nothing the port does depends on it).

use mod_api::{Compound, Host, ItemStack, Tag};

/// `BigItemStack.INF`.
pub const INF: i32 = 1_000_000_000;

/// A stack and a count that may pass the stack size (`BigItemStack`).
#[derive(Clone, Debug, PartialEq)]
pub struct Big {
    pub stack: ItemStack,
    pub count: i32,
}

impl Big {
    pub fn save(&self, host: &dyn Host) -> Compound {
        let mut c = Compound::new();
        c.insert("item_stack".into(), super::package::save(host, Some(&self.stack)));
        c.insert("count".into(), Tag::Int(self.count));
        c
    }

    pub fn load(host: &dyn Host, c: &Compound) -> Option<Big> {
        let stack = super::package::load(host, c.get(&"item_stack".into()))?;
        let count = match c.get(&"count".into()) {
            Some(Tag::Int(i)) => *i,
            _ => 1,
        };
        Some(Big { stack, count })
    }
}

/// Reads a list of `BigItemStack`s.
pub fn load_list(host: &dyn Host, tag: Option<&Tag>) -> Vec<Big> {
    match tag {
        Some(Tag::List(l)) => l
            .iter()
            .filter_map(|t| match t {
                Tag::Compound(c) => Big::load(host, c),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

pub fn save_list(host: &dyn Host, list: &[Big]) -> Tag {
    Tag::List(list.iter().map(|b| Tag::Compound(b.save(host))).collect())
}

/// `ItemStack.isSameItemSameComponents`.
pub fn same(a: &ItemStack, b: &ItemStack) -> bool {
    a.same_item(b) && a.same_components(b)
}

/// `InventorySummary`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Summary {
    pub entries: Vec<Big>,
    pub total: i32,
}

impl Summary {
    /// `add(stack)`: its own count.
    pub fn add_stack(&mut self, host: &dyn Host, stack: &ItemStack) {
        self.add(host, stack, stack.count() as i32);
    }

    /// `add(stack, count)`.
    pub fn add(&mut self, host: &dyn Host, stack: &ItemStack, count: i32) {
        if count == 0 {
            return;
        }
        if self.total < INF {
            self.total += count;
        }
        if let Some(e) = self.entries.iter_mut().find(|e| same(&e.stack, stack)) {
            if e.count < INF {
                e.count += count;
            }
            return;
        }
        let mut s = stack.clone();
        let max = host.max_stack_size(s.item()).unwrap_or(64);
        if s.count() > max {
            let _ = s.set_count(1);
        }
        self.entries.push(Big { stack: s, count });
    }

    /// `getCountOf`.
    pub fn count_of(&self, stack: &ItemStack) -> i32 {
        self.entries.iter().filter(|e| same(&e.stack, stack)).map(|e| e.count).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.iter().all(|e| e.count == 0)
    }

    pub fn save(&self, host: &dyn Host) -> Tag {
        save_list(host, &self.entries)
    }
}

/// `PackageOrderWithCrafts`, read from its NBT.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OrderContext {
    /// `orderedStacks`.
    pub stacks: Vec<Big>,
    /// `orderedCrafts`: each recipe's pattern (its grid slots in order, None for an empty
    /// one) and how many times it is crafted.
    pub crafts: Vec<(Vec<Option<Big>>, i32)>,
}

impl OrderContext {
    pub fn load(host: &dyn Host, tag: &Tag) -> Option<OrderContext> {
        let Tag::Compound(c) = tag else { return None };
        let entries = |c: &Compound| load_list(host, c.get(&"entries".into()));
        if let Some(Tag::Compound(ordered)) = c.get(&"ordered_stacks".into()) {
            let crafts = match c.get(&"ordered_crafts".into()) {
                Some(Tag::List(l)) => l
                    .iter()
                    .filter_map(|t| {
                        let Tag::Compound(e) = t else { return None };
                        let Some(Tag::Compound(p)) = e.get(&"pattern".into()) else { return None };
                        let count = match e.get(&"count".into()) {
                            Some(Tag::Int(i)) => *i,
                            _ => 0,
                        };
                        let pattern = match p.get(&"entries".into()) {
                            Some(Tag::List(l)) => l
                                .iter()
                                .map(|t| match t {
                                    Tag::Compound(c) => Big::load(host, c),
                                    _ => None,
                                })
                                .collect(),
                            _ => Vec::new(),
                        };
                        Some((pattern, count))
                    })
                    .collect(),
                _ => Vec::new(),
            };
            return Some(OrderContext { stacks: entries(ordered), crafts });
        }
        Some(OrderContext { stacks: entries(c), crafts: Vec::new() })
    }

    /// `isEmpty`: no ordered stacks.
    pub fn is_empty(&self) -> bool {
        self.stacks.is_empty()
    }

    /// `hasCraftingInformation`: exactly one recipe.
    pub fn has_crafting_information(&self) -> bool {
        self.crafts.len() == 1
    }

    /// `singleRecipe(pattern)`: a context ordering one craft of `pattern` (no ordered stacks).
    pub fn single_recipe(host: &dyn Host, pattern: &[Option<Big>]) -> Tag {
        let saved: Vec<Tag> = pattern
            .iter()
            .map(|b| match b {
                Some(b) => Tag::Compound(b.save(host)),
                None => {
                    let mut c = Compound::new();
                    c.insert("item_stack".into(), Tag::Compound(Compound::new()));
                    c.insert("count".into(), Tag::Int(1));
                    Tag::Compound(c)
                }
            })
            .collect();
        let mut entries = Compound::new();
        entries.insert("entries".into(), Tag::List(saved));
        let mut craft = Compound::new();
        craft.insert("pattern".into(), Tag::Compound(entries));
        craft.insert("count".into(), Tag::Int(1));
        let mut empty = Compound::new();
        empty.insert("entries".into(), Tag::List(Vec::new()));
        let mut c = Compound::new();
        c.insert("ordered_stacks".into(), Tag::Compound(empty));
        c.insert("ordered_crafts".into(), Tag::List(vec![Tag::Compound(craft)]));
        Tag::Compound(c)
    }
}
