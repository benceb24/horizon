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
    /// `HorizontalAxisKineticBlock`: the axis of the shafts beside it, else across the look.
    HorizontalAxisKinetic,
    /// `BeltTunnelBlock.getTunnelState`: along the belt below, open towards outputs beside it.
    Tunnel,
    /// `RotatedPillarKineticBlock`: line up with a neighbour's shaft.
    Pillar,
    /// `GearboxBlock`: always axis Y; from the vertical gearbox item (`VerticalGearboxItem`) a
    /// horizontal axis across the shafts beside it, or the look's clockwise axis.
    Gearbox,
    /// `SequencedGearshiftBlock`: a pillar on `axis` x/z or `vertical`.
    SequencedGearshift,
    /// `WhistleBlock`: on a tank's side, hanging and facing away; on top, facing the player.
    Whistle,
    /// `HandCrankBlock`: on the clicked face, or towards the shaft beside it.
    Crank,
    /// `DirectionalKineticBlock`: away from the shaft beside it, or from the player's look
    /// (along it when sneaking).
    Directional,
    /// `PumpBlock`: as `Directional`, then (unless sneaking) towards the fluid connection nearest
    /// that facing when it lies on another axis.
    Pump,
    /// `GantryShaftBlock`: as `Directional`, then lined up with a gantry shaft behind it or the
    /// one clicked when their axes agree (reversed when sneaking).
    GantryShaft,
    /// `CreativeMotorBlock`: towards the shaft beside it.
    Motor,
    /// `MechanicalPressBlock`: along the shaft beside it, or from the player.
    HorizontalKinetic,
    /// `MechanicalCrafterBlock`: placed against a crafter it takes that crafter's facing, its
    /// arrow pointing at the crafter clicked (`pointingFromFacing`).
    Crafter,
    /// `CogWheelBlock.getAxisForPlacement`: the clicked face's axis when sneaking, the axis of a
    /// small cog it is placed against, the shaft line it touches, else the clicked face's axis.
    Cog,
    /// `EncasedCogwheelBlock`: a pillar, or the axis of a small cog it is placed against.
    EncasedCog,
    /// `EncasedFanBlock`: towards a chute, or away from the shaft beside it (towards it when
    /// sneaking), or from the player's look.
    Fan,
    /// `LargeWaterWheelBlock`: a pillar with room for its 3x3, `extension` behind another one.
    LargeWheel,
    /// `facing` down.
    Down,
    /// `ItemVaultBlock`: the axis of a vault it is placed against (unless sneaking), else the
    /// player's horizontal facing's.
    Vault,
    /// `FunnelBlock`: facing away from the face it is placed on (the player's look), extracting
    /// unless sneaking.
    Funnel,
    /// `BlazeBurnerBlock`: placed from its item with the blaze in it (smouldering), facing the
    /// player.
    BlazeBurner,
    /// `ArmBlock`: on the ceiling when placed against a block's underside.
    Arm,
    /// `ChainDriveBlock`: a pillar (the look's axis when sneaking) chained to the drives beside it.
    ChainDrive,
    /// `DirectionalAxisKineticBlock`: facing away from the player's look, the shaft across it
    /// lined up with a shaft beside it (`axis_along_first`); a saw also sets `flipped`.
    DirectionalAxis,
    SteamEngine,
    HosePulley,
    SmartPipe,
    /// `SpeedControllerBlock`: across a horizontal large cogwheel above it, else as a
    /// `HorizontalAxisKineticBlock`.
    SpeedController,
    /// `AttachedActorBlock` (harvesters, ploughs): facing away from the side it is placed on,
    /// as the harvester or plough it is placed against faces, or towards the player when placed
    /// on a top or bottom.
    AttachedActor,
    /// `facing` the clicked face (`NozzleBlock`, `RedstoneLinkBlock`, `DisplayLinkBlock`,
    /// `DeskBellBlock`): out of the block it is placed on.
    ClickedFace,
    /// `PistonExtensionPoleBlock`: `facing` into the block it is placed on.
    AgainstFace,
    /// `WrenchableDirectionalBlock`'s own rule: `facing` the player's look
    /// (`getNearestLookingDirection`, not reversed).
    Looking,
}

pub fn declared(path: &str) -> Option<Placement> {
    DECLARED.iter().find(|(p, _)| *p == path).map(|(_, k)| *k)
}

pub fn rule_for(path: &str, declared: Option<Placement>) -> Option<Rule> {
    Some(match path {
        "shaft"
        | "andesite_encased_shaft"
        | "brass_encased_shaft"
        | "clutch"
        | "gearshift"
        | "crushing_wheel" => Rule::Pillar,
        "cogwheel" | "large_cogwheel" => Rule::Cog,
        "andesite_encased_cogwheel"
        | "brass_encased_cogwheel"
        | "andesite_encased_large_cogwheel"
        | "brass_encased_large_cogwheel" => Rule::EncasedCog,
        "gearbox" => Rule::Gearbox,
        "sequenced_gearshift" => Rule::SequencedGearshift,
        "steam_whistle" => Rule::Whistle,
        "hand_crank" => Rule::Crank,
        "creative_motor" => Rule::Motor,
        // `WaterWheelBlock` sets its facing positive after the directional rule, but drops the
        // result (`state.setValue` unassigned): the directional rule stands.
        "water_wheel" => Rule::Directional,
        "large_water_wheel" => Rule::LargeWheel,
        "encased_fan" => Rule::Fan,
        "blaze_burner" => Rule::BlazeBurner,
        // `ChuteBlock`: straight down (diagonal chutes aren't ported).
        "chute" | "smart_chute" => Rule::Down,
        "andesite_funnel" | "brass_funnel" => Rule::Funnel,
        "andesite_tunnel" | "brass_tunnel" => Rule::Tunnel,
        "mechanical_press" => Rule::HorizontalKinetic,
        "mechanical_crafter" => Rule::Crafter,
        "item_vault" => Rule::Vault,
        "mechanical_arm" => Rule::Arm,
        "encased_chain_drive" | "adjustable_chain_gearshift" => Rule::ChainDrive,
        "mechanical_saw" | "deployer" | "mechanical_piston" | "sticky_mechanical_piston" => {
            Rule::DirectionalAxis
        }
        "steam_engine" => Rule::SteamEngine,
        "hose_pulley" => Rule::HosePulley,
        "smart_fluid_pipe" => Rule::SmartPipe,
        "mechanical_bearing" | "windmill_bearing" | "clockwork_bearing" | "mechanical_drill" => {
            Rule::Directional
        }
        "gantry_carriage" => Rule::DirectionalAxis,
        "mechanical_pump" => Rule::Pump,
        "gantry_shaft" => Rule::GantryShaft,
        "mechanical_harvester" | "mechanical_plough" => Rule::AttachedActor,
        "rope_pulley" => Rule::HorizontalAxisKinetic,
        "rotation_speed_controller" => Rule::SpeedController,
        "nozzle" | "redstone_link" | "display_link" | "desk_bell" => Rule::ClickedFace,
        "piston_extension_pole" => Rule::AgainstFace,
        "creative_crate" | "copycat_bars" | "elevator_contact" | "metal_bracket" | "wooden_bracket" => {
            Rule::Looking
        }
        // `ValveHandleBlock` is a `HandCrankBlock`.
        p if p.ends_with("valve_handle") => Rule::Crank,
        // The basin's facing is its output side: down unless a funnel or chute sets it.
        "basin" => return None,
        // `FaceAttachedHorizontalDirectionalBlock`: `redstone::logic` places it (face and facing).
        "analog_lever" | "clipboard" => return None,
        // `redstone::logic` (R2) places these: directed blocks and `DoubleFaceAttachedBlock`.
        "content_observer" | "stockpile_switch" | "nixie_tube" => return None,
        p if p.ends_with("_nixie_tube") => return None,
        // `decoration` places these (placard: face and facing; girder: beams from neighbours).
        "placard" | "metal_girder" | "peculiar_bell" | "haunted_bell" => return None,
        _ => Rule::Generic(declared?),
    })
}

/// What the network makes of the Create block at `pos`.
fn desc_at(level: &dyn LevelHost, pos: [i32; 3]) -> Option<crate::kinetics::kinds::Desc> {
    let state = level.block_state(pos)?;
    let name = level.state_block(state)?;
    let path = name.strip_prefix("create:")?;
    let prop = |key: &str| level.state_property(state, key).map(str::to_owned);
    describe(path, &prop)
}

/// Whether the block at `pos` has a shaft on its face `face`.
fn shaft_towards(level: &dyn LevelHost, pos: [i32; 3], face: Dir) -> bool {
    desc_at(level, pos).is_some_and(|d| d.has_shaft(face))
}

/// The axis of a small cog at `pos` (`ICogWheel.isSmallCog`), if there is one.
fn small_cog_axis(level: &dyn LevelHost, pos: [i32; 3]) -> Option<Axis> {
    desc_at(level, pos)
        .filter(|d| d.is_small_cog())
        .map(|d| d.axis)
}

/// The sides with a shaft facing the position, in `Iterate.directions` order.
fn shaft_sides(level: &dyn LevelHost, pos: [i32; 3], horizontal: bool) -> Vec<Dir> {
    Dir::ALL
        .into_iter()
        .filter(|side| !(horizontal && side.axis() == Axis::Y))
        .filter(|side| shaft_towards(level, add(pos, side.normal()), side.opposite()))
        .collect()
}

/// `getPreferredFacing` (and `getPreferredHorizontalFacing`) over the sides with a shaft: none
/// when two lie on different axes, else the last one found.
pub fn preferred_of(sides: &[Dir]) -> Option<Dir> {
    let mut found: Option<Dir> = None;
    for side in sides {
        if let Some(f) = found
            && f.axis() != side.axis()
        {
            return None;
        }
        found = Some(*side);
    }
    found
}

/// `getPreferredAxis`: the axis of the one line of shafts the position touches.
fn preferred_axis(level: &dyn LevelHost, pos: [i32; 3]) -> Option<Axis> {
    preferred_of(&shaft_sides(level, pos, false)).map(Dir::axis)
}

fn preferred_facing(level: &dyn LevelHost, pos: [i32; 3], horizontal: bool) -> Option<Dir> {
    preferred_of(&shaft_sides(level, pos, horizontal))
}

/// `DirectionalKineticBlock.getStateForPlacement`: away from the shaft beside it unless
/// sneaking, else from the look (along it when sneaking).
fn directional(level: &dyn LevelHost, pos: [i32; 3], sneaking: bool, looking: Dir) -> Dir {
    match preferred_facing(level, pos, false) {
        Some(p) if !sneaking => p.opposite(),
        _ if sneaking => looking,
        _ => looking.opposite(),
    }
}

/// `FluidPipeBlock.canConnectTo` from placement (no block entity access): a pipe or pump open
/// towards `pos - side`, a fluid tank or another block with a fluid handler, a cauldron or a hive.
fn fluid_connects(level: &dyn LevelHost, at: [i32; 3], side: Dir) -> bool {
    let Some(state) = level.block_state(at) else { return false };
    let Some(id) = level.state_block(state) else { return false };
    if crate::fluids::tank::is_tank(id)
        || matches!(
            id,
            "create:basin"
                | "create:item_drain"
                | "create:spout"
                | "create:hose_pulley"
                | "minecraft:cauldron"
                | "minecraft:lava_cauldron"
                | "minecraft:water_cauldron"
        )
        || level.state_property(state, "honey_level").is_some()
    {
        return true;
    }
    let property = |name: &str| level.state_property(state, name).map(str::to_owned);
    crate::fluids::pipes::describe(id, &property).is_some_and(|pipe| {
        pipe.pipe
            || crate::fluids::parse_dir(side.opposite().name()).is_some_and(|dir| pipe.open_at(dir))
    })
}

/// The chute blocks (`AbstractChuteBlock.isChute`).
fn is_chute(level: &dyn LevelHost, pos: [i32; 3]) -> bool {
    level
        .block_state(pos)
        .and_then(|s| level.state_block(s))
        .is_some_and(|n| n == "create:chute" || n == "create:smart_chute")
}

pub fn horizontal_looking(yaw: f32) -> Dir {
    // `getHorizontalDirection`: from the yaw alone.
    let i = (((yaw / 90.0) + 0.5).floor() as i32).rem_euclid(4);
    [Dir::South, Dir::West, Dir::North, Dir::East][i as usize]
}

/// The vertical gearbox item, set at registration.
pub static VERTICAL_GEARBOX: std::sync::OnceLock<mod_api::ItemKey> = std::sync::OnceLock::new();

/// The empty blaze burner's item, set at registration.
pub static EMPTY_BURNER: std::sync::OnceLock<mod_api::ItemKey> = std::sync::OnceLock::new();

/// The state to place (`Some(None)` refuses the placement), or None to keep the game's.
pub fn place(
    level: &dyn LevelHost,
    event: &StateForPlacementEvent<'_>,
    rule: Rule,
) -> Option<Option<BlockState>> {
    let ctx = event.context;
    let pos: [i32; 3] = [ctx.pos.x, ctx.pos.y, ctx.pos.z];
    let sneaking = ctx.sneaking;
    let face = Dir::parse(direction_name(ctx.face))?;
    let looking = Dir::nearest_looking(ctx.yaw, ctx.pitch);
    let mut set: Vec<(&str, &str)> = Vec::new();
    match rule {
        Rule::SmartPipe => {
            let mut connection = None;
            for side in Dir::ALL {
                let at = add(pos, side.normal());
                let Some(state) = level.block_state(at) else { continue };
                let Some(id) = level.state_block(state) else { continue };
                let property = |name: &str| level.state_property(state, name).map(str::to_owned);
                let opens_toward = crate::fluids::pipes::describe(id, &property).is_some_and(|pipe| {
                    pipe.pipe || crate::fluids::parse_dir(side.opposite().name()).is_some_and(|dir| pipe.open_at(dir))
                });
                if opens_toward || crate::fluids::tank::is_tank(id) {
                    if connection.is_some_and(|axis| axis != side.axis()) {
                        connection = None;
                        break;
                    }
                    connection = Some(side.axis());
                }
            }
            let (attachment, facing) = match connection {
                Some(Axis::Y) => ("wall", horizontal_looking(ctx.yaw).opposite()),
                Some(axis) => {
                    let [x, _, z] = looking.normal();
                    let facing = match axis {
                        Axis::X => Dir::of(axis, x <= 0),
                        _ => Dir::of(axis, z <= 0),
                    };
                    (if face == Dir::Down { "ceiling" } else { "floor" }, facing)
                }
                None => match face {
                    Dir::Up => ("floor", horizontal_looking(ctx.yaw)),
                    Dir::Down => ("ceiling", horizontal_looking(ctx.yaw)),
                    side => ("wall", side),
                },
            };
            set.push(("face", attachment));
            set.push(("facing", facing.name()));
        }
        Rule::HosePulley => {
            let facing = preferred_facing(level, pos, true)
                .map(|shaft| crate::fluids::hose::clock(shaft).opposite())
                .unwrap_or_else(|| horizontal_looking(ctx.yaw).opposite());
            set.push(("facing", facing.name()));
        }
        Rule::SteamEngine => {
            let support = add(pos, face.opposite().normal());
            if level.block_state(support).and_then(|state| level.state_block(state))
                .is_none_or(|id| !crate::fluids::tank::is_tank(id))
            {
                return Some(None);
            }
            let (attachment, facing) = match face {
                Dir::Up => ("floor", horizontal_looking(ctx.yaw)),
                Dir::Down => ("ceiling", horizontal_looking(ctx.yaw)),
                side => ("wall", side),
            };
            set.push(("face", attachment));
            set.push(("facing", facing.name()));
        }
        Rule::Pillar => {
            let preferred = preferred_axis(level, pos);
            let axis = match preferred {
                Some(a) if !sneaking => a,
                Some(_) => face.axis(),
                None => looking.axis(),
            };
            set.push(("axis", axis.name()));
        }
        Rule::Cog => {
            let placed_on = add(pos, face.opposite().normal());
            let axis = if sneaking {
                face.axis()
            } else if let Some(a) = small_cog_axis(level, placed_on) {
                a
            } else {
                preferred_axis(level, pos).unwrap_or(face.axis())
            };
            set.push(("axis", axis.name()));
        }
        Rule::EncasedCog => {
            let placed_on = add(pos, face.opposite().normal());
            let axis = match (small_cog_axis(level, placed_on), preferred_axis(level, pos)) {
                (Some(a), _) => a,
                (None, Some(a)) if !sneaking => a,
                (None, Some(_)) => face.axis(),
                (None, None) => looking.axis(),
            };
            set.push(("axis", axis.name()));
        }
        Rule::LargeWheel => {
            let axis = match preferred_axis(level, pos) {
                Some(a) if !sneaking => a,
                Some(_) => face.axis(),
                None => looking.axis(),
            };
            // `LargeWaterWheelBlock.getStateForPlacement`: the 3x3 around it must be free.
            for d in Dir::ALL.into_iter().filter(|d| d.axis() != axis) {
                for e in Dir::ALL
                    .into_iter()
                    .filter(|e| e.axis() != axis && e.axis() != d.axis())
                {
                    for at in [add(pos, d.normal()), add(add(pos, d.normal()), e.normal())] {
                        if !replaceable(level, at) {
                            return Some(None);
                        }
                    }
                }
            }
            let behind = add(pos, Dir::of(axis, false).normal());
            let extension = level
                .block_state(behind)
                .and_then(|s| level.state_block(s))
                .is_some_and(|n| n == "create:large_water_wheel");
            set.push(("axis", axis.name()));
            set.push(("extension", if extension { "true" } else { "false" }));
        }
        Rule::Fan => {
            let facing = if is_chute(level, add(pos, face.opposite().normal())) {
                face.opposite()
            } else if is_chute(level, add(pos, face.normal())) {
                face
            } else {
                let preferred = preferred_facing(level, pos, false).unwrap_or(looking);
                if sneaking {
                    preferred
                } else {
                    preferred.opposite()
                }
            };
            set.push(("facing", facing.name()));
        }
        Rule::Gearbox if ctx.item.is_some() && ctx.item == VERTICAL_GEARBOX.get().copied() => {
            // `VerticalGearboxItem.updateCustomBlockEntityTag`: the one horizontal axis of the
            // shafts facing it (in `Iterate.horizontalDirections` order), turned a quarter.
            let mut preferred: Option<Axis> = None;
            for side in [Dir::South, Dir::West, Dir::North, Dir::East] {
                if shaft_towards(level, add(pos, side.normal()), side.opposite()) {
                    if preferred.is_some_and(|a| a != side.axis()) {
                        preferred = None;
                        break;
                    }
                    preferred = Some(side.axis());
                }
            }
            let axis = match preferred {
                // `getDirection().getClockWise().getAxis()`.
                None if horizontal_looking(ctx.yaw).axis() == Axis::X => Axis::Z,
                None => Axis::X,
                Some(Axis::X) => Axis::Z,
                Some(_) => Axis::X,
            };
            set.push(("axis", axis.name()));
        }
        Rule::Gearbox => set.push(("axis", "y")),
        Rule::SequencedGearshift => {
            // `getStateForPlacement`: the shaft line's axis unless sneaking, else the look's;
            // vertical takes the horizontal facing's axis (`withAxis`).
            let axis = match preferred_axis(level, pos) {
                Some(a) if !sneaking => a,
                _ => looking.axis(),
            };
            let vertical = axis == Axis::Y;
            let horizontal = if vertical { horizontal_looking(ctx.yaw).axis() } else { axis };
            set.push(("vertical", if vertical { "true" } else { "false" }));
            set.push(("axis", horizontal.name()));
        }
        Rule::Whistle => {
            // `WhistleBlock.getStateForPlacement`: on a side it hangs on the wall facing away;
            // on top or below it stands facing the player; only on a tank (`canSurvive`).
            let (face, wall) = match face.axis() {
                Axis::Y => (horizontal_looking(ctx.yaw).opposite(), false),
                _ => (face, true),
            };
            let attached = if wall { face.opposite() } else { Dir::Down };
            if level.block_state(add(pos, attached.normal())).and_then(|s| level.state_block(s))
                .is_none_or(|id| !crate::fluids::tank::is_tank(id))
            {
                return Some(None);
            }
            set.push(("facing", face.opposite().name()));
            set.push(("wall", if wall { "true" } else { "false" }));
            set.push(("powered", "false"));
            // `registerDefaultState`: medium (the port's default state is the first value).
            set.push(("size", "medium"));
        }
        Rule::Down => set.push(("facing", "down")),
        Rule::Tunnel => {
            let below = [pos[0], pos[1] - 1, pos[2]];
            let belt_facing = level.block_state(below).and_then(|st| {
                (level.state_block(st)? == "create:belt")
                    .then(|| level.state_property(st, "facing").and_then(Dir::parse))
                    .flatten()
            });
            let axis = belt_facing.map_or(crate::kinetics::geometry::Axis::Z, |f| f.axis());
            let left = if axis == crate::kinetics::geometry::Axis::X {
                Dir::South
            } else {
                Dir::West
            };
            let output = |side: Dir| {
                let p = add(below, side.normal());
                let Some(st) = level.block_state(p) else {
                    return false;
                };
                match level.state_block(st) {
                    Some("create:belt") => level
                        .state_property(st, "facing")
                        .and_then(Dir::parse)
                        .is_some_and(|f| f.axis() == side.axis()),
                    Some("create:depot" | "create:item_drain") => true,
                    _ => false,
                }
            };
            let shape = match (output(left), output(left.opposite())) {
                (true, true) => "cross",
                (true, false) => "t_left",
                (false, true) => "t_right",
                _ => "straight",
            };
            set.push(("axis", axis.name()));
            set.push(("shape", shape));
        }
        Rule::Vault => {
            let against = add(pos, face.opposite().normal());
            let neighbour = level
                .block_state(against)
                .filter(|s| level.state_block(*s) == Some("create:item_vault"));
            let axis = match neighbour.and_then(|s| level.state_property(s, "axis")) {
                Some(a) if !sneaking => a.to_owned(),
                _ => horizontal_looking(ctx.yaw).axis().name().to_owned(),
            };
            let axis: &'static str = if axis == "z" { "z" } else { "x" };
            set.push(("axis", axis));
        }
        Rule::Funnel => {
            let facing = looking.opposite();
            // `FunnelItem.getPlacementState`: facing sideways over a belt that carries items
            // or a depot, it becomes the belt funnel.
            if facing.axis() != crate::kinetics::geometry::Axis::Y
                && let Some(state) = belt_funnel(level, event.state, pos, facing, !sneaking)
            {
                return Some(Some(state));
            }
            set.push(("facing", facing.name()));
            set.push(("extracting", if sneaking { "false" } else { "true" }));
        }
        Rule::Arm => set.push(("ceiling", if face == Dir::Down { "true" } else { "false" })),
        Rule::BlazeBurner => {
            // `BlazeBurnerBlockItem`: the empty burner places one without a blaze.
            let empty = ctx.item.is_some() && ctx.item == EMPTY_BURNER.get().copied();
            set.push(("blaze", if empty { "none" } else { "smouldering" }));
            set.push(("facing", horizontal_looking(ctx.yaw).opposite().name()));
        }
        Rule::AttachedActor => {
            let facing = if face.axis() == Axis::Y {
                horizontal_looking(ctx.yaw).opposite()
            } else {
                let behind = level.block_state(add(pos, face.opposite().normal()));
                let actor = behind.filter(|&b| {
                    matches!(
                        level.state_block(b),
                        Some("create:mechanical_harvester" | "create:mechanical_plough")
                    )
                });
                actor
                    .and_then(|b| level.state_property(b, "facing"))
                    .and_then(Dir::parse)
                    .unwrap_or(face)
            };
            set.push(("facing", facing.name()));
        }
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
            set.push(("facing", directional(level, pos, sneaking, looking).name()));
        }
        Rule::Pump => {
            let mut facing = directional(level, pos, sneaking, looking);
            let target = if sneaking { looking } else { looking.opposite() };
            // The connection nearest the target direction; the last of equals in
            // `Iterate.directions` order.
            let mut prefer: Option<Dir> = None;
            let mut best = f64::MAX;
            for side in Dir::ALL {
                if !fluid_connects(level, add(pos, side.normal()), side) {
                    continue;
                }
                let [ax, ay, az] = side.normal();
                let [bx, by, bz] = target.normal();
                let dist = f64::from((ax - bx).pow(2) + (ay - by).pow(2) + (az - bz).pow(2)).sqrt();
                if dist <= best {
                    best = dist;
                    prefer = Some(side);
                }
            }
            if let Some(p) = prefer
                && p.axis() != target.axis()
                && !sneaking
            {
                facing = p;
            }
            set.push(("facing", facing.name()));
        }
        Rule::GantryShaft => {
            let mut facing = directional(level, pos, sneaking, looking);
            let gantry = |at: [i32; 3]| {
                level
                    .block_state(at)
                    .filter(|&s| level.state_block(s) == Some("create:gantry_shaft"))
            };
            let other = gantry(add(pos, facing.opposite().normal()))
                .or_else(|| gantry(add(pos, face.opposite().normal())));
            if let Some(other) = other
                && let Some(f) = level.state_property(other, "facing").and_then(Dir::parse)
                && f.axis() == facing.axis()
            {
                facing = if sneaking { f.opposite() } else { f };
            }
            set.push(("facing", facing.name()));
        }
        Rule::SpeedController
            if desc_at(level, add(pos, Dir::Up.normal()))
                .is_some_and(|d| d.is_large_cog() && d.axis != Axis::Y) =>
        {
            let cog = desc_at(level, add(pos, Dir::Up.normal()))?.axis;
            set.push(("axis", if cog == Axis::X { "z" } else { "x" }));
        }
        Rule::HorizontalAxisKinetic | Rule::SpeedController => {
            let axis = match preferred_of(&shaft_sides(level, pos, true)) {
                Some(side) => side.axis(),
                // `getHorizontalDirection().getClockWise()`: across the look.
                None if horizontal_looking(ctx.yaw).axis() == Axis::X => Axis::Z,
                None => Axis::X,
            };
            set.push(("axis", axis.name()));
        }
        Rule::Crafter => {
            let against = add(pos, face.opposite().normal());
            let other = level
                .block_state(against)
                .filter(|s| level.state_block(*s) == Some("create:mechanical_crafter"))
                .and_then(|s| level.state_property(s, "facing").and_then(Dir::parse));
            let (facing, pointing) = match other {
                Some(f) if !sneaking => (f, crate::processing::crafter::pointing_from_facing(face, f)),
                _ => {
                    let f = match preferred_facing(level, pos, true) {
                        Some(p) if !sneaking => p,
                        _ => horizontal_looking(ctx.yaw).opposite(),
                    };
                    let p = if f != face { crate::processing::crafter::pointing_from_facing(face, f) } else { "up" };
                    (f, p)
                }
            };
            set.push(("facing", facing.name()));
            set.push(("pointing", pointing));
        }
        Rule::HorizontalKinetic => {
            let facing = match preferred_facing(level, pos, true) {
                Some(p) => p,
                None => horizontal_looking(ctx.yaw).opposite(),
            };
            set.push(("facing", facing.name()));
        }
        Rule::DirectionalAxis => {
            let facing = if sneaking { looking } else { looking.opposite() };
            // `prefersConnectionTo(side, true)`: a block beside with a shaft towards this one.
            let shaft_on = |side: Dir| shaft_towards(level, add(pos, side.normal()), side.opposite());
            let along_first = match facing.axis() {
                Axis::Y => {
                    let mut preferred: Option<Dir> = None;
                    let mut ambiguous = false;
                    for side in [Dir::North, Dir::South, Dir::West, Dir::East] {
                        if !shaft_on(side) {
                            continue;
                        }
                        if preferred.is_some_and(|p| p.axis() != side.axis()) {
                            ambiguous = true;
                            break;
                        }
                        preferred = Some(side);
                    }
                    match preferred {
                        Some(p) if !ambiguous => p.axis() == Axis::X,
                        _ => horizontal_looking(ctx.yaw).axis() == Axis::X,
                    }
                }
                face_axis => {
                    if shaft_on(Dir::Up) || shaft_on(Dir::Down) {
                        face_axis == Axis::X
                    } else {
                        face_axis == Axis::Z
                    }
                }
            };
            set.push(("facing", facing.name()));
            set.push(("axis_along_first", if along_first { "true" } else { "false" }));
            // `SawBlock.getStateForPlacement`.
            let flipped = facing.axis() == Axis::Y && horizontal_looking(ctx.yaw).positive();
            set.push(("flipped", if flipped { "true" } else { "false" }));
        }
        Rule::ChainDrive => {
            use crate::kinetics::chain_drive::{ChainState, Part};
            let axis = match preferred_axis(level, pos) {
                Some(a) if !sneaking => a,
                _ => looking.axis(),
            };
            let mut chain = ChainState {
                axis,
                along_first: true,
                part: Part::None,
            };
            for side in Dir::ALL {
                let neighbour = desc_at(level, add(pos, side.normal()))
                    .and_then(|d| d.chain)
                    .map(|c| c.state);
                chain = chain.update_shape(side, neighbour);
            }
            set.push(("axis", axis.name()));
            set.push(("part", chain.part.name()));
            set.push((
                "axis_along_first",
                if chain.along_first { "true" } else { "false" },
            ));
        }
        Rule::ClickedFace => set.push(("facing", face.name())),
        Rule::AgainstFace => set.push(("facing", face.opposite().name())),
        Rule::Looking => set.push(("facing", looking.name())),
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
    with_properties(level, event.state, &set).map(Some)
}

/// `ProperWaterloggedBlock.withWater`: a block with `waterlogged` placed where there is source
/// water takes it in. `placed` is the rule's answer (None: the block's default state).
pub fn with_water(
    level: &dyn LevelHost,
    event: &StateForPlacementEvent<'_>,
    placed: Option<Option<BlockState>>,
) -> Option<Option<BlockState>> {
    let state = match placed {
        Some(None) => return placed,
        Some(Some(state)) => state,
        None => event.state,
    };
    if level.state_property(state, "waterlogged").is_none() {
        return placed;
    }
    // `getFluidState(pos).getType() == Fluids.WATER`: the source fluid, not flowing water.
    let water = level
        .block_state_id("minecraft:water")
        .and_then(|s| level.state_fluid_state(s))
        .is_some_and(|w| event.fluid.fluid == w.fluid && event.fluid.source);
    if !water && placed.is_none() {
        return None;
    }
    let value = if water { "true" } else { "false" };
    with_properties(level, state, &[("waterlogged", value)]).map(Some).or(placed)
}

/// The belt funnel a funnel placed at `pos` facing `facing` becomes, if the block below holds it.
fn belt_funnel(
    level: &dyn LevelHost,
    state: BlockState,
    pos: [i32; 3],
    facing: Dir,
    extracting: bool,
) -> Option<BlockState> {
    let full = level.state_string(state)?;
    let name = full.split('[').next()?;
    let belt_name = match name {
        "create:andesite_funnel" => "create:andesite_belt_funnel",
        "create:brass_funnel" => "create:brass_belt_funnel",
        _ => return None,
    };
    let below = [pos[0], pos[1] - 1, pos[2]];
    let below_state = level.block_state(below)?;
    let below_name = level.state_block(below_state)?;
    let below_facing = match below_name {
        "create:belt" => {
            let slope = level
                .state_property(below_state, "slope")
                .unwrap_or("horizontal");
            if !crate::logistics::belt::Slope::parse(slope).carries() {
                return None;
            }
            Some(Dir::parse(level.state_property(below_state, "facing")?)?)
        }
        "create:depot" => None,
        _ => return None,
    };
    let shape = crate::logistics::funnel::belt_funnel_shape(below_facing, facing, extracting);
    level.block_state_id(&format!(
        "{belt_name}[facing={},powered=false,shape={shape},waterlogged=false]",
        facing.name()
    ))
}

/// `BlockState.canBeReplaced` for the blocks a large wheel's 3x3 may take.
fn replaceable(level: &dyn LevelHost, pos: [i32; 3]) -> bool {
    let Some(state) = level.block_state(pos) else {
        return false;
    };
    let Some(name) = level.state_block(state) else {
        return false;
    };
    matches!(
        name,
        "minecraft:air"
            | "minecraft:cave_air"
            | "minecraft:void_air"
            | "minecraft:water"
            | "minecraft:short_grass"
            | "minecraft:tall_grass"
            | "minecraft:fern"
            | "minecraft:large_fern"
            | "minecraft:snow"
            | "minecraft:seagrass"
            | "minecraft:tall_seagrass"
            | "minecraft:dead_bush"
            | "minecraft:vine"
    )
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
        let Some(pair) = pairs.iter_mut().find(|(pk, _)| pk == k) else {
            continue;
        };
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

    #[test]
    fn shafts_on_one_line_prefer_the_last_side_and_two_lines_none() {
        // `getPreferredFacing`: sides on the same axis keep the later one found.
        assert_eq!(preferred_of(&[Dir::North, Dir::South]), Some(Dir::South));
        assert_eq!(preferred_of(&[Dir::Down, Dir::East]), None);
        assert_eq!(preferred_of(&[Dir::West]), Some(Dir::West));
        assert_eq!(preferred_of(&[]), None);
    }
}
