//! Track targets (`TrackTargetingBlockItem`, `TrackTargetingBehaviour`, `TrackTargetingClient`):
//! a station, signal or observer item clicked on a track remembers the spot and the direction
//! (item components), and the block placed with it binds to that point of the graph: its block
//! entity's first ticks create the edge point (`createEdgePoint`) and its removal tells the point
//! (`blockEntityRemoved`).
//!
//! Until packages T3 (stations) and T6 (signals, observers) give these blocks their own block
//! entities, [`register`] gives them a plain one that only targets. Those packages call
//! [`tick`] from their block entity's tick instead and drop [`TEMP_ENTITIES`]; removal is heard
//! here either way.
//!
//! The graph stays on the server, so the client's overlay asks the server whether the hovered
//! spot is free (`create:track_target_query`) and draws Create's overlay model when it is.

use std::sync::{Arc, Mutex, OnceLock};

use mod_api::text::TextStyle;
use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockEntityTicksEvent, BlockPart, ClientHost, Compound, Flow, Hand, Host,
    HostSide, InteractionResult, ItemStack, LevelRef, LevelSide, LightCoords, LivingRef, ModelInstance,
    OnBlockStateChangeEvent, Overlay, PayloadCodec, PayloadId, PlayerRef, Registrar, RegistrationContext, ServerHost,
    Tag, Text, ToClient, ToServer,
};

use super::helper::{self, GraphLocation};
use super::location::{block_pos_tag, dim, read_block_pos};
use super::model::{self, EdgePoint, PointType};
use super::railways::Railways;
use super::tracks::{self, TrackWorld};
use crate::fx;
use crate::kinetics::geometry::Dir;
use crate::trains::track::mth::{self, V3};
use crate::trains::track::shape::Bezier;

/// The block items that target, and the point each makes.
pub const ITEMS: [(&str, PointType); 3] = [
    ("create:track_station", PointType::Station),
    ("create:track_signal", PointType::Signal),
    ("create:track_observer", PointType::Observer),
];

/// The blocks given a plain targeting block entity until their packages give them their own
/// (T3's station has its own: `trains::station::station`).
pub const TEMP_ENTITIES: [&str; 0] = [];

pub const SELECTED_POS: &str = "create:track_targeting_item_selected_pos";
pub const SELECTED_DIRECTION: &str = "create:track_targeting_item_selected_direction";
pub const SELECTED_BEZIER: &str = "create:track_targeting_item_bezier";
pub const COMPONENTS: [&str; 3] = [SELECTED_POS, SELECTED_DIRECTION, SELECTED_BEZIER];

/// `maxTrackPlacementLength`'s default.
const MAX_TRACK_PLACEMENT_LENGTH: f64 = 32.0;

fn kind_of_item(id: &str) -> Option<PointType> {
    ITEMS.iter().find(|(i, _)| *i == id).map(|(_, k)| *k)
}

fn kind_of_block(id: &str) -> Option<PointType> {
    kind_of_item(id)
}

/// `OverlapResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overlap {
    Valid,
    Occupied,
    Junction,
    NoTrack,
}

impl Overlap {
    pub fn feedback(self) -> Option<&'static str> {
        match self {
            Overlap::Valid => None,
            Overlap::Occupied => Some("track_target.occupied"),
            Overlap::Junction => Some("track_target.no_junctions"),
            Overlap::NoTrack => Some("track_target.invalid"),
        }
    }
}

/// A curve point (`BezierTrackPointLocation`): the curve's other end and the segment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BezierPoint {
    pub key: [i32; 3],
    pub segment: i32,
}

/// `withGraphLocation`.
pub fn overlap(
    rw: &Railways,
    world: &dyn TrackWorld,
    d: &Arc<str>,
    pos: [i32; 3],
    front: bool,
    bezier: Option<BezierPoint>,
    kind: PointType,
) -> (Overlap, Option<GraphLocation>) {
    let Some(track) = world.track(d, pos) else { return (Overlap::NoTrack, None) };
    let axes = track.axes();
    if bezier.is_none() && axes.len() > 1 {
        return (Overlap::Junction, None);
    }
    let location = match bezier {
        Some(b) => helper::bezier_location_at(rw, world, d, pos, front, b.key, b.segment),
        None => helper::location_at(rw, world, d, pos, front, axes[0]),
    };
    let Some(location) = location else { return (Overlap::NoTrack, None) };
    let Some(g) = rw.graph(location.graph) else { return (Overlap::NoTrack, None) };
    // Create's callback is never called when the edge is missing.
    let Some(edge) = g.edge(&location.edge[0], &location.edge[1]) else { return (Overlap::NoTrack, None) };
    let length = edge.length();
    for id in &edge.data.points {
        let Some(p) = g.points.get(id) else { continue };
        let distance = (location.position - p.location_on(&location.edge[0], length)).abs();
        if distance <= 0.75 && (!p.kind.can_coexist_with(kind, front) || distance >= 0.25) {
            return (Overlap::Occupied, Some(location));
        }
    }
    (Overlap::Valid, Some(location))
}

// --- Item components. ---

fn stack_nbt(host: &dyn Host, stack: &ItemStack) -> Compound {
    stack.to_nbt(host).unwrap_or_default()
}

fn components(nbt: &Compound) -> Compound {
    match nbt.get(&"components".into()) {
        Some(Tag::Compound(c)) => c.clone(),
        _ => Compound::new(),
    }
}

/// The selection a stack holds: track position, direction, curve point.
pub fn selection(host: &dyn Host, stack: &ItemStack) -> Option<([i32; 3], bool, Option<BezierPoint>)> {
    let c = components(&stack_nbt(host, stack));
    let pos = c.get(&SELECTED_POS.into()).and_then(read_block_pos)?;
    let front = matches!(c.get(&SELECTED_DIRECTION.into()), Some(Tag::Byte(b)) if *b != 0);
    let bezier = match c.get(&SELECTED_BEZIER.into()) {
        Some(Tag::Compound(b)) => Some(BezierPoint {
            key: b.get(&"curve_target".into()).and_then(read_block_pos).unwrap_or([0; 3]),
            segment: match b.get(&"segment".into()) {
                Some(Tag::Int(i)) => *i,
                _ => 0,
            },
        }),
        _ => None,
    };
    Some((pos, front, bezier))
}

/// Writes (Some) or clears (None) the selection of the stack in `hand`.
fn set_selection(host: &mut dyn ServerHost, player: PlayerRef, hand: Hand, sel: Option<([i32; 3], bool)>) {
    set_selection_on_curve(host, player, hand, sel.map(|(p, f)| (p, f, None)));
}

/// [`set_selection`] with the curve point (`TRACK_TARGETING_ITEM_BEZIER`) when on a curve.
fn set_selection_on_curve(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    hand: Hand,
    sel: Option<([i32; 3], bool, Option<BezierPoint>)>,
) {
    let living = LivingRef::new(player.entity());
    let Some(held) = living.hand_item(&*host, hand) else { return };
    if kind_of_item(&held.item().id(&*host)).is_none() {
        return;
    }
    let mut nbt = stack_nbt(&*host, &held);
    let mut c = components(&nbt);
    for k in COMPONENTS {
        c.remove(&k.into());
    }
    if let Some((pos, front, bezier)) = sel {
        c.insert(SELECTED_POS.into(), block_pos_tag(pos));
        c.insert(SELECTED_DIRECTION.into(), Tag::Byte(i8::from(front)));
        if let Some(b) = bezier {
            c.insert(
                SELECTED_BEZIER.into(),
                Tag::compound([("curve_target", block_pos_tag(b.key)), ("segment", Tag::Int(b.segment))]),
            );
        }
    }
    if c.is_empty() {
        nbt.remove(&"components".into());
    } else {
        nbt.insert("components".into(), Tag::Compound(c));
    }
    if let Some(stack) = ItemStack::from_nbt(&*host, &nbt) {
        let _ = living.set_hand_item(host, hand, Some(stack));
    }
}

fn status(host: &mut dyn ServerHost, player: PlayerRef, key: &str, color: Option<&str>) {
    let mut text = Text::translate(format!("create.{key}"), Vec::new());
    if let Some(c) = color {
        let mut style = TextStyle::default();
        style.color = Some(c.to_owned());
        text = text.with_style(style);
    }
    let _ = player.action_bar(host, text);
}

/// A block placed with a selection, waiting for its block entity.
struct Pending {
    dim: String,
    pos: [i32; 3],
    block: &'static str,
    data: Compound,
    player: u128,
    hand: Hand,
    ticks: u32,
}

static PENDING: Mutex<Vec<Pending>> = Mutex::new(Vec::new());

fn sneaking(host: &dyn Host, player: PlayerRef) -> bool {
    player.entity().is_shift_key_down(host) == Some(true)
}

/// The server's side of `TrackTargetingBlockItem.useOn`.
pub fn use_item_on_block(host: HostSide, event: &mut mod_api::UseItemOnBlockEvent<'_>) -> Flow {
    let HostSide::Server(host) = host else { return Flow::Continue };
    if event.phase != mod_api::UsePhase::ItemAfterBlock {
        return Flow::Continue;
    }
    let click = event.click;
    let Some(stack) = click.stack else { return Flow::Continue };
    let item = stack.item().id(&*host);
    let Some(kind) = kind_of_item(&item) else { return Flow::Continue };
    let Some(player) = host.player(click.player) else { return Flow::Continue };
    let Some(level) = host.level(click.dimension.key().id()) else { return Flow::Continue };
    let d = dim(level.dimension_id());
    let pos = click.pos;
    let selected = selection(&*host, stack);
    let answer = |event: &mut mod_api::UseItemOnBlockEvent<'_>, r: InteractionResult| {
        *event.cancellation_result = r;
        Flow::Cancel
    };
    if sneaking(&*host, player) && selected.is_some() {
        status(host, player, "track_target.clear", None);
        set_selection(host, player, click.hand, None);
        fx::play_at_block(host, level, fx::sounds::CONTROLLER_CLICK, pos, 1.0, 0.5);
        return answer(event, InteractionResult::Success);
    }
    let track = tracks::read_track(&*host, level, pos);
    if let Some(track) = track {
        let look = player.entity().view_vector(&*host).unwrap_or([0.0, 0.0, 1.0]);
        let (_, front) = tracks::nearest_axis(&track, look);
        let world = tracks::HostWorld::new(&*host);
        let (result, _) = super::with(&*host, |rw| overlap(rw, &world, &d, pos, front, None, kind));
        if let Some(feedback) = result.feedback() {
            status(host, player, feedback, Some("red"));
            fx::play_at_block(host, level, fx::sounds::DENY, pos, 0.5, 1.0);
            return answer(event, InteractionResult::Fail);
        }
        set_selection(host, player, click.hand, Some((pos, front)));
        status(host, player, "track_target.set", None);
        fx::play_at_block(host, level, fx::sounds::CONTROLLER_CLICK, pos, 1.0, 1.0);
        return answer(event, InteractionResult::Success);
    }
    let Some((selected, front, bezier)) = selected else {
        status(host, player, "track_target.missing", Some("red"));
        return answer(event, InteractionResult::Fail);
    };
    let replaceable = level
        .block(&*host, pos)
        .map(|b| b.id(&*host))
        .is_some_and(|id| crate::fluids::pipes::replaceable(&*host, level, pos, &id));
    let face = click.hit.face;
    let placed = if replaceable { pos } else { [pos[0] + face[0], pos[1] + face[1], pos[2] + face[2]] };
    let reach = if bezier.is_some() { MAX_TRACK_PLACEMENT_LENGTH + 16.0 } else { 16.0 };
    let dist_sqr: f64 = (0..3).map(|i| f64::from(selected[i] - placed[i]).powi(2)).sum();
    if dist_sqr >= reach * reach {
        status(host, player, "track_target.too_far", Some("red"));
        return answer(event, InteractionResult::Fail);
    }
    let mut data = Compound::new();
    data.insert("TargetDirection".into(), Tag::Byte(i8::from(front)));
    if let Some(b) = bezier {
        data.insert(
            "Bezier".into(),
            Tag::compound([
                ("Segment", Tag::Int(b.segment)),
                ("Key", block_pos_tag([b.key[0] - placed[0], b.key[1] - placed[1], b.key[2] - placed[2]])),
            ]),
        );
    }
    data.insert(
        "TargetTrack".into(),
        block_pos_tag([selected[0] - placed[0], selected[1] - placed[1], selected[2] - placed[2]]),
    );
    let block = ITEMS.iter().find(|(i, _)| *i == item).map(|(i, _)| *i).unwrap_or("create:track_station");
    PENDING.lock().unwrap().push(Pending {
        dim: level.dimension_id().to_owned(),
        pos: placed,
        block,
        data,
        player: click.player,
        hand: click.hand,
        ticks: 0,
    });
    // The block item places the block; its data follows in the level's tick.
    Flow::Continue
}

/// The client's answer: a target item on a track (or sneaking with a selection) selects.
pub fn client_use(host: &dyn ClientHost, event: &mod_api::UseItemOnBlockEvent<'_>) -> Option<InteractionResult> {
    if event.phase != mod_api::UsePhase::ItemAfterBlock {
        return None;
    }
    let click = event.click;
    let stack = click.stack?;
    kind_of_item(&stack.item().id(host))?;
    let player = host.local_player()?;
    let selected = selection(host, stack).is_some();
    if sneaking(host, player) && selected {
        return Some(InteractionResult::Success);
    }
    let level = host.level(click.dimension.key().id())?;
    if tracks::read_track(host, level, click.pos).is_some() {
        return Some(InteractionResult::Success);
    }
    if !selected {
        return Some(InteractionResult::Fail);
    }
    None
}

/// Blocks placed with a selection get its data; the stack forgets it.
pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef) {
    let mut pending = std::mem::take(&mut *PENDING.lock().unwrap());
    let mut keep = Vec::new();
    for mut p in pending.drain(..) {
        if p.dim != level.dimension_id() {
            keep.push(p);
            continue;
        }
        let placed = level.block(&*host, p.pos).map(|b| b.id(&*host)).as_deref() == Some(p.block);
        let entity = host.block_entity(level, p.pos);
        if placed && let Some(entity) = entity {
            let _ = entity.merge_data(host, p.data.clone());
            if let Some(player) = host.player(p.player) {
                set_selection(host, player, p.hand, None);
                status(host, player, "track_target.success", Some("green"));
            }
        } else if p.ticks < 2 {
            p.ticks += 1;
            keep.push(p);
        } else if let Some(player) = host.player(p.player) {
            // `stack.remove(...)` before `super.useOn`: the selection goes either way.
            set_selection(host, player, p.hand, None);
        }
    }
    PENDING.lock().unwrap().extend(keep);
    apply_curve_clicks(host, level);
    let removed = std::mem::take(&mut *REMOVED.lock().unwrap());
    let (mine, others): (Vec<_>, Vec<_>) = removed.into_iter().partition(|(d, _)| d == level.dimension_id());
    REMOVED.lock().unwrap().extend(others);
    for (d, pos) in mine {
        removed_block(host, &d, pos);
    }
}

// --- The block entity (`TrackTargetingBehaviour`). ---

fn bool_of(nbt: &Compound, key: &str) -> bool {
    matches!(nbt.get(&key.into()), Some(Tag::Byte(b)) if *b != 0)
}

/// `TrackTargetingBehaviour.tick` → `createEdgePoint`: binds the block entity at `pos` (data
/// `nbt`) to its point of kind `kind`. True when `nbt` changed.
pub fn tick(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], nbt: &mut Compound, kind: PointType) -> bool {
    let d = dim(level.dimension_id());
    let mut changed = false;
    if !nbt.contains_key(&"Id".into()) {
        let id = super::with_mut(&*host, |rw| rw.random_uuid());
        nbt.insert("Id".into(), model::uuid_tag(id));
        changed = true;
    }
    let mut id = nbt.get(&"Id".into()).and_then(model::uuid_of).unwrap_or(0);
    if let Some(m) = super::with_mut(&*host, |rw| rw.take_migration(&d, pos)) {
        nbt.insert("Migrate".into(), Tag::Compound(m));
        changed = true;
    }
    let migrating = nbt.contains_key(&"Migrate".into());
    if !migrating && super::with(&*host, |rw| rw.find_point(id).is_some_and(|(_, p)| p.kind == kind)) {
        return changed;
    }
    let Some(target) = nbt.get(&"TargetTrack".into()).and_then(read_block_pos) else { return changed };
    let track_pos = [pos[0] + target[0], pos[1] + target[1], pos[2] + target[2]];
    let world = tracks::HostWorld::new(&*host);
    let Some(track) = world.track(&d, track_pos) else { return changed };
    let mut front = bool_of(nbt, "TargetDirection");
    let bezier = match nbt.get(&"Bezier".into()) {
        Some(Tag::Compound(b)) => {
            let key = b.get(&"Key".into()).and_then(read_block_pos).unwrap_or([0; 3]);
            Some(BezierPoint {
                key: [key[0] + pos[0], key[1] + pos[1], key[2] + pos[2]],
                segment: match b.get(&"Segment".into()) {
                    Some(Tag::Int(i)) => *i,
                    _ => 0,
                },
            })
        }
        _ => None,
    };
    let block_dim = Arc::clone(&d);
    // A signal's block state `type` and reported power (`SignalBlockEntity.getReportedPower`).
    let signal_type = if kind == PointType::Signal { level.block_property(&*host, pos, "type") } else { None };
    let power = bool_of(nbt, "Power");
    let out = super::with_mut(&*host, |rw| {
        let loc = match bezier {
            Some(b) => helper::bezier_location_at(rw, &world, &d, track_pos, front, b.key, b.segment),
            None => helper::location_at(rw, &world, &d, track_pos, front, track.axes()[0]),
        }?;
        let g = rw.graph(loc.graph)?;
        let edge = g.edge(&loc.edge[0], &loc.edge[1])?;
        let prev = mth::scale(edge.direction_at(loc.position), if front { -1.0 } else { 1.0 });
        let mut writes: Vec<(&'static str, Option<Tag>)> = vec![("PrevAxis", Some(model::vec_list(prev)))];
        if let Some(Tag::List(_)) = nbt.get(&"RotatedAxis".into()) {
            let rotated = model::read_vec_list(nbt.get(&"RotatedAxis".into()));
            writes.push(("RotatedAxis", None));
            if mth::dot(prev, rotated) < f64::from(-0.85_f32) {
                front = !front;
                writes.push(("TargetDirection", Some(Tag::Byte(i8::from(front)))));
                return Some((None, writes));
            }
        }
        let length = edge.length();
        let direction = edge.direction(true);
        let ortho = bezier.is_none() && direction.iter().filter(|v| **v != 0.0).count() <= 1;
        writes.push(("Ortho", Some(Tag::Byte(i8::from(ortho)))));
        // Other points at this position (`EdgeData.get(type, position)`).
        let mut merge_into: Option<u128> = None;
        for other_id in &edge.data.points {
            let Some(other) = g.points.get(other_id) else { continue };
            if !mth::equal(other.location_on(&loc.edge[0], length), loc.position) {
                continue;
            }
            if other.kind == kind {
                if !other.kind.can_merge() {
                    return Some((None, writes));
                }
                merge_into = Some(other.id);
                break;
            }
            if !other.kind.can_coexist_with(kind, front) {
                return Some((None, writes));
            }
        }
        if let Some(oid) = merge_into {
            let graph = loc.graph;
            if let Some(p) = rw.graph_mut(graph).and_then(|g| g.points.get_mut(&oid)) {
                p.block_added(&block_dim, pos, front, signal_type.as_deref(), power);
            }
            rw.version += 1;
            writes.push(("Id", Some(model::uuid_tag(oid))));
            return Some((Some(oid), writes));
        }
        let migrate = match nbt.get(&"Migrate".into()) {
            Some(Tag::Compound(c)) => Some(c.clone()),
            _ => None,
        };
        writes.push(("Migrate", None));
        let mut point = EdgePoint::new(id, kind);
        if let Some(m) = &migrate {
            point.migrate_from(m);
        }
        let reverse = front || kind.single_block();
        point.edge = if reverse { loc.edge.clone() } else { [loc.edge[1].clone(), loc.edge[0].clone()] };
        point.position = if reverse { loc.position } else { length - loc.position };
        point.block_added(&block_dim, pos, front, signal_type.as_deref(), power);
        let graph = loc.graph;
        rw.add_point(graph, point).then_some((Some(id), writes))
    });
    let Some((made, writes)) = out else { return changed };
    for (k, v) in writes {
        match v {
            Some(t) => {
                nbt.insert(k.into(), t);
            }
            None => {
                nbt.remove(&k.into());
            }
        }
    }
    if let Some(m) = made {
        id = m;
    }
    let _ = id;
    true
}

/// Target blocks removed since the last level tick.
static REMOVED: Mutex<Vec<(String, [i32; 3])>> = Mutex::new(Vec::new());

/// `TrackTargetingBehaviour.destroy` → `blockEntityRemoved`: the points the block at `pos` was
/// part of forget it, and leave their graph when no block is left.
pub fn removed_block(host: &mut dyn ServerHost, dimension: &str, pos: [i32; 3]) {
    super::with_mut(&*host, |rw| {
        let mut gone: Vec<(u128, u128)> = Vec::new();
        for g in &mut rw.graphs {
            for p in g.points.values_mut() {
                let here = match &p.block {
                    Some((d, at)) => &**d == dimension && *at == pos,
                    None => p.blocks().contains(&pos) && p.edge[0].dim.as_ref() == dimension,
                };
                if here && p.block_removed(pos) {
                    gone.push((g.id, p.id));
                }
            }
        }
        for (g, id) in gone {
            rw.remove_point(g, id);
        }
        rw.version += 1;
    });
}

/// Hears target blocks go.
struct TargetBlock;

#[mod_api::horizon_part]
impl BlockPart for TargetBlock {
    fn on_block_state_change(&self, level: LevelSide, event: &mut OnBlockStateChangeEvent) {
        if event.predicted || !matches!(level, LevelSide::Server(_)) || event.state != event.old {
            return;
        }
        if event.old.block() == event.new.block() {
            return;
        }
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        REMOVED.lock().unwrap().push((event.dimension.key().id().to_owned(), pos));
    }
}

/// The plain targeting block entity, until T3 and T6 give the blocks their own.
struct TargetEntity;

#[mod_api::horizon_part]
impl BlockPart for TargetEntity {}

#[mod_api::horizon_part]
impl BlockEntityPart for TargetEntity {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let Some(level) = host.level(host.dimension()) else { return };
        let Some(block) = level.block(&*host, event.pos).map(|b| b.id(&*host)) else { return };
        let Some(kind) = kind_of_block(&block) else { return };
        if !tick(host, level, event.pos, &mut event.entity.nbt, kind) {
            *event.reply = mod_api::BlockEntityTickReply::Unchanged;
        }
    }
}

// --- The client's overlay (`TrackTargetingClient`). ---

#[derive(Debug, Clone, PayloadCodec)]
pub struct Query {
    /// `dimension x y z front kind`.
    pub spot: String,
}

#[derive(Debug, Clone, PayloadCodec)]
pub struct Answer {
    /// The query's spot, then `valid` or `invalid`.
    pub spot: String,
}

static ASK: OnceLock<ToServer<Query>> = OnceLock::new();
static TELL: OnceLock<ToClient<Answer>> = OnceLock::new();

#[derive(Clone, Debug, PartialEq)]
struct Hovered {
    dim: String,
    pos: [i32; 3],
    front: bool,
    kind: PointType,
    bezier: Option<BezierPoint>,
}

impl Hovered {
    fn encode(&self) -> String {
        let mut s =
            format!("{} {} {} {} {} {}", self.dim, self.pos[0], self.pos[1], self.pos[2], u8::from(self.front), self.kind.id());
        if let Some(b) = self.bezier {
            s.push_str(&format!(" {} {} {} {}", b.key[0], b.key[1], b.key[2], b.segment));
        }
        s
    }

    fn decode(s: &str) -> Option<Hovered> {
        let mut it = s.split_whitespace();
        let dim = it.next()?.to_owned();
        let mut n = [0; 3];
        for v in &mut n {
            *v = it.next()?.parse().ok()?;
        }
        let front = it.next()? == "1";
        let kind = PointType::parse(it.next()?)?;
        let rest: Vec<i32> = it.filter_map(|w| w.parse().ok()).collect();
        let bezier = (rest.len() == 4).then(|| BezierPoint { key: [rest[0], rest[1], rest[2]], segment: rest[3] });
        Some(Hovered { dim, pos: n, front, kind, bezier })
    }
}

/// The client's hovered spot, and the server's answer for it.
static CLIENT: Mutex<(Option<Hovered>, Option<bool>)> = Mutex::new((None, None));

pub fn register(registrar: &mut dyn Registrar, _context: &RegistrationContext) {
    for (block, _) in ITEMS {
        let key = registrar.block_key(block);
        registrar.block_part(key, TargetBlock);
    }
    if !TEMP_ENTITIES.is_empty() {
        let types = registrar.block_entity_type("track_target").blocks(&TEMP_ENTITIES).build();
        let attached = registrar.block_entity_part(&types, TargetEntity);
        debug_assert!(attached.is_ok(), "the track target part attaches once: {attached:?}");
    }
    let mut payloads = registrar.payload_handlers();
    let mut view = payloads.registrar("1");
    let token = view.play_to_server_typed::<Query>(PayloadId("create:track_target_query".into()), |packet, cx| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
        let Some(h) = Hovered::decode(&packet.spot) else { return Ok(()) };
        let d = dim(&h.dim);
        let world = tracks::HostWorld::new(&*host);
        let (result, _) = super::with(&*host, |rw| overlap(rw, &world, &d, h.pos, h.front, h.bezier, h.kind));
        if let Some(tell) = TELL.get() {
            let spot = format!("{} {}", packet.spot, if result == Overlap::Valid { "valid" } else { "invalid" });
            let _ = tell.send(host, player, &Answer { spot });
        }
        Ok(())
    });
    let _ = ASK.set(token);
    let token = view.play_to_client_typed::<Answer>(PayloadId("create:track_target_answer".into()), |packet, _cx| {
        let Some((spot, verdict)) = packet.spot.rsplit_once(' ') else { return Ok(()) };
        let mut c = CLIENT.lock().unwrap();
        if c.0.as_ref().map(Hovered::encode).as_deref() == Some(spot) {
            c.1 = Some(verdict == "valid");
        }
        Ok(())
    });
    let _ = TELL.set(token);
    let token = view.play_to_server_typed::<CurveSelect>(PayloadId("create:curved_track_select".into()), |packet, cx| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        let n: Vec<i32> = packet.spot.split_whitespace().filter_map(|w| w.parse().ok()).collect();
        if let Ok(n) = <[i32; 9]>::try_from(n) {
            CURVE_CLICKS.lock().unwrap().push((player.uuid(), n));
        }
        Ok(())
    });
    let _ = SELECT_CURVE.set(token);
}

/// `TrackTargetingClient.clientTick`: what the held target item points at.
pub fn client_tick(host: &mut dyn ClientHost) {
    let hovered = hovered(&*host);
    let mut c = CLIENT.lock().unwrap();
    if hovered == c.0 {
        return;
    }
    c.0 = hovered.clone();
    c.1 = None;
    drop(c);
    if let (Some(h), Some(ask)) = (hovered, ASK.get()) {
        let _ = ask.send(host, &Query { spot: h.encode() });
    }
}

fn hovered(host: &dyn ClientHost) -> Option<Hovered> {
    let player = host.local_player()?;
    let stack = LivingRef::new(player.entity()).hand_item(host, Hand::Main)?;
    let kind = kind_of_item(&stack.item().id(host))?;
    let dimension = host.dimension().to_owned();
    if let Some((pos, front, bezier)) = selection(host, &stack) {
        return Some(Hovered { dim: dimension, pos, front, kind, bezier });
    }
    let look = player.entity().view_vector(host)?;
    // A curve under the view (T1's `TrackBlockOutline.result`).
    if let Some(sel) = crate::trains::track::outline::selection() {
        let front = mth::dot(look, sel.direction) < 0.0;
        let bezier = Some(BezierPoint { key: sel.target, segment: sel.segment });
        return Some(Hovered { dim: dimension, pos: sel.pos, front, kind, bezier });
    }
    let Some(mod_api::CrosshairTarget::Block { pos, .. }) = host.crosshair_target() else { return None };
    let pos = [pos.x, pos.y, pos.z];
    let level = host.level(&dimension)?;
    let track = tracks::read_track(host, level, pos)?;
    let (_, front) = tracks::nearest_axis(&track, look);
    Some(Hovered { dim: dimension, pos, front, kind, bezier: None })
}

// --- Curves (`TrackTargetingBlockItem.useOnCurve`, `CurvedTrackSelectionPacket`). ---

#[derive(Debug, Clone, PayloadCodec)]
pub struct CurveSelect {
    /// `x y z tx ty tz front segment slot`: the curve's track block, its other end, the side,
    /// the segment and the selected hotbar slot.
    pub spot: String,
}

static SELECT_CURVE: OnceLock<ToServer<CurveSelect>> = OnceLock::new();

/// Curve clicks waiting for the server's level tick: player and the packet's numbers.
static CURVE_CLICKS: Mutex<Vec<(u128, [i32; 9])>> = Mutex::new(Vec::new());

/// `CurvedTrackInteraction.onClickInput` for a target item: a use with a curve under the view
/// selects the curve point (`useOnCurve`) instead of the block behind it.
pub fn interaction_key(host: &mut dyn ClientHost, event: &mut mod_api::InteractionKeyMappingTriggeredEvent) -> Flow {
    if event.key != mod_api::InteractionKey::Use || event.hand != Hand::Main {
        return Flow::Continue;
    }
    let Some(sel) = crate::trains::track::outline::selection() else { return Flow::Continue };
    let Some(player) = host.local_player() else { return Flow::Continue };
    let Some(stack) = LivingRef::new(player.entity()).hand_item(&*host, Hand::Main) else { return Flow::Continue };
    if kind_of_item(&stack.item().id(&*host)).is_none() {
        return Flow::Continue;
    }
    let look = player.entity().view_vector(&*host).unwrap_or([0.0, 0.0, 1.0]);
    let front = mth::dot(look, sel.direction) < 0.0;
    let slot = player.selected_slot(&*host).unwrap_or(0);
    let n = [sel.pos[0], sel.pos[1], sel.pos[2], sel.target[0], sel.target[1], sel.target[2], i32::from(front), sel.segment, slot as i32];
    if let Some(token) = SELECT_CURVE.get() {
        let spot = n.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(" ");
        let _ = token.send(host, &CurveSelect { spot });
    }
    Flow::Cancel
}

/// `CurvedTrackSelectionPacket.applySettings`.
fn apply_curve_clicks(host: &mut dyn ServerHost, level: LevelRef) {
    let clicks = std::mem::take(&mut *CURVE_CLICKS.lock().unwrap());
    for (uuid, n) in clicks {
        let Some(player) = host.player(uuid) else { continue };
        if player.level(&*host).map(|l| l.dimension_id().to_owned()).as_deref() != Some(level.dimension_id()) {
            continue;
        }
        let pos = [n[0], n[1], n[2]];
        let target = [n[3], n[4], n[5]];
        let front = n[6] != 0;
        let bezier = BezierPoint { key: target, segment: n[7] };
        // `maxRange`: `maxTrackPlacementLength + 16`.
        let reach = MAX_TRACK_PLACEMENT_LENGTH + 16.0;
        if let Some(at) = player.entity().position(&*host)
            && mth::distance_sqr(at, mth::center(pos)) > reach * reach
        {
            continue;
        }
        if host.block_entity(level, pos).is_none() {
            continue;
        }
        if player.selected_slot(&*host).is_some_and(|s| s as i32 != n[8]) {
            continue;
        }
        let living = LivingRef::new(player.entity());
        let Some(stack) = living.hand_item(&*host, Hand::Main) else { continue };
        let item = stack.item().id(&*host);
        if kind_of_item(&item).is_none() {
            continue;
        }
        if sneaking(&*host, player) && selection(&*host, &stack).is_some() {
            status(host, player, "track_target.clear", None);
            set_selection(host, player, Hand::Main, None);
            fx::play_at_block(host, level, fx::sounds::CONTROLLER_CLICK, pos, 1.0, 0.5);
            continue;
        }
        // Create asks as a signal for signal items and as a station for the others.
        let kind = if item == "create:track_signal" { PointType::Signal } else { PointType::Station };
        let d = dim(level.dimension_id());
        let world = tracks::HostWorld::new(&*host);
        let (result, _) = super::with(&*host, |rw| overlap(rw, &world, &d, pos, front, Some(bezier), kind));
        if let Some(feedback) = result.feedback() {
            status(host, player, feedback, Some("red"));
            fx::play_at_block(host, level, fx::sounds::DENY, pos, 0.5, 1.0);
            continue;
        }
        set_selection_on_curve(host, player, Hand::Main, Some((pos, front, Some(bezier))));
        status(host, player, "track_target.set", None);
        fx::play_at_block(host, level, fx::sounds::CONTROLLER_CLICK, pos, 1.0, 1.0);
    }
}

/// The overlay models (`AllPartialModels.TRACK_*_OVERLAY`).
pub static PARTS: &[crate::features::Part] = &[
    ("track_overlay_station", "create:block/track_overlay/station", Dir::North),
    ("track_overlay_signal", "create:block/track_overlay/signal", Dir::North),
    ("track_overlay_signal_dual", "create:block/track_overlay/signal_dual", Dir::North),
    ("track_overlay_observer", "create:block/track_overlay/observer", Dir::North),
];

/// A 3×4 affine transform, row-major, as `PoseStack` builds it.
#[derive(Clone, Copy)]
pub struct Pose([[f64; 4]; 3]);

impl Pose {
    const IDENTITY: Pose = Pose([[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]]);

    fn then(self, m: [[f64; 4]; 3]) -> Pose {
        let a = self.0;
        let mut out = [[0.0; 4]; 3];
        for (r, row) in out.iter_mut().enumerate() {
            for (c, cell) in row.iter_mut().enumerate() {
                *cell = (0..3).map(|k| a[r][k] * m[k][c]).sum::<f64>() + if c == 3 { a[r][3] } else { 0.0 };
            }
        }
        Pose(out)
    }

    fn translate(self, t: V3) -> Pose {
        self.then([[1.0, 0.0, 0.0, t[0]], [0.0, 1.0, 0.0, t[1]], [0.0, 0.0, 1.0, t[2]]])
    }

    fn scale(self, s: f64) -> Pose {
        self.then([[s, 0.0, 0.0, 0.0], [0.0, s, 0.0, 0.0], [0.0, 0.0, s, 0.0]])
    }

    fn rotate_y(self, a: f64) -> Pose {
        let (s, c) = (a as f32 as f64).sin_cos();
        self.then([[c, 0.0, s, 0.0], [0.0, 1.0, 0.0, 0.0], [-s, 0.0, c, 0.0]])
    }

    fn rotate_x(self, a: f64) -> Pose {
        let (s, c) = (a as f32 as f64).sin_cos();
        self.then([[1.0, 0.0, 0.0, 0.0], [0.0, c, -s, 0.0], [0.0, s, c, 0.0]])
    }

    fn flat(self) -> [f32; 12] {
        let m = self.0;
        std::array::from_fn(|i| m[i / 4][i % 4] as f32)
    }
}

/// `TrackRenderer.getModelAngles`: pitch and yaw (the roll isn't used here).
fn model_angles(diff: V3) -> (f64, f64) {
    let len = f64::from(((diff[0] * diff[0] + diff[2] * diff[2]) as f32).sqrt());
    let yaw = diff[0].atan2(diff[2]);
    let pitch = len.atan2(diff[1]) - std::f64::consts::FRAC_PI_2;
    (pitch, yaw)
}

/// The steps of a `PoseStack`, so one overlay transform serves a [`Pose`] (the hover overlay) and
/// a block entity's draw context (placed signals and observers).
pub trait Affine {
    fn translate_by(&mut self, t: V3);
    fn rotate_y_rad(&mut self, a: f64);
    fn rotate_x_rad(&mut self, a: f64);
    fn scale_by(&mut self, s: f64);
}

impl Affine for Pose {
    fn translate_by(&mut self, t: V3) {
        *self = self.translate(t);
    }
    fn rotate_y_rad(&mut self, a: f64) {
        *self = self.rotate_y(a);
    }
    fn rotate_x_rad(&mut self, a: f64) {
        *self = self.rotate_x(a);
    }
    fn scale_by(&mut self, s: f64) {
        *self = self.scale(s);
    }
}

impl Affine for &mut dyn mod_api::BlockEntityDrawContext {
    fn translate_by(&mut self, t: V3) {
        self.translate(t.map(|v| v as f32));
    }
    fn rotate_y_rad(&mut self, a: f64) {
        self.rotate_about([0.0, 1.0, 0.0], a.to_degrees() as f32, [0.0; 3]);
    }
    fn rotate_x_rad(&mut self, a: f64) {
        self.rotate_about([1.0, 0.0, 0.0], a.to_degrees() as f32, [0.0; 3]);
    }
    fn scale_by(&mut self, s: f64) {
        self.scale([s as f32; 3]);
    }
}

/// `TrackBlock.prepareTrackOverlay`, then `TrackTargetingBehaviour.render`'s scale: the overlay's
/// transform in the track block's frame. `curve`: the curve held by the track block (to the
/// point's `curveTarget`) and the segment; None on a straight track (`axis`, the track's first).
pub fn prepare_overlay(a: &mut dyn Affine, track_pos: [i32; 3], axis: V3, front: bool, curve: Option<(&Bezier, i32)>, scale: f64) {
    let step = if front { 1.0 } else { -1.0 };
    let diff = match curve {
        Some((bc, segment)) => {
            let length = (bc.runtime().length * 2.0).floor();
            let seg = f64::from(segment + 1);
            let (t, tpre, tpost) = (seg / length, (seg - 1.0) / length, (seg + 1.0) / length);
            let offset = bc.position(t);
            a.translate_by(mth::sub(offset, mth::bottom_center(track_pos)));
            a.translate_by([0.0, -0.25, 0.0]);
            mth::normalize(mth::sub(bc.position(tpost), bc.position(tpre)))
        }
        None => mth::normalize(mth::scale(axis, step)),
    };
    let (pitch, yaw) = model_angles(diff);
    a.translate_by([0.5, 0.5, 0.5]);
    a.rotate_y_rad(yaw);
    a.rotate_x_rad(pitch);
    a.translate_by([-0.5, -0.5, -0.5]);
    if curve.is_none() {
        let slope = axis[1] != 0.0;
        a.translate_by([0.0, if slope { 0.4375 } else { 0.0 }, if slope { step * 2.5 / 16.0 } else { 0.0 }]);
    } else {
        a.translate_by([0.0, 0.25, 0.0]);
        if !front {
            a.translate_by([0.5, 0.5, 0.5]);
            a.rotate_y_rad(std::f64::consts::PI);
            a.translate_by([-0.5, -0.5, -0.5]);
        }
    }
    a.translate_by([0.5, 0.0, 0.5]);
    a.scale_by(scale);
    a.translate_by([-0.5, 0.0, -0.5]);
}

/// The curve a track block holds towards `key`, from its block entity's data.
pub fn curve_at(host: &dyn Host, level: LevelRef, pos: [i32; 3], key: [i32; 3]) -> Option<Bezier> {
    let nbt = host.block_entity(level, pos)?.data(host)?;
    crate::trains::track::shape::connections(&nbt, pos).into_iter().find(|c| c.key() == key)
}

/// `TrackTargetingBehaviour.render` from a target block entity at `pos`: the overlay model
/// `part` on its track (`track_pos`, side `front`, curve point `bezier`), at scale 1.
pub fn draw_overlay(
    host: &dyn ClientHost,
    draw: &mut dyn mod_api::BlockEntityDrawContext,
    pos: [i32; 3],
    track_pos: [i32; 3],
    front: bool,
    bezier: Option<BezierPoint>,
    part: &str,
) {
    let Some(level) = host.level(&host.dimension()) else { return };
    let Some(track) = tracks::read_track(host, level, track_pos) else { return };
    let curve = match bezier {
        Some(b) => match curve_at(host, level, track_pos, b.key) {
            Some(c) => Some((c, b.segment)),
            None => return,
        },
        None => None,
    };
    let Some(model) = crate::features::shared().models.get(part, Dir::North) else { return };
    draw.push();
    draw.translate([track_pos[0] - pos[0], track_pos[1] - pos[1], track_pos[2] - pos[2]].map(|v| v as f32));
    {
        let mut a: &mut dyn mod_api::BlockEntityDrawContext = &mut *draw;
        prepare_overlay(&mut a, track_pos, track.axes()[0], front, curve.as_ref().map(|(c, s)| (c, *s)), 1.0);
    }
    let _ = draw.terrain_model(model, mod_api::TerrainModelOptions::default());
    draw.pop();
}

/// The target a block entity's data names: track position (absolute), side and curve point.
pub fn target_of(nbt: &Compound, pos: [i32; 3]) -> Option<([i32; 3], bool, Option<BezierPoint>)> {
    let t = nbt.get(&"TargetTrack".into()).and_then(read_block_pos)?;
    let track_pos = [pos[0] + t[0], pos[1] + t[1], pos[2] + t[2]];
    let front = bool_of(nbt, "TargetDirection");
    let bezier = match nbt.get(&"Bezier".into()) {
        Some(Tag::Compound(b)) => {
            let key = b.get(&"Key".into()).and_then(read_block_pos).unwrap_or([0; 3]);
            Some(BezierPoint {
                key: [key[0] + pos[0], key[1] + pos[1], key[2] + pos[2]],
                segment: match b.get(&"Segment".into()) {
                    Some(Tag::Int(i)) => *i,
                    _ => 0,
                },
            })
        }
        _ => None,
    };
    Some((track_pos, front, bezier))
}

/// `TrackTargetingClient.render`.
pub fn world_draw(host: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
    let (h, valid) = CLIENT.lock().unwrap().clone();
    let (Some(h), Some(true)) = (h, valid) else { return };
    let Some(level) = host.level(&h.dim) else { return };
    let Some(track) = tracks::read_track(host, level, h.pos) else { return };
    let part = match h.kind {
        PointType::Signal => "track_overlay_signal",
        PointType::Observer => "track_overlay_observer",
        PointType::Station => "track_overlay_station",
    };
    let curve = match h.bezier {
        Some(b) => match curve_at(host, level, h.pos, b.key) {
            Some(c) => Some((c, b.segment)),
            None => return,
        },
        None => None,
    };
    let Some(model) = crate::features::shared().models.get(part, Dir::North) else { return };
    let light = |layer| level.brightness(host, layer, h.pos).unwrap_or(0).clamp(0, 15) as u8;
    let (Some(lights), Some(overlay)) = (
        LightCoords::new(light(mod_api::LightLayer::Block), light(mod_api::LightLayer::Sky)),
        Overlay::new(0, false),
    ) else {
        return;
    };
    let mut pose = Pose::IDENTITY;
    prepare_overlay(&mut pose, h.pos, track.axes()[0], h.front, curve.as_ref().map(|(c, s)| (c, *s)), f64::from(1.0625_f32));
    let instance = ModelInstance::new(h.pos.map(f64::from), pose.flat(), 0xFFFF_FFFF, lights, overlay);
    let _ = event.draw.draw_model_instances(model, &[instance]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trains::graph::location::OVERWORLD;
    use crate::trains::graph::propagate::on_rail_added;
    use crate::trains::graph::tracks::tests::MapWorld;

    #[test]
    fn a_free_spot_then_an_occupied_one() {
        let mut w = MapWorld::default();
        w.row_x([0, 64, 0], 10);
        let d = dim(OVERWORLD);
        let mut rw = Railways::default();
        on_rail_added(&mut rw, &w, &d, [0, 64, 0]);
        let (r, loc) = overlap(&rw, &w, &d, [3, 64, 0], true, None, PointType::Station);
        assert_eq!(r, Overlap::Valid);
        let loc = loc.unwrap();
        let mut p = EdgePoint::new(7, PointType::Station);
        p.edge = loc.edge.clone();
        p.position = loc.position;
        assert!(rw.add_point(loc.graph, p));
        // The same block, either way: a station is there.
        assert_eq!(overlap(&rw, &w, &d, [3, 64, 0], true, None, PointType::Station).0, Overlap::Occupied);
        assert_eq!(overlap(&rw, &w, &d, [3, 64, 0], false, None, PointType::Signal).0, Overlap::Occupied);
        // One block on (1 block > 0.75): free.
        assert_eq!(overlap(&rw, &w, &d, [4, 64, 0], true, None, PointType::Station).0, Overlap::Valid);
        // Off the track.
        assert_eq!(overlap(&rw, &w, &d, [3, 64, 5], true, None, PointType::Station).0, Overlap::NoTrack);
    }
}
