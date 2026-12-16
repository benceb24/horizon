//! `SchematicannonBlockEntity` on the server: the print (`tickPrinter`), fuel from gunpowder
//! (`refillFuelIfPossible`), items from the inventories beside it (`findInventories`,
//! `grabItemsFromAttachedInventories`), blocks in flight (`LaunchedItem`), the checklist
//! printer (`tickPaperPrinter`) and the options (`ConfigureSchematicannonPacket`).
//!
//! What Create saves is in the block entity's data under Create's keys (`State`, `Status`,
//! `RemainingFuel`, `AmountPlaced`, `Options`, `Printer`, `FlyingBlocks`, ...). The loaded
//! schematic and the cooldowns live in memory, as Create's `printer` and `printerCooldown` do:
//! after a restart Create loads the schematic again and starts the walk over, skipping what is
//! already placed, and so does the port.

use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::{
    BlockEntityTickEvent, BlockUpdateFlags, Compound, Host, HostTransaction, ItemStack, LevelRef, ServerHost, Tag, ITEMS,
};

use super::belt_print;
use super::printer::CannonPrinter;
use super::requirement::{self, Checklist, Need};
use crate::kinetics::geometry::Dir;
use crate::logistics::funnel::api_dir;
use crate::schematics::core::server::{load_upload, upgrade};
use crate::schematics::core::template::State;
use crate::schematics::core::Item;

pub const NEIGHBOUR_CHECKING: i32 = 100;
pub const MAX_ANCHOR_DISTANCE: f64 = 256.0;
/// `CSchematics.schematicannonDelay` and `schematicannonShotsPerGunpowder`.
pub const DELAY: i32 = 10;
pub const SHOTS_PER_GUNPOWDER: i32 = 400;
const LAZY_TICK_RATE: i32 = 30;

pub const SLOT_SCHEMATIC: usize = 0;
pub const SLOT_EMPTY: usize = 1;
pub const SLOT_BOOK_IN: usize = 2;
pub const SLOT_BOOK_OUT: usize = 3;
pub const SLOT_GUNPOWDER: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunState {
    Stopped = 0,
    Paused = 1,
    Running = 2,
}

impl RunState {
    pub fn name(self) -> &'static str {
        match self {
            RunState::Stopped => "STOPPED",
            RunState::Paused => "PAUSED",
            RunState::Running => "RUNNING",
        }
    }

    pub fn parse(s: &str) -> RunState {
        match s {
            "PAUSED" => RunState::Paused,
            "RUNNING" => RunState::Running,
            _ => RunState::Stopped,
        }
    }
}

/// `ConfigureSchematicannonPacket.Option`, by ordinal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opt {
    DontReplace,
    ReplaceSolid,
    ReplaceAny,
    ReplaceEmpty,
    SkipMissing,
    SkipBlockEntities,
    Play,
    Pause,
    Stop,
}

impl Opt {
    pub const ALL: [Opt; 9] = [
        Opt::DontReplace,
        Opt::ReplaceSolid,
        Opt::ReplaceAny,
        Opt::ReplaceEmpty,
        Opt::SkipMissing,
        Opt::SkipBlockEntities,
        Opt::Play,
        Opt::Pause,
        Opt::Stop,
    ];
}

/// The saved fields (`read` / `write`).
#[derive(Clone, Debug)]
pub struct Fields {
    pub status: String,
    pub progress: f32,
    pub paper_progress: f32,
    pub fuel: i32,
    pub state: RunState,
    pub placed: i32,
    pub to_place: i32,
    pub missing: Option<Compound>,
    pub replace_mode: i32,
    pub skip_missing: bool,
    pub replace_block_entities: bool,
    pub flying: Vec<Compound>,
    pub default_yaw: f32,
}

pub fn get_i32(c: &Compound, k: &str) -> i32 {
    match c.get(&k.into()) {
        Some(Tag::Int(v)) => *v,
        Some(Tag::Byte(v)) => *v as i32,
        Some(Tag::Short(v)) => *v as i32,
        _ => 0,
    }
}

pub fn get_f32(c: &Compound, k: &str) -> f32 {
    match c.get(&k.into()) {
        Some(Tag::Float(b)) => f32::from_bits(*b),
        Some(Tag::Double(b)) => f64::from_bits(*b) as f32,
        _ => 0.0,
    }
}

pub fn get_str(c: &Compound, k: &str) -> String {
    match c.get(&k.into()) {
        Some(Tag::String(s)) => s.to_string_lossy(),
        _ => String::new(),
    }
}

pub fn get_bool(c: &Compound, k: &str) -> bool {
    matches!(c.get(&k.into()), Some(Tag::Byte(b)) if *b != 0)
}

pub fn get_compound<'a>(c: &'a Compound, k: &str) -> Option<&'a Compound> {
    match c.get(&k.into()) {
        Some(Tag::Compound(c)) => Some(c),
        _ => None,
    }
}

pub fn get_pos(c: &Compound, k: &str) -> Option<[i32; 3]> {
    match c.get(&k.into()) {
        Some(Tag::IntArray(v)) if v.len() == 3 => Some([v[0], v[1], v[2]]),
        _ => None,
    }
}

impl Fields {
    pub fn read(c: &Compound) -> Fields {
        let status = get_str(c, "Status");
        let options = get_compound(c, "Options");
        let flying = match c.get(&"FlyingBlocks".into()) {
            Some(Tag::List(l)) => l.iter().filter_map(|t| if let Tag::Compound(c) = t { Some(c.clone()) } else { None }).collect(),
            _ => Vec::new(),
        };
        Fields {
            status: if status.is_empty() { "idle".into() } else { status },
            progress: get_f32(c, "Progress"),
            paper_progress: get_f32(c, "PaperProgress"),
            fuel: get_i32(c, "RemainingFuel"),
            state: RunState::parse(&get_str(c, "State")),
            placed: get_i32(c, "AmountPlaced"),
            to_place: get_i32(c, "AmountToPlace"),
            missing: get_compound(c, "MissingItem").cloned(),
            replace_mode: options.map(|o| get_i32(o, "replace_mode")).unwrap_or(2),
            skip_missing: options.map(|o| get_bool(o, "skip_missing")).unwrap_or(false),
            replace_block_entities: options.map(|o| get_bool(o, "replace_block_entities")).unwrap_or(false),
            flying,
            default_yaw: get_f32(c, "DefaultYaw"),
        }
    }

    pub fn write(&self, c: &mut Compound) {
        c.insert("Progress".into(), Tag::Float(self.progress.to_bits()));
        c.insert("PaperProgress".into(), Tag::Float(self.paper_progress.to_bits()));
        c.insert("RemainingFuel".into(), Tag::Int(self.fuel));
        c.insert("Status".into(), Tag::String(self.status.as_str().into()));
        c.insert("State".into(), Tag::String(self.state.name().into()));
        if self.state == RunState::Running {
            c.insert("Running".into(), Tag::Byte(1));
        } else {
            c.remove(&"Running".into());
        }
        c.insert("AmountPlaced".into(), Tag::Int(self.placed));
        c.insert("AmountToPlace".into(), Tag::Int(self.to_place));
        match &self.missing {
            Some(m) => {
                c.insert("MissingItem".into(), Tag::Compound(m.clone()));
            }
            None => {
                c.remove(&"MissingItem".into());
            }
        }
        let mut o = Compound::new();
        o.insert("replace_mode".into(), Tag::Int(self.replace_mode));
        o.insert("skip_missing".into(), Tag::Byte(self.skip_missing as i8));
        o.insert("replace_block_entities".into(), Tag::Byte(self.replace_block_entities as i8));
        c.insert("Options".into(), Tag::Compound(o));
        c.insert("FlyingBlocks".into(), Tag::List(self.flying.iter().cloned().map(Tag::Compound).collect()));
        c.insert("DefaultYaw".into(), Tag::Float(self.default_yaw.to_bits()));
    }
}

/// What lives only in memory (Create's transient fields).
#[derive(Default)]
struct Runtime {
    printer: Option<CannonPrinter>,
    errored: bool,
    printer_cooldown: i32,
    neighbour_cooldown: i32,
    lazy: i32,
    inventories: Vec<([i32; 3], Dir)>,
    creative_crate: bool,
    dont_update_checklist: bool,
    checklist: Checklist,
    position_not_loaded: bool,
    /// What the slots held last tick, to tell clients when it changes.
    slots_seen: Vec<(String, u32)>,
}

/// Each cannon's runtime, by dimension and position.
type Runtimes = HashMap<(String, [i32; 3]), Runtime>;
static RUNTIME: Mutex<Option<Runtimes>> = Mutex::new(None);

/// Drops what the cannon at `pos` kept in memory (it was removed).
pub fn forget(pos: [i32; 3]) {
    if let Some(map) = RUNTIME.lock().unwrap().as_mut() {
        map.retain(|(_, p), _| *p != pos);
    }
}

/// Makes the cannon at `pos` look for inventories on its next tick (`neighborChanged`).
pub fn neighbour_changed(pos: [i32; 3]) {
    if let Some(map) = RUNTIME.lock().unwrap().as_mut() {
        for ((_, p), rt) in map.iter_mut() {
            if *p == pos {
                rt.neighbour_cooldown = 0;
            }
        }
    }
}

/// The tick's working set: the block entity's fields, its slots, where it is.
struct Cannon<'a> {
    level: LevelRef,
    pos: [i32; 3],
    f: Fields,
    items: &'a mut Vec<Option<ItemStack>>,
    rt: &'a mut Runtime,
    send_update: bool,
    block_skipped: bool,
}

fn item_id(host: &dyn Host, s: &Option<ItemStack>) -> Option<String> {
    s.as_ref().filter(|s| s.count() > 0).map(|s| s.item().id(host))
}

fn stack_of(host: &dyn Host, id: &str, count: u32) -> Option<ItemStack> {
    let key = host.item_key(&mod_api::Identifier::parse(id).ok()?)?;
    ItemStack::new(key, count)
}

impl Cannon<'_> {
    fn slot(&self, i: usize) -> Option<&ItemStack> {
        self.items.get(i).and_then(|s| s.as_ref()).filter(|s| s.count() > 0)
    }

    fn set_slot(&mut self, i: usize, stack: Option<ItemStack>) {
        if self.items.len() <= i {
            self.items.resize(i + 1, None);
        }
        self.items[i] = stack.filter(|s| s.count() > 0);
    }

    fn shots_per_gunpowder(&self) -> i32 {
        if self.rt.creative_crate { 0 } else { SHOTS_PER_GUNPOWDER }
    }

    /// `findInventories`.
    fn find_inventories(&mut self, host: &mut dyn ServerHost) {
        self.rt.creative_crate = false;
        self.rt.inventories.clear();
        for d in Dir::ALL {
            let n = d.normal();
            let at = [self.pos[0] + n[0], self.pos[1] + n[1], self.pos[2] + n[2]];
            let Some(state) = self.level.block_state(&*host, at) else { continue };
            if host.block_state_string(state).is_some_and(|s| s.starts_with("create:creative_crate")) {
                self.rt.creative_crate = true;
            }
            if self.level.capability(host, &ITEMS, at, Some(api_dir(d.opposite()))).is_some() {
                self.rt.inventories.push((at, d.opposite()));
            }
        }
    }

    /// How many items `need` matches the attached inventories hold, up to `max`, and with
    /// `take` takes them (`ItemHelper.extract` in `UPTO` mode, over each inventory in turn).
    fn grab(&mut self, host: &mut dyn ServerHost, need: &Need, take: bool) -> bool {
        if self.rt.creative_crate {
            return true;
        }
        let want = need.stack.count();
        let mut found = 0u32;
        for (at, side) in self.rt.inventories.clone() {
            let Some(handler) = self.level.capability(host, &ITEMS, at, Some(api_dir(side))) else { continue };
            let size = handler.size(host);
            for i in 0..size {
                if found >= want {
                    break;
                }
                let Some(r) = handler.resource(host, i) else { continue };
                let amount = handler.amount(host, i);
                if amount == 0 || !need.matches(r.as_stack()) {
                    continue;
                }
                let n = amount.min(want - found);
                if take {
                    let got = host
                        .transaction(|host, tx| Ok::<_, ()>(handler.extract(host, tx, i, &r, n)))
                        .unwrap_or(0);
                    found += got;
                } else {
                    found += n;
                }
            }
            if found >= want {
                break;
            }
        }
        found >= want
    }

    /// One gunpowder from the inventories beside it.
    fn take_external_gunpowder(&mut self, host: &mut dyn ServerHost) -> bool {
        for (at, side) in self.rt.inventories.clone() {
            let got = crate::logistics::inventory::extract(host, self.level, at, Some(api_dir(side)), 1, |h, s| {
                s.item().id(h) == "minecraft:gunpowder"
            });
            if got.is_some() {
                return true;
            }
        }
        false
    }

    /// `refillFuelIfPossible`.
    fn refill_fuel(&mut self, host: &mut dyn ServerHost) {
        if self.rt.creative_crate {
            return;
        }
        let per = self.shots_per_gunpowder();
        if self.f.fuel > per {
            self.f.fuel = per;
            self.send_update = true;
        } else if self.f.fuel <= 0 {
            if let Some(g) = self.slot(SLOT_GUNPOWDER).cloned() {
                let rest = g.shrink(1);
                self.set_slot(SLOT_GUNPOWDER, rest);
            } else if !self.take_external_gunpowder(host) {
                return;
            }
            self.f.fuel += per;
            if self.f.status == "noGunpowder" {
                if self.f.placed > 0 {
                    self.f.state = RunState::Running;
                }
                self.f.status = "ready".into();
            }
            self.send_update = true;
        }
    }

    fn reset_printer(&mut self) {
        self.rt.printer = None;
        self.rt.errored = false;
        self.f.missing = None;
        self.send_update = true;
        self.f.progress = 0.0;
        self.f.placed = 0;
        self.f.to_place = 0;
    }

    fn loaded(&self) -> bool {
        self.rt.printer.is_some() || self.rt.errored
    }

    /// `initializePrinter`.
    fn initialize(&mut self, host: &mut dyn ServerHost) {
        let Some(blueprint) = self.slot(SLOT_SCHEMATIC).cloned() else { return };
        let item = Item::of(&blueprint);
        let has_anchor = blueprint.components().is_some_and(|c| c.as_nbt().get(&crate::schematics::core::ANCHOR.into()).is_some());
        if !has_anchor {
            self.f.state = RunState::Stopped;
            self.f.status = "schematicInvalid".into();
            self.send_update = true;
            return;
        }
        if !item.deployed {
            self.f.state = RunState::Stopped;
            self.f.status = "schematicNotPlaced".into();
            self.send_update = true;
            return;
        }
        let schematic = match (&item.owner, &item.file) {
            (Some(o), Some(f)) => load_upload(&*host, o, f),
            _ => None,
        };
        let Some(mut schematic) = schematic else {
            self.f.state = RunState::Stopped;
            self.f.status = "schematicErrored".into();
            self.set_slot(SLOT_SCHEMATIC, None);
            self.add_empty_schematic(host);
            self.reset_printer();
            return;
        };
        upgrade(&*host, &mut schematic);
        let printer = CannonPrinter::new(&schematic, item.anchor, item.settings);
        if printer.is_empty() {
            self.f.state = RunState::Stopped;
            self.f.status = "schematicExpired".into();
            self.set_slot(SLOT_SCHEMATIC, None);
            self.add_empty_schematic(host);
            self.reset_printer();
            return;
        }
        let d2: f64 = (0..3).map(|i| ((printer.anchor[i] - self.pos[i]) as f64).powi(2)).sum();
        if d2 >= MAX_ANCHOR_DISTANCE * MAX_ANCHOR_DISTANCE {
            self.f.state = RunState::Stopped;
            self.f.status = "targetOutsideRange".into();
            self.reset_printer();
            return;
        }
        self.rt.printer = Some(printer);
        self.f.state = RunState::Paused;
        self.f.status = "ready".into();
        self.update_checklist(host);
        self.send_update = true;
        self.f.to_place += self.f.placed;
    }

    /// An empty schematic into the output slot, stacked on what is there.
    fn add_empty_schematic(&mut self, host: &dyn Host) {
        let count = self.slot(SLOT_EMPTY).map(|s| s.count()).unwrap_or(0) + 1;
        self.set_slot(SLOT_EMPTY, stack_of(host, crate::schematics::core::EMPTY_SCHEMATIC, count));
    }

    /// `updateChecklist`.
    fn update_checklist(&mut self, host: &mut dyn ServerHost) {
        let mut list = Checklist::default();
        if let Some(printer) = self.rt.printer.take() {
            self.f.to_place = self.f.placed;
            let mut count = 0;
            for (pos, state, nbt) in printer.positions() {
                if self.level.block_state(&*host, pos).is_none() {
                    list.blocks_not_loaded = true;
                    continue;
                }
                let state = super::printer::zero_age(state.clone());
                if self.should_place_block(host, pos, &state, nbt) {
                    let r = requirement::of_block(&*host, &state, nbt);
                    if !r.is_empty() && !r.is_invalid() {
                        list.require(&*host, &r);
                        count += 1;
                    }
                }
            }
            for e in &printer.entities {
                let r = requirement::of_entity(&*host, &e.nbt);
                if r.is_empty() || r.is_invalid() {
                    break;
                }
                list.require(&*host, &r);
            }
            self.f.to_place += count;
            self.rt.printer = Some(printer);
        }
        self.find_inventories(host);
        for (at, side) in self.rt.inventories.clone() {
            let Some(handler) = self.level.capability(host, &ITEMS, at, Some(api_dir(side))) else { continue };
            for i in 0..handler.size(host) {
                let amount = handler.amount(host, i);
                if amount == 0 {
                    continue;
                }
                if let Some(r) = handler.resource(host, i) {
                    let mut s = r.as_stack().clone();
                    let _ = s.set_count(amount);
                    list.collect(&*host, &s);
                }
            }
        }
        self.rt.checklist = list;
        self.send_update = true;
    }

    /// `SchematicPrinter.shouldPlaceBlock` with the cannon's `shouldPlace` as the predicate.
    fn should_place_block(&self, host: &mut dyn ServerHost, pos: [i32; 3], state: &State, nbt: Option<&Compound>) -> bool {
        let Some(to_replace) = self.level.block_state(&*host, pos) else { return false };
        let replace_name = host.block_state_string(to_replace).unwrap_or_default();
        let other_pos = if state.get("part") == Some("foot") && state.get("facing").is_some() {
            let d = Dir::ALL.into_iter().find(|d| d.name() == state.get("facing").unwrap_or(""));
            d.map(|d| {
                let n = d.normal();
                [pos[0] + n[0], pos[1] + n[1], pos[2] + n[2]]
            })
        } else if state.get("half") == Some("lower") && is_double_block(&state.name) {
            Some([pos[0], pos[1] + 1, pos[2]])
        } else {
            None
        };
        let other = other_pos.and_then(|p| self.level.block_state(&*host, p));
        // `toReplace == state`.
        if State::parse(&replace_name) == *state || (state.is_air() && replace_name.split('[').next() == Some("minecraft:air")) {
            return false;
        }
        let unbreakable = |s: mod_api::BlockState| mod_api::backend_of(&*host).and_then(|b| b.block_state_destroy_speed(s)) == Some(-1.0);
        if unbreakable(to_replace) || other.is_some_and(unbreakable) {
            return false;
        }
        let id = host.block_state_id(&state.to_command());
        let normal_cube = id.and_then(|s| mod_api::backend_of(&*host).and_then(|b| b.block_state_is_redstone_conductor(s))).unwrap_or(false);
        self.should_place(host, pos, state, nbt, to_replace, other, normal_cube)
    }

    /// The cannon's `shouldPlace`.
    #[allow(clippy::too_many_arguments)]
    fn should_place(
        &self,
        host: &mut dyn ServerHost,
        pos: [i32; 3],
        state: &State,
        nbt: Option<&Compound>,
        to_replace: mod_api::BlockState,
        other: Option<mod_api::BlockState>,
        normal_cube: bool,
    ) -> bool {
        let d2: i64 = (0..3).map(|i| ((pos[i] - self.pos[i]) as i64).pow(2)).sum();
        if d2 < 4 {
            return false;
        }
        let has_be = |s: mod_api::BlockState| mod_api::backend_of(&*host).and_then(|b| b.block_state_has_block_entity(s)).unwrap_or(false);
        if !self.f.replace_block_entities && (has_be(to_replace) || other.is_some_and(has_be)) {
            return false;
        }
        if ignore_state(&*host, state, nbt) {
            return false;
        }
        let air = state.is_air();
        let conductor = |s: mod_api::BlockState| mod_api::backend_of(&*host).and_then(|b| b.block_state_is_redstone_conductor(s)).unwrap_or(false);
        let replace_solid = conductor(to_replace) || other.is_some_and(conductor);
        match self.f.replace_mode {
            3 => true,
            2 => !air,
            1 => (normal_cube || !replace_solid) && !air,
            0 => !replace_solid && !air,
            _ => false,
        }
    }

    /// `finishedPrinting`.
    fn finished(&mut self, host: &mut dyn ServerHost) {
        if self.f.replace_mode == 3
            && let Some(printer) = self.rt.printer.as_ref()
        {
            send_block_updates(host, self.level, printer.anchor, printer.lo, printer.hi);
        }
        self.set_slot(SLOT_SCHEMATIC, None);
        self.add_empty_schematic(&*host);
        self.f.state = RunState::Stopped;
        self.f.status = "finished".into();
        self.reset_printer();
        crate::fx::play_at_block(host, self.level, crate::fx::sounds::SCHEMATICANNON_FINISH, self.pos, 1.0, 1.0);
        self.send_update = true;
    }

    /// `tickPrinter`.
    fn tick_printer(&mut self, host: &mut dyn ServerHost) {
        let blueprint = self.slot(SLOT_SCHEMATIC).is_some();
        self.block_skipped = false;
        if !blueprint && self.f.status != "idle" && self.slot(SLOT_EMPTY).is_none() {
            self.f.state = RunState::Stopped;
            self.f.status = "idle".into();
            self.send_update = true;
            return;
        }
        if self.f.state == RunState::Stopped {
            if self.loaded() {
                self.reset_printer();
            }
            return;
        }
        if self.f.state == RunState::Paused && !self.rt.position_not_loaded && self.f.missing.is_none() && self.f.fuel > 0 {
            return;
        }
        if !self.loaded() {
            self.initialize(host);
            return;
        }
        if self.rt.errored {
            return;
        }
        if self.rt.printer_cooldown > 0 {
            self.rt.printer_cooldown -= 1;
            return;
        }
        if self.f.fuel <= 0 && !self.rt.creative_crate {
            self.refill_fuel(host);
            if self.f.fuel <= 0 {
                self.f.state = RunState::Paused;
                self.f.status = "noGunpowder".into();
                self.send_update = true;
                return;
            }
        }
        if self.rt.creative_crate {
            self.f.fuel = 0;
            if self.f.missing.is_some() {
                self.f.missing = None;
                self.f.state = RunState::Running;
            }
        }
        if self.f.missing.is_none() && !self.rt.position_not_loaded {
            let more = self.rt.printer.as_mut().is_some_and(|p| p.advance());
            if !more {
                self.finished(host);
                return;
            }
            self.send_update = true;
        }
        let Some(target) = self.rt.printer.as_ref().and_then(|p| p.target()) else { return };
        if self.level.block_state(&*host, target).is_none() {
            self.rt.position_not_loaded = true;
            self.f.status = "targetNotLoaded".into();
            self.f.state = RunState::Paused;
            return;
        }
        if self.rt.position_not_loaded {
            self.rt.position_not_loaded = false;
            self.f.state = RunState::Running;
        }
        // The current step: a block (its state and data) or an entity.
        let printer = self.rt.printer.as_ref().expect("loaded");
        let entity = printer.current_entity().cloned();
        let rel = printer.current;
        let (state, nbt) = {
            let (s, n) = printer.state_at(rel);
            (s, n.cloned())
        };
        let requirement = match &entity {
            Some(e) => requirement::of_entity(&*host, &e.nbt),
            None => requirement::of_block(&*host, &state, nbt.as_ref()),
        };
        let place = entity.is_some() || self.should_place_block(host, target, &state, nbt.as_ref());
        if requirement.is_invalid() || !place {
            self.send_update = self.f.status != "searching";
            self.f.status = "searching".into();
            self.block_skipped = true;
            return;
        }
        let needs: Vec<Need> = requirement.items().to_vec();
        if !requirement.is_empty() {
            for need in &needs {
                if !self.grab(host, need, false) {
                    if self.f.skip_missing {
                        self.f.status = "skipping".into();
                        self.block_skipped = true;
                        if self.f.missing.is_some() {
                            self.f.missing = None;
                            self.f.state = RunState::Running;
                        }
                        return;
                    }
                    self.f.missing = need.stack.to_nbt(&*host);
                    self.f.state = RunState::Paused;
                    self.f.status = "missingBlock".into();
                    return;
                }
            }
            for need in &needs {
                self.grab(host, need, true);
            }
        }
        self.f.state = RunState::Running;
        let icon = needs.first().map(|n| n.stack.clone());
        match entity {
            Some(e) => {
                self.f.status = "placing".into();
                self.launch(host, target, icon, Launched::Entity(e.nbt.clone(), e.pos, e.yaw));
            }
            None => {
                self.f.status = if state.is_air() { "clearing".into() } else { "placing".into() };
                if state.name == "create:belt" {
                    // `launchBlockOrBelt`: the last part of a belt flies as the whole belt, the other
                    // end as a shaft.
                    let printer = self.rt.printer.as_ref().expect("loaded");
                    match belt_print::strip(&state) {
                        Some(kept) if kept.name == "create:belt" => {
                            let (length, casings) = belt_print::length_and_casings(printer, rel, &kept, nbt.as_ref());
                            self.launch(host, target, icon, Launched::Belt(kept, length, casings));
                        }
                        Some(shaft) => self.launch(host, target, icon, Launched::Block(shaft, None)),
                        None => {}
                    }
                } else {
                    let data = safe_data(&*host, &state, nbt.as_ref());
                    self.launch(host, target, icon, Launched::Block(state, data));
                }
            }
        }
        self.rt.printer_cooldown = DELAY;
        self.f.fuel -= 1;
        self.send_update = true;
        self.f.missing = None;
    }

    /// `launchBlock` / `launchEntity`: the item flies from the cannon to `target`.
    fn launch(&mut self, host: &mut dyn ServerHost, target: [i32; 3], icon: Option<ItemStack>, what: Launched) {
        let counts = match &what {
            Launched::Block(s, _) | Launched::Belt(s, ..) => !s.is_air(),
            Launched::Entity(..) => true,
        };
        if counts {
            self.f.placed += 1;
        }
        let d2: f64 = (0..3).map(|i| ((target[i] - self.pos[i]) as f64).powi(2)).sum();
        let ticks = (d2.sqrt().sqrt() * 4.0).max(10.0) as i32;
        let mut c = Compound::new();
        c.insert("TotalTicks".into(), Tag::Int(ticks));
        c.insert("TicksLeft".into(), Tag::Int(ticks));
        // When it left, so clients animate it without a sync each tick.
        c.insert("HorizonLaunched".into(), Tag::Long(self.level.game_time(&*host).unwrap_or(0)));
        let stack = icon.and_then(|s| s.to_nbt(&*host)).unwrap_or_default();
        c.insert("Stack".into(), Tag::Compound(stack));
        c.insert("Target".into(), Tag::IntArray(target.to_vec()));
        match what {
            Launched::Block(state, data) => {
                c.insert("BlockState".into(), Tag::Compound(state.to_legacy_nbt()));
                if let Some(mut d) = data {
                    for k in ["x", "y", "z", "id"] {
                        d.remove(&k.into());
                    }
                    c.insert("Data".into(), Tag::Compound(d));
                }
            }
            Launched::Belt(state, length, casings) => {
                c.insert("BlockState".into(), Tag::Compound(state.to_legacy_nbt()));
                c.insert("Length".into(), Tag::Int(length));
                c.insert("Casing".into(), Tag::IntArray(casings));
            }
            Launched::Entity(nbt, pos, yaw) => {
                let mut e = nbt;
                e.insert("Pos".into(), crate::schematics::core::template::double_list(pos));
                c.insert("Entity".into(), Tag::Compound(e));
                c.insert("HorizonYaw".into(), Tag::Float(yaw.to_bits()));
            }
        }
        self.f.flying.push(c);
        crate::fx::play_at_block(host, self.level, crate::fx::sounds::SCHEMATICANNON_LAUNCH_BLOCK, self.pos, 1.0, 1.0);
    }

    /// `tickFlyingBlocks`: each counts down, and lands (`LaunchedItem.place`) at 0.
    fn tick_flying(&mut self, host: &mut dyn ServerHost) {
        let mut keep = Vec::new();
        for mut c in std::mem::take(&mut self.f.flying) {
            let left = get_i32(&c, "TicksLeft");
            if left > 0 {
                c.insert("TicksLeft".into(), Tag::Int(left - 1));
                keep.push(c);
                continue;
            }
            let Some(target) = get_pos(&c, "Target") else { continue };
            if let Some(Tag::Compound(state)) = c.get(&"BlockState".into())
                && c.contains_key(&"Length".into())
            {
                let casings = match c.get(&"Casing".into()) {
                    Some(Tag::IntArray(v)) => v.clone(),
                    _ => Vec::new(),
                };
                belt_print::place(host, self.level, target, &State::from_nbt(state), get_i32(&c, "Length"), &casings);
            } else if let Some(Tag::Compound(state)) = c.get(&"BlockState".into()) {
                let state = State::from_nbt(state);
                place_schematic_block(host, self.level, target, &state, get_compound(&c, "Data"));
            } else if let Some(Tag::Compound(e)) = c.get(&"Entity".into()) {
                let pos = match e.get(&"Pos".into()) {
                    Some(Tag::List(l)) if l.len() == 3 => {
                        let v: Vec<f64> = l.iter().map(|t| if let Tag::Double(b) = t { f64::from_bits(*b) } else { 0.0 }).collect();
                        [v[0], v[1], v[2]]
                    }
                    _ => target.map(|v| v as f64 + 0.5),
                };
                crate::schematics::core::server::summon(host, self.level, pos, get_f32(&c, "HorizonYaw"), e);
            }
            self.send_update = true;
        }
        self.f.flying = keep;
    }

    /// `tickPaperPrinter`: a book in the list printer's input becomes the checklist.
    fn tick_paper_printer(&mut self, host: &mut dyn ServerHost) {
        let paper = self.slot(SLOT_BOOK_IN).is_some();
        let out_full = self.slot(SLOT_BOOK_OUT).is_some_and(|s| s.count() >= 1);
        if self.rt.errored {
            return;
        }
        if !self.loaded() {
            if self.slot(SLOT_SCHEMATIC).is_some() {
                self.initialize(host);
            }
            return;
        }
        if paper && !out_full {
            if self.f.paper_progress >= 1.0 {
                self.f.paper_progress = 0.0;
                if !self.rt.dont_update_checklist {
                    self.update_checklist(host);
                }
                self.rt.dont_update_checklist = true;
                let input = self.slot(SLOT_BOOK_IN).cloned();
                self.set_slot(SLOT_BOOK_IN, input.clone().and_then(|s| s.shrink(1)));
                let count = self.slot(SLOT_BOOK_OUT).map(|s| s.count()).unwrap_or(0) + 1;
                // A clipboard in gives a clipboard checklist (`createWrittenClipboard`).
                let clipboard = input.as_ref().is_some_and(|s| s.item().id(&*host) == crate::equipment::storage::clipboard::ID);
                let written = if clipboard { self.rt.checklist.written_clipboard(host) } else { self.rt.checklist.written_book(host) };
                let book = written.map(|mut b| {
                    let _ = b.set_count(count);
                    b
                });
                self.set_slot(SLOT_BOOK_OUT, book);
                self.send_update = true;
            } else {
                self.f.paper_progress += 0.05;
                self.send_update = true;
            }
        } else {
            if self.f.paper_progress != 0.0 {
                self.send_update = true;
            }
            self.f.paper_progress = 0.0;
            self.rt.dont_update_checklist = false;
        }
    }
}

enum Launched {
    Block(State, Option<Compound>),
    /// `LaunchedItem.ForBelt`: the kept end of a belt, its length and each part's casing.
    Belt(State, i32, Vec<i32>),
    Entity(Compound, [f64; 3], f32),
}

/// Blocks with an upper half placed by their lower one (`DoubleBlockHalf`).
fn is_double_block(name: &str) -> bool {
    let path = name.rsplit(':').next().unwrap_or(name);
    path.ends_with("_door")
        || matches!(
            path,
            "tall_grass" | "large_fern" | "sunflower" | "lilac" | "rose_bush" | "peony" | "tall_seagrass" | "pitcher_plant" | "small_dripleaf"
        )
}

/// `SchematicPrinter.sendBlockUpdates`: water just outside the printed box gets a fluid tick, so it
/// flows into cells the print left empty (blocks land without neighbour updates). There is no
/// server call to schedule a fluid tick from here, so the water is set to a flowing state without
/// updates and back: placing the source again schedules its tick (`LiquidBlock.onPlace`). Only
/// plain water blocks; waterlogged blocks on the edge are left as they are.
fn send_block_updates(host: &mut dyn ServerHost, level: LevelRef, anchor: [i32; 3], lo: [i32; 3], hi: [i32; 3]) {
    let Some(source) = host.block_state_id("minecraft:water[level=0]") else { return };
    let Some(flowing) = host.block_state_id("minecraft:water[level=1]") else { return };
    for x in lo[0] - 1..=hi[0] + 1 {
        for y in lo[1] - 1..=hi[1] + 1 {
            for z in lo[2] - 1..=hi[2] + 1 {
                let p = [x, y, z];
                if (0..3).all(|i| p[i] >= lo[i] && p[i] <= hi[i]) {
                    continue;
                }
                let at = [0, 1, 2].map(|i| anchor[i] + p[i]);
                if !level.is_loaded(&*host, at) {
                    continue;
                }
                let Some(here) = level.block_state(&*host, at) else { continue };
                if host.block_state_string(here).as_deref() != Some("minecraft:water[level=0]") {
                    continue;
                }
                let _ = level.set_block(host, at, flowing, BlockUpdateFlags::KNOWN_SHAPE);
                let _ = level.set_block(host, at, source, BlockUpdateFlags::CLIENTS);
            }
        }
    }
}

/// `shouldIgnoreBlockState`: halves placed with their other half, piston heads, belt middles.
fn ignore_state(host: &dyn Host, state: &State, nbt: Option<&Compound>) -> bool {
    if state.name == "minecraft:structure_void" {
        return true;
    }
    let r = requirement::of_block(host, state, nbt);
    if r.is_empty() || r.is_invalid() {
        return false;
    }
    if state.get("half") == Some("upper") && is_double_block(&state.name) {
        return true;
    }
    if state.get("part") == Some("head") && state.name.ends_with("_bed") {
        return true;
    }
    if state.name == "minecraft:piston_head" {
        return true;
    }
    state.name == "create:belt" && state.get("part") == Some("middle")
}

/// `BlockHelper.prepareBlockEntityData`: a block's data travels with it only where Create
/// knows it is safe (`#create:safe_nbt`: signs, banners, links, funnels, ...); a chest's items
/// don't.
fn safe_data(host: &dyn Host, state: &State, nbt: Option<&Compound>) -> Option<Compound> {
    let nbt = nbt?;
    let key = host.block_key(&state.name)?;
    host.block_in_tag(key, "create:safe_nbt").unwrap_or(false).then(|| nbt.clone())
}

/// `BlockHelper.placeSchematicBlock`: the state as a schematic places it (not extended, not
/// waterlogged, an empty composter or cauldron), set without neighbour updates, its data, then
/// the second half a door, a tall plant or a bed places in `setPlacedBy`.
pub fn place_schematic_block(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], state: &State, data: Option<&Compound>) {
    let mut s = state.clone();
    if s.get("extended").is_some() {
        s.set("extended", "false");
    }
    if s.get("waterlogged").is_some() {
        s.set("waterlogged", "false");
    }
    if s.name == "minecraft:composter" {
        s = State::new("minecraft:composter");
    } else if s.name.ends_with("cauldron") && s.name.starts_with("minecraft:") {
        s = State::new("minecraft:cauldron");
    }
    let flags = if s.name == "create:belt" {
        BlockUpdateFlags::CLIENTS
    } else {
        BlockUpdateFlags::CLIENTS | BlockUpdateFlags::KNOWN_SHAPE
    };
    let Some(id) = host.block_state_id(&s.to_command()) else { return };
    if level.set_block(host, pos, id, flags).is_err() {
        return;
    }
    if let Some(d) = data
        && let Some(entity) = host.block_entity(level, pos)
    {
        let mut d = d.clone();
        for k in ["x", "y", "z", "id"] {
            d.remove(&k.into());
        }
        let _ = entity.merge_data(host, d);
        host.block_entity_sync(pos);
    }
    // `setPlacedBy`: the other half.
    let other = if s.get("half") == Some("lower") && is_double_block(&s.name) {
        let mut up = s.clone();
        up.set("half", "upper");
        Some(([pos[0], pos[1] + 1, pos[2]], up))
    } else if s.get("part") == Some("foot") && s.name.ends_with("_bed") {
        Dir::ALL.into_iter().find(|d| Some(d.name()) == s.get("facing")).map(|d| {
            let n = d.normal();
            let mut head = s.clone();
            head.set("part", "head");
            ([pos[0] + n[0], pos[1] + n[1], pos[2] + n[2]], head)
        })
    } else {
        None
    };
    if let Some((at, st)) = other
        && let Some(id) = host.block_state_id(&st.to_command())
    {
        let _ = level.set_block(host, at, id, BlockUpdateFlags::CLIENTS | BlockUpdateFlags::NEIGHBORS);
    }
}

/// The block entity's tick (`SchematicannonBlockEntity.tick` on the server).
pub fn tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
    let dim = host.dimension().to_owned();
    let Some(level) = host.level(&dim) else { return };
    let pos = event.pos;
    let mut guard = RUNTIME.lock().unwrap();
    let map = guard.get_or_insert_with(HashMap::new);
    let rt = map.entry((dim, pos)).or_default();
    let entity = &mut event.entity;
    if entity.items.len() < 5 {
        entity.items.resize(5, None);
    }
    let f = Fields::read(&entity.nbt);
    let mut c = Cannon { level, pos, f, items: &mut entity.items, rt, send_update: false, block_skipped: false };
    let before = c.f.clone();
    if c.f.state != RunState::Stopped {
        c.rt.neighbour_cooldown -= 1;
        if c.rt.neighbour_cooldown < 0 {
            c.rt.neighbour_cooldown = NEIGHBOUR_CHECKING;
            c.find_inventories(host);
        }
    }
    // `lazyTick` every 30 ticks.
    c.rt.lazy -= 1;
    if c.rt.lazy <= 0 {
        c.rt.lazy = LAZY_TICK_RATE;
        c.find_inventories(host);
    }
    c.tick_flying(host);
    c.tick_paper_printer(host);
    c.refill_fuel(host);
    let mut skips = 1000;
    c.block_skipped = true;
    while c.block_skipped && skips > 0 {
        skips -= 1;
        c.tick_printer(host);
    }
    c.f.progress = if c.f.to_place > 0 { c.f.placed as f32 / c.f.to_place as f32 } else { 0.0 };
    // Clients see the slots' contents in the screen (the highlight, the shots with backup).
    let seen: Vec<(String, u32)> =
        c.items.iter().map(|s| (item_id(&*host, s).unwrap_or_default(), s.as_ref().map(|s| s.count()).unwrap_or(0))).collect();
    if seen != c.rt.slots_seen {
        c.rt.slots_seen = seen;
        c.send_update = true;
    }
    let changed = c.send_update || c.f.flying.len() != before.flying.len() || !c.f.flying.is_empty();
    let printer = c.rt.printer.as_ref().map(|p| p.write());
    let creative = c.rt.creative_crate;
    let send = c.send_update;
    let gunpowder = c.slot(SLOT_GUNPOWDER).map(|s| s.count()).unwrap_or(0);
    let has_schematic = c.slot(SLOT_SCHEMATIC).is_some();
    let f = c.f;
    f.write(&mut entity.nbt);
    match printer {
        Some(p) => {
            entity.nbt.insert("Printer".into(), Tag::Compound(p));
        }
        None => {
            let mut p = Compound::new();
            p.insert("EntityProgress".into(), Tag::Int(-1));
            p.insert("PrintStage".into(), Tag::String("BLOCKS".into()));
            p.insert("DeferredBlocks".into(), Tag::List(Vec::new()));
            entity.nbt.insert("Printer".into(), Tag::Compound(p));
        }
    }
    // The menu's data slots (what the screen shows).
    let flags = creative as i32 | (f.skip_missing as i32) << 1 | (f.replace_block_entities as i32) << 2 | (f.replace_mode & 3) << 3;
    let want = [
        super::STATUSES.iter().position(|s| *s == f.status).unwrap_or(0) as i32,
        (f.progress.min(1.0) * 1000.0) as i32,
        (f.paper_progress.min(1.0) * 1000.0) as i32,
        f.fuel,
        f.state as i32,
        flags,
        gunpowder as i32,
    ];
    if entity.data.len() < want.len() {
        entity.data.resize(want.len(), 0);
    }
    let mut data_changed = false;
    for (i, v) in want.iter().enumerate() {
        if entity.data[i] != *v {
            entity.data[i] = *v;
            data_changed = true;
        }
    }
    entity.nbt.insert("HorizonCreativeCrate".into(), Tag::Byte(creative as i8));
    entity.nbt.insert("HorizonGunpowder".into(), Tag::Int(gunpowder as i32));
    entity.nbt.insert("HorizonSchematic".into(), Tag::Byte(has_schematic as i8));
    drop(guard);
    if send {
        host.block_entity_sync(pos);
    }
    *event.reply = if changed || send || data_changed { mod_api::BlockEntityTickReply::Changed } else { mod_api::BlockEntityTickReply::Unchanged };
}

/// `ConfigureSchematicannonPacket.handle`, on the cannon at `pos`.
pub fn configure(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], option: Opt, set: bool) {
    let Some(entity) = host.block_entity(level, pos) else { return };
    let Some(data) = entity.data(&*host) else { return };
    let mut f = Fields::read(&data);
    match option {
        Opt::DontReplace | Opt::ReplaceSolid | Opt::ReplaceAny | Opt::ReplaceEmpty => {
            f.replace_mode = Opt::ALL.iter().position(|o| *o == option).unwrap_or(2) as i32;
        }
        Opt::SkipMissing => f.skip_missing = set,
        Opt::SkipBlockEntities => f.replace_block_entities = set,
        Opt::Play => {
            f.state = RunState::Running;
            f.status = "running".into();
        }
        Opt::Pause => {
            f.state = RunState::Paused;
            f.status = "paused".into();
        }
        Opt::Stop => {
            f.state = RunState::Stopped;
            f.status = "stopped".into();
        }
    }
    let mut out = Compound::new();
    f.write(&mut out);
    let _ = entity.merge_data(host, out);
    host.block_entity_sync(pos);
}

/// `setPlacedBy`: the cannon faces where the placer looked (sneaking: the other way), in
/// sixteenths of a turn.
pub fn placed_by(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], placer: mod_api::EntityRef) {
    let Some([yaw, _]) = mod_api::backend_of(&*host).and_then(|b| b.entity_rotation(placer)) else { return };
    let sneak = placer.is_shift_key_down(&*host).unwrap_or(false);
    let turned = yaw + if sneak { 180.0 } else { 0.0 };
    // `-Mth.floor(turned * 16 / 360 + 0.5) & 15`: Java negates before the mask.
    let step = (-((turned * 16.0 / 360.0 + 0.5).floor() as i32)) & 15;
    let default_yaw_java = step as f32 * 360.0 / 16.0;
    let Some(entity) = host.block_entity(level, pos) else { return };
    let mut c = Compound::new();
    c.insert("DefaultYaw".into(), Tag::Float(default_yaw_java.to_bits()));
    let _ = entity.merge_data(host, c);
    host.block_entity_sync(pos);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_round_trip_with_create_keys() {
        let mut c = Compound::new();
        let mut f = Fields::read(&c);
        assert_eq!(f.replace_mode, 2);
        assert_eq!(f.status, "idle");
        f.replace_mode = 3;
        f.skip_missing = true;
        f.write(&mut c);
        let o = get_compound(&c, "Options").unwrap();
        assert_eq!(get_i32(o, "replace_mode"), 3);
        assert!(get_bool(o, "skip_missing"));
        assert_eq!(Fields::read(&c).replace_mode, 3);
    }
}
