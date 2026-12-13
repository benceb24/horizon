//! `FactoryPanelSupportBehaviour`: gauges wired to redstone links. Not ported yet (risk #18 of
//! the plan: restocking and recipes first). A gauge loaded with link connections keeps them in
//! its data (`targetedByLinks`); they do nothing here.

use mod_api::{LevelRef, ServerHost};

use super::panel::{PanelPos, Panels, Slot};

/// Whether the block at `pos` is a link a gauge can wire to.
pub fn is_support(_host: &dyn mod_api::Host, _level: LevelRef, _pos: [i32; 3]) -> bool {
    false
}

/// `addConnection` from a link.
pub fn connect_link(_host: &mut dyn ServerHost, _level: LevelRef, _to: PanelPos, _from: PanelPos) {}

/// `checkForRedstoneInput`: true when `redstonePowered` changed.
pub fn check_redstone_input(_host: &mut dyn ServerHost, _level: LevelRef, _ps: &mut Panels, _slot: Slot) -> bool {
    false
}

/// `notifyRedstoneOutputs`.
pub fn notify_redstone_outputs(_host: &mut dyn ServerHost, _level: LevelRef, _pos: [i32; 3], _ps: &Panels, _slot: Slot) {}

/// `disconnectAllLinks`.
pub fn disconnect_all_links(_host: &mut dyn ServerHost, _level: LevelRef, _at: PanelPos, ps: &mut Panels) {
    ps.get_mut(_at.slot).targeted_by_links.clear();
}
