//! A basin's fluids ripple (`BasinBlockEntity.createFluidParticles`, `BasinFluidParticle`): with
//! two fluids or more in it, specks of each sit on the surface now and then (one in eight ticks),
//! and while a mixer stirs them (`areFluidsMoving`: running, its whisk down) every fluid swirls
//! out from the middle each tick.
//!
//! The client reads the basin's fluids from its synced data ([`update_tag`] puts `Fluids` there);
//! [`seen`] notes a basin when it is drawn, and [`tick`] spawns the specks. `BasinFluidParticle`
//! is a flat quad of the fluid's texture; a mod particle is a billboard of one sprite set, so the
//! port draws a small square tinted with the fluid's colour (`basin_fluid_flat`, the port's own
//! sprite), growing and shrinking as Create's does.

use std::sync::Mutex;

use mod_api::{ClientHost, Compound, FluidStack, ModParticle, ParticleProvider};

use super::rand::{self, add, centre, rotate_y};
use crate::processing::basin::{FLUIDS, TANKS};

/// Basins drawn lately: position and the client tick last seen.
static BASINS: Mutex<Vec<([i32; 3], u64)>> = Mutex::new(Vec::new());
/// Specks added and not ticked yet: spawn position, (rgb, swirling, basin centre).
static PENDING: Mutex<Vec<([f64; 3], [f32; 3], bool, [f64; 3], u64)>> = Mutex::new(Vec::new());

/// The basin's synced data gets its fluids, for the client's specks.
pub fn update_tag(nbt: &Compound, tag: &mut Compound) {
    if let Some(v) = nbt.get(&FLUIDS.into()) {
        tag.insert(FLUIDS.into(), v.clone());
    }
}

/// A basin was drawn (its renderer keeps what it drew, so this comes only now and then).
pub fn seen(pos: [i32; 3]) {
    let now = super::indicators::CLIENT_TICKS.load(std::sync::atomic::Ordering::Relaxed);
    let mut basins = BASINS.lock().unwrap();
    if let Some(b) = basins.iter_mut().find(|(p, _)| *p == pos) {
        b.1 = now;
    } else if basins.len() < 256 {
        basins.push((pos, now));
    }
}

/// The colour a fluid's speck is drawn in: water's biome blue, the others their texture's.
fn colour(host: &dyn mod_api::Host, stack: &FluidStack) -> [f32; 3] {
    let id = crate::fluids::fluid_id(host, stack).map(|i| crate::fluids::still_id(&i)).unwrap_or_default();
    let rgb: u32 = match id.as_str() {
        "minecraft:water" => 0x3F76E4,
        "minecraft:lava" => 0xD4580F,
        "minecraft:milk" | "create:milk" => 0xF4F4F4,
        "create:honey" => 0xEBAA2E,
        "create:chocolate" => 0x6A3E24,
        "create:tea" => 0x73452A,
        "create:potion" => 0x9A3FC8,
        _ => 0xC8C8C8,
    };
    super::rand::mix_colors(rgb, rgb, 0.0)
}

/// Every client tick: each basin near the camera with two fluids or more.
pub fn tick(host: &mut dyn ClientHost) {
    let now = super::indicators::CLIENT_TICKS.load(std::sync::atomic::Ordering::Relaxed);
    PENDING.lock().unwrap().retain(|e| e.4 + 4 >= now);
    let Some(eye) = host.camera().map(|c| c.position) else { return };
    let Some(level) = host.level(host.dimension()) else { return };
    let basins: Vec<[i32; 3]> = {
        let mut b = BASINS.lock().unwrap();
        b.retain(|(p, _)| (0..3).map(|i| (centre(*p)[i] - eye[i]).powi(2)).sum::<f64>() < 48.0 * 48.0);
        b.iter().map(|(p, _)| *p).collect()
    };
    let mut gone = Vec::new();
    let mut specks: Vec<([f64; 3], [f32; 3], bool, [f64; 3])> = Vec::new();
    for pos in basins {
        if level.block(&*host, pos).is_none_or(|b| b.id(&*host) != "create:basin") {
            gone.push(pos);
            continue;
        }
        // `areFluidsMoving`: the mixer above runs with its whisk down (`runningTicks <= 20`).
        let mixer = [pos[0], pos[1] + 2, pos[2]];
        let moving = level.block(&*host, mixer).is_some_and(|b| b.id(&*host) == "create:mechanical_mixer")
            && crate::kinetics::world::block_data(&*host, level, mixer).is_some_and(|d| {
                crate::kinetics::world::get_bool(&d, crate::processing::mixer::RUNNING)
                    && crate::kinetics::world::get_i32(&d, crate::processing::mixer::RUNNING_TICKS) <= 20
            });
        if !moving && rand::f32() > 0.125 {
            continue;
        }
        let fluids: Vec<FluidStack> = crate::fluids::tanks::read(&*host, level, pos, FLUIDS, TANKS)
            .into_iter()
            .flatten()
            .filter(|f| f.amount > 0)
            .collect();
        if fluids.len() < 2 {
            continue;
        }
        let total: f64 = fluids.iter().map(|f| f.amount as f64).sum();
        let fill = (total / 2000.0).clamp(0.0, 1.0);
        let (rim, space) = (0.125, 0.75);
        let surface = f64::from(pos[1]) + rim + space * fill + 0.03125;
        let segments = fluids.len() as f64;
        for (i, f) in fluids.iter().enumerate() {
            let rgb = colour(&*host, f);
            if moving {
                // `createMovingFluidParticles`: each fluid a sixteenth off the middle, the
                // segments spread round, the whole turning 18° a tick.
                let angle = 360.0 / segments * (1.0 + i as f64) + (now * 18 % 360) as f64;
                let v = add(centre(pos), rotate_y([0.0625, 0.0, 0.0], angle));
                specks.push(([v[0], surface, v[2]], rgb, true, centre(pos)));
            } else {
                let x = f64::from(pos[0]) + rim + space * f64::from(rand::f32());
                let z = f64::from(pos[2]) + rim + space * f64::from(rand::f32());
                specks.push(([x, surface, z], rgb, false, centre(pos)));
            }
        }
    }
    BASINS.lock().unwrap().retain(|(p, _)| !gone.contains(p));
    let Some(options) = super::options("create:basin_fluid") else { return };
    for (at, rgb, moving, mid) in specks {
        PENDING.lock().unwrap().push((at, rgb, moving, mid, now));
        if host.add_particle(&options, at, [0.0; 3]) {
            super::probe::client_particle("create:basin_fluid");
        }
    }
}

/// `BasinFluidParticle`: still specks live 60 ticks, swelling to an eighth of a block at half
/// their life and shrinking again; swirling ones live 20, slide from the middle out to 3/8 of a
/// block and grow as they go. Both float a little above the surface (`yOffset`).
pub struct BasinFluid;

impl ParticleProvider for BasinFluid {
    fn tick(&self, p: &mut ModParticle) {
        if p.age == 1 {
            let found = PENDING.lock().unwrap().iter().rev().find(|e| e.0 == p.position).map(|e| (e.1, e.2, e.3));
            let Some((rgb, moving, mid)) = found else {
                p.removed = true;
                return;
            };
            let lift = ((p.position[0] * 12.9898 + p.position[2] * 78.233).sin() * 43758.5453).fract().abs() / 32.0;
            p.position[1] += lift;
            p.rgba = [rgb[0], rgb[1], rgb[2], 1.0];
            p.lifetime = if moving { 20 } else { 60 };
            // state: the basin's middle, and the target radius direction's angle (moving only).
            p.state = [mid[0], mid[2], if moving { 1.0 } else { 0.0 }, (p.position[2] - mid[2]).atan2(p.position[0] - mid[0])];
            if moving {
                p.position[0] = mid[0];
                p.position[2] = mid[2];
            }
            p.previous = p.position;
        }
        p.velocity = [0.0; 3];
        let (age, life) = (p.age as f32, p.lifetime.max(1) as f32);
        if p.state[2] != 0.0 {
            let progress = f64::from(age / life);
            let (s, c) = p.state[3].sin_cos();
            p.position[0] = p.state[0] + c * 0.375 * progress;
            p.position[2] = p.state[1] + s * 0.375 * progress;
            p.size = (age / life / 8.0).max(0.03125);
        } else {
            p.size = 0.125 * (1.0 - (age - life / 2.0).abs() / life);
        }
        p.frame = 0;
    }
}
