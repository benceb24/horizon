//! Belt tunnels (`BeltTunnelBlock`, `BeltTunnelInteractionHandler`).
//!
//! A tunnel sits on a horizontal belt part, along the belt (`axis`). Its `shape` follows what is
//! beside the part under it (`getTunnelState`): a belt running away from it or anything that takes
//! items from that side opens that side (`t_left`, `t_right`, `cross`). An andesite tunnel at a
//! junction splits a stack entering it: one item to each open side in turn
//! (`flapTunnelsAndCheckIfStuck`), the stack waiting when a side can't take its item. Not ported:
//! the brass tunnel's distribution modes and filters (a brass tunnel lets items pass), the flaps'
//! animation, windows.

use mod_api::{LevelRef, ServerHost};

use crate::kinetics::geometry::{Axis, Dir};
use crate::logistics::belt::{self, Line, Slope, Transported};
use crate::processing::recipes::Book;

pub fn is_tunnel(id: &str) -> bool {
    matches!(id, "create:andesite_tunnel" | "create:brass_tunnel")
}

fn id_at(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> String {
    level
        .block(host, pos)
        .map(|b| b.id(host))
        .unwrap_or_default()
}

/// `Direction.get(POSITIVE, axis).getClockWise()`.
fn left_of(axis: Axis) -> Dir {
    match axis {
        // East's clockwise (seen from above) is south.
        Axis::X => Dir::South,
        // South's clockwise is west.
        _ => Dir::West,
    }
}

/// `BeltTunnelBlock.hasValidOutput`: what lies at `belt_pos` + `side` takes items from that side.
pub fn valid_output(host: &dyn mod_api::Host, level: LevelRef, belt_pos: [i32; 3], side: Dir) -> bool {
    let n = side.normal();
    let p = [belt_pos[0] + n[0], belt_pos[1], belt_pos[2] + n[2]];
    match id_at(host, level, p).as_str() {
        "create:belt" => level
            .block_property(host, p, "facing")
            .and_then(|f| Dir::parse(&f))
            .is_some_and(|f| f.axis() == side.axis()),
        "create:depot" | "create:item_drain" => true,
        _ => false,
    }
}

/// `getTunnelState`: the axis and shape a tunnel at `pos` takes.
pub fn shape_for(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> (Axis, &'static str) {
    let below = [pos[0], pos[1] - 1, pos[2]];
    let axis = level
        .block_property(host, below, "facing")
        .filter(|_| id_at(host, level, below) == "create:belt")
        .and_then(|f| Dir::parse(&f))
        .map_or(Axis::Z, |f| f.axis());
    let left = left_of(axis);
    let on_left = valid_output(host, level, below, left);
    let on_right = valid_output(host, level, below, left.opposite());
    let shape = match (on_left, on_right) {
        (true, true) => "cross",
        (true, false) => "t_left",
        (false, true) => "t_right",
        _ => "straight",
    };
    (axis, shape)
}

/// The sides of a tunnel that have flaps (`updateTunnelConnections`): both ends, and the open
/// sides of a junction; a side against another tunnel has none.
pub fn flaps(
    host: &dyn mod_api::Host,
    level: LevelRef,
    pos: [i32; 3],
    axis: Axis,
    shape: &str,
) -> Vec<Dir> {
    // `Iterate.horizontalDirections`.
    let mut out = Vec::new();
    for d in [Dir::South, Dir::West, Dir::North, Dir::East] {
        if d.axis() != axis {
            let positive = d.positive() ^ (d.axis() == Axis::Z);
            if matches!(shape, "straight" | "window" | "closed") {
                continue;
            }
            if positive && shape == "t_left" {
                continue;
            }
            if !positive && shape == "t_right" {
                continue;
            }
        }
        let n = d.normal();
        let next = [pos[0] + n[0], pos[1], pos[2] + n[2]];
        if is_tunnel(&id_at(host, level, next)) {
            continue;
        }
        out.push(d);
    }
    out
}

/// What a tunnel does with an item about to move on.
pub enum Through {
    Pass,
    /// It waits where it is this tick.
    Stuck,
    /// A brass tunnel took it to distribute.
    Taken,
}

/// `flapTunnelsAndCheckIfStuck` for an item moving from `t.pos` to `next`, then
/// `DisplayLinkBlock.sendToGatherers(.., itemReceived)`: links reading the tunnel it entered
/// count what passed.
#[allow(clippy::too_many_arguments)]
pub fn check(
    host: &mut dyn ServerHost,
    book: &Book,
    level: LevelRef,
    line: &Line,
    positive: bool,
    moving: Dir,
    t: &mut Transported,
    next: f32,
) -> Through {
    let count = t.stack.count() as i32;
    let current = t.pos as i32;
    let upcoming = if !positive && next == 0.0 { -1 } else { next as i32 };
    let r = check_tunnels(host, book, level, line, positive, moving, t, next);
    if line.slope == Slope::Horizontal && current != upcoming && !matches!(r, Through::Stuck) {
        let below = line.segment(upcoming);
        let pos = [below[0], below[1] + 1, below[2]];
        if matches!(id_at(&*host, level, pos).as_str(), "create:brass_tunnel" | "create:andesite_tunnel") {
            crate::redstone::display::item_received(&*host, level, pos, count);
        }
    }
    r
}

#[allow(clippy::too_many_arguments)]
fn check_tunnels(
    host: &mut dyn ServerHost,
    book: &Book,
    level: LevelRef,
    line: &Line,
    positive: bool,
    moving: Dir,
    t: &mut Transported,
    next: f32,
) -> Through {
    if line.slope != Slope::Horizontal {
        return Through::Pass;
    }
    let current = t.pos as i32;
    let mut upcoming = next as i32;
    if !positive && next == 0.0 {
        upcoming = -1;
    }
    if current == upcoming {
        return Through::Pass;
    }
    let below = line.segment(upcoming);
    let pos = [below[0], below[1] + 1, below[2]];
    if id_at(&*host, level, pos) == "create:brass_tunnel" {
        return super::brass_tunnel::on_belt(host, level, pos, moving, t, positive, current);
    }
    if id_at(&*host, level, pos) != "create:andesite_tunnel" || t.stack.count() <= 1 {
        return Through::Pass;
    }
    let shape = level
        .block_property(&*host, pos, "shape")
        .unwrap_or_default();
    let Some(axis) = level
        .block_property(&*host, pos, "axis")
        .and_then(|a| Axis::parse(&a))
    else {
        return Through::Pass;
    };
    if !matches!(shape.as_str(), "cross" | "t_left" | "t_right") || moving.axis() != axis {
        return Through::Pass;
    }
    for d in flaps(&*host, level, pos, axis, &shape) {
        if d.axis() == axis {
            continue;
        }
        let n = d.normal();
        let out = [below[0] + n[0], below[1], below[2] + n[2]];
        // `DirectBeltInputBehaviour.canInsertFromSide`.
        let id = id_at(&*host, level, out);
        let takes = match id.as_str() {
            "create:belt" => belt::line_of(&*host, level, out).is_some_and(|(l, _)| {
                let speed = crate::kinetics::world::block_data(&*host, level, l.start)
                    .map_or(0.0, |d| {
                        crate::kinetics::world::get_f32(&d, crate::kinetics::world::SPEED)
                    });
                l.slope.carries() && belt::movement(l.facing, speed) != d.opposite()
            }),
            "create:depot" | "create:item_drain" => true,
            _ => false,
        };
        if !takes {
            continue;
        }
        let mut one = t.stack.clone();
        let _ = one.set_count(1);
        let rest = if id == "create:belt" {
            belt::insert_from_side(host, level, out, d, one, 0.0, false)
        } else {
            belt::insert_into(host, book, level, out, n, one)
        };
        if rest.is_some() {
            return Through::Stuck;
        }
        let _ = t.stack.set_count(t.stack.count() - 1);
        if t.stack.count() <= 1 {
            break;
        }
    }
    Through::Pass
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn left_is_clockwise_of_the_positive_end() {
        assert_eq!(left_of(Axis::X), Dir::South);
        assert_eq!(left_of(Axis::Z), Dir::West);
    }
}
