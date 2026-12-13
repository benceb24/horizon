//! The redstone requester's screen (`RedstoneRequesterMenu`, `RedstoneRequesterScreen`):
//! Create's `REQUESTER` panel with nine ghost slots, the address box, the "allow partial" pair
//! and the confirm button, the player's inventory below.
//!
//! Create's menu is a ghost-item container; the port draws it as the mod's own screen (as the
//! filter screens): clicking one of your items picks it up as a ghost copy (shift-click puts it
//! in the first free slot), clicking a slot then sets it, and clicking it with nothing picked
//! clears it. The wheel over a slot changes its amount (1 to 256, shift by 10). Closing the
//! screen sends everything to the server (`removed` → `RedstoneRequesterConfigurationPacket`).
//!
//! The server opens it (`use` → `openMenu`) by telling the client (`create:requester_open`).

use std::sync::{Mutex, OnceLock};

use mod_api::client::widgets::{TextField, WidgetId, Widgets};
use mod_api::{ClientHost, Compound, Host, ItemStack, PayloadCodec, PayloadId, Registrar, Tag, Text, ToClient, ToServer, VarInt};

use super::requester::{self, Requester, Slot};
use crate::ui::{self, icons, textures};

#[derive(Debug, Clone, PayloadCodec)]
pub struct Open {
    pub pos: String,
}

#[derive(Debug, Clone, PayloadCodec)]
pub struct Configure {
    pub pos: String,
    pub address: String,
    pub allow_partial: VarInt,
    pub slots: String,
}

static OPEN: OnceLock<ToClient<Open>> = OnceLock::new();
static SEND: OnceLock<ToServer<Configure>> = OnceLock::new();

fn pos_string(p: [i32; 3]) -> String {
    format!("{} {} {}", p[0], p[1], p[2])
}

fn parse_pos(s: &str) -> Option<[i32; 3]> {
    let v: Vec<i32> = s.split_whitespace().filter_map(|w| w.parse().ok()).collect();
    <[i32; 3]>::try_from(v).ok()
}

pub fn register(registrar: &mut dyn Registrar) {
    let mut payloads = registrar.payload_handlers();
    let mut view = payloads.registrar("1");
    let token = view.play_to_server_typed::<Configure>(PayloadId("create:requester_configure".into()), |c, cx| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
        if let Some(pos) = parse_pos(&c.pos) {
            requester::configure(host, player, pos, &c.address, c.allow_partial.0 != 0, &requester::decode_slots(&c.slots));
        }
        Ok(())
    });
    let _ = SEND.set(token);
    let token = view.play_to_client_typed::<Open>(PayloadId("create:requester_open".into()), |o, _cx| {
        if let Some(pos) = parse_pos(&o.pos) {
            *PENDING_OPEN.lock().unwrap() = Some(pos);
        }
        Ok(())
    });
    let _ = OPEN.set(token);
}

/// The server's `openMenu`: the player's client opens the screen of the requester at `pos`.
pub fn open_for(host: &mut dyn mod_api::ServerHost, player: mod_api::PlayerRef, pos: [i32; 3]) {
    if let Some(t) = OPEN.get() {
        let _ = t.send(host, player, &Open { pos: pos_string(pos) });
    }
}

// --- The client. ---

/// `AddressEditBox`'s length limit.
const MAX_LENGTH: usize = 32;
const W: f32 = 232.0;
const BG_H: f32 = 120.0;

struct Ui {
    pos: [i32; 3],
    widgets: Widgets,
    field: WidgetId,
    /// Each slot: what it holds (as sent) and the ghost stack drawn.
    slots: Vec<(Slot, Option<ItemStack>)>,
    amounts: [i32; 9],
    allow_partial: bool,
    /// The player's stack picked up as a ghost (its index and a copy).
    picked: Option<(usize, ItemStack)>,
    pressed: bool,
}

static UI: Mutex<Option<Ui>> = Mutex::new(None);
static PENDING_OPEN: Mutex<Option<[i32; 3]>> = Mutex::new(None);
static PENDING_SEND: Mutex<Vec<Configure>> = Mutex::new(Vec::new());
static CLOSE: Mutex<bool> = Mutex::new(false);
/// The GUI size last drawn at (the click hooks lay out with it).
static SIZE: Mutex<[f32; 2]> = Mutex::new([427.0, 240.0]);

fn origin(size: [f32; 2]) -> [f32; 2] {
    let h = BG_H + textures::PLAYER_INVENTORY.h;
    [((size[0] - W) / 2.0).floor(), ((size[1] - h) / 2.0).floor()]
}

fn inventory(host: &dyn ClientHost) -> Vec<ItemStack> {
    host.local_player().and_then(|p| p.inventory(host)).unwrap_or_default()
}

fn data_at(host: &dyn ClientHost, pos: [i32; 3]) -> Option<Compound> {
    let level = host.local_player().and_then(|p| p.level(host))?;
    if !level.block(host, pos).is_some_and(|b| b.id(host) == requester::REQUESTER) {
        return None;
    }
    host.block_entity(level, pos)?.data(host)
}

fn send(ui: &Ui) {
    let slots: Vec<Slot> = ui
        .slots
        .iter()
        .enumerate()
        .map(|(i, (s, _))| match s {
            Slot::Empty => Slot::Empty,
            Slot::Kept(k, _) => Slot::Kept(*k, ui.amounts[i]),
            Slot::Inventory(k, _) => Slot::Inventory(*k, ui.amounts[i]),
        })
        .collect();
    let address = ui.widgets.text_field(ui.field).map(|f| f.value().to_owned()).unwrap_or_default();
    PENDING_SEND.lock().unwrap().push(Configure {
        pos: pos_string(ui.pos),
        address,
        allow_partial: VarInt(ui.allow_partial as i32),
        slots: requester::encode_slots(&slots),
    });
}

pub fn client_tick(host: &mut dyn ClientHost) {
    if let Some(pos) = PENDING_OPEN.lock().unwrap().take()
        && let Some(data) = data_at(host, pos)
        && host.mod_screen_open("create")
    {
        let r = Requester::load(host, &data);
        let mut widgets = Widgets::new();
        let mut f = TextField::new([0.0, 0.0, 110.0, 10.0], MAX_LENGTH);
        f.bordered = false;
        f.text_color = 0xFF55_5555;
        f.set_value(&r.address);
        let field = widgets.add_text_field(f);
        let mut slots = vec![(Slot::Empty, None); 9];
        let mut amounts = [1; 9];
        for (i, b) in r.request.stacks.iter().enumerate().take(9) {
            let mut one = b.stack.clone();
            let _ = one.set_count(1);
            slots[i] = (Slot::Kept(i, b.count), Some(one));
            amounts[i] = b.count.max(1);
        }
        *UI.lock().unwrap() = Some(Ui {
            pos,
            widgets,
            field,
            slots,
            amounts,
            allow_partial: r.allow_partial,
            picked: None,
            pressed: false,
        });
    }
    if std::mem::take(&mut *CLOSE.lock().unwrap()) {
        host.mod_screen_close("create");
    }
    {
        let mut guard = UI.lock().unwrap();
        if let Some(ui) = guard.as_mut() {
            // `containerTick`: an empty slot's amount goes back to 1.
            for i in 0..9 {
                if ui.slots[i].1.is_none() {
                    ui.amounts[i] = 1;
                }
            }
            let gone = data_at(host, ui.pos).is_none();
            if host.mod_screen() != Some("create") || gone {
                if !gone {
                    send(ui);
                }
                *guard = None;
                if gone {
                    drop(guard);
                    host.mod_screen_close("create");
                }
            }
        }
    }
    let pending: Vec<Configure> = std::mem::take(&mut *PENDING_SEND.lock().unwrap());
    if let Some(token) = SEND.get() {
        for c in pending {
            let _ = token.send(host, &c);
        }
    }
}

pub fn is_open() -> bool {
    UI.lock().unwrap().is_some()
}

struct Layout {
    left: f32,
    top: f32,
    inv: [f32; 2],
}

fn layout(size: [f32; 2]) -> Layout {
    let [left, top] = origin(size);
    Layout { left, top, inv: [left - 3.0, top + 124.0] }
}

fn slot_at(l: &Layout, i: usize) -> [f32; 2] {
    [l.left + 27.0 + 20.0 * i as f32, l.top + 28.0]
}

fn buttons(l: &Layout, ui: &Ui) -> [ui::IconButton; 3] {
    let mut confirm = ui::IconButton::new([l.left + W - 30.0, l.top + BG_H - 25.0], icons::I_CONFIRM);
    confirm.tooltip = Vec::new();
    let mut partial = ui::IconButton::new([l.left + 12.0, l.top + BG_H - 25.0], icons::I_PARTIAL_REQUESTS);
    partial.green = ui.allow_partial;
    partial.tooltip = vec![ui::lang("gui.redstone_requester.allow_partial")];
    let mut full = ui::IconButton::new([l.left + 30.0, l.top + BG_H - 25.0], icons::I_FULL_REQUESTS);
    full.green = !ui.allow_partial;
    full.tooltip = vec![ui::lang("gui.redstone_requester.dont_allow_partial")];
    [confirm, partial, full]
}

fn requester_stack(host: &dyn Host) -> Option<ItemStack> {
    let mut nbt = Compound::new();
    nbt.insert("id".into(), Tag::String(requester::REQUESTER.into()));
    nbt.insert("count".into(), Tag::Int(1));
    ItemStack::from_nbt(host, &nbt)
}

pub fn render(host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
    let mut guard = UI.lock().unwrap();
    let Some(ui) = guard.as_mut() else { return };
    if host.mod_screen() != Some("create") {
        return;
    }
    let draw = &mut *event.draw;
    let mouse = event.screen.mouse;
    let [sw, sh] = draw.size();
    *SIZE.lock().unwrap() = [sw, sh];
    draw.fill_gradient([0.0, 0.0, sw, sh], 0xC010_1010, 0xD010_1010);
    let l = layout([sw, sh]);
    // `renderBg`.
    textures::REDSTONE_REQUESTER.draw(draw, [l.left + 3.0, l.top]);
    ui::player_inventory(draw, l.inv);
    let inv = inventory(host);
    let mut tip: Vec<Text> = Vec::new();
    for (i, s) in inv.iter().enumerate().take(36) {
        let at = ui::player_slot(l.inv, i);
        if ui::item_slot(draw, Some(s), at, mouse) && ui.picked.is_none() {
            tip = vec![s.display_name(host).unwrap_or_else(|| Text::literal(s.item().id(host)))];
        }
    }
    let item = requester_stack(host);
    let title = item
        .as_ref()
        .and_then(|s| s.display_name_plain(host))
        .unwrap_or_else(|| ui::plain(host, &Text::translate("block.create.redstone_requester", Vec::new())));
    let tw = draw.text_width(&title);
    draw.text(&title, [l.left + 117.0 - (tw / 2.0).floor(), l.top + 4.0], 0xFF3D_3C48, false);
    if let Some(s) = &item {
        draw.item_stack(s, [l.left + 245.0, l.top + 80.0], 48.0);
    }
    // The ghost slots with their amounts (`renderForeground`).
    for i in 0..9 {
        let at = slot_at(&l, i);
        let count = ui.amounts[i].to_string();
        let stack = ui.slots[i].1.as_ref();
        if ui::ghost_slot(draw, stack, at, mouse, stack.map(|_| count.as_str()))
            && let Some(s) = stack
        {
            let name = s.display_name(host).unwrap_or_else(|| Text::literal(s.item().id(host)));
            let arg = name.append(Text::literal(format!(" x{}", ui.amounts[i])));
            tip = vec![
                ui::colored(Text::translate("create.gui.factory_panel.send_item", vec![arg]), ui::HEADER_RGB, false),
                ui::colored(ui::lang("gui.factory_panel.scroll_to_change_amount"), 0x555555, true),
                ui::colored(ui::lang("gui.scrollInput.shiftScrollsFaster"), 0x555555, true),
            ];
        }
    }
    let pressed = ui.pressed;
    for b in buttons(&l, ui) {
        b.draw(draw, mouse, pressed);
        if b.hovered(mouse) && !b.tooltip.is_empty() {
            tip = b.tooltip.clone();
        }
    }
    if let Some(f) = ui.widgets.text_field_mut(ui.field) {
        f.rect = [l.left + 55.0, l.top + 68.0, 110.0, 10.0];
    }
    let _ = ui.widgets.draw(draw, host, mouse);
    let over_box = ui::inside(mouse, [l.left + 55.0, l.top + 68.0, 110.0, 10.0]);
    if over_box && ui.widgets.focused().is_none() {
        let value = ui.widgets.text_field(ui.field).map(|f| f.value().to_owned()).unwrap_or_default();
        tip = if value.trim().is_empty() {
            vec![
                ui::colored(ui::lang("gui.redstone_requester.requester_address"), ui::HEADER_RGB, false),
                ui::colored(ui::lang("gui.redstone_requester.requester_address_tip"), 0xAAAAAA, false),
                ui::colored(ui::lang("gui.redstone_requester.requester_address_tip_1"), 0xAAAAAA, false),
                ui::colored(ui::lang("gui.schedule.lmb_edit"), 0x555555, true),
            ]
        } else {
            vec![
                ui::colored(ui::lang("gui.redstone_requester.requester_address_given"), ui::HEADER_RGB, false),
                ui::colored(Text::literal(format!("'{value}'")), 0xAAAAAA, false),
            ]
        };
    }
    if let Some((_, s)) = &ui.picked {
        draw.item_stack(s, [mouse[0] - 8.0, mouse[1] - 8.0], 16.0);
    } else {
        ui::tooltip(draw, &tip, mouse);
    }
}

pub fn mouse_pressed(host: &dyn ClientHost, event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> mod_api::Flow {
    let mut guard = UI.lock().unwrap();
    let Some(ui) = guard.as_mut() else { return mod_api::Flow::Continue };
    let mouse = event.screen.mouse;
    let size = *SIZE.lock().unwrap();
    let l = layout(size);
    let shift = event.modifiers & 1 != 0;
    ui.pressed = true;
    if ui.widgets.mouse_pressed(host, mouse, event.button, event.modifiers).handled() {
        return mod_api::Flow::Cancel;
    }
    let [confirm, partial, full] = buttons(&l, ui);
    if confirm.clicked(mouse, event.button) {
        crate::fx::play_ui(host, crate::fx::sounds::CONFIRM, 1.0);
        *CLOSE.lock().unwrap() = true;
        return mod_api::Flow::Cancel;
    }
    if partial.clicked(mouse, event.button) {
        ui.allow_partial = true;
        return mod_api::Flow::Cancel;
    }
    if full.clicked(mouse, event.button) {
        ui.allow_partial = false;
        return mod_api::Flow::Cancel;
    }
    for i in 0..9 {
        if ui::inside(mouse, [slot_at(&l, i)[0], slot_at(&l, i)[1], 16.0, 16.0]) {
            ui.slots[i] = match ui.picked.take() {
                Some((k, s)) => {
                    let mut one = s;
                    let _ = one.set_count(1);
                    (Slot::Inventory(k, 1), Some(one))
                }
                None => (Slot::Empty, None),
            };
            return mod_api::Flow::Cancel;
        }
    }
    let inv = inventory(host);
    for (i, s) in inv.iter().enumerate().take(36) {
        let at = ui::player_slot(l.inv, i);
        if !ui::inside(mouse, [at[0], at[1], 16.0, 16.0]) {
            continue;
        }
        let mut one = s.clone();
        let _ = one.set_count(1);
        if shift {
            // `quickMoveStack`: into the first empty slot (repeats allowed).
            if let Some(free) = ui.slots.iter().position(|(_, s)| s.is_none()) {
                ui.slots[free] = (Slot::Inventory(i, 1), Some(one));
            }
        } else {
            ui.picked = Some((i, one));
        }
        return mod_api::Flow::Cancel;
    }
    ui.picked = None;
    mod_api::Flow::Cancel
}

pub fn mouse_released(_host: &dyn ClientHost) {
    if let Some(ui) = UI.lock().unwrap().as_mut() {
        ui.pressed = false;
    }
}

/// `mouseScrolled` over a slot: its amount, 1 to 256 (shift: by 10).
pub fn scrolled(_host: &dyn ClientHost, event: &mut mod_api::ScreenMouseScrolledPreEvent<'_>) -> mod_api::Flow {
    let mut guard = UI.lock().unwrap();
    let Some(ui) = guard.as_mut() else { return mod_api::Flow::Continue };
    let mouse = event.screen.mouse;
    let size = *SIZE.lock().unwrap();
    let l = layout(size);
    let shift = event.modifiers & 1 != 0;
    let dy = event.scroll[1];
    for i in 0..9 {
        let at = slot_at(&l, i);
        if ui::inside(mouse, [at[0], at[1], 16.0, 16.0]) {
            if ui.slots[i].1.is_some() && dy != 0.0 {
                let step = if shift { 10 } else { 1 };
                ui.amounts[i] = (ui.amounts[i] + dy.signum() as i32 * step).clamp(1, 256);
            }
            return mod_api::Flow::Cancel;
        }
    }
    mod_api::Flow::Cancel
}

pub fn key_pressed(host: &dyn ClientHost, event: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> mod_api::Flow {
    let mut guard = UI.lock().unwrap();
    let Some(ui) = guard.as_mut() else { return mod_api::Flow::Continue };
    if event.key == "key.keyboard.escape" {
        return mod_api::Flow::Continue;
    }
    if event.key == "key.keyboard.enter" {
        ui.widgets.set_focus(host, None);
        return mod_api::Flow::Cancel;
    }
    let focused = ui.widgets.focused().is_some();
    let handled = ui.widgets.key_pressed(host, event.key, event.modifiers).handled();
    if handled || focused { mod_api::Flow::Cancel } else { mod_api::Flow::Continue }
}

pub fn char_typed(host: &dyn ClientHost, event: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> mod_api::Flow {
    let mut guard = UI.lock().unwrap();
    let Some(ui) = guard.as_mut() else { return mod_api::Flow::Continue };
    if ui.widgets.char_typed(host, event.c).handled() { mod_api::Flow::Cancel } else { mod_api::Flow::Continue }
}
