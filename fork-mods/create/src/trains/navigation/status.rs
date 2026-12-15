//! What display links read of running trains (package F6):
//!
//! - `ScheduleRuntime.getWaitingStatus` and each condition's `getWaitingStatus`, which
//!   `TrainStatusDisplaySource` shows for the train at a station;
//! - the train name over a track observer (`ObservedTrainNameSource`).
//!
//! [`feed`] runs after the schedules tick and hands both to R3's sinks
//! (`redstone::display::train_status`, `observed_train`), which refresh the links reading that
//! station or observer when the text changes (Create: `displayLinkUpdateRequested` and
//! `DisplayLinkBlock.notifyGatherers`).

use std::collections::BTreeMap;
use std::sync::Mutex;

use mod_api::{Compound, LevelRef, ServerHost, Tag, Text};

use super::state::{Runtime, State};
use crate::trains::graph::model::PointType;
use crate::trains::schedule_ui::schedule::{lang_args, Input};
use crate::trains::station::train::Train;

fn int(c: &Compound, k: &str) -> i32 {
    match c.get(&k.into()) {
        Some(Tag::Int(i)) => *i,
        _ => 0,
    }
}

/// `TimedWaitCondition.getWaitingStatus` (`delay`, `idle`).
fn timed(cond: &Input, tag: &Compound) -> Text {
    let until = cond.total_wait_ticks() - int(tag, "Time");
    let minutes = until >= 1200;
    let num = if minutes {
        (until as f32 / 1200.0).floor() as i32
    } else {
        ((until as f32 / 100.0).ceil() as f64 * 5.0) as i32
    };
    let key = match (minutes, num == 1) {
        (true, true) => "generic.daytime.minute",
        (true, false) => "generic.unit.minutes",
        (false, true) => "generic.daytime.second",
        (false, false) => "generic.unit.seconds",
    };
    lang_args(
        &format!("schedule.condition.{}.status", cond.kind),
        vec![Text::literal(format!("{num} ")).append(lang_args(key, Vec::new()))],
    )
}

/// `CargoThresholdCondition`'s status (`ItemThresholdCondition`, `FluidThresholdCondition`).
fn threshold(cond: &Input, tag: &Compound) -> Text {
    if !tag.contains_key(&"CurrentDisplay".into()) {
        return Text::literal("");
    }
    let shown = int(tag, "CurrentDisplay");
    // `Ops`: GREATER, LESS, EQUAL.
    let offset = match cond.operator() {
        1 => -1,
        0 => 1,
        _ => 0,
    };
    let target = cond.clone().threshold();
    let unit = if cond.kind == "fluid_threshold" {
        "buckets"
    } else if cond.in_stacks() {
        "stacks"
    } else {
        "items"
    };
    lang_args(
        "schedule.condition.threshold.status",
        vec![
            Text::literal(shown.to_string()),
            Text::literal((target + offset).max(0).to_string()),
            lang_args(&format!("schedule.condition.threshold.{unit}"), Vec::new()),
        ],
    )
}

/// `TimeOfDayCondition.getWaitingStatus`.
fn time_of_day(cond: &Input, day_time: i64) -> Text {
    let rotation = i64::from(cond.rotation_ticks().max(1));
    let hour = int(&cond.data, "Hour");
    let minute = int(&cond.data, "Minute");
    let now = day_time % rotation;
    let target = ((f64::from((hour + 18) % 24 * 1000) + (minute as f32 / 60.0 * 1000.0).ceil() as f64) % rotation as f64) as i64;
    let mut diff = target - now;
    if diff < 0 {
        diff += rotation;
    }
    let departure = ((day_time + diff) as i32).rem_euclid(24000);
    let h = (departure / 1000 + 6) % 24;
    let m = departure % 1000 * 60 / 1000;
    lang_args("schedule.condition.time_of_day.status", Vec::new()).append(cond.digital(h, m, false))
}

/// `ScheduleWaitCondition.getWaitingStatus` of one condition.
pub fn condition_status(cond: &Input, tag: &Compound, day_time: i64, players: i32) -> Text {
    match cond.kind {
        "delay" | "idle" => timed(cond, tag),
        "item_threshold" | "fluid_threshold" => threshold(cond, tag),
        "time_of_day" => time_of_day(cond, day_time),
        "player_count" => lang_args(
            "schedule.condition.player_count.status",
            vec![Text::literal(players.to_string()), Text::literal(cond.player_target().to_string())],
        ),
        "redstone_link" => lang_args("schedule.condition.redstone_link.status", Vec::new()),
        "powered" => lang_args("schedule.condition.powered.status", Vec::new()),
        "unloaded" => lang_args("schedule.condition.unloaded.status", Vec::new()),
        _ => Text::literal(""),
    }
}

/// `TrainStatusDisplaySource.provideLine` past the station check: None is `EMPTY_LINE`.
pub fn train_status(rt: &Runtime, day_time: i64, players: i32) -> Option<Text> {
    let schedule = rt.schedule.as_ref()?;
    if rt.paused || rt.state != State::PostTransit {
        return None;
    }
    let cur = rt.current_entry;
    if cur == schedule.entries.len() as i32 - 1 && !schedule.cyclic {
        return None;
    }
    // `getWaitingStatus`: the first column's current condition.
    let entry = schedule.entries.get(cur.max(0) as usize)?;
    let list = entry.conditions.first()?;
    let progress = *rt.condition_progress.first()?;
    let tag = rt.condition_context.first()?;
    let cond = list.get(progress.max(0) as usize);
    Some(cond.map_or_else(|| Text::literal(""), |c| condition_status(c, tag, day_time, players)))
}

/// The stations and observers fed last time, per dimension, so a station a train left (or an
/// observer it passed) is cleared.
static FED: Mutex<BTreeMap<String, (Vec<[i32; 3]>, Vec<[i32; 3]>)>> = Mutex::new(BTreeMap::new());

/// After the schedules ticked in `level`: every station block with a train at it gets that
/// train's waiting status, every observer block the name of the train over it.
pub fn feed(host: &dyn ServerHost, level: LevelRef) {
    let dim = level.dimension_id().to_owned();
    let day_time = level.day_time(host).unwrap_or(0);
    let trains: Vec<Train> = crate::trains::station::train::with(host, |ts| ts.trains.clone());
    let mut stations: Vec<([i32; 3], Option<Text>)> = Vec::new();
    let mut observers: Vec<([i32; 3], Option<Text>)> = Vec::new();
    crate::trains::graph::with(host, |rw| {
        for t in &trains {
            let Some(s) = t.station else { continue };
            let Some((_, p)) = rw.find_point(s) else { continue };
            let Some((d, pos)) = p.block.clone() else { continue };
            if *d != *dim {
                continue;
            }
            let rt = Runtime::of(&t.extra);
            let players = super::conductors::player_passengers(host, t);
            stations.push((pos, train_status(&rt, day_time, players)));
        }
        for g in &rw.graphs {
            for p in g.points.values() {
                if p.kind != PointType::Observer {
                    continue;
                }
                let Some((d, pos)) = p.block.clone() else { continue };
                if *d != *dim {
                    continue;
                }
                let id = p.extra.get(&"TrainId".into()).and_then(crate::trains::graph::model::uuid_of);
                let name = id.and_then(|id| trains.iter().find(|t| t.id == id)).map(|t| t.name.text());
                observers.push((pos, name));
            }
        }
    });
    let mut fed = FED.lock().unwrap();
    let (old_stations, old_observers) = fed.remove(&dim).unwrap_or_default();
    for pos in old_stations {
        if !stations.iter().any(|(p, _)| *p == pos) {
            crate::redstone::display::train_status(&dim, pos, None);
        }
    }
    for pos in old_observers {
        if !observers.iter().any(|(p, _)| *p == pos) {
            crate::redstone::display::observed_train(&dim, pos, None);
        }
    }
    let new_stations = stations.iter().map(|(p, _)| *p).collect();
    let new_observers = observers.iter().map(|(p, _)| *p).collect();
    for (pos, status) in stations {
        crate::redstone::display::train_status(&dim, pos, status);
    }
    for (pos, name) in observers {
        crate::redstone::display::observed_train(&dim, pos, name);
    }
    fed.insert(dim, (new_stations, new_observers));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn delay(value: i32, unit: i32) -> Input {
        let mut c = Input::condition("delay");
        c.data.insert("Value".into(), Tag::Int(value));
        c.data.insert("TimeUnit".into(), Tag::Int(unit));
        c
    }

    #[test]
    fn timed_status_rounds_to_five_seconds_then_minutes() {
        let mut tag = Compound::new();
        tag.insert("Time".into(), Tag::Int(0));
        // 10 seconds left: ceil(200 / 100) * 5 = 10 seconds.
        let t = timed(&delay(10, 1), &tag);
        assert!(format!("{t:?}").contains("10 "), "{t:?}");
        // 3 minutes left: floor(3600 / 1200) = 3 minutes.
        let t = timed(&delay(3, 2), &tag);
        assert!(format!("{t:?}").contains("3 ") && format!("{t:?}").contains("unit.minutes"), "{t:?}");
    }
}
