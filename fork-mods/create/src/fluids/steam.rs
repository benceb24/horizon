//! Steam engines attach to a tank face and drive a parallel shaft two blocks away.

use mod_api::{Compound, Host, LevelRef, ServerHost};

use crate::kinetics::geometry::{Axis, Dir, add};
use crate::kinetics::world::{SCROLL_VALUE, block_data, f32_tag, get_f32, get_i32};

use super::{Pos, boiler, open_end, pipes, tank};

pub const RPM: &str = "EngineRPM";
pub const CAPACITY: &str = "EngineCapacity";
const ENGINE_POS: &str = "EnginePos";

pub fn attachment(host: &dyn Host, level: LevelRef, pos: Pos) -> Option<(Dir, Dir)> {
    let (id, properties) = pipes::state_at(host, level, pos)?;
    if id != "create:steam_engine" {
        return None;
    }
    let facing = Dir::parse(properties.get("facing")?)?;
    let normal = match properties.get("face")?.as_str() {
        "floor" => Dir::Up,
        "ceiling" => Dir::Down,
        "wall" => facing,
        _ => return None,
    };
    Some((normal, facing))
}

fn twice(pos: Pos, dir: Dir) -> Pos {
    let step = dir.normal();
    add(add(pos, step), step)
}

pub fn engine_tick(host: &mut dyn ServerHost, level: LevelRef, pos: Pos) {
    let Some((normal, _)) = attachment(host, level, pos) else {
        return;
    };
    let support = add(pos, normal.opposite().normal());
    if !level.is_loaded(host, support) {
        return;
    }
    if level
        .block(host, support)
        .is_none_or(|b| !tank::is_tank(&b.id(host)))
    {
        let _ = level.destroy_block(host, pos, true, None, false);
        return;
    }
    let shaft = twice(pos, normal);
    let Some((id, props)) = pipes::state_at(host, level, shaft) else {
        return;
    };
    if id != "create:shaft" {
        return;
    }
    let Some(axis) = props.get("axis").and_then(|a| Axis::parse(a)) else {
        return;
    };
    if axis != normal.axis() {
        set_shaft(host, level, shaft, axis, true);
    }
}

fn set_shaft(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, axis: Axis, powered: bool) {
    let name = if powered { "powered_shaft" } else { "shaft" };
    open_end::set(
        host,
        level,
        pos,
        &format!("create:{name}[axis={}]", axis.name()),
    );
}

/// A shaft can only be claimed by one engine. Keep its owner until that attachment is removed.
pub fn shaft_tick(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    axis: Axis,
    nbt: &mut Compound,
) -> bool {
    let owner = super::get_pos(nbt, ENGINE_POS);
    let candidates = Dir::ALL
        .into_iter()
        .filter(|d| d.axis() != axis)
        .filter_map(|dir| {
            let at = twice(pos, dir.opposite());
            let (normal, facing) = attachment(host, level, at)?;
            if normal != dir {
                return None;
            }
            let tank_pos = add(at, dir.opposite().normal());
            let part = tank::controller_of(host, level, tank_pos)?;
            Some((at, facing, part))
        });
    let mut candidates: Vec<_> = candidates.collect();
    if let Some(owner) = owner {
        candidates.sort_by_key(|(at, _, _)| *at != owner);
    }
    let Some((at, facing, part)) = candidates.into_iter().next() else {
        if owner.is_none_or(|p| level.is_loaded(host, p)) {
            set_shaft(host, level, pos, axis, false);
        }
        return false;
    };

    let engine = block_data(host, level, at).unwrap_or_default();
    let efficiency = block_data(host, level, part.pos)
        .as_ref()
        .and_then(boiler::data)
        .map_or(0.0, |data| boiler::efficiency(data, &part));
    let mut sign = if axis == Axis::Y || facing.positive() {
        1.0
    } else {
        -1.0
    };
    if axis == Axis::Z {
        sign = -sign;
    }
    if get_i32(&engine, SCROLL_VALUE) == 1 {
        sign = -sign;
    }
    let modifier = if efficiency >= 1.0 {
        4.0
    } else {
        1.0 + (efficiency * 4.0).floor().min(2.0)
    };
    // Capacity is expressed per RPM. The modifier changes speed while preserving the
    // output of the engine at a given efficiency.
    let rpm = if efficiency > 0.0 {
        sign * 16.0 * modifier
    } else {
        0.0
    };
    let capacity = 1024.0 * efficiency / modifier;
    if owner == Some(at) && get_f32(nbt, RPM) == rpm && get_f32(nbt, CAPACITY) == capacity {
        return false;
    }
    nbt.insert(ENGINE_POS.into(), super::pos_tag(at));
    nbt.insert(RPM.into(), f32_tag(rpm));
    nbt.insert(CAPACITY.into(), f32_tag(capacity));
    true
}
