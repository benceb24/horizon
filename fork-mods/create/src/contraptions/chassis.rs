//! Chassis (`AbstractChassisBlock`, `LinearChassisBlock`, `RadialChassisBlock`,
//! `ChassisBlockEntity`).
//!
//! A chassis a contraption reaches takes the chassis joined to it (linear ones of the same
//! kind on the same axis on any side, radial ones on the same axis along it) and the blocks its
//! sticky faces hold (`getIncludedBlockPositions`): a linear chassis the line of blocks off each
//! sticky end up to its range (and off a plain end in the direction a piston pushes it), a
//! radial one the blocks within its radius in the plane across its axis, reached from each
//! sticky side. The range is the block entity's `ScrollValue` (1 to `maxChassisRange`, 8 by
//! default), set on its value box with a wrench. Slime balls or super glue make the clicked
//! face sticky (or every face, when it already is); sneaking with an empty hand clears it.

use mod_api::{Compound, Host, LevelRef};

use super::{add, brittle, id_at, movement_necessary, not_supportive};
use crate::kinetics::geometry::{Axis, Dir};

/// `maxChassisRange / 2`, the range a new chassis starts with.
pub const DEFAULT_RANGE: i32 = super::MAX_CHASSIS_RANGE / 2;

pub fn is_chassis(id: &str) -> bool {
    matches!(
        id,
        "create:linear_chassis" | "create:secondary_linear_chassis" | "create:radial_chassis"
    )
}

/// The range kept in a chassis' data.
pub fn range(nbt: &Compound) -> i32 {
    match nbt.get(&crate::kinetics::world::SCROLL_VALUE.into()) {
        Some(mod_api::Tag::Int(v)) => (*v).clamp(1, super::MAX_CHASSIS_RANGE),
        _ => DEFAULT_RANGE,
    }
}

pub fn axis_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<Axis> {
    match level.block_property(host, pos, "axis")?.as_str() {
        "x" => Some(Axis::X),
        "y" => Some(Axis::Y),
        "z" => Some(Axis::Z),
        _ => None,
    }
}

fn positive(axis: Axis) -> Dir {
    match axis {
        Axis::X => Dir::East,
        Axis::Y => Dir::Up,
        Axis::Z => Dir::South,
    }
}

/// `getGlueableSide`: the state property that makes `face` sticky, if the face has one.
pub fn glueable_side(id: &str, axis: Axis, face: Dir) -> Option<&'static str> {
    if id == "create:radial_chassis" {
        return match (axis, face) {
            (Axis::X, Dir::North) => Some("sticky_west"),
            (Axis::X, Dir::South) => Some("sticky_east"),
            (Axis::X, Dir::Up) => Some("sticky_north"),
            (Axis::X, Dir::Down) => Some("sticky_south"),
            (Axis::Y, Dir::North) => Some("sticky_north"),
            (Axis::Y, Dir::South) => Some("sticky_south"),
            (Axis::Y, Dir::East) => Some("sticky_east"),
            (Axis::Y, Dir::West) => Some("sticky_west"),
            (Axis::Z, Dir::Up) => Some("sticky_north"),
            (Axis::Z, Dir::Down) => Some("sticky_south"),
            (Axis::Z, Dir::East) => Some("sticky_east"),
            (Axis::Z, Dir::West) => Some("sticky_west"),
            _ => None,
        };
    }
    if face.axis() != axis {
        return None;
    }
    Some(if face == positive(axis) {
        "sticky_top"
    } else {
        "sticky_bottom"
    })
}

fn sticky(host: &dyn Host, level: LevelRef, pos: [i32; 3], id: &str, axis: Axis, face: Dir) -> bool {
    glueable_side(id, axis, face)
        .is_some_and(|k| level.block_property(host, pos, k).as_deref() == Some("true"))
}

/// `addAttachedChasses`: the chassis joined to the one at `pos`.
pub fn attached(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Vec<[i32; 3]> {
    let id = id_at(host, level, pos);
    let Some(axis) = axis_at(host, level, pos) else {
        return Vec::new();
    };
    let dirs: Vec<Dir> = if id == "create:radial_chassis" {
        Dir::ALL.into_iter().filter(|d| d.axis() == axis).collect()
    } else {
        Dir::ALL.to_vec()
    };
    dirs.into_iter()
        .map(|d| add(pos, d, 1))
        .filter(|p| id_at(host, level, *p) == id && axis_at(host, level, *p) == Some(axis))
        .collect()
}

/// `getIncludedBlockPositions(forcedMovement)` of the chassis at `pos`.
pub fn included(
    host: &dyn Host,
    level: LevelRef,
    pos: [i32; 3],
    forced: Option<Dir>,
) -> Vec<[i32; 3]> {
    let id = id_at(host, level, pos);
    let Some(axis) = axis_at(host, level, pos) else {
        return Vec::new();
    };
    let range = crate::kinetics::world::block_data(host, level, pos)
        .map(|n| self::range(&n))
        .unwrap_or(DEFAULT_RANGE);
    let mut out = Vec::new();
    if id != "create:radial_chassis" {
        for facing in [positive(axis), positive(axis).opposite()] {
            let stuck = sticky(host, level, pos, &id, axis, facing);
            for i in 1..=range {
                let current = add(pos, facing, i);
                if forced != Some(facing) && !stuck {
                    break;
                }
                if !movement_necessary(host, level, current) || brittle(host, level, current) {
                    break;
                }
                out.push(current);
                if not_supportive(host, level, current, facing) {
                    break;
                }
            }
        }
        return out;
    }
    let radius = range as f64 + 0.5;
    for facing in Dir::ALL {
        if facing.axis() == axis || !sticky(host, level, pos, &id, axis, facing) {
            continue;
        }
        let mut frontier = std::collections::VecDeque::from([add(pos, facing, 1)]);
        let mut visited = std::collections::HashSet::new();
        while let Some(search) = frontier.pop_front() {
            if visited.contains(&search) {
                continue;
            }
            // `closerThan`: distance between block corners, strictly less.
            let d2: f64 = (0..3).map(|i| ((search[i] - pos[i]) as f64).powi(2)).sum();
            if d2 >= radius * radius {
                continue;
            }
            if !movement_necessary(host, level, search) || brittle(host, level, search) {
                continue;
            }
            visited.insert(search);
            if search != pos {
                out.push(search);
            }
            for offset in Dir::ALL {
                if offset.axis() == axis {
                    continue;
                }
                if search == pos && offset != facing {
                    continue;
                }
                if not_supportive(host, level, search, offset) {
                    continue;
                }
                frontier.push_back(add(search, offset, 1));
            }
        }
    }
    out
}

/// `AbstractChassisBlock.useItemOn`: the new state for a click on `face` holding slime (or
/// super glue), or sneaking with an empty hand. None when nothing changes.
pub fn glue_click(
    host: &dyn Host,
    level: LevelRef,
    pos: [i32; 3],
    face: Dir,
    slime: bool,
) -> Option<Vec<(&'static str, bool)>> {
    let id = id_at(host, level, pos);
    let axis = axis_at(host, level, pos)?;
    let side = glueable_side(&id, axis, face)?;
    let on = |k: &str| level.block_property(host, pos, k).as_deref() == Some("true");
    if slime && on(side) {
        // Already sticky: every other face that can be.
        let rest: Vec<(&'static str, bool)> = Dir::ALL
            .into_iter()
            .filter_map(|d| glueable_side(&id, axis, d))
            .filter(|k| !on(k))
            .map(|k| (k, true))
            .collect();
        return Some(rest);
    }
    if on(side) == slime {
        return None;
    }
    Some(vec![(side, slime)])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn radial_sides_name_their_compass_face_across_the_axis() {
        let r = "create:radial_chassis";
        assert_eq!(glueable_side(r, Axis::Y, Dir::North), Some("sticky_north"));
        assert_eq!(glueable_side(r, Axis::X, Dir::Up), Some("sticky_north"));
        assert_eq!(glueable_side(r, Axis::X, Dir::East), None);
        let l = "create:linear_chassis";
        assert_eq!(glueable_side(l, Axis::X, Dir::East), Some("sticky_top"));
        assert_eq!(glueable_side(l, Axis::X, Dir::West), Some("sticky_bottom"));
        assert_eq!(glueable_side(l, Axis::X, Dir::Up), None);
    }
}
