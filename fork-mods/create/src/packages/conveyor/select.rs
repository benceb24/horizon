//! The client's chain picking and the packets it sends:
//!
//! - `ChainConveyorInteractionHandler`: the wheel or chain point under the view, while holding
//!   a wrench, a frogport or a package; a use there hangs the package, picks the frogport's
//!   target (sent ahead, used when the frogport is placed: `PackagePortPlacementPacket`), or
//!   with a sneaking wrench takes the chain down (`ChainConveyorConnectionPacket` disconnect).
//! - `ChainPackageInteractionHandler`: an empty hand on a hanging package takes it.
//! - `ChainConveyorConnectionHandler`: chains used on one conveyor, then another, lay a chain.
//!
//! The conveyors the client knows are the ones it drew lately (`loadedChains`).

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use mod_api::{
    ClientHost, Flow, Hand, Host, HostSide, InteractionResult, LivingRef, PayloadCodec, PayloadId, PlayerRef, Registrar,
    ServerHost, Text, ToServer, WorldDepth, WorldLine,
};

use super::chain::{self, Pos};
use super::conveyor;
use super::port;
use crate::packages::boxes::package;

#[derive(Debug, Clone, PayloadCodec)]
pub struct Connect {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub tx: i32,
    pub ty: i32,
    pub tz: i32,
    pub connect: bool,
}

#[derive(Debug, Clone, PayloadCodec)]
pub struct ChainPoint {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub on_chain: bool,
    pub cx: i32,
    pub cy: i32,
    pub cz: i32,
    pub chain_pos: f32,
    /// 0: hang the held package, 1: take one off, 2: the frogport's target.
    pub action: i32,
}

#[derive(Debug, Clone, PayloadCodec)]
pub struct PortConfig {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub address: String,
    pub accepts: bool,
}

static CONNECT: OnceLock<ToServer<Connect>> = OnceLock::new();
static POINT: OnceLock<ToServer<ChainPoint>> = OnceLock::new();
pub static CONFIG: OnceLock<ToServer<PortConfig>> = OnceLock::new();

/// Frogport targets players picked, waiting for the frogport's placement (server).
static PENDING: Mutex<Vec<(u32, Pos, f32, Option<Pos>)>> = Mutex::new(Vec::new());

pub fn register(registrar: &mut dyn Registrar) {
    let mut payloads = registrar.payload_handlers();
    let mut view = payloads.registrar("1");
    let t = view.play_to_server_typed::<Connect>(PayloadId("create:chain_conveyor_connect".into()), |p, cx| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
        receive_connect(host, player, &p);
        Ok(())
    });
    let _ = CONNECT.set(t);
    let t = view.play_to_server_typed::<ChainPoint>(PayloadId("create:chain_package_interaction".into()), |p, cx| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
        receive_point(host, player, &p);
        Ok(())
    });
    let _ = POINT.set(t);
    let t = view.play_to_server_typed::<PortConfig>(PayloadId("create:package_port_configuration".into()), |p, cx| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
        port::configure(host, player, [p.x, p.y, p.z], &p.address, p.accepts);
        Ok(())
    });
    let _ = CONFIG.set(t);
}

fn player_level(host: &dyn Host, player: PlayerRef) -> Option<mod_api::LevelRef> {
    player.entity().level(host)
}

fn near(host: &dyn Host, player: PlayerRef, pos: Pos, range: f64) -> bool {
    player.entity().position(host).is_some_and(|p| {
        let c = pos.map(|v| f64::from(v) + 0.5);
        (0..3).map(|i| (p[i] - c[i]).powi(2)).sum::<f64>() <= range * range
    })
}

/// `ChainConveyorConnectionPacket.applySettings`.
fn receive_connect(host: &mut dyn ServerHost, player: PlayerRef, p: &Connect) {
    let Some(level) = player_level(&*host, player) else { return };
    let (a, b) = ([p.x, p.y, p.z], [p.tx, p.ty, p.tz]);
    let max = chain::MAX_LENGTH + 16.0;
    if !near(&*host, player, a, max) || !conveyor::is_conveyor(&*host, level, a) || !conveyor::is_conveyor(&*host, level, b) {
        return;
    }
    let off = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let creative = player.is_creative(&*host).unwrap_or(false);
    let cost = chain::chain_cost(off);
    if p.connect {
        if chain::connection_problem(a, b).is_some() {
            return;
        }
        if !creative {
            if !conveyor::take_chains(host, player, cost, true) {
                return;
            }
            conveyor::take_chains(host, player, cost, false);
        }
        if !conveyor::connect(host, level, a, b) && !creative {
            conveyor::give_chains(host, player, cost);
        }
        return;
    }
    let linked = conveyor::load(&*host, level, a).is_some_and(|(c, _)| c.connections.contains(&off));
    if !linked {
        return;
    }
    if !creative {
        conveyor::give_chains(host, player, cost);
    }
    conveyor::disconnect_one(host, level, b, chain::neg(off));
    conveyor::disconnect_one(host, level, a, off);
    if let Some(at) = player.entity().position(&*host) {
        let _ = level.play_sound(host, "minecraft:block.chain.break", at, mod_api::SoundSource::Blocks, 1.0, 1.0);
    }
}

/// `ChainPackageInteractionPacket.applySettings`, and the frogport target pick.
fn receive_point(host: &mut dyn ServerHost, player: PlayerRef, p: &ChainPoint) {
    let Some(level) = player_level(&*host, player) else { return };
    let pos = [p.x, p.y, p.z];
    if !near(&*host, player, pos, chain::MAX_LENGTH + 16.0) || !conveyor::is_conveyor(&*host, level, pos) {
        return;
    }
    let connection = p.on_chain.then_some([p.cx, p.cy, p.cz]);
    let living = LivingRef::new(player.entity());
    match p.action {
        0 => {
            let Some(held) = living.hand_item(&*host, Hand::Main) else { return };
            if !package::is_package(&*host, &held) {
                return;
            }
            let mut one = held.clone();
            let _ = one.set_count(1);
            let Some(item) = one.to_nbt(&*host) else { return };
            if !conveyor::hang(host, level, pos, connection, p.chain_pos, item) {
                return;
            }
            if !player.is_creative(&*host).unwrap_or(false) {
                let _ = living.set_hand_item(host, Hand::Main, held.shrink(1));
            }
        }
        1 => {
            let Some(item) = conveyor::take_package(host, level, pos, connection, p.chain_pos) else { return };
            let Some(stack) = package::load(&*host, Some(&mod_api::Tag::Compound(item))) else { return };
            if living.hand_item(&*host, Hand::Main).is_none() {
                let _ = living.set_hand_item(host, Hand::Main, Some(stack));
            } else {
                let _ = player.give_stack(host, stack);
            }
        }
        _ => {
            let mut g = PENDING.lock().unwrap();
            let id = player.entity().id();
            g.retain(|(pl, ..)| *pl != id);
            g.push((id, pos, p.chain_pos, connection));
        }
    }
}

/// The target `player` picked for the frogport they place now.
pub fn take_pending(player: PlayerRef) -> Option<(Pos, f32, Option<Pos>)> {
    let mut g = PENDING.lock().unwrap();
    let id = player.entity().id();
    let i = g.iter().position(|(p, ..)| *p == id)?;
    let (_, a, b, c) = g.remove(i);
    Some((a, b, c))
}

// ---- Client ----

/// A conveyor the client drew lately: its connections, `reversed`, its packages (world point,
/// chain, position) and when it was drawn.
#[derive(Clone)]
pub struct Seen {
    pub connections: Vec<Pos>,
    pub reversed: bool,
    pub packages: Vec<([f64; 3], Option<Pos>, f32)>,
    pub at: i64,
}

static SEEN: Mutex<Option<HashMap<Pos, Seen>>> = Mutex::new(None);

pub fn seen(pos: Pos, s: Seen) {
    SEEN.lock().unwrap().get_or_insert_with(HashMap::new).insert(pos, s);
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Selection {
    pub conveyor: Pos,
    pub chain_pos: f32,
    pub connection: Option<Pos>,
    pub point: [f64; 3],
}

#[derive(Default)]
struct Client {
    selected: Option<Selection>,
    /// The frogport's picked target (`activePackageTarget`, `exactPositionOfTarget`).
    port_target: Option<Selection>,
    /// The first conveyor of a chain being laid (`firstPos`).
    first: Option<(String, Pos)>,
}

static CLIENT: Mutex<Option<Client>> = Mutex::new(None);

fn with_client<R>(f: impl FnOnce(&mut Client) -> R) -> R {
    f(CLIENT.lock().unwrap().get_or_insert_with(Client::default))
}

fn view_vector(yaw: f32, pitch: f32) -> [f64; 3] {
    let (y, p) = ((yaw as f64).to_radians(), (pitch as f64).to_radians());
    [-y.sin() * p.cos(), -p.sin(), y.cos() * p.cos()]
}

/// Where the ray `from + dir * t` (t in 0..=1) enters the box; t.
fn clip(from: [f64; 3], dir: [f64; 3], lo: [f64; 3], hi: [f64; 3]) -> Option<f64> {
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for i in 0..3 {
        if dir[i].abs() < 1e-12 {
            if from[i] < lo[i] || from[i] > hi[i] {
                return None;
            }
            continue;
        }
        let (a, b) = ((lo[i] - from[i]) / dir[i], (hi[i] - from[i]) / dir[i]);
        t0 = t0.max(a.min(b));
        t1 = t1.min(a.max(b));
    }
    (t0 <= t1).then_some(t0)
}

fn held_id(host: &dyn ClientHost, hand: Hand) -> Option<String> {
    let player = host.local_player()?;
    LivingRef::new(player.entity()).hand_item(host, hand).map(|s| s.item().id(host))
}

fn holds_package(host: &dyn ClientHost) -> bool {
    host.local_player()
        .and_then(|p| LivingRef::new(p.entity()).hand_item(host, Hand::Main))
        .is_some_and(|s| package::is_package(host, &s))
}

/// `isActive`.
fn active(host: &dyn ClientHost) -> bool {
    let main = held_id(host, Hand::Main);
    let off = held_id(host, Hand::Off);
    main.as_deref() == Some("create:wrench")
        || off.as_deref() == Some("create:wrench")
        || main.as_deref() == Some(port::BLOCK)
        || holds_package(host)
}

const REACH: f64 = 4.5 + 1.0;

/// The view ray: eye, and its end at reach.
fn ray(host: &dyn ClientHost) -> Option<([f64; 3], [f64; 3])> {
    let camera = host.camera()?;
    let d = view_vector(camera.yaw, camera.pitch);
    Some((camera.position, [d[0] * REACH, d[1] * REACH, d[2] * REACH]))
}

fn crosshair_distance_sq(host: &dyn ClientHost, eye: [f64; 3]) -> f64 {
    match host.crosshair_target() {
        Some(mod_api::CrosshairTarget::Block { hit, .. }) => (0..3).map(|i| (hit.point[i] - eye[i]).powi(2)).sum(),
        _ => f64::MAX,
    }
}

/// `clientTick`: the nearest wheel or chain point the view ray meets before the block it hits.
fn pick(host: &dyn ClientHost, dismantling: bool) -> Option<Selection> {
    let (eye, d) = ray(host)?;
    let mut best = crosshair_distance_sq(host, eye);
    let mut out = None;
    let now = host.level(host.dimension()).and_then(|l| l.game_time(host)).unwrap_or(0);
    let mut g = SEEN.lock().unwrap();
    let map = g.get_or_insert_with(HashMap::new);
    map.retain(|_, s| now - s.at < 60 && now >= s.at);
    for (pos, s) in map.iter() {
        let pos = *pos;
        if !dismantling {
            // `ChainConveyorBB`.
            let lo = [pos[0] as f64 - 0.5, pos[1] as f64, pos[2] as f64 - 0.5];
            let hi = [pos[0] as f64 + 1.5, pos[1] as f64 + 0.5, pos[2] as f64 + 1.5];
            if let Some(t) = clip(eye, d, lo, hi) {
                let hit = [eye[0] + d[0] * t, eye[1] + d[1] * t, eye[2] + d[2] * t];
                let dist = (0..3).map(|i| (hit[i] - eye[i]).powi(2)).sum::<f64>();
                if dist <= best {
                    best = dist;
                    let c = [pos[0] as f64 + 0.5, pos[1] as f64 + 0.25, pos[2] as f64 + 0.5];
                    let diff = [c[0] - hit[0], c[2] - hit[2]];
                    let angle = ((diff[0].atan2(diff[1]).to_degrees() + 360.0 + 180.0) % 360.0) as f32;
                    let chain_pos = (angle / 45.0).round() * 45.0;
                    let r = chain::rotate_y([0.0, 0.0, 0.875], chain_pos as f64);
                    let point = [c[0] + r[0], c[1] + r[1] - 0.125, c[2] + r[2]];
                    out = Some(Selection { conveyor: pos, chain_pos, connection: None, point });
                }
            }
        }
        // `ChainConveyorOBB`.
        for off in &s.connections {
            let st = chain::stats(pos, *off, s.reversed);
            let axis = [st.end[0] - st.start[0], st.end[1] - st.start[1], st.end[2] - st.start[2]];
            let len = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]).sqrt();
            if len < 1e-6 {
                continue;
            }
            let z = [axis[0] / len, axis[1] / len, axis[2] / len];
            let mut x = [z[2], 0.0, -z[0]];
            let xl = (x[0] * x[0] + x[2] * x[2]).sqrt().max(1e-9);
            x = [x[0] / xl, 0.0, x[2] / xl];
            let y = [z[1] * x[2] - z[2] * x[1], z[2] * x[0] - z[0] * x[2], z[0] * x[1] - z[1] * x[0]];
            let to_local = |v: [f64; 3]| {
                [
                    v[0] * x[0] + v[1] * x[1] + v[2] * x[2],
                    v[0] * y[0] + v[1] * y[1] + v[2] * y[2],
                    v[0] * z[0] + v[1] * z[1] + v[2] * z[2],
                ]
            };
            let rel = [eye[0] - st.start[0], eye[1] - st.start[1], eye[2] - st.start[2]];
            let from = to_local(rel);
            let dl = to_local(d);
            let r = 0.175;
            let Some(t) = clip(from, dl, [-r, -r, 0.0], [r, r, len]) else { continue };
            let hit = [eye[0] + d[0] * t, eye[1] + d[1] * t, eye[2] + d[2] * t];
            let dist = (0..3).map(|i| (hit[i] - eye[i]).powi(2)).sum::<f64>();
            if dist > best {
                continue;
            }
            best = dist;
            // `getChainPosition`.
            let dots = ((((off[0] * off[0] + off[1] * off[1] + off[2] * off[2]) as f64).sqrt()) - 3.0).round();
            let along = (from[2] + dl[2] * t).clamp(0.0, len);
            let margin = len - dots;
            let sel = (along - margin).clamp(0.0, (len - margin * 2.0).max(0.0)).round();
            let chain_pos = (sel + margin + 0.025) as f32;
            let p = (chain_pos as f64).clamp(0.0, len);
            let point = [st.start[0] + z[0] * p, st.start[1] + z[1] * p, st.start[2] + z[2] * p];
            out = Some(Selection { conveyor: pos, chain_pos, connection: Some(*off), point });
        }
    }
    out
}

/// `ChainPackageInteractionHandler.onUse`: the hanging package the view ray meets.
fn pick_package(host: &dyn ClientHost) -> Option<(Pos, Option<Pos>, f32)> {
    let (eye, d) = ray(host)?;
    let mut best = crosshair_distance_sq(host, eye);
    let mut out = None;
    let g = SEEN.lock().unwrap();
    for (pos, s) in g.as_ref()?.iter() {
        for (at, conn, chain_pos) in &s.packages {
            let lo = [at[0] - 0.45, at[1] - 0.25 - 0.45, at[2] - 0.45];
            let hi = [at[0] + 0.45, at[1] + 0.25 + 0.45, at[2] + 0.45];
            let Some(t) = clip(eye, d, lo, hi) else { continue };
            let dist = t * t * REACH * REACH;
            if dist <= best {
                best = dist;
                out = Some((*pos, *conn, *chain_pos));
            }
        }
    }
    out
}

fn status(host: &mut dyn ClientHost, key: &str, rgb: Option<u32>) {
    let text = Text::translate(key, Vec::new());
    let text = match rgb {
        Some(c) => crate::ui::colored(text, c, false),
        None => text,
    };
    let _ = host.show_action_bar(text);
}

fn send_point(host: &mut dyn ClientHost, s: &Selection, action: i32) {
    let c = s.connection.unwrap_or([0, 0, 0]);
    if let Some(t) = POINT.get() {
        let _ = t.send(
            host,
            &ChainPoint {
                x: s.conveyor[0],
                y: s.conveyor[1],
                z: s.conveyor[2],
                on_chain: s.connection.is_some(),
                cx: c[0],
                cy: c[1],
                cz: c[2],
                chain_pos: s.chain_pos,
                action,
            },
        );
    }
}

/// Conveyors near the player, found every 10 ticks while picking (`loadedChains` holds every
/// loaded conveyor; the client here knows the ones it drew, which miss those out of view).
fn scan(host: &dyn ClientHost) {
    let Some(level) = host.level(host.dimension()) else { return };
    let now = level.game_time(host).unwrap_or(0);
    if now.rem_euclid(10) != 0 {
        return;
    }
    let Some(player) = host.local_player() else { return };
    let Some(at) = player.entity().position(host) else { return };
    let c = [at[0].floor() as i32, at[1].floor() as i32, at[2].floor() as i32];
    let mut found = Vec::new();
    for dy in -5..=5 {
        for dx in -16..=16 {
            for dz in -16..=16 {
                let p = [c[0] + dx, c[1] + dy, c[2] + dz];
                if conveyor::is_conveyor(host, level, p) {
                    found.push(p);
                }
            }
        }
    }
    for p in found {
        let Some(data) = host.block_entity(level, p).and_then(|e| e.data(host)) else { continue };
        let conv = chain::Conveyor::load(&data);
        let reversed = conveyor::reversed_now(&data, conv.reversed);
        let mut g = SEEN.lock().unwrap();
        let map = g.get_or_insert_with(HashMap::new);
        let packages = map.get(&p).map(|s| s.packages.clone()).unwrap_or_default();
        map.insert(p, Seen { connections: conv.connections, reversed, packages, at: now });
    }
}

pub fn client_tick(host: &mut dyn ClientHost) {
    if active(host) || held_id(host, Hand::Main).is_none() {
        scan(host);
    }
    let sneaking = host.local_player().is_some_and(|p| crate::wrench::sneaking(&*host, p.entity().id() as i32));
    let wrench = held_id(host, Hand::Main).as_deref() == Some("create:wrench");
    let sel = if active(host) { pick(host, wrench && sneaking) } else { None };
    let holds_port = held_id(host, Hand::Main).as_deref() == Some(port::BLOCK);
    with_client(|c| {
        c.selected = sel;
        if !holds_port {
            c.port_target = None;
        }
    });
    // `PackagePortTargetSelectionHandler.tick`: the picked point and whether a frogport placed
    // where the player looks reaches it.
    let target = with_client(|c| c.port_target);
    if let (true, Some(t)) = (holds_port, target)
        && let Some(placed) = aimed_placement(host)
    {
        match port::validate(t.point, placed) {
            None => status(host, "create.package_port.valid", Some(0x9EDE73)),
            Some(key) => status(host, key, Some(0xFF7171)),
        }
    }
    // `ChainConveyorConnectionHandler.clientTick`.
    let first = with_client(|c| c.first.clone());
    if let Some((dim, first)) = first {
        let chain_held = [Hand::Main, Hand::Off].iter().any(|h| held_id(host, *h).as_deref() == Some(conveyor::CHAIN_ITEM));
        let level = host.level(host.dimension());
        let valid = dim == host.dimension() && level.is_some_and(|l| conveyor::is_conveyor(&*host, l, first));
        if !valid {
            with_client(|c| c.first = None);
            status(host, "create.chain_conveyor.selection_cleared", None);
            return;
        }
        if chain_held && let Some(mod_api::CrosshairTarget::Block { pos, .. }) = host.crosshair_target() {
            let pos = [pos.x, pos.y, pos.z];
            if pos == first {
                status(host, "create.chain_conveyor.select_second", None);
            } else if level.is_some_and(|l| conveyor::is_conveyor(&*host, l, pos)) && validate(host, first, pos, true).is_ok() {
                status(host, "create.chain_conveyor.valid_connection", Some(0x55FF55));
            }
        }
    }
}

/// The block a frogport in hand would be placed at (`canBeReplaced` aside: the face's neighbour).
fn aimed_placement(host: &dyn ClientHost) -> Option<Pos> {
    let Some(mod_api::CrosshairTarget::Block { pos, hit, .. }) = host.crosshair_target() else { return None };
    Some([pos.x + hit.face[0], pos.y + hit.face[1], pos.z + hit.face[2]])
}

/// `validateAndConnect` (client): the problem's message key, or Ok with the chain cost.
fn validate(host: &dyn ClientHost, first: Pos, pos: Pos, simulate: bool) -> Result<u32, &'static str> {
    let _ = simulate;
    if let Some(problem) = chain::connection_problem(first, pos) {
        return Err(problem);
    }
    let level = host.level(host.dimension()).ok_or("")?;
    let data = host.block_entity(level, pos).and_then(|e| e.data(host)).unwrap_or_default();
    let target = chain::connections(&data);
    if target.len() >= chain::MAX_CONNECTIONS {
        return Err("create.chain_conveyor.cannot_add_more_connections");
    }
    if target.contains(&[first[0] - pos[0], first[1] - pos[1], first[2] - pos[2]]) {
        return Err("create.chain_conveyor.already_connected");
    }
    let off = [pos[0] - first[0], pos[1] - first[1], pos[2] - first[2]];
    let cost = chain::chain_cost(off);
    let player = host.local_player().ok_or("")?;
    let creative = player.is_creative(host).unwrap_or(false);
    if !creative {
        let have: u32 = player
            .inventory(host)
            .unwrap_or_default()
            .iter()
            .filter(|s| s.item().id(host) == conveyor::CHAIN_ITEM)
            .map(|s| s.count())
            .sum();
        if have < cost {
            return Err("create.chain_conveyor.not_enough_chains");
        }
    }
    Ok(cost)
}

/// `ChainConveyorConnectionHandler.onItemUsedOnBlock` (both sides) and the rest of the uses on
/// a conveyor with a chain. The server only consumes the click (the client sends the packet).
pub fn use_item_on_block(host: HostSide, event: &mut mod_api::UseItemOnBlockEvent<'_>) -> Flow {
    if event.phase != mod_api::UsePhase::ItemBeforeBlock {
        return Flow::Continue;
    }
    let click = event.click;
    let h: &dyn Host = match &host {
        HostSide::Server(h) => &**h,
        HostSide::Client(h) => &**h,
    };
    let held = click.stack.map(|s| s.item().id(h));
    if held.as_deref() != Some(conveyor::CHAIN_ITEM) {
        return Flow::Continue;
    }
    let Some(level) = h.level(click.dimension.key().id()) else { return Flow::Continue };
    if !conveyor::is_conveyor(h, level, click.pos) {
        return Flow::Continue;
    }
    *event.cancellation_result = InteractionResult::Consume;
    let HostSide::Client(host) = host else { return Flow::Cancel };
    let pos = click.pos;
    let connections = host.block_entity(level, pos).and_then(|e| e.data(&*host)).map(|d| chain::connections(&d)).unwrap_or_default();
    if connections.len() >= chain::MAX_CONNECTIONS {
        status(host, "create.chain_conveyor.cannot_add_more_connections", Some(0xFF5555));
        return Flow::Cancel;
    }
    let dim = host.dimension().to_owned();
    let first = with_client(|c| c.first.clone());
    match first {
        Some((d, first)) if d == dim => {
            with_client(|c| c.first = None);
            let sneaking = crate::wrench::sneaking(&*host, click.player_entity_id);
            if sneaking {
                status(host, "create.chain_conveyor.selection_cleared", None);
                return Flow::Cancel;
            }
            if pos == first {
                return Flow::Cancel;
            }
            match validate(host, first, pos, false) {
                Ok(_) => {
                    if let Some(t) = CONNECT.get() {
                        let _ = t.send(
                            host,
                            &Connect { x: first[0], y: first[1], z: first[2], tx: pos[0], ty: pos[1], tz: pos[2], connect: true },
                        );
                    }
                    let _ = host.show_action_bar(Text::literal(""));
                    let play = mod_api::SoundPlay::at(
                        "minecraft:block.chain.place",
                        mod_api::SoundSource::Blocks,
                        pos.map(|v| f64::from(v) + 0.5),
                    )
                    .with_pitch(0.8);
                    let _ = host.play_local_sound(&play, 0);
                }
                Err(key) => {
                    if !key.is_empty() {
                        status(host, key, Some(0xFF5555));
                    }
                    let play = mod_api::SoundPlay::at(
                        "create:deny",
                        mod_api::SoundSource::Blocks,
                        pos.map(|v| f64::from(v) + 0.5),
                    )
                    .with_volume(0.5);
                    let _ = host.play_local_sound(&play, 0);
                }
            }
        }
        _ => {
            with_client(|c| c.first = Some((dim, pos)));
        }
    }
    Flow::Cancel
}

/// `ChainConveyorInteractionHandler.onUse`, `ChainPackageInteractionHandler.onUse` and
/// `ChainConveyorConnectionHandler.onRightClick`, on the use key.
pub fn interaction_key(host: &mut dyn ClientHost, event: &mut mod_api::InteractionKeyMappingTriggeredEvent) -> Flow {
    if event.key != mod_api::InteractionKey::Use || event.hand != Hand::Main {
        return Flow::Continue;
    }
    let main = held_id(host, Hand::Main);
    // `onRightClick`: a sneaking click, or one on another block, clears the first conveyor.
    if main.as_deref() == Some(conveyor::CHAIN_ITEM) && with_client(|c| c.first.is_some()) {
        let sneaking = host.local_player().is_some_and(|p| crate::wrench::sneaking(&*host, p.entity().id() as i32));
        let missed = match host.crosshair_target() {
            Some(mod_api::CrosshairTarget::Block { pos, .. }) => {
                host.level(host.dimension()).is_some_and(|l| !conveyor::is_conveyor(&*host, l, [pos.x, pos.y, pos.z]))
            }
            _ => false,
        };
        if sneaking || missed {
            with_client(|c| c.first = None);
            status(host, "create.chain_conveyor.selection_cleared", None);
            return Flow::Cancel;
        }
        return Flow::Continue;
    }
    if main.is_none() {
        if let Some((pos, connection, chain_pos)) = pick_package(host) {
            let s = Selection { conveyor: pos, chain_pos, connection, point: [0.0; 3] };
            send_point(host, &s, 1);
            return Flow::Cancel;
        }
        return Flow::Continue;
    }
    // Picked again now: the last tick's pick may be from where the player looked before.
    let dismantling = main.as_deref() == Some("create:wrench")
        && host.local_player().is_some_and(|p| crate::wrench::sneaking(&*host, p.entity().id() as i32));
    let sel = if active(host) { pick(host, dismantling) } else { None };
    with_client(|c| c.selected = sel);
    let Some(sel) = sel else { return Flow::Continue };
    if main.as_deref() == Some(port::BLOCK) {
        with_client(|c| c.port_target = Some(sel));
        send_point(host, &sel, 2);
        return Flow::Cancel;
    }
    if holds_package(host) {
        send_point(host, &sel, 0);
        return Flow::Cancel;
    }
    let wrench = main.as_deref() == Some("create:wrench") || held_id(host, Hand::Off).as_deref() == Some("create:wrench");
    let sneaking = host.local_player().is_some_and(|p| crate::wrench::sneaking(&*host, p.entity().id() as i32));
    if wrench && sneaking && let Some(off) = sel.connection {
        let a = sel.conveyor;
        if let Some(t) = CONNECT.get() {
            let _ = t.send(
                host,
                &Connect { x: a[0], y: a[1], z: a[2], tx: a[0] + off[0], ty: a[1] + off[1], tz: a[2] + off[2], connect: false },
            );
        }
        return Flow::Cancel;
    }
    // `ChainConveyorRidingHandler.embark`.
    if super::ride::holds_rideable(host) && !sneaking {
        super::ride::embark(host, &sel);
        return Flow::Cancel;
    }
    Flow::Continue
}

fn outline(lines: &mut Vec<WorldLine>, lo: [f64; 3], hi: [f64; 3], color: u32, width: f32) {
    let c = |i: usize| {
        [
            if i & 1 == 0 { lo[0] } else { hi[0] },
            if i & 2 == 0 { lo[1] } else { hi[1] },
            if i & 4 == 0 { lo[2] } else { hi[2] },
        ]
    };
    for a in 0..8usize {
        for bit in [1usize, 2, 4] {
            if a & bit == 0 {
                lines.push(WorldLine::new(c(a), c(a | bit), color, width, WorldDepth::Tested));
            }
        }
    }
}

fn point_box(lines: &mut Vec<WorldLine>, p: [f64; 3], color: u32) {
    let r = 0.0833;
    outline(lines, [p[0] - r, p[1] - r, p[2] - r], [p[0] + r, p[1] + r, p[2] + r], color, 3.0);
}

/// `highlightConveyor`: an octagon at the wheel's bottom and top.
fn highlight(lines: &mut Vec<WorldLine>, pos: Pos, color: u32) {
    let b = chain::bottom_centre(pos);
    for y in [0.0, 1.0] {
        let at = |deg: f64| {
            let r = chain::rotate_y([0.0, 0.125 + y * 0.75, 1.25], deg);
            [b[0] + r[0], b[1] + r[1], b[2] + r[2]]
        };
        let mut prev = at(-22.5);
        for i in 0..8 {
            let v = at(22.5 + i as f64 * 45.0);
            lines.push(WorldLine::new(prev, v, color, 2.0, WorldDepth::Tested));
            prev = v;
        }
    }
}

pub fn world_draw(host: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
    let mut lines = Vec::new();
    let (selected, target, first) = with_client(|c| (c.selected, c.port_target, c.first.clone()));
    let wrench = held_id(host, Hand::Main).as_deref() == Some("create:wrench");
    if let Some(s) = selected
        && !wrench
    {
        point_box(&mut lines, s.point, 0xFFFF_FFFF);
    }
    if let Some(t) = target {
        let valid = aimed_placement(host).is_some_and(|p| port::validate(t.point, p).is_none());
        let color = if valid { 0xFF9E_DE73 } else { 0xFFFF_7171 };
        point_box(&mut lines, t.point, color);
        if let Some(p) = aimed_placement(host) {
            let lo = [p[0] as f64 + 0.125, p[1] as f64, p[2] as f64 + 0.125];
            let hi = [p[0] as f64 + 0.875, p[1] as f64, p[2] as f64 + 0.875];
            outline(&mut lines, lo, hi, color, 1.0);
            lines.push(WorldLine::new([p[0] as f64 + 0.5, p[1] as f64, p[2] as f64 + 0.5], t.point, color, 1.0, WorldDepth::Tested));
        }
    }
    if let Some((dim, first)) = first
        && dim == host.dimension()
    {
        let mut color = 0xFFFF_FFFF;
        if let Some(mod_api::CrosshairTarget::Block { pos, .. }) = host.crosshair_target() {
            let pos = [pos.x, pos.y, pos.z];
            let is_conv = host.level(host.dimension()).is_some_and(|l| conveyor::is_conveyor(host, l, pos));
            if pos != first && is_conv {
                color = if validate(host, first, pos, true).is_ok() { 0xFF95_CD41 } else { 0xFFEA_5C2B };
                highlight(&mut lines, pos, color);
                let from = [pos[0] as f64 + 0.5, pos[1] as f64 + 0.5, pos[2] as f64 + 0.5];
                let to = [first[0] as f64 + 0.5, first[1] as f64 + 0.5, first[2] as f64 + 0.5];
                let d = [from[0] - to[0], from[1] - to[1], from[2] - to[2]];
                let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
                if l >= 1.0 {
                    let n = [d[0] / l, d[1] / l, d[2] / l];
                    let from = [from[0] - n[0] * 0.5, from[1] - n[1] * 0.5, from[2] - n[2] * 0.5];
                    let to = [to[0] + n[0] * 0.5, to[1] + n[1] * 0.5, to[2] + n[2] * 0.5];
                    let side = [-n[2], 0.0, n[0]];
                    let sl = (side[0] * side[0] + side[2] * side[2]).sqrt().max(1e-9);
                    let side = [side[0] / sl * 0.875, 0.0, side[2] / sl * 0.875];
                    for s in [1.0, -1.0] {
                        let a = [from[0] + side[0] * s, from[1], from[2] + side[2] * s];
                        let b = [to[0] + side[0] * s, to[1], to[2] + side[2] * s];
                        lines.push(WorldLine::new(a, b, color, 1.0, WorldDepth::Tested));
                    }
                }
            }
        }
        highlight(&mut lines, first, color);
    }
    if !lines.is_empty() {
        let _ = event.draw.lines(&lines);
    }
}
