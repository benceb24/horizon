//! The schedule item and its screens. Package T8 of the Create-95 plan.
//!
//! - [`schedule`]: the data (`Schedule`, `ScheduleEntry`, every instruction and condition kind)
//!   in Create's NBT: what T7's runtime reads.
//! - [`item`]: the item (`ScheduleItem`), the edit packet, the station list for suggestions, the
//!   tooltip, and handing the schedule to a conductor (hooks for C1/T5 and T7).
//! - [`screen`]: `ScheduleScreen` with its editor and `DestinationSuggestions`.

pub mod item;
pub mod schedule;
pub mod screen;

use mod_api::{ClientHost, Flow, HostSide, InteractionResult, Registrar, RegistrationContext};

pub struct T8;

pub static FEATURE: T8 = T8;

impl crate::features::Feature for T8 {
    fn name(&self) -> &'static str {
        "trains::schedule_ui"
    }

    fn register(&self, registrar: &mut dyn Registrar, _context: &RegistrationContext) {
        item::register(registrar);
    }

    fn component_types(&self, types: &mut Vec<String>) {
        types.push(schedule::COMPONENT.into());
    }

    fn client_tick(&self, host: &mut dyn ClientHost) {
        screen::client_tick(host);
    }

    /// `ScheduleItemEntityInteraction`: a schedule used on a seated conductor.
    fn entity_interact(&self, host: HostSide, event: &mut mod_api::EntityInteractEvent<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Server(h) => {
                let player = h.players().acting_player()?;
                item::hand_to(h, player, event.hand, event.stack?, event.entity)
            }
            HostSide::Client(_) => None,
        }
    }

    fn item_tooltip(&self, host: &dyn ClientHost, event: &mut mod_api::ItemTooltipEvent<'_>) {
        item::tooltip(host, event);
    }

    fn screen_render(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
        screen::render(host, event);
    }

    fn screen_mouse_pressed(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        screen::mouse_pressed(host, event)
    }

    fn screen_mouse_scrolled(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenMouseScrolledPreEvent<'_>) -> Flow {
        screen::scrolled(host, event)
    }

    fn screen_key_pressed(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> Flow {
        screen::key_pressed(host, event)
    }

    fn screen_char_typed(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> Flow {
        screen::char_typed(host, event)
    }
}
