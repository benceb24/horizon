//! Create, ported to Horizon as a WebAssembly mod.
//!
//! - [`recipes`]: Create's recipe types, read by the machines.
//! - [`kinetics`]: the kinetic network (rotation, speed, stress), solved on the server.
//! - [`placement`]: how Create's blocks orient themselves when placed.
//! - [`render`]: the turning parts, drawn on the client.

use std::sync::Arc;

use mod_api::{
    BlockEntityPart, BlockEntitySubmitEvent, BlockEntityTickEvent, BlockEntityTicksEvent,
    BlockEntityUpdateTagEvent, BlockPart, BlockState, ClientHost, Compound, Hooks, Host,
    HostBlockStates, HostSide, InteractionResult, LevelHost, LevelSide, LevelTickPostEvent,
    ModelBakingCompletedEvent, OnBlockStateChangeEvent, Registrar, RegistrationContext, ServerHost,
    StandaloneModelsEvent, StateForPlacementEvent, UseItemOnEvent, UseWithoutItemEvent,
};

pub mod kinetics;
pub mod logistics;
pub mod placement;
pub mod processing;
pub mod recipes;
pub mod render;
pub mod wrench;

use kinetics::kinds::{Generator, KINETIC_BLOCKS};
use kinetics::world::{self as kw, Kinetics};

/// Players' first belt connector clicks.
static BELT_CLICKS: std::sync::LazyLock<logistics::belt::Pending> =
    std::sync::LazyLock::new(Default::default);

/// The mod's session state.
#[derive(Default)]
pub struct Mod {
    kinetics: Arc<Kinetics>,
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
}

/// The kinetic block entity: ticking generators and machines, what clients receive, the drawing.
struct KineticEntity {
    kinetics: Arc<Kinetics>,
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
        for key in [processing::items::DISPLAY, logistics::chute::POSITION] {
            if let Some(v) = event.entity.nbt.get(&key.into()) {
                tag.insert(key.into(), v.clone());
            }
        }
        Some(tag)
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        render::draw_chute(host, &event.entity.nbt, &mut *event.draw);
    }
}

/// The funnel's block entity: extracting from or collecting into the inventory behind it.
struct FunnelEntity;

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
        let rule = placement::rule_for(self.path, self.placement)?;
        placement::place(level, event, rule)
    }

    fn on_block_state_change(&self, level: LevelSide, event: &mut OnBlockStateChangeEvent) {
        if event.predicted || !matches!(level, LevelSide::Server(_)) {
            return;
        }
        if matches!(
            self.path,
            "clutch" | "gearshift" | "andesite_funnel" | "brass_funnel"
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
        let Some(kinetics) = &self.kinetics else {
            return;
        };
        kinetics.changed(
            event.dimension.key().id(),
            [event.pos.x, event.pos.y, event.pos.z],
        );
    }

    fn neighbor_changed(
        &self,
        _level: &mut dyn mod_api::LevelTicksHost,
        event: &mut mod_api::NeighborChangedEvent,
    ) {
        if matches!(
            self.path,
            "clutch" | "gearshift" | "andesite_funnel" | "brass_funnel"
        ) {
            self.wheels.redstone_changed(
                event.dimension.key().id(),
                [event.pos.x, event.pos.y, event.pos.z],
            );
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
        if let Some(result) = wrench::on_use(host, event.click) {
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
        match self.path {
            "depot" => return processing::depot::on_use(host, event.click),
            "millstone" => return processing::millstone::on_use(host, event.click),
            "basin" => return processing::basin::on_use(host, event.click),
            _ => {}
        }
        self.crank(host, event.click)
    }
}

impl CreateBlock {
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
        data.insert(kw::IN_USE.into(), mod_api::Tag::Int(10));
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
    KINETIC_BLOCKS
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
        ) || path.ends_with("valve_handle")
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
        match desc.look {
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
            kinetics::kinds::Look::Belt => {
                *event.reply = mod_api::BlockEntityTickReply::Unchanged;
                let start = level.block_property(&*host, pos, "part").as_deref() == Some("start");
                if !start {
                    return;
                }
                let speed = kw::get_f32(&event.entity.nbt, kw::SPEED);
                let facing = level
                    .block_property(&*host, pos, "facing")
                    .and_then(|f| kinetics::geometry::Dir::parse(&f))
                    .unwrap_or(kinetics::geometry::Dir::North);
                logistics::belt::tick(host, &self.book, level, pos, facing, speed);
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
                processing::fan::tick(
                    host, &self.book, &self.fans, level, pos, facing, speed, process,
                );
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
                let changed =
                    processing::millstone::tick(host, &self.book, level, pos, &mut nbt, &mut slots);
                if changed {
                    event.entity.items = slots;
                    event.entity.nbt = nbt;
                } else {
                    *event.reply = mod_api::BlockEntityTickReply::Unchanged;
                }
                return;
            }
            _ => {}
        }
        if path_of(&*host, state) == Some("crushing_wheel") {
            let changed = processing::crusher::tick(
                host,
                &self.book,
                level,
                pos,
                desc.axis,
                &mut event.entity.nbt,
            );
            if !changed {
                *event.reply = mod_api::BlockEntityTickReply::Unchanged;
            }
            return;
        }
        match desc.generator {
            Generator::Crank { .. } => {
                let in_use = kw::get_i32(&event.entity.nbt, kw::IN_USE);
                if in_use == 0 {
                    *event.reply = mod_api::BlockEntityTickReply::Unchanged;
                    return;
                }
                event
                    .entity
                    .nbt
                    .insert(kw::IN_USE.into(), mod_api::Tag::Int(in_use - 1));
                if in_use == 1 {
                    self.kinetics.changed(level.dimension_id(), pos);
                }
            }
            Generator::WaterWheel { .. } => {
                // `lazyTick` every 60 ticks, spread over positions.
                let time = level.game_time(&*host).unwrap_or(0);
                let spread = (pos[0] * 31 + pos[1] * 17 + pos[2] * 7).rem_euclid(60) as i64;
                if (time + spread) % 60 != 0 {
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
        ] {
            if let Some(v) = nbt.get(&key.into()) {
                tag.insert(key.into(), v.clone());
            }
        }
        Some(tag)
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        render::draw(
            host,
            &self.models,
            event.pos,
            event.state,
            &event.entity.nbt,
            &mut *event.draw,
        );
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
        Some(tag)
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let states = host.block_states();
        let burner = mod_api::BlockMetadata::name(&states, event.state.block())
            .is_ok_and(|n| n == "create:blaze_burner");
        if burner {
            render::draw_burner(host, &self.models, event.pos, event.state, &mut *event.draw);
        } else {
            render::draw_basin(host, &event.entity.nbt, &mut *event.draw);
        }
    }
}

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn register(&self, registrar: &mut dyn Registrar, _context: &RegistrationContext) {
        recipes::register(registrar);

        let kind = registrar
            .block_entity_type("kinetic")
            .blocks(KINETIC_BLOCKS)
            .build();
        let attached = registrar.block_entity_part(
            &kind,
            KineticEntity {
                kinetics: Arc::clone(&self.kinetics),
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
        let chutes = registrar
            .block_entity_type("chute")
            .blocks(&["chute"])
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
            .blocks(&["andesite_funnel", "brass_funnel"])
            .build();
        let attached = registrar.block_entity_part(&funnels, FunnelEntity);
        debug_assert!(
            attached.is_ok(),
            "the funnel part attaches once: {attached:?}"
        );
        let chute = registrar.block_key("create:chute");
        registrar.block_container(&chute, logistics::chute::container());
        let millstone = registrar.block_key("create:millstone");
        registrar.block_container(&millstone, processing::millstone::container());

        let mut paths: Vec<&'static str> = KINETIC_BLOCKS.to_vec();
        paths.push("depot");
        paths.push("basin");
        paths.push("blaze_burner");
        paths.push("water_wheel_structure");
        paths.push("chute");
        paths.push("andesite_funnel");
        paths.push("brass_funnel");
        for (path, _) in placement::DECLARED {
            if !paths.contains(path) {
                paths.push(path);
            }
        }
        for path in paths {
            let key = registrar.block_key(&format!("create:{path}"));
            let kinetic = KINETIC_BLOCKS.contains(&path);
            registrar.block_part(
                key,
                CreateBlock {
                    path,
                    placement: placement::declared(path),
                    kinetics: kinetic.then(|| Arc::clone(&self.kinetics)),
                    wheels: Arc::clone(&self.kinetics),
                },
            );
        }
    }

    fn level_tick_post(&self, host: HostSide, event: &mut LevelTickPostEvent) {
        let HostSide::Server(host) = host else { return };
        if !event.level.in_place(&*host) {
            return;
        }
        self.kinetics.tick(host, event.level);
    }

    fn standalone_models(
        &self,
        _context: &RegistrationContext,
        event: &mut StandaloneModelsEvent<'_>,
    ) {
        event.forms.extend(render::Models::forms());
    }

    fn model_baking_completed(
        &self,
        host: &mut dyn ClientHost,
        _event: &mut ModelBakingCompletedEvent,
    ) {
        self.models.resolve(&*host);
    }
}
