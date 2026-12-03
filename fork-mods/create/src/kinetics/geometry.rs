//! Axes and directions, as Minecraft's `Direction` and `Direction.Axis` order them.

/// `Direction.Axis`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Axis {
    X,
    Y,
    Z,
}

impl Axis {
    pub const ALL: [Axis; 3] = [Axis::X, Axis::Y, Axis::Z];

    /// `Axis.choose(x, y, z)`.
    pub fn choose(self, v: [i32; 3]) -> i32 {
        v[self.index()]
    }

    pub fn index(self) -> usize {
        match self {
            Axis::X => 0,
            Axis::Y => 1,
            Axis::Z => 2,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Axis::X => "x",
            Axis::Y => "y",
            Axis::Z => "z",
        }
    }

    pub fn parse(s: &str) -> Option<Axis> {
        match s {
            "x" => Some(Axis::X),
            "y" => Some(Axis::Y),
            "z" => Some(Axis::Z),
            _ => None,
        }
    }

    /// The unit vector along the axis, for drawing.
    pub fn unit(self) -> [f32; 3] {
        match self {
            Axis::X => [1.0, 0.0, 0.0],
            Axis::Y => [0.0, 1.0, 0.0],
            Axis::Z => [0.0, 0.0, 1.0],
        }
    }
}

/// `Direction`, in its 3D-data order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Dir {
    Down,
    Up,
    North,
    South,
    West,
    East,
}

impl Dir {
    pub const ALL: [Dir; 6] = [
        Dir::Down,
        Dir::Up,
        Dir::North,
        Dir::South,
        Dir::West,
        Dir::East,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn bit(self) -> u8 {
        1 << self.index()
    }

    pub fn axis(self) -> Axis {
        match self {
            Dir::Down | Dir::Up => Axis::Y,
            Dir::North | Dir::South => Axis::Z,
            Dir::West | Dir::East => Axis::X,
        }
    }

    /// `getAxisDirection() == POSITIVE`.
    pub fn positive(self) -> bool {
        matches!(self, Dir::Up | Dir::South | Dir::East)
    }

    pub fn opposite(self) -> Dir {
        match self {
            Dir::Down => Dir::Up,
            Dir::Up => Dir::Down,
            Dir::North => Dir::South,
            Dir::South => Dir::North,
            Dir::West => Dir::East,
            Dir::East => Dir::West,
        }
    }

    pub fn normal(self) -> [i32; 3] {
        match self {
            Dir::Down => [0, -1, 0],
            Dir::Up => [0, 1, 0],
            Dir::North => [0, 0, -1],
            Dir::South => [0, 0, 1],
            Dir::West => [-1, 0, 0],
            Dir::East => [1, 0, 0],
        }
    }

    /// `Direction.get(axisDirection, axis)`.
    pub fn of(axis: Axis, positive: bool) -> Dir {
        match (axis, positive) {
            (Axis::X, true) => Dir::East,
            (Axis::X, false) => Dir::West,
            (Axis::Y, true) => Dir::Up,
            (Axis::Y, false) => Dir::Down,
            (Axis::Z, true) => Dir::South,
            (Axis::Z, false) => Dir::North,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Dir::Down => "down",
            Dir::Up => "up",
            Dir::North => "north",
            Dir::South => "south",
            Dir::West => "west",
            Dir::East => "east",
        }
    }

    pub fn parse(s: &str) -> Option<Dir> {
        Dir::ALL.into_iter().find(|d| d.name() == s)
    }

    /// `Direction.getNearest(x, y, z)` for a unit offset; None for anything else.
    pub fn from_offset(v: [i32; 3]) -> Option<Dir> {
        Dir::ALL.into_iter().find(|d| d.normal() == v)
    }

    /// The direction a viewer with this yaw and pitch looks most along
    /// (`Direction.orderedByNearest(entity)[0]`).
    pub fn nearest_looking(yaw: f32, pitch: f32) -> Dir {
        let (yr, pr) = (yaw.to_radians(), pitch.to_radians());
        let look = [-yr.sin() * pr.cos(), -pr.sin(), yr.cos() * pr.cos()];
        let mut best = Dir::North;
        let mut best_dot = f32::MIN;
        for d in Dir::ALL {
            let n = d.normal();
            let dot = look[0] * n[0] as f32 + look[1] * n[1] as f32 + look[2] * n[2] as f32;
            if dot > best_dot {
                best_dot = dot;
                best = d;
            }
        }
        best
    }
}

pub fn add(a: [i32; 3], b: [i32; 3]) -> [i32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub fn sub(a: [i32; 3], b: [i32; 3]) -> [i32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// The 18 offsets a kinetic block can connect through: the six faces and the twelve edges
/// (large cogwheels mesh diagonally).
pub const NEIGHBOURHOOD: [[i32; 3]; 18] = [
    [0, -1, 0],
    [0, 1, 0],
    [0, 0, -1],
    [0, 0, 1],
    [-1, 0, 0],
    [1, 0, 0],
    [-1, -1, 0],
    [-1, 1, 0],
    [1, -1, 0],
    [1, 1, 0],
    [0, -1, -1],
    [0, -1, 1],
    [0, 1, -1],
    [0, 1, 1],
    [-1, 0, -1],
    [-1, 0, 1],
    [1, 0, -1],
    [1, 0, 1],
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looking_down_is_down_and_yaw_zero_is_south() {
        assert_eq!(Dir::nearest_looking(0.0, 90.0), Dir::Down);
        assert_eq!(Dir::nearest_looking(0.0, 0.0), Dir::South);
        assert_eq!(Dir::nearest_looking(90.0, 0.0), Dir::West);
        assert_eq!(Dir::nearest_looking(180.0, 10.0), Dir::North);
    }
}
