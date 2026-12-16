//! What a player sees looking at a value box: the hover tip under the crosshair
//! (`ValueSettingsClient.showHoverTip` and `render`), the box outlined on the face looked at and
//! the value written in it (`ScrollValueRenderer.tick`, `FilteringRenderer.tick` and the
//! `ValueBox` outlines they show).
//!
//! The tip is the behaviour's label in Create's title colour, then what a click does: "Click and
//! hold to edit" for a value, "Click with item to set" or "to replace" for a filter (and "Click
//! and hold for amount" where it takes one). It shows after the box has been looked at for a few
//! ticks (`hoverWarmup`) and fades out over 5 ticks.

use std::sync::Mutex;

use mod_api::{
    ClientHost, Compound, Hand, LivingRef, Text, WorldDepth, WorldDrawContext, WorldLine, WorldText,
};

use super::value_box::{self, Found, Kind};
use crate::kinetics::geometry::Dir;

struct Hover {
    warmup: i32,
    ticks: i32,
    tip: Vec<String>,
}

static HOVER: Mutex<Hover> = Mutex::new(Hover {
    warmup: 0,
    ticks: 0,
    tip: Vec::new(),
});

/// `ValueSettingsClient` title colour (`0xFBDC7D`) and text colour.
const TITLE: u32 = 0xFBDC7D;
const TEXT: u32 = 0xFFFFFF;
/// The box outlines: the looked-at box white, the others a faint grey (`isPassive`).
const OUTLINE: u32 = 0xFFFF_FFFF;
const VALUE: u32 = 0xFFED_EDED;

fn tr(host: &dyn ClientHost, key: &str) -> String {
    host.text_string(&Text::translate(key, Vec::new()))
        .unwrap_or_else(|_| key.to_owned())
}

/// The box under the crosshair: its block, the slot hit and the block entity's data.
struct Target {
    pos: [i32; 3],
    id: String,
    face: Dir,
    /// Where the crosshair meets the block.
    hit: [f64; 3],
    found: Option<Found>,
    nbt: Option<Compound>,
}

fn target(host: &dyn ClientHost) -> Option<Target> {
    let mod_api::CrosshairTarget::Block { pos, hit, .. } = host.crosshair_target()? else {
        return None;
    };
    let pos = [pos.x, pos.y, pos.z];
    let level = host.level(&host.dimension())?;
    let id = level.block(host, pos)?.id(host);
    if !value_box::has_boxes(&id) {
        return None;
    }
    let face = Dir::from_offset(hit.face)?;
    let nbt = host.block_entity(level, pos).and_then(|e| e.data(host));
    let found = value_box::find(
        host,
        level,
        pos,
        face,
        hit.point,
        nbt.as_ref(),
        holds_wrench(host),
    );
    Some(Target {
        pos,
        id,
        face,
        hit: hit.point,
        found,
        nbt,
    })
}

fn main_hand(host: &dyn ClientHost) -> Option<String> {
    let player = host.local_player()?;
    LivingRef::new(player.entity())
        .hand_item(host, Hand::Main)
        .map(|s| s.item().id(host))
}

fn holds_wrench(host: &dyn ClientHost) -> bool {
    main_hand(host).as_deref() == Some("create:wrench")
}

/// `ValueSettingsInputHandler.canInteract` for the local player.
fn may_interact(host: &dyn ClientHost) -> bool {
    let Some(player) = host.local_player() else {
        return false;
    };
    if player.entity().is_shift_key_down(host) == Some(true) {
        return false;
    }
    player.is_spectator(host) != Some(true) && player.may_build(host) != Some(false)
}

/// The behaviour's label (`ScrollValueBehaviour.label`, `FilteringBehaviour.getLabel`).
fn label(host: &dyn ClientHost, id: &str, found: Found, nbt: Option<&Compound>) -> String {
    match found.kind {
        Kind::Filter | Kind::SidedFilter => tr(
            host,
            match id {
                "create:mechanical_saw" => "create.logistics.recipe_filter",
                "create:smart_fluid_pipe" => "create.logistics.fluid_filter",
                _ => "create.logistics.filter",
            },
        ),
        _ => tr(host, value_box::board(host, id, found, nbt).title),
    }
}

/// The lines of the tip for the box `found`.
fn tip(host: &dyn ClientHost, t: &Target, found: Found) -> Vec<String> {
    if t.id == crate::packages::gauge::panel::GAUGE {
        return crate::packages::gauge::hover::tip(host, t.nbt.as_ref(), found.index);
    }
    let mut out = vec![label(host, &t.id, found, t.nbt.as_ref())];
    match found.kind {
        Kind::Filter | Kind::SidedFilter => {
            let empty = t
                .nbt
                .as_ref()
                .and_then(|n| value_box::filter_on(n, found.kind, found.side))
                .is_none();
            out.push(tr(
                host,
                if empty {
                    "create.logistics.filter.click_to_set"
                } else {
                    "create.logistics.filter.click_to_replace"
                },
            ));
            if found.settings {
                out.push(tr(host, "create.logistics.filter.hold_to_set_amount"));
            }
        }
        _ => out.push(tr(host, "create.gui.value_settings.hold_to_edit")),
    }
    out
}

/// `ValueSettingsClient.tick` (the tip's timers) and the renderers' `tick` (which box is hit).
pub fn client_tick(host: &dyn ClientHost) {
    let mut hover = HOVER.lock().unwrap();
    if hover.warmup > 0 {
        hover.warmup -= 1;
    }
    if hover.ticks > 0 {
        hover.ticks -= 1;
    }
    if host.mod_screen().is_some() || !may_interact(host) {
        return;
    }
    let Some(t) = target(host) else { return };
    let Some(found) = t.found else { return };
    // `showHoverTip`.
    if hover.warmup < 6 {
        hover.warmup += 2;
        return;
    }
    hover.warmup += 1;
    hover.ticks = if hover.ticks == 0 {
        11
    } else {
        hover.ticks.max(6)
    };
    hover.tip = tip(host, &t, found);
}

/// `ValueSettingsClient.render`: the tip centred 75 px above the bottom, fading in and out.
pub fn render(host: &dyn ClientHost, event: &mut mod_api::GuiRenderPostEvent<'_>) {
    if event.gui_hidden || !may_interact(host) {
        return;
    }
    let hover = HOVER.lock().unwrap();
    if hover.ticks == 0 || hover.tip.is_empty() {
        return;
    }
    let ticks = hover.ticks as f32;
    let alpha = if ticks > 5.0 {
        (11.0 - ticks) / 5.0
    } else {
        (ticks / 5.0).min(1.0)
    };
    // Below a quarter the font drops the text altogether (`ARGB.alpha < 4`): keep it visible.
    let a = ((alpha.clamp(0.0, 1.0) * 255.0) as u32).max(8) << 24;
    let draw = &mut *event.batch;
    let [w, h] = draw.size();
    let mut y = h - 75.0 - hover.tip.len() as f32 * 12.0;
    for (i, line) in hover.tip.iter().enumerate() {
        let width = draw.text_width(line);
        let color = a | if i == 0 { TITLE } else { TEXT };
        draw.text(line, [w / 2.0 - (width / 2.0).floor(), y], color, true);
        y += 12.0;
    }
}

/// The value a box shows (`formatValue`, `getCountLabelForValueBox`); empty for icons.
fn shown_value(host: &dyn ClientHost, t: &Target, found: Found) -> String {
    let nbt = t.nbt.as_ref();
    match found.kind {
        Kind::Speed => {
            let (_, v) = value_box::current(found, nbt);
            v.to_string()
        }
        Kind::Range => (value_box::current(found, nbt).1 + 1).to_string(),
        // `TableClothFilteringBehaviour.getCountLabelForValueBox`: the price, once there is a
        // payment item (`isCountVisible`).
        Kind::Filter if t.id.ends_with("_table_cloth") => match nbt {
            Some(d) if crate::packages::shop::cloth::payment_item(host, d).is_some() => {
                crate::packages::shop::cloth::payment_amount(host, d).to_string()
            }
            _ => String::new(),
        },
        Kind::Filter if found.settings => {
            let board = value_box::board(host, &t.id, found, nbt);
            let (row, v) = value_box::current(found, nbt);
            if row == 0 && v == board.max {
                "*".into()
            } else {
                v.to_string()
            }
        }
        _ => String::new(),
    }
}

/// The boxes on the face looked at, the hit one outlined (`ScrollValueRenderer.addBox`,
/// `FilteringRenderer.tick`).
pub fn draw(host: &dyn ClientHost, draw: &mut dyn WorldDrawContext) {
    if host.mod_screen().is_some() {
        return;
    }
    let Some(t) = target(host) else { return };
    let Some(level) = host.level(&host.dimension()) else {
        return;
    };
    let sneaking = !may_interact(host);
    let wrench = holds_wrench(host);
    let mut lines = Vec::new();
    let mut texts = Vec::new();
    for (index, &kind) in value_box::kinds(&t.id).iter().enumerate() {
        if kind == Kind::Range && !wrench {
            continue;
        }
        // `FilteringRenderer.tick` shows nothing to a sneaking player.
        if sneaking && matches!(kind, Kind::Filter | Kind::SidedFilter) {
            continue;
        }
        let Some(offset) = value_box::slot(host, level, t.pos, &t.id, index as u8, t.face) else {
            continue;
        };
        let hit = t.found.is_some_and(|f| f.index as usize == index);
        let n = t.face.normal().map(f64::from);
        // On the surface looked at (a slot may sit a little inside the casing), a little off it
        // so the outline isn't hidden in it.
        let c = [0, 1, 2].map(|i| {
            if n[i] != 0.0 {
                t.hit[i] + n[i] * 0.01
            } else {
                f64::from(t.pos[i]) + offset[i]
            }
        });
        let found = Found {
            index: index as u8,
            kind,
            side: t.face,
            settings: t
                .found
                .is_some_and(|f| f.index as usize == index && f.settings)
                || kind == Kind::Speed
                || kind == Kind::Range,
        };
        if hit && !sneaking {
            square(&mut lines, c, t.face, 0.1875, OUTLINE);
        }
        let (value, colour) = if t.id == crate::packages::gauge::panel::GAUGE {
            let (v, rgb) = crate::packages::gauge::hover::count_label(host, t.nbt.as_ref(), found.index);
            (v, 0xFF00_0000 | rgb)
        } else {
            (shown_value(host, &t, found), VALUE)
        };
        if !value.is_empty() {
            // A gauge's label goes in front of the panel's item (drawn off the plate), and so
            // does a shop's price, over the tag's item.
            let cloth = t.id.ends_with("_table_cloth");
            let off = if t.id == crate::packages::gauge::panel::GAUGE || cloth { 0.08 } else { 0.02 };
            // The price sits on a flat tag under its item: drawn over it, not tested against it.
            let depth = if cloth { WorldDepth::ThroughWalls } else { WorldDepth::Tested };
            texts.push(WorldText::new([c[0] + n[0] * off, c[1] + n[1] * off, c[2] + n[2] * off], value, colour, depth).scale(0.45));
        }
    }
    if !lines.is_empty() {
        let _ = draw.lines(&lines);
    }
    for text in &texts {
        let _ = draw.text(text);
    }
}

/// A square of half-size `h` around `c` in the plane of `face`.
fn square(out: &mut Vec<WorldLine>, c: [f64; 3], face: Dir, h: f64, color: u32) {
    let n = face.normal();
    let (u, v) = if n[0] != 0 {
        ([0.0, 1.0, 0.0], [0.0, 0.0, 1.0])
    } else if n[1] != 0 {
        ([1.0, 0.0, 0.0], [0.0, 0.0, 1.0])
    } else {
        ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0])
    };
    let corner = |a: f64, b: f64| [0, 1, 2].map(|i| c[i] + u[i] * a * h + v[i] * b * h);
    let pts = [
        corner(-1.0, -1.0),
        corner(1.0, -1.0),
        corner(1.0, 1.0),
        corner(-1.0, 1.0),
    ];
    for i in 0..4 {
        out.push(WorldLine::new(
            pts[i],
            pts[(i + 1) % 4],
            color,
            2.0,
            WorldDepth::Tested,
        ));
    }
}
