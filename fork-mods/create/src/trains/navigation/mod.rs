//! Navigation and running schedules. Package T7 of the Create-95 plan.
//!
//! Each level tick, before T4 moves the trains ([`motion::add_hooks`]), every train looks at its
//! conductors, runs its schedule (`ScheduleRuntime.tick`) and drives towards its destination
//! (`Navigation.tick`); after they moved, arrivals reach the schedule and long trips look for a
//! better path (`updateNavigationTarget`). Create's order in `Train.tick` is the same.
//!
//! - [`conductors`]: conductor seats and blaze burners, who sits where.
//! - [`search`]: `Navigation.search` / `findPathTo`.
//! - [`drive`]: `Navigation.tick` (signal scout, braking, station approach, signals).
//! - [`runtime`]: `ScheduleRuntime` with every instruction and condition's run half.
//! - [`stations`]: `GlobalStation`'s train reservations.
//! - [`display`]: `GlobalTrainDisplayData` for R3's boards ([`display::prepare`],
//!   [`display::station_summary`]).
//! - [`state`]: the saved keys (`Runtime`, `Navigation`) in the train's `extra`.
//!
//! Handing the schedule over: T8's `item::HANDOVER` is filled here (seats from C1's seat
//! entities, the runtime from [`runtime`]); an empty hand on a seated conductor takes it back or
//! continues a paused schedule (`ScheduleItemEntityInteraction`); a click on a carried blaze
//! burner conductor does all of it (`ConductorBlockInteractionBehavior`).

pub mod conductors;
pub mod display;
pub mod drive;
pub mod runtime;
pub mod search;
pub mod state;
pub mod stations;
pub mod status;

use std::collections::BTreeSet;
use std::sync::{Once, OnceLock};

use mod_api::{
    Compound, Flow, Hand, HostSide, InteractionResult, ItemKey, ItemStack, LevelRef, LivingRef, MovingStructureId,
    PlayerRef, Registrar, RegistrationContext, ServerHost, Tag, Text,
};

use drive::{Cx, MINE};
use runtime::{Env, Other};
use state::{Runtime, TICK_KEY};

use crate::fx;
use crate::trains::graph::model::PointType;
use crate::trains::motion::state::{self as mstate, Saved};
use crate::trains::motion::tick::Live;
use crate::trains::motion::{self, Hooks};
use crate::trains::schedule_ui::{item, schedule};
use crate::trains::station::train::{self, Train};

pub struct Navigation;

pub static FEATURE: Navigation = Navigation;

static SCHEDULE_ITEM: OnceLock<ItemKey> = OnceLock::new();
static HOOKS: Once = Once::new();

fn long(c: &Compound, k: &str) -> Option<i64> {
    match c.get(&k.into()) {
        Some(Tag::Long(v)) => Some(*v),
        _ => None,
    }
}

/// Loads train `id`, lets `f` work on it, and stores it again (its saved keys, T4's live state,
/// the port's memory). `level` is the train's level when known (for conditions). None when
/// there is no such train.
fn with_train<R>(host: &mut dyn ServerHost, id: u128, now: i64, f: impl FnOnce(&dyn ServerHost, &mut Cx<'_>) -> R) -> Option<R> {
    let mut t: Train = train::with(&*host, |ts| ts.get(id).cloned())?;
    conductors::update(host, &mut t);
    let mut live = Live { saved: Saved::read(&t.extra), tr: mstate::transient(id, std::mem::take) };
    let known = MINE.lock().unwrap().remove(&id);
    let fresh = known.as_ref().is_none_or(|m| Some(m.last_tick) != long(&t.extra, TICK_KEY));
    let mut mine = known.unwrap_or_default();
    let mut rt = Runtime::of(&t.extra);
    if fresh {
        // A world load (or the first look): the live navigation comes from the saved keys.
        let nav_tag = match t.extra.get(&state::NAV_KEY.into()) {
            Some(Tag::Compound(c)) => c.clone(),
            _ => Compound::new(),
        };
        let graph = t.graph;
        let (nav, extra) = crate::trains::graph::with(&*host, |rw| {
            state::read_nav(&nav_tag, |d| {
                graph.and_then(|g| rw.graph(g)).is_some_and(|g| g.points.get(&d).is_some_and(|p| p.kind == PointType::Station))
            })
        });
        live.tr.nav = nav;
        mine.extra = extra;
        mine.dest_before = live.tr.nav.destination;
        // Create keeps `targetSpeed` only in memory: a loaded train wants to stand still until
        // its navigation or a driver asks for speed again.
        if !crate::trains::driving::controls::driven(id) {
            live.saved.target_speed = 0.0;
        }
    }
    let h: &dyn ServerHost = &*host;
    let r = {
        let mut cx = Cx { t: &mut t, live: &mut live, mine: &mut mine, rt: &mut rt };
        f(h, &mut cx)
    };
    rt.put(&mut t.extra);
    t.extra.insert(state::NAV_KEY.into(), Tag::Compound(state::write_nav(&live.tr.nav, &mine.extra)));
    t.extra.insert(TICK_KEY.into(), Tag::Long(now));
    mine.last_tick = now;
    mine.dest_before = live.tr.nav.destination;
    live.saved.write(&mut t.extra);
    train::with_mut(&*host, |ts| {
        if let Some(slot) = ts.get_mut(id) {
            *slot = t;
        }
    });
    mstate::transient(id, |tr| *tr = live.tr);
    MINE.lock().unwrap().insert(id, mine);
    Some(r)
}

/// `getNavigationPenalty` and the other fields the searches read, of every train.
fn others(host: &dyn ServerHost) -> Vec<Other> {
    let all: Vec<Train> = train::with(host, |ts| ts.trains.clone());
    let mine = MINE.lock().unwrap();
    all.iter()
        .map(|t| {
            let rt = Runtime::of(&t.extra);
            let (manual, nav) = mstate::transient(t.id, |tr| (tr.manual_tick, tr.nav.clone()));
            let ticks_waiting = mine.get(&t.id).map_or(0, |m| m.extra.ticks_waiting_for_signal);
            let penalty = if manual {
                200
            } else if rt.schedule.is_none() || rt.paused {
                700
            } else if nav.waiting_for_signal.is_some() && ticks_waiting > 0 {
                50 + (ticks_waiting / 20).min(1000)
            } else if (nav.destination.is_none() || !(nav.distance_to_destination < 50.0)) && !(nav.distance_to_signal < 20.0) {
                25
            } else {
                50
            };
            let mut ends = Vec::new();
            if let (Some(f), Some(l)) = (t.carriages.first(), t.carriages.last()) {
                for p in [motion::tick::leading_point(f), motion::tick::trailing_point(l)] {
                    if let Some(n) = &p.nodes {
                        ends.push(n.clone());
                    }
                }
            }
            Other {
                id: t.id,
                graph: t.graph,
                penalty,
                ends,
                station: t.station,
                distance_to_destination: nav.distance_to_destination,
            }
        })
        .collect()
}

fn before_move(host: &mut dyn ServerHost, level: LevelRef, ids: &[u128]) {
    drive::forget_scouted();
    let now = level.game_time(&*host).unwrap_or(0);
    let snapshot = others(&*host);
    for &id in ids {
        with_train(host, id, now, |h, cx| {
            if cx.t.graph.is_none() {
                return;
            }
            // `startControlling`: a player at the controls pauses the schedule (T5 cancels the
            // navigation itself).
            if crate::trains::driving::controls::driven(id) && cx.rt.schedule.is_some() && !cx.rt.paused {
                cx.status("paused_for_manual", true, Vec::new());
                cx.rt.paused = true;
                cx.live.tr.nav.waiting_for_signal = None;
            }
            crate::trains::graph::with(h, |rw| {
                let env = Env { host: h, rw, level, others: &snapshot };
                runtime::tick(cx, &env);
                let g = cx.t.graph.and_then(|g| rw.graph(g));
                let distance_of = |t: u128| snapshot.iter().find(|o| o.id == t).map(|o| o.distance_to_destination);
                drive::tick(cx, rw, g, &distance_of);
            });
        });
    }
}

fn after_move(host: &mut dyn ServerHost, level: LevelRef, moved: &[(u128, f64)]) {
    let now = level.game_time(&*host).unwrap_or(0);
    let snapshot = others(&*host);
    for &(id, distance) in moved {
        with_train(host, id, now, |h, cx| {
            let before = cx.mine.dest_before;
            if cx.live.tr.nav.arrived.take().is_some() {
                // `arriveAt`: T4 stopped it and set its station.
                runtime::destination_reached(cx);
            } else if let Some(d) = before
                && cx.live.tr.nav.destination.is_none()
            {
                // T4 cancelled the navigation (end of track, crash, track gone).
                stations::cancel_reservation(d, cx.t.id);
                cx.transit_interrupted();
            }
            crate::trains::graph::with(h, |rw| {
                let g = cx.t.graph.and_then(|g| rw.graph(g));
                if drive::wants_refresh(cx, g, distance) {
                    let env = Env { host: h, rw, level, others: &snapshot };
                    if let Some(path) = runtime::start_current_instruction(cx, &env) {
                        cx.start_navigation(Some(path));
                    }
                }
            });
        });
    }
}

/// Every 100 ticks: the predictions of every running schedule (`GlobalTrainDisplayData.refresh`).
fn refresh_display(host: &dyn ServerHost) {
    let all: Vec<Train> = train::with(host, |ts| ts.trains.clone());
    let list = crate::trains::graph::with(host, |rw| {
        let name_of = |s: u128| rw.find_point(s).map(|(_, p)| runtime::station_name(p));
        let mut out = Vec::new();
        for t in &all {
            let rt = Runtime::of(&t.extra);
            if rt.paused || rt.schedule.is_none() || t.derailed || t.graph.is_none() {
                continue;
            }
            let nav = mstate::transient(t.id, |tr| tr.nav.clone());
            let started = MINE.lock().unwrap().get(&t.id).map_or(0.0, |m| m.extra.distance_started_at);
            let saved = Saved::read(&t.extra);
            let live = Live { saved: saved.clone(), tr: Default::default() };
            let info = display::TrainInfo {
                id: t.id,
                name: t.name.plain(),
                destination: nav.destination.and_then(|d| name_of(d)).map(|n| (n, nav.distance_to_destination, started)),
                current_station: t.station.and_then(|s| name_of(s)),
                throttle: saved.throttle,
                max_speed: live.max_speed(),
                max_turn_speed: live.max_turn_speed(),
            };
            out.extend(display::submit(&rt, &info));
        }
        out
    });
    display::refresh(list);
}

fn deny(host: &mut dyn ServerHost, player: PlayerRef, key: &str) {
    let _ = player.action_bar(host, Text::translate(format!("create.{key}"), Vec::new()));
    if let Some(level) = player.level(&*host) {
        fx::machines::deny_for(host, level, player.entity());
    }
}

fn confirm(host: &mut dyn ServerHost, player: PlayerRef) {
    if let (Some(level), Some(at)) = (player.level(&*host), player.entity().position(&*host)) {
        fx::play_at_block(host, level, fx::sounds::CONFIRM, at.map(|v| v.floor() as i32), 1.0, 1.0);
    }
}

fn pickup_sound(host: &mut dyn ServerHost, player: PlayerRef) {
    if let (Some(level), Some(at)) = (player.level(&*host), player.entity().position(&*host)) {
        let _ = level.play_sound(host, "minecraft:entity.item.pickup", at, mod_api::SoundSource::Players, 0.2, 1.0);
    }
}

/// The schedule item for a returned schedule (`returnSchedule`).
fn schedule_stack(tag: Compound) -> Option<ItemStack> {
    let key = *SCHEDULE_ITEM.get()?;
    let mut stack = ItemStack::new(key, 1)?;
    let mut patch = Compound::new();
    patch.insert(schedule::COMPONENT.into(), Tag::Compound(tag));
    let _ = stack.apply_components(&patch);
    Some(stack)
}

fn game_time(host: &dyn ServerHost) -> i64 {
    host.level("minecraft:overworld").and_then(|l| l.game_time(host)).unwrap_or(0)
}

/// The take-back half of `ScheduleItemEntityInteraction` and `ConductorBlockInteractionBehavior`
/// on a train that has a schedule: continue a paused one, refuse a full hand, else hand it back.
/// `put` puts the returned stack where it goes (the inventory or the hand).
fn take_back(host: &mut dyn ServerHost, player: PlayerRef, train: u128, held_empty: bool, put: impl FnOnce(&mut dyn ServerHost, ItemStack)) {
    let now = game_time(&*host);
    let rt = train::with(&*host, |ts| ts.get(train).map(|t| Runtime::of(&t.extra))).unwrap_or_default();
    if rt.paused && !rt.completed {
        with_train(host, train, now, |_, cx| cx.rt.paused = false);
        confirm(host, player);
        let _ = player.action_bar(host, Text::translate("create.schedule.continued", Vec::new()));
        return;
    }
    if !held_empty {
        deny(host, player, "schedule.remove_with_empty_hand");
        return;
    }
    pickup_sound(host, player);
    let key = if rt.auto { "create.schedule.auto_removed_from_train" } else { "create.schedule.removed_from_train" };
    let _ = player.action_bar(host, Text::translate(key, Vec::new()));
    let returned = with_train(host, train, now, |_, cx| runtime::return_schedule(cx)).flatten().flatten();
    if let Some(stack) = returned.and_then(schedule_stack) {
        put(host, stack);
    }
}

/// `ScheduleItemEntityInteraction`'s second half: an empty main hand (or any non-schedule item)
/// on a seated conductor of a train with a schedule.
fn entity_interact(host: &mut dyn ServerHost, event: &mod_api::EntityInteractEvent<'_>) -> Option<InteractionResult> {
    let player = host.players().acting_player()?;
    if player.is_spectator(&*host).unwrap_or(false) || event.hand == Hand::Off {
        return None;
    }
    if event.stack.is_some_and(|s| s.count() > 0 && s.item().id(&*host) == schedule::ITEM) {
        return None;
    }
    let (train, sid, seat) = conductors::seat_of(&*host, event.entity)?;
    let has = train::with(&*host, |ts| ts.get(train).is_some_and(|t| Runtime::of(&t.extra).schedule.is_some()));
    if !has || !conductors::is_conductor_seat(sid, seat) {
        return None;
    }
    let empty = event.stack.is_none_or(|s| s.count() == 0);
    take_back(host, player, train, empty, |host, stack| {
        let _ = player.give_stack(host, stack);
    });
    Some(InteractionResult::Success)
}

/// `ConductorBlockInteractionBehavior.handlePlayerInteraction` on a carried blaze burner.
fn blaze_click(host: &mut dyn ServerHost, player: PlayerRef, sid: MovingStructureId, local: [i32; 3]) -> bool {
    if !conductors::is_blaze_conductor(host, sid.raw(), local) {
        return false;
    }
    let Some(train) = train::with(&*host, |ts| ts.of_structure(sid.raw()).map(|(t, _)| t.id)) else { return false };
    let living = LivingRef::new(player.entity());
    let held = living.hand_item(&*host, Hand::Main).filter(|s| s.count() > 0);
    let rt = train::with(&*host, |ts| ts.get(train).map(|t| Runtime::of(&t.extra))).unwrap_or_default();
    if rt.schedule.is_some() {
        take_back(host, player, train, held.is_none(), |host, stack| {
            let _ = LivingRef::new(player.entity()).set_hand_item(host, Hand::Main, Some(stack));
        });
        return true;
    }
    let Some(held) = held.filter(|s| s.item().id(&*host) == schedule::ITEM) else { return true };
    let components = held.components().map(|c| c.as_nbt().clone());
    let Some(s) = schedule::Schedule::of_components(components.as_ref()) else { return false };
    if s.entries.is_empty() {
        deny(host, player, "schedule.no_stops");
        return true;
    }
    let now = game_time(&*host);
    with_train(host, train, now, |_, cx| runtime::set_schedule(cx, s, false));
    confirm(host, player);
    let msg = schedule::colored(Text::translate("create.schedule.applied_to_train", Vec::new()), schedule::GREEN);
    let _ = player.action_bar(host, msg);
    let rest = held.clone().shrink(1);
    let _ = living.set_hand_item(host, Hand::Main, rest);
    true
}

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

/// `/c nav <train>`: the schedule's state, for checks.
fn command(host: &mut dyn ServerHost, event: &mut mod_api::RunModCommandEvent<'_>) -> Flow {
    let lits: Vec<&str> = event.command.literals.iter().map(String::as_str).collect();
    if !matches!(lits.as_slice(), ["create" | "c", "nav"]) {
        return Flow::Continue;
    }
    let mut name = String::new();
    for a in &event.command.arguments {
        if let ("name", mod_api::CommandArgumentValue::String(s)) = (&a.name[..], &a.value) {
            name = s.clone();
        }
    }
    let ids = named(&*host, &name);
    if ids.is_empty() {
        let _ = host.commands().feedback(Text::literal(format!("No train named {name}")));
        return Flow::Cancel;
    }
    for id in ids {
        let Some(t) = train::with(&*host, |ts| ts.get(id).cloned()) else { continue };
        let rt = Runtime::of(&t.extra);
        let nav = mstate::transient(id, |tr| tr.nav.clone());
        let name_of = |s: u128| {
            crate::trains::graph::with(&*host, |rw| rw.find_point(s).map(|(_, p)| runtime::station_name(p)))
                .unwrap_or_else(|| "?".into())
        };
        let line = format!(
            "Nav {}: schedule {}, entry {}, state {:?}, paused {}, arrivals {}, station {}, destination {} ({:.1} blocks), signal {}, conductors {}/{}, speed {:.2} m/s, derailed {}",
            t.name.plain(),
            rt.schedule.as_ref().map_or(0, |s| s.entries.len()),
            rt.current_entry,
            rt.state,
            rt.paused,
            rt.arrivals,
            t.station.map_or("none".into(), name_of),
            nav.destination.map_or("none".into(), name_of),
            nav.distance_to_destination,
            if nav.waiting_for_signal.is_some() { "waiting" } else { "clear" },
            conductors::forward(&t),
            conductors::backward(&t),
            t.speed * 20.0,
            t.derailed,
        );
        let _ = host.commands().feedback(Text::literal(line));
    }
    let preds = display::prepare("*", 8);
    if !preds.is_empty() {
        let text: Vec<String> =
            preds.iter().map(|p| format!("{} -> {} in {}t ({})", p.train_name, p.destination, p.ticks, p.title)).collect();
        let _ = host.commands().feedback(Text::literal(format!("Board: {}", text.join("; "))));
    }
    Flow::Cancel
}

impl crate::features::Feature for Navigation {
    fn name(&self) -> &'static str {
        "trains::navigation"
    }

    fn register(&self, registrar: &mut dyn Registrar, _context: &RegistrationContext) {
        let _ = SCHEDULE_ITEM.set(registrar.item_key(schedule::ITEM));
        HOOKS.call_once(|| motion::add_hooks(Hooks { before_move, after_move }));
        // `Navigation.tick` drives every destination now, the driver's too: T5's stand-in stops.
        crate::trains::driving::set_navigation_drives(true);
        let _ = item::HANDOVER.set(item::Handover {
            seat: |host, entity| {
                let (train, sid, seat) = conductors::seat_of(host, entity)?;
                Some((train, conductors::is_conductor_seat(sid, seat)))
            },
            has_schedule: |host, train| {
                train::with(host, |ts| ts.get(train).is_some_and(|t| Runtime::of(&t.extra).schedule.is_some()))
            },
            set_schedule: |host, train, s| {
                let now = game_time(&*host);
                with_train(host, train, now, |_, cx| runtime::set_schedule(cx, s, false));
            },
        });
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut mod_api::RegisterCommandsEvent<'_>) {
        for root in ["create", "c"] {
            event.commands.push(mod_api::Command::op(&format!("{root} nav <name:word>"), 2));
        }
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut mod_api::RunModCommandEvent<'_>) -> Flow {
        command(host, event)
    }

    /// After the railway's tick (T6, earlier in the feature order): the scouts' reservations
    /// again, the display data every 100 ticks, and forgetting trains that went.
    fn level_tick(&self, host: &mut dyn ServerHost, level: LevelRef) {
        // F6: train status and observed train names for display links.
        status::feed(&*host, level);
        if level.dimension_id() != "minecraft:overworld" {
            return;
        }
        crate::trains::graph::with(&*host, drive::redo_scouted);
        let now = level.game_time(&*host).unwrap_or(0);
        if now % 100 == 0 {
            refresh_display(&*host);
        }
        if now % 200 == 0 {
            let alive: BTreeSet<u128> = train::with(&*host, |ts| ts.trains.iter().map(|t| t.id).collect());
            MINE.lock().unwrap().retain(|id, _| alive.contains(id));
            stations::retain(&alive);
        }
    }

    fn entity_interact(&self, host: HostSide, event: &mut mod_api::EntityInteractEvent<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Server(h) => entity_interact(h, event),
            HostSide::Client(_) => None,
        }
    }

    fn structure_targets(&self, data: &Compound) -> Vec<[i32; 3]> {
        conductors::blazes_of(data)
    }

    fn structure_click(&self, host: &mut dyn ServerHost, player: PlayerRef, structure: MovingStructureId, local: [i32; 3]) -> bool {
        blaze_click(host, player, structure, local)
    }
}
