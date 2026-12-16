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
/// The face the rotation comes in through, as `Dir::index` (-1: none or a source itself).
pub const SOURCE: &str = "SourceFace";
/// A hand crank's ticks of turning left (`HandCrankBlockEntity.inUse`) and its direction.
pub const IN_USE: &str = "InUse";
pub const BACKWARDS: &str = "Backwards";
/// A water wheel's flow (`WaterWheelBlockEntity.flowScore`).
pub const FLOW: &str = "FlowScore";
/// A creative motor following its network instead of driving it ([`Node::driven`]).
pub const DRIVEN: &str = "Driven";
/// A creative motor's set speed (`generatedSpeed`, 16 by default).
pub const MOTOR_SPEED: &str = "MotorSpeed";
/// Create's name for it (`ScrollValueBehaviour`).
pub const SCROLL_VALUE: &str = "ScrollValue";

/// A property to set after the tick: position, key, value.
type LaterProperty = (Pos, &'static str, &'static str);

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
    /// Block state properties to set after the level's block entities ticked.
    later: Mutex<BTreeMap<String, Vec<LaterProperty>>>,
    /// Clutches and gearshifts whose redstone input may have changed.
    redstone: Mutex<BTreeMap<String, BTreeSet<Pos>>>,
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
    /// A player set a creative motor's speed (`ScrollValue`) through its value box:
    /// `GeneratingKineticBlockEntity.updateGeneratedRotation` for a motor that follows its
    /// network ([`Node::driven`]). Turned the other way, it breaks; the same way, it keeps
    /// following unless it is now faster than the network, which it then drives (the old sources
    /// follow). Other blocks are solved as any change.
    pub fn speed_set(&self, host: &mut dyn ServerHost, level: LevelRef, pos: Pos) {
        let dimension = level.dimension_id().to_owned();
        let desc = level.block_state(&*host, pos).and_then(|s| self.desc(&*host, s));
        let nbt = block_data(&*host, level, pos).unwrap_or_default();
        let Some(desc) = desc.filter(|d| matches!(d.generator, Generator::Motor { .. }) && get_bool(&nbt, DRIVEN)) else {
            self.changed(&dimension, pos);
            return;
        };
        let generated = generated_speed(&desc, &nbt);
        let prev = if nbt.get(&THEORETICAL.into()).is_some() { get_f32(&nbt, THEORETICAL) } else { get_f32(&nbt, SPEED) };
        if prev == 0.0 || generated == 0.0 {
            self.changed(&dimension, pos);
            return;
        }
        if prev.signum() != generated.signum() {
            // No faster: `applyNewSpeed` breaks it. Faster: it drives, and its first neighbour
            // turning the other way breaks it (`propagateNewSource`'s incompatible branch).
            let _ = level.destroy_block(host, pos, true, None, false);
            return;
        }
        if prev.abs() >= generated.abs() {
            return;
        }
        if let Some(entity) = host.block_entity(level, pos) {
            let mut data = Compound::new();
            data.insert(DRIVEN.into(), bool_tag(false));
            let _ = entity.merge_data(host, data);
        }
        // It now drives: solved as an old source (not one that waits for the network, as a motor
        // just placed does), so the change is noted beside it rather than at it.
        let Generator::Motor { facing } = desc.generator else { return };
        self.changed(&dimension, add(pos, facing.normal()));
    }

    /// Note a change at `pos`: the networks it touches are solved after this level's tick.
    pub fn changed(&self, dimension: &str, pos: Pos) {
        self.pending
            .lock()
            .unwrap()
            .entry(dimension.to_owned())
            .or_default()
            .insert(pos);
    }

    /// Set the property `key` of the block at `pos` to `value` after this level's tick.
    pub fn set_property_later(
        &self,
        dimension: &str,
        pos: Pos,
        key: &'static str,
        value: &'static str,
    ) {
        let mut later = self.later.lock().unwrap();
        let list = later.entry(dimension.to_owned()).or_default();
        list.retain(|(p, k, _)| !(*p == pos && *k == key));
        list.push((pos, key, value));
    }

    /// A clutch or gearshift at `pos` may see a new redstone input (`neighborChanged`).
    pub fn redstone_changed(&self, dimension: &str, pos: Pos) {
        self.redstone
            .lock()
            .unwrap()
            .entry(dimension.to_owned())
            .or_default()
            .insert(pos);
    }

    fn apply_later(&self, host: &mut dyn ServerHost, level: LevelRef) {
        let later = self.later.lock().unwrap().remove(level.dimension_id());
        for (pos, key, value) in later.into_iter().flatten() {
            set_property(host, level, pos, key, value);
        }
        let redstone = self.redstone.lock().unwrap().remove(level.dimension_id());
        for pos in redstone.into_iter().flatten() {
            let id = level.block(&*host, pos).map(|b| b.id(&*host));
            if let Some(path) = id.as_deref().and_then(create_path)
                && super::chain_drive::is_chain_drive(path)
            {
                self.chain_drive_changed(host, level, pos, path);
                continue;
            }
            if id.as_deref() == Some("create:sequenced_gearshift") {
                super::more::sequencer::redstone_update(host, level, pos, self);
                continue;
            }
            if !matches!(
                id.as_deref(),
                Some(
                    "create:clutch"
                        | "create:gearshift"
                        | "create:smart_chute"
                        | "create:andesite_funnel"
                        | "create:brass_funnel"
                        | "create:andesite_belt_funnel"
                        | "create:brass_belt_funnel"
                        | "create:cart_assembler"
                )
            ) {
                continue;
            }
            // `AbstractEncasedShaftBlock`/`ClutchBlock.neighborChanged`: `powered` follows
            // `hasNeighborSignal`.
            let powered = level.has_neighbor_signal(&*host, pos);
            let shown = level.block_property(&*host, pos, "powered").as_deref() == Some("true");
            if powered != shown {
                set_property(
                    host,
                    level,
                    pos,
                    "powered",
                    if powered { "true" } else { "false" },
                );
            }
        }
    }

    /// `ChainDriveBlock.updateShape` over the faces off its axis, after a neighbour changed, and
    /// an adjustable chain gearshift's `powered` and analog signal (`ChainGearshiftBlock.
    /// neighborChanged`, `ChainGearshiftBlockEntity.neighbourChanged`).
    fn chain_drive_changed(&self, host: &mut dyn ServerHost, level: LevelRef, pos: Pos, path: &str) {
        use super::chain_drive::ChainState;
        let chain_at = |host: &dyn mod_api::Host, at: Pos| -> Option<ChainState> {
            let state = level.block_state(host, at)?;
            describe_state(host, state)?.chain.map(|c| c.state)
        };
        let Some(old) = chain_at(&*host, pos) else {
            return;
        };
        let mut new = old;
        for face in Dir::ALL {
            new = new.update_shape(face, chain_at(&*host, add(pos, face.normal())));
        }
        let mut set: Vec<(&str, String)> = Vec::new();
        if new != old {
            set.push(("part", new.part.name().to_owned()));
            set.push(("axis_along_first", new.along_first.to_string()));
        }
        if path == "adjustable_chain_gearshift" {
            let signal = level.best_neighbor_signal(&*host, pos).unwrap_or(0);
            let powered = level.has_neighbor_signal(&*host, pos);
            let shown = level.block_property(&*host, pos, "powered").as_deref() == Some("true");
            if powered != shown {
                set.push(("powered", powered.to_string()));
            }
            if let Some(entity) = host.block_entity(level, pos) {
                let data = entity.data(&*host).unwrap_or_default();
                if get_i32(&data, CHAIN_SIGNAL) != signal {
                    let mut c = Compound::new();
                    c.insert(CHAIN_SIGNAL.into(), Tag::Int(signal));
                    let _ = entity.merge_data(host, c);
                    self.changed(level.dimension_id(), pos);
                }
            }
        }
        if !set.is_empty() {
            set_properties(host, level, pos, &set);
        }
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
            let old_slope =
                crate::logistics::belt::Slope::parse(&prop(old, "slope").unwrap_or_default());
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
            if old_name == "create:belt"
                && new_name != "create:belt"
                && let Some(facing) = old_facing
            {
                remove_belt(host, level, pos, facing, old_slope);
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
        self.apply_later(host, level);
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
                    outcome.entry,
                    outcome.sequence,
                );
            }
            for (pos, node) in &nodes {
                let driven = solution.driven.contains(pos);
                if node.driven != driven
                    && let Some(entity) = host.block_entity(level, *pos)
                {
                    let mut data = Compound::new();
                    data.insert(DRIVEN.into(), bool_tag(driven));
                    let _ = entity.merge_data(host, data);
                }
            }
        }
    }

    fn node(&self, host: &dyn mod_api::Host, level: LevelRef, pos: Pos) -> Option<Node> {
        if !level.is_loaded(host, pos) {
            return None;
        }
        let state = level.block_state(host, pos)?;
        let mut desc = self.desc(host, state)?;
        let nbt = (desc.generator != Generator::None)
            .then(|| block_data(host, level, pos).unwrap_or_default());
        if desc.generator == Generator::Steam
            && let Some(nbt) = &nbt
        {
            desc.capacity = get_f32(nbt, crate::fluids::steam::CAPACITY);
        }
        if let Some(chain) = desc.chain.as_mut()
            && chain.adjustable
        {
            let signal = get_i32(&block_data(host, level, pos).unwrap_or_default(), CHAIN_SIGNAL);
            chain.modifier = super::chain_drive::gearshift_modifier(signal);
        }
        let mut sequence = None;
        if let super::kinds::Split::Sequenced { modifier } = &mut desc.split {
            let data = block_data(host, level, pos).unwrap_or_default();
            *modifier = super::more::sequencer::modifier(&data);
            sequence = super::more::sequencer::seq_of(&data);
        }
        let generated = match desc.generator {
            Generator::None => 0.0,
            _ => generated_speed(&desc, nbt.as_ref()?),
        };
        let driven = matches!(desc.generator, Generator::Motor { .. })
            && nbt.as_ref().is_some_and(|nbt| get_bool(nbt, DRIVEN));
        let target = if desc.controller {
            controller_target(&block_data(host, level, pos).unwrap_or_default())
        } else {
            0.0
        };
        let links = if desc.links {
            crate::packages::conveyor::chain::links(&block_data(host, level, pos).unwrap_or_default())
        } else {
            [None; 4]
        };
        Some(Node {
            desc,
            generated,
            driven,
            target,
            sequence,
            links,
        })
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
        entry: Option<Dir>,
        sequence: Option<super::network::Seq>,
    ) {
        let Some(entity) = host.block_entity(level, pos) else {
            return;
        };
        let old = entity.data(&*host).unwrap_or_default();
        let source = entry.map_or(-1, |d| d.index() as i32);
        let same = get_f32(&old, SPEED) == speed
            && old.get(&SOURCE.into()).map(|_| get_i32(&old, SOURCE)) == Some(source)
            && get_f32(&old, THEORETICAL) == theoretical
            && get_bool(&old, OVERSTRESSED) == overstressed
            && get_f32(&old, STRESS) == stress
            && get_f32(&old, CAPACITY) == capacity
            && super::more::sequencer::seq_of(&old) == sequence;
        if same {
            return;
        }
        crate::fx::indicators::speed_written(&*host, level, pos, get_f32(&old, SPEED), speed, entry.is_none());
        let mut data = Compound::new();
        data.insert(SPEED.into(), f32_tag(speed));
        data.insert(THEORETICAL.into(), f32_tag(theoretical));
        data.insert(OVERSTRESSED.into(), bool_tag(overstressed));
        data.insert(STRESS.into(), f32_tag(stress));
        data.insert(CAPACITY.into(), f32_tag(capacity));
        data.insert(SOURCE.into(), Tag::Int(source));
        data.insert(super::more::sequencer::SEQUENCE.into(), super::more::sequencer::seq_tag(sequence));
        let _ = entity.merge_data(host, data);
        // Gauges tell comparators when their dial moves (`GaugeBlock.getAnalogOutputSignal`).
        let block = level.block(&*host, pos).map(|b| b.id(&*host)).unwrap_or_default();
        if matches!(block.as_str(), "create:speedometer" | "create:stressometer") {
            let signal = crate::goggles::gauge_signal(block == "create:stressometer", speed, stress, capacity, overstressed);
            let old = crate::goggles::GAUGE_SIGNALS
                .lock()
                .unwrap()
                .get_or_insert_with(Default::default)
                .insert(pos, signal);
            if old != Some(signal)
                && let Some(state) = level.block_state(&*host, pos)
            {
                let _ = level.update_neighbors(host, pos, state, mod_api::NeighbourUpdate::OutputSignal);
            }
        }
    }
}

/// `BeltBlock.onRemove`: the belt parts on either side of a removed one go too, a pulley end
/// (`start`, `end`) back to the shaft it was laid on, a middle part to air, without drops.
pub fn remove_belt(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    facing: Dir,
    slope: crate::logistics::belt::Slope,
) {
    use crate::logistics::belt::{self, Slope};
    let axis = if slope == Slope::Sideways {
        "y"
    } else if facing.axis() == super::geometry::Axis::X {
        "z"
    } else {
        "x"
    };
    let (Some(shaft), Some(air)) = (
        host.block_state_id(&format!("create:shaft[axis={axis}]")),
        host.block_state_id("minecraft:air"),
    ) else {
        return;
    };
    let s = belt::step(
        facing,
        if slope == Slope::Sideways {
            Slope::Horizontal
        } else {
            slope
        },
    );
    for k in [1, -1] {
        let d = [s[0] * k, s[1] * k, s[2] * k];
        let mut at = add(pos, d);
        for _ in 0..belt::MAX_LENGTH {
            let Some((f, sl, part)) = belt::shape(&*host, level, at) else {
                break;
            };
            if f != facing || sl != slope {
                break;
            }
            let _ = level.set_block(
                host,
                at,
                if part != "middle" { shaft } else { air },
                mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS,
            );
            at = add(at, d);
        }
    }
}

/// An adjustable chain gearshift's redstone strength (`ChainGearshiftBlockEntity.signal`).
pub const CHAIN_SIGNAL: &str = "Signal";

/// Set several properties of the block at `pos` at once, as `set_property` sets one.
pub fn set_properties(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, set: &[(&str, String)]) -> bool {
    let Some(state) = level.block_state(&*host, pos) else {
        return false;
    };
    let Some(full) = host.block_state_string(state) else {
        return false;
    };
    let Some((name, props)) = full.split_once('[') else {
        return false;
    };
    let props: Vec<String> = props
        .trim_end_matches(']')
        .split(',')
        .map(|kv| match kv.split_once('=') {
            Some((k, _)) => match set.iter().find(|(key, _)| *key == k) {
                Some((_, v)) => format!("{k}={v}"),
                None => kv.to_owned(),
            },
            None => kv.to_owned(),
        })
        .collect();
    let Some(new) = host.block_state_id(&format!("{name}[{}]", props.join(","))) else {
        return false;
    };
    level
        .set_block(
            host,
            pos,
            new,
            mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS,
        )
        .is_ok()
}

/// Set one property of the block at `pos` (`setBlock` with the property changed, updating
/// neighbours and clients); false when the block has no such property or value.
pub fn set_property(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    key: &str,
    value: &str,
) -> bool {
    let Some(state) = level.block_state(&*host, pos) else {
        return false;
    };
    let Some(full) = host.block_state_string(state) else {
        return false;
    };
    let Some((name, props)) = full.split_once('[') else {
        return false;
    };
    let mut found = false;
    let props: Vec<String> = props
        .trim_end_matches(']')
        .split(',')
        .map(|kv| match kv.split_once('=') {
            Some((k, _)) if k == key => {
                found = true;
                format!("{k}={value}")
            }
            _ => kv.to_owned(),
        })
        .collect();
    if !found {
        return false;
    }
    let Some(new) = host.block_state_id(&format!("{name}[{}]", props.join(","))) else {
        return false;
    };
    level
        .set_block(
            host,
            pos,
            new,
            mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS,
        )
        .is_ok()
}

pub fn block_data(host: &dyn mod_api::Host, level: LevelRef, pos: Pos) -> Option<Compound> {
    host.block_entity(level, pos)?.data(host)
}

/// `getGeneratedSpeed` of a generator, from its block entity's data.
pub fn generated_speed(desc: &Desc, nbt: &Compound) -> f32 {
    match desc.generator {
        Generator::None => 0.0,
        Generator::Steam => get_f32(nbt, crate::fluids::steam::RPM),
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
        Generator::Windmill => {
            if get_bool(nbt, crate::contraptions::bearing::RUNNING) {
                crate::contraptions::bearing::windmill_speed(get_i32(
                    nbt,
                    crate::contraptions::bearing::SAILS,
                ))
            } else {
                0.0
            }
        }
        Generator::Motor { facing } => {
            // Create's `ScrollValue` (an int), else the port's older `MotorSpeed` (an int or a
            // float: `get_f32` reads both); 16 rpm by default.
            let set = [SCROLL_VALUE, MOTOR_SPEED]
                .into_iter()
                .find(|k| nbt.get(&(*k).into()).is_some())
                .map(|k| get_f32(nbt, k))
                .unwrap_or(16.0);
            to_direction(set, facing)
        }
    }
}

/// A rotation speed controller's set speed (`targetSpeed`: `ScrollValue`, 16 by default).
pub fn controller_target(nbt: &Compound) -> f32 {
    if nbt.get(&SCROLL_VALUE.into()).is_some() {
        get_f32(nbt, SCROLL_VALUE)
    } else {
        16.0
    }
}

/// `KineticBlockEntity.convertToDirection`.
pub fn to_direction(speed: f32, d: Dir) -> f32 {
    if d.positive() { speed } else { -speed }
}
