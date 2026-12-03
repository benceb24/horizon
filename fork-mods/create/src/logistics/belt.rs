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

/// The belt laid from `a` to `b`: each position, its facing and part; None when they don't line up.
pub fn plan(
    a: [i32; 3],
    a_axis: Axis,
    b: [i32; 3],
    b_axis: Axis,
) -> Option<Vec<([i32; 3], Dir, &'static str)>> {
    if a_axis != b_axis || a_axis == Axis::Y || a[1] != b[1] || a == b {
        return None;
    }
    // The belt runs across the shafts' axis.
    let run = if a_axis == Axis::X { Axis::Z } else { Axis::X };
    if a_axis.choose(a) != a_axis.choose(b) {
        return None;
    }
    let delta = run.choose(b) - run.choose(a);
    let length = delta.abs() + 1;
    if length > MAX_LENGTH {
        return None;
    }
    let facing = Dir::of(run, delta > 0);
    let step = facing.normal();
    Some(
        (0..length)
            .map(|i| {
                let p = [a[0] + step[0] * i, a[1], a[2] + step[2] * i];
                let part = if i == 0 {
                    "start"
                } else if i == length - 1 {
                    "end"
                } else {
                    "middle"
                };
                (p, facing, part)
            })
            .collect(),
    )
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
    let Some(parts) = plan(from, from_axis, click.pos, axis) else {
        return Some(InteractionResult::Fail);
    };
    // Every block between the shafts must be free.
    for (p, _, part) in &parts {
        if *part == "middle" {
            let free = level
                .block(&*host, *p)
                .is_some_and(|b| b.id(&*host) == "minecraft:air");
            if !free {
                return Some(InteractionResult::Fail);
            }
        }
    }
    for (p, facing, part) in parts {
        let text = format!(
            "create:belt[facing={},part={},slope=horizontal,casing=false,waterlogged=false]",
            facing.name(),
            part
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
    let _ = host.transaction(|host, tx| Ok::<_, ()>(place.extract(host, tx, &resource, 1)));
    Some(InteractionResult::Success)
}

/// Create's NBT keys for the belt's inventory (`BeltInventory.write`), kept by the start part.
pub const INVENTORY: &str = "Inventory";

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

/// The belt's length from its start part at `pos`.
pub fn length(host: &dyn Host, level: LevelRef, pos: [i32; 3], facing: Dir) -> i32 {
    let mut length = 1;
    while length < MAX_LENGTH
        && id_at(host, level, add(pos, facing, length)).as_deref() == Some("create:belt")
    {
        length += 1;
    }
    length
}

/// The start part, facing and index of the belt part at `pos` (`getControllerBE`).
pub fn controller_of(
    host: &dyn Host,
    level: LevelRef,
    pos: [i32; 3],
) -> Option<([i32; 3], Dir, i32)> {
    if id_at(host, level, pos).as_deref() != Some("create:belt") {
        return None;
    }
    let facing = level
        .block_property(host, pos, "facing")
        .and_then(|f| Dir::parse(&f))?;
    for i in 0..MAX_LENGTH {
        let p = add(pos, facing.opposite(), i);
        if id_at(host, level, p).as_deref() != Some("create:belt") {
            return None;
        }
        if level.block_property(host, p, "part").as_deref() == Some("start") {
            return Some((p, facing, i));
        }
    }
    None
}

/// `BeltHelper.getVectorForOffset`: the world point `offset` along the belt from `start`.
pub fn point(start: [i32; 3], facing: Dir, offset: f32) -> [f64; 3] {
    let n = facing.normal();
    [
        start[0] as f64 + 0.5 + n[0] as f64 * (offset as f64 - 0.5),
        start[1] as f64 + 0.5,
        start[2] as f64 + 0.5 + n[2] as f64 * (offset as f64 - 0.5),
    ]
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
fn processor_above(host: &dyn Host, level: LevelRef, segment: [i32; 3]) -> Option<String> {
    let above = [segment[0], segment[1] + 2, segment[2]];
    id_at(host, level, above).filter(|id| matches!(id.as_str(), "create:mechanical_press"))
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
        && crate::processing::press::pressing_for(host, book, &items::item_id(host, stack))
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
    facing: Dir,
    speed: f32,
    nbt: &mut Compound,
) -> bool {
    let len = length(&*host, level, pos, facing);
    let mut items = read_items(&*host, nbt);
    let before = items.clone();
    for t in items.iter_mut() {
        t.prev = t.pos;
    }
    let landed = take_landed(host, level, pos, facing, len, &mut items);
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
        let next_pos = add(pos, facing, if positive { len } else { -1 });
        for mut t in std::mem::take(&mut items) {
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
                let seg_pos = add(pos, facing, segment);
                let running = crate::kinetics::world::block_data(
                    &*host,
                    level,
                    [seg_pos[0], seg_pos[1] + 2, seg_pos[2]],
                )
                .is_some_and(|d| {
                    crate::kinetics::world::get_bool(&d, crate::processing::press::RUNNING)
                });
                let pressable = press_takes(&*host, book, level, seg_pos, &t.stack);
                if processor_above(&*host, level, seg_pos).is_some() && (running || pressable) {
                    front = Some(t.pos);
                    out.push(t);
                    continue;
                }
                t.locked = false;
            } else if !no_movement && (t.pos > 0.5 || positive) {
                let first = (t.pos + if positive { 0.5 } else { -0.5 }) as i32;
                let step = if positive { 1 } else { -1 };
                let mut s = first;
                let mut held = false;
                while if positive {
                    s as f32 + 0.5 <= next
                } else {
                    s as f32 + 0.5 >= next
                } {
                    let seg_pos = add(pos, facing, s);
                    if s >= 0
                        && s < len
                        && processor_above(&*host, level, seg_pos).is_some()
                        && !blocked(&*host, level, seg_pos)
                        && press_takes(&*host, book, level, seg_pos, &t.stack)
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
            if no_movement {
                front = Some(t.pos);
                out.push(t);
                continue;
            }
            t.pos += limited;
            t.side +=
                (-t.side).clamp(-(t.side.abs()), t.side.abs()) * (limited.abs() * 6.0).min(1.0);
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
                    eject(host, level, pos, facing, positive, speed, &t);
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
        "create:depot" | "create:belt" | "create:item_drain"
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
        Some("create:belt") => {
            let (start, f, index) = controller_of(&*host, level, next)?;
            let entity = host.block_entity(level, start)?;
            let mut data = entity.data(&*host)?;
            let mut items = read_items(&*host, &data);
            // Entering from the side or an end: at that end of the segment.
            let along = if f == moving {
                0.0
            } else if f == moving.opposite() {
                1.0
            } else {
                0.5
            };
            let at = index as f32 + along;
            if items.iter().any(|t| (t.pos - at).abs() < 1.0) {
                return Some(stack);
            }
            items.push(Transported {
                stack,
                pos: at,
                prev: at,
                side: 0.0,
                angle: 0,
                locked: false,
                processing: 0,
                processed_by: String::new(),
            });
            data.insert(INVENTORY.into(), items_tag(&*host, &items));
            let _ = entity.merge_data(host, data);
            None
        }
        _ => Some(stack),
    }
}

/// Whether the block at `pos` takes items handed to it (`DirectBeltInputBehaviour`): a depot,
/// a belt or an item drain.
pub fn accepts(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    matches!(
        id_at(host, level, pos).as_deref(),
        Some("create:depot" | "create:belt" | "create:item_drain")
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
    start: [i32; 3],
    facing: Dir,
    positive: bool,
    speed: f32,
    t: &Transported,
) {
    let p = point(start, facing, t.pos);
    let moving = if positive { facing } else { facing.opposite() };
    let n = moving.normal();
    let out = (speed.abs() / 480.0).max(1.0 / 8.0) as f64;
    let motion = [n[0] as f64 * out, 1.0 / 8.0, n[2] as f64 * out];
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

/// `BeltBlock.updateEntityAfterFallOn`: items that land on the belt go into its inventory where
/// they lie, when there is room (no item within a block of them).
fn take_landed(
    host: &mut dyn ServerHost,
    level: LevelRef,
    start: [i32; 3],
    facing: Dir,
    len: i32,
    items: &mut Vec<Transported>,
) -> bool {
    let far = add(start, facing, len - 1);
    let lo = [
        start[0].min(far[0]) as f64,
        start[1] as f64 + 0.5,
        start[2].min(far[2]) as f64,
    ];
    let hi = [
        start[0].max(far[0]) as f64 + 1.0,
        start[1] as f64 + 1.5,
        start[2].max(far[2]) as f64 + 1.0,
    ];
    let Some(entities) = level.entities_in(&*host, lo, hi) else {
        return false;
    };
    let n = facing.normal();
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
        let c = point(start, facing, 0.0);
        let along = ((at[0] - c[0]) * n[0] as f64 + (at[2] - c[2]) * n[2] as f64) as f32;
        let pos = along.clamp(0.0, len as f32);
        let across = if n[0] != 0 {
            at[2] - (start[2] as f64 + 0.5)
        } else {
            at[0] - (start[0] as f64 + 0.5)
        } as f32;
        if items.iter().any(|t| (t.pos - pos).abs() < 1.0) {
            continue;
        }
        let seed = (at[0] * 31.0 + at[2] * 17.0) as i64;
        items.push(Transported {
            stack,
            pos,
            prev: pos,
            side: across.clamp(-0.4, 0.4),
            angle: seed.rem_euclid(360) as i32,
            locked: false,
            processing: 0,
            processed_by: String::new(),
        });
        let _ = entity.discard(host);
        any = true;
    }
    any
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
        crate::processing::press::pressing_for(&*host, book, &items::item_id(&*host, &t.stack))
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
            && crate::processing::press::pressing_for(host, book, &items::item_id(host, &t.stack))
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
        let parts = plan([0, 64, 0], Axis::X, [0, 64, 3], Axis::X).unwrap();
        let kinds: Vec<_> = parts.iter().map(|(_, f, p)| (*f, *p)).collect();
        assert_eq!(
            kinds,
            vec![
                (Dir::South, "start"),
                (Dir::South, "middle"),
                (Dir::South, "middle"),
                (Dir::South, "end")
            ]
        );
        assert!(
            plan([0, 64, 0], Axis::X, [2, 64, 0], Axis::X).is_none(),
            "along the axis"
        );
        assert!(
            plan([0, 64, 0], Axis::X, [0, 65, 3], Axis::X).is_none(),
            "another height"
        );
        assert!(
            plan([0, 64, 0], Axis::Z, [0, 64, 30], Axis::Z).is_none(),
            "the wrong axis"
        );
    }

    #[test]
    fn items_move_by_the_speed_sign_flipped_on_x() {
        assert_eq!(movement(Dir::South, 32.0), Dir::South);
        assert_eq!(movement(Dir::South, -32.0), Dir::North);
        assert_eq!(movement(Dir::East, 32.0), Dir::West);
    }
}
