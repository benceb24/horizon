//! `PonderUI`: the scene full screen, its title, its texts and input hints, the buttons
//! (identify, previous, close, next, replay, comfy reading), the progress bar with its
//! keyframes, and the tags of the item on the left. Scrolling or A/D change scenes, a click
//! on the bar jumps to a keyframe, Q pauses (identify), and dragging turns the camera
//! (a Horizon addition; Ponder has no free camera).

use std::rc::Rc;

use mod_api::{ClientHost, DrawContext, ItemStack, Text};

use super::draw::{self, States, View, with_alpha};
use super::level::SceneLevel;
use super::registry::{self, Story};
use super::scene::{OverlayKind, Play, Pointing, Script};
use super::selection::{Dir, Util};
use super::tags::{self, PonderTag};
use crate::ui::{Icon, icons};

pub const COLOR_IDLE: (u32, u32) = (0x40FFEEDD, 0x20FFEEDD);
pub const COLOR_HOVER: (u32, u32) = (0x70FFFFFF, 0x30FFFFFF);
pub const COLOR_HIGHLIGHT: (u32, u32) = (0xF0FFFFDD, 0x60FFFFDD);
pub const COLOR_WINDOW_BORDER: (u32, u32) = (0x607A6000, 0x207A6000);
pub const BACKGROUND_FLAT: u32 = 0xFF000000;
pub const BACKGROUND_TRANSPARENT: u32 = 0xDD000000;
pub const COLOR_TEXT: u32 = 0xFFEEEEEE;
pub const COLOR_TEXT_DARKER: u32 = 0xFFA3A3A3;
pub const COLOR_TEXT_ACCENT: u32 = 0xFFDDEEFF;
const BAR_COLORS: (u32, u32) = (0x80AAAADD, 0x50AAAADD);
const NAV_ARROW: u32 = 0xAA9999;

/// The Ponder library's own lines (its `en_us`, MIT): looked up, English otherwise.
pub fn ponder_lang(host: &dyn ClientHost, key: &str, fallback: &str) -> String {
    host.translate(&format!("ponder.{key}")).unwrap_or_else(|| fallback.to_string())
}

pub fn lang(host: &dyn ClientHost, key: &str, fallback: &str) -> String {
    host.translate(key).unwrap_or_else(|| fallback.to_string())
}

/// Splits `text` into lines no wider than `width` (`StringSplitter.splitLines`).
pub fn wrap(draw: &dyn DrawContext, text: &str, width: f32) -> Vec<String> {
    let mut out = Vec::new();
    for para in text.split('\n') {
        let mut line = String::new();
        for word in para.split(' ') {
            let candidate = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if draw.text_width(&candidate) > width && !line.is_empty() {
                out.push(std::mem::take(&mut line));
                line = word.to_string();
            } else {
                line = candidate;
            }
        }
        out.push(line);
    }
    out
}

/// `BoxElement`: a flat background with notched corners and a two-colour gradient border.
#[allow(clippy::too_many_arguments)]
pub fn box_element(draw: &mut dyn DrawContext, x: f32, y: f32, w: f32, h: f32, bg: u32, border: (u32, u32), alpha: f32) {
    let f = 2.0;
    let bg = with_alpha(bg, alpha);
    let (top, bot) = (with_alpha(border.0, alpha), with_alpha(border.1, alpha));
    draw.fill([x - f - 1.0, y - f, w + 2.0 * f + 2.0, h + 2.0 * f], bg);
    draw.fill([x - f, y - f - 1.0, w + 2.0 * f, 1.0], bg);
    draw.fill([x - f, y + h + f, w + 2.0 * f, 1.0], bg);
    draw.fill([x - f, y - f, w + 2.0 * f, 1.0], top);
    draw.fill([x - f, y + h + f - 1.0, w + 2.0 * f, 1.0], bot);
    draw.fill_gradient([x - f, y - f + 1.0, 1.0, h + 2.0 * f - 2.0], top, bot);
    draw.fill_gradient([x + w + f - 1.0, y - f + 1.0, 1.0, h + 2.0 * f - 2.0], top, bot);
}

/// `UIRenderHelper.streak` at angle 0 (rightwards) or 180 (leftwards): a dark band fading out.
fn streak(draw: &mut dyn DrawContext, left: bool, x: f32, y: f32, breadth: f32, length: f32) {
    if length <= 0.0 {
        return;
    }
    let alpha = |t: f32| -> f32 {
        if t < 0.5 {
            0.625 + (0.5 - 0.625) * (t / 0.5)
        } else if t < 0.75 {
            0.5 + (0.0625 - 0.5) * ((t - 0.5) / 0.25)
        } else {
            0.0625 * (1.0 - (t - 0.75) / 0.25)
        }
    };
    let half = (breadth / 2.0).floor();
    let steps = (length / 2.0).ceil().max(1.0) as i32;
    let step = length / steps as f32;
    for i in 0..steps {
        let t = (i as f32 + 0.5) / steps as f32;
        let a = (alpha(t) * 255.0) as u32;
        let px = if left { x - (i as f32 + 1.0) * step } else { x + i as f32 * step };
        draw.fill([px, y - half, step, half * 2.0], (a << 24) | 0x101010);
    }
}

/// `renderSpeechBox`: a box beside `(x, y)` with a divot pointing at it. Returns the box's
/// top left.
#[allow(clippy::too_many_arguments)]
pub fn speech_box(draw: &mut dyn DrawContext, x: f32, y: f32, w: f32, h: f32, highlighted: bool, pointing: Pointing, alpha: f32) -> [f32; 2] {
    let divot = 8.0;
    let distance = 1.0;
    let border = if highlighted { COLOR_HOVER } else { COLOR_IDLE };
    let (bx, by) = match pointing {
        Pointing::Down => (x - (w / 2.0).floor(), y - (h + divot + 1.0 + distance)),
        Pointing::Left => (x + divot + 1.0 + distance, y - (h / 2.0).floor()),
        Pointing::Right => (x - (w + divot + 1.0 + distance), y - (h / 2.0).floor()),
        Pointing::Up => (x - (w / 2.0).floor(), y + divot + 1.0 + distance),
    };
    box_element(draw, bx, by, w, h, BACKGROUND_FLAT, border, alpha);
    // The divot (`SPEECH_TOOLTIP_*`): a small dark triangle with a coloured rim.
    let c = with_alpha(match pointing {
        Pointing::Down => border.1,
        Pointing::Up => border.0,
        _ => mix(border.0, border.1),
    }, alpha);
    let bg = with_alpha(BACKGROUND_FLAT, alpha);
    let (tip, base_a, base_b) = match pointing {
        Pointing::Down => ([x, y - distance], [x - 4.0, y - distance - 6.0], [x + 4.0, y - distance - 6.0]),
        Pointing::Up => ([x, y + distance], [x + 4.0, y + distance + 6.0], [x - 4.0, y + distance + 6.0]),
        Pointing::Left => ([x + distance, y], [x + distance + 6.0, y + 4.0], [x + distance + 6.0, y - 4.0]),
        Pointing::Right => ([x - distance, y], [x - distance - 6.0, y - 4.0], [x - distance - 6.0, y + 4.0]),
    };
    draw.quad([tip, base_a, base_b, tip], c);
    let shrink = |p: [f32; 2]| [p[0] + (tip[0] - p[0]) * 0.25 + (base_a[0] + base_b[0] - 2.0 * tip[0]) * 0.06, p[1] + (tip[1] - p[1]) * 0.25 + (base_a[1] + base_b[1] - 2.0 * tip[1]) * 0.06];
    draw.quad([shrink(tip), shrink(base_a), shrink(base_b), shrink(tip)], bg);
    [bx, by]
}

fn mix(a: u32, b: u32) -> u32 {
    let ch = |s: u32| (((a >> s) & 0xFF) + ((b >> s) & 0xFF)) / 2;
    (ch(24) << 24) | (ch(16) << 16) | (ch(8) << 8) | ch(0)
}

fn mix_rgb(a: u32, b: u32, t: f32) -> u32 {
    let ch = |s: u32| {
        let x = ((a >> s) & 0xFF) as f32;
        let y = ((b >> s) & 0xFF) as f32;
        (x + (y - x) * t) as u32
    };
    0xFF000000 | (ch(16) << 16) | (ch(8) << 8) | ch(0)
}

/// The buttons along the bottom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Identify,
    Left,
    Close,
    Right,
    Replay,
    Slow,
}

impl Button {
    const ALL: [Button; 6] = [Button::Identify, Button::Left, Button::Close, Button::Right, Button::Replay, Button::Slow];

    fn icon(self) -> Icon {
        match self {
            Button::Identify => icons::I_MTD_SCAN,
            Button::Left => icons::I_MTD_LEFT,
            Button::Close => icons::I_MTD_CLOSE,
            Button::Right => icons::I_MTD_RIGHT,
            Button::Replay => icons::I_MTD_REPLAY,
            Button::Slow => icons::I_MTD_SLOW_MODE,
        }
    }

    fn key(self) -> &'static str {
        match self {
            Button::Identify => "q",
            Button::Left => "a",
            Button::Close => "e",
            Button::Right => "d",
            Button::Replay => "s",
            Button::Slow => "",
        }
    }

    fn tooltip(self) -> (&'static str, &'static str) {
        match self {
            Button::Identify => ("ui.identify", "Identify"),
            Button::Left => ("ui.previous", "Previous Scene"),
            Button::Close => ("ui.close", "Close"),
            Button::Right => ("ui.next", "Next Scene"),
            Button::Replay => ("ui.replay", "Replay"),
            Button::Slow => ("ui.slow_text", "Comfy Reading"),
        }
    }

    /// `init`: 20 pixels square, 8 apart, centred on the close button.
    fn rect(self, size: [f32; 2]) -> [f32; 4] {
        let by = size[1] - 51.0;
        let bx = ((size[0] - 20.0) / 2.0).floor() - 86.0;
        let x = match self {
            Button::Identify => bx,
            Button::Left => bx + 58.0,
            Button::Close => bx + 86.0,
            Button::Right => bx + 114.0,
            Button::Replay => bx + 172.0,
            Button::Slow => size[0] - 51.0,
        };
        [x, by, 20.0, 20.0]
    }

    fn hovered(self, size: [f32; 2], m: [f32; 2]) -> bool {
        let r = self.rect(size);
        m[0] >= r[0] - 2.0 && m[1] >= r[1] - 2.0 && m[0] < r[0] + r[2] + 2.0 && m[1] < r[1] + r[3] + 2.0
    }
}

pub struct PonderUi {
    pub item: String,
    pub stack: Option<ItemStack>,
    stories: Vec<Story>,
    pub index: usize,
    pub play: Option<Play>,
    states: States,
    pub identify: bool,
    pub slow: bool,
    pub drag: [f32; 2],
    dragging: bool,
    cooldown: i32,
    finishing_flash: f32,
    prev_finishing_flash: f32,
    finishing_warmup: i32,
    next_up: f32,
    prev_next_up: f32,
    next_up_target: f32,
    next_up_warmup: i32,
    pub frame: u64,
    tags: Vec<&'static PonderTag>,
    tag_fades: Vec<f32>,
    /// Ticks since the screen opened (`fadeIn`).
    age: i32,
    slow_skip: bool,
    hovered_tag: Option<usize>,
    /// Asked to open a tag's screen next tick.
    pub open_tag: Option<&'static str>,
}

impl PonderUi {
    /// `PonderUI.of(stack)`: `None` if the item has no scenes.
    pub fn of(host: &dyn ClientHost, item: &str, stack: Option<ItemStack>, scene: usize) -> Option<PonderUi> {
        let stories = registry::get().stories(item).to_vec();
        if stories.is_empty() {
            return None;
        }
        let tags = tags::of_item(item);
        let mut ui = PonderUi {
            item: item.to_string(),
            stack: stack.or_else(|| crate::processing::items::stack_of(host, item, 1)),
            index: scene.min(stories.len() - 1),
            stories,
            play: None,
            states: States::default(),
            identify: false,
            slow: false,
            drag: [0.0; 2],
            dragging: false,
            cooldown: 0,
            finishing_flash: 0.0,
            prev_finishing_flash: 0.0,
            finishing_warmup: 0,
            next_up: 0.0,
            prev_next_up: 0.0,
            next_up_target: 0.0,
            next_up_warmup: 0,
            frame: 0,
            tag_fades: vec![0.0; tags.len()],
            tags,
            age: 0,
            slow_skip: false,
            hovered_tag: None,
            open_tag: None,
        };
        ui.load(host);
        Some(ui)
    }

    pub fn scene_count(&self) -> usize {
        self.stories.len()
    }

    /// Compiles the current story board (`PonderStoryBoard.program`) and starts it.
    fn load(&mut self, host: &dyn ClientHost) {
        let story = self.stories[self.index];
        let level = SceneLevel::load(host, story.schematic).unwrap_or_else(|| SceneLevel::empty([5, 5, 5]));
        let util = Util { size: level.size };
        let mut b = super::builder::SceneBuilder::new(host, util, story.schematic);
        (story.build)(&mut b, &util);
        let script: Script = b.finish();
        self.play = Some(Play::new(Rc::new(script), level));
        self.finishing_flash = 0.0;
        self.prev_finishing_flash = 0.0;
        self.next_up = 0.0;
        self.next_up_target = 0.0;
    }

    pub fn title(&self, host: &dyn ClientHost) -> String {
        self.play.as_ref().map(|p| lang(host, &p.script.header_key(), &p.script.title)).unwrap_or_default()
    }

    fn title_of(&self, host: &dyn ClientHost, i: usize) -> String {
        if i == self.index {
            return self.title(host);
        }
        // Another scene's title: compile it to learn its id (cheap; no level needed).
        let story = self.stories[i];
        let util = Util { size: [5, 5, 5] };
        let mut b = super::builder::SceneBuilder::new(host, util, story.schematic);
        (story.build)(&mut b, &util);
        let s = b.finish();
        lang(host, &s.header_key(), &s.title)
    }

    /// `tick`.
    pub fn tick(&mut self, host: &dyn ClientHost) {
        self.age += 1;
        self.frame += 1;
        self.prev_finishing_flash = self.finishing_flash;
        self.finishing_flash *= 0.85;
        self.prev_next_up = self.next_up;
        self.next_up += (self.next_up_target - self.next_up) * 0.25;
        if self.cooldown > 0 {
            self.cooldown -= 1;
        }
        for (i, f) in self.tag_fades.iter_mut().enumerate() {
            let target = if self.hovered_tag == Some(i) { 1.0 } else { 0.0 };
            *f += (target - *f) * 0.5;
        }
        if self.identify {
            return;
        }
        let Some(play) = self.play.as_mut() else { return };
        // `comfyReading`: while a text shows, the scene runs at half speed.
        if self.slow && play.overlays.iter().any(|o| matches!(o.kind, OverlayKind::Text(_))) {
            self.slow_skip = !self.slow_skip;
            if self.slow_skip {
                return;
            }
        }
        play.tick(host);
        if play.current == play.total - 1 {
            self.finishing_warmup = 30;
            self.next_up_warmup = 50;
        }
        if self.finishing_warmup > 0 {
            self.finishing_warmup -= 1;
            if self.finishing_warmup == 0 {
                self.finishing_flash = 1.0;
                self.prev_finishing_flash = 1.0;
            }
        }
        if self.next_up_warmup > 0 {
            self.next_up_warmup -= 1;
            if self.next_up_warmup == 0 {
                self.next_up_target = 1.0;
            }
        }
        if !play.finished {
            self.next_up_target = 0.0;
        }
    }

    /// `scroll`: the next or previous scene.
    pub fn scroll(&mut self, host: &dyn ClientHost, forward: bool) -> bool {
        let next = if forward { self.index + 1 } else { self.index.wrapping_sub(1) };
        if next >= self.stories.len() {
            return false;
        }
        self.index = next;
        self.identify = false;
        self.drag = [0.0; 2];
        self.load(host);
        true
    }

    pub fn replay(&mut self) {
        self.identify = false;
        if let Some(p) = self.play.as_mut() {
            p.begin();
        }
    }

    /// `seekToTime`.
    pub fn seek(&mut self, host: &dyn ClientHost, time: i32) {
        if let Some(p) = self.play.as_mut() {
            p.seek(host, time);
        }
        if time != 0 {
            self.cooldown = 15;
        }
    }

    fn bar_rect(size: [f32; 2]) -> [f32; 4] {
        let px = (size[0] / 2.0).floor() - 110.0;
        let py = size[1] - 51.0 + 24.0;
        [px, py, size[0] - 2.0 * px, 1.0]
    }

    fn bar_hovered(size: [f32; 2], m: [f32; 2]) -> bool {
        let r = Self::bar_rect(size);
        m[0] >= r[0] - 2.0 && m[0] < r[0] + r[2] + 2.0 && m[1] >= r[1] - 4.0 && m[1] < r[1] + 6.0
    }

    /// `getHoveredKeyframeIndex`: -1 for the start, `count` for the end.
    fn hovered_keyframe(&self, size: [f32; 2], mx: f32) -> i32 {
        let Some(p) = self.play.as_ref() else { return -1 };
        let r = Self::bar_rect(size);
        let total = p.total.max(1);
        let at = ((mx - r[0]) / (r[2] + 4.0) * total as f32) as i32;
        let count = p.keyframes.len() as i32;
        let last = p.keyframes.last().copied().unwrap_or(0);
        let to_end = total - at;
        let to_last = at - last;
        if to_end > 0 && to_end < to_last / 2 {
            return count;
        }
        let mut found = -1;
        for (i, &k) in p.keyframes.iter().enumerate() {
            if k > at {
                break;
            }
            found = i as i32;
        }
        found
    }

    fn tag_rect(i: usize) -> [f32; 4] {
        [31.0, 81.0 + i as f32 * 30.0, 20.0, 20.0]
    }

    pub fn mouse_pressed(&mut self, host: &dyn ClientHost, size: [f32; 2], m: [f32; 2], button: i32) -> Option<Action> {
        if button == 1 {
            self.dragging = true;
            return None;
        }
        if button != 0 {
            return None;
        }
        for b in Button::ALL {
            if b.hovered(size, m) {
                return self.press(host, b);
            }
        }
        if Self::bar_hovered(size, m) {
            let p = self.play.as_ref()?;
            let i = self.hovered_keyframe(size, m[0]);
            let count = p.keyframes.len() as i32;
            let time = if i == -1 {
                0
            } else if i == count {
                p.total
            } else {
                p.keyframes[i as usize]
            };
            self.seek(host, time);
            return None;
        }
        for (i, t) in self.tags.iter().enumerate() {
            if crate::ui::inside(m, Self::tag_rect(i)) {
                return Some(Action::OpenTag(t.id));
            }
        }
        self.dragging = true;
        None
    }

    pub fn mouse_released(&mut self) {
        self.dragging = false;
    }

    pub fn mouse_dragged(&mut self, delta: [f32; 2]) {
        if self.dragging {
            self.drag[0] += delta[0] * 0.75;
            self.drag[1] = (self.drag[1] + delta[1] * 0.5).clamp(-60.0, 50.0);
        }
    }

    pub fn press(&mut self, host: &dyn ClientHost, b: Button) -> Option<Action> {
        match b {
            Button::Identify => {
                self.identify = !self.identify;
            }
            Button::Left => {
                self.scroll(host, false);
            }
            Button::Right => {
                self.scroll(host, true);
            }
            Button::Close => return Some(Action::Close),
            Button::Replay => self.replay(),
            Button::Slow => self.slow = !self.slow,
        }
        None
    }

    /// `keyPressed`: GLFW key codes.
    pub fn key(&mut self, host: &dyn ClientHost, key: &str) -> Option<Action> {
        match key {
            "key.keyboard.q" => self.press(host, Button::Identify),
            "key.keyboard.a" | "key.keyboard.left" => self.press(host, Button::Left),
            "key.keyboard.d" | "key.keyboard.right" => self.press(host, Button::Right),
            "key.keyboard.s" => self.press(host, Button::Replay),
            "key.keyboard.e" | "key.keyboard.escape" => Some(Action::Close),
            _ => None,
        }
    }

    /// `render`.
    pub fn render(&mut self, host: &dyn ClientHost, draw: &mut dyn DrawContext, m: [f32; 2], frame_partial: f32) {
        let size = draw.size();
        let partial = if self.identify || self.cooldown > 0 { 1.0 } else { frame_partial };
        let fade = ((self.age as f32 + partial) / 10.0).clamp(0.0, 1.0);
        draw.fill_gradient([0.0, 0.0, size[0], size[1]], 0xC0101010, 0xD0101010);

        if let Some(play) = self.play.as_ref() {
            let view = View::of(play, partial, [0.0, 0.0, size[0], size[1]], self.drag[0], self.drag[1]);
            let flash = self.prev_finishing_flash + (self.finishing_flash - self.prev_finishing_flash) * partial;
            plate_shadow(draw, play, &view, flash);
            draw::draw_world(host, draw, play, &view, &mut self.states, partial);
            if !self.identify {
                self.render_overlays(host, draw, play, &view, partial);
            } else {
                self.render_identify(host, draw, play, &view, m);
            }
        }

        // Breadcrumb arrows behind the buttons (`UIRenderHelper.breadcrumbArrow`).
        let by = size[1] - 51.0;
        let w2 = (size[0] / 2.0).floor();
        arrow(draw, w2 - 20.0, by, 20.0, 5.0, 64, 32);
        arrow(draw, w2 + 20.0, by, -20.0, -5.0, 64, 32);
        arrow(draw, w2 - 90.0, by, 70.0, 5.0, 64, 16);
        arrow(draw, w2 + 90.0, by, -70.0, -5.0, 64, 16);

        self.render_title(host, draw, fade);
        self.render_buttons(host, draw, size, m, fade);
        self.render_bar(draw, size, m, partial);
        self.render_tags(host, draw, m, fade);
        self.render_next_up(host, draw, size, m, partial);
    }

    fn render_title(&self, host: &dyn ClientHost, draw: &mut dyn DrawContext, fade: f32) {
        let title = self.title(host);
        let max = 180.0;
        let lines = wrap(draw, &title, max);
        let title_width = lines.iter().map(|l| draw.text_width(l)).fold(0.0f32, f32::max).min(max);
        let streak_h = 26.0 + lines.len() as f32 * 9.0;
        let streak_w = 70.0 + title_width;
        let (x, y) = (55.0, 19.0);
        streak(draw, false, x, y + (streak_h / 2.0).floor(), streak_h, (streak_w * fade).floor());
        streak(draw, true, x, y + (streak_h / 2.0).floor(), streak_h, (30.0 * fade).floor());
        box_element(draw, x - 34.0, y + 2.0, 30.0, 30.0, BACKGROUND_FLAT, COLOR_IDLE, 1.0);
        if let Some(stack) = &self.stack {
            draw.item_stack(stack, [x - 35.0, y + 1.0], 32.0);
        }
        let pondering = ponder_lang(host, "ui.pondering", "Pondering about...");
        draw.text(&pondering, [x + 4.0, y + 6.0], COLOR_TEXT_DARKER, false);
        for (i, l) in lines.iter().enumerate() {
            draw.text(l, [x + 4.0, y + 20.0 + 9.0 * i as f32], with_alpha(COLOR_TEXT, fade.max(0.05)), false);
        }
    }

    fn render_buttons(&self, host: &dyn ClientHost, draw: &mut dyn DrawContext, size: [f32; 2], m: [f32; 2], fade: f32) {
        let finished = self.play.as_ref().is_some_and(|p| p.finished);
        for b in Button::ALL {
            let r = b.rect(size);
            let hovered = b.hovered(size, m);
            let mut alpha = fade;
            if b == Button::Left && self.index == 0 || b == Button::Right && self.index + 1 >= self.stories.len() {
                alpha = 0.0;
            }
            if alpha < 0.1 {
                continue;
            }
            let lit = match b {
                Button::Identify => self.identify,
                Button::Slow => self.slow,
                Button::Right => finished,
                _ => false,
            };
            let border = if lit {
                COLOR_HIGHLIGHT
            } else if hovered {
                COLOR_HOVER
            } else {
                COLOR_IDLE
            };
            box_element(draw, r[0], r[1], r[2], r[3], BACKGROUND_TRANSPARENT, border, alpha);
            b.icon().draw(draw, [r[0] + 2.0, r[1] + 2.0]);
            let key = b.key();
            if !key.is_empty() {
                let w = draw.text_width(key);
                draw.text(key, [r[0] + 10.0 + 8.0 - w / 2.0, r[1] + 14.0], with_alpha(COLOR_TEXT_DARKER, alpha), true);
            }
            if hovered {
                let (k, f) = b.tooltip();
                let t = ponder_lang(host, k, f);
                let w = draw.text_width(&t);
                let cx = if b == Button::Slow { r[0] + 5.0 } else { r[0] + 10.0 };
                draw.text(&t, [cx - (w / 2.0).floor(), size[1] - 16.0], COLOR_TEXT_DARKER, true);
            }
        }
    }

    fn render_bar(&self, draw: &mut dyn DrawContext, size: [f32; 2], m: [f32; 2], partial: f32) {
        let Some(play) = self.play.as_ref() else { return };
        let r = Self::bar_rect(size);
        box_element(draw, r[0], r[1], r[2], r[3], BACKGROUND_FLAT, COLOR_IDLE, 1.0);
        let progress = play.progress(partial);
        let (ox, oy) = (r[0] - 2.0, r[1] - 2.0);
        let filled = (r[2] + 4.0) * progress;
        draw.fill([ox, oy + 1.0, filled, 2.0], BAR_COLORS.0);
        draw.fill([ox, oy + 3.0, filled, 1.0], BAR_COLORS.1);
        let hovered = Self::bar_hovered(size, m);
        let hover_index = if hovered { self.hovered_keyframe(size, m[0]) } else { -2 };
        let hover = (with_alpha(COLOR_HOVER.0 | 0xFF000000, 224.0 / 255.0), with_alpha(COLOR_HOVER.1 | 0xFF000000, 224.0 / 255.0));
        let idle = (with_alpha(COLOR_HOVER.0 | 0xFF000000, 112.0 / 255.0), with_alpha(COLOR_HOVER.1 | 0xFF000000, 112.0 / 255.0));
        let keyframe = |draw: &mut dyn DrawContext, time: i32, pos: f32, selected: bool| {
            let (c1, c2) = if selected { hover } else { idle };
            let h = if selected { 8.0 } else { 4.0 };
            if selected {
                draw.fill_gradient([ox + pos, oy + 9.0, 2.0, h], c2, c1);
                let (text, off) = if play.current < time { (">", -2.0 - draw.text_width(">")) } else { ("<", 4.0) };
                draw.text(text, [ox + pos + off, oy + 10.0], c2, false);
            }
            draw.fill_gradient([ox + pos, oy, 2.0, 1.0 + h], c1, c2);
        };
        if hover_index == -1 {
            keyframe(draw, 0, 0.0, true);
        } else if hover_index == play.keyframes.len() as i32 {
            keyframe(draw, play.total, r[2] + 4.0, true);
        }
        for (i, &k) in play.keyframes.iter().enumerate() {
            let pos = (k as f32 / play.total.max(1) as f32 * (r[2] + 2.0)).floor();
            keyframe(draw, k, pos, i as i32 == hover_index);
        }
    }

    fn render_tags(&mut self, host: &dyn ClientHost, draw: &mut dyn DrawContext, m: [f32; 2], fade: f32) {
        let story_tags: &[&str] = self.stories.get(self.index).map(|s| s.tags).unwrap_or(&[]);
        self.hovered_tag = None;
        for (i, tag) in self.tags.iter().enumerate() {
            let r = Self::tag_rect(i);
            let hovered = crate::ui::inside(m, [r[0] - 2.0, r[1] - 2.0, r[2] + 4.0, r[3] + 4.0]);
            if hovered {
                self.hovered_tag = Some(i);
            }
            let lit = story_tags.contains(&tag.id);
            let border = if lit {
                COLOR_HIGHLIGHT
            } else if hovered {
                COLOR_HOVER
            } else {
                COLOR_IDLE
            };
            let y = r[1] + 5.0 * (1.0 - fade);
            box_element(draw, r[0], y, r[2], r[3], BACKGROUND_TRANSPARENT, border, fade.max(0.1) * if lit || hovered { 1.0 } else { 0.6 });
            if let Some(stack) = crate::processing::items::stack_of(host, tag.icon, 1) {
                draw.item_stack(&stack, [r[0] + 2.0, y + 2.0], 16.0);
            }
            let fw = 200.0 * self.tag_fades.get(i).copied().unwrap_or(0.0);
            if fw > 1.0 {
                let x = r[0] + r[2] + 4.0;
                streak(draw, false, x, y - 2.0 + 12.0, 26.0, fw);
                let title = lang(host, &format!("create.ponder.tag.{}", tag.id), tag.title);
                let _ = draw.push_clip([x, 0.0, fw, draw.size()[1]]);
                draw.text(&title, [x + 3.0, y - 2.0 + 8.0], COLOR_TEXT_ACCENT, false);
                let _ = draw.pop_clip();
            }
        }
    }

    fn render_next_up(&self, host: &dyn ClientHost, draw: &mut dyn DrawContext, size: [f32; 2], m: [f32; 2], partial: f32) {
        let Some(play) = self.play.as_ref() else { return };
        if !play.finished || self.index + 1 >= self.stories.len() || !play.next_up {
            return;
        }
        let v = self.prev_next_up + (self.next_up - self.prev_next_up) * partial;
        if v <= 0.0625 {
            return;
        }
        let r = Button::Right.rect(size);
        let x = r[0] + 10.0;
        let y = r[1] - 6.0 + v * 5.0;
        let next_title = self.title_of(host, self.index + 1);
        let label = ponder_lang(host, "ui.next_up", "Up Next:");
        let w = draw.text_width(&next_title).max(draw.text_width(&label)) + 5.0;
        speech_box(draw, x, y, w, 20.0, Button::Right.hovered(size, m), Pointing::Down, 1.0);
        let lw = draw.text_width(&label);
        draw.text(&label, [x - (lw / 2.0).floor(), y - 29.0], COLOR_TEXT_DARKER, true);
        let tw = draw.text_width(&next_title);
        draw.text(&next_title, [x - (tw / 2.0).floor(), y - 19.0], COLOR_TEXT, true);
    }

    fn render_overlays(&self, host: &dyn ClientHost, draw: &mut dyn DrawContext, play: &Play, view: &View, partial: f32) {
        let size = draw.size();
        for o in &play.overlays {
            let fade = o.prev_fade + (o.fade - o.prev_fade) * partial;
            if fade < 0.0625 {
                continue;
            }
            match &o.kind {
                OverlayKind::Text(t) => {
                    // `TextWindowElement.render`.
                    let text = lang(host, &t.key, &t.fallback);
                    let anchor = match t.point_at {
                        Some(v) => view.project(v),
                        None => [size[0] / 2.0, (size[1] - 200.0) / 2.0 + t.y - 8.0],
                    };
                    let py = anchor[1].floor();
                    let ydiff = (size[1] / 2.0 - anchor[1] - 10.0) / 100.0;
                    let mut target_x = size[0] * (0.75 + (0.625 - 0.75) * (ydiff * ydiff).min(1.0));
                    if t.near {
                        target_x = target_x.min(anchor[0] + 50.0);
                    }
                    target_x = target_x.floor();
                    let text_width = (size[0] - target_x).min(180.0);
                    let lines = wrap(draw, &text, text_width);
                    let box_w = lines.iter().map(|l| draw.text_width(l)).fold(0.0f32, f32::max);
                    let box_h = lines.len() as f32 * 9.0;
                    box_element(draw, target_x - 10.0, py + 3.0, box_w, box_h - 1.0, BACKGROUND_FLAT, COLOR_WINDOW_BORDER, 1.0);
                    let brighter = mix_rgb(t.palette.argb(), 0xFFFFFFDD, 0.5);
                    if t.point_at.is_some() {
                        let len = (target_x - anchor[0]) * fade;
                        let (x0, w) = if len >= 0.0 { (anchor[0], len) } else { (anchor[0] + len, -len) };
                        draw.fill([x0, py, w, 1.0], brighter);
                        draw.fill_gradient([x0, py + 1.0, w, 1.0], 0xFF494949, 0xFF393939);
                    }
                    let color = with_alpha(brighter, fade.max(0.1));
                    for (i, l) in lines.iter().enumerate() {
                        draw.text(l, [target_x - 10.0, py + 3.0 + 9.0 * i as f32], color, false);
                    }
                }
                OverlayKind::Input(spec) => {
                    // `InputWindowElement.render`.
                    let (xf, yf) = match spec.pointing {
                        Pointing::Right => (-1.0, 0.0),
                        Pointing::Left => (1.0, 0.0),
                        Pointing::Down => (0.0, -1.0),
                        Pointing::Up => (0.0, 1.0),
                    };
                    let slide = 10.0 * (1.0 - fade);
                    let at = view.project(spec.at);
                    let key_text = spec.key.map(|(k, f)| lang(host, k, f)).unwrap_or_default();
                    let key_w = if spec.key.is_some() { draw.text_width(&key_text) } else { 0.0 };
                    let mut w = key_w;
                    let mut h = 0.0;
                    if spec.icon.is_some() {
                        w += 24.0;
                        h = 24.0;
                    }
                    if spec.item.is_some() {
                        w += 24.0;
                        h = 24.0;
                    }
                    let origin = speech_box(draw, at[0] + xf * slide, at[1] + yf * slide, w, h, false, spec.pointing, fade);
                    if spec.key.is_some() {
                        draw.text(&key_text, [origin[0] + 2.0, origin[1] + ((h - 9.0) / 2.0 + 2.0).floor()], with_alpha(0xFFEEEEEE, fade), false);
                    }
                    if let Some(icon) = spec.icon {
                        draw.sprite(Icon::SHEET, [icon.u, icon.v, 16.0, 16.0], [origin[0] + key_w, origin[1], 24.0, 24.0], None);
                    }
                    if let Some(item) = spec.item.as_ref().and_then(|i| i.stack(host)) {
                        let x = origin[0] + key_w + if spec.icon.is_some() { 24.0 } else { 0.0 };
                        draw.item_stack(&item, [x, origin[1]], 24.0);
                    }
                }
            }
        }
    }

    /// Identify mode: the hovered block's name, or the hint.
    fn render_identify(&self, host: &dyn ClientHost, draw: &mut dyn DrawContext, play: &Play, view: &View, m: [f32; 2]) {
        let size = draw.size();
        if m[1] >= size[1] - 80.0 {
            return;
        }
        let mut best: Option<([i32; 3], f32)> = None;
        for s in play.sections.values().filter(|s| s.visible) {
            let (_, t) = s.pose(1.0);
            for p in s.selection.iter() {
                if play.level.is_air(p) {
                    continue;
                }
                let c = [p[0] as f64 + 0.5 + t[0], p[1] as f64 + 0.5 + t[1], p[2] as f64 + 0.5 + t[2]];
                let at = view.project(c);
                let d = ((at[0] - m[0]).powi(2) + (at[1] - m[1]).powi(2)).sqrt();
                if d < view.scale * 0.55 {
                    let depth = view_depth(view, c);
                    if best.is_none_or(|(_, bd)| depth > bd) {
                        best = Some((p, depth));
                    }
                }
            }
        }
        let lines: Vec<Text> = match best.and_then(|(p, _)| play.level.state(p)) {
            Some(state) => {
                let (ns, path) = state.name.split_once(':').unwrap_or(("minecraft", &state.name));
                vec![Text::translate(format!("block.{ns}.{path}"), Vec::new())]
            }
            None => {
                let hint = ponder_lang(host, "ui.identify_mode", "Identify mode active.\nUnpause with [%1$s]").replace("%1$s", "Q");
                wrap(draw, &hint, size[0] / 3.0).into_iter().map(Text::literal).collect()
            }
        };
        crate::ui::tooltip(draw, &lines, m);
    }

    /// Which tags the item belongs to.
    pub fn tags(&self) -> &[&'static PonderTag] {
        &self.tags
    }
}

fn view_depth(view: &View, p: [f64; 3]) -> f32 {
    // Larger is nearer the viewer: along the view direction.
    let (sy, cy) = view.yaw.to_radians().sin_cos();
    let v = [p[0] as f32 - view.center[0], p[1] as f32 - view.center[1], p[2] as f32 - view.center[2]];
    let z = -v[0] * sy + v[2] * cy;
    let (sp, cp) = (-view.pitch).to_radians().sin_cos();
    -(v[1] * sp + z * cp)
}

/// `breadcrumbArrow`: a translucent arrow shape behind a row of buttons.
fn arrow(draw: &mut dyn DrawContext, x: f32, y: f32, width: f32, indent: f32, a1: u32, a2: u32) {
    let x0 = x - indent;
    let (h, h2) = (20.0, 10.0);
    let c1 = (a1 << 24) | NAV_ARROW;
    let c2 = (a2 << 24) | NAV_ARROW;
    let c = mix(c1, c2);
    let p = |dx: f32, dy: f32| [x0 + dx, y + dy];
    draw.quad([p(0.0, h2), p(indent, 0.0), p(indent, h), p(0.0, h2)], c1);
    draw.quad([p(indent, 0.0), p(width, 0.0), p(width, h), p(indent, h)], c);
    draw.quad([p(width, 0.0), p(width + indent, 0.0), p(width, h2), p(width, h2)], c2);
    draw.quad([p(width, h2), p(width + indent, h), p(width, h), p(width, h2)], c2);
}

/// The shadow hanging under the base plate (`renderScene`'s four gradients), flashing when
/// the scene ends.
fn plate_shadow(draw: &mut dyn DrawContext, play: &Play, view: &View, flash: f32) {
    let s = &play.script;
    if !s.shadow {
        return;
    }
    let (x0, z0) = (s.base_x as f32, s.base_z as f32);
    let n = s.base_size as f32;
    let corners = [[x0, z0], [x0 + n, z0], [x0 + n, z0 + n], [x0, z0 + n]];
    let mut quads = Vec::new();
    let bands = 8;
    for side in 0..4 {
        let a = corners[side];
        let b = corners[(side + 1) % 4];
        for i in 0..bands {
            let t0 = i as f32 / bands as f32;
            let t1 = (i + 1) as f32 / bands as f32;
            let alpha = 0.4 * (1.0 - (t0 + t1) / 2.0);
            let argb = ((alpha * 255.0) as u32) << 24;
            let (y0, y1) = (-4.0 * t0, -4.0 * t1);
            quads.push(mod_api::SceneOverlay::quad(
                [[a[0], y0, a[1]], [b[0], y0, b[1]], [b[0], y1, b[1]], [a[0], y1, a[1]]],
                argb,
                mod_api::SceneDepth::Tested,
            ));
        }
        if flash > 0.0 {
            let f = flash * 0.9;
            let mut fl = f * f * 2.0 - 1.0;
            fl = 1.0 - fl * fl;
            if fl > 0.0 {
                let h = 0.5 + fl * 0.75;
                quads.push(mod_api::SceneOverlay::quad(
                    [[a[0], 0.0, a[1]], [b[0], 0.0, b[1]], [b[0], h, b[1]], [a[0], h, a[1]]],
                    with_alpha(0xAAC6FFC9, f),
                    mod_api::SceneDepth::Tested,
                ));
            }
        }
    }
    let _ = draw.draw_scene_with_overlays(view.rect, &mod_api::Scene::new(Vec::new()), view.scene_view(), &quads);
}

pub enum Action {
    Close,
    OpenTag(&'static str),
}

/// The default `Dir` used where a scene leaves one out.
pub const DEFAULT_DIR: Dir = Dir::Down;
