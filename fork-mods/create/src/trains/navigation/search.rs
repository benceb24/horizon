//! `Navigation.search` and `findPathTo`: a cost-ordered search over the graph's edges from the
//! train's front (or back), with Create's penalties (other trains' ends, occupied or forced-red
//! signals, stations with another train, passing a station) and its distance heuristic towards
//! the destinations. Bounded: at most [`MAX_EDGES`] edges per search (a wasm call past 1 s stops
//! the mod); Create's search has no bound, a graph that large is far past any survival world.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

use crate::trains::graph::location::NodeLoc;
use crate::trains::graph::model::{Edge, EdgePoint, Graph, PointType};
use crate::trains::graph::railways::Railways;
use crate::trains::signal::{boundary, groups};
use crate::trains::station::train::Point;

/// Edges looked at per search, at most.
pub const MAX_EDGES: usize = 20_000;

pub type EdgeKey = [NodeLoc; 2];

/// `DiscoveredPath`.
#[derive(Clone, Debug, PartialEq)]
pub struct Discovered {
    /// Signed: negative when the destination is behind the train.
    pub distance: f64,
    pub cost: f64,
    pub path: Vec<EdgeKey>,
    pub destination: u128,
}

/// What a search knows of the world beyond the graph.
pub struct World<'a> {
    pub rw: &'a Railways,
    pub graph: &'a Graph,
    /// The searching train.
    pub train: u128,
    /// `ticksWaitingForSignal`.
    pub ticks_waiting: i32,
    /// `GlobalStation.getPresentTrain`, by station id.
    pub present: &'a dyn Fn(u128) -> Option<u128>,
    /// Edge penalties from other trains' ends (`costRelevant` searches only).
    pub penalties: BTreeMap<EdgeKey, i32>,
}

/// `stationTest(distance, cost, reachedVia, (nodes, edge), station)`; true ends the search.
pub type StationTest<'a> = dyn FnMut(f64, f64, &BTreeMap<EdgeKey, (bool, EdgeKey)>, &EdgeKey, &EdgePoint) -> bool + 'a;

fn assembling(p: &EdgePoint) -> bool {
    matches!(p.extra.get(&"Assembling".into()), Some(mod_api::Tag::Byte(b)) if *b != 0)
}

/// `GlobalStation.canApproachFrom(side)`.
pub fn can_approach_from(p: &EdgePoint, side: &NodeLoc) -> bool {
    p.kind == PointType::Station && p.is_primary(side) && !assembling(p)
}

/// `TrackEdgePoint.canNavigateVia(side)` with `GlobalStation`'s override.
fn can_navigate_via(p: &EdgePoint, side: &NodeLoc) -> bool {
    p.can_navigate_via(side) && !(p.kind == PointType::Station && assembling(p))
}

struct Frontier {
    distance: f64,
    penalty: i32,
    remaining: f64,
    has_destination: bool,
    node1: NodeLoc,
    node2: NodeLoc,
    order: u64,
}

impl Frontier {
    fn key(&self) -> f64 {
        self.distance + f64::from(self.penalty) + self.remaining
    }
}

impl PartialEq for Frontier {
    fn eq(&self, o: &Self) -> bool {
        self.cmp(o) == Ordering::Equal
    }
}
impl Eq for Frontier {}
impl PartialOrd for Frontier {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Frontier {
    /// Reversed (a min-heap on `distance + penalty + remaining`, as `FrontierEntry.compareTo`).
    fn cmp(&self, o: &Self) -> Ordering {
        o.key().total_cmp(&self.key()).then(o.order.cmp(&self.order))
    }
}

/// What the signal at `p` adds to the cost of entering it from `side` (`isForcedRed`: 400;
/// occupied: the signal weight, halved each time). None: no change.
fn signal_penalty(rw: &Railways, p: &EdgePoint, side: &NodeLoc, weight: &mut i32) -> i32 {
    let primary = p.is_primary(side);
    if boundary::forced_red(p, primary) {
        return 400;
    }
    let Some(group) = boundary::group(p, primary) else { return 0 };
    if !rw.groups.contains_key(&group) {
        return 0;
    }
    if groups::occupied_unless_boundary(rw, group, p.id) {
        let w = *weight;
        *weight /= 2;
        return w;
    }
    0
}

/// `search(maxDistance, maxCost, forward, destinations, stationTest)` from `start` (the front
/// point when `forward`, else the back point; both face the train's way).
#[allow(clippy::too_many_arguments)]
pub fn search(
    w: &World<'_>,
    start: &Point,
    forward: bool,
    max_distance: f64,
    max_cost: f64,
    destinations: &[&EdgePoint],
    test: &mut StationTest<'_>,
) {
    let g = w.graph;
    let Some([sn1, sn2]) = start.nodes.clone() else { return };
    let (initial1, initial2) = if forward { (sn1, sn2) } else { (sn2, sn1) };
    let Some(initial_edge) = g.edge(&initial1, &initial2) else { return };
    let cost_relevant = max_cost >= 0.0;
    let length = initial_edge.length();
    let to_node2 = if forward { length - start.position } else { start.position };
    let mut signal_weight = (w.ticks_waiting * 2).clamp(25, 200);
    let mut penalty = if cost_relevant { w.penalties.get(&[initial1.clone(), initial2.clone()]).copied().unwrap_or(0) } else { 0 };
    let mut reached: BTreeMap<EdgeKey, (bool, EdgeKey)> = BTreeMap::new();
    let initial_key = [initial1.clone(), initial2.clone()];
    for p in initial_edge.data.points.iter().filter_map(|id| g.points.get(id)) {
        if p.location_on(&initial1, length) < length - to_node2 {
            continue;
        }
        if cost_relevant && to_node2 + f64::from(penalty) > max_cost {
            return;
        }
        if !can_navigate_via(p, &initial2) {
            return;
        }
        match p.kind {
            PointType::Signal => {
                let add = signal_penalty(w.rw, p, &initial2, &mut signal_weight);
                penalty += add;
            }
            PointType::Station => {
                let present = (w.present)(p.id);
                let own = present == Some(w.train);
                if present.is_some() && !own {
                    penalty += 300;
                }
                if can_approach_from(p, &initial2) && test(to_node2, to_node2 + f64::from(penalty), &reached, &initial_key, p) {
                    return;
                }
                if !own {
                    penalty += 50;
                }
            }
            PointType::Observer => {}
        }
    }
    if cost_relevant && to_node2 + f64::from(penalty) > max_cost {
        return;
    }
    let mut order = 0u64;
    let mut frontier = BinaryHeap::new();
    frontier.push(Frontier {
        distance: to_node2,
        penalty,
        remaining: 0.0,
        has_destination: false,
        node1: initial1.clone(),
        node2: initial2.clone(),
        order,
    });
    let mut visited: BTreeSet<EdgeKey> = BTreeSet::new();
    while let Some(entry) = frontier.pop() {
        let key = [entry.node1.clone(), entry.node2.clone()];
        if !visited.insert(key.clone()) {
            continue;
        }
        if visited.len() > MAX_EDGES {
            return;
        }
        let distance = entry.distance;
        if distance > max_distance {
            continue;
        }
        let Some(edge) = g.edge(&entry.node1, &entry.node2) else { continue };
        let (node1, node2) = (&entry.node1, &entry.node2);
        if entry.has_destination {
            for p in edge.data.points.iter().filter_map(|id| g.points.get(id)) {
                if can_approach_from(p, node2) && test(distance, f64::from(entry.penalty), &reached, &key, p) {
                    return;
                }
            }
        }
        let targets: Vec<(&NodeLoc, &Edge)> =
            g.connections(node2).filter(|(k, e)| *k != node1 && edge.can_travel_to(e)).collect();
        let several = targets.len() > 1;
        'targets: for (new_node, new_edge) in targets.iter().copied() {
            let mut new_penalty = entry.penalty;
            let edge_length = new_edge.length();
            let new_distance = distance + edge_length;
            let new_key = [node2.clone(), new_node.clone()];
            if cost_relevant {
                new_penalty += w.penalties.get(&new_key).copied().unwrap_or(0);
            }
            let mut has_destination = false;
            for p in new_edge.data.points.iter().filter_map(|id| g.points.get(id)) {
                if *node2 == initial1 && p.location_on(node2, edge_length) < edge_length - to_node2 {
                    continue;
                }
                if cost_relevant && new_distance + f64::from(new_penalty) > max_cost || !can_navigate_via(p, new_node) {
                    continue 'targets;
                }
                match p.kind {
                    PointType::Signal => {
                        new_penalty += signal_penalty(w.rw, p, new_node, &mut signal_weight);
                    }
                    PointType::Station => {
                        let present = (w.present)(p.id);
                        let own = present == Some(w.train);
                        if present.is_some() && !own {
                            new_penalty += 300;
                        }
                        if can_approach_from(p, new_node)
                            && test(new_distance, new_distance + f64::from(new_penalty), &reached, &new_key, p)
                        {
                            has_destination = true;
                            break;
                        }
                        if !own {
                            new_penalty += 50;
                        }
                    }
                    PointType::Observer => {}
                }
            }
            if cost_relevant && new_distance + f64::from(new_penalty) > max_cost {
                continue;
            }
            let mut remaining = 0.0;
            if !destinations.is_empty() {
                remaining = f64::MAX;
                let at = new_node.location();
                for d in destinations {
                    let dn = &d.edge[0];
                    let loc = dn.location();
                    let mut v = [(at[0] - loc[0]).abs(), (at[1] - loc[1]).abs(), (at[2] - loc[2]).abs()];
                    v.sort_by(f64::total_cmp);
                    let mut current = 0.317837245195782 * v[0] + 0.414213562373095 * v[1] + v[2] + d.position;
                    if node2 == dn {
                        current -= edge_length * 2.0;
                    }
                    remaining = remaining.min(current);
                }
            }
            reached.entry(new_key.clone()).or_insert((several, key.clone()));
            order += 1;
            frontier.push(Frontier {
                distance: new_distance,
                penalty: new_penalty,
                remaining,
                has_destination,
                node1: node2.clone(),
                node2: new_node.clone(),
                order,
            });
        }
    }
}

/// What `findPathTo` needs of the train.
pub struct Searching<'a> {
    pub leading: &'a Point,
    pub trailing: &'a Point,
    /// `navigation.destination != null` and `destinationBehindTrain`.
    pub navigating: Option<bool>,
    pub forward_conductor: bool,
    pub backward_conductor: bool,
    pub double_ended: bool,
    pub paused: bool,
}

/// `findPathTo(destinations, maxCost)`.
pub fn find_path_to(w: &World<'_>, t: &Searching<'_>, destinations: &[&EdgePoint], max_cost: f64) -> Option<Discovered> {
    let g = w.graph;
    let mut results: [Option<Discovered>; 2] = [None, None];
    for (slot, forward) in [(0usize, true), (1, false)] {
        if t.navigating.is_some_and(|behind| behind == forward) {
            continue;
        }
        let point = if forward { t.leading } else { t.trailing };
        let Some([n1, n2]) = point.nodes.clone() else { continue };
        let initial: EdgeKey = if forward { [n1, n2] } else { [n2, n1] };
        let mut found: Option<Discovered> = None;
        let mut test = |distance: f64, cost: f64, reached: &BTreeMap<EdgeKey, (bool, EdgeKey)>, nodes: &EdgeKey, station: &EdgePoint| {
            if !destinations.iter().any(|d| d.id == station.id) {
                return false;
            }
            let Some(edge) = g.edge(&nodes[0], &nodes[1]) else { return false };
            let mut path = Vec::new();
            let mut to_reach = nodes.clone();
            let mut edge_reached = nodes.clone();
            let mut back = reached.get(&edge_reached).cloned();
            let mut guard = 0;
            while let Some((several, via)) = back {
                if edge_reached == initial || guard > MAX_EDGES {
                    break;
                }
                guard += 1;
                if several {
                    path.insert(0, to_reach.clone());
                }
                to_reach = via.clone();
                edge_reached = via;
                back = reached.get(&edge_reached).cloned();
            }
            let length = edge.length();
            let position = length - station.location_on(&nodes[0], length);
            let to_destination = distance - position;
            found = Some(Discovered {
                distance: if forward { to_destination } else { -to_destination },
                cost,
                path,
                destination: station.id,
            });
            true
        };
        search(w, point, forward, f64::MAX, max_cost, destinations, &mut test);
        results[slot] = found;
    }
    let [front, back] = results;
    let can_forward = t.forward_conductor || t.paused;
    let can_backward = t.double_ended && t.backward_conductor || t.paused;
    match (front, back) {
        (front, None) => front.filter(|_| can_forward),
        (front, Some(_)) if !can_backward => front.filter(|_| can_forward),
        (Some(front), Some(back)) if can_forward => {
            let front_better = if max_cost == -1.0 { -back.distance > front.distance } else { back.cost > front.cost };
            Some(if front_better { front } else { back })
        }
        (_, Some(back)) => Some(back),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trains::graph::model::uuid_of;
    use crate::trains::motion::point::tests::{connect, line, loc, point};

    fn station(g: &mut Graph, id: u128, a: (f64, f64), b: (f64, f64), position: f64) {
        let mut p = EdgePoint::new(id, PointType::Station);
        p.edge = [loc(a.0, a.1), loc(b.0, b.1)];
        p.position = position;
        g.points.insert(id, p);
        g.add_point_to_edge(&loc(a.0, a.1), &loc(b.0, b.1), id);
        g.add_point_to_edge(&loc(b.0, b.1), &loc(a.0, a.1), id);
    }

    fn railways(g: Graph) -> Railways {
        let mut rw = Railways::default();
        rw.graphs.push(g);
        rw
    }

    fn searching<'a>(lead: &'a Point, trail: &'a Point) -> Searching<'a> {
        Searching {
            leading: lead,
            trailing: trail,
            navigating: None,
            forward_conductor: true,
            backward_conductor: false,
            double_ended: false,
            paused: false,
        }
    }

    #[test]
    fn a_station_ahead_is_found_with_its_distance() {
        // 0 -> 16 -> 32 along x; the station is 4 blocks before the far end (position from node
        // 1 of its edge's first-named direction).
        let mut g = line(&[(0.0, 0.0), (16.0, 0.0), (32.0, 0.0)]);
        station(&mut g, 5, (16.0, 0.0), (32.0, 0.0), 12.0);
        let rw = railways(g);
        let g = &rw.graphs[0];
        let none = |_| None;
        let w = World { rw: &rw, graph: g, train: 1, ticks_waiting: 0, present: &none, penalties: BTreeMap::new() };
        let lead = point((0.0, 0.0), (16.0, 0.0), 2.0);
        let trail = point((0.0, 0.0), (16.0, 0.0), 0.0);
        let st = g.points.get(&5).unwrap();
        let found = find_path_to(&w, &searching(&lead, &trail), &[st], f64::MAX).expect("a path");
        assert_eq!(found.destination, 5);
        // From x=2 to the station at x=28 (primary side is node 32: approached heading east).
        let _ = uuid_of;
        assert!((found.distance - 26.0).abs() < 1e-6, "{found:?}");
        assert!(found.path.is_empty());
    }

    #[test]
    fn a_junction_is_taken_towards_the_destination() {
        // A Y: 0 -> 16, then 16 -> 32 (straight) and 16 -> (32, 8) (a second line, still within
        // `canTravelTo`'s 0.875 dot). The station is on the second line.
        let mut g = line(&[(0.0, 0.0), (16.0, 0.0), (32.0, 0.0)]);
        connect(&mut g, (16.0, 0.0), (40.0, 6.0));
        station(&mut g, 9, (16.0, 0.0), (40.0, 6.0), 4.0);
        let rw = railways(g);
        let g = &rw.graphs[0];
        let none = |_| None;
        let w = World { rw: &rw, graph: g, train: 1, ticks_waiting: 0, present: &none, penalties: BTreeMap::new() };
        let lead = point((0.0, 0.0), (16.0, 0.0), 4.0);
        let trail = point((0.0, 0.0), (16.0, 0.0), 0.0);
        let st = g.points.get(&9).unwrap();
        let found = find_path_to(&w, &searching(&lead, &trail), &[st], f64::MAX).expect("a path");
        assert_eq!(found.path, vec![[loc(16.0, 0.0), loc(40.0, 6.0)]]);
        // No conductor facing forward and no back driver: no path.
        let mut s = searching(&lead, &trail);
        s.forward_conductor = false;
        assert!(find_path_to(&w, &s, &[st], f64::MAX).is_none());
    }

    #[test]
    fn a_station_behind_is_found_driving_backwards() {
        // Stations at x=4 (A, facing west: approached heading west) and x=28 (B, facing east);
        // the train stands at B facing east (lead at 28, trail at 22), A is behind it: double
        // ended with a backward conductor, it backs up 18 blocks.
        let mut g = line(&[(0.0, 0.0), (16.0, 0.0), (32.0, 0.0)]);
        station(&mut g, 5, (16.0, 0.0), (0.0, 0.0), 12.0);
        station(&mut g, 6, (16.0, 0.0), (32.0, 0.0), 12.0);
        let rw = railways(g);
        let g = &rw.graphs[0];
        let none = |_| None;
        let w = World { rw: &rw, graph: g, train: 1, ticks_waiting: 0, present: &none, penalties: BTreeMap::new() };
        let lead = point((16.0, 0.0), (32.0, 0.0), 12.0);
        let trail = point((16.0, 0.0), (32.0, 0.0), 6.0);
        let st = g.points.get(&5).unwrap();
        let mut s = searching(&lead, &trail);
        s.double_ended = true;
        s.backward_conductor = true;
        let found = find_path_to(&w, &s, &[st], f64::MAX).expect("a path backwards");
        assert!((found.distance + 18.0).abs() < 1e-6, "{found:?}");
        // Without the backward conductor there is no way there.
        s.backward_conductor = false;
        assert!(find_path_to(&w, &s, &[st], f64::MAX).is_none());
    }
}
