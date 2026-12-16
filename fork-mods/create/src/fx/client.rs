//! The client's own effects, for the block entities it has drawn (`seen_*` from their submit
//! hooks; kept while their data is there and the camera is near):
//!
//! - kinetic ambience (`KineticBlockEntity.tickAudio`, `SoundScapes`): turning machines hum
//!   (a minecart's rumble), cogwheels and gearboxes grind, crushing wheels and millstones at work
//!   crunch, each group of blocks of a pitch as one sound at their mean position;
//! - the overstress puff (`KineticEffectHandler`): smoke when a block becomes overstressed, a
//!   cloud when it recovers;
//! - the blaze burner's idle smoke and flames (`BlazeBurnerBlockEntity.spawnParticles`);
//! - fans' air streams ([`super::air_flow`]) and their wind ([`super::wind`]);
//! - steam engines' jets ([`super::steam`]), basins' fluid specks ([`super::basin`]) and the
//!   blocks' animate ticks ([`super::animate`]), which this tick runs.

use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::{BlockEntitySubmitEvent, ClientHost, Compound, HostBlockStates, ParticleOptions, SoundPlay, SoundRef, SoundSource};

use super::air_flow;
use super::rand::{self, add, centre, mul, normalize, offset, scale};
use crate::kinetics::world as kw;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Kinetic,
    Burner,
}

/// The data a known block entity's effects read, refreshed from its synced data.
/// How old (game ticks) a rotation indicator stamp may be when its block's data is read and still
/// spark: the stamp syncs to clients within a tick or two.
const SPARK_AGE: i64 = 10;

struct Known {
    kind: Kind,
    path: String,
    speed: f32,
    overstressed: Option<bool>,
    /// `overStressedTime`: ticks until the overstress puff.
    puff_in: i32,
    busy: bool,
    fan: Option<air_flow::Fan>,
    /// The rotation indicator stamp last read, and a new one waiting for its sparks (the tick
    /// spawns them if the stamp's game time is recent: a block first drawn after it came into
    /// view keeps an old stamp, and Create's sparks were spawned once, back then).
    indicate: i64,
    sparks: Option<(i64, u32)>,
    /// How many times its data was read, and the client tick it was first seen.
    reads: u32,
    born: u64,
    /// The client tick it was last drawn on.
    drawn: u64,
}

struct Scape {
    /// The looping sound and the volume it was last set to.
    sound: Option<(SoundRef, f32)>,
    mean: [f64; 3],
    count: usize,
}

#[derive(Default)]
struct State {
    ticks: u64,
    known: HashMap<[i32; 3], Known>,
    scapes: HashMap<(Group, u8), Scape>,
    /// The tick the value settings board last ticked (`soundCoolDown`).
    scrolled: u64,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

/// `ValueSettingsScreen.render`: moving to another value ticks, pitched by the value, at most
/// once a tick and not on the first frame.
pub fn value_hovered(host: &dyn ClientHost, ticks_open: u32, before: (i32, i32), after: (i32, i32), max: i32) {
    if ticks_open < 1 || before == after {
        return;
    }
    {
        let mut guard = STATE.lock().unwrap();
        let state = guard.get_or_insert_with(State::default);
        if state.scrolled != 0 && state.ticks <= state.scrolled {
            return;
        }
        state.scrolled = state.ticks.max(1);
    }
    let t = if max > 0 { after.1 as f32 / max as f32 } else { 0.0 };
    super::play_ui(host, super::sounds::SCROLL_VALUE, 1.15 + (1.5 - 1.15) * t);
}

/// `SoundScapes.AmbienceGroup`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Group {
    Kinetic,
    Cog,
    Crushing,
    Milling,
}

/// Whether a crushing wheel or millstone is working (synced, for the crunch).
pub const BUSY: &str = "HorizonBusy";

/// Keeps [`BUSY`] in a block entity's data; true when it changed (the caller syncs it).
pub fn set_busy(nbt: &mut Compound, busy: bool) -> bool {
    if kw::get_bool(nbt, BUSY) == busy {
        return false;
    }
    nbt.insert(BUSY.into(), kw::bool_tag(busy));
    true
}

/// `SoundScapes.getGroupFromPitch`.
fn pitch_group(pitch: f32) -> u8 {
    match pitch {
        p if p < 0.7 => 0,
        p if p < 0.9 => 1,
        p if p < 1.1 => 2,
        p if p < 1.3 => 3,
        _ => 4,
    }
}

/// `SimpleKineticBlockEntity`, `GearboxBlockEntity` and `GantryShaftBlockEntity` are quiet
/// (`isNoisy`): shafts, cogwheels (encased too), gearboxes, gantry shafts.
fn noisy(path: &str) -> bool {
    !(path == "shaft" || path.contains("cogwheel") || path.ends_with("gearbox") || path == "gantry_shaft")
}

/// `ICogWheel.isSmallCog || isLargeCog || GearboxBlock`.
fn cog(path: &str) -> bool {
    path.contains("cogwheel") || path.ends_with("gearbox")
}

fn block_path(host: &dyn ClientHost, event: &BlockEntitySubmitEvent<'_>) -> String {
    let states = host.block_states();
    mod_api::BlockMetadata::name(&states, event.state.block())
        .ok()
        .and_then(|n| n.strip_prefix("create:").map(str::to_owned))
        .unwrap_or_default()
}

fn facing(host: &dyn ClientHost, event: &BlockEntitySubmitEvent<'_>) -> Option<[i32; 3]> {
    let states = host.block_states();
    let f = event.state.property(&states, "facing").ok().flatten()?;
    crate::kinetics::geometry::Dir::parse(f).map(|d| d.normal())
}

fn update(known: &mut Known, nbt: &Compound, dir: Option<[i32; 3]>) {
    // The overstress puff runs off the theoretical speed: an overstressed block reads 0.
    let theoretical = kw::get_f32(nbt, kw::THEORETICAL);
    known.speed = kw::get_f32(nbt, kw::SPEED);
    let over = kw::get_bool(nbt, kw::OVERSTRESSED);
    if let Some(before) = known.overstressed
        && before != over
        && (theoretical != 0.0 || known.speed != 0.0)
    {
        // `triggerOverStressedEffect`.
        known.puff_in = if known.puff_in == 0 { 2 } else { 0 };
    }
    known.overstressed = Some(over);
    known.busy = kw::get_bool(nbt, BUSY);
    let stamp = match nbt.get(&super::indicators::INDICATE.into()) {
        Some(mod_api::Tag::Long(v)) => *v,
        _ => 0,
    };
    known.reads += 1;
    if stamp != known.indicate && stamp != 0 {
        // Fresh when it changed after the first read, or the block itself is new.
        known.sparks = Some((stamp, known.reads));
    }
    known.indicate = stamp;
    known.fan = dir.and_then(|d| air_flow::read(nbt, d));
}

/// A kinetic block entity was drawn.
pub fn seen_kinetic(host: &dyn ClientHost, event: &BlockEntitySubmitEvent<'_>) {
    if crate::contraptions::carried_by(&event.entity.nbt).is_some() {
        return;
    }
    let path = block_path(host, event);
    let dir = if path == "encased_fan" { facing(host, event) } else { None };
    seen(Kind::Kinetic, path, event.pos, &event.entity.nbt, dir);
}

/// A blaze burner was drawn.
pub fn seen_burner(event: &BlockEntitySubmitEvent<'_>) {
    seen(Kind::Burner, "blaze_burner".to_owned(), event.pos, &event.entity.nbt, None);
}

fn seen(kind: Kind, path: String, pos: [i32; 3], nbt: &Compound, dir: Option<[i32; 3]>) {
    let mut guard = STATE.lock().unwrap();
    let state = guard.get_or_insert_with(State::default);
    let ticks = state.ticks;
    let known = state.known.entry(pos).or_insert_with(|| Known {
        kind,
        path: String::new(),
        speed: 0.0,
        overstressed: None,
        puff_in: 0,
        busy: false,
        fan: None,
        indicate: 0,
        sparks: None,
        reads: 0,
        born: ticks,
        drawn: ticks,
    });
    if known.path != path {
        known.path = path;
        known.overstressed = None;
    }
    known.kind = kind;
    known.drawn = ticks;
    update(known, nbt, dir);
}

fn add_particle(host: &mut dyn ClientHost, id: &'static str, options: &ParticleOptions, at: [f64; 3], v: [f64; 3]) {
    if host.add_particle(options, at, v) {
        super::probe::client_particle(id);
    }
}

fn vanilla(host: &mut dyn ClientHost, id: &'static str, at: [f64; 3], v: [f64; 3]) {
    if let Some(options) = super::options(id) {
        add_particle(host, id, &options, at, v);
    }
}

/// Every client tick.
pub fn tick(host: &mut dyn ClientHost) {
    super::indicators::forget_spawned(super::indicators::CLIENT_TICKS.load(std::sync::atomic::Ordering::Relaxed));
    let Some(camera) = host.camera() else { return };
    let eye = camera.position;
    let level = host.level(host.dimension());
    let mut guard = STATE.lock().unwrap();
    let state = guard.get_or_insert_with(State::default);
    state.ticks += 1;
    let ticks = state.ticks;
    super::indicators::CLIENT_TICKS.store(ticks, std::sync::atomic::Ordering::Relaxed);
    let goggles = host
        .local_player()
        .and_then(|p| host.living(p.entity()))
        .and_then(|l| l.equipment(&*host, mod_api::EquipmentSlot::Head))
        .is_some_and(|s| s.item().id(&*host) == "create:goggles");
    super::indicators::GOGGLES.store(goggles, std::sync::atomic::Ordering::Relaxed);
    // Refresh what hasn't been drawn lately from its data, and forget what is gone or far.
    if ticks % 5 == 0 {
        state.known.retain(|pos, k| {
            let far = (0..3).map(|i| (centre(*pos)[i] - eye[i]).powi(2)).sum::<f64>() > 48.0 * 48.0;
            if far {
                return false;
            }
            if ticks - k.drawn <= 5 {
                return true;
            }
            let Some(level) = level else { return false };
            let Some(data) = host.block_entity(level, *pos).and_then(|e| e.data(&*host)) else { return false };
            let dir = k.fan.as_ref().map(|f| f.dir);
            update(k, &data, dir);
            true
        });
    }
    let mut fans = HashMap::new();
    let mut spawns: Vec<([f64; 3], [i32; 3])> = Vec::new();
    let mut puffs: Vec<([i32; 3], bool)> = Vec::new();
    let mut burners: Vec<[i32; 3]> = Vec::new();
    let mut sparks: Vec<([i32; 3], f32)> = Vec::new();
    let mut winds: Vec<([i32; 3], air_flow::Fan, f32)> = Vec::new();
    let now = level.and_then(|l| l.game_time(&*host));
    for (pos, k) in state.known.iter_mut() {
        if let Some((stamp, read)) = k.sparks.take()
            && k.kind == Kind::Kinetic
            && match now {
                Some(now) => now - stamp <= SPARK_AGE,
                None => read > 1 || ticks.saturating_sub(k.born) <= 40,
            }
        {
            sparks.push((*pos, k.speed));
        }
        if k.puff_in > 0 {
            k.puff_in -= 1;
            if k.puff_in == 0 {
                puffs.push((*pos, k.overstressed == Some(true)));
            }
        }
        match k.kind {
            Kind::Burner => burners.push(*pos),
            Kind::Kinetic => {
                if let Some(fan) = &k.fan
                    && k.speed != 0.0
                {
                    // `fanParticleDensity`, 0.5 by default.
                    if rand::f32() < 0.5 {
                        spawns.push((air_flow::spawn_point(*pos, fan), *pos));
                    }
                    fans.insert(*pos, fan.clone());
                    winds.push((*pos, fan.clone(), k.speed));
                }
            }
        }
    }
    *air_flow::FANS.lock().unwrap() = Some(fans);
    if ticks % 5 == 0 {
        refresh_scapes(host, state, eye);
    }
    tick_scapes(host, state, ticks);
    drop(guard);
    for (pos, speed) in sparks {
        super::indicators::sparks(host, pos, speed);
    }
    for (pos, over) in puffs {
        // `spawnEffect`: 5 puffs of smoke, or 2 of cloud.
        let (id, motion, n) = if over { ("minecraft:smoke", 0.2, 5) } else { ("minecraft:cloud", 0.075, 2) };
        for _ in 0..n {
            vanilla(host, id, centre(pos), offset([0.0; 3], motion));
        }
    }
    for pos in burners {
        burner_idle(host, pos);
    }
    super::wind::tick(host, &winds);
    super::steam::tick(host);
    super::basin::tick(host);
    // Last tick's spawns have had their first particle tick by now: forget any left.
    air_flow::PENDING.lock().unwrap().clear();
    if let Some(options) = super::options("create:air_flow") {
        for (at, fan) in spawns {
            air_flow::PENDING.lock().unwrap().push((at, fan));
            add_particle(host, "create:air_flow", &options, at, [0.0; 3]);
        }
    }
    let extra = std::mem::take(&mut *air_flow::EXTRA.lock().unwrap());
    for (id, at, v) in extra {
        if id == "lava" {
            if let Some(key) = super::particle("minecraft:block") {
                let options = ParticleOptions::block(key, "minecraft:block/lava_still".to_owned(), 0xFF_FFFF);
                add_particle(host, "minecraft:block", &options, at, v);
            }
        } else {
            vanilla(host, id, at, v);
        }
    }
}

/// `BlazeBurnerBlockEntity.spawnParticles` (`burstMult` 1): a lit burner smokes and flickers.
fn burner_idle(host: &mut dyn ClientHost, pos: [i32; 3]) {
    let Some(level) = host.level(host.dimension()) else { return };
    let heat = level.block_property(&*host, pos, "blaze").unwrap_or_default();
    if heat.is_empty() || heat == "none" {
        return;
    }
    let c = centre(pos);
    let v = add(c, mul(offset([0.0; 3], 0.125), [1.0, 0.0, 1.0]));
    if rand::int(4) != 0 {
        return;
    }
    // `getCollisionShape(above).isEmpty()`: the client can't read shapes; air above is empty.
    let above = [pos[0], pos[1] + 1, pos[2]];
    let empty = level.block(&*host, above).is_none_or(|b| {
        let id = b.id(&*host);
        id == "minecraft:air" || id == "minecraft:cave_air"
    });
    if empty || rand::int(8) == 0 {
        vanilla(host, "minecraft:large_smoke", v, [0.0; 3]);
    }
    let y_motion = if empty { 0.0625 } else { rand::f64() * f64::from(0.0125f32) };
    let o = normalize(mul(offset([0.0; 3], 0.5), [1.0, 0.25, 1.0]));
    let v2 = add(add(c, scale(o, (if empty { 0.25 } else { 0.5 }) + rand::f64() * 0.125)), [0.0, 0.5, 0.0]);
    match heat.as_str() {
        "seething" => vanilla(host, "minecraft:soul_fire_flame", v2, [0.0, y_motion, 0.0]),
        "fading" | "kindled" => vanilla(host, "minecraft:flame", v2, [0.0, y_motion, 0.0]),
        _ => {}
    }
}

/// Every 5 ticks (`SoundScapes.tick`): count the blocks of each group and pitch near the camera,
/// start the groups that have some, stop the rest.
fn refresh_scapes(host: &mut dyn ClientHost, state: &mut State, eye: [f64; 3]) {
    let mut found: HashMap<(Group, u8), Vec<[i32; 3]>> = HashMap::new();
    for (pos, k) in &state.known {
        if k.kind != Kind::Kinetic || k.speed == 0.0 {
            continue;
        }
        // `outOfRange`: within 16 blocks of the camera's block.
        let d2 = (0..3).map(|i| (f64::from(pos[i]) - eye[i].floor()).powi(2)).sum::<f64>();
        if d2 >= 256.0 {
            continue;
        }
        let pitch = (k.speed.abs() / 256.0 + 0.45).clamp(0.85, 1.0);
        let g = pitch_group(pitch);
        if noisy(&k.path) {
            found.entry((Group::Kinetic, g)).or_default().push(*pos);
        }
        if cog(&k.path) {
            found.entry((Group::Cog, g)).or_default().push(*pos);
        }
        if k.busy {
            let group = if k.path == "millstone" { Group::Milling } else { Group::Crushing };
            found.entry((group, g)).or_default().push(*pos);
        }
    }
    state.scapes.retain(|key, scape| {
        if found.contains_key(key) {
            return true;
        }
        if let Some((s, _)) = scape.sound.take() {
            s.stop(&*host);
        }
        false
    });
    for (key, positions) in found {
        let n = positions.len() as f64;
        let mean = positions.iter().fold([0.0; 3], |m, p| add(m, centre(*p))).map(|v| v / n);
        let scape = state.scapes.entry(key).or_insert(Scape { sound: None, mean, count: 0 });
        scape.mean = mean;
        scape.count = positions.len();
        if let Some((s, _)) = scape.sound {
            let _ = s.set_position(&*host, mean);
        }
    }
    for (key, scape) in state.scapes.iter_mut() {
        let volume = scape_volume(scape, eye);
        // `ContinuousSound`: the rumble or the grinding, looping at the shared pitch.
        let (event, relative) = match key.0 {
            Group::Kinetic => ("minecraft:entity.minecart.inside", 0.25),
            Group::Cog => ("create:cogs", 1.5),
            _ => continue,
        };
        let pitch = group_pitch(key.1);
        let stopped = scape.sound.is_none_or(|(s, _)| s.state(&*host) == Some(mod_api::SoundState::Stopped));
        if stopped {
            let play = SoundPlay::at(event, SoundSource::Ambient, scape.mean).with_volume(volume * relative).with_pitch(pitch).looping(0);
            scape.sound = host.play_local_sound(&play, 0).map(|s| (s, volume * relative));
            if scape.sound.is_some() {
                super::probe::client_sound(event);
            }
        } else if let Some((s, v)) = scape.sound.as_mut() {
            let target = volume * relative;
            if (target - *v).abs() > 1.0e-3 {
                let _ = s.fade(&*host, target.max(0.0001), 5);
                *v = target;
            }
        }
    }
}

/// The pitch a group plays at: the first pitch that made it (`SoundScape(pitch)`); the port keeps
/// the middle of the group's band, which for `tickAudio`'s 0.85–1 is where every pitch lands.
fn group_pitch(group: u8) -> f32 {
    match group {
        0 => 0.6,
        1 => 0.85,
        2 => 1.0,
        3 => 1.2,
        _ => 1.4,
    }
}

/// `SoundScape.getVolume`: louder with more blocks (up to the 0.1 cap at 150), fading out over 16
/// blocks from the camera.
fn scape_volume(scape: &Scape, eye: [f64; 3]) -> f32 {
    let distance = (0..3).map(|i| (scape.mean[i] - eye[i]).powi(2)).sum::<f64>().sqrt();
    let multiplier = (2.0 + (0.0 - 2.0) * distance / 16.0) as f32;
    let max = 0.1f32; // `ambientVolumeCap`
    (scape.count as f32 / (15.0 * 10.0)).clamp(0.025, max) * multiplier.max(0.0)
}

/// `RepeatingSound.tick`: the crunching of crushers and millstones, every 1 or 2 ticks.
fn tick_scapes(host: &mut dyn ClientHost, state: &mut State, ticks: u64) {
    let Some(camera) = host.camera() else { return };
    for (key, scape) in &state.scapes {
        let repeats: &[(&str, f32, f32, u64)] = match key.0 {
            Group::Crushing => &[("create:crushing_1", 1.545, 0.75, 1), ("create:crushing_2", 0.425, 0.75, 2), ("create:crushing_3", 2.0, 1.75, 2)],
            Group::Milling => &[("create:crushing_1", 1.545, 0.75, 1), ("create:crushing_2", 0.425, 0.75, 2)],
            _ => continue,
        };
        let volume = scape_volume(scape, camera.position);
        let pitch = group_pitch(key.1);
        for (event, relative, relative_pitch, delay) in repeats {
            if ticks % delay != 0 {
                continue;
            }
            let play = SoundPlay::at(event, SoundSource::Ambient, scape.mean)
                .with_volume(volume * relative)
                .with_pitch(pitch * relative_pitch);
            let _ = host.play_local_sound(&play, 0);
            super::probe::client_sound(event);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quiet_blocks_are_shafts_cogs_and_gearboxes() {
        // `SimpleKineticBlockEntity`, `GearboxBlockEntity`, `GantryShaftBlockEntity.isNoisy`.
        for quiet in ["shaft", "cogwheel", "large_cogwheel", "andesite_encased_cogwheel", "gearbox", "gantry_shaft"] {
            assert!(!noisy(quiet), "{quiet}");
        }
        for loud in ["mechanical_press", "encased_fan", "andesite_encased_shaft", "belt", "clutch"] {
            assert!(noisy(loud), "{loud}");
        }
        assert!(cog("brass_encased_large_cogwheel") && cog("gearbox") && !cog("shaft"));
    }

    #[test]
    fn ambience_is_quiet_until_many_blocks_turn() {
        let scape = |count| Scape { sound: None, mean: [0.0; 3], count };
        // One block at the camera: the 0.025 floor, doubled up close.
        assert!((scape_volume(&scape(1), [0.0; 3]) - 0.05).abs() < 1e-6);
        // 150 blocks reach the 0.1 cap; 16 blocks away it is silent.
        assert!((scape_volume(&scape(150), [0.0; 3]) - 0.2).abs() < 1e-6);
        assert_eq!(scape_volume(&scape(150), [16.0, 0.0, 0.0]), 0.0);
    }
}
