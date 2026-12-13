//! Track data other packages read without T1's code: the `shape` block state (`TrackShape`) and
//! the track block entity's curves (`BezierConnection`, NBT key `Connections`), both in Create's
//! own format, so a world saved by Java Create reads the same.
//!
//! - A `create:track` block state has `shape` ([`Shape::id`]) and `turn` (`TrackBlock.HAS_BE`:
//!   true when the block has a track block entity, i.e. a curve starts or ends there).
//! - The track block entity's data has `Connections`: a list of [`Bezier`]s written relative to
//!   the block ([`connections`] reads them, [`write_connections`] writes them). Each curve is kept
//!   at both ends: the end with `Primary` true draws it and owns its fake tracks; the other holds
//!   [`Bezier::secondary`]. Optional `Smoothing` (double) is the tilt of a sloped curve joint.
//!
//! Positions are block positions; vectors are `[f64; 3]` (see [`super::mth`]).

use mod_api::{Compound, Tag};

use super::mth::{self, V3};

/// `TrackShape`, in Create's declaration order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Shape {
    None,
    Zo,
    Xo,
    Pd,
    Nd,
    An,
    As,
    Ae,
    Aw,
    Tn,
    Ts,
    Te,
    Tw,
    CrO,
    CrD,
    CrPdx,
    CrPdz,
    CrNdx,
    CrNdz,
}

const R2: f64 = std::f64::consts::SQRT_2;

impl Shape {
    pub const ALL: [Shape; 19] = [
        Shape::None,
        Shape::Zo,
        Shape::Xo,
        Shape::Pd,
        Shape::Nd,
        Shape::An,
        Shape::As,
        Shape::Ae,
        Shape::Aw,
        Shape::Tn,
        Shape::Ts,
        Shape::Te,
        Shape::Tw,
        Shape::CrO,
        Shape::CrD,
        Shape::CrPdx,
        Shape::CrPdz,
        Shape::CrNdx,
        Shape::CrNdz,
    ];

    /// The `shape` state value.
    pub fn id(self) -> &'static str {
        match self {
            Shape::None => "none",
            Shape::Zo => "zo",
            Shape::Xo => "xo",
            Shape::Pd => "pd",
            Shape::Nd => "nd",
            Shape::An => "an",
            Shape::As => "as",
            Shape::Ae => "ae",
            Shape::Aw => "aw",
            Shape::Tn => "tn",
            Shape::Ts => "ts",
            Shape::Te => "te",
            Shape::Tw => "tw",
            Shape::CrO => "cr_o",
            Shape::CrD => "cr_d",
            Shape::CrPdx => "cr_pdx",
            Shape::CrPdz => "cr_pdz",
            Shape::CrNdx => "cr_ndx",
            Shape::CrNdz => "cr_ndz",
        }
    }

    pub fn parse(id: &str) -> Option<Shape> {
        Shape::ALL.into_iter().find(|s| s.id() == id)
    }

    /// `getAxes`: one axis, two for a crossing. Not normalized (a diagonal is `(1, 0, 1)`, a
    /// slope `(0, 1, 1)`), as in Create.
    pub fn axes(self) -> &'static [V3] {
        match self {
            Shape::None => &[[0.0, 0.0, 0.0]],
            Shape::Zo => &[[0.0, 0.0, 1.0]],
            Shape::Xo => &[[1.0, 0.0, 0.0]],
            Shape::Pd => &[[1.0, 0.0, 1.0]],
            Shape::Nd => &[[-1.0, 0.0, 1.0]],
            Shape::An => &[[0.0, 1.0, -1.0]],
            Shape::As => &[[0.0, 1.0, 1.0]],
            Shape::Ae => &[[1.0, 1.0, 0.0]],
            Shape::Aw => &[[-1.0, 1.0, 0.0]],
            Shape::Tn => &[[0.0, 0.0, -1.0]],
            Shape::Ts => &[[0.0, 0.0, 1.0]],
            Shape::Te => &[[1.0, 0.0, 0.0]],
            Shape::Tw => &[[-1.0, 0.0, 0.0]],
            Shape::CrO => &[[0.0, 0.0, 1.0], [1.0, 0.0, 0.0]],
            Shape::CrD => &[[1.0, 0.0, 1.0], [-1.0, 0.0, 1.0]],
            Shape::CrPdx => &[[1.0, 0.0, 0.0], [1.0, 0.0, 1.0]],
            Shape::CrPdz => &[[0.0, 0.0, 1.0], [1.0, 0.0, 1.0]],
            Shape::CrNdx => &[[1.0, 0.0, 0.0], [-1.0, 0.0, 1.0]],
            Shape::CrNdz => &[[0.0, 0.0, 1.0], [-1.0, 0.0, 1.0]],
        }
    }

    /// `getNormal` (normalized up vector of the track surface).
    pub fn normal(self) -> V3 {
        match self {
            Shape::An => [0.0, 1.0 / R2, 1.0 / R2],
            Shape::As => [0.0, 1.0 / R2, -1.0 / R2],
            Shape::Ae => [-1.0 / R2, 1.0 / R2, 0.0],
            Shape::Aw => [1.0 / R2, 1.0 / R2, 0.0],
            Shape::Tn | Shape::Ts | Shape::Te | Shape::Tw => mth::UP,
            _ => mth::UP,
        }
    }

    /// The Java normal exactly as `Vec3.normalize` gives it (for comparisons with saved data).
    pub fn normal_exact(self) -> V3 {
        match self {
            Shape::An => mth::normalize([0.0, 1.0, 1.0]),
            Shape::As => mth::normalize([0.0, 1.0, -1.0]),
            Shape::Ae => mth::normalize([-1.0, 1.0, 0.0]),
            Shape::Aw => mth::normalize([1.0, 1.0, 0.0]),
            _ => mth::UP,
        }
    }

    /// `getModel`: the model name in `block/track/<material>/` style trees.
    pub fn model(self) -> &'static str {
        match self {
            Shape::None => "",
            Shape::Zo | Shape::Xo => {
                if self == Shape::Zo {
                    "z_ortho"
                } else {
                    "x_ortho"
                }
            }
            Shape::Pd => "diag",
            Shape::Nd => "diag_2",
            Shape::An | Shape::As | Shape::Ae | Shape::Aw => "ascending",
            Shape::Tn | Shape::Ts | Shape::Te | Shape::Tw => "teleport",
            Shape::CrO => "cross_ortho",
            Shape::CrD => "cross_diag",
            Shape::CrPdx => "cross_d1_xo",
            Shape::CrPdz => "cross_d1_zo",
            Shape::CrNdx => "cross_d2_xo",
            Shape::CrNdz => "cross_d2_zo",
        }
    }

    /// `getModelRotation` (degrees about Y).
    pub fn model_rotation(self) -> i32 {
        match self {
            Shape::An | Shape::Tn => 180,
            Shape::Ae | Shape::Te => 270,
            Shape::Aw | Shape::Tw => 90,
            _ => 0,
        }
    }

    pub fn is_junction(self) -> bool {
        self.axes().len() > 1
    }

    pub fn is_portal(self) -> bool {
        matches!(self, Shape::Tn | Shape::Ts | Shape::Te | Shape::Tw)
    }

    /// `isSlope`: the first axis climbs.
    pub fn is_slope(self) -> bool {
        self.axes()[0][1] != 0.0
    }

    /// `getElevationAtCenter`.
    pub fn elevation_at_center(self) -> f64 {
        if self.is_slope() { 0.5 } else { 0.0 }
    }

    /// One step of `rotate(Rotation.CLOCKWISE_90)`.
    pub fn clockwise(self) -> Shape {
        match self {
            Shape::Pd => Shape::Nd,
            Shape::Nd => Shape::Pd,
            Shape::Xo => Shape::Zo,
            Shape::Zo => Shape::Xo,
            Shape::Ae => Shape::As,
            Shape::As => Shape::Aw,
            Shape::Aw => Shape::An,
            Shape::An => Shape::Ae,
            Shape::CrPdx => Shape::CrNdz,
            Shape::CrNdx => Shape::CrPdz,
            Shape::CrPdz => Shape::CrNdx,
            Shape::CrNdz => Shape::CrPdx,
            s => s,
        }
    }

    /// `rotate` by `quarter_turns` clockwise steps (`Rotation.ordinal()`).
    pub fn rotate(self, quarter_turns: u8) -> Shape {
        (0..quarter_turns % 4).fold(self, |s, _| s.clockwise())
    }

    /// `mirror(Mirror.FRONT_BACK)` (the x mirror).
    pub fn mirror_x(self) -> Shape {
        match self {
            Shape::Pd => Shape::Nd,
            Shape::Nd => Shape::Pd,
            Shape::Ae => Shape::Aw,
            Shape::Aw => Shape::Ae,
            Shape::CrPdx => Shape::CrNdx,
            Shape::CrNdx => Shape::CrPdx,
            Shape::CrPdz => Shape::CrNdz,
            Shape::CrNdz => Shape::CrPdz,
            s => s,
        }
    }

    /// `mirror(Mirror.LEFT_RIGHT)` (the z mirror).
    pub fn mirror_z(self) -> Shape {
        match self {
            Shape::Pd => Shape::Nd,
            Shape::Nd => Shape::Pd,
            Shape::An => Shape::As,
            Shape::As => Shape::An,
            Shape::CrPdx => Shape::CrNdx,
            Shape::CrNdx => Shape::CrPdx,
            Shape::CrPdz => Shape::CrNdz,
            Shape::CrNdz => Shape::CrPdz,
            s => s,
        }
    }

    /// `TrackBlock.overlay`: the crossing a track placed into an existing one makes, if any.
    pub fn overlay(existing: Shape, placed: Shape) -> Option<Shape> {
        let mut combined = None;
        for flip in [true, false] {
            let (s1, s2) = if flip { (existing, placed) } else { (placed, existing) };
            let c = match (s1, s2) {
                (Shape::Xo, Shape::Zo) => Some(Shape::CrO),
                (Shape::Pd, Shape::Nd) => Some(Shape::CrD),
                (Shape::Xo, Shape::Pd) => Some(Shape::CrPdx),
                (Shape::Zo, Shape::Pd) => Some(Shape::CrPdz),
                (Shape::Xo, Shape::Nd) => Some(Shape::CrNdx),
                (Shape::Zo, Shape::Nd) => Some(Shape::CrNdz),
                _ => None,
            };
            if c.is_some() {
                combined = c;
            }
        }
        combined
    }

    /// `TrackBlock.getCurveStart`: where a curve leaving this block along `axis` starts.
    pub fn curve_start(pos: [i32; 3], axis: V3) -> V3 {
        let vertical = axis[1] != 0.0;
        mth::add(mth::add(mth::center(pos), [0.0, if vertical { 0.0 } else { -0.5 }, 0.0]), mth::scale(axis, 0.5))
    }
}

/// `new TrackNodeLocation(v).getLocation()`: `v` snapped to the half-block grid the graph uses
/// (x, z rounded to halves, y floored to whole blocks).
pub fn node_location(v: V3) -> V3 {
    // Java's `Math.round`: halves go up (-0.5 → 0), not away from zero as Rust's `round`.
    let x = (v[0] * 2.0 + 0.5).floor();
    let y = (v[1].floor() as i64 * 2) as f64;
    let z = (v[2] * 2.0 + 0.5).floor();
    [x / 2.0, y / 2.0, z / 2.0]
}

/// `TrackBlockEntityTilt.compareHandles`.
pub fn compare_handles(a: V3, b: V3) -> bool {
    let a = node_location(a);
    let b = node_location(b);
    mth::distance_sqr([a[0], 0.0, a[2]], [b[0], 0.0, b[2]]) < 0.001953125
}

/// `BezierConnection`: one curve between two track blocks. Index 0 is this end (the block entity
/// holding it), 1 the other end.
#[derive(Clone, Debug, PartialEq)]
pub struct Bezier {
    /// `bePositions`: the two track blocks.
    pub be_positions: [[i32; 3]; 2],
    /// `starts`: where the curve leaves each block (absolute).
    pub starts: [V3; 2],
    /// `axes`: the direction the curve leaves each end in (pointing away from the block, into
    /// the curve).
    pub axes: [V3; 2],
    /// `normals`: the track's up vector at each end.
    pub normals: [V3; 2],
    /// `smoothing`: pixel y-offsets of each end on a tilted joint.
    pub smoothing: Option<[i32; 2]>,
    pub primary: bool,
    /// `hasGirder`.
    pub girder: bool,
    /// `Material` (`create:andesite`).
    pub material: String,
}

/// The material id Create writes for andesite track.
pub const ANDESITE: &str = "create:andesite";

impl Bezier {
    /// `secondary()`: the same curve as the other end holds it.
    pub fn secondary(&self) -> Bezier {
        let sw = |a: [V3; 2]| [a[1], a[0]];
        Bezier {
            be_positions: [self.be_positions[1], self.be_positions[0]],
            starts: sw(self.starts),
            axes: sw(self.axes),
            normals: sw(self.normals),
            smoothing: self.smoothing.map(|s| [s[1], s[0]]),
            primary: !self.primary,
            girder: self.girder,
            material: self.material.clone(),
        }
    }

    /// `getKey()`: the other end's block, the key in its block entity's map.
    pub fn key(&self) -> [i32; 3] {
        self.be_positions[1]
    }

    /// `equalsSansMaterial`.
    pub fn equals_sans_material(&self, other: &Bezier) -> bool {
        self.equals_inner(other) || self.equals_inner(&other.secondary())
    }

    fn equals_inner(&self, o: &Bezier) -> bool {
        fn pair(a: [V3; 2], b: [V3; 2]) -> bool {
            (a == b) || (mth::closer_than(a[0], b[0], 1.0e-6) && mth::closer_than(a[1], b[1], 1.0e-6))
        }
        self.be_positions == o.be_positions
            && pair(self.starts, o.starts)
            && pair(self.axes, o.axes)
            && pair(self.normals, o.normals)
            && self.girder == o.girder
    }

    /// `yOffsetAt`.
    pub fn y_offset_at(&self, end: V3) -> i32 {
        let Some(s) = self.smoothing else { return 0 };
        if compare_handles(self.starts[0], end) {
            s[0]
        } else if compare_handles(self.starts[1], end) {
            s[1]
        } else {
            0
        }
    }

    /// Reads one entry of `Connections` (`new BezierConnection(tag, localTo)`).
    pub fn read(tag: &Tag, local_to: [i32; 3]) -> Option<Bezier> {
        let Tag::Compound(c) = tag else { return None };
        let pos = pair(c, "Positions", |t| read_pos(t.get("Pos")?))?;
        let starts = pair(c, "Starts", read_vec)?;
        let axes = pair(c, "Axes", read_vec)?;
        let normals = pair(c, "Normals", read_vec)?;
        let lt = mth::corner(local_to);
        let smoothing = if c.contains_key(&"Smoothing".into()) {
            pair(c, "Smoothing", |t| match t.get("V") {
                Some(Tag::Int(v)) => Some(*v),
                _ => Some(0),
            })
        } else {
            None
        };
        Some(Bezier {
            be_positions: [mth::ipos_add(pos[0], local_to), mth::ipos_add(pos[1], local_to)],
            starts: [mth::add(starts[0], lt), mth::add(starts[1], lt)],
            axes,
            normals,
            smoothing,
            primary: get_bool(c, "Primary"),
            girder: get_bool(c, "Girder"),
            material: match get(c, "Material") {
                Some(Tag::String(s)) if !s.0.is_empty() => s.to_string_lossy(),
                _ => ANDESITE.to_owned(),
            },
        })
    }

    /// `write(localTo)`: one entry of `Connections`.
    pub fn write(&self, local_to: [i32; 3]) -> Tag {
        let lt = mth::corner(local_to);
        let mut c = Compound::new();
        c.insert("Girder".into(), Tag::Byte(self.girder as i8));
        c.insert("Primary".into(), Tag::Byte(self.primary as i8));
        c.insert(
            "Positions".into(),
            Tag::List(
                self.be_positions
                    .iter()
                    .map(|p| {
                        let r = mth::ipos_sub(*p, local_to);
                        Tag::compound([("Pos", Tag::IntArray(vec![r[0], r[1], r[2]]))])
                    })
                    .collect(),
            ),
        );
        c.insert("Starts".into(), vec_list(self.starts.map(|s| mth::sub(s, lt))));
        c.insert("Axes".into(), vec_list(self.axes));
        c.insert("Normals".into(), vec_list(self.normals));
        c.insert("Material".into(), Tag::String(self.material.as_str().into()));
        if let Some(s) = self.smoothing {
            c.insert(
                "Smoothing".into(),
                Tag::List(s.iter().map(|v| Tag::compound([("V", Tag::Int(*v))])).collect()),
            );
        }
        Tag::Compound(c)
    }

    /// The curve's derived numbers (`BezierConnection.Runtime`).
    pub fn runtime(&self) -> Runtime {
        Runtime::new(self.starts, self.axes)
    }

    /// `getTrackItemCost`.
    pub fn track_cost(&self) -> i32 {
        (self.runtime().segments + 1) / 2
    }

    /// `getGirderItemCost`.
    pub fn girder_cost(&self) -> i32 {
        if self.girder { self.track_cost() * 2 } else { 0 }
    }

    /// `getPosition(t)` (absolute).
    pub fn position(&self, t: f64) -> V3 {
        let r = self.runtime();
        mth::bezier(self.starts[0], self.starts[1], r.finish1, r.finish2, t as f32)
    }

    /// `getNormal(t)`.
    pub fn normal(&self, t: f64) -> V3 {
        let r = self.runtime();
        let d = mth::normalize(mth::bezier_derivative(self.starts[0], self.starts[1], r.finish1, r.finish2, t as f32));
        let face = if self.normals[0] == self.normals[1] {
            self.normals[0]
        } else {
            mth::slerp(t as f32, self.normals[0], self.normals[1])
        };
        let n = mth::normalize(mth::cross(face, d));
        mth::cross(d, n)
    }

    /// `incrementT`.
    pub fn increment_t(&self, t: f64, distance: f64) -> f64 {
        let r = self.runtime();
        let dx = mth::length(mth::bezier_derivative(self.starts[0], self.starts[1], r.finish1, r.finish2, t as f32))
            / r.length;
        t + distance / dx
    }

    /// The segments (`iterator()`, the `Bezierator`): `segments + 1` points, positions relative
    /// to the first block's corner, raised 3/16.
    pub fn segments(&self) -> Vec<Segment> {
        let r = self.runtime();
        let offset = mth::add(mth::scale(mth::corner(self.be_positions[0]), -1.0), [0.0, 0.1875, 0.0]);
        let end1 = mth::add(self.starts[0], offset);
        let end2 = mth::add(self.starts[1], offset);
        let finish1 = mth::add(mth::scale(self.axes[0], r.handle_length), end1);
        let finish2 = mth::add(mth::scale(self.axes[1], r.handle_length), end2);
        let (fn1, fn2) = (self.normals[0], self.normals[1]);
        (0..=r.segments)
            .map(|index| {
                let t = r.segment_t(index);
                let position = mth::bezier(end1, end2, finish1, finish2, t);
                let derivative = mth::normalize(mth::bezier_derivative(end1, end2, finish1, finish2, t));
                let face_normal = if fn1 == fn2 { fn1 } else { mth::slerp(t, fn1, fn2) };
                let normal = mth::normalize(mth::cross(face_normal, derivative));
                Segment { index, position, derivative, face_normal, normal }
            })
            .collect()
    }

    /// `rasterise()`: the columns under the curve (relative x, z to the first block) and the
    /// lowest rail height in each, in Create's insertion order, with its doubled-step removal.
    pub fn rasterise(&self) -> Vec<((i32, i32), f64)> {
        let r = self.runtime();
        let te = mth::corner(self.be_positions[0]);
        let end1 = mth::add(mth::sub(self.starts[0], te), [0.0, 0.1875, 0.0]);
        let end2 = mth::add(mth::sub(self.starts[1], te), [0.0, 0.1875, 0.0]);
        let finish1 = mth::add(mth::scale(self.axes[0], r.handle_length), end1);
        let finish2 = mth::add(mth::scale(self.axes[1], r.handle_length), end2);
        let (fn1, fn2) = (self.normals[0], self.normals[1]);
        let seg = r.segments;
        let mut samples = Vec::with_capacity(seg as usize);
        for i in 0..seg {
            let t = ((i as f32 + 0.5) * r.step_lut[i as usize] / seg as f32).clamp(0.0, 1.0);
            let result = mth::bezier(end1, end2, finish1, finish2, t);
            let derivative = mth::normalize(mth::bezier_derivative(end1, end2, finish1, finish2, t));
            let face = if fn1 == fn2 { fn1 } else { mth::slerp(t, fn1, fn2) };
            let normal = mth::normalize(mth::cross(face, derivative));
            let below = mth::add(result, mth::scale(face, -0.25));
            let rail1 = mth::add(below, mth::scale(normal, f64::from(0.05f32)));
            let rail2 = mth::sub(below, mth::scale(normal, f64::from(0.05f32)));
            samples.push(mth::scale(mth::add(rail1, rail2), 0.5));
        }
        let center = mth::scale(mth::add(end1, end2), 0.5);
        let mut levels: Vec<((i32, i32), f64)> = Vec::new();
        let find = |levels: &Vec<((i32, i32), f64)>, k: (i32, i32)| levels.iter().position(|(key, _)| *key == k);
        let diff = |p: (i32, i32)| {
            let (x, z) = (f64::from(p.0) + 0.5, f64::from(p.1) + 0.5);
            (center[0] - x).powi(2) + (center[2] - z).powi(2)
        };
        let doubled = |from: (i32, i32), via: (i32, i32), to: (i32, i32)| {
            let (d1x, d1z) = (via.0 - from.0, via.1 - from.1);
            let (d2x, d2z) = (to.0 - via.0, to.1 - via.1);
            d1x.abs() + d1z.abs() == 1 && d2x.abs() + d2z.abs() == 1 && d1x != d2x && d1z != d2z
        };
        let (mut prev, mut prev2, mut prev3): (Option<(i32, i32)>, Option<(i32, i32)>, Option<(i32, i32)>) =
            (None, None, None);
        for rail in samples {
            let p = mth::containing(rail);
            let key = (p[0], p[2]);
            let present = find(&levels, key);
            if let Some(i) = present {
                if levels[i].1 <= rail[1] {
                    continue;
                }
                levels[i].1 = rail[1];
                continue;
            }
            levels.push((key, rail[1]));
            if let (Some(p1), Some(p2), Some(p3)) = (prev, prev2, prev3) {
                let via_prev = doubled(p2, p1, key);
                let via_prev2 = doubled(p3, p2, p1);
                let prev_closer = diff(p1) > diff(p2);
                if via_prev2 && (!via_prev || !prev_closer) {
                    if let Some(i) = find(&levels, p2) {
                        levels.remove(i);
                    }
                    prev2 = prev;
                    prev = Some(key);
                    continue;
                }
                if via_prev && via_prev2 && prev_closer {
                    if let Some(i) = find(&levels, p1) {
                        levels.remove(i);
                    }
                    prev = Some(key);
                    continue;
                }
            }
            prev3 = prev2;
            prev2 = prev;
            prev = Some(key);
        }
        levels
    }
}

/// One point of a curve (`BezierConnection.Segment`).
#[derive(Clone, Copy, Debug)]
pub struct Segment {
    pub index: i32,
    pub position: V3,
    pub derivative: V3,
    pub face_normal: V3,
    pub normal: V3,
}

/// `BezierConnection.Runtime`.
#[derive(Clone, Debug)]
pub struct Runtime {
    pub finish1: V3,
    pub finish2: V3,
    pub length: f64,
    pub step_lut: Vec<f32>,
    pub segments: i32,
    pub radius: f64,
    pub handle_length: f64,
    /// `bounds` (min, max), inflated by 1.375.
    pub bounds: (V3, V3),
}

impl Runtime {
    pub fn new(starts: [V3; 2], axes: [V3; 2]) -> Runtime {
        let (end1, end2) = (starts[0], starts[1]);
        let axis1 = mth::normalize(axes[0]);
        let axis2 = mth::normalize(axes[1]);
        let (radius, handle_length) = determine_handles(end1, end2, axis1, axis2);
        let finish1 = mth::add(mth::scale(axis1, handle_length), end1);
        let finish2 = mth::add(mth::scale(axis2, handle_length), end2);
        let length = {
            let scan = 16;
            let mut length = 0.0;
            let mut previous = end1;
            for i in 0..=scan {
                let t = i as f32 / scan as f32;
                let result = mth::bezier(end1, end2, finish1, finish2, t);
                length += mth::distance(result, previous);
                previous = result;
            }
            length
        };
        let segments = (length * 2.0) as i32;
        let mut step_lut = vec![0.0f32; segments.max(0) as usize + 1];
        step_lut[0] = 1.0;
        let mut combined = 0.0f32;
        let mut min = [end1[0].min(end2[0]), end1[1].min(end2[1]), end1[2].min(end2[2])];
        let mut max = [end1[0].max(end2[0]), end1[1].max(end2[1]), end1[2].max(end2[2])];
        let mut previous = end1;
        for i in 0..=segments {
            let t = i as f32 / segments as f32;
            let result = mth::bezier(end1, end2, finish1, finish2, t);
            for a in 0..3 {
                min[a] = min[a].min(result[a]);
                max[a] = max[a].max(result[a]);
            }
            if i > 0 {
                combined = (f64::from(combined) + mth::distance(result, previous) / length) as f32;
                step_lut[i as usize] = t / combined;
            }
            previous = result;
        }
        let inflate = 1.375;
        Runtime {
            finish1,
            finish2,
            length,
            step_lut,
            segments,
            radius,
            handle_length,
            bounds: (min.map(|v| v - inflate), max.map(|v| v + inflate)),
        }
    }

    /// `getSegmentT`.
    pub fn segment_t(&self, index: i32) -> f32 {
        if index == self.segments {
            1.0
        } else {
            index as f32 * self.step_lut[index as usize] / self.segments as f32
        }
    }
}

/// `Runtime.determineHandles`: (radius, handle length).
fn determine_handles(end1: V3, end2: V3, axis1: V3, axis2: V3) -> (f64, f64) {
    let cross1 = mth::cross(axis1, mth::UP);
    let cross2 = mth::cross(axis2, mth::UP);
    let a1 = mth::atan2(-axis2[2], -axis2[0]);
    let a2 = mth::atan2(axis1[2], axis1[0]);
    let mut angle = a1 - a2;
    let circle = f64::from(std::f64::consts::TAU as f32);
    angle = (angle + circle) % circle;
    if (circle - angle).abs() < angle.abs() {
        angle = circle - angle;
    }
    if mth::equal(angle, 0.0) {
        if let Some([t, u]) = mth::intersect_y(end1, end2, axis1, cross2) {
            let (t, u) = (t.abs(), u.abs());
            let (min, max) = (t.min(u), t.max(u));
            if min > 1.2 && max / min > 1.0 && max / min < 3.0 {
                return (0.0, max - min);
            }
        }
        (0.0, mth::distance(end2, end1) / 3.0)
    } else {
        let n = circle / angle;
        let factor = 1.3333333333333333 * (std::f64::consts::PI / (2.0 * n)).tan();
        match mth::intersect_y(end1, end2, cross1, cross2) {
            None => (0.0, mth::distance(end2, end1) / 3.0),
            Some([_, u]) => {
                let radius = u.abs();
                let mut handle = radius * factor;
                if mth::equal(handle, 0.0) {
                    handle = 1.0;
                }
                (radius, handle)
            }
        }
    }
}

/// The curves in a track block entity's data (`Connections`), keyed by their other end.
pub fn connections(nbt: &Compound, pos: [i32; 3]) -> Vec<Bezier> {
    let Some(Tag::List(list)) = get(nbt, "Connections") else { return Vec::new() };
    let mut out: Vec<Bezier> = Vec::new();
    for t in list {
        let Some(b) = Bezier::read(t, pos) else { break };
        // A map in Create: a later entry with the same key replaces the earlier one.
        if let Some(i) = out.iter().position(|o| o.key() == b.key()) {
            out[i] = b;
        } else {
            out.push(b);
        }
    }
    out
}

/// Writes `Connections` into a track block entity's data.
pub fn write_connections(nbt: &mut Compound, pos: [i32; 3], curves: &[Bezier]) {
    nbt.insert("Connections".into(), Tag::List(curves.iter().map(|b| b.write(pos)).collect()));
}

/// The tilt of a smoothed slope joint (`Smoothing`, degrees), if any.
pub fn smoothing_angle(nbt: &Compound) -> Option<f64> {
    match get(nbt, "Smoothing") {
        Some(Tag::Double(bits)) => Some(f64::from_bits(*bits)),
        _ => None,
    }
}

fn get<'a>(c: &'a Compound, key: &str) -> Option<&'a Tag> {
    c.get(&key.into())
}

fn get_bool(c: &Compound, key: &str) -> bool {
    matches!(get(c, key), Some(Tag::Byte(b)) if *b != 0)
}

fn pair<T>(c: &Compound, key: &str, f: impl Fn(&Tag) -> Option<T>) -> Option<[T; 2]> {
    let Some(Tag::List(list)) = get(c, key) else { return None };
    if list.len() < 2 {
        return None;
    }
    Some([f(&list[0])?, f(&list[1])?])
}

/// `NBTHelper.readBlockPos`: an int array, or an old `{X, Y, Z}` compound.
fn read_pos(t: &Tag) -> Option<[i32; 3]> {
    match t {
        Tag::IntArray(v) if v.len() == 3 => Some([v[0], v[1], v[2]]),
        Tag::Compound(_) => {
            let i = |k: &str| match t.get(k) {
                Some(Tag::Int(v)) => *v,
                _ => 0,
            };
            Some([i("X"), i("Y"), i("Z")])
        }
        _ => None,
    }
}

/// `VecHelper.readNBTCompound`: `{V: [x, y, z]}` doubles.
fn read_vec(t: &Tag) -> Option<V3> {
    let Some(Tag::List(v)) = t.get("V") else { return Some(mth::ZERO) };
    if v.is_empty() {
        return Some(mth::ZERO);
    }
    let d = |i: usize| match v.get(i) {
        Some(Tag::Double(b)) => f64::from_bits(*b),
        _ => 0.0,
    };
    Some([d(0), d(1), d(2)])
}

fn vec_list(vs: [V3; 2]) -> Tag {
    Tag::List(
        vs.iter()
            .map(|v| Tag::compound([("V", Tag::List(v.iter().map(|d| Tag::Double(d.to_bits())).collect()))]))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A quarter turn of radius 8 from (0,0,0) east to (8,0,8) south, as `TrackPlacement` makes
    /// it from two straight tracks: radius 7.5, a quarter circle of 7.5·π/2 ≈ 11.78 blocks, so
    /// `(int)(2 · 11.78)` = 23 segments and (23 + 1) / 2 = 12 tracks.
    #[test]
    fn quarter_turn_cost() {
        let b = Bezier {
            be_positions: [[0, 0, 0], [8, 0, 8]],
            starts: [[1.0, 0.0, 0.5], [8.5, 0.0, 8.0]],
            axes: [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0]],
            normals: [mth::UP, mth::UP],
            smoothing: None,
            primary: true,
            girder: false,
            material: ANDESITE.into(),
        };
        let r = b.runtime();
        assert!((r.radius - 7.5).abs() < 1e-9, "radius {}", r.radius);
        assert!((r.length - 7.5 * std::f64::consts::FRAC_PI_2).abs() < 0.05, "length {}", r.length);
        assert_eq!(r.segments, 23);
        assert_eq!(b.track_cost(), 12);
    }

    #[test]
    fn nbt_round_trip() {
        let b = Bezier {
            be_positions: [[10, 64, 10], [18, 64, 18]],
            starts: [[11.0, 64.0, 10.5], [18.5, 64.0, 18.0]],
            axes: [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0]],
            normals: [mth::UP, mth::UP],
            smoothing: Some([0, 3]),
            primary: true,
            girder: true,
            material: ANDESITE.into(),
        };
        let mut nbt = Compound::new();
        write_connections(&mut nbt, [10, 64, 10], &[b.clone(), b.secondary()]);
        let back = connections(&nbt, [10, 64, 10]);
        assert_eq!(back.len(), 2);
        assert_eq!(back[0], b);
        assert_eq!(back[1], b.secondary());
    }
}
