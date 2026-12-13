//! Nixie tubes (`NixieTubeBlock`, `NixieTubeBlockEntity`, `NixieTubeRenderer`,
//! `DoubleFaceAttachedBlock`). Package R2 of the Create-95 plan owns this file.
//!
//! A tube shows two characters. With no text of its own it shows the strongest redstone signal
//! around it as two digits ("07", "15"). A name tag with a name, or a clipboard (its first
//! entry), clicked on a tube writes its text across the whole row of equal tubes, two characters
//! a tube (`walkNixies`); a dye recolours the row; an empty hand clears a tube's text so it
//! shows its signal again. Sixteen colours: orange is `nixie_tube`, the rest `<colour>_nixie_tube`.
//!
//! Block entity data (Create's keys): `RedstoneStrength`, or `CustomText` + `RawCustomText`
//! (the text component) and `CustomTextIndex` (the tube's place in its row). Create 6 for 1.21.1
//! writes the component as a JSON string; the port writes it as the component's tag (26.3's own
//! form) and reads both.
//!
//! For package R3 (display links): [`set_text`] puts a text on one tube at a row place,
//! [`set_row_text`] writes a text across the row starting at a tube, [`row`] lists a row, and
//! [`full_text`] reads what a tube shows (`getFullText`). Each takes the server host.
//!
//! Not ported: the train signal faces a tube shows beside a signal (`renderAsSignal`, T6's
//! signals) and ComputerCraft control.

use std::sync::Mutex;

use mod_api::{
    BlockEntityPart, BlockEntitySubmitEvent, BlockEntityUpdateTagEvent, BlockKey, BlockPart, BlockState, ClientHost,
    Compound, Flow, Host, HostSide, InteractionResult, ItemStack, LevelHost, LevelRef, Registrar, RegistrationContext,
    ServerHost, Tag, Text, UsePhase,
};

use super::observer::{api, clockwise, offset};
use crate::kinetics::geometry::{Axis, Dir};
use crate::kinetics::world as kw;
use crate::redstone::link::slots;
use crate::redstone::state;

pub const REDSTONE_STRENGTH: &str = "RedstoneStrength";
pub const CUSTOM_TEXT: &str = "CustomText";
pub const RAW_CUSTOM_TEXT: &str = "RawCustomText";
pub const CUSTOM_TEXT_INDEX: &str = "CustomTextIndex";

/// The sixteen colours in `DyeColor` order, with `DyeHelper`'s bright and dark colours.
pub const COLOURS: [(&str, u32, u32); 16] = [
    ("white", 15592165, 12302000),
    ("orange", 15635014, 14240039),
    ("magenta", 15753904, 12600456),
    ("light_blue", 6934226, 5278373),
    ("yellow", 15128406, 15313961),
    ("lime", 10739541, 5222767),
    ("pink", 14002379, 12086165),
    ("gray", 6121071, 3224888),
    ("light_gray", 9803419, 7368816),
    ("cyan", 4107188, 3962994),
    ("purple", 10441902, 6501996),
    ("blue", 5476833, 5262224),
    ("brown", 11306332, 6837054),
    ("green", 2132550, 1925189),
    ("red", 11614519, 6498103),
    ("black", 4538427, 2170911),
];

/// The block path of a colour's tube.
pub fn path_of(colour: &str) -> String {
    if colour == "orange" { "nixie_tube".into() } else { format!("{colour}_nixie_tube") }
}

/// The colour of a tube block (`colorOf`), None for another block.
pub fn colour_of(id: &str) -> Option<&'static str> {
    let path = id.strip_prefix("create:")?;
    if path == "nixie_tube" {
        return Some("orange");
    }
    let c = path.strip_suffix("_nixie_tube")?;
    COLOURS.iter().map(|e| e.0).find(|&n| n == c && n != "orange")
}

fn is_nixie(id: &str) -> bool {
    colour_of(id).is_some()
}

/// (dimension, position): tubes whose signal must be read again (`neighborChanged` → tick).
static UPDATE: Mutex<Vec<(String, [i32; 3])>> = Mutex::new(Vec::new());

// --- The row. ---

/// `getLeftNixieDirection`: behind the facing on the floor and ceiling, up on a wall, down on a
/// reversed wall.
fn left_of(face: &str, facing: Dir) -> Dir {
    match face {
        "wall" => Dir::Up,
        "wall_reversed" => Dir::Down,
        _ => facing.opposite(),
    }
}

/// The parts of a tube's state that must match for two tubes to share a row
/// (`areNixieBlocksEqual`: the same state but for the colour).
fn row_key(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<(String, String, String)> {
    let block = level.block(host, pos)?;
    if !is_nixie(&block.id(host)) {
        return None;
    }
    let p = |k: &str| level.block_property(host, pos, k).unwrap_or_default();
    Some((p("facing"), p("double_face"), p("waterlogged")))
}

/// `walkNixies`: the row through `start`, from its left end, with each tube's place.
pub fn row(host: &dyn Host, level: LevelRef, start: [i32; 3]) -> Vec<[i32; 3]> {
    let Some(key) = row_key(host, level, start) else {
        return Vec::new();
    };
    let facing = Dir::parse(&key.0).unwrap_or(Dir::North);
    let left = left_of(&key.1, facing);
    let mut at = start;
    // Bounded: a row longer than 256 is cut (a whole-row walk runs inside one hook).
    for _ in 0..256 {
        let next = offset(at, left);
        if row_key(host, level, next).as_ref() != Some(&key) {
            break;
        }
        at = next;
    }
    let mut out = vec![at];
    for _ in 0..256 {
        let next = offset(at, left.opposite());
        if row_key(host, level, next).as_ref() != Some(&key) {
            break;
        }
        at = next;
        out.push(at);
    }
    out
}

// --- What a tube holds. ---

/// The custom text of a tube's data, as a component (either form Create writes).
fn custom_text(host: &dyn Host, nbt: &Compound) -> Option<Text> {
    match nbt.get(&CUSTOM_TEXT.into())? {
        Tag::String(s) => {
            let s = s.to_string_lossy();
            host.text_from_json(&s).ok().flatten().or_else(|| Some(Text::literal(s)))
        }
        t => host.text_from_nbt(t).ok().flatten(),
    }
}

/// `getFullText`: the custom text, or the signal strength as a number.
pub fn full_text(host: &dyn Host, nbt: &Compound) -> Text {
    custom_text(host, nbt).unwrap_or_else(|| Text::literal(kw::get_i32(nbt, REDSTONE_STRENGTH).to_string()))
}

/// `charOrEmpty`.
fn char_or_empty(s: &[char], i: usize) -> String {
    s.get(i).map_or_else(|| " ".to_owned(), |c| c.to_string())
}

/// `updateDisplayedStrings`: the two characters a tube shows, from its data (on the client).
pub fn displayed(host: &dyn ClientHost, nbt: &Compound) -> (String, String) {
    match custom_text(host, nbt) {
        Some(t) => {
            let s: Vec<char> = host.text_string(&t).unwrap_or_else(|_| t.plain()).chars().collect();
            let i = kw::get_i32(nbt, CUSTOM_TEXT_INDEX).max(0) as usize;
            (char_or_empty(&s, i * 2), char_or_empty(&s, i * 2 + 1))
        }
        None => {
            let r = kw::get_i32(nbt, REDSTONE_STRENGTH);
            ((if r < 10 { "0" } else { "1" }).to_owned(), (r.rem_euclid(10)).to_string())
        }
    }
}

/// `displayCustomText(text, index)`: the tube at `pos` shows `text` at row place `index`
/// (for R3's display links too). Unchanged text is left alone.
pub fn set_text(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], text: &Text, index: i32) {
    let Some(entity) = host.block_entity(level, pos) else {
        return;
    };
    let Ok(tag) = host.text_to_nbt(text) else {
        return;
    };
    let mut data = entity.data(&*host).unwrap_or_default();
    if data.get(&RAW_CUSTOM_TEXT.into()) == Some(&tag) && kw::get_i32(&data, CUSTOM_TEXT_INDEX) == index {
        return;
    }
    data.remove(&REDSTONE_STRENGTH.into());
    data.insert(CUSTOM_TEXT.into(), tag.clone());
    data.insert(RAW_CUSTOM_TEXT.into(), tag);
    data.insert(CUSTOM_TEXT_INDEX.into(), Tag::Int(index));
    let _ = entity.replace_data(host, data);
    crate::features::shared().kinetics.sync(level.dimension_id(), pos);
}

/// `text` across the row through `start` (`walkNixies` with `displayCustomText`).
pub fn set_row_text(host: &mut dyn ServerHost, level: LevelRef, start: [i32; 3], text: &Text) {
    for (i, pos) in row(&*host, level, start).into_iter().enumerate() {
        set_text(host, level, pos, text, i as i32);
    }
}

/// `clearCustomText` then `updateRedstoneStrength(power)`: the tube shows its signal.
fn set_strength(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], power: i32) {
    let Some(entity) = host.block_entity(level, pos) else {
        return;
    };
    let mut data = entity.data(&*host).unwrap_or_default();
    let had_text = data.get(&CUSTOM_TEXT.into()).is_some();
    if !had_text && data.get(&REDSTONE_STRENGTH.into()) == Some(&Tag::Int(power)) {
        return;
    }
    for k in [CUSTOM_TEXT, RAW_CUSTOM_TEXT, CUSTOM_TEXT_INDEX] {
        data.remove(&k.into());
    }
    data.insert(REDSTONE_STRENGTH.into(), Tag::Int(power));
    let _ = entity.replace_data(host, data);
    crate::features::shared().kinetics.sync(level.dimension_id(), pos);
}

/// `getPower`: the strongest signal from each side, and each side but behind the facing read
/// as from above.
fn power(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> i32 {
    let facing = level.block_property(host, pos, "facing").and_then(|f| Dir::parse(&f)).unwrap_or(Dir::North);
    let mut p = 0;
    for d in Dir::ALL {
        p = p.max(level.signal(host, offset(pos, d), api(d)).unwrap_or(0));
    }
    for d in Dir::ALL {
        if facing.opposite() != d {
            p = p.max(level.signal(host, offset(pos, d), api(Dir::Up)).unwrap_or(0));
        }
    }
    p
}

/// `updateDisplayedRedstoneValue(state, level, pos)`: a tube without its own text shows its signal.
fn update_value(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], force: bool) {
    let reacts = host
        .block_entity(level, pos)
        .and_then(|e| e.data(&*host))
        .is_none_or(|d| d.get(&CUSTOM_TEXT.into()).is_none());
    if reacts || force {
        let p = power(&*host, level, pos);
        set_strength(host, level, pos, p);
    }
}

// --- The block. ---

struct NixiePart {
    key: BlockKey,
}

/// The player's look vector from yaw and pitch (`getLookAngle`).
fn look(yaw: f32, pitch: f32) -> [f32; 3] {
    let (y, p) = (yaw.to_radians(), pitch.to_radians());
    [-y.sin() * p.cos(), -p.sin(), y.cos() * p.cos()]
}

#[mod_api::horizon_part]
impl BlockPart for NixiePart {
    /// `DoubleFaceAttachedBlock.getStateForPlacement`, then `NixieTubeBlock`'s: on the floor or
    /// ceiling the facing turns clockwise; waterlogged in water.
    fn state_for_placement(&self, level: &dyn LevelHost, event: &mut mod_api::StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        let ctx = event.context;
        let d = super::observer::nearest_looking(ctx)[0];
        let horizontal = crate::placement::horizontal_looking(ctx.yaw);
        let (face, facing) = if d.axis() == Axis::Y {
            (if d == Dir::Up { "ceiling" } else { "floor" }, clockwise(horizontal))
        } else {
            let n = clockwise(d).normal();
            let l = look(ctx.yaw, ctx.pitch);
            let dot = l[0] * n[0] as f32 + l[1] * n[1] as f32 + l[2] * n[2] as f32;
            (if dot < 0.0 { "wall_reversed" } else { "wall" }, d.opposite())
        };
        let mut s = level.state_with_property(event.state, "double_face", face)?;
        s = level.state_with_property(s, "facing", facing.name())?;
        let water = level
            .block_state_id("minecraft:water")
            .and_then(|w| level.state_fluid_state(w))
            .is_some_and(|w| event.fluid.fluid == w.fluid && event.fluid.source);
        s = level.state_with_property(s, "waterlogged", if water { "true" } else { "false" })?;
        Some(Some(s))
    }

    /// `neighborChanged`: read the signal next tick.
    fn neighbor_changed(&self, level: &mut dyn mod_api::LevelTicksHost, event: &mut mod_api::NeighborChangedEvent) {
        let _ = (level, self.key);
        UPDATE.lock().unwrap().push((event.dimension.key().id().to_owned(), [event.pos.x, event.pos.y, event.pos.z]));
    }

    /// `canConnectRedstone`: every side.
    fn should_redstone_wire_connect_to(&self, _level: &dyn LevelHost, event: &mut mod_api::ShouldRedstoneWireConnectToEvent) {
        event.connected = event.direction.is_some();
    }

    /// `onPlace` of a new tube: show the signal.
    fn on_block_state_change(&self, level: mod_api::LevelSide, event: &mut mod_api::OnBlockStateChangeEvent) {
        let mod_api::LevelSide::Server(level) = level else {
            return;
        };
        let old = level.state_block(event.old).unwrap_or("");
        if event.predicted || is_nixie(old) {
            return;
        }
        UPDATE.lock().unwrap().push((event.dimension.key().id().to_owned(), [event.pos.x, event.pos.y, event.pos.z]));
    }

    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut mod_api::UseItemOnEvent<'_>) -> Option<InteractionResult> {
        use_on(host, event.click)
    }

    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut mod_api::UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        use_on(host, event.click)
    }
}

/// What a held stack does to a tube: a text (a named name tag, a clipboard's first entry), a dye.
enum Held {
    Empty,
    Text(Option<Text>, Option<&'static str>),
    Other,
}

fn held(host: &dyn Host, stack: Option<&ItemStack>) -> Held {
    let Some(s) = stack.filter(|s| s.count() > 0) else {
        return Held::Empty;
    };
    let id = s.item().id(host);
    let nbt = s.to_nbt(host).unwrap_or_default();
    let comps = match nbt.get(&"components".into()) {
        Some(Tag::Compound(c)) => c.clone(),
        _ => Compound::new(),
    };
    let name = comps.get(&"minecraft:custom_name".into());
    let mut text = None;
    let mut display = false;
    if id == "minecraft:name_tag" && let Some(n) = name {
        display = true;
        text = host.text_from_nbt(n).ok().flatten();
    }
    if id == "create:clipboard" {
        display = true;
        let (content, _) = crate::equipment::storage::clipboard::Content::of_stack(host, s);
        let page = content.previously_opened_page.max(0) as usize;
        let first = content.pages.get(page).and_then(|p| p.first()).or_else(|| content.pages.first().and_then(|p| p.first()));
        text = Some(match first {
            Some(e) => match &e.raw {
                Some(raw) => host.text_from_nbt(raw).ok().flatten().unwrap_or_else(|| Text::literal(e.text.clone())),
                None => Text::literal(e.text.clone()),
            },
            None => name.and_then(|n| host.text_from_nbt(n).ok().flatten()).unwrap_or_else(|| Text::literal("")),
        });
    }
    let dye = id.strip_prefix("minecraft:").and_then(|p| p.strip_suffix("_dye")).and_then(|c| COLOURS.iter().map(|e| e.0).find(|&n| n == c));
    if !display && dye.is_none() {
        return Held::Other;
    }
    Held::Text(if display { Some(text.unwrap_or_else(|| Text::literal(""))) } else { None }, dye)
}

/// `NixieTubeBlock.useItemOn`.
fn use_on(host: &mut dyn ServerHost, click: &mod_api::BlockClick<'_>) -> Option<InteractionResult> {
    if crate::wrench::sneaking(&*host, click.player_entity_id) {
        return None;
    }
    let level = host.level(click.dimension.key().id())?;
    let pos = click.pos;
    let data = host.block_entity(level, pos)?.data(&*host).unwrap_or_default();
    match held(&*host, click.stack) {
        Held::Other => None,
        Held::Empty => {
            if data.get(&CUSTOM_TEXT.into()).is_none() {
                return None;
            }
            update_value(host, level, pos, true);
            Some(InteractionResult::Success)
        }
        Held::Text(text, dye) => {
            let tubes = row(&*host, level, pos);
            for (i, at) in tubes.into_iter().enumerate() {
                if let Some(t) = &text {
                    set_text(host, level, at, t, i as i32);
                }
                if let Some(c) = dye {
                    recolour(host, level, at, c);
                }
            }
            Some(InteractionResult::Success)
        }
    }
}

/// `withColor`: the tube at `pos` in colour `c`, its facing, face and water kept, its data kept.
fn recolour(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], c: &str) {
    let p = |k: &str| level.block_property(&*host, pos, k).unwrap_or_default();
    let (facing, face, water) = (p("facing"), p("double_face"), p("waterlogged"));
    if level.block(&*host, pos).map(|b| b.id(&*host)).and_then(|id| colour_of(&id)) == Some(c) {
        return;
    }
    let Some(s) = host.block_state_id(&format!("create:{}[double_face={face},facing={facing},waterlogged={water}]", path_of(c))) else {
        return;
    };
    let data = host.block_entity(level, pos).and_then(|e| e.data(&*host));
    let _ = level.set_block(host, pos, s, mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS);
    if let Some(d) = data
        && let Some(e) = host.block_entity(level, pos)
    {
        let _ = e.replace_data(host, d);
        crate::features::shared().kinetics.sync(level.dimension_id(), pos);
    }
}

// --- The block entity and its drawing. ---

struct NixieEntity;

#[mod_api::horizon_part]
impl BlockPart for NixieEntity {}

#[mod_api::horizon_part]
impl BlockEntityPart for NixieEntity {
    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let mut tag = Compound::new();
        for key in [REDSTONE_STRENGTH, CUSTOM_TEXT, CUSTOM_TEXT_INDEX] {
            if let Some(v) = event.entity.nbt.get(&key.into()) {
                tag.insert(key.into(), v.clone());
            }
        }
        Some(tag)
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        draw(host, event);
    }
}

/// `Color.mixColors(a, b, t)`.
fn mix(a: u32, b: u32, t: f32) -> u32 {
    (0..3)
        .map(|i| {
            let sh = 16 - 8 * i;
            let (ca, cb) = (((a >> sh) & 0xFF) as f32, ((b >> sh) & 0xFF) as f32);
            ((ca + (cb - ca) * t).round() as u32) << sh
        })
        .sum()
}

/// `NixieTubeRenderer.renderSafe`: the two characters, each a bright front over a dark shadow,
/// mirrored on the back.
fn draw(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    let face = state::prop(host, event.state, "double_face").unwrap_or_else(|| "floor".into());
    let facing = state::prop(host, event.state, "facing").and_then(|f| Dir::parse(&f)).unwrap_or(Dir::North);
    let id = host.block_state_string(event.state).unwrap_or_default();
    let colour = colour_of(id.split('[').next().unwrap_or("")).unwrap_or("orange");
    let (_, bright, dark) = COLOURS.iter().copied().find(|e| e.0 == colour).unwrap_or(COLOURS[1]);
    let (first, second) = displayed(host, &event.entity.nbt);
    let y_rot = slots::horizontal_angle(facing) - 90.0 + if face == "wall_reversed" { 180.0 } else { 0.0 };
    let x_rot = match face.as_str() {
        "wall" => -90.0,
        "wall_reversed" => 90.0,
        _ => 0.0,
    };
    let height = if face == "ceiling" { 5.0 } else { 3.0 };
    // `random.nextFloat()` each frame: a flicker from the animation clock and the position.
    let t = event.draw.animation_time();
    let p = event.pos;
    let seed = (t * 7.31 + f64::from(p[0] * 31 + p[1] * 17 + p[2] * 13)).sin() * 43758.5453;
    let flicker = (seed - seed.floor()) as f32;
    let draw = &mut *event.draw;
    draw.push();
    draw.rotate_about([0.0, 1.0, 0.0], y_rot, [0.5, 0.5, 0.5]);
    draw.rotate_about([0.0, 0.0, 1.0], x_rot, [0.5, 0.5, 0.5]);
    draw.translate([0.5, 0.5, 0.5]);
    for (dx, c) in [(-0.25f32, &first), (0.25, &second)] {
        draw.push();
        draw.translate([dx, 0.0, 0.0]);
        draw.scale([0.05, -0.05, 0.05]);
        tube(draw, c, height, bright, dark, flicker);
        draw.pop();
    }
    draw.pop();
}

/// `drawTube`.
fn tube(draw: &mut dyn mod_api::BlockEntityDrawContext, c: &str, height: f32, bright: u32, dark: u32, flicker: f32) {
    let text = Text::literal(c);
    let w = draw.text_width(&text).unwrap_or(5.0);
    let shadow = 0.5;
    let flickering = mix(bright, dark, flicker / 4.0);
    let string = |draw: &mut dyn mod_api::BlockEntityDrawContext, rgb: u32| {
        let _ = draw.text(&text, [0.0, 0.0], 0xFF00_0000 | rgb, true, None);
    };
    draw.push();
    draw.translate([(w - shadow) / -2.0, -height, 0.0]);
    string(draw, flickering);
    draw.push();
    draw.translate([shadow, shadow, -0.0625]);
    string(draw, dark);
    draw.pop();
    draw.pop();
    draw.push();
    draw.scale([-1.0, 1.0, 1.0]);
    draw.translate([(w - shadow) / -2.0, -height, 0.0]);
    string(draw, dark);
    draw.push();
    draw.translate([-shadow, shadow, -0.0625]);
    string(draw, mix(dark, 0, 0.35));
    draw.pop();
    draw.pop();
}

// --- The feature. ---

fn level_tick(host: &mut dyn ServerHost, level: LevelRef) {
    let dim = level.dimension_id().to_owned();
    let mine: Vec<[i32; 3]> = {
        let mut v = UPDATE.lock().unwrap();
        let (mine, rest): (Vec<_>, Vec<_>) = v.drain(..).partition(|e| e.0 == dim);
        *v = rest;
        let mut m: Vec<[i32; 3]> = mine.into_iter().map(|e| e.1).collect();
        m.sort();
        m.dedup();
        m
    };
    for pos in mine {
        if level.block(&*host, pos).is_some_and(|b| is_nixie(&b.id(&*host))) {
            update_value(host, level, pos, false);
        }
    }
}

pub struct Nixie;

pub static FEATURE: Nixie = Nixie;

impl crate::features::Feature for Nixie {
    fn name(&self) -> &'static str {
        "redstone::logic::nixie"
    }

    fn register(&self, registrar: &mut dyn Registrar, _context: &RegistrationContext) {
        let paths: Vec<String> = COLOURS.iter().map(|c| path_of(c.0)).collect();
        for p in &paths {
            let key = registrar.block_key(&format!("create:{p}"));
            registrar.block_part(key, NixiePart { key });
        }
        let refs: Vec<&str> = paths.iter().map(String::as_str).collect();
        let ty = registrar.block_entity_type("nixie_tube").blocks(&refs).build();
        let attached = registrar.block_entity_part(&ty, NixieEntity);
        debug_assert!(attached.is_ok(), "nixie_tube: {attached:?}");
    }

    fn level_tick(&self, host: &mut dyn ServerHost, level: LevelRef) {
        level_tick(host, level);
    }

    /// The client's answer for the clicks a tube takes (`isClientSide → SUCCESS`).
    fn client_use(&self, host: &dyn ClientHost, event: &mod_api::UseItemOnBlockEvent<'_>) -> Option<InteractionResult> {
        if event.phase != UsePhase::Block {
            return None;
        }
        let click = event.click;
        let level = host.level(click.dimension.key().id())?;
        if !is_nixie(&level.block(host, click.pos)?.id(host)) || crate::wrench::sneaking(host, click.player_entity_id) {
            return None;
        }
        match held(host, click.stack) {
            Held::Text(..) => Some(InteractionResult::Success),
            Held::Empty => {
                let data = host.block_entity(level, click.pos)?.data(host)?;
                data.get(&CUSTOM_TEXT.into()).map(|_| InteractionResult::Success)
            }
            Held::Other => None,
        }
    }

    fn right_click_block(&self, _host: HostSide, _event: &mut mod_api::RightClickBlockEvent<'_>) -> Flow {
        Flow::Continue
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_and_paths() {
        assert_eq!(colour_of("create:nixie_tube"), Some("orange"));
        assert_eq!(colour_of("create:light_blue_nixie_tube"), Some("light_blue"));
        assert_eq!(colour_of("create:orange_nixie_tube"), None);
        assert_eq!(path_of("orange"), "nixie_tube");
        assert_eq!(path_of("red"), "red_nixie_tube");
    }

    #[test]
    fn row_direction() {
        assert_eq!(left_of("floor", Dir::East), Dir::West);
        assert_eq!(left_of("wall", Dir::East), Dir::Up);
        assert_eq!(left_of("wall_reversed", Dir::East), Dir::Down);
    }

    /// `Color.mixColors`: halfway between black and white is mid grey.
    #[test]
    fn mixing() {
        assert_eq!(mix(0x000000, 0xFFFFFF, 0.5), 0x808080);
        assert_eq!(mix(0x123456, 0, 0.0), 0x123456);
    }
}
