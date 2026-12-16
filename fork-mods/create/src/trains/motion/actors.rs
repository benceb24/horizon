//! Actors on carriages (`CarriageContraptionEntity.tickContraption` → `tickActors`, then
//! `carriage.stalled = isStalled()`): drills, saws, harvesters, ploughs, deployers and portable
//! storage interfaces a carriage carries work as on any contraption, through
//! `contraptions::actors` ([`crate::contraptions::actors::tick_carriage`]).
//!
//! They run after the level's trains moved and were posed, on the new pose, as Create's carriage
//! entities tick after `GlobalRailwayManager.tick`. A carriage an actor stalls holds its train the
//! next tick (`Train.tick`: `speedBeforeStall`). Only carriages in loaded chunks tick (Create has
//! no carriage entity elsewhere), and only those that carry an actor do any work.
//!
//! The actors' contexts live in memory, by carriage structure, as `contraptions::cart` keeps a
//! cart's: after a reload a carriage takes its actors up again.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

use mod_api::{Compound, LevelRef, MovingStructureId, ServerHost, Tag};

use crate::contraptions::actors;

/// Each carriage's controller data (`STRUCTURE`, actors, storage), by structure.
static STATE: Mutex<BTreeMap<u64, Compound>> = Mutex::new(BTreeMap::new());
/// Carriages whose actors stalled them on their last tick.
static STALLED: Mutex<BTreeSet<u64>> = Mutex::new(BTreeSet::new());

/// Forgets the carriages' actor state when the world closes (`motion::forget`).
pub fn forget() {
    STATE.lock().unwrap().clear();
    STALLED.lock().unwrap().clear();
}

/// Whether a carriage of `structures` was stalled by its actors last tick (`carriage.stalled`).
pub fn stalled(structures: impl IntoIterator<Item = u64>) -> bool {
    let s = STALLED.lock().unwrap();
    structures.into_iter().any(|id| s.contains(&id))
}

/// Ticks the actors of carriages `structures` (this level's trains' carriages).
pub fn tick(host: &mut dyn ServerHost, level: LevelRef, structures: &[u64]) {
    let mut stalled = BTreeSet::new();
    for &raw in structures {
        let sid = MovingStructureId::from_raw(raw);
        let Some(info) = host.structure_info(sid) else { continue };
        // `Carriage.DimensionalCarriageEntity`: no entity, no actors.
        let at = info.pose.position.map(|v| v.floor() as i32);
        if !level.is_loaded(&*host, at) {
            continue;
        }
        let mut state = STATE.lock().unwrap().remove(&raw).unwrap_or_default();
        if !state.contains_key(&actors::ACTORS.into()) {
            state.insert(crate::contraptions::STRUCTURE.into(), Tag::Long(raw as i64));
            actors::start(host, sid, &mut state);
        }
        if actors::tick_carriage(host, level, &mut state) {
            stalled.insert(raw);
        }
        STATE.lock().unwrap().insert(raw, state);
    }
    let mut s = STALLED.lock().unwrap();
    s.retain(|id| !structures.contains(id));
    s.extend(stalled);
}

/// Forgets carriages that are no longer any train's.
pub fn retain(alive: &BTreeSet<u64>) {
    STATE.lock().unwrap().retain(|id, _| alive.contains(id));
    STALLED.lock().unwrap().retain(|id| alive.contains(id));
}
