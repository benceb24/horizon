//! Sideways saws (`SawBlockEntity` as a `BlockBreakingKineticBlockEntity`): a saw facing
//! sideways cuts the block in front of it when it can be sawn (logs, leaves, roots, stalks,
//! cactus, bamboo, cane, kelp, chorus): `|rpm| / 100` against the block's hardness, in ten steps
//! (`destroyProgress`), then breaks it and fells the tree above it (`TreeCutter.findTree`: the
//! logs it holds up, then their leaves), dropping what they drop. Dynamic Trees and tree
//! attachments (`create:tree_attachments`) and the crack overlay while it cuts aren't ported.

use std::collections::{HashSet, VecDeque};

use mod_api::{Compound, Host, HostBlockStates, LevelRef, ServerHost, Tag};

use crate::kinetics::geometry::Dir;
use crate::kinetics::world::get_i32;

pub const PROGRESS: &str = "Progress";
pub const NEXT: &str = "NextTick";
pub const BREAKING: &str = "Breaking";

fn id_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> String {
    level.block(host, pos).map(|b| b.id(host)).unwrap_or_default()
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

/// `TreeCutter.isLog`.
fn is_log(host: &dyn Host, id: &str) -> bool {
    id == "minecraft:mushroom_stem" || in_block_tag(host, id, "minecraft:logs")
}

/// `TreeCutter.isRoot` (`create:roots`: the mangrove's).
fn is_root(id: &str) -> bool {
    matches!(id, "minecraft:mangrove_roots" | "minecraft:muddy_mangrove_roots")
}

/// `TreeCutter.isLeaf`: an int `distance` property that isn't scaffolding's.
fn leaf_distance(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<i32> {
    if id_at(host, level, pos) == "minecraft:scaffolding" {
        return None;
    }
    level
        .block_property(host, pos, "distance")
        .and_then(|d| d.parse().ok())
}

fn non_decaying_leaf_distance(id: &str) -> i32 {
    match id {
        "minecraft:red_mushroom_block" => 2,
        "minecraft:brown_mushroom_block"
        | "minecraft:nether_wart_block"
        | "minecraft:warped_wart_block"
        | "minecraft:weeping_vines"
        | "minecraft:weeping_vines_plant" => 3,
        _ => -1,
    }
}

fn vertical_plant(id: &str) -> bool {
    matches!(
        id,
        "minecraft:bamboo" | "minecraft:cactus" | "minecraft:sugar_cane" | "minecraft:kelp_plant" | "minecraft:kelp"
    )
}

fn chorus(id: &str) -> bool {
    matches!(id, "minecraft:chorus_plant" | "minecraft:chorus_flower")
}

/// `SawBlockEntity.isSawable`.
pub fn sawable(host: &dyn Host, level: LevelRef, pos: [i32; 3], id: &str) -> bool {
    if in_block_tag(host, id, "minecraft:saplings") {
        return false;
    }
    is_log(host, id)
        || in_block_tag(host, id, "minecraft:leaves")
        || is_root(id)
        || vertical_plant(id)
        || id == "minecraft:chorus_plant"
        || in_block_tag(host, id, "create:solid_crops")
        || leaf_distance(host, level, pos).is_some() && in_block_tag(host, id, "minecraft:leaves")
}

/// `BlockBreakingKineticBlockEntity.tick` for a saw facing `facing`; true when its data changed.
pub fn tick(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    facing: Dir,
    speed: f32,
    nbt: &mut Compound,
) -> bool {
    let mut next = get_i32(nbt, NEXT);
    // `SawBlockEntity.tick`: a saw that broke something tries again the next tick.
    if next < 0 {
        next = 1;
    }
    if speed == 0.0 {
        nbt.insert(NEXT.into(), Tag::Int(next));
        return true;
    }
    let n = facing.normal();
    let at = [pos[0] + n[0], pos[1] + n[1], pos[2] + n[2]];
    nbt.insert(BREAKING.into(), Tag::IntArray(at.to_vec().into()));
    let left = next;
    next -= 1;
    nbt.insert(NEXT.into(), Tag::Int(next));
    if left > 0 {
        return true;
    }
    let id = id_at(&*host, level, at);
    let Some(state) = level.block_state(&*host, at) else {
        return true;
    };
    let hardness = host.block_states().destroy_speed(state).unwrap_or(-1.0);
    let liquid = matches!(id.as_str(), "minecraft:water" | "minecraft:lava");
    let breakable = !(liquid || id == "minecraft:air" || id.is_empty() || hardness == -1.0)
        && sawable(&*host, level, at, &id);
    let mut progress = get_i32(nbt, PROGRESS);
    if !breakable {
        if progress != 0 {
            let _ = level.set_break_progress(host, breaker_id(pos), at, -1);
        }
        progress = 0;
        nbt.insert(PROGRESS.into(), Tag::Int(progress));
        return true;
    }
    let break_speed = speed.abs() / 100.0;
    let step = if hardness == 0.0 {
        10
    } else {
        ((break_speed / hardness) as i32).clamp(1, (10 - progress).max(1))
    };
    progress += step;
    if progress >= 10 {
        let _ = level.set_break_progress(host, breaker_id(pos), at, -1);
        let tree = find_tree(&*host, level, at, &id);
        let _ = level.destroy_block(host, at, true, None, false);
        for p in tree {
            let _ = level.destroy_block(host, p, true, None, false);
        }
        nbt.insert(PROGRESS.into(), Tag::Int(0));
        nbt.insert(NEXT.into(), Tag::Int(-1));
        return true;
    }
    nbt.insert(PROGRESS.into(), Tag::Int(progress));
    // `destroyBlockProgress(breakerId, breakingPos, destroyProgress)`: the crack clients draw.
    let _ = level.set_break_progress(host, breaker_id(pos), at, progress);
    let wait = if break_speed == 0.0 { 0 } else { (hardness / break_speed) as i32 };
    nbt.insert(NEXT.into(), Tag::Int(wait));
    true
}

/// `TreeCutter.validateCut`: the layer above the cut is held up by no other log.
fn validate_cut(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    let mut visited = HashSet::new();
    let mut frontier = VecDeque::from([pos, [pos[0], pos[1] + 1, pos[2]]]);
    while let Some(cur) = frontier.pop_front() {
        let below = [cur[0], cur[1] - 1, cur[2]];
        visited.insert(cur);
        let lower = cur[1] == pos[1];
        let here = id_at(host, level, cur);
        if !is_log(host, &here) && !is_root(&here) {
            continue;
        }
        let under = id_at(host, level, below);
        if !lower && below != pos && (is_log(host, &under) || is_root(&under)) {
            return false;
        }
        for d in Dir::ALL {
            if d == Dir::Down || (d == Dir::Up && !lower) {
                continue;
            }
            let n = d.normal();
            let o = [cur[0] + n[0], cur[1] + n[1], cur[2] + n[2]];
            if !visited.contains(&o) {
                frontier.push_back(o);
            }
        }
    }
    true
}

fn neighbours(p: [i32; 3], min_y: i32, max_y: i32) -> impl Iterator<Item = [i32; 3]> {
    // `BlockPos.betweenClosedStream`: x fastest, then y, then z.
    (-1..=1).flat_map(move |z| {
        (min_y..=max_y).flat_map(move |y| (-1..=1).map(move |x| [p[0] + x, p[1] + y, p[2] + z]))
    })
}

/// `TreeCutter.findTree`: the blocks to fell after the cut at `pos` (attachments, logs, leaves
/// in `destroyBlocks`' order).
pub fn find_tree(host: &dyn Host, level: LevelRef, pos: [i32; 3], broken: &str) -> Vec<[i32; 3]> {
    let above = [pos[0], pos[1] + 1, pos[2]];
    if vertical_plant(broken) {
        let mut logs = Vec::new();
        let mut y = 1;
        while vertical_plant(&id_at(host, level, [pos[0], pos[1] + y, pos[2]])) && y < 400 {
            logs.push([pos[0], pos[1] + y, pos[2]]);
            y += 1;
        }
        logs.reverse();
        return logs;
    }
    if chorus(broken) {
        if !chorus(&id_at(host, level, above)) {
            return Vec::new();
        }
        let mut logs = Vec::new();
        let mut visited = HashSet::new();
        let mut frontier = VecDeque::from([above]);
        while let Some(cur) = frontier.pop_front() {
            visited.insert(cur);
            logs.push(cur);
            for d in Dir::ALL {
                let n = d.normal();
                let o = [cur[0] + n[0], cur[1] + n[1], cur[2] + n[2]];
                if !visited.contains(&o) && chorus(&id_at(host, level, o)) {
                    frontier.push_back(o);
                }
            }
        }
        logs.reverse();
        return logs;
    }
    if !validate_cut(host, level, pos) {
        return Vec::new();
    }
    let mut visited: HashSet<[i32; 3]> = HashSet::from([pos]);
    let mut frontier: VecDeque<[i32; 3]> = neighbours(pos, 0, 1).collect();
    let mut logs = Vec::new();
    let mut roots = false;
    while let Some(cur) = frontier.pop_front() {
        if !visited.insert(cur) {
            continue;
        }
        let id = id_at(host, level, cur);
        if is_root(&id) {
            roots = true;
        } else if !is_log(host, &id) {
            continue;
        }
        logs.push(cur);
        frontier.extend(neighbours(cur, 0, 1).filter(|p| !visited.contains(p)));
    }
    visited = logs.iter().copied().collect();
    frontier = logs.iter().copied().collect();
    if roots {
        let old: HashSet<_> = logs.iter().copied().collect();
        while let Some(cur) = frontier.pop_front() {
            if !is_root(&id_at(host, level, cur)) {
                continue;
            }
            if !old.contains(&cur) {
                logs.push(cur);
            }
            for p in neighbours(cur, -1, 0) {
                if visited.insert(p) {
                    frontier.push_back(p);
                }
            }
        }
        visited = logs.iter().copied().collect();
        frontier = logs.iter().copied().collect();
    }
    let mut leaves = Vec::new();
    while let Some(prev) = frontier.pop_front() {
        let prev_distance = leaf_distance(host, level, prev).unwrap_or(0);
        for cur in neighbours(prev, -1, 1).filter(|p| !visited.contains(p)).collect::<Vec<_>>() {
            let id = id_at(host, level, cur);
            let horizontal = (cur[0] - pos[0]).abs().max((cur[2] - pos[2]).abs());
            if horizontal <= non_decaying_leaf_distance(&id) && visited.insert(cur) {
                leaves.push(cur);
                frontier.push_back(cur);
                continue;
            }
            if let Some(d) = leaf_distance(host, level, cur)
                && d > prev_distance
                && visited.insert(cur)
            {
                leaves.push(cur);
                frontier.push_back(cur);
            }
        }
    }
    logs.extend(leaves);
    logs
}


/// `BlockBreakingKineticBlockEntity.breakerId`: a negative id of the machine's own, here from
/// its position so it stays the same across saves.
pub fn breaker_id(pos: [i32; 3]) -> i32 {
    let h = (pos[0] as i64).wrapping_mul(73_856_093)
        ^ (pos[1] as i64).wrapping_mul(19_349_663)
        ^ (pos[2] as i64).wrapping_mul(83_492_791);
    -1 - (h & 0x3fff_ffff) as i32
}
