//! Laying track (`TrackBlock.getStateForPlacement`, `TrackBlockItem`, `TrackPlacement`,
//! `TrackPaver`): a track item used on a track end remembers it (the item glints,
//! `create:track_connecting_from`); used again on another track, or where a new track goes, it
//! lays the straight pieces and the curve between them, as `tryConnect` allows.
//!
//! [`try_connect`] reads the world through [`View`], so the client's preview and the server's
//! placement run the same rules.

use mod_api::{
    BlockState, BlockUpdateFlags, Compound, Hand, Host, HostBlockStates, HostTransaction, InteractionResult, ItemPlace,
    ItemResource, ItemStack, LevelRef, PlayerRef, ServerHost, Tag, Text,
};

use super::mth::{self, V3};
use super::shape::{self, Bezier, Shape};

pub const TRACK: &str = "create:track";
pub const GIRDER: &str = "create:metal_girder";
/// `AllDataComponents.TRACK_CONNECTING_FROM`.
pub const CONNECTING_FROM: &str = "create:track_connecting_from";
/// `AllConfigs.server().trains.maxTrackPlacementLength`'s default.
pub const MAX_LENGTH: i32 = 32;

/// `TrackPlacement.ConnectingFrom`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct From {
    pub pos: [i32; 3],
    pub axis: V3,
    pub normal: V3,
    pub end: V3,
}

impl From {
    /// The component's value (`ConnectingFrom.CODEC`: `pos` an int array, vectors double lists).
    pub fn to_tag(&self) -> Tag {
        let v = |v: V3| Tag::List(v.iter().map(|d| Tag::Double(d.to_bits())).collect());
        Tag::compound([
            ("pos", Tag::IntArray(self.pos.to_vec())),
            ("axis", v(self.axis)),
            ("normal", v(self.normal)),
            ("end", v(self.end)),
        ])
    }

    pub fn of_tag(t: &Tag) -> Option<From> {
        let v = |k: &str| -> Option<V3> {
            let Some(Tag::List(l)) = t.get(k) else { return None };
            let d = |i: usize| match l.get(i) {
                Some(Tag::Double(b)) => Some(f64::from_bits(*b)),
                _ => None,
            };
            Some([d(0)?, d(1)?, d(2)?])
        };
        let pos = match t.get("pos") {
            Some(Tag::IntArray(p)) if p.len() == 3 => [p[0], p[1], p[2]],
            _ => return None,
        };
        Some(From { pos, axis: v("axis")?, normal: v("normal")?, end: v("end")? })
    }

    /// The selection a track item holds, if it glints.
    pub fn of_stack(stack: &ItemStack) -> Option<From> {
        let patch = stack.components()?.as_nbt();
        From::of_tag(patch.get(&CONNECTING_FROM.into())?)
    }
}

/// The stack with the selection set (and the glint `isFoil` gives it).
pub fn with_from(stack: &ItemStack, from: Option<From>) -> ItemStack {
    let mut out = stack.clone();
    let mut patch = stack.components().map(|c| c.as_nbt().clone()).unwrap_or_default();
    match from {
        Some(f) => {
            patch.insert(CONNECTING_FROM.into(), f.to_tag());
            patch.insert("minecraft:enchantment_glint_override".into(), Tag::Byte(1));
        }
        None => {
            patch.remove(&CONNECTING_FROM.into());
            patch.remove(&"minecraft:enchantment_glint_override".into());
        }
    }
    let _ = out.set_components(patch);
    out
}

/// What the placement rules read of the world.
pub trait View {
    /// The track shape at `pos`, None when no track stands there.
    fn shape(&self, pos: [i32; 3]) -> Option<Shape>;
    /// The block there has the `turn` property (`state.hasProperty(HAS_BE)`).
    fn is_track(&self, pos: [i32; 3]) -> bool {
        self.shape(pos).is_some()
    }
    /// The track block entity there is tilted (`isTilted`).
    fn tilted(&self, pos: [i32; 3]) -> bool;
    /// `canBeReplaced() || is(FLOWERS)`.
    fn replaceable(&self, pos: [i32; 3]) -> bool;
    /// The track block entity at `a` has a curve to `b`.
    fn connected(&self, a: [i32; 3], b: [i32; 3]) -> bool;
}

/// A [`View`] of a level through any host (server or client).
pub struct LevelView<'a> {
    pub host: &'a dyn Host,
    pub level: LevelRef,
}

impl LevelView<'_> {
    pub fn state(&self, pos: [i32; 3]) -> Option<BlockState> {
        self.level.block_state(self.host, pos)
    }
    pub fn data(&self, pos: [i32; 3]) -> Option<Compound> {
        self.host.block_entity(self.level, pos)?.data(self.host)
    }
}

impl View for LevelView<'_> {
    fn shape(&self, pos: [i32; 3]) -> Option<Shape> {
        shape_of(self.host, self.state(pos)?)
    }
    fn tilted(&self, pos: [i32; 3]) -> bool {
        self.data(pos).is_some_and(|d| shape::smoothing_angle(&d).is_some())
    }
    fn replaceable(&self, pos: [i32; 3]) -> bool {
        let Some(state) = self.state(pos) else { return false };
        if self.host.block_states().replaceable(state) == Some(true) {
            return true;
        }
        self.host.block_in_tag(state.block(), "minecraft:flowers") == Some(true)
    }
    fn connected(&self, a: [i32; 3], b: [i32; 3]) -> bool {
        self.data(a).is_some_and(|d| shape::connections(&d, a).iter().any(|c| c.key() == b))
    }
}

/// The track shape of a state, None for anything but `create:track`.
pub fn shape_of(host: &dyn Host, state: BlockState) -> Option<Shape> {
    let full = host.block_state_string(state)?;
    let (name, props) = full.split_once('[')?;
    if name != TRACK {
        return None;
    }
    let v = props.trim_end_matches(']').split(',').find_map(|kv| kv.strip_prefix("shape="))?;
    Shape::parse(v)
}

/// The `create:track` state with these values.
pub fn track_state(host: &dyn Host, shape: Shape, turn: bool, water: bool) -> Option<BlockState> {
    host.block_state_id(&format!("{TRACK}[shape={},turn={turn},waterlogged={water}]", shape.id()))
}

/// The look vector from yaw and pitch (`Entity.calculateViewVector`).
pub fn view_vector(yaw: f32, pitch: f32) -> V3 {
    let f = pitch * (std::f32::consts::PI / 180.0);
    let g = -yaw * (std::f32::consts::PI / 180.0);
    let (h, i) = (mth::mcos(f64::from(g)), mth::msin(f64::from(g)));
    let (j, k) = (mth::mcos(f64::from(f)), mth::msin(f64::from(f)));
    [f64::from(i * j), f64::from(-k), f64::from(h * j)]
}

/// `getStateForPlacement`'s choice by the look alone: the straight or diagonal shape closest to
/// the horizontal look. `yaw` stands in when looking straight up or down.
pub fn shape_by_look(look: V3, yaw: f32) -> Shape {
    let mut flat = [look[0], 0.0, look[2]];
    if mth::equal(mth::length(flat), 0.0) {
        flat = mth::rotate_y([0.0, 0.0, 1.0], -f64::from(yaw));
    }
    let flat = mth::normalize(flat);
    let mut best = Shape::Zo;
    let mut best_value = f64::from(f32::MAX);
    for s in Shape::ALL {
        if s.is_junction() || s.is_portal() {
            continue;
        }
        let axis = s.axes()[0];
        let d = mth::distance_sqr(axis, flat).min(mth::distance_sqr(mth::scale(mth::normalize(axis), -1.0), flat));
        if !(d > best_value) {
            best_value = d;
            best = s;
        }
    }
    best
}

/// The slope `getStateForPlacement` makes of a straight piece placed at `pos` against a step:
/// `sturdy(pos, up)` says whether the block at `pos` has a sturdy top, `sturdy_below(pos)`
/// whether its bottom is.
pub fn slope_for(best: Shape, pos: [i32; 3], sturdy_top: impl Fn([i32; 3]) -> bool, sturdy_bottom: impl Fn([i32; 3]) -> bool) -> Shape {
    let axis = best.axes()[0];
    if mth::length_sqr(axis) != 1.0 {
        return best;
    }
    let mut out = best;
    for neg in [true, false] {
        let step = mth::containing(mth::scale(axis, if neg { -1.0 } else { 1.0 }));
        let offset = mth::ipos_add(pos, step);
        if sturdy_top(offset) && !sturdy_bottom([offset[0], offset[1] + 1, offset[2]]) {
            if out == Shape::Xo {
                out = if neg { Shape::Aw } else { Shape::Ae };
            }
            if out == Shape::Zo {
                out = if neg { Shape::An } else { Shape::As };
            }
        }
    }
    out
}

/// `ITrackBlock.getNearestTrackAxis`: the axis of `shape` nearest the look, and whether the
/// look runs against it (`AxisDirection.POSITIVE`).
pub fn nearest_axis(shape: Shape, look: V3) -> (V3, bool) {
    let mut best = shape.axes()[0];
    let mut best_diff = f64::MAX;
    for v in shape.axes() {
        for opposite in [1.0, -1.0] {
            let d = mth::distance(mth::normalize(*v), mth::scale(look, opposite));
            if !(d > best_diff) {
                best_diff = d;
                best = *v;
            }
        }
    }
    let positive = mth::dot(look, mth::normalize([best[0], 0.0, best[2]])) < 0.0;
    (best, positive)
}

/// `TrackBlockItem.select`: the selection a click on the track at `pos` makes.
pub fn select(shape: Shape, pos: [i32; 3], look: V3) -> From {
    let (best, positive) = nearest_axis(shape, look);
    let axis = mth::scale(best, if positive { -1.0 } else { 1.0 });
    From { pos, axis, normal: mth::normalize(shape.normal()), end: Shape::curve_start(pos, axis) }
}

/// `TrackPlacement.PlacementInfo`.
#[derive(Clone, Debug, Default)]
pub struct Info {
    pub curve: Option<Bezier>,
    pub valid: bool,
    pub end1_extent: i32,
    pub end2_extent: i32,
    /// `track.<key>`.
    pub message: Option<&'static str>,
    pub required_tracks: i32,
    pub has_required_tracks: bool,
    pub required_pavement: i32,
    pub has_required_pavement: bool,
    pub end1: V3,
    pub end2: V3,
    pub normal1: V3,
    pub normal2: V3,
    pub axis1: V3,
    pub axis2: V3,
    pub pos1: [i32; 3],
    pub pos2: [i32; 3],
    /// The shapes the ends' straight pieces get (`state1`, `state2`).
    pub shape1: Option<Shape>,
    pub shape2: Option<Shape>,
}

impl Info {
    fn msg(mut self, m: &'static str) -> Info {
        self.message = Some(m);
        self
    }
    fn jumbly(mut self) -> Info {
        self.curve = None;
        self
    }
}

/// What the player has to give (survival): tracks anywhere, and the off hand's pavement.
#[derive(Clone, Copy, Debug, Default)]
pub struct Stock {
    pub creative: bool,
    pub tracks: i32,
    pub pavement: i32,
}

/// The off hand's block for paving (`shouldPave`), as an id.
#[derive(Clone, Debug)]
pub struct Pave {
    pub block: String,
    /// `SlabBlock.TYPE` / wall-like (walls and girders).
    pub slab: bool,
    pub wall_like: bool,
    pub girder: bool,
}

/// `TrackPlacement.tryConnect` (the server's side when `!client`).
#[allow(clippy::too_many_arguments)]
pub fn try_connect(
    view: &dyn View,
    look: V3,
    pos2: [i32; 3],
    shape2: Shape,
    from: &From,
    girder: bool,
    maximise: bool,
    stock: Stock,
    pave: Option<&Pave>,
) -> Info {
    let mut info = Info::default();
    let (nearest, positive) = nearest_axis(shape2, look);
    let mut axis2 = mth::scale(nearest, if positive { -1.0 } else { 1.0 });
    let normal2 = mth::normalize(shape2.normal());
    let mut normed2 = mth::normalize(axis2);
    let mut end2 = Shape::curve_start(pos2, axis2);
    let pos1 = from.pos;
    let mut axis1 = from.axis;
    let mut normed1 = mth::normalize(axis1);
    let mut end1 = from.end;
    let normal1 = from.normal;
    let shape1 = view.shape(pos1);
    info.end1 = end1;
    info.end2 = end2;
    info.normal1 = normal1;
    info.normal2 = normal2;
    info.axis1 = axis1;
    info.axis2 = axis2;
    info.shape1 = shape1;
    info.shape2 = Some(shape2);

    if pos1 == pos2 {
        return info.msg("second_point");
    }
    let d = mth::ipos_sub(pos1, pos2);
    let dist_sqr = f64::from(d[0]).powi(2) + f64::from(d[1]).powi(2) + f64::from(d[2]).powi(2);
    if dist_sqr > f64::from(MAX_LENGTH * MAX_LENGTH) {
        return info.msg("too_far").jumbly();
    }
    if shape1.is_none() {
        return info.msg("original_missing");
    }
    if view.tilted(pos2) {
        return info.msg("turn_start");
    }
    if mth::dot(axis1, mth::sub(end2, end1)) < 0.0 {
        axis1 = mth::scale(axis1, -1.0);
        normed1 = mth::scale(normed1, -1.0);
        end1 = Shape::curve_start(pos1, axis1);
        info.end1 = end1;
        info.axis1 = axis1;
    }
    let mut intersect = mth::intersect_y(end1, end2, normed1, normed2);
    let parallel = intersect.is_none();
    let mut skip_curve = false;
    if (parallel && mth::dot(normed1, normed2) > 0.0) || intersect.is_some_and(|i| i[0] < 0.0 || i[1] < 0.0) {
        axis2 = mth::scale(axis2, -1.0);
        normed2 = mth::scale(normed2, -1.0);
        end2 = Shape::curve_start(pos2, axis2);
        info.end2 = end2;
        info.axis2 = axis2;
    }
    let cross2 = mth::cross(normed2, mth::UP);
    let a1 = mth::atan2(normed2[2], normed2[0]);
    let a2 = mth::atan2(normed1[2], normed1[0]);
    let angle = a1 - a2;
    let ascend = mth::sub(end2, end1)[1];
    let abs_ascend = ascend.abs();
    let slope = normal1 != normal2;
    let curve_of = |info: &Info, end1: V3, end2: V3, axis1: V3, axis2: V3| {
        let o1 = mth::scale(axis1, f64::from(info.end1_extent));
        let o2 = mth::scale(axis2, f64::from(info.end2_extent));
        Bezier {
            be_positions: [mth::ipos_add(pos1, mth::containing(o1)), mth::ipos_add(pos2, mth::containing(o2))],
            starts: [mth::add(end1, o1), mth::add(end2, o2)],
            axes: [normed1, normed2],
            normals: [normal1, normal2],
            smoothing: None,
            primary: true,
            girder,
            material: shape::ANDESITE.into(),
        }
    };
    let _ = &normed1;
    info.curve = Some(curve_of(&info, end1, end2, axis1, axis2));

    let mut dist = 0.0;
    if parallel {
        if let Some(s) = mth::intersect_y(end1, end2, normed1, cross2) {
            let t = s[0].abs();
            let u = s[1].abs();
            skip_curve = mth::equal(u, 0.0);
            if !skip_curve && s[0] < 0.0 {
                return info.msg("perpendicular").jumbly();
            }
            if skip_curve {
                dist = mth::distance(mth::center(pos1), mth::center(pos2));
                info.end1_extent = ((dist + 1.0) / mth::length(axis1)).round() as i32;
            } else {
                if !mth::equal(ascend, 0.0) || normed1[1] != 0.0 {
                    return info.msg("ascending_s_curve");
                }
                let target = if u <= 1.0 { 3.0 } else { u * 2.0 };
                if t < target {
                    return info.msg("too_sharp");
                }
                if t > target {
                    let correction = ((t - target) / mth::length(axis1)) as i32;
                    info.end1_extent = if maximise { 0 } else { correction / 2 + correction % 2 };
                    info.end2_extent = if maximise { 0 } else { correction / 2 };
                }
            }
        }
    }

    if slope {
        if !skip_curve {
            return info.msg("slope_turn");
        }
        if mth::equal(mth::dot(normal1, normal2), 0.0) {
            return info.msg("opposing_slopes");
        }
        if (axis1[1] < 0.0 || axis2[1] > 0.0) && ascend > 0.0 {
            return info.msg("leave_slope_ascending");
        }
        if (axis1[1] > 0.0 || axis2[1] < 0.0) && ascend < 0.0 {
            return info.msg("leave_slope_descending");
        }
        skip_curve = false;
        info.end1_extent = 0;
        info.end2_extent = 0;
        // `intersect` in the plane across the slope (`Axis.X`: y, z; `Axis.Z`: x, y).
        let plane_x = mth::equal(axis1[0], 0.0);
        let flat = |v: V3| if plane_x { [v[1], 0.0, v[2]] } else { [v[0], 0.0, v[1]] };
        intersect = mth::intersect_y(flat(end1), flat(end2), flat(normed1), flat(normed2));
        let Some(i) = intersect else {
            return info.msg("too_sharp").jumbly();
        };
        let dist1 = (i[0] / mth::length(axis1)).abs();
        let dist2 = (i[1] / mth::length(axis2)).abs();
        if dist1 > dist2 {
            info.end1_extent = (dist1 - dist2).round() as i32;
        }
        if dist2 > dist1 {
            info.end2_extent = (dist2 - dist1).round() as i32;
        }
        let mut turn = dist1.min(dist2);
        if i[0] < 0.0 || i[1] < 0.0 {
            return info.msg("too_sharp").jumbly();
        }
        if turn < 2.0 {
            return info.msg("too_sharp");
        }
        if turn > 2.0 && !maximise {
            info.end1_extent = (f64::from(info.end1_extent) + (turn - 2.0)) as i32;
            info.end2_extent = (f64::from(info.end2_extent) + (turn - 2.0)) as i32;
            turn = 2.0;
        }
        let _ = turn;
    }

    if skip_curve && !mth::equal(ascend, 0.0) {
        let h = info.end1_extent;
        if axis1[1] == 0.0 || !mth::equal(abs_ascend + 1.0, dist / mth::length(axis1)) {
            if axis1[1] != 0.0 && axis1[1] == -axis2[1] {
                return info.msg("ascending_s_curve");
            }
            info.end1_extent = 0;
            let min_h = (if abs_ascend < 4.0 { abs_ascend * 4.0 } else { abs_ascend * 3.0 }).max(6.0) / mth::length(axis1);
            if f64::from(h) < min_h {
                return info.msg("too_steep");
            }
            if f64::from(h) > min_h {
                let correction = (f64::from(h) - min_h) as i32;
                info.end1_extent = if maximise { 0 } else { correction / 2 + correction % 2 };
                info.end2_extent = if maximise { 0 } else { correction / 2 };
            }
            skip_curve = false;
        }
    }

    if !parallel {
        let abs_angle = ((angle * 180.0 / std::f64::consts::PI) as f32).abs();
        if abs_angle < 60.0 || abs_angle > 300.0 {
            return info.msg("turn_90").jumbly();
        }
        let Some(i) = mth::intersect_y(end1, end2, normed1, normed2) else {
            return info.msg("too_sharp").jumbly();
        };
        let (d1, d2) = (i[0].abs(), i[1].abs());
        let mut ex1 = 0.0f32;
        let mut ex2 = 0.0f32;
        if d1 > d2 {
            ex1 = ((d1 - d2) / mth::length(axis1)) as f32;
        }
        if d2 > d1 {
            ex2 = ((d2 - d1) / mth::length(axis2)) as f32;
        }
        let turn = d1.min(d2) - 0.1;
        let ninety = (abs_angle + 0.25) % 90.0 < 1.0;
        if i[0] < 0.0 || i[1] < 0.0 {
            return info.msg("too_sharp").jumbly();
        }
        let min_turn = if ninety { 7.0 } else { 3.25 };
        let fit = min_turn
            + if ninety { (abs_ascend - 3.0).max(0.0) * 2.0 } else { (abs_ascend - 1.5).max(0.0) * 1.5 };
        if turn < min_turn {
            return info.msg("too_sharp");
        }
        if turn < fit {
            return info.msg("too_steep");
        }
        if !maximise {
            ex1 = (f64::from(ex1) + (turn - fit) / mth::length(axis1)) as f32;
            ex2 = (f64::from(ex2) + (turn - fit) / mth::length(axis2)) as f32;
        }
        info.end1_extent = ex1.floor() as i32;
        info.end2_extent = ex2.floor() as i32;
    }

    info.curve = if skip_curve { None } else { Some(curve_of(&info, end1, end2, axis1, axis2)) };
    info.valid = true;
    info.pos1 = pos1;
    info.pos2 = pos2;
    info.axis1 = axis1;
    info.axis2 = axis2;
    info.required_tracks = place_tracks(view, &info, None);
    if let Some(p) = pave {
        info.required_pavement = pave_count(view, &info, p);
        info.has_required_pavement = true;
    }
    info.has_required_tracks = true;
    if !stock.creative {
        if stock.tracks < info.required_tracks {
            info.valid = false;
            info.has_required_tracks = false;
            return info.msg("not_enough_tracks").jumbly();
        }
        if stock.pavement < info.required_pavement {
            info.valid = false;
            info.has_required_pavement = false;
            return info.msg("not_enough_pavement").jumbly();
        }
    }
    info
}

/// The straight pieces `placeTracks` lays: (position, shape of the end it belongs to).
pub fn straight_pieces(info: &Info) -> Vec<([i32; 3], Shape)> {
    let mut out = Vec::new();
    for first in [true, false] {
        let extent = if first { info.end1_extent } else { info.end2_extent };
        let axis = if first { info.axis1 } else { info.axis2 };
        let pos = if first { info.pos1 } else { info.pos2 };
        let Some(mut shape) = (if first { info.shape1 } else { info.shape2 }) else { continue };
        shape = match shape {
            Shape::Te | Shape::Tw => Shape::Xo,
            Shape::Tn | Shape::Ts => Shape::Zo,
            s => s,
        };
        let n = if info.curve.is_some() { extent + 1 } else { extent };
        for i in 0..n {
            out.push((mth::ipos_add(pos, mth::containing(mth::scale(axis, f64::from(i)))), shape));
        }
    }
    out
}

/// `placeTracks(simulate = true)`'s count: the straight pieces on free blocks and the curve
/// when its ends aren't joined yet. `world` is unused here (see [`apply`]).
pub fn place_tracks(view: &dyn View, info: &Info, world: Option<()>) -> i32 {
    let _ = world;
    let mut n = straight_pieces(info).iter().filter(|(p, _)| view.replaceable(*p)).count() as i32;
    if let Some(c) = &info.curve {
        let cost = c.track_cost();
        let (t1, t2) = (c.be_positions[0], c.be_positions[1]);
        if !(view.is_track(t1) && view.is_track(t2) && view.connected(t1, t2)) {
            n += cost;
        }
    }
    n
}

/// `TrackPaver`: the blocks paving puts under the new track, with how many items each costs
/// (slabs count halves).
pub fn pave_blocks(view: &dyn View, info: &Info, p: &Pave) -> (Vec<([i32; 3], &'static str)>, i32) {
    let mut visited: std::collections::HashSet<[i32; 3]> = std::collections::HashSet::new();
    let mut out = Vec::new();
    let mut items = 0;
    for first in [true, false] {
        let extent = (if first { info.end1_extent } else { info.end2_extent }) + i32::from(info.curve.is_some());
        let axis = if first { info.axis1 } else { info.axis2 };
        let pos = if first { info.pos1 } else { info.pos2 };
        let start = mth::center([pos[0], pos[1] - 1, pos[2]]);
        let main_normal = mth::cross(axis, mth::UP);
        let nn = mth::normalize(main_normal);
        let nd = mth::normalize(axis);
        let filler = f64::from(0.45f32);
        let mut place_on: Vec<[i32; 3]> = Vec::new();
        let mut add = |p: [i32; 3]| {
            if !place_on.contains(&p) {
                place_on.push(p);
            }
        };
        for i in 0..extent {
            let main = mth::add(start, mth::scale(axis, f64::from(i)));
            add(mth::containing(mth::add(main, main_normal)));
            add(mth::containing(mth::sub(main, main_normal)));
            if !p.wall_like {
                add(mth::containing(main));
                for (cond, dir) in [(i < extent - 1, filler), (i > 0, -filler)] {
                    if cond {
                        for x in [1.0, -1.0] {
                            add(mth::containing(mth::add(mth::add(main, mth::scale(nn, x * filler)), mth::scale(nd, dir))));
                        }
                    }
                }
            }
        }
        for at in place_on {
            if visited.insert(at) && view.replaceable(at) {
                // A girder lies along its end's axis (`GirderBlock.AXIS`).
                let kind = if !p.girder {
                    "full"
                } else if axis[0] != 0.0 && axis[2] == 0.0 {
                    "x"
                } else if axis[2] != 0.0 && axis[0] == 0.0 {
                    "z"
                } else {
                    "default"
                };
                out.push((at, kind));
                items += if p.slab { 2 } else { 1 };
            }
        }
    }
    if let Some(bc) = &info.curve {
        if p.wall_like {
            if p.girder {
                items += (bc.runtime().segments + 1) / 2 * 2;
            }
        } else {
            for (at, slab_top) in pave_curve_cells(bc, p.slab) {
                if !visited.insert(at) {
                    continue;
                }
                if view.replaceable(at) {
                    out.push((at, if slab_top { "bottom" } else { "full" }));
                    items += if slab_top { 1 } else { 2 };
                }
                if slab_top {
                    let below = [at[0], at[1] - 1, at[2]];
                    if visited.insert(below) && view.replaceable(below) {
                        out.push((below, "top"));
                        items += 1;
                    }
                }
            }
        }
    }
    (out, items)
}

fn pave_count(view: &dyn View, info: &Info, p: &Pave) -> i32 {
    pave_blocks(view, info, p).1
}

/// `paveCurve`'s cells under a curve: (block, whether a bottom slab goes there).
fn pave_curve_cells(bc: &Bezier, slab: bool) -> Vec<([i32; 3], bool)> {
    let r = bc.runtime();
    let te = mth::corner(bc.be_positions[0]);
    let end1 = mth::add(mth::sub(bc.starts[0], te), [0.0, 0.1875, 0.0]);
    let end2 = mth::add(mth::sub(bc.starts[1], te), [0.0, 0.1875, 0.0]);
    let f1 = mth::add(mth::scale(bc.axes[0], r.handle_length), end1);
    let f2 = mth::add(mth::scale(bc.axes[1], r.handle_length), end2);
    let (n1, n2) = (bc.normals[0], bc.normals[1]);
    let seg = r.segments;
    let mut levels: Vec<((i32, i32), f64)> = Vec::new();
    for i in 0..seg {
        let mut t = if i == seg { 1.0 } else { i as f32 * r.step_lut[i as usize] / seg as f32 };
        t += 0.5 / seg as f32;
        let result = mth::bezier(end1, end2, f1, f2, t);
        let deriv = mth::normalize(mth::bezier_derivative(end1, end2, f1, f2, t));
        let face = if n1 == n2 { n1 } else { mth::slerp(t, n1, n2) };
        let normal = mth::normalize(mth::cross(face, deriv));
        let below = mth::add(result, mth::scale(face, -1.125));
        let r1 = mth::add(below, mth::scale(normal, f64::from(0.97f32)));
        let r2 = mth::sub(below, mth::scale(normal, f64::from(0.97f32)));
        let mid = mth::scale(mth::add(r1, r2), 0.5);
        for v in [r1, r2, mid] {
            let p = mth::containing(v);
            let key = (p[0], p[2]);
            match levels.iter_mut().find(|(k, _)| *k == key) {
                Some(e) if e.1 > v[1] => e.1 = v[1],
                Some(_) => {}
                None => levels.push((key, v[1])),
            }
        }
    }
    let base = bc.be_positions[0];
    levels
        .into_iter()
        .map(|((x, z), y)| {
            let floor = y.floor() as i32;
            let slab_top = slab && y - f64::from(floor) >= 0.5;
            ([x + base[0], floor + base[1] + i32::from(slab_top), z + base[2]], slab_top)
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------
// The server's side.

fn water_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    let Some(f) = level.fluid_state(host, pos) else { return false };
    let water = host.block_state_id("minecraft:water").and_then(|s| host.state_fluid_state(s));
    water.is_some_and(|w| f.fluid == w.fluid && f.source)
}

/// Sets the track at `pos` (`ProperWaterloggedBlock.withWater`).
pub fn set_track(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], shape: Shape, turn: bool) -> bool {
    let water = water_at(&*host, level, pos);
    let Some(state) = track_state(&*host, shape, turn, water) else { return false };
    level.set_block(host, pos, state, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS).is_ok()
}

/// `placeTracks(simulate = false)`: lays the straight pieces (crossing what they meet,
/// `TrackBlock.overlay`), turns the curve's ends into block-entity tracks and joins them.
pub fn apply(host: &mut dyn ServerHost, level: LevelRef, info: &Info) {
    for (pos, shape) in straight_pieces(info) {
        let view = LevelView { host: &*host, level };
        let existing = view.shape(pos);
        let free = view.replaceable(pos);
        let placed = match existing {
            Some(e) => Shape::overlay(e, shape).unwrap_or(e),
            None => shape,
        };
        if existing.is_some() || free {
            // A track there keeps its block entity (`turn`) as it was.
            let turn = existing.is_some()
                && level
                    .block_state(&*host, pos)
                    .and_then(|s| host.block_state_string(s))
                    .is_some_and(|s| s.contains("turn=true"));
            set_track(host, level, pos, placed, turn);
        }
    }
    let Some(curve) = &info.curve else { return };
    for (i, target) in curve.be_positions.into_iter().enumerate() {
        let view = LevelView { host: &*host, level };
        let shape = view
            .shape(target)
            .or(if i == 0 { info.shape1 } else { info.shape2 })
            .unwrap_or(Shape::Zo);
        set_track(host, level, target, shape, true);
    }
    super::block::add_connection(host, level, curve.clone());
    super::block::add_connection(host, level, curve.secondary());
}

/// Paves under the new track (`paveTracks(simulate = false)`).
pub fn apply_pave(host: &mut dyn ServerHost, level: LevelRef, info: &Info, p: &Pave) {
    let cells = {
        let view = LevelView { host: &*host, level };
        pave_blocks(&view, info, p).0
    };
    for (at, kind) in cells {
        let id = if p.slab {
            format!("{}[type={}]", p.block, if kind == "full" { "double" } else { kind })
        } else if p.girder && (kind == "x" || kind == "z") {
            // A girder along the straight piece (`GirderBlock` with its axis and side set).
            format!("{}[top=false,bottom=false,{kind}=true]", p.block)
        } else {
            p.block.clone()
        };
        let state = host.block_state_id(&id).or_else(|| host.block_state_id(&p.block));
        if let Some(state) = state {
            let _ = level.set_block(host, at, state, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
        }
    }
}

/// The off hand's paving block, if it paves (`shouldPave`: a block item outside
/// `create:invalid_for_track_paving`, with a block that has collision and no block entity).
pub fn pave_of(host: &dyn Host, offhand: Option<&ItemStack>) -> Option<Pave> {
    let stack = offhand?;
    let id = stack.item().id(host);
    let state = host.block_state_id(&id)?;
    let full = host.block_state_string(state)?;
    let girder = id == GIRDER;
    let wall_like = girder || host.block_in_tag(state.block(), "minecraft:walls") == Some(true);
    let slab = full.contains("type=bottom") && host.block_in_tag(state.block(), "minecraft:slabs") == Some(true);
    if id == TRACK || host.block_states().replaceable(state) == Some(true) {
        return None;
    }
    Some(Pave { block: id, slab, wall_like, girder })
}

fn action_bar(host: &mut dyn ServerHost, player: PlayerRef, key: &str) {
    let _ = player.action_bar(host, Text::translate(format!("create.{key}"), Vec::new()));
}

/// The track item's server use on a block (`TrackBlockItem.useOn`). None leaves the click to the
/// item's own placement.
pub fn use_on(host: &mut dyn ServerHost, event: &mod_api::UseOnEvent<'_>) -> Option<InteractionResult> {
    if event.hand == Hand::Off {
        return None;
    }
    let player = host.player(event.player)?;
    let level = player.level(&*host)?;
    let look = player.entity().view_vector(&*host)?;
    let sneaking = player.entity().is_shift_key_down(&*host).unwrap_or(false);
    let from = From::of_stack(event.stack);
    let mut pos = event.pos;
    let clicked = LevelView { host: &*host, level }.shape(pos);
    let Some(from) = from else {
        let Some(shape) = clicked else { return None };
        if shape.is_junction() {
            action_bar(host, player, "track.junction_start");
            return Some(InteractionResult::Success);
        }
        if (LevelView { host: &*host, level }).tilted(pos) {
            action_bar(host, player, "track.turn_start");
            return Some(InteractionResult::Success);
        }
        let selected = with_from(event.stack, Some(select(shape, pos, look)));
        set_hand(host, event.player, Hand::Main, &selected);
        let at = mth::center(pos);
        let _ = level.play_sound(host, "minecraft:entity.item_frame.add_item", at, mod_api::SoundSource::Blocks, 0.75, 1.0);
        return Some(InteractionResult::Success);
    };
    if sneaking {
        clear(host, player, event.stack);
        return Some(InteractionResult::Success);
    }
    let shape2 = match clicked {
        Some(s) => s,
        None => {
            let view = LevelView { host: &*host, level };
            if !view.replaceable(pos) {
                pos = mth::ipos_add(pos, event.face);
            }
            if !view.replaceable(pos) || view.is_track([pos[0], pos[1] - 1, pos[2]]) {
                return Some(InteractionResult::Fail);
            }
            placement_shape(host, level, pos, look)
        }
    };
    let extend = take_extend(event.player);
    let offhand = mod_api::LivingRef::new(player.entity()).hand_item(&*host, Hand::Off);
    let girder = offhand.as_ref().is_some_and(|s| s.item().id(&*host) == GIRDER);
    let pave = pave_of(&*host, offhand.as_ref());
    let stock = stock_of(host, player, pave.as_ref());
    let info = {
        let view = LevelView { host: &*host, level };
        try_connect(&view, look, pos, shape2, &from, girder, extend, stock, pave.as_ref())
    };
    if let Some(m) = info.message {
        action_bar(host, player, &format!("track.{m}"));
    }
    if !info.valid {
        if let Some(at) = player.entity().position(&*host) {
            crate::fx::play(host, level, crate::fx::sounds::DENY, at, 1.0, 1.0);
        }
        return Some(InteractionResult::Fail);
    }
    if let Some(p) = &pave {
        apply_pave(host, level, &info, p);
    }
    apply(host, level, &info);
    if !stock.creative {
        take_items(host, player, info.required_tracks, pave.as_ref().map(|p| (p.block.as_str(), info.required_pavement)));
    }
    // The selection goes once the track is laid.
    if let Some(held) = mod_api::LivingRef::new(player.entity()).hand_item(&*host, Hand::Main)
        && held.item().id(&*host) == TRACK
    {
        let cleared = with_from(&held, None);
        set_hand(host, event.player, Hand::Main, &cleared);
    }
    let at = mth::center(pos);
    let _ = level.play_sound(host, "minecraft:block.metal.place", at, mod_api::SoundSource::Blocks, 1.0, 0.8);
    Some(InteractionResult::Success)
}

/// `TrackBlockItem.clearSelection`.
pub fn clear(host: &mut dyn ServerHost, player: PlayerRef, stack: &ItemStack) {
    action_bar(host, player, "track.selection_cleared");
    let cleared = with_from(stack, None);
    set_hand(host, player.uuid(), Hand::Main, &cleared);
}

/// The full placement shape for a new track at `pos` (look, then the slope a step makes).
pub fn placement_shape(host: &dyn Host, level: LevelRef, pos: [i32; 3], look: V3) -> Shape {
    let yaw = (-look[0]).atan2(look[2]).to_degrees() as f32;
    let best = shape_by_look(look, yaw);
    // A track is no step (the host's sturdiness says yes for it).
    let sturdy = |p: [i32; 3], face: mod_api::BlockFace| {
        level.block_state(host, p).and_then(|s| shape_of(host, s)).is_none()
            && level.block_face_sturdy(host, p, face, mod_api::SupportType::Full) == Some(true)
    };
    slope_for(best, pos, |p| sturdy(p, mod_api::BlockFace::Up), |p| sturdy(p, mod_api::BlockFace::Down))
}

fn set_hand(host: &mut dyn ServerHost, player: u128, hand: Hand, stack: &ItemStack) {
    let place = ItemPlace::PlayerHand { player, hand };
    let want = stack.clone();
    let _ = host.transaction(|host, tx| {
        if place.edit(host, tx, |s| *s = want.clone()) { Ok(()) } else { Err(()) }
    });
}

/// What the player holds to pay with.
pub fn stock_of(host: &mut dyn ServerHost, player: PlayerRef, pave: Option<&Pave>) -> Stock {
    let creative = player.is_creative(&*host).unwrap_or(false);
    let mut stock = Stock { creative, ..Stock::default() };
    for place in slots(host, player) {
        if let Some(s) = place.stack(host) {
            let id = s.item().id(&*host);
            if id == TRACK {
                stock.tracks += s.count() as i32;
            } else if pave.is_some_and(|p| p.block == id) {
                stock.pavement += s.count() as i32;
            }
        }
    }
    stock
}

/// The inventory in `tryConnect`'s order: the main slots but the selected one, the selected
/// one, then the off hand.
fn slots(host: &dyn Host, player: PlayerRef) -> Vec<ItemPlace> {
    let uuid = player.uuid();
    let selected = player.selected_slot(host).unwrap_or(0) as i32;
    let mut out: Vec<ItemPlace> = (0..36i32)
        .filter(|s| *s != selected)
        .map(|slot| ItemPlace::PlayerSlot { player: uuid, slot })
        .collect();
    out.push(ItemPlace::PlayerSlot { player: uuid, slot: selected });
    out.push(ItemPlace::PlayerHand { player: uuid, hand: Hand::Off });
    out
}

fn take_items(host: &mut dyn ServerHost, player: PlayerRef, tracks: i32, pave: Option<(&str, i32)>) {
    let mut tracks_left = tracks;
    let mut pave_left = pave.map_or(0, |p| p.1);
    for place in slots(host, player) {
        let Some(s) = place.stack(host) else { continue };
        let id = s.item().id(&*host);
        let want = if id == TRACK {
            &mut tracks_left
        } else if pave.is_some_and(|p| p.0 == id) {
            &mut pave_left
        } else {
            continue;
        };
        let n = (*want).min(s.count() as i32);
        if n <= 0 {
            continue;
        }
        let res = ItemResource::of(&s);
        let taken = host.transaction(|host, tx| Ok::<u32, ()>(place.extract(host, tx, &res, n as u32))).unwrap_or(0);
        *want -= taken as i32;
    }
}

/// The track item's part: connecting on a use, and the slope a step makes on placement.
pub struct TrackItem;

#[mod_api::horizon_part]
impl mod_api::ItemPart for TrackItem {
    fn use_on(&self, host: mod_api::HostSide, event: &mut mod_api::UseOnEvent<'_>) -> Option<InteractionResult> {
        match host {
            mod_api::HostSide::Server(host) => use_on(host, event),
            mod_api::HostSide::Client(host) => {
                // The server decides; the client only keeps the click from placing a block.
                if event.hand == Hand::Off {
                    return None;
                }
                let level = host.level(&host.dimension())?;
                let on_track = LevelView { host: &*host, level }.shape(event.pos).is_some();
                (From::of_stack(event.stack).is_some() || on_track).then_some(InteractionResult::Success)
            }
        }
    }

    /// `getStateForPlacement`'s step check: a straight track against a sturdy step slopes.
    fn on_block_placed_by(&self, host: &mut dyn ServerHost, event: &mut mod_api::OnBlockPlacedByEvent<'_>) {
        let Some(player) = event.placer else { return };
        let Some(level) = host.player(player.uuid()).and_then(|p| p.level(&*host)) else { return };
        let Some(shape) = shape_of(&*host, event.state) else { return };
        if shape != Shape::Xo && shape != Shape::Zo {
            return;
        }
        let Some(look) = player.entity().view_vector(&*host) else { return };
        let sloped = placement_shape(&*host, level, event.pos, look);
        if sloped != shape && sloped.axes()[0][0].abs() == shape.axes()[0][0].abs() {
            set_track(host, level, event.pos, sloped, false);
        }
    }
}

static EXTEND: std::sync::Mutex<Vec<u128>> = std::sync::Mutex::new(Vec::new());

/// `PlaceExtendedCurvePacket`: the next connection of this player maximises its turn.
pub fn set_extend(player: u128) {
    let mut e = EXTEND.lock().unwrap();
    if !e.contains(&player) {
        e.push(player);
    }
}

fn take_extend(player: u128) -> bool {
    let mut e = EXTEND.lock().unwrap();
    let had = e.contains(&player);
    e.retain(|p| *p != player);
    had
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A flat world of free blocks with tracks where told.
    struct Flat(Vec<([i32; 3], Shape)>);

    impl View for Flat {
        fn shape(&self, pos: [i32; 3]) -> Option<Shape> {
            self.0.iter().find(|(p, _)| *p == pos).map(|(_, s)| *s)
        }
        fn tilted(&self, _: [i32; 3]) -> bool {
            false
        }
        fn replaceable(&self, pos: [i32; 3]) -> bool {
            self.shape(pos).is_none()
        }
        fn connected(&self, _: [i32; 3], _: [i32; 3]) -> bool {
            false
        }
    }

    const CREATIVE: Stock = Stock { creative: true, tracks: 0, pavement: 0 };

    /// A track along x at the origin, selected looking east; then a track along z 10 east and 10
    /// south, clicked looking south: a 90° turn.
    #[test]
    fn right_angle_turn() {
        let world = Flat(vec![([0, 0, 0], Shape::Xo), ([10, 0, 10], Shape::Zo)]);
        let from = select(Shape::Xo, [0, 0, 0], [1.0, 0.0, 0.0]);
        assert_eq!(from.axis, [1.0, 0.0, 0.0]);
        let info = try_connect(&world, [0.0, 0.0, 1.0], [10, 0, 10], Shape::Zo, &from, false, false, CREATIVE, None);
        assert!(info.valid, "{:?}", info.message);
        let c = info.curve.expect("a curve");
        // Both arms are 10 long: the turn keeps the largest radius that fits (7) and the rest
        // becomes straight track (`turnSize - turnSizeToFitAscend`).
        assert_eq!(info.end1_extent, info.end2_extent);
        assert!(c.runtime().radius >= 7.0);
    }

    /// Too close for a 90° turn (it needs a radius of 7).
    #[test]
    fn too_sharp() {
        let world = Flat(vec![([0, 0, 0], Shape::Xo), ([4, 0, 4], Shape::Zo)]);
        let from = select(Shape::Xo, [0, 0, 0], [1.0, 0.0, 0.0]);
        let info = try_connect(&world, [0.0, 0.0, 1.0], [4, 0, 4], Shape::Zo, &from, false, false, CREATIVE, None);
        assert!(!info.valid);
        assert_eq!(info.message, Some("too_sharp"));
    }

    /// A straight line: no curve, one piece per block in between and the end (`end1Extent`).
    #[test]
    fn straight_line() {
        let world = Flat(vec![([0, 0, 0], Shape::Xo)]);
        let from = select(Shape::Xo, [0, 0, 0], [1.0, 0.0, 0.0]);
        let info = try_connect(&world, [1.0, 0.0, 0.0], [6, 0, 0], Shape::Xo, &from, false, false, CREATIVE, None);
        assert!(info.valid, "{:?}", info.message);
        assert!(info.curve.is_none());
        // Centres 6 apart: round((6 + 1) / 1) = 7 pieces from the first track, which is there.
        assert_eq!(info.end1_extent, 7);
        assert_eq!(info.required_tracks, 6);
    }

    #[test]
    fn not_enough_tracks_in_survival() {
        let world = Flat(vec![([0, 0, 0], Shape::Xo), ([10, 0, 10], Shape::Zo)]);
        let from = select(Shape::Xo, [0, 0, 0], [1.0, 0.0, 0.0]);
        let stock = Stock { creative: false, tracks: 3, pavement: 0 };
        let info = try_connect(&world, [0.0, 0.0, 1.0], [10, 0, 10], Shape::Zo, &from, false, false, stock, None);
        assert!(!info.valid);
        assert_eq!(info.message, Some("not_enough_tracks"));
    }

    #[test]
    fn look_picks_shape() {
        assert_eq!(shape_by_look([0.0, 0.0, 1.0], 0.0), Shape::Zo);
        assert_eq!(shape_by_look([1.0, 0.0, 0.0], -90.0), Shape::Xo);
        assert_eq!(shape_by_look([0.7, 0.0, 0.7], -45.0), Shape::Pd);
        assert_eq!(shape_by_look([-0.7, 0.0, 0.7], 45.0), Shape::Nd);
    }
}
