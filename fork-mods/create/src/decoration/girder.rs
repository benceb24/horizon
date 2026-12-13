//! Metal girders (`decoration/girder/GirderBlock`): placement (`getStateForPlacement`) and the
//! neighbour rules (`updateShape`, `updateState`, `updateVerticalProperty`, `isConnected`) that
//! join girders into beams and poles. Their connected pole texture is a CTM rule (`tools/ct.py`).

use mod_api::{BlockPart, BlockState, LevelHost};

use crate::kinetics::geometry::Dir;

const GIRDER: &str = "create:metal_girder";
const ENCASED: &str = "create:metal_girder_encased_shaft";

fn id<'a>(level: &'a dyn LevelHost, s: BlockState) -> &'a str {
    level.state_block(s).unwrap_or("")
}

fn p<'a>(level: &'a dyn LevelHost, s: BlockState, key: &str) -> Option<&'a str> {
    level.state_property(s, key)
}

fn yes(level: &dyn LevelHost, s: BlockState, key: &str) -> bool {
    p(level, s, key) == Some("true")
}

fn set(level: &dyn LevelHost, s: BlockState, key: &str, v: bool) -> BlockState {
    level.state_with_property(s, key, if v { "true" } else { "false" }).unwrap_or(s)
}

fn at(level: &dyn LevelHost, pos: [i32; 3], d: Dir) -> Option<BlockState> {
    let n = d.normal();
    level.block_state([pos[0] + n[0], pos[1] + n[1], pos[2] + n[2]])
}

fn is_air(level: &dyn LevelHost, s: Option<BlockState>) -> bool {
    s.is_none_or(|s| matches!(id(level, s), "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"))
}

/// `isGirder`.
fn is_girder(level: &dyn LevelHost, s: BlockState) -> bool {
    matches!(id(level, s), GIRDER | ENCASED)
}

/// The property a side updates: `x`, `z`, `top` or `bottom`.
fn side_prop(d: Dir) -> &'static str {
    match d {
        Dir::East | Dir::West => "x",
        Dir::North | Dir::South => "z",
        Dir::Up => "top",
        Dir::Down => "bottom",
    }
}

/// `PlacardBlock.connectedDirection`: the side its back is on.
fn placard_back(level: &dyn LevelHost, s: BlockState) -> Option<Dir> {
    if id(level, s) != "create:placard" {
        return None;
    }
    match p(level, s, "face")? {
        "floor" => Some(Dir::Down),
        "ceiling" => Some(Dir::Up),
        _ => Dir::parse(p(level, s, "facing")?).map(Dir::opposite),
    }
}

/// `updateState(level, pos, state, d)`.
pub fn update_state(level: &dyn LevelHost, pos: [i32; 3], state: BlockState, d: Dir) -> BlockState {
    let prop = side_prop(d);
    let Some(side) = at(level, pos, d) else {
        return state;
    };
    if matches!(d, Dir::Up | Dir::Down) {
        return update_vertical(level, state, prop, side, d);
    }
    let axis = d.axis().name();
    if p(level, state, "axis") == Some(axis) {
        return set(level, state, prop, true);
    }
    let side_id = id(level, side);
    let joins = (side_id == ENCASED && p(level, side, "horizontal_axis") != Some(axis))
        || (side_id == id(level, state) && yes(level, side, prop))
        || (side_id == "create:nixie_tube" && p(level, side, "facing").and_then(Dir::parse) == Some(d))
        || placard_back(level, side) == Some(d);
    if joins {
        return set(level, state, prop, true);
    }
    state
}

/// `updateVerticalProperty`: a girder hangs on or stands on what is above or below.
fn update_vertical(level: &dyn LevelHost, state: BlockState, prop: &str, side: BlockState, d: Dir) -> BlockState {
    let side_id = id(level, side);
    let can = p(level, state, "axis") == Some("y")
        || is_girder(level, side)
        || yes(level, side, "up") && level.state_property(side, "north").is_some() // a wall's post
        || (side_id == "create:nixie_tube" && p(level, side, "facing").and_then(Dir::parse) == Some(d))
        || side_id.contains("display_board")
        || ((side_id.ends_with("lantern")) && (d == Dir::Down) == yes(level, side, "hanging"))
        || (side_id.ends_with("chain") && p(level, side, "axis") == Some("y"))
        || match p(level, side, "face") {
            Some("ceiling") => d == Dir::Down,
            Some("floor") => d == Dir::Up,
            _ => false,
        }
        || placard_back(level, side) == Some(d);
    if can { set(level, state, prop, true) } else { state }
}

/// `isConnected(world, pos, state, side)`: something holds the beam on that side.
fn is_connected(level: &dyn LevelHost, pos: [i32; 3], state: BlockState, side: Dir) -> bool {
    let axis = side.axis().name();
    if id(level, state) == GIRDER && !yes(level, state, if axis == "x" { "x" } else { "z" }) {
        return false;
    }
    let other = at(level, pos, side);
    if is_air(level, other) {
        return false;
    }
    let other = other.unwrap();
    if id(level, other) == "create:nixie_tube" && p(level, other, "facing").and_then(Dir::parse) == Some(side) {
        return true;
    }
    if placard_back(level, other) == Some(side) {
        return true;
    }
    // `isFaceFull(shape, opposite) && isSolid()`: a girder beam, or a full solid block.
    if is_girder(level, other) {
        return yes(level, other, side_prop(side)) || p(level, other, "horizontal_axis").is_some();
    }
    level.state_fluid_state(other).is_none_or(|f| f.is_empty()) && !id(level, other).contains("glass_pane")
}

/// `getStateForPlacement`.
pub fn placement(level: &dyn LevelHost, state: BlockState, pos: [i32; 3], face: Dir, water: bool) -> BlockState {
    let axis = face.axis().name();
    let mut s = set(level, state, "x", axis == "x");
    s = set(level, s, "z", axis == "z");
    s = level.state_with_property(s, "axis", axis).unwrap_or(s);
    for d in Dir::ALL {
        s = update_state(level, pos, s, d);
    }
    set(level, s, "waterlogged", water)
}

/// `updateShape(state, direction, ...)`.
pub fn update_shape(level: &dyn LevelHost, pos: [i32; 3], state: BlockState, direction: Dir) -> BlockState {
    let mut s = state;
    let axis = direction.axis();
    if !matches!(direction, Dir::Up | Dir::Down) {
        if p(level, s, "axis") != Some(axis.name())
            && !is_connected(level, pos, s, direction)
            && !is_connected(level, pos, s, direction.opposite())
        {
            s = set(level, s, side_prop(direction), false);
        }
    } else if p(level, s, "axis") != Some("y") {
        if is_air(level, at(level, pos, Dir::Up)) {
            s = set(level, s, "top", false);
        }
        if is_air(level, at(level, pos, Dir::Down)) {
            s = set(level, s, "bottom", false);
        }
    }
    for d in [Dir::of(axis, true), Dir::of(axis, false)] {
        s = update_state(level, pos, s, d);
    }
    s
}

fn dir_of(d: mod_api::Direction) -> Dir {
    Dir::from_offset(crate::fluids::dir_vec(d)).unwrap_or(Dir::Up)
}

/// The girder block.
pub struct GirderBlock;

#[mod_api::horizon_part]
impl BlockPart for GirderBlock {
    fn state_for_placement(&self, level: &dyn LevelHost, event: &mut mod_api::StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        let ctx = event.context;
        let pos = [ctx.pos.x, ctx.pos.y, ctx.pos.z];
        // `getFluidState(pos).getType() == Fluids.WATER`.
        let water = level
            .block_state_id("minecraft:water")
            .and_then(|s| level.state_fluid_state(s))
            .is_some_and(|w| event.fluid.fluid == w.fluid && event.fluid.source);
        Some(Some(placement(level, event.state, pos, dir_of(ctx.face), water)))
    }

    fn update_shape(&self, level: &mut dyn mod_api::LevelTicksHost, event: &mut mod_api::UpdateShapeEvent) -> Option<BlockState> {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let new = update_shape(&*level, pos, event.state, dir_of(event.direction));
        (new != event.state).then_some(new)
    }
}
