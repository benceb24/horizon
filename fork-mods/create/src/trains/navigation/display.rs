//! `GlobalTrainDisplayData` and `ScheduleRuntime.submitPredictions`: every 100 ticks (game time
//! % 100 == 0, as `GlobalRailwayManager.tick`) each running schedule predicts when its train
//! reaches its coming destinations, by destination name.
//!
//! For R3 (display boards, `StationSummaryDisplaySource`, train status sources): call
//! [`prepare`] with the display's station filter and its line count, or [`station_summary`] with
//! a station's id. Until R3 provides `display::train_status`, this is where the data is; nothing
//! else is needed on R3's side.

use std::collections::BTreeMap;
use std::sync::Mutex;

use super::state::{Runtime, State};
use crate::trains::schedule_ui::schedule::glob_matches;

/// `TrainDeparturePrediction`.
#[derive(Clone, Debug, PartialEq)]
pub struct Prediction {
    pub train: u128,
    pub train_name: String,
    /// Ticks until it arrives; -1 unknown.
    pub ticks: i32,
    /// `scheduleTitle`: the schedule's title, or the next destination's filter without `*`.
    pub title: String,
    /// The destination (a station name, or the filter of a later destination).
    pub destination: String,
}

impl Prediction {
    /// `getCompareTicks`.
    fn compare_ticks(&self) -> i32 {
        if self.ticks == -1 {
            i32::MAX
        } else if self.ticks < 200 {
            0
        } else {
            self.ticks
        }
    }
}

/// `statusByDestination`.
static BY_DESTINATION: Mutex<BTreeMap<String, Vec<Prediction>>> = Mutex::new(BTreeMap::new());

/// What `submitPredictions` reads of a train beside its runtime.
pub struct TrainInfo {
    pub id: u128,
    pub name: String,
    /// The destination's name and `navigation.distanceToDestination`, `distanceStartedAt`.
    pub destination: Option<(String, f64, f64)>,
    pub current_station: Option<String>,
    pub throttle: f64,
    pub max_speed: f64,
    pub max_turn_speed: f64,
}

fn filter_of(rt: &Runtime, index: usize) -> Option<String> {
    let e = rt.schedule.as_ref()?.entries.get(index)?;
    (e.instruction.kind == "destination").then(|| e.instruction.text())
}

/// `estimateStayDuration`: -2 when it can't be told.
fn stay(rt: &Runtime, index: usize) -> i32 {
    let Some(s) = rt.schedule.as_ref() else { return -2 };
    let mut index = index;
    if index >= s.entries.len() {
        if !s.cyclic {
            return -2;
        }
        index = 0;
    }
    let Some(e) = s.entries.get(index) else { return -2 };
    'columns: for col in &e.conditions {
        let mut total = 0;
        for c in col {
            if c.kind != "delay" {
                continue 'columns;
            }
            total += c.total_wait_ticks();
        }
        return total;
    }
    -2
}

/// `createPrediction`.
fn create(rt: &Runtime, t: &TrainInfo, index: usize, destination: String, title: &str, time: i32) -> Option<Prediction> {
    if time == -2 {
        return None;
    }
    let s = rt.schedule.as_ref()?;
    let size = s.entries.len();
    let mut index = index;
    if index >= size {
        if !s.cyclic {
            return Some(Prediction { train: t.id, train_name: t.name.clone(), ticks: time, title: " ".into(), destination });
        }
        index %= size;
    }
    let mut text = title.to_owned();
    if title.trim().is_empty() {
        for i in 1..size {
            let j = (index + i) % size;
            if let Some(f) = filter_of(rt, j) {
                text = f.replace('*', "").trim().to_owned();
                break;
            }
        }
    }
    Some(Prediction { train: t.id, train_name: t.name.clone(), ticks: time, title: text, destination })
}

/// `predictForEntry`.
fn predict_for_entry(rt: &Runtime, t: &TrainInfo, index: usize, title: &str, mut acc: i32, out: &mut Vec<Option<Prediction>>) -> i32 {
    let Some(filter) = filter_of(rt, index) else { return acc };
    if rt.prediction_ticks.len() <= rt.current_entry as usize {
        return acc;
    }
    let departure = stay(rt, index);
    if acc < 0 {
        out.push(create(rt, t, index, filter, title, acc));
        return acc.min(departure);
    }
    let predicted = rt.prediction_ticks.get(index).copied().unwrap_or(-1);
    acc += predicted;
    if predicted == -1 {
        acc = -1;
    }
    out.push(create(rt, t, index, filter, title, acc));
    if acc != -1 {
        acc += departure;
    }
    if departure == -2 {
        acc = -2;
    }
    acc
}

/// `submitPredictions`.
pub fn submit(rt: &Runtime, t: &TrainInfo) -> Vec<Prediction> {
    let Some(s) = rt.schedule.as_ref() else { return Vec::new() };
    let count = s.entries.len();
    let mut acc = 0;
    let current = rt.current_entry as usize;
    let mut out: Vec<Option<Prediction>> = Vec::new();
    if rt.state != State::PostTransit && current < count {
        if let Some((name, distance, started)) = &t.destination {
            let speed = (t.throttle * t.max_speed).min((t.max_speed + t.max_turn_speed) / 2.0);
            let mut remaining = (distance / speed) as i32 * 2;
            if rt.prediction_ticks.len() > current && *started != 0.0 {
                let mut predicted = rt.prediction_ticks[current] as f32;
                if predicted > 0.0 {
                    predicted = (f64::from(predicted) * (distance / started).clamp(0.0, 1.0)) as f32;
                    remaining = (remaining + predicted as i32) / 2;
                }
            }
            acc += remaining;
            out.push(create(rt, t, current, name.clone(), &rt.current_title, acc));
            let departure = stay(rt, current);
            if departure != -2 {
                acc += departure;
            } else {
                acc = -2;
            }
        } else {
            predict_for_entry(rt, t, current, &rt.current_title, acc, &mut out);
        }
    } else {
        if let Some(name) = &t.current_station {
            out.push(create(rt, t, current, name.clone(), &rt.current_title, 0));
        }
        let departure = stay(rt, current);
        if departure == -2 {
            acc = -2;
        } else {
            acc += departure;
        }
    }
    let mut title = rt.current_title.clone();
    for i in 1..count {
        let index = (i + current) % count;
        if index == 0 && !s.cyclic {
            break;
        }
        let e = &s.entries[index];
        if e.instruction.kind == "rename" {
            title = e.instruction.text();
        } else {
            acc = predict_for_entry(rt, t, index, &title, acc, &mut out);
        }
    }
    out.into_iter().flatten().collect()
}

/// `refresh()`: the predictions of every train with a running schedule, by destination.
pub fn refresh(all: Vec<Prediction>) {
    let mut m = BY_DESTINATION.lock().unwrap();
    m.clear();
    for p in all {
        m.entry(p.destination.clone()).or_default().push(p);
    }
}

/// `prepare(filter, maxLines)`: the predictions for destinations matching `filter` (a glob),
/// soonest first (then by train name), at most `max_lines`.
pub fn prepare(filter: &str, max_lines: usize) -> Vec<Prediction> {
    let m = BY_DESTINATION.lock().unwrap();
    let mut list: Vec<Prediction> =
        m.iter().filter(|(k, _)| glob_matches(filter, k)).flat_map(|(_, v)| v.iter().cloned()).collect();
    list.sort_by(|a, b| a.compare_ticks().cmp(&b.compare_ticks()).then_with(|| a.train_name.cmp(&b.train_name)));
    list.truncate(max_lines);
    list
}

/// The arrivals a station's summary shows (`StationSummaryDisplaySource`: the predictions whose
/// destination is the station's name).
pub fn station_summary(host: &dyn mod_api::ServerHost, station: u128, max_lines: usize) -> Vec<Prediction> {
    let name = crate::trains::graph::with(host, |rw| rw.find_point(station).map(|(_, p)| super::runtime::station_name(p)));
    match name {
        Some(n) => prepare(&glob_escape(&n), max_lines),
        None => Vec::new(),
    }
}

/// A station name as a glob that matches only itself.
fn glob_escape(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if "*?[]{}\\".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trains::schedule_ui::schedule::{Entry, Input, Schedule};

    fn entry(station: &str, wait_s: i32) -> Entry {
        let mut i = Input::instruction("destination");
        i.data.insert("Text".into(), mod_api::Tag::String(station.into()));
        let mut d = Input::condition("delay");
        d.data.insert("Value".into(), mod_api::Tag::Int(wait_s));
        d.data.insert("TimeUnit".into(), mod_api::Tag::Int(1));
        Entry { instruction: i, conditions: vec![vec![d]] }
    }

    #[test]
    fn a_waiting_train_predicts_its_next_stop_after_its_wait() {
        let mut s = Schedule::default();
        s.entries = vec![entry("East", 5), entry("West", 5)];
        let rt = Runtime {
            schedule: Some(s),
            paused: false,
            current_entry: 0,
            state: State::PostTransit,
            prediction_ticks: vec![300, 400],
            ..Runtime::default()
        };
        let t = TrainInfo {
            id: 1,
            name: "A".into(),
            destination: None,
            current_station: Some("East".into()),
            throttle: 1.0,
            max_speed: 1.4,
            max_turn_speed: 0.7,
        };
        let p = submit(&rt, &t);
        assert_eq!(p.len(), 2, "{p:?}");
        // Here now; then West after the 100 tick wait and its 400 tick transit.
        assert_eq!((p[0].destination.as_str(), p[0].ticks), ("East", 0));
        assert_eq!((p[1].destination.as_str(), p[1].ticks), ("West", 500));
        // No title: the next destination's filter.
        assert_eq!(p[0].title, "West");
        refresh(p);
        assert_eq!(prepare("W*", 5).len(), 1);
        assert_eq!(prepare("*", 1).len(), 1);
    }
}
