//! How a copycat draws its material (`CopycatPanelModel`, `CopycatStepModel`).
//!
//! Create crops the material's quads to boxes of the block (`BakedModelHelper.cropAndMove`) and
//! moves them: a panel is the material's outer 1/16 on its back and the outer 2/16 on its front,
//! pushed together; a step is four 4×4 strips of the material's edges. Each [`Piece`] here is one
//! such box with its move and the sides it leaves out, in the same numbers. The material's faces
//! come from `ClientHost::block_sprites`; `FaceSprite::quad_on` cuts each to a box with the texture
//! running as on the material's own side.

use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::{BlockEntitySubmitEvent, BlockSprites, BlockState, ClientHost};

use super::{STEP, material};
use crate::kinetics::geometry::{Axis, Dir};

/// One box of the material, moved by `shift`, without the faces on `skip`'s sides.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    /// `[x0, y0, z0, x1, y1, z1]` in blocks.
    pub from_to: [f32; 6],
    pub shift: [f32; 3],
    pub skip: [Dir; 2],
}

fn axis_index(a: Axis) -> usize {
    match a {
        Axis::X => 0,
        Axis::Y => 1,
        Axis::Z => 2,
    }
}

/// The box between depths `t0` and `t1` along `d` (0 at its back face, 1 at its front), whole
/// across the other axes.
fn slab(d: Dir, t0: f32, t1: f32) -> [f32; 6] {
    let i = axis_index(d.axis());
    let positive = d.normal()[i] > 0;
    let (lo, hi) = if positive { (t0, t1) } else { (1.0 - t1, 1.0 - t0) };
    let mut b = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    b[i] = lo;
    b[i + 3] = hi;
    b
}

fn intersect(a: [f32; 6], b: [f32; 6]) -> [f32; 6] {
    [a[0].max(b[0]), a[1].max(b[1]), a[2].max(b[2]), a[3].min(b[3]), a[4].min(b[4]), a[5].min(b[5])]
}

/// `by` blocks along `d`.
fn along(d: Dir, by: f32) -> [f32; 3] {
    let n = d.normal();
    [n[0] as f32 * by, n[1] as f32 * by, n[2] as f32 * by]
}

fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// `CopycatPanelModel.getCroppedQuads`: the front 1/16 as it is (without its back face), and the
/// back 2/16 moved 13/16 towards it (without its front face).
pub fn panel_pieces(facing: Dir) -> [Piece; 2] {
    [
        Piece { from_to: slab(facing, 0.0, 1.0 / 16.0), shift: [0.0; 3], skip: [facing, facing] },
        Piece {
            from_to: slab(facing, 14.0 / 16.0, 1.0),
            shift: along(facing, -13.0 / 16.0),
            skip: [facing.opposite(), facing.opposite()],
        },
    ]
}

/// `CopycatStepModel.getCroppedQuads`: the material's four 4×4 edge strips along the step, its
/// front ones moved half a block back, its top ones moved down to the step's half (or its bottom
/// ones up, for a top step).
pub fn step_pieces(facing: Dir, upper: bool) -> [Piece; 4] {
    let mut out = [Piece { from_to: [0.0; 6], shift: [0.0; 3], skip: [Dir::Up; 2] }; 4];
    let mut i = 0;
    for top in [true, false] {
        for front in [true, false] {
            // `front` is the strip nearest the step's open side (against `facing`).
            let depth = if front { slab(facing, 0.0, 0.25) } else { slab(facing, 0.75, 1.0) };
            let height = if top { slab(Dir::Up, 0.75, 1.0) } else { slab(Dir::Up, 0.0, 0.25) };
            let mut shift = if front { along(facing, 0.5) } else { [0.0; 3] };
            if top != upper {
                shift = add(shift, along(Dir::Up, if upper { 0.5 } else { -0.5 }));
            }
            let skip_side = if front { facing } else { facing.opposite() };
            let skip_height = if top { Dir::Down } else { Dir::Up };
            out[i] = Piece { from_to: intersect(depth, height), shift, skip: [skip_side, skip_height] };
            i += 1;
        }
    }
    out
}

/// The side's two axes, as `FaceSprite::rect` and `quad_on` take them.
fn side_axes(d: Dir) -> (usize, usize) {
    match d.axis() {
        Axis::Y => (0, 2),
        Axis::Z => (0, 1),
        Axis::X => (2, 1),
    }
}

/// The material states' sides, by state text, for the resources they were read from.
static SPRITES: Mutex<Option<(u64, HashMap<String, Option<(BlockState, BlockSprites)>>)>> = Mutex::new(None);

fn sprites(host: &dyn ClientHost, material: &str) -> Option<(BlockState, BlockSprites)> {
    let version = host.block_sprites_version();
    let mut all = SPRITES.lock().unwrap();
    if all.as_ref().is_none_or(|(v, _)| *v != version) {
        *all = Some((version, HashMap::new()));
    }
    let (_, map) = all.as_mut()?;
    map.entry(material.to_owned())
        .or_insert_with(|| {
            let state = host.block_state_id(material)?;
            let sides = host.block_sprites(&[state]).into_iter().next().flatten()?;
            Some((state, sides))
        })
        .clone()
}

pub fn draw(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    let material = material(&event.entity.nbt);
    let Some((state, sides)) = sprites(host, &material).or_else(|| sprites(host, super::BASE)) else { return };
    let prop = |k: &str| crate::redstone::state::prop(host, event.state, k);
    let facing = prop("facing").and_then(|f| Dir::parse(&f));
    let pieces: Vec<Piece> = if event.block == STEP {
        step_pieces(facing.unwrap_or(Dir::South), prop("half").as_deref() == Some("top")).to_vec()
    } else {
        panel_pieces(facing.unwrap_or(Dir::Up)).to_vec()
    };
    let pos = event.pos;
    let draw = &mut *event.draw;
    for piece in pieces {
        let b = piece.from_to;
        for d in Dir::ALL {
            if piece.skip.contains(&d) {
                continue;
            }
            let i = axis_index(d.axis());
            let positive = d.normal()[i] > 0;
            let (a, c) = side_axes(d);
            for face in &sides.sides[d.index()] {
                // `cropAndMove` clamps the face into the box: a face beyond it lies on its edge.
                let plane = if positive { 1.0 - face.inset } else { face.inset }.clamp(b[i], b[i + 3]);
                let [a0, c0, a1, c1] = face.rect;
                let (lo_a, hi_a) = (a0.min(a1).max(b[a]), a0.max(a1).min(b[a + 3]));
                let (lo_c, hi_c) = (c0.min(c1).max(b[c]), c0.max(c1).min(b[c + 3]));
                if hi_a - lo_a < 1e-4 || hi_c - lo_c < 1e-4 {
                    continue;
                }
                let mut from = [0.0; 3];
                let mut to = [0.0; 3];
                from[i] = plane;
                to[i] = plane;
                from[a] = lo_a;
                to[a] = hi_a;
                from[c] = lo_c;
                to[c] = hi_c;
                let Some((corners, uv)) = face.quad_on(crate::logistics::funnel::api_dir(d), from, to) else { continue };
                let corners = corners.map(|p| add(p, piece.shift));
                let tint = if face.tint_index >= 0 {
                    host.block_tint_color(state, face.tint_index, pos).unwrap_or(0xFF_FFFF)
                } else {
                    0xFF_FFFF
                };
                draw.quad(&face.texture, corners, uv, tint);
            }
        }
    }
    draw.keep();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: [f32; 6], b: [f32; 6]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6)
    }

    /// Where each piece ends up after its move: together they fill Create's shape.
    fn placed(p: &Piece) -> [f32; 6] {
        let b = p.from_to;
        let s = p.shift;
        [b[0] + s[0], b[1] + s[1], b[2] + s[2], b[3] + s[0], b[4] + s[1], b[5] + s[2]]
    }

    #[test]
    fn a_floor_panel_is_three_texels_thick_with_the_top_two_from_the_material_top() {
        let [front, back] = panel_pieces(Dir::Up);
        assert!(close(placed(&front), [0.0, 0.0, 0.0, 1.0, 1.0 / 16.0, 1.0]));
        assert!(close(back.from_to, [0.0, 14.0 / 16.0, 0.0, 1.0, 1.0, 1.0]));
        assert!(close(placed(&back), [0.0, 1.0 / 16.0, 0.0, 1.0, 3.0 / 16.0, 1.0]));
        assert_eq!(front.skip[0], Dir::Up);
        assert_eq!(back.skip[0], Dir::Down);
    }

    #[test]
    fn a_north_panel_sits_on_the_south_side_as_casing_3px_does() {
        let [front, back] = panel_pieces(Dir::North);
        assert!(close(placed(&front), [0.0, 0.0, 15.0 / 16.0, 1.0, 1.0, 1.0]));
        assert!(close(placed(&back), [0.0, 0.0, 13.0 / 16.0, 1.0, 1.0, 15.0 / 16.0]));
    }

    #[test]
    fn a_bottom_south_step_fills_the_south_lower_quarter() {
        let pieces = step_pieces(Dir::South, false);
        let mut lo = [1.0f32; 3];
        let mut hi = [0.0f32; 3];
        for p in &pieces {
            let b = placed(p);
            for i in 0..3 {
                lo[i] = lo[i].min(b[i]);
                hi[i] = hi[i].max(b[i + 3]);
            }
        }
        assert_eq!((lo, hi), ([0.0, 0.0, 0.5], [1.0, 0.5, 1.0]));
        // The top front strip comes from the material's top north edge.
        assert!(close(pieces[0].from_to, [0.0, 0.75, 0.0, 1.0, 1.0, 0.25]));
        assert_eq!(pieces[0].skip, [Dir::South, Dir::Down]);
    }

    #[test]
    fn a_top_step_moves_its_bottom_strips_up() {
        let pieces = step_pieces(Dir::East, true);
        let bottom_back = placed(&pieces[3]);
        assert!(close(bottom_back, [0.75, 0.5, 0.0, 1.0, 0.75, 1.0]));
    }
}
