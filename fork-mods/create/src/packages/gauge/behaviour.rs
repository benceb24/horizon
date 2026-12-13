//! What a factory gauge does on the server (`FactoryPanelBehaviour.tick`, `tickStorageMonitor`,
//! `tickRequests`, `tryRestock`, `addConnection`, `disconnectAll`, `FactoryPanelBlockEntity`'s
//! lazy tick, `PackagerBlockEntity.submitNewArrivals` for the promises the gauge waits on).
//!
//! A gauge watches its filter item: on a packager (a restocker) in the inventory behind it,
//! anywhere else across its network. Below its target amount it orders: a restocker the
//! missing items from its network to its address, a recipe gauge the amounts its input gauges
//! ask for (each from its own network) to its address, promising its own network the output.

use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::{Compound, Host, ItemStack, LevelRef, PlayerRef, ServerHost, Text};

use super::panel::{self, Conn, Orientation, Panel, PanelPos, Panels, Slot};
use crate::packages::boxes::packager;
use crate::packages::boxes::summary::{Big, Summary, same};
use crate::packages::network::logistics::{self, Promise, PromiseQueue, RequestType};
use crate::packages::network::{self as net, Order};

/// `AllConfigs.server().logistics.factoryGaugeTimer` (default 100 ticks).
pub const REQUEST_INTERVAL: i32 = 100;
/// `targetedBy.size() < 9`.
pub const MAX_INPUTS: usize = 9;

pub fn game_time(host: &dyn Host) -> i64 {
    host.level("minecraft:overworld").and_then(|l| l.game_time(host)).unwrap_or(0)
}

fn max_stack(host: &dyn Host, stack: &ItemStack) -> i32 {
    host.max_stack_size(stack.item()).unwrap_or(64) as i32
}

pub fn is_gauge(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    level.block(host, pos).is_some_and(|b| b.id(host) == panel::GAUGE)
}

/// The panels of the gauge at `pos` (None for another block or one with no data).
pub fn panels_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<Panels> {
    if !is_gauge(host, level, pos) {
        return None;
    }
    host.block_entity(level, pos)?.data(host).map(|d| Panels::load(&d))
}

/// `FactoryPanelBehaviour.at`: an active panel. `own` answers for the block entity whose data
/// is checked out (its own tick).
pub fn panel_at(host: &dyn Host, level: LevelRef, at: PanelPos, own: Option<([i32; 3], &Panels)>) -> Option<Panel> {
    if let Some((pos, ps)) = own
        && pos == at.pos
    {
        let p = ps.get(at.slot);
        return p.active.then(|| p.clone());
    }
    let ps = panels_at(host, level, at.pos)?;
    let p = ps.get(at.slot);
    p.active.then(|| p.clone())
}

/// Loads the gauge at `pos`, runs `f`, saves it and tells clients (`notifyUpdate`).
pub fn edit<R>(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], f: impl FnOnce(&mut dyn ServerHost, &mut Panels) -> R) -> Option<R> {
    if !is_gauge(&*host, level, pos) {
        return None;
    }
    let e = host.block_entity(level, pos)?;
    let mut data = e.data(&*host)?;
    let mut ps = Panels::load(&data);
    let out = f(host, &mut ps);
    ps.save(&mut data);
    let _ = e.replace_data(host, data);
    crate::features::shared().kinetics.sync(level.dimension_id(), pos);
    Some(out)
}

/// The packager behind a gauge (`getRestockedPackager`): a packager (no re-packager) on the
/// block it hangs on.
pub fn restocked_packager(host: &dyn Host, level: LevelRef, pos: [i32; 3], o: Orientation) -> Option<[i32; 3]> {
    let n = o.connected().opposite().normal();
    let p = [pos[0] + n[0], pos[1] + n[1], pos[2] + n[2]];
    level.block(host, p).is_some_and(|b| b.id(host) == "create:packager").then_some(p)
}

/// The packager's target inventory, as a link names it (`IdentifiedInventory`).
fn packager_inventory(host: &dyn Host, level: LevelRef, p: [i32; 3]) -> Option<(String, [i32; 3])> {
    let at = packager::At::of(host, level, p)?;
    host.block_entity(level, at.target())?;
    Some((level.dimension_id().to_owned(), at.target()))
}

// --- Arrivals (`submitNewArrivals`). ---

/// What each packager's inventory held when last looked at, per purpose (a restocker's queue,
/// a network's), so an arrival settles each queue once.
static SEEN: Mutex<Option<HashMap<(u8, String, [i32; 3]), Summary>>> = Mutex::new(None);

/// The items that came into `summary` since the last look for `purpose` (none the first time:
/// Create's `availableItems` starts empty after a load).
fn arrivals(host: &dyn Host, purpose: u8, dim: &str, p: [i32; 3], summary: &Summary) -> Vec<(ItemStack, i32)> {
    let mut seen = SEEN.lock().unwrap();
    let map = seen.get_or_insert_with(HashMap::new);
    let key = (purpose, dim.to_owned(), p);
    let out = match map.get(&key) {
        Some(before) => summary
            .entries
            .iter()
            .filter_map(|e| {
                let had = before.count_of(&e.stack);
                (e.count > had).then(|| (e.stack.clone(), e.count - had))
            })
            .collect(),
        None => Vec::new(),
    };
    let _ = host;
    map.insert(key, summary.clone());
    out
}

/// Networks a gauge waits on, and when one last asked.
static WATCHED: Mutex<Vec<(u128, i64)>> = Mutex::new(Vec::new());

fn watch(id: u128, now: i64) {
    let mut w = WATCHED.lock().unwrap();
    match w.iter_mut().find(|(i, _)| *i == id) {
        Some(e) => e.1 = now,
        None => w.push((id, now)),
    }
}

/// The overworld tick: arrivals at a watched network's linked packagers settle its promises
/// (a stock link next to a packager adds the network's queue in `submitNewArrivals`).
pub fn settle_network_arrivals(host: &mut dyn ServerHost, now: i64) {
    let ids: Vec<u128> = {
        let mut w = WATCHED.lock().unwrap();
        w.retain(|(_, t)| now - *t < 200);
        w.iter().map(|(i, _)| *i).collect()
    };
    for id in ids {
        if !logistics::has_queued_promises(&*host, id) {
            continue;
        }
        let links = logistics::present(&*host, id, false, now);
        let mut settled: Vec<(ItemStack, i32)> = Vec::new();
        for link in links.iter().take(64) {
            let Some((level, p)) = logistics::link_packager(&*host, link) else { continue };
            let s = packager::summary(host, level, p);
            settled.extend(arrivals(&*host, 1, &link.dim, p, &s));
        }
        if !settled.is_empty() {
            let h: &dyn ServerHost = &*host;
            let _ = net::promises(h, id, |q| {
                for (stack, n) in &settled {
                    q.item_entered_system(h, stack, *n);
                }
            });
        }
    }
}

// --- Effects (`FactoryPanelEffectPacket`). ---

pub type EffectSink = fn(&mut dyn ServerHost, PlayerRef, PanelPos, PanelPos, bool);
static EFFECTS: Mutex<Option<EffectSink>> = Mutex::new(None);

pub fn set_effect_sink(f: EffectSink) {
    *EFFECTS.lock().unwrap() = Some(f);
}

/// `sendEffect`: clients within 64 blocks flash the bulb and colour the connection.
fn send_effect(host: &mut dyn ServerHost, level: LevelRef, from: PanelPos, to: PanelPos, success: bool) {
    let Some(sink) = *EFFECTS.lock().unwrap() else { return };
    let c = [f64::from(to.pos[0]) + 0.5, f64::from(to.pos[1]) + 0.5, f64::from(to.pos[2]) + 0.5];
    for p in host.players().server_players() {
        if p.level(&*host).map(|l| l.dimension_id().to_owned()).as_deref() != Some(level.dimension_id()) {
            continue;
        }
        let Some(at) = p.entity().position(&*host) else { continue };
        let d: f64 = (0..3).map(|i| (at[i] - c[i]).powi(2)).sum();
        if d <= 64.0 * 64.0 {
            sink(host, p, from, to, success);
        }
    }
}

// --- The tick. ---

/// Removals asked from block entity ticks (`lazyTick` with no panel left), run in the level
/// tick.
pub static EMPTY: Mutex<Vec<(String, [i32; 3])>> = Mutex::new(Vec::new());

/// One server tick of the gauge at `pos` (its data is `nbt`). True when clients must hear of
/// it (`sendData`); `nbt` is saved either way.
pub fn tick(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], nbt: &mut Compound) -> bool {
    let now = level.game_time(&*host).unwrap_or(0);
    let o = Orientation::of(&*host, level, pos);
    let mut ps = Panels::load(nbt);
    let mut sync = false;
    let phase = (pos[0] * 31 + pos[1] * 17 + pos[2] * 7).rem_euclid(40) as i64;
    // `FactoryPanelBlockEntity.lazyTick` (every 10 ticks).
    if (now + phase) % 10 == 0 {
        if ps.active() == 0 {
            EMPTY.lock().unwrap().push((level.dimension_id().to_owned(), pos));
        }
        let should = restocked_packager(&*host, level, pos, o).is_some();
        if ps.restocker != should {
            ps.restocker = should;
            sync = true;
        }
    }
    for slot in Slot::ALL {
        if !ps.get(slot).active {
            continue;
        }
        // `lazyTick` (every 40 ticks): `checkForRedstoneInput`.
        if (now + phase) % 40 == 0 && super::support::check_redstone_input(host, level, &mut ps, slot) {
            sync = true;
        }
        sync |= tick_storage_monitor(host, level, pos, o, &mut ps, slot, now);
        sync |= tick_requests(host, level, pos, o, &mut ps, slot, now);
    }
    ps.save(nbt);
    sync
}

/// The restocker's promise queue, read from its panel.
fn restocker_queue(host: &dyn Host, p: &Panel) -> PromiseQueue {
    p.promises.as_ref().map(|c| PromiseQueue::load(host, c)).unwrap_or_default()
}

fn store_queue(host: &dyn Host, p: &mut Panel, q: &PromiseQueue) {
    p.promises = Some(q.save(host));
}

/// `getUnloadedLinks`.
fn unloaded_links(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], o: Orientation, ps: &Panels, p: &Panel, now: i64) -> i32 {
    if ps.restocker {
        return i32::from(restocked_packager(&*host, level, pos, o).is_none());
    }
    logistics::unloaded_link_count(&*host, p.network, now)
}

/// `getLevelInStorage` (and, on a restocker, the arrivals that settle its promises).
fn level_in_storage(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], o: Orientation, ps: &mut Panels, slot: Slot) -> i32 {
    let Some(filter) = ps.get(slot).filter_stack(&*host) else { return 0 };
    if !ps.restocker {
        let id = ps.get(slot).network;
        return net::summary(host, id, false).summary.count_of(&filter);
    }
    let Some(p) = restocked_packager(&*host, level, pos, o) else { return 0 };
    let s = packager::summary(host, level, p);
    let came = arrivals(&*host, slot.index() as u8 + 2, level.dimension_id(), p, &s);
    if !came.is_empty() {
        let panel = ps.get_mut(slot);
        let mut q = restocker_queue(&*host, panel);
        for (stack, n) in &came {
            q.item_entered_system(&*host, stack, *n);
        }
        store_queue(&*host, panel, &q);
    }
    s.count_of(&filter)
}

/// `getPromised` (clearing them first when the screen asked).
fn promised(host: &mut dyn ServerHost, ps: &mut Panels, slot: Slot) -> i32 {
    let restocker = ps.restocker;
    let panel = ps.get_mut(slot);
    let Some(item) = panel.filter_stack(&*host) else { return 0 };
    let expiry = panel.expiry_ticks();
    let force = std::mem::take(&mut panel.force_clear);
    if force {
        panel.timer = REQUEST_INTERVAL / 2;
    }
    if restocker {
        let mut q = restocker_queue(&*host, panel);
        if force {
            q.force_clear(&*host, &item);
        }
        let n = q.total_promised_and_remove_expired(&*host, &item, expiry);
        store_queue(&*host, panel, &q);
        return n;
    }
    let h: &dyn ServerHost = &*host;
    net::promises(h, panel.network, |q| {
        if force {
            q.force_clear(h, &item);
        }
        q.total_promised_and_remove_expired(h, &item, expiry)
    })
    .unwrap_or(0)
}

/// `tickStorageMonitor`. True when something clients see changed.
fn tick_storage_monitor(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], o: Orientation, ps: &mut Panels, slot: Slot, now: i64) -> bool {
    let p = ps.get(slot).clone();
    let filter = p.filter_stack(&*host);
    let unloaded = unloaded_links(host, level, pos, o, ps, &p, now);
    if !ps.restocker && unloaded == 0 && p.last_unloaded != 0 {
        logistics::invalidate(p.network);
    }
    if !ps.restocker && filter.is_some() {
        watch(p.network, now);
    }
    let in_storage = level_in_storage(host, level, pos, o, ps, slot);
    let promised = promised(host, ps, slot);
    let demand = filter.as_ref().map_or(0, |f| ps.get(slot).demand(max_stack(&*host, f)));
    let should_satisfy = filter.is_none() || in_storage >= demand;
    let should_promise = filter.is_none() || in_storage + promised >= demand;
    let should_wait = unloaded > 0;
    let panel = ps.get_mut(slot);
    if panel.last_level == in_storage
        && panel.last_promised == promised
        && panel.last_unloaded == unloaded
        && panel.satisfied == should_satisfy
        && panel.promised_satisfied == should_promise
        && panel.waiting == should_wait
    {
        return false;
    }
    if !panel.satisfied && should_satisfy && demand > 0 {
        crate::fx::play_at_block(host, level, crate::fx::sounds::CONFIRM, pos, 0.075, 1.0);
        crate::fx::play_at_block(host, level, crate::fx::sounds::CONFIRM_2, pos, 0.125, 0.575);
    }
    let notify = panel.satisfied != should_satisfy;
    panel.last_level = in_storage;
    panel.satisfied = should_satisfy;
    panel.last_promised = promised;
    panel.promised_satisfied = should_promise;
    panel.last_unloaded = unloaded;
    panel.waiting = should_wait;
    if notify {
        super::support::notify_redstone_outputs(host, level, pos, ps, slot);
    }
    true
}

/// `tickRequests`. True when clients must hear of it.
fn tick_requests(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], o: Orientation, ps: &mut Panels, slot: Slot, now: i64) -> bool {
    let restocker = ps.restocker;
    {
        let p = ps.get(slot);
        if p.targeted_by.is_empty() && !restocker {
            return false;
        }
    }
    if restocker {
        let panel = ps.get_mut(slot);
        if panel.promises.is_some() {
            let mut q = restocker_queue(&*host, panel);
            if !q.is_empty() {
                q.tick();
                store_queue(&*host, panel, &q);
            }
        }
    }
    {
        let panel = ps.get_mut(slot);
        if panel.satisfied || panel.promised_satisfied || panel.waiting || panel.redstone_powered {
            return false;
        }
        if panel.timer > 0 {
            panel.timer = panel.timer.min(REQUEST_INTERVAL) - 1;
            return false;
        }
        panel.timer = REQUEST_INTERVAL;
        if panel.recipe_address.trim().is_empty() {
            return false;
        }
    }
    if restocker {
        try_restock(host, level, pos, o, ps, slot, now);
        return false;
    }
    request_ingredients(host, level, pos, ps, slot, now);
    false
}

/// `tryRestock`: the items missing up to the target, at most nine stacks, from the network
/// (not from the packager's own inventory) to the address.
fn try_restock(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], o: Orientation, ps: &mut Panels, slot: Slot, now: i64) {
    let Some(item) = ps.get(slot).filter_stack(&*host) else { return };
    let Some(p) = restocked_packager(&*host, level, pos, o) else { return };
    let Some(inv) = packager_inventory(&*host, level, p) else { return };
    let me = PanelPos { pos, slot };
    let network = ps.get(slot).network;
    let available = logistics::stock_of_ignoring(host, network, &item, Some(&inv), now);
    if available == 0 {
        send_effect(host, level, me, me, false);
        return;
    }
    let in_storage = level_in_storage(host, level, pos, o, ps, slot);
    let promised = promised(host, ps, slot);
    let max = max_stack(&*host, &item);
    let demand = ps.get(slot).demand(max);
    let amount = (demand - promised - in_storage).clamp(0, max * 9);
    let ordered = Big { stack: item, count: amount.min(available) };
    let order = Order::simple(vec![ordered.clone()]);
    send_effect(host, level, me, me, true);
    let address = ps.get(slot).recipe_address.clone();
    if broadcast_ignoring(host, network, RequestType::Restock, &order, &inv, &address, now) {
        let panel = ps.get_mut(slot);
        let mut q = restocker_queue(&*host, panel);
        q.add(&*host, Promise { ticks_existed: 0, promised: ordered });
        store_queue(&*host, panel, &q);
    }
}

/// `broadcastPackageRequest(freq, kind, order, ignoredHandler, address)`.
fn broadcast_ignoring(host: &mut dyn ServerHost, id: u128, kind: RequestType, order: &Order, ignore: &(String, [i32; 3]), address: &str, now: i64) -> bool {
    if order.stacks.is_empty() {
        return false;
    }
    let found = logistics::find_packagers_ignoring(host, id, order, Some(ignore), address, now);
    for p in &found {
        let Some(level) = host.level(&p.dim) else { continue };
        if packager::is_too_busy(&*host, level, p.packager, kind.limit()) {
            return false;
        }
    }
    logistics::perform(host, found);
    logistics::invalidate(id);
    true
}

/// One input item of a recipe gauge, summed over its connections (`ItemStackConnections`).
struct Need {
    item: Option<ItemStack>,
    from: Vec<PanelPos>,
    total: i32,
}

/// `tickRequests` of a recipe gauge: when every input gauge's network has its amount, one
/// order per network goes to the address (with the recipe, when one is set), and the gauge's
/// own network is promised the output.
fn request_ingredients(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], ps: &mut Panels, slot: Slot, now: i64) {
    let me = PanelPos { pos, slot };
    let conns = ps.get(slot).targeted_by.clone();
    let mut consolidated: Vec<(u128, Vec<Need>)> = Vec::new();
    for c in &conns {
        let Some(source) = panel_at(&*host, level, c.from, Some((pos, &*ps))) else { return };
        let item = source.filter_stack(&*host);
        let net_entry = match consolidated.iter().position(|(n, _)| *n == source.network) {
            Some(i) => i,
            None => {
                consolidated.push((source.network, Vec::new()));
                consolidated.len() - 1
            }
        };
        let needs = &mut consolidated[net_entry].1;
        let found = needs.iter().position(|n| match (&item, &n.item) {
            (Some(a), Some(b)) => same(a, b),
            (None, None) => true,
            _ => false,
        });
        match found {
            Some(i) => {
                needs[i].from.push(c.from);
                needs[i].total += c.amount;
            }
            // An input with no item can't be ordered: it fails below.
            None => needs.push(Need { item, from: vec![c.from], total: c.amount }),
        }
    }
    let mut failed = false;
    let mut to_request: Vec<(u128, Vec<Big>)> = Vec::new();
    for (network, needs) in &consolidated {
        let summary = net::summary(host, *network, true).summary;
        for n in needs {
            let ok = n.total != 0 && n.item.as_ref().is_some_and(|i| summary.count_of(i) >= n.total);
            if ok && let Some(item) = &n.item {
                match to_request.iter_mut().find(|(i, _)| i == network) {
                    Some((_, l)) => l.push(Big { stack: item.clone(), count: n.total }),
                    None => to_request.push((*network, vec![Big { stack: item.clone(), count: n.total }])),
                }
            } else {
                failed = true;
            }
            for f in &n.from {
                send_effect(host, level, *f, me, ok);
            }
        }
    }
    if failed {
        return;
    }
    // `PackageOrderWithCrafts.singleRecipe` of the arrangement, one of each cell.
    let craft = ps.get(slot).craft.clone();
    let crafts: Vec<(Vec<Option<Big>>, i32)> = if craft.is_empty() {
        Vec::new()
    } else {
        let cells = craft
            .iter()
            .map(|c| {
                ItemStack::from_nbt(&*host, c).filter(|s| s.count() > 0).map(|mut s| {
                    let _ = s.set_count(1);
                    Big { stack: s, count: 1 }
                })
            })
            .collect();
        vec![(cells, 1)]
    };
    let address = ps.get(slot).recipe_address.clone();
    let mut requests = Vec::new();
    for (network, stacks) in to_request {
        let order = Order { stacks, crafts: crafts.clone() };
        requests.push((network, logistics::find_packagers(host, network, &order, &address, now)));
    }
    for (_, found) in &requests {
        for p in found {
            let Some(l) = host.level(&p.dim) else { continue };
            if packager::is_too_busy(&*host, l, p.packager, RequestType::Restock.limit()) {
                return;
            }
        }
    }
    for (network, found) in requests {
        logistics::perform(host, found);
        logistics::invalidate(network);
    }
    let p = ps.get(slot);
    if let Some(filter) = p.filter_stack(&*host) {
        let output = p.recipe_output;
        let h: &dyn ServerHost = &*host;
        let _ = net::promises(h, p.network, |q| {
            q.add(h, Promise { ticks_existed: 0, promised: Big { stack: filter, count: output } });
        });
    }
}

// --- Connections. ---

/// `addConnection`: the panel at `to` takes `from` as an input (or a link, through
/// [`super::support`]). Both gauges are saved and synced.
pub fn add_connection(host: &mut dyn ServerHost, level: LevelRef, to: PanelPos, from: PanelPos) {
    if super::support::is_support(&*host, level, from.pos) {
        super::support::connect_link(host, level, to, from);
        return;
    }
    let Some(target) = panels_at(&*host, level, to.pos) else { return };
    if target.restocker || !target.get(to.slot).active || target.get(to.slot).targeted_by.len() >= MAX_INPUTS {
        return;
    }
    if panel_at(&*host, level, from, None).is_none() {
        return;
    }
    if to.pos == from.pos {
        let _ = edit(host, level, to.pos, |_, ps| {
            if !ps.get(from.slot).targeting.contains(&to) {
                ps.get_mut(from.slot).targeting.push(to);
            }
            if ps.get(to.slot).find_by(from).is_none() {
                ps.get_mut(to.slot).targeted_by.push(Conn::new(from));
            }
        });
        return;
    }
    let _ = edit(host, level, from.pos, |_, ps| {
        if !ps.get(from.slot).targeting.contains(&to) {
            ps.get_mut(from.slot).targeting.push(to);
        }
    });
    let _ = edit(host, level, to.pos, |_, ps| {
        if ps.get(to.slot).find_by(from).is_none() {
            ps.get_mut(to.slot).targeted_by.push(Conn::new(from));
        }
    });
}

/// `disconnectAll` of the panel at `at`, whose own data is `ps` (the caller saves it): the
/// gauges it feeds and that feed it forget it, and its links let go.
pub fn disconnect_all(host: &mut dyn ServerHost, level: LevelRef, at: PanelPos, ps: &mut Panels) {
    super::support::disconnect_all_links(host, level, at, ps);
    let p = ps.get(at.slot).clone();
    for c in &p.targeted_by {
        if c.from.pos == at.pos {
            let t = &mut ps.get_mut(c.from.slot).targeting;
            t.retain(|x| *x != at);
            continue;
        }
        let _ = edit(host, level, c.from.pos, |_, other| {
            other.get_mut(c.from.slot).targeting.retain(|x| *x != at);
        });
    }
    for t in &p.targeting {
        if t.pos == at.pos {
            ps.get_mut(t.slot).targeted_by.retain(|c| c.from != at);
            continue;
        }
        let _ = edit(host, level, t.pos, |_, other| {
            other.get_mut(t.slot).targeted_by.retain(|c| c.from != at);
        });
    }
    let me = ps.get_mut(at.slot);
    me.targeted_by.clear();
    me.targeting.clear();
}

/// `addPanel`: a new panel in an empty slot, on network `freq` (a new one when None).
pub fn add_panel(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], slot: Slot, freq: Option<u128>) -> bool {
    let now = game_time(&*host);
    let added = edit(host, level, pos, |_, ps| {
        let p = ps.get_mut(slot);
        if p.active {
            return false;
        }
        *p = Panel::default();
        p.active = true;
        p.network = freq.unwrap_or_else(|| logistics::random_uuid(now as u64 ^ ((pos[0] as u64) << 40) ^ ((pos[2] as u64) << 8) ^ slot.index() as u64));
        true
    })
    .unwrap_or(false);
    if added {
        let count = panels_at(&*host, level, pos).map_or(0, |p| p.active());
        if count > 1 {
            // The block's place sound, quieter and lower.
            let _ = level.play_sound(host, "minecraft:block.copper.place", pos.map(|v| f64::from(v) + 0.5), mod_api::SoundSource::Blocks, 1.0, 0.8);
        }
    }
    added
}

/// `removePanel`: the panel goes, its connections with it.
pub fn remove_panel(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], slot: Slot) -> bool {
    let Some(mut ps) = panels_at(&*host, level, pos) else { return false };
    if !ps.get(slot).active {
        return false;
    }
    disconnect_all(host, level, PanelPos { pos, slot }, &mut ps);
    ps.get_mut(slot).disable();
    let left = ps.active();
    let Some(e) = host.block_entity(level, pos) else { return false };
    let Some(mut data) = e.data(&*host) else { return false };
    ps.save(&mut data);
    let _ = e.replace_data(host, data);
    crate::features::shared().kinetics.sync(level.dimension_id(), pos);
    if left > 0 {
        let _ = level.play_sound(host, "minecraft:block.copper.break", pos.map(|v| f64::from(v) + 0.5), mod_api::SoundSource::Blocks, 1.0, 0.8);
    }
    true
}

/// A block entity going away (`remove`): every active panel disconnects. `ps` is its last data.
pub fn removed(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], mut ps: Panels) {
    for slot in Slot::ALL {
        if ps.get(slot).active {
            disconnect_all(host, level, PanelPos { pos, slot }, &mut ps);
        }
    }
}

/// A short text for messages: an item's name.
pub fn item_name(host: &dyn Host, stack: Option<&ItemStack>) -> Text {
    match stack {
        Some(s) => s.display_name(host).unwrap_or_else(|| Text::literal(s.item().id(host))),
        None => Text::literal(""),
    }
}

/// `moveTo`: the panel at `from` moves to `to` (an empty slot of a gauge in the same
/// orientation, or air, where a gauge is placed), its connections following it.
pub fn move_to(host: &mut dyn ServerHost, level: LevelRef, from: PanelPos, to: PanelPos, player: PlayerRef) {
    if panel_at(&*host, level, to, None).is_some() {
        return;
    }
    let Some(state) = level.block_state(&*host, from.pos) else { return };
    let Some(existing) = level.block_state(&*host, to.pos) else { return };
    let other_gauge = is_gauge(&*host, level, to.pos);
    let air = level.block(&*host, to.pos).is_some_and(|b| b.id(&*host) == "minecraft:air");
    if !air && !other_gauge {
        return;
    }
    if other_gauge && Orientation::of(&*host, level, to.pos) != Orientation::of(&*host, level, from.pos) {
        let _ = existing;
        return;
    }
    let Some(ps) = panels_at(&*host, level, from.pos) else { return };
    let moving = ps.get(from.slot).clone();
    if !moving.active {
        return;
    }
    let near = |p: [i32; 3]| (0..3).map(|i| f64::from(p[i] - to.pos[i]).powi(2)).sum::<f64>() < 24.0 * 24.0;
    if !moving.targeted_by.iter().all(|c| near(c.from.pos)) || !moving.targeting.iter().all(|t| near(t.pos)) {
        return;
    }
    if !other_gauge {
        let _ = level.set_block(host, to.pos, state, mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS);
    }
    let placed = edit(host, level, to.pos, |_, ps| {
        *ps.get_mut(to.slot) = moving.clone();
        true
    })
    .unwrap_or(false);
    if !placed {
        return;
    }
    let _ = edit(host, level, from.pos, |_, ps| ps.get_mut(from.slot).disable());
    for t in &moving.targeting {
        let _ = edit(host, level, t.pos, |_, other| {
            for c in other.get_mut(t.slot).targeted_by.iter_mut() {
                if c.from == from {
                    c.from = to;
                }
            }
        });
    }
    for c in &moving.targeted_by {
        let _ = edit(host, level, c.from.pos, |_, other| {
            for t in other.get_mut(c.from.slot).targeting.iter_mut() {
                if *t == from {
                    *t = to;
                }
            }
        });
    }
    let text = crate::ui::colored(crate::ui::lang("factory_panel.relocated"), 0x55FF55, false);
    let _ = player.action_bar(host, text);
    let _ = level.play_sound(host, "minecraft:block.copper.break", to.pos.map(|v| f64::from(v) + 0.5), mod_api::SoundSource::Blocks, 1.0, 1.0);
}

/// `FactoryPanelConfigurationPacket` as the screen sends it.
pub struct Config {
    pub address: String,
    pub inputs: Vec<(PanelPos, i32)>,
    pub craft: Vec<Option<ItemStack>>,
    pub output: i32,
    pub promise_interval: i32,
    pub remove: Option<PanelPos>,
    pub clear_promises: bool,
    pub reset: bool,
    pub redstone_reset: bool,
}

/// `FactoryPanelConfigurationPacket.applySettings`.
pub fn configure(host: &mut dyn ServerHost, level: LevelRef, at: PanelPos, c: Config) {
    let craft: Vec<Compound> = c
        .craft
        .iter()
        .map(|s| s.as_ref().and_then(|s| s.to_nbt(&*host)).unwrap_or_default())
        .collect();
    let mut ps = match panels_at(&*host, level, at.pos) {
        Some(ps) if ps.get(at.slot).active => ps,
        _ => return,
    };
    {
        let p = ps.get_mut(at.slot);
        p.recipe_address = if c.reset { String::new() } else { c.address.clone() };
        p.recipe_output = if c.reset { 1 } else { c.output.max(1) };
        p.promise_clearing_interval = if c.reset { -1 } else { c.promise_interval };
        p.craft = if c.reset { Vec::new() } else { craft };
    }
    let mut remove_from_source = None;
    if c.reset {
        ps.get_mut(at.slot).force_clear = true;
        disconnect_all(host, level, at, &mut ps);
        let p = ps.get_mut(at.slot);
        p.filter = Compound::new();
        p.count = 0;
    } else if c.redstone_reset {
        super::support::disconnect_all_links(host, level, at, &mut ps);
    } else {
        let p = ps.get_mut(at.slot);
        for (from, amount) in &c.inputs {
            if let Some(i) = p.find_by(*from) {
                p.targeted_by[i].amount = *amount;
            }
        }
        if let Some(r) = c.remove {
            p.targeted_by.retain(|x| x.from != r);
            if r.pos == at.pos {
                ps.get_mut(r.slot).targeting.retain(|x| *x != at);
            } else {
                remove_from_source = Some(r);
            }
        }
        if c.clear_promises {
            ps.get_mut(at.slot).force_clear = true;
        }
    }
    let Some(e) = host.block_entity(level, at.pos) else { return };
    let Some(mut data) = e.data(&*host) else { return };
    ps.save(&mut data);
    let _ = e.replace_data(host, data);
    crate::features::shared().kinetics.sync(level.dimension_id(), at.pos);
    if let Some(r) = remove_from_source {
        let _ = edit(host, level, r.pos, |_, other| other.get_mut(r.slot).targeting.retain(|x| *x != at));
    }
}

/// `FactoryPanelSetItemMenu` closing: the ghost item becomes the panel's filter.
pub fn set_filter(host: &mut dyn ServerHost, level: LevelRef, at: PanelPos, stack: Option<ItemStack>) {
    let saved = stack.and_then(|mut s| {
        let _ = s.set_count(1);
        s.to_nbt(&*host)
    });
    let _ = edit(host, level, at.pos, |_, ps| {
        let p = ps.get_mut(at.slot);
        if p.active && !p.has_filter() {
            p.filter = saved.unwrap_or_default();
        }
    });
}
