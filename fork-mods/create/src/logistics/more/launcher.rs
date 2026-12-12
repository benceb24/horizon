//! `EntityLauncher`: the arc a weighted ejector throws along, `horizontal` blocks out and
//! `vertical` up, fitted to vanilla's drag (0.91 sideways, 0.98 and -0.08 gravity down a tick).

use crate::kinetics::geometry::Dir;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Launcher {
    pub horizontal: i32,
    pub vertical: i32,
    y_motion: f64,
    x_motion: f64,
    total: f64,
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

/// `VecHelper.rotate(v, deg, Axis.Y)`.
pub fn rotate_y(v: [f64; 3], deg: f64) -> [f64; 3] {
    if deg == 0.0 {
        return v;
    }
    let a = (deg / 180.0 * std::f64::consts::PI) as f32;
    let (s, c) = (f64::from(a.sin()), f64::from(a.cos()));
    [v[0] * c + v[2] * s, v[1], v[2] * c - v[0] * s]
}

impl Launcher {
    pub fn new(horizontal: i32, vertical: i32) -> Launcher {
        let mut l = Launcher { horizontal, vertical, y_motion: 0.0, x_motion: 0.0, total: 0.0 };
        l.recalculate();
        l
    }

    /// `clamp(maxEjectorDistance)`.
    pub fn clamped(self, max: i32) -> Launcher {
        Launcher::new(self.horizontal.min(max), self.vertical.signum() * self.vertical.abs().min(max))
    }

    pub fn total_flying_ticks(&self) -> f64 {
        self.total
    }

    /// `applyMotion`: what an entity launched towards `facing` gets.
    pub fn motion(&self, facing: Dir) -> [f64; 3] {
        let v = rotate_y([0.0, self.y_motion, self.x_motion], f64::from(horizontal_angle(facing)));
        [v[0] * 0.91, v[1] * 0.98, v[2] * 0.91]
    }

    /// `getGlobalPos`: where a launched item is `t` ticks out, thrown from `launcher` along
    /// `d.opposite()`.
    pub fn global_pos(&self, t: f64, d: Dir, launcher: [i32; 3]) -> [f64; 3] {
        let start = launcher.map(|v| f64::from(v as f32 + 0.5));
        let xt = self.x(t);
        let yt = self.y(t);
        let progress = (t / self.total).clamp(0.0, 1.0);
        let correction = progress.powi(3);
        let v = [
            0.0,
            f64::from(yt) + f64::from(self.vertical as f32 - yt) * correction * 0.5,
            f64::from(xt) + f64::from(self.horizontal as f32 - xt) * correction,
        ];
        let r = rotate_y(v, f64::from(180.0 + horizontal_angle(d)));
        [r[0] + start[0], r[1] + start[1], r[2] + start[2]]
    }

    /// `getGlobalVelocity`.
    pub fn global_velocity(&self, t: f64, d: Dir) -> [f64; 3] {
        rotate_y([0.0, f64::from(self.dy(t)), f64::from(self.dx(t))], f64::from(180.0 + horizontal_angle(d)))
    }

    pub fn x(&self, t: f64) -> f32 {
        (self.x_motion * -10.6033 * (-1.0 + 0.91f64.powf(t))) as f32
    }

    pub fn y(&self, t: f64) -> f32 {
        let f = 0.98f64.powf(t);
        (self.y_motion * -49.4983 * f + 49.4983 * self.y_motion - 194.033 * f - 3.92 * t + 194.033) as f32
    }

    pub fn dx(&self, t: f64) -> f32 {
        (self.x_motion * 0.91f64.powf(t)) as f32
    }

    pub fn dy(&self, t: f64) -> f32 {
        let f = 0.98f64.powf(t);
        (self.y_motion * f + (f - 1.0) / -0.020000000000000018 * -0.0784) as f32
    }

    fn recalculate(&mut self) {
        let x_target = f64::from(self.horizontal);
        let y_target = f64::from(self.vertical);
        let x_error = -7.0E-4 * (x_target + 0.5).powi(2) + 0.484
            - y_target.min(5.0) / 5.0 * (0.076 * x_target - 0.0014 * x_target * x_target).min(1.0);
        let y_peak = (y_target + (x_target + 0.5) / 8.0).max(0.0) + if x_target <= 1.0 { 1.0 } else { 4.0 };
        self.y_motion = (2.0 * y_peak / 13.0).sqrt() + 0.015 * y_peak;
        let t_peak = (98.0 / (25.0 * self.y_motion + 98.0)).ln()
            / (2.0 * 7.0f64.ln() - 2.0 * 5.0f64.ln() - 2.0f64.ln());
        self.total = (y_peak - self.y_motion).sqrt() * 4.87 + 0.115 * (y_peak - self.y_motion) + t_peak;
        self.x_motion = (x_target - x_error + 0.5) / (-10.6033 * (-1.0 + 0.91f64.powf(self.total)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The arc ends on its target: `h` blocks out, `v` up, from the launcher's centre.
    #[test]
    fn arc_ends_at_target() {
        let l = Launcher::new(6, 0);
        let end = l.global_pos(l.total_flying_ticks(), Dir::North, [0, 0, 0]);
        assert!((end[0] - 0.5).abs() < 1e-4, "{end:?}");
        // Height is only corrected half way (`correctionStrength * 0.5`): a flat throw ends about
        // half a block over the target's centre, on its top (Create's formula gives 1.009).
        assert!((end[1] - 1.0).abs() < 0.1, "{end:?}");
        assert!((end[2] - 6.5).abs() < 1e-4, "{end:?}");
    }
}
