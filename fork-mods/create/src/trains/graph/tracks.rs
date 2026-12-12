//! Reading track blocks (`ITrackBlock`, `TrackBlock.getConnected`): where a track block's ends
//! are, read from its block state (`shape`, `turn`) and its block entity's `Connections`, in
//! Create's formats, so the graph doesn't depend on how package T1 draws or places track.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use mod_api::{Host, LevelRef};

use super::location::{Discovered, NodeLoc};
use crate::trains::track::mth::{self, V3};
use crate::trains::track::shape::{self, Bezier, Shape};

/// The blocks that are `ITrackBlock`s (`AllBlockTags.TRACKS`), with their `TrackMaterial` id.
pub const TRACK_BLOCKS: &[(&str, &str)] = &[("create:track", "create:andesite")];

/// The material of the track block `id`, if it is one.
pub fn material_of(id: &str) -> Option<&'static str> {
    TRACK_BLOCKS.iter().find(|(b, _)| *b == id).map(|(_, m)| *m)
}

/// A track block as the graph reads it.
#[derive(Clone, Debug)]
pub struct TrackBlock {
    pub shape: Shape,
    /// `turn` (`HAS_BE`): its block entity holds curves.
    pub has_be: bool,
    /// The block entity's curves (`connections`), this block first.
    pub curves: Vec<Arc<Bezier>>,
    /// `Smoothing`: the tilt of a smoothed slope joint.
    pub smoothing: Option<f64>,
    pub material: Arc<str>,
}

impl TrackBlock {
    /// `getTrackAxes`.
    pub fn axes(&self) -> &'static [V3] {
        self.shape.axes()
    }

    /// `isSlope`.
    pub fn is_slope(&self) -> bool {
        self.axes()[0][1] != 0.0
    }

    /// `getElevationAtCenter`.
    pub fn elevation(&self) -> f64 {
        if self.is_slope() { 0.5 } else { 0.0 }
    }

    /// `Vec3.atBottomCenterOf(pos)` raised by the elevation.
    pub fn center(&self, pos: [i32; 3]) -> V3 {
        mth::add(mth::bottom_center(pos), [0.0, self.elevation(), 0.0])
    }

    /// `TrackBlock.getYOffsetAt` (`TrackBlockEntityTilt.getYOffsetForAxisEnd`): the pixel offset
    /// of a straight end that a smoothed curve continues. The handles of an earlier smoothing
    /// (`previousSmoothingHandles`) live only in Create's memory and read as none here.
    pub fn y_offset_at(&self, end: V3) -> i32 {
        if self.smoothing.is_none() {
            return 0;
        }
        for bc in &self.curves {
            if shape::compare_handles(bc.starts[0], end) {
                return bc.y_offset_at(end);
            }
        }
        0
    }
}

/// Where the graph reads track blocks from.
pub trait TrackWorld {
    fn track(&self, dim: &Arc<str>, pos: [i32; 3]) -> Option<TrackBlock>;
}

/// The level through the host, each block read once per propagation.
pub struct HostWorld<'a> {
    pub host: &'a dyn Host,
    cache: RefCell<HashMap<(Arc<str>, [i32; 3]), Option<TrackBlock>>>,
    levels: RefCell<HashMap<Arc<str>, Option<LevelRef>>>,
}

impl<'a> HostWorld<'a> {
    pub fn new(host: &'a dyn Host) -> Self {
        HostWorld { host, cache: RefCell::default(), levels: RefCell::default() }
    }

    pub fn level(&self, dim: &Arc<str>) -> Option<LevelRef> {
        *self.levels.borrow_mut().entry(Arc::clone(dim)).or_insert_with(|| self.host.level(dim))
    }

    /// Forgets what was read (the level changed).
    pub fn forget(&self) {
        self.cache.borrow_mut().clear();
    }
}

impl TrackWorld for HostWorld<'_> {
    fn track(&self, dim: &Arc<str>, pos: [i32; 3]) -> Option<TrackBlock> {
        let key = (Arc::clone(dim), pos);
        if let Some(t) = self.cache.borrow().get(&key) {
            return t.clone();
        }
        let read = self.level(dim).and_then(|level| read_track(self.host, level, pos));
        self.cache.borrow_mut().insert(key, read.clone());
        read
    }
}

/// The track block at `pos` of `level`, if any.
pub fn read_track(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<TrackBlock> {
    let id = level.block(host, pos)?.id(host);
    let material = material_of(&id)?;
    let shape = level
        .block_property(host, pos, "shape")
        .and_then(|s| Shape::parse(&s))
        .unwrap_or(Shape::None);
    let has_be = level.block_property(host, pos, "turn").as_deref() == Some("true");
    let (curves, smoothing) = if has_be {
        match host.block_entity(level, pos).and_then(|b| b.data(host)) {
            Some(nbt) => (
                shape::connections(&nbt, pos).into_iter().map(Arc::new).collect(),
                shape::smoothing_angle(&nbt),
            ),
            None => (Vec::new(), None),
        }
    } else {
        (Vec::new(), None)
    };
    Some(TrackBlock { shape, has_be, curves, smoothing, material: Arc::from(material) })
}

/// `ITrackBlock.getMaterialSimple`: the material of the track block at `v`, else `default`.
fn material_simple(world: &dyn TrackWorld, dim: &Arc<str>, v: V3, default: &Arc<str>) -> Arc<str> {
    world.track(dim, mth::containing(v)).map_or_else(|| Arc::clone(default), |t| t.material)
}

/// `ITrackBlock.addToListIfConnected` for one axis or curve, both ends in `dim`.
#[allow(clippy::too_many_arguments)]
fn add_if_connected(
    world: &dyn TrackWorld,
    dim: &Arc<str>,
    from_end: Option<&NodeLoc>,
    list: &mut Vec<Discovered>,
    offset: &dyn Fn(f64, bool) -> V3,
    normal: &dyn Fn(bool) -> V3,
    y_offset: &dyn Fn(V3) -> i32,
    axis: Option<V3>,
    turn: Option<&Arc<Bezier>>,
    default_material: &Arc<str>,
) {
    let make = |b: bool| {
        let at = offset(0.5, b);
        let mut loc = NodeLoc::new(at, dim);
        loc.yo = y_offset(at);
        Discovered {
            loc,
            turn: turn.cloned(),
            force_node: turn.is_some(),
            direction: axis.map(mth::normalize),
            normal: normal(b),
            material_a: material_simple(world, dim, offset(0.0, b), default_material),
            material_b: material_simple(world, dim, offset(1.0, b), default_material),
        }
    };
    let first = make(true);
    let second = make(false);
    let (mut skip_first, mut skip_second) = (false, false);
    if let Some(from) = from_end {
        let (a, b) = (&first.loc == from, &second.loc == from);
        if !a && !b {
            return;
        }
        skip_first = a;
        skip_second = b;
    }
    if !skip_first {
        list.push(first);
    }
    if !skip_second {
        list.push(second);
    }
}

/// `TrackBlock.getConnected`: the ends of the track block at `pos` (`linear` leaves out its
/// curves), or only those joined to `connected_to` (then without that end itself).
pub fn connected(
    world: &dyn TrackWorld,
    dim: &Arc<str>,
    pos: [i32; 3],
    track: &TrackBlock,
    linear: bool,
    connected_to: Option<&NodeLoc>,
) -> Vec<Discovered> {
    let mut list = Vec::new();
    let center = track.center(pos);
    let normal = track.shape.normal_exact();
    let material = &track.material;
    let axes = track.axes();
    if axes.len() > 1 {
        // A crossing: each half of each axis on its own, from the centre.
        for &axis in axes {
            for from_center in [true, false] {
                let offset = |d: f64, b: bool| {
                    let s = if b { 0.0 } else if from_center { -d } else { d };
                    mth::add(mth::scale(axis, s), center)
                };
                add_if_connected(
                    world, dim, connected_to, &mut list, &offset, &|_| normal, &|_| 0,
                    Some(axis), None, material,
                );
            }
        }
    } else {
        for &axis in axes {
            let offset = |d: f64, b: bool| mth::add(mth::scale(axis, if b { d } else { -d }), center);
            add_if_connected(
                world, dim, connected_to, &mut list, &offset, &|_| normal,
                &|v| track.y_offset_at(v), Some(axis), None, material,
            );
        }
    }
    if !track.has_be || linear {
        return list;
    }
    for bc in &track.curves {
        let offset = |d: f64, b: bool| {
            let i = usize::from(!b);
            if d == 1.0 { mth::corner(bc.be_positions[i]) } else { bc.starts[i] }
        };
        let curve_material: Arc<str> = Arc::from(bc.material.as_str());
        add_if_connected(
            world, dim, connected_to, &mut list, &offset,
            &|b| bc.normals[usize::from(!b)], &|v| bc.y_offset_at(v), None, Some(bc), &curve_material,
        );
    }
    // `boundLocation` (portal track) is left out: trains through portals are cut.
    list
}

/// `ITrackBlock.walkConnectedTracks`: every end joined to `location` by the track blocks
/// around it.
pub fn walk(world: &dyn TrackWorld, location: &NodeLoc, linear: bool) -> Vec<Discovered> {
    let mut list = Vec::new();
    for pos in location.all_adjacent() {
        if let Some(track) = world.track(&location.dim, pos) {
            list.extend(connected(world, &location.dim, pos, &track, linear, Some(location)));
        }
    }
    list
}

/// `getNearestTrackAxis`: the axis nearest to `look` and whether the look runs against it
/// (`AxisDirection.POSITIVE`, Create's "front").
pub fn nearest_axis(track: &TrackBlock, look: V3) -> (V3, bool) {
    let mut best = track.axes()[0];
    let mut best_diff = f64::MAX;
    for &v in track.axes() {
        for opposite in [1.0, -1.0] {
            let d = mth::distance(mth::normalize(v), mth::scale(look, opposite));
            if d <= best_diff {
                best_diff = d;
                best = v;
            }
        }
    }
    let flat = mth::normalize([best[0], 0.0, best[2]]);
    (best, mth::dot(look, flat) < 0.0)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::trains::graph::location::{dim, OVERWORLD};

    /// Track blocks by position, for tests.
    #[derive(Default)]
    pub struct MapWorld {
        pub blocks: HashMap<[i32; 3], TrackBlock>,
    }

    impl MapWorld {
        pub fn put(&mut self, pos: [i32; 3], shape: Shape) {
            self.blocks.insert(
                pos,
                TrackBlock { shape, has_be: false, curves: Vec::new(), smoothing: None, material: Arc::from("create:andesite") },
            );
        }
        pub fn row_x(&mut self, from: [i32; 3], len: i32) {
            for i in 0..len {
                self.put([from[0] + i, from[1], from[2]], Shape::Xo);
            }
        }
    }

    impl TrackWorld for MapWorld {
        fn track(&self, _dim: &Arc<str>, pos: [i32; 3]) -> Option<TrackBlock> {
            self.blocks.get(&pos).cloned()
        }
    }

    #[test]
    fn straight_track_ends() {
        let mut w = MapWorld::default();
        w.put([0, 64, 0], Shape::Xo);
        let d = dim(OVERWORLD);
        let t = w.track(&d, [0, 64, 0]).unwrap();
        let ends = connected(&w, &d, [0, 64, 0], &t, false, None);
        let locs: Vec<V3> = ends.iter().map(|e| e.loc.location()).collect();
        assert_eq!(locs, vec![[1.0, 64.0, 0.5], [0.0, 64.0, 0.5]]);
    }

    #[test]
    fn walking_along_a_row() {
        let mut w = MapWorld::default();
        w.row_x([0, 64, 0], 3);
        let d = dim(OVERWORLD);
        // The joint between the first and second block reaches the far ends of both.
        let joint = NodeLoc::new([1.0, 64.0, 0.5], &d);
        let mut ends: Vec<V3> = walk(&w, &joint, false).iter().map(|e| e.loc.location()).collect();
        ends.sort_by(|a, b| a[0].total_cmp(&b[0]));
        assert_eq!(ends, vec![[0.0, 64.0, 0.5], [2.0, 64.0, 0.5]]);
    }

    #[test]
    fn slope_ends() {
        let mut w = MapWorld::default();
        w.put([0, 64, 0], Shape::As);
        let d = dim(OVERWORLD);
        let t = w.track(&d, [0, 64, 0]).unwrap();
        let locs: Vec<V3> = connected(&w, &d, [0, 64, 0], &t, false, None).iter().map(|e| e.loc.location()).collect();
        assert_eq!(locs, vec![[0.5, 65.0, 1.0], [0.5, 64.0, 0.0]]);
    }
}
