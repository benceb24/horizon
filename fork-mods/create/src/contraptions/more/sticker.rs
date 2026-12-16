//! The sticker (`StickerBlock`, `StickerBlockEntity`, `StickerRenderer`).
//!
//! Each rising redstone edge flips it between extended and retracted (`neighborChanged`:
//! `powered` follows the signal, and turning on cycles `extended`). Extended, its face holds the
//! block in front of it when a contraption moves (`Contraption.moveBlock` and
//! `isBlockAttachedTowards` in `contraptions::attached_towards`); retracted, that face holds
//! nothing (`isNotSupportive`). When it sticks to or lets go of a block it plays the slime sound
//! (louder pitch to stick) and, sticking, puts out slime particles on the face
//! (`SuperGlueItem.spawnParticles`). The head moves out a quarter block, chasing its target by
//! 0.4 a tick (`piston.chase(target, 0.4, LINEAR)`, drawn at `offset² · 4/16`); on a contraption
//! it is drawn where its state puts it.
//!
//! Create plays the sound and particles on the client when the head gets there; the port sends
//! them from the server when the state flips.

use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::{BlockEntityPart, BlockPart, BlockUpdateFlags, ClientHost, Host, LevelRef, Registrar, ServerHost};

use crate::kinetics::geometry::Dir;
use crate::redstone::state;

pub const ID: &str = "create:sticker";

pub const PARTS: [crate::features::Part; 1] = [("sticker_head", "create:block/sticker/head", Dir::Up)];

/// Stickers whose neighbours changed, by level: handled in the level tick.
static NEIGHBOURS: Mutex<Vec<(String, [i32; 3])>> = Mutex::new(Vec::new());

/// The client's head animation by place: (value it started from, target, game time it started).
static HEADS: Mutex<Option<HashMap<[i32; 3], (f32, f32, f64)>>> = Mutex::new(None);

struct StickerBlock;
struct StickerEntity;

pub fn register(registrar: &mut dyn Registrar) {
    let ty = registrar.block_entity_type("sticker").blocks(&["sticker"]).build();
    let attached = registrar.block_entity_part(&ty, StickerEntity);
    debug_assert!(attached.is_ok(), "sticker: {attached:?}");
    let key = registrar.block_key(ID);
    registrar.block_part(key, StickerBlock);
}

#[mod_api::horizon_part]
impl BlockPart for StickerBlock {
    fn neighbor_changed(&self, _level: &mut dyn mod_api::LevelTicksHost, event: &mut mod_api::NeighborChangedEvent) {
        let p = event.pos;
        NEIGHBOURS.lock().unwrap().push((event.dimension.key().id().to_owned(), [p.x, p.y, p.z]));
    }
}

/// `StickerBlockEntity.isAttachedToBlock`: there is a block in front that glue would hold.
pub fn attached_to_block(host: &dyn Host, level: LevelRef, pos: [i32; 3], facing: Dir) -> bool {
    super::super::glue::is_valid_face(host, level, crate::contraptions::add(pos, facing, 1), facing.opposite())
}

/// The stickers of `level` whose neighbours changed (`StickerBlock.neighborChanged`).
pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef) {
    let mine: Vec<[i32; 3]> = {
        let mut all = NEIGHBOURS.lock().unwrap();
        let dim = level.dimension_id();
        let (mine, rest): (Vec<_>, Vec<_>) = all.drain(..).partition(|(d, _)| d == dim);
        *all = rest;
        mine.into_iter().map(|(_, p)| p).collect()
    };
    for pos in mine {
        neighbour_changed(host, level, pos);
    }
}

fn neighbour_changed(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    if crate::contraptions::id_at(&*host, level, pos) != ID {
        return;
    }
    let Some(s) = level.block_state(&*host, pos) else { return };
    let powered = state::prop(&*host, s, "powered").as_deref() == Some("true");
    let signal = level.has_neighbor_signal(&*host, pos);
    if powered == signal {
        return;
    }
    let Some(mut new) = state::with_bool(&*host, s, "powered", signal) else { return };
    let extended = state::prop(&*host, s, "extended").as_deref() == Some("true");
    if signal && let Some(n) = state::with_bool(&*host, new, "extended", !extended) {
        new = n;
    }
    let _ = level.set_block(host, pos, new, BlockUpdateFlags::CLIENTS);
    if !signal {
        return;
    }
    let facing = state::prop(&*host, s, "facing").and_then(|f| Dir::parse(&f)).unwrap_or(Dir::North);
    if attached_to_block(&*host, level, pos, facing) {
        let attach = !extended;
        sticks(host, level, pos, facing, attach);
    }
}

/// `playSound(attach)` (`SLIME_ADDED`, 0.35, 0.75 or 0.2) and, sticking, the glue particles.
fn sticks(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], facing: Dir, attach: bool) {
    let centre = [pos[0] as f64 + 0.5, pos[1] as f64 + 0.5, pos[2] as f64 + 0.5];
    let pitch = if attach { 0.75 } else { 0.2 };
    let _ = level.play_sound(host, "create:slime_added", centre, mod_api::SoundSource::Blocks, 0.35, pitch);
    if !attach {
        return;
    }
    // `SuperGlueItem.spawnParticles(level, pos, facing, true)`: 40 slime ball crumbs over the
    // face, flying out along it.
    let Some(stack) = crate::processing::items::stack_of(&*host, "minecraft:slime_ball", 1) else { return };
    let Some(p) = crate::fx::machines::item(&stack) else { return };
    let n = facing.normal().map(f64::from);
    let face = [centre[0] + n[0] * 0.5, centre[1] + n[1] * 0.5, centre[2] + n[2] * 0.5];
    // Two unit vectors across the face.
    let (u, v) = match facing.axis() {
        crate::kinetics::geometry::Axis::X => ([0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
        crate::kinetics::geometry::Axis::Y => ([1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
        crate::kinetics::geometry::Axis::Z => ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
    };
    for i in 0..40 {
        let a = (i as f64 / 40.0) * std::f64::consts::TAU;
        let (sin, cos) = a.sin_cos();
        let off: [f64; 3] = std::array::from_fn(|k| (u[k] * cos + v[k] * sin).clamp(-0.5, 0.5));
        let motion: [f64; 3] = std::array::from_fn(|k| (u[k] * cos + v[k] * sin) * 0.0625);
        let at: [f64; 3] = std::array::from_fn(|k| face[k] + off[k]);
        crate::fx::machines::send(host, level, &p, at, motion);
    }
}

#[mod_api::horizon_part]
impl BlockPart for StickerEntity {}

#[mod_api::horizon_part]
impl BlockEntityPart for StickerEntity {
    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut mod_api::BlockEntitySubmitEvent<'_>) {
        let facing = state::prop(host, event.state, "facing").and_then(|f| Dir::parse(&f)).unwrap_or(Dir::North);
        let extended = state::prop(host, event.state, "extended").as_deref() == Some("true");
        let target = if extended { 1.0 } else { 0.0 };
        crate::render_logistics::front_light(host, event.pos, facing, &mut *event.draw);
        // On a contraption the head stays where the state puts it (`StickerRenderer`).
        let offset = if crate::contraptions::carried_by(&event.entity.nbt).is_some() {
            target
        } else {
            head(host, event.pos, target, event.draw.partial())
        };
        draw_head(&mut *event.draw, facing, offset);
    }
}

/// `piston.getValue(partial)`: chasing the target linearly by 0.4 a tick; a sticker seen for
/// the first time starts at its target (`initialize`).
fn head(host: &dyn ClientHost, pos: [i32; 3], target: f32, partial: f32) -> f32 {
    let now = host.level(host.dimension()).and_then(|l| l.game_time(host)).unwrap_or(0) as f64 + f64::from(partial);
    let mut heads = HEADS.lock().unwrap();
    let map = heads.get_or_insert_with(HashMap::new);
    let value = |e: &(f32, f32, f64), t: f64| {
        let moved = ((t - e.2).max(0.0) * 0.4) as f32;
        if e.1 > e.0 { (e.0 + moved).min(e.1) } else { (e.0 - moved).max(e.1) }
    };
    let entry = map.entry(pos).or_insert((target, target, now));
    if entry.1 != target {
        *entry = (value(entry, now), target, now);
    }
    value(entry, now)
}

/// `StickerRenderer.renderSafe`: the head turned to the facing, pushed out `offset² · 4/16`.
fn draw_head(draw: &mut dyn mod_api::BlockEntityDrawContext, facing: Dir, offset: f32) {
    let Some(model) = crate::features::shared().models.get("sticker_head", Dir::Up) else { return };
    let c = [0.5, 0.5, 0.5];
    draw.push();
    draw.rotate_about([0.0, 1.0, 0.0], crate::redstone::link::slots::horizontal_angle(facing), c);
    let x = match facing {
        Dir::Up => 0.0,
        Dir::Down => 180.0,
        _ => 90.0,
    };
    draw.rotate_about([1.0, 0.0, 0.0], x, c);
    draw.translate([0.0, offset * offset * 4.0 / 16.0, 0.0]);
    let _ = draw.terrain_model(model, mod_api::TerrainModelOptions::default());
    draw.pop();
}
