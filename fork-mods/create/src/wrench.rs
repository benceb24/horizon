//! The wrench (`IWrenchable.onWrenched`): a click turns a Create block about the axis of the face
//! clicked. A `facing` turns clockwise about it (`getClockWise(axis)`; unchanged when it lies on
//! that axis), an `axis` becomes the third axis (`RotatedPillarKineticBlock.getRotatedBlockState`).

use mod_api::{Host, HostBlockStates, InteractionResult, ServerHost};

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
    // A feature's block turns by its own rules (`Feature::wrench`).
    if let Some(answer) = crate::features::FEATURES.iter().find_map(|f| f.wrench(host, click)) {
        return Some(answer);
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
    // `MechanicalCrafterBlock.onWrenched`: on its front the arrow turns (`cycle(POINTING)`).
    if name == "create:mechanical_crafter"
        && pairs.iter().any(|(k, v)| k == "facing" && Dir::parse(v) == Some(face))
    {
        for (k, v) in pairs.iter_mut() {
            if k == "pointing" {
                *v = crate::processing::crafter::next_pointing(v).to_owned();
                changed = true;
            }
        }
        if changed {
            let text = format!(
                "{name}[{}]",
                pairs.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(",")
            );
            let new = host.block_state_id(&text)?;
            let _ = level.set_block(
                host,
                click.pos,
                new,
                mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS,
            );
            crate::fx::machines::wrench_rotate(host, level, click.pos);
            return Some(InteractionResult::Success);
        }
    }
    // `FunnelBlock.onWrenched`: a funnel switches between extracting and collecting.
    let funnel = name.ends_with("_funnel");
    for (k, v) in pairs.iter_mut() {
        if funnel {
            if k == "extracting" {
                *v = if v == "true" { "false" } else { "true" }.to_owned();
                changed = true;
            }
            // `BeltFunnelBlock.onWrenched`: pulling and pushing swap, extended and retracted
            // swap (a retracted one over a sloped belt stays).
            if k == "shape" {
                let sloped = level
                    .block_property(&*host, [click.pos[0], click.pos[1] - 1, click.pos[2]], "slope")
                    .is_some_and(|s| s != "horizontal");
                let new = match v.as_str() {
                    "pulling" => "pushing",
                    "pushing" => "pulling",
                    "extended" => "retracted",
                    "retracted" if !sloped => "extended",
                    other => other,
                };
                changed |= new != v;
                *v = new.to_owned();
            }
            continue;
        }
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
    crate::fx::machines::wrench_rotate(host, level, click.pos);
    Some(InteractionResult::Success)
}

/// Whether the player with entity id `id` sneaks (`Player.isShiftKeyDown`).
pub fn sneaking(host: &dyn Host, id: i32) -> bool {
    u32::try_from(id)
        .ok()
        .and_then(|id| host.entity(id))
        .and_then(|e| e.is_shift_key_down(host))
        .unwrap_or(false)
}

/// Blocks a sneaking wrench picks up: Create's own (`IWrenchable.onSneakWrenched`) and the
/// `create:wrench_pickup` tag (`WrenchItem.canWrenchPickup`: rails, redstone parts...).
fn wrench_pickup(host: &dyn Host, name: &str, block: mod_api::BlockKey) -> bool {
    name.starts_with("create:") || host.block_in_tag(block, "create:wrench_pickup") == Some(true)
}

/// `WrenchItem.useOn` for a sneaking player (the block's own use is skipped then): the block
/// goes into the player's inventory (`onSneakWrenched`: drops placed back in the inventory, none
/// in creative) and is removed.
pub fn sneak_use(
    host: &mut dyn ServerHost,
    pos: [i32; 3],
    player_entity_id: i32,
    wrench: &mod_api::ItemStack,
) -> Option<InteractionResult> {
    if !sneaking(&*host, player_entity_id) {
        return None;
    }
    let player = host.players().acting_player()?;
    let level = player.level(&*host)?;
    let state = level.block_state(&*host, pos)?;
    let states = host.block_states();
    let name = mod_api::BlockMetadata::name(&states, state.block())
        .ok()?
        .to_owned();
    if !wrench_pickup(&*host, &name, state.block()) {
        return None;
    }
    // `IWrenchable.onSneakWrenched`: `Block.getDrops` with the wrench as the tool (no
    // correct-tool check: blocks that need a pickaxe drop too) into the inventory, none in
    // creative, then `destroyBlock(pos, false)`.
    if !player.is_creative(&*host).unwrap_or(false) {
        let drops = level
            .block_drops(host, pos, Some(wrench), Some(player.entity()))
            .ok()
            .flatten()
            .unwrap_or_default();
        for d in drops {
            let _ = player.give_stack(host, d);
        }
    }
    match level.destroy_block(host, pos, false, None, false) {
        Ok(_) => {
            crate::fx::machines::wrench_remove(host, level, pos);
            Some(InteractionResult::Success)
        }
        Err(_) => Some(InteractionResult::Pass),
    }
}

/// The wrench item: sneak-clicks pick blocks up.
pub struct WrenchItem;

#[mod_api::horizon_part]
impl mod_api::ItemPart for WrenchItem {
    fn use_on(
        &self,
        host: mod_api::HostSide<'_>,
        event: &mut mod_api::UseOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let mod_api::HostSide::Server(host) = host else {
            return None;
        };
        sneak_use(host, event.pos, event.player_entity_id, event.stack)
    }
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
