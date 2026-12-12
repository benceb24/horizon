//! Create's track (package T1): the track block and its curves, laying track with the track
//! item, and breaking curves. The shared types T2 reads are in [`shape`].

pub mod block;
pub mod draw;
pub mod mth;
pub mod outline;
pub mod placement;
pub mod shape;

use mod_api::{ClientHost, Flow, HostSide, LevelRef, Registrar, RegistrationContext, ServerHost};

pub struct Track;

pub static FEATURE: Track = Track;

impl crate::features::Feature for Track {
    fn name(&self) -> &'static str {
        "trains::track"
    }

    fn register(&self, registrar: &mut dyn Registrar, _: &RegistrationContext) {
        let kind = registrar.block_entity_type("track").blocks(&["track"]).build();
        let attached = registrar.block_entity_part(&kind, block::TrackEntity);
        debug_assert!(attached.is_ok(), "the track entity part attaches once: {attached:?}");
        let track = registrar.block_key(placement::TRACK);
        registrar.block_part(track, block::TrackBlock);
        let item = registrar.item_key(placement::TRACK);
        registrar.item_part(item, placement::TrackItem);
        outline::register(registrar);
    }

    fn component_types(&self, types: &mut Vec<String>) {
        types.push(placement::CONNECTING_FROM.into());
    }

    fn parts(&self) -> &'static [crate::features::Part] {
        draw::PARTS
    }

    fn level_tick(&self, host: &mut dyn ServerHost, level: LevelRef) {
        block::level_tick(host, level);
    }

    fn client_tick(&self, host: &mut dyn ClientHost) {
        outline::client_tick(host);
    }

    fn world_draw(&self, host: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
        outline::world_draw(host, event);
    }

    fn interaction_key(
        &self,
        host: &mut dyn ClientHost,
        event: &mut mod_api::InteractionKeyMappingTriggeredEvent,
    ) -> Flow {
        outline::interaction_key(host, event)
    }

    fn use_item_on_block(&self, host: HostSide, event: &mut mod_api::UseItemOnBlockEvent<'_>) -> Flow {
        outline::use_item_on_block(host, event)
    }
}
