//! Filters (`FilteringBehaviour`, `FilterItemStack`): the stack a block entity keeps under
//! `Filter`. An empty filter lets everything through; a plain item lets that item through
//! (`ItemHelper.sameItem`); a list filter (`create:filter`) tests its items, optionally with
//! their components, as a whitelist or blacklist; an attribute filter (`create:attribute_filter`)
//! tests its attributes in its whitelist mode.
//!
//! Attributes ported: in_tag, added_by, placeable, consumable, enchanted, renamed, damaged,
//! badly_damaged, not_stackable, has_name. The rest test false.

use mod_api::{Compound, FluidStack, Host, HostTransaction, ItemStack, LevelRef, ServerHost, Tag};

pub const FILTER: &str = "Filter";
pub const AMOUNT: &str = "FilterAmount";
pub const UP_TO: &str = "UpTo";

/// The data component types Create's filters keep their settings in.
pub const COMPONENTS: &[&str] = &[
    "create:filter_items",
    "create:filter_items_respect_nbt",
    "create:filter_items_blacklist",
    "create:attribute_filter_whitelist_mode",
    "create:attribute_filter_matched_attributes",
];

fn s(t: Option<&Tag>) -> Option<String> {
    match t? {
        Tag::String(s) => Some(s.to_string_lossy()),
        _ => None,
    }
}

fn truthy(t: Option<&Tag>) -> bool {
    match t {
        Some(Tag::Byte(b)) => *b != 0,
        Some(Tag::Int(i)) => *i != 0,
        _ => false,
    }
}

/// A stack's saved form (`{id, count, components}`).
fn saved(host: &dyn Host, stack: &ItemStack) -> Compound {
    stack.to_nbt(host).unwrap_or_default()
}

fn components(c: &Compound) -> Compound {
    match c.get(&"components".into()) {
        Some(Tag::Compound(c)) => c.clone(),
        _ => Compound::new(),
    }
}

/// The filter stack of the block entity at `pos`, None when empty.
pub fn of(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<Compound> {
    let data = host.block_entity(level, pos)?.data(host)?;
    of_nbt(&data)
}

/// The filter stack kept in block entity data.
pub fn of_nbt(nbt: &Compound) -> Option<Compound> {
    match nbt.get(&FILTER.into()) {
        Some(Tag::Compound(c)) if s(c.get(&"id".into())).is_some_and(|i| i != "minecraft:air") => {
            Some(c.clone())
        }
        _ => None,
    }
}

/// `FilteringBehaviour.test` for the block entity at `pos` (true without one or without a filter).
pub fn accepts(host: &dyn Host, level: LevelRef, pos: [i32; 3], stack: &ItemStack) -> bool {
    match of(host, level, pos) {
        Some(f) => test(host, &f, stack),
        None => true,
    }
}

/// `FilterItemStack.test(world, stack)`.
pub fn test(host: &dyn Host, filter: &Compound, stack: &ItemStack) -> bool {
    let item = saved(host, stack);
    test_saved(host, filter, &item, false)
}

/// A fluid filter reads the fluid inside the selected item. List filters apply their
/// own component matching and blacklist settings to their entries.
pub fn test_fluid(host: &mut dyn ServerHost, filter: &Compound, fluid: &FluidStack) -> bool {
    test_fluid_entry(host, filter, fluid, false)
}

fn test_fluid_entry(
    host: &mut dyn ServerHost,
    filter: &Compound,
    fluid: &FluidStack,
    respect_components: bool,
) -> bool {
    let id = s(filter.get(&"id".into())).unwrap_or_default();
    if id == "create:filter" {
        let comps = components(filter);
        let respect = truthy(comps.get(&"create:filter_items_respect_nbt".into()));
        let blacklist = truthy(comps.get(&"create:filter_items_blacklist".into()));
        let matched = match comps.get(&"create:filter_items".into()) {
            Some(Tag::List(entries)) => entries.iter().any(|entry| {
                let Tag::Compound(entry) = entry else { return false };
                let Some(Tag::Compound(item)) = entry.get(&"item".into()) else { return false };
                test_fluid_entry(host, item, fluid, respect)
            }),
            _ => false,
        };
        return matched != blacklist;
    }
    let Some(item) = ItemStack::from_nbt(host, filter) else {
        return false;
    };
    let contained = crate::fluids::drain::empty_container(host, &item)
        .map(|(fluid, _)| fluid)
        .or_else(|| {
            host.transaction(|host, tx| {
                let fluid = host.scratch_stack(tx, item).ok().flatten().and_then(|place| {
                    mod_api::fluid_util::first_stack_contained(host, &place)
                });
                Err::<(), _>(fluid)
            }).unwrap_err()
        });
    contained.is_some_and(|contained| {
        if respect_components {
            contained.same_fluid_same_components(fluid)
        } else {
            contained.key() == fluid.key()
        }
    })
}

fn test_saved(host: &dyn Host, filter: &Compound, item: &Compound, match_nbt: bool) -> bool {
    let id = s(filter.get(&"id".into())).unwrap_or_default();
    let comps = components(filter);
    match id.as_str() {
        "create:filter" => {
            let respect = truthy(comps.get(&"create:filter_items_respect_nbt".into()));
            let blacklist = truthy(comps.get(&"create:filter_items_blacklist".into()));
            let entries = match comps.get(&"create:filter_items".into()) {
                Some(Tag::List(l)) => l.clone(),
                _ => Vec::new(),
            };
            for e in entries {
                let Tag::Compound(e) = e else { continue };
                let Some(Tag::Compound(inner)) = e.get(&"item".into()) else {
                    continue;
                };
                if test_saved(host, inner, item, respect) {
                    return !blacklist;
                }
            }
            blacklist
        }
        "create:attribute_filter" => attributes(host, &comps, item),
        "create:package_filter" => ItemStack::from_nbt(host, item)
            .is_some_and(|stack| crate::packages::boxes::package_filter::test(host, filter, &stack)),
        _ => {
            if s(item.get(&"id".into())).as_deref() != Some(id.as_str()) {
                return false;
            }
            !match_nbt || components(filter) == components(item)
        }
    }
}

fn attributes(host: &dyn Host, comps: &Compound, item: &Compound) -> bool {
    let mode = s(comps.get(&"create:attribute_filter_whitelist_mode".into()))
        .unwrap_or_else(|| "whitelist_disj".into());
    let entries = match comps.get(&"create:attribute_filter_matched_attributes".into()) {
        Some(Tag::List(l)) => l.clone(),
        _ => Vec::new(),
    };
    for e in entries {
        let Tag::Compound(e) = e else { continue };
        let Some(Tag::Compound(attr)) = e.get(&"attribute".into()) else {
            continue;
        };
        let inverted = truthy(e.get(&"inverted".into()));
        let matches = applies(host, attr, item) != inverted;
        match (matches, mode.as_str()) {
            (true, "blacklist") => return false,
            (true, "whitelist_conj") => continue,
            (true, _) => return true,
            (false, "whitelist_conj") => return false,
            (false, _) => continue,
        }
    }
    mode != "whitelist_disj"
}

/// `ItemAttribute.appliesTo` for the attributes ported.
fn applies(host: &dyn Host, attr: &Compound, item: &Compound) -> bool {
    let kind = s(attr.get(&"type".into())).unwrap_or_default();
    let value = s(attr.get(&"value".into()));
    let id = s(item.get(&"id".into())).unwrap_or_default();
    let comps = components(item);
    let has = |k: &str| comps.get(&k.into()).is_some();
    match kind.trim_start_matches("create:") {
        "in_tag" => value.is_some_and(|t| {
            crate::processing::recipes::TagCheck::item_in_tag(
                &crate::processing::items::HostTags(host),
                &id,
                t.trim_start_matches('#'),
            )
        }),
        "added_by" => value.is_some_and(|ns| id.split(':').next() == Some(ns.as_str())),
        "placeable" => {
            host.block_key(&id).is_some()
        }
        "consumable" => has("minecraft:food"),
        "enchanted" => has("minecraft:enchantments"),
        "renamed" => has("minecraft:custom_name"),
        "damaged" => {
            matches!(comps.get(&"minecraft:damage".into()), Some(Tag::Int(d)) if *d > 0)
        }
        "badly_damaged" => {
            let d = match comps.get(&"minecraft:damage".into()) {
                Some(Tag::Int(d)) => *d,
                _ => 0,
            };
            let max = match comps.get(&"minecraft:max_damage".into()) {
                Some(Tag::Int(m)) => *m,
                _ => 0,
            };
            d > 0 && max > 0 && d as f32 / max as f32 > 0.75
        }
        "not_stackable" => {
            matches!(comps.get(&"minecraft:max_stack_size".into()), Some(Tag::Int(1)))
        }
        "has_name" => {
            has("minecraft:custom_name")
                && value.is_none_or(|v| {
                    s(comps.get(&"minecraft:custom_name".into()))
                        .is_some_and(|n| n.contains(&v))
                })
        }
        _ => false,
    }
}

/// `FilteringBehaviour.getAmount` and `upTo`: how many a filter asks for at a time (64 up to
/// when not set).
pub fn amount(nbt: &Compound) -> (u32, bool) {
    let count = crate::kinetics::world::get_i32(nbt, AMOUNT);
    if count <= 0 {
        return (64, true);
    }
    (count as u32, crate::kinetics::world::get_bool(nbt, UP_TO))
}
