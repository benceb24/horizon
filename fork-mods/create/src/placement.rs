//! How Create's blocks orient themselves when placed (`getStateForPlacement`).
//!
//! Kinetic blocks follow Create's rules: a shaft or cogwheel lines up with the shaft it is placed
//! against (`RotatedPillarKineticBlock.getPreferredAxis`), a crank sits on the face it is placed on,
//! a motor faces the shaft beside it (`DirectionalKineticBlock.getPreferredFacing`). The other
//! blocks whose facing or axis the port declares (no vanilla template places them) face away from
//! the player, as Create's `DirectionalBlock`s and `HorizontalDirectionalBlock`s do.

use mod_api::{BlockState, LevelHost, StateForPlacementEvent};

use crate::kinetics::geometry::{Axis, Dir, add};
use crate::kinetics::kinds::describe;

/// What a block's declared orientation property is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    None,
    /// `facing` over the six directions: towards the player's look, reversed.
    Facing6,
    /// `facing` over the four horizontal directions: towards the player, reversed.
    Facing4,
    /// `axis`: the clicked face's axis.
    Axis,
    /// `horizontal_axis`.
    HorizontalAxis,
}

mod generated {
    use super::Placement;
    include!("gen_placement.rs");
}
pub use generated::DECLARED;

/// The placement rule of a block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    Generic(Placement),
    /// `RotatedPillarKineticBlock`: line up with a neighbour's shaft.
    Pillar,
    /// `GearboxBlock`: always axis Y.
    Gearbox,
    /// `HandCrankBlock`: on the clicked face, or towards the shaft beside it.
    Crank,
    /// `DirectionalKineticBlock`: away from the shaft beside it, or from the player's look.
    Directional,
    /// `CreativeMotorBlock`: towards the shaft beside it.
    Motor,
    /// `HorizontalKineticBlock`: along the shaft beside it, or from the player.
    HorizontalKinetic,
}

pub fn declared(path: &str) -> Option<Placement> {
    DECLARED.iter().find(|(p, _)| *p == path).map(|(_, k)| *k)
}

pub fn rule_for(path: &str, declared: Option<Placement>) -> Option<Rule> {
    Some(match path {
        "shaft"
        | "cogwheel"
        | "large_cogwheel"
        | "andesite_encased_shaft"
        | "brass_encased_shaft"
        | "andesite_encased_cogwheel"
        | "brass_encased_cogwheel"
        | "andesite_encased_large_cogwheel"
        | "brass_encased_large_cogwheel"
        | "clutch"
        | "gearshift"
        | "crushing_wheel" => Rule::Pillar,
        "gearbox" => Rule::Gearbox,
        "hand_crank" => Rule::Crank,
        "creative_motor" => Rule::Motor,
        "water_wheel" | "large_water_wheel" | "encased_fan" => Rule::Directional,
        "mechanical_press" => Rule::HorizontalKinetic,
        // The basin's facing is its output side: down unless a funnel or chute sets it.
        "basin" => return None,
        _ => Rule::Generic(declared?),
    })
}

/// Whether the block at `pos` has a shaft on its face `face`.
fn shaft_towards(level: &dyn LevelHost, pos: [i32; 3], face: Dir) -> bool {
    let Some(state) = level.block_state(pos) else {
        return false;
    };
    let Some(name) = level.state_block(state) else {
        return false;
    };
    let Some(path) = name.strip_prefix("create:") else {
        return false;
    };
    let prop = |key: &str| level.state_property(state, key).map(str::to_owned);
    describe(path, &prop).is_some_and(|d| d.has_shaft(face))
}

/// `getPreferredAxis`: the axis of the one line of shafts the position touches.
fn preferred_axis(level: &dyn LevelHost, pos: [i32; 3]) -> Option<Axis> {
    let mut found = None;
    for side in Dir::ALL {
        if shaft_towards(level, add(pos, side.normal()), side.opposite()) {
            match found {
                Some(a) if a != side.axis() => return None,
                _ => found = Some(side.axis()),
            }
        }
    }
    found
}

/// `getPreferredFacing`: the one side with a shaft facing the position.
fn preferred_facing(level: &dyn LevelHost, pos: [i32; 3], horizontal: bool) -> Option<Dir> {
    let mut found = None;
    for side in Dir::ALL {
        if horizontal && side.axis() == Axis::Y {
            continue;
        }
        if shaft_towards(level, add(pos, side.normal()), side.opposite()) {
            if found.is_some() {
                return None;
            }
            found = Some(side);
        }
    }
    found
}

fn horizontal_looking(yaw: f32) -> Dir {
    // `getHorizontalDirection`: from the yaw alone.
    let i = (((yaw / 90.0) + 0.5).floor() as i32).rem_euclid(4);
    [Dir::South, Dir::West, Dir::North, Dir::East][i as usize]
}

/// The state to place, or None to keep the game's.
pub fn place(
    level: &dyn LevelHost,
    event: &StateForPlacementEvent<'_>,
    rule: Rule,
) -> Option<BlockState> {
    let ctx = event.context;
    let pos: [i32; 3] = [ctx.pos.x, ctx.pos.y, ctx.pos.z];
    let sneaking = ctx.sneaking;
    let face = Dir::parse(direction_name(ctx.face))?;
    let looking = Dir::nearest_looking(ctx.yaw, ctx.pitch);
    let mut set: Vec<(&str, &str)> = Vec::new();
    match rule {
        Rule::Pillar => {
            let preferred = preferred_axis(level, pos);
            let axis = match preferred {
                Some(a) if !sneaking => a,
                Some(_) => face.axis(),
                None => looking.axis(),
            };
            set.push(("axis", axis.name()));
        }
        Rule::Gearbox => set.push(("axis", "y")),
        Rule::Crank => {
            let facing = match preferred_facing(level, pos, false) {
                Some(p) if !sneaking => p.opposite(),
                _ => face,
            };
            set.push(("facing", facing.name()));
        }
        Rule::Motor => {
            let facing = match preferred_facing(level, pos, false) {
                Some(p) if !sneaking => p,
                _ if sneaking => looking,
                _ => looking.opposite(),
            };
            set.push(("facing", facing.name()));
        }
        Rule::Directional => {
            let facing = match preferred_facing(level, pos, false) {
                Some(p) if !sneaking => p.opposite(),
                _ if sneaking => looking,
                _ => looking.opposite(),
            };
            set.push(("facing", facing.name()));
        }
        Rule::HorizontalKinetic => {
            let facing = match preferred_facing(level, pos, true) {
                Some(p) if !sneaking => p,
                _ => horizontal_looking(ctx.yaw).opposite(),
            };
            set.push(("facing", facing.name()));
        }
        Rule::Generic(Placement::Facing6) => set.push(("facing", looking.opposite().name())),
        Rule::Generic(Placement::Facing4) => {
            set.push(("facing", horizontal_looking(ctx.yaw).opposite().name()))
        }
        Rule::Generic(Placement::Axis) => set.push(("axis", face.axis().name())),
        Rule::Generic(Placement::HorizontalAxis) => {
            let a = horizontal_looking(ctx.yaw).axis();
            set.push(("horizontal_axis", a.name()));
        }
        Rule::Generic(Placement::None) => return None,
    }
    with_properties(level, event.state, &set)
}

/// `state` with the properties `set`, through the block state parser.
fn with_properties(
    level: &dyn LevelHost,
    state: BlockState,
    set: &[(&str, &str)],
) -> Option<BlockState> {
    let full = level.state_string(state)?;
    let (name, props) = match full.split_once('[') {
        Some((n, rest)) => (n.to_owned(), rest.trim_end_matches(']').to_owned()),
        None => (full.clone(), String::new()),
    };
    let mut pairs: Vec<(String, String)> = props
        .split(',')
        .filter(|s| !s.is_empty())
        .filter_map(|kv| {
            kv.split_once('=')
                .map(|(k, v)| (k.to_owned(), v.to_owned()))
        })
        .collect();
    for (k, v) in set {
        // A property the block doesn't have: nothing to set.
        let pair = pairs.iter_mut().find(|(pk, _)| pk == k)?;
        pair.1 = (*v).to_owned();
    }
    let text = format!(
        "{name}[{}]",
        pairs
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join(",")
    );
    level.block_state_id(&text)
}

fn direction_name(d: mod_api::Direction) -> &'static str {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yaw_zero_faces_south() {
        assert_eq!(horizontal_looking(0.0), Dir::South);
        assert_eq!(horizontal_looking(90.0), Dir::West);
        assert_eq!(horizontal_looking(-90.0), Dir::East);
        assert_eq!(horizontal_looking(180.0), Dir::North);
    }
}
