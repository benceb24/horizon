//! Blocks that work while a contraption carries them (`MovementBehaviour`, ticked by
//! `AbstractContraptionEntity.tickActors`): drills and saws break what they reach, harvesters
//! cut ripe crops and replant them, ploughs break plants and till the ground under them. What
//! they gather goes into the inventories the contraption carries (`MountedStorageManager`,
//! `moveItemsToStorage`), the rest drops where the actor is.
//!
//! The controller (bearing, piston, pulley) runs `tick` at the start of its own tick, on the
//! pose its structure was given the tick before: Create's contraption entity ticks its actors
//! before block entities tick, on the position its controller set. An actor that is breaking a
//! block stalls the contraption (`context.stall`): its controller holds still until it is done.
//!
//! Each actor keeps Create's `MovementContext`: its `data` (`BreakingPos`, `Progress`,
//! `TicksUntilNextProgress`, `WaitingTicks`, `LastPos`, `StationaryTimer`), where it was last
//! tick (`position`), its `motion` and `relativeMotion`, `firstMovement` and `stall`, in the
//! controller's block entity (`HorizonActors`).

use mod_api::{
    Compound, HostBlockStates, ItemResource, ItemStack, LevelRef, MovingStructureId, MovingStructureInfo,
    ServerHost, Tag, quaternion_inverse, quaternion_rotate,
};

use crate::kinetics::geometry::Dir;
use crate::kinetics::world::{bool_tag, get_bool, get_i32};
use crate::processing::drill::breakable;

pub const ACTORS: &str = "HorizonActors";
pub const STORAGE: &str = "HorizonStorage";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Drill,
    Saw,
    Harvester,
    Plough,
    /// A portable storage interface (`PortableStorageInterfaceMovement`).
    Psi,
    /// `DeployerMovementBehaviour`.
    Deployer,
    /// A feature's actor (`features::Actor`): its place in `features::actors()`.
    Feature(u16),
}

impl Kind {
    pub fn of(id: &str) -> Option<Kind> {
        Some(match id {
            "create:mechanical_drill" => Kind::Drill,
            "create:mechanical_saw" => Kind::Saw,
            "create:mechanical_harvester" => Kind::Harvester,
            "create:mechanical_plough" => Kind::Plough,
            "create:portable_storage_interface" => Kind::Psi,
            "create:deployer" => Kind::Deployer,
            _ => {
                let i = crate::features::actors().iter().position(|a| a.block == id)?;
                Kind::Feature(i as u16)
            }
        })
    }

    fn name(self) -> &'static str {
        match self {
            Kind::Drill => "drill",
            Kind::Saw => "saw",
            Kind::Harvester => "harvester",
            Kind::Plough => "plough",
            Kind::Psi => "psi",
            Kind::Deployer => "deployer",
            Kind::Feature(i) => crate::features::actors().get(usize::from(i)).map_or("", |a| a.name),
        }
    }

    fn parse(s: &str) -> Option<Kind> {
        [Kind::Drill, Kind::Saw, Kind::Harvester, Kind::Plough, Kind::Psi, Kind::Deployer]
            .into_iter()
            .find(|k| k.name() == s)
            .or_else(|| {
                let i = crate::features::actors().iter().position(|a| a.name == s)?;
                Some(Kind::Feature(i as u16))
            })
    }

    /// `getActiveAreaOffset`: how far along its facing from its centre it works.
    fn reach(self) -> f64 {
        match self {
            Kind::Drill | Kind::Saw => 0.65,
            Kind::Harvester | Kind::Plough => 0.45,
            Kind::Psi => 1.85,
            Kind::Deployer => 2.0,
            Kind::Feature(i) => crate::features::actors().get(usize::from(i)).map_or(0.0, |a| a.reach),
        }
    }

    /// The block it is (what `canBeDisabledVia` gives: its item).
    pub fn block(self) -> &'static str {
        match self {
            Kind::Drill => "create:mechanical_drill",
            Kind::Saw => "create:mechanical_saw",
            Kind::Harvester => "create:mechanical_harvester",
            Kind::Plough => "create:mechanical_plough",
            Kind::Psi => "create:portable_storage_interface",
            Kind::Deployer => "create:deployer",
            Kind::Feature(i) => crate::features::actors().get(usize::from(i)).map_or("", |a| a.block),
        }
    }

    /// A `BlockBreakingMovementBehaviour`.
    fn breaks(self) -> bool {
        !matches!(self, Kind::Harvester | Kind::Psi | Kind::Deployer | Kind::Feature(_))
    }
}

/// The actor code a controller keeps per carried block (0: none), for its collision check.
pub fn code_at(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> i32 {
    match Kind::of(&id_at(host, level, pos)) {
        None => 0,
        Some(Kind::Drill) => 1,
        Some(Kind::Saw) => 2,
        Some(Kind::Harvester) => 3,
        Some(Kind::Plough) => 4,
        Some(Kind::Psi) | Some(Kind::Deployer) | Some(Kind::Feature(_)) => 0,
    }
}

/// `ContraptionCollider.isCollidingWithWorld` for a carried block with actor `code` reaching
/// `at`: an actor passes into what it can break (or harvest) and into what has no collision
/// box; None for a block that is no actor (the plain rule applies).
pub fn blocks_move(host: &dyn mod_api::Host, level: LevelRef, code: i32, at: [i32; 3]) -> Option<bool> {
    let kind = match code {
        1 => Kind::Drill,
        2 => Kind::Saw,
        3 => Kind::Harvester,
        4 => Kind::Plough,
        _ => return None,
    };
    if id_at(host, level, at) == "minecraft:cocoa" {
        return Some(false);
    }
    let empty = no_collision(host, level, at);
    Some(match kind {
        Kind::Harvester => !harvestable(host, level, at).0 && !empty,
        _ => !can_break(host, level, kind, at) && !empty,
    })
}

/// How many slots a carried inventory of block `id` has, if Create mounts it.
fn storage_slots(id: &str) -> Option<usize> {
    super::storage::slots_of(id)
}

struct Actor {
    local: [i32; 3],
    kind: Kind,
    facing: Dir,
    data: Compound,
    position: Option<[f64; 3]>,
    motion: [f64; 3],
    relative: [f64; 3],
    first: bool,
    stall: bool,
}

fn vec_tag(v: [f64; 3]) -> Tag {
    Tag::List(v.iter().map(|x| Tag::Double(x.to_bits())).collect::<Vec<_>>().into())
}

fn vec_of(c: &Compound, key: &str) -> Option<[f64; 3]> {
    match c.get(&key.into()) {
        Some(Tag::List(l)) if l.len() == 3 => {
            let mut out = [0.0; 3];
            for (i, t) in l.iter().enumerate() {
                out[i] = match t {
                    Tag::Double(d) => f64::from_bits(*d),
                    _ => return None,
                };
            }
            Some(out)
        }
        _ => None,
    }
}

fn pos_of(c: &Compound, key: &str) -> Option<[i32; 3]> {
    match c.get(&key.into()) {
        Some(Tag::IntArray(v)) if v.len() == 3 => Some([v[0], v[1], v[2]]),
        _ => None,
    }
}

fn pos_tag(p: [i32; 3]) -> Tag {
    Tag::IntArray(p.to_vec().into())
}

impl Actor {
    fn read(c: &Compound) -> Option<Actor> {
        let kind = match c.get(&"Kind".into()) {
            Some(Tag::String(s)) => Kind::parse(&s.to_string_lossy())?,
            _ => return None,
        };
        let facing = match c.get(&"Facing".into()) {
            Some(Tag::String(s)) => Dir::parse(&s.to_string_lossy())?,
            _ => return None,
        };
        Some(Actor {
            local: pos_of(c, "Pos")?,
            kind,
            facing,
            data: match c.get(&"Data".into()) {
                Some(Tag::Compound(d)) => d.clone(),
                _ => Compound::new(),
            },
            position: vec_of(c, "Position"),
            motion: vec_of(c, "Motion").unwrap_or_default(),
            relative: vec_of(c, "Relative").unwrap_or_default(),
            first: get_bool(c, "First"),
            stall: get_bool(c, "Stall"),
        })
    }

    fn write(&self) -> Tag {
        let mut c = Compound::new();
        c.insert("Pos".into(), pos_tag(self.local));
        c.insert("Kind".into(), Tag::String(self.kind.name().into()));
        c.insert("Facing".into(), Tag::String(self.facing.name().into()));
        c.insert("Data".into(), Tag::Compound(self.data.clone()));
        if let Some(p) = self.position {
            c.insert("Position".into(), vec_tag(p));
        }
        c.insert("Motion".into(), vec_tag(self.motion));
        c.insert("Relative".into(), vec_tag(self.relative));
        c.insert("First".into(), bool_tag(self.first));
        c.insert("Stall".into(), bool_tag(self.stall));
        Tag::Compound(c)
    }
}

const HARVESTER_ENTITIES: &str = "HorizonHarvesterEntities";

/// Harvesters from a world saved before they had block entities ride without one, and only a
/// carried block entity draws its blade: give them an empty one (`HarvesterBlockEntity` saves
/// nothing).
fn harvester_entities(host: &mut dyn ServerHost, id: MovingStructureId, blocks: &[mod_api::CarriedBlock]) {
    for b in blocks {
        if b.nbt.is_some()
            || host
                .block_state_string(b.state)
                .is_none_or(|name| !name.starts_with("create:mechanical_harvester"))
        {
            continue;
        }
        let mut nbt = Compound::new();
        nbt.insert("id".into(), Tag::String("create:harvester".into()));
        let _ = host.set_structure_block_entity(id, b.pos, Some(nbt));
    }
}

/// After assembly: the actors and inventories structure `id` carries, kept in the controller's
/// data (`Contraption.addBlock`: `actors`, `storage`).
pub fn start(host: &mut dyn ServerHost, id: MovingStructureId, nbt: &mut Compound) {
    let Some(blocks) = host.structure_blocks(id) else {
        return;
    };
    harvester_entities(host, id, &blocks);
    nbt.insert(HARVESTER_ENTITIES.into(), bool_tag(true));
    let states = host.block_states();
    let mut actors: Vec<Tag> = Vec::new();
    let mut storage = Vec::new();
    for b in &blocks {
        let Some(name) = host.block_state_string(b.state) else {
            continue;
        };
        let block = name.split('[').next().unwrap_or("");
        if let Some(kind) = Kind::of(block) {
            let facing = b
                .state
                .property(&states, "facing")
                .ok()
                .flatten()
                .and_then(Dir::parse)
                // A feature's actor may have no facing (a seat): it reads as up.
                .or(matches!(kind, Kind::Feature(_)).then_some(Dir::Up));
            if let Some(facing) = facing {
                actors.push(
                    Actor {
                        local: b.pos,
                        kind,
                        facing,
                        data: Compound::new(),
                        position: None,
                        motion: [0.0; 3],
                        relative: [0.0; 3],
                        first: true,
                        stall: false,
                    }
                    .write(),
                );
            }
        }
        if storage_slots(block).is_some() {
            storage.push(pos_tag(b.pos));
        }
    }
    let shown: Vec<Tag> = actors
        .iter()
        .filter_map(|t| match t {
            Tag::Compound(c) => {
                let mut d = Compound::new();
                for k in ["Pos", "Kind", "Facing"] {
                    d.insert(k.into(), c.get(&k.into())?.clone());
                }
                Some(Tag::Compound(d))
            }
            _ => None,
        })
        .collect();
    nbt.insert(ACTORS.into(), Tag::List(actors.into()));
    nbt.insert(STORAGE.into(), Tag::List(storage.clone().into()));
    if !shown.is_empty() || !storage.is_empty() {
        let mut data = host.structure_info(id).map(|i| i.data).unwrap_or_default();
        if !shown.is_empty() {
            data.insert("Actors".into(), Tag::List(shown.into()));
        }
        // Where its inventories are, for interfaces and players reaching the structure.
        if !storage.is_empty() {
            data.insert("Storage".into(), Tag::List(storage.into()));
        }
        let _ = host.set_structure_data(id, data);
    }
    crate::contraptions::seats::controls::start(host, id);
}

/// What clients draw of the actors (`Actors`: local `Pos`, `Kind`, `Facing`; `Stalled`;
/// `Anim`: `getAnimationSpeed`).
pub struct Shown {
    pub actors: Vec<([i32; 3], Kind, Dir)>,
    pub stalled: bool,
    pub anim: f32,
}

pub fn shown(data: &Compound) -> Shown {
    let actors = match data.get(&"Actors".into()) {
        Some(Tag::List(l)) => l
            .iter()
            .filter_map(|t| match t {
                Tag::Compound(c) => Some((
                    pos_of(c, "Pos")?,
                    match c.get(&"Kind".into()) {
                        Some(Tag::String(s)) => Kind::parse(&s.to_string_lossy())?,
                        _ => return None,
                    },
                    match c.get(&"Facing".into()) {
                        Some(Tag::String(s)) => Dir::parse(&s.to_string_lossy())?,
                        _ => return None,
                    },
                )),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    Shown {
        actors,
        stalled: get_bool(data, "Stalled"),
        anim: crate::kinetics::world::get_f32(data, "Anim"),
    }
}

fn read_all(nbt: &Compound) -> Vec<Actor> {
    match nbt.get(&ACTORS.into()) {
        Some(Tag::List(l)) => l
            .iter()
            .filter_map(|t| match t {
                Tag::Compound(c) => Actor::read(c),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn breaker_id(sid: MovingStructureId, index: usize) -> i32 {
    -(0x2000_0000 + (((sid.raw() as i32) & 0x3fff) << 12) + index as i32)
}

/// How the controller moves the structure, for the actors on a bearing's axis.
#[derive(Clone, Copy)]
pub struct Drive {
    /// A bearing's facing and the degrees it turned since the actors last ticked.
    pub bearing: Option<(Dir, f32)>,
    /// A cart contraption (`MountedContraption`): its breakers never work slower than speed 1
    /// (`getBlockBreakingSpeed`'s lower limit).
    pub mounted: bool,
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn length(v: [f64; 3]) -> f64 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

fn floor(v: [f64; 3]) -> [i32; 3] {
    v.map(|x| x.floor() as i32)
}

/// `VecHelper.isVecPointingTowards`.
fn pointing_towards(v: [f64; 3], d: Dir) -> bool {
    let l = length(v);
    if l == 0.0 {
        return false;
    }
    let n = d.normal();
    (n[0] as f64 * v[0] + n[1] as f64 * v[1] + n[2] as f64 * v[2]) / l > 0.125
}

/// `MovementContext.getAnimationSpeed` on the server.
fn animation_speed(motion: [f64; 3]) -> f32 {
    let length = -length(motion);
    if length.abs() < 1.0 / 512.0 {
        return 0.0;
    }
    ((length * 1000.0 + 100.0 * length.signum()) as i32 / 100 * 100) as f32
}

struct Ctx<'a> {
    level: LevelRef,
    sid: MovingStructureId,
    info: &'a MovingStructureInfo,
    storage: Vec<[i32; 3]>,
    /// `getBlockBreakingSpeed`'s lower limit.
    min_break_speed: f32,
}

/// Set while [`tick_carriage`] runs: the actors are on a train carriage (`CarriageContraption`).
static ON_CARRIAGE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn on_carriage() -> bool {
    ON_CARRIAGE.load(std::sync::atomic::Ordering::Relaxed)
}

/// [`tick`] for a train carriage: breakers never work slower than speed 2
/// (`getBlockBreakingSpeed`), and an interface connects only below 0.25 blocks a tick and never
/// stalls the train (`PortableStorageInterfaceMovement`: the schedule holds it at the station).
pub fn tick_carriage(host: &mut dyn ServerHost, level: LevelRef, nbt: &mut Compound) -> bool {
    ON_CARRIAGE.store(true, std::sync::atomic::Ordering::Relaxed);
    let stalled = tick(host, level, nbt, Drive { bearing: None, mounted: false });
    ON_CARRIAGE.store(false, std::sync::atomic::Ordering::Relaxed);
    stalled
}

/// Runs every actor once (`tickActors`); true when one stalls the contraption.
pub fn tick(host: &mut dyn ServerHost, level: LevelRef, nbt: &mut Compound, drive: Drive) -> bool {
    let Some(sid) = super::structure_id(nbt) else {
        return false;
    };
    let mut actors = read_all(nbt);
    if actors.is_empty() {
        return false;
    }
    let Some(info) = host.structure_info(sid) else {
        return false;
    };
    // A structure assembled by an older build.
    if !get_bool(nbt, HARVESTER_ENTITIES) {
        if let Some(blocks) = host.structure_blocks(sid) {
            harvester_entities(host, sid, &blocks);
        }
        nbt.insert(HARVESTER_ENTITIES.into(), bool_tag(true));
    }
    let storage = match nbt.get(&STORAGE.into()) {
        Some(Tag::List(l)) => l
            .iter()
            .filter_map(|t| match t {
                Tag::IntArray(v) if v.len() == 3 => Some([v[0], v[1], v[2]]),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    let ctx = Ctx {
        level,
        sid,
        info: &info,
        storage,
        min_break_speed: if on_carriage() {
            2.0
        } else if drive.mounted {
            1.0
        } else {
            1.0 / 128.0
        },
    };
    let inverse = quaternion_inverse(info.pose.rotation);
    let mut stalled = false;
    // Kinds switched off by contraption controls (`MovementContext.disabled`).
    let off = crate::contraptions::seats::controls::disabled(&info.data);
    for (index, a) in actors.iter_mut().enumerate() {
        if !off.is_empty() && crate::contraptions::seats::controls::actor_disabled(&off, a.kind.block()) {
            // `onDisabledByControls` → `cancelStall`; a breaker lets go of its block.
            if a.stall || a.data.contains_key(&"BreakingPos".into()) {
                if let Some(p) = pos_of(&a.data, "BreakingPos") {
                    let _ = level.set_break_progress(host, breaker_id(sid, index), p, -1);
                }
                a.data.remove(&"BreakingPos".into());
                a.data.remove(&"Progress".into());
                a.stall = false;
            }
            a.motion = [0.0; 3];
            // Its position still follows, so it doesn't visit everything at once when back on.
            let n = a.facing.normal();
            let r = a.kind.reach();
            let local = [
                a.local[0] as f64 + 0.5 + n[0] as f64 * r,
                a.local[1] as f64 + 0.5 + n[1] as f64 * r,
                a.local[2] as f64 + 0.5 + n[2] as f64 * r,
            ];
            a.position = Some(info.to_world(local));
            continue;
        }
        let n = a.facing.normal();
        let r = a.kind.reach();
        let local = [
            a.local[0] as f64 + 0.5 + n[0] as f64 * r,
            a.local[1] as f64 + 0.5 + n[1] as f64 * r,
            a.local[2] as f64 + 0.5 + n[2] as f64 * r,
        ];
        let world = info.to_world(local);
        let grid = floor(world);
        // `shouldActorTrigger`, only while not stalled.
        let mut visit = false;
        if !a.stall
            && let Some(prev) = a.position
        {
            a.motion = sub(world, prev);
            a.relative = quaternion_rotate(inverse, a.motion);
            visit = floor(prev) != grid || length(a.relative) > 0.0 && a.first;
            // `ControlledContraptionEntity.shouldActorTrigger`: on a bearing's axis, facing
            // along it, an actor works every 20 ticks.
            if !visit
                && let Some((facing, delta)) = drive.bearing
                && a.facing.axis() == facing.axis()
                && on_axis(a.local, facing)
            {
                let f = facing.normal();
                let s = delta as f64 / 360.0;
                a.motion = [f[0] as f64 * s, f[1] as f64 * s, f[2] as f64 * s];
                a.relative = a.motion;
                let timer = get_i32(&a.data, "StationaryTimer");
                if timer > 0 {
                    a.data
                        .insert("StationaryTimer".into(), Tag::Int(timer - 1));
                } else {
                    a.data.insert("StationaryTimer".into(), Tag::Int(20));
                    visit = true;
                }
            }
        }
        a.position = Some(world);
        if let Kind::Feature(i) = a.kind {
            // A feature's movement behaviour ticks by its own rules.
            let Some(def) = crate::features::actors().get(usize::from(i)) else {
                continue;
            };
            let mut t = crate::features::ActorTick {
                level,
                structure: sid,
                info: &info,
                local: a.local,
                facing: a.facing,
                data: &mut a.data,
                world,
                grid,
                motion: a.motion,
                relative: a.relative,
                visit: visit && !a.stall,
                first: a.first,
                stall: a.stall,
            };
            (def.tick)(host, &mut t);
            let (first, stall) = (t.first, t.stall);
            a.first = first;
            a.stall = stall;
            stalled |= a.stall;
            continue;
        }
        if a.kind == Kind::Deployer {
            if visit && !a.stall {
                deployer_visit(host, &ctx, a, index, grid);
                a.first = false;
            } else if a.stall {
                deployer_tick(host, &ctx, a, index);
            }
            stalled |= a.stall;
            continue;
        }
        if a.kind == Kind::Psi {
            if on_carriage() && length(a.motion) > 0.25 {
                continue;
            }
            if visit && !a.stall {
                let mut data = std::mem::take(&mut a.data);
                super::psi::visit(
                    host,
                    level,
                    sid,
                    a.facing,
                    info.pose.rotation,
                    world,
                    grid,
                    &mut data,
                );
                a.data = data;
                a.first = false;
            }
            let mut data = std::mem::take(&mut a.data);
            let stall = super::psi::tick_actor(
                host,
                level,
                sid,
                a.facing,
                info.pose.rotation,
                world,
                a.motion,
                &mut data,
                a.stall,
            );
            a.stall = stall && !on_carriage();
            a.data = data;
            stalled |= a.stall;
            continue;
        }
        // `isActive`: not while it moves backwards.
        if pointing_towards(a.relative, a.facing.opposite()) {
            continue;
        }
        if visit && !a.stall {
            visit_new_position(host, &ctx, a, index, grid);
            a.first = false;
        }
        if a.kind.breaks() {
            tick_breaker(host, &ctx, a, index);
        }
        stalled |= a.stall;
    }
    nbt.insert(
        ACTORS.into(),
        Tag::List(actors.iter().map(Actor::write).collect::<Vec<_>>().into()),
    );
    // Clients spin the actors' parts by the contraption's speed, fast while stalled.
    let anim = actors
        .iter()
        .map(|a| animation_speed(a.motion).abs())
        .fold(0.0, f32::max);
    let (was_stalled, was_anim) = (get_bool(nbt, "HorizonShownStall"), crate::kinetics::world::get_f32(nbt, "HorizonShownAnim"));
    if was_stalled != stalled || was_anim != anim {
        nbt.insert("HorizonShownStall".into(), bool_tag(stalled));
        nbt.insert("HorizonShownAnim".into(), crate::kinetics::world::f32_tag(anim));
        // Build on the data as it is now: the actors may have changed it this tick (a carried
        // controls click writes `DisabledActors`), and the copy from the tick's start would undo that.
        let mut data = host.structure_info(sid).map_or_else(|| info.data.clone(), |i| i.data);
        data.insert("Stalled".into(), bool_tag(stalled));
        data.insert("Anim".into(), crate::kinetics::world::f32_tag(anim));
        let _ = host.set_structure_data(sid, data);
    }
    stalled
}

/// `VecHelper.onSameAxis(pos, BlockPos.ZERO, axis)`: the anchor of a bearing's structure is the
/// block in front of it.
fn on_axis(p: [i32; 3], facing: Dir) -> bool {
    let n = facing.normal();
    (0..3).all(|i| n[i] != 0 || p[i] == 0)
}

/// The deployer's own data the first time it works: its mode, filter and held item from the
/// carried block (`MovementContext.blockEntityData`).
fn deployer_data(host: &mut dyn ServerHost, ctx: &Ctx<'_>, a: &mut Actor) {
    if a.data.contains_key(&"Loaded".into()) {
        return;
    }
    a.data.insert("Loaded".into(), bool_tag(true));
    let Some(b) = host
        .structure_blocks(ctx.sid)
        .and_then(|bs| bs.into_iter().find(|b| b.pos == a.local))
    else {
        return;
    };
    if let Some(nbt) = b.nbt {
        for k in [
            crate::logistics::deployer::MODE,
            crate::logistics::deployer::HELD,
            crate::logistics::filter::FILTER,
        ] {
            if let Some(v) = nbt.get(&k.into()) {
                a.data.insert(k.into(), v.clone());
            }
        }
    }
}

fn deployer_key(sid: MovingStructureId, local: [i32; 3]) -> [i32; 3] {
    // The fake player is the deployer's: one per carried deployer of this structure.
    [local[0] + 0x4000 * (sid.raw() as i32 & 0x3ff), local[1] - 0x2000, local[2]]
}

/// `DeployerMovementBehaviour.activate` on `pos` from where the moving deployer is now.
fn deployer_act(host: &mut dyn ServerHost, ctx: &Ctx<'_>, a: &mut Actor, pos: [i32; 3]) {
    use crate::logistics::deployer;
    let Some(f) = super::psi::current_facing(a.facing, ctx.info.pose.rotation) else {
        return;
    };
    let Some(at) = a.position else { return };
    let n = f.normal();
    // `context.position - facing * 2`: the deployer's own centre.
    let center = [
        at[0] - n[0] as f64 * 2.0,
        at[1] - n[1] as f64 * 2.0,
        at[2] - n[2] as f64 * 2.0,
    ];
    let mut out = deployer::Out {
        changed: false,
        sync: Vec::new(),
    };
    // The fake player is keyed by where the deployer is now (a key outside the build height is
    // refused).
    let key = center.map(|v| v.floor() as i32);
    let _ = deployer_key;
    let mut data = std::mem::take(&mut a.data);
    deployer::act(host, ctx.level, center, f, pos, key, &mut data, &mut out);
    // `tryDisposeOfExcess`: what the fake player got goes into the contraption's inventories.
    let extra = deployer::overflow(&*host, &data);
    deployer::set_overflow(&*host, &mut data, &[]);
    a.data = data;
    for stack in extra {
        collect_or_drop(host, ctx, a, stack);
    }
    a.stall = a.data.contains_key(&"BreakingPos".into());
}

fn deployer_visit(host: &mut dyn ServerHost, ctx: &Ctx<'_>, a: &mut Actor, _index: usize, pos: [i32; 3]) {
    use crate::logistics::deployer;
    deployer_data(host, ctx, a);
    // `tryGrabbingItem`: an empty hand takes one item its filter lets through.
    if deployer::held(&*host, &a.data).is_none() {
        let filter = crate::logistics::filter::of_nbt(&a.data);
        let items = super::storage::ContraptionItems {
            sid: ctx.sid,
            locals: ctx.storage.clone(),
            cart: super::storage::cart_of(&*host, ctx.info),
        };
        let size = mod_api::ResourceHandler::size(&items, host);
        for i in 0..size {
            let Some(res) = mod_api::ResourceHandler::resource(&items, host, i) else {
                continue;
            };
            if let Some(fl) = &filter
                && !crate::logistics::filter::test(&*host, fl, res.as_stack())
            {
                continue;
            }
            let took = mod_api::HostTransaction::transaction(host, |host, tx| {
                Ok::<u32, ()>(mod_api::ResourceHandler::extract(&items, host, tx, i, &res, 1))
            });
            if took == Ok(1)
                && let Some(stack) = res.to_stack(1)
            {
                deployer::set_held(&*host, &mut a.data, Some(&stack));
                break;
            }
        }
    }
    let using = !deployer::punching(&a.data);
    if using
        && let Some(f) = super::psi::current_facing(a.facing, ctx.info.pose.rotation)
    {
        // `shouldActivate`: no placing the block that is already there.
        let held = deployer::held(&*host, &a.data);
        let behind = super::add(pos, f, -2);
        if !deployer::should_activate(&*host, ctx.level, behind, f, held.as_ref()) {
            return;
        }
    }
    deployer_act(host, ctx, a, pos);
}

/// `DeployerMovementBehaviour.tick`: while it breaks a block it holds the contraption and
/// punches again every 20 ticks.
fn deployer_tick(host: &mut dyn ServerHost, ctx: &Ctx<'_>, a: &mut Actor, _index: usize) {
    let Some(p) = pos_of(&a.data, "BreakingPos") else {
        a.stall = false;
        return;
    };
    let timer = get_i32(&a.data, "Timer");
    if timer < 20 {
        a.data.insert("Timer".into(), Tag::Int(timer + 1));
        return;
    }
    a.data.remove(&"Timer".into());
    deployer_act(host, ctx, a, p);
}

/// The contraption stops: every actor lets go of what it was breaking (`stopMoving`,
/// `cancelStall`); deployers keep what they hold.
pub fn stop(host: &mut dyn ServerHost, level: LevelRef, nbt: &mut Compound) {
    let sid = super::structure_id(nbt);
    if let Some(sid) = sid {
        crate::contraptions::seats::controls::stop(host, sid);
    }
    if let Some(sid) = sid {
        for a in read_all(nbt).iter().filter(|a| a.kind == Kind::Deployer) {
            let Some(b) = host
                .structure_blocks(sid)
                .and_then(|bs| bs.into_iter().find(|b| b.pos == a.local))
            else {
                continue;
            };
            let mut data = b.nbt.unwrap_or_default();
            match a.data.get(&crate::logistics::deployer::HELD.into()) {
                Some(v) => {
                    data.insert(crate::logistics::deployer::HELD.into(), v.clone());
                }
                None => {
                    data.remove(&crate::logistics::deployer::HELD.into());
                }
            }
            let _ = host.set_structure_block_entity(sid, a.local, Some(data));
        }
    }
    for (index, a) in read_all(nbt).iter().enumerate() {
        if let (Some(sid), Some(p)) = (sid, pos_of(&a.data, "BreakingPos")) {
            // The roller keeps its own breaker id (by place, not by index).
            let roller = matches!(a.kind, Kind::Feature(i)
                if crate::features::actors().get(i as usize).is_some_and(|d| d.block == "create:mechanical_roller"));
            let id = if roller { super::more::roller::breaker_id_at(sid, a.local) } else { breaker_id(sid, index) };
            let _ = level.set_break_progress(host, id, p, -1);
        }
    }
    for k in [ACTORS, STORAGE, "HorizonShownStall", "HorizonShownAnim"] {
        nbt.remove(&k.into());
    }
}

fn visit_new_position(
    host: &mut dyn ServerHost,
    ctx: &Ctx<'_>,
    a: &mut Actor,
    index: usize,
    pos: [i32; 3],
) {
    match a.kind {
        Kind::Harvester => {
            harvest(host, ctx, a, pos);
            return;
        }
        _ => {}
    }
    // `BlockBreakingMovementBehaviour.visitNewPosition`.
    let conductor = full_block(&*host, ctx.level, pos);
    if !conductor && a.kind != Kind::Plough {
        damage_entities(host, ctx, a, pos);
    }
    if can_break(&*host, ctx.level, a.kind, pos) {
        a.data.insert("BreakingPos".into(), pos_tag(pos));
        a.stall = true;
    }
    match a.kind {
        Kind::Saw => {
            // A saw turned to face up or down cuts nothing.
            let f = a.facing.normal().map(|v| v as f64);
            let w = quaternion_rotate(ctx.info.pose.rotation, f);
            let vertical = w[1].abs() > w[0].abs() && w[1].abs() > w[2].abs();
            if vertical && a.data.contains_key(&"BreakingPos".into()) {
                a.data.remove(&"BreakingPos".into());
                a.stall = false;
            }
        }
        Kind::Plough => till(host, ctx, pos),
        _ => {}
    }
    let _ = index;
}

/// `isRedstoneConductor`, near enough: a full collision cube.
fn full_block(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> bool {
    level
        .block_state(host, pos)
        .and_then(|s| level.block_shape(host, s, pos, mod_api::BlockShapeKind::Collision))
        .is_some_and(|b| {
            b.len() == 1 && {
                let c = b[0];
                c == [0.0, 0.0, 0.0, 1.0, 1.0, 1.0]
            }
        })
}

fn no_collision(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> bool {
    level
        .block_state(host, pos)
        .and_then(|s| level.block_shape(host, s, pos, mod_api::BlockShapeKind::Collision))
        .is_none_or(|b| b.is_empty())
}

fn id_at(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> String {
    super::id_at(host, level, pos)
}

fn can_break(host: &dyn mod_api::Host, level: LevelRef, kind: Kind, pos: [i32; 3]) -> bool {
    match kind {
        Kind::Psi | Kind::Deployer | Kind::Feature(_) => false,
        Kind::Drill => {
            breakable(host, level, pos).is_some()
                && !no_collision(host, level, pos)
                && !id_at(host, level, pos).starts_with("create:track")
        }
        Kind::Saw => {
            breakable(host, level, pos).is_some()
                && crate::processing::tree_saw::sawable(host, level, pos, &id_at(host, level, pos))
        }
        Kind::Plough => {
            let id = id_at(host, level, pos);
            if matches!(
                id.as_str(),
                "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
            ) || id_at(host, level, [pos[0], pos[1] - 1, pos[2]]) == "minecraft:farmland"
                || matches!(
                    id.as_str(),
                    "minecraft:water" | "minecraft:lava" | "minecraft:bubble_column"
                )
            {
                return false;
            }
            breakable(host, level, pos).is_some() && no_collision(host, level, pos)
        }
        Kind::Harvester => false,
    }
}

/// `damageEntities`: drills and saws hurt what is in the block they reach.
fn damage_entities(host: &mut dyn ServerHost, ctx: &Ctx<'_>, a: &Actor, pos: [i32; 3]) {
    let source = match a.kind {
        Kind::Drill => "create:drill",
        Kind::Saw => "create:saw",
        _ => return,
    };
    let lo = pos.map(|v| v as f64);
    let hi = lo.map(|v| v + 1.0);
    let Some(entities) = ctx.level.entities_in(&*host, lo, hi) else {
        return;
    };
    let damage = (6.0 * length(a.relative).powf(0.4) + 1.0).clamp(2.0, 10.0) as f32;
    for e in entities {
        if host.living(e).is_none() {
            continue;
        }
        if e.hurt(host, source, damage, None, None) == Some(false) {
            let _ = e.hurt(host, "minecraft:generic", damage, None, None);
        }
    }
}

pub(crate) fn falling(id: &str) -> bool {
    let path = id.strip_prefix("minecraft:").unwrap_or("");
    matches!(
        path,
        "sand"
            | "red_sand"
            | "gravel"
            | "suspicious_sand"
            | "suspicious_gravel"
            | "anvil"
            | "chipped_anvil"
            | "damaged_anvil"
            | "dragon_egg"
            | "pointed_dripstone"
            | "scaffolding"
    ) || path.ends_with("_concrete_powder")
}

/// `tickBreaker` and the wait after a falling block (`tick`).
fn tick_breaker(host: &mut dyn ServerHost, ctx: &Ctx<'_>, a: &mut Actor, index: usize) {
    let level = ctx.level;
    let id = breaker_id(ctx.sid, index);
    match pos_of(&a.data, "BreakingPos") {
        None => a.stall = false,
        Some(_) if length(a.relative) == 0.0 => a.stall = false,
        Some(breaking) => {
            let next = get_i32(&a.data, "TicksUntilNextProgress");
            if next > 0 {
                a.data
                    .insert("TicksUntilNextProgress".into(), Tag::Int(next - 1));
            } else {
                let progress = get_i32(&a.data, "Progress");
                let hardness = breakable(&*host, level, breaking);
                if !can_break(&*host, level, a.kind, breaking) || hardness.is_none() {
                    if progress != 0 {
                        for k in ["Progress", "TicksUntilNextProgress", "BreakingPos"] {
                            a.data.remove(&k.into());
                        }
                        let _ = level.set_break_progress(host, id, breaking, -1);
                    }
                    a.stall = false;
                } else {
                    let hardness = hardness.unwrap_or(0.0);
                    // `getBlockBreakingSpeed`.
                    let speed = (animation_speed(a.motion).abs() / 500.0).clamp(ctx.min_break_speed, 16.0);
                    let step = if hardness == 0.0 {
                        10 - progress
                    } else {
                        ((speed / hardness) as i32).clamp(1, 10 - progress)
                    };
                    let progress = progress + step;
                    if progress < 10 {
                        a.data.insert(
                            "TicksUntilNextProgress".into(),
                            Tag::Int((hardness / speed) as i32),
                        );
                        a.data.insert("Progress".into(), Tag::Int(progress));
                        let _ = level.set_break_progress(host, id, breaking, progress);
                    } else {
                        let _ = level.set_break_progress(host, id, breaking, -1);
                        let mut top = breaking;
                        while falling(&id_at(&*host, level, [top[0], top[1] + 1, top[2]])) {
                            top[1] += 1;
                        }
                        let broken = id_at(&*host, level, top);
                        a.stall = false;
                        let tree = if a.kind == Kind::Saw && !broken.contains("leaves") {
                            crate::processing::tree_saw::find_tree(&*host, level, top, &broken)
                        } else {
                            Vec::new()
                        };
                        destroy(host, ctx, a, top, false);
                        // `onBlockBroken`.
                        for p in tree {
                            destroy(host, ctx, a, p, true);
                        }
                        if falling(&broken) {
                            a.data.insert("WaitingTicks".into(), Tag::Int(10));
                            a.data.insert("LastPos".into(), pos_tag(breaking));
                            a.stall = true;
                        }
                        for k in ["Progress", "TicksUntilNextProgress", "BreakingPos"] {
                            a.data.remove(&k.into());
                        }
                    }
                }
            }
        }
    }
    if let Some(Tag::Int(waiting)) = a.data.get(&"WaitingTicks".into()).cloned() {
        if waiting > 0 {
            a.data.insert("WaitingTicks".into(), Tag::Int(waiting - 1));
            a.stall = true;
        } else if let Some(last) = pos_of(&a.data, "LastPos") {
            a.data.remove(&"WaitingTicks".into());
            a.data.remove(&"LastPos".into());
            a.stall = false;
            visit_new_position(host, ctx, a, index, last);
        }
    }
}

/// Breaks `pos`, its drops gathered into the contraption's storage or dropped
/// (`destroyBlock` with `collectOrDropItem`; a felled tree's from its own block,
/// `dropItemFromCutTree`).
fn destroy(host: &mut dyn ServerHost, ctx: &Ctx<'_>, a: &Actor, pos: [i32; 3], tree: bool) {
    let Ok(Some(drops)) = ctx.level.destroy_block(host, pos, true, None, true) else {
        return;
    };
    for stack in drops {
        if tree {
            if let Some(rest) = store(host, ctx, stack) {
                let c = pos.map(|v| v as f64 + 0.5);
                let d = a.position.map_or(1.0, |p| length(sub(c, p)));
                let m = a.relative.map(|v| v * d / 20.0);
                let _ = ctx
                    .level
                    .spawn_item_with_motion(host, c[0], c[1], c[2], rest, m, 10);
            }
        } else {
            collect_or_drop(host, ctx, a, stack);
        }
    }
}

/// `collectOrDropItem`.
fn collect_or_drop(host: &mut dyn ServerHost, ctx: &Ctx<'_>, a: &Actor, stack: ItemStack) {
    let Some(rest) = store(host, ctx, stack) else {
        return;
    };
    let Some(p) = a.position else {
        return;
    };
    let seed = ctx.level.game_time(&*host).unwrap_or(0) as u64 ^ (p[0].to_bits() << 7);
    let f = crate::processing::items::Rng::new(seed).next_f32() as f64 * 0.3;
    let m = [a.motion[0] * f, (a.motion[1] + 0.5) * f, a.motion[2] * f];
    let _ = ctx
        .level
        .spawn_item_with_motion(host, p[0], p[1], p[2], rest, m, 10);
}

fn max_stack(host: &dyn mod_api::Host, stack: &ItemStack) -> u32 {
    let Some(id) = mod_api::ComponentId::new("minecraft:max_stack_size") else {
        return 64;
    };
    match ItemResource::of(stack).value(host, &id) {
        Some(Tag::Int(n)) if n > 0 => n as u32,
        _ => 64,
    }
}

/// Puts `stack` into the carried inventories in turn, slot by slot
/// (`ItemHandlerHelper.insertItem` over the combined handler); what doesn't fit comes back.
fn store(host: &mut dyn ServerHost, ctx: &Ctx<'_>, stack: ItemStack) -> Option<ItemStack> {
    let rest = store_carried(host, ctx, stack)?;
    store_in_cart(host, ctx, rest)
}

/// What the carried inventories don't take goes into the chest of the cart the contraption
/// rides, slot by slot (`attachExternal`: after the carried ones in `getAllItems`).
fn store_in_cart(host: &mut dyn ServerHost, ctx: &Ctx<'_>, stack: ItemStack) -> Option<ItemStack> {
    let Some(cart) = super::storage::cart_of(&*host, ctx.info) else {
        return Some(stack);
    };
    let Some(items) = cart.capability(host, &mod_api::ENTITY_ITEMS, ()) else {
        return Some(stack);
    };
    let resource = ItemResource::of(&stack);
    let mut left = stack.count();
    let size = items.size(host);
    for i in 0..size {
        if left == 0 {
            break;
        }
        let went = mod_api::HostTransaction::transaction(host, |host, tx| {
            Ok::<u32, ()>(items.insert(host, tx, i, &resource, left))
        })
        .unwrap_or(0);
        left -= went.min(left);
    }
    if left == 0 {
        return None;
    }
    let mut stack = stack;
    let _ = stack.set_count(left);
    Some(stack)
}

fn store_carried(host: &mut dyn ServerHost, ctx: &Ctx<'_>, stack: ItemStack) -> Option<ItemStack> {
    if ctx.storage.is_empty() {
        return Some(stack);
    }
    let Some(blocks) = host.structure_blocks(ctx.sid) else {
        return Some(stack);
    };
    let mut stack = stack;
    for local in &ctx.storage {
        let Some(block) = blocks.iter().find(|b| b.pos == *local) else {
            continue;
        };
        let name = host.block_state_string(block.state).unwrap_or_default();
        let Some(size) = storage_slots(name.split('[').next().unwrap_or("")) else {
            continue;
        };
        let mut data = block.nbt.clone().unwrap_or_default();
        let mut slots: Vec<Option<ItemStack>> = vec![None; size];
        let mut others = Vec::new();
        if let Some(Tag::List(list)) = data.get(&"Items".into()) {
            for t in list.iter() {
                let Tag::Compound(c) = t else { continue };
                let slot = get_i32(c, "Slot");
                match ItemStack::from_nbt(&*host, c) {
                    Some(s) if (0..size as i32).contains(&slot) => slots[slot as usize] = Some(s),
                    _ => others.push(t.clone()),
                }
            }
        }
        let max = max_stack(&*host, &stack);
        let mut changed = false;
        let mut left = stack.count();
        for slot in slots.iter_mut() {
            if left == 0 {
                break;
            }
            match slot {
                None => {
                    let put = left.min(max);
                    let mut s = stack.clone();
                    let _ = s.set_count(put);
                    *slot = Some(s);
                    changed = true;
                    left -= put;
                }
                Some(existing) if ItemResource::of(existing) == ItemResource::of(&stack) => {
                    let put = max.saturating_sub(existing.count()).min(left);
                    if put > 0 {
                        let _ = existing.set_count(existing.count() + put);
                        changed = true;
                        left -= put;
                    }
                }
                _ => {}
            }
        }
        if changed {
            let mut list = others;
            for (i, s) in slots.iter().enumerate() {
                if let Some(s) = s
                    && let Some(mut c) = s.to_nbt(&*host)
                {
                    c.insert("Slot".into(), Tag::Byte(i as i8));
                    list.push(Tag::Compound(c));
                }
            }
            data.insert("Items".into(), Tag::List(list.into()));
            let _ = host.set_structure_block_entity(ctx.sid, *local, Some(data));
        }
        if left == 0 {
            return None;
        }
        let _ = stack.set_count(left);
    }
    Some(stack)
}

/// The integer `age` property of the state at `pos`, with its highest value.
fn age(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> Option<(i32, i32)> {
    let v: i32 = level.block_property(host, pos, "age")?.parse().ok()?;
    let id = id_at(host, level, pos);
    let max = match id.strip_prefix("minecraft:").unwrap_or("") {
        "wheat" | "carrots" | "potatoes" => 7,
        "beetroots" | "sweet_berry_bush" | "nether_wart" | "cocoa" => {
            if id.ends_with("cocoa") {
                2
            } else {
                3
            }
        }
        "torchflower_crop" => 1,
        "kelp" | "cave_vines" | "weeping_vines" | "twisting_vines" => 25,
        "sugar_cane" | "cactus" => 15,
        "bamboo" => 1,
        _ => 7,
    };
    Some((v, max))
}

fn in_tag(host: &dyn mod_api::Host, id: &str, tag: &str) -> bool {
    let (Some(reg), Some(i)) = (
        crate::processing::items::ident("minecraft:block"),
        crate::processing::items::ident(id),
    ) else {
        return false;
    };
    host.registry_entry_in_tag(&mod_api::RegistryEntry::new(reg, i), tag)
        .unwrap_or(false)
}

fn is_crop(id: &str) -> bool {
    matches!(
        id,
        "minecraft:wheat"
            | "minecraft:carrots"
            | "minecraft:potatoes"
            | "minecraft:beetroots"
            | "minecraft:torchflower_crop"
    )
}

/// `isValidCrop || isValidOther` at `pos`, and whether it is a ripe crop.
fn harvestable(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> (bool, bool) {
    let id = id_at(host, level, pos);
    if id.is_empty() || id.ends_with(":air") {
        return (false, false);
    }
    let leaves = id.ends_with("_leaves");
    let crop_ripe = if is_crop(&id) {
        age(host, level, pos).is_some_and(|(v, m)| v == m)
    } else if no_collision(host, level, pos) || id == "minecraft:cocoa" {
        // An `age` plant: berries, nether wart, cocoa when grown.
        age(host, level, pos).is_some_and(|(v, m)| {
            v == m && !(id == "minecraft:sweet_berry_bush" && v <= 1) && v != 0
        })
    } else {
        false
    };
    let other = !crop_ripe
        && !is_crop(&id)
        && (matches!(id.as_str(), "minecraft:sugar_cane") || leaves || {
            no_collision(host, level, pos)
                && age(host, level, pos).is_none()
                && (id.ends_with("_vines")
                    || id.ends_with("_vines_plant")
                    || matches!(
                        id.as_str(),
                        "minecraft:short_grass"
                            | "minecraft:tall_grass"
                            | "minecraft:fern"
                            | "minecraft:large_fern"
                            | "minecraft:dead_bush"
                            | "minecraft:kelp"
                            | "minecraft:kelp_plant"
                    )
                    || id.ends_with("_sapling")
                    || id.ends_with("_tulip")
                    || in_tag(host, &id, "minecraft:flowers"))
        });
    (crop_ripe || other, crop_ripe)
}

/// `HarvesterMovementBehaviour.visitNewPosition`: a ripe crop (or a cuttable plant: cane,
/// leaves, vines, bushes) is broken, its drops gathered less one seed, and the crop replanted.
fn harvest(host: &mut dyn ServerHost, ctx: &Ctx<'_>, a: &Actor, pos: [i32; 3]) {
    let level = ctx.level;
    let id = id_at(&*host, level, pos);
    if id.is_empty() || id.ends_with(":air") {
        return;
    }
    let leaves = id.ends_with("_leaves");
    let (valid, crop_ripe) = harvestable(&*host, level, pos);
    let other = valid && !crop_ripe;
    if !valid {
        return;
    }
    let Some(state) = level.block_state(&*host, pos) else {
        return;
    };
    let tool = leaves
        .then(|| crate::processing::items::stack_of(&*host, "minecraft:shears", 1))
        .flatten();
    let Ok(Some(drops)) = level.destroy_block(host, pos, true, tool.as_ref(), true) else {
        return;
    };
    // The seed the crop is planted from (`new ItemStack(block)`).
    let seed = match id.as_str() {
        "minecraft:wheat" => "minecraft:wheat_seeds",
        "minecraft:carrots" => "minecraft:carrot",
        "minecraft:potatoes" => "minecraft:potato",
        "minecraft:beetroots" => "minecraft:beetroot_seeds",
        "minecraft:sweet_berry_bush" => "minecraft:sweet_berries",
        "minecraft:nether_wart" => "minecraft:nether_wart",
        "minecraft:cocoa" => "minecraft:cocoa_beans",
        "minecraft:torchflower_crop" => "minecraft:torchflower_seeds",
        _ => "",
    };
    let mut subtracted = other;
    for mut stack in drops {
        if !subtracted && crate::processing::items::item_id(&*host, &stack) == seed {
            let _ = stack.set_count(stack.count() - 1);
            subtracted = true;
        }
        if stack.count() > 0 {
            collect_or_drop(host, ctx, a, stack);
        }
    }
    // `cutCrop`: crops back to age 0, berry bushes to 1, the rest gone.
    let replant = if crop_ripe {
        let name = host.block_state_string(state).unwrap_or_default();
        let to = if id == "minecraft:sweet_berry_bush" { 1 } else { 0 };
        Some(replace_age(&name, to))
    } else {
        None
    };
    if let Some(s) = replant.and_then(|s| host.block_state_id(&s)) {
        let _ = level.set_block(
            host,
            pos,
            s,
            mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS,
        );
    }
}

fn replace_age(state: &str, to: i32) -> String {
    let Some(i) = state.find("age=") else {
        return state.to_owned();
    };
    let rest = &state[i + 4..];
    let end = rest.find([',', ']']).unwrap_or(rest.len());
    format!("{}age={to}{}", &state[..i], &rest[end..])
}

/// `PloughMovementBehaviour.visitNewPosition`: a diamond hoe used on the block below.
fn till(host: &mut dyn ServerHost, ctx: &Ctx<'_>, pos: [i32; 3]) {
    let level = ctx.level;
    let below = [pos[0], pos[1] - 1, pos[2]];
    let Some(state) = level.block_state(&*host, below) else {
        return;
    };
    let outline = level
        .block_shape(&*host, state, below, mod_api::BlockShapeKind::Outline)
        .unwrap_or_default();
    if outline.is_empty() {
        return;
    }
    let h = |v: i32, k: u64| (v as u32 as u64).wrapping_mul(k);
    let lo = h(pos[0], 0x9E37_79B9) ^ h(pos[1], 0x85EB_CA6B) ^ h(pos[2], 0xC2B2_AE35);
    let uuid = (0x9104_6800_DE91_04E5_u128 << 64) | (ctx.sid.raw() as u128) << 32 | lo as u128 & 0xffff_ffff;
    let Some(player) = host.fake_player(level, uuid, "Plough") else {
        return;
    };
    let Some(hoe) = crate::processing::items::stack_of(&*host, "minecraft:diamond_hoe", 1) else {
        return;
    };
    let top = outline.iter().map(|b| b[4]).fold(0.0, f64::max);
    let point = [
        below[0] as f64 + 0.5,
        below[1] as f64 + top,
        below[2] as f64 + 0.5,
    ];
    let eye = [pos[0] as f64 + 0.5, pos[1] as f64 + 0.5, pos[2] as f64 + 0.5];
    let setup = mod_api::PlayerActionSetup::new(Some(hoe), eye, 0.0, 90.0, false);
    let hit = mod_api::BlockHit::new(point, [0, 1, 0], false);
    let _ = player.perform_action_scoped(
        host,
        mod_api::PlayerAction::UseOn {
            hand: mod_api::Hand::Main,
            pos: below,
            hit,
        },
        setup,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn animation_speed_rounds_down_to_hundreds() {
        // A piston at 16 rpm moves 1/32 of a block a tick.
        assert_eq!(animation_speed([0.03125, 0.0, 0.0]), -100.0);
        assert_eq!(animation_speed([0.0, 0.0, 0.0]), 0.0);
        assert_eq!(animation_speed([0.0, 0.49, 0.0]), -500.0);
    }

    #[test]
    fn replanted_crops_keep_their_other_properties() {
        assert_eq!(replace_age("minecraft:wheat[age=7]", 0), "minecraft:wheat[age=0]");
        assert_eq!(
            replace_age("minecraft:cocoa[age=2,facing=north]", 0),
            "minecraft:cocoa[age=0,facing=north]"
        );
    }
}
