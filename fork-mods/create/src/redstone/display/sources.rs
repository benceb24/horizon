//! Display sources (`DisplaySource` and its subclasses in `content.redstone.displayLink.source`):
//! what a display link reads from the block it is attached to.
//!
//! A source gives plain lines for signs, lecterns and nixie tubes (`provideText`), lines split into
//! sections for display boards (`provideFlapDisplayText`), and the board layout those sections go in
//! (`loadFlapDisplayLayout`). Its settings (`sourceConfig`) live in the link's data under `Source`,
//! with Create's keys (`Label`, `Mode`, `Format`, `Cycle`, `Interval`, `Collected`...).
//!
//! Not ported: the computer source (ComputerCraft) and the factory gauge status (it needs factory
//! panels linked to the link, which the port's gauges don't do yet): both show nothing.

use mod_api::text::TextStyle;
use mod_api::{Compound, FLUIDS, ITEMS, ItemStack, LevelRef, ServerHost, Tag, Text};

use super::board::{Layout, Section, MONOSPACE};
use super::targets::Target;
use crate::kinetics::geometry::Dir;
use crate::kinetics::world as kw;

/// Every source, in Create's registration order (`AllDisplaySources`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    DeathCount,
    Scoreboard,
    EnchantPower,
    RedstonePower,
    NixieTube,
    ItemNames,
    Boiler,
    CurrentFloor,
    FillLevel,
    GaugeStatus,
    EntityName,
    TimeOfDay,
    StopWatch,
    KineticSpeed,
    KineticStress,
    StationSummary,
    TrainStatus,
    ObservedTrainName,
    AccumulateItems,
    ItemThroughput,
    CountItems,
    ListItems,
    CountFluids,
    ListFluids,
    ReadPackageAddress,
}

pub const ALL: [Source; 25] = [
    Source::DeathCount,
    Source::Scoreboard,
    Source::EnchantPower,
    Source::RedstonePower,
    Source::NixieTube,
    Source::ItemNames,
    Source::Boiler,
    Source::CurrentFloor,
    Source::FillLevel,
    Source::GaugeStatus,
    Source::EntityName,
    Source::TimeOfDay,
    Source::StopWatch,
    Source::KineticSpeed,
    Source::KineticStress,
    Source::StationSummary,
    Source::TrainStatus,
    Source::ObservedTrainName,
    Source::AccumulateItems,
    Source::ItemThroughput,
    Source::CountItems,
    Source::ListItems,
    Source::CountFluids,
    Source::ListFluids,
    Source::ReadPackageAddress,
];

/// What the target can hold (`DisplayTargetStats`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stats {
    pub rows: i32,
    pub cols: i32,
}

/// `DisplayLinkContext`, with `flapDisplayContext` as the two forms Create puts in it.
pub struct Ctx<'a> {
    pub level: LevelRef,
    /// The link's own position.
    pub link: [i32; 3],
    /// `getDirection`: from the link towards its source (the opposite of its facing).
    pub direction: Dir,
    pub source: [i32; 3],
    pub target_pos: [i32; 3],
    pub target: Option<Target>,
    pub config: &'a mut Compound,
    pub powered: bool,
    /// `flapDisplayContext` as a `MutableInt` (the highest value of a list).
    pub flap_int: i32,
    /// `flapDisplayContext` as a `Boolean` (a nixie's number, the boiler's lack of space).
    pub flap_flag: Option<bool>,
}

impl Source {
    /// The registry id's path.
    pub fn id(self) -> &'static str {
        match self {
            Source::DeathCount => "death_count",
            Source::Scoreboard => "scoreboard",
            Source::EnchantPower => "enchant_power",
            Source::RedstonePower => "redstone_power",
            Source::NixieTube => "nixie_tube",
            Source::ItemNames => "item_names",
            Source::Boiler => "boiler",
            Source::CurrentFloor => "current_floor",
            Source::FillLevel => "fill_level",
            Source::GaugeStatus => "gauge_status",
            Source::EntityName => "entity_name",
            Source::TimeOfDay => "time_of_day",
            Source::StopWatch => "stopwatch",
            Source::KineticSpeed => "kinetic_speed",
            Source::KineticStress => "kinetic_stress",
            Source::StationSummary => "station_summary",
            Source::TrainStatus => "train_status",
            Source::ObservedTrainName => "observed_train_name",
            Source::AccumulateItems => "accumulate_items",
            Source::ItemThroughput => "item_throughput",
            Source::CountItems => "count_items",
            Source::ListItems => "list_items",
            Source::CountFluids => "count_fluids",
            Source::ListFluids => "list_fluids",
            Source::ReadPackageAddress => "read_package_address",
        }
    }

    /// `DisplaySource.get(id)`: by its id, Create's legacy names too.
    pub fn parse(id: &str) -> Option<Source> {
        let path = id.strip_prefix("create:").unwrap_or(id);
        if let Some(s) = ALL.iter().copied().find(|s| s.id() == path) {
            return Some(s);
        }
        Some(match path {
            "death_count_display_source" => Source::DeathCount,
            "scoreboard_display_source" => Source::Scoreboard,
            "enchant_power_display_source" => Source::EnchantPower,
            "redstone_power_display_source" => Source::RedstonePower,
            "nixie_tube_source" => Source::NixieTube,
            "belt_source_combine_item_names" | "depot_source_combine_item_names" | "weighted_ejector_source_combine_item_names" => {
                Source::ItemNames
            }
            "cuckoo_clock_source_time_of_day" => Source::TimeOfDay,
            "cuckoo_clock_source_stop_watch" => Source::StopWatch,
            "speedometer_source_kinetic_speed" => Source::KineticSpeed,
            "stressometer_source_kinetic_stress" => Source::KineticStress,
            "fluid_tank_source_boiler_status" => Source::Boiler,
            "elevator_contact_source_current_floor" => Source::CurrentFloor,
            "track_station_source_station_summary" => Source::StationSummary,
            "track_station_source_train_status" => Source::TrainStatus,
            "track_observer_source_observed_train_name" => Source::ObservedTrainName,
            "andesite_tunnel_source_accumulate_items" | "brass_tunnel_source_accumulate_items" => Source::AccumulateItems,
            "andesite_tunnel_source_item_throughput" | "brass_tunnel_source_item_throughput" => Source::ItemThroughput,
            "content_observer_source_count_items" => Source::CountItems,
            "content_observer_source_list_items" => Source::ListItems,
            "content_observer_source_count_fluids" => Source::CountFluids,
            "content_observer_source_list_fluids" => Source::ListFluids,
            "stockpile_switch_source_fill_level" => Source::FillLevel,
            "factory_gauge_source_gauge_status" => Source::GaugeStatus,
            p if p.ends_with("_seat_source_entity_name") => Source::EntityName,
            _ => return None,
        })
    }

    /// `getTranslationKey`.
    pub fn translation_key(self) -> &'static str {
        match self {
            Source::DeathCount => "player_deaths",
            Source::EnchantPower => "max_enchant_level",
            Source::ItemNames => "combine_item_names",
            Source::Boiler => "boiler_status",
            Source::StopWatch => "stop_watch",
            Source::CountFluids => "fluid_amount",
            Source::GaugeStatus => "gauge_status",
            s => s.id(),
        }
    }

    /// `getName`.
    pub fn name(self) -> Text {
        Text::translate(format!("create.display_source.{}", self.translation_key()), Vec::new())
    }

    /// `getPassiveRefreshTicks`.
    pub fn refresh_ticks(self) -> i32 {
        match self {
            Source::StopWatch => 20,
            Source::AccumulateItems | Source::ItemThroughput => 200,
            Source::ObservedTrainName => 400,
            _ => 100,
        }
    }

    /// A `SingleLineDisplaySource`.
    pub fn single_line(self) -> bool {
        !matches!(
            self,
            Source::DeathCount
                | Source::Scoreboard
                | Source::Boiler
                | Source::GaugeStatus
                | Source::StationSummary
                | Source::ListItems
                | Source::ListFluids
        )
    }

    /// `allowsLabeling` (single-line sources).
    pub fn allows_labeling(self, ctx: &Ctx<'_>) -> bool {
        match self {
            Source::CurrentFloor | Source::TrainStatus => false,
            Source::NixieTube => ctx.target != Some(Target::Nixie),
            s => s.single_line(),
        }
    }
}

// --- Which sources a block has (`DisplaySource.getAll`). ---

const SEAT_COLOURS: [&str; 16] = [
    "white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray", "light_gray", "cyan", "purple",
    "blue", "brown", "green", "red", "black",
];

/// The sources of the block at `pos`: its block's (`BY_BLOCK`), then its block entity's.
pub fn for_block(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Vec<Source> {
    let Some(id) = level.block(host, pos).map(|b| b.id(host)) else {
        return Vec::new();
    };
    by_id(&id)
}

/// The sources of a block by its id.
pub fn by_id(id: &str) -> Vec<Source> {
    use Source::*;
    if let Some(path) = id.strip_prefix("create:") {
        if let Some(c) = path.strip_suffix("_seat")
            && SEAT_COLOURS.contains(&c)
        {
            return vec![EntityName];
        }
        if crate::redstone::logic::nixie::colour_of(id).is_some() {
            return vec![NixieTube];
        }
        return match path {
            "belt" | "depot" | "weighted_ejector" => vec![ItemNames],
            "cuckoo_clock" => vec![TimeOfDay, StopWatch],
            "speedometer" => vec![KineticSpeed],
            "stressometer" => vec![KineticStress],
            "fluid_tank" => vec![Boiler],
            "elevator_contact" => vec![CurrentFloor],
            "track_station" => vec![StationSummary, TrainStatus],
            "track_observer" => vec![ObservedTrainName],
            "andesite_tunnel" | "brass_tunnel" => vec![AccumulateItems, ItemThroughput],
            "content_observer" => vec![CountItems, ListItems, CountFluids, ListFluids, ReadPackageAddress],
            "stockpile_switch" => vec![FillLevel],
            "factory_gauge" => vec![GaugeStatus],
            _ => Vec::new(),
        };
    }
    match id {
        "minecraft:respawn_anchor" => vec![DeathCount],
        "minecraft:command_block" | "minecraft:chain_command_block" | "minecraft:repeating_command_block" => vec![Scoreboard],
        "minecraft:enchanting_table" => vec![EnchantPower],
        "minecraft:target" => vec![RedstonePower],
        _ => Vec::new(),
    }
}

// --- Small helpers. ---

pub fn lit(s: impl Into<String>) -> Text {
    Text::literal(s)
}

/// `CreateLang.translateDirect(key, args)`.
pub fn tr(key: &str, args: Vec<Text>) -> Text {
    Text::translate(format!("create.{key}"), args)
}

fn coloured(t: Text, rgb: u32) -> Text {
    let mut style = TextStyle::default();
    style.color = Some(format!("#{rgb:06X}"));
    t.with_style(style)
}

/// `CreateLang.number(d)`: grouped thousands, at most two decimals (`LangNumberFormat`).
pub fn number(v: f64) -> String {
    let neg = v < 0.0;
    let r = (v.abs() * 100.0).round() as u64;
    let (int, frac) = (r / 100, r % 100);
    let digits = int.to_string();
    let mut grouped = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(c);
    }
    let mut s = if neg && r != 0 { format!("-{grouped}") } else { grouped };
    if frac != 0 {
        let f = format!("{frac:02}");
        s.push('.');
        s.push_str(f.trim_end_matches('0'));
    }
    s
}

fn data_of(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<Compound> {
    host.block_entity(level, pos)?.data(host)
}

fn block_id(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> String {
    level.block(host, pos).map(|b| b.id(host)).unwrap_or_default()
}

fn get_string(c: &Compound, key: &str) -> String {
    match c.get(&key.into()) {
        Some(Tag::String(s)) => s.to_string_lossy(),
        _ => String::new(),
    }
}

/// `ItemStack.getHoverName` as a component, on the server: the custom name, else the item's name.
pub fn item_name(host: &dyn ServerHost, stack: &ItemStack) -> Text {
    if let Some(t) = stack.display_name(host) {
        return t;
    }
    let item = stack.item();
    if let Some(t) = host.item_default_component(item, "minecraft:item_name").and_then(|t| host.text_from_nbt(&t).ok().flatten()) {
        return t;
    }
    let id = item.id(host);
    let (ns, path) = id.split_once(':').unwrap_or(("minecraft", &id));
    let kind = if host.block_key(&id).is_some() { "block" } else { "item" };
    Text::translate(format!("{kind}.{ns}.{path}"), Vec::new())
}

/// `FluidStack.getHoverName` on the server: the fluid type's name.
fn fluid_name(id: &str) -> Text {
    let (ns, path) = id.split_once(':').unwrap_or(("minecraft", id));
    let path = path.strip_prefix("flowing_").unwrap_or(path);
    if ns == "minecraft" {
        Text::translate(format!("block.minecraft.{path}"), Vec::new())
    } else {
        Text::translate(format!("fluid_type.{ns}.{path}"), Vec::new())
    }
}

/// `FluidFormatter.asComponents`.
fn fluid_amount(amount: i64, shorten: bool) -> (String, Text) {
    if shorten && amount >= 1000 {
        (format!("{:.1}", amount as f64 / 1000.0), tr("generic.unit.buckets", Vec::new()))
    } else {
        (amount.to_string(), tr("generic.unit.millibuckets", Vec::new()))
    }
}

/// `FluidFormatter.asString` (the unit in English: the server has no language).
fn fluid_amount_string(amount: i64, shorten: bool) -> String {
    let (n, _) = fluid_amount(amount, shorten);
    format!("{n} {}", if shorten && amount >= 1000 { "B" } else { "mB" })
}

// --- Single-line sources (`SingleLineDisplaySource` and its families). ---

/// What a single-line source shows: None is `EMPTY_LINE`.
fn line(host: &mut dyn ServerHost, src: Source, ctx: &mut Ctx<'_>, stats: Stats) -> Option<Text> {
    use Source::*;
    match src {
        KineticSpeed | KineticStress | RedstonePower | FillLevel | EnchantPower | NixieTube | ItemNames | CurrentFloor
        | EntityName | TimeOfDay | StopWatch | TrainStatus | ObservedTrainName | AccumulateItems | ItemThroughput
        | CountItems | CountFluids | ReadPackageAddress => {}
        _ => return None,
    }
    if let Some(p) = progress_mode(src, ctx) {
        return progress_line(host, src, ctx, stats, p);
    }
    let level = ctx.level;
    let source = ctx.source;
    let data = data_of(&*host, level, source);
    let id = block_id(&*host, level, source);
    match src {
        KineticSpeed => {
            if id != "create:speedometer" {
                return Some(lit("0"));
            }
            let speed = data.as_ref().map(|d| kw::get_f32(d, kw::SPEED)).unwrap_or(0.0);
            let absolute = kw::get_i32(ctx.config, "Directional") == 0;
            let speed = if absolute { speed.abs() } else { speed };
            Some(lit(format!("{} ", number(f64::from(speed)))).append(tr("generic.unit.rpm", Vec::new())))
        }
        EnchantPower => {
            if id != "minecraft:enchanting_table" {
                return Some(lit("0"));
            }
            Some(lit(enchant_cost(&*host, level, source).to_string()))
        }
        NixieTube => {
            let d = data?;
            if crate::redstone::logic::nixie::colour_of(&id).is_none() {
                return None;
            }
            let text = crate::redstone::logic::nixie::full_text(&*host, &d);
            if text.render(host).trim().parse::<i32>().is_ok() {
                ctx.flap_flag = Some(true);
            }
            Some(text)
        }
        ItemNames => Some(item_names(host, ctx)),
        CurrentFloor => {
            if id != "create:elevator_contact" {
                return None;
            }
            Some(lit(get_string(&data?, "LastReportedCurrentFloor")))
        }
        EntityName => {
            let rider = crate::contraptions::seats::seat::sitter_at(&*host, level, source)?;
            Some(lit(rider.name(&*host).unwrap_or_default()))
        }
        TimeOfDay => {
            if id != "create:cuckoo_clock" || data.as_ref().is_none_or(|d| kw::get_f32(d, kw::SPEED) == 0.0) {
                return Some(lit("--:--"));
            }
            Some(time_of_day(&*host, ctx))
        }
        StopWatch => {
            if id != "create:cuckoo_clock" || data.as_ref().is_none_or(|d| kw::get_f32(d, kw::SPEED) == 0.0) {
                return Some(lit("--:--"));
            }
            let now = level.game_time(&*host).unwrap_or(0);
            if ctx.config.get(&"StartTime".into()).is_none() {
                ctx.config.insert("StartTime".into(), Tag::Long(now));
            }
            let started = match ctx.config.get(&"StartTime".into()) {
                Some(Tag::Long(v)) => *v,
                _ => now,
            };
            Some(lit(stopwatch((now - started) as i32)))
        }
        TrainStatus => super::train::status(level.dimension_id(), source),
        ObservedTrainName => super::train::observed(level.dimension_id(), source),
        AccumulateItems => Some(lit(kw::get_i32(ctx.config, "Collected").to_string())),
        ItemThroughput => Some(lit(throughput(&*host, ctx))),
        CountItems => {
            if id != "create:content_observer" {
                return Some(lit("0"));
            }
            Some(lit(count_items(host, level, source).map_or(0, |v| v.iter().map(|e| e.0).sum::<i32>()).to_string()))
        }
        CountFluids => {
            if id != "create:content_observer" {
                return None;
            }
            let fluids = count_fluids(host, level, source)?;
            let total: i64 = fluids.iter().map(|e| e.0).sum();
            Some(lit(fluid_amount_string(total, false)))
        }
        ReadPackageAddress => {
            if id != "create:content_observer" {
                return None;
            }
            package_address(host, level, source).map(lit)
        }
        _ => None,
    }
}

/// `EnchantingTableBlock.BOOKSHELF_OFFSETS` and `EnchantmentHelper.getEnchantmentCost(random, 2,
/// power, diamond pickaxe)`: the bottom slot's cost, `max(base, power * 2)` with base rolled as
/// vanilla rolls it (here its top, `8 + power / 2 + power`, as the dice are re-rolled each time).
fn enchant_cost(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> i32 {
    let mut power = 0;
    for dx in -2..=2 {
        for dz in -2..=2 {
            if (dx as i32).abs() < 2 && (dz as i32).abs() < 2 {
                continue;
            }
            for dy in 0..=1 {
                let at = [pos[0] + dx, pos[1] + dy, pos[2] + dz];
                let between = [pos[0] + dx / 2, pos[1] + dy, pos[2] + dz / 2];
                let shelf = level.block(host, at).is_some_and(|b| host.block_in_tag(b, "minecraft:enchantment_power_provider") == Some(true));
                let free = level.block(host, between).is_some_and(|b| host.block_in_tag(b, "minecraft:enchantment_power_transmitter") == Some(true));
                if shelf && free {
                    power += 1;
                }
            }
        }
    }
    let power = power.min(15);
    let base = 8 + power / 2 + power;
    base.max(power * 2)
}

/// `ItemNameDisplaySource.provideLine`: the items in the middle of each belt part or depot, up to
/// 32 blocks along the link's direction.
fn item_names(host: &mut dyn ServerHost, ctx: &Ctx<'_>) -> Text {
    let level = ctx.level;
    let mut out = Text::literal("");
    let mut pos = ctx.source;
    for _ in 0..32 {
        let here = pos;
        pos = super::link::step(pos, ctx.direction);
        let id = block_id(&*host, level, here);
        let stack = match id.as_str() {
            "create:belt" => {
                let Some((line, index)) = crate::logistics::belt::line_of(&*host, level, here) else { break };
                let data = data_of(&*host, level, line.start).unwrap_or_default();
                let centre = index as f32 + 0.5;
                crate::logistics::belt::read_items(&*host, &data)
                    .into_iter()
                    .filter(|t| (t.pos - centre).abs() < 0.25)
                    .map(|t| t.stack)
                    .last()
            }
            "create:depot" | "create:weighted_ejector" => {
                let Some(slots) = crate::processing::depot::read_slots(&*host, level, here, 0) else { break };
                slots.into_iter().next().flatten()
            }
            _ => break,
        };
        if let Some(s) = stack.filter(|s| s.count() > 0) {
            out = out.append(item_name(&*host, &s));
        }
    }
    out
}

/// `TimeOfDayDisplaySource.provideLine`.
fn time_of_day(host: &dyn ServerHost, ctx: &Ctx<'_>) -> Text {
    let level = ctx.level;
    let c12 = kw::get_i32(ctx.config, "Cycle") == 0;
    let natural = !matches!(level.dimension_id(), "minecraft:the_nether" | "minecraft:the_end");
    let day = (level.day_time(host).unwrap_or(0).rem_euclid(24000)) as i32;
    let mut hours = (day / 1000 + 6) % 24;
    let mut minutes = day % 1000 * 60 / 1000;
    let suffix = tr(if hours > 11 { "generic.daytime.pm" } else { "generic.daytime.am" }, Vec::new());
    minutes = minutes / 5 * 5;
    if c12 {
        hours %= 12;
        if hours == 0 {
            hours = 12;
        }
    }
    if !natural {
        let t = level.game_time(host).unwrap_or(0);
        let r = (t.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407) >> 33) as i32;
        hours = r.rem_euclid(70) + 24;
        minutes = (r / 70).rem_euclid(40) + 60;
    }
    let s = format!(
        "{}{}:{}{}{}",
        if hours < 10 { " " } else { "" },
        hours,
        if minutes < 10 { "0" } else { "" },
        minutes,
        if c12 { " " } else { "" }
    );
    if c12 { lit(s).append(suffix) } else { lit(s) }
}

/// `StopWatchDisplaySource.provideLine`'s format.
pub fn stopwatch(diff: i32) -> String {
    let hours = diff / 60 / 60 / 20;
    let minutes = diff / 60 / 20 % 60;
    let seconds = diff / 20 % 60;
    format!(
        "{}{}{}:{}{}",
        if hours == 0 { String::new() } else { format!("{}{}:", if hours < 10 { " " } else { "" }, hours) },
        if minutes < 10 { if hours == 0 { " " } else { "0" } } else { "" },
        minutes,
        if seconds < 10 { "0" } else { "" },
        seconds
    )
}

/// `ItemThroughputDisplaySource.provideLine`.
fn throughput(host: &dyn ServerHost, ctx: &mut Ctx<'_>) -> String {
    let conf = &mut *ctx.config;
    if conf.get(&"Inactive".into()).is_some() {
        return "0".into();
    }
    let interval = 20.0 * 60f64.powi(kw::get_i32(conf, "Interval"));
    let rate = f64::from(kw::get_f32(conf, "Rate")) * interval;
    if rate > 0.0 {
        let previous = match conf.get(&"LastReceived".into()) {
            Some(Tag::Long(v)) => *v,
            _ => 0,
        };
        let now = ctx.level.game_time(host).unwrap_or(0);
        let diff = (now - previous) as i32;
        if diff > 0 {
            let last = kw::get_i32(conf, "LastReceivedAmount");
            let between = f64::from(last) / rate;
            if f64::from(diff) > between * 2.0 {
                conf.insert("Inactive".into(), kw::bool_tag(true));
            }
        }
    }
    number(rate)
}

/// The progress-bar family (`PercentOrProgressBarDisplaySource`): whether the bar is on.
fn progress_mode(src: Source, ctx: &Ctx<'_>) -> Option<bool> {
    match src {
        Source::KineticStress => Some(kw::get_i32(ctx.config, "Mode") == 0),
        Source::RedstonePower | Source::FillLevel => Some(kw::get_i32(ctx.config, "Mode") != 0),
        _ => None,
    }
}

/// `getProgress`.
fn progress(host: &dyn ServerHost, src: Source, ctx: &Ctx<'_>) -> Option<f32> {
    let level = ctx.level;
    let id = block_id(host, level, ctx.source);
    match src {
        Source::KineticStress => {
            if id != "create:stressometer" {
                return None;
            }
            let d = data_of(host, level, ctx.source).unwrap_or_default();
            let (cap, stress) = (kw::get_f32(&d, kw::CAPACITY), kw::get_f32(&d, kw::STRESS));
            if cap == 0.0 {
                return Some(0.0);
            }
            Some(match kw::get_i32(ctx.config, "Mode") {
                0 | 1 => stress / cap,
                2 => stress,
                3 => cap,
                4 => cap - stress,
                _ => 0.0,
            })
        }
        Source::RedstonePower => {
            let direct = level.direct_signal_to(host, ctx.source).unwrap_or(0);
            let power = level.block_property(host, ctx.source, "power").and_then(|p| p.parse::<i32>().ok()).unwrap_or(0);
            Some(direct.max(power) as f32 / 15.0)
        }
        Source::FillLevel => {
            if id != "create:stockpile_switch" {
                return None;
            }
            let st = crate::redstone::logic::threshold::State::read(&data_of(host, level, ctx.source).unwrap_or_default());
            let span = (st.max - st.min) as f32;
            Some(((st.current - st.min) as f32 / span).max(0.0))
        }
        _ => None,
    }
}

/// `PercentOrProgressBarDisplaySource.provideLine`.
fn progress_line(host: &dyn ServerHost, src: Source, ctx: &Ctx<'_>, stats: Stats, bar: bool) -> Option<Text> {
    let raw = progress(host, src, ctx)?;
    if !bar {
        return Some(match src {
            Source::KineticStress if kw::get_i32(ctx.config, "Mode") != 1 => {
                let space = if ctx.target == Some(Target::Board) { " " } else { "" };
                lit(format!("{}{space}", number(f64::from(raw)))).append(tr("generic.unit.stress", Vec::new()))
            }
            Source::RedstonePower => lit(((raw * 15.0) as i32).to_string()),
            _ => lit(format!("{}%", ((raw * 100.0) as i32).clamp(0, 100))),
        });
    }
    let label = get_string(ctx.config, "Label");
    let label_size = if label.is_empty() { 0 } else { label.chars().count() as i32 + 1 };
    let mut length = (stats.cols - label_size).min(128);
    if ctx.target == Some(Target::Sign) {
        length = (length as f32 * 6.0 / 9.0) as i32;
    }
    if ctx.target == Some(Target::Board) {
        length = (length as f32 * 7.0 / 9.0) as i32;
    }
    let level = raw.clamp(0.0, 1.0);
    let filled = (level * length as f32) as i32;
    if length < 1 {
        return None;
    }
    Some(lit(format!("{}{}", "\u{2588}".repeat(filled.max(0) as usize), "\u{2592}".repeat((length - filled).max(0) as usize))))
}

/// `getFlapDisplayLayoutName` of a single-line source.
fn layout_name(src: Source, ctx: &Ctx<'_>) -> &'static str {
    use Source::*;
    match src {
        TimeOfDay | StopWatch => "Instant",
        ItemNames => "Number",
        NixieTube if ctx.flap_flag == Some(true) => "Number",
        KineticStress | RedstonePower | FillLevel if progress_mode(src, ctx) == Some(true) => "Progress",
        KineticSpeed | KineticStress | RedstonePower | FillLevel | EnchantPower | AccumulateItems | ItemThroughput
        | CountItems => "Number",
        _ => "Default",
    }
}

/// `createSectionForValue` of a single-line source.
fn section_for_value(src: Source, ctx: &Ctx<'_>, size: i32) -> Section {
    use Source::*;
    let w = size as f32 * MONOSPACE;
    match src {
        TimeOfDay | StopWatch => Section::new(w, "instant", false, false),
        NixieTube if ctx.flap_flag == Some(true) => Section::new(w, "numeric", false, false),
        KineticStress | RedstonePower | FillLevel if progress_mode(src, ctx) == Some(true) => {
            Section::new(w, "pixel", false, false).wide_flaps()
        }
        KineticSpeed | KineticStress | RedstonePower | FillLevel | EnchantPower | AccumulateItems | ItemThroughput
        | CountItems => Section::new(w, "numeric", false, false),
        _ => Section::new(w, "alphabet", false, false),
    }
}

// --- Value lists (`ValueListDisplaySource`). ---

/// `provideEntries`: (value, name), best first.
fn entries(host: &mut dyn ServerHost, src: Source, ctx: &mut Ctx<'_>, max_rows: i32) -> Vec<(i64, Text)> {
    let level = ctx.level;
    let source = ctx.source;
    let max = max_rows.max(0) as usize;
    match src {
        Source::ListItems => {
            if block_id(&*host, level, source) != "create:content_observer" {
                return Vec::new();
            }
            let mut list: Vec<(i64, Text)> = count_items(host, level, source)
                .unwrap_or_default()
                .into_iter()
                .map(|(n, s)| (i64::from(n), item_name(&*host, &s)))
                .collect();
            list.sort_by(|a, b| b.0.cmp(&a.0));
            list.truncate(max);
            list
        }
        Source::ListFluids => {
            if block_id(&*host, level, source) != "create:content_observer" {
                return Vec::new();
            }
            let mut list: Vec<(i64, Text)> =
                count_fluids(host, level, source).unwrap_or_default().into_iter().map(|(n, id)| (n, fluid_name(&id))).collect();
            list.sort_by(|a, b| b.0.cmp(&a.0));
            list.truncate(max);
            list
        }
        Source::Scoreboard => {
            let name = get_string(ctx.config, "Objective");
            super::scores::show(host, &name, max)
        }
        Source::DeathCount => super::scores::deaths(host, max),
        Source::GaugeStatus => gauge_status(&*host, ctx, max),
        _ => Vec::new(),
    }
}

/// `FactoryGaugeDisplaySource.provideEntries` (F6): each gauge wired to the link, its level in
/// storage and a status mark in its colour before the item's name.
fn gauge_status(host: &dyn ServerHost, ctx: &Ctx<'_>, max: usize) -> Vec<(i64, Text)> {
    use crate::packages::gauge::{behaviour, support};
    let Some(data) = data_of(host, ctx.level, ctx.link) else { return Vec::new() };
    let mut out = Vec::new();
    for at in support::linked_gauges(&data) {
        if out.len() >= max {
            break;
        }
        let Some(ps) = behaviour::panels_at(host, ctx.level, at.pos) else { continue };
        let p = ps.get(at.slot);
        if !p.active {
            continue;
        }
        let stack = p.filter_stack(host);
        let max_stack = stack.as_ref().and_then(|s| host.max_stack_size(s.item())).unwrap_or(64) as i32;
        let demand = p.demand(max_stack);
        let mark = if demand == 0 {
            " "
        } else if p.satisfied {
            "\u{2714}"
        } else if p.last_promised != 0 {
            "\u{2191}"
        } else {
            "\u{25aa}"
        };
        let name = stack.as_ref().map_or_else(|| lit(""), |s| item_name(host, s));
        // The name is `RESET`: a sibling of the coloured mark, not its child.
        let text = lit("").append(coloured(lit(format!("{mark} ")), p.ingredient_color(ps.restocker))).append(name);
        out.push((i64::from(p.last_level), text));
    }
    out
}

/// `valueFirst`.
fn value_first(src: Source) -> bool {
    matches!(src, Source::ListItems | Source::GaugeStatus)
}

/// `shortenNumbers`.
fn shorten_numbers(src: Source, ctx: &Ctx<'_>) -> bool {
    match src {
        Source::DeathCount => false,
        _ => kw::get_i32(ctx.config, "Format") == 0,
    }
}

/// `shorten`: the number and its suffix.
fn shorten(number: i64) -> (Text, Text) {
    if number >= 1_000_000 {
        (lit((number / 1_000_000).to_string()), tr("display_source.value_list.million", Vec::new()).append(lit(" ")))
    } else if number >= 1000 {
        (lit((number / 1000).to_string()), tr("display_source.value_list.thousand", Vec::new()).append(lit(" ")))
    } else {
        (lit(number.to_string()), lit(" "))
    }
}

/// `createComponentsFromEntry`.
fn entry_parts(src: Source, ctx: &Ctx<'_>, value: i64, name: Text) -> Vec<Text> {
    let name = name.append(lit(" "));
    if src == Source::ListFluids {
        let (n, unit) = fluid_amount(value, shorten_numbers(src, ctx));
        return vec![lit(n), unit, name];
    }
    if shorten_numbers(src, ctx) {
        let (n, suffix) = shorten(value);
        if value_first(src) { vec![n, suffix, name] } else { vec![name, n, suffix] }
    } else {
        let n = lit(format!("{value} "));
        if value_first(src) { vec![n, name] } else { vec![name, n] }
    }
}

fn join(parts: Vec<Text>) -> Text {
    let mut it = parts.into_iter();
    let mut first = it.next().unwrap_or_default();
    for p in it {
        first = first.append(p);
    }
    first
}

// --- The boiler (`BoilerDisplaySource`). ---

struct BoilerInfo {
    passive: bool,
    passive_heat: bool,
    active: i32,
    max_size: i32,
    max_water: i32,
    min: i32,
    max: i32,
}

fn boiler_info(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<BoilerInfo> {
    let part = crate::fluids::tank::controller_of(host, level, pos)?;
    let data = data_of(host, level, part.pos).unwrap_or_default();
    let b = match data.get(&crate::fluids::boiler::BOILER.into()) {
        Some(Tag::Compound(c)) => c.clone(),
        _ => Compound::new(),
    };
    let size = part.width * part.width * part.height;
    let max_size = (size / 4).min(18);
    let max_water = ((kw::get_f32(&b, "Supply").ceil() as i32) / 10).min(18);
    let passive_heat = kw::get_bool(&b, "PassiveHeat");
    let active = kw::get_i32(&b, "ActiveHeat");
    let heat = if passive_heat { 1 } else { active };
    Some(BoilerInfo {
        passive: passive_heat && max_size > 0 && max_water > 0,
        passive_heat,
        active,
        max_size,
        max_water,
        min: heat.min(max_water.min(max_size)),
        max: heat.max(max_water.max(max_size)),
    })
}

impl BoilerInfo {
    /// `getHeatLevelTextComponent`.
    fn level_text(&self) -> Text {
        let level = self.active.min(self.max_water.min(self.max_size));
        if self.passive {
            tr("boiler.passive", Vec::new())
        } else if level == 0 {
            tr("boiler.idle", Vec::new())
        } else if level == 18 {
            tr("boiler.max_lvl", Vec::new())
        } else {
            tr("boiler.lvl", vec![lit(level.to_string())])
        }
    }

    fn heat(&self) -> i32 {
        if self.passive_heat { 1 } else { self.active }
    }

    /// `blockComponent`.
    fn blocks(&self, level: i32) -> Text {
        let r = |c: &str, n: i32| c.repeat(n.max(0) as usize);
        lit(format!("{}{}{}", r("\u{2588}", self.min), r("\u{2592}", level - self.min), r("\u{2591}", self.max - level)))
    }

    /// `barComponent`.
    fn bars(&self, level: i32) -> Text {
        let bars = |n: i32, rgb: u32| coloured(lit("|".repeat(n.max(0) as usize)), rgb);
        Text::literal("")
            .append(bars((self.min - 1).max(0), 0x00AA00))
            .append(bars(if self.min > 0 { 1 } else { 0 }, 0x55FF55))
            .append(bars((level - self.min).max(0), 0x00AA00))
            .append(bars((self.max - level).max(0), 0xAA0000))
            .append(bars((18 - self.max).min((self.max / 5 + 1) * 5 - self.max).max(0), 0x555555))
    }
}

/// `BoilerDisplaySource.getComponents`: four lines, each a label and its bar.
fn boiler_lines(host: &dyn ServerHost, ctx: &Ctx<'_>, for_flap: bool) -> Vec<Vec<Text>> {
    let Some(b) = boiler_info(host, ctx.level, ctx.source) else {
        return vec![vec![Text::literal("")]];
    };
    let status = tr(if for_flap { "boiler.status" } else { "boiler.status_short" }, vec![b.level_text()]);
    // `labelWidth`: the longest English label (the server has no language).
    let widths = [("size", 4), ("water", 5), ("heat", 4)];
    let lw = 5;
    let mut lines = vec![vec![status]];
    for ((key, w), level) in widths.into_iter().zip([b.max_size, b.max_water, b.heat()]) {
        let label = if for_flap {
            lit(" ".repeat((lw - w) as usize)).append(tr(&format!("boiler.{key}"), Vec::new()))
        } else {
            Text::literal("")
        };
        let bar = if for_flap { b.blocks(level) } else { b.bars(level) };
        lines.push(vec![label, bar]);
    }
    lines
}

// --- The whole source (`DisplaySource`). ---

/// `provideText`: plain lines.
pub fn text(host: &mut dyn ServerHost, src: Source, ctx: &mut Ctx<'_>, stats: Stats) -> Vec<Text> {
    match src {
        Source::Boiler => {
            if stats.rows < 2 {
                return vec![tr("display_source.boiler.not_enough_space", Vec::new())
                    .append(tr("display_source.boiler.for_boiler_status", Vec::new()))];
            }
            if stats.rows < 4 {
                return vec![
                    tr("display_source.boiler.not_enough_space", Vec::new()),
                    tr("display_source.boiler.for_boiler_status", Vec::new()),
                ];
            }
            let lines: Vec<Text> = boiler_lines(&*host, ctx, false).into_iter().map(join).collect();
            if ctx.target == Some(Target::Lectern) {
                let mut it = lines.into_iter();
                let mut first = it.next().unwrap_or_default();
                for l in it {
                    first = first.append(lit("\n")).append(l);
                }
                return vec![first];
            }
            lines
        }
        Source::StationSummary => vec![Text::literal("")],
        Source::ListItems | Source::ListFluids | Source::Scoreboard | Source::DeathCount | Source::GaugeStatus => {
            let book = ctx.target == Some(Target::Lectern);
            let rows = stats.rows * if book { 8 } else { 1 };
            let list: Vec<Text> = entries(host, src, ctx, rows).into_iter().map(|(v, n)| join(entry_parts(src, ctx, v, n))).collect();
            if !book {
                return list;
            }
            // `condensePages`: eight entries a page.
            let mut pages = Vec::new();
            let mut current: Option<Text> = None;
            for (i, e) in list.into_iter().enumerate() {
                current = Some(match current.take() {
                    None => e,
                    Some(c) => {
                        let c = c.append(lit("\n")).append(e);
                        if (i + 1) % 8 == 0 {
                            pages.push(c);
                            continue;
                        }
                        c
                    }
                });
            }
            pages.extend(current);
            pages
        }
        _ => {
            let Some(l) = line(host, src, ctx, stats) else {
                return vec![Text::literal("")];
            };
            let label = get_string(ctx.config, "Label");
            if src.allows_labeling(ctx) && !label.is_empty() {
                return vec![lit(format!("{label} ")).append(l)];
            }
            vec![l]
        }
    }
}

/// `provideFlapDisplayText`: lines in sections.
pub fn flap_text(host: &mut dyn ServerHost, src: Source, ctx: &mut Ctx<'_>, stats: Stats) -> Vec<Vec<Text>> {
    match src {
        Source::Boiler => {
            let not_enough = || {
                vec![vec![tr("display_source.boiler.not_enough_space", Vec::new())], vec![tr("display_source.boiler.for_boiler_status", Vec::new())]]
            };
            if stats.rows < 4 {
                ctx.flap_flag = Some(false);
                return not_enough();
            }
            let lines = boiler_lines(&*host, ctx, true);
            let bar_len = lines.get(1).and_then(|l| l.get(1)).map(|t| t.plain().chars().count()).unwrap_or(0);
            if (stats.cols as f32) * 7.0 < 42.0 + bar_len as f32 * 9.0 {
                ctx.flap_flag = Some(false);
                return not_enough();
            }
            lines
        }
        Source::StationSummary => super::train::summary(ctx, stats),
        Source::ListItems | Source::ListFluids | Source::Scoreboard | Source::DeathCount | Source::GaugeStatus => {
            let list = entries(host, src, ctx, stats.rows);
            ctx.flap_int = list.iter().map(|e| e.0).max().unwrap_or(0).clamp(0, i64::from(i32::MAX)) as i32;
            list.into_iter().map(|(v, n)| entry_parts(src, ctx, v, n)).collect()
        }
        _ => {
            let label = get_string(ctx.config, "Label");
            if src.allows_labeling(ctx) && !label.is_empty() {
                let l = line(host, src, ctx, stats).unwrap_or_default();
                return vec![vec![lit(format!("{label} ")), l]];
            }
            text(host, src, ctx, stats).into_iter().map(|t| vec![t]).collect()
        }
    }
}

/// `loadFlapDisplayLayout(context, flapDisplay, layout, lineIndex)`.
pub fn load_layout(src: Source, ctx: &Ctx<'_>, x_size: i32, layout: &mut Layout, line_index: usize) {
    let max_chars = super::board::max_char_count(x_size, 0);
    let max_chars1 = super::board::max_char_count(x_size, 1);
    match src {
        Source::Boiler => {
            if line_index == 0 || ctx.flap_flag == Some(false) {
                if !layout.is("Default") {
                    *layout = Layout::default_for(max_chars);
                }
                return;
            }
            if !layout.is("Boiler") {
                let label = 5.0 * MONOSPACE;
                let space = max_chars1 as f32 * MONOSPACE;
                layout.configure(
                    "Boiler",
                    vec![Section::new(label, "alphabet", false, true), Section::new(space - label, "pixel", false, false).wide_flaps()],
                );
            }
        }
        Source::StationSummary => super::train::summary_layout(ctx, x_size, layout),
        Source::ListFluids => {
            let shorten = shorten_numbers(src, ctx);
            let length = fluid_amount_string(i64::from(ctx.flap_int), shorten).chars().count() as i32;
            let key = format!("FluidList_{length}");
            if !layout.is(&key) {
                let number_len = max_chars1.min((length - 2).max(3));
                let name_len = (max_chars1 - number_len - 2).max(0);
                layout.configure(
                    &key,
                    vec![
                        Section::new(MONOSPACE * number_len as f32, "number", false, false).right_aligned(),
                        Section::new(14.0, "fluid_units", true, true),
                        Section::new(MONOSPACE * name_len as f32, "alphabet", false, false),
                    ],
                );
            }
        }
        Source::ListItems | Source::Scoreboard | Source::DeathCount | Source::GaugeStatus => {
            let vf = value_first(src);
            let short = shorten_numbers(src, ctx);
            let format = if short { 0 } else { 4.max(1 + (f64::from(ctx.flap_int.max(1))).log10() as i32) };
            let key = format!("ValueList_{vf}_{format}");
            if !layout.is(&key) {
                let number_len = max_chars1.min(3.max(format));
                let name_len = (max_chars1 - number_len - i32::from(short)).max(0);
                let name = Section::new(MONOSPACE * name_len as f32, "alphabet", false, !vf);
                let value = Section::new(MONOSPACE * number_len as f32, "number", false, !short && vf).right_aligned();
                if short {
                    let suffix = Section::new(MONOSPACE, "shortened_numbers", false, vf);
                    layout.configure(&key, if vf { vec![value, suffix, name] } else { vec![name, value, suffix] });
                } else {
                    layout.configure(&key, if vf { vec![value, name] } else { vec![name, value] });
                }
            }
        }
        _ => {
            // `SingleLineDisplaySource.loadFlapDisplayLayout`.
            let key = layout_name(src, ctx);
            let label = get_string(ctx.config, "Label");
            if !src.allows_labeling(ctx) || label.is_empty() {
                if !layout.is(key) {
                    layout.configure(key, vec![section_for_value(src, ctx, max_chars)]);
                }
                return;
            }
            let n = label.chars().count() as i32;
            let name = format!("{n}_Labeled_{key}");
            if !layout.is(&name) {
                let label_section = Section::new(max_chars.min(n + 1) as f32 * MONOSPACE, "alphabet", false, false);
                if n + 1 < max_chars {
                    layout.configure(&name, vec![label_section, section_for_value(src, ctx, max_chars - n - 1)]);
                } else {
                    layout.configure(&name, vec![label_section]);
                }
            }
        }
    }
}

/// `onSignalReset`.
pub fn on_signal_reset(host: &dyn ServerHost, src: Source, ctx: &mut Ctx<'_>) {
    match src {
        Source::StopWatch => {
            let now = ctx.level.game_time(host).unwrap_or(0);
            ctx.config.insert("StartTime".into(), Tag::Long(now));
        }
        Source::AccumulateItems => {
            ctx.config.remove(&"Collected".into());
        }
        _ => {}
    }
}

/// `populateData`: a new source's defaults.
pub fn populate(src: Source, config: &mut Compound, station_name: Option<String>) {
    if src == Source::StationSummary {
        if config.get(&"PlatformColumn".into()).is_none() {
            config.insert("PlatformColumn".into(), Tag::Int(3));
        }
        if config.get(&"NameColumn".into()).is_none() {
            config.insert("NameColumn".into(), Tag::Int(50));
        }
        // An empty filter (the screen's first open shows no name yet) counts as unset.
        if matches!(config.get(&"Filter".into()), Some(Tag::String(f)) if f.to_string_lossy().is_empty()) {
            config.remove(&"Filter".into());
        }
        if config.get(&"Filter".into()).is_none()
            && let Some(n) = station_name
        {
            config.insert("Filter".into(), Tag::String(n.as_str().into()));
        }
    }
}

/// `AccumulatedItemCountDisplaySource.itemReceived` and `ItemThroughputDisplaySource.itemReceived`:
/// true when the link must update.
pub fn item_received(src: Source, config: &mut Compound, now: i64, amount: i32) -> bool {
    match src {
        Source::AccumulateItems => {
            let c = kw::get_i32(config, "Collected");
            config.insert("Collected".into(), Tag::Int(c + amount));
            true
        }
        Source::ItemThroughput => {
            let Some(Tag::Long(previous)) = config.get(&"LastReceived".into()).cloned() else {
                config.insert("LastReceived".into(), Tag::Long(now));
                return false;
            };
            let mut rates: Vec<f32> = match config.get(&"PrevRates".into()) {
                Some(Tag::List(l)) if l.len() == 10 => l.iter().map(|t| if let Tag::Float(f) = t { f32::from_bits(*f) } else { -1.0f32 }).collect(),
                _ => vec![-1.0; 10],
            };
            let index = kw::get_i32(config, "Index").rem_euclid(10);
            let dt = (now - previous) as f64;
            rates[index as usize] = if dt == 0.0 { f32::INFINITY } else { (f64::from(amount) / dt) as f32 };
            let valid: Vec<f32> = rates.iter().copied().filter(|r| *r >= 0.0).collect();
            config.remove(&"Rate".into());
            if !valid.is_empty() {
                config.insert("Rate".into(), Tag::Float((valid.iter().sum::<f32>() / valid.len() as f32).to_bits()));
            }
            config.remove(&"Inactive".into());
            config.insert("LastReceivedAmount".into(), Tag::Int(amount));
            config.insert("LastReceived".into(), Tag::Long(now));
            config.insert("Index".into(), Tag::Int(index + 1));
            config.insert("PrevRates".into(), Tag::List(rates.into_iter().map(|r| Tag::Float(r.to_bits())).collect()));
            true
        }
        _ => false,
    }
}

// --- A smart observer's view (`InvManipulationBehaviour`, `TankManipulationBehaviour`). ---

fn observer_target(host: &dyn ServerHost, level: LevelRef, observer: [i32; 3]) -> Option<([i32; 3], Option<Compound>)> {
    let s = level.block_state(host, observer)?;
    let target = crate::redstone::logic::observer::offset(observer, crate::redstone::logic::observer::target_h(host, s));
    let filter = data_of(host, level, observer).and_then(|d| crate::logistics::filter::of_nbt(&d));
    Some((target, filter))
}

/// `CountedItemStackList`: each distinct stack the filter takes and how many.
fn count_items(host: &mut dyn ServerHost, level: LevelRef, observer: [i32; 3]) -> Option<Vec<(i32, ItemStack)>> {
    let (target, filter) = observer_target(&*host, level, observer)?;
    let handler = level.capability(host, &ITEMS, target, None)?;
    let mut out: Vec<(i32, ItemStack)> = Vec::new();
    for i in 0..handler.size(host).min(4096) {
        let n = handler.amount(host, i);
        if n == 0 {
            continue;
        }
        let Some(r) = handler.resource(host, i) else { continue };
        let stack = r.as_stack();
        if filter.as_ref().is_some_and(|f| !crate::logistics::filter::test(&*host, f, stack)) {
            continue;
        }
        let saved = stack.to_nbt(&*host).map(|mut c| {
            c.remove(&"count".into());
            c
        });
        let same = out.iter_mut().find(|(_, s)| {
            s.to_nbt(&*host).map(|mut c| {
                c.remove(&"count".into());
                c
            }) == saved
        });
        match same {
            Some(e) => e.0 += n as i32,
            None => out.push((n as i32, stack.clone())),
        }
    }
    Some(out)
}

/// Each fluid the filter takes, with its total (`FluidListDisplaySource`).
fn count_fluids(host: &mut dyn ServerHost, level: LevelRef, observer: [i32; 3]) -> Option<Vec<(i64, String)>> {
    let (target, filter) = observer_target(&*host, level, observer)?;
    let handler = level.capability(host, &FLUIDS, target, None)?;
    let mut out: Vec<(i64, String)> = Vec::new();
    for i in 0..handler.size(host).min(256) {
        let amount = handler.amount(host, i);
        if amount == 0 {
            continue;
        }
        let Some(r) = handler.resource(host, i) else { continue };
        let stack = r.to_stack(amount);
        if let Some(f) = &filter
            && !crate::logistics::filter::test_fluid(host, f, &stack)
        {
            continue;
        }
        let Some(id) = crate::fluids::fluid_id(&*host, &stack) else { continue };
        match out.iter_mut().find(|e| e.1 == id) {
            Some(e) => e.0 += i64::from(amount),
            None => out.push((i64::from(amount), id)),
        }
    }
    Some(out)
}

/// `PackageAddressDisplaySource.provideLine`: the first package the filter takes.
fn package_address(host: &mut dyn ServerHost, level: LevelRef, observer: [i32; 3]) -> Option<String> {
    let (target, filter) = observer_target(&*host, level, observer)?;
    let handler = level.capability(host, &ITEMS, target, None)?;
    for i in 0..handler.size(host).min(4096) {
        if handler.amount(host, i) == 0 {
            continue;
        }
        let Some(r) = handler.resource(host, i) else { continue };
        let stack = r.as_stack();
        if crate::packages::boxes::package::is_package(&*host, stack)
            && filter.as_ref().is_none_or(|f| crate::logistics::filter::test(&*host, f, stack))
        {
            return Some(crate::packages::boxes::package::address(stack));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `LangNumberFormat`: thousands grouped, two decimals at most, no trailing zeros.
    #[test]
    fn numbers() {
        assert_eq!(number(0.0), "0");
        assert_eq!(number(1234.5), "1,234.5");
        assert_eq!(number(256.0), "256");
        assert_eq!(number(0.123), "0.12");
        assert_eq!(number(-64.0), "-64");
        assert_eq!(number(1_000_000.0), "1,000,000");
    }

    /// The stopwatch pads minutes with a space under an hour, with a zero above.
    #[test]
    fn stopwatch_format() {
        assert_eq!(stopwatch(0), " 0:00");
        assert_eq!(stopwatch(20 * 75), " 1:15");
        assert_eq!(stopwatch(20 * 3600 + 20 * 65), " 1:01:05");
    }

    #[test]
    fn legacy_ids() {
        assert_eq!(Source::parse("create:stressometer_source_kinetic_stress"), Some(Source::KineticStress));
        assert_eq!(Source::parse("create:red_seat_source_entity_name"), Some(Source::EntityName));
        assert_eq!(Source::parse("create:list_items"), Some(Source::ListItems));
        assert_eq!(Source::parse("create:nope"), None);
    }

    #[test]
    fn block_sources() {
        assert_eq!(by_id("create:stressometer"), vec![Source::KineticStress]);
        assert_eq!(by_id("create:content_observer").len(), 5);
        assert_eq!(by_id("create:lime_seat"), vec![Source::EntityName]);
        assert_eq!(by_id("create:red_nixie_tube"), vec![Source::NixieTube]);
        assert_eq!(by_id("minecraft:target"), vec![Source::RedstonePower]);
        assert!(by_id("minecraft:stone").is_empty());
    }
}
