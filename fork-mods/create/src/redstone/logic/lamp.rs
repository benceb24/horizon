//! The rose quartz lamp (`RoseQuartzLampBlock`).
//!
//! Lamps touching each other (within 16 blocks, Manhattan) make a cluster, and one lamp of it
//! glows and powers at a time: a lamp that newly receives a signal takes over (`POWERED`,
//! `POWERING`, `ACTIVATE`) and every other lamp of its cluster stops powering; a tick later each
//! settles (`POWERING` follows `ACTIVATE`) and tells its neighbours. Losing the signal only clears
//! `POWERED`: the lamp keeps glowing until another takes over. It doesn't carry a signal through
//! (`shouldCheckWeakPower`), gives a comparator behind a column of lamps the distance to the
//! powering one, and a wrench toggles it (`getRotatedBlockState` cycles `POWERING`). Its light is
//! declared by `powering` (`tools/decl/q6.py`).
//!
//! Block hooks can't set blocks there (`neighbor_changed` has no writing level), so the change is
//! queued and done in the level tick of the same game tick; the one-tick settle is a queue of its
//! own, by game time.

use std::collections::{HashSet, VecDeque};
use std::sync::Mutex;

use mod_api::{BlockPart, BlockState, BlockUpdateFlags, Flow, InteractionResult, LevelHost, LevelRef, NeighbourUpdate, ServerHost};

use super::{face_dir, pos_of};
use crate::kinetics::geometry::Dir;
use crate::redstone::state;

pub const ID: &str = "create:rose_quartz_lamp";

type At = (String, [i32; 3]);

/// Lamps whose input changed (`neighborChanged`).
static CHANGED: Mutex<Vec<At>> = Mutex::new(Vec::new());
/// Lamps just placed (`getStateForPlacement` reads the signal: the placement hook can't).
static PLACED: Mutex<Vec<At>> = Mutex::new(Vec::new());
/// Scheduled settles (`scheduleActivation`): dimension, position, due game time.
static TICKS: Mutex<Vec<(String, [i32; 3], i64)>> = Mutex::new(Vec::new());

fn offset(p: [i32; 3], d: Dir) -> [i32; 3] {
    let n = d.normal();
    [p[0] + n[0], p[1] + n[1], p[2] + n[2]]
}

fn on(level: &dyn LevelHost, s: BlockState, key: &str) -> bool {
    state::lprop(level, s, key).as_deref() == Some("true")
}

/// `getDistanceToPowered`: 15 for a powering lamp at `pos`, one less for each lamp further along
/// `column`; 0 past a gap.
fn distance_to_powered(level: &dyn LevelHost, pos: [i32; 3], column: Dir) -> i32 {
    let mut p = pos;
    for power in (1..=15).rev() {
        let Some(s) = level.block_state(p).filter(|s| level.state_block(*s) == Some(ID)) else { return 0 };
        if on(level, s, "powering") {
            return power;
        }
        p = offset(p, column);
    }
    0
}

pub struct LampPart {
    pub key: mod_api::BlockKey,
}

#[mod_api::horizon_part]
impl BlockPart for LampPart {
    fn is_signal_source(&self, _level: &dyn LevelHost, event: &mut mod_api::IsSignalSourceEvent) {
        event.source = true;
    }

    /// `getSignal` (weak only): none into another lamp, the distance into a comparator, else 15
    /// while powering.
    fn block_signal(&self, level: &dyn LevelHost, event: &mut mod_api::BlockSignalEvent) {
        if event.direct {
            event.signal = 0;
            return;
        }
        // `event.face` points from the lamp to the block asking: Create's `side` is its opposite.
        let side = face_dir(event.face).opposite();
        let pos = pos_of(event.pos);
        let to = offset(pos, side.opposite());
        let to_block = level.block_state(to).and_then(|s| level.state_block(s).map(str::to_owned));
        event.signal = match to_block.as_deref() {
            Some(ID) => 0,
            Some("minecraft:comparator") => distance_to_powered(level, pos, side),
            _ if on(level, event.state, "powering") => 15,
            _ => 0,
        };
    }

    fn should_check_weak_power(&self, _level: &dyn LevelHost, event: &mut mod_api::ShouldCheckWeakPowerEvent) {
        event.check = false;
    }

    fn neighbor_changed(&self, level: &mut dyn mod_api::LevelTicksHost, event: &mut mod_api::NeighborChangedEvent) {
        let pos = pos_of(event.pos);
        if on(level, event.state, "powered") != level.has_neighbor_signal(pos) {
            CHANGED.lock().unwrap().push((event.dimension.key().id().to_owned(), pos));
        }
    }

    /// `tick`: `POWERING` follows `ACTIVATE`, which clears; the neighbours hear it (in the level
    /// tick, which can tell them).
    fn tick_block(&self, level: &mut dyn mod_api::LevelWriteHost, event: &mut mod_api::TickBlockEvent) -> Flow {
        settle(level, event.state, pos_of(event.pos));
        Flow::Cancel
    }

    /// The wrench (`IWrenchable.onWrenched`): the port's generic Create block part isn't on lamps.
    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut mod_api::UseItemOnEvent<'_>) -> Option<InteractionResult> {
        if !event.click.stack.is_some_and(|s| s.item().id(&*host) == "create:wrench") {
            return None;
        }
        wrench(host, event.click)
    }

    fn on_block_state_change(&self, level: mod_api::LevelSide, event: &mut mod_api::OnBlockStateChangeEvent) {
        let mod_api::LevelSide::Server(level) = level else { return };
        if event.predicted || level.state_block(event.old) == level.state_block(event.new) {
            return;
        }
        if level.state_block(event.new) == Some(ID) {
            PLACED.lock().unwrap().push((event.dimension.key().id().to_owned(), pos_of(event.pos)));
        }
    }
}

fn settle(level: &mut dyn mod_api::LevelWriteHost, s: BlockState, pos: [i32; 3]) {
    let was = on(level, s, "powering");
    let should = on(level, s, "activate");
    if was || should {
        let t = level.state_with_property(s, "activate", "false");
        let t = t.and_then(|t| level.state_with_property(t, "powering", if should { "true" } else { "false" }));
        if let Some(t) = t {
            let _ = level.set_block(pos, t, BlockUpdateFlags::CLIENTS);
        }
    }
}

/// `forEachInCluster`: the lamps joined to `pos` through lamps, within 16 blocks (Manhattan), in
/// Create's breadth-first order (not `pos` itself unless it is reached again).
fn cluster(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> Vec<[i32; 3]> {
    let mut frontier = VecDeque::from([pos]);
    let mut visited = HashSet::from([pos]);
    let mut out = Vec::new();
    while let Some(p) = frontier.pop_front() {
        for d in Dir::ALL {
            let c = offset(p, d);
            let manhattan = (c[0] - pos[0]).abs() + (c[1] - pos[1]).abs() + (c[2] - pos[2]).abs();
            if manhattan > 16 || !visited.insert(c) {
                continue;
            }
            if level.block(host, c).is_some_and(|b| b.id(host) == ID) {
                out.push(c);
                frontier.push_back(c);
            }
        }
    }
    out
}

fn set_props(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], props: &[(&str, bool)]) -> Option<BlockState> {
    let mut s = level.block_state(&*host, pos)?;
    for (k, v) in props {
        s = state::with_bool(&*host, s, k, *v)?;
    }
    let _ = level.set_block(host, pos, s, BlockUpdateFlags::CLIENTS);
    Some(s)
}

fn schedule(dim: &str, pos: [i32; 3], now: i64) {
    let mut t = TICKS.lock().unwrap();
    if !t.iter().any(|(d, p, _)| d == dim && *p == pos) {
        t.push((dim.to_owned(), pos, now + 1));
    }
}

fn update_neighbours(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    if let Some(s) = level.block_state(&*host, pos) {
        let _ = level.update_neighbors(host, pos, s, NeighbourUpdate::Neighbours);
    }
}

fn take_mine<T>(m: &Mutex<Vec<T>>, dim: &str, of: impl Fn(&T) -> &str) -> Vec<T> {
    let mut v = m.lock().unwrap();
    let (mine, rest): (Vec<T>, Vec<T>) = v.drain(..).partition(|e| of(e) == dim);
    *v = rest;
    mine
}

/// `neighborChanged` and the scheduled settles, with the server.
pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef) {
    let dim = level.dimension_id().to_owned();
    let now = level.game_time(&*host).unwrap_or(0);
    for (_, pos) in take_mine(&PLACED, &dim, |e| &e.0) {
        if level.block(&*host, pos).is_none_or(|b| b.id(&*host) != ID) {
            continue;
        }
        let powered = level.has_neighbor_signal(&*host, pos);
        let _ = set_props(host, level, pos, &[("powered", powered)]);
    }
    for (_, pos) in take_mine(&CHANGED, &dim, |e| &e.0) {
        let Some(s) = level.block_state(&*host, pos).filter(|_| level.block(&*host, pos).is_some_and(|b| b.id(&*host) == ID)) else {
            continue;
        };
        let powered = state::prop(&*host, s, "powered").as_deref() == Some("true");
        if powered == level.has_neighbor_signal(&*host, pos) {
            continue;
        }
        if powered {
            let _ = set_props(host, level, pos, &[("powered", false)]);
            continue;
        }
        for c in cluster(&*host, level, pos) {
            let _ = set_props(host, level, c, &[("powering", false)]);
            schedule(&dim, c, now);
        }
        let _ = set_props(host, level, pos, &[("powered", true), ("powering", true), ("activate", true)]);
        update_neighbours(host, level, pos);
        schedule(&dim, pos, now);
    }
    let due: Vec<_> = {
        let mut t = TICKS.lock().unwrap();
        let (due, rest): (Vec<_>, Vec<_>) = t.drain(..).partition(|(d, _, at)| *d == dim && *at <= now);
        *t = rest;
        due
    };
    for (_, pos, _) in due {
        let Some(s) = level.block_state(&*host, pos).filter(|_| level.block(&*host, pos).is_some_and(|b| b.id(&*host) == ID)) else {
            continue;
        };
        let was = state::prop(&*host, s, "powering").as_deref() == Some("true");
        let should = state::prop(&*host, s, "activate").as_deref() == Some("true");
        if was || should {
            let _ = set_props(host, level, pos, &[("activate", false), ("powering", should)]);
        }
        update_neighbours(host, level, pos);
    }
}

/// `onWrenched`: the wrench toggles `POWERING`, and the whole cluster tells its neighbours.
pub fn wrench(host: &mut dyn ServerHost, click: &mod_api::BlockClick<'_>) -> Option<InteractionResult> {
    if crate::wrench::sneaking(&*host, click.player_entity_id) {
        return None;
    }
    let level = host.level(click.dimension.key().id())?;
    let pos = click.pos;
    if level.block(&*host, pos)?.id(&*host) != ID {
        return None;
    }
    let s = level.block_state(&*host, pos)?;
    let powering = state::prop(&*host, s, "powering").as_deref() == Some("true");
    let t = state::with_bool(&*host, s, "powering", !powering)?;
    let _ = level.set_block(host, pos, t, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
    crate::fx::machines::wrench_rotate(host, level, pos);
    for c in cluster(&*host, level, pos) {
        update_neighbours(host, level, c);
    }
    Some(InteractionResult::Success)
}
