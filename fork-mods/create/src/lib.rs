//! Create, ported to Horizon as a WebAssembly mod.
//!
//! - [`recipes`]: Create's recipe types, read by the machines.
//! - [`kinetics`]: the kinetic network (rotation, speed, stress), solved on the server.
//! - [`placement`]: how Create's blocks orient themselves when placed.
//! - [`render`]: the turning parts, drawn on the client.

use std::sync::Arc;

use mod_api::{
    BlockEntityPart, BlockEntitySubmitEvent, BlockEntityTickEvent, BlockEntityTicksEvent,
    BlockEntityUpdateTagEvent, BlockPart, BlockState, ClientHost, Compound, Hooks, Host, HostSide,
    InteractionResult, LevelHost, LevelSide, LevelTickPostEvent, ModelBakingCompletedEvent,
    OnBlockStateChangeEvent, Registrar, RegistrationContext, ServerHost, StandaloneModelsEvent,
    StateForPlacementEvent, UseWithoutItemEvent,
};

pub mod kinetics;
pub mod placement;
pub mod recipes;
pub mod render;

use kinetics::kinds::{Generator, KINETIC_BLOCKS};
use kinetics::world::{self as kw, Kinetics};

/// The mod's session state.
#[derive(Default)]
pub struct Mod {
    kinetics: Arc<Kinetics>,
    models: Arc<render::Models>,
}

/// The block behaviour of Create's blocks: placement, and for kinetic blocks, network changes
/// and the crank's turning.
struct CreateBlock {
    path: &'static str,
    placement: Option<placement::Placement>,
    kinetics: Option<Arc<Kinetics>>,
}

/// The kinetic block entity: ticking generators, what clients receive, and the drawing.
struct KineticEntity {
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
        placement::place(level, event, rule).map(Some)
    }

    fn on_block_state_change(&self, level: LevelSide, event: &mut OnBlockStateChangeEvent) {
        let Some(kinetics) = &self.kinetics else {
            return;
        };
        if event.predicted || !matches!(level, LevelSide::Server(_)) {
            return;
        }
        kinetics.changed(
            event.dimension.key().id(),
            [event.pos.x, event.pos.y, event.pos.z],
        );
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let kinetics = self.kinetics.as_ref()?;
        if !matches!(self.path, "hand_crank") && !self.path.ends_with("valve_handle") {
            return None;
        }
        let level = host.level(event.click.dimension.key().id())?;
        let pos = event.click.pos;
        let entity = host.block_entity(level, pos)?;
        let old = entity.data(&*host).unwrap_or_default();
        let mut data = Compound::new();
        data.insert(kw::IN_USE.into(), mod_api::Tag::Int(10));
        data.insert(kw::BACKWARDS.into(), kw::bool_tag(false));
        let _ = entity.merge_data(host, data);
        // A crank that starts turning (or turns another way) changes its network.
        if kw::get_i32(&old, kw::IN_USE) == 0 {
            kinetics.changed(event.click.dimension.key().id(), pos);
        }
        Some(InteractionResult::Success)
    }
}

#[mod_api::horizon_part]
impl BlockPart for KineticEntity {}

#[mod_api::horizon_part]
impl BlockEntityPart for KineticEntity {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        let path = kw::create_path(event.block).unwrap_or("");
        if matches!(path, "hand_crank" | "water_wheel" | "large_water_wheel")
            || path.ends_with("valve_handle")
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
                let score = kinetics::water::flow_score(&*host, level, pos, desc.axis);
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
            },
        );
        debug_assert!(
            attached.is_ok(),
            "the kinetic part attaches once: {attached:?}"
        );

        let mut paths: Vec<&'static str> = KINETIC_BLOCKS.to_vec();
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
