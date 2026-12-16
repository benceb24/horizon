//! `Navigation`'s driving half: `tick` (conductors, the station reservation, the signal scout
//! that finds the next red signal and reserves free signal blocks ahead, braking to the station
//! or the signal, slowing for curves), `startNavigation`, `cancelNavigation`,
//! `currentSignalResolved`, `reserveChain`, and `Train.updateNavigationTarget`'s refreshes.
//!
//! The live fields (`destination`, `currentPath`, distances, `waitingForSignal`) are T4's
//! [`Nav`], which the train's tick follows; the rest is [`Mine`].

use std::collections::BTreeMap;
use std::sync::Mutex;

use mod_api::Text;

use super::conductors;
use super::search::{Discovered, EdgeKey, can_approach_from};
use super::state::{NavExtra, Runtime, State};
use super::stations;
use crate::trains::graph::location::NodeLoc;
use crate::trains::graph::model::{Edge, EdgePoint, Graph, PointType};
use crate::trains::graph::railways::Railways;
use crate::trains::motion::state::{Nav, style};
use crate::trains::motion::tick::{self, Live};
use crate::trains::signal::boundary::{self, SignalType};
use crate::trains::signal::groups;
use crate::trains::station::train::{Point, Train};

/// What the port keeps of a train in memory beside T4's: `Navigation`'s other fields,
/// `waitingForChainedGroups`, `TrainStatus.navigation` / `conductor`, the idle cargo tracker.
#[derive(Clone, Debug, Default)]
pub struct Mine {
    pub extra: NavExtra,
    /// `waitingForChainedGroups`: group → (signal, side).
    pub chained: BTreeMap<u128, (u128, bool)>,
    pub status_navigation: bool,
    pub status_conductor: bool,
    /// The game time this train's keys were last written (see `state::TICK_KEY`).
    pub last_tick: i64,
    /// `TrainCargoManager.ticksSinceLastExchange` and the cargo it last saw.
    pub idle_ticks: i32,
    pub cargo: u64,
    /// The destination as it was when the port last stored the train (to tell when T4
    /// cancelled it).
    pub dest_before: Option<u128>,
}

pub static MINE: Mutex<BTreeMap<u128, Mine>> = Mutex::new(BTreeMap::new());

/// One train, while T7 works on it.
pub struct Cx<'a> {
    pub t: &'a mut Train,
    pub live: &'a mut Live,
    pub mine: &'a mut Mine,
    pub rt: &'a mut Runtime,
}

impl Cx<'_> {
    pub fn nav(&mut self) -> &mut Nav {
        &mut self.live.tr.nav
    }

    /// `TrainStatus.displayInformation(key, good, args)`.
    pub fn status(&mut self, key: &str, good: bool, args: Vec<Text>) {
        let line = Text::literal(" - ".to_owned()).with_style(style(0xAAAAAA)).append(
            Text::translate(&format!("create.train.status.{key}"), args)
                .with_style(style(if good { 14019778 } else { 16765876 })),
        );
        let q = &mut self.live.tr.status.queued;
        q.push(line);
        if q.len() > 3 {
            q.remove(0);
        }
    }

    pub fn failed_navigation(&mut self) {
        if !self.mine.status_navigation {
            self.status("no_path", false, Vec::new());
            self.mine.status_navigation = true;
        }
    }

    pub fn failed_navigation_no_target(&mut self, filter: &str) {
        if !self.mine.status_navigation {
            self.status("no_match", false, vec![Text::literal(filter.to_owned())]);
            self.mine.status_navigation = true;
        }
    }

    pub fn successful_navigation(&mut self) {
        if self.mine.status_navigation {
            self.status("navigation_success", true, Vec::new());
            self.mine.status_navigation = false;
        }
    }

    pub fn found_conductor(&mut self) {
        if self.mine.status_conductor {
            self.status("found_driver", true, Vec::new());
            self.mine.status_conductor = false;
        }
    }

    pub fn missing_conductor(&mut self) {
        if !self.mine.status_conductor {
            self.status("missing_driver", false, Vec::new());
            self.mine.status_conductor = true;
        }
    }

    pub fn missing_correct_conductor(&mut self) {
        if !self.mine.status_conductor {
            self.status("opposite_driver", false, Vec::new());
            self.mine.status_conductor = true;
        }
    }

    /// `Train.leaveStation`.
    pub fn leave_station(&mut self) {
        if let Some(s) = self.t.station.take() {
            stations::cancel_reservation(s, self.t.id);
        }
    }

    /// `ScheduleRuntime.transitInterrupted`.
    pub fn transit_interrupted(&mut self) {
        if self.rt.schedule.is_some() && self.rt.state == State::InTransit {
            self.rt.state = State::PreTransit;
            self.rt.cooldown = 0;
        }
    }

    /// `Navigation.cancelNavigation`.
    pub fn cancel_navigation(&mut self) {
        let nav = &mut self.live.tr.nav;
        nav.distance_to_destination = 0.0;
        nav.path.clear();
        if let Some(d) = nav.destination.take() {
            stations::cancel_reservation(d, self.t.id);
            self.transit_interrupted();
            self.live.saved.reserved.clear();
        }
    }

    /// `Navigation.startNavigation(pathTo)`: the cost, -1 when none (or no conductor).
    pub fn start_navigation(&mut self, path: Option<Discovered>) -> f64 {
        let Some(path) = path else {
            self.live.tr.nav.distance_to_destination = 0.0;
            self.mine.extra.distance_started_at = 0.0;
            self.live.tr.nav.path.clear();
            if self.live.tr.nav.destination.is_some() {
                self.cancel_navigation();
            }
            return -1.0;
        };
        let distance = path.distance.abs();
        self.live.tr.nav.distance_to_destination = distance;
        if distance > 100.0 {
            self.mine.extra.announce_arrival = true;
        }
        self.live.tr.nav.path = path.path.clone();
        self.live.tr.nav.destination_behind = path.distance < 0.0;
        self.live.saved.reserved.clear();
        self.live.tr.nav.waiting_for_signal = None;
        if self.live.tr.nav.destination.is_none() {
            self.mine.extra.distance_started_at = distance;
        }
        if self.live.tr.nav.destination == Some(path.destination) {
            return 0.0;
        }
        if !self.rt.paused {
            let front = conductors::forward(self.t);
            let back = conductors::backward(self.t);
            let behind = self.live.tr.nav.destination_behind;
            if behind && !back {
                if front {
                    self.missing_correct_conductor();
                } else {
                    self.missing_conductor();
                }
                return -1.0;
            }
            if !behind && !front {
                if back {
                    self.missing_correct_conductor();
                } else {
                    self.missing_conductor();
                }
                return -1.0;
            }
            self.found_conductor();
        }
        self.live.tr.nav.destination = Some(path.destination);
        path.cost
    }
}

/// The front point when not backwards, else the back point of the last carriage.
pub fn leading_point(t: &Train, behind: bool) -> Option<Point> {
    if behind {
        t.carriages.last().map(|c| tick::trailing_point(c).clone())
    } else {
        t.carriages.first().map(|c| tick::leading_point(c).clone())
    }
}

/// The scout's walk (`TravellingPoint.travel` with a copy of the path): tells `on_point` of
/// each edge point ahead within `max` (stops when it says so) and `on_turn` of each curved edge
/// entered, with the distance from `start`. `backwards` walks behind the point.
fn scout(
    g: &Graph,
    start: &Point,
    backwards: bool,
    max: f64,
    path: &[EdgeKey],
    on_point: &mut dyn FnMut(f64, &EdgePoint, [&NodeLoc; 2]) -> bool,
    on_turn: &mut dyn FnMut(f64, &Edge),
) {
    let Some([a, b]) = start.nodes.clone() else { return };
    let Some(e0) = g.edge(&a, &b) else { return };
    let (mut n1, mut n2, pos) = if backwards { (b, a, e0.length() - start.position) } else { (a, b, start.position) };
    let mut path: Vec<EdgeKey> = path.to_vec();
    let mut collected = -pos;
    let mut first = true;
    for _ in 0..4096 {
        let Some(edge) = g.edge(&n1, &n2) else { return };
        let length = edge.length();
        if edge.is_turn() {
            on_turn(collected.max(0.0), edge);
        }
        let from = if first { pos } else { 0.0 };
        for p in edge.data.points.iter().filter_map(|id| g.points.get(id)) {
            let on = p.location_on(&n1, length);
            if on >= from && collected + on < max && on_point(collected + on, p, [&n1, &n2]) {
                return;
            }
        }
        collected += length;
        if collected >= max {
            return;
        }
        let targets: Vec<(&NodeLoc, &Edge)> =
            g.connections(&n2).filter(|(k, e)| **k != n1 && edge.can_travel_to(e)).collect();
        if targets.is_empty() {
            return;
        }
        // `navigateOptions` as the train's own tick takes it (T4's `control`).
        let mut i = 0;
        if targets.len() > 1
            && let Some(next) = path.first()
            && let Some(k) = targets.iter().position(|(_, e)| e.node1 == next[0] && e.node2 == next[1])
        {
            path.remove(0);
            i = k;
        }
        let next = targets[i].0.clone();
        n1 = std::mem::replace(&mut n2, next);
        first = false;
    }
}

/// Signal reservations made by scouts this tick: kept to be made again after the railway's
/// tick clears every group (the railway ticks after the trains move in the port, before them in
/// Create), and taken back before the next scouts look.
static SCOUTED: Mutex<Vec<(u128, u128)>> = Mutex::new(Vec::new());

fn reserve(rw: &Railways, group: u128, signal: u128) {
    if groups::reserve(rw, group, signal) {
        SCOUTED.lock().unwrap().push((group, signal));
    }
}

/// Before the scouts: the reservations made again after last tick's railway tick go.
pub fn forget_scouted() {
    let list: Vec<(u128, u128)> = std::mem::take(&mut *SCOUTED.lock().unwrap());
    let mut r = groups::RUNTIME.lock().unwrap();
    for (g, s) in list {
        if let Some(x) = r.get_mut(&g)
            && x.reserved == Some(s)
        {
            x.reserved = None;
        }
    }
}

/// After the railway's tick: this tick's scout reservations again.
pub fn redo_scouted(rw: &Railways) {
    let list: Vec<(u128, u128)> = SCOUTED.lock().unwrap().clone();
    for (g, s) in list {
        groups::reserve(rw, g, s);
    }
}

/// `reserveChain`.
fn reserve_chain(rw: &Railways, reserved: &mut std::collections::BTreeSet<u128>, chained: &mut BTreeMap<u128, (u128, bool)>) {
    reserved.extend(chained.keys().copied());
    for (g, (signal, _)) in chained.iter() {
        if rw.groups.contains_key(g) {
            reserve(rw, *g, *signal);
        }
    }
    chained.clear();
}

/// `currentSignalResolved`.
fn current_signal_resolved(cx: &mut Cx<'_>, rw: &Railways, g: &Graph) -> bool {
    if cx.live.tr.manual_tick || cx.live.tr.nav.distance_to_destination < 0.5 {
        return true;
    }
    let Some((id, side)) = cx.live.tr.nav.waiting_for_signal else { return true };
    let Some(signal) = g.points.get(&id).filter(|p| p.kind == PointType::Signal) else { return true };
    if boundary::signal_type(signal, side) == SignalType::Cross {
        for (group, (b, bside)) in cx.mine.chained.clone() {
            if !rw.groups.contains_key(&group) {
                return true;
            }
            if g.points.get(&b).is_some_and(|p| boundary::forced_red(p, bside)) {
                cx.live.saved.reserved.clear();
                return false;
            }
            if groups::occupied_unless_train(rw, group, cx.t.id) {
                return false;
            }
        }
        return true;
    }
    let Some(group) = boundary::group(signal, side) else { return true };
    if !rw.groups.contains_key(&group) {
        return true;
    }
    !groups::occupied_unless_train(rw, group, cx.t.id)
}

/// Java's `Mth.clamp(value, min, max)`.
fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    if v < lo { lo } else { v.min(hi) }
}

/// Whether the scout counts a curved edge as a curve to slow for (a straight slope doesn't).
fn slows_for(edge: &Edge) -> bool {
    let Some(turn) = &edge.turn else { return true };
    let v = (turn.starts[0][1] - turn.starts[1][1]).abs();
    let a = [turn.axes[0][0], 0.0, turn.axes[0][2]];
    let b = [-turn.axes[1][0], 0.0, -turn.axes[1][2]];
    let d = ((a[0] - b[0]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
    !(v > 0.0625) || !(d < 0.015625) || !(v / edge.length() < 0.225f32 as f64)
}

/// `Navigation.tick`. `distance_of` gives other trains' distance to their destination (for the
/// station reservation).
pub fn tick(cx: &mut Cx<'_>, rw: &Railways, g: Option<&Graph>, distance_of: &dyn Fn(u128) -> Option<f64>) {
    let Some(dest) = cx.live.tr.nav.destination else { return };
    if !cx.rt.paused {
        let front = conductors::forward(cx.t);
        let back = conductors::backward(cx.t);
        let behind = cx.live.tr.nav.destination_behind;
        if behind && !back {
            if front {
                cx.missing_correct_conductor();
            } else {
                cx.missing_conductor();
            }
            cx.cancel_navigation();
            return;
        }
        if !behind && !front {
            cx.missing_conductor();
            cx.cancel_navigation();
            return;
        }
        cx.found_conductor();
    }
    let id = cx.t.id;
    stations::reserve_for(dest, id, cx.live.tr.nav.distance_to_destination, |t| {
        if t == id { Some(cx.live.tr.nav.distance_to_destination) } else { distance_of(t) }
    });
    let acceleration = cx.live.acceleration();
    let speed = cx.t.speed;
    let braking = speed * speed / (2.0 * acceleration);
    let behind = cx.live.tr.nav.destination_behind;
    let speed_mod = if behind { -1.0 } else { 1.0 };
    let pre_departure = if cx.t.station.is_some() { 4.5 } else { 0.0 };
    let mut next_curve = -1.0f64;
    if let Some(g) = g {
        if cx.live.tr.nav.waiting_for_signal.is_some() && current_signal_resolved(cx, rw, g) {
            if let Some((sid, side)) = cx.live.tr.nav.waiting_for_signal
                && g.points.get(&sid).is_some_and(|p| boundary::signal_type(p, side) == SignalType::Cross)
            {
                cx.mine.chained.clear();
            }
            cx.live.tr.nav.waiting_for_signal = None;
        }
        if cx.live.tr.nav.waiting_for_signal.is_none() {
            cx.live.tr.nav.distance_to_signal = f64::MAX;
            cx.mine.extra.ticks_waiting_for_signal = 0;
        }
        if cx.live.tr.nav.distance_to_signal > 0.0625 {
            if let Some(start) = leading_point(cx.t, behind) {
                let braking_nf = braking + 3.0 - braking % 3.0;
                let dtd = cx.live.tr.nav.distance_to_destination;
                let scan = clamp(braking_nf, pre_departure, dtd);
                let manual = cx.live.tr.manual_tick;
                let mut tracking: Option<(u128, bool)> = None;
                let mut cross_distance = -1.0;
                cx.mine.chained.clear();
                let path = cx.live.tr.nav.path.clone();
                let Live { saved, tr } = &mut *cx.live;
                let nav = &mut tr.nav;
                let chained = &mut cx.mine.chained;
                let reserved = &mut saved.reserved;
                let mut curve = -1.0f32;
                let mut on_point = |distance: f64, p: &EdgePoint, nodes: [&NodeLoc; 2]| -> bool {
                    let tracked = tracking.is_some();
                    if !tracked && distance > scan {
                        return true;
                    }
                    if p.id == dest && can_approach_from(p, nodes[1]) {
                        return true;
                    }
                    if p.kind != PointType::Signal {
                        return false;
                    }
                    let entering_side = p.is_primary(nodes[1]);
                    let Some(entering) = boundary::group(p, entering_side) else { return false };
                    if !rw.groups.contains_key(&entering) {
                        return false;
                    }
                    let primary = boundary::group(p, true) == Some(entering);
                    let cross = boundary::signal_type(p, primary) == SignalType::Cross;
                    let occupied = !manual
                        && (boundary::forced_red(p, entering_side) || groups::occupied_unless_train(rw, entering, id));
                    if !tracked {
                        if cross {
                            tracking = Some((p.id, primary));
                            cross_distance = distance;
                            chained.insert(entering, (p.id, primary));
                        }
                        if occupied {
                            nav.waiting_for_signal = Some((p.id, primary));
                            nav.distance_to_signal = distance;
                            if !cross {
                                return true;
                            }
                        }
                        if !occupied && !cross && distance < nav.distance_to_signal + 0.25 && distance < braking_nf {
                            reserve(rw, entering, p.id);
                        }
                        return false;
                    }
                    chained.insert(entering, (p.id, primary));
                    if occupied {
                        nav.waiting_for_signal = tracking;
                        nav.distance_to_signal = cross_distance;
                        if !cross {
                            return true;
                        }
                    }
                    if !cross {
                        if distance < nav.distance_to_signal + 0.25 {
                            tracking = None;
                            reserve_chain(rw, reserved, chained);
                            return false;
                        }
                        return true;
                    }
                    false
                };
                let mut on_turn = |distance: f64, edge: &Edge| {
                    if slows_for(edge) && (curve == -1.0 || distance < f64::from(curve)) {
                        curve = distance as f32;
                    }
                };
                scout(g, &start, behind, dtd + 50.0, &path, &mut on_point, &mut on_turn);
                if tracking.is_some() && nav.waiting_for_signal.is_none() {
                    reserve_chain(rw, reserved, chained);
                }
                next_curve = f64::from(curve);
            }
        } else {
            cx.mine.extra.ticks_waiting_for_signal += 1;
        }
    }
    let nav = &cx.live.tr.nav;
    let mut target = if nav.waiting_for_signal.is_some() { nav.distance_to_signal } else { nav.distance_to_destination };
    target += 0.25;
    if target > 0.03125 && cx.t.station.is_some() {
        if nav.waiting_for_signal.is_some() && nav.distance_to_signal < pre_departure {
            cx.mine.extra.ticks_waiting_for_signal += 1;
            return;
        }
        cx.leave_station();
    }
    cx.t.backwards = behind;
    if target < -10.0 {
        cx.cancel_navigation();
    } else if target - cx.t.speed.abs() < 0.03125 {
        cx.t.speed = target.max(0.03125) * speed_mod;
    } else {
        crate::trains::motion::request_burn(cx.t.id);
        let mut top = cx.live.max_speed();
        if target < 10.0 {
            let max_approach = top * (target / 10.0);
            if cx.t.speed * speed_mod > max_approach {
                cx.t.speed += (max_approach - cx.t.speed.abs()) * 0.5 * speed_mod;
                return;
            }
        }
        top *= cx.live.saved.throttle;
        let turn_top = top.min(cx.live.max_turn_speed());
        let mut target_speed = if target > braking { top * speed_mod } else { 0.0 };
        if next_curve != -1.0 {
            let slowing = braking - turn_top * turn_top / (2.0 * acceleration);
            let turn_target = if next_curve > slowing { top * speed_mod } else { turn_top * speed_mod };
            if turn_target.abs() < target_speed.abs() {
                target_speed = turn_target;
            }
        }
        cx.live.saved.target_speed = target_speed;
        tick::approach_target_speed(cx.t, cx.live, 1.0);
    }
}

/// `updateNavigationTarget`'s refreshes, after the train moved `distance` (T4 already counted
/// the distances down). True when the current instruction should start again (a full refresh).
pub fn wants_refresh(cx: &mut Cx<'_>, g: Option<&Graph>, distance: f64) -> bool {
    let nav = &cx.live.tr.nav;
    if nav.destination.is_none() {
        return false;
    }
    let sub = if nav.destination_behind { -distance } else { distance };
    let dtd = nav.distance_to_destination;
    let before = dtd + sub;
    let blocking = nav.waiting_for_signal;
    let dts = nav.distance_to_signal;
    let dts_before = dts + sub;
    let mut full = before > 100.0 && before % 100.0 > 20.0;
    let mut signal_refresh = blocking.is_some() && dts_before % 50.0 > 5.0;
    let mut partial = before < 100.0 && before % 50.0 > 5.0;
    if blocking.is_some() {
        signal_refresh &= dts % 50.0 < 5.0;
    }
    full &= dtd % 100.0 <= 20.0;
    partial &= dtd % 50.0 <= 5.0;
    if let Some((sid, side)) = blocking
        && cx.mine.extra.ticks_waiting_for_signal % 100 == 50
        && let Some(g) = g
    {
        full |= g.points.get(&sid).is_some_and(|p| boundary::signal_type(p, side) == SignalType::Cross);
    }
    if signal_refresh {
        cx.live.tr.nav.waiting_for_signal = None;
    }
    (full || partial) && cx.live.saved.reserved.is_empty() && !cx.rt.paused && full
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trains::motion::point::tests::{line, loc, point};

    #[test]
    fn the_scout_reports_points_ahead_in_order_and_stops_at_the_range() {
        let mut g = line(&[(0.0, 0.0), (16.0, 0.0), (32.0, 0.0)]);
        for (id, a, b, at) in [(1u128, (0.0, 0.0), (16.0, 0.0), 10.0), (2, (16.0, 0.0), (32.0, 0.0), 8.0), (3, (16.0, 0.0), (32.0, 0.0), 2.0)] {
            let mut p = EdgePoint::new(id, PointType::Observer);
            p.edge = [loc(a.0, a.1), loc(b.0, b.1)];
            p.position = at;
            g.points.insert(id, p);
            g.add_point_to_edge(&loc(a.0, a.1), &loc(b.0, b.1), id);
            g.add_point_to_edge(&loc(b.0, b.1), &loc(a.0, a.1), id);
        }
        let start = point((0.0, 0.0), (16.0, 0.0), 4.0);
        let mut seen = Vec::new();
        scout(&g, &start, false, 19.0, &[], &mut |d, p, _| {
            seen.push((p.id, d));
            false
        }, &mut |_, _| {});
        // Point 1 at x=10 (6 ahead), point 3 at x=18 (14 ahead); point 2 at x=24 (20 ahead) is past 19.
        assert_eq!(seen, vec![(1, 6.0), (3, 14.0)]);
        // Backwards from x=20: point 3 at x=18 (2 behind), point 1 at x=10 (10 behind).
        let start = point((16.0, 0.0), (32.0, 0.0), 4.0);
        let mut seen = Vec::new();
        scout(&g, &start, true, 100.0, &[], &mut |d, p, _| {
            seen.push((p.id, d));
            false
        }, &mut |_, _| {});
        assert_eq!(seen, vec![(3, 2.0), (1, 10.0)]);
    }

    #[test]
    fn java_clamp_prefers_the_minimum() {
        assert_eq!(clamp(3.0, 4.5, 2.0), 4.5);
        assert_eq!(clamp(9.0, 0.0, 6.0), 6.0);
    }
}
