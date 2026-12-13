//! The redstone requester (`RedstoneRequesterBlock`, `RedstoneRequesterBlockEntity`,
//! `StockCheckingBlockEntity`, `RedstoneRequesterConfigurationPacket`): on a rising redstone
//! edge it orders its encoded request from its network, to its address. Without "allow partial"
//! an order the network can't fill entirely fails (deny sound, a crit spark above it) and nothing
//! is sent. Its comparator output is 15 after a request went out.
//!
//! Block entity data, Create's keys: `Freq`, `Power`, `Added` (the behaviour's), `Powered`,
//! `Success`, `AllowPartial`, `EncodedRequest` (a `PackageOrderWithCrafts`), `EncodedAddress`.

use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::{Compound, Host, LevelRef, ServerHost, Tag};

use super::logistics::{self, RequestType, uuid_of};
use super::order::{AutoRequest, Order};
use crate::packages::boxes::summary::Big;

pub const REQUESTER: &str = "create:redstone_requester";
/// `AllBlockEntityTypes.REDSTONE_REQUESTER`.
pub const BE_TYPE: &str = "create:redstone_requester";

pub const POWERED: &str = "Powered";
pub const SUCCESS: &str = "Success";
pub const ALLOW_PARTIAL: &str = "AllowPartial";
pub const ENCODED_REQUEST: &str = "EncodedRequest";
pub const ENCODED_ADDRESS: &str = "EncodedAddress";

/// What clients get (`write(clientPacket)`).
pub const SYNCED: &[&str] = &[super::link::FREQ, POWERED, SUCCESS, ALLOW_PARTIAL, ENCODED_REQUEST, ENCODED_ADDRESS];

/// A requester's settings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Requester {
    pub freq: Option<u128>,
    pub powered: bool,
    pub success: bool,
    pub allow_partial: bool,
    pub request: Order,
    pub address: String,
}

fn flag(c: &Compound, k: &str) -> bool {
    matches!(c.get(&k.into()), Some(Tag::Byte(b)) if *b != 0)
}

impl Requester {
    pub fn load(host: &dyn Host, c: &Compound) -> Requester {
        Requester {
            freq: uuid_of(c.get(&super::link::FREQ.into())),
            powered: flag(c, POWERED),
            success: flag(c, SUCCESS),
            allow_partial: flag(c, ALLOW_PARTIAL),
            request: Order::load(host, c.get(&ENCODED_REQUEST.into())),
            address: match c.get(&ENCODED_ADDRESS.into()) {
                Some(Tag::String(s)) => s.to_string_lossy(),
                _ => String::new(),
            },
        }
    }

    pub fn save(&self, host: &dyn Host, c: &mut Compound) {
        if let Some(f) = self.freq {
            c.insert(super::link::FREQ.into(), logistics::uuid_tag(f));
        }
        c.insert(POWERED.into(), Tag::Byte(self.powered as i8));
        c.insert(SUCCESS.into(), Tag::Byte(self.success as i8));
        c.insert(ALLOW_PARTIAL.into(), Tag::Byte(self.allow_partial as i8));
        c.insert(ENCODED_REQUEST.into(), self.request.save_context(host));
        c.insert(ENCODED_ADDRESS.into(), Tag::String(self.address.as_str().into()));
    }
}

/// Loads the requester at `pos`, runs `f`, writes it back and tells clients.
pub fn with<R>(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], f: impl FnOnce(&mut dyn ServerHost, &mut Requester) -> R) -> Option<R> {
    if !level.block(&*host, pos).is_some_and(|b| b.id(&*host) == REQUESTER) {
        return None;
    }
    let e = host.block_entity(level, pos)?;
    let mut data = e.data(&*host)?;
    let mut r = Requester::load(&*host, &data);
    let out = f(host, &mut r);
    r.save(&*host, &mut data);
    note_output(level.dimension_id(), pos, &r);
    let _ = e.replace_data(host, data);
    crate::features::shared().kinetics.sync(level.dimension_id(), pos);
    Some(out)
}

// --- Comparator output (`getAnalogOutputSignal`): 15 after a request went out. ---

static OUTPUTS: Mutex<Option<HashMap<(String, [i32; 3]), i32>>> = Mutex::new(None);

pub fn note_output(dim: &str, pos: [i32; 3], r: &Requester) {
    let mut o = OUTPUTS.lock().unwrap();
    o.get_or_insert_with(HashMap::new).insert((dim.to_owned(), pos), if r.success { 15 } else { 0 });
}

pub fn output(dim: &str, pos: [i32; 3]) -> i32 {
    OUTPUTS.lock().unwrap().as_ref().and_then(|o| o.get(&(dim.to_owned(), pos)).copied()).unwrap_or(0)
}

// --- Redstone. ---

/// Requesters whose neighbours changed (`neighborChanged`).
pub static CHANGED: Mutex<Vec<(String, [i32; 3])>> = Mutex::new(Vec::new());
/// Requesters placed: `POWERED` from the neighbours' signal (`getStateForPlacement`).
pub static PLACED: Mutex<Vec<(String, [i32; 3])>> = Mutex::new(Vec::new());

fn take(queue: &Mutex<Vec<(String, [i32; 3])>>, dim: &str) -> Vec<[i32; 3]> {
    let mut q = queue.lock().unwrap();
    let (mine, rest): (Vec<_>, Vec<_>) = q.drain(..).partition(|(d, _)| d == dim);
    *q = rest;
    let mut out: Vec<[i32; 3]> = mine.into_iter().map(|(_, p)| p).collect();
    out.sort();
    out.dedup();
    out
}

pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef, now: i64) {
    let dim = level.dimension_id().to_owned();
    for pos in take(&PLACED, &dim) {
        set_powered_state(host, level, pos);
    }
    for pos in take(&CHANGED, &dim) {
        if !level.block(&*host, pos).is_some_and(|b| b.id(&*host) == REQUESTER) {
            continue;
        }
        set_powered_state(host, level, pos);
        // `onRedstonePowerChanged`.
        let signal = level.has_neighbor_signal(&*host, pos);
        let _ = with(host, level, pos, |host, r| {
            if r.powered == signal {
                return;
            }
            r.success = false;
            if signal {
                trigger(host, level, pos, r, now);
            }
            r.powered = signal;
        });
    }
}

fn set_powered_state(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    if !level.block(&*host, pos).is_some_and(|b| b.id(&*host) == REQUESTER) {
        return;
    }
    let now = level.has_neighbor_signal(&*host, pos);
    if (level.block_property(&*host, pos, "powered").as_deref() == Some("true")) != now {
        crate::kinetics::world::set_property(host, level, pos, "powered", if now { "true" } else { "false" });
    }
}

/// `triggerRequest`: check the network's stock (unless partial requests are allowed), then
/// broadcast the order.
pub fn trigger(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], r: &mut Requester, now: i64) {
    if r.request.is_empty() {
        return;
    }
    let Some(id) = r.freq else { return };
    let order = r.request.summary(&*host);
    let stock = logistics::summary(host, id, true, now);
    let mut any = false;
    for entry in &order.entries {
        if stock.summary.count_of(&entry.stack) >= entry.count {
            any = true;
        } else if !r.allow_partial {
            effect(host, level, pos, false);
            return;
        }
    }
    logistics::broadcast(host, id, RequestType::Redstone, &r.request, &r.address, now);
    effect(host, level, pos, any);
    r.success = true;
}

/// `RedstoneRequesterEffectPacket` → `playEffect`.
pub fn effect(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], success: bool) {
    let c = pos.map(|v| f64::from(v) + 0.5);
    if success {
        crate::fx::play_at_block(host, level, crate::fx::sounds::CONFIRM, pos, 0.5, 1.5);
        crate::fx::play_at_block(host, level, crate::fx::sounds::STOCK_LINK, pos, 1.0, 1.0);
        super::link::wifi(host, level, c, false);
    } else {
        crate::fx::play_at_block(host, level, crate::fx::sounds::DENY, pos, 0.5, 1.0);
        if let Some(o) = crate::fx::options("minecraft:enchanted_hit") {
            let _ = crate::fx::send(host, level, &o, None, [c[0], c[1] + 1.0, c[2]], [0.0, 0.0, 0.0], 0.0, 0);
        }
    }
}

// --- Configuration (`RedstoneRequesterConfigurationPacket`, `RedstoneRequesterMenu.saveData`). ---

/// One slot of the screen: what is in it and how many to order.
#[derive(Clone, Debug, PartialEq)]
pub enum Slot {
    Empty,
    /// The request's entry at this index, as it was.
    Kept(usize, i32),
    /// A ghost copy of the player's stack at this index (among their non-empty stacks).
    Inventory(usize, i32),
}

/// Encodes the screen's slots for the payload: `e<i>:<n>`, `i<i>:<n>` or `-`, by `,`.
pub fn encode_slots(slots: &[Slot]) -> String {
    slots
        .iter()
        .map(|s| match s {
            Slot::Empty => "-".to_owned(),
            Slot::Kept(i, n) => format!("e{i}:{n}"),
            Slot::Inventory(i, n) => format!("i{i}:{n}"),
        })
        .collect::<Vec<_>>()
        .join(",")
}

pub fn decode_slots(s: &str) -> Vec<Slot> {
    s.split(',')
        .take(9)
        .map(|w| {
            let parse = |rest: &str| {
                let (i, n) = rest.split_once(':')?;
                Some((i.parse::<usize>().ok()?, n.parse::<i32>().ok()?))
            };
            match w.split_at_checked(1) {
                Some(("e", rest)) => parse(rest).map_or(Slot::Empty, |(i, n)| Slot::Kept(i, n)),
                Some(("i", rest)) => parse(rest).map_or(Slot::Empty, |(i, n)| Slot::Inventory(i, n)),
                _ => Slot::Empty,
            }
        })
        .collect()
}

/// The server applies a closed screen: the address, partial requests, and the slots (ghost
/// copies of one item, amounts 1 to 256) in slot order, gaps closed.
pub fn configure(host: &mut dyn ServerHost, player: mod_api::PlayerRef, pos: [i32; 3], address: &str, allow_partial: bool, slots: &[Slot]) {
    let Some(level) = player.level(&*host) else { return };
    let Some(at) = player.entity().position(&*host) else { return };
    let d = [0, 1, 2].map(|i| at[i] - (f64::from(pos[i]) + 0.5));
    if d[0] * d[0] + d[1] * d[1] + d[2] * d[2] > 64.0 * 64.0 {
        return;
    }
    let inventory = player.inventory(&*host).unwrap_or_default();
    let player_id = player.uuid();
    let _ = with(host, level, pos, |host, r| {
        if r.freq.is_some_and(|f| !logistics::may_interact(&*host, f, player_id)) {
            return;
        }
        let old = r.request.stacks.clone();
        let mut list = Vec::new();
        for s in slots {
            let (stack, n) = match s {
                Slot::Empty => continue,
                Slot::Kept(i, n) => match old.get(*i) {
                    Some(b) => (b.stack.clone(), *n),
                    None => continue,
                },
                Slot::Inventory(i, n) => match inventory.get(*i) {
                    Some(s) => (s.clone(), *n),
                    None => continue,
                },
            };
            let mut one = stack;
            let _ = one.set_count(1);
            list.push(Big { stack: one, count: n.clamp(1, 256) });
        }
        let mut order = Order { stacks: list, crafts: r.request.crafts.clone() };
        if !order.stacks_match_recipes(&*host) {
            order = Order::simple(order.stacks);
        }
        r.request = order;
        r.address = address.chars().take(64).collect();
        r.allow_partial = allow_partial;
    });
}

/// `setPlacedBy`: a requester item programmed at a stock ticker brings its order and address.
pub fn placed(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], player: Option<mod_api::PlayerRef>, stack: &mod_api::ItemStack) {
    PLACED.lock().unwrap().push((level.dimension_id().to_owned(), pos));
    let Some(mut data) = AutoRequest::read(&*host, stack) else { return };
    data.target_offset = [0, 1, 2].map(|i| data.target_offset[i] - pos[i]);
    let o = data.target_offset;
    let close = (o[0] as f64).powi(2) + (o[1] as f64).powi(2) + (o[2] as f64).powi(2) < 128.0 * 128.0;
    data.valid = close && data.target_dim == level.dimension_id();
    if let Some(p) = player {
        let key = if data.valid { "create.redstone_requester.keeper_connected" } else { "create.redstone_requester.keeper_too_far_away" };
        let text = mod_api::Text::translate(key, Vec::new());
        let text = if data.valid { text } else { crate::ui::colored(text, 0xFF5555, false) };
        let _ = p.action_bar(host, text);
    }
    let _ = with(host, level, pos, |_, r| {
        r.request = data.order.clone();
        r.address = data.address.clone();
    });
}

/// `RedstoneRequesterBlock.programRequester` (for L4's stock ticker): writes the order, the
/// address and the ticker's network into a requester item.
pub fn program(host: &dyn Host, stack: &mut mod_api::ItemStack, order: &Order, address: &str, ticker: [i32; 3], dim: &str, freq: u128) {
    AutoRequest { order: order.clone(), address: address.to_owned(), target_offset: ticker, target_dim: dim.to_owned(), valid: false }
        .write_to(host, stack);
    super::link_item::tune_stack(stack, freq, BE_TYPE);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slots_round_trip_through_the_payload() {
        let slots = vec![Slot::Kept(0, 5), Slot::Empty, Slot::Inventory(3, 256)];
        assert_eq!(decode_slots(&encode_slots(&slots)), slots);
    }
}
