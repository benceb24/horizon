//! `FactoryPanelConnectionHandler`: after "new input" (or "relocate") in a gauge's screen, the
//! next use on another panel connects it as an input (or the next use on a free spot moves the
//! gauge there). The panel blinks its outline meanwhile and the action bar says what to do.

use std::sync::Mutex;

use mod_api::{ClientHost, Flow, Text, WorldDepth, WorldLine};

use super::behaviour;
use super::panel::{self, Orientation, PanelPos, Panels};
use crate::kinetics::geometry::Axis;

struct Mode {
    from: PanelPos,
    relocating: bool,
    target: Option<PanelPos>,
}

static MODE: Mutex<Option<Mode>> = Mutex::new(None);

/// `startConnection` / `startRelocating`.
pub fn start(_host: &mut dyn ClientHost, from: PanelPos, relocating: bool) {
    *MODE.lock().unwrap() = Some(Mode { from, relocating, target: None });
}

fn level_panels(host: &dyn ClientHost, pos: [i32; 3]) -> Option<Panels> {
    let level = host.local_player().and_then(|p| p.level(host))?;
    behaviour::panels_at(host, level, pos)
}

fn orientation(host: &dyn ClientHost, pos: [i32; 3]) -> Option<Orientation> {
    let level = host.local_player().and_then(|p| p.level(host))?;
    behaviour::is_gauge(host, level, pos).then(|| Orientation::of(host, level, pos))
}

fn say(host: &mut dyn ClientHost, text: Text) {
    let _ = host.show_action_bar(text);
}

fn red(key: &str) -> Text {
    crate::ui::colored(crate::ui::lang(key), 0xFF5555, false)
}

fn green(text: Text) -> Text {
    crate::ui::colored(text, 0x55FF55, false)
}

fn deny(host: &dyn ClientHost) {
    crate::fx::play_ui(host, crate::fx::sounds::DENY, 1.0);
}

fn axis_of(d: crate::kinetics::geometry::Dir) -> usize {
    match d.axis() {
        Axis::X => 0,
        Axis::Y => 1,
        Axis::Z => 2,
    }
}

/// `checkForIssues(from, to)`.
fn issues(host: &dyn ClientHost, from: PanelPos, to: PanelPos) -> Option<&'static str> {
    let Some(f) = level_panels(host, from.pos) else { return Some("factory_panel.connection_aborted") };
    let fp = f.get(from.slot);
    if !fp.active {
        return Some("factory_panel.connection_aborted");
    }
    if fp.find_by(to).is_some() {
        return Some("factory_panel.already_connected");
    }
    if fp.targeted_by.len() >= behaviour::MAX_INPUTS {
        return Some("factory_panel.cannot_add_more_inputs");
    }
    let (Some(o1), Some(o2)) = (orientation(host, to.pos), orientation(host, from.pos)) else {
        return Some("factory_panel.connection_aborted");
    };
    if o1 != o2 {
        return Some("factory_panel.same_orientation");
    }
    let diff = [0, 1, 2].map(|i| to.pos[i] - from.pos[i]);
    if diff[axis_of(o1.connected())] != 0 {
        return Some("factory_panel.same_surface");
    }
    if diff.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() >= 16.0 * 16.0 {
        return Some("factory_panel.too_far_apart");
    }
    let t = level_panels(host, to.pos)?;
    if t.restocker {
        return Some("factory_panel.input_in_restock_mode");
    }
    if !t.get(to.slot).has_filter() || !fp.has_filter() {
        return Some("factory_panel.no_item");
    }
    None
}

/// `onRightClick` and `panelClicked`: the use key while connecting.
pub fn interaction_key(host: &mut dyn ClientHost, event: &mut mod_api::InteractionKeyMappingTriggeredEvent) -> Flow {
    if event.key != mod_api::InteractionKey::Use || event.hand != mod_api::Hand::Main {
        return Flow::Continue;
    }
    let mut guard = MODE.lock().unwrap();
    let Some(mode) = guard.as_mut() else { return Flow::Continue };
    let sneaking = host.local_player().and_then(|p| p.entity().is_shift_key_down(&*host)) == Some(true);
    let cancel = |event: &mut mod_api::InteractionKeyMappingTriggeredEvent| {
        event.cancelled = true;
        event.swing_hand = false;
        Flow::Cancel
    };
    if mode.relocating {
        let target = if sneaking { None } else { mode.target };
        let from = mode.from;
        *guard = None;
        drop(guard);
        match target {
            Some(t) => super::screen::send_connect(host, t, from, true),
            None => say(host, crate::ui::lang("factory_panel.relocation_aborted")),
        }
        return cancel(event);
    }
    let from = mode.from;
    let target = match host.crosshair_target() {
        Some(mod_api::CrosshairTarget::Block { pos, hit, .. }) => Some((pos, hit.point)),
        _ => None,
    };
    let Some((pos, point)) = target else {
        if sneaking {
            *guard = None;
            drop(guard);
            say(host, crate::ui::lang("factory_panel.connection_aborted"));
            return cancel(event);
        }
        return Flow::Continue;
    };
    let pos: [i32; 3] = [pos.x, pos.y, pos.z];
    if let Some(level) = host.local_player().and_then(|p| p.level(&*host))
        && super::support::is_support(&*host, level, pos)
    {
        *guard = None;
        drop(guard);
        link_clicked(host, from, pos);
        return cancel(event);
    }
    let Some(o) = orientation(&*host, pos) else {
        // `missed`: another block.
        *guard = None;
        drop(guard);
        say(host, crate::ui::lang("factory_panel.connection_aborted"));
        return cancel(event);
    };
    let local = [0, 1, 2].map(|i| point[i] - f64::from(pos[i]));
    let slot = panel::targeted_slot(o, local);
    let Some(ps) = level_panels(&*host, pos) else { return Flow::Continue };
    if !ps.get(slot).active {
        return Flow::Continue;
    }
    // `panelClicked`.
    let clicked = PanelPos { pos, slot };
    *guard = None;
    drop(guard);
    if clicked == from {
        say(host, Text::literal(""));
        return cancel(event);
    }
    if let Some(issue) = issues(&*host, from, clicked) {
        say(host, red(issue));
        deny(&*host);
        return cancel(event);
    }
    super::screen::send_connect(host, clicked, from, false);
    let name = |p: PanelPos| {
        level_panels(&*host, p.pos)
            .and_then(|ps| ps.get(p.slot).filter_stack(&*host))
            .map(|s| {
                s.display_name(&*host).unwrap_or_else(|| {
                    let id = s.item().id(&*host);
                    let kind = if host.block_key(&id).is_some() { "block" } else { "item" };
                    Text::translate(format!("{kind}.{}", id.replace(':', ".")), Vec::new())
                })
            })
            .unwrap_or_else(|| Text::literal(""))
    };
    let text = Text::translate("create.factory_panel.panels_connected".to_owned(), vec![name(clicked), name(from)]);
    say(host, green(text));
    if let Some(p) = host.local_player().and_then(|p| p.entity().position(&*host)) {
        let play = mod_api::SoundPlay::at("minecraft:block.amethyst_block.place", mod_api::SoundSource::Blocks, p).with_volume(0.5).with_pitch(0.5);
        let _ = host.play_local_sound(&play, 0);
    }
    cancel(event)
}

/// `checkForIssues(from, link)` (F6): the link faces the way the gauge does, on its surface,
/// within 16 blocks.
fn link_issues(host: &dyn ClientHost, from: PanelPos, link: [i32; 3]) -> Option<&'static str> {
    let Some(f) = level_panels(host, from.pos) else { return Some("factory_panel.connection_aborted") };
    if !f.get(from.slot).active {
        return Some("factory_panel.connection_aborted");
    }
    let o = orientation(host, from.pos)?;
    let level = host.local_player().and_then(|p| p.level(host))?;
    let facing = level.block_property(host, link, "facing").and_then(|s| crate::kinetics::geometry::Dir::parse(&s));
    if facing.is_some_and(|d| d != o.connected()) {
        return Some("factory_panel.same_orientation");
    }
    let diff = [0, 1, 2].map(|i| link[i] - from.pos[i]);
    if diff[axis_of(o.connected())] != 0 {
        return Some("factory_panel.same_surface");
    }
    if diff.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() >= 16.0 * 16.0 {
        return Some("factory_panel.too_far_apart");
    }
    None
}

/// `onRightClick` on a block with a `FactoryPanelSupportBehaviour` (F6): the link's slot nearest
/// the gauge becomes its input.
fn link_clicked(host: &mut dyn ClientHost, from: PanelPos, link: [i32; 3]) {
    if let Some(issue) = link_issues(&*host, from, link) {
        say(host, red(issue));
        deny(&*host);
        return;
    }
    let Some(o) = orientation(&*host, from.pos) else { return };
    let mut best = None;
    let mut best_distance = f64::INFINITY;
    for slot in panel::Slot::ALL {
        let at = PanelPos { pos: link, slot };
        let d = super::render::path_diff(o, from, at);
        let len = d[0] * d[0] + d[1] * d[1];
        if !(best_distance < len) {
            best_distance = len;
            best = Some(at);
        }
    }
    let Some(best) = best else { return };
    super::screen::send_connect(host, best, from, false);
    let name = host
        .local_player()
        .and_then(|p| p.level(&*host))
        .and_then(|l| l.block(&*host, link))
        .map(|b| b.id(&*host))
        .map(|id| Text::translate(format!("block.{}", id.replace(':', ".")), Vec::new()))
        .unwrap_or_else(|| Text::literal(""));
    say(host, green(Text::translate("create.factory_panel.link_connected".to_owned(), vec![name])));
    if let Some(p) = host.local_player().and_then(|p| p.entity().position(&*host)) {
        let play = mod_api::SoundPlay::at("minecraft:block.amethyst_block.place", mod_api::SoundSource::Blocks, p).with_volume(0.5).with_pitch(0.5);
        let _ = host.play_local_sound(&play, 0);
    }
}

/// `clientTick`: the hint, and (relocating) the spot under the crosshair.
pub fn client_tick(host: &mut dyn ClientHost) {
    let mut guard = MODE.lock().unwrap();
    let Some(mode) = guard.as_mut() else { return };
    let near = host
        .local_player()
        .and_then(|p| p.entity().position(&*host))
        .is_some_and(|p| (0..3).map(|i| (p[i] - f64::from(mode.from.pos[i]) - 0.5).powi(2)).sum::<f64>() < 16.0 * 16.0);
    let alive = level_panels(&*host, mode.from.pos).is_some_and(|ps| ps.get(mode.from.slot).active);
    if !near || !alive {
        *guard = None;
        drop(guard);
        say(host, Text::literal(""));
        return;
    }
    let key = if mode.relocating { "factory_panel.click_to_relocate" } else { "factory_panel.click_second_panel" };
    if mode.relocating {
        mode.target = relocation_target(&*host, mode.from);
    }
    drop(guard);
    say(host, crate::ui::lang(key));
}

/// The free spot a relocation would go to, under the crosshair.
fn relocation_target(host: &dyn ClientHost, from: PanelPos) -> Option<PanelPos> {
    let Some(mod_api::CrosshairTarget::Block { hit, .. }) = host.crosshair_target() else { return None };
    let level = host.local_player().and_then(|p| p.level(host))?;
    let o = orientation(host, from.pos)?;
    let n = hit.face;
    let p = [0, 1, 2].map(|i| hit.point[i] + f64::from(n[i]) * 0.03125);
    let pos = p.map(|v| v.floor() as i32);
    let local = [0, 1, 2].map(|i| p[i] - f64::from(pos[i]));
    let slot = panel::targeted_slot(o, local);
    let diff = [0, 1, 2].map(|i| pos[i] - from.pos[i]);
    if diff[axis_of(o.connected())] != 0 {
        return None;
    }
    // `canSurvive`: a block with collision behind it; no packager there.
    let back = o.connected().opposite().normal();
    let behind = [pos[0] + back[0], pos[1] + back[1], pos[2] + back[2]];
    let behind_id = level.block(host, behind)?.id(host);
    if matches!(behind_id.as_str(), "minecraft:air" | "minecraft:cave_air" | "minecraft:water" | "minecraft:lava") {
        return None;
    }
    if behind_id == "create:packager" {
        return None;
    }
    Some(PanelPos { pos, slot })
}

/// The blinking box round the panel connecting from, and the relocation target.
pub fn world_draw(host: &dyn ClientHost, draw: &mut dyn mod_api::WorldDrawContext) {
    let guard = MODE.lock().unwrap();
    let Some(mode) = guard.as_ref() else { return };
    let Some(o) = orientation(host, mode.from.pos) else { return };
    let ticks = host.local_player().and_then(|p| p.level(host)).and_then(|l| l.game_time(host)).unwrap_or(0);
    let mut lines = Vec::new();
    let color = if ticks % 16 > 8 { 0x38B764 } else { 0xA7F070 };
    lines.extend(panel_box(o, mode.from, color));
    if let Some(t) = mode.target {
        lines.extend(panel_box(o, t, 0xEEEEEE));
    }
    let _ = draw.lines(&lines);
}

/// `getBB`: 3 pixels round the slot's centre, flat on the gauge's plane.
fn panel_box(o: Orientation, at: PanelPos, rgb: u32) -> Vec<WorldLine> {
    let c = panel::slot_centre(o, at.slot);
    let c = [0, 1, 2].map(|i| c[i] + f64::from(at.pos[i]));
    let axis = axis_of(o.connected());
    let r = 3.0 / 16.0;
    let lo = [0, 1, 2].map(|i| if i == axis { c[i] } else { c[i] - r });
    let hi = [0, 1, 2].map(|i| if i == axis { c[i] } else { c[i] + r });
    let corner = |i: usize| {
        [
            if i & 1 == 0 { lo[0] } else { hi[0] },
            if i & 2 == 0 { lo[1] } else { hi[1] },
            if i & 4 == 0 { lo[2] } else { hi[2] },
        ]
    };
    let mut out = Vec::new();
    for a in 0..8usize {
        for bit in [1usize, 2, 4] {
            if a & bit == 0 && corner(a) != corner(a | bit) {
                out.push(WorldLine::new(corner(a), corner(a | bit), 0xFF00_0000 | rgb, 2.0, WorldDepth::Tested));
            }
        }
    }
    out
}

pub fn gui_render(_host: &dyn ClientHost, _event: &mut mod_api::GuiRenderPostEvent<'_>) {}
