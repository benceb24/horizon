//! The stock ticker's block entity and its server rules (`StockTickerBlock`,
//! `StockTickerBlockEntity`, `StockCheckingBlockEntity`, `StockTickerInteractionHandler`).
//!
//! Block entity data, Create's keys: `Freq` (the network, `LogisticallyLinkedBehaviour`),
//! `PreviousAddress`, `ReceivedPayments` (an `ItemStackHandler` of 27), `Categories` (filter
//! items, `NBTHelper.writeItemList`), `HiddenCategories` (`[{Id, Indices}]`, per player).

use mod_api::{Compound, Host, ItemStack, LevelRef, LivingRef, PlayerRef, ServerHost, Tag};

use crate::packages::boxes::package;
use crate::packages::network::{self, link, logistics};

pub const TICKER: &str = "create:stock_ticker";
/// `AllBlockEntityTypes.STOCK_TICKER`.
pub const BE_TYPE: &str = "create:stock_ticker";
const BLAZE_BURNER: &str = "create:blaze_burner";

pub const PREVIOUS_ADDRESS: &str = "PreviousAddress";
pub const RECEIVED_PAYMENTS: &str = "ReceivedPayments";
pub const CATEGORIES: &str = "Categories";
pub const HIDDEN_CATEGORIES: &str = "HiddenCategories";
/// `receivedPayments`: `new SmartInventory(27, this, 64, false)`.
const PAYMENT_SLOTS: i32 = 27;

/// What clients get (`write(clientPacket)`; `ActiveLinks` travels with the stock instead).
pub const SYNCED: &[&str] = &[link::FREQ, PREVIOUS_ADDRESS, RECEIVED_PAYMENTS, CATEGORIES, HIDDEN_CATEGORIES];

/// `FilterItem`s: the only items a category may hold.
pub const FILTER_ITEMS: &[&str] = &["create:filter", "create:attribute_filter", "create:package_filter"];

pub fn is_filter_item(host: &dyn Host, stack: &ItemStack) -> bool {
    FILTER_ITEMS.contains(&stack.item().id(host).as_str())
}

pub fn is_ticker(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    level.block(host, pos).is_some_and(|b| b.id(host) == TICKER)
}

/// A ticker's saved settings.
#[derive(Clone, Debug, Default)]
pub struct Ticker {
    pub freq: Option<u128>,
    pub previous_address: String,
    /// `ReceivedPayments`, kept as saved (only shops fill it).
    pub payments: Vec<Compound>,
    /// Each category's filter stack, saved form (`{}` for an empty one).
    pub categories: Vec<Compound>,
    /// Player UUID → hidden category indices (`-1` is "Unsorted").
    pub hidden: Vec<(u128, Vec<i32>)>,
}

fn string(c: &Compound, k: &str) -> String {
    match c.get(&k.into()) {
        Some(Tag::String(s)) => s.to_string_lossy(),
        _ => String::new(),
    }
}

fn saved_id(c: &Compound) -> String {
    string(c, "id")
}

impl Ticker {
    pub fn load(c: &Compound) -> Ticker {
        let payments = match c.get(&RECEIVED_PAYMENTS.into()) {
            Some(Tag::Compound(inv)) => match inv.get(&"Items".into()) {
                Some(Tag::List(l)) => l
                    .iter()
                    .filter_map(|t| match t {
                        Tag::Compound(c) => Some(c.clone()),
                        _ => None,
                    })
                    .collect(),
                _ => Vec::new(),
            },
            _ => Vec::new(),
        };
        // `read`: categories that hold something other than a filter are dropped.
        let categories = match c.get(&CATEGORIES.into()) {
            Some(Tag::List(l)) => l
                .iter()
                .filter_map(|t| match t {
                    Tag::Compound(c) => Some(c.clone()),
                    _ => None,
                })
                .filter(|c| c.is_empty() || FILTER_ITEMS.contains(&saved_id(c).as_str()))
                .collect(),
            _ => Vec::new(),
        };
        let hidden = match c.get(&HIDDEN_CATEGORIES.into()) {
            Some(Tag::List(l)) => l
                .iter()
                .filter_map(|t| {
                    let Tag::Compound(e) = t else { return None };
                    let id = logistics::uuid_of(e.get(&"Id".into()))?;
                    let indices = match e.get(&"Indices".into()) {
                        Some(Tag::IntArray(v)) => v.clone(),
                        _ => Vec::new(),
                    };
                    Some((id, indices))
                })
                .collect(),
            _ => Vec::new(),
        };
        Ticker {
            freq: logistics::uuid_of(c.get(&link::FREQ.into())),
            previous_address: string(c, PREVIOUS_ADDRESS),
            payments,
            categories,
            hidden,
        }
    }

    pub fn save(&self, c: &mut Compound) {
        if let Some(f) = self.freq {
            c.insert(link::FREQ.into(), logistics::uuid_tag(f));
        }
        c.insert(PREVIOUS_ADDRESS.into(), Tag::String(self.previous_address.as_str().into()));
        let mut inv = Compound::new();
        inv.insert("Items".into(), Tag::List(self.payments.iter().cloned().map(Tag::Compound).collect()));
        inv.insert("Size".into(), Tag::Int(PAYMENT_SLOTS));
        c.insert(RECEIVED_PAYMENTS.into(), Tag::Compound(inv));
        c.insert(CATEGORIES.into(), Tag::List(self.categories.iter().cloned().map(Tag::Compound).collect()));
        let hidden = self
            .hidden
            .iter()
            .map(|(id, indices)| {
                let mut e = Compound::new();
                e.insert("Id".into(), logistics::uuid_tag(*id));
                e.insert("Indices".into(), Tag::IntArray(indices.clone()));
                Tag::Compound(e)
            })
            .collect();
        c.insert(HIDDEN_CATEGORIES.into(), Tag::List(hidden));
    }

    pub fn hidden_of(&self, player: u128) -> Vec<i32> {
        self.hidden.iter().find(|(p, _)| *p == player).map(|(_, v)| v.clone()).unwrap_or_default()
    }
}

/// Loads the ticker at `pos`, runs `f`, writes it back and tells clients.
pub fn with<R>(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], f: impl FnOnce(&mut dyn ServerHost, &mut Ticker) -> R) -> Option<R> {
    if !is_ticker(&*host, level, pos) {
        return None;
    }
    let e = host.block_entity(level, pos)?;
    let mut data = e.data(&*host)?;
    let mut t = Ticker::load(&data);
    let out = f(host, &mut t);
    t.save(&mut data);
    let _ = e.replace_data(host, data);
    crate::features::shared().kinetics.sync(level.dimension_id(), pos);
    Some(out)
}

pub fn load(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<Ticker> {
    if !is_ticker(host, level, pos) {
        return None;
    }
    Some(Ticker::load(&host.block_entity(level, pos)?.data(host)?))
}

/// The block entity's tick: a ticker without a network (set by command) starts one, as the
/// behaviour's constructor does (`freqId = UUID.randomUUID()`).
pub fn tick(host: &dyn Host, pos: [i32; 3], nbt: &mut Compound) -> bool {
    if logistics::uuid_of(nbt.get(&link::FREQ.into())).is_some() {
        return false;
    }
    let now = host.level("minecraft:overworld").and_then(|l| l.game_time(host)).unwrap_or(0) as u64;
    let id = logistics::random_uuid(now ^ ((pos[0] as u64) << 32) ^ (pos[2] as u64) ^ ((pos[1] as u64) << 16) ^ 0x5717);
    nbt.insert(link::FREQ.into(), logistics::uuid_tag(id));
    true
}

/// `destroy`: the payments and the category filters drop.
pub fn drops(nbt: &Compound) -> Vec<ItemStack> {
    let t = Ticker::load(nbt);
    let mut out = Vec::new();
    for p in &t.payments {
        if let Some(s) = package::load_known(Some(&Tag::Compound(p.clone()))) {
            out.push(s);
        }
    }
    for c in &t.categories {
        if !c.is_empty()
            && let Some(s) = package::load_known(Some(&Tag::Compound(c.clone())))
        {
            out.push(s);
        }
    }
    out
}

// --- The keeper. ---

fn horizontal() -> [[i32; 3]; 4] {
    [[0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]]
}

fn add(a: [i32; 3], b: [i32; 3]) -> [i32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// A lit blaze burner (one with a block entity: `HEATER`).
fn is_heater(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    level.block(host, pos).is_some_and(|b| b.id(host) == BLAZE_BURNER)
        && level.block_property(host, pos, "blaze").is_some_and(|h| h != "none")
}

/// Who keeps the ticker's stock (`isKeeperPresent`, and the screen's `stockKeeper` / `blaze`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Keeper {
    /// A living entity in a seat beside it (or beside and one below).
    Mob(mod_api::EntityRef),
    /// A lit blaze burner beside it.
    Blaze([i32; 3]),
}

/// `isKeeperPresent`: a seat beside the ticker (or beside the block below it) with someone in
/// it, or a lit blaze burner beside it.
pub fn keeper(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<Keeper> {
    for y in [0, 1] {
        for side in horizontal() {
            let seat = add([pos[0], pos[1] - y, pos[2]], side);
            if let Some(sitter) = crate::contraptions::seats::seat::sitter_at(host, level, seat) {
                return Some(Keeper::Mob(sitter));
            }
            if y == 0 && is_heater(host, level, seat) {
                return Some(Keeper::Blaze(seat));
            }
        }
    }
    None
}

/// `getStockTickerPosition`: the one ticker beside a seated living entity (or one up), None
/// for none or for two.
pub fn ticker_of_keeper(host: &dyn Host, level: LevelRef, entity: mod_api::EntityRef, root_is_seat: bool) -> Option<[i32; 3]> {
    if !root_is_seat {
        return None;
    }
    let kind = entity.kind(host)?.id(host);
    if kind == "minecraft:interaction" || kind == "minecraft:player" || kind == "create:package" {
        return None;
    }
    let at = entity.position(host)?;
    let pos = at.map(|v| v.floor() as i32);
    let mut found = None;
    let mut stations = 0;
    for side in horizontal() {
        for y in [0, 1] {
            let p = add(add(pos, side), [0, y, 0]);
            if is_ticker(host, level, p) {
                found = Some(p);
                stations += 1;
            }
        }
    }
    if stations == 1 { found } else { None }
}

/// Whether `e` is a seat entity (C1's interaction entity tagged `create.seat`).
pub fn is_seat_entity(host: &dyn Host, e: mod_api::EntityRef) -> bool {
    e.kind(host).is_some_and(|k| k.id(host) == "minecraft:interaction")
        && e.tags(host).is_some_and(|t| t.iter().any(|t| t == crate::contraptions::seats::seat::TAG))
}

/// `BlazeBurnerBlockEntity.getStockTicker`: a ticker beside the burner.
pub fn ticker_beside(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<[i32; 3]> {
    horizontal().into_iter().map(|s| add(pos, s)).find(|p| is_ticker(host, level, *p))
}

// --- Clicks. ---

fn red(key: &str) -> mod_api::Text {
    crate::ui::colored(crate::ui::lang(key), 0xFF5555, false)
}

/// `StockTickerBlock.useItemOn` (a held linked item was passed on before): the payments come
/// out, else the category screen opens when a keeper is there.
pub fn use_block(host: &mut dyn ServerHost, player: PlayerRef, level: LevelRef, pos: [i32; 3]) {
    let Some(t) = load(&*host, level, pos) else { return };
    // `mayInteractMessage`.
    if let Some(f) = t.freq
        && !logistics::may_interact(&*host, f, player.uuid())
    {
        let _ = player.action_bar(host, red("logistically_linked.protected"));
        return;
    }
    if !t.payments.is_empty() {
        let mut given = Vec::new();
        for p in &t.payments {
            let mut c = p.clone();
            c.remove(&"Slot".into());
            if let Some(s) = ItemStack::from_nbt(&*host, &c) {
                given.push(s);
            }
        }
        let _ = with(host, level, pos, |_, t| t.payments.clear());
        for s in given {
            let _ = player.give_stack(host, s);
        }
        // `AllSoundEvents.playItemPickup`.
        if let Some(at) = player.entity().position(&*host) {
            let _ = level.play_sound(host, "minecraft:entity.item.pickup", at, mod_api::SoundSource::Players, 0.2, 1.0);
        }
        return;
    }
    if keeper(&*host, level, pos).is_some() {
        super::net::open_categories(host, player, pos);
    } else {
        let _ = player.action_bar(host, crate::ui::lang("stock_ticker.keeper_missing"));
    }
}

/// `interactWithLogisticsManagerAt` on the server: the request screen opens with the network's
/// stock (unless the network is locked to this player).
pub fn open_request(host: &mut dyn ServerHost, player: PlayerRef, level: LevelRef, pos: [i32; 3]) -> bool {
    let Some(t) = load(&*host, level, pos) else { return false };
    let Some(freq) = t.freq else { return true };
    let uuid = player.uuid();
    if !logistics::may_interact(&*host, freq, uuid) {
        let _ = player.action_bar(host, red("stock_keeper.locked"));
        return true;
    }
    let admin = logistics::may_administrate(&*host, freq, uuid) && logistics::is_lockable(&*host, freq);
    let locked = logistics::is_locked(&*host, freq);
    let keeper = keeper(&*host, level, pos);
    super::net::open_request(host, player, pos, admin, locked, keeper);
    send_stock(host, player, pos, freq);
    true
}

/// `getRecentSummary().divideAndSendTo(player, pos)`.
pub fn send_stock(host: &mut dyn ServerHost, player: PlayerRef, pos: [i32; 3], freq: u128) {
    let s = network::summary(host, freq, false);
    let mut stacks = s.summary.entries.clone();
    // `getStacksByCount`: most first.
    stacks.sort_by(|a, b| b.count.cmp(&a.count));
    super::net::send_stock(host, player, pos, s.contributing_links, &stacks);
}

/// `PackageOrderRequestPacket.applySettings`.
pub fn order(host: &mut dyn ServerHost, player: PlayerRef, pos: [i32; 3], order: network::Order, address: &str, encode: bool) {
    let Some(level) = player.level(&*host) else { return };
    let Some(t) = load(&*host, level, pos) else { return };
    let address: String = address.chars().take(64).collect();
    if encode {
        if !order.is_empty() {
            crate::fx::play_at_block(host, level, crate::fx::sounds::CONFIRM, pos, 1.0, 1.0);
        }
        // `RedstoneRequesterBlock.programRequester`.
        let living = LivingRef::new(player.entity());
        if let (Some(mut stack), Some(freq)) = (living.hand_item(&*host, mod_api::Hand::Main), t.freq)
            && stack.item().id(&*host) == network::requester::REQUESTER
        {
            network::requester::program(&*host, &mut stack, &order, &address, pos, level.dimension_id(), freq);
            let _ = living.set_hand_item(host, mod_api::Hand::Main, Some(stack));
        } else if let Some(mut stack) = living.hand_item(&*host, mod_api::Hand::Main)
            && crate::packages::shop::cloth::is_cloth_id(&stack.item().id(&*host))
        {
            // A shop cloth (`isShopCloth`): the order, address and ticker, no network.
            let data = network::order::AutoRequest {
                order: order.clone(),
                address: address.clone(),
                target_offset: pos,
                target_dim: level.dimension_id().to_owned(),
                valid: false,
            };
            data.write_to(&*host, &mut stack);
            let _ = living.set_hand_item(host, mod_api::Hand::Main, Some(stack));
        }
        return;
    }
    let Some(freq) = t.freq else { return };
    // `network::request` doesn't look at the stock: ask for no more than the network holds now
    // (what the screen's `revalidateOrders` did with the client's copy).
    let mut order = order;
    if !order.is_empty() {
        let stock = network::summary(host, freq, true);
        for b in &mut order.stacks {
            b.count = b.count.min(stock.summary.count_of(&b.stack));
        }
        order.stacks.retain(|b| b.count > 0);
    }
    if !order.is_empty() {
        crate::fx::play_at_block(host, level, crate::fx::sounds::STOCK_TICKER_REQUEST, pos, 1.0, 1.0);
        link::wifi(host, level, pos.map(|v| f64::from(v) + 0.5), false);
        network::request(host, freq, &order, &address, network::RequestType::Player);
        logistics::invalidate(freq);
    }
    // `StockTickerBlockEntity.broadcastPackageRequest`: the address is kept either way.
    let _ = with(host, level, pos, |_, t| t.previous_address = address);
}

/// `StockKeeperLockPacket`.
pub fn lock(host: &mut dyn ServerHost, player: PlayerRef, pos: [i32; 3], locked: bool) {
    let Some(level) = player.level(&*host) else { return };
    let Some(freq) = load(&*host, level, pos).and_then(|t| t.freq) else { return };
    if logistics::may_administrate(&*host, freq, player.uuid()) {
        logistics::set_locked(&*host, freq, locked);
    }
}

/// `StockKeeperCategoryHidingPacket`.
pub fn hide(host: &mut dyn ServerHost, player: PlayerRef, pos: [i32; 3], indices: Vec<i32>) {
    let Some(level) = player.level(&*host) else { return };
    let uuid = player.uuid();
    let _ = with(host, level, pos, |_, t| {
        t.hidden.retain(|(p, _)| *p != uuid);
        if !indices.is_empty() {
            t.hidden.push((uuid, indices));
        }
    });
}

/// A saved stack without its custom name (a category's name is the filter's).
fn unnamed(c: &Compound) -> Compound {
    let mut c = c.clone();
    c.remove(&"count".into());
    if let Some(Tag::Compound(comps)) = c.get(&"components".into()) {
        let mut comps = comps.clone();
        comps.remove(&"minecraft:custom_name".into());
        if comps.is_empty() {
            c.remove(&"components".into());
        } else {
            c.insert("components".into(), Tag::Compound(comps));
        }
    }
    c
}

/// `StockKeeperCategoryEditPacket` and `StockKeeperCategoryRefundPacket`.
///
/// Create's category menu moves the filter items between the player's inventory and the
/// category slot as container clicks and trusts the list the screen sends. The port's screen is
/// client-side, so the server does the moves here: a filter kept from the old list stays, a new
/// one is taken from the player's inventory (or the category is dropped when they don't have
/// it), and one no longer listed goes back to the player (`refund`).
pub fn edit_categories(host: &mut dyn ServerHost, player: PlayerRef, pos: [i32; 3], list: Vec<Compound>) {
    let Some(level) = player.level(&*host) else { return };
    let Some(t) = load(&*host, level, pos) else { return };
    let mut old: Vec<Option<Compound>> = t.categories.iter().filter(|c| !c.is_empty()).cloned().map(Some).collect();
    let mut inventory = player.inventory_slots(&*host).unwrap_or_default();
    let mut taken: Vec<(u32, Option<ItemStack>)> = Vec::new();
    let mut out = Vec::new();
    for c in list.into_iter().take(64) {
        if c.is_empty() || !FILTER_ITEMS.contains(&saved_id(&c).as_str()) {
            continue;
        }
        let key = unnamed(&c);
        if let Some(slot) = old.iter_mut().find(|o| o.as_ref().is_some_and(|o| unnamed(o) == key)) {
            *slot = None;
            out.push(c);
            continue;
        }
        let found = inventory.iter_mut().find(|(_, s)| s.count() > 0 && s.to_nbt(&*host).is_some_and(|n| unnamed(&n) == key));
        let Some((i, s)) = found else { continue };
        let mut rest = s.clone();
        let left = rest.count().saturating_sub(1);
        let _ = rest.set_count(left);
        *s = rest.clone();
        taken.retain(|(j, _)| j != i);
        taken.push((*i, (left > 0).then_some(rest)));
        let mut one = c;
        one.insert("count".into(), Tag::Int(1));
        out.push(one);
    }
    for (i, rest) in taken {
        let _ = player.set_inventory_slot(host, i, rest);
    }
    for c in old.into_iter().flatten() {
        if let Some(s) = ItemStack::from_nbt(&*host, &c) {
            let _ = player.give_stack(host, s);
        }
    }
    let _ = with(host, level, pos, |_, t| t.categories = out);
}

/// The range a configuration packet is taken from (`BlockEntityConfigurationPacket.maxRange`).
pub fn in_range(host: &dyn ServerHost, player: PlayerRef, pos: [i32; 3], range: f64) -> bool {
    let Some(at) = player.entity().position(host) else { return false };
    let d = [0, 1, 2].map(|i| at[i] - (f64::from(pos[i]) + 0.5));
    d[0] * d[0] + d[1] * d[1] + d[2] * d[2] <= range * range
}
