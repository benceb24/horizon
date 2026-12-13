//! Display targets (`DisplayTarget`, `DisplayBoardTarget`, `NixieTubeDisplayTarget`,
//! `SignDisplayTarget`, `LecternDisplayTarget`): what a display link writes to.
//!
//! Line reservations (`DisplayTarget.reserve` / `isReserved`): a link writing several lines from
//! line N claims N, so a second link writing from an earlier line stops before it. Create keeps
//! them in the target's persistent data under `DisplayLink`; the port keeps them in a board's own
//! data, and in memory for vanilla signs and lecterns (their block entities keep no unknown keys).

use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::{Compound, Host, ItemStack, LevelRef, ServerHost, Tag, Text};

use super::board::{self, Screen};
use super::sources::{self, Ctx, Source, Stats};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Target {
    Board,
    Nixie,
    Sign,
    Lectern,
}

impl Target {
    /// The registry id (`TargetType` on clients).
    pub fn id(self) -> &'static str {
        match self {
            Target::Board => "create:display_board",
            Target::Nixie => "create:nixie_tube",
            Target::Sign => "create:sign",
            Target::Lectern => "create:lectern",
        }
    }

    pub fn parse(id: &str) -> Option<Target> {
        [Target::Board, Target::Nixie, Target::Sign, Target::Lectern].into_iter().find(|t| t.id() == id).or(match id {
            "create:display_board_target" => Some(Target::Board),
            "create:nixie_tube_target" => Some(Target::Nixie),
            "create:sign_target" => Some(Target::Sign),
            "create:lectern_target" => Some(Target::Lectern),
            _ => None,
        })
    }

    /// `getLineOptionText(line)`.
    pub fn line_text(self, line: i32) -> Text {
        match self {
            Target::Nixie => Text::translate("create.display_target.single_line", Vec::new()),
            Target::Lectern => Text::translate("create.display_target.page", vec![Text::literal((line + 1).to_string())]),
            _ => Text::translate("create.display_target.line", vec![Text::literal((line + 1).to_string())]),
        }
    }

    /// `requiresComponentSanitization`.
    pub fn sanitizes(self) -> bool {
        matches!(self, Target::Sign | Target::Lectern)
    }
}

/// `DisplayTarget.get(level, pos)`: by the block, then its block entity (any sign).
pub fn by_id(id: &str) -> Option<Target> {
    if id == board::BLOCK {
        return Some(Target::Board);
    }
    if crate::redstone::logic::nixie::colour_of(id).is_some() {
        return Some(Target::Nixie);
    }
    if id == "minecraft:lectern" {
        return Some(Target::Lectern);
    }
    if id.starts_with("minecraft:") && (id.ends_with("_sign") || id.ends_with("_hanging_sign")) {
        return Some(Target::Sign);
    }
    None
}

pub fn at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<Target> {
    by_id(&level.block(host, pos)?.id(host))
}

/// `provideStats`.
pub fn stats(host: &dyn Host, level: LevelRef, target: Target, pos: [i32; 3]) -> Stats {
    match target {
        Target::Board => {
            let screen = board::controller(host, level, pos)
                .and_then(|c| host.block_entity(level, c)?.data(host))
                .map(|d| Screen::read(&d));
            match screen {
                Some(s) => Stats { rows: s.y_size * 2, cols: s.max_chars() },
                None => Stats { rows: 1, cols: 1 },
            }
        }
        Target::Nixie => Stats { rows: 1, cols: 2 * crate::redstone::logic::nixie::row(host, level, pos).len() as i32 },
        Target::Sign => Stats { rows: 4, cols: 15 },
        Target::Lectern => Stats { rows: 50, cols: 256 },
    }
}

// --- Reservations. ---

/// `BlockPos.asLong`.
pub fn pack(p: [i32; 3]) -> i64 {
    ((i64::from(p[0]) & 0x3FF_FFFF) << 38) | ((i64::from(p[2]) & 0x3FF_FFFF) << 12) | (i64::from(p[1]) & 0xFFF)
}

/// `BlockPos.of`.
pub fn unpack(v: i64) -> [i32; 3] {
    [(v >> 38) as i32, ((v << 52) >> 52) as i32, ((v << 26) >> 38) as i32]
}

/// Reservations of vanilla targets: (dimension, target) → line → link.
static VANILLA: Mutex<Option<HashMap<(String, [i32; 3]), HashMap<i32, [i32; 3]>>>> = Mutex::new(None);

fn is_link(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> bool {
    level.block(host, pos).is_some_and(|b| b.id(host) == "create:display_link")
}

fn reserve_vanilla(level: LevelRef, target: [i32; 3], line: i32, link: [i32; 3]) {
    if line == 0 {
        return;
    }
    VANILLA
        .lock()
        .unwrap()
        .get_or_insert_with(HashMap::new)
        .entry((level.dimension_id().to_owned(), target))
        .or_default()
        .insert(line, link);
}

fn reserved_vanilla(host: &dyn ServerHost, level: LevelRef, target: [i32; 3], line: i32, link: [i32; 3]) -> bool {
    let key = (level.dimension_id().to_owned(), target);
    let held = VANILLA.lock().unwrap().as_ref().and_then(|m| m.get(&key)).and_then(|m| m.get(&line).copied());
    let Some(by) = held else { return false };
    if by != link && is_link(host, level, by) {
        return true;
    }
    if let Some(m) = VANILLA.lock().unwrap().as_mut().and_then(|m| m.get_mut(&key)) {
        m.remove(&line);
    }
    false
}

fn reserve_board(nbt: &mut Compound, line: usize, link: [i32; 3]) {
    if line == 0 {
        return;
    }
    let mut c = match nbt.get(&"DisplayLink".into()) {
        Some(Tag::Compound(c)) => c.clone(),
        _ => Compound::new(),
    };
    c.insert(format!("Line{line}").as_str().into(), Tag::Long(pack(link)));
    nbt.insert("DisplayLink".into(), Tag::Compound(c));
}

/// `DisplayBoardTarget.isReserved`: another live link claimed it, or it was written by hand.
fn reserved_board(host: &dyn ServerHost, level: LevelRef, nbt: &mut Compound, screen: &Screen, line: usize, link: [i32; 3]) -> bool {
    let key = format!("Line{line}");
    let mut c = match nbt.get(&"DisplayLink".into()) {
        Some(Tag::Compound(c)) => c.clone(),
        _ => Compound::new(),
    };
    if let Some(Tag::Long(v)) = c.get(&key.as_str().into()).cloned() {
        let by = unpack(v);
        if by != link && is_link(host, level, by) {
            return true;
        }
        c.remove(&key.as_str().into());
        if c.is_empty() {
            nbt.remove(&"DisplayLink".into());
        } else {
            nbt.insert("DisplayLink".into(), Tag::Compound(c));
        }
    }
    screen.manual.get(line).copied().unwrap_or(false)
}

// --- Writing. ---

/// `DisplayBoardTarget.acceptFlapText`.
pub fn accept_flap(host: &mut dyn ServerHost, src: Source, ctx: &Ctx<'_>, line: usize, text: &[Vec<Text>]) {
    let level = ctx.level;
    let Some(controller) = board::controller(&*host, level, ctx.target_pos) else { return };
    let tags: Vec<Vec<Option<Tag>>> = text.iter().map(|l| l.iter().map(|t| host.text_to_nbt(t).ok()).collect()).collect();
    let link = ctx.link;
    board::with_controller(host, level, controller, |host, nbt| {
        if !board::running(nbt) {
            return;
        }
        let mut screen = Screen::read(nbt);
        let mut i = 0;
        while i + line < screen.lines.len() {
            if i == 0 {
                reserve_board(nbt, i + line, link);
            }
            if i > 0 && reserved_board(&*host, level, nbt, &screen, i + line, link) {
                break;
            }
            if i >= tags.len() {
                if src.single_line() {
                    break;
                }
                board::apply_text_manually(&*host, &mut screen, i + line, None);
            } else {
                let x_size = screen.x_size;
                let layout = &mut screen.lines[i + line];
                sources::load_layout(src, ctx, x_size, layout, i);
                for (si, section) in layout.sections.iter_mut().enumerate() {
                    let Some(t) = tags[i].get(si) else { break };
                    section.text = t.clone();
                }
            }
            i += 1;
        }
        screen.write(nbt);
    });
}

/// `acceptText` of the targets but the board (which takes [`accept_flap`]).
pub fn accept(host: &mut dyn ServerHost, ctx: &Ctx<'_>, line: i32, text: &[Text]) {
    let level = ctx.level;
    let pos = ctx.target_pos;
    match ctx.target {
        Some(Target::Nixie) => {
            if let Some(t) = text.first() {
                crate::redstone::logic::nixie::set_row_text(host, level, pos, t);
            }
        }
        Some(Target::Sign) => accept_sign(host, ctx, line, text),
        Some(Target::Lectern) => accept_lectern(host, ctx, line, text),
        _ => {}
    }
}

/// The messages of a sign side, as tags (four).
fn messages(side: Option<&Tag>) -> Vec<Tag> {
    let mut out = match side {
        Some(Tag::Compound(c)) => match c.get(&"messages".into()) {
            Some(Tag::List(l)) => l.clone(),
            _ => Vec::new(),
        },
        _ => Vec::new(),
    };
    out.resize(4, Tag::String("".into()));
    out
}

/// `SignDisplayTarget.acceptText`: both sides' lines from `line`, each as the text's characters
/// (`getString(maxTextLineWidth)`).
fn accept_sign(host: &mut dyn ServerHost, ctx: &Ctx<'_>, line: i32, text: &[Text]) {
    let level = ctx.level;
    let pos = ctx.target_pos;
    let Some(entity) = host.block_entity(level, pos) else { return };
    let data = entity.data(&*host).unwrap_or_default();
    let mut front = messages(data.get(&"front_text".into()));
    let mut back = messages(data.get(&"back_text".into()));
    let mut changed = false;
    let mut i = 0;
    while (i as usize) < text.len() && i + line < 4 {
        if i == 0 {
            reserve_vanilla(level, pos, i + line, ctx.link);
        }
        if i > 0 && reserved_vanilla(&*host, level, pos, i + line, ctx.link) {
            break;
        }
        let content: String = text[i as usize].render(host).chars().take(90).collect();
        let Ok(tag) = host.text_to_nbt(&Text::literal(content)) else { break };
        front[(i + line) as usize] = tag.clone();
        back[(i + line) as usize] = tag;
        changed = true;
        i += 1;
    }
    if !changed {
        return;
    }
    let side = |old: Option<&Tag>, msgs: Vec<Tag>| {
        let mut c = match old {
            Some(Tag::Compound(c)) => c.clone(),
            _ => Compound::new(),
        };
        c.insert("messages".into(), Tag::List(msgs));
        Tag::Compound(c)
    };
    let mut merge = Compound::new();
    merge.insert("front_text".into(), side(data.get(&"front_text".into()), front));
    merge.insert("back_text".into(), side(data.get(&"back_text".into()), back));
    let _ = entity.merge_data(host, merge);
}

/// A page tag as the text it holds (`Filterable`: the component itself or `{raw: ...}`).
fn page_text(host: &dyn ServerHost, page: &Tag) -> Option<Text> {
    let t = match page {
        Tag::Compound(c) if c.get(&"raw".into()).is_some() => c.get(&"raw".into())?,
        t => t,
    };
    match t {
        Tag::String(s) => {
            let s = s.to_string_lossy();
            host.text_from_json(&s).ok().flatten().or_else(|| Some(Text::literal(s)))
        }
        t => host.text_from_nbt(t).ok().flatten(),
    }
}

/// `LecternDisplayTarget.acceptText`: a writable book is signed first ("Printed Book" by "Data
/// Gatherer"), then its pages from `line` are the lines, 50 pages at most.
fn accept_lectern(host: &mut dyn ServerHost, ctx: &Ctx<'_>, line: i32, text: &[Text]) {
    let level = ctx.level;
    let pos = ctx.target_pos;
    let Some(entity) = host.block_entity(level, pos) else { return };
    let data = entity.data(&*host).unwrap_or_default();
    let Some(Tag::Compound(book)) = data.get(&"Book".into()).cloned() else { return };
    let mut book = book;
    let id = match book.get(&"id".into()) {
        Some(Tag::String(s)) => s.to_string_lossy(),
        _ => return,
    };
    let mut comps = match book.get(&"components".into()) {
        Some(Tag::Compound(c)) => c.clone(),
        _ => Compound::new(),
    };
    let mut pages: Vec<Tag> = Vec::new();
    if id == "minecraft:writable_book" {
        // `signBook`: the written pages become literal components.
        if let Some(Tag::Compound(w)) = comps.get(&"minecraft:writable_book_content".into())
            && let Some(Tag::List(l)) = w.get(&"pages".into())
        {
            for p in l {
                let s = match p {
                    Tag::String(s) => s.to_string_lossy(),
                    Tag::Compound(c) => match c.get(&"raw".into()) {
                        Some(Tag::String(s)) => s.to_string_lossy(),
                        _ => String::new(),
                    },
                    _ => String::new(),
                };
                if let Ok(t) = host.text_to_nbt(&Text::literal(s)) {
                    pages.push(Tag::compound([("raw", t)]));
                }
            }
        }
        comps.remove(&"minecraft:writable_book_content".into());
        book.insert("id".into(), Tag::String("minecraft:written_book".into()));
    } else if id == "minecraft:written_book" {
        if let Some(Tag::Compound(w)) = comps.get(&"minecraft:written_book_content".into())
            && let Some(Tag::List(l)) = w.get(&"pages".into())
        {
            pages = l.clone();
        }
    } else {
        return;
    }
    let mut changed = false;
    let mut i: i32 = 0;
    while i - line < text.len() as i32 && i < 50 {
        let page = |t: &Text| host.text_to_nbt(t).ok().map(|t| Tag::compound([("raw", t)]));
        if pages.len() as i32 <= i {
            let t = if i < line { Text::literal("") } else { text[(i - line) as usize].clone() };
            match page(&t) {
                Some(p) => pages.push(p),
                None => break,
            }
        } else if i >= line {
            if i - line == 0 {
                reserve_vanilla(level, pos, i, ctx.link);
            }
            if i - line > 0 && reserved_vanilla(&*host, level, pos, i - line, ctx.link) {
                break;
            }
            if let Some(p) = page(&text[(i - line) as usize]) {
                pages[i as usize] = p;
            }
        }
        changed = true;
        i += 1;
    }
    let mut written = match comps.get(&"minecraft:written_book_content".into()) {
        Some(Tag::Compound(c)) => c.clone(),
        _ => {
            let mut c = Compound::new();
            c.insert("title".into(), Tag::compound([("raw", Tag::String("Printed Book".into()))]));
            c.insert("author".into(), Tag::String("Data Gatherer".into()));
            c.insert("generation".into(), Tag::Int(0));
            c.insert("resolved".into(), Tag::Byte(1));
            c
        }
    };
    written.insert("pages".into(), Tag::List(pages));
    comps.insert("minecraft:written_book_content".into(), Tag::Compound(written));
    book.insert("components".into(), Tag::Compound(comps));
    if ItemStack::from_nbt(&*host, &book).is_none() {
        return;
    }
    if changed || id == "minecraft:writable_book" {
        let mut merge = Compound::new();
        merge.insert("Book".into(), Tag::Compound(book));
        let _ = entity.merge_data(host, merge);
    }
}

/// The text a lectern's page shows (for checks).
pub fn lectern_page(host: &dyn ServerHost, data: &Compound, page: usize) -> Option<Text> {
    let Some(Tag::Compound(book)) = data.get(&"Book".into()) else { return None };
    let Some(Tag::Compound(c)) = book.get(&"components".into()) else { return None };
    let Some(Tag::Compound(w)) = c.get(&"minecraft:written_book_content".into()) else { return None };
    let Some(Tag::List(l)) = w.get(&"pages".into()) else { return None };
    page_text(host, l.get(page)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `BlockPos.asLong` and `BlockPos.of` round-trip, negatives too.
    #[test]
    fn packing() {
        for p in [[0, 0, 0], [1, 2, 3], [-1, -64, -1], [30_000_000, 319, -30_000_000], [-5, 70, 12]] {
            assert_eq!(unpack(pack(p)), p);
        }
        assert_eq!(pack([0, 1, 0]), 1);
        assert_eq!(pack([0, 0, 1]), 1 << 12);
    }

    #[test]
    fn targets_by_block() {
        assert_eq!(by_id("create:display_board"), Some(Target::Board));
        assert_eq!(by_id("create:red_nixie_tube"), Some(Target::Nixie));
        assert_eq!(by_id("minecraft:oak_sign"), Some(Target::Sign));
        assert_eq!(by_id("minecraft:spruce_wall_hanging_sign"), Some(Target::Sign));
        assert_eq!(by_id("minecraft:lectern"), Some(Target::Lectern));
        assert_eq!(by_id("minecraft:stone"), None);
    }
}
