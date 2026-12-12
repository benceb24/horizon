//! `TrackNodeLocation` and `TrackNodeLocation.DiscoveredLocation`: points of the graph on the
//! half-block grid, and the track ends a walk over the track blocks finds.

use std::sync::Arc;

use mod_api::{Compound, Tag};

use crate::trains::track::mth::{self, V3};
use crate::trains::track::shape::Bezier;

/// Java's `Math.round(double)`: the nearest long, halves rounded up (`floor(x + 0.5)`).
pub fn java_round(v: f64) -> i64 {
    (v + 0.5).floor() as i64
}

/// `TrackNodeLocation`: x and z in half blocks, y in whole blocks times two, the end's
/// `yOffsetPixels` (a tilted joint) and the dimension. Equal locations are the same node.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeLoc {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub yo: i32,
    pub dim: Arc<str>,
}

impl NodeLoc {
    /// `new TrackNodeLocation(vec).in(dimension)`.
    pub fn new(v: V3, dim: &Arc<str>) -> NodeLoc {
        NodeLoc {
            x: java_round(v[0] * 2.0) as i32,
            y: v[1].floor() as i32 * 2,
            z: java_round(v[2] * 2.0) as i32,
            yo: 0,
            dim: Arc::clone(dim),
        }
    }

    /// `getLocation()`.
    pub fn location(&self) -> V3 {
        [
            f64::from(self.x) / 2.0,
            f64::from(self.y) / 2.0 + f64::from(self.yo) / 16.0,
            f64::from(self.z) / 2.0,
        ]
    }

    /// `allAdjacent()`: the blocks within an eighth of a block of the point (its y offset
    /// left out), in a fixed order.
    pub fn all_adjacent(&self) -> Vec<[i32; 3]> {
        let v = [f64::from(self.x) / 2.0, f64::from(self.y) / 2.0, f64::from(self.z) / 2.0];
        let step = 0.125;
        let mut out: Vec<[i32; 3]> = Vec::with_capacity(8);
        for x in [1.0, -1.0] {
            for y in [1.0, -1.0] {
                for z in [1.0, -1.0] {
                    let p = mth::containing([v[0] + x * step, v[1] + y * step, v[2] + z * step]);
                    if !out.contains(&p) {
                        out.push(p);
                    }
                }
            }
        }
        out
    }

    /// The same point, any y offset.
    pub fn same_cell(&self, other: &NodeLoc) -> bool {
        self.x == other.x && self.y == other.y && self.z == other.z && self.dim == other.dim
    }

    /// `write(dimensions)`: `Pos` (int array), `D` (palette index), `YO` when not zero.
    pub fn write(&self, palette: &mut Palette) -> Compound {
        let mut c = Compound::new();
        c.insert("Pos".into(), Tag::IntArray(vec![self.x, self.y, self.z]));
        c.insert("D".into(), Tag::Int(palette.encode(&self.dim)));
        if self.yo != 0 {
            c.insert("YO".into(), Tag::Int(self.yo));
        }
        c
    }

    /// `read(tag, dimensions)`.
    pub fn read(c: &Compound, palette: &Palette) -> NodeLoc {
        let [x, y, z] = match c.get(&"Pos".into()) {
            Some(t) => read_block_pos(t).unwrap_or([0; 3]),
            None => [int(c, "X"), int(c, "Y"), int(c, "Z")],
        };
        NodeLoc { x, y, z, yo: int(c, "YO"), dim: palette.decode(int(c, "D")) }
    }
}

/// `DimensionPalette`: dimensions written once per file, referred to by index.
#[derive(Default, Debug, Clone)]
pub struct Palette {
    pub dims: Vec<Arc<str>>,
}

pub const OVERWORLD: &str = "minecraft:overworld";

impl Palette {
    pub fn encode(&mut self, dim: &Arc<str>) -> i32 {
        if let Some(i) = self.dims.iter().position(|d| d == dim) {
            return i as i32;
        }
        self.dims.push(Arc::clone(dim));
        self.dims.len() as i32 - 1
    }

    /// An index out of range reads as the overworld, as in Create.
    pub fn decode(&self, i: i32) -> Arc<str> {
        usize::try_from(i)
            .ok()
            .and_then(|i| self.dims.get(i))
            .cloned()
            .unwrap_or_else(|| dim(OVERWORLD))
    }

    /// `write(tag)`: `DimensionPalette: [{Id}]`.
    pub fn write(&self, tag: &mut Compound) {
        let list = self
            .dims
            .iter()
            .map(|d| Tag::compound([("Id", Tag::String((**d).into()))]))
            .collect();
        tag.insert("DimensionPalette".into(), Tag::List(list));
    }

    pub fn read(tag: &Compound) -> Palette {
        let mut p = Palette::default();
        if let Some(Tag::List(l)) = tag.get(&"DimensionPalette".into()) {
            for t in l {
                if let Some(Tag::String(s)) = t.get("Id") {
                    p.dims.push(dim(&s.to_string_lossy()));
                }
            }
        }
        p
    }
}

/// An interned dimension id.
pub fn dim(id: &str) -> Arc<str> {
    use std::sync::Mutex;
    static DIMS: Mutex<Vec<Arc<str>>> = Mutex::new(Vec::new());
    let mut dims = DIMS.lock().unwrap();
    if let Some(d) = dims.iter().find(|d| &***d == id) {
        return Arc::clone(d);
    }
    let d: Arc<str> = Arc::from(id);
    dims.push(Arc::clone(&d));
    d
}

/// A track end found by walking the track blocks (`DiscoveredLocation`). Equal when their
/// locations are.
#[derive(Clone, Debug)]
pub struct Discovered {
    pub loc: NodeLoc,
    /// The curve this end was reached over (`viaTurn`): such an end is always a node.
    pub turn: Option<Arc<Bezier>>,
    pub force_node: bool,
    /// The track's axis there, normalized (none at a curve's end).
    pub direction: Option<V3>,
    pub normal: V3,
    pub material_a: Arc<str>,
    pub material_b: Arc<str>,
}

impl PartialEq for Discovered {
    fn eq(&self, other: &Self) -> bool {
        self.loc == other.loc
    }
}

impl Discovered {
    /// `differentMaterials()`.
    pub fn different_materials(&self) -> bool {
        self.material_a != self.material_b
    }

    /// `notInLineWith(direction)`.
    pub fn not_in_line_with(&self, direction: V3) -> bool {
        match self.direction {
            Some(d) => mth::dot(direction, d).max(mth::dot(direction, mth::scale(d, -1.0))) < 0.875,
            None => false,
        }
    }
}

fn int(c: &Compound, key: &str) -> i32 {
    match c.get(&key.into()) {
        Some(Tag::Int(v)) => *v,
        Some(Tag::Short(v)) => i32::from(*v),
        Some(Tag::Byte(v)) => i32::from(*v),
        _ => 0,
    }
}

/// `NBTHelper.readBlockPos`: an int array, or an old `{X, Y, Z}` compound.
pub fn read_block_pos(t: &Tag) -> Option<[i32; 3]> {
    match t {
        Tag::IntArray(v) if v.len() == 3 => Some([v[0], v[1], v[2]]),
        Tag::Compound(c) => Some([int(c, "X"), int(c, "Y"), int(c, "Z")]),
        _ => None,
    }
}

/// `NbtUtils.writeBlockPos`.
pub fn block_pos_tag(p: [i32; 3]) -> Tag {
    Tag::IntArray(vec![p[0], p[1], p[2]])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounding_follows_java() {
        let d = dim(OVERWORLD);
        // Math.round(-1.5) is -1 in Java (Rust's round gives -2).
        let l = NodeLoc::new([-0.75, 64.0, 0.25], &d);
        assert_eq!((l.x, l.y, l.z), (-1, 128, 1));
        assert_eq!(l.location(), [-0.5, 64.0, 0.5]);
    }

    #[test]
    fn adjacent_blocks_of_a_block_edge() {
        let d = dim(OVERWORLD);
        // The edge between (0,64,0) and (1,64,0) on a flat track: y 64 exactly, so the cells
        // at y 63 and 64 on both sides.
        let l = NodeLoc::new([1.0, 64.0, 0.5], &d);
        let mut adj = l.all_adjacent();
        adj.sort();
        assert_eq!(adj, vec![[0, 63, 0], [0, 64, 0], [1, 63, 0], [1, 64, 0]]);
    }
}
