//! Train controls on the client: `ControlsHandler` (the held keys, sent to the server and held
//! off the player while controlling) and `TrainHUD` (speed bar, throttle, prompt, direction
//! arrow; scroll sets the throttle; the sprint key blows the whistle).
//!
//! Keys are read in `movement_input` (the player's raw movement keys, before they move the
//! player) and cleared there, as Create's `kb.setDown(false)` does; the tick sends them.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

use mod_api::{ClientHost, Flow, Text, VarInt};

use super::controls::{self, Honk, Hud, Input};
use crate::ui::Tex;

/// `ControlsHandler.PACKET_RATE`.
const PACKET_RATE: i32 = 5;

const SPEED_BG: Tex = Tex { sheet: "create:gui/widgets", x: 0.0, y: 190.0, w: 182.0, h: 5.0 };
const SPEED: Tex = Tex { sheet: "create:gui/widgets", x: 0.0, y: 185.0, w: 182.0, h: 5.0 };
const THROTTLE: Tex = Tex { sheet: "create:gui/widgets", x: 0.0, y: 195.0, w: 182.0, h: 5.0 };
const THROTTLE_POINTER: Tex = Tex { sheet: "create:gui/widgets", x: 0.0, y: 209.0, w: 6.0, h: 9.0 };
const FRAME: Tex = Tex { sheet: "create:gui/widgets", x: 0.0, y: 200.0, w: 186.0, h: 7.0 };
const DIRECTION: Tex = Tex { sheet: "create:gui/widgets", x: 77.0, y: 165.0, w: 28.0, h: 20.0 };
const PROMPT_L: Tex = Tex { sheet: "create:gui/widgets", x: 8.0, y: 209.0, w: 3.0, h: 16.0 };
const PROMPT_R: Tex = Tex { sheet: "create:gui/widgets", x: 11.0, y: 209.0, w: 3.0, h: 16.0 };
const PROMPT: Tex = Tex { sheet: "create:gui/widgets", x: 0.0, y: 230.0, w: 256.0, h: 16.0 };

/// `LerpedFloat` with an exponential chaser: value, previous value.
#[derive(Clone, Copy, Default)]
struct Lerp {
    value: f32,
    prev: f32,
}

impl Lerp {
    /// `chase(target, speed, Chaser.EXP)` + `tickChaser`.
    fn chase(&mut self, target: f32, speed: f32) {
        self.prev = self.value;
        let diff = target - self.value;
        let step = diff * speed;
        self.value = if diff.abs() < 1e-3 { target } else { self.value + step };
    }

    fn get(&self, partial: f32) -> f32 {
        self.prev + (self.value - self.prev) * partial
    }
}

/// What a train looks like to this client (`TrainHUDUpdatePacket.Clientbound`).
#[derive(Clone, Copy, Default)]
pub struct TrainView {
    pub speed: f64,
    pub throttle: f64,
    /// `fuelTicks`, for the speed bar's scale.
    pub fuel: i32,
}

#[derive(Default)]
struct State {
    /// The controlled carriage, controls position, train and its name.
    structure: u64,
    local: [i32; 3],
    train: String,
    pressed: BTreeSet<i32>,
    cooldown: i32,
    edited_throttle: Option<f64>,
    hud_cooldown: i32,
    honk_cooldown: i32,
    used_to_honk: bool,
    speed: Lerp,
    throttle: Lerp,
    prompt_size: Lerp,
    /// The keys `movement_input` saw this tick (0..5) and the sprint key.
    seen: BTreeSet<i32>,
    sprint: bool,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
/// The trains the server told this client about.
static TRAINS: Mutex<BTreeMap<String, TrainView>> = Mutex::new(BTreeMap::new());
/// The prompt (`currentPrompt`) and its keep-alive.
static PROMPT_NOW: Mutex<Option<(controls::Prompt, i32)>> = Mutex::new(None);

/// The train this client drives, if any (for the sounds and checks).
pub fn controlling() -> Option<(u64, String)> {
    STATE.lock().unwrap().as_ref().map(|s| (s.structure, s.train.clone()))
}

/// What the lever animation needs of the driver: the carriage, controls, held keys and speed.
pub struct Driving {
    pub structure: u64,
    pub local: [i32; 3],
    pub pressed: BTreeSet<i32>,
    /// Blocks a tick, negative backwards (the HUD's).
    pub speed: f64,
}

pub fn driving() -> Option<Driving> {
    let guard = STATE.lock().unwrap();
    let s = guard.as_ref()?;
    Some(Driving { structure: s.structure, local: s.local, pressed: s.pressed.clone(), speed: train_view(&s.train).speed })
}

pub fn train_view(train: &str) -> TrainView {
    TRAINS.lock().unwrap().get(train).copied().unwrap_or_default()
}

/// `ControlsHandler.startControlling` / `stopControlling`, as the server says.
pub fn receive_control(host: &mut dyn ClientHost, p: &controls::Control) {
    let mut state = STATE.lock().unwrap();
    if p.start {
        *state = Some(State {
            structure: p.structure as u64,
            local: [p.x.0, p.y.0, p.z.0],
            train: p.train.clone(),
            hud_cooldown: 5,
            honk_cooldown: 5,
            ..State::default()
        });
        let line = Text::translate("create.contraption.controls.start_controlling", vec![Text::literal(p.name.clone())]);
        let _ = host.show_action_bar(line);
    } else if state.as_ref().is_some_and(|s| s.structure == p.structure as u64) {
        *state = None;
        let _ = host.show_action_bar(Text::translate("create.contraption.controls.stop_controlling", Vec::new()));
    }
}

pub fn receive_hud(p: &Hud) {
    let mut trains = TRAINS.lock().unwrap();
    let t = trains.entry(p.train.clone()).or_default();
    if let Some(th) = p.throttle {
        t.throttle = th;
    }
    t.speed = p.speed;
    t.fuel = p.fuel;
}

pub fn receive_prompt(p: &controls::Prompt) {
    *PROMPT_NOW.lock().unwrap() = Some((p.clone(), 30));
}

/// Reads the movement keys and holds them off the player while controlling.
pub fn movement_input(_host: &dyn ClientHost, event: &mut mod_api::MovementInputEvent) {
    let mut guard = STATE.lock().unwrap();
    let Some(s) = guard.as_mut() else { return };
    s.seen.clear();
    for (i, down) in
        [event.forward_key, event.backward_key, event.left_key, event.right_key, event.jump, event.sneak].into_iter().enumerate()
    {
        if down {
            s.seen.insert(i as i32);
        }
    }
    s.sprint = event.sprint;
    event.forward_key = false;
    event.backward_key = false;
    event.left_key = false;
    event.right_key = false;
    event.forward = 0.0;
    event.strafe = 0.0;
    event.jump = false;
    event.sneak = false;
    event.sprint = false;
}

fn send(host: &mut dyn ClientHost, s: &State, keys: &BTreeSet<i32>, press: bool, stop: bool) {
    if let Some(t) = controls::SEND_INPUT.get() {
        let p = Input {
            keys: keys.iter().copied().collect(),
            press,
            structure: s.structure as i64,
            x: VarInt(s.local[0]),
            y: VarInt(s.local[1]),
            z: VarInt(s.local[2]),
            stop,
        };
        let _ = t.send(host, &p);
    }
}

/// `ControlsHandler.tick` + `TrainHUD.tick`.
pub fn tick(host: &mut dyn ClientHost) {
    {
        let mut prompt = PROMPT_NOW.lock().unwrap();
        if let Some((_, keep)) = prompt.as_mut() {
            *keep -= 1;
            if *keep <= 0 {
                *prompt = None;
            }
        }
    }
    let mut guard = STATE.lock().unwrap();
    let Some(s) = guard.as_mut() else { return };
    // The carriage went away (`entity.isRemoved()`).
    let present = host.client_structures().iter().any(|c| c.id.raw() == s.structure);
    // Escape lets go (`InputConstants.isKeyDown(window, GLFW_KEY_ESCAPE)`).
    if !present || host.local_player().is_none() || host.is_key_down("key.keyboard.escape") {
        let st = guard.take().unwrap();
        if !st.pressed.is_empty() {
            send(host, &st, &st.pressed, false, false);
        }
        send(host, &st, &st.pressed, false, true);
        let _ = host.show_action_bar(Text::translate("create.contraption.controls.stop_controlling", Vec::new()));
        return;
    }
    if s.cooldown > 0 {
        s.cooldown -= 1;
    }
    let pressed = s.seen.clone();
    let new: BTreeSet<i32> = pressed.difference(&s.pressed).copied().collect();
    let released: BTreeSet<i32> = s.pressed.difference(&pressed).copied().collect();
    if !released.is_empty() {
        send(host, s, &released, false, false);
    }
    if !new.is_empty() {
        send(host, s, &new, true, false);
        s.cooldown = PACKET_RATE;
    }
    if s.cooldown == 0 {
        send(host, s, &pressed, true, false);
        s.cooldown = PACKET_RATE;
    }
    s.pressed = pressed;
    // `TrainHUD.tick`.
    let view = train_view(&s.train);
    let value = (view.speed.abs() / top_speed(view.fuel) + 0.05).clamp(0.0, 1.0);
    s.speed.chase(((value * 18.0) as i32) as f32 / 18.0, 0.5);
    s.throttle.chase(s.edited_throttle.unwrap_or(view.throttle) as f32, 0.75);
    let prompt_width = PROMPT_NOW
        .lock()
        .unwrap()
        .as_ref()
        .map(|(p, _)| host.text_width(&prompt_text(host, p)).unwrap_or(0) as f32 + 17.0)
        .unwrap_or(0.0);
    s.prompt_size.chase(prompt_width, 0.5);
    if s.sprint {
        s.honk_cooldown -= 1;
        if s.honk_cooldown <= 0 {
            if let Some(t) = controls::SEND_HONK_UP.get() {
                let _ = t.send(host, &Honk { train: s.train.clone(), honk: true, low: false, pitch: 0 });
            }
            s.honk_cooldown = 5;
            s.used_to_honk = true;
        }
    } else if s.used_to_honk {
        if let Some(t) = controls::SEND_HONK_UP.get() {
            let _ = t.send(host, &Honk { train: s.train.clone(), honk: false, low: false, pitch: 0 });
        }
        s.honk_cooldown = 0;
        s.used_to_honk = false;
    }
    if let Some(edited) = s.edited_throttle {
        if (edited - view.throttle).abs() < 1e-5 {
            s.edited_throttle = None;
            s.hud_cooldown = 5;
        } else {
            s.hud_cooldown -= 1;
            if s.hud_cooldown <= 0 {
                if let Some(t) = controls::SEND_HUD_UP.get() {
                    let _ = t.send(host, &Hud { train: s.train.clone(), throttle: Some(edited), speed: 0.0, fuel: 0 });
                }
                s.hud_cooldown = 5;
            }
        }
    }
}

/// `train.maxSpeed() * manualTrainSpeedModifier` in blocks per tick: 28 m/s, 40 m/s with fuel.
pub fn top_speed(fuel: i32) -> f64 {
    let top = if fuel > 0 { 40.0 } else { 28.0 };
    top / 20.0 * super::MANUAL_SPEED_MODIFIER
}

/// `TrainHUD.onScroll`: the throttle in eighteenths.
pub fn mouse_scrolling(_host: &mut dyn ClientHost, event: &mut mod_api::MouseScrollingEvent) -> Flow {
    let delta = event.scroll[1];
    if delta == 0.0 {
        return Flow::Continue;
    }
    let mut guard = STATE.lock().unwrap();
    let Some(s) = guard.as_mut() else { return Flow::Continue };
    let prev = s.edited_throttle.unwrap_or_else(|| train_view(&s.train).throttle);
    let step = if delta > 0.0 { 1.0 } else { -1.0 } / 18.0;
    s.edited_throttle = Some((prev + step).clamp(f64::from(1.0f32 / 18.0), 1.0));
    Flow::Cancel
}

fn prompt_text(host: &dyn ClientHost, p: &controls::Prompt) -> Text {
    let station = Text::literal(p.station.clone()).with_style(crate::trains::motion::state::style(7358000));
    match p.kind {
        1 => Text::translate("create.train.arrived_at", vec![station]),
        2 => Text::translate("create.train.departing_from", vec![station]),
        3 => {
            let key = host
                .mapping("key.jump")
                .ok()
                .flatten()
                .map(|m| m.label)
                .unwrap_or_else(|| Text::literal("Space"));
            Text::translate("create.contraption.controls.approach_station", vec![key, Text::literal(p.station.clone())])
        }
        4 => Text::literal("|".repeat(30)),
        _ => Text::literal(""),
    }
}

/// `Color.mixColors(a, b, t)`.
fn mix(a: u32, b: u32, t: f32) -> u32 {
    let ch = |c: u32, s: u32| ((c >> s) & 0xFF) as f32;
    let m = |s: u32| ((ch(a, s) + (ch(b, s) - ch(a, s)) * t) as u32) << s;
    m(16) | m(8) | m(0)
}

/// `TrainHUD.renderOverlay`.
pub fn gui_render(host: &dyn ClientHost, event: &mut mod_api::GuiRenderPostEvent<'_>) {
    if event.gui_hidden {
        return;
    }
    let guard = STATE.lock().unwrap();
    let Some(s) = guard.as_ref() else { return };
    if host.local_player().is_some_and(|p| p.is_spectator(host) == Some(true)) {
        return;
    }
    let partial = host.camera().map_or(1.0, |c| c.partial_tick);
    let draw = &mut *event.batch;
    let [w, h] = draw.size();
    let ox = (w / 2.0).floor() - 91.0;
    let oy = h - 29.0;
    FRAME.draw(draw, [ox - 2.0, oy + 1.0]);
    SPEED_BG.draw(draw, [ox, oy]);
    let sw = (SPEED.w * s.speed.get(partial)).floor();
    if sw > 0.0 {
        draw.sprite(SPEED.sheet, [SPEED.x, SPEED.y, sw, SPEED.h], [ox, oy, sw, SPEED.h], None);
    }
    // The prompt.
    let prompt_size = s.prompt_size.get(partial).floor();
    if prompt_size > 1.0 {
        let px = ox - prompt_size / 2.0 + 91.0;
        let py = oy - 27.0;
        PROMPT_L.draw(draw, [px - 3.0, py]);
        PROMPT_R.draw(draw, [px + prompt_size, py]);
        draw.sprite(
            PROMPT.sheet,
            [PROMPT.x + (128.0 - prompt_size / 2.0), PROMPT.y, prompt_size, PROMPT.h],
            [px, py, prompt_size, PROMPT.h],
            None,
        );
        if let Some((p, _)) = PROMPT_NOW.lock().unwrap().as_ref() {
            let text = prompt_text(host, p);
            let tw = host.text_width(&text).unwrap_or(0) as f32;
            if tw < prompt_size - 10.0 {
                let tx = ox - tw / 2.0 + 82.0 + 9.0;
                let ty = oy - 27.0 + 4.0;
                if p.kind == 4 {
                    // The approach bar: green fading to the target colour, then white.
                    let progress = p.arg.clamp(0, 30);
                    let arrived = progress == 0;
                    let mixed = mix(5413141, 16761412, progress as f32 / 30.0);
                    let target = if arrived { 5413141 } else { 5524805 };
                    let green = "|".repeat((30 - progress) as usize);
                    let white = "|".repeat(progress as usize);
                    draw.text(&green, [tx, ty], 0xFF00_0000 | mixed, true);
                    let gw = draw.text_width(&green);
                    draw.text(&white, [tx + gw, ty], 0xFF00_0000 | target, true);
                } else {
                    let plain = crate::ui::plain(host, &text);
                    draw.text(&plain, [tx, ty], 0xFF00_0000 | 5524805, false);
                }
            }
        }
    }
    DIRECTION.draw(draw, [ox + 77.0, oy - 20.0]);
    let th = s.throttle.get(partial);
    let tw = (THROTTLE.w * (1.0 - th)).floor();
    let inv = THROTTLE.w - tw;
    if tw > 0.0 {
        draw.sprite(THROTTLE.sheet, [THROTTLE.x + inv, THROTTLE.y, tw, THROTTLE.h], [ox + inv, oy, tw, THROTTLE.h], None);
    }
    THROTTLE_POINTER.draw(draw, [ox + (THROTTLE.w - tw).max(1.0) - 3.0, oy - 2.0]);
    // The direction arrow: the steering keys turn it 45°, reversing flips it; it points along
    // the train unless the camera looks more than 60° off it.
    let reversing = s.pressed.contains(&1);
    let mut offset = (if s.pressed.contains(&2) { -45.0 } else { 0.0 }) + (if s.pressed.contains(&3) { 45.0 } else { 0.0 });
    if reversing {
        offset = -offset;
    }
    let mut angle: f32 = if reversing { 180.0 } else { 0.0 };
    angle += offset;
    let snapped = (22.5 * (angle / 22.5).round()) % 360.0;
    arrow(draw, [ox + 91.0, oy - 9.0], snapped);
}

/// `PlacementClient.textured`: an arrow pointing up, turned by `degrees` (drawn as quads).
fn arrow(draw: &mut dyn mod_api::DrawContext, centre: [f32; 2], degrees: f32) {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let rot = |x: f32, y: f32| [centre[0] + (x * cos - y * sin) * 0.925, centre[1] + (x * sin + y * cos) * 0.925];
    let colour = 0xFFFF_FFFF;
    // The head and the shaft.
    draw.quad([rot(0.0, -6.0), rot(5.0, -1.0), rot(0.0, -2.5), rot(-5.0, -1.0)], colour);
    draw.quad([rot(-1.5, -2.5), rot(1.5, -2.5), rot(1.5, 4.0), rot(-1.5, 4.0)], colour);
}
