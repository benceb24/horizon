//! Printed belts (`SchematicannonBlockEntity.launchBlockOrBelt`, `LaunchedItem.ForBelt`).
//!
//! The cannon skips a belt's middle parts (`shouldIgnoreBlockState`). Of its two ends, the one the
//! walk reaches last (`stripBeltIfNotLast`) flies as the whole belt; the other flies as a plain
//! shaft. The belt lands as a shaft at its target, and `BeltConnectorItem.createBelts` lays the belt
//! from there along its length, so every part links into one line. As in Create, that lays the belt
//! from the kept end: a horizontal belt facing a positive direction comes out facing the other way.

use mod_api::{BlockUpdateFlags, Compound, LevelRef, ServerHost, Tag};

use super::printer::CannonPrinter;
use crate::kinetics::geometry::{Axis, Dir};
use crate::logistics::belt::{self, Slope, MAX_LENGTH};
use crate::schematics::core::template::State;

/// `BeltBlockEntity.CasingType` names, by ordinal.
const CASINGS: [&str; 3] = ["NONE", "ANDESITE", "BRASS"];

fn facing(state: &State) -> Option<Dir> {
    state.get("facing").and_then(Dir::parse)
}

fn slope(state: &State) -> Slope {
    Slope::parse(state.get("slope").unwrap_or("horizontal"))
}

/// The shaft axis a belt part turns about: `Y` for sideways belts, else across its facing.
fn shaft_axis(facing: Dir, slope: Slope) -> Axis {
    if slope == Slope::Sideways {
        Axis::Y
    } else if facing.axis() == Axis::X {
        Axis::Z
    } else {
        Axis::X
    }
}

/// `stripBeltIfNotLast`: None for a middle part (nothing flies), the belt itself for the end the
/// walk reaches last, a shaft for the other end.
pub fn strip(state: &State) -> Option<State> {
    let part = state.get("part").unwrap_or("start");
    if part == "middle" {
        return None;
    }
    let f = facing(state)?;
    let s = slope(state);
    let start = part == "start";
    let end = part == "end";
    let last = match s {
        Slope::Downward => start,
        Slope::Upward => end,
        _ => (f.positive() && end) || (!f.positive() && start),
    };
    if last {
        return Some(state.clone());
    }
    Some(State::parse(&format!("create:shaft[axis={},waterlogged=false]", shaft_axis(f, s).name())))
}

/// The step from a part to the next one towards the other end (`nextSegmentPosition`, forward
/// from the start part, backward from the end part).
fn towards_other_end(state: &State) -> Option<[i32; 3]> {
    let s = belt::step(facing(state)?, slope(state));
    Some(if state.get("part") == Some("end") { s.map(|v| -v) } else { s })
}

/// `bbe.beltLength` and the casing of each part from the kept end on, read from the schematic.
/// Create keeps `Length` in the belt's data; schematics saved here may not have it, so it falls
/// back to counting the schematic's belt parts.
pub fn length_and_casings(printer: &CannonPrinter, rel: [i32; 3], state: &State, nbt: Option<&Compound>) -> (i32, Vec<i32>) {
    let Some(step) = towards_other_end(state) else {
        return (1, vec![0]);
    };
    let saved = nbt.and_then(|n| match n.get(&"Length".into()) {
        Some(Tag::Int(v)) if *v > 1 => Some(*v),
        _ => None,
    });
    let mut casings = Vec::new();
    let mut at = rel;
    for _ in 0..=MAX_LENGTH {
        let (here, data) = printer.state_at(at);
        if here.name != "create:belt" {
            break;
        }
        let casing = data
            .and_then(|d| match d.get(&"Casing".into()) {
                Some(Tag::String(s)) => CASINGS.iter().position(|c| *c == s.to_string_lossy()),
                _ => None,
            })
            .unwrap_or(0);
        casings.push(casing as i32);
        let part = here.get("part").unwrap_or("");
        if at != rel && (part == "start" || part == "end") {
            break;
        }
        at = [0, 1, 2].map(|i| at[i] + step[i]);
    }
    let length = saved.unwrap_or(casings.len() as i32).max(1);
    casings.resize(length as usize, 0);
    (length, casings)
}

fn is_shaft(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<Axis> {
    let block = level.block(host, pos)?.id(host);
    if block != "create:shaft" {
        return None;
    }
    Axis::parse(&level.block_property(host, pos, "axis")?)
}

/// `LaunchedItem.ForBelt.place`: a shaft at the target, then `createBelts` along the length, then
/// the casings.
pub fn place(host: &mut dyn ServerHost, level: LevelRef, target: [i32; 3], state: &State, length: i32, casings: &[i32]) {
    let (Some(f), Some(step)) = (facing(state), towards_other_end(state)) else { return };
    let axis = shaft_axis(f, slope(state));
    if let Some(shaft) = host.block_state_id(&format!("create:shaft[axis={}]", axis.name())) {
        let _ = level.set_block(host, target, shaft, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
    }
    let n = length - 1;
    let end = [0, 1, 2].map(|i| target[i] + step[i] * n);
    if n <= 0 {
        return;
    }
    let Some((facing, parts)) = belt::plan(target, axis, end, axis) else { return };
    let mut belt_slope = parts.first().map(|p| p.1).unwrap_or(Slope::Horizontal);
    let mut placed = Vec::new();
    for (p, _, part) in parts {
        let shaft = is_shaft(&*host, level, p);
        let mut part = part;
        if part == "middle" && shaft.is_some() {
            part = "pulley";
        }
        if shaft == Some(Axis::Y) {
            belt_slope = Slope::Sideways;
        }
        // `ProperWaterloggedBlock.withWater`.
        let wet = level.block(&*host, p).is_some_and(|b| b.id(&*host) == "minecraft:water")
            && level.block_property(&*host, p, "level").as_deref() == Some("0");
        let text = format!(
            "create:belt[facing={},part={},slope={},casing=false,waterlogged={}]",
            facing.name(),
            part,
            belt_slope.name(),
            wet
        );
        if let Some(id) = host.block_state_id(&text) {
            let _ = level.set_block(host, p, id, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
            placed.push(p);
        }
    }
    // The casings, counted from the target along the belt.
    for (segment, casing) in casings.iter().enumerate() {
        if *casing <= 0 {
            continue;
        }
        let at = [0, 1, 2].map(|i| target[i] + step[i] * segment as i32);
        if placed.contains(&at) {
            belt::set_casing(host, level, at, CASINGS.get(*casing as usize).copied());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_end_the_walk_reaches_last_flies_as_the_belt() {
        // East-facing: the end part is further east, reached last; the start becomes a shaft on z.
        let end = State::parse("create:belt[facing=east,part=end,slope=horizontal]");
        assert_eq!(strip(&end), Some(end.clone()));
        let start = State::parse("create:belt[facing=east,part=start,slope=horizontal]");
        assert_eq!(strip(&start), Some(State::parse("create:shaft[axis=z,waterlogged=false]")));
        // West-facing: the start part is further east.
        let start_w = State::parse("create:belt[facing=west,part=start,slope=horizontal]");
        assert_eq!(strip(&start_w), Some(start_w.clone()));
        assert_eq!(strip(&State::parse("create:belt[facing=west,part=middle,slope=horizontal]")), None);
        // Sloped up: the end is higher, printed later.
        let up_end = State::parse("create:belt[facing=north,part=end,slope=upward]");
        assert_eq!(strip(&up_end), Some(up_end.clone()));
    }
}
