//! `CarriageSounds` on the client: per carriage the steam chuffs (the first carriage, every 4
//! ticks, a loud one every 16), the shared wheel loops (`train`, the bogey's `train2`, `train3`
//! while seated) placed at the carriage nearest the camera, the steam release when a train that
//! moved comes to rest, and the manual whistle (`HonkPacket`: `honkTicks`).
//!
//! The carriage's anchors are its leading bogey (the structure's position) and, `BogeySpacing`
//! further along its assembly direction, the trailing one.

use std::collections::BTreeMap;
use std::sync::Mutex;

use mod_api::{ClientHost, MovingStructureInfo, SoundPlay, SoundRef, SoundSource, Tag};

use super::controls::{self, Honk};
use crate::fx::sounds as fxs;

/// `LerpedFloat` with `Chaser.exp(max)`: steps of `speed × diff`, at most `max`.
#[derive(Clone, Copy, Default)]
struct Chase {
    value: f32,
}

impl Chase {
    fn chase(&mut self, target: f32, speed: f32, max: f32) {
        let diff = target - self.value;
        let step = (diff * speed).clamp(-max, max);
        self.value = if diff.abs() < 1e-4 { target } else { self.value + step };
    }
}

#[derive(Default)]
struct Loop {
    sound: Option<SoundRef>,
    volume: f32,
    /// Asked for once; the game gave none (no audio).
    refused: bool,
}

impl Loop {
    fn ensure(&mut self, host: &dyn ClientHost, id: &str, at: [f64; 3]) {
        if self.sound.is_some() || self.refused {
            return;
        }
        let play = SoundPlay::at(id, SoundSource::Neutral, at).with_volume(1.0e-4).looping(0);
        self.sound = host.play_local_sound(&play, 0);
        crate::fx::probe::client_sound(id);
        self.refused = self.sound.is_none();
    }

    fn set(&mut self, host: &dyn ClientHost, at: [f64; 3], volume: f32, pitch: Option<f32>) {
        let Some(s) = self.sound else { return };
        let _ = s.set_position(host, at);
        if (volume - self.volume).abs() > 1e-4 {
            let _ = s.fade(host, volume, 1);
            self.volume = volume;
        }
        if let Some(p) = pitch {
            let _ = s.set_pitch(host, p);
        }
    }

    fn stop(&mut self, host: &dyn ClientHost) {
        if let Some(s) = self.sound.take() {
            let _ = s.stop(host);
        }
    }
}

#[derive(Default)]
struct Carriage {
    train: String,
    index: i32,
    prev: Option<[f64; 3]>,
    tick: u32,
    arrived: bool,
    speed: Chase,
    distance: Chase,
    approach: Chase,
    seat: Chase,
    minecart: Loop,
    wheels: Loop,
    seated: Loop,
    honk: Loop,
    seen: bool,
}

#[derive(Default)]
struct TrainSound {
    steam: f32,
    honk_ticks: i32,
    low: bool,
    pitch: i32,
}

#[derive(Default)]
struct All {
    carriages: BTreeMap<u64, Carriage>,
    trains: BTreeMap<String, TrainSound>,
}

static ALL: Mutex<Option<All>> = Mutex::new(None);

/// `HonkPacket.Clientbound.handle`.
pub fn receive_honk(p: &Honk) {
    let mut g = ALL.lock().unwrap();
    let all = g.get_or_insert_with(All::default);
    let t = all.trains.entry(p.train.clone()).or_default();
    t.low = p.low;
    t.pitch = p.pitch;
    if p.honk {
        t.honk_ticks = if t.honk_ticks == 0 { 20 } else { 13 };
    } else {
        t.honk_ticks = if t.honk_ticks > 5 { 6 } else { 0 };
    }
}

/// The current honk of a train, for checks: ticks left.
pub fn honk_ticks(train: &str) -> i32 {
    ALL.lock().unwrap().as_ref().and_then(|a| a.trains.get(train)).map_or(0, |t| t.honk_ticks)
}

fn len(v: [f64; 3]) -> f64 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// `Mth.clampedLerp(a, b, t)`.
fn clamped_lerp(a: f64, b: f64, t: f64) -> f64 {
    if t < 0.0 {
        a
    } else if t > 1.0 {
        b
    } else {
        a + (b - a) * t
    }
}

fn anchors(s: &MovingStructureInfo) -> ([f64; 3], [f64; 3]) {
    let spacing = match s.data.get(&"BogeySpacing".into()) {
        Some(Tag::Int(v)) => f64::from(*v),
        _ => 0.0,
    };
    let back = controls::assembly_direction(&s.data).normal();
    let lead = s.to_world([0.5, 0.0, 0.5]);
    let trail = s.to_world([0.5 + f64::from(back[0]) * spacing, 0.0, 0.5 + f64::from(back[2]) * spacing]);
    (lead, trail)
}

fn uuid_of(s: &MovingStructureInfo) -> Option<String> {
    s.data.get(&"Train".into()).and_then(crate::trains::graph::model::uuid_of).map(crate::trains::graph::model::uuid_string)
}

/// `CarriageSounds.tick` for every carriage this client holds.
pub fn tick(host: &mut dyn ClientHost) {
    let Some(camera) = host.camera() else { return };
    let cam = [camera.position[0], camera.position[1] + f64::from(camera.eye_height), camera.position[2]];
    let cam_motion = host.local_player().and_then(|p| p.entity().velocity(&*host)).unwrap_or([0.0; 3]);
    let seated = host.local_player().and_then(|p| p.entity().vehicle(&*host)).is_some();
    let structures: Vec<MovingStructureInfo> =
        host.client_structures().into_iter().filter(|s| s.kind == crate::trains::station::train::CARRIAGE_KIND).collect();
    let mut g = ALL.lock().unwrap();
    let all = g.get_or_insert_with(All::default);
    for c in all.carriages.values_mut() {
        c.seen = false;
    }
    // Per train: the loudest carriage's place and volume (`submitSharedSoundVolume`).
    let mut shared: BTreeMap<String, ([f64; 3], f32)> = BTreeMap::new();
    for s in &structures {
        let Some(train) = uuid_of(s) else { continue };
        let index = match s.data.get(&"Carriage".into()) {
            Some(Tag::Int(v)) => *v,
            _ => 0,
        };
        let c = all.carriages.entry(s.id.raw()).or_insert_with(|| Carriage { arrived: true, ..Carriage::default() });
        c.seen = true;
        c.train = train.clone();
        c.index = index;
        c.tick += 1;
        let (lead, trail) = anchors(s);
        let motion = c.prev.map_or([0.0; 3], |p| sub(s.pose.position, p));
        c.prev = Some(s.pose.position);
        let combined = sub(motion, cam_motion);
        let ts = all.trains.entry(train.clone()).or_default();
        let moving = len(motion);
        if c.arrived && moving > 0.01 {
            c.arrived = false;
        }
        if c.arrived && index == 0 {
            ts.steam /= 2.0;
        }
        if index == 0 {
            ts.steam = (f64::from(ts.steam) + (moving / 10.0).abs().min(0.5)).min(10.0) as f32;
        }
        let (to1, to2) = (sub(lead, cam), sub(trail, cam));
        let (d1, d2) = (len(to1), len(to2));
        let to_carriage = if d1 > d2 { to2 } else { to1 };
        let distance = d1.min(d2);
        let location = [cam[0] + to_carriage[0], cam[1] + to_carriage[1], cam[2] + to_carriage[2]];
        let n = |v: [f64; 3]| {
            let l = len(v);
            if l == 0.0 { [0.0; 3] } else { [v[0] / l, v[1] / l, v[2] / l] }
        };
        let (a, b) = (n(to_carriage), n(combined));
        let dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        c.speed.chase(moving as f32, 0.25, 0.05);
        c.distance.chase(clamped_lerp(100.0, 0.0, (distance - 3.0) / 64.0) as f32, 0.25, 50.0);
        c.approach.chase(clamped_lerp(50.0, 200.0, 0.5 * (dot + 1.0)) as f32, 0.25, 10.0);
        c.seat.chase(if seated { 1.0 } else { 0.0 }, 0.1, f32::MAX);
        c.minecart.ensure(&*host, fxs::TRAIN.id, location);
        c.wheels.ensure(&*host, fxs::TRAIN2.id, location);
        c.seated.ensure(&*host, fxs::TRAIN3.id, location);
        let mut volume = c.speed.value.min(c.distance.value / 100.0).min(c.approach.value / 300.0 + 0.0125);
        if index == 0 {
            let v = volume * (1.0 - c.seat.value * 0.35) * 0.75;
            if (3 + c.tick) % 4 == 0 {
                crate::fx::play_local(&*host, fxs::STEAM, location, v * if (c.tick + 7) % 8 == 0 { 0.75 } else { 0.45 }, 1.17);
                crate::fx::probe::client_sound(fxs::STEAM.id);
            }
            if c.tick % 16 == 0 {
                crate::fx::play_local(&*host, fxs::STEAM, location, v * 1.5, 0.8);
                crate::fx::probe::client_sound(fxs::STEAM.id);
            }
        }
        if !c.arrived && c.speed.value < 0.002 && ts.steam > 1.0 {
            c.arrived = true;
            let release = ts.steam / 10.0;
            for (id, v, p) in [
                ("minecraft:block.lava.extinguish", 0.25 * release, 0.78),
                ("minecraft:block.wooden_trapdoor.close", 0.2 * release, 1.5),
            ] {
                let play = SoundPlay::at(id, SoundSource::Neutral, location).with_volume(v).with_pitch(p);
                let _ = host.play_local_sound(&play, 0);
                crate::fx::probe::client_sound(id);
            }
            crate::fx::play_local(&*host, fxs::STEAM, location, 0.75 * release, 0.5);
            crate::fx::probe::client_sound("create:steam_release");
        }
        let pitch_mod = ((s.id.raw() * 10 % 13) as f32) / 36.0;
        volume = volume.min(c.distance.value / 800.0);
        let pitch = (c.speed.value * 2.0 + 0.25).clamp(0.75, 1.95) - pitch_mod;
        c.minecart.set(&*host, location, c.minecart.volume, Some(pitch * 1.5));
        volume = volume.min(c.distance.value / 1000.0);
        let e = shared.entry(train.clone()).or_insert((location, -1.0));
        if volume > e.1 {
            *e = (location, volume);
        }
        // The manual whistle, from the first carriage.
        if index == 0 {
            if ts.honk_ticks == 0 {
                c.honk.stop(&*host);
                c.honk.refused = false;
            } else {
                ts.honk_ticks -= 1;
                let honk_pitch = 2f32.powf(ts.pitch as f32 / 12.0);
                let (end, cont) = if ts.low {
                    (fxs::WHISTLE_TRAIN_MANUAL_LOW_END, fxs::WHISTLE_TRAIN_MANUAL_LOW)
                } else {
                    (fxs::WHISTLE_TRAIN_MANUAL_END, fxs::WHISTLE_TRAIN_MANUAL)
                };
                if ts.honk_ticks == 5 {
                    crate::fx::play_local(&*host, end, location, 1.0, honk_pitch);
                    crate::fx::probe::client_sound(end.id);
                }
                if ts.honk_ticks == 19 {
                    crate::fx::play_local(&*host, end, location, 0.5, honk_pitch);
                    crate::fx::probe::client_sound(end.id);
                }
                c.honk.ensure(&*host, cont.id, location);
                let fadeout = ((3 - ts.honk_ticks) as f32 / 3.0).clamp(0.0, 1.0);
                let fadein = ((ts.honk_ticks - 17) as f32 / 3.0).clamp(0.0, 1.0);
                c.honk.set(&*host, location, 1.0 - fadeout - fadein, Some(honk_pitch));
            }
        }
    }
    // `finalizeSharedVolume`: each train's loops at its loudest carriage, the others silent.
    let mut first: BTreeMap<String, i32> = BTreeMap::new();
    for c in all.carriages.values().filter(|c| c.seen) {
        let e = first.entry(c.train.clone()).or_insert(c.index);
        *e = (*e).min(c.index);
    }
    for c in all.carriages.values_mut().filter(|c| c.seen) {
        let Some((at, volume)) = shared.get(&c.train).copied() else { continue };
        let main = first.get(&c.train) == Some(&c.index);
        let volume = if main { volume.max(0.0) } else { 0.0 };
        let crossfade = c.seat.value;
        let mv = (1.0 - crossfade * 0.65) * volume / 2.0;
        c.minecart.set(&*host, at, mv, None);
        let v = volume.min(((c.speed.value - 0.25) / 4.0 + 0.01).max(0.0));
        c.seated.set(&*host, at, v * crossfade, None);
        c.wheels.set(&*host, at, v * (1.0 - crossfade) * 1.5, None);
    }
    // Carriages gone: their loops stop (`stop`).
    let gone: Vec<u64> = all.carriages.iter().filter(|(_, c)| !c.seen).map(|(k, _)| *k).collect();
    for k in gone {
        if let Some(mut c) = all.carriages.remove(&k) {
            for l in [&mut c.minecart, &mut c.wheels, &mut c.seated, &mut c.honk] {
                l.stop(&*host);
            }
        }
    }
}
