//! Where a carriage's structure goes each tick (the pose part of `CarriageContraptionEntity` and
//! `Carriage.DimensionalCarriageEntity.alignEntity`), and how a carried bogey is drawn
//! (`CarriageContraptionVisual`, `BogeyVisual`: its turn under the carriage and its wheels).
//!
//! A carriage's structure has its first bogey's block as anchor and that block's bottom centre as
//! pivot (T3). Create puts the carriage entity at the leading bogey's anchor
//! (`positionAnchor = leadingBogey.getAnchorPosition()`) and turns it by the yaw and pitch from
//! its leading to its trailing rotation anchor; here the same turn is a quaternion that takes the
//! carriage's own trailing direction (its assembly direction) to that line, yaw first, then
//! pitch, with no roll.

use std::collections::BTreeMap;
use std::sync::Mutex;

use mod_api::{ClientHost, Compound, StructurePose, Tag};

use crate::kinetics::geometry::Dir;
use crate::trains::track::mth::{self, V3};

/// A quaternion `[x, y, z, w]` (the engine's convention).
pub type Quat = [f64; 4];

pub fn mul(a: Quat, b: Quat) -> Quat {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}

pub fn conjugate(q: Quat) -> Quat {
    [-q[0], -q[1], -q[2], q[3]]
}

/// Turns `v` by `q`.
pub fn rotate(q: Quat, v: V3) -> V3 {
    let p = mul(mul(q, [v[0], v[1], v[2], 0.0]), conjugate(q));
    [p[0], p[1], p[2]]
}

/// A turn of `radians` about the unit `axis` (counterclockwise looking from its positive end).
pub fn axis_angle(axis: V3, radians: f64) -> Quat {
    let (s, c) = (radians / 2.0).sin_cos();
    [axis[0] * s, axis[1] * s, axis[2] * s, c]
}

/// The yaw (about y, from `from`'s horizontal part to `to`'s) and the pitch (`to` above the
/// horizontal) in radians.
pub fn yaw_pitch(from: V3, to: V3) -> (f64, f64) {
    let heading = |v: V3| v[0].atan2(v[2]);
    let mut yaw = heading(to) - heading(from);
    while yaw > std::f64::consts::PI {
        yaw -= std::f64::consts::TAU;
    }
    while yaw < -std::f64::consts::PI {
        yaw += std::f64::consts::TAU;
    }
    let pitch = to[1].atan2((to[0] * to[0] + to[2] * to[2]).sqrt());
    (yaw, pitch)
}

/// The turn that takes the horizontal `back` (the carriage's trailing direction in its own
/// frame) to `d` (from its leading to its trailing anchor in the world): yaw, then pitch.
pub fn orientation(back: V3, d: V3) -> Quat {
    let (yaw, pitch) = yaw_pitch(back, d);
    let q_yaw = axis_angle([0.0, 1.0, 0.0], yaw);
    let heading = rotate(q_yaw, back);
    let axis = mth::normalize(mth::cross(heading, [0.0, 1.0, 0.0]));
    if !axis.iter().all(|v| v.is_finite()) || pitch == 0.0 {
        return q_yaw;
    }
    let q = mul(axis_angle(axis, pitch), q_yaw);
    let len = q.iter().map(|v| v * v).sum::<f64>().sqrt();
    q.map(|v| v / len)
}

/// The assembly direction in a carriage's data (`AssemblyDirection`), as a unit vector.
pub fn assembly_direction(data: &Compound) -> V3 {
    let name = match data.get(&"AssemblyDirection".into()) {
        Some(Tag::String(s)) => s.to_string_lossy().to_lowercase(),
        _ => "south".to_owned(),
    };
    Dir::parse(&name).map_or([0.0, 0.0, 1.0], |d| d.normal().map(f64::from))
}

/// The pose of a carriage whose leading anchor is `lead` and trailing anchor `trail`.
pub fn carriage_pose(back: V3, lead: V3, trail: V3) -> Option<StructurePose> {
    let d = mth::sub(trail, lead);
    if mth::length_sqr(d) < 1e-9 {
        return None;
    }
    let rotation = orientation(back, mth::normalize(d));
    Some(StructurePose { position: lead, rotation })
}

// Drawing a carried bogey (client).

/// Bogey turns per structure, from its data (`HorizonBogeyTurn`: yaw and pitch per bogey).
pub const BOGEY_TURN: &str = "HorizonBogeyTurn";

pub fn write_turns(data: &mut Compound, turns: &[[f32; 2]]) {
    let list = turns.iter().flat_map(|t| [t[0], t[1]]).map(|v| Tag::Float(v.to_bits())).collect();
    data.insert(BOGEY_TURN.into(), Tag::List(list));
}

pub fn read_turns(data: &Compound) -> Vec<[f32; 2]> {
    match data.get(&BOGEY_TURN.into()) {
        Some(Tag::List(l)) => {
            let v: Vec<f32> = l
                .iter()
                .map(|t| match t {
                    Tag::Float(b) => f32::from_bits(*b),
                    _ => 0.0,
                })
                .collect();
            v.chunks(2).filter(|c| c.len() == 2).map(|c| [c[0], c[1]]).collect()
        }
        _ => Vec::new(),
    }
}

/// How far each carriage structure has rolled on this client: the distance its pivot moved
/// along its own forward direction, this client tick and the last.
#[derive(Clone, Copy, Default)]
struct Roll {
    last: Option<V3>,
    distance: f64,
    previous: f64,
}

static ROLLS: Mutex<BTreeMap<u64, Roll>> = Mutex::new(BTreeMap::new());

/// Each client tick: how far every carriage rolled (`CarriageBogey.updateAngles`' distance).
pub fn client_tick(host: &dyn ClientHost) {
    let mut rolls = ROLLS.lock().unwrap();
    let mut seen = Vec::new();
    for info in host.client_structures() {
        if info.kind != crate::trains::station::train::CARRIAGE_KIND {
            continue;
        }
        let id = info.id.raw();
        seen.push(id);
        let back = assembly_direction(&info.data);
        let forward = rotate(info.pose.rotation, mth::scale(back, -1.0));
        let roll = rolls.entry(id).or_default();
        roll.previous = roll.distance;
        if let Some(last) = roll.last {
            let moved = mth::sub(info.pose.position, last);
            // A jump (a reload, a teleport) doesn't spin the wheels.
            if mth::length_sqr(moved) < 25.0 {
                roll.distance += mth::dot(moved, forward);
            }
        }
        roll.last = Some(info.pose.position);
    }
    rolls.retain(|id, _| seen.contains(id));
}

/// The distance carriage `structure` has rolled, at `partial` between the last two ticks.
pub fn rolled(structure: u64, partial: f32) -> f64 {
    let rolls = ROLLS.lock().unwrap();
    rolls.get(&structure).map_or(0.0, |r| r.previous + (r.distance - r.previous) * f64::from(partial))
}

/// How a carried bogey at local `pos` of carriage `structure` is drawn: its yaw and pitch under
/// the carriage (degrees) and its wheels' angle (`wheelAngle`: `-360 × distance / (2π r)`).
pub fn carried_bogey(host: &dyn ClientHost, structure: u64, pos: [i32; 3], kind: &str, partial: f32) -> (f32, f32, f32) {
    let Some(info) = host.client_structures().into_iter().find(|i| i.id.raw() == structure) else {
        return (0.0, 0.0, 0.0);
    };
    // Which bogey: `pos` is where the block was at assembly; the anchor is the first bogey.
    let index = usize::from(pos != info.origin);
    let turns = read_turns(&info.data);
    let [yaw, pitch] = turns.get(index).copied().unwrap_or([0.0, 0.0]);
    let distance = rolled(structure, partial);
    let radius = crate::trains::station::bogey::wheel_radius(kind);
    let wheel = (-(360.0 * distance / (std::f64::consts::TAU * radius)) % 360.0) as f32;
    (yaw, pitch, wheel)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: V3, b: V3) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-9)
    }

    #[test]
    fn the_carriage_turn_takes_its_back_to_the_track() {
        let back = [0.0, 0.0, 1.0];
        for d in [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.6, 0.0, 0.8], mth::normalize([1.0, 0.5, 1.0]), mth::normalize([-2.0, -1.0, 0.3])] {
            let q = orientation(back, d);
            assert!(close(rotate(q, back), d), "{d:?} -> {:?}", rotate(q, back));
            // No roll: the carriage's sideways axis stays level.
            let side = rotate(q, [1.0, 0.0, 0.0]);
            assert!(side[1].abs() < 1e-9, "{d:?}: side {side:?}");
        }
        // Straight east from a south-facing assembly is a quarter turn about y only.
        let q = orientation(back, [1.0, 0.0, 0.0]);
        assert!(q[0].abs() < 1e-12 && q[2].abs() < 1e-12);
        assert!(((2.0 * q[1].atan2(q[3])).to_degrees() - 90.0).abs() < 1e-9);
    }

    #[test]
    fn bogey_turns_read_back() {
        let mut c = Compound::new();
        write_turns(&mut c, &[[1.5, -2.0], [0.0, 3.0]]);
        assert_eq!(read_turns(&c), vec![[1.5, -2.0], [0.0, 3.0]]);
    }
}
