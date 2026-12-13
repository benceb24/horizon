//! `PonderTooltipHandler`: "Hold [W] to Ponder" under the name of an item with scenes; held,
//! a bar of `|` fills, and when full the item's scenes open.

use std::cell::RefCell;

use mod_api::{ClientHost, ItemStack, Text};

use super::registry;

/// GUI pixels a character takes in the default font (`Font.width`), near enough for a bar as
/// wide as the line above it.
fn char_width(c: char) -> f32 {
    match c {
        'i' | '!' | '|' | '.' | ',' | ':' | ';' | '\'' => 2.0,
        'l' | '`' => 3.0,
        ' ' | 'I' | '[' | ']' | 't' | '(' | ')' => 4.0,
        'k' | 'f' | '<' | '>' | '*' | '"' => 5.0,
        '@' | '~' => 7.0,
        _ => 6.0,
    }
}

pub fn text_width(s: &str) -> f32 {
    s.chars().map(char_width).sum()
}

#[derive(Default)]
pub struct Hold {
    /// The item hovered and the frame it was last seen.
    pub hovered: Option<(String, ItemStack)>,
    pub seen_tick: u64,
    pub tick: u64,
    pub progress: f32,
    pub prev_progress: f32,
    /// Set when the bar filled: the item to open.
    pub open: Option<(String, ItemStack)>,
}

thread_local! {
    pub static HOLD: RefCell<Hold> = RefCell::new(Hold::default());
}

const DARK_GRAY: u32 = 0x555555;
const GRAY: u32 = 0xAAAAAA;

/// `tick`: the bar fills while W is held over the same item, and empties otherwise.
pub fn client_tick(host: &dyn ClientHost) {
    HOLD.with(|h| {
        let mut h = h.borrow_mut();
        h.tick += 1;
        h.prev_progress = h.progress;
        let hovering = h.hovered.is_some() && h.tick <= h.seen_tick + 2;
        if !hovering {
            h.hovered = None;
        }
        if hovering && host.current_screen().is_some() && host.is_key_down("key.keyboard.w") {
            let v = h.progress;
            h.progress = (v + v.max(0.25) * 0.25).min(1.0);
            if h.progress >= 1.0 {
                h.open = h.hovered.clone();
                h.progress = 0.0;
                h.prev_progress = 0.0;
            }
        } else {
            h.progress = (h.progress - 0.05).max(0.0);
        }
    });
}

/// `addToTooltip`: the line under the item's name.
pub fn item_tooltip(host: &dyn ClientHost, stack: &ItemStack, lines: &mut Vec<(Text, u32)>) {
    let id = crate::processing::items::item_id(host, stack);
    if !registry::get().has(&id) {
        return;
    }
    if super::open_subject().as_deref() == Some(id.as_str()) {
        let t = super::ui::ponder_lang(host, "ui.subject", "Subject of this scene");
        let line = crate::ui::colored(Text::literal(t), 0x55FF55, false);
        lines.insert(1.min(lines.len()), (line, u32::MAX));
        return;
    }
    let progress = HOLD.with(|h| {
        let mut h = h.borrow_mut();
        let same = h.hovered.as_ref().is_some_and(|(i, _)| *i == id);
        if !same {
            h.progress = 0.0;
            h.prev_progress = 0.0;
        }
        h.hovered = Some((id.clone(), stack.clone()));
        h.seen_tick = h.tick;
        h.progress
    });
    let hold = super::ui::ponder_lang(host, "ui.hold_to_ponder", "Hold [%1$s] to Ponder");
    let line = if progress > 0.0 {
        let full = hold.replace("%1$s", "W");
        let total = (text_width(&full) / text_width("|")).floor() as usize;
        let current = ((progress * total as f32) as usize).min(total);
        crate::ui::colored(Text::literal("|".repeat(current)), GRAY, false)
            .append(crate::ui::colored(Text::literal("|".repeat(total - current)), DARK_GRAY, false))
    } else {
        let (before, after) = hold.split_once("%1$s").unwrap_or((hold.as_str(), ""));
        crate::ui::colored(Text::literal(before), DARK_GRAY, false)
            .append(crate::ui::colored(Text::literal("W"), GRAY, false))
            .append(crate::ui::colored(Text::literal(after), DARK_GRAY, false))
    };
    lines.insert(1.min(lines.len()), (line, u32::MAX));
}
