//! The station (`StationBlock`, `StationBlockEntity`, `GlobalStation`'s name and assembly flag,
//! `StationRenderer`, `StationEditPacket`, `TrainEditPacket`).
//!
//! The station's block entity targets its track (T2's [`targeting::tick`]), keeps the assembly
//! area while the block is `assembling`, and tells clients what its screens show: the station's
//! name (`HorizonStationName`), the assembly area (`HorizonAssembly`), the last failure
//! (`LastException`, `FailedCarriageIndex`) and the train standing at it (`HorizonTrain`).
//! Edits from the screens come as payloads and are carried out in the level's tick, where
//! structures may be made.

use std::sync::{Mutex, OnceLock};

use mod_api::text::TextStyle;
use mod_api::{
    BlockEntityPart, BlockEntitySubmitEvent, BlockEntityTickEvent, BlockEntityTicksEvent, BlockEntityUpdateTagEvent,
    BlockPart, ClientHost, Compound, CubeFace, Flow, Hand, Host, HostSide, HostTransaction, InteractionResult, ItemPlace, ItemResource,
    LevelRef, PayloadCodec, PayloadId, Registrar, ServerHost, Tag, TerrainModelOptions, Text, ToServer,
};

use super::assembly::{self, Clicked, Failure, Info};
use super::train;
use crate::kinetics::geometry::Dir;
use crate::trains::graph::model::{self, PointType};
use crate::trains::graph::targeting;
use crate::trains::graph::tracks;
use crate::trains::track::mth::{self, V3};

pub const BLOCK: &str = "create:track_station";
pub const DEFAULT_NAME: &str = "Track Station";

// --- Station names in the graph (`GlobalStation.name`, `assembling`). ---

fn point_string(extra: &Compound, key: &str) -> Option<String> {
    match extra.get(&key.into()) {
        Some(Tag::String(s)) => Some(s.to_string_lossy()),
        _ => None,
    }
}

/// Every station's id and name, for the railway dump.
pub fn station_names(host: &dyn ServerHost) -> Vec<(u128, String)> {
    crate::trains::graph::with(host, |rw| {
        rw.graphs
            .iter()
            .flat_map(|g| g.points.values())
            .filter(|p| p.kind == PointType::Station)
            .map(|p| (p.id, point_string(&p.extra, "Name").unwrap_or_else(|| DEFAULT_NAME.to_owned())))
            .collect()
    })
}

fn station_name(host: &dyn ServerHost, id: u128) -> Option<String> {
    crate::trains::graph::with(host, |rw| {
        rw.find_point(id).map(|(_, p)| point_string(&p.extra, "Name").unwrap_or_else(|| DEFAULT_NAME.to_owned()))
    })
}

/// `updateStationState`: changes the station point's own fields. False without a point.
fn update_point(host: &dyn ServerHost, id: u128, f: impl FnOnce(&mut Compound)) -> bool {
    crate::trains::graph::with_mut(host, |rw| {
        let Some(p) = rw.graphs.iter_mut().find_map(|g| g.points.get_mut(&id)) else { return false };
        f(&mut p.extra);
        rw.version += 1;
        true
    })
}

// --- Server state. ---

/// The assembly areas (`assemblyAreas`), refreshed from the block entity: a cache, rebuilt
/// from the level whenever it is missing.
static AREAS: Mutex<Vec<(String, [i32; 3], Info, i64)>> = Mutex::new(Vec::new());
/// Block entities whose client data changed, per dimension.
static SYNCS: Mutex<Vec<(String, [i32; 3])>> = Mutex::new(Vec::new());
/// Screen edits waiting for their level's tick: dimension, player, edit.
static EDITS: Mutex<Vec<(u128, StationEdit)>> = Mutex::new(Vec::new());
static TRAIN_EDITS: Mutex<Vec<TrainEdit>> = Mutex::new(Vec::new());

fn area_of(dimension: &str, pos: [i32; 3]) -> Option<Info> {
    AREAS.lock().unwrap().iter().find(|a| a.0 == dimension && a.1 == pos).map(|a| a.2.clone())
}

fn set_area(dimension: &str, pos: [i32; 3], info: Option<Info>, now: i64) {
    let mut a = AREAS.lock().unwrap();
    a.retain(|a| !(a.0 == dimension && a.1 == pos));
    if let Some(i) = info {
        a.push((dimension.to_owned(), pos, i, now));
    }
}

fn forget_area(dimension: &str, pos: [i32; 3]) {
    AREAS.lock().unwrap().retain(|a| !(a.0 == dimension && a.1 == pos));
}

fn queue_sync(dimension: &str, pos: [i32; 3]) {
    let mut s = SYNCS.lock().unwrap();
    if !s.iter().any(|x| x.0 == dimension && x.1 == pos) {
        s.push((dimension.to_owned(), pos));
    }
}

/// Sets `key` when it differs; true when it did.
fn set_if(nbt: &mut Compound, key: &str, value: Option<Tag>) -> bool {
        match value {
        Some(v) => {
            if nbt.get(&key.into()) == Some(&v) {
                return false;
            }
            nbt.insert(key.into(), v);
            true
        }
        None => nbt.remove(&key.into()).is_some(),
    }
}

fn assembling(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    level.block_property(host, pos, "assembling").as_deref() == Some("true")
}

fn set_assembling(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], on: bool) {
    if assembling(&*host, level, pos) == on {
        return;
    }
    let wet = level.block_property(&*host, pos, "waterlogged").as_deref() == Some("true");
    let Some(new) = host.block_state_id(&format!("{BLOCK}[assembling={on},waterlogged={wet}]")) else { return };
    {
        let _ = level.set_block(host, pos, new, mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS);
    }
}

/// What the client shows of the train at the station.
fn train_tag(host: &dyn ServerHost, t: &train::Train) -> Tag {
    let mut c = Compound::new();
    c.insert("Id".into(), model::uuid_tag(t.id));
    c.insert("Name".into(), Tag::String(t.name.json().as_str().into()));
    c.insert("Icon".into(), Tag::String(t.icon.as_str().into()));
    c.insert("Spacings".into(), Tag::IntArray(t.carriages.iter().map(|c| c.spacing).collect()));
    c.insert("DoubleEnded".into(), Tag::Byte(i8::from(t.double_ended)));
    c.insert("Backwards".into(), Tag::Byte(i8::from(t.backwards)));
    c.insert("CanDisassemble".into(), Tag::Byte(i8::from(assembly::can_disassemble(host, t))));
    Tag::Compound(c)
}

/// The station block entity's server tick.
fn tick(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], nbt: &mut Compound) -> bool {
    let dimension = level.dimension_id().to_owned();
    let mut changed = targeting::tick(host, level, pos, nbt, PointType::Station);
    let id = nbt.get(&"Id".into()).and_then(model::uuid_of).unwrap_or(0);
    let name = station_name(&*host, id);
    changed |= set_if(nbt, "HorizonStationName", name.map(|n| Tag::String(n.as_str().into())));
    let present = train::with(&*host, |t| t.at_station(id).cloned());
    // An empty compound, not a removed key, when no train is here: clients merge synced tags, so
    // a removed key would stay on them (Create reads an absent `ImminentTrain` as null instead).
    let shown = present.as_ref().map_or_else(|| Tag::Compound(Compound::new()), |t| train_tag(&*host, t));
    changed |= set_if(nbt, "HorizonTrain", Some(shown));
    if assembling(&*host, level, pos) {
        let now = level.game_time(&*host).unwrap_or(0);
        let fresh = AREAS.lock().unwrap().iter().any(|a| a.0 == dimension && a.1 == pos && now - a.3 < 10 && now >= a.3);
        if !fresh {
            let info = assembly::refresh(&*host, level, pos, nbt);
            set_area(&dimension, pos, info, now);
        }
        let tag = area_of(&dimension, pos).map(|i| Tag::Compound(i.to_nbt(pos)));
        changed |= set_if(nbt, "HorizonAssembly", tag);
    } else {
        forget_area(&dimension, pos);
        changed |= set_if(nbt, "HorizonAssembly", None);
        changed |= set_if(nbt, "LastException", None);
        changed |= set_if(nbt, "FailedCarriageIndex", None);
    }
    if changed {
        queue_sync(&dimension, pos);
    }
    changed
}

/// `exception`: the failure remembered for the assembly screen.
fn record_failure(nbt: &mut Compound, failure: Option<&Failure>) {
    match failure {
        Some(f) => {
            let mut e = Compound::new();
            e.insert("Component".into(), Tag::String(f.json().as_str().into()));
            nbt.insert("LastException".into(), Tag::Compound(e));
            nbt.insert("FailedCarriageIndex".into(), Tag::Int(f.carriage));
        }
        None => {
            nbt.remove(&"LastException".into());
            nbt.remove(&"FailedCarriageIndex".into());
        }
    }
}

fn entity_data(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<Compound> {
    host.block_entity(level, pos).and_then(|e| e.data(host))
}

fn merge(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], write: Compound, remove: &[&str]) {
    let Some(entity) = host.block_entity(level, pos) else { return };
    let _ = entity.merge_data(host, write);
    if !remove.is_empty() {
        let mut data = entity.data(&*host).unwrap_or_default();
        let mut any = false;
        for k in remove {
            any |= data.remove(&(*k).into()).is_some();
        }
        if any {
            let _ = entity.replace_data(host, data);
        }
    }
    queue_sync(level.dimension_id(), pos);
}

/// `tryDisassembleTrain`: the train at the station put back. True when it was.
fn try_disassemble(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], nbt: &Compound) -> bool {
    let id = nbt.get(&"Id".into()).and_then(model::uuid_of).unwrap_or(0);
    let Some(t) = train::with(&*host, |ts| ts.at_station(id).cloned()) else { return false };
    let Some((dir, track, _)) = assembly::assembly_direction(&*host, level, nbt, pos) else { return false };
    if !assembly::disassemble(host, level, &t, dir, track) {
        return false;
    }
    let mut write = Compound::new();
    write.insert("PrevTrainName".into(), Tag::String(t.name.json().as_str().into()));
    write.insert("PrevTrainColor".into(), Tag::Int(t.map_color));
    write.insert("HorizonTrain".into(), Tag::Compound(Compound::new()));
    merge(host, level, pos, write, &[]);
    crate::fx::play_at_block(host, level, crate::fx::sounds::CONTRAPTION_DISASSEMBLE, pos, 1.0, 1.0);
    true
}

/// `enterAssemblyMode`.
fn enter_assembly(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> bool {
    if assembling(&*host, level, pos) {
        return false;
    }
    let Some(nbt) = entity_data(&*host, level, pos) else { return false };
    try_disassemble(host, level, pos, &nbt);
    if !assembly::can_assemble_here(&*host, level, &nbt, pos) {
        return false;
    }
    set_assembling(host, level, pos, true);
    let id = nbt.get(&"Id".into()).and_then(model::uuid_of).unwrap_or(0);
    update_point(&*host, id, |e| {
        e.insert("Assembling".into(), Tag::Byte(1));
    });
    forget_area(level.dimension_id(), pos);
    true
}

/// `exitAssemblyMode`.
fn exit_assembly(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    if !assembling(&*host, level, pos) {
        return;
    }
    forget_area(level.dimension_id(), pos);
    set_assembling(host, level, pos, false);
    if let Some(nbt) = entity_data(&*host, level, pos) {
        let id = nbt.get(&"Id".into()).and_then(model::uuid_of).unwrap_or(0);
        update_point(&*host, id, |e| {
            e.insert("Assembling".into(), Tag::Byte(0));
        });
    }
    merge(host, level, pos, Compound::new(), &["LastException", "FailedCarriageIndex", "HorizonAssembly"]);
}

/// `assemble`. True when a train was made.
fn assemble(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], player: u128) -> bool {
    let Some(nbt) = entity_data(&*host, level, pos) else { return false };
    let id = nbt.get(&"Id".into()).and_then(model::uuid_of).unwrap_or(0);
    let result = assembly::assemble(host, level, pos, &nbt, id, Some(player));
    let mut write = Compound::new();
    match &result {
        Ok(_) => {
            merge(host, level, pos, write, &["LastException", "FailedCarriageIndex", "PrevTrainName", "PrevTrainColor"]);
            crate::fx::play_at_block(host, level, crate::fx::sounds::CONTRAPTION_ASSEMBLE, pos, 1.0, 1.0);
        }
        Err(f) => {
            record_failure(&mut write, Some(f));
            merge(host, level, pos, write, &[]);
        }
    }
    forget_area(level.dimension_id(), pos);
    result.is_ok()
}

/// `StationEditPacket.applySettings`.
fn apply_edit(host: &mut dyn ServerHost, level: LevelRef, player: u128, edit: &StationEdit) {
    let Some(pos) = parse_pos(&edit.pos) else { return };
    if level.block(&*host, pos).map(|b| b.id(&*host)).as_deref() != Some(BLOCK) {
        return;
    }
    let Some(nbt) = entity_data(&*host, level, pos) else { return };
    if !edit.name.trim().is_empty() {
        let id = nbt.get(&"Id".into()).and_then(model::uuid_of).unwrap_or(0);
        let name = edit.name.chars().take(25).collect::<String>();
        update_point(&*host, id, |e| {
            e.insert("Name".into(), Tag::String(name.as_str().into()));
        });
        queue_sync(level.dimension_id(), pos);
    }
    let assembly_mode = edit.action.contains("mode");
    let is_assembling = assembling(&*host, level, pos);
    if edit.action.contains("assemble") || edit.action.contains("disassemble") {
        if !is_assembling {
            return;
        }
        let complete = if edit.action.contains("disassemble") {
            if try_disassemble(host, level, pos, &nbt) {
                forget_area(level.dimension_id(), pos);
            }
            false
        } else {
            assemble(host, level, pos, player)
        };
        if !complete {
            return;
        }
    }
    if assembly_mode {
        enter_assembly(host, level, pos);
    } else {
        exit_assembly(host, level, pos);
    }
}

/// `TrainEditPacket`: a name (when not blank), an icon.
fn apply_train_edit(host: &mut dyn ServerHost, edit: &TrainEdit) {
    let Some(id) = u128::from_str_radix(&edit.id, 16).ok() else { return };
    train::with_mut(&*host, |ts| {
        let Some(t) = ts.get_mut(id) else { return };
        if !edit.name.trim().is_empty() {
            t.name = train::Name::Literal(edit.name.chars().take(35).collect());
        }
        if train::ICONS.iter().any(|(i, _, _)| *i == edit.icon) {
            t.icon = edit.icon.clone();
        }
    });
}

fn parse_pos(s: &str) -> Option<[i32; 3]> {
    let mut it = s.split_whitespace().map(|v| v.parse::<i32>().ok());
    Some([it.next()??, it.next()??, it.next()??])
}

/// The level's tick: screen edits, then the client syncs.
pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef) {
    let dimension = level.dimension_id().to_owned();
    let edits: Vec<(u128, StationEdit)> = {
        let mut e = EDITS.lock().unwrap();
        let (mine, rest): (Vec<_>, Vec<_>) = e.drain(..).partition(|(_, x)| x.dimension == dimension);
        *e = rest;
        mine
    };
    for (player, edit) in edits {
        apply_edit(host, level, player, &edit);
    }
    let train_edits = std::mem::take(&mut *TRAIN_EDITS.lock().unwrap());
    for e in train_edits {
        apply_train_edit(host, &e);
    }
    let syncs: Vec<[i32; 3]> = {
        let mut s = SYNCS.lock().unwrap();
        let (mine, rest): (Vec<_>, Vec<_>) = s.drain(..).partition(|x| x.0 == dimension);
        *s = rest;
        mine.into_iter().map(|x| x.1).collect()
    };
    for pos in syncs {
        host.block_entity_sync(pos);
    }
}

// --- Clicks. ---

fn sneaking(host: &dyn Host, entity: i32) -> bool {
    crate::wrench::sneaking(host, entity)
}

/// The station block used (`StationBlock.useItemOn`) and a track of an assembly area used
/// (`TrackBlock.useItemOn` → `trackClicked`), on the server; the client opens the screen.
pub fn use_item_on_block(host: HostSide, event: &mut mod_api::UseItemOnBlockEvent<'_>) -> Flow {
    if event.phase != mod_api::UsePhase::Block {
        return Flow::Continue;
    }
    let click = event.click;
    match host {
        HostSide::Client(h) => {
            if client_answer(&*h, event).is_some() {
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
            Flow::Continue
        }
        HostSide::Server(host) => {
            let Some(level) = host.level(click.dimension.key().id()) else { return Flow::Continue };
            let id = crate::contraptions::id_at(&*host, level, click.pos);
            if id == BLOCK {
                if sneaking(&*host, click.player_entity_id) {
                    return Flow::Continue;
                }
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
            if tracks::material_of(&id).is_none() {
                return Flow::Continue;
            }
            let dimension = level.dimension_id().to_owned();
            let stations: Vec<([i32; 3], Info)> = AREAS
                .lock()
                .unwrap()
                .iter()
                .filter(|a| a.0 == dimension && a.2.contains(click.pos))
                .map(|a| (a.1, a.2.clone()))
                .collect();
            if stations.is_empty() {
                return Flow::Continue;
            }
            let Some(player) = host.player(click.player) else { return Flow::Continue };
            let creative = player.is_creative(&*host).unwrap_or(false);
            let held = click.stack.map(|s| s.item().id(&*host)).unwrap_or_default();
            for (station, _) in stations {
                // `trackClicked` refreshes first.
                let Some(nbt) = entity_data(&*host, level, station) else { continue };
                let Some(info) = assembly::refresh(&*host, level, station, &nbt) else { continue };
                let now = level.game_time(&*host).unwrap_or(0);
                set_area(&dimension, station, Some(info.clone()), now);
                let outcome = assembly::track_clicked(host, level, &info, click.pos, &held, creative);
                let done = match outcome {
                    Clicked::Pass => false,
                    Clicked::Done => true,
                    Clicked::Message(key) => {
                        let mut text = Text::translate(format!("create.{key}"), Vec::new());
                        if key.ends_with("no_other_sizes") {
                            let mut style = TextStyle::default();
                            style.color = Some("red".into());
                            text = text.with_style(style);
                        }
                        let _ = player.action_bar(host, text);
                        if key.ends_with("bogey_created") {
                            if !creative && let Some(stack) = click.stack {
                                let place = ItemPlace::PlayerHand { player: click.player, hand: click.hand };
                                let resource = ItemResource::of(stack);
                                let _ = host.transaction(|host, tx| Ok::<_, ()>(place.extract(host, tx, &resource, 1)));
                            }
                            true
                        } else {
                            false
                        }
                    }
                };
                if done {
                    forget_area(&dimension, station);
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
            }
            Flow::Continue
        }
    }
}

/// The client's answer to a click on a station or an assembly track.
pub fn client_answer(host: &dyn ClientHost, event: &mod_api::UseItemOnBlockEvent<'_>) -> Option<InteractionResult> {
    if event.phase != mod_api::UsePhase::Block {
        return None;
    }
    let click = event.click;
    let level = host.level(click.dimension.key().id())?;
    let id = level.block(host, click.pos)?.id(host);
    if id == BLOCK {
        if sneaking(host, click.player_entity_id) || click.hand != Hand::Main {
            return None;
        }
        super::screens::request_open(click.dimension.key().id(), click.pos);
        return Some(InteractionResult::Success);
    }
    if tracks::material_of(&id).is_some() {
        let dim = click.dimension.key().id();
        if CLIENT_AREAS.lock().unwrap().iter().any(|(_, d, i)| d == dim && i.contains(click.pos)) {
            return Some(InteractionResult::Success);
        }
    }
    None
}

// --- Payloads (`StationEditPacket`, `TrainEditPacket`). ---

/// A station screen's edit: `action` holds the words `mode` (stay in, or enter, assembly mode),
/// `assemble` or `disassemble`; `name` the station's new name (blank: unchanged).
#[derive(Debug, Clone, PayloadCodec)]
pub struct StationEdit {
    pub dimension: String,
    pub pos: String,
    pub action: String,
    pub name: String,
}

/// A train's new name (blank: unchanged) and icon; `id` in hex.
#[derive(Debug, Clone, PayloadCodec)]
pub struct TrainEdit {
    pub id: String,
    pub name: String,
    pub icon: String,
}

static SEND_EDIT: OnceLock<ToServer<StationEdit>> = OnceLock::new();
static SEND_TRAIN: OnceLock<ToServer<TrainEdit>> = OnceLock::new();

pub fn send_edit(host: &mut dyn ClientHost, edit: &StationEdit) {
    if let Some(t) = SEND_EDIT.get() {
        let _ = t.send(host, edit);
    }
}

pub fn send_train_edit(host: &mut dyn ClientHost, edit: &TrainEdit) {
    if let Some(t) = SEND_TRAIN.get() {
        let _ = t.send(host, edit);
    }
}

// --- The block entity. ---

pub struct StationEntity;

#[mod_api::horizon_part]
impl BlockPart for StationEntity {}

#[mod_api::horizon_part]
impl BlockEntityPart for StationEntity {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let Some(level) = host.level(host.dimension()) else { return };
        if !tick(host, level, event.pos, &mut event.entity.nbt) {
            *event.reply = mod_api::BlockEntityTickReply::Unchanged;
        }
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        Some(event.entity.nbt.clone())
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        render(host, event);
    }

    fn block_entity_render_bounding_box(&self, _: &dyn ClientHost, event: &mut mod_api::BlockEntityRenderBoundingBoxEvent<'_>) {
        // `shouldRenderOffScreen`: the assembly overlay reaches far.
        for (dst, src) in event.bounds.iter_mut().zip([-130.0f32, -8.0, -130.0, 131.0, 9.0, 131.0]) {
            *dst = src;
        }
    }

    fn block_entity_view_distance(&self, _: &dyn ClientHost, event: &mut mod_api::BlockEntityViewDistanceEvent<'_>) {
        event.distance = 192.0;
    }
}

pub fn register(registrar: &mut dyn Registrar) {
    let ty = registrar.block_entity_type("track_station").blocks(&["track_station"]).build();
    let attached = registrar.block_entity_part(&ty, StationEntity);
    debug_assert!(attached.is_ok(), "the station part attaches once: {attached:?}");
    let mut payloads = registrar.payload_handlers();
    let mut view = payloads.registrar("1");
    let token = view.play_to_server_typed::<StationEdit>(PayloadId("create:station_edit".into()), |packet, cx| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        EDITS.lock().unwrap().push((player.uuid(), packet));
        Ok(())
    });
    let _ = SEND_EDIT.set(token);
    let token = view.play_to_server_typed::<TrainEdit>(PayloadId("create:train_edit".into()), |packet, _cx| {
        TRAIN_EDITS.lock().unwrap().push(packet);
        Ok(())
    });
    let _ = SEND_TRAIN.set(token);
}

// --- Drawing (`StationRenderer`). ---

/// The assembly areas this client draws, by station: the screen and the clicks read them.
pub static CLIENT_AREAS: Mutex<Vec<([i32; 3], String, Info)>> = Mutex::new(Vec::new());
/// Each station's flag (`flag`): value, target, animation time of the last step.
static FLAGS: Mutex<Vec<([i32; 3], f32, f32, f64)>> = Mutex::new(Vec::new());


const X: [f32; 3] = [1.0, 0.0, 0.0];
const Y: [f32; 3] = [0.0, 1.0, 0.0];

/// The flag's value this frame, chased linearly at 0.1 a tick towards `target`.
fn flag_value(pos: [i32; 3], target: f32, time: f64) -> f32 {
    let mut flags = FLAGS.lock().unwrap();
    let i = match flags.iter().position(|f| f.0 == pos) {
        Some(i) => i,
        None => {
            flags.push((pos, target, target, time));
            flags.len() - 1
        }
    };
    let f = &mut flags[i];
    let dt = (time - f.3).clamp(0.0, 40.0) as f32;
    f.3 = time;
    f.2 = target;
    if f.1 < target {
        f.1 = (f.1 + 0.1 * dt).min(target);
    } else {
        f.1 = (f.1 - 0.1 * dt).max(target);
    }
    let v = f.1;
    if flags.len() > 512 {
        flags.remove(0);
    }
    v
}

/// `resolveFlagAngle`: the flag's turn and whether it is flipped.
fn flag_angle(host: &dyn ClientHost, level: LevelRef, pos: [i32; 3], nbt: &Compound) -> Option<(f32, bool)> {
    let (track_pos, front) = assembly::target(nbt, pos)?;
    let track = tracks::read_track(host, level, track_pos)?;
    let axis = mth::scale(track.axes()[0], if front { 1.0 } else { -1.0 });
    let nearest = assembly::nearest([axis[0], 0.0, axis[2]]);
    let y_rot = -yaw_of(nearest) - 90.0;
    let diff = [f64::from(track_pos[0] - pos[0]), 0.0, f64::from(track_pos[2] - pos[2])];
    if mth::length_sqr(diff) == 0.0 {
        return Some((y_rot, false));
    }
    let cw = clockwise(nearest).normal().map(f64::from);
    Some((y_rot, mth::dot(diff, cw) > 0.0))
}

/// `Direction.toYRot`.
fn yaw_of(d: Dir) -> f32 {
    match d {
        Dir::South => 0.0,
        Dir::West => 90.0,
        Dir::North => 180.0,
        Dir::East => 270.0,
        _ => 0.0,
    }
}

fn clockwise(d: Dir) -> Dir {
    match d {
        Dir::North => Dir::East,
        Dir::East => Dir::South,
        Dir::South => Dir::West,
        Dir::West => Dir::North,
        o => o,
    }
}

/// `AngleHelper.horizontalAngle`.
fn horizontal_angle(d: Dir) -> f32 {
    match d {
        Dir::South => 0.0,
        Dir::West => 270.0,
        Dir::North => 180.0,
        Dir::East => 90.0,
        _ => 0.0,
    }
}

/// `renderFlag` with `transformFlag`.
pub fn draw_flag(draw: &mut dyn mod_api::BlockEntityDrawContext, part: &str, value: f32, target: f32, y_rot: f32, flipped: bool) {
    let Some(model) = crate::features::shared().models.get(part, Dir::Up) else { return };
    let mut progress = (value * 5.0).min(1.0).powi(2);
    let settled = (value - target).abs() < 1e-3;
    if target > 0.0 && !settled && progress == 1.0 {
        let wiggle = (value - 0.2) / 0.8;
        progress += ((wiggle * std::f32::consts::TAU * 4.0).sin() / 8.0) / (8.0 * wiggle).max(1.0);
    }
    let nudge = 0.001_953_125f32;
    draw.push();
    draw.translate([0.5, 0.5, 0.5]);
    draw.rotate_about(Y, y_rot, [0.0; 3]);
    draw.translate([nudge, 0.59375, if flipped { 0.875 - nudge } else { 0.125 + nudge }]);
    draw.translate([-0.5, -0.5, -0.5]);
    draw.rotate_about(X, if flipped { 1.0 } else { -1.0 } * (progress * 90.0 + 270.0), [0.0; 3]);
    draw.translate([0.03125, 0.0, 0.0]);
    draw.rotate_about(Y, if flipped { 0.0 } else { 180.0 }, [0.0; 3]);
    draw.translate([-0.03125, 0.0, 0.0]);
    let _ = draw.terrain_model(model, TerrainModelOptions::default());
    draw.pop();
}

/// The assembling overlay (`track_overlay/assembling`): four boxes, tinted.
fn draw_assembly_cell(draw: &mut dyn mod_api::BlockEntityDrawContext, tint: u32) {
    const SPRITE: &str = "create:block/track_assembly_overlay";
    let boxes: [([f32; 3], [f32; 3], bool); 4] = [
        ([-2.95, -2.05625, 1.9], [8.0, 2.24375, 6.1], false),
        ([-2.95, -2.05625, 9.9], [8.0, 2.24375, 14.1], false),
        ([8.0, -2.05625, 1.9], [18.95, 2.24375, 6.1], true),
        ([8.0, -2.05625, 9.9], [18.95, 2.24375, 14.1], true),
    ];
    for (from, to, swap) in boxes {
        let (north, south) = if swap { ([11.0, 5.0, 0.0, 9.0], [0.0, 5.0, 11.0, 9.0]) } else { ([0.0, 5.0, 11.0, 9.0], [11.0, 5.0, 0.0, 9.0]) };
        let faces = [
            Some(CubeFace::new(SPRITE).with_uv([11.0, 10.0, 0.0, 14.0])),
            Some(CubeFace::new(SPRITE).with_uv([11.0, 0.0, 0.0, 4.0])),
            Some(CubeFace::new(SPRITE).with_uv(north)),
            Some(CubeFace::new(SPRITE).with_uv(south)),
            None,
            None,
        ];
        let _ = draw.cube(from, to, faces, tint);
    }
}

/// `TrackTargetingBehaviour.render` for a straight track: the station's overlay.
fn draw_track_overlay(draw: &mut dyn mod_api::BlockEntityDrawContext, axis: V3, front: bool) {
    let Some(model) = crate::features::shared().models.get("track_overlay_station", Dir::North) else { return };
    let step = if front { 1.0 } else { -1.0 };
    let diff = mth::normalize(mth::scale(axis, step));
    let len = f64::from(((diff[0] * diff[0] + diff[2] * diff[2]) as f32).sqrt());
    let yaw = diff[0].atan2(diff[2]);
    let pitch = len.atan2(diff[1]) - std::f64::consts::FRAC_PI_2;
    let slope = axis[1] != 0.0;
    draw.push();
    draw.translate([0.5, 0.5, 0.5]);
    draw.rotate_about(Y, yaw.to_degrees() as f32, [0.0; 3]);
    draw.rotate_about(X, pitch.to_degrees() as f32, [0.0; 3]);
    draw.translate([-0.5, -0.5, -0.5]);
    draw.translate([0.0, if slope { 0.4375 } else { 0.0 }, if slope { step as f32 * 2.5 / 16.0 } else { 0.0 }]);
    draw.translate([0.5, 0.0, 0.5]);
    draw.scale([1.0625; 3]);
    draw.translate([-0.5, 0.0, -0.5]);
    let _ = draw.terrain_model(model, TerrainModelOptions::default());
    draw.pop();
}

fn render(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    let dim = host.dimension();
    let Some(level) = host.level(&dim) else { return };
    let pos = event.pos;
    let nbt = &event.entity.nbt;
    let Some((track_pos, front)) = assembly::target(nbt, pos) else { return };
    let Some(track) = tracks::read_track(host, level, track_pos) else { return };
    let is_assembling = assembling(host, level, pos);
    let present = has_train(nbt);
    let time = event.draw.animation_time();
    let target = if present || is_assembling { 1.0 } else { 0.0 };
    let value = flag_value(pos, target, time);
    let angle = flag_angle(host, level, pos, nbt);
    let offset = [track_pos[0] - pos[0], track_pos[1] - pos[1], track_pos[2] - pos[2]].map(|v| v as f32);
    let info = match nbt.get(&"HorizonAssembly".into()) {
        Some(Tag::Compound(c)) if is_assembling => Info::from_nbt(c, pos),
        _ => None,
    };
    {
        let mut areas = CLIENT_AREAS.lock().unwrap();
        match &info {
            Some(i) => {
                areas.retain(|a| a.0 != pos);
                areas.push((pos, dim.to_string(), i.clone()));
            }
            None => areas.retain(|a| a.0 != pos),
        }
    }
    if is_assembling && !present {
        if let Some((y, flipped)) = angle {
            draw_flag(event.draw, "station_flag_assemble", value, target, y, flipped);
        }
        let Some(info) = info else { return };
        if info.length == 0 {
            return;
        }
        let draw = &mut *event.draw;
        draw.push();
        draw.translate(offset);
        draw.rotate_about(Y, horizontal_angle(info.dir), [0.5, 0.5, 0.5]);
        draw.translate([0.0, 0.0, 1.0]);
        for i in 0..info.length {
            let tint = if info.bogeys.iter().any(|b| b.at == i) {
                Some(13303702)
            } else if info.valid_bogey_offset(i) {
                Some(9876991)
            } else {
                None
            };
            if let Some(t) = tint {
                draw_assembly_cell(draw, t);
            }
            draw.translate([0.0, 0.0, 1.0]);
        }
        draw.pop();
        return;
    }
    if let Some((y, flipped)) = angle {
        let part = if value > 0.75 { "station_flag_on" } else { "station_flag_off" };
        draw_flag(event.draw, part, value, target, y, flipped);
    }
    if nbt.contains_key(&"Bezier".into()) {
        return;
    }
    event.draw.push();
    event.draw.translate(offset);
    draw_track_overlay(event.draw, track.axes()[0], front);
    event.draw.pop();
}

/// The station's synced data on this client.
/// A train is at the station, as its synced data shows it (an empty `HorizonTrain` is none).
pub fn has_train(data: &Compound) -> bool {
    matches!(data.get(&"HorizonTrain".into()), Some(Tag::Compound(c)) if !c.is_empty())
}

pub fn client_data(host: &dyn ClientHost, pos: [i32; 3]) -> Option<Compound> {
    let level = host.level(&host.dimension())?;
    host.block_entity(level, pos).and_then(|e| e.data(host))
}
