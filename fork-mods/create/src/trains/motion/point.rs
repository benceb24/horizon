//! `TravellingPoint`: a wheel point moving along the graph's edges.
//!
//! A point is T3's [`Point`] (the edge `nodes[0] → nodes[1]` and its distance from the first
//! node). [`travel`] moves it as Create's `TravellingPoint.travel` does: along curves by
//! `incrementT`, through nodes by asking a [`Selector`] where more than one edge goes on, and it
//! tells a [`Listener`] about every edge point (station, signal, observer) it passes, which may
//! stop it there. The edge is looked up in the graph each time (Create keeps the `TrackEdge`).

use crate::trains::graph::location::NodeLoc;
use crate::trains::graph::model::{Edge, EdgePoint, Graph};
use crate::trains::station::train::Point;
use crate::trains::track::mth::{self, V3};

/// Picks one of the edges a point can go on to: called with the graph, the point's current
/// edge, whether it moves forward, and the choices (their far node and edge). Returns an index.
pub type Selector<'a> = dyn FnMut(&Graph, &Edge, bool, &[(&NodeLoc, &Edge)]) -> usize + 'a;

/// Told of each edge point passed: the distance from where the point started, the edge point,
/// and the edge's nodes in the direction of travel. True stops the point at the edge point.
pub type Listener<'a> = dyn FnMut(f64, &EdgePoint, [&NodeLoc; 2]) -> bool + 'a;

/// What [`travel`] did: how far it moved (signed) and whether the track ended (`blocked`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Travel {
    pub moved: f64,
    pub blocked: bool,
}

/// `ignoreEdgePoints`.
pub fn ignore(_: f64, _: &EdgePoint, _: [&NodeLoc; 2]) -> bool {
    false
}

/// `TravellingPoint.SteerDirection`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Steer {
    #[default]
    None,
    Left,
    Right,
}

impl Steer {
    fn target_dot(self) -> f64 {
        match self {
            Steer::None => 0.0,
            Steer::Left => -1.0,
            Steer::Right => 1.0,
        }
    }
}

/// `TravellingPoint.steer(direction, upNormal)`: the branch whose start turns most nearly as asked.
pub fn steer(direction: Steer, up: V3) -> impl FnMut(&Graph, &Edge, bool, &[(&NodeLoc, &Edge)]) -> usize {
    move |_, current, _, targets| {
        let mut closest = f64::MAX;
        let mut best = None;
        for (i, (_, edge)) in targets.iter().enumerate() {
            let trajectory = current.direction(false);
            let entry = edge.direction(true);
            let normal = mth::cross(trajectory, up);
            let dot = mth::dot(normal, entry);
            let diff = (direction.target_dot() - dot).abs();
            if diff <= closest || diff.is_nan() {
                closest = diff;
                best = Some(i);
            }
        }
        best.unwrap_or(0)
    }
}

/// `TravellingPoint.follow(other)`: the branch that leads to `other`'s edge (searched 20 steps
/// deep from each choice), else the first. `found` says whether it was found.
pub fn follow<'a>(
    other: &'a Point,
    mut found: Option<&'a mut bool>,
) -> impl FnMut(&Graph, &Edge, bool, &[(&NodeLoc, &Edge)]) -> usize + 'a {
    move |graph, _, forward, targets| {
        let Some([o1, o2]) = &other.nodes else { return 0 };
        let (target, secondary) = if forward { (o1, o2) } else { (o2, o1) };
        let mut report = |v: bool| {
            if let Some(f) = found.as_deref_mut() {
                *f = v;
            }
        };
        for (i, (node, _)) in targets.iter().enumerate() {
            if *node == target || *node == secondary {
                report(true);
                return i;
            }
        }
        let mut frontiers: Vec<Vec<(&NodeLoc, &Edge)>> = targets.iter().map(|t| vec![*t]).collect();
        let mut visited: Vec<Vec<(&NodeLoc, &NodeLoc)>> =
            targets.iter().map(|(_, e)| vec![(&e.node1, &e.node2)]).collect();
        for _ in 0..20 {
            for j in 0..targets.len() {
                if frontiers[j].is_empty() {
                    continue;
                }
                let (node, edge) = frontiers[j].remove(0);
                for (next_node, next_edge) in graph.connections(node) {
                    let key = (&next_edge.node1, &next_edge.node2);
                    if visited[j].contains(&key) {
                        continue;
                    }
                    visited[j].push(key);
                    if !edge.can_travel_to(next_edge) {
                        continue;
                    }
                    if next_node == target {
                        report(true);
                        return j;
                    }
                    frontiers[j].push((next_node, next_edge));
                }
            }
        }
        report(false);
        0
    }
}

/// The edge a point is on.
pub fn edge_of<'g>(graph: &'g Graph, p: &Point) -> Option<&'g Edge> {
    let [a, b] = p.nodes.as_ref()?;
    graph.edge(a, b)
}

/// `TrackNode.getNormal` of the point's first node (up when unknown).
fn node_normal(graph: &Graph, n: &NodeLoc) -> V3 {
    graph.nodes.get(n).map_or([0.0, 1.0, 0.0], |n| n.normal)
}

/// `getPosition(graph, flipUpsideDown)`: on the rail, lifted by the track's normal (the bottom of
/// the bogey block above the track), or below it upside down.
pub fn position(graph: &Graph, p: &Point, flip: bool) -> Option<V3> {
    position_with_offset(graph, p, 0.0, flip)
}

/// `getPositionWithOffset`.
pub fn position_with_offset(graph: &Graph, p: &Point, offset: f64, flip: bool) -> Option<V3> {
    let edge = edge_of(graph, p)?;
    let length = edge.length();
    let t = if length == 0.0 { 0.0 } else { (p.position + offset) / length };
    let n1 = &p.nodes.as_ref()?[0];
    let normal = edge.normal(t, node_normal(graph, n1));
    let sign = if p.upside_down ^ flip { -1.0 } else { 1.0 };
    Some(mth::add(edge.position(t), mth::scale(normal, sign)))
}

/// `TravellingPoint.reverse`.
pub fn reverse(graph: &Graph, p: &mut Point) {
    let Some(edge) = edge_of(graph, p) else { return };
    let length = edge.length();
    if let Some([a, b]) = p.nodes.take() {
        p.nodes = Some([b, a]);
    }
    p.position = length - p.position;
}

/// `edgeTraversedFrom`: tells `listen` of the edge points between `prev` and `position` on the
/// edge `n1 → n2`; the location of the one that stops it.
#[allow(clippy::too_many_arguments)]
fn traversed(
    graph: &Graph,
    edge: &Edge,
    n1: &NodeLoc,
    n2: &NodeLoc,
    position: f64,
    forward: bool,
    listen: &mut Listener<'_>,
    prev: f64,
    total: f64,
) -> Option<f64> {
    if edge.data.points.is_empty() {
        return None;
    }
    let (from, to) = if forward { (prev, position) } else { (position, prev) };
    let length = edge.length();
    let points: Vec<&EdgePoint> = edge.data.points.iter().filter_map(|id| graph.points.get(id)).collect();
    for i in 0..points.len() {
        let point = points[if forward { i } else { points.len() - i - 1 }];
        let on = point.location_on(n1, length);
        let distance = if forward { on } else { length - on };
        let passed = if forward { on >= from && on < to } else { on > from && on <= to };
        if passed {
            let nodes = if forward { [n1, n2] } else { [n2, n1] };
            if listen(total + distance, point, nodes) {
                return Some(on);
            }
        }
    }
    None
}

/// `TravellingPoint.travel`: moves `p` by `distance` (negative: backwards).
pub fn travel(graph: &Graph, p: &mut Point, distance: f64, select: &mut Selector<'_>, listen: &mut Listener<'_>) -> Travel {
    let Some([mut n1, mut n2]) = p.nodes.clone() else { return Travel::default() };
    let Some(mut edge) = graph.edge(&n1, &n2) else { return Travel::default() };
    let mut length = edge.length();
    if mth::equal(distance, 0.0) {
        return Travel::default();
    }
    let mut blocked = false;
    let mut prev = p.position;
    let mut traveled = distance;
    let t = if length == 0.0 { 0.0 } else { p.position / length };
    p.position = edge.increment_t(t, distance) * length;
    let forward = distance > 0.0;
    let mut collected = if forward { -prev } else { -length + prev };
    if let Some(at) = traversed(graph, edge, &n1, &n2, p.position, forward, listen, prev, collected) {
        p.position = at;
        return Travel { moved: p.position - prev, blocked: false };
    }
    if forward {
        while p.position > length {
            let targets: Vec<(&NodeLoc, &Edge)> =
                graph.connections(&n2).filter(|(k, e)| **k != n1 && edge.can_travel_to(e)).collect();
            if targets.is_empty() {
                traveled = distance - (p.position - length);
                p.position = length;
                blocked = true;
                break;
            }
            let i = if targets.len() == 1 { 0 } else { select(graph, edge, true, &targets).min(targets.len() - 1) };
            let (next, next_edge) = targets[i];
            let next = next.clone();
            n1 = std::mem::replace(&mut n2, next);
            edge = next_edge;
            p.position -= length;
            collected += length;
            if let Some(at) = traversed(graph, edge, &n1, &n2, p.position, true, listen, 0.0, collected) {
                traveled = distance - p.position;
                p.position = at;
                traveled += p.position;
                break;
            }
            prev = 0.0;
            length = edge.length();
        }
    } else {
        while p.position < 0.0 {
            let targets: Vec<(&NodeLoc, &Edge)> = graph
                .connections(&n1)
                .filter(|(k, _)| **k != n2 && graph.edge(k, &n1).is_some_and(|back| back.can_travel_to(edge)))
                .collect();
            if targets.is_empty() {
                traveled = distance - p.position;
                p.position = 0.0;
                blocked = true;
                break;
            }
            let i = if targets.len() == 1 { 0 } else { select(graph, edge, false, &targets).min(targets.len() - 1) };
            let next = targets[i].0.clone();
            let Some(new_edge) = graph.edge(&next, &n1) else { break };
            n2 = std::mem::replace(&mut n1, next);
            edge = new_edge;
            collected += length;
            length = edge.length();
            p.position += length;
            if let Some(at) = traversed(graph, edge, &n1, &n2, p.position, false, listen, length, collected) {
                traveled = distance - p.position;
                p.position = at;
                traveled += p.position;
                break;
            }
        }
    }
    let _ = prev;
    p.nodes = Some([n1, n2]);
    Travel { moved: traveled, blocked }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::trains::graph::location::{OVERWORLD, dim};
    use crate::trains::graph::model::Node;

    pub fn loc(x: f64, z: f64) -> NodeLoc {
        NodeLoc::new([x, 64.0, z], &dim(OVERWORLD))
    }

    /// A graph of straight edges through `nodes` in order (both ways).
    pub fn line(nodes: &[(f64, f64)]) -> Graph {
        let mut g = Graph::new(1, 0);
        for &(x, z) in nodes {
            g.nodes.insert(loc(x, z), Node { net_id: 0, normal: [0.0, 1.0, 0.0] });
        }
        for w in nodes.windows(2) {
            connect(&mut g, w[0], w[1]);
        }
        g
    }

    pub fn connect(g: &mut Graph, a: (f64, f64), b: (f64, f64)) {
        for (p, q) in [(a, b), (b, a)] {
            g.nodes.entry(loc(p.0, p.1)).or_insert(Node { net_id: 0, normal: [0.0, 1.0, 0.0] });
            let e = Edge::new(loc(p.0, p.1), loc(q.0, q.1), None, "create:andesite".into());
            g.put_connection(&loc(p.0, p.1), &loc(q.0, q.1), e);
        }
    }

    pub fn point(a: (f64, f64), b: (f64, f64), at: f64) -> Point {
        Point { nodes: Some([loc(a.0, a.1), loc(b.0, b.1)]), position: at, upside_down: false }
    }

    fn first(_: &Graph, _: &Edge, _: bool, _: &[(&NodeLoc, &Edge)]) -> usize {
        0
    }

    #[test]
    fn a_point_crosses_nodes_and_stops_at_the_end() {
        let g = line(&[(0.0, 0.0), (8.0, 0.0), (20.0, 0.0)]);
        let mut p = point((0.0, 0.0), (8.0, 0.0), 1.0);
        let r = travel(&g, &mut p, 10.0, &mut first, &mut ignore);
        assert_eq!(r, Travel { moved: 10.0, blocked: false });
        assert_eq!(p.nodes, Some([loc(8.0, 0.0), loc(20.0, 0.0)]));
        assert!((p.position - 3.0).abs() < 1e-9);
        let pos = position(&g, &p, false).unwrap();
        assert!((pos[0] - 11.0).abs() < 1e-6 && (pos[1] - 65.0).abs() < 1e-6, "{pos:?}");
        // 9 more blocks than the track has: it stops at the end.
        let r = travel(&g, &mut p, 18.0, &mut first, &mut ignore);
        assert!(r.blocked);
        assert!((r.moved - 9.0).abs() < 1e-9, "{r:?}");
        assert!((p.position - 12.0).abs() < 1e-9);
        // And back past the start.
        let r = travel(&g, &mut p, -25.0, &mut first, &mut ignore);
        assert!(r.blocked);
        assert!((r.moved + 20.0).abs() < 1e-9, "{r:?}");
        assert_eq!(p.nodes, Some([loc(0.0, 0.0), loc(8.0, 0.0)]));
        assert_eq!(p.position, 0.0);
    }

    #[test]
    fn steering_picks_the_branch_on_that_side() {
        // A junction at (8,0): straight on to (16,0), or off to (16,2) (to the right of a point
        // heading +x, whose right with y up is +z... the cross product decides).
        let mut g = line(&[(0.0, 0.0), (8.0, 0.0), (16.0, 0.0)]);
        connect(&mut g, (8.0, 0.0), (16.0, 2.0));
        for (s, want) in [(Steer::None, loc(16.0, 0.0)), (Steer::Right, loc(16.0, 2.0))] {
            let mut p = point((0.0, 0.0), (8.0, 0.0), 7.0);
            let mut sel = steer(s, [0.0, 1.0, 0.0]);
            travel(&g, &mut p, 2.0, &mut sel, &mut ignore);
            assert_eq!(p.nodes.as_ref().unwrap()[1], want, "{s:?}");
        }
    }

    #[test]
    fn follow_finds_the_branch_the_other_point_took() {
        let mut g = line(&[(0.0, 0.0), (8.0, 0.0), (16.0, 0.0)]);
        connect(&mut g, (8.0, 0.0), (16.0, 2.0));
        let leader = point((8.0, 0.0), (16.0, 2.0), 2.0);
        let mut found = false;
        let mut p = point((0.0, 0.0), (8.0, 0.0), 7.0);
        {
            let mut sel = follow(&leader, Some(&mut found));
            travel(&g, &mut p, 2.0, &mut sel, &mut ignore);
        }
        assert_eq!(p.nodes.as_ref().unwrap()[1], loc(16.0, 2.0));
        assert!(found);
    }
}
