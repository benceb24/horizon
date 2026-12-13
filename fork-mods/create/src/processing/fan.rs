//! The encased fan's bulk processing (`AirCurrent`, `FanProcessing`).
//!
//! A turning fan's current lies on its facing side for `lerp(min(|rpm| / 256, 1), 3, 20)` blocks,
//! up to the first block that stops air; it pushes entities away (or pulls them in, by the
//! speed's sign) every tick. A catalyst in
//! the current (`FanProcessingType.parseAt`) sets what the air does from there on: water washes
//! (`create:splashing`), fire or a lit campfire smokes (`minecraft:smoking`), lava or a burning
//! blaze burner blasts (`minecraft:blasting`, else smelting), soul fire haunts (`create:haunting`).
//! A dropped stack in a processing stretch is converted whole after
//! `150 * ((count - 1) / 16 + 1) + 1` ticks (`fanProcessingTime`).

use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::{ItemStack, LevelRef, ServerHost};

use crate::kinetics::geometry::Dir;

use super::items::{self, HostTags, Rng};
use super::recipes::Book;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Splashing,
    Smoking,
    Blasting,
    Haunting,
}

impl Kind {
    fn recipe_types(self) -> &'static [&'static str] {
        match self {
            Kind::Splashing => &["create:splashing"],
            Kind::Smoking => &["minecraft:smoking"],
            Kind::Blasting => &["minecraft:blasting", "minecraft:smelting"],
            Kind::Haunting => &["create:haunting"],
        }
    }
}

/// How far the air reaches at `speed` rpm (`getMaxDistance`).
pub fn reach(speed: f32) -> i32 {
    let f = (speed.abs() / 256.0).min(1.0);
    (3.0 + f * 17.0) as i32
}

/// The scan interval: entities are looked at every this many ticks, their timers counted down by
/// as much.
pub const STEP: i32 = 5;

/// Per dropped stack (by entity UUID), ticks left until it is processed.
#[derive(Default)]
pub struct Timers(Mutex<HashMap<u128, i32>>);

fn catalyst(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> Option<Kind> {
    let block = level.block(host, pos)?.id(host);
    match block.as_str() {
        "minecraft:water" | "minecraft:bubble_column" => return Some(Kind::Splashing),
        "minecraft:lava" => return Some(Kind::Blasting),
        "minecraft:fire" => return Some(Kind::Smoking),
        "minecraft:soul_fire" => return Some(Kind::Haunting),
        "minecraft:campfire" | "minecraft:soul_campfire" => {
            if level.block_property(host, pos, "lit").as_deref() == Some("true") {
                return Some(if block == "minecraft:campfire" {
                    Kind::Smoking
                } else {
                    Kind::Haunting
                });
            }
        }
        // `BlastingType` / `SmokingType.isValidAt`: a burner blasts from fading up and smokes
        // while smouldering; a lit burner smokes with a regular flame, haunts with a soul one.
        "create:blaze_burner" => {
            use super::burner::HeatLevel as H;
            let heat = level
                .block_property(host, pos, "blaze")
                .map(|b| H::parse(&b))
                .unwrap_or(H::None);
            return match heat {
                H::Smouldering => Some(Kind::Smoking),
                H::Fading | H::Kindled | H::Seething => Some(Kind::Blasting),
                H::None => None,
            };
        }
        "create:lit_blaze_burner" => {
            return Some(
                if level.block_property(host, pos, "flame_type").as_deref() == Some("soul") {
                    Kind::Haunting
                } else {
                    Kind::Smoking
                },
            );
        }
        _ => {}
    }
    // `SplashingType.isValidAt`: water in the block (`getFluidState().is(WATER)`): waterlogged
    // stairs, slabs, leaves...
    if level.block_property(host, pos, "waterlogged").as_deref() == Some("true") {
        return Some(Kind::Splashing);
    }
    None
}

/// Whether air passes the block at `pos`.
fn passes(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> bool {
    let Some(state) = level.block_state(host, pos) else {
        return false;
    };
    // `AirCurrent.getFlowLimit`: `#create:fan_transparent` blocks never stop it.
    if level
        .block(host, pos)
        .is_some_and(|b| host.block_in_tag(b, "create:fan_transparent") == Some(true))
    {
        return true;
    }
    let shape = level
        .block_shape(host, state, pos, mod_api::BlockShapeKind::Collision)
        .unwrap_or_default();
    // A full cube stops the air; anything thinner lets it by, as `AirCurrent.getFlowLimit`.
    !shape.iter().any(|b| {
        b[0] <= 0.0 && b[1] <= 0.0 && b[2] <= 0.0 && b[3] >= 1.0 && b[4] >= 1.0 && b[5] >= 1.0
    })
}

/// The air current in front of a fan at `pos` facing `facing` (`AirCurrent.rebuild`): it always
/// lies on the facing side, up to the first block that stops air. Pushing, a catalyst sets the air
/// from it outwards; pulling, from it towards the fan. One entry per block, nearest first.
pub fn current(
    host: &dyn mod_api::Host,
    level: LevelRef,
    pos: [i32; 3],
    facing: Dir,
    pushing: bool,
    range: i32,
) -> Vec<Option<Kind>> {
    let n = facing.normal();
    let at = |d: i32| [pos[0] + n[0] * d, pos[1] + n[1] * d, pos[2] + n[2] * d];
    let mut limit = 0;
    for d in 1..=range {
        if catalyst(host, level, at(d)).is_none() && !passes(host, level, at(d)) {
            break;
        }
        limit = d;
    }
    let mut kinds = vec![None; limit as usize];
    let mut current = None;
    let order: Vec<i32> = if pushing {
        (1..=limit).collect()
    } else {
        (1..=limit).rev().collect()
    };
    for d in order {
        if let Some(k) = catalyst(host, level, at(d)) {
            current = Some(k);
        }
        kinds[(d - 1) as usize] = current;
    }
    kinds
}

/// `AirCurrent.tickAffectedEntities`' push: the velocity change for an entity `distance` blocks
/// from the fan's centre in a current `limit` long, moving at `motion`.
pub fn push(
    flow: [i32; 3],
    speed: f32,
    sneaking: bool,
    distance: f64,
    limit: f64,
    motion: [f64; 3],
) -> [f64; 3] {
    let modifier = if sneaking { 4096.0 } else { 512.0 };
    let acceleration = speed.abs() as f64 / modifier / (distance.max(1e-3) / limit);
    std::array::from_fn(|i| ((flow[i] as f64 * acceleration - motion[i]).clamp(-5.0, 5.0)) / 8.0)
}

/// One tick of a fan at `pos` facing `facing`, turning at `speed`: entities in the current are
/// pushed or pulled every tick; dropped stacks are processed every `STEP` ticks.
#[allow(clippy::too_many_arguments)]
pub fn tick(
    host: &mut dyn ServerHost,
    book: &Book,
    timers: &Timers,
    level: LevelRef,
    pos: [i32; 3],
    facing: Dir,
    speed: f32,
    process: bool,
) -> Option<(bool, Vec<Option<Kind>>)> {
    if speed == 0.0 {
        return None;
    }
    let flow = if crate::kinetics::world::to_direction(speed, facing) > 0.0 {
        facing
    } else {
        facing.opposite()
    };
    let pushing = flow == facing;
    let n = facing.normal();
    let kinds = current(&*host, level, pos, facing, pushing, reach(speed));
    if kinds.is_empty() {
        return Some((pushing, kinds));
    }
    let far = kinds.len() as i32;
    let ends = [
        pos,
        [
            pos[0] + n[0] * far,
            pos[1] + n[1] * far,
            pos[2] + n[2] * far,
        ],
    ];
    let lo: [f64; 3] = std::array::from_fn(|i| ends[0][i].min(ends[1][i]) as f64);
    let hi: [f64; 3] = std::array::from_fn(|i| ends[0][i].max(ends[1][i]) as f64 + 1.0);
    let Some(entities) = level.entities_in(&*host, lo, hi) else {
        return Some((pushing, kinds));
    };
    let centre = [
        pos[0] as f64 + 0.5,
        pos[1] as f64 + 0.5,
        pos[2] as f64 + 0.5,
    ];
    let flow_n = flow.normal();
    for &entity in &entities {
        let Some(at) = entity.position(&*host) else {
            continue;
        };
        let player = entity.uuid(host).and_then(|u| host.player(u));
        if player.is_some_and(|p| p.is_creative(&*host) == Some(true)) {
            // Create lets creative flyers be; the port can't read flying, so all creative players.
            continue;
        }
        let sneaking = entity.is_shift_key_down(&*host).unwrap_or(false);
        let distance = (0..3)
            .map(|i| (at[i] - centre[i]).powi(2))
            .sum::<f64>()
            .sqrt();
        let motion = entity.velocity(&*host).unwrap_or([0.0; 3]);
        let delta = push(flow_n, speed, sneaking, distance, far as f64, motion);
        let _ = entity.push(host, delta);
        let _ = entity.set_fall_distance(host, 0.0);
        if host.item_entity(entity).is_some() {
            let along = (0..3).map(|i| (at[i].floor() as i32 - pos[i]) * n[i]).sum::<i32>();
            if let Some(Some(kind)) = kinds.get((along - 1).max(0) as usize).filter(|_| along >= 1) {
                crate::fx::machines::fan_processing(host, level, *kind, at);
            }
        }
    }
    if !process || kinds.iter().all(Option::is_none) {
        return Some((pushing, kinds));
    }
    let tags_seed = level.game_time(&*host).unwrap_or(0) as u64;
    let mut rng = Rng::new(tags_seed ^ ((pos[0] as u64) << 24) ^ pos[2] as u64);
    // Items lying on belts in the current (`TransportedItemStackHandlerBehaviour`s it reaches),
    // with the same timer an item entity has, kept on the item.
    for along in 1..=far {
        let Some(kind) = kinds[(along - 1) as usize] else {
            continue;
        };
        let p = [
            pos[0] + n[0] * along,
            pos[1] + n[1] * along,
            pos[2] + n[2] * along,
        ];
        process_belt(host, book, level, p, kind, &mut rng);
        process_depot(host, book, level, p, kind, &mut rng);
    }
    for entity in entities {
        let Some(item) = host.item_entity(entity) else {
            continue;
        };
        let Some(at) = entity.position(&*host) else {
            continue;
        };
        let along = (0..3)
            .map(|i| (at[i].floor() as i32 - pos[i]) * n[i])
            .sum::<i32>();
        if along < 1 || along > far {
            continue;
        }
        let Some(kind) = kinds[(along - 1) as usize] else {
            continue;
        };
        let Some(stack) = item.stack(&*host) else {
            continue;
        };
        let Some(results) = convert(&*host, book, kind, &stack, &mut rng) else {
            continue;
        };
        let Some(uuid) = entity.uuid(host) else {
            continue;
        };
        let left = {
            let mut t = timers.0.lock().unwrap();
            let left = t
                .entry(uuid)
                .or_insert(150 * ((stack.count() as i32 - 1) / 16 + 1) + 1);
            *left -= STEP;
            *left
        };
        if left > 0 {
            continue;
        }
        timers.0.lock().unwrap().remove(&uuid);
        let mut rest = results.into_iter();
        match rest.next() {
            Some(first) => {
                let _ = item.set_stack(host, first);
            }
            None => {
                let _ = entity.discard(host);
            }
        }
        for r in rest {
            let _ = level.spawn_item(host, at[0], at[1], at[2], r, 10);
        }
    }
    Some((pushing, kinds))
}

/// Fan processing of the items on the belt part at `segment`; true when any changed.
fn process_belt(
    host: &mut dyn ServerHost,
    book: &Book,
    level: LevelRef,
    segment: [i32; 3],
    kind: Kind,
    rng: &mut Rng,
) -> bool {
    use crate::logistics::belt;
    let Some((start, _, index)) = belt::controller_of(&*host, level, segment) else {
        return false;
    };
    let Some(entity) = host.block_entity(level, start) else {
        return false;
    };
    let Some(mut data) = entity.data(&*host) else {
        return false;
    };
    let list = belt::read_items(&*host, &data);
    let by = format!("{kind:?}");
    let mut out = Vec::with_capacity(list.len());
    let mut changed = false;
    for mut t in list {
        if t.pos as i32 != index {
            out.push(t);
            continue;
        }
        let Some(results) = convert(&*host, book, kind, &t.stack, rng) else {
            out.push(t);
            continue;
        };
        changed = true;
        if t.processed_by != by {
            t.processed_by = by.clone();
            t.processing = 150 * ((t.stack.count() as i32 - 1) / 16 + 1) + 1;
        }
        t.processing -= STEP;
        if t.processing > 0 {
            out.push(t);
            continue;
        }
        for r in results {
            out.push(belt::Transported {
                stack: r,
                processing: 0,
                processed_by: String::new(),
                ..t.clone()
            });
        }
    }
    if !changed {
        return false;
    }
    data.insert(belt::INVENTORY.into(), belt::items_tag(&*host, &out));
    entity.merge_data(host, data).is_ok()
}

/// Per depot (by position) the kind of air it is in and the ticks left on its item.
static DEPOT_TIMERS: Mutex<Vec<([i32; 3], Kind, i32)>> = Mutex::new(Vec::new());

/// Fan processing of the item a depot at `at` holds (`AirCurrent.tickAffectedHandlers` reaches
/// a depot's `TransportedItemStackHandlerBehaviour` as a belt's).
fn process_depot(
    host: &mut dyn ServerHost,
    book: &Book,
    level: LevelRef,
    at: [i32; 3],
    kind: Kind,
    rng: &mut Rng,
) {
    use super::depot;
    if level.block(&*host, at).map(|b| b.id(&*host)).as_deref() != Some("create:depot") {
        return;
    }
    let Some(slots) = depot::read_slots(&*host, level, at, depot::SLOTS) else {
        return;
    };
    let Some(held) = slots[depot::HELD].clone() else {
        DEPOT_TIMERS.lock().unwrap().retain(|(p, _, _)| *p != at);
        return;
    };
    let Some(results) = convert(&*host, book, kind, &held, rng) else {
        return;
    };
    let left = {
        let mut timers = DEPOT_TIMERS.lock().unwrap();
        let start = 150 * ((held.count() as i32 - 1) / 16 + 1) + 1;
        let i = match timers.iter().position(|(p, _, _)| *p == at) {
            Some(i) => i,
            None => {
                timers.push((at, kind, start));
                timers.len() - 1
            }
        };
        if timers[i].1 != kind {
            timers[i] = (at, kind, start);
        }
        timers[i].2 -= STEP;
        let left = timers[i].2;
        if left <= 0 {
            timers.remove(i);
        }
        left
    };
    if left > 0 {
        return;
    }
    let _ = depot::replace_held(host, level, at, None, results);
}

/// Items that don't burn (`DataComponents.FIRE_RESISTANT`, `damage_resistant` against fire in
/// 26.3): the netherite gear and blocks.
fn fire_resistant(id: &str) -> bool {
    id.contains("netherite") || id == "minecraft:ancient_debris"
}

/// What a whole stack becomes in `kind` air; None when nothing.
fn convert(
    host: &dyn mod_api::Host,
    book: &Book,
    kind: Kind,
    stack: &ItemStack,
    rng: &mut Rng,
) -> Option<Vec<ItemStack>> {
    let id = items::item_id(host, stack);
    let tags = HostTags(host);
    let find = |t: &str| {
        book.of(host, t)
            .iter()
            .find(|r| r.takes_one(&id, &tags))
            .cloned()
    };
    let recipe = if kind == Kind::Blasting {
        // `BlastingType.process`: the smelting (else blasting) recipe, unless smoking gives the
        // same item (food burns); anything else not fire resistant burns away (`canProcess`).
        let smelt = find("minecraft:smelting").or_else(|| find("minecraft:blasting"));
        let smoke = find("minecraft:smoking");
        let same = |a: &super::recipes::Recipe, b: &super::recipes::Recipe| {
            a.results.first().map(|r| &r.item) == b.results.first().map(|r| &r.item)
        };
        match smelt {
            Some(s) if smoke.as_ref().is_none_or(|k| !same(k, &s)) => s,
            Some(_) => return Some(Vec::new()),
            None if fire_resistant(&id) => return None,
            None => return Some(Vec::new()),
        }
    } else {
        kind.recipe_types().iter().find_map(|t| find(t))?
    };
    let mut totals: Vec<(String, u32)> = Vec::new();
    for _ in 0..stack.count() {
        for (item, n) in items::roll(&recipe.results, rng) {
            match totals.iter_mut().find(|(i, _)| *i == item) {
                Some(t) => t.1 += n,
                None => totals.push((item, n)),
            }
        }
    }
    let mut out = Vec::new();
    for (item, mut n) in totals {
        while n > 0 {
            let take = n.min(64);
            out.extend(items::stack_of(host, &item, take));
            n -= take;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faster_fans_reach_further() {
        assert_eq!(reach(0.0), 3);
        assert_eq!(reach(128.0), 11);
        assert_eq!(reach(256.0), 20);
        assert_eq!(reach(-256.0), 20);
    }

    #[test]
    fn the_push_grows_nearer_the_fan_and_sneaking_holds_on() {
        // 64 rpm, 2 blocks out of 8: 64 / 512 / (2 / 8) = 0.5 a tick, an eighth of it at once.
        let d = push([1, 0, 0], 64.0, false, 2.0, 8.0, [0.0; 3]);
        assert_eq!(d, [0.0625, 0.0, 0.0]);
        let sneaking = push([1, 0, 0], 64.0, true, 2.0, 8.0, [0.0; 3]);
        assert_eq!(sneaking[0], 0.0625 / 8.0);
        // Already moving at the target: no change.
        assert_eq!(
            push([0, -1, 0], 64.0, false, 2.0, 8.0, [0.0, -0.5, 0.0]),
            [0.0; 3]
        );
    }
}
