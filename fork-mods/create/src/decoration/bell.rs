//! The peculiar and haunted bells (`equipment/bell`: `AbstractBellBlock`, `PeculiarBellBlock`,
//! `HauntedBellBlock`, their block entities, `BellRenderer`, `HauntedBellPulser`,
//! `SoulPulseEffect`, `SoulParticle`, `SoulBaseParticle`).
//!
//! Both hang like a vanilla bell and ring when clicked from the side (or powered), the bell
//! swinging for 74 ticks. A peculiar bell above soul fire turns haunted. A haunted bell's ring (and
//! one held in a hand, every tick after a short warm-up) sends a soul pulse: layer by layer, every
//! spot around where a mob could spawn in the dark shows a soul.
//!
//! State: `RingTime` (game time of the last ring) and `RingDirection` in the block entity data
//! (clients swing the bell from them), Create's `EffectTicks` on the haunted bell. Pulses are
//! client effects in Create; here the server walks them and sends the particles.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use mod_api::{
    BlockEntityPart, BlockEntitySubmitEvent, BlockEntityTickEvent, BlockEntityTicksEvent, BlockPart, BlockState,
    BlockUpdateFlags, ClientHost, Compound, Hand, Host, InteractionResult, LevelHost, LevelRef, LightLayer,
    ParticleKey, ParticleOptions, ServerHost, SoundSource, Tag, TerrainModelOptions,
};

use crate::features::Part;
use crate::kinetics::geometry::{Axis, Dir};
use crate::kinetics::world as kw;
use crate::redstone::state::prop;

pub const RING_TIME: &str = "RingTime";
pub const RING_DIRECTION: &str = "RingDirection";
pub const EFFECT_TICKS: &str = "EffectTicks";

/// `AbstractBellBlockEntity.RING_DURATION`.
const RING_DURATION: i64 = 74;
/// `HauntedBellBlockEntity.RECHARGE_TICKS`, `EFFECT_TICKS`, `DISTANCE`.
const RECHARGE_TICKS: i64 = 65;
const HAUNTED_EFFECT_TICKS: i32 = 20;
const HAUNTED_DISTANCE: i32 = 10;
/// `HauntedBellPulser.DISTANCE`, `WARMUP_TICKS`.
const HELD_DISTANCE: i32 = 3;
const WARMUP_TICKS: i32 = 10;

const PECULIAR: &str = "create:peculiar_bell";
const HAUNTED: &str = "create:haunted_bell";

/// `AllPartialModels.PECULIAR_BELL`, `HAUNTED_BELL` (the swinging bell, as in the file).
pub const PARTS: [Part; 2] = [
    ("peculiar_bell", "create:block/peculiar_bell", Dir::North),
    ("haunted_bell", "create:block/haunted_bell", Dir::North),
];

fn block_name(host: &dyn Host, state: BlockState) -> String {
    host.block_state_string(state).unwrap_or_default().split('[').next().unwrap_or("").to_owned()
}

fn facing(host: &dyn Host, state: BlockState) -> Dir {
    prop(host, state, "facing").and_then(|f| Dir::parse(&f)).unwrap_or(Dir::North)
}

fn attachment(host: &dyn Host, state: BlockState) -> String {
    prop(host, state, "attachment").unwrap_or_else(|| "floor".into())
}

fn offset(p: [i32; 3], d: Dir) -> [i32; 3] {
    let n = d.normal();
    [p[0] + n[0], p[1] + n[1], p[2] + n[2]]
}

fn clockwise(d: Dir) -> Dir {
    match d {
        Dir::North => Dir::East,
        Dir::East => Dir::South,
        Dir::South => Dir::West,
        Dir::West => Dir::North,
        d => d,
    }
}

fn counter_clockwise(d: Dir) -> Dir {
    clockwise(clockwise(clockwise(d)))
}

// --- Placement and survival (`BellBlock`). ---

/// A face the bell can hang on, as far as a placement's level view tells: something there that
/// isn't air or a fluid. The block entity checks the real sturdiness on its first tick.
fn looks_sturdy(level: &dyn LevelHost, pos: [i32; 3]) -> bool {
    level
        .block_state(pos)
        .and_then(|s| level.state_block(s))
        .is_some_and(|b| !matches!(b, "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air" | "minecraft:water" | "minecraft:lava"))
}

/// `BellBlock.getConnectedDirection(state).getOpposite()`: where the support is.
fn support_dir(attachment: &str, facing: Dir) -> Dir {
    match attachment {
        "floor" => Dir::Down,
        "ceiling" => Dir::Up,
        _ => facing,
    }
}

/// `BellBlock.getStateForPlacement`.
fn placement(level: &dyn LevelHost, state: BlockState, pos: [i32; 3], face: Dir, horizontal: Dir) -> Option<BlockState> {
    let set = |s: BlockState, k: &str, v: &str| level.state_with_property(s, k, v);
    let survives = |attachment: &str, facing: Dir| looks_sturdy(level, offset(pos, support_dir(attachment, facing)));
    if face.axis() == Axis::Y {
        let attachment = if face == Dir::Down { "ceiling" } else { "floor" };
        let s = set(set(state, "attachment", attachment)?, "facing", horizontal.name())?;
        return survives(attachment, horizontal).then_some(s);
    }
    let facing = face.opposite();
    let double = looks_sturdy(level, offset(pos, facing)) && looks_sturdy(level, offset(pos, face));
    let wall = if double { "double_wall" } else { "single_wall" };
    let s = set(state, "facing", facing.name())?;
    if survives(wall, facing) {
        return set(s, "attachment", wall);
    }
    let below = looks_sturdy(level, offset(pos, Dir::Down));
    let other = if below { "floor" } else { "ceiling" };
    if survives(other, facing) {
        return set(s, "attachment", other);
    }
    None
}

/// `BellBlock.canSurvive` / `updateShape` with the real faces: the attachment that holds now
/// (`None`: the bell drops).
fn settle(host: &dyn Host, level: LevelRef, pos: [i32; 3], state: BlockState) -> Option<String> {
    let facing = facing(host, state);
    let attachment = attachment(host, state);
    let sturdy = |d: Dir| {
        let face = match d.opposite() {
            Dir::Up => mod_api::BlockFace::Up,
            Dir::Down => mod_api::BlockFace::Down,
            Dir::North => mod_api::BlockFace::North,
            Dir::South => mod_api::BlockFace::South,
            Dir::West => mod_api::BlockFace::West,
            Dir::East => mod_api::BlockFace::East,
        };
        let support = if d == Dir::Up { mod_api::SupportType::Center } else { mod_api::SupportType::Full };
        level.block_face_sturdy(host, offset(pos, d), face, support) == Some(true)
    };
    match attachment.as_str() {
        "double_wall" => match (sturdy(facing), sturdy(facing.opposite())) {
            (true, true) => Some(attachment),
            (true, false) | (false, true) => Some("single_wall".into()),
            (false, false) => None,
        },
        "single_wall" if sturdy(facing) && sturdy(facing.opposite()) => Some("double_wall".into()),
        a => sturdy(support_dir(a, facing)).then_some(attachment),
    }
}

// --- Ringing. ---

/// `AbstractBellBlock.canRingFrom`.
fn can_ring_from(attachment: &str, facing: Dir, hit: Dir, height: f64) -> bool {
    if hit.axis() == Axis::Y || height > 0.8124 {
        return false;
    }
    match attachment {
        "ceiling" | "floor" => facing.axis() == hit.axis(),
        _ => facing.axis() != hit.axis(),
    }
}

/// `AbstractBellBlock.ring`: the block entity's `ring` (a haunted bell refuses while recharging,
/// else pulses), then the bell's sound.
/// `own`: the block entity's own data when called from its tick (its data is checked out then).
fn ring(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], direction: Dir, own: Option<&mut Compound>) -> bool {
    let Some(state) = level.block_state(&*host, pos) else { return false };
    let name = block_name(&*host, state);
    let entity = host.block_entity(level, pos);
    let nbt = match &own {
        Some(n) => (**n).clone(),
        None => match entity.and_then(|e| e.data(&*host)) {
            Some(n) => n,
            None => return false,
        },
    };
    let now = level.game_time(&*host).unwrap_or(0);
    let haunted = name == HAUNTED;
    if haunted {
        let rang = rang_at(&nbt);
        if rang.is_some_and(|t| now - t < RECHARGE_TICKS) {
            return false;
        }
        send_pulse(level, pos, HAUNTED_DISTANCE);
    }
    let mut write = Compound::new();
    write.insert(RING_TIME.into(), Tag::Long(now));
    write.insert(RING_DIRECTION.into(), Tag::String(direction.name().into()));
    if haunted {
        write.insert(EFFECT_TICKS.into(), Tag::Int(HAUNTED_EFFECT_TICKS));
    }
    match own {
        Some(n) => {
            for (k, v) in write.iter() {
                n.insert(k.clone(), v.clone());
            }
        }
        None => {
            if let Some(e) = entity {
                let _ = e.merge_data(host, write);
            }
        }
    }
    crate::features::shared().kinetics.sync(level.dimension_id(), pos);
    let at = pos.map(|v| f64::from(v) + 0.5);
    // `PECULIAR_BELL_USE` (vanilla's bell) at 2, 0.94; `HAUNTED_BELL_USE` at 4, 1.
    let (sound, volume, pitch) = if haunted {
        ("create:haunted_bell_use", 4.0, 1.0)
    } else {
        ("minecraft:block.bell.use", 2.0, 0.94)
    };
    let _ = level.play_sound(host, sound, at, SoundSource::Blocks, volume, pitch);
    true
}

fn rang_at(nbt: &Compound) -> Option<i64> {
    match nbt.get(&RING_TIME.into()) {
        Some(Tag::Long(t)) => Some(*t),
        _ => None,
    }
}

fn ring_direction(nbt: &Compound) -> Option<Dir> {
    match nbt.get(&RING_DIRECTION.into()) {
        Some(Tag::String(s)) => Dir::parse(&s.to_string_lossy()),
        _ => None,
    }
}

/// The bell blocks.
pub struct BellBlock;

#[mod_api::horizon_part]
impl BlockPart for BellBlock {
    fn state_for_placement(&self, level: &dyn LevelHost, event: &mut mod_api::StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        let ctx = event.context;
        let face = Dir::from_offset(crate::fluids::dir_vec(ctx.face)).unwrap_or(Dir::Up);
        let horizontal = crate::placement::horizontal_looking(ctx.yaw);
        Some(placement(level, event.state, [ctx.pos.x, ctx.pos.y, ctx.pos.z], face, horizontal))
    }

    /// `BellBlock.useWithoutItem` → `AbstractBellBlock.onHit`.
    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut mod_api::UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        let level = host.level(click.dimension.key().id())?;
        let state = event.state;
        let hit = Dir::from_offset(click.hit.face).unwrap_or_else(|| facing(&*host, state));
        let height = click.hit.point[1] - f64::from(click.pos[1]);
        if !can_ring_from(&attachment(&*host, state), facing(&*host, state), hit, height) {
            return Some(InteractionResult::Pass);
        }
        Some(if ring(host, level, click.pos, hit, None) { InteractionResult::Success } else { InteractionResult::Pass })
    }
}

/// `AbstractBellBlockEntity` and its two kinds.
pub struct BellEntity;

#[mod_api::horizon_part]
impl BlockPart for BellEntity {}

#[mod_api::horizon_part]
impl BlockEntityPart for BellEntity {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        *event.reply = mod_api::BlockEntityTickReply::Unchanged;
        let dim = host.dimension().to_owned();
        let Some(level) = host.level(&dim) else { return };
        let pos = event.pos;
        let Some(state) = level.block_state(&*host, pos) else { return };
        let name = block_name(&*host, state);
        // `canSurvive` and the double / single wall rule of `updateShape`, with the real faces.
        match settle(&*host, level, pos, state) {
            None => {
                let _ = level.destroy_block(host, pos, true, None, false);
                return;
            }
            Some(a) if a != attachment(&*host, state) => {
                if let Some(s) = host.block_state_id(&with_prop(&*host, state, "attachment", &a)) {
                    let _ = level.set_block(host, pos, s, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
                }
                return;
            }
            _ => {}
        }
        // `PeculiarBellBlock.tryConvert`: above soul fire it becomes a haunted bell.
        if name == PECULIAR {
            let below = level.block_state(&*host, offset(pos, Dir::Down)).map(|s| block_name(&*host, s)).unwrap_or_default();
            if matches!(below.as_str(), "minecraft:soul_fire" | "minecraft:soul_campfire") {
                convert(host, level, pos, state);
                return;
            }
        }
        // `AbstractBellBlock.neighborChanged`: power rings it.
        let powered = level.has_neighbor_signal(&*host, pos);
        if powered != (prop(&*host, state, "powered").as_deref() == Some("true")) {
            if let Some(s) = host.block_state_id(&with_prop(&*host, state, "powered", if powered { "true" } else { "false" })) {
                let _ = level.set_block(host, pos, s, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
            }
            if powered {
                let f = facing(&*host, state);
                let a = attachment(&*host, state);
                let dir = if a != "ceiling" && a != "floor" { clockwise(f) } else { f };
                ring(host, level, pos, dir, Some(&mut event.entity.nbt));
                *event.reply = mod_api::BlockEntityTickReply::Changed;
            }
            return;
        }
        if name == HAUNTED {
            haunted_tick(host, level, pos, &mut event.entity.nbt, event.reply);
        }
    }

    fn block_entity_update_tag(&self, event: &mut mod_api::BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let mut tag = Compound::new();
        for key in [RING_TIME, RING_DIRECTION, EFFECT_TICKS] {
            if let Some(v) = event.entity.nbt.get(&key.into()) {
                tag.insert(key.into(), v.clone());
            }
        }
        Some(tag)
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        draw(host, event);
    }
}

fn with_prop(host: &dyn Host, state: BlockState, key: &str, value: &str) -> String {
    let full = host.block_state_string(state).unwrap_or_default();
    let Some((name, props)) = full.split_once('[') else { return full };
    let props: Vec<String> = props
        .trim_end_matches(']')
        .split(',')
        .map(|kv| match kv.split_once('=') {
            Some((k, _)) if k == key => format!("{k}={value}"),
            _ => kv.to_owned(),
        })
        .collect();
    format!("{name}[{}]", props.join(","))
}

/// `PeculiarBellBlock.tryConvert`: the haunted bell with the same facing, attachment and power,
/// its convert sound and soul flames; `HauntedBellBlock.onPlace` sets its effect going.
fn convert(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], state: BlockState) {
    let full = host.block_state_string(state).unwrap_or_default();
    let Some(haunted) = host.block_state_id(&full.replacen(PECULIAR, HAUNTED, 1)) else { return };
    if level.set_block(host, pos, haunted, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS).is_err() {
        return;
    }
    let at = pos.map(|v| f64::from(v) + 0.5);
    let _ = level.play_sound(host, "create:haunted_bell_convert", at, SoundSource::Blocks, 1.0, 1.0);
    // `spawnConversionParticles`: 15 to 24 soul flames bursting from the centre.
    if let Some(options) = crate::fx::options("minecraft:soul_fire_flame") {
        crate::fx::send(host, level, &options, None, at, [0.0; 3], 0.15, 20);
    }
    if let Some(entity) = host.block_entity(level, pos) {
        let mut write = Compound::new();
        write.insert(EFFECT_TICKS.into(), Tag::Int(HAUNTED_EFFECT_TICKS));
        let _ = entity.merge_data(host, write);
    }
}

/// `HauntedBellBlockEntity.tick` (its particles and sounds, which Create makes on the client)
/// and `HauntedBellBlock.onPlace` (a new haunted bell has no `EffectTicks` yet).
fn haunted_tick(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], nbt: &mut Compound, reply: &mut mod_api::BlockEntityTickReply) {
    let ticks = if nbt.get(&EFFECT_TICKS.into()).is_none() { HAUNTED_EFFECT_TICKS } else { kw::get_i32(nbt, EFFECT_TICKS) };
    if ticks <= 0 {
        return;
    }
    nbt.insert(EFFECT_TICKS.into(), Tag::Int(ticks - 1));
    *reply = mod_api::BlockEntityTickReply::Changed;
    let now = level.game_time(&*host).unwrap_or(0);
    let mut rng = crate::processing::items::Rng::new((now as u64) ^ ((pos[0] as u64) << 20) ^ ((pos[2] as u64) << 40) ^ pos[1] as u64);
    if rng.next_f32() > 0.25 {
        return;
    }
    // `spawnParticle`: a soul rising from a random spot of the block.
    if let Some(options) = soul_vanilla() {
        let at = [f64::from(pos[0]) + f64::from(rng.next_f32()), f64::from(pos[1]) + 0.5, f64::from(pos[2]) + f64::from(rng.next_f32())];
        let v = [f64::from(rng.next_f32()) * 0.04 - 0.02, 0.1, f64::from(rng.next_f32()) * 0.04 - 0.02];
        // A zero count sends one particle moving along `spread` at `speed` 1.
        crate::fx::send(host, level, &options, None, at, v, 1.0, 0);
    }
    // `playSound`: `rand * 0.4 + rand > 0.9 ? 0.6 : 0`.
    let (a, b) = (rng.next_f32(), rng.next_f32());
    let vol = if a * 0.4 + b > 0.9 { 0.6 } else { 0.0 };
    let pitch = 0.6 + rng.next_f32() * 0.4;
    if vol > 0.0 {
        let at = pos.map(|v| f64::from(v) + 0.5);
        let _ = level.play_sound(host, "minecraft:particle.soul_escape", at, SoundSource::Blocks, vol, pitch);
    }
}

// --- Drawing (`BellRenderer`). ---

/// `BellRenderer.getSwingAngle` (radians).
fn swing_angle(time: f32) -> f32 {
    let t = time / 1.5;
    1.2 * (t / std::f32::consts::PI).sin() / (2.5 + t / 3.0)
}

/// `AngleHelper.horizontalAngle`.
fn horizontal_angle(d: Dir) -> f32 {
    match d {
        Dir::South => 0.0,
        Dir::West => 90.0,
        Dir::North => 180.0,
        Dir::East => 270.0,
        _ => 0.0,
    }
}

fn draw(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    let state = event.state;
    let name = block_name(host, state);
    let part = if name == HAUNTED { "haunted_bell" } else { "peculiar_bell" };
    let models = &crate::features::shared().models;
    let Some(model) = models.get(part, Dir::North) else { return };
    let facing = facing(host, state);
    let attachment = attachment(host, state);
    let draw = &mut *event.draw;
    let time = draw.game_time();
    let partial = draw.partial();
    let mut ry = horizontal_angle(facing);
    if attachment == "single_wall" || attachment == "double_wall" {
        ry += 90.0;
    }
    draw.push();
    if let (Some(rang), Some(dir)) = (rang_at(&event.entity.nbt), ring_direction(&event.entity.nbt)) {
        let ticks = time - rang;
        if (0..RING_DURATION).contains(&ticks) {
            let axis = counter_clockwise(dir).normal().map(|v| v as f32);
            let angle = swing_angle(ticks as f32 + partial).to_degrees();
            draw.rotate_about(axis, angle, [0.5, 0.5, 0.5]);
        }
    }
    draw.rotate_about([0.0, 1.0, 0.0], ry, [0.5, 0.5, 0.5]);
    let _ = draw.terrain_model(model, TerrainModelOptions::default());
    draw.pop();
}

// --- Soul pulses (`SoulPulseEffect`, `SoulPulseEffectHandler`, `HauntedBellPulser`). ---

/// `SoulPulseEffect.MAX_DISTANCE`, `TICKS_PER_LAYER`, `WAITING_TICKS`.
const MAX_DISTANCE: i32 = 11;
const TICKS_PER_LAYER: i32 = 6;
const WAITING_TICKS: i32 = 100;

struct Pulse {
    dimension: String,
    pos: [i32; 3],
    distance: i32,
    ticks: i32,
    added: Vec<[i32; 3]>,
}

#[derive(Default)]
struct Pulses {
    pulses: Vec<Pulse>,
    occupied: HashMap<String, HashSet<[i32; 3]>>,
    /// `HauntedBellPulser.WARMUP`: per player, the ticker and the game time it was last read
    /// (it expires 250 ms, 5 ticks, after its last read).
    warmup: HashMap<u128, (i32, i64)>,
}

static PULSES: Mutex<Option<Pulses>> = Mutex::new(None);

fn with_pulses<R>(f: impl FnOnce(&mut Pulses) -> R) -> R {
    let mut p = PULSES.lock().unwrap();
    f(p.get_or_insert_with(Pulses::default))
}

/// `HauntedBellPulser.sendPulse` (`canOverlap` false: the only kind the bells send).
fn send_pulse(level: LevelRef, pos: [i32; 3], distance: i32) {
    let dimension = level.dimension_id().to_owned();
    with_pulses(|p| p.pulses.push(Pulse { dimension, pos, distance, ticks: TICKS_PER_LAYER * distance, added: Vec::new() }));
}

/// `SoulPulseEffect.genLayers`: the spots of each rounded distance 1..=11 from the centre.
fn layers() -> &'static Vec<Vec<[i32; 3]>> {
    static LAYERS: std::sync::OnceLock<Vec<Vec<[i32; 3]>>> = std::sync::OnceLock::new();
    LAYERS.get_or_init(|| {
        let mut layers = vec![Vec::new(); MAX_DISTANCE as usize];
        for x in 0..MAX_DISTANCE {
            for y in 0..MAX_DISTANCE {
                for z in 0..MAX_DISTANCE {
                    let d = (f64::from(x * x + y * y + z * z)).sqrt();
                    let mut dist = (d + 0.5).floor() as i32; // `Math.round`
                    if dist > MAX_DISTANCE {
                        continue;
                    }
                    if dist <= 0 {
                        dist = 1;
                    }
                    let layer = &mut layers[(dist - 1) as usize];
                    let start = layer.len();
                    let mut end = start + 1;
                    layer.push([x, y, z]);
                    if x != 0 {
                        layer.push([-x, y, z]);
                        end += 1;
                    }
                    if y != 0 {
                        for i in start..end {
                            let p = layer[i];
                            layer.push([p[0], -p[1], p[2]]);
                        }
                        end += end - start;
                    }
                    if z != 0 {
                        for i in start..end {
                            let p = layer[i];
                            layer.push([p[0], p[1], -p[2]]);
                        }
                    }
                }
            }
        }
        layers
    })
}

/// `SoulPulseEffect.isDark`.
fn is_dark(host: &dyn Host, level: LevelRef, at: [i32; 3]) -> bool {
    level.brightness(host, LightLayer::Block, at).unwrap_or(15) < 1
}

/// `SoulPulseEffect.canSpawnSoulAt(world, at, true)`: `SpawnPlacementTypes.ON_GROUND` for a
/// zombie (a sturdy top below, room at the spot and above it, no fluid) and nothing in a
/// 0.2 × 0.75 box in the middle.
fn can_spawn_soul_at(host: &dyn Host, level: LevelRef, at: [i32; 3]) -> bool {
    let below = offset(at, Dir::Down);
    let below_name = level.block_state(host, below).map(|s| block_name(host, s)).unwrap_or_default();
    if matches!(below_name.as_str(), "minecraft:bedrock" | "minecraft:barrier" | "minecraft:light")
        || level.block_face_sturdy(host, below, mod_api::BlockFace::Up, mod_api::SupportType::Full) != Some(true)
    {
        return false;
    }
    let empty = |p: [i32; 3]| {
        let fluid = level.fluid_state(host, p).is_some_and(|f| f.amount > 0);
        let full = level
            .collision_boxes(host, [f64::from(p[0]) + 0.01, f64::from(p[1]) + 0.01, f64::from(p[2]) + 0.01, f64::from(p[0]) + 0.99, f64::from(p[1]) + 0.99, f64::from(p[2]) + 0.99])
            .is_some_and(|b| b.iter().any(|b| b[0] <= f64::from(p[0]) && b[3] >= f64::from(p[0]) + 1.0 && b[1] <= f64::from(p[1]) && b[4] >= f64::from(p[1]) + 1.0 && b[2] <= f64::from(p[2]) && b[5] >= f64::from(p[2]) + 1.0));
        !fluid && !full
    };
    if !empty(at) || !empty(offset(at, Dir::Up)) {
        return false;
    }
    let w2 = 0.1;
    let (x, y, z) = (f64::from(at[0]) + 0.5, f64::from(at[1]), f64::from(at[2]) + 0.5);
    level.collision_boxes(host, [x - w2, y, z - w2, x + w2, y + 0.75, z + w2]).is_none_or(|b| b.is_empty())
}

/// The pulses' and the held bells' work for one level tick.
pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef) {
    held_bells(host, level);
    let dimension = level.dimension_id().to_owned();
    let mut pulses = with_pulses(|p| {
        let (mine, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut p.pulses).into_iter().partition(|x| x.dimension == dimension);
        p.pulses = rest;
        mine
    });
    let mut occupied = with_pulses(|p| p.occupied.remove(&dimension).unwrap_or_default());
    let mut spawn = Vec::new();
    for pulse in &mut pulses {
        // `SoulPulseEffect.tick`.
        if pulse.ticks <= -WAITING_TICKS {
            continue;
        }
        pulse.ticks -= 1;
        if pulse.ticks < 0 || pulse.ticks % TICKS_PER_LAYER != 0 {
            continue;
        }
        let mut spots = soul_spawns(&*host, level, pulse);
        while spots.is_empty() && pulse.ticks > 0 {
            pulse.ticks -= TICKS_PER_LAYER;
            spots = soul_spawns(&*host, level, pulse);
        }
        for s in spots {
            if occupied.insert(s) {
                pulse.added.push(s);
                spawn.push(s);
            }
        }
    }
    for pulse in pulses.iter().filter(|p| p.ticks <= -WAITING_TICKS) {
        for s in &pulse.added {
            occupied.remove(s);
        }
    }
    pulses.retain(|p| p.ticks > -WAITING_TICKS);
    for at in spawn {
        spawn_particles(host, level, at);
    }
    with_pulses(|p| {
        p.pulses.extend(pulses);
        p.occupied.insert(dimension, occupied);
    });
}

/// `getPotentialSoulSpawns` for the pulse's current layer.
fn soul_spawns(host: &dyn Host, level: LevelRef, pulse: &Pulse) -> Vec<[i32; 3]> {
    let idx = pulse.distance - pulse.ticks / TICKS_PER_LAYER - 1;
    if !(0..MAX_DISTANCE).contains(&idx) {
        return Vec::new();
    }
    layers()[idx as usize]
        .iter()
        .map(|p| [p[0] + pulse.pos[0], p[1] + pulse.pos[1], p[2] + pulse.pos[2]])
        .filter(|p| level.is_loaded(host, *p) && can_spawn_soul_at(host, level, *p))
        .collect()
}

static SOUL_KEYS: Mutex<Option<(ParticleKey, ParticleKey, ParticleKey)>> = Mutex::new(None);

fn soul_vanilla() -> Option<ParticleOptions> {
    SOUL_KEYS.lock().unwrap().map(|k| ParticleOptions::simple(k.2))
}

/// `SoulPulseEffect.spawnParticles` (no overlap): in the dark, a soul and its base.
fn spawn_particles(host: &mut dyn ServerHost, level: LevelRef, at: [i32; 3]) {
    if !is_dark(&*host, level, at) {
        return;
    }
    let Some((soul, base, _)) = *SOUL_KEYS.lock().unwrap() else { return };
    let c = [f64::from(at[0]) + 0.5, f64::from(at[1]) + 0.5, f64::from(at[2]) + 0.5];
    let _ = level.send_particles_forced(host, &ParticleOptions::simple(soul), None, c, [0.0; 3], 0.0, 0);
    let b = [c[0], f64::from(at[1]) + 0.01, c[2]];
    let _ = level.send_particles(host, &ParticleOptions::simple(base), None, b, [0.0; 3], 0.0, 0);
}

/// `HauntedBellPulser.hauntedBellCreatesPulse`: a player holding a haunted bell pulses around
/// them after 10 ticks of warm-up, on the first warm tick and every tick not a multiple of 8.
fn held_bells(host: &mut dyn ServerHost, level: LevelRef) {
    let Some(players) = level.online_players(&*host) else { return };
    let now = level.game_time(&*host).unwrap_or(0);
    for player in players {
        if player.is_spectator(&*host).unwrap_or(false) {
            continue;
        }
        let holding = [Hand::Main, Hand::Off].into_iter().any(|h| {
            mod_api::LivingRef::new(player.entity())
                .hand_item(&*host, h)
                .is_some_and(|s| s.count() > 0 && s.item().id(&*host) == HAUNTED)
        });
        if !holding {
            continue;
        }
        let uuid = player.uuid();
        let fire = with_pulses(|p| {
            let entry = p.warmup.entry(uuid).or_insert((WARMUP_TICKS, now));
            if now - entry.1 > 5 {
                *entry = (WARMUP_TICKS, now);
            }
            entry.1 = now;
            let first = entry.0 == 1;
            entry.0 -= 1;
            if entry.0 > 0 {
                return None;
            }
            Some(first)
        });
        let Some(first) = fire else { continue };
        if first || now % 8 != 0 {
            if let Some(pos) = player.entity().block_position(&*host) {
                send_pulse(level, pos, HELD_DISTANCE);
            }
        }
    }
}

// --- Soul particles (client providers). ---

/// A small hash of a particle's spawn spot for its random numbers (`random.nextFloat()`).
fn rand01(p: &mod_api::ModParticle, salt: u64) -> f64 {
    let mut h = (p.position[0].to_bits() ^ p.position[1].to_bits().rotate_left(21) ^ p.position[2].to_bits().rotate_left(42))
        .wrapping_add(salt.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    h ^= h >> 33;
    h = h.wrapping_mul(0xff51_afd7_ed55_8ccd);
    h ^= h >> 33;
    (h >> 11) as f64 / (1u64 << 53) as f64
}

/// `SpriteSet.get(index, max)`.
fn sprite(index: i32, max: i32, sprites: i32) -> u32 {
    (index * (sprites - 1) / max.max(1)).max(0) as u32
}

/// `SoulParticle` (not a perimeter): start frames, 1–2 loops, end frames, two ticks a frame.
struct Soul;

impl mod_api::ParticleProvider for Soul {
    fn tick(&self, p: &mut mod_api::ModParticle) {
        if p.age <= 1 {
            // state: startTicks, endTicks, numLoops, loopLength.
            p.state[0] = f64::from(17 + (rand01(p, 1) * 5.0 - 4.0) as i32);
            p.state[1] = f64::from(20 + (rand01(p, 2) * 5.0 - 4.0) as i32);
            p.state[2] = f64::from((1.0 + rand01(p, 3) * 2.0) as i32);
            p.size = 0.5;
            p.lifetime = 10_000;
        }
        let (start, end, loops) = (p.state[0] as i32, p.state[1] as i32, p.state[2] as i32);
        // Each stage counts its own ticks from 1; a frame every two.
        let t = p.age;
        let start_len = 2 * start;
        let loop_len = 2 * 16 * (loops + 1);
        let frame = if t < start_len {
            let age = t / 2;
            (age as f32 / start as f32 * 17.0) as i32
        } else if t < start_len + loop_len {
            let age = (t - start_len) / 2;
            17 + age % 16
        } else if t < start_len + loop_len + 2 * end {
            let age = (t - start_len - loop_len) / 2;
            33 + (age as f32 / end as f32 * 20.0) as i32
        } else {
            p.removed = true;
            52
        };
        p.frame = sprite(frame.clamp(0, 52), 53, 53);
        p.position = p.previous;
    }
}

/// `SoulBaseParticle`: flat on the ground, looping its 8 frames for 90–140 ticks.
struct SoulBase;

impl mod_api::ParticleProvider for SoulBase {
    fn tick(&self, p: &mut mod_api::ModParticle) {
        if p.age <= 1 {
            p.state[0] = f64::from(16 + (rand01(p, 4) * 2.0 - 1.0) as i32);
            p.lifetime = (90.0 / (rand01(p, 5) * 0.36 + 0.64)) as i32;
            p.size = 0.5;
        }
        let loop_length = (p.state[0] as i32).max(1);
        p.frame = sprite(p.age % loop_length, loop_length, 8);
        p.position = p.previous;
    }
}

pub fn register_particle_providers(event: &mut mod_api::RegisterParticleProvidersEvent<'_>) {
    event.providers.register("create:soul".into(), Arc::new(Soul));
    event.providers.register("create:soul_base".into(), Arc::new(SoulBase));
}

pub fn register(registrar: &mut dyn mod_api::Registrar) {
    let keys = (registrar.particle_key("create:soul"), registrar.particle_key("create:soul_base"), registrar.particle_key("minecraft:soul"));
    *SOUL_KEYS.lock().unwrap() = Some(keys);
    let ty = registrar.block_entity_type("peculiar_bell").blocks(&["peculiar_bell"]).build();
    let attached = registrar.block_entity_part(&ty, BellEntity);
    debug_assert!(attached.is_ok(), "peculiar bell: {attached:?}");
    let ty = registrar.block_entity_type("haunted_bell").blocks(&["haunted_bell"]).build();
    let attached = registrar.block_entity_part(&ty, BellEntity);
    debug_assert!(attached.is_ok(), "haunted bell: {attached:?}");
    for id in [PECULIAR, HAUNTED] {
        let key = registrar.block_key(id);
        registrar.block_part(key, BellBlock);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layers_hold_every_spot_once() {
        let l = layers();
        // Distance 1: the centre (rounded up to 1) and its 6 neighbours, and the 12 edge
        // neighbours at sqrt(2) ≈ 1.41 → 1.
        assert_eq!(l[0].len(), 1 + 6 + 12);
        let all: usize = l.iter().map(|x| x.len()).sum();
        let unique: HashSet<[i32; 3]> = l.iter().flatten().copied().collect();
        assert_eq!(all, unique.len());
    }

    #[test]
    fn bells_ring_only_from_their_sides() {
        assert!(can_ring_from("floor", Dir::North, Dir::South, 0.5));
        assert!(!can_ring_from("floor", Dir::North, Dir::East, 0.5));
        assert!(can_ring_from("single_wall", Dir::North, Dir::East, 0.5));
        assert!(!can_ring_from("floor", Dir::North, Dir::Up, 0.5));
        assert!(!can_ring_from("floor", Dir::North, Dir::South, 0.9));
    }
}
