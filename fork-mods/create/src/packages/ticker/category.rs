//! The stock ticker's category screen (`StockKeeperCategoryScreen`, `StockKeeperCategoryMenu`):
//! a list of categories, each a filter item with a name. A click on a card edits it, the bin
//! deletes it, the arrows move it (shift: to the top or bottom), "+" adds one. The editor takes a
//! filter from the player's inventory into its slot and a name. Closing the screen sends the
//! list (`StockKeeperCategoryEditPacket`); the server moves the filter items (see
//! [`super::entity::edit_categories`]).
//!
//! Drawn as the mod's own screen: in the editor, a click on a filter in the inventory picks it
//! up, a click on the slot puts it in (shift-click moves it there at once), a click on the
//! filled slot with nothing picked takes it out again.

use std::sync::Mutex;

use mod_api::client::widgets::{TextField, WidgetId, Widgets};
use mod_api::{ClientHost, ItemStack, SoundPlay, Text};

use super::entity::{self, Ticker};
use super::net::{self, Outgoing};
use crate::ui::{self, icons, textures as tx};

const CARD: f32 = 20.0;

struct Edit {
    /// The card edited, -1 for a new one.
    index: i32,
    /// The filter in the editor's slot.
    slot: Option<ItemStack>,
    /// Where it came from in the player's inventory (shown less one there).
    from: Option<usize>,
    widgets: Widgets,
    field: WidgetId,
    new_name: String,
}

pub struct Screen {
    pub pos: [i32; 3],
    schedule: Vec<Option<ItemStack>>,
    /// Inventory stacks moved into categories in this screen (index into the inventory list).
    taken: Vec<usize>,
    scroll: f32,
    target: f32,
    edit: Option<Edit>,
    picked: Option<(usize, ItemStack)>,
    pressed: bool,
    close: bool,
}

pub static SCREEN: Mutex<Option<Screen>> = Mutex::new(None);
static SIZE: Mutex<[f32; 2]> = Mutex::new([427.0, 240.0]);

pub fn is_open() -> bool {
    SCREEN.lock().unwrap().is_some()
}

fn click(host: &dyn ClientHost) {
    let _ = host.play_local_sound(&SoundPlay::ui("minecraft:ui.button.click").with_volume(0.25), 0);
}

fn ticker_data(host: &dyn ClientHost, pos: [i32; 3]) -> Option<Ticker> {
    let level = host.local_player().and_then(|p| p.level(host))?;
    if !entity::is_ticker(host, level, pos) {
        return None;
    }
    Some(Ticker::load(&host.block_entity(level, pos)?.data(host)?))
}

fn inventory(host: &dyn ClientHost) -> Vec<ItemStack> {
    host.local_player().and_then(|p| p.inventory(host)).unwrap_or_default()
}

fn name(host: &dyn ClientHost, s: &ItemStack) -> String {
    crate::equipment::storage::radial::stack_name(host, s)
}

fn has_custom_name(s: &ItemStack) -> bool {
    s.components().is_some_and(|c| c.as_nbt().get(&"minecraft:custom_name".into()).is_some())
}

pub fn open(host: &mut dyn ClientHost, pos: [i32; 3]) {
    let Some(t) = ticker_data(host, pos) else { return };
    if !host.mod_screen_open("create") {
        return;
    }
    let schedule = t.categories.iter().map(|c| net::stack_of(host, c)).collect();
    *SCREEN.lock().unwrap() =
        Some(Screen { pos, schedule, taken: Vec::new(), scroll: 0.0, target: 0.0, edit: None, picked: None, pressed: false, close: false });
}

#[derive(Clone, Copy)]
struct L {
    left: f32,
    top: f32,
    w: f32,
    h: f32,
}

fn layout(size: [f32; 2]) -> L {
    let w = tx::STOCK_KEEPER_CATEGORY.w;
    let h = tx::STOCK_KEEPER_CATEGORY.h * 4.0 + tx::STOCK_KEEPER_CATEGORY_HEADER.h + tx::STOCK_KEEPER_CATEGORY_FOOTER.h;
    L { left: ((size[0] - w) / 2.0).floor(), top: ((size[1] - h) / 2.0).floor(), w, h }
}

fn confirm(l: &L) -> ui::IconButton {
    let mut b = ui::IconButton::new([l.left + l.w - 25.0, l.top + l.h - 25.0], icons::I_CONFIRM);
    b.tooltip = Vec::new();
    b
}

fn editor_confirm(l: &L) -> ui::IconButton {
    let mut b = ui::IconButton::new([l.left + 36.0 + 131.0, l.top + 59.0], icons::I_CONFIRM);
    b.tooltip = Vec::new();
    b
}

fn slot_at(l: &L) -> [f32; 2] {
    [l.left + 16.0, l.top + 24.0]
}

fn inv_at(l: &L) -> [f32; 2] {
    [l.left + 10.0, l.top + 88.0]
}

impl Screen {
    fn start_editing(&mut self, host: &dyn ClientHost, index: i32) {
        let mut widgets = Widgets::new();
        let mut f = TextField::new([0.0, 0.0, 124.0, 10.0], 28);
        f.bordered = false;
        f.text_color = 0xFFEE_EEEE;
        let new_name = ui::plain(host, &ui::lang("gui.stock_ticker.new_category"));
        let slot = if index >= 0 { self.schedule.get(index as usize).cloned().flatten() } else { None };
        f.set_value(&match &slot {
            Some(s) => name(host, s),
            None => new_name.clone(),
        });
        let field = widgets.add_text_field(f);
        self.edit = Some(Edit { index, slot, from: None, widgets, field, new_name });
    }

    /// `stopEditing`.
    fn stop_editing(&mut self, host: &dyn ClientHost) {
        let Some(e) = self.edit.take() else { return };
        click(host);
        let value = e.widgets.text_field(e.field).map(|f| f.value().to_owned()).unwrap_or_default();
        match e.slot {
            None => {
                if e.index >= 0 && (e.index as usize) < self.schedule.len() {
                    self.schedule.remove(e.index as usize);
                }
            }
            Some(mut s) => {
                let name = (!value.trim().is_empty()).then(|| Text::literal(value.clone()));
                let tag = name.and_then(|n| host.text_to_nbt(&n).ok());
                let mut comps = s.components().map(|c| c.as_nbt().clone()).unwrap_or_default();
                match tag {
                    Some(t) => {
                        comps.insert("minecraft:custom_name".into(), t);
                    }
                    None => {
                        comps.remove(&"minecraft:custom_name".into());
                    }
                }
                let _ = s.set_components(comps);
                if let Some(i) = e.from {
                    self.taken.push(i);
                }
                if e.index < 0 || e.index as usize >= self.schedule.len() {
                    self.schedule.push(Some(s));
                } else {
                    self.schedule[e.index as usize] = Some(s);
                }
            }
        }
    }

    fn shown_count(&self, i: usize, s: &ItemStack) -> u32 {
        let mut n = s.count();
        n = n.saturating_sub(self.taken.iter().filter(|t| **t == i).count() as u32);
        if let Some(e) = &self.edit
            && e.from == Some(i)
        {
            n = n.saturating_sub(1);
        }
        if self.picked.as_ref().is_some_and(|(p, _)| *p == i) {
            n = n.saturating_sub(1);
        }
        n
    }
}

pub fn client_tick(host: &mut dyn ClientHost) {
    let mut guard = SCREEN.lock().unwrap();
    let Some(s) = guard.as_mut() else { return };
    let gone = ticker_data(host, s.pos).is_none();
    if host.mod_screen() != Some("create") || gone || s.close {
        // `removed`.
        s.stop_editing(host);
        net::queue(Outgoing::Edit(s.pos, s.schedule.clone()));
        let close = gone || s.close;
        *guard = None;
        drop(guard);
        if close && host.mod_screen() == Some("create") {
            host.mod_screen_close("create");
        }
        return;
    }
    s.scroll += (s.target - s.scroll) * 0.7;
    if (s.scroll - s.target).abs() < 0.5 {
        s.scroll = s.target;
    }
    // `containerTick`: a named filter names a new category.
    if let Some(e) = s.edit.as_mut()
        && let Some(slot) = &e.slot
        && has_custom_name(slot)
        && e.widgets.text_field(e.field).is_some_and(|f| f.value() == e.new_name)
    {
        let n = name(host, slot);
        if let Some(f) = e.widgets.text_field_mut(e.field) {
            f.set_value(&n);
        }
    }
}

pub fn render(host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
    let mut guard = SCREEN.lock().unwrap();
    let Some(s) = guard.as_mut() else { return };
    if host.mod_screen() != Some("create") {
        return;
    }
    let draw = &mut *event.draw;
    let mouse = event.screen.mouse;
    let size = draw.size();
    *SIZE.lock().unwrap() = size;
    let l = layout(size);
    draw.fill_gradient([0.0, 0.0, size[0], size[1]], 0xC010_1010, 0xD010_1010);
    let mut tip: Vec<Text> = Vec::new();

    // `renderBg`.
    let mut y = l.top;
    tx::STOCK_KEEPER_CATEGORY_HEADER.draw(draw, [l.left, y]);
    y += tx::STOCK_KEEPER_CATEGORY_HEADER.h;
    for _ in 0..4 {
        tx::STOCK_KEEPER_CATEGORY.draw(draw, [l.left, y]);
        y += tx::STOCK_KEEPER_CATEGORY.h;
    }
    tx::STOCK_KEEPER_CATEGORY_FOOTER.draw(draw, [l.left, y]);
    tx::STOCK_KEEPER_CATEGORY_SAYS.draw(draw, [l.left + l.w - 6.0, y + 7.0]);
    let center = l.left + (tx::STOCK_KEEPER_CATEGORY.w / 2.0).floor();
    let title = ui::plain(host, &Text::translate("block.create.stock_ticker", Vec::new()));
    let tw = draw.text_width(&title);
    draw.text(&title, [center - (tw / 2.0).floor(), l.top + 4.0], 0xFF3D_3C48, false);

    if s.edit.is_none() {
        // `renderCategories`.
        let clip = [l.left + 3.0, l.top + 16.0, 184.0, 3.0 + tx::STOCK_KEEPER_CATEGORY.h * 4.0];
        let clipped = draw.push_clip(clip).is_ok();
        let mut yo = 25.0 - s.scroll;
        let n = s.schedule.len();
        for i in 0..=n {
            if i == n {
                tx::STOCK_KEEPER_CATEGORY_NEW.draw(draw, [l.left + 7.0, l.top + yo]);
                break;
            }
            let at = [l.left + 7.0, l.top + yo];
            tx::STOCK_KEEPER_CATEGORY_ENTRY.draw(draw, at);
            if i > 0 {
                tx::STOCK_KEEPER_CATEGORY_UP.draw(draw, [at[0] + 172.0, at[1] + 2.0]);
            }
            if i + 1 < n {
                tx::STOCK_KEEPER_CATEGORY_DOWN.draw(draw, [at[0] + 172.0, at[1] + 11.0]);
            }
            let label = match &s.schedule[i] {
                Some(st) => {
                    draw.item_stack(st, [at[0] + 14.0, at[1] + 1.0], 16.0);
                    let full = name(host, st);
                    let short: String = full.chars().take(20).collect();
                    let short = short.trim_end().to_owned();
                    if full.chars().count() > 20 { format!("{short}...") } else { short }
                }
                None => ui::plain(host, &ui::lang("gui.stock_ticker.empty_category_name_placeholder")),
            };
            draw.text(&label, [at[0] + 35.0, at[1] + 5.0], 0xFF65_6565, false);
            yo += CARD;
        }
        if clipped {
            let _ = draw.pop_clip();
        }
        let b = confirm(&l);
        b.draw(draw, mouse, s.pressed);
        if let Some((t, _)) = action(s, host, &l, mouse, None) {
            tip = t;
        }
    } else {
        draw.fill_gradient([0.0, 0.0, size[0], size[1]], 0xC010_1010, 0xD010_1010);
        let mut y = l.top - 5.0;
        tx::STOCK_KEEPER_CATEGORY_HEADER.draw(draw, [l.left, y]);
        y += tx::STOCK_KEEPER_CATEGORY_HEADER.h;
        tx::STOCK_KEEPER_CATEGORY_EDIT.draw(draw, [l.left, y]);
        y += tx::STOCK_KEEPER_CATEGORY_EDIT.h;
        tx::STOCK_KEEPER_CATEGORY_FOOTER.draw(draw, [l.left, y]);
        ui::player_inventory(draw, inv_at(&l));
        let t = ui::plain(host, &ui::lang("gui.stock_ticker.category_editor"));
        let tw = draw.text_width(&t);
        draw.text(&t, [center - (tw / 2.0).floor(), l.top - 1.0], 0xFF3D_3C48, false);
        let inv = inventory(host);
        for (i, st) in inv.iter().enumerate().take(36) {
            let n = s.shown_count(i, st);
            let at = ui::player_slot(inv_at(&l), i);
            let mut shown = st.clone();
            let _ = shown.set_count(n.max(1));
            if ui::item_slot(draw, (n > 0).then_some(&shown), at, mouse) && n > 0 && s.picked.is_none() {
                tip = vec![Text::literal(name(host, st))];
            }
        }
        let b = editor_confirm(&l);
        b.draw(draw, mouse, s.pressed);
        let e = s.edit.as_mut().unwrap();
        let slot = slot_at(&l);
        if ui::item_slot(draw, e.slot.as_ref(), slot, mouse) {
            tip = match &e.slot {
                None => vec![
                    ui::colored(ui::lang("gui.stock_ticker.category_filter"), ui::HEADER_RGB, false),
                    ui::colored(ui::lang("gui.stock_ticker.category_filter_tip"), 0xAAAAAA, false),
                    ui::colored(ui::lang("gui.stock_ticker.category_filter_tip_1"), 0xAAAAAA, false),
                ],
                Some(_) => vec![ui::colored(ui::lang("gui.stock_ticker.category_filter"), ui::HEADER_RGB, false)],
            };
        }
        let rect = [l.left + 47.0, l.top + 28.0, 124.0, 10.0];
        if let Some(f) = e.widgets.text_field_mut(e.field) {
            f.rect = rect;
        }
        let _ = e.widgets.draw(draw, host, mouse);
        if ui::inside(mouse, rect) && e.widgets.focused().is_none() {
            tip = vec![
                ui::colored(ui::lang("gui.stock_ticker.category_name"), ui::HEADER_RGB, false),
                ui::colored(ui::lang("gui.schedule.lmb_edit"), 0x555555, true),
            ];
        }
    }
    // `renderForeground`: the ticker, big, beside the window.
    if let Some(t) = ticker_item(host) {
        draw.item_stack(&t, [l.left + tx::STOCK_KEEPER_CATEGORY.w + 12.0, l.top + l.h - 39.0], 48.0);
    }
    if let Some((_, st)) = &s.picked {
        draw.item_stack(st, [mouse[0] - 8.0, mouse[1] - 8.0], 16.0);
    } else {
        ui::tooltip(draw, &tip, mouse);
    }
}

fn ticker_item(host: &dyn ClientHost) -> Option<ItemStack> {
    let mut nbt = mod_api::Compound::new();
    nbt.insert("id".into(), mod_api::Tag::String(entity::TICKER.into()));
    nbt.insert("count".into(), mod_api::Tag::Int(1));
    ItemStack::from_nbt(host, &nbt)
}

/// `action`: what the mouse is over in the list (its tooltip), and with `click` what it does;
/// the flag is `action`'s answer (false for "+", which plays its own click).
fn action(s: &mut Screen, host: &dyn ClientHost, l: &L, mouse: [f32; 2], click: Option<i32>) -> Option<(Vec<Text>, bool)> {
    if mouse[0] < l.left || mouse[0] >= l.left + l.w || mouse[1] < l.top + 15.0 || mouse[1] >= l.top + 99.0 || s.edit.is_some() {
        return None;
    }
    let x = (mouse[0] - l.left - 20.0).floor() as i32;
    let mut y = (mouse[1] - l.top - 24.0).floor() as i32;
    if !(0..196).contains(&x) || !(0..143).contains(&y) {
        return None;
    }
    y += s.scroll as i32;
    let shift = host.modifiers().shift();
    let n = s.schedule.len();
    for i in 0..n {
        if y >= 20 {
            y -= 20;
            continue;
        }
        if x > 0 && x <= 140 && y > 0 && y <= 16 {
            let name = match &s.schedule[i] {
                Some(st) => Text::literal(name(host, st)),
                None => ui::lang("gui.stock_ticker.empty_category_name_placeholder"),
            };
            if click == Some(0) {
                s.start_editing(host, i as i32);
            }
            return Some((vec![name, ui::colored(ui::lang("gui.schedule.lmb_edit"), 0x555555, true)], true));
        }
        if x > 140 && x <= 156 && y > 0 && y <= 16 {
            if click == Some(0) {
                s.schedule.remove(i);
            }
            return Some((vec![ui::lang("gui.stock_ticker.delete_category")], true));
        }
        if x > 158 && x < 170 {
            if y > 2 && y <= 10 && i > 0 {
                if click == Some(0) {
                    let e = s.schedule.remove(i);
                    s.schedule.insert(if shift { 0 } else { i - 1 }, e);
                }
                return Some((
                    vec![ui::lang("gui.schedule.move_up"), ui::colored(ui::lang("gui.stock_ticker.shift_moves_top"), 0x555555, true)],
                    true,
                ));
            }
            if y > 10 && y <= 22 && i + 1 < n {
                if click == Some(0) {
                    let e = s.schedule.remove(i);
                    let at = if shift { s.schedule.len() } else { i + 1 };
                    s.schedule.insert(at, e);
                }
                return Some((
                    vec![ui::lang("gui.schedule.move_down"), ui::colored(ui::lang("gui.stock_ticker.shift_moves_bottom"), 0x555555, true)],
                    true,
                ));
            }
        }
        return None;
    }
    if x > 0 && x <= 16 && y > 0 && y <= 16 {
        if click == Some(0) {
            click_sound_and_new(s, host);
        }
        return Some((vec![ui::lang("gui.stock_ticker.new_category")], false));
    }
    None
}

fn click_sound_and_new(s: &mut Screen, host: &dyn ClientHost) {
    click(host);
    s.start_editing(host, -1);
}

pub fn mouse_pressed(host: &dyn ClientHost, event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> mod_api::Flow {
    let mut guard = SCREEN.lock().unwrap();
    let Some(s) = guard.as_mut() else { return mod_api::Flow::Continue };
    let mouse = event.screen.mouse;
    let l = layout(*SIZE.lock().unwrap());
    let shift = event.modifiers & 1 != 0;
    s.pressed = true;
    if s.edit.is_none() {
        if confirm(&l).clicked(mouse, event.button) {
            click(host);
            s.close = true;
            return mod_api::Flow::Cancel;
        }
        if action(s, host, &l, mouse, Some(event.button)).is_some_and(|(_, hit)| hit) {
            click(host);
        }
        return mod_api::Flow::Cancel;
    }
    if editor_confirm(&l).clicked(mouse, event.button) {
        s.stop_editing(host);
        return mod_api::Flow::Cancel;
    }
    let inv = inventory(host);
    {
        let e = s.edit.as_mut().unwrap();
        if e.widgets.mouse_pressed(host, mouse, event.button, event.modifiers).handled() {
            return mod_api::Flow::Cancel;
        }
        let slot = slot_at(&l);
        if ui::inside(mouse, [slot[0], slot[1], 16.0, 16.0]) {
            match s.picked.take() {
                Some((i, st)) if entity::is_filter_item(host, &st) => {
                    let mut one = st;
                    let _ = one.set_count(1);
                    e.slot = Some(one);
                    e.from = Some(i);
                }
                Some(_) => {}
                None => {
                    e.slot = None;
                    e.from = None;
                }
            }
            return mod_api::Flow::Cancel;
        }
    }
    for (i, st) in inv.iter().enumerate().take(36) {
        let at = ui::player_slot(inv_at(&l), i);
        if !ui::inside(mouse, [at[0], at[1], 16.0, 16.0]) {
            continue;
        }
        if s.shown_count(i, st) == 0 {
            return mod_api::Flow::Cancel;
        }
        if shift {
            // `quickMoveStack`: into the category slot when it is free and takes it.
            let e = s.edit.as_mut().unwrap();
            if e.slot.is_none() && entity::is_filter_item(host, st) {
                let mut one = st.clone();
                let _ = one.set_count(1);
                e.slot = Some(one);
                e.from = Some(i);
            }
        } else {
            s.picked = Some((i, st.clone()));
        }
        return mod_api::Flow::Cancel;
    }
    s.picked = None;
    mod_api::Flow::Cancel
}

pub fn mouse_released(_host: &dyn ClientHost) {
    if let Some(s) = SCREEN.lock().unwrap().as_mut() {
        s.pressed = false;
    }
}

pub fn scrolled(_host: &dyn ClientHost, event: &mut mod_api::ScreenMouseScrolledPreEvent<'_>) -> mod_api::Flow {
    let mut guard = SCREEN.lock().unwrap();
    let Some(s) = guard.as_mut() else { return mod_api::Flow::Continue };
    if s.edit.is_some() {
        return mod_api::Flow::Cancel;
    }
    let max = 40.0 - (3.0 + tx::STOCK_KEEPER_CATEGORY.h * 4.0) + s.schedule.len() as f32 * 20.0 + 24.0;
    if max > 0.0 {
        s.target = (s.target - event.scroll[1] as f32 * 12.0).clamp(0.0, max).floor();
    } else {
        s.target = 0.0;
    }
    mod_api::Flow::Cancel
}

pub fn key_pressed(host: &dyn ClientHost, event: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> mod_api::Flow {
    let mut guard = SCREEN.lock().unwrap();
    let Some(s) = guard.as_mut() else { return mod_api::Flow::Continue };
    let Some(e) = s.edit.as_mut() else {
        return mod_api::Flow::Continue;
    };
    let focused = e.widgets.focused().is_some();
    let escape = event.key == "key.keyboard.escape";
    let enter = focused && (event.key == "key.keyboard.enter" || event.key == "key.keyboard.keypad.enter");
    let inventory_key = !focused && event.key == "key.keyboard.e";
    if escape || enter || inventory_key {
        s.stop_editing(host);
        return mod_api::Flow::Cancel;
    }
    let handled = e.widgets.key_pressed(host, event.key, event.modifiers).handled();
    if handled || focused { mod_api::Flow::Cancel } else { mod_api::Flow::Continue }
}

pub fn char_typed(host: &dyn ClientHost, event: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> mod_api::Flow {
    let mut guard = SCREEN.lock().unwrap();
    let Some(s) = guard.as_mut() else { return mod_api::Flow::Continue };
    let Some(e) = s.edit.as_mut() else { return mod_api::Flow::Continue };
    if e.widgets.char_typed(host, event.c).handled() { mod_api::Flow::Cancel } else { mod_api::Flow::Continue }
}
