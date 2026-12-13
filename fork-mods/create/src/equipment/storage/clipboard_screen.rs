//! `ClipboardScreen`: pages of lines with check boxes, edited in place. Closing it sends the
//! content (`ClipboardEditPacket`) for the held clipboard or the placed one.
//!
//! The port's editor keeps one cursor in the line being edited (no selection, no clipboard
//! copy or paste) and draws lines in Create's colours without their own styles.

use std::sync::Mutex;

use mod_api::{ClientHost, Compound, DrawContext, Flow, Text};

use super::clipboard::{self as cb, Content, Entry, Type};
use crate::ui::{self, IconButton, icons, textures};

struct Ui {
    slot: usize,
    block: Option<[i32; 3]>,
    content: Content,
    pages: Vec<Vec<Entry>>,
    page: usize,
    /// The line being edited (-1: none).
    editing: i32,
    /// The cursor, in characters of the edited line.
    cursor: usize,
    frame_tick: u32,
    hovered_entry: i32,
    hovered_check: bool,
    read_only: bool,
    /// The page and editing line before the last edit; restored when the edit made the page
    /// taller than it holds (`validateTextForEntry`).
    undo: Option<(Vec<Entry>, i32, usize)>,
    /// Where the last frame drew the window.
    origin: [f32; 2],
    /// The lines' heights on the page, as the last frame laid them out.
    heights: Vec<f32>,
}

static UI: Mutex<Option<Ui>> = Mutex::new(None);
static OPEN: Mutex<Option<(usize, Option<Compound>, Option<[i32; 3]>)>> = Mutex::new(None);
static CLOSE: Mutex<bool> = Mutex::new(false);

const W: f32 = 256.0;
const H: f32 = 256.0;

/// Asks `client_tick` to open the screen (a use can't open one itself).
pub fn request_open(slot: usize, components: Option<Compound>, block: Option<[i32; 3]>) {
    *OPEN.lock().unwrap() = Some((slot, components, block));
}

pub fn is_open() -> bool {
    UI.lock().unwrap().is_some()
}

/// `reopenWith`.
fn new_ui(slot: usize, content: Content, block: Option<[i32; 3]>) -> Ui {
    let mut pages = content.pages.clone();
    if pages.is_empty() {
        pages.push(Vec::new());
    }
    let page = (content.previously_opened_page.max(0) as usize).min(pages.len() - 1);
    let start_empty = pages[page].is_empty();
    if start_empty {
        pages[page].push(Entry::new(false, ""));
    }
    let read_only = content.read_only;
    Ui {
        slot,
        block,
        content,
        pages,
        page,
        editing: if start_empty && !read_only { 0 } else { -1 },
        cursor: 0,
        frame_tick: 0,
        hovered_entry: -1,
        hovered_check: false,
        read_only,
        undo: None,
        origin: [0.0, 0.0],
        heights: Vec::new(),
    }
}

fn origin(size: [f32; 2]) -> [f32; 2] {
    // `AbstractSimiScreen.init`: centred; Create draws 8 higher (`guiTop - 8`).
    [((size[0] - W) / 2.0).floor(), ((size[1] - H) / 2.0).floor()]
}

pub fn client_tick(host: &mut dyn ClientHost) {
    if let Some((slot, components, block)) = OPEN.lock().unwrap().take() {
        let (content, _) = Content::of_components(&*host, components.as_ref());
        if host.mod_screen_open("create") {
            *UI.lock().unwrap() = Some(new_ui(slot, content, block));
        }
    }
    let mut close = std::mem::take(&mut *CLOSE.lock().unwrap());
    let mut guard = UI.lock().unwrap();
    let Some(ui) = guard.as_mut() else { return };
    ui.frame_tick += 1;
    // `tick`: a placed clipboard out of reach or gone closes the screen.
    if let Some(pos) = ui.block {
        let near = host.local_player().and_then(|p| {
            let at = p.entity().position(&*host)?;
            let level = p.level(&*host)?;
            let d: f64 = (0..3).map(|i| (at[i] - (pos[i] as f64 + 0.5)).powi(2)).sum();
            let here = level.block(&*host, pos).is_some_and(|b| b.id(&*host) == cb::ID);
            Some(here && d <= 10.0 * 10.0 + 1.0)
        });
        if near != Some(true) {
            close = true;
        }
    }
    let gone = host.mod_screen() != Some("create");
    if close || gone {
        let ui = guard.take().unwrap();
        drop(guard);
        removed(host, ui);
        if !gone {
            host.mod_screen_close("create");
        }
    }
}

/// `removed`: blank lines and empty pages go, the page shown is remembered, the content is sent.
fn removed(host: &mut dyn ClientHost, mut ui: Ui) {
    let current = ui.page;
    let mut kept = Vec::new();
    let mut opened = 0;
    for (i, mut page) in ui.pages.drain(..).enumerate() {
        page.retain(|e| !e.text.trim().is_empty());
        if page.is_empty() {
            continue;
        }
        if i == current {
            opened = kept.len() as i32;
        }
        kept.push(page);
    }
    if kept.iter().enumerate().all(|(i, _)| i as i32 != opened) {
        opened = ui.content.previously_opened_page;
    }
    ui.content.previously_opened_page = opened;
    send(host, &mut ui.content, kept, ui.slot, ui.block);
}

/// `send`: the pages, as written (none: the component goes).
fn send(host: &mut dyn ClientHost, content: &mut Content, pages: Vec<Vec<Entry>>, slot: usize, block: Option<[i32; 3]>) {
    content.pages = pages;
    content.kind = Type::Written;
    let to_send = (!content.pages.is_empty()).then_some(&*content);
    cb::send_edit(host, slot, to_send, block);
}

// --- Text layout. ---

/// `font.split(text, width)`: words onto lines of at most `width`, breaking at newlines and
/// inside words longer than a line.
fn split(draw: &dyn DrawContext, text: &str, width: f32) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut start = 0usize;
    for para in text.split('\n') {
        let chars: Vec<char> = para.chars().collect();
        let mut line_start = 0usize;
        while line_start < chars.len() {
            let mut end = line_start;
            let mut last_space = None;
            while end < chars.len() {
                let candidate: String = chars[line_start..=end].iter().collect();
                if draw.text_width(&candidate) > width {
                    break;
                }
                if chars[end] == ' ' {
                    last_space = Some(end);
                }
                end += 1;
            }
            if end < chars.len() {
                if let Some(sp) = last_space {
                    end = sp + 1;
                } else if end == line_start {
                    end = line_start + 1;
                }
            }
            let line: String = chars[line_start..end].iter().collect();
            out.push((start + line_start, line.trim_end_matches(' ').to_owned()));
            line_start = end;
        }
        if chars.is_empty() && !out.is_empty() {
            out.push((start, String::new()));
        }
        start += chars.len() + 1;
    }
    out
}

fn entry_height(draw: &dyn DrawContext, e: &Entry, width: f32) -> f32 {
    text_height(draw, &e.text, width)
}

fn text_height(draw: &dyn DrawContext, text: &str, width: f32) -> f32 {
    (split(draw, text, width).len() as f32 * 9.0 + 3.0).max(12.0)
}

/// What a line shows: a styled line (a checklist's) as the client translates it.
fn shown(host: &dyn ClientHost, e: &Entry) -> String {
    if let Some(raw) = &e.raw
        && let Ok(Some(t)) = host.text_from_nbt(raw)
        && let Ok(s) = host.text_string(&t)
    {
        return s;
    }
    e.text.clone()
}

fn page_height(draw: &dyn DrawContext, page: &[Entry]) -> f32 {
    page.iter().map(|e| entry_height(draw, e, 150.0)).sum()
}

fn snapshot(ui: &mut Ui) {
    ui.undo = Some((ui.pages[ui.page].clone(), ui.editing, ui.cursor));
}

fn edited_text(ui: &Ui) -> Option<&str> {
    let i = usize::try_from(ui.editing).ok()?;
    ui.pages[ui.page].get(i).map(|e| e.text.as_str())
}

fn set_edited(ui: &mut Ui, text: String) {
    if let Ok(i) = usize::try_from(ui.editing)
        && let Some(e) = ui.pages[ui.page].get_mut(i)
    {
        e.set_text(text);
    }
}

fn chars(s: &str) -> usize {
    s.chars().count()
}

fn byte_at(s: &str, char_index: usize) -> usize {
    s.char_indices().nth(char_index).map_or(s.len(), |(b, _)| b)
}

// --- Drawing. ---

fn buttons(o: [f32; 2]) -> (IconButton, IconButton) {
    let (x, y) = (o[0], o[1] - 8.0);
    let mut clear = IconButton::new([x + 234.0, y + 153.0], icons::I_CLEAR_CHECKED);
    clear.tooltip = vec![ui::lang("gui.clipboard.erase_checked")];
    let mut close = IconButton::new([x + 234.0, y + 175.0], icons::I_PRIORITY_VERY_LOW);
    close.tooltip = vec![ui::lang("station.close")];
    (clear, close)
}

/// Vanilla's `PageButton` rectangles (23 by 13) and whether each shows.
fn page_buttons(ui: &Ui, o: [f32; 2]) -> ([f32; 4], bool, [f32; 4], bool) {
    let (x, y) = (o[0], o[1] - 8.0);
    let forward = ui.page < cb::MAX_PAGES && (!ui.read_only || ui.page + 1 < ui.pages.len());
    let backward = ui.page > 0;
    ([x + 176.0, y + 229.0, 23.0, 13.0], forward, [x + 53.0, y + 229.0, 23.0, 13.0], backward)
}

fn page_button(draw: &mut dyn DrawContext, rect: [f32; 4], forward: bool, mouse: [f32; 2]) {
    let hover = ui::inside(mouse, rect);
    let name = match (forward, hover) {
        (true, false) => "minecraft:gui/sprites/widget/page_forward",
        (true, true) => "minecraft:gui/sprites/widget/page_forward_highlighted",
        (false, false) => "minecraft:gui/sprites/widget/page_backward",
        (false, true) => "minecraft:gui/sprites/widget/page_backward_highlighted",
    };
    draw.sprite(name, [0.0, 0.0, 23.0, 13.0], rect, None);
}

/// `renderWindow`, plus the hover of `tick` (worked out here, where the font is).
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
    // `validateTextForEntry`: an edit that overfills the page is undone.
    if let Some(undo) = ui.undo.take()
        && page_height(&*draw, &ui.pages[ui.page]) >= 185.0
    {
        ui.pages[ui.page] = undo.0;
        ui.editing = undo.1;
        ui.cursor = undo.2;
    }
    ui.heights = ui.pages[ui.page]
        .iter()
        .map(|e| text_height(&*draw, &shown(host, e), if e.icon.is_none() { 150.0 } else { 130.0 }))
        .collect();
    hover(ui, mouse);
    draw.fill_gradient([0.0, 0.0, size[0], size[1]], 0x5010_1010, 0x5010_1010);
    let x = o[0];
    let mut y = o[1] - 8.0;
    textures::CLIPBOARD.draw(draw, [x, y]);
    let indicator = ui::plain(
        host,
        &Text::translate(
            "book.pageIndicator".to_owned(),
            vec![Text::literal((ui.page + 1).to_string()), Text::literal(ui.pages.len().to_string())],
        ),
    );
    draw.text(&indicator, [x + 150.0, y + 9.0], 0x43FF_FFFF, false);
    let mut cursor_at: Option<([f32; 2], bool)> = None;
    for (i, e) in ui.pages[ui.page].iter().enumerate() {
        let checked = e.checked;
        let icon_offset = if e.icon.is_none() { 0.0 } else { 16.0 };
        let editing = i as i32 == ui.editing;
        let source = if editing { e.text.clone() } else { shown(host, e) };
        let is_address = source.starts_with('#') && !source[1..].trim().is_empty();
        let mut text = source.clone();
        let mut skipped = 0;
        if is_address {
            (if checked { textures::CLIPBOARD_ADDRESS_INACTIVE } else { textures::CLIPBOARD_ADDRESS }).draw(draw, [x + 44.0, y + 50.0]);
            let rest = &source[1..];
            let trimmed = rest.trim_start();
            skipped = 1 + chars(rest) - chars(trimmed);
            text = trimmed.to_owned();
        } else {
            draw.text("\u{25A1}", [x + 45.0, y + 51.0], if checked { 0x668D_7F6B } else { 0xFF8D_7F6B }, false);
            if checked {
                draw.text("\u{2714}", [x + 45.0, y + 50.0], 0xFF31_B25D, false);
            }
        }
        let width = if editing { 150.0 } else { 150.0 - icon_offset };
        let lines = split(&*draw, &text, width);
        if lines.is_empty() {
            if editing {
                cursor_at = Some(([x + 58.0, y + 50.0], true));
            }
            y += 12.0;
            continue;
        }
        if let Some(icon) = &e.icon
            && let Some(stack) = mod_api::ItemStack::from_nbt(host, icon)
        {
            draw.item_stack(&stack, [x + 54.0, y + 50.0], 16.0);
        }
        let color = if checked { if is_address { 0x668D_7F6B } else { 0xFF31_B25D } } else { 0xFF31_1A00 };
        let text_x = x + 58.0 + if editing { 0.0 } else { icon_offset };
        for (n, (start, line)) in lines.iter().enumerate() {
            draw.text(line, [text_x, y + 50.0], color, false);
            if editing {
                let cur = ui.cursor.saturating_sub(skipped);
                let end = start + chars(line);
                let last = n + 1 == lines.len();
                let next_start = lines.get(n + 1).map(|l| l.0).unwrap_or(usize::MAX);
                if cur >= *start && (cur <= end || (cur < next_start && !last) || last) && cursor_at.is_none() {
                    let upto: String = line.chars().take(cur.saturating_sub(*start).min(chars(line))).collect();
                    let at_end = ui.cursor >= chars(&e.text);
                    cursor_at = Some(([text_x + draw.text_width(&upto), y + 50.0], at_end));
                }
            }
            y += 9.0;
        }
        y += 3.0;
    }
    // `renderCursor`: blinks every six ticks.
    if let Some((at, end)) = cursor_at
        && ui.frame_tick / 6 % 2 == 0
    {
        if end {
            draw.text("_", at, 0xFF00_0000, false);
        } else {
            draw.fill([at[0], at[1] - 1.0, 1.0, 10.0], 0xFF00_0000);
        }
    }
    let (clear, close) = buttons(o);
    clear.draw(draw, mouse, false);
    close.draw(draw, mouse, false);
    let (f, fv, b, bv) = page_buttons(ui, o);
    if fv {
        page_button(draw, f, true, mouse);
    }
    if bv {
        page_button(draw, b, false, mouse);
    }
    for button in [&clear, &close] {
        if button.hovered(mouse) {
            ui::tooltip(draw, &button.tooltip, mouse);
        }
    }
}

// --- Input. ---

/// `tick`'s hover: the line under the mouse (one past the last: a new line), and whether over its
/// check box.
fn hover(ui: &mut Ui, mouse: [f32; 2]) {
    let mx = mouse[0].floor() - (ui.origin[0] + 35.0);
    let my = mouse[1].floor() - (ui.origin[1] + 41.0);
    ui.hovered_check = false;
    ui.hovered_entry = -1;
    if mx > 0.0 && mx < 183.0 && my > 0.0 && my < 190.0 {
        ui.hovered_check = mx < 20.0;
        let mut total = 0.0;
        ui.hovered_entry = ui.pages[ui.page].len() as i32;
        for (i, h) in ui.heights.iter().enumerate() {
            total += h;
            if total > my {
                ui.hovered_entry = i as i32;
                break;
            }
        }
    }
}

/// `changePage`.
fn change_page(ui: &mut Ui, next: bool) {
    let previously = ui.page;
    let page = if next { (ui.page + 1).min(cb::MAX_PAGES) } else { ui.page.saturating_sub(1) };
    if page == previously {
        return;
    }
    ui.page = page;
    ui.editing = -1;
    ui.undo = None;
    if ui.pages.len() <= ui.page {
        if ui.read_only {
            ui.page = previously;
            return;
        }
        ui.pages.push(Vec::new());
    }
    if ui.pages[ui.page].is_empty() {
        ui.pages[ui.page].push(Entry::new(false, ""));
        if !ui.read_only {
            ui.editing = 0;
            ui.cursor = 0;
        }
    }
    if !next && ui.pages[ui.page + 1].iter().all(|e| e.text.trim().is_empty()) {
        ui.pages.remove(ui.page + 1);
    }
}

pub fn mouse_pressed(host: &dyn ClientHost, event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
    let mut guard = UI.lock().unwrap();
    let Some(ui) = guard.as_mut() else { return Flow::Continue };
    if host.mod_screen() != Some("create") {
        return Flow::Continue;
    }
    let o = ui.origin;
    let m = event.screen.mouse;
    let (clear, close) = buttons(o);
    if clear.clicked(m, event.button) {
        ui.editing = -1;
        ui.undo = None;
        ui.pages[ui.page].retain(|e| !e.checked);
        if ui.pages[ui.page].is_empty() {
            ui.pages[ui.page].push(Entry::new(false, ""));
        }
        return Flow::Cancel;
    }
    if close.clicked(m, event.button) {
        *CLOSE.lock().unwrap() = true;
        return Flow::Cancel;
    }
    let (f, fv, b, bv) = page_buttons(ui, o);
    if event.button == 0 && fv && ui::inside(m, f) {
        change_page(ui, true);
        page_turn(host);
        return Flow::Cancel;
    }
    if event.button == 0 && bv && ui::inside(m, b) {
        change_page(ui, false);
        page_turn(host);
        return Flow::Cancel;
    }
    if event.button != 0 {
        return Flow::Cancel;
    }
    if ui.heights.len() == ui.pages[ui.page].len() {
        hover(ui, m);
    }
    if ui.hovered_entry != -1 {
        let hovered = ui.hovered_entry as usize;
        if ui.hovered_check {
            ui.editing = -1;
            ui.undo = None;
            if let Some(e) = ui.pages[ui.page].get_mut(hovered) {
                e.checked ^= true;
                if e.checked {
                    crate::fx::play_ui(host, crate::fx::sounds::CLIPBOARD_CHECKMARK, 0.975);
                } else {
                    crate::fx::play_ui(host, crate::fx::sounds::CLIPBOARD_ERASE, 1.0);
                }
            }
            return Flow::Cancel;
        }
        if ui.hovered_entry != ui.editing && !ui.read_only {
            snapshot(ui);
            ui.editing = ui.hovered_entry;
            if hovered >= ui.pages[ui.page].len() {
                ui.pages[ui.page].push(Entry::new(false, " "));
                // The new line is checked with one space, then emptied (`validateTextForEntry(" ")`).
                let page = ui.page;
                if let Some(e) = ui.pages[page].last_mut() {
                    e.text.clear();
                }
            }
            ui.cursor = edited_text(ui).map(chars).unwrap_or(0);
        }
    }
    if ui.editing == -1 {
        return Flow::Cancel;
    }
    let inside = !(m[0] < o[0] + 50.0 || m[0] > o[0] + 220.0 || m[1] < o[1] + 30.0 || m[1] > o[1] + 230.0);
    if !inside {
        ui.editing = -1;
        ui.undo = None;
    }
    Flow::Cancel
}

fn page_turn(host: &dyn ClientHost) {
    let play = mod_api::SoundPlay::ui("minecraft:item.book.page_turn");
    let _ = host.play_local_sound(&play, 0);
}

pub fn scrolled(host: &dyn ClientHost, event: &mut mod_api::ScreenMouseScrolledPreEvent<'_>) -> Flow {
    let mut guard = UI.lock().unwrap();
    let Some(ui) = guard.as_mut() else { return Flow::Continue };
    if host.mod_screen() != Some("create") {
        return Flow::Continue;
    }
    change_page(ui, event.scroll[1] < 0.0);
    Flow::Cancel
}

/// `keyPressed` and `keyPressedWhileEditing`.
pub fn key_pressed(host: &dyn ClientHost, event: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> Flow {
    let mut guard = UI.lock().unwrap();
    let Some(ui) = guard.as_mut() else { return Flow::Continue };
    if host.mod_screen() != Some("create") {
        return Flow::Continue;
    }
    let key = event.key;
    let shift = host.modifiers().shift();
    let ctrl = host.modifiers().control();
    match key {
        "key.keyboard.page.up" => {
            change_page(ui, false);
            return Flow::Cancel;
        }
        "key.keyboard.page.down" => {
            change_page(ui, true);
            return Flow::Cancel;
        }
        "key.keyboard.escape" => return Flow::Continue,
        _ => {}
    }
    if ui.editing == -1 {
        return Flow::Cancel;
    }
    let Some(text) = edited_text(ui).map(str::to_owned) else { return Flow::Cancel };
    let len = chars(&text);
    ui.cursor = ui.cursor.min(len);
    match key {
        "key.keyboard.enter" | "key.keyboard.keypad.enter" => {
            if shift {
                snapshot(ui);
                let mut t = text.clone();
                t.insert(byte_at(&t, ui.cursor), '\n');
                set_edited(ui, t);
                ui.cursor += 1;
            } else if ctrl {
                ui.editing = -1;
            } else {
                snapshot(ui);
                let i = ui.editing as usize;
                let page = &mut ui.pages[ui.page];
                if page.len() <= i + 1 || !page[i + 1].text.is_empty() {
                    page.insert(i + 1, Entry::new(false, ""));
                }
                ui.editing += 1;
                ui.cursor = chars(&page[i + 1].text);
            }
        }
        "key.keyboard.backspace" => {
            if text.is_empty() && ui.pages[ui.page].len() > 1 {
                let i = ui.editing as usize;
                ui.pages[ui.page].remove(i);
                ui.editing = (ui.editing - 1).max(0);
                ui.cursor = edited_text(ui).map(chars).unwrap_or(0);
            } else if ui.cursor > 0 {
                let from = if ctrl { word_start(&text, ui.cursor) } else { ui.cursor - 1 };
                let mut t = text.clone();
                t.replace_range(byte_at(&text, from)..byte_at(&text, ui.cursor), "");
                set_edited(ui, t);
                ui.cursor = from;
            }
        }
        "key.keyboard.delete" => {
            if ui.cursor < len {
                let to = if ctrl { word_end(&text, ui.cursor) } else { ui.cursor + 1 };
                let mut t = text.clone();
                t.replace_range(byte_at(&text, ui.cursor)..byte_at(&text, to), "");
                set_edited(ui, t);
            }
        }
        "key.keyboard.left" => ui.cursor = if ctrl { word_start(&text, ui.cursor) } else { ui.cursor.saturating_sub(1) },
        "key.keyboard.right" => ui.cursor = if ctrl { word_end(&text, ui.cursor) } else { (ui.cursor + 1).min(len) },
        "key.keyboard.home" => ui.cursor = text[..byte_at(&text, ui.cursor)].rfind('\n').map_or(0, |b| chars(&text[..b]) + 1),
        "key.keyboard.end" => {
            ui.cursor = text[byte_at(&text, ui.cursor)..].find('\n').map_or(len, |b| ui.cursor + chars(&text[byte_at(&text, ui.cursor)..][..b]))
        }
        _ => {}
    }
    Flow::Cancel
}

fn word_start(s: &str, cursor: usize) -> usize {
    let c: Vec<char> = s.chars().collect();
    let mut i = cursor.min(c.len());
    while i > 0 && c[i - 1] == ' ' {
        i -= 1;
    }
    while i > 0 && c[i - 1] != ' ' {
        i -= 1;
    }
    i
}

fn word_end(s: &str, cursor: usize) -> usize {
    let c: Vec<char> = s.chars().collect();
    let mut i = cursor.min(c.len());
    while i < c.len() && c[i] != ' ' {
        i += 1;
    }
    while i < c.len() && c[i] == ' ' {
        i += 1;
    }
    i
}

/// `charTyped`: a chat character goes in at the cursor.
pub fn char_typed(host: &dyn ClientHost, event: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> Flow {
    let mut guard = UI.lock().unwrap();
    let Some(ui) = guard.as_mut() else { return Flow::Continue };
    if host.mod_screen() != Some("create") {
        return Flow::Continue;
    }
    let c = event.c;
    // `StringUtil.isAllowedChatCharacter`.
    if c == '\u{a7}' || c < ' ' || c == '\u{7f}' || ui.editing == -1 {
        return Flow::Cancel;
    }
    let Some(text) = edited_text(ui).map(str::to_owned) else { return Flow::Cancel };
    snapshot(ui);
    let mut t = text.clone();
    let at = byte_at(&t, ui.cursor.min(chars(&text)));
    t.insert(at, c);
    set_edited(ui, t);
    ui.cursor = ui.cursor.min(chars(&text)) + 1;
    Flow::Cancel
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ui_with(lines: &[&str]) -> Ui {
        let content = Content {
            pages: vec![lines.iter().map(|l| Entry::new(false, l)).collect()],
            ..Content::default()
        };
        new_ui(0, content, None)
    }

    #[test]
    fn going_back_drops_a_blank_page_after() {
        let mut ui = ui_with(&["a"]);
        change_page(&mut ui, true);
        assert_eq!(ui.pages.len(), 2);
        assert_eq!(ui.editing, 0, "a new page starts editing its first line");
        change_page(&mut ui, false);
        assert_eq!(ui.pages.len(), 1);
    }

    #[test]
    fn read_only_clipboards_add_no_pages() {
        let mut ui = ui_with(&["a"]);
        ui.read_only = true;
        change_page(&mut ui, true);
        assert_eq!((ui.page, ui.pages.len()), (0, 1));
    }

    #[test]
    fn words_jump_over_spaces() {
        assert_eq!(word_start("one two  three", 14), 9);
        assert_eq!(word_start("one two  three", 9), 4);
        assert_eq!(word_end("one two", 0), 4);
    }
}
