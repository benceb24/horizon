//! Contraption controls (`ContraptionControlsBlock`, `ContraptionControlsBlockEntity`,
//! `ContraptionControlsMovement`, `ContraptionControlsMovingInteraction`,
//! `ContraptionControlsRenderer`).
//!
//! In the world the block keeps `Disabled` (a click or a redstone signal toggles it), `Powered`
//! and a `Filter` (its value box: which actors it switches). On a contraption a click switches
//! the actors whose block is the filter (all of them with no filter) off or on. The switched-off
//! kinds are the contraption's `DisabledActors` (item ids, `""` for every actor), kept in the
//! structure's data so that the controller's actor tick (`actors::tick`) skips them and clients
//! draw the indicator; on assembly the controls that were switched off start that way
//! (`Contraption.disableActorOnStart`), and on disassembly each writes back whether its kind is
//! off (`stopMoving`).

use std::sync::Mutex;

use mod_api::{
    BlockEntityPart, BlockPart, ClientHost, Compound, Host, InteractionResult, LevelRef, MovingStructureId, PlayerRef,
    Registrar, RegistrationContext, ServerHost, Tag, Text,
};
use mod_api::text::TextStyle;

use crate::features::{Actor, ActorTick, ValueBoxes};
use crate::kinetics::geometry::Dir;
use crate::kinetics::world::{bool_tag, get_bool};
use crate::logistics::value_box;
use crate::redstone::link::slots;

pub const ID: &str = "create:contraption_controls";
/// The key of the switched-off kinds in a structure's data.
pub const DISABLED: &str = "DisabledActors";

pub const ACTOR: Actor = Actor {
    block: ID,
    name: "contraption_controls",
    reach: 0.0,
    tick: actor_tick,
    draw: None,
};

static KINDS: [value_box::Kind; 1] = [value_box::Kind::Filter];

pub static VALUE_BOXES: &[ValueBoxes] = &[ValueBoxes { block: ID, kinds: &KINDS, slot, board }];

/// `ControlsSlot.getLocalOffset`: on the sloped panel, whichever face is clicked.
fn slot(host: &dyn Host, level: LevelRef, pos: [i32; 3], _which: u8, side: Dir) -> value_box::Offset {
    if side == Dir::Down {
        return None;
    }
    let facing = facing_at(host, level, pos);
    Some(slot_offset(facing))
}

fn slot_offset(facing: Dir) -> [f64; 3] {
    let v = slots::voxel(8.0, 14.0, 5.5);
    let c = [v[0] - 0.5, v[1] - 0.5, v[2] - 0.5];
    let r = slots::rotate(c, slots::horizontal_angle(facing), crate::kinetics::geometry::Axis::Y);
    [r[0] + 0.5, r[1] + 0.5, r[2] + 0.5]
}

fn board(_host: &dyn Host, _found: value_box::Found, _nbt: Option<&Compound>) -> value_box::Board {
    value_box::Board {
        title: "create.contraptions.contoller.target",
        rows: Vec::new(),
        max: 0,
        milestone: 0,
        options: &[],
        icons: [0.0, 0.0],
    }
}

fn facing_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Dir {
    level
        .block_property(host, pos, "facing")
        .and_then(|f| Dir::parse(&f))
        .unwrap_or(Dir::North)
}

/// The filter's item id in block entity data (`""` without one).
pub fn filter_of(nbt: &Compound) -> String {
    match nbt.get(&"Filter".into()) {
        Some(Tag::Compound(c)) => match c.get(&"id".into()) {
            Some(Tag::String(s)) => {
                let s = s.to_string_lossy();
                if s == "minecraft:air" { String::new() } else { s }
            }
            _ => String::new(),
        },
        _ => String::new(),
    }
}

// --- The block in the world. ---

struct ControlsEntity;
struct ControlsPart;

/// Blocks whose neighbours changed, for the level tick (`neighborChanged` → `updatePoweredState`).
static CHANGED: Mutex<Vec<(String, [i32; 3])>> = Mutex::new(Vec::new());

pub fn register(registrar: &mut dyn Registrar, _context: &RegistrationContext) {
    let ty = registrar
        .block_entity_type("contraption_controls")
        .blocks(&["contraption_controls"])
        .build();
    let attached = registrar.block_entity_part(&ty, ControlsEntity);
    debug_assert!(attached.is_ok(), "contraption_controls: {attached:?}");
    let key = registrar.block_key(ID);
    registrar.block_part(key, ControlsPart);
}

#[mod_api::horizon_part]
impl BlockPart for ControlsPart {
    fn neighbor_changed(&self, _level: &mut dyn mod_api::LevelTicksHost, event: &mut mod_api::NeighborChangedEvent) {
        let p = event.pos;
        CHANGED
            .lock()
            .unwrap()
            .push((event.dimension.key().id().to_owned(), [p.x, p.y, p.z]));
    }

    fn on_block_state_change(&self, level: mod_api::LevelSide, event: &mut mod_api::OnBlockStateChangeEvent) {
        // `initialize` → `updatePoweredState`.
        let mod_api::LevelSide::Server(_) = level else {
            return;
        };
        if event.predicted {
            return;
        }
        let p = event.pos;
        CHANGED
            .lock()
            .unwrap()
            .push((event.dimension.key().id().to_owned(), [p.x, p.y, p.z]));
    }
}

#[mod_api::horizon_part]
impl BlockPart for ControlsEntity {}

#[mod_api::horizon_part]
impl BlockEntityPart for ControlsEntity {
    fn block_entity_update_tag(&self, event: &mut mod_api::BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let mut tag = Compound::new();
        for k in ["Disabled", "Powered", "Filter"] {
            if let Some(v) = event.entity.nbt.get(&k.into()) {
                tag.insert(k.into(), v.clone());
            }
        }
        Some(tag)
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut mod_api::BlockEntitySubmitEvent<'_>) {
        draw(host, event);
    }
}

/// `updatePoweredState` for the blocks whose neighbours changed.
pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef) {
    let dim = level.dimension_id().to_owned();
    let mine: Vec<[i32; 3]> = {
        let mut all = CHANGED.lock().unwrap();
        let (mine, rest): (Vec<_>, Vec<_>) = all.drain(..).partition(|(d, _)| *d == dim);
        *all = rest;
        mine.into_iter().map(|(_, p)| p).collect()
    };
    for pos in mine {
        if super::super::id_at(&*host, level, pos) != ID {
            continue;
        }
        let Some(entity) = host.block_entity(level, pos) else {
            continue;
        };
        let nbt = entity.data(&*host).unwrap_or_default();
        let powered = level.has_neighbor_signal(&*host, pos);
        if get_bool(&nbt, "Powered") != powered {
            let mut write = Compound::new();
            write.insert("Powered".into(), bool_tag(powered));
            write.insert("Disabled".into(), bool_tag(powered));
            let _ = entity.merge_data(host, write);
            crate::features::shared().kinetics.sync(&dim, pos);
        }
    }
}

/// `ContraptionControlsBlockEntity.sendStatus`: "All Actors: On" in lime, "Off" in orange.
fn send_status(host: &mut dyn ServerHost, player: PlayerRef, filter: &str, enabled: bool) {
    let mut style = TextStyle::default();
    style.color = Some(if enabled { "#A3DF55" } else { "#EE9246" }.to_owned());
    let state = Text::translate(
        format!("create.contraption.controls.actor_toggle.{}", if enabled { "on" } else { "off" }),
        Vec::new(),
    )
    .with_style(style);
    let text = if filter.is_empty() {
        Text::translate("create.contraption.controls.all_actor_toggle", vec![state])
    } else {
        let name = Text::translate(item_name_key(filter, host.block_key(filter).is_some()), Vec::new());
        Text::translate("create.contraption.controls.specific_actor_toggle", vec![name, state])
    };
    let _ = player.action_bar(host, text);
}

fn item_name_key(id: &str, block: bool) -> String {
    let (ns, path) = id.split_once(':').unwrap_or(("minecraft", id));
    format!("{}.{ns}.{path}", if block { "block" } else { "item" })
}

/// `ContraptionControlsBlock.useWithoutItem`: a click switches it.
pub fn use_on(host: &mut dyn ServerHost, click: &mod_api::BlockClick<'_>) -> Option<InteractionResult> {
    if click.stack.is_some_and(|s| s.count() > 0) {
        return None;
    }
    let level = host.level(click.dimension.key().id())?;
    if super::super::id_at(&*host, level, click.pos) != ID {
        return None;
    }
    // The value box takes clicks on its slot.
    let entity = host.block_entity(level, click.pos)?;
    let nbt = entity.data(&*host).unwrap_or_default();
    let disabled = !get_bool(&nbt, "Disabled");
    let mut write = Compound::new();
    write.insert("Disabled".into(), bool_tag(disabled));
    let _ = entity.merge_data(host, write);
    crate::features::shared().kinetics.sync(level.dimension_id(), click.pos);
    if let Some(player) = host.player(click.player) {
        send_status(host, player, &filter_of(&nbt), !disabled);
    }
    crate::fx::play_at_block(
        host,
        level,
        crate::fx::sounds::CONTROLLER_CLICK,
        click.pos,
        1.0,
        if disabled { 0.8 } else { 1.5 },
    );
    Some(InteractionResult::Success)
}

pub fn client_use(host: &dyn ClientHost, click: &mod_api::BlockClick<'_>) -> Option<InteractionResult> {
    if click.stack.is_some_and(|s| s.count() > 0) {
        return None;
    }
    let level = host.level(click.dimension.key().id())?;
    if super::super::id_at(host, level, click.pos) != ID {
        return None;
    }
    press(click.pos, None, host);
    Some(InteractionResult::Success)
}

// --- On a contraption. ---

/// The switched-off kinds of a structure (`Contraption.disabledActors`).
pub fn disabled(data: &Compound) -> Vec<String> {
    match data.get(&DISABLED.into()) {
        Some(Tag::List(l)) => l
            .iter()
            .filter_map(|t| match t {
                Tag::String(s) => Some(s.to_string_lossy()),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn disabled_tag(list: &[String]) -> Tag {
    Tag::List(list.iter().map(|s| Tag::String(s.as_str().into())).collect::<Vec<_>>().into())
}

/// `Contraption.isActorTypeDisabled`.
pub fn kind_disabled(list: &[String], filter: &str) -> bool {
    list.iter().any(|f| f == filter)
}

/// Whether an actor of block `block` is switched off (`MovementContext.disabled`): its kind or
/// every kind is (`canBeDisabledVia`: its block's item; the controls themselves never).
pub fn actor_disabled(list: &[String], block: &str) -> bool {
    block != ID && list.iter().any(|f| f.is_empty() || f == block)
}

/// The carried controls of a structure, from its actors.
pub fn controls_of(data: &Compound) -> Vec<[i32; 3]> {
    crate::contraptions::actors::shown(data)
        .actors
        .into_iter()
        .filter(|(_, kind, _)| is_controls_kind(*kind))
        .map(|(p, _, _)| p)
        .collect()
}

fn is_controls_kind(kind: crate::contraptions::actors::Kind) -> bool {
    match kind {
        crate::contraptions::actors::Kind::Feature(i) => {
            crate::features::actors().get(usize::from(i)).is_some_and(|a| a.block == ID)
        }
        _ => false,
    }
}

/// The filter of the carried controls at `local`.
fn carried_filter(host: &dyn ServerHost, sid: MovingStructureId, local: [i32; 3]) -> String {
    host.structure_blocks(sid)
        .and_then(|bs| bs.into_iter().find(|b| b.pos == local))
        .and_then(|b| b.nbt)
        .map(|n| filter_of(&n))
        .unwrap_or_default()
}

/// The block ids of the actors a structure carries that controls can switch.
fn actor_blocks(data: &Compound) -> Vec<String> {
    use crate::contraptions::actors::Kind;
    let mut out: Vec<String> = Vec::new();
    for (_, kind, _) in crate::contraptions::actors::shown(data).actors {
        let id = match kind {
            Kind::Drill => "create:mechanical_drill",
            Kind::Saw => "create:mechanical_saw",
            Kind::Harvester => "create:mechanical_harvester",
            Kind::Plough => "create:mechanical_plough",
            Kind::Psi => "create:portable_storage_interface",
            Kind::Deployer => "create:deployer",
            Kind::Feature(i) => match crate::features::actors().get(usize::from(i)) {
                Some(a) if a.block != ID => a.block,
                _ => continue,
            },
        };
        if !out.iter().any(|o| o == id) {
            out.push(id.to_owned());
        }
    }
    out
}

/// `ContraptionControlsMovingInteraction.handlePlayerInteraction`: a click on carried controls.
pub fn structure_click(host: &mut dyn ServerHost, player: PlayerRef, sid: MovingStructureId, local: [i32; 3]) -> bool {
    let Some(info) = host.structure_info(sid) else {
        return false;
    };
    if !controls_of(&info.data).contains(&local) {
        return false;
    }
    if super::elevator::is_elevator(&info) {
        super::elevator::controls_click(host, player, sid, local);
        return true;
    }
    let filter = carried_filter(&*host, sid, local);
    let mut list = disabled(&info.data);
    let mut disable = true;
    let mut invert = false;
    let mut i = 0;
    while i < list.len() {
        let same = list[i] == filter;
        if list[i].is_empty() {
            list.remove(i);
            disable = false;
            if !same {
                invert = true;
            }
            continue;
        }
        if same {
            list.remove(i);
            disable = false;
            break;
        }
        i += 1;
    }
    if invert {
        for b in actor_blocks(&info.data) {
            if b != filter && !kind_disabled(&list, &b) {
                list.push(b);
            }
        }
    }
    if filter.is_empty() {
        list.clear();
    }
    if disable {
        list.push(filter.clone());
    }
    let mut data = info.data.clone();
    data.insert(DISABLED.into(), disabled_tag(&list));
    let _ = host.set_structure_data(sid, data);
    send_status(host, player, &filter, !disable);
    if let Some(level) = info.level.id(&*host).and_then(|d| host.level(&d)) {
        let at = info.to_world([local[0] as f64 + 0.5, local[1] as f64 + 0.5, local[2] as f64 + 0.5]);
        crate::fx::play(host, level, crate::fx::sounds::CONTROLLER_CLICK, at, 1.0, if disable { 0.8 } else { 1.5 });
    }
    true
}

/// On assembly (`Contraption.startMoving`): the kinds of the controls switched off in the world
/// start switched off (`disableActorOnStart`; not on an elevator, whose controls lose their
/// filter, `ContraptionControlsMovement.startMoving`).
pub fn start(host: &mut dyn ServerHost, sid: MovingStructureId) {
    let Some(info) = host.structure_info(sid) else {
        return;
    };
    let Some(blocks) = host.structure_blocks(sid) else {
        return;
    };
    let elevator = super::elevator::is_elevator(&info);
    let mut list: Vec<String> = Vec::new();
    for b in &blocks {
        let Some(name) = host.block_state_string(b.state) else {
            continue;
        };
        if name.split('[').next() != Some(ID) {
            continue;
        }
        let Some(nbt) = &b.nbt else {
            continue;
        };
        if elevator {
            if nbt.contains_key(&"Filter".into()) {
                let mut n = nbt.clone();
                n.remove(&"Filter".into());
                let _ = host.set_structure_block_entity(sid, b.pos, Some(n));
            }
            continue;
        }
        if get_bool(nbt, "Disabled") {
            let f = filter_of(nbt);
            if !kind_disabled(&list, &f) {
                list.push(f);
            }
        }
    }
    if !list.is_empty() {
        let mut data = info.data.clone();
        data.insert(DISABLED.into(), disabled_tag(&list));
        let _ = host.set_structure_data(sid, data);
    }
}

/// Before disassembly (`stopMoving`): each carried controls block remembers whether its kind
/// (or every kind) is switched off.
pub fn stop(host: &mut dyn ServerHost, sid: MovingStructureId) {
    let Some(info) = host.structure_info(sid) else {
        return;
    };
    let list = disabled(&info.data);
    let Some(blocks) = host.structure_blocks(sid) else {
        return;
    };
    for b in blocks {
        let Some(name) = host.block_state_string(b.state) else {
            continue;
        };
        if name.split('[').next() != Some(ID) {
            continue;
        }
        let mut nbt = b.nbt.unwrap_or_default();
        let f = filter_of(&nbt);
        let off = kind_disabled(&list, &f) || kind_disabled(&list, "");
        if get_bool(&nbt, "Disabled") != off || !nbt.contains_key(&"Disabled".into()) {
            nbt.insert("Disabled".into(), bool_tag(off));
            if !nbt.contains_key(&"id".into()) {
                nbt.insert("id".into(), Tag::String(ID.into()));
            }
            let _ = host.set_structure_block_entity(sid, b.pos, Some(nbt));
        }
    }
}

fn actor_tick(_host: &mut dyn ServerHost, t: &mut ActorTick<'_>) {
    t.first = false;
}

// --- Drawing. ---

/// Client presses (`pressButton`): where and when, for the button's travel.
static PRESSED: Mutex<Vec<([i32; 3], Option<u64>, f64)>> = Mutex::new(Vec::new());

fn now(host: &dyn ClientHost) -> f64 {
    host.level(host.dimension())
        .and_then(|l| l.game_time(host))
        .unwrap_or(0) as f64
}

/// The button was pressed on the client (`button.setValue(1)`).
pub fn press(pos: [i32; 3], structure: Option<u64>, host: &dyn ClientHost) {
    let t = now(host);
    let mut p = PRESSED.lock().unwrap();
    p.retain(|e| !(e.0 == pos && e.1 == structure));
    p.push((pos, structure, t));
    if p.len() > 32 {
        p.remove(0);
    }
}

/// The button's travel now (`button`, chasing 0 by 1/8 a tick).
fn button(host: &dyn ClientHost, pos: [i32; 3], structure: Option<u64>, partial: f32) -> f32 {
    let t = now(host) + partial as f64;
    let p = PRESSED.lock().unwrap();
    p.iter()
        .find(|e| e.0 == pos && e.1 == structure)
        .map(|e| 0.875f64.powf((t - e.2).max(0.0)) as f32)
        .filter(|v| *v > 0.002)
        .unwrap_or(0.0)
}

/// `ContraptionControlsRenderer.renderSafe`: the button (pushed in while pressed) and the
/// indicator (lit when on, dark when off), turned to the block's facing.
fn draw(host: &dyn ClientHost, event: &mut mod_api::BlockEntitySubmitEvent<'_>) {
    let facing = crate::redstone::state::prop(host, event.state, "facing")
        .and_then(|f| Dir::parse(&f))
        .unwrap_or(Dir::North);
    let nbt = event.entity.nbt.clone();
    let carried = crate::contraptions::carried_by(&nbt);
    if let Some(sid) = carried {
        let pos = event.pos;
        let pressed = button(host, pos, Some(sid), event.draw.partial());
        if let Some(floor) = super::elevator::floor_shown(host, sid) {
            draw_parts(host, &mut *event.draw, facing, pressed, false);
            draw_floor(&mut *event.draw, facing, &floor, pressed);
            return;
        }
        let off = carried_off(host, sid, &filter_of(&nbt));
        draw_parts(host, &mut *event.draw, facing, pressed, off);
        return;
    }
    let pressed = button(host, event.pos, None, event.draw.partial());
    draw_parts(host, &mut *event.draw, facing, pressed, get_bool(&nbt, "Disabled"));
    draw_filter(host, &mut *event.draw, facing, &nbt);
}

/// `ContraptionControlsRenderer.renderInContraption` on an elevator: the picked floor's short
/// name large and its long name small on the panel, white when it is the target, orange when not.
fn draw_floor(draw: &mut dyn mod_api::BlockEntityDrawContext, facing: Dir, floor: &super::elevator::FloorShown, pressed: f32) {
    let (bright, dark) = if floor.at_target { (0xEDEAE5u32, 0xBBB6B0u32) } else { (0xEE9246, 0xD94A27) };
    let depth = -pressed / 24.0;
    draw.push();
    draw.rotate_about([0.0, 1.0, 0.0], slots::horizontal_angle(facing), [0.5, 0.5, 0.5]);
    draw.translate([0.4, 1.125, 0.5]);
    draw.rotate_about([1.0, 0.0, 0.0], -67.5, [0.0; 3]);
    let full = 0xFF00_0000u32;
    if !floor.short.trim().is_empty() {
        let text = Text::literal(floor.short.clone());
        let actual = draw.text_width(&text).unwrap_or(0.0);
        let width = actual.max(12.0);
        let scale = 1.0 / (5.0 * (width - 0.5));
        draw.push();
        draw.translate([0.0, 0.15, depth - 0.25]);
        draw.scale([scale, -scale, scale]);
        draw.translate([(width - actual).max(0.0) / 2.0, (width - 8.0) / 2.0, 0.0]);
        let _ = draw.text(&text, [0.0, 0.0], full | bright, true, None);
        draw.translate([0.5, 0.5, -0.0625]);
        let shadow = mix(dark, 0, 0.35);
        let _ = draw.text(&text, [0.0, 0.0], full | shadow, true, None);
        draw.pop();
    }
    if !floor.long.trim().is_empty() {
        let text = Text::literal(floor.long.clone());
        let actual = draw.text_width(&text).unwrap_or(0.0);
        let width = actual.max(55.0);
        let scale = 1.0 / (3.0 * (width - 0.5));
        draw.push();
        draw.translate([-0.0635, 0.06, depth - 0.25]);
        draw.scale([scale, -scale, scale]);
        draw.translate([(width - actual).max(0.0) / 2.0, (width - 8.0) / 2.0, 0.0]);
        let _ = draw.text(&text, [0.0, 0.0], full | bright, true, None);
        draw.pop();
    }
    draw.pop();
}

/// `Color.mixColors`: `a` towards `b` by `t`.
fn mix(a: u32, b: u32, t: f32) -> u32 {
    let ch = |c: u32, s: u32| ((c >> s) & 0xFF) as f32;
    let m = |s: u32| ((ch(a, s) + (ch(b, s) - ch(a, s)) * t) as u32 & 0xFF) << s;
    m(16) | m(8) | m(0)
}

/// Whether the carried controls' kind is switched off on structure `sid`, as the client has it.
fn carried_off(host: &dyn ClientHost, sid: u64, filter: &str) -> bool {
    host.client_structures()
        .into_iter()
        .find(|s| s.id.raw() == sid)
        .map(|s| {
            let list = disabled(&s.data);
            kind_disabled(&list, filter) || kind_disabled(&list, "")
        })
        .unwrap_or(false)
}

fn draw_parts(_host: &dyn ClientHost, draw: &mut dyn mod_api::BlockEntityDrawContext, facing: Dir, pressed: f32, off: bool) {
    let models = &crate::features::shared().models;
    let front = facing.opposite();
    let angle = slots::horizontal_angle(front);
    // `buttonMovementAxis`: (0, 1, -0.325) turned with the facing; pressed it sinks 1/24.
    let d = -pressed / 24.0;
    if let Some(m) = models.get("contraption_controls_button", Dir::South) {
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], angle, [0.5, 0.5, 0.5]);
        draw.translate([0.0, d, -0.325 * d]);
        let _ = draw.terrain_model(m, mod_api::TerrainModelOptions::default());
        draw.pop();
    }
    let index = if off { 4 } else { 0 };
    let part = INDICATORS[index];
    if let Some(m) = models.get(part, Dir::South) {
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], angle, [0.5, 0.5, 0.5]);
        let _ = draw.terrain_model(m, mod_api::TerrainModelOptions::default());
        draw.pop();
    }
}

/// The filter item in its slot (`FilteringRenderer` with `ControlsSlot.rotate`: turned to the
/// facing and back 180°, tipped 67.5°, at 0.508 scale).
fn draw_filter(host: &dyn ClientHost, draw: &mut dyn mod_api::BlockEntityDrawContext, facing: Dir, nbt: &Compound) {
    let Some(Tag::Compound(f)) = nbt.get(&"Filter".into()) else {
        return;
    };
    let Some(stack) = mod_api::ItemStack::from_nbt(host, f) else {
        return;
    };
    let at = slot_offset(facing);
    draw.push();
    draw.translate([at[0] as f32, at[1] as f32, at[2] as f32]);
    draw.rotate_about([0.0, 1.0, 0.0], slots::horizontal_angle(facing) + 180.0, [0.0; 3]);
    draw.rotate_about([1.0, 0.0, 0.0], 67.5, [0.0; 3]);
    let block_item = host.block_key(&stack.item().id(host)).is_some();
    let s = 0.508 * 0.5 * (if block_item { 1.0 } else { 0.5 } + 1.0 / 64.0);
    draw.scale([s, s, s]);
    if !block_item {
        draw.translate([0.0, 0.0, -0.15]);
    }
    draw.item(&stack, mod_api::ItemDisplayContext::Fixed, None, 0);
    draw.pop();
}

const INDICATORS: [&str; 8] = [
    "contraption_controls_indicator_0",
    "contraption_controls_indicator_1",
    "contraption_controls_indicator_2",
    "contraption_controls_indicator_3",
    "contraption_controls_indicator_4",
    "contraption_controls_indicator_5",
    "contraption_controls_indicator_6",
    "contraption_controls_indicator_7",
];

pub static PARTS: &[crate::features::Part] = &[
    ("contraption_controls_button", "create:block/contraption_controls/button", Dir::South),
    ("contraption_controls_indicator_0", "create:block/contraption_controls/indicator_0", Dir::South),
    ("contraption_controls_indicator_1", "create:block/contraption_controls/indicator_1", Dir::South),
    ("contraption_controls_indicator_2", "create:block/contraption_controls/indicator_2", Dir::South),
    ("contraption_controls_indicator_3", "create:block/contraption_controls/indicator_3", Dir::South),
    ("contraption_controls_indicator_4", "create:block/contraption_controls/indicator_4", Dir::South),
    ("contraption_controls_indicator_5", "create:block/contraption_controls/indicator_5", Dir::South),
    ("contraption_controls_indicator_6", "create:block/contraption_controls/indicator_6", Dir::South),
    ("contraption_controls_indicator_7", "create:block/contraption_controls/indicator_7", Dir::South),
];
