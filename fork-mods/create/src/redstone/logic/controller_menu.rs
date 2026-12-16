//! The linked controller's frequency menu (`LinkedControllerMenu`, `LinkedControllerScreen`,
//! `GhostItemMenu`): a sneaking use of the controller in the main hand opens 12 ghost slots, two
//! per control (forward, back, left, right, jump, sneak), with the player's items below.
//!
//! Create's menu is a ghost-item container menu. As the filter screen does
//! (`logistics::filter_screen`), the port draws it as the mod's own screen with Create's
//! textures and layout. Clicking one of your items picks up a ghost copy; clicking a slot then
//! sets it, and clicking a slot with nothing picked clears it (`GhostItemMenu.clicked`).
//! Shift-clicking an item puts it in the first free slot, shift-clicking a slot clears it
//! (`quickMoveStack`; the controller allows repeats). The trash button clears every slot, the
//! tick closes the screen. Each change goes to the server, which writes the held controller's
//! `create:linked_controller_items` at once (`saveData`).

use std::sync::{Mutex, OnceLock};

use mod_api::{
    ClientHost, Compound, Hand, Host, ItemStack, LivingRef, PayloadCodec, PayloadId, PlayerRef, Registrar, ServerHost, Tag, Text,
    ToServer, VarInt,
};

use super::controller::{ITEM, ITEMS_COMPONENT};
use crate::ui;

/// An edit of the held controller, sent to the server.
#[derive(Debug, Clone, PayloadCodec)]
pub struct Edit {
    /// 0 set slot `a` to the player's item `b` (index among their non-empty stacks), 1 clear slot
    /// `a`, 3 clear all.
    pub op: VarInt,
    pub a: VarInt,
    pub b: VarInt,
}

static SEND: OnceLock<ToServer<Edit>> = OnceLock::new();

pub const SLOTS: usize = 12;

/// `ControlsUtil.getControls`, in slot-pair order.
const CONTROLS: [&str; 6] = ["key.forward", "key.back", "key.left", "key.right", "key.jump", "key.sneak"];

pub fn register(registrar: &mut dyn Registrar) {
    let mut payloads = registrar.payload_handlers();
    let mut view = payloads.registrar("1");
    let token = view.play_to_server_typed::<Edit>(PayloadId("create:controller_menu_edit".into()), |edit, cx| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
        apply(host, player, &edit);
        Ok(())
    });
    let _ = SEND.set(token);
}

fn components(c: &Compound) -> Compound {
    match c.get(&"components".into()) {
        Some(Tag::Compound(c)) => c.clone(),
        _ => Compound::new(),
    }
}

/// The 12 ghost slots of a controller's `linked_controller_items`.
pub fn slots(host: &dyn Host, stack: &ItemStack) -> Vec<Option<ItemStack>> {
    let mut out = vec![None; SLOTS];
    let nbt = stack.to_nbt(host).unwrap_or_default();
    let Some(Tag::List(list)) = components(&nbt).get(&ITEMS_COMPONENT.into()).cloned() else { return out };
    for e in list {
        let Tag::Compound(e) = e else { continue };
        let slot = crate::kinetics::world::get_i32(&e, "slot");
        if let (Some(cell), Some(Tag::Compound(item))) = (out.get_mut(slot.max(0) as usize), e.get(&"item".into())) {
            *cell = ItemStack::from_nbt(host, item);
        }
    }
    out
}

/// `slots` with slot `i` set (or cleared).
pub fn with_slot(mut slots: Vec<Option<ItemStack>>, i: usize, stack: Option<ItemStack>) -> Vec<Option<ItemStack>> {
    if let Some(cell) = slots.get_mut(i) {
        *cell = stack.map(|mut s| {
            let _ = s.set_count(1);
            s
        });
    }
    slots
}

/// The server's side: the edit written into the main hand's controller (`saveData`).
fn apply(host: &mut dyn ServerHost, player: PlayerRef, edit: &Edit) {
    let living = LivingRef::new(player.entity());
    let Some(held) = living.hand_item(&*host, Hand::Main) else { return };
    if held.item().id(&*host) != ITEM {
        return;
    }
    let ghost = slots(&*host, &held);
    let ghost = match edit.op.0 {
        0 => {
            let Some(s) = player.inventory(&*host).and_then(|inv| inv.get(edit.b.0.max(0) as usize).cloned()) else { return };
            with_slot(ghost, edit.a.0.max(0) as usize, Some(s))
        }
        1 => with_slot(ghost, edit.a.0.max(0) as usize, None),
        3 => vec![None; SLOTS],
        _ => return,
    };
    let entries: Vec<Tag> = ghost
        .iter()
        .enumerate()
        .filter_map(|(i, s)| {
            let s = s.as_ref()?;
            let mut e = Compound::new();
            e.insert("slot".into(), Tag::Int(i as i32));
            e.insert("item".into(), Tag::Compound(s.to_nbt(&*host)?));
            Some(Tag::Compound(e))
        })
        .collect();
    let mut stack = held.clone();
    let mut patch = Compound::new();
    patch.insert(ITEMS_COMPONENT.into(), Tag::List(entries));
    let _ = stack.apply_components(&patch);
    let _ = living.set_hand_item(host, Hand::Main, Some(stack));
}

// --- The client. ---

struct Ui {
    /// The item picked up from the inventory (index among the non-empty stacks).
    picked: Option<usize>,
}

static UI: Mutex<Option<Ui>> = Mutex::new(None);
static OPEN: Mutex<bool> = Mutex::new(false);
static CLOSE: Mutex<bool> = Mutex::new(false);
static PENDING: Mutex<Vec<Edit>> = Mutex::new(Vec::new());
/// The GUI's size at the last frame, for clicks.
static SIZE: Mutex<[f32; 2]> = Mutex::new([0.0, 0.0]);

/// A sneaking use in the main hand (`LinkedControllerItem.use`): the menu opens on the next tick.
pub fn request_open() {
    *OPEN.lock().unwrap() = true;
}

pub fn is_open() -> bool {
    UI.lock().unwrap().is_some()
}

fn held(host: &dyn ClientHost) -> Option<ItemStack> {
    let player = host.local_player()?;
    LivingRef::new(player.entity()).hand_item(host, Hand::Main).filter(|s| s.item().id(host) == ITEM)
}

fn inventory(host: &dyn ClientHost) -> Vec<ItemStack> {
    host.local_player().and_then(|p| p.inventory(host)).unwrap_or_default()
}

/// Opens the screen asked for, sends the edits, closes it when the controller leaves the hand
/// (`containerTick`) or the confirm button was clicked.
pub fn client_tick(host: &mut dyn ClientHost) {
    if std::mem::take(&mut *OPEN.lock().unwrap()) && held(host).is_some() && host.mod_screen_open("create") {
        *UI.lock().unwrap() = Some(Ui { picked: None });
    }
    let edits = std::mem::take(&mut *PENDING.lock().unwrap());
    if let Some(token) = SEND.get() {
        for e in &edits {
            let _ = token.send(host, e);
        }
    }
    let close = std::mem::take(&mut *CLOSE.lock().unwrap());
    let mut ui = UI.lock().unwrap();
    if ui.is_some() && host.mod_screen() != Some("create") {
        *ui = None;
    }
    if ui.is_some() && (close || held(host).is_none()) {
        *ui = None;
        drop(ui);
        host.mod_screen_close("create");
    }
}

/// `LinkedControllerScreen.init`: the window (179 × 109 panel, 4 gap, the 108-high player
/// inventory) centred, one pixel right.
fn origin(size: [f32; 2]) -> [f32; 2] {
    let (w, h) = (ui::textures::LINKED_CONTROLLER.w, ui::textures::LINKED_CONTROLLER.h + 4.0 + 108.0);
    [((size[0] - w) / 2.0).floor() + 1.0, ((size[1] - h) / 2.0).floor()]
}

/// `LinkedControllerMenu.addSlots`: two rows, six columns 24 apart, 11 more after the fourth.
pub fn ghost_pos(slot: usize) -> [f32; 2] {
    let column = slot / 2;
    let row = slot % 2;
    let x = 12.0 + column as f32 * 24.0 + if column > 3 { 11.0 } else { 0.0 };
    [x, 34.0 + row as f32 * 18.0]
}

fn inventory_at(o: [f32; 2]) -> [f32; 2] {
    [o[0], o[1] + ui::textures::LINKED_CONTROLLER.h + 4.0]
}

fn buttons(o: [f32; 2]) -> [ui::IconButton; 2] {
    let (w, h) = (ui::textures::LINKED_CONTROLLER.w, ui::textures::LINKED_CONTROLLER.h);
    // Create gives these two no tooltips.
    [
        ui::IconButton::new([o[0] + w - 62.0, o[1] + h - 24.0], ui::icons::I_TRASH),
        ui::IconButton::new([o[0] + w - 33.0, o[1] + h - 24.0], ui::icons::I_CONFIRM),
    ]
}

fn name(host: &dyn ClientHost, stack: &ItemStack) -> Text {
    let id = stack.item().id(host);
    let (ns, path) = id.split_once(':').unwrap_or(("minecraft", &id));
    let key = if host.block_key(&id).is_some() { "block" } else { "item" };
    Text::translate(format!("{key}.{ns}.{path}"), Vec::new())
}

/// The screen, drawn over the world (`renderBg`, `renderTooltip`).
pub fn render(host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
    let guard = UI.lock().unwrap();
    let Some(state) = guard.as_ref() else { return };
    if host.mod_screen() != Some("create") {
        return;
    }
    let Some(controller) = held(host) else { return };
    let draw = &mut *event.draw;
    let mouse = event.screen.mouse;
    let [sw, sh] = draw.size();
    *SIZE.lock().unwrap() = [sw, sh];
    draw.fill_gradient([0.0, 0.0, sw, sh], 0xC010_1010, 0xD010_1010);
    let o = origin([sw, sh]);
    let inv = inventory_at(o);
    ui::player_inventory(draw, inv);
    ui::textures::LINKED_CONTROLLER.draw(draw, o);
    let title = host.text_string(&name(host, &controller)).unwrap_or_default();
    draw.text(&title, [o[0] + 15.0, o[1] + 4.0], 0xFF59_2424, false);
    // The controller, five times its size, at the panel's right edge.
    draw.item_stack(&controller, [o[0] + ui::textures::LINKED_CONTROLLER.w - 4.0, o[1] + ui::textures::LINKED_CONTROLLER.h - 56.0], 80.0);
    let mut tooltip: Vec<Text> = Vec::new();
    for (i, s) in slots(host, &controller).iter().enumerate() {
        let p = ghost_pos(i);
        if ui::ghost_slot(draw, s.as_ref(), [o[0] + p[0], o[1] + p[1]], mouse, None) && state.picked.is_none() {
            if let Some(s) = s {
                tooltip.push(name(host, s));
            }
            // `addToTooltip`: which control and which of its two frequencies.
            let control = Text::translate(CONTROLS[i / 2], Vec::new());
            tooltip.push(ui::colored(
                Text::translate(format!("create.linked_controller.frequency_slot_{}", i % 2 + 1), vec![control]),
                0xFFAA00,
                false,
            ));
        }
    }
    let items = inventory(host);
    for (i, s) in items.iter().enumerate().take(36) {
        let at = ui::player_slot(inv, i);
        if ui::item_slot(draw, Some(s), at, mouse) && tooltip.is_empty() {
            tooltip.push(name(host, s));
        }
        if state.picked == Some(i) {
            draw.fill([at[0], at[1], 16.0, 16.0], 0x6040_A0FF);
        }
    }
    for b in buttons(o) {
        b.draw(draw, mouse, false);
    }
    if let Some(picked) = state.picked.and_then(|i| items.get(i)) {
        draw.item_stack(picked, [mouse[0] - 8.0, mouse[1] - 8.0], 16.0);
    } else {
        ui::tooltip(draw, &tooltip, mouse);
    }
}

fn push(op: i32, a: i32, b: i32) {
    PENDING.lock().unwrap().push(Edit { op: VarInt(op), a: VarInt(a), b: VarInt(b) });
}

/// A click on the screen; true when the screen took it.
pub fn clicked(host: &dyn ClientHost, button: i32, mouse: [f32; 2], shift: bool) -> bool {
    let size = *SIZE.lock().unwrap();
    let mut guard = UI.lock().unwrap();
    let Some(state) = guard.as_mut() else { return false };
    let o = origin(size);
    let inv = inventory_at(o);
    let items = inventory(host);
    for i in 0..items.len().min(36) {
        if ui::inside(mouse, { let at = ui::player_slot(inv, i); [at[0], at[1], 16.0, 16.0] }) {
            if shift {
                // `quickMoveStack`: into the first free slot (repeats allowed).
                let ghost = held(host).map(|c| slots(host, &c)).unwrap_or_default();
                if let Some(free) = ghost.iter().position(Option::is_none) {
                    push(0, free as i32, i as i32);
                }
            } else {
                state.picked = if state.picked == Some(i) { None } else { Some(i) };
            }
            return true;
        }
    }
    for slot in 0..SLOTS {
        let p = ghost_pos(slot);
        if ui::inside(mouse, [o[0] + p[0], o[1] + p[1], 16.0, 16.0]) {
            match state.picked.take() {
                Some(i) if !shift && (button == 0 || button == 1) => push(0, slot as i32, i as i32),
                _ => push(1, slot as i32, 0),
            }
            return true;
        }
    }
    let [reset, confirm] = buttons(o);
    if reset.clicked(mouse, button) {
        push(3, 0, 0);
        state.picked = None;
        return true;
    }
    if confirm.clicked(mouse, button) {
        *CLOSE.lock().unwrap() = true;
        return true;
    }
    state.picked = None;
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `LinkedControllerMenu.addSlots`: x 12, 36, 60, 84, then 119, 143; rows at 34 and 52.
    #[test]
    fn ghost_slots_follow_create_layout() {
        assert_eq!(ghost_pos(0), [12.0, 34.0]);
        assert_eq!(ghost_pos(1), [12.0, 52.0]);
        assert_eq!(ghost_pos(7), [84.0, 52.0]);
        assert_eq!(ghost_pos(8), [119.0, 34.0]);
        assert_eq!(ghost_pos(11), [143.0, 52.0]);
    }
}
