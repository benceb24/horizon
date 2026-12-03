//! Moving structures drawn on the client (Create's `ContraptionRenderInfo`): each structure's
//! blocks are meshed once from their baked models, with the faces between two of its solid
//! blocks left out, and the mesh is turned and moved to the structure's pose each frame,
//! between the last tick's pose and this tick's. Each block takes the level's light where it is
//! now, so a structure lights up as it moves into the sun and darkens in a tunnel.
//!
//! Carried block entities are drawn too, as Create's `ClientContraption` draws its
//! `renderedBlockEntities` in the contraption's frame: vanilla block-entity models (chests, sign
//! text, beds...) are meshed with the blocks; mod block entities are drawn by their mod each frame
//! (`native_block_entity_submit`) from the data the server sent, with
//! [`STRUCTURE_KEY`] added so the mod knows it draws on a moving structure.
use super::Game;
use super::native_moving_structures::Body;
use glam::{DVec3, Mat4, Vec3};
use horizon_client::mesher::Vertex;

/// The key a carried mod block entity's data has while its mod draws it on a moving structure:
/// the structure's id (a long).
pub(crate) const STRUCTURE_KEY: &str = "HorizonCarriedBy";

/// A structure's blocks, meshed in local coordinates about the pivot.
pub(crate) struct Mesh {
    /// The resource generation it was built with: a resource reload builds it again.
    generation: u64,
    vertices: Vec<Vertex>,
    /// Each block's vertices (`start..end`) and its local centre, for its light.
    blocks: Vec<(usize, usize, DVec3)>,
    /// The carried mod block entities, drawn by their mods each frame.
    mods: Vec<CarriedEntity>,
}

/// A carried mod block entity: its block's local corner and state, where it was in the level,
/// its data, and what its mod drew if it kept it.
struct CarriedEntity {
    corner: [i32; 3],
    state: horizon_world::registry::BlockStateId,
    pos: [i32; 3],
    entity: horizon_client::containers::ModBlockEntity,
    kept: std::cell::RefCell<Option<super::native_block_entity_draw::StructureEntityDraw>>,
}

fn opposite(d: horizon_assets::model::Direction) -> [i32; 3] {
    use horizon_assets::model::Direction as D;
    match d {
        D::Down => [0, -1, 0],
        D::Up => [0, 1, 0],
        D::North => [0, 0, -1],
        D::South => [0, 0, 1],
        D::West => [-1, 0, 0],
        D::East => [1, 0, 0],
    }
}

impl Game<'_> {
    fn moving_structure_mesh(&self, id: u64, body: &Body) -> Mesh {
        use std::collections::HashSet;
        let facts = self.res.facts();
        let solid: HashSet<[i32; 3]> = body
            .blocks
            .iter()
            .filter(|b| facts.get(b.state).solid_render)
            .map(|b| b.pos)
            .collect();
        let grass = self.pack.item_renderer.grass_color(0.5, 1.0) as u32;
        let tables = &self.pack.context.tables;
        let mut vertices = Vec::new();
        let mut blocks = Vec::with_capacity(body.blocks.len());
        let mut mods = Vec::new();
        let pivot = body.pivot.as_vec3();
        // The carried block entities, read as the client reads a block entity's data.
        let mut signs = std::collections::HashMap::new();
        for b in &body.blocks {
            let Some(nbt) = &b.nbt else {
                continue;
            };
            let pos = [
                body.origin[0] + b.pos[0],
                body.origin[1] + b.pos[1],
                body.origin[2] + b.pos[2],
            ];
            let mut tag = nbt.clone();
            tag.insert("x".into(), horizon_core::nbt::Tag::Int(pos[0]));
            tag.insert("y".into(), horizon_core::nbt::Tag::Int(pos[1]));
            tag.insert("z".into(), horizon_core::nbt::Tag::Int(pos[2]));
            match horizon_client::save::decode_block_entity(&horizon_core::nbt::Tag::Compound(tag))
            {
                Some((_, horizon_client::containers::BlockEntity::Mod(mut entity))) => {
                    entity.nbt.insert(
                        STRUCTURE_KEY.into(),
                        horizon_core::nbt::Tag::Long(id as i64),
                    );
                    mods.push(CarriedEntity {
                        corner: b.pos,
                        state: b.state,
                        pos,
                        entity: *entity,
                        kept: std::cell::RefCell::new(None),
                    });
                }
                Some((_, horizon_client::containers::BlockEntity::Sign(sign))) => {
                    signs.insert(pos, sign);
                }
                _ => {}
            }
        }
        let renderer = self.res.block_entity_render();
        for b in &body.blocks {
            let start = vertices.len();
            let corner = Vec3::new(b.pos[0] as f32, b.pos[1] as f32, b.pos[2] as f32);
            let m = Mat4::from_translation(corner - pivot);
            let seed = horizon_core::random::position_seed(horizon_core::position::BlockPos::new(
                body.origin[0] + b.pos[0],
                body.origin[1] + b.pos[1],
                body.origin[2] + b.pos[2],
            ));
            if let Ok(models) = self.pack.render.model_catalog.collect_seeded(b.state, seed) {
                let faces = models.into_iter().flat_map(|(_, model)| {
                    model.faces.iter().filter_map(|face| {
                        if let Some(cull) = face.quad.cull {
                            let d = opposite(cull);
                            let next = [b.pos[0] + d[0], b.pos[1] + d[1], b.pos[2] + d[2]];
                            if solid.contains(&next) {
                                return None;
                            }
                        }
                        let sprite = self
                            .pack
                            .layer_names
                            .get(&face.layer)
                            .and_then(|name| self.gui.atlas.sprites.get(name))?;
                        let [block, sky] = face.quad.light;
                        let packed = (sky.min(15) << 4) | block.min(15);
                        Some((
                            super::minecarts::PreparedModelFace::new(&face.quad, *sprite),
                            horizon_client::block_entity_render::vertex_light(packed),
                        ))
                    })
                });
                let state = b.state;
                super::minecarts::emit_model_faces(
                    faces,
                    m,
                    true,
                    |index| tables.default_tint(state, index, grass),
                    &mut vertices,
                );
            }
            if renderer.renders(b.state.0) {
                let pos = [
                    body.origin[0] + b.pos[0],
                    body.origin[1] + b.pos[1],
                    body.origin[2] + b.pos[2],
                ];
                self.carried_block_entity_model(&signs, pos, b.state, m, &mut vertices);
            }
            let centre = DVec3::new(
                f64::from(b.pos[0]) + 0.5,
                f64::from(b.pos[1]) + 0.5,
                f64::from(b.pos[2]) + 0.5,
            );
            blocks.push((start, vertices.len(), centre));
        }
        Mesh {
            generation: self.pack.render.generation,
            vertices,
            blocks,
            mods,
        }
    }

    /// A carried block's block-entity model (`BlockEntityRenderer`) under `m`, unlit (the
    /// structure lights it where it is), its lid shut and its animations at rest.
    fn carried_block_entity_model(
        &self,
        signs: &std::collections::HashMap<[i32; 3], horizon_client::signs::SignData>,
        pos: [i32; 3],
        state: horizon_world::registry::BlockStateId,
        m: Mat4,
        out: &mut Vec<Vertex>,
    ) {
        let scene = horizon_client::block_entity_render::Scene {
            camera: DVec3::ZERO,
            spyglass_outline: false,
            orientation: glam::Quat::IDENTITY,
            anim: &|_, _| horizon_client::block_entity_render::BlockAnim::default(),
            texts: None,
            partial: 0.0,
            game_time: self.world.game_time,
            max_y: self.world.shape.max_y() - 1,
            world: &self.world,
            sprites: &self.gui.atlas.sprites,
            emissive: &self.gui.atlas.emissive,
            translucent_sprites: &self.gui.atlas.translucent,
            atlas_revision: self.gui.atlas.revision,
            nether: self.nether_lighting(),
            lid: &|_: [i32; 3]| 0.0,
            sign: &|p| signs.get(&p),
            sign_revision: None,
            banner: &|_, _| {},
            skull: &|_| None,
            glyph: &|c| self.gui.atlas.glyph_cell(c),
            glyphs: self.gui.atlas.font.epoch(),
            font: Some(&self.gui.atlas.font),
            dynamic_visible: None,
        };
        self.res
            .block_entity_render()
            .render_block(&scene, pos, state.0, m, 0, out);
    }

    /// The window's moving structures, at the pose `alpha` of the way through the tick, moved
    /// to the camera at `camera`, onto `out`.
    pub(in crate::game) fn moving_structure_geometry(
        &self,
        camera: DVec3,
        alpha: f64,
        out: &mut Vec<Vertex>,
    ) {
        let structures = &self.moving_structures;
        if structures.held.is_empty() {
            return;
        }
        let generation = self.pack.render.generation;
        for (id, body) in structures.in_level(self.dim.key(), true) {
            let mut pose = body.shown.lerp(body.pose, alpha.clamp(0.0, 1.0));
            // Seated on a minecart: where the cart is drawn (its client lerp lags the server).
            if let Some(horizon_core::nbt::Tag::Int(v)) = body
                .data
                .get(&super::native_moving_structures::VEHICLE_KEY.into())
                && let Some(at) = self.cart_drawn_position(*v as u32, alpha)
            {
                pose.position = at;
            }
            {
                let mut mesh = body.mesh.borrow_mut();
                if mesh.as_ref().is_none_or(|m| m.generation != generation) {
                    *mesh = Some(self.moving_structure_mesh(id, body));
                }
            }
            let mesh = body.mesh.borrow();
            let Some(mesh) = mesh.as_ref() else {
                continue;
            };
            // In f64 about the camera, then f32: a structure far from the origin keeps its
            // precision.
            let m = Mat4::from_translation((pose.position - camera).as_vec3())
                * Mat4::from_quat(pose.rotation.as_quat());
            out.reserve(mesh.vertices.len());
            for &(start, end, centre) in &mesh.blocks {
                let at = pose.to_world(body.pivot, centre);
                let world = self.world.light(
                    at.x.floor() as i32,
                    at.y.floor() as i32,
                    at.z.floor() as i32,
                );
                let light = horizon_client::block_entity_render::vertex_light(world);
                for v in &mesh.vertices[start..end] {
                    let mut v = *v;
                    v.pos = m.transform_point3(Vec3::from_array(v.pos)).to_array();
                    if v.normal[3] != 0 {
                        let n = Vec3::new(
                            f32::from(v.normal[0]),
                            f32::from(v.normal[1]),
                            f32::from(v.normal[2]),
                        );
                        let n = m.transform_vector3(n);
                        v.normal = [
                            n.x.round().clamp(-127.0, 127.0) as i8,
                            n.y.round().clamp(-127.0, 127.0) as i8,
                            n.z.round().clamp(-127.0, 127.0) as i8,
                            v.normal[3],
                        ];
                    }
                    // The level's light, or the face's own where it glows brighter.
                    let sky = (light & 0xff).max(v.light & 0xff);
                    let block = (light & 0xff00).max(v.light & 0xff00);
                    v.light = sky | block;
                    out.push(v);
                }
            }
            // The carried mod block entities, drawn by their mods in their blocks' frames.
            for carried in &mesh.mods {
                let corner = DVec3::new(
                    f64::from(carried.corner[0]),
                    f64::from(carried.corner[1]),
                    f64::from(carried.corner[2]),
                );
                let at = pose.to_world(body.pivot, corner + 0.5);
                let world = self.world.light(
                    at.x.floor() as i32,
                    at.y.floor() as i32,
                    at.z.floor() as i32,
                );
                let light = horizon_client::block_entity_render::vertex_light(world);
                let block = m * Mat4::from_translation((corner - body.pivot).as_vec3());
                let mut kept = carried.kept.borrow_mut();
                let drawn = match kept.take() {
                    Some(k) => k,
                    None => self.structure_block_entity_vertices(
                        carried.pos,
                        carried.state,
                        &carried.entity,
                        0,
                        alpha as f32,
                    ),
                };
                let mut vertices = Vec::new();
                drawn.placed(self.animation_time(), &mut vertices);
                if drawn.kept {
                    *kept = Some(drawn);
                }
                out.reserve(vertices.len());
                for mut v in vertices {
                    super::native_block_entity_draw::transform_vertex(&mut v, block);
                    let sky = (light & 0xff).max(v.light & 0xff);
                    let lit = (light & 0xff00).max(v.light & 0xff00);
                    v.light = sky | lit;
                    out.push(v);
                }
            }
        }
    }
}
