//! Drawing a playing scene (`PonderScene.renderScene`) in one layered engine draw: its world
//! sections as posed sections, its outlines and specks as overlays tested against the blocks,
//! its loose items lying in the scene, on the scene's own clock. Item crumbs stay GUI items
//! over it.

use std::collections::{HashMap, HashSet};

use mod_api::{
    BlockState, ClientHost, DrawContext, GuiEntity, HostBlockStates, Identifier, Scene, SceneBlock, SceneBlockEntity,
    SceneClock, SceneDepth, SceneEntity, SceneItem, SceneLayers, SceneOverlay, SceneSection, SceneView,
};

use mod_api::item::containers::ModBlockEntityFields;

use super::scene::{IDENTITY, Play, Shape};
use super::selection::{V3, vlerp};
use super::sim::{EntityKind, ParrotPose, ParticleKind};

/// The camera: Ponder's `SceneTransform` as the engine's `SceneView`, in a box.
#[derive(Clone, Copy, Debug)]
pub struct View {
    /// x0, y0, x1, y1.
    pub rect: [f32; 4],
    pub center: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub scale: f32,
}

impl View {
    /// `SceneTransform.apply`: 30 pixels a block times the scene's scale, turned 35 degrees
    /// down and 145 about the vertical (plus the scene's own turns and the player's drag).
    pub fn of(play: &Play, partial: f32, rect: [f32; 4], drag_yaw: f32, drag_pitch: f32) -> View {
        let s = &play.script;
        let rot = play.prev_rot_y + (play.rot_y - play.prev_rot_y) * partial;
        let half = s.base_size as f32 / 2.0;
        View {
            rect,
            center: [half + s.base_x as f32, 1.0 - s.y_offset, half + s.base_z as f32],
            yaw: 145.0 + rot + drag_yaw - 180.0,
            pitch: (35.0 + drag_pitch).clamp(-89.0, 89.0),
            scale: 30.0 * s.scale,
        }
    }

    pub fn scene_view(&self) -> SceneView {
        SceneView::new(self.center, self.yaw, self.pitch, self.scale)
    }

    /// Into view space: turned and tilted, before the scale and the flip.
    fn view_space(&self, p: V3) -> [f32; 3] {
        let v = [p[0] as f32 - self.center[0], p[1] as f32 - self.center[1], p[2] as f32 - self.center[2]];
        let (sy, cy) = self.yaw.to_radians().sin_cos();
        let x = v[0] * cy + v[2] * sy;
        let z = -v[0] * sy + v[2] * cy;
        let (sp, cp) = (-self.pitch).to_radians().sin_cos();
        let y = v[1] * cp - z * sp;
        let z2 = v[1] * sp + z * cp;
        [x, y, z2]
    }

    /// `sceneToScreen`: a scene point's GUI position (the engine's `scene_matrix`).
    pub fn project(&self, p: V3) -> [f32; 2] {
        let v = self.view_space(p);
        let mid = [(self.rect[0] + self.rect[2]) / 2.0, (self.rect[1] + self.rect[3]) / 2.0];
        [mid[0] - v[0] * self.scale, mid[1] - v[1] * self.scale]
    }

    /// Unit vectors in the scene that run across and up the screen.
    fn billboard_axes(&self) -> ([f32; 3], [f32; 3]) {
        let inv = |v: [f32; 3]| {
            // Undo Rx(-pitch), then Ry(yaw).
            let (sp, cp) = self.pitch.to_radians().sin_cos();
            let y = v[1] * cp - v[2] * sp;
            let z = v[1] * sp + v[2] * cp;
            let (sy, cy) = (-self.yaw).to_radians().sin_cos();
            [v[0] * cy + z * sy, y, -v[0] * sy + z * cy]
        };
        (inv([1.0, 0.0, 0.0]), inv([0.0, 1.0, 0.0]))
    }
}

/// Resolved block states, kept across frames.
#[derive(Default)]
pub struct States {
    map: HashMap<String, Option<BlockState>>,
    entities: HashMap<BlockState, Option<Identifier>>,
}

impl States {
    pub fn get(&mut self, host: &dyn ClientHost, s: &str) -> Option<BlockState> {
        if let Some(v) = self.map.get(s) {
            return *v;
        }
        let v = super::level::state_id(host, &crate::schematics::core::template::State::parse(s));
        self.map.insert(s.to_string(), v);
        v
    }

    fn entity(&mut self, host: &dyn ClientHost, state: BlockState) -> Option<Identifier> {
        self.entities
            .entry(state)
            .or_insert_with(|| host.block_states().block_entity_type(state).and_then(|t| Identifier::parse(t.as_str()).ok()))
            .clone()
    }
}

/// ZYX Euler degrees (`Rz * Ry * Rx`, the engine's order) of a rotation matrix.
fn euler_zyx(m: [[f64; 3]; 3]) -> [f32; 3] {
    let y = (-m[2][0]).clamp(-1.0, 1.0).asin();
    let (x, z) = if m[2][0].abs() < 0.999_999 {
        (m[2][1].atan2(m[2][2]), m[1][0].atan2(m[0][0]))
    } else {
        ((-m[1][2]).atan2(m[1][1]), 0.0)
    };
    [x.to_degrees() as f32, y.to_degrees() as f32, z.to_degrees() as f32]
}

/// Draws the scene's blocks, entities, outlines and specks into `view.rect`.
pub fn draw_world(host: &dyn ClientHost, draw: &mut dyn DrawContext, play: &Play, view: &View, states: &mut States, partial: f32) {
    let mut blocks: Vec<SceneBlock> = Vec::new();
    let mut sections: Vec<SceneSection> = Vec::new();
    let mut taken: HashSet<[i32; 3]> = HashSet::new();
    for s in play.sections.values() {
        if !s.visible || s.selection.is_empty() {
            continue;
        }
        let first = blocks.len() as u32;
        let fade = s.prev_fade + (s.fade - s.prev_fade) * partial;
        let light = if fade < 1.0 { Some((5.0 + fade.clamp(0.0, 1.0) * 10.0) as u8) } else { None };
        for pos in s.selection.iter() {
            if !taken.insert(pos) {
                continue;
            }
            let Some(b) = play.level.get(pos) else { continue };
            let Some(state) = states.get(host, &b.state.to_command()) else { continue };
            // Some of the port's blocks (the belt) make their block entity when placed rather than
            // through the block's type, so the scene file's own `id` is the fallback.
            let saved_id = || {
                b.nbt.as_ref().and_then(|n| match n.get(&"id".into()) {
                    Some(mod_api::Tag::String(s)) => Identifier::parse(&s.to_string_lossy()).ok(),
                    _ => None,
                })
            };
            let entity = states.entity(host, state).or_else(saved_id).map(|id| {
                let mut nbt = b.nbt.clone().unwrap_or_default();
                super::sim::apply_clocks(play, &mut nbt, pos);
                SceneBlockEntity::new(id, ModBlockEntityFields { nbt, items: Vec::new(), data: Vec::new() })
            });
            let mut sb = SceneBlock::new(pos, state, entity);
            if let Some(l) = light {
                sb = sb.with_light(l, l);
            }
            blocks.push(sb);
        }
        let count = blocks.len() as u32 - first;
        if count == 0 {
            continue;
        }
        let (m, t) = s.pose(partial);
        if m == IDENTITY && t == [0.0; 3] {
            continue;
        }
        let rotation = if m == IDENTITY { [0.0; 3] } else { euler_zyx(m) };
        sections.push(SceneSection::new(first, count, [t[0] as f32, t[1] as f32, t[2] as f32], rotation, [0.0; 3]));
    }
    if blocks.len() > mod_api::SCENE_MAX_BLOCKS {
        blocks.truncate(mod_api::SCENE_MAX_BLOCKS);
        sections.retain(|s| (s.first + s.count) as usize <= mod_api::SCENE_MAX_BLOCKS);
    }

    let mut entities = Vec::new();
    for e in play.entities.values() {
        let pos = vlerp(partial as f64, e.prev, e.pos);
        match &e.kind {
            EntityKind::Mob { id, yaw, data } => {
                entities.push(SceneEntity::new(GuiEntity::with_data(id.clone(), data.clone()), pos).turned(*yaw, *yaw, 0.0));
            }
            EntityKind::Parrot { pose, .. } => {
                let look = match pose {
                    ParrotPose::FacePointOfInterest | ParrotPose::Flappy | ParrotPose::Dance => {
                        vlerp(partial as f64, play.prev_poi, play.poi)
                    }
                    ParrotPose::FaceCursor => [view.center[0] as f64, pos[1], view.center[2] as f64 - 4.0],
                };
                let dx = look[0] - pos[0];
                let dz = look[2] - pos[2];
                let yaw = (-dx.atan2(dz).to_degrees()) as f32;
                entities.push(SceneEntity::new(GuiEntity::kind("minecraft:parrot"), pos).turned(yaw, yaw, 0.0));
            }
            EntityKind::Item { .. } => {}
        }
    }
    entities.truncate(mod_api::SCENE_MAX_ENTITIES);
    // The scene world's clock: block entities (kinetic parts, presses, mixers) draw on it, so
    // they stop while the scene is paused and start over with it.
    let scene = Scene::new(blocks)
        .with_entities(entities)
        .with_clock(SceneClock::new(1, play.time, partial).animate_blocks(false));

    // Loose items (`ItemEntityRenderer`): bobbing and spinning with their age.
    let mut items = Vec::new();
    for e in play.entities.values() {
        if let EntityKind::Item { stack, age } = &e.kind {
            let pos = vlerp(partial as f64, e.prev, e.pos);
            let t = *age as f32 + partial;
            let bob = (t / 10.0).sin() * 0.1 + 0.1;
            let yaw = (t / 20.0).to_degrees();
            items.push(SceneItem::new(stack.clone(), [pos[0] as f32, pos[1] as f32 + 0.125 + bob, pos[2] as f32], yaw));
        }
    }
    items.truncate(mod_api::SCENE_MAX_ITEMS);

    let layers = SceneLayers::new()
        .with_sections(sections)
        .with_overlays(overlays(play, view, partial))
        .with_items(items)
        .with_entity_clock(true)
        .with_kept_particles(true);
    let _ = draw.draw_scene_layered(view.rect, &scene, view.scene_view(), &layers);

    // Item crumbs, as small GUI items where they are.
    for p in &play.particles {
        if let ParticleKind::Item(stack) = &p.kind {
            let at = view.project(vlerp(partial as f64, p.prev, p.pos));
            let size = (0.15 * view.scale).max(3.0);
            draw.item_stack(stack, [at[0] - size / 2.0, at[1] - size / 2.0], size);
        }
    }
}

fn overlays(play: &Play, view: &View, partial: f32) -> Vec<SceneOverlay> {
    let mut out = Vec::new();
    let f = |v: V3| [v[0] as f32, v[1] as f32, v[2] as f32];
    for o in play.outlines.values() {
        let alpha = o.alpha(partial);
        if alpha <= 0.0 {
            continue;
        }
        let argb = with_alpha(o.argb, alpha);
        let w = (o.width * view.scale).max(1.0);
        match &o.shape {
            Shape::Box { from, to, prev_from, prev_to } => {
                let lo = vlerp(partial as f64, *prev_from, *from);
                let hi = vlerp(partial as f64, *prev_to, *to);
                for (a, b) in box_edges(lo, hi) {
                    out.push(SceneOverlay::line(f(a), f(b), w, argb, SceneDepth::Tested));
                }
            }
            Shape::Edges(edges) => {
                for (a, b) in edges {
                    out.push(SceneOverlay::line(f(*a), f(*b), w, argb, SceneDepth::Tested));
                }
            }
            Shape::Line(a, b) => out.push(SceneOverlay::line(f(*a), f(*b), w, argb, SceneDepth::Tested)),
        }
    }
    let (right, up) = view.billboard_axes();
    for p in &play.particles {
        let (argb, size) = match &p.kind {
            ParticleKind::Dust { argb, size } => (*argb, *size),
            ParticleKind::Orbit { argb, .. } => (*argb, 0.08),
            ParticleKind::Item(_) => continue,
        };
        let life = 1.0 - (p.age as f32 + partial) / p.life.max(1) as f32;
        let s = size * (0.5 + 0.5 * life.clamp(0.0, 1.0));
        let c = f(vlerp(partial as f64, p.prev, p.pos));
        let corner = |a: f32, b: f32| [c[0] + (right[0] * a + up[0] * b) * s, c[1] + (right[1] * a + up[1] * b) * s, c[2] + (right[2] * a + up[2] * b) * s];
        out.push(SceneOverlay::quad([corner(-1.0, -1.0), corner(1.0, -1.0), corner(1.0, 1.0), corner(-1.0, 1.0)], argb, SceneDepth::Tested));
    }
    out.truncate(mod_api::SCENE_MAX_OVERLAYS);
    out
}

pub fn with_alpha(argb: u32, alpha: f32) -> u32 {
    let a = ((argb >> 24) as f32 * alpha.clamp(0.0, 1.0)) as u32;
    (a << 24) | (argb & 0x00FF_FFFF)
}

fn box_edges(lo: V3, hi: V3) -> Vec<(V3, V3)> {
    let c = |x: bool, y: bool, z: bool| [if x { hi[0] } else { lo[0] }, if y { hi[1] } else { lo[1] }, if z { hi[2] } else { lo[2] }];
    let mut e = Vec::with_capacity(12);
    for a in [false, true] {
        for b in [false, true] {
            e.push((c(false, a, b), c(true, a, b)));
            e.push((c(a, false, b), c(a, true, b)));
            e.push((c(a, b, false), c(a, b, true)));
        }
    }
    e
}
