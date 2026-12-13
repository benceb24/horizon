//! Using a carried inventory (`ContraptionHandlerClient.rightClickingOnContraptionsGetsHandledLocally`,
//! `ContraptionInteractionPacket`, `MountedStorageInteraction`): a player's use aimed at a
//! chest, barrel, shulker box, dispenser, dropper or hopper a contraption carries opens it, as
//! Create's mounted storage menu does.
//!
//! The client casts the view ray against the carried inventories of the structures it was sent
//! (their local positions are in the structure's data, `Storage`), and when one is nearer than
//! the block the crosshair is on, it sends `create:contraption_interact` instead of the click.
//! The server opens a chest menu over a copy of that inventory and writes the menu's slots back
//! into the structure each tick while it is open and when it closes.

use std::sync::{Mutex, OnceLock};

use mod_api::{
    ClientHost, HostTransaction, ItemPlace, ItemResource, ItemStack, MenuReplace, Transaction, MovingStructureId, PayloadCodec, PayloadId, PlayerRef,
    Registrar, ServerHost, Text, ToServer, VarInt, quaternion_inverse, quaternion_rotate,
};

use super::storage;

#[derive(Debug, Clone, PayloadCodec)]
pub struct Packet {
    pub structure: i64,
    pub x: VarInt,
    pub y: VarInt,
    pub z: VarInt,
}

static SEND: OnceLock<ToServer<Packet>> = OnceLock::new();
/// Each player's last carried-block click: structure, local position, game time.
static LAST_CLICK: std::sync::Mutex<Vec<(u128, i64, [i32; 3], i64)>> = std::sync::Mutex::new(Vec::new());

/// Menus open on carried inventories, by player: window, structure, local position.
static OPEN: Mutex<Vec<(u128, i32, MovingStructureId, [i32; 3])>> = Mutex::new(Vec::new());

/// `ServerPlayer.canInteractWithBlock`'s reach and some: how far a carried inventory may be.
const REACH: f64 = 8.0;

pub fn register(registrar: &mut dyn Registrar) {
    let mut payloads = registrar.payload_handlers();
    let mut view = payloads.registrar("1");
    let token = view.play_to_server_typed::<Packet>(
        PayloadId("create:contraption_interact".into()),
        |packet, cx| {
            let player = cx.player().map_err(|e| format!("{e:?}"))?;
            let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
            receive(host, player, &packet);
            Ok(())
        },
    );
    let _ = SEND.set(token);
}

/// The view's direction from yaw and pitch (`Entity.calculateViewVector`).
fn view_vector(yaw: f32, pitch: f32) -> [f64; 3] {
    let (y, p) = ((yaw as f64).to_radians(), (pitch as f64).to_radians());
    [-y.sin() * p.cos(), -p.sin(), y.cos() * p.cos()]
}

/// Where a ray from `from` along `dir` enters the unit box at `p`, in ray lengths.
fn enter_box(from: [f64; 3], dir: [f64; 3], p: [i32; 3]) -> Option<f64> {
    let (mut lo, mut hi) = (0.0f64, f64::INFINITY);
    for i in 0..3 {
        let (a, b) = (p[i] as f64, p[i] as f64 + 1.0);
        if dir[i].abs() < 1e-12 {
            if from[i] < a || from[i] > b {
                return None;
            }
            continue;
        }
        let (t0, t1) = ((a - from[i]) / dir[i], (b - from[i]) / dir[i]);
        lo = lo.max(t0.min(t1));
        hi = hi.min(t0.max(t1));
    }
    (lo <= hi).then_some(lo)
}

/// The carried inventory (or carried block a feature takes clicks on,
/// `Feature::structure_targets`) the view ray reaches first within `reach`: its structure, local
/// position and distance.
pub fn aimed(host: &dyn ClientHost, reach: f64) -> Option<(MovingStructureId, [i32; 3], f64)> {
    let camera = host.camera()?;
    let eye = camera.position;
    let dir = view_vector(camera.yaw, camera.pitch);
    let mut best: Option<(MovingStructureId, [i32; 3], f64)> = None;
    for s in host.client_structures() {
        let mut locals = storage::locals_of(&s.data);
        for f in crate::features::FEATURES {
            locals.extend(f.structure_targets(&s.data));
        }
        if locals.is_empty() {
            continue;
        }
        let from = s.to_local(eye);
        let d = quaternion_rotate(quaternion_inverse(s.pose.rotation), dir);
        for p in locals {
            if let Some(t) = enter_box(from, d, p)
                && t <= reach
                && best.is_none_or(|b| t < b.2)
            {
                best = Some((s.id, p, t));
            }
        }
    }
    best
}

/// A use on the client: true when it went to a carried inventory nearer than `block` (the
/// distance to the block the click is on, if any).
pub fn client_use(host: &mut dyn ClientHost, block: Option<f64>) -> bool {
    let Some((sid, p, t)) = aimed(&*host, 5.0) else {
        return false;
    };
    if block.is_some_and(|b| b < t) {
        return false;
    }
    if let Some(token) = SEND.get() {
        let packet = Packet {
            structure: sid.raw() as i64,
            x: VarInt(p[0]),
            y: VarInt(p[1]),
            z: VarInt(p[2]),
        };
        let _ = token.send(host, &packet);
    }
    true
}

fn receive(host: &mut dyn ServerHost, player: PlayerRef, packet: &Packet) {
    if packet.structure <= 0 {
        return;
    }
    let sid = MovingStructureId::from_raw(packet.structure as u64);
    let local = [packet.x.0, packet.y.0, packet.z.0];
    let Some(info) = host.structure_info(sid) else {
        return;
    };
    // One click, once: an empty-handed use reaches the client once per hand
    // (`right_click_empty`), and a second packet would undo a toggle.
    let now = info
        .level
        .id(&*host)
        .and_then(|d| host.level(&d))
        .and_then(|l| l.game_time(&*host))
        .unwrap_or(0);
    {
        let uuid = player.uuid();
        let mut last = LAST_CLICK.lock().unwrap();
        if last
            .iter()
            .any(|e| e.0 == uuid && e.1 == packet.structure && e.2 == local && now - e.3 <= 1)
        {
            return;
        }
        last.retain(|e| e.0 != uuid);
        last.push((uuid, packet.structure, local, now));
    }
    let storage = storage::locals_of(&info.data).contains(&local);
    let feature = (!storage)
        .then(|| {
            crate::features::FEATURES
                .iter()
                .find(|f| f.structure_targets(&info.data).contains(&local))
        })
        .flatten();
    if !storage && feature.is_none() {
        return;
    }
    let Some(at) = player.entity().position(&*host) else {
        return;
    };
    let centre = info.to_world(local.map(|v| v as f64 + 0.5));
    let d2: f64 = (0..3).map(|i| (centre[i] - at[i]).powi(2)).sum();
    if d2 > REACH * REACH {
        return;
    }
    if let Some(f) = feature {
        f.structure_click(host, player, sid, local);
        return;
    }
    let Some(m) = storage::mounted(&*host, sid, &[local]).into_iter().next() else {
        return;
    };
    let rows = m.slots.len().div_ceil(9).clamp(1, 6) as u8;
    let path = m.block.split(':').nth(1).unwrap_or("chest").to_owned();
    let title = Text::translate(&format!("block.minecraft.{path}"), Vec::new());
    let uuid = player.uuid();
    if let Ok(Some(window)) =
        host.open_menu(uuid, rows, title, m.slots.clone(), MenuReplace::CloseFirst)
    {
        let mut open = OPEN.lock().unwrap();
        open.retain(|o| o.0 != uuid);
        open.push((uuid, window, sid, local));
    }
}

/// Copies the open menus' slots back into their structures; closes the menus whose structure
/// went away. Once a server tick.
pub fn tick(host: &mut dyn ServerHost) {
    let open: Vec<_> = OPEN.lock().unwrap().clone();
    let mut keep = Vec::new();
    for (uuid, window, sid, local) in open {
        if host.structure_info(sid).is_none() {
            if host.menu(uuid, window).is_some() {
                host.close_menu(uuid);
            }
            continue;
        }
        if !sync(host, uuid, window, sid, local) {
            continue;
        }
        keep.push((uuid, window, sid, local));
    }
    *OPEN.lock().unwrap() = keep;
}

fn max_of(host: &mut dyn ServerHost, s: &ItemStack) -> u32 {
    host.max_stack_size(s.item()).unwrap_or(64)
}

/// Replaces what is at `place` with `new`.
fn put(host: &mut dyn ServerHost, tx: &Transaction, place: ItemPlace, new: Option<ItemStack>) {
    if let Some(old) = place.stack(host) {
        let _ = place.extract(host, tx, &ItemResource::of(&old), old.count());
    }
    if let Some(n) = new {
        let _ = place.insert(host, tx, &ItemResource::of(&n), n.count());
    }
}

fn with_count(s: &ItemStack, n: u32) -> Option<ItemStack> {
    (n > 0).then(|| {
        let mut c = s.clone();
        let _ = c.set_count(n);
        c
    })
}

fn same(a: &ItemStack, b: &ItemStack) -> bool {
    ItemResource::of(a) == ItemResource::of(b)
}

/// `AbstractContainerMenu.doClick` on a chest menu of `size` slots, the player's 27 then 9
/// after them: what a click does when the game leaves it to the mod.
pub fn clicked(host: &mut dyn ServerHost, uuid: u128, window: i32, slot: i32, button: i32, mode: i32) {
    let Some(&(_, _, sid, local)) = OPEN
        .lock()
        .unwrap()
        .iter()
        .find(|o| o.0 == uuid && o.1 == window)
    else {
        return;
    };
    let Some(menu) = host.menu(uuid, window) else {
        return;
    };
    let size = storage::mounted(&*host, sid, &[local])
        .first()
        .map_or(0, |m| m.slots.len());
    let total = size + 36;
    if slot < 0 || slot as usize >= total {
        return;
    }
    let i = slot as usize;
    let at = |i: usize| ItemPlace::MenuSlot { menu, slot: i };
    let cursor = ItemPlace::PlayerCursor { menu };
    let _ = host.transaction(|host, tx| {
        let here = at(i).stack(host);
        match mode {
            // PICKUP: left takes, puts, merges or swaps; right takes half or puts one.
            0 => {
                let held = cursor.stack(host);
                match (held, here) {
                    (None, Some(s)) => {
                        let take = if button == 1 { s.count().div_ceil(2) } else { s.count() };
                        put(host, tx, cursor, with_count(&s, take));
                        put(host, tx, at(i), with_count(&s, s.count() - take));
                    }
                    (Some(c), None) => {
                        let n = if button == 1 { 1 } else { c.count() };
                        let n = n.min(max_of(host, &c));
                        put(host, tx, at(i), with_count(&c, n));
                        put(host, tx, cursor, with_count(&c, c.count() - n));
                    }
                    (Some(c), Some(s)) if same(&c, &s) => {
                        let room = max_of(host, &s).saturating_sub(s.count());
                        let n = if button == 1 { 1.min(room) } else { c.count().min(room) };
                        put(host, tx, at(i), with_count(&s, s.count() + n));
                        put(host, tx, cursor, with_count(&c, c.count() - n));
                    }
                    (Some(c), Some(s)) => {
                        put(host, tx, at(i), Some(c));
                        put(host, tx, cursor, Some(s));
                    }
                    (None, None) => {}
                }
            }
            // QUICK_MOVE: across, merging first (`quickMoveStack`, `moveItemStackTo`).
            1 => {
                let Some(s) = here else { return Ok(()) };
                let range: Vec<usize> = if i < size {
                    (size..total).rev().collect()
                } else {
                    (0..size).collect()
                };
                let max = max_of(host, &s);
                let mut left = s.count();
                for merge in [true, false] {
                    for &j in &range {
                        if left == 0 {
                            break;
                        }
                        match at(j).stack(host) {
                            Some(t) if merge && same(&t, &s) && t.count() < max => {
                                let n = left.min(max - t.count());
                                put(host, tx, at(j), with_count(&t, t.count() + n));
                                left -= n;
                            }
                            None if !merge => {
                                put(host, tx, at(j), with_count(&s, left.min(max)));
                                left -= left.min(max);
                            }
                            _ => {}
                        }
                    }
                }
                put(host, tx, at(i), with_count(&s, left));
            }
            // SWAP with hotbar slot `button`.
            2 if (0..9).contains(&button) => {
                let h = size + 27 + button as usize;
                if h != i {
                    let other = at(h).stack(host);
                    put(host, tx, at(h), here);
                    put(host, tx, at(i), other);
                }
            }
            _ => {}
        }
        Ok::<(), ()>(())
    });
    let _ = sync(host, uuid, window, sid, local);
}

/// The menu `window` closed: its slots go back a last time.
pub fn closed(host: &mut dyn ServerHost, uuid: u128, window: i32) {
    let entry = {
        let mut open = OPEN.lock().unwrap();
        let found = open.iter().position(|o| o.0 == uuid && o.1 == window);
        found.map(|i| open.remove(i))
    };
    if let Some((uuid, window, sid, local)) = entry {
        let _ = sync(host, uuid, window, sid, local);
    }
}

/// Writes the menu's slots into the carried inventory when they differ; false when the menu
/// is no longer open.
fn sync(
    host: &mut dyn ServerHost,
    uuid: u128,
    window: i32,
    sid: MovingStructureId,
    local: [i32; 3],
) -> bool {
    let Some(menu) = host.menu(uuid, window) else {
        return false;
    };
    let Some(mut m) = storage::mounted(&*host, sid, &[local]).into_iter().next() else {
        return false;
    };
    let mut changed = false;
    for i in 0..m.slots.len() {
        let now = ItemPlace::MenuSlot { menu, slot: i }.stack(host);
        let same = match (&now, &m.slots[i]) {
            (None, None) => true,
            (Some(a), Some(b)) => a.count() == b.count() && mod_api::ItemResource::of(a) == mod_api::ItemResource::of(b),
            _ => false,
        };
        if !same {
            m.slots[i] = now;
            changed = true;
        }
    }
    if changed {
        let _ = m.save(host, sid);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ray_enters_the_box_it_points_at() {
        let t = enter_box([0.5, 0.5, -2.0], [0.0, 0.0, 1.0], [0, 0, 0]).unwrap();
        assert!((t - 2.0).abs() < 1e-9);
        assert!(enter_box([0.5, 2.5, -2.0], [0.0, 0.0, 1.0], [0, 0, 0]).is_none());
        let v = view_vector(0.0, 0.0);
        assert!((v[2] - 1.0).abs() < 1e-9);
    }
}
