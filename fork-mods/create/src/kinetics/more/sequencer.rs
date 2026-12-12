//! The sequenced gearshift (`kinetics/transmission/sequencer`): a gearshift that, once powered,
//! runs a list of up to five instructions (turn an angle, turn a distance, wait, await a pulse,
//! end), turning its far side by each one's speed modifier and stopping it in between.
//!
//! - The network reads the running instruction's modifier from the block entity
//!   ([`modifier`], `Split::Sequenced`) and spreads its sequence context ([`seq_of`],
//!   `SequenceContext`) to the blocks it turns, which a bearing reads to stop after the angle
//!   ([`bearing_step`], `MechanicalBearingBlockEntity.sequencedAngleLimit`) and a piston after
//!   the distance ([`piston_step`], `LinearActuatorBlockEntity.sequencedOffsetLimit`).
//! - [`tick`] is `SequencedGearshiftBlockEntity.tick` and `onSpeedChanged`; [`redstone_update`]
//!   is `SequencedGearshiftBlock.tick` → `onRedstoneUpdate`, run from the kinetic network's
//!   redstone pass.
//! - The screen is [`super::sequencer_screen`].
//!
//! NBT keys are Create's: `InstructionIndex`, `InstructionDuration`, `InstructionProgress`,
//! `Timer`, `PrevPowered`, `Instructions` [{`Type`, `Modifier`, `Value`}], `Sequence` {`Mode`,
//! `Value`}. The port adds `HorizonRun` to `Sequence` (a run counter: a repeated instruction
//! reads as a new context, as Create's `detachKinetics` makes it) and `HorizonPrevSpeed` (the
//! speed `onSpeedChanged` compares with).

use mod_api::{BlockEntityTickEvent, Compound, LevelRef, ServerHost, Tag};

use crate::kinetics::geometry::{Axis, Dir};
use crate::kinetics::kinds::{Desc, Split, both};
use crate::kinetics::network::Seq;
use crate::kinetics::world::{self as kw, Kinetics, f32_tag, get_bool, get_f32, get_i32};

pub const INDEX: &str = "InstructionIndex";
pub const DURATION: &str = "InstructionDuration";
pub const PROGRESS: &str = "InstructionProgress";
pub const TIMER: &str = "Timer";
pub const PREV_POWERED: &str = "PrevPowered";
pub const INSTRUCTIONS: &str = "Instructions";
pub const SEQUENCE: &str = "Sequence";
const RUN: &str = "HorizonRun";
const PREV_SPEED: &str = "HorizonPrevSpeed";
/// `MechanicalBearingBlockEntity`/`LinearActuatorBlockEntity`'s saved limits.
pub const ANGLE_LIMIT: &str = "SequencedAngleLimit";
pub const OFFSET_LIMIT: &str = "SequencedOffsetLimit";
/// What the limit was last set from (speed and run), so it is set once per change.
const LIMIT_KEY: &str = "HorizonSequencedFrom";

/// `SequencerInstructions`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    TurnAngle,
    TurnDistance,
    Delay,
    Await,
    End,
}

impl Kind {
    pub const ALL: [Kind; 5] = [Kind::TurnAngle, Kind::TurnDistance, Kind::Delay, Kind::Await, Kind::End];

    pub fn name(self) -> &'static str {
        match self {
            Kind::TurnAngle => "TURN_ANGLE",
            Kind::TurnDistance => "TURN_DISTANCE",
            Kind::Delay => "DELAY",
            Kind::Await => "AWAIT",
            Kind::End => "END",
        }
    }

    /// `NBTHelper.readEnum`: an unknown or missing name is the first value.
    pub fn parse(s: &str) -> Kind {
        Kind::ALL.into_iter().find(|k| k.name() == s).unwrap_or(Kind::TurnAngle)
    }

    pub fn ordinal(self) -> usize {
        Kind::ALL.iter().position(|k| *k == self).unwrap_or(0)
    }

    /// `hasValueParameter`, `hasSpeedParameter`, `maxValue`, `shiftStep`, `defaultValue`.
    pub fn has_value(self) -> bool {
        matches!(self, Kind::TurnAngle | Kind::TurnDistance | Kind::Delay)
    }
    pub fn has_speed(self) -> bool {
        matches!(self, Kind::TurnAngle | Kind::TurnDistance)
    }
    pub fn max_value(self) -> i32 {
        match self {
            Kind::TurnAngle => 360,
            Kind::TurnDistance => 128,
            Kind::Delay => 600,
            _ => -1,
        }
    }
    pub fn shift_step(self) -> i32 {
        match self {
            Kind::TurnAngle => 45,
            Kind::TurnDistance => 5,
            Kind::Delay => 20,
            _ => -1,
        }
    }
    pub fn default_value(self) -> i32 {
        match self {
            Kind::TurnAngle => 90,
            Kind::TurnDistance => 5,
            Kind::Delay => 10,
            _ => -1,
        }
    }
    /// `needsPropagation`.
    pub fn propagates(self) -> bool {
        matches!(self, Kind::TurnAngle | Kind::TurnDistance)
    }
}

/// `InstructionSpeedModifiers`, by their value.
pub const MODIFIERS: [(i8, &str); 4] = [(2, "FORWARD_FAST"), (1, "FORWARD"), (-1, "BACK"), (-2, "BACK_FAST")];

fn modifier_name(m: i8) -> &'static str {
    MODIFIERS.iter().find(|(v, _)| *v == m).map_or("FORWARD", |(_, n)| n)
}

fn modifier_parse(s: &str) -> i8 {
    MODIFIERS.iter().find(|(_, n)| *n == s).map_or(2, |(v, _)| *v)
}

/// `Instruction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Instruction {
    pub kind: Kind,
    /// `speedModifier.value`: 2, 1, -1 or -2.
    pub modifier: i8,
    pub value: i32,
}

/// `KineticBlockEntity.convertToAngular`, `convertToLinear`.
fn angular(speed: f32) -> f32 {
    speed * 360.0 / 60.0 / 20.0
}
fn linear(speed: f32) -> f32 {
    speed / 512.0
}

/// Java's `(int)` of a double, then `+ 2` as an int (wrapping).
fn java_int(v: f64) -> i32 {
    if v.is_nan() { 0 } else { v as i32 }
}

impl Instruction {
    pub fn new(kind: Kind, value: i32) -> Self {
        Instruction { kind, modifier: 1, value }
    }

    /// `getDuration`.
    pub fn duration(&self, progress: f32, speed: f32) -> i32 {
        let speed = (speed * f32::from(self.modifier)).abs();
        let target = (self.value as f32 - progress) as f64;
        match self.kind {
            Kind::TurnAngle => java_int((target / angular(speed) as f64).ceil()).wrapping_add(2),
            Kind::TurnDistance => java_int((target / linear(speed) as f64).ceil()).wrapping_add(2),
            Kind::Delay => java_int(target),
            Kind::Await => -1,
            Kind::End => 0,
        }
    }

    /// `getTickProgress`.
    pub fn tick_progress(&self, speed: f32) -> f32 {
        match self.kind {
            Kind::TurnAngle => angular(speed),
            Kind::TurnDistance => linear(speed),
            Kind::Delay => 1.0,
            _ => 0.0,
        }
    }

    /// `getSpeedModifier`.
    pub fn speed_modifier(&self) -> i8 {
        if self.kind.has_speed() { self.modifier } else { 0 }
    }

    fn tag(&self) -> Tag {
        let mut c = Compound::new();
        c.insert("Type".into(), Tag::String(self.kind.name().into()));
        c.insert("Modifier".into(), Tag::String(modifier_name(self.modifier).into()));
        c.insert("Value".into(), Tag::Int(self.value));
        Tag::Compound(c)
    }

    fn of(c: &Compound) -> Self {
        let s = |k: &str| match c.get(&k.into()) {
            Some(Tag::String(v)) => v.to_string_lossy().to_string(),
            _ => String::new(),
        };
        Instruction { kind: Kind::parse(&s("Type")), modifier: modifier_parse(&s("Modifier")), value: get_i32(c, "Value") }
    }
}

/// `Instruction.createDefault`: turn 90°, then end.
pub fn default_instructions() -> Vec<Instruction> {
    vec![Instruction::new(Kind::TurnAngle, 90), Instruction::new(Kind::End, 1)]
}

/// `Instruction.deserializeAll`: an empty or missing list is the default.
pub fn instructions(nbt: &Compound) -> Vec<Instruction> {
    let list: Vec<Instruction> = match nbt.get(&INSTRUCTIONS.into()) {
        Some(Tag::List(l)) => l
            .iter()
            .filter_map(|t| match t {
                Tag::Compound(c) => Some(Instruction::of(c)),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    if list.is_empty() { default_instructions() } else { list }
}

pub fn instructions_tag(list: &[Instruction]) -> Tag {
    Tag::List(list.iter().map(Instruction::tag).collect::<Vec<_>>().into())
}

/// The running instruction's index; -1 idle (also for a fresh block entity: Create's field
/// starts at -1 and is saved before it is ever read).
fn index(nbt: &Compound) -> i32 {
    if nbt.get(&INDEX.into()).is_some() { get_i32(nbt, INDEX) } else { -1 }
}

/// `getModifier`: the running instruction's speed modifier, 0 idle.
pub fn modifier(nbt: &Compound) -> i8 {
    let list = instructions(nbt);
    let i = index(nbt);
    if i < 0 || i as usize >= list.len() { 0 } else { list[i as usize].speed_modifier() }
}

/// The sequence context in a block entity's data (`SequenceContext.fromNBT`: empty is none).
pub fn seq_of(nbt: &Compound) -> Option<Seq> {
    let Some(Tag::Compound(c)) = nbt.get(&SEQUENCE.into()) else { return None };
    let mode = match c.get(&"Mode".into()) {
        Some(Tag::String(m)) => Kind::parse(&m.to_string_lossy()),
        _ => return None,
    };
    let value = match c.get(&"Value".into()) {
        Some(Tag::Double(bits)) => f64::from_bits(*bits),
        _ => get_f32(c, "Value") as f64,
    };
    Some(Seq { mode: mode.ordinal() as u8, value, run: get_i32(c, RUN) })
}

/// `SequenceContext.serializeNBT`, or an empty compound for none.
pub fn seq_tag(seq: Option<Seq>) -> Tag {
    let mut c = Compound::new();
    if let Some(s) = seq {
        c.insert("Mode".into(), Tag::String(Kind::ALL[s.mode as usize % 5].name().into()));
        c.insert("Value".into(), Tag::Double(s.value.to_bits()));
        c.insert(RUN.into(), Tag::Int(s.run));
    }
    Tag::Compound(c)
}

/// The block entity's fields while one of its methods runs.
struct Gearshift {
    list: Vec<Instruction>,
    current: i32,
    duration: i32,
    progress: f32,
    timer: i32,
    powered_before: bool,
    seq: Option<Seq>,
    runs: i32,
}

/// What a method asked of the world.
#[derive(Default)]
struct Effects {
    /// `setBlock` with this `state`.
    state: Option<i32>,
    /// `detachKinetics` (or a new context): solve the network again.
    network: bool,
    /// `sendData`.
    send: bool,
}

impl Gearshift {
    fn load(nbt: &Compound) -> Self {
        let seq = seq_of(nbt);
        Gearshift {
            list: instructions(nbt),
            current: index(nbt),
            duration: if nbt.get(&DURATION.into()).is_some() { get_i32(nbt, DURATION) } else { -1 },
            progress: get_f32(nbt, PROGRESS),
            timer: get_i32(nbt, TIMER),
            powered_before: get_bool(nbt, PREV_POWERED),
            seq,
            runs: seq.map_or_else(|| get_i32(nbt, RUN), |s| s.run),
        }
    }

    fn save(&self, nbt: &mut Compound) {
        nbt.insert(INDEX.into(), Tag::Int(self.current));
        nbt.insert(DURATION.into(), Tag::Int(self.duration));
        nbt.insert(PROGRESS.into(), f32_tag(self.progress));
        nbt.insert(TIMER.into(), Tag::Int(self.timer));
        nbt.insert(PREV_POWERED.into(), kw::bool_tag(self.powered_before));
        nbt.insert(INSTRUCTIONS.into(), instructions_tag(&self.list));
        nbt.insert(SEQUENCE.into(), seq_tag(self.seq));
        nbt.insert(RUN.into(), Tag::Int(self.runs));
    }

    fn get(&self, i: i32) -> Option<Instruction> {
        (i >= 0).then(|| self.list.get(i as usize).copied()).flatten()
    }

    fn idle(&self) -> bool {
        self.current == -1
    }

    fn modifier(&self) -> i8 {
        if self.idle() { 0 } else { self.get(self.current).map_or(0, |i| i.speed_modifier()) }
    }

    /// `run`.
    fn run(&mut self, i: i32, theoretical: f32, signal: bool, fx: &mut Effects) {
        self.runs = self.runs.wrapping_add(1);
        match self.get(i) {
            Some(instruction) if instruction.kind != Kind::End => {
                fx.network = true;
                self.duration = instruction.duration(0.0, theoretical);
                self.current = i;
                self.progress = 0.0;
                let kinetic = (theoretical * f32::from(self.modifier())) as f64;
                self.seq = instruction.kind.propagates().then(|| Seq {
                    mode: instruction.kind.ordinal() as u8,
                    value: if kinetic == 0.0 { 0.0 } else { instruction.value as f64 / kinetic },
                    run: self.runs,
                });
                self.timer = 0;
                fx.state = Some(i + 1);
            }
            _ => {
                if self.modifier() != 0 {
                    fx.network = true;
                }
                self.current = -1;
                self.duration = -1;
                self.progress = 0.0;
                self.seq = None;
                self.timer = 0;
                if signal {
                    fx.send = true;
                } else {
                    fx.state = Some(0);
                }
            }
        }
    }

    /// `onSpeedChanged`, for a change of the speed from `prev`.
    fn speed_changed(&mut self, prev: f32, speed: f32, theoretical: f32, signal: bool, fx: &mut Effects) {
        if self.idle() || prev.abs() == theoretical.abs() {
            return;
        }
        let Some(instruction) = self.get(self.current) else { return };
        if speed == 0.0 {
            self.run(-1, theoretical, signal, fx);
        }
        self.duration = instruction.duration(self.progress, theoretical);
        self.timer = 0;
    }

    /// `tick`.
    fn tick(&mut self, theoretical: f32, signal: bool, fx: &mut Effects) {
        if self.idle() || self.duration < 0 {
            return;
        }
        if self.timer < self.duration {
            self.timer += 1;
            if let Some(i) = self.get(self.current) {
                self.progress += i.tick_progress(theoretical);
            }
        } else {
            self.run(self.current + 1, theoretical, signal, fx);
        }
    }

    /// `onRedstoneUpdate`.
    fn redstone(&mut self, powered: bool, running: bool, speed: f32, theoretical: f32, fx: &mut Effects) {
        if !self.powered_before && powered {
            // `risingFlank`.
            if let Some(instruction) = self.get(self.current)
                && !self.powered_before
            {
                self.powered_before = true;
                if instruction.kind == Kind::Await {
                    self.run(self.current + 1, theoretical, powered, fx);
                }
            }
        }
        self.powered_before = powered;
        if self.idle() && powered != running {
            if !powered {
                fx.state = Some(0);
            } else if speed != 0.0 {
                self.run(0, theoretical, powered, fx);
            }
        }
    }
}

const STATES: [&str; 6] = ["0", "1", "2", "3", "4", "5"];

fn state_name(i: i32) -> &'static str {
    STATES[i.clamp(0, 5) as usize]
}

/// The block entity's server tick (`KineticBlock::tick`).
pub fn tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
    let Some(level) = host.level(host.dimension()) else { return };
    let pos = event.pos;
    let nbt = &mut event.entity.nbt;
    let before = nbt.clone();
    let speed = get_f32(nbt, kw::SPEED);
    let theoretical = get_f32(nbt, kw::THEORETICAL);
    let signal = level.has_neighbor_signal(&*host, pos);
    let mut g = Gearshift::load(nbt);
    let mut fx = Effects::default();
    let prev = if nbt.get(&PREV_SPEED.into()).is_some() { get_f32(nbt, PREV_SPEED) } else { 0.0 };
    if prev != theoretical {
        nbt.insert(PREV_SPEED.into(), f32_tag(theoretical));
        g.speed_changed(prev, speed, theoretical, signal, &mut fx);
    }
    g.tick(theoretical, signal, &mut fx);
    g.save(nbt);
    let kinetics = &crate::features::shared().kinetics;
    let dim = level.dimension_id();
    if let Some(state) = fx.state {
        kinetics.set_property_later(dim, pos, "state", state_name(state));
    }
    if fx.network {
        kinetics.changed(dim, pos);
    }
    if fx.send || fx.state.is_some() {
        kinetics.sync(dim, pos);
    }
    if *nbt == before {
        *event.reply = mod_api::BlockEntityTickReply::Unchanged;
    }
}

/// `SequencedGearshiftBlock.tick` after a neighbour changed: `onRedstoneUpdate(hasNeighborSignal,
/// state != 0)`. Run from the network's redstone pass (a level tick).
pub fn redstone_update(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], kinetics: &Kinetics) {
    let powered = level.has_neighbor_signal(&*host, pos);
    let running = level.block_property(&*host, pos, "state").is_some_and(|s| s != "0");
    let Some(entity) = host.block_entity(level, pos) else { return };
    let mut nbt = entity.data(&*host).unwrap_or_default();
    let mut g = Gearshift::load(&nbt);
    let mut fx = Effects::default();
    g.redstone(powered, running, get_f32(&nbt, kw::SPEED), get_f32(&nbt, kw::THEORETICAL), &mut fx);
    g.save(&mut nbt);
    let _ = entity.merge_data(host, nbt);
    apply_now(host, level, pos, kinetics, &fx);
}

fn apply_now(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], kinetics: &Kinetics, fx: &Effects) {
    if let Some(state) = fx.state {
        kw::set_property(host, level, pos, "state", state_name(state));
    }
    if fx.network {
        kinetics.changed(level.dimension_id(), pos);
    }
    kinetics.sync(level.dimension_id(), pos);
}

/// `ConfigureSequencedGearshiftPacket.applySettings`: `run(-1)`, then the new instructions.
pub fn configure(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], list: Vec<Instruction>) {
    let is_gearshift = level.block(&*host, pos).is_some_and(|b| b.id(&*host) == "create:sequenced_gearshift");
    if !is_gearshift || list.is_empty() || list.len() > 5 {
        return;
    }
    let Some(entity) = host.block_entity(level, pos) else { return };
    let mut nbt = entity.data(&*host).unwrap_or_default();
    let mut g = Gearshift::load(&nbt);
    let mut fx = Effects::default();
    let signal = level.has_neighbor_signal(&*host, pos);
    g.run(-1, get_f32(&nbt, kw::THEORETICAL), signal, &mut fx);
    g.list = list;
    g.save(&mut nbt);
    let _ = entity.merge_data(host, nbt);
    apply_now(host, level, pos, &crate::features::shared().kinetics, &fx);
}

/// `SequencedGearshiftBlock`: a horizontal-axis kinetic block (`axis` x or z), or vertical;
/// shafts on both ends; the modifier is read from the block entity by the network.
pub fn describe(prop: &dyn Fn(&str) -> Option<String>) -> Option<Desc> {
    let axis = if prop("vertical").as_deref() == Some("true") { Axis::Y } else { Axis::parse(&prop("axis")?)? };
    // Drawn by [`draw`]: `render::draw` can't read the running instruction's modifier.
    Some(Desc { split: Split::Sequenced { modifier: 0 }, look: crate::kinetics::kinds::Look::None, ..Desc::new(axis, both(axis)) })
}

/// `SplitShaftRenderer`: a shaft half on each end, the far one turning by the running
/// instruction's modifier (from the synced `InstructionIndex` and `Instructions`).
pub fn draw(host: &dyn mod_api::ClientHost, event: &mut mod_api::BlockEntitySubmitEvent<'_>) {
    let Some(mut desc) = kw::describe_state(host, event.state) else { return };
    let nbt = &event.entity.nbt;
    let speed = get_f32(nbt, kw::SPEED);
    desc.split = Split::Sequenced { modifier: modifier(nbt) };
    let entry = usize::try_from(get_i32(nbt, kw::SOURCE))
        .ok()
        .and_then(|i| Dir::ALL.get(i).copied())
        .filter(|_| speed != 0.0);
    super::flywheel::shaft_halves(event, &desc, |d| {
        speed * crate::kinetics::network::axis_modifier(&desc, entry, d)
    });
}

/// `SequencedGearshiftBlock.hasShaftTowards`.
pub fn has_shaft(prop: &dyn Fn(&str) -> Option<String>, face: Dir) -> bool {
    describe(prop).is_some_and(|d| d.has_shaft(face))
}

/// Clamp `step` by the limit a sequence context of `mode` sets (`sequencedAngleLimit`,
/// `sequencedOffsetLimit`) and count down what is left. The limit is set again whenever the
/// block's speed or context changes (`onSpeedChanged`: `getEffectiveValue`, or -1 for none).
fn step_with_limit(nbt: &mut Compound, step: f32, mode: Kind, key: &str) -> f32 {
    let theoretical = get_f32(nbt, kw::THEORETICAL) as f64;
    let seq = seq_of(nbt);
    let from = format!("{theoretical}/{}", seq.map_or(-1, |s| s.run));
    let stored = match nbt.get(&LIMIT_KEY.into()) {
        Some(Tag::String(s)) => s.to_string_lossy().to_string(),
        _ => String::new(),
    };
    let limit = if stored != from {
        nbt.insert(LIMIT_KEY.into(), Tag::String(from.as_str().into()));
        match seq {
            Some(s) if s.mode as usize == mode.ordinal() => (s.value * theoretical).abs(),
            _ => -1.0,
        }
    } else {
        match nbt.get(&key.into()) {
            Some(Tag::Double(bits)) => f64::from_bits(*bits),
            _ => -1.0,
        }
    };
    if limit < 0.0 {
        nbt.remove(&key.into());
        return step;
    }
    let step = (step as f64).clamp(-limit, limit) as f32;
    let left = (limit - (step as f64).abs()).max(0.0);
    nbt.insert(key.into(), Tag::Double(left.to_bits()));
    step
}

/// A mechanical bearing's turn this tick, `step` degrees, under a sequenced gearshift's
/// TURN_ANGLE: `sequencedAngleLimit` clamps it and counts down what is left.
pub fn bearing_step(nbt: &mut Compound, step: f32) -> f32 {
    step_with_limit(nbt, step, Kind::TurnAngle, ANGLE_LIMIT)
}

/// A piston's or pulley's move this tick, `step` blocks, under a TURN_DISTANCE:
/// `sequencedOffsetLimit`.
pub fn piston_step(nbt: &mut Compound, step: f32) -> f32 {
    step_with_limit(nbt, step, Kind::TurnDistance, OFFSET_LIMIT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ninety_degrees_at_16_rpm_takes_21_ticks() {
        // 16 rpm = 4.8°/tick: ceil(90 / 4.8) + 2.
        assert_eq!(Instruction::new(Kind::TurnAngle, 90).duration(0.0, 16.0), 21);
        // Standing still, Java's (int)+inf + 2 wraps negative: the instruction never ends.
        assert!(Instruction::new(Kind::TurnAngle, 90).duration(0.0, 0.0) < 0);
    }

    #[test]
    fn a_bearing_stops_after_the_angle() {
        let mut nbt = Compound::new();
        nbt.insert(kw::THEORETICAL.into(), f32_tag(16.0));
        nbt.insert(SEQUENCE.into(), seq_tag(Some(Seq { mode: 0, value: 90.0 / 16.0, run: 1 })));
        let turned: f32 = (0..30).map(|_| bearing_step(&mut nbt, 16.0 * 0.3)).sum();
        assert!((turned - 90.0).abs() < 1e-3, "{turned}");
    }
}
