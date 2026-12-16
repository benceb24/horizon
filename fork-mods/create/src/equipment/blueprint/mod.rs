//! The crafting blueprint (`BlueprintItem`, `BlueprintEntity`, `BlueprintMenu`,
//! `BlueprintRenderer`).
//!
//! Create's blueprint is a hanging entity of its own. A wasm mod has none, so a blueprint here
//! is made of vanilla entities, as seats are: an `item_display` showing Create's blueprint model
//! (`entity/crafting_blueprint_{small,medium,large}` through the item models in
//! `content/assets/create/items/`), one `minecraft:interaction` per section (1x1, 2x2 or 3x3)
//! that takes the player's clicks, and a small `item_display` per section showing its result
//! (and secondary item) on the paper. All are saved with their chunk; the blueprint itself (its
//! place, facing, size, entities and each section's 11 slots) is kept in the world's
//! `blueprints.dat` ([`BLUEPRINTS`]).
//!
//! A right click on a section with a recipe crafts it from the player's inventory (sneaking:
//! until it fails or 64 items are made); on an empty section, or holding a wrench, it opens the
//! recipe screen ([`screen`]). A left click on a section with a recipe clears it; otherwise it
//! breaks the blueprint (the item drops outside creative). It breaks too when its wall goes.
//! Clicks are read from the interactions (`entity_interact`, and the attack the interaction
//! records for a left click, polled each tick).
//!
//! Differences: the section a click picks and the one a result is drawn on are the same here
//! (Create's `getSectionAt` and its renderer index sections transposed); the ingredient overlay
//! (`BlueprintOverlayRenderer`) isn't drawn; recipes whose result needs components are made
//! without them.

pub mod screen;

use std::sync::{Mutex, OnceLock};

use mod_api::serde_json::Value;
use mod_api::{
    Compound, EntityRef, Hand, Host, HostSide, InteractionResult, ItemStack, LevelRef, LivingRef, PayloadCodec,
    PayloadId, PlayerRef, Registrar, ServerHost, Tag, ToClient, ToServer, Transformation, VarInt,
};

use crate::kinetics::geometry::Dir;
use crate::processing::items::{self, HostTags};
use crate::processing::recipes::{self, Ingredient};
use crate::saved::{Saved, SavedData};

pub const ITEM: &str = "create:crafting_blueprint";
const TAG: &str = "create.blueprint";
/// The 11 slots of a section: 0-8 the grid, 9 the result shown, 10 the secondary item.
pub const SLOTS: usize = 11;

// --- Saved data. ---

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Section {
    pub interaction: u128,
    pub display: u128,
    pub display2: u128,
    /// Saved stacks (`ItemStack::to_nbt`), None for empty.
    pub slots: Vec<Option<Compound>>,
    /// The last attack timestamp the interaction recorded that was handled.
    pub last_attack: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Blueprint {
    pub dim: String,
    pub pos: [i32; 3],
    pub facing: Dir,
    pub orientation: Dir,
    pub size: i32,
    pub model: u128,
    /// `InferredIcon`: the result shown was found from the grid.
    pub inferred: bool,
    pub sections: Vec<Section>,
}

#[derive(Default)]
pub struct Blueprints {
    pub list: Vec<Blueprint>,
}

pub static BLUEPRINTS: Saved<Blueprints> = Saved::new();

fn put_uuid(c: &mut Compound, key: &str, u: u128) {
    c.insert(format!("{key}Most").as_str().into(), Tag::Long((u >> 64) as u64 as i64));
    c.insert(format!("{key}Least").as_str().into(), Tag::Long(u as u64 as i64));
}

fn get_uuid(c: &Compound, key: &str) -> u128 {
    match (c.get(&format!("{key}Most").as_str().into()), c.get(&format!("{key}Least").as_str().into())) {
        (Some(Tag::Long(hi)), Some(Tag::Long(lo))) => ((*hi as u64 as u128) << 64) | (*lo as u64 as u128),
        _ => 0,
    }
}

fn get_int(c: &Compound, key: &str) -> i32 {
    match c.get(&key.into()) {
        Some(Tag::Int(i)) => *i,
        Some(Tag::Byte(b)) => i32::from(*b),
        _ => 0,
    }
}

fn get_long(c: &Compound, key: &str) -> i64 {
    match c.get(&key.into()) {
        Some(Tag::Long(i)) => *i,
        _ => 0,
    }
}

fn get_str(c: &Compound, key: &str) -> String {
    match c.get(&key.into()) {
        Some(Tag::String(s)) => s.to_string_lossy(),
        _ => String::new(),
    }
}

impl Blueprint {
    fn save(&self) -> Compound {
        let mut c = Compound::new();
        c.insert("Dim".into(), Tag::String(self.dim.as_str().into()));
        c.insert("Pos".into(), Tag::IntArray(self.pos.to_vec().into()));
        c.insert("Facing".into(), Tag::String(self.facing.name().into()));
        c.insert("Orientation".into(), Tag::String(self.orientation.name().into()));
        c.insert("Size".into(), Tag::Int(self.size));
        put_uuid(&mut c, "Model", self.model);
        c.insert("InferredIcon".into(), Tag::Byte(i8::from(self.inferred)));
        let sections: Vec<Tag> = self
            .sections
            .iter()
            .map(|s| {
                let mut e = Compound::new();
                put_uuid(&mut e, "Interaction", s.interaction);
                put_uuid(&mut e, "Display", s.display);
                put_uuid(&mut e, "Display2", s.display2);
                e.insert("LastAttack".into(), Tag::Long(s.last_attack));
                let items: Vec<Tag> = s
                    .slots
                    .iter()
                    .enumerate()
                    .filter_map(|(i, st)| {
                        let mut it = st.clone()?;
                        it.insert("Slot".into(), Tag::Int(i as i32));
                        Some(Tag::Compound(it))
                    })
                    .collect();
                e.insert("Items".into(), Tag::List(items.into()));
                Tag::Compound(e)
            })
            .collect();
        c.insert("Sections".into(), Tag::List(sections.into()));
        c
    }

    fn load(c: &Compound) -> Option<Blueprint> {
        let pos = match c.get(&"Pos".into()) {
            Some(Tag::IntArray(a)) if a.len() == 3 => [a[0], a[1], a[2]],
            _ => return None,
        };
        let mut sections = Vec::new();
        if let Some(Tag::List(l)) = c.get(&"Sections".into()) {
            for t in l.iter() {
                let Tag::Compound(e) = t else { continue };
                let mut slots = vec![None; SLOTS];
                if let Some(Tag::List(items)) = e.get(&"Items".into()) {
                    for it in items.iter() {
                        let Tag::Compound(it) = it else { continue };
                        let i = get_int(it, "Slot") as usize;
                        if i < SLOTS {
                            let mut st = it.clone();
                            st.remove(&"Slot".into());
                            slots[i] = Some(st);
                        }
                    }
                }
                sections.push(Section {
                    interaction: get_uuid(e, "Interaction"),
                    display: get_uuid(e, "Display"),
                    display2: get_uuid(e, "Display2"),
                    slots,
                    last_attack: get_long(e, "LastAttack"),
                });
            }
        }
        Some(Blueprint {
            dim: get_str(c, "Dim"),
            pos,
            facing: Dir::parse(&get_str(c, "Facing"))?,
            orientation: Dir::parse(&get_str(c, "Orientation")).unwrap_or(Dir::Down),
            size: get_int(c, "Size").clamp(1, 3),
            model: get_uuid(c, "Model"),
            inferred: get_int(c, "InferredIcon") != 0,
            sections,
        })
    }
}

impl SavedData for Blueprints {
    const FILE: &'static str = "blueprints.dat";

    fn load(nbt: &Compound) -> Self {
        let mut list = Vec::new();
        if let Some(Tag::List(l)) = nbt.get(&"Blueprints".into()) {
            for t in l.iter() {
                if let Tag::Compound(c) = t
                    && let Some(b) = Blueprint::load(c)
                {
                    list.push(b);
                }
            }
        }
        Blueprints { list }
    }

    fn save(&self) -> Compound {
        let mut nbt = Compound::new();
        let list: Vec<Tag> = self.list.iter().map(|b| Tag::Compound(b.save())).collect();
        nbt.insert("Blueprints".into(), Tag::List(list.into()));
        nbt
    }
}

// --- Geometry (`BlueprintEntity.calculateBoundingBox`, `survives`). ---

fn clockwise(d: Dir) -> Dir {
    match d {
        Dir::North => Dir::East,
        Dir::East => Dir::South,
        Dir::South => Dir::West,
        Dir::West => Dir::North,
        other => other,
    }
}

fn counter_clockwise(d: Dir) -> Dir {
    clockwise(clockwise(clockwise(d)))
}

/// The paper's "right" and "up" in the world (`newDirection`, `upDirection` of `survives`).
fn frame(facing: Dir, orientation: Dir) -> (Dir, Dir) {
    if facing.axis() == crate::kinetics::geometry::Axis::Y {
        let up = if facing == Dir::Up { orientation } else { orientation.opposite() };
        (clockwise(orientation), up)
    } else {
        (counter_clockwise(facing), Dir::Up)
    }
}

fn add(a: [i32; 3], d: Dir, n: i32) -> [i32; 3] {
    let v = d.normal();
    [a[0] + v[0] * n, a[1] + v[1] * n, a[2] + v[2] * n]
}

/// The cell of section (`k`, `l`) from `origin` (Java's `(size - 1) / -2` start).
fn cell(origin: [i32; 3], size: i32, right: Dir, up: Dir, k: i32, l: i32) -> [i32; 3] {
    let start = (size - 1) / -2;
    add(add(origin, right, k + start), up, l + start)
}

/// Every section's cell in front of the wall, by section index (`k + l * size`).
pub fn cells(b: &Blueprint) -> Vec<[i32; 3]> {
    let (right, up) = frame(b.facing, b.orientation);
    let mut out = Vec::new();
    for l in 0..b.size {
        for k in 0..b.size {
            out.push(cell(b.pos, b.size, right, up, k, l));
        }
    }
    out
}

/// The point on the paper in front of a section's cell (1/32 off the wall).
fn paper_point(c: [i32; 3], facing: Dir) -> [f64; 3] {
    let n = facing.normal();
    [0, 1, 2].map(|i| f64::from(c[i]) + 0.5 - f64::from(n[i]) * 0.46875)
}

fn centre(b: &Blueprint) -> [f64; 3] {
    let pts: Vec<[f64; 3]> = cells(b).into_iter().map(|c| paper_point(c, b.facing)).collect();
    let n = pts.len() as f64;
    [0, 1, 2].map(|i| pts.iter().map(|p| p[i]).sum::<f64>() / n)
}

/// `updateFacingWithBoundingBox`'s yaw and pitch.
fn rotation(facing: Dir, orientation: Dir) -> (f32, f32) {
    let y_rot = |d: Dir| match d {
        Dir::South => 0.0,
        Dir::West => 90.0,
        Dir::North => 180.0,
        _ => 270.0,
    };
    if facing.axis() != crate::kinetics::geometry::Axis::Y {
        (y_rot(facing), 0.0)
    } else {
        let x = if facing == Dir::Up { -90.0 } else { 90.0 };
        let y = if orientation.axis() != crate::kinetics::geometry::Axis::Y { 180.0 + y_rot(orientation) } else { 0.0 };
        (y, x)
    }
}

// --- Quaternions for the displays. ---

fn q_axis(axis: [f32; 3], deg: f32) -> [f32; 4] {
    let (s, c) = (deg.to_radians() / 2.0).sin_cos();
    [axis[0] * s, axis[1] * s, axis[2] * s, c]
}

fn q_mul(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}

fn q_rotate(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    let p = [v[0], v[1], v[2], 0.0];
    let conj = [-q[0], -q[1], -q[2], q[3]];
    let r = q_mul(q_mul(q, p), conj);
    [r[0], r[1], r[2]]
}

/// The paper's turn: `rotateYDegrees(-yaw)` then `rotateXDegrees(pitch)`.
fn paper_rotation(b: &Blueprint) -> [f32; 4] {
    let (yaw, pitch) = rotation(b.facing, b.orientation);
    q_mul(q_axis([0.0, 1.0, 0.0], -yaw), q_axis([1.0, 0.0, 0.0], pitch))
}

// --- Entities. ---

fn model_stack(size: i32) -> Compound {
    let name = match size {
        3 => "large",
        2 => "medium",
        _ => "small",
    };
    let mut comps = Compound::new();
    comps.insert("minecraft:item_model".into(), Tag::String(format!("create:crafting_blueprint_{name}").as_str().into()));
    let mut item = Compound::new();
    item.insert("id".into(), Tag::String(ITEM.into()));
    item.insert("count".into(), Tag::Int(1));
    item.insert("components".into(), Tag::Compound(comps));
    item
}

fn uuid_of(host: &mut dyn ServerHost, e: EntityRef) -> u128 {
    mod_api::backend_mut_of(host).and_then(|b| b.entity_uuid(e)).unwrap_or(0)
}

fn entity(host: &dyn ServerHost, u: u128) -> Option<EntityRef> {
    if u == 0 {
        return None;
    }
    host.entity_by_uuid(mod_api::EntityUuid(u))
}

fn summon_display(host: &mut dyn ServerHost, dim: &str, at: [f64; 3], item: Compound, context: &str, t: Transformation) -> u128 {
    let mut nbt = Compound::new();
    nbt.insert("item".into(), Tag::Compound(item));
    nbt.insert("item_display".into(), Tag::String(context.into()));
    nbt.insert("Tags".into(), Tag::List(vec![Tag::String(TAG.into())].into()));
    let Some(id) = host.summon(dim, "minecraft:item_display", at, nbt) else { return 0 };
    let Some(e) = host.entity(id) else { return 0 };
    if let Some(d) = host.display(e) {
        let _ = d.set_transformation(host, t);
    }
    uuid_of(host, e)
}

/// `BlueprintRenderer`'s paper: the model, turned flat against the wall.
fn summon_model(host: &mut dyn ServerHost, b: &Blueprint) -> u128 {
    let q = q_mul(paper_rotation(b), q_axis([1.0, 0.0, 0.0], 90.0));
    let t = Transformation {
        translation: q_rotate(q, [0.0, 0.5 - 1.0 / 32.0, 0.0]),
        left_rotation: q,
        scale: [1.0; 3],
        right_rotation: [0.0, 0.0, 0.0, 1.0],
    };
    summon_display(host, &b.dim, centre(b), model_stack(b.size), "none", t)
}

/// `BlueprintRenderer`'s display items of section `i`: the result (half a block) and the
/// secondary item (smaller, lower right), squashed flat just in front of the paper.
fn display_transform(b: &Blueprint, secondary: bool) -> Transformation {
    let q = paper_rotation(b);
    let (offset, scale) = if secondary {
        ([0.5 * 0.325, -0.5 * 0.325, 0.03225 + 0.001], [0.3125, 0.3125, 0.000_61])
    } else {
        ([0.0, 0.0, 0.03225], [0.5, 0.5, 0.000_976_562_5])
    };
    Transformation {
        translation: q_rotate(q, offset),
        left_rotation: q,
        scale,
        right_rotation: [0.0, 0.0, 0.0, 1.0],
    }
}

fn summon_section(host: &mut dyn ServerHost, b: &Blueprint, c: [i32; 3]) -> Section {
    let p = paper_point(c, b.facing);
    // The interaction: a 1x1 box round the section (on the floor or ceiling 1/16 thin).
    let (at, w, h) = match b.facing {
        Dir::Up => ([p[0], f64::from(c[1]), p[2]], 1.0f32, 0.0625f32),
        Dir::Down => ([p[0], f64::from(c[1]) + 1.0 - 0.0625, p[2]], 1.0, 0.0625),
        _ => ([p[0], p[1] - 0.5, p[2]], 1.0, 1.0),
    };
    let mut nbt = Compound::new();
    nbt.insert("width".into(), Tag::Float(w.to_bits()));
    nbt.insert("height".into(), Tag::Float(h.to_bits()));
    nbt.insert("response".into(), Tag::Byte(1));
    nbt.insert("Tags".into(), Tag::List(vec![Tag::String(TAG.into())].into()));
    let interaction = host
        .summon(&b.dim, "minecraft:interaction", at, nbt)
        .and_then(|id| host.entity(id))
        .map_or(0, |e| uuid_of(host, e));
    let air = || {
        let mut i = Compound::new();
        i.insert("id".into(), Tag::String("minecraft:air".into()));
        i
    };
    let display = summon_display(host, &b.dim, p, air(), "gui", display_transform(b, false));
    let display2 = summon_display(host, &b.dim, p, air(), "gui", display_transform(b, true));
    Section { interaction, display, display2, slots: vec![None; SLOTS], last_attack: 0 }
}

/// Shows a section's slots 9 and 10 on its displays.
fn refresh_displays(host: &mut dyn ServerHost, s: &Section) {
    for (u, slot) in [(s.display, 9), (s.display2, 10)] {
        let Some(e) = entity(&*host, u) else { continue };
        let Some(d) = host.display(e) else { continue };
        let stack = s.slots[slot].as_ref().and_then(|c| ItemStack::from_nbt(&*host, c));
        let _ = d.set_item(host, stack);
    }
}

fn discard_all(host: &mut dyn ServerHost, b: &Blueprint) {
    let mut all = vec![b.model];
    for s in &b.sections {
        all.extend([s.interaction, s.display, s.display2]);
    }
    for u in all {
        if let Some(e) = entity(&*host, u) {
            let _ = e.discard(host);
        }
    }
}

// --- Placing (`BlueprintItem.useOn`, `BlueprintEntity(level, pos, facing, orientation)`). ---

fn collision_free(host: &dyn Host, level: LevelRef, c: [i32; 3]) -> bool {
    let Some(state) = level.block_state(host, c) else { return false };
    level
        .block_shape(host, state, c, mod_api::BlockShapeKind::Collision)
        .is_none_or(|boxes| boxes.is_empty())
}

/// `Block.canSupportCenter(..) || isSolid() || DiodeBlock.isDiode(..)`, read as: the block behind
/// has a collision shape, or is a repeater or comparator.
fn supports(host: &dyn Host, level: LevelRef, c: [i32; 3]) -> bool {
    let id = level.block(host, c).map(|b| b.id(host)).unwrap_or_default();
    if id == "minecraft:repeater" || id == "minecraft:comparator" {
        return true;
    }
    !collision_free(host, level, c)
}

/// `survives`: the cells are free, each has support behind it, and no other blueprint is there.
fn survives(host: &dyn ServerHost, level: LevelRef, b: &Blueprint, others: &[Blueprint]) -> bool {
    let front = cells(b);
    let back: Vec<[i32; 3]> = front.iter().map(|c| add(*c, b.facing, -1)).collect();
    if !front.iter().all(|c| collision_free(host, level, *c)) || !back.iter().all(|c| supports(host, level, *c)) {
        return false;
    }
    !others.iter().any(|o| o.dim == b.dim && o.facing == b.facing && cells(o).iter().any(|c| front.contains(c)))
}

/// `Player.getDirection` (`ctx.getHorizontalDirection`).
fn horizontal(yaw: f32) -> Dir {
    match ((yaw / 90.0 + 0.5).floor() as i32) & 3 {
        0 => Dir::South,
        1 => Dir::West,
        2 => Dir::North,
        _ => Dir::East,
    }
}

pub struct BlueprintItem;

#[mod_api::horizon_part]
impl mod_api::ItemPart for BlueprintItem {
    fn use_on(&self, host: HostSide<'_>, event: &mut mod_api::UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return Some(InteractionResult::Success) };
        let player = host.player(event.player)?;
        let facing = Dir::from_offset(event.face)?;
        let pos = [0, 1, 2].map(|i| event.pos[i] + event.face[i]);
        let level = player.level(&*host)?;
        let yaw = player.entity().rotation(&*host).map_or(0.0, |r| r[0]);
        let orientation = if facing.axis() == crate::kinetics::geometry::Axis::Y { horizontal(yaw) } else { Dir::Down };
        // Records whose entities are gone (killed) don't block the place.
        let others: Vec<Blueprint> =
            BLUEPRINTS.with(&*host, |b| b.list.clone()).into_iter().filter(|o| entity(&*host, o.model).is_some()).collect();
        let dim = level.dimension_id().to_owned();
        let mut b = Blueprint { dim, pos, facing, orientation, size: 1, model: 0, inferred: false, sections: Vec::new() };
        let size = (1..=3).rev().find(|n| {
            b.size = *n;
            survives(&*host, level, &b, &others)
        });
        let Some(size) = size else { return Some(InteractionResult::Consume) };
        b.size = size;
        b.model = summon_model(host, &b);
        for c in cells(&b) {
            let s = summon_section(host, &b, c);
            b.sections.push(s);
        }
        let _ = level.play_sound(host, "minecraft:entity.painting.place", centre(&b), mod_api::SoundSource::Neutral, 1.0, 1.0);
        BLUEPRINTS.with_mut(&*host, |all| all.list.push(b));
        if !player.is_creative(&*host).unwrap_or(false) {
            let _ = LivingRef::new(player.entity()).set_hand_item(host, event.hand, event.stack.clone().shrink(1));
        }
        Some(InteractionResult::Success)
    }
}

// --- Finding a section. ---

/// The blueprint and section index of interaction `u`.
fn section_of(host: &dyn ServerHost, u: u128) -> Option<(usize, usize)> {
    BLUEPRINTS.with(host, |all| {
        all.list
            .iter()
            .enumerate()
            .find_map(|(bi, b)| b.sections.iter().position(|s| s.interaction == u).map(|si| (bi, si)))
    })
}

/// `BlueprintEntity.interactAt` (server): craft, or open the recipe screen.
pub fn interact(host: &mut dyn ServerHost, event: &mod_api::EntityInteractEvent<'_>) -> Option<InteractionResult> {
    if event.kind != "minecraft:interaction" {
        return None;
    }
    let e = host.entity(u32::try_from(event.entity).ok()?)?;
    let u = uuid_of(host, e);
    let (bi, si) = section_of(&*host, u)?;
    let player = host.players().acting_player()?;
    if event.hand != Hand::Main {
        return Some(InteractionResult::Success);
    }
    let section = BLUEPRINTS.with(&*host, |all| all.list[bi].sections[si].clone());
    let wrench = event.stack.is_some_and(|s| s.item().id(&*host) == "create:wrench");
    if !wrench && section.slots[9].is_some() {
        craft(host, player, &section);
    } else {
        send_open(host, player, bi, si);
    }
    Some(InteractionResult::Success)
}

// --- Crafting. ---

/// A 3x3 grid of item ids, trimmed to what is filled: (width, height, cells by rows).
fn trimmed(grid: &[Option<String>; 9]) -> Option<(usize, usize, Vec<Option<String>>)> {
    let filled: Vec<(usize, usize)> = (0..9).filter(|i| grid[*i].is_some()).map(|i| (i % 3, i / 3)).collect();
    let x0 = filled.iter().map(|p| p.0).min()?;
    let x1 = filled.iter().map(|p| p.0).max()?;
    let y0 = filled.iter().map(|p| p.1).min()?;
    let y1 = filled.iter().map(|p| p.1).max()?;
    let mut cells = Vec::new();
    for y in y0..=y1 {
        for x in x0..=x1 {
            cells.push(grid[y * 3 + x].clone());
        }
    }
    Some((x1 - x0 + 1, y1 - y0 + 1, cells))
}

fn shaped(pat: &(usize, usize, Vec<Option<Ingredient>>), inp: &(usize, usize, Vec<Option<String>>), tags: &HostTags) -> bool {
    let (pw, ph, pc) = pat;
    let (w, h, cells) = inp;
    if pw != w || ph != h {
        return false;
    }
    let one = |mirror: bool| {
        (0..*h).all(|r| {
            (0..*w).all(|c| {
                let pcol = if mirror { w - 1 - c } else { c };
                match (&pc[r * pw + pcol], &cells[r * w + c]) {
                    (None, None) => true,
                    (Some(i), Some(item)) => i.test(item, tags),
                    _ => false,
                }
            })
        })
    };
    one(false) || one(true)
}

/// `RecipeManager.getRecipeFor(CRAFTING, grid)` then `assemble`: the result of the first
/// crafting recipe the grid matches.
pub fn crafting_result(host: &dyn Host, grid: &[Option<String>; 9]) -> Option<ItemStack> {
    let inp = trimmed(grid)?;
    let tags = HostTags(host);
    for r in host.recipes_of_type("minecraft:crafting").iter() {
        let kind = r.json.get("type").and_then(Value::as_str).unwrap_or("");
        let ok = match kind {
            "minecraft:crafting_shaped" => {
                crate::processing::crafter::pattern(&r.json).is_some_and(|p| shaped(&p, &inp, &tags))
            }
            "minecraft:crafting_shapeless" => {
                let Some(parsed) = recipes::parse(&r.id, &r.json) else { continue };
                let mut left: Vec<&String> = inp.2.iter().flatten().collect();
                parsed.ingredients.len() == left.len()
                    && parsed.ingredients.iter().all(|i| match left.iter().position(|item| i.test(item, &tags)) {
                        Some(k) => {
                            left.remove(k);
                            true
                        }
                        None => false,
                    })
            }
            _ => false,
        };
        if ok {
            let res = r.json.get("result")?;
            let id = res.get("id")?.as_str()?;
            let n = res.get("count").and_then(Value::as_u64).unwrap_or(1) as u32;
            return items::stack_of(host, id, n);
        }
    }
    None
}

/// `FilterItemStack.of(requested).test(stack)`.
fn wanted(host: &dyn Host, requested: &Compound, stack: &ItemStack) -> bool {
    crate::logistics::filter::test(host, requested, stack)
}

/// The crafting part of `interactAt`: take one of each requested item from the player's
/// inventory (in slot order), craft, give the result and leftovers; sneaking repeats until it
/// fails or 64 items were made. A failed pass takes nothing.
fn craft(host: &mut dyn ServerHost, player: PlayerRef, section: &Section) {
    let sneaking = player.entity().is_shift_key_down(&*host).unwrap_or(false);
    let mut crafted = 0u32;
    let mut first = true;
    loop {
        let before: Vec<(u32, ItemStack)> =
            player.inventory_slots(&*host).unwrap_or_default().into_iter().filter(|(s, _)| *s <= 40).collect();
        let mut inv: Vec<(u32, Option<ItemStack>)> = before.iter().map(|(s, st)| (*s, Some(st.clone()))).collect();
        let mut grid: [Option<String>; 9] = Default::default();
        let mut taken: Vec<ItemStack> = Vec::new();
        let mut ok = true;
        for i in 0..9 {
            let Some(req) = &section.slots[i] else { continue };
            let found = inv.iter_mut().find(|(_, st)| st.as_ref().is_some_and(|st| wanted(&*host, req, st)));
            let Some((_, st)) = found else {
                ok = false;
                break;
            };
            let stack = st.take().expect("found a stack");
            grid[i] = Some(items::item_id(&*host, &stack));
            let mut one = stack.clone();
            let _ = one.set_count(1);
            taken.push(one);
            *st = stack.shrink(1);
        }
        let result = if ok { crafting_result(&*host, &grid) } else { None };
        let Some(result) = result.filter(|r| r.count() + crafted <= 64) else { break };
        // Write the slots taken from, then give the result and what the grid leaves.
        for ((slot, now), (_, was)) in inv.iter().zip(&before) {
            if now.as_ref().map(ItemStack::count) != Some(was.count()) {
                let _ = player.set_inventory_slot(host, *slot, now.clone());
            }
        }
        crafted += result.count();
        if first {
            let at = player.entity().position(&*host).unwrap_or([0.0; 3]);
            if let Some(level) = player.level(&*host) {
                let r = (crafted as f32 * 0.37).fract();
                let _ = level.play_sound(host, "minecraft:entity.item.pickup", at, mod_api::SoundSource::Players, 0.2, 1.0 + r);
            }
        }
        let _ = player.give_stack(host, result);
        for one in taken {
            if let Some(rem) = host.item_crafting_remainder(&one) {
                let _ = player.give_stack(host, rem);
            }
        }
        first = false;
        if !sneaking {
            break;
        }
    }
}

// --- Breaking and clearing. ---

/// Each tick: left clicks the interactions recorded (`skipAttackInteraction`, `hurt`), and
/// every 100 ticks whether each blueprint still has its wall (`HangingEntity.tick`).
pub fn tick(host: &mut dyn ServerHost, level: LevelRef) {
    let dim = level.dimension_id().to_owned();
    let list = BLUEPRINTS.with(&*host, |b| b.list.clone());
    if list.is_empty() {
        return;
    }
    let check_support = level.game_time(&*host).unwrap_or(0) % 100 == 0;
    let mut remove: Vec<(usize, bool, Option<PlayerRef>)> = Vec::new();
    let mut forget: Vec<usize> = Vec::new();
    for (bi, b) in list.iter().enumerate().filter(|(_, b)| b.dim == dim) {
        if !level.is_loaded(&*host, b.pos) {
            continue;
        }
        for (si, s) in b.sections.iter().enumerate() {
            let Some(e) = entity(&*host, s.interaction) else { continue };
            let Some((who, when)) = attack_of(host, e) else { continue };
            if when == s.last_attack {
                continue;
            }
            BLUEPRINTS.with_mut(&*host, |all| {
                if let Some(x) = all.list.get_mut(bi) {
                    x.sections[si].last_attack = when;
                }
            });
            let player = host.player(who);
            if s.slots[9].is_some() {
                // A section with a recipe forgets it.
                set_section(host, bi, si, vec![None; SLOTS]);
            } else {
                let creative = player.is_some_and(|p| p.is_creative(&*host).unwrap_or(false));
                remove.push((bi, !creative, player));
                break;
            }
        }
        if check_support && entity(&*host, b.model).is_none() {
            // The entities were killed: forget the record after two checks in a row, so that
            // entities still loading with their chunk aren't taken for gone.
            let mut missing = MISSING.lock().unwrap();
            if missing.contains(&b.model) {
                missing.retain(|u| *u != b.model);
                forget.push(bi);
            } else {
                missing.push(b.model);
            }
            continue;
        }
        if check_support {
            let others: Vec<Blueprint> = list.iter().enumerate().filter(|(i, _)| *i != bi).map(|(_, o)| o.clone()).collect();
            if !survives(&*host, level, b, &others) && !remove.iter().any(|r| r.0 == bi) {
                remove.push((bi, true, None));
            }
        }
    }
    if !forget.is_empty() {
        BLUEPRINTS.with_mut(&*host, |all| {
            let mut i = 0;
            all.list.retain(|_| {
                i += 1;
                !forget.contains(&(i - 1))
            });
        });
        return;
    }
    remove.sort_by_key(|r| std::cmp::Reverse(r.0));
    for (bi, drop, _) in remove {
        let b = list[bi].clone();
        discard_all(host, &b);
        let at = centre(&b);
        // `dropItem`: the painting break sound, and the blueprint item outside creative.
        let _ = level.play_sound(host, "minecraft:entity.painting.break", at, mod_api::SoundSource::Neutral, 1.0, 1.0);
        if drop && let Some(st) = items::stack_of(&*host, ITEM, 1) {
            let _ = level.spawn_item(host, at[0], at[1], at[2], st, 10);
        }
        BLUEPRINTS.with_mut(&*host, |all| {
            if bi < all.list.len() {
                all.list.remove(bi);
            }
        });
    }
}

/// The interaction's last recorded attack: the player's UUID and the game time.
fn attack_of(host: &mut dyn ServerHost, e: EntityRef) -> Option<(u128, i64)> {
    let nbt = mod_api::backend_mut_of(host).and_then(|b| b.entity_nbt(e))?;
    let Some(Tag::Compound(a)) = nbt.get(&"attack".into()) else { return None };
    let who = match a.get(&"player".into()) {
        Some(Tag::IntArray(v)) if v.len() == 4 => {
            (u128::from(v[0] as u32) << 96) | (u128::from(v[1] as u32) << 64) | (u128::from(v[2] as u32) << 32) | u128::from(v[3] as u32)
        }
        _ => return None,
    };
    Some((who, get_long(a, "timestamp")))
}

/// Writes a section's slots and refreshes what it shows.
fn set_section(host: &mut dyn ServerHost, bi: usize, si: usize, slots: Vec<Option<Compound>>) {
    let s = BLUEPRINTS.with_mut(&*host, |all| {
        let s = &mut all.list.get_mut(bi)?.sections[si];
        s.slots = slots;
        Some(s.clone())
    });
    if let Some(s) = s {
        refresh_displays(host, &s);
    }
}

// --- The recipe screen's packets (`BlueprintMenu`, `GhostItemMenu`). ---

/// Server → client: open the screen for a section with its slots (each a saved stack, empty
/// for none).
#[derive(Debug, Clone, PayloadCodec)]
pub struct Open {
    pub blueprint: VarInt,
    pub section: VarInt,
    pub slots: Vec<Vec<u8>>,
    pub inferred: bool,
}

/// Client → server: 0 set slot `slot` to `item` (a saved stack), 1 clear slot `slot`, 2 clear all.
#[derive(Debug, Clone, PayloadCodec)]
pub struct Edit {
    pub blueprint: VarInt,
    pub section: VarInt,
    pub op: VarInt,
    pub slot: VarInt,
    pub item: Vec<u8>,
}

static OPEN: OnceLock<ToClient<Open>> = OnceLock::new();
static EDIT: OnceLock<ToServer<Edit>> = OnceLock::new();
/// Open payloads the client got, for its tick.
static INBOX: Mutex<Vec<Open>> = Mutex::new(Vec::new());
/// Blueprints whose model entity was missing at the last support check.
static MISSING: Mutex<Vec<u128>> = Mutex::new(Vec::new());

pub fn register(registrar: &mut dyn Registrar) {
    let item = registrar.item_key(ITEM);
    registrar.item_part(item, BlueprintItem);
    let mut payloads = registrar.payload_handlers();
    let mut view = payloads.registrar("1");
    let t = view.play_to_client_typed::<Open>(PayloadId("create:blueprint_open".into()), |m, _cx| {
        INBOX.lock().unwrap().push(m.clone());
        Ok(())
    });
    let _ = OPEN.set(t);
    let t = view.play_to_server_typed::<Edit>(PayloadId("create:blueprint_edit".into()), |m, cx| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
        edit(host, player, &m);
        Ok(())
    });
    let _ = EDIT.set(t);
}

pub fn take_inbox() -> Vec<Open> {
    std::mem::take(&mut *INBOX.lock().unwrap())
}

fn encode(c: Option<&Compound>) -> Vec<u8> {
    c.map(crate::nbt_file::write).unwrap_or_default()
}

pub fn decode(b: &[u8]) -> Option<Compound> {
    if b.is_empty() {
        return None;
    }
    crate::nbt_file::read(b).ok()
}

fn send_open(host: &mut dyn ServerHost, player: PlayerRef, bi: usize, si: usize) {
    let Some(t) = OPEN.get() else { return };
    let (slots, inferred) = BLUEPRINTS.with(&*host, |all| {
        let b = &all.list[bi];
        (b.sections[si].slots.iter().map(|s| encode(s.as_ref())).collect(), b.inferred)
    });
    let _ = t.send(host, player, &Open { blueprint: VarInt(bi as i32), section: VarInt(si as i32), slots, inferred });
}

pub fn send_edit(host: &mut dyn mod_api::ClientHost, blueprint: i32, section: i32, op: i32, slot: i32, item: Option<&Compound>) {
    let Some(t) = EDIT.get() else { return };
    let _ = t.send(host, &Edit { blueprint: VarInt(blueprint), section: VarInt(section), op: VarInt(op), slot: VarInt(slot), item: encode(item) });
}

/// A ghost copy: one of the item, as the menu keeps it.
fn ghost(c: &Compound) -> Compound {
    let mut g = c.clone();
    g.insert("count".into(), Tag::Int(1));
    g
}

/// An edit from the screen; a change to the grid looks the recipe up again
/// (`onCraftMatrixChanged`), a result set by hand stops being inferred. The screen gets the
/// section back.
fn edit(host: &mut dyn ServerHost, player: PlayerRef, m: &Edit) {
    let (bi, si) = (m.blueprint.0 as usize, m.section.0 as usize);
    let Some(mut slots) = BLUEPRINTS.with(&*host, |all| all.list.get(bi).and_then(|b| b.sections.get(si)).map(|s| s.slots.clone()))
    else {
        return;
    };
    let slot = m.slot.0 as usize;
    let mut inferred = BLUEPRINTS.with(&*host, |all| all.list[bi].inferred);
    match m.op.0 {
        0 if slot < 9 => slots[slot] = decode(&m.item).map(|c| ghost(&c)),
        0 if slot < SLOTS => slots[slot] = decode(&m.item),
        1 if slot < SLOTS => slots[slot] = None,
        2 => slots = vec![None; SLOTS],
        _ => return,
    }
    if slot == 9 && m.op.0 != 2 {
        inferred = false;
    }
    if slot < 9 || m.op.0 == 2 {
        let grid: [Option<String>; 9] = std::array::from_fn(|i| {
            slots[i].as_ref().and_then(|c| ItemStack::from_nbt(&*host, c)).map(|s| items::item_id(&*host, &s))
        });
        match crafting_result(&*host, &grid) {
            Some(r) => {
                slots[9] = r.to_nbt(&*host);
                inferred = true;
            }
            None if inferred => {
                slots[9] = None;
                inferred = false;
            }
            None => {}
        }
    }
    BLUEPRINTS.with_mut(&*host, |all| all.list[bi].inferred = inferred);
    set_section(host, bi, si, slots);
    send_open(host, player, bi, si);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wall_blueprint_spreads_right_and_up() {
        // Facing south (on a wall's south face): right is east, up is up; a 2x2 grows from its
        // cell to the east and up, a 3x3 is centred on it.
        let mut b = Blueprint {
            dim: "minecraft:overworld".into(),
            pos: [0, 64, 0],
            facing: Dir::South,
            orientation: Dir::Down,
            size: 2,
            model: 0,
            inferred: false,
            sections: Vec::new(),
        };
        assert_eq!(cells(&b), vec![[0, 64, 0], [1, 64, 0], [0, 65, 0], [1, 65, 0]]);
        b.size = 3;
        assert_eq!(cells(&b)[0], [-1, 63, 0]);
        assert_eq!(cells(&b)[8], [1, 65, 0]);
    }

    #[test]
    fn a_blueprint_reads_back() {
        let mut item = Compound::new();
        item.insert("id".into(), Tag::String("minecraft:stick".into()));
        item.insert("count".into(), Tag::Int(4));
        let mut slots = vec![None; SLOTS];
        slots[9] = Some(item);
        let b = Blueprint {
            dim: "minecraft:overworld".into(),
            pos: [3, 70, -2],
            facing: Dir::Up,
            orientation: Dir::West,
            size: 1,
            model: 7,
            inferred: true,
            sections: vec![Section { interaction: 1, display: 2, display2: 3, slots, last_attack: 99 }],
        };
        let file = Blueprints { list: vec![b.clone()] };
        assert_eq!(Blueprints::load(&file.save()).list, vec![b]);
    }
}
