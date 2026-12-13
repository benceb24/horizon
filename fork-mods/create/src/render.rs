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
    StandaloneModelForm, TerrainModelOptions, TerrainUvShift,
};

use crate::kinetics::geometry::{Axis, Dir};
use crate::kinetics::kinds::{Desc, Look};
use crate::kinetics::world::{SOURCE, SPEED, describe_state, get_f32};
use crate::processing::press;

/// The standalone models the renderers draw, by `<part>/<direction>`.
#[derive(Default)]
pub struct Models {
    refs: Mutex<HashMap<String, ModelRef>>,
}

/// The parts, each with the direction it points to in its own file: Create's `partialFacing`
/// draws a part pointing south, `partialFacingVertical` one pointing up.
const PARTS: [(&str, &str, Dir); 57] = [
    ("boiler_gauge", "create:block/steam_engine/gauge", Dir::East),
    ("boiler_dial", "create:block/steam_engine/gauge_dial", Dir::East),
    ("steam_piston", "create:block/steam_engine/piston", Dir::Up),
    ("steam_linkage", "create:block/steam_engine/linkage", Dir::Up),
    ("steam_connector", "create:block/steam_engine/shaft_connector", Dir::Up),
    ("hose_coil", "create:block/hose_pulley/hose_coil", Dir::East),
    ("hose", "create:block/hose_pulley/rope", Dir::Up),
    ("hose_half", "create:block/hose_pulley/rope_half", Dir::Up),
    ("hose_end", "create:block/hose_pulley/pulley_magnet", Dir::Up),
    ("hose_end_half", "create:block/hose_pulley/rope_half_magnet", Dir::Up),
    ("saw_h_active", "create:block/mechanical_saw/blade_horizontal_active", Dir::South),
    ("saw_h_reversed", "create:block/mechanical_saw/blade_horizontal_reversed", Dir::South),
    ("saw_h_inactive", "create:block/mechanical_saw/blade_horizontal_inactive", Dir::South),
    ("saw_v_active", "create:block/mechanical_saw/blade_vertical_active", Dir::South),
    ("saw_v_reversed", "create:block/mechanical_saw/blade_vertical_reversed", Dir::South),
    ("saw_v_inactive", "create:block/mechanical_saw/blade_vertical_inactive", Dir::South),
    // `PumpRenderer`: `partialFacing` of a cog whose axis runs south.
    ("pump_cog", "create:block/mechanical_pump/cog", Dir::South),
    ("valve_pointer", "create:block/fluid_valve/pointer", Dir::Up),
    (
        "blaze_inert",
        "create:block/blaze_burner/blaze/inert",
        Dir::Up,
    ),
    (
        "blaze_idle",
        "create:block/blaze_burner/blaze/idle",
        Dir::Up,
    ),
    (
        "blaze_active",
        "create:block/blaze_burner/blaze/active",
        Dir::Up,
    ),
    (
        "blaze_super",
        "create:block/blaze_burner/blaze/super",
        Dir::Up,
    ),
    (
        "blaze_super_active",
        "create:block/blaze_burner/blaze/super_active",
        Dir::Up,
    ),
    (
        "blaze_rods_small",
        "create:block/blaze_burner/rods_small",
        Dir::Up,
    ),
    (
        "blaze_rods_large",
        "create:block/blaze_burner/rods_large",
        Dir::Up,
    ),
    (
        "blaze_super_rods_small",
        "create:block/blaze_burner/superheated_rods_small",
        Dir::Up,
    ),
    (
        "blaze_super_rods_large",
        "create:block/blaze_burner/superheated_rods_large",
        Dir::Up,
    ),
    ("blaze_flame", "create:block/blaze_burner/flame", Dir::Up),
    ("shaft_half", "create:block/shaft_half", Dir::South),
    // `SpeedControllerRenderer`: the bracket under the large cogwheel above, in its own file
    // as for a controller along z.
    (
        "speed_bracket",
        "create:block/rotation_speed_controller/bracket",
        Dir::South,
    ),
    ("crank_handle", "create:block/hand_crank/handle", Dir::South),
    (
        "press_head",
        "create:block/mechanical_press/head",
        Dir::South,
    ),
    ("millstone_inner", "create:block/millstone/inner", Dir::Up),
    ("mixer_pole", "create:block/mechanical_mixer/pole", Dir::Up),
    ("mixer_head", "create:block/mechanical_mixer/head", Dir::Up),
    ("cog_shaftless", "create:block/cogwheel_shaftless", Dir::Up),
    (
        "large_cog_shaftless",
        "create:block/large_cogwheel_shaftless",
        Dir::Up,
    ),
    (
        "fan_propeller",
        "create:block/encased_fan/propeller",
        Dir::South,
    ),
    ("belt_start", "create:block/belt/start", Dir::South),
    ("belt_middle", "create:block/belt/middle", Dir::South),
    ("belt_end", "create:block/belt/end", Dir::South),
    (
        "belt_start_bottom",
        "create:block/belt/start_bottom",
        Dir::South,
    ),
    (
        "belt_middle_bottom",
        "create:block/belt/middle_bottom",
        Dir::South,
    ),
    (
        "belt_end_bottom",
        "create:block/belt/end_bottom",
        Dir::South,
    ),
    ("belt_pulley", "create:block/belt_pulley", Dir::Up),
    ("bearing_top", "create:block/bearing/top", Dir::Up),
    ("bearing_top_wooden", "create:block/bearing/top_wooden", Dir::Up),
    ("gantry_cogs", "create:block/gantry_carriage/wheels", Dir::Up),
    ("psi_middle", "create:block/portable_storage_interface/block_middle", Dir::Up),
    ("psi_middle_powered", "create:block/portable_storage_interface/block_middle_powered", Dir::Up),
    ("psi_top", "create:block/portable_storage_interface/block_top", Dir::Up),
    // Create's head model points south (`partialFacing`: `horizontalAngle` 0).
    ("drill_head", "create:block/mechanical_drill/head", Dir::South),
    // `HarvesterRenderer.transform` turns the blade by `horizontalAngle`: it is drawn south.
    ("harvester_blade", "create:block/mechanical_harvester/blade", Dir::South),
    (
        "belt_diagonal_start",
        "create:block/belt/diagonal_start",
        Dir::South,
    ),
    (
        "belt_diagonal_middle",
        "create:block/belt/diagonal_middle",
        Dir::South,
    ),
    (
        "belt_diagonal_end",
        "create:block/belt/diagonal_end",
        Dir::South,
    ),
    (
        "water_wheel",
        "create:block/water_wheel/wheel_spruce",
        Dir::Up,
    ),
];

/// The large water wheel's models, drawn as `partialFacingVertical` towards its axis' positive end.
const LARGE_WHEELS: [(&str, &str); 2] = [
    (
        "large_water_wheel",
        "create:block/large_water_wheel/block_spruce",
    ),
    (
        "large_water_wheel_extension",
        "create:block/large_water_wheel/block_extension_spruce",
    ),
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
        let large = LARGE_WHEELS.map(|(part, model)| (part, model, Dir::Up));
        let logistics = crate::render_logistics::PARTS.map(|(part, model)| (part, model, Dir::Up));
        let features = crate::features::parts();
        for (part, model, native) in PARTS.into_iter().chain(large).chain(logistics).chain(features) {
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
        let large = LARGE_WHEELS.map(|(part, model)| (part, model, Dir::Up));
        let logistics = crate::render_logistics::PARTS.map(|(part, model)| (part, model, Dir::Up));
        let features = crate::features::parts();
        for (part, _, _) in PARTS.into_iter().chain(large).chain(logistics).chain(features) {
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

    pub(crate) fn get(&self, part: &str, d: Dir) -> Option<ModelRef> {
        self.refs
            .lock()
            .unwrap()
            .get(&format!("{part}/{}", d.name()))
            .copied()
    }
}

/// `SpeedControllerRenderer`: a large cogwheel across the controller right above it
/// (`hasBracket`) sits in a bracket, turned half a turn for a controller along x and a quarter
/// along z, lit by the light above.
fn speed_controller_bracket(
    host: &dyn mod_api::ClientHost,
    models: &Models,
    pos: [i32; 3],
    axis: Axis,
    draw: &mut dyn BlockEntityDrawContext,
) {
    let above = [pos[0], pos[1] + 1, pos[2]];
    let Some(level) = host.level(host.dimension()) else {
        return;
    };
    let cog = level
        .block_state(host, above)
        .and_then(|s| describe_state(host, s))
        .filter(|d| d.is_large_cog() && d.axis != Axis::Y && d.axis != axis);
    if cog.is_none() {
        return;
    }
    let towards = if axis == Axis::X {
        Dir::North
    } else {
        Dir::East
    };
    let Some(model) = models.get("speed_bracket", towards) else {
        return;
    };
    crate::render_logistics::front_light(host, pos, Dir::Up, draw);
    draw.push();
    draw.translate([0.0, 1.0, 0.0]);
    let _ = draw.terrain_model(model, TerrainModelOptions::default());
    draw.pop();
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

/// `EncasedFanRenderer`: the propeller turns at five times the speed, between 80 and 1280.
pub fn propeller_degrees_per_tick(speed: f32) -> f32 {
    let s = speed * 5.0;
    let s = if s > 0.0 {
        s.clamp(80.0, 1280.0)
    } else if s < 0.0 {
        s.clamp(-1280.0, -80.0)
    } else {
        0.0
    };
    degrees_per_tick(s)
}

/// The angle in degrees `rotation` (x, y, z, w) turns about the unit `axis`, counterclockwise seen
/// from its positive end, for a turn about that axis.
pub fn axis_angle(rotation: [f64; 4], axis: [f32; 3]) -> f32 {
    let along = rotation[0] * axis[0] as f64 + rotation[1] * axis[1] as f64 + rotation[2] * axis[2] as f64;
    (2.0 * along.atan2(rotation[3])).to_degrees() as f32
}

/// Degrees per tick at `speed` rpm (`speed * 3/10`).
pub fn degrees_per_tick(speed: f32) -> f32 {
    speed * 0.3
}

/// Draw a kinetic block entity.
/// `BeltRenderer`'s scroll of a belt part's sprite, in units of the `_scroll` sprite's height:
/// `speed * renderTick * axisDirection / 504` (half a turn further on the bottom), its fraction
/// times the sprite's height times 0.5 (0.375 on a slope). `time` is the animation clock in ticks.
pub fn belt_scroll(
    speed: f32,
    time: f64,
    facing: Dir,
    slope: crate::logistics::belt::Slope,
    bottom: bool,
) -> f32 {
    use crate::logistics::belt::Slope;
    let diagonal = slope.diagonal();
    let downward = slope == Slope::Downward;
    let sideways = slope == Slope::Sideways;
    let along_x = facing.axis() == Axis::X;
    let step = if facing.positive() { 1.0 } else { -1.0 };
    let time = time as f32 * step;
    let mut speed = speed;
    if diagonal && (downward ^ along_x) || !sideways && !diagonal && along_x || sideways && !facing.positive() {
        speed = -speed;
    }
    let mult = if diagonal { 0.375 } else { 0.5 };
    let mut scroll = (speed * time) as f64 / 504.0 + if bottom { 0.5 } else { 0.0 };
    scroll -= scroll.floor();
    (scroll * mult) as f32
}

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
    let spin_kinetic = |draw: &mut dyn BlockEntityDrawContext| {
        draw.spin(axis.unit(), pivot, degrees_per_tick(speed), phase);
    };
    if desc.controller {
        speed_controller_bracket(host, models, pos, axis, draw);
    }
    match desc.look {
        Look::Wheel => {
            // `WaterWheelRenderer`: the wheel model (the small one's block model is its static
            // frame), turned to face the facing or the axis' positive end.
            let (part, towards) = if prop("facing").is_some() {
                let facing = prop("facing")
                    .and_then(|f| Dir::parse(&f))
                    .unwrap_or(Dir::Up);
                ("water_wheel", facing)
            } else {
                let part = if prop("extension").as_deref() == Some("true") {
                    "large_water_wheel_extension"
                } else {
                    "large_water_wheel"
                };
                (part, Dir::of(axis, true))
            };
            if let Some(model) = models.get(part, towards) {
                spin_kinetic(draw);
                let _ = draw.terrain_model(model, TerrainModelOptions::default());
                draw.still();
            }
        }
        Look::EncasedCog => {
            let part = if desc.is_large_cog() {
                "large_cog_shaftless"
            } else {
                "cog_shaftless"
            };
            if let Some(model) = models.get(part, Dir::of(axis, true)) {
                spin_kinetic(draw);
                let _ = draw.terrain_model(model, TerrainModelOptions::default());
                draw.still();
            }
            for d in Dir::ALL.into_iter().filter(|d| desc.has_shaft(*d)) {
                if let Some(model) = models.get("shaft_half", d) {
                    spin_kinetic(draw);
                    let _ = draw.terrain_model(model, TerrainModelOptions::default());
                    draw.still();
                }
            }
        }
        Look::Whole => {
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
            // `GearboxRenderer` / `SplitShaftRenderer`: each half turns about its own face's
            // axis, by the face's modifier from the side the rotation comes in through, with
            // that axis' offset.
            let entry = usize::try_from(crate::kinetics::world::get_i32(nbt, SOURCE))
                .ok()
                .and_then(|i| Dir::ALL.get(i).copied())
                .filter(|_| speed != 0.0);
            for d in Dir::ALL {
                if !desc.has_shaft(d) {
                    continue;
                }
                if let Some(model) = models.get("shaft_half", d) {
                    let m = crate::kinetics::network::axis_modifier(&desc, entry, d);
                    let face_phase = rotation_offset(&desc, d.axis(), pos);
                    draw.spin(
                        d.axis().unit(),
                        pivot,
                        degrees_per_tick(speed * m),
                        face_phase,
                    );
                    let _ = draw.terrain_model(model, TerrainModelOptions::default());
                    draw.still();
                }
            }
            if state_is(host, state, "create:fluid_valve")
                && let Some(facing) = prop("facing").and_then(|f| Dir::parse(&f))
            {
                draw_valve_pointer(models, facing, axis, nbt, draw);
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
            // `HandCrankRenderer`: the block model (its shaft) turns with the network, the
            // handle (`getRenderedHandle`, facing away) by its own angle, with no offset.
            let facing = prop("facing")
                .and_then(|f| Dir::parse(&f))
                .unwrap_or(Dir::Up);
            spin_kinetic(draw);
            draw.block(state.block(), &[("facing", facing.name())]);
            draw.still();
            if let Some(model) = models.get("crank_handle", facing.opposite()) {
                draw.spin(axis.unit(), pivot, degrees_per_tick(speed), 0.0);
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
            if let Some(model) = models.get("millstone_inner", Dir::Up) {
                draw.spin(axis.unit(), pivot, degrees_per_tick(speed), phase);
                let _ = draw.terrain_model(model, TerrainModelOptions::default());
                draw.still();
            }
        }
        Look::Mixer => {
            if let Some(cog) = models.get("cog_shaftless", Dir::Up) {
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
            if let Some(pole) = models.get("mixer_pole", Dir::Up) {
                let _ = draw.terrain_model(pole, TerrainModelOptions::default());
            }
            if let Some(head) = models.get("mixer_head", Dir::Up) {
                // `MechanicalMixerRenderer`: `time * speed * 6 / 10` degrees, about up.
                draw.spin(
                    axis.unit(),
                    [0.5, 0.5 - offset, 0.5],
                    degrees_per_tick(head_speed) * 2.0,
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
        Look::Pump => {
            let facing = prop("facing")
                .and_then(|f| Dir::parse(&f))
                .unwrap_or(Dir::Up);
            if let Some(model) = models.get("pump_cog", facing) {
                spin_kinetic(draw);
                let _ = draw.terrain_model(model, TerrainModelOptions::default());
                draw.still();
            }
        }
        Look::Fan => {
            let facing = prop("facing")
                .and_then(|f| Dir::parse(&f))
                .unwrap_or(Dir::Up);
            if let Some(model) = models.get("fan_propeller", facing.opposite()) {
                draw.spin(axis.unit(), pivot, propeller_degrees_per_tick(speed), 0.0);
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
            use crate::logistics::belt::{Line, Slope};
            let facing = prop("facing")
                .and_then(|f| Dir::parse(&f))
                .unwrap_or(Dir::North);
            let slope = Slope::parse(&prop("slope").unwrap_or_default());
            let part = prop("part").unwrap_or_default();
            let diagonal = slope.diagonal();
            let (mut start, mut end) = (part == "start", part == "end");
            // `BeltRenderer`: drawn facing south, then turned to the belt's facing and slope.
            if slope == Slope::Downward || slope == Slope::Vertical && facing.positive() {
                std::mem::swap(&mut start, &mut end);
            }
            let horizontal_angle = match facing {
                Dir::South => 0.0,
                Dir::North => 180.0,
                Dir::West => -90.0,
                Dir::East => 90.0,
                _ => 0.0,
            };
            let c = [0.5f32; 3];
            draw.push();
            draw.rotate_about(
                [0.0, 1.0, 0.0],
                horizontal_angle
                    + if slope == Slope::Upward { 180.0 } else { 0.0 }
                    + if slope == Slope::Sideways { 270.0 } else { 0.0 },
                c,
            );
            if slope == Slope::Sideways {
                draw.rotate_about([0.0, 0.0, 1.0], 90.0, c);
            }
            // `BeltRenderer`: `rotateXDegrees(!diagonal && slope != HORIZONTAL ? 90 : 0)`, after the
            // sideways belt's quarter turn about Z.
            if matches!(slope, Slope::Vertical | Slope::Sideways) {
                draw.rotate_about([1.0, 0.0, 0.0], 90.0, c);
            }
            let base = if start {
                "start"
            } else if end {
                "end"
            } else {
                "middle"
            };
            let names: Vec<String> = if diagonal {
                vec![format!("belt_diagonal_{base}")]
            } else {
                vec![format!("belt_{base}"), format!("belt_{base}_bottom")]
            };
            // `BeltRenderer`: a moving belt's surface scrolls (`shiftUVScrolling` onto the
            // `_scroll` sprite, twice the height of the belt's own).
            let scrolling = speed != 0.0;
            let time = draw.animation_time();
            for (i, m) in names.iter().enumerate() {
                let Some(model) = models.get(m, Dir::South) else {
                    continue;
                };
                let bottom = i == 1;
                if !scrolling {
                    let _ = draw.terrain_model(model, TerrainModelOptions::default());
                    continue;
                }
                let (source, target) = if diagonal {
                    ("create:block/belt_diagonal", "create:block/belt_diagonal_scroll")
                } else if bottom {
                    ("create:block/belt_offset", "create:block/belt_scroll")
                } else {
                    ("create:block/belt", "create:block/belt_scroll")
                };
                let offset = belt_scroll(speed, time, facing, slope, bottom);
                let options = TerrainModelOptions::default()
                    .with_uv_shift(TerrainUvShift::new(source, target, [1.0, 0.5], [0.0, offset]));
                let _ = draw.terrain_model(model, options);
            }
            draw.pop();
            if prop("casing").as_deref() == Some("true") {
                let props: Vec<(&str, String)> = ["casing", "facing", "part", "slope", "waterlogged"]
                    .into_iter()
                    .filter_map(|k| prop(k).map(|v| (k, v)))
                    .collect();
                crate::render_logistics::draw_belt_casing(models, state, &props, nbt, draw);
            }
            // The pulley (`BELT_PULLEY`) at either end, turning with the network.
            if part != "middle"
                && let Some(pulley) = models.get(
                    "belt_pulley",
                    if slope == Slope::Sideways {
                        Dir::Up
                    } else {
                        Dir::of(axis, true)
                    },
                )
            {
                spin_kinetic(draw);
                let _ = draw.terrain_model(pulley, TerrainModelOptions::default());
                draw.still();
            }
            // `BeltRenderer.renderItems`: the start part draws what lies on the whole belt,
            // between each item's last two positions, every frame while it holds any.
            if part == "start" && slope.carries() {
                let items = crate::logistics::belt::drawn(host, nbt);
                if !items.is_empty() {
                    let line = Line {
                        start: [0, 0, 0],
                        facing,
                        slope,
                        len: crate::logistics::belt::MAX_LENGTH + 1,
                    };
                    let n = facing.normal();
                    let partial = draw.partial();
                    // Items on a slope lie along it (`renderItems`: 45 degrees about the axis
                    // across the belt).
                    let tilt = match slope {
                        Slope::Upward => 45.0,
                        Slope::Downward => -45.0,
                        _ => 0.0,
                    };
                    let across_axis = if n[0] != 0 {
                        [0.0, 0.0, -n[0] as f32]
                    } else {
                        [n[2] as f32, 0.0, 0.0]
                    };
                    for t in &items {
                        let along = t.prev + (t.pos - t.prev) * partial;
                        let across = if n[0] != 0 {
                            [0.0, 0.0, t.side]
                        } else {
                            [t.side, 0.0, 0.0]
                        };
                        let p = line.point(along);
                        draw.push();
                        draw.translate([
                            p[0] as f32 + across[0],
                            p[1] as f32 - 0.5 + 15.0 / 16.0,
                            p[2] as f32 + across[2],
                        ]);
                        if tilt != 0.0 {
                            draw.rotate_about(across_axis, tilt, [0.0, 0.0, 0.0]);
                        }
                        let block_item = is_block_item(host, &t.stack);
                        lying_item(
                            draw,
                            &t.stack,
                            block_item,
                            t.angle as f32,
                            &mut JavaRandom::new(0),
                            0,
                        );
                        draw.pop();
                    }
                    return;
                }
            }
            if scrolling {
                // The scroll moves every frame: nothing is kept.
                return;
            }
        }
        Look::Drill => {
            // `DrillRenderer`: the head turns about the facing with the network.
            let facing = prop("facing")
                .and_then(|f| Dir::parse(&f))
                .unwrap_or(Dir::Up);
            if let Some(model) = models.get("drill_head", facing) {
                spin_kinetic(draw);
                let _ = draw.terrain_model(model, TerrainModelOptions::default());
                draw.still();
            }
        }
        Look::Bearing => {
            // `BearingRenderer`: the shaft behind turns with the network, the top by the
            // bearing's angle about its facing.
            let facing = prop("facing")
                .and_then(|f| Dir::parse(&f))
                .unwrap_or(Dir::Up);
            if let Some(model) = models.get("shaft_half", facing.opposite()) {
                spin_kinetic(draw);
                let _ = draw.terrain_model(model, TerrainModelOptions::default());
                draw.still();
            }
            crate::render_logistics::front_light(host, pos, facing, draw);
            // `isWoodenTop`: the windmill bearing's.
            let top = if desc.generator == crate::kinetics::kinds::Generator::Windmill {
                "bearing_top_wooden"
            } else {
                "bearing_top"
            };
            if let Some(model) = models.get(top, facing) {
                let running =
                    crate::kinetics::world::get_bool(nbt, crate::contraptions::bearing::RUNNING);
                let angle = get_f32(nbt, crate::contraptions::bearing::ANGLE);
                let stalled = crate::kinetics::world::get_bool(nbt, crate::contraptions::bearing::STALLED);
                let rpm = if !running || stalled {
                    0.0
                } else if desc.generator == crate::kinetics::kinds::Generator::Windmill {
                    crate::contraptions::bearing::windmill_speed(crate::kinetics::world::get_i32(
                        nbt,
                        crate::contraptions::bearing::SAILS,
                    )) * speed.signum()
                } else {
                    speed
                };
                let a = facing.axis().unit();
                // The top turns with the blocks it carries: at the structure's angle as the
                // window draws it this frame (a tick's turn behind the pose it was sent), not
                // on the client's own clock, which has nothing to do with the server's angle.
                // A stopped bearing's top is square.
                let shown = if !running {
                    0.0
                } else {
                    crate::contraptions::structure_id(nbt)
                        .and_then(|id| host.client_structures().into_iter().find(|s| s.id == id))
                        .map(|s| {
                            axis_angle(s.pose.rotation, a)
                                - degrees_per_tick(rpm) * (1.0 - draw.partial())
                        })
                        .unwrap_or(angle)
                };
                draw.spin(a, pivot, 0.0, shown);
                let _ = draw.terrain_model(model, TerrainModelOptions::default());
                draw.still();
                if running {
                    // Drawn where the structure is this frame: never kept.
                    return;
                }
            }
        }
        Look::Gantry => {
            if let Some(shaft) = host.block_state_id(&format!("create:shaft[axis={}]", axis.name()))
            {
                draw.spin(axis.unit(), pivot, degrees_per_tick(speed), phase);
                draw.block(shaft.block(), &[("axis", axis.name())]);
                draw.still();
            }
            let facing = prop("facing")
                .and_then(|f| Dir::parse(&f))
                .unwrap_or(Dir::Up);
            let along = prop("axis_along_first").as_deref() == Some("true");
            let time = draw.animation_time() as f32;
            gantry_cogs(models, draw, pos, facing, along, axis, speed, time);
        }
        Look::Clockwork => {
            // `BearingRenderer` with `getInterpolatedAngle`: the top follows the hour hand.
            use crate::contraptions::clockwork;
            let facing = prop("facing")
                .and_then(|f| Dir::parse(&f))
                .unwrap_or(Dir::Up);
            if let Some(model) = models.get("shaft_half", facing.opposite()) {
                spin_kinetic(draw);
                let _ = draw.terrain_model(model, TerrainModelOptions::default());
                draw.still();
            }
            crate::render_logistics::front_light(host, pos, facing, draw);
            if let Some(model) = models.get("bearing_top", facing) {
                let running = crate::kinetics::world::get_bool(nbt, clockwork::RUNNING);
                let angle = get_f32(nbt, clockwork::HOUR_ANGLE);
                let rate = if running {
                    get_f32(nbt, clockwork::HOUR_RATE)
                } else {
                    0.0
                };
                let a = facing.axis().unit();
                draw.spin(a, pivot, rate, angle);
                let _ = draw.terrain_model(model, TerrainModelOptions::default());
                draw.still();
                if running {
                    return;
                }
            }
        }
        Look::Piston => {
            if let Some(shaft) = host.block_state_id(&format!("create:shaft[axis={}]", axis.name()))
            {
                draw.spin(axis.unit(), pivot, degrees_per_tick(speed), phase);
                draw.block(shaft.block(), &[("axis", axis.name())]);
                draw.still();
            }
            // While it moves, its poles and head (taken out of the level) are drawn here,
            // between the last two offsets the server sent.
            use crate::contraptions::piston;
            if crate::kinetics::world::get_bool(nbt, piston::RUNNING) {
                let facing = prop("facing")
                    .and_then(|f| Dir::parse(&f))
                    .unwrap_or(Dir::Up);
                let len = crate::kinetics::world::get_i32(nbt, piston::LENGTH);
                let m = piston::movement_speed(speed, facing);
                let o = (get_f32(nbt, piston::OFFSET) + m * draw.partial())
                    .max(0.0)
                    .min(len as f32);
                let head = host.block_state_id(&format!(
                    "create:mechanical_piston_head[facing={}]",
                    facing.name()
                ));
                let pole = host.block_state_id(&format!(
                    "create:piston_extension_pole[facing={}]",
                    facing.name()
                ));
                let n = facing.normal();
                for k in 0..=len {
                    let at = o - k as f32;
                    if at <= -(len as f32) - 0.01 || (k > 0 && at.abs() < 0.99 && at > -0.99) {
                        continue;
                    }
                    let state = if k == 0 { head } else { pole };
                    let Some(state) = state else { continue };
                    draw.push();
                    draw.translate([n[0] as f32 * at, n[1] as f32 * at, n[2] as f32 * at]);
                    draw.block(state.block(), &[("facing", facing.name())]);
                    draw.pop();
                }
                return;
            }
        }
        Look::HosePulley => {
            if let Some(coil) = models.get("hose_coil", Dir::of(axis, true)) {
                spin_kinetic(draw);
                let _ = draw.terrain_model(coil, TerrainModelOptions::default());
                draw.still();
            }
            let extension = get_f32(nbt, crate::fluids::hose::OFFSET).max(0.0);
            if extension == 0.0 {
                if let Some(end) = models.get("hose_end_half", Dir::Up) {
                    let _ = draw.terrain_model(end, TerrainModelOptions::default());
                }
            } else {
                if let Some(hose) = models.get("hose", Dir::Up) {
                    for segment in 1..=extension.floor() as i32 {
                        draw.push();
                        draw.translate([0.0, -(segment as f32), 0.0]);
                        let _ = draw.terrain_model(hose, TerrainModelOptions::default());
                        draw.pop();
                    }
                }
                if let Some(half) = models.get("hose_half", Dir::Up) {
                    let _ = draw.terrain_model(half, TerrainModelOptions::default());
                }
                if let Some(end) = models.get("hose_end", Dir::Up) {
                    draw.push();
                    draw.translate([0.0, -extension, 0.0]);
                    let _ = draw.terrain_model(end, TerrainModelOptions::default());
                    draw.pop();
                }
            }
        }
        Look::Pulley => {
            if let Some(shaft) = host.block_state_id(&format!("create:shaft[axis={}]", axis.name()))
            {
                draw.spin(axis.unit(), pivot, degrees_per_tick(speed), phase);
                draw.block(shaft.block(), &[("axis", axis.name())]);
                draw.still();
            }
            // `PulleyRenderer`: while it runs, the rope (taken out of the level) down to the
            // magnet, between the last two offsets the server sent.
            use crate::contraptions::pulley;
            if crate::kinetics::world::get_bool(nbt, pulley::RUNNING) {
                let o = (get_f32(nbt, pulley::OFFSET)
                    + pulley::movement_speed(speed) * draw.partial())
                .max(0.0);
                let rope = host.block_state_id("create:rope");
                let magnet = host.block_state_id("create:pulley_magnet");
                let whole = o.floor() as i32;
                for k in 1..=whole {
                    if let Some(r) = rope {
                        draw.push();
                        draw.translate([0.0, -(k as f32) + (o - whole as f32).min(0.0), 0.0]);
                        draw.block(r.block(), &[]);
                        draw.pop();
                    }
                }
                if let Some(m) = magnet
                    && o > 0.0
                {
                    draw.push();
                    draw.translate([0.0, -o, 0.0]);
                    draw.block(m.block(), &[]);
                    draw.pop();
                }
                return;
            }
            // An elevator pulley draws its moving belt itself every frame (`elevator::draw_pulley`).
            if crate::contraptions::seats::elevator::moving(nbt) {
                return;
            }
        }
        Look::Arm => {
            let ceiling = prop("ceiling").as_deref() == Some("true");
            crate::render_logistics::draw_arm(host, models, pos, ceiling, nbt, draw);
            return;
        }
        Look::Deployer => {
            if let Some(shaft) = host.block_state_id(&format!("create:shaft[axis={}]", axis.name()))
            {
                draw.spin(axis.unit(), pivot, degrees_per_tick(speed), phase);
                draw.block(shaft.block(), &[("axis", axis.name())]);
                draw.still();
            }
            let facing = prop("facing")
                .and_then(|f| Dir::parse(&f))
                .unwrap_or(Dir::Down);
            let along_first = prop("axis_along_first").as_deref() == Some("true");
            crate::render_logistics::draw_deployer(host, models, pos, facing, along_first, nbt, draw);
            return;
        }
        Look::None => {
            if state_is(host, state, "create:mechanical_saw") {
                draw_saw(host, models, state, &prop, axis, speed, phase, draw);
                // Items move across an upward saw every frame (`SawRenderer.renderItems`).
                if matches!(
                    nbt.get(&crate::processing::saw::ITEMS.into()),
                    Some(mod_api::Tag::List(l)) if !l.is_empty()
                ) {
                    return;
                }
            }
        }
    }
    // A weighted ejector's lid and flying items move (its feature draws them after this).
    if state_is(host, state, crate::logistics::more::ejector::ID)
        && crate::logistics::more::ejector::animating(nbt)
    {
        return;
    }
    // A cuckoo clock's hands follow the time of day (`decoration::clock` draws them each frame).
    if state_is(host, state, "create:cuckoo_clock") || state_is(host, state, "create:mysterious_cuckoo_clock") {
        return;
    }
    // A turning display board's flaps flip each frame (`redstone::display::board_draw`).
    if state_is(host, state, crate::redstone::display::board::BLOCK) && crate::redstone::display::board::running(nbt) {
        return;
    }
    draw.keep();
}

/// `LightTexture.FULL_BRIGHT` in the draw context's packing.
const FULL_BRIGHT: u32 = 0xF0F0;

/// The blaze in a burner (`BlazeBurnerRenderer.renderShared`), drawn every frame: it bobs. The
/// head faces the burner's front (Create turns an idle one towards the nearest player), sinks
/// and shows its active face and flames over a basin.
pub fn draw_burner(
    host: &dyn mod_api::ClientHost,
    models: &Models,
    pos: [i32; 3],
    state: BlockState,
    draw: &mut dyn BlockEntityDrawContext,
) {
    use crate::processing::burner::HeatLevel as H;
    let states = host.block_states();
    let prop = |key: &str| {
        state
            .property(&states, key)
            .ok()
            .flatten()
            .map(str::to_owned)
    };
    let heat = prop("blaze").map(|b| H::parse(&b)).unwrap_or(H::None);
    if heat == H::None {
        return;
    }
    let facing = prop("facing")
        .and_then(|f| Dir::parse(&f))
        .unwrap_or(Dir::South);
    // `isValidBlockAbove`: a basin over a burning burner (`headAnimation` chases 1 there).
    let above = host
        .level(host.dimension())
        .and_then(|l| l.block(host, [pos[0], pos[1] + 1, pos[2]]))
        .map(|b| b.id(host));
    let active = heat >= H::Fading && above.as_deref() == Some("create:basin");
    let animation = if active { 0.175 } else { 0.0 };
    let block_above = animation > 0.125;
    let time = draw.animation_time() as f32;
    let render_tick = time + (pos[0] * 31 + pos[2] * 17).rem_euclid(13) as f32 * 16.0;
    let mult = if heat >= H::Fading { 64.0 } else { 16.0 };
    let wave = |shift: f32| ((render_tick / 16.0 + shift) % std::f32::consts::TAU).sin() / mult;
    let (offset, offset1, offset2) = (
        wave(0.0),
        wave(std::f32::consts::PI),
        wave(std::f32::consts::FRAC_PI_2),
    );
    let head_y = offset - animation * 0.75;
    // `headAngle`: `AngleHelper.horizontalAngle(facing) + 180` (east 90, west -90).
    let angle = match facing {
        Dir::South => 0.0,
        Dir::West => 270.0,
        Dir::North => 180.0,
        _ => 90.0,
    } + 180.0;
    let blaze = match heat {
        H::Seething if block_above => "blaze_super_active",
        H::Seething => "blaze_super",
        H::Kindled if block_above => "blaze_active",
        H::Fading | H::Kindled => "blaze_idle",
        _ => "blaze_inert",
    };
    draw.set_light(FULL_BRIGHT);
    let part = |draw: &mut dyn BlockEntityDrawContext, name: &str, y: f32, turn: bool| {
        if let Some(model) = models.get(name, Dir::Up) {
            draw.push();
            draw.translate([0.0, y, 0.0]);
            if turn {
                draw.rotate_about([0.0, 1.0, 0.0], angle, [0.5, 0.0, 0.5]);
            }
            let _ = draw.terrain_model(model, TerrainModelOptions::default());
            draw.pop();
        }
    };
    part(draw, blaze, head_y, true);
    if heat >= H::Fading {
        let seething = heat == H::Seething;
        let (small, large) = if seething {
            ("blaze_super_rods_small", "blaze_super_rods_large")
        } else {
            ("blaze_rods_small", "blaze_rods_large")
        };
        part(draw, small, offset1 + animation + 0.125, false);
        part(draw, large, offset2 + animation - 3.0 / 16.0, false);
    }
    if active && block_above {
        part(draw, "blaze_flame", 0.0, true);
    }
}

/// The stack falling through a chute (`ChuteRenderer.renderItem`): at its position, half size,
/// turning half a turn about x and y as it falls. Drawn every frame: it moves.
pub fn draw_chute(
    host: &dyn mod_api::ClientHost,
    nbt: &Compound,
    draw: &mut dyn BlockEntityDrawContext,
) {
    let stacks = crate::processing::items::read_display(host, nbt);
    let Some(Some(stack)) = stacks.first() else {
        return;
    };
    let position = get_f32(nbt, crate::logistics::chute::POSITION);
    draw.push();
    draw.translate([0.5, position, 0.5]);
    draw.scale([0.5, 0.5, 0.5]);
    draw.rotate_about([1.0, 0.0, 0.0], position * 180.0, [0.0, 0.0, 0.0]);
    draw.rotate_about([0.0, 1.0, 0.0], position * 180.0, [0.0, 0.0, 0.0]);
    draw.item(stack, mod_api::ItemDisplayContext::Fixed, None, 0);
    draw.pop();
}

/// `BasinRenderer`: the fluids (`renderFluids`), then the items floating at the fluid's level.
pub fn draw_basin(
    host: &dyn mod_api::ClientHost,
    nbt: &Compound,
    draw: &mut dyn BlockEntityDrawContext,
) {
    let fluid_level = draw_basin_fluids(host, nbt, draw);
    let level = (fluid_level - 0.3).clamp(0.125, 0.6);
    let stacks: Vec<_> = crate::processing::items::read_display(host, nbt).into_iter().flatten().collect();
    let mut count = stacks.len();
    let base = if count == 1 { [0.0, level] } else { [0.125, level] };
    let partition = 360.0 / count.max(1) as f32;
    draw.push();
    draw.translate([0.5, 0.2, 0.5]);
    for (slot, stack) in stacks.iter().enumerate() {
        // `VecHelper.rotate(baseVector, angle, Y)`, then turned to lie tilted (65°) in the fluid.
        let angle = partition * count as f32;
        let (s, c) = angle.to_radians().sin_cos();
        draw.push();
        if fluid_level > 0.0 {
            // Create bobs these with the render time; the port's kept draw holds them at the
            // wave's middle (`sin = 0`).
            draw.translate([0.0, 1.5 / 32.0, 0.0]);
        }
        draw.translate([base[0] * c, base[1], -base[0] * s]);
        draw.rotate_about([0.0, 1.0, 0.0], angle + 35.0, [0.0, 0.0, 0.0]);
        draw.rotate_about([1.0, 0.0, 0.0], 65.0, [0.0, 0.0, 0.0]);
        let mut rng = JavaRandom::new(slot as i64);
        for i in 0..=stack.count() / 8 {
            draw.push();
            let mut jitter = || (rng.next_float() - 0.5) * 2.0 * 0.0625;
            let v = [jitter(), jitter(), jitter()];
            draw.translate(v);
            draw.item(stack, mod_api::ItemDisplayContext::Ground, None, slot as i32 * 8 + i as i32);
            draw.pop();
        }
        draw.pop();
        count -= 1;
    }
    draw.pop();
    // Redrawn every frame while it holds fluid (the surface's sprite animates; a kept draw's
    // fluid boxes aren't known to follow it).
    if fluid_level == 0.0 {
        draw.keep();
    }
}

/// `BasinRenderer.renderFluids`: the input then the output tanks' fluids side by side along x,
/// each as wide as its share, up to `0.125 + 0.75 * level` where the level eases out of the
/// total over 2000 mB. Returns that top (0 when empty).
fn draw_basin_fluids(
    host: &dyn mod_api::ClientHost,
    nbt: &Compound,
    draw: &mut dyn BlockEntityDrawContext,
) -> f32 {
    use crate::processing::basin::{FLUIDS, FLUID_INPUTS, FLUID_OUTPUTS, TANKS};
    // Create's input tank first, then its output tank (the port keeps the outputs in 0..2).
    let all = crate::fluids::tanks::read_from(host, nbt, FLUIDS, TANKS);
    let fluids: Vec<mod_api::FluidStack> = FLUID_INPUTS
        .chain(FLUID_OUTPUTS)
        .filter_map(|i| all.get(i).cloned().flatten())
        .filter(|f| f.amount >= 1)
        .collect();
    let total: f32 = fluids.iter().map(|f| f.amount as f32).sum();
    if total < 1.0 {
        return 0.0;
    }
    let fill = (total / 2000.0).clamp(0.0, 1.0);
    let fill = 1.0 - (1.0 - fill) * (1.0 - fill);
    let top = 0.125 + 0.75 * fill;
    let mut x_min = 0.125;
    for f in &fluids {
        let x_max = x_min + (f.amount as f32 / total).clamp(0.0, 1.0) * 12.0 / 16.0;
        let bounds = [x_min, 0.125, 0.125, x_max, top, 0.875];
        let _ = draw.fluid_box(f, bounds, mod_api::FluidBoxOptions::new(false, 0.0));
        x_min = x_max;
    }
    top
}

/// `java.util.Random`, for the angles Create draws depot outputs at (`new Random(i + 1)`).
pub struct JavaRandom(u64);

impl JavaRandom {
    pub fn new(seed: i64) -> JavaRandom {
        JavaRandom((seed as u64 ^ 0x5DEE_CE66D) & ((1 << 48) - 1))
    }

    fn next(&mut self, bits: u32) -> u32 {
        self.0 = (self.0.wrapping_mul(0x5DEE_CE66D).wrapping_add(0xB)) & ((1 << 48) - 1);
        (self.0 >> (48 - bits)) as u32
    }

    pub fn next_float(&mut self) -> f32 {
        self.next(24) as f32 / (1u32 << 24) as f32
    }
}

/// `DepotRenderer.renderItem`: a stack lying flat (a block item standing), turned `angle`
/// degrees, one copy more for each power of four in its count.
fn lying_item(
    draw: &mut dyn BlockEntityDrawContext,
    stack: &mod_api::ItemStack,
    block_item: bool,
    angle: f32,
    rng: &mut JavaRandom,
    seed: i32,
) {
    let count = (stack.count().max(1) as f32).log2() as i32 / 2;
    draw.push();
    draw.rotate_about([0.0, 1.0, 0.0], angle, [0.0, 0.0, 0.0]);
    for i in 0..=count {
        draw.push();
        if block_item {
            let (dx, dz) = (rng.next_float(), rng.next_float());
            draw.translate([dx * 0.0625 * i as f32, 0.0, dz * 0.0625 * i as f32]);
        }
        draw.scale([0.5, 0.5, 0.5]);
        if !block_item {
            draw.translate([0.0, -3.0 / 16.0, 0.0]);
            draw.rotate_about([1.0, 0.0, 0.0], 90.0, [0.0, 0.0, 0.0]);
        }
        draw.item(stack, mod_api::ItemDisplayContext::Fixed, None, seed);
        draw.pop();
        if !block_item {
            draw.rotate_about([0.0, 1.0, 0.0], 10.0, [0.0, 0.0, 0.0]);
        }
        draw.translate([0.0, if block_item { 1.0 / 64.0 } else { 1.0 / 16.0 }, 0.0]);
    }
    draw.pop();
}

/// Whether the stack is a block's item (`BakedModel.isGui3d`, near enough).
fn is_block_item(host: &dyn mod_api::ClientHost, stack: &mod_api::ItemStack) -> bool {
    host.item_block(stack.item()).is_some()
}

/// The depot's held stack lying on top, and its outputs in a ring (`DepotRenderer`).
pub fn draw_depot(
    host: &dyn mod_api::ClientHost,
    nbt: &Compound,
    draw: &mut dyn BlockEntityDrawContext,
) {
    depot_items(host, nbt, draw);
    draw.keep();
}

/// `DepotRenderer.renderItemsOf`: the stacks in `Display` lying on a depot's top (the held
/// one in the middle, the outputs around it).
pub fn depot_items(
    host: &dyn mod_api::ClientHost,
    nbt: &Compound,
    draw: &mut dyn BlockEntityDrawContext,
) {
    let stacks = crate::processing::items::read_display(host, nbt);
    draw.push();
    draw.translate([0.5, 15.0 / 16.0, 0.5]);
    for (i, stack) in stacks.iter().enumerate() {
        let Some(stack) = stack else { continue };
        let block_item = is_block_item(host, stack);
        draw.push();
        if i == 0 {
            // `TransportedItemStack.angle`: Create picks it at random when the stack arrives.
            let angle =
                (crate::processing::items::item_id(host, stack).len() as f32 * 47.0) % 360.0;
            lying_item(draw, stack, block_item, angle, &mut JavaRandom::new(0), 0);
        } else {
            let n = (i - 1) as f32;
            draw.translate([0.0, n / 1024.0, 0.0]);
            draw.rotate_about([0.0, 1.0, 0.0], 45.0 * n, [0.0, 0.0, 0.0]);
            draw.translate([0.35, 0.0, 0.0]);
            let mut rng = JavaRandom::new(i as i64);
            let angle = (360.0 * rng.next_float()).floor();
            lying_item(draw, stack, block_item, angle, &mut rng, i as i32);
        }
        draw.pop();
    }
    draw.pop();
}

/// `FluidTankRenderer`: the controller draws its structure's fluid, a puddle at least, inside
/// the hull, as high as it is full.
pub fn draw_tank(
    host: &dyn mod_api::ClientHost,
    models: &Models,
    pos: [i32; 3],
    nbt: &Compound,
    draw: &mut dyn BlockEntityDrawContext,
) {
    let part = crate::fluids::tank::read_part(host, pos, nbt);
    draw.keep();
    if !part.is_controller() {
        return;
    }
    if let Some(boiler) = crate::fluids::boiler::data(nbt) {
        draw_boiler(host, models, &part, crate::fluids::boiler::gauge(boiler, &part), draw);
        return;
    }
    let Some(fluid) = part.fluid.clone() else {
        return;
    };
    let hull = 1.0 / 16.0 + 1.0 / 128.0;
    let puddle = 1.0 / 16.0;
    let total = part.height as f32 - 2.0 * hull - puddle;
    let level = crate::fluids::tank::fill_state(&part);
    if level < 1.0 / (512.0 * total) {
        return;
    }
    let filled = (level * total).clamp(0.0, total);
    let w = part.width as f32;
    let bounds = [hull, hull, hull, w - hull, hull + puddle + filled, w - hull];
    let _ = draw.fluid_box(&fluid, bounds, mod_api::FluidBoxOptions::new(true, 0.0));
}

fn draw_boiler(
    host: &dyn mod_api::ClientHost,
    models: &Models,
    part: &crate::fluids::tank::Part,
    pressure: f32,
    draw: &mut dyn BlockEntityDrawContext,
) {
    let Some(level) = host.level(host.dimension()) else { return };
    let (Some(gauge), Some(dial)) = (models.get("boiler_gauge", Dir::East), models.get("boiler_dial", Dir::East)) else {
        return;
    };
    let half = part.width as f32 * 0.5;
    for (face, yaw, edge) in [
        (Dir::East, 0.0, [part.width, 0, part.width / 2]),
        (Dir::North, 90.0, [part.width / 2, 0, -1]),
        (Dir::West, 180.0, [-1, 0, part.width / 2]),
        (Dir::South, 270.0, [part.width / 2, 0, part.width]),
    ] {
        let at = crate::kinetics::geometry::add(part.pos, edge);
        if level.block(host, at).is_some_and(|b| b.id(host) == "create:steam_engine")
            || crate::fluids::pipes::solid_face(host, level, at, crate::fluids::parse_dir(face.opposite().name()).unwrap())
        {
            continue;
        }
        crate::render_logistics::front_light(host, part.pos, face, draw);
        draw.push();
        draw.translate([half, 0.5, half]);
        draw.rotate_about(Axis::Y.unit(), yaw, [0.0; 3]);
        draw.translate([half - 0.875, -0.5, -0.5]);
        let _ = draw.terrain_model(gauge, TerrainModelOptions::default());
        draw.rotate_about(Axis::X.unit(), 90.0 - 145.0 * pressure, [0.0, 0.375, 0.5]);
        let _ = draw.terrain_model(dial, TerrainModelOptions::default());
        draw.pop();
    }
}

pub fn draw_steam_engine(
    host: &dyn mod_api::ClientHost,
    models: &Models,
    pos: [i32; 3],
    draw: &mut dyn BlockEntityDrawContext,
) {
    use crate::kinetics::geometry::add;
    let Some(level) = host.level(host.dimension()) else { return };
    let Some((normal, _)) = crate::fluids::steam::attachment(host, level, pos) else { return };
    let step = normal.normal();
    let shaft = add(add(pos, step), step);
    let Some(state) = level.block_state(host, shaft) else { return };
    if level.block(host, shaft).is_none_or(|b| b.id(host) != "create:powered_shaft") {
        return;
    }
    let Some(desc) = describe_state(host, state) else { return };
    if normal.axis() == desc.axis {
        return;
    }
    let speed = crate::kinetics::world::block_data(host, level, shaft)
        .map_or(0.0, |nbt| get_f32(&nbt, SPEED));
    let turns = (draw.animation_time() * f64::from(degrees_per_tick(speed))
        + f64::from(rotation_offset(&desc, desc.axis, shaft))).rem_euclid(360.0);
    let mut angle = (turns as f32).to_radians();
    if (desc.axis != Axis::Y && ((normal.axis() == Axis::X) != normal.positive()))
        || (desc.axis == Axis::X && normal == Dir::Down)
    {
        angle = -angle;
    }
    let (sin, cos) = angle.sin_cos();
    let throw = 0.375;
    let rod = 0.875_f32;
    let slide = throw * sin - (rod.powi(2) - (throw * cos).powi(2)).sqrt();
    let tilt = (throw * cos / rod).asin().to_degrees();
    let yaw = match normal {
        Dir::East => -270.0,
        Dir::West => -90.0,
        Dir::North => 180.0,
        _ => 0.0,
    };
    let pitch = match normal {
        Dir::Up => 0.0,
        Dir::Down => 180.0,
        _ => 90.0,
    };
    let sideways = (normal.axis() != Axis::Y && desc.axis == Axis::Y)
        || (normal.axis() == Axis::Y && desc.axis == Axis::Z);
    let center = [0.5; 3];
    crate::render_logistics::front_light(host, pos, normal, draw);
    draw.push();
    draw.rotate_about(Axis::Y.unit(), yaw, center);
    draw.rotate_about(Axis::X.unit(), pitch, center);
    if sideways {
        draw.rotate_about(Axis::Y.unit(), -90.0, center);
    }
    for (part, height, pivot, rotation) in [
        ("steam_piston", 1.25 + slide, center, 0.0),
        ("steam_linkage", 2.25 + slide, [0.5, 0.25, 0.5], tilt),
        ("steam_connector", 2.0, center, -angle.to_degrees() - 90.0),
    ] {
        if let Some(model) = models.get(part, Dir::Up) {
            draw.push();
            draw.translate([0.0, height, 0.0]);
            draw.rotate_about(Axis::X.unit(), rotation, pivot);
            let _ = draw.terrain_model(model, TerrainModelOptions::default());
            draw.pop();
        }
    }
    draw.pop();
}

/// `SpoutRenderer`'s fluid: the tank inside the spout's body.
pub fn draw_spout(
    host: &dyn mod_api::ClientHost,
    nbt: &Compound,
    draw: &mut dyn BlockEntityDrawContext,
) {
    draw.keep();
    let Some(fluid) = crate::fluids::spout::tank(host, nbt) else {
        return;
    };
    let level = fluid.amount as f32 / crate::fluids::spout::CAPACITY as f32;
    let (lo, hi) = (2.5 / 16.0, 13.5 / 16.0);
    let bounds = [lo, 3.0 / 16.0, lo, hi, 3.0 / 16.0 + level * 11.0 / 16.0, hi];
    let _ = draw.fluid_box(&fluid, bounds, mod_api::FluidBoxOptions::new(true, 0.0));
}

/// `ItemDrainRenderer`: the fluid's surface in the basin of the drain, and the item crossing it.
pub fn draw_drain(
    host: &dyn mod_api::ClientHost,
    nbt: &Compound,
    draw: &mut dyn BlockEntityDrawContext,
) {
    draw.keep();
    if let Some(fluid) = crate::fluids::tanks::read_from(host, nbt, crate::fluids::drain::FLUIDS, 1)
        .pop()
        .flatten()
    {
        let level = fluid.amount as f32 / crate::fluids::drain::CAPACITY as f32;
        let (lo, hi) = (2.0 / 16.0, 14.0 / 16.0);
        let bounds = [lo, 2.0 / 16.0, lo, hi, 2.0 / 16.0 + level * 10.0 / 16.0, hi];
        let _ = draw.fluid_box(&fluid, bounds, mod_api::FluidBoxOptions::new(false, 0.0));
    }
    if let Some((stack, position, side)) = crate::fluids::drain::shown(host, nbt) {
        let [dx, _, dz] = crate::fluids::dir_vec(side);
        let t = position - 0.5;
        draw.push();
        draw.translate([0.5 + dx as f32 * t, 13.0 / 16.0, 0.5 + dz as f32 * t]);
        let block_item = is_block_item(host, &stack);
        lying_item(draw, &stack, block_item, 0.0, &mut JavaRandom::new(0), 0);
        draw.pop();
    }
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
    fn java_random_matches_the_jdk() {
        // `new Random(1).nextFloat()` and `new Random(0).nextFloat()` in the JDK.
        assert_eq!(JavaRandom::new(1).next_float(), 0.7308782);
        assert_eq!(JavaRandom::new(0).next_float(), 0.73096776);
    }

    #[test]
    fn a_fan_propeller_turns_five_times_faster_within_its_limits() {
        assert_eq!(propeller_degrees_per_tick(0.0), 0.0);
        assert_eq!(propeller_degrees_per_tick(4.0), 80.0 * 0.3);
        assert_eq!(propeller_degrees_per_tick(-32.0), -160.0 * 0.3);
        assert_eq!(propeller_degrees_per_tick(256.0), 1280.0 * 0.3);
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

fn state_is(host: &dyn mod_api::ClientHost, state: BlockState, id: &str) -> bool {
    mod_api::BlockMetadata::name(&host.block_states(), state.block()).is_ok_and(|n| n == id)
}

/// `SawRenderer.renderBlade` and `renderShaft`: the blade (its texture runs the way the saw
/// turns) and the turning shaft.
#[allow(clippy::too_many_arguments)]
fn draw_saw(
    host: &dyn mod_api::ClientHost,
    models: &Models,
    state: BlockState,
    prop: &dyn Fn(&str) -> Option<String>,
    axis: Axis,
    speed: f32,
    phase: f32,
    draw: &mut dyn BlockEntityDrawContext,
) {
    let _ = state;
    let facing = prop("facing").and_then(|f| Dir::parse(&f)).unwrap_or(Dir::Up);
    let horizontal = facing.axis() != Axis::Y;
    let kind = if speed > 0.0 {
        "active"
    } else if speed < 0.0 {
        "reversed"
    } else {
        "inactive"
    };
    let name = format!("saw_{}_{kind}", if horizontal { "h" } else { "v" });
    if let Some(m) = models.get(&name, facing) {
        draw.push();
        if !horizontal && prop("axis_along_first").as_deref() == Some("true") {
            draw.rotate_about([0.0, 1.0, 0.0], 90.0, [0.5, 0.5, 0.5]);
        }
        let _ = draw.terrain_model(m, TerrainModelOptions::default());
        draw.pop();
    }
    // `SawRenderer.getRotatedModel`: a sideways saw's half shaft behind it, an upward one's
    // whole shaft across it.
    if horizontal {
        if let Some(model) = models.get("shaft_half", facing.opposite()) {
            draw.spin(axis.unit(), [0.5, 0.5, 0.5], degrees_per_tick(speed), phase);
            let _ = draw.terrain_model(model, TerrainModelOptions::default());
            draw.still();
        }
    } else if let Some(shaft) = host.block_state_id(&format!("create:shaft[axis={}]", axis.name())) {
        draw.spin(axis.unit(), [0.5, 0.5, 0.5], degrees_per_tick(speed), phase);
        draw.block(shaft.block(), &[("axis", axis.name())]);
        draw.still();
    }
}

/// `AngleHelper.horizontalAngle`.
/// `FluidValveRenderer`: the pointer turns about the block centre from 0 (shut) to -90 degrees
/// (open) by the synced `Pointer.Value`, a quarter turn more when the pipe is vertical or the
/// shaft runs along x.
fn draw_valve_pointer(models: &Models, facing: Dir, shaft: Axis, nbt: &Compound, draw: &mut dyn BlockEntityDrawContext) {
    let Some(model) = models.get("valve_pointer", Dir::Up) else { return };
    let value = match nbt.get(&"Pointer".into()) {
        Some(mod_api::Tag::Compound(c)) => get_f32(c, "Value").clamp(0.0, 1.0),
        _ => 0.0,
    };
    let pipe_vertical = facing.axis() != Axis::Y && shaft != Axis::Y;
    let offset = if pipe_vertical || shaft == Axis::X { 90.0 } else { 0.0 };
    let tilt = match facing {
        Dir::Up => 0.0,
        Dir::Down => 180.0,
        _ => 90.0,
    };
    let centre = [0.5; 3];
    draw.push();
    draw.rotate_about(Axis::Y.unit(), horizontal_angle(facing), centre);
    draw.rotate_about(Axis::X.unit(), tilt, centre);
    draw.rotate_about(Axis::Y.unit(), offset - 90.0 * value, centre);
    let _ = draw.terrain_model(model, TerrainModelOptions::default());
    draw.pop();
}

fn horizontal_angle(d: Dir) -> f32 {
    match d {
        Dir::South | Dir::Up | Dir::Down => 0.0,
        Dir::West => -90.0,
        Dir::North => 180.0,
        Dir::East => -270.0,
    }
}

/// `GantryCarriageRenderer`'s cogs, in the carriage's own block frame: they turn about the
/// carriage's shaft axis 9/16 below its centre (towards the gantry shaft) at half the
/// carriage's speed (`getAngleForBE`), on the animation clock `time` (ticks).
#[allow(clippy::too_many_arguments)]
pub fn gantry_cogs(
    models: &Models,
    draw: &mut dyn BlockEntityDrawContext,
    pos: [i32; 3],
    facing: Dir,
    along: bool,
    rotation_axis: Axis,
    speed: f32,
    time: f32,
) {
    let Some(model) = models.get("gantry_cogs", Dir::Up) else {
        return;
    };
    let n = facing.normal();
    let visual = if n.iter().sum::<i32>() > 0 {
        pos
    } else {
        [pos[0] - n[0], pos[1] - n[1], pos[2] - n[2]]
    };
    // `getRotationOffsetForPosition` of a block that isn't a large cog.
    let sum: i32 = Axis::ALL
        .into_iter()
        .filter(|a| *a != rotation_axis)
        .map(|a| a.choose(visual))
        .sum();
    let offset = if sum.rem_euclid(2) == 0 { 22.5 } else { 0.0 };
    let mut angle = (time * speed * 3.0 / 20.0 + offset) % 360.0;
    let gantry_axis = Axis::ALL
        .into_iter()
        .find(|a| *a != rotation_axis && *a != facing.axis())
        .unwrap_or(Axis::X);
    if gantry_axis == Axis::X && facing == Dir::Up
        || gantry_axis == Axis::Y && matches!(facing, Dir::North | Dir::East)
    {
        angle = -angle;
    }
    let c = [0.5, 0.5, 0.5];
    let x = match facing {
        Dir::Up => 0.0,
        Dir::Down => 180.0,
        _ => 90.0,
    };
    draw.push();
    draw.rotate_about([0.0, 1.0, 0.0], horizontal_angle(facing), c);
    draw.rotate_about([1.0, 0.0, 0.0], x, c);
    let turn = if along ^ (facing.axis() == Axis::X) { 0.0 } else { 90.0 };
    draw.rotate_about([0.0, 1.0, 0.0], turn, c);
    draw.rotate_about([1.0, 0.0, 0.0], -angle, [0.5, -1.0 / 16.0, 0.5]);
    let _ = draw.terrain_model(model, TerrainModelOptions::default());
    draw.pop();
}

/// `PortableStorageInterfaceRenderer.render`: the middle (lit while connected) out by half of
/// `progress` and 6/16, the top out by `progress`, turned to the facing (`rotateToFacing`).
pub fn draw_psi(
    models: &Models,
    draw: &mut dyn BlockEntityDrawContext,
    facing: Dir,
    lit: bool,
    progress: f32,
) {
    let middle = if lit { "psi_middle_powered" } else { "psi_middle" };
    let c = [0.5, 0.5, 0.5];
    for (part, out) in [(middle, progress * 0.5 + 0.375), ("psi_top", progress)] {
        let Some(model) = models.get(part, Dir::Up) else {
            continue;
        };
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], horizontal_angle(facing), c);
        let x = match facing {
            Dir::Up => 0.0,
            Dir::Down => 180.0,
            _ => 90.0,
        };
        draw.rotate_about([1.0, 0.0, 0.0], x, c);
        draw.translate([0.0, out, 0.0]);
        let _ = draw.terrain_model(model, TerrainModelOptions::default());
        draw.pop();
    }
}

/// An actor's moving parts drawn by its own block entity on the structure `id` that carries it,
/// in its block's frame (the engine moves it with the structure): `renderInContraption` of
/// `DrillRenderer` (the head turns at the contraption's animation speed, 700 while stalled),
/// `DeployerRenderer` (pole and hand) and `PortableStorageInterfaceRenderer` (drawn in).
pub fn draw_carried_actor(
    host: &dyn mod_api::ClientHost,
    models: &Models,
    pos: [i32; 3],
    id: u64,
    kind: crate::contraptions::actors::Kind,
    facing: Dir,
    draw: &mut dyn BlockEntityDrawContext,
) {
    use crate::contraptions::actors::{Kind, shown};
    let shown = host
        .client_structures()
        .into_iter()
        .find(|s| s.id.raw() == id)
        .map(|info| shown(&info.data));
    let centre = [0.5, 0.5, 0.5];
    match kind {
        Kind::Drill => {
            if let Some(model) = models.get("drill_head", facing) {
                let speed = match &shown {
                    Some(s) if s.stalled => 700.0,
                    Some(s) => s.anim,
                    None => 0.0,
                };
                let angle = (draw.animation_time() as f32 * speed / 20.0) % 360.0;
                draw.rotate_about(facing.normal().map(|v| v as f32), angle, centre);
                let _ = draw.terrain_model(model, TerrainModelOptions::default());
            }
        }
        Kind::Deployer => {
            crate::render_logistics::draw_deployer(host, models, pos, facing, false, &Compound::new(), draw);
        }
        Kind::Psi => draw_psi(models, draw, facing, false, 0.0),
        Kind::Harvester => {
            let angle = host
                .client_structures()
                .into_iter()
                .find(|s| s.id.raw() == id)
                .map(|info| harvester_roll(&info, pos, facing, draw.animation_time(), draw.partial()))
                .unwrap_or(0.0);
            draw_harvester_blade(models, draw, facing, angle);
        }
        Kind::Feature(i) => {
            if let Some(f) = crate::features::actors().get(usize::from(i)).and_then(|a| a.draw) {
                f(host, &mut crate::features::ActorDraw { pos, structure: id, facing, draw });
            }
        }
        _ => {}
    }
}

/// The harvester's blade (`HarvesterRenderer.transform`, `HarvesterActorVisual.beginFrame`):
/// the partial turned to the facing, rolled `angle` degrees about its axle, which runs across
/// the harvester 6/16 up and 9/16 out from its back in the partial's own frame (x).
pub fn draw_harvester_blade(models: &Models, draw: &mut dyn BlockEntityDrawContext, facing: Dir, angle: f32) {
    let Some(model) = models.get("harvester_blade", facing) else {
        return;
    };
    let f = facing.normal().map(|v| v as f32);
    draw.push();
    if angle != 0.0 {
        // The partial's +x turned to the facing: `rotateYDegrees(horizontalAngle)`.
        let axis = [f[2], 0.0, -f[0]];
        let pivot = [0.5 + f[0] / 16.0, 0.375, 0.5 + f[2] / 16.0];
        draw.rotate_about(axis, angle, pivot);
    }
    let _ = draw.terrain_model(model, TerrainModelOptions::default());
    draw.pop();
}

/// A carried harvester's blade roll this client has counted (`HarvesterActorVisual`): the
/// last tick it counted, where the harvester was then, and its roll before and after.
struct Roll {
    tick: i64,
    at: [f64; 3],
    before: f32,
    after: f32,
}

static ROLLS: std::sync::Mutex<Vec<((u64, [i32; 3]), Roll)>> = std::sync::Mutex::new(Vec::new());

/// `HarvesterActorVisual.tick`: each tick the blade rolls by the distance the harvester moved
/// (`motion.length() * 16 / 6.5` radians in whole degrees, times 1.25), unless the contraption
/// stalls or the harvester moves backwards (`isVecPointingTowards(relativeMotion,
/// facing.getOpposite())`); drawn between the last two ticks' rolls. `pos` is where the
/// harvester was assembled.
fn harvester_roll(
    info: &mod_api::MovingStructureInfo,
    pos: [i32; 3],
    facing: Dir,
    time: f64,
    partial: f32,
) -> f32 {
    let local = [0, 1, 2].map(|i| (pos[i] - info.origin[i]) as f64 + 0.5);
    let at = info.to_world(local);
    let tick = time.floor() as i64;
    let mut rolls = ROLLS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let key = (info.id.raw(), pos);
    let index = match rolls.iter().position(|(k, _)| *k == key) {
        Some(i) => i,
        None => {
            // Forget harvesters no longer drawn.
            rolls.retain(|(_, r)| (tick - r.tick).abs() < 200);
            rolls.push((
                key,
                Roll {
                    tick,
                    at,
                    before: 0.0,
                    after: 0.0,
                },
            ));
            rolls.len() - 1
        }
    };
    let roll = &mut rolls[index].1;
    if roll.tick != tick {
        roll.before = roll.after;
        // How far it moved since, in the structure's own frame now (`relativeMotion`).
        let back = info.to_local(roll.at);
        let rel = [0, 1, 2].map(|i| local[i] - back[i]);
        let length = (rel[0] * rel[0] + rel[1] * rel[1] + rel[2] * rel[2]).sqrt();
        let n = facing.normal();
        let backwards = length > 0.0
            && -(n[0] as f64 * rel[0] + n[1] as f64 * rel[1] + n[2] as f64 * rel[2]) / length > 0.125;
        let stalled = crate::contraptions::actors::shown(&info.data).stalled;
        if !stalled && !backwards {
            // `(int) (deg * 3000) / 3000`: whole degrees.
            let degrees = ((length * 16.0 / 6.5).to_degrees() * 3000.0) as i64 / 3000;
            roll.after = (roll.after + degrees as f32 * 1.25) % 360.0;
        }
        roll.tick = tick;
        roll.at = at;
    }
    // `AngleHelper.angleLerp`: the short way round.
    let mut d = (roll.after - roll.before) % 360.0;
    if d > 180.0 {
        d -= 360.0;
    } else if d < -180.0 {
        d += 360.0;
    }
    roll.before + d * partial
}

