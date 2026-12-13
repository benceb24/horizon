//! The chain conveyor's server side (`ChainConveyorBlockEntity.tick` and its connection,
//! removal and package hooks).
//!
//! The routing tables and the ports registered on each conveyor (`routingTable`, `loopPorts`,
//! `travelPorts`) are kept in memory as Create keeps them: ports register again every 10 ticks
//! (`PackagePortBlockEntity.lazyTick`) and table entries time out, so a reload loses nothing.
//! Packages, chains and `reversed` are in the block entity's data ([`super::chain`]).
//!
//! Clients don't tick block entities: each change of the packages is sent with the game time
//! (`HorizonSent`) and clients move them on at the conveyor's speed from there.

use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::{BlockEntityTickEvent, Compound, Host, ItemStack, LevelRef, ServerHost, Tag};

use super::chain::{self, Conveyor, Pkg, Pos, RoutingTable, Stats, neg};
use crate::kinetics::world::{get_f32, get_i32};

pub const PATH: &str = "chain_conveyor";
pub const ID: &str = "create:chain_conveyor";

/// A port registered on a conveyor (`ConnectedPort`): where along the wheel or chain it takes
/// packages, the chain (None: the wheel) and its address filter.
#[derive(Clone, Debug, PartialEq)]
pub struct Port {
    pub chain_pos: f32,
    pub connection: Option<Pos>,
    pub filter: String,
}

type Key = (String, Pos);

/// `routingTable` per conveyor.
static ROUTING: Mutex<Option<HashMap<Key, RoutingTable>>> = Mutex::new(None);
/// `loopPorts` and `travelPorts` per conveyor, by the port's offset from it.
static PORTS: Mutex<Option<HashMap<Key, Vec<(Pos, Port)>>>> = Mutex::new(None);
/// Conveyors whose chains were checked since they loaded (`checkInvalid`).
static CHECKED: Mutex<Option<HashMap<Key, i64>>> = Mutex::new(None);

fn key(level: LevelRef, pos: Pos) -> Key {
    (level.dimension_id().to_owned(), pos)
}

pub fn with_routing<R>(level: LevelRef, pos: Pos, f: impl FnOnce(&mut RoutingTable) -> R) -> R {
    let mut g = ROUTING.lock().unwrap();
    f(g.get_or_insert_with(HashMap::new).entry(key(level, pos)).or_default())
}

/// `ChainConveyorFrogportTarget.register`'s write: the port at `port_off` from the conveyor.
pub fn register_port(level: LevelRef, pos: Pos, port_off: Pos, port: Port) {
    with_routing(level, pos, |t| t.receive_port_info(&port.filter, port.connection.unwrap_or([0, 0, 0])));
    let mut g = PORTS.lock().unwrap();
    let list = g.get_or_insert_with(HashMap::new).entry(key(level, pos)).or_default();
    list.retain(|(o, _)| *o != port_off);
    list.push((port_off, port));
}

/// `deregister`: the port goes, and its own route with it.
pub fn deregister_port(level: LevelRef, pos: Pos, port_off: Pos, filter: Option<&str>) {
    if let Some(list) = PORTS.lock().unwrap().get_or_insert_with(HashMap::new).get_mut(&key(level, pos)) {
        list.retain(|(o, _)| *o != port_off);
    }
    if let Some(filter) = filter {
        with_routing(level, pos, |t| {
            t.entries.retain(|e| !(e.end_of_route && e.port == filter));
            t.changed = true;
        });
    }
}

fn ports(level: LevelRef, pos: Pos) -> Vec<(Pos, Port)> {
    PORTS.lock().unwrap().get_or_insert_with(HashMap::new).get(&key(level, pos)).cloned().unwrap_or_default()
}

fn add(a: Pos, b: Pos) -> Pos {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub fn is_conveyor(host: &dyn Host, level: LevelRef, pos: Pos) -> bool {
    level.block(host, pos).is_some_and(|b| b.id(host) == ID)
}

/// The conveyor at `pos` from its data (None when there is none, or its data is checked out:
/// it is ticking).
pub fn load(host: &dyn Host, level: LevelRef, pos: Pos) -> Option<(Conveyor, Compound)> {
    if !is_conveyor(host, level, pos) {
        return None;
    }
    let data = host.block_entity(level, pos)?.data(host)?;
    Some((Conveyor::load(&data), data))
}

/// Changes the conveyor at `pos` (not the one ticking), saves and sends it.
pub fn edit<R>(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    f: impl FnOnce(&mut Conveyor, f32) -> Option<R>,
) -> Option<R> {
    let (mut c, data) = load(&*host, level, pos)?;
    let speed = get_f32(&data, crate::kinetics::world::SPEED);
    let out = f(&mut c, speed)?;
    let mut write = Compound::new();
    c.save(&mut write);
    write.insert(chain::SENT.into(), Tag::Long(level.game_time(&*host).unwrap_or(0)));
    let entity = host.block_entity(level, pos)?;
    let _ = entity.merge_data(host, write);
    crate::features::shared().kinetics.sync(level.dimension_id(), pos);
    Some(out)
}

/// `chainConveyorCapacity` check for a port's export (`canAcceptPackagesFor`).
pub fn can_accept_for(host: &dyn Host, level: LevelRef, pos: Pos, connection: Option<Pos>) -> bool {
    let Some((c, _)) = load(host, level, pos) else { return false };
    match connection {
        None => c.can_accept_more(),
        Some(off) => load(host, level, add(pos, off)).is_some_and(|(o, _)| o.can_accept_more()),
    }
}

/// The world position of a point on the conveyor at `pos` (`getPackagePosition`).
pub fn point(host: &dyn Host, level: LevelRef, pos: Pos, chain_pos: f32, connection: Option<Pos>) -> Option<[f64; 3]> {
    match connection {
        None => Some(chain::package_position(pos, chain_pos, None)),
        Some(off) => {
            let (c, data) = load(host, level, pos)?;
            if !c.connections.contains(&off) {
                return None;
            }
            let reversed = reversed_now(&data, c.reversed);
            let s = chain::stats(pos, off, reversed);
            Some(chain::package_position(pos, chain_pos, Some(&s)))
        }
    }
}

/// `reversed` as `prepareStats` leaves it: the speed's sign while it turns.
pub fn reversed_now(data: &Compound, saved: bool) -> bool {
    let speed = get_f32(data, crate::kinetics::world::SPEED);
    if speed != 0.0 { speed < 0.0 } else { saved }
}

/// The conveyor's server tick.
pub fn tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
    let Some(level) = host.level(host.dimension()) else { return };
    let pos = event.pos;
    let nbt = &mut event.entity.nbt;
    let mut c = Conveyor::load(nbt);
    let before = c.clone();
    let time = level.game_time(&*host).unwrap_or(0);
    let mut changed = false;
    let mut sync = false;

    // `checkInvalid` / `removeInvalidConnections`: a chain whose other end is gone or doesn't
    // link back goes (once after loading, then every 2 seconds).
    let due = {
        let mut g = CHECKED.lock().unwrap();
        let m = g.get_or_insert_with(HashMap::new);
        let k = key(level, pos);
        let last = m.get(&k).copied();
        if last.is_none_or(|t| time - t >= 40 || time < t) {
            m.insert(k, time);
            true
        } else {
            false
        }
    };
    if due {
        let keep: Vec<Pos> = c
            .connections
            .iter()
            .copied()
            .filter(|off| {
                let other = add(pos, *off);
                if !level.is_loaded(&*host, other) {
                    return true;
                }
                load(&*host, level, other).is_some_and(|(o, _)| o.connections.contains(&neg(*off)))
            })
            .collect();
        if keep.len() != c.connections.len() {
            for gone in c.connections.iter().filter(|o| !keep.contains(o)) {
                for p in c.travelling.iter().filter(|(t, _)| t == gone).flat_map(|(_, l)| l.clone()) {
                    drop_package(host, level, pos, &c, &p, Some(*gone));
                }
            }
            c.travelling.retain(|(t, _)| keep.contains(t));
            c.connections = keep;
            crate::features::shared().kinetics.changed(level.dimension_id(), pos);
            sync = true;
        }
    }

    let speed_rpm = get_f32(nbt, crate::kinetics::world::SPEED);
    let speed = speed_rpm / 360.0;
    let radius = 1.5f32;
    let distance_per_tick = speed.abs();
    let degrees_per_tick = speed / (std::f32::consts::PI * radius) * 360.0;
    let reversed_before = c.reversed;
    if speed != 0.0 {
        c.reversed = speed < 0.0;
    }
    let stats: HashMap<Pos, Stats> = c.connections.iter().map(|off| (*off, chain::stats(pos, *off, c.reversed))).collect();

    // Routing: tick, and tell the neighbours.
    let advertise = with_routing(level, pos, |t| {
        t.tick();
        let due = t.should_advertise();
        if due {
            t.changed = false;
            t.last_update = 0;
        }
        due.then(|| t.clone())
    });
    if let Some(table) = advertise {
        for off in &c.connections {
            let other = add(pos, *off);
            if is_conveyor(&*host, level, other) {
                with_routing(level, other, |o| table.advertise_to(*off, o));
            }
        }
    }

    if speed != 0.0 {
        // Turning the other way: travelling packages go to the other end's list.
        if reversed_before != c.reversed {
            let travelling = std::mem::take(&mut c.travelling);
            let mut kept = Vec::new();
            for (target, list) in travelling {
                let other = add(pos, target);
                if !is_conveyor(&*host, level, other) {
                    kept.push((target, list));
                    continue;
                }
                // `ChainConveyorPackage` positions count from the other end now.
                let length = chain::stats(pos, target, reversed_before).length;
                let moved: Vec<Pkg> = list.into_iter().map(|mut p| {
                    p.pos = length - p.pos;
                    p
                }).collect();
                let back = neg(target);
                let ok = edit(host, level, other, |o, _| {
                    for p in &moved {
                        o.add_travelling(p.clone(), back);
                    }
                    Some(())
                });
                if ok.is_none() {
                    kept.push((target, moved));
                }
            }
            c.travelling = kept;
            sync = true;
        }

        // A port that is gone is forgotten (`deregister` from its `destroy`).
        let mut my_ports = ports(level, pos);
        let before_ports = my_ports.len();
        my_ports.retain(|(off, _)| super::port::is_port(&*host, level, add(pos, *off)));
        if my_ports.len() != before_ports {
            for (off, _) in ports(level, pos) {
                if !my_ports.iter().any(|(o, _)| *o == off) {
                    deregister_port(level, pos, off, None);
                }
            }
        }

        // Travelling packages.
        let mut travelling = std::mem::take(&mut c.travelling);
        for (target, list) in travelling.iter_mut() {
            let Some(s) = stats.get(target).copied() else { continue };
            let mut i = 0;
            'boxes: while i < list.len() {
                let prev = list[i].pos;
                let now = (prev + distance_per_tick).min(s.length);
                list[i].pos = now;
                let anticipate = (now + distance_per_tick * 4.0).min(s.length);
                for (port_off, port) in &my_ports {
                    if prev > port.chain_pos || port.connection != Some(*target) {
                        continue;
                    }
                    let not_yet = now < port.chain_pos;
                    if not_yet && anticipate < port.chain_pos {
                        continue;
                    }
                    if !chain::matches(&list[i].item, &port.filter) {
                        continue;
                    }
                    let at = add(pos, *port_off);
                    if not_yet {
                        super::port::anticipate(host, level, at);
                    } else if super::port::catch(host, level, at, &list[i].item) {
                        list.remove(i);
                        sync = true;
                        continue 'boxes;
                    }
                }
                if list[i].pos >= s.length {
                    let other = add(pos, *target);
                    let mut p = list[i].clone();
                    p.pos = chain::wrap_angle(s.tangent + 180.0 + 70.0 * if c.reversed { -1.0 } else { 1.0 });
                    if edit(host, level, other, |o, _| {
                        o.looping.push(p.clone());
                        Some(())
                    })
                    .is_some()
                    {
                        list.remove(i);
                        sync = true;
                        continue;
                    }
                }
                i += 1;
            }
        }
        c.travelling = travelling;

        // Looping packages.
        let mut i = 0;
        'looping: while i < c.looping.len() {
            let prev = c.looping[i].pos;
            let now = chain::wrap_angle(prev + degrees_per_tick);
            c.looping[i].pos = now;
            let anticipate = chain::wrap_angle(now + degrees_per_tick * 4.0);
            for (port_off, port) in &my_ports {
                if port.connection.is_some() {
                    continue;
                }
                let not_yet = !chain::loop_threshold_crossed(now, prev, port.chain_pos, c.reversed);
                if not_yet && !chain::loop_threshold_crossed(anticipate, prev, port.chain_pos, c.reversed) {
                    continue;
                }
                if !chain::matches(&c.looping[i].item, &port.filter) {
                    continue;
                }
                let at = add(pos, *port_off);
                if not_yet {
                    super::port::anticipate(host, level, at);
                } else if super::port::catch(host, level, at, &c.looping[i].item) {
                    c.looping.remove(i);
                    sync = true;
                    continue 'looping;
                }
            }
            let exit = with_routing(level, pos, |t| t.exit_for(&c.looping[i].item));
            for off in c.connections.clone() {
                let other = add(pos, off);
                if load(&*host, level, other).is_some_and(|(o, _)| !o.can_accept_from_other()) {
                    continue;
                }
                let Some(s) = stats.get(&off) else { continue };
                if chain::loop_threshold_crossed(now, prev, s.tangent, c.reversed) && exit == off {
                    let mut p = c.looping.remove(i);
                    p.pos = 0.0;
                    c.travelling_mut(off).push(p);
                    sync = true;
                    continue 'looping;
                }
            }
            i += 1;
        }
        c.travelling.retain(|(t, l)| !l.is_empty() || c.connections.contains(t));
    }

    // Clients are sent the packages when they change, and every second while some move (they
    // drift a little with float steps); also when the speed changes.
    let last_sent = match nbt.get(&chain::SENT.into()) {
        Some(Tag::Long(t)) => *t,
        _ => i64::MIN / 2,
    };
    let sent_speed = get_f32(nbt, "HorizonSentSpeed");
    if speed != 0.0 && c.package_count() > 0 && time - last_sent >= 20 {
        sync = true;
    }
    if sent_speed != speed_rpm {
        sync = true;
    }
    if c != before {
        changed = true;
    }
    if sync {
        nbt.insert(chain::SENT.into(), Tag::Long(time));
        nbt.insert("HorizonSentSpeed".into(), crate::kinetics::world::f32_tag(speed_rpm));
        changed = true;
        crate::features::shared().kinetics.sync(level.dimension_id(), pos);
    }
    if changed {
        c.save(nbt);
    } else {
        *event.reply = mod_api::BlockEntityTickReply::Unchanged;
    }
}

/// `drop`: a package falls where it hangs.
fn drop_package(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, c: &Conveyor, p: &Pkg, travel: Option<Pos>) {
    let s = travel.map(|t| chain::stats(pos, t, c.reversed));
    let at = chain::package_position(pos, p.pos, s.as_ref());
    if let Some(stack) = crate::packages::boxes::package::load(&*host, Some(&Tag::Compound(p.item.clone()))) {
        let _ = level.spawn_item(host, at[0], at[1] - 0.5, at[2], stack, 10);
    }
}

/// `addConnectionTo` on both conveyors (`ChainConveyorConnectionPacket.applySettings`): true when
/// the chain was laid.
pub fn connect(host: &mut dyn ServerHost, level: LevelRef, a: Pos, b: Pos) -> bool {
    let off = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let added = edit(host, level, b, |o, _| {
        if o.connections.contains(&neg(off)) || o.connections.len() >= chain::MAX_CONNECTIONS {
            return Some(false);
        }
        o.connections.push(neg(off));
        Some(true)
    });
    if added != Some(true) {
        return false;
    }
    let added = edit(host, level, a, |o, _| {
        if o.connections.contains(&off) {
            return Some(false);
        }
        o.connections.push(off);
        Some(true)
    });
    if added != Some(true) {
        disconnect_one(host, level, b, neg(off));
        return false;
    }
    let dim = level.dimension_id().to_owned();
    crate::features::shared().kinetics.changed(&dim, a);
    crate::features::shared().kinetics.changed(&dim, b);
    true
}

/// `removeConnectionTo` on one conveyor: its travelling packages on that chain drop.
pub fn disconnect_one(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, off: Pos) {
    let dropped = edit(host, level, pos, |c, _| {
        if !c.connections.contains(&off) {
            return None;
        }
        c.connections.retain(|o| *o != off);
        let i = c.travelling.iter().position(|(t, _)| *t == off);
        let lost = i.map(|i| c.travelling.remove(i).1).unwrap_or_default();
        Some((c.clone(), lost))
    });
    if let Some((c, lost)) = dropped {
        for p in &lost {
            drop_package(host, level, pos, &c, p, Some(off));
        }
    }
    crate::features::shared().kinetics.changed(level.dimension_id(), pos);
}

/// Conveyors a creative player broke (`cancelDrops`): their chains don't drop.
pub static NO_DROPS: Mutex<Vec<Pos>> = Mutex::new(Vec::new());

/// The chain item's key, for drops (the remove hook has no host to name items by).
pub static CHAIN_KEY: std::sync::OnceLock<mod_api::ItemKey> = std::sync::OnceLock::new();

/// `destroy` / `chainDestroyed`: what a removed conveyor drops: the chains it laid (none after
/// a creative player's break) and the packages on it. Each far end drops its own end of the
/// chain on its next check (`removeInvalidConnections`).
pub fn removal_drops(pos: Pos, nbt: &Compound) -> Vec<ItemStack> {
    let c = Conveyor::load(nbt);
    let mut out = Vec::new();
    let creative = {
        let mut g = NO_DROPS.lock().unwrap();
        let had = g.contains(&pos);
        g.retain(|p| *p != pos);
        had
    };
    if !creative && let Some(key) = CHAIN_KEY.get() {
        let mut n: u32 = c.connections.iter().map(|o| chain::chain_cost(*o)).sum();
        while n > 0 {
            let k = n.min(64);
            out.extend(ItemStack::new(*key, k));
            n -= k;
        }
    }
    let items = c.looping.iter().chain(c.travelling.iter().flat_map(|(_, l)| l.iter()));
    for p in items {
        out.extend(crate::packages::boxes::package::load_known(Some(&Tag::Compound(p.item.clone()))));
    }
    out
}

pub const CHAIN_ITEM: &str = "minecraft:iron_chain";

pub fn chain_stack(host: &dyn Host, count: u32) -> Option<ItemStack> {
    let mut nbt = Compound::new();
    nbt.insert("id".into(), Tag::String(CHAIN_ITEM.into()));
    nbt.insert("count".into(), Tag::Int(count as i32));
    ItemStack::from_nbt(host, &nbt)
}

/// A player breaks the conveyor (`destroy` with `cancelDrops` in creative): its chains drop along
/// the chains, one item per point (`forPointsAlongChains`), unless the player is in creative. The
/// remove hook then leaves the chains alone ([`NO_DROPS`]).
pub fn broken_by_player(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, creative: bool) {
    NO_DROPS.lock().unwrap().push(pos);
    if creative {
        return;
    }
    let Some((c, data)) = load(&*host, level, pos) else { return };
    let reversed = reversed_now(&data, c.reversed);
    for off in &c.connections {
        let s = chain::stats(pos, *off, reversed);
        for at in chain::points_along(pos, &s, chain::chain_cost(*off)) {
            if let Some(stack) = chain_stack(&*host, 1) {
                let _ = level.spawn_item(host, at[0], at[1], at[2], stack, 10);
            }
        }
    }
}

/// `getChainsFromInventory`: whether the player has `cost` chains (the held stack, the rest
/// of the inventory, the off hand), taking them unless `simulate`.
pub fn take_chains(host: &mut dyn ServerHost, player: mod_api::PlayerRef, cost: u32, simulate: bool) -> bool {
    let Some(slots) = player.inventory_slots(&*host) else { return false };
    let selected = player.selected_slot(&*host).unwrap_or(0) as u32;
    let mut order: Vec<u32> = vec![selected];
    order.extend((0..36).filter(|i| *i != selected));
    order.push(40);
    let mut found = 0u32;
    for i in order {
        let Some((_, stack)) = slots.iter().find(|(s, _)| *s == i) else { continue };
        if stack.item().id(&*host) != CHAIN_ITEM || found >= cost {
            continue;
        }
        let count = stack.count();
        if !simulate {
            let take = (cost - found).min(count);
            let rest = (count > take).then(|| {
                let mut s = stack.clone();
                let _ = s.set_count(count - take);
                s
            });
            let _ = player.set_inventory_slot(host, i, rest);
        }
        found += count;
    }
    found >= cost
}

/// Chains given back to the player, 64 at a time (`placeItemBackInInventory`).
pub fn give_chains(host: &mut dyn ServerHost, player: mod_api::PlayerRef, mut count: u32) {
    while count > 0 {
        let n = count.min(64);
        if let Some(stack) = chain_stack(&*host, n) {
            let _ = player.give_stack(host, stack);
        }
        count -= n;
    }
}

/// The package nearest `chain_pos` on the wheel or a chain, taken off
/// (`ChainPackageInteractionPacket` removing).
pub fn take_package(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, connection: Option<Pos>, chain_pos: f32) -> Option<Compound> {
    edit(host, level, pos, |c, _| {
        let list = match connection {
            None => &mut c.looping,
            Some(off) => c.travelling.iter_mut().find(|(t, _)| *t == off).map(|(_, l)| l)?,
        };
        let mut best: Option<(usize, f32)> = None;
        for (i, p) in list.iter().enumerate() {
            let diff = match connection {
                None => chain::shortest_angle_diff(p.pos as f64, chain_pos as f64).abs(),
                Some(_) => (p.pos - chain_pos).abs(),
            };
            if best.is_none_or(|(_, d)| diff <= d) {
                best = Some((i, diff));
            }
        }
        let (i, _) = best?;
        Some(list.remove(i).item)
    })
}

/// A package hung on the wheel or a chain (`ChainPackageInteractionPacket` adding, or a port's
/// export): false when there is no room.
pub fn hang(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, connection: Option<Pos>, chain_pos: f32, item: Compound) -> bool {
    if !can_accept_for(&*host, level, pos, connection) {
        return false;
    }
    edit(host, level, pos, |c, _| {
        let p = Pkg::new(chain_pos, item);
        match connection {
            None => {
                c.looping.push(p);
                Some(true)
            }
            Some(off) => Some(c.add_travelling(p, off)),
        }
    })
    .unwrap_or(false)
}

/// What the conveyor's goggle tooltip lists (`createSummary`), for checks.
pub fn summary(level: LevelRef, pos: Pos) -> Vec<String> {
    with_routing(level, pos, |t| t.entries.iter().map(|e| format!("[{}] {}", e.distance, e.port)).collect())
}

/// The next package id for one made from saved data that had none (`get_i32` keeps it).
pub fn net_of(c: &Compound) -> i32 {
    get_i32(c, "NetID")
}
