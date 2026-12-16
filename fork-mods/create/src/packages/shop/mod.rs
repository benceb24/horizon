//! Table cloth shops and the postbox. Package L6 of the Create-95 plan.
//!
//! - [`cloth`]: table cloths, the items on them, shops and their price tags.
//! - [`list`]: shopping lists, a shop's click and the stock keeper's payment.
//! - [`postbox`]: the postbox (a package port aimed at a train station).
//! - [`mail`]: the station's ports (`GlobalPackagePort`), trains trading packages with them, and
//!   the schedule's deliver and fetch instructions.
//! - [`render`]: the cloths' items and price tags, the postbox flag.

pub mod cloth;
pub mod list;
pub mod mail;
pub mod overlay;
pub mod postbox;
pub mod render;

use std::sync::OnceLock;

use mod_api::{
    BlockEntityPart, BlockEntitySubmitEvent, BlockEntityUpdateTagEvent, BlockPart, ClientHost, Compound, Flow, Hand, Host,
    HostSide, InteractionResult, ItemPart, LevelRef, OnBlockPlacedByEvent, PayloadCodec, PayloadId, Registrar,
    RegistrationContext, ServerHost, Text, ToServer, TooltipEvent, UseItemEvent, UseOnEvent,
};

use crate::features::{Feature, Part, ValueBoxes};
use crate::kinetics::geometry::Dir;
use crate::logistics::value_box::{self, Kind};

pub struct Shop;

pub static FEATURE: Shop = Shop;

/// `PackagePortPlacementPacket`'s first half for a postbox: the station the player clicked.
#[derive(Debug, Clone, PayloadCodec)]
pub struct PickStation {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

static PICK: OnceLock<ToServer<PickStation>> = OnceLock::new();
/// The cloths' item keys (drops have no host to name items).
static CLOTH_KEYS: OnceLock<Vec<mod_api::ItemKey>> = OnceLock::new();

// --- Table cloths. ---

struct ClothEntity;

#[mod_api::horizon_part]
impl BlockPart for ClothEntity {
    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut mod_api::UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        if click.hand != Hand::Main {
            return None;
        }
        let level = host.level(click.dimension.key().id())?;
        cloth::use_item_on(host, level, click)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for ClothEntity {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut mod_api::BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    /// `lazyTick` (every 10 ticks): `sideOccluded`, sent to clients when it changes.
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut mod_api::BlockEntityTickEvent<'_>) {
        let Some(level) = host.level(host.dimension()) else { return };
        let pos = event.pos;
        let time = level.game_time(&*host).unwrap_or(0);
        let lazy = (time + i64::from(pos[0] ^ pos[1] ^ pos[2])).rem_euclid(10) == 0;
        if lazy && cloth::lazy_tick(&*host, level, pos, &mut event.entity.nbt) {
            crate::features::shared().kinetics.sync(level.dimension_id(), pos);
        } else {
            *event.reply = mod_api::BlockEntityTickReply::Unchanged;
        }
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        Some(event.entity.nbt.clone())
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        render::draw(host, event);
    }

    /// `createRenderBoundingBox().inflate(1)`.
    fn block_entity_render_bounding_box(&self, _host: &dyn ClientHost, event: &mut mod_api::BlockEntityRenderBoundingBoxEvent<'_>) {
        for i in 0..3 {
            event.bounds[i] = event.bounds[i].min(-1.0);
            event.bounds[i + 3] = event.bounds[i + 3].max(2.0);
        }
    }
}

/// `TableClothBlockItem`: a shop cloth's placement and tooltip.
struct ClothItem;

#[mod_api::horizon_part]
impl ItemPart for ClothItem {
    /// `TableClothBlock.setPlacedBy`.
    fn on_block_placed_by(&self, host: &mut dyn ServerHost, event: &mut OnBlockPlacedByEvent<'_>) {
        let Some(player) = event.placer.and_then(|p| host.player(p.uuid())) else { return };
        let Some(level) = player.level(&*host) else { return };
        if let Some(c) = cloth::placed(host, level, event.pos, player, event.stack) {
            cloth::apply_placed(host, level, event.pos, c);
        }
    }

    /// `appendHoverText`: "Shop configured" and the order.
    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        let Some(r) = crate::packages::network::order::AutoRequest::read(host, event.stack) else { return };
        event.lines.push((crate::ui::colored(crate::ui::lang("table_cloth.shop_configured"), 0xFFAA00, false), u32::MAX));
        for b in &r.order.stacks {
            let name = b.stack.display_name(host).unwrap_or_else(|| Text::literal(b.stack.item().id(host)));
            event.lines.push((crate::ui::colored(name.append(Text::literal(format!(" x{}", b.count))), 0xAAAAAA, false), u32::MAX));
        }
    }
}

/// `ShoppingListItem`.
struct ListItem;

#[mod_api::horizon_part]
impl ItemPart for ListItem {
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        if event.hand != Hand::Main {
            return None;
        }
        match host {
            HostSide::Client(h) => crate::wrench::sneaking(&*h, h.local_player()?.entity().id() as i32).then_some(InteractionResult::Success),
            HostSide::Server(h) => {
                let player = h.player(event.player)?;
                if !crate::wrench::sneaking(&*h, player.entity().id() as i32) {
                    return None;
                }
                list::discard(h, player);
                Some(InteractionResult::Success)
            }
        }
    }

    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        if event.hand != Hand::Main {
            return None;
        }
        match host {
            HostSide::Client(h) => crate::wrench::sneaking(&*h, event.player_entity_id).then_some(InteractionResult::Success),
            HostSide::Server(h) => {
                if !crate::wrench::sneaking(&*h, event.player_entity_id) {
                    return None;
                }
                let player = h.player(event.player)?;
                list::discard(h, player);
                Some(InteractionResult::Success)
            }
        }
    }

    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        list::tooltip(host, event.stack, event.lines);
    }
}

/// The postbox's item: the station picked before goes into the new postbox.
struct PostboxItem;

#[mod_api::horizon_part]
impl ItemPart for PostboxItem {
    fn on_block_placed_by(&self, host: &mut dyn ServerHost, event: &mut OnBlockPlacedByEvent<'_>) {
        let Some(player) = event.placer.and_then(|p| host.player(p.uuid())) else { return };
        postbox::placed(host, event.pos, player);
        if let Some(level) = player.level(&*host) {
            postbox::apply_placed(host, level);
        }
    }
}

// --- The price tag's value box (`TableClothFilterSlot`). ---

fn price_slot(host: &dyn Host, level: LevelRef, pos: [i32; 3], _which: u8, _side: Dir) -> value_box::Offset {
    let (c, data) = cloth::load(host, level, pos)?;
    // `isActive`: only a shop has a price tag.
    if !c.is_shop() {
        return None;
    }
    let occluded = cloth::side_occluded_of(host, level, pos, c.facing_dir(), &data);
    Some(cloth::price_slot(&c, occluded))
}

/// `createBoard`: one row, up to 100, milestones every 10.
fn price_board(_host: &dyn Host, _found: value_box::Found, _nbt: Option<&Compound>) -> value_box::Board {
    value_box::Board {
        title: "create.table_cloth.price_per_order",
        rows: vec!["create.table_cloth.amount".into()],
        max: 100,
        milestone: 10,
        options: &[],
        icons: [0.0, 0.0],
    }
}

const fn price_box(block: &'static str) -> ValueBoxes {
    ValueBoxes { block, kinds: &[Kind::Filter], slot: price_slot, board: price_board }
}

static VALUE_BOXES: [ValueBoxes; 19] = [
    price_box(cloth::BLOCKS[0]),
    price_box(cloth::BLOCKS[1]),
    price_box(cloth::BLOCKS[2]),
    price_box(cloth::BLOCKS[3]),
    price_box(cloth::BLOCKS[4]),
    price_box(cloth::BLOCKS[5]),
    price_box(cloth::BLOCKS[6]),
    price_box(cloth::BLOCKS[7]),
    price_box(cloth::BLOCKS[8]),
    price_box(cloth::BLOCKS[9]),
    price_box(cloth::BLOCKS[10]),
    price_box(cloth::BLOCKS[11]),
    price_box(cloth::BLOCKS[12]),
    price_box(cloth::BLOCKS[13]),
    price_box(cloth::BLOCKS[14]),
    price_box(cloth::BLOCKS[15]),
    price_box(cloth::BLOCKS[16]),
    price_box(cloth::BLOCKS[17]),
    price_box(cloth::BLOCKS[18]),
];

/// Whether `player` may use a cloth's price tag (`targetsPriceTag`'s `mayInteract`): the
/// value box code asks before taking the click.
pub fn may_use_price_tag(host: &dyn Host, level: LevelRef, pos: [i32; 3], player: u128) -> bool {
    cloth::load(host, level, pos).is_none_or(|(c, _)| cloth::may_set_price(&c, player))
}

/// A shopping list handed to a stock keeper (a seated mob or a blaze burner) for the ticker at
/// `ticker`: the trade, server side. True when the held item was a list.
pub fn keeper_clicked(host: &mut dyn ServerHost, player: mod_api::PlayerRef, level: LevelRef, ticker: [i32; 3]) -> bool {
    let living = mod_api::LivingRef::new(player.entity());
    let Some(held) = living.hand_item(&*host, Hand::Main) else { return false };
    if !list::is_list(&*host, &held) {
        return false;
    }
    list::pay(host, player, level, ticker, &held);
    true
}

// --- Picking a station with a postbox (`PackagePortTargetSelectionHandler.onUse`). ---

fn holds_postbox(host: &dyn ClientHost) -> bool {
    host.local_player()
        .and_then(|p| mod_api::LivingRef::new(p.entity()).hand_item(host, Hand::Main))
        .is_some_and(|s| postbox::is_postbox_id(&s.item().id(host)))
}

impl Feature for Shop {
    fn name(&self) -> &'static str {
        "packages::shop"
    }

    fn client_tick(&self, host: &mut dyn ClientHost) {
        overlay::client_tick(host);
    }

    fn gui_render(&self, host: &dyn ClientHost, event: &mut mod_api::GuiRenderPostEvent<'_>) {
        overlay::render(host, event);
    }

    fn register(&self, registrar: &mut dyn Registrar, _context: &RegistrationContext) {
        let cloth_paths: Vec<&str> = cloth::BLOCKS.iter().map(|b| b.trim_start_matches("create:")).collect();
        let cloths = registrar.block_entity_type("table_cloth").blocks(&cloth_paths).build();
        let attached = registrar.block_entity_part(&cloths, ClothEntity);
        debug_assert!(attached.is_ok(), "the table cloth part attaches once: {attached:?}");
        let mut keys = Vec::new();
        for b in cloth::BLOCKS {
            let key = registrar.item_key(b);
            registrar.item_part(key, ClothItem);
            keys.push(key);
        }
        let _ = CLOTH_KEYS.set(keys);
        let key = registrar.item_key(list::ITEM);
        registrar.item_part(key, ListItem);

        let paths = postbox::paths();
        let path_refs: Vec<&str> = paths.iter().map(String::as_str).collect();
        let boxes = registrar.block_entity_type(postbox::BE_TYPE).blocks(&path_refs).build();
        let attached = registrar.block_entity_part(&boxes, postbox::PostboxEntity);
        debug_assert!(attached.is_ok(), "the postbox part attaches once: {attached:?}");
        let all: Vec<usize> = (0..crate::packages::conveyor::port::SLOTS).collect();
        for p in &paths {
            let id = format!("create:{p}");
            let block = registrar.block_key(&id);
            registrar.block_container(
                &block,
                mod_api::ModContainer {
                    slots: crate::packages::conveyor::port::SLOTS,
                    faces: std::array::from_fn(|_| all.clone()),
                    inputs: all.clone(),
                    outputs: all.clone(),
                    menu: Some(crate::packages::conveyor::port::MENU.into()),
                },
            );
            registrar.block_capability_before_game(&mod_api::ITEMS, &block, |_, at, _, _| {
                Some(Box::new(crate::packages::conveyor::port::PortItems { level: at.level, pos: at.pos })
                    as Box<dyn mod_api::ResourceHandler<mod_api::ItemResource>>)
            });
            let item = registrar.item_key(&id);
            registrar.item_part(item, PostboxItem);
        }

        let mut payloads = registrar.payload_handlers();
        let mut view = payloads.registrar("1");
        let t = view.play_to_server_typed::<PickStation>(PayloadId("create:postbox_pick_station".into()), |p, cx| {
            let player = cx.player().map_err(|e| format!("{e:?}"))?;
            let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
            let station = [p.x, p.y, p.z];
            let near = player.entity().position(&*host).is_some_and(|at| {
                (0..3).map(|i| (at[i] - (f64::from(station[i]) + 0.5)).powi(2)).sum::<f64>() < 16.0 * 16.0
            });
            let level = player.level(&*host);
            if near && level.is_some_and(|l| mail::station_id(&*host, l, station).is_some()) {
                postbox::pick(player, station);
            }
            Ok(())
        });
        let _ = PICK.set(t);
    }

    fn component_types(&self, types: &mut Vec<String>) {
        types.extend(list::COMPONENTS.iter().map(|s| s.to_string()));
    }

    fn level_tick(&self, host: &mut dyn ServerHost, level: LevelRef) {
        postbox::apply_placed(host, level);
        postbox::level_tick(host, level);
        mail::level_tick(host, level);
    }

    /// `destroy`: the items on a cloth drop when a player breaks it.
    fn break_block(&self, host: &mut dyn ServerHost, event: &mut mod_api::BreakBlockEvent<'_>) -> Flow {
        let pos = event.pos;
        let Some(level) = host.players().acting_player().and_then(|p| p.level(&*host)) else { return Flow::Continue };
        if cloth::is_cloth(&*host, level, pos)
        {
            cloth::drop_items(host, level, pos);
        }
        Flow::Continue
    }

    /// `getDrops`: a shop cloth keeps its request data.
    fn block_drops(&self, level: &dyn mod_api::LevelHost, event: &mut mod_api::BlockDropsEvent<'_>) -> Flow {
        let Some(id) = level.state_block(event.state) else { return Flow::Continue };
        if !cloth::is_cloth_id(&id) {
            return Flow::Continue;
        }
        let Some(entity) = event.block_entity else { return Flow::Continue };
        let Some(data) = level.block_entity_data(entity) else { return Flow::Continue };
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let Some(tag) = cloth::drop_components(&data, pos) else { return Flow::Continue };
        let keys = CLOTH_KEYS.get().cloned().unwrap_or_default();
        for d in event.drops.iter_mut() {
            if keys.contains(&d.stack.item()) {
                crate::packages::network::order::set_component(&mut d.stack, crate::packages::network::order::AUTO_REQUEST_DATA, Some(tag.clone()));
            }
        }
        Flow::Continue
    }

    fn interaction_key(&self, host: &mut dyn ClientHost, event: &mut mod_api::InteractionKeyMappingTriggeredEvent) -> Flow {
        if event.key != mod_api::InteractionKey::Use || event.hand != Hand::Main || !holds_postbox(host) {
            return Flow::Continue;
        }
        let Some(mod_api::CrosshairTarget::Block { pos, .. }) = host.crosshair_target() else { return Flow::Continue };
        let pos = [pos.x, pos.y, pos.z];
        let Some(level) = host.level(host.dimension()) else { return Flow::Continue };
        if level.block(&*host, pos).map(|b| b.id(&*host)).as_deref() != Some(crate::trains::station::station::BLOCK) {
            return Flow::Continue;
        }
        if let Some(t) = PICK.get() {
            let _ = t.send(host, &PickStation { x: pos[0], y: pos[1], z: pos[2] });
        }
        let _ = host.show_action_bar(crate::ui::colored(crate::ui::lang("package_port.valid"), 0x9EDE73, false));
        Flow::Cancel
    }

    /// Clicks on a cloth are the cloth's (no block item placed on it), except from below.
    fn client_use(&self, host: &dyn ClientHost, event: &mod_api::UseItemOnBlockEvent<'_>) -> Option<InteractionResult> {
        if event.phase != mod_api::UsePhase::Block {
            return None;
        }
        let click = event.click;
        let level = host.level(click.dimension.key().id())?;
        let id = level.block(host, click.pos)?.id(host);
        if !cloth::is_cloth_id(&id) || click.hit.face == [0, -1, 0] || click.hand != Hand::Main {
            return None;
        }
        let sneaking = crate::wrench::sneaking(host, click.player_entity_id);
        let held_cloth = click.stack.is_some_and(|s| cloth::is_cloth_id(&s.item().id(host)));
        if held_cloth {
            return (!sneaking).then_some(InteractionResult::Success);
        }
        let has_be = host
            .block_entity(level, click.pos)
            .and_then(|e| e.data(host))
            .is_some_and(|d| cloth::Cloth::load(host, &d).has_be());
        if (sneaking || click.stack.is_none()) && !has_be {
            return None;
        }
        Some(InteractionResult::Success)
    }

    fn parts(&self) -> &'static [Part] {
        render::PARTS
    }

    fn value_boxes(&self) -> &'static [ValueBoxes] {
        &VALUE_BOXES
    }
}

