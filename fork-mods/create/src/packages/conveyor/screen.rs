//! `PackagePortScreen`: the address field on the header, the send-and-receive and send-only
//! buttons (while it has a target), the confirm button and the frogport beside the window.
//! Closing sends the address and the choice (`PackagePortConfigurationPacket`).

use std::sync::Mutex;

use mod_api::client::widgets::{TextField, WidgetId, Widgets};
use mod_api::{ClientHost, Flow, Text};

use super::port;
use crate::ui::{IconButton, icons, textures};

struct Ui {
    pos: [i32; 3],
    widgets: Widgets,
    field: WidgetId,
    accepts: bool,
    has_target: bool,
    origin: [f32; 2],
}

static UI: Mutex<Option<Ui>> = Mutex::new(None);
static CLOSE: Mutex<bool> = Mutex::new(false);

fn is_port_screen(screen: &mod_api::ScreenView<'_>) -> bool {
    screen.menu == Some(port::MENU)
}

fn buttons(o: [f32; 2], accepts: bool, has_target: bool) -> (IconButton, IconButton, IconButton) {
    let bg = textures::FROGPORT_BG;
    let confirm = IconButton::new([o[0] + bg.w - 33.0, o[1] + bg.h - 24.0], icons::I_CONFIRM);
    let mut both = IconButton::new([o[0] + 37.0, o[1] + bg.h - 24.0], icons::I_SEND_AND_RECEIVE);
    both.green = accepts;
    both.visible = has_target;
    both.tooltip = vec![crate::ui::lang("gui.package_port.send_and_receive")];
    let mut send = IconButton::new([o[0] + 37.0 + 18.0, o[1] + bg.h - 24.0], icons::I_SEND_ONLY);
    send.green = !accepts;
    send.visible = has_target;
    send.tooltip = vec![crate::ui::lang("gui.package_port.send_only")];
    (confirm, both, send)
}

/// The screen opened for the port at `pos`: its field starts with the saved address.
fn open(host: &dyn ClientHost, pos: [i32; 3]) -> Ui {
    let level = host.level(host.dimension());
    let data = level.and_then(|l| host.block_entity(l, pos)).and_then(|e| e.data(host)).unwrap_or_default();
    let address = match data.get(&port::ADDRESS.into()) {
        Some(mod_api::Tag::String(s)) => s.to_string_lossy(),
        _ => String::new(),
    };
    let accepts = port::filter(&data).is_some();
    let mut widgets = Widgets::new();
    let mut f = TextField::new([0.0, 0.0, textures::FROGPORT_BG.w - 20.0, 10.0], 25);
    f.bordered = false;
    f.text_color = 0xFF3D_3C48;
    f.set_value(&address);
    let field = widgets.add_text_field(f);
    let has_target = matches!(data.get(&port::TARGET.into()), Some(mod_api::Tag::Compound(t)) if !t.is_empty());
    Ui { pos, widgets, field, accepts, has_target, origin: [0.0, 0.0] }
}

/// `renderBg`: the header and window, the player's inventory, the frogport.
pub fn draw_background(host: &dyn ClientHost, event: &mut mod_api::ScreenDrawEvent<'_>) {
    let draw = &mut *event.draw;
    let [x, y] = event.origin;
    let bg = textures::FROGPORT_BG;
    let header = textures::FROGPORT_HEADER;
    header.draw(draw, [x, y - header.h]);
    bg.draw(draw, [x, y]);
    let player = textures::PLAYER_INVENTORY;
    crate::ui::player_inventory(draw, [x + 30.0, y + 8.0 + bg.h + player.h - player.h]);
    if let Some(stack) = frogport_stack(host) {
        draw.item_stack(&stack, [x + bg.w + 6.0, y + bg.h - 56.0], 64.0);
    }
}

fn stack_of(host: &dyn ClientHost, id: &str) -> Option<mod_api::ItemStack> {
    let mut nbt = mod_api::Compound::new();
    nbt.insert("id".into(), mod_api::Tag::String(id.into()));
    nbt.insert("count".into(), mod_api::Tag::Int(1));
    mod_api::ItemStack::from_nbt(host, &nbt)
}

/// The port's own block (a frogport or a postbox), drawn beside the window.
fn port_block(host: &dyn ClientHost) -> String {
    host.screen_pos()
        .and_then(|p| host.level(host.dimension()).and_then(|l| l.block(host, p)))
        .map(|b| b.id(host))
        .unwrap_or_else(|| port::BLOCK.to_owned())
}

fn frogport_stack(host: &dyn ClientHost) -> Option<mod_api::ItemStack> {
    stack_of(host, &port_block(host))
}

fn name_x(draw: &dyn mod_api::DrawContext, o: [f32; 2], text: &str, field_w: f32) -> f32 {
    o[0] + textures::FROGPORT_BG.w / 2.0 - (draw.text_width(text).min(field_w) + 10.0) / 2.0
}

/// The field, the buttons and the target's icon over the window.
pub fn render(host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
    if !is_port_screen(event.screen) {
        return;
    }
    let Some(pos) = host.screen_pos() else { return };
    let mut guard = UI.lock().unwrap();
    if guard.as_ref().is_none_or(|u| u.pos != pos) {
        *guard = Some(open(host, pos));
    }
    let Some(ui) = guard.as_mut() else { return };
    let o = [event.screen.rect[0], event.screen.rect[1]];
    ui.origin = o;
    let draw = &mut *event.draw;
    let mouse = event.screen.mouse;
    let value = ui.widgets.text_field(ui.field).map(|f| f.value().to_owned()).unwrap_or_default();
    let focused = ui.widgets.focused().is_some();
    let field_w = textures::FROGPORT_BG.w - 20.0;
    if !focused {
        let shown = if value.is_empty() {
            let block = port_block(host);
            crate::ui::plain(host, &Text::translate(format!("block.create.{}", block.trim_start_matches("create:")), Vec::new()))
        } else {
            value.clone()
        };
        let nx = name_x(draw, o, &shown, field_w);
        if value.is_empty() {
            draw.text(&shown, [nx, o[1] - 11.0], 0xFF3D_3C48, false);
        }
        let tw = draw.text_width(&shown);
        textures::FROGPORT_EDIT_NAME.draw(draw, [nx + tw + 5.0, o[1] - 14.0]);
    }
    let nx = name_x(draw, o, &value, field_w);
    if let Some(f) = ui.widgets.text_field_mut(ui.field) {
        f.rect = [if focused || !value.is_empty() { nx } else { -10000.0 }, o[1] - 11.0, field_w, 10.0];
    }
    let _ = ui.widgets.draw(draw, host, mouse);
    if ui.has_target {
        let at = [o[0] + 13.0, o[1] + 58.0];
        textures::FROGPORT_SLOT.draw(draw, at);
        let postbox = crate::packages::shop::postbox::is_postbox_id(&port_block(host));
        let icon = if postbox { "create:track_station" } else { "create:chain_conveyor" };
        if let Some(s) = stack_of(host, icon) {
            draw.item_stack(&s, [at[0] + 1.0, at[1] + 1.0], 16.0);
        }
    }
    let (confirm, both, send) = buttons(o, ui.accepts, ui.has_target);
    for b in [&confirm, &both, &send] {
        b.draw(draw, mouse, false);
    }
    for b in [&both, &send] {
        if b.hovered(mouse) {
            crate::ui::tooltip(draw, &b.tooltip, mouse);
        }
    }
}

pub fn mouse_pressed(host: &dyn ClientHost, event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
    if !is_port_screen(event.screen) {
        return Flow::Continue;
    }
    let mut guard = UI.lock().unwrap();
    let Some(ui) = guard.as_mut() else { return Flow::Continue };
    let m = event.screen.mouse;
    let (confirm, both, send) = buttons(ui.origin, ui.accepts, ui.has_target);
    let click = || {
        let play = mod_api::SoundPlay::ui("minecraft:ui.button.click");
        let _ = host.play_local_sound(&play, 0);
    };
    if confirm.clicked(m, event.button) {
        *CLOSE.lock().unwrap() = true;
        click();
        return Flow::Cancel;
    }
    if both.clicked(m, event.button) {
        ui.accepts = true;
        click();
        return Flow::Cancel;
    }
    if send.clicked(m, event.button) {
        ui.accepts = false;
        click();
        return Flow::Cancel;
    }
    // A click on the header's name focuses the field.
    let o = ui.origin;
    let on_name = crate::ui::inside(m, [o[0], o[1] - 17.0, textures::FROGPORT_BG.w, 17.0]);
    if on_name {
        // Focus only: the empty field sits off screen until focused, so passing the click on
        // would take the focus away again.
        ui.widgets.set_focus(host, Some(ui.field));
        return Flow::Cancel;
    }
    if ui.widgets.focused().is_some() {
        ui.widgets.set_focus(host, None);
    }
    Flow::Continue
}

pub fn key_pressed(host: &dyn ClientHost, event: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> Flow {
    let mut guard = UI.lock().unwrap();
    let Some(ui) = guard.as_mut() else { return Flow::Continue };
    if ui.widgets.focused().is_none() || event.key == "key.keyboard.escape" {
        return Flow::Continue;
    }
    if event.key == "key.keyboard.enter" || event.key == "key.keyboard.keypad.enter" {
        ui.widgets.set_focus(host, None);
        return Flow::Cancel;
    }
    let _ = ui.widgets.key_pressed(host, event.key, event.modifiers);
    Flow::Cancel
}

pub fn char_typed(host: &dyn ClientHost, event: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> Flow {
    let mut guard = UI.lock().unwrap();
    let Some(ui) = guard.as_mut() else { return Flow::Continue };
    if ui.widgets.focused().is_none() {
        return Flow::Continue;
    }
    let _ = ui.widgets.char_typed(host, event.c);
    Flow::Cancel
}

/// `removed`: the screen closed (or the confirm button closes it): the settings go to the
/// server.
pub fn client_tick(host: &mut dyn ClientHost) {
    if std::mem::take(&mut *CLOSE.lock().unwrap()) {
        let _ = host.close_screen();
    }
    let mut guard = UI.lock().unwrap();
    let Some(ui) = guard.as_ref() else { return };
    if host.screen_pos() == Some(ui.pos) {
        return;
    }
    let address = ui.widgets.text_field(ui.field).map(|f| f.value().to_owned()).unwrap_or_default();
    let packet = super::select::PortConfig { x: ui.pos[0], y: ui.pos[1], z: ui.pos[2], address, accepts: ui.accepts };
    *guard = None;
    drop(guard);
    if let Some(t) = super::select::CONFIG.get() {
        let _ = t.send(host, &packet);
    }
}
