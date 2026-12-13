//! Bogeys (`AbstractBogeyBlock`, `StandardBogeyBlock`, `AbstractBogeyBlockEntity`,
//! `BogeyBlockEntityRenderer`, `BogeyStyle.render`, `StandardBogeyRenderer`): the small and large
//! standard bogeys. Only Create's standard style exists, so a wrench never changes the style
//! (`AllBogeyStyles.BOGEY_STYLES.size() > 1` is false); it turns a small bogey into a large one and
//! back (`getRotatedBlockState` over `BOGEYS`), keeping its `BogeyData`.

use mod_api::{
    BlockEntityPart, BlockEntitySubmitEvent, BlockEntityUpdateTagEvent, BlockPart, ClientHost, Compound, Host,
    InteractionResult, LevelRef, ServerHost, Tag, TerrainModelOptions,
};

use crate::kinetics::geometry::Dir;

pub const SMALL: &str = "create:small_bogey";
pub const LARGE: &str = "create:large_bogey";
/// `AbstractBogeyBlock.BOGEYS`: the cycle a wrench walks.
pub const BOGEYS: [&str; 2] = [SMALL, LARGE];
pub const STANDARD_STYLE: &str = "create:standard";
pub const BOGEY_DATA: &str = "BogeyData";

pub fn is_bogey(id: &str) -> bool {
    BOGEYS.contains(&id)
}

/// `getWheelPointSpacing`.
pub fn wheel_point_spacing(_id: &str) -> f64 {
    2.0
}

/// `getWheelRadius`.
pub fn wheel_radius(id: &str) -> f64 {
    if id == LARGE { 12.5 / 16.0 } else { 6.5 / 16.0 }
}

/// `allowsSingleBogeyCarriage`.
pub fn allows_single_bogey_carriage(_id: &str) -> bool {
    true
}

/// `getBogeyData`: the block entity's data, or the default (`createBogeyData`).
pub fn bogey_data(nbt: Option<&Compound>) -> Compound {
    let mut data = match nbt.and_then(|n| n.get(&BOGEY_DATA.into())) {
        Some(Tag::Compound(c)) if c.contains_key(&"BogeyStyle".into()) => c.clone(),
        _ => Compound::new(),
    };
    if !data.contains_key(&"BogeyStyle".into()) {
        data.insert("BogeyStyle".into(), Tag::String(STANDARD_STYLE.into()));
        data.insert("UpsideDown".into(), Tag::Byte(0));
    }
    data
}

/// The state of bogey `id` along `axis` (`getMatchingBogey`), keeping `waterlogged`.
pub fn state(host: &dyn Host, id: &str, axis: &str, waterlogged: bool) -> Option<mod_api::BlockState> {
    host.block_state_id(&format!("{id}[axis={axis},waterlogged={waterlogged}]"))
}

/// `getNextSize` / the wrench's `getRotatedBlockState`: the other bogey of the cycle, with
/// `axis` and `waterlogged` kept, and its `BogeyData` carried over. True when it changed.
pub fn cycle_size(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> bool {
    let Some(id) = level.block(&*host, pos).map(|b| b.id(&*host)) else { return false };
    let Some(i) = BOGEYS.iter().position(|b| *b == id) else { return false };
    let next = BOGEYS[(i + 1) % BOGEYS.len()];
    let axis = level.block_property(&*host, pos, "axis").unwrap_or_else(|| "x".into());
    let wet = level.block_property(&*host, pos, "waterlogged").as_deref() == Some("true");
    let old = host.block_entity(level, pos).and_then(|e| e.data(&*host));
    let data = bogey_data(old.as_ref());
    let Some(new) = state(&*host, next, &axis, wet) else { return false };
    let _ = level.set_block(host, pos, new, mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS);
    if let Some(entity) = host.block_entity(level, pos) {
        let mut write = Compound::new();
        write.insert(BOGEY_DATA.into(), Tag::Compound(data));
        let _ = entity.merge_data(host, write);
    }
    crate::fx::play_at_block(host, level, crate::fx::sounds::WRENCH_ROTATE, pos, 1.0, 1.0);
    true
}

/// The wrench on a bogey (`IWrenchable.onWrenched` → `getRotatedBlockState`).
pub fn wrench(host: &mut dyn ServerHost, click: &mod_api::BlockClick<'_>) -> Option<InteractionResult> {
    let level = host.level(click.dimension.key().id())?;
    let id = level.block(&*host, click.pos)?.id(&*host);
    if !is_bogey(&id) || crate::wrench::sneaking(&*host, click.player_entity_id) {
        return None;
    }
    cycle_size(host, level, click.pos).then_some(InteractionResult::Success)
}

/// The bogey block entity (`StandardBogeyBlockEntity`).
pub struct BogeyEntity;

#[mod_api::horizon_part]
impl BlockPart for BogeyEntity {}

#[mod_api::horizon_part]
impl BlockEntityPart for BogeyEntity {
    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let mut tag = Compound::new();
        tag.insert(BOGEY_DATA.into(), Tag::Compound(bogey_data(Some(&event.entity.nbt))));
        Some(tag)
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let Some(level) = host.level(host.dimension()) else { return };
        let carried = crate::contraptions::carried_by(&event.entity.nbt).is_some();
        let (id, axis) = if carried {
            // On a carriage: the carried block's state isn't in the level; the data says which.
            let id = match event.entity.nbt.get(&"HorizonBogeyType".into()) {
                Some(Tag::String(s)) => s.to_string_lossy(),
                _ => SMALL.to_owned(),
            };
            let axis = match event.entity.nbt.get(&"HorizonBogeyAxis".into()) {
                Some(Tag::String(s)) => s.to_string_lossy(),
                _ => "z".to_owned(),
            };
            (id, axis)
        } else {
            let Some(id) = level.block(host, event.pos).map(|b| b.id(host)) else { return };
            (id, level.block_property(host, event.pos, "axis").unwrap_or_else(|| "x".into()))
        };
        if !is_bogey(&id) {
            return;
        }
        // On a moving carriage (T4): turned under it on curves, wheels rolling.
        let partial = event.draw.partial();
        let turn = if carried { crate::trains::motion::carried_bogey(host, &event.entity.nbt, event.pos, &id, partial) } else { None };
        match turn {
            Some((yaw, pitch, wheel)) => {
                event.draw.push();
                event.draw.rotate_about(Y, yaw, [0.5, 0.0, 0.5]);
                // Pitch about the carriage's sideways axis: x for a track along z, z along x.
                let side = if axis == "x" { Z } else { X };
                let sign = if axis == "x" { 1.0 } else { -1.0 };
                event.draw.rotate_about(side, sign * pitch, [0.5, 0.0, 0.5]);
                draw(event.draw, &id, axis == "x", wheel);
                event.draw.pop();
            }
            None => draw(event.draw, &id, axis == "x", 0.0),
        }
        if !carried {
            event.draw.keep();
        }
    }

    fn block_entity_render_bounding_box(&self, _: &dyn ClientHost, event: &mut mod_api::BlockEntityRenderBoundingBoxEvent<'_>) {
        // `createRenderBoundingBox().inflate(2)`.
        for (dst, src) in event.bounds.iter_mut().zip([-2.0f32, -2.0, -2.0, 3.0, 3.0, 3.0]) {
            *dst = src;
        }
    }
}


fn part(name: &str, dir: Dir) -> Option<mod_api::ModelRef> {
    crate::features::shared().models.get(name, dir)
}

fn model(draw: &mut dyn mod_api::BlockEntityDrawContext, name: &str, dir: Dir) {
    if let Some(m) = part(name, dir) {
        let _ = draw.terrain_model(m, TerrainModelOptions::default());
    }
}

const X: [f32; 3] = [1.0, 0.0, 0.0];
const Y: [f32; 3] = [0.0, 1.0, 0.0];
const Z: [f32; 3] = [0.0, 0.0, 1.0];
const CENTRE: [f32; 3] = [0.5, 0.5, 0.5];
/// `scale(0.9980469F)`.
const NUDGE: f32 = 0.998_046_9;

/// `BogeyBlockEntityRenderer.renderSafe` → `BogeyStyle.render` → `StandardBogeyRenderer`: the
/// bogey of block `id` in the block's frame, its track along x when `along_x`, its wheels turned
/// by `wheel_angle` degrees.
pub fn draw(draw: &mut dyn mod_api::BlockEntityDrawContext, id: &str, along_x: bool, wheel_angle: f32) {
    draw.push();
    draw.translate([0.5, 0.5, 0.5]);
    if along_x {
        draw.rotate_about(Y, 90.0, [0.0; 3]);
    }
    draw.translate([0.0, -1.507_812_5, 0.0]);
    // `StandardBogeyRenderer.render`: two shafts across the track (axis z).
    for i in [0.0f32, 1.0] {
        draw.push();
        draw.translate([-0.5, 0.25, -i]);
        draw.rotate_about(Z, wheel_angle, CENTRE);
        model(draw, "bogey_shaft", Dir::South);
        draw.pop();
    }
    if id == LARGE {
        // `Large.render`.
        for i in [0.0f32, 1.0] {
            draw.push();
            draw.translate([-0.5, 0.25, 0.5 - i * 2.0]);
            draw.rotate_about(X, wheel_angle, CENTRE);
            model(draw, "bogey_shaft", Dir::East);
            draw.pop();
        }
        draw.push();
        draw.scale([NUDGE; 3]);
        model(draw, "bogey_drive", Dir::Up);
        model(draw, "bogey_drive_belt", Dir::Up);
        draw.pop();
        draw.push();
        draw.translate([0.0, 0.0, 0.25 * (wheel_angle.to_radians()).sin()]);
        model(draw, "bogey_drive_piston", Dir::Up);
        draw.pop();
        draw.push();
        draw.translate([0.0, 1.0, 0.0]);
        draw.rotate_about(X, wheel_angle, [0.0; 3]);
        model(draw, "bogey_drive_wheel", Dir::Up);
        draw.pop();
        draw.push();
        draw.translate([0.0, 1.0, 0.0]);
        draw.rotate_about(X, wheel_angle, [0.0; 3]);
        draw.translate([0.0, 0.25, 0.0]);
        draw.rotate_about(X, -wheel_angle, [0.0; 3]);
        model(draw, "bogey_drive_wheel_pin", Dir::Up);
        draw.pop();
    } else {
        // `Small.render`.
        draw.push();
        draw.scale([NUDGE; 3]);
        model(draw, "bogey_frame", Dir::Up);
        draw.pop();
        for side in [1.0f32, -1.0] {
            draw.push();
            draw.translate([0.0, 0.75, side]);
            draw.rotate_about(X, wheel_angle, [0.0; 3]);
            model(draw, "bogey_wheel", Dir::Up);
            draw.pop();
        }
    }
    draw.pop();
}
