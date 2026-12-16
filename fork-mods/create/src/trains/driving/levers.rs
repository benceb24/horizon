//! The controls on a carriage (`ControlsMovementBehaviour`, `ControlsRenderer`): carried, the block
//! is open (`ControlsBlock.updateShape` in a `ContraptionWorld` sets `OPEN`) and draws a cover and
//! two levers. While the player drives with them the levers come up (`equipAnimation`), the left
//! one leans with the speed and the right one with the steering keys.
//!
//! Create's controls have no block entity; the port gives them one (`train_controls`) only to draw
//! them on a carriage. In the world it draws nothing: the block model is the whole block.

use std::collections::BTreeMap;
use std::sync::Mutex;

use mod_api::{
    BlockEntityPart, BlockEntitySubmitEvent, BlockPart, ClientHost, MovingStructureId, Registrar, ServerHost,
    TerrainModelOptions,
};

use super::controls;
use crate::features::Part;
use crate::kinetics::geometry::Dir;

pub const PARTS: &[Part] = &[
    ("train_controls_cover", "create:block/controls/train/cover", Dir::North),
    ("train_controls_lever", "create:block/controls/train/lever", Dir::North),
];

const X: [f32; 3] = [1.0, 0.0, 0.0];
const Y: [f32; 3] = [0.0, 1.0, 0.0];
const CENTRE: [f32; 3] = [0.5, 0.5, 0.5];

pub fn register(registrar: &mut dyn Registrar) {
    let ty = registrar.block_entity_type("train_controls").blocks(&["controls"]).build();
    let attached = registrar.block_entity_part(&ty, ControlsEntity);
    debug_assert!(attached.is_ok(), "the controls part attaches once: {attached:?}");
}

/// Carried controls open (`OPEN` true on the carriage), and closed again before the train is
/// taken apart, as Create's `updateShape` makes them in and out of a `ContraptionWorld`.
pub fn set_open(host: &mut dyn ServerHost, sid: MovingStructureId, open: bool) {
    let Some(blocks) = host.structure_blocks(sid) else { return };
    for b in blocks {
        let Some(text) = host.block_state_string(b.state) else { continue };
        if text.split('[').next() != Some(controls::CONTROLS) {
            continue;
        }
        let (from, to) = if open { ("open=false", "open=true") } else { ("open=true", "open=false") };
        if !text.contains(from) {
            continue;
        }
        let Some(state) = host.block_state_id(&text.replace(from, to)) else { continue };
        let _ = host.set_structure_block(sid, &mod_api::CarriedBlock::new(b.pos, state, b.nbt.clone()));
    }
}

/// `LerpedFloat.linear()` with `Chaser.EXP`: value and the value a tick before.
#[derive(Clone, Copy, Default)]
struct Chased {
    value: f32,
    prev: f32,
    target: f32,
    speed: f32,
}

impl Chased {
    fn chase(&mut self, target: f32, speed: f32) {
        self.target = target;
        self.speed = speed;
    }

    /// `tickChaser`: EXP moves `speed` of the way, and lands once within 1/1000.
    fn tick(&mut self) {
        self.prev = self.value;
        let diff = self.target - self.value;
        let step = diff * self.speed;
        self.value = if diff.abs() < 1.0e-3 || step.abs() >= diff.abs() { self.target } else { self.value + step };
    }

    fn get(&self, partial: f32) -> f32 {
        self.prev + (self.value - self.prev) * partial
    }
}

/// `LeverAngles`: steering, speed, equip.
#[derive(Clone, Copy, Default)]
struct Angles {
    steering: Chased,
    speed: Chased,
    equip: Chased,
}

/// By carriage and controls position.
static ANGLES: Mutex<BTreeMap<(u64, [i32; 3]), Angles>> = Mutex::new(BTreeMap::new());

/// `ControlsMovementBehaviour.tick` and the chases of `renderInContraption`, once a client tick.
pub fn client_tick(host: &dyn ClientHost) {
    let driving = super::client::driving();
    let mut angles = ANGLES.lock().unwrap();
    let mut seen = Vec::new();
    for s in host.client_structures() {
        let list = controls::controls_of(&s.data);
        if list.is_empty() {
            continue;
        }
        let back = controls::assembly_direction(&s.data);
        for (local, facing) in list {
            let key = (s.id.raw(), local);
            seen.push(key);
            let a = angles.entry(key).or_default();
            match &driving {
                Some(d) if d.structure == s.id.raw() && d.local == local => {
                    a.equip.chase(1.0, 0.2);
                    let steer = i32::from(d.pressed.contains(&3)) - i32::from(d.pressed.contains(&2));
                    a.steering.chase(steer as f32, 0.2);
                    let inverted = facing != back;
                    let f = if (d.speed < 0.0) ^ inverted { -1.0 } else { 1.0 };
                    a.speed.chase(d.speed.abs().min(0.5) as f32 * f, 0.2);
                }
                _ => {
                    a.equip.chase(0.0, 0.2);
                    // `chase(0, 0, EXP)`: the levers stay where they were.
                    a.steering.chase(0.0, 0.0);
                    a.speed.chase(0.0, 0.0);
                }
            }
            a.steering.tick();
            a.speed.tick();
            a.equip.tick();
        }
    }
    angles.retain(|k, _| seen.contains(k));
}

/// `AngleHelper.horizontalAngle`.
fn horizontal_angle(d: Dir) -> f32 {
    match d {
        Dir::South => 0.0,
        Dir::West => -90.0,
        Dir::North => 180.0,
        Dir::East => -270.0,
        _ => 0.0,
    }
}

fn model(draw: &mut dyn mod_api::BlockEntityDrawContext, name: &str) {
    if let Some(m) = crate::features::shared().models.get(name, Dir::North) {
        let _ = draw.terrain_model(m, TerrainModelOptions::default());
    }
}

/// `ControlsRenderer.render`: the cover, then the two levers (speed, steering).
fn draw(draw: &mut dyn mod_api::BlockEntityDrawContext, facing: Dir, equip: f32, first: f32, second: f32) {
    let h = 180.0 + horizontal_angle(facing);
    draw.push();
    draw.rotate_about(Y, h, CENTRE);
    model(draw, "train_controls_cover");
    draw.pop();
    let y_offset = -0.15 + (0.05 + 0.15) * equip * equip;
    for is_first in [true, false] {
        let v = if is_first { first * 70.0 - 25.0 } else { second * 15.0 }.clamp(-45.0, 45.0);
        draw.push();
        draw.translate(CENTRE);
        draw.rotate_about(Y, h, [0.0; 3]);
        draw.translate([0.0, 0.25, 0.25]);
        draw.rotate_about(X, v - 45.0, [0.0; 3]);
        draw.translate([0.0, y_offset, 0.0]);
        draw.rotate_about(X, 45.0, [0.0; 3]);
        draw.translate([-0.5, -0.5, -0.5]);
        draw.translate([if is_first { 0.0 } else { 0.375 }, -0.375, -0.1875]);
        model(draw, "train_controls_lever");
        draw.pop();
    }
}

pub struct ControlsEntity;

#[mod_api::horizon_part]
impl BlockPart for ControlsEntity {}

#[mod_api::horizon_part]
impl BlockEntityPart for ControlsEntity {
    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let Some(structure) = crate::contraptions::carried_by(&event.entity.nbt) else { return };
        let Some(info) = host.client_structures().into_iter().find(|s| s.id.raw() == structure) else { return };
        // The event's position is where the block was assembled; the controls list is by local position.
        let local = [0, 1, 2].map(|i| event.pos[i] - info.origin[i]);
        let Some((_, facing)) = controls::controls_of(&info.data).into_iter().find(|(p, _)| *p == local) else {
            return;
        };
        let partial = event.draw.partial();
        let a = ANGLES.lock().unwrap().get(&(structure, local)).copied().unwrap_or_default();
        draw(event.draw, facing, a.equip.get(partial), a.speed.get(partial), a.steering.get(partial));
    }
}
