//! Crushing wheels (`CrushingWheelBlock.updateControllers`, `CrushingWheelControllerBlockEntity`).
//!
//! Two wheels on the same axis with one block between them, turning against each other, crush
//! what falls into the gap. As Create (`updateControllers`), the wheels keep an invisible
//! `crushing_wheel_controller` in the gap: its full outline takes the crosshair and its 13 px
//! collision holds the next items back while one stack is crushed. The wheel on the gap's
//! negative side keeps the controller's inventory in its own block entity (`Crush`). A pair
//! crushes the way the controller faces (`axis x side` by the speed): down, sideways or up. A
//! downward pair takes what falls into the gap; the others pull what touches the gap along their
//! facing (`movement = min(speed / 4, .5)`) and take it once it is past the gap's centre less .25
//! (`CrushingWheelControllerBlockEntity.tick`), and throw the results out of the far side
//! (`outPos`, `outSpeed`), into a depot below that side's neighbour when there is one; what they
//! threw out is not taken in again (`BypassCrushingWheel`: the port lists those entities in
//! `Crush.Bypass`).
//!
//! A stack falling into the gap is taken whole (`intakeItem`); `remainingTime` starts at the
//! recipe's `processing_time` (100 without one) and drops by
//! `clamp(speed / log2(count), .25, 20)` a tick, `speed = |rpm| / 50 * 4`; under 20 the recipe
//! (crushing, else milling) is rolled once per item, at 0 the results go into a depot below the
//! gap or drop out under it. Living entities in the gap take `crushingDamage` (4) a tick.

use mod_api::{Compound, Host, ItemStack, LevelRef, ServerHost, Tag};

use crate::kinetics::geometry::{Axis, Dir};
use crate::kinetics::world::{SPEED, f32_tag, get_f32};

use super::depot;
use super::items::{self, HostTags, Rng};
use super::recipes::Book;

const CRUSH: &str = "Crush";
const ITEMS: &str = "Items";
const REMAINING: &str = "Remaining";
const APPLIED: &str = "Applied";
/// `ProcessingInventory`: slot 0 is the input, the rest the results.
const SLOTS: usize = 16;
/// `kinetics.crushingDamage`.
const DAMAGE: f32 = 4.0;

/// `CrushingWheelControllerBlock.updateSpeed` then `tick`: the controller's working speed.
pub fn working_speed(rpm: f32) -> f32 {
    (rpm / 50.0).abs() * 4.0
}

/// The controller's facing for a wheel turning at `rpm` about `axis` with its partner on side
/// `side` (`updateControllers`: `axis x side`, by the speed's sign and the side's direction).
pub fn controller_facing(axis: Axis, side: Dir, rpm: f32) -> Option<Dir> {
    let a = unit(axis);
    let s = unit(side.axis());
    let cross = [
        a[1] * s[2] - a[2] * s[1],
        a[2] * s[0] - a[0] * s[2],
        a[0] * s[1] - a[1] * s[0],
    ];
    let step = rpm.signum() as i32 * if side.positive() { 1 } else { -1 };
    let v = [cross[0] * step, cross[1] * step, cross[2] * step];
    Dir::from_offset(v)
}

fn unit(a: Axis) -> [i32; 3] {
    match a {
        Axis::X => [1, 0, 0],
        Axis::Y => [0, 1, 0],
        Axis::Z => [0, 0, 1],
    }
}

/// `processingSpeed`: faster for big stacks until the recipe is applied.
pub fn processing_step(speed: f32, count: u32, applied: bool) -> f32 {
    let divisor = if applied {
        1.0
    } else {
        (count as f32).ln() / 2f32.ln()
    };
    let step = speed / divisor;
    if step.is_nan() {
        20.0
    } else {
        step.clamp(0.25, 20.0)
    }
}

fn is_wheel(host: &dyn Host, level: LevelRef, pos: [i32; 3], axis: Axis) -> bool {
    level.block(host, pos).map(|b| b.id(host)).as_deref() == Some("create:crushing_wheel")
        && level
            .block_property(host, pos, "axis")
            .and_then(|a| Axis::parse(&a))
            == Some(axis)
}

fn speed_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> f32 {
    host.block_entity(level, pos)
        .and_then(|e| e.data(host))
        .map(|d| get_f32(&d, SPEED))
        .unwrap_or(0.0)
}

fn offset(pos: [i32; 3], d: Dir, n: i32) -> [i32; 3] {
    let v = d.normal();
    [pos[0] + v[0] * n, pos[1] + v[1] * n, pos[2] + v[2] * n]
}

/// The gap this wheel runs, and the way it crushes, if it is the pair's negative-side wheel.
fn gap(host: &dyn Host, level: LevelRef, pos: [i32; 3], axis: Axis, rpm: f32) -> Option<([i32; 3], Dir)> {
    if rpm == 0.0 {
        return None;
    }
    for side in [Dir::East, Dir::South, Dir::Up] {
        if side.axis() == axis {
            continue;
        }
        let other = offset(pos, side, 2);
        if !is_wheel(host, level, other, axis) {
            continue;
        }
        let other_rpm = speed_at(host, level, other);
        if other_rpm == 0.0 || (other_rpm > 0.0) == (rpm > 0.0) {
            continue;
        }
        let Some(facing) = controller_facing(axis, side, rpm) else {
            continue;
        };
        let middle = offset(pos, side, 1);
        if matches!(
            level.block(host, middle).map(|b| b.id(host)).as_deref(),
            Some("minecraft:air" | CONTROLLER)
        ) {
            return Some((middle, facing));
        }
    }
    None
}

const CONTROLLER: &str = "create:crushing_wheel_controller";

fn block_id(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<String> {
    level.block(host, pos).map(|b| b.id(host))
}

/// Whether a pair of wheels still holds the controller at `pos` (on any axis).
fn has_pair(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    [Dir::East, Dir::South, Dir::Up].into_iter().any(|side| {
        let a = offset(pos, side, 1);
        let b = offset(pos, side, -1);
        let Some(axis) = level
            .block_property(host, a, "axis")
            .and_then(|x| Axis::parse(&x))
            .filter(|_| block_id(host, level, a).as_deref() == Some("create:crushing_wheel"))
        else {
            return false;
        };
        axis != side.axis() && is_wheel(host, level, b, axis)
    })
}

/// `CrushingWheelBlock.updateControllers` for every side of the wheel at `pos`: a controller in
/// each gap to another wheel on the same axis (`valid` and facing the way they crush while they
/// turn against each other), none in a gap whose pair is gone.
fn update_controllers(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], axis: Axis, rpm: f32) {
    for side in Dir::ALL {
        if side.axis() == axis {
            continue;
        }
        let middle = offset(pos, side, 1);
        let here = block_id(&*host, level, middle);
        let other = offset(pos, side, 2);
        if !is_wheel(&*host, level, other, axis) {
            if here.as_deref() == Some(CONTROLLER) && !has_pair(&*host, level, middle) {
                set_state(host, level, middle, "minecraft:air");
            }
            continue;
        }
        let other_rpm = speed_at(&*host, level, other);
        let valid = rpm != 0.0 && other_rpm != 0.0 && (rpm > 0.0) != (other_rpm > 0.0);
        let old_facing = level
            .block_property(&*host, middle, "facing")
            .filter(|_| here.as_deref() == Some(CONTROLLER));
        let facing = if valid {
            controller_facing(axis, side, rpm).unwrap_or(Dir::Down).name().to_owned()
        } else {
            old_facing.clone().unwrap_or_else(|| "down".to_owned())
        };
        let state = format!("{CONTROLLER}[facing={facing},valid={valid}]");
        match here.as_deref() {
            Some("minecraft:air" | "minecraft:cave_air") => set_state(host, level, middle, &state),
            Some(CONTROLLER) => {
                let old_valid = level.block_property(&*host, middle, "valid").as_deref() == Some("true");
                if old_valid != valid || old_facing.as_deref() != Some(facing.as_str()) {
                    set_state(host, level, middle, &state);
                }
            }
            _ => {}
        }
    }
}

fn set_state(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], text: &str) {
    if let Some(state) = host.block_state_id(text) {
        let _ = level.set_block(
            host,
            pos,
            state,
            mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS,
        );
    }
}

/// A crushing wheel at `pos` was removed: controllers beside it without a pair go too
/// (`CrushingWheelBlock.onRemove`).
pub fn removed(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    for side in Dir::ALL {
        let middle = offset(pos, side, 1);
        if block_id(&*host, level, middle).as_deref() == Some(CONTROLLER)
            && !has_pair(&*host, level, middle)
        {
            set_state(host, level, middle, "minecraft:air");
        }
    }
}

/// Whether `pos` is the gap of a working pair of wheels: where Create puts its
/// `crushing_wheel_controller` (the port runs the pair from its wheels instead).
pub fn is_gap(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    for side in [Dir::East, Dir::South, Dir::Up] {
        let wheel = offset(pos, side.opposite(), 1);
        if level.block(host, wheel).map(|b| b.id(host)).as_deref() != Some("create:crushing_wheel") {
            continue;
        }
        let Some(axis) = level.block_property(host, wheel, "axis").and_then(|a| Axis::parse(&a)) else {
            continue;
        };
        if gap(host, level, wheel, axis, speed_at(host, level, wheel)).map(|g| g.0) == Some(pos) {
            return true;
        }
    }
    false
}

/// Whether the wheels hold an item they are working (`isOccupied`), for the crunch.
pub fn busy(host: &dyn Host, nbt: &Compound) -> bool {
    match nbt.get(&CRUSH.into()) {
        Some(Tag::Compound(c)) => read_items(host, c).iter().any(Option::is_some),
        _ => false,
    }
}

fn read_items(host: &dyn Host, c: &Compound) -> Vec<Option<ItemStack>> {
    let mut out = vec![None; SLOTS];
    if let Some(Tag::List(list)) = c.get(&ITEMS.into()) {
        for (i, t) in list.iter().enumerate().take(SLOTS) {
            if let Tag::Compound(s) = t {
                out[i] = ItemStack::from_nbt(host, s);
            }
        }
    }
    out
}

fn write_items(host: &dyn Host, c: &mut Compound, slots: &[Option<ItemStack>]) {
    let list = slots
        .iter()
        .map(|s| Tag::Compound(s.as_ref().and_then(|s| s.to_nbt(host)).unwrap_or_default()))
        .collect();
    c.insert(ITEMS.into(), Tag::List(list));
}

/// One server tick of a crushing wheel; true when its block entity changed.
pub fn tick(
    host: &mut dyn ServerHost,
    book: &Book,
    level: LevelRef,
    pos: [i32; 3],
    axis: Axis,
    nbt: &mut Compound,
) -> bool {
    let rpm = get_f32(nbt, SPEED);
    update_controllers(host, level, pos, axis, rpm);
    let Some((gap, facing)) = gap(&*host, level, pos, axis, rpm) else {
        return false;
    };
    let speed = working_speed(rpm);
    let mut state = match nbt.get(&CRUSH.into()) {
        Some(Tag::Compound(c)) => c.clone(),
        _ => Compound::new(),
    };
    let mut slots = read_items(&*host, &state);
    let empty = slots.iter().all(Option::is_none);
    let lo = [gap[0] as f64, gap[1] as f64, gap[2] as f64];
    let hi = [lo[0] + 1.0, lo[1] + 1.0, lo[2] + 1.0];
    let mut changed = false;
    let centre = [lo[0] + 0.5, lo[1] + 0.5, lo[2] + 0.5];
    let along = facing.axis() as usize;
    let sign = if facing.positive() { 1.0 } else { -1.0 };
    let mut bypass = bypass_list(&state);
    let mut seen_bypass: Vec<i32> = Vec::new();
    if let Some(entities) = level.entities_in(&*host, lo, hi) {
        for entity in entities {
            let id = entity.id() as i32;
            if bypass.contains(&id) {
                seen_bypass.push(id);
                continue;
            }
            if facing != Dir::Down && empty && !changed {
                // Pulled along the facing, centred across it (not while sneaking).
                if let Some(p) = entity.position(&*host) {
                    let movement = f64::from((speed / 4.0).min(0.5)) * sign;
                    let mut v = [(centre[0] - p[0]) / 2.0, 0.0, (centre[2] - p[2]) / 2.0];
                    // Create sets the rest to 0 (no falling while pulled sideways).
                    v[along] = movement;
                    // Create's processed entity collides with nothing (`getCollisionShape` is
                    // empty for `processingEntity`); here the controller's 13 px shape would hold
                    // an item at its edge, so an item is moved by the motion directly (its own
                    // motion zeroed, or it would move twice).
                    if host.item_entity(entity).is_some() {
                        let _ = entity.set_velocity(host, [0.0; 3]);
                        let _ = entity.teleport_to(host, [p[0] + v[0], p[1] + v[1], p[2] + v[2]], None);
                    } else {
                        let _ = entity.set_velocity(host, v);
                    }
                }
            }
            if let Some(item) = host.item_entity(entity) {
                // Down: an item comes in once it is down in the gap (not one just dropped out of
                // it). Otherwise once it is past the centre less .25 the way the pair crushes.
                let inside = entity.position(&*host).is_some_and(|p| {
                    if facing == Dir::Down {
                        p[1] >= lo[1]
                    } else {
                        p[along] * -sign < (centre[along] - 0.25) * -sign
                    }
                });
                if !empty || changed || !inside {
                    continue;
                }
                let Some(stack) = item.stack(&*host) else {
                    continue;
                };
                let id = items::item_id(&*host, &stack);
                let time = find(&*host, book, &id).map_or(100.0, |r| r.processing_time as f32);
                slots = vec![None; SLOTS];
                slots[0] = Some(stack);
                state.insert(REMAINING.into(), f32_tag(time));
                state.insert(APPLIED.into(), Tag::Byte(0));
                let _ = entity.discard(host);
                changed = true;
            } else if host.living(entity).is_some() {
                let creative = entity
                    .uuid(host)
                    .and_then(|uuid| host.player(uuid))
                    .and_then(|p| p.is_creative(&*host))
                    .unwrap_or(false);
                if creative {
                    continue;
                }
                if entity.hurt(host, "create:crush", DAMAGE, None, None) == Some(false) {
                    let _ = entity.hurt(host, "minecraft:generic", DAMAGE, None, None);
                }
            }
        }
    }
    // Thrown-out entities stay bypassed while they are still in the gap.
    bypass.retain(|id| seen_bypass.contains(id));
    let bypass_changed = bypass != bypass_list(&state);
    if !changed {
        if empty && !bypass_changed {
            return false;
        }
        if !empty {
            changed = process(host, book, level, pos, gap, facing, speed, &mut state, &mut slots, &mut bypass);
        }
    }
    if changed || bypass != bypass_list(&state) {
        changed = true;
        set_bypass(&mut state, &bypass);
        write_items(&*host, &mut state, &slots);
        nbt.insert(CRUSH.into(), Tag::Compound(state));
    }
    changed
}

fn find(host: &dyn Host, book: &Book, id: &str) -> Option<super::recipes::Recipe> {
    let tags = HostTags(host);
    ["create:crushing", "create:milling"]
        .into_iter()
        .find_map(|kind| {
            book.of(host, kind)
                .iter()
                .find(|r| r.takes_one(id, &tags))
                .cloned()
        })
}

#[allow(clippy::too_many_arguments)]
fn process(
    host: &mut dyn ServerHost,
    book: &Book,
    level: LevelRef,
    pos: [i32; 3],
    gap: [i32; 3],
    facing: Dir,
    speed: f32,
    state: &mut Compound,
    slots: &mut [Option<ItemStack>],
    bypass: &mut Vec<i32>,
) -> bool {
    crate::fx::machines::crushing(host, level, gap, slots[0].as_ref());
    let applied = matches!(state.get(&APPLIED.into()), Some(Tag::Byte(1)));
    let mut remaining = get_f32(state, REMAINING);
    let count = slots[0].as_ref().map_or(0, ItemStack::count);
    remaining -= processing_step(speed, count, applied);
    state.insert(REMAINING.into(), f32_tag(remaining));
    if remaining < 20.0 && !applied {
        if let Some(input) = slots[0].take() {
            let id = items::item_id(&*host, &input);
            if let Some(recipe) = find(&*host, book, &id) {
                let seed = level.game_time(&*host).unwrap_or(0) as u64
                    ^ (pos[0] as u64) << 20
                    ^ (pos[2] as u64) << 4;
                let mut rng = Rng::new(seed);
                let mut results = Vec::new();
                for _ in 0..input.count() {
                    for (id, n) in items::roll(&recipe.results, &mut rng) {
                        if let Some(stack) = items::stack_of(&*host, &id, n) {
                            results.push(stack);
                        }
                    }
                }
                for r in results {
                    let _ = items::insert(&*host, slots, 1..SLOTS, r);
                }
            }
        }
        state.insert(APPLIED.into(), Tag::Byte(1));
        return true;
    }
    if remaining > 0.0 {
        return true;
    }
    state.insert(REMAINING.into(), f32_tag(0.0));
    if facing != Dir::Down {
        return throw_out(host, level, gap, facing, slots, bypass);
    }
    // Into a depot under the gap (`DirectBeltInputBehaviour`), else out under the gap.
    let below = [gap[0], gap[1] - 1, gap[2]];
    if level.block(&*host, below).map(|b| b.id(&*host)).as_deref() == Some("create:depot") {
        if let Some(mut held) = depot::read_slots(&*host, level, below, depot::SLOTS) {
            let mut moved = false;
            for slot in slots.iter_mut() {
                let Some(stack) = slot.take() else { continue };
                if let Some(left) = items::insert(&*host, &mut held, 0..1, stack) {
                    *slot = Some(left);
                } else {
                    moved = true;
                }
            }
            if moved {
                depot::write_slots(host, level, below, &held);
            }
        }
        return true;
    }
    // `outPos`: .55 below the gap's centre, no motion down (`outSpeed`). Create's results pass
    // the controller's collision (`BypassCrushingWheel`); the engine has one collision shape for
    // every entity, so they start just under it instead of being pushed up out of it.
    let at = [
        gap[0] as f64 + 0.5,
        (gap[1] as f64 + 0.5 - 0.55).min(gap[1] as f64 - 0.25),
        gap[2] as f64 + 0.5,
    ];
    for slot in slots.iter_mut() {
        if let Some(stack) = slot.take() {
            let _ = level.spawn_item_with_motion(host, at[0], at[1], at[2], stack, [0.0; 3], 10);
        }
    }
    true
}

const BYPASS: &str = "Bypass";

fn bypass_list(state: &Compound) -> Vec<i32> {
    match state.get(&BYPASS.into()) {
        Some(Tag::IntArray(v)) => v.to_vec(),
        _ => Vec::new(),
    }
}

fn set_bypass(state: &mut Compound, list: &[i32]) {
    if list.is_empty() {
        state.remove(&BYPASS.into());
    } else {
        state.insert(BYPASS.into(), Tag::IntArray(list.to_vec().into()));
    }
}

/// The results of a sideways or upward pair: into a depot under the next block along the facing
/// (not upwards), else out of the far side at `centre + .55 * facing`, moving
/// `.25` along a horizontal facing or `.5` up.
/// How far past the gap's centre a sideways result starts: the gap's half (.5), an item's half
/// width (.125) and a margin, so it touches no part of the controller's collision.
const OUT_SIDEWAYS: f64 = 0.64;

fn throw_out(
    host: &mut dyn ServerHost,
    level: LevelRef,
    gap: [i32; 3],
    facing: Dir,
    slots: &mut [Option<ItemStack>],
    bypass: &mut Vec<i32>,
) -> bool {
    if facing != Dir::Up {
        let n = facing.normal();
        let next = [gap[0] + n[0], gap[1] - 1, gap[2] + n[2]];
        if level.block(&*host, next).map(|b| b.id(&*host)).as_deref() == Some("create:depot") {
            if let Some(mut held) = depot::read_slots(&*host, level, next, depot::SLOTS) {
                let mut moved = false;
                for slot in slots.iter_mut() {
                    let Some(stack) = slot.take() else { continue };
                    if let Some(left) = items::insert(&*host, &mut held, 0..1, stack) {
                        *slot = Some(left);
                    } else {
                        moved = true;
                    }
                }
                if moved {
                    depot::write_slots(host, level, next, &held);
                }
            }
            return true;
        }
    }
    let n = facing.normal().map(f64::from);
    // Create throws from .55 past the centre and lets the result through the controller's
    // collision (`BypassCrushingWheel`). The engine has one collision shape for every entity, and
    // a result overlapping it by a hair was pushed by the game towards the nearest open block,
    // which is the gap: the wheels pulled it in and crushed it again (cobblestone came out as
    // sand). Sideways, it starts just clear of the gap (half an item's width and a little more).
    let out = if facing == Dir::Up { 0.55 } else { OUT_SIDEWAYS };
    let at = [
        gap[0] as f64 + 0.5 + out * n[0],
        gap[1] as f64 + 0.5 + out * n[1],
        gap[2] as f64 + 0.5 + out * n[2],
    ];
    let motion = [0.25 * n[0], if facing == Dir::Up { 0.5 } else { 0.0 }, 0.25 * n[2]];
    for slot in slots.iter_mut() {
        if let Some(stack) = slot.take()
            && let Ok(Some(entity)) = level.spawn_item_with_motion(host, at[0], at[1], at[2], stack, motion, 10)
        {
            bypass.push(entity.id() as i32);
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wheels_across_x_turning_apart_crush_down() {
        // Wheels on axis z, the partner east: z x x = up, so the west wheel turning negative
        // crushes down.
        assert_eq!(
            controller_facing(Axis::Z, Dir::East, -64.0),
            Some(Dir::Down)
        );
        assert_eq!(controller_facing(Axis::Z, Dir::East, 64.0), Some(Dir::Up));
        // The east wheel (partner west, turning the other way) agrees.
        assert_eq!(controller_facing(Axis::Z, Dir::West, 64.0), Some(Dir::Down));
        // Axis x, partner south: x x z = down.
        assert_eq!(
            controller_facing(Axis::X, Dir::South, 64.0),
            Some(Dir::Down)
        );
    }

    #[test]
    fn a_single_item_steps_at_the_cap_and_a_stack_by_its_log() {
        assert_eq!(processing_step(5.12, 1, false), 20.0);
        assert_eq!(processing_step(5.12, 64, false), 5.12 / 6.0);
        assert_eq!(processing_step(0.1, 64, true), 0.25);
    }
}
