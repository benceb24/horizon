//! Drawing the mechanical arm (`ArmRenderer`, `ArmAngleTarget`) and the deployer
//! (`DeployerRenderer`). Both move every frame while they work, so neither is kept then.

use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::{BlockEntityDrawContext, Compound, ItemDisplayContext, TerrainModelOptions};

use crate::kinetics::geometry::Dir;
use crate::kinetics::world::{SPEED, get_f32, get_i32};
use crate::logistics::{arm, deployer};
use crate::render::Models;

/// The arm's and deployer's parts, all drawn as their files lie (`Dir::Up` forms).
pub const PARTS: [(&str, &str); 25] = [
    ("belt_casing_brass_start", "create:block/belt_casing/horizontal_start"),
    ("belt_casing_brass_middle", "create:block/belt_casing/horizontal_middle"),
    ("belt_casing_brass_end", "create:block/belt_casing/horizontal_end"),
    ("belt_casing_brass_pulley", "create:block/belt_casing/horizontal_pulley"),
    ("belt_casing_andesite_start", "create:block/port/andesite_belt_casing/horizontal_start"),
    ("belt_casing_andesite_middle", "create:block/port/andesite_belt_casing/horizontal_middle"),
    ("belt_casing_andesite_end", "create:block/port/andesite_belt_casing/horizontal_end"),
    ("belt_casing_andesite_pulley", "create:block/port/andesite_belt_casing/horizontal_pulley"),
    ("arm_cog", "create:block/mechanical_arm/cog"),
    ("arm_base", "create:block/mechanical_arm/base"),
    ("arm_lower_body", "create:block/mechanical_arm/lower_body"),
    ("arm_upper_body", "create:block/mechanical_arm/upper_body"),
    ("arm_claw_base", "create:block/mechanical_arm/claw_base"),
    ("arm_claw_grip_upper", "create:block/mechanical_arm/upper_claw_grip"),
    ("arm_claw_grip_lower", "create:block/mechanical_arm/lower_claw_grip"),
    ("deployer_pole", "create:block/deployer/pole"),
    ("deployer_hand_pointing", "create:block/deployer/hand_pointing"),
    ("deployer_hand_holding", "create:block/deployer/hand_holding"),
    ("deployer_hand_punching", "create:block/deployer/hand_punching"),
    ("crafter_lid", "create:block/mechanical_crafter/lid"),
    ("crafter_arrow", "create:block/mechanical_crafter/arrow"),
    ("crafter_belt_frame", "create:block/mechanical_crafter/belt"),
    ("crafter_belt", "create:block/mechanical_crafter/belt_animated"),
    ("funnel_flap", "create:block/funnel/flap"),
    ("belt_funnel_flap", "create:block/belt_funnel/flap"),
];

#[derive(Clone, Copy, Debug, PartialEq)]
struct Angles {
    base: f32,
    lower: f32,
    upper: f32,
    head: f32,
}

/// `ArmAngleTarget.NO_TARGET`.
const REST: Angles = Angles {
    base: 0.0,
    lower: 135.0,
    upper: 45.0,
    head: 0.0,
};

fn deg(r: f32) -> f32 {
    r.to_degrees()
}

fn rotate_x(v: [f32; 3], d: f32) -> [f32; 3] {
    let (s, c) = d.to_radians().sin_cos();
    [v[0], v[1] * c - v[2] * s, v[1] * s + v[2] * c]
}

fn rotate_y(v: [f32; 3], d: f32) -> [f32; 3] {
    let (s, c) = d.to_radians().sin_cos();
    [v[0] * c + v[2] * s, v[1], -v[0] * s + v[2] * c]
}

/// `new ArmAngleTarget(armPos, pointTarget, clawFacing, ceiling)`.
fn target_angles(arm: [i32; 3], point: [f32; 3], claw: Dir, ceiling: bool) -> Angles {
    let origin = [
        arm[0] as f32 + 0.5,
        arm[1] as f32 + 0.5 + if ceiling { -6.0 / 16.0 } else { 6.0 / 16.0 },
        arm[2] as f32 + 0.5,
    ];
    let o = claw.opposite().normal();
    let target = [
        point[0] + o[0] as f32 * 0.5,
        point[1] + o[1] as f32 * 0.5,
        point[2] + o[2] as f32 * 0.5,
    ];
    let mut diff = [target[0] - origin[0], target[1] - origin[1], target[2] - origin[2]];
    let horizontal = (diff[0] * diff[0] + diff[2] * diff[2]).sqrt();
    let mut base = deg(diff[0].atan2(diff[2])) + 180.0;
    if ceiling {
        diff[1] = -diff[1];
        base = 180.0 - base;
    }
    let alpha_offset = deg(diff[1].atan2(horizontal));
    let (a, b) = (14.0f32 / 16.0, 15.0f32 / 16.0);
    let len = (diff[1] * diff[1] + horizontal * horizontal)
        .sqrt()
        .clamp(1.0 / 8.0, a + b);
    let mut alpha = deg(((-b * b + a * a + len * len) / (2.0 * a * len)).acos()) + alpha_offset;
    let mut beta = deg(((-len * len + a * a + b * b) / (2.0 * b * a)).acos());
    if alpha.is_nan() {
        alpha = 0.0;
    }
    if beta.is_nan() {
        beta = 0.0;
    }
    let mut head = rotate_x([0.0, b, 0.0], beta + 180.0);
    head = rotate_x([head[0], head[1] + a, head[2]], alpha - 90.0);
    head = rotate_y(head, base);
    if ceiling {
        head = rotate_x(head, 180.0);
    }
    let head = [head[0] + origin[0], head[1] + origin[1], head[2] + origin[2]];
    let mut hd = [point[0] - head[0], point[1] - head[1], point[2] - head[2]];
    if ceiling {
        hd[1] = -hd[1];
    }
    let hh = (hd[0] * hd[0] + hd[2] * hd[2]).sqrt();
    let head_angle = alpha + beta + 135.0 - deg(hd[1].atan2(hh));
    Angles {
        base,
        lower: alpha,
        upper: beta,
        head: -head_angle,
    }
}

/// `ArmInteractionPoint.getInteractionPositionVector` and `getInteractionDirection`.
fn interaction(
    host: &dyn mod_api::Host,
    level: mod_api::LevelRef,
    p: &arm::Point,
) -> ([f32; 3], Dir) {
    let b = [p.pos[0] as f32, p.pos[1] as f32, p.pos[2] as f32];
    let facing = || {
        level
            .block_property(host, p.pos, "facing")
            .and_then(|f| Dir::parse(&f))
    };
    match p.kind {
        arm::Kind::Depot | arm::Kind::Saw | arm::Kind::Belt => {
            ([b[0] + 0.5, b[1] + 14.0 / 16.0, b[2] + 0.5], Dir::Down)
        }
        arm::Kind::Chute | arm::Kind::Jukebox => ([b[0] + 0.5, b[1] + 1.0, b[2] + 0.5], Dir::Down),
        arm::Kind::Funnel => {
            let f = facing().unwrap_or(Dir::Up);
            let n = f.normal();
            (
                [
                    b[0] + 0.5 - n[0] as f32 * 0.15,
                    b[1] + 0.5 - n[1] as f32 * 0.15,
                    b[2] + 0.5 - n[2] as f32 * 0.15,
                ],
                f.opposite(),
            )
        }
        arm::Kind::Deployer => {
            let f = facing().unwrap_or(Dir::Down);
            let n = f.normal();
            (
                [
                    b[0] + 0.5 + n[0] as f32 * 0.5,
                    b[1] + 0.5 + n[1] as f32 * 0.5,
                    b[2] + 0.5 + n[2] as f32 * 0.5,
                ],
                f.opposite(),
            )
        }
        arm::Kind::CrushingWheels => ([b[0] + 0.5, b[1] + 1.0, b[2] + 0.5], Dir::Down),
        _ => ([b[0] + 0.5, b[1] + 0.5, b[2] + 0.5], Dir::Down),
    }
}

/// What the client remembers of an arm between its updates (`previousTarget`).
#[derive(Clone, Copy)]
struct Seen {
    phase: arm::Phase,
    index: i32,
    previous: Angles,
    previous_base: f32,
    current: Angles,
    since: f64,
}

static SEEN: Mutex<Option<HashMap<[i32; 3], Seen>>> = Mutex::new(None);

fn angle_lerp(t: f32, from: f32, to: f32) -> f32 {
    let mut d = (to - from).rem_euclid(360.0);
    if d > 180.0 {
        d -= 360.0;
    }
    from + d * t
}

fn lerp(t: f32, a: f32, b: f32) -> f32 {
    a + (b - a) * t
}

/// `ArmRenderer.renderSafe`.
pub fn draw_arm(
    host: &dyn mod_api::ClientHost,
    models: &Models,
    pos: [i32; 3],
    ceiling: bool,
    nbt: &Compound,
    draw: &mut dyn BlockEntityDrawContext,
) {
    let speed = get_f32(nbt, SPEED);
    // The cog turns with the network, about y.
    if let Some(cog) = models.get("arm_cog", Dir::Up) {
        let phase = if (pos[0] + pos[2]).rem_euclid(2) == 0 {
            22.5
        } else {
            0.0
        };
        draw.spin([0.0, 1.0, 0.0], [0.5, 0.5, 0.5], speed * 0.3, phase);
        let _ = draw.terrain_model(cog, TerrainModelOptions::default());
        draw.still();
    }
    let Some(level) = host.level(host.dimension()) else {
        return;
    };
    let phase = arm::Phase::of(nbt);
    let index = get_i32(nbt, arm::INDEX);
    let points = arm::read_points(nbt, pos);
    let inputs: Vec<_> = points.iter().filter(|p| p.take).collect();
    let outputs: Vec<_> = points.iter().filter(|p| !p.take).collect();
    let targeted = |phase: arm::Phase, index: i32| -> Option<Angles> {
        let i = usize::try_from(index).ok()?;
        let p = match phase {
            arm::Phase::MoveToInput => inputs.get(i)?,
            arm::Phase::MoveToOutput => outputs.get(i)?,
            _ => return None,
        };
        let (at, claw) = interaction(host, level, p);
        Some(target_angles(pos, at, claw, ceiling))
    };
    let now = draw.game_time() as f64 + draw.partial() as f64;
    let seen = {
        let mut all = SEEN.lock().unwrap();
        let all = all.get_or_insert_with(HashMap::new);
        let entry = all.entry(pos).or_insert(Seen {
            phase,
            index,
            previous: REST,
            previous_base: 0.0,
            current: targeted(phase, index).unwrap_or(REST),
            since: now - 1000.0,
        });
        if entry.phase != phase || entry.index != index {
            // `read`: the point it was going to becomes where it comes from.
            let was = targeted(entry.phase, entry.index);
            entry.previous = was.unwrap_or(REST);
            if let Some(w) = was {
                entry.previous_base = w.base;
            }
            entry.phase = phase;
            entry.index = index;
            entry.since = now;
        }
        entry.current = targeted(phase, index).unwrap_or(REST);
        *entry
    };
    // `tickMovementProgress`, from when the target changed.
    let step = speed.abs().min(256.0) / 1024.0;
    let progress = ((now - seen.since) as f32 * step).clamp(0.0, 1.0);
    let moving = progress < 1.0 && step > 0.0;
    let has_target = targeted(phase, index).is_some();
    let base = angle_lerp(
        progress,
        seen.previous_base,
        if has_target {
            seen.current.base
        } else {
            seen.previous_base
        },
    );
    let (from, to) = if progress < 0.5 {
        (seen.previous, REST)
    } else {
        (REST, if has_target { seen.current } else { REST })
    };
    let t = if progress >= 1.0 {
        1.0
    } else {
        (progress % 0.5) * 2.0
    };
    let lower = lerp(t, from.lower, to.lower);
    let upper = lerp(t, from.upper, to.upper);
    let head = angle_lerp(t, from.head % 360.0, to.head % 360.0);

    let x = [1.0, 0.0, 0.0];
    let o = [0.0, 0.0, 0.0];
    draw.push();
    draw.translate([0.5, 0.5, 0.5]);
    if ceiling {
        draw.rotate_about(x, 180.0, o);
    }
    let part = |draw: &mut dyn BlockEntityDrawContext, name: &str| {
        if let Some(m) = models.get(name, Dir::Up) {
            let _ = draw.terrain_model(m, TerrainModelOptions::default());
        }
    };
    draw.translate([0.0, 4.0 / 16.0, 0.0]);
    draw.rotate_about([0.0, 1.0, 0.0], base, o);
    part(draw, "arm_base");
    draw.translate([0.0, 2.0 / 16.0, 0.0]);
    draw.rotate_about(x, lower, o);
    part(draw, "arm_lower_body");
    draw.translate([0.0, 0.0, -14.0 / 16.0]);
    draw.rotate_about(x, upper - 180.0, o);
    part(draw, "arm_upper_body");
    draw.translate([0.0, 0.0, -15.0 / 16.0]);
    draw.rotate_about(x, head - 45.0, o);
    if ceiling {
        draw.rotate_about([0.0, 0.0, 1.0], 180.0, o);
    }
    part(draw, "arm_claw_base");
    if ceiling {
        draw.rotate_about([0.0, 0.0, 1.0], 180.0, o);
    }
    let held = arm::held_stack(host, nbt);
    let block_item = held
        .as_ref()
        .is_some_and(|s| host.block_key(&s.item().id(host)).is_some());
    for flip in [1.0f32, -1.0] {
        draw.push();
        let grip = if held.is_some() {
            if block_item { 3.0 / 16.0 } else { 5.0 / 64.0 }
        } else {
            1.0 / 16.0
        };
        draw.translate([0.0, -flip * grip, -6.0 / 16.0]);
        part(
            draw,
            if flip > 0.0 {
                "arm_claw_grip_lower"
            } else {
                "arm_claw_grip_upper"
            },
        );
        draw.pop();
    }
    if let Some(stack) = held {
        let scale = if block_item { 0.5 } else { 0.625 };
        draw.rotate_about(x, 90.0, o);
        draw.translate([0.0, if block_item { -9.0 } else { -10.0 } / 16.0, 0.0]);
        draw.scale([scale, scale, scale]);
        draw.item(&stack, ItemDisplayContext::Fixed, None, 0);
    }
    draw.pop();
    if !moving {
        draw.keep();
    }
}

/// `DeployerRenderer`: the shaft turns, the pole and hand move out and back with the cycle.
pub fn draw_deployer(
    host: &dyn mod_api::ClientHost,
    models: &Models,
    pos: [i32; 3],
    facing: Dir,
    along_first: bool,
    nbt: &Compound,
    draw: &mut dyn BlockEntityDrawContext,
) {
    let speed = get_f32(nbt, SPEED);
    let state = deployer::State::of(nbt);
    let timer = get_i32(nbt, deployer::TIMER) as f32;
    let timer_speed = deployer::timer_speed(speed) as f32;
    let punching = deployer::punching(nbt);
    let held = deployer::held(host, nbt);
    let pose = if punching {
        "deployer_hand_punching"
    } else if held.is_none() {
        "deployer_hand_pointing"
    } else {
        "deployer_hand_holding"
    };
    // `getHandOffset`: the client counts the timer down between updates.
    let since = (draw.partial()) * timer_speed;
    let progress = match state {
        deployer::State::Expanding => 1.0 - (timer - since) / 1000.0,
        deployer::State::Retracting => (timer - since) / 1000.0,
        deployer::State::Waiting => 0.0,
    };
    let hand_len = match pose {
        "deployer_hand_pointing" => 0.0,
        "deployer_hand_holding" => 4.0 / 16.0,
        _ => 3.0 / 16.0,
    };
    let reach = get_f32(nbt, deployer::REACH);
    let distance = (progress.clamp(0.0, 1.0) * (reach + hand_len)).min(21.0 / 16.0);
    let n = facing.normal();
    let offset = [
        n[0] as f32 * distance,
        n[1] as f32 * distance,
        n[2] as f32 * distance,
    ];
    let y_rot = match facing {
        Dir::South | Dir::Up | Dir::Down => 0.0,
        Dir::North => 180.0,
        Dir::East => 90.0,
        Dir::West => 270.0,
    };
    let x_rot = match facing {
        Dir::Up => 270.0,
        Dir::Down => 90.0,
        _ => 0.0,
    };
    // The deployer is a full block: its own light is dark; its hand is lit by what is in front.
    front_light(host, pos, facing, draw);
    let c = [0.5, 0.5, 0.5];
    for (name, axis_matters) in [("deployer_pole", true), (pose, false)] {
        let Some(m) = models.get(name, Dir::Up) else {
            continue;
        };
        draw.push();
        draw.translate(offset);
        draw.rotate_about([0.0, 1.0, 0.0], y_rot, c);
        draw.rotate_about([1.0, 0.0, 0.0], x_rot, c);
        if axis_matters && (along_first ^ (facing.axis() == crate::kinetics::geometry::Axis::Z)) {
            draw.rotate_about([0.0, 0.0, 1.0], 90.0, c);
        }
        let _ = draw.terrain_model(m, TerrainModelOptions::default());
        draw.pop();
    }
    if let Some(stack) = held {
        draw.push();
        draw.translate([0.5 + offset[0], 0.5 + offset[1], 0.5 + offset[2]]);
        draw.rotate_about([0.0, 1.0, 0.0], y_rot + 180.0, [0.0; 3]);
        draw.rotate_about(
            [1.0, 0.0, 0.0],
            match facing {
                Dir::Up => 90.0,
                Dir::Down => 270.0,
                _ => 0.0,
            },
            [0.0; 3],
        );
        draw.translate([0.0, 0.0, -11.0 / 16.0]);
        if punching {
            draw.translate([0.0, 1.0 / 8.0, -1.0 / 16.0]);
        }
        let block_item = host.block_key(&stack.item().id(host)).is_some();
        let s = if punching {
            0.75
        } else if block_item {
            0.75 - 1.0 / 64.0
        } else {
            0.5
        };
        draw.scale([s, s, s]);
        draw.item(
            &stack,
            if punching {
                ItemDisplayContext::ThirdPersonRightHand
            } else {
                ItemDisplayContext::Fixed
            },
            None,
            0,
        );
        draw.pop();
    }
    if state == deployer::State::Waiting {
        draw.keep();
    }
}

/// `BeltModel` with a casing: the horizontal casing models, andesite retextured as Create's sprite
/// shift does; other slopes draw the block's own (brass) casing model.
pub fn draw_belt_casing(
    models: &Models,
    state: mod_api::BlockState,
    props: &[(&str, String)],
    nbt: &Compound,
    draw: &mut dyn BlockEntityDrawContext,
) {
    let get = |k: &str| props.iter().find(|(n, _)| *n == k).map(|(_, v)| v.as_str());
    let andesite = matches!(nbt.get(&crate::logistics::belt::CASING.into()),
        Some(mod_api::Tag::String(s)) if s.to_string_lossy() == "ANDESITE");
    let facing = get("facing").and_then(Dir::parse).unwrap_or(Dir::North);
    if get("slope") == Some("horizontal") {
        let part = get("part").unwrap_or("middle");
        let name = format!(
            "belt_casing_{}_{part}",
            if andesite { "andesite" } else { "brass" }
        );
        // The blockstate turns these from south (`y` 270 for east).
        let turn = match facing {
            Dir::South => 0.0,
            Dir::West => 270.0,
            Dir::North => 180.0,
            _ => 90.0,
        };
        if let Some(m) = models.get(&name, Dir::Up) {
            draw.push();
            draw.rotate_about([0.0, 1.0, 0.0], turn, [0.5, 0.5, 0.5]);
            let _ = draw.terrain_model(m, TerrainModelOptions::default());
            draw.pop();
        }
        return;
    }
    let owned: Vec<(&str, &str)> = props.iter().map(|(k, v)| (*k, v.as_str())).collect();
    draw.block(state.block(), &owned);
}

/// Light what is drawn next with the light in front of a full block (`facing`): the block's own
/// position is dark inside it, and parts sticking out of it (a deployer's hand, a bearing's top)
/// would draw black. Create's blocks are see-through to light (`noOcclusion`), so a block in
/// front (the block a bearing carries, put back) doesn't darken them: each layer takes the
/// brighter of the front and one less than the brightest other neighbour.
pub fn front_light(
    host: &dyn mod_api::ClientHost,
    pos: [i32; 3],
    facing: Dir,
    draw: &mut dyn BlockEntityDrawContext,
) {
    let Some(level) = host.level(host.dimension()) else {
        return;
    };
    let get =
        |layer, at: [i32; 3]| level.brightness(host, layer, at).unwrap_or(0).clamp(0, 15) as u32;
    let lit = |layer| {
        Dir::ALL
            .into_iter()
            .map(|d| {
                let n = d.normal();
                let at = [pos[0] + n[0], pos[1] + n[1], pos[2] + n[2]];
                let v = get(layer, at);
                if d == facing { v } else { v.saturating_sub(1) }
            })
            .max()
            .unwrap_or(0)
    };
    let sky = lit(mod_api::LightLayer::Sky);
    let block = lit(mod_api::LightLayer::Block);
    draw.set_light((sky * 16) | ((block * 16) << 8));
}

/// `FilteringRenderer.renderOnBlockEntity`: each filter in its slot, as
/// `ValueBoxRenderer.renderItemIntoValueBox` draws it (half the box, a flat item half again and
/// pushed in).
pub fn draw_filters(host: &dyn mod_api::ClientHost, event: &mut mod_api::BlockEntitySubmitEvent<'_>) {
    let Some(level) = host.level(host.dimension()) else {
        return;
    };
    let pos = event.pos;
    let draws = crate::logistics::value_box::filter_draws(host, level, pos, &event.entity.nbt);
    if draws.is_empty() {
        return;
    }
    let draw = &mut *event.draw;
    for d in draws {
        let Some(stack) = mod_api::ItemStack::from_nbt(host, &d.filter) else {
            continue;
        };
        front_light(host, pos, d.side, draw);
        draw.push();
        draw.translate([d.offset[0] as f32, d.offset[1] as f32, d.offset[2] as f32]);
        for (axis, deg) in &d.rotations {
            draw.rotate_about(*axis, *deg, [0.0; 3]);
        }
        draw.scale([0.5, 0.5, 0.5]);
        let block_item = host.block_key(&stack.item().id(host)).is_some();
        let s = if block_item { 1.0 } else { 0.5 } + 1.0 / 64.0;
        draw.scale([s, s, s]);
        if !block_item {
            draw.translate([0.0, 0.0, -0.15]);
        }
        draw.item(&stack, ItemDisplayContext::Fixed, None, 0);
        draw.pop();
    }
}

/// `SawRenderer.renderItems`: what an upward saw holds, lying on its blade, moving across it as
/// the recipe runs (the input in the first half, the results in the second).
pub fn draw_saw_items(host: &dyn mod_api::ClientHost, event: &mut mod_api::BlockEntitySubmitEvent<'_>) {
    use crate::processing::saw;
    let Some(level) = host.level(host.dimension()) else {
        return;
    };
    let pos = event.pos;
    if level.block(host, pos).map(|b| b.id(host)).as_deref() != Some("create:mechanical_saw")
        || level.block_property(host, pos, "facing").as_deref() != Some("up")
    {
        return;
    }
    let nbt = &event.entity.nbt;
    let stacks = saw::read(host, nbt);
    if stacks.is_empty() {
        return;
    }
    let along_z = level.block_property(host, pos, "axis_along_first").as_deref() != Some("true");
    let speed = get_f32(nbt, SPEED);
    let duration = get_f32(nbt, saw::DURATION);
    let applied = crate::kinetics::world::get_bool(nbt, saw::APPLIED);
    let moving = duration != 0.0;
    let mut offset = if moving { get_f32(nbt, saw::REMAINING) / duration } else { 0.0 };
    let processing = (speed.abs() / 32.0).clamp(1.0, 128.0);
    let partial = event.draw.partial();
    if moving {
        offset = (offset + (-partial + 0.5) * processing / duration).clamp(0.125, 1.0);
        if !applied {
            offset += 1.0;
        }
        offset /= 2.0;
    }
    if speed == 0.0 {
        offset = 0.5;
    }
    if (speed < 0.0) ^ along_z {
        offset = 1.0 - offset;
    }
    let outputs = if applied { stacks.len() } else { 0 };
    let draw = &mut *event.draw;
    draw.push();
    if along_z {
        draw.rotate_about([0.0, 1.0, 0.0], 90.0, [0.0; 3]);
    }
    draw.translate([if outputs <= 1 { 0.5 } else { 0.25 }, 0.0, offset]);
    draw.translate([if along_z { -1.0 } else { 0.0 }, 0.0, 0.0]);
    for (i, stack) in stacks.iter().enumerate() {
        let block_item = host.block_key(&stack.item().id(host)).is_some();
        draw.push();
        draw.translate([0.0, if block_item { 0.925 } else { 0.8125 }, 0.0]);
        if applied && outputs > 1 {
            draw.translate([0.5 / (outputs - 1) as f32 * i as f32, 0.0, 0.0]);
        }
        draw.scale([0.5, 0.5, 0.5]);
        draw.rotate_about([1.0, 0.0, 0.0], 90.0, [0.0; 3]);
        draw.item(stack, ItemDisplayContext::Fixed, None, 0);
        draw.pop();
    }
    draw.pop();
}

/// `MechanicalCrafterRenderer.renderItems`: the crafter's item (or the grid it gathers while
/// crafting, half a block apart) lying on its front face.
pub fn draw_crafter_items(host: &dyn mod_api::ClientHost, event: &mut mod_api::BlockEntitySubmitEvent<'_>) {
    let Some(block) = host.block_state_string(event.state) else { return };
    if !block.starts_with("create:mechanical_crafter") {
        return;
    }
    let shown = crate::processing::crafter::shown(host, &event.entity.nbt);
    if shown.is_empty() {
        return;
    }
    let facing = block
        .split(['[', ',', ']'])
        .find_map(|kv| kv.strip_prefix("facing="))
        .and_then(Dir::parse)
        .unwrap_or(Dir::North);
    // Turn +z (south) to the facing.
    let yaw = match facing {
        Dir::South => 0.0,
        Dir::West => 270.0,
        Dir::North => 180.0,
        _ => 90.0,
    };
    let draw = &mut *event.draw;
    draw.push();
    draw.rotate_about([0.0, 1.0, 0.0], yaw, [0.5, 0.5, 0.5]);
    for ((x, y), stack) in &shown {
        draw.push();
        draw.translate([0.5 - *x as f32 * 0.5, 0.5 + *y as f32 * 0.5, 1.0 + 1.0 / 64.0]);
        draw.scale([0.5, 0.5, 0.5]);
        draw.item(stack, ItemDisplayContext::Fixed, None, 0);
        draw.pop();
    }
    draw.pop();
}

/// `Pointing.getXRotation`.
fn pointing_x_rotation(pointing: &str) -> f32 {
    match pointing {
        "left" => 270.0,
        "down" => 180.0,
        "right" => 90.0,
        _ => 0.0,
    }
}

/// `AngleHelper.horizontalAngle`.
fn horizontal_angle(facing: Dir) -> f32 {
    match facing {
        Dir::South => 0.0,
        Dir::North => 180.0,
        Dir::West => -90.0,
        Dir::East => 90.0,
        _ => 0.0,
    }
}

fn prop<'a>(state: &'a str, key: &str) -> Option<&'a str> {
    state.split(['[', ',', ']']).find_map(|kv| kv.strip_prefix(key)?.strip_prefix('='))
}

/// `MechanicalCrafterRenderer.renderFast`'s parts: the lid while it is covered or busy, the belt
/// towards a crafter it hands its items to (`isValidTarget`), else the arrow; each turned to the
/// facing and the arrow's pointing (`renderAndTransform`). The cog is drawn with the kinetic parts.
pub fn draw_crafter_parts(host: &dyn mod_api::ClientHost, models: &Models, event: &mut mod_api::BlockEntitySubmitEvent<'_>) {
    use crate::processing::crafter::{self, Phase};
    let Some(state) = host.block_state_string(event.state) else { return };
    if !state.starts_with("create:mechanical_crafter") {
        return;
    }
    let facing = prop(&state, "facing").and_then(Dir::parse).unwrap_or(Dir::North);
    let pointing = prop(&state, "pointing").unwrap_or("up");
    let phase = Phase::of(&event.entity.nbt);
    let covered = crate::kinetics::world::get_bool(&event.entity.nbt, crafter::COVER);
    let lid = covered || !matches!(phase, Phase::Idle | Phase::Crafting | Phase::Inserting);
    // `isValidTarget`: a crafter facing the same way whose arrow doesn't point back.
    let target = crafter::target_dir(facing, pointing);
    let n = target.normal();
    let at = [event.pos[0] + n[0], event.pos[1] + n[1], event.pos[2] + n[2]];
    let belt = host
        .local_player()
        .and_then(|p| p.level(host))
        .and_then(|level| level.block_state(host, at))
        .and_then(|s| host.block_state_string(s))
        .is_some_and(|other| {
            other.starts_with("create:mechanical_crafter[")
                && prop(&other, "facing").and_then(Dir::parse) == Some(facing)
                && (pointing_x_rotation(prop(&other, "pointing").unwrap_or("up")) - pointing_x_rotation(pointing)).abs()
                    != 180.0
        });
    let c = [0.5, 0.5, 0.5];
    let draw = &mut *event.draw;
    draw.push();
    front_light(host, event.pos, facing, draw);
    draw.rotate_about([0.0, 1.0, 0.0], horizontal_angle(facing) + 90.0, c);
    draw.rotate_about([1.0, 0.0, 0.0], pointing_x_rotation(pointing), c);
    let mut parts = Vec::new();
    if lid {
        parts.push("crafter_lid");
    }
    if belt {
        parts.extend(["crafter_belt", "crafter_belt_frame"]);
    } else {
        parts.push("crafter_arrow");
    }
    for part in parts {
        if let Some(m) = models.get(part, Dir::Up) {
            let _ = draw.terrain_model(m, TerrainModelOptions::default());
        }
    }
    draw.pop();
}
