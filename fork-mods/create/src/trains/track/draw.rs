//! Drawing curves (`TrackRenderer`, `BezierConnection.SegmentAngles` / `GirderAngles`): each
//! segment of a primary curve is a tie and two rail pieces (and girder beams), placed by a pose
//! of translate, yaw, pitch, roll, translate, scale, drawn from the track block entity.

use mod_api::{BlockEntityDrawContext, ClientHost, LevelRef, LightLayer, TerrainModelOptions};

use super::mth::{self, V3};
use super::shape::Bezier;
use crate::kinetics::geometry::Dir;

/// The partial models (`AllPartialModels.TRACK_*`, `GIRDER_SEGMENT_*`), drawn unturned.
pub const PARTS: &[crate::features::Part] = &[
    ("track_tie", "create:block/track/tie", Dir::Up),
    ("track_segment_left", "create:block/track/segment_left", Dir::Up),
    ("track_segment_right", "create:block/track/segment_right", Dir::Up),
    ("girder_segment_top", "create:block/metal_girder/segment_top", Dir::Up),
    ("girder_segment_middle", "create:block/metal_girder/segment_middle", Dir::Up),
    ("girder_segment_bottom", "create:block/metal_girder/segment_bottom", Dir::Up),
];

/// One step of a pose (`TransformStack`): angles in radians.
#[derive(Clone, Copy, Debug)]
pub enum Op {
    T(V3),
    Ry(f32),
    Rx(f32),
    Rz(f32),
    S(V3),
}

pub type Pose = Vec<Op>;

/// `TrackRenderer.getModelAngles`: (pitch, yaw, roll) that turn a part lying along +z to `diff`
/// with its up towards `normal`.
pub fn model_angles(normal: V3, diff: V3) -> V3 {
    let (dx, dy, dz) = (diff[0], diff[1], diff[2]);
    let len = f64::from(((dx * dx + dz * dz) as f32).sqrt());
    let yaw = mth::atan2(dx, dz);
    let pitch = mth::atan2(len, dy) - std::f64::consts::FRAC_PI_2;
    let deg = |r: f64| f64::from((r * 180.0 / std::f64::consts::PI) as f32);
    let ypn = rotate_x(mth::UP, deg(pitch));
    let ypn = mth::rotate_y(ypn, deg(yaw));
    let mut signum = mth::dot(ypn, normal).signum();
    if signum.abs() < 0.5 {
        signum = if mth::distance_sqr(ypn, normal) < 0.5 { -1.0 } else { 1.0 };
    }
    let dot = mth::dot(mth::normalize(mth::cross(diff, normal)), ypn);
    let roll = dot.clamp(-1.0, 1.0).acos() * signum;
    [pitch, yaw, roll]
}

/// `VecHelper.rotate(vec, deg, Axis.X)`.
pub fn rotate_x(v: V3, deg: f64) -> V3 {
    if deg == 0.0 {
        return v;
    }
    let angle = (deg / 180.0 * std::f64::consts::PI) as f32;
    let sin = f64::from(mth::msin(f64::from(angle)));
    let cos = f64::from(mth::mcos(f64::from(angle)));
    [v[0], v[1] * cos - v[2] * sin, v[2] * cos + v[1] * sin]
}

/// A curve's segment poses (`SegmentAngles`), relative to its first block's corner: index 0 is
/// unused, as in Create.
pub struct Segments {
    pub tie: Vec<Pose>,
    pub rails: Vec<[Pose; 2]>,
    /// Where each segment takes its light from, relative to the first block.
    pub light: Vec<[i32; 3]>,
}

pub fn segments(bc: &Bezier) -> Segments {
    let segs = bc.segments();
    let count = segs.len().saturating_sub(1);
    let mut out = Segments { tie: vec![Vec::new(); count + 1], rails: vec![[Vec::new(), Vec::new()]; count + 1], light: vec![[0; 3]; count + 1] };
    let mut previous: Option<[V3; 2]> = None;
    let s = f64::from(0.965f32);
    for seg in &segs {
        let i = seg.index as usize;
        let end = i == 0 || i == count;
        let rails = [mth::add(seg.position, mth::scale(seg.normal, s)), mth::sub(seg.position, mth::scale(seg.normal, s))];
        let middle = mth::scale(mth::add(rails[0], rails[1]), 0.5);
        let Some(prev) = previous else {
            previous = Some(rails);
            continue;
        };
        let prev_middle = mth::scale(mth::add(prev[0], prev[1]), 0.5);
        let angles = model_angles(seg.normal, mth::sub(middle, prev_middle));
        out.light[i] = mth::containing(middle);
        out.tie[i] = vec![
            Op::T(prev_middle),
            Op::Ry(angles[1] as f32),
            Op::Rx(angles[0] as f32),
            Op::Rz(angles[2] as f32),
            Op::T([-0.5, -0.12890625, 0.0]),
        ];
        let scale = if end { 2.2f32 } else { 2.1 };
        // `Iterate.trueAndFalse`: the first rail (left) then the second.
        for k in 0..2 {
            let rail = rails[k];
            let prev_i = prev[k];
            let diff = mth::sub(rail, prev_i);
            let a = model_angles(seg.normal, diff);
            out.rails[i][k] = vec![
                Op::T(prev_i),
                Op::Ry(a[1] as f32),
                Op::Rx(a[0] as f32),
                Op::Rz(a[2] as f32),
                Op::T([0.0, -0.12890625, -0.03125]),
                Op::S([1.0, 1.0, f64::from(mth::length(diff) as f32 * scale)]),
            ];
        }
        previous = Some(rails);
    }
    out
}

/// A curve's girder poses (`GirderAngles`): per segment, for each side (left, right), the beam
/// and its caps (top, bottom).
pub struct Girders {
    pub beams: Vec<[Pose; 2]>,
    pub caps: Vec<[[Pose; 2]; 2]>,
    pub light: Vec<[i32; 3]>,
}

pub fn girders(bc: &Bezier) -> Girders {
    let segs = bc.segments();
    let count = segs.len().saturating_sub(1);
    let empty = || [Vec::new(), Vec::new()];
    let mut out = Girders {
        beams: vec![empty(); count + 1],
        caps: vec![[empty(), empty()]; count + 1],
        light: vec![[0; 3]; count + 1],
    };
    // offsets[top][side]
    let mut previous: Option<[[V3; 2]; 2]> = None;
    let s965 = f64::from(0.965f32);
    for seg in &segs {
        let i = seg.index as usize;
        let end = i == 0 || i == count;
        let left = mth::add(seg.position, mth::scale(seg.normal, s965));
        let right = mth::sub(seg.position, mth::scale(seg.normal, s965));
        let up = mth::cross(mth::normalize(seg.derivative), seg.normal);
        let first_off = mth::scale(up, -0.5);
        let second_off = mth::scale(up, -0.625);
        let left_top = mth::add(mth::add(seg.position, seg.normal), first_off);
        let right_top = mth::add(mth::sub(seg.position, seg.normal), first_off);
        let left_bottom = mth::add(left_top, second_off);
        let right_bottom = mth::add(right_top, second_off);
        out.light[i] = mth::containing(mth::scale(mth::add(left, right), 0.5));
        let offsets = [[left_top, right_top], [left_bottom, right_bottom]];
        let Some(prev) = previous else {
            previous = Some(offsets);
            continue;
        };
        let scale = if end { 2.3f32 } else { 2.2 };
        let lift = 0.125f32 + (if seg.index % 2 == 0 { 1.0 } else { -1.0 }) / 2048.0 - 9.765625e-4;
        for side in 0..2 {
            let current = mth::scale(mth::add(offsets[0][side], offsets[1][side]), 0.5);
            let before = mth::scale(mth::add(prev[0][side], prev[1][side]), 0.5);
            let diff = mth::sub(current, before);
            let a = model_angles(seg.normal, diff);
            out.beams[i][side] = vec![
                Op::T(before),
                Op::Ry(a[1] as f32),
                Op::Rx(a[0] as f32),
                Op::Rz(a[2] as f32),
                Op::T([0.0, f64::from(lift), -0.03125]),
                Op::S([1.0, 1.0, f64::from(mth::length(diff) as f32 * scale)]),
            ];
            for top in 0..2 {
                let cur = offsets[top][side];
                let pre = prev[top][side];
                let diff = mth::sub(cur, pre);
                let a = model_angles(seg.normal, diff);
                out.caps[i][top][side] = vec![
                    Op::T(pre),
                    Op::Ry(a[1] as f32),
                    Op::Rx(a[0] as f32),
                    Op::Rz(a[2] as f32),
                    Op::T([0.0, f64::from(lift), -0.03125]),
                    Op::S([1.0, 1.0, f64::from(mth::length(diff) as f32 * scale)]),
                ];
            }
        }
        previous = Some(offsets);
    }
    out
}

fn apply(draw: &mut dyn BlockEntityDrawContext, pose: &Pose) {
    let f = |v: V3| [v[0] as f32, v[1] as f32, v[2] as f32];
    for op in pose {
        match *op {
            Op::T(v) => draw.translate(f(v)),
            Op::Ry(r) => draw.rotate_about([0.0, 1.0, 0.0], r.to_degrees(), [0.0; 3]),
            Op::Rx(r) => draw.rotate_about([1.0, 0.0, 0.0], r.to_degrees(), [0.0; 3]),
            Op::Rz(r) => draw.rotate_about([0.0, 0.0, 1.0], r.to_degrees(), [0.0; 3]),
            Op::S(v) => draw.scale(f(v)),
        }
    }
}

fn light_at(host: &dyn ClientHost, level: Option<LevelRef>, pos: [i32; 3]) -> Option<u32> {
    let level = level?;
    let sky = level.brightness(host, LightLayer::Sky, pos)?.clamp(0, 15) as u32;
    let block = level.brightness(host, LightLayer::Block, pos)?.clamp(0, 15) as u32;
    Some((sky * 16) | ((block * 16) << 8))
}

fn part(host: &dyn ClientHost, name: &str) -> Option<mod_api::ModelRef> {
    let _ = host;
    crate::features::shared().models.get(name, Dir::Up)
}

fn draw_part(draw: &mut dyn BlockEntityDrawContext, model: Option<mod_api::ModelRef>, pose: &Pose) {
    let Some(model) = model else { return };
    if pose.is_empty() {
        return;
    }
    draw.push();
    apply(draw, pose);
    let _ = draw.terrain_model(model, TerrainModelOptions::default());
    draw.pop();
}

/// `TrackRenderer.renderBezierTurn`: a primary curve, drawn from its first block (the block
/// entity's own pose origin).
pub fn curve(host: &dyn ClientHost, bc: &Bezier, draw: &mut dyn BlockEntityDrawContext) {
    if !bc.primary {
        return;
    }
    let level = host.level(host.dimension());
    let origin = bc.be_positions[0];
    let own = draw.light();
    if bc.girder {
        let g = girders(bc);
        let (top, mid, bottom) =
            (part(host, "girder_segment_top"), part(host, "girder_segment_middle"), part(host, "girder_segment_bottom"));
        for i in 1..g.beams.len() {
            draw.set_light(light_at(host, level, mth::ipos_add(g.light[i], origin)).unwrap_or(own));
            for side in 0..2 {
                draw_part(draw, mid, &g.beams[i][side]);
                draw_part(draw, top, &g.caps[i][0][side]);
                draw_part(draw, bottom, &g.caps[i][1][side]);
            }
        }
    }
    let s = segments(bc);
    let (tie, left, right) =
        (part(host, "track_tie"), part(host, "track_segment_left"), part(host, "track_segment_right"));
    for i in 1..s.tie.len() {
        draw.set_light(light_at(host, level, mth::ipos_add(s.light[i], origin)).unwrap_or(own));
        draw_part(draw, tie, &s.tie[i]);
        draw_part(draw, left, &s.rails[i][0]);
        draw_part(draw, right, &s.rails[i][1]);
    }
    draw.set_light(own);
}

/// A 4×4 affine pose for picking (row-major 3×4), built from the same ops.
pub fn matrix(pose: &Pose) -> [[f64; 4]; 3] {
    let mut m = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]];
    let mul = |m: &[[f64; 4]; 3], n: [[f64; 4]; 3]| {
        let mut o = [[0.0; 4]; 3];
        for r in 0..3 {
            for c in 0..4 {
                o[r][c] = (0..3).map(|k| m[r][k] * n[k][c]).sum::<f64>() + if c == 3 { m[r][3] } else { 0.0 };
            }
        }
        o
    };
    for op in pose {
        let n = match *op {
            Op::T(v) => [[1.0, 0.0, 0.0, v[0]], [0.0, 1.0, 0.0, v[1]], [0.0, 0.0, 1.0, v[2]]],
            Op::S(v) => [[v[0], 0.0, 0.0, 0.0], [0.0, v[1], 0.0, 0.0], [0.0, 0.0, v[2], 0.0]],
            Op::Ry(r) => {
                let (s, c) = (f64::from(r).sin(), f64::from(r).cos());
                [[c, 0.0, s, 0.0], [0.0, 1.0, 0.0, 0.0], [-s, 0.0, c, 0.0]]
            }
            Op::Rx(r) => {
                let (s, c) = (f64::from(r).sin(), f64::from(r).cos());
                [[1.0, 0.0, 0.0, 0.0], [0.0, c, -s, 0.0], [0.0, s, c, 0.0]]
            }
            Op::Rz(r) => {
                let (s, c) = (f64::from(r).sin(), f64::from(r).cos());
                [[c, -s, 0.0, 0.0], [s, c, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]]
            }
        };
        m = mul(&m, n);
    }
    m
}

pub fn transform(m: &[[f64; 4]; 3], v: V3) -> V3 {
    [0, 1, 2].map(|r| m[r][0] * v[0] + m[r][1] * v[1] + m[r][2] * v[2] + m[r][3])
}
