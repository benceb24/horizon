//! Belt and logistics gaps: weighted ejector, chutes, crafter inputs, belt scroll. Package K2 of
//! the Create-95 plan.
//!
//! - [`ejector`]: the weighted ejector (a feature kinetic block) and its target chosen with
//!   the item (`EjectorTargetHandler`).
//! - [`launcher`]: `EntityLauncher`'s arc.
//! - [`creative_crate`]: the creative crate's endless supply.

pub mod crafter_ct;
pub mod crafter_input;
pub mod creative_crate;
pub mod ejector;
pub mod launcher;

use std::sync::Mutex;

use mod_api::{
    ClientHost, Flow, Hand, HostSide, InteractionResult, LevelRef, LivingRef, Registrar, RegistrationContext,
    ServerHost, Text, WorldDepth, WorldLine,
};

use crate::features::{Feature, KineticBlock, Part, ValueBoxes};
use crate::kinetics::geometry::Dir;

pub struct More;

pub static FEATURE: More = More;

static KINETIC: [KineticBlock; 1] = [ejector::BLOCK];

static PARTS: [Part; 9] = [
    ("ejector_top", "create:block/weighted_ejector/top", Dir::Up),
    // Never drawn: baking it stitches the belts' scroll sprites (`tools/decl/k2.py`).
    ("scroll_sprites", "create:block/horizon/scroll_sprites", Dir::Up),
    crafter_ct::PARTS[0],
    crafter_ct::PARTS[1],
    crafter_ct::PARTS[2],
    crafter_ct::PARTS[3],
    crafter_ct::PARTS[4],
    crafter_ct::PARTS[5],
    // Never drawn: baking it stitches the crafter's connected sheets (`tools/decl/f4.py`).
    ("crafter_ct_sprites", "create:block/horizon/crafter_ct_sprites", Dir::Up),
];

static VALUE_BOXES: [ValueBoxes; 2] = [
    ValueBoxes { block: ejector::ID, kinds: &ejector::KINDS, slot: ejector::slot, board: ejector::board },
    ValueBoxes {
        block: creative_crate::ID,
        kinds: &creative_crate::KINDS,
        slot: creative_crate::slot,
        board: creative_crate::board,
    },
];

/// Targets players chose with an ejector in hand, on the server: (player, position).
static SELECTED: Mutex<Vec<(u128, [i32; 3])>> = Mutex::new(Vec::new());
/// The local player's chosen target (`EjectorTargetHandler.currentSelection`).
static CLIENT_SELECTION: Mutex<Option<[i32; 3]>> = Mutex::new(None);

fn holds(host: &dyn mod_api::Host, entity: mod_api::EntityRef, id: &str) -> bool {
    LivingRef::new(entity).hand_item(host, Hand::Main).is_some_and(|s| s.item().id(host) == id)
}

fn block_id(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> Option<String> {
    level.block(host, pos).map(|b| b.id(host))
}

impl Feature for More {
    fn name(&self) -> &'static str {
        "logistics::more"
    }

    fn register(&self, registrar: &mut dyn Registrar, _context: &RegistrationContext) {
        let ejector = registrar.block_key(ejector::ID);
        registrar.block_container(&ejector, crate::processing::depot::container());
        registrar.block_capability_before_game(&mod_api::ITEMS, &ejector, |_, at, _, _| {
            Some(Box::new(ejector::EjectorItems { level: at.level, pos: at.pos, side: at.side })
                as Box<dyn mod_api::ResourceHandler<mod_api::ItemResource>>)
        });
        // `ChuteItemHandler`: a chute takes a stack only while empty.
        for name in ["create:chute", "create:smart_chute"] {
            let key = registrar.block_key(name);
            registrar.block_capability_before_game(&mod_api::ITEMS, &key, |_, at, _, _| {
                Some(Box::new(crate::logistics::chute::ChuteItems { level: at.level, pos: at.pos })
                    as Box<dyn mod_api::ResourceHandler<mod_api::ItemResource>>)
            });
        }
        let crates = registrar.block_entity_type("creative_crate").blocks(&["creative_crate"]).build();
        let attached = registrar.block_entity_part(&crates, creative_crate::CrateEntity);
        debug_assert!(attached.is_ok(), "the creative crate part attaches once: {attached:?}");
        let crate_key = registrar.block_key(creative_crate::ID);
        registrar.block_capability_before_game(&mod_api::ITEMS, &crate_key, |_, at, _, _| {
            Some(Box::new(creative_crate::Bottomless { level: at.level, pos: at.pos })
                as Box<dyn mod_api::ResourceHandler<mod_api::ItemResource>>)
        });
    }

    fn kinetic(&self) -> &'static [KineticBlock] {
        &KINETIC
    }

    fn parts(&self) -> &'static [Part] {
        &PARTS
    }

    fn value_boxes(&self) -> &'static [ValueBoxes] {
        &VALUE_BOXES
    }

    fn level_tick(&self, host: &mut dyn ServerHost, _level: LevelRef) {
        // `EjectorTargetHandler.tick`: a selection lasts while the ejector stays in hand.
        let mut selected = SELECTED.lock().unwrap();
        selected.retain(|(uuid, _)| host.player(*uuid).is_some_and(|p| holds(&*host, p.entity(), ejector::ID)));
    }

    fn client_tick(&self, host: &mut dyn ClientHost) {
        let holding = host.local_player().is_some_and(|p| holds(&*host, p.entity(), ejector::ID));
        if !holding {
            *CLIENT_SELECTION.lock().unwrap() = None;
        }
    }

    fn use_item_on_block(&self, host: HostSide, event: &mut mod_api::UseItemOnBlockEvent<'_>) -> Flow {
        let click = event.click;
        match host {
            HostSide::Server(h) => {
                let Some(level) = h.level(click.dimension.key().id()) else { return Flow::Continue };
                let held = click.stack.map(|s| s.item().id(&*h));
                // `EjectorItem.useOn` sneaking: SUCCESS, nothing placed (the client chose a target).
                if held.as_deref() == Some(ejector::ID)
                    && click.hand == Hand::Main
                    && crate::wrench::sneaking(&*h, click.player_entity_id)
                {
                    let mut selected = SELECTED.lock().unwrap();
                    selected.retain(|(u, _)| *u != click.player);
                    selected.push((click.player, click.pos));
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
                // `ChuteItem.place` on a chute's side: a diagonal chute.
                if let Some(face) = chute_side(&*h, level, click, held.as_deref()) {
                    if crate::logistics::chute::place_diagonal(h, level, click.pos, face) == Some(true) {
                        consume_one(h, click);
                    }
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
                if event.phase != mod_api::UsePhase::Block
                    || held.as_deref() == Some("create:wrench")
                    || block_id(&*h, level, click.pos).as_deref() != Some(ejector::ID)
                {
                    return Flow::Continue;
                }
                match ejector::on_use(h, click) {
                    Some(r) => {
                        *event.cancellation_result = r;
                        Flow::Cancel
                    }
                    None => Flow::Continue,
                }
            }
            HostSide::Client(h) => {
                let held = click.stack.map(|s| s.item().id(&*h));
                if let Some(level) = h.level(click.dimension.key().id())
                    && chute_side(&*h, level, click, held.as_deref()).is_some()
                {
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
                // `EjectorTargetHandler.rightClickingBlocksSelectsThem`.
                if held.as_deref() != Some(ejector::ID)
                    || click.hand != Hand::Main
                    || !crate::wrench::sneaking(&*h, click.player_entity_id)
                {
                    return Flow::Continue;
                }
                *CLIENT_SELECTION.lock().unwrap() = Some(click.pos);
                let text = Text::translate("create.weighted_ejector.target_set".to_owned(), Vec::new())
                    .with_style(colored(0xFFAA00));
                let _ = h.show_action_bar(text);
                *event.cancellation_result = InteractionResult::Success;
                Flow::Cancel
            }
        }
    }

    /// The client's answer to a click on the lid (`isClientSide → SUCCESS`).
    fn client_use(&self, host: &dyn ClientHost, event: &mod_api::UseItemOnBlockEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        if event.phase != mod_api::UsePhase::Block || click.hit.face != [0, 1, 0] {
            return None;
        }
        if click.stack.is_some_and(|s| s.item().id(host) == "create:wrench") {
            return None;
        }
        let level = host.level(click.dimension.key().id())?;
        (block_id(host, level, click.pos)? == ejector::ID).then_some(InteractionResult::Success)
    }

    /// `EdgeInteractionHandler.onBlockActivated` for crafters: a wrench on the edge between two
    /// crafters facing the same way joins or splits their inputs.
    fn wrench(&self, host: &mut dyn ServerHost, click: &mod_api::BlockClick<'_>) -> Option<InteractionResult> {
        if crate::wrench::sneaking(&*host, click.player_entity_id) {
            return None;
        }
        let level = host.level(click.dimension.key().id())?;
        if block_id(&*host, level, click.pos)? != crafter_input::ID {
            return None;
        }
        let face = Dir::ALL.into_iter().find(|d| d.normal() == click.hit.face)?;
        let d = crafter_input::activated_direction(&*host, level, click.pos, face, click.hit.point)?;
        let n = d.normal();
        let other = [click.pos[0] + n[0], click.pos[1] + n[1], click.pos[2] + n[2]];
        crafter_input::toggle(host, level, click.pos, other);
        let at = click.pos.map(|v| f64::from(v) + 0.5);
        let _ = level.play_sound(host, "minecraft:entity.item_frame.add_item", at, mod_api::SoundSource::Blocks, 0.25, 0.1);
        Some(InteractionResult::Success)
    }

    /// `EjectorItem.updateCustomBlockEntityTag` → `EjectorTargetHandler.flushSettings`: a placed
    /// ejector faces its chosen target and throws there.
    fn entity_place(&self, host: &mut dyn ServerHost, event: &mut mod_api::EntityPlaceEvent) -> Flow {
        let Some(placer) = event.placer else { return Flow::Continue };
        let Some(uuid) = placer.uuid(host) else { return Flow::Continue };
        let Some(player) = host.player(uuid) else { return Flow::Continue };
        let Some(level) = player.level(&*host) else { return Flow::Continue };
        let name = host.block_state_string(event.state).unwrap_or_default();
        if !name.starts_with(ejector::ID) {
            return Flow::Continue;
        }
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let selection = {
            let mut selected = SELECTED.lock().unwrap();
            let i = selected.iter().position(|(u, _)| *u == uuid);
            i.map(|i| selected.remove(i).1)
        };
        let text = match selection {
            None => Text::translate("create.weighted_ejector.no_target".to_owned(), Vec::new()),
            Some(sel) if ejector::place_with_target(host, level, pos, sel) => Text::translate(
                "create.weighted_ejector.targeting".to_owned(),
                sel.iter().map(|v| Text::literal(v.to_string())).collect(),
            )
            .with_style(colored(0x55FF55)),
            Some(_) => Text::translate("create.weighted_ejector.target_not_valid".to_owned(), Vec::new()),
        };
        let _ = player.action_bar(host, text);
        Flow::Continue
    }

    /// `EjectorTargetHandler.drawOutline` and `drawArc`: the chosen target, and the arc to it
    /// from where the ejector would go (or from the ejector a wrench looks at).
    fn world_draw(&self, host: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
        let Some(player) = host.local_player() else { return };
        let Some(level) = host.level(host.dimension()) else { return };
        let item = holds(host, player.entity(), ejector::ID);
        let wrench = holds(host, player.entity(), "create:wrench");
        let target = host.crosshair_target();
        let (selection, from) = match (item, wrench, &target) {
            (true, _, _) => {
                let from = match &target {
                    Some(mod_api::CrosshairTarget::Block { pos, hit, .. }) => {
                        Some([pos.x + hit.face[0], pos.y + hit.face[1], pos.z + hit.face[2]])
                    }
                    _ => None,
                };
                (*CLIENT_SELECTION.lock().unwrap(), from)
            }
            (_, true, Some(mod_api::CrosshairTarget::Block { pos, .. }))
                if block_id(host, level, [pos.x, pos.y, pos.z]).as_deref() == Some(ejector::ID) =>
            {
                let pos = [pos.x, pos.y, pos.z];
                let Some(data) = host.block_entity(level, pos).and_then(|e| e.data(host)) else { return };
                let t = ejector::target_of(host, level, pos, &data);
                ((t != pos).then_some(t), Some(pos))
            }
            _ => return,
        };
        let Some(sel) = selection else { return };
        let mut lines = Vec::new();
        outline(&mut lines, sel.map(f64::from), sel.map(|v| f64::from(v) + 1.0), 0xFFFF_C874);
        if let Some(pos) = from {
            arc(&mut lines, sel, pos);
        }
        let _ = event.draw.lines(&lines);
    }
}

/// A chute item used on a chute's side, not sneaking: the side.
fn chute_side(host: &dyn mod_api::Host, level: LevelRef, click: &mod_api::BlockClick<'_>, held: Option<&str>) -> Option<Dir> {
    if held != Some("create:chute") || click.hand != Hand::Main || crate::wrench::sneaking(host, click.player_entity_id) {
        return None;
    }
    let face = Dir::ALL.into_iter().find(|d| d.normal() == click.hit.face)?;
    if face.axis() == crate::kinetics::geometry::Axis::Y || !crate::logistics::chute::is_chute(host, level, click.pos) {
        return None;
    }
    Some(face)
}

/// A placement by hand uses one of the stack, except in creative.
fn consume_one(host: &mut dyn ServerHost, click: &mod_api::BlockClick<'_>) {
    let Some(player) = host.player(click.player) else { return };
    if player.is_creative(&*host).unwrap_or(false) {
        return;
    }
    let living = LivingRef::new(player.entity());
    if let Some(stack) = living.hand_item(&*host, click.hand) {
        let _ = living.set_hand_item(host, click.hand, stack.shrink(1));
    }
}

fn colored(color: u32) -> mod_api::text::TextStyle {
    let mut style = mod_api::text::TextStyle::default();
    style.color = Some(format!("#{color:06X}"));
    style
}

fn outline(lines: &mut Vec<WorldLine>, lo: [f64; 3], hi: [f64; 3], color: u32) {
    let c = |i: usize| {
        [
            if i & 1 == 0 { lo[0] } else { hi[0] },
            if i & 2 == 0 { lo[1] } else { hi[1] },
            if i & 4 == 0 { lo[2] } else { hi[2] },
        ]
    };
    for a in 0..8usize {
        for bit in [1usize, 2, 4] {
            if a & bit == 0 {
                lines.push(WorldLine::new(c(a), c(a | bit), color, 2.0, WorldDepth::Tested));
            }
        }
    }
}

/// `drawArc`: the arc from `pos` snapped onto the selection's row or column, green when `pos`
/// is on it, red when snapped; drawn as a line through the dust points' path.
fn arc(lines: &mut Vec<WorldLine>, sel: [i32; 3], pos: [i32; 3]) {
    let (dx, dy, dz) = (sel[0] - pos[0], sel[1] - pos[1], sel[2] - pos[2]);
    let valid_x = if dz.abs() > dx.abs() { 0 } else { dx };
    let valid_z = if dz.abs() < dx.abs() { 0 } else { dz };
    let valid_pos = [sel[0] - valid_x, sel[1] - dy, sel[2] - valid_z];
    let Some(d) = ejector::target_direction(valid_pos, sel) else { return };
    let l = launcher::Launcher::new((valid_x + valid_z).abs(), dy);
    let valid = dx == valid_x && dz == valid_z;
    let color = if valid { 0xFF9E_DE73 } else { 0xFFFF_7171 };
    let lo = valid_pos.map(f64::from);
    outline(lines, lo, [lo[0] + 1.0, lo[1], lo[2] + 1.0], color);
    let total = l.total_flying_ticks() + 3.0;
    let shift = [f64::from(dx - valid_x), 0.0, f64::from(dz - valid_z)];
    let steps = 24;
    let mut prev: Option<[f64; 3]> = None;
    for i in 0..=steps {
        let t = total * f64::from(i) / f64::from(steps);
        // Towards the target (`getGlobalPos` turns by the opposite of the way given).
        let p = l.global_pos(t, d.opposite(), pos);
        let p = [p[0] + shift[0], p[1], p[2] + shift[2]];
        if let Some(q) = prev {
            lines.push(WorldLine::new(q, p, color, 2.0, WorldDepth::Tested));
        }
        prev = Some(p);
    }
}
