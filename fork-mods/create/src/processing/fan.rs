//! The encased fan's bulk processing (`AirCurrent`, `FanProcessing`).
//!
//! A turning fan blows along its facing (against it when its speed is negative) for
//! `lerp(min(|rpm| / 256, 1), 3, 20)` blocks, up to the first block that stops air. A catalyst in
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
        "create:blaze_burner"
            if super::basin::heat(host, level, [pos[0], pos[1] + 1, pos[2]])
                != super::recipes::Heat::None =>
        {
            return Some(Kind::Blasting);
        }
        _ => {}
    }
    None
}

/// Whether air passes the block at `pos`.
fn passes(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> bool {
    let Some(state) = level.block_state(host, pos) else {
        return false;
    };
    let shape = level
        .block_shape(host, state, pos, mod_api::BlockShapeKind::Collision)
        .unwrap_or_default();
    // A full cube stops the air; anything thinner lets it by, as `AirCurrent.getFlowLimit`.
    !shape.iter().any(|b| {
        b[0] <= 0.0 && b[1] <= 0.0 && b[2] <= 0.0 && b[3] >= 1.0 && b[4] >= 1.0 && b[5] >= 1.0
    })
}

/// One step of a fan at `pos` facing `facing`, turning at `speed`.
pub fn tick(
    host: &mut dyn ServerHost,
    book: &Book,
    timers: &Timers,
    level: LevelRef,
    pos: [i32; 3],
    facing: Dir,
    speed: f32,
) {
    if speed == 0.0 {
        return;
    }
    let flow = if crate::kinetics::world::to_direction(speed, facing) > 0.0 {
        facing
    } else {
        facing.opposite()
    };
    let n = flow.normal();
    let range = reach(speed);
    // The kind of air at each distance along the current.
    let mut kinds: Vec<Option<Kind>> = Vec::new();
    let mut current = None;
    for d in 1..=range {
        let p = [pos[0] + n[0] * d, pos[1] + n[1] * d, pos[2] + n[2] * d];
        if let Some(k) = catalyst(&*host, level, p) {
            current = Some(k);
        } else if !passes(&*host, level, p) {
            break;
        }
        kinds.push(current);
    }
    if kinds.iter().all(Option::is_none) {
        return;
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
        return;
    };
    let tags_seed = level.game_time(&*host).unwrap_or(0) as u64;
    let mut rng = Rng::new(tags_seed ^ ((pos[0] as u64) << 24) ^ pos[2] as u64);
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
    let recipe = kind.recipe_types().iter().find_map(|t| {
        book.of(host, t)
            .iter()
            .find(|r| r.takes_one(&id, &tags))
            .cloned()
    })?;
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
}
