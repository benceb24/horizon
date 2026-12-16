//! Holding a schematic (`SchematicHandler`, `SchematicTransformation`, the tools,
//! `ToolSelectionScreen`, `SchematicHotbarSlotOverlay`).
//!
//! The hologram draws each block's models (`RenderAssets::block_state_models`) where the
//! placement puts them, as Create's `SchematicRenderer` does: in the blocks' own layers, solid
//! blocks solid and translucent ones (glass) see-through (`draw_model_ghosts`, untinted), full
//! bright. Only a block without any model shows as see-through faces in its map colour. It
//! follows the placement (anchor, rotation, mirror) the print will use, so what shows is what
//! prints; the move eases in as Create's does, the turn and flip snap.
//!
//! Tools: hold left Alt for the tool wheel, scroll to pick, let go to take the tool. Deploy
//! (use: put the schematic where you look; ctrl picks a point in the air, ctrl-scroll its
//! range), Move (ctrl-scroll on a side of the box), Move Y (ctrl-scroll), Rotate (ctrl-scroll),
//! Flip (use or ctrl-scroll on a side), Print (creative: use). Changes reach the server's item
//! after 10 ticks (`SchematicSyncPacket`).

use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::{ClientHost, InteractionKey, ItemStack, Text, WorldDepth, WorldDrawContext, WorldLine, WorldQuad};

use super::template::Schematic;
use super::transform::{Mirror, Placement, Rotation, Settings};
use super::{Item, Place, Sync, SEND_PLACE, SEND_SYNC};
use crate::ui::{self, icons, textures, Icon};

const OUTLINE: u32 = 0xFF68_86C5;
const WHITEISH: u32 = 0xFFDD_DDDD;
const SYNC_DELAY: u32 = 10;
/// The most hologram faces drawn.
const MAX_FACES: usize = 48_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Deploy,
    Move,
    MoveY,
    Rotate,
    Flip,
    Print,
}

impl Tool {
    fn id(self) -> &'static str {
        match self {
            Tool::Deploy => "deploy",
            Tool::Move => "move",
            Tool::MoveY => "move_y",
            Tool::Rotate => "rotate",
            Tool::Flip => "flip",
            Tool::Print => "print",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Tool::Deploy => icons::I_TOOL_DEPLOY,
            Tool::Move => icons::I_TOOL_MOVE_XZ,
            Tool::MoveY => icons::I_TOOL_MOVE_Y,
            Tool::Rotate => icons::I_TOOL_ROTATE,
            Tool::Flip => icons::I_TOOL_MIRROR,
            Tool::Print => icons::I_CONFIRM,
        }
    }

    /// `ToolType.getTools`.
    fn all(creative: bool) -> Vec<Tool> {
        let mut v = vec![Tool::Move, Tool::MoveY, Tool::Deploy, Tool::Rotate, Tool::Flip];
        if creative {
            v.push(Tool::Print);
        }
        v
    }
}

/// `Mth.sin` / `Mth.cos` of a float angle, as `VecHelper.rotate` calls them.
fn msin(angle: f32) -> f64 {
    let i = ((angle * 10430.378f32) as i32 & 65535) as f64;
    (i / 10430.378350470453).sin() as f32 as f64
}

fn mcos(angle: f32) -> f64 {
    let i = (((angle * 10430.378f32 + 16384.0) as i32) & 65535) as f64;
    (i / 10430.378350470453).sin() as f32 as f64
}

/// `VecHelper.rotate(vec, deg, Axis.Y)`.
fn rotate_y(v: [f64; 3], deg: f64) -> [f64; 3] {
    if deg == 0.0 {
        return v;
    }
    let angle = (deg / 180.0 * std::f64::consts::PI) as f32;
    let (s, c) = (msin(angle), mcos(angle));
    [v[0] * c + v[2] * s, v[1], v[2] * c - v[0] * s]
}

/// `SchematicTransformation`: where the schematic's box sits, as Create keeps it (a target
/// corner, the turn in degrees, and a front-back and left-right scale of ±1), eased towards.
#[derive(Clone, Debug, PartialEq)]
pub struct Transformation {
    pub chasing: [f64; 3],
    pub prev: [f64; 3],
    pub target: [i32; 3],
    /// Chase targets of `scaleFrontBack`, `scaleLeftRight` and `rotation`.
    pub fb: i32,
    pub lr: i32,
    pub rot: i32,
    pub x_origin: f64,
    pub z_origin: f64,
}

impl Transformation {
    pub fn new(anchor: [i32; 3], settings: Settings, size: [i32; 3]) -> Transformation {
        let mut t = Transformation {
            chasing: [0.0; 3],
            prev: [0.0; 3],
            target: [0; 3],
            fb: if settings.mirror == Mirror::FrontBack { -1 } else { 1 },
            lr: if settings.mirror == Mirror::LeftRight { -1 } else { 1 },
            rot: -(settings.rotation.ordinal() as i32 * 90),
            x_origin: size[0] as f64 / 2.0,
            z_origin: size[2] as f64 / 2.0,
        };
        t.target = t.from_anchor(anchor);
        t.chasing = t.target.map(f64::from);
        t.prev = t.chasing;
        t
    }

    pub fn rotation_offset(&self, ignore_mirrors: bool) -> [f64; 3] {
        if (self.z_origin * 2.0) as i32 % 2 != (self.x_origin * 2.0) as i32 % 2 {
            let x_greater = self.x_origin > self.z_origin;
            let mut x = if x_greater { 0.0 } else { 0.5 };
            let mut z = if !x_greater { 0.0 } else { 0.5 };
            if !ignore_mirrors {
                x *= self.fb as f64;
                z *= self.lr as f64;
            }
            return [x, 0.0, z];
        }
        [0.0; 3]
    }

    fn corner_offset(&self) -> [i32; 3] {
        let ro = self.rotation_offset(false);
        let mut v = [0.5 - self.x_origin - ro[0], 0.0, 0.5 - self.z_origin - ro[2]];
        v[0] *= self.fb as f64;
        v[2] *= self.lr as f64;
        let v = rotate_y(v, self.rot as f64);
        [(v[0] + self.x_origin).floor() as i32, v[1].floor() as i32, (v[2] + self.z_origin).floor() as i32]
    }

    /// `getAnchor`.
    pub fn anchor(&self) -> [i32; 3] {
        let o = self.corner_offset();
        [self.target[0] + o[0], self.target[1] + o[1], self.target[2] + o[2]]
    }

    /// `fromAnchor`.
    pub fn from_anchor(&self, pos: [i32; 3]) -> [i32; 3] {
        let o = self.corner_offset();
        [pos[0] - o[0], pos[1] - o[1], pos[2] - o[2]]
    }

    /// `toSettings`: both mirrors are a half turn.
    pub fn settings(&self) -> Settings {
        let mut i = self.rot;
        let (mut lr, mut fb) = (self.lr < 0, self.fb < 0);
        if lr && fb {
            lr = false;
            fb = false;
            i += 180;
        }
        i = i.rem_euclid(360);
        let rotation = match i {
            90 => Rotation::Counterclockwise90,
            180 => Rotation::Clockwise180,
            270 => Rotation::Clockwise90,
            _ => Rotation::None,
        };
        let mirror = if lr {
            Mirror::LeftRight
        } else if fb {
            Mirror::FrontBack
        } else {
            Mirror::None
        };
        Settings { rotation, mirror }
    }

    /// `toLocalSpace` at the chase targets.
    pub fn to_local(&self, v: [f64; 3]) -> [f64; 3] {
        let ro = self.rotation_offset(true);
        let mut v = [v[0] - self.chasing[0], v[1] - self.chasing[1], v[2] - self.chasing[2]];
        v[0] -= self.x_origin + ro[0];
        v[2] -= self.z_origin + ro[2];
        v = rotate_y(v, -(self.rot as f64));
        v[0] += ro[0];
        v[2] += ro[2];
        v[0] *= self.fb as f64;
        v[2] *= self.lr as f64;
        [v[0] + self.x_origin, v[1], v[2] + self.z_origin]
    }

    pub fn tick(&mut self) {
        self.prev = self.chasing;
        for i in 0..3 {
            self.chasing[i] += (self.target[i] as f64 - self.chasing[i]) * 0.45;
        }
    }

    /// `flip(axis)`: x flips left-right, z front-back.
    pub fn flip(&mut self, axis: usize) {
        if axis == 0 {
            self.lr = -self.lr;
        }
        if axis == 2 {
            self.fb = -self.fb;
        }
    }

    pub fn rotate90(&mut self, clockwise: bool) {
        self.rot += if clockwise { -90 } else { 90 };
    }

    pub fn shift(&mut self, d: [i32; 3]) {
        self.target = [self.target[0] + d[0], self.target[1] + d[1], self.target[2] + d[2]];
    }

    pub fn start_at(&mut self, pos: [i32; 3]) {
        self.chasing = pos.map(f64::from);
        self.prev = self.chasing;
        self.target = pos;
    }
}

/// The faces of a schematic's blocks that show, relative to its anchor at a placement.
/// The hologram of one file and placement, relative to the anchor: block models drawn as
/// instances, grouped by model, and see-through faces for the blocks without a model the
/// instance draw takes (no model, or a translucent one).
struct Hologram {
    file: String,
    settings: Settings,
    /// The model generation it was built for (handles go stale with a resource reload).
    generation: u32,
    /// Each block state's models and the positions it is at.
    states: Vec<HoloState>,
    /// The fallback faces, for the states drawn as `HoloMode::Faces`.
    faces: Vec<([[f64; 3]; 4], u32)>,
    /// Every placed position with its state's index and colour (for the fallback faces).
    at: HashMap<[i32; 3], (usize, u32)>,
}

struct HoloState {
    models: Vec<mod_api::ModelRef>,
    positions: Vec<[i32; 3]>,
    mode: HoloMode,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HoloMode {
    /// Solid instances (`draw_model_instances`).
    Solid,
    /// Blended copies (`draw_model_ghosts`): models the solid draw refuses, such as glass in
    /// the translucent layer.
    Ghost,
    /// See-through faces in the map colour: no model, or neither draw takes it.
    Faces,
}

/// Bumped by every model bake: hologram model handles from before it are stale.
static MODEL_GENERATION: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

pub fn models_baked() {
    MODEL_GENERATION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

struct Handler {
    active: bool,
    displayed: Option<String>,
    deployed: bool,
    slot: usize,
    size: [i32; 3],
    tf: Transformation,
    tools: Vec<Tool>,
    selection: usize,
    tool: Tool,
    focused: bool,
    y_offset: f32,
    sync_cooldown: u32,
    /// The placement this client set and the server hasn't confirmed (`activeSchematicItem.set`
    /// on Create's client copy, which a mod can't write).
    pending: Option<(bool, [i32; 3], Settings)>,
    // `SchematicToolBase`'s selection.
    selected: Option<[i32; 3]>,
    chasing_selected: [f64; 3],
    ignore_blocks: bool,
    range: i32,
    schematic_selected: bool,
    face: Option<(usize, i32)>,
    hologram: Option<Hologram>,
    alt_was: bool,
}

static STATE: Mutex<Option<Handler>> = Mutex::new(None);

fn new_handler() -> Handler {
    Handler {
        active: false,
        displayed: None,
        deployed: false,
        slot: 0,
        size: [0; 3],
        tf: Transformation::new([0; 3], Settings::default(), [1, 1, 1]),
        tools: vec![Tool::Deploy],
        selection: 0,
        tool: Tool::Deploy,
        focused: false,
        y_offset: 0.0,
        sync_cooldown: 0,
        pending: None,
        selected: None,
        chasing_selected: [0.0; 3],
        ignore_blocks: false,
        range: -1,
        schematic_selected: false,
        face: None,
        hologram: None,
        alt_was: false,
    }
}

fn with<R>(f: impl FnOnce(&mut Handler) -> R) -> R {
    let mut guard = STATE.lock().unwrap();
    f(guard.get_or_insert_with(new_handler))
}

fn ctrl(host: &dyn ClientHost) -> bool {
    host.is_key_down("key.keyboard.left.control")
}

fn creative(host: &dyn ClientHost) -> bool {
    host.local_player().and_then(|p| p.is_creative(host)).unwrap_or(false)
}

fn equip(h: &mut Handler, tool: Tool) {
    h.tool = tool;
    h.selected = None;
    h.face = None;
    h.schematic_selected = false;
    h.chasing_selected = [0.0; 3];
    if tool == Tool::Deploy {
        h.range = -1;
    }
}

fn set_tools(h: &mut Handler, tools: Vec<Tool>) {
    let before = h.tool;
    h.tools = tools;
    h.selection = h.tools.iter().position(|t| *t == before).unwrap_or(0);
    let t = h.tools[h.selection];
    equip(h, t);
}

/// `init` / `loadSettings`.
fn init(host: &dyn ClientHost, h: &mut Handler, stack: &ItemStack) {
    let item = Item::of(stack);
    let (deployed, anchor, settings) = match h.pending {
        Some(p) if h.displayed == item.file => p,
        _ => (item.deployed, item.anchor, item.settings),
    };
    h.displayed = item.file.clone();
    h.active = true;
    h.deployed = deployed;
    h.size = item.bounds.unwrap_or([0; 3]);
    h.tf = Transformation::new(anchor, settings, h.size);
    if deployed {
        set_tools(h, Tool::all(creative(host)));
    } else {
        set_tools(h, vec![Tool::Deploy]);
    }
}

fn mark_dirty(h: &mut Handler) {
    h.sync_cooldown = SYNC_DELAY;
    h.pending = Some((h.deployed, h.tf.anchor(), h.tf.settings()));
}

/// `SchematicHandler.tick`.
pub fn client_tick(host: &mut dyn ClientHost) {
    let stack = super::held(&*host, super::SCHEMATIC).filter(|s| Item::of(s).file.is_some());
    let slot = host.local_player().and_then(|p| p.selected_slot(&*host)).unwrap_or(0);
    let alt = host.is_down("create", super::TOOL_MENU_KEY);
    let mut send: Option<Sync> = None;
    {
        let mut guard = STATE.lock().unwrap();
        let h = guard.get_or_insert_with(new_handler);
        h.tf.tick();
        let Some(stack) = stack else {
            h.active = false;
            h.sync_cooldown = 0;
            h.focused = false;
            return;
        };
        h.slot = slot;
        let item = Item::of(&stack);
        // The server's copy caught up with what this client set.
        if let Some((d, a, s)) = h.pending
            && h.sync_cooldown == 0
            && item.deployed == d
            && (!d || (item.anchor == a && item.settings == s))
        {
            h.pending = None;
        }
        if !h.active || item.file != h.displayed {
            init(&*host, h, &stack);
        }
        if h.sync_cooldown > 0 {
            h.sync_cooldown -= 1;
            if h.sync_cooldown == 1 {
                let s = h.tf.settings();
                let a = h.tf.anchor();
                send = Some(Sync {
                    slot: h.slot as i32,
                    deployed: h.deployed,
                    anchor: a.to_vec(),
                    rotation: s.rotation.ordinal() as i32,
                    mirror: s.mirror.ordinal() as i32,
                });
            }
        }
        // `onKeyInput(TOOL_MENU)`: hold to focus, let go to take the tool.
        if alt && !h.alt_was {
            h.focused = true;
        }
        if !alt && h.alt_was && h.focused {
            h.focused = false;
            let t = h.tools[h.selection];
            equip(h, t);
        }
        h.alt_was = alt;
        // `ToolSelectionScreen.update`.
        h.y_offset = if h.focused { h.y_offset + (10.0 - h.y_offset) * 0.1 } else { h.y_offset * 0.9 };
        update_selection(&*host, h);
    }
    if let (Some(p), Some(t)) = (send, SEND_SYNC.get()) {
        let _ = t.send(host, &p);
    }
}

/// `SchematicToolBase.updateSelection` and `updateTargetPos`.
fn update_selection(host: &dyn ClientHost, h: &mut Handler) {
    if h.tool == Tool::Deploy {
        if h.range == -1 {
            let c = [h.size[0] as f64 / 2.0, h.size[1] as f64 / 2.0, h.size[2] as f64 / 2.0];
            h.range = ((c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt() / 2.0) as i32;
            h.range = h.range.clamp(1, 100);
        }
        h.ignore_blocks = ctrl(host);
    } else {
        h.ignore_blocks = false;
    }
    let Some(camera) = host.camera() else { return };
    let eye = camera.position;
    let dir = super::quill::view_vector(camera.yaw, camera.pitch);
    if h.deployed {
        let start = h.tf.to_local(eye);
        let end = h.tf.to_local([eye[0] + dir[0] * 70.0, eye[1] + dir[1] * 70.0, eye[2] + dir[2] * 70.0]);
        let d = [end[0] - start[0], end[1] - start[1], end[2] - start[2]];
        let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1e-9);
        let dn = d.map(|v| v / len);
        let size = h.size;
        let hit = super::quill::walk(start, dn, len, |p| (0..3).all(|i| p[i] >= 0 && p[i] < size[i]));
        h.schematic_selected = hit.is_some();
        h.face = hit.and_then(|(_, f)| f);
    }
    let snap = h.selected.is_none();
    if h.ignore_blocks {
        let r = h.range as f64;
        h.selected = Some([0, 1, 2].map(|i| (eye[i] + dir[i] * r).floor() as i32));
    } else {
        let level = host.level(&host.dimension());
        h.selected = level.and_then(|level| {
            let near = match host.crosshair_target() {
                Some(mod_api::CrosshairTarget::Block { pos, hit, .. }) => {
                    let axis = (0..3).find(|i| hit.face[*i] != 0);
                    Some(([pos.x, pos.y, pos.z], axis.map(|a| (a, hit.face[a]))))
                }
                _ => None,
            };
            let hit = near.or_else(|| {
                super::quill::walk(eye, dir, 75.0, |p| {
                    level
                        .block_state(host, p)
                        .and_then(|s| host.block_state_string(s))
                        .map(|n| {
                            let id = n.split('[').next().unwrap_or("");
                            !matches!(id, "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air" | "minecraft:water" | "minecraft:lava")
                        })
                        .unwrap_or(true)
                })
            });
            hit.map(|(mut p, face)| {
                if let Some((1, s)) = face {
                    let replaceable = level.block_state(host, p).and_then(|st| mod_api::backend_of(host).and_then(|b| b.block_state_replaceable(st))).unwrap_or(false);
                    if !replaceable {
                        p[1] += s;
                    }
                }
                p
            })
        });
    }
    if let Some(sel) = h.selected {
        let t = sel.map(f64::from);
        if snap {
            h.chasing_selected = t;
        } else {
            for i in 0..3 {
                h.chasing_selected[i] += (t[i] - h.chasing_selected[i]) * 0.5;
            }
        }
    }
}

/// `onMouseInput` for the right button: true when the tool took it.
pub fn interaction_key(host: &mut dyn ClientHost, event: &mut mod_api::InteractionKeyMappingTriggeredEvent) -> bool {
    if event.key != InteractionKey::Use {
        return false;
    }
    if super::held(&*host, super::SCHEMATIC).is_none() {
        return false;
    }
    let sneaking = host.local_player().and_then(|p| p.entity().is_shift_key_down(&*host)).unwrap_or(false);
    if sneaking {
        // `SchematicItem.onItemUse`: sneak-use in the main hand with a written schematic opens
        // `SchematicEditScreen`.
        let written = super::held(&*host, super::SCHEMATIC).is_some_and(|s| Item::of(&s).file.is_some());
        if written && event.hand == mod_api::Hand::Main {
            super::edit_screen::request();
            return true;
        }
        return false;
    }
    // A use on a schematicannon or deployer goes to the block.
    if let Some(mod_api::CrosshairTarget::Block { pos, .. }) = host.crosshair_target()
        && let Some(level) = host.level(&host.dimension())
        && let Some(state) = level.block_state(&*host, [pos.x, pos.y, pos.z])
        && let Some(name) = host.block_state_string(state)
        && (name.starts_with("create:schematicannon") || name.starts_with("create:deployer"))
    {
        return false;
    }
    let mut place: Option<Place> = None;
    let took = with(|h| {
        if !h.active {
            return false;
        }
        match h.tool {
            Tool::Deploy => {
                let Some(sel) = h.selected else { return false };
                let c = [h.size[0] as f64 / 2.0, h.size[2] as f64 / 2.0];
                let target = [sel[0] - c[0] as i32, sel[1], sel[2] - c[1] as i32];
                h.tf.start_at(target);
                if !h.deployed {
                    h.deployed = true;
                    set_tools(h, Tool::all(creative(&*host)));
                }
                mark_dirty(h);
                true
            }
            Tool::Flip => {
                if h.schematic_selected
                    && let Some((axis, _)) = h.face
                    && axis != 1
                {
                    h.tf.flip(axis);
                    mark_dirty(h);
                    h.hologram = None;
                }
                true
            }
            Tool::Print => {
                let s = h.tf.settings();
                place = Some(Place {
                    slot: h.slot as i32,
                    anchor: h.tf.anchor().to_vec(),
                    rotation: s.rotation.ordinal() as i32,
                    mirror: s.mirror.ordinal() as i32,
                });
                h.deployed = false;
                h.active = false;
                mark_dirty(h);
                true
            }
            _ => false,
        }
    });
    if let (Some(p), Some(t)) = (place, SEND_PLACE.get()) {
        let _ = t.send(host, &p);
    }
    took
}

/// `mouseScrolled`: the wheel while focused, else the tool's with ctrl held.
pub fn mouse_scrolled(host: &mut dyn ClientHost, delta: f64) -> bool {
    if super::held(&*host, super::SCHEMATIC).is_none() {
        return false;
    }
    let ctrl = ctrl(&*host);
    with(|h| {
        if !h.active {
            return false;
        }
        if h.focused {
            // `cycle`.
            let n = h.tools.len();
            h.selection = if delta < 0.0 { (h.selection + 1) % n } else { (h.selection + n - 1) % n };
            return true;
        }
        if !ctrl {
            return false;
        }
        match h.tool {
            Tool::Deploy => {
                if !h.ignore_blocks {
                    return false;
                }
                h.range = (h.range + delta as i32).clamp(1, 100);
                true
            }
            Tool::Move => {
                if h.schematic_selected
                    && let Some((axis, sign)) = h.face
                    && axis != 1
                {
                    let mut v = [0.0; 3];
                    v[axis] = sign as f64 * -delta.signum();
                    v[0] *= h.tf.fb as f64;
                    v[2] *= h.tf.lr as f64;
                    let v = rotate_y(v, h.tf.rot as f64);
                    h.tf.shift([v[0] as i32, 0, v[2] as i32]);
                    mark_dirty(h);
                }
                true
            }
            Tool::MoveY => {
                if h.deployed {
                    h.tf.shift([0, delta.signum() as i32, 0]);
                    mark_dirty(h);
                }
                true
            }
            Tool::Rotate => {
                h.tf.rotate90(delta > 0.0);
                mark_dirty(h);
                h.hologram = None;
                true
            }
            Tool::Flip => {
                if h.schematic_selected
                    && let Some((axis, _)) = h.face
                    && axis != 1
                {
                    h.tf.flip(axis);
                    mark_dirty(h);
                    h.hologram = None;
                }
                true
            }
            Tool::Print => false,
        }
    })
}

// --- Drawing in the world. ---

/// `MapColor.col` by id.
const MAP_COLORS: [u32; 62] = [
    0, 8368696, 16247203, 13092807, 16711680, 10526975, 10987431, 31744, 16777215, 10791096, 9923917, 7368816,
    4210943, 9402184, 16776437, 14188339, 11685080, 6724056, 15066419, 8375321, 15892389, 5000268, 10066329,
    5013401, 8339378, 3361970, 6704179, 6717235, 10040115, 1644825, 16445005, 6085589, 4882687, 55610, 8476209,
    7340544, 13742497, 10441252, 9787244, 7367818, 12223780, 6780213, 10505550, 3746083, 8874850, 5725276,
    8014168, 4996700, 4993571, 5001770, 9321518, 2430480, 12398641, 9715553, 6035741, 1474182, 3837580, 5647422,
    1356933, 6579300, 14200723, 8365974,
];

fn shade(rgb: u32, f: f32, alpha: u32) -> u32 {
    let c = |s: u32| (((rgb >> s) & 0xFF) as f32 * f) as u32;
    (alpha << 24) | (c(16) << 16) | (c(8) << 8) | c(0)
}

/// The hologram of `schematic` placed with `settings`, relative to the anchor: each state's
/// models (`RenderAssets::block_state_models`), and the fallback faces of states without one.
fn build_hologram(host: &dyn ClientHost, file: String, schematic: &Schematic, settings: Settings) -> Hologram {
    let placed = schematic.placed([0, 0, 0], settings, false);
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut states: Vec<HoloState> = Vec::new();
    let mut colors: Vec<u32> = Vec::new();
    let mut at: HashMap<[i32; 3], (usize, u32)> = HashMap::with_capacity(placed.len());
    for p in placed.iter().take(MAX_FACES) {
        let key = p.state.to_command();
        let i = *index.entry(key.clone()).or_insert_with(|| {
            let id = host.block_state_id(&key);
            let rgb = id
                .and_then(|s| mod_api::backend_of(host).and_then(|b| b.block_state_map_color(s)))
                .and_then(|id| MAP_COLORS.get(id as usize).copied())
                .filter(|c| *c != 0)
                .unwrap_or(0x9A9A9A);
            let models = id
                .and_then(|s| host.render_assets().block_state_models(s, p.pos).ok())
                .unwrap_or_default();
            colors.push(rgb);
            let mode = if models.is_empty() { HoloMode::Faces } else { HoloMode::Solid };
            states.push(HoloState { mode, models, positions: Vec::new() });
            states.len() - 1
        });
        states[i].positions.push(p.pos);
        at.insert(p.pos, (i, colors[i]));
    }
    let mut h = Hologram {
        file,
        settings,
        generation: MODEL_GENERATION.load(std::sync::atomic::Ordering::Relaxed),
        states,
        faces: Vec::new(),
        at,
    };
    rebuild_faces(&mut h);
    h
}

/// The see-through faces of the fallback states that show (each block's map colour, shaded by
/// face as vanilla shades them).
fn rebuild_faces(h: &mut Hologram) {
    let mut faces = Vec::new();
    // Up, down, north, south, west, east, with vanilla's face shading.
    const DIRS: [([i32; 3], f32); 6] = [
        ([0, 1, 0], 1.0),
        ([0, -1, 0], 0.5),
        ([0, 0, -1], 0.8),
        ([0, 0, 1], 0.8),
        ([-1, 0, 0], 0.6),
        ([1, 0, 0], 0.6),
    ];
    for (pos, (state, rgb)) in &h.at {
        if h.states[*state].mode != HoloMode::Faces {
            continue;
        }
        for (n, f) in DIRS {
            if h.at.contains_key(&[pos[0] + n[0], pos[1] + n[1], pos[2] + n[2]]) {
                continue;
            }
            let axis = (0..3).find(|i| n[*i] != 0).unwrap_or(1);
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            let plane = pos[axis] as f64 + if n[axis] > 0 { 1.0 } else { 0.0 };
            let corner = |a: f64, b: f64| {
                let mut c = [0.0; 3];
                c[axis] = plane;
                c[u] = pos[u] as f64 + a;
                c[v] = pos[v] as f64 + b;
                c
            };
            faces.push(([corner(0.0, 0.0), corner(1.0, 0.0), corner(1.0, 1.0), corner(0.0, 1.0)], shade(*rgb, f, 0xB0)));
            if faces.len() >= MAX_FACES {
                h.faces = faces;
                return;
            }
        }
    }
    h.faces = faces;
}

/// Draws the hologram's models at `base` (the eased anchor). A model the solid draw refuses
/// is drawn blended from the next frame on, and one neither draw takes turns to faces.
fn draw_models(h: &mut Hologram, base: [f64; 3], draw: &mut dyn WorldDrawContext) {
    use mod_api::{InstanceError, LightCoords, ModelInstance, Overlay, IDENTITY_TRANSFORM};
    /// The view's solid instance budget, less room for others' draws.
    const BUDGET: usize = 16_000;
    /// The most copies one instance or ghost call takes.
    const PER_CALL: usize = 16_384;
    let mut used = 0usize;
    let mut solid_full = false;
    let mut ghosts_full = false;
    let mut to_faces = false;
    for state in h.states.iter_mut().filter(|s| s.mode != HoloMode::Faces) {
        let n = state.positions.len();
        let instances: Vec<ModelInstance> = state
            .positions
            .iter()
            .map(|p| {
                ModelInstance::new(
                    [base[0] + p[0] as f64, base[1] + p[1] as f64, base[2] + p[2] as f64],
                    IDENTITY_TRANSFORM,
                    0xFFFF_FFFF,
                    LightCoords::FULL_BRIGHT,
                    Overlay::NONE,
                )
            })
            .collect();
        'models: for model in &state.models {
            for chunk in instances.chunks(PER_CALL) {
                match state.mode {
                    HoloMode::Solid if !solid_full && used + n * state.models.len() <= BUDGET => {
                        match draw.draw_model_instances(*model, chunk) {
                            Ok(()) => used += chunk.len(),
                            Err(InstanceError::CapacityExceeded) => solid_full = true,
                            Err(_) => {
                                state.mode = HoloMode::Ghost;
                                break 'models;
                            }
                        }
                    }
                    // Over the solid budget: blended copies (opaque tint) still show it.
                    HoloMode::Solid | HoloMode::Ghost if !ghosts_full => {
                        match draw.draw_model_ghosts(*model, chunk, WorldDepth::Tested) {
                            Ok(()) => {}
                            Err(InstanceError::CapacityExceeded) => ghosts_full = true,
                            Err(_) => {
                                state.mode = HoloMode::Faces;
                                to_faces = true;
                                break 'models;
                            }
                        }
                    }
                    _ => break 'models,
                }
            }
        }
    }
    if to_faces {
        rebuild_faces(h);
    }
}

pub fn draw(host: &dyn ClientHost, draw: &mut dyn WorldDrawContext) {
    if super::held(host, super::SCHEMATIC).is_none() {
        return;
    }
    let mut guard = STATE.lock().unwrap();
    let Some(h) = guard.as_mut() else { return };
    if !h.active || h.size.iter().any(|v| *v <= 0) {
        return;
    }
    let mut lines = Vec::new();
    let settings = h.tf.settings();
    let size = h.size;
    if !h.deployed {
        // `DeployTool.renderTool`: the box where a use would put it.
        if let Some(_sel) = h.selected {
            let c = [size[0] as f64 / 2.0, size[2] as f64 / 2.0];
            let base = [h.chasing_selected[0] - (c[0] as i32) as f64, h.chasing_selected[1], h.chasing_selected[2] - (c[1] as i32) as f64];
            let (lo, hi) = rotated_box(&h.tf, base, size);
            super::quill::box_lines(&mut lines, lo, hi, OUTLINE, 2.0);
        }
        let _ = draw.lines(&lines);
        return;
    }
    // Where the placement puts the box, eased.
    let anchor = h.tf.anchor();
    let ease = [0, 1, 2].map(|i| h.tf.chasing[i] - h.tf.target[i] as f64);
    let p = Placement::new(anchor, settings);
    let a = p.world([0, 0, 0]);
    let b = p.world([size[0] - 1, size[1] - 1, size[2] - 1]);
    let lo = [0, 1, 2].map(|i| a[i].min(b[i]) as f64 + ease[i]);
    let hi = [0, 1, 2].map(|i| a[i].max(b[i]) as f64 + 1.0 + ease[i]);
    let pad = 1.0 / 128.0;
    super::quill::box_lines(&mut lines, lo.map(|v| v - pad), hi.map(|v| v + pad), OUTLINE, 2.0);
    // The tools' own marks.
    let mut quads = Vec::new();
    match h.tool {
        Tool::Move | Tool::Flip if h.schematic_selected => {
            if let Some((axis, sign)) = h.face
                && axis != 1
            {
                // The side under the view, in world space.
                let mut n = [0.0; 3];
                n[axis] = sign as f64;
                n[0] *= h.tf.fb as f64;
                n[2] *= h.tf.lr as f64;
                let n = rotate_y(n, h.tf.rot as f64);
                let waxis = if n[0].abs() > 0.5 { 0 } else { 2 };
                let plane = if n[waxis] > 0.0 { hi[waxis] } else { lo[waxis] };
                let other = 2 - waxis;
                let corner = |a: f64, y: f64| {
                    let mut c = [0.0; 3];
                    c[waxis] = plane;
                    c[other] = a;
                    c[1] = y;
                    c
                };
                let color = if h.tool == Tool::Move && ctrl(host) { 0x6068_86C5 } else { 0x3068_86C5 };
                quads.push(WorldQuad::new(
                    [corner(lo[other], lo[1]), corner(hi[other], lo[1]), corner(hi[other], hi[1]), corner(lo[other], hi[1])],
                    color,
                    WorldDepth::Tested,
                ));
            }
        }
        Tool::Rotate => {
            // `RotateTool.renderOnSchematic`: the axis it turns about.
            let height = (hi[1] - lo[1]) + (hi[1] - lo[1]).max(20.0);
            let cx = (lo[0] + hi[0]) / 2.0;
            let cz = (lo[2] + hi[2]) / 2.0;
            let cy = (lo[1] + hi[1]) / 2.0;
            lines.push(WorldLine::new([cx, cy - height / 2.0, cz], [cx, cy + height / 2.0, cz], WHITEISH, 2.0, WorldDepth::Tested));
        }
        _ => {}
    }
    let _ = draw.lines(&lines);
    // The hologram.
    let file = h.displayed.clone().unwrap_or_default();
    let generation = MODEL_GENERATION.load(std::sync::atomic::Ordering::Relaxed);
    if h.hologram.as_ref().is_none_or(|g| g.file != file || g.settings != settings || g.generation != generation) {
        h.hologram = super::files::load(host, &file).map(|s| build_hologram(host, file.clone(), &s, settings));
    }
    if let Some(g) = h.hologram.as_mut() {
        let base = [anchor[0] as f64 + ease[0], anchor[1] as f64 + ease[1], anchor[2] as f64 + ease[2]];
        draw_models(g, base, draw);
        let usage = draw.usage();
        let room = usage.quad_capacity.saturating_sub(usage.quads) as usize;
        quads.extend(g.faces.iter().take(room.saturating_sub(quads.len() + 64)).map(|(c, color)| {
            WorldQuad::new(c.map(|v| [v[0] + base[0], v[1] + base[1], v[2] + base[2]]), *color, WorldDepth::Tested)
        }));
    }
    if !quads.is_empty() {
        let _ = draw.quads(&quads);
    }
}

/// The box `size` takes at corner `base` turned as the transformation turns it.
fn rotated_box(tf: &Transformation, base: [f64; 3], size: [i32; 3]) -> ([f64; 3], [f64; 3]) {
    let ro = tf.rotation_offset(true);
    let o = [size[0] as f64 / 2.0, 0.0, size[2] as f64 / 2.0];
    let corner = |x: f64, z: f64| {
        let v = [x - o[0] - ro[0], 0.0, z - o[2] - ro[2]];
        let v = rotate_y(v, tf.rot as f64);
        [v[0] + ro[0] + o[0], v[2] + ro[2] + o[2]]
    };
    let a = corner(0.0, 0.0);
    let b = corner(size[0] as f64, size[2] as f64);
    (
        [base[0] + a[0].min(b[0]), base[1], base[2] + a[1].min(b[1])],
        [base[0] + a[0].max(b[0]), base[1] + size[1] as f64, base[2] + a[1].max(b[1])],
    )
}

// --- The HUD. ---

pub fn gui_render(host: &dyn ClientHost, event: &mut mod_api::GuiRenderPostEvent<'_>) {
    if event.gui_hidden || super::held(host, super::SCHEMATIC).is_none() {
        return;
    }
    let guard = STATE.lock().unwrap();
    let Some(h) = guard.as_ref() else { return };
    if !h.active {
        return;
    }
    let draw = &mut *event.batch;
    let [sw, sh] = draw.size();
    // `SchematicHotbarSlotOverlay`.
    textures::SCHEMATIC_SLOT.draw(draw, [(sw / 2.0 - 88.0).floor() + 20.0 * h.slot as f32, sh - 19.0]);
    // `ToolSelectionScreen.draw`.
    let w = (h.tools.len() as f32 * 50.0 + 30.0).max(220.0);
    let hh = 30.0;
    let mut x = ((sw - w) / 2.0).floor() + 15.0;
    let y = sh - hh - 75.0 - h.y_offset;
    let gray = textures::HUD_BACKGROUND;
    let a = if h.focused { 0xDF } else { 0x80 };
    draw.sprite(gray.sheet, [gray.x, gray.y, gray.w, gray.h], [x - 15.0, y, w, hh], Some((a << 24) | 0xFF_FFFF));
    let tip_alpha = h.y_offset / 10.0;
    if tip_alpha > 0.25 {
        let ta = ((tip_alpha * 255.0) as u32).min(255);
        draw.sprite(gray.sheet, [gray.x, gray.y, gray.w, gray.h], [x - 15.0, y + 33.0, w, hh + 22.0], Some((ta << 24) | 0xB3_B3CC));
        let tool = h.tools[h.selection];
        let colors = [0xEE_EEEE, 0xCC_DDFF, 0xCC_DDFF, 0xCC_CCDD];
        for (i, dy) in [38.0, 50.0, 60.0, 72.0].iter().enumerate() {
            let key = format!("schematic.tool.{}.description.{i}", tool.id());
            let line = ui::plain(host, &ui::lang(&key));
            if !line.is_empty() && !line.starts_with("create.") {
                draw.text(&line, [x - 10.0, y + dy], (ta << 24) | colors[i], false);
            }
        }
    }
    if h.tools.len() > 1 {
        let text = if h.focused {
            ui::plain(host, &ui::lang("gui.toolmenu.cycle"))
        } else {
            let key = host.mod_key("create", super::TOOL_MENU_KEY).map(|(k, _)| key_name(&k)).unwrap_or_else(|| "Left Alt".into());
            ui::plain(host, &Text::translate("create.gui.toolmenu.focusKey".to_owned(), vec![Text::literal(key)]))
        };
        let tw = draw.text_width(&text);
        draw.text(&text, [(sw / 2.0 - tw / 2.0).floor(), y - 10.0], 0xFFCC_DDFF, true);
    } else {
        x += 65.0;
    }
    for (i, tool) in h.tools.iter().enumerate() {
        let mut ty = y;
        let mut alpha = if h.focused { 1.0 } else { 0.2 };
        if i == h.selection {
            ty -= 10.0;
            let name = ui::plain(host, &ui::lang(&format!("schematic.tool.{}", tool.id())));
            let tw = draw.text_width(&name);
            draw.text(&name, [(x + i as f32 * 50.0 + 24.0 - tw / 2.0).floor(), ty + 28.0], 0xFFCC_DDFF, true);
            alpha = 1.0;
        }
        let a = ((alpha * 255.0) as u32) << 24;
        let icon = tool.icon();
        let at = x + i as f32 * 50.0 + 16.0;
        draw.sprite(Icon::SHEET, [icon.u, icon.v, 16.0, 16.0], [at, ty + 12.0, 16.0, 16.0], Some(a));
        draw.sprite(Icon::SHEET, [icon.u, icon.v, 16.0, 16.0], [at, ty + 11.0, 16.0, 16.0], Some(a | 0xFF_FFFF));
    }
}

/// A key's name as Controls shows it, roughly (`key.keyboard.left.alt` → `Left Alt`).
fn key_name(key: &str) -> String {
    let rest = key.strip_prefix("key.keyboard.").or_else(|| key.strip_prefix("key.mouse.")).unwrap_or(key);
    rest.split('.')
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_uppercase().chain(c).collect::<String>()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// `SchematicItem.appendHoverText`: the file's name.
pub fn item_tooltip(host: &dyn ClientHost, event: &mut mod_api::ItemTooltipEvent<'_>) {
    if event.stack.item().id(host) != super::SCHEMATIC {
        return;
    }
    if let Some(file) = Item::of(event.stack).file {
        let line = ui::colored(Text::literal(file), 0xFFAA00, false);
        let at = event.lines.len().min(1);
        event.lines.insert(at, (line, 0));
    }
}

// The edit screen (`SchematicEditScreen`) isn't ported yet: the screen hooks below stand aside.
pub fn screen_render(_host: &dyn ClientHost, _event: &mut mod_api::ScreenRenderPostEvent<'_>) {}

/// `SchematicEditScreen.init`: the anchor (the deployed one, else the player's block), the
/// settings and the schematic's name, when a schematic is active.
pub fn edit_start(host: &dyn ClientHost) -> Option<([i32; 3], Settings, String)> {
    let player = host.local_player()?;
    let at = player.entity().position(host)?;
    with(|h| {
        if !h.active {
            return None;
        }
        let anchor = if h.deployed {
            h.tf.anchor()
        } else {
            [at[0].floor() as i32, at[1].floor() as i32, at[2].floor() as i32]
        };
        let name = h.displayed.clone().unwrap_or_default();
        Some((anchor, h.tf.settings(), name))
    })
}

/// `SchematicEditScreen.removed` with valid fields: deployed at `anchor` with `settings`.
pub fn edit_apply(host: &dyn ClientHost, anchor: [i32; 3], settings: Settings) {
    with(|h| {
        if !h.active {
            return;
        }
        h.tf = Transformation::new(anchor, settings, h.size);
        h.hologram = None;
        // `deploy`: every tool once deployed.
        if !h.deployed {
            h.deployed = true;
            set_tools(h, Tool::all(creative(host)));
        }
        mark_dirty(h);
    });
}

pub fn screen_mouse_pressed(_host: &dyn ClientHost, _event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> bool {
    false
}

pub fn screen_scrolled(_host: &dyn ClientHost, _event: &mut mod_api::ScreenMouseScrolledPreEvent<'_>) -> bool {
    false
}

pub fn screen_key_pressed(_host: &dyn ClientHost, _event: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> bool {
    false
}

pub fn screen_char_typed(_host: &dyn ClientHost, _event: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anchor_round_trips_through_the_transformation() {
        for r in Rotation::ALL {
            for m in Mirror::ALL {
                let s = Settings { rotation: r, mirror: m };
                for size in [[3, 2, 5], [4, 1, 4], [1, 1, 2]] {
                    let t = Transformation::new([10, 64, -7], s, size);
                    assert_eq!(t.anchor(), [10, 64, -7], "{s:?} {size:?}");
                    assert_eq!(t.settings(), s, "{s:?}");
                }
            }
        }
    }

    #[test]
    fn both_mirrors_are_a_half_turn() {
        let mut t = Transformation::new([0; 3], Settings::default(), [2, 2, 2]);
        t.flip(0);
        t.flip(2);
        assert_eq!(t.settings(), Settings { rotation: Rotation::Clockwise180, mirror: Mirror::None });
    }
}
