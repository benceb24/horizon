//! Controllers removed while their structure runs (`LinearActuatorBlockEntity.remove`,
//! `ClockworkBearingBlockEntity.remove`): a piston, rope pulley or clockwork bearing that is gone
//! puts its blocks back where they are, as `bearing::removed` does for bearings, or they would hang
//! frozen in the air.
//!
//! Each such structure keeps its controller's place in its own data (`Owner`, written on assembly).
//! The level's tick looks at them every few ticks: a structure whose owner's place is loaded but no
//! longer holds a controller that runs it is put back, on the second look in a row (a controller
//! that only now assembled has written its data by then). A broken piston also puts back its head
//! and poles (Create carries them in the contraption, the port leaves them out of it); a pulley's
//! rope and magnet are not put back (`shouldCreateRopes` is false once it is removed).
//! A clockwork's hands go back to 12 o'clock first, as its `disassemble` turns them.

use std::sync::Mutex;

use mod_api::{BlockUpdateFlags, Compound, LevelRef, MovingStructureId, MovingStructureInfo, ServerHost, StructurePose, Tag};

use crate::contraptions::{add, id_at, STRUCTURE};
use crate::kinetics::geometry::Dir;
use crate::kinetics::world::{bool_tag, get_bool, get_i32};

pub const OWNER: &str = "Owner";
const FACING: &str = "PistonFacing";
const STICKY: &str = "PistonSticky";
const LENGTH: &str = "PistonLength";
const INITIAL: &str = "PistonInitial";

const KINDS: [&str; 3] = ["create:piston", "create:pulley", "create:clockwork"];

/// How often the structures are looked at, in ticks.
const EVERY: i64 = 4;

/// The data a piston, pulley or clockwork structure starts with: its controller's place.
pub fn owner_data(pos: [i32; 3]) -> Compound {
    let mut c = Compound::new();
    c.insert(OWNER.into(), Tag::IntArray(pos.to_vec().into()));
    c
}

/// A piston's structure data: its owner, and what puts its head and poles back (its facing, kind,
/// length and the head's offset when it assembled).
pub fn piston_data(pos: [i32; 3], facing: Dir, sticky: bool, length: i32, initial: i32) -> Compound {
    let mut c = owner_data(pos);
    c.insert(FACING.into(), Tag::String(facing.name().into()));
    c.insert(STICKY.into(), bool_tag(sticky));
    c.insert(LENGTH.into(), Tag::Int(length));
    c.insert(INITIAL.into(), Tag::Int(initial));
    c
}

fn owner(info: &MovingStructureInfo) -> Option<[i32; 3]> {
    match info.data.get(&OWNER.into()) {
        Some(Tag::IntArray(v)) if v.len() == 3 => Some([v[0], v[1], v[2]]),
        _ => None,
    }
}

fn controller_ids(kind: &str) -> &'static [&'static str] {
    match kind {
        "create:piston" => &["create:mechanical_piston", "create:sticky_mechanical_piston"],
        "create:pulley" => &["create:rope_pulley"],
        _ => &["create:clockwork_bearing"],
    }
}

/// Whether the controller at `pos` says it runs structure `id`.
fn claimed(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3], kind: &str, id: MovingStructureId) -> bool {
    let block = id_at(host, level, pos);
    if !controller_ids(kind).contains(&block.as_str()) {
        return false;
    }
    let Some(nbt) = host.block_entity(level, pos).and_then(|e| e.data(host)) else {
        // A block entity being ticked has its data checked out: count it as claiming.
        return true;
    };
    let raw = id.raw() as i64;
    [STRUCTURE, crate::contraptions::clockwork::MINUTE_STRUCTURE]
        .iter()
        .any(|k| matches!(nbt.get(&(*k).into()), Some(Tag::Long(v)) if *v == raw))
}

/// Structures seen once without their controller (level, id).
static SEEN: Mutex<Vec<(String, u64)>> = Mutex::new(Vec::new());

/// Forgets the structures seen without a controller when the world closes (`cart::forget`).
pub fn forget() {
    SEEN.lock().unwrap().clear();
}

pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef) {
    if level.game_time(&*host).unwrap_or(0) % EVERY != 0 {
        return;
    }
    let dim = level.dimension_id().to_owned();
    let mut lost = Vec::new();
    for id in host.level_structures(level) {
        let Some(info) = host.structure_info(id) else {
            continue;
        };
        if !KINDS.contains(&info.kind.as_str()) {
            continue;
        }
        let Some(pos) = owner(&info) else {
            continue;
        };
        if !level.is_loaded(&*host, pos) || claimed(&*host, level, pos, &info.kind, id) {
            continue;
        }
        lost.push((id, info));
    }
    let before: Vec<u64> = {
        let mut seen = SEEN.lock().unwrap();
        let mine = seen.iter().filter(|(d, _)| *d == dim).map(|(_, i)| *i).collect();
        seen.retain(|(d, _)| *d != dim);
        mine
    };
    for (id, info) in lost {
        if before.contains(&id.raw()) {
            put_back(host, level, id, &info);
        } else {
            SEEN.lock().unwrap().push((dim.clone(), id.raw()));
        }
    }
}

/// The offset a linear structure moved from where it assembled, to the nearest block.
fn grid_pose(info: &MovingStructureInfo) -> StructurePose {
    let start = info.origin.map(|v| v as f64 + 0.5);
    let position = [0, 1, 2].map(|i| start[i] + (info.pose.position[i] - start[i]).round());
    StructurePose { position, rotation: [0.0, 0.0, 0.0, 1.0] }
}

fn put_back(host: &mut dyn ServerHost, level: LevelRef, id: MovingStructureId, info: &MovingStructureInfo) {
    let pose = match info.kind.as_str() {
        // `disassemble`: both hands back to 12 o'clock, where they started.
        "create:clockwork" => StructurePose { position: info.pose.position, rotation: [0.0, 0.0, 0.0, 1.0] },
        _ => grid_pose(info),
    };
    let moved = [0, 1, 2].map(|i| (pose.position[i] - (info.origin[i] as f64 + 0.5)).round() as i32);
    let _ = host.set_structure_pose(id, pose);
    if let Ok(report) = host.disassemble_structure(id) {
        crate::fx::machines::contraption_disassembled(host, level, &report);
    }
    if info.kind == "create:piston" {
        piston_parts(host, level, info, moved);
    }
}

/// The broken piston's head and poles, where they are in its contraption (`PistonContraption`
/// carries them): the poles behind the head along its facing, and those sticking out behind the
/// piston when it is not fully out.
fn piston_parts(host: &mut dyn ServerHost, level: LevelRef, info: &MovingStructureInfo, moved: [i32; 3]) {
    let (Some(pos), Some(facing)) = (
        owner(info),
        match info.data.get(&FACING.into()) {
            Some(Tag::String(s)) => Dir::parse(&s.to_string_lossy()),
            _ => None,
        },
    ) else {
        return;
    };
    let n = facing.normal();
    let along = moved[0] * n[0] + moved[1] * n[1] + moved[2] * n[2];
    let at = get_i32(&info.data, INITIAL) + along;
    let len = get_i32(&info.data, LENGTH);
    let sticky = get_bool(&info.data, STICKY);
    let pole = host.block_state_id(&format!("create:piston_extension_pole[facing={}]", facing.name()));
    let head = host.block_state_id(&format!(
        "create:mechanical_piston_head[facing={},type={}]",
        facing.name(),
        if sticky { "sticky" } else { "normal" }
    ));
    let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
    let free = |host: &dyn ServerHost, p: [i32; 3]| {
        let id = id_at(host, level, p);
        id.is_empty() || id.ends_with(":air") || crate::fluids::pipes::replaceable(host, level, p, &id)
    };
    if let Some(pole) = pole {
        for k in 1..at {
            let p = add(pos, facing, k);
            if free(&*host, p) {
                let _ = level.set_block(host, p, pole, flags);
            }
        }
        for k in 1..=(len - at).max(0) {
            let p = add(pos, facing, -k);
            if free(&*host, p) {
                let _ = level.set_block(host, p, pole, flags);
            }
        }
    }
    if at > 0
        && let Some(head) = head
    {
        let p = add(pos, facing, at);
        if free(&*host, p) {
            let _ = level.set_block(host, p, head, flags);
        }
    }
}
