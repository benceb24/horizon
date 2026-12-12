//! Contraption controls (`ContraptionControlsBlock`, `ContraptionControlsMovement`,
//! `ContraptionControlsMovingInteraction`).

use mod_api::{ClientHost, Compound, InteractionResult, MovingStructureId, PlayerRef, Registrar, RegistrationContext, ServerHost};

use crate::features::{Actor, ActorTick, ValueBoxes};

pub const ACTOR: Actor = Actor {
    block: "create:contraption_controls",
    name: "contraption_controls",
    reach: 0.0,
    tick: actor_tick,
    draw: None,
};

pub static VALUE_BOXES: &[ValueBoxes] = &[];

pub fn register(_registrar: &mut dyn Registrar, _context: &RegistrationContext) {}

fn actor_tick(_host: &mut dyn ServerHost, _t: &mut ActorTick<'_>) {}

pub fn use_on(_host: &mut dyn ServerHost, _click: &mod_api::BlockClick<'_>) -> Option<InteractionResult> {
    None
}

pub fn client_use(_host: &dyn ClientHost, _click: &mod_api::BlockClick<'_>) -> Option<InteractionResult> {
    None
}

pub fn controls_of(_data: &Compound) -> Vec<[i32; 3]> {
    Vec::new()
}

pub fn structure_click(_host: &mut dyn ServerHost, _player: PlayerRef, _sid: MovingStructureId, _local: [i32; 3]) -> bool {
    false
}
