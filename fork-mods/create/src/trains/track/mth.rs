//! Java's `Mth` and `Vec3` arithmetic the track code needs, in Java's float/double order, so curve
//! lengths, segment counts and item costs come out as in Create.

use std::sync::OnceLock;

pub type V3 = [f64; 3];

pub const ZERO: V3 = [0.0; 3];
pub const UP: V3 = [0.0, 1.0, 0.0];

pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn scale(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
pub fn mul(a: V3, b: V3) -> V3 {
    [a[0] * b[0], a[1] * b[1], a[2] * b[2]]
}
pub fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
/// `Vec3.cross`.
pub fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn length_sqr(a: V3) -> f64 {
    dot(a, a)
}
pub fn length(a: V3) -> f64 {
    length_sqr(a).sqrt()
}
pub fn distance(a: V3, b: V3) -> f64 {
    length(sub(a, b))
}
pub fn distance_sqr(a: V3, b: V3) -> f64 {
    length_sqr(sub(a, b))
}
/// `Vec3.normalize`: zero below 1e-5 (a float constant).
pub fn normalize(a: V3) -> V3 {
    let d = length(a);
    if d < f64::from(1.0e-5f32) { ZERO } else { [a[0] / d, a[1] / d, a[2] / d] }
}
/// `Vec3.atLowerCornerOf`.
pub fn corner(p: [i32; 3]) -> V3 {
    [f64::from(p[0]), f64::from(p[1]), f64::from(p[2])]
}
/// `VecHelper.getCenterOf`.
pub fn center(p: [i32; 3]) -> V3 {
    add(corner(p), [0.5, 0.5, 0.5])
}
/// `Vec3.atBottomCenterOf`.
pub fn bottom_center(p: [i32; 3]) -> V3 {
    add(corner(p), [0.5, 0.0, 0.5])
}
/// `BlockPos.containing`.
pub fn containing(v: V3) -> [i32; 3] {
    [v[0].floor() as i32, v[1].floor() as i32, v[2].floor() as i32]
}
pub fn ipos_add(a: [i32; 3], b: [i32; 3]) -> [i32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn ipos_sub(a: [i32; 3], b: [i32; 3]) -> [i32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
/// `Vec3.closerThan`.
pub fn closer_than(a: V3, b: V3, d: f64) -> bool {
    distance_sqr(a, b) < d * d
}

/// `Mth.equal` for doubles.
pub fn equal(a: f64, b: f64) -> bool {
    (b - a).abs() < f64::from(1.0e-5f32)
}

const SCALE: f64 = 10430.378350470453;

fn sine_table() -> &'static [f32] {
    static SINE: OnceLock<Box<[f32]>> = OnceLock::new();
    SINE.get_or_init(|| (0..65536).map(|i| (i as f64 / SCALE).sin() as f32).collect())
}

/// `Mth.sin`.
pub fn msin(angle: f64) -> f32 {
    sine_table()[((angle * SCALE) as i64 & 65535) as usize]
}
/// `Mth.cos`.
pub fn mcos(angle: f64) -> f32 {
    sine_table()[((angle * SCALE + 16384.0) as i64 & 65535) as usize]
}

/// `Mth.atan2`: vanilla's table-driven arctangent.
pub fn atan2(mut y: f64, mut x: f64) -> f64 {
    static TABLES: OnceLock<(Vec<f64>, Vec<f64>)> = OnceLock::new();
    let (asin, cos) = TABLES.get_or_init(|| {
        (0..257)
            .map(|i| {
                let a = (f64::from(i) / 256.0).asin();
                (a, a.cos())
            })
            .unzip()
    });
    let frac_bias = f64::from_bits(4_805_340_802_404_319_232);
    let d2 = x * x + y * y;
    if d2.is_nan() {
        return f64::NAN;
    }
    let negative_y = y < 0.0;
    if negative_y {
        y = -y;
    }
    let negative_x = x < 0.0;
    if negative_x {
        x = -x;
    }
    let steep = y > x;
    if steep {
        std::mem::swap(&mut x, &mut y);
    }
    let half = 0.5 * d2;
    let mut r = f64::from_bits((6_910_469_410_427_058_090i64 - (d2.to_bits() as i64 >> 1)) as u64);
    r *= 1.5 - half * r * r;
    x *= r;
    y *= r;
    let yp = frac_bias + y;
    let index = yp.to_bits() as i32 as usize;
    let s_phi = yp - frac_bias;
    let sd = y * cos[index] - x * s_phi;
    let mut theta = asin[index] + (6.0 + sd * sd) * sd * 0.166_666_666_666_666_66;
    if steep {
        theta = std::f64::consts::FRAC_PI_2 - theta;
    }
    if negative_x {
        theta = std::f64::consts::PI - theta;
    }
    if negative_y {
        theta = -theta;
    }
    theta
}

/// `VecHelper.lerp` (float progress).
pub fn lerp(p: f32, from: V3, to: V3) -> V3 {
    add(from, scale(sub(to, from), f64::from(p)))
}

/// `VecHelper.slerp`, as Create has it (the first weight is `sin(1 - p) * theta`).
pub fn slerp(p: f32, from: V3, to: V3) -> V3 {
    let theta = dot(from, to).acos();
    let a = scale(from, f64::from(msin(f64::from(1.0 - p))) * theta);
    let b = scale(to, f64::from(msin(theta * f64::from(p))));
    scale(add(a, b), f64::from(1.0f32 / msin(f64::from(theta as f32))))
}

/// `VecHelper.bezier`: `p1`, `p2` the ends, `q1`, `q2` their handles.
pub fn bezier(p1: V3, p2: V3, q1: V3, q2: V3, t: f32) -> V3 {
    let v1 = lerp(t, p1, q1);
    let v2 = lerp(t, q1, q2);
    let v3 = lerp(t, q2, p2);
    let inner1 = lerp(t, v1, v2);
    let inner2 = lerp(t, v2, v3);
    lerp(t, inner1, inner2)
}

/// `VecHelper.bezierDerivative`.
pub fn bezier_derivative(p1: V3, p2: V3, q1: V3, q2: V3, t: f32) -> V3 {
    let a = scale(p1, f64::from(-3.0 * t * t + 6.0 * t - 3.0));
    let b = scale(q1, f64::from(9.0 * t * t - 12.0 * t + 3.0));
    let c = scale(q2, f64::from(-9.0 * t * t + 6.0 * t));
    let d = scale(p2, f64::from(3.0 * t * t));
    add(add(add(a, b), c), d)
}

/// `VecHelper.intersect` in the plane normal to Y: the distances along `r` from `p1` and along
/// `s` from `p2` to where the two lines cross, or None when parallel.
pub fn intersect_y(p1: V3, p2: V3, r: V3, s: V3) -> Option<[f64; 2]> {
    let q = sub(p2, p1);
    let rcs = r[0] * s[2] - r[2] * s[0];
    if equal(rcs, 0.0) {
        return None;
    }
    let rd = scale(r, 1.0 / rcs);
    let sd = scale(s, 1.0 / rcs);
    let t = q[0] * sd[2] - q[2] * sd[0];
    let u = q[0] * rd[2] - q[2] * rd[0];
    Some([t, u])
}

/// `VecHelper.rotate(vec, deg, Axis.Y)`.
pub fn rotate_y(v: V3, deg: f64) -> V3 {
    if deg == 0.0 {
        return v;
    }
    let angle = (deg / 180.0 * std::f64::consts::PI) as f32;
    let sin = f64::from(msin(f64::from(angle)));
    let cos = f64::from(mcos(f64::from(angle)));
    [v[0] * cos + v[2] * sin, v[1], v[2] * cos - v[0] * sin]
}
