//! Doors at stations: `SlidingDoorMovementBehaviour.tickOpen` for carriages
//! (`getTrainStationDoorControl`). While a train stands at a station, each carried sliding door
//! whose side the station's `DoorControl` names (default `ALL`) opens, and so does the door in
//! the world in front of it (a platform door: Create's sliding doors are `DoorBlock`s, so vanilla
//! doors too); when the train leaves they close.
//!
//! Whether each carried door is open is kept in the carriage's data (`HorizonDoors`: local
//! position → open, Create's `context.data.Open`). The carried door's own state changes too
//! (`toggleDoor` → `Contraption.setBlock`, here `set_structure_block`): both halves take `open`,
//! so the carriage lets players through. An open door's block model is empty (`open=true`), and
//! the door's renderer draws it sliding, as on Create's contraptions (`visible` stays true).

use mod_api::{
    BlockUpdateFlags, CarriedBlock, Compound, LevelRef, MovingStructureId, MovingStructureInfo, ServerHost, SoundSource, Tag,
};

use crate::kinetics::geometry::Dir;
use crate::trains::motion;

const KEY: &str = "HorizonDoors";

fn is_sliding_door(id: &str) -> bool {
    crate::decoration::doors::DOORS.iter().any(|(d, _)| id == format!("create:{d}"))
}

fn prop<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.split(['[', ',', ']']).find_map(|kv| kv.strip_prefix(key).and_then(|r| r.strip_prefix('=')))
}

/// `getDoorFacing`: the door's outward side in the world now.
fn door_facing(info: &MovingStructureInfo, local: [i32; 3], facing: Dir) -> Dir {
    let n = facing.normal();
    let axis = (0..3).find(|i| n[*i] != 0).unwrap_or(2);
    let centre = |i: usize| (f64::from(info.bounds[0][i]) + f64::from(info.bounds[1][i]) + 1.0) / 2.0;
    let diff = f64::from(local[axis]) + 0.5 - f64::from(n[axis]) * 0.45 - centre(axis);
    let mut out = [0.0; 3];
    out[axis] = if diff < 0.0 { -1.0 } else { 1.0 };
    let v = mod_api::quaternion_rotate(info.pose.rotation, out);
    nearest(v)
}

fn nearest(v: [f64; 3]) -> Dir {
    let mut best = (Dir::North, f64::MIN);
    for d in Dir::ALL {
        let n = d.normal();
        let dot = v[0] * f64::from(n[0]) + v[1] * f64::from(n[1]) + v[2] * f64::from(n[2]);
        if dot > best.1 {
            best = (d, dot);
        }
    }
    best.0
}

/// `DoorControl.matches` for the station's mode (`DoorControl` in its data, `ALL` by default).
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

fn station_mode(host: &dyn ServerHost, station: u128) -> String {
    let block = crate::trains::graph::with(host, |rw| rw.find_point(station).and_then(|(_, p)| p.block.clone()));
    let Some((dim, pos)) = block else { return "all".into() };
    let Some(level) = host.level(&dim) else { return "all".into() };
    match host.block_entity(level, pos).and_then(|e| e.data(host)).and_then(|d| d.get(&"DoorControl".into()).cloned()) {
        Some(Tag::String(s)) => s.to_string_lossy().to_lowercase(),
        Some(Tag::Int(i)) => ["all", "north", "east", "south", "west", "none"].get(i as usize).copied().unwrap_or("all").into(),
        _ => "all".into(),
    }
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

/// Whether the carried door at `local` of carriage `structure` is open (for checks and drawing).
pub fn carried_open(data: &Compound, local: [i32; 3]) -> bool {
    read_open(data).iter().any(|(p, o)| *p == local && *o)
}

/// After the trains of `level` moved: each carriage's doors.
pub fn tick(host: &mut dyn ServerHost, level: LevelRef, moved: &[(u128, f64)]) {
    for (id, distance) in moved {
        let Some(view) = motion::view(&*host, *id) else { continue };
        // `canOpen`: standing (`motion < 1/128`); `getTrainStationDoorControl`: at a station.
        let mode = match view.station {
            Some(s) if distance.abs() < 0.0078125 => Some(station_mode(&*host, s)),
            _ => None,
        };
        for s in &view.structures {
            carriage_doors(host, level, MovingStructureId::from_raw(*s), mode.as_deref());
        }
    }
}

/// The carried sliding doors (lower halves) of each carriage: they never change while it moves.
static DOORS: std::sync::Mutex<std::collections::BTreeMap<u64, Vec<([i32; 3], Dir)>>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

/// Forgets the carriages' doors when the world closes (kept by structure number, which another
/// world reuses).
pub fn forget() {
    DOORS.lock().unwrap().clear();
}

fn doors_of(host: &dyn ServerHost, sid: MovingStructureId) -> Vec<([i32; 3], Dir)> {
    if let Some(d) = DOORS.lock().unwrap().get(&sid.raw()) {
        return d.clone();
    }
    let mut out = Vec::new();
    for b in host.structure_blocks(sid).unwrap_or_default() {
        let Some(text) = host.block_state_string(b.state) else { continue };
        let id = text.split('[').next().unwrap_or("");
        if !is_sliding_door(id) || prop(&text, "half") == Some("upper") {
            continue;
        }
        out.push((b.pos, prop(&text, "facing").and_then(Dir::parse).unwrap_or(Dir::North)));
    }
    let mut cache = DOORS.lock().unwrap();
    if cache.len() > 512 {
        cache.clear();
    }
    cache.insert(sid.raw(), out.clone());
    out
}

/// `text` with `key=…` set to `value`, when it has that property.
fn with_prop(text: &str, key: &str, value: &str) -> String {
    let Some(old) = prop(text, key) else { return text.to_owned() };
    text.replace(&format!("{key}={old}"), &format!("{key}={value}"))
}

/// `toggleDoor`: both halves of the carried door whose lower half is at `local` take `open`.
/// True when the lower half changed.
fn set_carried_door(host: &mut dyn ServerHost, sid: MovingStructureId, local: [i32; 3], open: bool) -> bool {
    let Some(blocks) = host.structure_blocks(sid) else { return false };
    let mut changed = false;
    for pos in [local, [local[0], local[1] + 1, local[2]]] {
        let Some(b) = blocks.iter().find(|b| b.pos == pos) else { continue };
        let Some(text) = host.block_state_string(b.state) else { continue };
        if !is_sliding_door(text.split('[').next().unwrap_or("")) || prop(&text, "open").is_none() {
            continue;
        }
        let new = with_prop(&text, "open", if open { "true" } else { "false" });
        if new == text {
            continue;
        }
        let Some(state) = host.block_state_id(&new) else { continue };
        let ok = host.set_structure_block(sid, &CarriedBlock::new(pos, state, b.nbt.clone())).is_ok();
        changed |= ok && pos == local;
    }
    changed
}

fn carriage_doors(host: &mut dyn ServerHost, level: LevelRef, sid: MovingStructureId, mode: Option<&str>) {
    let Some(info) = host.structure_info(sid) else { return };
    let mut open = read_open(&info.data);
    if mode.is_none() && open.iter().all(|(_, o)| !o) {
        // Nothing open, nothing to open: no block scan while moving.
        if info.data.contains_key(&KEY.into()) {
            return;
        }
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
        // `toggleDoor`: the carried door itself.
        set_carried_door(host, sid, pos, should);
        // The door in the world in front of it.
        let centre = info.to_world(pos.map(|v| f64::from(v) + 0.5));
        let n = side.normal();
        let world = [centre[0].floor() as i32 + n[0], centre[1].floor() as i32 + n[1], centre[2].floor() as i32 + n[2]];
        open_world_door(host, level, world, side, should);
        if should {
            let _ = level.play_sound(host, "minecraft:block.iron_door.open", centre, SoundSource::Blocks, 0.125, 1.0);
            crate::fx::probe::server_sound("minecraft:block.iron_door.open");
        }
    }
    if changed {
        let list = open.iter().map(|(p, o)| Tag::IntArray(vec![p[0], p[1], p[2], i32::from(*o)])).collect();
        let mut data = info.data;
        data.insert(KEY.into(), Tag::List(list));
        let _ = host.set_structure_data(sid, data);
    }
}

/// `db.setOpen(null, world, state, pos, open)` for a door in the world whose facing is on the
/// door's axis.
fn open_world_door(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], side: Dir, open: bool) {
    let Some(state) = level.block_state(&*host, pos) else { return };
    let Some(text) = host.block_state_string(state) else { return };
    let id = text.split('[').next().unwrap_or("").to_owned();
    let Some(facing) = prop(&text, "facing").and_then(Dir::parse) else { return };
    if prop(&text, "open").is_none() || prop(&text, "half").is_none() {
        return;
    }
    let same_axis = facing.normal().iter().zip(side.normal()).all(|(a, b)| (*a != 0) == (b != 0));
    if !same_axis {
        return;
    }
    if is_sliding_door(&id) {
        crate::decoration::doors::set_open(host, level, pos, open);
        return;
    }
    if !id.ends_with("_door") || id.contains("iron") {
        return;
    }
    // A vanilla door: both halves.
    let lower = prop(&text, "half") == Some("lower");
    let other = [pos[0], pos[1] + if lower { 1 } else { -1 }, pos[2]];
    for p in [pos, other] {
        let Some(st) = level.block_state(&*host, p) else { continue };
        let Some(t) = host.block_state_string(st) else { continue };
        if !t.starts_with(&id) {
            continue;
        }
        let want = if open { "open=true" } else { "open=false" };
        let swapped = t.replace("open=true", want).replace("open=false", want);
        if let Some(new) = host.block_state_id(&swapped) {
            let _ = level.set_block(host, p, new, BlockUpdateFlags::CLIENTS | BlockUpdateFlags::NEIGHBORS);
        }
    }
    let at = pos.map(|v| f64::from(v) + 0.5);
    let sound = if open { "minecraft:block.wooden_door.open" } else { "minecraft:block.wooden_door.close" };
    let _ = level.play_sound(host, sound, at, SoundSource::Blocks, 1.0, 1.0);
}
