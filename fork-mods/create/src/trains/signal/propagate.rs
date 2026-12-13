//! `SignalPropagator`, `SignalBoundary.setGroup`, the edge data's group calls
//! (`setSingleSignalGroup`, `refreshIntersectingSignalGroups`, `getGroupAtPosition`) and
//! `TrackGraph.resolveIntersectingEdgeGroups`.
//!
//! Every walk visits each edge of its graph at most once.

use std::collections::{BTreeSet, VecDeque};
use std::sync::Mutex;

use super::boundary;
use super::groups;
use crate::trains::graph::location::NodeLoc;
use crate::trains::graph::model::{EdgePoint, Graph, PASSIVE_GROUP, PointType};
use crate::trains::graph::railways::Railways;

/// Edges whose trains must look at their signal blocks again (`notifyTrains` sets
/// `train.updateSignalBlocks`): graph id and the edge's nodes. T4 takes them with
/// [`super::take_notified_edges`].
pub(super) static NOTIFIED: Mutex<Vec<(u128, NodeLoc, NodeLoc)>> = Mutex::new(Vec::new());

fn notify_trains(graph: u128, a: &NodeLoc, b: &NodeLoc) {
    let mut n = NOTIFIED.lock().unwrap();
    if n.len() < 4096 {
        n.push((graph, a.clone(), b.clone()));
    }
}

fn point<'a>(rw: &'a Railways, graph: u128, id: u128) -> Option<&'a EdgePoint> {
    rw.graph(graph)?.points.get(&id)
}

fn point_mut(rw: &mut Railways, graph: u128, id: u128) -> Option<&mut EdgePoint> {
    rw.graph_mut(graph)?.points.get_mut(&id)
}

/// `SignalBoundary.setGroup(primary, groupId)`: also keeps the two sides' groups adjacent.
pub fn set_group(rw: &mut Railways, graph: u128, signal: u128, primary: bool, group: Option<u128>) {
    let Some(p) = point_mut(rw, graph, signal) else { return };
    let previous = boundary::group(p, primary);
    boundary::put_group(p, primary, group);
    let opposite = boundary::group(p, !primary);
    rw.version += 1;
    if let Some(o) = opposite
        && groups::exists(rw, o)
    {
        if let Some(prev) = previous {
            groups::remove_adjacent(o, prev);
        }
        if let Some(g) = group {
            groups::put_adjacent(o, g);
        }
    }
    if let Some(g) = group
        && groups::exists(rw, g)
        && let Some(o) = opposite
    {
        groups::put_adjacent(g, o);
    }
}

/// `setGroupAndUpdate(side, groupId)`.
fn set_group_and_update(rw: &mut Railways, graph: u128, signal: u128, side: &NodeLoc, group: u128) {
    let Some(p) = point(rw, graph, signal) else { return };
    let primary = p.is_primary(side);
    set_group(rw, graph, signal, primary, Some(group));
    if let Some(p) = point_mut(rw, graph, signal) {
        boundary::set_update(p, primary, false);
    }
    super::forget_chain(signal, primary);
}

/// `queueUpdate(side)`.
fn queue_update(rw: &mut Railways, graph: u128, signal: u128, side: &NodeLoc) {
    if let Some(p) = point_mut(rw, graph, signal) {
        let primary = p.is_primary(side);
        boundary::set_update(p, primary, true);
    }
}

/// `getGroup(side)`.
fn group_facing(rw: &Railways, graph: u128, signal: u128, side: &NodeLoc) -> Option<u128> {
    let p = point(rw, graph, signal)?;
    boundary::group(p, p.is_primary(side))
}

/// `EdgeData.refreshIntersectingSignalGroups` on the edge `a → b`.
pub fn refresh_intersecting(rw: &mut Railways, graph: u128, a: &NodeLoc, b: &NodeLoc) {
    let Some(edge) = rw.graph(graph).and_then(|g| g.edge(a, b)) else { return };
    let crossings: Vec<(u128, Option<u128>)> = edge.data.intersections.iter().map(|i| (i.id, i.group)).collect();
    let any = !crossings.is_empty();
    for (id, group) in crossings {
        if let Some(g) = group
            && groups::exists(rw, g)
        {
            groups::remove_intersection(rw, g, id);
        }
    }
    if any && let Some(g) = rw.graph_mut(graph) {
        g.deferred.push([a.clone(), b.clone()]);
    }
}

/// `EdgeData.setSingleSignalGroup(graph, group)` on the edge `a → b`.
fn set_single_group(rw: &mut Railways, graph: u128, a: &NodeLoc, b: &NodeLoc, group: Option<u128>) {
    let Some(current) = rw.graph(graph).and_then(|g| g.edge(a, b)).map(|e| e.data.single_group) else { return };
    if current != group {
        refresh_intersecting(rw, graph, a, b);
    }
    if let Some(e) = rw.graph_mut(graph).and_then(|g| g.edge_mut(a, b)) {
        e.data.single_group = group;
    }
}

fn has_boundaries(g: &Graph, a: &NodeLoc, b: &NodeLoc) -> bool {
    g.edge(a, b).is_some_and(|e| e.data.has_signal_boundaries())
}

/// What a boundary callback is given: the node it was reached from and the boundary.
type BoundaryCb<'a> = dyn FnMut(&mut Railways, u128, &NodeLoc, u128) -> bool + 'a;
/// What a non-boundary callback is given: the edge (both nodes) without signals.
type EdgeCb<'a> = dyn FnMut(&mut Railways, u128, &NodeLoc, &NodeLoc) -> bool + 'a;

/// `walkSignals(graph, signal, front, ...)`.
fn walk_from_signal(
    rw: &mut Railways,
    graph: u128,
    signal: u128,
    front: bool,
    on_boundary: &mut BoundaryCb<'_>,
    on_edge: &mut EdgeCb<'_>,
    for_collection: bool,
) {
    let Some(p) = point(rw, graph, signal) else { return };
    let [first, second] = p.edge.clone();
    let (node1, node2) = if front { (first, second) } else { (second, first) };
    let Some(g) = rw.graph(graph) else { return };
    if !g.has(&node1) || !g.has(&node2) {
        return;
    }
    let Some(start) = g.edge(&node1, &node2) else { return };
    let location = p.location_on(&node1, start.length());
    if !for_collection {
        notify_trains(graph, &node1, &node2);
        notify_trains(graph, &node2, &node1);
        refresh_intersecting(rw, graph, &node1, &node2);
    }
    let Some(g) = rw.graph(graph) else { return };
    let immediate = g.next_point(&node1, &node2, Some(PointType::Signal), location).map(|p| p.id);
    match immediate {
        Some(b) => {
            if on_boundary(rw, graph, &node1, b) {
                refresh_intersecting(rw, graph, &node1, &node2);
            }
        }
        None => walk(rw, graph, VecDeque::from([(node2, Some(node1))]), on_boundary, on_edge, for_collection),
    }
}

/// The frontier walk of `walkSignals`.
fn walk(
    rw: &mut Railways,
    graph: u128,
    mut frontier: VecDeque<(NodeLoc, Option<NodeLoc>)>,
    on_boundary: &mut BoundaryCb<'_>,
    on_edge: &mut EdgeCb<'_>,
    for_collection: bool,
) {
    let mut visited: BTreeSet<(NodeLoc, NodeLoc)> = BTreeSet::new();
    let limit = rw.graph(graph).map_or(0, |g| g.edges.values().map(|m| m.len()).sum::<usize>()) + 1;
    let mut steps = 0;
    'frontier: while let Some((current, prev)) = frontier.pop_front() {
        steps += 1;
        if steps > limit * 2 {
            break;
        }
        let Some(g) = rw.graph(graph) else { return };
        let nexts: Vec<NodeLoc> = g.connections(&current).map(|(n, _)| n.clone()).collect();
        for next in nexts {
            if prev.as_ref() == Some(&next) {
                continue;
            }
            if !visited.insert((current.clone(), next.clone())) {
                continue;
            }
            let Some(g) = rw.graph(graph) else { return };
            if for_collection {
                let can = match &prev {
                    Some(pr) => match (g.edge(pr, &current), g.edge(&current, &next)) {
                        (Some(a), Some(b)) => a.can_travel_to(b),
                        _ => false,
                    },
                    None => false,
                };
                if !can {
                    continue;
                }
            }
            visited.insert((next.clone(), current.clone()));
            let mut stop = false;
            for flip in [false, true] {
                let (a, b) = if flip { (next.clone(), current.clone()) } else { (current.clone(), next.clone()) };
                let Some(g) = rw.graph(graph) else { return };
                if !has_boundaries(g, &a, &b) {
                    if on_edge(rw, graph, &a, &b) {
                        notify_trains(graph, &a, &b);
                    }
                } else {
                    let next_boundary = g.next_point(&a, &b, Some(PointType::Signal), 0.0).map(|p| p.id);
                    if let Some(nb) = next_boundary {
                        if on_boundary(rw, graph, &current, nb) {
                            notify_trains(graph, &current, &next);
                            notify_trains(graph, &next, &current);
                            refresh_intersecting(rw, graph, &a, &b);
                        }
                        stop = true;
                        break;
                    }
                }
            }
            if stop {
                continue;
            }
            frontier.push_back((next, Some(current.clone())));
            let _ = &mut frontier;
        }
        continue 'frontier;
    }
}

/// The non-boundary callback of removals and new nodes: an edge without signals goes back to
/// its graph's own group.
fn reset_to_passive(rw: &mut Railways, graph: u128, a: &NodeLoc, b: &NodeLoc) -> bool {
    let has = rw.graph(graph).is_some_and(|g| has_boundaries(g, a, b));
    if has {
        return false;
    }
    set_single_group(rw, graph, a, b, Some(PASSIVE_GROUP));
    true
}

/// `onSignalRemoved`: both sides' groups go and the signals around update.
pub fn on_signal_removed(rw: &mut Railways, graph: u128, signal: u128) {
    if let Some(p) = point_mut(rw, graph, signal) {
        boundary::set_update(p, true, false);
        boundary::set_update(p, false, false);
    }
    for front in [true, false] {
        let id = point(rw, graph, signal).and_then(|p| boundary::group(p, front));
        groups::remove(rw, id);
        walk_from_signal(
            rw,
            graph,
            signal,
            front,
            &mut |rw, g, node1, b| {
                queue_update(rw, g, b, node1);
                false
            },
            &mut reset_to_passive,
            false,
        );
    }
}

/// `notifySignalsOfNewNode`.
pub fn notify_signals_of_new_node(rw: &mut Railways, graph: u128, node: &NodeLoc) {
    if rw.graph(graph).is_none_or(|g| g.points.values().all(|p| p.kind != PointType::Signal)) {
        // No signal in the graph: every edge keeps (or gets) the graph's own group already.
        return;
    }
    walk(
        rw,
        graph,
        VecDeque::from([(node.clone(), None)]),
        &mut |rw, g, node1, b| {
            queue_update(rw, g, b, node1);
            false
        },
        &mut reset_to_passive,
        false,
    );
}

/// `propagateSignalGroup(graph, signal, front)`: a new group for that side, out to the next
/// signals.
pub fn propagate_group(rw: &mut Railways, graph: u128, signal: u128, front: bool) {
    let id = rw.random_uuid();
    groups::create(rw, id);
    set_group(rw, graph, signal, front, Some(id));
    walk_from_signal(
        rw,
        graph,
        signal,
        front,
        &mut |rw, g, node1, b| {
            let current = group_facing(rw, g, b, node1);
            groups::remove(rw, current);
            set_group_and_update(rw, g, b, node1, id);
            true
        },
        &mut |rw, g, a, b| {
            let single = rw.graph(g).and_then(|gr| gr.edge(a, b)).and_then(|e| e.data.single_group);
            groups::remove(rw, single);
            set_single_group(rw, g, a, b, Some(id));
            true
        },
        false,
    );
    groups::resolve_color(rw, id);
}

/// `collectChainedSignals`: the signals a cross signal's side looks ahead to, with the side of
/// each that faces away (`!isPrimary(node1)`).
pub fn collect_chained(rw: &mut Railways, graph: u128, signal: u128, front: bool) -> Vec<(u128, bool)> {
    let mut out: Vec<(u128, bool)> = Vec::new();
    walk_from_signal(
        rw,
        graph,
        signal,
        front,
        &mut |rw, g, node1, b| {
            if let Some(p) = point(rw, g, b) {
                let side = !p.is_primary(node1);
                out.retain(|(id, _)| *id != b);
                out.push((b, side));
            }
            false
        },
        &mut |_, _, _, _| false,
        true,
    );
    out
}

/// `EdgeData.getGroupAtPosition` on the edge `a → b`.
pub fn group_at(g: &Graph, a: &NodeLoc, b: &NodeLoc, position: f64) -> Option<u128> {
    let edge = g.edge(a, b)?;
    if !edge.data.has_signal_boundaries() {
        return edge.data.effective_group(g.id);
    }
    let length = edge.length();
    let first = g.next_point(a, b, Some(PointType::Signal), 0.0)?;
    let mut current = boundary::group(first, first.is_primary(a));
    for id in &edge.data.points {
        let Some(p) = g.points.get(id) else { continue };
        if p.kind != PointType::Signal {
            continue;
        }
        if p.location_on(a, length) >= position {
            return current;
        }
        current = boundary::group(p, p.is_primary(b));
    }
    current
}

/// `TrackGraph.resolveIntersectingEdgeGroups`: crossings on deferred edges join their groups.
pub fn resolve_intersections(rw: &mut Railways, graph: u128) {
    let Some(g) = rw.graph_mut(graph) else { return };
    let deferred = std::mem::take(&mut g.deferred);
    for [a, b] in deferred {
        let Some(g) = rw.graph(graph) else { return };
        let Some(edge) = g.edge(&a, &b) else { continue };
        let crossings = edge.data.intersections.clone();
        for crossing in crossings {
            let Some(g) = rw.graph(graph) else { return };
            let group = group_at(g, &a, &b, crossing.location);
            let [t1, t2] = crossing.target.clone();
            let Some(other_graph) = rw.graph_at(&t1) else { continue };
            if other_graph.edge(&t1, &t2).is_none() {
                continue;
            }
            let other = group_at(other_graph, &t1, &t2, crossing.target_location);
            let (Some(group), Some(other)) = (group, other) else { continue };
            if !groups::exists(rw, group) || !groups::exists(rw, other) {
                continue;
            }
            if let Some(e) = rw.graph_mut(graph).and_then(|g| g.edge_mut(&a, &b))
                && let Some(i) = e.data.intersections.iter_mut().find(|i| i.id == crossing.id)
            {
                i.group = Some(group);
            }
            groups::put_intersection(rw, group, crossing.id, other);
            groups::put_intersection(rw, other, crossing.id, group);
        }
    }
}
