//! The stock link (`PackagerLinkBlock`, `PackagerLinkBlockEntity`, the global
//! `LogisticallyLinkedBehaviour`): hung on a packager, it puts that packager's inventory into its
//! network. Redstone power is its priority (lowest first); at 15 it is switched off.
//!
//! Block entity data, Create's keys: `Freq` (network UUID), `Power` (redstone power),
//! `Added` (joined the saved network), `PlacedBy` (owner UUID). The port adds `HorizonPulse`
//! (game time of the last flash, for the bulb).

use std::sync::Mutex;

use mod_api::{Compound, Host, LevelRef, ServerHost, Tag};

use super::logistics::{self, uuid_of, uuid_tag};
use crate::kinetics::geometry::Dir;
use crate::packages::boxes::packager;

pub const STOCK_LINK: &str = "create:stock_link";
/// `AllBlockEntityTypes.PACKAGER_LINK`.
pub const BE_TYPE: &str = "create:packager_link";

pub const FREQ: &str = "Freq";
pub const POWER: &str = "Power";
pub const ADDED: &str = "Added";
pub const PLACED_BY: &str = "PlacedBy";
pub const PULSE: &str = "HorizonPulse";

fn offset(p: [i32; 3], d: Dir) -> [i32; 3] {
    let n = d.normal();
    [p[0] + n[0], p[1] + n[1], p[2] + n[2]]
}

/// `getConnectedDirection` of the stock link at `pos`: up on a floor, down on a ceiling, its
/// facing on a wall. The packager is the other way.
pub fn connected(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<Dir> {
    let face = level.block_property(host, pos, "face")?;
    let facing = level.block_property(host, pos, "facing").and_then(|f| Dir::parse(&f)).unwrap_or(Dir::North);
    Some(crate::redstone::logic::lever::connected(&face, facing))
}

pub fn is_stock_link(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    level.block(host, pos).is_some_and(|b| b.id(host) == STOCK_LINK)
}

/// The network of the block entity at `pos` (`Freq`), any linked block.
pub fn freq_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<u128> {
    let data = host.block_entity(level, pos)?.data(host)?;
    uuid_of(data.get(&FREQ.into()))
}

/// `isValidLink`: a stock link of network `id` is still at `pos`.
pub fn is_link_of(host: &dyn Host, dim: &str, pos: [i32; 3], id: u128) -> bool {
    let Some(level) = host.level(dim) else { return false };
    is_stock_link(host, level, pos) && freq_at(host, level, pos) == Some(id)
}

/// `getPackager`: the packager (not a re-packager) the link hangs on, unless it is switched
/// off (power 15).
pub fn packager_of(host: &dyn Host, level: LevelRef, pos: [i32; 3], power: i32) -> Option<[i32; 3]> {
    if power == 15 {
        return None;
    }
    let source = offset(pos, connected(host, level, pos)?.opposite());
    level.block(host, source).is_some_and(|b| b.id(host) == packager::PACKAGER).then_some(source)
}

/// `getPower`: the strongest signal from any side but the packager's.
pub fn power(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> i32 {
    let Some(conn) = connected(host, level, pos) else { return 0 };
    let mut power = 0;
    for d in Dir::ALL {
        if d.opposite() == conn {
            continue;
        }
        let s = level.signal(host, offset(pos, d), crate::logistics::funnel::api_dir(d)).unwrap_or(0);
        power = power.max(s);
    }
    power
}

/// `PackagerBlockEntity.recheckIfLinksPresent`: a packager's `linked` follows whether a stock
/// link hangs on it.
pub fn recheck_packager(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    if !level.block(&*host, pos).is_some_and(|b| b.id(&*host) == packager::PACKAGER) {
        return;
    }
    let should = Dir::ALL
        .iter()
        .any(|&d| is_stock_link(&*host, level, offset(pos, d)) && connected(&*host, level, offset(pos, d)) == Some(d));
    let is = level.block_property(&*host, pos, "linked").as_deref() == Some("true");
    if should != is {
        crate::kinetics::world::set_property(host, level, pos, "linked", if should { "true" } else { "false" });
    }
}

/// `WiFiEffectPacket` → `playEffect`: the link chirps, sends its wave and its bulb lights.
pub fn flash(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    if !is_stock_link(&*host, level, pos) {
        return;
    }
    crate::fx::play_at_block(host, level, crate::fx::sounds::STOCK_LINK, pos, 0.75, 1.25);
    let face = level.block_property(&*host, pos, "face").unwrap_or_else(|| "floor".into());
    let facing = level.block_property(&*host, pos, "facing").and_then(|f| Dir::parse(&f)).unwrap_or(Dir::South);
    let f = if face == "floor" { 1.0 } else { -1.0 };
    let mut at = pos.map(|v| f64::from(v) + 0.5);
    if face == "wall" {
        at[1] += 0.25;
    }
    let n = facing.normal();
    for i in 0..3 {
        at[i] += f64::from(n[i]) * f * 0.125;
    }
    wifi(host, level, at, face == "ceiling");
    let now = level.game_time(&*host).unwrap_or(0);
    if let Some(e) = host.block_entity(level, pos)
        && let Some(mut data) = e.data(&*host)
    {
        data.insert(PULSE.into(), Tag::Long(now));
        let _ = e.replace_data(host, data);
        crate::features::shared().kinetics.sync(level.dimension_id(), pos);
    }
}

/// `WiFiParticle` at `at` (upside down under a ceiling link).
pub fn wifi(host: &mut dyn ServerHost, level: LevelRef, at: [f64; 3], down: bool) {
    if let Some(options) = super::wifi_particle() {
        let _ = crate::fx::send(host, level, &options, None, at, [1.0, if down { -1.0 } else { 1.0 }, 1.0], 1.0, 0);
    }
}

// --- What the level tick does for links. ---

/// Links whose neighbours changed (`neighborChanged`): power and `POWERED` are read again.
pub static CHANGED: Mutex<Vec<(String, [i32; 3])>> = Mutex::new(Vec::new());
/// Links that haven't joined their saved network yet (`initialize` with `addedGlobally` false).
pub static INIT: Mutex<Vec<(String, [i32; 3])>> = Mutex::new(Vec::new());
/// Links removed (`destroy`): `(pos, network)`; the level they were in is the one where the
/// network lists the spot and no link of it is there any more.
pub static REMOVED: Mutex<Vec<([i32; 3], u128, u32)>> = Mutex::new(Vec::new());

fn take(queue: &Mutex<Vec<(String, [i32; 3])>>, dim: &str) -> Vec<[i32; 3]> {
    let mut q = queue.lock().unwrap();
    let (mine, rest): (Vec<_>, Vec<_>) = q.drain(..).partition(|(d, _)| d == dim);
    *q = rest;
    let mut out: Vec<[i32; 3]> = mine.into_iter().map(|(_, p)| p).collect();
    out.sort();
    out.dedup();
    out
}

/// Reads the link's power again (`neighborChanged` → `redstonePowerChanged`).
fn repower(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], now: i64) {
    let power = power(&*host, level, pos);
    let powered = power > 0;
    if (level.block_property(&*host, pos, "powered").as_deref() == Some("true")) != powered {
        crate::kinetics::world::set_property(host, level, pos, "powered", if powered { "true" } else { "false" });
    }
    let Some(e) = host.block_entity(level, pos) else { return };
    let Some(mut data) = e.data(&*host) else { return };
    let old = crate::kinetics::world::get_i32(&data, POWER);
    let freq = uuid_of(data.get(&FREQ.into()));
    if old != power {
        data.insert(POWER.into(), Tag::Int(power));
        let _ = e.replace_data(host, data);
    }
    if let Some(id) = freq {
        if power == 15 {
            logistics::forget_link(id, level.dimension_id(), pos);
        } else {
            logistics::keep_alive(id, level.dimension_id(), pos, power, now);
        }
    }
}

pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef, now: i64) {
    let dim = level.dimension_id().to_owned();
    for pos in take(&CHANGED, &dim) {
        if is_stock_link(&*host, level, pos) {
            repower(host, level, pos, now);
        }
    }
    for pos in take(&INIT, &dim) {
        if !is_stock_link(&*host, level, pos) {
            continue;
        }
        let Some(e) = host.block_entity(level, pos) else { continue };
        let Some(mut data) = e.data(&*host) else { continue };
        if crate::kinetics::world::get_bool(&data, ADDED) {
            continue;
        }
        let id = match uuid_of(data.get(&FREQ.into())) {
            Some(id) => id,
            None => {
                let id = logistics::random_uuid(now as u64 ^ ((pos[0] as u64) << 32) ^ pos[2] as u64);
                data.insert(FREQ.into(), uuid_tag(id));
                id
            }
        };
        data.insert(ADDED.into(), Tag::Byte(1));
        let placed_by = uuid_of(data.get(&PLACED_BY.into()));
        let _ = e.replace_data(host, data);
        logistics::link_added(&*host, id, &dim, pos, placed_by);
        repower(host, level, pos, now);
        if let Some(c) = connected(&*host, level, pos) {
            recheck_packager(host, level, offset(pos, c.opposite()));
        }
    }
    // Removed links: dropped from the network listing them at that spot in this level; an
    // entry no level claims is forgotten after 40 ticks.
    let removed: Vec<([i32; 3], u128, u32)> = std::mem::take(&mut *REMOVED.lock().unwrap());
    let mut keep = Vec::new();
    for (pos, id, age) in removed {
        if is_stock_link(&*host, level, pos) && freq_at(&*host, level, pos) == Some(id) {
            if age < 40 {
                keep.push((pos, id, age + 1));
            }
            continue;
        }
        let listed = logistics::NETWORKS.with(&*host, |n| {
            n.list.iter().any(|x| x.id == id && x.total_links.iter().any(|(d, p)| *d == dim && *p == pos))
        });
        if !listed {
            if age < 40 {
                keep.push((pos, id, age + 1));
            } else {
                logistics::forget_link(id, &dim, pos);
            }
            continue;
        }
        logistics::link_removed(&*host, id, &dim, pos);
        for d in Dir::ALL {
            recheck_packager(host, level, offset(pos, d));
        }
    }
    REMOVED.lock().unwrap().extend(keep);
}

/// A link's own tick: it stays present in its network (`lazyTick` → `keepAlive`), takes a
/// network when it has none, and asks to join the saved network once.
pub fn tick(dim: &str, pos: [i32; 3], nbt: &mut Compound, now: i64) -> bool {
    let mut changed = false;
    let id = match uuid_of(nbt.get(&FREQ.into())) {
        Some(id) => id,
        None => {
            let id = logistics::random_uuid(now as u64 ^ ((pos[0] as u64) << 32) ^ (pos[2] as u64) ^ ((pos[1] as u64) << 16));
            nbt.insert(FREQ.into(), uuid_tag(id));
            changed = true;
            id
        }
    };
    if !crate::kinetics::world::get_bool(nbt, ADDED) {
        INIT.lock().unwrap().push((dim.to_owned(), pos));
    }
    let power = crate::kinetics::world::get_i32(nbt, POWER);
    if power != 15 {
        logistics::keep_alive(id, dim, pos, power, now);
    }
    changed
}
