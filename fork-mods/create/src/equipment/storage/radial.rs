//! The client side of toolboxes: the toolbelt key and its radial menu (`ToolboxHandlerClient`,
//! `RadialToolboxMenu`), the hotbar overlay of equipped slots, and what `ToolboxScreen` adds to
//! the menu the game draws (background, title, compartment totals, dispose and confirm buttons).

use std::sync::Mutex;

use mod_api::{ClientHost, Flow, ItemStack, LevelRef, Text};

use super::handler::{self, RANGE};
use super::inventory::{COMPARTMENTS, STACKS_PER_COMPARTMENT};
use super::toolbox::{self, ClientBox};
use crate::ui::{self, IconButton, icons, textures};

pub const KEY: &str = "toolbelt";
const DEPOSIT: i32 = -7;
const UNEQUIP: i32 = -5;
/// `AbstractSimiScreen.BACKGROUND_COLOR`.
const BACKGROUND: u32 = 0x5010_1010;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    SelectBox,
    SelectItem,
    SelectItemUnequip,
    Detach,
}

struct Radial {
    state: State,
    ticks_open: u32,
    hovered: i32,
    scroll_mode: bool,
    scroll_slot: i32,
    /// The boxes in reach, nearest eight, ordered by UUID.
    boxes: Vec<[i32; 3]>,
    selected: Option<[i32; 3]>,
    /// The key that opened it: releasing it closes the menu (`keyReleased`).
    key: Option<String>,
    /// The screen's size at the last frame.
    size: [f32; 2],
}

static RADIAL: Mutex<Option<Radial>> = Mutex::new(None);
static COOLDOWN: Mutex<i32> = Mutex::new(0);
/// Set by a click that closes the menu; `client_tick` runs `removed` and closes the screen.
static CLOSE: Mutex<bool> = Mutex::new(false);

/// What screen clicks ask for; `client_tick` sends them (screen hooks have no mutable host).
enum Out {
    Equip(Option<[i32; 3]>, i32, i32),
    Dispose([i32; 3]),
    CloseContainer,
}

static OUT: Mutex<Vec<Out>> = Mutex::new(Vec::new());

pub fn register(registrar: &mut dyn mod_api::Registrar) {
    registrar.register_key_mapping(
        mod_api::KeyRegistration::new(KEY, "key.keyboard.left.alt")
            .label("create.keyinfo.toolbelt")
            .category("Create")
            .context(mod_api::KeyConflictContext::InGame),
    );
}

fn local(host: &dyn ClientHost) -> Option<(mod_api::PlayerRef, LevelRef, [f64; 3])> {
    let player = host.local_player()?;
    let level = player.level(host)?;
    let at = player.entity().position(host)?;
    Some((player, level, at))
}

/// Java's `UUID.compareTo`: most significant long, then least, both signed.
fn uuid_key(uuid: &[i32]) -> (i64, i64) {
    let long = |a: i32, b: i32| ((a as i64) << 32) | (b as u32 as i64);
    (long(uuid[0], uuid[1]), long(uuid[2], uuid[3]))
}

/// `ToolboxHandler.getNearest(level, player, 8)` on the client, then ordered by UUID: the
/// client has no list of loaded boxes, so it looks at the blocks in reach.
fn nearest(host: &dyn ClientHost, level: LevelRef, at: [f64; 3]) -> Vec<[i32; 3]> {
    let r = RANGE as i32;
    let base = [at[0].floor() as i32, at[1].floor() as i32, at[2].floor() as i32];
    let mut found: Vec<(f64, [i32; 3], Vec<i32>)> = Vec::new();
    for dx in -r..=r {
        for dz in -r..=r {
            for dy in -r..=r {
                let pos = [base[0] + dx, base[1] + dy, base[2] + dz];
                let d = handler::distance_sq(at, pos);
                if d >= RANGE * RANGE {
                    continue;
                }
                let Some(block) = level.block(host, pos) else { continue };
                if !toolbox::is_toolbox(&block.id(host)) {
                    continue;
                }
                if let Some(b) = toolbox::client_box(host, level, pos) {
                    found.push((d, pos, b.uuid));
                }
            }
        }
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.truncate(8);
    found.sort_by_key(|e| uuid_key(&e.2));
    found.into_iter().map(|e| e.1).collect()
}

fn entry_for(host: &dyn ClientHost, player: mod_api::PlayerRef) -> Option<(usize, [i32; 3], usize)> {
    let selected = player.selected_slot(host)?;
    handler::CLIENT.lock().unwrap().iter().copied().find(|e| e.0 == selected)
}

/// `ToolboxHandlerClient.onKeyInput`.
fn key_pressed(host: &mut dyn ClientHost) {
    let Some((player, level, at)) = local(&*host) else { return };
    if player.is_spectator(&*host) == Some(true) {
        return;
    }
    let boxes = nearest(&*host, level, at);
    let key = host.mod_key("create", KEY).map(|k| k.0);
    let open = |state: State, selected: Option<[i32; 3]>, scroll: i32, boxes: Vec<[i32; 3]>| Radial {
        state,
        ticks_open: 0,
        hovered: -1,
        scroll_mode: false,
        scroll_slot: scroll,
        boxes,
        selected,
        key: key.clone(),
        size: [0.0, 0.0],
    };
    let radial = if let Some((_, pos, slot)) = entry_for(&*host, player) {
        let reach = handler::distance_sq(at, pos) < RANGE * RANGE;
        if reach && toolbox::client_box(&*host, level, pos).is_some() {
            open(State::SelectItemUnequip, Some(pos), slot as i32, boxes)
        } else {
            open(State::Detach, None, 0, Vec::new())
        }
    } else if boxes.len() == 1 {
        let b = boxes[0];
        open(State::SelectItem, Some(b), 0, boxes)
    } else if !boxes.is_empty() {
        open(State::SelectBox, None, 0, boxes)
    } else {
        return;
    };
    if host.mod_screen_open("create") {
        *RADIAL.lock().unwrap() = Some(radial);
    }
}

pub fn is_open() -> bool {
    RADIAL.lock().unwrap().is_some()
}

/// The toolbelt key, the menu's life and what clicks asked for.
pub fn client_tick(host: &mut dyn ClientHost) {
    {
        let mut cd = COOLDOWN.lock().unwrap();
        if *cd > 0 && !host.is_down("create", KEY) {
            *cd -= 1;
        }
    }
    let open = RADIAL.lock().unwrap().is_some();
    if open {
        let gone = host.mod_screen() != Some("create");
        let mut close = std::mem::take(&mut *CLOSE.lock().unwrap());
        {
            let mut guard = RADIAL.lock().unwrap();
            let r = guard.as_mut().unwrap();
            r.ticks_open += 1;
            if let Some(k) = &r.key
                && !host.is_key_down(k)
            {
                close = true;
            }
        }
        if close || gone {
            let r = RADIAL.lock().unwrap().take().unwrap();
            removed(&*host, &r);
            if !gone {
                host.mod_screen_close("create");
            }
        }
    } else {
        // Clicks are taken even while cooling down, as `onKeyInput` sees each press.
        let pressed = host.consume_click("create", KEY);
        if pressed && *COOLDOWN.lock().unwrap() <= 0 && host.mod_screen().is_none() {
            key_pressed(host);
        }
    }
    let out = std::mem::take(&mut *OUT.lock().unwrap());
    for o in out {
        match o {
            Out::Equip(pos, slot, hotbar) => handler::send_equip(host, pos, slot, hotbar),
            Out::Dispose(pos) => handler::send_dispose(host, pos),
            Out::CloseContainer => {
                let _ = host.close_screen();
            }
        }
    }
}

fn selected_hotbar(host: &dyn ClientHost) -> i32 {
    host.local_player().and_then(|p| p.selected_slot(host)).unwrap_or(0) as i32
}

fn client_box(host: &dyn ClientHost, pos: Option<[i32; 3]>) -> Option<ClientBox> {
    let (_, level, _) = local(host)?;
    toolbox::client_box(host, level, pos?)
}

/// Whether compartment `slot` of a box can be equipped: it has a filter and its first stack.
fn usable(b: &ClientBox, slot: usize) -> bool {
    b.filters.get(slot).is_some_and(|f| f.is_some()) && b.items.get(slot * STACKS_PER_COMPARTMENT).is_some_and(|s| s.is_some())
}

/// `RadialToolboxMenu.removed`.
fn removed(host: &dyn ClientHost, r: &Radial) {
    let selected = if r.scroll_mode { r.scroll_slot } else { r.hovered };
    let hotbar = selected_hotbar(host);
    let mut out = OUT.lock().unwrap();
    if selected == DEPOSIT {
        match r.state {
            State::Detach => {}
            State::SelectBox => out.extend(r.boxes.iter().map(|p| Out::Dispose(*p))),
            _ => {
                if let Some(p) = r.selected {
                    out.push(Out::Dispose(p));
                }
            }
        }
        return;
    }
    match r.state {
        State::SelectBox => {}
        State::Detach => {
            if selected == UNEQUIP {
                out.push(Out::Equip(None, selected, hotbar));
            }
        }
        _ => {
            if selected == UNEQUIP {
                out.push(Out::Equip(r.selected, selected, hotbar));
            }
            if selected >= 0
                && let Some(b) = client_box(host, r.selected)
                && usable(&b, selected as usize)
            {
                out.push(Out::Equip(r.selected, selected, hotbar));
            }
        }
    }
}

/// A text component kept as NBT (a custom name): a plain string, its JSON, or `{text: ...}`.
pub fn plain_name(tag: &mod_api::Tag) -> Option<String> {
    match tag {
        mod_api::Tag::String(s) => {
            let raw = s.to_string_lossy();
            if raw.starts_with('{') || raw.starts_with('"') {
                let v: mod_api::serde_json::Value = mod_api::serde_json::from_str(&raw).ok()?;
                v.as_str().map(str::to_owned).or_else(|| v.get("text").and_then(|t| t.as_str()).map(str::to_owned))
            } else {
                Some(raw)
            }
        }
        mod_api::Tag::Compound(c) => match c.get(&"text".into()) {
            Some(mod_api::Tag::String(t)) => Some(t.to_string_lossy()),
            _ => None,
        },
        _ => None,
    }
}

/// A stack's name as its tooltip's first line shows it (custom name, else the item's).
pub fn stack_name(host: &dyn ClientHost, stack: &ItemStack) -> String {
    if let Some(c) = stack.components()
        && let Some(name) = c.as_nbt().get(&"minecraft:custom_name".into()).and_then(plain_name)
    {
        return name;
    }
    let id = stack.item().id(host);
    let Some((ns, path)) = id.split_once(':') else { return id };
    for key in [format!("item.{ns}.{path}"), format!("block.{ns}.{path}")] {
        let t = ui::plain(host, &Text::translate(key.clone(), Vec::new()));
        if t != key {
            return t;
        }
    }
    id
}

fn box_name(host: &dyn ClientHost, b: &ClientBox) -> String {
    if let Some(n) = &b.name {
        return n.clone();
    }
    ui::plain(host, &Text::translate(format!("block.create.{}_toolbox", b.colour), Vec::new()))
}

fn toolbox_stack(host: &dyn ClientHost, colour: &str) -> Option<ItemStack> {
    let key = host.item_key(&mod_api::Identifier::parse(&format!("create:{colour}_toolbox")).ok()?)?;
    ItemStack::new(key, 1)
}

/// `renderWindow`'s hover: the slot under the mouse (-1 none, `DEPOSIT`, `UNEQUIP`), from the
/// mouse's offset from the centre, which it returns.
fn hover(r: &mut Radial, mouse: [f32; 2]) -> (f32, f32) {
    let cx = (r.size[0] / 2.0).floor();
    let cy = (r.size[1] / 2.0).floor();
    let hx = mouse[0].floor() - cx;
    let hy = mouse[1].floor() - cy;
    let distance = hx * hx + hy * hy;
    r.hovered = -1;
    if distance > 25.0 && distance < 10000.0 {
        let deg = hy.atan2(hx).to_degrees();
        r.hovered = ((deg + 360.0 + 180.0 - 22.5).floor() as i32).rem_euclid(360) / 45;
    }
    if r.scroll_mode && distance > 150.0 {
        r.scroll_mode = false;
    }
    if r.state == State::SelectItemUnequip && distance <= 150.0 {
        r.hovered = UNEQUIP;
    }
    if r.state == State::Detach {
        if hx > -20.0 && hx < 20.0 && hy > -80.0 && hy < -20.0 {
            r.hovered = UNEQUIP;
        }
    } else if hx > 60.0 && hx < 100.0 && hy > -20.0 && hy < 20.0 {
        r.hovered = DEPOSIT;
    }
    (hx, hy)
}

/// `RadialToolboxMenu.renderWindow` and `renderBackground`.
pub fn render(host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
    let mut guard = RADIAL.lock().unwrap();
    let Some(r) = guard.as_mut() else { return };
    if host.mod_screen() != Some("create") {
        return;
    }
    let draw = &mut *event.draw;
    let size = draw.size();
    r.size = size;
    let partial = event.screen.partial_tick;
    let bg_alpha = ((r.ticks_open as f32 + partial) / 20.0).min(1.0);
    let bg = ((((BACKGROUND >> 24) as f32) * bg_alpha) as u32) << 24 | (BACKGROUND & 0x00FF_FFFF);
    draw.fill_gradient([0.0, 0.0, size[0], size[1]], bg, bg);
    let fade = ((r.ticks_open as f32 + partial) / 10.0).clamp(1.0 / 512.0, 1.0);
    let mouse = event.screen.mouse;
    let cx = (size[0] / 2.0).floor();
    let cy = (size[1] / 2.0).floor();
    hover(r, mouse);
    let center_slot = r.state == State::SelectItemUnequip;
    let ease = 10.0 * (1.0 - fade) * (1.0 - fade);
    let mut tip: Option<String> = None;
    let gold = 0xFFAA00;
    let mut tip_rgb = 0xFFFFFF;
    let at = |x: f32, y: f32| [cx + x, cy + y];
    if r.state == State::Detach {
        tip = Some(ui::plain(host, &ui::lang("toolbox.outOfRange")));
        textures::TOOLBELT_INACTIVE_SLOT.draw(draw, at(-12.0, -12.0));
        if let Some(s) = toolbox_stack(host, "brown") {
            draw.item_stack(&s, at(-9.0, -9.0), 16.0);
        }
        let y = -40.0 + ease;
        textures::TOOLBELT_SLOT.draw(draw, at(-12.0, y - 12.0));
        icons::I_DISABLE.draw(draw, at(-9.5, y - 8.5));
        if !r.scroll_mode && r.hovered == UNEQUIP {
            textures::TOOLBELT_SLOT_HIGHLIGHT.draw(draw, at(-13.0, y - 13.0));
            tip = Some(ui::plain(host, &ui::lang("toolbox.detach")));
            tip_rgb = gold;
        }
    } else {
        let x = 80.0 - 5.0 * (1.0 - fade) * (1.0 - fade);
        textures::TOOLBELT_SLOT.draw(draw, at(x - 12.0, -12.0));
        icons::I_TOOLBOX.draw(draw, at(x - 9.5, -8.5));
        if !r.scroll_mode && r.hovered == DEPOSIT {
            textures::TOOLBELT_SLOT_HIGHLIGHT.draw(draw, at(x - 13.0, -13.0));
            let key = if r.state == State::SelectBox { "toolbox.depositAll" } else { "toolbox.depositBox" };
            tip = Some(ui::plain(host, &ui::lang(key)));
            tip_rgb = gold;
        }
        let current = if r.scroll_mode { r.scroll_slot } else { r.hovered };
        let selected = client_box(host, r.selected);
        let boxes: Vec<ClientBox> = if r.state == State::SelectBox {
            r.boxes.iter().filter_map(|p| client_box(host, Some(*p))).collect()
        } else {
            Vec::new()
        };
        for slot in 0..8i32 {
            let angle = ((slot * 45 - 45) as f32).to_radians();
            let radius = 40.0 - ease;
            let (sx, sy) = (radius * angle.sin(), -radius * angle.cos());
            let o = at(sx - 12.0, sy - 12.0);
            match r.state {
                State::SelectItem | State::SelectItemUnequip => {
                    let Some(b) = &selected else {
                        textures::TOOLBELT_EMPTY_SLOT.draw(draw, o);
                        continue;
                    };
                    if let Some(filter) = &b.filters[slot as usize] {
                        let empty = b.items[slot as usize * STACKS_PER_COMPARTMENT].is_none();
                        if empty { textures::TOOLBELT_INACTIVE_SLOT } else { textures::TOOLBELT_SLOT }.draw(draw, o);
                        draw.item_stack(&filter.stack, [o[0] + 3.0, o[1] + 3.0], 16.0);
                        if slot == current && !empty {
                            textures::TOOLBELT_SLOT_HIGHLIGHT.draw(draw, [o[0] - 1.0, o[1] - 1.0]);
                            tip = Some(stack_name(host, &filter.stack));
                            tip_rgb = 0xFFFFFF;
                        }
                    } else {
                        textures::TOOLBELT_EMPTY_SLOT.draw(draw, o);
                    }
                }
                State::SelectBox => {
                    if let Some(b) = boxes.get(slot as usize) {
                        textures::TOOLBELT_SLOT.draw(draw, o);
                        if let Some(s) = toolbox_stack(host, b.colour) {
                            draw.item_stack(&s, [o[0] + 3.0, o[1] + 3.0], 16.0);
                        }
                        if slot == current {
                            textures::TOOLBELT_SLOT_HIGHLIGHT.draw(draw, [o[0] - 1.0, o[1] - 1.0]);
                            tip = Some(box_name(host, b));
                            tip_rgb = 0xFFFFFF;
                        }
                    } else {
                        textures::TOOLBELT_EMPTY_SLOT.draw(draw, o);
                    }
                }
                State::Detach => {}
            }
        }
        if center_slot {
            textures::TOOLBELT_SLOT.draw(draw, at(-12.0, -12.0));
            (if r.scroll_mode { icons::I_REFRESH } else { icons::I_FLIP }).draw(draw, at(-9.0, -9.0));
            if !r.scroll_mode && r.hovered == UNEQUIP {
                textures::TOOLBELT_SLOT_HIGHLIGHT.draw(draw, at(-13.0, -13.0));
                let held = host
                    .local_player()
                    .and_then(|p| toolbox::held(host, p))
                    .map(|s| stack_name(host, &s))
                    .unwrap_or_else(|| ui::plain(host, &Text::translate("block.minecraft.air".to_owned(), Vec::new())));
                tip = Some(ui::plain(host, &Text::translate("create.toolbox.unequip".to_owned(), vec![Text::literal(held)])));
                tip_rgb = gold;
            }
        }
    }
    if let Some(tip) = tip {
        let a = ((fade * 255.0) as u32).min(255);
        if a > 8 {
            let w = draw.text_width(&tip);
            draw.text(&tip, [cx + (-w / 2.0).round(), size[1] - 68.0 - 4.0], (a << 24) | tip_rgb, false);
        }
    }
}

/// `RadialToolboxMenu.mouseClicked`.
fn clicked(r: &mut Radial, host: &dyn ClientHost, button: i32) -> bool {
    let selected = if r.scroll_mode { r.scroll_slot } else { r.hovered };
    let close = |r: &mut Radial| {
        let _ = r;
        *CLOSE.lock().unwrap() = true;
        *COOLDOWN.lock().unwrap() = 2;
    };
    if button == 0 {
        if selected == DEPOSIT {
            close(r);
            return true;
        }
        if r.state == State::SelectBox && selected >= 0 && (selected as usize) < r.boxes.len() {
            r.state = State::SelectItem;
            r.selected = Some(r.boxes[selected as usize]);
            return true;
        }
        if matches!(r.state, State::Detach | State::SelectItem | State::SelectItemUnequip)
            && (selected == UNEQUIP || selected >= 0)
        {
            close(r);
            return true;
        }
    }
    if button == 1 {
        if r.state == State::SelectItem && r.boxes.len() > 1 {
            r.state = State::SelectBox;
            return true;
        }
        if r.state == State::SelectItemUnequip && selected == UNEQUIP {
            if r.boxes.len() > 1 {
                OUT.lock().unwrap().push(Out::Equip(r.selected, selected, selected_hotbar(host)));
                r.state = State::SelectBox;
                return true;
            }
            close(r);
            return true;
        }
    }
    false
}

pub fn mouse_pressed(host: &dyn ClientHost, event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
    let mut guard = RADIAL.lock().unwrap();
    let Some(r) = guard.as_mut() else { return toolbox_screen_clicked(host, event) };
    if host.mod_screen() != Some("create") {
        return Flow::Continue;
    }
    if r.size[0] > 0.0 {
        hover(r, event.screen.mouse);
    }
    clicked(r, host, event.button);
    Flow::Cancel
}

/// `RadialToolboxMenu.mouseScrolled`. Create measures the distance from the mouse's y on both
/// axes (`hoveredX = pMouseY - width / 2`); kept as Create has it.
pub fn scrolled(host: &dyn ClientHost, event: &mut mod_api::ScreenMouseScrolledPreEvent<'_>) -> Flow {
    let mut guard = RADIAL.lock().unwrap();
    let Some(r) = guard.as_mut() else { return Flow::Continue };
    if host.mod_screen() != Some("create") {
        return Flow::Continue;
    }
    let size = r.size;
    let my = event.screen.mouse[1] as f64;
    let hx = my - (size[0] / 2.0).floor() as f64;
    let hy = my - (size[1] / 2.0).floor() as f64;
    if hx * hx + hy * hy > 150.0 {
        return Flow::Cancel;
    }
    let dy = event.scroll[1];
    r.scroll_mode = true;
    r.scroll_slot = (((r.scroll_slot as f64 - dy) as i32) + 8).rem_euclid(8);
    let selected = client_box(host, r.selected);
    for _ in 0..10 {
        if matches!(r.state, State::SelectItem | State::SelectItemUnequip)
            && let Some(b) = &selected
            && usable(b, r.scroll_slot as usize)
        {
            break;
        }
        if (r.state == State::SelectBox && (r.scroll_slot as usize) < r.boxes.len()) || r.state == State::Detach {
            break;
        }
        r.scroll_slot -= dy.signum() as i32;
        r.scroll_slot = (r.scroll_slot + 8).rem_euclid(8);
    }
    Flow::Cancel
}

/// `RadialToolboxMenu.keyPressed`: the hotbar keys 1 to 8 pick that slot.
pub fn key_pressed_in_screen(host: &dyn ClientHost, event: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> Flow {
    let mut guard = RADIAL.lock().unwrap();
    let Some(r) = guard.as_mut() else { return Flow::Continue };
    if host.mod_screen() != Some("create") {
        return Flow::Continue;
    }
    if event.key == "key.keyboard.escape" {
        return Flow::Continue;
    }
    for i in 0..8usize {
        // The hotbar mappings' default keys (the port can't read their bindings).
        let bound = format!("key.keyboard.{}", i + 1);
        if event.key != bound {
            continue;
        }
        if matches!(r.state, State::SelectItem | State::SelectItemUnequip)
            && client_box(host, r.selected).is_none_or(|b| !usable(&b, i))
        {
            return Flow::Cancel;
        }
        if r.state == State::SelectBox && i >= r.boxes.len() {
            return Flow::Cancel;
        }
        r.scroll_mode = true;
        r.scroll_slot = i as i32;
        clicked(r, host, 0);
        return Flow::Cancel;
    }
    Flow::Cancel
}

/// `ToolboxHandlerClient.renderOverlay`: equipped hotbar slots, lit while their box is in reach.
pub fn hud(host: &dyn ClientHost, event: &mut mod_api::GuiRenderPostEvent<'_>) {
    if event.gui_hidden {
        return;
    }
    let Some((player, _, at)) = local(host) else { return };
    if player.is_spectator(host) == Some(true) {
        return;
    }
    let entries = handler::CLIENT.lock().unwrap().clone();
    if entries.is_empty() {
        return;
    }
    let draw = &mut *event.batch;
    let size = draw.size();
    let x = (size[0] / 2.0).floor() - 90.0;
    let y = size[1] - 23.0;
    let selected = player.selected_slot(host).unwrap_or(0);
    for (slot, pos, _) in entries {
        let is_selected = selected == slot;
        let offset = if is_selected { 1.0 } else { 0.0 };
        let reach = handler::distance_sq(at, pos) < RANGE * RANGE;
        let tex = match (reach, is_selected) {
            (true, true) => textures::TOOLBELT_SELECTED_ON,
            (true, false) => textures::TOOLBELT_HOTBAR_ON,
            (false, true) => textures::TOOLBELT_SELECTED_OFF,
            (false, false) => textures::TOOLBELT_HOTBAR_OFF,
        };
        tex.draw(draw, [x + 20.0 * slot as f32 - offset, y + offset]);
    }
}

// --- `ToolboxScreen`'s additions to the menu screen. ---

/// The compartments' slot origins in the menu (`ToolboxMenu.addSlots`).
pub fn compartment_slot(c: usize) -> [f32; 2] {
    let (x, y) = (79.0, 37.0);
    let xs = [x, x + 33.0, x + 66.0, x + 66.0 + 6.0, x + 66.0, x + 33.0, x, x - 6.0];
    let ys = [y, y - 6.0, y, y + 33.0, y + 66.0, y + 66.0 + 6.0, y + 66.0, y + 33.0];
    [xs[c], ys[c]]
}

fn screen_box(host: &dyn ClientHost) -> Option<ClientBox> {
    let pos = host.screen_pos()?;
    client_box(host, Some(pos))
}

/// `ToolboxScreen.renderBg` before the slots: the box's sheet, the title and the player's
/// inventory sheet.
pub fn draw_toolbox_background(host: &dyn ClientHost, event: &mut mod_api::ScreenDrawEvent<'_>) {
    let draw = &mut *event.draw;
    let [ox, oy] = event.origin;
    let bg = textures::TOOLBOX;
    let player = textures::PLAYER_INVENTORY;
    let image_h = bg.h + player.h - 24.0;
    let x = ox + 30.0;
    bg.draw(draw, [x, oy]);
    ui::player_inventory(draw, [ox, oy + image_h - player.h]);
    let colour = toolbox::colour_of(event.block).unwrap_or("brown");
    let title = match screen_box(host) {
        Some(b) => box_name(host, &b),
        None => ui::plain(host, &Text::translate(format!("block.create.{colour}_toolbox"), Vec::new())),
    };
    draw.text(&title, [x + 15.0, oy + 4.0], 0xFF00_0000 | 5841956, false);
    // `renderToolbox`: the box beside the window (drawn as its item).
    if let Some(s) = toolbox_stack(host, colour) {
        draw.item_stack(&s, [x + bg.w + 25.0, oy + bg.h - 38.0], 50.0);
    }
}

fn buttons(o: [f32; 2]) -> (IconButton, IconButton) {
    let bg = textures::TOOLBOX;
    let confirm = IconButton::new([o[0] + 30.0 + bg.w - 33.0, o[1] + bg.h - 24.0], icons::I_CONFIRM);
    let mut dispose = IconButton::new([o[0] + 30.0 + 81.0, o[1] + 69.0], icons::I_TOOLBOX);
    dispose.tooltip = vec![ui::lang("toolbox.depositBox")];
    (confirm, dispose)
}

fn toolbox_screen(screen: &mod_api::ScreenView<'_>) -> bool {
    screen.menu == Some(toolbox::MENU)
}

/// `ToolboxScreen.renderBg`'s compartments (each shows its first stack, or its filter, with the
/// compartment's total) and the two buttons, over what the game drew.
pub fn render_toolbox_screen(host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
    if !toolbox_screen(event.screen) {
        return;
    }
    let Some(b) = screen_box(host) else { return };
    let draw = &mut *event.draw;
    let o = [event.screen.rect[0], event.screen.rect[1]];
    let mouse = event.screen.mouse;
    let bg = textures::TOOLBOX;
    for c in 0..COMPARTMENTS {
        let s = compartment_slot(c);
        let at = [o[0] + s[0], o[1] + s[1]];
        let stack = b.items[c * STACKS_PER_COMPARTMENT].as_ref().or(b.filters[c].as_ref());
        // The game drew the first stack with its own count: the sheet goes back under it.
        draw.sprite(bg.sheet, [bg.x + s[0] - 30.0, bg.y + s[1], 16.0, 16.0], [at[0], at[1], 16.0, 16.0], None);
        if let Some(stack) = stack {
            let total: u32 = (0..STACKS_PER_COMPARTMENT)
                .filter_map(|i| b.items[c * STACKS_PER_COMPARTMENT + i].as_ref())
                .map(|s| s.count)
                .sum();
            draw.item_stack(&stack.stack, at, 16.0);
            draw.gui_draw_item_with(&stack.stack, at, Some(&total.to_string()));
        }
        if ui::inside(mouse, [at[0], at[1], 16.0, 16.0]) {
            draw.fill([at[0], at[1], 16.0, 16.0], 0x80FF_FFFF);
        }
    }
    let (confirm, dispose) = buttons(o);
    confirm.draw(draw, mouse, false);
    dispose.draw(draw, mouse, false);
    if dispose.hovered(mouse) {
        ui::tooltip(draw, &dispose.tooltip, mouse);
    }
}

fn toolbox_screen_clicked(host: &dyn ClientHost, event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
    if !toolbox_screen(event.screen) {
        return Flow::Continue;
    }
    let o = [event.screen.rect[0], event.screen.rect[1]];
    let (confirm, dispose) = buttons(o);
    let m = event.screen.mouse;
    if confirm.clicked(m, event.button) {
        OUT.lock().unwrap().push(Out::CloseContainer);
        click_sound(host);
        return Flow::Cancel;
    }
    if dispose.clicked(m, event.button)
        && let Some(pos) = host.screen_pos()
    {
        OUT.lock().unwrap().push(Out::Dispose(pos));
        click_sound(host);
        return Flow::Cancel;
    }
    Flow::Continue
}

fn click_sound(host: &dyn ClientHost) {
    let play = mod_api::SoundPlay::ui("minecraft:ui.button.click");
    let _ = host.play_local_sound(&play, 0);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The hovered slot as Create computes it: slot 0 up-left, 1 up, then clockwise.
    fn hovered(x: f32, y: f32) -> i32 {
        ((y.atan2(x).to_degrees() + 360.0 + 180.0 - 22.5).floor() as i32).rem_euclid(360) / 45
    }

    #[test]
    fn radial_slots_go_clockwise_from_up_left() {
        assert_eq!(hovered(-30.0, -30.0), 0);
        assert_eq!(hovered(0.0, -40.0), 1);
        assert_eq!(hovered(30.0, -30.0), 2);
        assert_eq!(hovered(40.0, 0.0), 3);
        assert_eq!(hovered(0.0, 40.0), 5);
        assert_eq!(hovered(-40.0, 0.0), 7);
    }

    #[test]
    fn uuids_order_like_java() {
        // Java compares the signed most significant long first.
        assert!(uuid_key(&[-1, 0, 0, 0]) < uuid_key(&[0, 0, 0, 0]));
        assert!(uuid_key(&[0, -1, 0, 0]) > uuid_key(&[0, 1, 0, 0]));
    }
}
