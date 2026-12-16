//! The mechanical roller (`RollerBlock`, `RollerBlockItem`, `RollerBlockEntity`,
//! `RollerMovementBehaviour`, `RollerRenderer`).
//!
//! In the world the block keeps a `Filter` (the paving block, its first value box) and a mode
//! (`ScrollValue`: tunnel pave, straight fill, wide fill, its second value box). Changing either
//! hands both to the rollers of the same state beside it (`shareValuesToAdjacent`); a new roller
//! takes them from a neighbour (`searchForSharedValues`). The block entity keeps the values it last
//! shared in `HorizonShared`, so its tick sees a change and the level tick hands it on.
//!
//! On a contraption the roller works two blocks below its front (`getActiveAreaOffset`), only
//! while it moves forwards and never on a pulley (`isActive`). Each new block: hurt what stands in
//! it, break what is in the way (in tunnel mode: the two blocks above, and the block itself when it
//! isn't the paving block and storage has some), then pave (`triggerPaver`): put the paving block,
//! taken from the contraption's storage, at the block, and in the fill modes below it as deep as
//! needed (`rollerFillDepth` 12; wide fill spreads as it goes down). Breaking and paving stall the
//! contraption as Create's `BlockBreakingMovementBehaviour` does. Track-following paving on trains
//! (`createHeightProfileForTracks`) is not ported: the port's trains don't carry actors.

use std::sync::Mutex;

use mod_api::{
    BlockEntityPart, BlockPart, ClientHost, Compound, Host, HostBlockStates, HostSide, InteractionResult, ItemResource,
    ItemStack, LevelRef, LivingRef, Registrar, RegistrationContext, ResourceHandler, ServerHost, Tag, UsePhase,
};

use crate::contraptions::storage::ContraptionItems;
use crate::features::{Actor, ActorDraw, ActorTick, ValueBoxes};
use crate::kinetics::geometry::{Axis, Dir};
use crate::kinetics::world::get_i32;
use crate::logistics::value_box;
use crate::redstone::link::slots;

pub const ID: &str = "create:mechanical_roller";
const SHARED: &str = "HorizonShared";

pub const ACTOR: Actor = Actor {
    block: ID,
    name: "mechanical_roller",
    reach: 0.45,
    tick: actor_tick,
    draw: Some(draw_carried),
};

static KINDS: [value_box::Kind; 2] = [value_box::Kind::Filter, value_box::Kind::Option(3)];

pub static VALUE_BOXES: &[ValueBoxes] = &[ValueBoxes { block: ID, kinds: &KINDS, slot, board }];

pub const PARTS: [crate::features::Part; 2] = [
    ("roller_wheel", "create:block/mechanical_roller/wheel", Dir::South),
    ("roller_frame", "create:block/mechanical_roller/frame", Dir::South),
];

const MODES: &[&str] = &[
    "create.contraptions.roller_mode.tunnel_pave",
    "create.contraptions.roller_mode.straight_fill",
    "create.contraptions.roller_mode.wide_fill",
];

/// `RollerValueBox.getLocalOffset`: on the top, the filter 3/16 to one side, the mode to the other.
fn slot(host: &dyn Host, level: LevelRef, pos: [i32; 3], which: u8, side: Dir) -> value_box::Offset {
    if side != Dir::Up {
        return None;
    }
    let facing = facing_at(host, level, pos);
    let h = if which == 0 { 3.0 } else { -3.0 };
    Some(slots::rotate(slots::voxel(8.0 + h, 15.5, 11.0), slots::horizontal_angle(facing) + 180.0, Axis::Y))
}

fn board(_host: &dyn Host, found: value_box::Found, _nbt: Option<&Compound>) -> value_box::Board {
    if found.index == 0 {
        return value_box::Board {
            title: "create.contraptions.mechanical_roller.pave_material",
            rows: Vec::new(),
            max: 0,
            milestone: 0,
            options: &[],
            icons: [0.0, 0.0],
        };
    }
    value_box::Board {
        title: "create.contraptions.roller_mode",
        rows: Vec::new(),
        max: 2,
        milestone: 0,
        options: MODES,
        icons: [144.0, 64.0],
    }
}

fn facing_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Dir {
    level
        .block_property(host, pos, "facing")
        .and_then(|f| Dir::parse(&f))
        .unwrap_or(Dir::South)
}

/// `Direction.getClockWise()` about the vertical.
fn clockwise(d: Dir) -> Dir {
    match d {
        Dir::North => Dir::East,
        Dir::East => Dir::South,
        Dir::South => Dir::West,
        Dir::West => Dir::North,
        other => other,
    }
}

fn add(a: [i32; 3], b: [i32; 3]) -> [i32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn scale(d: Dir, n: i32) -> [i32; 3] {
    d.normal().map(|v| v * n)
}

// --- The filter's rule. ---

/// `RollerBlockEntity.isValidMaterial`: a full, solid block without a block entity, not stairs.
pub fn valid_material(host: &dyn Host, stack: &ItemStack) -> bool {
    if stack.count() == 0 {
        return true;
    }
    let Some(state) = paving_state(host, stack) else {
        return false;
    };
    let states = host.block_states();
    if states.has_block_entity(state) == Some(true) {
        return false;
    }
    let name = host.block_state_string(state).unwrap_or_default();
    let id = name.split('[').next().unwrap_or("");
    if id.is_empty() || id == "minecraft:air" || in_tag(host, id, "minecraft:stairs") {
        return false;
    }
    let Some(level) = host.level(host.dimension()) else {
        return false;
    };
    let full = |kind| {
        level
            .block_shape(host, state, [0, 0, 0], kind)
            .is_some_and(|b| bounds(&b) == Some([0.0, 0.0, 0.0, 1.0, 1.0, 1.0]))
    };
    let collides = level
        .block_shape(host, state, [0, 0, 0], mod_api::BlockShapeKind::Collision)
        .is_some_and(|b| !b.is_empty());
    full(mod_api::BlockShapeKind::Outline) && collides
}

fn bounds(boxes: &[[f64; 6]]) -> Option<[f64; 6]> {
    let mut out: Option<[f64; 6]> = None;
    for b in boxes {
        out = Some(match out {
            None => *b,
            Some(o) => [o[0].min(b[0]), o[1].min(b[1]), o[2].min(b[2]), o[3].max(b[3]), o[4].max(b[4]), o[5].max(b[5])],
        });
    }
    out
}

fn in_tag(host: &dyn Host, id: &str, tag: &str) -> bool {
    let (Some(reg), Some(i)) = (
        crate::processing::items::ident("minecraft:block"),
        crate::processing::items::ident(id),
    ) else {
        return false;
    };
    host.registry_entry_in_tag(&mod_api::RegistryEntry::new(reg, i), tag)
        .unwrap_or(false)
}

/// `getStateToPaveWith(ItemStack)`: the item's block, a slab as a double slab; None for air.
fn paving_state(host: &dyn Host, stack: &ItemStack) -> Option<mod_api::BlockState> {
    let block = host.item_block(stack.item())?;
    let state = host.block_state_default(block)?;
    let name = host.block_state_string(state)?;
    if name.starts_with("minecraft:air") {
        return None;
    }
    if name.contains("type=bottom") {
        return host.block_state_id(&name.replace("type=bottom", "type=double")).or(Some(state));
    }
    Some(state)
}

// --- The block in the world. ---

struct RollerEntity;

/// Rollers whose values changed (true) or that are new (false), for the level tick.
static PENDING: Mutex<Vec<(String, [i32; 3], bool)>> = Mutex::new(Vec::new());

pub fn register(registrar: &mut dyn Registrar, _context: &RegistrationContext) {
    let ty = registrar
        .block_entity_type("mechanical_roller")
        .blocks(&["mechanical_roller"])
        .build();
    let attached = registrar.block_entity_part(&ty, RollerEntity);
    debug_assert!(attached.is_ok(), "mechanical_roller: {attached:?}");
}

/// What a roller shares: its mode and filter.
fn signature(nbt: &Compound) -> String {
    let filter = crate::logistics::filter::of_nbt(nbt).map(|f| format!("{f:?}")).unwrap_or_default();
    format!("{}|{filter}", get_i32(nbt, "ScrollValue"))
}

#[mod_api::horizon_part]
impl BlockPart for RollerEntity {}

#[mod_api::horizon_part]
impl BlockEntityPart for RollerEntity {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut mod_api::BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut mod_api::BlockEntityTickEvent<'_>) {
        *event.reply = mod_api::BlockEntityTickReply::Unchanged;
        let nbt = &event.entity.nbt;
        if crate::contraptions::carried_by(nbt).is_some() {
            return;
        }
        let shared = match nbt.get(&SHARED.into()) {
            Some(Tag::String(s)) => Some(s.to_string_lossy()),
            _ => None,
        };
        let changed = match shared {
            None => false,
            Some(s) if s == signature(nbt) => return,
            Some(_) => true,
        };
        let dim = host.dimension().to_owned();
        let mut p = PENDING.lock().unwrap();
        if !p.iter().any(|(d, at, _)| *d == dim && *at == event.pos) && p.len() < 256 {
            p.push((dim, event.pos, changed));
        }
    }

    fn block_entity_update_tag(&self, event: &mut mod_api::BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let mut tag = Compound::new();
        for k in ["Filter", "ScrollValue"] {
            if let Some(v) = event.entity.nbt.get(&k.into()) {
                tag.insert(k.into(), v.clone());
            }
        }
        Some(tag)
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut mod_api::BlockEntitySubmitEvent<'_>) {
        let facing = crate::redstone::state::prop(host, event.state, "facing")
            .and_then(|f| Dir::parse(&f))
            .unwrap_or(Dir::South);
        if let Some(sid) = crate::contraptions::carried_by(&event.entity.nbt) {
            crate::render::draw_carried_actor(
                host,
                &crate::features::shared().models,
                event.pos,
                sid,
                carried_kind(),
                facing,
                &mut *event.draw,
            );
            return;
        }
        draw_parts(&mut *event.draw, facing, 0.0);
        draw_filter(host, &mut *event.draw, facing, &event.entity.nbt);
    }
}

fn carried_kind() -> crate::contraptions::actors::Kind {
    crate::contraptions::actors::Kind::of(ID).unwrap_or(crate::contraptions::actors::Kind::Drill)
}

/// The level tick: hands changed values on (`shareValuesToAdjacent`) and lets new rollers take
/// theirs from a neighbour (`searchForSharedValues`).
pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef) {
    let dim = level.dimension_id().to_owned();
    let mine: Vec<([i32; 3], bool)> = {
        let mut all = PENDING.lock().unwrap();
        let (mine, rest): (Vec<_>, Vec<_>) = all.drain(..).partition(|(d, _, _)| *d == dim);
        *all = rest;
        mine.into_iter().map(|(_, p, c)| (p, c)).collect()
    };
    for (pos, changed) in mine {
        if crate::contraptions::id_at(&*host, level, pos) != ID {
            continue;
        }
        let Some(entity) = host.block_entity(level, pos) else {
            continue;
        };
        let mut nbt = entity.data(&*host).unwrap_or_default();
        let Some(state) = level.block_state(&*host, pos) else {
            continue;
        };
        let facing = facing_at(&*host, level, pos);
        let side = clockwise(facing);
        if !changed {
            // `searchForSharedValues`.
            for n in [1, -1] {
                let other = add(pos, scale(side, n));
                if level.block_state(&*host, other) != Some(state) {
                    continue;
                }
                let Some(e) = host.block_entity(level, other) else {
                    continue;
                };
                let theirs = e.data(&*host).unwrap_or_default();
                take_values(&mut nbt, &theirs);
                break;
            }
        }
        let sig = signature(&nbt);
        nbt.insert(SHARED.into(), Tag::String(sig.as_str().into()));
        let _ = entity.replace_data(host, nbt.clone());
        crate::features::shared().kinetics.sync(&dim, pos);
        // `shareValuesToAdjacent`.
        for n in [1, -1] {
            for i in 1..100 {
                let other = add(pos, scale(side, n * i));
                if level.block_state(&*host, other) != Some(state) {
                    break;
                }
                let Some(e) = host.block_entity(level, other) else {
                    break;
                };
                let mut theirs = e.data(&*host).unwrap_or_default();
                take_values(&mut theirs, &nbt);
                theirs.insert(SHARED.into(), Tag::String(sig.as_str().into()));
                let _ = e.replace_data(host, theirs);
                crate::features::shared().kinetics.sync(&dim, other);
            }
        }
    }
}

/// `acceptSharedValues`: `from`'s filter and mode.
fn take_values(to: &mut Compound, from: &Compound) {
    match from.get(&"Filter".into()) {
        Some(f) => {
            to.insert("Filter".into(), f.clone());
        }
        None => {
            to.remove(&"Filter".into());
        }
    }
    to.insert("ScrollValue".into(), Tag::Int(get_i32(from, "ScrollValue")));
}

/// `RollerBlockItem.place`: over a block with a full top the roller goes one higher, its wheel
/// resting on the ground; facing away from the player (`getStateForPlacement`).
pub fn use_item_on_block(host: HostSide, event: &mut mod_api::UseItemOnBlockEvent<'_>) -> mod_api::Flow {
    if event.phase != UsePhase::Block {
        return mod_api::Flow::Continue;
    }
    let h: &dyn Host = match &host {
        HostSide::Server(h) => &**h,
        HostSide::Client(h) => &**h,
    };
    let click = event.click;
    let Some(stack) = click.stack.filter(|s| s.count() > 0) else {
        return mod_api::Flow::Continue;
    };
    if stack.item().id(h) != ID {
        return mod_api::Flow::Continue;
    }
    let Some(level) = h.level(click.dimension.key().id()) else {
        return mod_api::Flow::Continue;
    };
    let Some(face) = Dir::from_offset(click.hit.face) else {
        return mod_api::Flow::Continue;
    };
    let replaceable = |p: [i32; 3]| {
        level
            .block_state(h, p)
            .is_some_and(|s| h.block_states().replaceable(s) == Some(true))
    };
    let place = if replaceable(click.pos) { click.pos } else { add(click.pos, face.normal()) };
    let below = add(place, [0, -1, 0]);
    if !top_full(h, level, below) {
        return mod_api::Flow::Continue;
    }
    let up = add(place, [0, 1, 0]);
    if !replaceable(place) || !replaceable(up) {
        return mod_api::Flow::Continue;
    }
    *event.cancellation_result = InteractionResult::Success;
    let HostSide::Server(server) = host else {
        return mod_api::Flow::Cancel;
    };
    let Some(player) = server.player(click.player) else {
        return mod_api::Flow::Cancel;
    };
    let yaw = player.entity().rotation(&*server).map_or(0.0, |r| r[0]);
    let facing = crate::placement::horizontal_looking(yaw).opposite();
    let water = level.fluid_state(&*server, up).is_some_and(|f| !f.is_empty())
        && crate::contraptions::id_at(&*server, level, up) == "minecraft:water";
    let Some(state) = server.block_state_id(&format!("{ID}[facing={},waterlogged={water}]", facing.name())) else {
        return mod_api::Flow::Cancel;
    };
    if level
        .set_block(server, up, state, mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS)
        .is_err()
    {
        return mod_api::Flow::Cancel;
    }
    let centre = up.map(|v| f64::from(v) + 0.5);
    if let Some(sound) = server.block_states().sound(state) {
        level.play_sound(server, &sound.place, centre, mod_api::SoundSource::Blocks, (sound.volume + 1.0) / 2.0, sound.pitch * 0.8);
    }
    if !player.is_creative(&*server).unwrap_or(false) {
        let living = LivingRef::new(player.entity());
        if let Some(s) = living.hand_item(&*server, click.hand) {
            let _ = living.set_hand_item(server, click.hand, s.shrink(1));
        }
    }
    mod_api::Flow::Cancel
}

/// `Block.isFaceFull(collision, UP)`: the collision covers the whole top.
fn top_full(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    let Some(state) = level.block_state(host, pos) else {
        return false;
    };
    level
        .block_shape(host, state, pos, mod_api::BlockShapeKind::Collision)
        .is_some_and(|b| {
            b.iter()
                .any(|c| c[4] >= 1.0 && c[0] <= 0.0 && c[2] <= 0.0 && c[3] >= 1.0 && c[5] >= 1.0)
        })
}

// --- On a contraption. ---

const TUNNEL_PAVE: i32 = 0;
const WIDE_FILL: i32 = 2;
/// `rollerFillDepth`.
const FILL_DEPTH: i32 = 12;

#[derive(PartialEq, Clone, Copy)]
enum Pave {
    Fail,
    Pass,
    Success,
}

/// What the roller works with this tick.
struct Ctx<'a> {
    level: LevelRef,
    info: &'a mod_api::MovingStructureInfo,
    sid: mod_api::MovingStructureId,
    local: [i32; 3],
    motion: [f64; 3],
    relative: [f64; 3],
    filter: Option<Compound>,
    mode: i32,
    /// The paving block's state and id (None: air), and its slab's id.
    pave: Option<(mod_api::BlockState, String)>,
    slab: Option<String>,
    /// The roller's working point and motion this tick.
    at: [f64; 3],
}

fn pos_tag(p: [i32; 3]) -> Tag {
    Tag::IntArray(p.to_vec().into())
}

fn pos_of(c: &Compound, key: &str) -> Option<[i32; 3]> {
    match c.get(&key.into()) {
        Some(Tag::IntArray(v)) if v.len() == 3 => Some([v[0], v[1], v[2]]),
        _ => None,
    }
}

fn length(v: [f64; 3]) -> f64 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

/// `VecHelper.isVecPointingTowards`.
fn pointing_towards(v: [f64; 3], d: Dir) -> bool {
    let l = length(v);
    if l == 0.0 {
        return false;
    }
    let n = d.normal();
    (n[0] as f64 * v[0] + n[1] as f64 * v[1] + n[2] as f64 * v[2]) / l > 0.125
}

/// `MovementContext.getAnimationSpeed` on the server.
fn animation_speed(motion: [f64; 3]) -> f32 {
    let length = -length(motion);
    if length.abs() < 1.0 / 512.0 {
        return 0.0;
    }
    ((length * 1000.0 + 100.0 * length.signum()) as i32 / 100 * 100) as f32
}

fn breaker_id(ctx: &Ctx<'_>) -> i32 {
    breaker_id_at(ctx.sid, ctx.local)
}

/// The crack overlay's breaker id of the roller at `local` on structure `sid` (`actors::stop`
/// clears it when the contraption is taken apart mid-break).
pub fn breaker_id_at(sid: mod_api::MovingStructureId, l: [i32; 3]) -> i32 {
    let h = (l[0] * 31 + l[1] * 17 + l[2]) & 0xfff;
    -(0x3000_0000 + (((sid.raw() as i32) & 0x3fff) << 12) + h)
}

/// Loads the carried block entity's filter and mode once (`blockEntityData`).
fn load(host: &dyn ServerHost, t: &mut ActorTick<'_>) {
    if t.data.contains_key(&"Loaded".into()) {
        return;
    }
    let nbt = host
        .structure_blocks(t.structure)
        .and_then(|bs| bs.into_iter().find(|b| b.pos == t.local))
        .and_then(|b| b.nbt)
        .unwrap_or_default();
    if let Some(f) = crate::logistics::filter::of_nbt(&nbt) {
        t.data.insert("Filter".into(), Tag::Compound(f));
    }
    t.data.insert("Mode".into(), Tag::Int(get_i32(&nbt, "ScrollValue").clamp(0, 2)));
    t.data.insert("Loaded".into(), Tag::Byte(1));
}

fn actor_tick(host: &mut dyn ServerHost, t: &mut ActorTick<'_>) {
    load(&*host, t);
    // `getActiveAreaOffset`: the front, two blocks down.
    let n = t.facing.normal();
    let local = [0, 1, 2].map(|i| t.local[i] as f64 + 0.5 + n[i] as f64 * 0.45 - if i == 1 { 2.0 } else { 0.0 });
    let at = t.info.to_world(local);
    let grid = at.map(|v| v.floor() as i32);
    // `isActive`.
    if t.info.kind == "create:pulley" || !pointing_towards(t.relative, t.facing) {
        return;
    }
    let filter = match t.data.get(&"Filter".into()) {
        Some(Tag::Compound(c)) => Some(c.clone()),
        _ => None,
    };
    let mode = get_i32(t.data, "Mode");
    let pave = filter.as_ref().and_then(|f| {
        let stack = ItemStack::from_nbt(&*host, f)?;
        let state = paving_state(&*host, &stack)?;
        let id = host.block_state_string(state)?.split('[').next()?.to_owned();
        Some((state, id))
    });
    let slab = pave.as_ref().and_then(|(state, id)| slab_of(&*host, *state, id));
    let ctx = Ctx {
        level: t.level,
        info: t.info,
        sid: t.structure,
        local: t.local,
        motion: t.motion,
        relative: t.relative,
        filter,
        mode,
        pave,
        slab,
        at,
    };
    let mut stall = t.stall;
    if t.visit && !stall {
        visit(host, &ctx, t.data, &mut stall, grid);
        t.first = false;
    }
    tick(host, &ctx, t.data, &mut stall);
    t.stall = stall;
}

/// `getStateToPaveWithAsSlab`'s block: the slab itself, or `<name>_slab`, `<nam>_slab` (a plural
/// name), `<wood>_slab` (planks).
fn slab_of(host: &dyn Host, state: mod_api::BlockState, id: &str) -> Option<String> {
    if host.block_state_string(state).is_some_and(|s| s.contains("type=")) {
        return Some(id.to_owned());
    }
    let (ns, name) = id.split_once(':')?;
    let mut tries = vec![format!("{name}_slab")];
    if name.len() > 1 && let Some(s) = name.strip_suffix('s') {
        tries.push(format!("{s}_slab"));
    }
    if name.len() > 7 && let Some(s) = name.strip_suffix("planks") {
        tries.push(format!("{}_slab", &s[..s.len().saturating_sub(1)]));
    }
    tries
        .into_iter()
        .map(|t| format!("{ns}:{t}"))
        .find(|t| host.block_key(t).is_some())
}

/// `visitNewPosition`.
fn visit(host: &mut dyn ServerHost, ctx: &Ctx<'_>, data: &mut Compound, stall: &mut bool, pos: [i32; 3]) {
    if !full_block(&*host, ctx.level, pos) {
        damage_entities(host, ctx, pos);
    }
    let breaking = positions_to_break(host, ctx, pos);
    if breaking.is_empty() {
        trigger_paver(host, ctx, data, stall, pos);
        return;
    }
    let mut best = None;
    let mut max = -1.0f32;
    for p in breaking {
        let hardness = hardness(&*host, ctx.level, p);
        if hardness >= max {
            max = hardness;
            best = Some(p);
        }
    }
    match best {
        None => trigger_paver(host, ctx, data, stall, pos),
        Some(p) => {
            data.insert("ReferencePos".into(), pos_tag(pos));
            data.insert("BreakingPos".into(), pos_tag(p));
            *stall = true;
        }
    }
}

fn hardness(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> f32 {
    level
        .block_state(host, pos)
        .and_then(|s| host.block_states().destroy_speed(s))
        .unwrap_or(-1.0)
}

/// `isRedstoneConductor`, near enough: a full collision cube.
fn full_block(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    level
        .block_state(host, pos)
        .and_then(|s| level.block_shape(host, s, pos, mod_api::BlockShapeKind::Collision))
        .is_some_and(|b| b.len() == 1 && b[0] == [0.0, 0.0, 0.0, 1.0, 1.0, 1.0])
}

fn no_collision(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    level
        .block_state(host, pos)
        .and_then(|s| level.block_shape(host, s, pos, mod_api::BlockShapeKind::Collision))
        .is_none_or(|b| b.is_empty())
}

fn portal(id: &str) -> bool {
    matches!(id, "minecraft:nether_portal" | "minecraft:end_portal" | "minecraft:end_gateway")
}

/// `RollerMovementBehaviour.canBreak`.
fn can_break(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    for d in Dir::ALL {
        if portal(&crate::contraptions::id_at(host, level, add(pos, d.normal()))) {
            return false;
        }
    }
    crate::processing::drill::breakable(host, level, pos).is_some()
        && !no_collision(host, level, pos)
        && !crate::contraptions::id_at(host, level, pos).starts_with("create:track")
}

/// `damageEntities` with the roller's damage, throwing what it hits (`throwEntity`).
fn damage_entities(host: &mut dyn ServerHost, ctx: &Ctx<'_>, pos: [i32; 3]) {
    let lo = pos.map(|v| v as f64);
    let hi = lo.map(|v| v + 1.0);
    let Some(entities) = ctx.level.entities_in(&*host, lo, hi) else {
        return;
    };
    let cart = crate::contraptions::storage::cart_of(&*host, ctx.info);
    let damage = (6.0 * length(ctx.relative).powf(0.4) + 1.0).clamp(2.0, 10.0) as f32;
    let m = ctx.motion;
    let mut boost = [m[0], m[1] + length(m) / 4.0, m[2]];
    let l = length(boost);
    if l > 4.0 {
        boost = boost.map(|v| v * 4.0 / l);
    }
    for e in entities {
        if Some(e) == cart || host.living(e).is_none() {
            continue;
        }
        if e.hurt(host, "create:roller", damage, None, None) == Some(false) {
            let _ = e.hurt(host, "minecraft:generic", damage, None, None);
        }
        let player = e.kind(&*host).map(|k| k.id(&*host)).as_deref() == Some("minecraft:player");
        if !player
            && let Some(v) = e.velocity(&*host)
        {
            let _ = e.set_velocity(host, [v[0] + boost[0], v[1] + boost[1], v[2] + boost[2]]);
        }
    }
}

/// `getPositionsToBreak`: in tunnel mode the blocks above (and the block itself when there is
/// paving to put there).
fn positions_to_break(host: &mut dyn ServerHost, ctx: &Ctx<'_>, visited: [i32; 3]) -> Vec<[i32; 3]> {
    let mut out = Vec::new();
    if ctx.mode != TUNNEL_PAVE {
        return out;
    }
    let mut start = 1;
    if ctx.pave.is_some() && find_filtered(host, ctx, false) {
        start = 0;
    }
    for i in start..=2 {
        let p = [visited[0], visited[1] + i, visited[2]];
        if test_breaker_target(&*host, ctx, p, i) {
            out.push(p);
        }
    }
    out
}

/// `testBreakerTarget`.
fn test_breaker_target(host: &dyn Host, ctx: &Ctx<'_>, target: [i32; 3], column: i32) -> bool {
    let id = crate::contraptions::id_at(host, ctx.level, target);
    if column == 0 && ctx.pave.as_ref().is_some_and(|(_, p)| *p == id) {
        return false;
    }
    if column == 1 && ctx.slab.as_ref().is_some_and(|s| *s == id) {
        return false;
    }
    can_break(host, ctx.level, target)
}

/// Whether storage has an item the filter takes (`ItemHelper.extract(..., 1, simulate)`), and
/// takes it when `take`.
fn find_filtered(host: &mut dyn ServerHost, ctx: &Ctx<'_>, take: bool) -> bool {
    let items = ContraptionItems::of(&*host, ctx.info);
    let size = items.size(host);
    for i in 0..size {
        let Some(resource) = items.resource(host, i) else {
            continue;
        };
        if items.amount(host, i) == 0 {
            continue;
        }
        if let Some(f) = &ctx.filter {
            let Some(stack) = resource.to_stack(1) else {
                continue;
            };
            if !crate::logistics::filter::test(&*host, f, &stack) {
                continue;
            }
        }
        if !take {
            return true;
        }
        let took = mod_api::HostTransaction::transaction(host, |host, tx| {
            Ok::<u32, ()>(items.extract(host, tx, i, &resource, 1))
        })
        .unwrap_or(0);
        if took > 0 {
            return true;
        }
    }
    false
}

/// `triggerPaver`.
fn trigger_paver(host: &mut dyn ServerHost, ctx: &Ctx<'_>, data: &mut Compound, stall: &mut bool, pos: [i32; 3]) {
    if ctx.mode != TUNNEL_PAVE && ctx.pave.is_none() {
        return;
    }
    let mut result = Pave::Pass;
    let mut y = 0;
    while result == Pave::Pass {
        if y > FILL_DEPTH {
            result = Pave::Fail;
            break;
        }
        let mut layer: Vec<[i32; 3]> = Vec::new();
        if ctx.mode == WIDE_FILL {
            let r = (y + 1) / 2;
            for i in -r..=r {
                for j in -r..=r {
                    if i.abs() + j.abs() <= r {
                        layer.push([pos[0] + i, pos[1] - y, pos[2] + j]);
                    }
                }
            }
        } else {
            layer.push([pos[0], pos[1] - y, pos[2]]);
        }
        let mut blocked = true;
        let mut placed = false;
        for p in layer {
            result = try_fill(host, ctx, p);
            if result != Pave::Fail {
                blocked = false;
            }
            if result == Pave::Success {
                placed = true;
            }
        }
        if placed {
            result = Pave::Success;
        } else if !blocked || y == 0 {
            result = Pave::Pass;
        }
        if result == Pave::Success
            && ctx.pave.as_ref().is_some_and(|(_, id)| crate::contraptions::actors::falling(id))
        {
            result = Pave::Pass;
        }
        if result != Pave::Pass || ctx.mode == TUNNEL_PAVE {
            break;
        }
        y += 1;
    }
    if result == Pave::Success {
        data.insert("WaitingTicks".into(), Tag::Int(2));
        data.insert("LastPos".into(), pos_tag(pos));
        *stall = true;
    }
}

/// `tryFill`.
fn try_fill(host: &mut dyn ServerHost, ctx: &Ctx<'_>, target: [i32; 3]) -> Pave {
    let level = ctx.level;
    if !level.is_loaded(&*host, target) {
        return Pave::Fail;
    }
    let existing = crate::contraptions::id_at(&*host, level, target);
    let pave_id = ctx.pave.as_ref().map_or("minecraft:air", |(_, id)| id.as_str());
    if existing == pave_id {
        return Pave::Pass;
    }
    let replaceable = level
        .block_state(&*host, target)
        .is_some_and(|s| host.block_states().replaceable(s) == Some(true));
    let fits = in_tag(&*host, &existing, "minecraft:leaves")
        || replaceable
        || no_collision(&*host, level, target) && !portal(&existing);
    if !fits {
        return Pave::Fail;
    }
    if !find_filtered(host, ctx, true) {
        return Pave::Fail;
    }
    let state = match &ctx.pave {
        Some((s, _)) => Some(*s),
        None => host.block_state_id("minecraft:air"),
    };
    if let Some(state) = state {
        let _ = level.set_block(host, target, state, mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS);
    }
    Pave::Success
}

/// `tick`: `tickBreaker` and the wait after paving or a falling block.
fn tick(host: &mut dyn ServerHost, ctx: &Ctx<'_>, data: &mut Compound, stall: &mut bool) {
    tick_breaker(host, ctx, data, stall);
    if let Some(Tag::Int(waiting)) = data.get(&"WaitingTicks".into()).cloned() {
        if waiting > 0 {
            data.insert("WaitingTicks".into(), Tag::Int(waiting - 1));
            *stall = true;
        } else {
            let last = pos_of(data, "LastPos");
            data.remove(&"WaitingTicks".into());
            data.remove(&"LastPos".into());
            *stall = false;
            if let Some(last) = last {
                visit(host, ctx, data, stall, last);
            }
        }
    }
}

const BREAK_KEYS: [&str; 3] = ["Progress", "TicksUntilNextProgress", "BreakingPos"];

fn tick_breaker(host: &mut dyn ServerHost, ctx: &Ctx<'_>, data: &mut Compound, stall: &mut bool) {
    let level = ctx.level;
    let id = breaker_id(ctx);
    let Some(breaking) = pos_of(data, "BreakingPos") else {
        *stall = false;
        return;
    };
    if length(ctx.relative) == 0.0 {
        *stall = false;
        return;
    }
    let next = get_i32(data, "TicksUntilNextProgress");
    if next > 0 {
        data.insert("TicksUntilNextProgress".into(), Tag::Int(next - 1));
        return;
    }
    let progress = get_i32(data, "Progress");
    let hardness = crate::processing::drill::breakable(&*host, level, breaking);
    if !can_break(&*host, level, breaking) || hardness.is_none() {
        if progress != 0 {
            for k in BREAK_KEYS {
                data.remove(&k.into());
            }
            let _ = level.set_break_progress(host, id, breaking, -1);
        }
        *stall = false;
        return;
    }
    let hardness = hardness.unwrap_or(0.0);
    // `getBlockBreakingSpeed`: a cart contraption's never below 1; the roller's 1.5 times that.
    let min = if ctx.info.kind == crate::contraptions::cart::KIND { 1.0 } else { 1.0 / 128.0 };
    let speed = ((animation_speed(ctx.motion).abs() / 500.0).clamp(min, 16.0) * 1.5).clamp(1.0 / 128.0, 16.0);
    let step = if hardness == 0.0 { 10 - progress } else { ((speed / hardness) as i32).clamp(1, 10 - progress) };
    let progress = progress + step;
    if progress < 10 {
        data.insert("TicksUntilNextProgress".into(), Tag::Int((hardness / speed) as i32));
        data.insert("Progress".into(), Tag::Int(progress));
        let _ = level.set_break_progress(host, id, breaking, progress);
        return;
    }
    let _ = level.set_break_progress(host, id, breaking, -1);
    let mut top = breaking;
    while crate::contraptions::actors::falling(&crate::contraptions::id_at(&*host, level, [top[0], top[1] + 1, top[2]])) {
        top[1] += 1;
    }
    let broken = crate::contraptions::id_at(&*host, level, top);
    *stall = false;
    destroy_block(host, ctx, top);
    on_block_broken(host, ctx, data, stall, breaking, &broken);
    for k in BREAK_KEYS {
        data.remove(&k.into());
    }
}

/// `onBlockBroken`: a falling block waits; the rest of the column goes too, then the paver runs.
fn on_block_broken(
    host: &mut dyn ServerHost,
    ctx: &Ctx<'_>,
    data: &mut Compound,
    stall: &mut bool,
    pos: [i32; 3],
    broken: &str,
) {
    if crate::contraptions::actors::falling(broken) {
        data.insert("WaitingTicks".into(), Tag::Int(10));
        data.insert("LastPos".into(), pos_tag(pos));
        *stall = true;
    }
    let Some(reference) = pos_of(data, "ReferencePos") else {
        return;
    };
    for other in positions_to_break(host, ctx, reference) {
        if other != pos {
            destroy_block(host, ctx, other);
        }
    }
    trigger_paver(host, ctx, data, stall, reference);
    data.remove(&"ReferencePos".into());
}

/// `destroyBlock`: half the drops are kept (none from a block that needs a better tool).
fn destroy_block(host: &mut dyn ServerHost, ctx: &Ctx<'_>, pos: [i32; 3]) {
    let id = crate::contraptions::id_at(&*host, ctx.level, pos);
    let no_harvest = ["minecraft:needs_iron_tool", "minecraft:needs_stone_tool", "minecraft:needs_diamond_tool"]
        .iter()
        .any(|t| in_tag(&*host, &id, t));
    let Ok(Some(drops)) = ctx.level.destroy_block(host, pos, true, None, true) else {
        return;
    };
    let seed = ctx.level.game_time(&*host).unwrap_or(0) as u64 ^ ((pos[0] as u64) << 20) ^ ((pos[2] as u64) << 40) ^ pos[1] as u64;
    let mut rng = crate::processing::items::Rng::new(seed);
    for stack in drops {
        if no_harvest || rng.next_f32() < 0.5 {
            continue;
        }
        collect_or_drop(host, ctx, stack, &mut rng);
    }
}

/// `collectOrDropItem`: into the contraption's storage, the rest dropped where the roller is.
fn collect_or_drop(host: &mut dyn ServerHost, ctx: &Ctx<'_>, stack: ItemStack, rng: &mut crate::processing::items::Rng) {
    let items = ContraptionItems::of(&*host, ctx.info);
    let resource = ItemResource::of(&stack);
    let mut left = stack.count();
    let size = items.size(host);
    for i in 0..size {
        if left == 0 {
            return;
        }
        let went = mod_api::HostTransaction::transaction(host, |host, tx| {
            Ok::<u32, ()>(items.insert(host, tx, i, &resource, left))
        })
        .unwrap_or(0);
        left -= went.min(left);
    }
    if left == 0 {
        return;
    }
    let mut rest = stack;
    let _ = rest.set_count(left);
    let p = ctx.at;
    let f = rng.next_f32() as f64 * 0.3;
    let m = ctx.motion;
    let motion = [m[0] * f, (m[1] + 0.5) * f, m[2] * f];
    let _ = ctx.level.spawn_item_with_motion(host, p[0], p[1], p[2], rest, motion, 10);
}

// --- Drawing. ---

/// `RollerRenderer`: the wheel (spun by `speed`, degrees a second / 20) hanging below the front,
/// and the frame turned to the facing.
fn draw_parts(draw: &mut dyn mod_api::BlockEntityDrawContext, facing: Dir, speed: f32) {
    let models = &crate::features::shared().models;
    let angle = slots::horizontal_angle(facing);
    let centre = [0.5, 0.5, 0.5];
    if let Some(m) = models.get("roller_wheel", Dir::South) {
        let f = facing.normal().map(|v| v as f32 * 1.0625);
        let spin = (draw.animation_time() as f32 / 20.0 * speed) % 360.0;
        draw.push();
        draw.translate([f[0], f[1] - 0.25, f[2]]);
        draw.rotate_about([0.0, 1.0, 0.0], angle, centre);
        draw.rotate_about([-1.0, 0.0, 0.0], spin, [0.0; 3]);
        draw.translate([0.0, -0.5, 0.5]);
        draw.rotate_about([0.0, 1.0, 0.0], 90.0, [0.0; 3]);
        let _ = draw.terrain_model(m, mod_api::TerrainModelOptions::default());
        draw.pop();
    }
    if let Some(m) = models.get("roller_frame", Dir::South) {
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], angle + 180.0, centre);
        let _ = draw.terrain_model(m, mod_api::TerrainModelOptions::default());
        draw.pop();
    }
}

/// `renderInContraption`: the wheel turns with the contraption, still while it stalls.
fn draw_carried(host: &dyn ClientHost, d: &mut ActorDraw<'_>) {
    let shown = host
        .client_structures()
        .into_iter()
        .find(|s| s.id.raw() == d.structure)
        .map(|info| crate::contraptions::actors::shown(&info.data));
    let speed = match shown {
        Some(s) if !s.stalled => s.anim,
        _ => 0.0,
    };
    draw_parts(&mut *d.draw, d.facing, speed);
}

/// The paving block in its slot, lying on the top (`RollerValueBox.rotate`).
fn draw_filter(host: &dyn ClientHost, draw: &mut dyn mod_api::BlockEntityDrawContext, facing: Dir, nbt: &Compound) {
    let Some(f) = crate::logistics::filter::of_nbt(nbt) else {
        return;
    };
    let Some(stack) = ItemStack::from_nbt(host, &f) else {
        return;
    };
    let r = slots::rotate(slots::voxel(11.0, 15.5, 11.0), slots::horizontal_angle(facing) + 180.0, Axis::Y);
    draw.push();
    draw.translate([r[0] as f32, r[1] as f32 + 0.001, r[2] as f32]);
    draw.rotate_about([0.0, 1.0, 0.0], slots::horizontal_angle(facing) + 180.0, [0.0; 3]);
    draw.rotate_about([1.0, 0.0, 0.0], 90.0, [0.0; 3]);
    let s = 0.5 * 0.5 * (1.0 + 1.0 / 64.0);
    draw.scale([s, s, s]);
    draw.item(&stack, mod_api::ItemDisplayContext::Fixed, None, 0);
    draw.pop();
}
