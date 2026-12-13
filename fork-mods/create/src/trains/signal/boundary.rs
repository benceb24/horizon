//! `SignalBoundary`'s fields, kept in its edge point's data (`EdgePoint::extra`) under Create's
//! keys, so `railways.dat` reads as Create's: `Tiles1`/`Tiles2` (blocks on each side and their
//! power), `Group1`/`Group2`, `Update1`/`Update2` (`sidesToUpdate`), `Type1`/`Type2`,
//! `State1`/`State2` (`cachedStates`).
//!
//! A side is Create's `Couple` index: `true` is the first (`1`). `isPrimary(node)` picks the side
//! facing a node.

use mod_api::{Compound, Tag};

use crate::trains::graph::location::{block_pos_tag, read_block_pos};
use crate::trains::graph::model::{EdgePoint, uuid_of, uuid_tag};

/// `SignalBlock.SignalType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignalType {
    Entry,
    Cross,
}

impl SignalType {
    pub fn name(self) -> &'static str {
        match self {
            SignalType::Entry => "ENTRY_SIGNAL",
            SignalType::Cross => "CROSS_SIGNAL",
        }
    }

    /// The block state value (`getSerializedName`).
    pub fn state(self) -> &'static str {
        match self {
            SignalType::Entry => "entry_signal",
            SignalType::Cross => "cross_signal",
        }
    }

    pub fn parse(s: &str) -> SignalType {
        if s == "CROSS_SIGNAL" || s == "cross_signal" { SignalType::Cross } else { SignalType::Entry }
    }

    /// `values()[(ordinal + 1) % 2]`.
    pub fn next(self) -> SignalType {
        match self {
            SignalType::Entry => SignalType::Cross,
            SignalType::Cross => SignalType::Entry,
        }
    }
}

/// `SignalBlockEntity.SignalState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignalState {
    Red,
    Yellow,
    Green,
    Invalid,
}

impl SignalState {
    pub fn name(self) -> &'static str {
        match self {
            SignalState::Red => "RED",
            SignalState::Yellow => "YELLOW",
            SignalState::Green => "GREEN",
            SignalState::Invalid => "INVALID",
        }
    }

    /// `NBTHelper.readEnum`: an unknown name is the first constant.
    pub fn parse(s: &str) -> SignalState {
        match s {
            "YELLOW" => SignalState::Yellow,
            "GREEN" => SignalState::Green,
            "INVALID" => SignalState::Invalid,
            _ => SignalState::Red,
        }
    }

    /// `isRedLight(renderTime)`: red, or blinking while invalid.
    pub fn is_red_light(self, render_time: f32) -> bool {
        self == SignalState::Red || self == SignalState::Invalid && render_time % 40.0 < 3.0
    }
}

/// `SignalBlockEntity.OverlayState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverlayState {
    Render,
    Skip,
    Dual,
}

impl OverlayState {
    pub fn name(self) -> &'static str {
        match self {
            OverlayState::Render => "RENDER",
            OverlayState::Skip => "SKIP",
            OverlayState::Dual => "DUAL",
        }
    }

    pub fn parse(s: &str) -> OverlayState {
        match s {
            "SKIP" => OverlayState::Skip,
            "DUAL" => OverlayState::Dual,
            _ => OverlayState::Render,
        }
    }
}

fn key(base: &str, side: bool) -> String {
    format!("{base}{}", if side { 1 } else { 2 })
}

fn string(c: &Compound, k: &str) -> Option<String> {
    match c.get(&k.into()) {
        Some(Tag::String(s)) => Some(s.to_string_lossy()),
        _ => None,
    }
}

/// The blocks on a side and their reported power (`blockEntities.get(side)`), in order.
pub fn tiles(p: &EdgePoint, side: bool) -> Vec<([i32; 3], bool)> {
    match p.extra.get(&key("Tiles", side).as_str().into()) {
        Some(Tag::List(l)) => l
            .iter()
            .filter_map(|t| {
                let pos = t.get("Pos").and_then(read_block_pos)?;
                let power = matches!(t.get("Power"), Some(Tag::Byte(b)) if *b != 0);
                Some((pos, power))
            })
            .collect(),
        _ => Vec::new(),
    }
}

pub fn has_tiles(p: &EdgePoint, side: bool) -> bool {
    !tiles(p, side).is_empty()
}

/// `updateBlockEntityPower`: the block's power on whichever side has it.
pub fn set_power(p: &mut EdgePoint, pos: [i32; 3], power: bool) -> bool {
    let mut changed = false;
    for side in [true, false] {
        let k = key("Tiles", side);
        if let Some(Tag::List(l)) = p.extra.get_mut(&k.as_str().into()) {
            for t in l.iter_mut() {
                if let Tag::Compound(c) = t
                    && c.get(&"Pos".into()).and_then(read_block_pos) == Some(pos)
                {
                    let before = matches!(c.get(&"Power".into()), Some(Tag::Byte(b)) if *b != 0);
                    if before != power {
                        c.insert("Power".into(), Tag::Byte(i8::from(power)));
                        changed = true;
                    }
                }
            }
        }
    }
    changed
}

/// `isForcedRed(side)`: a powered block on that side.
pub fn forced_red(p: &EdgePoint, side: bool) -> bool {
    tiles(p, side).iter().any(|(_, power)| *power)
}

pub fn group(p: &EdgePoint, side: bool) -> Option<u128> {
    p.extra.get(&key("Group", side).as_str().into()).and_then(uuid_of)
}

/// Sets the stored group only (`groups.set`); [`super::groups::set_group`] keeps the adjacency.
pub fn put_group(p: &mut EdgePoint, side: bool, g: Option<u128>) {
    let k = key("Group", side);
    match g {
        Some(id) => {
            p.extra.insert(k.as_str().into(), uuid_tag(id));
        }
        None => {
            p.extra.remove(&k.as_str().into());
        }
    }
}

pub fn needs_update(p: &EdgePoint, side: bool) -> bool {
    matches!(p.extra.get(&key("Update", side).as_str().into()), Some(Tag::Byte(b)) if *b != 0)
}

pub fn set_update(p: &mut EdgePoint, side: bool, on: bool) {
    let k = key("Update", side);
    if on {
        p.extra.insert(k.as_str().into(), Tag::Byte(1));
    } else {
        p.extra.remove(&k.as_str().into());
    }
}

pub fn signal_type(p: &EdgePoint, side: bool) -> SignalType {
    string(&p.extra, &key("Type", side)).map_or(SignalType::Entry, |s| SignalType::parse(&s))
}

pub fn set_type(p: &mut EdgePoint, side: bool, t: SignalType) {
    p.extra.insert(key("Type", side).as_str().into(), Tag::String(t.name().into()));
}

pub fn state(p: &EdgePoint, side: bool) -> SignalState {
    string(&p.extra, &key("State", side)).map_or(SignalState::Invalid, |s| SignalState::parse(&s))
}

pub fn set_state(p: &mut EdgePoint, side: bool, s: SignalState) -> bool {
    if state(p, side) == s && p.extra.contains_key(&key("State", side).as_str().into()) {
        return false;
    }
    p.extra.insert(key("State", side).as_str().into(), Tag::String(s.name().into()));
    true
}

/// The side a block is on: `blockEntities.getFirst().containsKey(pos)`.
pub fn side_of(p: &EdgePoint, pos: [i32; 3]) -> Option<bool> {
    [true, false].into_iter().find(|s| tiles(p, *s).iter().any(|(t, _)| *t == pos))
}

/// `getTypeFor(pos)`.
pub fn type_for(p: &EdgePoint, pos: [i32; 3]) -> SignalType {
    let first = tiles(p, true).iter().any(|(t, _)| *t == pos);
    signal_type(p, first)
}

/// `getStateFor(pos)`.
pub fn state_for(p: &EdgePoint, pos: [i32; 3]) -> SignalState {
    match side_of(p, pos) {
        Some(side) => state(p, side),
        None => SignalState::Invalid,
    }
}

/// `getOverlayFor(pos)`: only the first block of the first side with blocks draws the overlay,
/// dual when the other side has blocks too.
pub fn overlay_for(p: &EdgePoint, pos: [i32; 3]) -> OverlayState {
    for first in [true, false] {
        let set = tiles(p, first);
        if let Some((block, _)) = set.first() {
            if *block == pos {
                return if has_tiles(p, !first) { OverlayState::Dual } else { OverlayState::Render };
            }
            return OverlayState::Skip;
        }
    }
    OverlayState::Skip
}

/// `cycleSignalType(pos)`.
pub fn cycle_type(p: &mut EdgePoint, pos: [i32; 3]) {
    let first = tiles(p, true).iter().any(|(t, _)| *t == pos);
    let next = type_for(p, pos).next();
    set_type(p, first, next);
}

/// A block position as stored in `Tiles`.
pub fn tile_tag(pos: [i32; 3], power: bool) -> Tag {
    Tag::compound([("Pos", block_pos_tag(pos)), ("Power", Tag::Byte(i8::from(power)))])
}
