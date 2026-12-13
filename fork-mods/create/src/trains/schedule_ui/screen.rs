//! `ScheduleScreen`: the schedule's cards (one per entry, with its instruction and condition
//! columns), the editor for one instruction or condition, the loop / reset / skip buttons, and
//! closing it sends the schedule (`ScheduleEditPacket`).
//!
//! Create's screen is a ghost-item container menu (`ScheduleMenu`). The port draws it as the mod's
//! own screen with Create's textures and layout. While the editor is open the player's items show
//! below it, packed in inventory order as the client reads them (the client has no slot numbers):
//! clicking one picks a ghost copy up, clicking a ghost slot then sets it (count 1), clicking a
//! ghost slot with nothing picked clears it, and shift-clicking an item puts it in the first free
//! slot (`GhostItemMenu.clicked`, `quickMoveStack`).

use std::sync::Mutex;

use mod_api::client::widgets::{Outcome, TextField, WidgetId, Widgets};
use mod_api::{ClientHost, Compound, DrawContext, Flow, ItemStack, Text};

use super::item;
use super::schedule::{self as sc, Entry, Icon, Input, Schedule};
use crate::fx;
use crate::ui::{self, IconButton, Label, ScrollInput, Tex, icons, textures as t};

const CARD_HEADER: f32 = 22.0;
const CARD_WIDTH: f32 = 195.0;
/// `drawString(.., -855314)`: a field's text.
const FIELD_TEXT: u32 = 0xFFF2_F2EE;
const FONT: u32 = 0xFF50_5050;

// --- Small pieces: a chaser, stretched sprites. ---

/// `LerpedFloat.linear()` chasing with `Chaser.EXP`.
#[derive(Clone, Copy, Debug, Default)]
struct Lerp {
    value: f32,
    target: f32,
    speed: f32,
}

impl Lerp {
    fn chase(&mut self, target: f32, speed: f32) {
        self.target = target;
        self.speed = speed;
    }

    /// `tickChaser`: EXP moves by (target − value) × speed, snapping when close.
    fn tick(&mut self) {
        let d = self.target - self.value;
        self.value = if d.abs() < 1.0 / 128.0 { self.target } else { self.value + d * self.speed };
    }
}

/// `UIRenderHelper.drawStretched`: a sheet piece stretched over a rectangle.
fn stretched(draw: &mut dyn DrawContext, tex: Tex, x: f32, y: f32, w: f32, h: f32) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    draw.sprite(tex.sheet, [tex.x, tex.y, tex.w, tex.h], [x, y, w, h], None);
}

/// A gradient from left to right (Create rotates a vertical gradient by −90°).
fn gradient_x(draw: &mut dyn DrawContext, rect: [f32; 4], left: u32, right: u32) {
    let steps = rect[2].max(1.0) as i32;
    let a = |c: u32| ((c >> 24) & 0xFF) as f32;
    for i in 0..steps {
        let f = (i as f32 + 0.5) / steps as f32;
        let alpha = (a(left) + (a(right) - a(left)) * f) as u32;
        draw.fill([rect[0] + i as f32, rect[1], 1.0, rect[3]], alpha << 24);
    }
}

fn text_of(host: &dyn ClientHost, t: &Text) -> String {
    ui::plain(host, t)
}

/// Draws a summary's icon at `at` (the item's 16x16 spot).
fn draw_icon(host: &dyn ClientHost, draw: &mut dyn DrawContext, icon: &Icon, at: [f32; 2], clock: Option<&Input>) {
    match icon {
        Icon::None => {}
        Icon::Item(id) => {
            if let Some(key) = mod_api::Identifier::parse(id).ok().and_then(|i| host.item_key(&i)) {
                draw.item(key, at, 16.0);
            }
        }
        Icon::Stack(nbt) => {
            if let Some(s) = ItemStack::from_nbt(host, nbt) {
                draw.item_stack(&s, at, 16.0);
            }
        }
        Icon::Clock => {
            // `TimeOfDayCondition.renderSpecialIcon`: the clock frame for the time.
            if let Some(c) = clock {
                let hour = sc::int(&c.data, "Hour");
                let minute = sc::int(&c.data, "Minute");
                let display = (hour + 12) % 24;
                let progress = (display as f32 * 60.0 + minute as f32) / 1440.0;
                let frame = ((progress * 64.0) as i32).clamp(0, 63);
                draw.sprite(&format!("minecraft:item/clock_{frame:02}"), [0.0, 0.0, 16.0, 16.0], [at[0], at[1], 16.0, 16.0], None);
            }
        }
    }
}

// --- The editor's widgets (`initConfigurationWidgets`, `ModularGuiLineBuilder`). ---

#[derive(Clone, Copy, Debug, PartialEq)]
enum Filter {
    None,
    /// `StringUtils.countMatches(s, '*') <= 3`.
    Stars,
    /// `addIntegerTextInput`: empty or a whole number.
    Integer,
}

impl Filter {
    fn ok(self, s: &str) -> bool {
        match self {
            Filter::None => true,
            Filter::Stars => s.matches('*').count() <= 3,
            Filter::Integer => s.is_empty() || s.parse::<i32>().is_ok(),
        }
    }
}

#[derive(Clone, Debug)]
enum Field {
    Text {
        key: &'static str,
        /// x and width in the line (the box).
        x: f32,
        w: f32,
        id: WidgetId,
        filter: Filter,
    },
    Scroll {
        key: &'static str,
        input: ScrollInput,
        label: Label,
        /// Steps without and with shift (`withStepFunction`), and what shift snaps to.
        step: i32,
        shift: i32,
        /// `format`: the option shown differently from its name (the threshold's operator).
        format: Option<fn(i32) -> String>,
        label_visible: bool,
    },
}

struct Line {
    fields: Vec<Field>,
    /// `customArea` boxes (x, width) in the line; none: one box per field.
    custom: Vec<(f32, f32)>,
}

fn options(prefix: Option<&str>, keys: &[&str]) -> Vec<Text> {
    keys.iter()
        .map(|k| match prefix {
            Some(p) => ui::lang(&format!("{p}.{k}")),
            None => ui::lang(k),
        })
        .collect()
}

/// `initConfigurationWidgets` for `field`, at the line's origin, then `loadValues`.
fn build_line(field: &Input, widgets: &mut Widgets, lx: f32, ly: f32) -> Line {
    let mut fields = Vec::new();
    let mut custom = Vec::new();
    let scroll = |fields: &mut Vec<Field>, key: &'static str, x: f32, w: f32, input: ScrollInput, step: i32, shift: i32| {
        let mut input = input;
        input.rect = [lx + x, ly - 4.0, w, 18.0];
        let label = Label::new([lx + x + 5.0, ly], "");
        fields.push(Field::Scroll { key, input, label, step, shift, format: None, label_visible: true });
    };
    let new = || ScrollInput::new([0.0; 4]);
    let sel = |o: Vec<Text>| ScrollInput::selection([0.0; 4], o);
    let mut text = |fields: &mut Vec<Field>, key: &'static str, x: f32, w: f32, filter: Filter| {
        let mut f = TextField::new([lx + x + 5.0, ly, w - 9.0, 8.0], 32);
        f.bordered = false;
        f.text_color = 0xFFFF_FFFF;
        let id = widgets.add_text_field(f);
        fields.push(Field::Text { key, x, w, id, filter });
    };
    match field.kind {
        "destination" | "package_retrieval" => text(&mut fields, "Text", 0.0, 121.0, Filter::Stars),
        "rename" => text(&mut fields, "Text", 0.0, 121.0, Filter::None),
        "throttle" => {
            let i = new().with_range(5, 101).titled(ui::lang("schedule.instruction.throttle_edit_box"));
            scroll(&mut fields, "Value", 0.0, 50.0, i, 5, 25);
            if let Some(Field::Scroll { label, .. }) = fields.last_mut() {
                label.suffix = "%".into();
            }
        }
        "delay" | "idle" => {
            let mut i = new().with_range(0, 121).titled(ui::lang("generic.duration"));
            i.shift_step = 15;
            scroll(&mut fields, "Value", 0.0, 31.0, i, 1, 15);
            let units: Vec<&str> = sc::TIME_UNITS.iter().map(|u| u.2).collect();
            let i = sel(options(None, &units)).titled(ui::lang("generic.timeUnit"));
            scroll(&mut fields, "TimeUnit", 36.0, 85.0, i, 1, 5);
        }
        "time_of_day" => {
            let mut h = new().with_range(0, 24).titled(ui::lang("generic.daytime.hour"));
            h.shift_step = 6;
            scroll(&mut fields, "Hour", 0.0, 16.0, h, 1, 6);
            let mut m = new().with_range(0, 60).titled(ui::lang("generic.daytime.minute"));
            m.shift_step = 15;
            scroll(&mut fields, "Minute", 18.0, 16.0, m, 1, 15);
            if let Some(Field::Scroll { label_visible, .. }) = fields.last_mut() {
                *label_visible = false;
            }
            let r = sel(options(Some("schedule.condition.time_of_day.rotation"), &sc::ROTATIONS))
                .titled(ui::lang("schedule.condition.time_of_day.rotation"));
            scroll(&mut fields, "Rotation", 52.0, 62.0, r, 1, 5);
            custom.push((0.0, 52.0));
            custom.push((52.0, 69.0));
        }
        "item_threshold" | "fluid_threshold" => {
            let ops: Vec<&str> = sc::OPS.iter().map(|o| o.1).collect();
            let i = sel(options(Some("schedule.condition.threshold"), &ops))
                .titled(sc::lang_args("schedule.condition.threshold.train_holds", vec![Text::literal("")]));
            scroll(&mut fields, "Operator", 0.0, 24.0, i, 1, 5);
            if let Some(Field::Scroll { format, .. }) = fields.last_mut() {
                *format = Some(|s| format!(" {}", sc::OPS[s.clamp(0, 2) as usize].0));
            }
            text(&mut fields, "Threshold", 29.0, 41.0, Filter::Integer);
            let measure = if field.kind == "item_threshold" {
                sel(vec![ui::lang("schedule.condition.threshold.items"), ui::lang("schedule.condition.threshold.stacks")])
                    .titled(ui::lang("schedule.condition.threshold.item_measure"))
            } else {
                let mut s = sel(vec![ui::lang("schedule.condition.threshold.buckets")]);
                s.title = None;
                s
            };
            scroll(&mut fields, "Measure", 71.0, 50.0, measure, 1, 5);
        }
        "redstone_link" => {
            let i = sel(options(Some("schedule.condition.redstone_link"), &["powered", "unpowered"]))
                .titled(ui::lang("schedule.condition.redstone_link.frequency_state"));
            scroll(&mut fields, "Inverted", 20.0, 101.0, i, 1, 5);
        }
        "player_count" => {
            let mut i = new().with_range(0, 21).titled(ui::lang("schedule.condition.player_count.players"));
            i.shift_step = 5;
            scroll(&mut fields, "Count", 0.0, 31.0, i, 1, 5);
            let i = sel(options(Some("schedule.condition.player_count"), &["exactly", "or_above"]))
                .titled(ui::lang("schedule.condition.player_count.condition"));
            scroll(&mut fields, "Exact", 36.0, 85.0, i, 1, 5);
        }
        _ => {}
    }
    // `loadValues`.
    for f in &mut fields {
        match f {
            Field::Text { key, id, .. } => {
                if let Some(tf) = widgets.text_field_mut(*id) {
                    let v: String = sc::string(&field.data, key).chars().take(32).collect();
                    tf.set_value(&v);
                }
            }
            Field::Scroll { key, input, .. } => input.set_state(sc::int(&field.data, key)),
        }
    }
    Line { fields, custom }
}

/// `saveValues`.
fn save_line(line: &Line, widgets: &Widgets, data: &mut Compound) {
    for f in &line.fields {
        match f {
            Field::Text { key, id, .. } => {
                let v = widgets.text_field(*id).map(|t| t.value().to_owned()).unwrap_or_default();
                data.insert((*key).into(), mod_api::Tag::String(v.as_str().into()));
            }
            Field::Scroll { key, input, .. } => {
                data.insert((*key).into(), mod_api::Tag::Int(input.state));
            }
        }
    }
}

// --- The screen's state. ---

/// Where the edited input goes when the editor closes (`onEditorClose`).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Target {
    Instruction(usize),
    NewEntry,
    Condition(usize, usize, usize),
    AppendCondition(usize, usize),
    NewColumn(usize),
}

struct Editor {
    target: Target,
    field: Input,
    type_input: ScrollInput,
    type_label: Label,
    confirm: IconButton,
    delete: Option<IconButton>,
    widgets: Widgets,
    line: Line,
    ghosts: [Option<ItemStack>; 2],
    /// Destination suggestions: the stations (name, distance) and the one chosen.
    stations: Option<Vec<(i32, String)>>,
    shown: Vec<String>,
    chosen: usize,
    last_query: Option<String>,
}

struct Ui {
    schedule: Schedule,
    holder: ItemStack,
    scroll: Lerp,
    hscroll: Vec<Lerp>,
    editor: Option<Editor>,
    origin: [f32; 2],
    picked: Option<usize>,
}

static UI: Mutex<Option<Ui>> = Mutex::new(None);
static OPEN: Mutex<Option<(Option<Compound>, ItemStack)>> = Mutex::new(None);
static CLOSE: Mutex<bool> = Mutex::new(false);

/// Asks the client tick to open the screen for the held schedule.
pub fn request_open(components: Option<Compound>, holder: ItemStack) {
    *OPEN.lock().unwrap() = Some((components, holder));
}

pub fn is_open() -> bool {
    UI.lock().unwrap().is_some()
}

fn new_ui(components: Option<&Compound>, holder: ItemStack) -> Ui {
    let schedule = Schedule::of_components(components).unwrap_or_default();
    let n = schedule.entries.len();
    Ui { schedule, holder, scroll: Lerp::default(), hscroll: vec![Lerp::default(); n], editor: None, origin: [0.0; 2], picked: None }
}

/// `init`'s reset of the per-entry scrolls (after entries change).
fn reinit(ui: &mut Ui) {
    ui.hscroll = vec![Lerp::default(); ui.schedule.entries.len()];
}

pub fn client_tick(host: &mut dyn ClientHost) {
    if let Some((components, holder)) = OPEN.lock().unwrap().take()
        && host.mod_screen_open("create")
    {
        *UI.lock().unwrap() = Some(new_ui(components.as_ref(), holder));
    }
    let close = std::mem::take(&mut *CLOSE.lock().unwrap());
    let mut guard = UI.lock().unwrap();
    let Some(ui) = guard.as_mut() else { return };
    let gone = host.mod_screen() != Some("create");
    if close || gone {
        let ui = guard.take().unwrap();
        drop(guard);
        // `removed`: the schedule goes to the server as it is (an open editor's changes don't).
        item::send_edit(host, &ui.schedule);
        if !gone {
            host.mod_screen_close("create");
        }
        return;
    }
    // `containerTick`.
    ui.scroll.tick();
    for l in &mut ui.hscroll {
        l.tick();
    }
    let n = ui.schedule.entries.len() as i32;
    ui.schedule.saved_progress = if n == 0 { 0 } else { ui.schedule.saved_progress.clamp(0, n - 1) };
    let player_at = host.local_player().and_then(|p| p.entity().position(&*host));
    let entries = ui.schedule.entries.clone();
    if let Some(ed) = ui.editor.as_mut() {
        if ed.stations.is_none() && ed.field.kind == "destination" {
            ed.stations = Some(viable_stations(&entries, ed.target, player_at));
        }
        update_suggestions(ed);
    }
}

/// `getViableStations`: the stations of graphs where the schedule's other destinations find a
/// match (all graphs if none do), each name once, with its distance to the player.
fn viable_stations(entries: &[Entry], target: Target, at: Option<[f64; 3]>) -> Vec<(i32, String)> {
    let all = item::known_stations();
    let mut graphs: Vec<String> = Vec::new();
    for s in &all {
        if !graphs.contains(&s.graph) {
            graphs.push(s.graph.clone());
        }
    }
    let mut viable = graphs.clone();
    for (i, e) in entries.iter().enumerate() {
        if e.instruction.kind != "destination" || target == Target::Instruction(i) {
            continue;
        }
        let filter = e.instruction.text();
        // `getFilterForRegex().isBlank()`: a blank filter's pattern is "^$", never blank.
        viable.retain(|g| all.iter().any(|s| &s.graph == g && sc::glob_matches(&filter, &s.name)));
    }
    if viable.is_empty() {
        viable = graphs;
    }
    let at = at.unwrap_or([0.0; 3]);
    let mut seen = Vec::new();
    let mut out = Vec::new();
    for s in all.iter().filter(|s| viable.contains(&s.graph)) {
        if seen.contains(&s.name) {
            continue;
        }
        seen.push(s.name.clone());
        let d = [s.pos[0] as f64 + 0.5 - at[0], s.pos[1] as f64 - at[1], s.pos[2] as f64 + 0.5 - at[2]];
        let dist = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() as i32;
        out.push((dist, s.name.clone()));
    }
    out
}

/// `DestinationSuggestions.updateCommandInfo`: names starting with the typed text (not equal to
/// it), nearest first, while the box is focused.
fn update_suggestions(ed: &mut Editor) {
    let Some(stations) = &ed.stations else { return };
    let Some(Field::Text { id, .. }) = ed.line.fields.first() else { return };
    let focused = ed.widgets.focused() == Some(*id);
    if !focused {
        ed.shown.clear();
        ed.last_query = None;
        return;
    }
    let value = ed.widgets.text_field(*id).map(|t| t.value().to_owned()).unwrap_or_default();
    if ed.last_query.as_deref() == Some(value.as_str()) {
        return;
    }
    let lower = value.to_lowercase();
    let mut list: Vec<&(i32, String)> = stations.iter().filter(|(_, n)| *n != value && n.to_lowercase().starts_with(&lower)).collect();
    list.sort_by_key(|(d, _)| *d);
    ed.shown = list.into_iter().map(|(_, n)| n.clone()).collect();
    ed.chosen = 0;
    ed.last_query = Some(value);
}

fn origin(size: [f32; 2]) -> [f32; 2] {
    [((size[0] - t::SCHEDULE.w) / 2.0).floor(), ((size[1] - t::SCHEDULE.h) / 2.0).floor()]
}

struct Buttons {
    confirm: IconButton,
    cyclic: IconButton,
    reset: IconButton,
    skip: IconButton,
}

fn buttons(ui: &Ui) -> Buttons {
    let [l, tp] = ui.origin;
    let s = &ui.schedule;
    let editing = ui.editor.is_some();
    let mut confirm = IconButton::new([l + t::SCHEDULE.w - 42.0, tp + t::SCHEDULE.h - 30.0], icons::I_CONFIRM);
    let mut cyclic = IconButton::new([l + 21.0, tp + 196.0], icons::I_REFRESH);
    cyclic.green = s.cyclic;
    cyclic.tooltip = vec![
        ui::lang("schedule.loop"),
        if s.cyclic {
            sc::colored(ui::lang("gui.schematicannon.optionEnabled"), sc::DARK_GREEN)
        } else {
            sc::colored(ui::lang("gui.schematicannon.optionDisabled"), sc::RED)
        },
        sc::colored(ui::lang("schedule.loop1"), sc::GRAY),
        sc::colored(ui::lang("schedule.loop2"), sc::GRAY),
    ];
    let mut reset = IconButton::new([l + 45.0, tp + 196.0], icons::I_PRIORITY_VERY_HIGH);
    reset.active = s.saved_progress > 0;
    reset.tooltip = vec![ui::lang("schedule.reset")];
    let mut skip = IconButton::new([l + 63.0, tp + 196.0], icons::I_PRIORITY_LOW);
    skip.active = s.entries.len() > 1;
    skip.tooltip = vec![ui::lang("schedule.skip")];
    for b in [&mut confirm, &mut cyclic, &mut reset, &mut skip] {
        b.visible = !editing;
    }
    Buttons { confirm, cyclic, reset, skip }
}

/// `startEditing`.
fn start_editing(ui: &mut Ui, field: Input, target: Target, allow_delete: bool) {
    let [l, tp] = ui.origin;
    let types: &[&str] = if field.is_instruction() { &sc::INSTRUCTION_TYPES } else { &sc::CONDITION_TYPES };
    let ty = if field.is_instruction() { "instruction" } else { "condition" };
    let opts: Vec<Text> = types.iter().map(|k| Text::translate(format!("create.schedule.{ty}.{k}"), Vec::new())).collect();
    let mut type_input = ScrollInput::selection([l + 56.0, tp + 65.0, 143.0, 16.0], opts)
        .titled(ui::lang(if field.is_instruction() { "schedule.instruction_type" } else { "schedule.condition_type" }));
    type_input.set_state(types.iter().position(|k| *k == field.kind).unwrap_or(0) as i32);
    let mut ed = Editor {
        target,
        type_label: Label::new([l + 59.0, tp + 69.0], ""),
        confirm: IconButton::new([l + 56.0 + 168.0, tp + 65.0 + 22.0], icons::I_CONFIRM),
        delete: allow_delete.then(|| IconButton::new([l + 56.0 - 45.0, tp + 65.0 + 22.0], icons::I_TRASH)),
        type_input,
        widgets: Widgets::new(),
        line: Line { fields: Vec::new(), custom: Vec::new() },
        ghosts: [None, None],
        stations: None,
        shown: Vec::new(),
        chosen: 0,
        last_query: None,
        field,
    };
    ed.line = build_line(&ed.field, &mut ed.widgets, l + 77.0, tp + 92.0);
    ui.picked = None;
    ui.editor = Some(ed);
}

/// The ghost slots start with the edited input's items (`field.getItem(i)`).
fn load_ghosts(host: &dyn ClientHost, ed: &mut Editor) {
    for i in 0..2 {
        ed.ghosts[i] = if i < ed.field.slots_targeted() { ed.field.item(i).and_then(|c| ItemStack::from_nbt(host, &c)) } else { None };
    }
}

/// `updateEditorSubwidgets` after the type changed: a new input of that kind.
fn change_type(ui: &mut Ui) {
    let [l, tp] = ui.origin;
    let Some(ed) = ui.editor.as_mut() else { return };
    let types: &[&str] = if ed.field.is_instruction() { &sc::INSTRUCTION_TYPES } else { &sc::CONDITION_TYPES };
    let kind = types[ed.type_input.state.clamp(0, types.len() as i32 - 1) as usize];
    if kind == ed.field.kind {
        return;
    }
    ed.field = if ed.field.is_instruction() { Input::instruction(kind) } else { Input::condition(kind) };
    ed.widgets = Widgets::new();
    ed.line = build_line(&ed.field, &mut ed.widgets, l + 77.0, tp + 92.0);
    ed.stations = None;
    ed.shown.clear();
    ed.last_query = None;
}

/// `onEditorClose(confirmed)` then `stopEditing` (the line's values and ghost items saved).
fn stop_editing(host: &dyn ClientHost, ui: &mut Ui, confirmed: bool) {
    let Some(mut ed) = ui.editor.take() else { return };
    for i in 0..ed.field.slots_targeted() {
        let nbt = ed.ghosts[i].as_ref().and_then(|s| s.to_nbt(host));
        ed.field.set_item(i, nbt);
    }
    save_line(&ed.line, &ed.widgets, &mut ed.field.data);
    // `getSummary` → `getThreshold` writes a bad number back as "0".
    if matches!(ed.field.kind, "item_threshold" | "fluid_threshold") {
        let _ = ed.field.threshold();
    }
    let entries = &mut ui.schedule.entries;
    match ed.target {
        Target::Instruction(i) => {
            if confirmed && let Some(e) = entries.get_mut(i) {
                e.instruction = ed.field;
            }
        }
        Target::NewEntry => {
            if confirmed {
                entries.push(Entry { instruction: ed.field, conditions: vec![vec![Input::condition("delay")]] });
            }
        }
        Target::Condition(e, c, r) => {
            if let Some(cols) = entries.get_mut(e).map(|e| &mut e.conditions)
                && c < cols.len()
                && r < cols[c].len()
            {
                cols[c].remove(r);
                if confirmed {
                    cols[c].insert(r, ed.field);
                } else if cols[c].is_empty() {
                    cols.remove(c);
                }
            }
        }
        Target::AppendCondition(e, c) => {
            if confirmed && let Some(col) = entries.get_mut(e).and_then(|e| e.conditions.get_mut(c)) {
                col.push(ed.field);
            }
        }
        Target::NewColumn(e) => {
            if confirmed && let Some(entry) = entries.get_mut(e) {
                entry.conditions.push(vec![ed.field]);
            }
        }
    }
    ui.picked = None;
    reinit(ui);
}

// --- Layout helpers (`getFieldSize`, column widths, scrolls). ---

fn field_size(host: &dyn ClientHost, min: f32, input: &Input) -> f32 {
    let (icon, text) = input.summary();
    let has_item = !icon.is_none();
    (tw(host, &text_of(host, &text)) + if has_item { 20.0 } else { 0.0 } + 16.0).max(min)
}

fn column_width(host: &dyn ClientHost, col: &[Input]) -> f32 {
    col.iter().map(|c| field_size(host, 32.0, c)).fold(0.0, f32::max)
}

fn card_height(e: &Entry) -> f32 {
    CARD_HEADER + if e.instruction.supports_conditions() { 24.0 + e.max_rows() as f32 * 18.0 } else { 4.0 }
}

fn area_scrollable(host: &dyn ClientHost, e: &Entry) -> bool {
    let mut x = 26.0;
    for col in &e.conditions {
        x += column_width(host, col) + 10.0;
    }
    x + 16.0 > 169.0
}

fn condition_scroll(host: &dyn ClientHost, e: &Entry, index: f32) -> f32 {
    let mut off = 0.0;
    let mut idx = index;
    for col in &e.conditions {
        let part = idx.min(1.0);
        off += (column_width(host, col) + 10.0) * part;
        idx -= part;
    }
    off
}

/// `renderInput`: the field's frame, icon and text; returns its width.
#[allow(clippy::too_many_arguments)]
fn render_input(host: &dyn ClientHost, draw: &mut dyn DrawContext, input: &Input, x: f32, y: f32, clean: bool, min: f32) -> f32 {
    let (icon, text) = input.summary();
    let has_item = !icon.is_none();
    let size = field_size(host, min, input).min(150.0);
    stretched(draw, t::SCHEDULE_CONDITION_MIDDLE, x, y, size, 16.0);
    if clean {
        t::SCHEDULE_CONDITION_LEFT_CLEAN.draw(draw, [x, y]);
    } else {
        t::SCHEDULE_CONDITION_LEFT.draw(draw, [x - 3.0, y]);
    }
    t::SCHEDULE_CONDITION_RIGHT.draw(draw, [x + size - 2.0, y]);
    if has_item {
        t::SCHEDULE_CONDITION_ITEM.draw(draw, [x + 3.0, y]);
        draw_icon(host, draw, &icon, [x + 4.0, y], Some(input));
    }
    let mut s = text_of(host, &text);
    while draw.text_width(&s) > 120.0 && !s.is_empty() {
        s.pop();
    }
    draw.text(&s, [x + if has_item { 28.0 } else { 8.0 }, y + 4.0], FIELD_TEXT, true);
    size
}

// --- Drawing. ---

pub fn render(host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
    let mut guard = UI.lock().unwrap();
    let Some(ui) = guard.as_mut() else { return };
    if host.mod_screen() != Some("create") {
        return;
    }
    let draw = &mut *event.draw;
    let mouse = event.screen.mouse;
    let size = draw.size();
    draw.fill_gradient([0.0, 0.0, size[0], size[1]], 0xC010_1010, 0xD010_1010);
    ui.origin = origin(size);
    let [l, tp] = ui.origin;
    // `renderBg`.
    t::SCHEDULE.draw(draw, [l, tp]);
    let title = text_of(host, &Text::translate("item.create.schedule", Vec::new()));
    let center = l + ((t::SCHEDULE.w - 8.0) / 2.0).floor();
    draw.text(&title, [center - (draw.text_width(&title) / 2.0).floor(), tp + 4.0], FONT, false);
    render_schedule(host, draw, ui);
    let b = buttons(ui);
    for btn in [&b.confirm, &b.cyclic, &b.reset, &b.skip] {
        btn.draw(draw, mouse, false);
    }
    let mut tooltip: Option<Vec<Text>> = None;
    if let Some(ed) = ui.editor.as_mut() {
        draw.fill_gradient([0.0, 0.0, size[0], size[1]], 0xC010_1010, 0xD010_1010);
        t::SCHEDULE_EDITOR.draw(draw, [l - 2.0, tp + 40.0]);
        t::PLAYER_INVENTORY.draw(draw, [l + 38.0, tp + 122.0]);
        let inv = text_of(host, &Text::translate("container.inventory", Vec::new()));
        draw.text(&inv, [l + 46.0, tp + 128.0], FONT, false);
        let head = text_of(host, &ui::lang(if ed.field.is_instruction() { "schedule.instruction.editor" } else { "schedule.condition.editor" }));
        draw.text(&head, [center - (draw.text_width(&head) / 2.0).floor(), tp + 44.0], FONT, false);
        let slots = ed.field.slots_targeted();
        for i in 0..slots {
            t::SCHEDULE_EDITOR_ADDITIONAL_SLOT.draw(draw, [l + 53.0 + 20.0 * i as f32, tp + 87.0]);
        }
        if slots == 0 {
            let (mut icon, _) = ed.field.summary();
            if icon.is_none() {
                icon = ed.field.second_line_icon();
            }
            if icon.is_none() {
                t::SCHEDULE_EDITOR_INACTIVE_SLOT.draw(draw, [l + 53.0, tp + 87.0]);
            } else {
                draw_icon(host, draw, &icon, [l + 54.0, tp + 88.0], Some(&ed.field));
            }
        }
        // The line's boxes (`renderWidgetBG`), then its widgets.
        let lx = l + 77.0;
        let by = tp + 87.0;
        let boxes: Vec<(f32, f32)> = if ed.line.custom.is_empty() {
            ed.line
                .fields
                .iter()
                .map(|f| match f {
                    Field::Text { x, w, .. } => (lx + x, *w),
                    Field::Scroll { input, .. } => (input.rect[0], input.rect[2]),
                })
                .collect()
        } else {
            ed.line.custom.iter().map(|(x, w)| (lx + x, *w)).collect()
        };
        for (i, (x, w)) in boxes.iter().enumerate() {
            stretched(draw, t::DATA_AREA, *x, by, *w, 18.0);
            if i == 0 {
                t::DATA_AREA_SPEECH.draw(draw, [x - 3.0, by]);
            } else {
                t::DATA_AREA_START.draw(draw, [*x, by]);
            }
            t::DATA_AREA_END.draw(draw, [x + w - 2.0, by]);
        }
        let hour_minute = (sc::int(&ed.field.data, "Hour"), sc::int(&ed.field.data, "Minute"));
        let mut hm = hour_minute;
        for f in &ed.line.fields {
            if let Field::Scroll { key, input, .. } = f {
                match *key {
                    "Hour" => hm.0 = input.state,
                    "Minute" => hm.1 = input.state,
                    _ => {}
                }
            }
        }
        for f in &mut ed.line.fields {
            if let Field::Scroll { key, input, label, format, label_visible, .. } = f {
                if !*label_visible {
                    continue;
                }
                label.text = if *key == "Hour" {
                    // `TimeOfDayCondition`: the hour's label shows the whole time.
                    text_of(host, &ed.field.digital(hm.0, hm.1, true))
                } else if let Some(fmt) = format {
                    fmt(input.state)
                } else {
                    text_of(host, &input.value_text())
                };
                label.draw(draw);
                if input.hovered(mouse) {
                    tooltip = Some(input.tooltip());
                }
            }
        }
        let _ = ed.widgets.draw(draw, host, mouse);
        // The type selector and its label.
        let opt = ed.type_input.value_text();
        ed.type_label.text = text_of(host, &opt);
        ed.type_label.draw(draw);
        if ed.type_input.hovered(mouse) {
            tooltip = Some(ed.type_input.tooltip());
        }
        ed.confirm.draw(draw, mouse, false);
        if let Some(d) = &ed.delete {
            d.draw(draw, mouse, false);
        }
        // Ghost slots and the player's items.
        for i in 0..slots {
            let at = [l + 54.0 + 20.0 * i as f32, tp + 88.0];
            let hover = ui::ghost_slot(draw, ed.ghosts[i].as_ref(), at, mouse, None);
            if hover {
                tooltip = match &ed.ghosts[i] {
                    Some(s) => Some(vec![s.display_name(host).unwrap_or_else(|| Text::literal(""))]),
                    None => Some(ed.field.second_line_tooltip(i)),
                };
            }
        }
        if slots == 0 && ui::inside(mouse, [l + 53.0, tp + 87.0, 18.0, 18.0]) {
            let lines = ed.field.second_line_tooltip(0);
            if !lines.is_empty() {
                tooltip = Some(lines);
            }
        }
        let items = inventory(host);
        for (i, s) in items.iter().enumerate().take(36) {
            let at = ui::player_slot([l + 38.0, tp + 122.0], i);
            draw.item_stack(s, at, 16.0);
            draw.gui_draw_item_with(s, at, None);
            if ui.picked == Some(i) {
                draw.fill([at[0], at[1], 16.0, 16.0], 0x6040_A0FF);
            }
            if ui::inside(mouse, [at[0], at[1], 16.0, 16.0]) {
                draw.fill([at[0], at[1], 16.0, 16.0], 0x80FF_FFFF);
                tooltip = s.display_name(host).map(|n| vec![n]);
            }
        }
        // Destination suggestions (`DestinationSuggestions`, 7 lines).
        if !ed.shown.is_empty()
            && let Some(Field::Text { id, .. }) = ed.line.fields.first()
            && let Some(tf) = ed.widgets.text_field(*id)
        {
            let width = ed.shown.iter().map(|s| draw.text_width(s)).fold(0.0, f32::max);
            let x = tf.rect[0];
            let y = 72.0 + tp + 33.0;
            let first = ed.chosen.saturating_sub(6);
            for (row, name) in ed.shown.iter().enumerate().skip(first).take(7) {
                let ry = y + 12.0 * (row - first) as f32;
                draw.fill([x - 1.0, ry, width + 1.0, 12.0], 0xEE30_3030);
                let selected = row == ed.chosen || ui::inside(mouse, [x - 1.0, ry, width + 1.0, 12.0]);
                draw.text(name, [x, ry + 2.0], if selected { 0xFFFF_FF00 } else { 0xFFAA_AAAA }, true);
            }
        }
        if let Some(p) = ui.picked.and_then(|i| items.get(i)) {
            draw.item_stack(p, [mouse[0] - 8.0, mouse[1] - 8.0], 16.0);
        }
    } else {
        for btn in [&b.cyclic, &b.reset, &b.skip] {
            if btn.hovered(mouse) && !btn.tooltip.is_empty() {
                tooltip = Some(btn.tooltip.clone());
            }
        }
    }
    // `renderForeground`: the schedule item, three times as large, beside the window.
    draw.item_stack(&ui.holder, [l + t::SCHEDULE.w, tp + t::SCHEDULE.h - 56.0], 48.0);
    if ui.editor.is_none()
        && let Some((lines, _)) = action(host, ui, mouse, None)
    {
        tooltip = Some(lines);
    }
    if let Some(lines) = tooltip {
        ui::tooltip(draw, &lines, mouse);
    }
}

fn inventory(host: &dyn ClientHost) -> Vec<ItemStack> {
    host.local_player().and_then(|p| p.inventory(host)).unwrap_or_default()
}

/// `renderSchedule`.
fn render_schedule(host: &dyn ClientHost, draw: &mut dyn DrawContext, ui: &Ui) {
    let [l, tp] = ui.origin;
    stretched(draw, t::SCHEDULE_STRIP_DARK, l + 33.0, tp + 16.0, 3.0, 173.0);
    let mut y_off = 25.0;
    let entries = &ui.schedule.entries;
    let scroll = -ui.scroll.value;
    let outer = [l + 16.0, tp + 16.0, 220.0, 173.0];
    let _ = draw.push_clip(outer);
    for i in 0..=entries.len() {
        if ui.schedule.saved_progress == i as i32 && !entries.is_empty() {
            let expected = scroll + tp + y_off + 4.0;
            let actual = expected.clamp(tp + 18.0, tp + 170.0);
            let tex = if expected == actual { t::SCHEDULE_POINTER } else { t::SCHEDULE_POINTER_OFFSCREEN };
            tex.draw(draw, [l, actual]);
        }
        if i == 0 || entries.is_empty() {
            stretched(draw, t::SCHEDULE_STRIP_LIGHT, l + 33.0, tp + 16.0 + scroll, 3.0, 10.0);
        }
        if i == entries.len() {
            if i > 0 {
                y_off += 9.0;
            }
            t::SCHEDULE_STRIP_END.draw(draw, [l + 29.0, tp + y_off + scroll]);
            t::SCHEDULE_CARD_NEW.draw(draw, [l + 43.0, tp + y_off + scroll]);
            break;
        }
        let e = &entries[i];
        let card_y = y_off;
        let h = render_entry(host, draw, ui, i, tp + y_off + scroll);
        y_off += h;
        if i + 1 < entries.len() {
            t::SCHEDULE_STRIP_DOTTED.draw(draw, [l + 29.0, tp + y_off - 3.0 + scroll]);
            y_off += 10.0;
        }
        if e.instruction.supports_conditions() {
            let mut hh = h - 26.0;
            let mut y1 = card_y + 24.0 + scroll;
            let y2 = y1 + hh;
            if y2 > 189.0 {
                hh -= y2 - 189.0;
            }
            if y1 < 16.0 {
                let c = 16.0 - y1;
                y1 += c;
                hh -= c;
            }
            let _ = y1;
            if hh > 0.0 {
                let _ = draw.pop_clip();
                let _ = draw.push_clip([l + 43.0, tp + 16.0, 161.0, 173.0]);
                render_conditions(host, draw, ui, i, tp + card_y + scroll, h);
                let _ = draw.pop_clip();
                let _ = draw.push_clip(outer);
                if area_scrollable(host, e) {
                    let center = ((h - 8.0 + 22.0) / 2.0).floor();
                    let target = ui.hscroll.get(i).map(|s| s.target).unwrap_or(0.0);
                    if target != 0.0 {
                        t::SCHEDULE_SCROLL_LEFT.draw(draw, [l + 40.0, tp + card_y + center + scroll]);
                    }
                    if target != e.conditions.len() as f32 - 1.0 {
                        t::SCHEDULE_SCROLL_RIGHT.draw(draw, [l + 203.0, tp + card_y + center + scroll]);
                    }
                }
            }
        }
    }
    let _ = draw.pop_clip();
    draw.fill_gradient([l + 16.0, tp + 16.0, 220.0, 10.0], 0x7700_0000, 0);
    draw.fill_gradient([l + 16.0, tp + 179.0, 220.0, 10.0], 0, 0x7700_0000);
}

/// `renderScheduleEntry`: the card at screen y `y`; returns its height.
fn render_entry(host: &dyn ClientHost, draw: &mut dyn DrawContext, ui: &Ui, i: usize, y: f32) -> f32 {
    let e = &ui.schedule.entries[i];
    let x = ui.origin[0] + 25.0;
    let w = CARD_WIDTH;
    let h = card_height(e);
    let supports = e.instruction.supports_conditions();
    let (light, medium, dark) = (t::SCHEDULE_CARD_LIGHT, t::SCHEDULE_CARD_MEDIUM, t::SCHEDULE_CARD_DARK);
    stretched(draw, light, x, y + 1.0, w, h - 2.0);
    stretched(draw, light, x + 1.0, y, w - 2.0, h);
    stretched(draw, dark, x + 1.0, y + 1.0, w - 2.0, h - 2.0);
    stretched(draw, medium, x + 2.0, y + 2.0, w - 4.0, h - 4.0);
    stretched(draw, if supports { light } else { medium }, x + 2.0, y + 2.0, w - 4.0, CARD_HEADER);
    t::SCHEDULE_CARD_REMOVE.draw(draw, [x + w - 14.0, y + 2.0]);
    t::SCHEDULE_CARD_DUPLICATE.draw(draw, [x + w - 14.0, y + h - 14.0]);
    if i > 0 {
        t::SCHEDULE_CARD_MOVE_UP.draw(draw, [x + w, y + CARD_HEADER - 14.0]);
    }
    if i + 1 < ui.schedule.entries.len() {
        t::SCHEDULE_CARD_MOVE_DOWN.draw(draw, [x + w, y + CARD_HEADER]);
    }
    stretched(draw, t::SCHEDULE_STRIP_LIGHT, x + 8.0, y, 3.0, h + 10.0);
    (if supports { t::SCHEDULE_STRIP_TRAVEL } else { t::SCHEDULE_STRIP_ACTION }).draw(draw, [x + 4.0, y + 6.0]);
    if supports {
        t::SCHEDULE_STRIP_WAIT.draw(draw, [x + 4.0, y + 28.0]);
    }
    render_input(host, draw, &e.instruction, x + 26.0, y + 5.0, false, 100.0);
    h
}

/// `renderScheduleConditions`: the columns at card y `y`.
fn render_conditions(host: &dyn ClientHost, draw: &mut dyn DrawContext, ui: &Ui, i: usize, y: f32, card_h: f32) {
    let e = &ui.schedule.entries[i];
    let x0 = ui.origin[0] + 25.0;
    let off = condition_scroll(host, e, ui.hscroll.get(i).map(|s| s.value).unwrap_or(0.0));
    let mut x = 26.0;
    for col in &e.conditions {
        let w = column_width(host, col);
        for (row, c) in col.iter().enumerate() {
            render_input(host, draw, c, x0 + x - off, y + 29.0 + row as f32 * 18.0, row != 0, w);
        }
        t::SCHEDULE_CONDITION_APPEND.draw(draw, [x0 + x - off + ((w - 10.0) / 2.0).floor(), y + 29.0 + col.len() as f32 * 18.0]);
        x += w + 10.0;
    }
    t::SCHEDULE_CONDITION_NEW.draw(draw, [x0 + x - 3.0 - off, y + 29.0]);
    if x + 16.0 > CARD_WIDTH - 26.0 {
        let top = y + 2.0 + CARD_HEADER;
        let hh = card_h - 4.0 - CARD_HEADER;
        gradient_x(draw, [x0 + 18.0, top, 10.0, hh], 0x4400_0000, 0);
        gradient_x(draw, [x0 + CARD_WIDTH - 26.0, top, 10.0, hh], 0, 0x4400_0000);
    }
}

// --- Clicks and hovers (`action`). ---

/// What a click on the schedule does.
enum Act {
    Edit(Input, Target, bool),
    Remove(usize),
    Duplicate(usize),
    Move(usize, bool),
    Scroll(usize, f32),
    DeleteCondition(usize, usize, usize),
    Nothing,
}

/// `action`: the hovered part's tooltip, and what a click (`button`: 0 left, 1 right) does.
fn action(host: &dyn ClientHost, ui: &Ui, mouse: [f32; 2], button: Option<i32>) -> Option<(Vec<Text>, Act)> {
    let [l, tp] = ui.origin;
    let mx = mouse[0] as i32;
    let my = mouse[1] as i32;
    let mut x = mx - l as i32 - 25;
    let mut y = my - tp as i32 - 25;
    if !(0..205).contains(&x) || !(0..173).contains(&y) {
        return None;
    }
    y = (y as f32 + ui.scroll.value) as i32;
    let click_to_edit = ui::colored(ui::lang("gui.schedule.lmb_edit"), sc::DARK_GRAY, true);
    let rclick_delete = ui::colored(ui::lang("gui.schedule.rmb_remove"), sc::DARK_GRAY, true);
    let empty = Text::literal("");
    let entries = &ui.schedule.entries;
    let left = button == Some(0);
    for (i, entry) in entries.iter().enumerate() {
        let h = card_height(entry) as i32;
        if y < h + 5 {
            let fs = field_size(host, 100.0, &entry.instruction) as i32;
            if x > 25 && x <= 25 + fs && y > 4 && y <= 20 {
                let mut lines = entry.instruction.title();
                lines.push(empty.clone());
                lines.push(click_to_edit.clone());
                let act = if left { Act::Edit(entry.instruction.clone(), Target::Instruction(i), false) } else { Act::Nothing };
                return Some((lines, act));
            }
            if x > 180 && x <= 192 {
                if y > 0 && y <= 14 {
                    return Some((vec![ui::lang("gui.schedule.remove_entry")], if left { Act::Remove(i) } else { Act::Nothing }));
                }
                if y > h - 14 {
                    return Some((vec![ui::lang("gui.schedule.duplicate")], if left { Act::Duplicate(i) } else { Act::Nothing }));
                }
            }
            if x > 194 {
                if y > 7 && y <= 20 && i > 0 {
                    return Some((vec![ui::lang("gui.schedule.move_up")], if left { Act::Move(i, true) } else { Act::Nothing }));
                }
                if y > 20 && y <= 33 && i + 1 < entries.len() {
                    return Some((vec![ui::lang("gui.schedule.move_down")], if left { Act::Move(i, false) } else { Act::Nothing }));
                }
            }
            let center = (h - 8 + 22) / 2;
            if y > center - 1 && y <= center + 7 && area_scrollable(host, entry) {
                let target = ui.hscroll.get(i).map(|s| s.target).unwrap_or(0.0);
                if x > 12 && x <= 19 && target != 0.0 {
                    return Some((Vec::new(), if left { Act::Scroll(i, target - 1.0) } else { Act::Nothing }));
                }
                if x > 177 && x <= 184 && target != entry.conditions.len() as f32 - 1.0 {
                    return Some((Vec::new(), if left { Act::Scroll(i, target + 1.0) } else { Act::Nothing }));
                }
            }
            x -= 18;
            y -= 28;
            if x >= 0 && y >= 0 && x <= 160 {
                let scroll = condition_scroll(host, entry, ui.hscroll.get(i).map(|s| s.value).unwrap_or(0.0));
                let mut x = (x as f32 + (scroll - 8.0)) as i32;
                let cols = &entry.conditions;
                for (j, col) in cols.iter().enumerate() {
                    if x < 0 {
                        return None;
                    }
                    let w = column_width(host, col) as i32;
                    if x < w {
                        let row = y / 18;
                        if row >= 0 && (row as usize) < col.len() {
                            let row = row as usize;
                            let can_remove = col.len() > 1 || cols.len() > 1;
                            let mut lines = vec![sc::colored(ui::lang("schedule.condition_type"), sc::GRAY)];
                            lines.extend(col[row].title());
                            lines.push(empty.clone());
                            lines.push(click_to_edit.clone());
                            if can_remove {
                                lines.push(rclick_delete.clone());
                            }
                            let act = match button {
                                Some(1) if can_remove => Act::DeleteCondition(i, j, row),
                                Some(0) => Act::Edit(col[row].clone(), Target::Condition(i, j, row), can_remove),
                                _ => Act::Nothing,
                            };
                            return Some((lines, act));
                        }
                        let n = col.len() as i32;
                        if y > 18 * n && y <= 18 * n + 10 && x >= w / 2 - 5 && x < w / 2 + 5 {
                            let act = if left { Act::Edit(Input::condition("delay"), Target::AppendCondition(i, j), true) } else { Act::Nothing };
                            return Some((vec![ui::lang("gui.schedule.add_condition")], act));
                        }
                        return None;
                    }
                    x -= w + 10;
                }
                if x >= 0 && x <= 15 && y <= 20 {
                    let act = if left { Act::Edit(Input::condition("delay"), Target::NewColumn(i), true) } else { Act::Nothing };
                    return Some((vec![ui::lang("gui.schedule.alternative_condition")], act));
                }
                return None;
            }
            return None;
        }
        y -= h + 10;
        if y < 0 {
            return None;
        }
    }
    if (18..=33).contains(&x) && y <= 14 {
        let act = if left { Act::Edit(Input::instruction("destination"), Target::NewEntry, true) } else { Act::Nothing };
        return Some((vec![ui::lang("gui.schedule.add_entry")], act));
    }
    None
}

fn apply(host: &dyn ClientHost, ui: &mut Ui, act: Act) {
    let entries = &mut ui.schedule.entries;
    match act {
        Act::Edit(field, target, allow_delete) => {
            start_editing(ui, field, target, allow_delete);
            if let Some(ed) = ui.editor.as_mut() {
                load_ghosts(host, ed);
            }
            return;
        }
        Act::Remove(i) => {
            entries.remove(i);
        }
        Act::Duplicate(i) => {
            let copy = Entry::read(&entries[i].write());
            entries.insert(i, copy);
        }
        Act::Move(i, up) => {
            let e = entries.remove(i);
            entries.insert(if up { i - 1 } else { i + 1 }, e);
        }
        Act::Scroll(i, target) => {
            if let Some(s) = ui.hscroll.get_mut(i) {
                s.chase(target, 0.5);
            }
            return;
        }
        Act::DeleteCondition(i, j, row) => {
            let cols = &mut entries[i].conditions;
            cols[j].remove(row);
            if cols[j].is_empty() {
                cols.remove(j);
            }
            return;
        }
        Act::Nothing => return,
    }
    reinit(ui);
}

pub fn mouse_pressed(host: &dyn ClientHost, event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
    let mut guard = UI.lock().unwrap();
    let Some(ui) = guard.as_mut() else { return Flow::Continue };
    if host.mod_screen() != Some("create") {
        return Flow::Continue;
    }
    let m = event.screen.mouse;
    let button = event.button as i32;
    event.cancelled = true;
    let [l, tp] = ui.origin;
    if ui.editor.is_some() {
        let shift = host.modifiers().shift();
        let ed = ui.editor.as_mut().unwrap();
        // A suggestion.
        if !ed.shown.is_empty()
            && let Some(Field::Text { id, .. }) = ed.line.fields.first().cloned()
            && let Some(x) = ed.widgets.text_field(id).map(|t| t.rect[0])
        {
            let width = ed.shown.iter().map(|s| tw(host, s)).fold(0.0, f32::max);
            let y = 72.0 + tp + 33.0;
            let first = ed.chosen.saturating_sub(6);
            for row in first..ed.shown.len().min(first + 7) {
                if ui::inside(m, [x - 1.0, y + 12.0 * (row - first) as f32, width + 1.0, 12.0]) {
                    let name = ed.shown[row].clone();
                    if let Some(tf) = ed.widgets.text_field_mut(id) {
                        tf.set_value(&name);
                    }
                    ed.last_query = None;
                    update_suggestions(ed);
                    return Flow::Cancel;
                }
            }
        }
        if ed.confirm.clicked(m, button) {
            stop_editing(host, ui, true);
            return Flow::Cancel;
        }
        if ed.delete.as_ref().is_some_and(|d| d.clicked(m, button)) {
            stop_editing(host, ui, false);
            return Flow::Cancel;
        }
        // Ghost slots.
        let slots = ed.field.slots_targeted();
        let items = inventory(host);
        for i in 0..slots {
            if ui::inside(m, [l + 54.0 + 20.0 * i as f32, tp + 88.0, 16.0, 16.0]) {
                ed.ghosts[i] = ui.picked.take().and_then(|p| items.get(p)).and_then(|s| s.clone().split(1).taken);
                return Flow::Cancel;
            }
        }
        for i in 0..items.len().min(36) {
            let at = ui::player_slot([l + 38.0, tp + 122.0], i);
            if ui::inside(m, [at[0], at[1], 16.0, 16.0]) {
                if shift {
                    if let Some(free) = (0..slots).find(|s| ed.ghosts[*s].is_none()) {
                        ed.ghosts[free] = items[i].clone().split(1).taken;
                    }
                } else {
                    ui.picked = if ui.picked == Some(i) { None } else { Some(i) };
                }
                return Flow::Cancel;
            }
        }
        let was = ed.widgets.focused();
        let _ = ed.widgets.mouse_pressed(host, m, button, 0);
        if was != ed.widgets.focused() {
            ed.last_query = None;
        }
        return Flow::Cancel;
    }
    let b = buttons(ui);
    if b.confirm.clicked(m, button) {
        *CLOSE.lock().unwrap() = true;
        return Flow::Cancel;
    }
    if b.cyclic.clicked(m, button) {
        ui.schedule.cyclic = !ui.schedule.cyclic;
        return Flow::Cancel;
    }
    if b.reset.clicked(m, button) {
        ui.schedule.saved_progress = 0;
        return Flow::Cancel;
    }
    if b.skip.clicked(m, button) {
        let n = ui.schedule.entries.len() as i32;
        ui.schedule.saved_progress = (ui.schedule.saved_progress + 1) % n.max(1);
        return Flow::Cancel;
    }
    let act = action(host, ui, m, Some(button)).map(|(_, a)| a);
    if let Some(act) = act {
        apply(host, ui, act);
    }
    Flow::Cancel
}

/// A string's width in the client's font.
fn tw(host: &dyn ClientHost, s: &str) -> f32 {
    host.text_width(&Text::literal(s)).map(|w| w as f32).unwrap_or(s.chars().count() as f32 * 6.0)
}

/// `ScrollInput.mouseScrolled` with the input's own step (`withStepFunction`).
fn scroll_input(host: &dyn ClientHost, input: &mut ScrollInput, delta: f32, shift: bool, step: i32, shift_amount: i32) -> bool {
    let delta = if input.inverted { -delta } else { delta };
    let prior = input.state;
    input.state += delta.signum() as i32 * if shift { shift_amount } else { step };
    if shift && input.shift_step != 0 {
        input.state -= input.state % input.shift_step;
    }
    let s = input.state;
    input.set_state(s);
    if prior == input.state {
        return false;
    }
    let span = (input.max - input.min).max(1) as f32;
    fx::play_ui(host, fx::sounds::SCROLL_VALUE, 1.5 + 0.1 * (input.state - input.min) as f32 / span);
    true
}

pub fn scrolled(host: &dyn ClientHost, event: &mut mod_api::ScreenMouseScrolledPreEvent<'_>) -> Flow {
    let mut guard = UI.lock().unwrap();
    let Some(ui) = guard.as_mut() else { return Flow::Continue };
    if host.mod_screen() != Some("create") {
        return Flow::Continue;
    }
    let m = event.screen.mouse;
    let dy = event.scroll[1] as f32;
    let shift = host.modifiers().shift();
    if let Some(ed) = ui.editor.as_mut() {
        if !ed.shown.is_empty() {
            let n = ed.shown.len();
            ed.chosen = if dy > 0.0 { (ed.chosen + n - 1) % n } else { (ed.chosen + 1) % n };
            return Flow::Cancel;
        }
        if ed.type_input.hovered(m) {
            let sh = ed.type_input.shift_step;
            if scroll_input(host, &mut ed.type_input, dy, shift, 1, sh) {
                change_type(ui);
            }
            return Flow::Cancel;
        }
        for f in &mut ed.line.fields {
            if let Field::Scroll { input, step, shift: sh, .. } = f
                && input.hovered(m)
            {
                scroll_input(host, input, dy, shift, *step, *sh);
                return Flow::Cancel;
            }
        }
        return Flow::Cancel;
    }
    let [l, tp] = ui.origin;
    if shift {
        let mut y = (m[1] - tp - 25.0 + ui.scroll.value) as i32;
        for (i, e) in ui.schedule.entries.iter().enumerate() {
            let h = 46 + e.max_rows() as i32 * 18;
            if y < h {
                if area_scrollable(host, e) && y >= 24 && m[0] >= l + 25.0 && m[0] <= l + 205.0 {
                    let target = ui.hscroll[i].target;
                    if dy > 0.0 && target != 0.0 {
                        ui.hscroll[i].chase(target - 1.0, 0.5);
                    } else if dy < 0.0 && target != e.conditions.len() as f32 - 1.0 {
                        ui.hscroll[i].chase(target + 1.0, 0.5);
                    }
                    return Flow::Cancel;
                }
                break;
            }
            y -= h + 9;
            if y < 0 {
                break;
            }
        }
    }
    let mut max = -133.0;
    for e in &ui.schedule.entries {
        max += 46.0 + e.max_rows() as f32 * 18.0 + 10.0;
    }
    if max > 0.0 {
        let target = (ui.scroll.target - dy * 12.0).clamp(0.0, max);
        ui.scroll.chase(target.trunc(), 0.7);
    } else {
        ui.scroll.chase(0.0, 0.7);
    }
    Flow::Cancel
}

pub fn key_pressed(host: &dyn ClientHost, event: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> Flow {
    let mut guard = UI.lock().unwrap();
    let Some(ui) = guard.as_mut() else { return Flow::Continue };
    if host.mod_screen() != Some("create") {
        return Flow::Continue;
    }
    let Some(ed) = ui.editor.as_mut() else { return Flow::Continue };
    let key: &str = &event.key;
    // Suggestions: Tab takes the chosen one, arrows choose.
    if !ed.shown.is_empty() {
        let n = ed.shown.len();
        match key {
            "key.keyboard.tab" => {
                if let Some(Field::Text { id, .. }) = ed.line.fields.first().cloned() {
                    let name = ed.shown[ed.chosen.min(n - 1)].clone();
                    if let Some(tf) = ed.widgets.text_field_mut(id) {
                        tf.set_value(&name);
                    }
                    ed.last_query = None;
                    update_suggestions(ed);
                }
                event.cancelled = true;
                return Flow::Cancel;
            }
            "key.keyboard.up" => {
                ed.chosen = (ed.chosen + n - 1) % n;
                event.cancelled = true;
                return Flow::Cancel;
            }
            "key.keyboard.down" => {
                ed.chosen = (ed.chosen + 1) % n;
                event.cancelled = true;
                return Flow::Cancel;
            }
            _ => {}
        }
    }
    let focused = ed.widgets.focused();
    let hit_enter = focused.is_some() && matches!(key, "key.keyboard.enter" | "key.keyboard.keypad.enter");
    if hit_enter {
        stop_editing(host, ui, true);
        event.cancelled = true;
        return Flow::Cancel;
    }
    if focused.is_none() {
        // Nothing focused: Escape and E don't close the screen while editing.
        event.cancelled = true;
        return Flow::Cancel;
    }
    let before = text_values(ed);
    let outcome = ed.widgets.key_pressed(host, key, event.modifiers as u32);
    refilter(ed, before);
    ed.last_query = None;
    if outcome.handled() || key != "key.keyboard.escape" {
        if let Outcome::Submitted(_) = outcome {
            stop_editing(host, ui, true);
        }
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
    let Some(ed) = ui.editor.as_mut() else { return Flow::Continue };
    let before = text_values(ed);
    let handled = ed.widgets.char_typed(host, event.c).handled();
    refilter(ed, before);
    ed.last_query = None;
    update_suggestions(ed);
    if handled {
        event.cancelled = true;
        return Flow::Cancel;
    }
    Flow::Continue
}

fn text_values(ed: &Editor) -> Vec<(WidgetId, String, Filter)> {
    ed.line
        .fields
        .iter()
        .filter_map(|f| match f {
            Field::Text { id, filter, .. } => Some((*id, ed.widgets.text_field(*id)?.value().to_owned(), *filter)),
            _ => None,
        })
        .collect()
}

/// `EditBox.setFilter`: an edit the filter refuses doesn't happen.
fn refilter(ed: &mut Editor, before: Vec<(WidgetId, String, Filter)>) {
    for (id, old, filter) in before {
        if let Some(tf) = ed.widgets.text_field_mut(id)
            && !filter.ok(tf.value())
        {
            tf.set_value(&old);
        }
    }
}

// --- For the in-game check. ---

/// The open screen's schedule and whether the editor is open (None: closed).
pub fn snapshot() -> Option<(Schedule, bool)> {
    UI.lock().unwrap().as_ref().map(|u| (u.schedule.clone(), u.editor.is_some()))
}
