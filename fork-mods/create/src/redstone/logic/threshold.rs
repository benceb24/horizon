//! The threshold switch (`stockpile_switch`: `ThresholdSwitchBlock`, `ThresholdSwitchBlockEntity`,
//! `ThresholdSwitchScreen`, `ConfigureThresholdSwitchPacket`). Package R2 of the Create-95 plan
//! owns this file.
//!
//! The switch measures the inventory or tank its `target` points to every 10 ticks (its lazy
//! tick): the items its filter takes against the space of every slot, or the fluid against the
//! tanks' capacity. It turns on at or above `OnAboveAmount` and off at or below
//! `OffBelowAmount`; its signal follows 2 ticks later (`PoweredAfterDelay`), inverted when set.
//! The `level` property (0 to 5) shows the fill on the block. Using it opens its screen: the two
//! marks (mouse wheel), items or stacks, and invert; the screen sends them to the server.
//!
//! A level hook can't read block entity data, so the signal each switch gives is mirrored in
//! [`SIGNAL`] by its block entity's tick (as R1 does for links and levers).

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockEntityTicksEvent, BlockEntityUpdateTagEvent, BlockPart, BlockState,
    BlockUpdateFlags, ClientHost, Compound, DrawContext, Flow, Host, HostSide, InteractionResult, ItemStack, LevelHost,
    LevelRef, NeighbourUpdate, PayloadCodec, PayloadId, Registrar, RegistrationContext, ServerHost, Tag, Text, ToServer,
    UsePhase, VarInt, FLUIDS, ITEMS,
};

use super::observer::{detector_slot, directed_placement, face_dir, offset, target_h, target_l};
use crate::features::{Feature, ValueBoxes};
use crate::kinetics::geometry::Dir;
use crate::kinetics::world as kw;
use crate::logistics::{filter, value_box};
use crate::ui::{self, IconButton, ScrollInput, icons, textures};

pub const ON_ABOVE: &str = "OnAboveAmount";
pub const OFF_BELOW: &str = "OffBelowAmount";
pub const CURRENT: &str = "CurrentAmount";
pub const CURRENT_MIN: &str = "CurrentMinAmount";
pub const CURRENT_MAX: &str = "CurrentMaxAmount";
pub const IN_STACKS: &str = "InStacks";
pub const POWERED: &str = "Powered";
pub const INVERTED: &str = "Inverted";
pub const POWERED_AFTER_DELAY: &str = "PoweredAfterDelay";
/// The port's own: what the target is (`ThresholdType` ordinal: 0 unsupported, 1 item, 2 fluid),
/// for the client's screen (Create's client asks the capabilities itself).
pub const TARGET_TYPE: &str = "HorizonTargetType";

/// Each switch's signal (`isPowered`), per dimension and position.
static SIGNAL: Mutex<Option<HashMap<String, HashMap<[i32; 3], bool>>>> = Mutex::new(None);
/// `scheduleBlockTick`: (dimension, position, game time) of `updatePowerAfterDelay`.
static DELAYED: Mutex<Vec<(String, [i32; 3], i64)>> = Mutex::new(Vec::new());
/// Level properties to set: (dimension, position, level, with neighbour updates).
static LEVELS: Mutex<Vec<(String, [i32; 3], i32, bool)>> = Mutex::new(Vec::new());
/// Switches just placed (`onPlace` → `updateCurrentLevel`).
static PLACED: Mutex<Vec<(String, [i32; 3])>> = Mutex::new(Vec::new());

fn signal(dim: &str, pos: [i32; 3]) -> bool {
    SIGNAL.lock().unwrap().as_ref().and_then(|m| m.get(dim)).and_then(|m| m.get(&pos).copied()).unwrap_or(false)
}

fn set_signal(dim: &str, pos: [i32; 3], on: bool) {
    SIGNAL.lock().unwrap().get_or_insert_with(HashMap::default).entry(dim.to_owned()).or_default().insert(pos, on);
}

/// A number Create writes as a float (`OnAboveAmount`) or an int.
fn num(nbt: &Compound, key: &str, default: i32) -> i32 {
    match nbt.get(&key.into()) {
        Some(Tag::Float(b)) => f32::from_bits(*b) as i32,
        Some(Tag::Double(b)) => f64::from_bits(*b) as i32,
        Some(Tag::Int(v)) => *v,
        Some(Tag::Long(v)) => *v as i32,
        Some(Tag::Short(v)) => *v as i32,
        Some(Tag::Byte(v)) => *v as i32,
        _ => default,
    }
}

/// The switch's settings and readings (`ThresholdSwitchBlockEntity`'s fields), with Create's
/// defaults for a new one.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    pub on_above: i32,
    pub off_below: i32,
    pub min: i32,
    pub current: i32,
    pub max: i32,
    pub in_stacks: bool,
    pub redstone: bool,
    pub inverted: bool,
    pub powered_after_delay: bool,
    pub kind: i32,
}

impl State {
    pub fn read(nbt: &Compound) -> State {
        State {
            on_above: num(nbt, ON_ABOVE, 128),
            off_below: num(nbt, OFF_BELOW, 64),
            min: num(nbt, CURRENT_MIN, 0),
            current: num(nbt, CURRENT, -1),
            max: num(nbt, CURRENT_MAX, 0),
            in_stacks: kw::get_bool(nbt, IN_STACKS),
            redstone: kw::get_bool(nbt, POWERED),
            inverted: kw::get_bool(nbt, INVERTED),
            powered_after_delay: kw::get_bool(nbt, POWERED_AFTER_DELAY),
            kind: num(nbt, TARGET_TYPE, 0),
        }
    }

    pub fn write(&self, nbt: &mut Compound) {
        nbt.insert(ON_ABOVE.into(), kw::f32_tag(self.on_above as f32));
        nbt.insert(OFF_BELOW.into(), kw::f32_tag(self.off_below as f32));
        nbt.insert(INVERTED.into(), kw::bool_tag(self.inverted));
        nbt.insert(CURRENT.into(), Tag::Int(self.current));
        nbt.insert(CURRENT_MIN.into(), Tag::Int(self.min));
        nbt.insert(CURRENT_MAX.into(), Tag::Int(self.max));
        nbt.insert(IN_STACKS.into(), kw::bool_tag(self.in_stacks));
        nbt.insert(POWERED.into(), kw::bool_tag(self.redstone));
        nbt.insert(POWERED_AFTER_DELAY.into(), kw::bool_tag(self.powered_after_delay));
        nbt.insert(TARGET_TYPE.into(), Tag::Int(self.kind));
    }

    /// The hysteresis of `updateCurrentLevel` once the level is read: whether the state flipped.
    pub fn settle(&mut self) -> bool {
        self.current = self.current.clamp(self.min, self.max.max(self.min));
        let before = self.redstone;
        if self.redstone && self.current <= self.off_below {
            self.redstone = false;
        } else if !self.redstone && self.current >= self.on_above {
            self.redstone = true;
        }
        before != self.redstone
    }

    /// The `level` property: 0 when empty, else 1 + 4 × the fill.
    pub fn display_level(&self) -> i32 {
        if self.current <= 0 {
            return 0;
        }
        let normed = (self.current - self.min) as f32 / (self.max - self.min) as f32;
        (1.0 + normed * 4.0) as i32
    }

    /// `shouldBePowered`.
    pub fn should_be_powered(&self) -> bool {
        self.inverted != self.redstone
    }
}

/// What `updateCurrentLevel` reads from the target: (min, current, max, kind) or None when it
/// has no inventory or tank.
fn measure(host: &mut dyn ServerHost, level: LevelRef, target: [i32; 3], filt: Option<&Compound>) -> Option<(i32, i32, i32, i32)> {
    let id = level.block(&*host, target).map(|b| b.id(&*host)).unwrap_or_default();
    // `isSuitableInventory`: not a stock ticker.
    let items = if id == "create:stock_ticker" { None } else { level.capability(host, &ITEMS, target, None) };
    let tanks = level.capability(host, &FLUIDS, target, None);
    if items.is_none() && tanks.is_none() {
        return None;
    }
    let (mut current, mut max) = (0i64, 0i64);
    let mut kind = 0;
    if let Some(handler) = items {
        kind = 1;
        for i in 0..handler.size(host) {
            let amount = handler.amount(host, i);
            let res = handler.resource(host, i).filter(|_| amount > 0);
            let space = match &res {
                Some(r) => {
                    let stack_max = host.max_stack_size(r.as_stack().item()).unwrap_or(64);
                    stack_max.min(handler.capacity(host, i, r).max(amount))
                }
                None => 64,
            };
            if space == 0 {
                continue;
            }
            max += i64::from(space);
            if let Some(r) = res
                && filt.is_none_or(|f| filter::test(&*host, f, r.as_stack()))
            {
                current += i64::from(amount);
            }
        }
    }
    if let Some(handler) = tanks {
        if kind == 0 {
            kind = 2;
        }
        let water = crate::fluids::stack_of(&*host, "minecraft:water", 1).map(|s| mod_api::FluidResource::of(&s));
        for i in 0..handler.size(host) {
            let amount = handler.amount(host, i);
            let res = handler.resource(host, i).filter(|_| amount > 0);
            let space = match res.as_ref().or(water.as_ref()) {
                Some(r) => handler.capacity(host, i, r),
                None => 0,
            };
            if space == 0 {
                continue;
            }
            max += i64::from(space);
            if let Some(r) = res {
                let stack = r.to_stack(amount);
                if filt.is_none_or(|f| filter::test_fluid(host, f, &stack)) {
                    current += i64::from(amount);
                }
            }
        }
    }
    Some((0, current.min(i64::from(i32::MAX)) as i32, max.min(i64::from(i32::MAX)) as i32, kind))
}

/// `updateCurrentLevel`, inside the block entity's tick (`nbt` is its data).
fn update_current_level(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], nbt: &mut Compound) {
    let dim = level.dimension_id().to_owned();
    let Some(s) = level.block_state(&*host, pos) else {
        return;
    };
    let target = offset(pos, target_h(&*host, s));
    let mut st = State::read(nbt);
    let filt = filter::of_nbt(nbt);
    let now = level.game_time(&*host).unwrap_or(0);
    match measure(host, level, target, filt.as_ref()) {
        None => {
            st.min = -1;
            st.max = -1;
            st.kind = 0;
            if st.current != -1 {
                st.current = -1;
                st.redstone = false;
                LEVELS.lock().unwrap().push((dim.clone(), pos, 0, true));
                DELAYED.lock().unwrap().push((dim, pos, now + 2));
            }
            st.write(nbt);
        }
        Some((min, current, max, kind)) => {
            st.min = min;
            st.current = current;
            st.max = max;
            st.kind = kind;
            let update = st.settle();
            LEVELS.lock().unwrap().push((dim.clone(), pos, st.display_level(), update));
            if update {
                DELAYED.lock().unwrap().push((dim, pos, now + 2));
            }
            st.write(nbt);
        }
    }
}

// --- The block. ---

struct SwitchPart;

#[mod_api::horizon_part]
impl BlockPart for SwitchPart {
    fn state_for_placement(&self, level: &dyn LevelHost, event: &mut mod_api::StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        directed_placement(level, event, false).map(Some)
    }

    fn is_signal_source(&self, _level: &dyn LevelHost, event: &mut mod_api::IsSignalSourceEvent) {
        event.source = true;
    }

    /// `getSignal`: 15 while powered, but not into its target.
    fn block_signal(&self, level: &dyn LevelHost, event: &mut mod_api::BlockSignalEvent) {
        let target = target_l(level, event.state);
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        event.signal = if !event.direct && face_dir(event.face) != target && signal(event.dimension.key().id(), pos) {
            15
        } else {
            0
        };
    }

    /// `canConnectRedstone`: any side but the target.
    fn should_redstone_wire_connect_to(&self, level: &dyn LevelHost, event: &mut mod_api::ShouldRedstoneWireConnectToEvent) {
        let target = target_l(level, event.state);
        event.connected = event.direction.is_some_and(|d| face_dir(d).opposite() != target);
    }

    fn on_block_state_change(&self, level: mod_api::LevelSide, event: &mut mod_api::OnBlockStateChangeEvent) {
        let mod_api::LevelSide::Server(level) = level else {
            return;
        };
        if event.predicted || level.state_block(event.old) == level.state_block(event.new) {
            return;
        }
        PLACED.lock().unwrap().push((event.dimension.key().id().to_owned(), [event.pos.x, event.pos.y, event.pos.z]));
    }
}

struct SwitchEntity;

#[mod_api::horizon_part]
impl BlockPart for SwitchEntity {}

#[mod_api::horizon_part]
impl BlockEntityPart for SwitchEntity {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let dim = host.dimension().to_owned();
        let Some(level) = host.level(&dim) else {
            return;
        };
        let pos = event.pos;
        let nbt = &mut event.entity.nbt;
        set_signal(&dim, pos, kw::get_bool(nbt, POWERED_AFTER_DELAY));
        // `lazyTick` every 10 ticks, spread by position; a new switch measures at once.
        let now = level.game_time(&*host).unwrap_or(0);
        let phase = (pos[0] ^ pos[1].wrapping_mul(31) ^ pos[2].wrapping_mul(17)).rem_euclid(10) as i64;
        let fresh = nbt.get(&CURRENT.into()).is_none();
        if !fresh && now.rem_euclid(10) != phase {
            *event.reply = mod_api::BlockEntityTickReply::Unchanged;
            return;
        }
        let before = nbt.clone();
        update_current_level(host, level, pos, nbt);
        if *nbt == before {
            *event.reply = mod_api::BlockEntityTickReply::Unchanged;
        } else {
            crate::features::shared().kinetics.sync(&dim, pos);
        }
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let mut tag = Compound::new();
        for key in [ON_ABOVE, OFF_BELOW, CURRENT, CURRENT_MIN, CURRENT_MAX, IN_STACKS, POWERED, INVERTED, POWERED_AFTER_DELAY, TARGET_TYPE, filter::FILTER] {
            if let Some(v) = event.entity.nbt.get(&key.into()) {
                tag.insert(key.into(), v.clone());
            }
        }
        Some(tag)
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut mod_api::BlockEntitySubmitEvent<'_>) {
        crate::render_logistics::draw_filters(host, event);
    }
}

/// `updatePowerAfterDelay`: the signal follows `shouldBePowered`, the neighbours told.
fn power_after_delay(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    let Some(entity) = host.block_entity(level, pos) else {
        return;
    };
    let data = entity.data(&*host).unwrap_or_default();
    let st = State::read(&data);
    let on = st.should_be_powered();
    let mut write = Compound::new();
    write.insert(POWERED_AFTER_DELAY.into(), kw::bool_tag(on));
    let _ = entity.merge_data(host, write);
    set_signal(level.dimension_id(), pos, on);
    if let Some(s) = level.block_state(&*host, pos) {
        let _ = level.update_neighbors(host, pos, s, NeighbourUpdate::Neighbours);
    }
    crate::features::shared().kinetics.sync(level.dimension_id(), pos);
}

fn take_mine<T>(m: &Mutex<Vec<T>>, keep: impl Fn(&T) -> bool) -> Vec<T> {
    let mut v = m.lock().unwrap();
    let (mine, rest): (Vec<T>, Vec<T>) = v.drain(..).partition(|e| keep(e));
    *v = rest;
    mine
}

fn is_switch(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    level.block(host, pos).map(|b| b.id(host)).as_deref() == Some("create:stockpile_switch")
}

fn level_tick(host: &mut dyn ServerHost, level: LevelRef) {
    let dim = level.dimension_id().to_owned();
    let now = level.game_time(&*host).unwrap_or(0);
    for (_, pos) in take_mine(&PLACED, |e| e.0 == dim) {
        // `onPlace` → `updateCurrentLevel`: the block entity measures on its next tick.
        if let Some(e) = host.block_entity(level, pos) {
            let mut c = Compound::new();
            c.insert(CURRENT.into(), Tag::Int(-1));
            let _ = e.merge_data(host, c);
        }
    }
    for (_, pos, lvl, update) in take_mine(&LEVELS, |e| e.0 == dim) {
        if !is_switch(&*host, level, pos) {
            continue;
        }
        let Some(s) = level.block_state(&*host, pos) else {
            continue;
        };
        let Some(new) = crate::redstone::state::with(&*host, s, "level", &lvl.to_string()) else {
            continue;
        };
        if new != s {
            let flags = if update { BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS } else { BlockUpdateFlags::CLIENTS };
            let _ = level.set_block(host, pos, new, flags);
        }
    }
    for (_, pos, _) in take_mine(&DELAYED, |e| e.0 == dim && e.2 <= now) {
        if is_switch(&*host, level, pos) {
            power_after_delay(host, level, pos);
        }
    }
}

// --- The screen packet. ---

/// `ConfigureThresholdSwitchPacket`.
#[derive(Debug, Clone, PayloadCodec)]
pub struct Configure {
    pub dimension: String,
    pub x: VarInt,
    pub y: VarInt,
    pub z: VarInt,
    pub off_below: VarInt,
    pub on_above: VarInt,
    pub invert: bool,
    pub in_stacks: bool,
}

static SEND: OnceLock<ToServer<Configure>> = OnceLock::new();

/// `applySettings` from a player near the switch; then `setInverted` (power follows at once when
/// it changed).
fn receive(host: &mut dyn ServerHost, player: mod_api::PlayerRef, p: &Configure) {
    let pos = [p.x.0, p.y.0, p.z.0];
    let Some(level) = host.level(&p.dimension) else { return };
    let Some(at) = player.entity().position(&*host) else { return };
    let d2: f64 = (0..3).map(|i| (pos[i] as f64 + 0.5 - at[i]).powi(2)).sum();
    if d2 > 20.0 * 20.0 || !is_switch(&*host, level, pos) {
        return;
    }
    let Some(entity) = host.block_entity(level, pos) else { return };
    let data = entity.data(&*host).unwrap_or_default();
    let mut st = State::read(&data);
    let invert_changed = st.inverted != p.invert;
    st.off_below = p.off_below.0;
    st.on_above = p.on_above.0;
    st.inverted = p.invert;
    st.in_stacks = p.in_stacks;
    let mut write = Compound::new();
    st.write(&mut write);
    let _ = entity.merge_data(host, write);
    if invert_changed {
        power_after_delay(host, level, pos);
    }
    crate::features::shared().kinetics.sync(level.dimension_id(), pos);
}

// --- The screen (client). ---

const W: f32 = 182.0;
const H: f32 = 103.0;

struct Ui {
    dimension: String,
    pos: [i32; 3],
    on_above: ScrollInput,
    off_below: ScrollInput,
    in_stacks: ScrollInput,
    confirm: IconButton,
    flip: IconButton,
    inverted: bool,
    /// Ticks since the last change, -1 when sent (`lastModification`).
    last_modification: i32,
    origin: [f32; 2],
}

static UI: Mutex<Option<Ui>> = Mutex::new(None);
static OPEN: Mutex<Option<(String, [i32; 3])>> = Mutex::new(None);
static CLOSE: Mutex<bool> = Mutex::new(false);
static PENDING: Mutex<Vec<Configure>> = Mutex::new(Vec::new());

fn origin(size: [f32; 2]) -> [f32; 2] {
    [((size[0] - W) / 2.0).floor() - 20.0, ((size[1] - H) / 2.0).floor()]
}

fn client_data(host: &dyn ClientHost, dim: &str, pos: [i32; 3]) -> Compound {
    host.level(dim).and_then(|l| host.block_entity(l, pos)).and_then(|e| e.data(host)).unwrap_or_default()
}

/// `getValueStep`.
fn value_step(kind: i32, stacks: bool) -> i32 {
    if kind == 2 {
        1000
    } else if stacks {
        64
    } else {
        1
    }
}

impl Ui {
    fn new(dimension: String, pos: [i32; 3], st: &State) -> Ui {
        let mut ui = Ui {
            dimension,
            pos,
            on_above: ScrollInput::new([0.0; 4]).titled(ui::lang("gui.threshold_switch.upper_threshold")),
            off_below: ScrollInput::new([0.0; 4]).titled(ui::lang("gui.threshold_switch.lower_threshold")),
            in_stacks: ScrollInput::selection(
                [0.0; 4],
                vec![ui::lang("schedule.condition.threshold.items"), ui::lang("schedule.condition.threshold.stacks")],
            )
            .titled(ui::lang("schedule.condition.threshold.item_measure")),
            confirm: IconButton::new([0.0; 2], icons::I_CONFIRM),
            flip: IconButton::new([0.0; 2], icons::I_FLIP),
            inverted: st.inverted,
            last_modification: -1,
            origin: [f32::NAN; 2],
        };
        ui.flip.tooltip = vec![ui::lang("gui.threshold_switch.invert_signal")];
        ui.in_stacks.set_state(st.in_stacks as i32);
        ui.on_above.min = i32::MIN;
        ui.on_above.max = i32::MAX;
        ui.off_below.min = i32::MIN;
        ui.off_below.max = i32::MAX;
        ui.on_above.state = st.on_above;
        ui.off_below.state = st.off_below;
        ui
    }

    fn layout(&mut self, o: [f32; 2], kind: i32) {
        let for_items = kind == 1;
        let w = if for_items { 48.0 } else { 103.0 };
        self.origin = o;
        self.in_stacks.rect = [o[0] + 100.0, o[1] + 23.0, 52.0, 42.0];
        self.on_above.rect = [o[0] + 48.0, o[1] + 23.0, w, 18.0];
        self.off_below.rect = [o[0] + 48.0, o[1] + 47.0, w, 18.0];
        self.confirm.at = [o[0] + W - 33.0, o[1] + H - 24.0];
        self.flip.at = [o[0] + W - 62.0, o[1] + H - 24.0];
    }

    /// `updateInputBoxes`: each mark kept in its range, a multiple of the step.
    fn update_inputs(&mut self, st: &State) {
        let step = value_step(st.kind, self.in_stacks.state == 1);
        let (min, max) = (st.min + step, st.max);
        self.on_above.min = min;
        self.on_above.max = max + 1;
        let r = (self.on_above.state / step * step).clamp(min, max.max(min));
        self.on_above.state = r;
        let (min, max) = (st.min, st.max - step);
        self.off_below.min = min;
        self.off_below.max = max + 1;
        let r = (self.off_below.state / step * step).clamp(min, max.max(min));
        self.off_below.state = r;
    }

    fn configure(&self) -> Configure {
        Configure {
            dimension: self.dimension.clone(),
            x: VarInt(self.pos[0]),
            y: VarInt(self.pos[1]),
            z: VarInt(self.pos[2]),
            off_below: VarInt(self.off_below.state),
            on_above: VarInt(self.on_above.state),
            invert: self.inverted,
            in_stacks: self.in_stacks.state == 1,
        }
    }
}

/// A use on the switch opens its screen on the client; a wrench passes.
fn use_item_on_block(host: HostSide, event: &mut mod_api::UseItemOnBlockEvent<'_>) -> Flow {
    if event.phase != UsePhase::Block {
        return Flow::Continue;
    }
    let h: &dyn Host = match &host {
        HostSide::Server(h) => &**h,
        HostSide::Client(h) => &**h,
    };
    let click = event.click;
    let Some(level) = h.level(click.dimension.key().id()) else { return Flow::Continue };
    if !is_switch(h, level, click.pos) {
        return Flow::Continue;
    }
    if click.stack.is_some_and(|s| s.count() > 0 && s.item().id(h) == "create:wrench") {
        return Flow::Continue;
    }
    // A click on the filter slot is the value box's.
    if let Some(face) = Dir::from_offset(click.hit.face)
        && let Some(slot) = detector_slot(h, level, click.pos, face, true)
    {
        let local: Vec<f64> = (0..3).map(|i| click.hit.point[i] - f64::from(click.pos[i])).collect();
        let d = (0..3).map(|i| (local[i] - slot[i]).powi(2)).sum::<f64>().sqrt();
        if d < 0.25 {
            return Flow::Continue;
        }
    }
    if matches!(host, HostSide::Client(_)) && click.hand == mod_api::Hand::Main {
        *OPEN.lock().unwrap() = Some((click.dimension.key().id().to_owned(), click.pos));
    }
    *event.cancellation_result = InteractionResult::Success;
    Flow::Cancel
}

fn client_tick(host: &mut dyn ClientHost) {
    if let Some((dimension, pos)) = OPEN.lock().unwrap().take() {
        let st = State::read(&client_data(host, &dimension, pos));
        if host.mod_screen_open("create") {
            *UI.lock().unwrap() = Some(Ui::new(dimension, pos, &st));
        }
    }
    let close = std::mem::take(&mut *CLOSE.lock().unwrap());
    let mut guard = UI.lock().unwrap();
    if let Some(ui) = guard.as_mut() {
        let st = State::read(&client_data(host, &ui.dimension, ui.pos));
        ui.update_inputs(&st);
        if ui.last_modification >= 0 {
            ui.last_modification += 1;
        }
        if ui.last_modification >= 20 {
            ui.last_modification = -1;
            PENDING.lock().unwrap().push(ui.configure());
        }
    }
    if guard.is_some() && (close || host.mod_screen() != Some("create")) {
        // `removed`: the settings go to the server.
        let ui = guard.take().unwrap();
        PENDING.lock().unwrap().push(ui.configure());
        drop(guard);
        if close {
            host.mod_screen_close("create");
        }
    } else {
        drop(guard);
    }
    let pending = std::mem::take(&mut *PENDING.lock().unwrap());
    if let Some(token) = SEND.get() {
        for p in &pending {
            let _ = token.send(host, p);
        }
    }
}

fn item_of(host: &dyn ClientHost, id: &str) -> Option<mod_api::ItemKey> {
    host.item_key(&mod_api::Identifier::parse(id).ok()?)
}

fn tr(host: &dyn ClientHost, key: &str) -> String {
    ui::plain(host, &ui::lang(key))
}

/// `ThresholdSwitchBlockEntity.format`.
fn format(host: &dyn ClientHost, kind: i32, value: i32, stacks: bool) -> String {
    let suffix = match kind {
        1 if stacks => "schedule.condition.threshold.stacks",
        1 => "schedule.condition.threshold.items",
        _ => "schedule.condition.threshold.buckets",
    };
    format!("{value} {}", tr(host, suffix))
}

fn render(host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
    let mut guard = UI.lock().unwrap();
    let Some(ui) = guard.as_mut() else { return };
    if host.mod_screen() != Some("create") {
        return;
    }
    let st = State::read(&client_data(host, &ui.dimension, ui.pos));
    let draw: &mut dyn DrawContext = &mut *event.draw;
    let mouse = event.screen.mouse;
    let size = draw.size();
    let o = origin(size);
    ui.layout(o, st.kind);
    let (x, y) = (o[0], o[1]);
    draw.fill_gradient([0.0, 0.0, size[0], size[1]], 0xC010_1010, 0xD010_1010);
    textures::THRESHOLD_SWITCH.draw(draw, o);
    let title = tr(host, "gui.threshold_switch.title");
    let tw = draw.text_width(&title);
    draw.text(&title, [x + W / 2.0 - (tw / 2.0).floor(), y + 4.0], 0xFF59_2324, false);
    let for_items = st.kind == 1;
    let input_bg = if for_items { textures::THRESHOLD_SWITCH_ITEMCOUNT_INPUTS } else { textures::THRESHOLD_SWITCH_MISC_INPUTS };
    input_bg.draw(draw, [x + 44.0, y + 21.0]);
    input_bg.draw(draw, [x + 44.0, y + 45.0]);
    let stacks = ui.in_stacks.state == 1;
    let step = value_step(st.kind, stacks);
    if for_items {
        let suffix = tr(host, if stacks { "schedule.condition.threshold.stacks" } else { "schedule.condition.threshold.items" });
        draw.text(&suffix, [x + 105.0, y + 28.0], 0xFFFF_FFFF, true);
        draw.text(&suffix, [x + 105.0, y + 52.0], 0xFFFF_FFFF, true);
    }
    let shown = |v: i32| -> String {
        if st.kind == 0 {
            String::new()
        } else if for_items {
            (v / step).to_string()
        } else {
            format(host, st.kind, v / step, stacks)
        }
    };
    draw.text(&format!("\u{2265} {}", shown(ui.on_above.state)), [x + 53.0, y + 28.0], 0xFFFF_FFFF, true);
    draw.text(&format!("\u{2264} {}", shown(ui.off_below.state)), [x + 53.0, y + 52.0], 0xFFFF_FFFF, true);
    // The block, large, beside the window.
    if let Some(item) = item_of(host, "create:stockpile_switch")
        && let Some(stack) = ItemStack::new(item, 1)
    {
        draw.item_stack(&stack, [x + W + 6.0, y + H - 56.0], 80.0);
    }
    // The target's item, or a barrier.
    let item_at = [x + 13.0, y + 80.0];
    let target_item = host.level(&ui.dimension).and_then(|level| {
        let s = level.block_state(host, ui.pos)?;
        let t = offset(ui.pos, target_h(host, s));
        let block = level.block(host, t)?;
        if block.id(host) == "minecraft:air" {
            return None;
        }
        ItemStack::new(host.block_item(block)?, 1)
    });
    let shown_item = target_item.clone().or_else(|| {
        item_of(host, "minecraft:barrier").and_then(|k| ItemStack::new(k, 1))
    });
    if let Some(s) = &shown_item {
        draw.item_stack(s, item_at, 16.0);
    }
    // The torches: the top row is lit when it powers.
    let torch = [x + 23.0, y + 24.0];
    let top = st.inverted ^ st.powered_after_delay;
    textures::THRESHOLD_SWITCH_CURRENT_STATE.draw(draw, [torch[0] - 3.0, torch[1] - 4.0 + if top { 0.0 } else { 24.0 }]);
    let torch_item = item_of(host, "minecraft:redstone_torch").and_then(|k| ItemStack::new(k, 1));
    for (i, power) in [true, false].into_iter().enumerate() {
        let at = [torch[0], torch[1] + 26.0 * i as f32];
        if let Some(t) = &torch_item {
            draw.item_stack(t, at, 16.0);
        }
        if !(st.inverted ^ power) {
            draw.fill([at[0], at[1], 16.0, 16.0], 0x9020_2020);
        }
    }
    if st.kind != 0 {
        if for_items {
            ui.in_stacks.rect = [x + 100.0, y + 23.0, 52.0, 42.0];
        }
    }
    ui.confirm.draw(draw, mouse, false);
    ui.flip.draw(draw, mouse, false);
    // Tooltips.
    if ui::inside(mouse, [item_at[0], item_at[1], 16.0, 16.0]) {
        let mut lines = Vec::new();
        match &target_item {
            None => {
                lines.push(ui::lang("gui.threshold_switch.not_attached"));
            }
            Some(s) => {
                lines.push(Text::literal(host.hover_name(s)));
                if st.kind == 0 {
                    lines.push(ui::colored(ui::lang("gui.threshold_switch.incompatible"), 0xAAAAAA, false));
                } else {
                    let cur = format(host, st.kind, st.current / step, stacks);
                    lines.push(ui::colored(
                        Text::translate("create.gui.threshold_switch.currently", vec![Text::literal(cur)]),
                        0x00AAAA,
                        false,
                    ));
                    let max = format(host, st.kind, st.max / step, stacks);
                    lines.push(ui::colored(
                        Text::translate("create.gui.threshold_switch.range_max", vec![Text::literal(max)]),
                        0xAAAAAA,
                        false,
                    ));
                }
            }
        }
        ui::tooltip(draw, &lines, mouse);
        return;
    }
    for (i, power) in [true, false].into_iter().enumerate() {
        if ui::inside(mouse, [torch[0], torch[1] + 26.0 * i as f32, 16.0, 16.0]) {
            let key = if power ^ st.inverted { "gui.threshold_switch.power_on_when" } else { "gui.threshold_switch.power_off_when" };
            ui::tooltip(draw, &[ui::colored(ui::lang(key), ui::HEADER_RGB, false)], mouse);
            return;
        }
    }
    if ui.flip.hovered(mouse) {
        ui::tooltip(draw, &ui.flip.tooltip.clone(), mouse);
        return;
    }
    if st.kind != 0 {
        for input in [&ui.on_above, &ui.off_below] {
            if input.hovered(mouse) {
                ui::tooltip(draw, &input.tooltip(), mouse);
                return;
            }
        }
        if for_items && ui.in_stacks.hovered(mouse) && !ui.on_above.hovered(mouse) && !ui.off_below.hovered(mouse) {
            ui::tooltip(draw, &ui.in_stacks.tooltip(), mouse);
        }
    }
}

fn clicked(button: i32, mouse: [f32; 2]) -> bool {
    let mut guard = UI.lock().unwrap();
    let Some(ui) = guard.as_mut() else { return false };
    if ui.confirm.clicked(mouse, button) {
        *CLOSE.lock().unwrap() = true;
    } else if ui.flip.clicked(mouse, button) {
        ui.inverted = !ui.inverted;
        PENDING.lock().unwrap().push(ui.configure());
    }
    true
}

/// The wheel over a mark (`withStepFunction`: the step, ten steps with shift) or the unit.
/// Raising the upper mark to or past the lower pushes the lower one along, and back.
fn scrolled(host: &dyn ClientHost, mouse: [f32; 2], delta: f32, shift: bool) -> bool {
    let mut guard = UI.lock().unwrap();
    let Some(ui) = guard.as_mut() else { return false };
    let st = {
        let data = client_data(host, &ui.dimension, ui.pos);
        State::read(&data)
    };
    if st.kind == 0 || delta == 0.0 {
        return true;
    }
    let step = value_step(st.kind, ui.in_stacks.state == 1);
    let by = if shift { 10 * step } else { step } * delta.signum() as i32;
    if ui.on_above.hovered(mouse) {
        let state = (ui.on_above.state + by).clamp(ui.on_above.min, ui.on_above.max - 1);
        ui.on_above.state = state;
        if (ui.off_below.state / step != 0 || state / step != 0) && ui.off_below.state / step >= state / step {
            ui.off_below.state = (state - step) / step * step;
        }
        ui.last_modification = 0;
        crate::fx::play_ui(host, crate::fx::sounds::SCROLL_VALUE, 1.5);
    } else if ui.off_below.hovered(mouse) {
        let state = (ui.off_below.state + by).clamp(ui.off_below.min, ui.off_below.max - 1);
        ui.off_below.state = state;
        if (ui.on_above.state / step != 0 || state / step != 0) && ui.on_above.state / step <= state / step {
            ui.on_above.state = (state + step) / step * step;
        }
        ui.last_modification = 0;
        crate::fx::play_ui(host, crate::fx::sounds::SCROLL_VALUE, 1.5);
    } else if st.kind == 1 && ui.in_stacks.scrolled(host, mouse, delta, false) {
        ui.last_modification = 0;
    }
    ui.update_inputs(&st);
    true
}

// --- The feature. ---

pub struct Threshold;

pub static FEATURE: Threshold = Threshold;

fn slot(host: &dyn Host, level: LevelRef, pos: [i32; 3], _which: u8, side: Dir) -> value_box::Offset {
    detector_slot(host, level, pos, side, true)
}

fn board(_host: &dyn Host, _found: value_box::Found, _nbt: Option<&Compound>) -> value_box::Board {
    value_box::Board {
        title: "create.logistics.filter",
        rows: Vec::new(),
        max: 1,
        milestone: 1,
        options: &[],
        icons: [0.0, 0.0],
    }
}

static VALUE_BOXES: [ValueBoxes; 1] =
    [ValueBoxes { block: "create:stockpile_switch", kinds: &[value_box::Kind::Filter], slot, board }];

impl Feature for Threshold {
    fn name(&self) -> &'static str {
        "redstone::logic::threshold"
    }

    fn register(&self, registrar: &mut dyn Registrar, _context: &RegistrationContext) {
        let key = registrar.block_key("create:stockpile_switch");
        registrar.block_part(key, SwitchPart);
        let ty = registrar.block_entity_type("stockpile_switch").blocks(&["stockpile_switch"]).build();
        let attached = registrar.block_entity_part(&ty, SwitchEntity);
        debug_assert!(attached.is_ok(), "stockpile_switch: {attached:?}");
        let mut payloads = registrar.payload_handlers();
        let mut view = payloads.registrar("1");
        let token = view.play_to_server_typed::<Configure>(PayloadId("create:configure_stockswitch".into()), |p, cx| {
            let player = cx.player().map_err(|e| format!("{e:?}"))?;
            let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
            receive(host, player, &p);
            Ok(())
        });
        let _ = SEND.set(token);
    }

    fn level_tick(&self, host: &mut dyn ServerHost, level: LevelRef) {
        level_tick(host, level);
    }

    fn use_item_on_block(&self, host: HostSide, event: &mut mod_api::UseItemOnBlockEvent<'_>) -> Flow {
        use_item_on_block(host, event)
    }

    fn client_tick(&self, host: &mut dyn ClientHost) {
        client_tick(host);
    }

    fn screen_render(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
        render(host, event);
    }

    fn screen_mouse_pressed(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        if host.mod_screen() == Some("create") && UI.lock().unwrap().is_some() && clicked(event.button as i32, event.screen.mouse) {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn screen_mouse_scrolled(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenMouseScrolledPreEvent<'_>) -> Flow {
        if host.mod_screen() == Some("create")
            && UI.lock().unwrap().is_some()
            && scrolled(host, event.screen.mouse, event.scroll[1] as f32, host.modifiers().shift())
        {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn value_boxes(&self) -> &'static [ValueBoxes] {
        &VALUE_BOXES
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(current: i32, redstone: bool) -> State {
        State {
            on_above: 128,
            off_below: 64,
            min: 0,
            current,
            max: 27 * 64,
            in_stacks: false,
            redstone,
            inverted: false,
            powered_after_delay: false,
            kind: 1,
        }
    }

    /// On at or above the upper mark, off at or below the lower, held in between.
    #[test]
    fn hysteresis() {
        let mut s = state(128, false);
        assert!(s.settle() && s.redstone);
        let mut s = state(100, true);
        assert!(!s.settle() && s.redstone);
        let mut s = state(64, true);
        assert!(s.settle() && !s.redstone);
        let mut s = state(100, false);
        assert!(!s.settle() && !s.redstone);
    }

    /// `(int) (1 + fill × 4)`: a full chest shows 5, one item 1, empty 0.
    #[test]
    fn display_levels() {
        assert_eq!(state(27 * 64, false).display_level(), 5);
        assert_eq!(state(1, false).display_level(), 1);
        assert_eq!(state(0, false).display_level(), 0);
        assert_eq!(state(27 * 32, false).display_level(), 3);
    }

    #[test]
    fn defaults_of_a_new_switch() {
        let s = State::read(&Compound::new());
        assert_eq!((s.on_above, s.off_below, s.current), (128, 64, -1));
    }
}
