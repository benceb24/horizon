//! `RedstoneLinkFrequencySlot`: where a link's two frequency slots sit, how a click hits one
//! (`ValueBoxTransform.Dual.testHit`) and how an item is drawn in one.

use crate::kinetics::geometry::{Axis, Dir};

/// `VecHelper.rotateCentered`: turned about the block's centre, degrees.
pub fn rotate(v: [f64; 3], deg: f32, axis: Axis) -> [f64; 3] {
    let a = deg / 180.0 * std::f32::consts::PI;
    let (s, c) = (f64::from(a.sin()), f64::from(a.cos()));
    let [x, y, z] = [v[0] - 0.5, v[1] - 0.5, v[2] - 0.5];
    let r = match axis {
        Axis::X => [x, y * c - z * s, z * c + y * s],
        Axis::Y => [x * c + z * s, y, z * c - x * s],
        Axis::Z => [x * c - y * s, y * c + x * s, z],
    };
    [r[0] + 0.5, r[1] + 0.5, r[2] + 0.5]
}

/// `AngleHelper.horizontalAngle`.
pub fn horizontal_angle(d: Dir) -> f32 {
    match d {
        Dir::South | Dir::Up | Dir::Down => 0.0,
        Dir::West => -90.0,
        Dir::North => 180.0,
        Dir::East => -270.0,
    }
}

pub fn voxel(x: f64, y: f64, z: f64) -> [f64; 3] {
    [x / 16.0, y / 16.0, z / 16.0]
}

/// `getScale`.
pub const SCALE: f64 = 0.4975;

/// `getLocalOffset`: the slot's centre in the block, for a link facing `facing`.
pub fn offset(facing: Dir, first: bool) -> [f64; 3] {
    if facing.axis() != Axis::Y {
        let mut v = voxel(8.0, 5.5, 3.01);
        if first {
            v[1] += 0.3125;
        }
        rotate(v, horizontal_angle(facing), Axis::Y)
    } else {
        let mut v = voxel(8.0, 3.01, 5.5);
        if first {
            v[2] += 0.3125;
        }
        rotate(v, if facing == Dir::Down { 180.0 } else { 0.0 }, Axis::X)
    }
}

/// `Dual.testHit`: `local` (the click in the block) within `scale / 3.5` of the slot.
pub fn hits(facing: Dir, first: bool, local: [f64; 3]) -> bool {
    let o = offset(facing, first);
    let d = (0..3).map(|i| (local[i] - o[i]).powi(2)).sum::<f64>().sqrt();
    d < SCALE / 3.5
}

/// The slot `LinkHandler.onBlockActivated` picks for a click (it tries the second, then the
/// first), or None.
pub fn hit(facing: Dir, local: [f64; 3]) -> Option<bool> {
    [false, true].into_iter().find(|&first| hits(facing, first, local))
}

/// `rotate`: the turns (axis, degrees, in order) that face an item drawn in a slot outwards.
pub fn rotations(facing: Dir) -> Vec<([f32; 3], f32)> {
    let y = if facing.axis() == Axis::Y { 0.0 } else { horizontal_angle(facing) + 180.0 };
    let x = match facing {
        Dir::Up => 90.0,
        Dir::Down => 270.0,
        _ => 0.0,
    };
    vec![([0.0, 1.0, 0.0], y), ([1.0, 0.0, 0.0], x)]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: [f64; 3], b: [f64; 3]) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-4)
    }

    #[test]
    fn slots_sit_on_the_link_face() {
        // Facing up (on a floor): both slots on the top of the tablet, 1/16 above the floor
        // plate, the first further south.
        assert!(close(offset(Dir::Up, false), [0.5, 3.01 / 16.0, 5.5 / 16.0]));
        assert!(close(offset(Dir::Up, true), [0.5, 3.01 / 16.0, 5.5 / 16.0 + 0.3125]));
        // Facing south (on a north wall): the tablet's south face, the first higher up.
        assert!(close(offset(Dir::South, false), [0.5, 5.5 / 16.0, 3.01 / 16.0]));
        assert!(close(offset(Dir::South, true), [0.5, 5.5 / 16.0 + 0.3125, 3.01 / 16.0]));
        // Facing north: mirrored to the south side of the block.
        assert!(close(offset(Dir::North, false), [0.5, 5.5 / 16.0, 1.0 - 3.01 / 16.0]));
    }

    #[test]
    fn a_click_hits_one_slot_or_none() {
        assert_eq!(hit(Dir::Up, offset(Dir::Up, true)), Some(true));
        assert_eq!(hit(Dir::Up, offset(Dir::Up, false)), Some(false));
        assert_eq!(hit(Dir::Up, [0.5, 0.19, 0.95]), None);
    }
}
