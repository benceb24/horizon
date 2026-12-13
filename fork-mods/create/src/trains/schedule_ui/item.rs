//! The schedule item (`ScheduleItem`), the edit packet (`ScheduleEditPacket`), the station list
//! the screen suggests from (`ScheduleScreen.getViableStations` reads the client's railway copy;
//! the port's client has none, so the server sends it when the screen opens), the tooltip
//! (`appendHoverText`), and handing the schedule to a conductor (`handScheduleTo`,
//! `ScheduleItemEntityInteraction`).
//!
//! Handing over needs seats (C1/T5: which entity sits in which conductor seat of which train) and
//! the runtime (T7: whether a train has a schedule, and giving it one). Those packages fill in
//! [`HANDOVER`]; until then a click on an entity with the schedule does nothing.

use std::sync::{Mutex, OnceLock};

use mod_api::{
    ClientHost, Compound, Hand, Host, HostSide, InteractionResult, ItemPart, ItemStack, LivingRef, PayloadCodec, PayloadId,
    PlayerRef, Registrar, ServerHost, Tag, Text, ToClient, ToServer,
};

use super::schedule::{self, Schedule};
use crate::fx;

/// `ScheduleEditPacket`: the edited schedule's NBT (`Schedule.write`).
#[derive(Debug, Clone, PayloadCodec)]
pub struct Edit {
    pub schedule: Vec<u8>,
}

/// The stations the client may suggest: NBT `{S: [{G: graph, N: name, P: [x, y, z]}, ...]}`.
#[derive(Debug, Clone, PayloadCodec)]
pub struct Stations {
    pub nbt: Vec<u8>,
}

/// A station as the screen knows it: its graph (`TrackGraph`), name and block position.
#[derive(Clone, Debug, PartialEq)]
pub struct Station {
    pub graph: String,
    pub name: String,
    pub pos: [i32; 3],
}

static EDIT: OnceLock<ToServer<Edit>> = OnceLock::new();
static STATIONS: OnceLock<ToClient<Stations>> = OnceLock::new();
/// The stations the server last sent.
static KNOWN: Mutex<Vec<Station>> = Mutex::new(Vec::new());

pub fn known_stations() -> Vec<Station> {
    KNOWN.lock().unwrap().clone()
}

pub fn register(registrar: &mut dyn Registrar) {
    let item = registrar.item_key(schedule::ITEM);
    registrar.item_part(item, ScheduleItem);
    let mut payloads = registrar.payload_handlers();
    let mut view = payloads.registrar("1");
    let t = view.play_to_server_typed::<Edit>(PayloadId("create:configure_schedule".into()), |p, cx| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
        receive(host, player, &p);
        Ok(())
    });
    let _ = EDIT.set(t);
    let t = view.play_to_client_typed::<Stations>(PayloadId("create:schedule_stations".into()), |p, _cx| {
        let Ok(c) = crate::nbt_file::read(&p.nbt) else { return Ok(()) };
        let list = match c.get(&"S".into()) {
            Some(Tag::List(l)) => l
                .iter()
                .filter_map(|t| match t {
                    Tag::Compound(s) => {
                        let pos = match s.get(&"P".into()) {
                            Some(Tag::List(p)) if p.len() == 3 => {
                                let v: Vec<i32> = p.iter().map(|t| if let Tag::Int(i) = t { *i } else { 0 }).collect();
                                [v[0], v[1], v[2]]
                            }
                            _ => return None,
                        };
                        Some(Station { graph: schedule::string(s, "G"), name: schedule::string(s, "N"), pos })
                    }
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        };
        *KNOWN.lock().unwrap() = list;
        Ok(())
    });
    let _ = STATIONS.set(t);
}

pub fn send_edit(host: &mut dyn ClientHost, s: &Schedule) {
    if let Some(t) = EDIT.get() {
        let _ = t.send(host, &Edit { schedule: crate::nbt_file::write(&s.write()) });
    }
}

/// `ScheduleEditPacket.handle`: the main hand's schedule gets it (none when it has no entries),
/// then a 5 tick cooldown. The server reads and writes it again, as Create's codec does.
fn receive(host: &mut dyn ServerHost, player: PlayerRef, p: &Edit) {
    let Ok(tag) = crate::nbt_file::read(&p.schedule) else { return };
    let schedule = Schedule::read(&tag);
    let living = LivingRef::new(player.entity());
    let Some(held) = living.hand_item(&*host, Hand::Main).filter(|s| s.count() > 0) else { return };
    if held.item().id(&*host) != schedule::ITEM {
        return;
    }
    let mut stack = held.clone();
    let mut patch = Compound::new();
    if schedule.entries.is_empty() {
        patch.insert(format!("!{}", schedule::COMPONENT).as_str().into(), Tag::Compound(Compound::new()));
    } else {
        patch.insert(schedule::COMPONENT.into(), Tag::Compound(schedule.write()));
    }
    let _ = stack.apply_components(&patch);
    let _ = living.set_hand_item(host, Hand::Main, Some(stack));
    cooldown(host, player, &held);
}

fn cooldown(host: &mut dyn ServerHost, player: PlayerRef, stack: &ItemStack) {
    let group = host.item_cooldown_group(stack);
    let _ = player.set_item_cooldown(host, &group, 5);
}

/// Every station with a block (`GlobalStation.blockEntityPos != null`), for the screen.
fn station_list(host: &dyn ServerHost) -> Compound {
    use crate::trains::graph::model::PointType;
    let list = crate::trains::graph::with(host, |rw| {
        let mut out = Vec::new();
        for g in &rw.graphs {
            for p in g.points.values().filter(|p| p.kind == PointType::Station) {
                let Some((_, pos)) = &p.block else { continue };
                let name = match p.extra.get(&"Name".into()) {
                    Some(Tag::String(s)) => s.to_string_lossy(),
                    _ => crate::trains::station::station::DEFAULT_NAME.to_owned(),
                };
                let mut s = Compound::new();
                s.insert("G".into(), Tag::String(format!("{:032x}", g.id).as_str().into()));
                s.insert("N".into(), Tag::String(name.as_str().into()));
                s.insert("P".into(), Tag::List(pos.iter().map(|v| Tag::Int(*v)).collect()));
                out.push(Tag::Compound(s));
            }
        }
        out
    });
    let mut c = Compound::new();
    c.insert("S".into(), Tag::List(list));
    c
}

pub struct ScheduleItem;

#[mod_api::horizon_part]
impl ItemPart for ScheduleItem {
    /// `useOn`: as `use`.
    fn use_on(&self, host: HostSide<'_>, event: &mut mod_api::UseOnEvent<'_>) -> Option<InteractionResult> {
        Some(use_item(host, event.hand, event.player, event.player_entity_id, event.stack))
    }

    fn use_item(&self, host: HostSide<'_>, event: &mut mod_api::UseItemEvent<'_>) -> Option<InteractionResult> {
        Some(use_item(host, event.hand, event.player, event.player_entity_id, event.stack))
    }
}

/// `ScheduleItem.use`: the main hand, not sneaking, opens the screen (`openMenu`).
fn use_item(host: HostSide<'_>, hand: Hand, player: u128, entity_id: i32, stack: &ItemStack) -> InteractionResult {
    let h: &dyn Host = match &host {
        HostSide::Server(h) => &**h,
        HostSide::Client(h) => &**h,
    };
    if hand != Hand::Main || crate::wrench::sneaking(h, entity_id) {
        return InteractionResult::Pass;
    }
    match host {
        HostSide::Client(h) => {
            let components = stack.components().map(|c| c.as_nbt().clone());
            let _ = h;
            super::screen::request_open(components, stack.clone());
        }
        HostSide::Server(h) => {
            if let (Some(p), Some(t)) = (h.player(player), STATIONS.get()) {
                let nbt = crate::nbt_file::write(&station_list(&*h));
                let _ = t.send(h, p, &Stations { nbt });
            }
        }
    }
    InteractionResult::Success
}

/// `ScheduleItem.appendHoverText`: each destination's filter, the current one marked.
pub fn tooltip(host: &dyn ClientHost, event: &mut mod_api::ItemTooltipEvent<'_>) {
    if event.stack.item().id(host) != schedule::ITEM {
        return;
    }
    let components = event.stack.components().map(|c| c.as_nbt().clone());
    let Some(s) = Schedule::of_components(components.as_ref()) else { return };
    if s.entries.is_empty() {
        return;
    }
    let mut at = 1.min(event.lines.len());
    for (i, e) in s.entries.iter().enumerate() {
        if e.instruction.kind != "destination" {
            continue;
        }
        let current = i as i32 == s.saved_progress && s.entries.len() > 1;
        let prefix = schedule::colored(Text::literal(if current { "-> " } else { "> " }), schedule::GRAY);
        let line = prefix.append(schedule::colored(
            Text::literal(e.instruction.text()),
            if current { schedule::YELLOW } else { schedule::GOLD },
        ));
        event.lines.insert(at, (line, u32::MAX));
        at += 1;
    }
}

// --- Handing the schedule to a conductor. ---

/// What `handScheduleTo` needs from the seats and the runtime, filled in by the packages that
/// have them (C1/T5 seats, T7 runtime).
pub struct Handover {
    /// The train an entity sits in, and whether its seat is a conductor seat
    /// (`CarriageContraption.conductorSeats` has it). None: not seated on a train.
    pub seat: fn(&dyn ServerHost, i32) -> Option<(u128, bool)>,
    /// Whether the train has a schedule (`train.runtime.getSchedule() != null`).
    pub has_schedule: fn(&dyn ServerHost, u128) -> bool,
    /// `train.runtime.setSchedule(schedule, false)`.
    pub set_schedule: fn(&mut dyn ServerHost, u128, Schedule),
}

pub static HANDOVER: OnceLock<Handover> = OnceLock::new();

/// `ScheduleItem.handScheduleTo` for a click on entity `target` with the schedule: the train's
/// conductor takes it (the item is used up), or the player hears why not. None when the click
/// isn't one for the schedule.
pub fn hand_to(host: &mut dyn ServerHost, player: PlayerRef, hand: Hand, stack: &ItemStack, target: i32) -> Option<InteractionResult> {
    if stack.item().id(&*host) != schedule::ITEM {
        return None;
    }
    let components = stack.components().map(|c| c.as_nbt().clone());
    let s = Schedule::of_components(components.as_ref())?;
    let h = HANDOVER.get()?;
    let (train, conductor) = (h.seat)(&*host, target)?;
    let level = player.level(&*host)?;
    let deny = |host: &mut dyn ServerHost, key: &str| {
        let _ = player.action_bar(host, Text::translate(format!("create.{key}"), Vec::new()));
        fx::machines::deny_for(host, level, player.entity());
    };
    if !conductor {
        deny(host, "schedule.non_controlling_seat");
    } else if (h.has_schedule)(&*host, train) {
        deny(host, "schedule.remove_with_empty_hand");
    } else if s.entries.is_empty() {
        deny(host, "schedule.no_stops");
    } else {
        (h.set_schedule)(host, train, s);
        if let Some(at) = player.entity().position(&*host) {
            fx::play_at_block(host, level, fx::sounds::CONFIRM, at.map(|v| v.floor() as i32), 1.0, 1.0);
        }
        let msg = schedule::colored(Text::translate("create.schedule.applied_to_train", Vec::new()), schedule::GREEN);
        let _ = player.action_bar(host, msg);
        let rest = stack.clone().shrink(1);
        let _ = LivingRef::new(player.entity()).set_hand_item(host, hand, rest);
    }
    cooldown(host, player, stack);
    Some(InteractionResult::Success)
}
