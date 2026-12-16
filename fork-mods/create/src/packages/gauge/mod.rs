//! The factory gauge (package L5 of the Create-95 plan): `FactoryPanelBlock`,
//! `FactoryPanelBlockEntity`, `FactoryPanelBlockItem`, `FactoryPanelBehaviour` and their screens,
//! renderer and connection handler.
//!
//! - [`panel`]: a gauge's four panels as saved (Create's keys), slots and geometry.
//! - [`behaviour`]: the server side: the stock it watches, restocking, recipe orders,
//!   connections.
//! - [`screen`]: the gauge's screen and the "item to monitor" screen, and their packets.
//! - [`connect`]: the client's connection and relocation mode.
//! - [`render`]: the panels, bulbs, items and connection paths.
//! - [`support`]: links wired to gauges (not ported).

pub mod behaviour;
pub mod connect;
pub mod hover;
pub mod panel;
pub mod render;
pub mod screen;
pub mod support;

use std::sync::Mutex;

use mod_api::{
    BlockEntityPart, BlockEntityRenderBoundingBoxEvent, BlockEntitySubmitEvent, BlockEntityTickEvent, BlockEntityTicksEvent,
    BlockEntityUpdateTagEvent, BlockPart, BlockState, ClientHost, Compound, Flow, Host, HostSide, InteractionResult, ItemPart,
    LevelHost, LevelRef, LivingRef, OnBlockPlacedByEvent, Registrar, RegistrationContext, ServerHost, Tag,
    TooltipEvent, UseItemEvent, UseOnEvent,
};

use crate::features::{Feature, Part, ValueBoxes};
use crate::kinetics::geometry::Dir;
use crate::logistics::value_box::{self, Kind, Scroll};
use crate::packages::network::link_item;
use panel::{Orientation, PanelPos, Panels, Slot};

pub struct Gauge;

pub static FEATURE: Gauge = Gauge;

/// Block entities removed (`remove` → `disconnectAll`), with their last data, for the level
/// tick.
static REMOVED: Mutex<Vec<(String, [i32; 3], Compound)>> = Mutex::new(Vec::new());

fn msg(host: &mut dyn ServerHost, player: mod_api::PlayerRef, key: &str) {
    let _ = player.action_bar(host, crate::ui::lang(key));
}

fn red(host: &mut dyn ServerHost, player: mod_api::PlayerRef, key: &str) {
    let _ = player.action_bar(host, crate::ui::colored(crate::ui::lang(key), 0xFF5555, false));
}

fn deny(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    crate::fx::play_at_block(host, level, crate::fx::sounds::DENY, pos, 1.0, 1.0);
}

// --- Block and block entity. ---

struct GaugeEntity;

#[mod_api::horizon_part]
impl BlockPart for GaugeEntity {
    /// `useItemOn` (and `canBeReplaced` + `getStateForPlacement` on a gauge): a tuned gauge
    /// item on an empty slot adds a panel there.
    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut mod_api::UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        let stack = click.stack?;
        if stack.item().id(&*host) != panel::GAUGE {
            return None;
        }
        let level = host.level(click.dimension.key().id())?;
        let player = host.player(click.player)?;
        let o = Orientation::of(&*host, level, click.pos);
        let local = [0, 1, 2].map(|i| click.hit.point[i] - f64::from(click.pos[i]));
        let slot = panel::targeted_slot(o, local);
        let ps = behaviour::panels_at(&*host, level, click.pos)?;
        if ps.get(slot).active {
            return None;
        }
        if !link_item::is_tuned(stack) {
            deny(host, level, click.pos);
            msg(host, player, "factory_panel.tune_before_placing");
            return Some(InteractionResult::Success);
        }
        let freq = link_item::network_of_stack(stack);
        if behaviour::add_panel(host, level, click.pos, slot, freq) {
            msg(host, player, "logistically_linked.connected");
            if player.is_creative(&*host) != Some(true) {
                let mut s = stack.clone();
                let n = s.count();
                let _ = s.set_count(n - 1);
                let s = (n > 1).then_some(s);
                let _ = LivingRef::new(player.entity()).set_hand_item(host, click.hand, s);
            }
        }
        Some(InteractionResult::Success)
    }

    fn is_signal_source(&self, _level: &dyn LevelHost, event: &mut mod_api::IsSignalSourceEvent) {
        event.source = true;
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for GaugeEntity {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let dim = host.dimension().to_owned();
        let Some(level) = host.level(&dim) else { return };
        let nbt = &mut event.entity.nbt;
        let mut sync = apply_scroll(host, level, event.pos, nbt);
        sync |= behaviour::tick(host, level, event.pos, nbt);
        if sync {
            crate::features::shared().kinetics.sync(&dim, event.pos);
        }
    }

    /// `writeSafe`/`write(clientPacket)`: everything but the restocker's promises.
    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let ps = Panels::load(&event.entity.nbt);
        let mut tag = Compound::new();
        for s in Slot::ALL {
            ps.get(s).save(&mut tag, s, true);
        }
        if ps.restocker {
            tag.insert(panel::RESTOCKER.into(), Tag::Byte(1));
        }
        Some(tag)
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        render::draw(host, event);
    }

    /// Paths reach up to 16 blocks away (`too_far_apart`).
    fn block_entity_render_bounding_box(&self, _host: &dyn ClientHost, event: &mut BlockEntityRenderBoundingBoxEvent<'_>) {
        *event.bounds = [-16.0, -16.0, -16.0, 17.0, 17.0, 17.0];
    }

    /// `destroy`: each panel past the first drops a gauge (the block's loot drops one); the
    /// connections go in the level tick.
    fn pre_remove_side_effects(&self, _level: &mut dyn mod_api::LevelRandomHost, event: &mut mod_api::PreRemoveSideEffectsEvent<'_>) {
        let ps = Panels::load(&event.entity.nbt);
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let _ = ps;
        REMOVED.lock().unwrap().push((String::new(), pos, event.entity.nbt.clone()));
    }
}

// --- Value boxes: the target amount of each panel. ---

/// `ScrollValue` as the board writes it: the slot, the row and the value.
fn encode(slot: usize, row: i32, value: i32) -> i32 {
    (slot as i32) << 20 | (row & 1) << 19 | value.clamp(0, 0xFFFF)
}

/// `setValueSettings` for a board choice in the data (`ScrollValue`). True when it changed.
fn apply_scroll(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], nbt: &mut Compound) -> bool {
    let Some(Tag::Int(v)) = nbt.remove(&"ScrollValue".into()) else { return false };
    let slot = Slot::ALL[((v >> 20) & 3) as usize];
    let up_to = (v >> 19) & 1 == 0;
    let count = (v & 0xFFFF).max(0);
    let mut ps = Panels::load(nbt);
    let p = ps.get_mut(slot);
    if !p.active || (p.count == count && p.up_to == up_to) {
        return false;
    }
    p.count = count;
    p.up_to = up_to;
    // `resetTimerSlightly`.
    p.timer = behaviour::REQUEST_INTERVAL / 2 + 3;
    ps.save(nbt);
    crate::fx::play_at_block(host, level, crate::fx::sounds::CONFIRM, pos, 0.25, 1.0);
    true
}

macro_rules! slot_scroll {
    ($name:ident, $get:ident, $set:ident, $short:ident, $i:expr) => {
        fn $get(nbt: Option<&Compound>) -> (i32, i32) {
            let Some(nbt) = nbt else { return (0, 0) };
            let p = Panels::load(nbt);
            let p = p.get(Slot::ALL[$i]);
            (if p.up_to { 0 } else { 1 }, p.count)
        }
        fn $set(row: i32, value: i32) -> i32 {
            encode($i, row, value)
        }
        fn $short(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], player: mod_api::PlayerRef) {
            short_interact(host, level, PanelPos { pos, slot: Slot::ALL[$i] }, player);
        }
        static $name: Scroll = Scroll { get: $get, set: $set, format: format_value, short: Some($short) };
    };
}

slot_scroll!(SCROLL_TL, get_tl, set_tl, short_tl, 0);
slot_scroll!(SCROLL_TR, get_tr, set_tr, short_tr, 1);
slot_scroll!(SCROLL_BL, get_bl, set_bl, short_bl, 2);
slot_scroll!(SCROLL_BR, get_br, set_br, short_br, 3);

static KINDS: [Kind; 4] = [Kind::Scroll(&SCROLL_TL), Kind::Scroll(&SCROLL_TR), Kind::Scroll(&SCROLL_BL), Kind::Scroll(&SCROLL_BR)];

/// `formatValue`.
fn format_value(row: i32, value: i32) -> String {
    if value == 0 {
        return "Inactive".to_owned();
    }
    format!("{}{}", value.max(0), if row == 0 { "" } else { "▤" })
}

/// `FactoryPanelSlotPositioning`: the centre of an active panel, on the face it shows.
fn slot(host: &dyn Host, level: LevelRef, pos: [i32; 3], which: u8, side: Dir) -> value_box::Offset {
    let o = Orientation::of(host, level, pos);
    if side != o.connected() {
        return None;
    }
    let slot = Slot::ALL[which as usize & 3];
    let data = host.block_entity(level, pos)?.data(host)?;
    if !Panels::load(&data).get(slot).active {
        return None;
    }
    Some(panel::slot_centre(o, slot))
}

/// `createBoard`.
fn board(_host: &dyn Host, _found: value_box::Found, _nbt: Option<&Compound>) -> value_box::Board {
    value_box::Board {
        title: "create.factory_panel.target_amount",
        rows: vec!["create.schedule.condition.threshold.items".into(), "create.schedule.condition.threshold.stacks".into()],
        max: 100,
        milestone: 10,
        options: &[],
        icons: [0.0, 0.0],
    }
}

static BOXES: [ValueBoxes; 1] = [ValueBoxes { block: panel::GAUGE, kinds: &KINDS, slot, board }];

/// `onShortInteract` on the server: the wrench bends the arrows; with no item set, an empty
/// hand opens the "item to monitor" screen and an item becomes the filter; a linked item takes
/// the panel's network; else the gauge's screen opens.
fn short_interact(host: &mut dyn ServerHost, level: LevelRef, at: PanelPos, player: mod_api::PlayerRef) {
    let Some(ps) = behaviour::panels_at(&*host, level, at.pos) else { return };
    let p = ps.get(at.slot).clone();
    if !p.active {
        return;
    }
    if !crate::packages::network::logistics::may_interact(&*host, p.network, player.uuid()) {
        red(host, player, "logistically_linked.protected");
        return;
    }
    let held = LivingRef::new(player.entity()).hand_item(&*host, mod_api::Hand::Main);
    let held_id = held.as_ref().map(|s| s.item().id(&*host));
    if !p.targeting.is_empty() && held_id.as_deref() == Some("create:wrench") {
        let mut shared = -1;
        for t in &p.targeting {
            let _ = behaviour::edit(host, level, t.pos, |_, other| {
                if let Some(i) = other.get(t.slot).find_by(at) {
                    let c = &mut other.get_mut(t.slot).targeted_by[i];
                    if shared == -1 {
                        shared = (c.arrow_bending + 1).rem_euclid(4);
                    }
                    c.arrow_bending = shared;
                }
            });
        }
        if shared != -1 {
            let mut boxes: Vec<char> = "□□□□".chars().collect();
            boxes[shared as usize] = '■';
            let s: String = boxes.into_iter().collect();
            let text = mod_api::Text::translate("create.factory_panel.cycled_arrow_path".to_owned(), vec![mod_api::Text::literal(s)]);
            let _ = player.action_bar(host, text);
        }
        return;
    }
    if !p.has_filter() {
        match held {
            None => screen::open_set_item(host, player, at),
            Some(stack) => {
                // `FilteringBehaviour.onShortInteract` → `setFilter`: one of the item, no
                // filter items.
                if matches!(stack.item().id(&*host).as_str(), "create:filter" | "create:attribute_filter" | "create:package_filter") {
                    return;
                }
                let mut one = stack.clone();
                let _ = one.set_count(1);
                let saved = one.to_nbt(&*host);
                let _ = behaviour::edit(host, level, at.pos, |_, ps| {
                    if let Some(c) = saved {
                        ps.get_mut(at.slot).filter = c;
                    }
                });
            }
        }
        return;
    }
    if let Some(stack) = held.as_ref()
        && link_item::be_type(&stack.item().id(&*host)).is_some()
    {
        let mut s = stack.clone();
        let item = s.item().id(&*host);
        link_item::tune_stack(&mut s, p.network, link_item::be_type(&item).unwrap_or(panel::BE_TYPE));
        let _ = LivingRef::new(player.entity()).set_hand_item(host, mod_api::Hand::Main, Some(s));
        msg(host, player, "logistically_linked.tuned");
        return;
    }
    screen::open_panel(host, player, at);
}

// --- The item. ---

/// `FactoryPanelBlockItem`: a `LogisticallyLinkedBlockItem` that places only when tuned.
pub struct GaugeItem;

#[mod_api::horizon_part]
impl ItemPart for GaugeItem {
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        ItemPart::use_item(&link_item::LinkItem, host, event)
    }

    /// Tuning on a linked block; else `place`, which refuses an untuned item.
    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let tuned = link_item::is_tuned(event.stack);
        match host {
            HostSide::Client(h) => {
                let sneak = crate::wrench::sneaking(&*h, event.player_entity_id);
                let level = h.local_player().and_then(|p| p.level(&*h))?;
                let id = level.block(&*h, event.pos)?.id(&*h);
                if !sneak && link_item::LINKED_BLOCKS.contains(&id.as_str()) {
                    return Some(InteractionResult::Success);
                }
                (!tuned).then_some(InteractionResult::Fail)
            }
            HostSide::Server(h) => {
                let sneak = crate::wrench::sneaking(&*h, event.player_entity_id);
                let player = h.player(event.player)?;
                let level = player.level(&*h)?;
                let id = level.block(&*h, event.pos)?.id(&*h);
                if !sneak && link_item::LINKED_BLOCKS.contains(&id.as_str()) {
                    return ItemPart::use_on(&link_item::LinkItem, HostSide::Server(h), event);
                }
                if tuned {
                    return None;
                }
                let n = event.face;
                let at = [event.pos[0] + n[0], event.pos[1] + n[1], event.pos[2] + n[2]];
                deny(h, level, at);
                msg(h, player, "factory_panel.tune_before_placing");
                Some(InteractionResult::Fail)
            }
        }
    }

    /// `setPlacedBy`: the panel the placer looks at, on the item's network.
    fn on_block_placed_by(&self, host: &mut dyn ServerHost, event: &mut OnBlockPlacedByEvent<'_>) {
        let Some(level) = event
            .placer
            .and_then(|p| host.player(p.uuid()))
            .and_then(|p| p.level(&*host))
            .or_else(|| host.level(host.dimension()))
        else {
            return;
        };
        let o = Orientation::of(&*host, level, event.pos);
        let local = [0, 1, 2].map(|i| event.click[i] - f64::from(event.pos[i]));
        let slot = panel::targeted_slot(o, local);
        let freq = link_item::network_of_stack(event.stack);
        behaviour::add_panel(host, level, event.pos, slot, freq);
        if let Some(p) = event.placer {
            let _ = p.action_bar(host, crate::ui::lang("logistically_linked.connected"));
        }
    }

    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        ItemPart::tooltip(&link_item::LinkItem, host, event);
    }
}

// --- The feature. ---

static PARTS: &[Part] = &[
    ("factory_panel", "create:block/factory_gauge/panel", Dir::Up),
    ("factory_panel_with_bulb", "create:block/factory_gauge/panel_with_bulb", Dir::Up),
    ("factory_panel_restocker", "create:block/factory_gauge/panel_restocker", Dir::Up),
    ("factory_panel_restocker_with_bulb", "create:block/factory_gauge/panel_restocker_with_bulb", Dir::Up),
    ("factory_panel_light", "create:block/factory_gauge/bulb_light", Dir::Up),
    ("factory_panel_red_light", "create:block/factory_gauge/bulb_red", Dir::Up),
];

impl Feature for Gauge {
    fn name(&self) -> &'static str {
        "packages::gauge"
    }

    fn register(&self, registrar: &mut dyn Registrar, _context: &RegistrationContext) {
        let types = registrar.block_entity_type("factory_panel").blocks(&["factory_gauge"]).build();
        let attached = registrar.block_entity_part(&types, GaugeEntity);
        debug_assert!(attached.is_ok(), "the gauge part attaches once: {attached:?}");
        let key = registrar.item_key(panel::GAUGE);
        registrar.item_part(key, GaugeItem);
        screen::register(registrar);
    }

    fn level_tick(&self, host: &mut dyn ServerHost, level: LevelRef) {
        let now = level.game_time(&*host).unwrap_or(0);
        let dim = level.dimension_id().to_owned();
        // Removed block entities: their connections go (`remove` has no level; the queue is
        // drained by the first level tick, which is the overworld's for the others' too: the
        // positions are looked up in every level it names).
        let removed: Vec<_> = std::mem::take(&mut *REMOVED.lock().unwrap());
        for (_, pos, data) in removed {
            if behaviour::is_gauge(&*host, level, pos) {
                continue;
            }
            let ps = Panels::load(&data);
            // `FactoryPanelBlockEntity.destroy`: a gauge for each panel past the first.
            let extra = ps.active().saturating_sub(1) as u32;
            if extra > 0
                && let Some(item) = crate::processing::items::stack_of(&*host, panel::GAUGE, extra)
            {
                let c = pos.map(|v| f64::from(v) + 0.5);
                let _ = level.spawn_item(host, c[0], c[1], c[2], item, 10);
            }
            behaviour::removed(host, level, pos, ps);
        }
        support::forget_removed_links(host, level);
        let empty: Vec<[i32; 3]> = {
            let mut q = behaviour::EMPTY.lock().unwrap();
            let (mine, rest): (Vec<_>, Vec<_>) = q.drain(..).partition(|(d, _)| *d == dim);
            *q = rest;
            mine.into_iter().map(|(_, p)| p).collect()
        };
        for pos in empty {
            if behaviour::panels_at(&*host, level, pos).is_some_and(|ps| ps.active() == 0) {
                let air = host.block_state_id("minecraft:air");
                if let Some(air) = air {
                    let _ = level.set_block(host, pos, air, mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS);
                }
            }
        }
        if dim == "minecraft:overworld" {
            behaviour::settle_network_arrivals(host, now);
        }
    }

    /// `FaceAttachedHorizontalDirectionalBlock.getStateForPlacement`, then on a floor the gauge
    /// faces the other way.
    fn state_for_placement(&self, level: &dyn LevelHost, event: &mod_api::StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        if level.state_block(event.state)? != panel::GAUGE {
            return None;
        }
        let ctx = event.context;
        let horizontal = crate::placement::horizontal_looking(ctx.yaw);
        let first = if ctx.replace_clicked {
            Dir::nearest_looking(ctx.yaw, ctx.pitch)
        } else {
            face_dir(ctx.face).opposite()
        };
        let (face, mut facing) = crate::redstone::logic::lever::placement(first, horizontal);
        if face == "floor" {
            facing = facing.opposite();
        }
        let s = level.state_with_property(event.state, "face", face)?;
        let s = level.state_with_property(s, "facing", facing.name())?;
        crate::placement::with_water(level, event, Some(Some(s)))
    }

    /// Breaking one panel of several takes only that one (`FactoryPanelBlock.onDestroyedByPlayer`
    /// → `removePanel`), the one the player looks at.
    fn break_block(&self, host: &mut dyn ServerHost, event: &mut mod_api::BreakBlockEvent<'_>) -> Flow {
        let Some(player) = host.players().acting_player() else { return Flow::Continue };
        let Some(level) = player.level(&*host) else { return Flow::Continue };
        let pos = event.pos;
        let Some(ps) = behaviour::panels_at(&*host, level, pos) else { return Flow::Continue };
        if ps.active() < 2 {
            return Flow::Continue;
        }
        let o = Orientation::of(&*host, level, pos);
        let Some(slot) = looked_at_slot(&*host, player, pos, o, &ps) else { return Flow::Continue };
        event.cancelled = true;
        if behaviour::remove_panel(host, level, pos, slot) && player.is_creative(&*host) != Some(true) {
            let c = pos.map(|v| f64::from(v) + 0.5);
            if let Some(item) = crate::processing::items::stack_of(&*host, panel::GAUGE, 1) {
                let _ = level.spawn_item(host, c[0], c[1], c[2], item, 10);
            }
        }
        Flow::Cancel
    }

    /// A gauge item on a gauge adds a panel there (the server's `useItemOn`): no block is
    /// predicted beside it.
    fn client_use(&self, host: &dyn ClientHost, event: &mod_api::UseItemOnBlockEvent<'_>) -> Option<InteractionResult> {
        if event.phase != mod_api::UsePhase::Block {
            return None;
        }
        let click = event.click;
        let stack = click.stack?;
        if stack.item().id(host) != panel::GAUGE {
            return None;
        }
        let level = host.level(click.dimension.key().id())?;
        (level.block(host, click.pos)?.id(host) == panel::GAUGE).then_some(InteractionResult::Success)
    }

    fn parts(&self) -> &'static [Part] {
        PARTS
    }

    fn value_boxes(&self) -> &'static [ValueBoxes] {
        &BOXES
    }

    fn interaction_key(&self, host: &mut dyn ClientHost, event: &mut mod_api::InteractionKeyMappingTriggeredEvent) -> Flow {
        connect::interaction_key(host, event)
    }

    fn client_tick(&self, host: &mut dyn ClientHost) {
        connect::client_tick(host);
        screen::client_tick(host);
    }

    fn gui_render(&self, host: &dyn ClientHost, event: &mut mod_api::GuiRenderPostEvent<'_>) {
        connect::gui_render(host, event);
    }

    fn world_draw(&self, host: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
        connect::world_draw(host, &mut *event.draw);
    }

    fn screen_mouse_released(&self, host: &dyn ClientHost, _event: &mut mod_api::ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
        screen::mouse_released(host);
        Flow::Continue
    }

    fn screen_render(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
        screen::render(host, event);
    }

    fn screen_mouse_pressed(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        if host.mod_screen() != Some("create") || !screen::is_open() {
            return Flow::Continue;
        }
        screen::mouse_pressed(host, event)
    }

    fn screen_mouse_scrolled(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenMouseScrolledPreEvent<'_>) -> Flow {
        if host.mod_screen() != Some("create") || !screen::is_open() {
            return Flow::Continue;
        }
        screen::scrolled(host, event)
    }

    fn screen_key_pressed(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> Flow {
        if host.mod_screen() != Some("create") || !screen::is_open() {
            return Flow::Continue;
        }
        screen::key_pressed(host, event)
    }

    fn screen_char_typed(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> Flow {
        if host.mod_screen() != Some("create") || !screen::is_open() {
            return Flow::Continue;
        }
        screen::char_typed(host, event)
    }
}

/// The active panel a player's look ray meets on the gauge's plane.
fn looked_at_slot(host: &dyn Host, player: mod_api::PlayerRef, pos: [i32; 3], o: Orientation, ps: &Panels) -> Option<Slot> {
    let eye = player.entity().eye_position(host)?;
    let view = player.entity().view_vector(host)?;
    let n = o.connected().normal().map(f64::from);
    let c = panel::slot_centre(o, Slot::TopLeft);
    let c = [0, 1, 2].map(|i| c[i] + f64::from(pos[i]));
    let denom: f64 = (0..3).map(|i| view[i] * n[i]).sum();
    let local = if denom.abs() < 1e-6 {
        [0, 1, 2].map(|i| eye[i] - f64::from(pos[i]))
    } else {
        let t: f64 = (0..3).map(|i| (c[i] - eye[i]) * n[i]).sum::<f64>() / denom;
        [0, 1, 2].map(|i| eye[i] + view[i] * t - f64::from(pos[i]))
    };
    let slot = panel::targeted_slot(o, local);
    ps.get(slot).active.then_some(slot)
}

fn face_dir(d: mod_api::Direction) -> Dir {
    match d {
        mod_api::Direction::Down => Dir::Down,
        mod_api::Direction::Up => Dir::Up,
        mod_api::Direction::North => Dir::North,
        mod_api::Direction::South => Dir::South,
        mod_api::Direction::West => Dir::West,
        mod_api::Direction::East => Dir::East,
    }
}
