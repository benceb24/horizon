//! The station's screens (`AbstractStationScreen`, `StationScreen`, `AssemblyScreen`,
//! `WideIconButton`), drawn on the mod's own screen from the station's synced block entity data.
//!
//! Left out for now: the station block and flag drawn at the window's corner, the door control
//! (no doors before T5) and the train map colour (no map mods).

use std::sync::Mutex;

use mod_api::client::widgets::{Outcome, TextField, WidgetId, Widgets};
use mod_api::{ClientHost, Compound, Flow, Tag, Text};

use super::assembly::{Failure, Info};
use super::station::{self, StationEdit, TrainEdit};
use super::train;
use crate::trains::graph::model;
use crate::ui::{self, icons, textures, IconButton, Tex};

/// A click on a station asks for its screen; the next client tick opens it.
static OPEN: Mutex<Option<(String, [i32; 3])>> = Mutex::new(None);
static UI: Mutex<Option<Ui>> = Mutex::new(None);
/// Edits made by the screen's input hooks, sent in the client tick.
static OUTBOX: Mutex<Vec<Out>> = Mutex::new(Vec::new());

enum Out {
    Station(StationEdit),
    Train(TrainEdit),
}

pub fn request_open(dimension: &str, pos: [i32; 3]) {
    *OPEN.lock().unwrap() = Some((dimension.to_owned(), pos));
}

pub fn is_open() -> bool {
    UI.lock().unwrap().is_some()
}

struct Ui {
    dim: String,
    pos: [i32; 3],
    assembly: bool,
    widgets: Widgets,
    name: WidgetId,
    train_name: WidgetId,
    /// The train shown (hex id), and the name it had when shown.
    train: Option<(String, String)>,
    /// `switchingToAssemblyMode`.
    switching: bool,
    /// The station's name when opened.
    station_name: String,
    /// Where the window was last drawn.
    origin: [f32; 2],
    /// The assembly screen opened to disassemble: the train still in the station's data is the
    /// one going (`blockEntity.imminentTrain = null`), until the data says it's gone.
    leaving: bool,
}

const NAME_COLOR: u32 = 0xFF59_2424;
const TRAIN_NAME_COLOR: u32 = 0xFFC6_C6C6;
const GREY: u32 = 0xFF7A_7A7A;
const RED: u32 = 0xFF77_5B5B;
const TITLE: u32 = 0xFF0E_2233;

fn string(c: &Compound, k: &str) -> Option<String> {
    match c.get(&k.into()) {
        Some(Tag::String(s)) => Some(s.to_string_lossy()),
        _ => None,
    }
}

fn int(c: &Compound, k: &str) -> Option<i32> {
    match c.get(&k.into()) {
        Some(Tag::Int(i)) => Some(*i),
        _ => None,
    }
}

fn flag(c: &Compound, k: &str) -> bool {
    matches!(c.get(&k.into()), Some(Tag::Byte(b)) if *b != 0)
}

/// The train standing at the station, as the station syncs it.
struct ShownTrain {
    id: String,
    name: train::Name,
    icon: String,
    spacings: Vec<i32>,
    double_ended: bool,
    backwards: bool,
    can_disassemble: bool,
}

fn shown_train(data: &Compound) -> Option<ShownTrain> {
    let Some(Tag::Compound(t)) = data.get(&"HorizonTrain".into()) else { return None };
    Some(ShownTrain {
        id: format!("{:x}", t.get(&"Id".into()).and_then(model::uuid_of)?),
        name: train::Name::from_json(&string(t, "Name").unwrap_or_default()),
        icon: string(t, "Icon").unwrap_or_else(|| train::ICONS[0].0.to_owned()),
        spacings: match t.get(&"Spacings".into()) {
            Some(Tag::IntArray(v)) => v.clone(),
            _ => Vec::new(),
        },
        double_ended: flag(t, "DoubleEnded"),
        backwards: flag(t, "Backwards"),
        can_disassemble: flag(t, "CanDisassemble"),
    })
}

fn background(assembly: bool) -> Tex {
    if assembly { textures::STATION_ASSEMBLING } else { textures::STATION }
}

fn origin(draw: &dyn mod_api::DrawContext, assembly: bool) -> [f32; 2] {
    let bg = background(assembly);
    let [sw, sh] = draw.size();
    [((sw - bg.w) / 2.0).floor(), ((sh - bg.h) / 2.0).floor()]
}

fn new_ui(host: &dyn ClientHost, dim: String, pos: [i32; 3], assembly: bool) -> Ui {
    let data = station::client_data(host, pos).unwrap_or_default();
    let station_name = string(&data, "HorizonStationName").unwrap_or_else(|| station::DEFAULT_NAME.to_owned());
    let mut widgets = Widgets::new();
    let mut name = TextField::new([0.0, 0.0, 180.0, 10.0], 25);
    name.bordered = false;
    name.text_color = NAME_COLOR;
    name.set_value(&station_name);
    let name = widgets.add_text_field(name);
    let mut train_name = TextField::new([0.0, 0.0, 125.0, 10.0], 35);
    train_name.bordered = false;
    train_name.text_color = TRAIN_NAME_COLOR;
    train_name.active = false;
    let train_name = widgets.add_text_field(train_name);
    Ui { dim, pos, assembly, widgets, name, train_name, train: None, switching: false, station_name, origin: [0.0; 2], leaving: false }
}

/// `removed`: what closing a screen sends.
fn removed(host: &dyn ClientHost, ui: &mut Ui) {
    let name = ui.widgets.text_field(ui.name).map(|f| f.value().to_owned()).unwrap_or_default();
    let mut out = OUTBOX.lock().unwrap();
    if ui.assembly {
        return;
    }
    out.push(Out::Station(StationEdit {
        dimension: ui.dim.clone(),
        pos: format!("{} {} {}", ui.pos[0], ui.pos[1], ui.pos[2]),
        action: if ui.switching { "mode".into() } else { String::new() },
        name,
    }));
    if let Some((id, _)) = &ui.train
        && !ui.switching
    {
        let name = ui.widgets.text_field(ui.train_name).map(|f| f.value().to_owned()).unwrap_or_default();
        let icon = station::client_data(host, ui.pos).and_then(|d| shown_train(&d)).map(|t| t.icon).unwrap_or_default();
        out.push(Out::Train(TrainEdit { id: id.clone(), name, icon }));
    }
}

fn edit(ui: &Ui, action: &str, name: String) -> Out {
    Out::Station(StationEdit {
        dimension: ui.dim.clone(),
        pos: format!("{} {} {}", ui.pos[0], ui.pos[1], ui.pos[2]),
        action: action.to_owned(),
        name,
    })
}

/// Opens asked screens, sends edits, notices the screen closing.
pub fn client_tick(host: &mut dyn ClientHost) {
    if let Some((dim, pos)) = OPEN.lock().unwrap().take() {
        let assembling = host
            .level(&dim)
            .and_then(|l| l.block_property(&*host, pos, "assembling"))
            .as_deref()
            == Some("true");
        let present = station::client_data(&*host, pos).is_some_and(|d| d.contains_key(&"HorizonTrain".into()));
        if host.mod_screen_open("create") {
            *UI.lock().unwrap() = Some(new_ui(&*host, dim, pos, assembling && !present));
        }
    }
    {
        let mut guard = UI.lock().unwrap();
        if guard.is_some() && host.mod_screen() != Some("create") {
            if let Some(mut ui) = guard.take() {
                removed(&*host, &mut ui);
            }
        }
        // `AssemblyScreen.tick`: a train made here goes back to the station screen.
        if let Some(ui) = guard.as_mut()
            && ui.leaving
            && !station::client_data(&*host, ui.pos).is_some_and(|d| d.contains_key(&"HorizonTrain".into()))
        {
            ui.leaving = false;
        }
        if let Some(ui) = guard.as_mut()
            && ui.assembly
            && !ui.leaving
            && station::client_data(&*host, ui.pos).is_some_and(|d| d.contains_key(&"HorizonTrain".into()))
        {
            let name = ui.station_name.clone();
            OUTBOX.lock().unwrap().push(edit(ui, "", name));
            *ui = new_ui(&*host, ui.dim.clone(), ui.pos, false);
        }
    }
    if take_close() {
        host.mod_screen_close("create");
        if let Some(mut ui) = UI.lock().unwrap().take() {
            removed(&*host, &mut ui);
        }
    }
    let out = std::mem::take(&mut *OUTBOX.lock().unwrap());
    for o in out {
        match o {
            Out::Station(e) => station::send_edit(host, &e),
            Out::Train(e) => station::send_train_edit(host, &e),
        }
    }
}

/// `WideIconButton`: 26 wide, the button's background stretched.
struct Wide {
    at: [f32; 2],
    icon: Tex,
    active: bool,
    visible: bool,
}

impl Wide {
    fn hovered(&self, m: [f32; 2]) -> bool {
        self.visible && ui::inside(m, [self.at[0], self.at[1], 26.0, 18.0])
    }

    fn draw(&self, draw: &mut dyn mod_api::DrawContext, m: [f32; 2]) {
        if !self.visible {
            return;
        }
        let bg = if !self.active {
            textures::BUTTON_DISABLED
        } else if self.hovered(m) {
            textures::BUTTON_HOVER
        } else {
            textures::BUTTON
        };
        bg.draw(draw, self.at);
        draw.sprite(bg.sheet, [bg.x + 1.0, bg.y, bg.w - 1.0, bg.h], [self.at[0] + 9.0, self.at[1], bg.w - 1.0, bg.h], None);
        self.icon.draw(draw, [self.at[0] + 1.0, self.at[1] + 1.0]);
    }

    fn clicked(&self, m: [f32; 2], button: i32) -> bool {
        button == 0 && self.active && self.hovered(m)
    }
}

/// The screen's buttons where they are this frame.
struct Buttons {
    confirm: IconButton,
    new_train: Wide,
    disassemble: Wide,
    assemble: Wide,
    quit: IconButton,
}

fn buttons(ui: &Ui, data: &Compound, o: [f32; 2]) -> Buttons {
    let bg = background(ui.assembly);
    let by = o[1] + bg.h - 24.0;
    let train = shown_train(data);
    let ortho = flag(data, "Ortho") && !data.contains_key(&"Bezier".into());
    let mut confirm = IconButton::new([o[0] + bg.w - 33.0, by], if ui.assembly { icons::I_PRIORITY_VERY_LOW } else { icons::I_CONFIRM });
    confirm.tooltip = vec![ui::lang(if ui.assembly { "station.close" } else { "station.close" })];
    let bogeys = match data.get(&"HorizonAssembly".into()) {
        Some(Tag::Compound(c)) => Info::from_nbt(c, ui.pos).map_or(0, |i| i.bogeys.len()),
        _ => 0,
    };
    let mut quit = IconButton::new([o[0] + 73.0, by], icons::I_DISABLE);
    quit.visible = ui.assembly;
    quit.tooltip = vec![ui::lang("station.cancel")];
    Buttons {
        confirm,
        new_train: Wide { at: [o[0] + 84.0, o[1] + 65.0], icon: textures::I_NEW_TRAIN, active: ortho, visible: !ui.assembly && train.is_none() },
        disassemble: Wide {
            at: [o[0] + 94.0, o[1] + 65.0],
            icon: textures::I_DISASSEMBLE_TRAIN,
            active: train.as_ref().is_some_and(|t| t.can_disassemble) && ortho,
            visible: !ui.assembly && train.is_some(),
        },
        assemble: Wide { at: [o[0] + 94.0, by], icon: textures::I_ASSEMBLE_TRAIN, active: bogeys > 0, visible: ui.assembly },
        quit,
    }
}

/// `nameBoxX`.
fn name_x(draw: &dyn mod_api::DrawContext, o: [f32; 2], w: f32, text: &str, field_w: f32) -> f32 {
    (o[0] + w / 2.0 - ((draw.text_width(text).min(field_w) + 10.0) / 2.0).floor()).floor()
}

fn tr(host: &dyn ClientHost, key: &str, args: Vec<Text>) -> String {
    ui::plain(host, &Text::translate(format!("create.{key}"), args))
}

/// `drawWordWrap`: the lines of `text` in `width`.
fn wrap(draw: &dyn mod_api::DrawContext, text: &str, width: f32) -> Vec<String> {
    let mut lines = Vec::new();
    for para in text.split('\n') {
        let mut line = String::new();
        for word in para.split(' ') {
            let candidate = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
            if draw.text_width(&candidate) > width && !line.is_empty() {
                lines.push(std::mem::take(&mut line));
                line = word.to_owned();
            } else {
                line = candidate;
            }
        }
        lines.push(line);
    }
    lines
}

fn centered(draw: &mut dyn mod_api::DrawContext, text: &str, cx: f32, y: f32, argb: u32) {
    let w = draw.text_width(text);
    draw.text(text, [cx - (w / 2.0).floor(), y], argb, false);
}

pub fn render(host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
    let mut guard = UI.lock().unwrap();
    let Some(ui) = guard.as_mut() else { return };
    if host.mod_screen() != Some("create") {
        return;
    }
    let data = station::client_data(host, ui.pos).unwrap_or_default();
    let draw = &mut *event.draw;
    let mouse = event.screen.mouse;
    let [sw, sh] = draw.size();
    draw.fill_gradient([0.0, 0.0, sw, sh], 0xC010_1010, 0xD010_1010);
    let o = origin(draw, ui.assembly);
    ui.origin = o;
    let bg = background(ui.assembly);
    bg.draw(draw, o);
    let b = buttons(ui, &data, o);
    if ui.assembly {
        ui.widgets.text_field_mut(ui.name).map(|f| f.active = false);
        ui.widgets.text_field_mut(ui.train_name).map(|f| f.active = false);
        centered(draw, &tr(host, "station.assembly_title", Vec::new()), o[0] + bg.w / 2.0, o[1] + 4.0, TITLE);
        let failure = match data.get(&"LastException".into()) {
            Some(Tag::Compound(e)) => string(e, "Component").and_then(|j| Failure::from_json(&j)),
            _ => None,
        };
        if let Some(f) = failure {
            centered(draw, &tr(host, "station.failed", Vec::new()), o[0] + 97.0, o[1] + 47.0, RED);
            let mut y = o[1] + 67.0;
            let carriage = int(&data, "FailedCarriageIndex").unwrap_or(-1);
            if carriage != -1 {
                let t = tr(host, "station.carriage_number", vec![Text::literal(carriage.to_string())]);
                draw.text(&t, [o[0] + 30.0, y], GREY, false);
                y += 10.0;
            }
            let message = ui::plain(host, &f.text());
            for line in wrap(draw, &message, 134.0) {
                draw.text(&line, [o[0] + 30.0, y], RED, false);
                y += 9.0;
            }
            y += 5.0;
            for line in wrap(draw, &tr(host, "station.retry", Vec::new()), 134.0) {
                draw.text(&line, [o[0] + 30.0, y], GREY, false);
                y += 9.0;
            }
        } else {
            let bogeys = match data.get(&"HorizonAssembly".into()) {
                Some(Tag::Compound(c)) => Info::from_nbt(c, ui.pos).map_or(0, |i| i.bogeys.len()),
                _ => 0,
            };
            let key = match bogeys {
                0 => "station.no_bogeys",
                1 => "station.one_bogey",
                _ => "station.more_bogeys",
            };
            centered(draw, &tr(host, key, vec![Text::literal(bogeys.to_string())]), o[0] + 97.0, o[1] + 47.0, GREY);
            for (key, y, w) in [("station.how_to", 62.0, 134.0), ("station.how_to_1", 94.0, 134.0), ("station.how_to_2", 117.0, 138.0)] {
                let mut yy = o[1] + y;
                for line in wrap(draw, &tr(host, key, Vec::new()), w) {
                    draw.text(&line, [o[0] + 28.0, yy], GREY, false);
                    yy += 9.0;
                }
            }
        }
    } else {
        // The station's name, centred, with the pencil when not editing.
        let focused = ui.widgets.focused();
        let name_text = ui.widgets.text_field(ui.name).map(|f| f.value().to_owned()).unwrap_or_default();
        let field_w = bg.w - 20.0;
        let nx = name_x(draw, o, bg.w, &name_text, field_w);
        if let Some(f) = ui.widgets.text_field_mut(ui.name) {
            f.rect = [nx, o[1] + 4.0, field_w, 10.0];
            f.active = true;
        }
        if focused != Some(ui.name) {
            let w = draw.text_width(&name_text);
            textures::STATION_EDIT_NAME.draw(draw, [nx + w + 5.0, o[1] + 1.0]);
        }
        match shown_train(&data) {
            None => {
                if ui.train.take().is_some()
                    && let Some(f) = ui.widgets.text_field_mut(ui.train_name)
                {
                    f.active = false;
                    f.set_value("");
                }
                centered(draw, &tr(host, "station.idle", Vec::new()), o[0] + 97.0, o[1] + 47.0, GREY);
            }
            Some(t) => {
                if ui.train.as_ref().map(|x| &x.0) != Some(&t.id) {
                    let name = ui::plain(host, &t.name.text());
                    if let Some(f) = ui.widgets.text_field_mut(ui.train_name) {
                        f.active = true;
                        f.set_value(&name);
                    }
                    ui.train = Some((t.id.clone(), name));
                }
                // The train's icon (`TrainIconType.render`), from its last carriage.
                let icon = train::ICONS.iter().find(|i| i.0 == t.icon).copied().unwrap_or(train::ICONS[0]);
                let n = t.spacings.len();
                let mut width = train::icon_width(-1);
                for i in 1..n {
                    if i == n - 1 && t.double_ended {
                        width += train::icon_width(-2) + 1.0;
                        break;
                    }
                    width += train::icon_width(t.spacings[i]) + 1.0;
                }
                let mut position = (bg.w / 2.0 - (width / 2.0).floor()).floor();
                if width > 130.0 {
                    position -= width - 130.0;
                }
                let mut offset = 0.0;
                let blit = |draw: &mut dyn mod_api::DrawContext, length: i32, offset: &mut f32| {
                    let w = train::icon_width(length);
                    let u = icon.1 + train::icon_offset(length);
                    draw.sprite("create:gui/assemble", [u, icon.2, w, 10.0], [o[0] + position + *offset, o[1] + 20.0, w, 10.0], None);
                    *offset += w;
                };
                for i in (1..n).rev() {
                    let c = if t.backwards { n - i - 1 } else { i };
                    let length = if i == n - 1 && t.double_ended { -2 } else { t.spacings[c] };
                    blit(draw, length, &mut offset);
                    offset += 1.0;
                }
                blit(draw, -1, &mut offset);
                textures::STATION_TEXTBOX_TOP.draw(draw, [o[0] + 21.0, o[1] + 42.0]);
                let m = textures::STATION_TEXTBOX_MIDDLE;
                draw.sprite(m.sheet, [m.x, m.y, m.w, m.h], [o[0] + 21.0, o[1] + 60.0, 150.0, 26.0], None);
                textures::STATION_TEXTBOX_BOTTOM.draw(draw, [o[0] + 21.0, o[1] + 86.0]);
                let speech = (position + offset - 13.0).clamp(25.0, 159.0);
                textures::STATION_TEXTBOX_SPEECH.draw(draw, [o[0] + speech, o[1] + 38.0]);
                let text = ui.widgets.text_field(ui.train_name).map(|f| f.value().to_owned()).unwrap_or_default();
                let tw = bg.w - 75.0;
                let tx = name_x(draw, o, bg.w, &text, tw);
                if let Some(f) = ui.widgets.text_field_mut(ui.train_name) {
                    f.rect = [tx, o[1] + 47.0, tw, 10.0];
                }
                if focused != Some(ui.train_name) {
                    let w = draw.text_width(&text);
                    textures::STATION_EDIT_TRAIN_NAME.draw(draw, [(tx + w + 5.0).min(o[0] + 156.0), o[1] + 44.0]);
                    if w > tw {
                        draw.text("...", [o[0] + 26.0, o[1] + 47.0], 0xFFA6_A6A6, true);
                    }
                }
            }
        }
    }
    let _ = ui.widgets.draw(draw, host, mouse);
    let pressed = false;
    b.confirm.draw(draw, mouse, pressed);
    b.quit.draw(draw, mouse, pressed);
    b.new_train.draw(draw, mouse);
    b.disassemble.draw(draw, mouse);
    b.assemble.draw(draw, mouse);
    // Tooltips.
    let tip: Option<Vec<Text>> = if b.confirm.hovered(mouse) && ui.assembly {
        Some(b.confirm.tooltip.clone())
    } else if b.quit.hovered(mouse) {
        Some(b.quit.tooltip.clone())
    } else if b.assemble.hovered(mouse) {
        Some(vec![ui::lang("station.assemble_train")])
    } else if b.new_train.hovered(mouse) || b.disassemble.hovered(mouse) {
        let key = if data.contains_key(&"Bezier".into()) {
            Some("no_assembly_curve")
        } else if !flag(&data, "Ortho") {
            Some("no_assembly_diagonal")
        } else if b.disassemble.visible && !b.disassemble.active {
            Some("train_not_aligned")
        } else {
            None
        };
        Some(match key {
            None => vec![ui::lang(if b.disassemble.visible { "station.disassemble_train" } else { "station.create_train" })],
            Some(k) => vec![ui::colored(ui::lang(&format!("station.{k}")), 0xAAAAAA, false), ui::colored(ui::lang(&format!("station.{k}_1")), 0xAAAAAA, false)],
        })
    } else {
        None
    };
    if let Some(lines) = tip {
        ui::tooltip(draw, &lines, mouse);
    }
}

pub fn mouse_pressed(host: &dyn ClientHost, event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
    let mut guard = UI.lock().unwrap();
    let Some(ui) = guard.as_mut() else { return Flow::Continue };
    if host.mod_screen() != Some("create") {
        return Flow::Continue;
    }
    let m = event.screen.mouse;
    let button = event.button as i32;
    let data = station::client_data(host, ui.pos).unwrap_or_default();
    let o = ui.origin;
    let b = buttons(ui, &data, o);
    let close = |host: &dyn ClientHost| {
        let _ = host;
        CLOSE.lock().unwrap().replace(true);
    };
    if b.confirm.clicked(m, button) {
        close(host);
        event.cancelled = true;
        return Flow::Cancel;
    }
    if b.new_train.clicked(m, button) || b.disassemble.clicked(m, button) {
        // Back through `removed` with `switchingToAssemblyMode`.
        ui.switching = true;
        let mut old = std::mem::replace(ui, new_ui(host, ui.dim.clone(), ui.pos, true));
        removed(host, &mut old);
        ui.leaving = old.train.is_some();
        event.cancelled = true;
        return Flow::Cancel;
    }
    if b.assemble.clicked(m, button) {
        let name = String::new();
        OUTBOX.lock().unwrap().push(edit(ui, "mode assemble", name));
        event.cancelled = true;
        return Flow::Cancel;
    }
    if b.quit.clicked(m, button) {
        let name = ui.station_name.clone();
        OUTBOX.lock().unwrap().push(edit(ui, "", name));
        *ui = new_ui(host, ui.dim.clone(), ui.pos, false);
        event.cancelled = true;
        return Flow::Cancel;
    }
    if !ui.assembly {
        let bg = background(false);
        // A click on the title line edits the name; on the train's line, its name.
        let field = if ui.widgets.focused() != Some(ui.name) && m[1] > o[1] && m[1] < o[1] + 14.0 && m[0] > o[0] && m[0] < o[0] + bg.w {
            Some(ui.name)
        } else if ui.train.is_some()
            && ui.widgets.focused() != Some(ui.train_name)
            && m[1] > o[1] + 45.0
            && m[1] < o[1] + 58.0
            && m[0] > o[0] + 25.0
            && m[0] < o[0] + 168.0
        {
            Some(ui.train_name)
        } else {
            None
        };
        if let Some(f) = field {
            ui.widgets.set_focus(host, Some(f));
            // `setHighlightPos(0)` with the cursor at the end: the whole name selected.
            if let Some(t) = ui.widgets.text_field_mut(f) {
                let len = t.value().chars().count();
                t.edit.set_cursor(0, false);
                t.edit.set_cursor(len, true);
            }
            event.cancelled = true;
            return Flow::Cancel;
        }
    }
    let was = ui.widgets.focused();
    let outcome = ui.widgets.mouse_pressed(host, m, button, 0);
    if was.is_some() && ui.widgets.focused().is_none() {
        submit(ui, was);
    }
    if outcome.handled() {
        event.cancelled = true;
        return Flow::Cancel;
    }
    Flow::Continue
}

/// Enter in a field (`syncStationName`, `syncTrainNameAndColor`).
fn submit(ui: &mut Ui, field: Option<WidgetId>) {
    if field == Some(ui.name) {
        let name = ui.widgets.text_field(ui.name).map(|f| f.value().to_owned()).unwrap_or_default();
        if name != ui.station_name {
            ui.station_name = name.clone();
            OUTBOX.lock().unwrap().push(edit(ui, "", name));
        }
    } else if field == Some(ui.train_name)
        && let Some((id, old)) = ui.train.clone()
    {
        let name = ui.widgets.text_field(ui.train_name).map(|f| f.value().to_owned()).unwrap_or_default();
        if name != old {
            ui.train = Some((id.clone(), name.clone()));
            OUTBOX.lock().unwrap().push(Out::Train(TrainEdit { id, name, icon: String::new() }));
        }
    }
}

static CLOSE: Mutex<Option<bool>> = Mutex::new(None);

/// Whether a button asked to close the screen (the client tick closes it).
pub fn take_close() -> bool {
    CLOSE.lock().unwrap().take().unwrap_or(false)
}

pub fn key_pressed(host: &dyn ClientHost, event: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> Flow {
    let mut guard = UI.lock().unwrap();
    let Some(ui) = guard.as_mut() else { return Flow::Continue };
    if host.mod_screen() != Some("create") {
        return Flow::Continue;
    }
    let focused = ui.widgets.focused();
    let outcome = ui.widgets.key_pressed(host, &event.key, event.modifiers as u32);
    if let Outcome::Submitted(id) = outcome {
        ui.widgets.set_focus(host, None);
        submit(ui, Some(id));
    }
    // Typing `e` in a field mustn't close the screen.
    if outcome.handled() || (focused.is_some() && event.key != "key.keyboard.escape") {
        event.cancelled = true;
        return Flow::Cancel;
    }
    Flow::Continue
}

pub fn char_typed(host: &dyn ClientHost, event: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> Flow {
    let mut guard = UI.lock().unwrap();
    let Some(ui) = guard.as_mut() else { return Flow::Continue };
    if host.mod_screen() != Some("create") {
        return Flow::Continue;
    }
    if ui.widgets.char_typed(host, event.c).handled() {
        event.cancelled = true;
        return Flow::Cancel;
    }
    Flow::Continue
}
