//! The factory gauge's data (`FactoryPanelBlockEntity`, `FactoryPanelBehaviour`,
//! `FactoryPanelPosition`, `FactoryPanelConnection`) and where its four panels sit
//! (`FactoryPanelBlock.getTargetedSlot`, `FactoryPanelSlotPositioning`).
//!
//! Block entity data, Create's keys: `Restocker`, and one compound per active panel named by its
//! slot (`top_left`, `top_right`, `bottom_left`, `bottom_right`) with `Filter`, `FilterAmount`,
//! `UpTo`, `Timer`, `LastLevel`, `LastPromised`, `LastUnloadedLinks`, `Satisfied`,
//! `PromisedSatisfied`, `Waiting`, `RedstonePowered`, `Targeting` (a list of positions),
//! `TargetedBy`, `TargetedByLinks` (lists of connections), `RecipeAddress`, `RecipeOutput`,
//! `PromiseClearingInterval`, `Freq`, `Craft` (an item list) and, on a restocker, `Promises`.
//! A position is `{pos: [I; x, y, z], slot}`; a connection `{position, amount, arrow_bending}`.

use mod_api::{Compound, Host, ItemStack, Tag};

use crate::kinetics::geometry::{Axis, Dir};
use crate::kinetics::world as kw;
use crate::packages::network::logistics::{uuid_of, uuid_tag};

pub const GAUGE: &str = "create:factory_gauge";
/// `AllBlockEntityTypes.FACTORY_PANEL`.
pub const BE_TYPE: &str = "create:factory_panel";
pub const RESTOCKER: &str = "Restocker";

/// `FactoryPanelBlock.PanelSlot`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Slot {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Slot {
    pub const ALL: [Slot; 4] = [Slot::TopLeft, Slot::TopRight, Slot::BottomLeft, Slot::BottomRight];

    pub fn x(self) -> i32 {
        match self {
            Slot::TopLeft | Slot::BottomLeft => 1,
            Slot::TopRight | Slot::BottomRight => 0,
        }
    }

    pub fn y(self) -> i32 {
        match self {
            Slot::TopLeft | Slot::TopRight => 1,
            Slot::BottomLeft | Slot::BottomRight => 0,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Slot::TopLeft => "top_left",
            Slot::TopRight => "top_right",
            Slot::BottomLeft => "bottom_left",
            Slot::BottomRight => "bottom_right",
        }
    }

    pub fn parse(s: &str) -> Option<Slot> {
        Slot::ALL.into_iter().find(|x| x.name() == s)
    }

    pub fn index(self) -> usize {
        self as usize
    }
}

/// `FactoryPanelPosition`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PanelPos {
    pub pos: [i32; 3],
    pub slot: Slot,
}

impl PanelPos {
    pub fn save(&self) -> Tag {
        let mut c = Compound::new();
        c.insert("pos".into(), Tag::IntArray(self.pos.to_vec()));
        c.insert("slot".into(), Tag::String(self.slot.name().into()));
        Tag::Compound(c)
    }

    pub fn load(t: &Tag) -> Option<PanelPos> {
        let Tag::Compound(c) = t else { return None };
        let pos = match c.get(&"pos".into())? {
            Tag::IntArray(v) if v.len() == 3 => [v[0], v[1], v[2]],
            Tag::List(l) if l.len() == 3 => {
                let mut p = [0; 3];
                for (i, t) in l.iter().enumerate() {
                    p[i] = match t {
                        Tag::Int(v) => *v,
                        _ => return None,
                    };
                }
                p
            }
            _ => return None,
        };
        let slot = match c.get(&"slot".into())? {
            Tag::String(s) => Slot::parse(&s.to_string_lossy())?,
            _ => return None,
        };
        Some(PanelPos { pos, slot })
    }

    /// A short text form for payloads (`x y z slot`).
    pub fn encode(&self) -> String {
        format!("{} {} {} {}", self.pos[0], self.pos[1], self.pos[2], self.slot.name())
    }

    pub fn decode(s: &str) -> Option<PanelPos> {
        let w: Vec<&str> = s.split_whitespace().collect();
        if w.len() != 4 {
            return None;
        }
        Some(PanelPos { pos: [w[0].parse().ok()?, w[1].parse().ok()?, w[2].parse().ok()?], slot: Slot::parse(w[3])? })
    }
}

/// `FactoryPanelConnection`: a panel (or a link's block) feeding this one.
#[derive(Clone, Debug, PartialEq)]
pub struct Conn {
    pub from: PanelPos,
    pub amount: i32,
    /// `arrowBendMode`: -1 picks the first path that isn't blocked.
    pub arrow_bending: i32,
}

impl Conn {
    pub fn new(from: PanelPos) -> Conn {
        Conn { from, amount: 1, arrow_bending: -1 }
    }

    pub fn save(&self) -> Tag {
        let mut c = Compound::new();
        c.insert("position".into(), self.from.save());
        c.insert("amount".into(), Tag::Int(self.amount));
        c.insert("arrow_bending".into(), Tag::Int(self.arrow_bending));
        Tag::Compound(c)
    }

    pub fn load(t: &Tag) -> Option<Conn> {
        let Tag::Compound(c) = t else { return None };
        Some(Conn {
            from: PanelPos::load(c.get(&"position".into())?)?,
            amount: kw::get_i32(c, "amount"),
            arrow_bending: match c.get(&"arrow_bending".into()) {
                Some(Tag::Int(i)) => *i,
                _ => -1,
            },
        })
    }
}

/// One panel (`FactoryPanelBehaviour`).
#[derive(Clone, Debug, PartialEq)]
pub struct Panel {
    pub active: bool,
    /// The filter item as saved (`Filter`; an empty compound for none).
    pub filter: Compound,
    pub count: i32,
    pub up_to: bool,
    pub timer: i32,
    pub last_level: i32,
    pub last_promised: i32,
    pub last_unloaded: i32,
    pub satisfied: bool,
    pub promised_satisfied: bool,
    pub waiting: bool,
    pub redstone_powered: bool,
    pub targeting: Vec<PanelPos>,
    pub targeted_by: Vec<Conn>,
    /// `targetedByLinks`, keyed by the link's block (its `from.pos`).
    pub targeted_by_links: Vec<Conn>,
    pub recipe_address: String,
    pub recipe_output: i32,
    pub promise_clearing_interval: i32,
    pub network: u128,
    /// `activeCraftingArrangement`: nine grid cells (empty compounds for empty ones), or none.
    pub craft: Vec<Compound>,
    /// The restocker's own `RequestPromiseQueue`, as saved.
    pub promises: Option<Compound>,
    /// `forceClearPromises`: kept in the data so a screen's request survives to the next tick.
    pub force_clear: bool,
}

impl Default for Panel {
    fn default() -> Self {
        Panel {
            active: false,
            filter: Compound::new(),
            count: 0,
            up_to: false,
            timer: 0,
            last_level: 0,
            last_promised: 0,
            last_unloaded: 0,
            satisfied: false,
            promised_satisfied: false,
            waiting: false,
            redstone_powered: false,
            targeting: Vec::new(),
            targeted_by: Vec::new(),
            targeted_by_links: Vec::new(),
            recipe_address: String::new(),
            recipe_output: 1,
            promise_clearing_interval: -1,
            network: 0,
            craft: Vec::new(),
            promises: None,
            force_clear: false,
        }
    }
}

fn flag(c: &Compound, k: &str) -> bool {
    matches!(c.get(&k.into()), Some(Tag::Byte(b)) if *b != 0)
}

fn string(c: &Compound, k: &str) -> String {
    match c.get(&k.into()) {
        Some(Tag::String(s)) => s.to_string_lossy(),
        _ => String::new(),
    }
}

fn list(c: &Compound, k: &str) -> Vec<Tag> {
    match c.get(&k.into()) {
        Some(Tag::List(l)) => l.clone(),
        _ => Vec::new(),
    }
}

/// `FORCE_CLEAR`: not Create's key; the port's carrier for `forceClearPromises`.
const FORCE_CLEAR: &str = "HorizonForceClear";

impl Panel {
    pub fn has_filter(&self) -> bool {
        self.filter.get(&"id".into()).is_some()
    }

    pub fn filter_stack(&self, host: &dyn Host) -> Option<ItemStack> {
        if !self.has_filter() {
            return None;
        }
        ItemStack::from_nbt(host, &self.filter)
    }

    /// `read`: an absent compound is an inactive panel.
    pub fn load(nbt: &Compound, slot: Slot) -> Panel {
        let Some(Tag::Compound(c)) = nbt.get(&slot.name().into()) else {
            return Panel::default();
        };
        if c.is_empty() {
            return Panel::default();
        }
        let filter = match c.get(&"Filter".into()) {
            Some(Tag::Compound(f)) => f.clone(),
            _ => Compound::new(),
        };
        Panel {
            active: true,
            filter,
            count: kw::get_i32(c, "FilterAmount"),
            up_to: flag(c, "UpTo"),
            timer: kw::get_i32(c, "Timer"),
            last_level: kw::get_i32(c, "LastLevel"),
            last_promised: kw::get_i32(c, "LastPromised"),
            last_unloaded: kw::get_i32(c, "LastUnloadedLinks"),
            satisfied: flag(c, "Satisfied"),
            promised_satisfied: flag(c, "PromisedSatisfied"),
            waiting: flag(c, "Waiting"),
            redstone_powered: flag(c, "RedstonePowered"),
            targeting: list(c, "Targeting").iter().filter_map(PanelPos::load).collect(),
            targeted_by: list(c, "TargetedBy").iter().filter_map(Conn::load).collect(),
            targeted_by_links: list(c, "TargetedByLinks").iter().filter_map(Conn::load).collect(),
            recipe_address: string(c, "RecipeAddress"),
            recipe_output: kw::get_i32(c, "RecipeOutput"),
            promise_clearing_interval: kw::get_i32(c, "PromiseClearingInterval"),
            network: uuid_of(c.get(&"Freq".into())).unwrap_or(0),
            craft: list(c, "Craft")
                .into_iter()
                .filter_map(|t| match t {
                    Tag::Compound(x) => Some(x),
                    _ => None,
                })
                .collect(),
            promises: match c.get(&"Promises".into()) {
                Some(Tag::Compound(p)) => Some(p.clone()),
                _ => None,
            },
            force_clear: flag(c, FORCE_CLEAR),
        }
    }

    /// `write`; `client` leaves the promises out (`clientPacket`).
    pub fn save(&self, nbt: &mut Compound, slot: Slot, client: bool) {
        if !self.active {
            nbt.remove(&slot.name().into());
            return;
        }
        let mut c = Compound::new();
        c.insert("Filter".into(), Tag::Compound(self.filter.clone()));
        c.insert("FilterAmount".into(), Tag::Int(self.count));
        c.insert("UpTo".into(), kw::bool_tag(self.up_to));
        c.insert("Timer".into(), Tag::Int(self.timer));
        c.insert("LastLevel".into(), Tag::Int(self.last_level));
        c.insert("LastPromised".into(), Tag::Int(self.last_promised));
        c.insert("LastUnloadedLinks".into(), Tag::Int(self.last_unloaded));
        c.insert("Satisfied".into(), kw::bool_tag(self.satisfied));
        c.insert("PromisedSatisfied".into(), kw::bool_tag(self.promised_satisfied));
        c.insert("Waiting".into(), kw::bool_tag(self.waiting));
        c.insert("RedstonePowered".into(), kw::bool_tag(self.redstone_powered));
        c.insert("Targeting".into(), Tag::List(self.targeting.iter().map(PanelPos::save).collect()));
        c.insert("TargetedBy".into(), Tag::List(self.targeted_by.iter().map(Conn::save).collect()));
        c.insert("TargetedByLinks".into(), Tag::List(self.targeted_by_links.iter().map(Conn::save).collect()));
        c.insert("RecipeAddress".into(), Tag::String(self.recipe_address.as_str().into()));
        c.insert("RecipeOutput".into(), Tag::Int(self.recipe_output));
        c.insert("PromiseClearingInterval".into(), Tag::Int(self.promise_clearing_interval));
        c.insert("Freq".into(), uuid_tag(self.network));
        c.insert("Craft".into(), Tag::List(self.craft.iter().cloned().map(Tag::Compound).collect()));
        if self.force_clear {
            c.insert(FORCE_CLEAR.into(), kw::bool_tag(true));
        }
        if !client && let Some(p) = &self.promises {
            c.insert("Promises".into(), Tag::Compound(p.clone()));
        }
        nbt.insert(slot.name().into(), Tag::Compound(c));
    }

    /// `disable`: the panel goes, with its settings.
    pub fn disable(&mut self) {
        *self = Panel::default();
    }

    /// `getAmount() * (upTo ? 1 : maxStackSize)`.
    pub fn demand(&self, max_stack: i32) -> i32 {
        self.count * if self.up_to { 1 } else { max_stack }
    }

    /// `isMissingAddress`.
    pub fn missing_address(&self, restocker: bool) -> bool {
        (!self.targeted_by.is_empty() || restocker) && self.count != 0 && self.recipe_address.trim().is_empty()
    }

    /// `getIngredientStatusColor`.
    pub fn ingredient_color(&self, restocker: bool) -> u32 {
        if self.count == 0 || self.missing_address(restocker) || self.redstone_powered {
            0x888888
        } else if self.waiting {
            0x5B3B3B
        } else if self.satisfied {
            0x9EFF7F
        } else if self.promised_satisfied {
            0x22AFAF
        } else {
            0x3D6EBD
        }
    }

    /// `getPromiseExpiryTimeInTicks`: -1 never, 0 is 30 seconds, else minutes.
    pub fn expiry_ticks(&self) -> i32 {
        match self.promise_clearing_interval {
            -1 => -1,
            0 => 600,
            m => m * 20 * 60,
        }
    }

    pub fn find_by(&self, from: PanelPos) -> Option<usize> {
        self.targeted_by.iter().position(|c| c.from == from)
    }
}

/// All four panels of a block entity.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Panels {
    pub panels: [Panel; 4],
    pub restocker: bool,
}

impl Panels {
    pub fn load(nbt: &Compound) -> Panels {
        Panels {
            panels: Slot::ALL.map(|s| Panel::load(nbt, s)),
            restocker: flag(nbt, RESTOCKER),
        }
    }

    pub fn save(&self, nbt: &mut Compound) {
        for s in Slot::ALL {
            self.panels[s.index()].save(nbt, s, false);
        }
        nbt.insert(RESTOCKER.into(), kw::bool_tag(self.restocker));
    }

    pub fn get(&self, s: Slot) -> &Panel {
        &self.panels[s.index()]
    }

    pub fn get_mut(&mut self, s: Slot) -> &mut Panel {
        &mut self.panels[s.index()]
    }

    /// `activePanels`.
    pub fn active(&self) -> usize {
        self.panels.iter().filter(|p| p.active).count()
    }
}

// --- Geometry. ---

/// The gauge's `face` and `facing`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Orientation {
    pub face: Face,
    pub facing: Dir,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    Floor,
    Wall,
    Ceiling,
}

impl Orientation {
    pub fn read(face: Option<&str>, facing: Option<&str>) -> Orientation {
        let face = match face {
            Some("ceiling") => Face::Ceiling,
            Some("wall") => Face::Wall,
            _ => Face::Floor,
        };
        Orientation { face, facing: facing.and_then(Dir::parse).unwrap_or(Dir::South) }
    }

    pub fn of(host: &dyn Host, level: mod_api::LevelRef, pos: [i32; 3]) -> Orientation {
        Orientation::read(
            level.block_property(host, pos, "face").as_deref(),
            level.block_property(host, pos, "facing").as_deref(),
        )
    }

    /// `getConnectedDirection`: up on a floor, down on a ceiling, the facing on a wall. The
    /// gauge hangs on the block on the other side.
    pub fn connected(&self) -> Dir {
        match self.face {
            Face::Floor => Dir::Up,
            Face::Ceiling => Dir::Down,
            Face::Wall => self.facing,
        }
    }

    /// `getXRot` in degrees.
    pub fn x_rot(&self) -> f32 {
        match self.face {
            Face::Ceiling => 90.0,
            Face::Floor => -90.0,
            Face::Wall => 0.0,
        }
    }

    /// `getYRot` in degrees: `AngleHelper.horizontalAngle(facing)`, half a turn more on a ceiling.
    pub fn y_rot(&self) -> f32 {
        let h = match self.facing {
            Dir::South | Dir::Up | Dir::Down => 0.0,
            Dir::West => -90.0,
            Dir::North => 180.0,
            Dir::East => -270.0,
        };
        h + if self.face == Face::Ceiling { 180.0 } else { 0.0 }
    }

    /// The panel frame's point `v` (x and z across the face, y out of it) in the block:
    /// `rotateCentered(180, Y)`, `(xRot + 90, X)`, `(yRot, Y)`.
    pub fn to_block(&self, v: [f64; 3]) -> [f64; 3] {
        let v = rotate_centered(v, 180.0, Axis::Y);
        let v = rotate_centered(v, self.x_rot() + 90.0, Axis::X);
        rotate_centered(v, self.y_rot(), Axis::Y)
    }

    /// `VecHelper.rotate` (about the origin) of a direction with the same turns.
    pub fn dir_to_block(&self, v: [f64; 3]) -> [f64; 3] {
        let v = rotate(v, 180.0, Axis::Y);
        let v = rotate(v, self.x_rot() + 90.0, Axis::X);
        rotate(v, self.y_rot(), Axis::Y)
    }

    /// The inverse of [`Self::dir_to_block`] (`calculatePathDiff`'s turns).
    pub fn dir_to_panel(&self, v: [f64; 3]) -> [f64; 3] {
        let v = rotate(v, -self.y_rot(), Axis::Y);
        let v = rotate(v, -self.x_rot() - 90.0, Axis::X);
        rotate(v, -180.0, Axis::Y)
    }
}

/// `VecHelper.rotate` about the origin by `deg` degrees (Java's float trigonometry).
pub fn rotate(v: [f64; 3], deg: f32, axis: Axis) -> [f64; 3] {
    if deg == 0.0 {
        return v;
    }
    let a = deg / 180.0 * std::f32::consts::PI;
    let (s, c) = (f64::from(a.sin()), f64::from(a.cos()));
    let [x, y, z] = v;
    match axis {
        Axis::X => [x, y * c - z * s, z * c + y * s],
        Axis::Y => [x * c + z * s, y, z * c - x * s],
        Axis::Z => [x * c - y * s, y * c + x * s, z],
    }
}

/// `VecHelper.rotateCentered`: about the block's centre.
pub fn rotate_centered(v: [f64; 3], deg: f32, axis: Axis) -> [f64; 3] {
    let r = rotate([v[0] - 0.5, v[1] - 0.5, v[2] - 0.5], deg, axis);
    [r[0] + 0.5, r[1] + 0.5, r[2] + 0.5]
}

/// `FactoryPanelSlotPositioning.getCenterOfSlot`: the middle of a panel's top, in the block.
pub fn slot_centre(o: Orientation, slot: Slot) -> [f64; 3] {
    o.to_block([0.25 + f64::from(slot.x()) * 0.5, 0.09375, 0.25 + f64::from(slot.y()) * 0.5])
}

/// `getTargetedSlot`: the slot nearest `local` (a point in the block, 0..1) on the face's
/// plane. Ties go to the later slot, as Create's `!(diff > best)`.
pub fn targeted_slot(o: Orientation, local: [f64; 3]) -> Slot {
    let mut best = f64::MAX;
    let mut out = Slot::BottomLeft;
    for s in Slot::ALL {
        let v = o.to_block([0.25 + f64::from(s.x()) * 0.5, 0.0, 0.25 + f64::from(s.y()) * 0.5]);
        let d: f64 = (0..3).map(|i| (v[i] - local[i]).powi(2)).sum();
        if d <= best {
            best = d;
            out = s;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: [f64; 3], b: [f64; 3]) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-5)
    }

    #[test]
    fn a_floor_gauge_has_its_panels_on_the_floor() {
        let o = Orientation { face: Face::Floor, facing: Dir::South };
        // rotateCentered(180, Y) moves (0.75, y, 0.75) to (0.25, y, 0.25).
        assert!(near(slot_centre(o, Slot::TopLeft), [0.25, 0.09375, 0.25]));
        assert!(near(slot_centre(o, Slot::BottomRight), [0.75, 0.09375, 0.75]));
        assert_eq!(targeted_slot(o, [0.2, 0.0, 0.3]), Slot::TopLeft);
        assert_eq!(targeted_slot(o, [0.8, 0.0, 0.3]), Slot::TopRight);
    }

    #[test]
    fn a_wall_gauge_lies_against_its_wall() {
        // Facing north: it hangs on the block to the south (z = 1).
        let o = Orientation { face: Face::Wall, facing: Dir::North };
        let c = slot_centre(o, Slot::TopLeft);
        assert!((c[2] - (1.0 - 0.09375)).abs() < 1e-5, "{c:?}");
        // Top slots are high on the wall.
        assert!(c[1] > 0.5, "{c:?}");
        assert_eq!(o.connected(), Dir::North);
    }

    #[test]
    fn positions_round_trip() {
        let p = PanelPos { pos: [1, -2, 3], slot: Slot::BottomRight };
        assert_eq!(PanelPos::load(&p.save()), Some(p));
        assert_eq!(PanelPos::decode(&p.encode()), Some(p));
        let mut c = Conn::new(p);
        c.amount = 5;
        assert_eq!(Conn::load(&c.save()), Some(c));
    }
}
