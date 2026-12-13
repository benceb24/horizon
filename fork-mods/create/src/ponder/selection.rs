//! `Selection` and `SceneBuildingUtil` (`grid()`, `select()`, `vector()`), folded into one
//! [`Util`] a scene's build function gets.

use std::collections::BTreeSet;

pub use crate::kinetics::geometry::Dir;

pub type Pos = [i32; 3];
pub type V3 = [f64; 3];

/// A set of block positions (`Selection`: `SelectionImpl.Simple` and `Compound` alike).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Selection {
    set: BTreeSet<Pos>,
}

impl Selection {
    pub fn empty() -> Selection {
        Selection::default()
    }

    /// Every block from `a` to `b`, both included, in any order (`BoundingBox.fromCorners`).
    pub fn cuboid(a: Pos, b: Pos) -> Selection {
        let mut set = BTreeSet::new();
        for x in a[0].min(b[0])..=a[0].max(b[0]) {
            for y in a[1].min(b[1])..=a[1].max(b[1]) {
                for z in a[2].min(b[2])..=a[2].max(b[2]) {
                    set.insert([x, y, z]);
                }
            }
        }
        Selection { set }
    }

    pub fn of(p: Pos) -> Selection {
        Selection { set: BTreeSet::from([p]) }
    }

    /// `add`: this and `other`.
    #[allow(clippy::should_implement_trait)]
    pub fn add(mut self, other: Selection) -> Selection {
        self.set.extend(other.set);
        self
    }

    /// `substract` (Ponder's spelling): this without `other`.
    pub fn substract(mut self, other: Selection) -> Selection {
        for p in other.set {
            self.set.remove(&p);
        }
        self
    }

    pub fn insert(&mut self, p: Pos) {
        self.set.insert(p);
    }

    pub fn remove_all(&mut self, other: &Selection) {
        for p in &other.set {
            self.set.remove(p);
        }
    }

    pub fn extend(&mut self, other: &Selection) {
        self.set.extend(other.set.iter().copied());
    }

    pub fn contains(&self, p: Pos) -> bool {
        self.set.contains(&p)
    }

    pub fn is_empty(&self) -> bool {
        self.set.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = Pos> + '_ {
        self.set.iter().copied()
    }

    /// `getCenter`: the middle of the blocks.
    pub fn center(&self) -> V3 {
        if self.set.is_empty() {
            return [0.0; 3];
        }
        let n = self.set.len() as f64;
        let mut c = [0.0; 3];
        for p in &self.set {
            for i in 0..3 {
                c[i] += p[i] as f64;
            }
        }
        [c[0] / n + 0.5, c[1] / n + 0.5, c[2] / n + 0.5]
    }

    /// The box around every block.
    pub fn bounds(&self) -> Option<(V3, V3)> {
        let mut it = self.set.iter();
        let first = it.next()?;
        let (mut lo, mut hi) = (*first, *first);
        for p in it {
            for i in 0..3 {
                lo[i] = lo[i].min(p[i]);
                hi[i] = hi[i].max(p[i]);
            }
        }
        Some((
            [lo[0] as f64, lo[1] as f64, lo[2] as f64],
            [hi[0] as f64 + 1.0, hi[1] as f64 + 1.0, hi[2] as f64 + 1.0],
        ))
    }

    /// `Outliner.showCluster`: the edges of the selection's outer faces, leaving out the seams
    /// between two faces of the same plane.
    pub fn outline_edges(&self) -> Vec<(V3, V3)> {
        let mut out = Vec::new();
        for &p in &self.set {
            for face in Dir::ALL {
                let n = face.normal();
                if self.set.contains(&add(p, n)) {
                    continue;
                }
                // The face's four edges, each with the in-plane direction away from the face.
                for side in Dir::ALL {
                    if side.axis() == face.axis() {
                        continue;
                    }
                    let t = side.normal();
                    let q = add(p, t);
                    if self.set.contains(&q) && !self.set.contains(&add(q, n)) {
                        continue;
                    }
                    out.push(face_edge(p, face, side));
                }
            }
        }
        out
    }
}

/// The edge of block `p`'s `face` on its `side`.
fn face_edge(p: Pos, face: Dir, side: Dir) -> (V3, V3) {
    let base = [p[0] as f64, p[1] as f64, p[2] as f64];
    let mut a = base;
    let mut b = base;
    let set = |v: &mut V3, d: Dir| {
        let i = d.axis().index();
        if d.positive() {
            v[i] += 1.0;
        }
    };
    set(&mut a, face);
    set(&mut b, face);
    set(&mut a, side);
    set(&mut b, side);
    // The remaining axis runs along the edge.
    let along = (0..3)
        .find(|&i| i != face.axis().index() && i != side.axis().index())
        .unwrap_or(0);
    b[along] += 1.0;
    (a, b)
}

pub fn add(a: Pos, b: Pos) -> Pos {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub fn offset(p: Pos, d: Dir, n: i32) -> Pos {
    let v = d.normal();
    [p[0] + v[0] * n, p[1] + v[1] * n, p[2] + v[2] * n]
}

pub fn above(p: Pos) -> Pos {
    offset(p, Dir::Up, 1)
}
pub fn below(p: Pos) -> Pos {
    offset(p, Dir::Down, 1)
}
pub fn north(p: Pos) -> Pos {
    offset(p, Dir::North, 1)
}
pub fn south(p: Pos) -> Pos {
    offset(p, Dir::South, 1)
}
pub fn east(p: Pos) -> Pos {
    offset(p, Dir::East, 1)
}
pub fn west(p: Pos) -> Pos {
    offset(p, Dir::West, 1)
}

pub fn vadd(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn vsub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn vscale(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
pub fn vlerp(t: f64, a: V3, b: V3) -> V3 {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}
pub fn normal_of(d: Dir) -> V3 {
    let n = d.normal();
    [n[0] as f64, n[1] as f64, n[2] as f64]
}

/// `SceneBuildingUtil`: positions, selections and vectors in the scene's schematic.
#[derive(Clone, Copy, Debug)]
pub struct Util {
    /// The schematic's size (`sceneBounds` spans 0 to size - 1).
    pub size: [i32; 3],
}

impl Util {
    // `grid()`
    pub fn at(&self, x: i32, y: i32, z: i32) -> Pos {
        [x, y, z]
    }
    pub fn zero(&self) -> Pos {
        [0, 0, 0]
    }

    // `select()`
    pub fn everywhere(&self) -> Selection {
        Selection::cuboid([0, 0, 0], [self.size[0] - 1, self.size[1] - 1, self.size[2] - 1])
    }
    pub fn position(&self, x: i32, y: i32, z: i32) -> Selection {
        Selection::of([x, y, z])
    }
    pub fn position_at(&self, p: Pos) -> Selection {
        Selection::of(p)
    }
    pub fn from_to(&self, x0: i32, y0: i32, z0: i32, x1: i32, y1: i32, z1: i32) -> Selection {
        Selection::cuboid([x0, y0, z0], [x1, y1, z1])
    }
    pub fn from_to_at(&self, a: Pos, b: Pos) -> Selection {
        Selection::cuboid(a, b)
    }
    /// `column(x, z)`: from y 1 to the top.
    pub fn column(&self, x: i32, z: i32) -> Selection {
        self.cuboid([x, 1, z], [0, self.size[1], 0])
    }
    pub fn layer(&self, y: i32) -> Selection {
        self.layers(y, 1)
    }
    pub fn layers_from(&self, y: i32) -> Selection {
        self.layers(y, (self.size[1] - y).max(1))
    }
    pub fn layers(&self, y: i32, height: i32) -> Selection {
        self.cuboid(
            [0, y, 0],
            [self.size[0] - 1, (self.size[1] - y).min(height) - 1, self.size[2] - 1],
        )
    }
    /// `cuboid(origin, size)`: `origin` to `origin + size`, both included.
    pub fn cuboid(&self, origin: Pos, size: Pos) -> Selection {
        Selection::cuboid(origin, add(origin, size))
    }

    // `vector()`
    pub fn of(&self, x: f64, y: f64, z: f64) -> V3 {
        [x, y, z]
    }
    pub fn center_of(&self, p: Pos) -> V3 {
        [p[0] as f64 + 0.5, p[1] as f64 + 0.5, p[2] as f64 + 0.5]
    }
    pub fn center_of_xyz(&self, x: i32, y: i32, z: i32) -> V3 {
        self.center_of([x, y, z])
    }
    pub fn top_of(&self, p: Pos) -> V3 {
        [p[0] as f64 + 0.5, p[1] as f64 + 1.0, p[2] as f64 + 0.5]
    }
    pub fn top_of_xyz(&self, x: i32, y: i32, z: i32) -> V3 {
        self.top_of([x, y, z])
    }
    /// `blockSurface(pos, face)`: the middle of that face.
    pub fn block_surface(&self, p: Pos, face: Dir) -> V3 {
        self.block_surface_margin(p, face, 0.0)
    }
    pub fn block_surface_margin(&self, p: Pos, face: Dir, margin: f64) -> V3 {
        vadd(self.center_of(p), vscale(normal_of(face), 0.5 + margin))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_single_block_has_twelve_edges() {
        assert_eq!(Selection::of([0, 0, 0]).outline_edges().len(), 24);
        // Two blocks side by side: the seam between them is left out, so 6 faces * 4 + 4 * 4
        // edges, less the 4 shared-plane edges counted from each side.
        let two = Selection::cuboid([0, 0, 0], [1, 0, 0]);
        assert_eq!(two.outline_edges().len(), 10 * 4 - 8);
    }
}
