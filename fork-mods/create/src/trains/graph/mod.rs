//! The track graph, saved railways and track targets. Package T2 of the Create-95 plan.
//!
//! The server keeps the rail network (`GlobalRailwayManager`): graphs of nodes and edges laid
//! along the track blocks, and the points on their edges (stations, signals, observers). It is
//! saved in the world's `railways.dat` ([`RAILWAYS`]) and follows track changes: a track block's
//! state change is queued by [`TrackPart`] and applied in the level's tick, as Create's
//! `TrackBlock.onPlace` schedules `TrackPropagator.onRailAdded` and `onRemove` calls
//! `onRailRemoved`.
//!
//! For other packages:
//! - [`with`] / [`with_mut`]: the railways (graphs, points, signal groups).
//! - [`at`]: the graph location at a track block, as a station or signal binds to it.
//! - [`edge_points`], [`add_point`], [`remove_point`]: the points on the graph.
//! - [`schedule`] and [`rail_removed`]: T1's curve placement and destruction, which in Create
//!   call `TrackPropagator` directly.
//! - [`targeting`]: block items clicked on a track and placed bind their block to a point.
//! - [`occupancy`]: which trains are on which edges.
//! - [`set_train_report`]: T3's lines for `/create trains`.
//!
//! `TrackGraphSync` is not ported: the graph stays on the server.

pub mod helper;
pub mod location;
pub mod model;
pub mod occupancy;
pub mod propagate;
pub mod railways;
pub mod targeting;
pub mod tracks;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, OnceLock};

use mod_api::{
    BlockPart, BlockState, Flow, LevelRef, LevelSide, OnBlockStateChangeEvent, Registrar, RegistrationContext, ServerHost,
    Text,
};
use mod_api::text::TextStyle;
use mod_api::HostBlockStates;

use crate::saved::Saved;
use location::dim;
use model::{EdgePoint, PointType};
use railways::Railways;

/// The world's railways (`GlobalRailwayManager` + `RailwaySavedData`).
pub static RAILWAYS: Saved<Railways> = Saved::new();

/// Reads the railways (server only).
pub fn with<R>(host: &dyn ServerHost, f: impl FnOnce(&Railways) -> R) -> R {
    RAILWAYS.with(host, f)
}

/// Changes the railways (server only); they are saved with the world.
pub fn with_mut<R>(host: &dyn ServerHost, f: impl FnOnce(&mut Railways) -> R) -> R {
    RAILWAYS.with_mut(host, f)
}

/// The most queued track changes one level tick applies; the rest wait for the next tick.
const CHANGES_PER_TICK: usize = 32;

#[derive(Clone, PartialEq)]
enum Change {
    /// The block's state changed: `old` to `new`, at least one a track block.
    State([i32; 3], BlockState, BlockState),
    /// `TrackPropagator.onRailAdded` asked for directly.
    Added([i32; 3]),
    /// `TrackPropagator.onRailRemoved` asked for directly, with the block's old shape and curves.
    Removed([i32; 3], tracks::TrackBlock),
}

impl PartialEq for tracks::TrackBlock {
    fn eq(&self, other: &Self) -> bool {
        self.shape == other.shape && self.has_be == other.has_be && self.curves.len() == other.curves.len()
    }
}

/// Track changes waiting for their level's tick, by dimension.
static QUEUE: Mutex<BTreeMap<String, Vec<Change>>> = Mutex::new(BTreeMap::new());

fn queue(dimension: &str, change: Change) {
    let mut q = QUEUE.lock().unwrap();
    let list = q.entry(dimension.to_owned()).or_default();
    if !list.contains(&change) {
        list.push(change);
    }
}

/// `TrackPropagator.onRailAdded` for the track block at `pos`, in the level's next tick (Create's
/// `scheduleTick(pos, 1)`): a curve placed or changed there.
pub fn schedule(dimension: &str, pos: [i32; 3]) {
    queue(dimension, Change::Added(pos));
}

/// `TrackPropagator.onRailRemoved` for the track block at `pos` as it was: its `shape` and the
/// curves it had (`curves` may be empty: the graph's own curved edges starting there are used).
/// Call it before the block entity's curves are gone when it can be.
pub fn rail_removed(dimension: &str, pos: [i32; 3], shape: &str, curves: Vec<Arc<crate::trains::track::shape::Bezier>>) {
    let Some(shape) = crate::trains::track::shape::Shape::parse(shape) else { return };
    let block = tracks::TrackBlock {
        shape,
        has_be: !curves.is_empty(),
        curves,
        smoothing: None,
        material: Arc::from(tracks::TRACK_BLOCKS[0].1),
    };
    queue(dimension, Change::Removed(pos, block));
}

/// The graph location at the track block `pos` (`TrackGraphHelper.getGraphLocationAt`), for a
/// target facing along `axis` (true: the positive direction).
pub fn at(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3], front: bool, axis: [f64; 3]) -> Option<helper::GraphLocation> {
    let world = tracks::HostWorld::new(host);
    let d = dim(level.dimension_id());
    with(host, |rw| helper::location_at(rw, &world, &d, pos, front, axis))
}

/// The points of `kind` (all kinds with None) on graph `graph`.
pub fn edge_points(host: &dyn ServerHost, graph: u128, kind: Option<PointType>) -> Vec<EdgePoint> {
    with(host, |rw| {
        rw.graph(graph)
            .map(|g| g.points.values().filter(|p| kind.is_none_or(|k| p.kind == k)).cloned().collect())
            .unwrap_or_default()
    })
}

/// Adds a point to graph `graph` (`TrackGraph.addPoint`). False when its edge isn't there.
pub fn add_point(host: &dyn ServerHost, graph: u128, point: EdgePoint) -> bool {
    with_mut(host, |rw| rw.add_point(graph, point))
}

/// Removes the point `id` from whichever graph has it.
pub fn remove_point(host: &dyn ServerHost, id: u128) -> Option<EdgePoint> {
    with_mut(host, |rw| rw.remove_point_anywhere(id))
}

/// What T3 adds to `/create trains`: the number of trains, then the lines of the nearest ones
/// (text, colour) for a command run in `dimension` at `at`.
pub type TrainReport = fn(&dyn ServerHost, &str, [f64; 3]) -> (usize, Vec<(String, u32)>);

static TRAIN_REPORT: OnceLock<TrainReport> = OnceLock::new();

/// Sets T3's part of the report, once.
pub fn set_train_report(report: TrainReport) {
    let _ = TRAIN_REPORT.set(report);
}

/// Hears every state change of a track block.
struct TrackPart;

#[mod_api::horizon_part]
impl BlockPart for TrackPart {
    fn on_block_state_change(&self, level: LevelSide, event: &mut OnBlockStateChangeEvent) {
        if event.predicted || !matches!(level, LevelSide::Server(_)) {
            return;
        }
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        queue(event.dimension.key().id(), Change::State(pos, event.old, event.new));
    }
}

/// A track block's state as the graph compares them: its block, `shape`, `waterlogged`, `turn`.
fn track_state(host: &dyn ServerHost, state: BlockState) -> Option<(String, Vec<Option<String>>)> {
    let states = host.block_states();
    let name = mod_api::BlockMetadata::name(&states, state.block()).ok()?.to_owned();
    tracks::material_of(&name)?;
    let props = ["shape", "waterlogged", "turn"]
        .iter()
        .map(|k| state.property(&states, k).ok().flatten().map(str::to_owned))
        .collect();
    Some((name, props))
}

fn apply(host: &mut dyn ServerHost, level: LevelRef) {
    let dimension = level.dimension_id().to_owned();
    let work: Vec<Change> = {
        let mut q = QUEUE.lock().unwrap();
        let Some(list) = q.get_mut(&dimension) else { return };
        let n = list.len().min(CHANGES_PER_TICK);
        list.drain(..n).collect()
    };
    if work.is_empty() {
        return;
    }
    let d = dim(&dimension);
    // Removals first, as Create runs them inside the block change; additions are a tick later.
    let mut removed: Vec<([i32; 3], tracks::TrackBlock)> = Vec::new();
    let mut added: Vec<[i32; 3]> = Vec::new();
    for change in work {
        match change {
            Change::State(pos, old, new) => {
                let (o, n) = (track_state(host, old), track_state(host, new));
                if o == n {
                    continue;
                }
                // `onPlace` / `onRemove` compare the states without `HAS_BE` (`turn`). A change of
                // `turn` alone is T1 adding a block's first curve (`addConnection`, which schedules
                // `onRailAdded`) or removing its last (`CurvedTrackDestroyPacket`, which runs
                // `onRailRemoved` first): handled the same way here, in case T1 doesn't call
                // [`schedule`] / [`rail_removed`] itself.
                let sans_turn = |s: &Option<(String, Vec<Option<String>>)>| s.as_ref().map(|(n, p)| (n.clone(), p[..2].to_vec()));
                let turn_only = sans_turn(&o) == sans_turn(&n);
                let curve_added = turn_only && n.as_ref().is_some_and(|(_, p)| p[2].as_deref() == Some("true"));
                if curve_added {
                    if !added.contains(&pos) {
                        added.push(pos);
                    }
                    continue;
                }
                // A curve-holding track gone without its block entity's side effects: T1 lets
                // the curves' other ends go (read from the graph's curved edges starting here).
                let had_turn = o.as_ref().is_some_and(|(_, p)| p[2].as_deref() == Some("true"));
                let keeps_turn = n.as_ref().is_some_and(|(_, p)| p[2].as_deref() == Some("true"));
                if had_turn && !keeps_turn {
                    let curves: Vec<crate::trains::track::shape::Bezier> = RAILWAYS.with(&*host, |rw| {
                        let mut out: Vec<crate::trains::track::shape::Bezier> = Vec::new();
                        for g in &rw.graphs {
                            for e in g.all_edges() {
                                if let Some(t) = &e.turn
                                    && t.be_positions[0] == pos
                                    && *e.node1.dim == *d
                                    && !out.iter().any(|c| c.key() == t.key())
                                {
                                    out.push((**t).clone());
                                }
                            }
                        }
                        out
                    });
                    crate::trains::track::block::removed_without_side_effects(pos, curves);
                }
                if let Some((name, props)) = &o {
                    let shape = props[0].as_deref().and_then(crate::trains::track::shape::Shape::parse);
                    if let Some(shape) = shape {
                        removed.push((
                            pos,
                            tracks::TrackBlock {
                                shape,
                                has_be: false,
                                curves: Vec::new(),
                                smoothing: None,
                                material: Arc::from(tracks::material_of(name).unwrap_or("create:andesite")),
                            },
                        ));
                    }
                }
                if n.is_some() && !added.contains(&pos) {
                    added.push(pos);
                }
            }
            Change::Added(pos) => {
                if !added.contains(&pos) {
                    added.push(pos);
                }
            }
            Change::Removed(pos, block) => removed.push((pos, block)),
        }
    }
    let world = tracks::HostWorld::new(host);
    RAILWAYS.with_mut(&*host, |rw| {
        for (pos, old) in &removed {
            let ends = propagate::removed_ends(rw, &world, &d, *pos, old);
            propagate::on_rail_removed(rw, &world, &d, *pos, &ends);
        }
        for pos in &added {
            propagate::on_rail_added(rw, &world, &d, *pos);
        }
    });
}

fn color(rgb: u32) -> TextStyle {
    let mut s = TextStyle::default();
    s.color = Some(format!("#{rgb:06X}"));
    s
}

const WHITE: u32 = 0xFFFFFF;
const BLUE: u32 = 11192544;
const ORANGE: u32 = 16756064;

/// `DumpRailwaysCommand.fillReport`.
fn report(host: &dyn ServerHost, dimension: &str, at: [f64; 3]) -> Vec<(String, u32)> {
    let mut out: Vec<(String, u32)> = Vec::new();
    let mut chat = |s: String, c: u32| out.push((s, c));
    let (train_count, train_lines) = TRAIN_REPORT.get().map(|r| r(host, dimension, at)).unwrap_or_default();
    let (graph_count, groups, nearest) = with(host, |rw| {
        let mut graphs: Vec<&model::Graph> = rw.graphs.iter().collect();
        graphs.sort_by(|a, b| a.distance_sqr(dimension, at).total_cmp(&b.distance_sqr(dimension, at)));
        let nearest: Vec<(String, usize, usize, usize)> = graphs
            .iter()
            .take(5)
            .map(|g| {
                (
                    model::uuid_string(g.id)[..5].to_owned(),
                    g.nodes.len(),
                    g.points_of(PointType::Signal).count(),
                    g.points_of(PointType::Station).count(),
                )
            })
            .collect();
        (rw.graphs.len(), rw.groups.len(), nearest)
    });
    chat(String::new(), WHITE);
    chat("-+------<< Train Summary: >>------+-".into(), WHITE);
    chat(format!("Track Networks: {graph_count}"), BLUE);
    chat(format!("Signal Groups: {groups}"), BLUE);
    chat(format!("Trains: {train_count}"), BLUE);
    chat(String::new(), WHITE);
    if graph_count > 0 {
        chat("Nearest Graphs: ".into(), ORANGE);
        chat(String::new(), WHITE);
        for (id, nodes, signals, stations) in nearest {
            chat(format!("{id} with {nodes} Nodes"), WHITE);
            if signals > 0 {
                chat(format!(" -> {signals} Signals"), BLUE);
            }
            if stations > 0 {
                chat(format!(" -> {stations} Stations"), BLUE);
            }
        }
        chat(String::new(), WHITE);
        if graph_count > 5 {
            chat("[...]".into(), WHITE);
            chat(String::new(), WHITE);
        }
    }
    for line in train_lines {
        chat(line.0, line.1);
    }
    chat("-+--------------------------------+-".into(), WHITE);
    out
}

pub struct Graphs;

pub static FEATURE: Graphs = Graphs;

impl crate::features::Feature for Graphs {
    fn name(&self) -> &'static str {
        "trains::graph"
    }

    fn register(&self, registrar: &mut dyn Registrar, context: &RegistrationContext) {
        for (block, _) in tracks::TRACK_BLOCKS {
            let key = registrar.block_key(block);
            registrar.block_part(key, TrackPart);
        }
        targeting::register(registrar, context);
    }

    fn component_types(&self, types: &mut Vec<String>) {
        types.extend(targeting::COMPONENTS.iter().map(|s| s.to_string()));
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut mod_api::RegisterCommandsEvent<'_>) {
        event.commands.extend([
            mod_api::Command::new("create trains"),
            mod_api::Command::new("c trains"),
            mod_api::Command::new("create dumpRailways"),
        ]);
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut mod_api::RunModCommandEvent<'_>) -> Flow {
        let lits: Vec<&str> = event.command.literals.iter().map(String::as_str).collect();
        if !matches!(lits.as_slice(), ["create" | "c", "trains"] | ["create", "dumpRailways"]) {
            return Flow::Continue;
        }
        let dimension = mod_api::__private::dimension_id(event.command.dimension).unwrap_or("minecraft:overworld").to_owned();
        let lines = report(&*host, &dimension, event.command.position);
        for (s, c) in lines {
            let _ = host.commands().feedback(Text::literal(s).with_style(color(c)));
        }
        Flow::Cancel
    }

    fn level_tick(&self, host: &mut dyn ServerHost, level: LevelRef) {
        apply(host, level);
        targeting::level_tick(host, level);
    }

    fn use_item_on_block(&self, host: mod_api::HostSide, event: &mut mod_api::UseItemOnBlockEvent<'_>) -> Flow {
        targeting::use_item_on_block(host, event)
    }

    fn client_use(&self, host: &dyn mod_api::ClientHost, event: &mod_api::UseItemOnBlockEvent<'_>) -> Option<mod_api::InteractionResult> {
        targeting::client_use(host, event)
    }

    fn client_tick(&self, host: &mut dyn mod_api::ClientHost) {
        targeting::client_tick(host);
    }

    fn interaction_key(&self, host: &mut dyn mod_api::ClientHost, event: &mut mod_api::InteractionKeyMappingTriggeredEvent) -> Flow {
        targeting::interaction_key(host, event)
    }

    fn world_draw(&self, host: &dyn mod_api::ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
        targeting::world_draw(host, event);
    }

    fn parts(&self) -> &'static [crate::features::Part] {
        targeting::PARTS
    }
}

