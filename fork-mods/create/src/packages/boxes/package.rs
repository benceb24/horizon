//! The package item (`PackageItem`, `PackageStyles`): a cardboard box holding up to 9 stacks,
//! with an optional address and, for packages of a logistics order, order data.
//!
//! Packages are plain items in the port (no `PackageEntity`): they ride belts, funnels and
//! chutes as items. Their data lives in Create's own data components, so a package made by
//! Java Create reads the same:
//!
//! | Component | NBT | Meaning |
//! |---|---|---|
//! | `create:package_contents` | list of `{slot: int, item: {id, count, components}}` | the 9 slots (`ItemContainerContents`) |
//! | `create:package_address` | string | where it goes (`→ address` in the tooltip) |
//! | `create:package_order_data` | `{order_id, link_index, is_final_link, fragment_index, is_final, order_context?}` | a fragment of an order (`PackageOrderData`) |
//! | `create:package_order_context` | compound | the order a package was made for (`PackageOrderWithCrafts`), kept as it is |
//!
//! The item ids are the styles' (`PackageStyle.getItemId`): `create:cardboard_package_12x12`,
//! `_10x12`, `_10x8`, `_12x10`, and the rare `create:rare_<name>_package`.

use mod_api::{Compound, Host, ItemStack, Tag};

pub const CONTENTS: &str = "create:package_contents";
pub const ADDRESS: &str = "create:package_address";
pub const ORDER_DATA: &str = "create:package_order_data";
pub const ORDER_CONTEXT: &str = "create:package_order_context";

/// The data component types packages use (`AllDataComponents`).
pub const COMPONENTS: &[&str] = &[CONTENTS, ADDRESS, ORDER_DATA, ORDER_CONTEXT];

/// `PackageItem.SLOTS`.
pub const SLOTS: usize = 9;

/// A package style (`PackageStyle`): type, width, height, rigging offset, rare.
pub struct Style {
    pub id: &'static str,
    pub width: u32,
    pub height: u32,
    pub rigging: f32,
    pub rare: bool,
}

const fn rare(id: &'static str) -> Style {
    Style { id, width: 12, height: 10, rigging: 21.0, rare: true }
}

/// `PackageStyles.STYLES`, in Create's order (the first is `getDefaultBox`).
pub const STYLES: &[Style] = &[
    Style { id: "create:cardboard_package_12x12", width: 12, height: 12, rigging: 23.0, rare: false },
    Style { id: "create:cardboard_package_10x12", width: 10, height: 12, rigging: 22.0, rare: false },
    Style { id: "create:cardboard_package_10x8", width: 10, height: 8, rigging: 18.0, rare: false },
    Style { id: "create:cardboard_package_12x10", width: 12, height: 10, rigging: 21.0, rare: false },
    rare("create:rare_creeper_package"),
    rare("create:rare_darcy_package"),
    rare("create:rare_evan_package"),
    rare("create:rare_jinx_package"),
    rare("create:rare_kryppers_package"),
    rare("create:rare_simi_package"),
    rare("create:rare_starlotte_package"),
    rare("create:rare_thunder_package"),
    rare("create:rare_up_package"),
    rare("create:rare_vector_package"),
];

/// `PackageStyles.RARE_CHANCE`: one box in this many is a rare one.
const RARE_CHANCE: u64 = 7500;

/// The style of a package item id.
pub fn style(id: &str) -> Option<&'static Style> {
    STYLES.iter().find(|s| s.id == id)
}

/// `PackageItem.isPackage`.
pub fn is_package(host: &dyn Host, stack: &ItemStack) -> bool {
    style(&stack.item().id(host)).is_some()
}

/// `canFitInsideContainerItems`: shulker boxes and packages don't go into packages (a packager
/// packs one of them alone, as `bulky`).
pub fn bulky(host: &dyn Host, stack: &ItemStack) -> bool {
    let id = stack.item().id(host);
    id.ends_with("shulker_box") || style(&id).is_some()
}

fn next_random(seed: u64) -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static STATE: AtomicU64 = AtomicU64::new(0x9E37_79B9_7F4A_7C15);
    let mut x = STATE.load(Ordering::Relaxed) ^ seed.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    STATE.store(x, Ordering::Relaxed);
    x
}

/// `PackageStyles.getRandomBox`: a standard box, or one time in 7500 a rare one. `seed` stirs
/// the picker (any number: Create's picker is an unseeded `Random`).
pub fn random_box(host: &dyn Host, seed: u64) -> Option<ItemStack> {
    let r = next_random(seed);
    let rare = r % RARE_CHANCE == 0;
    let pool: Vec<&Style> = STYLES.iter().filter(|s| s.rare == rare).collect();
    let pick = pool[((r >> 20) % pool.len() as u64) as usize];
    let mut nbt = Compound::new();
    nbt.insert("id".into(), Tag::String(pick.id.into()));
    nbt.insert("count".into(), Tag::Int(1));
    ItemStack::from_nbt(host, &nbt)
}

fn patch(stack: &ItemStack) -> Compound {
    stack.components().map(|c| c.as_nbt().clone()).unwrap_or_default()
}

fn component<'a>(patch: &'a Compound, id: &str) -> Option<&'a Tag> {
    patch.get(&id.into())
}

fn set_component(stack: &mut ItemStack, id: &str, value: Option<Tag>) {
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

/// `ItemHelper.containerContentsFromHandler`: the slots as `ItemContainerContents`.
fn contents_tag(host: &dyn Host, slots: &[Option<ItemStack>]) -> Tag {
    let list = slots
        .iter()
        .enumerate()
        .filter_map(|(i, s)| {
            let item = s.as_ref()?.to_nbt(host)?;
            let mut e = Compound::new();
            e.insert("slot".into(), Tag::Int(i as i32));
            e.insert("item".into(), Tag::Compound(item));
            Some(Tag::Compound(e))
        })
        .collect();
    Tag::List(list)
}

/// `ItemHandlerHelper.insertItemStacked` into `slots` (each holds up to the item's own stack
/// size, at most 64): equal stacks first, then empty slots in order. What didn't fit.
pub fn insert_stacked(host: &dyn Host, slots: &mut [Option<ItemStack>], stack: ItemStack) -> Option<ItemStack> {
    let max = host.max_stack_size(stack.item()).unwrap_or(64).clamp(1, 64);
    let mut left = stack.count();
    for slot in slots.iter_mut() {
        if left == 0 {
            break;
        }
        if let Some(here) = slot.as_mut()
            && here.is_stackable_with(&stack)
        {
            let room = max.saturating_sub(here.count());
            let n = room.min(left);
            if n > 0 && here.grow(n).is_ok() {
                left -= n;
            }
        }
    }
    for slot in slots.iter_mut() {
        if left == 0 {
            break;
        }
        if slot.is_none() {
            let n = max.min(left);
            let mut s = stack.clone();
            if s.set_count(n).is_ok() {
                *slot = Some(s);
                left -= n;
            }
        }
    }
    if left == 0 {
        return None;
    }
    let mut rest = stack;
    let _ = rest.set_count(left);
    Some(rest)
}

/// `PackageItem.containing(stacks)`: a random box holding `items` (stacked into 9 slots; what
/// doesn't fit is lost, as in Create).
pub fn make(host: &dyn Host, items: &[ItemStack], seed: u64) -> Option<ItemStack> {
    let mut slots: Vec<Option<ItemStack>> = vec![None; SLOTS];
    for s in items {
        let _ = insert_stacked(host, &mut slots, s.clone());
    }
    containing(host, &slots, seed)
}

/// `PackageItem.containing(handler)`: a random box holding these slots as they are.
pub fn containing(host: &dyn Host, slots: &[Option<ItemStack>], seed: u64) -> Option<ItemStack> {
    let mut b = random_box(host, seed)?;
    set_component(&mut b, CONTENTS, Some(contents_tag(host, slots)));
    Some(b)
}

/// `PackageItem.getContents`: the 9 slots of a package.
pub fn contents(host: &dyn Host, stack: &ItemStack) -> Vec<Option<ItemStack>> {
    let mut out: Vec<Option<ItemStack>> = vec![None; SLOTS];
    let p = patch(stack);
    if let Some(Tag::List(list)) = component(&p, CONTENTS) {
        for e in list {
            let Tag::Compound(e) = e else { continue };
            let slot = match e.get(&"slot".into()) {
                Some(Tag::Int(i)) => *i,
                Some(Tag::Byte(b)) => *b as i32,
                Some(Tag::Short(s)) => *s as i32,
                _ => continue,
            };
            if let (Some(cell), Some(Tag::Compound(item))) = (out.get_mut(slot.max(0) as usize), e.get(&"item".into())) {
                *cell = ItemStack::from_nbt(host, item);
            }
        }
    }
    out
}

/// The package's non-empty stacks (`ItemHelper.getNonEmptyStacks(getContents(box))`).
pub fn items(host: &dyn Host, stack: &ItemStack) -> Vec<ItemStack> {
    contents(host, stack).into_iter().flatten().collect()
}

/// `PackageItem.getAddress`: "" without one.
pub fn address(stack: &ItemStack) -> String {
    match component(&patch(stack), ADDRESS) {
        Some(Tag::String(s)) => s.to_string_lossy(),
        _ => String::new(),
    }
}

/// Whether it has an address component (`stack.has(PACKAGE_ADDRESS)`).
pub fn has_address(stack: &ItemStack) -> bool {
    component(&patch(stack), ADDRESS).is_some()
}

/// `PackageItem.addAddress` (Some) or `clearAddress` (None).
pub fn set_address(stack: &mut ItemStack, address: Option<&str>) {
    set_component(stack, ADDRESS, address.map(|a| Tag::String(a.into())));
}

/// `PackageItem.matchAddress(boxAddress, address)`.
pub fn match_address(box_address: &str, address: &str) -> bool {
    if address.trim().is_empty() {
        return box_address.trim().is_empty();
    }
    if address == "*" || box_address == "*" || address == box_address {
        return true;
    }
    super::glob::matches(address, box_address) || super::glob::matches(box_address, address)
}

/// `PackageOrderData`: which fragment of which order a package is.
#[derive(Clone, Debug, PartialEq)]
pub struct OrderData {
    pub order_id: i32,
    pub link_index: i32,
    pub is_final_link: bool,
    pub fragment_index: i32,
    pub is_final: bool,
    /// `PackageOrderWithCrafts`, kept as its NBT.
    pub order_context: Option<Tag>,
}

fn int(c: &Compound, k: &str) -> i32 {
    match c.get(&k.into()) {
        Some(Tag::Int(i)) => *i,
        Some(Tag::Byte(b)) => *b as i32,
        Some(Tag::Short(s)) => *s as i32,
        Some(Tag::Long(l)) => *l as i32,
        _ => 0,
    }
}

fn flag(c: &Compound, k: &str) -> bool {
    matches!(c.get(&k.into()), Some(Tag::Byte(b)) if *b != 0)
}

/// The package's order data, if it is a fragment of an order (`hasOrderData`).
pub fn order(stack: &ItemStack) -> Option<OrderData> {
    let Some(Tag::Compound(c)) = component(&patch(stack), ORDER_DATA).cloned() else {
        return None;
    };
    Some(OrderData {
        order_id: int(&c, "order_id"),
        link_index: int(&c, "link_index"),
        is_final_link: flag(&c, "is_final_link"),
        fragment_index: int(&c, "fragment_index"),
        is_final: flag(&c, "is_final"),
        order_context: c.get(&"order_context".into()).cloned(),
    })
}

/// `PackageItem.setOrder`.
pub fn set_order(stack: &mut ItemStack, order: &OrderData) {
    let mut c = Compound::new();
    c.insert("order_id".into(), Tag::Int(order.order_id));
    c.insert("link_index".into(), Tag::Int(order.link_index));
    c.insert("is_final_link".into(), Tag::Byte(order.is_final_link as i8));
    c.insert("fragment_index".into(), Tag::Int(order.fragment_index));
    c.insert("is_final".into(), Tag::Byte(order.is_final as i8));
    if let Some(ctx) = &order.order_context {
        c.insert("order_context".into(), ctx.clone());
    }
    set_component(stack, ORDER_DATA, Some(Tag::Compound(c)));
}

/// `PackageItem.getOrderId`: -1 without order data.
pub fn order_id(stack: &ItemStack) -> i32 {
    order(stack).map_or(-1, |o| o.order_id)
}

/// `PackageItem.getOrderContext`: the order data's context, else the separate component.
pub fn order_context(stack: &ItemStack) -> Option<Tag> {
    match order(stack) {
        Some(o) => o.order_context,
        None => component(&patch(stack), ORDER_CONTEXT).cloned(),
    }
}

/// `PackageItem.addOrderContext`.
pub fn set_order_context(stack: &mut ItemStack, context: Tag) {
    set_component(stack, ORDER_CONTEXT, Some(context));
}

/// The item keys of the packages and filter items, for decoding stacks where no host is at
/// hand (a removed block's drops).
static KEYS: std::sync::OnceLock<Vec<(String, mod_api::ItemKey)>> = std::sync::OnceLock::new();

/// Remembers the keys of `ids` (in `register`).
pub fn remember_keys(registrar: &mut dyn mod_api::Registrar, ids: &[&str]) {
    let keys = ids.iter().map(|id| (id.to_string(), registrar.item_key(id))).collect();
    let _ = KEYS.set(keys);
}

/// `ItemStack.parseOptional` without a host, for the items [`remember_keys`] knows.
pub fn load_known(tag: Option<&Tag>) -> Option<ItemStack> {
    let Some(Tag::Compound(c)) = tag else { return None };
    let Some(Tag::String(id)) = c.get(&"id".into()) else { return None };
    let id = id.to_string_lossy();
    let key = KEYS.get()?.iter().find(|(k, _)| *k == id)?.1;
    let count = match c.get(&"count".into()) {
        Some(Tag::Int(n)) => (*n).max(1) as u32,
        Some(Tag::Byte(n)) => (*n).max(1) as u32,
        _ => 1,
    };
    let mut stack = ItemStack::new(key, count)?;
    if let Some(Tag::Compound(patch)) = c.get(&"components".into()) {
        stack.set_components(patch.clone()).ok()?;
    }
    Some(stack)
}

/// The stack as Create saves it (`ItemStack.saveOptional`): `{}` for none.
pub fn save(host: &dyn Host, stack: Option<&ItemStack>) -> Tag {
    Tag::Compound(stack.and_then(|s| s.to_nbt(host)).unwrap_or_default())
}

/// `ItemStack.parseOptional`.
pub fn load(host: &dyn Host, tag: Option<&Tag>) -> Option<ItemStack> {
    match tag {
        Some(Tag::Compound(c)) if !c.is_empty() => ItemStack::from_nbt(host, c),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::match_address;

    #[test]
    fn addresses_match_like_create() {
        assert!(match_address("", ""));
        assert!(!match_address("Peter", ""));
        assert!(match_address("Peter", "*"));
        assert!(match_address("*", "Albert"));
        assert!(match_address("Peter", "Pe*"));
        assert!(match_address("Pe*", "Peter"));
        assert!(!match_address("Peter", "Albert"));
    }
}
