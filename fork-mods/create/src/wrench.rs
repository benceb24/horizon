//! The wrench (`IWrenchable.onWrenched`): a click turns a Create block about the axis of the face
//! clicked. A `facing` turns clockwise about it (`getClockWise(axis)`; unchanged when it lies on
//! that axis), an `axis` becomes the third axis (`RotatedPillarKineticBlock.getRotatedBlockState`).

use mod_api::{InteractionResult, ServerHost};

use crate::kinetics::geometry::{Axis, Dir};
use crate::processing::items;

/// `Direction.getClockWise(axis)`: a quarter turn clockwise seen from the axis' positive end.
pub fn clockwise(d: Dir, axis: Axis) -> Dir {
    use Dir::*;
    match axis {
        Axis::Y => match d {
            North => East,
            East => South,
            South => West,
            West => North,
            other => other,
        },
        Axis::X => match d {
            Up => North,
            North => Down,
            Down => South,
            South => Up,
            other => other,
        },
        Axis::Z => match d {
            Up => East,
            East => Down,
            Down => West,
            West => Up,
            other => other,
        },
    }
}

/// The axis an `axis` property turns to when wrenched on a face of `face_axis`.
pub fn turned_axis(axis: Axis, face_axis: Axis) -> Axis {
    if axis == face_axis {
        return axis;
    }
    Axis::ALL
        .into_iter()
        .find(|a| *a != axis && *a != face_axis)
        .unwrap_or(axis)
}

/// A wrench click on a Create block; None when the hand holds no wrench.
pub fn on_use(
    host: &mut dyn ServerHost,
    click: &mod_api::BlockClick<'_>,
) -> Option<InteractionResult> {
    let stack = click.stack?;
    if items::item_id(&*host, stack) != "create:wrench" {
        return None;
    }
    let player = host.players().acting_player()?;
    let level = player.level(&*host)?;
    let face = Dir::from_offset(click.hit.face)?;
    let state = level.block_state(&*host, click.pos)?;
    let full = host.block_state_string(state)?;
    let (name, props) = full.split_once('[')?;
    let mut pairs: Vec<(String, String)> = props
        .trim_end_matches(']')
        .split(',')
        .filter_map(|kv| {
            kv.split_once('=')
                .map(|(k, v)| (k.to_owned(), v.to_owned()))
        })
        .collect();
    let mut changed = false;
    for (k, v) in pairs.iter_mut() {
        match k.as_str() {
            "facing" => {
                if let Some(d) = Dir::parse(v) {
                    let turned = clockwise(d, face.axis());
                    if turned != d {
                        *v = turned.name().to_owned();
                        changed = true;
                    }
                }
            }
            "axis" => {
                if let Some(a) = Axis::parse(v) {
                    let turned = turned_axis(a, face.axis());
                    if turned != a {
                        *v = turned.name().to_owned();
                        changed = true;
                    }
                }
            }
            _ => {}
        }
    }
    if !changed {
        return Some(InteractionResult::Pass);
    }
    let text = format!(
        "{name}[{}]",
        pairs
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join(",")
    );
    // A turn a block can't take (a horizontal facing turned up) is refused by the parser.
    let new = host.block_state_id(&text)?;
    let _ = level.set_block(
        host,
        click.pos,
        new,
        mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS,
    );
    Some(InteractionResult::Success)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shaft_turns_to_the_third_axis() {
        assert_eq!(turned_axis(Axis::X, Axis::Y), Axis::Z);
        assert_eq!(turned_axis(Axis::Y, Axis::Y), Axis::Y);
    }

    #[test]
    fn four_turns_come_back() {
        let mut d = Dir::North;
        for _ in 0..4 {
            d = clockwise(d, Axis::Y);
        }
        assert_eq!(d, Dir::North);
        assert_eq!(clockwise(Dir::North, Axis::Y), Dir::East);
    }
}
