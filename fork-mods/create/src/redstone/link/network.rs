//! `RedstoneLinkNetworkHandler`: links meet by frequency (two items) and range.
//!
//! Create keeps the network in memory and rebuilds it as link block entities load
//! (`LinkBehaviour.initialize` / `unload`); the port does the same: every link block entity reports
//! itself each tick ([`Network::report`]), so a link that unloads or is removed drops out, and the
//! links' own data (frequencies, mode, strengths, in the block entity) is what a reload keeps.

use std::collections::HashMap;

/// One frequency slot (`RedstoneLinkNetworkHandler.Frequency`): two stacks are the same
/// frequency when they are the same item with the same dye colour (`DYED_COLOR`, -1 for none);
/// the empty slot is a frequency too (`Frequency.EMPTY`).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct Frequency {
    /// The item id, empty for the empty slot.
    pub item: String,
    pub color: i32,
}

impl Frequency {
    pub fn empty() -> Self {
        Frequency { item: String::new(), color: -1 }
    }
}

/// The network key (`Couple<Frequency>`): first and last slot, in order.
pub type Key = (Frequency, Frequency);

/// `AllConfigs.server().logistics.linkRange` (default 256).
pub const RANGE: i32 = 256;

/// `Vec3i.closerThan(other, range)`: the squared distance between the two block positions is
/// below `range²`.
pub fn within_range(a: [i32; 3], b: [i32; 3]) -> bool {
    let d: i64 = (0..3).map(|i| i64::from(a[i] - b[i]).pow(2)).sum();
    d < i64::from(RANGE) * i64::from(RANGE)
}

/// A member of a network this tick (`IRedstoneLinkable`).
#[derive(Clone, Debug)]
pub struct Member {
    pub pos: [i32; 3],
    pub key: Key,
    /// `isListening`: a receiver.
    pub listening: bool,
    /// `getTransmittedStrength` (0 for receivers).
    pub strength: i32,
}

/// The links of one level that reported this tick, by key.
#[derive(Default)]
pub struct Network {
    by_key: HashMap<Key, Vec<Member>>,
}

impl Network {
    pub fn report(&mut self, member: Member) {
        self.by_key.entry(member.key.clone()).or_default().push(member);
    }

    pub fn is_empty(&self) -> bool {
        self.by_key.is_empty()
    }

    /// The strength each receiver hears (`updateNetworkOf` → `setReceivedStrength`): the
    /// strongest transmitter of its key within range, 0 with none. Create computes it from the
    /// link that changed and hands the same value to every receiver in that link's range; asked
    /// from each receiver, the answer is the same wherever all of a network's links are within
    /// range of each other, and never reaches past the range where they are not.
    pub fn received(&self) -> Vec<([i32; 3], i32)> {
        let mut out = Vec::new();
        for members in self.by_key.values() {
            for r in members.iter().filter(|m| m.listening) {
                let power = members
                    .iter()
                    .filter(|t| !t.listening && within_range(r.pos, t.pos))
                    .map(|t| t.strength)
                    .max()
                    .unwrap_or(0)
                    .clamp(0, 15);
                out.push((r.pos, power));
            }
        }
        out
    }

    /// The strongest transmitter of `key` within range of `pos` (what a receiver there would
    /// hear), or of the whole level with `pos` None (`hasAnyLoadedPower` asks for > 0).
    pub fn power(&self, key: &Key, pos: Option<[i32; 3]>) -> i32 {
        self.by_key.get(key).map_or(0, |members| {
            members
                .iter()
                .filter(|t| !t.listening && pos.is_none_or(|p| within_range(p, t.pos)))
                .map(|t| t.strength)
                .max()
                .unwrap_or(0)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn freq(item: &str) -> Frequency {
        Frequency { item: item.into(), color: -1 }
    }

    fn member(pos: [i32; 3], a: &str, b: &str, listening: bool, strength: i32) -> Member {
        Member { pos, key: (freq(a), freq(b)), listening, strength }
    }

    fn heard(n: &Network, pos: [i32; 3]) -> i32 {
        n.received().into_iter().find(|(p, _)| *p == pos).map(|(_, s)| s).unwrap()
    }

    #[test]
    fn same_two_items_carry_the_signal() {
        let mut n = Network::default();
        n.report(member([0, 0, 0], "minecraft:dirt", "minecraft:stone", false, 13));
        n.report(member([30, 0, 0], "minecraft:dirt", "minecraft:stone", true, 0));
        n.report(member([0, 0, 30], "minecraft:stone", "minecraft:dirt", true, 0));
        n.report(member([0, 30, 0], "minecraft:dirt", "minecraft:dirt", true, 0));
        assert_eq!(heard(&n, [30, 0, 0]), 13);
        // The slots are ordered: swapped items are another frequency.
        assert_eq!(heard(&n, [0, 0, 30]), 0);
        assert_eq!(heard(&n, [0, 30, 0]), 0);
    }

    #[test]
    fn range_is_strictly_below_256_blocks() {
        let mut n = Network::default();
        n.report(member([0, 64, 0], "", "", false, 15));
        n.report(member([255, 64, 0], "", "", true, 0));
        n.report(member([256, 64, 0], "", "", true, 0));
        assert_eq!(heard(&n, [255, 64, 0]), 15);
        assert_eq!(heard(&n, [256, 64, 0]), 0);
    }

    #[test]
    fn strongest_transmitter_wins() {
        let mut n = Network::default();
        n.report(member([0, 0, 0], "a", "b", false, 4));
        n.report(member([2, 0, 0], "a", "b", false, 11));
        n.report(member([1, 0, 0], "a", "b", true, 0));
        assert_eq!(heard(&n, [1, 0, 0]), 11);
    }

    #[test]
    fn dye_colour_is_part_of_the_frequency() {
        let red = Frequency { item: "minecraft:leather_helmet".into(), color: 0xff0000 };
        let blue = Frequency { item: "minecraft:leather_helmet".into(), color: 0x0000ff };
        let mut n = Network::default();
        n.report(Member { pos: [0, 0, 0], key: (red.clone(), Frequency::empty()), listening: false, strength: 15 });
        n.report(Member { pos: [1, 0, 0], key: (blue, Frequency::empty()), listening: true, strength: 0 });
        n.report(Member { pos: [2, 0, 0], key: (red, Frequency::empty()), listening: true, strength: 0 });
        assert_eq!(heard(&n, [1, 0, 0]), 0);
        assert_eq!(heard(&n, [2, 0, 0]), 15);
    }
}
