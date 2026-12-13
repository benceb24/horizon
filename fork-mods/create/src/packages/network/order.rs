//! Orders (`PackageOrder`, `PackageOrderWithCrafts`) and a programmed requester's item data
//! (`AutoRequestData`, the `create:auto_request_data` component).
//!
//! NBT as Create's codecs write them:
//! - `PackageOrderWithCrafts`: `{ordered_stacks: {entries: [BigItemStack]}, ordered_crafts:
//!   [{pattern: {entries: [..]}, count}]}` (read also from the older `{entries: [..]}`).
//! - `AutoRequestData`: `{encoded_request, encoded_target_address, target_offset: [x, y, z],
//!   target_dim, is_valid}`.

use mod_api::{Compound, Host, ItemStack, Tag};

use crate::packages::boxes::summary::{Big, OrderContext, Summary};

pub const AUTO_REQUEST_DATA: &str = "create:auto_request_data";

/// `PackageOrderWithCrafts`: the stacks ordered and the recipes they are for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Order {
    pub stacks: Vec<Big>,
    /// `orderedCrafts`: each pattern (grid slots, None for an empty one) and its count.
    pub crafts: Vec<(Vec<Option<Big>>, i32)>,
}

fn entries(host: &dyn Host, list: &[Big]) -> Tag {
    let mut c = Compound::new();
    c.insert("entries".into(), Tag::List(list.iter().map(|b| Tag::Compound(b.save(host))).collect()));
    Tag::Compound(c)
}

impl Order {
    /// `PackageOrderWithCrafts.simple(stacks)`.
    pub fn simple(stacks: Vec<Big>) -> Order {
        Order { stacks, crafts: Vec::new() }
    }

    pub fn is_empty(&self) -> bool {
        self.stacks.is_empty()
    }

    pub fn load(host: &dyn Host, tag: Option<&Tag>) -> Order {
        match tag.and_then(|t| OrderContext::load(host, t)) {
            Some(c) => Order { stacks: c.stacks, crafts: c.crafts },
            None => Order::default(),
        }
    }

    /// The codec's form (`ordered_stacks`, `ordered_crafts`): also the context packages carry.
    pub fn save_context(&self, host: &dyn Host) -> Tag {
        let crafts = self
            .crafts
            .iter()
            .map(|(pattern, count)| {
                let list: Vec<Tag> = pattern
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
                let mut p = Compound::new();
                p.insert("entries".into(), Tag::List(list));
                let mut c = Compound::new();
                c.insert("pattern".into(), Tag::Compound(p));
                c.insert("count".into(), Tag::Int(*count));
                Tag::Compound(c)
            })
            .collect();
        let mut c = Compound::new();
        c.insert("ordered_stacks".into(), entries(host, &self.stacks));
        c.insert("ordered_crafts".into(), Tag::List(crafts));
        Tag::Compound(c)
    }

    /// `orderedStacksMatchOrderedRecipes`: the stacks are exactly the recipes' ingredients.
    pub fn stacks_match_recipes(&self, host: &dyn Host) -> bool {
        if self.crafts.is_empty() {
            return false;
        }
        let mut stacks = Summary::default();
        let mut crafts = Summary::default();
        for b in &self.stacks {
            stacks.add(host, &b.stack, b.count);
        }
        for (pattern, count) in &self.crafts {
            for b in pattern.iter().flatten() {
                crafts.add(host, &b.stack, b.count * count);
            }
        }
        stacks.entries.len() == crafts.entries.len() && stacks.entries.iter().all(|b| crafts.count_of(&b.stack) == b.count)
    }

    /// The stacks merged by kind (`InventorySummary` of the order).
    pub fn summary(&self, host: &dyn Host) -> Summary {
        let mut s = Summary::default();
        for b in &self.stacks {
            s.add(host, &b.stack, b.count);
        }
        s
    }
}

/// `AutoRequestData`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AutoRequest {
    pub order: Order,
    pub address: String,
    pub target_offset: [i32; 3],
    pub target_dim: String,
    pub valid: bool,
}

fn patch(stack: &ItemStack) -> Compound {
    stack.components().map(|c| c.as_nbt().clone()).unwrap_or_default()
}

/// Sets (Some) or removes (None) a data component of `stack`.
pub fn set_component(stack: &mut ItemStack, id: &str, value: Option<Tag>) {
    let mut p = patch(stack);
    match value {
        Some(v) => {
            p.insert(id.into(), v);
        }
        None => {
            p.remove(&id.into());
        }
    }
    let _ = stack.set_components(p);
}

pub fn component(stack: &ItemStack, id: &str) -> Option<Tag> {
    patch(stack).get(&id.into()).cloned()
}

impl AutoRequest {
    pub fn read(host: &dyn Host, stack: &ItemStack) -> Option<AutoRequest> {
        let Tag::Compound(c) = component(stack, AUTO_REQUEST_DATA)? else { return None };
        Some(AutoRequest::load(host, &c))
    }

    /// The codec's compound (a table cloth's `RequestData`).
    pub fn load(host: &dyn Host, c: &Compound) -> AutoRequest {
        let string = |k: &str| match c.get(&k.into()) {
            Some(Tag::String(s)) => s.to_string_lossy(),
            _ => String::new(),
        };
        let target_offset = match c.get(&"target_offset".into()) {
            Some(Tag::IntArray(v)) if v.len() == 3 => [v[0], v[1], v[2]],
            _ => [0, 0, 0],
        };
        AutoRequest {
            order: Order::load(host, c.get(&"encoded_request".into())),
            address: string("encoded_target_address"),
            target_offset,
            target_dim: string("target_dim"),
            valid: matches!(c.get(&"is_valid".into()), Some(Tag::Byte(b)) if *b != 0),
        }
    }

    pub fn save(&self, host: &dyn Host) -> Tag {
        let mut c = Compound::new();
        c.insert("encoded_request".into(), self.order.save_context(host));
        c.insert("encoded_target_address".into(), Tag::String(self.address.as_str().into()));
        c.insert("target_offset".into(), Tag::IntArray(self.target_offset.to_vec()));
        c.insert("target_dim".into(), Tag::String(self.target_dim.as_str().into()));
        c.insert("is_valid".into(), Tag::Byte(self.valid as i8));
        Tag::Compound(c)
    }

    /// `writeToItem(BlockPos.ZERO, stack)`.
    pub fn write_to(&self, host: &dyn Host, stack: &mut ItemStack) {
        set_component(stack, AUTO_REQUEST_DATA, Some(self.save(host)));
    }
}
