//! The table's screen (`SchematicTableScreen`) over the table's menu: the folder's files in a
//! scroll selection, the upload button, refresh, and the progress bar. The background and
//! labels come from the block entity's `screen_draw`; the widgets, which need the mouse, from
//! the feature's `screen_render`. A click on the table on the client remembers where it is, so
//! an upload names it.

use std::sync::Mutex;

use mod_api::{ClientHost, Flow, HostSide, Text};

use crate::ui::{self, icons, textures, IconButton, Label, ScrollInput};

/// The table last used by this client.
static TABLE: Mutex<Option<[i32; 3]>> = Mutex::new(None);
static UI: Mutex<Option<Ui>> = Mutex::new(None);
/// The menu's data slots as last drawn: uploading, progress, output, input.
static DATA: Mutex<[i32; 4]> = Mutex::new([0; 4]);
/// Uploads to start in the next client tick.
static OUTBOX: Mutex<Vec<(String, [i32; 3])>> = Mutex::new(Vec::new());

struct Ui {
    files: Vec<String>,
    area: Option<ScrollInput>,
    /// The file this client is uploading.
    uploading: Option<String>,
    progress: f32,
    chasing: f32,
    last_chasing: f32,
}

const TITLE_COLOR: u32 = 0xFF50_5050;

fn new_ui(host: &dyn ClientHost) -> Ui {
    let mut ui = Ui { files: Vec::new(), area: None, uploading: None, progress: 0.0, chasing: 0.0, last_chasing: 0.0 };
    refresh(host, &mut ui);
    ui
}

/// The refresh button and `init`: the folder read again.
fn refresh(host: &dyn ClientHost, ui: &mut Ui) {
    ui.files = super::files::available(host);
    ui.area = (!ui.files.is_empty()).then(|| {
        ScrollInput::selection([0.0, 0.0, 139.0, 18.0], ui.files.iter().map(|f| Text::literal(f.clone())).collect())
            .titled(ui::lang("gui.schematicTable.availableSchematics"))
    });
}

fn open(screen: &mod_api::ScreenView<'_>) -> bool {
    screen.menu == Some(super::TABLE_MENU)
}

pub fn right_click_block(host: HostSide, event: &mut mod_api::RightClickBlockEvent<'_>) {
    let HostSide::Client(h) = host else { return };
    let click = event.click;
    let Some(level) = h.level(&h.dimension()) else { return };
    let Some(state) = level.block_state(&*h, click.pos) else { return };
    if h.block_state_string(state).is_some_and(|s| s.starts_with(super::TABLE)) {
        *TABLE.lock().unwrap() = Some(click.pos);
    }
}

/// Client ticks since the table screen was last drawn: a closed menu (no screen at all draws
/// nothing here) drops its state, so the next open reads the folder again (`init`).
static UNSEEN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

pub fn client_tick(host: &mut dyn ClientHost) {
    if UNSEEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed) > 5 && UI.lock().unwrap().take().is_some() {
        *DATA.lock().unwrap() = [0; 4];
    }
    for (name, table) in std::mem::take(&mut *OUTBOX.lock().unwrap()) {
        super::files::start_upload(host, &name, table);
    }
    let mut guard = UI.lock().unwrap();
    let Some(ui) = guard.as_mut() else { return };
    // `containerTick`.
    let [uploading, progress, finished, _] = *DATA.lock().unwrap();
    if uploading == 0 && finished == 0 {
        ui.progress = 0.0;
        ui.chasing = 0.0;
        ui.last_chasing = 0.0;
    } else if finished != 0 {
        ui.progress = 1.0;
        ui.chasing = 1.0;
        ui.last_chasing = 1.0;
    } else {
        ui.last_chasing = ui.chasing;
        ui.progress = progress as f32 / 1000.0;
        ui.chasing += (ui.progress - ui.chasing) * 0.5;
    }
}

/// `renderBg` under the slots: the inventory, the window, its title, the progress bar.
pub fn draw_background(host: &dyn ClientHost, event: &mut mod_api::ScreenDrawEvent<'_>) {
    let draw = &mut *event.draw;
    let get = |i: usize| event.data.get(i).copied().unwrap_or(0);
    let data = [get(0), get(1), get(2), get(3)];
    *DATA.lock().unwrap() = data;
    let [x, y] = event.origin;
    let bg = textures::SCHEMATIC_TABLE;
    ui::player_inventory(draw, [x + 30.0, y + bg.h + 4.0]);
    bg.draw(draw, [x, y]);
    let title = if data[0] != 0 {
        "gui.schematicTable.uploading"
    } else if data[2] != 0 {
        "gui.schematicTable.finished"
    } else {
        "gui.schematicTable.title"
    };
    let text = ui::plain(host, &ui::lang(title));
    let w = draw.text_width(&text);
    draw.text(&text, [x + ((bg.w - 8.0 - w) / 2.0).floor(), y + 4.0], TITLE_COLOR, false);
    let guard = UI.lock().unwrap();
    let chasing = guard.as_ref().map(|u| u.chasing).unwrap_or(0.0);
    let p = textures::SCHEMATIC_TABLE_PROGRESS;
    let width = (p.w * chasing).floor();
    if width > 0.0 {
        draw.sprite(p.sheet, [p.x, p.y, width, p.h], [x + 70.0, y + 59.0, width, p.h], None);
    }
    // The schematic drawn big beside the window (`renderedItem`, scale 3).
    if let Some(key) = super::schematic_key()
        && let Some(stack) = mod_api::ItemStack::new(key, 1)
    {
        draw.item_stack(&stack, [x + bg.w, y + bg.h - 40.0], 48.0);
    }
}

struct Buttons {
    confirm: IconButton,
    folder: IconButton,
    refresh: IconButton,
}

fn buttons(host: &dyn ClientHost, o: [f32; 2], data: [i32; 4], has_area: bool) -> Buttons {
    let y = o[1] + 2.0;
    let mut confirm = IconButton::new([o[0] + 44.0, y + 56.0], icons::I_CONFIRM);
    // `canWrite`: an empty schematic in, nothing out, not uploading.
    confirm.active = data[0] == 0 && data[2] == 0 && data[3] != 0 && has_area;
    let mut folder = IconButton::new([o[0] + 20.0, y + 21.0], icons::I_OPEN_FOLDER);
    folder.tooltip = vec![ui::lang("gui.schematicTable.open_folder")];
    let mut refresh = IconButton::new([o[0] + 206.0, y + 21.0], icons::I_REFRESH);
    refresh.tooltip = vec![ui::lang("gui.schematicTable.refresh")];
    let _ = host;
    Buttons { confirm, folder, refresh }
}

pub fn screen_render(host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
    if !open(event.screen) {
        if UI.lock().unwrap().take().is_some() {
            *DATA.lock().unwrap() = [0; 4];
        }
        return;
    }
    UNSEEN.store(0, std::sync::atomic::Ordering::Relaxed);
    let mut guard = UI.lock().unwrap();
    let ui = guard.get_or_insert_with(|| new_ui(host));
    let data = *DATA.lock().unwrap();
    let draw = &mut *event.draw;
    let mouse = event.screen.mouse;
    let o = [event.screen.rect[0], event.screen.rect[1]];
    let y = o[1] + 2.0;
    let busy = data[0] != 0 || data[2] != 0;
    let mut label = Label::new([o[0] + 51.0, y + 26.0], "");
    if let Some(area) = ui.area.as_mut() {
        area.rect = [o[0] + 45.0, y + 21.0, 139.0, 18.0];
        if busy {
            label.color = 0xFFCC_DDFF;
            if let Some(name) = &ui.uploading {
                label.set_trimmed(draw, name, false, 130.0);
            }
        } else {
            let text = ui::plain(host, &area.value_text());
            label.set_trimmed(draw, &text, false, 130.0);
        }
        label.draw(draw);
    } else {
        let text = ui::plain(host, &ui::lang("gui.schematicTable.noSchematics"));
        draw.text(&text, [o[0] + 54.0, y + 26.0], 0xFFD3_D3D3, true);
    }
    let b = buttons(host, o, data, ui.area.is_some());
    for button in [&b.confirm, &b.folder, &b.refresh] {
        button.draw(draw, mouse, false);
    }
    for button in [&b.folder, &b.refresh] {
        if button.hovered(mouse) {
            ui::tooltip(draw, &button.tooltip, mouse);
        }
    }
    if !busy
        && let Some(area) = &ui.area
        && area.hovered(mouse)
    {
        ui::tooltip(draw, &area.tooltip(), mouse);
    }
}

pub fn mouse_pressed(host: &dyn ClientHost, event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> bool {
    if !open(event.screen) {
        return false;
    }
    let mut guard = UI.lock().unwrap();
    let ui = guard.get_or_insert_with(|| new_ui(host));
    let data = *DATA.lock().unwrap();
    let o = [event.screen.rect[0], event.screen.rect[1]];
    let m = event.screen.mouse;
    let b = buttons(host, o, data, ui.area.is_some());
    let button = event.button;
    if b.confirm.clicked(m, button) {
        let Some(table) = *TABLE.lock().unwrap() else { return true };
        if let Some(name) = ui.area.as_ref().and_then(|a| ui.files.get(a.state as usize)).cloned() {
            ui.progress = 0.0;
            ui.chasing = 0.0;
            ui.last_chasing = 0.0;
            ui.uploading = Some(name.clone());
            OUTBOX.lock().unwrap().push((name, table));
        }
        click(host);
        return true;
    }
    if b.refresh.clicked(m, button) {
        let state = ui.area.as_ref().map(|a| a.state).unwrap_or(0);
        refresh(host, ui);
        if let Some(a) = ui.area.as_mut() {
            a.set_state(state);
        }
        click(host);
        return true;
    }
    // `Util.getPlatform().openFile(schematics folder)`.
    if b.folder.clicked(m, button) {
        let _ = host.open_data_folder(super::files::FOLDER);
        return true;
    }
    false
}

pub fn scrolled(host: &dyn ClientHost, event: &mut mod_api::ScreenMouseScrolledPreEvent<'_>) -> bool {
    if !open(event.screen) {
        return false;
    }
    let mut guard = UI.lock().unwrap();
    let Some(ui) = guard.as_mut() else { return false };
    let data = *DATA.lock().unwrap();
    if data[0] != 0 || data[2] != 0 {
        return false;
    }
    let shift = host.modifiers().shift();
    ui.area.as_mut().is_some_and(|a| a.scrolled(host, event.screen.mouse, event.scroll[1] as f32, shift))
}

/// Shown to tests: the files the screen lists.
#[allow(dead_code)]
pub fn listed() -> Vec<String> {
    UI.lock().unwrap().as_ref().map(|u| u.files.clone()).unwrap_or_default()
}

pub fn flow(handled: bool) -> Flow {
    if handled { Flow::Cancel } else { Flow::Continue }
}

/// The button click (`SoundEvents.UI_BUTTON_CLICK`).
fn click(host: &dyn ClientHost) {
    let play = mod_api::SoundPlay::ui("minecraft:ui.button.click");
    let _ = host.play_local_sound(&play, 0);
}
