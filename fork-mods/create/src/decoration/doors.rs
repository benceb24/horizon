//! Sliding and folding doors (`decoration/slidingDoor`): `SlidingDoorBlock`,
//! `SlidingDoorBlockEntity`, `SlidingDoorRenderer`.
//!
//! The blocks keep the `oak_door` template (two halves, placement, breaking, the vanilla open and
//! power rules). On top of it:
//! - a click opens or closes the door and its double-door partner (`useWithoutItem`, `setOpen`);
//! - the block entity of the lower half applies Create's power rule each tick (`isDoorPowered`: a
//!   double door opens when either door is powered), hides the block model while the door is open
//!   or sliding (`visible=false`; `prepare.py` points those states at an empty model) and shows it
//!   again once the closing slide settles (`showBlockModel`);
//! - the client draws the sliding (or folding) door from the lower half's block entity.
//!
//! [`set_open`] is the call other packages use (stations, elevators: `DoorControlBehaviour`).

use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::{
    BlockEntityPart, BlockEntitySubmitEvent, BlockEntityTickEvent, BlockEntityTicksEvent,
    BlockPart, BlockState, BlockUpdateFlags, ClientHost, Host, InteractionResult, LevelRef, ServerHost, SoundSource,
};

use crate::kinetics::geometry::Dir;
use crate::kinetics::world as kw;
use crate::redstone::state::{prop, with};

/// The sliding doors, and whether each folds (`SlidingDoorBlock.isFoldingDoor`).
pub const DOORS: [(&str, bool); 5] = [
    ("andesite_door", true),
    ("brass_door", false),
    ("copper_door", true),
    ("train_door", false),
    ("framed_glass_door", false),
];

/// Server-side `animation` of the block entity (`LerpedFloat`, chased at 0.15 a tick).
const ANIMATION: &str = "HorizonAnimation";

fn is_door(host: &dyn Host, state: BlockState) -> bool {
    host.block_state_string(state)
        .and_then(|s| s.split('[').next().map(str::to_owned))
        .is_some_and(|id| DOORS.iter().any(|(d, _)| id == format!("create:{d}")))
}

fn flag(host: &dyn Host, state: BlockState, key: &str) -> bool {
    prop(host, state, key).as_deref() == Some("true")
}

fn block_id(host: &dyn Host, state: BlockState) -> Option<String> {
    host.block_state_string(state).and_then(|s| s.split('[').next().map(str::to_owned))
}

fn facing(host: &dyn Host, state: BlockState) -> Dir {
    prop(host, state, "facing").and_then(|f| Dir::parse(&f)).unwrap_or(Dir::North)
}

fn left_hinge(host: &dyn Host, state: BlockState) -> bool {
    prop(host, state, "hinge").as_deref() != Some("right")
}

fn step(pos: [i32; 3], d: Dir) -> [i32; 3] {
    let v = d.normal();
    [pos[0] + v[0], pos[1] + v[1], pos[2] + v[2]]
}

/// Where a double door's partner stands: beside the hinge's far side.
fn partner_pos(host: &dyn Host, state: BlockState, pos: [i32; 3]) -> [i32; 3] {
    let f = facing(host, state);
    step(pos, if left_hinge(host, state) { cw(f) } else { cw(cw(cw(f))) })
}

/// `isDoubleDoor(state, hinge, facing, other)`.
fn is_double(host: &dyn Host, state: BlockState, other: BlockState) -> bool {
    block_id(host, state) == block_id(host, other)
        && prop(host, other, "hinge") != prop(host, state, "hinge")
        && prop(host, other, "facing") == prop(host, state, "facing")
        && prop(host, other, "open") != prop(host, state, "open")
        && prop(host, other, "half") == prop(host, state, "half")
}

fn set_props(host: &dyn Host, state: BlockState, set: &[(&str, bool)]) -> Option<BlockState> {
    set.iter().try_fold(state, |s, (k, v)| with(host, s, k, if *v { "true" } else { "false" }))
}

fn play(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], open: bool, volume: f32) {
    let sound = if open { "minecraft:block.iron_door.open" } else { "minecraft:block.iron_door.close" };
    let at = pos.map(|v| f64::from(v) + 0.5);
    // `nextFloat() * 0.1 + 0.9`, from the position: the server's random isn't reachable here.
    let pitch = 0.9 + ((pos[0] * 31 + pos[1] * 17 + pos[2] * 7).rem_euclid(10) as f32) / 100.0;
    let _ = level.play_sound(host, sound, at, SoundSource::Blocks, volume, pitch);
}

fn write(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], state: BlockState, flags: BlockUpdateFlags) {
    let _ = level.set_block(host, pos, state, flags);
}

/// `SlidingDoorBlock.setOpen`: opens or closes the door at `pos` (either half) and its
/// double-door partner, with the sound. False when there is no sliding door there or it already is
/// in that state.
pub fn set_open(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], open: bool) -> bool {
    let Some(state) = level.block_state(&*host, pos) else {
        return false;
    };
    if !is_door(&*host, state) || flag(&*host, state, "open") == open {
        return false;
    }
    let mut changed = with(&*host, state, "open", if open { "true" } else { "false" }).unwrap_or(state);
    if open {
        changed = with(&*host, changed, "visible", "false").unwrap_or(changed);
    }
    write(host, level, pos, changed, BlockUpdateFlags::CLIENTS | BlockUpdateFlags::NEIGHBORS);
    let other_pos = partner_pos(&*host, changed, pos);
    if let Some(other) = level.block_state(&*host, other_pos) {
        if is_double(&*host, changed, other) {
            set_open(host, level, other_pos, open);
        }
    }
    play(host, level, pos, open, 1.0);
    true
}

/// `useWithoutItem`: the door and its partner change together.
fn use_door(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], state: BlockState) {
    let open = !flag(&*host, state, "open");
    let mut changed = with(&*host, state, "open", if open { "true" } else { "false" }).unwrap_or(state);
    if open {
        changed = with(&*host, changed, "visible", "false").unwrap_or(changed);
    }
    write(host, level, pos, changed, BlockUpdateFlags::CLIENTS | BlockUpdateFlags::NEIGHBORS);
    let other_pos = partner_pos(&*host, changed, pos);
    match level.block_state(&*host, other_pos) {
        Some(other) if is_double(&*host, changed, other) => use_door(host, level, other_pos, other),
        _ if open => play(host, level, pos, true, 1.0),
        _ => {}
    }
}

/// `isDoorPowered`: the door's own halves, or its partner's when it is a double door.
fn is_powered(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3], state: BlockState) -> bool {
    let lower = prop(host, state, "half").as_deref() != Some("upper");
    let other_half = |p: [i32; 3]| step(p, if lower { Dir::Up } else { Dir::Down });
    let signal = |p: [i32; 3]| level.has_neighbor_signal(host, p);
    let other_pos = partner_pos(host, state, pos);
    let cycled = with(host, state, "open", if flag(host, state, "open") { "false" } else { "true" }).unwrap_or(state);
    let double = level.block_state(host, other_pos).is_some_and(|o| is_double(host, cycled, o));
    if double && (signal(other_pos) || signal(other_half(other_pos))) {
        return true;
    }
    signal(pos) || signal(other_half(pos))
}

/// `neighborChanged` with Create's power rule, run by the lower half's block entity each tick.
fn update_power(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], state: BlockState) {
    let powered = is_powered(&*host, level, pos, state);
    if powered == flag(&*host, state, "powered") {
        // The template's vanilla door rule may have opened this door alone on power (Create's
        // `neighborChanged` opens the partner too): the closed partner follows.
        if powered && flag(&*host, state, "open") {
            let other_pos = partner_pos(&*host, state, pos);
            if let Some(other) = level.block_state(&*host, other_pos) {
                if !flag(&*host, other, "open") && is_double(&*host, state, other) {
                    let o = set_props(&*host, other, &[("powered", true), ("open", true), ("visible", false)]).unwrap_or(other);
                    write(host, level, other_pos, o, BlockUpdateFlags::CLIENTS | BlockUpdateFlags::NEIGHBORS);
                }
            }
        }
        return;
    }
    let mut changed = set_props(&*host, state, &[("powered", powered), ("open", powered)]).unwrap_or(state);
    if powered {
        changed = with(&*host, changed, "visible", "false").unwrap_or(changed);
    }
    if powered != flag(&*host, state, "open") {
        play(host, level, pos, powered, 1.0);
        let other_pos = partner_pos(&*host, changed, pos);
        if let Some(other) = level.block_state(&*host, other_pos) {
            if is_double(&*host, changed, other) {
                let mut o = set_props(&*host, other, &[("powered", powered), ("open", powered)]).unwrap_or(other);
                if powered {
                    o = with(&*host, o, "visible", "false").unwrap_or(o);
                }
                write(host, level, other_pos, o, BlockUpdateFlags::CLIENTS | BlockUpdateFlags::NEIGHBORS);
            }
        }
    }
    write(host, level, pos, changed, BlockUpdateFlags::CLIENTS | BlockUpdateFlags::NEIGHBORS);
}

/// The door block (both halves).
pub struct DoorBlock;

#[mod_api::horizon_part]
impl BlockPart for DoorBlock {
    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut mod_api::UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        let level = host.level(event.click.dimension.key().id())?;
        use_door(host, level, event.click.pos, event.state);
        Some(InteractionResult::Success)
    }
}

/// The lower half's block entity (`SlidingDoorBlockEntity`).
pub struct DoorEntity;

#[mod_api::horizon_part]
impl BlockPart for DoorEntity {}

#[mod_api::horizon_part]
impl BlockEntityPart for DoorEntity {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        *event.reply = mod_api::BlockEntityTickReply::Unchanged;
        let dim = host.dimension().to_owned();
        let Some(level) = host.level(&dim) else {
            return;
        };
        let pos = event.pos;
        let Some(state) = level.block_state(&*host, pos) else {
            return;
        };
        if prop(&*host, state, "half").as_deref() == Some("upper") {
            return;
        }
        update_power(host, level, pos, state);
        let Some(mut state) = level.block_state(&*host, pos) else {
            return;
        };
        let open = flag(&*host, state, "open");
        // A door opened by any rule (the template's own power rule too) slides: no block model.
        if open && flag(&*host, state, "visible") {
            state = with(&*host, state, "visible", "false").unwrap_or(state);
            write(host, level, pos, state, BlockUpdateFlags::CLIENTS | BlockUpdateFlags::NEIGHBORS);
        }
        // `animation.chase(open, 0.15, LINEAR)`; the model comes back once a closing slide settles.
        let nbt = &mut event.entity.nbt;
        let had = nbt.get(&ANIMATION.into()).is_some();
        let before = if had { kw::get_f32(nbt, ANIMATION) } else if open { 1.0 } else { 0.0 };
        let target = if open { 1.0 } else { 0.0 };
        let settled = (before - target).abs() < 1e-4;
        let after = if settled { target } else if target > before { (before + 0.15).min(1.0) } else { (before - 0.15).max(0.0) };
        if !had || (after - before).abs() > 1e-6 {
            nbt.insert(ANIMATION.into(), mod_api::Tag::Float(after.to_bits()));
            *event.reply = mod_api::BlockEntityTickReply::Changed;
        }
        let now_settled = (after - target).abs() < 1e-4;
        // (Also a closed door left hidden: a state from before the block entity ticked.)
        if !open && now_settled && !flag(&*host, state, "visible") {
            let shown = with(&*host, state, "visible", "true").unwrap_or(state);
            write(host, level, pos, shown, BlockUpdateFlags::CLIENTS | BlockUpdateFlags::NEIGHBORS);
            let at = pos.map(|v| f64::from(v) + 0.5);
            let _ = level.play_sound(host, "minecraft:block.iron_door.close", at, SoundSource::Blocks, 0.5, 1.0);
        }
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        draw(host, event);
    }
}

/// The client's slide (`animation`, `bridgeTicks`) per door: value, the game time it was stepped
/// to, and the bridge ticks.
static SLIDES: Mutex<Option<HashMap<[i32; 3], (f32, i64, i32)>>> = Mutex::new(None);

/// `SlidingDoorRenderer.renderSafe`.
fn draw(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    let state = event.state;
    if prop(host, state, "half").as_deref() == Some("upper") {
        return;
    }
    let pos = event.pos;
    let open = flag(host, state, "open");
    let visible = flag(host, state, "visible");
    let draw = &mut *event.draw;
    let time = draw.game_time();
    let (prev, value, bridge) = {
        let mut slides = SLIDES.lock().unwrap();
        let map = slides.get_or_insert_with(HashMap::new);
        let entry = map.entry(pos).or_insert((if open { 1.0 } else { 0.0 }, time, 0));
        let mut prev = entry.0;
        while entry.1 < time {
            prev = entry.0;
            let target = if open { 1.0 } else { 0.0 };
            entry.0 = if target > entry.0 { (entry.0 + 0.15).min(1.0) } else { (entry.0 - 0.15).max(0.0) };
            if entry.2 < 2 && open {
                entry.2 += 1;
            } else if entry.2 > 0 && !open && visible {
                entry.2 -= 1;
            }
            entry.1 += 1;
            if time - entry.1 > 40 {
                entry.1 = time;
            }
        }
        (prev, entry.0, entry.2)
    };
    if visible && bridge == 0 {
        return;
    }
    let value = prev + (value - prev) * draw.partial();
    let Some(id) = block_id(host, state) else {
        return;
    };
    let folds = DOORS.iter().any(|(d, f)| *f && id == format!("create:{d}"));
    let facing = facing(host, state);
    let left = left_hinge(host, state);
    let value2 = (value * 10.0).clamp(0.0, 1.0);
    let fv = facing.normal().map(|v| v as f32);
    let props = |half: &'static str| {
        [
            ("facing", facing.name()),
            ("half", half),
            ("hinge", if left { "left" } else { "right" }),
            ("open", "false"),
            ("powered", "false"),
            ("visible", "true"),
        ]
    };
    if folds {
        let models = &crate::features::shared().models;
        let path = id.trim_start_matches("create:").to_owned();
        let flip = !left;
        for left_part in [true, false] {
            let name = if left_part ^ flip { "fold_left" } else { "fold_right" };
            let Some(model) = models.get(&format!("{path}_{name}"), Dir::North) else {
                continue;
            };
            let f = if flip { -1.0 } else { 1.0 };
            draw.push();
            draw.translate([0.0, -1.0 / 512.0, 0.0]);
            draw.translate(fv.map(|v| v * value2 / 32.0));
            // `rotateCentered(horizontalAngle(facing.getClockWise()), UP)`.
            draw.rotate_about([0.0, 1.0, 0.0], horizontal_angle(cw(facing)), [0.5, 0.5, 0.5]);
            if flip {
                draw.translate([0.0, 0.0, 1.0]);
            }
            draw.rotate_about([0.0, 1.0, 0.0], 91.0 * f * value * value, [0.0; 3]);
            if !left_part {
                draw.translate([0.0, 0.0, f / 2.0]);
                draw.rotate_about([0.0, 1.0, 0.0], -181.0 * f * value * value, [0.0; 3]);
            }
            if flip {
                draw.translate([0.0, 0.0, -0.5]);
            }
            let _ = draw.terrain_model(model, mod_api::TerrainModelOptions::default());
            draw.pop();
        }
        return;
    }
    let mut movement = cw(facing);
    if left {
        movement = movement.opposite();
    }
    let mv = movement.normal().map(|v| v as f32);
    let offset = [0, 1, 2].map(|i| mv[i] * value * value * 13.0 / 16.0 + fv[i] * value2 / 32.0);
    let Some(key) = host.block_key(&id) else {
        return;
    };
    for (half, dy) in [("lower", 0.0), ("upper", 0.998_046_9)] {
        draw.push();
        draw.translate([offset[0], offset[1] + dy, offset[2]]);
        draw.block(key, &props(half));
        draw.pop();
    }
}

/// `Direction.getClockWise()` about Y: north, east, south, west.
pub fn cw(d: Dir) -> Dir {
    match d {
        Dir::North => Dir::East,
        Dir::East => Dir::South,
        Dir::South => Dir::West,
        Dir::West => Dir::North,
        other => other,
    }
}

/// `AngleHelper.horizontalAngle`: `toYRot`, negated on the x axis (south 0, west -90, north 180,
/// east 90).
fn horizontal_angle(d: Dir) -> f32 {
    match d {
        Dir::South => 0.0,
        Dir::West => -90.0,
        Dir::North => 180.0,
        Dir::East => 90.0,
        _ => 0.0,
    }
}

/// The fold partials (`AllPartialModels.FOLDING_DOORS`), drawn as they are in their files.
pub const PARTS: [crate::features::Part; 4] = [
    ("andesite_door_fold_left", "create:block/andesite_door/fold_left", Dir::North),
    ("andesite_door_fold_right", "create:block/andesite_door/fold_right", Dir::North),
    ("copper_door_fold_left", "create:block/copper_door/fold_left", Dir::North),
    ("copper_door_fold_right", "create:block/copper_door/fold_right", Dir::North),
];

/// Blocks and block entity.
pub fn register(registrar: &mut dyn mod_api::Registrar) {
    let names: Vec<&str> = DOORS.iter().map(|(d, _)| *d).collect();
    let ty = registrar.block_entity_type("sliding_door").blocks(&names).build();
    let attached = registrar.block_entity_part(&ty, DoorEntity);
    debug_assert!(attached.is_ok(), "sliding_door: {attached:?}");
    for (door, _) in DOORS {
        let key = registrar.block_key(&format!("create:{door}"));
        registrar.block_part(key, DoorBlock);
    }
}
