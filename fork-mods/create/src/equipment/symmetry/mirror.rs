//! The wand's mirrors (`SymmetryMirror`, `PlaneMirror`, `CrossPlaneMirror`, `TriplePlaneMirror`,
//! `EmptyMirror`): where a block placed at one position is copied to, and how its state turns.
//!
//! Block states are mirrored and turned with the schematic port's rules
//! (`schematics::core::transform`), which follow `BlockState.mirror` and `BlockState.rotate`
//! property by property.

use mod_api::{Compound, Tag};

use crate::schematics::core::template::State;
use crate::schematics::core::transform::{self, Mirror as M, Rotation};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Empty,
    Plane,
    Cross,
    Triple,
}

impl Kind {
    /// `typeName`.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Empty => "empty",
            Kind::Plane => "plane",
            Kind::Cross => "cross_plane",
            Kind::Triple => "triple_plane",
        }
    }

    fn parse(s: &str) -> Kind {
        match s {
            "plane" => Kind::Plane,
            "cross_plane" => Kind::Cross,
            "triple_plane" => Kind::Triple,
            _ => Kind::Empty,
        }
    }

    /// How many orientations it has (`Align.values().length`).
    fn orientations(self) -> i32 {
        match self {
            Kind::Plane | Kind::Cross => 2,
            Kind::Empty | Kind::Triple => 1,
        }
    }

    /// The screen's mirror type index (`SymmetryWandScreen.init`'s `state`).
    pub fn screen_index(self) -> i32 {
        match self {
            Kind::Triple => 2,
            Kind::Cross => 1,
            _ => 0,
        }
    }

    pub fn from_screen_index(i: i32) -> Kind {
        match i {
            1 => Kind::Cross,
            2 => Kind::Triple,
            _ => Kind::Plane,
        }
    }

    /// `getAlignToolTips`' language keys.
    pub fn align_keys(self) -> &'static [&'static str] {
        match self {
            Kind::Plane => &["orientation.alongZ", "orientation.alongX"],
            Kind::Cross => &["orientation.orthogonal", "orientation.diagonal"],
            Kind::Triple => &["orientation.horizontal"],
            Kind::Empty => &[],
        }
    }

    /// The partial model drawn for it (`getModel`).
    pub fn part(self) -> Option<&'static str> {
        match self {
            Kind::Plane => Some("symmetry_plane"),
            Kind::Cross => Some("symmetry_crossplane"),
            Kind::Triple => Some("symmetry_tripleplane"),
            Kind::Empty => None,
        }
    }
}

/// A `SymmetryMirror`: the `create:symmetry_wand` component.
#[derive(Clone, Debug, PartialEq)]
pub struct Mirror {
    pub kind: Kind,
    pub position: [f64; 3],
    pub orientation: i32,
    pub enable: bool,
}

impl Mirror {
    /// `new XMirror(pos)`: enabled, orientation 0.
    pub fn new(kind: Kind, position: [f64; 3]) -> Mirror {
        Mirror { kind, position, orientation: 0, enable: true }
    }

    /// `setOrientation(int)` (the triple plane keeps 0).
    pub fn set_orientation(&mut self, index: i32) {
        if self.kind == Kind::Triple {
            return;
        }
        self.orientation = index.clamp(0, self.kind.orientations() - 1);
    }

    /// `SymmetryMirror.CODEC`'s fields.
    pub fn to_nbt(&self) -> Compound {
        let mut c = Compound::new();
        c.insert("orientation_index".into(), Tag::Int(self.orientation));
        c.insert(
            "position".into(),
            Tag::List(self.position.iter().map(|v| Tag::Double(v.to_bits())).collect::<Vec<_>>().into()),
        );
        c.insert("type".into(), Tag::String(self.kind.name().into()));
        c.insert("enable".into(), Tag::Byte(i8::from(self.enable)));
        c
    }

    /// `SymmetryMirror.create` from the codec's fields.
    pub fn from_nbt(c: &Compound) -> Mirror {
        let kind = match c.get(&"type".into()) {
            Some(Tag::String(s)) => Kind::parse(&s.to_string_lossy()),
            _ => Kind::Empty,
        };
        let mut position = [0.0; 3];
        if let Some(Tag::List(l)) = c.get(&"position".into()) {
            for (i, t) in l.iter().take(3).enumerate() {
                position[i] = match t {
                    Tag::Double(b) => f64::from_bits(*b),
                    Tag::Float(b) => f64::from(f32::from_bits(*b)),
                    Tag::Int(v) => f64::from(*v),
                    _ => 0.0,
                };
            }
        }
        let orientation = match c.get(&"orientation_index".into()) {
            Some(Tag::Int(i)) => *i,
            _ => 0,
        };
        let enable = matches!(c.get(&"enable".into()), Some(Tag::Byte(b)) if *b != 0);
        let mut m = Mirror::new(kind, position);
        m.set_orientation(orientation);
        m.enable = enable;
        m
    }

    /// `getIDiff`: the position less the mirror's, each cut toward zero.
    fn idiff(&self, p: [i32; 3]) -> [i32; 3] {
        [0, 1, 2].map(|i| (f64::from(p[i]) - self.position[i]) as i32)
    }

    fn flip_x(&self, p: [i32; 3]) -> [i32; 3] {
        let d = self.idiff(p);
        [p[0] - 2 * d[0], p[1], p[2]]
    }

    fn flip_z(&self, p: [i32; 3]) -> [i32; 3] {
        let d = self.idiff(p);
        [p[0], p[1], p[2] - 2 * d[2]]
    }

    fn flip_d1(&self, p: [i32; 3]) -> [i32; 3] {
        let d = self.idiff(p);
        [p[0] - d[0] - d[2], p[1], p[2] - d[2] - d[0]]
    }

    fn flip_d2(&self, p: [i32; 3]) -> [i32; 3] {
        let d = self.idiff(p);
        [p[0] - d[0] + d[2], p[1], p[2] - d[2] + d[0]]
    }

    /// `process(position, block)`: the copies, in Create's order; a later copy at the same
    /// position replaces an earlier one (a `HashMap`'s `put`).
    pub fn process(&self, p: [i32; 3], s: &State) -> Vec<([i32; 3], State)> {
        let fx = |s: &State| transform::mirror_state(s, M::FrontBack);
        let fz = |s: &State| transform::mirror_state(s, M::LeftRight);
        let d1 = |s: &State| transform::mirror_state(&transform::rotate_state(s, Rotation::Counterclockwise90), M::FrontBack);
        let d2 = |s: &State| transform::mirror_state(&transform::rotate_state(s, Rotation::Counterclockwise90), M::LeftRight);
        let mut out: Vec<([i32; 3], State)> = Vec::new();
        let mut put = |p: [i32; 3], s: State| {
            if let Some(e) = out.iter_mut().find(|e| e.0 == p) {
                e.1 = s;
            } else {
                out.push((p, s));
            }
        };
        match (self.kind, self.orientation) {
            (Kind::Plane, 0) => put(self.flip_z(p), fz(s)),
            (Kind::Plane, _) => put(self.flip_x(p), fx(s)),
            (Kind::Cross, 0) => {
                put(self.flip_x(p), fx(s));
                put(self.flip_z(p), fz(s));
                put(self.flip_x(self.flip_z(p)), fx(&fz(s)));
            }
            (Kind::Cross, _) => {
                put(self.flip_d1(p), d1(s));
                put(self.flip_d2(p), d2(s));
                put(self.flip_d1(self.flip_d2(p)), d1(&d2(s)));
            }
            (Kind::Triple, _) => {
                put(self.flip_x(p), fx(s));
                put(self.flip_z(p), fz(s));
                put(self.flip_x(self.flip_z(p)), fx(&fz(s)));
                put(self.flip_d1(p), d1(s));
                put(self.flip_d1(self.flip_x(p)), d1(&fx(s)));
                put(self.flip_d1(self.flip_z(p)), d1(&fz(s)));
                put(self.flip_d1(self.flip_x(self.flip_z(p))), d1(&fx(&fz(s))));
            }
            (Kind::Empty, _) => {}
        }
        out
    }

    /// `applyModelTransform`'s turn about the block's centre, in degrees about y.
    pub fn model_yaw(&self) -> f32 {
        match (self.kind, self.orientation) {
            (Kind::Plane, 1) => 90.0,
            (Kind::Cross, 1) => 45.0,
            _ => 0.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn positions(m: &Mirror, p: [i32; 3]) -> Vec<[i32; 3]> {
        m.process(p, &State::new("minecraft:stone")).into_iter().map(|e| e.0).collect()
    }

    #[test]
    fn a_plane_along_z_copies_across_the_mirror_block() {
        // The mirror's block is the plane's middle: 3 blocks south of it lands 3 blocks north.
        let m = Mirror::new(Kind::Plane, [10.0, 64.0, 20.0]);
        assert_eq!(positions(&m, [12, 64, 23]), vec![[12, 64, 17]]);
        let mut x = m.clone();
        x.set_orientation(1);
        assert_eq!(positions(&x, [12, 64, 23]), vec![[8, 64, 23]]);
    }

    #[test]
    fn the_octagonal_mirror_makes_seven_copies() {
        let m = Mirror::new(Kind::Triple, [0.0, 0.0, 0.0]);
        let mut got = positions(&m, [3, 5, 1]);
        got.sort();
        let mut want = vec![[-3, 5, 1], [3, 5, -1], [-3, 5, -1], [-1, 5, -3], [1, 5, -3], [-1, 5, 3], [1, 5, 3]];
        want.sort();
        assert_eq!(got, want);
    }

    #[test]
    fn a_mirrored_stair_faces_the_other_way() {
        let m = Mirror::new(Kind::Plane, [0.0, 0.0, 0.0]);
        let s = State::parse("minecraft:oak_stairs[facing=north,half=bottom]");
        let out = m.process([0, 0, 2], &s);
        assert_eq!(out[0].1.get("facing"), Some("south"));
    }

    #[test]
    fn the_component_reads_back() {
        let mut m = Mirror::new(Kind::Cross, [1.0, 2.0, -3.0]);
        m.set_orientation(1);
        m.enable = false;
        assert_eq!(Mirror::from_nbt(&m.to_nbt()), m);
    }
}
