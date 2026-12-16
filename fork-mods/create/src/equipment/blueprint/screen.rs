//! `BlueprintScreen`: a section's recipe. The 3x3 ghost grid, the result (display) slot and the
//! secondary display slot on Create's `BLUEPRINT` panel, the player's items below it.
//!
//! A click on one of the player's items takes a ghost copy of it; a click on a grid or display
//! slot then puts it there (with nothing picked up, it clears the slot). Each change goes to
//! the server, which looks the recipe up again and sends the section back. The confirm button
//! closes the screen.
//!
//! Difference: the client knows only the player's non-empty stacks, so they are listed in
//! slot order, not each in its own slot.

use std::sync::Mutex;

use mod_api::{ClientHost, Compound, Flow, ItemStack, Text};

use super::{Open, SLOTS};
use crate::ui::{self, IconButton, icons, textures};

struct Ui {
    blueprint: i32,
    section: i32,
    slots: Vec<Option<Compound>>,
    inferred: bool,
    /// The ghost picked from the inventory.
    held: Option<Compound>,
    origin: [f32; 2],
}

static UI: Mutex<Option<Ui>> = Mutex::new(None);
static SEND: Mutex<Vec<(i32, i32, i32, i32, Option<Compound>)>> = Mutex::new(Vec::new());
static CLOSE: Mutex<bool> = Mutex::new(false);

const W: f32 = 179.0;
const H: f32 = 109.0;

/// `BlueprintMenu` slot positions: the grid, the result, the secondary item.
fn slot_pos(i: usize) -> [f32; 2] {
    match i {
        0..=8 => [29.0 + (i % 3) as f32 * 18.0, 21.0 + (i / 3) as f32 * 18.0],
        9 => [123.0, 40.0],
        _ => [135.0, 57.0],
    }
}

fn origin(size: [f32; 2]) -> [f32; 2] {
    let h = H + 4.0 + 108.0;
    [((size[0] - W) / 2.0).floor(), ((size[1] - h) / 2.0).floor()]
}

fn inv_origin(o: [f32; 2]) -> [f32; 2] {
    [o[0] + ((W - 176.0) / 2.0).floor(), o[1] + H + 4.0]
}

/// The `i`th listed stack: the main rows first, then the hotbar row, as a full inventory lists.
fn inv_slot(at: [f32; 2], i: usize) -> [f32; 2] {
    ui::player_slot(at, (i + 9) % 36)
}

fn confirm(o: [f32; 2]) -> IconButton {
    IconButton::new([o[0] + W - 33.0, o[1] + H - 24.0], icons::I_CONFIRM)
}

fn inventory(host: &dyn ClientHost) -> Vec<ItemStack> {
    host.local_player().and_then(|p| p.inventory(host)).unwrap_or_default()
}

pub fn client_tick(host: &mut dyn ClientHost) {
    for m in super::take_inbox() {
        let slots: Vec<Option<Compound>> = (0..SLOTS).map(|i| m.slots.get(i).and_then(|b| super::decode(b))).collect();
        let mut guard = UI.lock().unwrap();
        match guard.as_mut() {
            Some(ui) if ui.blueprint == m.blueprint.0 && ui.section == m.section.0 => {
                ui.slots = slots;
                ui.inferred = m.inferred;
            }
            _ => {
                drop(guard);
                if host.mod_screen_open("create") {
                    *UI.lock().unwrap() = Some(new_ui(&m, slots));
                }
            }
        }
    }
    for (b, s, op, slot, item) in std::mem::take(&mut *SEND.lock().unwrap()) {
        super::send_edit(host, b, s, op, slot, item.as_ref());
    }
    let close = std::mem::take(&mut *CLOSE.lock().unwrap());
    let mut guard = UI.lock().unwrap();
    if guard.is_none() {
        return;
    }
    let gone = host.mod_screen() != Some("create");
    if close || gone {
        *guard = None;
        drop(guard);
        if !gone {
            host.mod_screen_close("create");
        }
    }
}

fn new_ui(m: &Open, slots: Vec<Option<Compound>>) -> Ui {
    Ui { blueprint: m.blueprint.0, section: m.section.0, slots, inferred: m.inferred, held: None, origin: [0.0; 2] }
}

pub fn is_open() -> bool {
    UI.lock().unwrap().is_some()
}

pub fn render(host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
    let mut guard = UI.lock().unwrap();
    let Some(ui) = guard.as_mut() else { return };
    if host.mod_screen() != Some("create") {
        return;
    }
    let draw = &mut *event.draw;
    let size = draw.size();
    let o = origin(size);
    ui.origin = o;
    let mouse = event.screen.mouse;
    draw.fill_gradient([0.0, 0.0, size[0], size[1]], 0xC010_1010, 0xD010_1010);
    let inv = inv_origin(o);
    ui::player_inventory(draw, inv);
    let mut hover_tip: Option<Vec<Text>> = None;
    for (i, s) in inventory(host).iter().enumerate().take(36) {
        if ui::item_slot(draw, Some(s), inv_slot(inv, i), mouse) {
            hover_tip = Some(vec![s.display_name(host).unwrap_or_else(|| Text::literal(""))]);
        }
    }
    textures::BLUEPRINT.draw(draw, o);
    let title = ui::plain(host, &Text::translate("item.create.crafting_blueprint", Vec::new()));
    ui::title(draw, &title, o[0], o[1] + 4.0, W, Some(0xFF59_2424));
    for i in 0..SLOTS {
        let stack = ui.slots[i].as_ref().and_then(|c| ItemStack::from_nbt(host, c));
        let at = [o[0] + slot_pos(i)[0], o[1] + slot_pos(i)[1]];
        let count = (i >= 9).then(|| stack.as_ref().map(|s| s.count().to_string())).flatten();
        if ui::ghost_slot(draw, stack.as_ref(), at, mouse, count.as_deref()) && hover_tip.is_none() {
            // `renderTooltip`: what the slot is for, under the item's name.
            let key = match i {
                0..=8 => "crafting_blueprint.crafting_slot",
                9 if ui.inferred => "crafting_blueprint.inferred",
                9 => "crafting_blueprint.display_slot",
                _ => "crafting_blueprint.secondary_display_slot",
            };
            let mut lines = Vec::new();
            if let Some(s) = &stack {
                lines.push(s.display_name(host).unwrap_or_else(|| Text::literal("")));
            }
            lines.push(ui::colored(ui::lang(key), 0xAAAAAA, false));
            hover_tip = Some(lines);
        }
    }
    confirm(o).draw(draw, mouse, false);
    if let Some(h) = ui.held.as_ref().and_then(|c| ItemStack::from_nbt(host, c)) {
        draw.item_stack(&h, [mouse[0] - 8.0, mouse[1] - 8.0], 16.0);
    } else if let Some(lines) = hover_tip {
        ui::tooltip(draw, &lines, mouse);
    }
}

pub fn mouse_pressed(host: &dyn ClientHost, event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
    let mut guard = UI.lock().unwrap();
    let Some(ui) = guard.as_mut() else { return Flow::Continue };
    if host.mod_screen() != Some("create") {
        return Flow::Continue;
    }
    let mouse = event.screen.mouse;
    let o = ui.origin;
    if confirm(o).clicked(mouse, event.button) {
        *CLOSE.lock().unwrap() = true;
        return Flow::Cancel;
    }
    let inv = inv_origin(o);
    for (i, s) in inventory(host).iter().enumerate().take(36) {
        if ui::inside(mouse, [inv_slot(inv, i)[0], inv_slot(inv, i)[1], 16.0, 16.0]) {
            ui.held = s.to_nbt(host);
            return Flow::Cancel;
        }
    }
    for i in 0..SLOTS {
        let p = slot_pos(i);
        if !ui::inside(mouse, [o[0] + p[0], o[1] + p[1], 16.0, 16.0]) {
            continue;
        }
        // A right click, or a click with nothing picked up, clears the slot.
        let put = if event.button == 0 { ui.held.clone() } else { None };
        let mut put = put;
        if let Some(c) = put.as_mut() {
            // Display slots keep the count; grid slots are single ghosts.
            if i < 9 {
                c.insert("count".into(), mod_api::Tag::Int(1));
            }
        }
        let op = if put.is_some() { 0 } else { 1 };
        ui.slots[i] = put.clone();
        SEND.lock().unwrap().push((ui.blueprint, ui.section, op, i as i32, put));
        return Flow::Cancel;
    }
    // A click elsewhere drops what is picked up.
    ui.held = None;
    Flow::Cancel
}
