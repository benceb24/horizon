//! Doors on an elevator cabin: `SlidingDoorMovementBehaviour.tickOpen` with
//! `getElevatorDoorControl`. A carried sliding door opens while the cabin stands
//! (`motion < 1/128` and not stalled) or has arrived, when the contact of the floor the cabin
//! goes to lets that side open (its `DoorControl`, `ALL` by default); on the way it closes. The
//! door in the world in front of it (a landing door on the same axis) opens and closes with it.
//!
//! As on trains (`trains::driving::doors`), whether each carried door is open is kept in the
//! cabin's data (`HorizonDoors`, Create's `context.data.Open`), and the carried door itself takes
//! `open` (`toggleDoor`, through `set_structure_block`), so the cabin lets players through and
//! the door draws open.

use mod_api::{BlockUpdateFlags, CarriedBlock, Compound, LevelRef, MovingStructureId, MovingStructureInfo, ServerHost, SoundSource, Tag};

use crate::kinetics::geometry::Dir;

const KEY: &str = "HorizonDoors";

fn is_sliding_door(id: &str) -> bool {
    crate::decoration::doors::DOORS.iter().any(|(d, _)| id == format!("create:{d}"))
}

fn prop<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.split(['[', ',', ']']).find_map(|kv| kv.strip_prefix(key).and_then(|r| r.strip_prefix('=')))
}

/// `DoorControl` of the contact at `pos` (`ALL` when it has none), lower case.
pub fn contact_mode(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> String {
    match host.block_entity(level, pos).and_then(|e| e.data(host)).and_then(|d| d.get(&"DoorControl".into()).cloned()) {
        Some(Tag::String(s)) => s.to_string_lossy().to_lowercase(),
        Some(Tag::Int(i)) => ["all", "north", "east", "south", "west", "none"].get(i as usize).copied().unwrap_or("all").into(),
        _ => "all".into(),
    }
}

/// `DoorControl.matches`.
fn mode_matches(mode: &str, side: Dir) -> bool {
    match mode {
        "none" => false,
        "north" => side == Dir::North,
        "east" => side == Dir::East,
        "south" => side == Dir::South,
        "west" => side == Dir::West,
        _ => true,
    }
}

/// `getDoorFacing`: the door's outward side, from the cabin's centre.
fn door_facing(info: &MovingStructureInfo, local: [i32; 3], facing: Dir) -> Dir {
    let n = facing.normal();
    let axis = (0..3).find(|i| n[*i] != 0).unwrap_or(2);
    let centre = (f64::from(info.bounds[0][axis]) + f64::from(info.bounds[1][axis]) + 1.0) / 2.0;
    let diff = f64::from(local[axis]) + 0.5 - f64::from(n[axis]) * 0.45 - centre;
    let mut out = [0i32; 3];
    out[axis] = if diff < 0.0 { -1 } else { 1 };
    // The cabin never turns.
    Dir::ALL.into_iter().find(|d| d.normal() == out).unwrap_or(Dir::North)
}

fn read_open(data: &Compound) -> Vec<([i32; 3], bool)> {
    match data.get(&KEY.into()) {
        Some(Tag::List(l)) => l
            .iter()
            .filter_map(|t| match t {
                Tag::IntArray(v) if v.len() == 4 => Some(([v[0], v[1], v[2]], v[3] != 0)),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// The lower halves of the cabin's sliding doors and their facings.
fn doors_of(host: &dyn ServerHost, sid: MovingStructureId) -> Vec<([i32; 3], Dir)> {
    let mut out = Vec::new();
    for b in host.structure_blocks(sid).unwrap_or_default() {
        let Some(text) = host.block_state_string(b.state) else { continue };
        if !is_sliding_door(text.split('[').next().unwrap_or("")) || prop(&text, "half") == Some("upper") {
            continue;
        }
        out.push((b.pos, prop(&text, "facing").and_then(Dir::parse).unwrap_or(Dir::North)));
    }
    out
}

/// `toggleDoor`: both halves of the carried door at `local` take `open`.
fn set_carried_door(host: &mut dyn ServerHost, sid: MovingStructureId, local: [i32; 3], open: bool) {
    let Some(blocks) = host.structure_blocks(sid) else { return };
    for pos in [local, [local[0], local[1] + 1, local[2]]] {
        let Some(b) = blocks.iter().find(|b| b.pos == pos) else { continue };
        let Some(text) = host.block_state_string(b.state) else { continue };
        let Some(old) = prop(&text, "open") else { continue };
        if !is_sliding_door(text.split('[').next().unwrap_or("")) {
            continue;
        }
        let new = text.replace(&format!("open={old}"), if open { "open=true" } else { "open=false" });
        if let Some(state) = host.block_state_id(&new) {
            let _ = host.set_structure_block(sid, &CarriedBlock::new(pos, state, b.nbt.clone()));
        }
    }
}

/// `db.setOpen` for the door in the world in front of a carried one, on the same axis.
fn open_world_door(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], side: Dir, open: bool) {
    let Some(state) = level.block_state(&*host, pos) else { return };
    let Some(text) = host.block_state_string(state) else { return };
    let id = text.split('[').next().unwrap_or("").to_owned();
    let Some(facing) = prop(&text, "facing").and_then(Dir::parse) else { return };
    if prop(&text, "open").is_none() || prop(&text, "half").is_none() || facing.axis() != side.axis() {
        return;
    }
    if is_sliding_door(&id) {
        crate::decoration::doors::set_open(host, level, pos, open);
        return;
    }
    if !id.ends_with("_door") || id.contains("iron") {
        return;
    }
    let lower = prop(&text, "half") == Some("lower");
    let other = [pos[0], pos[1] + if lower { 1 } else { -1 }, pos[2]];
    for p in [pos, other] {
        let Some(st) = level.block_state(&*host, p) else { continue };
        let Some(t) = host.block_state_string(st) else { continue };
        if !t.starts_with(&id) {
            continue;
        }
        let want = if open { "open=true" } else { "open=false" };
        if let Some(new) = host.block_state_id(&t.replace("open=true", want).replace("open=false", want)) {
            let _ = level.set_block(host, p, new, BlockUpdateFlags::CLIENTS | BlockUpdateFlags::NEIGHBORS);
        }
    }
}

/// One tick of the cabin's doors. `mode` is the target contact's `DoorControl` when the doors
/// may open (standing or arrived, with a target), else None.
pub fn tick(host: &mut dyn ServerHost, level: LevelRef, sid: MovingStructureId, mode: Option<&str>) {
    let Some(info) = host.structure_info(sid) else { return };
    let mut open = read_open(&info.data);
    if mode.is_none() && info.data.contains_key(&KEY.into()) && open.iter().all(|(_, o)| !o) {
        return;
    }
    let mut changed = !info.data.contains_key(&KEY.into());
    for (pos, facing) in doors_of(&*host, sid) {
        let side = door_facing(&info, pos, facing);
        let should = mode.is_some_and(|m| mode_matches(m, side));
        // `shouldUpdate`.
        let was = open.iter().find(|(p, _)| *p == pos).map(|(_, o)| *o);
        if was == Some(should) {
            continue;
        }
        match open.iter_mut().find(|(p, _)| *p == pos) {
            Some(e) => e.1 = should,
            None => open.push((pos, should)),
        }
        changed = true;
        if was.is_none() && !should {
            continue;
        }
        set_carried_door(host, sid, pos, should);
        let centre = info.to_world(pos.map(|v| f64::from(v) + 0.5));
        let n = side.normal();
        let world = [centre[0].floor() as i32 + n[0], centre[1].floor() as i32 + n[1], centre[2].floor() as i32 + n[2]];
        open_world_door(host, level, world, side, should);
        if should {
            let _ = level.play_sound(host, "minecraft:block.iron_door.open", centre, SoundSource::Blocks, 0.125, 1.0);
        }
    }
    if changed {
        let list = open.iter().map(|(p, o)| Tag::IntArray(vec![p[0], p[1], p[2], i32::from(*o)].into())).collect::<Vec<_>>();
        let mut data = host.structure_info(sid).map_or(info.data, |i| i.data);
        data.insert(KEY.into(), Tag::List(list.into()));
        let _ = host.set_structure_data(sid, data);
    }
}
