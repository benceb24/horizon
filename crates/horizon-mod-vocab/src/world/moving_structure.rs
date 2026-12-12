//! Moving block structures (Create's contraptions): blocks a server mod takes out of a level
//! into one rigid body, moves and turns about a pivot each tick, and puts back
//! (docs/modding/src/how-to/world/moving-structures.md).
//!
//! The math here is plain: a mod works out where a carried block is (a drill's tip, a saw's
//! edge) from [`MovingStructureInfo`] without asking the game again.
use crate::{BlockState, Compound, DimensionKey, EntityRef};

/// Blocks one structure carries at most.
pub const MOVING_STRUCTURE_MAX_BLOCKS: u32 = 4096;
/// How far a carried block may be from the anchor, in blocks along each axis.
pub const MOVING_STRUCTURE_MAX_REACH: i32 = 64;
/// Structures one level holds at most.
pub const MOVING_STRUCTURE_MAX_PER_LEVEL: u32 = 256;

/// A moving structure, from `assemble_structure`; never given again while the game runs, and
/// kept across a save and load of the world.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
// exhaustive: its field is private, so mods cannot build or destructure it
#[derive(horizon_mod_api_macros::Wire)]
pub struct MovingStructureId {
    pub(crate) id: u64,
}

impl MovingStructureId {
    /// The structure the server numbered `id`. For the game.
    // hidden: a game-side helper, not part of the mod surface
    #[doc(hidden)]
    pub fn from_raw(id: u64) -> Self {
        Self { id }
    }
    /// The server's number for the structure. Stable across saves: a mod may keep it in its own
    /// saved data (a bearing's block entity) to find its structure again after a load.
    pub fn raw(self) -> u64 {
        self.id
    }
}

/// Where a structure is: its pivot's place in the level and its turn about the pivot.
///
/// A carried block at local position `p` (relative to the anchor block, which is `[0, 0, 0]`)
/// has its corner at `position + rotation * (p - pivot)` in the level
/// ([`MovingStructureInfo::to_world`]).
#[derive(Clone, Copy, Debug, PartialEq)]
// exhaustive: a position and a unit quaternion; mods build it with a literal
#[derive(horizon_mod_api_macros::Wire)]
pub struct StructurePose {
    /// Where the pivot is in the level.
    pub position: [f64; 3],
    /// The turn about the pivot, a unit quaternion `[x, y, z, w]`; `[0, 0, 0, 1]` is none.
    pub rotation: [f64; 4],
}

impl Default for StructurePose {
    fn default() -> Self {
        Self {
            position: [0.0; 3],
            rotation: QUATERNION_IDENTITY,
        }
    }
}

/// The quaternion of no turn.
pub const QUATERNION_IDENTITY: [f64; 4] = [0.0, 0.0, 0.0, 1.0];

/// The turn of `degrees` about `axis` (counterclockwise looking from the axis' positive end
/// towards the origin, as vanilla's `Axis.rotationDegrees`), as a unit quaternion. An axis of
/// length 0 gives no turn.
pub fn quaternion_axis_angle(axis: [f64; 3], degrees: f64) -> [f64; 4] {
    let len = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]).sqrt();
    if len == 0.0 || !len.is_finite() || !degrees.is_finite() {
        return QUATERNION_IDENTITY;
    }
    let half = degrees.to_radians() / 2.0;
    let s = half.sin() / len;
    [axis[0] * s, axis[1] * s, axis[2] * s, half.cos()]
}

/// The quaternion product `a * b`: the turn `b` followed by the turn `a`.
pub fn quaternion_mul(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    let [ax, ay, az, aw] = a;
    let [bx, by, bz, bw] = b;
    [
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    ]
}

/// `v` turned by the unit quaternion `q`.
pub fn quaternion_rotate(q: [f64; 4], v: [f64; 3]) -> [f64; 3] {
    let [x, y, z, w] = q;
    // t = 2 * cross(q.xyz, v); v' = v + w * t + cross(q.xyz, t)
    let t = [
        2.0 * (y * v[2] - z * v[1]),
        2.0 * (z * v[0] - x * v[2]),
        2.0 * (x * v[1] - y * v[0]),
    ];
    [
        v[0] + w * t[0] + (y * t[2] - z * t[1]),
        v[1] + w * t[1] + (z * t[0] - x * t[2]),
        v[2] + w * t[2] + (x * t[1] - y * t[0]),
    ]
}

/// The opposite turn of the unit quaternion `q`.
pub fn quaternion_inverse(q: [f64; 4]) -> [f64; 4] {
    [-q[0], -q[1], -q[2], q[3]]
}

/// How a structure moves by itself each server tick until a mod changes it: the game adds
/// `velocity` to its position and turns it `spin_degrees` about `spin_axis` (through the pivot)
/// every tick, so a mod that drives a steady motion needs no call per tick. Set it back to the
/// default to stop.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
// exhaustive: a velocity and a spin; mods build it with a literal
#[derive(horizon_mod_api_macros::Wire)]
pub struct StructureMotion {
    /// Blocks per tick, in the level's axes.
    pub velocity: [f64; 3],
    /// The axis it turns about, in the level's axes (need not be unit length).
    pub spin_axis: [f64; 3],
    /// Degrees per tick about `spin_axis` (counterclockwise looking from its positive end).
    pub spin_degrees: f64,
}

/// What `assemble_structure` takes out of the level.
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
#[derive(horizon_mod_api_macros::Wire)]
pub struct StructureAssembly {
    /// The block the structure is built around, in the level: local `[0, 0, 0]`. Carried only
    /// when it is also in `blocks`.
    pub anchor: [i32; 3],
    /// The level positions to carry. Air in them is left out; a position given twice counts
    /// once.
    pub blocks: Vec<[i32; 3]>,
    /// The point the structure turns about, relative to the anchor's corner (`[0.5, 0.5, 0.5]`
    /// is the anchor block's centre). It starts at `anchor + pivot` in the level.
    pub pivot: [f64; 3],
    /// The mod's own name for what this structure is (`create:bearing`), kept and saved with it.
    pub kind: String,
    /// The mod's own data, kept and saved with it ([`StructureAssembly::data`]).
    pub data: Compound,
}

impl StructureAssembly {
    /// Carry `blocks` around `anchor`, turning about `pivot` (relative to the anchor's corner).
    pub fn new(anchor: [i32; 3], blocks: Vec<[i32; 3]>, pivot: [f64; 3]) -> Self {
        Self {
            anchor,
            blocks,
            pivot,
            kind: String::new(),
            data: Compound::new(),
        }
    }
    /// The same, named `kind` (`create:bearing`).
    pub fn with_kind(mut self, kind: impl Into<String>) -> Self {
        self.kind = kind.into();
        self
    }
    /// The same, carrying the mod's own `data`.
    pub fn with_data(mut self, data: Compound) -> Self {
        self.data = data;
        self
    }
}

/// One block a structure carries.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
#[derive(horizon_mod_api_macros::Wire)]
pub struct CarriedBlock {
    /// Where it sits in the structure, relative to the anchor.
    pub pos: [i32; 3],
    /// Its state, as it was taken out of the level.
    pub state: BlockState,
    /// Its block entity's saved data (`BlockEntity.saveWithFullMetadata`, without the
    /// position), if it had one.
    pub nbt: Option<Compound>,
}

impl CarriedBlock {
    /// A carried block. For the game and for tests.
    pub fn new(pos: [i32; 3], state: BlockState, nbt: Option<Compound>) -> Self {
        Self { pos, state, nbt }
    }
}

/// What the game knows of a structure.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
#[derive(horizon_mod_api_macros::Wire)]
pub struct MovingStructureInfo {
    /// Its number.
    pub id: MovingStructureId,
    /// The level it moves in.
    pub level: DimensionKey,
    /// The mod's name for it ([`StructureAssembly::kind`]).
    pub kind: String,
    /// Where the anchor was in the level when it was assembled.
    pub origin: [i32; 3],
    /// The pivot, relative to the anchor's corner.
    pub pivot: [f64; 3],
    /// Where it is now (this tick).
    pub pose: StructurePose,
    /// How it moves by itself.
    pub motion: StructureMotion,
    /// How many blocks it carries.
    pub blocks: u32,
    /// The smallest and largest local block position it carries, inclusive.
    pub bounds: [[i32; 3]; 2],
    /// The mod's own data.
    pub data: Compound,
}

impl MovingStructureInfo {
    /// What the game knows of structure `id`, at `pose`, with the rest empty: the game fills it.
    // hidden: a game-side constructor; mods read infos the game gives
    #[doc(hidden)]
    pub fn new(
        id: MovingStructureId,
        level: DimensionKey,
        kind: String,
        pose: StructurePose,
    ) -> Self {
        Self {
            id,
            level,
            kind,
            origin: [0; 3],
            pivot: [0.0; 3],
            pose,
            motion: StructureMotion::default(),
            blocks: 0,
            bounds: [[0; 3]; 2],
            data: Compound::new(),
        }
    }
    /// Where local point `local` (anchor-relative, in blocks; a block's corner is its position,
    /// its centre the position plus 0.5) is in the level now.
    pub fn to_world(&self, local: [f64; 3]) -> [f64; 3] {
        pose_to_world(&self.pose, self.pivot, local)
    }
    /// The local point (anchor-relative) at level point `world` now.
    pub fn to_local(&self, world: [f64; 3]) -> [f64; 3] {
        pose_to_local(&self.pose, self.pivot, world)
    }
    /// The level block a carried block's centre is in now: what a drill at local `pos` digs.
    pub fn world_block(&self, pos: [i32; 3]) -> [i32; 3] {
        let c = self.to_world(pos.map(|v| f64::from(v) + 0.5));
        c.map(|v| v.floor() as i32)
    }
}

/// Level point of local point `local` for a structure at `pose` turning about `pivot`.
pub fn pose_to_world(pose: &StructurePose, pivot: [f64; 3], local: [f64; 3]) -> [f64; 3] {
    let r = quaternion_rotate(
        pose.rotation,
        [
            local[0] - pivot[0],
            local[1] - pivot[1],
            local[2] - pivot[2],
        ],
    );
    [
        pose.position[0] + r[0],
        pose.position[1] + r[1],
        pose.position[2] + r[2],
    ]
}

/// Local point of level point `world` for a structure at `pose` turning about `pivot`.
pub fn pose_to_local(pose: &StructurePose, pivot: [f64; 3], world: [f64; 3]) -> [f64; 3] {
    let r = quaternion_rotate(
        quaternion_inverse(pose.rotation),
        [
            world[0] - pose.position[0],
            world[1] - pose.position[1],
            world[2] - pose.position[2],
        ],
    );
    [r[0] + pivot[0], r[1] + pivot[1], r[2] + pivot[2]]
}

/// An entity the server keeps at a fixed point of a structure ([`crate::ServerHost::structure_attach_entity`]):
/// a seat on a contraption or a train carriage.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
#[derive(horizon_mod_api_macros::Wire)]
pub struct AttachedEntity {
    /// The entity.
    pub entity: EntityRef,
    /// Where it is kept, a local point (anchor-relative, in blocks) its position follows.
    pub local: [f64; 3],
}

impl AttachedEntity {
    /// An attached entity. For the game and for tests.
    pub fn new(entity: EntityRef, local: [f64; 3]) -> Self {
        Self { entity, local }
    }
}

/// An entity a client was told rides at a fixed point of a structure
/// ([`crate::ClientHost::client_structure_attached`]).
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
#[derive(horizon_mod_api_macros::Wire)]
pub struct ClientAttachedEntity {
    /// The entity's id, as `ClientHost::entity` takes it.
    pub entity: u32,
    /// Its local point (anchor-relative, in blocks).
    pub local: [f64; 3],
    /// Where the window draws it this frame: the local point at the structure's drawn pose.
    pub drawn: [f64; 3],
}

impl ClientAttachedEntity {
    /// A client's attached entity. For the game and for tests.
    pub fn new(entity: u32, local: [f64; 3], drawn: [f64; 3]) -> Self {
        Self {
            entity,
            local,
            drawn,
        }
    }
}

/// What `disassemble_structure` did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
#[derive(horizon_mod_api_macros::Wire)]
pub struct DisassemblyReport {
    /// Where the anchor landed in the level.
    pub anchor: [i32; 3],
    /// The quarter turns the blocks were placed with, about x, y and z (each 0 to 3,
    /// counterclockwise looking from the axis' positive end), applied x first.
    pub quarter_turns: [u8; 3],
    /// Blocks placed back in the level.
    pub placed: u32,
    /// Blocks whose place was taken by a block that can't be replaced: dropped there as
    /// items, as Create drops them (`Block.dropResources`).
    pub dropped: u32,
}

impl DisassemblyReport {
    /// A report of nothing placed yet, the anchor at `anchor` with `quarter_turns`.
    // hidden: a game-side constructor; mods read reports the game gives
    #[doc(hidden)]
    pub fn new(anchor: [i32; 3], quarter_turns: [u8; 3]) -> Self {
        Self {
            anchor,
            quarter_turns,
            placed: 0,
            dropped: 0,
        }
    }
}

/// Why a moving structure call was refused; nothing changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
#[derive(horizon_mod_api_macros::Wire)]
pub enum MovingStructureError {
    /// Not on a server.
    Unavailable,
    /// The level handle is from an earlier open of the world.
    Stale,
    /// The level is not the one being ticked: assemble and disassemble from a hook of that
    /// level (its `level_tick_post`, a block or block entity hook there).
    LevelNotActive,
    /// No such structure (never assembled, already disassembled, or in a level that closed).
    Unknown,
    /// No block to carry: every position was air.
    Empty,
    /// More than `limit` blocks.
    TooManyBlocks {
        /// [`MOVING_STRUCTURE_MAX_BLOCKS`].
        limit: u32,
    },
    /// A block is more than `limit` blocks from the anchor along an axis.
    TooFar {
        /// [`MOVING_STRUCTURE_MAX_REACH`].
        limit: i32,
    },
    /// A position is outside the build height or in a chunk that isn't loaded.
    NotLoaded {
        /// The position.
        pos: [i32; 3],
    },
    /// The level already holds `limit` structures.
    LevelFull {
        /// [`MOVING_STRUCTURE_MAX_PER_LEVEL`].
        limit: u32,
    },
    /// A coordinate, the pivot, a pose or a motion is NaN or infinite, or a rotation is not a
    /// quaternion of length near 1.
    NotFinite,
}

impl From<crate::LevelReadError> for MovingStructureError {
    fn from(error: crate::LevelReadError) -> Self {
        match error {
            crate::LevelReadError::Stale => Self::Stale,
            crate::LevelReadError::Unavailable => Self::Unavailable,
        }
    }
}

impl crate::NoBackend for MovingStructureError {
    fn no_backend() -> Self {
        Self::Unavailable
    }
}

/// The quarter turns `[x, y, z]` (each 0..4, applied x first) nearest to the unit quaternion
/// `q`: what disassembly snaps a structure's turn to. Each of the 24 axis-aligned turns is
/// tried, and the closest (largest `|dot|`) wins.
pub fn nearest_quarter_turns(q: [f64; 4]) -> [u8; 3] {
    let mut best = ([0u8; 3], -1.0f64);
    for x in 0..4u8 {
        for y in 0..4u8 {
            for z in 0..4u8 {
                let t = quarter_turns_quaternion([x, y, z]);
                let dot = (t[0] * q[0] + t[1] * q[1] + t[2] * q[2] + t[3] * q[3]).abs();
                if dot > best.1 + 1e-9 {
                    best = ([x, y, z], dot);
                }
            }
        }
    }
    best.0
}

/// The quaternion of quarter turns `[x, y, z]` applied x first, then y, then z.
pub fn quarter_turns_quaternion(turns: [u8; 3]) -> [f64; 4] {
    let qx = quaternion_axis_angle([1.0, 0.0, 0.0], 90.0 * f64::from(turns[0]));
    let qy = quaternion_axis_angle([0.0, 1.0, 0.0], 90.0 * f64::from(turns[1]));
    let qz = quaternion_axis_angle([0.0, 0.0, 1.0], 90.0 * f64::from(turns[2]));
    quaternion_mul(qz, quaternion_mul(qy, qx))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: [f64; 3], b: [f64; 3]) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-9)
    }

    #[test]
    fn a_quarter_turn_about_y_takes_south_to_east() {
        // Counterclockwise from above (+y looking down): south (+z) goes to east (+x).
        let q = quaternion_axis_angle([0.0, 1.0, 0.0], 90.0);
        assert!(close(
            quaternion_rotate(q, [0.0, 0.0, 1.0]),
            [1.0, 0.0, 0.0]
        ));
    }

    #[test]
    fn world_and_local_points_round_trip_about_the_pivot() {
        let pivot = [0.5, 0.5, 0.5];
        let pose = StructurePose {
            position: [10.5, 64.5, -3.5],
            rotation: quaternion_axis_angle([0.0, 1.0, 0.0], 90.0),
        };
        // The pivot stays put; a block one east of the anchor's centre turns to the north.
        assert!(close(
            pose_to_world(&pose, pivot, pivot),
            [10.5, 64.5, -3.5]
        ));
        let east = pose_to_world(&pose, pivot, [1.5, 0.5, 0.5]);
        assert!(close(east, [10.5, 64.5, -4.5]));
        assert!(close(pose_to_local(&pose, pivot, east), [1.5, 0.5, 0.5]));
    }

    #[test]
    fn disassembly_snaps_to_the_nearest_quarter_turns() {
        let q = quaternion_axis_angle([0.0, 1.0, 0.0], 100.0);
        assert_eq!(nearest_quarter_turns(q), [0, 1, 0]);
        let q = quaternion_axis_angle([1.0, 0.0, 0.0], -80.0);
        let turned = quarter_turns_quaternion(nearest_quarter_turns(q));
        let want = quaternion_axis_angle([1.0, 0.0, 0.0], -90.0);
        let dot: f64 = turned.iter().zip(want).map(|(a, b)| a * b).sum();
        assert!((dot.abs() - 1.0).abs() < 1e-9);
    }
}
