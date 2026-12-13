//! The mechanical crafter's connected textures (`CrafterCTBehaviour`, `ConnectedTextureBehaviour`,
//! `AllCTTypes`, `CTSpriteShiftEntry`): crafters facing the same way whose inputs are joined
//! (`CrafterHelper.areCraftersConnected`: the same controller) show their faces as one.
//!
//! Create picks the tiles while it bakes the block model, from both crafters' block-entity data,
//! which the port's connected textures (OptiFine CTM from block states) can't read. So the server
//! works the tiles out (Create's rules, below) and keeps them in the block entity
//! (`HorizonCT`: a tile index per face direction of the model, 0 for a face that joins nothing),
//! and the block entity draws the joined tiles over the block's faces: per direction, a model of
//! just that direction's shifted faces (`tools/decl/f4.py`) with its sprite moved to the tile.
//! Ponder scenes work the tiles out over the scene's blocks ([`update_scene`]).

use std::collections::HashMap;

use mod_api::{BlockEntityDrawContext, ClientHost, Compound, HostBlockStates, LevelRef, ServerHost, Tag, TerrainModelOptions, TerrainUvShift};

use super::crafter_input::Input;
use crate::kinetics::geometry::{Axis, Dir, add};
use crate::render::Models;

/// The tiles, one per model direction in [`Dir::ALL`] order (the model's north is the front).
pub const KEY: &str = "HorizonCT";
pub const ID: &str = "create:mechanical_crafter";

/// The overlay models (one per model direction, the front pointing north).
pub const PARTS: [crate::features::Part; 6] = [
    ("crafter_ct_down", "create:block/horizon/crafter_ct/down", Dir::North),
    ("crafter_ct_up", "create:block/horizon/crafter_ct/up", Dir::North),
    ("crafter_ct_north", "create:block/horizon/crafter_ct/north", Dir::North),
    ("crafter_ct_south", "create:block/horizon/crafter_ct/south", Dir::North),
    ("crafter_ct_west", "create:block/horizon/crafter_ct/west", Dir::North),
    ("crafter_ct_east", "create:block/horizon/crafter_ct/east", Dir::North),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Horizontal,
    Vertical,
    Omni,
}

impl Kind {
    /// `AllCTTypes` sheet size.
    fn sheet(self) -> i32 {
        if self == Kind::Omni { 8 } else { 2 }
    }
}

/// `CrafterCTBehaviour.getShift`: the sprite a world face of a crafter facing `facing` shifts,
/// the sheet and the type.
fn shift(facing: Dir, face: Dir) -> (&'static str, &'static str, Kind) {
    if facing.axis() == face.axis() {
        ("create:block/brass_casing", "create:block/brass_casing_connected", Kind::Omni)
    } else if face.axis() == Axis::Y && facing.axis() != Axis::X {
        // `CRAFTER_OTHERSIDE`.
        ("create:block/crafter_side", "create:block/crafter_side_connected", Kind::Horizontal)
    } else {
        ("create:block/crafter_side", "create:block/crafter_side_connected", Kind::Vertical)
    }
}

/// The model's direction `d` (front north) on a crafter facing `facing` (the blockstate's `y`).
fn to_world(d: Dir, facing: Dir) -> Dir {
    let turn = |d: Dir| match d {
        Dir::North => Dir::East,
        Dir::East => Dir::South,
        Dir::South => Dir::West,
        Dir::West => Dir::North,
        v => v,
    };
    let quarter = match facing {
        Dir::East => 1,
        Dir::South => 2,
        Dir::West => 3,
        _ => 0,
    };
    (0..quarter).fold(d, |d, _| turn(d))
}

/// `CrafterCTBehaviour.reverseUVs`.
fn reverse_uvs(facing: Dir, face: Dir) -> bool {
    if face.axis() != Axis::Y || facing.axis() == face.axis() {
        return false;
    }
    let negative = !facing.positive();
    if face == Dir::Down && facing.axis() == Axis::Z { !negative } else { negative }
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
struct Context {
    up: bool,
    down: bool,
    left: bool,
    right: bool,
    top_left: bool,
    top_right: bool,
    bottom_left: bool,
    bottom_right: bool,
}

/// `ConnectedTextureBehaviour.buildContext` for `face`; `connects` tests the block at an offset.
fn context(facing: Dir, face: Dir, kind: Kind, connects: &mut dyn FnMut([i32; 3]) -> bool) -> Context {
    let mut h = if face.axis() == Axis::X { Dir::South } else { Dir::West };
    let mut v = if face.axis() != Axis::Y { Dir::Up } else { Dir::North };
    if face.positive() {
        h = h.opposite();
    }
    if face == Dir::Down {
        v = v.opposite();
        h = h.opposite();
    }
    let flip = reverse_uvs(facing, face);
    let sh = if flip { -1 } else { 1 };
    let sv = sh;
    let (hn, vn) = (h.normal(), v.normal());
    let mut test = |a: i32, b: i32| connects([hn[0] * a + vn[0] * b, hn[1] * a + vn[1] * b, hn[2] * a + vn[2] * b]);
    let mut c = Context::default();
    if kind != Kind::Horizontal {
        c.up = test(0, sv);
        c.down = test(0, -sv);
    }
    if kind != Kind::Vertical {
        c.left = test(-sh, 0);
        c.right = test(sh, 0);
    }
    if kind == Kind::Omni {
        c.top_left = c.up && c.left && test(-sh, sv);
        c.top_right = c.up && c.right && test(sh, sv);
        c.bottom_left = c.down && c.left && test(-sh, -sv);
        c.bottom_right = c.down && c.right && test(sh, -sv);
    }
    c
}

/// `AllCTTypes.getTextureIndex`.
fn index(kind: Kind, c: Context) -> i32 {
    match kind {
        Kind::Horizontal => c.right as i32 + 2 * c.left as i32,
        Kind::Vertical => c.up as i32 + 2 * c.down as i32,
        Kind::Omni => {
            let (mut x, mut y) = (0, 0);
            let borders = (!c.up) as i32 + (!c.down) as i32 + (!c.left) as i32 + (!c.right) as i32;
            x += c.up as i32 + 2 * c.down as i32;
            y += c.left as i32 + 2 * c.right as i32;
            if borders == 0 {
                x += c.top_right as i32 + 2 * c.top_left as i32;
                y += 2 * c.bottom_right as i32 + c.bottom_left as i32;
            }
            if borders == 1 {
                if !c.right && (c.top_left || c.bottom_left) {
                    y = 4;
                    x = -1 + c.bottom_left as i32 + 2 * c.top_left as i32;
                }
                if !c.left && (c.top_right || c.bottom_right) {
                    y = 5;
                    x = -1 + c.bottom_right as i32 + 2 * c.top_right as i32;
                }
                if !c.down && (c.top_left || c.top_right) {
                    y = 6;
                    x = -1 + c.top_left as i32 + 2 * c.top_right as i32;
                }
                if !c.up && (c.bottom_left || c.bottom_right) {
                    y = 7;
                    x = -1 + c.bottom_left as i32 + 2 * c.bottom_right as i32;
                }
            }
            if borders == 2
                && ((c.up && c.left && c.top_left)
                    || (c.down && c.left && c.bottom_left)
                    || (c.up && c.right && c.top_right)
                    || (c.down && c.right && c.bottom_right))
            {
                x += 3;
            }
            x + 8 * y
        }
    }
}

/// The tiles of the crafter at `pos` facing `facing` with input `own`; `crafter(p)` gives the
/// facing and input of a crafter at `p` (`None`: none there).
fn tiles(pos: [i32; 3], facing: Dir, own: &Input, crafter: &mut dyn FnMut([i32; 3]) -> Option<(Dir, Input)>) -> Vec<i32> {
    let mut seen: HashMap<[i32; 3], Option<(Dir, Input)>> = HashMap::new();
    let mine = add(pos, own.data[0]);
    // `CrafterCTBehaviour.connectsTo`: the same block, facing the same way, the same controller.
    let mut connects = |offset: [i32; 3]| {
        let at = add(pos, offset);
        let other = seen.entry(at).or_insert_with(|| crafter(at));
        other.as_ref().is_some_and(|(f, input)| *f == facing && add(at, input.data[0]) == mine)
    };
    Dir::ALL
        .into_iter()
        .map(|d| {
            let face = to_world(d, facing);
            let (_, _, kind) = shift(facing, face);
            index(kind, context(facing, face, kind, &mut connects))
        })
        .collect()
}

fn read(nbt: &Compound) -> Option<&[i32]> {
    match nbt.get(&KEY.into()) {
        Some(Tag::IntArray(v)) if v.len() == 6 => Some(v),
        _ => None,
    }
}

/// Writes the tiles into `nbt`; true when they changed.
fn write(nbt: &mut Compound, tiles: Vec<i32>) -> bool {
    if read(nbt) == Some(tiles.as_slice()) {
        return false;
    }
    if tiles.iter().all(|t| *t == 0) && read(nbt).is_none() {
        return false;
    }
    nbt.insert(KEY.into(), Tag::IntArray(tiles));
    true
}

/// The crafter's server tick (`nbt` is its own data, checked out): works its tiles out again
/// every few ticks and sends them when they change.
pub fn update(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], nbt: &mut Compound, game_time: i64) {
    let phase = (pos[0] * 7 + pos[1] * 13 + pos[2] * 31) as i64;
    if (game_time + phase).rem_euclid(4) != 0 {
        return;
    }
    let Some(facing) = level.block_property(&*host, pos, "facing").and_then(|f| Dir::parse(&f)) else {
        return;
    };
    let own = Input::read(nbt);
    let found = {
        let host = &*host;
        let mut crafter = |p: [i32; 3]| {
            if !level.block(host, p).is_some_and(|b| b.id(host) == ID) {
                return None;
            }
            let f = level.block_property(host, p, "facing").and_then(|f| Dir::parse(&f))?;
            if f != facing {
                return None;
            }
            let data = host.block_entity(level, p)?.data(host)?;
            Some((f, Input::read(&data)))
        };
        tiles(pos, facing, &own, &mut crafter)
    };
    if write(nbt, found) {
        host.block_entity_sync(pos);
    }
}

/// The tiles of every crafter in a ponder scene's blocks.
pub fn update_scene(blocks: &mut HashMap<[i32; 3], crate::ponder::level::Block>) {
    let crafters: HashMap<[i32; 3], (Dir, Input)> = blocks
        .iter()
        .filter(|(_, b)| b.state.name == ID)
        .filter_map(|(p, b)| {
            let f = b.state.get("facing").and_then(Dir::parse)?;
            let input = b.nbt.as_ref().map(Input::read).unwrap_or_else(|| Input::read(&Compound::new()));
            Some((*p, (f, input)))
        })
        .collect();
    for (p, (f, input)) in &crafters {
        let found = tiles(*p, *f, input, &mut |q| crafters.get(&q).cloned());
        if let Some(b) = blocks.get_mut(p) {
            write(b.nbt.get_or_insert_with(Compound::new), found);
        }
    }
}

struct Scene<'a>(&'a mut crate::ponder::level::SceneLevel);

impl super::crafter_input::Inputs for Scene<'_> {
    fn input(&self, pos: [i32; 3]) -> Option<Input> {
        let b = self.0.get(pos).filter(|b| b.state.name == ID)?;
        Some(b.nbt.as_ref().map(Input::read).unwrap_or_else(|| Input::read(&Compound::new())))
    }
    fn store(&mut self, pos: [i32; 3], input: &Input) {
        if let Some(nbt) = self.0.nbt_mut(pos) {
            input.write(nbt);
        }
    }
}

/// `connectCrafterInvs` in a ponder scene: joins (or splits) the inputs, then the tiles follow.
pub fn toggle_scene(level: &mut crate::ponder::level::SceneLevel, a: [i32; 3], b: [i32; 3]) {
    super::crafter_input::toggle_in(&mut Scene(level), a, b);
    update_scene(&mut level.blocks);
    level.revision += 1;
}

/// Draws the joined tiles over the crafter's faces.
pub fn draw(host: &dyn ClientHost, models: &Models, pos: [i32; 3], state: mod_api::BlockState, nbt: &Compound, draw: &mut dyn BlockEntityDrawContext) {
    let Some(tiles) = read(nbt) else { return };
    if tiles.iter().all(|t| *t == 0) {
        return;
    }
    let Some(facing) = state.property(&host.block_states(), "facing").ok().flatten().and_then(Dir::parse) else {
        return;
    };
    for (d, tile) in Dir::ALL.into_iter().zip(tiles.iter().copied()) {
        if tile <= 0 {
            continue;
        }
        let face = to_world(d, facing);
        let (source, target, kind) = shift(facing, face);
        let Some(model) = models.get(&format!("crafter_ct_{}", d.name()), facing) else { continue };
        let n = kind.sheet();
        let s = 1.0 / n as f32;
        let uv = TerrainUvShift::new(source, target, [s, s], [(tile % n) as f32 * s, (tile / n) as f32 * s]);
        draw.push();
        crate::render_logistics::front_light(host, pos, face, draw);
        // Just over the block's own faces, so the tiles cover them.
        draw.translate([0.5; 3]);
        draw.scale([1.004; 3]);
        draw.translate([-0.5; 3]);
        let _ = draw.terrain_model(model, TerrainModelOptions::default().with_uv_shift(uv));
        draw.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(pos: [i32; 3], joined: &[[i32; 3]]) -> impl FnMut([i32; 3]) -> Option<(Dir, Input)> {
        let joined = joined.to_vec();
        move |p| joined.contains(&p).then(|| (Dir::North, Input { controller: false, data: vec![[pos[0] - p[0], pos[1] - p[1], pos[2] - p[2]]] }))
    }

    #[test]
    fn a_lone_crafter_joins_nothing() {
        let own = Input { controller: true, data: vec![[0, 0, 0]] };
        assert_eq!(tiles([0, 0, 0], Dir::North, &own, &mut |_| None), vec![0; 6]);
    }

    #[test]
    fn a_crafter_with_one_above_in_its_group() {
        // Facing north, the one above joined: the sides show the bottom end of a vertical strip
        // (`up`: index 1), the front the omnidirectional tile joined upward only (tileX 1).
        let own = Input { controller: true, data: vec![[0, 0, 0], [0, 1, 0]] };
        let t = tiles([0, 0, 0], Dir::North, &own, &mut grid([0, 0, 0], &[[0, 1, 0]]));
        assert_eq!(t[Dir::East.index()], 1);
        assert_eq!(t[Dir::West.index()], 1);
        assert_eq!(t[Dir::North.index()], 1);
        assert_eq!(t[Dir::Up.index()], 0);
    }

    #[test]
    fn neighbours_in_another_group_stay_apart() {
        let own = Input { controller: true, data: vec![[0, 0, 0]] };
        let mut other = |p: [i32; 3]| (p == [0, 1, 0]).then(|| (Dir::North, Input { controller: true, data: vec![[0, 0, 0]] }));
        assert_eq!(tiles([0, 0, 0], Dir::North, &own, &mut other), vec![0; 6]);
    }
}
