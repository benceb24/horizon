//! Display boards on the client (`FlapDisplayRenderer`, `FlapDisplaySection.refresh` / `tick`,
//! `FlapDisplayBlockEntity.tick`): the controller draws the whole screen, and each changed
//! character spins through its section's alphabet (`flap_display.cycles.<cycle>`) before it
//! settles, with Create's flap sound.
//!
//! The animation lives in memory per board, built from the controller's synced data: a line's
//! text that changes after the board was first seen spins (Create's `Transition` marker), the
//! first sight doesn't.

use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::{BlockEntitySubmitEvent, ClientHost, SoundPlay, SoundSource, Text};

use super::board::{self, Screen, Section, MONOSPACE, WIDE_MONOSPACE};
use crate::kinetics::geometry::Dir;
use crate::kinetics::world as kw;

/// One section's animation (`FlapDisplaySection`'s client fields).
struct SectionAnim {
    /// The section as last read (its layout and text tag).
    source: Section,
    text: Vec<char>,
    spinning: Vec<bool>,
    spinning_ticks: i32,
    cycle: Vec<String>,
}

struct LineAnim {
    key: String,
    sections: Vec<SectionAnim>,
}

struct BoardAnim {
    lines: Vec<LineAnim>,
    running: bool,
    instant: bool,
    x_size: i32,
    y_size: i32,
    facing: Dir,
    /// Draws since the last client tick saw it (boards out of sight are dropped).
    seen: u32,
}

static BOARDS: Mutex<Option<HashMap<(String, [i32; 3]), BoardAnim>>> = Mutex::new(None);
static RNG: Mutex<u64> = Mutex::new(0x2545_F491_4F6C_DD1D);

fn next(bound: i32) -> i32 {
    if bound <= 0 {
        return 0;
    }
    let mut s = RNG.lock().unwrap();
    *s ^= *s << 13;
    *s ^= *s >> 7;
    *s ^= *s << 17;
    ((*s >> 33) % bound as u64) as i32
}

/// `getFlapCycle(key)`: the client's translation split at `;`.
fn cycle_of(host: &dyn ClientHost, key: &str) -> Vec<String> {
    let k = format!("create.flap_display.cycles.{key}");
    let s = host.text_string(&Text::translate(k.clone(), Vec::new())).unwrap_or_default();
    let s = if s.is_empty() || s == k { " ;0;1;2;3;4;5;6;7;8;9".to_owned() } else { s };
    s.split(';').map(str::to_owned).collect()
}

impl SectionAnim {
    fn new(host: &dyn ClientHost, s: &Section) -> SectionAnim {
        let n = s.flaps();
        SectionAnim {
            source: Section { text: None, ..s.clone() },
            text: vec![' '; n],
            spinning: vec![false; n],
            spinning_ticks: 0,
            cycle: cycle_of(host, &s.cycle),
        }
    }

    /// `refresh(transition)`.
    fn refresh(&mut self, host: &dyn ClientHost, s: &Section, transition: bool) {
        self.source.text = s.text.clone();
        let Some(component) = s.component(host) else { return };
        let mut new: String = host.text_string(&component).unwrap_or_else(|_| component.plain());
        if !s.single_flap {
            if s.right {
                new = new.trim().to_owned();
            }
            new = new.to_uppercase();
            let n = self.spinning.len();
            let mut chars: Vec<char> = new.chars().take(n).collect();
            let pad = n - chars.len();
            if s.right {
                let mut padded = vec![' '; pad];
                padded.extend(chars);
                chars = padded;
            } else {
                chars.extend(std::iter::repeat_n(' ', pad));
            }
            if !self.text.is_empty() {
                for i in 0..n {
                    self.spinning[i] |= transition && self.text.get(i) != chars.get(i);
                }
            }
            self.text = chars;
        } else {
            let chars: Vec<char> = new.chars().collect();
            if !self.text.is_empty()
                && let Some(first) = self.spinning.first_mut()
            {
                *first |= transition && chars != self.text;
            }
            self.text = chars;
        }
        self.spinning_ticks = 0;
    }

    /// `tick(instant, random)`: how many flaps still turn.
    fn tick(&mut self, instant: bool) -> i32 {
        let options = self.cycle.len() as i32;
        let max = 4.max((options as f32 * 1.75) as i32);
        if self.spinning_ticks > max {
            return 0;
        }
        self.spinning_ticks += 1;
        if self.spinning_ticks <= max && self.spinning_ticks < 2 {
            return if self.spinning_ticks == 1 { 0 } else { self.spinning.len() as i32 };
        }
        let mut count = 0;
        let len = self.spinning.len();
        for i in 0..len {
            let chance = (8 - self.spinning_ticks).clamp(1, 10);
            let mut keep = !instant && next(chance * max / 4) != 0;
            keep &= max > 5 || self.spinning_ticks < 2;
            self.spinning[i] &= keep;
            if i > 0 && next(3) > 0 {
                self.spinning[i - 1] &= keep;
            }
            if i + 1 < len && next(3) > 0 {
                self.spinning[i + 1] &= keep;
            }
            if self.spinning_ticks > max {
                self.spinning[i] = false;
            }
            if self.spinning[i] {
                count += 1;
            }
        }
        count
    }
}

/// The controller's animation brought up to its data.
fn sync(host: &dyn ClientHost, anim: &mut BoardAnim, screen: &Screen, transition: bool) {
    if anim.lines.len() != screen.lines.len() {
        anim.lines.truncate(screen.lines.len());
    }
    for (i, layout) in screen.lines.iter().enumerate() {
        let same_layout = anim.lines.get(i).is_some_and(|l| {
            l.key == layout.key
                && l.sections.len() == layout.sections.len()
                && l.sections.iter().zip(&layout.sections).all(|(a, b)| Section { text: None, ..b.clone() } == Section { text: None, ..a.source.clone() })
        });
        if !same_layout {
            // `FlapDisplayLayout.read` with a new key: new sections, refreshed with the transition.
            let sections = layout
                .sections
                .iter()
                .map(|s| {
                    let mut a = SectionAnim::new(host, s);
                    a.refresh(host, s, transition);
                    a
                })
                .collect();
            let line = LineAnim { key: layout.key.clone(), sections };
            if i < anim.lines.len() {
                anim.lines[i] = line;
            } else {
                anim.lines.push(line);
            }
            continue;
        }
        for (a, s) in anim.lines[i].sections.iter_mut().zip(&layout.sections) {
            if a.source.text != s.text {
                a.refresh(host, s, transition);
            }
        }
    }
}

/// `getLineColor`: the dye's bright colour, else the board's own.
fn line_colour(screen: &Screen, line: usize) -> u32 {
    match screen.dye.get(line).cloned().flatten() {
        Some(d) => crate::redstone::logic::nixie::COLOURS.iter().find(|c| c.0 == d).map_or(0xD3C6BA, |c| c.1),
        None => 0xD3C6BA,
    }
}

/// `FlapDisplayRenderer.renderSafe`: the controller draws every line across the screen.
pub fn draw(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    let nbt = &event.entity.nbt;
    if !kw::get_bool(nbt, board::CONTROLLER) {
        return;
    }
    let screen = Screen::read(nbt);
    let facing = crate::redstone::state::prop(host, event.state, "facing").and_then(|f| Dir::parse(&f)).unwrap_or(Dir::South);
    let Some(dim) = host.local_player().and_then(|p| p.entity().level(host)).map(|l| l.dimension_id().to_owned()) else { return };
    let key = (dim, event.pos);
    let running = board::running(nbt);
    let mut guard = BOARDS.lock().unwrap();
    let map = guard.get_or_insert_with(HashMap::new);
    let fresh = !map.contains_key(&key);
    let anim = map.entry(key).or_insert_with(|| BoardAnim {
        lines: Vec::new(),
        running,
        instant: false,
        x_size: screen.x_size,
        y_size: screen.y_size,
        facing,
        seen: 0,
    });
    sync(host, anim, &screen, !fresh);
    anim.running = running;
    anim.instant = kw::get_f32(nbt, kw::SPEED).abs() > 128.0;
    anim.x_size = screen.x_size;
    anim.y_size = screen.y_size;
    anim.facing = facing;
    anim.seen = 0;
    let paused = !running;
    let time = if paused { 0.0 } else { event.draw.animation_time() as f32 };
    let ticks = time as i32;
    let draw = &mut *event.draw;
    draw.push();
    draw.rotate_about([0.0, 1.0, 0.0], crate::redstone::link::slots::horizontal_angle(facing), [0.5, 0.5, 0.5]);
    draw.translate([0.0, 0.0, -0.1875]);
    draw.translate([0.0, 1.0, 1.0]);
    let s = 1.0 / 32.0;
    draw.scale([s, -s, s]);
    draw.translate([0.0, 0.0, 0.5]);
    for (j, line) in anim.lines.iter().enumerate() {
        let colour = line_colour(&screen, j);
        let glowing = screen.glowing.get(j).copied().unwrap_or(false);
        let alpha: u32 = if glowing { 0xF8 } else { 0xD9 };
        draw.push();
        let w: f32 = line.sections.iter().map(|sec| sec.source.width + if sec.source.gap { 8.0 } else { 1.0 }).sum();
        draw.translate([screen.x_size as f32 * 16.0 - w / 2.0 + 1.0, 4.5, 0.0]);
        for (i, sec) in line.sections.iter().enumerate() {
            draw_section(draw, sec, i, j, ticks, time, paused, colour, alpha, glowing);
            draw.translate([sec.source.width + if sec.source.gap { 8.0 } else { 1.0 }, 0.0, 0.0]);
        }
        draw.pop();
        draw.translate([0.0, 16.0, 0.0]);
    }
    draw.pop();
}

fn dimmed(rgb: u32, dim: f32) -> u32 {
    let c = |sh: u32| ((((rgb >> sh) & 0xFF) as f32 * dim) as u32) << sh;
    c(16) | c(8) | c(0)
}

/// One section's characters (`FlapDisplayRenderOutput.accept`).
#[allow(clippy::too_many_arguments)]
fn draw_section(
    draw: &mut dyn mod_api::BlockEntityDrawContext,
    sec: &SectionAnim,
    index: usize,
    line: usize,
    ticks: i32,
    time: f32,
    paused: bool,
    colour: u32,
    alpha: u32,
    glowing: bool,
) {
    let individual = !sec.source.single_flap;
    let text: Vec<char> = if !individual && sec.spinning.first().copied().unwrap_or(false) && !sec.cycle.is_empty() {
        sec.cycle[((ticks / 3) as usize + index * 13) % sec.cycle.len()].chars().collect()
    } else {
        sec.text.clone()
    };
    let standard = if sec.source.wide { WIDE_MONOSPACE } else { MONOSPACE };
    let mut x = 0.0f32;
    for (ci, &c) in text.iter().enumerate() {
        let mut glyph = c;
        let mut dim = 1.0;
        if individual && sec.spinning.get(ci.min(sec.spinning.len().saturating_sub(1))).copied().unwrap_or(false) && !sec.cycle.is_empty() {
            let speed = if sec.spinning_ticks > 5 && sec.spinning_ticks < 20 { 1.75 } else { 2.5 };
            let cycle = time / speed + ci as f32 * 16.83 + line as f32 * 0.75;
            let partial = cycle % 1.0;
            let cycling = sec.cycle[(cycle as usize) % sec.cycle.len()].chars().next().unwrap_or(' ');
            glyph = if paused {
                cycling
            } else if partial > 0.5 {
                if partial > 0.75 { '_' } else { '-' }
            } else {
                cycling
            };
            dim = 0.75;
        }
        let g = Text::literal(glyph.to_string());
        let width = draw.text_width(&g).unwrap_or(6.0);
        if !individual && sec.spinning.first().copied().unwrap_or(false) {
            if ticks % 3 == 0 {
                glyph = if width == 6.0 { '-' } else if width == 1.0 { '\'' } else { glyph };
            }
            if ticks % 3 == 2 {
                glyph = if width == 6.0 { '_' } else if width == 1.0 { '.' } else { glyph };
            }
            if ticks % 3 != 1 {
                dim = 0.75;
            }
        }
        if individual {
            x += (standard - width) / 2.0;
        }
        if glyph != ' ' {
            let argb = (alpha << 24) | dimmed(colour, dim);
            let _ = draw.text(&Text::literal(glyph.to_string()), [x, 0.0], argb, glowing, None);
        }
        if individual {
            x += standard - (standard - width) / 2.0;
        } else {
            x += width;
        }
    }
}

/// `FlapDisplayBlockEntity.tick` on the client: running boards turn their flaps, with the flap
/// sound from the screen's middle.
pub fn client_tick(host: &mut dyn ClientHost) {
    let mut sounds: Vec<([f64; 3], i32)> = Vec::new();
    {
        let mut guard = BOARDS.lock().unwrap();
        let Some(map) = guard.as_mut() else { return };
        map.retain(|_, a| {
            a.seen += 1;
            a.seen < 200
        });
        for ((_, pos), anim) in map.iter_mut() {
            if !anim.running {
                continue;
            }
            let mut active = 0;
            for line in &mut anim.lines {
                for sec in &mut line.sections {
                    active += sec.tick(anim.instant);
                }
            }
            if active != 0 {
                let right = crate::redstone::logic::observer::clockwise(anim.facing.opposite());
                let n = right.normal();
                let middle = [
                    pos[0] + n[0] * (anim.x_size / 2),
                    pos[1] - anim.y_size / 2,
                    pos[2] + n[2] * (anim.x_size / 2),
                ];
                sounds.push((middle.map(|v| f64::from(v) + 0.5), active));
            }
        }
    }
    for (at, active) in sounds {
        let volume = (active as f32 / 20.0).clamp(0.25, 1.5);
        let bg = (active as f32 / 40.0).clamp(0.25, 1.0);
        crate::fx::play_local(host, crate::fx::sounds::SCROLL_VALUE, at, volume, 0.56);
        let play = SoundPlay::at("minecraft:block.calcite.hit", SoundSource::Blocks, at).with_volume(0.35 * bg).with_pitch(1.95);
        let _ = host.play_local_sound(&play, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A spin settles within `max(4, 1.75 × options)` ticks, instantly at high speed.
    #[test]
    fn spins_settle() {
        let mut s = SectionAnim {
            source: Section::new(28.0, "alphabet", false, false),
            text: vec![' '; 4],
            spinning: vec![true; 4],
            spinning_ticks: 0,
            cycle: (0..26).map(|i| ((b'A' + i) as char).to_string()).collect(),
        };
        let max = (26.0 * 1.75) as i32;
        let mut last = 1;
        for _ in 0..=max + 1 {
            last = s.tick(false);
        }
        assert_eq!(last, 0);
        assert!(s.spinning.iter().all(|b| !b));
        let mut s2 = SectionAnim { spinning: vec![true; 4], spinning_ticks: 0, ..s };
        s2.tick(true);
        assert_eq!(s2.tick(true), 0);
    }
}
