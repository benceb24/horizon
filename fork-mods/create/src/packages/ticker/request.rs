//! The stock keeper's request screen (`StockKeeperRequestScreen`, `StockKeeperRequestMenu`):
//! the network's stock in rows of nine, grouped by the ticker's categories, a search box, the
//! order row of up to nine stacks, the address box and "Send". Drawn as the mod's own screen.
//!
//! Left click adds one to the order (shift: a stack, ctrl: ten), right click takes one away;
//! the wheel over an order (or shift-wheel over the list) does the same, else it scrolls the
//! list. A click on a category's header hides or shows it. An admin sees the network's padlock.
//! Holding a redstone requester the screen programs it instead ("Configure").
//!
//! Crafting (`recipesToOrder`): recipes sit in the blueprint row above the order; a click adds
//! or takes away one craft's worth of ingredients (see `craft`). Without a recipe viewer beside
//! the screen, a search that matches nothing in stock lists the crafting recipes for matching
//! items that the stock can make, under "Craft <search>"; a click puts one in the blueprint row as
//! the viewer's "+" does.
//!
//! Not ported: the clipboard's schematic list mode, the recipe viewer search sync button, the address suggestions of
//! `AddressEditBox`, and dragging the scroll bar.

use std::collections::HashSet;
use std::sync::Mutex;

use mod_api::client::widgets::{TextField, WidgetId, Widgets};
use mod_api::{ClientHost, DrawContext, Host, ItemStack, SoundPlay, Text};

use super::craft::{self, Craftable};
use super::entity::{self, Ticker};
use super::net::{self, Outgoing};
use crate::packages::boxes::summary::{Big, INF, same};
use crate::ui::{self, textures as tx};

const W: f32 = 226.0;
/// The category target of the recipe offers.
const OFFERS: i32 = i32::MIN;

/// `CategoryEntry`.
#[derive(Clone, Debug)]
struct Category {
    /// The ticker's category index (`-1` for "Unsorted").
    target: i32,
    name: String,
    y: i32,
    hidden: bool,
}

pub struct Screen {
    pub pos: [i32; 3],
    admin: bool,
    locked: bool,
    keeper: i32,
    blaze: Option<[i32; 3]>,
    widgets: Widgets,
    search: WidgetId,
    address: WidgetId,
    /// Stock arriving in parts (`newlyReceivedStockSnapshot`).
    incoming: Option<Vec<Big>>,
    /// `lastClientsideStockSnapshot`, by category (the last list is "Unsorted").
    snapshot: Option<Vec<Vec<Big>>>,
    /// `lastClientsideStockSnapshotAsSummary`.
    summary: Vec<Big>,
    snapshot_version: u64,
    seen_version: u64,
    links: i32,
    ticks_since_update: i32,
    displayed: Vec<Vec<Big>>,
    categories: Vec<Category>,
    hidden: HashSet<i32>,
    orders: Vec<Big>,
    /// `recipesToOrder`.
    recipes: Vec<Craftable>,
    /// `canRequestCraftingPackage`.
    can_craft: bool,
    /// The recipes the search offers, shown as the last list of `displayed`.
    offers: Vec<Craftable>,
    /// `forcedEntries`: counts stored as `-1 - left`.
    forced: Vec<Big>,
    scroll: f32,
    scroll_prev: f32,
    target: f32,
    empty_ticks: i32,
    success_ticks: i32,
    encode: bool,
    item_to_program: Option<ItemStack>,
    refresh_next: bool,
    move_to_top: bool,
    last_search: String,
    window_h: f32,
    close: bool,
    /// `ignoreTextInput`: the chat key that focused the search isn't typed into it.
    ignore_text: bool,
}

pub static SCREEN: Mutex<Option<Screen>> = Mutex::new(None);
/// The GUI size last drawn at (the click hooks lay out with it).
static SIZE: Mutex<[f32; 2]> = Mutex::new([427.0, 240.0]);

pub fn is_open() -> bool {
    SCREEN.lock().unwrap().is_some()
}

fn ui_sound(host: &dyn ClientHost, id: &str, volume: f32, pitch: f32) {
    let _ = host.play_local_sound(&SoundPlay::ui(id).with_volume(volume).with_pitch(pitch), 0);
}

fn count_of(list: &[Big], stack: &ItemStack) -> i32 {
    list.iter().filter(|b| same(&b.stack, stack)).map(|b| b.count).sum()
}

fn ticker_data(host: &dyn ClientHost, pos: [i32; 3]) -> Option<Ticker> {
    let level = host.local_player().and_then(|p| p.level(host))?;
    if !entity::is_ticker(host, level, pos) {
        return None;
    }
    Some(Ticker::load(&host.block_entity(level, pos)?.data(host)?))
}

fn name(host: &dyn ClientHost, s: &ItemStack) -> String {
    crate::equipment::storage::radial::stack_name(host, s)
}

pub fn open(host: &mut dyn ClientHost, pos: [i32; 3], admin: bool, locked: bool, keeper: i32, blaze: Option<[i32; 3]>) {
    let Some(t) = ticker_data(host, pos) else { return };
    if !host.mod_screen_open("create") {
        return;
    }
    let mut widgets = Widgets::new();
    let mut s = TextField::new([0.0, 0.0, 100.0, 9.0], 50);
    s.bordered = false;
    s.text_color = 0xFF4A_2D31;
    let search = widgets.add_text_field(s);
    let mut a = TextField::new([0.0, 0.0, 92.0, 10.0], 25);
    a.bordered = false;
    a.text_color = 0xFF71_4A40;
    a.set_value(&t.previous_address);
    let address = widgets.add_text_field(a);
    let player = host.local_player();
    let uuid = player.map(|p| p.uuid()).unwrap_or(0);
    let item_to_program = player.and_then(|p| mod_api::LivingRef::new(p.entity()).hand_item(&*host, mod_api::Hand::Main));
    let encode = item_to_program.as_ref().is_some_and(|s| {
        let id = s.item().id(&*host);
        id == crate::packages::network::requester::REQUESTER || crate::packages::shop::cloth::is_cloth_id(&id)
    });
    // `init`: the wood knock and page turn.
    ui_sound(host, "minecraft:block.wood.hit", 0.5, 1.5);
    ui_sound(host, "minecraft:item.book.page_turn", 1.0, 1.0);
    *SCREEN.lock().unwrap() = Some(Screen {
        pos,
        admin,
        locked,
        keeper,
        blaze,
        widgets,
        search,
        address,
        incoming: None,
        snapshot: None,
        summary: Vec::new(),
        snapshot_version: 0,
        seen_version: 0,
        links: 0,
        ticks_since_update: 15,
        displayed: Vec::new(),
        categories: Vec::new(),
        hidden: t.hidden_of(uuid).into_iter().collect(),
        orders: Vec::new(),
        recipes: Vec::new(),
        can_craft: false,
        offers: Vec::new(),
        forced: Vec::new(),
        scroll: 0.0,
        scroll_prev: 0.0,
        target: 0.0,
        empty_ticks: 0,
        success_ticks: 0,
        encode,
        item_to_program,
        refresh_next: true,
        move_to_top: true,
        last_search: String::new(),
        window_h: 216.0,
        close: false,
        ignore_text: false,
    });
}

/// Each ticker's last client stock snapshot (`lastClientsideStockSnapshotAsSummary`, for a
/// shop's trade overlay): parts arriving, the summary and the client tick it came at.
#[derive(Default)]
struct Snapshots {
    incoming: Vec<([i32; 3], Vec<Big>)>,
    done: Vec<([i32; 3], Vec<Big>, u64)>,
    asked: Vec<([i32; 3], u64)>,
}

static SNAPSHOTS: Mutex<Option<Snapshots>> = Mutex::new(None);
static TICKS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn snapshot_part(host: &dyn ClientHost, pos: [i32; 3], last: bool, items: &[Vec<u8>]) {
    let mut guard = SNAPSHOTS.lock().unwrap();
    let s = guard.get_or_insert_with(Snapshots::default);
    let i = match s.incoming.iter().position(|(p, _)| *p == pos) {
        Some(i) => i,
        None => {
            s.incoming.push((pos, Vec::new()));
            s.incoming.len() - 1
        }
    };
    s.incoming[i].1.extend(items.iter().filter_map(|b| net::decode_big(host, b)));
    if !last {
        return;
    }
    let (_, pool) = s.incoming.remove(i);
    let mut summary: Vec<Big> = Vec::new();
    for b in pool {
        match summary.iter_mut().find(|e| same(&e.stack, &b.stack)) {
            Some(e) => e.count = e.count.saturating_add(b.count).min(INF),
            None => summary.push(b),
        }
    }
    let now = TICKS.load(std::sync::atomic::Ordering::Relaxed);
    s.done.retain(|(p, ..)| *p != pos);
    s.done.push((pos, summary, now));
}

/// The ticker at `pos`'s last stock seen on this client, asked for again once it is more than 15
/// ticks old (`getTicksSinceLastUpdate`, `refreshClientStockSnapshot`). None before the first
/// answer.
pub fn cached_stock(_host: &dyn ClientHost, pos: [i32; 3]) -> Option<Vec<Big>> {
    let now = TICKS.load(std::sync::atomic::Ordering::Relaxed);
    let mut guard = SNAPSHOTS.lock().unwrap();
    let s = guard.get_or_insert_with(Snapshots::default);
    let seen = s.done.iter().find(|(p, ..)| *p == pos).map(|(_, v, t)| (v.clone(), *t));
    let asked = s.asked.iter().find(|(p, _)| *p == pos).map(|(_, t)| *t);
    let stale = seen.as_ref().is_none_or(|(_, t)| now.saturating_sub(*t) > 15);
    if stale && asked.is_none_or(|t| now.saturating_sub(t) > 15) {
        s.asked.retain(|(p, _)| *p != pos);
        s.asked.push((pos, now));
        net::queue(Outgoing::Stock(pos));
    }
    seen.map(|(v, _)| v)
}

/// `receiveStockPacket`: parts are gathered; the last one sorts them into the categories.
pub fn receive(host: &dyn ClientHost, pos: [i32; 3], last: bool, links: i32, items: &[Vec<u8>]) {
    snapshot_part(host, pos, last, items);
    let mut guard = SCREEN.lock().unwrap();
    let Some(s) = guard.as_mut() else { return };
    if s.pos != pos {
        return;
    }
    s.links = links;
    let incoming = s.incoming.get_or_insert_with(Vec::new);
    incoming.extend(items.iter().filter_map(|b| net::decode_big(host, b)));
    if !last {
        return;
    }
    let mut pool = s.incoming.take().unwrap_or_default();
    s.summary = Vec::new();
    for b in &pool {
        match s.summary.iter_mut().find(|e| same(&e.stack, &b.stack)) {
            Some(e) => e.count = e.count.saturating_add(b.count).min(INF),
            None => s.summary.push(b.clone()),
        }
    }
    let categories = ticker_data(host, pos).map(|t| t.categories).unwrap_or_default();
    let mut snapshot = Vec::new();
    for c in &categories {
        let mut in_category = Vec::new();
        if !c.is_empty() {
            pool.retain(|b| {
                if crate::logistics::filter::test(host, c, &b.stack) {
                    in_category.push(b.clone());
                    false
                } else {
                    true
                }
            });
        }
        snapshot.push(in_category);
    }
    snapshot.push(pool);
    s.snapshot = Some(snapshot);
    s.snapshot_version += 1;
}

// --- Layout. ---

#[derive(Clone, Copy)]
struct L {
    x: f32,
    y: f32,
    h: f32,
    items_x: f32,
    items_y: f32,
    order_y: f32,
    lock_x: f32,
    beside_y: f32,
}

/// `init`: the window is as tall as fits in whole body rows (at most 17).
fn window_height(gui_h: f32) -> f32 {
    let (header, footer, body) = (tx::STOCK_KEEPER_REQUEST_HEADER.h, tx::STOCK_KEEPER_REQUEST_FOOTER.h, tx::STOCK_KEEPER_REQUEST_BODY.h);
    let mut h = gui_h - 10.0;
    h -= (h - header - footer).rem_euclid(body);
    h.min(header + footer + body * 17.0)
}

/// Draws the screen's widgets with `hide` moved off screen, then puts `hide` back as it was.
fn draw_without(s: &mut Screen, hide: WidgetId, draw: &mut dyn DrawContext, host: &dyn ClientHost, mouse: [f32; 2]) {
    let saved = s.widgets.text_field(hide).cloned();
    if let Some(f) = s.widgets.text_field_mut(hide) {
        f.rect = [-10_000.0, -10_000.0, f.rect[2], f.rect[3]];
    }
    let _ = s.widgets.draw(draw, host, mouse);
    if let (Some(saved), Some(f)) = (saved, s.widgets.text_field_mut(hide)) {
        *f = saved;
    }
}

fn layout(size: [f32; 2]) -> L {
    let h = window_height(size[1]);
    let x = ((size[0] - W) / 2.0).floor();
    let y = ((size[1] - h) / 2.0).floor();
    L {
        x,
        y,
        h,
        items_x: x + ((W - 180.0) / 2.0).floor() + 1.0,
        items_y: y + 33.0,
        order_y: y + h - 72.0,
        lock_x: x + 186.0,
        beside_y: y + 18.0,
    }
}

impl Screen {
    fn search_value(&self) -> String {
        self.widgets.text_field(self.search).map(|f| f.value().to_owned()).unwrap_or_default()
    }

    fn address_value(&self) -> String {
        self.widgets.text_field(self.address).map(|f| f.value().to_owned()).unwrap_or_default()
    }

    fn order_for(&self, stack: &ItemStack) -> Option<usize> {
        self.orders.iter().position(|o| same(&o.stack, stack))
    }

    fn settled(&self) -> bool {
        self.scroll == self.target
    }

    /// `getMaxScroll`.
    fn max_scroll(&self) -> i32 {
        let visible = self.window_h as i32 - 84;
        let mut rows = 2;
        for (i, list) in self.displayed.iter().enumerate() {
            if list.is_empty() {
                continue;
            }
            rows += 1;
            if self.categories.len() <= i || !self.categories[i].hidden {
                rows += (list.len() as i32 + 8) / 9;
            }
        }
        ((rows * 20 - visible + 50) / 20).max(0)
    }

    fn clamp_scroll(&mut self) {
        let max = self.max_scroll() as f32;
        let t = self.target.clamp(0.0, max);
        if t != self.target {
            self.target = t;
            self.scroll = t;
            self.scroll_prev = t;
        }
    }

    /// `refreshSearchResults`.
    fn refresh(&mut self, host: &dyn ClientHost, back_up: bool) {
        self.displayed = Vec::new();
        if back_up {
            self.target = 0.0;
            self.scroll = 0.0;
            self.scroll_prev = 0.0;
        }
        let Some(source) = self.snapshot.clone() else {
            self.clamp_scroll();
            return;
        };
        let be_categories = ticker_data(host, self.pos).map(|t| t.categories).unwrap_or_default();
        self.categories = be_categories
            .iter()
            .enumerate()
            .map(|(i, c)| Category {
                target: i as i32,
                name: net::stack_of(host, c).map(|s| name(host, &s)).unwrap_or_default(),
                y: 0,
                hidden: self.hidden.contains(&(i as i32)),
            })
            .collect();
        let unsorted = ui::plain(host, &ui::lang("gui.stock_keeper.unsorted_category"));
        self.categories.push(Category { target: -1, name: unsorted, y: 0, hidden: self.hidden.contains(&-1) });
        while self.categories.len() < source.len() {
            self.categories.insert(self.categories.len() - 1, Category { target: i32::MAX, name: String::new(), y: 0, hidden: false });
        }
        let search = self.search_value();
        self.displayed = if search.trim().is_empty() {
            source.clone()
        } else {
            let (mode, value) = match search.chars().next() {
                Some('@') => (1, search[1..].to_lowercase()),
                Some('#') => (2, search[1..].to_lowercase()),
                _ => (0, search.to_lowercase()),
            };
            source
                .iter()
                .map(|list| {
                    list.iter()
                        .filter(|b| {
                            let id = b.stack.item().id(host);
                            let (ns, path) = id.split_once(':').unwrap_or(("minecraft", id.as_str()));
                            match mode {
                                1 => ns.contains(&value),
                                2 => host
                                    .tags()
                                    .item_tags(b.stack.item())
                                    .unwrap_or_default()
                                    .into_iter()
                                    .filter_map(|t| host.tags().name(t))
                                    .any(|n| n.to_string().contains(&value)),
                                _ => name(host, &b.stack).to_lowercase().contains(&value) || path.contains(&value),
                            }
                        })
                        .cloned()
                        .collect()
                })
                .collect()
        };
        // The recipe offers (a recipe viewer's stand-in) for a plain search.
        self.offers = Vec::new();
        let value = search.trim().to_lowercase();
        // Only when no stock matches, so the stock list keeps Create's layout.
        let nothing = self.displayed.iter().all(|l| l.is_empty());
        if nothing && !value.is_empty() && !search.starts_with('@') && !search.starts_with('#') {
            let matches = |st: &ItemStack| {
                let id = st.item().id(host);
                let path = id.split_once(':').map_or(id.as_str(), |(_, p)| p).to_owned();
                name(host, st).to_lowercase().contains(&value) || path.contains(&value)
            };
            let summary = self.summary.clone();
            self.offers = craft::recipes_for(host, &matches, 256)
                .into_iter()
                .filter(|c| craft::in_stock(host, c, &summary))
                .take(27)
                .collect();
        }
        if !self.offers.is_empty() {
            self.displayed.push(self.offers.iter().map(|c| Big { stack: c.stack.clone(), count: c.output }).collect());
            let title = Text::translate("create.gui.stock_keeper.craft", vec![Text::literal(search.trim().to_owned())]);
            self.categories.push(Category { target: OFFERS, name: ui::plain(host, &title), y: 0, hidden: false });
        }
        let mut any = !self.offers.is_empty();
        let mut y = 0;
        let n = source.len();
        for i in 0..self.displayed.len() {
            self.categories[i].y = y;
            let list = &self.displayed[i];
            if list.is_empty() {
                continue;
            }
            if i + 1 < n {
                any = true;
            }
            y += 20;
            if !self.categories[i].hidden {
                y += ((list.len() as i32 + 8) / 9) * 20;
            }
        }
        if !any {
            self.categories.clear();
        }
        self.clamp_scroll();
        self.can_craft = craft::update_amounts(host, &mut self.recipes, &self.orders);
    }

    /// The list index of the recipe offers, if shown.
    fn offers_index(&self) -> Option<usize> {
        (!self.offers.is_empty()).then(|| self.displayed.len() - 1)
    }

    /// `requestCraftable` on recipe `i`, then `updateCraftableAmounts`.
    fn request_craftable(&mut self, host: &dyn ClientHost, i: usize, diff: i32) {
        let summary = self.summary.clone();
        if let Some(c) = self.recipes.get_mut(i) {
            craft::request(host, c, diff, &summary, &mut self.orders);
        }
        self.can_craft = craft::update_amounts(host, &mut self.recipes, &self.orders);
    }

    /// `StockKeeperTransferHandler.transferRecipeOnClient` for offer `i`.
    fn take_offer(&mut self, host: &dyn ClientHost, i: usize, max: bool) {
        let Some(offer) = self.offers.get(i).cloned() else { return };
        if self.recipes.iter().any(|c| c.recipe == offer.recipe) || self.orders.len() >= 9 {
            return;
        }
        if !craft::in_stock(host, &offer, &self.summary) {
            return;
        }
        let transfer = if max { host.max_stack_size(offer.stack.item()).unwrap_or(64) as i32 } else { 1 };
        self.recipes.push(offer);
        if let Some(f) = self.widgets.text_field_mut(self.search) {
            f.set_value("");
        }
        self.refresh_next = true;
        let i = self.recipes.len() - 1;
        self.request_craftable(host, i, transfer);
    }

    /// The blueprint row's left edge (`jeiX`).
    fn recipe_x(&self, l: &L) -> f32 {
        l.x + ((W - 20.0 * self.recipes.len() as f32) / 2.0).floor() + 1.0
    }

    /// `revalidateOrders`.
    fn revalidate(&mut self) {
        if self.snapshot.is_none() {
            self.orders.clear();
            return;
        }
        for o in &mut self.orders {
            o.count = o.count.min(count_of(&self.summary, &o.stack));
        }
        self.orders.retain(|o| o.count > 0);
    }

    /// `getHoveredSlot`: (category, slot); category -1 is the order row.
    fn hovered(&self, l: &L, mouse: [f32; 2]) -> Option<(i32, usize)> {
        let x = mouse[0].floor() as i32 + 1;
        let y = mouse[1].floor() as i32;
        let items_x = l.items_x as i32;
        if x < items_x || x >= items_x + 180 {
            return None;
        }
        let order_y = l.order_y as i32;
        if y >= order_y && y < order_y + 20 {
            let col = ((x - items_x) / 20) as usize;
            return (col < self.orders.len()).then_some((-1, col));
        }
        let recipe_y = order_y - 31;
        if y >= recipe_y && y < recipe_y + 20 {
            let col = (x - self.recipe_x(l) as i32).div_euclid(20);
            if col >= 0 && (col as usize) < self.recipes.len() {
                return Some((-2, col as usize));
            }
        }
        let top = l.y as i32;
        if y < top + 16 || y > top + l.h as i32 - 80 {
            return None;
        }
        if !self.settled() {
            return None;
        }
        let local_y = y - l.items_y as i32;
        for (i, list) in self.displayed.iter().enumerate() {
            let (cy, hidden) = if self.categories.is_empty() { (0, false) } else { (self.categories[i].y, self.categories[i].hidden) };
            if hidden {
                continue;
            }
            let head = if self.categories.is_empty() { 4 } else { 20 };
            let row = ((local_y - head - cy) as f32 / 20.0 + self.target).floor() as i32;
            let col = (x - items_x) / 20;
            let slot = row * 9 + col;
            if slot < 0 {
                return None;
            }
            if (slot as usize) < list.len() {
                return Some((i as i32, slot as usize));
            }
        }
        None
    }

    fn entry(&self, (cat, slot): (i32, usize)) -> Option<Big> {
        match cat {
            -2 => self.recipes.get(slot).map(|c| Big { stack: c.stack.clone(), count: c.count }),
            -1 => self.orders.get(slot).cloned(),
            _ => self.displayed.get(cat as usize)?.get(slot).cloned(),
        }
    }

    fn confirm_hovered(l: &L, m: [f32; 2]) -> bool {
        let (cx, cy) = (l.x + 143.0, l.y + l.h - 39.0);
        m[0] >= cx && m[0] < cx + 78.0 && m[1] >= cy && m[1] < cy + 18.0
    }

    /// `sendIt`.
    fn send(&mut self, host: &dyn ClientHost) {
        self.revalidate();
        if self.orders.is_empty() {
            return;
        }
        self.forced = Vec::new();
        for o in &self.orders {
            let have = count_of(&self.summary, &o.stack);
            if have != INF {
                self.forced.push(Big { stack: o.stack.clone(), count: -1 - (have - o.count).max(0) });
            }
        }
        let crafts = if self.can_craft && !self.recipes.is_empty() { craft::crafts(host, &self.recipes, &self.orders) } else { Vec::new() };
        self.recipes = Vec::new();
        net::queue(Outgoing::Order(self.pos, std::mem::take(&mut self.orders), self.address_value(), self.encode, crafts));
        self.ticks_since_update = 10;
        self.success_ticks = 1;
        if self.encode {
            // `programRequester` closes the menu on the server.
            self.close = true;
        }
    }

    fn keeper_gone(&self, host: &dyn ClientHost) -> bool {
        if self.keeper >= 0 {
            return host.entity(self.keeper as u32).is_none();
        }
        if let Some(b) = self.blaze {
            let Some(level) = host.local_player().and_then(|p| p.level(host)) else { return true };
            return !level.block(host, b).is_some_and(|x| x.id(host) == "create:blaze_burner");
        }
        true
    }
}

/// `containerTick` and `removed`.
pub fn client_tick(host: &mut dyn ClientHost) {
    TICKS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut guard = SCREEN.lock().unwrap();
    let Some(s) = guard.as_mut() else { return };
    let gone = ticker_data(host, s.pos).is_none() || s.keeper_gone(host);
    if host.mod_screen() != Some("create") || gone || s.close {
        // `removed`: the address is kept and the hidden categories saved.
        net::queue(Outgoing::Order(s.pos, Vec::new(), s.address_value(), false, Vec::new()));
        net::queue(Outgoing::Hide(s.pos, s.hidden.iter().copied().collect()));
        let close = gone || s.close;
        *guard = None;
        drop(guard);
        if close && host.mod_screen() == Some("create") {
            host.mod_screen_close("create");
        }
        return;
    }
    if !s.forced.is_empty() {
        let summary = s.summary.clone();
        s.forced.retain(|f| count_of(&summary, &f.stack) > -f.count - 1);
    }
    if s.displayed.iter().all(|l| l.is_empty()) {
        s.empty_ticks += 1;
    } else {
        s.empty_ticks = 0;
    }
    if s.success_ticks > 0 && s.orders.is_empty() {
        s.success_ticks += 1;
    } else {
        s.success_ticks = 0;
    }
    if s.snapshot_version != s.seen_version {
        s.seen_version = s.snapshot_version;
        s.refresh(host, false);
        s.revalidate();
    }
    let search = s.search_value();
    if search != s.last_search {
        s.last_search = search;
        s.refresh_next = true;
        s.move_to_top = true;
    }
    if s.refresh_next {
        s.refresh_next = false;
        let top = s.move_to_top;
        s.refresh(host, top);
    }
    // `itemScroll.tickChaser()` (`Chaser.EXP`).
    s.scroll_prev = s.scroll;
    s.scroll += (s.target - s.scroll) * 0.5;
    if (s.scroll - s.target).abs() < 0.0625 {
        s.scroll = s.target;
    }
    if s.ticks_since_update < 100 {
        s.ticks_since_update += 1;
    }
    if s.ticks_since_update > 15 {
        s.ticks_since_update = 0;
        net::queue(Outgoing::Stock(s.pos));
    }
}

// --- Drawing. ---

/// `drawItemCount`: the count in `NUMBERS` digits, bottom right of the slot at `at`.
fn draw_count(draw: &mut dyn DrawContext, at: [f32; 2], count: i32) {
    let text = if count >= INF {
        "+".to_owned()
    } else if count >= 1_000_000 {
        format!("{}m", count / 1_000_000)
    } else if count >= 10_000 {
        format!("{}k", count / 1000)
    } else if count >= 1000 {
        format!("{:?}k", (count * 10 / 1000) as f32 / 10.0)
    } else if count >= 100 {
        count.to_string()
    } else {
        format!(" {count}")
    };
    if text.trim().is_empty() {
        return;
    }
    let n = &tx::NUMBERS;
    let mut x = (-(text.chars().count() as f32) * 2.5).floor();
    for c in text.chars() {
        let (mut w, mut off) = (n.w, (c as i32 - '0' as i32) as f32 * 6.0);
        match c {
            ' ' => {
                x += 4.0;
                continue;
            }
            '+' => {
                w = 9.0;
                off = 84.0;
            }
            '.' => {
                w = 3.0;
                off = 60.0;
            }
            'k' => off = 64.0,
            'm' => {
                w = 7.0;
                off = 70.0;
            }
            _ => {}
        }
        draw.sprite(n.sheet, [n.x + off, n.y, w, n.h], [at[0] + 14.0 + x, at[1] + 10.0, w, n.h], None);
        x += w - 1.0;
    }
}

impl Screen {
    /// `renderItemEntry`.
    fn draw_entry(&self, draw: &mut dyn DrawContext, at: [f32; 2], b: &Big, hovered: bool, order_row: bool) {
        let mut shown = b.count;
        if !order_row {
            if b.count < INF {
                let forced = count_of(&self.forced, &b.stack);
                if forced != 0 {
                    shown = shown.min(-forced - 1);
                }
                if let Some(o) = self.order_for(&b.stack) {
                    shown -= self.orders[o].count;
                }
                shown = shown.max(0);
            }
            tx::STOCK_KEEPER_REQUEST_SLOT.draw(draw, at);
        }
        if shown != 0 {
            let scale = if hovered { 1.075 } else { 1.0 };
            let size = 16.0 * scale;
            let mut one = b.stack.clone();
            let _ = one.set_count(1);
            draw.item_stack(&one, [at[0] + 10.0 - 9.0 * scale, at[1] + 10.0 - 9.0 * scale], size);
        }
        if shown > 1 {
            draw_count(draw, at, shown);
        }
    }
}

/// `renderItemEntry` of a `CraftableBigItemStack`: the item always, and its count when given.
fn draw_craftable(draw: &mut dyn DrawContext, at: [f32; 2], stack: &ItemStack, count: Option<i32>, hovered: bool) {
    let scale = if hovered { 1.075 } else { 1.0 };
    let mut one = stack.clone();
    let _ = one.set_count(1);
    draw.item_stack(&one, [at[0] + 10.0 - 9.0 * scale, at[1] + 10.0 - 9.0 * scale], 16.0 * scale);
    if let Some(n) = count {
        draw_count(draw, at, n);
    }
}

fn wrap(draw: &dyn DrawContext, text: &str, width: f32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split(' ') {
        let candidate = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
        if draw.text_width(&candidate) > width && !line.is_empty() {
            lines.push(std::mem::take(&mut line));
            line = word.to_owned();
        } else {
            line = candidate;
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

fn alpha(argb_rgb: u32, a: f32) -> u32 {
    (((a.clamp(0.0, 1.0) * 255.0) as u32) << 24) | (argb_rgb & 0xFF_FFFF)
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
    s.window_h = window_height(size[1]);
    let l = layout(size);
    let (x, y, h) = (l.x, l.y, l.h);
    draw.fill_gradient([0.0, 0.0, size[0], size[1]], 0xC010_1010, 0xD010_1010);
    let scroll = s.scroll;
    let hovered = s.hovered(&l, mouse);

    // The window.
    tx::STOCK_KEEPER_REQUEST_HEADER.draw(draw, [x - 15.0, y]);
    let mut yy = y + tx::STOCK_KEEPER_REQUEST_HEADER.h;
    let rows = ((h - tx::STOCK_KEEPER_REQUEST_HEADER.h - tx::STOCK_KEEPER_REQUEST_FOOTER.h) / tx::STOCK_KEEPER_REQUEST_BODY.h) as i32;
    for _ in 0..rows {
        tx::STOCK_KEEPER_REQUEST_BODY.draw(draw, [x - 15.0, yy]);
        yy += tx::STOCK_KEEPER_REQUEST_BODY.h;
    }
    tx::STOCK_KEEPER_REQUEST_FOOTER.draw(draw, [x - 15.0, yy]);

    let address_rect = [x + 27.0, y + h - 36.0, 92.0, 10.0];
    let address_focused = s.widgets.focused() == Some(s.address);
    if s.address_value().trim().is_empty() && !address_focused {
        let t = ui::plain(host, &ui::lang("gui.stock_keeper.package_address"));
        draw.text(&t, [address_rect[0], address_rect[1]], 0xFFCD_BCA8, false);
    }

    // The keeper, left of the window.
    if s.keeper >= 0
        && let Some(e) = host.entity(s.keeper as u32)
    {
        let bb = e.bounding_box(host).unwrap_or([[0.0; 3], [1.0; 3]]);
        let (bx, by) = ((bb[1][0] - bb[0][0]).max(0.0), (bb[1][1] - bb[0][1]).max(0.0));
        let off_x = ((bx - 1.0).max(0.0) * 50.0) as f32;
        let off_y = ((by - 1.0).max(0.0) * 25.0) as f32;
        let ex = x - 35.0 - off_x;
        let ey = y + h - 47.0 - off_y;
        let look = mod_api::GuiEntityLook::At([mouse[0], mouse[1].clamp(ey - 50.0, ey + 10.0)]);
        let view = mod_api::GuiEntityView::new([ex - 100.0, ey - 100.0, ex + 100.0, ey + 100.0], 50.0, 0.0, look);
        let _ = draw.entity(&mod_api::GuiEntity::existing(e), view);
    }
    if s.blaze.is_some()
        && let Some(burner) = item(host, "create:blaze_burner")
    {
        draw.item_stack(&burner, [x - 35.0 - 24.0, y + h - 43.0 - 40.0], 48.0);
    }
    if s.encode
        && let Some(it) = &s.item_to_program
    {
        draw.item_stack(it, [x + W + 5.0, y + h - 70.0], 56.0);
    }

    // The order row.
    for (i, b) in s.orders.iter().enumerate().take(9) {
        let hov = hovered == Some((-1, i));
        s.draw_entry(draw, [l.items_x + i as f32 * 20.0, l.order_y], b, hov, true);
    }
    if s.orders.len() > 9 {
        draw.text(&format!("[+{}]", s.orders.len() - 9), [x + W - 40.0, l.order_y + 21.0], 0xFFF8_F8EC, true);
    }
    let just_sent = s.orders.is_empty() && s.success_ticks > 0;
    if Screen::confirm_hovered(&l, mouse) && !just_sent {
        tx::STOCK_KEEPER_REQUEST_SEND_HOVER.draw(draw, [x + W - 81.0, y + h - 41.0]);
    }
    let title = ui::plain(host, &ui::lang("gui.stock_keeper.title"));
    let tw = draw.text_width(&title);
    draw.text(&title, [x + (W / 2.0).floor() - (tw / 2.0).floor(), y + 4.0], 0xFF71_4A40, false);
    let label = ui::plain(host, &ui::lang(if s.encode { "gui.stock_keeper.configure" } else { "gui.stock_keeper.send" }));
    let lw = draw.text_width(&label);
    let label_at = [x + W - 42.0 - (lw / 2.0).floor(), y + h - 35.0];
    if just_sent {
        let a = ((s.success_ticks as f32 - 5.0) / 5.0).clamp(0.0, 1.0);
        if s.success_ticks < 10 {
            draw.text(&label, [label_at[0] + a * a * 50.0, label_at[1]], alpha(0x25_2525, 1.0 - a * a), false);
        }
        let msg = ui::plain(host, &ui::lang("gui.stock_keeper.request_sent"));
        let a = ((s.success_ticks as f32 - 10.0) / 5.0).clamp(0.0, 1.0);
        let mw = draw.text_width(&msg);
        let mx = x + (W / 2.0).floor() - ((mw + 10.0) / 2.0).floor();
        let my = l.order_y + 5.0;
        if a > 0.0 {
            tx::STOCK_KEEPER_REQUEST_BANNER_L.draw(draw, [mx - 8.0, my - 4.0]);
            let m = &tx::STOCK_KEEPER_REQUEST_BANNER_M;
            draw.sprite(m.sheet, [m.x, m.y, m.w, m.h], [mx, my - 4.0, mw + 14.0, 16.0], None);
            tx::STOCK_KEEPER_REQUEST_BANNER_R.draw(draw, [mx + mw + 10.0, my - 4.0]);
            draw.text(&msg, [mx + 5.0, my], alpha(0x8C_5D4B, a), false);
        }
    } else {
        draw.text(&label, label_at, 0xFF25_2525, false);
    }

    // The scrolling list.
    let dy = -scroll * 20.0;
    let clip = [x + 16.0, y + 17.0, 199.0, (h - 80.0) - 17.0];
    let clipped = draw.push_clip(clip).is_ok();
    let max_scroll = s.max_scroll();
    let mut slice = -2.0;
    while slice < (max_scroll * 20) as f32 + h - 72.0 {
        if !(slice + dy < -20.0) && !(slice + dy > h - 72.0) {
            tx::STOCK_KEEPER_REQUEST_BG.draw(draw, [x + 22.0, y + slice + 18.0 + dy]);
        }
        slice += tx::STOCK_KEEPER_REQUEST_BG.h;
    }
    let search_y = y + 22.0;
    tx::STOCK_KEEPER_REQUEST_SEARCH.draw(draw, [x + 42.0, search_y - 5.0 + dy]);
    if let Some(f) = s.widgets.text_field_mut(s.search) {
        f.rect = [x + 71.0, search_y + dy, 100.0, 9.0];
    }
    if let Some(f) = s.widgets.text_field_mut(s.address) {
        f.rect = address_rect;
    }
    let search_focused = s.widgets.focused() == Some(s.search);
    if s.search_value().trim().is_empty() && !search_focused {
        let t = ui::plain(host, &ui::lang("gui.stock_keeper.search_items"));
        let w = draw.text_width(&t);
        draw.text(&t, [x + (W / 2.0).floor() - (w / 2.0).floor(), search_y + dy], 0xFF4A_2D31, false);
    }
    // Fields: the search box scrolls with the list (drawn inside the clip), the address box is
    // drawn after the clip closes.
    let all_empty = s.displayed.iter().all(|l| l.is_empty());
    if all_empty {
        let key = if s.snapshot.is_none() {
            "gui.stock_keeper.checking_stocks"
        } else if s.links == 0 {
            "gui.stock_keeper.no_packagers_linked"
        } else if s.snapshot.as_ref().is_some_and(|v| v.is_empty()) {
            "gui.stock_keeper.inventories_empty"
        } else {
            "gui.stock_keeper.no_search_results"
        };
        let a = ((s.empty_ticks as f32 - 10.0) / 5.0).clamp(0.0, 1.0);
        if a > 0.0 {
            let msg = ui::plain(host, &ui::lang(key));
            for (i, line) in wrap(draw, &msg, 160.0).iter().enumerate() {
                let lw = draw.text_width(line);
                let at = [x + (W / 2.0).floor() - (lw / 2.0).floor(), l.items_y + 20.0 + i as f32 * 10.0 + dy];
                draw.text(line, [at[0] + 1.0, at[1] + 1.0], alpha(0x4A_2D31, a), false);
                draw.text(line, at, alpha(0xF8_F8EC, a), false);
            }
        }
    }
    for (ci, list) in s.displayed.iter().enumerate() {
        if list.is_empty() {
            continue;
        }
        let entry = s.categories.get(ci);
        let cy = entry.map_or(0, |e| e.y) as f32;
        if let Some(e) = entry {
            let t = if e.hidden { &tx::STOCK_KEEPER_CATEGORY_HIDDEN } else { &tx::STOCK_KEEPER_CATEGORY_SHOWN };
            t.draw(draw, [l.items_x, l.items_y + cy + 6.0 + dy]);
            draw.text(&e.name, [l.items_x + 10.0, l.items_y + cy + 8.0 + dy], 0xFF4A_2D31, false);
            draw.text(&e.name, [l.items_x + 9.0, l.items_y + cy + 7.0 + dy], 0xFFF8_F8EC, false);
            if e.hidden {
                continue;
            }
        }
        let head = if s.categories.is_empty() { 4.0 } else { 20.0 };
        for (i, b) in list.iter().enumerate() {
            let py = l.items_y + cy + head + (i / 9) as f32 * 20.0;
            let cull = py + dy;
            if cull < y {
                continue;
            }
            if cull > y + h - 72.0 {
                break;
            }
            let hov = hovered == Some((ci as i32, i));
            if Some(ci) == s.offers_index() {
                tx::STOCK_KEEPER_REQUEST_SLOT.draw(draw, [l.items_x + (i % 9) as f32 * 20.0, cull]);
                draw_craftable(draw, [l.items_x + (i % 9) as f32 * 20.0, cull], &b.stack, None, hov);
                continue;
            }
            s.draw_entry(draw, [l.items_x + (i % 9) as f32 * 20.0, cull], b, hov, false);
        }
    }
    if s.admin {
        let t = if s.locked { &tx::STOCK_KEEPER_REQUEST_LOCKED } else { &tx::STOCK_KEEPER_REQUEST_UNLOCKED };
        t.draw(draw, [l.lock_x, l.beside_y + dy]);
    }
    if clipped {
        // The search box inside the clip, the address box below it after the clip closes; the
        // other field is drawn off screen and put back, so each keeps its own caret layout.
        let (search, address) = (s.search, s.address);
        draw_without(s, address, draw, host, mouse);
        let _ = draw.pop_clip();
        draw_without(s, search, draw, host, mouse);
    } else {
        let _ = s.widgets.draw(draw, host, mouse);
    }

    // The blueprint row (`recipesToOrder`), over the list (Create draws it at z 200).
    if !s.recipes.is_empty() {
        let (rx, ry) = (s.recipe_x(&l), l.order_y - 31.0);
        let mut xo = rx - 3.0;
        tx::STOCK_KEEPER_REQUEST_BLUEPRINT_LEFT.draw(draw, [xo, ry - 3.0]);
        xo += 10.0;
        for _ in 0..=(s.recipes.len() - 1) * 5 {
            tx::STOCK_KEEPER_REQUEST_BLUEPRINT_MIDDLE.draw(draw, [xo, ry - 3.0]);
            xo += 4.0;
        }
        tx::STOCK_KEEPER_REQUEST_BLUEPRINT_RIGHT.draw(draw, [xo, ry - 3.0]);
        for (i, c) in s.recipes.iter().enumerate() {
            let hov = hovered == Some((-2, i));
            draw_craftable(draw, [rx + i as f32 * 20.0, ry], &c.stack, Some(c.count), hov);
        }
    }
    // The scroll bar.
    let window = h - 92.0;
    let total = max_scroll as f32 * 20.0 + window;
    let bar = (window / total * (window - 2.0)).floor().max(5.0);
    if bar < window - 2.0 {
        let bx = l.items_x + 180.0;
        let by = y + 15.0 + scroll * 20.0 / total * (window - 2.0);
        let p = &tx::STOCK_KEEPER_REQUEST_SCROLL_PAD;
        draw.sprite(p.sheet, [p.x, p.y, p.w, p.h], [bx, by, p.w, bar], None);
        tx::STOCK_KEEPER_REQUEST_SCROLL_TOP.draw(draw, [bx, by]);
        if bar > 16.0 {
            tx::STOCK_KEEPER_REQUEST_SCROLL_MID.draw(draw, [bx, by + (bar / 2.0).floor() - 4.0]);
        }
        tx::STOCK_KEEPER_REQUEST_SCROLL_BOT.draw(draw, [bx, by + bar - 5.0]);
    }

    // `renderForeground`: tooltips.
    let mut tip: Vec<Text> = Vec::new();
    if let Some(hv) = hovered
        && let Some(b) = s.entry(hv)
    {
        let craftable = hv.0 == -2 || Some(hv.0) == s.offers_index().map(|i| i as i32);
        let n = Text::literal(name(host, &b.stack));
        tip = vec![if craftable { Text::translate("create.gui.stock_keeper.craft", vec![n]) } else { n }];
    }
    if scroll < 1.0 && s.admin && mouse[1] > l.beside_y && mouse[1] <= l.beside_y + 15.0 && mouse[0] > l.lock_x && mouse[0] <= l.lock_x + 15.0 {
        tip = vec![
            ui::lang(if s.locked { "gui.stock_keeper.network_locked" } else { "gui.stock_keeper.network_open" }),
            ui::colored(ui::lang("gui.stock_keeper.network_lock_tip"), 0xAAAAAA, false),
            ui::colored(ui::lang("gui.stock_keeper.network_lock_tip_1"), 0xAAAAAA, false),
            ui::colored(ui::lang("gui.stock_keeper.network_lock_tip_2"), 0x555555, true),
        ];
    }
    if s.address_value().trim().is_empty() && !address_focused && ui::inside(mouse, address_rect) {
        tip = vec![
            ui::colored(ui::lang("gui.factory_panel.restocker_address"), ui::HEADER_RGB, false),
            ui::colored(ui::lang("gui.schedule.lmb_edit"), 0x555555, true),
        ];
    }
    ui::tooltip(draw, &tip, mouse);
}

fn item(host: &dyn Host, id: &str) -> Option<ItemStack> {
    let mut nbt = mod_api::Compound::new();
    nbt.insert("id".into(), mod_api::Tag::String(id.into()));
    nbt.insert("count".into(), mod_api::Tag::Int(1));
    ItemStack::from_nbt(host, &nbt)
}

// --- Input. ---

fn add_order(host: &dyn ClientHost, s: &mut Screen, stack: &ItemStack) -> Option<usize> {
    if let Some(i) = s.order_for(stack) {
        return Some(i);
    }
    if s.orders.len() >= 9 {
        return None;
    }
    let mut one = stack.clone();
    let _ = one.set_count(1);
    s.orders.push(Big { stack: one, count: 0 });
    ui_sound(host, "minecraft:block.wool.step", 0.75, 1.2);
    ui_sound(host, "minecraft:block.bamboo_wood.step", 0.75, 0.8);
    Some(s.orders.len() - 1)
}

fn take_from(host: &dyn ClientHost, s: &mut Screen, i: usize, n: i32) {
    let current = s.orders[i].count;
    s.orders[i].count = current - n;
    if s.orders[i].count <= 0 {
        s.orders.remove(i);
        ui_sound(host, "minecraft:block.wool.step", 0.75, 1.8);
        ui_sound(host, "minecraft:block.bamboo_wood.step", 0.75, 1.8);
    } else if s.orders[i].count != current {
        ui_sound(host, crate::fx::sounds::SCROLL_VALUE.events[0].0, 0.25, 1.2);
    }
}

pub fn mouse_pressed(host: &dyn ClientHost, event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> mod_api::Flow {
    let mut guard = SCREEN.lock().unwrap();
    let Some(s) = guard.as_mut() else { return mod_api::Flow::Continue };
    let mouse = event.screen.mouse;
    let l = layout(*SIZE.lock().unwrap());
    let lmb = event.button == 0;
    let rmb = event.button == 1;
    let shift = event.modifiers & 1 != 0;
    let ctrl = event.modifiers & 2 != 0;
    let search_rect = s.widgets.text_field(s.search).map(|f| f.rect).unwrap_or_default();
    let address_rect = s.widgets.text_field(s.address).map(|f| f.rect).unwrap_or_default();
    if rmb && ui::inside(mouse, search_rect) {
        if let Some(f) = s.widgets.text_field_mut(s.search) {
            f.set_value("");
        }
        s.widgets.set_focus(host, Some(s.search));
        s.refresh_next = true;
        s.move_to_top = true;
        return mod_api::Flow::Cancel;
    }
    if ui::inside(mouse, search_rect) || ui::inside(mouse, address_rect) {
        let _ = s.widgets.mouse_pressed(host, mouse, event.button, event.modifiers);
        return mod_api::Flow::Cancel;
    }
    s.widgets.set_focus(host, None);
    if s.target == 0.0 && lmb && mouse[1] > l.beside_y && mouse[1] <= l.beside_y + 15.0 && s.admin && mouse[0] > l.lock_x && mouse[0] <= l.lock_x + 15.0 {
        s.locked = !s.locked;
        net::queue(Outgoing::Lock(s.pos, s.locked));
        ui_sound(host, "minecraft:ui.button.click", 1.0, 1.0);
        return mod_api::Flow::Cancel;
    }
    if lmb && Screen::confirm_hovered(&l, mouse) {
        s.send(host);
        ui_sound(host, "minecraft:ui.button.click", 1.0, 1.0);
        return mod_api::Flow::Cancel;
    }
    let local_y = (mouse[1] - l.items_y).floor() as i32;
    if s.settled()
        && lmb
        && !s.categories.is_empty()
        && mouse[0] >= l.items_x
        && mouse[0] < l.items_x + 180.0
        && mouse[1] >= l.y + 16.0
        && mouse[1] <= l.y + l.h - 80.0
    {
        for i in 0..s.displayed.len().min(s.categories.len()) {
            let e = s.categories[i].clone();
            if ((local_y - e.y) as f32 / 20.0 + s.target).floor() as i32 == 0 && !s.displayed[i].is_empty() {
                let count = ticker_data(host, s.pos).map_or(0, |t| t.categories.len()) as i32;
                if e.target >= -1 && e.target < count {
                    if e.hidden {
                        s.hidden.remove(&e.target);
                        ui_sound(host, "minecraft:entity.item_frame.rotate_item", 1.0, 0.675);
                    } else {
                        s.hidden.insert(e.target);
                        ui_sound(host, "minecraft:entity.item_frame.rotate_item", 1.0, 1.5);
                    }
                    s.refresh_next = true;
                    s.move_to_top = false;
                    return mod_api::Flow::Cancel;
                }
            }
        }
    }
    if let Some(hv) = s.hovered(&l, mouse)
        && (lmb || rmb)
        && let Some(entry) = s.entry(hv)
    {
        let order_clicked = hv.0 == -1;
        let max = host.max_stack_size(entry.stack.item()).unwrap_or(64) as i32;
        let transfer = if shift { max } else if ctrl { 10 } else { 1 };
        if Some(hv.0) == s.offers_index().map(|i| i as i32) {
            if lmb {
                s.take_offer(host, hv.1, shift);
            }
            return mod_api::Flow::Cancel;
        }
        if hv.0 == -2 {
            if rmb && entry.count == 0 {
                s.recipes.remove(hv.1);
            } else {
                s.request_craftable(host, hv.1, if rmb { -transfer } else { transfer });
            }
            return mod_api::Flow::Cancel;
        }
        let existing = match s.order_for(&entry.stack) {
            Some(i) => i,
            None => {
                if rmb {
                    return mod_api::Flow::Cancel;
                }
                let Some(i) = add_order(host, s, &entry.stack) else { return mod_api::Flow::Cancel };
                i
            }
        };
        let current = s.orders[existing].count;
        if !rmb && !order_clicked {
            s.orders[existing].count = current + transfer.min(entry.count - current);
            return mod_api::Flow::Cancel;
        }
        s.orders[existing].count = current - transfer;
        if s.orders[existing].count <= 0 {
            s.orders.remove(existing);
            ui_sound(host, "minecraft:block.wool.step", 0.75, 1.8);
            ui_sound(host, "minecraft:block.bamboo_wood.step", 0.75, 1.8);
        }
        return mod_api::Flow::Cancel;
    }
    mod_api::Flow::Cancel
}

pub fn scrolled(host: &dyn ClientHost, event: &mut mod_api::ScreenMouseScrolledPreEvent<'_>) -> mod_api::Flow {
    let mut guard = SCREEN.lock().unwrap();
    let Some(s) = guard.as_mut() else { return mod_api::Flow::Continue };
    let mouse = event.screen.mouse;
    let l = layout(*SIZE.lock().unwrap());
    let shift = event.modifiers & 1 != 0;
    let ctrl = event.modifiers & 2 != 0;
    let dy = event.scroll[1];
    if dy == 0.0 {
        return mod_api::Flow::Cancel;
    }
    let hovered = s.hovered(&l, mouse);
    let max_scroll = s.max_scroll();
    if let Some(hv) = hovered
        && (hv.0 < 0 || shift || max_scroll == 0)
        && let Some(entry) = s.entry(hv)
    {
        let remove = dy < 0.0;
        let transfer = (dy.abs().ceil() as i32) * if ctrl { 10 } else { 1 };
        if hv.0 == -2 {
            s.request_craftable(host, hv.1, if remove { -transfer } else { transfer });
            return mod_api::Flow::Cancel;
        }
        if Some(hv.0) == s.offers_index().map(|i| i as i32) {
            return mod_api::Flow::Cancel;
        }
        let existing = if hv.0 == -1 { Some(hv.1) } else { s.order_for(&entry.stack) };
        let i = match existing {
            Some(i) => i,
            None => {
                if remove {
                    return mod_api::Flow::Cancel;
                }
                let Some(i) = add_order(host, s, &entry.stack) else { return mod_api::Flow::Cancel };
                i
            }
        };
        if remove {
            take_from(host, s, i, transfer);
        } else {
            let current = s.orders[i].count;
            let have = count_of(&s.summary, &entry.stack);
            s.orders[i].count = current + transfer.min(have - current);
            if s.orders[i].count != current && current != 0 {
                ui_sound(host, crate::fx::sounds::SCROLL_VALUE.events[0].0, 0.25, 1.2);
            }
        }
        return mod_api::Flow::Cancel;
    }
    let direction = (dy.abs().ceil()) * -dy.signum();
    s.target = (s.target + direction as f32).round().clamp(0.0, max_scroll as f32);
    mod_api::Flow::Cancel
}

pub fn key_pressed(host: &dyn ClientHost, event: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> mod_api::Flow {
    let mut guard = SCREEN.lock().unwrap();
    let Some(s) = guard.as_mut() else { return mod_api::Flow::Continue };
    let focused = s.widgets.focused();
    let shift = event.modifiers & 1 != 0;
    s.ignore_text = false;
    if focused.is_none() && event.key == "key.keyboard.t" {
        s.ignore_text = true;
        s.widgets.set_focus(host, Some(s.search));
        return mod_api::Flow::Cancel;
    }
    if event.key == "key.keyboard.enter" && focused == Some(s.search) {
        s.widgets.set_focus(host, None);
        return mod_api::Flow::Cancel;
    }
    if event.key == "key.keyboard.enter" && shift {
        s.send(host);
        return mod_api::Flow::Cancel;
    }
    if event.key == "key.keyboard.escape" {
        return mod_api::Flow::Continue;
    }
    let handled = s.widgets.key_pressed(host, event.key, event.modifiers).handled();
    if handled || focused.is_some() { mod_api::Flow::Cancel } else { mod_api::Flow::Continue }
}

pub fn char_typed(host: &dyn ClientHost, event: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> mod_api::Flow {
    let mut guard = SCREEN.lock().unwrap();
    let Some(s) = guard.as_mut() else { return mod_api::Flow::Continue };
    if std::mem::take(&mut s.ignore_text) {
        return mod_api::Flow::Cancel;
    }
    if s.widgets.char_typed(host, event.c).handled() { mod_api::Flow::Cancel } else { mod_api::Flow::Continue }
}
