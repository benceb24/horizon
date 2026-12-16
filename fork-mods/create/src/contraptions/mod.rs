//! Contraptions: blocks Create's controllers take out of the level and move as one, on the
//! engine's moving structures (`assemble_structure`, `set_structure_pose`,
//! `disassemble_structure`).
//!
//! `search` gathers what a controller carries as `Contraption.searchMovedStructure` does: from
//! the blocks it starts with, every block stuck to them (slime and honey), attached to them
//! (`BlockMovementChecks.isBlockAttachedTowards`: torches, buttons, levers, ladders, signs, rails,
//! carpets and the like resting on or hanging from them) or glued to them (super glue), up to
//! `MAX_BLOCKS`, and what chassis hold (`chassis`). Not ported: the movement checks of other
//! mods' blocks.

pub mod actors;
pub mod bearing;
pub mod cart;
pub mod chassis;
pub mod clockwork;
pub mod gantry;
pub mod glue;
pub mod glue_view;
pub mod interact;
pub mod piston;
pub mod psi;
pub mod pulley;
pub mod storage;
pub mod seats;
pub mod more;

use std::collections::{HashSet, VecDeque};

use mod_api::{Host, LevelRef};

use crate::kinetics::geometry::Dir;

/// `contraptions.maxBlocksMoved`.
pub const MAX_BLOCKS: usize = 2048;
/// `kinetics.maxChassisRange` (how far a piston pushes a line of blocks).
pub const MAX_CHASSIS_RANGE: i32 = 16;

pub fn id_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> String {
    level
        .block(host, pos)
        .map(|b| b.id(host))
        .unwrap_or_default()
}

pub fn add(p: [i32; 3], d: Dir, n: i32) -> [i32; 3] {
    let v = d.normal();
    [p[0] + v[0] * n, p[1] + v[1] * n, p[2] + v[2] * n]
}

/// `BlockMovementChecks.isMovementNecessary`: not air (nor a replaceable fluid or plant).
pub fn movement_necessary(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    let id = id_at(host, level, pos);
    // `isMovementNecessaryFallback`: brittle blocks and `#create:movable_empty_collider` move;
    // other blocks without a collision box (crops, flowers, grass) stay.
    if id.is_empty() || id.ends_with(":air") {
        return false;
    }
    if brittle(host, level, pos) || in_block_tag(host, &id, "create:movable_empty_collider") {
        return true;
    }
    // An unknown shape (a client without the query) counts as solid, as before.
    let no_collision = level
        .block_state(host, pos)
        .and_then(|s| level.block_shape(host, s, pos, mod_api::BlockShapeKind::Collision))
        .is_some_and(|b| b.is_empty());
    if no_collision {
        return false;
    }
    !crate::fluids::pipes::replaceable(host, level, pos, &id)
}

fn in_block_tag(host: &dyn Host, id: &str, tag: &str) -> bool {
    let (Some(reg), Some(i)) = (
        crate::processing::items::ident("minecraft:block"),
        crate::processing::items::ident(id),
    ) else {
        return false;
    };
    host.registry_entry_in_tag(&mod_api::RegistryEntry::new(reg, i), tag)
        .unwrap_or(false)
}

/// `BlockMovementChecks.isMovementAllowed`: what can't be moved (unbreakable blocks and the ones
/// vanilla's pistons refuse).
pub fn movement_allowed(id: &str) -> bool {
    !matches!(
        id,
        "minecraft:bedrock"
            | "minecraft:obsidian"
            | "minecraft:crying_obsidian"
            | "minecraft:respawn_anchor"
            | "minecraft:reinforced_deepslate"
            | "minecraft:end_portal_frame"
            | "minecraft:end_portal"
            | "minecraft:end_gateway"
            | "minecraft:nether_portal"
            | "minecraft:barrier"
            | "minecraft:command_block"
            | "minecraft:chain_command_block"
            | "minecraft:repeating_command_block"
            | "minecraft:structure_block"
            | "minecraft:jigsaw"
            | "minecraft:light"
            | "minecraft:piston_head"
            | "minecraft:moving_piston"
    )
}

fn sticky(id: &str) -> bool {
    matches!(id, "minecraft:slime_block" | "minecraft:honey_block")
}

/// `canStickTo` both ways: one of them sticky, never slime to honey.
fn stick(a: &str, b: &str) -> bool {
    let pair = |x: &str, y: &str| x == "minecraft:slime_block" && y == "minecraft:honey_block";
    (sticky(a) || sticky(b)) && !pair(a, b) && !pair(b, a)
}

/// Blocks that stand on the block below them and go with it.
fn rests_on_below(id: &str) -> bool {
    let path = id.split(':').nth(1).unwrap_or("");
    matches!(
        path,
        "torch"
            | "soul_torch"
            | "redstone_torch"
            | "copper_torch"
            | "redstone_wire"
            | "repeater"
            | "comparator"
            | "rail"
            | "powered_rail"
            | "detector_rail"
            | "activator_rail"
            | "lantern"
            | "soul_lantern"
            | "flower_pot"
            | "snow"
            | "lever"
    ) || path.ends_with("_carpet")
        || path.ends_with("_pressure_plate")
        || path.ends_with("_sign") && !path.contains("wall") && !path.contains("hanging")
        || path.ends_with("_banner") && !path.contains("wall")
        || path.ends_with("_button")
        || path.ends_with("_door")
}

/// `BlockMovementChecks.isBlockAttachedTowards(state at pos, direction)`: the block at `pos`
/// holds on to its neighbour towards `d`.
pub fn attached_towards(host: &dyn Host, level: LevelRef, pos: [i32; 3], d: Dir) -> bool {
    let id = id_at(host, level, pos);
    let path = id.split(':').nth(1).unwrap_or("");
    let prop = |k: &str| level.block_property(host, pos, k);
    let facing = prop("facing").and_then(|f| Dir::parse(&f));
    // Buttons, levers, grindstones: `face` and `facing`.
    if let Some(face) = prop("face") {
        return match face.as_str() {
            "floor" => d == Dir::Down,
            "ceiling" => d == Dir::Up,
            _ => facing.is_some_and(|f| f.opposite() == d),
        };
    }
    if path.contains("wall_")
        || path == "ladder"
        || path.ends_with("wall_sign")
        || path.ends_with("wall_banner")
        || path == "tripwire_hook"
        || path == "cocoa"
    {
        return facing.is_some_and(|f| f.opposite() == d);
    }
    // `StickerBlock` extended: its face holds what is in front of it, unless that can't be
    // held from this side.
    if id == "create:sticker" {
        return prop("extended").as_deref() == Some("true")
            && facing == Some(d)
            && !not_supportive(host, level, add(pos, d, 1), d.opposite());
    }
    // `AttachedActorBlock` (harvesters, ploughs): held by the block behind it.
    if matches!(
        id.as_str(),
        "create:mechanical_harvester" | "create:mechanical_plough"
    ) {
        return facing.is_some_and(|f| f.opposite() == d);
    }
    // `SailBlock`: attached to every neighbour in its plane.
    if crate::contraptions::bearing::is_sail(&id) {
        return facing.is_some_and(|f| f.axis() != d.axis());
    }
    if prop("hanging").as_deref() == Some("true") {
        return d == Dir::Up;
    }
    if path.ends_with("_hanging_sign") && !path.contains("wall") {
        return d == Dir::Up;
    }
    if path.ends_with("_door") {
        // The halves hold each other; the lower one stands on its block.
        let lower = prop("half").as_deref() == Some("lower");
        return if lower {
            d == Dir::Up || d == Dir::Down
        } else {
            d == Dir::Down
        };
    }
    if rests_on_below(&id) {
        return d == Dir::Down;
    }
    false
}

/// `BlockMovementChecks.isBrittle`, near enough: blocks that hang on or stand on another.
pub fn brittle(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    let id = id_at(host, level, pos);
    let path = id.split(':').nth(1).unwrap_or("");
    level.block_property(host, pos, "hanging").is_some()
        || path == "ladder"
        || path.ends_with("torch")
        || path.ends_with("_sign")
        || path.ends_with("pressure_plate")
        || path.ends_with("_button")
        || path == "lever"
        || path.ends_with("rail")
        || matches!(path, "repeater" | "comparator" | "redstone_wire")
        || path.ends_with("_carpet")
}

/// `BlockMovementChecks.isNotSupportive(state, d)`: the block at `pos` doesn't push what is
/// beyond it towards `d` (a drill or saw facing that way works on it instead).
pub fn not_supportive(host: &dyn Host, level: LevelRef, pos: [i32; 3], d: Dir) -> bool {
    let id = id_at(host, level, pos);
    let facing = level
        .block_property(host, pos, "facing")
        .and_then(|f| Dir::parse(&f));
    match id.as_str() {
        "create:mechanical_drill"
        | "create:mechanical_bearing"
        | "create:mechanical_saw"
        | "create:portable_storage_interface"
        | "create:portable_fluid_interface"
        | "create:mechanical_harvester"
        | "create:mechanical_plough"
        | "create:contraption_controls" => facing == Some(d),
        "create:cart_assembler" | "create:rope_pulley" => d == Dir::Down,
        // A retracted sticker's face holds nothing.
        "create:sticker" if level.block_property(host, pos, "extended").as_deref() != Some("true") => facing == Some(d),
        "create:piston_extension_pole" | "create:mechanical_piston_head" => {
            facing.is_some_and(|f| f.axis() != d.axis())
        }
        _ if bearing::is_sail(&id) => facing.is_some_and(|f| f.axis() == d.axis()),
        _ if id.ends_with("_carpet") => d == Dir::Up,
        _ if id.ends_with("sliding_door") => false,
        _ => brittle(host, level, pos),
    }
}

/// What `searchMovedStructure` gathers from `start` (`frontier`): every block reached through
/// sticking, attachment or glue, leaving out `exclude` (the controller and what it keeps).
/// None when a block that can't move is reached.
pub fn search(
    host: &dyn Host,
    level: LevelRef,
    frontier: Vec<[i32; 3]>,
    exclude: &HashSet<[i32; 3]>,
    glue: &[glue::Glue],
) -> Option<Vec<[i32; 3]>> {
    search_forced(host, level, frontier, exclude, glue, None)
}

/// `search` with the direction a piston moves the blocks (`forcedDirection`: a linear chassis
/// pushed along its axis takes the line in front of it even without a sticky face).
pub fn search_forced(
    host: &dyn Host,
    level: LevelRef,
    frontier: Vec<[i32; 3]>,
    exclude: &HashSet<[i32; 3]>,
    glue: &[glue::Glue],
    forced: Option<Dir>,
) -> Option<Vec<[i32; 3]>> {
    let mut seen: HashSet<[i32; 3]> = HashSet::new();
    let mut out = Vec::new();
    let mut queue: VecDeque<[i32; 3]> = frontier.into_iter().collect();
    while let Some(pos) = queue.pop_front() {
        if seen.contains(&pos) || exclude.contains(&pos) {
            continue;
        }
        seen.insert(pos);
        if !movement_necessary(host, level, pos) {
            continue;
        }
        let id = id_at(host, level, pos);
        if !movement_allowed(&id) {
            return None;
        }
        out.push(pos);
        if out.len() > MAX_BLOCKS {
            return None;
        }
        // A cart assembler right under a moved block goes too (a second assembler under a
        // cart contraption, `Contraption.moveBlock`).
        // Its rail shape has no collision box, so it is taken here, not through the queue; the
        // cart assembler works out what it means (`testSecondaryCartAssembler`), and the search
        // goes no further from it.
        let below = add(pos, Dir::Down, 1);
        if !seen.contains(&below) && !exclude.contains(&below) && id_at(host, level, below) == cart::BLOCK {
            seen.insert(below);
            out.push(below);
        }
        // `moveChassis`: the chassis joined to it and the blocks it holds.
        if chassis::is_chassis(&id) {
            for p in chassis::attached(host, level, pos)
                .into_iter()
                .chain(chassis::included(host, level, pos, forced))
            {
                if !seen.contains(&p) && !exclude.contains(&p) {
                    queue.push_back(p);
                }
            }
        }
        for d in Dir::ALL {
            let next = add(pos, d, 1);
            if seen.contains(&next) || exclude.contains(&next) {
                continue;
            }
            if !movement_necessary(host, level, next) {
                continue;
            }
            let other = id_at(host, level, next);
            // `moveBlock`: what can't move stops the whole thing only in the forced direction.
            if !movement_allowed(&other) {
                if forced == Some(d) {
                    return None;
                }
                continue;
            }
            let glued = glue.iter().any(|g| g.joins(pos, next));
            let attached = attached_towards(host, level, pos, d)
                || attached_towards(host, level, next, d.opposite());
            // Every block pushes what is in front of it the way a piston moves them.
            let pushed = forced == Some(d) && !not_supportive(host, level, pos, d);
            if stick(&id, &other) || attached || glued || pushed {
                queue.push_back(next);
            }
        }
    }
    Some(out)
}

/// The engine's id of a structure kept in a block entity's data, if any.
pub fn structure_id(nbt: &mod_api::Compound) -> Option<mod_api::MovingStructureId> {
    match nbt.get(&STRUCTURE.into()) {
        Some(mod_api::Tag::Long(v)) if *v > 0 => {
            Some(mod_api::MovingStructureId::from_raw(*v as u64))
        }
        _ => None,
    }
}

/// The structure a block entity is drawn on: the engine adds its id under this key to a carried
/// block entity's data while the mod draws it on a moving structure.
pub fn carried_by(nbt: &mod_api::Compound) -> Option<u64> {
    match nbt.get(&"HorizonCarriedBy".into()) {
        Some(mod_api::Tag::Long(v)) => Some(*v as u64),
        _ => None,
    }
}

/// The block entity key the port keeps its structure's id in.
pub const STRUCTURE: &str = "HorizonStructure";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slime_sticks_to_stone_but_not_to_honey() {
        assert!(stick("minecraft:slime_block", "minecraft:stone"));
        assert!(!stick("minecraft:stone", "minecraft:dirt"));
        assert!(!stick("minecraft:slime_block", "minecraft:honey_block"));
    }
}
