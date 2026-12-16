//! Create, ported to Horizon as a WebAssembly mod.
//!
//! - [`recipes`]: Create's recipe types, read by the machines.
//! - [`kinetics`]: the kinetic network (rotation, speed, stress), solved on the server.
//! - [`placement`]: how Create's blocks orient themselves when placed.
//! - [`render`]: the turning parts, drawn on the client.
//! - [`features`]: the seams later parts plug into (hooks and tables, run after the port's own).
//! - [`ui`], [`fx`], [`saved`], [`nbt_file`]: Create's screen kit, sounds and particles, world
//!   data that survives a reload, NBT files.

use std::sync::Arc;

use mod_api::{
    BlockEntityPart, BlockEntitySubmitEvent, BlockEntityTickEvent, BlockEntityTicksEvent,
    BlockEntityUpdateTagEvent, BlockPart, BlockState, ClientHost, Compound, Hooks, Host,
    HostBlockStates, HostSide, InteractionResult, LevelHost, LevelSide, LevelTickPostEvent,
    ModelBakingCompletedEvent, OnBlockStateChangeEvent, Registrar, RegistrationContext, ServerHost,
    StandaloneModelsEvent, StateForPlacementEvent, UseItemOnEvent, UseWithoutItemEvent,
};

pub mod client_use;
pub mod contraptions;
pub mod decoration;
pub mod equipment;
pub mod features;
pub mod fluids;
pub mod fx;
pub mod goggles;
pub mod kinetics;
pub mod logistics;
pub mod nbt_file;
pub mod packages;
pub mod placement;
pub mod placement_helpers;
pub mod ponder;
pub mod processing;
pub mod recipes;
pub mod redstone;
pub mod render;
pub mod render_logistics;
pub mod saved;
pub mod schematics;
pub mod trains;
pub mod ui;
pub mod viewer;
pub mod wrench;

use features::FEATURES;
use kinetics::kinds::{Generator, all_kinetic_blocks};
use kinetics::world::{self as kw, Kinetics};

/// A valve handle's ticks before it can be used again (`ValveHandleBlockEntity.cooldown`).
const VALVE_COOLDOWN: &str = "Cooldown";

/// Glued areas (super glue), by level.
pub(crate) static GLUE: std::sync::LazyLock<contraptions::glue::Glues> =
    std::sync::LazyLock::new(Default::default);

/// Players' first belt connector clicks.
static BELT_CLICKS: std::sync::LazyLock<logistics::belt::Pending> =
    std::sync::LazyLock::new(Default::default);

/// The mod's session state.
#[derive(Default)]
pub struct Mod {
    kinetics: Arc<Kinetics>,
    fluids: Arc<fluids::transport::Fluids>,
    models: Arc<render::Models>,
    book: Arc<processing::recipes::Book>,
}

/// The block behaviour of Create's blocks: placement, and for kinetic blocks, network changes
/// and the crank's turning.
struct CreateBlock {
    path: &'static str,
    placement: Option<placement::Placement>,
    kinetics: Option<Arc<Kinetics>>,
    /// The network's state, also for blocks outside it (the large wheel's structure).
    wheels: Arc<Kinetics>,
    fluids: Arc<fluids::transport::Fluids>,
}

/// Blocks a fluid pipe connects to or carries through: a change there is looked at by the pipes.
fn fluid_block(path: &str) -> bool {
    matches!(
        path,
        "fluid_pipe"
            | "encased_fluid_pipe"
            | "glass_fluid_pipe"
            | "smart_fluid_pipe"
            | "fluid_valve"
            | "mechanical_pump"
            | "fluid_tank"
            | "creative_fluid_tank"
            | "spout"
            | "item_drain"
            | "basin"
            | "hose_pulley"
    )
}

/// A fluid pipe's block entity: its state is the transport's, kept in its data for saves.
struct PipeEntity {
    fluids: Arc<fluids::transport::Fluids>,
}

#[mod_api::horizon_part]
impl BlockPart for PipeEntity {}

#[mod_api::horizon_part]
impl BlockEntityPart for PipeEntity {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let Some(level) = host.level(host.dimension()) else {
            return;
        };
        let time = level.game_time(&*host).unwrap_or(0);
        if !self.fluids.sync(
            level.dimension_id(),
            time,
            event.pos,
            &*host,
            &mut event.entity.nbt,
        ) {
            *event.reply = mod_api::BlockEntityTickReply::Unchanged;
        }
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        Some(copy_keys(&event.entity.nbt, &[logistics::filter::FILTER, decoration::bracket::BRACKET]))
    }

    /// `FluidPipeBlock.onRemove`: a bracket pops out.
    fn pre_remove_side_effects(&self, _level: &mut dyn mod_api::LevelRandomHost, event: &mut mod_api::PreRemoveSideEffectsEvent<'_>) {
        decoration::bracket::removed([event.pos.x, event.pos.y, event.pos.z], &event.entity.nbt);
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        decoration::bracket::draw(host, event);
        render_logistics::draw_filters(host, event);
        event.draw.keep();
    }
}

/// A fluid tank's (or creative tank's) block entity.
struct TankEntity {
    kinetics: Arc<Kinetics>,
    models: Arc<render::Models>,
}

#[mod_api::horizon_part]
impl BlockPart for TankEntity {}

#[mod_api::horizon_part]
impl BlockEntityPart for TankEntity {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let Some(level) = host.level(host.dimension()) else {
            return;
        };
        let changed = fluids::tank::tick(host, level, event.pos, &mut event.entity.nbt);
        let boiler = fluids::boiler::tick(host, level, event.pos, &mut event.entity.nbt);
        if boiler == Some(true) {
            self.kinetics.sync(level.dimension_id(), event.pos);
        }
        if !changed && boiler.is_none() {
            *event.reply = mod_api::BlockEntityTickReply::Unchanged;
        }
    }

    fn pre_remove_side_effects(
        &self,
        level: &mut dyn mod_api::LevelRandomHost,
        event: &mut mod_api::PreRemoveSideEffectsEvent<'_>,
    ) {
        let _ = level;
        packages::conveyor::removal_drops(level.state_block(event.state), event);
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        // No host here to read fluids by name: the parts only need where the structure is.
        let nbt = &event.entity.nbt;
        let part = fluids::tank::Part {
            pos,
            controller: fluids::get_pos(nbt, fluids::tank::CONTROLLER).unwrap_or(pos),
            width: fluids::get_int(nbt, fluids::tank::WIDTH).max(1),
            height: fluids::get_int(nbt, fluids::tank::HEIGHT).max(1),
            window: nbt.get(&fluids::tank::WINDOW.into()).is_none()
                || kw::get_bool(nbt, fluids::tank::WINDOW),
            fluid: None,
            creative: level.state_block(event.state) == Some("create:creative_fluid_tank"),
        };
        let stash = (part, nbt.get(&fluids::tank::FLUIDS.into()).cloned());
        REMOVED_TANK_DATA.lock().unwrap().push(stash);
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let mut tag = Compound::new();
        for key in [
            fluids::tank::CONTROLLER,
            fluids::tank::WIDTH,
            fluids::tank::HEIGHT,
            fluids::tank::FLUIDS,
            fluids::tank::WINDOW,
            fluids::boiler::BOILER,
        ] {
            if let Some(v) = event.entity.nbt.get(&key.into()) {
                tag.insert(key.into(), v.clone());
            }
        }
        Some(tag)
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        render::draw_tank(host, &self.models, event.pos, &event.entity.nbt, &mut *event.draw);
    }
}

struct SteamEngineEntity {
    models: Arc<render::Models>,
}

#[mod_api::horizon_part]
impl BlockPart for SteamEngineEntity {}

#[mod_api::horizon_part]
impl BlockEntityPart for SteamEngineEntity {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        if let Some(level) = host.level(host.dimension()) {
            fluids::steam::engine_tick(host, level, event.pos);
        }
        *event.reply = mod_api::BlockEntityTickReply::Unchanged;
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        fx::steam::seen_engine(host, event.pos, event.draw.animation_time());
        render::draw_steam_engine(host, &self.models, event.pos, &mut *event.draw);
    }
}

/// Belt start parts removed with what lay on the belt: dropped once the level has ticked.
/// Stacks held by removed arms and deployers, to drop where they stood.
/// Water wheels whose neighbours changed: `WaterWheelBlock.updateShape` schedules a tick that
/// rescores their flow (`determineAndApplyFlowScore`) besides the lazy tick every 60.
static WHEEL_RESCORE: std::sync::Mutex<Vec<(String, [i32; 3])>> = std::sync::Mutex::new(Vec::new());

/// The items `block_drops` adds: a shaft, a clipboard.
static DROP_KEYS: std::sync::OnceLock<[mod_api::ItemKey; 2]> = std::sync::OnceLock::new();

/// Every item stack (a compound with an `id`) under `keys` of a removed block entity's data,
/// spilled once the level has ticked (`REMOVED_STACKS`).
fn spill_removed(pos: [i32; 3], nbt: &Compound, keys: &[&str]) {
    fn collect(tag: &mod_api::Tag, out: &mut Vec<Compound>) {
        match tag {
            mod_api::Tag::Compound(c) => {
                if matches!(c.get(&"id".into()), Some(mod_api::Tag::String(_))) {
                    out.push(c.clone());
                } else {
                    for v in c.values() {
                        collect(v, out);
                    }
                }
            }
            mod_api::Tag::List(list) => list.iter().for_each(|t| collect(t, out)),
            _ => {}
        }
    }
    let mut found = Vec::new();
    for key in keys {
        if let Some(t) = nbt.get(&(*key).into()) {
            collect(t, &mut found);
        }
    }
    let mut all = REMOVED_STACKS.lock().unwrap();
    for c in found {
        let mut inv = Compound::new();
        inv.insert("Item".into(), mod_api::Tag::Compound(c));
        all.push((pos, inv));
    }
}

static REMOVED_STACKS: std::sync::Mutex<Vec<([i32; 3], Compound)>> =
    std::sync::Mutex::new(Vec::new());

static REMOVED_BELTS: std::sync::Mutex<Vec<([i32; 3], mod_api::Tag)>> =
    std::sync::Mutex::new(Vec::new());

/// Bearings removed (broken, replaced, `/setblock`): dimension and position. Their structures
/// are put back on the level's next tick (`MechanicalBearingBlockEntity.remove` disassembles).
static REMOVED_BEARINGS: std::sync::Mutex<Vec<(String, [i32; 3])>> =
    std::sync::Mutex::new(Vec::new());

/// Multiblock parts removed: dimension, block path, position.
static REMOVED_AT: std::sync::Mutex<Vec<(String, &'static str, [i32; 3])>> =
    std::sync::Mutex::new(Vec::new());

/// Removed tanks' data, with their fluid as saved.
static REMOVED_TANK_DATA: std::sync::Mutex<Vec<(fluids::tank::Part, Option<mod_api::Tag>)>> =
    std::sync::Mutex::new(Vec::new());

/// A harvester's block entity (`HarvesterBlockEntity`): it only draws the blade
/// (`HarvesterRenderer`), still while standing (`manuallyAnimatedSpeed` stays 0), rolling as it
/// moves on a structure (`HarvesterActorVisual`).
struct HarvesterEntity {
    models: Arc<render::Models>,
}

/// A ponder scene's harvester blade speed (`HarvesterBlockEntity.setAnimatedSpeed`; Create
/// keeps it in memory only, a scene's block entity copy keeps it in its data).
pub const HARVESTER_ANIMATED_SPEED: &str = "HorizonAnimatedSpeed";

#[mod_api::horizon_part]
impl BlockPart for HarvesterEntity {}

#[mod_api::horizon_part]
impl BlockEntityPart for HarvesterEntity {
    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let facing = event
            .state
            .property(&host.block_states(), "facing")
            .ok()
            .flatten()
            .and_then(kinetics::geometry::Dir::parse)
            .unwrap_or(kinetics::geometry::Dir::North);
        match contraptions::carried_by(&event.entity.nbt) {
            Some(id) => render::draw_carried_actor(
                host,
                &self.models,
                event.pos,
                id,
                contraptions::actors::Kind::Harvester,
                facing,
                &mut *event.draw,
            ),
            None => {
                // `manuallyAnimatedSpeed`, which only a ponder scene sets (`setAnimatedSpeed`):
                // the blade turns on the draw's clock (`HarvesterRenderer.transform`).
                let speed = kinetics::world::get_f32(&event.entity.nbt, HARVESTER_ANIMATED_SPEED);
                if speed == 0.0 {
                    render::draw_harvester_blade(&self.models, &mut *event.draw, facing, 0.0);
                    event.draw.keep();
                } else {
                    let angle = (event.draw.animation_time() as f32 / 20.0 * speed) % 360.0;
                    render::draw_harvester_blade(&self.models, &mut *event.draw, facing, angle);
                }
            }
        }
    }
}

/// A portable storage interface's block entity (`PortableItemInterfaceBlockEntity`).
struct PsiEntity {
    kinetics: Arc<Kinetics>,
    models: Arc<render::Models>,
}

#[mod_api::horizon_part]
impl BlockPart for PsiEntity {}

#[mod_api::horizon_part]
impl BlockEntityPart for PsiEntity {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let Some(level) = host.level(host.dimension()) else {
            return;
        };
        let (changed, sync) = contraptions::psi::tick(&*host, level, event.pos, &mut event.entity.nbt);
        if sync {
            self.kinetics.sync(level.dimension_id(), event.pos);
        }
        if !changed {
            *event.reply = mod_api::BlockEntityTickReply::Unchanged;
        }
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        Some(copy_keys(
            &event.entity.nbt,
            &[contraptions::psi::TIMER, contraptions::psi::DISTANCE, contraptions::psi::POWERED],
        ))
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let states = host.block_states();
        let facing = event
            .state
            .property(&states, "facing")
            .ok()
            .flatten()
            .and_then(kinetics::geometry::Dir::parse)
            .unwrap_or(kinetics::geometry::Dir::Up);
        // A moving interface is drawn as its movement renderer draws it.
        if let Some(id) = contraptions::carried_by(&event.entity.nbt) {
            render_logistics::front_light(host, event.pos, facing, &mut *event.draw);
            render::draw_carried_actor(
                host,
                &self.models,
                event.pos,
                id,
                contraptions::actors::Kind::Psi,
                facing,
                &mut *event.draw,
            );
            return;
        }
        let nbt = &event.entity.nbt;
        let lit = contraptions::psi::connected(kw::get_i32(nbt, contraptions::psi::TIMER));
        let progress = contraptions::psi::extension(nbt);
        render_logistics::front_light(host, event.pos, facing, &mut *event.draw);
        render::draw_psi(&self.models, &mut *event.draw, facing, lit, progress);
    }
}

/// A chassis' block entity: its range (`ScrollValue`), set on its value box.
struct ChassisEntity;

#[mod_api::horizon_part]
impl BlockPart for ChassisEntity {}

#[mod_api::horizon_part]
impl BlockEntityPart for ChassisEntity {
    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let mut tag = Compound::new();
        if let Some(v) = event.entity.nbt.get(&kw::SCROLL_VALUE.into()) {
            tag.insert(kw::SCROLL_VALUE.into(), v.clone());
        }
        Some(tag)
    }
}

/// An item vault's block entity.
struct VaultEntity;

/// Vault parts removed this tick, as their data was just before.
static REMOVED_VAULTS: std::sync::Mutex<Vec<logistics::vault::Part>> =
    std::sync::Mutex::new(Vec::new());

#[mod_api::horizon_part]
impl BlockPart for VaultEntity {}

#[mod_api::horizon_part]
impl BlockEntityPart for VaultEntity {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let Some(level) = host.level(host.dimension()) else {
            return;
        };
        if !logistics::vault::tick(&mut event.entity.nbt, level, event.pos) {
            *event.reply = mod_api::BlockEntityTickReply::Unchanged;
        }
    }

    fn pre_remove_side_effects(
        &self,
        level: &mut dyn mod_api::LevelRandomHost,
        event: &mut mod_api::PreRemoveSideEffectsEvent<'_>,
    ) {
        let along_z = level.state_property(event.state, "axis") == Some("z");
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        REMOVED_VAULTS
            .lock()
            .unwrap()
            .push(logistics::vault::removed_part(
                pos,
                &event.entity.nbt,
                along_z,
            ));
    }
}

/// The spout's block entity.
struct SpoutEntity {
    book: Arc<processing::recipes::Book>,
}

#[mod_api::horizon_part]
impl BlockPart for SpoutEntity {}

#[mod_api::horizon_part]
impl BlockEntityPart for SpoutEntity {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let Some(level) = host.level(host.dimension()) else {
            return;
        };
        if !fluids::spout::tick(host, &self.book, level, event.pos, &mut event.entity.nbt) {
            *event.reply = mod_api::BlockEntityTickReply::Unchanged;
        }
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let mut tag = Compound::new();
        for key in [fluids::spout::FLUIDS, fluids::spout::PROCESSING] {
            if let Some(v) = event.entity.nbt.get(&key.into()) {
                tag.insert(key.into(), v.clone());
            }
        }
        Some(tag)
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        render::draw_spout(host, &event.entity.nbt, &mut *event.draw);
    }
}

/// The item drain's block entity.
struct DrainEntity {
    book: Arc<processing::recipes::Book>,
}

#[mod_api::horizon_part]
impl BlockPart for DrainEntity {}

#[mod_api::horizon_part]
impl BlockEntityPart for DrainEntity {
    fn pre_remove_side_effects(
        &self,
        _level: &mut dyn mod_api::LevelRandomHost,
        event: &mut mod_api::PreRemoveSideEffectsEvent<'_>,
    ) {
        spill_removed([event.pos.x, event.pos.y, event.pos.z], &event.entity.nbt, &[fluids::drain::HELD]);
    }

    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let Some(level) = host.level(host.dimension()) else {
            return;
        };
        if !fluids::drain::tick(host, &self.book, level, event.pos, &mut event.entity.nbt) {
            *event.reply = mod_api::BlockEntityTickReply::Unchanged;
        }
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let mut tag = Compound::new();
        for key in [
            fluids::drain::FLUIDS,
            fluids::drain::HELD,
            fluids::drain::POSITION,
            fluids::drain::SIDE,
        ] {
            if let Some(v) = event.entity.nbt.get(&key.into()) {
                tag.insert(key.into(), v.clone());
            }
        }
        Some(tag)
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        render::draw_drain(host, &event.entity.nbt, &mut *event.draw);
    }
}

/// The kinetic block entity: ticking generators and machines, what clients receive, the drawing.
struct KineticEntity {
    kinetics: Arc<Kinetics>,
    fluids: Arc<fluids::transport::Fluids>,
    models: Arc<render::Models>,
    book: Arc<processing::recipes::Book>,
    fans: Arc<processing::fan::Timers>,
}

/// The depot's block entity: items landing on it, what clients receive and the items drawn on it.
struct DepotEntity {
    kinetics: Arc<Kinetics>,
}

/// Blocks with item slots: the depot's display follows its contents.
struct DepotBlock {
    slots: usize,
}

/// The chute's block entity: the falling stack, what clients receive and the item drawn.
struct ChuteEntity {
    kinetics: Arc<Kinetics>,
}

#[mod_api::horizon_part]
impl BlockPart for ChuteEntity {}

#[mod_api::horizon_part]
impl BlockEntityPart for ChuteEntity {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let Some(level) = host.level(host.dimension()) else {
            return;
        };
        let before = (event.entity.items.clone(), event.entity.nbt.clone());
        let entity = &mut *event.entity;
        let changed =
            logistics::chute::tick(host, level, event.pos, &mut entity.items, &mut entity.nbt);
        let had = before.0.first().cloned().flatten().is_some();
        let has = entity.items.first().cloned().flatten().is_some();
        if had != has {
            let display = processing::items::display(&*host, &entity.items);
            entity
                .nbt
                .insert(processing::items::DISPLAY.into(), display);
        }
        if changed {
            self.kinetics.sync(level.dimension_id(), event.pos);
        }
        if !changed || (before.0 == event.entity.items && before.1 == event.entity.nbt) {
            *event.reply = mod_api::BlockEntityTickReply::Unchanged;
        }
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let mut tag = Compound::new();
        for key in [
            processing::items::DISPLAY,
            logistics::chute::POSITION,
            logistics::filter::FILTER,
            logistics::filter::AMOUNT,
            logistics::filter::UP_TO,
        ] {
            if let Some(v) = event.entity.nbt.get(&key.into()) {
                tag.insert(key.into(), v.clone());
            }
        }
        Some(tag)
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        render::draw_chute(host, &event.entity.nbt, &mut *event.draw);
        render_logistics::draw_filters(host, event);
    }
}

/// The funnel's block entity: extracting from or collecting into the inventory behind it.
struct FunnelEntity {
    models: Arc<render::Models>,
}

#[mod_api::horizon_part]
impl BlockPart for FunnelEntity {}

#[mod_api::horizon_part]
impl BlockEntityPart for FunnelEntity {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let Some(level) = host.level(host.dimension()) else {
            return;
        };
        if !logistics::funnel::tick(host, level, event.pos, &mut event.entity.nbt) {
            *event.reply = mod_api::BlockEntityTickReply::Unchanged;
        }
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        Some(copy_keys(
            &event.entity.nbt,
            &[
                logistics::filter::FILTER,
                logistics::filter::AMOUNT,
                logistics::filter::UP_TO,
                logistics::funnel_flap::FLAP,
                logistics::funnel_flap::INWARD,
            ],
        ))
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        render_logistics::draw_filters(host, event);
        let flap =
            logistics::funnel_flap::draw(host, &self.models, event.state, &event.entity.nbt, &mut *event.draw);
        if !flap {
            event.draw.keep();
        }
    }
}

/// The keys of `nbt` clients are sent.
fn copy_keys(nbt: &Compound, keys: &[&str]) -> Compound {
    let mut tag = Compound::new();
    for key in keys {
        if let Some(v) = nbt.get(&(*key).into()) {
            tag.insert((*key).into(), v.clone());
        }
    }
    tag
}

/// A brass tunnel's block entity: the stack it hands out.
struct BrassTunnelEntity;

#[mod_api::horizon_part]
impl BlockPart for BrassTunnelEntity {}

#[mod_api::horizon_part]
impl BlockEntityPart for BrassTunnelEntity {
    fn pre_remove_side_effects(
        &self,
        _level: &mut dyn mod_api::LevelRandomHost,
        event: &mut mod_api::PreRemoveSideEffectsEvent<'_>,
    ) {
        spill_removed([event.pos.x, event.pos.y, event.pos.z], &event.entity.nbt, &[logistics::brass_tunnel::STACK]);
    }

    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let Some(level) = host.level(host.dimension()) else {
            return;
        };
        if !logistics::brass_tunnel::tick(host, level, event.pos, &mut event.entity.nbt) {
            *event.reply = mod_api::BlockEntityTickReply::Unchanged;
        }
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        Some(copy_keys(&event.entity.nbt, &["Filters", kw::SCROLL_VALUE]))
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        render_logistics::draw_filters(host, event);
        event.draw.keep();
    }
}

/// The basin's and the blaze burner's block entity.
struct BasinEntity {
    kinetics: Arc<Kinetics>,
    models: Arc<render::Models>,
}

#[mod_api::horizon_part]
impl BlockPart for CreateBlock {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let placed = FEATURES
            .iter()
            .find_map(|f| f.state_for_placement(level, event))
            .or_else(|| placement::rule_for(self.path, self.placement).and_then(|rule| placement::place(level, event, rule)));
        placement::with_water(level, event, placed)
    }

    fn on_block_state_change(&self, level: LevelSide, event: &mut OnBlockStateChangeEvent) {
        if event.predicted || !matches!(level, LevelSide::Server(_)) {
            return;
        }
        if matches!(
            self.path,
            "clutch"
                | "gearshift"
                | "adjustable_chain_gearshift"
                | "sequenced_gearshift"
                | "smart_chute"
                | "andesite_funnel"
                | "brass_funnel"
                | "andesite_belt_funnel"
                | "brass_belt_funnel"
        ) && event.state == event.new
        {
            // `getStateForPlacement`: placed powered when it has a signal.
            self.wheels.redstone_changed(
                event.dimension.key().id(),
                [event.pos.x, event.pos.y, event.pos.z],
            );
        }
        if matches!(
            self.path,
            "large_water_wheel" | "water_wheel_structure" | "belt"
        ) {
            self.wheels.wheel_changed(
                event.dimension.key().id(),
                [event.pos.x, event.pos.y, event.pos.z],
                event.old,
                event.new,
            );
        }
        if fluid_block(self.path) {
            let dim = event.dimension.key().id();
            let pos = [event.pos.x, event.pos.y, event.pos.z];
            self.fluids.changed(dim, pos);
            for d in fluids::DIRECTIONS {
                self.fluids.changed(dim, fluids::offset(pos, d));
            }
        }
        let Some(kinetics) = &self.kinetics else {
            return;
        };
        kinetics.changed(
            event.dimension.key().id(),
            [event.pos.x, event.pos.y, event.pos.z],
        );
    }

    /// `onRemove` of a multiblock part, for removals that skip block entity side effects
    /// (`/setblock`): its structure splits once the level has ticked.
    fn has_analog_output(&self, _level: &dyn mod_api::LevelHost, event: &mut mod_api::HasAnalogOutputEvent) {
        if matches!(self.path, "speedometer" | "stressometer" | "sequenced_gearshift") {
            event.output = true;
        }
    }

    /// `GaugeBlock.getAnalogOutputSignal`.
    fn analog_output(&self, _level: &dyn mod_api::LevelHost, event: &mut mod_api::AnalogOutputEvent) {
        if matches!(self.path, "speedometer" | "stressometer") {
            let p = [event.pos.x, event.pos.y, event.pos.z];
            event.output = goggles::GAUGE_SIGNALS
                .lock()
                .unwrap()
                .as_ref()
                .and_then(|m| m.get(&p).copied())
                .unwrap_or(0);
        }
        // `SequencedGearshiftBlock.getAnalogOutputSignal`: its `state` (read from the state's
        // string: the signal hooks' level can't read properties).
        if self.path == "sequenced_gearshift"
            && let Some(full) = _level.state_string(event.state)
        {
            event.output = full
                .split(['[', ',', ']'])
                .find_map(|kv| kv.strip_prefix("state="))
                .and_then(|v| v.parse().ok())
                .unwrap_or(0);
        }
    }

    fn affect_neighbors_after_removal(
        &self,
        _level: &dyn mod_api::LevelHost,
        event: &mut mod_api::AffectNeighborsAfterRemovalEvent<'_>,
    ) {
        if matches!(self.path, "mechanical_bearing" | "windmill_bearing") {
            REMOVED_BEARINGS.lock().unwrap().push((
                event.dimension.key().id().to_owned(),
                [event.pos.x, event.pos.y, event.pos.z],
            ));
        }
        if matches!(
            self.path,
            "item_vault" | "fluid_tank" | "creative_fluid_tank" | "crushing_wheel"
        ) && !event.moved
        {
            REMOVED_AT.lock().unwrap().push((
                event.dimension.key().id().to_owned(),
                self.path,
                [event.pos.x, event.pos.y, event.pos.z],
            ));
        }
    }

    fn neighbor_changed(
        &self,
        _level: &mut dyn mod_api::LevelTicksHost,
        event: &mut mod_api::NeighborChangedEvent,
    ) {
        if matches!(
            self.path,
            "clutch"
                | "gearshift"
                | "encased_chain_drive"
                | "adjustable_chain_gearshift"
                | "sequenced_gearshift"
                | "smart_chute"
                | "andesite_funnel"
                | "brass_funnel"
                | "andesite_belt_funnel"
                | "brass_belt_funnel"
        ) {
            self.wheels.redstone_changed(
                event.dimension.key().id(),
                [event.pos.x, event.pos.y, event.pos.z],
            );
        }
        if matches!(self.path, "water_wheel" | "large_water_wheel") {
            WHEEL_RESCORE.lock().unwrap().push((
                event.dimension.key().id().to_owned(),
                [event.pos.x, event.pos.y, event.pos.z],
            ));
        }
        // `ArmBlock`/`DeployerBlock.neighborChanged`: `redstoneUpdate` on the next tick.
        if matches!(self.path, "mechanical_arm" | "deployer") {
            logistics::redstone_changed(
                event.dimension.key().id(),
                [event.pos.x, event.pos.y, event.pos.z],
            );
        }
        // `FluidPropagator.validateNeighbourChange`: not for other pipes, pumps or fluids.
        if matches!(
            self.path,
            "fluid_pipe"
                | "encased_fluid_pipe"
                | "glass_fluid_pipe"
                | "smart_fluid_pipe"
                | "fluid_valve"
        ) {
            let changed = _level
                .block_state_default(event.changed)
                .and_then(|s| _level.state_block(s))
                .unwrap_or("")
                .to_owned();
            let ignored = changed.starts_with("create:")
                && fluid_block(changed.trim_start_matches("create:"))
                && !matches!(
                    changed.as_str(),
                    "create:fluid_tank"
                        | "create:creative_fluid_tank"
                        | "create:spout"
                        | "create:item_drain"
                        | "create:basin"
                )
                || matches!(
                    changed.as_str(),
                    "minecraft:water" | "minecraft:lava" | "create:chocolate" | "create:honey"
                );
            if !ignored {
                self.fluids.changed(
                    event.dimension.key().id(),
                    [event.pos.x, event.pos.y, event.pos.z],
                );
            }
        }
    }

    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        if self.path == "hand_crank" {
            return self.crank(host, event.click);
        }
        if self.path == "mechanical_crafter"
            && let Some(result) = processing::crafter::on_use(host, event.click)
        {
            self.wheels.sync(event.click.dimension.key().id(), event.click.pos);
            return Some(result);
        }
        if self.path == "deployer"
            && let Some(result) = logistics::deployer::on_use(host, event.click)
        {
            return Some(result);
        }
        if self.path == "belt"
            && let Some(level) = host.level(event.click.dimension.key().id())
        {
            let held = event.click.stack.map(|s| s.item().id(&*host));
            let cased = level.block_property(&*host, event.click.pos, "casing").as_deref() == Some("true");
            let casing = match held.as_deref() {
                Some("create:andesite_casing") => Some(Some("ANDESITE")),
                Some("create:brass_casing") => Some(Some("BRASS")),
                Some("create:wrench") if cased => Some(None),
                _ => None,
            };
            if let Some(c) = casing
                && logistics::belt::set_casing(host, level, event.click.pos, c)
            {
                self.wheels.sync(level.dimension_id(), event.click.pos);
                return Some(InteractionResult::Success);
            }
        }
        if let Some(result) = self.chassis_glue(host, event.click) {
            return Some(result);
        }
        if let Some(result) = wrench::on_use(host, event.click) {
            return Some(result);
        }
        if let Some(result) = encase(host, self.path, event.click) {
            self.wheels.changed(event.click.dimension.key().id(), event.click.pos);
            return Some(result);
        }
        let drain = self.path == "item_drain";
        fluids::drain::ALLOW_INSERTION.store(drain, std::sync::atomic::Ordering::Relaxed);
        let exchanged = if matches!(
            self.path,
            "fluid_tank" | "creative_fluid_tank" | "basin" | "spout" | "item_drain" | "hose_pulley"
        ) && let Some(level) = host.level(event.click.dimension.key().id())
            && let Some(player) = host.player(event.click.player)
        {
            mod_api::fluid_util::interact_with_fluid_handler(
                host,
                player,
                event.click.hand,
                level,
                event.click.pos,
                fluids::DIRECTIONS
                    .into_iter()
                    .find(|d| fluids::dir_vec(*d) == event.click.hit.face),
            )
        } else {
            false
        };
        fluids::drain::ALLOW_INSERTION.store(false, std::sync::atomic::Ordering::Relaxed);
        if exchanged {
            return Some(InteractionResult::Success);
        }
        if let Some(result) = self.take_held(host, event.click) {
            return Some(result);
        }
        match self.path {
            "depot" => processing::depot::on_use(host, event.click),
            "basin" => processing::basin::on_use(host, event.click),
            "blaze_burner" => processing::burner::on_use(host, event.click),
            "shaft" => logistics::belt::connector_click(host, &BELT_CLICKS, event.click),
            _ => None,
        }
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        if self.path == "mechanical_crafter"
            && let Some(result) = processing::crafter::on_use(host, event.click)
        {
            self.wheels.sync(event.click.dimension.key().id(), event.click.pos);
            return Some(result);
        }
        if self.path == "item_drain" {
            let level = host.level(event.click.dimension.key().id())?;
            let entity = host.block_entity(level, event.click.pos)?;
            let mut data = entity.data(&*host)?;
            let taken = fluids::drain::take_held(&*host, &mut data)?;
            let _ = entity.merge_data(host, data);
            if let Some(player) = host.player(event.click.player) {
                let _ = player.give_stack(host, taken);
            }
            return Some(InteractionResult::Success);
        }
        if let Some(result) = self.chassis_glue(host, event.click) {
            return Some(result);
        }
        // `MechanicalBearingBlock`/`WindmillBearingBlock.useItemOn` act on an empty hand only
        // (`stack.isEmpty()`); vanilla calls `useWithoutItem` with whatever the hand holds, so a
        // block held goes on to be placed against the bearing.
        let empty_hand = event.click.stack.is_none_or(|s| s.count() == 0);
        if matches!(self.path, "mechanical_bearing" | "windmill_bearing" | "clockwork_bearing") && !empty_hand {
            return None;
        }
        if self.path == "clockwork_bearing" {
            // `ClockworkBearingBlock.useItemOn` with an empty hand (not sneaking).
            if wrench::sneaking(&*host, event.click.player_entity_id) {
                return None;
            }
            let level = host.level(event.click.dimension.key().id())?;
            let entity = host.block_entity(level, event.click.pos)?;
            let mut data = Compound::new();
            contraptions::clockwork::use_clockwork(&mut data);
            let _ = entity.merge_data(host, data);
            return Some(InteractionResult::Success);
        }
        if self.path == "mechanical_bearing" {
            // `MechanicalBearingBlock.useItemOn` with an empty hand (not sneaking).
            let sneaking = wrench::sneaking(&*host, event.click.player_entity_id);
            if sneaking {
                return None;
            }
            let level = host.level(event.click.dimension.key().id())?;
            let entity = host.block_entity(level, event.click.pos)?;
            let mut data = Compound::new();
            contraptions::bearing::use_mechanical(&mut data);
            let _ = entity.merge_data(host, data);
            return Some(InteractionResult::Success);
        }
        if self.path == "windmill_bearing" {
            // `WindmillBearingBlock.useWithoutItem`: toggles the next tick.
            let level = host.level(event.click.dimension.key().id())?;
            let entity = host.block_entity(level, event.click.pos)?;
            let mut data = Compound::new();
            contraptions::bearing::use_windmill(&mut data);
            let _ = entity.merge_data(host, data);
            return Some(InteractionResult::Success);
        }
        if let Some(result) = self.take_held(host, event.click) {
            return Some(result);
        }
        match self.path {
            "depot" => return processing::depot::on_use(host, event.click),
            "millstone" => return processing::millstone::on_use(host, event.click),
            "basin" => return processing::basin::on_use(host, event.click),
            _ => {}
        }
        self.crank(host, event.click)
    }
}

/// `EncasedBlock.handleEncasing` from `ShaftBlock`/`CogWheelBlock.useItemOn`: a casing used on a
/// shaft or cogwheel (not sneaking) encases it, an encased cogwheel keeping a shaft on the sides
/// where a neighbour has one towards it (`EncasedCogwheelBlock.handleEncasing`).
fn encase(
    host: &mut dyn ServerHost,
    path: &str,
    click: &mod_api::BlockClick<'_>,
) -> Option<InteractionResult> {
    let casing = match click.stack.map(|s| s.item().id(&*host)).as_deref() {
        Some("create:andesite_casing") => "andesite",
        Some("create:brass_casing") => "brass",
        _ => return None,
    };
    let encased = match path {
        "shaft" => "encased_shaft",
        "cogwheel" => "encased_cogwheel",
        "large_cogwheel" => "encased_large_cogwheel",
        _ => return None,
    };
    if wrench::sneaking(&*host, click.player_entity_id) {
        return None;
    }
    let level = host.level(click.dimension.key().id())?;
    let axis = level.block_property(&*host, click.pos, "axis")?;
    let mut props = format!("axis={axis}");
    if path != "shaft" {
        let a = kinetics::geometry::Axis::parse(&axis)?;
        for (positive, key) in [(true, "top_shaft"), (false, "bottom_shaft")] {
            let d = kinetics::geometry::Dir::of(a, positive);
            let at = kinetics::geometry::add(click.pos, d.normal());
            let shaft = level
                .block_state(&*host, at)
                .and_then(|s| kinetics::world::describe_state(&*host, s))
                .is_some_and(|desc| desc.has_shaft(d.opposite()));
            props.push_str(&format!(",{key}={shaft}"));
        }
    }
    let state = host.block_state_id(&format!("create:{casing}_{encased}[{props}]"))?;
    level
        .set_block(
            host,
            click.pos,
            state,
            mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS,
        )
        .ok()?;
    Some(InteractionResult::Success)
}

impl CreateBlock {
    /// `AbstractChassisBlock.useItemOn`: slime balls or super glue make the clicked face sticky
    /// (all of them when it already is); sneaking with an empty hand takes the slime off.
    fn chassis_glue(
        &self,
        host: &mut dyn ServerHost,
        click: &mod_api::BlockClick<'_>,
    ) -> Option<InteractionResult> {
        if !matches!(
            self.path,
            "linear_chassis" | "secondary_linear_chassis" | "radial_chassis"
        ) {
            return None;
        }
        let held = click.stack.map(|s| s.item().id(&*host));
        let slime = matches!(
            held.as_deref(),
            Some("minecraft:slime_ball" | "create:super_glue")
        );
        let sneaking = wrench::sneaking(&*host, click.player_entity_id);
        if !slime && (held.is_some() || !sneaking) {
            return None;
        }
        let level = host.level(click.dimension.key().id())?;
        let face = kinetics::geometry::Dir::from_offset(click.hit.face)?;
        let changes = contraptions::chassis::glue_click(&*host, level, click.pos, face, slime)?;
        for (key, on) in changes {
            kw::set_property(host, level, click.pos, key, if on { "true" } else { "false" });
        }
        let _ = level.play_sound(
            host,
            "create:slime_added",
            [click.pos[0] as f64 + 0.5, click.pos[1] as f64 + 0.5, click.pos[2] as f64 + 0.5],
            mod_api::SoundSource::Blocks,
            0.5,
            1.0,
        );
        Some(InteractionResult::Success)
    }

    /// `ArmBlock.useItemOn`, `DeployerBlock.useItemOn` with an empty hand: the held item goes to
    /// the player.
    fn take_held(
        &self,
        host: &mut dyn ServerHost,
        click: &mod_api::BlockClick<'_>,
    ) -> Option<InteractionResult> {
        if self.path == "deployer" {
            return logistics::deployer::on_use(host, click);
        }
        if self.path != "mechanical_arm" {
            return None;
        }
        let level = host.level(click.dimension.key().id())?;
        let entity = host.block_entity(level, click.pos)?;
        let mut data = entity.data(&*host)?;
        let taken = logistics::arm::take_held(&*host, &mut data)?;
        let _ = entity.merge_data(host, data);
        self.wheels.sync(level.dimension_id(), click.pos);
        if let Some(player) = host.player(click.player) {
            let _ = player.give_stack(host, taken);
        }
        Some(InteractionResult::Success)
    }

    /// `HandCrankBlock.useItemOn` (any hand, any item, an empty one too): `turn(isShiftKeyDown)`
    /// and `crankHungerMultiplier` (0.01) times 32 rpm of exhaustion.
    fn crank(
        &self,
        host: &mut dyn ServerHost,
        click: &mod_api::BlockClick<'_>,
    ) -> Option<InteractionResult> {
        let kinetics = self.kinetics.as_ref()?;
        if !matches!(self.path, "hand_crank") && !self.path.ends_with("valve_handle") {
            return None;
        }
        let level = host.level(click.dimension.key().id())?;
        let pos = click.pos;
        let entity = host.block_entity(level, pos)?;
        let old = entity.data(&*host).unwrap_or_default();
        let backwards = wrench::sneaking(&*host, click.player_entity_id);
        let mut data = Compound::new();
        let mut in_use = 10;
        if self.path.ends_with("valve_handle") {
            // `ValveHandleBlockEntity.activate`: not while driven, used or cooling down; it
            // turns 45 degrees at 32 rpm (overshooting by 2 ticks), then cools down 4 ticks.
            if kw::get_f32(&old, kw::THEORETICAL) != 0.0 && kw::get_i32(&old, kw::IN_USE) == 0
                || kw::get_i32(&old, kw::IN_USE) > 0
                || kw::get_i32(&old, VALVE_COOLDOWN) > 0
            {
                return Some(InteractionResult::Pass);
            }
            in_use = (45.0f32 / (32.0 * 0.3)).ceil() as i32 + 2;
            data.insert(VALVE_COOLDOWN.into(), mod_api::Tag::Int(4));
        }
        data.insert(kw::IN_USE.into(), mod_api::Tag::Int(in_use));
        data.insert(kw::BACKWARDS.into(), kw::bool_tag(backwards));
        let _ = entity.merge_data(host, data);
        // `turn`: a crank that starts turning (or turns another way) changes its network.
        if kw::get_i32(&old, kw::IN_USE) == 0 || kw::get_bool(&old, kw::BACKWARDS) != backwards {
            kinetics.changed(click.dimension.key().id(), pos);
        }
        if let Some(player) = host.player(click.player) {
            let _ = player.add_exhaustion(host, 32.0 * 0.01);
        }
        Some(InteractionResult::Success)
    }
}

#[mod_api::horizon_part]
impl BlockPart for KineticEntity {}

/// The Create path of a state's block (`crushing_wheel`).
fn path_of(host: &dyn Host, state: BlockState) -> Option<&'static str> {
    let states = host.block_states();
    let name = mod_api::BlockMetadata::name(&states, state.block()).ok()?;
    all_kinetic_blocks()
        .iter()
        .copied()
        .find(|p| name.strip_prefix("create:") == Some(*p))
}

#[mod_api::horizon_part]
impl BlockEntityPart for KineticEntity {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        let path = kw::create_path(event.block).unwrap_or("");
        if matches!(
            path,
            "hand_crank"
                | "water_wheel"
                | "large_water_wheel"
                | "mechanical_press"
                | "millstone"
                | "mechanical_mixer"
                | "encased_fan"
                | "belt"
                | "crushing_wheel"
                | "mechanical_pump"
                | "mechanical_saw"
                | "mechanical_drill"
                | "gantry_carriage"
                | "mechanical_bearing"
                | "windmill_bearing"
                | "clockwork_bearing"
                | "mechanical_piston"
                | "sticky_mechanical_piston"
                | "rope_pulley"
                | "hose_pulley"
                | "powered_shaft"
                | "mechanical_arm"
                | "deployer"
                | "fluid_valve"
                | "turntable"
                | "mechanical_crafter"
                | "speedometer"
                | "stressometer"
        ) || path.ends_with("valve_handle")
            || features::kinetic_block(path).is_some_and(|k| k.ticks)
        {
            event.ticks = true;
        }
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let Some(level) = host.level(host.dimension()) else {
            return;
        };
        let pos = event.pos;
        let Some(state) = level.block_state(&*host, pos) else {
            return;
        };
        let Some(desc) = kw::describe_state(&*host, state) else {
            return;
        };
        // A feature's kinetic block ticks by its own rules.
        if let Some(k) = path_of(&*host, state).and_then(features::kinetic_block) {
            match k.tick {
                Some(tick) => tick(host, event),
                None => *event.reply = mod_api::BlockEntityTickReply::Unchanged,
            }
            return;
        }
        if path_of(&*host, state) == Some("mechanical_crafter") {
            let time = level.game_time(&*host).unwrap_or(0);
            if processing::crafter::tick(host, level, pos, &mut event.entity.nbt, time) {
                self.kinetics.sync(level.dimension_id(), pos);
            } else {
                *event.reply = mod_api::BlockEntityTickReply::Unchanged;
            }
            return;
        }
        if let Some(gauge @ ("speedometer" | "stressometer")) = path_of(&*host, state) {
            // `GaugeBlock.getAnalogOutputSignal` reads the dial: refresh the comparators' copy from
            // the saved data (a reload starts it empty) and tell them when it moves.
            let nbt = &event.entity.nbt;
            let signal = goggles::gauge_signal(
                gauge == "stressometer",
                kw::get_f32(nbt, kw::SPEED),
                kw::get_f32(nbt, kw::STRESS),
                kw::get_f32(nbt, kw::CAPACITY),
                kw::get_bool(nbt, kw::OVERSTRESSED),
            );
            let old = goggles::GAUGE_SIGNALS
                .lock()
                .unwrap()
                .get_or_insert_with(Default::default)
                .insert(pos, signal);
            if old != Some(signal) {
                let _ = level.update_neighbors(host, pos, state, mod_api::NeighbourUpdate::OutputSignal);
            }
            *event.reply = mod_api::BlockEntityTickReply::Unchanged;
            return;
        }
        if path_of(&*host, state) == Some("turntable") {
            kinetics::turntable::tick(host, level, pos, kw::get_f32(&event.entity.nbt, kw::SPEED));
            *event.reply = mod_api::BlockEntityTickReply::Unchanged;
            return;
        }
        if path_of(&*host, state) == Some("fluid_valve") {
            // `FluidValveBlockEntity.tick`: its pipe, then the pointer chasing open (turning
            // forwards) or shut at `|rpm| / 320` a tick; the state follows at either end.
            let time = level.game_time(&*host).unwrap_or(0);
            let pipe = self.fluids.sync(level.dimension_id(), time, pos, &*host, &mut event.entity.nbt);
            let speed = kw::get_f32(&event.entity.nbt, kw::SPEED);
            let (value, moved) = fluids::pipes::valve_pointer(&mut event.entity.nbt, speed);
            let open = level.block_property(&*host, pos, "enabled").as_deref() == Some("true");
            if open && value == 0.0 {
                self.kinetics.set_property_later(level.dimension_id(), pos, "enabled", "false");
            } else if !open && value == 1.0 {
                self.kinetics.set_property_later(level.dimension_id(), pos, "enabled", "true");
            }
            if !pipe && !moved {
                *event.reply = mod_api::BlockEntityTickReply::Unchanged;
            }
            return;
        }
        match desc.look {
            kinetics::kinds::Look::Pump => {
                let time = level.game_time(&*host).unwrap_or(0);
                if !self.fluids.sync(
                    level.dimension_id(),
                    time,
                    pos,
                    &*host,
                    &mut event.entity.nbt,
                ) {
                    *event.reply = mod_api::BlockEntityTickReply::Unchanged;
                }
                return;
            }
            kinetics::kinds::Look::Press => {
                let out =
                    processing::press::tick(host, &self.book, level, pos, &mut event.entity.nbt);
                if out.sync {
                    self.kinetics.sync(level.dimension_id(), pos);
                }
                if !out.changed {
                    *event.reply = mod_api::BlockEntityTickReply::Unchanged;
                }
                return;
            }
            kinetics::kinds::Look::Bearing => {
                let windmill = matches!(desc.generator, Generator::Windmill);
                let glue = GLUE.of(&*host, level.dimension_id());
                let out = contraptions::bearing::tick(
                    host,
                    level,
                    pos,
                    &mut event.entity.nbt,
                    windmill,
                    &glue,
                );
                if out.toggled || out.sync {
                    self.kinetics.sync(level.dimension_id(), pos);
                }
                if out.toggled {
                    if windmill {
                        self.kinetics.changed(level.dimension_id(), pos);
                    }
                }
                if !out.changed {
                    *event.reply = mod_api::BlockEntityTickReply::Unchanged;
                }
                return;
            }
            kinetics::kinds::Look::Clockwork => {
                let glue = GLUE.of(&*host, level.dimension_id());
                let out =
                    contraptions::clockwork::tick(host, level, pos, &mut event.entity.nbt, &glue);
                if out.sync {
                    self.kinetics.sync(level.dimension_id(), pos);
                }
                if !out.changed {
                    *event.reply = mod_api::BlockEntityTickReply::Unchanged;
                }
                return;
            }
            kinetics::kinds::Look::Piston => {
                let glue = GLUE.of(&*host, level.dimension_id());
                let out =
                    contraptions::piston::tick(host, level, pos, &mut event.entity.nbt, &glue);
                if out.sync {
                    self.kinetics.sync(level.dimension_id(), pos);
                }
                if !out.changed {
                    *event.reply = mod_api::BlockEntityTickReply::Unchanged;
                }
                return;
            }
            kinetics::kinds::Look::Arm => {
                let speed = kw::get_f32(&event.entity.nbt, kw::SPEED);
                let out = logistics::arm::tick(host, level, pos, speed, &mut event.entity.nbt);
                for p in out.sync {
                    self.kinetics.sync(level.dimension_id(), p);
                }
                if out.send {
                    self.kinetics.sync(level.dimension_id(), pos);
                }
                if !out.changed {
                    *event.reply = mod_api::BlockEntityTickReply::Unchanged;
                }
                return;
            }
            kinetics::kinds::Look::Deployer => {
                let speed = kw::get_f32(&event.entity.nbt, kw::SPEED);
                let out = logistics::deployer::tick(
                    host,
                    &self.book,
                    level,
                    pos,
                    speed,
                    &mut event.entity.nbt,
                );
                for p in out.sync {
                    self.kinetics.sync(level.dimension_id(), p);
                }
                if out.changed {
                    self.kinetics.sync(level.dimension_id(), pos);
                } else {
                    *event.reply = mod_api::BlockEntityTickReply::Unchanged;
                }
                return;
            }
            kinetics::kinds::Look::Pulley => {
                let glue = GLUE.of(&*host, level.dimension_id());
                // The level's bottom: the overworld's, else 0.
                let min_y = if level.dimension_id() == "minecraft:overworld" {
                    -64
                } else {
                    0
                };
                let out = contraptions::pulley::tick(
                    host,
                    level,
                    pos,
                    min_y,
                    &mut event.entity.nbt,
                    &glue,
                );
                if out.sync {
                    self.kinetics.sync(level.dimension_id(), pos);
                }
                if !out.changed {
                    *event.reply = mod_api::BlockEntityTickReply::Unchanged;
                }
                return;
            }
            kinetics::kinds::Look::Belt => {
                *event.reply = mod_api::BlockEntityTickReply::Unchanged;
                let start = level.block_property(&*host, pos, "part").as_deref() == Some("start");
                if !start {
                    return;
                }
                let speed = kw::get_f32(&event.entity.nbt, kw::SPEED);
                if logistics::belt::tick(host, &self.book, level, pos, speed, &mut event.entity.nbt)
                {
                    *event.reply = mod_api::BlockEntityTickReply::default();
                    self.kinetics.sync(level.dimension_id(), pos);
                }
                return;
            }
            kinetics::kinds::Look::Fan => {
                *event.reply = mod_api::BlockEntityTickReply::Unchanged;
                let time = level.game_time(&*host).unwrap_or(0);
                let process = time % processing::fan::STEP as i64 == 0;
                let speed = kw::get_f32(&event.entity.nbt, kw::SPEED);
                let facing = level
                    .block_property(&*host, pos, "facing")
                    .and_then(|f| kinetics::geometry::Dir::parse(&f))
                    .unwrap_or(kinetics::geometry::Dir::Up);
                let air = processing::fan::tick(
                    host, &self.book, &self.fans, level, pos, facing, speed, process,
                );
                // The current, for the client's air stream (`fx::air_flow`).
                let changed = match air {
                    Some((pushing, kinds)) => fx::air_flow::store(&mut event.entity.nbt, pushing, &kinds),
                    None => fx::air_flow::clear(&mut event.entity.nbt),
                };
                if changed {
                    *event.reply = mod_api::BlockEntityTickReply::default();
                    self.kinetics.sync(level.dimension_id(), pos);
                }
                return;
            }
            kinetics::kinds::Look::Mixer => {
                let out =
                    processing::mixer::tick(host, &self.book, level, pos, &mut event.entity.nbt);
                if out.sync {
                    self.kinetics.sync(level.dimension_id(), pos);
                }
                if !out.changed {
                    *event.reply = mod_api::BlockEntityTickReply::Unchanged;
                }
                return;
            }
            kinetics::kinds::Look::Millstone => {
                let entity = &mut *event.entity;
                let mut slots = entity.items.clone();
                let mut nbt = entity.nbt.clone();
                let mut changed =
                    processing::millstone::tick(host, &self.book, level, pos, &mut nbt, &mut slots);
                let busy = kw::get_f32(&nbt, kw::SPEED) != 0.0
                    && slots.get(processing::millstone::INPUT).is_some_and(Option::is_some);
                if fx::client::set_busy(&mut nbt, busy) {
                    changed = true;
                    self.kinetics.sync(level.dimension_id(), pos);
                }
                if changed {
                    event.entity.items = slots;
                    event.entity.nbt = nbt;
                } else {
                    *event.reply = mod_api::BlockEntityTickReply::Unchanged;
                }
                return;
            }
            kinetics::kinds::Look::Drill => {
                let facing = level
                    .block_property(&*host, pos, "facing")
                    .and_then(|f| kinetics::geometry::Dir::parse(&f))
                    .unwrap_or(kinetics::geometry::Dir::Up);
                let speed = kw::get_f32(&event.entity.nbt, kw::SPEED);
                if !processing::drill::tick(host, level, pos, facing, speed, &mut event.entity.nbt)
                {
                    *event.reply = mod_api::BlockEntityTickReply::Unchanged;
                }
                return;
            }
            _ => {}
        }
        if path_of(&*host, state) == Some("gantry_carriage") {
            let glue = GLUE.of(&*host, level.dimension_id());
            if !contraptions::gantry::tick_carriage(host, level, pos, &mut event.entity.nbt, &glue) {
                *event.reply = mod_api::BlockEntityTickReply::Unchanged;
            }
            return;
        }
        if path_of(&*host, state) == Some("mechanical_saw") {
            let facing = level
                .block_property(&*host, pos, "facing")
                .and_then(|f| kinetics::geometry::Dir::parse(&f))
                .unwrap_or(kinetics::geometry::Dir::Up);
            if facing.axis() != kinetics::geometry::Axis::Y {
                let speed = kw::get_f32(&event.entity.nbt, kw::SPEED);
                if !processing::tree_saw::tick(host, level, pos, facing, speed, &mut event.entity.nbt) {
                    *event.reply = mod_api::BlockEntityTickReply::Unchanged;
                }
                return;
            }
            let shown = |n: &Compound| {
                (
                    n.get(&processing::saw::ITEMS.into()).cloned(),
                    n.get(&processing::saw::APPLIED.into()).cloned(),
                )
            };
            let before = shown(&event.entity.nbt);
            if !processing::saw::tick(host, &self.book, level, pos, &mut event.entity.nbt) {
                *event.reply = mod_api::BlockEntityTickReply::Unchanged;
            } else if shown(&event.entity.nbt) != before {
                // The items it holds are drawn on clients.
                self.kinetics.sync(level.dimension_id(), pos);
            }
            return;
        }
        if path_of(&*host, state) == Some("crushing_wheel") {
            let mut changed = processing::crusher::tick(
                host,
                &self.book,
                level,
                pos,
                desc.axis,
                &mut event.entity.nbt,
            );
            let busy = processing::crusher::busy(&*host, &event.entity.nbt);
            if fx::client::set_busy(&mut event.entity.nbt, busy) {
                changed = true;
                self.kinetics.sync(level.dimension_id(), pos);
            }
            if !changed {
                *event.reply = mod_api::BlockEntityTickReply::Unchanged;
            }
            return;
        }
        if path_of(&*host, state) == Some("hose_pulley") {
            if fluids::hose::tick(host, level, pos, &mut event.entity.nbt) {
                self.kinetics.sync(level.dimension_id(), pos);
            } else {
                *event.reply = mod_api::BlockEntityTickReply::Unchanged;
            }
            return;
        }
        match desc.generator {
            Generator::Steam => {
                if fluids::steam::shaft_tick(host, level, pos, desc.axis, &mut event.entity.nbt) {
                    self.kinetics.changed(level.dimension_id(), pos);
                } else {
                    *event.reply = mod_api::BlockEntityTickReply::Unchanged;
                }
            }
            Generator::Crank { .. } => {
                let in_use = kw::get_i32(&event.entity.nbt, kw::IN_USE);
                let cooldown = kw::get_i32(&event.entity.nbt, VALVE_COOLDOWN);
                if in_use == 0 && cooldown > 0 {
                    event
                        .entity
                        .nbt
                        .insert(VALVE_COOLDOWN.into(), mod_api::Tag::Int(cooldown - 1));
                    return;
                }
                if in_use == 0 {
                    *event.reply = mod_api::BlockEntityTickReply::Unchanged;
                    return;
                }
                event
                    .entity
                    .nbt
                    .insert(kw::IN_USE.into(), mod_api::Tag::Int(in_use - 1));
                if path_of(&*host, state) == Some("hand_crank") {
                    fx::machines::cranking(host, level, pos, in_use);
                }
                if in_use == 1 {
                    self.kinetics.changed(level.dimension_id(), pos);
                }
            }
            Generator::WaterWheel { .. } => {
                // `lazyTick` every 60 ticks, spread over positions.
                let time = level.game_time(&*host).unwrap_or(0);
                let spread = (pos[0] * 31 + pos[1] * 17 + pos[2] * 7).rem_euclid(60) as i64;
                let forced = {
                    let mut pending = WHEEL_RESCORE.lock().unwrap();
                    let before = pending.len();
                    pending.retain(|(d, p)| !(*p == pos && d == level.dimension_id()));
                    pending.len() != before
                };
                if !forced && (time + spread) % 60 != 0 {
                    *event.reply = mod_api::BlockEntityTickReply::Unchanged;
                    return;
                }
                let large = matches!(desc.generator, Generator::WaterWheel { size: 2 });
                let score = kinetics::water::flow_score(&*host, level, pos, desc.axis, large);
                if score == kw::get_i32(&event.entity.nbt, kw::FLOW) {
                    *event.reply = mod_api::BlockEntityTickReply::Unchanged;
                    return;
                }
                event
                    .entity
                    .nbt
                    .insert(kw::FLOW.into(), mod_api::Tag::Int(score));
                self.kinetics.changed(level.dimension_id(), pos);
            }
            _ => *event.reply = mod_api::BlockEntityTickReply::Unchanged,
        }
    }

    /// A belt's start part drops what lies on the belt (`BeltInventory.ejectAll`).
    fn pre_remove_side_effects(
        &self,
        level: &mut dyn mod_api::LevelRandomHost,
        event: &mut mod_api::PreRemoveSideEffectsEvent<'_>,
    ) {
        let _ = level;
        decoration::bracket::removed([event.pos.x, event.pos.y, event.pos.z], &event.entity.nbt);
        // `destroy`: what the arm or deployer holds (and the deployer's overflow), the saw's
        // items, what the crushing wheels hold.
        spill_removed(
            [event.pos.x, event.pos.y, event.pos.z],
            &event.entity.nbt,
            &[
                logistics::arm::HELD,
                logistics::deployer::HELD,
                logistics::deployer::OVERFLOW,
                processing::saw::ITEMS,
                "Crush",
            ],
        );
        if let Some(inv) = event.entity.nbt.get(&logistics::belt::INVENTORY.into()) {
            REMOVED_BELTS
                .lock()
                .unwrap()
                .push(([event.pos.x, event.pos.y, event.pos.z], inv.clone()));
        }
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let nbt = &event.entity.nbt;
        let mut tag = Compound::new();
        for key in [kw::SPEED, kw::THEORETICAL, kw::STRESS, kw::CAPACITY] {
            tag.insert(key.into(), kw::f32_tag(kw::get_f32(nbt, key)));
        }
        tag.insert(
            kw::OVERSTRESSED.into(),
            kw::bool_tag(kw::get_bool(nbt, kw::OVERSTRESSED)),
        );
        if let Some(v) = nbt.get(&kw::SOURCE.into()) {
            tag.insert(kw::SOURCE.into(), v.clone());
        }
        for key in [
            processing::press::RUNNING,
            processing::press::MODE,
            processing::press::START,
            processing::press::RATE,
            processing::mixer::RUNNING_TICKS,
            processing::mixer::RESUME,
            logistics::belt::INVENTORY,
            logistics::belt::CASING,
            logistics::arm::POINTS,
            logistics::arm::PHASE,
            logistics::arm::HELD,
            logistics::arm::INDEX,
            logistics::arm::PROGRESS,
            logistics::deployer::STATE,
            logistics::deployer::TIMER,
            logistics::deployer::MODE,
            logistics::deployer::REACH,
            contraptions::bearing::ANGLE,
            contraptions::bearing::SAILS,
            contraptions::piston::OFFSET,
            contraptions::piston::LENGTH,
            logistics::filter::FILTER,
            logistics::filter::AMOUNT,
            logistics::filter::UP_TO,
            kw::SCROLL_VALUE,
            processing::saw::ITEMS,
            processing::saw::REMAINING,
            processing::saw::DURATION,
            processing::saw::APPLIED,
            fluids::hose::OFFSET,
            contraptions::STRUCTURE,
            // What clients draw a running piston, pulley or bearing from.
            contraptions::piston::RUNNING,
            contraptions::piston::OFFSET,
            contraptions::piston::LENGTH,
            contraptions::bearing::ANGLE,
            contraptions::bearing::SAILS,
            contraptions::bearing::STALLED,
            processing::crafter::INVENTORY,
            processing::crafter::GROUPED,
            processing::crafter::PHASE,
            processing::crafter::COVER,
            logistics::more::crafter_ct::KEY,
            contraptions::clockwork::HOUR_ANGLE,
            contraptions::clockwork::HOUR_RATE,
            contraptions::clockwork::MINUTE_STRUCTURE,
            "Pointer", // `FluidValveBlockEntity.pointer`, drawn by `render::draw_valve_pointer`
            decoration::bracket::BRACKET,
            fx::client::BUSY,
            fx::air_flow::AIR,
            fx::indicators::INDICATE,
        ] {
            if let Some(v) = nbt.get(&key.into()) {
                tag.insert(key.into(), v.clone());
            }
        }
        // What features' kinetic blocks send (the event doesn't name the block: any present).
        for key in features::kinetic_blocks().iter().flat_map(|k| k.sync.iter()) {
            if let Some(v) = nbt.get(&(*key).into()) {
                tag.insert((*key).into(), v.clone());
            }
        }
        Some(tag)
    }

    /// A running controller draws its structure's actors wherever the structure reaches.
    fn block_entity_render_bounding_box(
        &self,
        host: &dyn ClientHost,
        event: &mut mod_api::BlockEntityRenderBoundingBoxEvent<'_>,
    ) {
        packages::conveyor::render_bounds(event);
        let Some(id) = contraptions::structure_id(&event.entity.nbt) else {
            return;
        };
        let Some(info) = host.client_structures().into_iter().find(|s| s.id == id) else {
            return;
        };
        let reach = info
            .bounds
            .iter()
            .flat_map(|b| b.iter())
            .map(|v| v.abs())
            .max()
            .unwrap_or(0) as f32
            + 2.0;
        let p = event.pos;
        for centre in [
            info.origin.map(|v| v as f64),
            info.pose.position,
        ] {
            for i in 0..3 {
                let c = (centre[i] - p[i] as f64) as f32;
                event.bounds[i] = event.bounds[i].min(c - reach);
                event.bounds[i + 3] = event.bounds[i + 3].max(c + reach);
            }
        }
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        fx::client::seen_kinetic(host, event);
        // On a moving structure (`ClientContraption.setupRenderLevelAndRenderedBlockEntities`):
        // actors are drawn by their movement renderers (`disableBlockEntityRendering`), the
        // rest stand still in the structure (`postprocessReadBlockEntity` sets speed 0) and no
        // carried controller draws a structure of its own.
        let carried;
        let nbt = if contraptions::carried_by(&event.entity.nbt).is_some() {
            let states = host.block_states();
            let name = mod_api::BlockMetadata::name(&states, event.state.block());
            // Saws keep their own renderer here (their blade stands still, as an inactive
            // `SawRenderer.renderInContraption` draws it): `draw_actors` has none for them.
            let actor = |n: &str| match contraptions::actors::Kind::of(n) {
                None | Some(contraptions::actors::Kind::Saw) => false,
                Some(contraptions::actors::Kind::Feature(i)) => {
                    features::actors().get(usize::from(i)).is_some_and(|a| a.draw.is_some())
                }
                Some(_) => true,
            };
            if let Ok(n) = &name
                && actor(n)
            {
                if let (Some(kind), Some(id)) = (
                    contraptions::actors::Kind::of(n),
                    contraptions::carried_by(&event.entity.nbt),
                ) {
                    let facing = event
                        .state
                        .property(&host.block_states(), "facing")
                        .ok()
                        .flatten()
                        .and_then(kinetics::geometry::Dir::parse)
                        .unwrap_or(kinetics::geometry::Dir::Down);
                    render::draw_carried_actor(host, &self.models, event.pos, id, kind, facing, &mut *event.draw);
                }
                return;
            }
            let mut nbt = event.entity.nbt.clone();
            for key in [kinetics::world::SPEED, contraptions::STRUCTURE] {
                nbt.remove(&key.into());
            }
            carried = nbt;
            &carried
        } else {
            &event.entity.nbt
        };
        decoration::bracket::draw(host, event);
        render::draw(host, &self.models, event.pos, event.state, nbt, &mut *event.draw);
        render_logistics::draw_filters(host, event);
        render_logistics::draw_saw_items(host, event);
        render_logistics::draw_crafter_items(host, event);
        render_logistics::draw_crafter_parts(host, &self.models, event);
        logistics::more::crafter_ct::draw(host, &self.models, event.pos, event.state, &event.entity.nbt, &mut *event.draw);
        if let Some(draw) = kw::create_path(event.block)
            .and_then(features::kinetic_block)
            .and_then(|k| k.draw)
        {
            draw(host, event);
        }
    }
}

#[mod_api::horizon_part]
impl BlockPart for DepotBlock {
    fn contents_changed(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::ContentsChangedEvent,
    ) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let level = event.level;
        if let Some(slots) = processing::depot::read_slots(&*host, level, pos, self.slots) {
            processing::depot::refresh_display(host, level, pos, &slots);
        }
    }
}

#[mod_api::horizon_part]
impl BlockPart for DepotEntity {}

#[mod_api::horizon_part]
impl BlockEntityPart for DepotEntity {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        *event.reply = mod_api::BlockEntityTickReply::Unchanged;
        let Some(level) = host.level(host.dimension()) else {
            return;
        };
        let slots = &mut event.entity.items;
        if slots.len() < processing::depot::SLOTS {
            return;
        }
        if processing::depot::catch_landed(host, level, event.pos, slots) {
            let display = processing::items::display(&*host, slots);
            event
                .entity
                .nbt
                .insert(processing::items::DISPLAY.into(), display);
            *event.reply = mod_api::BlockEntityTickReply::default();
            self.kinetics.sync(level.dimension_id(), event.pos);
        }
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let mut tag = Compound::new();
        if let Some(v) = event.entity.nbt.get(&processing::items::DISPLAY.into()) {
            tag.insert(processing::items::DISPLAY.into(), v.clone());
        }
        Some(tag)
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        render::draw_depot(host, &event.entity.nbt, &mut *event.draw);
    }
}

#[mod_api::horizon_part]
impl BlockPart for BasinEntity {}

#[mod_api::horizon_part]
impl BlockEntityPart for BasinEntity {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let Some(level) = host.level(host.dimension()) else {
            return;
        };
        let pos = event.pos;
        let burner = level
            .block(&*host, pos)
            .map(|b| b.id(&*host) == "create:blaze_burner")
            .unwrap_or(false);
        if burner {
            // `BlazeBurnerBlock.newBlockEntity`: an empty burner (`blaze=none`) has no block
            // entity, so nothing ticks.
            if level.block_property(&*host, pos, "blaze").as_deref() == Some("none") {
                *event.reply = mod_api::BlockEntityTickReply::Unchanged;
                return;
            }
            let before = event.entity.nbt.clone();
            let heat = processing::burner::tick(&mut event.entity.nbt);
            let shown = level.block_property(&*host, pos, "blaze");
            if shown.as_deref() != Some(heat.name()) {
                // `setBlockHeat`, once this level's block entities have ticked.
                self.kinetics
                    .set_property_later(level.dimension_id(), pos, "blaze", heat.name());
            }
            if event.entity.nbt == before {
                *event.reply = mod_api::BlockEntityTickReply::Unchanged;
            }
            return;
        }
        // Items thrown in go in as they land (`BasinBlock.updateEntityAfterFallOn`).
        let mut slots = event.entity.items.clone();
        if slots.len() >= processing::basin::SLOTS
            && processing::basin::pull_items(host, level, pos, &mut slots)
        {
            let display = processing::items::display(&*host, &slots);
            event.entity.items = slots;
            event
                .entity
                .nbt
                .insert(processing::items::DISPLAY.into(), display);
            self.kinetics.sync(level.dimension_id(), pos);
        } else {
            *event.reply = mod_api::BlockEntityTickReply::Unchanged;
        }
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let mut tag = Compound::new();
        if let Some(v) = event.entity.nbt.get(&processing::items::DISPLAY.into()) {
            tag.insert(processing::items::DISPLAY.into(), v.clone());
        }
        fx::basin::update_tag(&event.entity.nbt, &mut tag);
        if let Some(v) = event.entity.nbt.get(&logistics::filter::FILTER.into()) {
            tag.insert(logistics::filter::FILTER.into(), v.clone());
        }
        Some(tag)
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let states = host.block_states();
        let burner = mod_api::BlockMetadata::name(&states, event.state.block())
            .is_ok_and(|n| n == "create:blaze_burner");
        if burner {
            fx::client::seen_burner(event);
            render::draw_burner(host, &self.models, event.pos, event.state, &mut *event.draw);
        } else {
            fx::basin::seen(event.pos);
            render_logistics::draw_filters(host, event);
            render::draw_basin(host, &event.entity.nbt, &mut *event.draw);
        }
    }
}

/// The port's own answers to the hooks that features also answer (`features`): `Hooks` runs
/// these first.
impl Mod {
    /// `ArmInteractionPointHandler.rightClickingBlocksSelectsThem`: with an arm in hand, a click
    /// on a block it can work with picks it instead of using it.
    fn own_right_click_block(
        &self,
        host: HostSide,
        event: &mut mod_api::RightClickBlockEvent<'_>,
    ) -> mod_api::Flow {
        let host = match host {
            HostSide::Server(h) => {
                if logistics::arm_item::right_click(HostSide::Server(&mut *h), event)
                    == mod_api::Flow::Cancel
                {
                    return mod_api::Flow::Cancel;
                }
                HostSide::Server(h)
            }
            HostSide::Client(h) => {
                if logistics::arm_item::right_click(HostSide::Client(&mut *h), event)
                    == mod_api::Flow::Cancel
                {
                    return mod_api::Flow::Cancel;
                }
                HostSide::Client(h)
            }
        };
        logistics::value_settings::right_click(host, event)
    }

    /// Create's client-side answers to clicks on its blocks (`client_use`).
    fn own_use_item_on_block(
        &self,
        mut host: HostSide,
        event: &mut mod_api::UseItemOnBlockEvent<'_>,
    ) -> mod_api::Flow {
        // `ManualApplicationRecipe`: casings from stripped logs and the like.
        if event.phase == mod_api::UsePhase::Block {
            let answer = match &host {
                HostSide::Client(h) => processing::application::client_answer(&**h, &self.book, event.click),
                HostSide::Server(_) => None,
            };
            if let Some(a) = answer {
                *event.cancellation_result = a;
                return mod_api::Flow::Cancel;
            }
            if let HostSide::Server(h) = &mut host
                && let Some(a) = processing::application::apply(&mut **h, &self.book, event.click)
            {
                *event.cancellation_result = a;
                return mod_api::Flow::Cancel;
            }
            // `CartAssemblerBlockItem` on a rail, a rail item on an assembler.
            let answer = match &mut host {
                HostSide::Client(h) => contraptions::cart::client_answer(&**h, event.click),
                HostSide::Server(h) => contraptions::cart::place_on_rail(&mut **h, event.click),
            };
            if let Some(a) = answer {
                *event.cancellation_result = a;
                return mod_api::Flow::Cancel;
            }
            // `MinecartContraptionItem.useOn`: a picked-up cart contraption put back on a rail.
            let answer = match &mut host {
                HostSide::Client(h) => contraptions::cart::client_place_answer(&**h, event.click),
                HostSide::Server(h) => contraptions::cart::place_contraption(&mut **h, event.click),
            };
            if let Some(a) = answer {
                *event.cancellation_result = a;
                return mod_api::Flow::Cancel;
            }
            // `PlacementHelpers`: shafts and cogwheels extending what they are used on.
            let answer = match &mut host {
                HostSide::Client(h) => placement_helpers::for_click(&**h, event.click)
                    .map(|_| InteractionResult::Success),
                HostSide::Server(h) => placement_helpers::place(&mut **h, event.click),
            };
            if let Some(a) = answer {
                *event.cancellation_result = a;
                return mod_api::Flow::Cancel;
            }
        }
        if let HostSide::Client(h) = &host
            && let Some(answer) = client_use::answer(&**h, event)
        {
            *event.cancellation_result = answer;
            return mod_api::Flow::Cancel;
        }
        let HostSide::Client(host) = host else {
            return mod_api::Flow::Continue;
        };
        let click = event.click;
        if event.phase == mod_api::UsePhase::Block
            && let Some(level) = host.level(click.dimension.key().id())
            && let Some(stack) = click.stack
            && matches!(stack.item().id(host).as_str(), "minecraft:water_bucket" | "minecraft:lava_bucket" | "minecraft:bucket")
            && fluids::tank::uses_bucket(host, level, click.pos, &stack.item().id(host))
        {
            // The server fills the tank on UseItemOn. Once it does, the client
            // must not also send UseItem, which empties a creative bucket beside it.
            *event.cancellation_result = InteractionResult::Success;
            return mod_api::Flow::Cancel;
        }
        mod_api::Flow::Continue
    }

    /// Drops Create adds in code: `BeltBlock.getDrops` adds the shaft of a part on a pulley;
    /// `ClipboardBlock.getDrops` drops the clipboard (its loot table is empty).
    fn own_block_drops(&self, level: &dyn mod_api::LevelHost, event: &mut mod_api::BlockDropsEvent<'_>) -> mod_api::Flow {
        let Some([shaft, clipboard]) = DROP_KEYS.get().copied() else {
            return mod_api::Flow::Continue;
        };
        let key = match level.state_block(event.state) {
            Some("create:belt") if level.state_property(event.state, "part") != Some("middle") => shaft,
            Some("create:clipboard") => clipboard,
            _ => return mod_api::Flow::Continue,
        };
        if let Some(stack) = mod_api::ItemStack::new(key, 1) {
            let p = event.pos;
            let at = [p.x as f64 + 0.5, p.y as f64 + 0.5, p.z as f64 + 0.5];
            event.drops.push(mod_api::ItemDrop::new(stack, at, [0.0, 0.1, 0.0], 10));
        }
        mod_api::Flow::Continue
    }

    /// Super glue's clicks (`SuperGlueSelectionHandler.onMouseInput` from
    /// `InputEvent.InteractionKeyMappingTriggered`), then clicks on contraptions.
    fn own_interaction_key_mapping_triggered(
        &self,
        host: &mut dyn ClientHost,
        event: &mut mod_api::InteractionKeyMappingTriggeredEvent,
    ) -> mod_api::Flow {
        if contraptions::glue_view::mouse_input(host, event.key, event.hand) {
            return mod_api::Flow::Cancel;
        }
        // `ContraptionHandlerClient.rightClickingOnContraptionsGetsHandledLocally`: a use aimed
        // at a carried inventory or carried block is the contraption's, once per click.
        if contraptions::interact::key_use(host, event) {
            mod_api::Flow::Cancel
        } else {
            mod_api::Flow::Continue
        }
    }

    /// Super glue in the off hand glues a placed block to what it was placed against
    /// (`SuperGlueHandler.glueListensForBlockPlacement`).
    fn own_entity_place(&self, host: &mut dyn ServerHost, event: &mut mod_api::EntityPlaceEvent) -> mod_api::Flow {
        // The placing player is the acting one (`BlockItem.place`); mobs place with none.
        let Some(player) = event.placer.and(host.players().acting_player()) else {
            return mod_api::Flow::Continue;
        };
        if GLUE.placed(host, player, [event.pos.x, event.pos.y, event.pos.z]) {
            mod_api::Flow::Cancel
        } else {
            mod_api::Flow::Continue
        }
    }


    fn own_right_click_item(
        &self,
        host: HostSide,
        event: &mut mod_api::RightClickItemEvent<'_>,
    ) -> mod_api::Flow {
        logistics::filter_screen::right_click(host, event)
    }

    /// A wrench used on a cart carrying a contraption picks both up
    /// (`MinecartContraptionItem.wrenchCanBeUsedToPickUpMinecartContraptions`).
    fn own_entity_interact(
        &self,
        mut host: HostSide,
        event: &mut mod_api::EntityInteractEvent<'_>,
    ) -> Option<InteractionResult> {
        // A coupling, or a wrench on a coupled cart, before the wrench picks a cart up
        // (`MinecartCouplingItem.handleInteractionWithMinecart` runs at high priority).
        if let Some(answer) = contraptions::more::coupling::entity_interact(host.reborrow(), event) {
            return Some(answer);
        }
        match &mut host {
            HostSide::Client(h) => contraptions::cart::client_pickup_answer(&**h, event.entity, event.stack),
            HostSide::Server(h) => contraptions::cart::pick_up(&mut **h, event.dimension, event.entity, event.stack),
        }
    }


    fn own_screen_mouse_button_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>,
    ) -> mod_api::Flow {
        if host.mod_screen() == Some("create")
            && logistics::filter_screen::is_open()
            && logistics::filter_screen::clicked(
                host,
                event.button as i32,
                event.screen.mouse,
                host.modifiers().shift(),
            )
        {
            return mod_api::Flow::Cancel;
        }
        mod_api::Flow::Continue
    }


    fn own_screen_mouse_scrolled_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut mod_api::ScreenMouseScrolledPreEvent<'_>,
    ) -> mod_api::Flow {
        if host.mod_screen() == Some("create")
            && logistics::filter_screen::scrolled(host, event.screen.mouse, event.scroll[1] as f32)
        {
            return mod_api::Flow::Cancel;
        }
        mod_api::Flow::Continue
    }


    fn own_screen_mouse_button_released_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut mod_api::ScreenMouseButtonReleasedPreEvent<'_>,
    ) -> mod_api::Flow {
        if host.mod_screen() == Some("create")
            && logistics::value_settings::mouse_released(
                event.button as i32,
                event.screen.mouse,
                host.modifiers().shift(),
            )
        {
            return mod_api::Flow::Cancel;
        }
        mod_api::Flow::Continue
    }


    fn own_level_tick_post(&self, host: HostSide, event: &mut LevelTickPostEvent) {
        let HostSide::Server(host) = host else { return };
        if !event.level.in_place(&*host) {
            return;
        }
        for (dimension, pos) in contraptions::psi::take_changed() {
            self.kinetics.sync(&dimension, pos);
        }
        let removed: Vec<[i32; 3]> = {
            let mut all = REMOVED_BEARINGS.lock().unwrap();
            let (mine, rest): (Vec<_>, Vec<_>) = all
                .drain(..)
                .partition(|(dim, _)| dim == event.level.dimension_id());
            *all = rest;
            mine.into_iter().map(|(_, p)| p).collect()
        };
        for pos in removed {
            contraptions::bearing::removed(host, event.level, pos);
        }
        if event.level.game_time(&*host).unwrap_or(0) % 20 == 0 {
            contraptions::bearing::sweep(host, event.level);
        }
        for (dimension, pos, kinetic) in logistics::value_settings::take_changed() {
            self.kinetics.sync(&dimension, pos);
            if kinetic {
                if dimension == event.level.dimension_id() {
                    self.kinetics.speed_set(host, event.level, pos);
                } else {
                    self.kinetics.changed(&dimension, pos);
                }
            }
        }
        self.kinetics.tick(host, event.level);
        contraptions::gantry::tick_level(host, event.level);
        {
            let glue = GLUE.of(&*host, event.level.dimension_id());
            contraptions::cart::tick_level(host, event.level, &glue);
        }
        contraptions::interact::tick(host);
        contraptions::glue_view::tick(host, event.level, &GLUE);
        fluids::reactions::apply(host, event.level);
        let level = event.level;
        // Parts removed where this level no longer has one: their structures split.
        let gone = |host: &dyn Host, pos: [i32; 3], ids: &[&str]| {
            level.is_loaded(host, pos)
                && !level
                    .block(host, pos)
                    .is_some_and(|b| ids.contains(&b.id(host).as_str()))
        };
        // Removals with no data kept (`/setblock`): a neighbouring part knows the structure.
        let at: Vec<_> = {
            let mut all = REMOVED_AT.lock().unwrap();
            let (mine, rest): (Vec<_>, Vec<_>) = all
                .drain(..)
                .partition(|(dim, _, _)| dim == level.dimension_id());
            *all = rest;
            mine
        };
        for (_, path, pos) in at {
            if path == "crushing_wheel" {
                processing::crusher::removed(host, level, pos);
                continue;
            }
            let kept_tank = REMOVED_TANK_DATA
                .lock()
                .unwrap()
                .iter()
                .any(|(p, _)| p.pos == pos);
            let kept_vault = REMOVED_VAULTS.lock().unwrap().iter().any(|p| p.pos == pos);
            if kept_tank || kept_vault {
                continue;
            }
            for d in fluids::DIRECTIONS {
                let n = fluids::offset(pos, d);
                if path == "item_vault" {
                    if let Some(p) = logistics::vault::part_at(&*host, level, n) {
                        let removed = logistics::vault::Part { pos, ..p };
                        logistics::vault::removed(host, level, removed);
                        break;
                    }
                } else if let Some(p) =
                    fluids::tank::part_at(&*host, level, n, &format!("create:{path}"))
                {
                    let removed = fluids::tank::Part {
                        pos,
                        fluid: None,
                        ..p
                    };
                    fluids::tank::removed(host, level, removed, &format!("create:{path}"));
                    break;
                }
            }
        }
        let removals: Vec<_> = {
            let mut all = REMOVED_TANK_DATA.lock().unwrap();
            let (mine, rest): (Vec<_>, Vec<_>) = all.drain(..).partition(|(p, _)| {
                gone(
                    &*host,
                    p.pos,
                    &["create:fluid_tank", "create:creative_fluid_tank"],
                )
            });
            *all = rest;
            mine
        };
        for (mut part, fluid) in removals {
            let path = if part.creative {
                "creative_fluid_tank"
            } else {
                "fluid_tank"
            };
            part.fluid = fluid.and_then(|t| {
                fluids::from_nbt(
                    &*host,
                    match &t {
                        mod_api::Tag::List(l) => l.first(),
                        _ => None,
                    },
                )
            });
            fluids::tank::removed(host, level, part, &format!("create:{path}"));
        }
        fluids::tank::form_pending(host, level);
        let vaults: Vec<_> = {
            let mut all = REMOVED_VAULTS.lock().unwrap();
            let (mine, rest): (Vec<_>, Vec<_>) = all
                .drain(..)
                .partition(|p| gone(&*host, p.pos, &["create:item_vault"]));
            *all = rest;
            mine
        };
        for part in vaults {
            logistics::vault::removed(host, level, part);
        }
        logistics::vault::form_pending(host, level);
        let belts: Vec<_> = {
            let mut all = REMOVED_BELTS.lock().unwrap();
            let (mine, rest): (Vec<_>, Vec<_>) = all.drain(..).partition(|(p, _)| {
                level.is_loaded(&*host, *p)
                    && level
                        .block(&*host, *p)
                        .is_none_or(|b| b.id(&*host) != "create:belt")
            });
            *all = rest;
            mine
        };
        let stacks: Vec<_> = {
            let mut all = REMOVED_STACKS.lock().unwrap();
            let (mine, rest): (Vec<_>, Vec<_>) = all.drain(..).partition(|(p, _)| {
                level.is_loaded(&*host, *p)
                    && level.block(&*host, *p).is_none_or(|b| {
                        !matches!(
                            b.id(&*host).as_str(),
                            "create:mechanical_arm"
                                | "create:deployer"
                                | "create:mechanical_saw"
                                | "create:crushing_wheel"
                                | "create:item_drain"
                                | "create:brass_tunnel"
                        )
                    })
            });
            *all = rest;
            mine
        };
        for (p, c) in stacks {
            if let Some(mod_api::Tag::Compound(item)) = c.get(&"Item".into())
                && let Some(stack) = mod_api::ItemStack::from_nbt(&*host, item)
            {
                let _ = level.spawn_item(
                    host,
                    p[0] as f64 + 0.5,
                    p[1] as f64 + 0.5,
                    p[2] as f64 + 0.5,
                    stack,
                    10,
                );
            }
        }
        for (p, inv) in belts {
            let mut nbt = Compound::new();
            nbt.insert(logistics::belt::INVENTORY.into(), inv);
            for t in logistics::belt::read_items(&*host, &nbt) {
                let _ = level.spawn_item(
                    host,
                    p[0] as f64 + 0.5,
                    p[1] as f64 + 0.8,
                    p[2] as f64 + 0.5,
                    t.stack,
                    10,
                );
            }
        }
        self.fluids.tick(host, level);
    }
}

#[mod_api::horizon_mod]
impl Hooks for Mod {
    /// Every server data load: the recipes machines cache are read again on next use.
    fn add_server_reload_listeners(
        &self,
        host: &dyn Host,
        _event: &mut mod_api::AddServerReloadListenersEvent<'_>,
    ) {
        processing::recipes::data_loaded();
        for f in FEATURES {
            f.server_reload(host);
        }
    }

    fn register(&self, registrar: &mut dyn Registrar, context: &RegistrationContext) {
        features::set_shared(features::Shared {
            kinetics: Arc::clone(&self.kinetics),
            fluids: Arc::clone(&self.fluids),
            models: Arc::clone(&self.models),
            book: Arc::clone(&self.book),
        });
        recipes::register(registrar);
        logistics::value_settings::register(registrar);
        contraptions::interact::register(registrar);
        contraptions::glue_view::register(registrar);
        logistics::filter_screen::register(registrar);

        let kind = registrar
            .block_entity_type("kinetic")
            .blocks(all_kinetic_blocks())
            .build();
        let attached = registrar.block_entity_part(
            &kind,
            KineticEntity {
                kinetics: Arc::clone(&self.kinetics),
                fluids: Arc::clone(&self.fluids),
                models: Arc::clone(&self.models),
                book: Arc::clone(&self.book),
                fans: Arc::default(),
            },
        );
        debug_assert!(
            attached.is_ok(),
            "the kinetic part attaches once: {attached:?}"
        );
        let depots = registrar
            .block_entity_type("depot")
            .blocks(&["depot"])
            .build();
        let attached = registrar.block_entity_part(
            &depots,
            DepotEntity {
                kinetics: Arc::clone(&self.kinetics),
            },
        );
        debug_assert!(
            attached.is_ok(),
            "the depot part attaches once: {attached:?}"
        );
        let depot = registrar.block_key("create:depot");
        registrar.block_container(&depot, processing::depot::container());
        registrar.block_part(
            depot,
            DepotBlock {
                slots: processing::depot::SLOTS,
            },
        );
        let basins = registrar
            .block_entity_type("basin")
            .blocks(&["basin", "blaze_burner"])
            .build();
        let attached = registrar.block_entity_part(
            &basins,
            BasinEntity {
                kinetics: Arc::clone(&self.kinetics),
                models: Arc::clone(&self.models),
            },
        );
        debug_assert!(
            attached.is_ok(),
            "the basin part attaches once: {attached:?}"
        );
        let basin = registrar.block_key("create:basin");
        registrar.block_container(&basin, processing::basin::container());
        registrar.block_part(
            basin,
            DepotBlock {
                slots: processing::basin::SLOTS,
            },
        );
        let wrench = registrar.item_key("create:wrench");
        registrar.item_part(wrench, wrench::WrenchItem);
        let arm = registrar.item_key("create:mechanical_arm");
        registrar.item_part(arm, logistics::arm_item::ArmItem);
        let deployer_item = registrar.item_key("create:deployer");
        registrar.item_part(deployer_item, logistics::deployer::DeployerItem);
        let empty_burner = registrar.item_key("create:empty_blaze_burner");
        let _ = placement::EMPTY_BURNER.set(empty_burner);
        let _ = DROP_KEYS.set([registrar.item_key("create:shaft"), registrar.item_key("create:clipboard")]);
        for name in ["create:sand_paper", "create:red_sand_paper"] {
            let paper = registrar.item_key(name);
            registrar.item_part(paper, processing::sandpaper::SandPaperItem { book: Arc::clone(&self.book) });
        }
        registrar.item_part(empty_burner, processing::burner_item::EmptyBurnerItem);
        let chutes = registrar
            .block_entity_type("chute")
            .blocks(&["chute", "smart_chute"])
            .build();
        let attached = registrar.block_entity_part(
            &chutes,
            ChuteEntity {
                kinetics: Arc::clone(&self.kinetics),
            },
        );
        debug_assert!(
            attached.is_ok(),
            "the chute part attaches once: {attached:?}"
        );
        let funnels = registrar
            .block_entity_type("funnel")
            .blocks(&[
                "andesite_funnel",
                "brass_funnel",
                "andesite_belt_funnel",
                "brass_belt_funnel",
            ])
            .build();
        let attached = registrar.block_entity_part(
            &funnels,
            FunnelEntity {
                models: Arc::clone(&self.models),
            },
        );
        debug_assert!(
            attached.is_ok(),
            "the funnel part attaches once: {attached:?}"
        );
        let tunnels = registrar
            .block_entity_type("brass_tunnel")
            .blocks(&["brass_tunnel"])
            .build();
        let attached = registrar.block_entity_part(&tunnels, BrassTunnelEntity);
        debug_assert!(
            attached.is_ok(),
            "the brass tunnel part attaches once: {attached:?}"
        );
        let pipes = registrar
            .block_entity_type("fluid_pipe")
            .blocks(&[
                "fluid_pipe",
                "encased_fluid_pipe",
                "glass_fluid_pipe",
                "smart_fluid_pipe",
            ])
            .build();
        let attached = registrar.block_entity_part(
            &pipes,
            PipeEntity {
                fluids: Arc::clone(&self.fluids),
            },
        );
        debug_assert!(
            attached.is_ok(),
            "the pipe part attaches once: {attached:?}"
        );
        let tanks = registrar
            .block_entity_type("fluid_tank")
            .blocks(&["fluid_tank", "creative_fluid_tank"])
            .build();
        let attached = registrar.block_entity_part(&tanks, TankEntity {
            kinetics: Arc::clone(&self.kinetics),
            models: Arc::clone(&self.models),
        });
        debug_assert!(
            attached.is_ok(),
            "the tank part attaches once: {attached:?}"
        );
        let engines = registrar.block_entity_type("steam_engine").blocks(&["steam_engine"]).build();
        let attached = registrar.block_entity_part(&engines, SteamEngineEntity {
            models: Arc::clone(&self.models),
        });
        debug_assert!(attached.is_ok(), "the steam engine part attaches once: {attached:?}");
        let spouts = registrar
            .block_entity_type("spout")
            .blocks(&["spout"])
            .build();
        let attached = registrar.block_entity_part(
            &spouts,
            SpoutEntity {
                book: Arc::clone(&self.book),
            },
        );
        debug_assert!(
            attached.is_ok(),
            "the spout part attaches once: {attached:?}"
        );
        let drains = registrar
            .block_entity_type("item_drain")
            .blocks(&["item_drain"])
            .build();
        let attached = registrar.block_entity_part(
            &drains,
            DrainEntity {
                book: Arc::clone(&self.book),
            },
        );
        debug_assert!(
            attached.is_ok(),
            "the drain part attaches once: {attached:?}"
        );
        for name in ["create:fluid_tank", "create:creative_fluid_tank"] {
            let key = registrar.block_key(name);
            registrar.block_capability(&mod_api::FLUIDS, &key, |host, at, _, _| {
                fluids::tank::handler(&*host, at.level, at.pos)
            });
        }
        let spout = registrar.block_key("create:spout");
        let hose = registrar.block_key("create:hose_pulley");
        registrar.block_capability(&mod_api::FLUIDS, &hose, |host, at, _, _| {
            fluids::hose::accepts_side(host, at.level, at.pos, at.side).then(|| {
                Box::new(fluids::hose::Hose { level: at.level, pos: at.pos })
                    as Box<dyn mod_api::ResourceHandler<mod_api::FluidResource>>
            })
        });
        registrar.block_capability(&mod_api::FLUIDS, &spout, |_, at, _, _| {
            let h = fluids::spout::handler(at.level, at.pos, at.side)?;
            Some(Box::new(h) as Box<dyn mod_api::ResourceHandler<mod_api::FluidResource>>)
        });
        let drain = registrar.block_key("create:item_drain");
        registrar.block_capability(&mod_api::FLUIDS, &drain, |_, at, _, _| {
            Some(Box::new(fluids::drain::handler(at.level, at.pos))
                as Box<dyn mod_api::ResourceHandler<mod_api::FluidResource>>)
        });
        let basin_fluids = registrar.block_key("create:basin");
        registrar.block_capability(&mod_api::FLUIDS, &basin_fluids, |_, at, _, _| {
            Some(Box::new(processing::basin::fluid_handler(at.level, at.pos))
                as Box<dyn mod_api::ResourceHandler<mod_api::FluidResource>>)
        });
        let harvesters = registrar
            .block_entity_type("harvester")
            .blocks(&["mechanical_harvester"])
            .build();
        let attached = registrar.block_entity_part(&harvesters, HarvesterEntity {
            models: Arc::clone(&self.models),
        });
        debug_assert!(attached.is_ok(), "the harvester part attaches once: {attached:?}");
        let psis = registrar
            .block_entity_type("portable_storage_interface")
            .blocks(&["portable_storage_interface"])
            .build();
        let attached = registrar.block_entity_part(&psis, PsiEntity {
            kinetics: Arc::clone(&self.kinetics),
            models: Arc::clone(&self.models),
        });
        debug_assert!(attached.is_ok(), "the interface part attaches once: {attached:?}");
        let psi = registrar.block_key(contraptions::psi::BLOCK);
        registrar.block_capability_before_game(&mod_api::ITEMS, &psi, |host, at, _, _| {
            contraptions::psi::handler(&*host, at.level, at.pos).map(|h| {
                Box::new(h) as Box<dyn mod_api::ResourceHandler<mod_api::ItemResource>>
            })
        });
        let chassis = registrar
            .block_entity_type("chassis")
            .blocks(&["linear_chassis", "secondary_linear_chassis", "radial_chassis"])
            .build();
        let attached = registrar.block_entity_part(&chassis, ChassisEntity);
        debug_assert!(attached.is_ok(), "the chassis part attaches once: {attached:?}");
        let assemblers = registrar
            .block_entity_type("cart_assembler")
            .blocks(&["cart_assembler"])
            .build();
        let attached = registrar.block_entity_part(
            &assemblers,
            contraptions::cart::AssemblerEntity,
        );
        debug_assert!(attached.is_ok(), "the assembler part attaches once: {attached:?}");
        let assembler = registrar.block_key(contraptions::cart::BLOCK);
        registrar.block_part(
            assembler,
            contraptions::cart::AssemblerBlock {
                kinetics: Arc::clone(&self.kinetics),
            },
        );
        let vaults = registrar
            .block_entity_type("item_vault")
            .blocks(&["item_vault"])
            .build();
        let attached = registrar.block_entity_part(&vaults, VaultEntity);
        debug_assert!(
            attached.is_ok(),
            "the vault part attaches once: {attached:?}"
        );
        let vault = registrar.block_key("create:item_vault");
        registrar.block_container(&vault, logistics::vault::container());
        registrar.block_capability_before_game(&mod_api::ITEMS, &vault, |host, at, _, _| {
            let parts = logistics::vault::parts(&*host, at.level, at.pos);
            if parts.is_empty() {
                return None;
            }
            Some(Box::new(logistics::vault::VaultItems {
                level: at.level,
                parts,
            })
                as Box<dyn mod_api::ResourceHandler<mod_api::ItemResource>>)
        });
        let crafter = registrar.block_key("create:mechanical_crafter");
        registrar.block_capability_before_game(&mod_api::ITEMS, &crafter, |_, at, _, _| {
            Some(Box::new(processing::crafter::CrafterItems { level: at.level, pos: at.pos })
                as Box<dyn mod_api::ResourceHandler<mod_api::ItemResource>>)
        });
        let deployer = registrar.block_key("create:deployer");
        registrar.block_capability_before_game(&mod_api::ITEMS, &deployer, |_, at, _, _| {
            Some(Box::new(logistics::deployer::DeployerItems {
                level: at.level,
                pos: at.pos,
            })
                as Box<dyn mod_api::ResourceHandler<mod_api::ItemResource>>)
        });
        for name in ["create:chute", "create:smart_chute"] {
            let chute = registrar.block_key(name);
            registrar.block_container(&chute, logistics::chute::container());
        }
        let millstone = registrar.block_key("create:millstone");
        registrar.block_container(&millstone, processing::millstone::container());

        let mut paths: Vec<&'static str> = all_kinetic_blocks().to_vec();
        paths.push("depot");
        paths.push("basin");
        paths.push("blaze_burner");
        paths.push("water_wheel_structure");
        paths.push("chute");
        paths.push("smart_chute");
        paths.push("brass_tunnel");
        paths.push("andesite_funnel");
        paths.push("brass_funnel");
        paths.push("andesite_belt_funnel");
        paths.push("brass_belt_funnel");
        for p in [
            "fluid_pipe",
            "encased_fluid_pipe",
            "glass_fluid_pipe",
            "smart_fluid_pipe",
            "fluid_valve",
            "fluid_tank",
            "creative_fluid_tank",
            "spout",
            "item_drain",
            "hose_pulley",
            "item_vault",
        ] {
            if !paths.contains(&p) {
                paths.push(p);
            }
        }
        for (path, _) in placement::DECLARED {
            if !paths.contains(path) {
                paths.push(path);
            }
        }
        for path in paths {
            let key = registrar.block_key(&format!("create:{path}"));
            let kinetic = all_kinetic_blocks().contains(&path);
            registrar.block_part(
                key,
                CreateBlock {
                    path,
                    placement: placement::declared(path),
                    kinetics: kinetic.then(|| Arc::clone(&self.kinetics)),
                    wheels: Arc::clone(&self.kinetics),
                    fluids: Arc::clone(&self.fluids),
                },
            );
        }
        fx::register(registrar);
        for f in FEATURES {
            f.register(registrar, context);
        }
    }

    fn component_types(
        &self,
        _context: &RegistrationContext,
        event: &mut mod_api::ComponentTypesEvent<'_>,
    ) {
        event
            .types
            .extend(logistics::filter::COMPONENTS.iter().map(|s| s.to_string()));
        event.types.push(processing::assembly::COMPONENT.to_string());
        for f in FEATURES {
            f.component_types(&mut event.types);
        }
    }

    fn right_click_block(
        &self,
        mut host: HostSide,
        event: &mut mod_api::RightClickBlockEvent<'_>,
    ) -> mod_api::Flow {
        if self.own_right_click_block(host.reborrow(), event) == mod_api::Flow::Cancel {
            return mod_api::Flow::Cancel;
        }
        features::first_cancel(|f| f.right_click_block(host.reborrow(), event))
    }

    fn use_item_on_block(
        &self,
        mut host: HostSide,
        event: &mut mod_api::UseItemOnBlockEvent<'_>,
    ) -> mod_api::Flow {
        if self.own_use_item_on_block(host.reborrow(), event) == mod_api::Flow::Cancel {
            return mod_api::Flow::Cancel;
        }
        features::first_cancel(|f| f.use_item_on_block(host.reborrow(), event))
    }

    fn block_drops(&self, level: &dyn mod_api::LevelHost, event: &mut mod_api::BlockDropsEvent<'_>) -> mod_api::Flow {
        if self.own_block_drops(level, event) == mod_api::Flow::Cancel {
            return mod_api::Flow::Cancel;
        }
        features::first_cancel(|f| f.block_drops(level, event))
    }

    fn break_block(&self, host: &mut dyn ServerHost, event: &mut mod_api::BreakBlockEvent<'_>) -> mod_api::Flow {
        features::first_cancel(|f| f.break_block(host, event))
    }

    fn left_click_block(&self, host: &mut dyn ServerHost, event: &mut mod_api::LeftClickBlockEvent) -> mod_api::Flow {
        features::first_cancel(|f| f.left_click_block(host, event))
    }

    fn container_click(&self, host: &mut dyn ServerHost, event: &mut mod_api::ContainerClickEvent<'_>) -> mod_api::Flow {
        features::first_cancel(|f| f.container_click(host, event))
    }

    fn player_logged_in(&self, host: &mut dyn ServerHost, event: &mut mod_api::PlayerLoggedInEvent<'_>) {
        for f in FEATURES {
            f.player_logged_in(host, event);
        }
    }

    fn living_knockback(
        &self,
        level: &mut dyn mod_api::LevelRandomHost,
        event: &mut mod_api::LivingKnockbackEvent<'_>,
    ) -> mod_api::Flow {
        features::first_cancel(|f| f.living_knockback(level, event))
    }

    fn living_incoming_damage(
        &self,
        level: &mut dyn mod_api::LevelRandomHost,
        event: &mut mod_api::LivingIncomingDamageEvent<'_>,
    ) -> mod_api::Flow {
        features::first_cancel(|f| f.living_incoming_damage(level, event))
    }

    /// `SandPaperItem.finishUsingItem`: the polish lands and the paper wears.
    fn living_entity_use_item_finish(
        &self,
        host: HostSide,
        event: &mut mod_api::LivingEntityUseItemFinishEvent<'_>,
    ) {
        let HostSide::Server(host) = host else { return };
        if event.entity.is_some()
            || !processing::sandpaper::is_sand_paper(&processing::items::item_id(&*host, event.stack))
        {
            return;
        }
        let Some(player) = host.players().acting_player() else { return };
        if let Some(paper) = processing::sandpaper::finish(host, &self.book, player.uuid(), event.stack) {
            *event.result = paper;
        }
    }

    /// Eggs thrown at blaze burners are eaten (`fx::machines::egg_impact`).
    fn hears_projectile_impacts(&self, _host: &dyn Host, event: &mut mod_api::HearsProjectileImpactsEvent) {
        event.hears = true;
    }

    fn projectile_impact(&self, host: &mut dyn ServerHost, event: &mut mod_api::ProjectileImpactEvent<'_>) -> mod_api::Flow {
        if fx::machines::egg_impact(host, event) { mod_api::Flow::Cancel } else { mod_api::Flow::Continue }
    }

    /// The sounds reaching this client, counted for the effects check (`fx::probe`).
    fn play_level_sound_at_position(&self, host: HostSide, event: &mut mod_api::PlayLevelSoundAtPositionEvent<'_>) -> mod_api::Flow {
        if let HostSide::Client(_) = host {
            fx::probe::client_sound(&event.sound.to_string());
        }
        mod_api::Flow::Continue
    }

    /// The client command `fxcount` (`fx::probe`).
    fn command(&self, host: &mut dyn ClientHost, event: &mut mod_api::CommandEvent<'_>) -> mod_api::Flow {
        fx::probe::client_command(host, event)
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut mod_api::ClientTickPostEvent) {
        logistics::value_settings::client_tick(host);
        logistics::value_hover::client_tick(&*host);
        logistics::filter_screen::client_tick(host);
        if logistics::filter_screen::take_close() {
            host.mod_screen_close("create");
        }
        viewer::client_tick(host);
        contraptions::glue_view::client_tick(host);
        for f in FEATURES {
            f.client_tick(host);
        }
    }

    fn interaction_key_mapping_triggered(
        &self,
        host: &mut dyn ClientHost,
        event: &mut mod_api::InteractionKeyMappingTriggeredEvent,
    ) -> mod_api::Flow {
        if self.own_interaction_key_mapping_triggered(host, event) == mod_api::Flow::Cancel {
            return mod_api::Flow::Cancel;
        }
        features::first_cancel(|f| f.interaction_key(host, event))
    }

    fn entity_place(&self, host: &mut dyn ServerHost, event: &mut mod_api::EntityPlaceEvent) -> mod_api::Flow {
        if self.own_entity_place(host, event) == mod_api::Flow::Cancel {
            return mod_api::Flow::Cancel;
        }
        features::first_cancel(|f| f.entity_place(host, event))
    }

    /// The turntable turning the local player's view (`TurntableHandler`).
    fn render_frame_pre(&self, host: &mut dyn ClientHost, event: &mut mod_api::RenderFramePreEvent) {
        let ticks = event.elapsed.as_secs_f32() * 20.0;
        kinetics::turntable::client_frame(host, ticks, event.world_partial_tick);
        for f in FEATURES {
            f.render_frame_pre(host, event);
        }
    }

    fn recipes_received(&self, _host: &mut dyn ClientHost, _event: &mut mod_api::RecipesReceivedEvent<'_>) {
        viewer::recipes_received();
    }

    /// The recipe viewer's panel (`viewer`).
    fn panel_event(&self, host: &mut dyn ClientHost, event: &mut mod_api::PanelEventEvent<'_>) {
        viewer::panel_event(host, event.mod_id, event.event);
    }

    /// The goggles' overlay (`GoggleOverlayRenderer`).
    fn gui_render_post(&self, host: &dyn ClientHost, event: &mut mod_api::GuiRenderPostEvent<'_>) {
        goggles::render(host, event);
        logistics::value_hover::render(host, event);
        for f in FEATURES {
            f.gui_render(host, event);
        }
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
        logistics::value_settings::render(host, event);
        logistics::filter_screen::render(host, event);
        for f in FEATURES {
            f.screen_render(host, event);
        }
    }

    fn right_click_item(
        &self,
        mut host: HostSide,
        event: &mut mod_api::RightClickItemEvent<'_>,
    ) -> mod_api::Flow {
        if self.own_right_click_item(host.reborrow(), event) == mod_api::Flow::Cancel {
            return mod_api::Flow::Cancel;
        }
        features::first_cancel(|f| f.right_click_item(host.reborrow(), event))
    }

    fn submit_custom_geometry(&self, host: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
        contraptions::glue_view::draw(host, &mut *event.draw);
        logistics::value_hover::draw(host, &mut *event.draw);
        placement_helpers::draw(host, &mut *event.draw);
        for f in FEATURES {
            f.world_draw(host, event);
        }
    }

    fn entity_interact(
        &self,
        mut host: HostSide,
        event: &mut mod_api::EntityInteractEvent<'_>,
    ) -> Option<InteractionResult> {
        if let Some(answer) = self.own_entity_interact(host.reborrow(), event) {
            return Some(answer);
        }
        FEATURES.iter().find_map(|f| f.entity_interact(host.reborrow(), event))
    }

    fn right_click_empty(&self, host: &mut dyn ClientHost, event: &mut mod_api::RightClickEmptyEvent) {
        for f in FEATURES {
            f.right_click_empty(host, event);
        }
    }

    fn menu_clicked(&self, host: &mut dyn ServerHost, event: &mut mod_api::MenuClickedEvent) {
        contraptions::interact::clicked(
            host,
            event.uuid,
            event.window,
            event.slot,
            event.button,
            event.mode,
        );
        for f in FEATURES {
            f.menu_clicked(host, event);
        }
    }

    fn menu_closed(&self, host: &mut dyn ServerHost, event: &mut mod_api::MenuClosedEvent) {
        contraptions::interact::closed(host, event.uuid, event.window);
        for f in FEATURES {
            f.menu_closed(host, event);
        }
    }

    fn movement_input(&self, host: &dyn ClientHost, event: &mut mod_api::MovementInputEvent) {
        for f in FEATURES {
            f.movement_input(host, event);
        }
    }

    fn mouse_scrolling(&self, host: &mut dyn ClientHost, event: &mut mod_api::MouseScrollingEvent) -> mod_api::Flow {
        features::first_cancel(|f| f.mouse_scrolling(host, event))
    }

    fn item_tooltip(&self, host: &dyn ClientHost, event: &mut mod_api::ItemTooltipEvent<'_>) {
        for f in FEATURES {
            f.item_tooltip(host, event);
        }
    }

    fn item_attribute_modifier(&self, event: &mut mod_api::ItemAttributeModifierEvent<'_>) {
        for f in FEATURES {
            f.item_attribute_modifier(event);
        }
    }

    fn register_commands(&self, host: &mut dyn ServerHost, event: &mut mod_api::RegisterCommandsEvent<'_>) {
        for f in FEATURES {
            f.register_commands(host, event);
        }
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut mod_api::RunModCommandEvent<'_>) -> mod_api::Flow {
        features::first_cancel(|f| f.run_mod_command(host, event))
    }

    fn register_particle_providers(
        &self,
        context: &RegistrationContext,
        event: &mut mod_api::RegisterParticleProvidersEvent<'_>,
    ) {
        for f in FEATURES {
            f.register_particle_providers(context, event);
        }
    }

    /// World data (`saved::Saved`) written with the world's own save.
    fn world_saved(&self, host: &mut dyn ServerHost, _event: &mut mod_api::WorldSavedEvent) {
        saved::flush_all(&*host);
    }

    /// The world closes: world data is written and forgotten, so the next world reads its own.
    fn server_stopping(&self, host: &mut dyn ServerHost, _event: &mut mod_api::ServerStoppingEvent) {
        saved::close_all(&*host);
        // What is kept here by structure number: each world numbers its structures from its own
        // saved counter, so another world opened in the same game reuses the numbers, and a
        // structure there got the old one's cached conductors, levels or actors.
        trains::driving::controls::forget();
        trains::driving::doors::forget();
        trains::navigation::conductors::forget();
        trains::motion::forget();
        contraptions::cart::forget();
        contraptions::gantry::forget();
        contraptions::more::removed::forget();
    }

    fn screen_mouse_button_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>,
    ) -> mod_api::Flow {
        if self.own_screen_mouse_button_pressed_pre(host, event) == mod_api::Flow::Cancel {
            return mod_api::Flow::Cancel;
        }
        features::first_cancel(|f| f.screen_mouse_pressed(host, event))
    }

    fn screen_mouse_scrolled_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut mod_api::ScreenMouseScrolledPreEvent<'_>,
    ) -> mod_api::Flow {
        if self.own_screen_mouse_scrolled_pre(host, event) == mod_api::Flow::Cancel {
            return mod_api::Flow::Cancel;
        }
        features::first_cancel(|f| f.screen_mouse_scrolled(host, event))
    }

    fn screen_mouse_button_released_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut mod_api::ScreenMouseButtonReleasedPreEvent<'_>,
    ) -> mod_api::Flow {
        if self.own_screen_mouse_button_released_pre(host, event) == mod_api::Flow::Cancel {
            return mod_api::Flow::Cancel;
        }
        features::first_cancel(|f| f.screen_mouse_released(host, event))
    }

    fn screen_mouse_dragged_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut mod_api::ScreenMouseDraggedPreEvent<'_>,
    ) -> mod_api::Flow {
        features::first_cancel(|f| f.screen_mouse_dragged(host, event))
    }

    fn screen_key_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut mod_api::ScreenKeyPressedPreEvent<'_>,
    ) -> mod_api::Flow {
        features::first_cancel(|f| f.screen_key_pressed(host, event))
    }

    fn screen_char_typed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut mod_api::ScreenCharTypedPreEvent<'_>,
    ) -> mod_api::Flow {
        features::first_cancel(|f| f.screen_char_typed(host, event))
    }

    /// Lava meeting honey or chocolate (`fluids::reactions`).
    fn fluid_tick(&self, level: &dyn mod_api::LevelHost, event: &mut mod_api::FluidTickEvent<'_>) -> mod_api::Flow {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        if fluids::reactions::lava_tick(level, event.dimension.key().id(), pos, event.fluid) {
            return mod_api::Flow::Cancel;
        }
        mod_api::Flow::Continue
    }

    fn level_tick_post(&self, mut host: HostSide, event: &mut LevelTickPostEvent) {
        self.own_level_tick_post(host.reborrow(), event);
        let HostSide::Server(host) = host else { return };
        if !event.level.in_place(&*host) || !features::game_time_advanced(&*host, event.level) {
            return;
        }
        for f in FEATURES {
            f.level_tick(host, event.level);
        }
    }

    /// Create's world fluids flow with their own `_flow` sprites (`CreateRegistrate.standardFluid`).
    fn register_fluid_models(
        &self,
        _context: &RegistrationContext,
        event: &mut mod_api::RegisterFluidModelsEvent<'_>,
    ) {
        for name in ["chocolate", "honey"] {
            let mut model = mod_api::FluidModel::default();
            model.fluid = format!("create:{name}");
            model.still = Some(format!("create:fluid/{name}_still"));
            model.flowing = Some(format!("create:fluid/{name}_flow"));
            event.models.push(model);
        }
    }

    fn standalone_models(
        &self,
        context: &RegistrationContext,
        event: &mut StandaloneModelsEvent<'_>,
    ) {
        event.forms.extend(render::Models::forms());
        for f in FEATURES {
            f.standalone_models(context, event);
        }
    }

    fn model_baking_completed(
        &self,
        host: &mut dyn ClientHost,
        _event: &mut ModelBakingCompletedEvent,
    ) {
        self.models.resolve(&*host);
        for f in FEATURES {
            f.models_baked(host);
        }
    }
}
