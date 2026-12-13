//! Display boards (`FlapDisplayBlock`, `FlapDisplayBlockEntity`, `FlapDisplayLayout`,
//! `FlapDisplaySection`): the server half. The drawing and the flap animation are in
//! [`super::board_draw`].
//!
//! A board is a kinetic block with a shaftless cog on its facing axis. Boards facing the same way
//! join into one screen: `up`/`down` tell whether the board above/below belongs to the same
//! column (`updateColumn`), and the top-left board (seen from the front) is the controller
//! (`updateControllerStatus`), which keeps the screen's size and its lines. Each screen row holds
//! two lines; a line is a layout of sections, each a run of flaps cycling through one alphabet.
//!
//! Block entity data, in Create's keys, on the controller: `Controller`, `XSize`, `YSize`,
//! `Display<i>` (`Key`, `Sections`: `Width`, `Cycle`, the markers `RightAligned`, `SingleFlap`,
//! `Gap`, `Wide`, and `Text`), `CustomLine<i>`, `GlowingLine<i>`, `Dye<i>`. Create writes `Text`
//! as a JSON string; the port writes the component's tag and reads both. Line reservations of
//! display links are kept in `DisplayLink` (`Line<i>`: the link's packed position), as Create's
//! persistent data.

use mod_api::{BlockState, BlockUpdateFlags, Compound, Host, LevelHost, LevelRef, ServerHost, Tag, Text};


use crate::kinetics::geometry::{Axis, Dir};
use crate::kinetics::world as kw;
use crate::redstone::logic::observer::{clockwise, offset};

pub const BLOCK: &str = "create:display_board";
pub const CONTROLLER: &str = "Controller";
pub const X_SIZE: &str = "XSize";
pub const Y_SIZE: &str = "YSize";
/// `FlapDisplaySection.MONOSPACE`.
pub const MONOSPACE: f32 = 7.0;
pub const WIDE_MONOSPACE: f32 = 9.0;
/// `CKinetics.mediumSpeed`: a board needs this much to run (`SpeedLevel.MEDIUM`).
pub const MEDIUM_SPEED: f32 = 30.0;
/// Most lines a screen can have (32 rows in Create's walk, two lines a row).
pub const MAX_LINES: usize = 64;

/// One run of flaps (`FlapDisplaySection`).
#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub width: f32,
    pub cycle: String,
    pub single_flap: bool,
    pub gap: bool,
    pub right: bool,
    pub wide: bool,
    /// The text component, as its tag.
    pub text: Option<Tag>,
}

impl Section {
    pub fn new(width: f32, cycle: &str, single_flap: bool, gap: bool) -> Section {
        Section { width, cycle: cycle.into(), single_flap, gap, right: false, wide: false, text: None }
    }

    pub fn right_aligned(mut self) -> Section {
        self.right = true;
        self
    }

    pub fn wide_flaps(mut self) -> Section {
        self.wide = true;
        self
    }

    /// `spinning.length`: the flaps it has.
    pub fn flaps(&self) -> usize {
        if self.single_flap { 1 } else { (self.width / MONOSPACE).max(0.0) as usize }
    }

    fn write(&self) -> Compound {
        let mut c = Compound::new();
        c.insert("Width".into(), kw::f32_tag(self.width));
        c.insert("Cycle".into(), Tag::String(self.cycle.as_str().into()));
        for (on, key) in [(self.right, "RightAligned"), (self.single_flap, "SingleFlap"), (self.gap, "Gap"), (self.wide, "Wide")] {
            if on {
                c.insert(key.into(), kw::bool_tag(true));
            }
        }
        if let Some(t) = &self.text {
            c.insert("Text".into(), t.clone());
        }
        c
    }

    fn read(c: &Compound) -> Section {
        let has = |k: &str| c.get(&k.into()).is_some();
        let cycle = match c.get(&"Cycle".into()) {
            Some(Tag::String(s)) => s.to_string_lossy(),
            _ => "alphabet".into(),
        };
        Section {
            width: kw::get_f32(c, "Width"),
            cycle,
            single_flap: has("SingleFlap"),
            gap: has("Gap"),
            right: has("RightAligned"),
            wide: has("Wide"),
            text: c.get(&"Text".into()).cloned(),
        }
    }

    /// The component this section shows, either form Create writes.
    pub fn component(&self, host: &dyn Host) -> Option<Text> {
        match self.text.as_ref()? {
            Tag::String(s) => {
                let s = s.to_string_lossy();
                host.text_from_json(&s).ok().flatten().or_else(|| Some(Text::literal(s)))
            }
            t => host.text_from_nbt(t).ok().flatten(),
        }
    }
}

/// One line (`FlapDisplayLayout`).
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub key: String,
    pub sections: Vec<Section>,
}

impl Layout {
    /// `loadDefault`.
    pub fn default_for(max_chars: i32) -> Layout {
        Layout { key: "Default".into(), sections: vec![Section::new(max_chars as f32 * MONOSPACE, "alphabet", false, false)] }
    }

    pub fn is(&self, key: &str) -> bool {
        self.key == key
    }

    /// `configure`: a new layout drops the old sections (and their text).
    pub fn configure(&mut self, key: &str, sections: Vec<Section>) {
        self.key = key.into();
        self.sections = sections;
    }

    fn write(&self) -> Compound {
        let mut c = Compound::new();
        c.insert("Key".into(), Tag::String(self.key.as_str().into()));
        c.insert("Sections".into(), Tag::List(self.sections.iter().map(|s| Tag::Compound(s.write())).collect()));
        c
    }

    fn read(c: &Compound, max_chars: i32) -> Layout {
        let key = match c.get(&"Key".into()) {
            Some(Tag::String(s)) => s.to_string_lossy(),
            _ => return Layout::default_for(max_chars),
        };
        let sections = match c.get(&"Sections".into()) {
            Some(Tag::List(l)) => l.iter().filter_map(|t| if let Tag::Compound(c) = t { Some(Section::read(c)) } else { None }).collect(),
            _ => Vec::new(),
        };
        Layout { key, sections }
    }
}

/// `getMaxCharCount(gaps)`.
pub fn max_char_count(x_size: i32, gaps: i32) -> i32 {
    ((x_size as f32 * 16.0 - 2.0 - 4.0 * gaps as f32) / 3.5) as i32
}

/// A controller's screen, read from its data.
#[derive(Clone, Debug)]
pub struct Screen {
    pub x_size: i32,
    pub y_size: i32,
    pub lines: Vec<Layout>,
    pub manual: Vec<bool>,
    pub glowing: Vec<bool>,
    /// `Dye<i>`: the colour's name, None for the default.
    pub dye: Vec<Option<String>>,
}

impl Screen {
    pub fn read(nbt: &Compound) -> Screen {
        let x_size = kw::get_i32(nbt, X_SIZE).max(1);
        let y_size = kw::get_i32(nbt, Y_SIZE).max(1);
        let n = ((y_size * 2) as usize).min(MAX_LINES);
        let max = max_char_count(x_size, 0);
        let lines = (0..n)
            .map(|i| match nbt.get(&format!("Display{i}").as_str().into()) {
                Some(Tag::Compound(c)) => Layout::read(c, max),
                _ => Layout::default_for(max),
            })
            .collect();
        let has = |k: String| nbt.get(&k.as_str().into()).is_some();
        let dye = (0..n)
            .map(|i| match nbt.get(&format!("Dye{i}").as_str().into()) {
                Some(Tag::String(s)) => Some(s.to_string_lossy().to_lowercase()),
                Some(Tag::Int(v)) => crate::redstone::logic::nixie::COLOURS.get(*v as usize).map(|c| c.0.to_owned()),
                _ => None,
            })
            .collect();
        Screen {
            x_size,
            y_size,
            lines,
            manual: (0..n).map(|i| has(format!("CustomLine{i}"))).collect(),
            glowing: (0..n).map(|i| has(format!("GlowingLine{i}"))).collect(),
            dye,
        }
    }

    /// Writes the lines and markers into `nbt` (the size and controller flag stay).
    pub fn write(&self, nbt: &mut Compound) {
        for i in 0..MAX_LINES {
            for k in ["Display", "CustomLine", "GlowingLine", "Dye"] {
                nbt.remove(&format!("{k}{i}").as_str().into());
            }
        }
        for (i, l) in self.lines.iter().enumerate() {
            nbt.insert(format!("Display{i}").as_str().into(), Tag::Compound(l.write()));
            if self.manual.get(i).copied().unwrap_or(false) {
                nbt.insert(format!("CustomLine{i}").as_str().into(), kw::bool_tag(true));
            }
            if self.glowing.get(i).copied().unwrap_or(false) {
                nbt.insert(format!("GlowingLine{i}").as_str().into(), kw::bool_tag(true));
            }
            if let Some(Some(d)) = self.dye.get(i) {
                // `NBTHelper.writeEnum`: the enum's name.
                nbt.insert(format!("Dye{i}").as_str().into(), Tag::String(d.to_uppercase().as_str().into()));
            }
        }
    }

    pub fn max_chars(&self) -> i32 {
        max_char_count(self.x_size, 0)
    }
}

/// The block entity data keys clients get (`FlapDisplayBlockEntity.write`), plus `DisplayLink`.
pub static SYNC: [&str; 259] = [
    "Controller", "XSize", "YSize", "Display0", "CustomLine0", "GlowingLine0", "Dye0", "Display1",
    "CustomLine1", "GlowingLine1", "Dye1", "Display2", "CustomLine2", "GlowingLine2", "Dye2", "Display3",
    "CustomLine3", "GlowingLine3", "Dye3", "Display4", "CustomLine4", "GlowingLine4", "Dye4", "Display5",
    "CustomLine5", "GlowingLine5", "Dye5", "Display6", "CustomLine6", "GlowingLine6", "Dye6", "Display7",
    "CustomLine7", "GlowingLine7", "Dye7", "Display8", "CustomLine8", "GlowingLine8", "Dye8", "Display9",
    "CustomLine9", "GlowingLine9", "Dye9", "Display10", "CustomLine10", "GlowingLine10", "Dye10", "Display11",
    "CustomLine11", "GlowingLine11", "Dye11", "Display12", "CustomLine12", "GlowingLine12", "Dye12", "Display13",
    "CustomLine13", "GlowingLine13", "Dye13", "Display14", "CustomLine14", "GlowingLine14", "Dye14", "Display15",
    "CustomLine15", "GlowingLine15", "Dye15", "Display16", "CustomLine16", "GlowingLine16", "Dye16", "Display17",
    "CustomLine17", "GlowingLine17", "Dye17", "Display18", "CustomLine18", "GlowingLine18", "Dye18", "Display19",
    "CustomLine19", "GlowingLine19", "Dye19", "Display20", "CustomLine20", "GlowingLine20", "Dye20", "Display21",
    "CustomLine21", "GlowingLine21", "Dye21", "Display22", "CustomLine22", "GlowingLine22", "Dye22", "Display23",
    "CustomLine23", "GlowingLine23", "Dye23", "Display24", "CustomLine24", "GlowingLine24", "Dye24", "Display25",
    "CustomLine25", "GlowingLine25", "Dye25", "Display26", "CustomLine26", "GlowingLine26", "Dye26", "Display27",
    "CustomLine27", "GlowingLine27", "Dye27", "Display28", "CustomLine28", "GlowingLine28", "Dye28", "Display29",
    "CustomLine29", "GlowingLine29", "Dye29", "Display30", "CustomLine30", "GlowingLine30", "Dye30", "Display31",
    "CustomLine31", "GlowingLine31", "Dye31", "Display32", "CustomLine32", "GlowingLine32", "Dye32", "Display33",
    "CustomLine33", "GlowingLine33", "Dye33", "Display34", "CustomLine34", "GlowingLine34", "Dye34", "Display35",
    "CustomLine35", "GlowingLine35", "Dye35", "Display36", "CustomLine36", "GlowingLine36", "Dye36", "Display37",
    "CustomLine37", "GlowingLine37", "Dye37", "Display38", "CustomLine38", "GlowingLine38", "Dye38", "Display39",
    "CustomLine39", "GlowingLine39", "Dye39", "Display40", "CustomLine40", "GlowingLine40", "Dye40", "Display41",
    "CustomLine41", "GlowingLine41", "Dye41", "Display42", "CustomLine42", "GlowingLine42", "Dye42", "Display43",
    "CustomLine43", "GlowingLine43", "Dye43", "Display44", "CustomLine44", "GlowingLine44", "Dye44", "Display45",
    "CustomLine45", "GlowingLine45", "Dye45", "Display46", "CustomLine46", "GlowingLine46", "Dye46", "Display47",
    "CustomLine47", "GlowingLine47", "Dye47", "Display48", "CustomLine48", "GlowingLine48", "Dye48", "Display49",
    "CustomLine49", "GlowingLine49", "Dye49", "Display50", "CustomLine50", "GlowingLine50", "Dye50", "Display51",
    "CustomLine51", "GlowingLine51", "Dye51", "Display52", "CustomLine52", "GlowingLine52", "Dye52", "Display53",
    "CustomLine53", "GlowingLine53", "Dye53", "Display54", "CustomLine54", "GlowingLine54", "Dye54", "Display55",
    "CustomLine55", "GlowingLine55", "Dye55", "Display56", "CustomLine56", "GlowingLine56", "Dye56", "Display57",
    "CustomLine57", "GlowingLine57", "Dye57", "Display58", "CustomLine58", "GlowingLine58", "Dye58", "Display59",
    "CustomLine59", "GlowingLine59", "Dye59", "Display60", "CustomLine60", "GlowingLine60", "Dye60", "Display61",
    "CustomLine61", "GlowingLine61", "Dye61", "Display62", "CustomLine62", "GlowingLine62", "Dye62", "Display63",
    "CustomLine63", "GlowingLine63", "Dye63",
];

// --- Reading the world. ---

fn facing_of(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<Dir> {
    if level.block(host, pos)?.id(host) != BLOCK {
        return None;
    }
    level.block_property(host, pos, "facing").and_then(|f| Dir::parse(&f))
}

fn flag(host: &dyn Host, level: LevelRef, pos: [i32; 3], key: &str) -> Option<bool> {
    if level.block(host, pos)?.id(host) != BLOCK {
        return None;
    }
    Some(level.block_property(host, pos, key).as_deref() == Some("true"))
}

/// Whether the board at `pos` is running (`isSpeedRequirementFulfilled`: medium speed).
pub fn running(nbt: &Compound) -> bool {
    kw::get_f32(nbt, kw::SPEED).abs() >= MEDIUM_SPEED && !kw::get_bool(nbt, kw::OVERSTRESSED)
}

/// `getController`: the controller of the board at `pos` (walks up, then to the left).
pub fn controller(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<[i32; 3]> {
    let facing = facing_of(host, level, pos)?;
    let side = clockwise(facing);
    let mut at = pos;
    for _ in 0..64 {
        if flag(host, level, at, "up").unwrap_or(false) {
            at = offset(at, Dir::Up);
            continue;
        }
        if flag(host, level, offset(at, side), "up").unwrap_or(true) {
            let data = host.block_entity(level, at)?.data(host)?;
            return kw::get_bool(&data, CONTROLLER).then_some(at);
        }
        at = offset(at, side);
    }
    None
}

/// The connection axis (`getConnectionAxis`: the facing turned clockwise).
fn connection_axis(facing: Dir) -> Axis {
    clockwise(facing).axis()
}

/// Block reads the column rules need, from a placement hook (`LevelHost`) or the server.
pub trait View {
    fn state(&self, pos: [i32; 3]) -> Option<BlockState>;
    fn loaded(&self, pos: [i32; 3]) -> bool;
    fn prop(&self, state: BlockState, key: &str) -> Option<String>;
    fn with(&self, state: BlockState, key: &str, value: &str) -> Option<BlockState>;
    fn is_board(&self, state: BlockState) -> bool;
}

impl View for &dyn LevelHost {
    fn state(&self, pos: [i32; 3]) -> Option<BlockState> {
        self.block_state(pos)
    }
    fn loaded(&self, pos: [i32; 3]) -> bool {
        self.is_loaded(pos)
    }
    fn prop(&self, state: BlockState, key: &str) -> Option<String> {
        crate::redstone::state::lprop(*self, state, key)
    }
    fn with(&self, state: BlockState, key: &str, value: &str) -> Option<BlockState> {
        self.state_with_property(state, key, value)
    }
    fn is_board(&self, state: BlockState) -> bool {
        self.state_block(state) == Some(BLOCK)
    }
}

/// The server's view of a level.
pub struct ServerView<'a>(pub &'a dyn Host, pub LevelRef);

impl View for ServerView<'_> {
    fn state(&self, pos: [i32; 3]) -> Option<BlockState> {
        self.1.block_state(self.0, pos)
    }
    fn loaded(&self, pos: [i32; 3]) -> bool {
        self.1.is_loaded(self.0, pos)
    }
    fn prop(&self, state: BlockState, key: &str) -> Option<String> {
        crate::redstone::state::prop(self.0, state, key)
    }
    fn with(&self, state: BlockState, key: &str, value: &str) -> Option<BlockState> {
        crate::redstone::state::with(self.0, state, key, value)
    }
    fn is_board(&self, state: BlockState) -> bool {
        self.0.block_state_string(state).is_some_and(|s| s.split('[').next() == Some(BLOCK))
    }
}

/// `canConnect`: the same block facing the same way.
fn can_connect(view: &dyn View, facing: Dir, other: Option<BlockState>) -> bool {
    let Some(o) = other else { return false };
    view.is_board(o) && view.prop(o, "facing").as_deref() == Some(facing.name())
}

/// `updateColumn`: a board joins the board above/below only when the whole row it sits in has
/// boards there too.
pub fn update_column(view: &dyn View, pos: [i32; 3], state: BlockState) -> BlockState {
    let Some(facing) = view.prop(state, "facing").and_then(|f| Dir::parse(&f)) else {
        return state;
    };
    let axis = connection_axis(facing);
    let mut s = state;
    for connection in [Dir::Down, Dir::Up] {
        let mut connect = true;
        'walk: for movement in [Dir::of(axis, false), Dir::of(axis, true)] {
            let mut at = pos;
            for _ in 0..1000 {
                if !view.loaded(at) {
                    break;
                }
                let o1 = if at == pos { Some(state) } else { view.state(at) };
                let o2 = view.state(offset(at, connection));
                let c1 = can_connect(view, facing, o1);
                let c2 = can_connect(view, facing, o2);
                at = offset(at, movement);
                if !c1 && !c2 {
                    break;
                }
                if !c1 || !c2 {
                    connect = false;
                    break 'walk;
                }
            }
        }
        let key = if connection == Dir::Up { "up" } else { "down" };
        if let Some(n) = view.with(s, key, if connect { "true" } else { "false" }) {
            s = n;
        }
    }
    s
}

/// `updateShape`: a neighbour that can't join clears the connection on that side; along the
/// connection axis a joining neighbour's `up`/`down` are taken over.
pub fn update_shape(view: &dyn View, state: BlockState, direction: Dir, neighbour: BlockState) -> BlockState {
    let Some(facing) = view.prop(state, "facing").and_then(|f| Dir::parse(&f)) else {
        return state;
    };
    let key = match direction {
        Dir::Up => Some("up"),
        Dir::Down => Some("down"),
        _ => None,
    };
    if !can_connect(view, facing, Some(neighbour)) {
        return key.and_then(|k| view.with(state, k, "false")).unwrap_or(state);
    }
    if direction.axis() == connection_axis(facing) {
        let mut s = state;
        for k in ["up", "down"] {
            if let Some(v) = view.prop(neighbour, k)
                && let Some(n) = view.with(s, k, &v)
            {
                s = n;
            }
        }
        return s;
    }
    let Some(k) = key else { return state };
    let other = if direction == Dir::Down { "up" } else { "down" };
    let v = view.prop(neighbour, other).unwrap_or_else(|| "false".into());
    view.with(state, k, &v).unwrap_or(state)
}

/// `KineticBlockEntity.switchToBlockState`: the new state, data kept.
pub fn switch_state(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], state: BlockState) {
    if level.block_state(&*host, pos) == Some(state) {
        return;
    }
    let data = host.block_entity(level, pos).and_then(|e| e.data(&*host));
    let _ = level.set_block(host, pos, state, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
    if let Some(d) = data
        && let Some(e) = host.block_entity(level, pos)
    {
        let _ = e.replace_data(host, d);
    }
}

/// `FlapDisplayBlock.tick` (scheduled a tick after placement): the column again when the board
/// below doesn't join, then the controller status.
pub fn placed_tick(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    let Some(facing) = facing_of(&*host, level, pos) else { return };
    let below = offset(pos, Dir::of(connection_axis(facing), false));
    let Some(state) = level.block_state(&*host, pos) else { return };
    let joins = facing_of(&*host, level, below) == Some(facing);
    if !joins {
        let new = update_column(&ServerView(&*host, level), pos, state);
        switch_state(host, level, pos, new);
    }
    update_controller(host, level, pos, None);
}

/// `onRemove`: the boards beside a removed one along the row redo their columns.
pub fn removed(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], facing: Dir) {
    let axis = connection_axis(facing);
    for d in [Dir::of(axis, false), Dir::of(axis, true)] {
        let at = offset(pos, d);
        if facing_of(&*host, level, at) != Some(facing) {
            continue;
        }
        let Some(state) = level.block_state(&*host, at) else { continue };
        let new = update_column(&ServerView(&*host, level), at, state);
        switch_state(host, level, at, new);
    }
}

/// `updateControllerStatus`: whether the board is the top-left one and how big its screen is.
/// `nbt` is the board's own data when called from its tick (else it is read and written here).
/// True when something changed.
pub fn update_controller(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], nbt: Option<&mut Compound>) -> bool {
    let Some(state) = level.block_state(&*host, pos) else { return false };
    let Some(facing) = facing_of(&*host, level, pos) else { return false };
    let left = clockwise(facing);
    let same = |host: &dyn Host, at: [i32; 3]| level.block_state(host, at) == Some(state);
    let up = flag(&*host, level, pos, "up").unwrap_or(false);
    let should = !up && !same(&*host, offset(pos, left));
    let (mut xs, mut ys) = (1, 1);
    if should {
        let right = left.opposite();
        let mut at = offset(pos, right);
        for _ in 1..32 {
            if !same(&*host, at) {
                break;
            }
            xs += 1;
            at = offset(at, right);
        }
        let mut at = pos;
        for _ in 0..32 {
            if !flag(&*host, level, at, "down").unwrap_or(false) {
                break;
            }
            ys += 1;
            at = offset(at, Dir::Down);
        }
    }
    let apply = |nbt: &mut Compound| -> bool {
        let was = kw::get_bool(nbt, CONTROLLER);
        let (px, py) = (kw::get_i32(nbt, X_SIZE).max(1), kw::get_i32(nbt, Y_SIZE).max(1));
        let first = nbt.get(&X_SIZE.into()).is_none();
        if !first && was == should && px == xs && py == ys {
            return false;
        }
        // `colour` and `glowingLines` are kept up to the new size; `manualLines` and the lines
        // start over (`lines = null`).
        let old = Screen::read(nbt);
        let n = ((ys * 2) as usize).min(MAX_LINES);
        let max = max_char_count(xs, 0);
        let screen = Screen {
            x_size: xs,
            y_size: ys,
            lines: (0..n).map(|_| Layout::default_for(max)).collect(),
            manual: vec![false; n],
            glowing: (0..n).map(|i| old.glowing.get(i).copied().unwrap_or(false)).collect(),
            dye: (0..n).map(|i| old.dye.get(i).cloned().flatten()).collect(),
        };
        nbt.insert(CONTROLLER.into(), kw::bool_tag(should));
        nbt.insert(X_SIZE.into(), Tag::Int(xs));
        nbt.insert(Y_SIZE.into(), Tag::Int(ys));
        screen.write(nbt);
        true
    };
    match nbt {
        Some(n) => apply(n),
        None => {
            let Some(e) = host.block_entity(level, pos) else { return false };
            let mut data = e.data(&*host).unwrap_or_default();
            if !apply(&mut data) {
                return false;
            }
            let _ = e.replace_data(host, data);
            crate::features::shared().kinetics.sync(level.dimension_id(), pos);
            true
        }
    }
}

/// The controller's data and a way to write it back.
pub fn with_controller<R>(
    host: &mut dyn ServerHost,
    level: LevelRef,
    controller: [i32; 3],
    f: impl FnOnce(&mut dyn ServerHost, &mut Compound) -> R,
) -> Option<R> {
    let e = host.block_entity(level, controller)?;
    let mut data = e.data(&*host)?;
    let before = data.clone();
    let r = f(host, &mut data);
    if data != before {
        let _ = e.replace_data(host, data);
        crate::features::shared().kinetics.sync(level.dimension_id(), controller);
    }
    Some(r)
}

/// `applyTextManually(line, text)`: the line goes back to the default layout and shows `text`
/// (None clears it and frees the line for display links).
pub fn apply_text_manually(host: &dyn Host, screen: &mut Screen, line: usize, text: Option<&Text>) {
    if line >= screen.lines.len() {
        return;
    }
    let max = screen.max_chars();
    let layout = &mut screen.lines[line];
    if !layout.is("Default") {
        *layout = Layout::default_for(max);
    }
    let Some(first) = layout.sections.first_mut() else { return };
    match text {
        None => {
            screen.manual[line] = false;
            first.text = host.text_to_nbt(&Text::literal("")).ok();
        }
        Some(t) => {
            screen.manual[line] = true;
            first.text = host.text_to_nbt(t).ok();
        }
    }
}

/// `getLineIndexAt(y)`.
pub fn line_index_at(controller_y: i32, y: f64, y_size: i32) -> usize {
    (2.0 * (controller_y as f64 - y + 1.0)).floor().clamp(0.0, (y_size * 2) as f64) as usize
}

/// The kinetic description: a shaftless cog on the facing axis, no stress (`CStress.setNoImpact`).
pub fn describe(prop: &dyn Fn(&str) -> Option<String>) -> Option<crate::kinetics::kinds::Desc> {
    use crate::kinetics::kinds::{Cog, Desc, Look};
    let facing = Dir::parse(&prop("facing")?)?;
    Some(Desc { cog: Cog::Small, look: Look::EncasedCog, ..Desc::new(facing.axis(), 0) })
}

/// The board's block entity tick on the server: `lazyTick` every 10 ticks updates the controller
/// status.
pub fn tick(host: &mut dyn ServerHost, event: &mut mod_api::BlockEntityTickEvent<'_>) {
    let dim = host.dimension().to_owned();
    let Some(level) = host.level(&dim) else { return };
    let time = level.game_time(&*host).unwrap_or(0);
    let pos = event.pos;
    let phase = (pos[0] * 7 + pos[1] * 13 + pos[2] * 31).rem_euclid(10) as i64;
    let first = event.entity.nbt.get(&X_SIZE.into()).is_none();
    if (time + phase) % 10 != 0 && !first {
        *event.reply = mod_api::BlockEntityTickReply::Unchanged;
        return;
    }
    if update_controller(host, level, pos, Some(&mut event.entity.nbt)) {
        crate::features::shared().kinetics.sync(&dim, pos);
    } else {
        *event.reply = mod_api::BlockEntityTickReply::Unchanged;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `getMaxCharCount`: one board fits 4 characters, three boards 13.
    #[test]
    fn char_counts() {
        assert_eq!(max_char_count(1, 0), 4);
        assert_eq!(max_char_count(3, 0), 13);
        assert_eq!(max_char_count(3, 1), 12);
    }

    /// `getLineIndexAt`: the top half of the controller's row is line 0, the bottom half line 1.
    #[test]
    fn line_index() {
        assert_eq!(line_index_at(10, 10.9, 2), 0);
        assert_eq!(line_index_at(10, 10.2, 2), 1);
        assert_eq!(line_index_at(10, 9.7, 2), 2);
        assert_eq!(line_index_at(10, 5.0, 2), 4);
    }

    #[test]
    fn layout_round_trip() {
        let mut s = Screen { x_size: 3, y_size: 1, lines: vec![Layout::default_for(13); 2], manual: vec![true, false], glowing: vec![false, true], dye: vec![None, Some("red".into())] };
        s.lines[1].configure("Number", vec![Section::new(14.0, "numeric", false, true).right_aligned()]);
        let mut nbt = Compound::new();
        nbt.insert(X_SIZE.into(), Tag::Int(3));
        nbt.insert(Y_SIZE.into(), Tag::Int(1));
        s.write(&mut nbt);
        let r = Screen::read(&nbt);
        assert_eq!(r.lines, s.lines);
        assert_eq!(r.manual, s.manual);
        assert_eq!(r.glowing, s.glowing);
        assert_eq!(r.dye, s.dye);
    }
}
