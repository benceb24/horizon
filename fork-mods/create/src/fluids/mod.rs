//! Create's fluids: tanks (`FluidTankBlockEntity`), pipes and pumps with Create's pressure
//! propagation (`FluidTransportBehaviour`, `PipeConnection`, `FluidNetwork`, `PumpBlockEntity`),
//! open pipe ends (`OpenEndedPipe`), spouts and item drains.
//!
//! Blocks of the port that hold fluid answer the game's `FLUIDS` capability ([`tanks`]), so
//! other mods' pipes and the game's buckets reach them, and Create's pipes reach other mods'
//! tanks and the game's cauldrons through it ([`handler`]).

pub mod boiler;
pub mod drain;
pub mod handler;
pub mod hose;
pub mod open_end;
pub mod pipes;
pub mod reactions;
pub mod spout;
pub mod steam;
pub mod tank;
pub mod tanks;
pub mod transport;

use mod_api::{Compound, FluidStack, Host, Tag};

pub type Pos = [i32; 3];

/// A bucket in millibuckets.
pub const BUCKET: u32 = 1000;

pub fn offset(pos: Pos, d: mod_api::Direction) -> Pos {
    let [x, y, z] = dir_vec(d);
    [pos[0] + x, pos[1] + y, pos[2] + z]
}

pub fn dir_vec(d: mod_api::Direction) -> [i32; 3] {
    use mod_api::Direction as D;
    match d {
        D::Down => [0, -1, 0],
        D::Up => [0, 1, 0],
        D::North => [0, 0, -1],
        D::South => [0, 0, 1],
        D::West => [-1, 0, 0],
        D::East => [1, 0, 0],
    }
}

/// Create's `Iterate.directions`: down, up, north, south, west, east.
pub const DIRECTIONS: [mod_api::Direction; 6] = [
    mod_api::Direction::Down,
    mod_api::Direction::Up,
    mod_api::Direction::North,
    mod_api::Direction::South,
    mod_api::Direction::West,
    mod_api::Direction::East,
];

pub fn dir_index(d: mod_api::Direction) -> usize {
    DIRECTIONS.iter().position(|x| *x == d).unwrap_or(0)
}

pub fn opposite(d: mod_api::Direction) -> mod_api::Direction {
    use mod_api::Direction as D;
    match d {
        D::Down => D::Up,
        D::Up => D::Down,
        D::North => D::South,
        D::South => D::North,
        D::West => D::East,
        D::East => D::West,
    }
}

pub fn dir_name(d: mod_api::Direction) -> &'static str {
    use mod_api::Direction as D;
    match d {
        D::Down => "down",
        D::Up => "up",
        D::North => "north",
        D::South => "south",
        D::West => "west",
        D::East => "east",
    }
}

pub fn parse_dir(s: &str) -> Option<mod_api::Direction> {
    DIRECTIONS.iter().copied().find(|d| dir_name(*d) == s)
}

/// 0 for x, 1 for y, 2 for z.
pub fn axis_of(d: mod_api::Direction) -> usize {
    use mod_api::Direction as D;
    match d {
        D::West | D::East => 0,
        D::Down | D::Up => 1,
        D::North | D::South => 2,
    }
}

/// The registry name of a stack's fluid.
pub fn fluid_id(host: &dyn Host, stack: &FluidStack) -> Option<String> {
    Some(mod_api::backend_of(host)?.fluid_key_id(stack.key()?))
}

/// `amount` of fluid `id`, none for an unknown fluid.
pub fn stack_of(host: &dyn Host, id: &str, amount: u32) -> Option<FluidStack> {
    Some(FluidStack::new(host.fluid_key(id)?, amount))
}

/// A world fluid's still form: `minecraft:flowing_water` is water.
pub fn still_id(id: &str) -> String {
    match id.split_once(':') {
        Some((ns, path)) => match path.strip_prefix("flowing_") {
            Some(rest) => format!("{ns}:{rest}"),
            None => id.to_owned(),
        },
        None => id.to_owned(),
    }
}

/// Create's 1.21.1 `FluidStack.saveOptional`: `{id, amount}`, with `components` when it has any.
pub fn to_nbt(host: &dyn Host, stack: &FluidStack) -> Tag {
    let mut c = Compound::new();
    if let Some(id) = fluid_id(host, stack) {
        c.insert("id".into(), Tag::String(id.as_str().into()));
        c.insert("amount".into(), Tag::Int(stack.amount as i32));
    }
    if let Some(components) = stack.components.as_deref()
        && !components.as_nbt().is_empty()
    {
        c.insert(
            "components".into(),
            Tag::Compound(components.as_nbt().clone()),
        );
    }
    Tag::Compound(c)
}

pub fn from_nbt(host: &dyn Host, tag: Option<&Tag>) -> Option<FluidStack> {
    let Some(Tag::Compound(c)) = tag else {
        return None;
    };
    let Some(Tag::String(id)) = c.get(&"id".into()) else {
        return None;
    };
    let amount = match c.get(&"amount".into()) {
        Some(Tag::Int(v)) => (*v).max(0) as u32,
        _ => 0,
    };
    if amount == 0 {
        return None;
    }
    let mut stack = stack_of(host, &id.to_string_lossy(), amount)?;
    if let Some(Tag::Compound(components)) = c.get(&"components".into()) {
        stack.components = Some(Box::new(components.clone().into()));
    }
    Some(stack)
}

pub fn same(a: &FluidStack, b: &FluidStack) -> bool {
    a.same_fluid_same_components(b)
}

pub fn get_int(c: &Compound, key: &str) -> i32 {
    match c.get(&key.into()) {
        Some(Tag::Int(v)) => *v,
        Some(Tag::Byte(v)) => *v as i32,
        Some(Tag::Short(v)) => *v as i32,
        _ => 0,
    }
}

pub fn pos_tag(pos: Pos) -> Tag {
    Tag::IntArray(pos.to_vec())
}

pub fn get_pos(c: &Compound, key: &str) -> Option<Pos> {
    match c.get(&key.into()) {
        Some(Tag::IntArray(v)) if v.len() == 3 => Some([v[0], v[1], v[2]]),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flowing_fluids_are_their_still_form() {
        assert_eq!(still_id("minecraft:flowing_water"), "minecraft:water");
        assert_eq!(still_id("create:flowing_honey"), "create:honey");
        assert_eq!(still_id("create:honey"), "create:honey");
    }

    #[test]
    fn directions_step_and_turn() {
        for d in DIRECTIONS {
            let [x, y, z] = dir_vec(d);
            let [a, b, c] = dir_vec(opposite(d));
            assert_eq!([x + a, y + b, z + c], [0, 0, 0]);
            assert_eq!(parse_dir(dir_name(d)), Some(d));
            assert_eq!(axis_of(d), axis_of(opposite(d)));
        }
    }
}
