//! The saved train model: the data half of `Train`, `Carriage`, `CarriageBogey` and
//! `TravellingPoint`, written with Create's keys (`Train.write`, `Carriage.write`,
//! `CarriageBogey.write`, `TravellingPoint.write`) in the world's `trains.dat` (Create keeps them
//! in `create_tracks`' `Trains` list; the graph's file is T2's, so trains have their own, with its
//! own `DimensionPalette`).
//!
//! A carriage is one moving structure of kind [`CARRIAGE_KIND`]; its engine id is kept in the
//! carriage's `HorizonStructure`. Keys this model doesn't know (T4's motion, T7's schedule
//! runtime and navigation) are kept as they were read: `extra` holds them.

use std::sync::Arc;

use mod_api::{Compound, Host, ServerHost, Tag};

use crate::saved::{Saved, SavedData};
use crate::trains::graph::location::{NodeLoc, Palette};
use crate::trains::graph::model::{double, uuid_of, uuid_string, uuid_tag};

/// The moving structure kind of a carriage (`AllContraptionTypes.CARRIAGE`).
pub const CARRIAGE_KIND: &str = "create:carriage";

/// `TrainIconType.REGISTRY`, in Create's order: id and the icon's place on `gui/assemble`.
pub const ICONS: [(&str, f32, f32); 3] =
    [("create:traditional", 2.0, 205.0), ("create:electric", 2.0, 216.0), ("create:modern", 2.0, 227.0)];

/// `TrainIconType.getIconWidth`.
pub fn icon_width(length_or_engine: i32) -> f32 {
    match length_or_engine {
        -2 | -1 => 19.0,
        l if l < 3 => 7.0,
        l if l < 9 => 13.0,
        _ => 19.0,
    }
}

/// `TrainIconType.getIconOffset`.
pub fn icon_offset(length_or_engine: i32) -> f32 {
    match length_or_engine {
        -2 => 0.0,
        -1 => 62.0,
        l if l < 3 => 34.0,
        l if l < 9 => 20.0,
        _ => 42.0,
    }
}

/// A `TravellingPoint`: the edge `nodes[0] → nodes[1]` and the distance along it from the first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Point {
    pub nodes: Option<[NodeLoc; 2]>,
    pub position: f64,
    pub upside_down: bool,
}

impl Point {
    pub fn write(&self, palette: &mut Palette) -> Compound {
        let mut c = Compound::new();
        let Some(nodes) = &self.nodes else { return c };
        c.insert(
            "Nodes".into(),
            Tag::List(vec![Tag::Compound(nodes[0].write(palette)), Tag::Compound(nodes[1].write(palette))]),
        );
        c.insert("Position".into(), Tag::Double(self.position.to_bits()));
        c.insert("UpsideDown".into(), Tag::Byte(i8::from(self.upside_down)));
        c
    }

    pub fn read(c: &Compound, palette: &Palette) -> Point {
        let nodes = match c.get(&"Nodes".into()) {
            Some(Tag::List(l)) if l.len() == 2 => match (&l[0], &l[1]) {
                (Tag::Compound(a), Tag::Compound(b)) => Some([NodeLoc::read(a, palette), NodeLoc::read(b, palette)]),
                _ => None,
            },
            _ => None,
        };
        Point { nodes, position: double(c, "Position"), upside_down: flag(c, "UpsideDown") }
    }
}

/// A `CarriageBogey`: its block, its two wheel points and its `BogeyData`.
#[derive(Clone, Debug)]
pub struct Bogey {
    /// The bogey block (`create:small_bogey`).
    pub kind: String,
    pub points: [Point; 2],
    pub upside_down: bool,
    pub data: Compound,
}

impl Bogey {
    pub fn new(kind: &str, upside_down: bool, mut data: Compound, points: [Point; 2]) -> Bogey {
        if !data.contains_key(&"BogeyStyle".into()) {
            data.insert("BogeyStyle".into(), Tag::String(super::bogey::STANDARD_STYLE.into()));
        }
        data.insert("UpsideDown".into(), Tag::Byte(i8::from(upside_down)));
        Bogey { kind: kind.to_owned(), points, upside_down, data }
    }

    pub fn write(&self, palette: &mut Palette) -> Compound {
        let mut c = Compound::new();
        c.insert("Type".into(), Tag::String(self.kind.as_str().into()));
        c.insert(
            "Points".into(),
            Tag::List(self.points.iter().map(|p| Tag::Compound(p.write(palette))).collect()),
        );
        c.insert("UpsideDown".into(), Tag::Byte(i8::from(self.upside_down)));
        c.insert("BogeyData".into(), Tag::Compound(self.data.clone()));
        c
    }

    pub fn read(c: &Compound, palette: &Palette) -> Bogey {
        let points = match c.get(&"Points".into()) {
            Some(Tag::List(l)) if l.len() == 2 => {
                let p = |t: &Tag| match t {
                    Tag::Compound(c) => Point::read(c, palette),
                    _ => Point::default(),
                };
                [p(&l[0]), p(&l[1])]
            }
            _ => [Point::default(), Point::default()],
        };
        let data = match c.get(&"BogeyData".into()) {
            Some(Tag::Compound(d)) => d.clone(),
            _ => Compound::new(),
        };
        Bogey::new(&string(c, "Type"), flag(c, "UpsideDown"), data, points)
    }
}

/// A `Carriage`: one or two bogeys, the distance between them, and its moving structure.
#[derive(Clone, Debug)]
pub struct Carriage {
    pub bogeys: (Bogey, Option<Bogey>),
    /// `bogeySpacing`.
    pub spacing: i32,
    /// The engine id of its structure (0: none).
    pub structure: u64,
    /// Keys of `Carriage.write` this model keeps unread (`Stalled`, conductors, positioning).
    pub extra: Compound,
}

impl Carriage {
    pub fn write(&self, palette: &mut Palette) -> Compound {
        let mut c = self.extra.clone();
        c.insert("FirstBogey".into(), Tag::Compound(self.bogeys.0.write(palette)));
        match &self.bogeys.1 {
            Some(b) => {
                c.insert("SecondBogey".into(), Tag::Compound(b.write(palette)));
            }
            None => {
                c.remove(&"SecondBogey".into());
            }
        }
        c.insert("Spacing".into(), Tag::Int(self.spacing));
        for k in ["FrontConductor", "BackConductor", "Stalled"] {
            if !c.contains_key(&k.into()) {
                c.insert(k.into(), Tag::Byte(0));
            }
        }
        c.insert("HorizonStructure".into(), Tag::Long(self.structure as i64));
        c
    }

    pub fn read(c: &Compound, palette: &Palette) -> Carriage {
        let bogey = |k: &str| match c.get(&k.into()) {
            Some(Tag::Compound(b)) => Some(Bogey::read(b, palette)),
            _ => None,
        };
        let mut extra = c.clone();
        for k in ["FirstBogey", "SecondBogey", "Spacing", "HorizonStructure"] {
            extra.remove(&k.into());
        }
        Carriage {
            bogeys: (bogey("FirstBogey").unwrap_or_else(|| Bogey::new("create:small_bogey", false, Compound::new(), Default::default())), bogey("SecondBogey")),
            spacing: int(c, "Spacing"),
            structure: match c.get(&"HorizonStructure".into()) {
                Some(Tag::Long(v)) => *v as u64,
                _ => 0,
            },
            extra,
        }
    }

    /// `leadingBogey().isUpsideDown()`.
    pub fn leading_upside_down(&self) -> bool {
        self.bogeys.0.upside_down
    }
}

/// A train's name: Create's `train.unnamed` until the player names it.
#[derive(Clone, Debug, PartialEq)]
pub enum Name {
    Unnamed,
    Literal(String),
}

impl Name {
    /// `Component.Serializer.toJson`.
    pub fn json(&self) -> String {
        match self {
            Name::Unnamed => r#"{"translate":"create.train.unnamed"}"#.to_owned(),
            Name::Literal(s) => json_string(s),
        }
    }

    /// `Component.Serializer.fromJson` for what Create writes: a string, `{"text":..}` or
    /// `{"translate":"create.train.unnamed"}`.
    pub fn from_json(s: &str) -> Name {
        let t = s.trim();
        if t.starts_with('"') {
            return Name::Literal(unjson_string(t));
        }
        if let Some(i) = t.find("\"text\"") {
            let rest = t[i + 6..].trim_start().trim_start_matches(':').trim_start();
            return Name::Literal(unjson_string(rest));
        }
        Name::Unnamed
    }

    /// The text for messages and screens.
    pub fn text(&self) -> mod_api::Text {
        match self {
            Name::Unnamed => mod_api::Text::translate("create.train.unnamed", Vec::new()),
            Name::Literal(s) => mod_api::Text::literal(s.clone()),
        }
    }

    /// `name.getString()` on the server (English for the unnamed default, as the lang has it).
    pub fn plain(&self) -> String {
        match self {
            Name::Unnamed => "Unnamed Train".to_owned(),
            Name::Literal(s) => s.clone(),
        }
    }
}

fn json_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The first JSON string in `s` (which starts at its opening quote).
fn unjson_string(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars();
    if chars.next() != Some('"') {
        return out;
    }
    while let Some(c) = chars.next() {
        match c {
            '"' => break,
            '\\' => match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('u') => {
                    let hex: String = chars.by_ref().take(4).collect();
                    if let Some(c) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                        out.push(c);
                    }
                }
                Some(c) => out.push(c),
                None => break,
            },
            c => out.push(c),
        }
    }
    out
}

/// A `Train` (its saved half).
#[derive(Clone, Debug)]
pub struct Train {
    pub id: u128,
    pub owner: Option<u128>,
    pub graph: Option<u128>,
    pub carriages: Vec<Carriage>,
    /// `carriageSpacing`: from one carriage's first bogey to the next one's.
    pub carriage_spacing: Vec<i32>,
    pub double_ended: bool,
    pub icon: String,
    pub map_color: i32,
    pub name: Name,
    /// `currentStation`: the station it waits at.
    pub station: Option<u128>,
    pub backwards: bool,
    pub derailed: bool,
    pub speed: f64,
    /// `Train.write`'s other keys, kept as read.
    pub extra: Compound,
}

impl Train {
    pub fn new(id: u128, owner: Option<u128>, graph: Option<u128>, carriages: Vec<Carriage>, spacing: Vec<i32>, double_ended: bool) -> Train {
        Train {
            id,
            owner,
            graph,
            carriages,
            carriage_spacing: spacing,
            double_ended,
            icon: ICONS[0].0.to_owned(),
            map_color: 0,
            name: Name::Unnamed,
            station: None,
            backwards: false,
            derailed: false,
            speed: 0.0,
            extra: Compound::new(),
        }
    }

    pub fn write(&self, palette: &mut Palette) -> Compound {
        let mut c = self.extra.clone();
        c.insert("Id".into(), uuid_tag(self.id));
        match self.owner {
            Some(o) => c.insert("Owner".into(), uuid_tag(o)),
            None => c.remove(&"Owner".into()),
        };
        match self.graph {
            Some(g) => c.insert("Graph".into(), uuid_tag(g)),
            None => c.remove(&"Graph".into()),
        };
        c.insert(
            "Carriages".into(),
            Tag::List(self.carriages.iter().map(|k| Tag::Compound(k.write(palette))).collect()),
        );
        c.insert("CarriageSpacing".into(), Tag::IntArray(self.carriage_spacing.clone()));
        c.insert("DoubleEnded".into(), Tag::Byte(i8::from(self.double_ended)));
        c.insert("Speed".into(), Tag::Double(self.speed.to_bits()));
        for k in ["Throttle", "TargetSpeed"] {
            if !c.contains_key(&k.into()) {
                c.insert(k.into(), Tag::Double(if k == "Throttle" { 1.0f64 } else { 0.0 }.to_bits()));
            }
        }
        if !c.contains_key(&"Fuel".into()) {
            c.insert("Fuel".into(), Tag::Int(0));
        }
        c.insert("IconType".into(), Tag::String(self.icon.as_str().into()));
        c.insert("MapColorIndex".into(), Tag::Int(self.map_color));
        c.insert("Name".into(), Tag::String(self.name.json().as_str().into()));
        match self.station {
            Some(s) => c.insert("Station".into(), uuid_tag(s)),
            None => c.remove(&"Station".into()),
        };
        c.insert("Backwards".into(), Tag::Byte(i8::from(self.backwards)));
        c.insert("Derailed".into(), Tag::Byte(i8::from(self.derailed)));
        for k in ["SignalBlocks", "ReservedSignalBlocks", "OccupiedObservers", "MigratingPoints"] {
            if !c.contains_key(&k.into()) {
                c.insert(k.into(), Tag::List(Vec::new()));
            }
        }
        c
    }

    pub fn read(c: &Compound, palette: &Palette) -> Option<Train> {
        let id = c.get(&"Id".into()).and_then(uuid_of)?;
        let carriages: Vec<Carriage> = match c.get(&"Carriages".into()) {
            Some(Tag::List(l)) => l
                .iter()
                .filter_map(|t| match t {
                    Tag::Compound(k) => Some(Carriage::read(k, palette)),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        };
        let spacing = match c.get(&"CarriageSpacing".into()) {
            Some(Tag::IntArray(v)) => v.clone(),
            _ => Vec::new(),
        };
        let mut extra = c.clone();
        for k in [
            "Id", "Owner", "Graph", "Carriages", "CarriageSpacing", "DoubleEnded", "Speed", "IconType",
            "MapColorIndex", "Name", "Station", "Backwards", "Derailed",
        ] {
            extra.remove(&k.into());
        }
        let icon = string(c, "IconType");
        Some(Train {
            id,
            owner: c.get(&"Owner".into()).and_then(uuid_of),
            graph: c.get(&"Graph".into()).and_then(uuid_of),
            carriages,
            carriage_spacing: spacing,
            double_ended: flag(c, "DoubleEnded"),
            icon: if ICONS.iter().any(|(i, _, _)| *i == icon) { icon } else { ICONS[0].0.to_owned() },
            map_color: int(c, "MapColorIndex"),
            name: Name::from_json(&string(c, "Name")),
            station: c.get(&"Station".into()).and_then(uuid_of),
            backwards: flag(c, "Backwards"),
            derailed: flag(c, "Derailed"),
            speed: double(c, "Speed"),
            extra,
        })
    }

    /// The structures of its carriages, in order.
    pub fn structures(&self) -> impl Iterator<Item = u64> + '_ {
        self.carriages.iter().map(|c| c.structure)
    }
}

/// Every train of the world.
#[derive(Default)]
pub struct Trains {
    pub trains: Vec<Train>,
}

impl SavedData for Trains {
    const FILE: &'static str = "trains.dat";

    fn load(nbt: &Compound) -> Self {
        let palette = Palette::read(nbt);
        let trains = match nbt.get(&"Trains".into()) {
            Some(Tag::List(l)) => l
                .iter()
                .filter_map(|t| match t {
                    Tag::Compound(c) => Train::read(c, &palette),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        };
        Trains { trains }
    }

    fn save(&self) -> Compound {
        let mut palette = Palette::default();
        let mut nbt = Compound::new();
        let list = self.trains.iter().map(|t| Tag::Compound(t.write(&mut palette))).collect();
        nbt.insert("Trains".into(), Tag::List(list));
        palette.write(&mut nbt);
        nbt
    }
}

impl Trains {
    pub fn get(&self, id: u128) -> Option<&Train> {
        self.trains.iter().find(|t| t.id == id)
    }

    pub fn get_mut(&mut self, id: u128) -> Option<&mut Train> {
        self.trains.iter_mut().find(|t| t.id == id)
    }

    /// The train waiting at station `station` (`GlobalStation.getPresentTrain`).
    pub fn at_station(&self, station: u128) -> Option<&Train> {
        self.trains.iter().find(|t| t.station == Some(station))
    }

    /// The train one of whose carriages is structure `structure`.
    pub fn of_structure(&self, structure: u64) -> Option<(&Train, usize)> {
        self.trains
            .iter()
            .find_map(|t| t.carriages.iter().position(|c| c.structure == structure).map(|i| (t, i)))
    }

    pub fn remove(&mut self, id: u128) -> Option<Train> {
        let i = self.trains.iter().position(|t| t.id == id)?;
        Some(self.trains.remove(i))
    }
}

/// The world's trains (`GlobalRailwayManager.trains`).
pub static TRAINS: Saved<Trains> = Saved::new();

/// Reads the trains (server only).
pub fn with<R>(host: &dyn ServerHost, f: impl FnOnce(&Trains) -> R) -> R {
    TRAINS.with(host, f)
}

/// Changes the trains (server only); saved with the world.
pub fn with_mut<R>(host: &dyn ServerHost, f: impl FnOnce(&mut Trains) -> R) -> R {
    TRAINS.with_mut(host, f)
}

fn flag(c: &Compound, k: &str) -> bool {
    matches!(c.get(&k.into()), Some(Tag::Byte(b)) if *b != 0)
}

fn int(c: &Compound, k: &str) -> i32 {
    match c.get(&k.into()) {
        Some(Tag::Int(i)) => *i,
        Some(Tag::Byte(b)) => i32::from(*b),
        Some(Tag::Short(s)) => i32::from(*s),
        _ => 0,
    }
}

fn string(c: &Compound, k: &str) -> String {
    match c.get(&k.into()) {
        Some(Tag::String(s)) => s.to_string_lossy().into_owned(),
        _ => String::new(),
    }
}

/// `DumpRailwaysCommand.fillReport`'s trains: their count, then the lines of the five nearest
/// to `at` in `dimension` (text, colour).
pub fn report(host: &dyn ServerHost, dimension: &str, at: [f64; 3]) -> (usize, Vec<(String, u32)>) {
    let trains: Vec<Train> = with(host, |t| t.trains.clone());
    let mut out: Vec<(String, u32)> = Vec::new();
    if trains.is_empty() {
        return (0, out);
    }
    let position = |t: &Train| -> Option<[f64; 3]> {
        let id = t.carriages.first()?.structure;
        let info = host.structure_info(mod_api::MovingStructureId::from_raw(id))?;
        Some(info.pose.position)
    };
    let mut sorted: Vec<(f64, &Train)> = trains
        .iter()
        .map(|t| {
            let d = position(t).map_or(f64::MAX, |p| (0..3).map(|i| (p[i] - at[i]).powi(2)).sum());
            (d, t)
        })
        .collect();
    sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
    let _ = dimension;
    out.push(("Nearest Trains: ".into(), 16756064));
    out.push((String::new(), 0xFFFFFF));
    let names = super::station::station_names(host);
    for (_, t) in sorted.iter().take(5) {
        out.push((format!("┬{}: {}, {} Wagons", &uuid_string(t.id)[..5], t.name.plain(), t.carriages.len()), 16773103));
        if t.derailed {
            out.push(("├─Derailed".into(), 16756064));
        } else if let Some(g) = t.graph {
            out.push((format!("├─On Track: {}", &uuid_string(g)[..5]), 11192544));
        }
        if let Some(owner) = t.owner
            && let Some(player) = host.player(owner)
            && let Some(name) = player.entity().name(host)
        {
            out.push((format!("├─Owned by {name}"), 11192544));
        }
        if let Some(s) = t.station {
            let name = names.iter().find(|(id, _)| *id == s).map_or("Track Station".to_owned(), |(_, n)| n.clone());
            out.push((format!("├─Waiting at: {name}"), 11192544));
        }
        out.push(("├─Idle, No Schedule".into(), 8955319));
        if let Some(p) = position(t) {
            let b = p.map(|v| v.floor() as i32);
            out.push((format!("├─In {} near [{}, {}, {}]", dimension_of(host, t), b[0], b[1], b[2]), 7046804));
        }
        out.push((String::new(), 0xFFFFFF));
    }
    if trains.len() > 5 {
        out.push(("[...]".into(), 0xFFFFFF));
        out.push((String::new(), 0xFFFFFF));
    }
    (trains.len(), out)
}

fn dimension_of(host: &dyn ServerHost, t: &Train) -> String {
    t.carriages
        .first()
        .and_then(|c| host.structure_info(mod_api::MovingStructureId::from_raw(c.structure)))
        .map(|i| i.dimension.to_string())
        .unwrap_or_else(|| "minecraft:overworld".to_owned())
}

/// A train's carriage structures, newest data: whether every structure is still there.
pub fn structures_present(host: &dyn ServerHost, t: &Train) -> bool {
    t.carriages
        .iter()
        .all(|c| host.structure_info(mod_api::MovingStructureId::from_raw(c.structure)).is_some())
}

#[allow(dead_code)]
fn _arc(_: Arc<str>) {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trains::graph::location::{OVERWORLD, dim};

    #[test]
    fn a_train_reads_back_what_it_wrote() {
        let d = dim(OVERWORLD);
        let a = NodeLoc::new([0.0, 64.0, 0.0], &d);
        let b = NodeLoc::new([8.0, 64.0, 0.0], &d);
        let point = |p: f64| Point { nodes: Some([a.clone(), b.clone()]), position: p, upside_down: false };
        let bogey = Bogey::new("create:small_bogey", false, Compound::new(), [point(1.5), point(3.5)]);
        let carriage = Carriage { bogeys: (bogey.clone(), Some(bogey)), spacing: 5, structure: 7, extra: Compound::new() };
        let mut t = Train::new(42, Some(9), Some(3), vec![carriage], Vec::new(), false);
        t.name = Name::Literal("Ex \"press\"".into());
        t.station = Some(11);
        let mut palette = Palette::default();
        let c = t.write(&mut palette);
        let back = Train::read(&c, &palette).unwrap();
        assert_eq!(back.name, t.name);
        assert_eq!(back.station, Some(11));
        assert_eq!(back.carriages.len(), 1);
        assert_eq!(back.carriages[0].spacing, 5);
        assert_eq!(back.carriages[0].structure, 7);
        assert_eq!(back.carriages[0].bogeys.0.points[1].position, 3.5);
        assert!(back.carriages[0].bogeys.1.is_some());
        assert_eq!(Name::from_json(r#"{"translate":"create.train.unnamed"}"#), Name::Unnamed);
        assert_eq!(Name::from_json(r#"{"text":"Hi"}"#), Name::Literal("Hi".into()));
    }
}
