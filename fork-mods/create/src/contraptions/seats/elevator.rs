//! The elevator (`contraptions/elevator/*`): `ElevatorPulleyBlockEntity`, `ElevatorContraption`,
//! `ElevatorColumn`, `ElevatorContactBlock`(`Entity`), `ElevatorContactScreen`,
//! `ElevatorControlsHandler` and the elevator half of `ContraptionControlsMovement`.
//!
//! A click on a turning elevator pulley takes the cabin below it (whatever stands under its
//! empty column, searched as a rope pulley's load) when the cabin carries exactly one sideways
//! redstone contact. The contact names the cabin's column: the block in front of it, with the
//! side it faces. Every redstone contact in that column that faces the cabin becomes an elevator
//! contact, a floor. The cabin then goes to the column's target floor at a speed set by the
//! pulley's rotation (accelerating and braking, `getMovementSpeed`), settles on it and lights its
//! contact. A redstone pulse on a contact, or a floor picked by scrolling on the cabin's
//! contraption controls and clicked, makes that floor the target. Another click on the pulley
//! puts the cabin down where it is.
//!
//! The column (`ElevatorColumn`) is kept per level in memory, built by its contacts' block
//! entities as they tick (`initialize`); its target and whether a cabin runs in it are saved in
//! each contact's data (`ColumnTarget`, `ColumnActive`). The cabin is a moving structure of kind
//! `create:elevator`; its data holds the column, the contact's height in the cabin, the floors
//! (`Names`, from the contacts: height, short and long name) and the target height for clients.
//!
//! Sliding doors on the cabin open at its floor and close on the way (`elevator_doors`).
//!
//! Not ported: mirrored pulleys beside the first, the contacts' door control setting (they
//! read `DoorControl` from their data, `ALL` when unset), display links, the belt's scrolling
//! texture.

use std::sync::{Mutex, OnceLock};

use mod_api::client::widgets::{Outcome, TextField, WidgetId, Widgets};
use mod_api::{
    BlockEntityPart, BlockPart, BlockUpdateFlags, ClientHost, Compound, Flow, Host, InteractionResult, LevelRef,
    MovingStructureId, PayloadCodec, PayloadId, PlayerRef, Registrar, RegistrationContext, ServerHost,
    StructureAssembly, StructurePose, Tag, Text, ToServer, VarInt,
};

use crate::features::KineticBlock;
use crate::kinetics::geometry::{Axis, Dir};
use crate::kinetics::kinds::{Desc, Look};
use crate::kinetics::world::{SPEED, bool_tag, f32_tag, get_bool, get_f32, get_i32};
use crate::redstone::state;

pub const KIND: &str = "create:elevator";
const PULLEY: &str = "create:elevator_pulley";
const CONTACT: &str = "create:elevator_contact";
const REDSTONE_CONTACT: &str = "create:redstone_contact";

// The pulley's block entity. `Running` is the rope pulley's key, which its look draws a rope for:
// the elevator keeps its own.
const RUNNING: &str = "HorizonElevatorRunning";
const OFFSET: &str = "Offset";
const INITIAL: &str = "InitialOffset";
/// `prevSpeed`: the last tick's movement.
const MOVED: &str = "HorizonMoved";
const ARRIVED: &str = "HorizonArrived";
/// `assembleNextTick`.
const ASSEMBLE: &str = "HorizonAssemble";
/// Game time of the next `lazyTick`.
const LAZY: &str = "HorizonLazy";

// The cabin's structure data.
const COLUMN: &str = "Column";
const CONTACT_Y: &str = "ContactY";
const MAX_Y: &str = "MaxContactY";
const MIN_Y: &str = "MinContactY";
const NAMES: &str = "Names";
const NAMES_VERSION: &str = "HorizonNamesVersion";
/// `clientYTarget`: the target floor's height.
const TARGET: &str = "HorizonTarget";

// A contact's block entity.
const SHORT: &str = "ShortName";
const LONG: &str = "LongName";
const COLUMN_TARGET: &str = "ColumnTarget";
const COLUMN_ACTIVE: &str = "ColumnActive";
const FLOOR: &str = "LastReportedCurrentFloor";

/// `kinetics.maxRopeLength`.
const MAX_ROPE: i32 = 384;

// --- The column. ---

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Coords {
    x: i32,
    z: i32,
    side: Dir,
}

impl Coords {
    fn tag(self) -> Tag {
        let mut c = Compound::new();
        c.insert("X".into(), Tag::Int(self.x));
        c.insert("Z".into(), Tag::Int(self.z));
        c.insert("Side".into(), Tag::String(self.side.name().to_uppercase().as_str().into()));
        Tag::Compound(c)
    }

    fn read(data: &Compound) -> Option<Coords> {
        let Some(Tag::Compound(c)) = data.get(&COLUMN.into()) else {
            return None;
        };
        let side = match c.get(&"Side".into()) {
            Some(Tag::String(s)) => Dir::parse(&s.to_string_lossy().to_lowercase())?,
            _ => return None,
        };
        Some(Coords { x: get_i32(c, "X"), z: get_i32(c, "Z"), side })
    }

    fn at(self, y: i32) -> [i32; 3] {
        [self.x, y, self.z]
    }
}

#[derive(Default)]
struct Column {
    /// The contacts' heights, lowest first.
    contacts: Vec<i32>,
    target: i32,
    target_available: bool,
    active: bool,
    names_version: i32,
}

/// The loaded columns by level (`LOADED_COLUMNS`).
static COLUMNS: Mutex<Vec<(String, Coords, Column)>> = Mutex::new(Vec::new());

fn with_column<R>(dim: &str, c: Coords, create: bool, f: impl FnOnce(&mut Column) -> R) -> Option<R> {
    let mut all = COLUMNS.lock().unwrap();
    let i = match all.iter().position(|e| e.0 == dim && e.1 == c) {
        Some(i) => i,
        None if create => {
            all.push((dim.to_owned(), c, Column::default()));
            all.len() - 1
        }
        None => return None,
    };
    let out = f(&mut all[i].2);
    // `checkEmpty`.
    if all[i].2.contacts.is_empty() && !all[i].2.active {
        all.remove(i);
    }
    Some(out)
}

/// Contacts whose block entity joined its column, by level.
static REGISTERED: Mutex<Vec<(String, [i32; 3], Coords)>> = Mutex::new(Vec::new());
/// Work for the level tick, which may change blocks and other block entities: contacts whose
/// neighbours changed, contacts to name, columns to save, activations due (`scheduleTick`).
static NEIGHBOURS: Mutex<Vec<(String, [i32; 3])>> = Mutex::new(Vec::new());
static NAME_INIT: Mutex<Vec<(String, Coords)>> = Mutex::new(Vec::new());
static DIRTY: Mutex<Vec<(String, Coords)>> = Mutex::new(Vec::new());
/// (level, contact, game time due, `activateBlock`).
static ACTIVATIONS: Mutex<Vec<(String, [i32; 3], i64, bool)>> = Mutex::new(Vec::new());
/// Floors picked on carried controls, by player and structure (the selection Create keeps on
/// the client and sends with the click).
static PICKED: Mutex<Vec<(u128, u64, i32)>> = Mutex::new(Vec::new());

fn contact_coords(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<Coords> {
    let id = crate::contraptions::id_at(host, level, pos);
    if id != CONTACT && id != REDSTONE_CONTACT {
        return None;
    }
    let side = level.block_property(host, pos, "facing").and_then(|f| Dir::parse(&f))?;
    Some(Coords { x: pos[0], z: pos[2], side })
}

fn mark_dirty(dim: &str, c: Coords) {
    DIRTY.lock().unwrap().push((dim.to_owned(), c));
}

fn schedule(dim: &str, pos: [i32; 3], now: i64, activate: bool) {
    let mut a = ACTIVATIONS.lock().unwrap();
    if let Some(e) = a.iter_mut().find(|e| e.0 == dim && e.1 == pos) {
        e.3 |= activate;
        return;
    }
    a.push((dim.to_owned(), pos, now + 1, activate));
}

// --- The contact block. ---

struct ContactPart;
struct ContactEntity;

#[mod_api::horizon_part]
impl BlockPart for ContactPart {
    fn is_signal_source(&self, level: &dyn mod_api::LevelHost, event: &mut mod_api::IsSignalSourceEvent) {
        event.source = state::lprop(level, event.state, "powering").as_deref() == Some("true");
    }

    /// `getSignal`: 15 while powering, but not into its partner contact.
    fn block_signal(&self, level: &dyn mod_api::LevelHost, event: &mut mod_api::BlockSignalEvent) {
        let facing = state::lprop(level, event.state, "facing").as_deref().and_then(Dir::parse).unwrap_or(Dir::Up);
        let powering = state::lprop(level, event.state, "powering").as_deref() == Some("true");
        let face = Dir::from_offset(crate::fluids::dir_vec(event.face)).unwrap_or(Dir::Up);
        event.signal = if !event.direct && powering && face != facing { 15 } else { 0 };
    }

    fn should_check_weak_power(&self, _level: &dyn mod_api::LevelHost, event: &mut mod_api::ShouldCheckWeakPowerEvent) {
        event.check = false;
    }

    fn should_redstone_wire_connect_to(
        &self,
        level: &dyn mod_api::LevelHost,
        event: &mut mod_api::ShouldRedstoneWireConnectToEvent,
    ) {
        let facing = state::lprop(level, event.state, "facing").as_deref().and_then(Dir::parse).unwrap_or(Dir::Up);
        event.connected = event
            .direction
            .is_some_and(|d| Some(facing) != Dir::from_offset(crate::fluids::dir_vec(d)).map(Dir::opposite));
    }

    fn neighbor_changed(&self, _level: &mut dyn mod_api::LevelTicksHost, event: &mut mod_api::NeighborChangedEvent) {
        let p = event.pos;
        NEIGHBOURS.lock().unwrap().push((event.dimension.key().id().to_owned(), [p.x, p.y, p.z]));
    }
}

#[mod_api::horizon_part]
impl BlockPart for ContactEntity {}

#[mod_api::horizon_part]
impl BlockEntityPart for ContactEntity {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut mod_api::BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    /// `initialize`: the contact joins its column (taking the target it saved), and one without a
    /// name gets one (`deferNameGenerator`).
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut mod_api::BlockEntityTickEvent<'_>) {
        *event.reply = mod_api::BlockEntityTickReply::Unchanged;
        let dim = host.dimension().to_owned();
        let pos = event.pos;
        if REGISTERED.lock().unwrap().iter().any(|e| e.0 == dim && e.1 == pos) {
            return;
        }
        let Some(level) = host.level(&dim) else {
            return;
        };
        let Some(c) = contact_coords(&*host, level, pos) else {
            return;
        };
        REGISTERED.lock().unwrap().push((dim.clone(), pos, c));
        let nbt = &event.entity.nbt;
        let saved = nbt.contains_key(&COLUMN_TARGET.into()).then(|| get_i32(nbt, COLUMN_TARGET));
        with_column(&dim, c, true, |col| {
            if !col.contacts.contains(&pos[1]) {
                let i = col.contacts.iter().take_while(|y| **y <= pos[1]).count();
                col.contacts.insert(i, pos[1]);
                col.names_version += 1;
            }
            if let Some(t) = saved {
                col.target = t;
                col.target_available = true;
            }
        });
        if string(nbt, SHORT).trim().is_empty() {
            NAME_INIT.lock().unwrap().push((dim, c));
        }
    }

    fn block_entity_update_tag(&self, event: &mut mod_api::BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let mut tag = Compound::new();
        for k in [SHORT, LONG, FLOOR] {
            if let Some(v) = event.entity.nbt.get(&k.into()) {
                tag.insert(k.into(), v.clone());
            }
        }
        Some(tag)
    }
}

fn string(nbt: &Compound, key: &str) -> String {
    match nbt.get(&key.into()) {
        Some(Tag::String(s)) => s.to_string_lossy(),
        _ => String::new(),
    }
}

fn names_of(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<(String, String)> {
    let nbt = crate::kinetics::world::block_data(host, level, pos)?;
    Some((string(&nbt, SHORT), string(&nbt, LONG)))
}

/// `updateName`: the contact's names, its column told.
fn set_names(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], short: &str, long: &str) {
    let Some(be) = host.block_entity(level, pos) else {
        return;
    };
    let mut c = Compound::new();
    c.insert(SHORT.into(), Tag::String(short.into()));
    c.insert(LONG.into(), Tag::String(long.into()));
    let _ = be.merge_data(host, c);
    crate::features::shared().kinetics.sync(level.dimension_id(), pos);
    if let Some(c) = contact_coords(&*host, level, pos) {
        with_column(level.dimension_id(), c, false, |col| col.names_version += 1);
    }
}

/// `ElevatorColumn.initNames`: unnamed floors are numbered on from the named ones below them.
fn init_names(host: &mut dyn ServerHost, level: LevelRef, c: Coords) {
    let Some(contacts) = with_column(level.dimension_id(), c, false, |col| col.contacts.clone()) else {
        return;
    };
    let mut names: Vec<Option<(String, String)>> = contacts.iter().map(|y| names_of(&*host, level, c.at(*y))).collect();
    let mut prev: Option<i32> = None;
    for i in 0..contacts.len() {
        let Some((short, long)) = names[i].clone() else {
            continue;
        };
        let mut current: Option<i32> = None;
        if !short.trim().is_empty() {
            current = short.parse::<i32>().ok();
            if current.is_none() {
                continue;
            }
        }
        if let Some(p) = prev {
            current = Some(p + 1);
        }
        let mut next: Option<i32> = None;
        for j in i + 1..contacts.len() {
            let Some((peek, peek_long)) = names[j].clone() else {
                continue;
            };
            if let Ok(v) = peek.parse::<i32>() {
                if current.is_some_and(|cur| cur >= v) {
                    names[j] = Some((String::new(), peek_long.clone()));
                    set_names(host, level, c.at(contacts[j]), "", &peek_long);
                } else {
                    next = Some(v);
                }
                break;
            }
        }
        let value = current.unwrap_or(next.map_or(0, |n| n - 1));
        let text = value.to_string();
        names[i] = Some((text.clone(), long.clone()));
        set_names(host, level, c.at(contacts[i]), &text, &long);
        prev = Some(value);
    }
}

/// `ElevatorContactBlock.neighborChanged` and `updateShape`.
fn contact_neighbour_changed(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], now: i64) {
    if crate::contraptions::id_at(&*host, level, pos) != CONTACT {
        return;
    }
    let Some(s) = level.block_state(&*host, pos) else {
        return;
    };
    let facing = state::prop(&*host, s, "facing").and_then(|f| Dir::parse(&f)).unwrap_or(Dir::South);
    let powering = state::prop(&*host, s, "powering").as_deref() == Some("true");
    if crate::redstone::logic::contact::has_valid_contact(&*host, level, pos, facing) != powering {
        schedule(level.dimension_id(), pos, now, false);
    }
    let powered = state::prop(&*host, s, "powered").as_deref() == Some("true");
    let signal = level.has_neighbor_signal(&*host, pos);
    if powered == signal {
        return;
    }
    let Some(new) = state::with_bool(&*host, s, "powered", signal) else {
        return;
    };
    let _ = level.set_block(host, pos, new, BlockUpdateFlags::CLIENTS);
    let calling = state::prop(&*host, s, "calling").as_deref() == Some("true");
    if signal && !calling {
        call_to(host, level, pos, true, now);
    }
}

/// `callToContactAndUpdate`: the contact at `pos` becomes its column's target; the others stop
/// calling and check their light.
fn call_to(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], powered: bool, now: i64) {
    let Some(c) = contact_coords(&*host, level, pos) else {
        return;
    };
    let dim = level.dimension_id().to_owned();
    let contacts = with_column(&dim, c, true, |col| col.contacts.clone()).unwrap_or_default();
    for y in contacts {
        let other = c.at(y);
        if other == pos || crate::contraptions::id_at(&*host, level, other) != CONTACT {
            continue;
        }
        if let Some(s) = level.block_state(&*host, other)
            && let Some(new) = state::with_bool(&*host, s, "calling", false)
        {
            let _ = level.set_block(host, other, new, BlockUpdateFlags::CLIENTS);
        }
        schedule(&dim, other, now, false);
    }
    if let Some(mut s) = level.block_state(&*host, pos) {
        if powered && let Some(p) = state::with_bool(&*host, s, "powered", true) {
            s = p;
        }
        if let Some(new) = state::with_bool(&*host, s, "calling", true) {
            let _ = level.set_block(host, pos, new, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
        }
    }
    with_column(&dim, c, true, |col| {
        col.target = pos[1];
        col.target_available = true;
    });
    mark_dirty(&dim, c);
}

/// `ElevatorContactBlock.tick`: lit while a cabin stopped there (`activateBlock`) or a contact
/// faces it.
fn activate(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], flag: bool) {
    if crate::contraptions::id_at(&*host, level, pos) != CONTACT {
        return;
    }
    let Some(s) = level.block_state(&*host, pos) else {
        return;
    };
    let facing = state::prop(&*host, s, "facing").and_then(|f| Dir::parse(&f)).unwrap_or(Dir::South);
    let was = state::prop(&*host, s, "powering").as_deref() == Some("true");
    let should = flag || crate::redstone::logic::contact::has_valid_contact(&*host, level, pos, facing);
    if (was || should)
        && was != should
        && let Some(new) = state::with_bool(&*host, s, "powering", should)
    {
        let _ = level.set_block(host, pos, new, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
    }
}

/// `ElevatorColumn.gatherAll`: every contact of the column becomes an elevator contact.
fn gather_all(host: &mut dyn ServerHost, level: LevelRef, c: Coords, min_y: i32, max_y: i32) {
    for y in min_y..max_y {
        let pos = c.at(y);
        if contact_coords(&*host, level, pos) != Some(c) {
            continue;
        }
        if crate::contraptions::id_at(&*host, level, pos) == CONTACT {
            continue;
        }
        let Some(s) = level.block_state(&*host, pos) else {
            continue;
        };
        let powered = state::prop(&*host, s, "powered").unwrap_or_else(|| "false".into());
        let id = format!("{CONTACT}[facing={},powered={powered}]", c.side.name());
        if let Some(new) = host.block_state_id(&id) {
            let _ = level.set_block(host, pos, new, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
        }
    }
}

/// The contacts' names in a column, lowest first (`compileNamesList`).
fn names_list(host: &dyn Host, level: LevelRef, c: Coords) -> Vec<(i32, String, String)> {
    let contacts = with_column(level.dimension_id(), c, false, |col| col.contacts.clone()).unwrap_or_default();
    contacts
        .into_iter()
        .filter_map(|y| names_of(host, level, c.at(y)).map(|(s, l)| (y, s, l)))
        .collect()
}

pub fn register(registrar: &mut dyn Registrar, _context: &RegistrationContext) {
    let ty = registrar.block_entity_type("elevator_contact").blocks(&["elevator_contact"]).build();
    let attached = registrar.block_entity_part(&ty, ContactEntity);
    debug_assert!(attached.is_ok(), "elevator_contact: {attached:?}");
    let key = registrar.block_key(CONTACT);
    registrar.block_part(key, ContactPart);
    let mut payloads = registrar.payload_handlers();
    let mut view = payloads.registrar("1");
    let edit = view.play_to_server_typed::<Edit>(PayloadId("create:elevator_contact_edit".into()), |edit, cx| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
        apply_edit(host, player, &edit);
        Ok(())
    });
    let _ = SEND_EDIT.set(edit);
    let pick = view.play_to_server_typed::<Pick>(PayloadId("create:elevator_pick_floor".into()), |pick, cx| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        let uuid = player.uuid();
        let mut p = PICKED.lock().unwrap();
        p.retain(|e| !(e.0 == uuid && e.1 == pick.structure as u64));
        p.push((uuid, pick.structure as u64, pick.y.0));
        Ok(())
    });
    let _ = SEND_PICK.set(pick);
}

/// The contact screen's names (`ElevatorContactEditPacket`).
#[derive(Debug, Clone, PayloadCodec)]
pub struct Edit {
    pub x: VarInt,
    pub y: VarInt,
    pub z: VarInt,
    pub short: String,
    pub long: String,
}

/// The floor picked on carried controls (sent as it changes; the click on the controls goes
/// through the structure click).
#[derive(Debug, Clone, PayloadCodec)]
pub struct Pick {
    pub structure: i64,
    pub y: VarInt,
}

static SEND_EDIT: OnceLock<ToServer<Edit>> = OnceLock::new();
static SEND_PICK: OnceLock<ToServer<Pick>> = OnceLock::new();

fn apply_edit(host: &mut dyn ServerHost, player: PlayerRef, edit: &Edit) {
    let dim = host.dimension().to_owned();
    let Some(level) = host.level(&dim) else {
        return;
    };
    let pos = [edit.x.0, edit.y.0, edit.z.0];
    if crate::contraptions::id_at(&*host, level, pos) != CONTACT {
        return;
    }
    let near = player.entity().position(&*host).is_some_and(|p| {
        let d = [p[0] - pos[0] as f64 - 0.5, p[1] - pos[1] as f64 - 0.5, p[2] - pos[2] as f64 - 0.5];
        d[0] * d[0] + d[1] * d[1] + d[2] * d[2] < 64.0 * 64.0
    });
    if !near {
        return;
    }
    let short: String = edit.short.chars().take(4).collect();
    let long: String = edit.long.chars().take(30).collect();
    set_names(host, level, pos, &short, &long);
}

/// The server's level tick: queued contact work, columns saved to their contacts.
pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef) {
    let dim = level.dimension_id().to_owned();
    let now = level.game_time(&*host).unwrap_or(0);
    let mine = take_mine(&NEIGHBOURS, &dim);
    for pos in mine {
        contact_neighbour_changed(host, level, pos, now);
    }
    let due: Vec<([i32; 3], bool)> = {
        let mut a = ACTIVATIONS.lock().unwrap();
        let mut out = Vec::new();
        a.retain(|e| {
            if e.0 == dim && e.2 <= now {
                out.push((e.1, e.3));
                false
            } else {
                true
            }
        });
        out
    };
    for (pos, flag) in due {
        activate(host, level, pos, flag);
    }
    let names = take_mine(&NAME_INIT, &dim);
    for c in names {
        init_names(host, level, c);
    }
    // Contacts gone from the level leave their column (`invalidate`).
    if now % 10 == 0 {
        let gone: Vec<([i32; 3], Coords)> = REGISTERED
            .lock()
            .unwrap()
            .iter()
            .filter(|e| e.0 == dim)
            .filter(|e| level.is_loaded(&*host, e.1) && contact_coords(&*host, level, e.1) != Some(e.2))
            .map(|e| (e.1, e.2))
            .collect();
        for (pos, c) in gone {
            REGISTERED.lock().unwrap().retain(|e| !(e.0 == dim && e.1 == pos));
            with_column(&dim, c, false, |col| {
                col.contacts.retain(|y| *y != pos[1]);
                col.names_version += 1;
            });
        }
    }
    let dirty = take_mine(&DIRTY, &dim);
    for c in dirty {
        let Some((contacts, target, active)) = with_column(&dim, c, false, |col| (col.contacts.clone(), col.target, col.active)) else {
            continue;
        };
        for y in contacts {
            let Some(be) = host.block_entity(level, c.at(y)) else {
                continue;
            };
            let mut t = Compound::new();
            t.insert(COLUMN_TARGET.into(), Tag::Int(target));
            t.insert(COLUMN_ACTIVE.into(), bool_tag(active));
            let _ = be.merge_data(host, t);
        }
    }
}

fn take_mine<T: Clone>(queue: &Mutex<Vec<(String, T)>>, dim: &str) -> Vec<T> {
    let mut q = queue.lock().unwrap();
    let mut out = Vec::new();
    q.retain(|e| {
        if e.0 == dim {
            out.push(e.1.clone());
            false
        } else {
            true
        }
    });
    out
}

// --- The pulley. ---

pub static KINETIC: &[KineticBlock] = &[KineticBlock {
    path: "elevator_pulley",
    describe,
    ticks: true,
    tick: Some(pulley_tick),
    sync: &[RUNNING, OFFSET, MOVED],
    draw: Some(draw_pulley),
}];

/// `ElevatorPulleyBlock.getRotationAxis`: across its facing, with shafts both ways. The rope
/// pulley's look draws the shaft (and no rope: the elevator doesn't set `Running`).
fn describe(prop: &dyn Fn(&str) -> Option<String>) -> Option<Desc> {
    let facing = Dir::parse(&prop("facing")?)?;
    let axis = match facing.axis() {
        Axis::X => Axis::Z,
        _ => Axis::X,
    };
    Some(Desc {
        impact: 4.0,
        look: Look::Pulley,
        ..Desc::new(axis, Dir::of(axis, true).bit() | Dir::of(axis, false).bit())
    })
}

/// `getExtensionRange`.
fn range(pos: [i32; 3], min_y: i32) -> i32 {
    ((pos[1] - 1) - min_y).clamp(0, MAX_ROPE)
}

fn min_build_y(level: LevelRef) -> i32 {
    if level.dimension_id() == "minecraft:overworld" { -64 } else { 0 }
}

/// A click on the pulley (`ElevatorPulleyBlock.useItemOn` → `clicked`): put together or down
/// next tick.
fn pulley_clicked(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    let Some(be) = host.block_entity(level, pos) else {
        return;
    };
    let mut c = Compound::new();
    c.insert(ASSEMBLE.into(), bool_tag(true));
    let _ = be.merge_data(host, c);
}

fn structure_of(nbt: &Compound) -> Option<MovingStructureId> {
    crate::contraptions::structure_id(nbt)
}

fn pulley_tick(host: &mut dyn ServerHost, event: &mut mod_api::BlockEntityTickEvent<'_>) {
    let dim = host.dimension().to_owned();
    let Some(level) = host.level(&dim) else {
        return;
    };
    let pos = event.pos;
    let nbt = &mut event.entity.nbt;
    let before = nbt.clone();
    let speed = get_f32(nbt, SPEED);
    let now = level.game_time(&*host).unwrap_or(0);
    let mut sync = false;
    if get_bool(nbt, ASSEMBLE) {
        nbt.remove(&ASSEMBLE.into());
        if get_bool(nbt, RUNNING) {
            disassemble(host, level, pos, nbt);
        } else if speed != 0.0 {
            assemble(host, level, pos, nbt, speed);
        }
        sync = true;
    } else if get_bool(nbt, RUNNING) {
        sync = run(host, level, pos, nbt, speed, now);
    }
    if sync {
        crate::features::shared().kinetics.sync(&dim, pos);
    }
    if *nbt == before {
        *event.reply = mod_api::BlockEntityTickReply::Unchanged;
    }
}

/// The cabin's floors and target as its structure data has them.
struct Cabin {
    id: MovingStructureId,
    column: Coords,
    contact_y: i32,
    min_y: i32,
    max_y: i32,
}

fn cabin(host: &dyn ServerHost, nbt: &Compound) -> Option<(Cabin, mod_api::MovingStructureInfo)> {
    let id = structure_of(nbt)?;
    let info = host.structure_info(id)?;
    let column = Coords::read(&info.data)?;
    Some((
        Cabin {
            id,
            column,
            contact_y: get_i32(&info.data, CONTACT_Y),
            min_y: get_i32(&info.data, MIN_Y),
            max_y: get_i32(&info.data, MAX_Y),
        },
        info,
    ))
}

/// `getCurrentTargetY`: the column's target, when the cabin can reach it.
fn current_target(dim: &str, c: &Cabin) -> Option<i32> {
    let t = with_column(dim, c.column, false, |col| col.target_available.then_some(col.target)).flatten()?;
    (t >= c.min_y && t <= c.max_y).then_some(t)
}

/// One tick of a running elevator (`LinearActuatorBlockEntity.tick` with the elevator's
/// `getMovementSpeed`, `tick` and `lazyTick`). True when clients need the new offset.
fn run(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], nbt: &mut Compound, speed: f32, now: i64) -> bool {
    let dim = level.dimension_id().to_owned();
    let Some((cab, info)) = cabin(&*host, nbt) else {
        // The cabin is gone (`movedContraption` dead).
        nbt.insert(RUNNING.into(), bool_tag(false));
        nbt.remove(&crate::contraptions::STRUCTURE.into());
        return true;
    };
    // `attach`: a running cabin keeps its column active (after a reload too).
    let was_active = with_column(&dim, cab.column, true, |col| std::mem::replace(&mut col.active, true)).unwrap_or(false);
    if !was_active {
        mark_dirty(&dim, cab.column);
    }
    let stalled = crate::contraptions::actors::tick(
        host,
        level,
        nbt,
        crate::contraptions::actors::Drive { bearing: None, mounted: false },
    );
    let mut offset = get_f32(nbt, OFFSET);
    let target = current_target(&dim, &cab);
    let target_offset = match target {
        Some(t) => pos[1] - t + cab.contact_y - 1,
        None => offset as i32,
    };
    // Clients draw the target floor on the controls (`clientYTarget`).
    let client_target = pos[1] - target_offset + cab.contact_y - 1;
    let mut data = info.data.clone();
    let mut data_changed = false;
    if get_i32(&data, TARGET) != client_target || !data.contains_key(&TARGET.into()) {
        data.insert(TARGET.into(), Tag::Int(client_target));
        data_changed = true;
    }
    // `tickStorage`: the floors' names, every 10 ticks when they changed.
    if now % 10 == 0 {
        let version = with_column(&dim, cab.column, false, |col| col.names_version).unwrap_or(-1);
        if version != get_i32(&data, NAMES_VERSION) || !data.contains_key(&NAMES.into()) {
            let list = names_list(&*host, level, cab.column);
            data.insert(NAMES.into(), names_tag(&list));
            data.insert(NAMES_VERSION.into(), Tag::Int(version));
            data_changed = true;
        }
    }
    if data_changed {
        let _ = host.set_structure_data(cab.id, data);
    }
    // `getMovementSpeed`.
    let prev = get_f32(nbt, MOVED);
    let diff = target_offset as f32 - offset;
    let limit = (speed * 2.0 / 512.0).clamp(-1.99, 1.99).abs();
    let acc = 0.0075 + (0.0175 - 0.0075) * limit;
    let brake = (2.0 * diff.abs() * acc).sqrt();
    let mut m = diff.clamp(-limit, limit);
    m = m.clamp(prev - acc, prev + acc);
    m = m.clamp(-brake, brake);
    let arrived = diff.abs() < 0.5;
    let was_arrived = get_bool(nbt, ARRIVED);
    // `SlidingDoorMovementBehaviour.shouldOpen`: standing (and not stalled) or arrived, with
    // the target floor's contact deciding the sides.
    let can_open = (m.abs() < 0.0078125 && !stalled) || arrived;
    let mode = target.filter(|_| can_open).map(|t| super::elevator_doors::contact_mode(&*host, level, cab.column.at(t)));
    super::elevator_doors::tick(host, level, cab.id, mode.as_deref());
    nbt.insert(MOVED.into(), f32_tag(m));
    nbt.insert(ARRIVED.into(), bool_tag(arrived));
    if !stalled {
        offset += m;
    }
    let r = range(pos, min_build_y(level));
    offset = offset.clamp(0.0, r as f32);
    if arrived {
        // `tick`: settle on the floor; arriving lights its contact.
        let floor_y = target.unwrap_or_else(|| {
            let y = pos[1] as f32 - 1.0 - offset;
            (0.5 + y).floor() as i32 + cab.contact_y
        });
        if !was_arrived {
            trigger_contact(host, level, &cab, floor_y, now);
            crate::fx::play(
                host,
                level,
                crate::fx::sounds::CONTRAPTION_DISASSEMBLE,
                [pos[0] as f64 + 0.5, pos[1] as f64 - offset as f64 + 0.5, pos[2] as f64 + 0.5],
                0.75,
                0.8,
            );
        }
        let settled = (pos[1] - 1 - (floor_y - cab.contact_y)) as f32;
        let mut d = settled - offset;
        if d.abs() > 1.0 / 128.0 {
            d *= 0.25;
        }
        offset += d;
    }
    // `lazyTick`.
    if now >= get_i32(nbt, LAZY) as i64 && arrived {
        nbt.insert(LAZY.into(), Tag::Int((now + 10) as i32));
        if target_offset == offset as i32 {
            let y = pos[1] as f32 - 1.0 - offset;
            trigger_contact(host, level, &cab, (0.5 + y).floor() as i32 + cab.contact_y, now);
        }
    }
    let moved = offset != get_f32(nbt, OFFSET);
    nbt.insert(OFFSET.into(), f32_tag(offset));
    if moved {
        pose(host, nbt, offset);
    }
    moved || !was_arrived && arrived
}

fn names_tag(list: &[(i32, String, String)]) -> Tag {
    Tag::List(
        list.iter()
            .map(|(y, s, l)| {
                let mut c = Compound::new();
                c.insert("Y".into(), Tag::Int(*y));
                c.insert("Short".into(), Tag::String(s.as_str().into()));
                c.insert("Long".into(), Tag::String(l.as_str().into()));
                Tag::Compound(c)
            })
            .collect::<Vec<_>>()
            .into(),
    )
}

/// The floors in a cabin's structure data: height, short name, long name.
fn names_in(data: &Compound) -> Vec<(i32, String, String)> {
    let Some(Tag::List(l)) = data.get(&NAMES.into()) else {
        return Vec::new();
    };
    l.iter()
        .filter_map(|t| match t {
            Tag::Compound(c) => Some((get_i32(c, "Y"), string(c, "Short"), string(c, "Long"))),
            _ => None,
        })
        .collect()
}

/// `triggerContact`: the contact at `y` lights (`activateBlock`) unless it already does.
fn trigger_contact(host: &mut dyn ServerHost, level: LevelRef, cab: &Cabin, y: i32, now: i64) {
    let pos = cab.column.at(y);
    if !level.is_loaded(&*host, pos) || crate::contraptions::id_at(&*host, level, pos) != CONTACT {
        return;
    }
    if level.block_property(&*host, pos, "powering").as_deref() == Some("true") {
        return;
    }
    schedule(level.dimension_id(), pos, now, true);
}

fn pose(host: &mut dyn ServerHost, nbt: &Compound, offset: f32) {
    let Some(id) = structure_of(nbt) else {
        return;
    };
    let Some(info) = host.structure_info(id) else {
        return;
    };
    let initial = get_i32(nbt, INITIAL) as f32;
    let o = info.origin;
    let _ = host.set_structure_pose(
        id,
        StructurePose {
            position: [o[0] as f64 + 0.5, o[1] as f64 + 0.5 + (initial - offset) as f64, o[2] as f64 + 0.5],
            rotation: [0.0, 0.0, 0.0, 1.0],
        },
    );
}

/// `ElevatorPulleyBlockEntity.assemble` with `ElevatorContraption.assemble` and `capture`.
fn assemble(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], nbt: &mut Compound, _speed: f32) {
    // Down to the first block with a collision box that can't be replaced.
    let mut i = 1;
    while i <= MAX_ROPE {
        let at = [pos[0], pos[1] - i, pos[2]];
        if solid(&*host, level, at) {
            break;
        }
        i += 1;
    }
    let offset = i - 1;
    let anchor = [pos[0], pos[1] - offset - 1, pos[2]];
    let mut exclude = std::collections::HashSet::new();
    for y in (anchor[1] + 1)..=(anchor[1] + offset + 1) {
        exclude.insert([anchor[0], y, anchor[2]]);
    }
    let glue = crate::GLUE.of(&*host, level.dimension_id());
    let Some(blocks) = crate::contraptions::search(&*host, level, vec![anchor], &exclude, &glue) else {
        return;
    };
    if blocks.is_empty() {
        return;
    }
    // `capture`: the one sideways redstone contact names the column.
    let mut found: Vec<(Coords, i32)> = Vec::new();
    for b in &blocks {
        if crate::contraptions::id_at(&*host, level, *b) != REDSTONE_CONTACT {
            continue;
        }
        let Some(f) = level.block_property(&*host, *b, "facing").and_then(|f| Dir::parse(&f)) else {
            continue;
        };
        if f.axis() == Axis::Y {
            continue;
        }
        let n = f.normal();
        found.push((Coords { x: b[0] + n[0], z: b[2] + n[2], side: f.opposite() }, b[1] - anchor[1]));
    }
    let dim = level.dimension_id().to_owned();
    let [(column, contact_y)] = found[..] else {
        let key = if found.is_empty() {
            "create.gui.assembly.exception.no_contacts"
        } else {
            "create.gui.assembly.exception.too_many_contacts"
        };
        tell_nearby(host, level, pos, key);
        return;
    };
    if with_column(&dim, column, false, |col| col.active).unwrap_or(false) {
        tell_nearby(host, level, pos, "create.gui.assembly.exception.column_conflict");
        return;
    }
    let assembly = StructureAssembly::new(anchor, blocks.clone(), [0.5, 0.5, 0.5]).with_kind(KIND);
    let Ok(id) = host.assemble_structure(level, &assembly) else {
        return;
    };
    nbt.insert(crate::contraptions::STRUCTURE.into(), Tag::Long(id.raw() as i64));
    crate::contraptions::actors::start(host, id, nbt);
    crate::GLUE.take(&*host, &dim, &blocks, anchor, nbt);
    let max_y = pos[1] + contact_y - 1;
    if let Some(info) = host.structure_info(id) {
        let mut data = info.data.clone();
        data.insert(COLUMN.into(), column.tag());
        data.insert(CONTACT_Y.into(), Tag::Int(contact_y));
        data.insert(MAX_Y.into(), Tag::Int(max_y));
        data.insert(MIN_Y.into(), Tag::Int(max_y - MAX_ROPE));
        let _ = host.set_structure_data(id, data);
    }
    let target = pos[1] + contact_y - 1 - offset;
    // Target and active in one go: a column with no contacts yet that isn't active is dropped
    // at once (`checkEmpty`), which lost the target and left a fresh cabin with none.
    with_column(&dim, column, true, |col| {
        col.target = target;
        col.target_available = true;
        col.active = true;
    });
    let lo = min_build_y(level);
    gather_all(host, level, column, lo, lo + 384);
    with_column(&dim, column, true, |col| col.active = true);
    mark_dirty(&dim, column);
    nbt.insert(RUNNING.into(), bool_tag(true));
    nbt.insert(OFFSET.into(), f32_tag(offset as f32));
    nbt.insert(INITIAL.into(), Tag::Int(offset));
    nbt.insert(MOVED.into(), f32_tag(0.0));
    nbt.insert(ARRIVED.into(), bool_tag(true));
}

fn solid(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    let id = crate::contraptions::id_at(host, level, pos);
    if crate::fluids::pipes::replaceable(host, level, pos, &id) {
        return false;
    }
    let Some(state) = level.block_state(host, pos) else {
        return true;
    };
    !level
        .block_shape(host, state, pos, mod_api::BlockShapeKind::Collision)
        .unwrap_or_default()
        .is_empty()
}

/// The assembly error, on the action bar of the players near the pulley (Create shows it on
/// goggles).
fn tell_nearby(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], key: &str) {
    for p in level.online_players(&*host).into_iter().flatten() {
        let near = p.entity().position(&*host).is_some_and(|q| {
            let d = [q[0] - pos[0] as f64, q[1] - pos[1] as f64, q[2] - pos[2] as f64];
            d[0] * d[0] + d[1] * d[1] + d[2] * d[2] < 16.0 * 16.0
        });
        if near {
            let _ = p.action_bar(host, Text::translate(key, Vec::new()));
        }
    }
}

/// `disassemble`: the cabin is put down where it is; its column rests.
fn disassemble(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], nbt: &mut Compound) {
    let dim = level.dimension_id().to_owned();
    if let Some((cab, _)) = cabin(&*host, nbt) {
        with_column(&dim, cab.column, false, |col| col.active = false);
        mark_dirty(&dim, cab.column);
    }
    let r = range(pos, min_build_y(level));
    let grid = ((get_f32(nbt, OFFSET) + 0.5) as i32).clamp(0, r);
    pose(host, nbt, grid as f32);
    crate::contraptions::actors::stop(host, level, nbt);
    if let Some(id) = structure_of(nbt)
        && let Ok(report) = host.disassemble_structure(id)
    {
        crate::GLUE.restore(&*host, &dim, nbt, &report);
    }
    nbt.remove(&crate::contraptions::STRUCTURE.into());
    nbt.insert(RUNNING.into(), bool_tag(false));
    nbt.insert(OFFSET.into(), f32_tag(0.0));
    nbt.insert(INITIAL.into(), Tag::Int(0));
    nbt.insert(MOVED.into(), f32_tag(0.0));
}

// --- Clicks. ---

fn holding_wrench(host: &dyn Host, click: &mod_api::BlockClick<'_>) -> bool {
    click.stack.is_some_and(|s| s.count() > 0 && s.item().id(host) == "create:wrench")
}

fn empty_hand(click: &mod_api::BlockClick<'_>) -> bool {
    click.stack.is_none_or(|s| s.count() == 0)
}

pub fn use_on(host: &mut dyn ServerHost, click: &mod_api::BlockClick<'_>) -> Option<InteractionResult> {
    let level = host.level(click.dimension.key().id())?;
    let id = crate::contraptions::id_at(&*host, level, click.pos);
    match id.as_str() {
        PULLEY => {
            // `ElevatorPulleyBlock.useItemOn`: an empty hand, not sneaking.
            if crate::wrench::sneaking(&*host, click.player_entity_id) || !empty_hand(click) {
                return None;
            }
            pulley_clicked(host, level, click.pos);
            Some(InteractionResult::Success)
        }
        CONTACT if !holding_wrench(&*host, click) => Some(InteractionResult::Success),
        _ => None,
    }
}

pub fn client_use(host: &dyn ClientHost, click: &mod_api::BlockClick<'_>) -> Option<InteractionResult> {
    let level = host.level(host.dimension())?;
    let id = crate::contraptions::id_at(host, level, click.pos);
    match id.as_str() {
        PULLEY => {
            let sneaking = host.local_player().is_some_and(|p| p.entity().is_shift_key_down(host) == Some(true));
            (!sneaking && empty_hand(click)).then_some(InteractionResult::Success)
        }
        CONTACT if !holding_wrench(host, click) => {
            // `displayScreen`.
            let (short, long) = names_of(host, level, click.pos).unwrap_or_default();
            *OPEN.lock().unwrap() = Some((click.pos, short, long));
            Some(InteractionResult::Success)
        }
        _ => None,
    }
}

/// A click on an elevator's carried controls (`elevatorInteraction`): its sounds, and off to
/// the floor picked on them unless it is the target already (`ElevatorTargetFloorPacket`).
pub fn controls_click(host: &mut dyn ServerHost, player: PlayerRef, sid: MovingStructureId, local: [i32; 3]) {
    let Some(info) = host.structure_info(sid) else {
        return;
    };
    let Some(level) = info.level.id(&*host).and_then(|d| host.level(&d)) else {
        return;
    };
    let at = info.to_world([local[0] as f64 + 0.5, local[1] as f64 + 0.5, local[2] as f64 + 0.5]);
    crate::fx::play(host, level, crate::fx::sounds::CONTROLLER_CLICK, at, 1.0, 1.5);
    crate::fx::play(host, level, crate::fx::sounds::CONTRAPTION_ASSEMBLE, at, 0.75, 0.8);
    let uuid = player.uuid();
    let picked = PICKED.lock().unwrap().iter().find(|e| e.0 == uuid && e.1 == sid.raw()).map(|e| e.2);
    let Some(y) = picked else {
        return;
    };
    let Some(column) = Coords::read(&info.data) else {
        return;
    };
    let dim = level.dimension_id().to_owned();
    let listed = with_column(&dim, column, false, |col| col.contacts.contains(&y)).unwrap_or(false);
    let reachable = y >= get_i32(&info.data, MIN_Y) && y <= get_i32(&info.data, MAX_Y);
    if !listed || !reachable || get_i32(&info.data, TARGET) == y {
        return;
    }
    let pos = column.at(y);
    if crate::contraptions::id_at(&*host, level, pos) == CONTACT {
        let now = level.game_time(&*host).unwrap_or(0);
        call_to(host, level, pos, false, now);
    }
}

// --- The client: floor selection on the controls. ---

/// The floor picked on each elevator's controls (`ElevatorFloorSelection.currentIndex`), with
/// the target it was last synced to (`syncControlDisplays`).
static SELECTION: Mutex<Vec<(u64, usize, i32)>> = Mutex::new(Vec::new());

/// What the carried controls show: the floor's short and long name, and whether it is the
/// target (white) or another (orange).
pub struct FloorShown {
    pub short: String,
    pub long: String,
    pub at_target: bool,
}

/// `tickFloorSelection` for the client's copy of structure `sid`.
fn selection(data: &Compound, sid: u64) -> (usize, Vec<(i32, String, String)>, i32) {
    let names = names_in(data);
    let target = get_i32(data, TARGET);
    let mut sel = SELECTION.lock().unwrap();
    let i = match sel.iter().position(|e| e.0 == sid) {
        Some(i) => i,
        None => {
            sel.push((sid, 0, i32::MIN));
            sel.len() - 1
        }
    };
    if sel[i].2 != target {
        sel[i].2 = target;
        if let Some(k) = names.iter().position(|n| n.0 == target) {
            sel[i].1 = k;
        }
    }
    if !names.is_empty() {
        sel[i].1 = sel[i].1.min(names.len() - 1);
    } else {
        sel[i].1 = 0;
    }
    (sel[i].1, names, target)
}

/// The floor carried controls on structure `sid` show, or None when it isn't an elevator.
pub fn floor_shown(host: &dyn ClientHost, sid: u64) -> Option<FloorShown> {
    let s = host.client_structures().into_iter().find(|s| s.id.raw() == sid)?;
    if s.kind != KIND {
        return None;
    }
    let (i, names, target) = selection(&s.data, sid);
    let Some((y, short, long)) = names.get(i).cloned() else {
        return Some(FloorShown { short: "X".into(), long: "No Floors".into(), at_target: true });
    };
    let unreachable = y < get_i32(&s.data, MIN_Y) || y > get_i32(&s.data, MAX_Y);
    let long = if unreachable {
        host.text_string(&Text::translate("create.contraption.controls.floor_unreachable", Vec::new()))
            .unwrap_or(long)
    } else {
        long
    };
    Some(FloorShown { short, long, at_target: y == target })
}

/// `ElevatorControlsHandler.onScroll`: the wheel over an elevator's carried controls picks the
/// floor.
pub fn mouse_scrolling(host: &mut dyn ClientHost, event: &mut mod_api::MouseScrollingEvent) -> Flow {
    let delta = event.scroll[1];
    if delta == 0.0 {
        return Flow::Continue;
    }
    let Some((sid, local, _)) = crate::contraptions::interact::aimed(host, 5.0) else {
        return Flow::Continue;
    };
    let Some(s) = host.client_structures().into_iter().find(|s| s.id == sid) else {
        return Flow::Continue;
    };
    if s.kind != KIND || !super::controls::controls_of(&s.data).contains(&local) {
        return Flow::Continue;
    }
    let (prev, names, _) = selection(&s.data, sid.raw());
    let step = if delta > 0.0 { delta.ceil() as i64 } else { delta.floor() as i64 };
    let next = (prev as i64 + step).clamp(0, names.len().saturating_sub(1) as i64) as usize;
    if let Some(e) = SELECTION.lock().unwrap().iter_mut().find(|e| e.0 == sid.raw()) {
        e.1 = next;
    }
    if next != prev && !names.is_empty() {
        let t = next as f32 / names.len() as f32;
        let at = s.to_world([local[0] as f64 + 0.5, local[1] as f64 + 0.5, local[2] as f64 + 0.5]);
        crate::fx::play_local(host, crate::fx::sounds::SCROLL_VALUE, at, 1.0, 1.0 + 0.5 * t);
    }
    if let Some((y, _, _)) = names.get(next)
        && let Some(token) = SEND_PICK.get()
    {
        let _ = token.send(host, &Pick { structure: sid.raw() as i64, y: VarInt(*y) });
    }
    event.cancelled = true;
    Flow::Cancel
}

// --- The contact screen. ---

/// A contact screen to open next client tick: where, and its names.
static OPEN: Mutex<Option<([i32; 3], String, String)>> = Mutex::new(None);
static UI: Mutex<Option<ContactUi>> = Mutex::new(None);

struct ContactUi {
    pos: [i32; 3],
    widgets: Widgets,
    short: WidgetId,
    long: WidgetId,
    left: f32,
    top: f32,
}

const BG: crate::ui::Tex = crate::ui::textures::ELEVATOR_CONTACT;

pub fn client_tick(host: &mut dyn ClientHost) {
    client_tick_confirm(host);
    if let Some((pos, short, long)) = OPEN.lock().unwrap().take()
        && host.mod_screen_open("create")
    {
        let mut widgets = Widgets::new();
        let mut s = TextField::new([0.0, 0.0, 30.0, 10.0], 4);
        s.bordered = false;
        s.text_color = 0xFFFF_FFFF;
        s.set_value(&short);
        let mut l = TextField::new([0.0, 0.0, 140.0, 10.0], 30);
        l.bordered = false;
        l.text_color = 0xFFFF_FFFF;
        l.set_value(&long);
        let short = widgets.add_text_field(s);
        let long = widgets.add_text_field(l);
        widgets.set_focus(host, Some(short));
        *UI.lock().unwrap() = Some(ContactUi { pos, widgets, short, long, left: 0.0, top: 0.0 });
    }
    let mut ui = UI.lock().unwrap();
    if ui.is_some() && host.mod_screen() != Some("create") {
        *ui = None;
    }
}

fn confirm(host: &mut dyn ClientHost) {
    let Some(ui) = UI.lock().unwrap().take() else {
        return;
    };
    let short = ui.widgets.text_field(ui.short).map(|f| f.value().to_owned()).unwrap_or_default();
    let long = ui.widgets.text_field(ui.long).map(|f| f.value().to_owned()).unwrap_or_default();
    if let Some(token) = SEND_EDIT.get() {
        let _ = token.send(host, &Edit { x: VarInt(ui.pos[0]), y: VarInt(ui.pos[1]), z: VarInt(ui.pos[2]), short, long });
    }
    host.mod_screen_close("create");
}

pub fn gui_render(_host: &dyn ClientHost, _event: &mut mod_api::GuiRenderPostEvent<'_>) {}

/// `ElevatorContactScreen.renderWindow`: the panel, its title, the two names and the confirm
/// button, the contact large beside it.
pub fn screen_render(host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
    let mut guard = UI.lock().unwrap();
    let Some(ui) = guard.as_mut() else {
        return;
    };
    if host.mod_screen() != Some("create") {
        return;
    }
    let draw = &mut *event.draw;
    let mouse = event.screen.mouse;
    let [sw, sh] = draw.size();
    draw.fill_gradient([0.0, 0.0, sw, sh], 0xC010_1010, 0xD010_1010);
    let x = ((sw - (BG.w + 30.0)) / 2.0).floor();
    let y = ((sh - BG.h) / 2.0).floor();
    ui.left = x;
    ui.top = y;
    BG.draw(draw, [x, y]);
    let title = host
        .text_string(&Text::translate("create.elevator_contact.title", Vec::new()))
        .unwrap_or_default();
    let tw = draw.text_width(&title);
    draw.text(&title, [x + ((BG.w - 8.0) / 2.0).floor() - (tw / 2.0).floor(), y + 6.0], 0xFF2F_3738, false);
    // `centerInput`: the short name stays centred in its box.
    let short = ui.widgets.text_field(ui.short).map(|f| f.value().to_owned()).unwrap_or_default();
    let sx = x + if short.is_empty() { 34.0 } else { 36.0 - (draw.text_width(&short) / 2.0).floor() };
    if let Some(f) = ui.widgets.text_field_mut(ui.short) {
        f.rect = [sx, y + 30.0, 30.0, 10.0];
    }
    if let Some(f) = ui.widgets.text_field_mut(ui.long) {
        f.rect = [x + 63.0, y + 30.0, 140.0, 10.0];
    }
    let _ = ui.widgets.draw(draw, host, mouse);
    let confirm = crate::ui::IconButton::new([x + 200.0, y + 58.0], crate::ui::icons::I_CONFIRM);
    confirm.draw(draw, mouse, false);
    if let Some(stack) = crate::processing::items::ident(CONTACT).and_then(|i| host.item_key(&i)).and_then(|k| mod_api::ItemStack::new(k, 1)) {
        draw.item_stack(&stack, [x + BG.w + 6.0, y + BG.h - 56.0], 80.0);
    }
    let tips: Option<Vec<Text>> = if crate::ui::inside(mouse, [x + 21.0, y + 23.0, 30.0, 18.0]) {
        Some(vec![
            crate::ui::colored(crate::ui::lang("create.elevator_contact.floor_identifier"), 0x5391E1, false),
            crate::ui::colored(crate::ui::lang("create.gui.schedule.lmb_edit"), 0x555555, true),
        ])
    } else if crate::ui::inside(mouse, [x + 57.0, y + 23.0, 147.0, 18.0]) {
        Some(vec![
            crate::ui::colored(crate::ui::lang("create.elevator_contact.floor_description"), 0x5391E1, false),
            crate::ui::colored(crate::ui::lang("create.crafting_blueprint.optional"), 0xAAAAAA, false),
            crate::ui::colored(crate::ui::lang("create.gui.schedule.lmb_edit"), 0x555555, true),
        ])
    } else {
        None
    };
    if let Some(lines) = tips {
        crate::ui::tooltip(draw, &lines, mouse);
    }
}

pub fn screen_mouse_pressed(host: &dyn ClientHost, event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
    let mut guard = UI.lock().unwrap();
    let Some(ui) = guard.as_mut() else {
        return Flow::Continue;
    };
    if host.mod_screen() != Some("create") {
        return Flow::Continue;
    }
    let mouse = event.screen.mouse;
    let button = event.button as i32;
    let confirm = crate::ui::IconButton::new([ui.left + 200.0, ui.top + 58.0], crate::ui::icons::I_CONFIRM);
    if confirm.clicked(mouse, button) {
        drop(guard);
        PENDING_CONFIRM.lock().unwrap().replace(());
        event.cancelled = true;
        return Flow::Cancel;
    }
    let out = ui.widgets.mouse_pressed(host, mouse, button, host.modifiers().bits);
    if matches!(out, Outcome::Ignored)
        && crate::ui::inside(mouse, [ui.left + 22.0, ui.top + 24.0, 28.0, 16.0])
    {
        ui.widgets.set_focus(host, Some(ui.short));
    }
    event.cancelled = true;
    Flow::Cancel
}

/// A confirm asked for from a hook that can't send (the screen hooks have a read-only host): sent
/// on the next frame's key or tick.
static PENDING_CONFIRM: Mutex<Option<()>> = Mutex::new(None);

/// Sends a confirm the screen asked for (from `client_tick`'s mutable host).
pub fn client_tick_confirm(host: &mut dyn ClientHost) {
    if PENDING_CONFIRM.lock().unwrap().take().is_some() {
        confirm(host);
    }
}

pub fn screen_key_pressed(host: &dyn ClientHost, event: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> Flow {
    let mut guard = UI.lock().unwrap();
    let Some(ui) = guard.as_mut() else {
        return Flow::Continue;
    };
    if host.mod_screen() != Some("create") {
        return Flow::Continue;
    }
    if event.key == "key.keyboard.escape" {
        return Flow::Continue;
    }
    if event.key == "key.keyboard.enter" || event.key == "key.keyboard.keypad.enter" {
        PENDING_CONFIRM.lock().unwrap().replace(());
        event.cancelled = true;
        return Flow::Cancel;
    }
    let _ = ui.widgets.key_pressed(host, &event.key, event.modifiers);
    event.cancelled = true;
    Flow::Cancel
}

pub fn screen_char_typed(host: &dyn ClientHost, event: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> Flow {
    let mut guard = UI.lock().unwrap();
    let Some(ui) = guard.as_mut() else {
        return Flow::Continue;
    };
    if host.mod_screen() != Some("create") {
        return Flow::Continue;
    }
    let _ = ui.widgets.char_typed(host, event.c);
    event.cancelled = true;
    Flow::Cancel
}

// --- Drawing the pulley. ---

/// `ElevatorPulleyRenderer.renderSafe` past the shaft: the coil, the magnet over the cabin and
/// the belt down to it.
fn draw_pulley(_host: &dyn ClientHost, event: &mut mod_api::BlockEntitySubmitEvent<'_>) {
    let models = &crate::features::shared().models;
    let facing = crate::redstone::state::prop(_host, event.state, "facing")
        .and_then(|f| Dir::parse(&f))
        .unwrap_or(Dir::North);
    let nbt = &event.entity.nbt;
    let running = get_bool(nbt, RUNNING);
    // Between the last two offsets the server sent (`getInterpolatedOffset`).
    let offset = if running { (get_f32(nbt, OFFSET) + get_f32(nbt, MOVED) * event.draw.partial()).max(0.0) } else { 0.0 };
    let draw = &mut *event.draw;
    let opts = mod_api::TerrainModelOptions::default;
    if let Some(coil) = models.get("elevator_coil", facing) {
        let _ = draw.terrain_model(coil, opts());
    }
    if let Some(magnet) = models.get("elevator_magnet", facing) {
        draw.push();
        draw.translate([0.0, -offset, 0.0]);
        let _ = draw.terrain_model(magnet, opts());
        draw.pop();
    }
    if offset == 0.0 {
        return;
    }
    let f = offset % 1.0;
    if (f < 0.25 || f > 0.75)
        && let Some(half) = models.get("elevator_belt_half", facing)
    {
        draw.push();
        draw.translate([0.0, -(if f > 0.75 { f - 1.0 } else { f }), 0.0]);
        let _ = draw.terrain_model(half, opts());
        draw.pop();
    }
    if let Some(belt) = models.get("elevator_belt", facing) {
        let mut i = 0;
        while (i as f32) < offset - 0.25 {
            draw.push();
            draw.translate([0.0, -(offset - i as f32), 0.0]);
            let _ = draw.terrain_model(belt, opts());
            draw.pop();
            i += 1;
        }
    }
}

/// The pulley's partial models (`AllPartialModels.ELEVATOR_*`). The coil is drawn facing the
/// block (`partialFacing`); magnet and belt turn by 180° plus the facing's angle, as from north.
pub static PARTS: &[crate::features::Part] = &[
    ("elevator_coil", "create:block/elevator_pulley/rope_coil", Dir::South),
    ("elevator_magnet", "create:block/elevator_pulley/pulley_magnet", Dir::North),
    ("elevator_belt", "create:block/elevator_pulley/rope", Dir::North),
    ("elevator_belt_half", "create:block/elevator_pulley/rope_half", Dir::North),
];

/// Whether an elevator pulley's belt moves (its block entity data): it is drawn every frame.
pub fn moving(nbt: &Compound) -> bool {
    get_bool(nbt, RUNNING) && get_f32(nbt, MOVED) != 0.0
}

/// Whether a structure is an elevator's (`ElevatorContraption`).
pub fn is_elevator(info: &mod_api::MovingStructureInfo) -> bool {
    info.kind == KIND
}
