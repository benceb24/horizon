//! Trains moving on the track. Package T4 of the Create-95 plan.
//!
//! Each server level tick, the trains of that level move along the graph as Create's
//! `GlobalRailwayManager.tick` moves them (`Train.earlyTick`, `Train.tick`, `Carriage.travel`,
//! `TravellingPoint.travel`), and each carriage's moving structure is posed from its bogeys'
//! points (one `set_structure_pose` per carriage per tick, also in unloaded chunks: no virtual
//! train). Speeds are Create's (28 m/s, 40 m/s powered).
//!
//! - [`point`]: `TravellingPoint`.
//! - [`tick`]: `Train.tick`, `Carriage.travel`, collisions, derailing, signal occupancy.
//! - [`pose`]: the carriage's pose, the carried bogeys' turn and wheels.
//! - [`state`]: the saved motion keys (`Train.write`'s) and what stays in memory.
//!
//! For other packages (documented in `status/t4.md`):
//! - Driving (T5): [`set_target_speed`] (Create's `targetSpeed` + `approachTargetSpeed` with
//!   `manualTick`), [`set_steer`], [`set_throttle`], [`limits`].
//! - Navigation (T7): [`nav_mut`] (destination, path, distances: the live half of
//!   `Navigation`), [`add_hooks`] (called before and after the trains of a level move).
//! - Where trains are (T5, T6, T7): [`view`], [`views`]; signal blocks: [`occupied_groups`],
//!   [`reserved_groups`]; edges: `graph::occupancy` is written every tick.

pub mod actors;
pub mod point;
pub mod pose;
pub mod state;
pub mod tick;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

use mod_api::{
    ClientHost, Compound, ExplosionInteraction, Flow, LevelRef, MovingStructureId, ServerHost, Tag, Text,
};

pub use point::Steer;
use state::{Placed, Saved, Transient, style};
use tick::{Effect, Live};

use crate::trains::graph::location::NodeLoc;
use crate::trains::graph::{self as graph, occupancy};
use crate::trains::station::train::{self, Point, Train};
use crate::trains::track::mth::V3;

pub struct Motion;

pub static FEATURE: Motion = Motion;

// The API.

/// Where a train is and how it moves (refreshed every tick).
#[derive(Clone, Debug)]
pub struct View {
    pub id: u128,
    pub name: String,
    pub graph: Option<u128>,
    /// Blocks per tick; negative backwards.
    pub speed: f64,
    pub target_speed: f64,
    pub throttle: f64,
    pub derailed: bool,
    /// The track ended in front of it last tick.
    pub blocked: bool,
    pub station: Option<u128>,
    /// The front of the first carriage and the back of the last on the graph.
    pub leading: Option<Point>,
    pub trailing: Option<Point>,
    pub leading_pos: Option<V3>,
    pub trailing_pos: Option<V3>,
    pub on_turn: bool,
    /// The edges under it, front to back.
    pub edges: Vec<[NodeLoc; 2]>,
    /// Its carriages' structures, front to back.
    pub structures: Vec<u64>,
    pub double_ended: bool,
    /// Ticks of fuel left (`fuelTicks`): above 0 the train runs at the powered speeds.
    pub fuel: i32,
}

fn view_of(t: &Train, saved: &Saved, tr: &Transient) -> View {
    let p = &tr.placed;
    View {
        id: t.id,
        name: t.name.plain(),
        graph: t.graph,
        speed: t.speed,
        target_speed: saved.target_speed,
        throttle: saved.throttle,
        derailed: t.derailed,
        blocked: tr.blocked || (tr.status.track && !t.derailed),
        station: t.station,
        leading: p.leading.clone(),
        trailing: p.trailing.clone(),
        leading_pos: p.leading_pos,
        trailing_pos: p.trailing_pos,
        on_turn: p.on_turn,
        edges: p.edges.clone(),
        structures: t.structures().collect(),
        double_ended: t.double_ended,
        fuel: saved.fuel,
    }
}

/// Train `id` (server).
pub fn view(host: &dyn ServerHost, id: u128) -> Option<View> {
    let t = train::with(host, |t| t.get(id).cloned())?;
    let saved = Saved::read(&t.extra);
    Some(state::transient(id, |tr| view_of(&t, &saved, tr)))
}

/// Every train (server).
pub fn views(host: &dyn ServerHost) -> Vec<View> {
    let all: Vec<Train> = train::with(host, |t| t.trains.clone());
    all.iter().map(|t| state::transient(t.id, |tr| view_of(t, &Saved::read(&t.extra), tr))).collect()
}

/// Changes train `id`'s motion state (saved keys and live fields). False when there is no such train.
fn with_live(host: &dyn ServerHost, id: u128, f: impl FnOnce(&mut Train, &mut Live)) -> bool {
    train::with_mut(host, |trains| {
        let Some(t) = trains.get_mut(id) else { return false };
        let saved = Saved::read(&t.extra);
        state::transient(id, |tr| {
            let mut live = Live { saved, tr: std::mem::take(tr) };
            f(t, &mut live);
            live.saved.write(&mut t.extra);
            *tr = live.tr;
        });
        true
    })
}

/// A driver sets the speed (`ControlsServerHandler` → `targetSpeed`, `manualTick = true`,
/// `approachTargetSpeed(modifier)`): `target` in blocks per tick, `modifier` 2 while countering
/// the current direction. Call each tick the driver holds the controls; with no call the train
/// coasts down as Create's does. Leaves the station when it moves.
pub fn set_target_speed(host: &dyn ServerHost, id: u128, target: f64, modifier: f64) -> bool {
    with_live(host, id, |t, live| {
        live.saved.target_speed = target;
        live.tr.manual_tick = true;
        tick::approach_target_speed(t, live, modifier);
    })
}

/// Sets the speed outright (blocks per tick), as the schedule's navigation does.
pub fn set_speed(host: &dyn ServerHost, id: u128, speed: f64) -> bool {
    with_live(host, id, |t, _| t.speed = speed)
}

/// `manualSteer`: which branch the train takes at the next junction without a destination.
pub fn set_steer(id: u128, steer: Steer) {
    state::transient(id, |tr| tr.steer = steer);
}

/// `throttle` (0 to 1, the driver's scroll).
pub fn set_throttle(host: &dyn ServerHost, id: u128, throttle: f64) -> bool {
    with_live(host, id, |_, live| live.saved.throttle = throttle.clamp(0.0, 1.0))
}

/// Trains to burn fuel for this tick ([`request_burn`]).
static BURN: Mutex<BTreeSet<u128>> = Mutex::new(BTreeSet::new());

/// `Train.burnFuel()` for train `id` this tick: the navigation and a driver call it while they
/// speed the train up; it burns once before the train moves, however often it was asked.
pub fn request_burn(id: u128) {
    BURN.lock().unwrap().insert(id);
}

/// `Train.burnFuel`: a tick of fuel, or, with none left, one burnable item from a carriage's
/// carried inventories (front to back, back to front while reversing; item vaults give none,
/// `FUEL_BLACKLIST`) adds its burn time. A bucket's remainder goes back into that inventory.
/// Called each tick the train is driven forward by a player or its schedule.
fn burn_fuel(host: &mut dyn ServerHost, id: u128) {
    let Some(t) = train::with(&*host, |t| t.get(id).cloned()) else { return };
    let mut saved = Saved::read(&t.extra);
    if saved.fuel > 0 {
        saved.fuel -= 1;
    } else if let Some(ticks) = take_fuel(host, &t) {
        saved.fuel += ticks;
    } else {
        return;
    }
    train::with_mut(&*host, |all| {
        if let Some(t) = all.get_mut(id) {
            saved.write(&mut t.extra);
        }
    });
}

fn take_fuel(host: &mut dyn ServerHost, t: &Train) -> Option<i32> {
    let mut order: Vec<u64> = t.structures().collect();
    if t.speed < 0.0 {
        order.reverse();
    }
    for raw in order {
        let sid = MovingStructureId::from_raw(raw);
        let Some(info) = host.structure_info(sid) else { continue };
        let locals = crate::contraptions::storage::locals_of(&info.data);
        for mut m in crate::contraptions::storage::mounted(&*host, sid, &locals) {
            for slot in 0..m.slots.len() {
                let Some(stack) = m.slots[slot].clone() else { continue };
                let Some(burn) = host.item_burn_time(stack.item()).filter(|b| *b > 0) else { continue };
                let one = stack.clone().shrink(stack.count() - 1);
                let remainder = one.as_ref().and_then(|o| host.item_crafting_remainder(o));
                m.slots[slot] = stack.shrink(1);
                if let Some(r) = remainder {
                    // `insertItemStacked`: onto a like stack first, then an empty slot.
                    let max = host.max_stack_size(r.item()).unwrap_or(64);
                    let like = m.slots.iter().position(|s| {
                        s.as_ref().is_some_and(|s| {
                            mod_api::ItemResource::of(s) == mod_api::ItemResource::of(&r) && s.count() + r.count() <= max
                        })
                    });
                    if let Some(i) = like {
                        if let Some(s) = m.slots[i].as_mut() {
                            let _ = s.set_count(s.count() + r.count());
                        }
                    } else if let Some(i) = m.slots.iter().position(Option::is_none) {
                        m.slots[i] = Some(r);
                    }
                }
                let _ = m.save(host, sid);
                return Some(burn);
            }
        }
    }
    None
}

/// Train `id`'s limits in blocks per tick: `maxSpeed`, `maxTurnSpeed`, `acceleration` (per tick).
pub fn limits(host: &dyn ServerHost, id: u128) -> Option<(f64, f64, f64)> {
    let t = train::with(host, |t| t.get(id).cloned())?;
    let live = Live { saved: Saved::read(&t.extra), tr: Transient::default() };
    Some((live.max_speed(), live.max_turn_speed(), live.acceleration()))
}

/// The live half of train `id`'s `Navigation` (T7 fills it; the tick follows `path` at
/// junctions, stops at `destination` and at `waiting_for_signal`, and counts the distances down).
pub fn nav_mut<R>(id: u128, f: impl FnOnce(&mut state::Nav) -> R) -> R {
    state::transient(id, |tr| f(&mut tr.nav))
}

/// Calls made around each level's train tick, for the navigation (T7) and drivers (T5): before
/// the trains move (`Navigation.tick`, controls) and after (with how far each moved:
/// `updateNavigationTarget`'s refreshes, arrivals in [`state::Nav::arrived`]).
#[derive(Clone, Copy)]
pub struct Hooks {
    pub before_move: fn(&mut dyn ServerHost, LevelRef, &[u128]),
    pub after_move: fn(&mut dyn ServerHost, LevelRef, &[(u128, f64)]),
}

static HOOKS: Mutex<Vec<Hooks>> = Mutex::new(Vec::new());

/// Registers hooks (once, from a feature's `register`).
pub fn add_hooks(hooks: Hooks) {
    HOOKS.lock().unwrap().push(hooks);
}

/// The trains in each signal group this tick (`SignalEdgeGroup.trains`), by group id.
pub fn occupied_groups() -> BTreeMap<u128, BTreeSet<u128>> {
    let groups = GROUPS.lock().unwrap();
    let mut out: BTreeMap<u128, BTreeSet<u128>> = BTreeMap::new();
    for (train, (occupied, reserved, _)) in groups.iter() {
        for g in occupied.iter().chain(reserved) {
            out.entry(*g).or_default().insert(*train);
        }
    }
    out
}

/// The groups a train's front reserved this tick, with the boundary it reserved through
/// (`SignalEdgeGroup.reserved = signal`).
pub fn reserved_groups() -> Vec<(u128, u128)> {
    GROUPS.lock().unwrap().values().flat_map(|(_, _, r)| r.iter().copied()).collect()
}

/// Per train: occupied groups, reserved groups, reservations made this tick.
type GroupState = (BTreeSet<u128>, BTreeSet<u128>, Vec<(u128, u128)>);
static GROUPS: Mutex<BTreeMap<u128, GroupState>> = Mutex::new(BTreeMap::new());

// The tick.

/// The level of each carriage structure (they never change level).
static LEVELS: Mutex<BTreeMap<u64, String>> = Mutex::new(BTreeMap::new());
/// The trailing direction (assembly direction) of each carriage structure.
static BACKS: Mutex<BTreeMap<u64, V3>> = Mutex::new(BTreeMap::new());
/// Trains whose track went away, not yet handled by their level's tick.
static DETACHED: Mutex<BTreeSet<u128>> = Mutex::new(BTreeSet::new());

/// Forgets what is kept by structure number when the world closes: another world opened next
/// numbers its structures from its own counter, so a number can come back for another carriage.
pub fn forget() {
    LEVELS.lock().unwrap().clear();
    BACKS.lock().unwrap().clear();
    actors::forget();
}

fn structure_level(host: &dyn ServerHost, id: u64) -> Option<String> {
    if let Some(l) = LEVELS.lock().unwrap().get(&id) {
        return Some(l.clone());
    }
    let info = host.structure_info(MovingStructureId::from_raw(id))?;
    let level = mod_api::__private::dimension_id(info.level)?.to_owned();
    LEVELS.lock().unwrap().insert(id, level.clone());
    BACKS.lock().unwrap().insert(id, pose::assembly_direction(&info.data));
    Some(level)
}

fn back_of(host: &dyn ServerHost, id: u64) -> V3 {
    if let Some(b) = BACKS.lock().unwrap().get(&id) {
        return *b;
    }
    let b = host
        .structure_info(MovingStructureId::from_raw(id))
        .map_or([0.0, 0.0, 1.0], |i| pose::assembly_direction(&i.data));
    BACKS.lock().unwrap().insert(id, b);
    b
}

fn level_tick(host: &mut dyn ServerHost, level: LevelRef) {
    let dim = level.dimension_id().to_owned();
    DETACHED.lock().unwrap().extend(occupancy::detached());
    let ids: Vec<u128> = train::with(&*host, |t| {
        t.trains.iter().filter(|t| t.carriages.first().is_some()).map(|t| t.id).collect()
    });
    let mine_ids: Vec<u128> = ids
        .iter()
        .copied()
        .filter(|id| {
            let first = train::with(&*host, |t| t.get(*id).and_then(|t| t.carriages.first()).map(|c| c.structure));
            first.and_then(|s| structure_level(&*host, s)).as_deref() == Some(dim.as_str())
        })
        .collect();
    if mine_ids.is_empty() {
        return;
    }
    let hooks: Vec<Hooks> = HOOKS.lock().unwrap().clone();
    for h in &hooks {
        (h.before_move)(host, level, &mine_ids);
    }
    let burn: Vec<u128> = {
        let mut b = BURN.lock().unwrap();
        let mine: Vec<u128> = b.iter().copied().filter(|id| mine_ids.contains(id)).collect();
        b.retain(|id| !mine.contains(id));
        mine
    };
    for id in burn {
        burn_fuel(host, id);
    }
    let mut trains: Vec<Train> = train::with(&*host, |t| mine_ids.iter().filter_map(|id| t.get(*id).cloned()).collect());
    let mut live: Vec<Live> = trains
        .iter()
        .map(|t| Live { saved: Saved::read(&t.extra), tr: state::transient(t.id, std::mem::take) })
        .collect();
    for (t, l) in trains.iter().zip(live.iter_mut()) {
        l.tr.stalled = actors::stalled(t.structures());
    }
    let detached: BTreeSet<u128> = {
        let mut d = DETACHED.lock().unwrap();
        let mine: BTreeSet<u128> = d.iter().copied().filter(|id| mine_ids.contains(id)).collect();
        d.retain(|id| !mine.contains(id));
        mine
    };
    // The test drive's cruise control (`/c train .. speed`).
    for (t, l) in trains.iter_mut().zip(live.iter_mut()) {
        if let Some(v) = l.saved.test_speed {
            l.saved.target_speed = v;
            l.tr.manual_tick = true;
            tick::approach_target_speed(t, l, 1.0);
            if v == 0.0 && t.speed == 0.0 {
                l.saved.test_speed = None;
            }
        }
    }
    let mut effects: Vec<Effect> = Vec::new();
    let mut moved: Vec<f64> = vec![0.0; trains.len()];
    let mut poses: Vec<(u64, mod_api::StructurePose, Option<Vec<[f32; 2]>>)> = Vec::new();
    tick::RESERVED.with_borrow_mut(|r| r.clear());
    graph::with(&*host, |rw| {
        for (t, l) in trains.iter_mut().zip(live.iter_mut()) {
            // Graphs merged or split under the train: it follows its edges.
            if let Some((g, _)) = occupancy::of(t.id)
                && t.graph.is_some()
                && t.graph != Some(g)
            {
                t.graph = Some(g);
            }
            // Its track went away (`detachFromTracks`), or an edge it is on is gone.
            let lost = t.graph.is_some_and(|g| {
                rw.graph(g).is_none_or(|g| tick::points(t).any(|p| point::edge_of(g, p).is_none()))
            });
            if t.graph.is_some() && (detached.contains(&t.id) || lost) {
                tick::detach(t, l);
            }
        }
        tick::early_tick(rw, &mut trains, &mut live);
        for i in 0..trains.len() {
            moved[i] = tick::tick(rw, &mut trains, &mut live, i, &mut effects);
        }
        for (t, l) in trains.iter().zip(live.iter_mut()) {
            let Some(g) = t.graph.and_then(|g| rw.graph(g)) else {
                l.tr.placed = Placed::default();
                continue;
            };
            l.tr.placed = tick::place(g, t);
            l.tr.snapshot = tick::points(t).filter_map(|p| tick::migration_of(g, p)).collect();
            l.tr.sent_turns.resize(t.carriages.len(), Vec::new());
            for (k, c) in t.carriages.iter().enumerate() {
                let Some((lead, trail)) = tick::rotation_anchors(g, c) else { continue };
                // `positionAnchor` is the leading bogey's anchor.
                let lead_pos = tick::bogey_anchor(g, &c.bogeys.0, false).unwrap_or(lead);
                let back = back_of(&*host, c.structure);
                let Some(mut pose) = pose::carriage_pose(back, lead, trail) else { continue };
                pose.position = lead_pos;
                let turns = tick::bogey_turns(g, c, pose.rotation, back);
                let changed = turns.len() != l.tr.sent_turns[k].len()
                    || turns.iter().zip(&l.tr.sent_turns[k]).any(|(a, b)| (a[0] - b[0]).abs() > 0.25 || (a[1] - b[1]).abs() > 0.25);
                if changed {
                    l.tr.sent_turns[k] = turns.clone();
                }
                poses.push((c.structure, pose, changed.then_some(turns)));
            }
        }
    });
    // The world's part.
    for (structure, pose, turns) in poses {
        let id = MovingStructureId::from_raw(structure);
        let _ = host.set_structure_pose(id, pose);
        if let Some(turns) = turns
            && let Some(info) = host.structure_info(id)
        {
            let mut data = info.data;
            pose::write_turns(&mut data, &turns);
            let _ = host.set_structure_data(id, data);
        }
    }
    // The carriages' actors, on the new poses (`CarriageContraptionEntity.tickActors`).
    let structures: Vec<u64> = trains.iter().flat_map(|t| t.structures()).collect();
    actors::tick(host, level, &structures);
    for e in effects {
        match e {
            Effect::Explode(at, power) => {
                let _ = level.explode(host, None, at, power, false, ExplosionInteraction::None, Default::default());
            }
        }
    }
    let reserved: Vec<(u128, u128)> = tick::RESERVED.with_borrow(|r| r.clone());
    {
        let mut groups = GROUPS.lock().unwrap();
        for (t, l) in trains.iter().zip(&live) {
            let mine: Vec<(u128, u128)> =
                reserved.iter().copied().filter(|(g, _)| l.saved.signal_blocks.contains_key(g)).collect();
            groups.insert(t.id, (l.saved.signal_blocks.keys().copied().collect(), l.saved.reserved.clone(), mine));
        }
    }
    for (t, l) in trains.iter().zip(&live) {
        match t.graph {
            Some(g) if !l.tr.placed.edges.is_empty() => occupancy::set(t.id, g, l.tr.placed.edges.clone()),
            _ => occupancy::clear(t.id),
        }
    }
    // `TrainStatus.tick`: queued lines go to the owner.
    for (t, l) in trains.iter().zip(live.iter_mut()) {
        if l.tr.status.queued.is_empty() {
            continue;
        }
        let Some(owner) = t.owner.and_then(|o| host.player(o)) else { continue };
        let head = Text::translate("create.train.status", vec![t.name.text()])
            .with_style(style(0xFFAA00));
        let _ = owner.tell(host, head);
        for line in std::mem::take(&mut l.tr.status.queued) {
            let _ = owner.tell(host, line);
        }
    }
    // Back into the world's trains.
    let ticked: Vec<(u128, f64)> = trains.iter().map(|t| t.id).zip(moved).collect();
    train::with_mut(&*host, |all| {
        for (mut t, l) in trains.into_iter().zip(live) {
            l.saved.write(&mut t.extra);
            let id = t.id;
            if let Some(slot) = all.get_mut(id) {
                *slot = t;
            }
            state::transient(id, |tr| *tr = l.tr);
        }
    });
    for h in &hooks {
        (h.after_move)(host, level, &ticked);
    }
    if level.game_time(&*host).unwrap_or(0) % 200 == 0 {
        let alive: BTreeSet<u128> = ids.into_iter().collect();
        state::retain(&alive);
        let carriages: BTreeSet<u64> = train::with(&*host, |t| t.trains.iter().flat_map(|t| t.structures()).collect());
        actors::retain(&carriages);
        GROUPS.lock().unwrap().retain(|id, _| alive.contains(id));
    }
}

// The test drive command.

/// Trains named `name`: its name without spaces (any case), the start of its id, or `all`.
fn named(host: &dyn ServerHost, name: &str) -> Vec<u128> {
    let want = name.to_lowercase();
    train::with(host, |t| {
        t.trains
            .iter()
            .filter(|t| {
                want == "all"
                    || t.name.plain().replace(' ', "").to_lowercase() == want
                    || crate::trains::graph::model::uuid_string(t.id).starts_with(&want)
            })
            .map(|t| t.id)
            .collect()
    })
}

fn command(host: &mut dyn ServerHost, event: &mut mod_api::RunModCommandEvent<'_>) -> Flow {
    let lits: Vec<&str> = event.command.literals.iter().map(String::as_str).collect();
    let rest = match lits.as_slice() {
        ["create" | "c", "train", rest @ ..] => rest.to_vec(),
        _ => return Flow::Continue,
    };
    let mut name = String::new();
    let mut number = None;
    for a in &event.command.arguments {
        match (&a.name[..], &a.value) {
            ("name", mod_api::CommandArgumentValue::String(s)) => name = s.clone(),
            ("mps", mod_api::CommandArgumentValue::Number(n)) => number = Some(*n),
            _ => {}
        }
    }
    let ids = named(&*host, &name);
    if ids.is_empty() {
        let _ = host.commands().feedback(Text::literal(format!("No train named {name}")));
        return Flow::Cancel;
    }
    for id in ids {
        if rest.first() == Some(&"speed")
            && let Some(mps) = number
        {
            let v = mps / 20.0;
            with_live(&*host, id, |t, live| {
                live.saved.test_speed = if mps == 0.0 && t.speed == 0.0 { None } else { Some(v) };
                live.saved.target_speed = v;
                if mps != 0.0 {
                    t.station = None;
                }
            });
        } else if rest.first() == Some(&"stop") {
            with_live(&*host, id, |_, live| {
                live.saved.test_speed = None;
                live.saved.target_speed = 0.0;
            });
        }
        if let Some(v) = view(&*host, id) {
            let pos = v.leading_pos.map_or("off track".to_owned(), |p| format!("{:.2} {:.2} {:.2}", p[0], p[1], p[2]));
            let line = format!(
                "Train {}: speed {:.2} m/s, target {:.2} m/s, {}{}front {}",
                v.name,
                v.speed * 20.0,
                v.target_speed * 20.0,
                if v.derailed { "derailed, " } else { "" },
                if v.blocked { "end of track, " } else { "" },
                pos
            );
            let _ = host.commands().feedback(Text::literal(line));
        }
    }
    Flow::Cancel
}

impl crate::features::Feature for Motion {
    fn name(&self) -> &'static str {
        "trains::motion"
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut mod_api::RegisterCommandsEvent<'_>) {
        for root in ["create", "c"] {
            event.commands.extend([
                mod_api::Command::op(&format!("{root} train <name:word> speed <mps:number>"), 2),
                mod_api::Command::op(&format!("{root} train <name:word> stop"), 2),
                mod_api::Command::op(&format!("{root} train <name:word>"), 2),
            ]);
        }
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut mod_api::RunModCommandEvent<'_>) -> Flow {
        command(host, event)
    }

    fn level_tick(&self, host: &mut dyn ServerHost, level: LevelRef) {
        level_tick(host, level);
    }

    fn client_tick(&self, host: &mut dyn ClientHost) {
        pose::client_tick(&*host);
    }
}

/// How a carried bogey draws (T3's bogey renderer asks): its yaw and pitch under the carriage
/// and its wheel angle, from the carried data (`HorizonCarriedBy`) and `pos` (where the block was
/// at assembly). None off a carriage.
pub fn carried_bogey(host: &dyn ClientHost, nbt: &Compound, pos: [i32; 3], kind: &str, partial: f32) -> Option<(f32, f32, f32)> {
    let structure = match nbt.get(&"HorizonCarriedBy".into()) {
        Some(Tag::Long(v)) => *v as u64,
        _ => return None,
    };
    Some(pose::carried_bogey(host, structure, pos, kind, partial))
}
