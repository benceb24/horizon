//! The ticker's packets: Create's `openMenu` for both screens, `LogisticalStockRequestPacket` /
//! `LogisticalStockResponsePacket`, `PackageOrderRequestPacket`, `StockKeeperLockPacket`,
//! `StockKeeperCategoryHidingPacket` and `StockKeeperCategoryEditPacket`.
//!
//! Stacks travel as named binary NBT, one stack per entry (a payload list holds at most 4096
//! bytes or entries).

use std::sync::{Mutex, OnceLock};

use mod_api::{Compound, Host, ItemStack, PayloadCodec, PayloadId, PlayerRef, Registrar, ServerHost, Tag, ToClient, ToServer};

use super::entity::{self, Keeper};
use crate::packages::boxes::summary::Big;
use crate::packages::network;

#[derive(Debug, Clone, PayloadCodec)]
pub struct OpenRequest {
    pub pos: String,
    pub admin: bool,
    pub locked: bool,
    /// The seated keeper's entity id, -1 for none.
    pub keeper: i32,
    /// The blaze burner keeping it, `""` for none.
    pub blaze: String,
}

#[derive(Debug, Clone, PayloadCodec)]
pub struct StockResponse {
    pub pos: String,
    pub last: bool,
    /// `contributingLinks` (Create sends it as the block entity's `ActiveLinks`).
    pub links: i32,
    pub items: Vec<Vec<u8>>,
}

#[derive(Debug, Clone, PayloadCodec)]
pub struct StockRequest {
    pub pos: String,
}

#[derive(Debug, Clone, PayloadCodec)]
pub struct OrderRequest {
    pub pos: String,
    pub stacks: Vec<Vec<u8>>,
    pub address: String,
    pub encode: bool,
    /// `orderedCrafts`, as an order context's NBT (empty for none).
    pub crafts: Vec<u8>,
}

#[derive(Debug, Clone, PayloadCodec)]
pub struct Lock {
    pub pos: String,
    pub lock: bool,
}

#[derive(Debug, Clone, PayloadCodec)]
pub struct Hide {
    pub pos: String,
    pub indices: Vec<i32>,
}

#[derive(Debug, Clone, PayloadCodec)]
pub struct OpenCategories {
    pub pos: String,
}

#[derive(Debug, Clone, PayloadCodec)]
pub struct EditCategories {
    pub pos: String,
    pub stacks: Vec<Vec<u8>>,
}

static OPEN_REQUEST: OnceLock<ToClient<OpenRequest>> = OnceLock::new();
static STOCK: OnceLock<ToClient<StockResponse>> = OnceLock::new();
static OPEN_CATEGORIES: OnceLock<ToClient<OpenCategories>> = OnceLock::new();
static ASK_STOCK: OnceLock<ToServer<StockRequest>> = OnceLock::new();
static ORDER: OnceLock<ToServer<OrderRequest>> = OnceLock::new();
static LOCK: OnceLock<ToServer<Lock>> = OnceLock::new();
static HIDE: OnceLock<ToServer<Hide>> = OnceLock::new();
static EDIT: OnceLock<ToServer<EditCategories>> = OnceLock::new();

pub fn pos_string(p: [i32; 3]) -> String {
    format!("{} {} {}", p[0], p[1], p[2])
}

pub fn parse_pos(s: &str) -> Option<[i32; 3]> {
    let v: Vec<i32> = s.split_whitespace().filter_map(|w| w.parse().ok()).collect();
    <[i32; 3]>::try_from(v).ok()
}

pub fn encode(c: &Compound) -> Vec<u8> {
    crate::nbt_file::write(c)
}

pub fn decode(b: &[u8]) -> Option<Compound> {
    crate::nbt_file::read(b).ok()
}

pub fn encode_big(host: &dyn Host, b: &Big) -> Vec<u8> {
    encode(&b.save(host))
}

pub fn decode_big(host: &dyn Host, b: &[u8]) -> Option<Big> {
    Big::load(host, &decode(b)?)
}

/// Client → server messages, applied on the server thread.
enum ToTicker {
    Stock([i32; 3]),
    Order([i32; 3], Vec<Vec<u8>>, String, bool, Vec<u8>),
    Lock([i32; 3], bool),
    Hide([i32; 3], Vec<i32>),
    Edit([i32; 3], Vec<Vec<u8>>),
}

fn server(cx: &mut dyn mod_api::IPayloadContext, msg: ToTicker) -> Result<(), String> {
    let player = cx.player().map_err(|e| format!("{e:?}"))?;
    let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
    apply(host, player, msg);
    Ok(())
}

fn apply(host: &mut dyn ServerHost, player: PlayerRef, msg: ToTicker) {
    let Some(level) = player.level(&*host) else { return };
    let pos = match &msg {
        ToTicker::Stock(p) | ToTicker::Order(p, ..) | ToTicker::Lock(p, _) | ToTicker::Hide(p, _) | ToTicker::Edit(p, _) => *p,
    };
    if !entity::is_ticker(&*host, level, pos) {
        return;
    }
    // `BlockEntityConfigurationPacket.maxRange`: 20, the stock request 4096.
    let range = if matches!(msg, ToTicker::Stock(_)) { 4096.0 } else { 20.0 };
    if !entity::in_range(&*host, player, pos, range) {
        return;
    }
    match msg {
        ToTicker::Stock(p) => {
            if let Some(freq) = entity::load(&*host, level, p).and_then(|t| t.freq) {
                entity::send_stock(host, player, p, freq);
            }
        }
        ToTicker::Order(p, stacks, address, encode, crafts) => {
            let list: Vec<Big> = stacks.iter().filter_map(|b| decode_big(&*host, b)).filter(|b| b.count > 0).take(64).collect();
            let mut order = network::Order::simple(list);
            if let Some(c) = decode(&crafts) {
                order.crafts = network::Order::load(&*host, Some(&Tag::Compound(c))).crafts.into_iter().take(64).collect();
            }
            entity::order(host, player, p, order, &address, encode);
        }
        ToTicker::Lock(p, lock) => entity::lock(host, player, p, lock),
        ToTicker::Hide(p, indices) => entity::hide(host, player, p, indices.into_iter().take(64).collect()),
        ToTicker::Edit(p, stacks) => {
            let list = stacks.iter().filter_map(|b| decode(b)).collect();
            entity::edit_categories(host, player, p, list);
        }
    }
}

pub fn register(registrar: &mut dyn Registrar) {
    let mut payloads = registrar.payload_handlers();
    let mut view = payloads.registrar("1");
    let t = view.play_to_server_typed::<StockRequest>(PayloadId("create:logistics_stock_request".into()), |m, cx| {
        let Some(p) = parse_pos(&m.pos) else { return Ok(()) };
        server(cx, ToTicker::Stock(p))
    });
    let _ = ASK_STOCK.set(t);
    let t = view.play_to_server_typed::<OrderRequest>(PayloadId("create:logistics_package_request".into()), |m, cx| {
        let Some(p) = parse_pos(&m.pos) else { return Ok(()) };
        server(cx, ToTicker::Order(p, m.stacks.clone(), m.address.clone(), m.encode, m.crafts.clone()))
    });
    let _ = ORDER.set(t);
    let t = view.play_to_server_typed::<Lock>(PayloadId("create:lock_stock_keeper".into()), |m, cx| {
        let Some(p) = parse_pos(&m.pos) else { return Ok(()) };
        server(cx, ToTicker::Lock(p, m.lock))
    });
    let _ = LOCK.set(t);
    let t = view.play_to_server_typed::<Hide>(PayloadId("create:stock_keeper_hide_category".into()), |m, cx| {
        let Some(p) = parse_pos(&m.pos) else { return Ok(()) };
        server(cx, ToTicker::Hide(p, m.indices.clone()))
    });
    let _ = HIDE.set(t);
    let t = view.play_to_server_typed::<EditCategories>(PayloadId("create:configure_stock_keeper_categories".into()), |m, cx| {
        let Some(p) = parse_pos(&m.pos) else { return Ok(()) };
        server(cx, ToTicker::Edit(p, m.stacks.clone()))
    });
    let _ = EDIT.set(t);

    let t = view.play_to_client_typed::<OpenRequest>(PayloadId("create:stock_keeper_request_open".into()), |m, _cx| {
        if let Some(p) = parse_pos(&m.pos) {
            let blaze = parse_pos(&m.blaze);
            INBOX.lock().unwrap().push(FromTicker::OpenRequest { pos: p, admin: m.admin, locked: m.locked, keeper: m.keeper, blaze });
        }
        Ok(())
    });
    let _ = OPEN_REQUEST.set(t);
    let t = view.play_to_client_typed::<StockResponse>(PayloadId("create:logistics_stock_response".into()), |m, _cx| {
        if let Some(p) = parse_pos(&m.pos) {
            INBOX.lock().unwrap().push(FromTicker::Stock { pos: p, last: m.last, links: m.links, items: m.items.clone() });
        }
        Ok(())
    });
    let _ = STOCK.set(t);
    let t = view.play_to_client_typed::<OpenCategories>(PayloadId("create:stock_keeper_category_open".into()), |m, _cx| {
        if let Some(p) = parse_pos(&m.pos) {
            INBOX.lock().unwrap().push(FromTicker::OpenCategories(p));
        }
        Ok(())
    });
    let _ = OPEN_CATEGORIES.set(t);
}

// --- Server → client. ---

pub fn open_request(host: &mut dyn ServerHost, player: PlayerRef, pos: [i32; 3], admin: bool, locked: bool, keeper: Option<Keeper>) {
    let (keeper, blaze) = match keeper {
        Some(Keeper::Mob(e)) => (e.id() as i32, String::new()),
        Some(Keeper::Blaze(p)) => (-1, pos_string(p)),
        None => (-1, String::new()),
    };
    if let Some(t) = OPEN_REQUEST.get() {
        let _ = t.send(host, player, &OpenRequest { pos: pos_string(pos), admin, locked, keeper, blaze });
    }
}

pub fn open_categories(host: &mut dyn ServerHost, player: PlayerRef, pos: [i32; 3]) {
    if let Some(t) = OPEN_CATEGORIES.get() {
        let _ = t.send(host, player, &OpenCategories { pos: pos_string(pos) });
    }
}

/// `InventorySummary.divideAndSendTo`: 100 stacks a packet, the last one marked.
pub fn send_stock(host: &mut dyn ServerHost, player: PlayerRef, pos: [i32; 3], links: i32, stacks: &[Big]) {
    let Some(t) = STOCK.get() else { return };
    let encoded: Vec<Vec<u8>> = stacks.iter().map(|b| encode_big(&*host, b)).collect();
    if encoded.is_empty() {
        let _ = t.send(host, player, &StockResponse { pos: pos_string(pos), last: true, links, items: Vec::new() });
        return;
    }
    let chunks: Vec<&[Vec<u8>]> = encoded.chunks(100).collect();
    let n = chunks.len();
    for (i, c) in chunks.into_iter().enumerate() {
        let _ = t.send(host, player, &StockResponse { pos: pos_string(pos), last: i + 1 == n, links, items: c.to_vec() });
    }
}

// --- Client side. ---

pub enum FromTicker {
    OpenRequest { pos: [i32; 3], admin: bool, locked: bool, keeper: i32, blaze: Option<[i32; 3]> },
    Stock { pos: [i32; 3], last: bool, links: i32, items: Vec<Vec<u8>> },
    OpenCategories([i32; 3]),
}

/// What the server sent, for the next client tick.
pub static INBOX: Mutex<Vec<FromTicker>> = Mutex::new(Vec::new());

/// Client → server messages queued by screen hooks, sent from the client tick.
pub enum Outgoing {
    Stock([i32; 3]),
    Order([i32; 3], Vec<Big>, String, bool, Vec<(Vec<Option<Big>>, i32)>),
    Lock([i32; 3], bool),
    Hide([i32; 3], Vec<i32>),
    Edit([i32; 3], Vec<Option<ItemStack>>),
}

pub static OUTBOX: Mutex<Vec<Outgoing>> = Mutex::new(Vec::new());

pub fn queue(m: Outgoing) {
    OUTBOX.lock().unwrap().push(m);
}

pub fn flush(host: &mut dyn mod_api::ClientHost) {
    let out: Vec<Outgoing> = std::mem::take(&mut *OUTBOX.lock().unwrap());
    for m in out {
        match m {
            Outgoing::Stock(p) => {
                if let Some(t) = ASK_STOCK.get() {
                    let _ = t.send(host, &StockRequest { pos: pos_string(p) });
                }
            }
            Outgoing::Order(p, stacks, address, encode_requester, crafts) => {
                let stacks = stacks.iter().map(|b| encode_big(&*host, b)).collect();
                let crafts = if crafts.is_empty() {
                    Vec::new()
                } else {
                    match (network::Order { stacks: Vec::new(), crafts }).save_context(&*host) {
                        Tag::Compound(c) => encode(&c),
                        _ => Vec::new(),
                    }
                };
                if let Some(t) = ORDER.get() {
                    let _ = t.send(host, &OrderRequest { pos: pos_string(p), stacks, address, encode: encode_requester, crafts });
                }
            }
            Outgoing::Lock(p, lock) => {
                if let Some(t) = LOCK.get() {
                    let _ = t.send(host, &Lock { pos: pos_string(p), lock });
                }
            }
            Outgoing::Hide(p, indices) => {
                if let Some(t) = HIDE.get() {
                    let _ = t.send(host, &Hide { pos: pos_string(p), indices });
                }
            }
            Outgoing::Edit(p, stacks) => {
                let stacks = stacks
                    .iter()
                    .map(|s| match s.as_ref().and_then(|s| s.to_nbt(&*host)) {
                        Some(c) => encode(&c),
                        None => encode(&Compound::new()),
                    })
                    .collect();
                if let Some(t) = EDIT.get() {
                    let _ = t.send(host, &EditCategories { pos: pos_string(p), stacks });
                }
            }
        }
    }
}

/// Reads a saved stack (`{}` is none).
pub fn stack_of(host: &dyn Host, c: &Compound) -> Option<ItemStack> {
    crate::packages::boxes::package::load(host, Some(&Tag::Compound(c.clone())))
}
