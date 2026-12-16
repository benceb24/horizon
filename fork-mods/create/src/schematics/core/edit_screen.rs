//! `SchematicEditScreen`: sneak-use with a schematic in the main hand (`SchematicItem.onItemUse`)
//! opens it. Three fields for the anchor (the deployed anchor, or the player's block when not
//! deployed; whole numbers, a lone `-` allowed while typing, 6 characters), a rotation and a mirror
//! picked by scrolling, and a confirm button. Closing it any way (confirm, Escape) places the
//! schematic there when the three fields hold numbers (`removed`): deployed, at that anchor, with
//! those settings. Pasting `x,y,z` into the fields (`keyPressed`) is
//! left out: a wasm mod can't read the clipboard.

use std::sync::Mutex;

use mod_api::client::widgets::{TextField, WidgetId, Widgets};
use mod_api::{ClientHost, Text};

use super::transform::{Mirror, Rotation, Settings};
use crate::ui::{self, icons, textures, IconButton, ScrollInput};

struct Edit {
    widgets: Widgets,
    fields: [WidgetId; 3],
    rotation: ScrollInput,
    mirror: ScrollInput,
    origin: [f32; 2],
    name: String,
}

static EDIT: Mutex<Option<Edit>> = Mutex::new(None);
/// 1: open the screen next client tick.
static REQUEST: Mutex<bool> = Mutex::new(false);

fn options(prefix: &str, names: &[&str]) -> Vec<Text> {
    names.iter().map(|n| ui::lang(&format!("{prefix}.{n}"))).collect()
}

/// `onItemUse` on the client: open the screen.
pub fn request() {
    *REQUEST.lock().unwrap() = true;
}

/// Whether the edit screen is open (other screens on the mod screen stand aside).
pub fn open() -> bool {
    EDIT.lock().unwrap().is_some()
}

/// `init`: the fields filled from the deployed anchor, or the player's block.
fn new_edit(anchor: [i32; 3], settings: Settings, name: String) -> Edit {
    let mut widgets = Widgets::new();
    let fields = [0, 1, 2].map(|i| {
        let mut f = TextField::new([0.0, 0.0, 34.0, 10.0], 6);
        f.bordered = false;
        f.text_color = 0xFFFF_FFFF;
        f.set_value(&anchor[i].to_string());
        widgets.add_text_field(f)
    });
    let mut rotation = ScrollInput::selection(
        [0.0, 0.0, 118.0, 18.0],
        options("schematic.rotation", &["none", "cw90", "cw180", "cw270"]),
    )
    .titled(ui::lang("schematic.rotation"));
    rotation.set_state(settings.rotation.ordinal() as i32);
    let mut mirror = ScrollInput::selection(
        [0.0, 0.0, 118.0, 18.0],
        options("schematic.mirror", &["none", "leftRight", "frontBack"]),
    )
    .titled(ui::lang("schematic.mirror"));
    mirror.set_state(settings.mirror.ordinal() as i32);
    Edit { widgets, fields, rotation, mirror, origin: [0.0; 2], name }
}

/// The client tick: opens a requested screen, and applies a screen that was closed.
pub fn client_tick(host: &mut dyn ClientHost) {
    close_requested(host);
    if std::mem::take(&mut *REQUEST.lock().unwrap()) {
        let Some((anchor, settings, name)) = super::handler::edit_start(&*host) else { return };
        if host.mod_screen_open("create") {
            *EDIT.lock().unwrap() = Some(new_edit(anchor, settings, name));
        }
        return;
    }
    let closed = EDIT.lock().unwrap().is_some() && host.mod_screen() != Some("create");
    if closed && let Some(e) = EDIT.lock().unwrap().take() {
        apply(&*host, &e);
    }
}

/// `removed`: three numbers place the schematic there.
fn apply(host: &dyn ClientHost, e: &Edit) {
    let mut anchor = [0; 3];
    for (i, id) in e.fields.iter().enumerate() {
        let Some(v) = e.widgets.text_field(*id).and_then(|f| f.value().parse::<i32>().ok()) else { return };
        anchor[i] = v;
    }
    let settings = Settings {
        rotation: Rotation::from_ordinal(e.rotation.state as usize),
        mirror: Mirror::from_ordinal(e.mirror.state as usize),
    };
    super::handler::edit_apply(host, anchor, settings);
}

fn confirm_button(e: &Edit) -> IconButton {
    let bg = textures::SCHEMATIC;
    let y = e.origin[1] + 2.0;
    IconButton::new([e.origin[0] + bg.w - 33.0, y + bg.h - 26.0], icons::I_CONFIRM)
}

pub fn screen_render(host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
    let mut guard = EDIT.lock().unwrap();
    let Some(e) = guard.as_mut() else { return };
    if host.mod_screen() != Some("create") {
        return;
    }
    let draw = &mut *event.draw;
    let mouse = event.screen.mouse;
    let bg = textures::SCHEMATIC;
    let [sw, sh] = draw.size();
    draw.fill_gradient([0.0, 0.0, sw, sh], 0xC010_1010, 0xD010_1010);
    // `setWindowOffset(-6, 0)`.
    let o = [((sw - bg.w) / 2.0).floor() - 6.0, ((sh - bg.h) / 2.0).floor()];
    e.origin = o;
    bg.draw(draw, o);
    let w = draw.text_width(&e.name);
    draw.text(&e.name, [o[0] + ((bg.w - 8.0 - w) / 2.0).floor(), o[1] + 4.0], 0xFF50_5050, false);
    if let Some(key) = super::schematic_key()
        && let Some(stack) = mod_api::ItemStack::new(key, 1)
    {
        draw.item_stack(&stack, [o[0] + bg.w + 6.0, o[1] + bg.h - 40.0], 48.0);
    }
    let (x, y) = (o[0], o[1] + 2.0);
    for (i, id) in e.fields.iter().enumerate() {
        if let Some(f) = e.widgets.text_field_mut(*id) {
            f.rect = [x + 50.0 + 40.0 * i as f32, y + 26.0, 34.0, 10.0];
        }
    }
    e.rotation.rect = [x + 45.0, y + 43.0, 118.0, 18.0];
    e.mirror.rect = [x + 45.0, y + 65.0, 118.0, 18.0];
    let _ = e.widgets.draw(draw, host, mouse);
    for (input, label_y) in [(&e.rotation, y + 48.0), (&e.mirror, y + 70.0)] {
        let text = ui::plain(host, &input.value_text());
        draw.text(&text, [x + 50.0, label_y], 0xFFFF_FFFF, true);
    }
    let confirm = confirm_button(e);
    confirm.draw(draw, mouse, false);
    for input in [&e.rotation, &e.mirror] {
        if input.hovered(mouse) {
            ui::tooltip(draw, &input.tooltip(), mouse);
        }
    }
}

pub fn mouse_pressed(host: &dyn ClientHost, event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> bool {
    let mut guard = EDIT.lock().unwrap();
    let Some(e) = guard.as_mut() else { return false };
    if host.mod_screen() != Some("create") {
        return false;
    }
    let m = event.screen.mouse;
    if confirm_button(e).clicked(m, event.button) {
        // `onClose`: the client tick sees the screen gone and applies it.
        drop(guard);
        CLOSE.lock().unwrap().replace(());
        return true;
    }
    e.widgets.mouse_pressed(host, m, event.button, 0);
    true
}

/// A close asked from a screen hook (which can't close the screen itself).
static CLOSE: Mutex<Option<()>> = Mutex::new(None);

/// Closes the screen a click asked to close (from the client tick, which can).
pub fn close_requested(host: &mut dyn ClientHost) {
    if CLOSE.lock().unwrap().take().is_some() {
        host.mod_screen_close("create");
        if let Some(e) = EDIT.lock().unwrap().take() {
            apply(&*host, &e);
        }
    }
}

pub fn scrolled(host: &dyn ClientHost, event: &mut mod_api::ScreenMouseScrolledPreEvent<'_>) -> bool {
    let mut guard = EDIT.lock().unwrap();
    let Some(e) = guard.as_mut() else { return false };
    if host.mod_screen() != Some("create") {
        return false;
    }
    let m = event.screen.mouse;
    let delta = event.scroll[1] as f32;
    let shift = host.is_key_down("key.keyboard.left.shift");
    let _ = e.rotation.scrolled(host, m, delta, shift) || e.mirror.scrolled(host, m, delta, shift);
    true
}

/// The `setFilter` of the fields: empty, a lone `-`, or a whole number.
fn valid(s: &str) -> bool {
    s.is_empty() || s == "-" || s.parse::<i32>().is_ok()
}

pub fn key_pressed(host: &dyn ClientHost, event: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> bool {
    let mut guard = EDIT.lock().unwrap();
    let Some(e) = guard.as_mut() else { return false };
    if host.mod_screen() != Some("create") {
        return false;
    }
    if event.key == "key.keyboard.escape" {
        return false;
    }
    // `isPaste` (`x,y,z` from the clipboard) is left out: a wasm mod can't read the clipboard.
    let before: Vec<String> = e.fields.iter().map(|id| e.widgets.text_field(*id).map(|f| f.value().to_owned()).unwrap_or_default()).collect();
    e.widgets.key_pressed(host, event.key, event.modifiers);
    revert_invalid(e, &before);
    true
}

pub fn char_typed(host: &dyn ClientHost, event: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> bool {
    let mut guard = EDIT.lock().unwrap();
    let Some(e) = guard.as_mut() else { return false };
    if host.mod_screen() != Some("create") {
        return false;
    }
    let before: Vec<String> = e.fields.iter().map(|id| e.widgets.text_field(*id).map(|f| f.value().to_owned()).unwrap_or_default()).collect();
    e.widgets.char_typed(host, event.c);
    revert_invalid(e, &before);
    true
}

fn revert_invalid(e: &mut Edit, before: &[String]) {
    for (id, old) in e.fields.iter().zip(before) {
        if let Some(f) = e.widgets.text_field_mut(*id)
            && !valid(f.value())
        {
            f.set_value(old);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::valid;

    #[test]
    fn the_fields_take_whole_numbers_and_a_lone_minus() {
        assert!(valid("") && valid("-") && valid("-12") && valid("305"));
        assert!(!valid("1-") && !valid("a") && !valid("1.5") && !valid("--"));
    }
}
