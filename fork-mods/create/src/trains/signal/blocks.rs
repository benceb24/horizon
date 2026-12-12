//! The signal (`SignalBlock`, `SignalBlockEntity`, `SignalRenderer`) and the track observer
//! (`TrackObserverBlock`, `TrackObserverBlockEntity`, `TrackObserverRenderer`).
//!
//! Both block entities bind to their edge point with T2's [`targeting::tick`]. The signal reports
//! its power to its boundary, takes its type and state from it, and draws its light and the
//! track overlay; the observer copies its filter to its point and is powered while the point is
//! activated.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

use mod_api::{
    BlockEntityPart, BlockEntitySubmitEvent, BlockEntityTickEvent, BlockEntityTicksEvent, BlockEntityUpdateTagEvent,
    BlockKey, BlockPart, ClientHost, Compound, Flow, Host, LevelHost, LevelRef, Registrar, ServerHost, Tag,
    TerrainModelOptions, Text,
};

use super::boundary::{self, OverlayState, SignalState};
use crate::kinetics::geometry::Dir;
use crate::logistics::value_box;
use crate::trains::graph::model::{self, PointType};
use crate::trains::graph::targeting;

pub const SIGNAL: &str = "create:track_signal";
pub const OBSERVER: &str = "create:track_observer";

pub static PARTS: &[crate::features::Part] = &[
    ("signal_indicator_on", "create:block/track_signal/indicator_on", Dir::Up),
    ("signal_indicator_off", "create:block/track_signal/indicator_off", Dir::Up),
];

// --- Server state. ---

/// Block entities whose client data changed, per dimension.
static SYNCS: Mutex<Vec<(String, [i32; 3])>> = Mutex::new(Vec::new());
/// `switchToRedAfterTrainEntered` per signal block (not saved, as in Create).
static RED_DELAY: Mutex<BTreeMap<(String, [i32; 3]), i32>> = Mutex::new(BTreeMap::new());
/// Signal blocks whose block entity is red (`isPowered`), for the comparator: the signal hooks'
/// level can't read block entities.
static REDS: Mutex<BTreeSet<[i32; 3]>> = Mutex::new(BTreeSet::new());

fn queue_sync(dimension: &str, pos: [i32; 3]) {
    let mut s = SYNCS.lock().unwrap();
    if !s.iter().any(|x| x.0 == dimension && x.1 == pos) {
        s.push((dimension.to_owned(), pos));
    }
}

/// Sends the queued block entity data of this level to its clients.
pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef) {
    let dimension = level.dimension_id().to_owned();
    let syncs: Vec<[i32; 3]> = {
        let mut s = SYNCS.lock().unwrap();
        let (mine, rest): (Vec<_>, Vec<_>) = s.drain(..).partition(|x| x.0 == dimension);
        *s = rest;
        mine.into_iter().map(|x| x.1).collect()
    };
    for pos in syncs {
        host.block_entity_sync(pos);
    }
}

fn string(nbt: &Compound, key: &str) -> Option<String> {
    match nbt.get(&key.into()) {
        Some(Tag::String(s)) => Some(s.to_string_lossy()),
        _ => None,
    }
}

fn flag(nbt: &Compound, key: &str) -> bool {
    matches!(nbt.get(&key.into()), Some(Tag::Byte(b)) if *b != 0)
}

fn prop_true(host: &dyn Host, level: LevelRef, pos: [i32; 3], key: &str) -> bool {
    level.block_property(host, pos, key).as_deref() == Some("true")
}

// --- The signal. ---

/// The signal's state in its data (`state`, INVALID before the first tick).
pub fn signal_state(nbt: &Compound) -> SignalState {
    string(nbt, "State").map_or(SignalState::Invalid, |s| SignalState::parse(&s))
}

fn overlay_state(nbt: &Compound) -> OverlayState {
    string(nbt, "Overlay").map_or(OverlayState::Skip, |s| OverlayState::parse(&s))
}

/// `enterState`: red waits 15 ticks after the signal last turned green or yellow.
fn enter_state(dimension: &str, pos: [i32; 3], nbt: &mut Compound, state: SignalState) -> bool {
    let key = (dimension.to_owned(), pos);
    let mut delays = RED_DELAY.lock().unwrap();
    let delay = delays.entry(key.clone()).or_insert(0);
    if *delay > 0 {
        *delay -= 1;
    }
    let current = signal_state(nbt);
    let fresh = !nbt.contains_key(&"State".into());
    if current == state && !fresh {
        if *delay == 0 {
            delays.remove(&key);
        }
        return false;
    }
    if state == SignalState::Red && *delay > 0 {
        return false;
    }
    *delay = if matches!(state, SignalState::Green | SignalState::Yellow) { 15 } else { 0 };
    if *delay == 0 {
        delays.remove(&key);
    }
    nbt.insert("State".into(), Tag::String(state.name().into()));
    true
}

fn set_overlay(nbt: &mut Compound, overlay: OverlayState) -> bool {
    if string(nbt, "Overlay").as_deref() == Some(overlay.name()) {
        return false;
    }
    nbt.insert("Overlay".into(), Tag::String(overlay.name().into()));
    true
}

/// `SignalBlockEntity.tick`.
fn signal_tick(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], nbt: &mut Compound) -> bool {
    let dimension = level.dimension_id().to_owned();
    // `getStateForPlacement`: powered when placed beside a signal (before the first tick).
    if !nbt.contains_key(&"Overlay".into())
        && !prop_true(&*host, level, pos, "powered")
        && level.has_neighbor_signal(&*host, pos)
    {
        crate::kinetics::world::set_property(host, level, pos, "powered", "true");
    }
    let mut changed = targeting::tick(host, level, pos, nbt, PointType::Signal);
    let id = nbt.get(&"Id".into()).and_then(model::uuid_of).unwrap_or(0);
    let point = crate::trains::graph::with(&*host, |rw| {
        rw.find_point(id).filter(|(_, p)| p.kind == PointType::Signal).map(|(g, p)| (g, p.clone()))
    });
    match point {
        None => {
            changed |= enter_state(&dimension, pos, nbt, SignalState::Invalid);
            changed |= set_overlay(nbt, OverlayState::Render);
        }
        Some((graph, mut p)) => {
            let powered = prop_true(&*host, level, pos, "powered");
            if flag(nbt, "Power") != powered || !nbt.contains_key(&"Power".into()) {
                nbt.insert("Power".into(), Tag::Byte(i8::from(powered)));
                changed = true;
                if boundary::set_power(&mut p, pos, powered) {
                    crate::trains::graph::with_mut(&*host, |rw| {
                        if let Some(q) = rw.graph_mut(graph).and_then(|g| g.points.get_mut(&id)) {
                            boundary::set_power(q, pos, powered);
                        }
                        rw.version += 1;
                    });
                }
            }
            let target = boundary::type_for(&p, pos);
            if level.block_property(&*host, pos, "type").as_deref() != Some(target.state()) {
                crate::kinetics::world::set_property(host, level, pos, "type", target.state());
            }
            changed |= enter_state(&dimension, pos, nbt, boundary::state_for(&p, pos));
            changed |= set_overlay(nbt, boundary::overlay_for(&p, pos));
        }
    }
    let red = signal_state(nbt) == SignalState::Red;
    let was_red = {
        let mut reds = REDS.lock().unwrap();
        if red { !reds.insert(pos) } else { reds.remove(&pos) }
    };
    if red != was_red
        && let Some(state) = level.block_state(&*host, pos)
    {
        // `notifyUpdate` → `setChanged`: comparators read the new output.
        let _ = level.update_neighbors(host, pos, state, mod_api::NeighbourUpdate::OutputSignal);
    }
    if changed {
        queue_sync(&dimension, pos);
    }
    changed
}

/// `SignalBlock.onWrenched`: cycles the signal's type on its side of the boundary.
pub fn wrench(host: &mut dyn ServerHost, click: &mod_api::BlockClick<'_>) -> Option<mod_api::InteractionResult> {
    let level = host.level(click.dimension.key().id())?;
    let id = level.block(&*host, click.pos)?.id(&*host);
    if id != SIGNAL {
        return None;
    }
    let pos = click.pos;
    let nbt = host.block_entity(level, pos).and_then(|e| e.data(&*host)).unwrap_or_default();
    let point = nbt.get(&"Id".into()).and_then(model::uuid_of).unwrap_or(0);
    let cycled = crate::trains::graph::with_mut(&*host, |rw| {
        let p = rw.graphs.iter_mut().find_map(|g| g.points.get_mut(&point)).filter(|p| p.kind == PointType::Signal)?;
        boundary::cycle_type(p, pos);
        let t = boundary::type_for(p, pos);
        rw.version += 1;
        Some(t)
    });
    if let Some(side) = crate::trains::graph::with(&*host, |rw| rw.find_point(point).and_then(|(_, p)| boundary::side_of(p, pos))) {
        super::forget_chain(point, side);
    }
    let key = match cycled {
        Some(t) => format!("create.track_signal.mode_change.{}", t.state()),
        None => "create.track_signal.cannot_change_mode".to_owned(),
    };
    if let Some(player) = host.player(click.player) {
        let _ = player.action_bar(host, Text::translate(key, Vec::new()));
    }
    Some(mod_api::InteractionResult::Success)
}

/// `Level.hasNeighborSignal`: a signal into the block from any side.
fn neighbor_signal(level: &dyn mod_api::LevelTicksHost, pos: [i32; 3]) -> bool {
    Dir::ALL.iter().any(|&d| {
        let v = d.normal();
        let at = [pos[0] + v[0], pos[1] + v[1], pos[2] + v[2]];
        level.signal(at, crate::logistics::funnel::api_dir(d)) > 0
    })
}

/// `SignalBlock`'s redstone.
struct SignalBlock {
    key: BlockKey,
}

#[mod_api::horizon_part]
impl BlockPart for SignalBlock {
    /// `shouldCheckWeakPower`: false.
    /// `neighborChanged`: power comes at once (here: the next tick), goes 4 ticks later.
    fn neighbor_changed(&self, level: &mut dyn mod_api::LevelTicksHost, event: &mut mod_api::NeighborChangedEvent) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        // The neighbours' signal is read in the tick (the level given here has no signal
        // reads): power comes the next tick, goes 4 ticks after.
        let powered = crate::redstone::state::lprop(level, event.state, "powered").as_deref() == Some("true");
        level.schedule_block_tick(pos, self.key, if powered { 4 } else { 1 });
    }

    /// `tick`: the block's power follows its neighbours.
    fn tick_block(&self, level: &mut dyn mod_api::LevelWriteHost, event: &mut mod_api::TickBlockEvent) -> Flow {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let powered = crate::redstone::state::lprop(level, event.state, "powered").as_deref() == Some("true");
        let neighbor = neighbor_signal(level, pos);
        if powered != neighbor {
            let _ = level.set_block_property(pos, "powered", if neighbor { "true" } else { "false" }, 2);
        }
        Flow::Continue
    }

    fn has_analog_output(&self, _level: &dyn LevelHost, event: &mut mod_api::HasAnalogOutputEvent) {
        event.output = true;
    }

    /// `onWrenched` (the port's wrench handler only covers its kinetic blocks).
    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut mod_api::UseItemOnEvent<'_>) -> Option<mod_api::InteractionResult> {
        let click = event.click;
        let stack = click.stack?;
        if stack.item().id(&*host) != "create:wrench" {
            return None;
        }
        wrench(host, click)
    }

    /// `getAnalogOutputSignal`: 15 while red.
    fn analog_output(&self, _level: &dyn LevelHost, event: &mut mod_api::AnalogOutputEvent) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        event.output = if REDS.lock().unwrap().contains(&pos) { 15 } else { 0 };
    }
}

pub struct SignalEntity;

#[mod_api::horizon_part]
impl BlockPart for SignalEntity {}

#[mod_api::horizon_part]
impl BlockEntityPart for SignalEntity {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let Some(level) = host.level(host.dimension()) else { return };
        if !signal_tick(host, level, event.pos, &mut event.entity.nbt) {
            *event.reply = mod_api::BlockEntityTickReply::Unchanged;
        }
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        Some(event.entity.nbt.clone())
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        render_signal(host, event);
    }

    fn block_entity_render_bounding_box(&self, _: &dyn ClientHost, event: &mut mod_api::BlockEntityRenderBoundingBoxEvent<'_>) {
        render_box(&event.entity.nbt, &mut event.bounds);
    }

    fn block_entity_view_distance(&self, _: &dyn ClientHost, event: &mut mod_api::BlockEntityViewDistanceEvent<'_>) {
        event.distance = 128.0;
    }
}

/// `createRenderBoundingBox`: from the block to its track, grown by 2.
fn render_box(nbt: &Compound, bounds: &mut [f32; 6]) {
    let t = nbt.get(&"TargetTrack".into()).and_then(crate::trains::graph::location::read_block_pos).unwrap_or([0; 3]);
    for i in 0..3 {
        bounds[i] = t[i].min(0) as f32 - 2.0;
        bounds[i + 3] = (t[i] + 1).max(1) as f32 + 2.0;
    }
}

/// The block's own light in the draw context's packing.
fn own_light(host: &dyn ClientHost, level: LevelRef, pos: [i32; 3]) -> u32 {
    let lit = |layer| level.brightness(host, layer, pos).unwrap_or(0).clamp(0, 15) as u32;
    (lit(mod_api::LightLayer::Sky) * 16) | ((lit(mod_api::LightLayer::Block) * 16) << 8)
}

/// `LightTexture.pack(15, 0)` in the draw context's packing.
const LIT: u32 = 15 * 16 << 8;

fn render_signal(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    let Some(level) = host.level(&host.dimension()) else { return };
    let pos = event.pos;
    let nbt = &event.entity.nbt;
    let state = signal_state(nbt);
    let render_time = event.draw.animation_time() as f32;
    let models = &crate::features::shared().models;
    let light = own_light(host, level, pos);
    let red = state.is_red_light(render_time);
    let part = if red { "signal_indicator_on" } else { "signal_indicator_off" };
    if let Some(model) = models.get(part, Dir::Up) {
        if red {
            event.draw.set_light(LIT);
        }
        let _ = event.draw.terrain_model(model, TerrainModelOptions::default());
        if red {
            event.draw.set_light(light);
        }
    }
    let overlay = overlay_state(nbt);
    if overlay == OverlayState::Skip {
        return;
    }
    let Some((track_pos, front, bezier)) = targeting::target_of(nbt, pos) else { return };
    let part = if overlay == OverlayState::Dual { "track_overlay_signal_dual" } else { "track_overlay_signal" };
    targeting::draw_overlay(host, event.draw, pos, track_pos, front, bezier, part);
}

// --- The observer. ---

/// `TrackObserverBlockEntity.tick` (and `onFilterChanged`).
fn observer_tick(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], nbt: &mut Compound) -> bool {
    let changed = targeting::tick(host, level, pos, nbt, PointType::Observer);
    let id = nbt.get(&"Id".into()).and_then(model::uuid_of).unwrap_or(0);
    let filter = match nbt.get(&"Filter".into()) {
        Some(Tag::Compound(c)) => c.clone(),
        _ => Compound::new(),
    };
    let activated = crate::trains::graph::with_mut(&*host, |rw| {
        let (graph, p) = rw.find_point(id).filter(|(_, p)| p.kind == PointType::Observer)?;
        let edge = p.edge.clone();
        let differs = match p.extra.get(&"Filter".into()) {
            Some(Tag::Compound(c)) => *c != filter,
            _ => !filter.is_empty(),
        };
        if differs {
            if let Some(q) = rw.graph_mut(graph).and_then(|g| g.points.get_mut(&id)) {
                q.extra.insert("Filter".into(), Tag::Compound(filter.clone()));
            }
            rw.version += 1;
            // `setFilterAndNotify` → `notifyTrains`.
            let mut n = super::propagate::NOTIFIED.lock().unwrap();
            n.push((graph, edge[0].clone(), edge[1].clone()));
            n.push((graph, edge[1].clone(), edge[0].clone()));
        }
        let p = rw.find_point(id)?.1;
        Some(matches!(p.extra.get(&"Activated".into()), Some(Tag::Int(a)) if *a > 0))
    })
    .unwrap_or(false);
    if prop_true(&*host, level, pos, "powered") != activated {
        crate::kinetics::world::set_property(host, level, pos, "powered", if activated { "true" } else { "false" });
    }
    if changed {
        queue_sync(level.dimension_id(), pos);
    }
    changed
}

/// `TrackObserverBlock`'s redstone: a weak 15 on every side while powered.
struct ObserverBlock;

#[mod_api::horizon_part]
impl BlockPart for ObserverBlock {
    fn is_signal_source(&self, _level: &dyn LevelHost, event: &mut mod_api::IsSignalSourceEvent) {
        event.source = true;
    }

    fn block_signal(&self, level: &dyn LevelHost, event: &mut mod_api::BlockSignalEvent) {
        let powered = crate::redstone::state::lprop(level, event.state, "powered").as_deref() == Some("true");
        event.signal = if powered && !event.direct { 15 } else { 0 };
    }

    fn should_redstone_wire_connect_to(&self, _level: &dyn LevelHost, event: &mut mod_api::ShouldRedstoneWireConnectToEvent) {
        event.connected = true;
    }
}

pub struct ObserverEntity;

#[mod_api::horizon_part]
impl BlockPart for ObserverEntity {}

#[mod_api::horizon_part]
impl BlockEntityPart for ObserverEntity {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let Some(level) = host.level(host.dimension()) else { return };
        if !observer_tick(host, level, event.pos, &mut event.entity.nbt) {
            *event.reply = mod_api::BlockEntityTickReply::Unchanged;
        }
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        Some(event.entity.nbt.clone())
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        crate::render_logistics::draw_filters(host, event);
        let pos = event.pos;
        let Some((track_pos, front, bezier)) = targeting::target_of(&event.entity.nbt, pos) else { return };
        targeting::draw_overlay(host, event.draw, pos, track_pos, front, bezier, "track_overlay_observer");
    }

    fn block_entity_render_bounding_box(&self, _: &dyn ClientHost, event: &mut mod_api::BlockEntityRenderBoundingBoxEvent<'_>) {
        render_box(&event.entity.nbt, &mut event.bounds);
    }

    fn block_entity_view_distance(&self, _: &dyn ClientHost, event: &mut mod_api::BlockEntityViewDistanceEvent<'_>) {
        event.distance = 128.0;
    }
}

/// The observer's filter slot (`createFilter`): on top, at (0.5, 0.96875, 0.5).
fn observer_slot(_host: &dyn Host, _level: LevelRef, _pos: [i32; 3], _which: u8, side: Dir) -> value_box::Offset {
    (side == Dir::Up).then_some([0.5, 0.96875, 0.5])
}

fn observer_board(_host: &dyn Host, _found: value_box::Found, _nbt: Option<&Compound>) -> value_box::Board {
    value_box::Board {
        title: "create.logistics.train_observer.cargo_filter",
        rows: Vec::new(),
        max: 0,
        milestone: 1,
        options: &[],
        icons: [0.0, 0.0],
    }
}

pub static VALUE_BOXES: [crate::features::ValueBoxes; 1] = [crate::features::ValueBoxes {
    block: OBSERVER,
    kinds: &[value_box::Kind::Filter],
    slot: observer_slot,
    board: observer_board,
}];

pub fn register(registrar: &mut dyn Registrar) {
    let ty = registrar.block_entity_type("track_signal").blocks(&["track_signal"]).build();
    let attached = registrar.block_entity_part(&ty, SignalEntity);
    debug_assert!(attached.is_ok(), "the signal part attaches once: {attached:?}");
    let ty = registrar.block_entity_type("track_observer").blocks(&["track_observer"]).build();
    let attached = registrar.block_entity_part(&ty, ObserverEntity);
    debug_assert!(attached.is_ok(), "the observer part attaches once: {attached:?}");
    let key = registrar.block_key(SIGNAL);
    registrar.block_part(key, SignalBlock { key });
    let key = registrar.block_key(OBSERVER);
    registrar.block_part(key, ObserverBlock);
}

/// The client's answer to a wrench on a signal (`onWrenched` on the client: SUCCESS).
pub fn client_use(host: &dyn ClientHost, event: &mod_api::UseItemOnBlockEvent<'_>) -> Option<mod_api::InteractionResult> {
    if event.phase != mod_api::UsePhase::Block {
        return None;
    }
    let click = event.click;
    let level = host.level(click.dimension.key().id())?;
    let id = level.block(host, click.pos)?.id(host);
    let wrench = click.stack.is_some_and(|s| s.item().id(host) == "create:wrench");
    (id == SIGNAL && wrench).then_some(mod_api::InteractionResult::Success)
}
