//! Item stacks by id, tag checks through the host, slot arithmetic, chance rolls, and the item
//! list clients draw (block entities send their stacks as `{id, count}` in their update tag: a
//! client's copy has no item slots).

use mod_api::{Compound, Host, Identifier, ItemResource, ItemStack, Tag};

use super::recipes::{Output, TagCheck};

pub fn ident(id: &str) -> Option<Identifier> {
    let (ns, path) = id.split_once(':').unwrap_or(("minecraft", id));
    Identifier::from_parts(ns, path).ok()
}

pub fn item_id(host: &dyn Host, stack: &ItemStack) -> String {
    stack.item().id(host)
}

pub fn stack_of(host: &dyn Host, id: &str, count: u32) -> Option<ItemStack> {
    if id.contains('|') {
        return super::assembly::decode(host, id, count);
    }
    ItemStack::new(host.item_key(&ident(id)?)?, count)
}

/// Tag membership through the host's merged tags.
pub struct HostTags<'a>(pub &'a dyn Host);

impl TagCheck for HostTags<'_> {
    fn item_in_tag(&self, item: &str, tag: &str) -> bool {
        let (Some(registry), Some(id)) = (ident("minecraft:item"), ident(item)) else {
            return false;
        };
        let entry = mod_api::RegistryEntry::new(registry, id);
        self.0.registry_entry_in_tag(&entry, tag).unwrap_or(false)
    }
}

/// A small deterministic random source for chance outputs (`rollResults`).
pub struct Rng(u64);

impl Rng {
    /// The seed goes through SplitMix64's finalizer first: the callers' seeds (positions, game
    /// times, a counter) differ in a few low bits, and xorshift's first draws from such seeds all
    /// came out near 0.86 (every sequenced assembly rolled a scrap result).
    pub fn new(seed: u64) -> Rng {
        let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        // xorshift never leaves 0.
        Rng(if z == 0 { 0x9E37_79B9_7F4A_7C15 } else { z })
    }

    pub fn next_f32(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
}

/// `ProcessingOutput.rollOutput` for each output: a chance below 1 is rolled per item.
pub fn roll(results: &[Output], rng: &mut Rng) -> Vec<(String, u32)> {
    let mut out = Vec::new();
    for r in results {
        let mut count = r.count;
        if r.chance < 1.0 {
            count = (0..r.count).filter(|_| rng.next_f32() < r.chance).count() as u32;
        }
        if count > 0 {
            out.push((r.item.clone(), count));
        }
    }
    out
}

/// Put `stack` into `slots[range]`, merging with equal stacks first; what doesn't fit is returned.
pub fn insert(
    _host: &dyn Host,
    slots: &mut [Option<ItemStack>],
    range: std::ops::Range<usize>,
    mut stack: ItemStack,
) -> Option<ItemStack> {
    let max: u32 = 64;
    for i in range.clone() {
        if let Some(existing) = &mut slots[i]
            && existing.item() == stack.item()
            && ItemResource::of(existing) == ItemResource::of(&stack)
        {
            let room = max.saturating_sub(existing.count());
            let moved = room.min(stack.count());
            if moved > 0 {
                let _ = existing.set_count(existing.count() + moved);
                if moved == stack.count() {
                    return None;
                }
                let _ = stack.set_count(stack.count() - moved);
            }
        }
    }
    for i in range {
        if slots[i].is_none() {
            slots[i] = Some(stack);
            return None;
        }
    }
    Some(stack)
}

/// Whether all of `stacks` fit into `slots[range]` (checked on a copy).
pub fn fits(
    host: &dyn Host,
    slots: &[Option<ItemStack>],
    range: std::ops::Range<usize>,
    stacks: &[ItemStack],
) -> bool {
    let mut copy = slots.to_vec();
    stacks
        .iter()
        .all(|s| insert(host, &mut copy, range.clone(), s.clone()).is_none())
}

pub const DISPLAY: &str = "Display";

/// The stacks for clients, as `[{id, count}]`.
pub fn display(host: &dyn Host, slots: &[Option<ItemStack>]) -> Tag {
    Tag::List(
        slots
            .iter()
            .map(|s| {
                let mut c = Compound::new();
                if let Some(s) = s {
                    c.insert("id".into(), Tag::String(item_id(host, s).as_str().into()));
                    c.insert("count".into(), Tag::Int(s.count() as i32));
                }
                Tag::Compound(c)
            })
            .collect(),
    )
}

/// Read the stacks back on a client.
pub fn read_display(host: &dyn Host, nbt: &Compound) -> Vec<Option<ItemStack>> {
    let Some(Tag::List(list)) = nbt.get(&DISPLAY.into()) else {
        return Vec::new();
    };
    list.iter()
        .map(|t| {
            let Tag::Compound(c) = t else { return None };
            let Some(Tag::String(id)) = c.get(&"id".into()) else {
                return None;
            };
            let count = match c.get(&"count".into()) {
                Some(Tag::Int(n)) => *n as u32,
                _ => 1,
            };
            stack_of(host, &id.to_string_lossy(), count)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::Rng;

    #[test]
    fn first_draws_from_nearby_seeds_spread_over_the_range() {
        // Seeds as `assembly::step_for` makes them: a counter stepping by 0x9E37.
        let draws: Vec<f32> = (0..1000u64)
            .map(|k| Rng::new(1 + k * 0x9E37).next_f32())
            .collect();
        let below = draws.iter().filter(|d| **d < 120.0 / 148.0).count();
        // Create's precision mechanism comes out 120 times in 148: about 811 in 1000.
        assert!((750..870).contains(&below), "{below} of 1000 under 120/148");
        assert!(draws.iter().all(|d| (0.0..1.0).contains(d)));
    }
}
