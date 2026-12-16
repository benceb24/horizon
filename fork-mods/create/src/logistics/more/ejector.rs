//! The weighted ejector (`EjectorBlock`, `EjectorBlockEntity`, `EjectorRenderer`): a kinetic
//! depot that winds its lid down at `|rpm| / 256 / distance` a tick, then, charged, throws
//! what it holds (once `maxStackSize` items are on it, "*" for any) and what stands on it along
//! an `EntityLauncher` arc to its target, `HorizontalDistance` blocks along its facing and
//! `VerticalDistance` up. A redstone signal holds it.
//!
//! Items in flight live in `LaunchedItems` (`Item`, `Location` ticks out) and land in the
//! target's depot, belt or ejector (`DirectBeltInputBehaviour`, from above), else drop there.
//! One flying item at a time is traced for obstacles (`scanTrajectoryForObstacles`, every
//! `ejectorScanInterval` ticks): a hit sets `EarlyTarget*`.
//!
//! Port notes: the client's block entity doesn't tick, so the lid is drawn from the state, its
//! value when the state changed and the game time then (`HorizonLidTime`); flying items from
//! the synced list and the time it was sent (`HorizonSent`). Items handed to it merge at once
//! (Create lets each slide to the middle first); a held stack's `beltPosition` is kept in
//! `HorizonHeldPos` (launching waits until it is near the middle). A pulling belt funnel on top
//! facing back takes what it would throw (`tryExportingToBeltFunnel`); a funnel facing up at the
//! target takes the items that land. Not ported: the elytra boost and its advancement, observer pulses.

use mod_api::{
    BlockEntitySubmitEvent, BlockEntityTickEvent, ClientHost, Compound, Host, ItemStack, LevelRef,
    ServerHost, SoundSource, Tag,
};

use super::launcher::{horizontal_angle, Launcher};
use crate::features::KineticBlock;
use crate::kinetics::geometry::{Axis, Dir};
use crate::kinetics::kinds::{both, Desc};
use crate::kinetics::world::{self as kw, bool_tag, f32_tag, get_f32, get_i32};
use crate::processing::{depot, items};

pub const PATH: &str = "weighted_ejector";
pub const ID: &str = "create:weighted_ejector";

pub const HORIZONTAL: &str = "HorizontalDistance";
pub const VERTICAL: &str = "VerticalDistance";
pub const POWERED: &str = "Powered";
pub const STATE: &str = "State";
pub const LID: &str = "Lid";
pub const LAUNCHED: &str = "LaunchedItems";
pub const EARLY: &str = "EarlyTarget";
pub const EARLY_POS: &str = "EarlyTargetPos";
pub const EARLY_TIME: &str = "EarlyTargetTime";
/// Port: the game time the state last changed (the client draws the lid from it).
pub const LID_TIME: &str = "HorizonLidTime";
/// Port: the game time `LaunchedItems` was last sent.
const SENT: &str = "HorizonSent";
/// Port: `launch`, set by `activate`, acted on next tick (`activateDeferred`).
const LAUNCH: &str = "HorizonLaunch";
/// Port: `scanCooldown`.
const SCAN: &str = "HorizonScan";
/// Port: the held stack's `beltPosition`.
const HELD_POS: &str = "HorizonHeldPos";
/// Port: the `beltPosition` of each incoming stack (`DepotBehaviour.incoming`), kept in slots 1..
/// in this order so they drop with the block.
const INCOMING_POS: &str = "HorizonIncoming";
/// Port: the launched item that is `trackedItem`.
const TRACKED: &str = "HorizonTracked";

/// `maxEjectorDistance` (server config default).
pub const MAX_DISTANCE: i32 = 32;
/// `ejectorScanInterval`.
const SCAN_INTERVAL: i32 = 120;

/// What clients get besides speed and stress.
pub const SYNC: &[&str] = &[
    HORIZONTAL, VERTICAL, POWERED, STATE, LID, LAUNCHED, EARLY, EARLY_POS, EARLY_TIME, LID_TIME, SENT,
    items::DISPLAY, kw::SCROLL_VALUE,
];

pub static BLOCK: KineticBlock = KineticBlock {
    path: PATH,
    describe,
    ticks: true,
    tick: Some(tick),
    sync: SYNC,
    draw: Some(draw),
};

/// `EjectorBlock.getRotationAxis`: the facing turned clockwise, shafts at both ends;
/// `setImpact(2.0)`.
fn describe(prop: &dyn Fn(&str) -> Option<String>) -> Option<Desc> {
    let facing = prop("facing").and_then(|f| Dir::parse(&f)).unwrap_or(Dir::North);
    let axis = if facing.axis() == Axis::Z { Axis::X } else { Axis::Z };
    Some(Desc { impact: 2.0, ..Desc::new(axis, both(axis)) })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Charged,
    Launching,
    Retracting,
}

impl State {
    fn name(self) -> &'static str {
        match self {
            State::Charged => "CHARGED",
            State::Launching => "LAUNCHING",
            State::Retracting => "RETRACTING",
        }
    }

    /// A new block entity starts retracting with its lid up (Create's field defaults).
    pub fn of(nbt: &Compound) -> State {
        match nbt.get(&STATE.into()) {
            Some(Tag::String(s)) => match s.to_string_lossy().as_ref() {
                "CHARGED" => State::Charged,
                "LAUNCHING" => State::Launching,
                _ => State::Retracting,
            },
            _ => State::Retracting,
        }
    }
}

/// `LerpedFloat` with an `EXP` chaser, as `Lid` saves it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Lid {
    speed: f32,
    target: f32,
    value: f32,
    prev: f32,
}

impl Lid {
    fn read(nbt: &Compound) -> Lid {
        match nbt.get(&LID.into()) {
            Some(Tag::Compound(c)) => {
                let value = get_f32(c, "Value");
                Lid { speed: get_f32(c, "Speed"), target: get_f32(c, "Target"), value, prev: value }
            }
            // `startWithValue(1)`.
            _ => Lid { speed: 0.0, target: 1.0, value: 1.0, prev: 1.0 },
        }
    }

    fn write(&self, nbt: &mut Compound) {
        let mut c = Compound::new();
        c.insert("Speed".into(), f32_tag(self.speed));
        c.insert("Target".into(), f32_tag(self.target));
        c.insert("Value".into(), f32_tag(self.value));
        nbt.insert(LID.into(), Tag::Compound(c));
    }

    fn set(&mut self, v: f32) {
        self.prev = self.value;
        self.value = v;
    }

    fn chase(&mut self, target: f32, speed: f32) {
        self.target = target;
        self.speed = speed;
    }

    fn tick_chaser(&mut self) {
        self.prev = self.value;
        if (self.value - self.target).abs() < 1.0e-5 {
            self.value = self.target;
            return;
        }
        self.value += (self.target - self.value) * self.speed;
    }

    fn settled(&self) -> bool {
        (self.prev - self.value).abs() < 1.0e-5
    }
}

pub fn launcher_of(nbt: &Compound) -> Launcher {
    let h = if nbt.contains_key(&HORIZONTAL.into()) { get_i32(nbt, HORIZONTAL) } else { 1 };
    Launcher::new(h, get_i32(nbt, VERTICAL)).clamped(MAX_DISTANCE)
}

fn facing_of(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Dir {
    level.block_property(host, pos, "facing").and_then(|f| Dir::parse(&f)).unwrap_or(Dir::North)
}

/// `getWindUpSpeed`.
fn wind_up(speed: f32, l: &Launcher) -> f32 {
    let (h, v) = (l.horizontal, l.vertical);
    let distance = if h == 0 && v == 0 { 1.0 } else { ((h * h + v * v) as f32).sqrt() };
    speed.abs() / 256.0 / distance
}

/// A launched item: its stack, ticks out, whether it is the one traced.
struct Flying {
    stack: ItemStack,
    location: i32,
    tracked: bool,
}

fn read_launched(host: &dyn Host, nbt: &Compound) -> Vec<Flying> {
    let Some(Tag::List(list)) = nbt.get(&LAUNCHED.into()) else {
        return Vec::new();
    };
    list.iter()
        .filter_map(|t| {
            let Tag::Compound(c) = t else { return None };
            let Some(Tag::Compound(item)) = c.get(&"Item".into()) else { return None };
            Some(Flying {
                stack: ItemStack::from_nbt(host, item)?,
                location: get_i32(c, "Location"),
                tracked: get_i32(c, TRACKED) != 0,
            })
        })
        .collect()
}

fn write_launched(host: &dyn Host, nbt: &mut Compound, list: &[Flying]) {
    let tags = list
        .iter()
        .map(|f| {
            let mut c = Compound::new();
            c.insert("Item".into(), Tag::Compound(f.stack.to_nbt(host).unwrap_or_default()));
            c.insert("Location".into(), Tag::Int(f.location));
            if f.tracked {
                c.insert(TRACKED.into(), Tag::Byte(1));
            }
            Tag::Compound(c)
        })
        .collect();
    nbt.insert(LAUNCHED.into(), Tag::List(tags));
}

fn early_target(nbt: &Compound) -> Option<([f64; 3], [i32; 3], f32)> {
    let Some(Tag::List(v)) = nbt.get(&EARLY.into()) else { return None };
    let d: Vec<f64> = v
        .iter()
        .filter_map(|t| match t {
            Tag::Double(b) => Some(f64::from_bits(*b)),
            _ => None,
        })
        .collect();
    let p = match nbt.get(&EARLY_POS.into()) {
        Some(Tag::IntArray(a)) if a.len() == 3 => [a[0], a[1], a[2]],
        _ => return None,
    };
    (d.len() == 3).then(|| ([d[0], d[1], d[2]], p, get_f32(nbt, EARLY_TIME)))
}

fn set_early_target(nbt: &mut Compound, early: Option<([f64; 3], [i32; 3], f32)>) {
    match early {
        Some((v, p, t)) => {
            nbt.insert(EARLY.into(), Tag::List(v.iter().map(|x| Tag::Double(x.to_bits())).collect()));
            nbt.insert(EARLY_POS.into(), Tag::IntArray(p.to_vec()));
            nbt.insert(EARLY_TIME.into(), f32_tag(t));
        }
        None => {
            for k in [EARLY, EARLY_POS, EARLY_TIME] {
                nbt.remove(&k.into());
            }
        }
    }
}

fn center(pos: [i32; 3]) -> [f64; 3] {
    pos.map(|v| f64::from(v) + 0.5)
}

fn play(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], sound: &str, volume: f32, pitch: f32) {
    let _ = level.play_sound(host, sound, center(pos), SoundSource::Blocks, volume, pitch);
}

fn id_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<String> {
    level.block(host, pos).map(|b| b.id(host))
}

// --- Taking items (`DepotBehaviour` with merging, `canAcceptItems` while charged). ---

/// `DepotBehaviour.insert` (merging, `maxStackSize`) on an ejector's slots: what is left.
/// `pos_on_arrival` is the new held stack's `beltPosition`.
fn take_into(
    host: &dyn Host,
    nbt: &mut Compound,
    slots: &mut [Option<ItemStack>],
    stack: ItemStack,
    pos_on_arrival: f32,
    simulate: bool,
) -> Option<ItemStack> {
    if State::of(nbt) != State::Charged || slots.len() < depot::SLOTS {
        return Some(stack);
    }
    let present: u32 = slots.iter().flatten().map(|s| s.count()).sum();
    let max = get_i32(nbt, kw::SCROLL_VALUE);
    let held_max = slots[depot::HELD]
        .as_ref()
        .map_or(64, |s| host.max_stack_size(s.item()).unwrap_or(64));
    let limit = (if max == 0 { 64 } else { max as u32 }).min(held_max);
    let room = limit.saturating_sub(present);
    if room == 0 {
        return Some(stack);
    }
    if let Some(held) = &slots[depot::HELD]
        && !held.is_stackable_with(&stack)
    {
        return Some(stack);
    }
    let went = room.min(stack.count());
    if !simulate {
        match &mut slots[depot::HELD] {
            Some(_) => {
                // `incoming.add`: it slides in on its own and joins the held stack in the middle.
                let Some(free) = (1..slots.len()).find(|&i| slots[i].is_none()) else {
                    return Some(stack);
                };
                let mut s = stack.clone();
                let _ = s.set_count(went);
                slots[free] = Some(s);
                let mut at = incoming_positions(nbt);
                at.resize(free - 1, 0.5);
                at.push(pos_on_arrival);
                set_incoming_positions(nbt, &at);
            }
            slot @ None => {
                let mut s = stack.clone();
                let _ = s.set_count(went);
                *slot = Some(s);
                nbt.insert(HELD_POS.into(), f32_tag(pos_on_arrival));
            }
        }
    }
    stack.shrink(went)
}

/// The incoming stacks' positions, for slots 1.. in order.
fn incoming_positions(nbt: &Compound) -> Vec<f32> {
    match nbt.get(&INCOMING_POS.into()) {
        Some(Tag::List(l)) => l.iter().map(|t| if let Tag::Float(f) = t { f32::from_bits(*f) } else { 0.5 }).collect(),
        _ => Vec::new(),
    }
}

fn set_incoming_positions(nbt: &mut Compound, at: &[f32]) {
    if at.is_empty() {
        nbt.remove(&INCOMING_POS.into());
    } else {
        nbt.insert(INCOMING_POS.into(), Tag::List(at.iter().map(|f| f32_tag(*f)).collect()));
    }
}

/// `DirectBeltInputBehaviour.handleInsertion` into the ejector at `pos` from outside its tick
/// (a belt's end, another ejector's item landing): what is left. `side` is the way it moves.
pub fn insert(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    stack: ItemStack,
    side: Dir,
    simulate: bool,
) -> Option<ItemStack> {
    let arrival = if side.axis() == Axis::Y { 0.5 } else { 0.0 };
    insert_at(host, level, pos, stack, side, arrival, simulate)
}

/// [`insert`] with the held position it arrives at (`beltPosition`).
fn insert_at(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    stack: ItemStack,
    side: Dir,
    arrival: f32,
    simulate: bool,
) -> Option<ItemStack> {
    let Some(entity) = host.block_entity(level, pos) else {
        return Some(stack);
    };
    let Some(mut data) = entity.data(&*host) else {
        return Some(stack);
    };
    let Some(mut slots) = depot::read_slots(&*host, level, pos, depot::SLOTS) else {
        return Some(stack);
    };
    let was_empty = slots.iter().all(Option::is_none);
    let rest = take_into(&*host, &mut data, &mut slots, stack.clone(), arrival, simulate);
    if !simulate && rest.as_ref().map(|r| r.count()) != Some(stack.count()) {
        let mut write = Compound::new();
        for key in [HELD_POS, INCOMING_POS] {
            if let Some(v) = data.get(&key.into()) {
                write.insert(key.into(), v.clone());
            }
        }
        let _ = entity.merge_data(host, write);
        depot::write_slots(host, level, pos, &slots);
        crate::features::shared().kinetics.sync(level.dimension_id(), pos);
        if was_empty {
            let sound = if side.axis() == Axis::Y { crate::fx::sounds::DEPOT_PLOP } else { crate::fx::sounds::DEPOT_SLIDE };
            crate::fx::play_at_block(host, level, sound, pos, 1.0, 1.0);
        }
    }
    rest
}

/// Whether the ejector at `pos` takes items now (charged).
pub fn accepts(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    host.block_entity(level, pos)
        .and_then(|e| e.data(host))
        .is_some_and(|d| State::of(&d) == State::Charged)
}

/// `DirectBeltInputBehaviour.handleInsertion(stack, UP)` at a target: a depot, an ejector or a
/// belt. None when the block takes nothing handed to it.
fn target_insert(
    host: &mut dyn ServerHost,
    level: LevelRef,
    target: [i32; 3],
    stack: ItemStack,
    simulate: bool,
) -> Option<Option<ItemStack>> {
    match id_at(&*host, level, target).as_deref()? {
        "create:depot" => {
            let mut slots = depot::read_slots(&*host, level, target, depot::SLOTS)?;
            // `isOccupied`: a plain depot doesn't merge.
            if slots.iter().any(|s| s.is_some()) {
                return Some(Some(stack));
            }
            if !simulate {
                slots[depot::HELD] = Some(stack);
                depot::write_slots(host, level, target, &slots);
                crate::features::shared().kinetics.sync(level.dimension_id(), target);
                crate::fx::play_at_block(host, level, crate::fx::sounds::DEPOT_PLOP, target, 1.0, 1.0);
            }
            Some(None)
        }
        ID => Some(insert(host, level, target, stack, Dir::Down, simulate)),
        "create:belt" => Some(crate::logistics::belt::insert_from_side(
            host, level, target, Dir::Down, stack, 0.0, simulate,
        )),
        _ => crate::logistics::funnel::direct_input(host, level, target, stack, simulate),
    }
}

// --- The server tick. ---

struct Tick<'a> {
    host: &'a mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    facing: Dir,
    nbt: &'a mut Compound,
    slots: &'a mut Vec<Option<ItemStack>>,
    launcher: Launcher,
    time: i64,
    /// What clients draw changed: send it.
    send: bool,
}

impl Tick<'_> {
    fn early(&self) -> Option<([f64; 3], [i32; 3], f32)> {
        early_target(self.nbt)
    }

    /// `getTargetOpenInv`'s position.
    fn target_pos(&self) -> [i32; 3] {
        if let Some((_, p, _)) = self.early() {
            return p;
        }
        let n = self.facing.normal();
        let h = self.launcher.horizontal.max(1);
        [self.pos[0] + n[0] * h, self.pos[1] + self.launcher.vertical, self.pos[2] + n[2] * h]
    }

    fn location(&self, t: f32) -> [f64; 3] {
        self.launcher.global_pos(f64::from(t), self.facing.opposite(), self.pos)
    }

    fn motion(&self, t: f32) -> [f64; 3] {
        self.launcher.global_velocity(f64::from(t), self.facing.opposite()).map(|v| v * 0.5)
    }

    fn entities_on_top(&self) -> Vec<mod_api::EntityRef> {
        let (x, y, z) = (f64::from(self.pos[0]), f64::from(self.pos[1]), f64::from(self.pos[2]));
        // `new AABB(worldPosition).inflate(-1/16, 0, -1/16)`.
        self.level
            .entities_in(&*self.host, [x + 0.0625, y, z + 0.0625], [x + 0.9375, y + 1.0, z + 0.9375])
            .unwrap_or_default()
    }

    fn is_player(&self, e: mod_api::EntityRef) -> bool {
        e.kind(&*self.host).map(|k| k.id(&*self.host)).as_deref() == Some("minecraft:player")
    }

    /// `activate`: launch next tick; things on top get nudged up.
    fn activate(&mut self) {
        self.nbt.insert(LAUNCH.into(), Tag::Byte(1));
        for e in self.entities_on_top() {
            if self.host.item_entity(e).is_some() || self.is_player(e) {
                continue;
            }
            if let Some(p) = e.position(&*self.host) {
                let _ = e.teleport_to(self.host, [p[0], p[1] + 0.125, p[2]], None);
            }
        }
        self.send = true;
    }

    /// `activateDeferred`.
    fn activate_deferred(&mut self) {
        if State::of(self.nbt) != State::Charged {
            return;
        }
        let entities = self.entities_on_top();
        self.launch_items();
        let motion = self.launcher.motion(self.facing);
        let top = [f64::from(self.pos[0]) + 0.5, f64::from(self.pos[1] + 1), f64::from(self.pos[2]) + 0.5];
        for e in entities {
            if self.host.item_entity(e).is_some() {
                continue;
            }
            let kind = e.kind(&*self.host).map(|k| k.id(&*self.host)).unwrap_or_default();
            if kind == "create:package" || kind.ends_with("lightning_bolt") || kind == "minecraft:marker" {
                continue;
            }
            let _ = e.teleport_to(self.host, top, None);
            if kind == "minecraft:player" {
                if let Some(player) = e.uuid(self.host).and_then(|u| self.host.player(u)) {
                    let _ = player.set_velocity(self.host, motion);
                }
            } else {
                let _ = e.set_velocity(self.host, motion);
            }
        }
        let mut lid = Lid::read(self.nbt);
        lid.chase(1.0, 0.8);
        lid.write(self.nbt);
        self.set_state(State::Launching);
        play(self.host, self.level, self.pos, "minecraft:block.wooden_trapdoor.close", 0.35, 1.0);
        play(self.host, self.level, self.pos, "minecraft:block.chest.open", 0.1, 1.4);
    }

    fn set_state(&mut self, s: State) {
        if State::of(self.nbt) != s {
            self.nbt.insert(STATE.into(), Tag::String(s.name().into()));
            self.nbt.insert(LID_TIME.into(), Tag::Long(self.time));
            self.send = true;
        }
    }

    /// `AbstractFunnelBlock.getFunnelFacing(above) == getFacing().getOpposite()`: a funnel on top
    /// facing back, which the ejector exports into instead of throwing.
    fn funnel_on_top(&self) -> bool {
        let above = [self.pos[0], self.pos[1] + 1, self.pos[2]];
        id_at(&*self.host, self.level, above).is_some_and(|id| id.ends_with("funnel"))
            && self
                .level
                .block_property(&*self.host, above, "facing")
                .and_then(|f| Dir::parse(&f))
                == Some(self.facing.opposite())
    }

    /// `launchItems` with a funnel on top: the held stack goes into a pulling belt funnel there
    /// (`tryExportingToBeltFunnel`), what doesn't fit stays.
    fn export_to_funnel(&mut self) {
        let Some(held) = self.slots.first().cloned().flatten() else {
            return;
        };
        let side = self.facing.opposite();
        match crate::logistics::funnel::export_to_belt_funnel(self.host, self.level, self.pos, held.clone(), side, false) {
            Some(None) => {
                self.slots[depot::HELD] = None;
                self.nbt.remove(&HELD_POS.into());
            }
            Some(Some(rest)) if rest.count() != held.count() => self.slots[depot::HELD] = Some(rest),
            _ => return,
        }
        self.refresh_display();
    }

    /// `launchItems` (no funnel on top).
    fn launch_items(&mut self) {
        if self.funnel_on_top() {
            self.export_to_funnel();
            return;
        }
        let mut flying = read_launched(&*self.host, self.nbt);
        // `addToLaunchedItems(heldItemStack)`: the incoming stacks stay.
        let taken: Vec<ItemStack> = self.slots.first_mut().and_then(Option::take).into_iter().collect();
        for stack in taken {
            // `addToLaunchedItems`.
            let mut tracked = false;
            if !flying.iter().any(|f| f.tracked) && get_i32(self.nbt, SCAN) == 0 {
                self.nbt.insert(SCAN.into(), Tag::Int(SCAN_INTERVAL));
                tracked = true;
            }
            flying.push(Flying { stack, location: 0, tracked });
        }
        self.nbt.remove(&HELD_POS.into());
        write_launched(&*self.host, self.nbt, &flying);
        self.refresh_display();
    }

    fn refresh_display(&mut self) {
        self.nbt.insert(items::DISPLAY.into(), items::display(&*self.host, self.slots));
        self.send = true;
    }

    /// `scanTrajectoryForObstacles`: true when the traced item hits something.
    fn scan(&mut self, time: i32) -> bool {
        if time <= 2 {
            return false;
        }
        let source = self.location(time as f32);
        let target = self.location((time + 1) as f32);
        let hit = self.level.clip(
            &*self.host,
            source,
            target,
            mod_api::ClipBlock::Collider,
            mod_api::ClipFluid::None,
        );
        let mut miss = hit.is_none_or(|h| h.miss);
        if let Some(h) = hit
            && !miss
        {
            let funnel = id_at(&*self.host, self.level, h.block).is_some_and(|id| id.ends_with("funnel"));
            if funnel && self.level.block_property(&*self.host, h.block, "extracting").as_deref() == Some("true") {
                miss = true;
            }
        }
        if miss {
            if let Some((_, _, t)) = self.early()
                && t < (time + 1) as f32
            {
                set_early_target(self.nbt, None);
                self.send = true;
            }
            return false;
        }
        let h = hit.unwrap();
        let n = face_normal(h.face);
        let v = [
            h.location[0] + f64::from(n[0]) * 0.25,
            h.location[1] + f64::from(n[1]) * 0.25,
            h.location[2] + f64::from(n[2]) * 0.25,
        ];
        let d = |a: [f64; 3], b: [f64; 3]| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
        let t = (f64::from(time) + d(source, h.location) / d(source, target)) as f32;
        set_early_target(self.nbt, Some((v, h.block, t)));
        self.send = true;
        true
    }

    /// `placeItemAtTarget`.
    fn place_at_target(&mut self, max_time: f32, stack: ItemStack) {
        let target = self.target_pos();
        let rest = match target_insert(self.host, self.level, target, stack.clone(), false) {
            Some(rest) => rest,
            None => Some(stack),
        };
        let Some(rest) = rest else { return };
        let at = self.early().map(|e| e.0).unwrap_or_else(|| self.location(max_time));
        let motion = self.motion(max_time);
        let _ = self.level.spawn_item_with_motion(self.host, at[0], at[1], at[2], rest, motion, 10);
    }

    fn tick_flying(&mut self) {
        let mut flying = read_launched(&*self.host, self.nbt);
        if flying.is_empty() {
            return;
        }
        let total = (self.launcher.total_flying_ticks() as f32).max(3.0);
        let mut kept = Vec::with_capacity(flying.len());
        for mut f in flying.drain(..) {
            let hit = f.tracked && self.scan(f.location);
            let max_time = match self.early() {
                Some((_, _, t)) => t.min(total),
                None => total,
            };
            if hit || f.location > max_time as i32 {
                self.place_at_target(max_time, f.stack);
                self.send = true;
                continue;
            }
            f.location += 1;
            kept.push(f);
        }
        // Create keeps the list, empty or not.
        write_launched(&*self.host, self.nbt, &kept);
    }

    /// `ejectIfTriggered`.
    fn eject_if_triggered(&mut self) {
        if kw::get_bool(self.nbt, POWERED) {
            return;
        }
        let present: u32 = self.slots.iter().flatten().map(|s| s.count()).sum();
        if present == 0 || (present as i32) < get_i32(self.nbt, kw::SCROLL_VALUE) {
            return;
        }
        let held = self.slots.first().cloned().flatten();
        if held.is_some() && get_f32(self.nbt, HELD_POS) < 0.49 {
            return;
        }
        if let Some(held) = &held
            && self.funnel_on_top()
        {
            let side = self.facing.opposite();
            match crate::logistics::funnel::export_to_belt_funnel(self.host, self.level, self.pos, held.clone(), side, true) {
                Some(None) => {}
                _ => return,
            }
        }
        if let Some(held) = held {
            let target = self.target_pos();
            if let Some(Some(rest)) = target_insert(self.host, self.level, target, held.clone(), true)
                && rest.count() == held.count()
            {
                return;
            }
        }
        self.activate();
    }

    /// `DepotBehaviour.tick` over `incoming`: each slides to the middle, then becomes the held
    /// stack, joins it, or drops when it can't.
    fn tick_incoming(&mut self) {
        let mut at = incoming_positions(self.nbt);
        if at.is_empty() && self.slots.iter().skip(1).all(Option::is_none) {
            return;
        }
        at.resize(self.slots.len().saturating_sub(1), 0.5);
        let mut changed = false;
        for i in 1..self.slots.len() {
            let Some(stack) = self.slots[i].clone() else { continue };
            let p = at[i - 1];
            let diff = 0.5 - p;
            if diff > 1.0 / 512.0 {
                at[i - 1] = p + diff / 4.0;
            }
            if diff >= 0.0625 {
                continue;
            }
            self.slots[i] = None;
            changed = true;
            match &mut self.slots[depot::HELD] {
                slot @ None => {
                    *slot = Some(stack);
                    self.nbt.insert(HELD_POS.into(), f32_tag(at[i - 1]));
                }
                Some(held) if held.is_stackable_with(&stack)
                    && held.count() + stack.count() <= self.host.max_stack_size(held.item()).unwrap_or(64) =>
                {
                    let _ = held.grow(stack.count());
                }
                Some(_) => {
                    let c = center(self.pos);
                    let _ = self.level.spawn_item_with_motion(self.host, c[0], c[1] + 0.5, c[2], stack, [0.0, 0.0, 0.0], 10);
                }
            }
        }
        // Keep the remaining stacks in order, from slot 1.
        let mut rest: Vec<(ItemStack, f32)> = Vec::new();
        for i in 1..self.slots.len() {
            if let Some(s) = self.slots[i].take() {
                rest.push((s, at[i - 1]));
            }
        }
        let positions: Vec<f32> = rest.iter().map(|(_, p)| *p).collect();
        for (i, (s, _)) in rest.into_iter().enumerate() {
            self.slots[i + 1] = Some(s);
        }
        set_incoming_positions(self.nbt, &positions);
        if changed {
            self.refresh_display();
        }
    }

    /// Items landing on the lid (`SharedDepotBlockMethods.onLanded`), and the held stack
    /// sliding to the middle (`DepotBehaviour.tick`).
    fn catch_items(&mut self) {
        if let Some(Tag::Float(_)) = self.nbt.get(&HELD_POS.into()) {
            let p = get_f32(self.nbt, HELD_POS);
            let diff = 0.5 - p;
            if diff > 1.0 / 512.0 {
                self.nbt.insert(HELD_POS.into(), f32_tag(p + diff / 4.0));
            }
        } else if self.slots.first().is_some_and(|s| s.is_some()) {
            // Put in by a hopper or funnel (`DepotItemHandler`: a new `TransportedItemStack`).
            self.nbt.insert(HELD_POS.into(), f32_tag(0.0));
        }
        self.tick_incoming();
        if State::of(self.nbt) != State::Charged {
            return;
        }
        for e in self.entities_on_top() {
            let Some(item) = self.host.item_entity(e) else { continue };
            if e.on_ground(&*self.host) != Some(true) {
                continue;
            }
            let Some(at) = e.position(&*self.host) else { continue };
            if at.map(|v| v.floor() as i32) != self.pos {
                continue;
            }
            let Some(stack) = item.stack(&*self.host) else { continue };
            let before = stack.count();
            let rest = take_into(&*self.host, self.nbt, self.slots, stack, 0.5, false);
            match rest {
                None => {
                    let _ = e.discard(self.host);
                }
                Some(r) if r.count() != before => {
                    let _ = item.set_stack(self.host, r);
                }
                _ => continue,
            }
            self.refresh_display();
        }
    }

    /// `EjectorBlock.updateEntityAfterFallOn` for what stands on it (no landing hook: looked
    /// for every tick).
    fn standing(&mut self) {
        if State::of(self.nbt) == State::Retracting
            || kw::get_bool(self.nbt, POWERED)
            || self.launcher.horizontal == 0
            || self.nbt.contains_key(&LAUNCH.into())
        {
            return;
        }
        let c = [f64::from(self.pos[0]) + 0.5, f64::from(self.pos[1]) + 0.9375, f64::from(self.pos[2]) + 0.5];
        for e in self.entities_on_top() {
            if self.host.item_entity(e).is_some() || e.on_ground(&*self.host) != Some(true) {
                continue;
            }
            let Some(p) = e.position(&*self.host) else { continue };
            if p.map(|v| v.floor() as i32) != self.pos {
                continue;
            }
            let diff = ((c[0] - p[0]).powi(2) + (c[1] - p[1]).powi(2) + (c[2] - p[2]).powi(2)).sqrt();
            if diff > 0.25 {
                // Drawn half way to the middle first (sideways only: it stays on the lid).
                let mid = [(c[0] + p[0]) / 2.0, p[1], (c[2] + p[2]) / 2.0];
                let _ = e.teleport_to(self.host, mid, None);
                continue;
            }
            self.activate();
            return;
        }
    }

    fn run(&mut self, speed: f32) {
        let prev = State::of(self.nbt);
        let scan = get_i32(self.nbt, SCAN);
        if scan > 0 {
            self.nbt.insert(SCAN.into(), Tag::Int(scan - 1));
        }
        if self.nbt.remove(&LAUNCH.into()).is_some() {
            self.activate_deferred();
        }
        self.tick_flying();
        self.catch_items();
        self.standing();

        let mut lid = Lid::read(self.nbt);
        let mut state = State::of(self.nbt);
        if state == State::Launching {
            lid.chase(1.0, 0.8);
            lid.tick_chaser();
            if lid.value > 0.9375 {
                state = State::Retracting;
                lid.set(1.0);
            }
        }
        if state == State::Charged {
            lid.set(0.0);
            lid.speed = 0.0;
            lid.write(self.nbt);
            self.eject_if_triggered();
            lid = Lid::read(self.nbt);
        }
        if state == State::Retracting {
            if lid.target == 1.0 && !lid.settled() {
                lid.tick_chaser();
            } else {
                lid.target = 0.0;
                lid.speed = 0.0;
                if lid.value == 0.0 {
                    state = State::Charged;
                    lid.set(0.0);
                    self.send = true;
                }
                let up = wind_up(speed, &self.launcher);
                lid.set((lid.value - up).clamp(0.0, 1.0));
                if up > 0.0 {
                    let rate = (1.0 / (up * 5.0)) as i64 + 1;
                    if self.time % rate == 0 {
                        let pitch = 1.5 - lid.value;
                        play(self.host, self.level, self.pos, "minecraft:block.wooden_button.click_off", 0.125, pitch);
                    }
                }
            }
        }
        lid.write(self.nbt);
        // The lid's previous value isn't saved; a settled lid reads as settled again.
        if state != prev {
            self.set_state(state);
        }
    }
}

fn face_normal(face: mod_api::BlockFace) -> [i32; 3] {
    match face {
        mod_api::BlockFace::Down => [0, -1, 0],
        mod_api::BlockFace::Up => [0, 1, 0],
        mod_api::BlockFace::North => [0, 0, -1],
        mod_api::BlockFace::South => [0, 0, 1],
        mod_api::BlockFace::West => [-1, 0, 0],
        _ => [1, 0, 0],
    }
}

/// The kinetic block entity's tick for an ejector.
pub fn tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
    let Some(level) = host.level(host.dimension()) else { return };
    let pos = event.pos;
    let time = level.game_time(&*host).unwrap_or(0);
    let facing = facing_of(&*host, level, pos);
    let speed = get_f32(&event.entity.nbt, kw::SPEED);
    let before = event.entity.nbt.clone();
    let slots_before = event.entity.items.clone();
    // `updateSignal` (`neighborChanged`, `initialize`).
    let powered = level.has_neighbor_signal(&*host, pos);
    let launcher = launcher_of(&event.entity.nbt);
    let entity = &mut *event.entity;
    if !entity.nbt.contains_key(&LAUNCHED.into()) {
        entity.nbt.insert(LAUNCHED.into(), Tag::List(Vec::new()));
    }
    if entity.items.len() < depot::SLOTS {
        entity.items.resize(depot::SLOTS, None);
    }
    let mut t = Tick {
        host,
        level,
        pos,
        facing,
        nbt: &mut entity.nbt,
        slots: &mut entity.items,
        launcher,
        time,
        send: false,
    };
    if kw::get_bool(t.nbt, POWERED) != powered {
        t.nbt.insert(POWERED.into(), bool_tag(powered));
        t.send = true;
    }
    if !t.nbt.contains_key(&STATE.into()) {
        t.nbt.insert(STATE.into(), Tag::String(State::Retracting.name().into()));
        t.nbt.insert(LID_TIME.into(), Tag::Long(time));
    }
    if apply_pending(&mut t) {
        t.send = true;
    }
    t.run(speed);
    // Hoppers and funnels change the slots outside the tick: what clients draw follows.
    let display = items::display(&*t.host, t.slots);
    if t.nbt.get(&items::DISPLAY.into()) != Some(&display) {
        t.nbt.insert(items::DISPLAY.into(), display);
        t.send = true;
    }
    let send = t.send;
    if send {
        t.nbt.insert(SENT.into(), Tag::Long(time));
        crate::features::shared().kinetics.sync(level.dimension_id(), pos);
    }
    if event.entity.nbt == before && event.entity.items == slots_before {
        *event.reply = mod_api::BlockEntityTickReply::Unchanged;
    }
}

// --- Targets chosen with the item (`EjectorTargetHandler`, `EjectorPlacementPacket`). ---

/// Placements waiting for their block entity: (dimension, position, h, v).
static PENDING: std::sync::Mutex<Vec<(String, [i32; 3], i32, i32)>> = std::sync::Mutex::new(Vec::new());

/// `EjectorPlacementPacket.handle`'s block entity half (`setTarget`), from the ejector's own tick.
fn apply_pending(t: &mut Tick<'_>) -> bool {
    let dim = t.level.dimension_id().to_owned();
    let mut pending = PENDING.lock().unwrap();
    let Some(i) = pending.iter().position(|(d, p, _, _)| *d == dim && *p == t.pos) else {
        return false;
    };
    let (_, _, h, v) = pending.remove(i);
    t.nbt.insert(HORIZONTAL.into(), Tag::Int(h.max(1)));
    t.nbt.insert(VERTICAL.into(), Tag::Int(v));
    t.launcher = launcher_of(t.nbt);
    true
}

/// `EjectorTargetHandler.getValidTargetDirection`: the way from `pos` to `selection`, when it
/// is straight along x or z and within reach.
pub fn target_direction(pos: [i32; 3], selection: [i32; 3]) -> Option<Dir> {
    if pos[0] == selection[0] && pos[2] == selection[2] {
        return None;
    }
    let (dx, dz) = (selection[0] - pos[0], selection[2] - pos[2]);
    if dx.abs() > MAX_DISTANCE || dz.abs() > MAX_DISTANCE {
        return None;
    }
    match (dx, dz) {
        (0, z) => Some(if z < 0 { Dir::North } else { Dir::South }),
        (x, 0) => Some(if x < 0 { Dir::West } else { Dir::East }),
        _ => None,
    }
}

/// An ejector placed at `pos` with a target chosen: face it and queue its distances.
pub fn place_with_target(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], selection: [i32; 3]) -> bool {
    let Some(d) = target_direction(pos, selection) else { return false };
    let h = (pos[0] - selection[0] + pos[2] - selection[2]).abs();
    let v = selection[1] - pos[1];
    PENDING.lock().unwrap().push((level.dimension_id().to_owned(), pos, h, v));
    if facing_of(&*host, level, pos) != d {
        crate::features::shared().kinetics.set_property_later(level.dimension_id(), pos, "facing", d.name());
        crate::features::shared().kinetics.changed(level.dimension_id(), pos);
    }
    true
}

/// `getTargetPosition` from synced data.
pub fn target_of(host: &dyn Host, level: LevelRef, pos: [i32; 3], nbt: &Compound) -> [i32; 3] {
    let l = launcher_of(nbt);
    let n = facing_of(host, level, pos).normal();
    [pos[0] + n[0] * l.horizontal, pos[1] + l.vertical, pos[2] + n[2] * l.horizontal]
}

// --- Drawing (`EjectorRenderer`). ---

/// Whether the ejector's drawing moves (lid not down, items in flight): nothing kept then.
pub fn animating(nbt: &Compound) -> bool {
    State::of(nbt) != State::Charged || matches!(nbt.get(&LAUNCHED.into()), Some(Tag::List(l)) if !l.is_empty())
}

/// The lid's value now, from the synced state: launching chases up in two ticks, retracting
/// winds down linearly.
fn lid_now(nbt: &Compound, now: f64) -> f32 {
    let since = (now - get_i64(nbt, LID_TIME) as f64).max(0.0) as f32;
    match State::of(nbt) {
        State::Charged => 0.0,
        State::Launching => (1.0 - 0.2f32.powf(since + 1.0)).min(1.0),
        State::Retracting => {
            let l = launcher_of(nbt);
            let up = wind_up(get_f32(nbt, kw::SPEED), &l);
            // One tick held up, then down by `up` a tick.
            (1.0 - up * (since - 1.0).max(0.0)).clamp(0.0, 1.0)
        }
    }
}

fn get_i64(nbt: &Compound, key: &str) -> i64 {
    match nbt.get(&key.into()) {
        Some(Tag::Long(v)) => *v,
        Some(Tag::Int(v)) => i64::from(*v),
        _ => 0,
    }
}

/// `EjectorRenderer.applyLidAngle`.
fn lid_pose(draw: &mut dyn mod_api::BlockEntityDrawContext, facing: Dir, angle: f32) {
    let c = [0.5f32; 3];
    draw.rotate_about([0.0, 1.0, 0.0], 180.0 + horizontal_angle(facing), c);
    // Pivot `voxelSpace(0, 11.25, 0.75)`.
    draw.rotate_about([1.0, 0.0, 0.0], -angle, [0.0, 11.25 / 16.0, 0.75 / 16.0]);
}

pub fn draw(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    let nbt = &event.entity.nbt;
    let Some(level) = host.level(host.dimension()) else { return };
    let pos = event.pos;
    let facing = facing_of(host, level, pos);
    let draw = &mut *event.draw;
    let now = draw.game_time() as f64 + f64::from(draw.partial());
    let lid = lid_now(nbt, now);
    let angle = lid * 70.0;
    if let Some(model) = crate::features::shared().models.get("ejector_top", Dir::Up) {
        draw.push();
        lid_pose(draw, facing, angle);
        let _ = draw.terrain_model(model, mod_api::TerrainModelOptions::default());
        draw.pop();
    }
    // Items in flight.
    let flying = read_launched(host, nbt);
    if !flying.is_empty() {
        let l = launcher_of(nbt);
        let max_time = early_target(nbt).map_or(l.total_flying_ticks() as f32, |e| e.2);
        let sent = get_i64(nbt, SENT) as f64;
        let base = [f64::from(pos[0]), f64::from(pos[1]), f64::from(pos[2])];
        for f in &flying {
            let time = (f64::from(f.location) + (now - sent).max(0.0)) as f32;
            if time > max_time {
                continue;
            }
            let at = l.global_pos(f64::from(time), facing.opposite(), pos);
            draw.push();
            draw.translate([(at[0] - base[0]) as f32, (at[1] - base[1]) as f32, (at[2] - base[2]) as f32]);
            // `itemRotOffset` (0, 2, -1) texels.
            let off = [0.0, 2.0 / 16.0, -1.0 / 16.0];
            draw.translate(off);
            draw.scale([0.5, 0.5, 0.5]);
            draw.rotate_about([0.0, 1.0, 0.0], horizontal_angle(facing), [0.0; 3]);
            draw.rotate_about([1.0, 0.0, 0.0], time * 40.0, [0.0; 3]);
            draw.translate([-off[0], -off[1], -off[2]]);
            draw.item(&f.stack, mod_api::ItemDisplayContext::Fixed, None, 0);
            draw.pop();
        }
    }
    // What lies on the lid (`DepotRenderer.renderItemsOf` under the lid's pose).
    draw.push();
    lid_pose(draw, facing, angle);
    draw.rotate_about([0.0, 1.0, 0.0], -180.0 - horizontal_angle(facing), [0.5; 3]);
    crate::render::depot_items(host, nbt, draw);
    draw.pop();
    if !animating(nbt) {
        draw.keep();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_only_straight_out() {
        assert_eq!(target_direction([0, 0, 0], [0, 3, -6]), Some(Dir::North));
        assert_eq!(target_direction([0, 0, 0], [4, 0, 0]), Some(Dir::East));
        assert_eq!(target_direction([0, 0, 0], [1, 0, 1]), None);
        assert_eq!(target_direction([0, 0, 0], [0, 5, 0]), None);
    }
}

/// `EjectorBlock.useItemOn` → `SharedDepotBlockMethods.onUse` (top face; nothing but the click
/// while not charged). A wrench passes on.
pub fn on_use(host: &mut dyn ServerHost, click: &mod_api::BlockClick<'_>) -> Option<mod_api::InteractionResult> {
    if click.hit.face != [0, 1, 0] {
        return None;
    }
    let level = host.level(click.dimension.key().id())?;
    let data = host.block_entity(level, click.pos)?.data(&*host)?;
    if State::of(&data) != State::Charged {
        return Some(mod_api::InteractionResult::Success);
    }
    let result = depot::on_use(host, click);
    let held = depot::read_slots(&*host, level, click.pos, 1).and_then(|s| s.into_iter().next().flatten());
    let mut write = Compound::new();
    write.insert(HELD_POS.into(), f32_tag(0.25));
    if held.is_some()
        && let Some(e) = host.block_entity(level, click.pos)
    {
        let _ = e.merge_data(host, write);
    }
    crate::features::shared().kinetics.sync(level.dimension_id(), click.pos);
    result
}

/// The value box (`EjectorSlot`): on the faces along the facing, 6 texels up; on the lid while
/// it is up (not charged).
pub fn slot(host: &dyn Host, level: LevelRef, pos: [i32; 3], _which: u8, side: Dir) -> crate::logistics::value_box::Offset {
    let facing = facing_of(host, level, pos);
    if side.axis() == facing.axis() {
        // `getSouthLocation` (8, 6, 15.5) turned to the side.
        let v = super::launcher::rotate_y([0.0, 6.0 / 16.0 - 0.5, 15.5 / 16.0 - 0.5], f64::from(horizontal_angle(side)));
        return Some([v[0] + 0.5, v[1] + 0.5, v[2] + 0.5]);
    }
    if side == Dir::Up {
        let charged = host.block_entity(level, pos).and_then(|e| e.data(host)).is_some_and(|d| State::of(&d) == State::Charged);
        if !charged {
            let v = super::launcher::rotate_y([0.0, 0.0, -5.0 / 16.0], f64::from(horizontal_angle(facing)));
            return Some([0.5 + v[0], 0.65625, 0.5 + v[2]]);
        }
    }
    None
}

fn scroll_get(nbt: Option<&Compound>) -> (i32, i32) {
    (0, nbt.map_or(0, |n| get_i32(n, kw::SCROLL_VALUE)))
}

fn scroll_set(_row: i32, value: i32) -> i32 {
    value.clamp(0, 64)
}

/// `withFormatter(i -> i == 0 ? "*" : i)`.
fn scroll_format(_row: i32, value: i32) -> String {
    if value == 0 { "*".into() } else { value.to_string() }
}

pub static SCROLL: crate::logistics::value_box::Scroll =
    crate::logistics::value_box::Scroll { get: scroll_get, set: scroll_set, format: scroll_format, short: None };

pub static KINDS: [crate::logistics::value_box::Kind; 1] = [crate::logistics::value_box::Kind::Scroll(&SCROLL)];

/// `ScrollValueBehaviour.createBoard`: "weighted_ejector.stack_size", 0 to 64.
pub fn board(_host: &dyn Host, _found: crate::logistics::value_box::Found, _nbt: Option<&Compound>) -> crate::logistics::value_box::Board {
    crate::logistics::value_box::Board {
        title: "create.weighted_ejector.stack_size",
        rows: vec!["Value".into()],
        max: 64,
        milestone: 10,
        options: &[],
        icons: [0.0, 0.0],
    }
}

/// The ejector's item capability (`DepotItemHandler` over its `DepotBehaviour`): what goes in
/// takes the belt input's way (only while charged, up to `maxStackSize`). Its held stack can be
/// taken.
pub struct EjectorItems {
    pub level: LevelRef,
    pub pos: [i32; 3],
    pub side: Option<mod_api::Direction>,
}

impl mod_api::ResourceHandler<mod_api::ItemResource> for EjectorItems {
    fn size(&self, _host: &mut dyn ServerHost) -> usize {
        1
    }
    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<mod_api::ItemResource> {
        if index != 0 {
            return None;
        }
        let slots = depot::read_slots(&*host, self.level, self.pos, 1)?;
        slots.into_iter().next().flatten().map(|s| mod_api::ItemResource::of(&s))
    }
    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        if index != 0 {
            return 0;
        }
        depot::read_slots(&*host, self.level, self.pos, 1)
            .and_then(|s| s.into_iter().next().flatten())
            .map_or(0, |s| s.count())
    }
    fn capacity(&self, host: &mut dyn ServerHost, _index: usize, resource: &mod_api::ItemResource) -> u32 {
        host.max_stack_size(resource.item()).unwrap_or(64)
    }
    fn insert(
        &self,
        host: &mut dyn ServerHost,
        _tx: &mod_api::Transaction,
        index: usize,
        resource: &mod_api::ItemResource,
        amount: u32,
    ) -> u32 {
        let Some(stack) = resource.to_stack(amount) else {
            return 0;
        };
        if index != 0 || amount == 0 {
            return 0;
        }
        // `DepotItemHandler.insertItem`: a new `TransportedItemStack` (from above, at belt
        // position 0), sliding to the middle before it can be launched.
        let rest = insert_at(host, self.level, self.pos, stack, Dir::Down, 0.0, false);
        amount - rest.map_or(0, |r| r.count())
    }
    fn extract(
        &self,
        host: &mut dyn ServerHost,
        _tx: &mod_api::Transaction,
        index: usize,
        resource: &mod_api::ItemResource,
        amount: u32,
    ) -> u32 {
        let Some(mut slots) = depot::read_slots(&*host, self.level, self.pos, depot::SLOTS) else {
            return 0;
        };
        let Some(held) = slots.get_mut(depot::HELD).filter(|_| index == 0) else {
            return 0;
        };
        let Some(mut s) = held.take() else {
            return 0;
        };
        if !resource.matches(&s) {
            return 0;
        }
        let took = amount.min(s.count());
        if took < s.count() {
            let _ = s.set_count(s.count() - took);
            *held = Some(s);
        }
        depot::write_slots(host, self.level, self.pos, &slots);
        crate::features::shared().kinetics.sync(self.level.dimension_id(), self.pos);
        took
    }
}
