//! What T7 saves in a train's `extra` (T3's model keeps unknown keys), under Create's keys:
//!
//! - `Runtime` (`ScheduleRuntime.write`): `CurrentEntry`, `AutoSchedule`, `Paused`, `Completed`,
//!   `Schedule` (T8's `Schedule.write`), `State` (`PRE_TRANSIT` / `IN_TRANSIT` / `POST_TRANSIT`),
//!   `ConditionProgress` (int array), `ConditionContext` (compound list), `TransitTimes` (int array).
//!   The port also keeps what Create holds only in memory, under `Horizon*` keys: the schedule's
//!   title, ticks in transit, the cooldown, and an arrival counter for checks.
//! - `Navigation` (`Navigation.write`): `Destination`, `DistanceToDestination`,
//!   `DistanceStartedAt`, `BehindTrain`, `AnnounceArrival`, `Path` (`[{Nodes: [loc, loc]}]`, the
//!   locations with this compound's own `HorizonPalette`), `BlockingSignal`, `BlockingSignalSide`,
//!   `DistanceToSignal`, `TicksWaitingForSignal`. Written only while there is a destination.
//!
//! The train's tick (T4) keeps the live half of `Navigation` in memory ([`motion::state::Nav`]);
//! these keys are written from it every tick and put back into it after a world load.

use mod_api::{Compound, Tag};

use crate::trains::graph::location::{NodeLoc, Palette};
use crate::trains::graph::model::{double, uuid_of, uuid_tag};
use crate::trains::motion::state::Nav;
use crate::trains::schedule_ui::schedule::Schedule;

/// `ScheduleRuntime.State`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    PreTransit,
    InTransit,
    PostTransit,
}

impl State {
    fn name(self) -> &'static str {
        match self {
            State::PreTransit => "PRE_TRANSIT",
            State::InTransit => "IN_TRANSIT",
            State::PostTransit => "POST_TRANSIT",
        }
    }

    /// `NBTHelper.readEnum`: an unknown or missing name is the first value.
    fn parse(s: &str) -> State {
        match s {
            "IN_TRANSIT" => State::InTransit,
            "POST_TRANSIT" => State::PostTransit,
            _ => State::PreTransit,
        }
    }
}

/// `ScheduleRuntime`'s fields.
#[derive(Clone, Debug, PartialEq)]
pub struct Runtime {
    pub schedule: Option<Schedule>,
    pub auto: bool,
    pub paused: bool,
    pub completed: bool,
    pub current_entry: i32,
    pub state: State,
    pub condition_progress: Vec<i32>,
    pub condition_context: Vec<Compound>,
    pub current_title: String,
    pub ticks_in_transit: i32,
    /// `predictionTicks` (`TransitTimes`).
    pub prediction_ticks: Vec<i32>,
    pub cooldown: i32,
    /// Arrivals at a schedule's destination (the port's, for checks).
    pub arrivals: i32,
}

impl Default for Runtime {
    /// `reset()`.
    fn default() -> Runtime {
        Runtime {
            schedule: None,
            auto: false,
            paused: true,
            completed: false,
            current_entry: 0,
            state: State::PreTransit,
            condition_progress: Vec::new(),
            condition_context: Vec::new(),
            current_title: String::new(),
            ticks_in_transit: 0,
            prediction_ticks: Vec::new(),
            cooldown: 0,
            arrivals: 0,
        }
    }
}

fn flag(c: &Compound, k: &str) -> bool {
    matches!(c.get(&k.into()), Some(Tag::Byte(b)) if *b != 0)
}

fn int(c: &Compound, k: &str) -> i32 {
    match c.get(&k.into()) {
        Some(Tag::Int(i)) => *i,
        Some(Tag::Short(s)) => i32::from(*s),
        Some(Tag::Byte(b)) => i32::from(*b),
        _ => 0,
    }
}

fn ints(c: &Compound, k: &str) -> Vec<i32> {
    match c.get(&k.into()) {
        Some(Tag::IntArray(v)) => v.to_vec(),
        _ => Vec::new(),
    }
}

fn string(c: &Compound, k: &str) -> String {
    match c.get(&k.into()) {
        Some(Tag::String(s)) => s.to_string_lossy(),
        _ => String::new(),
    }
}

impl Runtime {
    pub const KEY: &'static str = "Runtime";

    pub fn write(&self) -> Compound {
        let mut c = Compound::new();
        c.insert("CurrentEntry".into(), Tag::Int(self.current_entry));
        c.insert("AutoSchedule".into(), Tag::Byte(i8::from(self.auto)));
        c.insert("Paused".into(), Tag::Byte(i8::from(self.paused)));
        c.insert("Completed".into(), Tag::Byte(i8::from(self.completed)));
        if let Some(s) = &self.schedule {
            c.insert("Schedule".into(), Tag::Compound(s.write()));
        }
        c.insert("State".into(), Tag::String(self.state.name().into()));
        c.insert("ConditionProgress".into(), Tag::IntArray(self.condition_progress.clone().into()));
        c.insert(
            "ConditionContext".into(),
            Tag::List(self.condition_context.iter().cloned().map(Tag::Compound).collect()),
        );
        c.insert("TransitTimes".into(), Tag::IntArray(self.prediction_ticks.clone().into()));
        c.insert("HorizonTitle".into(), Tag::String(self.current_title.as_str().into()));
        c.insert("HorizonTicksInTransit".into(), Tag::Int(self.ticks_in_transit));
        c.insert("HorizonCooldown".into(), Tag::Int(self.cooldown));
        c.insert("HorizonArrivals".into(), Tag::Int(self.arrivals));
        c
    }

    /// `read(registries, tag)`.
    pub fn read(c: &Compound) -> Runtime {
        let mut r = Runtime { paused: flag(c, "Paused"), ..Runtime::default() };
        if !c.contains_key(&"Paused".into()) {
            r.paused = true;
        }
        r.completed = flag(c, "Completed");
        r.auto = flag(c, "AutoSchedule");
        r.current_entry = int(c, "CurrentEntry").max(0);
        if let Some(Tag::Compound(s)) = c.get(&"Schedule".into()) {
            r.schedule = Some(Schedule::read(s));
        }
        r.state = State::parse(&string(c, "State"));
        r.condition_progress = ints(c, "ConditionProgress");
        if let Some(Tag::List(l)) = c.get(&"ConditionContext".into()) {
            r.condition_context = l
                .iter()
                .filter_map(|t| match t {
                    Tag::Compound(c) => Some(c.clone()),
                    _ => None,
                })
                .collect();
        }
        let transits = ints(c, "TransitTimes");
        if let Some(s) = &r.schedule {
            r.prediction_ticks = vec![-1; s.entries.len()];
            if transits.len() == s.entries.len() {
                r.prediction_ticks = transits;
            }
        }
        r.current_title = string(c, "HorizonTitle");
        r.ticks_in_transit = int(c, "HorizonTicksInTransit");
        r.cooldown = int(c, "HorizonCooldown");
        r.arrivals = int(c, "HorizonArrivals");
        r
    }

    /// The runtime in a train's `extra`.
    pub fn of(extra: &Compound) -> Runtime {
        match extra.get(&Runtime::KEY.into()) {
            Some(Tag::Compound(c)) => Runtime::read(c),
            _ => Runtime::default(),
        }
    }

    pub fn put(&self, extra: &mut Compound) {
        extra.insert(Runtime::KEY.into(), Tag::Compound(self.write()));
    }
}

/// The half of `Navigation` T4 doesn't keep.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NavExtra {
    pub distance_started_at: f64,
    pub announce_arrival: bool,
    pub ticks_waiting_for_signal: i32,
}

pub const NAV_KEY: &str = "Navigation";
/// The game time the port last wrote a train's keys at: a world load is told by a mismatch
/// with what's in memory.
pub const TICK_KEY: &str = "HorizonNavTick";

/// `Navigation.write`.
pub fn write_nav(nav: &Nav, extra: &NavExtra) -> Compound {
    let mut c = Compound::new();
    let Some(dest) = nav.destination else { return c };
    c.insert("Destination".into(), uuid_tag(dest));
    c.insert("DistanceToDestination".into(), Tag::Double(nav.distance_to_destination.to_bits()));
    c.insert("DistanceStartedAt".into(), Tag::Double(extra.distance_started_at.to_bits()));
    c.insert("BehindTrain".into(), Tag::Byte(i8::from(nav.destination_behind)));
    c.insert("AnnounceArrival".into(), Tag::Byte(i8::from(extra.announce_arrival)));
    let mut palette = Palette::default();
    let path = nav
        .path
        .iter()
        .map(|[a, b]| {
            let mut e = Compound::new();
            e.insert(
                "Nodes".into(),
                Tag::List(vec![Tag::Compound(a.write(&mut palette)), Tag::Compound(b.write(&mut palette))]),
            );
            Tag::Compound(e)
        })
        .collect();
    c.insert("Path".into(), Tag::List(path));
    let mut p = Compound::new();
    palette.write(&mut p);
    c.insert("HorizonPalette".into(), Tag::Compound(p));
    if let Some((signal, side)) = nav.waiting_for_signal {
        c.insert("BlockingSignal".into(), uuid_tag(signal));
        c.insert("BlockingSignalSide".into(), Tag::Byte(i8::from(side)));
        c.insert("DistanceToSignal".into(), Tag::Double(nav.distance_to_signal.to_bits()));
        c.insert("TicksWaitingForSignal".into(), Tag::Int(extra.ticks_waiting_for_signal));
    }
    c
}

/// `Navigation.read`: the live fields and the rest. `station_exists` says whether the graph has
/// the destination (Create drops a destination it can't find).
pub fn read_nav(c: &Compound, station_exists: impl Fn(u128) -> bool) -> (Nav, NavExtra) {
    let mut nav = Nav::default();
    let mut extra = NavExtra::default();
    let Some(dest) = c.get(&"Destination".into()).and_then(uuid_of).filter(|d| station_exists(*d)) else {
        return (nav, extra);
    };
    nav.destination = Some(dest);
    nav.distance_to_destination = double(c, "DistanceToDestination");
    extra.distance_started_at = double(c, "DistanceStartedAt");
    nav.destination_behind = flag(c, "BehindTrain");
    extra.announce_arrival = flag(c, "AnnounceArrival");
    let palette = match c.get(&"HorizonPalette".into()) {
        Some(Tag::Compound(p)) => Palette::read(p),
        _ => Palette::default(),
    };
    if let Some(Tag::List(l)) = c.get(&"Path".into()) {
        for t in l.iter() {
            let Tag::Compound(e) = t else { continue };
            if let Some(Tag::List(n)) = e.get(&"Nodes".into())
                && let [Tag::Compound(a), Tag::Compound(b)] = &n[..]
            {
                nav.path.push([NodeLoc::read(a, &palette), NodeLoc::read(b, &palette)]);
            }
        }
    }
    if let Some(signal) = c.get(&"BlockingSignal".into()).and_then(uuid_of) {
        nav.waiting_for_signal = Some((signal, flag(c, "BlockingSignalSide")));
        nav.distance_to_signal = double(c, "DistanceToSignal");
        extra.ticks_waiting_for_signal = int(c, "TicksWaitingForSignal");
    }
    (nav, extra)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trains::graph::location::{OVERWORLD, dim};
    use crate::trains::schedule_ui::schedule::{Entry, Input};

    #[test]
    fn the_runtime_reads_back_with_create_keys() {
        let mut s = Schedule::default();
        s.entries.push(Entry { instruction: Input::instruction("destination"), conditions: vec![vec![Input::condition("delay")]] });
        let r = Runtime {
            schedule: Some(s),
            paused: false,
            current_entry: 0,
            state: State::PostTransit,
            condition_progress: vec![0],
            condition_context: vec![Compound::new()],
            prediction_ticks: vec![120],
            current_title: "Express".into(),
            arrivals: 3,
            ..Runtime::default()
        };
        let c = r.write();
        assert!(matches!(c.get(&"State".into()), Some(Tag::String(s)) if s.to_string_lossy() == "POST_TRANSIT"));
        assert_eq!(Runtime::read(&c), r);
        // Nothing saved: paused with no schedule (`reset`).
        let empty = Runtime::of(&Compound::new());
        assert!(empty.paused && empty.schedule.is_none());
    }

    #[test]
    fn the_navigation_reads_back() {
        let d = dim(OVERWORLD);
        let nav = Nav {
            destination: Some(7),
            path: vec![[NodeLoc::new([0.0, 64.0, 0.0], &d), NodeLoc::new([8.0, 64.0, 0.0], &d)]],
            distance_to_destination: 42.5,
            destination_behind: true,
            waiting_for_signal: Some((9, false)),
            distance_to_signal: 3.0,
            arrived: None,
        };
        let extra = NavExtra { distance_started_at: 80.0, announce_arrival: false, ticks_waiting_for_signal: 12 };
        let c = write_nav(&nav, &extra);
        let (n2, e2) = read_nav(&c, |_| true);
        assert_eq!(n2.destination, nav.destination);
        assert_eq!(n2.path, nav.path);
        assert_eq!(n2.waiting_for_signal, nav.waiting_for_signal);
        assert_eq!(e2, extra);
        // A destination the graph no longer has is dropped.
        assert!(read_nav(&c, |_| false).0.destination.is_none());
        assert!(write_nav(&Nav::default(), &extra).is_empty());
    }
}
