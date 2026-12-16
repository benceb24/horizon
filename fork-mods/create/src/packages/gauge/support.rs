//! `FactoryPanelSupportBehaviour`: gauges wired to redstone links and display links (package F6).
//!
//! A gauge's "new input" connection mode can end on a redstone link or a display link that faces
//! the same way on the gauge's surface. The gauge keeps the link in `TargetedByLinks` (by the
//! link's position and the slot nearest the gauge); the link keeps the gauge in `LinkedGauges`
//! (Create's key, a list of `FactoryPanelPosition`).
//!
//! - A receiver link pauses its gauges while it hears a signal (`checkForRedstoneInput`,
//!   `redstonePowered`).
//! - A transmitter link sends 15 while any of its gauges is satisfied
//!   (`shouldBePoweredTristate`, read by `RedstoneLinkBlock.updateTransmittedSignal`).
//! - A display link reads its gauges instead of the block behind it (`getSourcePosition`) and
//!   shows their status (`FactoryGaugeDisplaySource`); a gauge whose state changes refreshes it.

use mod_api::{Compound, Host, LevelRef, ServerHost, Tag};

use super::behaviour;
use super::panel::{PanelPos, Panels, Slot};

pub const LINKED_GAUGES: &str = "LinkedGauges";
pub const REDSTONE_LINK: &str = "create:redstone_link";
pub const DISPLAY_LINK: &str = "create:display_link";

fn block_id(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<String> {
    level.block(host, pos).map(|b| b.id(host))
}

/// Whether the block at `pos` is a link a gauge can wire to.
pub fn is_support(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    matches!(block_id(host, level, pos).as_deref(), Some(REDSTONE_LINK | DISPLAY_LINK))
}

/// A link's `LinkedGauges`.
pub fn linked_gauges(nbt: &Compound) -> Vec<PanelPos> {
    match nbt.get(&LINKED_GAUGES.into()) {
        Some(Tag::List(l)) => l.iter().filter_map(PanelPos::load).collect(),
        _ => Vec::new(),
    }
}

fn put_linked(nbt: &mut Compound, list: &[PanelPos]) {
    nbt.insert(LINKED_GAUGES.into(), Tag::List(list.iter().map(PanelPos::save).collect()));
}

/// Edits the `LinkedGauges` of the link at `pos` and syncs it; then `tick` → `notifyLink` for a
/// link that isn't an output (a transmitter or a display link).
fn edit_link(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], f: impl FnOnce(&mut Vec<PanelPos>)) {
    if !is_support(&*host, level, pos) {
        return;
    }
    let Some(e) = host.block_entity(level, pos) else { return };
    let Some(mut data) = e.data(&*host) else { return };
    let mut list = linked_gauges(&data);
    let before = list.clone();
    f(&mut list);
    if list == before {
        return;
    }
    put_linked(&mut data, &list);
    let _ = e.replace_data(host, data);
    crate::features::shared().kinetics.sync(level.dimension_id(), pos);
    notify_link(host, level, pos);
}

/// `isOutput`: a receiver link (it gives its gauges a signal); transmitters and display links
/// take one from them.
fn is_output(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    block_id(host, level, pos).as_deref() == Some(REDSTONE_LINK)
        && level.block_property(host, pos, "receiver").as_deref() == Some("true")
}

/// `notifyLink`: a display link gathers again; a transmitter reads its gauges in its own tick.
fn notify_link(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    if block_id(&*host, level, pos).as_deref() == Some(DISPLAY_LINK) {
        crate::redstone::display::refresh_link(level.dimension_id(), pos);
    }
}

/// `addConnection` from a link: the panel at `to` takes the link at `from` (its position and the
/// slot nearest the gauge), and the link remembers the panel.
pub fn connect_link(host: &mut dyn ServerHost, level: LevelRef, to: PanelPos, from: PanelPos) {
    let added = behaviour::edit(host, level, to.pos, |_, ps| {
        let p = ps.get_mut(to.slot);
        if !p.active {
            return false;
        }
        p.targeted_by_links.retain(|c| c.from.pos != from.pos);
        p.targeted_by_links.push(super::panel::Conn::new(from));
        true
    });
    if added != Some(true) {
        return;
    }
    edit_link(host, level, from.pos, |l| {
        if !l.contains(&to) {
            l.push(to);
        }
    });
}

/// Links broken (`FactoryPanelSupportBehaviour.destroy`): their position and the panels they were
/// wired to, for the gauges' level tick.
static REMOVED_LINKS: std::sync::Mutex<Vec<([i32; 3], Vec<PanelPos>)>> = std::sync::Mutex::new(Vec::new());

/// A link block entity with data `nbt` was broken at `pos` (its `pre_remove_side_effects`).
pub fn link_removed(pos: [i32; 3], nbt: &Compound) {
    let panels = linked_gauges(nbt);
    if !panels.is_empty() {
        REMOVED_LINKS.lock().unwrap().push((pos, panels));
    }
}

/// `destroy`: each loaded panel the broken links fed forgets them (`targetedByLinks.remove`) and
/// tells its clients (`notifyUpdate`). The queue has no level: a link still there (another level's
/// position) is skipped.
pub fn forget_removed_links(host: &mut dyn ServerHost, level: LevelRef) {
    let removed = std::mem::take(&mut *REMOVED_LINKS.lock().unwrap());
    for (link, panels) in removed {
        if is_support(&*host, level, link) {
            continue;
        }
        for at in panels {
            if !level.is_loaded(&*host, at.pos) {
                continue;
            }
            let _ = behaviour::edit(host, level, at.pos, |_, ps| {
                ps.get_mut(at.slot).targeted_by_links.retain(|c| c.from.pos != link);
            });
        }
    }
}

/// `shouldPanelBePowered` of the link at `pos`: a receiver hearing a signal. None when the link
/// isn't loaded or is gone (Create then leaves the panel as it is).
fn link_powers(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<bool> {
    if !level.is_loaded(host, pos) || !is_support(host, level, pos) {
        return None;
    }
    if !is_output(host, level, pos) {
        return Some(false);
    }
    let data = host.block_entity(level, pos)?.data(host)?;
    Some(crate::kinetics::world::get_i32(&data, "Receive") > 0)
}

/// `checkForRedstoneInput`: true when `redstonePowered` changed. A link block that is gone is
/// forgotten first (`FactoryPanelSupportBehaviour.destroy` → `targetedByLinks.remove`).
pub fn check_redstone_input(host: &mut dyn ServerHost, level: LevelRef, ps: &mut Panels, slot: Slot) -> bool {
    let p = ps.get_mut(slot);
    if !p.active {
        return false;
    }
    let before = p.targeted_by_links.len();
    p.targeted_by_links.retain(|c| !level.is_loaded(&*host, c.from.pos) || is_support(&*host, level, c.from.pos));
    let forgot = p.targeted_by_links.len() != before;
    let mut should = false;
    for c in &p.targeted_by_links {
        match link_powers(&*host, level, c.from.pos) {
            Some(v) => should |= v,
            None => return forgot,
        }
    }
    if should != p.redstone_powered {
        p.redstone_powered = should;
        p.timer = 1;
        return true;
    }
    forgot
}

/// `notifyRedstoneOutputs`: the links this panel feeds hear that it changed.
pub fn notify_redstone_outputs(host: &mut dyn ServerHost, level: LevelRef, _pos: [i32; 3], ps: &Panels, slot: Slot) {
    let links: Vec<[i32; 3]> = ps.get(slot).targeted_by_links.iter().map(|c| c.from.pos).collect();
    for at in links {
        if !level.is_loaded(&*host, at) || !is_support(&*host, level, at) || is_output(&*host, level, at) {
            return;
        }
        notify_link(host, level, at);
    }
}

/// `disconnectAllLinks`: the links let go of the panel at `at`.
pub fn disconnect_all_links(host: &mut dyn ServerHost, level: LevelRef, at: PanelPos, ps: &mut Panels) {
    let links: Vec<[i32; 3]> = ps.get(at.slot).targeted_by_links.iter().map(|c| c.from.pos).collect();
    ps.get_mut(at.slot).targeted_by_links.clear();
    for l in links {
        edit_link(host, level, l, |list| list.retain(|p| *p != at));
    }
}

/// `shouldBePoweredTristate` of a link whose data is `nbt`: Some(15) while one of its gauges is
/// satisfied with a target, Some(0) otherwise, None while one isn't loaded.
pub fn panel_power(host: &dyn Host, level: LevelRef, nbt: &Compound) -> Option<i32> {
    for at in linked_gauges(nbt) {
        if !level.is_loaded(host, at.pos) {
            return None;
        }
        let Some(p) = behaviour::panel_at(host, level, at, None) else { continue };
        if p.satisfied && p.count != 0 {
            return Some(15);
        }
    }
    Some(0)
}

/// `notifyPanels` (a receiver's signal changed, `updateSelfAndAttached`): its gauges check their
/// input now.
pub fn notify_panels(host: &mut dyn ServerHost, level: LevelRef, link: [i32; 3]) {
    let Some(data) = host.block_entity(level, link).and_then(|e| e.data(&*host)) else { return };
    for at in linked_gauges(&data) {
        if !level.is_loaded(&*host, at.pos) {
            continue;
        }
        let _ = behaviour::edit(host, level, at.pos, |h, ps| {
            check_redstone_input(h, level, ps, at.slot);
        });
    }
}
