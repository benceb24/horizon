//! The smart observer (`content_observer`: `SmartObserverBlock`, `SmartObserverBlockEntity`).
//! Package R2 of the Create-95 plan owns this file.
//!
//! The observer looks at the block its `target` points to (`DirectedDirectionalBlock`: the
//! facing on a wall, up on the ceiling, down on the floor) and gives 15 out of every side but
//! that one while it sees something its filter (one slot, `FilteredDetectorFilterSlot(false)`)
//! lets through:
//! - a block the filter names (3 ticks);
//! - an item near the middle of a belt part (6 ticks, not while already at 6);
//! - a pipe's complete inbound flow of a fluid the filter takes;
//! - any matching stack in an inventory, or fluid in a tank (6 ticks, held while it stays).
//!
//! A funnel beside it moving a matching item pulses it for 4 ticks ([`funnel_transfer`]).
//!
//! The block entity keeps `TurnOff` (Create's key) and the filter (`Filter`). Turning the block
//! on or off and telling its neighbours is queued and done in the level tick, which has the
//! server (a block entity's own tick has its data checked out).

use std::sync::Mutex;

use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockEntityTicksEvent, BlockEntityUpdateTagEvent, BlockKey,
    BlockPart, BlockState, BlockUpdateFlags, Compound, Direction, Host, ItemStack, LevelHost, LevelRef,
    NeighbourUpdate, Registrar, RegistrationContext, ServerHost, Tag, FLUIDS, ITEMS,
};

use crate::features::{Feature, ValueBoxes};
use crate::kinetics::geometry::{Axis, Dir};
use crate::kinetics::world as kw;
use crate::logistics::{filter, value_box};
use crate::redstone::link::slots;
use crate::redstone::state;

pub const TURN_OFF: &str = "TurnOff";
const DEFAULT_DELAY: i32 = 6;

/// (dimension, position): observers to turn on this tick.
static ACTIVATE: Mutex<Vec<(String, [i32; 3])>> = Mutex::new(Vec::new());
/// (dimension, position, game time): observers whose `TurnOff` ran out, turned off at that time
/// (Create's `scheduleTick(pos, block, 1)`).
static TURN_OFFS: Mutex<Vec<(String, [i32; 3], i64)>> = Mutex::new(Vec::new());
/// Funnel transfers seen this tick: (dimension, funnel position, the stack moved).
static FUNNEL: Mutex<Vec<(String, [i32; 3], Compound)>> = Mutex::new(Vec::new());

pub(crate) fn offset(p: [i32; 3], d: Dir) -> [i32; 3] {
    let n = d.normal();
    [p[0] + n[0], p[1] + n[1], p[2] + n[2]]
}

pub(crate) fn api(d: Dir) -> Direction {
    match d {
        Dir::Down => Direction::Down,
        Dir::Up => Direction::Up,
        Dir::North => Direction::North,
        Dir::South => Direction::South,
        Dir::West => Direction::West,
        Dir::East => Direction::East,
    }
}

pub(crate) fn face_dir(d: Direction) -> Dir {
    Dir::from_offset(crate::fluids::dir_vec(d)).unwrap_or(Dir::Up)
}

// --- Shared by the observer and the threshold switch (`DirectedDirectionalBlock`). ---

/// `DirectedDirectionalBlock.getTargetDirection` from the `target` and `facing` values.
pub(crate) fn target_of(target: Option<&str>, facing: Option<&str>) -> Dir {
    match target {
        Some("ceiling") => Dir::Up,
        Some("floor") => Dir::Down,
        _ => facing.and_then(Dir::parse).unwrap_or(Dir::North),
    }
}

/// The target direction of a directed block, read in a level hook.
pub(crate) fn target_l(level: &dyn LevelHost, s: BlockState) -> Dir {
    target_of(state::lprop(level, s, "target").as_deref(), state::lprop(level, s, "facing").as_deref())
}

/// The target direction of a directed block, read through the host.
pub(crate) fn target_h(host: &dyn Host, s: BlockState) -> Dir {
    target_of(state::prop(host, s, "target").as_deref(), state::prop(host, s, "facing").as_deref())
}

/// `Direction.orderedByNearest(entity)`: the six directions, the one looked along most first.
pub(crate) fn ordered_by_nearest(yaw: f32, pitch: f32) -> [Dir; 6] {
    let f = pitch.to_radians();
    let f1 = -yaw.to_radians();
    let (f2, f3, f4, f5) = (f.sin(), f.cos(), f1.sin(), f1.cos());
    let (flag, flag1, flag2) = (f4 > 0.0, f2 < 0.0, f5 > 0.0);
    let f6 = if flag { f4 } else { -f4 };
    let f7 = if flag1 { -f2 } else { f2 };
    let f8 = if flag2 { f5 } else { -f5 };
    let (f9, f10) = (f6 * f3, f8 * f3);
    let d = if flag { Dir::East } else { Dir::West };
    let d1 = if flag1 { Dir::Up } else { Dir::Down };
    let d2 = if flag2 { Dir::South } else { Dir::North };
    let make = |a: Dir, b: Dir, c: Dir| [a, b, c, c.opposite(), b.opposite(), a.opposite()];
    if f6 > f8 {
        if f7 > f9 {
            make(d1, d, d2)
        } else if f10 > f7 {
            make(d, d2, d1)
        } else {
            make(d, d1, d2)
        }
    } else if f7 > f10 {
        make(d1, d2, d)
    } else if f9 > f7 {
        make(d2, d, d1)
    } else {
        make(d2, d1, d)
    }
}

/// `BlockPlaceContext.getNearestLookingDirections`: the clicked face's opposite first unless the
/// clicked block is replaced.
pub(crate) fn nearest_looking(ctx: &mod_api::PlacementContext) -> Vec<Dir> {
    let all = ordered_by_nearest(ctx.yaw, ctx.pitch);
    if ctx.replace_clicked {
        return all.to_vec();
    }
    let first = face_dir(ctx.face).opposite();
    std::iter::once(first).chain(all.into_iter().filter(|&d| d != first)).collect()
}

/// Whether the block at `pos` holds items or fluid as seen from a level hook (Create asks the
/// capabilities; a level hook can't, so: vanilla's containers and Create's own inventories and
/// tanks, by id). `transport` also takes belts, depots, pipes and funnels (what the smart
/// observer watches beside inventories).
pub(crate) fn has_inventory(level: &dyn LevelHost, pos: [i32; 3], transport: bool) -> bool {
    let id = level.block_state(pos).and_then(|s| level.state_block(s)).unwrap_or("");
    if let Some(v) = id.strip_prefix("minecraft:") {
        return matches!(
            v,
            "chest" | "trapped_chest" | "barrel" | "hopper" | "dispenser" | "dropper" | "furnace"
                | "blast_furnace" | "smoker" | "brewing_stand" | "crafter" | "chiseled_bookshelf"
                | "decorated_pot" | "jukebox" | "cauldron" | "water_cauldron" | "lava_cauldron"
        ) || v.ends_with("shulker_box");
    }
    let path = id.strip_prefix("create:").unwrap_or("");
    let inventory = matches!(
        path,
        "item_vault" | "fluid_tank" | "creative_fluid_tank" | "basin" | "depot" | "creative_crate"
            | "item_drain" | "spout" | "mechanical_crafter" | "millstone" | "chute" | "smart_chute"
            | "hose_pulley" | "portable_storage_interface" | "portable_fluid_interface"
    ) || path.ends_with("toolbox");
    let moving = transport
        && (matches!(path, "belt" | "depot" | "weighted_ejector" | "andesite_funnel" | "brass_funnel"
            | "andesite_belt_funnel" | "brass_belt_funnel")
            || path.contains("fluid_pipe")
            || path == "mechanical_pump"
            || path == "fluid_valve");
    inventory || moving
}

/// `getStateForPlacement` of the smart observer and the threshold switch: the first looking
/// direction with something to watch, else the looking direction (its opposite unless
/// sneaking); vertical ones go on `target`, the facing then from the yaw.
pub(crate) fn directed_placement(
    level: &dyn LevelHost,
    event: &mod_api::StateForPlacementEvent<'_>,
    transport: bool,
) -> Option<BlockState> {
    let ctx = event.context;
    let pos = [ctx.pos.x, ctx.pos.y, ctx.pos.z];
    let preferred = nearest_looking(ctx)
        .into_iter()
        .find(|&d| has_inventory(level, offset(pos, d), transport))
        .unwrap_or_else(|| {
            let facing = ordered_by_nearest(ctx.yaw, ctx.pitch)[0];
            if ctx.sneaking { facing } else { facing.opposite() }
        });
    let mut s = event.state;
    let facing = if preferred.axis() == Axis::Y {
        s = level.state_with_property(s, "target", if preferred == Dir::Up { "ceiling" } else { "floor" })?;
        crate::placement::horizontal_looking(ctx.yaw)
    } else {
        s = level.state_with_property(s, "target", "wall")?;
        preferred
    };
    level.state_with_property(s, "facing", facing.name())
}

/// `FilteredDetectorFilterSlot`: on the side facing away from the target; on a floor or ceiling
/// block on its facing side (the threshold switch: both sides across its facing); on a wall block
/// on top (the threshold switch: and underneath). `Sided` south location (8, 8, 15.5).
pub(crate) fn detector_slot(host: &dyn Host, level: LevelRef, pos: [i32; 3], side: Dir, bottom: bool) -> value_box::Offset {
    let s = level.block_state(host, pos)?;
    let target = target_h(host, s);
    let facing = state::prop(host, s, "facing").and_then(|f| Dir::parse(&f)).unwrap_or(Dir::North);
    let active = if side == target {
        false
    } else if side == target.opposite() {
        true
    } else if target.axis() == Axis::Y {
        let d = if target == Dir::Up { side.opposite() } else { side };
        if !bottom { d == facing } else { d.axis() == clockwise(facing).axis() }
    } else {
        side == Dir::Up || (side == Dir::Down && bottom)
    };
    if !active {
        return None;
    }
    let south = slots::voxel(8.0, 8.0, 15.5);
    let v = slots::rotate(south, slots::horizontal_angle(side), Axis::Y);
    let pitch = match side {
        Dir::Up => -90.0,
        Dir::Down => 90.0,
        _ => 0.0,
    };
    Some(slots::rotate(v, pitch, Axis::X))
}

/// `Direction.getClockWise` (about Y).
pub(crate) fn clockwise(d: Dir) -> Dir {
    match d {
        Dir::North => Dir::East,
        Dir::East => Dir::South,
        Dir::South => Dir::West,
        Dir::West => Dir::North,
        other => other,
    }
}

// --- The block. ---

struct ObserverPart;

#[mod_api::horizon_part]
impl BlockPart for ObserverPart {
    fn state_for_placement(&self, level: &dyn LevelHost, event: &mut mod_api::StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        directed_placement(level, event, true).map(Some)
    }

    fn is_signal_source(&self, level: &dyn LevelHost, event: &mut mod_api::IsSignalSourceEvent) {
        event.source = state::lprop(level, event.state, "powered").as_deref() == Some("true");
    }

    /// `getSignal`: 15 while powered, out of every side but into its target.
    fn block_signal(&self, level: &dyn LevelHost, event: &mut mod_api::BlockSignalEvent) {
        let powered = state::lprop(level, event.state, "powered").as_deref() == Some("true");
        let target = target_l(level, event.state);
        event.signal = if !event.direct && powered && face_dir(event.face) != target { 15 } else { 0 };
    }

    /// `canConnectRedstone`: every side but behind its facing.
    fn should_redstone_wire_connect_to(&self, level: &dyn LevelHost, event: &mut mod_api::ShouldRedstoneWireConnectToEvent) {
        let facing = state::lprop(level, event.state, "facing").as_deref().and_then(Dir::parse).unwrap_or(Dir::North);
        event.connected = event.direction.is_none_or(|d| face_dir(d) != facing.opposite());
    }
}

/// `SmartObserverBlockEntity`.
struct ObserverEntity;

#[mod_api::horizon_part]
impl BlockPart for ObserverEntity {}

#[mod_api::horizon_part]
impl BlockEntityPart for ObserverEntity {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let dim = host.dimension().to_owned();
        let Some(level) = host.level(&dim) else {
            return;
        };
        let pos = event.pos;
        let nbt = &mut event.entity.nbt;
        let before = kw::get_i32(nbt, TURN_OFF);
        let mut turn_off = before;
        if turn_off > 0 {
            turn_off -= 1;
            if turn_off == 0 {
                let now = level.game_time(&*host).unwrap_or(0);
                TURN_OFFS.lock().unwrap().push((dim.clone(), pos, now + 1));
            }
        }
        let filter = filter::of_nbt(nbt);
        if let Some(ticks) = watch(host, level, pos, filter.as_ref(), turn_off) {
            turn_off = ticks;
            ACTIVATE.lock().unwrap().push((dim, pos));
        }
        if turn_off != before {
            nbt.insert(TURN_OFF.into(), Tag::Int(turn_off));
        } else {
            *event.reply = mod_api::BlockEntityTickReply::Unchanged;
        }
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let mut tag = Compound::new();
        for key in [filter::FILTER, TURN_OFF] {
            if let Some(v) = event.entity.nbt.get(&key.into()) {
                tag.insert(key.into(), v.clone());
            }
        }
        Some(tag)
    }

    fn block_entity_submit(&self, host: &dyn mod_api::ClientHost, event: &mut mod_api::BlockEntitySubmitEvent<'_>) {
        crate::render_logistics::draw_filters(host, event);
    }
}

/// `SmartObserverBlockEntity.tick`'s look at its target: how many ticks to stay on, or None.
fn watch(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], filter: Option<&Compound>, turn_off: i32) -> Option<i32> {
    let s = level.block_state(&*host, pos)?;
    let target = offset(pos, target_h(&*host, s));
    let test = |host: &dyn Host, stack: &ItemStack| filter.is_none_or(|f| filter::test(host, f, stack));
    // A block the filter names (`block.asItem()` passes a non-empty filter).
    if let Some(f) = filter
        && let Some(block) = level.block(&*host, target)
        && let Some(item) = host.block_item(block)
        && let Some(stack) = ItemStack::new(item, 1)
        && filter::test(&*host, f, &stack)
    {
        return Some(3);
    }
    // A belt: the items within 0.45 of the middle of that part.
    if let Some((line, index)) = crate::logistics::belt::line_of(&*host, level, target) {
        let data = host.block_entity(level, line.start).and_then(|e| e.data(&*host)).unwrap_or_default();
        let centre = index as f32 + 0.5;
        let seen = crate::logistics::belt::read_items(&*host, &data)
            .iter()
            .any(|t| (t.pos - centre).abs() < 0.45 && test(&*host, &t.stack));
        return (seen && turn_off != DEFAULT_DELAY).then_some(DEFAULT_DELAY);
    }
    // A pipe: a complete inbound flow of a fluid the filter takes.
    let flows = crate::features::shared().fluids.flows(level.dimension_id(), target);
    if !flows.is_empty() {
        let seen = flows.iter().any(|(_, flow)| {
            flow.inbound && flow.complete && filter.is_none_or(|f| filter::test_fluid(host, f, &flow.fluid))
        });
        return seen.then_some(DEFAULT_DELAY);
    }
    // An inventory: any stack the filter takes (`simulate().extract()`), held while it stays.
    if let Some(handler) = level.capability(host, &ITEMS, target, None) {
        let size = handler.size(host);
        for i in 0..size {
            if handler.amount(host, i) == 0 {
                continue;
            }
            let Some(r) = handler.resource(host, i) else {
                continue;
            };
            if test(&*host, r.as_stack()) {
                return Some(DEFAULT_DELAY);
            }
        }
    }
    // A tank: any fluid the filter takes (`simulate().extractAny()`).
    if let Some(handler) = level.capability(host, &FLUIDS, target, None) {
        let size = handler.size(host);
        for i in 0..size {
            let amount = handler.amount(host, i);
            if amount == 0 {
                continue;
            }
            let Some(r) = handler.resource(host, i) else {
                continue;
            };
            let stack = r.to_stack(amount);
            if filter.is_none_or(|f| filter::test_fluid(host, f, &stack)) {
                return Some(DEFAULT_DELAY);
            }
        }
    }
    None
}

/// `SmartObserverBlock.onFunnelTransfer`: a funnel at `funnel` moved `stack`; each observer
/// beside it that targets it and whose filter takes the stack pulses for 4 ticks. Funnels call
/// this on the server (see status/r2.md).
pub fn funnel_transfer(host: &dyn Host, level: LevelRef, funnel: [i32; 3], stack: &ItemStack) {
    if let Some(saved) = stack.to_nbt(host) {
        FUNNEL.lock().unwrap().push((level.dimension_id().to_owned(), funnel, saved));
    }
}

/// `activate(ticks)`: on, and the neighbours told, unless already on.
fn set_powered(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], on: bool) {
    let Some(s) = level.block_state(&*host, pos) else {
        return;
    };
    if level.block(&*host, pos).map(|b| b.id(&*host)).as_deref() != Some("create:content_observer") {
        return;
    }
    let Some(new) = state::with_bool(&*host, s, "powered", on) else {
        return;
    };
    if new == s {
        return;
    }
    let flags = if on { BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS } else { BlockUpdateFlags::CLIENTS };
    let _ = level.set_block(host, pos, new, flags);
    let _ = level.update_neighbors(host, pos, new, NeighbourUpdate::Neighbours);
}

fn level_tick(host: &mut dyn ServerHost, level: LevelRef) {
    let dim = level.dimension_id().to_owned();
    let now = level.game_time(&*host).unwrap_or(0);
    let funnels: Vec<_> = {
        let mut v = FUNNEL.lock().unwrap();
        let (mine, rest) = v.drain(..).partition(|e| e.0 == dim);
        *v = rest;
        mine
    };
    for (_, funnel, saved) in funnels {
        let Some(stack) = ItemStack::from_nbt(&*host, &saved) else {
            continue;
        };
        for d in Dir::ALL {
            let at = offset(funnel, d);
            let Some(s) = level.block_state(&*host, at) else {
                continue;
            };
            if level.block(&*host, at).map(|b| b.id(&*host)).as_deref() != Some("create:content_observer")
                || target_h(&*host, s) != d.opposite()
            {
                continue;
            }
            let Some(entity) = host.block_entity(level, at) else {
                continue;
            };
            let data = entity.data(&*host).unwrap_or_default();
            if filter::of_nbt(&data).is_none_or(|f| filter::test(&*host, &f, &stack)) {
                let mut write = Compound::new();
                write.insert(TURN_OFF.into(), Tag::Int(4));
                let _ = entity.merge_data(host, write);
                set_powered(host, level, at, true);
            }
        }
    }
    let on: Vec<_> = {
        let mut v = ACTIVATE.lock().unwrap();
        let (mine, rest) = v.drain(..).partition(|e| e.0 == dim);
        *v = rest;
        mine
    };
    for (_, pos) in on {
        set_powered(host, level, pos, true);
    }
    let off: Vec<_> = {
        let mut v = TURN_OFFS.lock().unwrap();
        let (mine, rest) = v.drain(..).partition(|e| e.0 == dim && e.2 <= now);
        *v = rest;
        mine
    };
    for (_, pos, _) in off {
        // `tick`: off; a pulse that came since keeps it on (`TurnOff` set again).
        let still = host
            .block_entity(level, pos)
            .and_then(|e| e.data(&*host))
            .is_some_and(|d| kw::get_i32(&d, TURN_OFF) > 0);
        if !still {
            set_powered(host, level, pos, false);
        }
    }
}

// --- The feature. ---

pub struct Observer;

pub static FEATURE: Observer = Observer;

fn slot(host: &dyn Host, level: LevelRef, pos: [i32; 3], _which: u8, side: Dir) -> value_box::Offset {
    detector_slot(host, level, pos, side, false)
}

fn board(host: &dyn Host, found: value_box::Found, nbt: Option<&Compound>) -> value_box::Board {
    let _ = (host, found, nbt);
    value_box::Board {
        title: "create.logistics.filter",
        rows: Vec::new(),
        max: 1,
        milestone: 1,
        options: &[],
        icons: [0.0, 0.0],
    }
}

static VALUE_BOXES: [ValueBoxes; 1] =
    [ValueBoxes { block: "create:content_observer", kinds: &[value_box::Kind::Filter], slot, board }];

static KEY: std::sync::OnceLock<BlockKey> = std::sync::OnceLock::new();

impl Feature for Observer {
    fn name(&self) -> &'static str {
        "redstone::logic::observer"
    }

    fn register(&self, registrar: &mut dyn Registrar, _context: &RegistrationContext) {
        let key = registrar.block_key("create:content_observer");
        let _ = KEY.set(key);
        registrar.block_part(key, ObserverPart);
        let ty = registrar.block_entity_type("content_observer").blocks(&["content_observer"]).build();
        let attached = registrar.block_entity_part(&ty, ObserverEntity);
        debug_assert!(attached.is_ok(), "content_observer: {attached:?}");
    }

    fn level_tick(&self, host: &mut dyn ServerHost, level: LevelRef) {
        level_tick(host, level);
    }

    fn value_boxes(&self) -> &'static [ValueBoxes] {
        &VALUE_BOXES
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `Direction.orderedByNearest` for a player looking straight north and level: north, then
    /// (sin 0 = 0, not < 0) down, then west (yaw 180's sin is ~0, not > 0).
    #[test]
    fn ordered_north() {
        let o = ordered_by_nearest(180.0, 0.0);
        assert_eq!(o[0], Dir::North);
        assert_eq!(o[5], Dir::South);
    }

    /// Looking down steeply: down first.
    #[test]
    fn ordered_down() {
        assert_eq!(ordered_by_nearest(0.0, 80.0)[0], Dir::Down);
        assert_eq!(ordered_by_nearest(0.0, -80.0)[0], Dir::Up);
    }

    #[test]
    fn targets() {
        assert_eq!(target_of(Some("floor"), Some("east")), Dir::Down);
        assert_eq!(target_of(Some("ceiling"), Some("east")), Dir::Up);
        assert_eq!(target_of(Some("wall"), Some("east")), Dir::East);
    }
}
