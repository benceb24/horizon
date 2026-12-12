//! Brass diodes and latches: `AbstractDiodeBlock` on vanilla's `DiodeBlock`, `BrassDiodeBlock`
//! (pulse repeater, extender, timer: `BrassDiodeBlockEntity` and its three `updateState`s),
//! `ToggleLatchBlock` and `PoweredLatchBlock`.
//!
//! Every one keeps vanilla's diode input (`POWERED`: the signal from behind, read a delay after a
//! neighbour changes). The brass diodes' block entities count `State` up or down each tick
//! against their interval (`ScrollValue`, set on the value box on top) and switch `POWERING`;
//! their output is `POWERING ^ INVERTED`. The latches flip `POWERING` on their own.

use mod_api::{Compound, Direction, LevelHost, LevelRef, ServerHost, Tag};

use crate::kinetics::geometry::Dir;
use crate::kinetics::world as kw;
use crate::logistics::value_box::{self, Kind, Scroll};

/// The five diode blocks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Diode {
    Repeater,
    Extender,
    Timer,
    ToggleLatch,
    PoweredLatch,
}

impl Diode {
    pub fn of(path: &str) -> Option<Diode> {
        Some(match path {
            "pulse_repeater" => Diode::Repeater,
            "pulse_extender" => Diode::Extender,
            "pulse_timer" => Diode::Timer,
            "powered_toggle_latch" => Diode::ToggleLatch,
            "powered_latch" => Diode::PoweredLatch,
            _ => return None,
        })
    }

    pub fn brass(self) -> bool {
        matches!(self, Diode::Repeater | Diode::Extender | Diode::Timer)
    }

    /// `getDelay`.
    pub fn delay(self) -> i32 {
        if self.brass() { 2 } else { 1 }
    }

    /// `BrassDiodeBlockEntity.defaultValue`.
    pub fn default_interval(self) -> i32 {
        if self == Diode::Timer { 20 } else { 2 }
    }
}

pub const PATHS: [&str; 5] = ["pulse_repeater", "pulse_extender", "pulse_timer", "powered_toggle_latch", "powered_latch"];

pub fn api(d: Dir) -> Direction {
    crate::logistics::funnel::api_dir(d)
}

pub fn offset(pos: [i32; 3], d: Dir) -> [i32; 3] {
    let n = d.normal();
    [pos[0] + n[0], pos[1] + n[1], pos[2] + n[2]]
}

fn clockwise(d: Dir) -> Dir {
    match d {
        Dir::North => Dir::East,
        Dir::East => Dir::South,
        Dir::South => Dir::West,
        Dir::West => Dir::North,
        other => other,
    }
}

fn bool_of(level: &dyn LevelHost, state: mod_api::BlockState, key: &str) -> bool {
    crate::redstone::state::lprop(level, state, key).as_deref() == Some("true")
}

pub fn facing(level: &dyn LevelHost, state: mod_api::BlockState) -> Dir {
    crate::redstone::state::lprop(level, state, "facing").as_deref().and_then(Dir::parse).unwrap_or(Dir::North)
}

/// Redstone wire's `power` at `pos`, 0 for anything else.
fn wire_power(level: &dyn LevelHost, pos: [i32; 3]) -> i32 {
    level
        .block_state(pos)
        .filter(|s| level.state_block(*s) == Some("minecraft:redstone_wire"))
        .and_then(|s| crate::redstone::state::lprop(level, s, "power").as_deref().and_then(|p| p.parse().ok()))
        .unwrap_or(0)
}

/// `DiodeBlock.getInputSignal`: the signal from behind (`FACING` points at the input), redstone
/// wire's power counted.
pub fn input(level: &dyn mod_api::LevelTicksHost, pos: [i32; 3], facing: Dir) -> i32 {
    let back = offset(pos, facing);
    let i = level.signal(back, api(facing));
    if i >= 15 {
        return i;
    }
    i.max(wire_power(level, back))
}

/// `PoweredLatchBlock.isPoweredOnSides`.
fn powered_on_sides(level: &dyn mod_api::LevelTicksHost, pos: [i32; 3], facing: Dir) -> bool {
    [clockwise(facing), clockwise(facing).opposite()].into_iter().any(|d| {
        let p = offset(pos, d);
        level.signal(p, api(d)) > 0 || wire_power(level, p) > 0
    })
}

/// `getSignal` (and `getDirectSignal`, which `DiodeBlock` makes the same): the output, out of the
/// front only. `face` is the side touching the reader.
pub fn signal(level: &dyn LevelHost, state: mod_api::BlockState, face: Dir) -> i32 {
    if face != facing(level, state).opposite() {
        return 0;
    }
    let powering = bool_of(level, state, "powering");
    let on = if crate::redstone::state::lprop(level, state, "inverted").as_deref().is_some() {
        powering ^ bool_of(level, state, "inverted")
    } else {
        powering
    };
    if on { 15 } else { 0 }
}

/// `canConnectRedstone`: along its facing; the powered latch on every horizontal side.
pub fn wire_connects(diode: Diode, facing: Dir, direction: Option<Direction>) -> bool {
    let Some(d) = direction.and_then(|d| Dir::from_offset(crate::fluids::dir_vec(d))) else {
        return false;
    };
    match diode {
        Diode::PoweredLatch => d.axis() != crate::kinetics::geometry::Axis::Y,
        _ => d.axis() == facing.axis(),
    }
}

/// `checkTickOnNeighbor`: schedule the block's tick when its inputs no longer match its state.
pub fn check_tick(diode: Diode, level: &mut dyn mod_api::LevelTicksHost, pos: [i32; 3], state: mod_api::BlockState, key: mod_api::BlockKey) {
    let facing = facing(level, state);
    let back = bool_of(level, state, "powered");
    let should_back = input(level, pos, facing) > 0;
    let change = if diode == Diode::PoweredLatch {
        back != should_back || bool_of(level, state, "powered_side") != powered_on_sides(level, pos, facing)
    } else {
        back != should_back
    };
    if change {
        level.schedule_block_tick(pos, key, diode.delay());
    }
}

/// The block's tick: the new state, if it changes (`DiodeBlock.tick`, `ToggleLatchBlock.tick`,
/// `PoweredLatchBlock.tick`), and whether vanilla's diode asks for another tick (a pulse shorter
/// than its delay still lasts the delay).
pub fn tick(diode: Diode, level: &mut dyn mod_api::LevelWriteHost, pos: [i32; 3], state: mod_api::BlockState, key: mod_api::BlockKey) -> Option<Vec<(&'static str, bool)>> {
    let facing = facing(level, state);
    let back = bool_of(level, state, "powered");
    let should_back = input(level, pos, facing) > 0;
    let mut set: Vec<(&'static str, bool)> = Vec::new();
    if diode == Diode::PoweredLatch {
        let side = bool_of(level, state, "powered_side");
        let should_side = powered_on_sides(level, pos, facing);
        if back != should_back {
            set.push(("powered", should_back));
            if should_back {
                set.push(("powering", true));
            } else if side {
                set.push(("powering", false));
            }
        }
        if side != should_side {
            set.push(("powered_side", should_side));
            if should_side {
                set.push(("powering", false));
            } else if back {
                set.push(("powering", true));
            }
        }
    } else if back && !should_back {
        set.push(("powered", false));
    } else if !back {
        set.push(("powered", true));
        if !should_back {
            level.schedule_block_tick(pos, key, diode.delay());
        }
        if diode == Diode::ToggleLatch {
            // `ToggleLatchBlock.tick`: newly powered, it flips.
            set.push(("powering", !bool_of(level, state, "powering")));
        }
    }
    (!set.is_empty()).then_some(set)
}

// --- The brass diodes' block entity. ---

pub const STATE: &str = "State";

/// The interval (`ScrollValue`, `between(2, 72000)`).
pub fn interval(diode: Diode, nbt: &Compound) -> i32 {
    if nbt.get(&kw::SCROLL_VALUE.into()).is_some() {
        kw::get_i32(nbt, kw::SCROLL_VALUE).clamp(2, 72000)
    } else {
        diode.default_interval()
    }
}

/// One tick of `BrassDiodeBlockEntity.tick` → `updateState`: the new `State` and the `POWERING`
/// to set, if it changes.
pub fn update_state(diode: Diode, powered: bool, powering: bool, state: i32, max: i32) -> (i32, Option<bool>) {
    let at_max = state >= max;
    let at_min = state <= 0;
    let _ = at_max;
    let mut s = state;
    let mut set = None;
    match diode {
        Diode::Repeater => {
            if !at_min || powered {
                if s > max + 1 {
                    if !powered && !powering {
                        s = 0;
                    }
                } else {
                    s += 1;
                    if s == max - 1 && !powering {
                        set = Some(true);
                    }
                    if s == max + 1 && powering {
                        set = Some(false);
                    }
                }
            }
        }
        Diode::Extender => {
            if !at_min || powered {
                if at_min || powered {
                    set = Some(true);
                    s = max;
                } else if s == 1 {
                    if powering {
                        set = Some(false);
                    }
                    if !powered {
                        s = 0;
                    }
                } else if !powered {
                    s -= 1;
                }
            }
        }
        Diode::Timer => {
            if !powered && s < max - 1 {
                s += 1;
            } else {
                s = 0;
            }
            let should = !powered && if max == 2 { s == 0 } else { s <= 1 };
            if powering != should {
                set = Some(should);
            }
        }
        _ => {}
    }
    (s, set.filter(|&p| p != powering))
}

/// `BrassDiodeScrollValueBehaviour.getValueSettings`.
fn scroll_get(nbt: Option<&Compound>) -> (i32, i32) {
    let value = nbt.map_or(2, |n| if n.get(&kw::SCROLL_VALUE.into()).is_some() { kw::get_i32(n, kw::SCROLL_VALUE) } else { 2 });
    if value > 1200 {
        (2, value / 1200)
    } else if value > 60 {
        (1, value / 20)
    } else {
        (0, value)
    }
}

/// `setValueSettings`.
fn scroll_set(row: i32, value: i32) -> i32 {
    let multiplier = match row {
        0 => 1,
        1 => 20,
        _ => 1200,
    };
    (value.max(1) * multiplier).max(2)
}

/// `formatSettings`.
fn scroll_format(row: i32, value: i32) -> String {
    let value = value.max(1);
    match row {
        0 => format!("{}t", value.max(2)),
        1 => format!("0:{}{}", if value < 10 { "0" } else { "" }, value),
        _ => format!("{value}:00"),
    }
}

/// `onShortInteract` → `BrassDiodeBlock.toggle`.
fn scroll_short(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], player: mod_api::PlayerRef) {
    if player.may_build(&*host) == Some(false) {
        return;
    }
    toggle_inverted(host, level, pos);
}

/// `BrassDiodeBlock.toggle` (server): `INVERTED` flips, with a lever's click.
pub fn toggle_inverted(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    let Some(state) = level.block_state(&*host, pos) else {
        return;
    };
    let inverted = crate::redstone::state::prop(&*host, state, "inverted").as_deref() == Some("true");
    let Some(new) = crate::redstone::state::with_bool(&*host, state, "inverted", !inverted) else {
        return;
    };
    let _ = level.set_block(host, pos, new, mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS);
    super::queue_front(level.dimension_id(), pos);
    let pitch = if !inverted { 0.6 } else { 0.5 };
    let _ = level.play_sound(host, "minecraft:block.lever.click", pos.map(|v| f64::from(v) + 0.5), mod_api::SoundSource::Blocks, 0.3, pitch);
}

pub static SCROLL: Scroll = Scroll { get: scroll_get, set: scroll_set, format: scroll_format, short: Some(scroll_short) };

pub static KINDS: [Kind; 1] = [Kind::Scroll(&SCROLL)];

/// `BrassDiodeScrollSlot`: on top, the middle of the board (no face of its own: any click there).
pub fn slot(_host: &dyn mod_api::Host, _level: LevelRef, _pos: [i32; 3], _which: u8, side: Dir) -> value_box::Offset {
    (side == Dir::Up).then_some([0.5, 2.6 / 16.0, 0.5])
}

/// `BrassDiodeScrollValueBehaviour.createBoard`: 60 values, milestones of 10, three units.
pub fn board(_host: &dyn mod_api::Host, _found: value_box::Found, _nbt: Option<&Compound>) -> value_box::Board {
    value_box::Board {
        title: "create.logistics.redstone_interval",
        rows: vec![
            "create.generic.unit.ticks".into(),
            "create.generic.unit.seconds".into(),
            "create.generic.unit.minutes".into(),
        ],
        max: 60,
        milestone: 10,
        options: &[],
        icons: [0.0, 0.0],
    }
}

/// The brass diode's data clients get (the board reads the interval).
pub fn sync_tag(nbt: &Compound) -> Compound {
    let mut tag = Compound::new();
    for key in [kw::SCROLL_VALUE, STATE] {
        if let Some(v) = nbt.get(&key.into()) {
            tag.insert(key.into(), v.clone());
        }
    }
    tag
}

pub fn int(v: i32) -> Tag {
    Tag::Int(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs a brass diode's block entity for `ticks` ticks with its input `powered(t)`, and
    /// returns its output (`POWERING`) at each tick.
    fn run(diode: Diode, max: i32, ticks: i32, powered: impl Fn(i32) -> bool) -> Vec<bool> {
        let (mut s, mut powering) = (0, false);
        (0..ticks)
            .map(|t| {
                let (ns, set) = update_state(diode, powered(t), powering, s, max);
                s = ns;
                if let Some(p) = set {
                    powering = p;
                }
                powering
            })
            .collect()
    }

    #[test]
    fn timer_pulses_once_per_interval_while_unpowered() {
        let out = run(Diode::Timer, 20, 60, |_| false);
        let rises: Vec<usize> = (1..out.len()).filter(|&i| out[i] && !out[i - 1]).collect();
        assert_eq!(rises.windows(2).map(|w| w[1] - w[0]).collect::<Vec<_>>(), vec![20, 20]);
        // Each pulse lasts two ticks (`state <= 1`).
        assert_eq!(out.iter().filter(|&&p| p).count(), 6);
        // A powered timer stops.
        assert!(run(Diode::Timer, 20, 40, |_| true).iter().all(|p| !p));
    }

    #[test]
    fn extender_stretches_a_short_pulse_to_its_interval() {
        let out = run(Diode::Extender, 10, 30, |t| t == 0);
        let on = out.iter().filter(|&&p| p).count();
        assert_eq!(on, 10);
        assert!(out[0]);
    }

    #[test]
    fn repeater_delays_a_long_input_by_its_interval() {
        // Powered from tick 0 for 30 ticks: one short pulse after the interval, not a copy of the
        // input.
        let out = run(Diode::Repeater, 10, 40, |t| t < 30);
        let first = out.iter().position(|&p| p).unwrap();
        assert_eq!(first, 8);
        assert!(out.iter().filter(|&&p| p).count() <= 3);
    }

    #[test]
    fn interval_board_rows_round_trip() {
        assert_eq!(scroll_set(0, 1), 2);
        assert_eq!(scroll_set(1, 3), 60);
        assert_eq!(scroll_get(Some(&{
            let mut c = Compound::new();
            c.insert(kw::SCROLL_VALUE.into(), Tag::Int(100));
            c
        })), (1, 5));
        assert_eq!(scroll_format(1, 5), "0:05");
        assert_eq!(scroll_format(0, 1), "2t");
    }
}
