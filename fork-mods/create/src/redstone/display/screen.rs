//! The display link's screen (`DisplayLinkScreen`, `ModularGuiLine`, each source's
//! `initConfigurationWidgets`): which of the source block's sources to read, the target line, and
//! the source's settings on two rows. Closing it (confirm, escape) sends them to the server
//! (`DisplayLinkConfigurationPacket`).

use std::sync::{Mutex, OnceLock};

use mod_api::client::widgets::{Outcome, TextField, WidgetId, Widgets};
use mod_api::{ClientHost, Compound, DrawContext, Flow, ItemStack, PayloadCodec, Tag, Text, ToServer, VarInt};

use super::link;
use super::sources::{self, Source};
use super::targets::{self, Target};
use crate::kinetics::world as kw;
use crate::ui::{self, icons, textures, IconButton, ScrollInput};

/// `DisplayLinkConfigurationPacket`. The settings travel as `key`, a type letter and the value,
/// each field split by U+1F and each entry by U+1E.
#[derive(Debug, Clone, PayloadCodec)]
pub struct Configure {
    pub dimension: String,
    pub x: VarInt,
    pub y: VarInt,
    pub z: VarInt,
    pub line: VarInt,
    pub config: String,
}

pub static SEND: OnceLock<ToServer<Configure>> = OnceLock::new();

pub fn encode(c: &Compound) -> String {
    let mut out = Vec::new();
    for (k, v) in c.iter() {
        let k = k.to_string_lossy();
        match v {
            Tag::Int(i) => out.push(format!("{k}\u{1F}i\u{1F}{i}")),
            Tag::String(s) => out.push(format!("{k}\u{1F}s\u{1F}{}", s.to_string_lossy())),
            _ => {}
        }
    }
    out.join("\u{1E}")
}

pub fn decode(s: &str) -> Compound {
    let mut c = Compound::new();
    for e in s.split('\u{1E}') {
        let mut parts = e.splitn(3, '\u{1F}');
        let (Some(k), Some(t), Some(v)) = (parts.next(), parts.next(), parts.next()) else { continue };
        if k.is_empty() || k.len() > 64 {
            continue;
        }
        match t {
            "i" => {
                if let Ok(i) = v.parse::<i32>() {
                    c.insert(k.into(), Tag::Int(i));
                }
            }
            "s" => {
                c.insert(k.into(), Tag::String(v.chars().take(256).collect::<String>().as_str().into()));
            }
            _ => {}
        }
    }
    c
}

const W: f32 = 235.0;
const H: f32 = 162.0;

/// One setting's widget (`ModularGuiLineBuilder.addTextInput` / `addScrollInput` /
/// `addSelectionScrollInput`), at `x` along its row, `width` wide.
enum Widget {
    Text { key: &'static str, field: WidgetId, x: f32, width: f32, tip: &'static str },
    Scroll { key: &'static str, input: ScrollInput, x: f32, width: f32, suffix: &'static str },
}

struct Ui {
    dimension: String,
    pos: [i32; 3],
    sources: Vec<Source>,
    source_block: String,
    target_block: String,
    target: Option<Target>,
    source_sel: Option<ScrollInput>,
    selected: usize,
    line_sel: Option<ScrollInput>,
    line: i32,
    rows: [Vec<Widget>; 2],
    widgets: Widgets,
    confirm: IconButton,
    origin: [f32; 2],
}

static UI: Mutex<Option<Ui>> = Mutex::new(None);
static OPEN: Mutex<Option<(String, [i32; 3])>> = Mutex::new(None);
static CLOSE: Mutex<bool> = Mutex::new(false);

fn client_data(host: &dyn ClientHost, dim: &str, pos: [i32; 3]) -> Compound {
    host.level(dim).and_then(|l| host.block_entity(l, pos)).and_then(|e| e.data(host)).unwrap_or_default()
}

/// A click on a link (`DisplayLinkBlock.displayScreen`): its screen, or why it can't open.
pub fn request_open(host: &dyn ClientHost, dim: &str, pos: [i32; 3]) {
    let data = client_data(host, dim, pos);
    if link::read_block_pos(data.get(&link::TARGET_OFFSET.into())) == [0; 3] {
        // `display_link.invalid` on the action bar.
        INVALID.lock().unwrap().replace(());
        return;
    }
    *OPEN.lock().unwrap() = Some((dim.to_owned(), pos));
}

static INVALID: Mutex<Option<()>> = Mutex::new(None);

fn opts(prefix: &str, keys: &[&str]) -> Vec<Text> {
    keys.iter().map(|k| ui::lang(&format!("{prefix}.{k}"))).collect()
}

/// `initConfigurationWidgets(context, builder, isFirstLine)` of each source.
fn config_widgets(src: Source, target: Option<Target>, first: bool, widgets: &mut Widgets, config: &Compound) -> Vec<Widget> {
    let mut out = Vec::new();
    let text = |widgets: &mut Widgets, key: &'static str, tip: &'static str, out: &mut Vec<Widget>| {
        let mut f = TextField::new([0.0, 0.0, 137.0 - 9.0, 8.0], 64);
        f.bordered = false;
        f.text_color = 0xFFFF_FFFF;
        if let Some(Tag::String(s)) = config.get(&key.into()) {
            f.set_value(&s.to_string_lossy());
        }
        let field = widgets.add_text_field(f);
        out.push(Widget::Text { key, field, x: 0.0, width: 137.0, tip });
    };
    let selection = |key: &'static str, x: f32, width: f32, options: Vec<Text>, title: Option<Text>, out: &mut Vec<Widget>| {
        let mut input = ScrollInput::selection([0.0; 4], options);
        if let Some(t) = title {
            input = input.titled(t);
        }
        input.set_state(kw::get_i32(config, key));
        out.push(Widget::Scroll { key, input, x, width, suffix: "" });
    };
    let ctx_labels = || -> bool {
        // `allowsLabeling` needs only the target for the nixie source.
        !matches!(src, Source::CurrentFloor | Source::TrainStatus) && !(src == Source::NixieTube && target == Some(Target::Nixie))
    };
    match src {
        Source::Scoreboard => {
            if first {
                text(widgets, "Objective", "display_source.scoreboard.objective", &mut out);
            } else {
                selection("Format", 0.0, 75.0, opts("display_source.value_list", &["shortened", "full_number"]), Some(ui::lang("display_source.value_list.display")), &mut out);
            }
        }
        Source::ListItems | Source::ListFluids => {
            if first {
                selection("Format", 0.0, 75.0, opts("display_source.value_list", &["shortened", "full_number"]), Some(ui::lang("display_source.value_list.display")), &mut out);
            }
        }
        Source::StationSummary => {
            if first {
                text(widgets, "Filter", "display_source.station_summary.filter", &mut out);
            } else {
                let mut a = ScrollInput::new([0.0; 4]).with_range(0, 73).titled(ui::lang("display_source.station_summary.train_name_column"));
                a.shift_step = 12;
                a.set_state(if config.get(&"NameColumn".into()).is_some() { kw::get_i32(config, "NameColumn") } else { 50 });
                out.push(Widget::Scroll { key: "NameColumn", input: a, x: 0.0, width: 32.0, suffix: "%" });
                let mut b = ScrollInput::new([0.0; 4]).with_range(0, 16).titled(ui::lang("display_source.station_summary.platform_column"));
                b.shift_step = 4;
                b.set_state(if config.get(&"PlatformColumn".into()).is_some() { kw::get_i32(config, "PlatformColumn") } else { 3 });
                out.push(Widget::Scroll { key: "PlatformColumn", input: b, x: 36.0, width: 22.0, suffix: "" });
            }
        }
        s if s.single_line() => {
            if first {
                if ctx_labels() {
                    text(widgets, "Label", "display_source.label", &mut out);
                }
            } else {
                match s {
                    Source::KineticStress => selection(
                        "Mode",
                        0.0,
                        120.0,
                        opts("display_source.kinetic_stress", &["progress_bar", "percent", "current", "max", "remaining"]),
                        Some(ui::lang("display_source.kinetic_stress.display")),
                        &mut out,
                    ),
                    Source::KineticSpeed => {
                        selection("Directional", 0.0, 95.0, opts("display_source.kinetic_speed", &["absolute", "directional"]), None, &mut out)
                    }
                    Source::TimeOfDay => selection(
                        "Cycle",
                        0.0,
                        60.0,
                        opts("display_source.time", &["12_hour", "24_hour"]),
                        Some(ui::lang("display_source.time.format")),
                        &mut out,
                    ),
                    Source::RedstonePower => selection(
                        "Mode",
                        0.0,
                        120.0,
                        opts("display_source.redstone_power", &["number", "progress_bar"]),
                        Some(ui::lang("display_source.redstone_power.display")),
                        &mut out,
                    ),
                    Source::FillLevel => selection(
                        "Mode",
                        0.0,
                        120.0,
                        opts("display_source.fill_level", &["percent", "progress_bar"]),
                        Some(ui::lang("display_source.fill_level.display")),
                        &mut out,
                    ),
                    Source::ItemThroughput => selection(
                        "Interval",
                        0.0,
                        80.0,
                        opts("display_source.item_throughput.interval", &["second", "minute", "hour"]),
                        Some(ui::lang("display_source.item_throughput.interval")),
                        &mut out,
                    ),
                    _ => {}
                }
            }
        }
        _ => {}
    }
    out
}

impl Ui {
    fn new(host: &dyn ClientHost, dimension: String, pos: [i32; 3]) -> Option<Ui> {
        let level = host.level(&dimension)?;
        let data = client_data(host, &dimension, pos);
        let source_pos = link::source_pos(host, level, pos);
        let target_pos = link::target_pos(pos, &data);
        let source_block = level.block(host, source_pos).map(|b| b.id(host)).unwrap_or_default();
        let target_block = level.block(host, target_pos).map(|b| b.id(host)).unwrap_or_default();
        let sources = sources::by_id(&source_block);
        let target = targets::by_id(&target_block);
        let mut ui = Ui {
            dimension,
            pos,
            sources,
            source_block,
            target_block,
            target,
            source_sel: None,
            selected: 0,
            line_sel: None,
            line: 0,
            rows: [Vec::new(), Vec::new()],
            widgets: Widgets::new(),
            confirm: IconButton::new([0.0; 2], icons::I_CONFIRM),
            origin: [0.0; 2],
        };
        if let Some(t) = target {
            let stats = targets::stats(host, level, t, target_pos);
            let rows = stats.rows;
            let start = kw::get_i32(&data, link::TARGET_LINE).min(rows);
            ui.line = start;
            if rows > 1 {
                let mut sel = ScrollInput::new([0.0; 4]).with_range(0, rows).titled(ui::lang("display_link.display_on"));
                sel.inverted = true;
                sel.set_state(start);
                ui.line_sel = Some(sel);
            }
        }
        let active = link::active_source(&data);
        if !ui.sources.is_empty() {
            ui.selected = active.and_then(|a| ui.sources.iter().position(|s| *s == a)).unwrap_or(0);
            if ui.sources.len() > 1 {
                let mut sel = ScrollInput::selection([0.0; 4], ui.sources.iter().map(|s| s.name()).collect())
                    .titled(ui::lang("display_link.information_type"));
                sel.set_state(ui.selected as i32);
                ui.source_sel = Some(sel);
            }
            ui.load_source(host);
        }
        Some(ui)
    }

    /// `initGathererSourceSubOptions`: the selected source's two rows of settings.
    fn load_source(&mut self, host: &dyn ClientHost) {
        let Some(&src) = self.sources.get(self.selected) else { return };
        let data = client_data(host, &self.dimension, self.pos);
        let config = if link::active_source(&data) == Some(src) {
            match data.get(&link::SOURCE.into()) {
                Some(Tag::Compound(c)) => c.clone(),
                _ => Compound::new(),
            }
        } else {
            Compound::new()
        };
        self.widgets = Widgets::new();
        let first = config_widgets(src, self.target, true, &mut self.widgets, &config);
        let second = config_widgets(src, self.target, false, &mut self.widgets, &config);
        self.rows = [first, second];
        if let Some(sel) = &mut self.line_sel {
            sel.title = Some(ui::lang(if src.single_line() { "display_link.display_on" } else { "display_link.display_on_multiline" }));
        }
    }

    /// `onClose`: the chosen source with its settings, and the line.
    fn configure(&self) -> Configure {
        let mut c = Compound::new();
        if let Some(src) = self.sources.get(self.selected) {
            c.insert("Id".into(), Tag::String(format!("create:{}", src.id()).as_str().into()));
            for row in &self.rows {
                for w in row {
                    match w {
                        Widget::Text { key, field, .. } => {
                            let v = self.widgets.text_field(*field).map(|f| f.value().to_owned()).unwrap_or_default();
                            c.insert((*key).into(), Tag::String(v.as_str().into()));
                        }
                        Widget::Scroll { key, input, .. } => {
                            c.insert((*key).into(), Tag::Int(input.state));
                        }
                    }
                }
            }
        }
        Configure {
            dimension: self.dimension.clone(),
            x: VarInt(self.pos[0]),
            y: VarInt(self.pos[1]),
            z: VarInt(self.pos[2]),
            line: VarInt(self.line_sel.as_ref().map_or(0, |s| s.state)),
            config: encode(&c),
        }
    }

    fn layout(&mut self) {
        let [x, y] = self.origin;
        if let Some(s) = &mut self.source_sel {
            s.rect = [x + 61.0, y + 26.0, 135.0, 16.0];
        }
        if let Some(s) = &mut self.line_sel {
            s.rect = [x + 61.0, y + 105.0, 135.0, 16.0];
        }
        self.confirm.at = [x + W - 33.0, y + H - 24.0];
        for (r, row) in self.rows.iter_mut().enumerate() {
            let line_y = y + if r == 0 { 51.0 } else { 72.0 };
            for w in row {
                match w {
                    Widget::Text { field, x: wx, width, .. } => {
                        if let Some(f) = self.widgets.text_field_mut(*field) {
                            f.rect = [x + 60.0 + *wx + 5.0, line_y, *width - 9.0, 8.0];
                        }
                    }
                    Widget::Scroll { input, x: wx, width, .. } => {
                        input.rect = [x + 60.0 + *wx, line_y - 4.0, *width, 18.0];
                    }
                }
            }
        }
    }
}

fn origin(size: [f32; 2]) -> [f32; 2] {
    [((size[0] - W) / 2.0).floor() - 20.0, ((size[1] - H) / 2.0).floor()]
}

pub fn client_tick(host: &mut dyn ClientHost) {
    if INVALID.lock().unwrap().take().is_some() {
        let t = ui::lang("display_link.invalid");
        let _ = host.show_action_bar(t);
    }
    if let Some((dim, pos)) = OPEN.lock().unwrap().take()
        && host.mod_screen_open("create")
    {
        *UI.lock().unwrap() = Ui::new(&*host, dim, pos);
    }
    let close = std::mem::take(&mut *CLOSE.lock().unwrap());
    let mut guard = UI.lock().unwrap();
    if guard.is_some() && (close || host.mod_screen() != Some("create")) {
        let ui = guard.take().unwrap();
        drop(guard);
        let p = ui.configure();
        if let Some(token) = SEND.get() {
            let _ = token.send(host, &p);
        }
        if close {
            host.mod_screen_close("create");
        }
    }
}

fn tr(host: &dyn ClientHost, t: &Text) -> String {
    ui::plain(host, t)
}

/// `ModularGuiLine.renderWidgetBG`'s box behind a widget.
fn widget_box(draw: &mut dyn DrawContext, x: f32, y: f32, width: f32, speech: bool) {
    let a = textures::DATA_AREA;
    draw.sprite(a.sheet, [a.x, a.y, a.w, a.h], [x, y, width, 18.0], None);
    if speech {
        textures::DATA_AREA_SPEECH.draw(draw, [x - 3.0, y]);
    } else {
        textures::DATA_AREA_START.draw(draw, [x, y]);
    }
    textures::DATA_AREA_END.draw(draw, [x + width - 2.0, y]);
}

fn item_of(host: &dyn ClientHost, id: &str) -> Option<ItemStack> {
    let key = host.item_key(&mod_api::Identifier::parse(id).ok()?)?;
    ItemStack::new(key, 1)
}

/// The item a block shows (`getCloneItemStack`), a barrier for none.
fn block_icon(host: &dyn ClientHost, id: &str) -> Option<ItemStack> {
    let from_block = host.block_key(id).and_then(|b| host.block_item(b)).and_then(|k| ItemStack::new(k, 1));
    from_block.or_else(|| item_of(host, "minecraft:barrier"))
}

pub fn render(host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
    let mut guard = UI.lock().unwrap();
    let Some(ui) = guard.as_mut() else { return };
    if host.mod_screen() != Some("create") {
        return;
    }
    let draw: &mut dyn DrawContext = &mut *event.draw;
    let mouse = event.screen.mouse;
    let size = draw.size();
    ui.origin = origin(size);
    ui.layout();
    let [x, y] = ui.origin;
    draw.fill_gradient([0.0, 0.0, size[0], size[1]], 0xC010_1010, 0xD010_1010);
    textures::DATA_GATHERER.draw(draw, [x, y]);
    ui::title(draw, &tr(host, &ui::lang("display_link.title")), x, y + 4.0, W, Some(0xFF59_2324));
    if ui.sources.is_empty() {
        draw.text(&tr(host, &ui::lang("display_link.no_source")), [x + 65.0, y + 30.0], 0xFFD3_D3D3, true);
    } else {
        let name = ui.sources[ui.selected].name();
        draw.text(&tr(host, &name), [x + 65.0, y + 30.0], 0xFFFF_FFFF, true);
    }
    match ui.target {
        None => draw.text(&tr(host, &ui::lang("display_link.no_target")), [x + 65.0, y + 109.0], 0xFFD3_D3D3, true),
        Some(t) => {
            let line = ui.line_sel.as_ref().map_or(ui.line, |s| s.state);
            draw.text(&tr(host, &t.line_text(line)), [x + 65.0, y + 109.0], 0xFFFF_FFFF, true);
        }
    }
    if let Some(s) = block_icon(host, &ui.source_block) {
        draw.item_stack(&s, [x + 37.0, y + 26.0], 16.0);
    }
    if let Some(s) = block_icon(host, &ui.target_block) {
        draw.item_stack(&s, [x + 37.0, y + 105.0], 16.0);
    }
    // The settings rows.
    for (r, row) in ui.rows.iter().enumerate() {
        let by = y + if r == 0 { 46.0 } else { 67.0 };
        for (i, w) in row.iter().enumerate() {
            let (wx, width) = match w {
                Widget::Text { x: wx, width, .. } => (x + 60.0 + *wx, *width),
                Widget::Scroll { x: wx, width, .. } => (x + 60.0 + *wx, *width),
            };
            widget_box(draw, wx, by, width, i == 0);
        }
    }
    for row in &ui.rows {
        for w in row {
            if let Widget::Scroll { input, suffix, .. } = w {
                let label = format!("{}{suffix}", tr(host, &input.value_text()));
                draw.text(&label, [input.rect[0] + 5.0, input.rect[1] + 4.0], 0xFFFF_FFFF, true);
            }
        }
    }
    let _ = ui.widgets.draw(draw, host, mouse);
    ui.confirm.draw(draw, mouse, false);
    if let Some(stack) = item_of(host, link::BLOCK) {
        draw.item_stack(&stack, [x + W + 4.0, y + H - 52.0], 48.0);
    }
    // Tooltips.
    if ui::inside(mouse, [x + 37.0, y + 26.0, 16.0, 16.0]) {
        let ok = !ui.sources.is_empty();
        let name = block_name(host, &ui.source_block);
        ui::tooltip(
            draw,
            &[
                ui::lang("display_link.reading_from"),
                ui::colored(name, if ok { 0xF2C16D } else { 0xF68989 }, false),
                ui::lang("display_link.attached_side"),
                ui::colored(ui::lang("display_link.view_compatible"), 0xAAAAAA, false),
            ],
            mouse,
        );
        return;
    }
    if ui::inside(mouse, [x + 37.0, y + 105.0, 16.0, 16.0]) {
        let ok = ui.target.is_some();
        let name = block_name(host, &ui.target_block);
        ui::tooltip(
            draw,
            &[
                ui::lang("display_link.writing_to"),
                ui::colored(name, if ok { 0xF2C16D } else { 0xF68989 }, false),
                ui::lang("display_link.targeted_location"),
                ui::colored(ui::lang("display_link.view_compatible"), 0xAAAAAA, false),
            ],
            mouse,
        );
        return;
    }
    for s in [&ui.source_sel, &ui.line_sel].into_iter().flatten() {
        if s.hovered(mouse) {
            ui::tooltip(draw, &s.tooltip(), mouse);
            return;
        }
    }
    for row in &ui.rows {
        for w in row {
            match w {
                Widget::Scroll { input, .. } if input.hovered(mouse) => {
                    ui::tooltip(draw, &input.tooltip(), mouse);
                    return;
                }
                Widget::Text { field, tip, .. } => {
                    let Some(f) = ui.widgets.text_field(*field) else { continue };
                    let r = f.rect;
                    if ui::inside(mouse, [r[0] - 5.0, r[1] - 4.0, r[2] + 9.0, 18.0]) && ui.widgets.focused() != Some(*field) {
                        ui::tooltip(
                            draw,
                            &[ui::colored(ui::lang(tip), 0x5391E1, false), ui::colored(ui::lang("gui.schedule.lmb_edit"), 0x555555, true)],
                            mouse,
                        );
                        return;
                    }
                }
                _ => {}
            }
        }
    }
}

fn block_name(host: &dyn ClientHost, id: &str) -> Text {
    let (ns, path) = id.split_once(':').unwrap_or(("minecraft", id));
    let _ = host;
    Text::translate(format!("block.{ns}.{path}"), Vec::new())
}

pub fn mouse_pressed(host: &dyn ClientHost, event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
    if host.mod_screen() != Some("create") {
        return Flow::Continue;
    }
    let mut guard = UI.lock().unwrap();
    let Some(ui) = guard.as_mut() else { return Flow::Continue };
    let mouse = event.screen.mouse;
    let button = event.button as i32;
    if ui.confirm.clicked(mouse, button) {
        *CLOSE.lock().unwrap() = true;
    } else {
        let out = ui.widgets.mouse_pressed(host, mouse, button, host.modifiers().bits);
        if matches!(out, Outcome::Ignored) {
            // A click in a text input's box focuses it.
            let mut focus = None;
            for row in &ui.rows {
                for w in row {
                    if let Widget::Text { field, .. } = w
                        && let Some(f) = ui.widgets.text_field(*field)
                        && ui::inside(mouse, [f.rect[0] - 5.0, f.rect[1] - 4.0, f.rect[2] + 9.0, 18.0])
                    {
                        focus = Some(*field);
                    }
                }
            }
            ui.widgets.set_focus(host, focus);
        }
    }
    event.cancelled = true;
    Flow::Cancel
}

pub fn mouse_scrolled(host: &dyn ClientHost, event: &mut mod_api::ScreenMouseScrolledPreEvent<'_>) -> Flow {
    if host.mod_screen() != Some("create") {
        return Flow::Continue;
    }
    let mut guard = UI.lock().unwrap();
    let Some(ui) = guard.as_mut() else { return Flow::Continue };
    let mouse = event.screen.mouse;
    let delta = event.scroll[1] as f32;
    let shift = host.modifiers().shift();
    let mut reload = false;
    if let Some(s) = &mut ui.source_sel
        && s.scrolled(host, mouse, delta, shift)
    {
        ui.selected = s.state as usize;
        reload = true;
    }
    if let Some(s) = &mut ui.line_sel {
        s.scrolled(host, mouse, delta, shift);
    }
    for row in &mut ui.rows {
        for w in row {
            if let Widget::Scroll { input, .. } = w {
                input.scrolled(host, mouse, delta, shift);
            }
        }
    }
    if reload {
        ui.load_source(host);
    }
    event.cancelled = true;
    Flow::Cancel
}

pub fn key_pressed(host: &dyn ClientHost, event: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> Flow {
    if host.mod_screen() != Some("create") {
        return Flow::Continue;
    }
    let mut guard = UI.lock().unwrap();
    let Some(ui) = guard.as_mut() else { return Flow::Continue };
    if event.key == "key.keyboard.escape" {
        return Flow::Continue;
    }
    let out = ui.widgets.key_pressed(host, &event.key, event.modifiers);
    if matches!(out, Outcome::Ignored) {
        return Flow::Continue;
    }
    event.cancelled = true;
    Flow::Cancel
}

pub fn char_typed(host: &dyn ClientHost, event: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> Flow {
    if host.mod_screen() != Some("create") {
        return Flow::Continue;
    }
    let mut guard = UI.lock().unwrap();
    let Some(ui) = guard.as_mut() else { return Flow::Continue };
    let _ = ui.widgets.char_typed(host, event.c);
    event.cancelled = true;
    Flow::Cancel
}

pub fn is_open() -> bool {
    UI.lock().unwrap().is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_round_trip() {
        let mut c = Compound::new();
        c.insert("Id".into(), Tag::String("create:kinetic_stress".into()));
        c.insert("Label".into(), Tag::String("Stress: a=b".into()));
        c.insert("Mode".into(), Tag::Int(3));
        assert_eq!(decode(&encode(&c)), c);
    }
}
