//! Postboxes at train stations: `GlobalPackagePort`, `GlobalStation.runMailTransfer`,
//! `StationBlockEntity.attachPackagePort` / `removePackagePort`, and the run half of
//! `DeliverPackagesInstruction` and `FetchPackagesInstruction`.
//!
//! A station's ports live in its point's data in the railway graph, under Create's keys:
//! `Ports: [{Address, OfflineBuffer: {Items, Size: 18}, Primed, Pos}]`. A port whose postbox is
//! unloaded trades with its offline buffer; the postbox takes the buffer back when it next
//! attaches (`Primed`).
//!
//! Mail moves while a train stands at a station: on arrival and every 20 ticks after
//! (`Train.tick`'s `ticksSinceLastMailTransfer`). Packages in a postbox that aren't for its own
//! address go into the train's carried inventories; packages in the train go into the postbox
//! whose address they match.

use std::collections::BTreeMap;
use std::sync::Mutex;

use mod_api::{Compound, Host, HostTransaction, ItemStack, LevelRef, MovingStructureId, ServerHost, Tag, Text};

use crate::packages::boxes::package;
use crate::trains::graph::model::{EdgePoint, PointType};
use crate::trains::navigation::drive::Cx;
use crate::trains::navigation::runtime::Env;
use crate::trains::navigation::search::Discovered;
use crate::trains::navigation::state::State;
use crate::trains::station::train;

pub const PORTS: &str = "Ports";
pub const SLOTS: usize = 18;

fn pos_of(c: &Compound) -> Option<[i32; 3]> {
    match c.get(&"Pos".into()) {
        Some(Tag::IntArray(v)) if v.len() == 3 => Some([v[0], v[1], v[2]]),
        Some(Tag::Compound(p)) => {
            let g = |k: &str| match p.get(&k.into()) {
                Some(Tag::Int(n)) => Some(*n),
                _ => None,
            };
            Some([g("X")?, g("Y")?, g("Z")?])
        }
        _ => None,
    }
}

fn string(c: &Compound, k: &str) -> String {
    match c.get(&k.into()) {
        Some(Tag::String(s)) => s.to_string_lossy(),
        _ => String::new(),
    }
}

fn primed(c: &Compound) -> bool {
    matches!(c.get(&"Primed".into()), Some(Tag::Byte(b)) if *b != 0)
}

/// A station's `connectedPorts`, as saved.
pub fn ports(p: &EdgePoint) -> Vec<Compound> {
    match p.extra.get(&PORTS.into()) {
        Some(Tag::List(l)) => l
            .iter()
            .filter_map(|t| match t {
                Tag::Compound(c) => Some(c.clone()),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn set_ports(p: &mut EdgePoint, list: Vec<Compound>) {
    p.extra.insert(PORTS.into(), Tag::List(list.into_iter().map(Tag::Compound).collect()));
}

/// The addresses of a station's ports.
pub fn addresses(p: &EdgePoint) -> Vec<String> {
    ports(p).iter().map(|c| string(c, "Address")).collect()
}

/// An `ItemStackHandler(18)`'s NBT: `{Items: [{Slot, ..}], Size}`.
fn buffer_tag(host: &dyn Host, slots: &[Option<ItemStack>]) -> Tag {
    let mut items = Vec::new();
    for (i, s) in slots.iter().enumerate() {
        if let Some(s) = s
            && let Some(mut c) = s.to_nbt(host)
        {
            c.insert("Slot".into(), Tag::Int(i as i32));
            items.push(Tag::Compound(c));
        }
    }
    let mut c = Compound::new();
    c.insert("Items".into(), Tag::List(items));
    c.insert("Size".into(), Tag::Int(SLOTS as i32));
    Tag::Compound(c)
}

fn buffer_of(host: &dyn Host, c: &Compound) -> Vec<Option<ItemStack>> {
    let mut slots = vec![None; SLOTS];
    let Some(Tag::Compound(b)) = c.get(&"OfflineBuffer".into()) else { return slots };
    let Some(Tag::List(l)) = b.get(&"Items".into()) else { return slots };
    for t in l {
        let Tag::Compound(e) = t else { continue };
        let slot = match e.get(&"Slot".into()) {
            Some(Tag::Int(n)) => *n,
            Some(Tag::Byte(n)) => i32::from(*n),
            _ => continue,
        };
        let mut e = e.clone();
        e.remove(&"Slot".into());
        if (0..SLOTS as i32).contains(&slot) {
            slots[slot as usize] = ItemStack::from_nbt(host, &e);
        }
    }
    slots
}

/// The `Id` of the station block entity at `pos`.
pub fn station_id(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<u128> {
    if level.block(host, pos)?.id(host) != crate::trains::station::station::BLOCK {
        return None;
    }
    let data = host.block_entity(level, pos)?.data(host)?;
    data.get(&"Id".into()).and_then(crate::trains::graph::model::uuid_of)
}

fn with_point<R>(host: &dyn ServerHost, id: u128, f: impl FnOnce(&mut EdgePoint) -> R) -> Option<R> {
    crate::trains::graph::with_mut(host, |rw| {
        let p = rw.graphs.iter_mut().find_map(|g| g.points.get_mut(&id))?;
        Some(f(p))
    })
}

/// `attachPackagePort`: a new port takes the postbox's address; a known one hands back its
/// offline buffer when it was primed (Some: the postbox's new slots).
pub fn attach(host: &dyn ServerHost, station: u128, postbox: [i32; 3], address: &str) -> Option<Vec<Option<ItemStack>>> {
    with_point(host, station, |p| {
        let mut list = ports(p);
        match list.iter_mut().find(|c| pos_of(c) == Some(postbox)) {
            None => {
                let mut c = Compound::new();
                c.insert("Address".into(), Tag::String(address.into()));
                c.insert("OfflineBuffer".into(), buffer_tag(host, &[]));
                c.insert("Primed".into(), Tag::Byte(0));
                c.insert("Pos".into(), Tag::IntArray(postbox.to_vec()));
                list.push(c);
                set_ports(p, list);
                None
            }
            Some(c) => {
                // The address can change without `filterChanged` (block data): keep it current.
                let mut changed = string(c, "Address") != address;
                if changed {
                    c.insert("Address".into(), Tag::String(address.into()));
                }
                let restored = primed(c).then(|| {
                    changed = true;
                    c.insert("Primed".into(), Tag::Byte(0));
                    buffer_of(host, c)
                });
                if changed {
                    set_ports(p, list);
                }
                restored
            }
        }
    })
    .flatten()
}

/// `removePackagePort`.
pub fn detach(host: &dyn ServerHost, station: u128, postbox: [i32; 3]) {
    let _ = with_point(host, station, |p| {
        let mut list = ports(p);
        let before = list.len();
        list.retain(|c| pos_of(c) != Some(postbox));
        if list.len() != before {
            set_ports(p, list);
        }
    });
}

/// `saveOfflineBuffer`: the postbox's slots, kept for when it is unloaded.
pub fn save_buffer(host: &dyn ServerHost, station: u128, postbox: [i32; 3], slots: &[Option<ItemStack>]) {
    let tag = buffer_tag(host, slots);
    let _ = with_point(host, station, |p| {
        let mut list = ports(p);
        let Some(c) = list.iter_mut().find(|c| pos_of(c) == Some(postbox)) else { return };
        if primed(c) || c.get(&"OfflineBuffer".into()) == Some(&tag) {
            return;
        }
        c.insert("OfflineBuffer".into(), tag);
        set_ports(p, list);
    });
}

// --- `runMailTransfer`. ---

/// Where a port's packages are: the loaded postbox, or its offline buffer.
enum Inv {
    Postbox(LevelRef, [i32; 3]),
    Buffer,
}

struct PortInv {
    pos: [i32; 3],
    address: String,
    inv: Inv,
    slots: Vec<Option<ItemStack>>,
    changed: bool,
    primed: bool,
}

/// `ItemHandlerHelper.insertItemStacked`: the rest, None when it all went in.
fn insert_stacked(host: &dyn Host, slots: &mut [Option<ItemStack>], stack: ItemStack) -> Option<ItemStack> {
    package::insert_stacked(host, slots, stack)
}

/// `runMailTransfer` for the train standing at `station`.
pub fn transfer(host: &mut dyn ServerHost, train_id: u128, station: u128) {
    let Some(t) = train::with(&*host, |ts| ts.get(train_id).cloned()) else { return };
    let (dim, list) = match crate::trains::graph::with(&*host, |rw| {
        rw.find_point(station).map(|(_, p)| (p.block.as_ref().map(|b| b.0.to_string()), ports(p)))
    }) {
        Some(v) => v,
        None => return,
    };
    if list.is_empty() {
        return;
    }
    let level = dim.as_deref().and_then(|d| host.level(d));
    let mut ports: Vec<PortInv> = Vec::new();
    for c in &list {
        let Some(pos) = pos_of(c) else { continue };
        let address = string(c, "Address");
        let live = level.filter(|l| l.is_loaded(&*host, pos) && super::postbox::is_postbox(&*host, *l, pos));
        let (inv, slots) = match live {
            Some(l) => {
                let e = host.block_entity(l, pos);
                let slots = (0..SLOTS as u32).map(|i| e.and_then(|e| e.item_slot(&*host, i).ok().flatten())).collect();
                (Inv::Postbox(l, pos), slots)
            }
            None => (Inv::Buffer, buffer_of(&*host, c)),
        };
        ports.push(PortInv { pos, address, inv, slots, changed: false, primed: primed(c) });
    }
    let mut particles: Vec<(LevelRef, [i32; 3])> = Vec::new();
    for carriage in &t.carriages {
        let sid = MovingStructureId::from_raw(carriage.structure);
        let Some(blocks) = host.structure_blocks(sid) else { continue };
        let locals: Vec<[i32; 3]> = blocks.iter().map(|b| b.pos).collect();
        let mut mounted = crate::contraptions::storage::mounted(&*host, sid, &locals);
        if mounted.is_empty() {
            continue;
        }
        let mut carriage_changed = vec![false; mounted.len()];
        // Outgoing: packages in the postboxes not for their own address.
        for port in ports.iter_mut() {
            for slot in 0..port.slots.len() {
                let Some(stack) = port.slots[slot].clone() else { continue };
                if !package::is_package(&*host, &stack) || package::match_address(&package::address(&stack), &port.address) {
                    continue;
                }
                let mut rest = Some(stack);
                for (i, m) in mounted.iter_mut().enumerate() {
                    let Some(s) = rest.take() else { break };
                    let before = s.count();
                    rest = insert_stacked(&*host, &mut m.slots, s);
                    if rest.as_ref().map_or(0, |r| r.count()) != before {
                        carriage_changed[i] = true;
                    }
                }
                if rest.is_none() {
                    port.slots[slot] = None;
                    port.changed = true;
                    match port.inv {
                        Inv::Buffer => port.primed = true,
                        Inv::Postbox(l, p) => particles.push((l, p)),
                    }
                }
            }
        }
        // Incoming: packages in the train for one of the ports.
        for (mi, m) in mounted.iter_mut().enumerate() {
            for slot in 0..m.slots.len() {
                let Some(stack) = m.slots[slot].clone() else { continue };
                if !package::is_package(&*host, &stack) {
                    continue;
                }
                let address = package::address(&stack);
                for port in ports.iter_mut() {
                    if !package::match_address(&address, &port.address) {
                        continue;
                    }
                    if insert_stacked(&*host, &mut port.slots, stack.clone()).is_none() {
                        m.slots[slot] = None;
                        carriage_changed[mi] = true;
                        port.changed = true;
                        match port.inv {
                            Inv::Buffer => port.primed = true,
                            Inv::Postbox(l, p) => particles.push((l, p)),
                        }
                        break;
                    }
                }
            }
        }
        for (i, m) in mounted.iter_mut().enumerate() {
            if carriage_changed[i] {
                let _ = m.save(host, sid);
            }
        }
    }
    // Write the ports back.
    let mut buffers: Vec<([i32; 3], Vec<Option<ItemStack>>, bool)> = Vec::new();
    for port in &ports {
        if !port.changed {
            continue;
        }
        match port.inv {
            Inv::Postbox(l, pos) => {
                let slots = port.slots.clone();
                let _ = host.transaction(|h, tx| {
                    let Some(e) = h.block_entity(l, pos) else { return Err(()) };
                    for (i, s) in slots.iter().enumerate() {
                        e.set_item_slot(h, tx, i as u32, s.clone()).map_err(|_| ())?;
                    }
                    Ok(())
                });
                buffers.push((pos, port.slots.clone(), false));
            }
            Inv::Buffer => buffers.push((port.pos, port.slots.clone(), port.primed)),
        }
    }
    if !buffers.is_empty() {
        let tags: Vec<([i32; 3], Tag, bool)> = buffers.iter().map(|(p, s, pr)| (*p, buffer_tag(&*host, s), *pr)).collect();
        let _ = with_point(&*host, station, |p| {
            let mut list = self::ports(p);
            for (pos, tag, pr) in tags {
                if let Some(c) = list.iter_mut().find(|c| pos_of(c) == Some(pos)) {
                    c.insert("OfflineBuffer".into(), tag);
                    if pr {
                        c.insert("Primed".into(), Tag::Byte(1));
                    }
                }
            }
            set_ports(p, list);
        });
    }
    particles.sort_by_key(|(_, p)| *p);
    particles.dedup_by_key(|(_, p)| *p);
    for (l, p) in particles {
        super::postbox::spawn_particles(host, l, p);
    }
}

/// Trains at a station and their `ticksSinceLastMailTransfer` (Create keeps it in memory too).
static AT: Mutex<BTreeMap<u128, (u128, i32)>> = Mutex::new(BTreeMap::new());

/// `Train.tick` / `arriveAt`: mail moves on arrival and every 20 ticks while standing.
pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef) {
    if level.dimension_id() != "minecraft:overworld" {
        return;
    }
    let standing: Vec<(u128, u128)> =
        train::with(&*host, |ts| ts.trains.iter().filter(|t| t.graph.is_some()).filter_map(|t| t.station.map(|s| (t.id, s))).collect());
    let mut due = Vec::new();
    {
        let mut at = AT.lock().unwrap();
        at.retain(|id, _| standing.iter().any(|(t, _)| t == id));
        for (t, s) in &standing {
            match at.get_mut(t) {
                Some((st, ticks)) if st == s => {
                    *ticks += 1;
                    if *ticks > 20 {
                        *ticks = 0;
                        due.push((*t, *s));
                    }
                }
                _ => {
                    at.insert(*t, (*s, 0));
                    due.push((*t, *s));
                }
            }
        }
    }
    for (t, s) in due {
        transfer(host, t, s);
    }
}

// --- The instructions. ---

/// Every package in the train's carried inventories.
fn train_packages(host: &dyn ServerHost, cx: &Cx<'_>) -> Vec<ItemStack> {
    let mut out = Vec::new();
    for c in &cx.t.carriages {
        let sid = MovingStructureId::from_raw(c.structure);
        let Some(blocks) = host.structure_blocks(sid) else { continue };
        let locals: Vec<[i32; 3]> = blocks.iter().map(|b| b.pos).collect();
        for m in crate::contraptions::storage::mounted(host, sid, &locals) {
            out.extend(m.slots.into_iter().flatten().filter(|s| package::is_package(host, s)));
        }
    }
    out
}

fn no_conductor(cx: &mut Cx<'_>) -> bool {
    use crate::trains::navigation::conductors;
    if !conductors::forward(cx.t) && !conductors::backward(cx.t) {
        cx.missing_conductor();
        cx.rt.cooldown = 40;
        return true;
    }
    false
}

/// `DeliverPackagesInstruction.start`: to the nearest station with a postbox for one of the
/// train's packages; on to the next entry when the train carries none.
pub fn start_delivery(cx: &mut Cx<'_>, env: &Env<'_>) -> Option<Discovered> {
    if no_conductor(cx) {
        return None;
    }
    let packages = train_packages(env.host, cx);
    let graph = cx.t.graph.and_then(|g| env.rw.graph(g))?;
    let stations: Vec<&EdgePoint> = graph.points_of(PointType::Station).collect();
    let mut valid: Vec<&EdgePoint> = Vec::new();
    let mut first = None;
    for p in &packages {
        let address = package::address(p);
        if first.is_none() {
            first = Some(address.clone());
        }
        for s in &stations {
            if addresses(s).iter().any(|a| package::match_address(&address, a)) {
                valid.push(s);
            }
        }
    }
    if valid.is_empty() {
        match first {
            Some(a) => {
                // `failedPackageNoTarget`.
                if !cx.mine.status_navigation {
                    cx.status("no_package_target", false, vec![Text::literal(a)]);
                    cx.mine.status_navigation = true;
                }
                cx.rt.cooldown = 40;
            }
            None => {
                cx.rt.state = State::PreTransit;
                cx.rt.current_entry += 1;
            }
        }
        return None;
    }
    let best = env.find_path_to(cx, &valid, f64::MAX);
    if best.is_none() {
        cx.failed_navigation();
        cx.rt.cooldown = 40;
    }
    best
}

/// `FetchPackagesInstruction.start`: to the nearest station whose postbox holds outgoing
/// packages matching the filter (blank: any); on to the next entry when there are none.
pub fn start_retrieval(cx: &mut Cx<'_>, env: &Env<'_>, filter: &str) -> Option<Discovered> {
    if no_conductor(cx) {
        return None;
    }
    let glob = if filter.trim().is_empty() { "*" } else { filter };
    let graph = cx.t.graph.and_then(|g| env.rw.graph(g))?;
    let mut valid: Vec<&EdgePoint> = Vec::new();
    for s in graph.points_of(PointType::Station) {
        let level = s.block.as_ref().and_then(|b| env.host.level(&b.0));
        let Some(level) = level else { continue };
        for c in ports(s) {
            let Some(pos) = pos_of(&c) else { continue };
            let port_address = string(&c, "Address");
            let slots: Vec<Option<ItemStack>> = if level.is_loaded(env.host, pos) && super::postbox::is_postbox(env.host, level, pos) {
                let e = env.host.block_entity(level, pos);
                (0..SLOTS as u32).map(|i| e.and_then(|e| e.item_slot(env.host, i).ok().flatten())).collect()
            } else {
                buffer_of(env.host, &c)
            };
            for st in slots.iter().flatten() {
                if package::is_package(env.host, st)
                    && !package::match_address(&package::address(st), &port_address)
                    && crate::packages::boxes::glob::matches(&package::address(st), glob)
                {
                    valid.push(s);
                }
            }
        }
    }
    if valid.is_empty() {
        cx.rt.cooldown = 40;
        cx.rt.state = State::PreTransit;
        cx.rt.current_entry += 1;
        return None;
    }
    let best = env.find_path_to(cx, &valid, f64::MAX);
    if best.is_none() {
        cx.failed_navigation();
        cx.rt.cooldown = 40;
    }
    best
}
