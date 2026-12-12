//! The package filter (`PackageFilterItem`, `PackageFilterMenu`, `PackageFilterScreen`,
//! `FilterItemStack.PackageFilterItemStack`): an address in the filter's
//! `create:package_address`. In a filter slot it lets through packages whose address matches it
//! (`PackageItem.matchAddress`, wildcards and all); with no address it is an empty filter for
//! other items and passes only unaddressed packages.
//!
//! Using it in the main hand (not sneaking) opens its screen: Create's `PACKAGE_FILTER` panel
//! with the address field, the player's inventory below it (the menu has no slots of its own).
//! Each edit goes to the server, which writes the held filter's address at once (`saveData`).

use std::sync::{Mutex, OnceLock};

use mod_api::client::widgets::{TextField, WidgetId, Widgets};
use mod_api::{
    ClientHost, Compound, Flow, Hand, Host, HostSide, InteractionResult, ItemStack, LivingRef, PayloadCodec, PayloadId,
    Registrar, ServerHost, Tag, Text, ToServer,
};

use super::package;

pub const ITEM: &str = "create:package_filter";

/// `FilterScreenPacket` with `UPDATE_ADDRESS`: the held filter's new address.
#[derive(Debug, Clone, PayloadCodec)]
pub struct Address {
    pub address: String,
}

static SEND: OnceLock<ToServer<Address>> = OnceLock::new();

pub fn register(registrar: &mut dyn Registrar) {
    let mut payloads = registrar.payload_handlers();
    let mut view = payloads.registrar("1");
    let token = view.play_to_server_typed::<Address>(PayloadId("create:package_filter_address".into()), |edit, cx| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
        apply(host, player.entity(), &edit.address);
        Ok(())
    });
    let _ = SEND.set(token);
}

/// The server's side: the address written into the main hand's package filter.
fn apply(host: &mut dyn ServerHost, player: mod_api::EntityRef, address: &str) {
    let living = LivingRef::new(player);
    let Some(mut held) = living.hand_item(&*host, Hand::Main) else { return };
    if held.item().id(&*host) != ITEM {
        return;
    }
    let address: String = address.chars().take(MAX_LENGTH).collect();
    package::set_address(&mut held, (!address.trim().is_empty()).then_some(address.as_str()));
    let _ = living.set_hand_item(host, Hand::Main, Some(held));
}

/// `FilterItemStack.PackageFilterItemStack.test`.
pub fn test(host: &dyn Host, filter: &Compound, stack: &ItemStack) -> bool {
    let address = match filter.get(&"components".into()) {
        Some(Tag::Compound(c)) => match c.get(&package::ADDRESS.into()) {
            Some(Tag::String(s)) => s.to_string_lossy(),
            _ => String::new(),
        },
        _ => String::new(),
    };
    // A blank address is an empty filter (`super.test` of an empty filter stack passes all).
    (address.trim().is_empty() && !package::is_package(host, stack))
        || (package::is_package(host, stack) && package::match_address(&package::address(stack), &address))
}

/// `PackageFilterItem.makeSummary`, shown under the item's name: `-> address`.
pub fn tooltip(host: &dyn ClientHost, event: &mut mod_api::ItemTooltipEvent<'_>) {
    if event.stack.item().id(host) != ITEM {
        return;
    }
    let address = package::address(event.stack);
    if address.trim().is_empty() {
        return;
    }
    let line = crate::ui::colored(Text::literal("-> "), 0xAAAAAA, false)
        .append(crate::ui::colored(Text::literal(address), 0xFFAA00, false));
    let at = 1.min(event.lines.len());
    event.lines.insert(at, (line, u32::MAX));
}

// --- The client. ---

/// `AddressEditBox`'s length limit (an `EditBox` default).
const MAX_LENGTH: usize = 32;

struct Ui {
    widgets: Widgets,
    field: WidgetId,
    sent: String,
}

static UI: Mutex<Option<Ui>> = Mutex::new(None);
static OPEN: Mutex<bool> = Mutex::new(false);
static PENDING: Mutex<Option<String>> = Mutex::new(None);

/// `FilterItem.use`: the main hand's package filter opens its screen.
pub fn right_click(host: HostSide, event: &mut mod_api::RightClickItemEvent<'_>) -> Flow {
    let click = event.click;
    let h: &dyn Host = match &host {
        HostSide::Server(h) => &**h,
        HostSide::Client(h) => &**h,
    };
    if click.stack.item().id(h) != ITEM || click.hand != Hand::Main || crate::wrench::sneaking(h, click.player_entity_id) {
        return Flow::Continue;
    }
    if let HostSide::Client(_) = host {
        *OPEN.lock().unwrap() = true;
    }
    *event.cancellation_result = InteractionResult::Success;
    Flow::Cancel
}

fn held(host: &dyn ClientHost) -> Option<ItemStack> {
    let player = host.local_player()?;
    LivingRef::new(player.entity()).hand_item(host, Hand::Main)
}

/// Window layout (`AbstractFilterScreen.init` with `setWindowOffset(-11, 7)`): the panel's
/// top left.
fn origin(size: [f32; 2]) -> [f32; 2] {
    let (w, h) = (218.0f32, 79.0 + 4.0 + 108.0);
    [((size[0] - w) / 2.0).floor() - 11.0, ((size[1] - h) / 2.0).floor() + 7.0]
}

pub fn client_tick(host: &mut dyn ClientHost) {
    if std::mem::take(&mut *OPEN.lock().unwrap()) && host.mod_screen_open("create") {
        let address = held(host).map(|s| package::address(&s)).unwrap_or_default();
        let mut widgets = Widgets::new();
        let mut f = TextField::new([0.0, 0.0, 129.0, 9.0], MAX_LENGTH);
        f.bordered = false;
        f.text_color = 0xFFFF_FFFF;
        f.set_value(&address);
        let field = widgets.add_text_field(f);
        widgets.set_focus(host, Some(field));
        *UI.lock().unwrap() = Some(Ui { widgets, field, sent: address });
    }
    if let Some(address) = PENDING.lock().unwrap().take()
        && let Some(token) = SEND.get()
    {
        let _ = token.send(host, &Address { address });
    }
    let mut ui = UI.lock().unwrap();
    if ui.is_some() && host.mod_screen() != Some("create") {
        *ui = None;
    }
    // `containerTick`: the screen closes when the filter leaves the hand.
    if ui.is_some() && held(host).is_none_or(|s| s.item().id(host) != ITEM) {
        *ui = None;
        drop(ui);
        host.mod_screen_close("create");
    }
}

/// `onAddressEdited`: a changed address is sent.
fn edited(ui: &mut Ui) {
    let value = ui.widgets.text_field(ui.field).map(|f| f.value().to_owned()).unwrap_or_default();
    if value != ui.sent {
        ui.sent = value.clone();
        *PENDING.lock().unwrap() = Some(value);
    }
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
    draw.fill_gradient([0.0, 0.0, sw, sh], 0xC010_1010, 0xD010_1010);
    let [left, top] = origin([sw, sh]);
    // `renderBg`: the player inventory centred below, the panel, the title, the box.
    let inv = [((sw - 176.0) / 2.0).floor(), top + 79.0 + 4.0];
    crate::ui::player_inventory(draw, inv);
    for (i, s) in inventory(host).iter().enumerate().take(36) {
        draw.item_stack(s, crate::ui::player_slot([inv[0], inv[1]], i), 16.0);
    }
    crate::ui::textures::PACKAGE_FILTER.draw(draw, [left, top]);
    let title = held(host)
        .and_then(|s| s.display_name_plain(host))
        .unwrap_or_else(|| crate::ui::plain(host, &Text::translate("item.create.package_filter", Vec::new())));
    let tw = draw.text_width(&title);
    draw.text(&title, [left + ((218.0 - 8.0) / 2.0f32).floor() - (tw / 2.0).floor(), top + 4.0], 0xFF3D_3C48, false);
    // `GuiGameElement.of(PackageStyles.getDefaultBox())` at (16, 23).
    if let Some(b) = default_box(host) {
        draw.item_stack(&b, [left + 16.0, top + 23.0], 16.0);
    }
    if let Some(f) = ui.widgets.text_field_mut(ui.field) {
        f.rect = [left + 44.0, top + 28.0, 129.0, 9.0];
    }
    let _ = ui.widgets.draw(draw, host, mouse);
}

fn inventory(host: &dyn ClientHost) -> Vec<ItemStack> {
    host.local_player().and_then(|p| p.inventory(host)).unwrap_or_default()
}

fn default_box(host: &dyn Host) -> Option<ItemStack> {
    let mut nbt = Compound::new();
    nbt.insert("id".into(), Tag::String(package::STYLES[0].id.into()));
    nbt.insert("count".into(), Tag::Int(1));
    ItemStack::from_nbt(host, &nbt)
}

pub fn is_open() -> bool {
    UI.lock().unwrap().is_some()
}

pub fn mouse_pressed(host: &dyn ClientHost, event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
    let mut guard = UI.lock().unwrap();
    let Some(ui) = guard.as_mut() else { return Flow::Continue };
    ui.widgets.mouse_pressed(host, event.screen.mouse, event.button, event.modifiers);
    Flow::Cancel
}

pub fn key_pressed(host: &dyn ClientHost, event: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> Flow {
    let mut guard = UI.lock().unwrap();
    let Some(ui) = guard.as_mut() else { return Flow::Continue };
    if event.key == "key.keyboard.escape" {
        return Flow::Continue;
    }
    // `keyPressed`: Enter takes the focus away.
    if event.key == "key.keyboard.enter" {
        ui.widgets.set_focus(host, None);
        return Flow::Cancel;
    }
    let focused = ui.widgets.focused().is_some();
    let handled = ui.widgets.key_pressed(host, event.key, event.modifiers).handled();
    edited(ui);
    if handled || focused { Flow::Cancel } else { Flow::Continue }
}

pub fn char_typed(host: &dyn ClientHost, event: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> Flow {
    let mut guard = UI.lock().unwrap();
    let Some(ui) = guard.as_mut() else { return Flow::Continue };
    let handled = ui.widgets.char_typed(host, event.c).handled();
    edited(ui);
    if handled { Flow::Cancel } else { Flow::Continue }
}
