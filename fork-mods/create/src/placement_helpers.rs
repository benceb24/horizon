//! Create's placement helpers (`PlacementHelpers`, `IPlacementHelper`): holding a shaft or a
//! cogwheel over a block it can extend, a click places it where Create's helper says instead of
//! against the face clicked, and the client shows where it will go.
//!
//! - `ShaftBlock.PlacementHelper` (`PoleHelper`): a shaft or cogwheel item used on a shaft goes
//!   at the end of the line of shafts and cogwheels along its axis, on the side nearer the hit,
//!   within `placementAssistRange` (12).
//! - `CogwheelBlockItem.SmallCogHelper`: a cogwheel on a cogwheel goes beside it on the same
//!   axis (the face nearest the hit first); on a large cogwheel, diagonally beside it
//!   (`DiagonalCogHelper`).
//! - `CogwheelBlockItem.LargeCogHelper`: a large cogwheel on a large cogwheel goes diagonally
//!   across it on the axis of the side it is placed towards; on a cogwheel, diagonally beside it.
//! - `IntegratedSmallCogHelper` / `IntegratedLargeCogHelper`: cogwheels next to blocks with a
//!   cog of their own (mixers, encased cogwheels, pumps, crafters...).
//! - `SpeedControllerBlock.PlacementHelper`: a large cogwheel on a rotation speed controller
//!   goes on top of it, across its axis.
//! - `PistonExtensionPoleBlock.PlacementHelper` (`PoleHelper`): a piston extension pole used on
//!   one goes at the end of the line of poles along its facing's axis, facing as the one clicked.
//!
//! None of them help while sneaking (`isShiftKeyDown`), and a click on the cogwheel's own shaft
//! (`hitOnShaft`) is left to the block.

use mod_api::{Host, LevelRef};

use crate::kinetics::geometry::{Axis, Dir};
use crate::kinetics::kinds::Desc;
use crate::kinetics::world::describe_state;

/// `placementAssistRange`.
pub const RANGE: i32 = 12;

/// Where a helper puts the held block: its position and axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Offset {
    pub pos: [i32; 3],
    pub axis: Axis,
}

/// The block items helpers place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
    Shaft,
    Cog,
    LargeCog,
    Pole,
}

impl Held {
    pub fn of(item: &str) -> Option<Held> {
        match item {
            "create:shaft" => Some(Held::Shaft),
            "create:cogwheel" => Some(Held::Cog),
            "create:large_cogwheel" => Some(Held::LargeCog),
            "create:piston_extension_pole" => Some(Held::Pole),
            _ => None,
        }
    }

    pub fn block(self) -> &'static str {
        match self {
            Held::Shaft => "create:shaft",
            Held::Cog => "create:cogwheel",
            Held::LargeCog => "create:large_cogwheel",
            Held::Pole => "create:piston_extension_pole",
        }
    }

    /// The place sound of its block (`SoundType`): stone for shafts, wood for cogwheels.
    pub fn place_sound(self) -> &'static str {
        match self {
            Held::Shaft => "minecraft:block.stone.place",
            Held::Pole => "minecraft:block.scaffolding.place",
            _ => "minecraft:block.wood.place",
        }
    }
}

/// What the helpers read of the world.
pub trait View {
    fn desc(&self, pos: [i32; 3]) -> Option<Desc>;
    fn id(&self, pos: [i32; 3]) -> String;
    /// `canBeReplaced`.
    fn replaceable(&self, pos: [i32; 3]) -> bool;
    /// The block's `axis` property, if it has one.
    fn axis_property(&self, pos: [i32; 3]) -> Option<Axis>;
    /// The `facing` (or `horizontal_facing`) property, if it has one.
    fn facing_property(&self, pos: [i32; 3]) -> Option<Dir>;
}

/// The world through a host.
pub struct HostView<'a> {
    pub host: &'a dyn Host,
    pub level: LevelRef,
}

impl View for HostView<'_> {
    fn desc(&self, pos: [i32; 3]) -> Option<Desc> {
        describe_state(self.host, self.level.block_state(self.host, pos)?)
    }

    fn id(&self, pos: [i32; 3]) -> String {
        crate::contraptions::id_at(self.host, self.level, pos)
    }

    fn replaceable(&self, pos: [i32; 3]) -> bool {
        let id = self.id(pos);
        crate::fluids::pipes::replaceable(self.host, self.level, pos, &id)
    }

    fn axis_property(&self, pos: [i32; 3]) -> Option<Axis> {
        Axis::parse(&self.level.block_property(self.host, pos, "axis")?)
    }

    fn facing_property(&self, pos: [i32; 3]) -> Option<Dir> {
        Dir::parse(&self.level.block_property(self.host, pos, "facing")?)
    }
}

fn add(p: [i32; 3], d: Dir) -> [i32; 3] {
    let n = d.normal();
    [p[0] + n[0], p[1] + n[1], p[2] + n[2]]
}

/// `IPlacementHelper.orderedByDistance`: the directions `keep` lets through, nearest the hit
/// (seen from the block's centre) first.
fn ordered(pos: [i32; 3], hit: [f64; 3], keep: impl Fn(Dir) -> bool) -> Vec<Dir> {
    let c = [
        hit[0] - (f64::from(pos[0]) + 0.5),
        hit[1] - (f64::from(pos[1]) + 0.5),
        hit[2] - (f64::from(pos[2]) + 0.5),
    ];
    let mut dirs: Vec<(Dir, f64)> = Dir::ALL
        .into_iter()
        .filter(|d| keep(*d))
        .map(|d| {
            let n = d.normal();
            let dist = (0..3)
                .map(|i| (f64::from(n[i]) - c[i]).powi(2))
                .sum::<f64>()
                .sqrt();
            (d, dist)
        })
        .collect();
    // `sorted` is stable: equal distances keep `Iterate.directions`' order.
    dirs.sort_by(|a, b| a.1.total_cmp(&b.1));
    dirs.into_iter().map(|(d, _)| d).collect()
}

/// `CogWheelBlock.isValidCogwheelPosition`: no large cogwheel beside the spot off its axis
/// (nor a small one for a large cogwheel), unless that neighbour's axis points at it.
pub fn valid_cog_position(view: &dyn View, large: bool, pos: [i32; 3], axis: Axis) -> bool {
    for d in Dir::ALL {
        if d.axis() == axis {
            continue;
        }
        let at = add(pos, d);
        if view.axis_property(at) == Some(d.axis()) {
            continue;
        }
        let Some(desc) = view.desc(at) else { continue };
        if desc.is_large_cog() || large && desc.is_small_cog() {
            return false;
        }
    }
    true
}

/// `DiagonalCogHelper.hitOnShaft`: the hit is inside the six-pixel pole along the axis.
fn hit_on_shaft(axis: Axis, hit: [f64; 3]) -> bool {
    let f = hit.map(|v| v - v.floor());
    let lo = 5.0 / 16.0 - 0.001;
    let hi = 11.0 / 16.0 + 0.001;
    Axis::ALL
        .into_iter()
        .all(|a| a == axis || (lo..=hi).contains(&a.choose_f(f)))
}

trait ChooseF {
    fn choose_f(self, v: [f64; 3]) -> f64;
}

impl ChooseF for Axis {
    fn choose_f(self, v: [f64; 3]) -> f64 {
        match self {
            Axis::X => v[0],
            Axis::Y => v[1],
            Axis::Z => v[2],
        }
    }
}

fn is_dedicated_cog(id: &str) -> bool {
    matches!(id, "create:cogwheel" | "create:large_cogwheel")
}

/// What a click with `held` on the block at `pos` (hit at `hit` on `face`) places where; None
/// where no helper applies or the helper finds no room (`PlacementOffset.fail`).
pub fn offset(
    view: &dyn View,
    held: Held,
    pos: [i32; 3],
    face: Dir,
    hit: [f64; 3],
    sneaking: bool,
) -> Option<Offset> {
    if sneaking {
        return None;
    }
    let id = view.id(pos);
    // `PistonExtensionPoleBlock.useItemOn`: only poles extend poles.
    if held == Held::Pole || id == "create:piston_extension_pole" {
        if held != Held::Pole || id != "create:piston_extension_pole" {
            return None;
        }
        let axis = view.facing_property(pos)?.axis();
        let matches = |p: [i32; 3]| {
            view.id(p) == "create:piston_extension_pole"
                && view.facing_property(p).map(Dir::axis) == Some(axis)
        };
        return line_end(view, pos, axis, hit, matches);
    }
    let desc = view.desc(pos)?;
    // `CogwheelBlockItem.onItemUseFirst`: the cogwheel helpers come before the block's use.
    if held != Held::Shaft && (desc.is_small_cog() || desc.is_large_cog()) {
        if is_dedicated_cog(&id) || desc.is_large_cog() {
            return cog(view, held, pos, &desc, hit);
        }
        return integrated(view, held, pos, face, hit);
    }
    match id.as_str() {
        // `ShaftBlock.useItemOn`: shafts and cogwheels extend a shaft's line.
        "create:shaft" => pole(view, pos, desc.axis, hit),
        // `SpeedControllerBlock.useItemOn`.
        "create:rotation_speed_controller" if held == Held::LargeCog => {
            let above = add(pos, Dir::Up);
            if !view.replaceable(above) {
                return None;
            }
            let axis = if desc.axis == Axis::X {
                Axis::Z
            } else {
                Axis::X
            };
            valid_cog_position(view, true, above, axis).then_some(Offset { pos: above, axis })
        }
        _ => None,
    }
}

/// `PoleHelper.getOffset` for shafts: past the shafts and cogwheels on the axis, nearer side first.
fn pole(view: &dyn View, pos: [i32; 3], axis: Axis, hit: [f64; 3]) -> Option<Offset> {
    let matches = |p: [i32; 3]| {
        matches!(
            view.id(p).as_str(),
            "create:shaft" | "create:powered_shaft" | "create:cogwheel" | "create:large_cogwheel"
        ) && view.axis_property(p) == Some(axis)
    };
    line_end(view, pos, axis, hit, matches)
}

/// `PoleHelper.getOffset`: past the blocks `matches` takes (`attachedPoles`) on the axis, the
/// side nearer the hit first.
fn line_end(
    view: &dyn View,
    pos: [i32; 3],
    axis: Axis,
    hit: [f64; 3],
    matches: impl Fn([i32; 3]) -> bool,
) -> Option<Offset> {
    for d in ordered(pos, hit, |d| d.axis() == axis) {
        let mut poles = 0;
        let mut at = add(pos, d);
        while matches(at) {
            poles += 1;
            at = add(at, d);
        }
        if poles >= RANGE {
            continue;
        }
        if view.replaceable(at) {
            return Some(Offset { pos: at, axis });
        }
    }
    None
}

/// The dedicated cogwheel helpers (`SmallCogHelper`, `LargeCogHelper`, `DiagonalCogHelper`).
fn cog(view: &dyn View, held: Held, pos: [i32; 3], desc: &Desc, hit: [f64; 3]) -> Option<Offset> {
    let axis = desc.axis;
    if hit_on_shaft(axis, hit) {
        return None;
    }
    let large_here = desc.is_large_cog();
    match (held, large_here) {
        (Held::Cog, false) => {
            for d in ordered(pos, hit, |d| d.axis() != axis) {
                let at = add(pos, d);
                if valid_cog_position(view, false, at, axis) && view.replaceable(at) {
                    return Some(Offset { pos: at, axis });
                }
            }
            None
        }
        (Held::LargeCog, true) => {
            let side = *ordered(pos, hit, |d| d.axis() == axis).first()?;
            for d in ordered(pos, hit, |d| d.axis() != axis) {
                let at = add(add(pos, d), side);
                if valid_cog_position(view, true, at, d.axis()) && view.replaceable(at) {
                    return Some(Offset {
                        pos: at,
                        axis: d.axis(),
                    });
                }
            }
            None
        }
        _ => {
            // `DiagonalCogHelper`: gears of different sizes mesh diagonally.
            let closest = *ordered(pos, hit, |d| d.axis() != axis).first()?;
            for d in ordered(pos, hit, |d| d.axis() != axis && d.axis() != closest.axis()) {
                let at = add(add(pos, d), closest);
                if !view.replaceable(at) {
                    continue;
                }
                if !valid_cog_position(view, large_here, at, axis) {
                    continue;
                }
                return Some(Offset { pos: at, axis });
            }
            None
        }
    }
}

/// `IntegratedSmallCogHelper` / `IntegratedLargeCogHelper`: a block with a cog of its own.
fn integrated(
    view: &dyn View,
    held: Held,
    pos: [i32; 3],
    face: Dir,
    hit: [f64; 3],
) -> Option<Offset> {
    let axis = view
        .facing_property(pos)
        .map(Dir::axis)
        .or_else(|| view.axis_property(pos))
        .unwrap_or(Axis::Y);
    if face.axis() == axis {
        return None;
    }
    let (dirs, base) = match held {
        Held::Cog => (ordered(pos, hit, |d| d.axis() != axis), pos),
        _ => (
            ordered(pos, hit, |d| d.axis() != face.axis() && d.axis() != axis),
            add(pos, face),
        ),
    };
    for d in dirs {
        let at = add(base, d);
        if !view.replaceable(at) {
            continue;
        }
        return valid_cog_position(view, false, at, axis).then_some(Offset { pos: at, axis });
    }
    None
}

/// The helper's offset for a click, read through the clicking side's host.
pub fn for_click(host: &dyn Host, click: &mod_api::BlockClick<'_>) -> Option<(Held, Offset)> {
    let held = Held::of(&crate::processing::items::item_id(host, click.stack?))?;
    let level = host.level(click.dimension.key().id())?;
    let face = Dir::from_offset(click.hit.face)?;
    let sneaking = crate::wrench::sneaking(host, click.player_entity_id);
    let view = HostView { host, level };
    offset(&view, held, click.pos, face, click.hit.point, sneaking).map(|o| (held, o))
}

/// `PlacementOffset.placeInWorld` on the server: the block's default state with the helper's
/// axis, its place sound, one item used up outside creative.
pub fn place(
    host: &mut dyn mod_api::ServerHost,
    click: &mod_api::BlockClick<'_>,
) -> Option<mod_api::InteractionResult> {
    let (held, at) = for_click(&*host, click)?;
    let player = host.player(click.player)?;
    if player.may_build(&*host) == Some(false) {
        return None;
    }
    let level = host.level(click.dimension.key().id())?;
    // The pole's helper copies the clicked pole's `facing` (`bState.setValue(property, ..)`).
    let shape = match held {
        Held::Pole => format!("facing={}", level.block_property(&*host, click.pos, "facing")?),
        _ => format!("axis={}", at.axis.name()),
    };
    // `PlacementOffset.placeInWorld`: a waterloggable block takes in source water where it goes.
    let water = level
        .fluid_state(&*host, at.pos)
        .is_some_and(|f| {
            f.source
                && crate::fluids::open_end::fluid_id_of(&*host, &f).as_deref()
                    == Some("minecraft:water")
        });
    let state = host
        .block_state_id(&format!("{}[{shape},waterlogged={water}]", held.block()))
        .or_else(|| host.block_state_id(&format!("{}[{shape}]", held.block())))?;
    level
        .set_block(
            host,
            at.pos,
            state,
            mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS,
        )
        .ok()?;
    crate::fx::indicators::queue(&*host, level, at.pos);
    let centre = at.pos.map(|v| f64::from(v) + 0.5);
    level.play_sound(
        host,
        held.place_sound(),
        centre,
        mod_api::SoundSource::Blocks,
        1.0,
        0.8,
    );
    let creative = host
        .player(click.player)
        .and_then(|p| p.is_creative(&*host))
        .unwrap_or(false);
    if !creative && let Some(stack) = click.stack {
        crate::processing::application::use_up(host, click.player, click.hand, stack);
    }
    Some(mod_api::InteractionResult::Success)
}

/// Where the held shaft or cogwheel would go: the helper's offset for the block under the
/// crosshair (`PlacementHelpers.checkHelpers`, either hand).
pub fn preview(host: &dyn mod_api::ClientHost) -> Option<(Held, Offset)> {
    let mod_api::CrosshairTarget::Block { pos, hit, .. } = host.crosshair_target()? else {
        return None;
    };
    let player = host.local_player()?;
    let sneaking = player.entity().is_shift_key_down(host) == Some(true);
    let level = host.level(&host.dimension())?;
    let face = Dir::from_offset(hit.face)?;
    let view = HostView { host, level };
    [mod_api::Hand::Main, mod_api::Hand::Off]
        .into_iter()
        .find_map(|hand| {
            let stack = mod_api::LivingRef::new(player.entity()).hand_item(host, hand)?;
            let held = Held::of(&stack.item().id(host))?;
            offset(
                &view,
                held,
                [pos.x, pos.y, pos.z],
                face,
                hit.point,
                sneaking,
            )
            .map(|o| (held, o))
        })
}

/// The preview (`IPlacementHelper.displayGhost`): the block itself, see-through and breathing
/// (`GhostBlockRenderer.TransparentGhostBlockRenderer`: 0.85 of its size about its centre, full
/// bright, alpha `breathingAlpha * 0.75`). A block whose model can't be drawn shows its space,
/// its outline and a pulsing translucent fill instead.
pub fn draw(host: &dyn mod_api::ClientHost, draw: &mut dyn mod_api::WorldDrawContext) {
    use mod_api::{WorldDepth, WorldLine, WorldQuad};
    let Some((held, at)) = preview(host) else { return };
    if draw_ghost(host, draw, held, at) {
        return;
    }
    let lo = at.pos.map(|v| f64::from(v) + 0.02);
    let hi = at.pos.map(|v| f64::from(v) + 0.98);
    // `breathingAlpha`: between a third and two thirds, once every two seconds.
    let time = host
        .level(&host.dimension())
        .and_then(|l| l.game_time(host))
        .unwrap_or(0) as f64;
    let alpha = 0.5 + (time / 40.0 * std::f64::consts::TAU).sin() / 6.0;
    let fill = ((alpha * 0.5 * 255.0) as u32) << 24 | 0xFFFFFF;
    let edge = ((alpha * 255.0) as u32) << 24 | 0xFFFFFF;
    let c =
        |x: usize, y: usize, z: usize| [[lo[0], hi[0]][x], [lo[1], hi[1]][y], [lo[2], hi[2]][z]];
    let mut quads = Vec::new();
    for axis in 0..3 {
        for side in 0..2 {
            let corners = (0..4).map(|k| {
                let (a, b) = [(0, 0), (0, 1), (1, 1), (1, 0)][k];
                let mut p = [0usize; 3];
                p[axis] = side;
                p[(axis + 1) % 3] = a;
                p[(axis + 2) % 3] = b;
                c(p[0], p[1], p[2])
            });
            let corners: Vec<[f64; 3]> = corners.collect();
            quads.push(WorldQuad::new(
                [corners[0], corners[1], corners[2], corners[3]],
                fill,
                WorldDepth::Tested,
            ));
        }
    }
    let mut lines = Vec::new();
    for axis in 0..3 {
        for a in 0..2 {
            for b in 0..2 {
                let mut from = [0usize; 3];
                from[(axis + 1) % 3] = a;
                from[(axis + 2) % 3] = b;
                let mut to = from;
                to[axis] = 1;
                lines.push(WorldLine::new(
                    c(from[0], from[1], from[2]),
                    c(to[0], to[1], to[2]),
                    edge,
                    2.0,
                    WorldDepth::Tested,
                ));
            }
        }
    }
    let _ = draw.quads(&quads);
    let _ = draw.lines(&lines);
}

/// `TransparentGhostBlockRenderer` for the held block where the helper puts it; false when its
/// models can't be drawn.
fn draw_ghost(host: &dyn mod_api::ClientHost, draw: &mut dyn mod_api::WorldDrawContext, held: Held, at: Offset) -> bool {
    use mod_api::{LightCoords, ModelInstance, Overlay, WorldDepth};
    // The pole's helper copies the looked-at pole's `facing`, the others take the axis.
    let shape = match held {
        Held::Pole => {
            let Some(mod_api::CrosshairTarget::Block { pos, .. }) = host.crosshair_target() else { return false };
            let Some(level) = host.level(&host.dimension()) else { return false };
            let Some(facing) = level.block_property(host, [pos.x, pos.y, pos.z], "facing") else { return false };
            format!("facing={facing}")
        }
        _ => format!("axis={}", at.axis.name()),
    };
    let Some(state) = host.block_state_id(&format!("{}[{shape}]", held.block())) else { return false };
    let Ok(models) = host.render_assets().block_state_models(state, at.pos) else { return false };
    if models.is_empty() {
        return false;
    }
    // `GhostBlocks.getBreathingAlpha`: 0.35 to 0.75 and back every 2.5 seconds.
    let time = host.level(&host.dimension()).and_then(|l| l.game_time(host)).unwrap_or(0) as f64 * 50.0;
    let breathing = 0.55 - 0.2 * (2.0 / 2500.0 * std::f64::consts::PI * (time % 2500.0)).cos();
    let alpha = ((breathing * 0.75).clamp(0.0, 1.0) * 255.0) as u32;
    // Scaled 0.85 about the block's centre.
    let s = 0.85_f32;
    let t = 0.5 * (1.0 - s);
    let transform = [s, 0.0, 0.0, t, 0.0, s, 0.0, t, 0.0, 0.0, s, t];
    let instance = ModelInstance::new(at.pos.map(f64::from), transform, alpha << 24 | 0xFF_FFFF, LightCoords::FULL_BRIGHT, Overlay::NONE);
    models.iter().all(|m| draw.draw_model_ghosts(*m, &[instance], WorldDepth::Tested).is_ok())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::kinetics::kinds::describe;

    #[derive(Default)]
    struct World(BTreeMap<[i32; 3], (&'static str, Axis)>);

    impl View for World {
        fn desc(&self, pos: [i32; 3]) -> Option<Desc> {
            let (id, axis) = self.0.get(&pos)?;
            let a = axis.name().to_owned();
            describe(id.strip_prefix("create:")?, &move |k: &str| {
                (k == "axis").then(|| a.clone())
            })
        }
        fn id(&self, pos: [i32; 3]) -> String {
            self.0.get(&pos).map_or("minecraft:air", |b| b.0).to_owned()
        }
        fn replaceable(&self, pos: [i32; 3]) -> bool {
            !self.0.contains_key(&pos)
        }
        fn axis_property(&self, pos: [i32; 3]) -> Option<Axis> {
            self.0.get(&pos).map(|b| b.1)
        }
        fn facing_property(&self, _: [i32; 3]) -> Option<Dir> {
            None
        }
    }

    #[test]
    fn a_shaft_on_a_shaft_line_goes_past_its_end_on_the_side_hit() {
        let mut w = World::default();
        for x in 0..3 {
            w.0.insert([x, 0, 0], ("create:shaft", Axis::X));
        }
        // Hit on the east half of the middle shaft: the line ends at x = 2, so x = 3.
        let o = offset(&w, Held::Shaft, [1, 0, 0], Dir::Up, [1.9, 0.6, 0.5], false);
        assert_eq!(
            o,
            Some(Offset {
                pos: [3, 0, 0],
                axis: Axis::X
            })
        );
        // The west half: x = -1.
        let o = offset(&w, Held::Shaft, [1, 0, 0], Dir::Up, [1.1, 0.6, 0.5], false);
        assert_eq!(
            o,
            Some(Offset {
                pos: [-1, 0, 0],
                axis: Axis::X
            })
        );
        assert_eq!(
            offset(&w, Held::Shaft, [1, 0, 0], Dir::Up, [1.1, 0.6, 0.5], true),
            None
        );
    }

    #[test]
    fn a_cogwheel_on_a_cogwheel_goes_beside_it_and_a_large_one_diagonally() {
        let mut w = World::default();
        w.0.insert([0, 0, 0], ("create:cogwheel", Axis::Y));
        // Hit on the top face near its north edge, off the shaft: beside it to the north.
        let o = offset(&w, Held::Cog, [0, 0, 0], Dir::Up, [0.5, 1.0, 0.05], false);
        assert_eq!(
            o,
            Some(Offset {
                pos: [0, 0, -1],
                axis: Axis::Y
            })
        );
        // On the shaft: no help.
        assert_eq!(
            offset(&w, Held::Cog, [0, 0, 0], Dir::Up, [0.5, 1.0, 0.5], false),
            None
        );
        // A large cogwheel goes diagonal to it: north first, then the nearer of east and west.
        let o = offset(
            &w,
            Held::LargeCog,
            [0, 0, 0],
            Dir::Up,
            [0.8, 1.0, 0.05],
            false,
        );
        assert_eq!(
            o,
            Some(Offset {
                pos: [1, 0, -1],
                axis: Axis::Y
            })
        );
    }

    #[test]
    fn a_large_cogwheel_on_a_speed_controller_goes_on_top_across_it() {
        let mut w = World::default();
        w.0.insert([0, 0, 0], ("create:rotation_speed_controller", Axis::X));
        let o = offset(
            &w,
            Held::LargeCog,
            [0, 0, 0],
            Dir::Up,
            [0.5, 1.0, 0.5],
            false,
        );
        assert_eq!(
            o,
            Some(Offset {
                pos: [0, 1, 0],
                axis: Axis::Z
            })
        );
        assert_eq!(
            offset(&w, Held::Cog, [0, 0, 0], Dir::Up, [0.5, 1.0, 0.5], false),
            None
        );
    }
}
