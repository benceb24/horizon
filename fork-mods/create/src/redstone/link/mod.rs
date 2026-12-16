//! Redstone links (`RedstoneLinkBlock`, `RedstoneLinkBlockEntity`, `LinkBehaviour`,
//! `LinkHandler`, `LinkRenderer`). Package R1 of the Create-95 plan.
//!
//! A link carries a signal to every link of the same frequency (two items, set by clicking its
//! two slots with them) within [`network::RANGE`] blocks. A transmitter reads the signal around
//! it; a receiver gives the strongest transmitter's signal out on every side, strongly into the
//! block it hangs on. Sneak-clicking with an empty hand, or a wrench, swaps the two.
//!
//! How the port runs it, on the server:
//! 1. a neighbour change schedules the link's block tick (`neighborChanged`); that tick reads a
//!    transmitter's input (`updateTransmittedSignal`) into [`TRANSMIT`];
//! 2. each link's block entity, every tick, stores what it transmits (`Transmit`) and reports its
//!    frequency, mode and strength to this tick's network ([`network::Network`]);
//! 3. the level tick, after the block entities, hands each receiver what it hears (`Receive`),
//!    flips its `powered` and updates its neighbours and the block it hangs on.
//!
//! Everything a reload must keep is in the block entities' data (Create's own keys); the network is
//! rebuilt from them each tick, as Create rebuilds it when they load.

pub mod network;
pub mod slots;

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use mod_api::{
    BlockEntityPart, BlockEntitySubmitEvent, BlockEntityTickEvent, BlockEntityTicksEvent,
    BlockEntityUpdateTagEvent, BlockKey, BlockPart, BlockUpdateFlags, ClientHost, Compound, Flow,
    Host, HostSide, InteractionResult, ItemDisplayContext, ItemStack, LevelHost, LevelRef,
    NeighbourUpdate, Registrar, RegistrationContext, ServerHost, SoundSource, Tag,
};

use crate::kinetics::geometry::Dir;
use crate::kinetics::world as kw;
use crate::redstone::state::prop;
use network::{Frequency, Key, Member, Network};

pub const FREQUENCY_FIRST: &str = "FrequencyFirst";
pub const FREQUENCY_LAST: &str = "FrequencyLast";
const LAST_KNOWN_POSITION: &str = "LastKnownPosition";
const TRANSMITTER: &str = "Transmitter";
const RECEIVE: &str = "Receive";
const RECEIVED_CHANGED: &str = "ReceivedChanged";
const TRANSMIT: &str = "Transmit";
/// What a transmitter reads around it, apart from its gauges (F6: `Transmit` is the larger).
const INPUT: &str = "HorizonInput";

/// Per dimension, per position.
type ByPos<T> = HashMap<String, HashMap<[i32; 3], T>>;

/// What a transmitter's last block tick read (`updateTransmittedSignal`), for its block entity
/// to store.
static TRANSMITTED: Mutex<Option<ByPos<i32>>> = Mutex::new(None);
/// What each receiver gives out (`getReceivedSignal`): the `block_signal` answer, mirrored from
/// the block entities' `Receive`.
static RECEIVED: Mutex<Option<ByPos<i32>>> = Mutex::new(None);
/// Links whose transmission must be read again by their block entity (mode just swapped).
static DIRTY: Mutex<Option<HashSet<(String, [i32; 3])>>> = Mutex::new(None);
/// This tick's network per dimension, filled by the block entities' ticks.
static REPORTS: Mutex<Option<HashMap<String, Network>>> = Mutex::new(None);
/// The last complete network per dimension, for [`power`].
static LAST: Mutex<Option<HashMap<String, Network>>> = Mutex::new(None);
/// Transmitters that aren't link blocks ([`transmit`]): (dimension, owner, position, key,
/// strength, the game time they last until).
static VIRTUAL: Mutex<Vec<(String, u64, [i32; 3], Key, i32, i64)>> = Mutex::new(Vec::new());
/// Blocks to update after a receiver went or swapped: (dimension, position).
static NEIGHBOURS: Mutex<Vec<(String, [i32; 3])>> = Mutex::new(Vec::new());
/// Links whose block went from under them: (dimension, position).
static UNSUPPORTED: Mutex<Vec<(String, [i32; 3])>> = Mutex::new(Vec::new());

fn with<T: Default, R>(m: &Mutex<Option<T>>, f: impl FnOnce(&mut T) -> R) -> R {
    f(m.lock().unwrap().get_or_insert_with(T::default))
}

// --- The API other packages use (linked controller, schedules, factory gauges). ---

/// The frequency of a stack's NBT (as `ItemStack.saveOptional` writes it; empty: the empty slot).
pub fn frequency_of(stack: &Compound) -> Frequency {
    let item = match stack.get(&"id".into()) {
        Some(Tag::String(s)) => s.to_string_lossy().to_string(),
        _ => return Frequency::empty(),
    };
    let color = match stack.get(&"components".into()) {
        Some(Tag::Compound(c)) => match c.get(&"minecraft:dyed_color".into()) {
            Some(Tag::Int(rgb)) => *rgb,
            Some(Tag::Compound(d)) => kw::get_i32(d, "rgb"),
            _ => -1,
        },
        _ => -1,
    };
    Frequency { item, color }
}

/// A link block entity's network key (`getNetworkKey`).
pub fn key_of(nbt: &Compound) -> Key {
    let slot = |k: &str| match nbt.get(&k.into()) {
        Some(Tag::Compound(c)) => frequency_of(c),
        _ => Frequency::empty(),
    };
    (slot(FREQUENCY_FIRST), slot(FREQUENCY_LAST))
}

/// Transmit `strength` on `key` from `pos` for the next `ticks` ticks, as `owner` (one entry per
/// owner and key: a later call replaces it). Create's `LinkedControllerServerHandler` keeps a
/// `ManualFrequencyEntry` the same way; strength 0 or `ticks` 0 removes it.
pub fn transmit(host: &dyn Host, level: LevelRef, owner: u64, pos: [i32; 3], key: Key, strength: i32, ticks: i64) {
    let now = level.game_time(host).unwrap_or(0);
    let dim = level.dimension_id().to_owned();
    let mut v = VIRTUAL.lock().unwrap();
    v.retain(|e| !(e.0 == dim && e.1 == owner && e.3 == key));
    if strength > 0 && ticks > 0 {
        v.push((dim, owner, pos, key, strength.clamp(0, 15), now + ticks));
    }
}

/// The strongest signal on `key` within range of `pos` (what a receiver there would hear), or
/// anywhere in the level with `pos` None (`hasAnyLoadedPower`), as of the last level tick.
pub fn power(level: LevelRef, key: &Key, pos: Option<[i32; 3]>) -> i32 {
    with(&LAST, |l| l.get(level.dimension_id()).map_or(0, |n| n.power(key, pos)))
}

// --- Reading the block. ---

fn facing_of(level: &dyn LevelHost, state: mod_api::BlockState) -> Dir {
    crate::redstone::state::lprop(level, state, "facing").as_deref().and_then(Dir::parse).unwrap_or(Dir::Up)
}

fn is_receiver(level: &dyn LevelHost, state: mod_api::BlockState) -> bool {
    crate::redstone::state::lprop(level, state, "receiver").as_deref() == Some("true")
}

fn offset(pos: [i32; 3], d: Dir) -> [i32; 3] {
    let n = d.normal();
    [pos[0] + n[0], pos[1] + n[1], pos[2] + n[2]]
}

const DIRS: [Dir; 6] = [Dir::Down, Dir::Up, Dir::North, Dir::South, Dir::West, Dir::East];

/// `RedstoneLinkBlock.getPower`: the strongest signal into any side, and what the blocks beside
/// it (all but the one it hangs on) give upwards.
fn input_power(signal: impl Fn([i32; 3], Dir) -> i32, pos: [i32; 3], facing: Dir) -> i32 {
    let mut power = 0;
    for d in DIRS {
        power = power.max(signal(offset(pos, d), d));
    }
    for d in DIRS {
        if facing.opposite() != d {
            power = power.max(signal(offset(pos, d), Dir::Up));
        }
    }
    power
}

fn api(d: Dir) -> mod_api::Direction {
    crate::logistics::funnel::api_dir(d)
}

// --- The block. ---

/// `RedstoneLinkBlock`'s redstone behaviour.
struct LinkBlock {
    key: BlockKey,
}

#[mod_api::horizon_part]
impl BlockPart for LinkBlock {
    /// `isSignalSource`: a powered receiver.
    fn is_signal_source(&self, level: &dyn LevelHost, event: &mut mod_api::IsSignalSourceEvent) {
        event.source = crate::redstone::state::lprop(level, event.state, "powered").as_deref() == Some("true") && is_receiver(level, event.state);
    }

    /// `getSignal` / `getDirectSignal`: a receiver's signal on every side, strong only into the
    /// block it hangs on.
    fn block_signal(&self, level: &dyn LevelHost, event: &mut mod_api::BlockSignalEvent) {
        if !is_receiver(level, event.state) {
            event.signal = 0;
            return;
        }
        if event.direct && Dir::from_offset(dir_vec(event.face)) != Some(facing_of(level, event.state).opposite()) {
            event.signal = 0;
            return;
        }
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        event.signal = with(&RECEIVED, |r| {
            r.get(event.dimension.key().id()).and_then(|m| m.get(&pos).copied()).unwrap_or(0)
        });
    }

    /// `canConnectRedstone`: wire beside it connects to it, whatever its mode.
    fn should_redstone_wire_connect_to(
        &self,
        _level: &dyn LevelHost,
        event: &mut mod_api::ShouldRedstoneWireConnectToEvent,
    ) {
        event.connected = event.direction.is_some();
    }

    /// `neighborChanged`: a link whose block went is dropped, else it reads its input next tick.
    fn neighbor_changed(&self, level: &mut dyn mod_api::LevelTicksHost, event: &mut mod_api::NeighborChangedEvent) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let facing = facing_of(level, event.state);
        let behind = offset(pos, facing.opposite());
        if !supported(level, behind) {
            UNSUPPORTED.lock().unwrap().push((event.dimension.key().id().to_owned(), pos));
            return;
        }
        level.schedule_block_tick(pos, self.key, 1);
    }

    /// `tick` → `updateTransmittedSignal`.
    fn tick_block(&self, level: &mut dyn mod_api::LevelWriteHost, event: &mut mod_api::TickBlockEvent) -> Flow {
        if is_receiver(level, event.state) {
            return Flow::Continue;
        }
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let facing = facing_of(level, event.state);
        let power = input_power(|p, d| level.signal(p, api(d)), pos, facing);
        let powered = crate::redstone::state::lprop(level, event.state, "powered").as_deref() == Some("true");
        if powered != (power > 0) {
            let _ = level.set_block_property(pos, "powered", if power > 0 { "true" } else { "false" }, 2);
        }
        with(&TRANSMITTED, |t| {
            t.entry(event.dimension.key().id().to_owned()).or_default().insert(pos, power);
        });
        Flow::Continue
    }

    /// `useWithoutItem`: sneaking swaps receiver and transmitter.
    /// `useItemOn` passes an empty hand on to `useWithoutItem` (the engine answers a sneaking
    /// empty-hand click here, not in `use_without_item`).
    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut mod_api::UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        if click.stack.is_some_and(|s| s.count() > 0) || !crate::wrench::sneaking(&*host, click.player_entity_id) {
            return None;
        }
        let level = host.level(click.dimension.key().id())?;
        toggle_mode(host, level, click.pos)
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        if !crate::wrench::sneaking(&*host, click.player_entity_id) {
            return None;
        }
        let level = host.level(click.dimension.key().id())?;
        toggle_mode(host, level, click.pos)
    }

    /// `IBE.onRemove` → `RedstoneLinkBlockEntity.remove` → `updateSelfAndAttached`.
    fn affect_neighbors_after_removal(
        &self,
        level: &dyn LevelHost,
        event: &mut mod_api::AffectNeighborsAfterRemovalEvent<'_>,
    ) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let behind = offset(pos, facing_of(level, event.state).opposite());
        NEIGHBOURS.lock().unwrap().push((event.dimension.key().id().to_owned(), behind));
    }
}

fn dir_vec(d: mod_api::Direction) -> [i32; 3] {
    crate::fluids::dir_vec(d)
}

/// `canSurvive`: the block it hangs on isn't replaceable (air, water, grass...).
fn supported(level: &dyn LevelHost, pos: [i32; 3]) -> bool {
    let Some(state) = level.block_state(pos) else {
        return true;
    };
    let id = level.state_block(state).unwrap_or("minecraft:air");
    !matches!(
        id,
        "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air" | "minecraft:water" | "minecraft:lava"
            | "minecraft:short_grass" | "minecraft:tall_grass" | "minecraft:fern" | "minecraft:snow"
    )
}

/// `toggleMode`: swaps receiver and transmitter; `powered` follows the signal around it.
fn toggle_mode(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<InteractionResult> {
    let receiver = level.block_property(&*host, pos, "receiver")? == "true";
    let powered = level.has_neighbor_signal(&*host, pos);
    let state = level.block_state(&*host, pos)?;
    let state = crate::redstone::state::with_bool(&*host, state, "receiver", !receiver)?;
    let state = crate::redstone::state::with_bool(&*host, state, "powered", powered)?;
    let _ = level.set_block(host, pos, state, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
    if let Some(entity) = host.block_entity(level, pos) {
        let mut write = Compound::new();
        write.insert(TRANSMITTER.into(), kw::bool_tag(receiver));
        write.insert(TRANSMIT.into(), Tag::Int(0));
        if !receiver {
            write.insert(RECEIVE.into(), Tag::Int(0));
        }
        let _ = entity.merge_data(host, write);
    }
    let dim = level.dimension_id().to_owned();
    if !receiver {
        with(&RECEIVED, |r| r.entry(dim.clone()).or_default().remove(&pos));
    }
    with(&DIRTY, |d| d.insert((dim.clone(), pos)));
    let facing = level.block_property(&*host, pos, "facing").and_then(|f| Dir::parse(&f)).unwrap_or(Dir::Up);
    NEIGHBOURS.lock().unwrap().push((dim.clone(), pos));
    NEIGHBOURS.lock().unwrap().push((dim, offset(pos, facing.opposite())));
    Some(InteractionResult::Success)
}

// --- The block entity. ---

/// `RedstoneLinkBlockEntity`.
struct LinkEntity;

#[mod_api::horizon_part]
impl BlockPart for LinkEntity {}

#[mod_api::horizon_part]
impl BlockEntityPart for LinkEntity {
    /// `FactoryPanelSupportBehaviour.destroy`: the gauges wired to it forget it.
    fn pre_remove_side_effects(&self, _level: &mut dyn mod_api::LevelRandomHost, event: &mut mod_api::PreRemoveSideEffectsEvent<'_>) {
        let p = event.pos;
        crate::packages::gauge::support::link_removed([p.x, p.y, p.z], &event.entity.nbt);
    }

    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let dim = host.dimension().to_owned();
        let Some(level) = host.level(&dim) else {
            return;
        };
        let pos = event.pos;
        let Some(state) = level.block_state(&*host, pos) else {
            return;
        };
        let receiver = prop(&*host, state, "receiver").as_deref() == Some("true");
        let facing = prop(&*host, state, "facing").and_then(|f| Dir::parse(&f)).unwrap_or(Dir::Up);
        let nbt = &mut event.entity.nbt;
        let before = nbt.clone();
        nbt.insert(TRANSMITTER.into(), kw::bool_tag(!receiver));
        nbt.insert(LAST_KNOWN_POSITION.into(), Tag::Long(block_pos_long(pos)));
        let mut strength = 0;
        if receiver {
            // After a reload, the receiver answers what it heard before until the network speaks.
            let heard = kw::get_i32(nbt, RECEIVE);
            with(&RECEIVED, |r| {
                r.entry(dim.clone()).or_default().entry(pos).or_insert(heard);
            });
        } else {
            let read = with(&TRANSMITTED, |t| t.get_mut(&dim).and_then(|m| m.remove(&pos)));
            let dirty = with(&DIRTY, |d| d.remove(&(dim.clone(), pos)));
            let input = match read {
                Some(p) => p,
                None if dirty || nbt.get(&TRANSMIT.into()).is_none() => {
                    // `onPlace` / `toggleMode` → `updateTransmittedSignal`.
                    input_power(|p, d| level.signal(&*host, p, api(d)).unwrap_or(0), pos, facing)
                }
                None if nbt.contains_key(&INPUT.into()) => kw::get_i32(nbt, INPUT),
                None => kw::get_i32(nbt, TRANSMIT),
            };
            nbt.insert(INPUT.into(), Tag::Int(input));
            // `updateTransmittedSignal`: gauges wired to it add 15 while satisfied (F6); while one
            // isn't loaded it keeps what it sent.
            let gauges = !crate::packages::gauge::support::linked_gauges(nbt).is_empty();
            let transmit = if gauges {
                match crate::packages::gauge::support::panel_power(&*host, level, nbt) {
                    Some(p) => input.max(p),
                    None => kw::get_i32(nbt, TRANSMIT),
                }
            } else {
                input
            };
            if gauges && (prop(&*host, state, "powered").as_deref() == Some("true")) != (transmit > 0) {
                kw::set_property(host, level, pos, "powered", if transmit > 0 { "true" } else { "false" });
            }
            nbt.insert(TRANSMIT.into(), Tag::Int(transmit));
            strength = transmit;
        }
        with(&REPORTS, |r| {
            r.entry(dim).or_default().report(Member { pos, key: key_of(nbt), listening: receiver, strength });
        });
        if *nbt == before {
            *event.reply = mod_api::BlockEntityTickReply::Unchanged;
        }
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let mut tag = Compound::new();
        for key in [FREQUENCY_FIRST, FREQUENCY_LAST, TRANSMITTER, RECEIVE] {
            if let Some(v) = event.entity.nbt.get(&key.into()) {
                tag.insert(key.into(), v.clone());
            }
        }
        Some(tag)
    }

    /// `LinkRenderer.renderOnBlockEntity`: the two frequency items in their slots.
    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        draw(host, event);
        event.draw.keep();
    }
}

/// `BlockPos.asLong`.
fn block_pos_long(p: [i32; 3]) -> i64 {
    ((i64::from(p[0]) & 0x3FF_FFFF) << 38) | ((i64::from(p[2]) & 0x3FF_FFFF) << 12) | (i64::from(p[1]) & 0xFFF)
}

fn draw(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    let Some(level) = host.level(host.dimension()) else {
        return;
    };
    let facing = prop(host, event.state, "facing").and_then(|f| Dir::parse(&f)).unwrap_or(Dir::Up);
    let draw = &mut *event.draw;
    crate::render_logistics::front_light(host, event.pos, facing, draw);
    let _ = level;
    for (first, key) in [(true, FREQUENCY_FIRST), (false, FREQUENCY_LAST)] {
        let Some(Tag::Compound(c)) = event.entity.nbt.get(&key.into()) else {
            continue;
        };
        let Some(stack) = ItemStack::from_nbt(host, c) else {
            continue;
        };
        let o = slots::offset(facing, first);
        draw.push();
        draw.translate([o[0] as f32, o[1] as f32, o[2] as f32]);
        for (axis, deg) in slots::rotations(facing) {
            draw.rotate_about(axis, deg, [0.0; 3]);
        }
        let scale = slots::SCALE as f32;
        draw.scale([scale, scale, scale]);
        // `ValueBoxRenderer.renderItemIntoValueBox`.
        let block_item = host.block_key(&stack.item().id(host)).is_some();
        let s = if block_item { 1.0 } else { 0.5 } + 1.0 / 64.0;
        draw.scale([s, s, s]);
        if !block_item {
            draw.translate([0.0, 0.0, -0.15]);
        }
        draw.item(&stack, ItemDisplayContext::Fixed, None, 0);
        draw.pop();
    }
}

// --- Clicks. ---

/// `LinkHandler.onBlockActivated`: an item clicked on a slot becomes its frequency (on both
/// sides: the client only cancels the click).
fn right_click(host: HostSide, event: &mut mod_api::RightClickBlockEvent<'_>) -> Flow {
    let click = event.click;
    let hit_slot = |h: &dyn Host| -> Option<bool> {
        let level = h.level(click.dimension.key().id())?;
        if level.block(h, click.pos)?.id(h) != "create:redstone_link" {
            return None;
        }
        if crate::wrench::sneaking(h, click.player_entity_id) {
            return None;
        }
        let held = click.stack.map(|s| s.item().id(h));
        if matches!(held.as_deref(), Some("create:linked_controller" | "create:wrench")) {
            return None;
        }
        let facing = level.block_property(h, click.pos, "facing").and_then(|f| Dir::parse(&f))?;
        let local = [0, 1, 2].map(|i| click.hit.point[i] - f64::from(click.pos[i]));
        slots::hit(facing, local)
    };
    match host {
        HostSide::Client(h) => {
            if hit_slot(h).is_none() {
                return Flow::Continue;
            }
        }
        HostSide::Server(h) => {
            let Some(first) = hit_slot(&*h) else {
                return Flow::Continue;
            };
            if let Some(player) = h.player(click.player)
                && player.is_spectator(&*h) == Some(true)
            {
                return Flow::Continue;
            }
            let Some(level) = h.level(click.dimension.key().id()) else {
                return Flow::Continue;
            };
            set_frequency(h, level, click.pos, first, click.stack);
            let at = click.pos.map(|v| f64::from(v) + 0.5);
            let _ = level.play_sound(h, "minecraft:entity.item_frame.add_item", at, SoundSource::Blocks, 0.25, 0.1);
        }
    }
    *event.cancellation_result = InteractionResult::Success;
    Flow::Cancel
}

/// `LinkBehaviour.setFrequency`: one of the stack (or the empty slot) into the slot.
pub fn set_frequency(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], first: bool, stack: Option<&ItemStack>) {
    let Some(entity) = host.block_entity(level, pos) else {
        return;
    };
    let saved = stack
        .filter(|s| s.count() > 0)
        .and_then(|s| {
            let mut one = s.clone();
            let _ = one.set_count(1);
            one.to_nbt(&*host)
        })
        .unwrap_or_default();
    let mut write = Compound::new();
    write.insert(if first { FREQUENCY_FIRST } else { FREQUENCY_LAST }.into(), Tag::Compound(saved));
    let _ = entity.merge_data(host, write);
    crate::features::shared().kinetics.sync(level.dimension_id(), pos);
}

// --- The level tick: the network speaks. ---

fn level_tick(host: &mut dyn ServerHost, level: LevelRef) {
    let dim = level.dimension_id().to_owned();
    let now = level.game_time(&*host).unwrap_or(0);
    let mut net = with(&REPORTS, |r| r.remove(&dim)).unwrap_or_default();
    {
        let mut v = VIRTUAL.lock().unwrap();
        v.retain(|e| e.5 > now);
        for e in v.iter().filter(|e| e.0 == dim) {
            net.report(Member { pos: e.2, key: e.3.clone(), listening: false, strength: e.4 });
        }
    }
    let heard = net.received();
    let live: HashSet<[i32; 3]> = heard.iter().map(|(p, _)| *p).collect();
    with(&RECEIVED, |r| r.entry(dim.clone()).or_default().retain(|p, _| live.contains(p)));
    let mut changed = Vec::new();
    for (pos, power) in heard {
        let old = with(&RECEIVED, |r| r.entry(dim.clone()).or_default().insert(pos, power));
        let powered = level.block_property(&*host, pos, "powered").as_deref() == Some("true");
        if old != Some(power) || powered != (power > 0) {
            changed.push((pos, power, powered != (power > 0)));
        }
    }
    for (pos, power, flip) in changed {
        // `RedstoneLinkBlockEntity.tick` (receiver): the state follows, then `updateSelfAndAttached`.
        if let Some(entity) = host.block_entity(level, pos) {
            let mut write = Compound::new();
            write.insert(RECEIVE.into(), Tag::Int(power));
            write.insert(RECEIVED_CHANGED.into(), kw::bool_tag(false));
            let _ = entity.merge_data(host, write);
        }
        let Some(state) = level.block_state(&*host, pos) else {
            continue;
        };
        let mut state = state;
        if flip {
            if let Some(s) = crate::redstone::state::with_bool(&*host, state, "powered", power > 0) {
                state = s;
                let _ = level.set_block(host, pos, s, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
            }
        }
        let facing = prop(&*host, state, "facing").and_then(|f| Dir::parse(&f)).unwrap_or(Dir::Up);
        let _ = level.update_neighbors(host, pos, state, NeighbourUpdate::Neighbours);
        let behind = offset(pos, facing.opposite());
        let _ = level.update_neighbors(host, behind, state, NeighbourUpdate::Neighbours);
        // `panelSupport.notifyPanels()` (F6).
        crate::packages::gauge::support::notify_panels(host, level, pos);
    }
    let pending: Vec<_> = {
        let mut n = NEIGHBOURS.lock().unwrap();
        let (mine, rest): (Vec<_>, Vec<_>) = n.drain(..).partition(|(d, _)| *d == dim);
        *n = rest;
        mine
    };
    for (_, pos) in pending {
        if let Some(state) = level.block_state(&*host, pos) {
            let _ = level.update_neighbors(host, pos, state, NeighbourUpdate::Neighbours);
        }
    }
    let unsupported: Vec<_> = {
        let mut u = UNSUPPORTED.lock().unwrap();
        let (mine, rest): (Vec<_>, Vec<_>) = u.drain(..).partition(|(d, _)| *d == dim);
        *u = rest;
        mine
    };
    for (_, pos) in unsupported {
        // `level.destroyBlock(pos, true)`, if it is still a link with nothing behind it.
        if level.block(&*host, pos).map(|b| b.id(&*host)).as_deref() == Some("create:redstone_link") {
            let _ = level.destroy_block(host, pos, true, None, false);
        }
    }
    with(&LAST, |l| l.insert(dim, net));
}

// --- The feature. ---

pub struct Link;

pub static FEATURE: Link = Link;

impl crate::features::Feature for Link {
    fn name(&self) -> &'static str {
        "redstone::link"
    }

    fn register(&self, registrar: &mut dyn Registrar, _context: &RegistrationContext) {
        let ty = registrar.block_entity_type("redstone_link").blocks(&["redstone_link"]).build();
        let attached = registrar.block_entity_part(&ty, LinkEntity);
        debug_assert!(attached.is_ok(), "the link part attaches once: {attached:?}");
        let key = registrar.block_key("create:redstone_link");
        registrar.block_part(key, LinkBlock { key });
    }

    fn level_tick(&self, host: &mut dyn ServerHost, level: LevelRef) {
        level_tick(host, level);
    }

    fn right_click_block(&self, host: HostSide, event: &mut mod_api::RightClickBlockEvent<'_>) -> Flow {
        right_click(host, event)
    }

    /// `RedstoneLinkBlock.useWithoutItem` for a sneaking empty hand, which the engine doesn't
    /// pass on to the block's parts on the server.
    fn use_item_on_block(&self, host: HostSide, event: &mut mod_api::UseItemOnBlockEvent<'_>) -> Flow {
        let HostSide::Server(h) = host else {
            return Flow::Continue;
        };
        let click = event.click;
        if event.phase != mod_api::UsePhase::Block
            || click.hand != mod_api::Hand::Main
            || click.stack.is_some_and(|s| s.count() > 0)
            || !crate::wrench::sneaking(&*h, click.player_entity_id)
        {
            return Flow::Continue;
        }
        let Some(level) = h.level(click.dimension.key().id()) else {
            return Flow::Continue;
        };
        if level.block(&*h, click.pos).map(|b| b.id(&*h)).as_deref() != Some("create:redstone_link") {
            return Flow::Continue;
        }
        if toggle_mode(h, level, click.pos).is_none() {
            return Flow::Continue;
        }
        *event.cancellation_result = InteractionResult::Success;
        Flow::Cancel
    }

    /// The client answers the sneak-click that swaps the mode (`toggleMode` → SUCCESS).
    fn client_use(&self, host: &dyn ClientHost, event: &mod_api::UseItemOnBlockEvent<'_>) -> Option<InteractionResult> {
        if event.phase != mod_api::UsePhase::Block {
            return None;
        }
        let click = event.click;
        let level = host.level(click.dimension.key().id())?;
        if level.block(host, click.pos)?.id(host) != "create:redstone_link" {
            return None;
        }
        (click.stack.is_none() && crate::wrench::sneaking(host, click.player_entity_id))
            .then_some(InteractionResult::Success)
    }

    /// `RedstoneLinkBlock.onWrenched`: the wrench swaps the mode too.
    fn wrench(&self, host: &mut dyn ServerHost, click: &mod_api::BlockClick<'_>) -> Option<InteractionResult> {
        let level = host.level(click.dimension.key().id())?;
        if level.block(&*host, click.pos)?.id(&*host) != "create:redstone_link" {
            return None;
        }
        if crate::wrench::sneaking(&*host, click.player_entity_id) {
            return None;
        }
        toggle_mode(host, level, click.pos)
    }
}
