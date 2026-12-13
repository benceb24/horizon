//! The randomness and vector helpers Create's effects use (`VecHelper`, `level.random`), for
//! looks only: nothing here feeds game state, so one shared generator serves every effect.

use std::sync::atomic::{AtomicU64, Ordering};

static STATE: AtomicU64 = AtomicU64::new(0x9E37_79B9_7F4A_7C15);

/// A number in `[0, 1)` (`random.nextFloat`).
pub fn f32() -> f32 {
    (next() >> 40) as f32 / (1u64 << 24) as f32
}

/// A number in `[0, 1)` (`random.nextDouble`).
pub fn f64() -> f64 {
    (next() >> 11) as f64 / (1u64 << 53) as f64
}

/// `random.nextInt(bound)`.
pub fn int(bound: u32) -> u32 {
    if bound <= 1 {
        return 0;
    }
    ((next() >> 32) % u64::from(bound)) as u32
}

/// Stirs a value in, so effects started on the same tick at different places differ.
pub fn mix(v: u64) {
    STATE.fetch_xor(v.wrapping_mul(0xBF58_476D_1CE4_E5B9), Ordering::Relaxed);
}

fn next() -> u64 {
    // splitmix64 on a shared counter: cheap, lock-free, good enough for particles.
    let mut z = STATE.fetch_add(0x9E37_79B9_7F4A_7C15, Ordering::Relaxed).wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// `VecHelper.offsetRandomly(v, r, radius)`: each component moved by up to `radius` either way.
pub fn offset(v: [f64; 3], radius: f32) -> [f64; 3] {
    let r = f64::from(radius);
    [
        v[0] + (f64::from(f32()) - 0.5) * 2.0 * r,
        v[1] + (f64::from(f32()) - 0.5) * 2.0 * r,
        v[2] + (f64::from(f32()) - 0.5) * 2.0 * r,
    ]
}

pub fn add(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn scale(a: [f64; 3], s: f64) -> [f64; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

pub fn mul(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] * b[0], a[1] * b[1], a[2] * b[2]]
}

pub fn length(a: [f64; 3]) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

/// `Vec3.normalize` (zero stays zero).
pub fn normalize(a: [f64; 3]) -> [f64; 3] {
    let l = length(a);
    if l < 1.0e-4 { [0.0; 3] } else { scale(a, 1.0 / l) }
}

/// `VecHelper.rotate(v, degrees, Axis.Y)`.
pub fn rotate_y(v: [f64; 3], degrees: f64) -> [f64; 3] {
    let (s, c) = degrees.to_radians().sin_cos();
    [v[0] * c + v[2] * s, v[1], v[2] * c - v[0] * s]
}

/// `VecHelper.getCenterOf(pos)`.
pub fn centre(pos: [i32; 3]) -> [f64; 3] {
    pos.map(|v| f64::from(v) + 0.5)
}

/// `Color.mixColors(a, b, t)`, as 0–1 RGB.
pub fn mix_colors(a: u32, b: u32, t: f32) -> [f32; 3] {
    let ch = |c: u32, s: u32| ((c >> s) & 255) as f32;
    let m = |s: u32| (ch(a, s) + (ch(b, s) - ch(a, s)) * t) / 255.0;
    [m(16), m(8), m(0)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotating_a_quarter_turn_about_y_swaps_x_and_z() {
        // `VecHelper.rotate((0, 0, 1), 90, Y)` = (1, 0, 0).
        let r = rotate_y([0.0, 0.0, 1.0], 90.0);
        assert!((r[0] - 1.0).abs() < 1e-9 && r[2].abs() < 1e-9);
    }

    #[test]
    fn mixed_colours_lie_between_their_ends() {
        assert_eq!(mix_colors(0x000000, 0xFFFFFF, 0.0), [0.0; 3]);
        assert_eq!(mix_colors(0x000000, 0xFFFFFF, 1.0), [1.0; 3]);
    }
}
