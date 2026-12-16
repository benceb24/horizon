//! Riding a chain conveyor (`ChainConveyorRidingHandler`, `ServerboundChainConveyorRidingPacket`):
//! a use on a chain point with a wrench (`#create:chain_rideable`) hangs the player from it; each
//! client tick the player is pulled towards the moving point, round the wheel and along a chain
//! towards where they look, then round the next wheel. Sneaking, letting go of the wrench, the
//! chain going away or falling behind lets go.
//!
//! The server half resets the rider's fall distance (Create also resets the "floating" kick
//! counters, which mods can't reach, and tells others to draw the player hanging, which isn't
//! ported).

use std::sync::{Mutex, OnceLock};

use mod_api::{ClientHost, Hand, LivingRef, PayloadCodec, PayloadId, PlayerRef, Registrar, ServerHost, SoundPlay, Text, ToServer};

use super::chain::{self, Pos};
use super::conveyor;
use super::select::Selection;
use crate::kinetics::world::{SPEED, get_f32};

#[derive(Debug, Clone, PayloadCodec)]
pub struct Riding {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub stop: bool,
}

static RIDING: OnceLock<ToServer<Riding>> = OnceLock::new();

pub fn register(registrar: &mut dyn Registrar) {
    let mut payloads = registrar.payload_handlers();
    let mut view = payloads.registrar("1");
    let t = view.play_to_server_typed::<Riding>(PayloadId("create:chain_conveyor_riding".into()), |p, cx| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
        receive(host, player, &p);
        Ok(())
    });
    let _ = RIDING.set(t);
}

/// `applySettings` (in `maxRange`, twice the longest chain, of a conveyor).
fn receive(host: &mut dyn ServerHost, player: PlayerRef, p: &Riding) {
    let pos = [p.x, p.y, p.z];
    let Some(level) = player.entity().level(&*host) else { return };
    if !conveyor::is_conveyor(&*host, level, pos) {
        return;
    }
    let range = chain::MAX_LENGTH * 2.0;
    let near = player.entity().position(&*host).is_some_and(|at| {
        let c = pos.map(|v| f64::from(v) + 0.5);
        (0..3).map(|i| (at[i] - c[i]).powi(2)).sum::<f64>() <= range * range
    });
    if near {
        let _ = player.entity().set_fall_distance(host, 0.0);
    }
}

struct Ride {
    conveyor: Pos,
    chain_pos: f32,
    connection: Option<Pos>,
    flipped: bool,
    catching_up: i32,
    ticks: u64,
}

static RIDE: Mutex<Option<Ride>> = Mutex::new(None);

fn ui_sound(host: &dyn ClientHost, id: &str, volume: f32, pitch: f32) {
    let _ = host.play_local_sound(&SoundPlay::ui(id).with_volume(volume).with_pitch(pitch), 0);
}

fn conveyor_data(host: &dyn ClientHost, pos: Pos) -> Option<(chain::Conveyor, mod_api::Compound)> {
    let level = host.level(host.dimension())?;
    conveyor::load(host, level, pos)
}

/// `isHolding(CHAIN_RIDEABLE)`: a wrench in either hand.
pub fn holds_rideable(host: &dyn ClientHost) -> bool {
    use crate::processing::recipes::TagCheck;
    let Some(player) = host.local_player() else { return false };
    let living = LivingRef::new(player.entity());
    [Hand::Main, Hand::Off].into_iter().any(|h| {
        living.hand_item(host, h).is_some_and(|s| {
            let id = s.item().id(host);
            crate::processing::items::HostTags(host).item_in_tag(&id, "create:chain_rideable") || id == "create:wrench"
        })
    })
}

/// `embark`.
pub fn embark(host: &mut dyn ClientHost, sel: &Selection) {
    let flipped = conveyor_data(host, sel.conveyor).is_some_and(|(_, d)| get_f32(&d, SPEED) < 0.0);
    *RIDE.lock().unwrap() =
        Some(Ride { conveyor: sel.conveyor, chain_pos: sel.chain_pos, connection: sel.connection, flipped, catching_up: 20, ticks: 0 });
    let mut key = Text::literal("");
    key.content = mod_api::text::TextContent::Keybind("key.sneak".into());
    let _ = host.show_action_bar(Text::translate("mount.onboard", vec![key]));
    ui_sound(host, "minecraft:block.chain.hit", 1.0, 0.5);
}

fn send(host: &mut dyn ClientHost, pos: Pos, stop: bool) {
    if let Some(t) = RIDING.get() {
        let _ = t.send(host, &Riding { x: pos[0], y: pos[1], z: pos[2], stop });
    }
}

/// `stopRiding`.
fn stop(host: &mut dyn ClientHost, ride: &mut Option<Ride>) {
    if let Some(r) = ride.take() {
        send(host, r.conveyor, true);
    }
    ui_sound(host, "minecraft:block.chain.hit", 0.75, 0.35);
}

pub fn riding() -> bool {
    RIDE.lock().unwrap().is_some()
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn norm(v: [f64; 3]) -> [f64; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if l < 1.0e-4 { [0.0; 3] } else { [v[0] / l, v[1] / l, v[2] / l] }
}

/// `clientTick`.
pub fn client_tick(host: &mut dyn ClientHost) {
    let mut guard = RIDE.lock().unwrap();
    if guard.is_none() || host.is_paused() {
        return;
    }
    if !holds_rideable(host) {
        stop(host, &mut guard);
        return;
    }
    let Some(player) = host.local_player() else { return };
    let entity = player.entity();
    let sneaking = entity.is_shift_key_down(&*host).unwrap_or(false);
    let Some((c, data)) = guard.as_ref().and_then(|r| conveyor_data(host, r.conveyor)) else {
        stop(host, &mut guard);
        return;
    };
    if sneaking {
        stop(host, &mut guard);
        return;
    }
    let r = guard.as_mut().unwrap();
    if let Some(off) = r.connection
        && !c.connections.contains(&off)
    {
        stop(host, &mut guard);
        return;
    }
    let (Some(at), Some(bb)) = (entity.position(&*host), entity.bounding_box(&*host)) else { return };
    let player_at = [at[0], at[1] + (bb[1][1] - bb[0][1]) + 0.5, at[2]];
    let look = entity.rotation(&*host).map_or([0.0, 0.0, 1.0], |[yaw, pitch]| {
        let (y, p) = (f64::from(yaw).to_radians(), f64::from(pitch).to_radians());
        [-y.sin() * p.cos(), -p.sin(), y.cos() * p.cos()]
    });
    update_target(host, r, &c, &data, look);
    let Some((c2, data2)) = conveyor_data(host, r.conveyor) else { return };
    let reversed = conveyor::reversed_now(&data2, c2.reversed);
    let target = match r.connection {
        Some(off) => {
            let s = chain::stats(r.conveyor, off, reversed);
            let d = norm(sub(s.end, s.start));
            let t = f64::from(s.length.min(r.chain_pos));
            [s.start[0] + d[0] * t, s.start[1] + d[1] * t, s.start[2] + d[2] * t]
        }
        None => {
            let b = chain::bottom_centre(r.conveyor);
            let v = chain::rotate_y([0.0, 0.25, 1.0], f64::from(r.chain_pos));
            [b[0] + v[0], b[1] + v[1], b[2] + v[2]]
        }
    };
    if r.catching_up > 0 {
        r.catching_up -= 1;
    }
    let diff = sub(target, player_at);
    let length = (diff[0] * diff[0] + diff[1] * diff[1] + diff[2] * diff[2]).sqrt();
    if r.catching_up != 0 || !(length > 3.0) && !(diff[1] < -1.0) {
        let v = entity.velocity(&*host).unwrap_or([0.0; 3]);
        host.set_local_player_velocity([v[0] * 0.75 + diff[0] * 0.25, v[1] * 0.75 + diff[1] * 0.25, v[2] * 0.75 + diff[2] * 0.25]);
        r.ticks += 1;
        if r.ticks % 10 == 0 {
            let pos = r.conveyor;
            send(host, pos, false);
        }
    } else {
        stop(host, &mut guard);
    }
}

/// `updateTargetPosition` (the server's tick rate taken as normal).
fn update_target(host: &dyn ClientHost, r: &mut Ride, c: &chain::Conveyor, data: &mod_api::Compound, look: [f64; 3]) {
    let rpm = get_f32(data, SPEED);
    let speed = rpm / 360.0;
    let radius = 1.5f32;
    let distance = speed.abs();
    let degrees = speed / (std::f32::consts::PI * radius) * 360.0;
    let reversed = conveyor::reversed_now(data, c.reversed);
    match r.connection {
        Some(off) => {
            let s = chain::stats(r.conveyor, off, reversed);
            if r.flipped != (rpm < 0.0) {
                r.flipped = rpm < 0.0;
                r.conveyor = [r.conveyor[0] + off[0], r.conveyor[1] + off[1], r.conveyor[2] + off[2]];
                r.chain_pos = s.length - r.chain_pos;
                r.connection = Some(chain::neg(off));
                return;
            }
            r.chain_pos = (r.chain_pos + distance).min(s.length);
            if r.chain_pos >= s.length {
                let next = [r.conveyor[0] + off[0], r.conveyor[1] + off[1], r.conveyor[2] + off[2]];
                if conveyor_data(host, next).is_some() {
                    r.chain_pos = chain::wrap_angle(s.tangent + 180.0 + 70.0 * if reversed { -1.0 } else { 1.0 });
                    r.conveyor = next;
                    r.connection = None;
                }
            }
        }
        None => {
            let prev = r.chain_pos;
            r.chain_pos = chain::wrap_angle(r.chain_pos + degrees);
            let look = norm(look);
            let mut nearest: Option<Pos> = None;
            let mut best = f64::MAX;
            for conn in &c.connections {
                let n = norm(conn.map(f64::from));
                let d = sub(n, look);
                let diff = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
                if !(diff > best) {
                    nearest = Some(*conn);
                    best = diff;
                }
            }
            if let Some(n) = nearest {
                let off_branch = chain::stats(r.conveyor, n, reversed).tangent;
                if chain::loop_threshold_crossed(r.chain_pos, prev, off_branch, reversed) {
                    r.chain_pos = 0.0;
                    r.connection = Some(n);
                }
            }
        }
    }
}
