//! Moving block structures (Create's contraptions; docs/modding/src/how-to/world/moving-structures.md):
//! blocks a server mod takes out of a level into one rigid body (`assemble_structure`), moves
//! and turns about a pivot each tick (`set_structure_pose`, `set_structure_motion`), and puts
//! back (`disassemble_structure`). The server keeps them, saves them with the world
//! (`data/horizon/moving_structures.dat`) and tells the Horizon clients near them
//! (`horizon:structure_sync`); a client keeps its copy to draw (`native_moving_structure_draw`)
//! and to collide with (`native_moving_structure_motion`).
use super::Game;
use glam::{DQuat, DVec3};
use horizon_core::nbt::{Compound, Tag};
use horizon_protocol::structure_sync::{Message, PoseForm, RidersForm, StructureForm};
use horizon_world::registry::BlockStateId;
use mod_api::{
    CarriedBlock, DimensionKey, DisassemblyReport, LevelRef, MOVING_STRUCTURE_MAX_BLOCKS,
    MOVING_STRUCTURE_MAX_PER_LEVEL, MOVING_STRUCTURE_MAX_REACH, MovingStructureError as Refused,
    MovingStructureId, MovingStructureInfo, StructureAssembly, StructureMotion, StructurePose,
};
use std::collections::{BTreeMap, BTreeSet};

/// Where the server's structures are saved, under the world folder.
const SAVE_FILE: &str = "data/horizon/moving_structures.dat";
/// How far a rotation's length may be from 1 before it is refused.
const UNIT_TOLERANCE: f64 = 1e-3;
/// Chunks around a structure's pivot a client must track to be told of it.
const SEND_RADIUS_CHUNKS: i32 = 1;

/// A structure's place: its pivot in the level and its turn about the pivot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Pose {
    pub(crate) position: DVec3,
    pub(crate) rotation: DQuat,
}

impl Pose {
    pub(crate) fn api(self) -> StructurePose {
        let r = self.rotation;
        StructurePose {
            position: self.position.to_array(),
            rotation: [r.x, r.y, r.z, r.w],
        }
    }
    fn form(self) -> PoseForm {
        let p = self.api();
        PoseForm {
            position: p.position,
            rotation: p.rotation,
        }
    }
    /// A pose from a mod or the wire: refused unless finite with a rotation near unit length,
    /// which is then normalised.
    pub(crate) fn checked(position: [f64; 3], rotation: [f64; 4]) -> Result<Self, Refused> {
        if !position.iter().chain(&rotation).all(|v| v.is_finite()) {
            return Err(Refused::NotFinite);
        }
        let q = DQuat::from_xyzw(rotation[0], rotation[1], rotation[2], rotation[3]);
        if (q.length() - 1.0).abs() > UNIT_TOLERANCE {
            return Err(Refused::NotFinite);
        }
        Ok(Self {
            position: DVec3::from_array(position),
            rotation: q.normalize(),
        })
    }
    /// Level point of local point `local` (anchor-relative) for a structure turning about `pivot`.
    pub(crate) fn to_world(self, pivot: DVec3, local: DVec3) -> DVec3 {
        self.position + self.rotation * (local - pivot)
    }
    /// Local point of level point `world`.
    pub(crate) fn to_local(self, pivot: DVec3, world: DVec3) -> DVec3 {
        self.rotation.inverse() * (world - self.position) + pivot
    }
    /// The pose `t` of the way from `self` to `to`.
    pub(crate) fn lerp(self, to: Self, t: f64) -> Self {
        Self {
            position: self.position.lerp(to.position, t),
            rotation: self.rotation.slerp(to.rotation, t),
        }
    }
}

/// One block a structure carries.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Carried {
    pub(crate) pos: [i32; 3],
    pub(crate) state: BlockStateId,
    pub(crate) nbt: Option<Compound>,
}

/// An entity kept at a local point of a structure (`structure_attach_entity`).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Attached {
    /// Its id now; None on the server while it waits for the entity of `uuid` to load.
    pub(crate) entity: Option<u32>,
    /// The server's: its UUID, what the attachment is saved by.
    pub(crate) uuid: Option<[i32; 4]>,
    pub(crate) local: DVec3,
}

/// A moving structure, the server's or a client's copy.
pub(crate) struct Body {
    pub(crate) level: DimensionKey,
    pub(crate) kind: String,
    pub(crate) origin: [i32; 3],
    pub(crate) pivot: DVec3,
    /// By local position: y, then z, then x.
    pub(crate) blocks: Vec<Carried>,
    pub(crate) bounds: [[i32; 3]; 2],
    /// Where it is this tick.
    pub(crate) pose: Pose,
    /// On a client, where it was the tick before (drawn from here to `pose` over the tick); on
    /// the server, the pose its clients were last told.
    pub(crate) shown: Pose,
    /// Where it was when what stands on it was last carried.
    pub(crate) carried: Pose,
    /// A client's: the poses the server sent that it hasn't moved to yet, oldest first. The
    /// client takes one each of its own ticks (`advance_held_structures`): the server's ticks
    /// and the window's don't line up, so a pose taken as it arrives would be drawn from
    /// partway through the tick and then jump back when the tick starts again.
    pub(crate) pending: std::collections::VecDeque<Pose>,
    pub(crate) motion: StructureMotion,
    pub(crate) data: Compound,
    /// The server's: the connections told of it, and whether its form changed since.
    seen: BTreeSet<u32>,
    form_dirty: bool,
    /// Its blocks' collision boxes in local coordinates (block position added), worked out
    /// once: they don't change while it moves.
    pub(crate) boxes: Vec<[f64; 6]>,
    /// The client's mesh, built once (`native_moving_structure_draw`).
    pub(crate) mesh: std::cell::RefCell<Option<super::native_moving_structure_draw::Mesh>>,
    /// The entities kept at its local points, oldest first.
    pub(crate) attached: Vec<Attached>,
    /// The server's: whether `attached` changed since its clients were told.
    pub(crate) attached_dirty: bool,
    /// The server's: the pose its attached entities were last put at.
    pub(crate) placed: Pose,
    /// The entities standing on it, carried by it, with their feet's local point: the server's
    /// this tick (for its clients), a client's as of the pose it draws to.
    pub(crate) standing: Vec<(u32, DVec3)>,
    /// The server's: whether its clients were last told a list that wasn't empty. A client's:
    /// the list the server sent with the latest pose, taken with that pose.
    pub(crate) standing_told: bool,
    pub(crate) next_standing: Option<Vec<(u32, DVec3)>>,
}

impl Body {
    fn new(
        level: DimensionKey,
        kind: String,
        origin: [i32; 3],
        pivot: DVec3,
        mut blocks: Vec<Carried>,
        pose: Pose,
        data: Compound,
    ) -> Self {
        blocks.sort_by_key(|b| (b.pos[1], b.pos[2], b.pos[0]));
        let mut bounds = [[i32::MAX; 3], [i32::MIN; 3]];
        for b in &blocks {
            for k in 0..3 {
                bounds[0][k] = bounds[0][k].min(b.pos[k]);
                bounds[1][k] = bounds[1][k].max(b.pos[k]);
            }
        }
        Self {
            level,
            kind,
            origin,
            pivot,
            blocks,
            bounds,
            pose,
            shown: pose,
            carried: pose,
            pending: Default::default(),
            motion: StructureMotion::default(),
            data,
            seen: BTreeSet::new(),
            form_dirty: false,
            boxes: Vec::new(),
            mesh: Default::default(),
            attached: Vec::new(),
            attached_dirty: false,
            placed: pose,
            standing: Vec::new(),
            standing_told: false,
            next_standing: None,
        }
    }

    /// A body of `boxes` alone, at `pose`, for the collision tests.
    #[cfg(test)]
    pub(crate) fn for_tests(
        pivot: DVec3,
        bounds: [[i32; 3]; 2],
        boxes: Vec<[f64; 6]>,
        pose: Pose,
    ) -> Self {
        let mut body = Self::new(
            mod_api::__private::dimension_key("minecraft:overworld"),
            String::new(),
            [0; 3],
            pivot,
            Vec::new(),
            pose,
            Compound::new(),
        );
        body.bounds = bounds;
        body.boxes = boxes;
        body
    }

    /// The radius of the sphere about the pivot that holds every block.
    pub(crate) fn reach(&self) -> f64 {
        let lo = DVec3::new(
            f64::from(self.bounds[0][0]),
            f64::from(self.bounds[0][1]),
            f64::from(self.bounds[0][2]),
        );
        let hi = DVec3::new(
            f64::from(self.bounds[1][0]) + 1.0,
            f64::from(self.bounds[1][1]) + 1.0,
            f64::from(self.bounds[1][2]) + 1.0,
        );
        (lo - self.pivot)
            .abs()
            .max((hi - self.pivot).abs())
            .length()
    }

    fn info(&self, id: u64) -> Option<MovingStructureInfo> {
        let mut info = MovingStructureInfo::new(
            MovingStructureId::from_raw(id),
            self.level,
            self.kind.clone(),
            self.pose.api(),
        );
        info.origin = self.origin;
        info.pivot = self.pivot.to_array();
        info.motion = self.motion;
        info.blocks = self.blocks.len() as u32;
        info.bounds = self.bounds;
        info.data = self.data.clone();
        Some(info)
    }

    fn form(&self, id: u64) -> Option<StructureForm> {
        Some(StructureForm {
            id,
            level: mod_api::__private::dimension_id(self.level)?.to_owned(),
            kind: self.kind.clone(),
            origin: self.origin,
            pivot: self.pivot.to_array(),
            pose: self.pose.form(),
            data: Tag::Compound(self.data.clone()),
            blocks: self.blocks.iter().map(|b| (b.pos, b.state.0)).collect(),
            block_entities: self
                .blocks
                .iter()
                .enumerate()
                .filter_map(|(i, b)| {
                    // What clients draw from: a container's items stay on the server.
                    let mut nbt = b.nbt.clone()?;
                    nbt.remove(&"Items".into());
                    Some((i as u32, Tag::Compound(nbt)))
                })
                .collect(),
        })
    }
}

/// The key of a structure's synced data naming the entity (by id) it rides
/// (`set_structure_vehicle`): clients draw it at that entity.
pub(crate) const VEHICLE_KEY: &str = "HorizonVehicle";

/// The server's structures and a client's copies.
#[derive(Default)]
pub(crate) struct MovingStructures {
    /// The server's, by number.
    pub(crate) bodies: BTreeMap<u64, Body>,
    /// The last number given; numbers start at 1 and are never reused, saved with the world.
    last: u64,
    /// Whether the server read its saved structures for this world.
    loaded: bool,
    /// Whether the server's structures changed since they were saved.
    pub(crate) dirty: bool,
    /// Disassembled ones whose clients have to be told: number, the connections told of it, and
    /// the pose it was put back at (snapped to the grid), so what stood on it lands with it.
    removed: Vec<(u64, BTreeSet<u32>, Pose)>,
    /// A client's copies, by number.
    pub(crate) held: BTreeMap<u64, Body>,
    /// A client's copies its server removed since its last tick: they carry what stood on them
    /// one last time, to where they were put back, and are not drawn.
    pub(crate) leaving: Vec<Body>,
    /// The server's: the entity (by id) each seated structure rides (`set_structure_vehicle`),
    /// by the structure's number. Not saved.
    pub(crate) vehicles: BTreeMap<u64, u32>,
    /// A client's: each attached entity's structure and where it is drawn from and to over
    /// this tick (`place_client_riders`), by entity id.
    pub(crate) drawn_attached: std::collections::HashMap<u32, (u64, DVec3, DVec3)>,
    /// A client's: the structure the window's player stood on or jumped from this tick, whose
    /// frame it moves in (`carry_local_player`).
    pub(crate) carried_by: Option<u64>,
    /// A client's: how far this tick's carry and push moved the window's player, which the
    /// frames between ticks draw it moving over.
    pub(crate) carry_offset: DVec3,
    /// A client's: the structure the window's player turned with last frame and its drawn heading.
    pub(crate) frame_turn: Option<(u64, f64)>,
}

impl MovingStructures {
    /// The world opened, closed or failed: everything goes, the server's and a client's.
    pub(in crate::game) fn retire_world(&mut self) {
        *self = Self::default();
    }

    /// The bodies of the window's or the server's level `level` (on a client, its copies).
    pub(crate) fn in_level(
        &self,
        level: DimensionKey,
        client: bool,
    ) -> impl Iterator<Item = (u64, &Body)> {
        let map = if client { &self.held } else { &self.bodies };
        map.iter()
            .filter(move |(_, b)| b.level == level)
            .map(|(id, b)| (*id, b))
    }
}

fn tag_i64(t: &Tag) -> Option<i64> {
    match *t {
        Tag::Int(v) => Some(i64::from(v)),
        Tag::Long(v) => Some(v),
        _ => None,
    }
}

fn tag_f64(t: &Tag) -> Option<f64> {
    match *t {
        Tag::Double(bits) => Some(f64::from_bits(bits)),
        Tag::Float(bits) => Some(f64::from(f32::from_bits(bits))),
        _ => None,
    }
}

/// The block a quarter turn about `axis` (0 x, 1 y, 2 z) takes direction `name` to,
/// counterclockwise looking from the axis' positive end; None for a name that is no direction.
fn turn_direction(name: &str, axis: usize) -> Option<&'static str> {
    // The four directions round each axis, each the next one's predecessor by a +90 turn.
    const ROUND: [[&str; 4]; 3] = [
        ["up", "south", "down", "north"],
        ["north", "west", "south", "east"],
        ["east", "up", "west", "down"],
    ];
    let round = &ROUND[axis];
    match round.iter().position(|d| *d == name) {
        Some(i) => Some(round[(i + 1) % 4]),
        None => ["north", "south", "east", "west", "up", "down"]
            .into_iter()
            .find(|d| *d == name),
    }
}

impl Game<'_> {
    /// Reads the world's saved structures once, on the server, as the world opens or before
    /// the first use.
    pub(in crate::game) fn moving_structures_ready(&mut self) {
        if self.moving_structures.loaded || !self.is_logical_server() {
            return;
        }
        self.moving_structures.loaded = true;
        let path = self.world_root.join(SAVE_FILE);
        let Some(tag) = horizon_client::save::read_dat(&path) else {
            return;
        };
        let registry = self.pack.assets.registry;
        let last = tag.get("last").and_then(tag_i64).unwrap_or(0) as u64;
        let Some(Tag::List(list)) = tag.get("structures") else {
            return;
        };
        let doubles = |t: Option<&Tag>, n: usize| -> Option<Vec<f64>> {
            let Some(Tag::List(v)) = t else {
                return None;
            };
            let out: Vec<f64> = v.iter().filter_map(tag_f64).collect();
            (out.len() == n).then_some(out)
        };
        let ints = |t: Option<&Tag>| -> Option<[i32; 3]> {
            match t {
                Some(Tag::IntArray(v)) if v.len() == 3 => Some([v[0], v[1], v[2]]),
                _ => None,
            }
        };
        let mut highest = last;
        for s in list {
            let Some(id) = s.get("id").and_then(tag_i64).map(|v| v as u64) else {
                continue;
            };
            let level = match s.get("level") {
                Some(Tag::String(level)) => {
                    mod_api::__private::dimension_key(&level.to_string_lossy())
                }
                _ => continue,
            };
            let kind = match s.get("kind") {
                Some(Tag::String(kind)) => kind.to_string_lossy(),
                _ => String::new(),
            };
            let (Some(origin), Some(pivot), Some(position), Some(rotation)) = (
                ints(s.get("origin")),
                doubles(s.get("pivot"), 3),
                doubles(s.get("position"), 3),
                doubles(s.get("rotation"), 4),
            ) else {
                continue;
            };
            let Ok(pose) = Pose::checked(
                [position[0], position[1], position[2]],
                [rotation[0], rotation[1], rotation[2], rotation[3]],
            ) else {
                continue;
            };
            let palette: Vec<Option<BlockStateId>> = match s.get("palette") {
                Some(Tag::List(p)) => p
                    .iter()
                    .map(|t| horizon_client::entity_nbt::state_from_nbt(registry, t))
                    .collect(),
                _ => Vec::new(),
            };
            let mut blocks = Vec::new();
            if let Some(Tag::List(saved)) = s.get("blocks") {
                for b in saved {
                    let (Some(pos), Some(state)) = (
                        ints(b.get("pos")),
                        b.get("state")
                            .and_then(tag_i64)
                            .and_then(|i| palette.get(i as usize).copied().flatten()),
                    ) else {
                        continue;
                    };
                    let nbt = match b.get("nbt") {
                        Some(Tag::Compound(c)) => Some(c.clone()),
                        _ => None,
                    };
                    blocks.push(Carried { pos, state, nbt });
                }
            }
            if blocks.is_empty() {
                continue;
            }
            let data = match s.get("data") {
                Some(Tag::Compound(c)) => c.clone(),
                _ => Compound::new(),
            };
            let mut body = Body::new(
                level,
                kind,
                origin,
                DVec3::new(pivot[0], pivot[1], pivot[2]),
                blocks,
                pose,
                data,
            );
            if let Some(m) = s.get("motion")
                && let (Some(v), Some(a), Some(d)) = (
                    doubles(m.get("velocity"), 3),
                    doubles(m.get("spin_axis"), 3),
                    m.get("spin_degrees").and_then(tag_f64),
                )
            {
                body.motion = StructureMotion {
                    velocity: [v[0], v[1], v[2]],
                    spin_axis: [a[0], a[1], a[2]],
                    spin_degrees: d,
                };
            }
            if let Some(Tag::List(saved)) = s.get("attached") {
                for a in saved {
                    let uuid = match a.get("uuid") {
                        Some(Tag::IntArray(v)) if v.len() == 4 => [v[0], v[1], v[2], v[3]],
                        _ => continue,
                    };
                    let Some(local) = doubles(a.get("local"), 3) else {
                        continue;
                    };
                    body.attached.push(Attached {
                        entity: None,
                        uuid: Some(uuid),
                        local: DVec3::new(local[0], local[1], local[2]),
                    });
                }
            }
            self.moving_structure_shapes(&mut body);
            highest = highest.max(id);
            self.moving_structures.bodies.insert(id, body);
        }
        self.moving_structures.last = highest;
    }

    /// Saves the server's structures with the world, when they changed.
    pub(in crate::game) fn save_moving_structures(&mut self) {
        let structures = &self.moving_structures;
        if !structures.loaded || !structures.dirty || !self.is_logical_server() {
            return;
        }
        let registry = self.pack.assets.registry;
        let doubles = |v: &[f64]| Tag::List(v.iter().map(|d| Tag::Double(d.to_bits())).collect());
        let list = structures
            .bodies
            .iter()
            .filter_map(|(id, b)| {
                let level = mod_api::__private::dimension_id(b.level)?;
                let mut palette: Vec<BlockStateId> = Vec::new();
                let blocks = b
                    .blocks
                    .iter()
                    .map(|c| {
                        let index =
                            palette
                                .iter()
                                .position(|s| *s == c.state)
                                .unwrap_or_else(|| {
                                    palette.push(c.state);
                                    palette.len() - 1
                                });
                        let mut fields = vec![
                            ("pos", Tag::IntArray(c.pos.to_vec())),
                            ("state", Tag::Int(index as i32)),
                        ];
                        if let Some(nbt) = &c.nbt {
                            fields.push(("nbt", Tag::Compound(nbt.clone())));
                        }
                        Tag::compound(fields)
                    })
                    .collect();
                let pose = b.pose.api();
                Some(Tag::compound([
                    ("id", Tag::Long(*id as i64)),
                    ("level", Tag::String(level.into())),
                    ("kind", Tag::String(b.kind.as_str().into())),
                    ("origin", Tag::IntArray(b.origin.to_vec())),
                    ("pivot", doubles(&b.pivot.to_array())),
                    ("position", doubles(&pose.position)),
                    ("rotation", doubles(&pose.rotation)),
                    (
                        "motion",
                        Tag::compound([
                            ("velocity", doubles(&b.motion.velocity)),
                            ("spin_axis", doubles(&b.motion.spin_axis)),
                            ("spin_degrees", Tag::Double(b.motion.spin_degrees.to_bits())),
                        ]),
                    ),
                    ("data", Tag::Compound(b.data.clone())),
                    (
                        "attached",
                        Tag::List(
                            b.attached
                                .iter()
                                .filter_map(|a| {
                                    Some(Tag::compound([
                                        ("uuid", Tag::IntArray(a.uuid?.to_vec())),
                                        ("local", doubles(&a.local.to_array())),
                                    ]))
                                })
                                .collect(),
                        ),
                    ),
                    (
                        "palette",
                        Tag::List(
                            palette
                                .iter()
                                .map(|s| horizon_client::entity_nbt::state_to_nbt(registry, *s))
                                .collect(),
                        ),
                    ),
                    ("blocks", Tag::List(blocks)),
                ]))
            })
            .collect();
        let tag = Tag::compound([
            ("DataVersion", Tag::Int(horizon_world::DATA_VERSION)),
            ("last", Tag::Long(structures.last as i64)),
            ("structures", Tag::List(list)),
        ]);
        let path = self.world_root.join(SAVE_FILE);
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        match horizon_client::save::write_dat(&path, tag) {
            Ok(_) => self.moving_structures.dirty = false,
            Err(e) => log::warn!("Horizon: moving structures not saved: {e}"),
        }
    }

    /// Whether `state` has a collision box at `pos` (its shape with an empty context).
    fn state_collides(&self, state: BlockStateId, pos: [i32; 3]) -> bool {
        use horizon_client::collisions::SceneCollisions;
        use horizon_core::position::BlockPos;
        use horizon_world::collision_context::CollisionContext;
        let mut scene = SceneCollisions {
            world: &self.world,
            binding: self.collision,
            subject: None,
        };
        self.collision
            .collision_shape_with_context(
                &mut scene,
                state,
                BlockPos::new(pos[0], pos[1], pos[2]),
                &CollisionContext::empty(false),
            )
            .is_ok_and(|shape| !shape.boxes().is_empty())
    }

    /// The local collision boxes of `body`'s blocks, from their collision shapes with an empty
    /// context, each moved to its block.
    pub(super) fn moving_structure_shapes(&self, body: &mut Body) {
        use horizon_client::collisions::SceneCollisions;
        use horizon_core::position::BlockPos;
        use horizon_world::collision_context::CollisionContext;
        let mut boxes = Vec::new();
        let mut scene = SceneCollisions {
            world: &self.world,
            binding: self.collision,
            subject: None,
        };
        for b in &body.blocks {
            // Far below the world, so no neighbour of the level changes its shape.
            let at = BlockPos::new(0, -4096, 0);
            let Ok(shape) = self.collision.collision_shape_with_context(
                &mut scene,
                b.state,
                at,
                &CollisionContext::empty(false),
            ) else {
                continue;
            };
            for bounds in shape.boxes() {
                let (lo, hi) = (bounds.min_position(), bounds.max_position());
                let p = b.pos.map(f64::from);
                boxes.push([
                    lo.x + p[0],
                    lo.y + p[1],
                    lo.z + p[2],
                    hi.x + p[0],
                    hi.y + p[1],
                    hi.z + p[2],
                ]);
            }
        }
        body.boxes = boxes;
    }

    /// `ServerHost::assemble_structure`.
    pub(super) fn assemble_structure(
        &mut self,
        level: LevelRef,
        assembly: &StructureAssembly,
    ) -> Result<MovingStructureId, Refused> {
        self.native_level_world_result(level)?;
        if level.dimension() != self.dim.key() {
            return Err(Refused::LevelNotActive);
        }
        self.moving_structures_ready();
        if !assembly.pivot.iter().all(|v| v.is_finite()) {
            return Err(Refused::NotFinite);
        }
        let in_level = self
            .moving_structures
            .bodies
            .values()
            .filter(|b| b.level == level.dimension())
            .count();
        if in_level >= MOVING_STRUCTURE_MAX_PER_LEVEL as usize {
            return Err(Refused::LevelFull {
                limit: MOVING_STRUCTURE_MAX_PER_LEVEL,
            });
        }
        let anchor = assembly.anchor;
        let positions: BTreeSet<[i32; 3]> = assembly.blocks.iter().copied().collect();
        if positions.len() > MOVING_STRUCTURE_MAX_BLOCKS as usize {
            return Err(Refused::TooManyBlocks {
                limit: MOVING_STRUCTURE_MAX_BLOCKS,
            });
        }
        let air = self.res.facts().air;
        let mut taken = Vec::new();
        for &pos in &positions {
            if (0..3).any(|k| (pos[k] - anchor[k]).abs() > MOVING_STRUCTURE_MAX_REACH) {
                return Err(Refused::TooFar {
                    limit: MOVING_STRUCTURE_MAX_REACH,
                });
            }
            if !self.world.loaded(pos[0], pos[2]) || !self.world.shape.contains_y(pos[1]) {
                return Err(Refused::NotLoaded { pos });
            }
            let state = self.world.block(pos[0], pos[1], pos[2]);
            if self.res.facts().is_air(state) || state == air {
                continue;
            }
            taken.push((pos, state));
        }
        if taken.is_empty() {
            return Err(Refused::Empty);
        }
        // Everything is read before anything is removed.
        let blocks: Vec<Carried> = taken
            .iter()
            .map(|&(pos, state)| Carried {
                pos: [pos[0] - anchor[0], pos[1] - anchor[1], pos[2] - anchor[2]],
                state,
                nbt: self.block_entity_nbt(pos).and_then(|tag| match tag {
                    Tag::Compound(mut c) => {
                        for k in ["x", "y", "z"] {
                            c.remove(&horizon_core::nbt::JavaString::from(k));
                        }
                        Some(c)
                    }
                    _ => None,
                }),
            })
            .collect();
        // Create's `removeBlocksFromWorld`: first every block goes as a piston moves it (no
        // drops, no neighbour told), then the neighbours of each hear of it, so nothing attached
        // to another carried block pops off on the way. Create calls `removeBlockEntity` before
        // each `setBlock`, so the block entity leaves without its removal side effects: a chest
        // spills nothing (its items ride along in the carried data), and a mod's
        // `pre_remove_side_effects` (Create's `destroy`) isn't heard.
        use horizon_world::level::flags as f;
        let quiet = f::UPDATE_CLIENTS
            | f::UPDATE_KNOWN_SHAPE
            | f::UPDATE_SUPPRESS_DROPS
            | f::UPDATE_MOVE_BY_PISTON
            | f::UPDATE_SKIP_BLOCK_ENTITY_SIDEEFFECTS;
        let dimension = self.dim.id();
        for &(pos, state) in &taken {
            // A waterlogged block leaves its water, as Create leaves it.
            let left = if self.res.facts().get(state).waterlogged {
                self.pack
                    .assets
                    .registry
                    .default_state("minecraft:water")
                    .unwrap_or(air)
            } else {
                air
            };
            self.native_set_block(dimension, pos, left, quiet);
        }
        for &(pos, state) in &taken {
            let at = horizon_core::position::BlockPos::new(pos[0], pos[1], pos[2]);
            self.with_level(|b, level, ticks| {
                b.neighbour_update(
                    level,
                    ticks,
                    at,
                    b.block(state),
                    mod_api::NeighbourUpdate::Neighbours,
                )
            });
        }
        let _ = self.process_level_events();
        let pivot = DVec3::from_array(assembly.pivot);
        let start = DVec3::new(
            f64::from(anchor[0]),
            f64::from(anchor[1]),
            f64::from(anchor[2]),
        ) + pivot;
        let pose = Pose {
            position: start,
            rotation: DQuat::IDENTITY,
        };
        let mut body = Body::new(
            level.dimension(),
            assembly.kind.clone(),
            anchor,
            pivot,
            blocks,
            pose,
            assembly.data.clone(),
        );
        body.form_dirty = true;
        self.moving_structure_shapes(&mut body);
        let structures = &mut self.moving_structures;
        structures.last += 1;
        let id = structures.last;
        structures.bodies.insert(id, body);
        structures.dirty = true;
        Ok(MovingStructureId::from_raw(id))
    }

    /// `ServerHost::remove_structure`.
    pub(super) fn remove_structure(
        &mut self,
        id: MovingStructureId,
    ) -> Result<Vec<CarriedBlock>, Refused> {
        if !self.is_logical_server() {
            return Err(Refused::Unavailable);
        }
        self.moving_structures_ready();
        let Some(body) = self.moving_structures.bodies.get(&id.raw()) else {
            return Err(Refused::Unknown);
        };
        if body.level != self.dim.key() {
            return Err(Refused::LevelNotActive);
        }
        let blocks = self.structure_blocks(id).ok_or(Refused::Unavailable)?;
        let Some(body) = self.moving_structures.bodies.remove(&id.raw()) else {
            return Err(Refused::Unknown);
        };
        let structures = &mut self.moving_structures;
        structures.vehicles.remove(&id.raw());
        structures.removed.push((id.raw(), body.seen, body.pose));
        structures.dirty = true;
        Ok(blocks)
    }

    /// `ServerHost::restore_structure`.
    pub(super) fn restore_structure(
        &mut self,
        level: LevelRef,
        assembly: &StructureAssembly,
        blocks: &[CarriedBlock],
    ) -> Result<MovingStructureId, Refused> {
        self.native_level_world_result(level)?;
        if level.dimension() != self.dim.key() {
            return Err(Refused::LevelNotActive);
        }
        self.moving_structures_ready();
        if !assembly.pivot.iter().all(|v| v.is_finite()) {
            return Err(Refused::NotFinite);
        }
        let in_level = self
            .moving_structures
            .bodies
            .values()
            .filter(|b| b.level == level.dimension())
            .count();
        if in_level >= MOVING_STRUCTURE_MAX_PER_LEVEL as usize {
            return Err(Refused::LevelFull {
                limit: MOVING_STRUCTURE_MAX_PER_LEVEL,
            });
        }
        if blocks.len() > MOVING_STRUCTURE_MAX_BLOCKS as usize {
            return Err(Refused::TooManyBlocks {
                limit: MOVING_STRUCTURE_MAX_BLOCKS,
            });
        }
        let index = super::api_values::block_state::current().map_err(|_| Refused::Unavailable)?;
        let mut carried = Vec::with_capacity(blocks.len());
        let mut seen = BTreeSet::new();
        for b in blocks {
            if b.pos.iter().any(|v| v.abs() > MOVING_STRUCTURE_MAX_REACH) {
                return Err(Refused::TooFar {
                    limit: MOVING_STRUCTURE_MAX_REACH,
                });
            }
            let Ok(state) = index.to_engine(b.state) else {
                continue;
            };
            if self.res.facts().is_air(state) || !seen.insert(b.pos) {
                continue;
            }
            carried.push(Carried {
                pos: b.pos,
                state,
                nbt: b.nbt.clone(),
            });
        }
        if carried.is_empty() {
            return Err(Refused::Empty);
        }
        let anchor = assembly.anchor;
        let pivot = DVec3::from_array(assembly.pivot);
        let pose = Pose {
            position: DVec3::new(
                f64::from(anchor[0]),
                f64::from(anchor[1]),
                f64::from(anchor[2]),
            ) + pivot,
            rotation: DQuat::IDENTITY,
        };
        let mut body = Body::new(
            level.dimension(),
            assembly.kind.clone(),
            anchor,
            pivot,
            carried,
            pose,
            assembly.data.clone(),
        );
        body.form_dirty = true;
        self.moving_structure_shapes(&mut body);
        let structures = &mut self.moving_structures;
        structures.last += 1;
        let id = structures.last;
        structures.bodies.insert(id, body);
        structures.dirty = true;
        Ok(MovingStructureId::from_raw(id))
    }

    /// `ServerHost::disassemble_structure`.
    pub(super) fn disassemble_structure(
        &mut self,
        id: MovingStructureId,
    ) -> Result<DisassemblyReport, Refused> {
        if !self.is_logical_server() {
            return Err(Refused::Unavailable);
        }
        self.moving_structures_ready();
        let Some(body) = self.moving_structures.bodies.get(&id.raw()) else {
            return Err(Refused::Unknown);
        };
        if body.level != self.dim.key() {
            return Err(Refused::LevelNotActive);
        }
        let q = body.pose.rotation;
        let turns = mod_api::nearest_quarter_turns([q.x, q.y, q.z, q.w]);
        let snapped = mod_api::quarter_turns_quaternion(turns);
        let snapped = DQuat::from_xyzw(snapped[0], snapped[1], snapped[2], snapped[3]);
        // The anchor block's centre, then each block's centre offset from it turned exactly.
        let anchor_centre = body.pose.to_world(body.pivot, DVec3::splat(0.5));
        let anchor = (anchor_centre - DVec3::splat(0.5)).round();
        let anchor = [anchor.x as i32, anchor.y as i32, anchor.z as i32];
        let targets: Vec<([i32; 3], Carried)> = body
            .blocks
            .iter()
            .map(|c| {
                let p = snapped
                    * DVec3::new(
                        f64::from(c.pos[0]),
                        f64::from(c.pos[1]),
                        f64::from(c.pos[2]),
                    );
                let p = p.round();
                (
                    [
                        anchor[0] + p.x as i32,
                        anchor[1] + p.y as i32,
                        anchor[2] + p.z as i32,
                    ],
                    c.clone(),
                )
            })
            .collect();
        let Some(body) = self.moving_structures.bodies.remove(&id.raw()) else {
            return Err(Refused::Unknown);
        };
        // The pose it lands at: the snapped turn, the anchor's centre on its block's.
        let landed = Pose {
            rotation: snapped,
            position: DVec3::new(
                f64::from(anchor[0]),
                f64::from(anchor[1]),
                f64::from(anchor[2]),
            ) + DVec3::splat(0.5)
                - snapped * (DVec3::splat(0.5) - body.pivot),
        };
        self.moving_structures
            .removed
            .push((id.raw(), body.seen, landed));
        self.moving_structures.dirty = true;
        use horizon_world::level::flags as f;
        let dimension = self.dim.id();
        let mut report = DisassemblyReport::new(anchor, turns);
        let mut placed = Vec::new();
        for (pos, carried) in targets {
            let state = self.turned_state(carried.state, pos, turns);
            let inside = self.world.loaded(pos[0], pos[2]) && self.world.shape.contains_y(pos[1]);
            let there = self.world.block(pos[0], pos[1], pos[2]);
            let facts = self.res.facts();
            let air = facts.is_air(there);
            let unbreakable = facts.get(there).hardness == -1.0;
            let at = horizon_core::position::BlockPos::new(pos[0], pos[1], pos[2]);
            // Create's `addBlocksToWorld`: the block there is broken (dropping what it drops) and
            // the carried one placed, unless it can't be broken or the carried block has no
            // collision box where it has one; then the carried block drops where it would go.
            let place = inside
                && (air
                    || !unbreakable
                        && (self.state_collides(state, pos) || !self.state_collides(there, pos)));
            if !place {
                if inside {
                    self.with_level(|_, level, _| level.drop_resources_now(at, state));
                }
                report.dropped += 1;
                continue;
            }
            if !air {
                self.with_level(|b, level, ticks| b.destroy_block(level, ticks, at, true));
            }
            // Create's flags (67): neighbours and their shapes are updated as it lands (farmland
            // under a placed block turns to dirt).
            self.native_set_block(
                dimension,
                pos,
                state,
                f::UPDATE_NEIGHBORS | f::UPDATE_CLIENTS | f::UPDATE_MOVE_BY_PISTON,
            );
            if let Some(mut nbt) = carried.nbt {
                nbt.insert("x".into(), Tag::Int(pos[0]));
                nbt.insert("y".into(), Tag::Int(pos[1]));
                nbt.insert("z".into(), Tag::Int(pos[2]));
                if self.load_block_entity_tag(pos, Tag::Compound(nbt)) {
                    self.block_entity_updated((pos[0], pos[1], pos[2]));
                }
            }
            placed.push((at, state));
            report.placed += 1;
        }
        for (at, state) in placed {
            self.with_level(|b, level, ticks| {
                b.neighbour_update(
                    level,
                    ticks,
                    at,
                    b.block(state),
                    mod_api::NeighbourUpdate::Neighbours,
                )
            });
        }
        let _ = self.process_level_events();
        Ok(report)
    }

    /// `state` turned by `turns` quarter turns about x, then y, then z, as it lands at `pos`:
    /// vanilla's `BlockState.rotate` for y, and the direction, axis and half properties for x and
    /// z (Create's `StructureTransform`). A property value the block doesn't have stays as it was.
    pub(super) fn turned_state(
        &self,
        state: BlockStateId,
        pos: [i32; 3],
        turns: [u8; 3],
    ) -> BlockStateId {
        use horizon_world::worldgen::structure::Rotation;
        let mut state = state;
        for _ in 0..turns[0] {
            state = self.turn_properties(state, 0);
        }
        if !turns[1].is_multiple_of(4)
            && let Some(transforms) = self.state_transforms()
        {
            // A +90 turn about y is vanilla's counterclockwise one (north to west).
            let rotation = match turns[1] % 4 {
                1 => Rotation::Counterclockwise90,
                2 => Rotation::Clockwise180,
                _ => Rotation::Clockwise90,
            };
            state = transforms.rotate_at(state, pos, rotation);
        }
        for _ in 0..turns[2] {
            state = self.turn_properties(state, 2);
        }
        state
    }

    /// One quarter turn of `state`'s direction-like properties about axis 0 (x) or 2 (z).
    fn turn_properties(&self, state: BlockStateId, axis: usize) -> BlockStateId {
        let registry = self.pack.assets.registry;
        let Some(mut s) = registry.state(state).cloned() else {
            return state;
        };
        let keys: Vec<String> = s.properties.keys().cloned().collect();
        for key in keys {
            let value = s.properties[&key].clone();
            let turned = match key.as_str() {
                "facing" | "vertical_direction" | "orientation" => {
                    turn_direction(&value, axis).map(str::to_owned)
                }
                "axis" => Some(
                    match (axis, value.as_str()) {
                        (0, "y") => "z",
                        (0, "z") => "y",
                        (2, "x") => "y",
                        (2, "y") => "x",
                        (_, other) => other,
                    }
                    .to_owned(),
                ),
                _ => None,
            };
            let Some(turned) = turned else {
                continue;
            };
            let before = s.properties.insert(key.clone(), turned);
            if registry.id(&s).is_none() {
                // Not a value this block has (a horizontal facing turned up): kept.
                if let Some(before) = before {
                    s.properties.insert(key, before);
                }
            }
        }
        registry.id(&s).unwrap_or(state)
    }

    /// `ServerHost::set_structure_pose`.
    pub(super) fn set_structure_pose(
        &mut self,
        id: MovingStructureId,
        pose: StructurePose,
    ) -> Result<(), Refused> {
        if !self.is_logical_server() {
            return Err(Refused::Unavailable);
        }
        self.moving_structures_ready();
        let pose = Pose::checked(pose.position, pose.rotation)?;
        let body = self
            .moving_structures
            .bodies
            .get_mut(&id.raw())
            .ok_or(Refused::Unknown)?;
        body.pose = pose;
        self.moving_structures.dirty = true;
        Ok(())
    }

    /// `ServerHost::set_structure_motion`.
    pub(super) fn set_structure_motion(
        &mut self,
        id: MovingStructureId,
        motion: StructureMotion,
    ) -> Result<(), Refused> {
        if !self.is_logical_server() {
            return Err(Refused::Unavailable);
        }
        self.moving_structures_ready();
        let finite = motion
            .velocity
            .iter()
            .chain(&motion.spin_axis)
            .chain([&motion.spin_degrees])
            .all(|v| v.is_finite());
        if !finite {
            return Err(Refused::NotFinite);
        }
        let body = self
            .moving_structures
            .bodies
            .get_mut(&id.raw())
            .ok_or(Refused::Unknown)?;
        body.motion = motion;
        self.moving_structures.dirty = true;
        Ok(())
    }

    /// `ServerHost::set_structure_data`.
    pub(super) fn set_structure_data(
        &mut self,
        id: MovingStructureId,
        data: Compound,
    ) -> Result<(), Refused> {
        if !self.is_logical_server() {
            return Err(Refused::Unavailable);
        }
        self.moving_structures_ready();
        let body = self
            .moving_structures
            .bodies
            .get_mut(&id.raw())
            .ok_or(Refused::Unknown)?;
        body.data = data;
        body.form_dirty = true;
        self.moving_structures.dirty = true;
        Ok(())
    }

    /// `ServerHost::set_structure_vehicle`.
    pub(super) fn set_structure_vehicle(
        &mut self,
        id: MovingStructureId,
        vehicle: Option<mod_api::EntityRef>,
    ) -> Result<(), Refused> {
        if !self.is_logical_server() {
            return Err(Refused::Unavailable);
        }
        self.moving_structures_ready();
        if !self.moving_structures.bodies.contains_key(&id.raw()) {
            return Err(Refused::Unknown);
        }
        match vehicle {
            Some(v) => {
                if self.native_lifecycle.epoch() != Some(v.epoch()) {
                    return Err(Refused::Unknown);
                }
                let old = self.moving_structures.vehicles.insert(id.raw(), v.id());
                if old != Some(v.id())
                    && let Some(body) = self.moving_structures.bodies.get_mut(&id.raw())
                {
                    body.form_dirty = true;
                }
            }
            None => {
                if self.moving_structures.vehicles.remove(&id.raw()).is_some()
                    && let Some(body) = self.moving_structures.bodies.get_mut(&id.raw())
                {
                    body.form_dirty = true;
                }
            }
        }
        Ok(())
    }

    /// Whether a moving structure rides the entity `entity` (`set_structure_vehicle`).
    pub(in crate::game) fn structure_rides(&self, entity: u32) -> bool {
        let s = &self.moving_structures;
        !s.vehicles.is_empty()
            && s.vehicles
                .iter()
                .any(|(id, e)| *e == entity && s.bodies.contains_key(id))
    }

    /// `ServerHost::set_structure_block_entity`.
    pub(super) fn set_structure_block_entity(
        &mut self,
        id: MovingStructureId,
        pos: [i32; 3],
        nbt: Option<Compound>,
    ) -> Result<(), Refused> {
        if !self.is_logical_server() {
            return Err(Refused::Unavailable);
        }
        self.moving_structures_ready();
        let body = self
            .moving_structures
            .bodies
            .get_mut(&id.raw())
            .ok_or(Refused::Unknown)?;
        let block = body
            .blocks
            .iter_mut()
            .find(|b| b.pos == pos)
            .ok_or(Refused::Unknown)?;
        // Clients draw from the data without its items: a change past those sends the form again.
        let drawn = |c: &Option<Compound>| {
            c.clone().map(|mut c| {
                c.remove(&"Items".into());
                c
            })
        };
        if drawn(&block.nbt) != drawn(&nbt) {
            body.form_dirty = true;
        }
        block.nbt = nbt;
        self.moving_structures.dirty = true;
        Ok(())
    }

    /// `ServerHost::set_structure_block`.
    pub(super) fn set_structure_block(
        &mut self,
        id: MovingStructureId,
        block: &CarriedBlock,
    ) -> Result<(), Refused> {
        if !self.is_logical_server() {
            return Err(Refused::Unavailable);
        }
        self.moving_structures_ready();
        let index = super::api_values::block_state::current().map_err(|_| Refused::Unavailable)?;
        let state = index
            .to_engine(block.state)
            .map_err(|_| Refused::Unavailable)?;
        if self.res.facts().is_air(state) {
            return Err(Refused::Empty);
        }
        let mut body = self
            .moving_structures
            .bodies
            .remove(&id.raw())
            .ok_or(Refused::Unknown)?;
        let Some(carried) = body.blocks.iter_mut().find(|b| b.pos == block.pos) else {
            self.moving_structures.bodies.insert(id.raw(), body);
            return Err(Refused::Unknown);
        };
        let state_changed = carried.state != state;
        if state_changed || carried.nbt != block.nbt {
            carried.state = state;
            carried.nbt = block.nbt.clone();
            body.form_dirty = true;
            if state_changed {
                self.moving_structure_shapes(&mut body);
            }
        }
        self.moving_structures.bodies.insert(id.raw(), body);
        self.moving_structures.dirty = true;
        Ok(())
    }

    /// `ServerHost::structure_info`.
    pub(super) fn structure_info(&self, id: MovingStructureId) -> Option<MovingStructureInfo> {
        if !self.is_logical_server() {
            return None;
        }
        self.moving_structures.bodies.get(&id.raw())?.info(id.raw())
    }

    /// `ServerHost::structure_blocks`.
    pub(super) fn structure_blocks(&self, id: MovingStructureId) -> Option<Vec<CarriedBlock>> {
        if !self.is_logical_server() {
            return None;
        }
        let body = self.moving_structures.bodies.get(&id.raw())?;
        let index = super::api_values::block_state::current().ok()?;
        body.blocks
            .iter()
            .map(|c| {
                Some(CarriedBlock::new(
                    c.pos,
                    index.to_api(c.state).ok()?,
                    c.nbt.clone(),
                ))
            })
            .collect()
    }

    /// `ServerHost::level_structures`.
    pub(super) fn level_structures(&self, level: LevelRef) -> Vec<MovingStructureId> {
        if self.native_level_world_result(level).is_err() {
            return Vec::new();
        }
        self.moving_structures
            .in_level(level.dimension(), false)
            .map(|(id, _)| MovingStructureId::from_raw(id))
            .collect()
    }

    /// `ClientHost::client_structures`.
    pub(super) fn client_structures(&self) -> Vec<MovingStructureInfo> {
        if self.remote.is_none() {
            return Vec::new();
        }
        self.moving_structures
            .held
            .iter()
            .filter_map(|(id, b)| {
                let mut info = b.info(*id)?;
                // Seated on a minecart: where the window draws the cart, as the blocks are drawn.
                if let Some(Tag::Int(v)) = b.data.get(&VEHICLE_KEY.into())
                    && let Some(at) = self.cart_drawn_position(*v as u32, 1.0)
                {
                    info.pose.position = at.to_array();
                }
                Some(info)
            })
            .collect()
    }

    /// The server's structures of the level being ticked move by their motion: each tick its
    /// velocity and its spin about the pivot. Then what stands on them is carried along
    /// (`carry_on_moving_structures`).
    pub(in crate::game) fn advance_moving_structures(&mut self) {
        if !self.is_logical_server() {
            return;
        }
        self.moving_structures_ready();
        if self.moving_structures.bodies.is_empty() {
            return;
        }
        let level = self.dim.key();
        for body in self.moving_structures.bodies.values_mut() {
            if body.level != level {
                continue;
            }
            body.standing.clear();
            let m = body.motion;
            let spin = m.spin_degrees != 0.0 && DVec3::from_array(m.spin_axis).length() > 0.0;
            if m.velocity == [0.0; 3] && !spin {
                continue;
            }
            body.pose.position += DVec3::from_array(m.velocity);
            if spin {
                let turn = DQuat::from_axis_angle(
                    DVec3::from_array(m.spin_axis).normalize(),
                    m.spin_degrees.to_radians(),
                );
                body.pose.rotation = (turn * body.pose.rotation).normalize();
            }
            self.moving_structures.dirty = true;
        }
        self.carry_on_moving_structures();
        self.place_attached_entities();
    }

    /// The changes since the last call told to the Horizon clients: a structure to a client
    /// once it tracks the chunk of its pivot or one beside it, its pose each tick it moved, and
    /// its removal when it is gone or the client no longer tracks it.
    pub(in crate::game) fn flush_moving_structures(&mut self) {
        if self.lan.is_none() {
            return;
        }
        let support = self.moving_structure_support();
        let Some(host) = self.lan.as_mut() else {
            return;
        };
        if !(support.is_empty() && host.hub.moving_structure_support.is_empty()) {
            host.hub.moving_structure_support = support;
        }
        let Some(host) = self.lan.as_ref() else {
            return;
        };
        let structures = &mut self.moving_structures;
        if structures.bodies.is_empty() && structures.removed.is_empty() {
            return;
        }
        type Out = (
            Vec<StructureForm>,
            Vec<(u64, PoseForm)>,
            Vec<u64>,
            Vec<RidersForm>,
        );
        let mut outbox: BTreeMap<u32, Out> = BTreeMap::new();
        for (id, seen, landed) in structures.removed.drain(..) {
            for conn in seen {
                let out = outbox.entry(conn).or_default();
                out.1.push((id, landed.form()));
                out.2.push(id);
            }
        }
        let guests: Vec<(u32, &horizon_client::lan::guest::Guest)> =
            host.hub.guests.iter().map(|g| (g.conn, g)).collect();
        let vehicles = &structures.vehicles;
        for (&id, body) in structures.bodies.iter_mut() {
            let Some(dimension) = mod_api::__private::dimension_id(body.level) else {
                continue;
            };
            let cx = (body.pose.position.x.floor() as i32) >> 4;
            let cz = (body.pose.position.z.floor() as i32) >> 4;
            let moved = body.pose != body.shown;
            let form_dirty = std::mem::take(&mut body.form_dirty);
            let attached_dirty = std::mem::take(&mut body.attached_dirty);
            // Who stands on it goes out each tick it moves with someone on it, and once more
            // when the last got off.
            let standing_now = !body.standing.is_empty();
            let standing_changed = standing_now || body.standing_told;
            body.standing_told = standing_now;
            let riders = |body: &Body| RidersForm {
                id,
                attached: body
                    .attached
                    .iter()
                    .filter_map(|a| Some((a.entity?, a.local.to_array())))
                    .collect(),
                standing: body
                    .standing
                    .iter()
                    .map(|(e, l)| (*e, l.to_array()))
                    .collect(),
            };
            body.seen
                .retain(|conn| guests.iter().any(|(c, _)| c == conn));
            for &(conn, g) in &guests {
                let near = (-SEND_RADIUS_CHUNKS..=SEND_RADIUS_CHUNKS).any(|dx| {
                    (-SEND_RADIUS_CHUNKS..=SEND_RADIUS_CHUNKS)
                        .any(|dz| g.tracks_chunk(dimension, (cx + dx, cz + dz)))
                });
                let told = body.seen.contains(&conn);
                let out = outbox.entry(conn).or_default();
                if near && (!told || form_dirty) {
                    if let Some(mut form) = body.form(id) {
                        // The entity it rides, for the client to draw it where it draws that
                        // entity (a minecart's drawn position lags its server one).
                        if let (Some(v), Tag::Compound(data)) = (vehicles.get(&id), &mut form.data)
                        {
                            data.insert(VEHICLE_KEY.into(), Tag::Int(*v as i32));
                        }
                        out.0.push(form);
                        body.seen.insert(conn);
                        if !body.attached.is_empty() || standing_now {
                            out.3.push(riders(body));
                        }
                    }
                } else if near && (moved || attached_dirty || standing_changed) {
                    if moved {
                        out.1.push((id, body.pose.form()));
                    }
                    if attached_dirty || standing_changed {
                        out.3.push(riders(body));
                    }
                } else if !near && told {
                    out.2.push(id);
                    body.seen.remove(&conn);
                }
            }
            body.shown = body.pose;
        }
        for (conn, (adds, poses, removes, riders)) in outbox {
            let Some((_, g)) = guests.iter().find(|(c, _)| *c == conn) else {
                continue;
            };
            for chunk in adds.chunks(16) {
                g.send_structure_sync(&Message::Add(chunk.to_vec()));
            }
            for chunk in poses.chunks(horizon_protocol::structure_sync::MAX_STRUCTURES) {
                g.send_structure_sync(&Message::Pose(chunk.to_vec()));
            }
            for chunk in riders.chunks(16) {
                g.send_structure_sync(&Message::Riders(chunk.to_vec()));
            }
            for chunk in removes.chunks(horizon_protocol::structure_sync::MAX_STRUCTURES) {
                g.send_structure_sync(&Message::Remove(chunk.to_vec()));
            }
        }
    }

    /// A `horizon:structure_sync` payload the server sent the window.
    pub(in crate::game) fn remote_structure_sync(&mut self, data: &[u8]) {
        let message = match horizon_protocol::structure_sync::decode(data) {
            Ok(message) => message,
            Err(e) => {
                log::debug!("Horizon: a bad structure sync: {e}");
                return;
            }
        };
        match message {
            Message::Add(forms) => {
                for f in forms {
                    self.hold_moving_structure(f);
                }
            }
            Message::Pose(poses) => {
                for (id, p) in poses {
                    let Ok(pose) = Pose::checked(p.position, p.rotation) else {
                        continue;
                    };
                    if let Some(body) = self.moving_structures.held.get_mut(&id) {
                        body.pending.push_back(pose);
                    }
                }
            }
            Message::Riders(forms) => {
                let list = |v: Vec<(u32, [f64; 3])>| -> Vec<(u32, DVec3)> {
                    v.into_iter()
                        .filter(|(_, l)| l.iter().all(|c| c.is_finite()))
                        .map(|(e, l)| (e, DVec3::from_array(l)))
                        .collect()
                };
                for f in forms {
                    let Some(body) = self.moving_structures.held.get_mut(&f.id) else {
                        continue;
                    };
                    body.attached = list(f.attached)
                        .into_iter()
                        .map(|(entity, local)| Attached {
                            entity: Some(entity),
                            uuid: None,
                            local,
                        })
                        .collect();
                    let standing = list(f.standing);
                    // Taken with the pose it came with, at the next client tick; one for a
                    // structure that isn't moving applies now.
                    if body.pending.is_empty() {
                        body.standing = standing;
                    } else {
                        body.next_standing = Some(standing);
                    }
                }
            }
            Message::Remove(ids) => {
                for id in ids {
                    if let Some(mut body) = self.moving_structures.held.remove(&id) {
                        // Where the server left it (the pose sent with its removal).
                        if let Some(last) = body.pending.drain(..).next_back() {
                            body.pose = last;
                            body.shown = last;
                        }
                        self.moving_structures.leaving.push(body);
                    }
                }
            }
        }
    }

    fn hold_moving_structure(&mut self, f: StructureForm) {
        let Ok(pose) = Pose::checked(f.pose.position, f.pose.rotation) else {
            return;
        };
        if !f.pivot.iter().all(|v| v.is_finite()) {
            return;
        }
        let registry = self.pack.assets.registry;
        let mut carried_nbt: BTreeMap<u32, Compound> = f
            .block_entities
            .into_iter()
            .filter_map(|(i, tag)| match tag {
                Tag::Compound(c) => Some((i, c)),
                _ => None,
            })
            .collect();
        let blocks: Vec<Carried> = f
            .blocks
            .iter()
            .enumerate()
            .filter(|(_, (_, state))| registry.state(BlockStateId(*state)).is_some())
            .map(|(i, &(pos, state))| Carried {
                pos,
                state: BlockStateId(state),
                nbt: carried_nbt.remove(&(i as u32)),
            })
            .collect();
        if blocks.is_empty() {
            return;
        }
        let data = match f.data {
            Tag::Compound(c) => c,
            _ => Compound::new(),
        };
        let mut body = Body::new(
            mod_api::__private::dimension_key(&f.level),
            f.kind,
            f.origin,
            DVec3::from_array(f.pivot),
            blocks,
            pose,
            data,
        );
        // A structure already held keeps where it was drawn from, so a resent form doesn't jump.
        if let Some(old) = self.moving_structures.held.get(&f.id) {
            body.shown = old.pose;
            body.carried = old.carried;
            body.attached = old.attached.clone();
            body.standing = old.standing.clone();
        }
        self.moving_structure_shapes(&mut body);
        self.moving_structures.held.insert(f.id, body);
    }
}

#[cfg(test)]
mod tests {
    use super::turn_direction;
    use horizon_core::nbt::Tag;

    #[test]
    fn quarter_turns_take_directions_round_their_axis() {
        // About x, counterclockwise from +x: up goes south, north goes up.
        assert_eq!(turn_direction("up", 0), Some("south"));
        assert_eq!(turn_direction("north", 0), Some("up"));
        assert_eq!(turn_direction("east", 0), Some("east"));
        // About z: east goes up, up goes west.
        assert_eq!(turn_direction("east", 2), Some("up"));
        assert_eq!(turn_direction("up", 2), Some("west"));
        assert_eq!(turn_direction("north", 2), Some("north"));
        assert_eq!(turn_direction("x", 2), None);
    }

    /// Create's `removeBlocksFromWorld` takes the block entity away before the block: a carried
    /// chest spills nothing, carries its items, and disassembly puts them back.
    #[test]
    #[ignore = "daily"]
    fn a_carried_chest_takes_its_items_and_drops_none() {
        crate::game::native_entity_refs::tests::with_game(|game| {
            game.build_registries();
            game.set_allow_commands(true);
            // A server's level: mod writes reach it (`native_set_block`).
            game.options.dedicated = Some(Vec::new());
            game.world.chunks.insert(
                (0, 0),
                std::sync::Arc::new(horizon_client::chunk::Chunk::empty(0, 0)),
            );
            assert!(game.run_command(
                "setblock 1 64 0 minecraft:chest{Items:[{Slot:0b,id:\"minecraft:diamond\",count:5}]}"
            ));
            let level = game.level(game.dim.id()).unwrap();
            let items = |game: &mut super::Game<'_>| {
                let entity = game.block_entity(level, [1, 64, 0])?;
                let data = game.block_entity_data(entity)?;
                data.get(&"Items".into()).cloned()
            };
            let before = items(game);
            assert!(
                matches!(&before, Some(Tag::List(l)) if l.len() == 1),
                "{before:?}"
            );
            let dropped = game.dropped.len();
            let assembly = mod_api::StructureAssembly::new([1, 64, 0], vec![[1, 64, 0]], [0.5; 3]);
            let id = game.assemble_structure(level, &assembly).unwrap();
            assert!(game.res.facts().is_air(game.world.block(1, 64, 0)));
            assert_eq!(game.dropped.len(), dropped, "the chest spilled its items");
            let carried = game.structure_blocks(id).unwrap();
            let held = carried[0].nbt.as_ref().and_then(|c| c.get(&"Items".into()));
            assert!(
                matches!(held, Some(Tag::List(l)) if l.len() == 1),
                "{held:?}"
            );
            game.disassemble_structure(id).unwrap();
            assert_eq!(items(game), before);
            assert_eq!(game.dropped.len(), dropped);
        });
    }
}
