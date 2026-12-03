//! The kinetic network's game glue: which blocks changed, reading the world around them, and
//! writing each block's speed into its block entity for clients to draw.
//!
//! Changes are queued as they happen (`on_block_state_change`, a crank turned, a water wheel's
//! flow) and solved once per level tick, after the block entities ticked (`level_tick_post`):
//! one pass over the networks the changes touch, however many blocks changed.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Mutex;

use mod_api::{BlockState, Compound, HostBlockStates, LevelRef, ServerHost, Tag};

use super::geometry::{Dir, NEIGHBOURHOOD, add};
use super::kinds::{Desc, Generator, describe};
use super::network::{Node, Pos, gather, solve};

/// The most blocks one solve follows from a change; a bigger network is solved in part.
const LIMIT: usize = 4096;

/// The block entity fields the network writes, which clients receive.
pub const SPEED: &str = "Speed";
pub const THEORETICAL: &str = "Theoretical";
pub const OVERSTRESSED: &str = "Overstressed";
pub const STRESS: &str = "Stress";
pub const CAPACITY: &str = "Capacity";
/// A hand crank's ticks of turning left (`HandCrankBlockEntity.inUse`) and its direction.
pub const IN_USE: &str = "InUse";
pub const BACKWARDS: &str = "Backwards";
/// A water wheel's flow (`WaterWheelBlockEntity.flowScore`).
pub const FLOW: &str = "FlowScore";
/// A creative motor's set speed (`generatedSpeed`, 16 by default).
pub const MOTOR_SPEED: &str = "MotorSpeed";

/// A large wheel or structure block's change: position, old state, new state.
type WheelChange = (Pos, BlockState, BlockState);

/// What the server keeps between ticks: the positions that changed, per dimension.
#[derive(Default)]
pub struct Kinetics {
    pending: Mutex<BTreeMap<String, BTreeSet<Pos>>>,
    /// Block entities whose ticks changed what clients draw: sent after the level's tick.
    syncs: Mutex<BTreeMap<String, BTreeSet<Pos>>>,
    /// Large water wheel and structure blocks that changed: (position, old state, new state).
    wheels: Mutex<BTreeMap<String, Vec<WheelChange>>>,
    /// Descriptions by block state: they depend on the state alone.
    cache: Mutex<HashMap<BlockState, Option<Desc>>>,
}

pub fn get_f32(nbt: &Compound, key: &str) -> f32 {
    match nbt.get(&key.into()) {
        Some(Tag::Float(bits)) => f32::from_bits(*bits),
        Some(Tag::Double(bits)) => f64::from_bits(*bits) as f32,
        Some(Tag::Int(v)) => *v as f32,
        _ => 0.0,
    }
}

pub fn get_i32(nbt: &Compound, key: &str) -> i32 {
    match nbt.get(&key.into()) {
        Some(Tag::Int(v)) => *v,
        Some(Tag::Byte(v)) => *v as i32,
        Some(Tag::Short(v)) => *v as i32,
        _ => 0,
    }
}

pub fn get_bool(nbt: &Compound, key: &str) -> bool {
    get_i32(nbt, key) != 0
}

pub fn f32_tag(v: f32) -> Tag {
    Tag::Float(v.to_bits())
}

pub fn bool_tag(v: bool) -> Tag {
    Tag::Byte(v as i8)
}

/// The path of a block in Create's namespace, from its full id.
pub fn create_path(id: &str) -> Option<&str> {
    id.strip_prefix("create:")
}

/// Describe a block state: its block's name and properties read through the host's tables.
pub fn describe_state(host: &dyn mod_api::Host, state: BlockState) -> Option<Desc> {
    let states = host.block_states();
    let name = mod_api::BlockMetadata::name(&states, state.block())
        .ok()?
        .to_owned();
    let path = create_path(&name)?;
    let prop = |key: &str| {
        state
            .property(&states, key)
            .ok()
            .flatten()
            .map(str::to_owned)
    };
    describe(path, &prop)
}

impl Kinetics {
    /// Note a change at `pos`: the networks it touches are solved after this level's tick.
    pub fn changed(&self, dimension: &str, pos: Pos) {
        self.pending
            .lock()
            .unwrap()
            .entry(dimension.to_owned())
            .or_default()
            .insert(pos);
    }

    /// A large water wheel or one of its structure blocks changed at `pos`.
    pub fn wheel_changed(&self, dimension: &str, pos: Pos, old: BlockState, new: BlockState) {
        let mut wheels = self.wheels.lock().unwrap();
        let list = wheels.entry(dimension.to_owned()).or_default();
        if !list.contains(&(pos, old, new)) {
            list.push((pos, old, new));
        }
    }

    fn apply_wheels(&self, host: &mut dyn ServerHost, level: LevelRef) {
        use super::large_wheel::{self as lw, STRUCTURE, WHEEL};
        let Some(work) = self.wheels.lock().unwrap().remove(level.dimension_id()) else {
            return;
        };
        for (pos, old, new) in work {
            let states = host.block_states();
            let name = |s: BlockState| {
                mod_api::BlockMetadata::name(&states, s.block())
                    .map(str::to_owned)
                    .unwrap_or_default()
            };
            let prop =
                |s: BlockState, k: &str| s.property(&states, k).ok().flatten().map(str::to_owned);
            let (old_name, new_name) = (name(old), name(new));
            let old_axis = prop(old, "axis").and_then(|a| super::geometry::Axis::parse(&a));
            let new_axis = prop(new, "axis").and_then(|a| super::geometry::Axis::parse(&a));
            let old_facing = prop(old, "facing").and_then(|f| Dir::parse(&f));
            if new_name == WHEEL
                && let Some(axis) = new_axis
            {
                lw::placed(host, level, pos, axis);
            }
            if old_name == WHEEL
                && new_name != WHEEL
                && let Some(axis) = old_axis
            {
                lw::removed(host, level, pos, axis);
            }
            if old_name == STRUCTURE
                && new_name != STRUCTURE
                && let Some(facing) = old_facing
            {
                let master = lw::master(&*host, level, pos, facing);
                lw::structure_removed(host, level, master);
            }
        }
    }

    /// Send the block entity at `pos` to clients after this level's tick.
    pub fn sync(&self, dimension: &str, pos: Pos) {
        self.syncs
            .lock()
            .unwrap()
            .entry(dimension.to_owned())
            .or_default()
            .insert(pos);
    }

    pub fn forget_dimension(&self, dimension: &str) {
        self.pending.lock().unwrap().remove(dimension);
    }

    fn desc(&self, host: &dyn mod_api::Host, state: BlockState) -> Option<Desc> {
        if let Some(d) = self.cache.lock().unwrap().get(&state) {
            return *d;
        }
        let d = describe_state(host, state);
        self.cache.lock().unwrap().insert(state, d);
        d
    }

    /// Solve the networks the changes in `level` touched.
    pub fn tick(&self, host: &mut dyn ServerHost, level: LevelRef) {
        self.apply_wheels(host, level);
        let syncs = self.syncs.lock().unwrap().remove(level.dimension_id());
        for pos in syncs.into_iter().flatten() {
            host.block_entity_sync(pos);
        }
        let Some(changed) = self.pending.lock().unwrap().remove(level.dimension_id()) else {
            return;
        };
        if changed.is_empty() {
            return;
        }
        let mut seeds = BTreeSet::new();
        for pos in &changed {
            seeds.insert(*pos);
            for off in NEIGHBOURHOOD {
                seeds.insert(add(*pos, off));
            }
        }
        // Solve each connected group once.
        let mut done: BTreeSet<Pos> = BTreeSet::new();
        for seed in seeds {
            if done.contains(&seed) {
                continue;
            }
            let nodes = gather([seed], |p| self.node(&*host, level, p), LIMIT);
            if nodes.is_empty() {
                continue;
            }
            done.extend(nodes.keys().copied());
            let solution = solve(&nodes, &changed);
            if !solution.breaks.is_empty() {
                for pos in &solution.breaks {
                    // Breaking the block is a change: the network is solved again next tick.
                    let _ = level.destroy_block(host, *pos, true, None, false);
                }
                continue;
            }
            for (pos, outcome) in &solution.outcomes {
                let totals = outcome
                    .network
                    .map(|n| solution.networks[n])
                    .unwrap_or_default();
                let speed = solution.effective_speed(*pos);
                self.write(
                    host,
                    level,
                    *pos,
                    speed,
                    outcome.speed,
                    totals.overstressed(),
                    totals.stress,
                    totals.capacity,
                );
            }
        }
    }

    fn node(&self, host: &dyn mod_api::Host, level: LevelRef, pos: Pos) -> Option<Node> {
        if !level.is_loaded(host, pos) {
            return None;
        }
        let state = level.block_state(host, pos)?;
        let desc = self.desc(host, state)?;
        let generated = match desc.generator {
            Generator::None => 0.0,
            _ => generated_speed(&desc, &block_data(host, level, pos).unwrap_or_default()),
        };
        Some(Node { desc, generated })
    }

    #[allow(clippy::too_many_arguments)]
    fn write(
        &self,
        host: &mut dyn ServerHost,
        level: LevelRef,
        pos: Pos,
        speed: f32,
        theoretical: f32,
        overstressed: bool,
        stress: f32,
        capacity: f32,
    ) {
        let Some(entity) = host.block_entity(level, pos) else {
            return;
        };
        let old = entity.data(&*host).unwrap_or_default();
        let same = get_f32(&old, SPEED) == speed
            && get_f32(&old, THEORETICAL) == theoretical
            && get_bool(&old, OVERSTRESSED) == overstressed
            && get_f32(&old, STRESS) == stress
            && get_f32(&old, CAPACITY) == capacity;
        if same {
            return;
        }
        let mut data = Compound::new();
        data.insert(SPEED.into(), f32_tag(speed));
        data.insert(THEORETICAL.into(), f32_tag(theoretical));
        data.insert(OVERSTRESSED.into(), bool_tag(overstressed));
        data.insert(STRESS.into(), f32_tag(stress));
        data.insert(CAPACITY.into(), f32_tag(capacity));
        let _ = entity.merge_data(host, data);
    }
}

pub fn block_data(host: &dyn mod_api::Host, level: LevelRef, pos: Pos) -> Option<Compound> {
    host.block_entity(level, pos)?.data(host)
}

/// `getGeneratedSpeed` of a generator, from its block entity's data.
pub fn generated_speed(desc: &Desc, nbt: &Compound) -> f32 {
    match desc.generator {
        Generator::None => 0.0,
        Generator::Crank { facing, rpm } => {
            if get_i32(nbt, IN_USE) == 0 {
                return 0.0;
            }
            let speed = if get_bool(nbt, BACKWARDS) { -rpm } else { rpm };
            to_direction(speed, facing)
        }
        Generator::WaterWheel { size } => {
            get_i32(nbt, FLOW).clamp(-1, 1) as f32 * 8.0 / size as f32
        }
        Generator::Motor { facing } => {
            let set = nbt
                .get(&MOTOR_SPEED.into())
                .map(|_| get_i32(nbt, MOTOR_SPEED) as f32)
                .unwrap_or(16.0);
            to_direction(set, facing)
        }
    }
}

/// `KineticBlockEntity.convertToDirection`.
pub fn to_direction(speed: f32, d: Dir) -> f32 {
    if d.positive() { speed } else { -speed }
}
