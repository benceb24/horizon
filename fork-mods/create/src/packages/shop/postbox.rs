//! The postbox (`PostboxBlock`, `PostboxBlockEntity`, `PostboxRenderer`, the package port parts
//! it shares with the frogport, and `PackagePortTarget.TrainStationFrogportTarget`).
//!
//! A postbox is a package port: 18 slots for packages (the frogport's menu and screen, its
//! address and send/receive choice), and automation may put packages not for it in and take
//! the ones for it out. Its target is a train station, picked by clicking the station while
//! holding the postbox, then placing it within reach (`packagePortRange`, 5; it may reach down).
//! The station keeps a [`super::mail`] port for it; trains standing there trade packages.
//!
//! Block entity data, Create's keys: `Target` (`{type: "create:train_station", relative_pos}`),
//! `AddressFilter`, `AcceptsPackages`, `Items` (the game's container), `Particles` (a marker the
//! client turns into growth particles). The port's own: `HorizonFlag` / `HorizonFlagAt` (the flag
//! is up while it holds something, and since when: clients don't tick block entities),
//! `HorizonStation` (the station's id it last attached to, as `[hi, lo]` longs),
//! `HorizonSaved` (a hash of the slots last saved to the station's offline buffer).

use std::sync::Mutex;

use mod_api::{
    BlockEntityPart, BlockEntitySubmitEvent, BlockEntityTickEvent, BlockEntityTicksEvent, BlockEntityUpdateTagEvent,
    ClientHost, Compound, Host, ItemStack, LevelRef, PlayerRef, Screen, ScreenDrawEvent, ScreenEvent, ServerHost, Tag,
};

use crate::kinetics::world::{bool_tag, get_bool};
use crate::packages::boxes::package;
use crate::packages::conveyor::port;

pub const BE_TYPE: &str = "package_postbox";
pub const TARGET_TYPE: &str = "create:train_station";
pub const FLAG: &str = "HorizonFlag";
pub const FLAG_AT: &str = "HorizonFlagAt";
pub const STATION: &str = "HorizonStation";
pub const SAVED: &str = "HorizonSaved";

pub const COLOURS: [&str; 16] = [
    "white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray", "light_gray", "cyan", "purple", "blue",
    "brown", "green", "red", "black",
];

/// The postboxes' block paths (`white_postbox`, ...).
pub fn paths() -> Vec<String> {
    COLOURS.iter().map(|c| format!("{c}_postbox")).collect()
}

pub fn is_postbox_id(id: &str) -> bool {
    id.strip_prefix("create:").is_some_and(|p| p.ends_with("_postbox") && COLOURS.contains(&p.trim_end_matches("_postbox")))
}

pub fn is_postbox(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    level.block(host, pos).is_some_and(|b| is_postbox_id(&b.id(host)))
}

/// The station a postbox targets: its position (`relative_pos` from the postbox).
pub fn target(pos: [i32; 3], nbt: &Compound) -> Option<[i32; 3]> {
    let Some(Tag::Compound(t)) = nbt.get(&port::TARGET.into()) else { return None };
    match t.get(&"type".into()) {
        Some(Tag::String(s)) if s.to_string_lossy() == TARGET_TYPE => {}
        _ => return None,
    }
    let r = match t.get(&"relative_pos".into()) {
        Some(Tag::IntArray(v)) if v.len() == 3 => [v[0], v[1], v[2]],
        _ => return None,
    };
    Some([pos[0] + r[0], pos[1] + r[1], pos[2] + r[2]])
}

pub fn target_tag(relative: [i32; 3]) -> Tag {
    let mut t = Compound::new();
    t.insert("type".into(), Tag::String(TARGET_TYPE.into()));
    t.insert("relative_pos".into(), Tag::IntArray(relative.to_vec()));
    Tag::Compound(t)
}

fn string(nbt: &Compound, key: &str) -> String {
    match nbt.get(&key.into()) {
        Some(Tag::String(s)) => s.to_string_lossy(),
        _ => String::new(),
    }
}

fn long(nbt: &Compound, key: &str) -> Option<i64> {
    match nbt.get(&key.into()) {
        Some(Tag::Long(v)) => Some(*v),
        _ => None,
    }
}

fn station_of(nbt: &Compound) -> Option<u128> {
    match nbt.get(&STATION.into()) {
        Some(Tag::LongArray(v)) if v.len() == 2 => Some(((v[0] as u64 as u128) << 64) | (v[1] as u64 as u128)),
        _ => None,
    }
}

fn station_tag(id: u128) -> Tag {
    Tag::LongArray(vec![(id >> 64) as u64 as i64, id as u64 as i64])
}

fn slots_hash(host: &dyn Host, items: &[Option<ItemStack>]) -> i64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for (i, s) in items.iter().enumerate() {
        let mut eat = |b: &[u8]| {
            for x in b {
                h ^= u64::from(*x);
                h = h.wrapping_mul(0x0100_0000_01b3);
            }
        };
        eat(&(i as u32).to_le_bytes());
        if let Some(s) = s {
            eat(s.item().id(host).as_bytes());
            eat(&s.count().to_le_bytes());
            eat(package::address(s).as_bytes());
        }
    }
    h as i64
}

/// Open-state changes and removals waiting for the level's tick (the block entity's own tick
/// can't set its block's state).
static OPEN: Mutex<Vec<(String, [i32; 3], bool)>> = Mutex::new(Vec::new());
static REMOVED: Mutex<Vec<(String, [i32; 3], [i32; 3])>> = Mutex::new(Vec::new());
static PARTICLES: Mutex<Vec<(String, [i32; 3])>> = Mutex::new(Vec::new());

/// The players with this postbox's menu open.
fn open_count(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> usize {
    let dim = level.dimension_id();
    level
        .online_players(host)
        .unwrap_or_default()
        .into_iter()
        .filter(|p| port::open_by(host, *p).is_some_and(|(d, q)| d == dim && q == pos))
        .count()
}

pub struct PostboxEntity;

#[mod_api::horizon_part]
impl mod_api::BlockPart for PostboxEntity {
    fn has_analog_output(&self, _level: &dyn mod_api::LevelHost, event: &mut mod_api::HasAnalogOutputEvent) {
        event.output = true;
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for PostboxEntity {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let Some(level) = host.level(host.dimension()) else { return };
        let pos = event.pos;
        let entity = &mut *event.entity;
        if !tick(host, level, pos, &mut entity.nbt, &mut entity.items) {
            *event.reply = mod_api::BlockEntityTickReply::Unchanged;
        }
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        Some(event.entity.nbt.clone())
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        draw(host, event);
    }

    /// `destroy`: the station forgets the port (on the level's tick; the slots drop as the
    /// game drops containers).
    fn pre_remove_side_effects(&self, _level: &mut dyn mod_api::LevelRandomHost, event: &mut mod_api::PreRemoveSideEffectsEvent<'_>) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        if let Some(station) = target(pos, &event.entity.nbt) {
            REMOVED.lock().unwrap().push((String::new(), pos, station));
        }
    }

    /// The frogport's screen (`PackagePortMenu`, `PackagePortScreen`).
    fn screen(&self, _host: &dyn Host, _event: &mut ScreenEvent<'_>) -> Option<Screen> {
        let bg = crate::ui::textures::FROGPORT_BG;
        let player = crate::ui::textures::PLAYER_INVENTORY;
        let mut slots = Vec::with_capacity(port::SLOTS);
        for row in 0..2 {
            for col in 0..9 {
                slots.push(Some([27.0 + col as f32 * 18.0, 9.0 + row as f32 * 18.0]));
            }
        }
        Some(Screen {
            width: bg.w,
            height: bg.h + player.h,
            slots,
            inventory_x: 38.0,
            inventory_y: 108.0,
            own_labels: true,
            own_background: true,
            recipe_book: None,
            recipe_book_toggle: None,
        })
    }

    fn screen_draw(&self, host: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        crate::packages::conveyor::screen::draw_background(host, event);
    }
}

/// The postbox's tick; true when it changed.
fn tick(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], nbt: &mut Compound, items: &mut Vec<Option<ItemStack>>) -> bool {
    if items.len() < port::SLOTS {
        items.resize(port::SLOTS, None);
    }
    let before = (nbt.clone(), items.clone());
    let time = level.game_time(&*host).unwrap_or(0);
    let dim = level.dimension_id().to_owned();
    let mut sync = false;

    // `onOpenChange`: the block's `open` state and the barrel sounds.
    let open = open_count(&*host, level, pos) > 0;
    if open != get_bool(nbt, port::OPEN) {
        nbt.insert(port::OPEN.into(), bool_tag(open));
        OPEN.lock().unwrap().push((dim.clone(), pos, open));
        sync = true;
    }

    // The flag: up while it holds something (`flag.chase`), with Create's sounds.
    let full = items.iter().any(|s| s.is_some());
    if full != get_bool(nbt, FLAG) {
        nbt.insert(FLAG.into(), bool_tag(full));
        nbt.insert(FLAG_AT.into(), Tag::Long(time));
        if full {
            crate::fx::play_at_block(host, level, crate::fx::sounds::CONTRAPTION_ASSEMBLE, pos, 1.0, 2.0);
        } else {
            crate::fx::play_at_block(host, level, crate::fx::sounds::CONTRAPTION_DISASSEMBLE, pos, 0.75, 1.5);
        }
        sync = true;
    }

    // `lazyTick` (every 10 ticks, staggered by position): the station attaches the port.
    let seed = (pos[0].wrapping_mul(31) ^ pos[1].wrapping_mul(17) ^ pos[2].wrapping_mul(7)) as i64;
    let station = target(pos, nbt).and_then(|s| super::mail::station_id(&*host, level, s));
    if (time + seed).rem_euclid(10) == 0
        && let Some(id) = station
    {
        if station_of(nbt) != Some(id) {
            nbt.insert(STATION.into(), station_tag(id));
        }
        let address = string(nbt, port::ADDRESS);
        if let Some(restored) = super::mail::attach(&*host, id, pos, &address) {
            for (i, s) in restored.into_iter().enumerate().take(port::SLOTS) {
                items[i] = s;
            }
            sync = true;
        }
    }

    // `setChanged` → `saveOfflineBuffer`: the station keeps a copy for when it is unloaded.
    let hash = slots_hash(&*host, items);
    if long(nbt, SAVED) != Some(hash)
        && let Some(id) = station.or_else(|| station_of(nbt))
    {
        super::mail::save_buffer(&*host, id, pos, items);
        nbt.insert(SAVED.into(), Tag::Long(hash));
    }

    if nbt.remove(&"Particles".into()).is_some() {
        sync = true;
    }
    if sync {
        crate::features::shared().kinetics.sync(&dim, pos);
    }
    (nbt.clone(), items.clone()) != before
}

/// `spawnParticles`: growth particles at the postbox (mail moved).
pub fn spawn_particles(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    // `BoneMealItem.addGrowthParticles(level, pos, 40)`, sent from the server.
    if let Some(o) = crate::fx::options("minecraft:happy_villager") {
        let at = pos.map(|v| f64::from(v) + 0.5);
        let _ = crate::fx::send(host, level, &o, None, at, [0.5, 0.5, 0.5], 0.0, 15);
    }
    PARTICLES.lock().unwrap().push((level.dimension_id().to_owned(), pos));
}

/// The level's tick: open states, and stations forgetting removed postboxes.
pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef) {
    let dim = level.dimension_id().to_owned();
    let opens: Vec<_> = {
        let mut q = OPEN.lock().unwrap();
        let (mine, rest): (Vec<_>, Vec<_>) = q.drain(..).partition(|(d, ..)| *d == dim);
        *q = rest;
        mine
    };
    for (_, pos, open) in opens {
        if !is_postbox(&*host, level, pos) {
            continue;
        }
        crate::kinetics::world::set_property(host, level, pos, "open", if open { "true" } else { "false" });
        let at = pos.map(|v| f64::from(v) + 0.5);
        let sound = if open { "minecraft:block.barrel.open" } else { "minecraft:block.barrel.close" };
        let _ = level.play_sound(host, sound, at, mod_api::SoundSource::Blocks, 1.0, 1.0);
    }
    let removed: Vec<_> = std::mem::take(&mut *REMOVED.lock().unwrap());
    for (_, pos, station) in removed {
        if is_postbox(&*host, level, pos) {
            continue;
        }
        if let Some(id) = super::mail::station_id(&*host, level, station) {
            super::mail::detach(&*host, id, pos);
        }
    }
    PARTICLES.lock().unwrap().clear();
}

/// `PackagePortConfigurationPacket` for a postbox: the address and the choice; a new address
/// re-registers the port at its station (`filterChanged`).
pub fn configure(host: &mut dyn ServerHost, player: PlayerRef, pos: [i32; 3], address: &str, accepts: bool) {
    let Some(level) = player.entity().level(&*host) else { return };
    if !is_postbox(&*host, level, pos) {
        return;
    }
    let Some(at) = player.entity().position(&*host) else { return };
    let centre = pos.map(|v| f64::from(v) + 0.5);
    if (0..3).map(|i| (at[i] - centre[i]).powi(2)).sum::<f64>() > 20.0 * 20.0 {
        return;
    }
    let Some(data) = host.block_entity(level, pos).and_then(|e| e.data(&*host)) else { return };
    let address: String = address.chars().take(25).collect();
    if string(&data, port::ADDRESS) == address && port::filter(&data).is_some() == accepts {
        return;
    }
    let mut write = Compound::new();
    write.insert(port::ADDRESS.into(), Tag::String(address.as_str().into()));
    write.insert(port::ACCEPTS.into(), bool_tag(accepts));
    if let Some(e) = host.block_entity(level, pos) {
        let _ = e.merge_data(host, write);
    }
    // `filterChanged`: deregister, then register with the new address.
    if let Some(station) = target(pos, &data).and_then(|s| super::mail::station_id(&*host, level, s)) {
        super::mail::detach(&*host, station, pos);
        let _ = super::mail::attach(&*host, station, pos, &address);
    }
    crate::features::shared().kinetics.sync(level.dimension_id(), pos);
}

// --- Picking the station (`PackagePortTargetSelectionHandler`, `PackagePortPlacementPacket`). ---

/// Stations players picked, waiting for the postbox's placement (server): player entity, station.
static PENDING: Mutex<Vec<(u32, [i32; 3])>> = Mutex::new(Vec::new());
/// Postboxes placed this tick and what to write (the block entity comes later).
static PLACED: Mutex<Vec<(String, [i32; 3], Compound)>> = Mutex::new(Vec::new());

pub fn pick(player: PlayerRef, station: [i32; 3]) {
    let mut g = PENDING.lock().unwrap();
    let id = player.entity().id();
    g.retain(|(p, _)| *p != id);
    g.push((id, station));
}

fn take_pending(player: PlayerRef) -> Option<[i32; 3]> {
    let mut g = PENDING.lock().unwrap();
    let id = player.entity().id();
    let i = g.iter().position(|(p, _)| *p == id)?;
    Some(g.remove(i).1)
}

/// `validateDiff` for a postbox: within reach (it may reach down).
pub fn validate(station: [i32; 3], placed: [i32; 3]) -> Option<&'static str> {
    let target = station.map(|v| f64::from(v) + 0.5);
    let source = [f64::from(placed[0]) + 0.5, f64::from(placed[1]), f64::from(placed[2]) + 0.5];
    let d = (0..3).map(|i| (target[i] - source[i]).powi(2)).sum::<f64>().sqrt();
    (d > port::RANGE).then_some("package_port.too_far")
}

/// A postbox placed by a player: its target (when they picked a station in reach), its
/// address and choice.
pub fn placed(host: &mut dyn ServerHost, pos: [i32; 3], player: PlayerRef) {
    let mut write = Compound::new();
    write.insert(port::ACCEPTS.into(), bool_tag(true));
    write.insert(port::ADDRESS.into(), Tag::String("".into()));
    match take_pending(player) {
        Some(station) if validate(station, pos).is_none() => {
            write.insert(port::TARGET.into(), target_tag([0, 1, 2].map(|i| station[i] - pos[i])));
        }
        Some(_) => {}
        None => {
            let _ = player.action_bar(host, crate::ui::lang("gui.package_port.not_targeting_anything"));
        }
    }
    PLACED.lock().unwrap().push((host.dimension().to_owned(), pos, write));
}

pub fn apply_placed(host: &mut dyn ServerHost, level: LevelRef) {
    let dim = level.dimension_id().to_owned();
    let mine: Vec<_> = {
        let mut q = PLACED.lock().unwrap();
        let (mine, rest): (Vec<_>, Vec<_>) = q.drain(..).partition(|(d, ..)| *d == dim);
        *q = rest;
        mine
    };
    for (_, pos, write) in mine {
        if let Some(e) = host.block_entity(level, pos) {
            let _ = e.merge_data(host, write);
        }
        crate::features::shared().kinetics.sync(&dim, pos);
    }
}

// --- Drawing (`PostboxRenderer`). ---

pub const FLAG_PART: &str = "postbox_flag";

/// `transformFlag`: the flag's angle from the chase (0.1 a tick, linear), with the wiggle
/// while it settles going up.
pub fn flag_angle(up: bool, since: f64) -> f32 {
    let value = if up { (since * 0.1).clamp(0.0, 1.0) } else { (1.0 - since * 0.1).clamp(0.0, 1.0) } as f32;
    let mut progress = (value * 5.0).min(1.0).powi(2);
    let settled = if up { value >= 1.0 } else { value <= 0.0 };
    if up && !settled && progress == 1.0 {
        let wiggle = (value - 0.2) / 0.8;
        progress += ((wiggle * std::f32::consts::TAU * 4.0).sin() / 8.0) / (8.0 * wiggle).max(1.0);
    }
    -progress * 90.0
}

fn draw(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    let Some(level) = host.level(host.dimension()) else { return };
    let pos = event.pos;
    let nbt = &event.entity.nbt;
    let facing = level
        .block_property(host, pos, "facing")
        .and_then(|f| crate::kinetics::geometry::Dir::parse(&f))
        .unwrap_or(crate::kinetics::geometry::Dir::North);
    let draw = &mut *event.draw;
    let now = draw.game_time() as f64 + f64::from(draw.partial());
    let since = long(nbt, FLAG_AT).map_or(100.0, |t| now - t as f64);
    let angle = flag_angle(get_bool(nbt, FLAG), since);
    let Some(model) = crate::features::shared().models.get(FLAG_PART, crate::kinetics::geometry::Dir::Up) else { return };
    draw.push();
    draw.rotate_about([0.0, 1.0, 0.0], 180.0 - super::cloth::yrot(facing), [0.5, 0.5, 0.5]);
    draw.rotate_about([1.0, 0.0, 0.0], angle, [0.0, 0.625, 0.125]);
    let _ = draw.terrain_model(model, mod_api::TerrainModelOptions::default());
    draw.pop();
}
