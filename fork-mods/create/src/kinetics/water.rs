//! A water wheel's flow score (`WaterWheelBlockEntity.determineAndApplyFlowScore`): for each
//! block touching the wheel's rim, +1 when its fluid flows the way the wheel turns forward there,
//! -1 when it flows against it.

use mod_api::LevelRef;

use super::geometry::{Axis, Dir};

/// The rim positions of a small wheel: the four faces off its axis (`SMALL_OFFSETS`).
pub fn rim(axis: Axis) -> Vec<[i32; 3]> {
    Dir::ALL
        .into_iter()
        .filter(|d| d.axis() != axis)
        .map(Dir::normal)
        .collect()
}

/// The direction the rim at `offset` moves when the wheel turns forward:
/// `VecHelper.rotate(normal, 90, axis)`, a quarter turn about the axis' positive end.
pub fn forward_motion(offset: [i32; 3], axis: Axis) -> [f64; 3] {
    let [x, y, z] = offset.map(|v| v as f64);
    match axis {
        // Counterclockwise seen from +X: y -> z.
        Axis::X => [x, -z, y],
        Axis::Y => [z, y, -x],
        Axis::Z => [-y, x, z],
    }
}

/// The score from the flows at the rim positions.
pub fn score(axis: Axis, flows: &[([i32; 3], [f64; 3])]) -> i32 {
    let mut score = 0;
    for (offset, flow) in flows {
        // Only the flow in the wheel's plane counts.
        let mut f = *flow;
        f[axis.index()] = 0.0;
        let len = (f[0] * f[0] + f[1] * f[1] + f[2] * f[2]).sqrt();
        if len == 0.0 {
            continue;
        }
        let f = [f[0] / len, f[1] / len, f[2] / len];
        let m = forward_motion(*offset, axis);
        let mlen = (m[0] * m[0] + m[1] * m[1] + m[2] * m[2]).sqrt();
        let dot = (f[0] * m[0] + f[1] * m[1] + f[2] * m[2]) / mlen;
        if dot.abs() > 0.5 {
            score += dot.signum() as i32;
        }
    }
    score
}

/// Read the flows around the wheel at `pos` and score them.
pub fn flow_score(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3], axis: Axis) -> i32 {
    let flows: Vec<([i32; 3], [f64; 3])> = rim(axis)
        .into_iter()
        .filter_map(|off| {
            let at = [pos[0] + off[0], pos[1] + off[1], pos[2] + off[2]];
            let v = level.fluid_flow(host, at)?;
            Some((off, [v.x, v.y, v.z]))
        })
        .collect();
    score(axis, &flows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn water_falling_past_one_side_turns_the_wheel_one_way() {
        // A wheel on the X axis with water falling down its north side.
        let s = score(Axis::X, &[([0, 0, -1], [0.0, -1.0, 0.0])]);
        let t = score(Axis::X, &[([0, 0, 1], [0.0, -1.0, 0.0])]);
        assert_eq!(s.abs(), 1);
        assert_eq!(s, -t);
    }
}
