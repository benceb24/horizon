//! `PonderTagScreen`: a category's title, description and its items; an item with scenes
//! opens them. `PonderTagIndexScreen`: every indexed category.

use mod_api::{ClientHost, DrawContext, Text};

use super::registry;
use super::tags::{self, PonderTag};
use super::ui::{BACKGROUND_FLAT, BACKGROUND_TRANSPARENT, COLOR_HOVER, COLOR_IDLE, COLOR_TEXT, COLOR_TEXT_DARKER, box_element, lang, ponder_lang, wrap};

pub enum Target {
    Tag(&'static PonderTag),
    Index,
}

pub struct TagScreen {
    pub target: Target,
}

pub enum Click {
    Item(String),
    Tag(&'static str),
    Back,
}

const CELL: f32 = 28.0;
const PER_ROW: usize = 8;

impl TagScreen {
    fn entries(&self) -> Vec<(String, Option<&'static str>)> {
        match &self.target {
            Target::Tag(t) => t.items.iter().map(|i| (i.to_string(), None)).collect(),
            Target::Index => tags::TAGS.iter().filter(|t| t.in_index).map(|t| (t.icon.to_string(), Some(t.id))).collect(),
        }
    }

    fn grid_origin(&self, size: [f32; 2], n: usize) -> [f32; 2] {
        let cols = n.clamp(1, PER_ROW) as f32;
        [((size[0] - cols * CELL) / 2.0).floor(), (size[1] * 0.45).floor()]
    }

    fn cell(&self, size: [f32; 2], n: usize, i: usize) -> [f32; 4] {
        let o = self.grid_origin(size, n);
        [o[0] + (i % PER_ROW) as f32 * CELL + 4.0, o[1] + (i / PER_ROW) as f32 * CELL + 4.0, 20.0, 20.0]
    }

    fn back_rect(size: [f32; 2]) -> [f32; 4] {
        [((size[0] - 20.0) / 2.0).floor(), size[1] - 51.0, 20.0, 20.0]
    }

    pub fn render(&self, host: &dyn ClientHost, draw: &mut dyn DrawContext, m: [f32; 2]) {
        let size = draw.size();
        draw.fill_gradient([0.0, 0.0, size[0], size[1]], 0xC0101010, 0xD0101010);
        let (title, description, icon) = match &self.target {
            Target::Tag(t) => (
                lang(host, &format!("create.ponder.tag.{}", t.id), t.title),
                lang(host, &format!("create.ponder.tag.{}.description", t.id), t.description),
                Some(t.icon),
            ),
            Target::Index => (
                ponder_lang(host, "ui.index_title", "Ponder Index"),
                ponder_lang(host, "ui.index_description", "Click one of the icons below to learn about its associated Items and Blocks"),
                None,
            ),
        };
        // The title box with the category's icon.
        let tw = draw.text_width(&title);
        let bx = ((size[0] - tw - 30.0) / 2.0).floor();
        box_element(draw, bx, 25.0, tw + 30.0, 20.0, BACKGROUND_TRANSPARENT, COLOR_IDLE, 1.0);
        if let Some(icon) = icon.and_then(|i| crate::processing::items::stack_of(host, i, 1)) {
            draw.item_stack(&icon, [bx + 2.0, 27.0], 16.0);
        }
        draw.text(&title, [bx + 24.0, 31.0], COLOR_TEXT, false);
        // The description.
        let lines = wrap(draw, &description, 260.0);
        let w = lines.iter().map(|l| draw.text_width(l)).fold(0.0f32, f32::max);
        let dy = (size[1] * 0.45 - 30.0 - lines.len() as f32 * 9.0).floor();
        let dx = ((size[0] - w) / 2.0).floor();
        box_element(draw, dx, dy, w, lines.len() as f32 * 9.0 - 1.0, BACKGROUND_FLAT, COLOR_IDLE, 1.0);
        for (i, l) in lines.iter().enumerate() {
            draw.text(l, [dx, dy + 9.0 * i as f32], COLOR_TEXT_DARKER, false);
        }
        // The items.
        let entries = self.entries();
        let reg = registry::get();
        let mut hovered = None;
        for (i, (item, tag)) in entries.iter().enumerate() {
            let r = self.cell(size, entries.len(), i);
            let over = crate::ui::inside(m, [r[0] - 2.0, r[1] - 2.0, r[2] + 4.0, r[3] + 4.0]);
            let live = tag.is_some() || reg.has(item);
            let border = if over && live { COLOR_HOVER } else { COLOR_IDLE };
            box_element(draw, r[0], r[1], r[2], r[3], BACKGROUND_TRANSPARENT, border, if live { 1.0 } else { 0.4 });
            if let Some(stack) = crate::processing::items::stack_of(host, item, 1) {
                draw.item_stack(&stack, [r[0] + 2.0, r[1] + 2.0], 16.0);
            }
            if over {
                hovered = Some((item.clone(), *tag));
            }
        }
        let back = Self::back_rect(size);
        let over_back = crate::ui::inside(m, back);
        box_element(draw, back[0], back[1], 20.0, 20.0, BACKGROUND_TRANSPARENT, if over_back { COLOR_HOVER } else { COLOR_IDLE }, 1.0);
        crate::ui::icons::I_MTD_CLOSE.draw(draw, [back[0] + 2.0, back[1] + 2.0]);
        if let Some((item, tag)) = hovered {
            let line = match tag.and_then(tags::get) {
                Some(t) => Text::literal(lang(host, &format!("create.ponder.tag.{}", t.id), t.title)),
                None => {
                    let (ns, path) = item.split_once(':').unwrap_or(("minecraft", &item));
                    let block = format!("block.{ns}.{path}");
                    Text::literal(host.translate(&block).or_else(|| host.translate(&format!("item.{ns}.{path}"))).unwrap_or(item.clone()))
                }
            };
            crate::ui::tooltip(draw, &[line], m);
        }
    }

    pub fn click(&self, size: [f32; 2], m: [f32; 2]) -> Option<Click> {
        if crate::ui::inside(m, Self::back_rect(size)) {
            return Some(Click::Back);
        }
        let entries = self.entries();
        for (i, (item, tag)) in entries.iter().enumerate() {
            let r = self.cell(size, entries.len(), i);
            if crate::ui::inside(m, [r[0] - 2.0, r[1] - 2.0, r[2] + 4.0, r[3] + 4.0]) {
                return match tag {
                    Some(t) => Some(Click::Tag(t)),
                    None if registry::get().has(item) => Some(Click::Item(item.clone())),
                    None => None,
                };
            }
        }
        None
    }
}
