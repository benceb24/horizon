//! The filter items' screens (`FilterScreen`, `AttributeFilterScreen`): using a list filter or
//! an attribute filter in the main hand (not sneaking) opens its screen.
//!
//! Create's screens are ghost-item container menus. The port draws them as the mod's own screen
//! with Create's textures and layout: the filter's slots, its buttons, and the player's items
//! below (packed in inventory order, as the client reads them). Clicking one of your items
//! picks it up as a ghost copy (shift-click puts it in the first free slot, as
//! `quickMoveStack`); clicking a filter slot then sets it, and clicking it with nothing picked
//! clears it (`GhostItemMenu.clicked`). Each change goes to the server, which writes the held
//! filter's components (`saveData`) at once.
//!
//! The attribute filter's reference slot lists the attributes the port reads that the item has
//! (`getAllAttributes`); the scroll wheel or a click on the selector picks one, and the two
//! add buttons add it as it is or inverted. Tags (`in_tag`) aren't offered: the API can't list an
//! item's tags.

use std::sync::{Mutex, OnceLock};

use mod_api::{
    ClientHost, Compound, Flow, Hand, Host, HostSide, InteractionResult, ItemStack, LivingRef,
    PayloadCodec, PayloadId, PlayerRef, Registrar, ServerHost, Tag, Text, ToServer, VarInt,
};

/// An edit of the held filter, sent to the server.
#[derive(Debug, Clone, PayloadCodec)]
pub struct Edit {
    /// 0 set slot `a` to the player's item `b` (index among their non-empty main stacks),
    /// 1 clear slot `a`, 2 option `a`, 3 clear all, 4 add attribute `text` (`type|value`),
    /// inverted when `a` is 1.
    pub op: VarInt,
    pub a: VarInt,
    pub b: VarInt,
    pub text: String,
}

static SEND: OnceLock<ToServer<Edit>> = OnceLock::new();

pub fn register(registrar: &mut dyn Registrar) {
    let mut payloads = registrar.payload_handlers();
    let mut view = payloads.registrar("1");
    let token = view.play_to_server_typed::<Edit>(
        PayloadId("create:filter_edit".into()),
        |edit, cx| {
            let player = cx.player().map_err(|e| format!("{e:?}"))?;
            let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
            apply(host, player, &edit);
            Ok(())
        },
    );
    let _ = SEND.set(token);
}

const LIST: &str = "create:filter";
const ATTRIBUTE: &str = "create:attribute_filter";
const ITEMS: &str = "create:filter_items";
const RESPECT: &str = "create:filter_items_respect_nbt";
const BLACKLIST: &str = "create:filter_items_blacklist";
const MODE: &str = "create:attribute_filter_whitelist_mode";
const MATCHED: &str = "create:attribute_filter_matched_attributes";

fn components(c: &Compound) -> Compound {
    match c.get(&"components".into()) {
        Some(Tag::Compound(c)) => c.clone(),
        _ => Compound::new(),
    }
}

fn list(c: &Compound, key: &str) -> Vec<Tag> {
    match c.get(&key.into()) {
        Some(Tag::List(l)) => l.clone(),
        _ => Vec::new(),
    }
}

fn truthy(t: Option<&Tag>) -> bool {
    matches!(t, Some(Tag::Byte(b)) if *b != 0)
}

/// The ghost slots of a list filter's `filter_items` (18).
fn slots(comps: &Compound, host: &dyn Host) -> Vec<Option<ItemStack>> {
    let mut out = vec![None; 18];
    for e in list(comps, ITEMS) {
        let Tag::Compound(e) = e else { continue };
        let slot = crate::kinetics::world::get_i32(&e, "slot");
        if let (Some(cell), Some(Tag::Compound(item))) =
            (out.get_mut(slot.max(0) as usize), e.get(&"item".into()))
        {
            *cell = ItemStack::from_nbt(host, item);
        }
    }
    out
}

fn saved(host: &dyn Host, stack: &ItemStack) -> Compound {
    stack.to_nbt(host).unwrap_or_default()
}

/// The server's side: the edit written into the main hand's filter.
fn apply(host: &mut dyn ServerHost, player: PlayerRef, edit: &Edit) {
    let living = LivingRef::new(player.entity());
    let Some(held) = living.hand_item(&*host, Hand::Main) else {
        return;
    };
    let id = held.item().id(&*host);
    if id != LIST && id != ATTRIBUTE {
        return;
    }
    let mut nbt = saved(&*host, &held);
    let mut comps = components(&nbt);
    match edit.op.0 {
        0 | 1 if id == LIST => {
            let mut ghost = slots(&comps, &*host);
            let Some(cell) = ghost.get_mut(edit.a.0.max(0) as usize) else {
                return;
            };
            *cell = if edit.op.0 == 0 {
                let Some(mut s) = player
                    .inventory(&*host)
                    .and_then(|inv| inv.get(edit.b.0.max(0) as usize).cloned())
                else {
                    return;
                };
                let _ = s.set_count(1);
                Some(s)
            } else {
                None
            };
            let entries: Vec<Tag> = ghost
                .iter()
                .enumerate()
                .filter_map(|(i, s)| {
                    let s = s.as_ref()?;
                    let mut e = Compound::new();
                    e.insert("slot".into(), Tag::Int(i as i32));
                    e.insert("item".into(), Tag::Compound(saved(&*host, s)));
                    Some(Tag::Compound(e))
                })
                .collect();
            if entries.is_empty() {
                comps.remove(&ITEMS.into());
            } else {
                comps.insert(ITEMS.into(), Tag::List(entries));
            }
        }
        0 if id == ATTRIBUTE => {}
        2 => match (id.as_str(), edit.a.0) {
            (LIST, 0) => {
                comps.insert(BLACKLIST.into(), Tag::Byte(1));
            }
            (LIST, 1) => {
                comps.insert(BLACKLIST.into(), Tag::Byte(0));
            }
            (LIST, 2) => {
                comps.insert(RESPECT.into(), Tag::Byte(1));
            }
            (LIST, 3) => {
                comps.insert(RESPECT.into(), Tag::Byte(0));
            }
            (ATTRIBUTE, n @ 4..=6) => {
                let mode = ["whitelist_disj", "whitelist_conj", "blacklist"][(n - 4) as usize];
                comps.insert(MODE.into(), Tag::String(mode.into()));
            }
            _ => return,
        },
        3 => {
            comps.remove(&ITEMS.into());
            comps.remove(&MATCHED.into());
        }
        4 if id == ATTRIBUTE => {
            let (kind, value) = edit.text.split_once('|').unwrap_or((edit.text.as_str(), ""));
            let mut attribute = Compound::new();
            attribute.insert("type".into(), Tag::String(kind.into()));
            if !value.is_empty() {
                attribute.insert("value".into(), Tag::String(value.into()));
            }
            let mut entry = Compound::new();
            entry.insert("attribute".into(), Tag::Compound(attribute));
            entry.insert("inverted".into(), Tag::Byte(i8::from(edit.a.0 == 1)));
            let mut all = list(&comps, MATCHED);
            if all.contains(&Tag::Compound(entry.clone())) {
                return;
            }
            all.push(Tag::Compound(entry));
            comps.insert(MATCHED.into(), Tag::List(all));
        }
        _ => return,
    }
    // `FilterMenu.saveData`: an empty allow-list ignoring data keeps no settings.
    if id == LIST
        && !truthy(comps.get(&RESPECT.into()))
        && !truthy(comps.get(&BLACKLIST.into()))
        && comps.get(&ITEMS.into()).is_none()
    {
        comps.remove(&RESPECT.into());
        comps.remove(&BLACKLIST.into());
    }
    nbt.insert("components".into(), Tag::Compound(comps));
    if let Some(stack) = ItemStack::from_nbt(&*host, &nbt) {
        let _ = living.set_hand_item(host, Hand::Main, Some(stack));
    }
}

// --- The client. ---

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    List,
    Attribute,
}

struct Ui {
    kind: Kind,
    /// The item picked up from the inventory (index among the non-empty stacks).
    picked: Option<usize>,
    /// The attribute filter's reference item and its attributes.
    reference: Option<ItemStack>,
    choice: usize,
}

static UI: Mutex<Option<Ui>> = Mutex::new(None);
static PENDING: Mutex<Vec<Edit>> = Mutex::new(Vec::new());
static OPEN: Mutex<Option<Kind>> = Mutex::new(None);
/// The GUI's size at the last frame, for clicks.
static SIZE: Mutex<[f32; 2]> = Mutex::new([0.0, 0.0]);

/// `FilterItem.use`: the main hand's filter opens its screen; both sides take the click.
pub fn right_click(host: HostSide, event: &mut mod_api::RightClickItemEvent<'_>) -> Flow {
    let click = event.click;
    let h: &dyn Host = match &host {
        HostSide::Server(h) => &**h,
        HostSide::Client(h) => &**h,
    };
    let id = click.stack.item().id(h);
    let kind = match id.as_str() {
        LIST => Kind::List,
        ATTRIBUTE => Kind::Attribute,
        _ => return Flow::Continue,
    };
    if click.hand != Hand::Main || crate::wrench::sneaking(h, click.player_entity_id) {
        return Flow::Continue;
    }
    if let HostSide::Client(_) = host {
        *OPEN.lock().unwrap() = Some(kind);
    }
    *event.cancellation_result = InteractionResult::Success;
    Flow::Cancel
}

/// The screen opened by a use, edits sent.
pub fn client_tick(host: &mut dyn ClientHost) {
    if let Some(kind) = OPEN.lock().unwrap().take()
        && host.mod_screen_open("create")
    {
        *UI.lock().unwrap() = Some(Ui {
            kind,
            picked: None,
            reference: None,
            choice: 0,
        });
    }
    let edits = std::mem::take(&mut *PENDING.lock().unwrap());
    if let Some(token) = SEND.get() {
        for e in &edits {
            let _ = token.send(host, e);
        }
    }
    let mut ui = UI.lock().unwrap();
    if ui.is_some() && host.mod_screen() != Some("create") {
        *ui = None;
    }
    // `containerTick`: the screen closes when the filter leaves the hand.
    if let Some(u) = ui.as_ref() {
        let want = if u.kind == Kind::List { LIST } else { ATTRIBUTE };
        if held(host).is_none_or(|s| s.item().id(host) != want) {
            *ui = None;
            drop(ui);
            host.mod_screen_close("create");
        }
    }
}

pub fn is_open() -> bool {
    UI.lock().unwrap().is_some()
}

fn held(host: &dyn ClientHost) -> Option<ItemStack> {
    let player = host.local_player()?;
    LivingRef::new(player.entity()).hand_item(host, Hand::Main)
}

fn inventory(host: &dyn ClientHost) -> Vec<ItemStack> {
    host.local_player()
        .and_then(|p| p.inventory(host))
        .unwrap_or_default()
}

fn tr(host: &dyn ClientHost, key: &str) -> String {
    host.text_string(&Text::translate(key, Vec::new()))
        .unwrap_or_else(|_| key.to_owned())
}

fn tr1(host: &dyn ClientHost, key: &str, arg: &str) -> String {
    host.text_string(&Text::translate(key, vec![Text::literal(arg)]))
        .unwrap_or_else(|_| key.to_owned())
}

/// Window layout (`AbstractFilterScreen.init`): background size, window offset, the player
/// inventory's slot origin, in window pixels.
struct Layout {
    left: f32,
    top: f32,
    bg: [f32; 4],
    inv: [f32; 2],
}

fn layout(kind: Kind, size: [f32; 2]) -> Layout {
    let (bg, offset, inv): ([f32; 4], [f32; 2], [f32; 2]) = match kind {
        Kind::List => ([0.0, 0.0, 214.0, 99.0], [-11.0, 5.0], [38.0, 121.0]),
        Kind::Attribute => ([0.0, 99.0, 241.0, 85.0], [-11.0, 7.0], [51.0, 107.0]),
    };
    let w = bg[2].max(176.0);
    let h = bg[3] + 4.0 + 108.0;
    Layout {
        left: ((size[0] - w) / 2.0).floor() + offset[0],
        top: ((size[1] - h) / 2.0).floor() + offset[1],
        bg,
        inv,
    }
}

fn ghost_pos(kind: Kind, slot: usize) -> [f32; 2] {
    match kind {
        Kind::List => [23.0 + (slot % 9) as f32 * 18.0, 25.0 + (slot / 9) as f32 * 18.0],
        Kind::Attribute => [16.0, 27.0],
    }
}

/// Where the player's `i`th stack sits: the first nine on the hotbar row, the rest above.
fn inv_pos(l: &Layout, i: usize) -> [f32; 2] {
    let (col, y) = if i < 9 {
        (i, 58.0)
    } else {
        ((i - 9) % 9, ((i - 9) / 9) as f32 * 18.0)
    };
    [l.left + l.inv[0] + col as f32 * 18.0, l.top + l.inv[1] + y]
}

fn inside(m: [f32; 2], at: [f32; 2], w: f32, h: f32) -> bool {
    m[0] >= at[0] && m[1] >= at[1] && m[0] < at[0] + w && m[1] < at[1] + h
}

/// The buttons: (x, y, icon u, icon v, option or action, tooltip key).
fn buttons(kind: Kind, l: &Layout) -> Vec<([f32; 2], [f32; 2], i32, &'static str)> {
    let at = |x: f32, y: f32| [l.left + x, l.top + y];
    let (w, h) = (l.bg[2], l.bg[3]);
    let mut b = match kind {
        Kind::List => vec![
            (at(18.0, 75.0), [128.0, 0.0], 0, "create.gui.filter.deny_list"),
            (at(36.0, 75.0), [144.0, 0.0], 1, "create.gui.filter.allow_list"),
            (at(60.0, 75.0), [208.0, 0.0], 2, "create.gui.filter.respect_data"),
            (at(78.0, 75.0), [224.0, 0.0], 3, "create.gui.filter.ignore_data"),
        ],
        Kind::Attribute => vec![
            (at(38.0, 61.0), [160.0, 0.0], 4, "create.gui.attribute_filter.allow_list_disjunctive"),
            (at(56.0, 61.0), [176.0, 0.0], 5, "create.gui.attribute_filter.allow_list_conjunctive"),
            (at(74.0, 61.0), [192.0, 0.0], 6, "create.gui.attribute_filter.deny_list"),
            (at(182.0, 26.0), [0.0, 0.0], 10, "create.gui.attribute_filter.add_attribute"),
            (at(200.0, 26.0), [112.0, 64.0], 11, "create.gui.attribute_filter.add_inverted_attribute"),
        ],
    };
    b.push((at(w - 62.0, h - 24.0), [16.0, 0.0], 20, "create.gui.filter.reset"));
    b.push((at(w - 33.0, h - 24.0), [0.0, 16.0], 21, "create.gui.filter.confirm"));
    b
}

/// Whether a mode button shows as the one chosen (`isButtonEnabled` false: green).
fn chosen(host: &dyn ClientHost, comps: &Compound, option: i32) -> bool {
    let _ = host;
    let blacklist = truthy(comps.get(&BLACKLIST.into()));
    let respect = truthy(comps.get(&RESPECT.into()));
    let mode = match comps.get(&MODE.into()) {
        Some(Tag::String(s)) => s.to_string_lossy(),
        _ => "whitelist_disj".into(),
    };
    match option {
        0 => blacklist,
        1 => !blacklist,
        2 => respect,
        3 => !respect,
        4 => mode == "whitelist_disj",
        5 => mode == "whitelist_conj",
        6 => mode == "blacklist",
        _ => false,
    }
}

/// The attributes of `stack` the port reads (`ItemAttributeType.getAllAttributes`): (type,
/// value) pairs.
fn attributes_of(host: &dyn ClientHost, stack: &ItemStack) -> Vec<(String, String)> {
    let nbt = saved(host, stack);
    let comps = components(&nbt);
    let id = stack.item().id(host);
    let has = |k: &str| comps.get(&k.into()).is_some();
    let damage = match comps.get(&"minecraft:damage".into()) {
        Some(Tag::Int(d)) => *d,
        _ => 0,
    };
    let max = match comps.get(&"minecraft:max_damage".into()) {
        Some(Tag::Int(m)) => *m,
        _ => 0,
    };
    let mut out = Vec::new();
    let mut flag = |on: bool, k: &str| {
        if on {
            out.push((format!("create:{k}"), String::new()));
        }
    };
    flag(host.block_key(&id).is_some(), "placeable");
    flag(has("minecraft:food"), "consumable");
    flag(host.max_stack_size(stack.item()) == Some(1), "not_stackable");
    flag(has("minecraft:enchantments"), "enchanted");
    flag(has("minecraft:custom_name"), "renamed");
    flag(damage > 0, "damaged");
    flag(damage > 0 && max > 0 && damage as f32 / max as f32 > 0.75, "badly_damaged");
    if let Some(ns) = id.split(':').next() {
        out.push(("create:added_by".into(), ns.to_owned()));
    }
    out
}

fn format_attribute(host: &dyn ClientHost, kind: &str, value: &str, inverted: bool) -> String {
    let short = kind.trim_start_matches("create:");
    let key = format!(
        "create.item_attributes.{short}{}",
        if inverted { ".inverted" } else { "" }
    );
    if value.is_empty() {
        tr(host, &key)
    } else {
        tr1(host, &key, value)
    }
}

fn sheet(draw: &mut dyn mod_api::DrawContext, sheet: &str, src: [f32; 4], at: [f32; 2]) {
    draw.sprite(sheet, src, [at[0], at[1], src[2], src[3]], None);
}

/// The screen, drawn over the world.
pub fn render(host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
    let mut guard = UI.lock().unwrap();
    let Some(ui) = guard.as_mut() else { return };
    if host.mod_screen() != Some("create") {
        return;
    }
    let Some(filter) = held(host) else { return };
    let comps = components(&saved(host, &filter));
    let draw = &mut *event.draw;
    let mouse = event.screen.mouse;
    let [sw, sh] = draw.size();
    *SIZE.lock().unwrap() = [sw, sh];
    draw.fill_gradient([0.0, 0.0, sw, sh], 0xC010_1010, 0xD010_1010);
    let l = layout(ui.kind, [sw, sh]);
    // `renderBg`: the player inventory, centred, under the filter's own panel.
    // `getLeftOfCentered`: centred on the screen, not on the shifted window.
    let inv_x = ((sw - 176.0) / 2.0).floor();
    let inv_y = l.top + l.bg[3] + 4.0;
    sheet(draw, "create:gui/player_inventory", [0.0, 0.0, 176.0, 108.0], [inv_x, inv_y]);
    sheet(draw, "create:gui/filters", l.bg, [l.left, l.top]);
    let title = filter_title(host, &filter);
    let tw = draw.text_width(&title);
    let title_color = if ui.kind == Kind::List { 0xFF30_3030 } else { 0xFF59_2424 };
    draw.text(&title, [l.left + ((l.bg[2] - 8.0) / 2.0).floor() - (tw / 2.0).floor(), l.top + 4.0], title_color, false);
    // The filter itself, large, beside the panel.
    draw.push_translation();
    draw.item_stack(&filter, [l.left + l.bg[2] + 8.0, l.top + l.bg[3] - 52.0], 64.0);
    draw.pop_translation();

    let mut tooltip: Option<String> = None;
    // Ghost slots.
    let ghost: Vec<Option<ItemStack>> = match ui.kind {
        Kind::List => slots(&comps, host),
        Kind::Attribute => vec![ui.reference.clone()],
    };
    for (i, s) in ghost.iter().enumerate() {
        let at = ghost_pos(ui.kind, i);
        let at = [l.left + at[0], l.top + at[1]];
        if let Some(s) = s {
            draw.item_stack(s, at, 16.0);
        }
        if inside(mouse, at, 16.0, 16.0) {
            draw.fill([at[0], at[1], 16.0, 16.0], 0x80FF_FFFF);
            if let Some(s) = s {
                tooltip = Some(filter_title(host, s));
            }
        }
    }
    // The player's items.
    let items = inventory(host);
    for (i, s) in items.iter().enumerate().take(36) {
        let at = inv_pos(&l, i);
        draw.item_stack(s, at, 16.0);
        if ui.picked == Some(i) {
            draw.fill([at[0], at[1], 16.0, 16.0], 0x6040_A0FF);
        }
        if inside(mouse, at, 16.0, 16.0) {
            draw.fill([at[0], at[1], 16.0, 16.0], 0x80FF_FFFF);
            tooltip = Some(filter_title(host, s));
        }
    }
    // Buttons.
    for (at, icon, option, key) in buttons(ui.kind, &l) {
        let hover = inside(mouse, at, 18.0, 18.0);
        let disabled = ui.kind == Kind::Attribute && option >= 10 && ui.reference.is_none();
        let bg = if disabled {
            [90.0, 0.0]
        } else if hover {
            [18.0, 0.0]
        } else if chosen(host, &comps, option) {
            [72.0, 0.0]
        } else {
            [0.0, 0.0]
        };
        sheet(draw, "create:gui/widgets", [bg[0], bg[1], 18.0, 18.0], at);
        sheet(draw, "create:gui/icons", [icon[0], icon[1], 16.0, 16.0], [at[0] + 1.0, at[1] + 1.0]);
        if hover {
            tooltip = Some(tr(host, key));
        }
    }
    if ui.kind == Kind::Attribute {
        // The selector (`SelectionScrollInput` at 39, 26) and the chosen attributes.
        let label = match ui.reference.as_ref() {
            None => tr(host, "create.gui.attribute_filter.add_reference_item"),
            Some(r) => {
                let all = attributes_of(host, r);
                ui.choice = ui.choice.min(all.len().saturating_sub(1));
                all.get(ui.choice)
                    .map(|(k, v)| format_attribute(host, k, v, false))
                    .unwrap_or_default()
            }
        };
        draw.text(&label, [l.left + 43.0, l.top + 31.0], 0xFFF3_EBDE, true);
        let matched = list(&comps, MATCHED);
        let header = if matched.is_empty() {
            tr(host, "create.gui.attribute_filter.no_selected_attributes")
        } else {
            tr(host, "create.gui.attribute_filter.selected_attributes")
        };
        let mut lines = vec![header];
        for e in matched {
            let Tag::Compound(e) = e else { continue };
            let Some(Tag::Compound(a)) = e.get(&"attribute".into()) else { continue };
            let s = |k: &str| match a.get(&k.into()) {
                Some(Tag::String(s)) => s.to_string_lossy(),
                _ => String::new(),
            };
            lines.push(format!(
                "- {}",
                format_attribute(host, &s("type"), &s("value"), truthy(e.get(&"inverted".into())))
            ));
        }
        let mut y = l.top + 8.0;
        for (i, line) in lines.iter().enumerate() {
            let color = if i == 0 { 0xFFFF_FF55 } else { 0xFFAA_AAAA };
            draw.text(line, [l.left + l.bg[2] + 8.0, y], color, true);
            y += 10.0;
        }
    }
    if let Some(picked) = ui.picked.and_then(|i| items.get(i)) {
        draw.item_stack(picked, [mouse[0] - 8.0, mouse[1] - 8.0], 16.0);
    } else if let Some(t) = tooltip {
        let _ = draw.gui_tooltip(&[Text::literal(t)], mouse);
    }
}

fn filter_title(host: &dyn ClientHost, stack: &ItemStack) -> String {
    let id = stack.item().id(host);
    let (ns, path) = id.split_once(':').unwrap_or(("minecraft", &id));
    let key = if host.block_key(&id).is_some() { "block" } else { "item" };
    tr(host, &format!("{key}.{ns}.{path}"))
}

fn push(op: i32, a: i32, b: i32, text: String) {
    PENDING.lock().unwrap().push(Edit {
        op: VarInt(op),
        a: VarInt(a),
        b: VarInt(b),
        text,
    });
}

/// A click on the screen; true when the screen took it.
pub fn clicked(host: &dyn ClientHost, button: i32, mouse: [f32; 2], shift: bool) -> bool {
    let size = *SIZE.lock().unwrap();
    let mut guard = UI.lock().unwrap();
    let Some(ui) = guard.as_mut() else { return false };
    let l = layout(ui.kind, size);
    let items = inventory(host);
    // An item of the player's.
    for i in 0..items.len().min(36) {
        if inside(mouse, inv_pos(&l, i), 16.0, 16.0) {
            match ui.kind {
                Kind::List if shift => {
                    let comps = held(host).map(|f| components(&saved(host, &f))).unwrap_or_default();
                    let ghost = slots(&comps, host);
                    let key = |s: &ItemStack| {
                        let mut c = saved(host, s);
                        c.remove(&"count".into());
                        c
                    };
                    // `allowRepeats` false: nothing when it is there already.
                    if !ghost.iter().flatten().any(|g| key(g) == key(&items[i]))
                        && let Some(free) = ghost.iter().position(Option::is_none)
                    {
                        push(0, free as i32, i as i32, String::new());
                    }
                }
                Kind::Attribute if shift => {
                    ui.reference = Some(items[i].clone());
                    ui.choice = 0;
                }
                _ => ui.picked = if ui.picked == Some(i) { None } else { Some(i) },
            }
            return true;
        }
    }
    // A ghost slot.
    let count = if ui.kind == Kind::List { 18 } else { 1 };
    for slot in 0..count {
        let at = ghost_pos(ui.kind, slot);
        if inside(mouse, [l.left + at[0], l.top + at[1]], 16.0, 16.0) {
            match ui.kind {
                Kind::List => match ui.picked.take() {
                    Some(i) if button == 0 || button == 1 => push(0, slot as i32, i as i32, String::new()),
                    _ => push(1, slot as i32, 0, String::new()),
                },
                Kind::Attribute => {
                    ui.reference = ui.picked.take().and_then(|i| items.get(i).cloned());
                    ui.choice = 0;
                }
            }
            return true;
        }
    }
    for (at, _, option, _) in buttons(ui.kind, &l) {
        if !inside(mouse, at, 18.0, 18.0) {
            continue;
        }
        match option {
            0..=6 => push(2, option, 0, String::new()),
            10 | 11 => {
                if let Some(r) = ui.reference.as_ref()
                    && let Some((k, v)) = attributes_of(host, r).get(ui.choice)
                {
                    push(4, option - 10, 0, format!("{k}|{v}"));
                }
            }
            20 => {
                push(3, 0, 0, String::new());
                ui.reference = None;
            }
            21 => {
                *guard = None;
                CLOSE.lock().unwrap().replace(());
            }
            _ => {}
        }
        return true;
    }
    // The attribute selector: a click steps it on.
    if ui.kind == Kind::Attribute && inside(mouse, [l.left + 39.0, l.top + 26.0], 137.0, 18.0) {
        step(host, ui, if button == 1 { -1 } else { 1 });
        return true;
    }
    ui.picked = None;
    true
}

static CLOSE: Mutex<Option<()>> = Mutex::new(None);

/// The confirm button closes the screen on the next tick (closing needs the mutable host).
pub fn take_close() -> bool {
    CLOSE.lock().unwrap().take().is_some()
}

fn step(host: &dyn ClientHost, ui: &mut Ui, by: i32) {
    let n = ui
        .reference
        .as_ref()
        .map(|r| attributes_of(host, r).len())
        .unwrap_or(0) as i32;
    if n > 0 {
        ui.choice = (ui.choice as i32 + by).rem_euclid(n) as usize;
    }
}

/// The wheel over the selector steps through the attributes.
pub fn scrolled(host: &dyn ClientHost, mouse: [f32; 2], delta: f32) -> bool {
    let size = *SIZE.lock().unwrap();
    let mut guard = UI.lock().unwrap();
    let Some(ui) = guard.as_mut() else { return false };
    if ui.kind != Kind::Attribute {
        return false;
    }
    let l = layout(ui.kind, size);
    if !inside(mouse, [l.left + 39.0, l.top + 26.0], 137.0, 18.0) {
        return false;
    }
    step(host, ui, if delta > 0.0 { -1 } else { 1 });
    true
}
