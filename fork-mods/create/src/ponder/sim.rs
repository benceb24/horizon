//! What `PonderLevel.tick` runs in a scene: items riding belts (`BeltInventory.tick`), loose
//! items and mobs, particles, mixers going down and up, and the outliner's fading.

use mod_api::{ClientHost, Compound, ItemStack, Tag};

use super::level::SceneLevel;
use super::scene::{Link, Play, Shape};
use super::selection::{Dir, Pos, V3, vadd, vlerp};
use crate::kinetics::world::{SPEED, bool_tag, f32_tag, get_f32};
use crate::logistics::belt::{self, Line, Slope, Transported};

/// A small seeded random source: scenes replay alike.
#[derive(Clone, Debug)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed ^ 0x9E37_79B9_7F4A_7C15)
    }
    pub fn next_f64(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    pub fn next_f32(&mut self) -> f32 {
        self.next_f64() as f32
    }
}

/// A stack on a belt (`TransportedItemStack`), with the link the scene gave it.
#[derive(Clone, Debug)]
pub struct BeltItem {
    pub link: Link,
    /// The belt's start part, which keeps (and draws) its items.
    pub start: Pos,
    pub t: Transported,
}

#[derive(Clone, Debug)]
pub enum EntityKind {
    /// `ItemEntity`.
    Item { stack: ItemStack, age: i32 },
    /// A mob (`createEntity`): its type and saved fields (a sheep's `Color`, `Sheared`).
    Mob { id: String, yaw: f32, data: Compound },
    /// `ParrotElement` and its pose.
    Parrot { pose: ParrotPose, flap: f32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParrotPose {
    FacePointOfInterest,
    FaceCursor,
    Flappy,
    Dance,
}

#[derive(Clone, Debug)]
pub struct Entity {
    pub pos: V3,
    pub prev: V3,
    pub vel: V3,
    pub kind: EntityKind,
}

#[derive(Clone, Debug)]
pub enum ParticleKind {
    /// `DustParticleOptions`: a coloured speck.
    Dust { argb: u32, size: f32 },
    /// `ItemParticleOption`: a crumb of an item.
    Item(ItemStack),
    /// `RotationIndicatorParticle`: specks circling an axis.
    Orbit { center: V3, axis: usize, radius: f64, degrees_per_tick: f64, angle: f64, argb: u32 },
}

#[derive(Clone, Debug)]
pub struct Particle {
    pub pos: V3,
    pub prev: V3,
    pub vel: V3,
    pub age: i32,
    pub life: i32,
    pub gravity: f64,
    pub kind: ParticleKind,
}

/// A mixer going down, mixing at the bottom for a while, then back up.
#[derive(Clone, Debug)]
pub struct MixerRun {
    pub pos: Pos,
    pub started: i32,
    pub bottom_ticks: i32,
}

pub fn tick_outlines(play: &mut Play) {
    play.outlines.retain(|_, o| {
        o.prev_ttl = o.ttl;
        o.ttl -= 1;
        if let (Shape::Box { from, to, prev_from, prev_to }, Some((tf, tt))) = (&mut o.shape, o.target) {
            *prev_from = *from;
            *prev_to = *to;
            *from = vlerp(0.5, *from, tf);
            *to = vlerp(0.5, *to, tt);
        }
        o.ttl >= -8
    });
}

/// `PonderLevel.tick`: block entities and entities, then particles.
pub fn tick_world(play: &mut Play, host: &dyn ClientHost) {
    tick_belts(play, host);
    tick_entities(play);
    tick_mixers(play);
    let mut kept = Vec::with_capacity(play.particles.len());
    for mut p in std::mem::take(&mut play.particles) {
        p.prev = p.pos;
        p.age += 1;
        if p.age >= p.life {
            continue;
        }
        match &mut p.kind {
            ParticleKind::Orbit { center, axis, radius, degrees_per_tick, angle, .. } => {
                *angle += *degrees_per_tick;
                p.pos = orbit_point(*center, *axis, *radius, *angle);
            }
            _ => {
                p.vel[1] -= p.gravity;
                p.pos = vadd(p.pos, p.vel);
                p.vel = [p.vel[0] * 0.96, p.vel[1] * 0.96, p.vel[2] * 0.96];
            }
        }
        kept.push(p);
    }
    play.particles = kept;
}

pub fn orbit_point(center: V3, axis: usize, radius: f64, angle: f64) -> V3 {
    let (s, c) = angle.to_radians().sin_cos();
    let (a, b) = (c * radius, s * radius);
    match axis {
        0 => [center[0], center[1] + a, center[2] + b],
        1 => [center[0] + a, center[1], center[2] + b],
        _ => [center[0] + a, center[1] + b, center[2]],
    }
}

/// The belt `pos` is part of, in the scene's blocks: the line and `pos`'s index on it.
pub fn belt_line(level: &SceneLevel, pos: Pos) -> Option<(Line, i32)> {
    let state = level.state(pos)?;
    if state.name != "create:belt" {
        return None;
    }
    let facing = state.get("facing").and_then(Dir::parse).unwrap_or(Dir::North);
    let slope = Slope::parse(state.get("slope").unwrap_or("horizontal"));
    let step = belt::step(facing, slope);
    let is_belt = |p: Pos| level.state(p).is_some_and(|s| s.name == "create:belt");
    let mut start = pos;
    let mut index = 0;
    for _ in 0..=belt::MAX_LENGTH {
        if level.state(start).and_then(|s| s.get("part").map(str::to_string)).as_deref() == Some("start") {
            break;
        }
        let back = [start[0] - step[0], start[1] - step[1], start[2] - step[2]];
        if !is_belt(back) {
            break;
        }
        start = back;
        index += 1;
    }
    let mut len = 1;
    let mut p = start;
    for _ in 0..=belt::MAX_LENGTH {
        if level.state(p).and_then(|s| s.get("part").map(str::to_string)).as_deref() == Some("end") {
            break;
        }
        let next = [p[0] + step[0], p[1] + step[1], p[2] + step[2]];
        if !is_belt(next) {
            break;
        }
        p = next;
        len += 1;
    }
    Some((Line { start, facing, slope, len }, index))
}

/// Writes the items of the belt starting at `start` into its start part's data.
pub fn write_belt(play: &mut Play, host: &dyn ClientHost, start: Pos) {
    let items: Vec<Transported> =
        play.belt_items.iter().filter(|b| b.start == start).map(|b| b.t.clone()).collect();
    let tag = belt::items_tag(host, &items);
    if let Some(nbt) = play.level.nbt_mut(start) {
        nbt.insert(belt::INVENTORY.into(), tag);
    }
}

/// `BeltInventory.tick` for every belt holding items.
fn tick_belts(play: &mut Play, host: &dyn ClientHost) {
    let mut starts: Vec<Pos> = play.belt_items.iter().map(|b| b.start).collect();
    starts.sort_unstable();
    starts.dedup();
    for start in starts {
        let Some((line, _)) = belt_line(&play.level, start) else {
            play.belt_items.retain(|b| b.start != start);
            continue;
        };
        let speed = play.level.get(start).and_then(|b| b.nbt.as_ref()).map(|n| get_f32(n, SPEED)).unwrap_or(0.0);
        let v = belt::chain_speed(line.facing, speed);
        let len = line.len as f32;
        let positive = v > 0.0;
        // What lies past the end the items run to.
        let beyond = line.segment(if positive { line.len } else { -1 });
        let beyond_name = play.level.name(beyond).to_string();
        let depot = beyond_name == "create:depot";
        let open = play.level.is_air(beyond);
        let margin = if open { 0.0 } else if depot { 0.25 } else { 0.45 };
        let mut items: Vec<usize> =
            (0..play.belt_items.len()).filter(|&i| play.belt_items[i].start == start).collect();
        for &i in &items {
            let t = &mut play.belt_items[i].t;
            t.prev = t.pos;
        }
        if v == 0.0 {
            write_belt(play, host, start);
            continue;
        }
        // Front first.
        items.sort_by(|&a, &b| {
            let (pa, pb) = (play.belt_items[a].t.pos, play.belt_items[b].t.pos);
            let o = pa.partial_cmp(&pb).unwrap_or(std::cmp::Ordering::Equal);
            if positive { o.reverse() } else { o }
        });
        let mut front: Option<f32> = None;
        let mut leaving: Vec<usize> = Vec::new();
        for &i in &items {
            let t = &mut play.belt_items[i].t;
            if t.locked {
                front = Some(t.pos);
                continue;
            }
            let mut movement = v;
            if let Some(f) = front {
                let diff = f - t.pos;
                movement = if positive { movement.min(diff - 1.0).max(0.0) } else { movement.max(diff + 1.0).min(0.0) };
            }
            let next = t.pos + movement;
            let limit = if positive { len - margin } else { margin };
            let past = if positive { next > limit } else { next < limit };
            if past {
                if open || depot {
                    leaving.push(i);
                    t.pos = if open { next } else { limit };
                } else {
                    t.pos = limit;
                }
            } else {
                t.pos = next;
            }
            front = Some(t.pos);
        }
        // Off the end: thrown off (`eject`) or onto the depot there.
        leaving.sort_unstable();
        for &i in leaving.iter().rev() {
            if depot {
                let full = depot_held(play, host, beyond).is_some();
                if full {
                    let t = &mut play.belt_items[i].t;
                    t.pos = if positive { len - margin } else { margin };
                    continue;
                }
                let b = play.belt_items.remove(i);
                set_depot_held(play, host, beyond, Some(b.t.stack));
                continue;
            }
            let b = play.belt_items.remove(i);
            let at = line.point(b.t.pos);
            let dir = belt::movement(line.facing, speed).normal();
            let s = (v.abs() as f64).max(1.0 / 8.0);
            let id = 1_000_000 + play.ticks as u32 * 8 + i as u32;
            play.entities.insert(
                id,
                Entity {
                    pos: [at[0], at[1] - 0.5 + 15.0 / 16.0, at[2]],
                    prev: [at[0], at[1] - 0.5 + 15.0 / 16.0, at[2]],
                    vel: [dir[0] as f64 * s, 1.0 / 8.0, dir[2] as f64 * s],
                    kind: EntityKind::Item { stack: b.t.stack, age: 0 },
                },
            );
        }
        write_belt(play, host, start);
    }
}

/// The stack held on a depot (`Display` slot 0).
pub fn depot_held(play: &Play, host: &dyn ClientHost, pos: Pos) -> Option<ItemStack> {
    let nbt = play.level.get(pos)?.nbt.as_ref()?;
    crate::processing::items::read_display(host, nbt).into_iter().next().flatten()
}

pub fn set_depot_held(play: &mut Play, host: &dyn ClientHost, pos: Pos, stack: Option<ItemStack>) {
    if let Some(nbt) = play.level.nbt_mut(pos) {
        let mut slots = crate::processing::items::read_display(host, nbt);
        if slots.is_empty() {
            slots.push(None);
        }
        slots[0] = stack;
        nbt.insert(crate::processing::items::DISPLAY.into(), crate::processing::items::display(host, &slots));
    }
}

/// Adds a stack to a block's `Display` list (a basin's contents).
pub fn add_display(play: &mut Play, host: &dyn ClientHost, pos: Pos, stack: ItemStack) {
    if let Some(nbt) = play.level.nbt_mut(pos) {
        let mut slots = crate::processing::items::read_display(host, nbt);
        slots.retain(Option::is_some);
        slots.push(Some(stack));
        nbt.insert(crate::processing::items::DISPLAY.into(), crate::processing::items::display(host, &slots));
    }
}

pub fn clear_display(play: &mut Play, pos: Pos) {
    if let Some(nbt) = play.level.nbt_mut(pos) {
        nbt.remove(&crate::processing::items::DISPLAY.into());
    }
}

fn solid(level: &SceneLevel, p: Pos) -> bool {
    !level.is_air(p)
}

fn tick_entities(play: &mut Play) {
    let mut gone = Vec::new();
    let poi = play.poi;
    for (&link, e) in play.entities.iter_mut() {
        e.prev = e.pos;
        match &mut e.kind {
            EntityKind::Item { age, .. } => {
                *age += 1;
                e.vel[1] -= 0.04;
                let mut next = vadd(e.pos, e.vel);
                let cell = [next[0].floor() as i32, next[1].floor() as i32, next[2].floor() as i32];
                // Into a basin: caught (`BasinBlock.updateEntityAfterFallOn`).
                if play.level.name(cell) == "create:basin" && next[1] - cell[1] as f64 <= 0.9 {
                    gone.push(link);
                    continue;
                }
                if e.vel[1] < 0.0 && solid(&play.level, cell) {
                    next[1] = cell[1] as f64 + 1.0;
                    e.vel = [e.vel[0] * 0.6, 0.0, e.vel[2] * 0.6];
                }
                e.pos = next;
                e.vel = [e.vel[0] * 0.98, e.vel[1] * 0.98, e.vel[2] * 0.98];
                if e.pos[1] < -10.0 {
                    gone.push(link);
                }
            }
            EntityKind::Mob { .. } => {}
            EntityKind::Parrot { pose, flap } => {
                let moving = e.vel != [0.0; 3];
                *flap = if moving || *pose == ParrotPose::Flappy { *flap + 1.0 } else { 0.0 };
                let _ = poi;
            }
        }
    }
    for l in gone {
        play.entities.remove(&l);
    }
}

fn tick_mixers(play: &mut Play) {
    let now = play.current;
    let mut done = Vec::new();
    for (i, m) in play.mixers.iter().enumerate() {
        let bottom_end = m.started + 20 + m.bottom_ticks;
        if now == bottom_end {
            play.clocks.insert((m.pos, crate::processing::mixer::RESUME), play.time);
        }
        if now >= bottom_end + 20 {
            done.push(i);
        }
    }
    for i in done.into_iter().rev() {
        let m = play.mixers.remove(i);
        play.clocks.remove(&(m.pos, crate::processing::mixer::START));
        play.clocks.remove(&(m.pos, crate::processing::mixer::RESUME));
        if let Some(nbt) = play.level.nbt_mut(m.pos) {
            nbt.insert(crate::processing::mixer::RUNNING.into(), bool_tag(false));
        }
    }
}

/// Sets `Speed` on every kinetic block in `positions`.
pub fn set_speed(level: &mut SceneLevel, host: &dyn ClientHost, positions: impl Iterator<Item = Pos>, f: impl Fn(f32) -> f32) {
    let ps: Vec<Pos> = positions.collect();
    for p in ps {
        let Some(b) = level.get(p) else { continue };
        if !is_kinetic(host, &b.state) {
            continue;
        }
        let Some(nbt) = level.nbt_mut(p) else { continue };
        let v = f(get_f32(nbt, SPEED));
        nbt.insert(SPEED.into(), f32_tag(v));
    }
}

pub fn is_kinetic(host: &dyn ClientHost, state: &crate::schematics::core::template::State) -> bool {
    super::level::state_id(host, state)
        .and_then(|s| crate::kinetics::world::describe_state(host, s))
        .is_some()
}

/// `SpeedLevel.of(speed).getColor()`.
pub fn speed_color(speed: f32) -> u32 {
    let s = speed.abs();
    if s == 0.0 {
        0xFFFFFF
    } else if s < 30.0 {
        0x22FF22
    } else if s < 100.0 {
        0x0084FF
    } else {
        0xFF55FF
    }
}

pub fn long_tag(v: i64) -> Tag {
    Tag::Long(v)
}

/// Writes the timed keys (`Start`, `Resume`) as the scene time they began: the scene's clock
/// drives the scene's block entities (`SceneLayers::entity_clock`).
pub fn apply_clocks(play: &Play, nbt: &mut Compound, pos: Pos) {
    for ((p, key), at) in &play.clocks {
        if *p == pos {
            nbt.insert((*key).into(), long_tag(*at as i64));
        }
    }
}
