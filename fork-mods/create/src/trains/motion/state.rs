//! A train's motion state beside T3's saved model.
//!
//! - [`Saved`]: what `Train.write` saves that T3's model keeps unread in `Train.extra`
//!   (`TargetSpeed`, `Throttle`, `Fuel`, `SpeedBeforeStall`, `UpdateSignals`, `SignalBlocks`,
//!   `ReservedSignalBlocks`, `OccupiedObservers`, `MigratingPoints`), read at the start of each
//!   tick and written back at its end, so the train file stays the only truth.
//! - [`Transient`]: what Create doesn't save either (`manualTick`, `manualSteer`, `status`, the
//!   navigation's live fields T7 fills), kept per train id in memory.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

use mod_api::{Compound, Tag, Text};

use super::point::Steer;
use crate::trains::graph::location::{NodeLoc, Palette};
use crate::trains::graph::model::{double, read_vec_list, uuid_of, uuid_tag, vec_list};
use crate::trains::track::mth::V3;

/// `TrainMigration`: where a point was when its track went away.
#[derive(Clone, Debug, PartialEq)]
pub struct Migration {
    pub nodes: [NodeLoc; 2],
    pub position: f64,
    pub curve: bool,
    pub fallback: V3,
}

impl Migration {
    fn write(&self, palette: &mut Palette) -> Compound {
        let mut c = Compound::new();
        c.insert("Curve".into(), Tag::Byte(i8::from(self.curve)));
        c.insert("Fallback".into(), vec_list(self.fallback));
        c.insert("Position".into(), Tag::Double(self.position.to_bits()));
        c.insert(
            "Nodes".into(),
            Tag::List(vec![Tag::Compound(self.nodes[0].write(palette)), Tag::Compound(self.nodes[1].write(palette))]),
        );
        c
    }

    fn read(c: &Compound, palette: &Palette) -> Option<Migration> {
        let nodes = match c.get(&"Nodes".into()) {
            Some(Tag::List(l)) if l.len() == 2 => match (&l[0], &l[1]) {
                (Tag::Compound(a), Tag::Compound(b)) => [NodeLoc::read(a, palette), NodeLoc::read(b, palette)],
                _ => return None,
            },
            _ => return None,
        };
        Some(Migration {
            nodes,
            position: double(c, "Position"),
            curve: matches!(c.get(&"Curve".into()), Some(Tag::Byte(b)) if *b != 0),
            fallback: read_vec_list(c.get(&"Fallback".into())),
        })
    }
}

/// The saved half of the motion state (keys of `Train.write`).
#[derive(Clone, Debug, PartialEq)]
pub struct Saved {
    pub target_speed: f64,
    pub throttle: f64,
    pub fuel: i32,
    pub speed_before_stall: Option<f64>,
    pub update_signals: bool,
    /// `occupiedSignalBlocks`: signal group → the boundary it was entered through.
    pub signal_blocks: BTreeMap<u128, Option<u128>>,
    pub reserved: BTreeSet<u128>,
    pub observers: BTreeSet<u128>,
    pub migrating: Vec<Migration>,
    /// The test drive's cruise speed in blocks per tick (`/c train .. speed`), kept by the train.
    pub test_speed: Option<f64>,
}

impl Default for Saved {
    fn default() -> Saved {
        Saved {
            target_speed: 0.0,
            throttle: 1.0,
            fuel: 0,
            speed_before_stall: None,
            update_signals: true,
            signal_blocks: BTreeMap::new(),
            reserved: BTreeSet::new(),
            observers: BTreeSet::new(),
            migrating: Vec::new(),
            test_speed: None,
        }
    }
}

const TEST_SPEED: &str = "HorizonTestSpeed";
const MIGRATION_PALETTE: &str = "HorizonMigrationPalette";

fn ids(c: &Compound, key: &str) -> Vec<(u128, Option<u128>)> {
    match c.get(&key.into()) {
        Some(Tag::List(l)) => l
            .iter()
            .filter_map(|t| match t {
                Tag::Compound(e) => Some((e.get(&"Id".into()).and_then(uuid_of)?, e.get(&"Boundary".into()).and_then(uuid_of))),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn id_list<'a>(it: impl Iterator<Item = (u128, Option<u128>)> + 'a) -> Tag {
    Tag::List(
        it.map(|(id, boundary)| {
            let mut c = Compound::new();
            c.insert("Id".into(), uuid_tag(id));
            if let Some(b) = boundary {
                c.insert("Boundary".into(), uuid_tag(b));
            }
            Tag::Compound(c)
        })
        .collect(),
    )
}

impl Saved {
    /// Reads it from a train's `extra` (a train T3 just assembled has none of the keys: Create's
    /// defaults, and `UpdateSignals` so its signal blocks are collected on its first tick).
    pub fn read(extra: &Compound) -> Saved {
        let mut s = Saved::default();
        if extra.contains_key(&"TargetSpeed".into()) {
            s.target_speed = double(extra, "TargetSpeed");
        }
        if extra.contains_key(&"Throttle".into()) {
            s.throttle = double(extra, "Throttle");
        }
        if let Some(Tag::Int(f)) = extra.get(&"Fuel".into()) {
            s.fuel = *f;
        }
        if extra.contains_key(&"SpeedBeforeStall".into()) {
            s.speed_before_stall = Some(double(extra, "SpeedBeforeStall"));
        }
        if let Some(Tag::Byte(b)) = extra.get(&"UpdateSignals".into()) {
            s.update_signals = *b != 0;
        }
        s.signal_blocks = ids(extra, "SignalBlocks").into_iter().collect();
        s.reserved = ids(extra, "ReservedSignalBlocks").into_iter().map(|(id, _)| id).collect();
        s.observers = ids(extra, "OccupiedObservers").into_iter().map(|(id, _)| id).collect();
        let palette = match extra.get(&MIGRATION_PALETTE.into()) {
            Some(Tag::Compound(p)) => Palette::read(p),
            _ => Palette::default(),
        };
        if let Some(Tag::List(l)) = extra.get(&"MigratingPoints".into()) {
            s.migrating = l
                .iter()
                .filter_map(|t| match t {
                    Tag::Compound(c) => Migration::read(c, &palette),
                    _ => None,
                })
                .collect();
        }
        if extra.contains_key(&TEST_SPEED.into()) {
            s.test_speed = Some(double(extra, TEST_SPEED));
        }
        s
    }

    pub fn write(&self, extra: &mut Compound) {
        extra.insert("TargetSpeed".into(), Tag::Double(self.target_speed.to_bits()));
        extra.insert("Throttle".into(), Tag::Double(self.throttle.to_bits()));
        extra.insert("Fuel".into(), Tag::Int(self.fuel));
        match self.speed_before_stall {
            Some(v) => extra.insert("SpeedBeforeStall".into(), Tag::Double(v.to_bits())),
            None => extra.remove(&"SpeedBeforeStall".into()),
        };
        extra.insert("UpdateSignals".into(), Tag::Byte(i8::from(self.update_signals)));
        extra.insert("SignalBlocks".into(), id_list(self.signal_blocks.iter().map(|(k, v)| (*k, *v))));
        extra.insert("ReservedSignalBlocks".into(), id_list(self.reserved.iter().map(|k| (*k, None))));
        extra.insert("OccupiedObservers".into(), id_list(self.observers.iter().map(|k| (*k, None))));
        let mut palette = Palette::default();
        let list = self.migrating.iter().map(|m| Tag::Compound(m.write(&mut palette))).collect();
        extra.insert("MigratingPoints".into(), Tag::List(list));
        if self.migrating.is_empty() {
            extra.remove(&MIGRATION_PALETTE.into());
        } else {
            let mut p = Compound::new();
            palette.write(&mut p);
            extra.insert(MIGRATION_PALETTE.into(), Tag::Compound(p));
        }
        match self.test_speed {
            Some(v) => extra.insert(TEST_SPEED.into(), Tag::Double(v.to_bits())),
            None => extra.remove(&TEST_SPEED.into()),
        };
    }

    /// `Train.occupy`: true when the group is newly occupied.
    pub fn occupy(&mut self, group: u128, boundary: Option<u128>) -> bool {
        self.reserved.remove(&group);
        if boundary.is_some() && self.signal_blocks.get(&group) == Some(&boundary) {
            return false;
        }
        self.signal_blocks.insert(group, boundary).is_none()
    }
}

/// The live fields of Create's `Navigation` that the train's tick reads and writes. T7 owns the
/// rest (searching, schedules) and sets these through [`super::nav_mut`].
#[derive(Clone, Debug, Default)]
pub struct Nav {
    /// `destination`: the station point it is heading for.
    pub destination: Option<u128>,
    /// `currentPath`: the edges to take at the coming junctions, in order (`navigateOptions`).
    pub path: Vec<[NodeLoc; 2]>,
    pub distance_to_destination: f64,
    pub destination_behind: bool,
    /// `waitingForSignal`: the signal it stops at, and which side.
    pub waiting_for_signal: Option<(u128, bool)>,
    pub distance_to_signal: f64,
    /// Set when the front reached `destination` this tick (`arriveAt`); T7 clears it.
    pub arrived: Option<u128>,
}

/// `TrainStatus`: flags and the messages queued for the owner.
#[derive(Clone, Debug, Default)]
pub struct Status {
    pub track: bool,
    pub queued: Vec<Text>,
}

impl Status {
    /// `displayInformation`.
    pub fn info(&mut self, key: &str, good: bool) {
        let line = Text::literal(" - ".to_owned())
            .with_style(style(0xAAAAAA))
            .append(Text::translate(&format!("create.train.status.{key}"), Vec::new()).with_style(
                style(if good { 14019778 } else { 16765876 }),
            ));
        self.queued.push(line);
        if self.queued.len() > 3 {
            self.queued.remove(0);
        }
    }

    pub fn end_of_track(&mut self) {
        if !self.track {
            self.info("end_of_track", false);
            self.track = true;
        }
    }

    pub fn high_stress(&mut self) {
        if !self.track {
            self.info("coupling_stress", false);
            self.track = true;
        }
    }

    pub fn failed_migration(&mut self) {
        if !self.track {
            self.info("track_missing", false);
            self.track = true;
        }
    }

    pub fn successful_migration(&mut self) {
        if self.track {
            self.info("back_on_track", true);
            self.track = false;
        }
    }

    pub fn crash(&mut self) {
        let line = Text::literal(" - ".to_owned())
            .with_style(style(0xAAAAAA))
            .append(
                Text::translate("create.train.status.collision", Vec::new())
                    .with_style(style(16765876)),
            );
        self.queued.push(line);
        if self.queued.len() > 3 {
            self.queued.remove(0);
        }
    }
}

/// Where a train is, for other packages ([`super::view`]); refreshed every tick it moves.
#[derive(Clone, Debug, Default)]
pub struct Placed {
    /// The leading point (front of the first carriage) and the trailing point (back of the
    /// last): their edge and distance along it.
    pub leading: Option<crate::trains::station::train::Point>,
    pub trailing: Option<crate::trains::station::train::Point>,
    pub leading_pos: Option<V3>,
    pub trailing_pos: Option<V3>,
    /// Whether the front or back is on a curve (`edge.isTurn()`).
    pub on_turn: bool,
    /// The edges the train covers, front to back.
    pub edges: Vec<[NodeLoc; 2]>,
}

/// What Create keeps in memory only.
#[derive(Clone, Debug, Default)]
pub struct Transient {
    /// `manualTick`: a driver set the speed this tick (no passive slowdown).
    pub manual_tick: bool,
    pub steer: Steer,
    pub nav: Nav,
    pub status: Status,
    /// The track ended in front (`blocked`), last tick.
    pub blocked: bool,
    pub migration_cooldown: i32,
    /// The points as `TrainMigration`s, last tick: used when the track under them goes.
    pub snapshot: Vec<Migration>,
    pub placed: Placed,
    /// The bogey turns last sent to clients per carriage (`HorizonBogeyTurn`).
    pub sent_turns: Vec<Vec<[f32; 2]>>,
    /// A carriage's actors stalled it on their last tick (`Carriage.stalled`).
    pub stalled: bool,
}

/// A text style of colour `rgb`.
pub fn style(rgb: u32) -> mod_api::text::TextStyle {
    let mut s = mod_api::text::TextStyle::default();
    s.color = Some(format!("#{rgb:06X}"));
    s
}

static TRANSIENT: Mutex<BTreeMap<u128, Transient>> = Mutex::new(BTreeMap::new());

/// Runs `f` on train `id`'s transient state (made when missing).
pub fn transient<R>(id: u128, f: impl FnOnce(&mut Transient) -> R) -> R {
    let mut map = TRANSIENT.lock().unwrap();
    f(map.entry(id).or_default())
}

/// Forgets trains no longer in the world.
pub fn retain(alive: &BTreeSet<u128>) {
    TRANSIENT.lock().unwrap().retain(|id, _| alive.contains(id));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trains::graph::location::{OVERWORLD, dim};

    #[test]
    fn the_saved_state_reads_back() {
        let mut s = Saved::default();
        s.target_speed = 0.5;
        s.fuel = 7;
        s.speed_before_stall = Some(0.25);
        s.update_signals = false;
        s.signal_blocks.insert(3, Some(4));
        s.signal_blocks.insert(5, None);
        s.reserved.insert(9);
        s.test_speed = Some(1.0);
        let d = dim(OVERWORLD);
        s.migrating.push(Migration {
            nodes: [NodeLoc::new([0.0, 64.0, 0.0], &d), NodeLoc::new([8.0, 64.0, 0.0], &d)],
            position: 2.5,
            curve: false,
            fallback: [2.5, 64.0, 0.0],
        });
        let mut extra = Compound::new();
        s.write(&mut extra);
        assert_eq!(Saved::read(&extra), s);
        // A fresh train: Create's defaults, and its signal blocks are collected first.
        let fresh = Saved::read(&Compound::new());
        assert!(fresh.update_signals);
        assert_eq!(fresh.throttle, 1.0);
    }

    #[test]
    fn occupying_a_group_twice_through_the_same_boundary_is_not_new() {
        let mut s = Saved::default();
        s.reserved.insert(1);
        assert!(s.occupy(1, Some(2)));
        assert!(!s.reserved.contains(&1));
        assert!(!s.occupy(1, Some(2)));
        assert!(!s.occupy(1, Some(3)));
    }
}
