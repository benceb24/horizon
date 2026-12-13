//! The mechanical press (`MechanicalPressBlockEntity`, `PressingBehaviour`).
//!
//! Idle and turning, it looks every 10 ticks for work: the stack on a depot two blocks below
//! (`BELT` mode), or a dropped stack lying in the block below (`WORLD`). A cycle is 240 running
//! ticks, gaining `lerp(|rpm| / 512, 1, 60)` a tick; at the half the head is down and one item is
//! pressed (`bulkPressing` is off by default). The head's travel is Create's
//! `getRenderedHeadOffset` times the mode's reach.

use mod_api::{Compound, LevelRef, ServerHost, Tag};

use crate::kinetics::world::{SPEED, bool_tag, get_bool, get_f32, get_i32};

use super::depot;
use super::items::{self, HostTags, Rng};
use super::recipes::Book;

pub const CYCLE: i32 = 240;
pub const RUNNING: &str = "Running";
pub const MODE: &str = "Mode";
pub const TICKS: &str = "Ticks";
pub const START: &str = "Start";
pub const RATE: &str = "Rate";
const SCAN: &str = "Scan";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    World = 0,
    Belt = 1,
    Basin = 2,
}

impl Mode {
    pub fn from(i: i32) -> Mode {
        match i {
            1 => Mode::Belt,
            2 => Mode::Basin,
            _ => Mode::World,
        }
    }

    /// How far down the head reaches, in blocks.
    pub fn reach(self) -> f32 {
        match self {
            Mode::World => 1.0,
            Mode::Belt => 19.0 / 16.0,
            Mode::Basin => 22.0 / 16.0,
        }
    }
}

/// `getRunningTickSpeed`.
pub fn rate(speed: f32) -> i32 {
    if speed == 0.0 {
        return 0;
    }
    let t = (speed.abs() / 512.0).clamp(0.0, 1.0);
    (1.0 + t * 59.0) as i32
}

/// `getRenderedHeadOffset` at `ticks` running ticks (0 to 1 of the mode's reach).
pub fn head_offset(ticks: f32) -> f32 {
    let t = ticks.abs();
    if t < (CYCLE * 2 / 3) as f32 {
        (t / CYCLE as f32 * 2.0).powi(3).clamp(0.0, 1.0)
    } else {
        ((CYCLE as f32 - t) / CYCLE as f32 * 3.0).clamp(0.0, 1.0)
    }
}

pub struct Outcome {
    pub changed: bool,
    pub sync: bool,
}

const NOTHING: Outcome = Outcome {
    changed: false,
    sync: false,
};

fn below(pos: [i32; 3], n: i32) -> [i32; 3] {
    [pos[0], pos[1] - n, pos[2]]
}

fn is_block(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3], id: &str) -> bool {
    level.block(host, pos).is_some_and(|b| {
        let states = mod_api::HostBlockStates::block_states(host);
        mod_api::BlockMetadata::name(&states, b).is_ok_and(|n| n == id)
    })
}

/// One server tick of a press.
pub fn tick(
    host: &mut dyn ServerHost,
    book: &Book,
    level: LevelRef,
    pos: [i32; 3],
    nbt: &mut Compound,
) -> Outcome {
    let speed = get_f32(nbt, SPEED);
    if !get_bool(nbt, RUNNING) {
        if speed == 0.0 {
            return NOTHING;
        }
        // A depot, belt or basin below starts the press as soon as it holds work
        // (`BeltPressingCallbacks.onItemReceived`, `BasinOperatingBlockEntity.updateBasin`);
        // items lying in the world are looked for every 10 ticks (`ENTITY_SCAN`).
        let scan = get_i32(nbt, SCAN);
        let world_scan = scan <= 0;
        nbt.insert(
            SCAN.into(),
            Tag::Int(if world_scan { 10 } else { scan - 1 }),
        );
        let mode = if is_block(&*host, level, below(pos, 2), "create:depot") {
            depot_work(&*host, book, level, below(pos, 2)).then_some(Mode::Belt)
        } else if is_block(&*host, level, below(pos, 2), "create:belt") {
            // An item the belt below holds still for it (`BeltPressingCallbacks.onItemReceived`).
            crate::logistics::belt::held_under(&*host, book, level, below(pos, 2))
                .then_some(Mode::Belt)
        } else if is_block(&*host, level, below(pos, 2), "create:basin") {
            super::basin::process(
                host,
                book,
                level,
                below(pos, 2),
                "create:compacting",
                false,
                0,
            )
            .then_some(Mode::Basin)
        } else if world_scan
            && world_work(host, book, level, below(pos, 1), false, &mut Rng::new(0)).is_some()
        {
            Some(Mode::World)
        } else {
            None
        };
        if let Some(mode) = mode {
            nbt.insert(RUNNING.into(), bool_tag(true));
            nbt.insert(MODE.into(), Tag::Int(mode as i32));
            nbt.insert(TICKS.into(), Tag::Int(0));
            nbt.insert(
                START.into(),
                Tag::Long(level.game_time(&*host).unwrap_or(0)),
            );
            nbt.insert(RATE.into(), Tag::Int(rate(speed)));
            return Outcome {
                changed: true,
                sync: true,
            };
        }
        return Outcome {
            changed: true,
            sync: false,
        };
    }
    let ticks = get_i32(nbt, TICKS);
    let r = rate(speed);
    if r != get_i32(nbt, RATE) {
        nbt.insert(RATE.into(), Tag::Int(r));
    }
    let next = ticks + r;
    let mut out = Outcome {
        changed: true,
        sync: false,
    };
    if ticks < CYCLE / 2 && next >= CYCLE / 2 {
        let seed = (level.game_time(&*host).unwrap_or(0) as u64)
            ^ ((pos[0] as u64) << 20)
            ^ (pos[2] as u64);
        let mut rng = Rng::new(seed);
        let mode = get_i32(nbt, MODE);
        let inputs = crate::fx::machines::press_inputs(&*host, level, pos, mode);
        match Mode::from(mode) {
            Mode::Belt => {
                if is_block(&*host, level, below(pos, 2), "create:belt") {
                    crate::logistics::belt::press_held(host, book, level, below(pos, 2), &mut rng);
                } else {
                    press_depot(host, book, level, below(pos, 2), &mut rng);
                }
            }
            Mode::World => {
                world_work(host, book, level, below(pos, 1), true, &mut rng);
            }
            Mode::Basin => {
                super::basin::process(
                    host,
                    book,
                    level,
                    below(pos, 2),
                    "create:compacting",
                    true,
                    seed,
                );
            }
        }
        crate::fx::machines::pressed(host, level, pos, mode, speed, inputs);
    }
    if next > CYCLE {
        nbt.insert(RUNNING.into(), bool_tag(false));
        nbt.insert(TICKS.into(), Tag::Int(0));
        out.sync = true;
    } else {
        nbt.insert(TICKS.into(), Tag::Int(next));
    }
    out
}

pub fn pressing_for(
    host: &dyn mod_api::Host,
    book: &Book,
    stack: &mod_api::ItemStack,
) -> Option<super::recipes::Recipe> {
    if let Some(step) = super::assembly::step_for(host, stack, "create:pressing") {
        return Some(step);
    }
    let item = &items::item_id(host, stack);
    let tags = HostTags(host);
    book.of(host, "create:pressing")
        .iter()
        .find(|r| r.takes_one(item, &tags))
        .cloned()
}

fn depot_work(host: &dyn mod_api::Host, book: &Book, level: LevelRef, at: [i32; 3]) -> bool {
    let Some(slots) = depot::read_slots(host, level, at, depot::SLOTS) else {
        return false;
    };
    let Some(held) = &slots[depot::HELD] else {
        return false;
    };
    pressing_for(host, book, held).is_some()
}

/// Press one item of the depot's held stack.
fn press_depot(
    host: &mut dyn ServerHost,
    book: &Book,
    level: LevelRef,
    at: [i32; 3],
    rng: &mut Rng,
) {
    let Some(mut slots) = depot::read_slots(&*host, level, at, depot::SLOTS) else {
        return;
    };
    let Some(held) = slots[depot::HELD].clone() else {
        return;
    };
    let Some(recipe) = pressing_for(&*host, book, &held) else {
        return;
    };
    let results: Vec<_> = items::roll(&recipe.results, rng)
        .into_iter()
        .filter_map(|(id, n)| items::stack_of(&*host, &id, n))
        .collect();
    if held.count() == 1 {
        slots[depot::HELD] = None;
        let mut rest = results.into_iter();
        if let Some(first) = rest.next() {
            slots[depot::HELD] = Some(first);
        }
        for r in rest {
            let _ = items::insert(&*host, &mut slots, depot::OUTPUTS, r);
        }
    } else {
        if !items::fits(&*host, &slots, depot::OUTPUTS, &results) {
            return;
        }
        let mut left = held;
        let _ = left.set_count(left.count() - 1);
        slots[depot::HELD] = Some(left);
        for r in results {
            let _ = items::insert(&*host, &mut slots, depot::OUTPUTS, r);
        }
    }
    depot::write_slots(host, level, at, &slots);
}

/// Find (and with `apply`, press) a dropped stack lying in the block `at`.
fn world_work(
    host: &mut dyn ServerHost,
    book: &Book,
    level: LevelRef,
    at: [i32; 3],
    apply: bool,
    rng: &mut Rng,
) -> Option<()> {
    let min = [
        at[0] as f64 + 0.125,
        at[1] as f64 + 0.125,
        at[2] as f64 + 0.125,
    ];
    let max = [
        at[0] as f64 + 0.875,
        at[1] as f64 + 0.875,
        at[2] as f64 + 0.875,
    ];
    let (lo, hi) = if apply {
        (
            [at[0] as f64, at[1] as f64, at[2] as f64],
            [at[0] as f64 + 1.0, at[1] as f64 + 1.0, at[2] as f64 + 1.0],
        )
    } else {
        (min, max)
    };
    for entity in level.entities_in(&*host, lo, hi)? {
        let Some(item) = host.item_entity(entity) else {
            continue;
        };
        if !entity.on_ground(&*host).unwrap_or(false) {
            continue;
        }
        let Some(stack) = item.stack(&*host) else {
            continue;
        };
        let Some(recipe) = pressing_for(&*host, book, &stack) else {
            continue;
        };
        if !apply {
            return Some(());
        }
        let results: Vec<_> = items::roll(&recipe.results, rng)
            .into_iter()
            .filter_map(|(id, n)| items::stack_of(&*host, &id, n))
            .collect();
        let p = entity.position(&*host).unwrap_or([
            at[0] as f64 + 0.5,
            at[1] as f64,
            at[2] as f64 + 0.5,
        ]);
        let mut rest = results.into_iter();
        if stack.count() == 1 {
            if let Some(first) = rest.next() {
                let _ = item.set_stack(host, first);
            }
        } else {
            let mut left = stack;
            let _ = left.set_count(left.count() - 1);
            let _ = item.set_stack(host, left);
        }
        for r in rest {
            let _ = level.spawn_item(host, p[0], p[1], p[2], r, 10);
        }
        return Some(());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_running_speed_follows_create() {
        assert_eq!(rate(0.0), 0);
        assert_eq!(rate(32.0), 4);
        assert_eq!(rate(256.0), 30);
    }

    #[test]
    fn the_head_is_down_at_the_half() {
        assert_eq!(head_offset(0.0), 0.0);
        assert_eq!(head_offset(120.0), 1.0);
        assert!(head_offset(200.0) < 1.0);
        assert_eq!(head_offset(240.0), 0.0);
    }
}
