//! The mechanical arm (`ArmBlockEntity`): takes items from its input points and puts them on its
//! output points, a whole stack at a time, moving `min(256, |rpm|) / 1024` of the way a tick.
//! Points are kept as Create keeps them (`InteractionPoints`: `Type`, `Pos` relative to the arm,
//! `Mode`), picked by clicking blocks with the arm item before placing it
//! (`ArmInteractionPointHandler`).
//!
//! Point types ported: depots (and saws facing up, ejectors), belts, basins, chutes, funnels
//! (deposit only), millstones, blaze burners (deposit only), crushing wheels (deposit only),
//! composters, jukeboxes, deployers. Not ported: crafters, packagers, campfires, respawn anchors,
//! the jukebox dance.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use mod_api::{Compound, Direction, Host, ItemStack, LevelRef, ServerHost, Tag};

use crate::kinetics::geometry::Dir;
use crate::kinetics::world::{f32_tag, get_bool, get_f32, get_i32};

use super::{belt, inventory};

pub const POINTS: &str = "InteractionPoints";
pub const PHASE: &str = "Phase";
pub const HELD: &str = "HeldItem";
pub const INDEX: &str = "TargetPointIndex";
pub const PROGRESS: &str = "MovementProgress";
pub const POWERED: &str = "Powered";
/// `ScrollOptionBehaviour<SelectionMode>`: round robin, forced round robin, prefer first.
pub const MODE: &str = "ScrollValue";
// The port's own: Create keeps these in fields it doesn't save.
const LAST_IN: &str = "LastInput";
const LAST_OUT: &str = "LastOutput";
const LAZY: &str = "LazyTick";
const READY: &str = "Initialized";

/// `mechanicalArmRange`.
pub const RANGE: i32 = 5;
/// `Item.ABSOLUTE_MAX_STACK_SIZE`.
const MAX: u32 = 99;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    SearchInputs,
    MoveToInput,
    SearchOutputs,
    MoveToOutput,
    Dancing,
}

impl Phase {
    pub fn name(self) -> &'static str {
        match self {
            Phase::SearchInputs => "SEARCH_INPUTS",
            Phase::MoveToInput => "MOVE_TO_INPUT",
            Phase::SearchOutputs => "SEARCH_OUTPUTS",
            Phase::MoveToOutput => "MOVE_TO_OUTPUT",
            Phase::Dancing => "DANCING",
        }
    }

    pub fn parse(s: &str) -> Phase {
        match s {
            "MOVE_TO_INPUT" => Phase::MoveToInput,
            "SEARCH_OUTPUTS" => Phase::SearchOutputs,
            "MOVE_TO_OUTPUT" => Phase::MoveToOutput,
            "DANCING" => Phase::Dancing,
            _ => Phase::SearchInputs,
        }
    }

    pub fn of(nbt: &Compound) -> Phase {
        match nbt.get(&PHASE.into()) {
            Some(Tag::String(s)) => Phase::parse(&s.to_string_lossy()),
            _ => Phase::SearchInputs,
        }
    }
}

/// `AllArmInteractionPointTypes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Basin,
    Belt,
    BlazeBurner,
    Chute,
    CrushingWheels,
    Deployer,
    Depot,
    Funnel,
    Millstone,
    Saw,
    Composter,
    Jukebox,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Basin => "create:basin",
            Kind::Belt => "create:belt",
            Kind::BlazeBurner => "create:blaze_burner",
            Kind::Chute => "create:chute",
            Kind::CrushingWheels => "create:crushing_wheels",
            Kind::Deployer => "create:deployer",
            Kind::Depot => "create:depot",
            Kind::Funnel => "create:funnel",
            Kind::Millstone => "create:millstone",
            Kind::Saw => "create:saw",
            Kind::Composter => "create:composter",
            Kind::Jukebox => "create:jukebox",
        }
    }

    fn parse(s: &str) -> Option<Kind> {
        Some(match s {
            "create:basin" => Kind::Basin,
            "create:belt" => Kind::Belt,
            "create:blaze_burner" => Kind::BlazeBurner,
            "create:chute" => Kind::Chute,
            "create:crushing_wheels" => Kind::CrushingWheels,
            "create:deployer" => Kind::Deployer,
            "create:depot" => Kind::Depot,
            "create:funnel" => Kind::Funnel,
            "create:millstone" => Kind::Millstone,
            "create:saw" => Kind::Saw,
            "create:composter" => Kind::Composter,
            "create:jukebox" => Kind::Jukebox,
            _ => return None,
        })
    }

    /// Points that never give items (`DepositOnlyArmInteractionPoint`).
    fn deposit_only(self) -> bool {
        matches!(self, Kind::BlazeBurner | Kind::CrushingWheels | Kind::Funnel)
    }

    /// `canCreatePoint`.
    pub fn fits(self, host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
        let id = id_at(host, level, pos);
        let prop = |k: &str| level.block_property(host, pos, k);
        match self {
            Kind::Basin => id == "create:basin",
            Kind::Belt => {
                id == "create:belt"
                    && !matches!(
                        id_at(host, level, [pos[0], pos[1] + 1, pos[2]]).as_str(),
                        "create:andesite_tunnel" | "create:brass_tunnel"
                    )
                    && !matches!(prop("slope").as_deref(), Some("vertical" | "sideways"))
            }
            Kind::BlazeBurner => id == "create:blaze_burner",
            Kind::Chute => matches!(id.as_str(), "create:chute" | "create:smart_chute"),
            Kind::CrushingWheels => {
                id == "create:crushing_wheel_controller"
                    || id == "minecraft:air" && crate::processing::crusher::is_gap(host, level, pos)
            }
            Kind::Deployer => id == "create:deployer",
            Kind::Depot => matches!(id.as_str(), "create:depot" | "create:weighted_ejector"),
            Kind::Funnel => {
                id.ends_with("_funnel")
                    && prop("extracting").as_deref() != Some("true")
                    && prop("shape").as_deref() != Some("pushing")
            }
            Kind::Millstone => id == "create:millstone",
            Kind::Saw => {
                id == "create:mechanical_saw" && prop("facing").as_deref() == Some("up")
            }
            Kind::Composter => id == "minecraft:composter",
            Kind::Jukebox => id == "minecraft:jukebox",
        }
    }

    /// `ArmInteractionPointType.getPrimaryType`: the first type that fits, in registry order.
    pub fn primary(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<Kind> {
        [
            Kind::Basin,
            Kind::Belt,
            Kind::BlazeBurner,
            Kind::Chute,
            Kind::CrushingWheels,
            Kind::Deployer,
            Kind::Depot,
            Kind::Funnel,
            Kind::Millstone,
            Kind::Saw,
            Kind::Composter,
            Kind::Jukebox,
        ]
        .into_iter()
        .find(|k| k.fits(host, level, pos))
    }
}

fn id_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> String {
    level.block(host, pos).map(|b| b.id(host)).unwrap_or_default()
}

/// An interaction point (`ArmInteractionPoint`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Point {
    pub kind: Kind,
    pub pos: [i32; 3],
    /// `Mode.TAKE`; else `DEPOSIT`.
    pub take: bool,
}

impl Point {
    fn to_tag(self, anchor: [i32; 3]) -> Tag {
        let mut c = Compound::new();
        c.insert("Type".into(), Tag::String(self.kind.name().into()));
        c.insert(
            "Pos".into(),
            Tag::IntArray(
                (0..3)
                    .map(|i| self.pos[i] - anchor[i])
                    .collect::<Vec<_>>()
                    .into(),
            ),
        );
        c.insert(
            "Mode".into(),
            Tag::String(if self.take { "TAKE" } else { "DEPOSIT" }.into()),
        );
        Tag::Compound(c)
    }

    fn from_tag(tag: &Tag, anchor: [i32; 3]) -> Option<Point> {
        let Tag::Compound(c) = tag else { return None };
        let kind = match c.get(&"Type".into()) {
            Some(Tag::String(s)) => Kind::parse(&s.to_string_lossy())?,
            _ => return None,
        };
        // `NBTHelper.readBlockPos`: an int array, or the older `{X, Y, Z}`.
        let rel = match c.get(&"Pos".into()) {
            Some(Tag::IntArray(a)) if a.len() == 3 => [a[0], a[1], a[2]],
            Some(Tag::Compound(p)) => [get_i32(p, "X"), get_i32(p, "Y"), get_i32(p, "Z")],
            _ => return None,
        };
        let take = matches!(c.get(&"Mode".into()), Some(Tag::String(s)) if s.to_string_lossy() == "TAKE");
        Some(Point {
            kind,
            pos: [anchor[0] + rel[0], anchor[1] + rel[1], anchor[2] + rel[2]],
            take: take && !kind.deposit_only(),
        })
    }

    fn valid(&self, host: &dyn Host, level: LevelRef) -> bool {
        self.kind.fits(host, level, self.pos)
    }

    /// `getSlotCount`.
    fn slots(&self, host: &mut dyn ServerHost, level: LevelRef) -> usize {
        match self.kind {
            k if k.deposit_only() => 0,
            Kind::Belt => 1,
            _ => inventory::slots(host, level, self.pos, Some(Direction::Up)),
        }
    }

    /// `extract(arm, slot, amount, simulate)`.
    fn extract(
        &self,
        host: &mut dyn ServerHost,
        level: LevelRef,
        slot: usize,
        amount: u32,
        simulate: bool,
    ) -> Option<ItemStack> {
        match self.kind {
            k if k.deposit_only() => None,
            Kind::Belt => belt::segment_extract(host, level, self.pos, amount, simulate),
            _ => inventory::extract_slot(
                host,
                level,
                self.pos,
                Some(Direction::Up),
                slot,
                amount,
                simulate,
            ),
        }
    }

    /// `insert(arm, stack, simulate)`: what is left.
    fn insert(
        &self,
        host: &mut dyn ServerHost,
        level: LevelRef,
        stack: ItemStack,
        simulate: bool,
    ) -> Option<ItemStack> {
        match self.kind {
            Kind::Belt => belt::insert_from_side(host, level, self.pos, Dir::Up, stack, 0.0, simulate),
            Kind::CrushingWheels => {
                // `CrushingWheelPoint`: into the controller's inventory while it is empty. The
                // port's wheels take what falls into their gap: the stack is dropped there.
                let p = [self.pos[0] as f64, self.pos[1] as f64, self.pos[2] as f64];
                let busy = level
                    .entities_in(&*host, p, [p[0] + 1.0, p[1] + 1.0, p[2] + 1.0])
                    .unwrap_or_default()
                    .into_iter()
                    .any(|e| host.item_entity(e).is_some());
                if busy {
                    return Some(stack);
                }
                if !simulate {
                    let _ = level.spawn_item(host, p[0] + 0.5, p[1] + 0.5, p[2] + 0.5, stack, 0);
                }
                None
            }
            Kind::Funnel => {
                // `FunnelPoint.insert`: into what the funnel sits on, unless it is powered.
                let prop = |host: &dyn Host, k: &str| level.block_property(host, self.pos, k);
                if prop(&*host, "powered").as_deref() == Some("true") {
                    return Some(stack);
                }
                let Some(facing) = prop(&*host, "facing").and_then(|f| Dir::parse(&f)) else {
                    return Some(stack);
                };
                let n = facing.opposite().normal();
                let behind = [self.pos[0] + n[0], self.pos[1] + n[1], self.pos[2] + n[2]];
                if !crate::logistics::filter::accepts(&*host, level, self.pos, &stack) {
                    return Some(stack);
                }
                inventory::insert_in_order(
                    host,
                    level,
                    behind,
                    Some(super::funnel::api_dir(facing)),
                    stack,
                    simulate,
                )
            }
            _ => inventory::insert_in_order(
                host,
                level,
                self.pos,
                Some(Direction::Up),
                stack,
                simulate,
            ),
        }
    }
}

pub fn read_points(nbt: &Compound, anchor: [i32; 3]) -> Vec<Point> {
    match nbt.get(&POINTS.into()) {
        Some(Tag::List(l)) => l.iter().filter_map(|t| Point::from_tag(t, anchor)).collect(),
        _ => Vec::new(),
    }
}

pub fn write_points(nbt: &mut Compound, anchor: [i32; 3], points: &[Point]) {
    nbt.insert(
        POINTS.into(),
        Tag::List(points.iter().map(|p| p.to_tag(anchor)).collect()),
    );
}

fn held(host: &dyn Host, nbt: &Compound) -> Option<ItemStack> {
    match nbt.get(&HELD.into()) {
        Some(Tag::Compound(c)) => ItemStack::from_nbt(host, c),
        _ => None,
    }
}

fn set_held(host: &dyn Host, nbt: &mut Compound, stack: Option<&ItemStack>) {
    let tag = stack
        .and_then(|s| s.to_nbt(host))
        .unwrap_or_default();
    nbt.insert(HELD.into(), Tag::Compound(tag));
}

/// The stack the arm holds, for drawing and dropping.
pub fn held_stack(host: &dyn Host, nbt: &Compound) -> Option<ItemStack> {
    held(host, nbt)
}

#[derive(Default)]
pub struct Out {
    pub changed: bool,
    /// What clients draw changed (phase, target, held item): send it. Progress alone isn't sent:
    /// clients count it from when the target changed.
    pub send: bool,
    /// Block entities the arm changed whose clients must hear of it.
    pub sync: Vec<[i32; 3]>,
}

struct Arm<'a> {
    host: &'a mut dyn ServerHost,
    level: LevelRef,
    nbt: &'a mut Compound,
    inputs: Vec<Point>,
    outputs: Vec<Point>,
    out: Out,
}

impl Arm<'_> {
    fn phase(&self) -> Phase {
        Phase::of(self.nbt)
    }

    fn set_phase(&mut self, p: Phase) {
        self.nbt
            .insert(PHASE.into(), Tag::String(p.name().into()));
    }

    fn progress(&self) -> f32 {
        get_f32(self.nbt, PROGRESS)
    }

    fn set_progress(&mut self, v: f32) {
        self.nbt.insert(PROGRESS.into(), f32_tag(v));
    }

    fn index(&self) -> i32 {
        get_i32(self.nbt, INDEX)
    }

    fn mode(&self) -> i32 {
        get_i32(self.nbt, MODE)
    }

    fn last(&self, key: &str) -> i32 {
        if self.nbt.get(&key.into()).is_some() {
            get_i32(self.nbt, key)
        } else {
            -1
        }
    }

    fn set_last(&mut self, key: &str, v: i32) {
        self.nbt.insert(key.into(), Tag::Int(v));
    }

    fn targeted(&self) -> Option<Point> {
        let i = usize::try_from(self.index()).ok()?;
        match self.phase() {
            Phase::MoveToInput => self.inputs.get(i).copied(),
            Phase::MoveToOutput => self.outputs.get(i).copied(),
            _ => None,
        }
    }

    fn lazy_tick(&mut self) {
        if self.progress() < 0.5 {
            return;
        }
        if self.phase() == Phase::SearchOutputs {
            self.search_for_destination();
        }
    }

    fn select(&mut self, input: bool, index: usize) {
        self.set_phase(if input {
            Phase::MoveToInput
        } else {
            Phase::MoveToOutput
        });
        self.nbt.insert(INDEX.into(), Tag::Int(index as i32));
        self.set_progress(0.0);
        self.set_last(if input { LAST_IN } else { LAST_OUT }, index as i32);
        self.out.changed = true;
        self.out.send = true;
    }

    /// `simulateInsertion`.
    fn simulate_insertion(&mut self, mut stack: Option<ItemStack>) -> Option<ItemStack> {
        for p in self.outputs.clone() {
            let Some(s) = stack.take() else { break };
            stack = if p.valid(&*self.host, self.level) {
                p.insert(self.host, self.level, s, true)
            } else {
                Some(s)
            };
        }
        stack
    }

    /// `getDistributableAmount`.
    fn distributable(&mut self, p: Point, slot: usize) -> u32 {
        let Some(stack) = p.extract(self.host, self.level, slot, MAX, true) else {
            return 0;
        };
        let count = stack.count();
        let item = stack.item();
        match self.simulate_insertion(Some(stack)) {
            None => count,
            Some(rest) if rest.item() == item => count - rest.count(),
            Some(_) => count,
        }
    }

    fn search_for_item(&mut self) {
        if get_bool(self.nbt, POWERED) {
            return;
        }
        let mode = self.mode();
        let last = self.last(LAST_IN);
        let start = if mode == 2 { 0 } else { last + 1 };
        let range = if mode == 1 {
            last + 2
        } else {
            self.inputs.len() as i32
        }
        .min(self.inputs.len() as i32);
        let mut found = false;
        'points: for i in start.max(0)..range {
            let p = self.inputs[i as usize];
            if !p.valid(&*self.host, self.level) {
                continue;
            }
            for j in 0..p.slots(self.host, self.level) {
                if self.distributable(p, j) == 0 {
                    continue;
                }
                self.select(true, i as usize);
                found = true;
                break 'points;
            }
        }
        if !found && mode == 0 {
            self.set_last(LAST_IN, -1);
        }
        if self.last(LAST_IN) == self.inputs.len() as i32 - 1 {
            self.set_last(LAST_IN, -1);
        }
    }

    fn search_for_destination(&mut self) {
        let Some(stack) = held(&*self.host, self.nbt) else {
            return;
        };
        let mode = self.mode();
        let last = self.last(LAST_OUT);
        let start = if mode == 2 { 0 } else { last + 1 };
        let range = if mode == 1 {
            last + 2
        } else {
            self.outputs.len() as i32
        }
        .min(self.outputs.len() as i32);
        let mut found = false;
        for i in start.max(0)..range {
            let p = self.outputs[i as usize];
            if !p.valid(&*self.host, self.level) {
                continue;
            }
            let rest = p.insert(self.host, self.level, stack.clone(), true);
            if rest.as_ref() == Some(&stack) {
                continue;
            }
            self.select(false, i as usize);
            found = true;
            break;
        }
        if !found && mode == 0 {
            self.set_last(LAST_OUT, -1);
        }
        if self.last(LAST_OUT) == self.outputs.len() as i32 - 1 {
            self.set_last(LAST_OUT, -1);
        }
    }

    fn deposit(&mut self) {
        let mut stack = held(&*self.host, self.nbt);
        if let Some(p) = self.targeted()
            && p.valid(&*self.host, self.level)
            && let Some(s) = stack.take()
        {
            stack = p.insert(self.host, self.level, s, false);
            self.touched(p);
        }
        set_held(&*self.host, self.nbt, stack.as_ref());
        self.set_phase(if stack.is_none() {
            Phase::SearchInputs
        } else {
            Phase::SearchOutputs
        });
        self.set_progress(0.0);
        self.nbt.insert(INDEX.into(), Tag::Int(-1));
        self.out.changed = true;
        self.out.send = true;
    }

    fn collect(&mut self) {
        if let Some(p) = self.targeted()
            && p.valid(&*self.host, self.level)
        {
            for i in 0..p.slots(self.host, self.level) {
                let amount = self.distributable(p, i);
                if amount == 0 {
                    continue;
                }
                let taken = p.extract(self.host, self.level, i, amount, false);
                self.touched(p);
                set_held(&*self.host, self.nbt, taken.as_ref());
                self.set_phase(Phase::SearchOutputs);
                self.set_progress(0.0);
                self.nbt.insert(INDEX.into(), Tag::Int(-1));
                self.out.changed = true;
                self.out.send = true;
                return;
            }
        }
        self.set_phase(Phase::SearchInputs);
        self.set_progress(0.0);
        self.nbt.insert(INDEX.into(), Tag::Int(-1));
        self.out.changed = true;
        self.out.send = true;
    }

    /// A belt's items live in its start part: that one is sent to clients.
    fn touched(&mut self, p: Point) {
        let at = if p.kind == Kind::Belt {
            belt::controller_of(&*self.host, self.level, p.pos).map(|(s, _, _)| s)
        } else {
            Some(p.pos)
        };
        if let Some(at) = at {
            self.out.sync.push(at);
        }
        // A depot's clients draw its `Display`, written when its slots change by its own hand.
        if p.kind == Kind::Depot
            && id_at(&*self.host, self.level, p.pos) == "create:depot"
            && let Some(slots) = crate::processing::depot::read_slots(
                &*self.host,
                self.level,
                p.pos,
                crate::processing::depot::SLOTS,
            )
        {
            crate::processing::depot::refresh_display(self.host, self.level, p.pos, &slots);
        }
    }
}

/// `ArmBlockEntity.tick` on the server, `speed` the arm's rpm.
pub fn tick(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    speed: f32,
    nbt: &mut Compound,
) -> Out {
    let mut points = read_points(nbt, pos);
    let mut arm = Arm {
        host,
        level,
        nbt,
        inputs: Vec::new(),
        outputs: Vec::new(),
        out: Out::default(),
    };
    // `initInteractionPoints`, once: points that no longer fit are dropped, inputs first.
    if !get_bool(arm.nbt, READY) {
        points.retain(|p| p.valid(&*arm.host, level));
        let (ins, outs): (Vec<Point>, Vec<Point>) = points.iter().partition(|p| p.take);
        points = ins.into_iter().chain(outs).collect();
        write_points(arm.nbt, pos, &points);
        arm.nbt.insert(READY.into(), Tag::Byte(1));
        let phase = arm.phase();
        arm.set_phase(phase);
        arm.nbt.insert(LAZY.into(), Tag::Int(10));
        if arm.nbt.get(&INDEX.into()).is_none() {
            arm.nbt.insert(INDEX.into(), Tag::Int(0));
        }
        arm.out.changed = true;
        arm.out.send = true;
        // `SmartBlockEntity.initialize`.
        arm.inputs = points.iter().copied().filter(|p| p.take).collect();
        arm.outputs = points.iter().copied().filter(|p| !p.take).collect();
        arm.lazy_tick();
    }
    arm.inputs = points.iter().copied().filter(|p| p.take).collect();
    arm.outputs = points.iter().copied().filter(|p| !p.take).collect();
    // `redstoneUpdate`, from `neighborChanged`.
    let powered = if super::take_redstone_change(level.dimension_id(), pos) {
        level.has_neighbor_signal(&*arm.host, pos)
    } else {
        get_bool(arm.nbt, POWERED)
    };
    if powered != get_bool(arm.nbt, POWERED) {
        arm.nbt.insert(POWERED.into(), Tag::Byte(powered as i8));
        arm.out.changed = true;
        if !powered && arm.progress() >= 1.0 {
            arm.search_for_item();
        }
    }
    // `SmartBlockEntity.tick`: the lazy tick every 11th tick.
    let lazy = get_i32(arm.nbt, LAZY);
    if lazy <= 0 {
        arm.nbt.insert(LAZY.into(), Tag::Int(10));
        arm.lazy_tick();
    } else {
        arm.nbt.insert(LAZY.into(), Tag::Int(lazy - 1));
    }
    // `tickMovementProgress`.
    let before = arm.progress();
    let reached_before = before >= 1.0;
    let progress = (before + speed.abs().min(256.0) / 1024.0).min(1.0);
    if progress != before {
        arm.set_progress(progress);
        arm.out.changed = true;
    }
    let reached = !reached_before && progress >= 1.0;
    if progress < 1.0 {
        if arm.phase() == Phase::MoveToInput
            && let Some(p) = arm.targeted()
            && p.kind == Kind::Belt
        {
            belt::lock_externally(level.dimension_id(), p.pos);
        }
        return arm.out;
    }
    match arm.phase() {
        Phase::MoveToInput => arm.collect(),
        Phase::MoveToOutput => arm.deposit(),
        Phase::SearchInputs | Phase::Dancing => arm.search_for_item(),
        Phase::SearchOutputs => {}
    }
    if reached {
        arm.lazy_tick();
    }
    arm.out
}

/// Players' picked points, by player, while they hold an arm (`ArmInteractionPointHandler`).
static SELECTIONS: LazyLock<Mutex<HashMap<u128, (String, Vec<Point>)>>> =
    LazyLock::new(Default::default);

/// A click with the arm item on `pos`: a new point there starts as an input, a known one
/// switches between input and output (`cycleMode`). False when the block can't be a point.
pub fn select(host: &dyn Host, level: LevelRef, player: u128, pos: [i32; 3]) -> bool {
    let Some(kind) = Kind::primary(host, level, pos) else {
        return false;
    };
    let mut all = SELECTIONS.lock().unwrap();
    let entry = all
        .entry(player)
        .or_insert_with(|| (level.dimension_id().to_owned(), Vec::new()));
    if entry.0 != level.dimension_id() {
        *entry = (level.dimension_id().to_owned(), Vec::new());
    }
    match entry.1.iter_mut().find(|p| p.pos == pos) {
        Some(p) => {
            if !p.kind.deposit_only() {
                p.take = !p.take;
            }
        }
        None => entry.1.push(Point {
            kind,
            pos,
            // `cycleMode` from `DEPOSIT`.
            take: !kind.deposit_only(),
        }),
    }
    true
}

/// The arm placed at `pos` by `player` takes their picked points within range
/// (`ArmPlacementPacket`, `flushSettings`).
pub fn placed(host: &mut dyn ServerHost, level: LevelRef, player: u128, pos: [i32; 3]) {
    let Some((dim, points)) = SELECTIONS.lock().unwrap().remove(&player) else {
        return;
    };
    if dim != level.dimension_id() {
        return;
    }
    let points: Vec<Point> = points
        .into_iter()
        .filter(|p| {
            let d: i32 = (0..3).map(|i| (p.pos[i] - pos[i]).pow(2)).sum();
            d < RANGE * RANGE
        })
        .collect();
    let Some(entity) = host.block_entity(level, pos) else {
        return;
    };
    let mut data = Compound::new();
    write_points(&mut data, pos, &points);
    let _ = entity.merge_data(host, data);
}

/// An empty-handed or any use on the arm hands its held item to the player (`ArmBlock.useItemOn`).
pub fn take_held(host: &dyn Host, nbt: &mut Compound) -> Option<ItemStack> {
    let stack = held(host, nbt)?;
    set_held(host, nbt, None);
    nbt.insert(PHASE.into(), Tag::String(Phase::SearchInputs.name().into()));
    Some(stack)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn points_round_trip_relative_to_the_arm() {
        let anchor = [10, 64, -3];
        let p = Point {
            kind: Kind::Depot,
            pos: [12, 64, -3],
            take: true,
        };
        let tag = p.to_tag(anchor);
        assert_eq!(Point::from_tag(&tag, anchor), Some(p));
        // A funnel never takes, whatever its tag says.
        let f = Point {
            kind: Kind::Funnel,
            pos: [9, 65, -3],
            take: true,
        };
        assert!(!Point::from_tag(&f.to_tag(anchor), anchor).unwrap().take);
    }
}
