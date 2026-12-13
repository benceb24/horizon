//! Toolboxes and players (`ToolboxHandler`, `ToolboxEquipPacket`, `ToolboxDisposeAllPacket`,
//! the `tickPlayers` half of `ToolboxBlockEntity`).
//!
//! A player's equipped hotbar slots are in their persistent data, as Create keeps them:
//! `CreateToolboxData: {"<hotbar slot>": {Pos: [I; x, y, z], Slot: <compartment>}}`. While the
//! player is within `toolboxRange` (10) of the box, the box keeps each equipped hotbar slot at
//! half a stack of its compartment's item, taking from or putting back into the compartment.
//! The client hears its own entries (`ISyncPersistentData`) for the hotbar overlay and the radial
//! menu.

use std::sync::{Mutex, OnceLock};

use mod_api::{
    Compound, Host, HostTransaction, ItemPlace, ItemResource, ItemStack, LevelRef, PayloadCodec, PayloadId, PlayerRef, Registrar,
    ServerHost, Tag, ToClient, ToServer, VarInt,
};

use super::inventory::{self as inv, COMPARTMENTS, SLOTS, STACKS_PER_COMPARTMENT};
use super::toolbox::{self, Stack};

pub const DATA: &str = "CreateToolboxData";
/// `CEquipment.toolboxRange`.
pub const RANGE: f64 = 10.0;

/// `ToolboxEquipPacket`: equip compartment `slot` of the box at `pos` into hotbar slot
/// `hotbar` (`slot` -5 or a missing box: unequip).
#[derive(Debug, Clone, PayloadCodec)]
pub struct Equip {
    pub pos: Option<Vec<VarInt>>,
    pub slot: VarInt,
    pub hotbar: VarInt,
}

/// `ToolboxDisposeAllPacket`.
#[derive(Debug, Clone, PayloadCodec)]
pub struct DisposeAll {
    pub x: VarInt,
    pub y: VarInt,
    pub z: VarInt,
}

/// The player's entries, `hotbar x y z compartment` joined by `;`.
#[derive(Debug, Clone, PayloadCodec)]
pub struct Sync {
    pub entries: String,
}

static EQUIP: OnceLock<ToServer<Equip>> = OnceLock::new();
static DISPOSE: OnceLock<ToServer<DisposeAll>> = OnceLock::new();
static SYNC: OnceLock<ToClient<Sync>> = OnceLock::new();

/// This client's entries: hotbar slot, box position, compartment.
pub static CLIENT: Mutex<Vec<(usize, [i32; 3], usize)>> = Mutex::new(Vec::new());

pub fn register(registrar: &mut dyn Registrar) {
    let mut payloads = registrar.payload_handlers();
    let mut view = payloads.registrar("1");
    let t = view.play_to_server_typed::<Equip>(PayloadId("create:toolbox_equip".into()), |p, cx| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
        let pos = p.pos.as_ref().filter(|v| v.len() == 3).map(|v| [v[0].0, v[1].0, v[2].0]);
        equip(host, player, pos, p.slot.0, p.hotbar.0);
        Ok(())
    });
    let _ = EQUIP.set(t);
    let t = view.play_to_server_typed::<DisposeAll>(PayloadId("create:toolbox_dispose_all".into()), |p, cx| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
        dispose_all(host, player, [p.x.0, p.y.0, p.z.0]);
        Ok(())
    });
    let _ = DISPOSE.set(t);
    let t = view.play_to_client_typed::<Sync>(PayloadId("create:toolbox_sync".into()), |p, _cx| {
        let entries = p
            .entries
            .split(';')
            .filter_map(|e| {
                let n: Vec<i32> = e.split_whitespace().filter_map(|w| w.parse().ok()).collect();
                (n.len() == 5).then(|| (n[0] as usize, [n[1], n[2], n[3]], n[4] as usize))
            })
            .collect();
        *CLIENT.lock().unwrap() = entries;
        Ok(())
    });
    let _ = SYNC.set(t);
}

pub fn send_equip(host: &mut dyn mod_api::ClientHost, pos: Option<[i32; 3]>, slot: i32, hotbar: i32) {
    if let Some(t) = EQUIP.get() {
        let _ = t.send(host, &Equip { pos: pos.map(|p| p.iter().map(|v| VarInt(*v)).collect()), slot: VarInt(slot), hotbar: VarInt(hotbar) });
    }
}

pub fn send_dispose(host: &mut dyn mod_api::ClientHost, pos: [i32; 3]) {
    if let Some(t) = DISPOSE.get() {
        let _ = t.send(host, &DisposeAll { x: VarInt(pos[0]), y: VarInt(pos[1]), z: VarInt(pos[2]) });
    }
}

// --- The player's data. ---

/// One equipped hotbar slot: the box and the compartment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Entry {
    pub pos: [i32; 3],
    pub slot: usize,
}

fn read_pos(c: &Compound) -> Option<[i32; 3]> {
    match c.get(&"Pos".into()) {
        Some(Tag::IntArray(a)) if a.len() == 3 => Some([a[0], a[1], a[2]]),
        Some(Tag::Compound(p)) => Some([
            crate::kinetics::world::get_i32(p, "X"),
            crate::kinetics::world::get_i32(p, "Y"),
            crate::kinetics::world::get_i32(p, "Z"),
        ]),
        _ => None,
    }
}

/// The player's entries by hotbar slot.
pub fn entries(host: &dyn Host, player: PlayerRef) -> Vec<(usize, Entry)> {
    let Some(data) = player.persistent_data(host) else { return Vec::new() };
    let Some(Tag::Compound(c)) = data.get(&DATA.into()) else { return Vec::new() };
    let mut out = Vec::new();
    for i in 0..9 {
        if let Some(Tag::Compound(e)) = c.get(&i.to_string().as_str().into())
            && let Some(pos) = read_pos(e)
        {
            out.push((i, Entry { pos, slot: crate::kinetics::world::get_i32(e, "Slot").clamp(0, 7) as usize }));
        }
    }
    out
}

fn write_entries(host: &mut dyn ServerHost, player: PlayerRef, entries: &[(usize, Entry)]) {
    let mut data = player.persistent_data(&*host).unwrap_or_default();
    let mut c = Compound::new();
    for (i, e) in entries {
        let mut d = Compound::new();
        d.insert("Slot".into(), Tag::Int(e.slot as i32));
        d.insert("Pos".into(), Tag::IntArray(e.pos.to_vec()));
        c.insert(i.to_string().as_str().into(), Tag::Compound(d));
    }
    data.insert(DATA.into(), Tag::Compound(c));
    let _ = player.set_persistent_data(host, data);
    sync(host, player, entries);
}

/// `syncData`: the player's entries to their client.
pub fn sync(host: &mut dyn ServerHost, player: PlayerRef, entries: &[(usize, Entry)]) {
    let text = entries
        .iter()
        .map(|(i, e)| format!("{i} {} {} {} {}", e.pos[0], e.pos[1], e.pos[2], e.slot))
        .collect::<Vec<_>>()
        .join(";");
    if let Some(t) = SYNC.get() {
        let _ = t.send(host, player, &Sync { entries: text });
    }
}

/// `ToolboxHandler.distance`: to the box's bottom centre.
pub fn distance_sq(at: [f64; 3], pos: [i32; 3]) -> f64 {
    let c = [pos[0] as f64 + 0.5, pos[1] as f64, pos[2] as f64 + 0.5];
    (0..3).map(|i| (at[i] - c[i]).powi(2)).sum()
}

pub fn within_range(host: &dyn Host, player: PlayerRef, level: LevelRef, pos: [i32; 3]) -> bool {
    if player.level(host).map(|l| l.dimension_id().to_owned()) != Some(level.dimension_id().to_owned()) {
        return false;
    }
    player.entity().position(host).is_some_and(|at| distance_sq(at, pos) < RANGE * RANGE)
}

fn player_slot(host: &mut dyn ServerHost, player: PlayerRef, slot: usize) -> Option<ItemStack> {
    ItemPlace::PlayerSlot { player: player.uuid(), slot: slot as i32 }.stack(host).filter(|s| s.count() > 0)
}

/// Replaces what a player's slot holds (both stacks, or none, as one transaction).
pub fn set_player_slot(host: &mut dyn ServerHost, player: PlayerRef, slot: usize, stack: Option<ItemStack>) -> bool {
    let place = ItemPlace::PlayerSlot { player: player.uuid(), slot: slot as i32 };
    host.transaction(|host, tx| {
        if let Some(old) = place.stack(host).filter(|s| s.count() > 0) {
            let n = old.count();
            if place.extract(host, tx, &ItemResource::of(&old), n) != n {
                return Err(());
            }
        }
        if let Some(new) = stack.as_ref().filter(|s| s.count() > 0) {
            let n = new.count();
            if place.insert(host, tx, &ItemResource::of(new), n) != n {
                return Err(());
            }
        }
        Ok(())
    })
    .is_ok()
}

/// The positions of toolboxes that ticked lately, by dimension (`ToolboxHandler.toolboxes`).
static LOADED: Mutex<Vec<(String, [i32; 3], u32)>> = Mutex::new(Vec::new());

pub fn loaded(dim: &str, pos: [i32; 3]) {
    let mut l = LOADED.lock().unwrap();
    match l.iter_mut().find(|(d, p, _)| d == dim && *p == pos) {
        Some(e) => e.2 = 0,
        None => l.push((dim.to_owned(), pos, 0)),
    }
}

// --- The box's tick. ---

/// `ToolboxBlockEntity.tickPlayers` with the box's slots in hand: each online player whose
/// entry names this box gets its hotbar slot kept at `(maxStackSize + 1) / 2`. An entry whose
/// compartment lost its filter, or whose slot holds something else, is dropped. A player with
/// this box's menu open is unequipped instead (`isOpenInContainer`). True when the slots changed.
pub fn tick_players(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    slots: &mut [Option<Stack>],
    filters: &[Option<Stack>],
) -> bool {
    let Some(players) = level.online_players(&*host) else { return false };
    let mut changed = false;
    for player in players {
        let mut list = entries(&*host, player);
        if !list.iter().any(|(_, e)| e.pos == pos) {
            continue;
        }
        let mut dirty = false;
        let in_range = within_range(&*host, player, level, pos);
        let open_here = toolbox::open_by(&*host, player).is_some_and(|(d, p)| d == level.dimension_id() && p == pos);
        let mut keep = Vec::new();
        for (hotbar, entry) in list.drain(..) {
            if entry.pos != pos {
                keep.push((hotbar, entry));
                continue;
            }
            let Some(reference) = filters[entry.slot].clone() else {
                dirty = true;
                continue;
            };
            if !in_range {
                keep.push((hotbar, entry));
                continue;
            }
            let held = player_slot(host, player, hotbar).and_then(|s| toolbox::slot_of(&*host, &s));
            if held.as_ref().is_some_and(|h| !inv::can_share(h, &reference)) {
                dirty = true;
                continue;
            }
            let count = held.as_ref().map_or(0, |h| h.count);
            let target = reference.max.div_ceil(2).max((reference.max + 1) / 2);
            if count < target {
                let want = target - count;
                let mut trial = slots.to_vec();
                let taken = inv::take(&mut trial, want, entry.slot);
                if taken.is_some() && open_here {
                    // `unequip(player, hotbarSlot, false)`: the slot goes back in.
                    if let Some(h) = &held {
                        let left = inv::distribute(slots, filters, h.clone(), entry.slot);
                        set_player_slot(host, player, hotbar, (left > 0).then(|| toolbox::stack_of(&h.with_count(left))));
                        changed = true;
                    }
                    dirty = true;
                    continue;
                }
                if let Some(taken) = taken {
                    let template = held.clone().unwrap_or_else(|| taken.clone());
                    let new = template.with_count(count + taken.count);
                    if set_player_slot(host, player, hotbar, Some(toolbox::stack_of(&new))) {
                        slots.clone_from_slice(&trial);
                        changed = true;
                    }
                }
            } else if count > target
                && let Some(h) = &held
            {
                let deposit = count - target;
                let mut trial = slots.to_vec();
                let left = inv::distribute(&mut trial, filters, h.with_count(deposit), entry.slot);
                let deposited = deposit - left;
                if deposited > 0 && open_here {
                    // `unequip(player, hotbarSlot, true)`: let go, keep the items.
                    dirty = true;
                    continue;
                }
                if deposited > 0 && set_player_slot(host, player, hotbar, Some(toolbox::stack_of(&h.with_count(count - deposited)))) {
                    slots.clone_from_slice(&trial);
                    changed = true;
                }
            }
            keep.push((hotbar, entry));
        }
        if dirty {
            write_entries(host, player, &keep);
        }
    }
    changed
}

// --- Equipping. ---

/// The box at `pos`'s slots and filters, read through its handle (not during its own tick).
fn read_box(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<(Vec<Option<Stack>>, Vec<Option<Stack>>)> {
    let entity = host.block_entity(level, pos)?;
    let data = entity.data(host)?;
    let slots = (0..SLOTS as u32)
        .map(|i| entity.item_slot(host, i).ok().flatten().and_then(|s| toolbox::slot_of(host, &s)))
        .collect();
    Some((slots, toolbox::filters_of(host, &data)))
}

fn write_box(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], slots: &[Option<Stack>]) {
    let Some(entity) = host.block_entity(level, pos) else { return };
    let _ = host.transaction(|host, tx| {
        for (i, s) in slots.iter().enumerate() {
            let _ = entity.set_item_slot(host, tx, i as u32, s.as_ref().map(toolbox::stack_of));
        }
        Ok::<(), ()>(())
    });
}

/// `ToolboxHandler.unequip`: let go of hotbar slot `hotbar`; unless `keep_items` (or out of
/// range) its stack goes back into the compartment, what doesn't fit stays.
pub fn unequip(host: &mut dyn ServerHost, player: PlayerRef, hotbar: usize, keep_items: bool) {
    let mut list = entries(&*host, player);
    let Some(i) = list.iter().position(|(h, _)| *h == hotbar) else { return };
    let (_, entry) = list.remove(i);
    if let Some(level) = player.level(&*host)
        && let Some((mut slots, filters)) = read_box(&*host, level, entry.pos)
    {
        let keep = keep_items || !within_range(&*host, player, level, entry.pos);
        if !keep && let Some(held) = player_slot(host, player, hotbar).and_then(|s| toolbox::slot_of(&*host, &s)) {
            let mut held = held;
            // `cleanItemNBT`: a belt connector forgets its first shaft.
            if held.id == "create:belt_connector" {
                let mut s = held.stack.clone();
                let mut patch = Compound::new();
                patch.insert("!create:belt_first_shaft".into(), Tag::Compound(Compound::new()));
                let _ = s.apply_components(&patch);
                held = toolbox::slot_of(&*host, &s).unwrap_or(held);
            }
            let left = inv::distribute(&mut slots, &filters, held.clone(), entry.slot);
            if left != held.count {
                write_box(host, level, entry.pos, &slots);
                set_player_slot(host, player, hotbar, (left > 0).then(|| toolbox::stack_of(&held.with_count(left))));
            }
        }
    }
    write_entries(host, player, &list);
}

/// `ToolboxBlockEntity.unequipTracked`: the box is going; everyone equipped from it lets go
/// and their slots go back in.
pub fn unequip_tracked(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    let Some(players) = level.online_players(&*host) else { return };
    for player in players {
        let hotbars: Vec<usize> =
            entries(&*host, player).into_iter().filter(|(_, e)| e.pos == pos).map(|(h, _)| h).collect();
        for h in hotbars {
            unequip(host, player, h, false);
        }
    }
}

/// `ToolboxEquipPacket.handle`.
pub fn equip(host: &mut dyn ServerHost, player: PlayerRef, pos: Option<[i32; 3]>, slot: i32, hotbar: i32) {
    if !(0..9).contains(&hotbar) {
        return;
    }
    let hotbar = hotbar as usize;
    let Some(pos) = pos else {
        unequip(host, player, hotbar, false);
        return;
    };
    let Some(level) = player.level(&*host) else { return };
    let Some(at) = player.entity().position(&*host) else { return };
    if distance_sq(at, pos) > RANGE * RANGE {
        return;
    }
    let is_box = level.block(&*host, pos).is_some_and(|b| toolbox::is_toolbox(&b.id(&*host)));
    if !is_box {
        return;
    }
    unequip(host, player, hotbar, false);
    if !(0..COMPARTMENTS as i32).contains(&slot) {
        let list = entries(&*host, player);
        sync(host, player, &list);
        return;
    }
    let slot = slot as usize;
    let Some((mut slots, filters)) = read_box(&*host, level, pos) else { return };
    // A stack of another kind in the hotbar slot goes into the box (limited mode: only
    // compartments with a filter), then the player's inventory, before equipping.
    if let Some(held) = player_slot(host, player, hotbar).and_then(|s| toolbox::slot_of(&*host, &s))
        && filters[slot].as_ref().is_none_or(|f| !inv::can_share(&held, f))
    {
        let mut left = held.count;
        for c in 0..COMPARTMENTS {
            if left == 0 {
                break;
            }
            if filters[c].as_ref().is_some_and(|f| inv::can_share(f, &held)) {
                left = inv::distribute(&mut slots, &filters, held.with_count(left), c);
            }
        }
        if left != held.count {
            write_box(host, level, pos, &slots);
        }
        let rest = (left > 0).then(|| toolbox::stack_of(&held.with_count(left)));
        // `ItemReturnInvWrapper`: what the box didn't take goes elsewhere in the inventory.
        set_player_slot(host, player, hotbar, None);
        if let Some(rest) = rest {
            let _ = player.give_stack(host, rest);
        }
    }
    let mut list = entries(&*host, player);
    list.retain(|(h, _)| *h != hotbar);
    list.push((hotbar, Entry { pos, slot }));
    list.sort_by_key(|(h, _)| *h);
    write_entries(host, player, &list);
}

/// `ToolboxDisposeAllPacket.handle`: every inventory stack that fits a compartment with a
/// filter goes into the box; hotbar slots equipped from it let go first (keeping their items).
pub fn dispose_all(host: &mut dyn ServerHost, player: PlayerRef, pos: [i32; 3]) {
    let Some(level) = player.level(&*host) else { return };
    let Some(at) = player.entity().position(&*host) else { return };
    if distance_sq(at, pos) > RANGE * RANGE {
        return;
    }
    let Some((mut slots, filters)) = read_box(&*host, level, pos) else { return };
    let mut list = entries(&*host, player);
    let before = list.len();
    list.retain(|(_, e)| e.pos != pos);
    if list.len() != before {
        write_entries(host, player, &list);
    }
    let mut changed = false;
    for i in 0..36 {
        let Some(stack) = player_slot(host, player, i).and_then(|s| toolbox::slot_of(&*host, &s)) else { continue };
        let mut left = stack.count;
        // `insertItemStacked` in limited mode: stacks first, then the empty slots, of
        // compartments whose filter it shares.
        for c in 0..COMPARTMENTS {
            if left == 0 {
                break;
            }
            if filters[c].as_ref().is_some_and(|f| inv::can_share(f, &stack)) {
                left = fill_front(&mut slots, stack.with_count(left), c);
            }
        }
        if left != stack.count {
            set_player_slot(host, player, i, (left > 0).then(|| toolbox::stack_of(&stack.with_count(left))));
            changed = true;
        }
    }
    if changed {
        write_box(host, level, pos, &slots);
    }
}

/// `ItemHandlerHelper.insertItemStacked` within one compartment: onto matching stacks, then into
/// empty slots, from the front.
fn fill_front(slots: &mut [Option<Stack>], stack: Stack, compartment: usize) -> u32 {
    let mut left = stack.count;
    for pass in 0..2 {
        for i in 0..STACKS_PER_COMPARTMENT {
            if left == 0 {
                return 0;
            }
            let slot = &mut slots[compartment * STACKS_PER_COMPARTMENT + i];
            match slot {
                Some(s) if pass == 0 && s.key == stack.key => {
                    let n = left.min(s.max.saturating_sub(s.count));
                    s.count += n;
                    left -= n;
                }
                None if pass == 1 => {
                    let n = left.min(stack.max);
                    *slot = Some(stack.with_count(n));
                    left -= n;
                }
                _ => {}
            }
        }
    }
    left
}

/// `ToolboxHandler.entityTick` (every 20 ticks): entries naming a box that is gone are dropped.
pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef) {
    {
        let mut l = LOADED.lock().unwrap();
        for e in l.iter_mut() {
            e.2 += 1;
        }
        l.retain(|e| e.2 < 40);
    }
    let Some(time) = level.game_time(&*host) else { return };
    if time % 20 != 0 {
        return;
    }
    let Some(players) = level.online_players(&*host) else { return };
    for player in players {
        let list = entries(&*host, player);
        if list.is_empty() {
            continue;
        }
        let kept: Vec<(usize, Entry)> = list
            .iter()
            .copied()
            .filter(|(_, e)| {
                !level.is_loaded(&*host, e.pos)
                    || level.block(&*host, e.pos).is_some_and(|b| toolbox::is_toolbox(&b.id(&*host)))
            })
            .collect();
        if kept.len() != list.len() {
            write_entries(host, player, &kept);
        }
    }
}

/// `ToolboxHandler.playerLogin`: a player with entries hears them.
pub fn player_joined(host: &mut dyn ServerHost, player: PlayerRef) {
    let list = entries(&*host, player);
    if !list.is_empty() {
        sync(host, player, &list);
    }
}
