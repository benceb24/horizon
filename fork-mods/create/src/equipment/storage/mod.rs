//! The toolbox and the clipboard. Package X2 of the Create-95 plan.
//!
//! - [`toolbox`]: the block, its block entity, menu and drawing; [`inventory`]: its compartment
//!   rules; [`handler`]: equipping hotbar slots from it; [`radial`]: the toolbelt key, the radial
//!   menu, the hotbar overlay and the toolbox screen's extras.
//! - [`clipboard`]: the item, the block, the edit packet and copying settings between blocks;
//!   [`clipboard_screen`]: its editor.

pub mod clipboard;
pub mod clipboard_screen;
pub mod handler;
pub mod inventory;
pub mod radial;
pub mod toolbox;

use mod_api::{ClientHost, Flow, HostSide, LevelRef, Registrar, RegistrationContext, ServerHost};

pub struct X2;

pub static FEATURE: X2 = X2;

fn first(a: Flow, b: impl FnOnce() -> Flow) -> Flow {
    if a == Flow::Cancel { Flow::Cancel } else { b() }
}

impl crate::features::Feature for X2 {
    fn name(&self) -> &'static str {
        "equipment::storage"
    }

    fn register(&self, registrar: &mut dyn Registrar, _context: &RegistrationContext) {
        toolbox::register(registrar);
        handler::register(registrar);
        radial::register(registrar);
        clipboard::register(registrar);
    }

    fn component_types(&self, types: &mut Vec<String>) {
        types.push(toolbox::INVENTORY_COMPONENT.into());
        types.push(toolbox::UUID_COMPONENT.into());
        types.push(clipboard::COMPONENT.into());
    }

    fn parts(&self) -> &'static [crate::features::Part] {
        toolbox::parts()
    }

    fn level_tick(&self, host: &mut dyn ServerHost, level: LevelRef) {
        handler::level_tick(host, level);
    }

    fn client_tick(&self, host: &mut dyn ClientHost) {
        radial::client_tick(host);
        clipboard_screen::client_tick(host);
    }

    fn player_logged_in(&self, host: &mut dyn ServerHost, event: &mut mod_api::PlayerLoggedInEvent<'_>) {
        if let Some(player) = host.player(event.player) {
            handler::player_joined(host, player);
        }
    }

    fn right_click_block(&self, host: HostSide, event: &mut mod_api::RightClickBlockEvent<'_>) -> Flow {
        clipboard::right_click_block(host, event)
    }

    fn use_item_on_block(&self, mut host: HostSide, event: &mut mod_api::UseItemOnBlockEvent<'_>) -> Flow {
        let a = toolbox::use_item_on_block(host.reborrow(), event);
        first(a, || clipboard::use_item_on_block(host, event))
    }

    fn left_click_block(&self, host: &mut dyn ServerHost, event: &mut mod_api::LeftClickBlockEvent) -> Flow {
        if clipboard::left_click_block(host, event) == Flow::Cancel {
            return Flow::Cancel;
        }
        // `ToolboxBlock.attack`.
        let Some(player) = host.players().acting_player() else { return Flow::Continue };
        if player.is_fake(&*host) == Some(true) {
            return Flow::Continue;
        }
        let Some(level) = player.level(&*host) else { return Flow::Continue };
        let Some(id) = level.block(&*host, event.pos).map(|b| b.id(&*host)) else { return Flow::Continue };
        if toolbox::is_toolbox(&id) && toolbox::attack(host, player, level, event.pos, &id) {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn container_click(&self, host: &mut dyn ServerHost, event: &mut mod_api::ContainerClickEvent<'_>) -> Flow {
        toolbox::container_click(host, event)
    }

    fn block_drops(&self, level: &dyn mod_api::LevelHost, event: &mut mod_api::BlockDropsEvent<'_>) -> Flow {
        let a = toolbox::drops(level, event);
        first(a, || clipboard::drops(level, event))
    }

    fn screen_render(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
        radial::render(host, event);
        radial::render_toolbox_screen(host, event);
        clipboard_screen::render(host, event);
    }

    fn screen_mouse_pressed(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        let a = radial::mouse_pressed(host, event);
        first(a, || clipboard_screen::mouse_pressed(host, event))
    }

    fn screen_mouse_scrolled(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenMouseScrolledPreEvent<'_>) -> Flow {
        let a = radial::scrolled(host, event);
        first(a, || clipboard_screen::scrolled(host, event))
    }

    fn screen_key_pressed(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> Flow {
        let a = radial::key_pressed_in_screen(host, event);
        first(a, || clipboard_screen::key_pressed(host, event))
    }

    fn screen_char_typed(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> Flow {
        clipboard_screen::char_typed(host, event)
    }

    fn gui_render(&self, host: &dyn ClientHost, event: &mut mod_api::GuiRenderPostEvent<'_>) {
        radial::hud(host, event);
    }
}
