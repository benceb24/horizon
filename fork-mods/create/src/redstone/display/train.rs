//! Train data for display links: the sinks package T7 (train schedules) writes to, and the three
//! train sources that read them (`TrainStatusDisplaySource`, `ObservedTrainNameSource`,
//! `StationSummaryDisplaySource` with `GlobalTrainDisplayData`).
//!
//! # For T7
//!
//! Call these on the server whenever the value changes (each call also refreshes the display
//! links reading that block, as Create's `DisplayLinkBlock.notifyGatherers` does):
//!
//! - [`train_status`]`(dimension, station_pos, status)`: what a station's present train is
//!   waiting for (`ScheduleRuntime.getWaitingStatus`), or None when the source shows nothing
//!   (no train, no schedule, paused, not `POST_TRANSIT`, or the last entry of a non-cyclic
//!   schedule). The station's position is its block's.
//! - [`observed_train`]`(dimension, observer_pos, name)`: the name of the train over a track
//!   observer (`TrackObserver.getCurrentTrain`), or None.
//! - [`departures`]`(predictions)`: every running train's predictions
//!   (`GlobalTrainDisplayData.refresh`, each `TrainDeparturePrediction`), replacing the last
//!   list. Create refreshes it every 40 ticks.
//!
//! The values are live data and kept in memory only: T7 sends them again after a reload.

use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::Text;

use super::board::{Layout, Section, MONOSPACE};
use super::sources::{lit, tr, Ctx, Stats};

/// `TrainDeparturePrediction`.
#[derive(Clone, Debug)]
pub struct Prediction {
    /// The train's name (`train.name`).
    pub train_name: Text,
    /// Ticks until it arrives, -1 when it can't be predicted.
    pub ticks: i32,
    /// `scheduleTitle`: the schedule entry's title (where it goes after).
    pub schedule_title: Text,
    /// The station name it is heading to (`destination`).
    pub destination: String,
}

type At = (String, [i32; 3]);

static STATUS: Mutex<Option<HashMap<At, Text>>> = Mutex::new(None);
static OBSERVED: Mutex<Option<HashMap<At, Text>>> = Mutex::new(None);
static DEPARTURES: Mutex<Vec<Prediction>> = Mutex::new(Vec::new());

fn put(map: &Mutex<Option<HashMap<At, Text>>>, dim: &str, pos: [i32; 3], value: Option<Text>) -> bool {
    let mut g = map.lock().unwrap();
    let m = g.get_or_insert_with(HashMap::new);
    let key = (dim.to_owned(), pos);
    let changed = m.get(&key) != value.as_ref();
    match value {
        Some(v) => {
            m.insert(key, v);
        }
        None => {
            m.remove(&key);
        }
    }
    changed
}

/// A station's train status (see the module docs).
pub fn train_status(dim: &str, station: [i32; 3], status: Option<Text>) {
    if put(&STATUS, dim, station, status) {
        super::notify_gatherers(dim, station);
    }
}

/// The train a track observer sees (see the module docs).
pub fn observed_train(dim: &str, observer: [i32; 3], name: Option<Text>) {
    if put(&OBSERVED, dim, observer, name) {
        super::notify_gatherers(dim, observer);
    }
}

/// Every train's departure predictions (see the module docs).
pub fn departures(predictions: Vec<Prediction>) {
    *DEPARTURES.lock().unwrap() = predictions;
}

pub(super) fn status(dim: &str, pos: [i32; 3]) -> Option<Text> {
    STATUS.lock().unwrap().as_ref()?.get(&(dim.to_owned(), pos)).cloned()
}

pub(super) fn observed(dim: &str, pos: [i32; 3]) -> Option<Text> {
    OBSERVED.lock().unwrap().as_ref()?.get(&(dim.to_owned(), pos)).cloned()
}

/// `Glob.toRegexPattern(filter, "")` matched against a name: `*` is any run of characters.
pub fn glob(filter: &str, name: &str) -> bool {
    let parts: Vec<&str> = filter.split('*').collect();
    if parts.len() == 1 {
        return filter == name;
    }
    let mut rest = name;
    for (i, part) in parts.iter().enumerate() {
        if i == 0 {
            let Some(r) = rest.strip_prefix(part) else { return false };
            rest = r;
        } else if i == parts.len() - 1 {
            return rest.ends_with(part);
        } else {
            let Some(at) = rest.find(part) else { return false };
            rest = &rest[at + part.len()..];
        }
    }
    true
}

/// `GlobalTrainDisplayData.prepare(filter, maxLines)`.
fn prepare(filter: &str, max: usize) -> Vec<Prediction> {
    let mut list: Vec<Prediction> = DEPARTURES.lock().unwrap().iter().filter(|p| glob(filter, &p.destination)).cloned().collect();
    let key = |p: &Prediction| if p.ticks == -1 { i32::MAX } else if p.ticks < 200 { 0 } else { p.ticks };
    list.sort_by(|a, b| key(a).cmp(&key(b)).then_with(|| a.train_name.plain().cmp(&b.train_name.plain())));
    list.truncate(max);
    list
}

/// `StationSummaryDisplaySource.provideFlapDisplayText`.
pub(super) fn summary(ctx: &mut Ctx<'_>, stats: Stats) -> Vec<Vec<Text>> {
    let filter = match ctx.config.get(&"Filter".into()) {
        Some(mod_api::Tag::String(s)) => s.to_string_lossy(),
        _ => String::new(),
    };
    let platform = filter.contains('*');
    let mut list = Vec::new();
    for p in prepare(&filter, stats.rows.max(0) as usize) {
        let mut lines = Vec::new();
        if p.ticks == -1 || p.ticks >= 11700 {
            lines.push(lit(" "));
            lines.push(lit(" ~ "));
        } else if p.ticks < 200 {
            lines.push(lit(" "));
            lines.push(tr("display_source.station_summary.now", Vec::new()));
        } else {
            let mut min = p.ticks / 1200;
            let mut sec = p.ticks / 20 % 60;
            sec = ((sec as f32) / 15.0).ceil() as i32 * 15;
            if sec == 60 {
                min += 1;
                sec = 0;
            }
            lines.push(if min > 0 { lit(min.to_string()) } else { lit(" ") });
            lines.push(if min > 0 {
                tr("display_source.station_summary.minutes", Vec::new())
            } else {
                tr("display_source.station_summary.seconds", vec![lit(sec.to_string())])
            });
        }
        lines.push(p.train_name.clone());
        lines.push(p.schedule_title.clone());
        if platform {
            let mut name = p.destination.clone();
            for s in filter.split('*') {
                if !s.is_empty() {
                    name = name.replace(s, "");
                }
            }
            lines.push(lit(name.replace('*', "?").trim()));
        }
        list.push(lines);
    }
    while (list.len() as i32) < stats.rows {
        let mut empty = vec![lit(" "), lit(" . "), lit(" "), lit(" ")];
        if platform {
            empty.push(lit(" "));
        }
        list.push(empty);
    }
    list
}

/// `StationSummaryDisplaySource.loadFlapDisplayLayout`.
pub(super) fn summary_layout(ctx: &Ctx<'_>, x_size: i32, layout: &mut Layout) {
    let conf = &*ctx.config;
    let name_column = crate::kinetics::world::get_i32(conf, "NameColumn");
    let platform_column = crate::kinetics::world::get_i32(conf, "PlatformColumn");
    let platform = matches!(conf.get(&"Filter".into()), Some(mod_api::Tag::String(s)) if s.to_string_lossy().contains('*'));
    let key = format!("StationSummary{name_column}{platform}{platform_column}");
    if layout.is(&key) {
        return;
    }
    let time_width = 20.0;
    let gap = 8.0;
    let mut platform_width = platform_column as f32 * MONOSPACE;
    let mut total = x_size as f32 * 32.0 - 4.0 - gap * 2.0;
    total = total - time_width - MONOSPACE;
    platform_width = platform_width.min(total - gap);
    platform_width = ((platform_width / MONOSPACE) as i32) as f32 * MONOSPACE;
    if platform {
        total = total - gap - platform_width;
    }
    if platform_width == 0.0 && platform {
        total += gap;
    }
    let name_width = (name_column as f32 / 100.0 * total / MONOSPACE) as i32;
    let destination_width = ((1.0 - name_column as f32 / 100.0) * total / MONOSPACE).round() as i32;
    let mut sections = vec![
        Section::new(MONOSPACE, "numeric", false, false),
        Section::new(time_width, "arrival_time", true, true),
        Section::new(name_width as f32 * MONOSPACE, "alphabet", false, name_width > 0),
        Section::new(destination_width as f32 * MONOSPACE, "alphabet", false, platform && destination_width > 0 && platform_width > 0.0),
    ];
    if platform {
        sections.push(Section::new(platform_width, "numeric", false, false).right_aligned());
    }
    layout.configure(&key, sections);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn globs() {
        assert!(glob("Station", "Station"));
        assert!(!glob("Station", "Station 2"));
        assert!(glob("Station*", "Station 2"));
        assert!(glob("*Platform*", "North Platform 3"));
        assert!(!glob("A*B", "AC"));
    }
}
