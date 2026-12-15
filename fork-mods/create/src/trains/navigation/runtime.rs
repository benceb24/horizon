//! `ScheduleRuntime`: `tick`, `tickConditions`, `startCurrentInstruction`, `destinationReached`,
//! `setSchedule`, `discardSchedule`, `returnSchedule`, and the run half of every instruction
//! (`start`) and condition (`tickCompletion`).
//!
//! Cargo comes from the carriages' carried inventories (`contraptions::storage`): chests, barrels
//! and the like. Fluid tanks aren't carried by trains yet, so fluid thresholds see none. The
//! package instructions run in `packages::shop::mail` (L6).

use std::collections::BTreeMap;

use mod_api::{Compound, Host, ItemStack, LevelRef, MovingStructureId, ServerHost, Tag};

use super::conductors;
use super::drive::Cx;
use super::search::{self, Discovered, EdgeKey, Searching, World};
use super::state::{Runtime, State};
use super::stations;
use crate::trains::graph::model::{EdgePoint, Graph, PointType};
use crate::trains::graph::railways::Railways;
use crate::trains::schedule_ui::schedule::{Input, Schedule, glob_matches};
use crate::trains::station::station::DEFAULT_NAME;

/// Another train, as the searches see it (taken once per level tick).
#[derive(Clone, Debug)]
pub struct Other {
    pub id: u128,
    pub graph: Option<u128>,
    /// `getNavigationPenalty`.
    pub penalty: i32,
    /// `getEndpointEdges`.
    pub ends: Vec<EdgeKey>,
    pub station: Option<u128>,
    pub distance_to_destination: f64,
}

/// The world beyond the train, for a runtime tick.
pub struct Env<'a> {
    pub host: &'a dyn ServerHost,
    pub rw: &'a Railways,
    pub level: LevelRef,
    pub others: &'a [Other],
}

/// `GlobalStation.name`.
pub fn station_name(p: &EdgePoint) -> String {
    match p.extra.get(&"Name".into()) {
        Some(Tag::String(s)) => s.to_string_lossy(),
        _ => DEFAULT_NAME.to_owned(),
    }
}

impl Env<'_> {
    fn graph(&self, cx: &Cx<'_>) -> Option<&Graph> {
        cx.t.graph.and_then(|g| self.rw.graph(g))
    }

    /// `findPathTo(destinations, maxCost)` for train `cx`.
    pub fn find_path_to(&self, cx: &Cx<'_>, destinations: &[&EdgePoint], max_cost: f64) -> Option<Discovered> {
        let g = self.graph(cx)?;
        let me = cx.t.id;
        let my_station = cx.t.station;
        let present = |s: u128| {
            stations::present(s, |t| {
                if t == me { my_station } else { self.others.iter().find(|o| o.id == t).and_then(|o| o.station) }
            })
        };
        let mut penalties: BTreeMap<EdgeKey, i32> = BTreeMap::new();
        if max_cost >= 0.0 {
            for o in self.others.iter().filter(|o| o.id != me && o.graph == Some(g.id)) {
                for [a, b] in &o.ends {
                    for key in [[a.clone(), b.clone()], [b.clone(), a.clone()]] {
                        if g.edge(&key[0], &key[1]).is_some() {
                            *penalties.entry(key).or_insert(0) += o.penalty / 2;
                        }
                    }
                }
            }
        }
        let w = World {
            rw: self.rw,
            graph: g,
            train: me,
            ticks_waiting: cx.mine.extra.ticks_waiting_for_signal,
            present: &present,
            penalties,
        };
        let lead = cx.t.carriages.first().map(|c| crate::trains::motion::tick::leading_point(c).clone())?;
        let trail = cx.t.carriages.last().map(|c| crate::trains::motion::tick::trailing_point(c).clone())?;
        let s = Searching {
            leading: &lead,
            trailing: &trail,
            navigating: cx.live.tr.nav.destination.map(|_| cx.live.tr.nav.destination_behind),
            forward_conductor: conductors::forward(cx.t),
            backward_conductor: conductors::backward(cx.t),
            double_ended: cx.t.double_ended,
            paused: cx.rt.paused,
        };
        search::find_path_to(&w, &s, destinations, max_cost)
    }
}

/// `checkEndOfScheduleReached`.
fn end_reached(rt: &mut Runtime) -> bool {
    let n = rt.schedule.as_ref().map_or(0, |s| s.entries.len()) as i32;
    if rt.current_entry < n {
        return false;
    }
    rt.current_entry = 0;
    if !rt.schedule.as_ref().is_some_and(|s| s.cyclic) {
        rt.paused = true;
        rt.completed = true;
    }
    true
}

/// `DestinationInstruction.start`.
fn start_destination(cx: &mut Cx<'_>, env: &Env<'_>, filter: &str) -> Option<Discovered> {
    if !conductors::forward(cx.t) && !conductors::backward(cx.t) {
        cx.missing_conductor();
        cx.rt.cooldown = 40;
        return None;
    }
    let g = env.graph(cx)?;
    let valid: Vec<&EdgePoint> =
        g.points_of(PointType::Station).filter(|p| glob_matches(filter, &station_name(p))).collect();
    let any = !valid.is_empty();
    let best = env.find_path_to(cx, &valid, f64::MAX);
    if best.is_none() {
        if any {
            cx.failed_navigation();
        } else {
            cx.failed_navigation_no_target(filter);
        }
        cx.rt.cooldown = 40;
    }
    best
}

/// `startCurrentInstruction`.
pub fn start_current_instruction(cx: &mut Cx<'_>, env: &Env<'_>) -> Option<Discovered> {
    if end_reached(cx.rt) {
        return None;
    }
    let entry = cx.rt.schedule.as_ref()?.entries.get(cx.rt.current_entry as usize)?.clone();
    let i = &entry.instruction;
    match i.kind {
        "destination" => start_destination(cx, env, &i.text()),
        "rename" => {
            cx.rt.current_title = i.text();
            cx.rt.state = State::PreTransit;
            cx.rt.current_entry += 1;
            None
        }
        "throttle" => {
            cx.live.saved.throttle = f64::from(i.throttle());
            cx.rt.state = State::PreTransit;
            cx.rt.current_entry += 1;
            None
        }
        // `DeliverPackagesInstruction` / `FetchPackagesInstruction` (L6's station ports).
        "package_delivery" => crate::packages::shop::mail::start_delivery(cx, env),
        "package_retrieval" => crate::packages::shop::mail::start_retrieval(cx, env, &i.text()),
        _ => {
            cx.rt.state = State::PreTransit;
            cx.rt.current_entry += 1;
            None
        }
    }
}

/// `destinationReached`.
pub fn destination_reached(cx: &mut Cx<'_>) {
    let rt = &mut *cx.rt;
    if rt.state != State::InTransit {
        return;
    }
    rt.state = State::PostTransit;
    rt.condition_progress.clear();
    rt.condition_context.clear();
    rt.arrivals += 1;
    cx.mine.idle_ticks = 0;
    let cur = rt.current_entry as usize;
    if rt.ticks_in_transit > 0 && cur < rt.prediction_ticks.len() {
        let current = rt.prediction_ticks[cur];
        if current > 0 {
            rt.ticks_in_transit = (current + rt.ticks_in_transit) / 2;
        }
        rt.prediction_ticks[cur] = rt.ticks_in_transit;
    }
    if let Some(e) = rt.schedule.as_ref().and_then(|s| s.entries.get(cur)) {
        for _ in 0..e.conditions.len() {
            rt.condition_progress.push(0);
            rt.condition_context.push(Compound::new());
        }
    }
}

/// `setSchedule(schedule, auto)`.
pub fn set_schedule(cx: &mut Cx<'_>, schedule: Schedule, auto: bool) {
    let arrivals = cx.rt.arrivals;
    *cx.rt = Runtime::default();
    cx.rt.arrivals = arrivals;
    let n = schedule.entries.len() as i32;
    cx.rt.current_entry = schedule.saved_progress.clamp(0, (n - 1).max(0));
    cx.rt.prediction_ticks = vec![-1; schedule.entries.len()];
    cx.rt.schedule = Some(schedule);
    cx.rt.paused = false;
    cx.rt.auto = auto;
    // `TrainStatus.newSchedule`.
    cx.mine.status_navigation = false;
    cx.mine.status_conductor = false;
}

/// `discardSchedule`.
pub fn discard_schedule(cx: &mut Cx<'_>) {
    cx.cancel_navigation();
    let arrivals = cx.rt.arrivals;
    *cx.rt = Runtime::default();
    cx.rt.arrivals = arrivals;
}

/// `returnSchedule`: the schedule as an item's `create:train_schedule` (with its progress), or
/// None for an auto schedule; the train loses it either way.
pub fn return_schedule(cx: &mut Cx<'_>) -> Option<Option<Compound>> {
    let mut s = cx.rt.schedule.clone()?;
    s.saved_progress = cx.rt.current_entry;
    let auto = cx.rt.auto;
    discard_schedule(cx);
    Some((!auto).then(|| s.write()))
}

/// The carriages' carried inventories: every stack.
fn cargo(host: &dyn ServerHost, cx: &Cx<'_>) -> Vec<Option<ItemStack>> {
    let mut out = Vec::new();
    for c in &cx.t.carriages {
        let sid = MovingStructureId::from_raw(c.structure);
        let Some(blocks) = host.structure_blocks(sid) else { continue };
        let locals: Vec<[i32; 3]> = blocks.iter().map(|b| b.pos).collect();
        for m in crate::contraptions::storage::mounted(host, sid, &locals) {
            out.extend(m.slots);
        }
    }
    out
}

/// A number that changes when the cargo does (`TrainCargoManager.getVersion`).
fn cargo_version(host: &dyn Host, stacks: &[Option<ItemStack>]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |b: &[u8]| {
        for x in b {
            h ^= u64::from(*x);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    };
    for (i, s) in stacks.iter().enumerate() {
        eat(&(i as u32).to_le_bytes());
        if let Some(s) = s {
            eat(s.item().id(host).as_bytes());
            eat(&s.count().to_le_bytes());
        }
    }
    h
}

fn int(c: &Compound, k: &str) -> i32 {
    match c.get(&k.into()) {
        Some(Tag::Int(i)) => *i,
        _ => 0,
    }
}

fn put(c: &mut Compound, k: &str, v: i32) {
    c.insert(k.into(), Tag::Int(v));
}

/// `ScheduleWaitCondition.requestStatusToUpdate`.
fn request_status(c: &mut Compound) {
    let v = int(c, "StatusVersion") + 1;
    put(c, "StatusVersion", v);
}

/// `TimedWaitCondition.requestDisplayIfNecessary`.
fn request_display_if_necessary(cond: &Input, c: &mut Compound, time: i32) {
    let until = cond.total_wait_ticks() - time;
    if until < 1200 && until % 100 == 0 || until >= 1200 && until % 1200 == 0 {
        request_status(c);
    }
}

/// `CargoThresholdCondition.Ops.test`.
fn ops(op: usize, current: i32, target: i32) -> bool {
    match op {
        1 => current < target,
        2 => current == target,
        _ => current > target,
    }
}

/// The station block of the train's current station: (level, position).
fn station_block(env: &Env<'_>, cx: &Cx<'_>) -> Option<(LevelRef, [i32; 3])> {
    let s = cx.t.station?;
    let (_, p) = env.rw.find_point(s)?;
    let (dim, pos) = p.block.clone()?;
    Some((env.host.level(&dim)?, pos))
}

/// `tickCompletion(level, train, context)` of one condition.
fn tick_completion(env: &Env<'_>, cx: &mut Cx<'_>, cond: &mut Input, c: &mut Compound, cargo_now: &mut Option<(Vec<Option<ItemStack>>, u64)>) -> bool {
    let host = env.host;
    let mut cargo_of = |cx: &Cx<'_>| -> (Vec<Option<ItemStack>>, u64) {
        if cargo_now.is_none() {
            let stacks = cargo(host, cx);
            let v = cargo_version(host, &stacks);
            *cargo_now = Some((stacks, v));
        }
        cargo_now.clone().unwrap()
    };
    match cond.kind {
        "delay" => {
            let time = int(c, "Time");
            if time >= cond.total_wait_ticks() {
                return true;
            }
            put(c, "Time", time + 1);
            request_display_if_necessary(cond, c, time);
            false
        }
        "time_of_day" => {
            let rotation = cond.rotation_ticks();
            let day = env.level.day_time(host).unwrap_or(0);
            let day_time = (day % i64::from(rotation)) as i32;
            let hour = int(&cond.data, "Hour");
            let minute = int(&cond.data, "Minute");
            let target = ((f64::from((hour + 18) % 24 * 1000) + (minute as f32 / 60.0 * 1000.0).ceil() as f64)
                % f64::from(rotation)) as i32;
            let diff = day_time - target;
            diff >= 0 && 40 >= diff
        }
        "idle" => {
            let idle = cx.mine.idle_ticks;
            put(c, "Time", idle);
            request_display_if_necessary(cond, c, idle);
            idle > cond.total_wait_ticks()
        }
        "item_threshold" | "fluid_threshold" => {
            // `LazyTickedScheduleCondition` every 20 ticks, then `CargoThresholdCondition`.
            let mut time = int(c, "Time");
            if time % 20 == 0 {
                let (stacks, version) = cargo_of(cx);
                let last = if c.contains_key(&"LastChecked".into()) { int(c, "LastChecked") } else { -1 };
                let status = version as i32;
                if status != last {
                    put(c, "LastChecked", status);
                    let op = cond.operator();
                    let target = cond.threshold();
                    let done = if cond.kind == "fluid_threshold" {
                        // No carried tanks: no fluid.
                        put(c, "CurrentDisplay", 0);
                        request_status(c);
                        ops(op, 0, target * 1000)
                    } else {
                        let filter = cond.item(0).unwrap_or_default();
                        let in_stacks = cond.in_stacks();
                        let mut found = 0;
                        for s in stacks.iter().flatten() {
                            if !filter.is_empty() && !crate::logistics::filter::test(host, &filter, s) {
                                continue;
                            }
                            if in_stacks {
                                let max = host.max_stack_size(s.item()).unwrap_or(64);
                                found += i32::from(s.count() == max);
                            } else {
                                found += s.count() as i32;
                            }
                        }
                        put(c, "CurrentDisplay", found);
                        request_status(c);
                        ops(op, found, target)
                    };
                    if done {
                        return true;
                    }
                }
                time = 0;
            }
            put(c, "Time", time + 1);
            false
        }
        "redstone_link" => {
            let key = (
                crate::redstone::link::frequency_of(&cond.item(0).unwrap_or_default()),
                crate::redstone::link::frequency_of(&cond.item(1).unwrap_or_default()),
            );
            let powered = crate::redstone::link::power(env.level, &key, None) > 0;
            powered != cond.low_activation()
        }
        "player_count" => {
            let prev = int(c, "PrevPlayerCount");
            let present = conductors::player_passengers(host, cx.t);
            let target = cond.player_target();
            put(c, "PrevPlayerCount", present);
            if prev != present {
                request_status(c);
            }
            if cond.can_overshoot() { present >= target } else { present == target }
        }
        "unloaded" => {
            // `!isPositionEntityTicking(station)`: the port asks whether its chunk is loaded.
            let Some((level, pos)) = station_block(env, cx) else { return false };
            !level.is_loaded(host, pos)
        }
        "powered" => {
            let Some((level, pos)) = station_block(env, cx) else { return false };
            level.is_loaded(host, pos) && level.has_neighbor_signal(host, pos)
        }
        _ => false,
    }
}

/// `tickConditions`, with the carriages' `tickIdleCargoTracker`.
fn tick_conditions(cx: &mut Cx<'_>, env: &Env<'_>) {
    let Some(schedule) = cx.rt.schedule.clone() else { return };
    let cur = cx.rt.current_entry as usize;
    let Some(entry) = schedule.entries.get(cur) else { return };
    if !entry.instruction.supports_conditions() {
        cx.rt.state = State::PreTransit;
        cx.rt.current_entry += 1;
        return;
    }
    let n = entry.conditions.len();
    cx.rt.condition_progress.resize(n, 0);
    cx.rt.condition_context.resize(n, Compound::new());
    let mut cargo_now = None;
    let mut changed_schedule = false;
    let mut conditions = entry.conditions.clone();
    for i in 0..n {
        let progress = cx.rt.condition_progress[i];
        let list = &mut conditions[i];
        if progress as usize >= list.len() {
            cx.rt.state = State::PreTransit;
            cx.rt.current_entry += 1;
            return;
        }
        let mut tag = cx.rt.condition_context[i].clone();
        let cond = &mut list[progress as usize];
        let before = cond.clone();
        if tick_completion(env, cx, cond, &mut tag, &mut cargo_now) {
            cx.rt.condition_context[i] = Compound::new();
            cx.rt.condition_progress[i] = progress + 1;
        } else {
            cx.rt.condition_context[i] = tag;
        }
        changed_schedule |= *cond != before;
    }
    if changed_schedule
        && let Some(s) = cx.rt.schedule.as_mut()
        && let Some(e) = s.entries.get_mut(cur)
    {
        e.conditions = conditions;
    }
    // `tickIdleCargoTracker`.
    let (stacks, version) = match cargo_now {
        Some(c) => c,
        None => {
            let stacks = cargo(env.host, cx);
            let v = cargo_version(env.host, &stacks);
            (stacks, v)
        }
    };
    let _ = stacks;
    if version != cx.mine.cargo {
        cx.mine.cargo = version;
        cx.mine.idle_ticks = 0;
    } else {
        cx.mine.idle_ticks += 1;
    }
}

/// `ScheduleRuntime.tick`.
pub fn tick(cx: &mut Cx<'_>, env: &Env<'_>) {
    if cx.rt.schedule.is_none() || cx.rt.paused || cx.t.derailed {
        return;
    }
    if cx.live.tr.nav.destination.is_some() {
        cx.rt.ticks_in_transit += 1;
        return;
    }
    if end_reached(cx.rt) {
        return;
    }
    let ready = cx.rt.cooldown <= 0;
    cx.rt.cooldown -= 1;
    if !ready || cx.rt.state == State::InTransit {
        return;
    }
    if cx.rt.state == State::PostTransit {
        tick_conditions(cx, env);
        return;
    }
    let Some(next) = start_current_instruction(cx, env) else { return };
    cx.successful_navigation();
    if Some(next.destination) == cx.t.station {
        cx.rt.state = State::InTransit;
        destination_reached(cx);
    } else if cx.start_navigation(Some(next)) != -1.0 {
        cx.rt.state = State::InTransit;
        cx.rt.ticks_in_transit = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trains::schedule_ui::schedule::Entry;

    #[test]
    fn the_schedule_ends_or_loops() {
        let mut s = Schedule::default();
        s.entries.push(Entry { instruction: Input::instruction("destination"), conditions: Vec::new() });
        let mut rt = Runtime { schedule: Some(s.clone()), paused: false, current_entry: 1, ..Runtime::default() };
        assert!(end_reached(&mut rt));
        assert_eq!(rt.current_entry, 0);
        assert!(!rt.paused, "a looping schedule goes on");
        s.cyclic = false;
        let mut rt = Runtime { schedule: Some(s), paused: false, current_entry: 1, ..Runtime::default() };
        assert!(end_reached(&mut rt));
        assert!(rt.paused && rt.completed);
    }

    #[test]
    fn threshold_operators() {
        assert!(ops(0, 33, 32));
        assert!(!ops(0, 32, 32));
        assert!(ops(1, 0, 1));
        assert!(ops(2, 5, 5));
    }
}
