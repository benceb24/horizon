//! `SymmetryWandScreen`: the mirror type and its orientation, each picked with the mouse wheel
//! over its field. Closing it gives the wand the mirror (`removed`:
//! `ConfigureSymmetryWandPacket`).
//!
//! Not drawn: the turning mirror model left of the fields and the large wand item (the screen
//! can't draw a partial model).

use std::sync::Mutex;

use mod_api::{ClientHost, Flow, Hand, Text};

use super::mirror::{Kind, Mirror};
use crate::ui::{self, IconButton, Label, ScrollInput, icons, textures};

struct Ui {
    hand: Hand,
    mirror: Mirror,
    kind: ScrollInput,
    align: ScrollInput,
    origin: [f32; 2],
}

static UI: Mutex<Option<Ui>> = Mutex::new(None);
static OPEN: Mutex<Option<(Hand, Mirror)>> = Mutex::new(None);
static CLOSE: Mutex<bool> = Mutex::new(false);

const W: f32 = 188.0;
const H: f32 = 101.0;

/// Asks `client_tick` to open the screen for the wand in `hand` with its mirror.
pub fn request_open(hand: Hand, mirror: Mirror) {
    *OPEN.lock().unwrap() = Some((hand, mirror));
}

fn mirror_names() -> Vec<Text> {
    ["symmetry.mirror.plane", "symmetry.mirror.doublePlane", "symmetry.mirror.triplePlane"]
        .iter()
        .map(|k| ui::lang(k))
        .collect()
}

fn align_input(m: &Mirror) -> ScrollInput {
    let options = m.kind.align_keys().iter().map(|k| ui::lang(k)).collect();
    let mut s = ScrollInput::selection([45.0, 43.0, 109.0, 18.0], options).titled(ui::lang("gui.symmetryWand.orientation"));
    s.set_state(m.orientation);
    s
}

/// `SymmetryWandScreen(wand, hand)`: an empty mirror becomes a plane at the origin.
fn new_ui(hand: Hand, mirror: Mirror) -> Ui {
    let mirror = if mirror.kind == Kind::Empty { Mirror::new(Kind::Plane, [0.0; 3]) } else { mirror };
    let mut kind = ScrollInput::selection([45.0, 21.0, 109.0, 18.0], mirror_names()).titled(ui::lang("gui.symmetryWand.mirrorType"));
    kind.set_state(mirror.kind.screen_index());
    let align = align_input(&mirror);
    Ui { hand, mirror, kind, align, origin: [0.0; 2] }
}

/// `AbstractSimiScreen.init` with `setWindowOffset(-20, 0)`.
fn origin(size: [f32; 2]) -> [f32; 2] {
    [((size[0] - W) / 2.0).floor() - 20.0, ((size[1] - H) / 2.0).floor()]
}

fn confirm(o: [f32; 2]) -> IconButton {
    IconButton::new([o[0] + W - 33.0, o[1] + H - 24.0], icons::I_CONFIRM)
}

fn at(o: [f32; 2], r: [f32; 4]) -> [f32; 4] {
    [o[0] + r[0], o[1] + r[1], r[2], r[3]]
}

pub fn client_tick(host: &mut dyn ClientHost) {
    if let Some((hand, mirror)) = OPEN.lock().unwrap().take()
        && host.mod_screen_open("create")
    {
        *UI.lock().unwrap() = Some(new_ui(hand, mirror));
    }
    let close = std::mem::take(&mut *CLOSE.lock().unwrap());
    let mut guard = UI.lock().unwrap();
    if guard.is_none() {
        return;
    }
    let gone = host.mod_screen() != Some("create");
    if close || gone {
        let ui = guard.take().unwrap();
        drop(guard);
        // `removed`.
        super::send_configure(host, ui.hand, &ui.mirror);
        if !gone {
            host.mod_screen_close("create");
        }
    }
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
    textures::WAND_OF_SYMMETRY.draw(draw, o);
    let title = ui::plain(host, &Text::translate("item.create.wand_of_symmetry", Vec::new()));
    ui::title(draw, &title, o[0], o[1] + 4.0, W, Some(0xFF59_2424));
    for (input, label_y) in [(&ui.kind, 28.0), (&ui.align, 50.0)] {
        let text = ui::plain(host, &input.value_text());
        Label::new([o[0] + 51.0, o[1] + label_y], text).draw(draw);
    }
    confirm(o).draw(draw, mouse, false);
    for input in [&ui.kind, &ui.align] {
        let mut shifted = input.clone();
        shifted.rect = at(o, input.rect);
        if shifted.hovered(mouse) {
            ui::tooltip(draw, &shifted.tooltip(), mouse);
        }
    }
}

pub fn mouse_pressed(host: &dyn ClientHost, event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
    let guard = UI.lock().unwrap();
    let Some(ui) = guard.as_ref() else { return Flow::Continue };
    if host.mod_screen() != Some("create") {
        return Flow::Continue;
    }
    if confirm(ui.origin).clicked(event.screen.mouse, event.button) {
        *CLOSE.lock().unwrap() = true;
    }
    Flow::Cancel
}

pub fn scrolled(host: &dyn ClientHost, event: &mut mod_api::ScreenMouseScrolledPreEvent<'_>) -> Flow {
    let mut guard = UI.lock().unwrap();
    let Some(ui) = guard.as_mut() else { return Flow::Continue };
    if host.mod_screen() != Some("create") {
        return Flow::Continue;
    }
    let mouse = event.screen.mouse;
    let delta = event.scroll[1] as f32;
    let shift = event.modifiers & 1 != 0;
    let o = ui.origin;
    let mut kind = ui.kind.clone();
    kind.rect = at(o, kind.rect);
    if kind.scrolled(host, mouse, delta, shift) {
        ui.kind.state = kind.state;
        // `areaType.calling`: a new mirror of that type where the old one was.
        ui.mirror = Mirror::new(Kind::from_screen_index(kind.state), ui.mirror.position);
        ui.align = align_input(&ui.mirror);
        return Flow::Cancel;
    }
    let mut align = ui.align.clone();
    align.rect = at(o, align.rect);
    if align.scrolled(host, mouse, delta, shift) {
        ui.align.state = align.state;
        ui.mirror.set_orientation(align.state);
    }
    Flow::Cancel
}
