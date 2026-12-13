//! `TrackPropagator`: the graph follows the track blocks. A track block added (or changed)
//! drops the nearest nodes around it, merges the graphs it touches and walks the track again to
//! put nodes and edges back; a track block removed drops the nodes at its ends and re-runs that
//! from the blocks next to them, splitting graphs that came apart.

use std::collections::{HashSet, VecDeque};
use std::sync::Arc;

use super::location::{Discovered, NodeLoc, java_round};
use super::railways::Railways;
use super::tracks::{self, TrackWorld};
use crate::trains::track::mth;

/// Create's `emergencyExit`: a walk stops after this many steps.
const EMERGENCY_EXIT: usize = 1000;

struct Entry {
    prev: Option<Discovered>,
    current: Discovered,
    parent: Option<Discovered>,
    /// This entry is the start node itself (Create compares the object).
    start: bool,
}

/// `ends.remove(prevNode)`: the first equal end goes.
fn remove_first(ends: &mut Vec<Discovered>, prev: &Discovered) {
    if let Some(i) = ends.iter().position(|e| e == prev) {
        ends.remove(i);
    }
}

/// `isValidGraphNodeLocation`: a junction, a dead end, a curve's end, a change of material or
/// direction, or every 16 blocks along a straight line.
pub fn is_node(location: &Discovered, next: &[Discovered], first: bool) -> bool {
    let size = next.len() as i64 - i64::from(first);
    if size != 1 {
        return true;
    }
    if location.force_node || location.different_materials() {
        return true;
    }
    if next.iter().any(|d| d.force_node) {
        return true;
    }
    if let Some(direction) = location.direction
        && next.iter().any(|d| d.not_in_line_with(direction))
    {
        return true;
    }
    let v = location.loc.location();
    let centered_x = !mth::equal(v[0], java_round(v[0]) as f64);
    let centered_z = !mth::equal(v[2], java_round(v[2]) as f64);
    if centered_x && !centered_z {
        (java_round(v[2]) as i32) % 16 == 0
    } else {
        (java_round(v[0]) as i32) % 16 == 0
    }
}

fn continue_search(frontier: &mut VecDeque<Entry>, visited: &mut HashSet<NodeLoc>, entry: &Entry, ends: Vec<Discovered>) {
    for loc in ends {
        if visited.insert(loc.loc.clone()) {
            frontier.push_back(Entry { prev: Some(entry.current.clone()), current: loc, parent: None, start: false });
        }
    }
}

/// `onRailAdded`: the graph `pos`'s track block is in afterwards, if it is a track block.
pub fn on_rail_added(rw: &mut Railways, world: &dyn TrackWorld, dim: &Arc<str>, pos: [i32; 3]) -> Option<u128> {
    let track = world.track(dim, pos)?;
    let initial = |ignore_turns: bool| -> VecDeque<Entry> {
        tracks::connected(world, dim, pos, &track, ignore_turns, None)
            .into_iter()
            .map(|d| Entry { prev: None, current: d, parent: None, start: false })
            .collect()
    };

    // The nodes nearest to the block in every direction go, with the graphs they were in.
    let mut frontier = initial(false);
    let mut visited: HashSet<NodeLoc> = HashSet::new();
    let mut connected: Vec<u128> = Vec::new();
    let mut steps = EMERGENCY_EXIT;
    while steps > 0 {
        let Some(entry) = frontier.pop_front() else { break };
        steps -= 1;
        let intersecting = rw.graphs_at(&entry.current.loc);
        for g in &intersecting {
            rw.remove_node(*g, &entry.current.loc, true);
            if !connected.contains(g) {
                connected.push(*g);
            }
        }
        if intersecting.is_empty() {
            let mut ends = tracks::walk(world, &entry.current.loc, false);
            if let Some(prev) = &entry.prev {
                remove_first(&mut ends, prev);
            }
            continue_search(&mut frontier, &mut visited, &entry, ends);
        }
    }
    frontier.clear();
    visited.clear();

    // Graphs emptied by that go (unless one is all there is); the rest merge into the first.
    let mut i = 0;
    while i < connected.len() {
        let empty = rw.graph(connected[i]).is_none_or(|g| g.is_empty());
        if empty && connected.len() != 1 {
            rw.remove_graph_and_group(connected[i]);
            connected.remove(i);
        } else {
            i += 1;
        }
    }
    let graph = if connected.len() > 1 {
        let target = connected[0];
        for other in &connected[1..] {
            rw.transfer_all(*other, target);
            rw.remove_graph_and_group(*other);
        }
        target
    } else if let Some(g) = connected.first() {
        *g
    } else {
        let g = rw.new_graph();
        let id = g.id;
        rw.put_graph_with_default_group(g);
        id
    };

    // The first place along the track (curves left out) that is a node.
    let mut frontier = initial(true);
    let mut start: Option<Discovered> = None;
    let mut steps = EMERGENCY_EXIT;
    while steps > 0 {
        let Some(entry) = frontier.pop_front() else { break };
        steps -= 1;
        let mut ends = tracks::walk(world, &entry.current.loc, false);
        let first = entry.prev.is_none();
        if let Some(prev) = &entry.prev {
            remove_first(&mut ends, prev);
        }
        if is_node(&entry.current, &ends, first) {
            start = Some(entry.current);
            break;
        }
        continue_search(&mut frontier, &mut visited, &entry, ends);
    }
    // Create would fail here (no node anywhere); the graph stays as it is.
    let start = start?;

    // From there, nodes and edges until known nodes are met.
    rw.create_node_if_absent(graph, &start);
    let mut frontier = VecDeque::from([Entry {
        prev: None,
        current: start.clone(),
        parent: Some(start.clone()),
        start: true,
    }]);
    let mut steps = EMERGENCY_EXIT;
    // `addedNodes`: told to the signals afterwards (`notifySignalsOfNewNode`).
    let mut added: Vec<super::location::NodeLoc> = Vec::new();
    while steps > 0 {
        let Some(entry) = frontier.pop_front() else { break };
        steps -= 1;
        let mut parent = entry.parent.clone();
        let mut ends = tracks::walk(world, &entry.current.loc, false);
        let first = entry.prev.is_none();
        if let Some(prev) = &entry.prev {
            remove_first(&mut ends, prev);
        }
        if is_node(&entry.current, &ends, first) && !entry.start {
            let is_new = rw.create_node_if_absent(graph, &entry.current);
            if let Some(p) = &parent {
                rw.connect_nodes(graph, p, &entry.current, entry.current.turn.as_ref());
            }
            if !added.contains(&entry.current.loc) {
                added.push(entry.current.loc.clone());
            }
            parent = Some(entry.current.clone());
            if !is_new {
                continue;
            }
        }
        for loc in ends {
            frontier.push_back(Entry { prev: Some(entry.current.clone()), current: loc, parent: parent.clone(), start: false });
        }
    }
    for loc in &added {
        crate::trains::signal::propagate::notify_signals_of_new_node(rw, graph, loc);
    }
    Some(graph)
}

/// The nodes at the ends of a removed track block: the ends of its old `shape` (at any tilt)
/// and both ends of every curve that started at it. `curves` are its block entity's curves when
/// the caller still had them; otherwise the graph's curved edges starting there are used.
pub fn removed_ends(
    rw: &Railways,
    world: &dyn TrackWorld,
    dim: &Arc<str>,
    pos: [i32; 3],
    old: &tracks::TrackBlock,
) -> Vec<NodeLoc> {
    let mut straight = old.clone();
    straight.has_be = false;
    let ends = tracks::connected(world, dim, pos, &straight, true, None);
    let mut out: Vec<NodeLoc> = Vec::new();
    let mut push = |l: &NodeLoc| {
        if !out.contains(l) {
            out.push(l.clone());
        }
    };
    for e in &ends {
        push(&e.loc);
    }
    for g in &rw.graphs {
        for loc in g.nodes.keys() {
            if ends.iter().any(|e| e.loc.same_cell(loc)) {
                push(loc);
            }
        }
        for edge in g.all_edges() {
            if edge.turn.as_ref().is_some_and(|t| t.be_positions[0] == pos && &edge.node1.dim == dim) {
                push(&edge.node1);
                push(&edge.node2);
            }
        }
    }
    for bc in &old.curves {
        for (i, s) in bc.starts.iter().enumerate() {
            let mut l = NodeLoc::new(*s, dim);
            l.yo = bc.smoothing.map_or(0, |sm| sm[i]);
            push(&l);
        }
    }
    out
}

/// `onRailRemoved`: the track block at `pos` (whose ends were `ends`) is gone or changed.
pub fn on_rail_removed(rw: &mut Railways, world: &dyn TrackWorld, dim: &Arc<str>, pos: [i32; 3], ends: &[NodeLoc]) {
    for loc in ends {
        for g in rw.graphs_at(loc) {
            if rw.remove_node(g, loc, true) && rw.graph(g).is_some_and(|g| g.is_empty()) {
                rw.remove_graph_and_group(g);
            }
        }
    }
    let mut positions: Vec<[i32; 3]> = Vec::new();
    for loc in ends {
        for p in loc.all_adjacent() {
            if !positions.contains(&p) {
                positions.push(p);
            }
        }
    }
    let mut to_update: Vec<u128> = Vec::new();
    for p in positions {
        if p == pos {
            continue;
        }
        if let Some(g) = on_rail_added(rw, world, dim, p)
            && !to_update.contains(&g)
        {
            to_update.push(g);
        }
    }
    for g in to_update {
        rw.update_split_graph(g);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trains::graph::location::{dim, OVERWORLD};
    use crate::trains::graph::tracks::tests::MapWorld;
    use crate::trains::track::shape::Shape;

    fn add_all(rw: &mut Railways, w: &MapWorld) {
        let d = dim(OVERWORLD);
        let mut keys: Vec<[i32; 3]> = w.blocks.keys().copied().collect();
        keys.sort();
        for p in keys {
            on_rail_added(rw, w, &d, p);
        }
    }

    fn counts(rw: &Railways) -> (usize, usize, usize) {
        let nodes = rw.graphs.iter().map(|g| g.nodes.len()).sum();
        let edges = rw.graphs.iter().map(|g| g.all_edges().count()).sum::<usize>() / 2;
        (rw.graphs.len(), nodes, edges)
    }

    #[test]
    fn a_short_row_is_one_edge() {
        let mut w = MapWorld::default();
        w.row_x([0, 64, 0], 5);
        let mut rw = Railways::default();
        add_all(&mut rw, &w);
        assert_eq!(counts(&rw), (1, 2, 1));
        assert_eq!(rw.groups.len(), 1);
    }

    #[test]
    fn a_long_row_gets_a_node_every_16_blocks() {
        let mut w = MapWorld::default();
        // From x = 1 to x = 40: ends at x = 1 and 41, grid nodes at 16 and 32.
        w.row_x([1, 64, 0], 40);
        let mut rw = Railways::default();
        add_all(&mut rw, &w);
        let g = &rw.graphs[0];
        let mut xs: Vec<f64> = g.nodes.keys().map(|l| l.location()[0]).collect();
        xs.sort_by(f64::total_cmp);
        assert_eq!(xs, vec![1.0, 16.0, 32.0, 41.0]);
        assert_eq!(counts(&rw), (1, 4, 3));
    }

    #[test]
    fn two_rows_merge_and_split_again() {
        let mut w = MapWorld::default();
        w.row_x([0, 64, 0], 3);
        w.row_x([4, 64, 0], 3);
        let mut rw = Railways::default();
        add_all(&mut rw, &w);
        assert_eq!(counts(&rw).0, 2);
        // The gap filled: one graph.
        let d = dim(OVERWORLD);
        w.put([3, 64, 0], Shape::Xo);
        on_rail_added(&mut rw, &w, &d, [3, 64, 0]);
        assert_eq!(counts(&rw), (1, 2, 1));
        assert_eq!(rw.groups.len(), 1);
        // And removed again: two.
        let old = w.blocks.remove(&[3, 64, 0]).unwrap();
        let ends = removed_ends(&rw, &w, &d, [3, 64, 0], &old);
        on_rail_removed(&mut rw, &w, &d, [3, 64, 0], &ends);
        assert_eq!(counts(&rw), (2, 4, 2));
        assert_eq!(rw.groups.len(), 2);
    }

    #[test]
    fn a_crossing_is_a_junction() {
        let mut w = MapWorld::default();
        w.row_x([0, 64, 2], 5);
        for z in 0..5 {
            if z != 2 {
                w.put([2, 64, z], Shape::Zo);
            }
        }
        w.put([2, 64, 2], Shape::CrO);
        let mut rw = Railways::default();
        add_all(&mut rw, &w);
        // Four dead ends and the centre, four edges.
        assert_eq!(counts(&rw), (1, 5, 4));
    }

    #[test]
    fn saved_and_read_back() {
        let mut w = MapWorld::default();
        w.row_x([0, 64, 0], 20);
        let mut rw = Railways::default();
        add_all(&mut rw, &w);
        let nbt = crate::saved::SavedData::save(&rw);
        let back: Railways = crate::saved::SavedData::load(&nbt);
        assert_eq!(counts(&back), counts(&rw));
        assert_eq!(back.graphs[0].id, rw.graphs[0].id);
        assert_eq!(back.groups.len(), 1);
    }

    /// The quarter turn of `scenarios/t2.json` (`t2_curve`): straight rows into both ends of a
    /// radius 7.5 curve from (0,0,0) east to (8,0,8).
    fn curve_world() -> MapWorld {
        use crate::trains::track::shape::Bezier;
        let mut w = MapWorld::default();
        for x in -3..=0 {
            w.put([x, 0, 0], Shape::Xo);
        }
        for z in 8..=11 {
            w.put([8, 0, z], Shape::Zo);
        }
        let b = Bezier {
            be_positions: [[0, 0, 0], [8, 0, 8]],
            starts: [[1.0, 0.0, 0.5], [8.5, 0.0, 8.0]],
            axes: [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0]],
            normals: [[0.0, 1.0, 0.0], [0.0, 1.0, 0.0]],
            smoothing: None,
            primary: true,
            girder: false,
            material: "create:andesite".into(),
        };
        let a = w.blocks.get_mut(&[0, 0, 0]).unwrap();
        a.has_be = true;
        a.curves = vec![Arc::new(b.clone())];
        let e = w.blocks.get_mut(&[8, 0, 8]).unwrap();
        e.has_be = true;
        e.curves = vec![Arc::new(b.secondary())];
        w
    }

    fn node_counts(rw: &Railways) -> Vec<usize> {
        let mut v: Vec<usize> = rw.graphs.iter().map(|g| g.nodes.len()).collect();
        v.sort();
        v
    }

    #[test]
    fn a_curve_joins_its_rows_and_goes_with_its_end() {
        let mut w = curve_world();
        let d = dim(OVERWORLD);
        let mut rw = Railways::default();
        add_all(&mut rw, &w);
        // Create: one graph; the rows' far ends, the curve's two ends and x = 0 on the 16 grid.
        assert_eq!(node_counts(&rw), vec![5]);
        // The curve's end at (8,0,8) broken: the block goes, then (as T1 does a tick later) the
        // other end lets go of the curve and loses `turn`.
        let old_b = w.blocks.remove(&[8, 0, 8]).unwrap();
        let mut old_a = w.blocks[&[0, 0, 0]].clone();
        let a = w.blocks.get_mut(&[0, 0, 0]).unwrap();
        a.has_be = false;
        a.curves.clear();
        for (pos, old) in [([8, 0, 8], &mut old_b.clone()), ([0, 0, 0], &mut old_a)] {
            old.has_be = false;
            old.curves.clear();
            let ends = removed_ends(&rw, &w, &d, pos, old);
            on_rail_removed(&mut rw, &w, &d, pos, &ends);
        }
        on_rail_added(&mut rw, &w, &d, [0, 0, 0]);
        // Create (the oracle's `t2_curve_removed`): x = -3, 0, 1 on one row; z = 9, 12 on the other.
        assert_eq!(node_counts(&rw), vec![2, 3]);
    }
}
