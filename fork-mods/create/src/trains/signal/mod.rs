//! Signals and track observers. Package T6 of the Create-95 plan.
//!
//! - [`boundary`]: `SignalBoundary`'s fields in its edge point's data.
//! - [`groups`]: `SignalEdgeGroup` and `EdgeGroupColor`.
//! - [`propagate`]: `SignalPropagator` and the edge data's group calls.
//! - [`blocks`]: the signal and observer blocks and block entities, and their drawing.
//! - [`overlay`]: the coloured signal blocks shown while a signal item is held
//!   (`TrackGraphVisualizer.visualiseSignalEdgeGroups`).
//!
//! The railway's tick ([`railway_tick`], the overworld's level tick, as
//! `GlobalRailwayManager.tick`): groups forget their trains, signals with a side to update
//! propagate their groups (`tickPoints(true)`), crossings join their groups
//! (`resolveIntersectingEdgeGroups`), trains fill the groups they occupy or reserve and keep
//! their observers alive (`Train.earlyTick`), then signals work out their states
//! (`tickPoints(false)`).
//!
//! Trains: package T4 saves each train's `SignalBlocks`, `ReservedSignalBlocks` and
//! `OccupiedObservers` in `Train.extra` every tick (Create's keys); this tick reads them. The
//! reservations a front made this tick (with their boundary) come from
//! [`set_reservation_source`]. `/c occupy <pos>` puts a test train on the track at `pos` (the
//! group there and the observers within a block and a half), until `/c occupy clear`.

pub mod blocks;
pub mod boundary;
pub mod groups;
pub mod overlay;
pub mod propagate;

use std::collections::BTreeMap;
use std::sync::{Mutex, OnceLock};

use mod_api::{ClientHost, Compound, Flow, LevelRef, Registrar, RegistrationContext, ServerHost, Tag, Text};

use crate::trains::graph::location::NodeLoc;
use crate::trains::graph::model::{self, PointType, uuid_of};
use crate::trains::graph::railways::Railways;
use boundary::SignalState;

pub struct Signals;

pub static FEATURE: Signals = Signals;

/// `chainedSignals`: per signal side, the signals a cross signal looks ahead to. A cache, as in
/// Create (not saved): rebuilt when missing.
static CHAINS: Mutex<BTreeMap<(u128, bool), Vec<(u128, bool)>>> = Mutex::new(BTreeMap::new());

/// `chainedSignals.set(side, null)`.
pub(crate) fn forget_chain(signal: u128, side: bool) {
    CHAINS.lock().unwrap().remove(&(signal, side));
}

/// The edges whose trains must look at their signal blocks again (`notifyTrains`), taken: graph
/// id and the edge's nodes. [`railway_tick`] already sets those trains' `UpdateSignals`.
pub fn take_notified_edges() -> Vec<(u128, NodeLoc, NodeLoc)> {
    std::mem::take(&mut *propagate::NOTIFIED.lock().unwrap())
}

/// Where this tick's reservations come from (T4: `motion::reserved_groups`): group and the
/// boundary that reserved it.
static RESERVATIONS: OnceLock<fn() -> Vec<(u128, u128)>> = OnceLock::new();

/// Registers the source of the reservations made by train fronts this tick.
pub fn set_reservation_source(source: fn() -> Vec<(u128, u128)>) {
    let _ = RESERVATIONS.set(source);
}

/// The test trains of `/c occupy`: track block positions in the overworld.
static TEST_OCCUPANTS: Mutex<Vec<[i32; 3]>> = Mutex::new(Vec::new());
/// The id the test trains go by in the groups.
pub const TEST_TRAIN: u128 = 0x7e57_7e57_7e57_7e57_7e57_7e57_7e57_7e57;

// --- The public API (T4, T7). ---

/// `SignalBoundary.cachedStates.get(side)` of signal `boundary`.
pub fn state(host: &dyn ServerHost, boundary: u128, side: bool) -> Option<SignalState> {
    crate::trains::graph::with(host, |rw| {
        rw.find_point(boundary).filter(|(_, p)| p.kind == PointType::Signal).map(|(_, p)| boundary::state(p, side))
    })
}

/// `EdgeData.getGroupAtPosition` on edge `a → b` of graph `graph`.
pub fn group_of(host: &dyn ServerHost, graph: u128, a: &NodeLoc, b: &NodeLoc, position: f64) -> Option<u128> {
    crate::trains::graph::with(host, |rw| rw.graph(graph).and_then(|g| propagate::group_at(g, a, b, position)))
}

/// `SignalEdgeGroup.isOccupiedUnless(train)`.
pub fn occupied_unless_train(host: &dyn ServerHost, group: u128, train: u128) -> bool {
    crate::trains::graph::with(host, |rw| groups::occupied_unless_train(rw, group, train))
}

/// `SignalEdgeGroup.isOccupiedUnless(boundary)`.
pub fn occupied_unless_boundary(host: &dyn ServerHost, group: u128, boundary: u128) -> bool {
    crate::trains::graph::with(host, |rw| groups::occupied_unless_boundary(rw, group, boundary))
}

/// `reserved = boundary` for this tick.
pub fn reserve(host: &dyn ServerHost, group: u128, boundary: u128) -> bool {
    crate::trains::graph::with(host, |rw| groups::reserve(rw, group, boundary))
}

// --- The railway's tick. ---

fn int(c: &Compound, k: &str) -> i32 {
    match c.get(&k.into()) {
        Some(Tag::Int(i)) => *i,
        _ => 0,
    }
}

/// `TrackObserver.tick`: `activated` counts down, and the train is forgotten at zero.
fn tick_observer(p: &mut model::EdgePoint) {
    let a = int(&p.extra, "Activated");
    if a > 0 {
        p.extra.insert("Activated".into(), Tag::Int(a - 1));
    }
    if a - 1 <= 0 {
        p.extra.remove(&"TrainId".into());
    }
}

/// `TrackObserver.keepAlive(train)`.
fn keep_alive(p: &mut model::EdgePoint, train: u128) {
    p.extra.insert("Activated".into(), Tag::Int(8));
    p.extra.insert("TrainId".into(), model::uuid_tag(train));
}

/// Whether observer `p` has an item filter (`getFilter().isEmpty()` negated).
fn has_filter(p: &model::EdgePoint) -> bool {
    match p.extra.get(&"Filter".into()) {
        Some(Tag::Compound(c)) => match c.get(&"id".into()) {
            Some(Tag::String(s)) => s.to_string_lossy() != "minecraft:air",
            _ => false,
        },
        _ => false,
    }
}

fn id_list(extra: &Compound, key: &str) -> Vec<u128> {
    match extra.get(&key.into()) {
        Some(Tag::List(l)) => l.iter().filter_map(|t| t.get("Id").and_then(uuid_of)).collect(),
        _ => Vec::new(),
    }
}

/// What a train tells the groups each tick (`occupiedSignalBlocks`, `reservedSignalBlocks`,
/// `occupiedObservers`).
struct TrainBlocks {
    id: u128,
    occupied: Vec<u128>,
    reserved: Vec<u128>,
    observers: Vec<u128>,
}

/// `SignalBoundary.tickState`.
fn tick_state(rw: &mut Railways, graph: u128, signal: u128) {
    for side in [true, false] {
        let Some(p) = rw.graph(graph).and_then(|g| g.points.get(&signal)) else { return };
        if !boundary::has_tiles(p, side) {
            continue;
        }
        let forced = boundary::forced_red(p, side);
        let group = boundary::group(p, side);
        let state = if group == boundary::group(p, !side) {
            SignalState::Invalid
        } else {
            match group.filter(|g| groups::exists(rw, *g)) {
                None => SignalState::Invalid,
                Some(g) => {
                    if forced || groups::occupied_unless_boundary(rw, g, signal) {
                        SignalState::Red
                    } else {
                        resolve_chain(rw, graph, signal, side)
                    }
                }
            }
        };
        if let Some(p) = rw.graph_mut(graph).and_then(|g| g.points.get_mut(&signal))
            && boundary::set_state(p, side, state)
        {
            rw.version += 1;
        }
    }
}

/// `resolveSignalChain`.
fn resolve_chain(rw: &mut Railways, graph: u128, signal: u128, side: bool) -> SignalState {
    let Some(p) = rw.graph(graph).and_then(|g| g.points.get(&signal)) else { return SignalState::Invalid };
    if boundary::signal_type(p, side) != boundary::SignalType::Cross {
        return SignalState::Green;
    }
    let cached = CHAINS.lock().unwrap().get(&(signal, side)).cloned();
    let chain = match cached {
        Some(c) => c,
        None => {
            let c = propagate::collect_chained(rw, graph, signal, side);
            CHAINS.lock().unwrap().insert((signal, side), c.clone());
            c
        }
    };
    let mut all_free = true;
    let mut none_free = true;
    for (other, other_side) in chain {
        let Some(o) = rw.graph(graph).and_then(|g| g.points.get(&other)).filter(|o| o.kind == PointType::Signal) else {
            forget_chain(signal, side);
            return SignalState::Invalid;
        };
        if !boundary::has_tiles(o, other_side) {
            continue;
        }
        let s = boundary::state(o, other_side);
        all_free &= matches!(s, SignalState::Green | SignalState::Invalid);
        none_free &= s == SignalState::Red;
    }
    if all_free {
        SignalState::Green
    } else if none_free {
        SignalState::Red
    } else {
        SignalState::Yellow
    }
}

/// The railway's tick (overworld only, as `GlobalRailwayManager.tick`).
pub fn railway_tick(host: &mut dyn ServerHost, level: LevelRef) {
    if level.dimension_id() != "minecraft:overworld" {
        return;
    }
    groups::clear_occupation();
    let trains: Vec<TrainBlocks> = crate::trains::station::train::with(&*host, |ts| {
        ts.trains
            .iter()
            .map(|t| TrainBlocks {
                id: t.id,
                occupied: id_list(&t.extra, "SignalBlocks"),
                reserved: id_list(&t.extra, "ReservedSignalBlocks"),
                observers: id_list(&t.extra, "OccupiedObservers"),
            })
            .collect()
    });
    let reservations = RESERVATIONS.get().map(|f| f()).unwrap_or_default();
    // The test trains' spots on the graph.
    let tests: Vec<crate::trains::graph::helper::GraphLocation> = {
        let spots = TEST_OCCUPANTS.lock().unwrap().clone();
        spots
            .into_iter()
            .filter_map(|pos| {
                let track = crate::trains::graph::tracks::read_track(&*host, level, pos)?;
                crate::trains::graph::at(&*host, level, pos, true, track.axes()[0])
            })
            .collect()
    };
    crate::trains::graph::with_mut(&*host, |rw| {
        let graph_ids: Vec<u128> = rw.graphs.iter().map(|g| g.id).collect();
        // `tickPoints(true)`.
        for &gid in &graph_ids {
            let points: Vec<(u128, PointType)> =
                rw.graph(gid).map(|g| g.points.values().map(|p| (p.id, p.kind)).collect()).unwrap_or_default();
            for (id, kind) in points {
                match kind {
                    PointType::Signal => {
                        for front in [true, false] {
                            let Some(p) = rw.graph_mut(gid).and_then(|g| g.points.get_mut(&id)) else { break };
                            if boundary::needs_update(p, front) {
                                boundary::set_update(p, front, false);
                                propagate::propagate_group(rw, gid, id, front);
                                forget_chain(id, front);
                            }
                        }
                    }
                    PointType::Observer => {
                        if let Some(p) = rw.graph_mut(gid).and_then(|g| g.points.get_mut(&id)) {
                            tick_observer(p);
                        }
                    }
                    PointType::Station => {}
                }
            }
        }
        for &gid in &graph_ids {
            propagate::resolve_intersections(rw, gid);
        }
        // `Train.earlyTick`: `addToSignalGroups` and `tickOccupiedObservers`.
        for t in &trains {
            for g in t.occupied.iter().chain(&t.reserved) {
                groups::add_train(rw, *g, t.id);
            }
            for o in &t.observers {
                if let Some(p) = rw.graphs.iter_mut().find_map(|g| g.points.get_mut(o))
                    && p.kind == PointType::Observer
                    && !has_filter(p)
                {
                    keep_alive(p, t.id);
                }
            }
        }
        for (group, boundary) in reservations {
            groups::reserve(rw, group, boundary);
        }
        for loc in &tests {
            let Some(g) = rw.graph(loc.graph) else { continue };
            if let Some(group) = propagate::group_at(g, &loc.edge[0], &loc.edge[1], loc.position) {
                groups::add_train(rw, group, TEST_TRAIN);
            }
            let Some(edge) = g.edge(&loc.edge[0], &loc.edge[1]) else { continue };
            let length = edge.length();
            let near: Vec<u128> = edge
                .data
                .points
                .iter()
                .filter_map(|id| g.points.get(id))
                .filter(|p| p.kind == PointType::Observer && (p.location_on(&loc.edge[0], length) - loc.position).abs() <= 1.5)
                .filter(|p| !has_filter(p))
                .map(|p| p.id)
                .collect();
            for id in near {
                if let Some(p) = rw.graph_mut(loc.graph).and_then(|g| g.points.get_mut(&id)) {
                    keep_alive(p, TEST_TRAIN);
                }
            }
        }
        // `tickPoints(false)`.
        for &gid in &graph_ids {
            let points: Vec<(u128, PointType)> =
                rw.graph(gid).map(|g| g.points.values().map(|p| (p.id, p.kind)).collect()).unwrap_or_default();
            for (id, kind) in points {
                match kind {
                    PointType::Signal => tick_state(rw, gid, id),
                    PointType::Observer => {
                        if let Some(p) = rw.graph_mut(gid).and_then(|g| g.points.get_mut(&id)) {
                            tick_observer(p);
                        }
                    }
                    PointType::Station => {}
                }
            }
        }
    });
    // `notifyTrains`: trains on those edges collect their signal blocks again.
    let notified = take_notified_edges();
    if !notified.is_empty() {
        let mut ids: Vec<u128> = notified
            .iter()
            .flat_map(|(g, a, b)| crate::trains::graph::occupancy::trains_on(*g, a, b))
            .collect();
        ids.sort_unstable();
        ids.dedup();
        if !ids.is_empty() {
            crate::trains::station::train::with_mut(&*host, |ts| {
                for id in ids {
                    if let Some(t) = ts.get_mut(id) {
                        t.extra.insert("UpdateSignals".into(), Tag::Byte(1));
                    }
                }
            });
        }
    }
}

// --- `/c occupy`. ---

fn occupy_command(host: &mut dyn ServerHost, event: &mut mod_api::RunModCommandEvent<'_>) -> Flow {
    let lits: Vec<&str> = event.command.literals.iter().map(String::as_str).collect();
    match lits.as_slice() {
        ["create" | "c", "occupy", "clear"] => {
            TEST_OCCUPANTS.lock().unwrap().clear();
            let _ = host.commands().feedback(Text::literal("Test trains removed"));
            Flow::Cancel
        }
        ["create" | "c", "occupy"] => {
            let pos = event.command.arguments.iter().find_map(|a| match a.value {
                mod_api::CommandArgumentValue::BlockPos(p) if a.name == "pos" => Some(p),
                _ => None,
            });
            let Some(pos) = pos else { return Flow::Continue };
            let mut t = TEST_OCCUPANTS.lock().unwrap();
            let msg = if let Some(i) = t.iter().position(|p| *p == pos) {
                t.remove(i);
                format!("Test train removed from {} {} {}", pos[0], pos[1], pos[2])
            } else {
                t.push(pos);
                format!("Test train at {} {} {}", pos[0], pos[1], pos[2])
            };
            drop(t);
            let _ = host.commands().feedback(Text::literal(msg));
            Flow::Cancel
        }
        _ => Flow::Continue,
    }
}

impl crate::features::Feature for Signals {
    fn name(&self) -> &'static str {
        "trains::signal"
    }

    fn register(&self, registrar: &mut dyn Registrar, _context: &RegistrationContext) {
        blocks::register(registrar);
        overlay::register(registrar);
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut mod_api::RegisterCommandsEvent<'_>) {
        event.commands.extend([
            mod_api::Command::new("c occupy <pos:block_pos>"),
            mod_api::Command::new("create occupy <pos:block_pos>"),
            mod_api::Command::new("c occupy clear"),
            mod_api::Command::new("create occupy clear"),
        ]);
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut mod_api::RunModCommandEvent<'_>) -> Flow {
        occupy_command(host, event)
    }

    fn level_tick(&self, host: &mut dyn ServerHost, level: LevelRef) {
        railway_tick(host, level);
        blocks::level_tick(host, level);
        overlay::level_tick(host, level);
    }

    fn client_tick(&self, host: &mut dyn ClientHost) {
        overlay::client_tick(host);
    }

    fn world_draw(&self, host: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
        overlay::world_draw(host, event);
    }

    fn wrench(&self, host: &mut dyn ServerHost, click: &mod_api::BlockClick<'_>) -> Option<mod_api::InteractionResult> {
        blocks::wrench(host, click)
    }

    fn parts(&self) -> &'static [crate::features::Part] {
        blocks::PARTS
    }

    fn value_boxes(&self) -> &'static [crate::features::ValueBoxes] {
        &blocks::VALUE_BOXES
    }
}
