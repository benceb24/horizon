//! The stock ticker and its ordering screen. Package L4 of the Create-95 plan.
//!
//! - [`entity`]: the block entity (network, address, categories, payments) and the server's
//!   rules: who keeps the stock, clicks, orders, the lock, the categories.
//! - [`net`]: the packets between the screens and the server.
//! - [`request`]: the stock keeper's request screen; [`category`]: the category screen.
//!
//! A click on a mob seated beside a ticker (`StockTickerInteractionHandler`), or on a blaze
//! burner beside one, opens the request screen; a click on the ticker itself opens the category
//! screen when a keeper is there.

pub mod category;
pub mod craft;
pub mod entity;
pub mod net;
pub mod request;

use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockEntityTicksEvent, BlockEntityUpdateTagEvent, BlockPart, BlockState,
    ClientHost, Compound, Flow, Host, HostSide, InteractionResult, LevelHost, Registrar, RegistrationContext,
    ServerHost, UsePhase,
};

use crate::features::Feature;
use crate::packages::network::link_item;

pub struct Ticker;

pub static FEATURE: Ticker = Ticker;

struct TickerEntity;

/// Whether a held stack passes the click on to its item (`LogisticallyLinkedBlockItem`).
fn passes(host: &dyn Host, stack: Option<&mod_api::ItemStack>) -> bool {
    link_item::holds_link_item(host, stack)
}

#[mod_api::horizon_part]
impl BlockPart for TickerEntity {
    /// `StockTickerBlock.useItemOn` (vanilla also comes here with an empty hand).
    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut mod_api::UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        if passes(&*host, click.stack) {
            return None;
        }
        let level = host.level(click.dimension.key().id())?;
        let player = host.player(click.player)?;
        entity::use_block(host, player, level, click.pos);
        Some(InteractionResult::Success)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for TickerEntity {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        if !entity::tick(&*host, event.pos, &mut event.entity.nbt) {
            *event.reply = mod_api::BlockEntityTickReply::Unchanged;
        }
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let mut tag = Compound::new();
        for k in entity::SYNCED {
            if let Some(v) = event.entity.nbt.get(&(*k).into()) {
                tag.insert((*k).into(), v.clone());
            }
        }
        Some(tag)
    }

    /// `destroy`: payments and category filters drop.
    fn pre_remove_side_effects(&self, _level: &mut dyn mod_api::LevelRandomHost, event: &mut mod_api::PreRemoveSideEffectsEvent<'_>) {
        event.drops.extend(entity::drops(&event.entity.nbt));
    }
}

/// `StockTickerInteractionHandler.interactWithLogisticsManager`: who was clicked, and the
/// ticker they keep.
fn keeper_ticker_server(host: &dyn ServerHost, dimension: &str, entity_id: i32) -> Option<([i32; 3], mod_api::LevelRef)> {
    let level = host.level(dimension)?;
    let e = host.entity(u32::try_from(entity_id).ok()?)?;
    let root = e.root_vehicle(host)?;
    let seated = root != e && entity::is_seat_entity(host, root);
    entity::ticker_of_keeper(host, level, e, seated).map(|p| (p, level))
}

fn keeper_ticker_client(host: &dyn ClientHost, entity_id: i32) -> Option<[i32; 3]> {
    let level = host.local_player().and_then(|p| p.level(host))?;
    let e = host.entity(u32::try_from(entity_id).ok()?)?;
    let vehicle = e.vehicle(host)?;
    let seated = vehicle.kind(host).is_some_and(|k| k.id(host) == "minecraft:interaction");
    entity::ticker_of_keeper(host, level, e, seated)
}

impl Feature for Ticker {
    fn name(&self) -> &'static str {
        "packages::ticker"
    }

    fn register(&self, registrar: &mut dyn Registrar, _context: &RegistrationContext) {
        let tickers = registrar.block_entity_type("stock_ticker").blocks(&["stock_ticker"]).build();
        let attached = registrar.block_entity_part(&tickers, TickerEntity);
        debug_assert!(attached.is_ok(), "the stock ticker part attaches once: {attached:?}");
        let key = registrar.item_key(entity::TICKER);
        registrar.item_part(key, link_item::LinkItem);
        net::register(registrar);
    }

    /// `StockTickerBlock.getStateForPlacement`: facing the player, the other way when sneaking.
    fn state_for_placement(&self, level: &dyn LevelHost, event: &mod_api::StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        if level.state_block(event.state)? != entity::TICKER {
            return None;
        }
        let ctx = event.context;
        let facing = crate::placement::horizontal_looking(ctx.yaw).opposite();
        let facing = if ctx.sneaking { facing.opposite() } else { facing };
        Some(level.state_with_property(event.state, "facing", facing.name()))
    }

    fn entity_interact(&self, host: HostSide, event: &mut mod_api::EntityInteractEvent<'_>) -> Option<InteractionResult> {
        if event.hand != mod_api::Hand::Main {
            return None;
        }
        match host {
            HostSide::Server(h) => {
                let player = h.players().acting_player()?;
                if player.entity().spectator(&*h).unwrap_or(false) {
                    return None;
                }
                let (pos, level) = keeper_ticker_server(&*h, event.dimension, event.entity)?;
                // `interactWithShop`: a shopping list in hand pays and orders.
                if crate::packages::shop::keeper_clicked(h, player, level, pos) {
                    return Some(InteractionResult::Success);
                }
                entity::open_request(h, player, level, pos).then_some(InteractionResult::Success)
            }
            HostSide::Client(h) => keeper_ticker_client(&*h, event.entity).map(|_| InteractionResult::Success),
        }
    }

    /// `BlazeBurnerBlock.useItemOn`: a burner beside a ticker is its keeper; a click on it opens
    /// the request screen (goggles still go on a burner without them).
    fn right_click_block(&self, host: HostSide, event: &mut mod_api::RightClickBlockEvent<'_>) -> Flow {
        let HostSide::Server(h) = host else { return Flow::Continue };
        let click = event.click;
        let Some(level) = h.level(click.dimension.key().id()) else { return Flow::Continue };
        let Some(ticker) = blaze_ticker(&*h, level, click.pos, click.stack) else { return Flow::Continue };
        let Some(player) = h.player(click.player) else { return Flow::Continue };
        if !crate::packages::shop::keeper_clicked(h, player, level, ticker) {
            entity::open_request(h, player, level, ticker);
        }
        *event.cancellation_result = InteractionResult::Success;
        Flow::Cancel
    }

    fn client_use(&self, host: &dyn ClientHost, event: &mod_api::UseItemOnBlockEvent<'_>) -> Option<InteractionResult> {
        if event.phase != UsePhase::Block {
            return None;
        }
        let click = event.click;
        let level = host.level(click.dimension.key().id())?;
        let id = level.block(host, click.pos)?.id(host);
        if id == entity::TICKER {
            return (!passes(host, click.stack)).then_some(InteractionResult::Success);
        }
        blaze_ticker(host, level, click.pos, click.stack).map(|_| InteractionResult::Success)
    }

    fn client_tick(&self, host: &mut dyn ClientHost) {
        let inbox: Vec<net::FromTicker> = std::mem::take(&mut *net::INBOX.lock().unwrap());
        for m in inbox {
            match m {
                net::FromTicker::OpenRequest { pos, admin, locked, keeper, blaze } => request::open(host, pos, admin, locked, keeper, blaze),
                net::FromTicker::Stock { pos, last, links, items } => request::receive(host, pos, last, links, &items),
                net::FromTicker::OpenCategories(pos) => category::open(host, pos),
            }
        }
        request::client_tick(host);
        category::client_tick(host);
        net::flush(host);
    }

    fn screen_render(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
        request::render(host, event);
        category::render(host, event);
    }

    fn screen_mouse_pressed(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        if host.mod_screen() != Some("create") {
            return Flow::Continue;
        }
        if request::is_open() {
            return request::mouse_pressed(host, event);
        }
        if category::is_open() {
            return category::mouse_pressed(host, event);
        }
        Flow::Continue
    }

    fn screen_mouse_released(&self, host: &dyn ClientHost, _event: &mut mod_api::ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
        category::mouse_released(host);
        Flow::Continue
    }

    fn screen_mouse_scrolled(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenMouseScrolledPreEvent<'_>) -> Flow {
        if host.mod_screen() != Some("create") {
            return Flow::Continue;
        }
        if request::is_open() {
            return request::scrolled(host, event);
        }
        if category::is_open() {
            return category::scrolled(host, event);
        }
        Flow::Continue
    }

    fn screen_key_pressed(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> Flow {
        if host.mod_screen() != Some("create") {
            return Flow::Continue;
        }
        if request::is_open() {
            return request::key_pressed(host, event);
        }
        if category::is_open() {
            return category::key_pressed(host, event);
        }
        Flow::Continue
    }

    fn screen_char_typed(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> Flow {
        if host.mod_screen() != Some("create") {
            return Flow::Continue;
        }
        if request::is_open() {
            return request::char_typed(host, event);
        }
        if category::is_open() {
            return category::char_typed(host, event);
        }
        Flow::Continue
    }
}

/// A lit blaze burner beside a ticker (its `stockKeeper`), unless goggles are being put on it.
fn blaze_ticker(host: &dyn Host, level: mod_api::LevelRef, pos: [i32; 3], stack: Option<&mod_api::ItemStack>) -> Option<[i32; 3]> {
    if !level.block(host, pos).is_some_and(|b| b.id(host) == "create:blaze_burner") {
        return None;
    }
    let lit = level.block_property(host, pos, "blaze").is_some_and(|h| h != "none");
    // An empty burner has no block entity, so no `stockKeeper`.
    if !lit || stack.is_some_and(|s| s.item().id(host) == "create:goggles") {
        return None;
    }
    entity::ticker_beside(host, level, pos)
}
