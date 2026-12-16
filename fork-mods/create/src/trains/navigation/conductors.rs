//! Conductors: `CarriageContraption.blockConductors` / `conductorSeats` (found at assembly from
//! the carried blocks: a seat or a lit blaze burner with train controls beside it along the
//! assembly axis, facing it: `inControl`), `CarriageContraptionEntity.checkConductors` (a
//! conductor seat with a mob in it, no player), `Carriage.updateConductors` and
//! `Train.hasForwardConductor` / `hasBackwardConductor`.
//!
//! T3 writes `FrontBlazeConductor`, `BackBlazeConductor` and `ConductorSeats` empty, so the port
//! works them out from the structure's blocks the first time it looks (they never change: a
//! carriage's blocks are fixed) and writes them into the structure's data, where clients find the
//! blaze burners a click goes to. A carriage's present conductors are kept in its `extra` under
//! Create's `FrontConductor` / `BackConductor`, and stay as they were while its seats' entities
//! aren't there (unloaded), as Create's do.

use std::collections::BTreeMap;
use std::sync::Mutex;

use mod_api::{Compound, EntityRef, Host, MovingStructureId, ServerHost, Tag};

use crate::kinetics::geometry::{Dir, add};
use crate::trains::station::train::{Carriage, Train};

/// A carriage's conductor places (in its structure's local positions).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Places {
    /// `blockConductors`: (front, back).
    pub blaze: (bool, bool),
    /// The blaze burners that are conductors, with the sides they drive.
    pub blazes: Vec<([i32; 3], (bool, bool))>,
    /// `conductorSeats`: seat → (front, back).
    pub seats: Vec<([i32; 3], (bool, bool))>,
}

static PLACES: Mutex<BTreeMap<u64, Places>> = Mutex::new(BTreeMap::new());

/// Forgets the cached places when the world closes: another world opened next numbers its
/// structures from its own counter, so a number can come back (`lib.rs` `server_stopping`).
pub fn forget() {
    PLACES.lock().unwrap().clear();
}

/// The structure data key the blaze burner conductors go in (local positions, for clients).
pub const BLAZES_KEY: &str = "HorizonBlazeConductors";

fn prop(host: &dyn Host, state: mod_api::BlockState, key: &str) -> Option<String> {
    crate::redstone::state::prop(host, state, key)
}

/// `CarriageContraption.assemble`'s conductor part, from the carried blocks.
fn find(host: &dyn ServerHost, sid: MovingStructureId) -> Option<Places> {
    let info = host.structure_info(sid)?;
    let blocks = host.structure_blocks(sid)?;
    let assembly = match info.data.get(&"AssemblyDirection".into()) {
        Some(Tag::String(s)) => Dir::parse(&s.to_string_lossy().to_lowercase()),
        _ => None,
    }?;
    let mut ids: BTreeMap<[i32; 3], (String, mod_api::BlockState)> = BTreeMap::new();
    for b in &blocks {
        let name = host.block_state_string(b.state).unwrap_or_default();
        ids.insert(b.pos, (name.split('[').next().unwrap_or("").to_owned(), b.state));
    }
    // `inControl(pos, direction)`: controls at pos + direction facing back at pos.
    let in_control = |pos: [i32; 3], d: Dir| -> bool {
        let Some((id, state)) = ids.get(&add(pos, d.normal())) else { return false };
        id == "create:controls" && prop(host, *state, "facing").as_deref() == Some(d.opposite().name())
    };
    let sides = |pos: [i32; 3]| -> (bool, bool) {
        let mut s = (false, false);
        for d in [assembly, assembly.opposite()] {
            if in_control(pos, d) {
                // `set(direction != assemblyDirection, true)`: true is the first (front).
                if d != assembly {
                    s.0 = true;
                } else {
                    s.1 = true;
                }
            }
        }
        s
    };
    let mut places = Places::default();
    for (pos, (id, state)) in &ids {
        if id == "create:blaze_burner" {
            // `ConductorBlockInteractionBehavior.BlazeBurner.isValidConductor`.
            if prop(host, *state, "blaze").is_none_or(|h| h == "none") {
                continue;
            }
            let s = sides(*pos);
            places.blaze.0 |= s.0;
            places.blaze.1 |= s.1;
            if s.0 || s.1 {
                places.blazes.push((*pos, s));
            }
        } else if crate::contraptions::seats::seat::is_seat(id) {
            let s = sides(*pos);
            if s.0 || s.1 {
                places.seats.push((*pos, s));
            }
        }
    }
    Some(places)
}

fn pos_tag(p: [i32; 3]) -> Tag {
    Tag::IntArray(vec![p[0], p[1], p[2]].into())
}

/// The conductor places of carriage structure `sid` (worked out once; written to its data).
pub fn places(host: &mut dyn ServerHost, sid: u64) -> Places {
    if let Some(p) = PLACES.lock().unwrap().get(&sid) {
        return p.clone();
    }
    let id = MovingStructureId::from_raw(sid);
    let Some(p) = find(&*host, id) else { return Places::default() };
    if let Some(info) = host.structure_info(id) {
        let mut data = info.data;
        data.insert("FrontBlazeConductor".into(), Tag::Byte(i8::from(p.blaze.0)));
        data.insert("BackBlazeConductor".into(), Tag::Byte(i8::from(p.blaze.1)));
        let seats = p
            .seats
            .iter()
            .map(|(pos, (f, b))| {
                let mut c = Compound::new();
                c.insert("Pos".into(), pos_tag(*pos));
                c.insert("Forward".into(), Tag::Byte(i8::from(*f)));
                c.insert("Backward".into(), Tag::Byte(i8::from(*b)));
                Tag::Compound(c)
            })
            .collect();
        data.insert("ConductorSeats".into(), Tag::List(seats));
        data.insert(BLAZES_KEY.into(), Tag::List(p.blazes.iter().map(|(pos, _)| pos_tag(*pos)).collect()));
        let _ = host.set_structure_data(id, data);
    }
    PLACES.lock().unwrap().insert(sid, p.clone());
    p
}

/// The blaze burner conductors in a structure's data (what clients aim at).
pub fn blazes_of(data: &Compound) -> Vec<[i32; 3]> {
    match data.get(&BLAZES_KEY.into()) {
        Some(Tag::List(l)) => l
            .iter()
            .filter_map(|t| match t {
                Tag::IntArray(v) if v.len() == 3 => Some([v[0], v[1], v[2]]),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn is_seat_entity(host: &dyn Host, e: EntityRef) -> bool {
    e.kind(host).is_some_and(|k| k.id(host) == "minecraft:interaction")
        && e.tags(host).is_some_and(|t| t.iter().any(|t| t == crate::contraptions::seats::seat::TAG))
}

fn is_player(host: &dyn Host, e: EntityRef) -> bool {
    e.kind(host).is_some_and(|k| k.id(host) == "minecraft:player")
}

/// The seats a structure carries with who sits in each: (seat block, sitter).
pub fn sitters(host: &dyn ServerHost, sid: u64) -> Vec<([i32; 3], EntityRef)> {
    host.structure_attached(MovingStructureId::from_raw(sid))
        .into_iter()
        .filter(|a| is_seat_entity(host, a.entity))
        .filter_map(|a| {
            let rider = a.entity.passengers(host)?.first().copied()?;
            Some((a.local.map(|v| v.floor() as i32), rider))
        })
        .collect()
}

/// Whether structure `sid` has any seat entity attached (its entities are there).
fn entities_present(host: &dyn ServerHost, sid: u64) -> bool {
    host.structure_attached(MovingStructureId::from_raw(sid)).iter().any(|a| is_seat_entity(host, a.entity))
}

fn flag(c: &Compound, k: &str) -> bool {
    matches!(c.get(&k.into()), Some(Tag::Byte(b)) if *b != 0)
}

/// `Carriage.updateConductors` for every carriage of `t` (writes `FrontConductor` and
/// `BackConductor` in the carriage's `extra`).
pub fn update(host: &mut dyn ServerHost, t: &mut Train) {
    for c in &mut t.carriages {
        let p = places(host, c.structure);
        let mut sides = p.blaze;
        if !p.seats.is_empty() && !entities_present(&*host, c.structure) {
            // The seats' entities aren't loaded: keep what was there.
            continue;
        }
        for (seat, rider) in sitters(&*host, c.structure) {
            if is_player(&*host, rider) {
                continue;
            }
            if let Some((_, s)) = p.seats.iter().find(|(pos, _)| *pos == seat) {
                sides.0 |= s.0;
                sides.1 |= s.1;
            }
        }
        c.extra.insert("FrontConductor".into(), Tag::Byte(i8::from(sides.0)));
        c.extra.insert("BackConductor".into(), Tag::Byte(i8::from(sides.1)));
    }
}

/// `Carriage.presentConductors`.
pub fn present(c: &Carriage) -> (bool, bool) {
    (flag(&c.extra, "FrontConductor"), flag(&c.extra, "BackConductor"))
}

/// `Train.hasForwardConductor`.
pub fn forward(t: &Train) -> bool {
    t.carriages.iter().any(|c| present(c).0)
}

/// `Train.hasBackwardConductor`.
pub fn backward(t: &Train) -> bool {
    t.carriages.iter().any(|c| present(c).1)
}

/// `Train.countPlayerPassengers`: players sitting on the train's seats.
pub fn player_passengers(host: &dyn ServerHost, t: &Train) -> i32 {
    t.carriages
        .iter()
        .flat_map(|c| sitters(host, c.structure))
        .filter(|(_, e)| is_player(host, *e))
        .count() as i32
}

/// The train and carriage structure an entity sits on, and its seat: for "which train is this
/// seat on" (T8's hand-over, the empty-hand take-back).
pub fn seat_of(host: &dyn ServerHost, entity: i32) -> Option<(u128, u64, [i32; 3])> {
    let structures: Vec<(u128, u64)> = crate::trains::station::train::with(host, |ts| {
        ts.trains.iter().flat_map(|t| t.carriages.iter().map(move |c| (t.id, c.structure))).collect()
    });
    for (train, sid) in structures {
        for (seat, rider) in sitters(host, sid) {
            if rider.id() as i32 == entity {
                return Some((train, sid, seat));
            }
        }
    }
    None
}

/// Whether the seat `seat` of carriage structure `sid` is a conductor seat (cached places only:
/// a train's tick fills them).
pub fn is_conductor_seat(sid: u64, seat: [i32; 3]) -> bool {
    PLACES.lock().unwrap().get(&sid).is_some_and(|p| p.seats.iter().any(|(pos, _)| *pos == seat))
}

/// Whether `local` of structure `sid` is a blaze burner conductor.
pub fn is_blaze_conductor(host: &mut dyn ServerHost, sid: u64, local: [i32; 3]) -> bool {
    places(host, sid).blazes.iter().any(|(pos, _)| *pos == local)
}
