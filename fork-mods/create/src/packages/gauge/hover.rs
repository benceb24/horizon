//! What a player sees looking at a gauge panel (package F6): the hover tip
//! (`FactoryPanelBehaviour.getLabel`, `getTip`, `getAmountTip`) and the count in its box
//! (`getCountLabelForValueBox`: "12▤/20" while it has a target, the level alone without one).
//! `logistics::value_hover` asks here for `create:factory_gauge`.

use mod_api::{ClientHost, Compound, Text};

use super::panel::{Panels, Slot};

fn tr(host: &dyn ClientHost, key: &str) -> String {
    host.text_string(&Text::translate(key, Vec::new())).unwrap_or_else(|_| key.to_owned())
}

fn name(host: &dyn ClientHost, p: &super::panel::Panel) -> String {
    let stack = p.filter_stack(host);
    host.text_string(&super::behaviour::item_name(host, stack.as_ref())).unwrap_or_default()
}

/// The tip's lines: `getLabel`, then what a click does.
pub fn tip(host: &dyn ClientHost, nbt: Option<&Compound>, which: u8) -> Vec<String> {
    let Some(nbt) = nbt else { return Vec::new() };
    let ps = Panels::load(nbt);
    let p = ps.get(Slot::ALL[which as usize & 3]);
    let label = if !p.targeted_by.is_empty() && p.count == 0 {
        tr(host, "create.gui.factory_panel.no_target_amount_set")
    } else if p.missing_address(ps.restocker) {
        tr(host, "create.gui.factory_panel.address_missing")
    } else if !p.has_filter() {
        tr(host, "create.factory_panel.new_factory_task")
    } else if p.waiting {
        tr(host, "create.factory_panel.some_links_unloaded")
    } else if p.count != 0 && !p.targeted_by.is_empty() {
        let state = if p.redstone_powered {
            format!(" {}", tr(host, "create.factory_panel.redstone_paused"))
        } else if !p.satisfied {
            format!(" {}", tr(host, "create.factory_panel.in_progress"))
        } else {
            String::new()
        };
        format!("{}{state}", name(host, p))
    } else {
        name(host, p)
    };
    let mut out = vec![label];
    if p.has_filter() {
        out.push(tr(host, "create.factory_panel.click_to_configure"));
        out.push(tr(host, "create.factory_panel.hold_to_set_amount"));
    } else {
        out.push(tr(host, "create.logistics.filter.click_to_set"));
    }
    out
}

/// `getCountLabelForValueBox`, with its main colour (Create pads it with spaces to sit beside the
/// item; the port centres it in the box).
pub fn count_label(host: &dyn ClientHost, nbt: Option<&Compound>, which: u8) -> (String, u32) {
    let Some(nbt) = nbt else { return (String::new(), 0) };
    let ps = Panels::load(nbt);
    let p = ps.get(Slot::ALL[which as usize & 3]);
    let Some(stack) = p.filter_stack(host) else { return (String::new(), 0) };
    if p.waiting {
        return ("?".into(), 0xFFFFFF);
    }
    let level = p.last_level;
    let inf = level >= 1_000_000_000;
    let max = host.max_stack_size(stack.item()).unwrap_or(64).max(1) as i32;
    let in_storage = level / if p.up_to { 1 } else { max };
    let stacks = if p.up_to { "" } else { "\u{25a4}" };
    if p.count == 0 {
        return (if inf { "\u{221e}".into() } else { format!("{in_storage}{stacks}") }, 0xF1EFE8);
    }
    let colour = if p.satisfied {
        0xD7FFA8
    } else if p.promised_satisfied {
        0xFFCD75
    } else {
        0xFFBFA8
    };
    let have = if inf { "\u{221e}".to_owned() } else { format!("{in_storage}{stacks}") };
    let promised = if p.last_promised == 0 { "" } else { "\u{23f6}" };
    (format!("{have}{promised}/{}{stacks}", p.count), colour)
}
