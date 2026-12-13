//! The driver's station approach: `Navigation.search` (bounded), `findNearestApproachable`,
//! `findPathTo`, `startNavigation`, and a stand-in for the approach half of `Navigation.tick`.
//!
//! T7 ports `Navigation` in full (signal penalties, the signal scout, curves); until it says it
//! drives destinations ([`super::set_navigation_drives`]), [`approach_tick`] brings a train the
//! driver sent to a station in and stops it there, with `Navigation.tick`'s speed rules without
//! signals and curves.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};
use std::sync::Mutex;

use mod_api::ServerHost;

use crate::trains::graph::location::NodeLoc;
use crate::trains::graph::model::{EdgePoint, Graph, PointType};
use crate::trains::motion;
use crate::trains::station::train::Point;

/// Edges popped per search at most (plan risk 15: a wasm call must stay short).
const MAX_STEPS: usize = 4096;

type Key = (NodeLoc, NodeLoc);

/// `reachedVia`: how each edge was reached (whether it was one of several ways, the edge before).
pub type ReachedVia = BTreeMap<Key, (bool, Key)>;

/// A station the search reached.
#[derive(Clone, Debug)]
pub struct Hit {
    pub station: u128,
    /// From the train's end to the station, signed (negative: behind the train).
    pub distance: f64,
    /// `currentPath`: the edges to take at the junctions on the way.
    pub path: Vec<[NodeLoc; 2]>,
}

struct Entry {
    distance: f64,
    penalty: i32,
    has_destination: bool,
    key: Key,
}

impl PartialEq for Entry {
    fn eq(&self, o: &Self) -> bool {
        self.cmp(o) == Ordering::Equal
    }
}
impl Eq for Entry {}
impl PartialOrd for Entry {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Entry {
    // A max-heap: the smallest `distance + penalty` first (`FrontierEntry.compareTo`).
    fn cmp(&self, o: &Self) -> Ordering {
        (o.distance + f64::from(o.penalty)).total_cmp(&(self.distance + f64::from(self.penalty)))
    }
}

/// What the search needs about the world: the train searching, and the train each station holds.
pub struct World<'a> {
    pub me: u128,
    pub present: &'a dyn Fn(u128) -> Option<u128>,
}

/// `GlobalStation.canApproachFrom(side)`: from its primary side, not while assembling.
fn can_approach_from(p: &EdgePoint, side: &NodeLoc) -> bool {
    p.kind == PointType::Station
        && p.is_primary(side)
        && !matches!(p.extra.get(&"Assembling".into()), Some(mod_api::Tag::Byte(b)) if *b != 0)
}

/// `StationTest`: (distance to the edge's end, the edge's nodes, the station, reachedVia) →
/// stop here.
pub type Test<'t> = dyn FnMut(f64, &Key, &EdgePoint, f64, &ReachedVia) -> bool + 't;

/// `Navigation.search` with `maxCost = -1` (no train penalties) from `start` (the leading point
/// when `forward`, else the trailing point read backwards). Signal penalties are T7's.
pub fn search(graph: &Graph, start: &Point, forward: bool, max_distance: f64, world: &World<'_>, test: &mut Test<'_>) {
    let Some([a, b]) = start.nodes.clone() else { return };
    let (n1, n2) = if forward { (a, b) } else { (b, a) };
    let Some(initial) = graph.edge(&n1, &n2) else { return };
    let length = initial.length();
    let to_node2 = if forward { length - start.position } else { start.position };
    let mut reached: ReachedVia = BTreeMap::new();
    let mut penalty = 0;
    let station_penalty = |p: &EdgePoint, penalty: &mut i32| -> bool {
        let present = (world.present)(p.id);
        let own = present == Some(world.me);
        if present.is_some() && !own {
            *penalty += 300;
        }
        own
    };
    for id in &initial.data.points {
        let Some(p) = graph.points.get(id) else { continue };
        if p.location_on(&n1, length) < length - to_node2 {
            continue;
        }
        if !p.can_navigate_via(&n2) {
            return;
        }
        if p.kind == PointType::Station {
            let own = station_penalty(p, &mut penalty);
            if can_approach_from(p, &n2) && test(to_node2, &(n1.clone(), n2.clone()), p, length, &reached) {
                return;
            }
            if !own {
                penalty += 50;
            }
        }
    }
    let mut visited: BTreeSet<Key> = BTreeSet::new();
    let mut frontier = BinaryHeap::new();
    frontier.push(Entry { distance: to_node2, penalty, has_destination: false, key: (n1.clone(), n2.clone()) });
    let mut steps = 0;
    while let Some(entry) = frontier.pop() {
        steps += 1;
        if steps > MAX_STEPS {
            return;
        }
        if !visited.insert(entry.key.clone()) || entry.distance > max_distance {
            continue;
        }
        let (e1, e2) = entry.key.clone();
        let Some(edge) = graph.edge(&e1, &e2) else { continue };
        if entry.has_destination {
            for id in &edge.data.points {
                if let Some(p) = graph.points.get(id)
                    && can_approach_from(p, &e2)
                    && test(entry.distance, &entry.key, p, edge.length(), &reached)
                {
                    return;
                }
            }
        }
        let targets: Vec<(&NodeLoc, &crate::trains::graph::model::Edge)> =
            graph.connections(&e2).filter(|(n, e)| **n != e1 && edge.can_travel_to(e)).collect();
        let several = targets.len() > 1;
        'targets: for (new_node, new_edge) in targets {
            let mut new_penalty = entry.penalty;
            let new_length = new_edge.length();
            let new_distance = entry.distance + new_length;
            let mut has_destination = false;
            let key = (e2.clone(), new_node.clone());
            for id in &new_edge.data.points {
                let Some(p) = graph.points.get(id) else { continue };
                if e2 == n1 && p.location_on(&e2, new_length) < new_length - to_node2 {
                    continue;
                }
                if !p.can_navigate_via(new_node) {
                    continue 'targets;
                }
                if p.kind == PointType::Station {
                    let own = station_penalty(p, &mut new_penalty);
                    if can_approach_from(p, new_node) && test(new_distance, &key, p, new_length, &reached) {
                        has_destination = true;
                        break;
                    }
                    if !own {
                        new_penalty += 50;
                    }
                }
            }
            reached.entry(key.clone()).or_insert((several, entry.key.clone()));
            frontier.push(Entry { distance: new_distance, penalty: new_penalty, has_destination, key });
        }
    }
}

/// The path to the edge `key` from the starting edge, from `reachedVia` (only the edges taken
/// at a junction, as Create's `currentPath`).
fn path_to(reached: &ReachedVia, key: &Key, initial: &Key) -> Vec<[NodeLoc; 2]> {
    let mut path = Vec::new();
    let mut to_reach = key.clone();
    let mut back = reached.get(key);
    let mut reached_edge = key.clone();
    let mut guard = 0;
    while let Some((several, prev)) = back {
        if reached_edge == *initial || guard > MAX_STEPS {
            break;
        }
        if *several {
            path.insert(0, [to_reach.0.clone(), to_reach.1.clone()]);
        }
        to_reach = prev.clone();
        reached_edge = prev.clone();
        back = reached.get(&reached_edge);
        guard += 1;
    }
    path
}

/// `findNearestApproachable(forward)`: the first station far enough ahead to stop at
/// (`0.75 ×` the braking distance at least, searched to `max(32, 1.5 ×` it)), not held by
/// another train.
pub fn nearest_approachable(graph: &Graph, start: &Point, forward: bool, speed: f64, acceleration: f64, world: &World<'_>) -> Option<u128> {
    let braking = speed * speed / (2.0 * acceleration);
    let min = 0.75 * braking;
    let max = (1.5 * braking).max(32.0);
    let mut found = None;
    search(graph, start, forward, max, world, &mut |distance, key, p, length, _| {
        if distance < min {
            return false;
        }
        let position = length - p.location_on(&key.0, length);
        if distance - position < min {
            return false;
        }
        if (world.present)(p.id).is_some_and(|t| t != world.me) {
            return false;
        }
        found = Some(p.id);
        true
    });
    found
}

/// `findPathTo(destination, -1)` for a driver (`runtime.paused`: both ways allowed): the nearer
/// of the paths ahead of the leading point and behind the trailing point.
pub fn path_to_station(graph: &Graph, leading: &Point, trailing: &Point, station: u128, world: &World<'_>) -> Option<Hit> {
    let mut results: [Option<Hit>; 2] = [None, None];
    for forward in [true, false] {
        let start = if forward { leading } else { trailing };
        let Some([a, b]) = start.nodes.clone() else { continue };
        let initial = if forward { (a, b) } else { (b, a) };
        let mut hit = None;
        search(graph, start, forward, f64::MAX, world, &mut |distance, key, p, length, reached| {
            if p.id != station {
                return false;
            }
            let path = path_to(reached, key, &initial);
            let position = length - p.location_on(&key.0, length);
            let d = distance - position;
            hit = Some(Hit { station, distance: if forward { d } else { -d }, path });
            true
        });
        results[usize::from(!forward)] = hit;
    }
    let [front, back] = results;
    match (front, back) {
        (Some(f), Some(b)) => Some(if -b.distance > f.distance { f } else { b }),
        (f, None) => f,
        (None, b) => b,
    }
}

/// Trains whose destination the driver set (`startNavigation` from the controls).
static DRIVEN: Mutex<BTreeSet<u128>> = Mutex::new(BTreeSet::new());

/// `startNavigation(path)` for train `id`: the destination, path and distance for the tick.
pub fn start_navigation(id: u128, hit: &Hit) -> f64 {
    let distance = hit.distance.abs();
    motion::nav_mut(id, |nav| {
        nav.distance_to_destination = distance;
        nav.path = hit.path.clone();
        nav.destination_behind = hit.distance < 0.0;
        nav.waiting_for_signal = None;
        nav.destination = Some(hit.station);
    });
    DRIVEN.lock().unwrap().insert(id);
    distance
}

/// `cancelNavigation`.
pub fn cancel_navigation(id: u128) {
    motion::nav_mut(id, |nav| {
        nav.distance_to_destination = 0.0;
        nav.path.clear();
        nav.destination = None;
    });
    DRIVEN.lock().unwrap().remove(&id);
}

/// `Navigation.tick`'s approach (no signals, no curves) for the trains the driver sent to a
/// station: full speed by the throttle until the braking distance, at most a tenth of top speed
/// per block in the last ten, the last bit at its own length.
pub fn approach_tick(host: &mut dyn ServerHost, trains: &[u128]) {
    let ids: Vec<u128> = DRIVEN.lock().unwrap().iter().copied().filter(|id| trains.contains(id)).collect();
    for id in ids {
        let (destination, distance, behind) =
            motion::nav_mut(id, |n| (n.destination, n.distance_to_destination, n.destination_behind));
        if destination.is_none() {
            DRIVEN.lock().unwrap().remove(&id);
            continue;
        }
        let (Some(view), Some((top, _, acceleration))) = (motion::view(&*host, id), motion::limits(&*host, id)) else {
            continue;
        };
        let speed = view.speed;
        let braking = speed * speed / (2.0 * acceleration);
        let speed_mod = if behind { -1.0 } else { 1.0 };
        let target_distance = distance + 0.25;
        if target_distance < -10.0 {
            cancel_navigation(id);
        } else if target_distance - speed.abs() < 0.03125 {
            motion::set_speed(&*host, id, target_distance.max(0.03125) * speed_mod);
        } else {
            if target_distance < 10.0 {
                let max_approach = top * (target_distance / 10.0);
                if speed * speed_mod > max_approach {
                    motion::set_speed(&*host, id, speed + (max_approach - speed.abs()) * 0.5 * speed_mod);
                    continue;
                }
            }
            let top = top * view.throttle;
            let target = if target_distance > braking { top * speed_mod } else { 0.0 };
            motion::set_target_speed(&*host, id, target, 1.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trains::motion::point::tests::*;

    fn station(g: &mut Graph, id: u128, a: (f64, f64), b: (f64, f64), position: f64) {
        let mut p = EdgePoint::new(id, PointType::Station);
        p.edge = [loc(a.0, a.1), loc(b.0, b.1)];
        p.position = position;
        g.points.insert(id, p);
        g.add_point_to_edge(&loc(a.0, a.1), &loc(b.0, b.1), id);
    }

    #[test]
    fn a_station_ahead_is_found_and_one_behind_is_not() {
        // A straight line 0..64 on x; a station 40 blocks along, facing travel from x=0.
        let mut g = line(&[(0.0, 0.0), (64.0, 0.0)]);
        station(&mut g, 7, (0.0, 0.0), (64.0, 0.0), 24.0);
        let start = Point { nodes: Some([loc(0.0, 0.0), loc(64.0, 0.0)]), position: 10.0, upside_down: false };
        let none = |_: u128| None;
        let world = World { me: 1, present: &none };
        // Standing still: the minimum distance is 0, the search reaches 32 blocks.
        let ahead = nearest_approachable(&g, &start, true, 0.0, 3.0 / 400.0, &world);
        let behind = nearest_approachable(&g, &start, false, 0.0, 3.0 / 400.0, &world);
        assert_eq!((ahead, behind), (Some(7), None));
        let hit = path_to_station(&g, &start, &start, 7, &world).unwrap();
        assert!(hit.distance > 0.0);
    }
}
