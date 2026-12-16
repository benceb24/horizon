//! Minecart contraptions (`CartAssemblerBlock`, `CartAssemblerBlockEntity`,
//! `MountedContraption`, `OrientedContraptionEntity`): a cart assembler is a straight rail
//! (the engine reads its `shape` as a rail's); a minecart passing it (`minecart_pass`) is
//! handed to it, and at most every 8 ticks it acts on the cart by its rail type and power:
//! it takes the blocks on top of it onto the cart, puts them down again, speeds the cart up
//! or brakes it.
//!
//! The carried blocks are a moving structure of kind `create:cart` that follows its cart each
//! tick, at the cart's position, turned as `OrientedContraptionEntity.updateOrientation` turns
//! it towards the way the cart runs (by its movement mode: rotate, rotate but pause the actors
//! while turning, or never rotate). Its actors work as on any contraption; while one stalls it,
//! the cart is held. A cart that is gone puts its blocks down where they are
//! (`OrientedContraptionEntity.stopRiding`).
//!
//! A second cart assembler in the structure, on the same line as the first and with a cart in
//! it, couples the two carts (`MountedContraption.capture`, `CartAssemblerBlockEntity.assemble`):
//! the contraption rides the first cart and turns to face the second
//! (`OrientedContraptionEntity.updateOrientation` on a coupling), tilting on slopes. The second
//! assembler stays where it is (the contraption carries only an anchor there, which it never
//! places). It comes apart when both carts stand on assemblers that disassemble, or when its
//! coupling is taken off.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use mod_api::{
    Compound, EntityRef, HostTransaction, ItemStack, EntityUuid, LevelRef, MovingStructureId, ServerHost, StructureAssembly,
    StructurePose, Tag,
};

use super::{STRUCTURE, add, glue::Glue, id_at, search};
use crate::kinetics::geometry::Dir;
use crate::kinetics::world::{f32_tag, get_f32, get_i32};

pub const KIND: &str = "create:cart";
pub const BLOCK: &str = "create:cart_assembler";
/// `CartAssemblerBlockEntity.assemblyCooldown`.
const COOLDOWN: i64 = 8;
/// `IBaseRailBlockExtension.getRailMaxSpeed`.
const RAIL_MAX_SPEED: f64 = 0.4;
/// The cart's motion a stall holds, in the structure's data (`CachedMotion`).
const CACHED_MOTION: &str = "CachedMotion";

/// Carts handed to assemblers this tick (`assembleNextTick`: the first one stays), by level.
static PENDING: Mutex<Vec<(String, [i32; 3], EntityRef)>> = Mutex::new(Vec::new());
/// The game time each assembler last acted (`ticksSinceMinecartUpdate`), by level and place.
static LAST: Mutex<Option<HashMap<(String, [i32; 3]), i64>>> = Mutex::new(None);
/// The controller data of each moving cart contraption (actors, yaw, stall), by structure.
/// The yaw and the cart are also in the structure's data, so they survive a reload.
static MOVING: Mutex<Option<HashMap<u64, Compound>>> = Mutex::new(None);

/// Forgets the moving carts' controller data when the world closes: another world opened next
/// can give a structure an old one's number (`lib.rs` `server_stopping`).
pub fn forget() {
    *MOVING.lock().unwrap() = None;
    PENDING.lock().unwrap().clear();
    *LAST.lock().unwrap() = None;
}

/// `CartAssemblerAction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Assemble,
    Disassemble,
    AssembleAccelerate,
    DisassembleBrake,
    AssembleAccelerateDirectional,
    Pass,
}

impl Action {
    fn assembles(self) -> bool {
        matches!(
            self,
            Self::Assemble | Self::AssembleAccelerate | Self::AssembleAccelerateDirectional
        )
    }
    fn disassembles(self) -> bool {
        matches!(self, Self::Disassemble | Self::DisassembleBrake)
    }
}

/// `CartAssemblerBlock.getActionForCart`.
pub fn action(rail_type: &str, powered: bool, carrying: bool) -> Action {
    match rail_type {
        "activator_rail" if powered => Action::Disassemble,
        "activator_rail" => Action::Pass,
        "controller_rail" if powered => Action::AssembleAccelerateDirectional,
        "controller_rail" => Action::DisassembleBrake,
        "detector_rail" if carrying => Action::Disassemble,
        "detector_rail" => Action::AssembleAccelerate,
        "powered_rail" if powered => Action::AssembleAccelerate,
        "powered_rail" => Action::DisassembleBrake,
        "regular" if powered => Action::Assemble,
        "regular" => Action::Disassemble,
        _ => Action::Pass,
    }
}

/// `CartAssemblerBlock.getHorizontalDirection`: where the assembler points (its arrow), the
/// way the contraption faces.
pub fn horizontal_direction(shape: &str, backwards: bool) -> Dir {
    let to = if shape == "east_west" {
        Dir::West
    } else {
        Dir::North
    };
    if backwards { to.opposite() } else { to }
}

/// `Direction.toYRot`.
fn y_rot(d: Dir) -> f32 {
    match d {
        Dir::South => 0.0,
        Dir::West => 90.0,
        Dir::North => 180.0,
        Dir::East => 270.0,
        _ => 0.0,
    }
}

/// `AbstractContraptionEntity.yawFromVector`.
pub fn yaw_from_vector(v: [f64; 3]) -> f32 {
    ((std::f64::consts::PI * 3.0 / 2.0 + v[2].atan2(v[0])) / std::f64::consts::PI * 180.0) as f32
}

/// `AngleHelper.getShortestAngleDiff` (Java's `%` keeps the dividend's sign).
pub fn shortest_angle_diff(current: f64, target: f64) -> f32 {
    let current = current % 360.0;
    let target = target % 360.0;
    ((((target - current) % 360.0) + 540.0) % 360.0 - 180.0) as f32
}

/// `AngleHelper.getShortestAngleDiff` with a hint for a half turn.
fn shortest_angle_diff_hint(current: f64, target: f64, hint: f32) -> f32 {
    let diff = shortest_angle_diff(current, target);
    if (diff.abs() - 180.0).abs() < 1.0e-5 && diff.signum() != hint.signum() {
        return diff + 360.0 * hint.signum();
    }
    diff
}

/// `MinecartSim2020.getRailVec`.
pub(crate) fn rail_vec(shape: &str) -> [f64; 3] {
    let d = std::f64::consts::FRAC_1_SQRT_2;
    match shape {
        "ascending_north" | "ascending_south" | "north_south" => [0.0, 0.0, 1.0],
        "ascending_east" | "ascending_west" | "east_west" => [1.0, 0.0, 0.0],
        "north_east" | "south_west" => [d, 0.0, d],
        "north_west" | "south_east" => [d, 0.0, -d],
        _ => [0.0, 1.0, 0.0],
    }
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn normalize(v: [f64; 3]) -> [f64; 3] {
    let l = dot(v, v).sqrt();
    if l < 1.0e-4 {
        [0.0; 3]
    } else {
        [v[0] / l, v[1] / l, v[2] / l]
    }
}

/// The cart is one a contraption can ride (`canAssembleTo`): a plain, furnace or chest cart.
fn can_assemble_to(host: &dyn mod_api::Host, cart: EntityRef) -> bool {
    cart.kind(host).is_some_and(|k| {
        matches!(
            k.id(host).as_str(),
            "minecraft:minecart" | "minecraft:furnace_minecart" | "minecraft:chest_minecart"
        )
    })
}

/// The cart at `position` is on a powered activator rail (`AbstractMinecart.tick`'s rail: the
/// block it is in, or the one under it when that is a rail).
fn on_powered_activator(host: &dyn mod_api::Host, level: LevelRef, position: [f64; 3]) -> bool {
    let mut at = position.map(|v| v.floor() as i32);
    if !in_rails(host, level, at) {
        at[1] -= 1;
    }
    id_at(host, level, at) == "minecraft:activator_rail"
        && level.block_property(host, at, "powered").as_deref() == Some("true")
}

pub(crate) fn in_rails(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> bool {
    host.block_key(&id_at(host, level, pos))
        .and_then(|k| host.block_in_tag(k, "minecraft:rails"))
        == Some(true)
}

/// `CartAssemblerBlock.onMinecartPass`: the assembler takes the cart on its next tick.
pub fn minecart_pass(host: &dyn mod_api::Host, dimension: &str, pos: [i32; 3], cart: EntityRef) {
    if !can_assemble_to(host, cart) {
        return;
    }
    let mut pending = PENDING.lock().unwrap();
    if !pending.iter().any(|(d, p, _)| d == dimension && *p == pos) {
        pending.push((dimension.to_owned(), pos, cart));
    }
}

fn uuid_tag(uuid: u128) -> Tag {
    Tag::IntArray(
        vec![
            (uuid >> 96) as i32,
            (uuid >> 64) as i32,
            (uuid >> 32) as i32,
            uuid as i32,
        ]
        .into(),
    )
}

pub(crate) fn uuid_of(data: &Compound) -> Option<u128> {
    match data.get(&"Cart".into()) {
        Some(Tag::IntArray(v)) if v.len() == 4 => Some(
            v.iter()
                .fold(0u128, |acc, &x| (acc << 32) | x as u32 as u128),
        ),
        _ => None,
    }
}

/// The cart contraption `cart` carries, if any.
fn carried_by(
    host: &mut dyn ServerHost,
    level: LevelRef,
    cart: EntityRef,
) -> Option<MovingStructureId> {
    let uuid = cart.uuid(host)?;
    host.level_structures(level).into_iter().find(|id| {
        host.structure_info(*id)
            .is_some_and(|i| i.kind == KIND && uuid_of(&i.data) == Some(uuid))
    })
}

/// The assemblers' work for this tick of `level` (`CartAssemblerBlockEntity.tick`), then every
/// cart contraption's (`OrientedContraptionEntity.tickContraption`).
pub fn tick_level(host: &mut dyn ServerHost, level: LevelRef, glue: &[Glue]) {
    let time = level.game_time(&*host).unwrap_or(0);
    let pending: Vec<_> = {
        let mut all = PENDING.lock().unwrap();
        let (mine, rest): (Vec<_>, Vec<_>) = all
            .drain(..)
            .partition(|(d, _, _)| d == level.dimension_id());
        *all = rest;
        mine
    };
    for (_, pos, cart) in pending {
        try_assemble(host, level, pos, cart, time, glue);
    }
    for id in host.level_structures(level) {
        let Some(info) = host.structure_info(id) else {
            continue;
        };
        if info.kind != KIND {
            continue;
        }
        let mut state = MOVING
            .lock()
            .unwrap()
            .get_or_insert_with(HashMap::new)
            .remove(&id.raw())
            .unwrap_or_else(|| {
                let mut c = Compound::new();
                c.insert(STRUCTURE.into(), Tag::Long(id.raw() as i64));
                c
            });
        // A frozen level still runs this hook: only real ticks move it.
        if matches!(state.get(&"HorizonTime".into()), Some(Tag::Long(t)) if *t == time) {
            MOVING
                .lock()
                .unwrap()
                .get_or_insert_with(HashMap::new)
                .insert(id.raw(), state);
            continue;
        }
        state.insert("HorizonTime".into(), Tag::Long(time));
        if tick_one(host, level, id, &info, &mut state) {
            MOVING
                .lock()
                .unwrap()
                .get_or_insert_with(HashMap::new)
                .insert(id.raw(), state);
        }
    }
}

/// `CartAssemblerBlockEntity.tryAssemble`.
fn try_assemble(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    cart: EntityRef,
    time: i64,
    glue: &[Glue],
) {
    if !host.entity_is_valid(cart) || id_at(&*host, level, pos) != BLOCK {
        return;
    }
    {
        let mut last = LAST.lock().unwrap();
        let map = last.get_or_insert_with(HashMap::new);
        let key = (level.dimension_id().to_owned(), pos);
        if map
            .get(&key)
            .is_some_and(|t| time - t < COOLDOWN && time >= *t)
        {
            return;
        }
        map.insert(key, time);
    }
    let prop =
        |host: &dyn mod_api::Host, k: &str| level.block_property(host, pos, k).unwrap_or_default();
    let rail_type = prop(&*host, "rail_type");
    let powered = prop(&*host, "powered") == "true";
    let shape = prop(&*host, "shape");
    let backwards = prop(&*host, "backwards") == "true";
    let carried = carried_by(host, level, cart);
    let riders = cart.passengers(&*host).is_some_and(|p| !p.is_empty());
    let act = action(&rail_type, powered, carried.is_some() || riders);
    let cart_uuid = cart.uuid(host);
    let coupled = cart_uuid.is_some_and(|u| super::more::coupling::coupled_through_contraption(&*host, u));
    if act.assembles() && carried.is_none() && !riders && !coupled {
        assemble(host, level, pos, cart, &shape, backwards, glue);
    }
    if act.disassembles()
        && let Some(id) = carried
        && host
            .structure_info(id)
            .and_then(|i| on_coupling(&i.data))
            .is_some()
    {
        disassemble_coupled(host, level, id, cart);
    } else if act.disassembles()
        && let Some(id) = carried
    {
        // `disassemble`: turned the way the assembler points.
        let yaw = y_rot(horizontal_direction(&shape, backwards));
        let mut state = MOVING
            .lock()
            .unwrap()
            .get_or_insert_with(HashMap::new)
            .remove(&id.raw())
            .unwrap_or_default();
        state.insert(STRUCTURE.into(), Tag::Long(id.raw() as i64));
        state.insert("Yaw".into(), f32_tag(yaw));
        put_down(host, level, id, &mut state, Some(cart));
    }
    let velocity = cart.velocity(&*host).unwrap_or([0.0; 3]);
    match act {
        Action::AssembleAccelerate if dot(velocity, velocity).sqrt() > 1.0 / 128.0 => {
            let axis_x = shape == "east_west";
            // `getMotionDirection`: the way it runs along the rail.
            let mut facing = if axis_x {
                if velocity[0] >= 0.0 {
                    Dir::East
                } else {
                    Dir::West
                }
            } else if velocity[2] >= 0.0 {
                Dir::South
            } else {
                Dir::North
            };
            let sides = if axis_x {
                [Dir::West, Dir::East]
            } else {
                [Dir::North, Dir::South]
            };
            for d in sides {
                let p = add(pos, d, 1);
                if level
                    .block_state(&*host, p)
                    .and_then(|st| {
                        mod_api::HostBlockStates::block_states(&*host).is_redstone_conductor(st)
                    })
                    .unwrap_or(false)
                {
                    facing = d.opposite();
                }
            }
            let n = facing.normal();
            let v = [
                n[0] as f64 * RAIL_MAX_SPEED,
                0.0,
                n[2] as f64 * RAIL_MAX_SPEED,
            ];
            let _ = cart.set_velocity(host, v);
        }
        Action::AssembleAccelerateDirectional => {
            let n = horizontal_direction(&shape, backwards).normal();
            let v = [
                n[0] as f64 * RAIL_MAX_SPEED,
                0.0,
                n[2] as f64 * RAIL_MAX_SPEED,
            ];
            let _ = cart.set_velocity(host, v);
        }
        Action::DisassembleBrake => {
            if let Some(p) = cart.position(&*host) {
                let v = [
                    (pos[0] as f64 + 0.5 - p[0]) / 16.0,
                    0.0,
                    (pos[2] as f64 + 0.5 - p[2]) / 16.0,
                ];
                let _ = cart.set_velocity(host, v);
            }
        }
        _ => {}
    }
}

/// `CartAssemblerBlockEntity.assemble`, `MountedContraption.assemble`: what stands on the
/// assembler, never the assembler itself.
fn assemble(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    cart: EntityRef,
    shape: &str,
    backwards: bool,
    glue: &[Glue],
) {
    let mut exclude = HashSet::new();
    exclude.insert(pos);
    let Some(blocks) = search(&*host, level, vec![add(pos, Dir::Up, 1)], &exclude, glue) else {
        return;
    };
    // `MountedContraption.capture`, `testSecondaryCartAssembler`: another assembler reached
    // on the same line needs a cart in it (else nothing moves); the first one with a cart
    // gives the cart to couple. Assemblers stay in the world (`customBlockRemoval`).
    let mut connected: Option<(EntityRef, [i32; 3])> = None;
    let mut kept = Vec::new();
    for b in blocks {
        if b == pos {
            continue;
        }
        if id_at(&*host, level, b) != BLOCK {
            kept.push(b);
            continue;
        }
        let in_line = b[1] == pos[1] && (b[0] == pos[0] || b[2] == pos[2]);
        let cart_in = in_line
            .then(|| {
                let lo = [b[0] as f64, b[1] as f64, b[2] as f64];
                level
                    .entities_in(&*host, lo, [lo[0] + 1.0, lo[1] + 1.0, lo[2] + 1.0])
                    .unwrap_or_default()
                    .into_iter()
                    .find(|e| *e != cart && can_assemble_to(&*host, *e))
            })
            .flatten();
        let Some(other) = cart_in else { return };
        if connected.is_none() {
            connected = Some((other, b));
        }
    }
    let blocks = kept;
    if blocks.is_empty() {
        return;
    }
    let Some(uuid) = cart.uuid(host) else { return };
    let mut initial = y_rot(horizontal_direction(shape, backwards));
    if let Some((other, at)) = connected {
        // Both carts on their assemblers' centres, then coupled (the first leads).
        let centre = |p: [i32; 3]| [p[0] as f64 + 0.5, p[1] as f64, p[2] as f64 + 0.5];
        let _ = cart.teleport_to(host, centre(pos), None);
        let _ = other.teleport_to(host, centre(at), None);
        if !super::more::coupling::couple_for_contraption(host, level, cart, other, [centre(pos), centre(at)]) {
            return;
        }
        // `Direction.fromYRot(atan2(diff.z, diff.x))`, as Create writes it.
        let diff = [(at[0] - pos[0]) as f64, (at[2] - pos[2]) as f64];
        let deg = diff[1].atan2(diff[0]).to_degrees();
        let d = [Dir::South, Dir::West, Dir::North, Dir::East][((deg / 90.0 + 0.5).floor() as i32 & 3) as usize];
        initial = y_rot(d);
    }
    let mode = host
        .block_entity(level, pos)
        .and_then(|e| e.data(&*host))
        .map_or(0, |n| get_i32(&n, crate::kinetics::world::SCROLL_VALUE))
        .clamp(0, 2);
    let mut data = Compound::new();
    data.insert("Cart".into(), uuid_tag(uuid));
    if connected.is_some() {
        data.insert(ON_COUPLING.into(), uuid_tag(uuid));
    }
    data.insert("RotationMode".into(), Tag::Int(mode));
    data.insert("InitialYaw".into(), f32_tag(initial));
    data.insert("Yaw".into(), f32_tag(initial));
    let assembly = StructureAssembly::new(pos, blocks.clone(), [0.5, 0.0, 0.5])
        .with_kind(KIND)
        .with_data(data);
    let Ok(id) = host.assemble_structure(level, &assembly) else {
        return;
    };
    // It rides the cart (`startRiding`): the cart slows as a ridden one and takes no rider.
    let _ = host.set_structure_vehicle(id, Some(cart));
    let mut state = Compound::new();
    state.insert(STRUCTURE.into(), Tag::Long(id.raw() as i64));
    crate::GLUE.take(&*host, level.dimension_id(), &blocks, pos, &mut state);
    super::actors::start(host, id, &mut state);
    MOVING
        .lock()
        .unwrap()
        .get_or_insert_with(HashMap::new)
        .insert(id.raw(), state);
}

/// The leading cart of the coupling the contraption sits on (`OnCoupling`).
const ON_COUPLING: &str = "OnCoupling";

fn on_coupling(data: &Compound) -> Option<u128> {
    match data.get(&ON_COUPLING.into()) {
        Some(Tag::IntArray(v)) if v.len() == 4 => Some(v.iter().fold(0u128, |acc, &x| (acc << 32) | x as u32 as u128)),
        _ => None,
    }
}

/// The turn of a contraption on a coupling: `applyRotation` (initial yaw, then pitch about Z,
/// then the view yaw, `-yaw`).
fn coupled_rotation(initial: f32, yaw: f32, pitch: f32) -> [f64; 4] {
    let y = |deg: f64| mod_api::quaternion_axis_angle([0.0, 1.0, 0.0], deg);
    let z = mod_api::quaternion_axis_angle([0.0, 0.0, 1.0], f64::from(pitch));
    mod_api::quaternion_mul(y(-f64::from(yaw)), mod_api::quaternion_mul(z, y(f64::from(initial))))
}

/// `CartAssemblerBlockEntity.disassemble` for a contraption on a coupling: only when the other
/// cart also stands on an assembler that disassembles it; then the coupling comes off and the
/// contraption is put down where it is, as it is turned.
fn disassemble_coupled(host: &mut dyn ServerHost, level: LevelRef, id: MovingStructureId, cart: EntityRef) {
    let Some(info) = host.structure_info(id) else { return };
    let Some(main) = on_coupling(&info.data) else { return };
    let Some(partner) = super::more::coupling::contraption_partner(&*host, main) else { return };
    for other in [main, partner] {
        let Some(e) = host.entity_by_uuid(EntityUuid(other)) else { return };
        if e == cart {
            continue;
        }
        let Some(p) = e.position(&*host) else { return };
        let at = p.map(|v| v.floor() as i32);
        if id_at(&*host, level, at) != BLOCK {
            return;
        }
        let prop = |k: &str| level.block_property(&*host, at, k).unwrap_or_default();
        let riders = e.passengers(&*host).is_some_and(|p| !p.is_empty());
        if !action(&prop("rail_type"), prop("powered") == "true", riders).disassembles() {
            return;
        }
    }
    super::more::coupling::remove_contraption_coupling(host, main);
    put_down_now(host, level, id, &info);
}

/// Puts a contraption down as it stands this tick (its coupling is gone).
fn put_down_now(host: &mut dyn ServerHost, level: LevelRef, id: MovingStructureId, info: &mod_api::MovingStructureInfo) {
    let mut state = MOVING
        .lock()
        .unwrap()
        .get_or_insert_with(HashMap::new)
        .remove(&id.raw())
        .unwrap_or_default();
    state.insert(STRUCTURE.into(), Tag::Long(id.raw() as i64));
    for k in ["Yaw", "Pitch"] {
        if !state.contains_key(&k.into()) {
            state.insert(k.into(), f32_tag(data_f32(info, k)));
        }
    }
    put_down(host, level, id, &mut state, None);
}

fn data_f32(info: &mod_api::MovingStructureInfo, key: &str) -> f32 {
    get_f32(&info.data, key)
}

/// One tick of a cart contraption. False when it was put down.
fn tick_one(
    host: &mut dyn ServerHost,
    level: LevelRef,
    id: MovingStructureId,
    info: &mod_api::MovingStructureInfo,
    state: &mut Compound,
) -> bool {
    let cart = uuid_of(&info.data).and_then(|u| host.entity_by_uuid(EntityUuid(u)));
    let Some(cart) = cart.filter(|c| host.entity_is_valid(*c) && c.level(&*host) == Some(level))
    else {
        // Its cart is gone (broken, or unloaded with the chunk it is in): `stopRiding`
        // disassembles where it is, once the place is loaded.
        let at = info.pose.position.map(|v| v.floor() as i32);
        if level.is_loaded(&*host, at) {
            if !state.contains_key(&"Yaw".into()) {
                state.insert("Yaw".into(), f32_tag(data_f32(info, "Yaw")));
            }
            put_down(host, level, id, state, None);
            return false;
        }
        return true;
    };
    let Some(position) = cart.position(&*host) else {
        return true;
    };
    // A powered activator rail under a plain cart ejects its passengers
    // (`Minecart.activateMinecart`), and the contraption put off its cart disassembles where it
    // is (`OrientedContraptionEntity.stopRiding`).
    if on_powered_activator(&*host, level, position)
        && cart
            .kind(&*host)
            .is_some_and(|k| k.id(&*host) == "minecraft:minecart")
    {
        if !state.contains_key(&"Yaw".into()) {
            state.insert("Yaw".into(), f32_tag(data_f32(info, "Yaw")));
        }
        let _ = host.set_structure_vehicle(id, None);
        put_down(host, level, id, state, Some(cart));
        return false;
    }
    // Seated again each tick: the seat isn't saved with the world.
    let _ = host.set_structure_vehicle(id, Some(cart));
    if let Some(main) = on_coupling(&info.data) {
        return tick_coupled(host, level, id, info, state, cart, main, position);
    }
    // The actors' contexts live in this map, not in the world: after a reload, or a cart put
    // back from its item, the contraption takes its actors up again (Create saves its
    // `MovementContext`s with the contraption entity), and a cart that was stalled goes on
    // with the motion it had (`CachedMotion`).
    if !state.contains_key(&super::actors::ACTORS.into()) {
        super::actors::start(host, id, state);
        if let Some(Tag::List(l)) = info.data.get(&CACHED_MOTION.into())
            && !state.contains_key(&"HorizonMotion".into())
        {
            state.insert("HorizonMotion".into(), Tag::List(l.clone()));
            state.insert("HorizonStalled".into(), crate::kinetics::world::bool_tag(true));
        }
    }
    let velocity = cart.velocity(&*host).unwrap_or([0.0; 3]);
    let prev = match state.get(&"HorizonPrev".into()) {
        Some(Tag::List(l)) if l.len() == 3 => {
            let v: Vec<f64> = l
                .iter()
                .map(|t| {
                    if let Tag::Double(d) = t {
                        f64::from_bits(*d)
                    } else {
                        0.0_f64
                    }
                })
                .collect();
            [v[0], v[1], v[2]]
        }
        _ => position,
    };
    state.insert(
        "HorizonPrev".into(),
        Tag::List(
            position
                .iter()
                .map(|v| Tag::Double(v.to_bits()))
                .collect::<Vec<_>>()
                .into(),
        ),
    );
    let mode = get_i32(&info.data, "RotationMode");
    let locked = mode == 2;
    let pause = mode == 1;
    let initial = data_f32(info, "InitialYaw");
    let mut yaw = if state.contains_key(&"Yaw".into()) {
        get_f32(state, "Yaw")
    } else {
        data_f32(info, "Yaw")
    };
    let was_stalled = crate::kinetics::world::get_bool(state, "HorizonStalled");
    // `updateOrientation`.
    let mut rotating = false;
    if !was_stalled && !locked {
        let mut motion = normalize(velocity);
        // `getCurrentRailPosition`: the rail in the cart's block, or the one below it.
        let mut rail = position.map(|v| v.floor() as i32);
        if in_rails(&*host, level, add(rail, Dir::Down, 1)) {
            rail = add(rail, Dir::Down, 1);
        }
        if let Some(shape) = level.block_property(&*host, rail, "shape")
            && in_rails(&*host, level, rail)
        {
            let r = rail_vec(&shape);
            let k = dot(motion, r) / dot(r, r);
            motion = [r[0] * k, r[1] * k, r[2] * k];
        }
        let length = dot(motion, motion).sqrt();
        let mut target = get_f32(state, "TargetYaw");
        if !state.contains_key(&"TargetYaw".into()) {
            target = yaw;
        }
        if length > 0.0 {
            target = yaw_from_vector(motion);
            if target < 0.0 {
                target += 360.0;
            }
            if yaw < 0.0 {
                yaw += 360.0;
            }
        }
        state.insert("TargetYaw".into(), f32_tag(target));
        let size = bounds_width(&*host, id);
        let max = (length * 12.0 / (size / 6.0).max(1.0)) as f32;
        let diff = [
            position[0] - prev[0],
            position[1] - prev[1],
            position[2] - prev[2],
        ];
        let hint = shortest_angle_diff(yaw as f64, yaw_from_vector(diff) as f64);
        let approach = shortest_angle_diff_hint(yaw as f64, target as f64, hint).clamp(-max, max);
        yaw += approach;
        if shortest_angle_diff(yaw as f64, target as f64).abs() < 1.0 {
            yaw = target;
        } else {
            rotating = true;
        }
    }
    state.insert("Yaw".into(), f32_tag(yaw));
    // The contraption rides its cart (a passenger ticks after its vehicle): its actors work on
    // where the cart is this tick, not where it was the tick before. On last tick's pose a
    // drill met a block a tick late and the cart drove 0.45 to 0.63 blocks into it before it
    // stalled (Create stops it within the tick's motion).
    let rotation = mod_api::quaternion_axis_angle([0.0, 1.0, 0.0], f64::from(initial - yaw));
    let _ = host.set_structure_pose(id, StructurePose { position, rotation });
    let stalled = if !rotating || !pause {
        super::actors::tick(host, level, state, super::actors::Drive { bearing: None, mounted: true })
    } else {
        was_stalled
    };
    // `MinecartController.setStalledExternally`: a stalled cart stands, then goes on as it went.
    if stalled {
        if !was_stalled {
            state.insert(
                "HorizonMotion".into(),
                Tag::List(
                    velocity
                        .iter()
                        .map(|v| Tag::Double(v.to_bits()))
                        .collect::<Vec<_>>()
                        .into(),
                ),
            );
        }
        let _ = cart.set_velocity(host, [0.0; 3]);
    } else if was_stalled {
        if let Some(Tag::List(l)) = state.remove(&"HorizonMotion".into()) {
            let v: Vec<f64> = l
                .iter()
                .map(|t| {
                    if let Tag::Double(d) = t {
                        f64::from_bits(*d)
                    } else {
                        0.0_f64
                    }
                })
                .collect();
            if v.len() == 3 {
                let _ = cart.set_velocity(host, [v[0], v[1], v[2]]);
            }
        }
    }
    state.insert(
        "HorizonStalled".into(),
        crate::kinetics::world::bool_tag(stalled),
    );
    if !stalled {
        power_furnace_cart(host, id, info, cart);
    }
    // The yaw and the motion a stall holds go with the structure (saved with the world). The
    // actors may have changed its data this tick (`Stalled`, `Anim`): build on what it has now.
    let cached = state.get(&"HorizonMotion".into()).cloned();
    let mut data = host
        .structure_info(id)
        .map_or_else(|| info.data.clone(), |i| i.data);
    let mut changed = false;
    if (get_f32(&data, "Yaw") - yaw).abs() > 0.01 {
        data.insert("Yaw".into(), f32_tag(yaw));
        changed = true;
    }
    if data.get(&CACHED_MOTION.into()) != cached.as_ref() {
        match cached {
            Some(m) => data.insert(CACHED_MOTION.into(), m),
            None => data.remove(&CACHED_MOTION.into()),
        };
        changed = true;
    }
    if changed {
        let _ = host.set_structure_data(id, data);
    }
    true
}

/// One tick of a contraption on a coupling (`tickContraption` with `isOnCoupling`). False when
/// it was put down.
#[allow(clippy::too_many_arguments)]
fn tick_coupled(
    host: &mut dyn ServerHost,
    level: LevelRef,
    id: MovingStructureId,
    info: &mod_api::MovingStructureInfo,
    state: &mut Compound,
    cart: EntityRef,
    main: u128,
    position: [f64; 3],
) -> bool {
    // The coupling taken off (a wrench, a cart gone): `removeConnection` disassembles.
    let Some(partner) = super::more::coupling::contraption_partner(&*host, main) else {
        put_down_now(host, level, id, info);
        return false;
    };
    if !state.contains_key(&super::actors::ACTORS.into()) {
        super::actors::start(host, id, state);
    }
    let initial = data_f32(info, "InitialYaw");
    let mut yaw = if state.contains_key(&"Yaw".into()) { get_f32(state, "Yaw") } else { data_f32(info, "Yaw") };
    let mut pitch = if state.contains_key(&"Pitch".into()) { get_f32(state, "Pitch") } else { data_f32(info, "Pitch") };
    // `updateOrientation`: from the leading cart towards the other (both loaded), else as it was.
    let carts = [main, partner].map(|u| host.entity_by_uuid(EntityUuid(u)).and_then(|e| e.position(&*host)));
    if let [Some(first), Some(second)] = carts {
        let d = [first[0] - second[0], first[1] - second[1], first[2] - second[2]];
        yaw = d[2].atan2(d[0]).to_degrees() as f32;
        pitch = d[1].atan2((d[0] * d[0] + d[2] * d[2]).sqrt()).to_degrees() as f32;
        if cart.uuid(host) == Some(main) {
            pitch = -pitch;
            yaw += 180.0;
        }
    }
    state.insert("Yaw".into(), f32_tag(yaw));
    state.insert("Pitch".into(), f32_tag(pitch));
    let rotation = coupled_rotation(initial, yaw, pitch);
    let _ = host.set_structure_pose(id, StructurePose { position, rotation });
    let was_stalled = crate::kinetics::world::get_bool(state, "HorizonStalled");
    let velocity = cart.velocity(&*host).unwrap_or([0.0; 3]);
    let stalled = super::actors::tick(host, level, state, super::actors::Drive { bearing: None, mounted: true });
    // The leading cart stands while stalled (the coupling holds the other), then goes on.
    if stalled {
        if !was_stalled {
            state.insert("HorizonMotion".into(), Tag::List(velocity.iter().map(|v| Tag::Double(v.to_bits())).collect::<Vec<_>>().into()));
        }
        let _ = cart.set_velocity(host, [0.0; 3]);
    } else if was_stalled
        && let Some(Tag::List(l)) = state.remove(&"HorizonMotion".into())
    {
        let v: Vec<f64> = l.iter().map(|t| if let Tag::Double(d) = t { f64::from_bits(*d) } else { 0.0 }).collect();
        if v.len() == 3 {
            let _ = cart.set_velocity(host, [v[0], v[1], v[2]]);
        }
    }
    state.insert("HorizonStalled".into(), crate::kinetics::world::bool_tag(stalled));
    if !stalled {
        for u in [main, partner] {
            if let Some(e) = host.entity_by_uuid(EntityUuid(u)) {
                power_furnace_cart(host, id, info, e);
            }
        }
    }
    let mut data = host.structure_info(id).map_or_else(|| info.data.clone(), |i| i.data);
    if (get_f32(&data, "Yaw") - yaw).abs() > 0.01 || (get_f32(&data, "Pitch") - pitch).abs() > 0.01 {
        data.insert("Yaw".into(), f32_tag(yaw));
        data.insert("Pitch".into(), f32_tag(pitch));
        let _ = host.set_structure_data(id, data);
    }
    true
}

/// `OrientedContraptionEntity.powerFurnaceCartWithFuelFromStorage`: a furnace cart with fuel
/// runs at full speed along its rails, and one almost out burns a coal or charcoal from the
/// contraption's inventories (3600 ticks).
fn power_furnace_cart(
    host: &mut dyn ServerHost,
    id: MovingStructureId,
    info: &mod_api::MovingStructureInfo,
    cart: EntityRef,
) {
    let Some(furnace) = host.minecart(cart) else {
        return;
    };
    let Some(mut fuel) = furnace.fuel(&*host) else {
        return;
    };
    let before = fuel;
    if fuel > 1 && furnace.is_on_rails(&*host) == Some(true) {
        let v = cart.velocity(&*host).unwrap_or([0.0; 3]);
        let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        // `Vec3.normalize`: a vector shorter than 1e-4 becomes zero.
        let v = if length < 1.0e-4 { [0.0; 3] } else { v.map(|c| c / length) };
        let _ = cart.set_velocity(host, v);
    }
    if fuel < 5 {
        let locals = super::storage::locals_of(&info.data);
        'find: for mut m in super::storage::mounted(&*host, id, &locals) {
            for i in 0..m.slots.len() {
                let Some(stack) = m.slots[i].clone() else {
                    continue;
                };
                let item = crate::processing::items::item_id(&*host, &stack);
                if item != "minecraft:coal" && item != "minecraft:charcoal" {
                    continue;
                }
                m.slots[i] = (stack.count() > 1).then(|| {
                    let mut left = stack.clone();
                    let _ = left.set_count(stack.count() - 1);
                    left
                });
                if m.save(host, id) {
                    fuel += 3600;
                }
                break 'find;
            }
        }
    }
    if fuel != before {
        let _ = furnace.set_fuel(host, fuel);
    }
}

/// The contraption's width across, about its vertical axis (`expandBoundsAroundAxis(Y)`).
fn bounds_width(host: &dyn ServerHost, id: MovingStructureId) -> f64 {
    let Some(info) = host.structure_info(id) else {
        return 1.0;
    };
    let b = info.bounds;
    let r = [
        b[0][0] as f64,
        (b[1][0] + 1) as f64,
        b[0][2] as f64,
        (b[1][2] + 1) as f64,
    ]
    .iter()
    .map(|v| (v - 0.5).abs())
    .fold(0.5, f64::max);
    2.0 * r
}

/// The contraption gets off its cart (`disassemble`): turned by its yaw, where the cart is.
fn put_down(
    host: &mut dyn ServerHost,
    level: LevelRef,
    id: MovingStructureId,
    state: &mut Compound,
    cart: Option<EntityRef>,
) {
    if let Some(info) = host.structure_info(id) {
        let initial = data_f32(&info, "InitialYaw");
        let yaw = get_f32(state, "Yaw");
        let position = cart
            .and_then(|c| c.position(&*host))
            .unwrap_or(info.pose.position);
        let rotation = if on_coupling(&info.data).is_some() {
            coupled_rotation(initial, yaw, get_f32(state, "Pitch"))
        } else {
            mod_api::quaternion_axis_angle([0.0, 1.0, 0.0], f64::from(initial - yaw))
        };
        let _ = host.set_structure_pose(id, StructurePose { position, rotation });
    }
    super::actors::stop(host, level, state);
    if let Ok(report) = host.disassemble_structure(id) {
        crate::fx::machines::contraption_disassembled(host, level, &report);
        crate::GLUE.restore(&*host, level.dimension_id(), state, &report);
    }
}

/// The rail items an assembler is built on (`CartAssembleRailType`), by its `rail_type`.
pub const RAIL_TYPES: [(&str, &str); 5] = [
    ("regular", "minecraft:rail"),
    ("powered_rail", "minecraft:powered_rail"),
    ("detector_rail", "minecraft:detector_rail"),
    ("activator_rail", "minecraft:activator_rail"),
    ("controller_rail", "create:controller_rail"),
];

pub fn rail_type_of_item(item: &str) -> Option<&'static str> {
    RAIL_TYPES.iter().find(|(_, i)| *i == item).map(|(t, _)| *t)
}

/// The assembler's block: carts passing it, redstone beside it, a rail item used on it.
pub struct AssemblerBlock {
    pub kinetics: std::sync::Arc<crate::kinetics::world::Kinetics>,
}

#[mod_api::horizon_part]
impl mod_api::BlockPart for AssemblerBlock {
    fn minecart_pass(&self, host: &mut dyn ServerHost, event: &mut mod_api::MinecartPassEvent) {
        let dimension = host.dimension().to_owned();
        minecart_pass(
            &*host,
            &dimension,
            [event.pos.x, event.pos.y, event.pos.z],
            event.entity,
        );
    }

    /// `CartAssemblerBlock.neighborChanged`: `powered` follows `hasNeighborSignal`.
    fn neighbor_changed(
        &self,
        _level: &mut dyn mod_api::LevelTicksHost,
        event: &mut mod_api::NeighborChangedEvent,
    ) {
        self.kinetics.redstone_changed(
            event.dimension.key().id(),
            [event.pos.x, event.pos.y, event.pos.z],
        );
    }

    /// `CartAssemblerBlock.useItemOn`: another rail item swaps the rail it is built on.
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::UseItemOnEvent<'_>,
    ) -> Option<mod_api::InteractionResult> {
        let click = event.click;
        let stack = click.stack?;
        let held = crate::processing::items::item_id(&*host, stack);
        let new = rail_type_of_item(&held)?;
        let level = host.level(click.dimension.key().id())?;
        let old = level.block_property(&*host, click.pos, "rail_type")?;
        if old == new {
            return None;
        }
        let centre = [
            click.pos[0] as f64 + 0.5,
            click.pos[1] as f64 + 0.5,
            click.pos[2] as f64 + 0.5,
        ];
        level.play_sound(
            host,
            "minecraft:entity.item.pickup",
            centre,
            mod_api::SoundSource::Players,
            1.0,
            1.0,
        );
        crate::kinetics::world::set_property(host, level, click.pos, "rail_type", new);
        let creative = host
            .player(click.player)
            .and_then(|p| p.is_creative(&*host))
            .unwrap_or(false);
        if !creative {
            crate::processing::application::use_up(host, click.player, click.hand, stack);
            let previous = RAIL_TYPES.iter().find(|(t, _)| *t == old).map(|(_, i)| *i);
            if let Some(s) = previous.and_then(|i| crate::processing::items::stack_of(&*host, i, 1))
            {
                let _ = level.pop_resource(host, click.pos, s);
            }
        }
        Some(mod_api::InteractionResult::Success)
    }
}

/// The assembler's block entity: its movement mode (`ScrollValue`), set on its value box.
pub struct AssemblerEntity;

#[mod_api::horizon_part]
impl mod_api::BlockPart for AssemblerEntity {}

#[mod_api::horizon_part]
impl mod_api::BlockEntityPart for AssemblerEntity {
    fn block_entity_update_tag(
        &self,
        event: &mut mod_api::BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let mut tag = Compound::new();
        if let Some(v) = event
            .entity
            .nbt
            .get(&crate::kinetics::world::SCROLL_VALUE.into())
        {
            tag.insert(crate::kinetics::world::SCROLL_VALUE.into(), v.clone());
        }
        Some(tag)
    }
}

/// `CartAssemblerBlockItem.tryPlaceAssembler`: the assembler used on a straight rail (or a
/// controller rail) replaces it, built on that rail, pointing away from the player when the
/// player looks the positive way along it.
pub fn place_on_rail(
    host: &mut dyn ServerHost,
    click: &mod_api::BlockClick<'_>,
) -> Option<mod_api::InteractionResult> {
    let stack = click.stack?;
    if crate::processing::items::item_id(&*host, stack) != BLOCK {
        return None;
    }
    let level = host.level(click.dimension.key().id())?;
    let id = id_at(&*host, level, click.pos);
    let rail_type = rail_type_of_item(&id)?;
    let shape = level.block_property(&*host, click.pos, "shape")?;
    if shape != "east_west" && shape != "north_south" {
        return None;
    }
    let backwards = match level.block_property(&*host, click.pos, "backwards") {
        Some(b) => b == "true",
        None => {
            let look = host
                .player(click.player)
                .and_then(|p| p.entity().view_vector(&*host))
                .unwrap_or([0.0, 0.0, 1.0]);
            let v = if look[0].abs() > look[2].abs() {
                look[0]
            } else {
                look[2]
            };
            v > 0.0
        }
    };
    let state = host.block_state_id(&format!(
        "{BLOCK}[shape={shape},rail_type={rail_type},backwards={backwards}]"
    ))?;
    let _ = level.set_block(
        host,
        click.pos,
        state,
        mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS,
    );
    let centre = [
        click.pos[0] as f64 + 0.5,
        click.pos[1] as f64 + 0.5,
        click.pos[2] as f64 + 0.5,
    ];
    level.play_sound(
        host,
        "minecraft:block.stone.place",
        centre,
        mod_api::SoundSource::Blocks,
        1.0,
        1.0,
    );
    let creative = host
        .player(click.player)
        .and_then(|p| p.is_creative(&*host))
        .unwrap_or(false);
    if !creative {
        crate::processing::application::use_up(host, click.player, click.hand, stack);
    }
    Some(mod_api::InteractionResult::Success)
}

/// The client's answer to the same clicks (`isClientSide -> SUCCESS`).
pub fn client_answer(
    host: &dyn mod_api::ClientHost,
    click: &mod_api::BlockClick<'_>,
) -> Option<mod_api::InteractionResult> {
    let held = crate::processing::items::item_id(host, click.stack?);
    let level = host.level(click.dimension.key().id())?;
    let id = id_at(host, level, click.pos);
    if held == BLOCK && rail_type_of_item(&id).is_some() {
        let shape = level.block_property(host, click.pos, "shape")?;
        return (shape == "east_west" || shape == "north_south")
            .then_some(mod_api::InteractionResult::Success);
    }
    if id == BLOCK
        && let Some(t) = rail_type_of_item(&held)
        && level
            .block_property(host, click.pos, "rail_type")
            .as_deref()
            != Some(t)
    {
        return Some(mod_api::InteractionResult::Success);
    }
    None
}

/// The cart kinds a contraption can ride and the item each picks up as
/// (`MinecartContraptionItem.create`).
pub const CONTRAPTION_ITEMS: [(&str, &str); 3] = [
    ("minecraft:minecart", "create:minecart_contraption"),
    ("minecraft:furnace_minecart", "create:furnace_minecart_contraption"),
    ("minecraft:chest_minecart", "create:chest_minecart_contraption"),
];

/// The custom data key the item keeps its contraption under (`MINECRAFT_CONTRAPTION_DATA`).
const ITEM_DATA: &str = "create:contraption";

/// The cart contraption riding `cart`, if any.
fn riding(host: &mut dyn ServerHost, level: LevelRef, cart: EntityRef) -> Option<MovingStructureId> {
    let uuid = cart.uuid(host)?;
    host.level_structures(level).into_iter().find(|id| {
        host.structure_info(*id)
            .is_some_and(|i| i.kind == KIND && uuid_of(&i.data) == Some(uuid))
    })
}

/// Whether a wrench use on entity `entity` would pick a cart contraption up: the client's
/// answer (`isClientSide -> SUCCESS`) is a cart a structure is drawn on.
pub fn client_pickup_answer(
    host: &dyn mod_api::ClientHost,
    entity: i32,
    stack: Option<&ItemStack>,
) -> Option<mod_api::InteractionResult> {
    let held = crate::processing::items::item_id(host, stack?);
    if held != "create:wrench" {
        return None;
    }
    host.client_structures()
        .iter()
        .any(|s| {
            s.kind == KIND
                && matches!(s.data.get(&"HorizonVehicle".into()), Some(Tag::Int(v)) if *v == entity)
        })
        .then_some(mod_api::InteractionResult::Success)
}

/// `MinecartContraptionItem.wrenchCanBeUsedToPickUpMinecartContraptions`: a wrench used on a
/// plain, furnace or chest cart carrying a contraption takes both into a minecart contraption
/// item that keeps the contraption.
pub fn pick_up(
    host: &mut dyn ServerHost,
    dimension: &str,
    entity: i32,
    stack: Option<&ItemStack>,
) -> Option<mod_api::InteractionResult> {
    if crate::processing::items::item_id(&*host, stack?) != "create:wrench" {
        return None;
    }
    let level = host.level(dimension)?;
    let cart = host.entity(entity as u32)?;
    let kind = cart.kind(&*host)?.id(&*host);
    let item = CONTRAPTION_ITEMS.iter().find(|(k, _)| *k == kind)?.1;
    let sid = riding(host, level, cart)?;
    let info = host.structure_info(sid)?;
    let mut state = MOVING
        .lock()
        .unwrap()
        .as_mut()
        .and_then(|m| m.remove(&sid.raw()))
        .unwrap_or_default();
    // `contraption.stop`: the actors finish what they did.
    super::actors::stop(host, level, &mut state);
    let blocks = match host.remove_structure(sid) {
        Ok(b) => b,
        Err(_) => {
            MOVING.lock().unwrap().get_or_insert_with(HashMap::new).insert(sid.raw(), state);
            return None;
        }
    };
    let list: Vec<Tag> = blocks
        .iter()
        .filter_map(|b| {
            let mut c = Compound::new();
            c.insert("Pos".into(), Tag::IntArray(b.pos.to_vec().into()));
            c.insert("State".into(), Tag::String(host.block_state_string(b.state)?.as_str().into()));
            if let Some(nbt) = &b.nbt {
                c.insert("Nbt".into(), Tag::Compound(nbt.clone()));
            }
            Some(Tag::Compound(c))
        })
        .collect();
    let mut data = info.data.clone();
    for key in ["Cart", "HorizonVehicle", CACHED_MOTION] {
        data.remove(&key.into());
    }
    for key in [STRUCTURE, "HorizonPrev", "HorizonStalled", "HorizonMotion", "HorizonTime"] {
        state.remove(&key.into());
    }
    let mut tag = Compound::new();
    tag.insert("Blocks".into(), Tag::List(list.into()));
    tag.insert("Data".into(), Tag::Compound(data));
    tag.insert("State".into(), Tag::Compound(state));
    let mut out = crate::processing::items::stack_of(&*host, item, 1)?;
    let mut custom = Compound::new();
    custom.insert(ITEM_DATA.into(), Tag::Compound(tag));
    let _ = out.set_components([("minecraft:custom_data".into(), Tag::Compound(custom))].into());
    let at = cart.position(&*host).unwrap_or(info.pose.position);
    let _ = cart.discard(host);
    let player = host.players().acting_player();
    let given = player.is_some_and(|p| give(host, p, &out));
    if !given {
        let _ = level.pop_resource(host, at.map(|v| v.floor() as i32), out);
    }
    Some(mod_api::InteractionResult::Success)
}

/// `Inventory.placeItemBackInInventory`: the first empty slot of the 36.
fn give(host: &mut dyn ServerHost, player: mod_api::PlayerRef, stack: &ItemStack) -> bool {
    let uuid = player.uuid();
    for slot in 0..36 {
        let place = mod_api::ItemPlace::PlayerSlot { player: uuid, slot };
        if place.stack(host).is_some() {
            continue;
        }
        let ok = host.transaction(|host, tx| {
            let n = place.insert(host, tx, &mod_api::ItemResource::of(stack), stack.count());
            if n == stack.count() { Ok(()) } else { Err(()) }
        });
        if ok.is_ok() {
            return true;
        }
    }
    false
}

/// `MinecartContraptionItem.useOn`: the item used on a rail puts a cart there with the
/// contraption it keeps riding it, facing the way the player faces.
pub fn place_contraption(
    host: &mut dyn ServerHost,
    click: &mod_api::BlockClick<'_>,
) -> Option<mod_api::InteractionResult> {
    let stack = click.stack?;
    let held = crate::processing::items::item_id(&*host, stack);
    let kind = CONTRAPTION_ITEMS.iter().find(|(_, i)| *i == held)?.0;
    let level = host.level(click.dimension.key().id())?;
    if !in_rails(&*host, level, click.pos) {
        return Some(mod_api::InteractionResult::Fail);
    }
    let tag = match stack.components()?.as_nbt().get(&"minecraft:custom_data".into()) {
        Some(Tag::Compound(c)) => match c.get(&ITEM_DATA.into()) {
            Some(Tag::Compound(t)) => t.clone(),
            _ => return None,
        },
        _ => return None,
    };
    let blocks: Vec<mod_api::CarriedBlock> = match tag.get(&"Blocks".into()) {
        Some(Tag::List(l)) => l
            .iter()
            .filter_map(|t| {
                let Tag::Compound(c) = t else { return None };
                let pos = match c.get(&"Pos".into()) {
                    Some(Tag::IntArray(v)) if v.len() == 3 => [v[0], v[1], v[2]],
                    _ => return None,
                };
                let state = match c.get(&"State".into()) {
                    Some(Tag::String(s)) => host.block_state_id(&s.to_string_lossy())?,
                    _ => return None,
                };
                let nbt = match c.get(&"Nbt".into()) {
                    Some(Tag::Compound(n)) => Some(n.clone()),
                    _ => None,
                };
                Some(mod_api::CarriedBlock::new(pos, state, nbt))
            })
            .collect(),
        _ => return None,
    };
    let ascending = level
        .block_property(&*host, click.pos, "shape")
        .is_some_and(|s| s.starts_with("ascending"));
    let at = [
        click.pos[0] as f64 + 0.5,
        click.pos[1] as f64 + 0.0625 + if ascending { 0.5 } else { 0.0 },
        click.pos[2] as f64 + 0.5,
    ];
    let cart_id = host.summon(click.dimension.key().id(), kind, at, Compound::new())?;
    let cart = host.entity(cart_id)?;
    let uuid = cart.uuid(host)?;
    // `createAtYaw(player.getDirection().toYRot())`.
    let yaw = host
        .player(click.player)
        .and_then(|p| p.entity().rotation(&*host))
        .map_or(0.0, |r| r[0]);
    let facing = match ((yaw / 90.0).round() as i32).rem_euclid(4) {
        0 => Dir::South,
        1 => Dir::West,
        2 => Dir::North,
        _ => Dir::East,
    };
    let mut data = match tag.get(&"Data".into()) {
        Some(Tag::Compound(d)) => d.clone(),
        _ => Compound::new(),
    };
    data.insert("Cart".into(), uuid_tag(uuid));
    data.insert("Yaw".into(), f32_tag(y_rot(facing)));
    let assembly = StructureAssembly::new(click.pos, Vec::new(), [0.5, 0.0, 0.5])
        .with_kind(KIND)
        .with_data(data);
    let Ok(id) = host.restore_structure(level, &assembly, &blocks) else {
        let _ = cart.discard(host);
        return Some(mod_api::InteractionResult::Fail);
    };
    let _ = host.set_structure_vehicle(id, Some(cart));
    let mut state = match tag.get(&"State".into()) {
        Some(Tag::Compound(s)) => s.clone(),
        _ => Compound::new(),
    };
    state.insert(STRUCTURE.into(), Tag::Long(id.raw() as i64));
    state.insert("Yaw".into(), f32_tag(y_rot(facing)));
    MOVING.lock().unwrap().get_or_insert_with(HashMap::new).insert(id.raw(), state);
    let creative = host
        .player(click.player)
        .and_then(|p| p.is_creative(&*host))
        .unwrap_or(false);
    if !creative {
        crate::processing::application::use_up(host, click.player, click.hand, stack);
    }
    Some(mod_api::InteractionResult::Success)
}

/// The client's answer to the item used on a rail.
pub fn client_place_answer(
    host: &dyn mod_api::ClientHost,
    click: &mod_api::BlockClick<'_>,
) -> Option<mod_api::InteractionResult> {
    let held = crate::processing::items::item_id(host, click.stack?);
    CONTRAPTION_ITEMS.iter().find(|(_, i)| *i == held)?;
    let level = host.level(click.dimension.key().id())?;
    in_rails(host, level, click.pos).then_some(mod_api::InteractionResult::Success)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rail_types_act_as_create_says() {
        assert_eq!(
            action("powered_rail", true, false),
            Action::AssembleAccelerate
        );
        assert_eq!(
            action("powered_rail", false, true),
            Action::DisassembleBrake
        );
        assert_eq!(action("regular", true, false), Action::Assemble);
        assert_eq!(action("regular", false, false), Action::Disassemble);
        assert_eq!(action("activator_rail", false, true), Action::Pass);
        assert_eq!(action("detector_rail", false, true), Action::Disassemble);
        assert_eq!(
            action("controller_rail", true, false),
            Action::AssembleAccelerateDirectional
        );
    }

    #[test]
    fn a_contraption_faces_the_way_its_cart_runs() {
        // Moving west, an east-west assembler's contraption keeps its turn (90 is west).
        assert_eq!(yaw_from_vector([-1.0, 0.0, 0.0]) % 360.0, 90.0);
        assert_eq!(yaw_from_vector([1.0, 0.0, 0.0]), 270.0);
        assert_eq!(shortest_angle_diff(350.0, 10.0), 20.0);
        assert_eq!(shortest_angle_diff_hint(0.0, 180.0, -1.0), -180.0);
    }
}
