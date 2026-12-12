//! The flywheel (`kinetics/flywheel`): a kinetic block on its axis with a shaft through both ends
//! and no stress of its own; its renderer turns the wheel (the block's own model,
//! `ENTITYBLOCK_ANIMATED`) and a shaft through it (`FlywheelRenderer.getRenderedBlockState`).
//!
//! Create eases the wheel's drawn speed towards the network's (`visualSpeed`, chased at 1/64 a
//! tick); here it turns at the network's speed.

use mod_api::{BlockEntitySubmitEvent, ClientHost, TerrainModelOptions};

use crate::kinetics::geometry::{Axis, Dir};
use crate::kinetics::kinds::{Desc, Look, both};
use crate::kinetics::world::{SPEED, get_f32};
use crate::render::{degrees_per_tick, rotation_offset};

/// `FlywheelBlock`: `RotatedPillarKineticBlock`, shafts on both ends of its axis.
pub fn describe(prop: &dyn Fn(&str) -> Option<String>) -> Option<Desc> {
    let a = Axis::parse(&prop("axis")?)?;
    Some(Desc { look: Look::Whole, ..Desc::new(a, both(a)) })
}

/// The shaft through the wheel (`shaft(axis)`), turning with the network.
pub fn draw(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    let Some(desc) = crate::kinetics::world::describe_state(host, event.state) else { return };
    let speed = get_f32(&event.entity.nbt, SPEED);
    shaft_halves(event, &desc, |_| speed);
}

/// A shaft half on each face of `desc` with a shaft, each turning at `speed_of(face)`.
pub fn shaft_halves(event: &mut BlockEntitySubmitEvent<'_>, desc: &Desc, speed_of: impl Fn(Dir) -> f32) {
    let models = &crate::features::shared().models;
    let draw = &mut *event.draw;
    for d in Dir::ALL.into_iter().filter(|d| desc.has_shaft(*d)) {
        if let Some(model) = models.get("shaft_half", d) {
            let phase = rotation_offset(desc, d.axis(), event.pos);
            draw.spin(d.axis().unit(), [0.5, 0.5, 0.5], degrees_per_tick(speed_of(d)), phase);
            let _ = draw.terrain_model(model, TerrainModelOptions::default());
            draw.still();
        }
    }
}
