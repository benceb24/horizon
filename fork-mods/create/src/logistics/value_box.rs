//! Value boxes (`ValueBoxTransform`, `ValueSettingsInputHandler`): the small slots on a block's
//! faces where a player sets a filter (`FilteringBehaviour`) or a value (`ScrollValueBehaviour`,
//! `ScrollOptionBehaviour`). This module knows where each block's slots sit and which slot a
//! click hits; [`super::value_settings`] acts on it.
//!
//! The behaviours, in the order Create adds them (the first whose slot the click hits wins):
//!
//! | block | behaviour | slot |
//! |---|---|---|
//! | brass funnel, brass belt funnel | filter (amount when extracting) | `FunnelFilterSlotPositioning` |
//! | smart chute | filter (amount when extracting) | `SmartChuteFilterSlotPositioning` |
//! | deployer | filter | `DeployerFilterSlot` |
//! | mechanical saw (facing up) | recipe filter | `SawFilterSlot` |
//! | brass tunnel | a filter per open side; the mode on top | `BrassTunnelFilterSlot`, `BrassTunnelModeSlot` |
//! | mechanical arm | selection mode | `SelectionModeValueBox` |
//! | creative motor | speed | `MotorValueBox` |
//! | rotation speed controller | target speed | `ControllerValueBoxTransform` |

use mod_api::{Compound, Host, ItemStack, LevelRef, Tag};

use crate::kinetics::geometry::{Axis, Dir};
use crate::kinetics::world as kw;

/// What a slot sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// `FilteringBehaviour`: `Filter`, `FilterAmount`, `UpTo`.
    Filter,
    /// `SidedFilteringBehaviour`: one filter per side, in `Filters`.
    SidedFilter,
    /// A `ScrollOptionBehaviour` with this many options, in `ScrollValue`.
    Option(i32),
    /// `KineticScrollValueBehaviour`: a speed of -256 to 256 rpm, in `ScrollValue`.
    Speed,
    /// `ChassisScrollValueBehaviour`: a chassis' range, 1 to `maxChassisRange`, in
    /// `ScrollValue`; only with a wrench in hand (`requiresWrench`).
    Range,
    /// A feature's own `ScrollValueBehaviour` (in `ScrollValue`), read and written by its rules.
    Scroll(&'static Scroll),
}

/// How a feature's [`Kind::Scroll`] maps `ScrollValue` to the board's row and value and back
/// (`getValueSettings`, `setValueSettings`, `formatSettings`), and what a short click does
/// (`onShortInteract`).
#[derive(Debug)]
pub struct Scroll {
    /// The row and value the board starts on, from the block entity data (None: not synced yet).
    pub get: fn(Option<&Compound>) -> (i32, i32),
    /// The `ScrollValue` a choice sets.
    pub set: fn(i32, i32) -> i32,
    /// The cursor's text.
    pub format: fn(i32, i32) -> String,
    /// A short click on the box, on the server.
    pub short: Option<fn(&mut dyn mod_api::ServerHost, LevelRef, [i32; 3], mod_api::PlayerRef)>,
}

/// One scroll is one static: the same one only.
impl PartialEq for Scroll {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

impl Eq for Scroll {}

/// The slot a click hit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Found {
    /// The behaviour's place among the block's (`netId`).
    pub index: u8,
    pub kind: Kind,
    /// The face clicked (sided slots sit on it).
    pub side: Dir,
    /// `acceptsValueSettings`: holding the click opens the value board; a short click still
    /// sets the filter, through the client's packet.
    pub settings: bool,
}

/// `VecHelper.rotate` about the block's centre, degrees, as Create turns slot positions.
fn rotate(v: [f64; 3], deg: f32, axis: Axis) -> [f64; 3] {
    let a = deg / 180.0 * std::f32::consts::PI;
    let (s, c) = (f64::from(a.sin()), f64::from(a.cos()));
    let [x, y, z] = [v[0] - 0.5, v[1] - 0.5, v[2] - 0.5];
    let r = match axis {
        Axis::X => [x, y * c - z * s, z * c + y * s],
        Axis::Y => [x * c + z * s, y, z * c - x * s],
        Axis::Z => [x * c - y * s, y * c + x * s, z],
    };
    [r[0] + 0.5, r[1] + 0.5, r[2] + 0.5]
}

/// `AngleHelper.horizontalAngle`.
fn horizontal_angle(d: Dir) -> f32 {
    match d {
        Dir::South | Dir::Up | Dir::Down => 0.0,
        Dir::West => -90.0,
        Dir::North => 180.0,
        Dir::East => -270.0,
    }
}

/// `AngleHelper.verticalAngle`.
fn vertical_angle(d: Dir) -> f32 {
    match d {
        Dir::Up => -90.0,
        Dir::Down => 90.0,
        _ => 0.0,
    }
}

fn voxel(x: f64, y: f64, z: f64) -> [f64; 3] {
    [x / 16.0, y / 16.0, z / 16.0]
}

/// `ValueBoxTransform.Sided.getLocalOffset`: a point given on the south face, turned to `side`.
fn sided(south: [f64; 3], side: Dir) -> [f64; 3] {
    let v = rotate(south, horizontal_angle(side), Axis::Y);
    rotate(v, vertical_angle(side), Axis::X)
}

/// The block's state property, through the host.
fn prop(host: &dyn Host, level: LevelRef, pos: [i32; 3], key: &str) -> Option<String> {
    level.block_property(host, pos, key)
}

fn dir_prop(host: &dyn Host, level: LevelRef, pos: [i32; 3], key: &str) -> Option<Dir> {
    prop(host, level, pos, key).and_then(|d| Dir::parse(&d))
}

fn bool_prop(host: &dyn Host, level: LevelRef, pos: [i32; 3], key: &str) -> bool {
    prop(host, level, pos, key).as_deref() == Some("true")
}

/// A slot: where it sits for the clicked face (None when the face has none).
pub type Offset = Option<[f64; 3]>;

fn smart_pipe_slot(
    host: &dyn Host,
    level: LevelRef,
    pos: [i32; 3],
) -> Option<([f64; 3], f32, f32)> {
    let facing = dir_prop(host, level, pos, "facing")?;
    let mut yaw = horizontal_angle(facing);
    let (point, pitch) = match prop(host, level, pos, "face")?.as_str() {
        "wall" => {
            yaw += 180.0;
            (voxel(8.0, 11.4, 0.55), 45.0)
        }
        "ceiling" => (voxel(8.0, 0.55, 4.6), -45.0),
        _ => (voxel(8.0, 15.45, 4.625), 45.0),
    };
    Some((rotate(point, yaw, Axis::Y), yaw, pitch))
}

/// `FunnelFilterSlotPositioning`: the slot and whether the face is active.
fn funnel_slot(host: &dyn Host, level: LevelRef, pos: [i32; 3], id: &str, side: Dir) -> Offset {
    let facing = dir_prop(host, level, pos, "facing")?;
    let belt = id.ends_with("belt_funnel");
    let shape = prop(host, level, pos, "shape").unwrap_or_default();
    let active = if facing.axis() == Axis::Y {
        side.axis() != Axis::Y
    } else if belt && shape == "extended" {
        side == Dir::Up
    } else {
        side == facing
    };
    if !active {
        return None;
    }
    let h = horizontal_angle(side);
    Some(if belt {
        match shape.as_str() {
            "extended" => rotate(voxel(8.0, 15.5, 13.0), horizontal_angle(facing), Axis::Y),
            "pulling" | "pushing" => rotate(voxel(8.0, 12.0, 8.675), h, Axis::Y),
            _ => rotate(voxel(8.0, 13.0, 7.5), h, Axis::Y),
        }
    } else if facing.axis() == Axis::Y {
        let y = if facing == Dir::Down { 14.0 } else { 2.0 };
        rotate(voxel(8.0, y, 15.5), h, Axis::Y)
    } else {
        rotate(voxel(8.0, 12.2, 8.55), h, Axis::Y)
    })
}

/// The slot of behaviour `kind` on `side`, or None where the face has none: the port's own
/// blocks, then the features' (`features::ValueBoxes`).
pub fn slot(
    host: &dyn Host,
    level: LevelRef,
    pos: [i32; 3],
    id: &str,
    which: u8,
    side: Dir,
) -> Offset {
    if let Some(v) = crate::features::value_boxes(id) {
        return (v.slot)(host, level, pos, which, side);
    }
    own_slot(host, level, pos, id, which, side)
}

fn own_slot(
    host: &dyn Host,
    level: LevelRef,
    pos: [i32; 3],
    id: &str,
    which: u8,
    side: Dir,
) -> Offset {
    let path = id.strip_prefix("create:")?;
    match (path, which) {
        ("brass_funnel" | "brass_belt_funnel", 0) => funnel_slot(host, level, pos, id, side),
        ("smart_chute", 0) => (side.axis() != Axis::Y)
            .then(|| rotate(voxel(8.0, 11.0, 15.5), horizontal_angle(side), Axis::Y)),
        ("smart_fluid_pipe", 0) => smart_pipe_slot(host, level, pos).map(|(point, _, _)| point),
        ("deployer", 0) => {
            let facing = dir_prop(host, level, pos, "facing")?;
            let along = bool_prop(host, level, pos, "axis_along_first");
            let rotation = crate::kinetics::kinds::gauge_axis(facing, along);
            if side.axis() == facing.axis() || side.axis() == rotation {
                return None;
            }
            let v = sided(voxel(8.0, 8.0, 15.5), side);
            let n = facing.normal();
            Some([
                v[0] - f64::from(n[0]) * 0.125,
                v[1] - f64::from(n[1]) * 0.125,
                v[2] - f64::from(n[2]) * 0.125,
            ])
        }
        ("mechanical_saw", 0) => {
            // Not sided: one slot on the top of an upward saw.
            if dir_prop(host, level, pos, "facing")? != Dir::Up {
                return None;
            }
            let offset = if bool_prop(host, level, pos, "flipped") { -3.0 } else { 3.0 };
            Some(if bool_prop(host, level, pos, "axis_along_first") {
                voxel(8.0 + offset, 12.5, 8.0)
            } else {
                voxel(8.0, 12.5, 8.0 + offset)
            })
        }
        ("brass_tunnel", 0) => {
            let open = super::brass_tunnel::open_sides(host, level, pos);
            open.contains(&side).then(|| sided(voxel(8.0, 13.0, 15.5), side))
        }
        ("brass_tunnel", 1) => (side == Dir::Up
            && super::brass_tunnel::has_distribution(host, level, pos))
        .then(|| sided(voxel(8.0, 8.0, 15.5), side)),
        ("mechanical_arm", 0) => {
            if side.axis() == Axis::Y {
                return None;
            }
            let y = if bool_prop(host, level, pos, "ceiling") { 13.0 } else { 3.0 };
            Some(rotate(voxel(8.0, y, 15.5), horizontal_angle(side), Axis::Y))
        }
        // `DirectionalExtenderScrollOptionSlot`: the movement mode on the sides off the facing
        // (and a piston's shaft), set back an eighth from the front.
        (
            "mechanical_piston" | "sticky_mechanical_piston" | "mechanical_bearing"
            | "clockwork_bearing",
            0,
        ) => {
            let facing = dir_prop(host, level, pos, "facing")?;
            if side.axis() == facing.axis() {
                return None;
            }
            if !path.ends_with("_bearing") {
                let along = bool_prop(host, level, pos, "axis_along_first");
                if side.axis() == crate::kinetics::kinds::gauge_axis(facing, along) {
                    return None;
                }
            }
            let v = sided(voxel(8.0, 8.0, 15.5), side);
            let n = facing.normal();
            Some([
                v[0] - f64::from(n[0]) * 0.125,
                v[1] - f64::from(n[1]) * 0.125,
                v[2] - f64::from(n[2]) * 0.125,
            ])
        }
        // `BasinValueBox`: the recipe filter on each horizontal side, high on the rim.
        ("basin", 0) => (side.axis() != Axis::Y).then(|| sided(voxel(8.0, 12.0, 16.05), side)),
        ("rope_pulley", 0) => (side == Dir::Up).then(|| sided(voxel(8.0, 8.0, 15.5), side)),
        // `CartAssemblerValueBoxTransform`: the two sides across the rail.
        ("cart_assembler", 0) => {
            let ns = prop(host, level, pos, "shape").as_deref() == Some("north_south");
            (side.axis() != Axis::Y && (side.axis() == Axis::X) == ns)
                .then(|| sided(voxel(8.0, 7.0, 17.5), side))
        }
        // `CenteredSideValueBoxTransform`: the middle of every face.
        ("linear_chassis" | "secondary_linear_chassis" | "radial_chassis", 0) => {
            Some(sided(voxel(8.0, 8.0, 15.5), side))
        }
        // `ControllerValueBoxTransform`: the horizontal sides off its axis.
        ("rotation_speed_controller", 0) => {
            let axis = prop(host, level, pos, "axis").and_then(|a| Axis::parse(&a))?;
            (side.axis() != Axis::Y && side.axis() != axis)
                .then(|| sided(voxel(8.0, 11.0, 15.5), side))
        }
        ("creative_motor", 0) => {
            let facing = dir_prop(host, level, pos, "facing")?;
            if facing.axis() != Axis::Y && side == Dir::Down || side.axis() == facing.axis() {
                return None;
            }
            let v = sided(voxel(8.0, 8.0, 12.5), side);
            let n = facing.normal();
            Some([
                v[0] - f64::from(n[0]) * 0.0625,
                v[1] - f64::from(n[1]) * 0.0625,
                v[2] - f64::from(n[2]) * 0.0625,
            ])
        }
        _ => None,
    }
}

/// `ValueBoxTransform.rotate` for a slot on `side`: rotations (axis, degrees) applied in order.
fn rotations(host: &dyn Host, level: LevelRef, pos: [i32; 3], id: &str, side: Dir) -> Vec<([f32; 3], f32)> {
    const X: [f32; 3] = [1.0, 0.0, 0.0];
    const Y: [f32; 3] = [0.0, 1.0, 0.0];
    let sided = |side: Dir| {
        let x = match side {
            Dir::Up => 90.0,
            Dir::Down => 270.0,
            _ => 0.0,
        };
        vec![(Y, horizontal_angle(side) + 180.0), (X, x)]
    };
    match id {
        "create:smart_fluid_pipe" => smart_pipe_slot(host, level, pos)
            .map(|(_, yaw, pitch)| vec![(Y, yaw), (X, pitch)])
            .unwrap_or_default(),
        "create:brass_funnel" | "create:brass_belt_funnel" => {
            let Some(facing) = dir_prop(host, level, pos, "facing") else {
                return sided(side);
            };
            if facing.axis() == Axis::Y {
                return sided(side);
            }
            let shape = prop(host, level, pos, "shape").unwrap_or_default();
            if id == "create:brass_belt_funnel" && shape == "extended" {
                return vec![(Y, horizontal_angle(facing)), (X, 90.0)];
            }
            let mut r = sided(side);
            if id == "create:brass_funnel" || shape == "pulling" || shape == "pushing" {
                r.push((X, -22.5));
            }
            r
        }
        "create:deployer"
        | "create:mechanical_piston"
        | "create:sticky_mechanical_piston"
        | "create:mechanical_bearing"
        | "create:clockwork_bearing" => {
            let mut r = Vec::new();
            if side.axis() == Axis::Y
                && let Some(facing) = dir_prop(host, level, pos, "facing")
            {
                r.push((Y, 180.0 + horizontal_angle(facing)));
            }
            r.extend(sided(side));
            r
        }
        "create:mechanical_saw" => {
            let along = bool_prop(host, level, pos, "axis_along_first");
            let flipped = bool_prop(host, level, pos, "flipped");
            let y = if along { 90.0 } else { 0.0 } + if flipped { 0.0 } else { 180.0 };
            vec![(Y, y), (X, 90.0)]
        }
        // `FilteredDetectorFilterSlot.rotate`: on the top, turned to read along the facing.
        "create:content_observer" | "create:stockpile_switch" => {
            let mut r = sided(side);
            if side == Dir::Up
                && let Some(facing) = dir_prop(host, level, pos, "facing").filter(|f| f.axis() != Axis::Y)
            {
                r.push(([0.0, 0.0, 1.0], -horizontal_angle(facing) + 180.0));
            }
            r
        }
        // `CreativeCrateBlockEntity.createFilter`: flat on the top.
        "create:creative_crate" => vec![(X, 90.0)],
        _ => sided(side),
    }
}

/// A filter drawn in its slot (`FilteringRenderer`).
pub struct SlotDraw {
    pub side: Dir,
    pub offset: [f64; 3],
    pub rotations: Vec<([f32; 3], f32)>,
    pub filter: Compound,
}

/// Every filter the block shows, one per active face of its slot.
pub fn filter_draws(host: &dyn Host, level: LevelRef, pos: [i32; 3], nbt: &Compound) -> Vec<SlotDraw> {
    let Some(id) = level.block(host, pos).map(|b| b.id(host)) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (index, &kind) in kinds(&id).iter().enumerate() {
        if !matches!(kind, Kind::Filter | Kind::SidedFilter) {
            continue;
        }
        let faces: &[Dir] = if matches!(id.as_str(), "create:mechanical_saw" | "create:smart_fluid_pipe") {
            &[Dir::Up]
        } else {
            &[Dir::Down, Dir::Up, Dir::North, Dir::South, Dir::West, Dir::East]
        };
        for &side in faces {
            let Some(filter) = filter_on(nbt, kind, side) else {
                continue;
            };
            let Some(offset) = slot(host, level, pos, &id, index as u8, side) else {
                continue;
            };
            out.push(SlotDraw {
                side,
                offset,
                rotations: rotations(host, level, pos, &id, side),
                filter,
            });
        }
    }
    out
}

/// The behaviours a block has, in Create's order.
pub fn kinds(id: &str) -> &'static [Kind] {
    match id {
        "create:brass_funnel" | "create:brass_belt_funnel" | "create:smart_chute"
        | "create:deployer" | "create:mechanical_saw" | "create:smart_fluid_pipe"
        | "create:basin" => &[Kind::Filter],
        "create:brass_tunnel" => &[Kind::SidedFilter, Kind::Option(6)],
        "create:mechanical_arm" => &[Kind::Option(3)],
        "create:creative_motor" | "create:rotation_speed_controller" => &[Kind::Speed],
        "create:mechanical_piston"
        | "create:sticky_mechanical_piston"
        | "create:mechanical_bearing"
        | "create:clockwork_bearing"
        | "create:rope_pulley" => &[Kind::Option(3)],
        "create:linear_chassis" | "create:secondary_linear_chassis" | "create:radial_chassis" => {
            &[Kind::Range]
        }
        "create:cart_assembler" => &[Kind::Option(3)],
        _ => crate::features::value_boxes(id).map_or(&[], |v| v.kinds),
    }
}

/// `FilteringBehaviour.withPredicate`: whether the filter slot of block `id` takes `stack`.
/// Contraption controls take only `#create:contraption_controlled` items, table cloths no filter
/// or shopping list (`TableClothFilteringBehaviour`); every other slot takes anything.
pub fn filter_allowed(host: &dyn Host, id: &str, stack: &ItemStack) -> bool {
    use crate::processing::recipes::TagCheck;
    let item = stack.item().id(host);
    if id == "create:contraption_controls" {
        return crate::processing::items::HostTags(host).item_in_tag(&item, "create:contraption_controlled");
    }
    if id == crate::contraptions::more::roller::ID {
        return crate::contraptions::more::roller::valid_material(host, stack);
    }
    if id.ends_with("_table_cloth") {
        return !matches!(
            item.as_str(),
            "create:filter" | "create:attribute_filter" | "create:package_filter" | "create:shopping_list"
        );
    }
    true
}

/// Whether the block has value boxes at all.
pub fn has_boxes(id: &str) -> bool {
    !kinds(id).is_empty()
}

/// The filter stack's `getMaxStackSize` (64 for none).
fn filter_max(host: &dyn Host, filter: Option<&Compound>) -> u32 {
    filter
        .and_then(|f| ItemStack::from_nbt(host, f))
        .and_then(|s| host.max_stack_size(s.item()))
        .unwrap_or(64)
}

/// `showCountWhen`: whether a filter also takes an amount (`supportsAmountOnFilter`,
/// `SmartChuteBlockEntity.isExtracting`).
pub(crate) fn shows_count(host: &dyn Host, level: LevelRef, pos: [i32; 3], id: &str) -> bool {
    match id {
        "create:brass_belt_funnel" => {
            prop(host, level, pos, "shape").as_deref() == Some("pushing")
                || super::belt::line_of(host, level, [pos[0], pos[1] - 1, pos[2]]).is_some()
        }
        "create:brass_funnel" => bool_prop(host, level, pos, "extracting"),
        "create:smart_chute" => {
            let above = [pos[0], pos[1] + 1, pos[2]];
            !super::chute::is_chute(host, level, above)
                && level.block(host, above).is_some_and(|b| {
                    !matches!(b.id(host).as_str(), "minecraft:air" | "minecraft:cave_air" | "minecraft:water" | "minecraft:lava")
                })
        }
        _ => false,
    }
}

/// The filter stack a `Filter` behaviour holds on `side` (the tunnel's per side).
pub fn filter_on(nbt: &Compound, kind: Kind, side: Dir) -> Option<Compound> {
    match kind {
        Kind::Filter => super::filter::of_nbt(nbt),
        Kind::SidedFilter => side_entry(nbt, side).and_then(|c| super::filter::of_nbt(&c)),
        _ => None,
    }
}

/// A tunnel side's entry in `Filters`.
pub fn side_entry(nbt: &Compound, side: Dir) -> Option<Compound> {
    let Some(Tag::List(l)) = nbt.get(&"Filters".into()) else {
        return None;
    };
    l.iter().find_map(|t| match t {
        Tag::Compound(c) if kw::get_i32(c, "Side") == side.index() as i32 => Some(c.clone()),
        _ => None,
    })
}

/// `ValueSettingsInputHandler.onBlockActivated`'s search: the first active behaviour whose slot
/// on the clicked face holds the point clicked (`hit`, in world coordinates). `nbt` is the block
/// entity's data (the client's copy on the client).
pub fn find(
    host: &dyn Host,
    level: LevelRef,
    pos: [i32; 3],
    face: Dir,
    hit: [f64; 3],
    nbt: Option<&Compound>,
    wrench: bool,
) -> Option<Found> {
    let id = level.block(host, pos)?.id(host);
    let local = [
        hit[0] - f64::from(pos[0]),
        hit[1] - f64::from(pos[1]),
        hit[2] - f64::from(pos[2]),
    ];
    for (index, &kind) in kinds(&id).iter().enumerate() {
        if kind == Kind::Range && !wrench {
            continue;
        }
        let Some(offset) = slot(host, level, pos, &id, index as u8, face) else {
            continue;
        };
        let d = (0..3).map(|i| (local[i] - offset[i]).powi(2)).sum::<f64>().sqrt();
        // `testHit`: within half the box's scale (0.5).
        if d >= 0.25 {
            continue;
        }
        let settings = match kind {
            // `TableClothFilteringBehaviour.isCountVisible`: a price item set.
            Kind::Filter if id.ends_with("_table_cloth") => nbt.and_then(super::filter::of_nbt).is_some(),
            Kind::Filter => {
                let filter = nbt.and_then(super::filter::of_nbt);
                shows_count(host, level, pos, &id) && filter_max(host, filter.as_ref()) > 1
            }
            Kind::SidedFilter => false,
            Kind::Option(_) | Kind::Speed | Kind::Range | Kind::Scroll(_) => true,
        };
        return Some(Found {
            index: index as u8,
            kind,
            side: face,
            settings,
        });
    }
    None
}

/// The board a behaviour shows (`createBoard`): its rows, the largest value, the milestone
/// interval, and the translation key of its title.
pub struct Board {
    pub title: &'static str,
    pub rows: Vec<String>,
    pub max: i32,
    pub milestone: i32,
    /// `ScrollOptionSettingsFormatter`: one icon per value, named by these keys.
    pub options: &'static [&'static str],
    /// Where the first option's icon is in `icons.png` (`AllIcons`); the rest follow it.
    pub icons: [f32; 2],
}

const MOVE_MODES: &[&str] = &[
    "create.contraptions.movement_mode.move_place",
    "create.contraptions.movement_mode.move_place_returned",
    "create.contraptions.movement_mode.move_never_place",
];

const ROTATE_MODES: &[&str] = &[
    "create.contraptions.movement_mode.rotate_place",
    "create.contraptions.movement_mode.rotate_place_returned",
    "create.contraptions.movement_mode.rotate_never_place",
];

const CART_MODES: &[&str] = &[
    "create.contraptions.cart_movement_mode.rotate",
    "create.contraptions.cart_movement_mode.rotate_paused",
    "create.contraptions.cart_movement_mode.rotation_locked",
];

const CLOCK_HANDS: &[&str] = &[
    "create.contraptions.clockwork.hour_first",
    "create.contraptions.clockwork.minute_first",
    "create.contraptions.clockwork.hour_first_24",
];

const ARM_MODES: &[&str] = &[
    "create.mechanical_arm.selection_mode.round_robin",
    "create.mechanical_arm.selection_mode.forced_round_robin",
    "create.mechanical_arm.selection_mode.prefer_first",
];

const TUNNEL_MODES: &[&str] = &[
    "create.tunnel.selection_mode.split",
    "create.tunnel.selection_mode.forced_split",
    "create.tunnel.selection_mode.round_robin",
    "create.tunnel.selection_mode.forced_round_robin",
    "create.tunnel.selection_mode.prefer_nearest",
    "create.tunnel.selection_mode.randomize",
];

/// The board for the behaviour found on the block `id` (a feature's block: its own `board`).
pub fn board(host: &dyn Host, id: &str, found: Found, nbt: Option<&Compound>) -> Board {
    if let Some(v) = crate::features::value_boxes(id) {
        return (v.board)(host, found, nbt);
    }
    match found.kind {
        Kind::Filter | Kind::SidedFilter => {
            let filter = nbt.and_then(|n| filter_on(n, found.kind, found.side));
            Board {
                title: "create.logistics.filter.extracted_amount",
                rows: vec![
                    "create.logistics.filter.up_to".into(),
                    "create.logistics.filter.exactly".into(),
                ],
                max: filter_max(host, filter.as_ref()) as i32,
                milestone: 16,
                options: &[],
                icons: [0.0, 0.0],
            }
        }
        Kind::Option(n) => {
            let (title, options, icons) = match id {
                "create:mechanical_arm" => (
                    "create.logistics.when_multiple_outputs_available",
                    ARM_MODES,
                    [64.0, 64.0],
                ),
                "create:mechanical_bearing" => {
                    ("create.contraptions.movement_mode", ROTATE_MODES, [96.0, 16.0])
                }
                "create:cart_assembler" => {
                    ("create.contraptions.cart_movement_mode", CART_MODES, [192.0, 16.0])
                }
                "create:clockwork_bearing" => {
                    ("create.contraptions.clockwork.clock_hands", CLOCK_HANDS, [80.0, 80.0])
                }
                "create:mechanical_piston"
                | "create:sticky_mechanical_piston"
                | "create:rope_pulley" => {
                    ("create.contraptions.movement_mode", MOVE_MODES, [144.0, 16.0])
                }
                _ => (
                    "create.logistics.when_multiple_outputs_available",
                    TUNNEL_MODES,
                    [64.0, 48.0],
                ),
            };
            Board {
                title,
                rows: vec!["Select".into()],
                max: n - 1,
                milestone: 1,
                options,
                icons,
            }
        }
        // A feature's scroll comes with its own board (`features::ValueBoxes::board`).
        Kind::Scroll(_) => Board {
            title: "",
            rows: vec![String::new()],
            max: 0,
            milestone: 1,
            options: &[],
            icons: [0.0, 0.0],
        },
        Kind::Range => Board {
            title: if id == "create:radial_chassis" {
                "create.contraptions.chassis.radius"
            } else {
                "create.contraptions.chassis.range"
            },
            rows: vec!["create.contraptions.chassis.distance".into()],
            max: crate::contraptions::MAX_CHASSIS_RANGE - 1,
            milestone: 1,
            options: &[],
            icons: [0.0, 0.0],
        },
        Kind::Speed => Board {
            title: if id == "create:rotation_speed_controller" {
                "create.kinetics.speed_controller.rotation_speed"
            } else {
                "create.kinetics.creative_motor.rotation_speed"
            },
            rows: vec!["\u{27f3}".into(), "\u{27f2}".into()],
            max: 256,
            milestone: 32,
            options: &[],
            icons: [0.0, 0.0],
        },
    }
}

/// `getValueSettings`: the row and value the board starts on.
pub fn current(found: Found, nbt: Option<&Compound>) -> (i32, i32) {
    if let Kind::Scroll(s) = found.kind {
        return (s.get)(nbt);
    }
    let Some(nbt) = nbt else {
        return match found.kind {
            Kind::Speed => (1, 16),
            Kind::Option(_) | Kind::Scroll(_) => (0, 0),
            Kind::Range => (0, crate::contraptions::chassis::DEFAULT_RANGE - 1),
            _ => (0, 64),
        };
    };
    match found.kind {
        Kind::Filter | Kind::SidedFilter => {
            let source = match found.kind {
                Kind::SidedFilter => side_entry(nbt, found.side).unwrap_or_default(),
                _ => nbt.clone(),
            };
            let (count, up_to) = super::filter::amount(&source);
            (if up_to { 0 } else { 1 }, count as i32)
        }
        Kind::Option(_) | Kind::Scroll(_) => (0, kw::get_i32(nbt, kw::SCROLL_VALUE)),
        Kind::Range => (0, crate::contraptions::chassis::range(nbt) - 1),
        Kind::Speed => {
            let v = if nbt.get(&kw::SCROLL_VALUE.into()).is_some() {
                kw::get_i32(nbt, kw::SCROLL_VALUE)
            } else {
                16
            };
            (if v < 0 { 0 } else { 1 }, v.abs())
        }
    }
}

/// `formatValue` / `formatSettings`: the cursor's text for a row and value.
pub fn format(found: Found, board: &Board, row: i32, value: i32) -> String {
    match found.kind {
        Kind::Filter | Kind::SidedFilter => {
            if row == 0 && value == board.max {
                "*".into()
            } else {
                format!("{}{}", if row == 0 { "\u{2264}" } else { "=" }, value.max(1))
            }
        }
        Kind::Option(_) => String::new(),
        Kind::Scroll(s) => (s.format)(row, value),
        Kind::Range => format!("{}", value + 1),
        Kind::Speed => format!(
            "{}{}",
            value.max(1),
            if row == 0 { "\u{27f3}" } else { "\u{27f2}" }
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sided_slots_turn_to_their_face() {
        let south = voxel(8.0, 8.0, 15.5);
        let close = |a: [f64; 3], b: [f64; 3]| (0..3).all(|i| (a[i] - b[i]).abs() < 1e-5);
        assert!(close(sided(south, Dir::South), [0.5, 0.5, 15.5 / 16.0]));
        assert!(close(sided(south, Dir::North), [0.5, 0.5, 0.5 / 16.0]));
        assert!(close(sided(south, Dir::East), [15.5 / 16.0, 0.5, 0.5]));
        assert!(close(sided(south, Dir::West), [0.5 / 16.0, 0.5, 0.5]));
        assert!(close(sided(south, Dir::Up), [0.5, 15.5 / 16.0, 0.5]));
        assert!(close(sided(south, Dir::Down), [0.5, 0.5 / 16.0, 0.5]));
    }
}
