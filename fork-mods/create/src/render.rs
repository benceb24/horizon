//! Drawing Create's turning parts, as its `KineticBlockEntityRenderer`s do.
//!
//! Each kinetic block entity is drawn once and kept (`keep`); its turning parts are marked with
//! `spin` at the speed the server sent, so the game turns them every frame without asking the mod
//! again until the speed changes. The angle is Create's: `time * speed * 3/10 + offset` degrees
//! about the rotation axis' positive end, with cogwheels on alternate positions offset by 22.5
//! degrees so their teeth mesh (`KineticBlockEntityVisual.rotationOffset`).

use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::{
    BlockEntityDrawContext, BlockState, Compound, HostBlockStates, Identifier, ModelRef,
    StandaloneModelForm, TerrainModelOptions,
};

use crate::kinetics::geometry::{Axis, Dir};
use crate::kinetics::kinds::{Desc, Look};
use crate::kinetics::world::{SPEED, describe_state, get_f32};
use crate::processing::press;

/// The standalone models the renderers draw, by `<part>/<direction>`.
#[derive(Default)]
pub struct Models {
    refs: Mutex<HashMap<String, ModelRef>>,
}

/// The parts, each with the direction it points to in its own file.
const PARTS: [(&str, &str, Dir); 11] = [
    ("shaft_half", "create:block/shaft_half", Dir::South),
    ("crank_handle", "create:block/hand_crank/handle", Dir::North),
    (
        "press_head",
        "create:block/mechanical_press/head",
        Dir::North,
    ),
    (
        "millstone_inner",
        "create:block/millstone/inner",
        Dir::South,
    ),
    (
        "mixer_pole",
        "create:block/mechanical_mixer/pole",
        Dir::South,
    ),
    (
        "mixer_head",
        "create:block/mechanical_mixer/head",
        Dir::South,
    ),
    (
        "cog_shaftless",
        "create:block/cogwheel_shaftless",
        Dir::South,
    ),
    (
        "fan_propeller",
        "create:block/encased_fan/propeller",
        Dir::Up,
    ),
    ("belt_start", "create:block/belt/start", Dir::South),
    ("belt_middle", "create:block/belt/middle", Dir::South),
    ("belt_end", "create:block/belt/end", Dir::South),
];

/// The blockstate quarter turns (x, y) that point a model drawn towards `from` towards `to`.
fn turns(from: Dir, to: Dir) -> [u8; 3] {
    // The turns from south to each direction; from north, the horizontal ones half a turn more.
    let south = |d: Dir| -> (u8, u8) {
        match d {
            Dir::South => (0, 0),
            Dir::West => (0, 1),
            Dir::North => (0, 2),
            Dir::East => (0, 3),
            Dir::Up => (1, 0),
            Dir::Down => (3, 0),
        }
    };
    let (x, y) = match from {
        Dir::South => south(to),
        // As the blockstates turn a model drawn facing up.
        Dir::Up => match to {
            Dir::Up => (0, 0),
            Dir::Down => (2, 0),
            Dir::North => (1, 0),
            Dir::South => (1, 2),
            Dir::West => (1, 3),
            Dir::East => (1, 1),
        },
        Dir::North => match to {
            Dir::Up => (3, 0),
            Dir::Down => (1, 0),
            other => {
                let (x, y) = south(other);
                (x, (y + 2) % 4)
            }
        },
        _ => (0, 0),
    };
    [x, y, 0]
}

fn model_id(part: &str, d: Dir) -> String {
    format!("create:port/{part}/{}", d.name())
}

impl Models {
    /// The rotated forms, registered before resources load.
    pub fn forms() -> Vec<StandaloneModelForm> {
        let mut out = Vec::new();
        for (part, model, native) in PARTS {
            for d in Dir::ALL {
                out.push(StandaloneModelForm::Rotated {
                    id: model_id(part, d),
                    model: model.to_owned(),
                    turns: turns(native, d),
                    uvlock: false,
                });
            }
        }
        out
    }

    /// Resolve the baked forms after a resource load.
    pub fn resolve(&self, host: &dyn mod_api::ClientHost) {
        let assets = host.render_assets();
        let mut refs = self.refs.lock().unwrap();
        refs.clear();
        for (part, _, _) in PARTS {
            for d in Dir::ALL {
                let id = model_id(part, d);
                if let Ok(id_value) =
                    Identifier::from_parts("create", id.trim_start_matches("create:"))
                    && let Ok(model) = assets.model(&id_value)
                {
                    refs.insert(format!("{part}/{}", d.name()), model);
                }
            }
        }
    }

    fn get(&self, part: &str, d: Dir) -> Option<ModelRef> {
        self.refs
            .lock()
            .unwrap()
            .get(&format!("{part}/{}", d.name()))
            .copied()
    }
}

/// `KineticBlockEntityVisual.rotationOffset`.
pub fn rotation_offset(desc: &Desc, axis: Axis, pos: [i32; 3]) -> f32 {
    let sum: i32 = Axis::ALL
        .into_iter()
        .filter(|a| *a != axis)
        .map(|a| a.choose(pos))
        .sum();
    if sum.rem_euclid(2) == 0 {
        22.5
    } else if desc.is_large_cog() {
        11.25
    } else {
        0.0
    }
}

/// Degrees per tick at `speed` rpm (`speed * 3/10`).
pub fn degrees_per_tick(speed: f32) -> f32 {
    speed * 0.3
}

/// Draw a kinetic block entity.
pub fn draw(
    host: &dyn mod_api::ClientHost,
    models: &Models,
    pos: [i32; 3],
    state: BlockState,
    nbt: &Compound,
    draw: &mut dyn BlockEntityDrawContext,
) {
    let Some(desc) = describe_state(host, state) else {
        return;
    };
    let speed = get_f32(nbt, SPEED);
    let axis = desc.axis;
    let pivot = [0.5, 0.5, 0.5];
    let phase = rotation_offset(&desc, axis, pos);
    let states = host.block_states();
    let prop = |key: &str| {
        state
            .property(&states, key)
            .ok()
            .flatten()
            .map(str::to_owned)
    };
    match desc.look {
        Look::Whole | Look::Wheel => {
            draw.spin(axis.unit(), pivot, degrees_per_tick(speed), phase);
            let mut props: Vec<(String, String)> = Vec::new();
            for key in ["axis", "facing"] {
                if let Some(v) = prop(key) {
                    props.push((key.to_owned(), v));
                }
            }
            let borrowed: Vec<(&str, &str)> = props
                .iter()
                .map(|(a, b)| (a.as_str(), b.as_str()))
                .collect();
            draw.block(state.block(), &borrowed);
            draw.still();
        }
        Look::ShaftHalves => {
            for d in Dir::ALL {
                if !desc.has_shaft(d) {
                    continue;
                }
                if let Some(model) = models.get("shaft_half", d) {
                    draw.spin(axis.unit(), pivot, degrees_per_tick(speed), phase);
                    let _ = draw.terrain_model(model, TerrainModelOptions::default());
                    draw.still();
                }
            }
        }
        Look::ShaftFacing => {
            if let Some(d) = Dir::ALL.into_iter().find(|d| desc.has_shaft(*d))
                && let Some(model) = models.get("shaft_half", d)
            {
                draw.spin(axis.unit(), pivot, degrees_per_tick(speed), phase);
                let _ = draw.terrain_model(model, TerrainModelOptions::default());
                draw.still();
            }
        }
        Look::Crank => {
            // The base stays; the handle turns.
            let facing = prop("facing")
                .and_then(|f| Dir::parse(&f))
                .unwrap_or(Dir::Up);
            draw.block(state.block(), &[("facing", facing.name())]);
            if let Some(model) = models.get("crank_handle", facing) {
                draw.spin(axis.unit(), pivot, degrees_per_tick(speed), phase);
                let _ = draw.terrain_model(model, TerrainModelOptions::default());
                draw.still();
            }
        }
        Look::Press => {
            // The shaft turns along the press' facing axis.
            if let Some(shaft) = host.block_state_id(&format!("create:shaft[axis={}]", axis.name()))
            {
                draw.spin(axis.unit(), pivot, degrees_per_tick(speed), phase);
                draw.block(shaft.block(), &[("axis", axis.name())]);
                draw.still();
            }
            let facing = prop("facing")
                .and_then(|f| Dir::parse(&f))
                .unwrap_or(Dir::North);
            let running = crate::kinetics::world::get_bool(nbt, press::RUNNING);
            let offset = if running {
                let start = match nbt.get(&press::START.into()) {
                    Some(mod_api::Tag::Long(v)) => *v,
                    _ => 0,
                };
                let rate = crate::kinetics::world::get_i32(nbt, press::RATE) as f32;
                let ticks = ((draw.game_time() - start) as f32 + draw.partial()) * rate;
                press::head_offset(ticks.min(press::CYCLE as f32))
                    * press::Mode::from(crate::kinetics::world::get_i32(nbt, press::MODE)).reach()
            } else {
                0.0
            };
            if let Some(model) = models.get("press_head", facing) {
                draw.push();
                draw.translate([0.0, -offset, 0.0]);
                let _ = draw.terrain_model(model, TerrainModelOptions::default());
                draw.pop();
            }
            if running {
                // The head moves every frame while the press runs: nothing to keep.
                return;
            }
        }
        Look::Millstone => {
            if let Some(model) = models.get("millstone_inner", Dir::South) {
                draw.spin(axis.unit(), pivot, degrees_per_tick(speed), phase);
                let _ = draw.terrain_model(model, TerrainModelOptions::default());
                draw.still();
            }
        }
        Look::Mixer => {
            if let Some(cog) = models.get("cog_shaftless", Dir::South) {
                draw.spin(axis.unit(), pivot, degrees_per_tick(speed), phase);
                let _ = draw.terrain_model(cog, TerrainModelOptions::default());
                draw.still();
            }
            use crate::processing::mixer;
            let running = crate::kinetics::world::get_bool(nbt, mixer::RUNNING);
            let long = |k: &str| match nbt.get(&k.into()) {
                Some(mod_api::Tag::Long(v)) => *v,
                _ => 0,
            };
            let ticks = if running {
                let resume = long(mixer::RESUME);
                if resume == 0 {
                    ((draw.game_time() - long(mixer::START)) as f32 + draw.partial()).min(20.0)
                } else {
                    (21.0 + (draw.game_time() - resume) as f32 + draw.partial()).min(40.0)
                }
            } else {
                0.0
            };
            let offset = mixer::head_offset(running, ticks);
            // The whisk turns twice as fast at the bottom (`getRenderedHeadRotationSpeed`).
            let head_speed = if !running {
                speed / 2.0
            } else if (15.0..=20.0).contains(&ticks) {
                speed * 2.0
            } else {
                speed
            };
            draw.push();
            draw.translate([0.0, -offset, 0.0]);
            if let Some(pole) = models.get("mixer_pole", Dir::South) {
                let _ = draw.terrain_model(pole, TerrainModelOptions::default());
            }
            if let Some(head) = models.get("mixer_head", Dir::South) {
                draw.spin(
                    axis.unit(),
                    [0.5, 0.5 - offset, 0.5],
                    degrees_per_tick(head_speed),
                    0.0,
                );
                let _ = draw.terrain_model(head, TerrainModelOptions::default());
                draw.still();
            }
            draw.pop();
            if running {
                return;
            }
        }
        Look::Fan => {
            let facing = prop("facing")
                .and_then(|f| Dir::parse(&f))
                .unwrap_or(Dir::Up);
            if let Some(model) = models.get("fan_propeller", facing) {
                draw.spin(axis.unit(), pivot, degrees_per_tick(speed), phase);
                let _ = draw.terrain_model(model, TerrainModelOptions::default());
                draw.still();
            }
            if let Some(model) = models.get("shaft_half", facing.opposite()) {
                draw.spin(axis.unit(), pivot, degrees_per_tick(speed), phase);
                let _ = draw.terrain_model(model, TerrainModelOptions::default());
                draw.still();
            }
        }
        Look::Belt => {
            let facing = prop("facing")
                .and_then(|f| Dir::parse(&f))
                .unwrap_or(Dir::North);
            let part = prop("part").unwrap_or_default();
            let model = match part.as_str() {
                "start" => "belt_start",
                "end" => "belt_end",
                _ => "belt_middle",
            };
            if let Some(m) = models.get(model, facing) {
                let _ = draw.terrain_model(m, TerrainModelOptions::default());
            }
            if part != "middle"
                && let Some(shaft) =
                    host.block_state_id(&format!("create:shaft[axis={}]", axis.name()))
            {
                draw.spin(axis.unit(), pivot, degrees_per_tick(speed), phase);
                draw.block(shaft.block(), &[("axis", axis.name())]);
                draw.still();
            }
        }
        Look::None => {}
    }
    draw.keep();
}

/// The basin's items lying inside it (`BasinRenderer`).
pub fn draw_basin(
    host: &dyn mod_api::ClientHost,
    nbt: &Compound,
    draw: &mut dyn BlockEntityDrawContext,
) {
    let stacks = crate::processing::items::read_display(host, nbt);
    for (n, stack) in stacks.iter().flatten().enumerate() {
        let a = n as f32 * 2.4;
        let r = if n == 0 { 0.0 } else { 0.25 };
        draw.push();
        draw.translate([0.5 + r * a.cos(), 0.25 + 0.04 * n as f32, 0.5 + r * a.sin()]);
        draw.rotate_about([0.0, 1.0, 0.0], n as f32 * 47.0, [0.0, 0.0, 0.0]);
        draw.rotate_about([1.0, 0.0, 0.0], 90.0, [0.0, 0.0, 0.0]);
        draw.scale([0.5, 0.5, 0.5]);
        draw.item(stack, mod_api::ItemDisplayContext::Fixed, None, n as i32);
        draw.pop();
    }
    draw.keep();
}

/// The depot's held stack lying on top, and its outputs beside it (`DepotRenderer`).
pub fn draw_depot(
    host: &dyn mod_api::ClientHost,
    nbt: &Compound,
    draw: &mut dyn BlockEntityDrawContext,
) {
    let stacks = crate::processing::items::read_display(host, nbt);
    for (i, stack) in stacks.iter().enumerate() {
        let Some(stack) = stack else { continue };
        // The held stack in the middle; outputs in a ring.
        let (x, z) = if i == 0 {
            (0.5, 0.5)
        } else {
            let a = (i as f32 - 1.0) / 8.0 * std::f32::consts::TAU;
            (0.5 + 0.3 * a.cos(), 0.5 + 0.3 * a.sin())
        };
        draw.push();
        draw.translate([x, 13.0 / 16.0 + 0.01 * i as f32, z]);
        draw.rotate_about([1.0, 0.0, 0.0], 90.0, [0.0, 0.0, 0.0]);
        draw.scale([0.5, 0.5, 0.5]);
        draw.item(stack, mod_api::ItemDisplayContext::Fixed, None, i as i32);
        draw.pop();
    }
    draw.keep();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turns_point_south_models_like_blockstates() {
        assert_eq!(turns(Dir::South, Dir::South), [0, 0, 0]);
        assert_eq!(turns(Dir::South, Dir::North), [0, 2, 0]);
        assert_eq!(turns(Dir::North, Dir::East), [0, 1, 0]);
        assert_eq!(turns(Dir::North, Dir::Up), [3, 0, 0]);
    }

    #[test]
    fn cogwheels_alternate_their_offset() {
        let desc = crate::kinetics::kinds::describe("cogwheel", &|k: &str| {
            (k == "axis").then(|| "y".to_owned())
        })
        .unwrap();
        assert_eq!(rotation_offset(&desc, Axis::Y, [0, 5, 0]), 22.5);
        assert_eq!(rotation_offset(&desc, Axis::Y, [1, 5, 0]), 0.0);
    }
}
