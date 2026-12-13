//! `GlobalRailwayManager` and `RailwaySavedData`: every graph of the world and the signal
//! groups, saved in the world's `horizon-mod-data/create/railways.dat` in the layout of
//! Create's `create_tracks` (`RailGraphs`, `SignalBlocks`, `DimensionPalette`). Trains are kept
//! by their own package.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use mod_api::{Compound, Tag};

use super::location::{Discovered, NodeLoc, Palette};
use super::model::{Edge, EdgePoint, Graph, Intersection, Node, PointType, uuid_of, uuid_tag};
use crate::saved::SavedData;
use crate::trains::track::shape::Bezier;

/// What an edge point leaves for its block when the graph drops it (`invalidateAt`): the
/// block's targeting behaviour re-creates the point from it (`Migrate`).
#[derive(Clone, Debug)]
pub struct Migration {
    pub dim: Arc<str>,
    pub pos: [i32; 3],
    pub data: Compound,
}

#[derive(Default)]
pub struct Railways {
    /// `trackNetworks`, in the order they were made.
    pub graphs: Vec<Graph>,
    /// `signalEdgeGroups` as their saved compounds (`SignalEdgeGroup.write`), by id. The signal
    /// package reads and extends them; the graph code only makes and drops each graph's
    /// fallback group.
    pub groups: BTreeMap<u128, Compound>,
    /// Points dropped with a node, waiting for their blocks to take them back.
    pub migrations: Vec<Migration>,
    next_node: i32,
    next_graph: i32,
    rng: u64,
    /// Bumped on every change (for caches of other packages).
    pub version: u64,
}

impl SavedData for Railways {
    const FILE: &'static str = "railways.dat";

    fn load(nbt: &Compound) -> Self {
        let mut r = Railways::default();
        let palette = Palette::read(nbt);
        if let Some(Tag::List(l)) = nbt.get(&"RailGraphs".into()) {
            for t in l {
                let Tag::Compound(c) = t else { continue };
                let mut next = || r.next_node_id();
                if let Some(mut g) = Graph::read(c, &palette, &mut next) {
                    g.net_id = r.next_graph_id();
                    r.graphs.push(g);
                }
            }
        }
        if let Some(Tag::List(l)) = nbt.get(&"SignalBlocks".into()) {
            for t in l {
                if let Tag::Compound(c) = t
                    && let Some(id) = c.get(&"Id".into()).and_then(uuid_of)
                {
                    r.groups.insert(id, c.clone());
                }
            }
        }
        if let Some(Tag::List(l)) = nbt.get(&"Migrations".into()) {
            for t in l {
                let Tag::Compound(c) = t else { continue };
                let (Some(Tag::String(d)), Some(pos), Some(Tag::Compound(data))) = (
                    c.get(&"Dimension".into()),
                    c.get(&"Pos".into()).and_then(super::location::read_block_pos),
                    c.get(&"Data".into()),
                ) else {
                    continue;
                };
                r.migrations.push(Migration {
                    dim: super::location::dim(&d.to_string_lossy()),
                    pos,
                    data: data.clone(),
                });
            }
        }
        r.rng = r.graphs.iter().fold(0x9E37_79B9_7F4A_7C15, |a, g| a ^ (g.id as u64));
        r
    }

    fn save(&self) -> Compound {
        let mut palette = Palette::default();
        let mut nbt = Compound::new();
        let graphs = self.graphs.iter().map(|g| Tag::Compound(g.write(&mut palette))).collect();
        nbt.insert("RailGraphs".into(), Tag::List(graphs));
        let groups = self
            .groups
            .iter()
            .filter(|(id, g)| !is_fallback(g) || self.graph(**id).is_some())
            .map(|(_, g)| Tag::Compound(g.clone()))
            .collect();
        nbt.insert("SignalBlocks".into(), Tag::List(groups));
        if !self.migrations.is_empty() {
            let list = self
                .migrations
                .iter()
                .map(|m| {
                    Tag::compound([
                        ("Dimension", Tag::String((*m.dim).into())),
                        ("Pos", super::location::block_pos_tag(m.pos)),
                        ("Data", Tag::Compound(m.data.clone())),
                    ])
                })
                .collect();
            nbt.insert("Migrations".into(), Tag::List(list));
        }
        palette.write(&mut nbt);
        nbt
    }
}

fn is_fallback(group: &Compound) -> bool {
    matches!(group.get(&"Fallback".into()), Some(Tag::Byte(b)) if *b != 0)
}

/// `new SignalEdgeGroup(id).asFallback().write()`.
pub fn fallback_group(id: u128) -> Compound {
    let mut c = Compound::new();
    c.insert("Id".into(), uuid_tag(id));
    c.insert("Color".into(), Tag::String("YELLOW".into()));
    c.insert("Connected".into(), Tag::List(Vec::new()));
    c.insert("Fallback".into(), Tag::Byte(1));
    c
}

impl Railways {
    pub fn next_node_id(&mut self) -> i32 {
        self.next_node += 1;
        self.next_node
    }

    pub fn next_graph_id(&mut self) -> i32 {
        self.next_graph += 1;
        self.next_graph
    }

    /// `UUID.randomUUID()`.
    pub fn random_uuid(&mut self) -> u128 {
        let mut next = || {
            self.rng = self.rng.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = self.rng;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        };
        let u = (u128::from(next()) << 64) | u128::from(next());
        // Version 4, IETF variant.
        (u & !(0xF << 76) | (0x4 << 76)) & !(0x3 << 62) | (0x2 << 62)
    }

    /// Mixes something unpredictable into the id generator (the game time of the first use).
    pub fn seed(&mut self, salt: u64) {
        self.rng ^= salt.rotate_left(17);
    }

    pub fn graph(&self, id: u128) -> Option<&Graph> {
        self.graphs.iter().find(|g| g.id == id)
    }

    pub fn graph_mut(&mut self, id: u128) -> Option<&mut Graph> {
        self.graphs.iter_mut().find(|g| g.id == id)
    }

    fn index(&self, id: u128) -> Option<usize> {
        self.graphs.iter().position(|g| g.id == id)
    }

    /// `getGraph(level, vertex)`.
    pub fn graph_at(&self, loc: &NodeLoc) -> Option<&Graph> {
        self.graphs.iter().find(|g| g.has(loc))
    }

    /// `getGraphs(level, vertex)`.
    pub fn graphs_at(&self, loc: &NodeLoc) -> Vec<u128> {
        self.graphs.iter().filter(|g| g.has(loc)).map(|g| g.id).collect()
    }

    /// `putGraphWithDefaultGroup`.
    pub fn put_graph_with_default_group(&mut self, graph: Graph) {
        self.groups.insert(graph.id, fallback_group(graph.id));
        self.put_graph(graph);
    }

    pub fn put_graph(&mut self, graph: Graph) {
        if let Some(i) = self.index(graph.id) {
            self.graphs[i] = graph;
        } else {
            self.graphs.push(graph);
        }
        self.version += 1;
    }

    /// `removeGraphAndGroup`.
    pub fn remove_graph_and_group(&mut self, id: u128) -> Option<Graph> {
        self.groups.remove(&id);
        let i = self.index(id)?;
        self.version += 1;
        Some(self.graphs.remove(i))
    }

    /// A new graph with a fresh id.
    pub fn new_graph(&mut self) -> Graph {
        let id = self.random_uuid();
        let net = self.next_graph_id();
        Graph::new(id, net)
    }

    /// `createNodeIfAbsent`.
    pub fn create_node_if_absent(&mut self, graph: u128, at: &Discovered) -> bool {
        let net_id = self.next_node_id();
        let Some(g) = self.graph_mut(graph) else { return false };
        if g.nodes.contains_key(&at.loc) {
            return false;
        }
        g.nodes.insert(at.loc.clone(), Node { net_id, normal: at.normal });
        self.version += 1;
        true
    }

    /// `removeNode(level, location)`: drops the node, its edges and the points on them. With
    /// `in_level` the points tell their blocks (`invalidate`) and the crossings of other edges
    /// with them go.
    pub fn remove_node(&mut self, graph: u128, loc: &NodeLoc, in_level: bool) -> bool {
        let Some(gi) = self.index(graph) else { return false };
        if self.graphs[gi].nodes.remove(loc).is_none() {
            return false;
        }
        self.version += 1;
        super::occupancy::node_removed(graph, loc);
        let Some(connections) = self.graphs[gi].edges.remove(loc) else {
            return true;
        };
        let mut crossings: Vec<(Intersection, NodeLoc)> = Vec::new();
        for (other, edge) in &connections {
            for id in &edge.data.points {
                if let Some(point) = self.graphs[gi].points.remove(id)
                    && in_level
                {
                    self.invalidate(&point);
                }
            }
            if in_level {
                crossings.extend(edge.data.intersections.iter().map(|i| (i.clone(), other.clone())));
            }
        }
        for other in connections.keys() {
            if let Some(m) = self.graphs[gi].edges.get_mut(other) {
                m.remove(loc);
            }
        }
        for (crossing, other) in crossings {
            let Some(g) = self.graphs.iter_mut().find(|g| g.has(&crossing.target[0])) else { continue };
            remove_intersection(g, &crossing, loc, &other);
        }
        true
    }

    /// `TrackEdgePoint.invalidate(level)`: the point's blocks keep what it wrote, and a signal's
    /// groups go.
    pub fn invalidate(&mut self, point: &EdgePoint) {
        let dim = point
            .block
            .as_ref()
            .map(|(d, _)| Arc::clone(d))
            .or_else(|| point.edge.first().map(|l| Arc::clone(&l.dim)));
        let Some(dim) = dim else { return };
        let mut palette = Palette::default();
        let mut data = point.write(&mut palette);
        palette.write(&mut data);
        for pos in point.blocks() {
            self.migrations.retain(|m| !(m.dim == dim && m.pos == pos));
            self.migrations.push(Migration { dim: Arc::clone(&dim), pos, data: data.clone() });
        }
        if point.kind == PointType::Signal {
            for key in ["Group1", "Group2"] {
                if let Some(g) = point.extra.get(&key.into()).and_then(uuid_of) {
                    self.groups.remove(&g);
                }
            }
        }
    }

    /// The migration data left for the block at `pos`, taken.
    pub fn take_migration(&mut self, dim: &str, pos: [i32; 3]) -> Option<Compound> {
        let i = self.migrations.iter().position(|m| &*m.dim == dim && m.pos == pos)?;
        Some(self.migrations.remove(i).data)
    }

    /// `connectNodes(reader, location, location2, turn)`, crossings with every other edge
    /// included.
    pub fn connect_nodes(&mut self, graph: u128, a: &Discovered, b: &Discovered, turn: Option<&Arc<Bezier>>) {
        let Some(gi) = self.index(graph) else { return };
        if !self.graphs[gi].has(&a.loc) || !self.graphs[gi].has(&b.loc) {
            return;
        }
        let material = turn.map_or_else(|| Arc::clone(&b.material_a), |t| Arc::from(t.material.as_str()));
        let mut edge = Edge::new(a.loc.clone(), b.loc.clone(), turn.cloned(), Arc::clone(&material));
        let mut edge2 = Edge::new(b.loc.clone(), a.loc.clone(), turn.map(|t| Arc::new(t.secondary())), material);
        let bezier = turn.is_some();
        // Crossings: read every other edge first, then record them on both sides.
        let mut found: Vec<(usize, NodeLoc, NodeLoc, Vec<[f64; 2]>)> = Vec::new();
        for (oi, g) in self.graphs.iter().enumerate() {
            for (o1, map) in &g.edges {
                for (o2, other) in map {
                    let same_graph = oi == gi;
                    if same_graph && (*o1 == a.loc || *o2 == a.loc || *o1 == b.loc || *o2 == b.loc) {
                        continue;
                    }
                    if other.inter_dimensional || edge.inter_dimensional || a.loc.dim != o1.dim {
                        continue;
                    }
                    if !(bezier || other.is_turn()) {
                        continue;
                    }
                    if other.turn.as_ref().is_some_and(|t| t.primary) {
                        continue;
                    }
                    let hits = edge.intersections(other);
                    if !hits.is_empty() {
                        found.push((oi, o1.clone(), o2.clone(), hits));
                    }
                }
            }
        }
        for (oi, o1, o2, hits) in found {
            let id = self.random_uuid();
            let length = edge.length();
            for [s, t] in hits {
                add_intersection(&mut edge, id, s, &o1, &o2, t);
                add_intersection(&mut edge2, id, length - s, &o1, &o2, t);
                let og = &mut self.graphs[oi];
                let mut deferred = Vec::new();
                if let Some(other) = og.edge_mut(&o1, &o2) {
                    let olen = other.length();
                    if add_intersection(other, id, t, &a.loc, &b.loc, s) {
                        deferred.push([o1.clone(), o2.clone()]);
                    }
                    if let Some(other2) = og.edge_mut(&o2, &o1)
                        && add_intersection(other2, id, olen - t, &a.loc, &b.loc, s)
                    {
                        deferred.push([o2.clone(), o1.clone()]);
                    }
                }
                og.deferred.extend(deferred);
            }
        }
        let g = &mut self.graphs[gi];
        if !edge.data.intersections.is_empty() {
            g.deferred.push([a.loc.clone(), b.loc.clone()]);
            g.deferred.push([b.loc.clone(), a.loc.clone()]);
        }
        g.put_connection(&a.loc, &b.loc, edge);
        g.put_connection(&b.loc, &a.loc, edge2);
        self.version += 1;
    }

    /// `transferAll(toOther)`: every node, edge and point of `from` moves to `to`.
    pub fn transfer_all(&mut self, from: u128, to: u128) {
        let (Some(fi), Some(ti)) = (self.index(from), self.index(to)) else { return };
        if fi == ti {
            return;
        }
        let nodes = std::mem::take(&mut self.graphs[fi].nodes);
        let edges = std::mem::take(&mut self.graphs[fi].edges);
        let points = std::mem::take(&mut self.graphs[fi].points);
        let target = &mut self.graphs[ti];
        for (loc, node) in nodes {
            target.nodes.entry(loc).or_insert(node);
        }
        for (n1, map) in edges {
            for (n2, edge) in map {
                if target.has(&n1) && target.has(&n2) {
                    target.put_connection(&n1, &n2, edge);
                }
            }
        }
        target.points.extend(points);
        super::occupancy::graph_merged(from, to);
        self.version += 1;
    }

    /// `findDisconnectedGraphs` and `updateSplitGraph`: every part of `graph` not joined to its
    /// first node becomes a graph of its own (with its fallback group).
    pub fn update_split_graph(&mut self, graph: u128) {
        let Some(gi) = self.index(graph) else { return };
        let mut vertices: BTreeSet<NodeLoc> = self.graphs[gi].nodes.keys().cloned().collect();
        let mut split: Vec<Graph> = Vec::new();
        let mut first = true;
        while let Some(start) = vertices.iter().next().cloned() {
            vertices.remove(&start);
            let mut part = vec![start.clone()];
            let mut frontier = std::collections::VecDeque::from([start]);
            while let Some(current) = frontier.pop_front() {
                for (to, _) in self.graphs[gi].connections(&current) {
                    if vertices.remove(to) {
                        frontier.push_back(to.clone());
                        part.push(to.clone());
                    }
                }
            }
            if first {
                first = false;
                continue;
            }
            let mut target = self.new_graph();
            let source = &mut self.graphs[gi];
            for loc in part {
                // `transfer(level, node, target)`.
                let Some(node) = source.nodes.remove(&loc) else { continue };
                target.nodes.insert(loc.clone(), node);
                if let Some(conns) = source.edges.remove(&loc) {
                    for edge in conns.values() {
                        for id in &edge.data.points {
                            if let Some(p) = source.points.remove(id) {
                                target.points.insert(*id, p);
                            }
                        }
                    }
                    target.edges.insert(loc, conns);
                }
            }
            super::occupancy::graph_split(graph, &target);
            split.push(target);
        }
        for g in split {
            self.put_graph_with_default_group(g);
        }
    }

    /// `TrackGraph.addPoint`: the point joins `graph` and both directions of its edge.
    pub fn add_point(&mut self, graph: u128, point: EdgePoint) -> bool {
        let Some(g) = self.graph_mut(graph) else { return false };
        let [a, b] = point.edge.clone();
        if g.edge(&a, &b).is_none() || g.edge(&b, &a).is_none() {
            return false;
        }
        let id = point.id;
        g.points.insert(id, point);
        g.add_point_to_edge(&a, &b, id);
        g.add_point_to_edge(&b, &a, id);
        self.version += 1;
        true
    }

    /// `TrackGraph.removePoint`.
    pub fn remove_point(&mut self, graph: u128, id: u128) -> Option<EdgePoint> {
        // `EdgePointManager.onEdgePointRemoved`: `point.onRemoved(graph)` first, while the point
        // is still on its edges (`SignalPropagator.onSignalRemoved`).
        if self.graph(graph)?.points.get(&id)?.kind == PointType::Signal {
            crate::trains::signal::propagate::on_signal_removed(self, graph, id);
        }
        let g = self.graph_mut(graph)?;
        let [a, b] = g.points.get(&id)?.edge.clone();
        g.remove_point_from_edge(&a, &b, id);
        g.remove_point_from_edge(&b, &a, id);
        let p = g.points.remove(&id);
        self.version += 1;
        p
    }

    /// `removeFromAllGraphs`.
    pub fn remove_point_anywhere(&mut self, id: u128) -> Option<EdgePoint> {
        let graph = self.graphs.iter().find(|g| g.points.contains_key(&id))?.id;
        self.remove_point(graph, id)
    }

    /// The point with this id in any graph, and its graph.
    pub fn find_point(&self, id: u128) -> Option<(u128, &EdgePoint)> {
        self.graphs.iter().find_map(|g| g.points.get(&id).map(|p| (g.id, p)))
    }
}

/// `EdgeData.addIntersection`: false when an equal crossing is already there.
fn add_intersection(edge: &mut Edge, id: u128, at: f64, t1: &NodeLoc, t2: &NodeLoc, target_at: f64) -> bool {
    if edge.data.intersections.iter().any(|e| e.is_near(at) && e.targets(t1, t2)) {
        return false;
    }
    edge.data.intersections.push(Intersection {
        id,
        location: at,
        target: [t1.clone(), t2.clone()],
        target_location: target_at,
        group: None,
    });
    true
}

/// `TrackGraph.removeIntersection`: the crossing leaves the edge it was recorded on.
fn remove_intersection(g: &mut Graph, crossing: &Intersection, _n1: &NodeLoc, _n2: &NodeLoc) {
    let [t1, t2] = crossing.target.clone();
    if !(g.has(&t1) && g.has(&t2)) {
        return;
    }
    for (a, b) in [(&t1, &t2), (&t2, &t1)] {
        if let Some(e) = g.edge_mut(a, b) {
            let had = e.data.intersections.len();
            e.data.intersections.retain(|i| i.id != crossing.id);
            if e.data.intersections.len() != had || !e.data.intersections.is_empty() {
                g.deferred.push([a.clone(), b.clone()]);
            }
        }
    }
}
