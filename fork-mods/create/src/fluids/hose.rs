//! The hose pulley moves its intake with the shaft. Once stopped, its side port
//! exchanges whole world sources through a 1.5-bucket buffer.

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::sync::Mutex;

use mod_api::{
    Compound, Direction, FluidResource, FluidStack, Host, LevelRef, ResourceHandler, ServerHost,
    Transaction,
};

use crate::kinetics::geometry::Dir;
use crate::kinetics::world::{SPEED, block_data, bool_tag, f32_tag, get_bool, get_f32};

use super::{BUCKET, DIRECTIONS, Pos, offset, open_end, pipes, stack_of, tanks};

pub const OFFSET: &str = "HoseOffset";
pub const MOVING: &str = "HoseMoving";
const BUFFER: &str = "HoseBuffer";
const BUFFER_CAPACITY: u32 = 1500;
const RANGE_SQUARED: i32 = 128 * 128;
const BOTTOMLESS: usize = 10_000;
const SEARCH_PER_TICK: usize = 256;

pub fn clock(facing: Dir) -> Dir {
    match facing {
        Dir::North => Dir::East,
        Dir::East => Dir::South,
        Dir::South => Dir::West,
        Dir::West => Dir::North,
        _ => facing,
    }
}

fn tip(pos: Pos, extension: f32) -> Pos {
    [pos[0], pos[1] - extension.ceil() as i32, pos[2]]
}

pub fn tick(host: &dyn Host, level: LevelRef, pos: Pos, nbt: &mut Compound) -> bool {
    let speed = get_f32(nbt, SPEED);
    let before = get_f32(nbt, OFFSET);
    let was_moving = get_bool(nbt, MOVING);
    let mut extension = if speed == 0.0 {
        before.round()
    } else {
        before + speed / 512.0
    };
    let mut moving = speed != 0.0 && extension > 0.0;
    extension = extension.max(0.0);
    if extension > before {
        let at = tip(pos, extension);
        let passable = level.is_loaded(host, at)
            && pipes::state_at(host, level, at)
                .is_some_and(|(id, _)| pipes::replaceable(host, level, at, &id));
        if !passable {
            extension = extension.floor();
            moving = false;
        }
    }
    if before == extension && was_moving == moving {
        return false;
    }
    nbt.insert(OFFSET.into(), f32_tag(extension));
    nbt.insert(MOVING.into(), bool_tag(moving));
    true
}

#[derive(Default)]
struct Body {
    start: Pos,
    id: String,
    time: i64,
    searched_at: Option<i64>,
    visited: HashSet<Pos>,
    frontier: VecDeque<(Pos, u32)>,
    sources: BTreeSet<(i32, u32, Pos)>,
    wet: usize,
    infinite: bool,
}

impl Body {
    fn new(start: Pos, id: &str, time: i64) -> Self {
        Self {
            start,
            id: id.into(),
            time,
            visited: HashSet::from([start]),
            frontier: VecDeque::from([(start, 0)]),
            ..Self::default()
        }
    }

    fn extend(&mut self, host: &dyn Host, level: LevelRef, time: i64) {
        if self.searched_at == Some(time) || self.frontier.is_empty() {
            return;
        }
        self.searched_at = Some(time);
        let mut budget = SEARCH_PER_TICK;
        while budget > 0 {
            let Some((at, distance)) = self.frontier.pop_front() else {
                break;
            };
            self.wet += 1;
            if world_fluid(host, level, at).is_some_and(|(id, source)| id == self.id && source) {
                self.sources.insert((at[1], distance, at));
            }
            if self.wet >= BOTTOMLESS
                && !self.sources.is_empty()
                && host.fluid_in_tag(&self.id, "create:bottomless/allow") == Some(true)
            {
                self.infinite = true;
                self.frontier.clear();
                break;
            }
            for side in DIRECTIONS.into_iter().filter(|d| *d != Direction::Down) {
                let next = offset(at, side);
                if in_range(self.start, next)
                    && self.visited.insert(next)
                    && world_fluid(host, level, next).is_some_and(|(id, _)| id == self.id)
                {
                    self.frontier.push_back((next, distance + 1));
                }
            }
            budget -= 1;
        }
    }
}

type Bodies = HashMap<(LevelRef, Pos), Body>;
static BODIES: Mutex<Option<Bodies>> = Mutex::new(None);

fn world_fluid(host: &dyn Host, level: LevelRef, at: Pos) -> Option<(String, bool)> {
    if !level.is_loaded(host, at) {
        return None;
    }
    let fluid = level.fluid_state(host, at)?;
    if fluid.is_empty() {
        return None;
    }
    Some((open_end::fluid_id_of(host, &fluid)?, fluid.source))
}

fn in_range(start: Pos, at: Pos) -> bool {
    (0..3).map(|i| (start[i] - at[i]).pow(2)).sum::<i32>() <= RANGE_SQUARED
}

struct Source {
    at: Pos,
    stack: FluidStack,
    infinite: bool,
}

pub struct Hose {
    pub level: LevelRef,
    pub pos: Pos,
}

impl Hose {
    fn state(&self, host: &dyn Host) -> Option<(Option<FluidStack>, Option<Pos>)> {
        let nbt = block_data(host, self.level, self.pos)?;
        let extension = get_f32(&nbt, OFFSET);
        let start = (extension > 0.0 && !get_bool(&nbt, MOVING)).then(|| tip(self.pos, extension));
        Some((
            tanks::read_from(host, &nbt, BUFFER, 1).pop().flatten(),
            start,
        ))
    }

    fn source(&self, host: &dyn Host, start: Pos) -> Option<Source> {
        let (id, _) = world_fluid(host, self.level, start)?;
        let time = self.level.game_time(host)?;
        let mut all = BODIES.lock().unwrap();
        let bodies = all.get_or_insert_default();
        if time.rem_euclid(160) == 0 {
            bodies.retain(|(level, _), body| *level != self.level || time - body.time < 320);
        }
        let body = bodies.entry((self.level, self.pos)).or_default();
        if body.id != id || body.start != start || time < body.time || time - body.time >= 160 {
            *body = Body::new(start, &id, time);
        }
        body.extend(host, self.level, time);
        if !body.frontier.is_empty() {
            return None;
        }
        while let Some(&next @ (_, _, at)) = body.sources.last() {
            if world_fluid(host, self.level, at)
                .is_some_and(|(fluid, source)| source && id == fluid)
            {
                return Some(Source {
                    at,
                    stack: stack_of(host, &id, BUCKET)?,
                    infinite: body.infinite,
                });
            }
            body.sources.remove(&next);
        }
        None
    }

    fn deposit(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        start: Pos,
        fluid: &FluidStack,
    ) -> bool {
        if !open_end::has_world_form(host, fluid) {
            return false;
        }
        if self
            .source(host, start)
            .is_some_and(|source| source.infinite && super::same(&source.stack, fluid))
        {
            // Create's default accepts incoming fluid without changing bottomless bodies.
            return true;
        }
        let Some(id) = super::fluid_id(host, fluid) else {
            return false;
        };
        let Some(key) = fluid.key() else { return false };
        let mut queue = BTreeSet::from([(start[1], 0_u32, start)]);
        let mut seen = HashSet::from([start]);
        let mut connected = 0;
        while let Some((_, distance, at)) = queue.pop_first() {
            if !self.level.is_loaded(host, at) {
                continue;
            }
            match world_fluid(host, self.level, at) {
                Some((other, _)) if other != id => continue,
                Some((_, true)) => {}
                _ if self.level.place_fluid(host, at, key, None, false, tx) => return true,
                _ => continue,
            }
            connected += 1;
            if connected >= BOTTOMLESS {
                return true;
            }
            for side in DIRECTIONS.into_iter().filter(|d| *d != Direction::Up) {
                let next = offset(at, side);
                if in_range(start, next) && seen.insert(next) {
                    queue.insert((next[1], distance + 1, next));
                }
            }
        }
        false
    }
}

impl ResourceHandler<FluidResource> for Hose {
    fn size(&self, _: &mut dyn ServerHost) -> usize {
        1
    }

    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<FluidResource> {
        if index != 0 {
            return None;
        }
        let (buffer, start) = self.state(host)?;
        let fluid = buffer.or_else(|| Some(self.source(host, start?)?.stack))?;
        Some(FluidResource::of(&fluid))
    }

    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        if index != 0 {
            return 0;
        }
        let Some((buffer, start)) = self.state(host) else {
            return 0;
        };
        buffer.map_or_else(
            || {
                start
                    .and_then(|start| self.source(host, start))
                    .map_or(0, |_| BUCKET)
            },
            |b| b.amount,
        )
    }

    fn capacity(&self, _: &mut dyn ServerHost, index: usize, _: &FluidResource) -> u32 {
        if index == 0 { BUFFER_CAPACITY } else { 0 }
    }

    fn insert(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        index: usize,
        resource: &FluidResource,
        amount: u32,
    ) -> u32 {
        if index != 0 || amount == 0 {
            return 0;
        }
        let Some((buffer, start)) = self.state(host) else {
            return 0;
        };
        if buffer.as_ref().is_some_and(|b| !resource.matches(b)) {
            return 0;
        }
        let held = buffer.as_ref().map_or(0, |b| b.amount);
        let put = amount.min(BUFFER_CAPACITY + BUCKET - held);
        let mut total = held + put;
        if total >= BUCKET
            && start.is_some_and(|start| self.deposit(host, tx, start, &resource.to_stack(BUCKET)))
        {
            total -= BUCKET;
        }
        let final_amount = total.min(BUFFER_CAPACITY);
        if !tanks::write(
            host,
            self.level,
            self.pos,
            BUFFER,
            &[(final_amount > 0).then(|| resource.to_stack(final_amount))],
        ) {
            return 0;
        }
        put - (total - final_amount)
    }

    fn extract(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        index: usize,
        resource: &FluidResource,
        amount: u32,
    ) -> u32 {
        if index != 0 || amount == 0 {
            return 0;
        }
        let Some((buffer, start)) = self.state(host) else {
            return 0;
        };
        if buffer.as_ref().is_some_and(|b| !resource.matches(b)) {
            return 0;
        }
        let mut held = buffer.as_ref().map_or(0, |b| b.amount);
        if held < BUCKET
            && held + BUCKET <= BUFFER_CAPACITY.saturating_add(amount)
            && let Some(source) = start.and_then(|start| self.source(host, start))
            && resource.matches(&source.stack)
            && (source.infinite || self.level.pickup_fluid(host, source.at, None, tx).is_some())
        {
            held += BUCKET;
        }
        let taken = amount.min(held);
        let left = held - taken;
        if taken > 0
            && tanks::write(
                host,
                self.level,
                self.pos,
                BUFFER,
                &[(left > 0).then(|| resource.to_stack(left))],
            )
        {
            taken
        } else {
            0
        }
    }
}

pub fn accepts_side(host: &dyn Host, level: LevelRef, pos: Pos, side: Option<Direction>) -> bool {
    let Some(side) = side else { return true };
    let Some(facing) = level
        .block_property(host, pos, "facing")
        .and_then(|v| Dir::parse(&v))
    else {
        return false;
    };
    super::dir_name(side) == clock(facing).opposite().name()
}
