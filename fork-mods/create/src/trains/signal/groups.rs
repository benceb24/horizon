//! `SignalEdgeGroup` and `EdgeGroupColor`: the blocks of track between signals.
//!
//! The saved part is the group's compound in [`Railways::groups`] (`Id`, `Color`, `Connected`:
//! the crossings with other groups, `Fallback`), exactly as Create writes `SignalBlocks`. What
//! Create keeps only at run time (the trains in the group, a reservation, the adjacent groups) is
//! in [`RUNTIME`]; like Create, adjacency is rebuilt as signals set their groups.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

use mod_api::{Compound, Tag};

use crate::trains::graph::model::{uuid_of, uuid_tag};
use crate::trains::graph::railways::Railways;

/// `EdgeGroupColor`, in order (the ordinal is the mask bit).
pub const COLORS: [(&str, u32); 9] = [
    ("YELLOW", 15450709),
    ("GREEN", 5357652),
    ("BLUE", 5476833),
    ("ORANGE", 14904886),
    ("LAVENDER", 13341370),
    ("RED", 10761528),
    ("CYAN", 7264985),
    ("BROWN", 10583128),
    ("WHITE", 15065564),
];

const WHITE: usize = 8;

fn color_index(name: &str) -> usize {
    COLORS.iter().position(|(n, _)| *n == name).unwrap_or(0)
}

/// `strikeFrom`.
fn strike(color: usize, mask: u32) -> u32 {
    if color == WHITE { mask } else { mask | (1 << color) }
}

/// `findNextAvailable`.
fn next_available(mut mask: u32) -> usize {
    for i in 0..COLORS.len() {
        if mask & 1 == 0 {
            return i;
        }
        mask >>= 1;
    }
    WHITE
}

/// A group's run-time part.
#[derive(Default, Clone)]
pub struct Runtime {
    /// `trains`: filled each tick.
    pub trains: BTreeSet<u128>,
    /// `reserved`: the boundary that reserved the group this tick.
    pub reserved: Option<u128>,
    pub adjacent: BTreeSet<u128>,
}

pub static RUNTIME: Mutex<BTreeMap<u128, Runtime>> = Mutex::new(BTreeMap::new());

fn rt<R>(f: impl FnOnce(&mut BTreeMap<u128, Runtime>) -> R) -> R {
    f(&mut RUNTIME.lock().unwrap())
}

/// `new SignalEdgeGroup(id)` put in `signalEdgeGroups`.
pub fn create(rw: &mut Railways, id: u128) {
    let mut c = Compound::new();
    c.insert("Id".into(), uuid_tag(id));
    c.insert("Color".into(), Tag::String(COLORS[0].0.into()));
    c.insert("Connected".into(), Tag::List(Vec::new()));
    c.insert("Fallback".into(), Tag::Byte(0));
    rw.groups.insert(id, c);
    rw.version += 1;
}

/// `signalEdgeGroups.remove(id) != null`.
pub fn remove(rw: &mut Railways, id: Option<u128>) -> bool {
    let Some(id) = id else { return false };
    let gone = rw.groups.remove(&id).is_some();
    if gone {
        rt(|r| r.remove(&id));
        rw.version += 1;
    }
    gone
}

pub fn exists(rw: &Railways, id: u128) -> bool {
    rw.groups.contains_key(&id)
}

/// `color`: the index into [`COLORS`].
pub fn color(rw: &Railways, id: u128) -> usize {
    match rw.groups.get(&id).and_then(|c| c.get(&"Color".into())) {
        Some(Tag::String(s)) => color_index(&s.to_string_lossy()),
        _ => 0,
    }
}

fn set_color(rw: &mut Railways, id: u128, color: usize) {
    if let Some(c) = rw.groups.get_mut(&id) {
        c.insert("Color".into(), Tag::String(COLORS[color].0.into()));
    }
}

/// `intersecting`: crossing id → the other group.
pub fn intersecting(rw: &Railways, id: u128) -> Vec<(u128, u128)> {
    match rw.groups.get(&id).and_then(|c| c.get(&"Connected".into())) {
        Some(Tag::List(l)) => l
            .iter()
            .filter_map(|t| {
                let k = t.get("Key").and_then(uuid_of)?;
                let v = t.get("Value").and_then(uuid_of)?;
                Some((k, v))
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn set_intersecting(rw: &mut Railways, id: u128, list: &[(u128, u128)]) {
    if let Some(c) = rw.groups.get_mut(&id) {
        let tags = list.iter().map(|(k, v)| Tag::compound([("Key", uuid_tag(*k)), ("Value", uuid_tag(*v))])).collect();
        c.insert("Connected".into(), Tag::List(tags));
    }
}

/// `walkIntersecting`: the group and every group joined to it through crossings (bounded by the
/// number of groups).
pub fn walk_intersecting(rw: &Railways, id: u128) -> Vec<u128> {
    let mut out = Vec::new();
    let mut frontier = vec![id];
    let mut seen = BTreeSet::new();
    while let Some(g) = frontier.pop() {
        if !seen.insert(g) || out.len() > rw.groups.len() {
            continue;
        }
        out.push(g);
        for (_, other) in intersecting(rw, g) {
            if rw.groups.contains_key(&other) {
                frontier.push(other);
            }
        }
    }
    out
}

/// `putIntersection`.
pub fn put_intersection(rw: &mut Railways, id: u128, crossing: u128, target: u128) {
    let mut list = intersecting(rw, id);
    list.retain(|(k, _)| *k != crossing);
    list.push((crossing, target));
    set_intersecting(rw, id, &list);
    resolve_color(rw, id);
}

/// `removeIntersection`.
pub fn remove_intersection(rw: &mut Railways, id: u128, crossing: u128) {
    let mut list = intersecting(rw, id);
    let removed = list.iter().find(|(k, _)| *k == crossing).map(|(_, v)| *v);
    list.retain(|(k, _)| *k != crossing);
    set_intersecting(rw, id, &list);
    if let Some(other) = removed
        && rw.groups.contains_key(&other)
    {
        let mut o = intersecting(rw, other);
        o.retain(|(k, _)| *k != crossing);
        set_intersecting(rw, other, &o);
    }
    resolve_color(rw, id);
}

/// `resolveColor`: the first colour no adjacent group (of this group or those it crosses) has.
pub fn resolve_color(rw: &mut Railways, id: u128) {
    let resolved = walk_intersecting(rw, id);
    let adjacent: Vec<u128> = rt(|r| {
        resolved.iter().flat_map(|g| r.get(g).map(|x| x.adjacent.iter().copied().collect::<Vec<_>>()).unwrap_or_default()).collect()
    });
    let mut mask = 0;
    for a in adjacent {
        if rw.groups.contains_key(&a) && !resolved.contains(&a) {
            mask = strike(color(rw, a), mask);
        }
    }
    let new = next_available(mask);
    if new != color(rw, id) {
        for g in &resolved {
            set_color(rw, *g, new);
        }
        rw.version += 1;
    }
}

pub fn put_adjacent(id: u128, adjacent: u128) {
    rt(|r| {
        r.entry(id).or_default().adjacent.insert(adjacent);
    });
}

pub fn remove_adjacent(id: u128, adjacent: u128) {
    rt(|r| {
        if let Some(x) = r.get_mut(&id) {
            x.adjacent.remove(&adjacent);
        }
    });
}

/// `GlobalRailwayManager.tick`: every group forgets its trains and reservation.
pub fn clear_occupation() {
    rt(|r| {
        for x in r.values_mut() {
            x.trains.clear();
            x.reserved = None;
        }
    });
}

/// `signalEdgeGroup.trains.add(train)`.
pub fn add_train(rw: &Railways, id: u128, train: u128) -> bool {
    if !rw.groups.contains_key(&id) {
        return false;
    }
    rt(|r| {
        r.entry(id).or_default().trains.insert(train);
    });
    true
}

/// `reserved = boundary`.
pub fn reserve(rw: &Railways, id: u128, boundary: u128) -> bool {
    if !rw.groups.contains_key(&id) {
        return false;
    }
    rt(|r| r.entry(id).or_default().reserved = Some(boundary));
    true
}

pub fn trains(id: u128) -> Vec<u128> {
    rt(|r| r.get(&id).map(|x| x.trains.iter().copied().collect()).unwrap_or_default())
}

pub fn reserved(id: u128) -> Option<u128> {
    rt(|r| r.get(&id).and_then(|x| x.reserved))
}

/// `isOccupiedUnless(boundary)`: a train in the group or a group it crosses, or reserved by
/// another boundary.
pub fn occupied_unless_boundary(rw: &Railways, id: u128, boundary: u128) -> bool {
    let groups = walk_intersecting(rw, id);
    rt(|r| {
        groups.iter().any(|g| {
            r.get(g).is_some_and(|x| !x.trains.is_empty() || x.reserved.is_some_and(|b| b != boundary))
        })
    })
}

/// `isOccupiedUnless(train)`: another train, two trains, or a reservation.
pub fn occupied_unless_train(rw: &Railways, id: u128, train: u128) -> bool {
    let groups = walk_intersecting(rw, id);
    rt(|r| {
        groups.iter().any(|g| {
            r.get(g).is_some_and(|x| {
                x.reserved.is_some() || x.trains.len() > 1 || !x.trains.contains(&train) && !x.trains.is_empty()
            })
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_skip_those_struck() {
        // `findNextAvailable`: the lowest bit not set; white never strikes.
        assert_eq!(next_available(0), 0);
        assert_eq!(next_available(0b1), 1);
        assert_eq!(next_available(0b1011), 2);
        assert_eq!(next_available(0xFF), WHITE);
        assert_eq!(strike(WHITE, 0b10), 0b10);
        assert_eq!(strike(3, 0), 0b1000);
    }
}
