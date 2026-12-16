//! `Train.earlyTick` and `Train.tick` with `Carriage.travel`: the trains of a level move along the
//! graph, held together by their coupling stress, stop at the end of the track, derail under too
//! much stress, crash into each other, and occupy the signal blocks they are in.
//!
//! This part only reads the railways; what must change the world (explosions, poses, messages) is
//! returned as [`Effect`]s and done by the caller once the railways are let go.

use super::point::{self, Listener, Selector, Steer, Travel};
use super::state::{Migration, Saved, Transient};
use crate::trains::graph::location::NodeLoc;
use crate::trains::graph::model::{Edge, EdgePoint, Graph, PointType, uuid_of};
use crate::trains::graph::railways::Railways;
use crate::trains::station::bogey;
use crate::trains::station::train::{Bogey, Carriage, Point, Train};
use crate::trains::track::mth::{self, V3};

/// `AllConfigs.server().trains` (Create's defaults), in blocks per tick.
pub mod config {
    /// `trainTopSpeed` 28 m/s.
    pub const TOP_SPEED: f64 = 28.0 / 20.0;
    /// `trainTurningTopSpeed` 14 m/s.
    pub const TURNING_TOP_SPEED: f64 = 14.0 / 20.0;
    /// `trainAcceleration` 3 m/s², per tick per tick.
    pub const ACCELERATION: f64 = 3.0 / 400.0;
    /// `poweredTrainTopSpeed` 40 m/s.
    pub const POWERED_TOP_SPEED: f64 = 40.0 / 20.0;
    /// `poweredTrainTurningTopSpeed` 20 m/s.
    pub const POWERED_TURNING_TOP_SPEED: f64 = 20.0 / 20.0;
    /// `poweredTrainAcceleration` 3 m/s².
    pub const POWERED_ACCELERATION: f64 = 3.0 / 400.0;
    /// `manualTrainSpeedModifier`.
    pub const MANUAL_SPEED_MODIFIER: f64 = 0.75;
    /// `maxAssemblyLength`.
    pub const MAX_ASSEMBLY_LENGTH: f64 = 128.0;
}

/// A train's state for one tick: its saved motion keys and what Create keeps in memory.
#[derive(Clone, Debug, Default)]
pub struct Live {
    pub saved: Saved,
    pub tr: Transient,
}

impl Live {
    /// `maxSpeed`.
    pub fn max_speed(&self) -> f64 {
        if self.saved.fuel > 0 { config::POWERED_TOP_SPEED } else { config::TOP_SPEED }
    }

    /// `maxTurnSpeed`.
    pub fn max_turn_speed(&self) -> f64 {
        if self.saved.fuel > 0 { config::POWERED_TURNING_TOP_SPEED } else { config::TURNING_TOP_SPEED }
    }

    /// `acceleration`.
    pub fn acceleration(&self) -> f64 {
        if self.saved.fuel > 0 { config::POWERED_ACCELERATION } else { config::ACCELERATION }
    }
}

/// Something the tick wants done to the world.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// `level.explode(null, x, y, z, power, NONE)` where two trains met.
    Explode(V3, f32),
}

/// `Navigation.cancelNavigation` (the part the train's tick runs).
pub fn cancel_navigation(live: &mut Live) {
    let nav = &mut live.tr.nav;
    nav.distance_to_destination = 0.0;
    nav.path.clear();
    if nav.destination.take().is_some() {
        live.saved.reserved.clear();
    }
}

/// `Train.approachTargetSpeed`.
pub fn approach_target_speed(train: &mut Train, live: &mut Live, modifier: f64) {
    let target = live.saved.target_speed;
    if mth::equal(target, train.speed) {
        return;
    }
    if live.tr.manual_tick {
        // `leaveStation`.
        train.station = None;
    }
    let a = live.acceleration();
    if train.speed < target {
        train.speed = (train.speed + a * modifier).min(target);
    } else if train.speed > target {
        train.speed = (train.speed - a * modifier).max(target);
    }
}

// Points and anchors.

fn trailing_bogey(c: &Carriage) -> &Bogey {
    c.bogeys.1.as_ref().unwrap_or(&c.bogeys.0)
}

/// `getLeadingPoint`.
pub fn leading_point(c: &Carriage) -> &Point {
    &c.bogeys.0.points[0]
}

/// `getTrailingPoint`.
pub fn trailing_point(c: &Carriage) -> &Point {
    &trailing_bogey(c).points[1]
}

/// `CarriageBogey.getAnchorPosition(flip)`: between its two wheel points.
pub fn bogey_anchor(graph: &Graph, b: &Bogey, flip: bool) -> Option<V3> {
    let a = point::position(graph, &b.points[0], flip)?;
    let c = point::position(graph, &b.points[1], flip)?;
    Some(mth::scale(mth::add(a, c), 0.5))
}

/// `CarriageBogey.getStress`: how far its wheel points are from their spacing.
pub fn bogey_stress(graph: &Graph, b: &Bogey, derailed: bool) -> f64 {
    if derailed {
        return 0.0;
    }
    match (point::position(graph, &b.points[0], false), point::position(graph, &b.points[1], false)) {
        (Some(a), Some(c)) => bogey::wheel_point_spacing(&b.kind) - mth::distance(a, c),
        _ => 0.0,
    }
}

/// The carriage's `rotationAnchors` (`updateContraptionAnchors`): its two bogeys' anchors, or a
/// single bogey's two wheel points.
pub fn rotation_anchors(graph: &Graph, c: &Carriage) -> Option<(V3, V3)> {
    match &c.bogeys.1 {
        Some(second) => {
            let flip = second.upside_down ^ c.bogeys.0.upside_down;
            Some((bogey_anchor(graph, &c.bogeys.0, false)?, bogey_anchor(graph, second, flip)?))
        }
        None => Some((
            point::position(graph, &c.bogeys.0.points[0], false)?,
            point::position(graph, &c.bogeys.0.points[1], false)?,
        )),
    }
}

/// `getAnchorDiff`.
fn anchor_diff(graph: &Graph, c: &Carriage) -> f64 {
    rotation_anchors(graph, c).map_or(f64::from(c.spacing), |(a, b)| mth::distance(a, b))
}

/// Every travelling point of a train, front to back.
pub fn points(t: &Train) -> impl Iterator<Item = &Point> {
    t.carriages.iter().flat_map(|c| {
        let second = c.bogeys.1.iter().flat_map(|b| b.points.iter());
        c.bogeys.0.points.iter().chain(second)
    })
}

fn points_mut(t: &mut Train) -> impl Iterator<Item = &mut Point> {
    t.carriages.iter_mut().flat_map(|c| {
        let (first, second) = (&mut c.bogeys.0, &mut c.bogeys.1);
        first.points.iter_mut().chain(second.iter_mut().flat_map(|b| b.points.iter_mut()))
    })
}

/// `TrainMigration(point)`.
pub fn migration_of(graph: &Graph, p: &Point) -> Option<Migration> {
    let edge = point::edge_of(graph, p)?;
    let length = edge.length();
    let t = if length == 0.0 { 0.0 } else { p.position / length };
    Some(Migration { nodes: p.nodes.clone()?, position: p.position, curve: edge.is_turn(), fallback: edge.position(t) })
}

/// `TrainMigration.tryMigratingTo`: where the point is on `graph`, if it is.
pub fn try_migrating(graph: &Graph, m: &Migration) -> Option<Point> {
    if graph.edge(&m.nodes[0], &m.nodes[1]).is_some() {
        return Some(Point { nodes: Some(m.nodes.clone()), position: m.position, upside_down: false });
    }
    if m.curve {
        return None;
    }
    let prev_direction = mth::normalize(mth::sub(m.nodes[1].location(), m.nodes[0].location()));
    for loc in graph.nodes.keys() {
        let node = loc.location();
        if mth::distance_sqr(node, m.fallback) > 1024.0 {
            continue;
        }
        for (other, edge) in graph.connections(loc) {
            if edge.is_turn() {
                continue;
            }
            let radius = 0.015625;
            let direction = edge.direction(true);
            if !mth::equal(mth::dot(direction, prev_direction), 1.0) {
                continue;
            }
            let Some(hit) = intersect_sphere(node, direction, m.fallback, radius) else { continue };
            if !mth::equal(mth::dot(direction, mth::normalize(mth::sub(hit, node))), 1.0) {
                continue;
            }
            let position = mth::distance(hit, node) - radius;
            if position.is_nan() || position < 0.0 || position > edge.length() {
                continue;
            }
            return Some(Point { nodes: Some([loc.clone(), other.clone()]), position, upside_down: false });
        }
    }
    None
}

/// `VecHelper.intersectSphere`.
pub fn intersect_sphere(origin: V3, direction: V3, centre: V3, radius: f64) -> Option<V3> {
    if direction == [0.0; 3] {
        return None;
    }
    let direction = mth::normalize(direction);
    let diff = mth::sub(origin, centre);
    let along = mth::dot(direction, diff);
    let delta = along * along - (mth::length_sqr(diff) - radius * radius);
    if delta < 0.0 {
        return None;
    }
    let t = -along + delta.sqrt();
    Some(mth::add(origin, mth::scale(direction, t)))
}

// Signals.

/// `SignalBoundary.getGroup(side)`.
pub fn signal_group(p: &EdgePoint, side: &NodeLoc) -> Option<u128> {
    let key = if p.is_primary(side) { "Group1" } else { "Group2" };
    p.extra.get(&key.into()).and_then(uuid_of)
}

fn station_assembling(p: &EdgePoint) -> bool {
    matches!(p.extra.get(&"Assembling".into()), Some(mod_api::Tag::Byte(b)) if *b != 0)
}

/// What the front and back listeners report, applied after the point moved.
#[derive(Default)]
struct Heard {
    /// The front reached its destination station (`arriveAt`).
    arrived: Option<u128>,
    /// It stops at the signal it waits for.
    signal_stop: bool,
    /// `signalEdgeGroup.reserved = signal`: groups reserved by the front this tick.
    reserved: Vec<(u128, u128)>,
}

#[derive(Clone, Copy, PartialEq)]
enum Ears {
    Front,
    Back,
    None,
}

fn listen<'a>(
    ears: Ears,
    rw: &'a Railways,
    saved: &'a mut Saved,
    destination: Option<u128>,
    waiting: Option<u128>,
    heard: &'a mut Heard,
) -> impl FnMut(f64, &EdgePoint, [&NodeLoc; 2]) -> bool + 'a {
    move |_, p, nodes| match ears {
        Ears::None => false,
        // `frontSignalListener`.
        Ears::Front => match p.kind {
            PointType::Station => {
                if p.is_primary(nodes[1]) && !station_assembling(p) && destination == Some(p.id) {
                    heard.arrived = Some(p.id);
                    true
                } else {
                    false
                }
            }
            PointType::Observer => {
                saved.observers.insert(p.id);
                false
            }
            PointType::Signal => {
                if waiting == Some(p.id) {
                    heard.signal_stop = true;
                    return true;
                }
                if let Some(group) = signal_group(p, nodes[1])
                    && rw.groups.contains_key(&group)
                {
                    heard.reserved.push((group, p.id));
                    saved.occupy(group, Some(p.id));
                }
                false
            }
        },
        // `backSignalListener`.
        Ears::Back => {
            match p.kind {
                PointType::Observer => {
                    saved.observers.remove(&p.id);
                }
                PointType::Signal => {
                    if let Some(group) = signal_group(p, nodes[0]) {
                        saved.signal_blocks.remove(&group);
                    }
                }
                PointType::Station => {}
            }
            false
        }
    }
}

/// `Navigation.control(point)`: steer by the driver with no destination, else the next edge of
/// the path (`navigateOptions`).
fn control<'a>(
    steer: Steer,
    destination: bool,
    path: &'a mut Vec<[NodeLoc; 2]>,
) -> impl FnMut(&Graph, &Edge, bool, &[(&NodeLoc, &Edge)]) -> usize + 'a {
    let mut steering = point::steer(steer, [0.0, 1.0, 0.0]);
    move |graph, current, forward, targets| {
        if !destination {
            return steering(graph, current, forward, targets);
        }
        let Some(next) = path.first() else { return 0 };
        for (i, (_, e)) in targets.iter().enumerate() {
            if e.node1 == next[0] && e.node2 == next[1] {
                path.remove(0);
                return i;
            }
        }
        0
    }
}

/// `Carriage.travel`. Returns the distance the carriage's last point moved, and whether it was
/// blocked.
#[allow(clippy::too_many_arguments)]
fn carriage_travel(
    rw: &Railways,
    graph: &Graph,
    c: &mut Carriage,
    distance: f64,
    follow_fwd: Option<&Point>,
    follow_back: Option<&Point>,
    ty: u8,
    derailed: bool,
    live: &mut Live,
    heard: &mut Heard,
) -> Travel {
    let two = c.bogeys.1.is_some();
    let stress = if derailed || !two { 0.0 } else { f64::from(c.spacing) - anchor_diff(graph, c) };
    let mut blocked = false;
    let mut moved = distance;
    let from_back = distance < 0.0;
    for first_bogey in [true, false] {
        if !first_bogey && !two {
            continue;
        }
        let afb = !two || (first_bogey ^ from_back);
        let bogey_correction = stress * if afb { 0.5 } else { -0.5 };
        let this = |c: &Carriage| -> Bogey { if afb { c.bogeys.0.clone() } else { c.bogeys.1.clone().unwrap() } };
        let b = this(c);
        let b_stress = bogey_stress(graph, &b, derailed);
        for first_wheel in [true, false] {
            let afw = first_wheel ^ from_back;
            let b = this(c);
            let prev: Option<Point> = if !afw {
                Some(b.points[0].clone())
            } else if !afb && two {
                Some(c.bogeys.0.points[1].clone())
            } else {
                None
            };
            let next: Option<Point> = if afw {
                Some(b.points[1].clone())
            } else if afb && two {
                c.bogeys.1.as_ref().map(|s| s.points[0].clone())
            } else {
                None
            };
            let correction = b_stress * if afw { 0.5 } else { -0.5 };
            let to_move = moved + correction + bogey_correction;
            let at_front = (ty == 0 || ty == 3) && afw && afb;
            let at_back = (ty == 2 || ty == 3) && !afw && (!afb || !two);
            let ears = match (to_move > 0.0, at_front, at_back) {
                (true, true, _) => Ears::Front,
                (true, false, true) => Ears::Back,
                (false, true, _) => Ears::Back,
                (false, false, true) => Ears::Front,
                _ => Ears::None,
            };
            let to_follow = if to_move > 0.0 { prev.as_ref().or(follow_fwd) } else { next.as_ref().or(follow_back) };
            let point = if afb { &mut c.bogeys.0.points[if afw { 0 } else { 1 }] } else {
                &mut c.bogeys.1.as_mut().unwrap().points[if afw { 0 } else { 1 }]
            };
            let destination = live.tr.nav.destination;
            let waiting = live.tr.nav.waiting_for_signal.map(|w| w.0);
            let steer = live.tr.steer;
            let Live { saved, tr } = live;
            let mut ear = listen(ears, rw, saved, destination, waiting, heard);
            let r = match to_follow {
                Some(f) => {
                    let mut sel = point::follow(f, None);
                    point::travel(graph, point, to_move, &mut sel as &mut Selector<'_>, &mut ear as &mut Listener<'_>)
                }
                None => {
                    let mut sel = control(steer, destination.is_some(), &mut tr.nav.path);
                    point::travel(graph, point, to_move, &mut sel as &mut Selector<'_>, &mut ear as &mut Listener<'_>)
                }
            };
            blocked |= r.blocked;
            moved = r.moved;
        }
    }
    Travel { moved, blocked }
}

/// `Train.earlyTick` (signal and migration part) for every train, then the occupied groups:
/// `SignalEdgeGroup.trains` and `reserved` as they are this tick.
pub fn early_tick(rw: &Railways, trains: &mut [Train], live: &mut [Live]) {
    for (t, l) in trains.iter_mut().zip(live.iter_mut()) {
        if t.graph.is_none() && !l.saved.migrating.is_empty() {
            reattach(rw, t, l);
        }
        if let Some(g) = t.graph.and_then(|g| rw.graph(g))
            && l.saved.update_signals
        {
            l.saved.update_signals = false;
            collect_initially_occupied(rw, g, t, l);
        }
        // `addToSignalGroups` drops groups that are gone.
        l.saved.signal_blocks.retain(|g, _| rw.groups.contains_key(g));
        if t.graph.is_some() {
            l.saved.reserved.retain(|g| rw.groups.contains_key(g));
        }
    }
}

/// `Train.reattachToTracks`.
fn reattach(rw: &Railways, t: &mut Train, l: &mut Live) {
    if l.tr.migration_cooldown > 0 {
        l.tr.migration_cooldown -= 1;
        return;
    }
    let mut found: Option<(u128, Vec<Point>)> = None;
    for g in &rw.graphs {
        let located: Option<Vec<Point>> = l.saved.migrating.iter().map(|m| try_migrating(g, m)).collect();
        if let Some(points) = located {
            found = Some((g.id, points));
            break;
        }
    }
    let Some((graph, located)) = found else {
        l.tr.migration_cooldown = 40;
        l.tr.status.failed_migration();
        t.derailed = true;
        return;
    };
    t.graph = Some(graph);
    for (p, new) in points_mut(t).zip(located) {
        let upside = p.upside_down;
        *p = new;
        p.upside_down = upside;
    }
    l.saved.migrating.clear();
    if t.derailed {
        l.tr.status.successful_migration();
    }
    t.derailed = false;
    l.saved.update_signals = true;
    l.tr.migration_cooldown = 0;
}

/// `Train.detachFromTracks`: the points as they were last tick become migrations.
pub fn detach(t: &mut Train, l: &mut Live) {
    l.saved.migrating = l.tr.snapshot.clone();
    cancel_navigation(l);
    t.graph = None;
}

/// `Train.collectInitiallyOccupiedSignalBlocks`.
fn collect_initially_occupied(rw: &Railways, g: &Graph, t: &Train, l: &mut Live) {
    let Some(last) = t.carriages.last() else { return };
    let trailing = trailing_point(last).clone();
    let Some([n1, n2]) = trailing.nodes.clone() else { return };
    let Some(edge) = g.edge(&n1, &n2) else { return };
    l.saved.signal_blocks.clear();
    l.saved.reserved.clear();
    l.saved.observers.clear();
    let mut prev_group: Option<u128> = None;
    let signals: Vec<&EdgePoint> = edge
        .data
        .points
        .iter()
        .filter_map(|id| g.points.get(id))
        .filter(|p| p.kind == PointType::Signal)
        .collect();
    let length = edge.length();
    if !signals.is_empty() {
        let next = signals.iter().find(|p| p.location_on(&n1, length) > trailing.position);
        let group = match next {
            Some(next) => signal_group(next, &n1),
            None => signals.last().and_then(|prev| signal_group(prev, &n2)),
        };
        if let Some(group) = group
            && rw.groups.contains_key(&group)
        {
            l.saved.occupy(group, None);
            prev_group = Some(group);
        }
    } else if let Some(group) = edge.data.effective_group(g.id)
        && rw.groups.contains_key(&group)
    {
        l.saved.occupy(group, None);
        prev_group = Some(group);
    }
    // `forEachTravellingPointBackwards`: a scout from the back walks to each point in turn.
    let mut scout = trailing;
    let mut steps: Vec<(Point, f64)> = Vec::new();
    let mut last_wheel = 0.0;
    let n = t.carriages.len();
    for i in 0..n {
        let index = n - i - 1;
        let c = &t.carriages[index];
        let tb = trailing_bogey(c);
        let trail_spacing = bogey::wheel_point_spacing(&tb.kind);
        let gap = if i == 0 { 0.0 } else { f64::from(t.carriage_spacing[index]) - last_wheel - trail_spacing / 2.0 };
        steps.push((tb.points[1].clone(), gap));
        steps.push((tb.points[0].clone(), trail_spacing));
        last_wheel = trail_spacing / 2.0;
        if c.bogeys.1.is_some() {
            let lead_spacing = bogey::wheel_point_spacing(&c.bogeys.0.kind);
            steps.push((c.bogeys.0.points[1].clone(), f64::from(c.spacing) - last_wheel - lead_spacing / 2.0));
            // Create passes the trailing bogey's leading point here again (`trailingBogey.leading()`).
            steps.push((tb.points[0].clone(), lead_spacing));
            last_wheel = lead_spacing / 2.0;
        }
    }
    for (target, d) in steps {
        let mut sel = point::follow(&target, None);
        let saved = &mut l.saved;
        let mut ear = |_: f64, p: &EdgePoint, nodes: [&NodeLoc; 2]| {
            match p.kind {
                PointType::Observer => {
                    saved.observers.insert(p.id);
                }
                PointType::Signal => {
                    for side in nodes {
                        if let Some(id) = signal_group(p, side)
                            && rw.groups.contains_key(&id)
                            && Some(id) != prev_group
                        {
                            saved.occupy(id, None);
                            prev_group = Some(id);
                        }
                    }
                }
                PointType::Station => {}
            }
            false
        };
        point::travel(g, &mut scout, d, &mut sel as &mut Selector<'_>, &mut ear as &mut Listener<'_>);
    }
}

/// `Train.crash`.
pub fn crash(t: &mut Train, l: &mut Live) {
    cancel_navigation(l);
    if t.derailed {
        return;
    }
    t.speed = -t.speed.clamp(-0.5, 0.5);
    t.derailed = true;
    t.graph = None;
    l.tr.status.crash();
}

/// The two ends of a carriage on the track, front first.
fn ends(graph: &Graph, c: &Carriage) -> Option<(V3, V3)> {
    Some((point::position(graph, leading_point(c), false)?, point::position(graph, trailing_point(c), false)?))
}

/// `Train.findCollidingTrain`: the train (index) the segment `start → end` runs into, and where.
pub fn find_colliding(rw: &Railways, trains: &[Train], me: usize, start: V3, end: V3) -> Option<(usize, V3)> {
    let diff = mth::sub(end, start);
    let max_sqr = config::MAX_ASSEMBLY_LENGTH * config::MAX_ASSEMBLY_LENGTH;
    let own_graph = trains[me].graph;
    'trains: for (j, other) in trains.iter().enumerate() {
        if j == me || !(other.graph.is_none() || other.graph == own_graph) {
            continue;
        }
        // A derailed train is where its carriages were last placed on its old graph.
        let Some(g) = other.graph.or(own_graph).and_then(|id| rw.graph(id)) else { continue };
        let mut last: Option<V3> = None;
        for c in &other.carriages {
            for between in [true, false] {
                if between && last.is_none() {
                    continue;
                }
                let Some((mut start2, mut end2)) = ends(g, c) else { continue };
                if mth::distance_sqr(start2, start).min(mth::distance_sqr(end2, start)) > max_sqr {
                    continue 'trains;
                }
                if between {
                    end2 = start2;
                    start2 = last.unwrap();
                }
                last = Some(end2);
                let apart = |a: f64, b: f64| a < b - 3.0 || b < a - 3.0;
                if apart(end[1], end2[1]) && apart(start[1], start2[1]) {
                    continue;
                }
                let diff2 = mth::sub(end2, start2);
                let nd = mth::normalize(diff);
                let nd2 = mth::normalize(diff2);
                let intersect = match mth::intersect_y(start, start2, nd, nd2) {
                    Some(i) => i,
                    None => {
                        let Some(hit) = intersect_sphere(start2, nd2, start, 0.125) else { continue };
                        if !mth::equal(mth::dot(nd2, mth::normalize(mth::sub(hit, start2))), 1.0) {
                            continue;
                        }
                        [mth::distance(hit, start) - 0.125, mth::distance(hit, start2) - 0.125]
                    }
                };
                if intersect[0] > mth::length(diff) || intersect[1] > mth::length(diff2) || intersect[0] < 0.0 || intersect[1] < 0.0 {
                    continue;
                }
                return Some((j, mth::add(start, mth::scale(nd, intersect[0]))));
            }
        }
    }
    None
}

/// `Train.tick` for train `i` (the trains of one level, ticked in order). Returns the distance
/// the train moved.
pub fn tick(rw: &Railways, trains: &mut [Train], live: &mut [Live], i: usize, effects: &mut Vec<Effect>) -> f64 {
    let Some(graph) = trains[i].graph.and_then(|g| rw.graph(g)) else {
        return 0.0;
    };
    // `tickPassiveSlowdown`.
    {
        let (t, l) = (&mut trains[i], &mut live[i]);
        if !l.tr.manual_tick && l.tr.nav.destination.is_none() && t.speed != 0.0 {
            let a = l.acceleration();
            t.speed = if t.speed > 0.0 { (t.speed - a).max(0.0) } else { (t.speed + a).min(0.0) };
        }
        l.tr.manual_tick = false;
        if t.derailed {
            t.speed /= 3.0;
            if mth::equal(t.speed, 0.0) {
                t.speed = 0.0;
            }
        }
    }
    let mut distance = trains[i].speed;
    let n = trains[i].carriages.len();
    let mut stress = vec![0.0; trains[i].carriage_spacing.len()];
    let mut max_stress: f64 = 0.0;
    for k in 1..n {
        let t = &trains[i];
        let target = f64::from(t.carriage_spacing.get(k - 1).copied().unwrap_or(0));
        let (c, prev) = (&t.carriages[k], &t.carriages[k - 1]);
        let lead = rotation_anchors(graph, c).map(|a| a.0);
        let trail = rotation_anchors(graph, prev).map(|a| a.1);
        let actual = match (lead, trail) {
            (Some(a), Some(b)) => {
                let d = mth::distance_sqr(a, b);
                if c.bogeys.0.upside_down != trailing_bogey(prev).upside_down { (d - 4.0).sqrt() } else { d.sqrt() }
            }
            _ => target,
        };
        if k - 1 < stress.len() {
            stress[k - 1] = target - actual;
        }
        max_stress = max_stress.max((target - actual).abs());
    }
    // A carriage its actors stalled holds the train; once none does, its speed comes back.
    if live[i].tr.stalled {
        if live[i].saved.speed_before_stall.is_none() {
            live[i].saved.speed_before_stall = Some(trains[i].speed);
        }
        distance = 0.0;
        trains[i].speed = 0.0;
    } else if let Some(before) = live[i].saved.speed_before_stall.take() {
        trains[i].speed = before.clamp(-1.0, 1.0);
    }
    let approaching = live[i].tr.nav.distance_to_destination < 5.0;
    let leading_mod = if approaching { 0.75 } else { 0.5 };
    let trailing_mod = if approaching { 0.0 } else { 0.125 };
    let mut blocked = false;
    let from_back = trains[i].speed < 0.0;
    let mut heard = Heard::default();
    for index in 0..n {
        let k = if from_back { n - 1 - index } else { index };
        let leading_stress = if k == 0 { 0.0 } else { stress[k - 1] * -(if from_back { trailing_mod } else { leading_mod }) };
        let trailing_stress = if k == stress.len() { 0.0 } else { stress.get(k).copied().unwrap_or(0.0) * (if from_back { leading_mod } else { trailing_mod }) };
        let derailed = trains[i].derailed;
        let total = if derailed { 0.0 } else { leading_stress + trailing_stress };
        let ty = match (k == 0, k == n - 1) {
            (true, true) => 3,
            (true, false) => 0,
            (false, true) => 2,
            (false, false) => 1,
        };
        let follow_fwd = (k > 0).then(|| trailing_point(&trains[i].carriages[k - 1]).clone());
        let follow_back = (k + 1 < n).then(|| leading_point(&trains[i].carriages[k + 1]).clone());
        let r = carriage_travel(
            rw,
            graph,
            &mut trains[i].carriages[k],
            distance + total,
            follow_fwd.as_ref(),
            follow_back.as_ref(),
            ty,
            derailed,
            &mut live[i],
            &mut heard,
        );
        blocked |= r.blocked;
        let c = &trains[i].carriages[k];
        let two = c.bogeys.1.is_some();
        max_stress = max_stress.max(if two { f64::from(c.spacing) - anchor_diff(graph, c) } else { 0.0 });
        max_stress = max_stress.max(bogey_stress(graph, &c.bogeys.0, derailed));
        if let Some(second) = &c.bogeys.1 {
            max_stress = max_stress.max(bogey_stress(graph, second, derailed));
        }
        if index == 0 {
            distance = r.moved;
            // `collideWithOtherTrains`.
            if !trains[i].derailed
                && let Some((start, end)) = ends(graph, c)
            {
                let (start, end) = if trains[i].speed < 0.0 { (end, start) } else { (start, end) };
                if let Some((j, at)) = find_colliding(rw, trains, i, start, end) {
                    let combined = trains[i].speed.abs() + trains[j].speed.abs();
                    if combined > 0.2f32 as f64 {
                        effects.push(Effect::Explode(at, (3.0 * combined).min(5.0) as f32));
                    }
                    crash(&mut trains[i], &mut live[i]);
                    crash(&mut trains[j], &mut live[j]);
                }
            }
            if trains[i].graph.is_none() {
                return distance;
            }
        }
    }
    // What the listeners heard.
    let (t, l) = (&mut trains[i], &mut live[i]);
    if let Some(station) = heard.arrived {
        // `frontSignalListener` at the destination, then `arriveAt`.
        t.speed = 0.0;
        l.tr.nav.distance_to_destination = 0.0;
        l.tr.nav.path.clear();
        l.tr.nav.destination = None;
        l.tr.nav.arrived = Some(station);
        t.station = Some(station);
        l.saved.reserved.clear();
    }
    if heard.signal_stop {
        t.speed = 0.0;
        l.tr.nav.distance_to_signal = 0.0;
    }
    RESERVED.with_borrow_mut(|r| r.extend(heard.reserved));
    l.tr.blocked = blocked;
    if blocked {
        t.speed = 0.0;
        cancel_navigation(l);
        l.tr.status.end_of_track();
    } else if max_stress > 4.0 {
        t.speed = 0.0;
        cancel_navigation(l);
        t.derailed = true;
        l.tr.status.high_stress();
    } else if t.speed != 0.0 {
        l.tr.status.track = false;
    }
    // `updateNavigationTarget`: the distances T7 reads (its refreshes are its own).
    if l.tr.nav.destination.is_some() {
        let sub = if l.tr.nav.destination_behind { -distance } else { distance };
        l.tr.nav.distance_to_destination -= sub;
        if l.tr.nav.waiting_for_signal.is_some() {
            l.tr.nav.distance_to_signal -= sub;
        }
    }
    distance
}

thread_local! {
    /// The groups reserved by trains' fronts this tick (`SignalEdgeGroup.reserved`).
    pub static RESERVED: std::cell::RefCell<Vec<(u128, u128)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// After the tick: where each train is (for [`super::view`]) and the edges it covers (for
/// `graph::occupancy`), walking from the back to the front point by point.
pub fn place(graph: &Graph, t: &Train) -> super::state::Placed {
    let mut placed = super::state::Placed::default();
    let (Some(first), Some(last)) = (t.carriages.first(), t.carriages.last()) else { return placed };
    let leading = leading_point(first).clone();
    let trailing = trailing_point(last).clone();
    placed.leading_pos = point::position(graph, &leading, false);
    placed.trailing_pos = point::position(graph, &trailing, false);
    placed.on_turn = [&leading, &trailing].iter().any(|p| point::edge_of(graph, p).is_some_and(|e| e.is_turn()));
    // Front to back: each point's edge, and the edges between two points on different edges.
    let all: Vec<&Point> = points(t).collect();
    let mut edges: Vec<[NodeLoc; 2]> = Vec::new();
    let push = |e: [NodeLoc; 2], edges: &mut Vec<[NodeLoc; 2]>| {
        let same = |x: &[NodeLoc; 2]| (x[0] == e[0] && x[1] == e[1]) || (x[0] == e[1] && x[1] == e[0]);
        if !edges.iter().any(same) {
            edges.push(e);
        }
    };
    for w in 0..all.len() {
        let Some(nodes) = all[w].nodes.clone() else { continue };
        push(nodes, &mut edges);
        let Some(next) = all.get(w + 1) else { continue };
        if next.nodes == all[w].nodes {
            continue;
        }
        // A scout from the point behind walks forward to the point ahead.
        let mut scout = (*next).clone();
        let d = match (point::position(graph, next, false), point::position(graph, all[w], false)) {
            (Some(a), Some(b)) => mth::distance(a, b) + 2.0,
            _ => continue,
        };
        let target = all[w].clone();
        let mut sel = point::follow(&target, None);
        let mut walked: Vec<[NodeLoc; 2]> = Vec::new();
        for _ in 0..8 {
            if scout.nodes == target.nodes {
                break;
            }
            let before = scout.nodes.clone();
            let Some(e) = point::edge_of(graph, &scout) else { break };
            let to_end = e.length() - scout.position + 1e-3;
            if to_end > d {
                break;
            }
            point::travel(graph, &mut scout, to_end, &mut sel as &mut Selector<'_>, &mut point::ignore as &mut Listener<'_>);
            if scout.nodes == before {
                break;
            }
            if let Some(nodes) = scout.nodes.clone() {
                walked.push(nodes);
            }
        }
        for e in walked {
            push(e, &mut edges);
        }
    }
    placed.edges = edges;
    placed.leading = Some(leading);
    placed.trailing = Some(trailing);
    placed
}

/// The `HorizonBogeyTurn` of each bogey of a carriage, sent to clients for drawing: its yaw and
/// pitch in degrees relative to the carriage (`CarriageBogey.updateAngles` less the carriage's
/// own turn), so bogeys turn under a carriage on curves. `back` is the carriage's trailing
/// direction in its own frame (the assembly direction).
pub fn bogey_turns(graph: &Graph, c: &Carriage, rotation: [f64; 4], back: V3) -> Vec<[f32; 2]> {
    let inverse = super::pose::conjugate(rotation);
    let mut out = Vec::new();
    for b in std::iter::once(&c.bogeys.0).chain(c.bogeys.1.iter()) {
        let (Some(lead), Some(trail)) = (point::position(graph, &b.points[0], false), point::position(graph, &b.points[1], false)) else {
            out.push([0.0, 0.0]);
            continue;
        };
        let d = super::pose::rotate(inverse, mth::normalize(mth::sub(trail, lead)));
        let (yaw, pitch) = super::pose::yaw_pitch(back, d);
        out.push([yaw.to_degrees() as f32, pitch.to_degrees() as f32]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trains::motion::point::tests::{line, loc};
    use mod_api::Compound;

    fn bogey(a: (f64, f64), b: (f64, f64), front: f64) -> Bogey {
        let p = |at: f64| Point { nodes: Some([loc(a.0, a.1), loc(b.0, b.1)]), position: at, upside_down: false };
        Bogey::new(bogey::SMALL, false, Compound::new(), [p(front), p(front - 2.0)])
    }

    /// A train of one carriage on two bogeys `spacing` apart, its front at `front` along the edge.
    fn train(id: u128, graph: u128, a: (f64, f64), b: (f64, f64), front: f64, spacing: i32) -> Train {
        let c = Carriage {
            bogeys: (bogey(a, b, front), Some(bogey(a, b, front - f64::from(spacing)))),
            spacing,
            structure: 0,
            extra: Compound::new(),
        };
        Train::new(id, None, Some(graph), vec![c], Vec::new(), false)
    }

    fn railways(g: Graph) -> Railways {
        let mut rw = Railways::default();
        rw.graphs.push(g);
        rw
    }

    #[test]
    fn a_train_keeps_its_speed_while_driven_and_stops_at_the_end() {
        let rw = railways(line(&[(0.0, 0.0), (40.0, 0.0)]));
        let mut trains = vec![train(1, 1, (0.0, 0.0), (40.0, 0.0), 10.0, 4)];
        let mut live = vec![Live::default()];
        trains[0].speed = 0.5;
        let mut effects = Vec::new();
        for _ in 0..20 {
            live[0].tr.manual_tick = true;
            tick(&rw, &mut trains, &mut live, 0, &mut effects);
        }
        let front = trains[0].carriages[0].bogeys.0.points[0].position;
        assert!((front - 20.0).abs() < 1e-6, "front at {front}");
        let back = trains[0].carriages[0].bogeys.1.as_ref().unwrap().points[1].position;
        assert!((back - (20.0 - 6.0)).abs() < 1e-6, "back at {back}");
        // On to the end: it stops there with Create's message.
        for _ in 0..60 {
            live[0].tr.manual_tick = true;
            tick(&rw, &mut trains, &mut live, 0, &mut effects);
        }
        let front = trains[0].carriages[0].bogeys.0.points[0].position;
        assert!((front - 40.0).abs() < 1e-6, "front at {front}");
        assert_eq!(trains[0].speed, 0.0);
        assert!(live[0].tr.status.track);
        assert_eq!(live[0].tr.status.queued.len(), 1);
    }

    #[test]
    fn a_train_left_alone_slows_down_by_its_acceleration() {
        let rw = railways(line(&[(0.0, 0.0), (400.0, 0.0)]));
        let mut trains = vec![train(1, 1, (0.0, 0.0), (400.0, 0.0), 10.0, 4)];
        let mut live = vec![Live::default()];
        trains[0].speed = 1.0;
        let mut effects = Vec::new();
        tick(&rw, &mut trains, &mut live, 0, &mut effects);
        assert!((trains[0].speed - (1.0 - 3.0 / 400.0)).abs() < 1e-12);
    }

    #[test]
    fn two_trains_meeting_crash_and_explode() {
        let rw = railways(line(&[(0.0, 0.0), (100.0, 0.0)]));
        // One heading +x at 20, the other ahead of it, standing.
        let mut trains = vec![
            train(1, 1, (0.0, 0.0), (100.0, 0.0), 20.0, 4),
            train(2, 1, (0.0, 0.0), (100.0, 0.0), 29.0, 4),
        ];
        let mut live = vec![Live::default(), Live::default()];
        trains[0].speed = 1.0;
        let mut effects = Vec::new();
        for _ in 0..5 {
            live[0].tr.manual_tick = true;
            tick(&rw, &mut trains, &mut live, 0, &mut effects);
            tick(&rw, &mut trains, &mut live, 1, &mut effects);
        }
        assert!(trains[0].derailed && trains[1].derailed);
        assert!(trains[0].graph.is_none() && trains[1].graph.is_none());
        assert_eq!(effects.len(), 1);
        assert!(trains[0].speed < 0.0, "bounces back: {}", trains[0].speed);
    }

    #[test]
    fn a_point_lost_with_its_edge_finds_the_new_edge_along_the_old_line() {
        // An edge (0,0)-(16,0) split by a new node at (8,0).
        let g = line(&[(0.0, 0.0), (8.0, 0.0), (16.0, 0.0)]);
        let m = Migration { nodes: [loc(0.0, 0.0), loc(16.0, 0.0)], position: 11.0, curve: false, fallback: [11.0, 64.0, 0.0] };
        let p = try_migrating(&g, &m).expect("found");
        let pos = point::position(&g, &p, false).unwrap();
        assert!((pos[0] - 11.0).abs() < 0.05, "{pos:?}");
    }
}
