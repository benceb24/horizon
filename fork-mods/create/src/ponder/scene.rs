//! `PonderScene`: a scene's script (what its build function scheduled) and a playing copy of
//! it (`Play`): the level, the elements, the overlays and the instruction schedule, ticked 20
//! times a second, replayed from the start to scrub back.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use mod_api::ClientHost;

use super::level::SceneLevel;
use super::selection::{Dir, Pos, Selection, V3, normal_of, vadd, vlerp, vscale, vsub};
use super::sim::{self, BeltItem, Entity, Particle};

/// A handle to an element a scene made (`ElementLink`): a world section, an entity, a belt
/// item. Handed out while the scene is built, resolved while it plays.
pub type Link = u32;
/// The base world section every `showSection` merges onto.
pub const BASE: Link = 0;

/// An outline's key (`Outliner` slot): the same slot redraws, or chases, the same outline.
pub type Slot = u64;

pub type Act = Rc<dyn Fn(&mut Play, &dyn ClientHost)>;
pub type TickAct = Rc<dyn Fn(&mut Play, &dyn ClientHost, Step)>;

/// What a ticking instruction's body sees each tick (`TickingInstruction`, after its
/// `super.tick`): whether this was the first tick, the ticks left and the total.
#[derive(Clone, Copy, Debug)]
pub struct Step {
    pub first: bool,
    pub remaining: i32,
    pub total: i32,
}

#[derive(Clone)]
pub enum Kind {
    /// `DelayInstruction`.
    Delay,
    /// `KeyframeInstruction` (lazy: 6 ticks later).
    Keyframe { lazy: bool },
    /// `MarkAsFinishedInstruction`.
    MarkFinished,
    /// `PonderInstruction.simple`: runs once, never blocks.
    Once(Act),
    /// A `TickingInstruction`.
    Ticking(TickAct),
}

#[derive(Clone)]
pub struct Instruction {
    pub blocking: bool,
    pub total: i32,
    remaining: i32,
    pub kind: Kind,
}

impl Instruction {
    pub fn delay(ticks: i32) -> Instruction {
        Instruction { blocking: true, total: ticks, remaining: ticks, kind: Kind::Delay }
    }
    pub fn once(act: Act) -> Instruction {
        Instruction { blocking: false, total: 0, remaining: 0, kind: Kind::Once(act) }
    }
    pub fn ticking(blocking: bool, ticks: i32, act: TickAct) -> Instruction {
        Instruction { blocking, total: ticks, remaining: ticks, kind: Kind::Ticking(act) }
    }
    pub fn keyframe(lazy: bool) -> Instruction {
        Instruction { blocking: false, total: 0, remaining: 0, kind: Kind::Keyframe { lazy } }
    }
    pub fn mark_finished() -> Instruction {
        Instruction { blocking: false, total: 0, remaining: 0, kind: Kind::MarkFinished }
    }

    /// `onScheduled`.
    fn scheduled(&self, play: &mut Play) {
        match self.kind {
            Kind::Delay | Kind::Ticking(_) => {
                if self.blocking && !play.stopped_counting {
                    play.total += self.total;
                }
            }
            Kind::Keyframe { lazy } => {
                let at = play.total + if lazy { 6 } else { 0 };
                play.keyframes.push(at);
            }
            Kind::MarkFinished => play.stopped_counting = true,
            Kind::Once(_) => {}
        }
    }

    /// `tick`; true once complete.
    fn tick(&mut self, play: &mut Play, host: &dyn ClientHost) -> bool {
        match &self.kind {
            Kind::Delay => {
                if self.remaining > 0 {
                    self.remaining -= 1;
                }
                self.remaining == 0
            }
            Kind::Ticking(act) => {
                let first = self.remaining == self.total;
                if self.remaining > 0 {
                    self.remaining -= 1;
                }
                let act = Rc::clone(act);
                act(play, host, Step { first, remaining: self.remaining, total: self.total });
                self.remaining == 0
            }
            Kind::Once(act) => {
                let act = Rc::clone(act);
                act(play, host);
                true
            }
            Kind::Keyframe { .. } => true,
            Kind::MarkFinished => {
                play.finished = true;
                true
            }
        }
    }
}

/// `PonderPalette`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Palette {
    White,
    Black,
    Red,
    Green,
    Blue,
    Slow,
    Medium,
    Fast,
    Input,
    Output,
}

impl Palette {
    /// The colour (`getColor`).
    pub fn argb(self) -> u32 {
        match self {
            Palette::White => 0xFFEEEEEE,
            Palette::Black => 0xFF221111,
            Palette::Red => 0xFFFF5D6C,
            Palette::Green => 0xFF8CBA51,
            Palette::Blue => 0xFF5F6CAF,
            Palette::Slow => 0xFF22FF22,
            Palette::Medium => 0xFF0084FF,
            Palette::Fast => 0xFFFF55FF,
            Palette::Input => 0xFF7FCDE0,
            Palette::Output => 0xFFDDC166,
        }
    }
}

/// `Pointing`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pointing {
    Up,
    Down,
    Left,
    Right,
}

/// A text window (`TextWindowElement`), as its builder left it.
#[derive(Clone, Debug)]
pub struct TextSpec {
    /// The language key and the English the scene gave (`text_N` or a shared key).
    pub key: String,
    pub fallback: String,
    pub palette: Palette,
    pub point_at: Option<V3>,
    pub near: bool,
    /// `independent(y)`: no target, at this height on the screen.
    pub y: f32,
}

/// An input window (`InputWindowElement`): the controls and an item shown over a spot.
#[derive(Clone, Debug)]
pub struct InputSpec {
    pub at: V3,
    pub pointing: Pointing,
    pub icon: Option<crate::ui::Icon>,
    pub item: Option<super::builder::Item>,
    /// `whileSneaking` / `whileCTRL`: the key text before the icon.
    pub key: Option<(&'static str, &'static str)>,
}

#[derive(Clone, Debug)]
pub enum OverlayKind {
    Text(TextSpec),
    Input(InputSpec),
}

#[derive(Clone, Debug)]
pub struct Overlay {
    pub id: u32,
    pub kind: OverlayKind,
    pub fade: f32,
    pub prev_fade: f32,
}

/// `WorldSectionElement`: blocks of the level drawn with their own offset and turn.
#[derive(Clone, Debug)]
pub struct Section {
    pub selection: Selection,
    pub visible: bool,
    pub fade: f32,
    pub prev_fade: f32,
    pub fade_vec: V3,
    pub offset: V3,
    pub prev_offset: V3,
    /// Degrees about x, y and z.
    pub rotation: V3,
    pub prev_rotation: V3,
    pub center: Option<V3>,
    pub stabilization: Option<V3>,
}

impl Section {
    pub fn new(selection: Selection) -> Section {
        Section {
            selection,
            visible: false,
            fade: 0.0,
            prev_fade: 0.0,
            fade_vec: [0.0; 3],
            offset: [0.0; 3],
            prev_offset: [0.0; 3],
            rotation: [0.0; 3],
            prev_rotation: [0.0; 3],
            center: None,
            stabilization: None,
        }
    }

    pub fn set_fade(&mut self, f: f32) {
        self.prev_fade = self.fade;
        self.fade = f;
    }

    pub fn center_of_rotation(&self) -> V3 {
        self.center.unwrap_or_else(|| self.selection.center())
    }

    /// The section's pose at `partial`: a 3x3 rotation and a translation, as
    /// `AnimatedSceneElementBase.renderLayer` then `transformMS` stack them.
    pub fn pose(&self, partial: f32) -> ([[f64; 3]; 3], V3) {
        let pt = partial as f64;
        let fade = self.prev_fade + (self.fade - self.prev_fade) * partial;
        let mut t = vscale(self.fade_vec, (fade - 1.0) as f64);
        t = vadd(t, vlerp(pt, self.prev_offset, self.offset));
        let rot = vlerp(pt, self.prev_rotation, self.rotation);
        if rot == [0.0; 3] && self.prev_rotation == [0.0; 3] {
            return (IDENTITY, t);
        }
        // T(c) Rx Ry Rz T(-c) [T(a) Rx(-) Ry(-) Rz(-) T(-a)]
        let r = mul(mul(rot_x(rot[0]), rot_y(rot[1])), rot_z(rot[2]));
        let c = self.center_of_rotation();
        let mut m = r;
        let mut tr = vsub(c, apply(r, c));
        if let Some(a) = self.stabilization {
            let s = mul(mul(rot_x(-rot[0]), rot_y(-rot[1])), rot_z(-rot[2]));
            let ts = vsub(a, apply(s, a));
            // (R, tr) * (S, ts) = (R S, R ts + tr)
            tr = vadd(apply(r, ts), tr);
            m = mul(r, s);
        }
        (m, vadd(t, tr))
    }
}

pub const IDENTITY: [[f64; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

pub fn rot_x(deg: f64) -> [[f64; 3]; 3] {
    let (s, c) = deg.to_radians().sin_cos();
    [[1.0, 0.0, 0.0], [0.0, c, -s], [0.0, s, c]]
}
pub fn rot_y(deg: f64) -> [[f64; 3]; 3] {
    let (s, c) = deg.to_radians().sin_cos();
    [[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]]
}
pub fn rot_z(deg: f64) -> [[f64; 3]; 3] {
    let (s, c) = deg.to_radians().sin_cos();
    [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]]
}
pub fn mul(a: [[f64; 3]; 3], b: [[f64; 3]; 3]) -> [[f64; 3]; 3] {
    let mut o = [[0.0; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            o[i][j] = (0..3).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    o
}
pub fn apply(m: [[f64; 3]; 3], v: V3) -> V3 {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

/// What an outline draws.
#[derive(Clone, Debug)]
pub enum Shape {
    Box { from: V3, to: V3, prev_from: V3, prev_to: V3 },
    Edges(Vec<(V3, V3)>),
    Line(V3, V3),
}

/// An `Outliner` entry: kept while refreshed, then faded out over 8 ticks.
#[derive(Clone, Debug)]
pub struct Outline {
    pub shape: Shape,
    /// Where a chased box is heading.
    pub target: Option<(V3, V3)>,
    pub argb: u32,
    pub width: f32,
    pub ttl: i32,
    pub prev_ttl: i32,
}

impl Outline {
    pub fn alpha(&self, partial: f32) -> f32 {
        if self.ttl >= 0 {
            return 1.0;
        }
        let last = 1.0 + (self.prev_ttl.min(0)) as f32 / 8.0;
        let now = 1.0 + self.ttl as f32 / 8.0;
        let a = last + (now - last) * partial;
        let a = a * a * a;
        if a < 0.125 { 0.0 } else { a }
    }
}

/// The scene as its build function left it: settings and the instruction schedule.
pub struct Script {
    pub id: String,
    pub title: String,
    pub schematic: String,
    pub base_x: i32,
    pub base_z: i32,
    pub base_size: i32,
    pub scale: f32,
    pub y_offset: f32,
    pub shadow: bool,
    pub instructions: Vec<Instruction>,
}

impl Script {
    pub fn header_key(&self) -> String {
        format!("create.ponder.{}.header", self.id)
    }
}

/// A scene playing.
pub struct Play {
    pub script: Rc<Script>,
    pub level: SceneLevel,
    schedule: Vec<Instruction>,
    pub sections: BTreeMap<Link, Section>,
    pub overlays: Vec<Overlay>,
    pub outlines: BTreeMap<Slot, Outline>,
    pub entities: BTreeMap<Link, Entity>,
    pub belt_items: Vec<BeltItem>,
    pub particles: Vec<Particle>,
    /// Scene times (`time`) at which a block entity's timed animation started, by position and
    /// key; the scene's clock drives its block entities, so they read these as they are.
    pub clocks: HashMap<(Pos, &'static str), u64>,
    /// Mixers running: position and the tick they reach the bottom.
    pub mixers: Vec<sim::MixerRun>,
    pub keyframes: Vec<i32>,
    pub current: i32,
    pub total: i32,
    pub finished: bool,
    stopped_counting: bool,
    pub next_up: bool,
    /// `SceneTransform.yRotation` relative to the default, chased.
    pub rot_y: f32,
    pub prev_rot_y: f32,
    pub rot_y_target: f32,
    pub poi: V3,
    pub prev_poi: V3,
    pub poi_target: V3,
    /// Every tick ever ticked, for random draws that replay alike.
    pub ticks: u64,
    /// The scene world's own game time (`PonderLevel`'s): ticks since `begin`, still counting
    /// after the last instruction, frozen while the scene is paused. Block entities draw on it.
    pub time: u64,
    pub rng: sim::Rng,
    /// Set while seeking: nothing draws, nothing sounds.
    pub skipping: bool,
}

impl Play {
    pub fn new(script: Rc<Script>, level: SceneLevel) -> Play {
        let mut play = Play {
            script,
            level,
            schedule: Vec::new(),
            sections: BTreeMap::new(),
            overlays: Vec::new(),
            outlines: BTreeMap::new(),
            entities: BTreeMap::new(),
            belt_items: Vec::new(),
            particles: Vec::new(),
            clocks: HashMap::new(),
            mixers: Vec::new(),
            keyframes: Vec::new(),
            current: 0,
            total: 0,
            finished: false,
            stopped_counting: false,
            next_up: true,
            rot_y: 0.0,
            prev_rot_y: 0.0,
            rot_y_target: 0.0,
            poi: [0.0, 4.0, 0.0],
            prev_poi: [0.0, 4.0, 0.0],
            poi_target: [0.0, 4.0, 0.0],
            ticks: 0,
            time: 0,
            rng: sim::Rng::new(0),
            skipping: false,
        };
        play.begin();
        play
    }

    /// `begin`: everything back to the start, the schedule from the top.
    pub fn begin(&mut self) {
        self.level.restore();
        self.sections.clear();
        let mut base = Section::new(Selection::empty());
        base.visible = true;
        base.fade = 1.0;
        base.prev_fade = 1.0;
        self.sections.insert(BASE, base);
        self.overlays.clear();
        self.outlines.clear();
        self.entities.clear();
        self.belt_items.clear();
        self.particles.clear();
        self.clocks.clear();
        self.mixers.clear();
        self.keyframes.clear();
        self.current = 0;
        self.time = 0;
        self.total = 0;
        self.finished = false;
        self.stopped_counting = false;
        self.next_up = true;
        self.rot_y = 0.0;
        self.prev_rot_y = 0.0;
        self.rot_y_target = 0.0;
        self.poi = [0.0, 4.0, 0.0];
        self.prev_poi = self.poi;
        self.poi_target = self.poi;
        self.rng = sim::Rng::new(self.script.id.len() as u64);
        let script = Rc::clone(&self.script);
        self.schedule = script.instructions.clone();
        for i in &script.instructions {
            i.scheduled(self);
        }
        self.keyframes.sort_unstable();
    }

    /// `tick`.
    pub fn tick(&mut self, host: &dyn ClientHost) {
        self.ticks += 1;
        self.time += 1;
        self.prev_poi = self.poi;
        self.poi = vlerp(0.25, self.poi, self.poi_target);
        sim::tick_outlines(self);
        sim::tick_world(self, host);
        self.prev_rot_y = self.rot_y;
        self.rot_y += (self.rot_y_target - self.rot_y) * 0.1;
        for s in self.sections.values_mut() {
            s.prev_offset = s.offset;
            s.prev_rotation = s.rotation;
        }
        for o in &mut self.overlays {
            o.prev_fade = o.fade;
        }
        if self.current < self.total {
            self.current += 1;
        }
        let mut schedule = std::mem::take(&mut self.schedule);
        let mut i = 0;
        while i < schedule.len() {
            let blocking = schedule[i].blocking;
            if schedule[i].tick(self, host) {
                schedule.remove(i);
            } else {
                i += 1;
            }
            if blocking {
                break;
            }
        }
        self.schedule = schedule;
        if self.schedule.is_empty() {
            self.finished = true;
        }
    }

    /// `seekToTime`: replay from the start if behind, then tick up to `time`.
    pub fn seek(&mut self, host: &dyn ClientHost, time: i32) {
        if time < self.current {
            self.begin();
        }
        self.skipping = true;
        let mut guard = 0;
        while self.current < time && !self.schedule.is_empty() && guard < 20_000 {
            self.tick(host);
            guard += 1;
        }
        self.skipping = false;
        self.particles.clear();
        // Nothing lerps across a jump.
        for s in self.sections.values_mut() {
            s.prev_offset = s.offset;
            s.prev_rotation = s.rotation;
            s.prev_fade = s.fade;
        }
        self.prev_rot_y = self.rot_y;
    }

    /// `fadeOut`: the scene hides (`HideAllInstruction` over 10 ticks) before the next.
    pub fn fade_out(&mut self) {
        self.schedule.clear();
        self.schedule.push(hide_all(10));
    }

    pub fn progress(&self, partial: f32) -> f32 {
        if self.total == 0 {
            return 0.0;
        }
        ((self.current as f32 + if self.current < self.total { partial } else { 0.0 }) / self.total as f32).min(1.0)
    }

    pub fn section_mut(&mut self, link: Link) -> Option<&mut Section> {
        self.sections.get_mut(&link)
    }

    /// The overlay with `id`, made by `make` if it isn't showing.
    pub fn show_overlay(&mut self, id: u32, kind: OverlayKind) {
        self.overlays.retain(|o| o.id != id);
        self.overlays.push(Overlay { id, kind, fade: 0.0, prev_fade: 0.0 });
    }

    pub fn overlay_fade(&mut self, id: u32, fade: f32) {
        if let Some(o) = self.overlays.iter_mut().find(|o| o.id == id) {
            o.fade = fade;
        }
    }

    pub fn hide_overlay(&mut self, id: u32) {
        self.overlays.retain(|o| o.id != id);
    }

    /// `Outliner.chaseAABB` / `showAABB` / `showCluster` / `showLine`, kept one more tick.
    /// A box on a slot that already shows one chases it (`ChasingAABBOutline`).
    pub fn outline(&mut self, slot: Slot, shape: Shape, argb: u32, width: f32) {
        match (self.outlines.get_mut(&slot), shape) {
            (Some(o), Shape::Box { from, to, .. }) if matches!(o.shape, Shape::Box { .. }) => {
                o.target = Some((from, to));
                o.argb = argb;
                o.width = width;
                o.ttl = o.ttl.max(1);
            }
            (_, shape) => {
                let (shape, target) = match shape {
                    Shape::Box { from, to, .. } => {
                        (Shape::Box { from, to, prev_from: from, prev_to: to }, Some((from, to)))
                    }
                    s => (s, None),
                };
                self.outlines.insert(slot, Outline { shape, target, argb, width, ttl: 1, prev_ttl: 1 });
            }
        }
    }
}

/// `HideAllInstruction`: every section and overlay fades out.
pub fn hide_all(ticks: i32) -> Instruction {
    Instruction::ticking(
        false,
        ticks,
        Rc::new(move |play: &mut Play, _: &dyn ClientHost, step: Step| {
            let f = if step.total == 0 { 0.0 } else { step.remaining as f32 / step.total as f32 };
            let f = f * f;
            for s in play.sections.values_mut() {
                if step.first {
                    s.fade_vec = [0.0; 3];
                }
                s.set_fade(f);
                if step.remaining == 0 {
                    s.visible = false;
                }
            }
            for o in &mut play.overlays {
                o.fade = f.min(o.fade);
            }
            if step.remaining == 0 {
                play.overlays.clear();
                play.entities.clear();
            }
        }),
    )
}

/// `FadeIntoSceneInstruction` + `DisplayWorldSectionInstruction`: `selection` drops in from
/// `from` over `ticks`, then joins `merge_onto` (if any) or stays as `link`.
pub fn display_section(ticks: i32, from: Option<Dir>, selection: Selection, merge_onto: Option<Link>, link: Link) -> Instruction {
    Instruction::ticking(
        false,
        ticks,
        Rc::new(move |play: &mut Play, _: &dyn ClientHost, step: Step| {
            if step.first {
                let mut s = Section::new(selection.clone());
                s.visible = true;
                s.fade = 0.0;
                s.prev_fade = 0.0;
                s.fade_vec = from.map(|d| vscale(normal_of(d), 0.5)).unwrap_or([0.0; 3]);
                if let Some(onto) = merge_onto.and_then(|l| play.sections.get(&l)) {
                    s.offset = onto.offset;
                    s.prev_offset = onto.offset;
                }
                play.sections.insert(link, s);
            }
            let f = if step.total == 0 { 0.0 } else { step.remaining as f32 / step.total as f32 };
            if let Some(s) = play.sections.get_mut(&link) {
                s.set_fade(1.0 - f * f);
                if step.remaining == 0 {
                    s.set_fade(1.0);
                    s.set_fade(1.0);
                }
            }
            if step.remaining == 0
                && let Some(onto) = merge_onto
                && onto != link
                && let Some(s) = play.sections.remove(&link)
                && let Some(target) = play.sections.get_mut(&onto)
            {
                target.selection.extend(&s.selection);
            }
        }),
    )
}

/// `FadeOutOfSceneInstruction`: the linked section leaves towards `to`.
pub fn fade_out_section(ticks: i32, to: Option<Dir>, link: Link) -> Instruction {
    Instruction::ticking(
        false,
        ticks,
        Rc::new(move |play: &mut Play, _: &dyn ClientHost, step: Step| {
            let Some(s) = play.sections.get_mut(&link) else { return };
            if step.first {
                s.set_fade(1.0);
                s.fade_vec = to.map(|d| vscale(normal_of(d.opposite()), 0.5)).unwrap_or([0.0; 3]);
            }
            let f = if step.total == 0 { 0.0 } else { step.remaining as f32 / step.total as f32 };
            s.set_fade(1.0 - (1.0 - f) * (1.0 - f));
            if step.remaining == 0 {
                s.visible = false;
                s.set_fade(0.0);
            }
        }),
    )
}

/// Builds an overlay when it first shows.
pub type MakeOverlay = Rc<dyn Fn(&dyn ClientHost) -> OverlayKind>;

/// `FadeInOutInstruction`: an overlay shown for `duration` ticks, fading over 5 at each end.
pub fn fade_in_out(duration: i32, id: u32, make: MakeOverlay) -> Instruction {
    const FADE: i32 = 5;
    Instruction::ticking(
        false,
        duration + 2 * FADE,
        Rc::new(move |play: &mut Play, host: &dyn ClientHost, step: Step| {
            if step.first {
                play.show_overlay(id, make(host));
            }
            let elapsed = step.total - step.remaining;
            let f = if elapsed < FADE {
                let f = elapsed as f32 / FADE as f32;
                f * f
            } else if step.remaining < FADE {
                let f = step.remaining as f32 / FADE as f32;
                f * f
            } else {
                1.0
            };
            play.overlay_fade(id, f);
            if step.remaining == 0 {
                play.hide_overlay(id);
            }
        }),
    )
}

/// `AnimateWorldSectionInstruction.move` / `.rotate`: `delta` spread over `ticks`.
pub fn animate_section(link: Link, delta: V3, ticks: i32, rotate: bool) -> Instruction {
    let target: Rc<RefCell<V3>> = Rc::new(RefCell::new([0.0; 3]));
    Instruction::ticking(
        false,
        ticks,
        Rc::new(move |play: &mut Play, _: &dyn ClientHost, step: Step| {
            let Some(s) = play.sections.get_mut(&link) else { return };
            let get = |s: &Section| if rotate { s.rotation } else { s.offset };
            if step.first {
                *target.borrow_mut() = vadd(get(s), delta);
            }
            let set = |s: &mut Section, v: V3| {
                if rotate {
                    s.rotation = v;
                } else {
                    s.offset = v;
                }
            };
            if step.remaining == 0 {
                let t = *target.borrow();
                set(s, t);
                if step.total == 0 {
                    if rotate {
                        s.prev_rotation = t;
                    } else {
                        s.prev_offset = t;
                    }
                }
            } else {
                let per = vscale(delta, 1.0 / step.total as f64);
                let v = vadd(get(s), per);
                set(s, v);
            }
        }),
    )
}
