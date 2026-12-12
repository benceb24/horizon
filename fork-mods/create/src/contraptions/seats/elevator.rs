//! The elevator pulley, contacts and floor selection (`contraptions/elevator/*`).

use mod_api::{ClientHost, Flow, InteractionResult, LevelRef, Registrar, RegistrationContext, ServerHost};

use crate::features::KineticBlock;

pub static KINETIC: &[KineticBlock] = &[];

pub fn register(_registrar: &mut dyn Registrar, _context: &RegistrationContext) {}

pub fn level_tick(_host: &mut dyn ServerHost, _level: LevelRef) {}

pub fn client_tick(_host: &mut dyn ClientHost) {}

pub fn use_on(_host: &mut dyn ServerHost, _click: &mod_api::BlockClick<'_>) -> Option<InteractionResult> {
    None
}

pub fn client_use(_host: &dyn ClientHost, _click: &mod_api::BlockClick<'_>) -> Option<InteractionResult> {
    None
}

pub fn mouse_scrolling(_host: &mut dyn ClientHost, _event: &mut mod_api::MouseScrollingEvent) -> Flow {
    Flow::Continue
}

pub fn gui_render(_host: &dyn ClientHost, _event: &mut mod_api::GuiRenderPostEvent<'_>) {}

pub fn screen_render(_host: &dyn ClientHost, _event: &mut mod_api::ScreenRenderPostEvent<'_>) {}

pub fn screen_mouse_pressed(_host: &dyn ClientHost, _event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
    Flow::Continue
}

pub fn screen_key_pressed(_host: &dyn ClientHost, _event: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> Flow {
    Flow::Continue
}

pub fn screen_char_typed(_host: &dyn ClientHost, _event: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> Flow {
    Flow::Continue
}

/// Whether a structure is an elevator's (`ElevatorContraption`).
pub fn is_elevator(info: &mod_api::MovingStructureInfo) -> bool {
    info.kind == KIND
}

pub const KIND: &str = "create:elevator";

/// A click on an elevator's carried controls: off to the floor picked on them.
pub fn controls_click(_host: &mut dyn ServerHost, _player: mod_api::PlayerRef, _sid: mod_api::MovingStructureId, _local: [i32; 3]) {}
