//! The schematic and quill (`SchematicAndQuillHandler`, `SchematicPromptScreen`): a use picks
//! the first corner, a second use the second, a third opens the prompt to name the file.
//! Ctrl (`ACTIVATE_TOOL`) picks a point in the air `range` blocks out, and ctrl-scroll changes
//! the range, or with both corners set pushes the face the view is on in or out. Sneak-use
//! discards. Saving sends the corners to the server, which reads the blocks (with their
//! block entity data) and sends the file back to the client's schematics folder.

use std::sync::Mutex;

use mod_api::client::widgets::{Outcome, TextField, WidgetId, Widgets};
use mod_api::{
    ClientHost, InteractionKey, LevelRef, WorldDepth, WorldDrawContext, WorldLine, WorldQuad,
};

use super::{Export, SEND_EXPORT};
use crate::ui::{self, icons, textures, IconButton};

/// `SchematicAndQuillHandler`'s outline colour.
const COLOR: u32 = 0xFF68_86C5;

struct Quill {
    first: Option<[i32; 3]>,
    second: Option<[i32; 3]>,
    selected: Option<[i32; 3]>,
    /// The face of the selection the view points at: axis and sign.
    face: Option<(usize, i32)>,
    range: i32,
}

static STATE: Mutex<Quill> = Mutex::new(Quill { first: None, second: None, selected: None, face: None, range: 10 });

struct Prompt {
    widgets: Widgets,
    name: WidgetId,
    origin: [f32; 2],
}

static PROMPT: Mutex<Option<Prompt>> = Mutex::new(None);
/// 1 open the prompt, 2 close it, in the next client tick.
static REQUEST: Mutex<u8> = Mutex::new(0);
static OUTBOX: Mutex<Vec<Export>> = Mutex::new(Vec::new());

fn active(host: &dyn ClientHost) -> bool {
    super::held(host, super::SCHEMATIC_AND_QUILL).is_some()
}

fn ctrl(host: &dyn ClientHost) -> bool {
    host.is_key_down("key.keyboard.left.control")
}

fn sneaking(host: &dyn ClientHost) -> bool {
    host.local_player().and_then(|p| p.entity().is_shift_key_down(host)).unwrap_or(false)
}

fn level(host: &dyn ClientHost) -> Option<LevelRef> {
    host.level(&host.dimension())
}

pub fn view_vector(yaw: f32, pitch: f32) -> [f64; 3] {
    let (y, p) = ((yaw as f64).to_radians(), (pitch as f64).to_radians());
    [-y.sin() * p.cos(), -p.sin(), y.cos() * p.cos()]
}

/// Whether a ray stops at this block (`ClipContext.Block.OUTLINE`, fluids ignored): anything
/// but air and the fluids.
fn solid(host: &dyn ClientHost, level: LevelRef, pos: [i32; 3]) -> Option<bool> {
    let state = level.block_state(host, pos)?;
    let name = host.block_state_string(state)?;
    let id = name.split('[').next().unwrap_or("");
    Some(!matches!(id, "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air" | "minecraft:water" | "minecraft:lava"))
}

fn face_normal(face: mod_api::BlockFace) -> [i32; 3] {
    use mod_api::BlockFace::*;
    match face {
        Down => [0, -1, 0],
        Up => [0, 1, 0],
        North => [0, 0, -1],
        South => [0, 0, 1],
        West => [-1, 0, 0],
        East => [1, 0, 0],
        _ => [0, 0, 0],
    }
}

/// Walks the blocks along a ray (voxel traversal) until `stop` says so: the block and the face
/// it was entered by (axis, sign of the face's normal).
pub fn walk(eye: [f64; 3], dir: [f64; 3], range: f64, mut stop: impl FnMut([i32; 3]) -> bool) -> Option<([i32; 3], Option<(usize, i32)>)> {
    let mut pos = eye.map(|v| v.floor() as i32);
    let step = dir.map(|d| if d > 0.0 { 1 } else if d < 0.0 { -1 } else { 0 });
    let delta = dir.map(|d| if d != 0.0 { (1.0 / d).abs() } else { f64::INFINITY });
    let mut next = [0.0; 3];
    for i in 0..3 {
        next[i] = if step[i] > 0 {
            (pos[i] as f64 + 1.0 - eye[i]) * delta[i]
        } else if step[i] < 0 {
            (eye[i] - pos[i] as f64) * delta[i]
        } else {
            f64::INFINITY
        };
    }
    let mut face = None;
    for _ in 0..(range as usize * 3 + 3) {
        if stop(pos) {
            return Some((pos, face));
        }
        let axis = if next[0] < next[1] && next[0] < next[2] { 0 } else if next[1] < next[2] { 1 } else { 2 };
        if next[axis] > range {
            return None;
        }
        pos[axis] += step[axis];
        next[axis] += delta[axis];
        face = Some((axis, -step[axis]));
    }
    None
}

fn selection_box(q: &Quill) -> Option<([f64; 3], [f64; 3])> {
    let span = |a: [i32; 3], b: [i32; 3]| {
        (
            [0, 1, 2].map(|i| a[i].min(b[i]) as f64),
            [0, 1, 2].map(|i| a[i].max(b[i]) as f64 + 1.0),
        )
    };
    match (q.first, q.second, q.selected) {
        (Some(a), Some(b), _) => Some(span(a, b)),
        (Some(a), None, Some(s)) => Some(span(a, s)),
        (Some(a), None, None) => Some(span(a, a)),
        (None, _, Some(s)) => Some(span(s, s)),
        _ => None,
    }
}

/// `SchematicAndQuillHandler.tick`.
pub fn client_tick(host: &mut dyn ClientHost) {
    let request = std::mem::take(&mut *REQUEST.lock().unwrap());
    if request == 1 && host.mod_screen_open("create") {
        *PROMPT.lock().unwrap() = Some(new_prompt(&*host));
    }
    if request == 2 {
        host.mod_screen_close("create");
        PROMPT.lock().unwrap().take();
    }
    if PROMPT.lock().unwrap().is_some() && host.mod_screen() != Some("create") {
        PROMPT.lock().unwrap().take();
    }
    for e in std::mem::take(&mut *OUTBOX.lock().unwrap()) {
        if let Some(t) = SEND_EXPORT.get() {
            let _ = t.send(host, &e);
        }
    }
    if !active(&*host) || host.mod_screen().is_some() {
        return;
    }
    let mut q = STATE.lock().unwrap();
    let Some(camera) = host.camera() else { return };
    let eye = camera.position;
    let dir = view_vector(camera.yaw, camera.pitch);
    let Some(level) = level(&*host) else { return };
    if ctrl(&*host) {
        let r = q.range as f64;
        q.selected = Some([0, 1, 2].map(|i| (eye[i] + dir[i] * r).floor() as i32));
    } else {
        let near = match host.crosshair_target() {
            Some(mod_api::CrosshairTarget::Block { pos, hit, .. }) => Some(([pos.x, pos.y, pos.z], hit.face)),
            _ => None,
        };
        let hit = near.map(|(p, f)| {
            let axis = (0..3).find(|i| f[*i] != 0);
            (p, axis.map(|a| (a, f[a])))
        });
        // `RaycastHelper.rayTraceRange(level, player, 75)`: an outline clip, so a torch or a
        // slab is hit by its shape, not its whole cell.
        let hit = hit.or_else(|| {
            let to = [0, 1, 2].map(|i| eye[i] + dir[i] * 75.0);
            let clip = level.clip(&*host, eye, to, mod_api::ClipBlock::Outline, mod_api::ClipFluid::None);
            match clip {
                Some(h) if h.miss => None,
                Some(h) => {
                    let n = face_normal(h.face);
                    let axis = (0..3).find(|i| n[*i] != 0);
                    Some((h.block, axis.map(|a| (a, n[a]))))
                }
                // The host couldn't clip (a column it doesn't hold): whole cells.
                None => walk(eye, dir, 75.0, |p| solid(&*host, level, p).unwrap_or(true)),
            }
        });
        q.selected = hit.map(|(mut p, face)| {
            // A vertical face of a block that can't be replaced selects the block beyond it.
            if let Some((1, s)) = face {
                let replaceable = level
                    .block_state(&*host, p)
                    .and_then(|st| mod_api::backend_of(&*host).and_then(|b| b.block_state_replaceable(st)))
                    .unwrap_or(false);
                if !replaceable {
                    p[1] += s;
                }
            }
            p
        });
    }
    q.face = None;
    if let (Some(a), Some(b)) = (q.first, q.second) {
        let lo = [0, 1, 2].map(|i| a[i].min(b[i]) as f64 - 0.45);
        let hi = [0, 1, 2].map(|i| a[i].max(b[i]) as f64 + 1.45);
        let contains = |p: [f64; 3]| (0..3).all(|i| p[i] >= lo[i] && p[i] < hi[i]);
        let inside = contains(eye);
        let hit = walk(eye, dir, 70.0, |p| inside ^ contains(p.map(|v| v as f64 + 0.5)));
        q.face = hit.and_then(|(_, f)| f).map(|(axis, s)| if inside { (axis, -s) } else { (axis, s) });
    }
}

fn discard(host: &mut dyn ClientHost, q: &mut Quill) {
    q.first = None;
    q.second = None;
    super::status(host, "schematicAndQuill.abort", Vec::new(), None);
}

/// `onMouseInput` for the right button: true when the quill took it.
pub fn interaction_key(host: &mut dyn ClientHost, event: &mut mod_api::InteractionKeyMappingTriggeredEvent) -> bool {
    if event.key != InteractionKey::Use || !active(&*host) || host.mod_screen().is_some() {
        return false;
    }
    let mut q = STATE.lock().unwrap();
    if sneaking(&*host) {
        discard(host, &mut q);
        return true;
    }
    if q.second.is_some() {
        *REQUEST.lock().unwrap() = 1;
        return true;
    }
    let Some(selected) = q.selected else {
        super::status(host, "schematicAndQuill.noTarget", Vec::new(), None);
        return true;
    };
    if q.first.is_some() {
        q.second = Some(selected);
        super::status(host, "schematicAndQuill.secondPos", Vec::new(), None);
    } else {
        q.first = Some(selected);
        super::status(host, "schematicAndQuill.firstPos", Vec::new(), None);
    }
    true
}

/// `mouseScrolled` with ctrl held.
pub fn mouse_scrolled(host: &mut dyn ClientHost, delta: f64) -> bool {
    if !active(&*host) || !ctrl(&*host) {
        return false;
    }
    let mut q = STATE.lock().unwrap();
    if q.second.is_none() {
        q.range = (q.range as f64 + delta).clamp(1.0, 100.0) as i32;
    }
    let (Some((axis, sign)), Some(a), Some(b)) = (q.face, q.first, q.second) else {
        return true;
    };
    let mut lo = [0, 1, 2].map(|i| a[i].min(b[i]) as f64);
    let mut hi = [0, 1, 2].map(|i| a[i].max(b[i]) as f64);
    let mut delta = delta;
    if let Some(camera) = host.camera() {
        let e = camera.position;
        if (0..3).all(|i| e[i] >= lo[i] && e[i] <= hi[i]) {
            delta = -delta;
        }
    }
    let n = if delta > 0.0 { delta.ceil() } else { delta.floor() };
    let mut v = [0.0; 3];
    v[axis] = sign as f64 * n;
    if sign < 0 {
        for i in 0..3 {
            lo[i] -= v[i];
            hi[i] -= v[i];
        }
    }
    let step = sign as f64;
    for i in 0..3 {
        hi[i] = (hi[i] - v[i] * step).max(lo[i]);
    }
    q.first = Some(lo.map(|v| v.floor() as i32));
    q.second = Some(hi.map(|v| v.floor() as i32));
    let size = [0, 1, 2].map(|i| (hi[i] - lo[i]) as i32 + 1);
    super::status(
        host,
        "schematicAndQuill.dimensions",
        size.iter().map(|s| mod_api::Text::literal(s.to_string())).collect(),
        None,
    );
    true
}

pub fn draw(host: &dyn ClientHost, draw: &mut dyn WorldDrawContext) {
    if !active(host) {
        return;
    }
    let q = STATE.lock().unwrap();
    let Some((lo, hi)) = selection_box(&q) else { return };
    let mut lines = Vec::new();
    let pad = 1.0 / 128.0;
    let lo = lo.map(|v| v - pad);
    let hi = hi.map(|v| v + pad);
    box_lines(&mut lines, lo, hi, COLOR, 2.0);
    let _ = draw.lines(&lines);
    // The face ctrl-scroll moves (`highlightFace`).
    if let Some((axis, sign)) = q.face {
        let plane = if sign > 0 { hi[axis] } else { lo[axis] };
        let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
        let corner = |a: f64, b: f64| {
            let mut c = [0.0; 3];
            c[axis] = plane;
            c[u] = a;
            c[v] = b;
            c
        };
        let quad = [corner(lo[u], lo[v]), corner(hi[u], lo[v]), corner(hi[u], hi[v]), corner(lo[u], hi[v])];
        let _ = draw.quads(&[WorldQuad::new(quad, 0x4068_86C5, WorldDepth::Tested)]);
    }
}

pub fn box_lines(lines: &mut Vec<WorldLine>, lo: [f64; 3], hi: [f64; 3], color: u32, width: f32) {
    let c = |i: usize| {
        [
            if i & 1 == 0 { lo[0] } else { hi[0] },
            if i & 2 == 0 { lo[1] } else { hi[1] },
            if i & 4 == 0 { lo[2] } else { hi[2] },
        ]
    };
    for a in 0..8usize {
        for bit in [1usize, 2, 4] {
            if a & bit == 0 {
                lines.push(WorldLine::new(c(a), c(a | bit), color, width, WorldDepth::Tested));
            }
        }
    }
}

// --- Saving. ---

/// `FilesHelper.slug`: lower case, each run of non-word characters one `_`.
pub fn slug(name: &str) -> String {
    let lower = name.to_lowercase();
    let mut out = String::new();
    let mut run = false;
    for c in lower.chars() {
        if c.is_ascii_alphanumeric() || c == '_' {
            out.push(c);
            run = false;
        } else if !run {
            out.push('_');
            run = true;
        }
    }
    out
}

/// `SchematicExport.saveSchematic`'s file name: the fallback for an empty name, then
/// `findFirstValidFilename` (the slug, `_1`, `_2`... until free) and `.nbt`.
pub fn file_name(name: &str, fallback: &str, exists: impl Fn(&str) -> bool) -> String {
    let name = if name.is_empty() { fallback } else { name };
    let base = slug(name);
    let mut i = 0;
    loop {
        let f = if i == 0 { format!("{base}.nbt") } else { format!("{base}_{i}.nbt") };
        if !exists(&f) || i > 9999 {
            return f;
        }
        i += 1;
    }
}

fn save(host: &dyn ClientHost, name: &str, convert: bool) {
    let mut q = STATE.lock().unwrap();
    let (Some(a), Some(b)) = (q.first, q.second) else { return };
    let fallback = ui::plain(host, &ui::lang("schematicAndQuill.fallbackName"));
    let file = file_name(name, &fallback, |f| super::files::exists(host, f));
    OUTBOX.lock().unwrap().push(Export { name: file, corners: vec![a[0], a[1], a[2], b[0], b[1], b[2]], convert });
    q.first = None;
    q.second = None;
}

// --- The prompt. ---

fn new_prompt(host: &dyn ClientHost) -> Prompt {
    let _ = host;
    let mut widgets = Widgets::new();
    let mut field = TextField::new([0.0, 0.0, 131.0, 10.0], 35);
    field.bordered = false;
    field.text_color = 0xFFFF_FFFF;
    let name = widgets.add_text_field(field);
    Prompt { widgets, name, origin: [0.0; 2] }
}

struct Buttons {
    abort: IconButton,
    confirm: IconButton,
    convert: IconButton,
}

fn buttons(o: [f32; 2]) -> Buttons {
    let y = o[1] + 2.0;
    let mut abort = IconButton::new([o[0] + 7.0, y + 53.0], icons::I_TRASH);
    abort.tooltip = vec![ui::lang("action.discard")];
    let mut confirm = IconButton::new([o[0] + 158.0, y + 53.0], icons::I_CONFIRM);
    confirm.tooltip = vec![ui::lang("action.saveToFile")];
    let mut convert = IconButton::new([o[0] + 180.0, y + 53.0], icons::I_SCHEMATIC);
    convert.tooltip = vec![ui::lang("schematicAndQuill.convert")];
    Buttons { abort, confirm, convert }
}

pub fn screen_render(host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
    let mut guard = PROMPT.lock().unwrap();
    let Some(p) = guard.as_mut() else { return };
    if host.mod_screen() != Some("create") {
        return;
    }
    let draw = &mut *event.draw;
    let mouse = event.screen.mouse;
    let bg = textures::SCHEMATIC_PROMPT;
    let [sw, sh] = draw.size();
    draw.fill_gradient([0.0, 0.0, sw, sh], 0xC010_1010, 0xD010_1010);
    let o = [((sw - bg.w) / 2.0).floor(), ((sh - bg.h) / 2.0).floor()];
    p.origin = o;
    bg.draw(draw, o);
    let title = ui::plain(host, &ui::lang("schematicAndQuill.title"));
    let w = draw.text_width(&title);
    draw.text(&title, [o[0] + ((bg.w - 8.0 - w) / 2.0).floor(), o[1] + 4.0], 0xFF50_5050, false);
    if let Some(key) = super::schematic_key()
        && let Some(stack) = mod_api::ItemStack::new(key, 1)
    {
        draw.item_stack(&stack, [o[0] + 22.0, o[1] + 24.0], 16.0);
    }
    if let Some(stack) = super::held(host, super::SCHEMATIC_AND_QUILL) {
        draw.item_stack(&stack, [o[0] + bg.w + 6.0, o[1] + bg.h - 38.0], 48.0);
    }
    if let Some(f) = p.widgets.text_field_mut(p.name) {
        f.rect = [o[0] + 49.0, o[1] + 2.0 + 26.0, 131.0, 10.0];
    }
    if p.widgets.focused().is_none() {
        p.widgets.set_focus(host, Some(p.name));
    }
    let _ = p.widgets.draw(draw, host, mouse);
    let b = buttons(o);
    for button in [&b.abort, &b.confirm, &b.convert] {
        button.draw(draw, mouse, false);
        if button.hovered(mouse) {
            ui::tooltip(draw, &button.tooltip, mouse);
        }
    }
}

fn confirm(host: &dyn ClientHost, p: &Prompt, convert: bool) {
    let name = p.widgets.text_field(p.name).map(|f| f.value().to_owned()).unwrap_or_default();
    save(host, &name, convert);
    *REQUEST.lock().unwrap() = 2;
}

pub fn mouse_pressed(host: &dyn ClientHost, event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> bool {
    let mut guard = PROMPT.lock().unwrap();
    let Some(p) = guard.as_mut() else { return false };
    if host.mod_screen() != Some("create") {
        return false;
    }
    let m = event.screen.mouse;
    let button = event.button;
    let b = buttons(p.origin);
    if b.abort.clicked(m, button) {
        // `discard` then close; the status shows in the next tick.
        let mut q = STATE.lock().unwrap();
        q.first = None;
        q.second = None;
        *REQUEST.lock().unwrap() = 2;
        return true;
    }
    if b.confirm.clicked(m, button) {
        confirm(host, p, false);
        return true;
    }
    if b.convert.clicked(m, button) {
        confirm(host, p, true);
        return true;
    }
    p.widgets.mouse_pressed(host, m, button, 0).handled()
}

pub fn key_pressed(host: &dyn ClientHost, event: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> bool {
    let mut guard = PROMPT.lock().unwrap();
    let Some(p) = guard.as_mut() else { return false };
    if host.mod_screen() != Some("create") {
        return false;
    }
    if event.key == "key.keyboard.enter" || event.key == "key.keyboard.keypad.enter" {
        confirm(host, p, false);
        return true;
    }
    if event.key == "key.keyboard.escape" {
        return false;
    }
    let outcome = p.widgets.key_pressed(host, event.key, event.modifiers);
    if let Outcome::Submitted(_) = outcome {
        confirm(host, p, false);
    }
    true
}

pub fn char_typed(host: &dyn ClientHost, event: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> bool {
    let mut guard = PROMPT.lock().unwrap();
    let Some(p) = guard.as_mut() else { return false };
    if host.mod_screen() != Some("create") {
        return false;
    }
    p.widgets.char_typed(host, event.c).handled()
}

/// Whether the save prompt is open (other screens on the mod screen stand aside).
#[allow(dead_code)]
pub fn prompt_open() -> bool {
    PROMPT.lock().unwrap().is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_are_slugged_and_numbered_past_taken_ones() {
        assert_eq!(slug("My House!  2"), "my_house_2");
        let taken = ["my_house.nbt", "my_house_1.nbt"];
        assert_eq!(file_name("My House", "Schematic", |f| taken.contains(&f)), "my_house_2.nbt");
        assert_eq!(file_name("", "My Schematic", |_| false), "my_schematic.nbt");
    }

    #[test]
    fn a_ray_stops_at_the_first_block_it_enters_and_names_the_face() {
        let hit = walk([0.5, 0.5, 0.5], [1.0, 0.0, 0.0], 10.0, |p| p == [3, 0, 0]);
        assert_eq!(hit, Some(([3, 0, 0], Some((0, -1)))));
    }
}
