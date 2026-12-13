//! The nozzle (`kinetics/fan/NozzleBlock`, `NozzleBlockEntity`): on the face of an encased fan
//! it spreads the fan's air out in every direction.
//!
//! - Its range is the fan's reach (`getMaxDistance`) while the fan turns, else 0.
//! - Pushing (the fan blows out through it), entities within the range are pushed away from its
//!   centre by `(range - distance) * factor` a tick; pulling, they are drawn in, except within 1.5
//!   blocks. The factor is 1/128 for items and 1/32 for the rest.
//! - Every 5 ticks (`lazyTick`) it picks the entities in a box `range` wide that see its centre;
//!   sneaking entities, creative players and entities out of range drop out.
//! - Pulling more than 256 entities, it explodes (power 2, no block damage) and removes them.
//!
//! Differences: the client's poof particles aren't drawn; players are pushed by the server, as
//! the fan pushes them in this port.

use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockEntityTicksEvent, BlockPart, ClipBlock, ClipFluid, EntityRef,
    ExplosionInteraction, Host, LevelRef, ServerHost,
};

use crate::kinetics::geometry::Dir;
use crate::kinetics::world as kw;

/// The entities each nozzle pushes (`pushingEntities`), by dimension and position.
static PUSHING: Mutex<Option<HashMap<(String, [i32; 3]), Vec<EntityRef>>>> = Mutex::new(None);

pub fn register(registrar: &mut dyn mod_api::Registrar) {
    let ty = registrar.block_entity_type("nozzle").blocks(&["nozzle"]).build();
    let attached = registrar.block_entity_part(&ty, NozzleEntity);
    debug_assert!(attached.is_ok(), "nozzle: {attached:?}");
}

/// `calcRange`: the fan behind the nozzle, its reach and whether it pushes.
fn range(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> (f32, bool) {
    let Some(facing) = level.block_property(host, pos, "facing").and_then(|f| Dir::parse(&f)) else {
        return (0.0, false);
    };
    let n = facing.opposite().normal();
    let fan = [pos[0] + n[0], pos[1] + n[1], pos[2] + n[2]];
    let id = level.block_state(host, fan).and_then(|s| host.block_state_string(s));
    if !id.is_some_and(|s| s.starts_with("create:encased_fan")) {
        return (0.0, false);
    }
    let Some(fan_facing) = level.block_property(host, fan, "facing").and_then(|f| Dir::parse(&f)) else {
        return (0.0, false);
    };
    let speed = host.block_entity(level, fan).and_then(|e| e.data(host)).map_or(0.0, |d| kw::get_f32(&d, kw::SPEED));
    if speed == 0.0 {
        return (0.0, false);
    }
    // `getAirFlowDirection() == getAirflowOriginSide()`: the air leaves through the fan's face.
    let pushing = kw::to_direction(speed, fan_facing) > 0.0;
    (crate::processing::fan::reach(speed) as f32, pushing)
}

fn sees(host: &dyn Host, level: LevelRef, pos: [i32; 3], from: [f64; 3], centre: [f64; 3]) -> bool {
    level.clip(host, from, centre, ClipBlock::Collider, ClipFluid::None).is_none_or(|h| h.block == pos)
}

/// Whether an entity is left alone: sneaking or a creative player (Create: creative flying).
fn exempt(host: &mut dyn ServerHost, entity: EntityRef) -> bool {
    if entity.is_shift_key_down(&*host).unwrap_or(false) {
        return true;
    }
    entity.uuid(host).and_then(|u| host.player(u)).is_some_and(|p| p.is_creative(&*host) == Some(true))
}

fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>().sqrt()
}

fn tick(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    let dim = level.dimension_id().to_string();
    let (range, pushing) = range(&*host, level, pos);
    let mut guard = PUSHING.lock().unwrap();
    let all = guard.get_or_insert_with(HashMap::new);
    let key = (dim, pos);
    if range == 0.0 {
        all.remove(&key);
        return;
    }
    let centre = pos.map(|v| f64::from(v) + 0.5);
    let list = all.entry(key.clone()).or_default();
    let now = level.game_time(&*host).unwrap_or_default();
    // `lazyTick`, every 5 ticks.
    if now % 5 == 0 {
        let half = f64::from(range / 2.0);
        let lo = centre.map(|v| v - half);
        let hi = centre.map(|v| v + half);
        for entity in level.entities_in(&*host, lo, hi).unwrap_or_default() {
            let Some(at) = entity.position(&*host) else { continue };
            if distance(at, centre) > f64::from(range) || exempt(host, entity) {
                continue;
            }
            if !sees(&*host, level, pos, at, centre) {
                list.retain(|e| *e != entity);
            } else if !list.contains(&entity) {
                list.push(entity);
            }
        }
        list.retain(|e| e.position(&*host).is_some());
        if !pushing && list.len() > 256 {
            let _ = level.explode(host, None, centre, 2.0, false, ExplosionInteraction::None, Default::default());
            for e in list.drain(..) {
                let _ = e.discard(host);
            }
        }
    }
    let mut kept = Vec::with_capacity(list.len());
    for &entity in list.iter() {
        let Some(at) = entity.position(&*host) else { continue };
        let diff = [0, 1, 2].map(|i| at[i] - centre[i]);
        let d = distance(at, centre);
        if d > f64::from(range) || exempt(host, entity) {
            continue;
        }
        kept.push(entity);
        if !pushing && d < 1.5 {
            continue;
        }
        let item = entity.kind(&*host).map(|k| k.id(&*host)).is_some_and(|id| id == "minecraft:item");
        let factor = if item { 0.0078125 } else { 0.03125 };
        let scale = (f64::from(range) - d) * if pushing { 1.0 } else { -1.0 } * factor / d.max(1e-4);
        let _ = entity.push(host, diff.map(|v| v * scale));
        let _ = entity.set_fall_distance(host, 0.0);
    }
    *list = kept;
}

struct NozzleEntity;

#[mod_api::horizon_part]
impl BlockPart for NozzleEntity {}

#[mod_api::horizon_part]
impl BlockEntityPart for NozzleEntity {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        *event.reply = mod_api::BlockEntityTickReply::Unchanged;
        let Some(level) = host.level(host.dimension()) else { return };
        tick(host, level, event.pos);
    }
}
