//! Mechanical belts (`BeltBlock`, `BeltBlockEntity`, `BeltConnectorItem`), horizontal ones.
//!
//! A belt connector used on one shaft and then on another at the same height, lined up across
//! their axis and at most 20 blocks apart (`maxBeltLength`), lays a belt between them: `start` at
//! the first, `end` at the second, `middle` between, facing from the first to the second. Its two
//! ends are pulleys on the shafts' axis and join the kinetic network; every part of the belt turns
//! at one speed. Items lying on top move `|rpm| / 480` blocks a tick
//! (`getBeltMovementSpeed`) towards `getMovementFacing`, and an item reaching the end goes onto an
//! empty depot there, or rolls off.

use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::{HostTransaction, InteractionResult, ItemPlace, ItemResource, LevelRef, ServerHost};

use crate::kinetics::geometry::{Axis, Dir};
use crate::processing::{depot, items};

pub const MAX_LENGTH: i32 = 20;

/// Each player's first click: (dimension, shaft position).
#[derive(Default)]
pub struct Pending(Mutex<HashMap<u128, (String, [i32; 3])>>);

/// The direction items move on a belt facing `facing` at `speed` (`getMovementFacing`).
pub fn movement(facing: Dir, speed: f32) -> Dir {
    let axis = facing.axis();
    let negative = (speed < 0.0) ^ (axis == Axis::X);
    Dir::of(axis, !negative)
}

/// The belt laid from `a` to `b`: each position, its facing and part; None when they don't line up.
pub fn plan(
    a: [i32; 3],
    a_axis: Axis,
    b: [i32; 3],
    b_axis: Axis,
) -> Option<Vec<([i32; 3], Dir, &'static str)>> {
    if a_axis != b_axis || a_axis == Axis::Y || a[1] != b[1] || a == b {
        return None;
    }
    // The belt runs across the shafts' axis.
    let run = if a_axis == Axis::X { Axis::Z } else { Axis::X };
    if a_axis.choose(a) != a_axis.choose(b) {
        return None;
    }
    let delta = run.choose(b) - run.choose(a);
    let length = delta.abs() + 1;
    if length > MAX_LENGTH {
        return None;
    }
    let facing = Dir::of(run, delta > 0);
    let step = facing.normal();
    Some(
        (0..length)
            .map(|i| {
                let p = [a[0] + step[0] * i, a[1], a[2] + step[2] * i];
                let part = if i == 0 {
                    "start"
                } else if i == length - 1 {
                    "end"
                } else {
                    "middle"
                };
                (p, facing, part)
            })
            .collect(),
    )
}

fn shaft_axis(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> Option<Axis> {
    let block = level.block(host, pos)?.id(host);
    if block != "create:shaft" {
        return None;
    }
    Axis::parse(&level.block_property(host, pos, "axis")?)
}

/// A belt connector used on a shaft.
pub fn connector_click(
    host: &mut dyn ServerHost,
    pending: &Pending,
    click: &mod_api::BlockClick<'_>,
) -> Option<InteractionResult> {
    let stack = click.stack?;
    if items::item_id(&*host, stack) != "create:belt_connector" {
        return None;
    }
    let player = host.players().acting_player()?;
    let level = player.level(&*host)?;
    let dimension = level.dimension_id().to_owned();
    let axis = shaft_axis(&*host, level, click.pos)?;
    let first = pending.0.lock().unwrap().remove(&click.player);
    let Some((dim, from)) = first else {
        pending
            .0
            .lock()
            .unwrap()
            .insert(click.player, (dimension, click.pos));
        return Some(InteractionResult::Success);
    };
    if dim != dimension || from == click.pos {
        return Some(InteractionResult::Success);
    }
    let Some(from_axis) = shaft_axis(&*host, level, from) else {
        return Some(InteractionResult::Fail);
    };
    let Some(parts) = plan(from, from_axis, click.pos, axis) else {
        return Some(InteractionResult::Fail);
    };
    // Every block between the shafts must be free.
    for (p, _, part) in &parts {
        if *part == "middle" {
            let free = level
                .block(&*host, *p)
                .is_some_and(|b| b.id(&*host) == "minecraft:air");
            if !free {
                return Some(InteractionResult::Fail);
            }
        }
    }
    for (p, facing, part) in parts {
        let text = format!(
            "create:belt[facing={},part={},slope=horizontal,casing=false,waterlogged=false]",
            facing.name(),
            part
        );
        if let Some(state) = host.block_state_id(&text) {
            let _ = level.set_block(
                host,
                p,
                state,
                mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS,
            );
        }
    }
    let place = ItemPlace::PlayerHand {
        player: click.player,
        hand: click.hand,
    };
    let resource = ItemResource::of(stack);
    let _ = host.transaction(|host, tx| Ok::<_, ()>(place.extract(host, tx, &resource, 1)));
    Some(InteractionResult::Success)
}

/// Move what lies on the belt whose start is at `pos`.
pub fn tick(
    host: &mut dyn ServerHost,
    book: &crate::processing::recipes::Book,
    level: LevelRef,
    pos: [i32; 3],
    facing: Dir,
    speed: f32,
) {
    if speed == 0.0 {
        return;
    }
    // The belt's length: its parts along its facing up to the end.
    let step = facing.normal();
    let mut length = 1;
    loop {
        let p = [pos[0] + step[0] * length, pos[1], pos[2] + step[2] * length];
        if level.block(&*host, p).map(|b| b.id(&*host)).as_deref() != Some("create:belt") {
            break;
        }
        length += 1;
        if length > MAX_LENGTH {
            break;
        }
    }
    let far = [
        pos[0] + step[0] * (length - 1),
        pos[1],
        pos[2] + step[2] * (length - 1),
    ];
    let lo = [
        pos[0].min(far[0]) as f64,
        pos[1] as f64 + 0.5,
        pos[2].min(far[2]) as f64,
    ];
    let hi = [
        pos[0].max(far[0]) as f64 + 1.0,
        pos[1] as f64 + 1.5,
        pos[2].max(far[2]) as f64 + 1.0,
    ];
    let Some(entities) = level.entities_in(&*host, lo, hi) else {
        return;
    };
    let moving = movement(facing, speed);
    let n = moving.normal();
    let v = speed.abs() as f64 / 480.0;
    for entity in entities {
        let Some(item) = host.item_entity(entity) else {
            continue;
        };
        let Some(at) = entity.position(&*host) else {
            continue;
        };
        // Keep it on the belt's middle line.
        let axis = moving.axis();
        let mut vel = [n[0] as f64 * v, 0.0, n[2] as f64 * v];
        for (i, c) in [(0usize, at[0]), (2, at[2])] {
            if (i == 0 && axis != Axis::X) || (i == 2 && axis != Axis::Z) {
                let centre = c.floor() + 0.5;
                vel[i] = (centre - c) * 0.1;
            }
        }
        // At the end: onto an empty depot ahead.
        let block = [at[0].floor() as i32, pos[1], at[2].floor() as i32];
        // Only items over the belt itself (one just ejected is past its end).
        if level.block(&*host, block).map(|b| b.id(&*host)).as_deref() != Some("create:belt") {
            continue;
        }
        let ahead = [block[0] + n[0], block[1], block[2] + n[2]];
        let leaving = level.block(&*host, block).map(|b| b.id(&*host)).as_deref()
            == Some("create:belt")
            && level.block(&*host, ahead).map(|b| b.id(&*host)).as_deref() != Some("create:belt");
        let edge = (0..3)
            .map(|i| (at[i] - (block[i] as f64 + 0.5)) * n[i] as f64)
            .sum::<f64>();
        if leaving
            && edge > 0.3
            && level.block(&*host, ahead).map(|b| b.id(&*host)).as_deref() == Some("create:depot")
        {
            if let Some(mut slots) = depot::read_slots(&*host, level, ahead, depot::SLOTS)
                && slots[depot::HELD].is_none()
                && let Some(stack) = item.stack(&*host)
            {
                slots[depot::HELD] = Some(stack);
                depot::write_slots(host, level, ahead, &slots);
                let _ = entity.discard(host);
                continue;
            }
            vel = [0.0, 0.0, 0.0];
        } else if leaving && edge > 0.45 {
            // `BeltInventory.eject`: off the end at the belt's speed (at least 1/8) and 1/8 up.
            // `getVectorForOffset` at the belt's end: its far edge, half a block up, plus 6/16.
            let out = v.max(1.0 / 8.0);
            if entity.velocity(&*host).is_some_and(|m| m[1] <= 0.0) {
                let edge_at = [
                    block[0] as f64 + 0.5 + n[0] as f64 * 0.5,
                    pos[1] as f64 + 0.5 + 6.0 / 16.0,
                    block[2] as f64 + 0.5 + n[2] as f64 * 0.5,
                ];
                let _ = entity.teleport_to(host, edge_at, None);
                let _ = entity.set_velocity(
                    host,
                    [n[0] as f64 * out, 1.0 / 8.0, n[2] as f64 * out],
                );
            }
            continue;
        }
        // Under a press: a stack it can press waits in the middle of the belt block.
        let above = [block[0], block[1] + 2, block[2]];
        if edge > -0.05
            && level.block(&*host, above).map(|b| b.id(&*host)).as_deref()
                == Some("create:mechanical_press")
            && let Some(stack) = item.stack(&*host)
            && crate::processing::press::pressing_for(&*host, book, &items::item_id(&*host, &stack))
                .is_some()
        {
            vel = [0.0, 0.0, 0.0];
        }
        let _ = entity.set_velocity(host, [vel[0], 0.0, vel[2]]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_belt_runs_across_its_shafts() {
        let parts = plan([0, 64, 0], Axis::X, [0, 64, 3], Axis::X).unwrap();
        let kinds: Vec<_> = parts.iter().map(|(_, f, p)| (*f, *p)).collect();
        assert_eq!(
            kinds,
            vec![
                (Dir::South, "start"),
                (Dir::South, "middle"),
                (Dir::South, "middle"),
                (Dir::South, "end")
            ]
        );
        assert!(
            plan([0, 64, 0], Axis::X, [2, 64, 0], Axis::X).is_none(),
            "along the axis"
        );
        assert!(
            plan([0, 64, 0], Axis::X, [0, 65, 3], Axis::X).is_none(),
            "another height"
        );
        assert!(
            plan([0, 64, 0], Axis::Z, [0, 64, 30], Axis::Z).is_none(),
            "the wrong axis"
        );
    }

    #[test]
    fn items_move_by_the_speed_sign_flipped_on_x() {
        assert_eq!(movement(Dir::South, 32.0), Dir::South);
        assert_eq!(movement(Dir::South, -32.0), Dir::North);
        assert_eq!(movement(Dir::East, 32.0), Dir::West);
    }
}
