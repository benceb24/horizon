//! The rail network's data: `TrackGraph`, `TrackNode`, `TrackEdge`, `EdgeData`,
//! `TrackEdgeIntersection`, `TrackEdgePoint` and `GlobalRailwayManager` with
//! `RailwaySavedData` (world data `railways.dat`, Create's `create_tracks` layout).
//!
//! Nodes are keyed by location within a graph and edges by their two node locations (Create
//! keys them by node object, one node per location). An edge exists in both directions; the
//! reverse holds the curve's `secondary()`.

use std::collections::BTreeMap;
use std::sync::Arc;

use mod_api::{Compound, Tag};

use super::location::{NodeLoc, Palette, block_pos_tag, read_block_pos};
use crate::trains::track::mth::{self, V3};
use crate::trains::track::shape::{Bezier, Runtime};

/// `EdgeData.passiveGroup`: an edge without signals belongs to its graph's own group.
pub const PASSIVE_GROUP: u128 = 0;

// ---------------------------------------------------------------------------------------------
// Edge points.

/// `EdgePointType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PointType {
    Signal,
    Station,
    Observer,
}

impl PointType {
    pub const ALL: [PointType; 3] = [PointType::Signal, PointType::Station, PointType::Observer];

    pub fn id(self) -> &'static str {
        match self {
            PointType::Signal => "create:signal",
            PointType::Station => "create:station",
            PointType::Observer => "create:observer",
        }
    }

    pub fn parse(id: &str) -> Option<PointType> {
        PointType::ALL.into_iter().find(|t| t.id() == id)
    }

    /// `canMerge`: two signal blocks facing either way share one boundary.
    pub fn can_merge(self) -> bool {
        self == PointType::Signal
    }

    /// `canCoexistWith(otherType, front)`: a signal next to a signal only; stations and
    /// observers next to nothing.
    pub fn can_coexist_with(self, other: PointType, _front: bool) -> bool {
        self == PointType::Signal && other == PointType::Signal
    }

    /// `SingleBlockEntityEdgePoint`: the point belongs to one block.
    pub fn single_block(self) -> bool {
        self != PointType::Signal
    }
}

/// A `TrackEdgePoint`: a station, signal or observer at a distance along an edge. `extra` holds
/// the fields of the point's own kind (a station's name, a signal's groups and blocks), written
/// with it.
#[derive(Clone, Debug)]
pub struct EdgePoint {
    pub id: u128,
    pub kind: PointType,
    /// `edgeLocation`: the edge it was placed on, and `position`, its distance from the first.
    pub edge: [NodeLoc; 2],
    pub position: f64,
    /// `SingleBlockEntityEdgePoint.blockEntityPos` and its dimension.
    pub block: Option<(Arc<str>, [i32; 3])>,
    pub extra: Compound,
}

const POINT_KEYS: [&str; 5] = ["Id", "Position", "Edge", "BlockEntityPos", "BlockEntityDimension"];

impl EdgePoint {
    pub fn new(id: u128, kind: PointType) -> EdgePoint {
        let none = NodeLoc::new([0.0; 3], &super::location::dim(super::location::OVERWORLD));
        EdgePoint {
            id,
            kind,
            edge: [none.clone(), none],
            position: 0.0,
            block: None,
            extra: Self::fresh_extra(kind),
        }
    }

    /// The fields a new point of `kind` starts with: a `SignalBoundary` updates both sides on its
    /// first tick, as an entry signal, in the invalid state.
    fn fresh_extra(kind: PointType) -> Compound {
        let mut c = Compound::new();
        if kind == PointType::Signal {
            for i in 1..=2 {
                c.insert(format!("Update{i}").as_str().into(), Tag::Byte(1));
                c.insert(format!("Type{i}").as_str().into(), Tag::String("ENTRY_SIGNAL".into()));
                c.insert(format!("State{i}").as_str().into(), Tag::String("INVALID".into()));
            }
        }
        c
    }

    /// `isPrimary(node1)`: the edge's second node is `node1`.
    pub fn is_primary(&self, node1: &NodeLoc) -> bool {
        self.edge[1] == *node1
    }

    /// `getLocationOn(edge)`: its distance from `from` along the edge `from → to`.
    pub fn location_on(&self, from: &NodeLoc, length: f64) -> f64 {
        if self.is_primary(from) { length - self.position } else { self.position }
    }

    /// `blockEntityAdded`.
    /// `blockEntityAdded`. For a signal: the block's `type` state (the side's type when it's the
    /// side's first block) and its reported power.
    pub fn block_added(&mut self, dim: &Arc<str>, pos: [i32; 3], front: bool, signal_type: Option<&str>, power: bool) {
        if self.kind.single_block() {
            self.block = Some((Arc::clone(dim), pos));
            return;
        }
        // `SignalBoundary.blockEntitiesOnSide.put(pos, powered)`.
        let key = if front { "Tiles1" } else { "Tiles2" };
        let mut list = match self.extra.get(&key.into()) {
            Some(Tag::List(l)) => l.clone(),
            _ => Vec::new(),
        };
        if list.is_empty()
            && let Some(t) = signal_type
        {
            let ty = if t == "cross_signal" { "CROSS_SIGNAL" } else { "ENTRY_SIGNAL" };
            self.extra.insert((if front { "Type1" } else { "Type2" }).into(), Tag::String(ty.into()));
        }
        list.retain(|t| t.get("Pos").and_then(read_block_pos) != Some(pos));
        list.push(Tag::compound([("Pos", block_pos_tag(pos)), ("Power", Tag::Byte(i8::from(power)))]));
        self.extra.insert(key.into(), Tag::List(list));
    }

    /// `blockEntityRemoved`: true when the point should leave its graph.
    pub fn block_removed(&mut self, pos: [i32; 3]) -> bool {
        if self.kind.single_block() {
            return true;
        }
        let mut empty = true;
        for key in ["Tiles1", "Tiles2"] {
            if let Some(Tag::List(l)) = self.extra.get_mut(&key.into()) {
                l.retain(|t| t.get("Pos").and_then(read_block_pos) != Some(pos));
                empty &= l.is_empty();
                if l.is_empty() {
                    self.extra.remove(&key.into());
                }
            }
        }
        empty
    }

    /// The blocks the point belongs to (`invalidate` tells each).
    pub fn blocks(&self) -> Vec<[i32; 3]> {
        if let Some((_, p)) = &self.block {
            return vec![*p];
        }
        let mut out = Vec::new();
        for key in ["Tiles1", "Tiles2"] {
            if let Some(Tag::List(l)) = self.extra.get(&key.into()) {
                out.extend(l.iter().filter_map(|t| t.get("Pos").and_then(read_block_pos)));
            }
        }
        out
    }

    /// `canNavigateVia(side)`: a signal lets trains through only from a side with a signal
    /// block.
    pub fn can_navigate_via(&self, side: &NodeLoc) -> bool {
        if self.kind != PointType::Signal {
            return true;
        }
        let key = if self.is_primary(side) { "Tiles1" } else { "Tiles2" };
        matches!(self.extra.get(&key.into()), Some(Tag::List(l)) if !l.is_empty())
    }

    pub fn write(&self, palette: &mut Palette) -> Compound {
        let mut c = self.extra.clone();
        c.insert("Id".into(), uuid_tag(self.id));
        c.insert("Position".into(), Tag::Double(self.position.to_bits()));
        c.insert(
            "Edge".into(),
            Tag::List(self.edge.iter().map(|l| Tag::Compound(l.write(palette))).collect()),
        );
        if let Some((d, p)) = &self.block {
            c.insert("BlockEntityPos".into(), block_pos_tag(*p));
            c.insert("BlockEntityDimension".into(), Tag::Int(palette.encode(d)));
        }
        c
    }

    /// `read(nbt, migration = false)`.
    pub fn read(kind: PointType, c: &Compound, palette: &Palette) -> Option<EdgePoint> {
        let id = uuid_of(c.get(&"Id".into())?)?;
        let edge = match c.get(&"Edge".into()) {
            Some(Tag::List(l)) if l.len() >= 2 => {
                let r = |t: &Tag| match t {
                    Tag::Compound(c) => Some(NodeLoc::read(c, palette)),
                    _ => None,
                };
                [r(&l[0])?, r(&l[1])?]
            }
            _ => return None,
        };
        let block = if kind.single_block() {
            let pos = c.get(&"BlockEntityPos".into()).and_then(read_block_pos).unwrap_or([0; 3]);
            let d = match c.get(&"BlockEntityDimension".into()) {
                Some(Tag::Int(i)) => *i,
                _ => -1,
            };
            Some((palette.decode(d), pos))
        } else {
            None
        };
        let mut extra = c.clone();
        for k in POINT_KEYS {
            extra.remove(&k.into());
        }
        Some(EdgePoint { id, kind, edge, position: double(c, "Position"), block, extra })
    }

    /// `read(nbt, migration = true)`: a point re-created from what an earlier one wrote keeps
    /// its own kind's fields only.
    pub fn migrate_from(&mut self, c: &Compound) {
        // `SignalBoundary.read` reads nothing of its own when migrating: a fresh boundary.
        if self.kind == PointType::Signal {
            self.extra = Self::fresh_extra(self.kind);
            return;
        }
        let mut extra = c.clone();
        for k in POINT_KEYS.iter().copied().chain(["DimensionPalette"]) {
            extra.remove(&k.into());
        }
        self.extra = extra;
    }
}

// ---------------------------------------------------------------------------------------------
// Edges.

/// `TrackEdgeIntersection`: where an edge crosses another (signal groups join there).
#[derive(Clone, Debug)]
pub struct Intersection {
    pub id: u128,
    pub location: f64,
    pub target: [NodeLoc; 2],
    pub target_location: f64,
    pub group: Option<u128>,
}

impl Intersection {
    pub fn is_near(&self, location: f64) -> bool {
        (location - self.location).abs() < 0.03125
    }

    pub fn targets(&self, a: &NodeLoc, b: &NodeLoc) -> bool {
        (*a == self.target[0] && *b == self.target[1]) || (*a == self.target[1] && *b == self.target[0])
    }

    fn write(&self, palette: &mut Palette) -> Compound {
        let mut c = Compound::new();
        c.insert("Id".into(), uuid_tag(self.id));
        if let Some(g) = self.group {
            c.insert("GroupId".into(), uuid_tag(g));
        }
        c.insert("Location".into(), Tag::Double(self.location.to_bits()));
        c.insert("TargetLocation".into(), Tag::Double(self.target_location.to_bits()));
        c.insert(
            "TargetEdge".into(),
            Tag::List(self.target.iter().map(|l| Tag::Compound(l.write(palette))).collect()),
        );
        c
    }

    fn read(c: &Compound, palette: &Palette) -> Option<Intersection> {
        let target = match c.get(&"TargetEdge".into()) {
            Some(Tag::List(l)) if l.len() >= 2 => {
                let r = |t: &Tag| match t {
                    Tag::Compound(c) => Some(NodeLoc::read(c, palette)),
                    _ => None,
                };
                [r(&l[0])?, r(&l[1])?]
            }
            _ => return None,
        };
        Some(Intersection {
            id: c.get(&"Id".into()).and_then(uuid_of).unwrap_or(0),
            location: double(c, "Location"),
            target,
            target_location: double(c, "TargetLocation"),
            group: c.get(&"GroupId".into()).and_then(uuid_of),
        })
    }
}

/// `EdgeData`.
#[derive(Clone, Debug)]
pub struct EdgeData {
    /// `singleSignalGroup`: `Some(PASSIVE_GROUP)` with no signals, `None` when signals split the
    /// edge (`hasSignalBoundaries`), else the one group the whole edge is in.
    pub single_group: Option<u128>,
    /// The points on the edge, nearest the edge's first node first (ids in the graph's points).
    pub points: Vec<u128>,
    pub intersections: Vec<Intersection>,
}

impl Default for EdgeData {
    fn default() -> Self {
        EdgeData { single_group: Some(PASSIVE_GROUP), points: Vec::new(), intersections: Vec::new() }
    }
}

impl EdgeData {
    pub fn has_signal_boundaries(&self) -> bool {
        self.single_group.is_none()
    }

    /// `getEffectiveEdgeGroupId`.
    pub fn effective_group(&self, graph: u128) -> Option<u128> {
        self.single_group.map(|g| if g == PASSIVE_GROUP { graph } else { g })
    }
}

/// `TrackEdge`: from one node to another, straight or along a curve.
#[derive(Clone, Debug)]
pub struct Edge {
    pub node1: NodeLoc,
    pub node2: NodeLoc,
    pub turn: Option<Arc<Bezier>>,
    runtime: Option<Arc<Runtime>>,
    pub inter_dimensional: bool,
    pub material: Arc<str>,
    pub data: EdgeData,
    length: f64,
}

impl Edge {
    pub fn new(node1: NodeLoc, node2: NodeLoc, turn: Option<Arc<Bezier>>, material: Arc<str>) -> Edge {
        let inter_dimensional = node1.dim != node2.dim;
        let runtime = turn.as_ref().map(|t| Arc::new(t.runtime()));
        let length = if inter_dimensional {
            0.0
        } else if let Some(r) = &runtime {
            r.length
        } else {
            mth::distance(node1.location(), node2.location())
        };
        Edge { node1, node2, turn, runtime, inter_dimensional, material, data: EdgeData::default(), length }
    }

    pub fn is_turn(&self) -> bool {
        self.turn.is_some()
    }

    /// `getLength`.
    pub fn length(&self) -> f64 {
        self.length
    }

    /// `getPosition(null, t)`: t from 0 to 1 (the straight edge's smoothing left out).
    pub fn position(&self, t: f64) -> V3 {
        match (&self.turn, &self.runtime) {
            (Some(b), Some(r)) => {
                mth::bezier(b.starts[0], b.starts[1], r.finish1, r.finish2, t.clamp(0.0, 1.0) as f32)
            }
            _ => mth::lerp(t as f32, self.node1.location(), self.node2.location()),
        }
    }

    /// `getNormal(null, t)`.
    pub fn normal(&self, t: f64, node1_normal: V3) -> V3 {
        match &self.turn {
            Some(b) => b.normal(t.clamp(0.0, 1.0)),
            None => node1_normal,
        }
    }

    /// `getDirection(fromFirst)`.
    pub fn direction(&self, from_first: bool) -> V3 {
        let a = self.position(if from_first { 0.25 } else { 1.0 });
        let b = self.position(if from_first { 0.0 } else { 0.75 });
        mth::normalize(mth::sub(a, b))
    }

    /// `getDirectionAt(distance)`.
    pub fn direction_at(&self, t: f64) -> V3 {
        let length = self.length();
        let step = 0.5 / length;
        let t = t / length;
        let ahead = self.position((t + step).min(1.0));
        let behind = self.position((t - step).max(0.0));
        mth::normalize(mth::sub(ahead, behind))
    }

    /// `canTravelTo(other)`.
    pub fn can_travel_to(&self, other: &Edge) -> bool {
        if self.inter_dimensional || other.inter_dimensional {
            return true;
        }
        mth::dot(self.direction(false), other.direction(true)) > 0.875
    }

    /// `incrementT`.
    pub fn increment_t(&self, t: f64, distance: f64) -> f64 {
        let too_far = distance.abs() > 5.0;
        let length = self.length();
        let distance = distance / if length == 0.0 { 1.0 } else { length };
        match &self.turn {
            Some(b) if !too_far => b.increment_t(t, distance),
            _ => t + distance,
        }
    }

    fn segment_count(&self) -> i32 {
        self.runtime.as_ref().map_or(0, |r| r.segments)
    }

    fn bounds(&self) -> Option<(V3, V3)> {
        self.runtime.as_ref().map(|r| r.bounds)
    }

    /// `getIntersection`: where this edge (`node1 → node2`) crosses `other` (`o1 → o2`), as
    /// distances along each.
    pub fn intersections(&self, other: &Edge) -> Vec<[f64; 2]> {
        let (v1, v2) = (self.node1.location(), self.node2.location());
        let (w1, w2) = (other.node1.location(), other.node2.location());
        if self.inter_dimensional || other.inter_dimensional {
            return Vec::new();
        }
        if !(v1[1] == v2[1] && v1[1] == w1[1] && v1[1] == w2[1]) {
            return Vec::new();
        }
        if !self.is_turn() {
            if !other.is_turn() {
                return intersect_ranged(v1, w1, v2, w2).into_iter().collect();
            }
            return other.intersections(self).into_iter().map(|a| [a[1], a[0]]).collect();
        }
        let bb = self.bounds().unwrap_or((v1, v1));
        let mut out = Vec::new();
        if !other.is_turn() {
            if !box_intersects(bb, (min3(w1, w2), max3(w1, w2))) {
                return out;
            }
            let mut seg1 = v1;
            let mut t = 0.0;
            for _ in 0..self.segment_count() {
                let offset = t;
                t += 0.5;
                let seg2 = self.position(t / self.length());
                if let Some(mut i) = intersect_ranged(seg1, w1, seg2, w2) {
                    i[0] += offset;
                    out.push(i);
                }
                seg1 = seg2;
            }
            return out;
        }
        if !box_intersects(bb, other.bounds().unwrap_or((w1, w1))) {
            return out;
        }
        let mut seg1 = v1;
        let mut t = 0.0;
        for _ in 0..self.segment_count() {
            let t_offset = t;
            t += 0.5;
            let seg2 = self.position(t / self.length());
            let mut oseg1 = w1;
            let mut u = 0.0;
            for _ in 0..other.segment_count() {
                let u_offset = u;
                u += 0.5;
                let oseg2 = other.position(u / other.length());
                if let Some(mut i) = intersect_ranged(seg1, oseg1, seg2, oseg2) {
                    i[0] += t_offset;
                    i[1] += u_offset;
                    out.push(i);
                }
                oseg1 = oseg2;
            }
            seg1 = seg2;
        }
        out
    }

    /// `write(dimensions)`: the curve's fields (absolute), `Signals` and `Material`.
    fn write(&self, _palette: &mut Palette) -> Compound {
        let mut c = match self.turn.as_ref().map(|t| t.write([0; 3])) {
            Some(Tag::Compound(c)) => c,
            _ => Compound::new(),
        };
        let mut s = Compound::new();
        match self.data.single_group {
            Some(PASSIVE_GROUP) => {
                s.insert("PassiveGroup".into(), Tag::Byte(1));
            }
            Some(g) => {
                s.insert("SignalGroup".into(), uuid_tag(g));
            }
            None => {}
        }
        // Points are written by id; their type is looked up when written (see `Graph::write`).
        c.insert("Signals".into(), Tag::Compound(s));
        c.insert("Material".into(), Tag::String((*self.material).into()));
        c
    }
}

fn min3(a: V3, b: V3) -> V3 {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].min(b[2])]
}

fn max3(a: V3, b: V3) -> V3 {
    [a[0].max(b[0]), a[1].max(b[1]), a[2].max(b[2])]
}

/// `AABB.intersects`.
fn box_intersects(a: (V3, V3), b: (V3, V3)) -> bool {
    (0..3).all(|i| a.0[i] < b.1[i] && a.1[i] > b.0[i])
}

/// `VecHelper.intersectRanged(p1, q1, p2, q2, Axis.Y)`: segments `p1 → p2` and `q1 → q2`.
fn intersect_ranged(p1: V3, q1: V3, p2: V3, q2: V3) -> Option<[f64; 2]> {
    let pd = mth::sub(p2, p1);
    let qd = mth::sub(q2, q1);
    let i = mth::intersect_y(p1, q1, mth::normalize(pd), mth::normalize(qd))?;
    if i[0] < 0.0 || i[1] < 0.0 {
        return None;
    }
    if i[0] * i[0] > mth::length_sqr(pd) || i[1] * i[1] > mth::length_sqr(qd) {
        return None;
    }
    Some(i)
}

// ---------------------------------------------------------------------------------------------
// Graphs.

/// `TrackNode`: its network id (`netId`, not saved) and up vector.
#[derive(Clone, Debug)]
pub struct Node {
    pub net_id: i32,
    pub normal: V3,
}

/// `TrackGraph`: one connected network.
#[derive(Clone, Debug)]
pub struct Graph {
    pub id: u128,
    pub color: i32,
    pub net_id: i32,
    pub nodes: BTreeMap<NodeLoc, Node>,
    /// `connectionsByNode`: the edges leaving each node.
    pub edges: BTreeMap<NodeLoc, BTreeMap<NodeLoc, Edge>>,
    /// `edgePoints`, by id.
    pub points: BTreeMap<u128, EdgePoint>,
    /// `deferredIntersectionUpdates`: edges whose crossings the signal code should look at.
    pub deferred: Vec<[NodeLoc; 2]>,
}

impl Graph {
    pub fn new(id: u128, net_id: i32) -> Graph {
        Graph {
            id,
            color: rainbow_color(id),
            net_id,
            nodes: BTreeMap::new(),
            edges: BTreeMap::new(),
            points: BTreeMap::new(),
            deferred: Vec::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub fn has(&self, loc: &NodeLoc) -> bool {
        self.nodes.contains_key(loc)
    }

    pub fn edge(&self, from: &NodeLoc, to: &NodeLoc) -> Option<&Edge> {
        self.edges.get(from)?.get(to)
    }

    pub fn edge_mut(&mut self, from: &NodeLoc, to: &NodeLoc) -> Option<&mut Edge> {
        self.edges.get_mut(from)?.get_mut(to)
    }

    /// `getConnectionsFrom(node)`.
    pub fn connections(&self, from: &NodeLoc) -> impl Iterator<Item = (&NodeLoc, &Edge)> {
        self.edges.get(from).into_iter().flat_map(|m| m.iter())
    }

    /// Every edge once per direction.
    pub fn all_edges(&self) -> impl Iterator<Item = &Edge> {
        self.edges.values().flat_map(|m| m.values())
    }

    pub fn points_of(&self, kind: PointType) -> impl Iterator<Item = &EdgePoint> {
        self.points.values().filter(move |p| p.kind == kind)
    }

    /// `putConnection`: false when an edge with points is already there (it stays).
    pub fn put_connection(&mut self, from: &NodeLoc, to: &NodeLoc, edge: Edge) -> bool {
        let map = self.edges.entry(from.clone()).or_default();
        if map.get(to).is_some_and(|e| !e.data.points.is_empty()) {
            return false;
        }
        map.insert(to.clone(), edge).is_none()
    }

    /// `distanceToLocationSqr`.
    pub fn distance_sqr(&self, dim: &str, at: V3) -> f32 {
        let mut nearest = f32::MAX;
        for loc in self.nodes.keys() {
            if &*loc.dim == dim {
                nearest = nearest.min(mth::distance_sqr(loc.location(), at) as f32);
            }
        }
        nearest
    }

    /// `EdgeData.addPoint` on the edge `from → to`: kept in order of distance from `from`.
    pub fn add_point_to_edge(&mut self, from: &NodeLoc, to: &NodeLoc, id: u128) {
        let Some(point) = self.points.get(&id) else { return };
        let kind = point.kind;
        let Some(edge) = self.edges.get(from).and_then(|m| m.get(to)) else { return };
        let length = edge.length();
        let at = point.location_on(from, length);
        let mut i = 0;
        while i < edge.data.points.len() {
            let other = edge.data.points[i];
            let o = self.points.get(&other).map_or(0.0, |p| p.location_on(from, length));
            if o > at {
                break;
            }
            i += 1;
        }
        let has_intersections = !edge.data.intersections.is_empty();
        let edge = self.edges.get_mut(from).and_then(|m| m.get_mut(to)).unwrap();
        if kind == PointType::Signal && edge.data.single_group.is_some() {
            edge.data.single_group = None;
            if has_intersections {
                self.deferred.push([from.clone(), to.clone()]);
            }
        }
        let edge = self.edges.get_mut(from).and_then(|m| m.get_mut(to)).unwrap();
        edge.data.points.insert(i, id);
    }

    /// `EdgeData.removePoint` on the edge `from → to`.
    pub fn remove_point_from_edge(&mut self, from: &NodeLoc, to: &NodeLoc, id: u128) {
        let kind = self.points.get(&id).map(|p| p.kind);
        let points = &self.points;
        let Some(edge) = self.edges.get_mut(from).and_then(|m| m.get_mut(to)) else { return };
        edge.data.points.retain(|p| *p != id);
        if kind == Some(PointType::Signal) {
            let none_left = !edge
                .data
                .points
                .iter()
                .any(|p| points.get(p).is_some_and(|p| p.kind == PointType::Signal));
            let new = if none_left { Some(PASSIVE_GROUP) } else { None };
            if edge.data.single_group != new {
                edge.data.single_group = new;
                if !edge.data.intersections.is_empty() {
                    self.deferred.push([from.clone(), to.clone()]);
                }
            }
        }
    }

    /// `EdgeData.next(type, minPosition)` on `from → to`.
    pub fn next_point(&self, from: &NodeLoc, to: &NodeLoc, kind: Option<PointType>, min: f64) -> Option<&EdgePoint> {
        let edge = self.edge(from, to)?;
        edge.data
            .points
            .iter()
            .filter_map(|id| self.points.get(id))
            .find(|p| kind.is_none_or(|k| p.kind == k) && p.location_on(from, edge.length()) > min)
    }

    /// `EdgeData.get(type, exactPosition)`.
    pub fn point_at(&self, from: &NodeLoc, to: &NodeLoc, kind: PointType, at: f64) -> Option<&EdgePoint> {
        let length = self.edge(from, to)?.length();
        let p = self.next_point(from, to, Some(kind), at - 0.5)?;
        mth::equal(p.location_on(from, length), at).then_some(p)
    }

    /// `write(registries, dimensions)`.
    pub fn write(&self, palette: &mut Palette) -> Compound {
        let mut tag = Compound::new();
        tag.insert("Id".into(), uuid_tag(self.id));
        tag.insert("Color".into(), Tag::Int(self.color));
        let index: BTreeMap<&NodeLoc, i32> = self.nodes.keys().enumerate().map(|(i, l)| (l, i as i32)).collect();
        let mut nodes = Vec::with_capacity(self.nodes.len());
        for (loc, node) in &self.nodes {
            let mut n = Compound::new();
            n.insert("Location".into(), Tag::Compound(loc.write(palette)));
            n.insert("Normal".into(), vec_list(node.normal));
            let mut connections = Vec::new();
            for (to, edge) in self.connections(loc) {
                let Some(i) = index.get(to) else { continue };
                let mut c = Compound::new();
                c.insert("To".into(), Tag::Int(*i));
                let mut e = edge.write(palette);
                if let Some(Tag::Compound(s)) = e.get_mut(&"Signals".into()) {
                    if !edge.data.points.is_empty() {
                        let pts = edge
                            .data
                            .points
                            .iter()
                            .filter_map(|id| self.points.get(id))
                            .map(|p| {
                                Tag::compound([("Id", uuid_tag(p.id)), ("Type", Tag::String(p.kind.id().into()))])
                            })
                            .collect();
                        s.insert("Points".into(), Tag::List(pts));
                    }
                    if !edge.data.intersections.is_empty() {
                        let list = edge.data.intersections.iter().map(|i| Tag::Compound(i.write(palette))).collect();
                        s.insert("Intersections".into(), Tag::List(list));
                    }
                }
                c.insert("EdgeData".into(), Tag::Compound(e));
                connections.push(Tag::Compound(c));
            }
            if self.edges.contains_key(loc) {
                n.insert("Connections".into(), Tag::List(connections));
            }
            nodes.push(Tag::Compound(n));
        }
        tag.insert("Nodes".into(), Tag::List(nodes));
        let mut points = Compound::new();
        for kind in PointType::ALL {
            let list: Vec<Tag> = self.points_of(kind).map(|p| Tag::Compound(p.write(palette))).collect();
            if !list.is_empty() {
                points.insert(kind.id().into(), Tag::List(list));
            }
        }
        tag.insert("Points".into(), Tag::Compound(points));
        tag
    }

    /// `TrackGraph.read`: node ids come from `next_id`.
    pub fn read(tag: &Compound, palette: &Palette, next_id: &mut impl FnMut() -> i32) -> Option<Graph> {
        let id = uuid_of(tag.get(&"Id".into())?)?;
        let mut g = Graph::new(id, 0);
        if let Some(Tag::Int(c)) = tag.get(&"Color".into()) {
            g.color = *c;
        }
        if let Some(Tag::Compound(points)) = tag.get(&"Points".into()) {
            for kind in PointType::ALL {
                if let Some(Tag::List(l)) = points.get(&kind.id().into()) {
                    for t in l {
                        if let Tag::Compound(c) = t
                            && let Some(p) = EdgePoint::read(kind, c, palette)
                        {
                            g.points.insert(p.id, p);
                        }
                    }
                }
            }
        }
        let mut locs = Vec::new();
        let list: &[Tag] = match tag.get(&"Nodes".into()) {
            Some(Tag::List(l)) => l,
            _ => &[],
        };
        for t in list {
            let Tag::Compound(n) = t else { continue };
            let loc = match n.get(&"Location".into()) {
                Some(Tag::Compound(c)) => NodeLoc::read(c, palette),
                _ => continue,
            };
            let normal = read_vec_list(n.get(&"Normal".into()));
            g.nodes.insert(loc.clone(), Node { net_id: next_id(), normal });
            locs.push(loc);
        }
        for (i, t) in list.iter().enumerate() {
            let Tag::Compound(n) = t else { continue };
            let Some(from) = locs.get(i) else { continue };
            let Some(Tag::List(conns)) = n.get(&"Connections".into()) else { continue };
            for c in conns {
                let Tag::Compound(c) = c else { continue };
                let to = match c.get(&"To".into()) {
                    Some(Tag::Int(i)) => locs.get(*i as usize),
                    _ => None,
                };
                let Some(to) = to else { continue };
                let Some(Tag::Compound(e)) = c.get(&"EdgeData".into()) else { continue };
                let turn = if e.contains_key(&"Positions".into()) {
                    Bezier::read(&Tag::Compound(e.clone()), [0; 3]).map(Arc::new)
                } else {
                    None
                };
                let material: Arc<str> = match e.get(&"Material".into()) {
                    Some(Tag::String(s)) => Arc::from(s.to_string_lossy().as_str()),
                    _ => Arc::from("create:andesite"),
                };
                let mut edge = Edge::new(from.clone(), to.clone(), turn, material);
                if let Some(Tag::Compound(s)) = e.get(&"Signals".into()) {
                    edge.data.single_group = if let Some(g) = s.get(&"SignalGroup".into()).and_then(uuid_of) {
                        Some(g)
                    } else if s.contains_key(&"PassiveGroup".into()) {
                        Some(PASSIVE_GROUP)
                    } else {
                        None
                    };
                    if let Some(Tag::List(pts)) = s.get(&"Points".into()) {
                        for p in pts {
                            let kind = match p.get("Type") {
                                Some(Tag::String(t)) => PointType::parse(&t.to_string_lossy()),
                                _ => None,
                            };
                            if let (Some(_), Some(id)) = (kind, p.get("Id").and_then(uuid_of))
                                && g.points.contains_key(&id)
                            {
                                edge.data.points.push(id);
                            }
                        }
                    }
                    if let Some(Tag::List(l)) = s.get(&"Intersections".into()) {
                        edge.data.intersections = l
                            .iter()
                            .filter_map(|t| match t {
                                Tag::Compound(c) => Intersection::read(c, palette),
                                _ => None,
                            })
                            .collect();
                    }
                }
                g.put_connection(from, to, edge);
            }
        }
        Some(g)
    }
}

/// `Color.rainbowColor(new Random(id.getLeastSignificantBits()).nextInt())`: the graph's colour
/// in Create's debug view.
fn rainbow_color(id: u128) -> i32 {
    // java.util.Random(seed).nextInt()
    let seed = ((id as u64 as i64) ^ 0x5DEECE66D) & ((1 << 48) - 1);
    let next = (seed.wrapping_mul(0x5DEECE66D).wrapping_add(0xB)) & ((1 << 48) - 1);
    let n = (next >> 16) as i32;
    // catnip `Color.rainbowColor(timeStep)`.
    let local = n.wrapping_abs() % 1536;
    let progress = local % 256;
    let phase_blue = local / 256;
    let in_phase = |phase: i32| {
        let phase = phase % 6;
        if phase <= 1 {
            0
        } else if phase == 2 {
            progress
        } else if phase <= 4 {
            255
        } else {
            255 - progress
        }
    };
    let (r, g, b) = (in_phase(phase_blue + 4), in_phase(phase_blue + 2), in_phase(phase_blue));
    (0xFF << 24) | ((r & 0xFF) << 16) | ((g & 0xFF) << 8) | (b & 0xFF)
}

// ---------------------------------------------------------------------------------------------
// NBT helpers.

/// A UUID as Minecraft writes it (four ints, most significant first).
pub fn uuid_tag(u: u128) -> Tag {
    Tag::IntArray(vec![(u >> 96) as i32, (u >> 64) as i32, (u >> 32) as i32, u as i32])
}

pub fn uuid_of(t: &Tag) -> Option<u128> {
    match t {
        Tag::IntArray(v) if v.len() == 4 => Some(
            (u128::from(v[0] as u32) << 96)
                | (u128::from(v[1] as u32) << 64)
                | (u128::from(v[2] as u32) << 32)
                | u128::from(v[3] as u32),
        ),
        _ => None,
    }
}

/// `UUID.toString()`.
pub fn uuid_string(u: u128) -> String {
    let h = format!("{u:032x}");
    format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32])
}

pub fn double(c: &Compound, key: &str) -> f64 {
    match c.get(&key.into()) {
        Some(Tag::Double(b)) => f64::from_bits(*b),
        Some(Tag::Float(b)) => f64::from(f32::from_bits(*b)),
        Some(Tag::Int(i)) => f64::from(*i),
        _ => 0.0,
    }
}

/// `VecHelper.writeNBT`: a list of three doubles.
pub fn vec_list(v: V3) -> Tag {
    Tag::List(v.iter().map(|d| Tag::Double(d.to_bits())).collect())
}

pub fn read_vec_list(t: Option<&Tag>) -> V3 {
    match t {
        Some(Tag::List(l)) if l.len() >= 3 => {
            let d = |i: usize| match &l[i] {
                Tag::Double(b) => f64::from_bits(*b),
                _ => 0.0,
            };
            [d(0), d(1), d(2)]
        }
        _ => [0.0; 3],
    }
}
