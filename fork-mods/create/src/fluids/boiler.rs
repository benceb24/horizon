//! A tank with a steam engine becomes a boiler. Its intake measures water flow,
//! and its output is limited by the tank volume, water supply and heat below it.

use mod_api::{
    Compound, FluidResource, Host, LevelRef, ResourceHandler, ServerHost, Tag, Transaction,
};

use crate::kinetics::geometry::{Axis, Dir, add};
use crate::kinetics::world::{bool_tag, f32_tag, get_bool, get_f32, get_i32};

use super::{Pos, tank};

pub const BOILER: &str = "Boiler";
const SUPPLY: &str = "Supply";
const ACTIVE_HEAT: &str = "ActiveHeat";
const PASSIVE_HEAT: &str = "PassiveHeat";
const ENGINES: &str = "Engines";
const INTAKE: &str = "BoilerIntake";
const SAMPLE_INDEX: &str = "SampleIndex";
const SAMPLES: &str = "Samples";
const SAMPLE_TICKS: i64 = 5;
const SAMPLE_COUNT: usize = 10;

pub fn data(nbt: &Compound) -> Option<&Compound> {
    match nbt.get(&BOILER.into()) {
        Some(Tag::Compound(data)) if get_i32(data, ENGINES) > 0 => Some(data),
        _ => None,
    }
}

fn size_limit(part: &tank::Part) -> i32 {
    (part.width * part.width * part.height / 4).min(18)
}

fn water_limit(boiler: &Compound) -> i32 {
    (get_f32(boiler, SUPPLY).ceil() as i32 / 10).min(18)
}

fn passive(boiler: &Compound, part: &tank::Part) -> bool {
    get_bool(boiler, PASSIVE_HEAT) && size_limit(part) > 0 && water_limit(boiler) > 0
}

fn level(boiler: &Compound, part: &tank::Part) -> i32 {
    get_i32(boiler, ACTIVE_HEAT)
        .min(size_limit(part))
        .min(water_limit(boiler))
}

pub fn gauge(boiler: &Compound, part: &tank::Part) -> f32 {
    if passive(boiler, part) {
        0.125
    } else if size_limit(part) > 0 {
        level(boiler, part) as f32 / size_limit(part) as f32
    } else {
        0.0
    }
}

pub(super) fn efficiency(boiler: &Compound, part: &tank::Part) -> f32 {
    let engines = get_i32(boiler, ENGINES) as f32;
    if passive(boiler, part) {
        0.125 / engines
    } else {
        (level(boiler, part) as f32 / engines).clamp(0.0, 1.0)
    }
}

fn heaters(host: &dyn Host, level: LevelRef, part: &tank::Part) -> (i32, bool) {
    let mut active = 0;
    let mut passive = false;
    for x in 0..part.width {
        for z in 0..part.width {
            let at = add(part.pos, [x, -1, z]);
            let Some(block) = level.block(host, at) else {
                continue;
            };
            if block.id(host) == "create:blaze_burner" {
                match level.block_property(host, at, "blaze").as_deref() {
                    Some("seething") => active += 2,
                    Some("kindled" | "fading") => active += 1,
                    Some("smouldering") => passive = true,
                    _ => {}
                }
            } else if host.block_in_tag(block, "create:passive_boiler_heaters") == Some(true)
                && level.block_property(host, at, "lit").as_deref() != Some("false")
            {
                passive = true;
            }
        }
    }
    (active, passive && active == 0)
}

/// Check attachments along the outer faces of the multiblock.
fn engines(host: &dyn Host, level: LevelRef, part: &tank::Part) -> i32 {
    let [x, y, z] = part.pos;
    let mut count = 0;
    for face in Dir::ALL {
        let (width, height) = if face.axis() == Axis::Y {
            (part.width, part.width)
        } else {
            (part.width, part.height)
        };
        for u in 0..width {
            for v in 0..height {
                let edge = match face {
                    Dir::Down => [x + u, y - 1, z + v],
                    Dir::Up => [x + u, y + part.height, z + v],
                    Dir::North => [x + u, y + v, z - 1],
                    Dir::South => [x + u, y + v, z + part.width],
                    Dir::West => [x - 1, y + v, z + u],
                    Dir::East => [x + part.width, y + v, z + u],
                };
                if super::steam::attachment(host, level, edge).is_some_and(|(dir, _)| dir == face) {
                    count += 1;
                }
            }
        }
    }
    count
}

pub fn tick(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    nbt: &mut Compound,
) -> Option<bool> {
    let time = level.game_time(host).unwrap_or_default();
    if time.rem_euclid(SAMPLE_TICKS) != 0
        || super::get_pos(nbt, tank::CONTROLLER).is_some_and(|controller| controller != pos)
    {
        return None;
    }
    let part = tank::read_part(host, pos, nbt);
    let count = engines(host, level, &part);
    let old = data(nbt).cloned();
    if count == 0 {
        if old.is_some() {
            nbt.remove(&BOILER.into());
            nbt.remove(&INTAKE.into());
            return Some(true);
        }
        return None;
    }

    let mut boiler = old.clone().unwrap_or_default();
    if old.is_none() && part.window {
        tank::set_windows(host, level, &part, false);
        nbt.insert(tank::WINDOW.into(), bool_tag(false));
    }
    let (active, passive) = heaters(host, level, &part);
    let sample = get_i32(nbt, INTAKE) as f32 / SAMPLE_TICKS as f32;
    let index = get_i32(&boiler, SAMPLE_INDEX).rem_euclid(SAMPLE_COUNT as i32) as usize;
    let mut samples = match boiler.remove(&SAMPLES.into()) {
        Some(Tag::List(samples)) if samples.len() == SAMPLE_COUNT => samples,
        _ => vec![f32_tag(get_f32(&boiler, SUPPLY).trunc()); SAMPLE_COUNT],
    };
    samples[index] = f32_tag(sample);
    let next = (index + 1) % SAMPLE_COUNT;
    let mut supply = sample.max(get_f32(&boiler, SUPPLY));
    if next == 0 {
        supply = samples.iter().fold(0.0_f32, |max, tag| match tag {
            Tag::Float(rate) => max.max(f32::from_bits(*rate)),
            _ => max,
        });
    }
    if level
        .block(host, pos)
        .is_some_and(|b| b.id(host) == "create:creative_fluid_tank")
    {
        supply = 200.0;
    }

    boiler.insert(SUPPLY.into(), f32_tag(supply));
    boiler.insert(ACTIVE_HEAT.into(), Tag::Int(active));
    boiler.insert(PASSIVE_HEAT.into(), bool_tag(passive));
    boiler.insert(ENGINES.into(), Tag::Int(count));
    boiler.insert(SAMPLE_INDEX.into(), Tag::Int(next as i32));
    boiler.insert(SAMPLES.into(), Tag::List(samples));
    nbt.insert(BOILER.into(), Tag::Compound(boiler.clone()));
    nbt.remove(&INTAKE.into());
    // Supply and heat change the dial. Sample history is saved locally.
    Some(old.is_none_or(|old| {
        [SUPPLY, ACTIVE_HEAT, PASSIVE_HEAT, ENGINES]
            .iter()
            .any(|k| old.get(&(*k).into()) != boiler.get(&(*k).into()))
    }))
}

pub struct Intake {
    pub level: LevelRef,
    pub pos: Pos,
}

impl ResourceHandler<FluidResource> for Intake {
    fn size(&self, _: &mut dyn ServerHost) -> usize {
        1
    }

    fn resource(&self, _: &mut dyn ServerHost, _: usize) -> Option<FluidResource> {
        None
    }

    fn amount(&self, _: &mut dyn ServerHost, _: usize) -> u32 {
        0
    }

    fn capacity(&self, _: &mut dyn ServerHost, index: usize, _: &FluidResource) -> u32 {
        if index == 0 { 10_000 } else { 0 }
    }

    fn is_valid(&self, host: &mut dyn ServerHost, index: usize, resource: &FluidResource) -> bool {
        index == 0
            && resource.fluid().key().is_some_and(|water| {
                Some(water) == host.fluid_key("minecraft:water")
                    || Some(water) == host.fluid_key("minecraft:flowing_water")
            })
    }

    fn insert(
        &self,
        host: &mut dyn ServerHost,
        _: &Transaction,
        index: usize,
        resource: &FluidResource,
        amount: u32,
    ) -> u32 {
        if !self.is_valid(host, index, resource) {
            return 0;
        }
        let Some(entity) = host.block_entity(self.level, self.pos) else {
            return 0;
        };
        let Some(nbt) = entity.data(host) else {
            return 0;
        };
        if data(&nbt).is_none() {
            return 0;
        }
        let mut delta = Compound::new();
        let sum = get_i32(&nbt, INTAKE).saturating_add(amount.min(i32::MAX as u32) as i32);
        delta.insert(INTAKE.into(), Tag::Int(sum));
        if entity.merge_data(host, delta).is_ok() {
            amount
        } else {
            0
        }
    }

    fn extract(
        &self,
        _: &mut dyn ServerHost,
        _: &Transaction,
        _: usize,
        _: &FluidResource,
        _: u32,
    ) -> u32 {
        0
    }
}
