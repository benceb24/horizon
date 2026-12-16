//! Mechanical belts (`BeltBlock`, `BeltBlockEntity`, `BeltConnectorItem`), horizontal ones.
//!
//! A belt connector used on one shaft and then on another at the same height, lined up across
//! their axis and at most 20 blocks apart (`maxBeltLength`), lays a belt between them: `start` at
//! the first, `end` at the second, `middle` between, facing from the first to the second. Its two
//! ends are pulleys on the shafts' axis and join the kinetic network; every part of the belt turns
//! at one speed. Items lie in the belt's own inventory (`BeltInventory`), kept by its start part:
//! they move `|rpm| / 480` blocks a tick (`getBeltMovementSpeed`) towards `getMovementFacing`, a
//! block apart; one reaching the end goes into a depot, drain or belt there, waits at a solid face,
//! or rolls off. Items landing on the belt go in; a press over it holds what it can press.

use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::{
    Compound, Host, HostTransaction, InteractionResult, ItemPlace, ItemResource, ItemStack,
    LevelRef, ServerHost, Tag,
};

use crate::processing::recipes::Book;

use crate::kinetics::geometry::{Axis, Dir};
use crate::processing::{depot, items};

pub const MAX_LENGTH: i32 = 20;

/// Each player's first click: (dimension, shaft position).
#[derive(Default)]
pub struct Pending(Mutex<HashMap<u128, (String, [i32; 3])>>);

/// The direction items move on a belt facing `facing` at `speed` (`getMovementFacing`).
pub fn movement(facing: Dir, speed: f32) -> Dir {
    let axis = facing.axis();
    let negative = (speed < 0.0) ^ (axis == Axis::X);
    Dir::of(axis, !negative)
}

/// `BeltSlope`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slope {
    Horizontal,
    Upward,
    Downward,
    Vertical,
    Sideways,
}

impl Slope {
    pub fn parse(s: &str) -> Slope {
        match s {
            "upward" => Slope::Upward,
            "downward" => Slope::Downward,
            "vertical" => Slope::Vertical,
            "sideways" => Slope::Sideways,
            _ => Slope::Horizontal,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Slope::Horizontal => "horizontal",
            Slope::Upward => "upward",
            Slope::Downward => "downward",
            Slope::Vertical => "vertical",
            Slope::Sideways => "sideways",
        }
    }

    pub fn diagonal(self) -> bool {
        matches!(self, Slope::Upward | Slope::Downward)
    }

    /// `BeltBlock.canTransportObjects`.
    pub fn carries(self) -> bool {
        !matches!(self, Slope::Vertical | Slope::Sideways)
    }

    fn verticality(self) -> i32 {
        match self {
            Slope::Upward => 1,
            Slope::Downward => -1,
            _ => 0,
        }
    }
}

/// `BeltBlock.nextSegmentPosition(forward)`: the step from one part to the next.
pub fn step(facing: Dir, slope: Slope) -> [i32; 3] {
    if slope == Slope::Vertical {
        return [0, if facing.positive() { 1 } else { -1 }, 0];
    }
    let n = facing.normal();
    [n[0], slope.verticality(), n[2]]
}

/// A whole belt: its start part (the controller), facing, slope and length.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub start: [i32; 3],
    pub facing: Dir,
    pub slope: Slope,
    pub len: i32,
}

impl Line {
    /// `BeltHelper.getPositionForOffset` (offsets past either end stay at that end's height).
    pub fn segment(&self, offset: i32) -> [i32; 3] {
        if self.slope == Slope::Vertical {
            let s = step(self.facing, self.slope);
            return add(self.start, Dir::Up, s[1] * offset);
        }
        let n = self.facing.normal();
        let v = self.slope.verticality();
        [
            self.start[0] + offset * n[0],
            self.start[1] + offset.clamp(0, self.len - 1) * v,
            self.start[2] + offset * n[2],
        ]
    }

    /// `BeltHelper.getVectorForOffset`: the world point `offset` along the belt.
    pub fn point(&self, offset: f32) -> [f64; 3] {
        let v = self.slope.verticality() as f32;
        let vertical = if offset < 0.5 {
            0.0
        } else {
            v * (offset.min(self.len as f32 - 0.5) - 0.5)
        };
        let n = self.facing.normal();
        let h = if self.slope == Slope::Vertical {
            0.0
        } else {
            offset - 0.5
        };
        [
            self.start[0] as f64 + 0.5 + (n[0] as f32 * h) as f64,
            self.start[1] as f64 + 0.5 + vertical as f64,
            self.start[2] as f64 + 0.5 + (n[2] as f32 * h) as f64,
        ]
    }

    /// `getBeltChainDirection` for items moving forward (`positive`) or back.
    pub fn chain_direction(&self, positive: bool) -> [f64; 3] {
        let s = step(self.facing, self.slope);
        let k = if positive { 1.0 } else { -1.0 };
        [s[0] as f64 * k, s[1] as f64 * k, s[2] as f64 * k]
    }
}

/// `BeltConnectorItem.canConnect`'s shape rules (both shafts on one axis, a straight, diagonal
/// or vertical run across it, at most `MAX_LENGTH` apart).
pub fn can_connect(a: [i32; 3], a_axis: Axis, b: [i32; 3], b_axis: Axis) -> bool {
    let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let dist2 = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]) as f64;
    if dist2 >= (MAX_LENGTH as f64).powi(2) {
        return false;
    }
    let (x, y, z) = (d[0].abs(), d[1].abs(), d[2].abs());
    let sames = (x == y) as i32 + (y == z) as i32 + (z == x) as i32;
    a_axis == b_axis
        && a_axis.choose(d) == 0
        && sames == 1
        && !(a_axis == Axis::Y && d[0] != 0 && d[2] != 0)
}

/// The belt laid from `a` to `b` (`createBelts`): each position, its slope and part, and the
/// facing; None when they don't line up. `shaft_at` says which positions hold a shaft on the
/// belt's axis (they become `pulley` parts), `a_axis` is the first shaft's axis.
pub fn plan(
    a: [i32; 3],
    a_axis: Axis,
    b: [i32; 3],
    b_axis: Axis,
) -> Option<(Dir, Vec<([i32; 3], Slope, &'static str)>)> {
    if !can_connect(a, a_axis, b, b_axis) {
        return None;
    }
    let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    // `getSlopeBetween`, `getFacingFromTo`.
    let mut slope = if d[1] != 0 {
        if d[0] != 0 || d[2] != 0 {
            if d[1] > 0 {
                Slope::Upward
            } else {
                Slope::Downward
            }
        } else {
            Slope::Vertical
        }
    } else {
        Slope::Horizontal
    };
    let belt_axis = if a[0] == b[0] { Axis::Z } else { Axis::X };
    let positive = if d[0] == 0 && d[2] == 0 {
        d[1] > 0
    } else {
        belt_axis.choose(d) > 0
    };
    let mut facing = Dir::of(belt_axis, positive);
    if d[0] == d[2] {
        let across = if a_axis == Axis::X { Axis::Z } else { Axis::X };
        facing = Dir::of(across, positive);
    }
    if a_axis == Axis::Y {
        slope = Slope::Sideways;
    }
    let s = step(
        facing,
        if slope == Slope::Sideways {
            Slope::Horizontal
        } else {
            slope
        },
    );
    let mut out = Vec::new();
    let mut p = a;
    for _ in 0..1000 {
        let part = if p == a { "start" } else { "middle" };
        out.push((p, slope, part));
        p = [p[0] + s[0], p[1] + s[1], p[2] + s[2]];
        if p == b {
            break;
        }
    }
    if p != b {
        return None;
    }
    out.push((b, slope, "end"));
    Some((facing, out))
}

fn shaft_axis(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> Option<Axis> {
    let block = level.block(host, pos)?.id(host);
    if block != "create:shaft" {
        return None;
    }
    Axis::parse(&level.block_property(host, pos, "axis")?)
}

/// A belt connector used on a shaft.
pub fn connector_click(
    host: &mut dyn ServerHost,
    pending: &Pending,
    click: &mod_api::BlockClick<'_>,
) -> Option<InteractionResult> {
    let stack = click.stack?;
    if items::item_id(&*host, stack) != "create:belt_connector" {
        return None;
    }
    let player = host.players().acting_player()?;
    let level = player.level(&*host)?;
    let dimension = level.dimension_id().to_owned();
    let axis = shaft_axis(&*host, level, click.pos)?;
    let first = pending.0.lock().unwrap().remove(&click.player);
    let Some((dim, from)) = first else {
        pending
            .0
            .lock()
            .unwrap()
            .insert(click.player, (dimension, click.pos));
        return Some(InteractionResult::Success);
    };
    if dim != dimension || from == click.pos {
        return Some(InteractionResult::Success);
    }
    let Some(from_axis) = shaft_axis(&*host, level, from) else {
        return Some(InteractionResult::Fail);
    };
    let Some((facing, parts)) = plan(from, from_axis, click.pos, axis) else {
        return Some(InteractionResult::Fail);
    };
    // Every block between the shafts must be free or a shaft on the same axis.
    let mut kinds = Vec::new();
    for (p, _, part) in &parts {
        let mut kind = *part;
        if *part == "middle" {
            let id = id_at(&*host, level, *p).unwrap_or_default();
            if shaft_axis(&*host, level, *p) == Some(axis) {
                kind = "pulley";
            } else if !matches!(
                id.as_str(),
                "minecraft:air"
                    | "minecraft:cave_air"
                    | "minecraft:water"
                    | "minecraft:short_grass"
            ) {
                return Some(InteractionResult::Fail);
            }
        }
        kinds.push(kind);
    }
    for ((p, slope, _), part) in parts.into_iter().zip(kinds) {
        let text = format!(
            "create:belt[facing={},part={},slope={},casing=false,waterlogged=false]",
            facing.name(),
            part,
            slope.name()
        );
        if let Some(state) = host.block_state_id(&text) {
            let _ = level.set_block(
                host,
                p,
                state,
                mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS,
            );
        }
    }
    let place = ItemPlace::PlayerHand {
        player: click.player,
        hand: click.hand,
    };
    let resource = ItemResource::of(stack);
    // `BeltConnectorItem.useOn`: not used up in creative.
    let creative = host
        .player(click.player)
        .and_then(|p| p.is_creative(&*host))
        .unwrap_or(false);
    if !creative {
        let _ = host.transaction(|host, tx| Ok::<_, ()>(place.extract(host, tx, &resource, 1)));
    }
    Some(InteractionResult::Success)
}

/// Create's NBT keys for the belt's inventory (`BeltInventory.write`), kept by the start part.
pub const INVENTORY: &str = "Inventory";
/// `BeltBlockEntity.casing`: `NONE`, `ANDESITE` or `BRASS`.
pub const CASING: &str = "Casing";

/// `BeltBlock.useItemOn` with a casing, `onWrenched` on a cased part: the part's casing.
pub fn set_casing(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    casing: Option<&str>,
) -> bool {
    if id_at(&*host, level, pos).as_deref() != Some("create:belt") {
        return false;
    }
    let cased = casing.is_some();
    let now = level.block_property(&*host, pos, "casing").as_deref() == Some("true");
    if now != cased {
        let props: Vec<String> = ["facing", "part", "slope", "waterlogged"]
            .into_iter()
            .filter_map(|k| level.block_property(&*host, pos, k).map(|v| format!("{k}={v}")))
            .collect();
        let text = format!("create:belt[casing={cased},{}]", props.join(","));
        let Some(next) = host.block_state_id(&text) else {
            return false;
        };
        let _ = level.set_block(
            host,
            pos,
            next,
            mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS,
        );
    }
    if let Some(entity) = host.block_entity(level, pos) {
        let mut c = Compound::new();
        c.insert(CASING.into(), Tag::String(casing.unwrap_or("NONE").into()));
        let _ = entity.merge_data(host, c);
    }
    true
}

/// `TransportedItemStack`: a stack lying on a belt, `pos` blocks from the start edge.
#[derive(Clone, Debug, PartialEq)]
pub struct Transported {
    pub stack: ItemStack,
    pub pos: f32,
    pub prev: f32,
    pub side: f32,
    pub angle: i32,
    /// Held by processing above it (`locked`).
    pub locked: bool,
    /// Ticks of fan processing left, and the kind (`processingTime`, `processedBy`).
    pub processing: i32,
    pub processed_by: String,
    /// The part it went in at and the way it came (`insertedAt`, `insertedFrom`).
    pub inserted_at: i32,
    pub inserted_from: Dir,
}

impl Transported {
    /// A new stack on the belt (`new TransportedItemStack`): a random angle, from above.
    pub fn new(stack: ItemStack, pos: f32, angle: i32) -> Transported {
        let t = Transported {
            stack,
            pos,
            prev: pos,
            side: 0.0,
            angle,
            locked: false,
            processing: 0,
            processed_by: String::new(),
            inserted_at: pos as i32,
            inserted_from: Dir::Up,
        };
        Transported {
            side: t.target_side(),
            ..t
        }
    }

    /// `getTargetSideOffset`.
    pub fn target_side(&self) -> f32 {
        (self.angle as f32 - 180.0) / (360.0 * 3.0)
    }
}

fn f32_of(c: &Compound, k: &str) -> f32 {
    crate::kinetics::world::get_f32(c, k)
}

/// The items on the belt as its start part keeps them (`BeltInventory.read`).
pub fn read_items(host: &dyn Host, nbt: &Compound) -> Vec<Transported> {
    let Some(Tag::Compound(inv)) = nbt.get(&INVENTORY.into()) else {
        return Vec::new();
    };
    let Some(Tag::List(list)) = inv.get(&"Items".into()) else {
        return Vec::new();
    };
    list.iter()
        .filter_map(|t| {
            let Tag::Compound(c) = t else { return None };
            let Some(Tag::Compound(item)) = c.get(&"Item".into()) else {
                return None;
            };
            let stack = ItemStack::from_nbt(host, item)?;
            let pos = f32_of(c, "Pos");
            Some(Transported {
                stack,
                pos,
                prev: if c.get(&"PrevPos".into()).is_some() {
                    f32_of(c, "PrevPos")
                } else {
                    pos
                },
                side: f32_of(c, "Offset"),
                angle: crate::kinetics::world::get_i32(c, "Angle"),
                locked: crate::kinetics::world::get_bool(c, "Locked"),
                processing: crate::kinetics::world::get_i32(c, "Time"),
                processed_by: match c.get(&"By".into()) {
                    Some(Tag::String(s)) => s.to_string_lossy(),
                    _ => String::new(),
                },
                inserted_at: crate::kinetics::world::get_i32(c, "InSegment"),
                inserted_from: Dir::ALL
                    .get(if c.get(&"InDirection".into()).is_some() {
                        crate::kinetics::world::get_i32(c, "InDirection") as usize
                    } else {
                        1
                    })
                    .copied()
                    .unwrap_or(Dir::Up),
            })
        })
        .collect()
}

pub fn items_tag(host: &dyn Host, items: &[Transported]) -> Tag {
    let list = items
        .iter()
        .filter_map(|t| {
            let mut c = Compound::new();
            c.insert("Item".into(), Tag::Compound(t.stack.to_nbt(host)?));
            c.insert("Pos".into(), crate::kinetics::world::f32_tag(t.pos));
            c.insert("PrevPos".into(), crate::kinetics::world::f32_tag(t.prev));
            c.insert("Offset".into(), crate::kinetics::world::f32_tag(t.side));
            c.insert("Angle".into(), Tag::Int(t.angle));
            c.insert("InSegment".into(), Tag::Int(t.inserted_at));
            c.insert(
                "InDirection".into(),
                Tag::Int(t.inserted_from.index() as i32),
            );
            if t.locked {
                c.insert("Locked".into(), crate::kinetics::world::bool_tag(true));
            }
            if t.processing > 0 {
                c.insert("Time".into(), Tag::Int(t.processing));
                c.insert("By".into(), Tag::String(t.processed_by.as_str().into()));
            }
            Some(Tag::Compound(c))
        })
        .collect();
    let mut inv = Compound::new();
    inv.insert("Items".into(), Tag::List(list));
    Tag::Compound(inv)
}

fn id_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<String> {
    level.block(host, pos).map(|b| b.id(host))
}

fn add(pos: [i32; 3], d: Dir, n: i32) -> [i32; 3] {
    let s = d.normal();
    [pos[0] + s[0] * n, pos[1] + s[1] * n, pos[2] + s[2] * n]
}

/// A belt part's facing, slope and part.
pub fn shape(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<(Dir, Slope, String)> {
    if id_at(host, level, pos).as_deref() != Some("create:belt") {
        return None;
    }
    let facing = level
        .block_property(host, pos, "facing")
        .and_then(|f| Dir::parse(&f))?;
    let slope = Slope::parse(&level.block_property(host, pos, "slope").unwrap_or_default());
    let part = level.block_property(host, pos, "part").unwrap_or_default();
    Some((facing, slope, part))
}

/// The belt whose part is at `pos`, and that part's index (`getControllerBE`): found by walking
/// back to the start part and on to the end part.
pub fn line_of(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<(Line, i32)> {
    let (facing, slope, mut part) = shape(host, level, pos)?;
    let s = step(facing, slope);
    let mut start = pos;
    let mut index = 0;
    while part != "start" {
        if index >= MAX_LENGTH {
            return None;
        }
        start = [start[0] - s[0], start[1] - s[1], start[2] - s[2]];
        let (f, sl, p) = shape(host, level, start)?;
        if f != facing || sl != slope {
            return None;
        }
        part = p;
        index += 1;
    }
    let mut len = index + 1;
    let mut at = pos;
    let mut here = shape(host, level, pos)?.2;
    while here != "end" && len < MAX_LENGTH + 1 {
        at = [at[0] + s[0], at[1] + s[1], at[2] + s[2]];
        let Some((f, sl, p)) = shape(host, level, at) else {
            break;
        };
        if f != facing || sl != slope {
            break;
        }
        here = p;
        len += 1;
    }
    Some((
        Line {
            start,
            facing,
            slope,
            len,
        },
        index,
    ))
}

/// The start part, facing and index of the belt part at `pos`.
pub fn controller_of(
    host: &dyn Host,
    level: LevelRef,
    pos: [i32; 3],
) -> Option<([i32; 3], Dir, i32)> {
    line_of(host, level, pos).map(|(l, i)| (l.start, l.facing, i))
}

/// The belt's speed in blocks a tick along its own facing: negative runs back to the start
/// (`getDirectionAwareBeltMovementSpeed`).
pub fn chain_speed(facing: Dir, speed: f32) -> f32 {
    let v = speed.abs() / 480.0;
    if movement(facing, speed) == facing {
        v
    } else {
        -v
    }
}

/// What holds items still on a belt segment: a press or a spout two blocks over it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Processor {
    Press,
    Spout,
    Deployer,
}

pub fn processor_above(host: &dyn Host, level: LevelRef, segment: [i32; 3]) -> Option<Processor> {
    let above = [segment[0], segment[1] + 2, segment[2]];
    match id_at(host, level, above).as_deref() {
        Some("create:mechanical_press") => Some(Processor::Press),
        Some("create:spout") => Some(Processor::Spout),
        Some("create:deployer")
            if level.block_property(host, above, "facing").as_deref() == Some("down") =>
        {
            Some(Processor::Deployer)
        }
        _ => None,
    }
}

/// `onItemReceived` returning HOLD: the processor over `segment` holds `stack` for work.
fn takes(
    host: &dyn Host,
    book: &Book,
    level: LevelRef,
    segment: [i32; 3],
    stack: &ItemStack,
) -> bool {
    match processor_above(host, level, segment) {
        Some(Processor::Press) => press_takes(host, book, level, segment, stack),
        Some(Processor::Spout) => spout_takes(host, book, level, segment, stack),
        Some(Processor::Deployer) => crate::logistics::deployer::belt_holds(
            host,
            book,
            level,
            [segment[0], segment[1] + 2, segment[2]],
            stack,
            false,
        ),
        None => false,
    }
}

/// `whenItemHeld` not returning PASS: the processor keeps holding a held stack.
fn holds(
    host: &dyn Host,
    book: &Book,
    level: LevelRef,
    segment: [i32; 3],
    stack: &ItemStack,
) -> bool {
    let above = [segment[0], segment[1] + 2, segment[2]];
    match processor_above(host, level, segment) {
        Some(Processor::Press) => {
            let running = crate::kinetics::world::block_data(host, level, above).is_some_and(|d| {
                crate::kinetics::world::get_bool(&d, crate::processing::press::RUNNING)
            });
            running || press_takes(host, book, level, segment, stack)
        }
        Some(Processor::Spout) => spout_takes(host, book, level, segment, stack),
        Some(Processor::Deployer) => {
            crate::logistics::deployer::belt_holds(host, book, level, above, stack, true)
        }
        None => false,
    }
}

/// `SpoutBlockEntity.onItemReceived`/`whenItemHeld`: an item it can fill, unless the fluid it has
/// doesn't fill it.
fn spout_takes(
    host: &dyn Host,
    book: &Book,
    level: LevelRef,
    segment: [i32; 3],
    stack: &ItemStack,
) -> bool {
    use crate::fluids::spout;
    if !spout::can_be_filled(host, book, stack) {
        return false;
    }
    let above = [segment[0], segment[1] + 2, segment[2]];
    let data = crate::kinetics::world::block_data(host, level, above).unwrap_or_default();
    match spout::tank(host, &data) {
        None => true,
        Some(fluid) => spout::filling(host, book, stack, &fluid, &mut items::Rng::new(0)).is_some(),
    }
}

/// The stack held still on the belt part `segment` (by a processor over it), if any.
pub fn held_stack(host: &dyn Host, level: LevelRef, segment: [i32; 3]) -> Option<ItemStack> {
    let (start, _, index) = controller_of(host, level, segment)?;
    let data = crate::kinetics::world::block_data(host, level, start)?;
    read_items(host, &data)
        .into_iter()
        .find(|t| t.locked && t.pos as i32 == index)
        .map(|t| t.stack)
}

/// `handleProcessingOnItem` with `convertToAndLeaveHeld`: the held stack on `segment` becomes
/// `held` (None: gone), with `outputs` lying where it lay, moving on.
pub fn convert_held(
    host: &mut dyn ServerHost,
    level: LevelRef,
    segment: [i32; 3],
    held: Option<ItemStack>,
    outputs: Vec<ItemStack>,
) -> bool {
    let Some((start, facing, index)) = controller_of(&*host, level, segment) else {
        return false;
    };
    let Some(entity) = host.block_entity(level, start) else {
        return false;
    };
    let Some(mut data) = entity.data(&*host) else {
        return false;
    };
    let mut list = read_items(&*host, &data);
    let Some(i) = list.iter().position(|t| t.locked && t.pos as i32 == index) else {
        return false;
    };
    let t = list.remove(i);
    let ahead = chain_speed(
        facing,
        crate::kinetics::world::get_f32(&data, crate::kinetics::world::SPEED),
    )
    .signum()
        / 1024.0;
    for o in outputs {
        list.push(Transported {
            stack: o,
            pos: t.pos + ahead,
            prev: t.prev + ahead,
            locked: false,
            processing: 0,
            processed_by: String::new(),
            ..t.clone()
        });
    }
    if let Some(h) = held {
        list.push(Transported { stack: h, ..t });
    }
    data.insert(INVENTORY.into(), items_tag(&*host, &list));
    entity.merge_data(host, data).is_ok()
}

/// `BeltProcessingBehaviour.isBlocked`: something solid between the belt and the press.
fn blocked(host: &dyn Host, level: LevelRef, segment: [i32; 3]) -> bool {
    crate::fluids::pipes::solid_face(
        host,
        level,
        [segment[0], segment[1] + 1, segment[2]],
        mod_api::Direction::Down,
    )
}

/// Whether the press over `segment` takes `stack` (`onItemReceived`: turning, a recipe).
fn press_takes(
    host: &dyn Host,
    book: &Book,
    level: LevelRef,
    segment: [i32; 3],
    stack: &ItemStack,
) -> bool {
    let press = [segment[0], segment[1] + 2, segment[2]];
    let speed = crate::kinetics::world::block_data(host, level, press).map_or(0.0, |d| {
        crate::kinetics::world::get_f32(&d, crate::kinetics::world::SPEED)
    });
    speed != 0.0
        && crate::processing::press::pressing_for(host, book, stack)
            .is_some()
}

enum Ending {
    Eject,
    Insert,
    Blocked,
}

impl Ending {
    fn margin(&self) -> f32 {
        match self {
            Ending::Eject => 0.0,
            Ending::Insert => 0.25,
            Ending::Blocked => 0.45,
        }
    }
}

/// `BeltInventory.tick` for the belt whose start part at `pos` keeps `nbt`; true when it changed.
pub fn tick(
    host: &mut dyn ServerHost,
    book: &Book,
    level: LevelRef,
    pos: [i32; 3],
    speed: f32,
    nbt: &mut Compound,
) -> bool {
    let Some((line, _)) = line_of(&*host, level, pos) else {
        return false;
    };
    if !line.slope.carries() {
        return false;
    }
    let (facing, len) = (line.facing, line.len);
    let horizontal = line.slope == Slope::Horizontal;
    let mut items = read_items(&*host, nbt);
    let before = items.clone();
    for t in items.iter_mut() {
        t.prev = t.pos;
    }
    // Items held by something outside the belt this tick (`lockedExternally`: an arm reaching
    // for them), by position.
    let external: Vec<f32> = take_external_locks(level.dimension_id(), &line)
        .into_iter()
        .filter_map(|s| {
            items
                .iter()
                .find(|t| (t.pos - (s as f32 + 0.5)).abs() < 0.51)
                .map(|t| t.pos)
        })
        .collect();
    let landed = take_landed(host, level, &line, speed, &mut items);
    let v = chain_speed(facing, speed);
    if v != 0.0 {
        let positive = v > 0.0;
        // Front first.
        items.sort_by(|a, b| {
            let o = a
                .pos
                .partial_cmp(&b.pos)
                .unwrap_or(std::cmp::Ordering::Equal);
            if positive { o.reverse() } else { o }
        });
        let spacing = 1.0f32;
        let mut ending: Option<Ending> = None;
        let mut out: Vec<Transported> = Vec::new();
        let mut front: Option<f32> = None;
        let next_pos = line.segment(if positive { len } else { -1 });
        for mut t in std::mem::take(&mut items) {
            if external.contains(&t.pos) {
                front = Some(t.pos);
                out.push(t);
                continue;
            }
            let mut movement = v;
            let mut no_movement = false;
            if let Some(f) = front {
                let diff = f - t.pos;
                if diff.abs() <= spacing {
                    no_movement = true;
                }
                movement = if positive {
                    movement.min(diff - spacing)
                } else {
                    movement.max(diff + spacing)
                };
            }
            let mut to_end = if positive { len as f32 - t.pos } else { -t.pos };
            if to_end.abs() < movement.abs() + 1.0 {
                let e = ending.get_or_insert_with(|| {
                    resolve_ending(&*host, level, next_pos, facing, positive)
                });
                to_end += if positive { -e.margin() } else { e.margin() };
            }
            let limited = if positive {
                movement.min(to_end)
            } else {
                movement.max(to_end)
            };
            let next = t.pos + limited;
            // `handleBeltProcessingAndCheckIfRemoved`.
            let segment = t.pos as i32;
            if t.locked {
                let seg_pos = line.segment(segment);
                if holds(&*host, book, level, seg_pos, &t.stack) {
                    front = Some(t.pos);
                    out.push(t);
                    continue;
                }
                t.locked = false;
            } else if horizontal && !no_movement && (t.pos > 0.5 || positive) {
                let first = (t.pos + if positive { 0.5 } else { -0.5 }) as i32;
                let step = if positive { 1 } else { -1 };
                let mut s = first;
                let mut held = false;
                while if positive {
                    s as f32 + 0.5 <= next
                } else {
                    s as f32 + 0.5 >= next
                } {
                    let seg_pos = line.segment(s);
                    if s >= 0
                        && s < len
                        && !blocked(&*host, level, seg_pos)
                        && takes(&*host, book, level, seg_pos, &t.stack)
                    {
                        t.pos = s as f32 + 0.5 + if positive { 1.0 / 512.0 } else { -1.0 / 512.0 };
                        t.locked = true;
                        held = true;
                        break;
                    }
                    s += step;
                }
                if held {
                    front = Some(t.pos);
                    out.push(t);
                    continue;
                }
            }
            // `BeltFunnelInteractionHandler.checkForFunnels`.
            let moving = self::movement(facing, speed);
            match crate::logistics::funnel::belt_funnels(
                host, level, &line, positive, moving, &mut t, next,
            ) {
                crate::logistics::funnel::OnBelt::Gone => continue,
                crate::logistics::funnel::OnBelt::Stop => {
                    front = Some(t.pos);
                    out.push(t);
                    continue;
                }
                crate::logistics::funnel::OnBelt::Pass => {}
            }
            if no_movement {
                front = Some(t.pos);
                out.push(t);
                continue;
            }
            // `BeltTunnelInteractionHandler.flapTunnelsAndCheckIfStuck`.
            match crate::logistics::tunnel::check(
                host, book, level, &line, positive, moving, &mut t, next,
            ) {
                crate::logistics::tunnel::Through::Stuck => {
                    front = Some(t.pos);
                    out.push(t);
                    continue;
                }
                crate::logistics::tunnel::Through::Taken => continue,
                crate::logistics::tunnel::Through::Pass => {}
            }
            t.pos += limited;
            let to_middle = t.target_side() - t.side;
            t.side += (to_middle * limited.abs() * 6.0).clamp(-to_middle.abs(), to_middle.abs());
            if limited == movement {
                front = Some(t.pos);
                out.push(t);
                continue;
            }
            match ending {
                Some(Ending::Insert) => {
                    match insert_next(
                        host,
                        book,
                        level,
                        next_pos,
                        facing,
                        positive,
                        t.stack.clone(),
                    ) {
                        None => continue,
                        Some(rest) if rest.count() != t.stack.count() => t.stack = rest,
                        Some(_) => {}
                    }
                }
                Some(Ending::Eject) => {
                    eject(host, level, &line, positive, speed, &t);
                    continue;
                }
                _ => {}
            }
            front = Some(t.pos);
            out.push(t);
        }
        items = out;
    }
    let changed = items != before || landed;
    if changed || nbt.get(&INVENTORY.into()).is_none() {
        nbt.insert(INVENTORY.into(), items_tag(&*host, &items));
    }
    changed
}

fn resolve_ending(
    host: &dyn Host,
    level: LevelRef,
    next: [i32; 3],
    facing: Dir,
    positive: bool,
) -> Ending {
    let id = id_at(host, level, next).unwrap_or_default();
    if matches!(
        id.as_str(),
        "create:depot" | "create:belt" | "create:item_drain" | "create:weighted_ejector"
    ) {
        return Ending::Insert;
    }
    let moving = if positive { facing } else { facing.opposite() };
    let face =
        crate::fluids::parse_dir(moving.opposite().name()).unwrap_or(mod_api::Direction::North);
    if crate::fluids::pipes::solid_face(host, level, next, face) {
        return Ending::Blocked;
    }
    Ending::Eject
}

/// `DirectBeltInputBehaviour.handleInsertion` of what is past the belt's end: what is left.
fn insert_next(
    host: &mut dyn ServerHost,
    book: &Book,
    level: LevelRef,
    next: [i32; 3],
    facing: Dir,
    positive: bool,
    stack: ItemStack,
) -> Option<ItemStack> {
    let moving = if positive { facing } else { facing.opposite() };
    match id_at(&*host, level, next).as_deref() {
        Some("create:depot") => {
            let mut slots = depot::read_slots(&*host, level, next, depot::SLOTS)?;
            if slots[depot::HELD].is_some() {
                return Some(stack);
            }
            slots[depot::HELD] = Some(stack);
            depot::write_slots(host, level, next, &slots);
            // `DepotBehaviour.insert` from the side: the slide.
            crate::fx::play_at_block(host, level, crate::fx::sounds::DEPOT_SLIDE, next, 1.0, 1.0);
            None
        }
        Some("create:item_drain") => {
            let entity = host.block_entity(level, next)?;
            let mut data = entity.data(&*host)?;
            let side = crate::fluids::parse_dir(moving.name()).unwrap_or(mod_api::Direction::North);
            let rest = crate::fluids::drain::insert(&*host, book, &mut data, stack.clone(), side);
            if rest.as_ref().is_some_and(|r| r.count() == stack.count()) {
                return rest;
            }
            let _ = entity.merge_data(host, data);
            rest
        }
        Some("create:belt") => insert_from_side(host, level, next, moving, stack, 1.0, false),
        // `EjectorBlockEntity`'s depot: merging, only while charged.
        Some(crate::logistics::more::ejector::ID) => {
            crate::logistics::more::ejector::insert(host, level, next, stack, moving, false)
        }
        _ => Some(stack),
    }
}

/// Whether the block at `pos` takes items handed to it (`DirectBeltInputBehaviour`): a depot,
/// a belt or an item drain.
pub fn accepts(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    matches!(
        id_at(host, level, pos).as_deref(),
        Some("create:depot" | "create:belt" | "create:item_drain" | "create:weighted_ejector")
    )
}

/// Hands `stack`, moving along `movement`, to the depot, belt or drain at `pos`: what is left.
pub fn insert_into(
    host: &mut dyn ServerHost,
    book: &Book,
    level: LevelRef,
    pos: [i32; 3],
    movement: [i32; 3],
    stack: ItemStack,
) -> Option<ItemStack> {
    let moving = Dir::ALL
        .into_iter()
        .find(|d| d.normal() == movement)
        .unwrap_or(Dir::North);
    insert_next(host, book, level, pos, moving, true, stack)
}

/// `BeltInventory.eject`: off the end at the belt's speed (at least 1/8 a tick) and 1/8 up.
fn eject(
    host: &mut dyn ServerHost,
    level: LevelRef,
    line: &Line,
    positive: bool,
    speed: f32,
    t: &Transported,
) {
    let p = line.point(t.pos);
    let n = line.chain_direction(positive);
    let out = (speed.abs() / 480.0).max(1.0 / 8.0) as f64;
    let motion = [n[0] * out, n[1] * out + 1.0 / 8.0, n[2] * out];
    let len = (motion[0].powi(2) + motion[1].powi(2) + motion[2].powi(2)).sqrt();
    let at = [
        p[0] + motion[0] / len * 0.001,
        p[1] + 6.0 / 16.0 + motion[1] / len * 0.001,
        p[2] + motion[2] / len * 0.001,
    ];
    if let Ok(Some(e)) = level.spawn_item(host, at[0], at[1], at[2], t.stack.clone(), 10) {
        let _ = e.set_velocity(host, motion);
    }
}

/// `BeltBlock.updateEntityAfterFallOn` / `entityInside`: items that land on a part of the belt
/// (in it or on top of it) go into its inventory at that part (`ItemHandlerBeltSegment`), when
/// there is room (no item within a block of the spot).
fn take_landed(
    host: &mut dyn ServerHost,
    level: LevelRef,
    line: &Line,
    speed: f32,
    items: &mut Vec<Transported>,
) -> bool {
    let a = line.segment(0);
    let b = line.segment(line.len - 1);
    let lo = [
        a[0].min(b[0]) as f64,
        a[1].min(b[1]) as f64,
        a[2].min(b[2]) as f64,
    ];
    let hi = [
        a[0].max(b[0]) as f64 + 1.0,
        a[1].max(b[1]) as f64 + 2.0,
        a[2].max(b[2]) as f64 + 1.0,
    ];
    let Some(entities) = level.entities_in(&*host, lo, hi) else {
        return false;
    };
    let mut any = false;
    for entity in entities {
        let Some(item) = host.item_entity(entity) else {
            continue;
        };
        if entity.on_ground(&*host) != Some(true) {
            continue;
        }
        let (Some(at), Some(stack)) = (entity.position(&*host), item.stack(&*host)) else {
            continue;
        };
        if entity.velocity(&*host).is_some_and(|v| v[1] > 0.0) {
            continue;
        }
        let block = [
            at[0].floor() as i32,
            at[1].floor() as i32,
            at[2].floor() as i32,
        ];
        let below = [block[0], block[1] - 1, block[2]];
        let Some(index) = (0..line.len)
            .find(|i| line.segment(*i) == block)
            .or_else(|| (0..line.len).find(|i| line.segment(*i) == below))
        else {
            continue;
        };
        let positive = chain_speed(line.facing, speed) > 0.0;
        let pos = index as f32 + 0.5 + if positive { -1.0 } else { 1.0 } / 16.0;
        if !can_insert_at(
            items,
            line,
            positive,
            index,
            Dir::Up,
            movement(line.facing, speed),
        ) {
            continue;
        }
        let n = line.facing.normal();
        let centre = line.segment(index);
        let across = if n[0] != 0 {
            at[2] - (centre[2] as f64 + 0.5)
        } else {
            at[0] - (centre[0] as f64 + 0.5)
        } as f32;
        let _ = across;
        let seed = (at[0] * 31.0 + at[2] * 17.0) as i64;
        let mut t = Transported::new(stack, pos, seed.rem_euclid(360) as i32);
        t.inserted_at = index;
        items.push(t);
        let _ = entity.discard(host);
        any = true;
    }
    any
}

/// `BeltInventory.canInsertAtFromSide`: no item put in at that part from that side is still
/// within a block of where it went in.
pub fn can_insert_at(
    items: &[Transported],
    _line: &Line,
    positive: bool,
    segment: i32,
    side: Dir,
    movement: Dir,
) -> bool {
    if movement == side.opposite() {
        return false;
    }
    let mut at = segment as f32;
    if movement != side {
        at += 0.5;
    } else if !positive {
        at += 1.0;
    }
    !items.iter().any(|t| {
        t.inserted_at == segment
            && t.inserted_from == side
            && if positive {
                t.pos <= at + 1.0
            } else {
                t.pos >= at - 1.0
            }
    })
}

/// `BeltBlockEntity.tryInsertingFromSide`: `stack`, moving `side`-wards, onto the belt part at
/// `pos`; what is left. `prev` is where it was on the belt it came from (0 if none).
pub fn insert_from_side(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    side: Dir,
    stack: ItemStack,
    prev: f32,
    simulate: bool,
) -> Option<ItemStack> {
    let Some((line, index)) = line_of(&*host, level, pos) else {
        return Some(stack);
    };
    if !line.slope.carries() {
        return Some(stack);
    }
    let Some(entity) = host.block_entity(level, line.start) else {
        return Some(stack);
    };
    let Some(mut data) = entity.data(&*host) else {
        return Some(stack);
    };
    let speed = crate::kinetics::world::get_f32(&data, crate::kinetics::world::SPEED);
    let mut items = read_items(&*host, &data);
    let moving = movement(line.facing, speed);
    let v = chain_speed(line.facing, speed);
    let positive = v > 0.0;
    // `isOccupied`.
    if speed == 0.0 || !can_insert_at(&items, &line, positive, index, side, moving) {
        return Some(stack);
    }
    if simulate {
        return None;
    }
    let angle = {
        let p = line.segment(index);
        ((p[0] * 31 + p[2] * 17 + items.len() as i32 * 7).rem_euclid(360)) as i32
    };
    let mut t = Transported::new(stack, index as f32 + 0.5 - v.signum() / 16.0, angle);
    if side.axis() != Axis::Y {
        if moving != side {
            let mut off = if side.positive() { 0.675 } else { -0.675 };
            if side.axis() == Axis::X {
                off = -off;
            }
            t.side = off;
        } else {
            let behind = add(pos, moving.opposite(), 1);
            let extra =
                if prev != 0.0 && id_at(&*host, level, behind).as_deref() == Some("create:belt") {
                    0.26
                } else {
                    0.0
                };
            t.pos = if v > 0.0 {
                index as f32 - extra
            } else {
                index as f32 + 1.0 + extra
            };
        }
    }
    t.prev = t.pos;
    t.inserted_at = index;
    t.inserted_from = side;
    items.push(t);
    data.insert(INVENTORY.into(), items_tag(&*host, &items));
    let _ = entity.merge_data(host, data);
    None
}

/// The press over the belt part `segment` presses the item held under it
/// (`BeltPressingCallbacks.whenItemHeld` at half its cycle): one of the stack, its results lying
/// where it lay, held, the rest held too.
pub fn press_held(
    host: &mut dyn ServerHost,
    book: &Book,
    level: LevelRef,
    segment: [i32; 3],
    rng: &mut items::Rng,
) -> bool {
    let Some((start, facing, index)) = controller_of(&*host, level, segment) else {
        return false;
    };
    let Some(entity) = host.block_entity(level, start) else {
        return false;
    };
    let Some(mut data) = entity.data(&*host) else {
        return false;
    };
    // The results go on ahead of what is left of the stack.
    let ahead = chain_speed(
        facing,
        crate::kinetics::world::get_f32(&data, crate::kinetics::world::SPEED),
    )
    .signum()
        / 1024.0;
    let mut list = read_items(&*host, &data);
    let Some(i) = list.iter().position(|t| t.locked && t.pos as i32 == index) else {
        return false;
    };
    let t = list[i].clone();
    let Some(recipe) =
        crate::processing::press::pressing_for(&*host, book, &t.stack)
    else {
        return false;
    };
    let results: Vec<ItemStack> = items::roll(&recipe.results, rng)
        .into_iter()
        .filter_map(|(id, n)| items::stack_of(&*host, &id, n))
        .collect();
    list.remove(i);
    if t.stack.count() > 1 {
        let mut left = t.clone();
        let _ = left.stack.set_count(t.stack.count() - 1);
        list.push(left);
    }
    for r in results {
        list.push(Transported {
            stack: r,
            pos: t.pos + ahead,
            prev: t.prev + ahead,
            processing: 0,
            processed_by: String::new(),
            ..t.clone()
        });
    }
    data.insert(INVENTORY.into(), items_tag(&*host, &list));
    entity.merge_data(host, data).is_ok()
}

/// Whether the belt part `segment` holds a pressable item still under its press.
pub fn held_under(host: &dyn Host, book: &Book, level: LevelRef, segment: [i32; 3]) -> bool {
    let Some((start, _, index)) = controller_of(host, level, segment) else {
        return false;
    };
    let data = crate::kinetics::world::block_data(host, level, start).unwrap_or_default();
    read_items(host, &data).iter().any(|t| {
        t.locked
            && t.pos as i32 == index
            && crate::processing::press::pressing_for(host, book, &t.stack)
                .is_some()
    })
}

/// The items on a belt as the start part's client copy has them, for drawing: where each lies
/// between its last two positions, and how far across.
pub fn drawn(host: &dyn Host, nbt: &Compound) -> Vec<Transported> {
    read_items(host, nbt)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_belt_runs_across_its_shafts() {
        let (facing, parts) = plan([0, 64, 0], Axis::X, [0, 64, 3], Axis::X).unwrap();
        assert_eq!(facing, Dir::South);
        let kinds: Vec<_> = parts.iter().map(|(_, s, p)| (*s, *p)).collect();
        assert_eq!(
            kinds,
            vec![
                (Slope::Horizontal, "start"),
                (Slope::Horizontal, "middle"),
                (Slope::Horizontal, "middle"),
                (Slope::Horizontal, "end")
            ]
        );
        assert!(
            plan([0, 64, 0], Axis::X, [2, 64, 0], Axis::X).is_none(),
            "along the axis"
        );
        assert!(
            plan([0, 64, 0], Axis::X, [0, 65, 3], Axis::X).is_none(),
            "neither level nor diagonal"
        );
        assert!(
            plan([0, 64, 0], Axis::Z, [0, 64, 30], Axis::Z).is_none(),
            "the wrong axis"
        );
    }

    #[test]
    fn diagonal_and_vertical_belts_follow_create() {
        let (facing, parts) = plan([0, 64, 0], Axis::Z, [3, 61, 0], Axis::Z).unwrap();
        assert_eq!(facing, Dir::East);
        assert_eq!(parts[1].0, [1, 63, 0]);
        assert!(parts.iter().all(|p| p.1 == Slope::Downward));
        // Straight up on an x shaft: facing south (positive), stepping up.
        let (facing, parts) = plan([0, 64, 0], Axis::X, [0, 67, 0], Axis::X).unwrap();
        assert_eq!(facing, Dir::South);
        assert_eq!(parts.len(), 4);
        assert_eq!(step(facing, Slope::Vertical), [0, 1, 0]);
        // Downward: facing north.
        let (facing, _) = plan([0, 64, 0], Axis::X, [0, 61, 0], Axis::X).unwrap();
        assert_eq!(facing, Dir::North);
        // Vertical shafts make a sideways belt.
        let (_, parts) = plan([0, 64, 0], Axis::Y, [3, 64, 0], Axis::Y).unwrap();
        assert!(parts.iter().all(|p| p.1 == Slope::Sideways));
    }

    #[test]
    fn positions_on_a_slope_stay_level_past_the_ends() {
        let line = Line {
            start: [0, 0, 0],
            facing: Dir::East,
            slope: Slope::Upward,
            len: 4,
        };
        assert_eq!(line.segment(-1), [-1, 0, 0]);
        assert_eq!(line.segment(2), [2, 2, 0]);
        assert_eq!(line.segment(4), [4, 3, 0]);
        // `getVectorForOffset`: flat for the first half block, then up one per block.
        assert_eq!(line.point(0.25)[1], 0.5);
        assert_eq!(line.point(2.5)[1], 2.5);
        assert_eq!(line.point(4.0)[1], 3.5);
    }

    #[test]
    fn items_move_by_the_speed_sign_flipped_on_x() {
        assert_eq!(movement(Dir::South, 32.0), Dir::South);
        assert_eq!(movement(Dir::South, -32.0), Dir::North);
        assert_eq!(movement(Dir::East, 32.0), Dir::West);
    }
}

/// Belt parts whose first item is held this tick (`TransportedItemStack.lockedExternally`), by
/// dimension.
static EXTERNAL_LOCKS: std::sync::LazyLock<Mutex<Vec<(String, [i32; 3])>>> =
    std::sync::LazyLock::new(Default::default);

/// Holds the first item on the belt part at `pos` for the belt's next tick
/// (`BeltPoint.keepAlive`).
pub fn lock_externally(dimension: &str, pos: [i32; 3]) {
    let mut locks = EXTERNAL_LOCKS.lock().unwrap();
    if !locks.iter().any(|(d, p)| d == dimension && *p == pos) {
        locks.push((dimension.to_owned(), pos));
    }
}

fn take_external_locks(dimension: &str, line: &Line) -> Vec<i32> {
    let mut locks = EXTERNAL_LOCKS.lock().unwrap();
    let mut out = Vec::new();
    locks.retain(|(d, p)| {
        if d != dimension {
            return true;
        }
        match (0..line.len).find(|&i| line.segment(i) == *p) {
            Some(i) => {
                out.push(i);
                false
            }
            None => true,
        }
    });
    out
}

/// `ItemHandlerBeltSegment`: the stack lying on the belt part at `pos` (`getStackAtOffset`).
pub fn segment_stack(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<ItemStack> {
    let (line, index) = line_of(host, level, pos)?;
    let data = host.block_entity(level, line.start)?.data(host)?;
    let items = read_items(host, &data);
    at_offset(&items, index).map(|i| items[i].stack.clone())
}

fn at_offset(items: &[Transported], offset: i32) -> Option<usize> {
    let (min, max) = (offset as f32, offset as f32 + 1.0);
    items.iter().position(|t| t.pos <= max && t.pos > min)
}

/// `ItemHandlerBeltSegment.extractItem`: up to `amount` of the stack on the belt part at `pos`.
pub fn segment_extract(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    amount: u32,
    simulate: bool,
) -> Option<ItemStack> {
    let (line, index) = line_of(&*host, level, pos)?;
    let entity = host.block_entity(level, line.start)?;
    let mut data = entity.data(&*host)?;
    let mut items = read_items(&*host, &data);
    let i = at_offset(&items, index)?;
    let n = amount.min(items[i].stack.count());
    if n == 0 {
        return None;
    }
    let mut out = items[i].stack.clone();
    let _ = out.set_count(n);
    if !simulate {
        let left = items[i].stack.count() - n;
        if left == 0 {
            items.remove(i);
        } else {
            let _ = items[i].stack.set_count(left);
        }
        data.insert(INVENTORY.into(), items_tag(&*host, &items));
        let _ = entity.merge_data(host, data);
    }
    Some(out)
}

/// `TransportedItemStackHandlerBehaviour.handleCenteredProcessingOnAllItems` with `removeItem`
/// (`BeltInventory.applyToEachWithin` at the part's centre): the first stack lying within
/// `max_distance` of the middle of the belt part at `pos` that `accepts` takes, taken off the belt.
pub fn take_centered(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    max_distance: f32,
    accepts: impl Fn(&dyn Host, &ItemStack) -> bool,
) -> Option<ItemStack> {
    let (line, index) = line_of(&*host, level, pos)?;
    if !line.slope.carries() {
        return None;
    }
    let entity = host.block_entity(level, line.start)?;
    let mut data = entity.data(&*host)?;
    let mut items = read_items(&*host, &data);
    let centre = index as f32 + 0.5;
    let i = items
        .iter()
        .position(|t| (centre - t.pos).abs() < max_distance && accepts(&*host, &t.stack))?;
    let t = items.remove(i);
    data.insert(INVENTORY.into(), items_tag(&*host, &items));
    entity.merge_data(host, data).ok()?;
    Some(t.stack)
}
