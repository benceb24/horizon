//! The logistics network (`GlobalLogisticsManager`, `LogisticsNetwork`,
//! `LogisticsNetworkSavedData`, `LogisticallyLinkedBehaviour`'s link cache, `LogisticsManager`).
//!
//! A network is a UUID (`Freq`). Stock links tuned to it are its members; each one reaches the
//! packager it sits on and, through it, the inventory behind that packager. What survives a
//! reload is in two places, as in Create:
//!
//! - each link's block entity data (`Freq`, `Power`, `Added`, `PlacedBy`);
//! - `horizon-mod-data/create/create_logistics.dat` (Create's `create_logistics` saved data):
//!   `{LogisticsNetworks: [{Id, Promises: {List}, Links: [{Pos, Dim?}], Owner?, Locked}]}`.
//!
//! The links present right now (`LogisticallyLinkedBehaviour.LINKS`) are a cache filled by the
//! links' own lazy ticks (every 10 ticks) and forgotten 400 ticks after the last one, so it
//! fills again by itself after a reload.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use mod_api::{Compound, Host, ItemStack, LevelRef, ServerHost, Tag};

use crate::packages::boxes::packager::{self, Request};
use crate::packages::boxes::summary::{Big, Summary, same};
use crate::saved::{Saved, SavedData};

// --- UUIDs. ---

/// A UUID as Minecraft writes it (four ints, most significant first).
pub fn uuid_tag(u: u128) -> Tag {
    Tag::IntArray(vec![(u >> 96) as i32, (u >> 64) as i32, (u >> 32) as i32, u as i32])
}

pub fn uuid_of(t: Option<&Tag>) -> Option<u128> {
    match t {
        Some(Tag::IntArray(v)) if v.len() == 4 => Some(
            (u128::from(v[0] as u32) << 96)
                | (u128::from(v[1] as u32) << 64)
                | (u128::from(v[2] as u32) << 32)
                | u128::from(v[3] as u32),
        ),
        _ => None,
    }
}

static RNG: Mutex<u64> = Mutex::new(0x5DEE_CE66_D1CE_4E5B);

/// `UUID.randomUUID()`, mixed with `salt` (a position and the game time).
pub fn random_uuid(salt: u64) -> u128 {
    let mut s = RNG.lock().unwrap();
    *s ^= salt.rotate_left(23);
    let mut next = || {
        *s = s.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = *s;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    };
    let u = (u128::from(next()) << 64) | u128::from(next());
    (u & !(0xF << 76) | (0x4 << 76)) & !(0x3 << 62) | (0x2 << 62)
}

/// A random int (`LogisticsManager.r`), for order ids and the link picked among several on one
/// inventory.
pub fn random_int(salt: u64) -> i32 {
    (random_uuid(salt) >> 32) as i32
}

// --- Promises (`RequestPromise`, `RequestPromiseQueue`). ---

/// `RequestPromise`: items ordered and not yet arrived.
#[derive(Clone, Debug, PartialEq)]
pub struct Promise {
    pub ticks_existed: i32,
    pub promised: Big,
}

/// `RequestPromiseQueue`: promises by item, oldest first within an item.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PromiseQueue {
    /// Items in the order they were first promised (Create's map is by item identity).
    pub by_item: Vec<(String, Vec<Promise>)>,
}

impl PromiseQueue {
    fn list_mut(&mut self, host: &dyn Host, stack: &ItemStack) -> Option<&mut Vec<Promise>> {
        let id = stack.item().id(host);
        self.by_item.iter_mut().find(|(i, _)| *i == id).map(|(_, l)| l)
    }

    fn prune(&mut self) {
        self.by_item.retain(|(_, l)| !l.is_empty());
    }

    /// `add`.
    pub fn add(&mut self, host: &dyn Host, promise: Promise) {
        let id = promise.promised.stack.item().id(host);
        match self.by_item.iter_mut().find(|(i, _)| *i == id) {
            Some((_, l)) => l.push(promise),
            None => self.by_item.push((id, vec![promise])),
        }
    }

    /// `getTotalPromisedAndRemoveExpired(stack, expiryTime)` (-1: none expire).
    pub fn total_promised_and_remove_expired(&mut self, host: &dyn Host, stack: &ItemStack, expiry: i32) -> i32 {
        let mut promised = 0;
        let Some(list) = self.list_mut(host, stack) else { return 0 };
        list.retain(|p| {
            if !same(&p.promised.stack, stack) {
                return true;
            }
            if expiry != -1 && p.ticks_existed >= expiry {
                return false;
            }
            promised += p.promised.count;
            true
        });
        promised
    }

    /// `forceClear(stack)`.
    pub fn force_clear(&mut self, host: &dyn Host, stack: &ItemStack) {
        if let Some(list) = self.list_mut(host, stack) {
            list.retain(|p| !same(&p.promised.stack, stack));
        }
        self.prune();
    }

    /// `itemEnteredSystem(stack, amount)`: arrived items settle the oldest promises first.
    pub fn item_entered_system(&mut self, host: &dyn Host, stack: &ItemStack, mut amount: i32) {
        if let Some(list) = self.list_mut(host, stack) {
            let mut i = 0;
            while i < list.len() {
                if !same(&list[i].promised.stack, stack) {
                    i += 1;
                    continue;
                }
                let sub = amount.min(list[i].promised.count);
                amount -= sub;
                list[i].promised.count -= sub;
                if list[i].promised.count <= 0 {
                    list.remove(i);
                } else {
                    i += 1;
                }
                if amount <= 0 {
                    break;
                }
            }
        }
        self.prune();
    }

    /// `flatten(sorted)`: every promise, oldest first when sorted.
    pub fn flatten(&self, sorted: bool) -> Vec<Promise> {
        let mut all: Vec<Promise> = self.by_item.iter().flat_map(|(_, l)| l.iter().cloned()).collect();
        if sorted {
            all.sort_by(|a, b| b.ticks_existed.cmp(&a.ticks_existed));
        }
        all
    }

    pub fn is_empty(&self) -> bool {
        self.by_item.is_empty()
    }

    /// `tick`: every promise ages a tick.
    pub fn tick(&mut self) {
        for (_, l) in &mut self.by_item {
            for p in l {
                p.ticks_existed += 1;
            }
        }
    }

    /// `write`: `{List: [{ticks_existed, promised_stack}]}`.
    pub fn save(&self, host: &dyn Host) -> Compound {
        let list = self
            .flatten(false)
            .iter()
            .map(|p| {
                let mut c = Compound::new();
                c.insert("ticks_existed".into(), Tag::Int(p.ticks_existed));
                c.insert("promised_stack".into(), Tag::Compound(p.promised.save(host)));
                Tag::Compound(c)
            })
            .collect();
        let mut c = Compound::new();
        c.insert("List".into(), Tag::List(list));
        c
    }

    /// `read`.
    pub fn load(host: &dyn Host, c: &Compound) -> PromiseQueue {
        let mut q = PromiseQueue::default();
        if let Some(Tag::List(l)) = c.get(&"List".into()) {
            for t in l {
                let Tag::Compound(p) = t else { continue };
                let Some(Tag::Compound(b)) = p.get(&"promised_stack".into()) else { continue };
                let Some(promised) = Big::load(host, b) else { continue };
                q.add(host, Promise { ticks_existed: int(p, "ticks_existed"), promised });
            }
        }
        q
    }
}

// --- The saved networks. ---

fn int(c: &Compound, k: &str) -> i32 {
    match c.get(&k.into()) {
        Some(Tag::Int(i)) => *i,
        _ => 0,
    }
}

/// `LogisticsNetwork`. Promises are kept as NBT until a host is at hand to read their items
/// (the file is read where no host can decode stacks): [`with_promises`] reads them.
#[derive(Clone, Debug, Default)]
pub struct Network {
    pub id: u128,
    promises_nbt: Option<Compound>,
    promises: PromiseQueue,
    /// The promises as last written, once they were read.
    promises_saved: Option<Compound>,
    /// `totalLinks`: `(dimension, pos)`.
    pub total_links: Vec<(String, [i32; 3])>,
    pub owner: Option<u128>,
    pub locked: bool,
}

impl Network {
    fn new(id: u128) -> Network {
        Network { id, ..Default::default() }
    }

    fn promises(&mut self, host: &dyn Host) -> &mut PromiseQueue {
        if let Some(nbt) = self.promises_nbt.take() {
            self.promises = PromiseQueue::load(host, &nbt);
        }
        &mut self.promises
    }
}

#[derive(Default)]
pub struct Networks {
    pub list: Vec<Network>,
}

impl Networks {
    fn get_mut(&mut self, id: u128) -> Option<&mut Network> {
        self.list.iter_mut().find(|n| n.id == id)
    }

    fn get_or_new(&mut self, id: u128) -> &mut Network {
        if let Some(i) = self.list.iter().position(|n| n.id == id) {
            return &mut self.list[i];
        }
        self.list.push(Network::new(id));
        self.list.last_mut().unwrap()
    }
}

impl SavedData for Networks {
    const FILE: &'static str = "create_logistics.dat";

    fn load(nbt: &Compound) -> Self {
        let mut out = Networks::default();
        let Some(Tag::List(l)) = nbt.get(&"LogisticsNetworks".into()) else { return out };
        for t in l {
            let Tag::Compound(c) = t else { continue };
            let Some(id) = uuid_of(c.get(&"Id".into())) else { continue };
            let mut n = Network::new(id);
            if let Some(Tag::Compound(p)) = c.get(&"Promises".into()) {
                n.promises_nbt = Some(p.clone());
            }
            if let Some(Tag::List(links)) = c.get(&"Links".into()) {
                for l in links {
                    let Tag::Compound(l) = l else { continue };
                    let dim = match l.get(&"Dim".into()) {
                        Some(Tag::String(s)) => s.to_string_lossy(),
                        _ => "minecraft:overworld".to_owned(),
                    };
                    let Some(pos) = read_pos(l.get(&"Pos".into())) else { continue };
                    n.total_links.push((dim, pos));
                }
            }
            n.owner = uuid_of(c.get(&"Owner".into()));
            n.locked = matches!(c.get(&"Locked".into()), Some(Tag::Byte(b)) if *b != 0);
            out.list.push(n);
        }
        out
    }

    fn save(&self) -> Compound {
        let list = self
            .list
            .iter()
            .map(|n| {
                let mut c = Compound::new();
                c.insert("Id".into(), uuid_tag(n.id));
                let promises = match &n.promises_nbt {
                    Some(p) => p.clone(),
                    None => n.promises_saved.clone().unwrap_or_else(empty_promises),
                };
                c.insert("Promises".into(), Tag::Compound(promises));
                let links = n
                    .total_links
                    .iter()
                    .map(|(dim, pos)| {
                        let mut l = Compound::new();
                        l.insert("Pos".into(), Tag::IntArray(pos.to_vec()));
                        if dim != "minecraft:overworld" {
                            l.insert("Dim".into(), Tag::String(dim.as_str().into()));
                        }
                        Tag::Compound(l)
                    })
                    .collect();
                c.insert("Links".into(), Tag::List(links));
                if let Some(o) = n.owner {
                    c.insert("Owner".into(), uuid_tag(o));
                }
                c.insert("Locked".into(), Tag::Byte(n.locked as i8));
                Tag::Compound(c)
            })
            .collect();
        let mut c = Compound::new();
        c.insert("LogisticsNetworks".into(), Tag::List(list));
        c
    }
}

fn empty_promises() -> Compound {
    let mut c = Compound::new();
    c.insert("List".into(), Tag::List(Vec::new()));
    c
}

/// `NbtUtils.readBlockPos`: an int array (or Create's older `{X, Y, Z}`).
fn read_pos(t: Option<&Tag>) -> Option<[i32; 3]> {
    match t {
        Some(Tag::IntArray(v)) if v.len() == 3 => Some([v[0], v[1], v[2]]),
        Some(Tag::Compound(c)) => Some([int(c, "X"), int(c, "Y"), int(c, "Z")]),
        _ => None,
    }
}

pub static NETWORKS: Saved<Networks> = Saved::new();

// --- `GlobalLogisticsManager`. ---

/// `linkAdded`: a stock link joined (its first initialisation), owned by whoever placed it when
/// the network has no owner yet.
pub fn link_added(host: &dyn ServerHost, id: u128, dim: &str, pos: [i32; 3], placed_by: Option<u128>) {
    NETWORKS.with_mut(host, |n| {
        let net = n.get_or_new(id);
        if !net.total_links.iter().any(|(d, p)| d == dim && *p == pos) {
            net.total_links.push((dim.to_owned(), pos));
        }
        if placed_by.is_some() && net.owner.is_none() {
            net.owner = placed_by;
        }
    });
}

/// `linkRemoved`: a stock link was broken; a network with no links left is forgotten.
pub fn link_removed(host: &dyn ServerHost, id: u128, dim: &str, pos: [i32; 3]) {
    NETWORKS.with_mut(host, |n| {
        if let Some(net) = n.get_mut(id) {
            net.total_links.retain(|(d, p)| !(d == dim && *p == pos));
            if net.total_links.is_empty() {
                n.list.retain(|x| x.id != id);
            }
        }
    });
    forget_link(id, dim, pos);
}

/// `mayInteract`: an unowned, unlocked or own network.
pub fn may_interact(host: &dyn ServerHost, id: u128, player: u128) -> bool {
    NETWORKS.with(host, |n| {
        n.list.iter().find(|x| x.id == id).is_none_or(|x| x.owner.is_none() || !x.locked || x.owner == Some(player))
    })
}

/// `mayAdministrate`: an unowned or own network.
pub fn may_administrate(host: &dyn ServerHost, id: u128, player: u128) -> bool {
    NETWORKS.with(host, |n| n.list.iter().find(|x| x.id == id).is_none_or(|x| x.owner.is_none() || x.owner == Some(player)))
}

/// `isLockable`: the network is known.
pub fn is_lockable(host: &dyn ServerHost, id: u128) -> bool {
    NETWORKS.with(host, |n| n.list.iter().any(|x| x.id == id))
}

/// `isLocked`.
pub fn is_locked(host: &dyn ServerHost, id: u128) -> bool {
    NETWORKS.with(host, |n| n.list.iter().any(|x| x.id == id && x.locked))
}

/// Locks or unlocks a known network (`StockKeeperLockPacket`, for L4).
pub fn set_locked(host: &dyn ServerHost, id: u128, locked: bool) {
    NETWORKS.with_mut(host, |n| {
        if let Some(net) = n.get_mut(id) {
            net.locked = locked;
        }
    });
}

/// `getUnloadedLinkCount`: links of the network not present now.
pub fn unloaded_link_count(host: &dyn ServerHost, id: u128, now: i64) -> i32 {
    let total = NETWORKS.with(host, |n| n.list.iter().find(|x| x.id == id).map_or(0, |x| x.total_links.len()));
    let loaded = LINKS.lock().unwrap().as_ref().and_then(|m| m.get(&id)).map_or(0, |m| m.values().filter(|e| now - e.seen < EXPIRY).count());
    total.saturating_sub(loaded) as i32
}

/// The network's promise queue (`getQueuedPromises`), for L5's restocking gauges. None when
/// the network isn't known.
pub fn with_promises<R>(host: &dyn ServerHost, id: u128, f: impl FnOnce(&mut PromiseQueue) -> R) -> Option<R> {
    NETWORKS.with_mut(host, |n| {
        let net = n.get_mut(id)?;
        let r = f(net.promises(host));
        net.promises_saved = Some(net.promises.save(host));
        Some(r)
    })
}

/// `hasQueuedPromises`.
pub fn has_queued_promises(host: &dyn ServerHost, id: u128) -> bool {
    NETWORKS.with_mut(host, |n| n.get_mut(id).is_some_and(|net| !net.promises(host).is_empty()))
}

/// `tick`: every promise of every network ages a tick (the overworld's tick only).
pub fn tick_promises(host: &dyn ServerHost) {
    let any = NETWORKS.with(host, |n| n.list.iter().any(|x| x.promises_nbt.as_ref().is_some_and(has_list) || !x.promises.is_empty()));
    if !any {
        return;
    }
    NETWORKS.with_mut(host, |n| {
        for net in &mut n.list {
            let q = net.promises(host);
            if q.is_empty() {
                continue;
            }
            q.tick();
            net.promises_saved = Some(net.promises.save(host));
        }
    });
}

fn has_list(c: &Compound) -> bool {
    matches!(c.get(&"List".into()), Some(Tag::List(l)) if !l.is_empty())
}

// --- Present links (`LogisticallyLinkedBehaviour.LINKS`). ---

/// `TickBasedCache(400)`: a link not seen for this long is no longer present.
const EXPIRY: i64 = 400;

#[derive(Clone, Copy, Debug)]
struct Present {
    power: i32,
    seen: i64,
    /// `linkId`: the order links first appeared in.
    order: u64,
}

static LINKS: Mutex<Option<HashMap<u128, HashMap<(String, [i32; 3]), Present>>>> = Mutex::new(None);
static NEXT_ORDER: Mutex<u64> = Mutex::new(0);

/// `keepAlive`: a link's lazy tick. A link at full power (15) is switched off and not kept.
pub fn keep_alive(id: u128, dim: &str, pos: [i32; 3], power: i32, now: i64) {
    let mut links = LINKS.lock().unwrap();
    let map = links.get_or_insert_with(HashMap::new);
    if power == 15 {
        if let Some(m) = map.get_mut(&id) {
            m.remove(&(dim.to_owned(), pos));
        }
        return;
    }
    // A link retuned to another network leaves its old one.
    for (other, m) in map.iter_mut() {
        if *other != id {
            m.remove(&(dim.to_owned(), pos));
        }
    }
    let m = map.entry(id).or_default();
    let key = (dim.to_owned(), pos);
    let order = match m.get(&key) {
        Some(p) => p.order,
        None => {
            let mut n = NEXT_ORDER.lock().unwrap();
            *n += 1;
            *n
        }
    };
    m.insert(key, Present { power, seen: now, order });
}

/// `remove`: the link left (broken, or switched off).
pub fn forget_link(id: u128, dim: &str, pos: [i32; 3]) {
    let mut links = LINKS.lock().unwrap();
    if let Some(m) = links.as_mut().and_then(|m| m.get_mut(&id)) {
        m.remove(&(dim.to_owned(), pos));
    }
}

/// A link of a network: where it is and its redstone power (its priority).
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub dim: String,
    pub pos: [i32; 3],
    pub power: i32,
}

/// `getAllPresent(freq, sortByPriority)`: the stock links of the network present now that are
/// still there (`isValidLink`), by power when sorted (lowest first).
pub fn present(host: &dyn Host, id: u128, sort_by_priority: bool, now: i64) -> Vec<Link> {
    let mut entries: Vec<((String, [i32; 3]), Present)> = {
        let mut links = LINKS.lock().unwrap();
        let Some(m) = links.as_mut().and_then(|m| m.get_mut(&id)) else { return Vec::new() };
        m.retain(|_, p| now - p.seen < EXPIRY);
        m.iter().map(|(k, p)| (k.clone(), *p)).collect()
    };
    entries.sort_by_key(|(_, p)| p.order);
    let mut out: Vec<Link> = entries
        .into_iter()
        .filter(|((dim, pos), _)| super::link::is_link_of(host, dim, *pos, id))
        .map(|((dim, pos), p)| Link { dim, pos, power: p.power })
        .collect();
    if sort_by_priority {
        out.sort_by_key(|l| l.power);
    }
    out
}

// --- `LogisticsManager`. ---

/// What a network holds (`InventorySummary` with `contributingLinks`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NetworkSummary {
    pub summary: Summary,
    /// Links with a packager on them (`contributingLinks`).
    pub contributing_links: i32,
}

/// The cached summaries: `ACCURATE_SUMMARIES` (1 tick) and `SUMMARIES` (20 ticks).
static CACHE: Mutex<Vec<(u128, bool, i64, NetworkSummary)>> = Mutex::new(Vec::new());

/// The packager a link reaches (`getPackager`), and the inventory behind it.
pub fn link_packager(host: &dyn Host, link: &Link) -> Option<(LevelRef, [i32; 3])> {
    let level = host.level(&link.dim)?;
    let packager = super::link::packager_of(host, level, link.pos, link.power)?;
    Some((level, packager))
}

/// `getInventoryIdentifierFromLink`: the inventory behind the link's packager, if it has one.
pub fn inventory_id(host: &dyn Host, link: &Link) -> Option<(String, [i32; 3])> {
    let (level, p) = link_packager(host, link)?;
    let at = packager::At::of(host, level, p)?;
    host.block_entity(level, at.target())?;
    Some((link.dim.clone(), at.target()))
}

/// `getSummaryOfNetwork(freq, accurate)`: everything the network's packagers can reach.
/// Accurate summaries are kept for a tick, the others for 20 ticks.
pub fn summary(host: &mut dyn ServerHost, id: u128, accurate: bool, now: i64) -> NetworkSummary {
    let life = if accurate { 1 } else { 20 };
    {
        let mut cache = CACHE.lock().unwrap();
        cache.retain(|(_, a, at, _)| now - at < if *a { 1 } else { 20 } && now >= *at);
        if let Some((_, _, _, s)) = cache.iter().find(|(i, a, at, _)| *i == id && *a == accurate && now - at < life) {
            return s.clone();
        }
    }
    let s = create_summary(host, id, now);
    CACHE.lock().unwrap().push((id, accurate, now, s.clone()));
    s
}

/// Forgets the cached summaries of a network (after packages left it).
pub fn invalidate(id: u128) {
    CACHE.lock().unwrap().retain(|(i, ..)| *i != id);
}

fn create_summary(host: &mut dyn ServerHost, id: u128, now: i64) -> NetworkSummary {
    let mut out = NetworkSummary::default();
    let mut processed: HashSet<(String, [i32; 3])> = HashSet::new();
    for link in present(&*host, id, false, now) {
        let inv = inventory_id(&*host, &link);
        if inv.as_ref().is_some_and(|i| !processed.insert(i.clone())) {
            continue;
        }
        let Some((level, p)) = link_packager(&*host, &link) else { continue };
        out.contributing_links += 1;
        let s = packager::summary(host, level, p);
        for e in &s.entries {
            out.summary.add(&*host, &e.stack, e.count);
        }
    }
    out
}

/// `getStockOf(freq, stack)`: how many of `stack` the network's links reach (no deduplication
/// of shared inventories, as Create).
pub fn stock_of(host: &mut dyn ServerHost, id: u128, stack: &ItemStack, now: i64) -> i32 {
    stock_of_ignoring(host, id, stack, None, now)
}

/// `getStockOf(freq, stack, ignoredHandler)`: links on the inventory `ignore` (dimension and
/// position, as [`inventory_id`]) count nothing.
pub fn stock_of_ignoring(host: &mut dyn ServerHost, id: u128, stack: &ItemStack, ignore: Option<&(String, [i32; 3])>, now: i64) -> i32 {
    let mut sum = 0;
    for link in present(&*host, id, false, now) {
        if ignore.is_some() && inventory_id(&*host, &link).as_ref() == ignore {
            continue;
        }
        if let Some((level, p)) = link_packager(&*host, &link) {
            sum += packager::summary(host, level, p).count_of(stack);
        }
    }
    sum
}

/// `LogisticallyLinkedBehaviour.RequestType`: how busy a packager may be before it refuses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequestType {
    Restock,
    Redstone,
    Player,
}

impl RequestType {
    /// `isTooBusyFor`'s queue limit.
    pub fn limit(self) -> usize {
        match self {
            RequestType::Player => 50,
            RequestType::Redstone => 20,
            RequestType::Restock => 10,
        }
    }
}

/// One packager's share of an order.
#[derive(Clone, Debug)]
pub struct PackagerRequests {
    pub dim: String,
    pub packager: [i32; 3],
    /// The link it was reached through (it flashes).
    pub link: [i32; 3],
    pub requests: Vec<Request>,
}

/// `broadcastPackageRequest`: sends `order` (with its crafting context) to `address` through
/// the network's packagers. False when the order is empty or a packager it needs is too busy
/// (then nothing is sent).
pub fn broadcast(
    host: &mut dyn ServerHost,
    id: u128,
    kind: RequestType,
    order: &super::order::Order,
    address: &str,
    now: i64,
) -> bool {
    if order.stacks.is_empty() {
        return false;
    }
    let found = find_packagers(host, id, order, address, now);
    for p in &found {
        let Some(level) = host.level(&p.dim) else { continue };
        if packager::is_too_busy(&*host, level, p.packager, kind.limit()) {
            return false;
        }
    }
    perform(host, found);
    invalidate(id);
    true
}

/// `findPackagersForRequest`: which packagers send what, in Create's order. Links on one
/// inventory are one link (picked at random); the order's entries are taken from the links
/// by priority, each link's packages numbered by the link's index in the order and the last
/// link marked final.
pub fn find_packagers(host: &mut dyn ServerHost, id: u128, order: &super::order::Order, address: &str, now: i64) -> Vec<PackagerRequests> {
    find_packagers_ignoring(host, id, order, None, address, now)
}

/// `findPackagersForRequest(freq, order, ignoredHandler, address)`: links on the inventory
/// `ignore` offer nothing (`getSummary(ignoredHandler)` is empty for them).
pub fn find_packagers_ignoring(
    host: &mut dyn ServerHost,
    id: u128,
    order: &super::order::Order,
    ignore: Option<&(String, [i32; 3])>,
    address: &str,
    now: i64,
) -> Vec<PackagerRequests> {
    let stacks: Vec<&Big> = order.stacks.iter().filter(|b| b.count > 0).collect();
    let all = present(&*host, id, true, now);
    let mut by_inventory: Vec<((String, [i32; 3]), Vec<Link>)> = Vec::new();
    let mut available: Vec<Link> = Vec::new();
    for link in all {
        match inventory_id(&*host, &link) {
            Some(inv) => match by_inventory.iter_mut().find(|(i, _)| *i == inv) {
                Some((_, g)) => g.push(link),
                None => by_inventory.push((inv, vec![link])),
            },
            None => available.push(link),
        }
    }
    for (_, group) in by_inventory {
        let i = random_int(now as u64 ^ group.len() as u64).rem_euclid(group.len() as i32) as usize;
        available.push(group[i].clone());
    }
    let mut used: Vec<Link> = Vec::new();
    // `MutableBoolean`s shared by a link's requests: index into `trackers`.
    let mut trackers: Vec<bool> = vec![false];
    let mut final_tracker = 0usize;
    let mut context = Some(order.save_context(&*host));
    let order_id = random_int(now as u64 ^ 0xC0FF_EE00 ^ id as u64);
    // (packager key, request, tracker)
    let mut out: Vec<PackagerRequests> = Vec::new();
    let mut tracked: Vec<(usize, usize, usize)> = Vec::new();
    for (i, entry) in stacks.iter().enumerate() {
        let mut remaining = entry.count;
        let final_entry = i == stacks.len() - 1;
        for link in &available {
            let used_index = used.iter().position(|u| u == link);
            let link_index = used_index.unwrap_or(used.len());
            let mut is_final = trackers.len();
            if used.len() > 0 && link_index == used.len() - 1 {
                is_final = final_tracker;
            } else {
                trackers.push(false);
            }
            let Some((level, p)) = link_packager(&*host, link) else { continue };
            if ignore.is_some() && inventory_id(&*host, link).as_ref() == ignore {
                continue;
            }
            let available_count = packager::summary(host, level, p).count_of(&entry.stack);
            if available_count == 0 {
                continue;
            }
            let count = remaining.min(available_count);
            let request = Request {
                item: entry.stack.clone(),
                count,
                address: address.to_owned(),
                link_index: link_index as i32,
                final_link: false,
                package_counter: 0,
                order_id,
                context: context.clone(),
            };
            let slot = match out.iter().position(|o| o.dim == link.dim && o.packager == p) {
                Some(s) => s,
                None => {
                    out.push(PackagerRequests { dim: link.dim.clone(), packager: p, link: link.pos, requests: Vec::new() });
                    out.len() - 1
                }
            };
            out[slot].requests.push(request);
            tracked.push((slot, out[slot].requests.len() - 1, is_final));
            if count > 0 && used_index.is_none() {
                context = None;
                used.push(link.clone());
                final_tracker = is_final;
            }
            remaining -= count;
            if remaining <= 0 {
                if final_entry {
                    trackers[final_tracker] = true;
                }
                break;
            }
        }
    }
    for (slot, r, t) in tracked {
        out[slot].requests[r].final_link = trackers[t];
    }
    out
}

/// `performPackageRequests`: each packager flashes its link and packs its requests (at most
/// 100 packages at once).
pub fn perform(host: &mut dyn ServerHost, found: Vec<PackagerRequests>) {
    for mut p in found {
        let Some(level) = host.level(&p.dim) else { continue };
        if !p.requests.is_empty() {
            super::link::flash(host, level, p.link);
        }
        for _ in 0..100 {
            if p.requests.is_empty() {
                break;
            }
            packager::queue(host, level, p.packager, &mut p.requests);
        }
        crate::features::shared().kinetics.sync(level.dimension_id(), p.packager);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uuids_round_trip_as_four_ints() {
        let u = 0x0123_4567_89AB_CDEF_FEDC_BA98_7654_3210u128;
        assert_eq!(uuid_of(Some(&uuid_tag(u))), Some(u));
    }

    #[test]
    fn random_uuids_are_version_4() {
        let u = random_uuid(42);
        assert_eq!((u >> 76) & 0xF, 4);
        assert_eq!((u >> 62) & 0x3, 2);
        assert_ne!(random_uuid(42), u);
    }
}
