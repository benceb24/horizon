//! The schedule's data: `Schedule`, `ScheduleEntry`, `ScheduleInstruction` and
//! `ScheduleWaitCondition` with every instruction and condition kind's data, in Create's NBT.
//! This is what T7 (navigation, `ScheduleRuntime`) reads; the screen ([`super::screen`]) edits it.
//!
//! A schedule item keeps it in the component `create:train_schedule`:
//!
//! ```text
//! {Entries: [{Instruction: {Id: "create:<kind>", Data: {...}},
//!             Conditions: [[{Id: "create:<kind>", Data: {...}}, ...], ...]   (only when the
//!             instruction supportsConditions: destination, package_delivery, package_retrieval)
//!            }, ...],
//!  Cyclic: 1b, Progress: <int, only when > 0>}
//! ```
//!
//! An instruction's or condition's `Data` is kept whole (`ScheduleDataEntry.data`), so keys the
//! port doesn't know survive. The kinds and their keys (defaults in brackets):
//!
//! | Instruction | Data |
//! |---|---|
//! | `destination` | `Text` (station name filter, a glob: `*`, `?`, `[..]`, `{a,b}`) |
//! | `package_delivery` | none |
//! | `package_retrieval` | `Text` (address filter glob; blank = any) |
//! | `rename` | `Text` (the schedule's title) |
//! | `throttle` | `Value` [100] (percent, 5 to 100) |
//!
//! | Condition | Data |
//! |---|---|
//! | `delay` | `Value` [5], `TimeUnit` [1] (0 ticks, 1 seconds, 2 minutes) |
//! | `idle` | the same as `delay` (cargo idle for that long) |
//! | `time_of_day` | `Hour` [8], `Minute` [0], `Rotation` [5] (0 every 24 h … 9 every 0:15, [`rotation_ticks`]) |
//! | `item_threshold` | `Operator` (0 >, 1 <, 2 =), `Threshold` ["10", a string], `Measure` (0 items, 1 stacks), `Item` (item stack NBT, `{}` empty) |
//! | `fluid_threshold` | `Operator`, `Threshold` ["10"] (buckets), `Measure`, `Bucket` (item stack NBT) |
//! | `redstone_link` | `Inverted` (0 powered, 1 unpowered), `Frequency` ([first stack, second stack]) |
//! | `player_count` | `Count`, `Exact` (0 exactly, 1 or above) |
//! | `unloaded`, `powered` | none |
//!
//! A runtime's per-condition state (`Time`, `LastChecked`, …) is not here: T7 keeps it.

use mod_api::{Compound, Tag, Text};

use crate::ui;

/// The component on the schedule item (`AllDataComponents.TRAIN_SCHEDULE`).
pub const COMPONENT: &str = "create:train_schedule";
pub const ITEM: &str = "create:schedule";

/// `Schedule.INSTRUCTION_TYPES`, in Create's order (the editor's type list).
pub const INSTRUCTION_TYPES: [&str; 5] = ["destination", "package_delivery", "package_retrieval", "rename", "throttle"];
/// `Schedule.CONDITION_TYPES`, in Create's order.
pub const CONDITION_TYPES: [&str; 9] =
    ["delay", "time_of_day", "fluid_threshold", "item_threshold", "redstone_link", "player_count", "idle", "unloaded", "powered"];

// --- NBT helpers (`CompoundTag.getInt` / `getString`: 0 / "" when missing or of another type). ---

pub fn int(c: &Compound, key: &str) -> i32 {
    match c.get(&key.into()) {
        Some(Tag::Int(v)) => *v,
        Some(Tag::Byte(v)) => *v as i32,
        Some(Tag::Short(v)) => *v as i32,
        Some(Tag::Long(v)) => *v as i32,
        Some(Tag::Float(v)) => *v as i32,
        Some(Tag::Double(v)) => *v as i32,
        _ => 0,
    }
}

pub fn string(c: &Compound, key: &str) -> String {
    match c.get(&key.into()) {
        Some(Tag::String(s)) => s.to_string_lossy(),
        _ => String::new(),
    }
}

fn compound(c: &Compound, key: &str) -> Compound {
    match c.get(&key.into()) {
        Some(Tag::Compound(v)) => v.clone(),
        _ => Compound::new(),
    }
}

fn put_int(c: &mut Compound, key: &str, v: i32) {
    c.insert(key.into(), Tag::Int(v));
}

fn put_string(c: &mut Compound, key: &str, v: &str) {
    c.insert(key.into(), Tag::String(v.into()));
}

/// `ResourceLocation.parse(id)` as a Create id's path: `create:x` → `x`; other namespaces (or
/// none: `minecraft:`) give None.
fn create_path(id: &str) -> Option<&str> {
    id.strip_prefix("create:")
}

// --- Instructions and conditions. ---

/// A `ScheduleInstruction` or `ScheduleWaitCondition`: its kind (the id's path, one of
/// [`INSTRUCTION_TYPES`] or [`CONDITION_TYPES`]) and its data.
#[derive(Clone, Debug, PartialEq)]
pub struct Input {
    pub kind: &'static str,
    pub data: Compound,
}

/// `TimedWaitCondition.TimeUnit`: ticks per unit, compact suffix, lang key.
pub const TIME_UNITS: [(i32, &str, &str); 3] =
    [(1, "t", "generic.unit.ticks"), (20, "s", "generic.unit.seconds"), (1200, "min", "generic.unit.minutes")];

/// `TimeOfDayCondition`'s rotation options (lang `schedule.condition.time_of_day.rotation.<x>`).
pub const ROTATIONS: [&str; 10] =
    ["every_24", "every_12", "every_6", "every_4", "every_3", "every_2", "every_1", "every_0_45", "every_0_30", "every_0_15"];

/// `CargoThresholdCondition.Ops`: shown symbol and lang name.
pub const OPS: [(&str, &str); 3] = [(">", "greater"), ("<", "less"), ("=", "equal")];

impl Input {
    /// A new instruction of `kind` with its constructor's data.
    pub fn instruction(kind: &str) -> Input {
        let kind = INSTRUCTION_TYPES.iter().copied().find(|k| *k == kind).unwrap_or("destination");
        let mut data = Compound::new();
        if kind == "throttle" {
            put_int(&mut data, "Value", 100);
        }
        Input { kind, data }
    }

    /// A new condition of `kind` with its constructor's data.
    pub fn condition(kind: &str) -> Input {
        let kind = CONDITION_TYPES.iter().copied().find(|k| *k == kind).unwrap_or("delay");
        let mut data = Compound::new();
        match kind {
            "delay" | "idle" => {
                put_int(&mut data, "Value", 5);
                put_int(&mut data, "TimeUnit", 1);
            }
            "time_of_day" => {
                put_int(&mut data, "Hour", 8);
                put_int(&mut data, "Rotation", 5);
            }
            "item_threshold" | "fluid_threshold" => put_string(&mut data, "Threshold", "10"),
            _ => {}
        }
        Input { kind, data }
    }

    pub fn is_instruction(&self) -> bool {
        INSTRUCTION_TYPES.contains(&self.kind) && !CONDITION_TYPES.contains(&self.kind)
    }

    /// `write`: `{Id, Data}` with `writeAdditional`'s keys (the item slots, always written).
    pub fn write(&self) -> Compound {
        let mut data = self.data.clone();
        match self.kind {
            "item_threshold" => {
                data.insert("Item".into(), Tag::Compound(self.item(0).unwrap_or_default()));
            }
            "fluid_threshold" => {
                data.insert("Bucket".into(), Tag::Compound(self.item(0).unwrap_or_default()));
            }
            "redstone_link" => {
                let list = (0..2).map(|i| Tag::Compound(self.item(i).unwrap_or_default())).collect();
                data.insert("Frequency".into(), Tag::List(list));
            }
            _ => {}
        }
        let mut tag = Compound::new();
        put_string(&mut tag, "Id", &format!("create:{}", self.kind));
        tag.insert("Data".into(), Tag::Compound(data));
        tag
    }

    /// `ScheduleInstruction.fromTag`: an unknown kind gives an empty destination.
    pub fn read_instruction(tag: &Compound) -> Input {
        let id = string(tag, "Id");
        match create_path(&id).and_then(|p| INSTRUCTION_TYPES.iter().copied().find(|k| *k == p)) {
            Some(kind) => Input { kind, data: compound(tag, "Data") },
            None => Input::instruction("destination"),
        }
    }

    /// `ScheduleWaitCondition.fromTag`: an unknown kind gives None.
    pub fn read_condition(tag: &Compound) -> Option<Input> {
        let id = string(tag, "Id");
        let kind = create_path(&id).and_then(|p| CONDITION_TYPES.iter().copied().find(|k| *k == p))?;
        Some(Input { kind, data: compound(tag, "Data") })
    }

    /// `supportsConditions`.
    pub fn supports_conditions(&self) -> bool {
        matches!(self.kind, "destination" | "package_delivery" | "package_retrieval")
    }

    /// `slotsTargeted`: how many ghost item slots its editor has.
    pub fn slots_targeted(&self) -> usize {
        match self.kind {
            "item_threshold" | "fluid_threshold" => 1,
            "redstone_link" => 2,
            _ => 0,
        }
    }

    /// `getItem(slot)`: the item stack NBT in a slot (None when empty).
    pub fn item(&self, slot: usize) -> Option<Compound> {
        let c = match self.kind {
            "item_threshold" => compound(&self.data, "Item"),
            "fluid_threshold" => compound(&self.data, "Bucket"),
            "redstone_link" => match self.data.get(&"Frequency".into()) {
                Some(Tag::List(l)) => match l.get(slot) {
                    Some(Tag::Compound(c)) => c.clone(),
                    _ => Compound::new(),
                },
                _ => Compound::new(),
            },
            _ => return None,
        };
        (!c.is_empty()).then_some(c)
    }

    /// `setItem(slot, stack)`: the stack's NBT (count 1, as a ghost slot holds it), or None.
    pub fn set_item(&mut self, slot: usize, stack: Option<Compound>) {
        let stack = stack.unwrap_or_default();
        match self.kind {
            "item_threshold" => {
                self.data.insert("Item".into(), Tag::Compound(stack));
            }
            "fluid_threshold" => {
                self.data.insert("Bucket".into(), Tag::Compound(stack));
            }
            "redstone_link" => {
                let mut both: Vec<Compound> = (0..2).map(|i| self.item(i).unwrap_or_default()).collect();
                if let Some(s) = both.get_mut(slot) {
                    *s = stack;
                }
                self.data.insert("Frequency".into(), Tag::List(both.into_iter().map(Tag::Compound).collect()));
            }
            _ => {}
        }
    }

    // --- Typed reads (what T7 runs on). ---

    /// `TextScheduleInstruction.getLabelText` (`Text`).
    pub fn text(&self) -> String {
        string(&self.data, "Text")
    }

    /// `intData("Value")`.
    pub fn value(&self) -> i32 {
        int(&self.data, "Value")
    }

    /// `ChangeThrottleInstruction.getThrottle`.
    pub fn throttle(&self) -> f32 {
        self.value() as f32 / 100.0
    }

    /// `enumData(key, n)`: `getInt(key) % n` (Java's remainder: negative stays negative, which
    /// Java then fails on; the port takes 0).
    pub fn enum_data(&self, key: &str, n: i32) -> usize {
        let v = int(&self.data, key) % n;
        v.max(0) as usize
    }

    /// `TimedWaitCondition.getUnit`: index into [`TIME_UNITS`].
    pub fn unit(&self) -> usize {
        self.enum_data("TimeUnit", 3)
    }

    /// `TimedWaitCondition.totalWaitTicks`.
    pub fn total_wait_ticks(&self) -> i32 {
        self.value() * TIME_UNITS[self.unit()].0
    }

    /// `CargoThresholdCondition.getOperator`: index into [`OPS`].
    pub fn operator(&self) -> usize {
        self.enum_data("Operator", 3)
    }

    /// `CargoThresholdCondition.getThreshold`: the text as a number; a bad number becomes "0"
    /// (Create writes it back).
    pub fn threshold(&mut self) -> i32 {
        match string(&self.data, "Threshold").parse::<i32>() {
            Ok(v) => v,
            Err(_) => {
                put_string(&mut self.data, "Threshold", "0");
                0
            }
        }
    }

    fn threshold_shown(&self) -> i32 {
        string(&self.data, "Threshold").parse::<i32>().unwrap_or(0)
    }

    /// `ItemThresholdCondition.inStacks`.
    pub fn in_stacks(&self) -> bool {
        int(&self.data, "Measure") == 1
    }

    /// `RedstoneLinkCondition.lowActivation`.
    pub fn low_activation(&self) -> bool {
        int(&self.data, "Inverted") == 1
    }

    /// `PlayerPassengerCondition.getTarget` / `canOvershoot`.
    pub fn player_target(&self) -> i32 {
        int(&self.data, "Count")
    }

    pub fn can_overshoot(&self) -> bool {
        int(&self.data, "Exact") != 0
    }

    /// `TimeOfDayCondition.getRotation`: the period in ticks.
    pub fn rotation_ticks(&self) -> i32 {
        match int(&self.data, "Rotation") {
            1 => 12000,
            2 => 6000,
            3 => 4000,
            4 => 3000,
            5 => 2000,
            6 => 1000,
            7 => 750,
            8 => 500,
            9 => 250,
            _ => 24000,
        }
    }

    // --- What the screen shows. ---

    /// `getSummary`: the field's icon and text.
    pub fn summary(&self) -> (Icon, Text) {
        let lit = Text::literal;
        match self.kind {
            "destination" => (Icon::Item("create:track_station"), lit(self.text())),
            "rename" => (Icon::Item("minecraft:name_tag"), lit(self.text())),
            "throttle" => (Icon::Item("create:controls"), lit(format!("{}%", self.value()))),
            "package_delivery" => (Icon::Item("create:white_postbox"), ui::lang("schedule.instruction.package_delivery")),
            "package_retrieval" => (Icon::Item("create:cardboard_package_12x12"), ui::lang("schedule.instruction.package_retrieval")),
            "delay" | "idle" => {
                let key = format!("create.schedule.condition.{}_short", self.kind);
                (Icon::None, Text::translate(key, vec![self.format_time(true)]))
            }
            "time_of_day" => (Icon::Clock, self.digital(int(&self.data, "Hour"), int(&self.data, "Minute"), false)),
            "item_threshold" | "fluid_threshold" => {
                let unit = match self.kind {
                    "fluid_threshold" => "b",
                    _ if self.in_stacks() => "▤",
                    _ => "",
                };
                let icon = self.item(0).map(Icon::Stack).unwrap_or(Icon::None);
                (icon, lit(format!("{} {}{unit}", OPS[self.operator()].0, self.threshold_shown())))
            }
            "redstone_link" => {
                let key = if self.low_activation() { "redstone_link_off" } else { "redstone_link_on" };
                (Icon::Item("create:redstone_link"), ui::lang(&format!("schedule.condition.{key}")))
            }
            "player_count" => {
                let t = self.player_target();
                let key = if t == 1 { "summary" } else { "summary_plural" };
                let text = Text::translate(format!("create.schedule.condition.player_count.{key}"), vec![lit(t.to_string())]);
                (Icon::Item("create:yellow_seat"), text)
            }
            other => (Icon::None, ui::lang(&format!("schedule.condition.{other}"))),
        }
    }

    /// `getSecondLineIcon`: the editor's icon when the summary has none.
    pub fn second_line_icon(&self) -> Icon {
        match self.kind {
            "delay" | "idle" => Icon::Item("minecraft:repeater"),
            "destination" | "rename" | "throttle" | "package_delivery" | "package_retrieval" => self.summary().0,
            _ => Icon::None,
        }
    }

    /// `TimedWaitCondition.formatTime`.
    fn format_time(&self, compact: bool) -> Text {
        let (_, suffix, key) = TIME_UNITS[self.unit()];
        if compact {
            Text::literal(format!("{}{suffix}", self.value()))
        } else {
            Text::literal(format!("{} ", self.value())).append(ui::lang(key))
        }
    }

    /// `TimeOfDayCondition.getDigitalDisplay`.
    pub fn digital(&self, hour: i32, minute: i32, double_digit_hrs: bool) -> Text {
        let two = |t: i32| if t < 10 { format!("0{t}") } else { t.to_string() };
        let h12raw = if hour % 12 == 0 { 12 } else { hour % 12 };
        let hr12 = if double_digit_hrs { two(h12raw) } else { h12raw.to_string() };
        let hr24 = if double_digit_hrs { two(hour) } else { hour.to_string() };
        let ampm = ui::lang(if hour > 11 { "generic.daytime.pm" } else { "generic.daytime.am" });
        Text::translate(
            "create.schedule.condition.time_of_day.digital_format",
            vec![Text::literal(hr12), Text::literal(hr24), Text::literal(two(minute)), ampm],
        )
    }

    /// `getTitleAs(type)`: the hover lines.
    pub fn title(&self) -> Vec<Text> {
        let ty = if self.is_instruction() { "instruction" } else { "condition" };
        let plain = || vec![Text::translate(format!("create.schedule.{ty}.{}", self.kind), Vec::new())];
        let quoted = |t: String| lang_args("generic.in_quotes", vec![Text::literal(t)]);
        match self.kind {
            "destination" | "rename" => vec![
                colored(ui::lang(&format!("schedule.{ty}.{}.summary", self.kind)), GOLD),
                quoted(self.text()),
            ],
            "package_retrieval" => vec![
                colored(ui::lang("schedule.instruction.package_retrieval.summary"), GOLD),
                quoted(self.text()),
                colored(ui::lang("schedule.instruction.package_retrieval.summary_1"), GRAY),
                colored(ui::lang("schedule.instruction.package_retrieval.summary_2"), GRAY),
            ],
            "package_delivery" => vec![
                colored(ui::lang("schedule.instruction.package_delivery.summary"), GOLD),
                colored(ui::lang("schedule.instruction.package_delivery.summary_1"), GRAY),
                colored(ui::lang("schedule.instruction.package_delivery.summary_2"), GRAY),
            ],
            "throttle" => vec![colored(
                lang_args("schedule.instruction.throttle.summary", vec![colored(Text::literal(format!("{}%", self.value())), WHITE)]),
                GOLD,
            )],
            "delay" | "idle" => {
                let mut v = plain();
                v.push(colored(lang_args("schedule.condition.for_x_time", vec![self.format_time(false)]), DARK_AQUA));
                v
            }
            "time_of_day" => {
                let rot = ROTATIONS[(int(&self.data, "Rotation").clamp(0, 9)) as usize];
                vec![
                    ui::lang("schedule.condition.time_of_day.scheduled"),
                    colored(self.digital(int(&self.data, "Hour"), int(&self.data, "Minute"), false), DARK_AQUA)
                        .append(colored(Text::literal(" -> "), DARK_GRAY))
                        .append(colored(ui::lang(&format!("schedule.condition.time_of_day.rotation.{rot}")), GRAY)),
                ]
            }
            "item_threshold" | "fluid_threshold" => {
                let op = ui::lang(&format!("schedule.condition.threshold.{}", OPS[self.operator()].1));
                let unit = match self.kind {
                    "fluid_threshold" => "buckets",
                    _ if self.in_stacks() => "stacks",
                    _ => "items",
                };
                let what = match self.item(0) {
                    None => ui::lang("schedule.condition.threshold.anything"),
                    Some(s) if is_filter(&s) => ui::lang("schedule.condition.threshold.matching_content"),
                    Some(s) => Text::translate(item_lang_key(&string(&s, "id")), Vec::new()),
                };
                vec![
                    lang_args("schedule.condition.threshold.train_holds", vec![op]),
                    colored(
                        lang_args(
                            "schedule.condition.threshold.x_units_of_item",
                            vec![Text::literal(self.threshold_shown().to_string()), ui::lang(&format!("schedule.condition.threshold.{unit}")), what],
                        ),
                        DARK_AQUA,
                    ),
                ]
            }
            "redstone_link" => {
                let state = if self.low_activation() { "unpowered" } else { "powered" };
                let name = |i: usize| match self.item(i) {
                    Some(s) => Text::translate(item_lang_key(&string(&s, "id")), Vec::new()),
                    None => Text::translate("block.minecraft.air", Vec::new()),
                };
                vec![
                    ui::lang(&format!("schedule.condition.redstone_link.frequency_{state}")),
                    colored(Text::literal(" #1 "), GRAY).append(colored(name(0), DARK_AQUA)),
                    colored(Text::literal(" #2 "), GRAY).append(colored(name(1), DARK_AQUA)),
                ]
            }
            "player_count" => {
                let t = self.player_target();
                let key = if t == 1 { "summary" } else { "summary_plural" };
                vec![lang_args(
                    "schedule.condition.player_count.seated",
                    vec![lang_args(&format!("schedule.condition.player_count.{key}"), vec![colored(Text::literal(t.to_string()), DARK_AQUA)])],
                )]
            }
            _ => plain(),
        }
    }

    /// `getSecondLineTooltip(slot)`: the hint over an empty ghost slot or the editor's icon.
    pub fn second_line_tooltip(&self, slot: usize) -> Vec<Text> {
        let l = ui::lang;
        match self.kind {
            "destination" => vec![
                l("schedule.instruction.filter_edit_box"),
                colored(l("schedule.instruction.filter_edit_box_1"), GRAY),
                colored(l("schedule.instruction.filter_edit_box_2"), DARK_GRAY),
                colored(l("schedule.instruction.filter_edit_box_3"), DARK_GRAY),
            ],
            "package_retrieval" => vec![
                l("schedule.instruction.address_filter_edit_box"),
                colored(l("schedule.instruction.address_filter_edit_box_1"), GRAY),
                colored(l("schedule.instruction.address_filter_edit_box_2"), DARK_GRAY),
                colored(l("schedule.instruction.address_filter_edit_box_3"), DARK_GRAY),
            ],
            "rename" => vec![
                l("schedule.instruction.name_edit_box"),
                colored(l("schedule.instruction.name_edit_box_1"), GRAY),
                colored(l("schedule.instruction.name_edit_box_2"), DARK_GRAY),
            ],
            "throttle" => vec![l("schedule.instruction.throttle_edit_box"), colored(l("schedule.instruction.throttle_edit_box_1"), GRAY)],
            "delay" | "idle" => vec![l("generic.duration")],
            "item_threshold" | "fluid_threshold" => vec![
                l("schedule.condition.threshold.place_item"),
                colored(l("schedule.condition.threshold.place_item_2"), GRAY),
                colored(l("schedule.condition.threshold.place_item_3"), GRAY),
            ],
            "redstone_link" => vec![colored(l(if slot == 0 { "logistics.firstFrequency" } else { "logistics.secondFrequency" }), RED)],
            _ => Vec::new(),
        }
    }
}

/// An item's lang key from its id (`item.<ns>.<path>`; blocks' items use `block.` in vanilla,
/// which the client's lookup falls back on through the item's own name when shown elsewhere).
fn item_lang_key(id: &str) -> String {
    let (ns, path) = id.split_once(':').unwrap_or(("minecraft", id));
    format!("item.{ns}.{path}")
}

/// `FilterItemStack.isFilterItem`.
fn is_filter(stack: &Compound) -> bool {
    matches!(string(stack, "id").as_str(), "create:filter" | "create:attribute_filter" | "create:package_filter")
}

pub const GOLD: u32 = 0xFFAA00;
pub const GRAY: u32 = 0xAAAAAA;
pub const DARK_GRAY: u32 = 0x555555;
pub const DARK_AQUA: u32 = 0x00AAAA;
pub const WHITE: u32 = 0xFFFFFF;
pub const RED: u32 = 0xFF5555;
pub const YELLOW: u32 = 0xFFFF55;
pub const GREEN: u32 = 0x55FF55;
pub const DARK_GREEN: u32 = 0x00AA00;

/// `CreateLang.translateDirect(key, args)`.
pub fn lang_args(key: &str, args: Vec<Text>) -> Text {
    Text::translate(format!("create.{key}"), args)
}

pub fn colored(t: Text, rgb: u32) -> Text {
    ui::colored(t, rgb, false)
}

/// The icon of a summary (`getSummary().getFirst()`): none, an item by id, a stack's NBT, or the
/// time-of-day clock (`renderSpecialIcon`).
#[derive(Clone, Debug, PartialEq)]
pub enum Icon {
    None,
    Item(&'static str),
    Stack(Compound),
    Clock,
}

impl Icon {
    pub fn is_none(&self) -> bool {
        *self == Icon::None
    }
}

// --- Entries and the schedule. ---

/// `ScheduleEntry`.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub instruction: Input,
    /// Columns of conditions: any column whose conditions all hold lets the train go.
    pub conditions: Vec<Vec<Input>>,
}

impl Entry {
    pub fn write(&self) -> Compound {
        let mut tag = Compound::new();
        tag.insert("Instruction".into(), Tag::Compound(self.instruction.write()));
        if !self.instruction.supports_conditions() {
            return tag;
        }
        let outer = self
            .conditions
            .iter()
            .map(|col| Tag::List(col.iter().map(|c| Tag::Compound(c.write())).collect()))
            .collect();
        tag.insert("Conditions".into(), Tag::List(outer));
        tag
    }

    pub fn read(tag: &Compound) -> Entry {
        let instruction = Input::read_instruction(&compound(tag, "Instruction"));
        let mut conditions = Vec::new();
        if instruction.supports_conditions()
            && let Some(Tag::List(outer)) = tag.get(&"Conditions".into())
        {
            for col in outer {
                if let Tag::List(list) = col {
                    conditions.push(
                        list.iter()
                            .filter_map(|c| match c {
                                Tag::Compound(c) => Input::read_condition(c),
                                _ => None,
                            })
                            .collect(),
                    );
                }
            }
        }
        Entry { instruction, conditions }
    }

    /// The tallest condition column (`maxRows`).
    pub fn max_rows(&self) -> usize {
        self.conditions.iter().map(Vec::len).max().unwrap_or(0)
    }
}

/// `Schedule`.
#[derive(Clone, Debug, PartialEq)]
pub struct Schedule {
    pub entries: Vec<Entry>,
    pub cyclic: bool,
    pub saved_progress: i32,
}

impl Default for Schedule {
    /// `new Schedule()`: no entries, looping.
    fn default() -> Self {
        Schedule { entries: Vec::new(), cyclic: true, saved_progress: 0 }
    }
}

impl Schedule {
    pub fn write(&self) -> Compound {
        let mut tag = Compound::new();
        tag.insert("Entries".into(), Tag::List(self.entries.iter().map(|e| Tag::Compound(e.write())).collect()));
        tag.insert("Cyclic".into(), Tag::Byte(self.cyclic as i8));
        if self.saved_progress > 0 {
            put_int(&mut tag, "Progress", self.saved_progress);
        }
        tag
    }

    pub fn read(tag: &Compound) -> Schedule {
        let entries = match tag.get(&"Entries".into()) {
            Some(Tag::List(l)) => l
                .iter()
                .filter_map(|e| match e {
                    Tag::Compound(c) => Some(Entry::read(c)),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        };
        Schedule { entries, cyclic: int(tag, "Cyclic") != 0, saved_progress: int(tag, "Progress") }
    }

    /// `ScheduleItem.getSchedule`: the item's schedule, if it has the component (a component map
    /// as `ItemStack::components` gives it).
    pub fn of_components(components: Option<&Compound>) -> Option<Schedule> {
        match components?.get(&COMPONENT.into()) {
            Some(Tag::Compound(c)) => Some(Schedule::read(c)),
            _ => None,
        }
    }

    /// Every destination's station filter, in order.
    pub fn destination_filters(&self) -> Vec<String> {
        self.entries.iter().filter(|e| e.instruction.kind == "destination").map(|e| e.instruction.text()).collect()
    }
}

// --- Station name filters (`Glob.toRegexPattern(filter, "")` then `String.matches`). ---

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Lit(char),
    Any,
    One,
    /// A set: negated, then single characters and ranges.
    Set(bool, Vec<(char, char)>),
    /// `{a,b}`: alternatives.
    Group(Vec<Vec<Tok>>),
}

/// Parses Create's glob (catnip `Glob`, the JDK's glob rules): `*`, `?`, `[abc]`, `[a-z]`,
/// `[!x]`, `{a,b}` (not nested), `\` escapes. None where Create's regex would fail to compile
/// (then Create's fallback pattern is "", which matches only an empty name).
fn parse_glob(glob: &str) -> Option<Vec<Tok>> {
    let c: Vec<char> = glob.chars().collect();
    let mut i = 0;
    let mut top: Vec<Tok> = Vec::new();
    let mut group: Option<(Vec<Vec<Tok>>, Vec<Tok>)> = None;
    while i < c.len() {
        let ch = c[i];
        i += 1;
        let tok = match ch {
            '*' => Tok::Any,
            '?' => Tok::One,
            '\\' => {
                let e = *c.get(i)?;
                i += 1;
                Tok::Lit(e)
            }
            '[' => {
                let next = c.get(i).copied();
                if next == Some(']') || (next == Some('!') && c.get(i + 1) == Some(&']')) {
                    return None;
                }
                let mut neg = false;
                let mut items = Vec::new();
                if next == Some('^') {
                    items.push(('^', '^'));
                    i += 1;
                } else {
                    if next == Some('!') {
                        neg = true;
                        i += 1;
                    }
                    if c.get(i) == Some(&'-') {
                        items.push(('-', '-'));
                        i += 1;
                    }
                }
                let mut closed = false;
                while i < c.len() {
                    let mut x = c[i];
                    i += 1;
                    if x == ']' {
                        closed = true;
                        break;
                    }
                    if x == '\\' {
                        x = *c.get(i)?;
                        i += 1;
                    }
                    if c.get(i) == Some(&'-') && c.get(i + 1).is_some_and(|&n| n != ']') {
                        let hi = c[i + 1];
                        if hi < x {
                            return None;
                        }
                        items.push((x, hi));
                        i += 2;
                    } else {
                        items.push((x, x));
                    }
                }
                if !closed {
                    return None;
                }
                Tok::Set(neg, items)
            }
            '{' => {
                if group.is_some() {
                    return None;
                }
                group = Some((Vec::new(), Vec::new()));
                continue;
            }
            '}' if group.is_some() => {
                let (mut alts, cur) = group.take().unwrap();
                alts.push(cur);
                Tok::Group(alts)
            }
            ',' if group.is_some() => {
                let (alts, cur) = group.as_mut().unwrap();
                alts.push(std::mem::take(cur));
                continue;
            }
            other => Tok::Lit(other),
        };
        match group.as_mut() {
            Some((_, cur)) => cur.push(tok),
            None => top.push(tok),
        }
    }
    if group.is_some() {
        return None;
    }
    Some(top)
}

fn matches_at(toks: &[Tok], s: &[char]) -> bool {
    let Some((first, rest)) = toks.split_first() else { return s.is_empty() };
    match first {
        Tok::Lit(c) => s.first() == Some(c) && matches_at(rest, &s[1..]),
        Tok::One => !s.is_empty() && matches_at(rest, &s[1..]),
        Tok::Set(neg, items) => {
            let Some(&c) = s.first() else { return false };
            let inside = items.iter().any(|&(lo, hi)| c >= lo && c <= hi);
            inside != *neg && matches_at(rest, &s[1..])
        }
        Tok::Any => (0..=s.len()).any(|n| matches_at(rest, &s[n..])),
        Tok::Group(alts) => alts.iter().any(|alt| {
            let mut joined = alt.clone();
            joined.extend_from_slice(rest);
            matches_at(&joined, s)
        }),
    }
}

/// Whether a station's name matches a destination's filter
/// (`name.matches(Glob.toRegexPattern(filter, ""))`).
pub fn glob_matches(filter: &str, name: &str) -> bool {
    let chars: Vec<char> = name.chars().collect();
    match parse_glob(filter) {
        Some(toks) => matches_at(&toks, &chars),
        None => chars.is_empty(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glob_rules() {
        assert!(glob_matches("Central", "Central"));
        assert!(!glob_matches("Central", "Central 2"));
        assert!(glob_matches("Cen*", "Central 2"));
        assert!(glob_matches("Platform ?", "Platform 3"));
        assert!(glob_matches("Platform [1-3]", "Platform 2"));
        assert!(!glob_matches("Platform [!1-3]", "Platform 2"));
        assert!(glob_matches("{North,South} Yard", "South Yard"));
        assert!(glob_matches("a.b", "a.b"));
        assert!(!glob_matches("a.b", "axb"));
        // A pattern Create can't compile matches nothing but an empty name.
        assert!(!glob_matches("[]", "x"));
    }

    #[test]
    fn writes_create_keys() {
        let mut s = Schedule::default();
        let mut dest = Input::instruction("destination");
        dest.data.insert("Text".into(), Tag::String("Central".into()));
        s.entries.push(Entry { instruction: dest, conditions: vec![vec![Input::condition("delay")]] });
        s.entries.push(Entry { instruction: Input::instruction("throttle"), conditions: vec![vec![Input::condition("delay")]] });
        let tag = s.write();
        let back = Schedule::read(&tag);
        assert_eq!(int(&tag, "Cyclic"), 1);
        assert!(tag.get(&"Progress".into()).is_none());
        // A throttle keeps no conditions.
        assert!(back.entries[1].conditions.is_empty());
        assert_eq!(back.entries[0].conditions[0][0].total_wait_ticks(), 100);
        assert_eq!(back.entries[0].instruction.text(), "Central");
    }
}
