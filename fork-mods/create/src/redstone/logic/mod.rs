//! Create's redstone logic blocks. Package R1 owns this file and the diodes, latches, analog lever
//! and contact; package R2 owns `observer.rs`, `threshold.rs`, `nixie.rs` and `controller.rs`
//! (plan risk 23), each its own [`crate::features::Feature`] listed in
//! [`crate::features::FEATURES`].
//!
//! Block hooks only get a level host that can schedule ticks and set blocks, not tell the
//! neighbours of another block: what vanilla does there (a diode's `updateNeighborsInFront`, a
//! lever's `updateNeighbors`) is queued and done in the level tick, which has the server.

pub mod observer;
pub mod threshold;
pub mod nixie;
pub mod controller;

pub mod contact;
pub mod diodes;
pub mod lamp;
pub mod lever;

use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockEntityTicksEvent, BlockEntityUpdateTagEvent, BlockKey,
    BlockPart, BlockUpdateFlags, ClientHost, Compound, Flow, Host, InteractionResult, LevelHost, LevelRef,
    NeighbourUpdate, Registrar, RegistrationContext, ServerHost, SoundSource, Tag,
};

use crate::features::{Actor, Feature, ValueBoxes};
use crate::kinetics::geometry::Dir;
use crate::kinetics::world as kw;
use crate::redstone::state;
use diodes::{api, offset, Diode};

/// (dimension, position).
type At = (String, [i32; 3]);

/// Diodes whose front must hear them (`updateNeighborsInFront`).
static FRONT: Mutex<Vec<At>> = Mutex::new(Vec::new());
/// Brass diodes' `POWERING` their block entities set.
static POWERING: Mutex<Vec<(String, [i32; 3], bool)>> = Mutex::new(Vec::new());
/// Levers whose neighbours hear their signal (`updateNeighbors`), with where they hang.
static LEVER_UPDATES: Mutex<Vec<(String, [i32; 3], Dir)>> = Mutex::new(Vec::new());
/// Blocks just placed: a diode reads its input (`setPlacedBy`), a contact its partner.
static PLACED: Mutex<Vec<At>> = Mutex::new(Vec::new());
/// Diodes with nothing to stand on.
static UNSUPPORTED: Mutex<Vec<At>> = Mutex::new(Vec::new());
/// Each analog lever's signal (`AnalogLeverBlockEntity.state`), mirrored for `block_signal`.
static LEVERS: Mutex<Option<HashMap<String, HashMap<[i32; 3], i32>>>> = Mutex::new(None);

pub(crate) fn queue_front(dim: &str, pos: [i32; 3]) {
    FRONT.lock().unwrap().push((dim.to_owned(), pos));
}

fn lever_signal(dim: &str, pos: [i32; 3]) -> i32 {
    LEVERS.lock().unwrap().as_ref().and_then(|m| m.get(dim)).and_then(|m| m.get(&pos).copied()).unwrap_or(0)
}

fn set_lever_signal(dim: &str, pos: [i32; 3], v: i32) {
    LEVERS.lock().unwrap().get_or_insert_with(HashMap::default).entry(dim.to_owned()).or_default().insert(pos, v);
}

fn face_dir(d: mod_api::Direction) -> Dir {
    Dir::from_offset(crate::fluids::dir_vec(d)).unwrap_or(Dir::Up)
}

fn pos_of(p: mod_api::BlockPos) -> [i32; 3] {
    [p.x, p.y, p.z]
}

/// Whether the block below holds a diode (`canSupportRigidBlock`, roughly: not air, fluid or a
/// plant).
fn rigid(level: &dyn LevelHost, pos: [i32; 3]) -> bool {
    let Some(s) = level.block_state(pos) else {
        return true;
    };
    !matches!(
        level.state_block(s).unwrap_or("minecraft:air"),
        "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air" | "minecraft:water" | "minecraft:lava"
            | "minecraft:short_grass" | "minecraft:tall_grass" | "minecraft:fern" | "minecraft:snow"
    )
}

// --- Diodes and latches. ---

struct DiodePart {
    diode: Diode,
    key: BlockKey,
}

#[mod_api::horizon_part]
impl BlockPart for DiodePart {
    fn is_signal_source(&self, _level: &dyn LevelHost, event: &mut mod_api::IsSignalSourceEvent) {
        event.source = true;
    }

    fn block_signal(&self, level: &dyn LevelHost, event: &mut mod_api::BlockSignalEvent) {
        event.signal = diodes::signal(level, event.state, face_dir(event.face));
    }

    fn should_redstone_wire_connect_to(&self, level: &dyn LevelHost, event: &mut mod_api::ShouldRedstoneWireConnectToEvent) {
        event.connected = diodes::wire_connects(self.diode, diodes::facing(level, event.state), event.direction);
    }

    /// `DiodeBlock.neighborChanged`.
    fn neighbor_changed(&self, level: &mut dyn mod_api::LevelTicksHost, event: &mut mod_api::NeighborChangedEvent) {
        let pos = pos_of(event.pos);
        if !rigid(level, offset(pos, Dir::Down)) {
            UNSUPPORTED.lock().unwrap().push((event.dimension.key().id().to_owned(), pos));
            return;
        }
        diodes::check_tick(self.diode, level, pos, event.state, self.key);
    }

    fn tick_block(&self, level: &mut dyn mod_api::LevelWriteHost, event: &mut mod_api::TickBlockEvent) -> Flow {
        let pos = pos_of(event.pos);
        let Some(set) = diodes::tick(self.diode, level, pos, event.state, self.key) else {
            return Flow::Cancel;
        };
        let mut s = event.state;
        for (k, v) in set {
            if let Some(n) = level.state_with_property(s, k, if v { "true" } else { "false" }) {
                s = n;
            }
        }
        let _ = level.set_block(pos, s, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
        queue_front(event.dimension.key().id(), pos);
        Flow::Cancel
    }

    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut mod_api::UseItemOnEvent<'_>) -> Option<InteractionResult> {
        self.activated(host, event.click)
    }

    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut mod_api::UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        self.activated(host, event.click)
    }

    fn on_block_state_change(&self, level: mod_api::LevelSide, event: &mut mod_api::OnBlockStateChangeEvent) {
        placed(level, event);
    }

    fn affect_neighbors_after_removal(&self, _level: &dyn LevelHost, event: &mut mod_api::AffectNeighborsAfterRemovalEvent<'_>) {
        // `DiodeBlock.affectNeighborsAfterRemoval` → `updateNeighborsInFront`.
        if !event.moved {
            let facing = diodes::facing(_level, event.state);
            event.updates.push(NeighbourUpdate::NeighboursExcept(api(facing)));
        }
    }
}

impl DiodePart {
    /// `BrassDiodeBlock.toggle`, `ToggleLatchBlock.useItemOn` → `activated`,
    /// `PoweredLatchBlock.activated`.
    fn activated(&self, host: &mut dyn ServerHost, click: &mod_api::BlockClick<'_>) -> Option<InteractionResult> {
        if crate::wrench::sneaking(&*host, click.player_entity_id) {
            return None;
        }
        if click.stack.is_some_and(|s| s.item().id(&*host) == "create:wrench") {
            return None;
        }
        if let Some(p) = host.player(click.player)
            && p.may_build(&*host) == Some(false)
        {
            return None;
        }
        let level = host.level(click.dimension.key().id())?;
        let pos = click.pos;
        if self.diode.brass() {
            diodes::toggle_inverted(host, level, pos);
            return Some(InteractionResult::Success);
        }
        let s = level.block_state(&*host, pos)?;
        let b = |k: &str| state::prop(&*host, s, k).as_deref() == Some("true");
        if self.diode == Diode::PoweredLatch && b("powered") != b("powered_side") {
            return None;
        }
        let powering = b("powering");
        let new = state::with_bool(&*host, s, "powering", !powering)?;
        let _ = level.set_block(host, pos, new, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
        queue_front(level.dimension_id(), pos);
        let pitch = if !powering { 0.6 } else { 0.5 };
        let _ = level.play_sound(host, "minecraft:block.lever.click", pos.map(|v| f64::from(v) + 0.5), SoundSource::Blocks, 0.3, pitch);
        Some(InteractionResult::Success)
    }
}

/// `BrassDiodeBlockEntity`.
struct BrassEntity(Diode);

#[mod_api::horizon_part]
impl BlockPart for BrassEntity {}

#[mod_api::horizon_part]
impl BlockEntityPart for BrassEntity {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let dim = host.dimension().to_owned();
        let Some(level) = host.level(&dim) else {
            return;
        };
        let pos = event.pos;
        let Some(s) = level.block_state(&*host, pos) else {
            return;
        };
        let powered = state::prop(&*host, s, "powered").as_deref() == Some("true");
        let powering = state::prop(&*host, s, "powering").as_deref() == Some("true");
        let nbt = &mut event.entity.nbt;
        let before = nbt.clone();
        let max = diodes::interval(self.0, nbt);
        if nbt.get(&kw::SCROLL_VALUE.into()).is_none() {
            nbt.insert(kw::SCROLL_VALUE.into(), Tag::Int(max));
        }
        let counter = kw::get_i32(nbt, diodes::STATE).clamp(0, max.max(0) + 2);
        let (counter, set) = diodes::update_state(self.0, powered, powering, counter, max);
        nbt.insert(diodes::STATE.into(), Tag::Int(counter));
        if let Some(p) = set {
            POWERING.lock().unwrap().push((dim, pos, p));
        }
        if *nbt == before {
            *event.reply = mod_api::BlockEntityTickReply::Unchanged;
        }
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        Some(diodes::sync_tag(&event.entity.nbt))
    }
}

// --- The analog lever. ---

struct LeverPart;

#[mod_api::horizon_part]
impl BlockPart for LeverPart {
    fn state_for_placement(&self, level: &dyn LevelHost, event: &mut mod_api::StateForPlacementEvent<'_>) -> Option<Option<mod_api::BlockState>> {
        let ctx = event.context;
        // `BlockPlaceContext.getNearestLookingDirections` (the clicked face's opposite first when
        // the clicked block stays) and `FaceAttachedHorizontalDirectionalBlock`: the first that
        // has a block to hang on.
        let horizontal = crate::placement::horizontal_looking(ctx.yaw);
        let looking = Dir::nearest_looking(ctx.yaw, ctx.pitch);
        let clicked = Some(face_dir(ctx.face).opposite()).filter(|_| !ctx.replace_clicked);
        let pos = [ctx.pos.x, ctx.pos.y, ctx.pos.z];
        let holds = |d: Dir| {
            level
                .block_state(offset(pos, d))
                .and_then(|s| level.state_block(s).map(|b| !matches!(b, "minecraft:air" | "minecraft:cave_air" | "minecraft:water")))
                .unwrap_or(false)
        };
        let order = clicked.into_iter().chain([looking]).chain(Dir::ALL);
        let pick = order.clone().find(|&d| holds(d)).or_else(|| order.clone().next())?;
        let (face, facing) = lever::placement(pick, horizontal);
        let s = level.state_with_property(event.state, "face", face)?;
        let s = level.state_with_property(s, "facing", facing.name())?;
        Some(Some(s))
    }

    fn is_signal_source(&self, _level: &dyn LevelHost, event: &mut mod_api::IsSignalSourceEvent) {
        event.source = true;
    }

    /// `getSignal` on every side, `getDirectSignal` into the block it hangs on.
    fn block_signal(&self, level: &dyn LevelHost, event: &mut mod_api::BlockSignalEvent) {
        if event.direct && face_dir(event.face) != lever::connected_of(level, event.state).opposite() {
            event.signal = 0;
            return;
        }
        event.signal = lever_signal(event.dimension.key().id(), pos_of(event.pos));
    }

    /// `useWithoutItem`: one up, or one down when sneaking.
    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut mod_api::UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        lever_click(host, event.click)
    }

    /// `useItemOn` passes an empty hand on to `useWithoutItem` (the engine answers a sneaking
    /// empty-hand click here).
    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut mod_api::UseItemOnEvent<'_>) -> Option<InteractionResult> {
        if event.click.stack.is_some_and(|s| s.count() > 0) {
            return None;
        }
        lever_click(host, event.click)
    }

    /// `onRemove`: a lever giving a signal tells its neighbours it went.
    fn affect_neighbors_after_removal(&self, level: &dyn LevelHost, event: &mut mod_api::AffectNeighborsAfterRemovalEvent<'_>) {
        let dim = event.dimension.key().id().to_owned();
        let pos = pos_of(event.pos);
        if lever_signal(&dim, pos) != 0 {
            let connected = lever::connected_of(level, event.state);
            if let Some(m) = LEVERS.lock().unwrap().as_mut().and_then(|m| m.get_mut(&dim)) {
                m.remove(&pos);
            }
            LEVER_UPDATES.lock().unwrap().push((dim, pos, connected));
        }
    }
}

/// `AnalogLeverBlockEntity`.
struct LeverEntity;

#[mod_api::horizon_part]
impl BlockPart for LeverEntity {}

#[mod_api::horizon_part]
impl BlockEntityPart for LeverEntity {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    /// `tick`: `lastChange` runs down; at 0 the neighbours hear the signal (`updateOutput`).
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let dim = host.dimension().to_owned();
        let pos = event.pos;
        let nbt = &mut event.entity.nbt;
        set_lever_signal(&dim, pos, kw::get_i32(nbt, lever::STATE));
        let timer = kw::get_i32(nbt, lever::CHANGE_TIMER);
        if timer <= 0 {
            *event.reply = mod_api::BlockEntityTickReply::Unchanged;
            return;
        }
        nbt.insert(lever::CHANGE_TIMER.into(), Tag::Int(timer - 1));
        if timer == 1 {
            let Some(level) = host.level(&dim) else {
                return;
            };
            let connected = level
                .block_state(&*host, pos)
                .map(|s| {
                    let facing = state::prop(&*host, s, "facing").and_then(|f| Dir::parse(&f)).unwrap_or(Dir::North);
                    lever::connected(state::prop(&*host, s, "face").as_deref().unwrap_or("floor"), facing)
                })
                .unwrap_or(Dir::Up);
            LEVER_UPDATES.lock().unwrap().push((dim, pos, connected));
        }
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let mut tag = Compound::new();
        if let Some(v) = event.entity.nbt.get(&lever::STATE.into()) {
            tag.insert(lever::STATE.into(), v.clone());
        }
        Some(tag)
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut mod_api::BlockEntitySubmitEvent<'_>) {
        draw_lever(host, event);
    }
}

/// `AnalogLeverRenderer`: the handle, turned 0° to 90° about east with the signal, and the
/// indicator, from dark to bright red (`Color.mixColors(0x2C0300, 0xCD0000, state / 15)`).
fn draw_lever(host: &dyn ClientHost, event: &mut mod_api::BlockEntitySubmitEvent<'_>) {
    let s = kw::get_i32(&event.entity.nbt, lever::STATE) as f32;
    let face = state::prop(host, event.state, "face").unwrap_or_else(|| "floor".into());
    let facing = state::prop(host, event.state, "facing").and_then(|f| Dir::parse(&f)).unwrap_or(Dir::North);
    let draw = &mut *event.draw;
    if let Some(handle) = crate::features::shared().models.get("analog_lever_handle", Dir::Up) {
        draw.push();
        transform_face(draw, &face, facing);
        draw.rotate_about([1.0, 0.0, 0.0], s / 15.0 * 90.0, [0.5, 1.0 / 16.0, 0.5]);
        let _ = draw.terrain_model(handle, mod_api::TerrainModelOptions::default());
        draw.pop();
    }
    let t = s / 15.0;
    let mix = |a: u32, b: u32| -> u32 {
        (0..3).map(|i| {
            let (ca, cb) = ((a >> (16 - 8 * i)) & 0xFF, (b >> (16 - 8 * i)) & 0xFF);
            ((ca as f32 + (cb as f32 - ca as f32) * t).round() as u32) << (16 - 8 * i)
        }).sum()
    };
    let color = mix(0x2C0300, 0xCD0000);
    let sprite = "create:block/analog_lever";
    let face_of = |uv: [f32; 4]| Some(mod_api::CubeFace::new(sprite).with_uv(uv));
    draw.push();
    transform_face(draw, &face, facing);
    let _ = draw.cube(
        [4.99, 1.0, 3.99],
        [11.01, 2.0, 12.01],
        [None, None, face_of([2.0, 10.0, 3.0, 16.0]), face_of([11.0, 10.0, 12.0, 16.0]), face_of([3.0, 9.0, 11.02, 10.0]), face_of([3.0, 9.0, 11.02, 10.0])],
        color,
    );
    draw.pop();
}

/// `AnalogLeverRenderer.transform`: a floor lever turned by its facing, a wall or ceiling one
/// tipped over first.
fn transform_face(draw: &mut dyn mod_api::BlockEntityDrawContext, face: &str, facing: Dir) {
    let r_y = crate::redstone::link::slots::horizontal_angle(facing);
    let r_x = match face {
        "floor" => 0.0,
        "wall" => 90.0,
        _ => 180.0,
    };
    draw.rotate_about([0.0, 1.0, 0.0], r_y, [0.5, 0.5, 0.5]);
    draw.rotate_about([1.0, 0.0, 0.0], r_x, [0.5, 0.5, 0.5]);
}

// --- The contact. ---

struct ContactPart {
    key: BlockKey,
}

#[mod_api::horizon_part]
impl BlockPart for ContactPart {
    fn is_signal_source(&self, level: &dyn LevelHost, event: &mut mod_api::IsSignalSourceEvent) {
        event.source = crate::redstone::state::lprop(level, event.state, "powered").as_deref() == Some("true");
    }

    /// `getSignal`: 15 out of every side but its contact face; no strong power.
    fn block_signal(&self, level: &dyn LevelHost, event: &mut mod_api::BlockSignalEvent) {
        let facing = crate::redstone::state::lprop(level, event.state, "facing").as_deref().and_then(Dir::parse).unwrap_or(Dir::Up);
        let powered = crate::redstone::state::lprop(level, event.state, "powered").as_deref() == Some("true");
        event.signal = if !event.direct && powered && face_dir(event.face) != facing { 15 } else { 0 };
    }

    /// `shouldCheckWeakPower`: it doesn't carry a signal through.
    fn should_check_weak_power(&self, _level: &dyn LevelHost, event: &mut mod_api::ShouldCheckWeakPowerEvent) {
        event.check = false;
    }

    fn should_redstone_wire_connect_to(&self, level: &dyn LevelHost, event: &mut mod_api::ShouldRedstoneWireConnectToEvent) {
        let facing = crate::redstone::state::lprop(level, event.state, "facing").as_deref().and_then(Dir::parse).unwrap_or(Dir::Up);
        event.connected = event.direction.is_some_and(|d| facing != face_dir(d).opposite());
    }

    /// `updateShape` of the block in front: the contact checks its partner next tick.
    fn neighbor_changed(&self, level: &mut dyn mod_api::LevelTicksHost, event: &mut mod_api::NeighborChangedEvent) {
        level.schedule_block_tick(pos_of(event.pos), self.key, 1);
    }

    fn tick_block(&self, level: &mut dyn mod_api::LevelWriteHost, event: &mut mod_api::TickBlockEvent) -> Flow {
        let pos = pos_of(event.pos);
        let facing = crate::redstone::state::lprop(level, event.state, "facing").as_deref().and_then(Dir::parse).unwrap_or(Dir::Up);
        let other = offset(pos, facing);
        let valid = level.block_state(other).is_some_and(|s| {
            matches!(level.state_block(s), Some("create:redstone_contact" | "create:elevator_contact"))
                && crate::redstone::state::lprop(level, s, "facing").as_deref().and_then(Dir::parse) == Some(facing.opposite())
        });
        let powered = crate::redstone::state::lprop(level, event.state, "powered").as_deref() == Some("true");
        if powered != valid
            && let Some(s) = level.state_with_property(event.state, "powered", if valid { "true" } else { "false" })
        {
            let _ = level.set_block(pos, s, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
        }
        Flow::Cancel
    }

    fn on_block_state_change(&self, level: mod_api::LevelSide, event: &mut mod_api::OnBlockStateChangeEvent) {
        placed(level, event);
    }
}

/// A block of this module just placed (a new block, not a state change): its first look at its
/// inputs is queued.
fn placed(level: mod_api::LevelSide, event: &mod_api::OnBlockStateChangeEvent) {
    let mod_api::LevelSide::Server(level) = level else {
        return;
    };
    if event.predicted || level.state_block(event.old) == level.state_block(event.new) {
        return;
    }
    if level.state_block(event.new) != level.state_block(event.state) {
        return;
    }
    PLACED.lock().unwrap().push((event.dimension.key().id().to_owned(), pos_of(event.pos)));
}

/// `AnalogLeverBlock.useWithoutItem`: one up, or one down when sneaking.
fn lever_click(host: &mut dyn ServerHost, click: &mod_api::BlockClick<'_>) -> Option<InteractionResult> {
    let level = host.level(click.dimension.key().id())?;
    let entity = host.block_entity(level, click.pos)?;
    let nbt = entity.data(&*host).unwrap_or_default();
    let back = crate::wrench::sneaking(&*host, click.player_entity_id);
    let mut now = kw::get_i32(&nbt, lever::STATE);
    if let Some(write) = lever::change(&nbt, back) {
        now = kw::get_i32(&write, lever::STATE);
        let _ = entity.merge_data(host, write);
        set_lever_signal(level.dimension_id(), click.pos, now);
        crate::features::shared().kinetics.sync(level.dimension_id(), click.pos);
    }
    let at = click.pos.map(|v| f64::from(v) + 0.5);
    let _ = level.play_sound(host, "minecraft:block.lever.click", at, SoundSource::Blocks, 0.2, lever::pitch(now));
    Some(InteractionResult::Success)
}

// --- The level tick. ---

fn take_mine<T>(m: &Mutex<Vec<T>>, dim: &str, of: impl Fn(&T) -> &str) -> Vec<T> {
    let mut v = m.lock().unwrap();
    let (mine, rest): (Vec<T>, Vec<T>) = v.drain(..).partition(|e| of(e) == dim);
    *v = rest;
    mine
}

fn level_tick(host: &mut dyn ServerHost, level: LevelRef) {
    let dim = level.dimension_id();
    for (_, pos, p) in take_mine(&POWERING, dim, |e| &e.0) {
        let Some(s) = level.block_state(&*host, pos) else {
            continue;
        };
        if let Some(new) = state::with_bool(&*host, s, "powering", p)
            && new != s
        {
            let _ = level.set_block(host, pos, new, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
            queue_front(dim, pos);
        }
    }
    for (_, pos) in take_mine(&PLACED, dim, |e| &e.0) {
        let id = level.block(&*host, pos).map(|b| b.id(&*host));
        match id.as_deref() {
            Some("create:redstone_contact") => contact::update(host, level, pos),
            Some(_) => {
                // `setPlacedBy`: only a powered input starts the diode (its tick turns an unpowered
                // diode on unconditionally); `onPlace`: its front hears it.
                let facing = level
                    .block_state(&*host, pos)
                    .and_then(|s| state::prop(&*host, s, "facing"))
                    .and_then(|f| Dir::parse(&f))
                    .unwrap_or(Dir::North);
                let back = offset(pos, facing);
                let wire = level
                    .block_state(&*host, back)
                    .filter(|_| level.block(&*host, back).is_some_and(|b| b.id(&*host) == "minecraft:redstone_wire"))
                    .and_then(|s| state::prop(&*host, s, "power"))
                    .and_then(|p| p.parse::<i32>().ok())
                    .unwrap_or(0);
                if level.signal(&*host, back, api(facing)).unwrap_or(0) > 0 || wire > 0 {
                    let _ = level.block_tick(host, pos);
                }
                queue_front(dim, pos);
            }
            None => {}
        }
    }
    for (_, pos) in take_mine(&FRONT, dim, |e| &e.0) {
        let Some(s) = level.block_state(&*host, pos) else {
            continue;
        };
        let Some(facing) = state::prop(&*host, s, "facing").and_then(|f| Dir::parse(&f)) else {
            continue;
        };
        let front = offset(pos, facing.opposite());
        let _ = level.neighbor_changed(host, front, s);
        let _ = level.update_neighbors(host, front, s, NeighbourUpdate::NeighboursExcept(api(facing)));
    }
    for (_, pos, connected) in take_mine(&LEVER_UPDATES, dim, |e| &e.0) {
        let s = level.block_state(&*host, pos).or_else(|| host.block_state_id("create:analog_lever"));
        let Some(s) = s else {
            continue;
        };
        let _ = level.update_neighbors(host, pos, s, NeighbourUpdate::Neighbours);
        let _ = level.update_neighbors(host, offset(pos, connected.opposite()), s, NeighbourUpdate::Neighbours);
    }
    for (_, pos) in take_mine(&UNSUPPORTED, dim, |e| &e.0) {
        let id = level.block(&*host, pos).map(|b| b.id(&*host));
        if id.as_deref().and_then(|i| i.strip_prefix("create:")).and_then(Diode::of).is_some() {
            let _ = level.destroy_block(host, pos, true, None, false);
        }
    }
}

// --- The feature. ---

/// R1's logic blocks.
pub struct Logic;

pub static FEATURE: Logic = Logic;

static VALUE_BOXES: [ValueBoxes; 3] = [
    ValueBoxes { block: "create:pulse_repeater", kinds: &diodes::KINDS, slot: diodes::slot, board: diodes::board },
    ValueBoxes { block: "create:pulse_extender", kinds: &diodes::KINDS, slot: diodes::slot, board: diodes::board },
    ValueBoxes { block: "create:pulse_timer", kinds: &diodes::KINDS, slot: diodes::slot, board: diodes::board },
];

static ACTORS: [Actor; 1] = [Actor {
    block: "create:redstone_contact",
    name: "redstone_contact",
    reach: 0.65,
    tick: contact::actor_tick,
    draw: None,
}];

impl Feature for Logic {
    fn name(&self) -> &'static str {
        "redstone::logic"
    }

    fn register(&self, registrar: &mut dyn Registrar, _context: &RegistrationContext) {
        for path in diodes::PATHS {
            let diode = Diode::of(path).unwrap();
            let key = registrar.block_key(&format!("create:{path}"));
            registrar.block_part(key, DiodePart { diode, key });
            if diode.brass() {
                let ty = registrar.block_entity_type(path).blocks(&[path]).build();
                let attached = registrar.block_entity_part(&ty, BrassEntity(diode));
                debug_assert!(attached.is_ok(), "{path}: {attached:?}");
            }
        }
        let key = registrar.block_key("create:analog_lever");
        registrar.block_part(key, LeverPart);
        let ty = registrar.block_entity_type("analog_lever").blocks(&["analog_lever"]).build();
        let attached = registrar.block_entity_part(&ty, LeverEntity);
        debug_assert!(attached.is_ok(), "analog_lever: {attached:?}");
        let key = registrar.block_key("create:redstone_contact");
        registrar.block_part(key, ContactPart { key });
        let key = registrar.block_key(lamp::ID);
        registrar.block_part(key, lamp::LampPart { key });
    }

    fn level_tick(&self, host: &mut dyn ServerHost, level: LevelRef) {
        level_tick(host, level);
        lamp::level_tick(host, level);
    }

    fn wrench(&self, host: &mut dyn ServerHost, click: &mod_api::BlockClick<'_>) -> Option<InteractionResult> {
        lamp::wrench(host, click)
    }

    /// `AnalogLeverBlock.useWithoutItem` for a sneaking empty hand, which the engine doesn't
    /// pass on to the block's parts on the server.
    fn use_item_on_block(&self, host: mod_api::HostSide, event: &mut mod_api::UseItemOnBlockEvent<'_>) -> Flow {
        let mod_api::HostSide::Server(h) = host else {
            return Flow::Continue;
        };
        let click = event.click;
        if event.phase != mod_api::UsePhase::Block
            || click.hand != mod_api::Hand::Main
            || click.stack.is_some_and(|s| s.count() > 0)
            || !crate::wrench::sneaking(&*h, click.player_entity_id)
            || h.level(click.dimension.key().id())
                .and_then(|l| l.block(&*h, click.pos))
                .map(|b| b.id(&*h))
                .as_deref()
                != Some("create:analog_lever")
        {
            return Flow::Continue;
        }
        let Some(answer) = lever_click(h, click) else {
            return Flow::Continue;
        };
        *event.cancellation_result = answer;
        Flow::Cancel
    }

    fn parts(&self) -> &'static [crate::features::Part] {
        &[
            ("analog_lever_handle", "create:block/analog_lever/handle", Dir::Up),
            ("analog_lever_indicator", "create:block/analog_lever/indicator", Dir::Up),
        ]
    }

    fn value_boxes(&self) -> &'static [ValueBoxes] {
        &VALUE_BOXES
    }

    fn actors(&self) -> &'static [Actor] {
        &ACTORS
    }

    /// Create's client answers (`isClientSide → SUCCESS`) for the clicks its blocks take.
    fn client_use(&self, host: &dyn ClientHost, event: &mod_api::UseItemOnBlockEvent<'_>) -> Option<InteractionResult> {
        if event.phase != mod_api::UsePhase::Block {
            return None;
        }
        let click = event.click;
        let level = host.level(click.dimension.key().id())?;
        let id = level.block(host, click.pos)?.id(host);
        let path = id.strip_prefix("create:")?;
        let sneaking = crate::wrench::sneaking(host, click.player_entity_id);
        let wrench = click.stack.is_some_and(|s| s.item().id(host) == "create:wrench");
        let success = Some(InteractionResult::Success);
        match path {
            "analog_lever" => success,
            p if Diode::of(p).is_some() && !sneaking && !wrench => {
                if p == "powered_latch" {
                    let b = |k: &str| level.block_property(host, click.pos, k).as_deref() == Some("true");
                    if b("powered") != b("powered_side") {
                        return None;
                    }
                }
                success
            }
            _ => None,
        }
    }

    /// `AnalogLeverBlockEntity.addToGoggleTooltip`.
    fn goggles(&self) -> &'static [crate::features::Goggles] {
        &[crate::features::Goggles { path: "analog_lever", lines: lever_goggles }]
    }
}

fn lever_goggles(_host: &dyn Host, _state: mod_api::BlockState, nbt: &Compound, lines: &mut Vec<mod_api::Text>) {
    let s = kw::get_i32(nbt, lever::STATE);
    let line = mod_api::Text::translate("create.tooltip.analogStrength", vec![mod_api::Text::literal(s.to_string())]);
    lines.push(mod_api::Text::literal("    ").append(line));
}
