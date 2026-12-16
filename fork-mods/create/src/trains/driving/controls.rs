//! Train controls on the server: taking control (`ControlsInteractionBehaviour`,
//! `CarriageContraptionEntity.startControlling`), the held keys (`ControlsInputPacket`,
//! `ControlsServerHandler`: each key lives 30 ticks unless the client repeats it), and the
//! driving itself (`CarriageContraptionEntity.control`). Also the HUD (`TrainHUDUpdatePacket`)
//! and whistle (`HonkPacket`) packets and the prompts (`TrainPromptPacket`).
//!
//! The carriage's controls are listed in its structure data (`HorizonControls`: local position
//! and facing) the first tick the train is seen, so clients can aim at them.
//!
//! Keys (`ControlsUtil.getControls`): 0 forward, 1 back, 2 left, 3 right, 4 jump, 5 sneak.

use std::collections::BTreeMap;
use std::sync::{Mutex, OnceLock};

use mod_api::{
    Compound, LevelRef, MovingStructureId, PayloadCodec, PayloadId, PlayerRef, Registrar, ServerHost, Tag, Text,
    ToClient, ToServer, VarInt,
};

use super::search;
use crate::kinetics::geometry::Dir;
use crate::trains::graph::model::uuid_string;
use crate::trains::motion::{self, Steer};
use crate::trains::station::train;

pub const CONTROLS: &str = "create:controls";
/// The carriage data key listing its controls: `[x, y, z, facing]` per controls block.
pub const LIST: &str = "HorizonControls";
/// `ControlsServerHandler.TIMEOUT`.
const TIMEOUT: i32 = 30;

// Packets.

/// `ControlsInputPacket`.
#[derive(Debug, Clone, PayloadCodec)]
pub struct Input {
    pub keys: Vec<i32>,
    pub press: bool,
    pub structure: i64,
    pub x: VarInt,
    pub y: VarInt,
    pub z: VarInt,
    pub stop: bool,
}

/// The server took or ended this player's control (Create syncs `controllingPlayer` and the
/// client calls `ControlsHandler.startControlling` from the interaction).
#[derive(Debug, Clone, PayloadCodec)]
pub struct Control {
    pub start: bool,
    pub structure: i64,
    pub x: VarInt,
    pub y: VarInt,
    pub z: VarInt,
    /// The train (`uuid_string`) and its name (plain).
    pub train: String,
    pub name: String,
}

/// `TrainHUDUpdatePacket` (both ways; the client sends only `throttle`).
#[derive(Debug, Clone, PayloadCodec)]
pub struct Hud {
    pub train: String,
    pub throttle: Option<f64>,
    pub speed: f64,
    pub fuel: i32,
}

/// `TrainPromptPacket`, as a kind and its arguments: 0 none (clear), 1 arrived at, 2 departing
/// from, 3 hold jump to approach, 4 the approach bar (`arg` = progress 0..30).
#[derive(Debug, Clone, PayloadCodec)]
pub struct Prompt {
    pub kind: i32,
    pub station: String,
    pub arg: i32,
}

/// `HonkPacket` (the client asks; the server tells every client, with the train's first whistle).
#[derive(Debug, Clone, PayloadCodec)]
pub struct Honk {
    pub train: String,
    pub honk: bool,
    /// `lowHonk` and `honkPitch` (clientbound only).
    pub low: bool,
    pub pitch: i32,
}

pub static SEND_INPUT: OnceLock<ToServer<Input>> = OnceLock::new();
pub static SEND_HUD_UP: OnceLock<ToServer<Hud>> = OnceLock::new();
pub static SEND_HONK_UP: OnceLock<ToServer<Honk>> = OnceLock::new();
static SEND_CONTROL: OnceLock<ToClient<Control>> = OnceLock::new();
static SEND_HUD: OnceLock<ToClient<Hud>> = OnceLock::new();
static SEND_PROMPT: OnceLock<ToClient<Prompt>> = OnceLock::new();
static SEND_HONK: OnceLock<ToClient<Honk>> = OnceLock::new();

pub fn register(registrar: &mut dyn Registrar) {
    let mut payloads = registrar.payload_handlers();
    let mut r = payloads.registrar("1");
    let t = r.play_to_server_typed::<Input>(PayloadId("create:controls_input".into()), |p, cx| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
        receive_input(host, player, &p);
        Ok(())
    });
    let _ = SEND_INPUT.set(t);
    let t = r.play_to_server_typed::<Hud>(PayloadId("create:train_hud_c".into()), |p, cx| {
        let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
        if let (Some(id), Some(th)) = (parse_uuid(&p.train), p.throttle) {
            motion::set_throttle(&*host, id, th);
        }
        Ok(())
    });
    let _ = SEND_HUD_UP.set(t);
    let t = r.play_to_server_typed::<Honk>(PayloadId("create:train_honk_c".into()), |p, cx| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
        receive_honk(host, player, &p);
        Ok(())
    });
    let _ = SEND_HONK_UP.set(t);
    let t = r.play_to_client_typed::<Control>(PayloadId("create:controls_control".into()), |p, cx| {
        let host = cx.client_host().map_err(|e| format!("{e:?}"))?;
        super::client::receive_control(host, &p);
        Ok(())
    });
    let _ = SEND_CONTROL.set(t);
    let t = r.play_to_client_typed::<Hud>(PayloadId("create:train_hud_s".into()), |p, _cx| {
        super::client::receive_hud(&p);
        Ok(())
    });
    let _ = SEND_HUD.set(t);
    let t = r.play_to_client_typed::<Prompt>(PayloadId("create:train_prompt".into()), |p, _cx| {
        super::client::receive_prompt(&p);
        Ok(())
    });
    let _ = SEND_PROMPT.set(t);
    let t = r.play_to_client_typed::<Honk>(PayloadId("create:train_honk_s".into()), |p, _cx| {
        super::sounds::receive_honk(&p);
        Ok(())
    });
    let _ = SEND_HONK.set(t);
}

pub fn parse_uuid(s: &str) -> Option<u128> {
    u128::from_str_radix(&s.replace('-', ""), 16).ok()
}

// The carriage's controls.

/// The controls a carriage carries, from its data (`HorizonControls`): position and facing.
pub fn controls_of(data: &Compound) -> Vec<([i32; 3], Dir)> {
    let Some(Tag::List(list)) = data.get(&LIST.into()) else { return Vec::new() };
    list.iter()
        .filter_map(|t| match t {
            Tag::IntArray(v) if v.len() == 4 => {
                Some(([v[0], v[1], v[2]], Dir::ALL.get(v[3] as usize).copied().unwrap_or(Dir::North)))
            }
            _ => None,
        })
        .collect()
}

/// The carriage's assembly direction (`AssemblyDirection`, Create's `assemblyDirection`).
pub fn assembly_direction(data: &Compound) -> Dir {
    match data.get(&"AssemblyDirection".into()) {
        Some(Tag::String(s)) => Dir::parse(&s.to_string_lossy().to_lowercase()).unwrap_or(Dir::North),
        _ => Dir::North,
    }
}

/// Whether the controls drive the train backwards: their facing isn't the carriage's
/// `initialOrientation.getCounterClockWise()` (its assembly direction).
pub fn inverted(data: &Compound, facing: Dir) -> bool {
    facing != assembly_direction(data)
}

/// Lists each carriage's controls in its data once (they never change while it moves).
pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef) {
    let structures: Vec<u64> = train::with(&*host, |t| t.trains.iter().flat_map(|t| t.structures()).collect());
    let mine = host.level_structures(level);
    for s in structures {
        let sid = MovingStructureId::from_raw(s);
        if !mine.contains(&sid) {
            continue;
        }
        let Some(info) = host.structure_info(sid) else { continue };
        if info.data.contains_key(&LIST.into()) {
            continue;
        }
        let mut list = Vec::new();
        for b in host.structure_blocks(sid).unwrap_or_default() {
            let Some(text) = host.block_state_string(b.state) else { continue };
            if text.split('[').next() != Some(CONTROLS) {
                continue;
            }
            let facing = text
                .split(['[', ',', ']'])
                .find_map(|kv| kv.strip_prefix("facing="))
                .and_then(Dir::parse)
                .unwrap_or(Dir::North);
            let index = Dir::ALL.iter().position(|d| *d == facing).unwrap_or(0) as i32;
            list.push(Tag::IntArray(vec![b.pos[0], b.pos[1], b.pos[2], index]));
        }
        let mut data = info.data;
        data.insert(LIST.into(), Tag::List(list));
        let _ = host.set_structure_data(sid, data);
        super::levers::set_open(host, sid, true);
    }
}

// Who controls what.

struct Context {
    player: u128,
    structure: u64,
    local: [i32; 3],
    train: u128,
    /// `ManuallyPressedKey`s: key and ticks left.
    keys: Vec<(i32, i32)>,
    hud_cooldown: i32,
    nav_distance_total: f64,
    station_message: bool,
}

/// `receivedInputs` plus each structure's `controllingPlayer`, by player.
static CONTEXTS: Mutex<BTreeMap<u128, Context>> = Mutex::new(BTreeMap::new());

/// Forgets who drives what when the world closes. Create's context holds the carriage entity,
/// which goes with the old server, so its first tick drops it; here a context outlived a reload
/// when the player was back before the train's first tick, and the first click on the controls
/// then only ended that stale control (t5_junction: "a click on the controls takes control again"
/// failed whenever the train coasted after the reload).
pub fn forget() {
    CONTEXTS.lock().unwrap().clear();
}

/// The train whose carriage `sid` is, with the carriage.
fn train_of(host: &dyn ServerHost, sid: u64) -> Option<u128> {
    train::with(host, |t| t.trains.iter().find(|t| t.structures().any(|s| s == sid)).map(|t| t.id))
}

/// The player controlling carriage `sid` (`getControllingPlayer`).
pub fn controller_of(sid: u64) -> Option<u128> {
    CONTEXTS.lock().unwrap().values().find(|c| c.structure == sid).map(|c| c.player)
}

/// Whether anyone drives train `id`.
pub fn driven(id: u128) -> bool {
    CONTEXTS.lock().unwrap().values().any(|c| c.train == id)
}

fn send_control(host: &mut dyn ServerHost, player: PlayerRef, start: bool, sid: u64, local: [i32; 3], train: u128) {
    let name = crate::trains::station::train::with(&*host, |t| t.get(train).map(|t| t.name.plain())).unwrap_or_default();
    if let Some(s) = SEND_CONTROL.get() {
        let p = Control {
            start,
            structure: sid as i64,
            x: VarInt(local[0]),
            y: VarInt(local[1]),
            z: VarInt(local[2]),
            train: uuid_string(train),
            name,
        };
        let _ = s.send(host, player, &p);
    }
}

/// `stopControlling(localPos)`: the player lets go.
pub fn stop_controlling(host: &mut dyn ServerHost, player: u128) {
    let Some(ctx) = CONTEXTS.lock().unwrap().remove(&player) else { return };
    if let Some(p) = host.player(player) {
        send_control(host, p, false, ctx.structure, ctx.local, ctx.train);
    }
}

/// `ControlsInteractionBehaviour.handlePlayerInteraction`: a click on carried controls.
pub fn structure_click(host: &mut dyn ServerHost, player: PlayerRef, sid: MovingStructureId, local: [i32; 3]) -> bool {
    let Some(info) = host.structure_info(sid) else { return false };
    if !controls_of(&info.data).iter().any(|(p, _)| *p == local) {
        return false;
    }
    let Some(train) = train_of(&*host, sid.raw()) else { return false };
    let uuid = player.uuid();
    if let Some(current) = controller_of(sid.raw()) {
        stop_controlling(host, current);
        if current == uuid {
            return true;
        }
    }
    // `startControlling`.
    if player.is_spectator(&*host).unwrap_or(false) {
        return false;
    }
    let derailed = motion::view(&*host, train).is_none_or(|v| v.derailed);
    if derailed {
        return false;
    }
    search::cancel_navigation(train);
    motion::nav_mut(train, |n| n.waiting_for_signal = None);
    // A player drives one thing at a time.
    stop_controlling(host, uuid);
    CONTEXTS.lock().unwrap().insert(
        uuid,
        Context {
            player: uuid,
            structure: sid.raw(),
            local,
            train,
            keys: Vec::new(),
            hud_cooldown: 0,
            nav_distance_total: 1.0,
            station_message: false,
        },
    );
    send_control(host, player, true, sid.raw(), local, train);
    true
}

/// `ControlsInputPacket.handle` + `ControlsServerHandler.receivePressed`.
fn receive_input(host: &mut dyn ServerHost, player: PlayerRef, p: &Input) {
    let uuid = player.uuid();
    let local = [p.x.0, p.y.0, p.z.0];
    if p.stop {
        let mine = CONTEXTS.lock().unwrap().get(&uuid).is_some_and(|c| c.structure == p.structure as u64);
        if mine {
            stop_controlling(host, uuid);
        }
        return;
    }
    if p.press && player.is_spectator(&*host).unwrap_or(false) {
        return;
    }
    // `canInteractWithBlock(player, controlsPos, 16)`.
    let sid = MovingStructureId::from_raw(p.structure as u64);
    let Some(info) = host.structure_info(sid) else { return };
    let Some(at) = player.entity().position(&*host) else { return };
    let centre = info.to_world(local.map(|v| f64::from(v) + 0.5));
    if (0..3).map(|i| (centre[i] - at[i]).powi(2)).sum::<f64>() > 16.0 * 16.0 {
        return;
    }
    let mut contexts = CONTEXTS.lock().unwrap();
    let Some(ctx) = contexts.get_mut(&uuid) else { return };
    if ctx.structure != sid.raw() {
        return;
    }
    for k in &p.keys {
        match ctx.keys.iter_mut().find(|e| e.0 == *k) {
            Some(e) => e.1 = if p.press { TIMEOUT } else { 0 },
            None if p.press => ctx.keys.push((*k, TIMEOUT)),
            None => {}
        }
    }
}

/// `ControlsServerHandler.tick` for the trains of a level about to move.
pub fn tick(host: &mut dyn ServerHost, _level: LevelRef, trains: &[u128]) {
    let players: Vec<u128> = CONTEXTS
        .lock()
        .unwrap()
        .values()
        .filter(|c| trains.contains(&c.train))
        .map(|c| c.player)
        .collect();
    for uuid in players {
        let held: Vec<i32> = {
            let mut contexts = CONTEXTS.lock().unwrap();
            let Some(ctx) = contexts.get_mut(&uuid) else { continue };
            for k in ctx.keys.iter_mut() {
                k.1 -= 1;
            }
            ctx.keys.retain(|k| k.1 > 0);
            ctx.keys.iter().map(|k| k.0).collect()
        };
        let Some(player) = host.player(uuid) else {
            stop_controlling(host, uuid);
            continue;
        };
        if !control(host, player, uuid, &held) {
            stop_controlling(host, uuid);
        }
    }
}

/// `sendPrompt`: the client shows it 30 ticks (`promptKeepAlive`).
fn send_prompt(host: &mut dyn ServerHost, player: PlayerRef, _uuid: u128, kind: i32, station: &str, arg: i32) {
    if let Some(s) = SEND_PROMPT.get() {
        let _ = s.send(host, player, &Prompt { kind, station: station.to_owned(), arg });
    }
}

fn station_name(host: &dyn ServerHost, id: u128) -> String {
    crate::trains::station::station::station_names(host)
        .into_iter()
        .find(|(s, _)| *s == id)
        .map(|(_, n)| n)
        .unwrap_or_default()
}

/// `CarriageContraptionEntity.control`: false lets go.
fn control(host: &mut dyn ServerHost, player: PlayerRef, uuid: u128, held: &[i32]) -> bool {
    let (sid, local, train_id) = match CONTEXTS.lock().unwrap().get(&uuid) {
        Some(c) => (c.structure, c.local, c.train),
        None => return false,
    };
    let Some(view) = motion::view(&*host, train_id) else { return false };
    if view.derailed || player.is_spectator(&*host).unwrap_or(false) {
        return false;
    }
    let Some(info) = host.structure_info(MovingStructureId::from_raw(sid)) else { return false };
    // `canInteractWithBlock(player, centre, 8)`.
    let Some(at) = player.entity().position(&*host) else { return false };
    let centre = info.to_world(local.map(|v| f64::from(v) + 0.5));
    if (0..3).map(|i| (centre[i] - at[i]).powi(2)).sum::<f64>() > 8.0 * 8.0 {
        return false;
    }
    if held.contains(&5) {
        return false;
    }
    let facing = controls_of(&info.data).into_iter().find(|(p, _)| *p == local).map_or(Dir::North, |(_, f)| f);
    let inverted = inverted(&info.data, facing);
    // The HUD every 5 ticks.
    let hud_due = {
        let mut contexts = CONTEXTS.lock().unwrap();
        let c = contexts.get_mut(&uuid).unwrap();
        c.hud_cooldown -= 1;
        if c.hud_cooldown <= 0 {
            c.hud_cooldown = 5;
            true
        } else {
            false
        }
    };
    if hud_due && let Some(s) = SEND_HUD.get() {
        let hud = Hud { train: uuid_string(train_id), throttle: Some(view.throttle), speed: view.speed, fuel: view.fuel };
        let _ = s.send(host, player, &hud);
    }
    let mut target_speed = 0i32;
    if held.contains(&0) {
        target_speed += 1;
    }
    if held.contains(&1) {
        target_speed -= 1;
    }
    let mut target_steer = 0i32;
    if held.contains(&2) {
        target_steer += 1;
    }
    if held.contains(&3) {
        target_steer -= 1;
    }
    if inverted {
        target_speed = -target_speed;
        target_steer = -target_steer;
    }
    if target_speed != 0 {
        motion::request_burn(train_id);
    }
    let slow = inverted ^ (target_speed < 0);
    let space = held.contains(&4);
    let current_station = view.station;
    if let Some(st) = current_station
        && space
    {
        let name = station_name(&*host, st);
        send_prompt(host, player, uuid, 1, &name, 0);
        return true;
    }
    if let Some(st) = current_station
        && target_speed != 0
    {
        CONTEXTS.lock().unwrap().get_mut(&uuid).unwrap().station_message = false;
        let name = station_name(&*host, st);
        send_prompt(host, player, uuid, 2, &name, 0);
    }
    if current_station.is_none() {
        let (destination, distance) = motion::nav_mut(train_id, |n| (n.destination, n.distance_to_destination));
        if destination.is_some() {
            if !space {
                search::cancel_navigation(train_id);
            } else {
                let total = CONTEXTS.lock().unwrap().get(&uuid).map_or(1.0, |c| c.nav_distance_total);
                let f = if total == 0.0 { 0.0 } else { distance / total };
                let progress = ((1.0 - (1.0 - f) * (1.0 - f)).clamp(0.0, 1.0) * 30.0) as i32;
                send_prompt(host, player, uuid, 4, "", progress);
                // `manualTick = true`: with a destination the train has no passive slowdown.
                return true;
            }
        }
        let directed = if target_speed != 0 { f64::from(target_speed) } else { view.speed };
        let forward = !view.double_ended || if directed != 0.0 { directed > 0.0 } else { !inverted };
        let acceleration = motion::limits(&*host, train_id).map_or(3.0 / 400.0, |l| l.2);
        let stations: Vec<(u128, u128)> =
            train::with(&*host, |t| t.trains.iter().filter_map(|t| t.station.map(|s| (s, t.id))).collect());
        let present = |s: u128| stations.iter().find(|(st, _)| *st == s).map(|(_, t)| *t);
        let world = search::World { me: train_id, present: &present };
        let look = crate::trains::graph::with(&*host, |rw| {
            let g = view.graph.and_then(|g| rw.graph(g))?;
            let start = if forward { view.leading.as_ref()? } else { view.trailing.as_ref()? };
            let found = search::nearest_approachable(g, start, forward, view.speed, acceleration, &world)?;
            if !space {
                return Some((found, None));
            }
            let hit = search::path_to_station(g, view.leading.as_ref()?, view.trailing.as_ref()?, found, &world);
            Some((found, hit))
        });
        match look {
            Some((_, Some(hit))) if space => {
                let total = search::start_navigation(train_id, &hit);
                if let Some(c) = CONTEXTS.lock().unwrap().get_mut(&uuid) {
                    c.nav_distance_total = total;
                }
                return true;
            }
            Some((found, _)) => {
                let name = station_name(&*host, found);
                send_prompt(host, player, uuid, 3, &name, 0);
                CONTEXTS.lock().unwrap().get_mut(&uuid).unwrap().station_message = true;
            }
            None => {
                let was = CONTEXTS.lock().unwrap().get(&uuid).is_some_and(|c| c.station_message);
                if was {
                    let _ = player.action_bar(host, Text::literal(""));
                    CONTEXTS.lock().unwrap().get_mut(&uuid).unwrap().station_message = false;
                }
            }
        }
    }
    motion::set_steer(
        train_id,
        if target_steer < 0 {
            Steer::Right
        } else if target_steer > 0 {
            Steer::Left
        } else {
            Steer::None
        },
    );
    let Some((max_speed, max_turn, _)) = motion::limits(&*host, train_id) else { return false };
    let mut top = max_speed * super::MANUAL_SPEED_MODIFIER;
    let capped = top * view.throttle;
    if view.on_turn {
        top = max_turn;
    }
    if slow {
        top /= 4.0;
    }
    let target = top.min(capped) * f64::from(target_speed);
    let countering = (f64::from(target_speed.signum()) - signum(view.speed)).abs() > 1.5;
    motion::set_target_speed(&*host, train_id, target, if countering { 2.0 } else { 1.0 });
    true
}

/// `Math.signum`.
fn signum(v: f64) -> f64 {
    if v > 0.0 {
        1.0
    } else if v < 0.0 {
        -1.0
    } else {
        0.0
    }
}

/// `HonkPacket.Serverbound.handle`: everyone hears the train's first whistle.
fn receive_honk(host: &mut dyn ServerHost, _player: PlayerRef, p: &Honk) {
    let Some(id) = parse_uuid(&p.train) else { return };
    let Some((low, pitch)) = first_whistle(&*host, id) else { return };
    let Some(s) = SEND_HONK.get() else { return };
    let players: Vec<PlayerRef> = host.players().server_players();
    for pl in players {
        let _ = s.send(host, pl, &Honk { train: p.train.clone(), honk: p.honk, low, pitch });
    }
}

/// `Train.determineHonk` / `ArrivalSoundQueue.getFirstWhistle`: the train's first steam whistle
/// front to back: (large, `(small ? 12 : 0) - Pitch`).
pub fn first_whistle(host: &dyn ServerHost, train_id: u128) -> Option<(bool, i32)> {
    let structures: Vec<u64> = train::with(host, |t| t.get(train_id).map(|t| t.structures().collect()))?;
    for s in structures {
        let sid = MovingStructureId::from_raw(s);
        let info = host.structure_info(sid)?;
        let back = assembly_direction(&info.data).normal();
        let mut best: Option<(i32, bool, i32)> = None;
        for b in host.structure_blocks(sid).unwrap_or_default() {
            let Some(text) = host.block_state_string(b.state) else { continue };
            if text.split('[').next() != Some("create:steam_whistle") {
                continue;
            }
            let size = text.split(['[', ',', ']']).find_map(|kv| kv.strip_prefix("size=")).unwrap_or("medium").to_owned();
            let pitch = match b.nbt.as_ref().and_then(|n| n.get(&"Pitch".into())) {
                Some(Tag::Int(v)) => *v,
                _ => 0,
            };
            // The sound queue's order: along the assembly direction, the front first.
            let along = b.pos[0] * back[0] + b.pos[1] * back[1] + b.pos[2] * back[2];
            if best.is_none_or(|x| along < x.0) {
                best = Some((along, size == "large", if size == "small" { 12 } else { 0 } - pitch));
            }
        }
        if let Some((_, low, pitch)) = best {
            return Some((low, pitch));
        }
    }
    None
}
