//! Packages, packagers, the re-packager, the package filter and the item hatch (package L1 of
//! the Create-95 plan).
//!
//! - [`package`]: the package item and its data components (contents, address, order data).
//! - [`packager`]: the packager and re-packager block entities, their item handler, and the
//!   entry points the logistics network uses ([`packager::queue`], [`packager::summary`]).
//! - [`package_filter`]: the package filter (address matching in filter slots, its screen).
//! - [`hatch`]: the item hatch.
//! - [`render`]: the packager's tray, hatch and package.
//!
//! Packages are items (no `PackageEntity`): Create's thrown and placed packages are not ported.
//! Sneak-using a package opens it (`PackageItem.open`).

pub mod glob;
pub mod hatch;
pub mod package;
pub mod package_filter;
pub mod packager;
pub mod render;
pub mod summary;

use std::sync::Mutex;

use mod_api::{
    BlockEntityPart, BlockEntitySubmitEvent, BlockEntityTickEvent, BlockEntityTicksEvent, BlockEntityUpdateTagEvent,
    BlockPart, BlockState, ClientHost, Compound, Flow, Hand, Host, HostSide, InteractionResult, LevelHost, LevelRef,
    LivingRef, Registrar, RegistrationContext, ServerHost, Tag, Text, UsePhase,
};

use crate::features::{Feature, Part, ValueBoxes};
use crate::kinetics::geometry::Dir;
use crate::logistics::value_box;
use packager::{At, Packager};

pub struct Boxes;

pub static FEATURE: Boxes = Boxes;

/// Packagers whose neighbours changed this tick (`neighborChanged`), checked for a new redstone
/// input after the level's tick.
static REDSTONE: Mutex<Vec<(String, [i32; 3])>> = Mutex::new(Vec::new());
/// Packagers placed this tick: `getStateForPlacement` sets `POWERED` from the neighbours' signal,
/// which the placement hook can't read, so it is set right after the level's tick (no rising
/// edge: Create's placed block entity isn't activated either).
static PLACED: Mutex<Vec<(String, [i32; 3])>> = Mutex::new(Vec::new());
/// Item hatches due to close (`ItemHatchBlock.tick`).
static CLOSING: Mutex<Vec<(String, [i32; 3])>> = Mutex::new(Vec::new());

/// The packager's and re-packager's block entity.
struct PackagerEntity;

#[mod_api::horizon_part]
impl BlockPart for PackagerEntity {
    fn neighbor_changed(&self, _level: &mut dyn mod_api::LevelTicksHost, event: &mut mod_api::NeighborChangedEvent) {
        REDSTONE
            .lock()
            .unwrap()
            .push((event.dimension.key().id().to_owned(), [event.pos.x, event.pos.y, event.pos.z]));
    }

    /// `PackagerBlock.shouldCheckWeakPower`: false, so a lever on it doesn't power the funnel
    /// beside it through it.
    fn should_check_weak_power(&self, _level: &dyn LevelHost, event: &mut mod_api::ShouldCheckWeakPowerEvent) {
        event.check = false;
    }

    fn has_analog_output(&self, _level: &dyn LevelHost, event: &mut mod_api::HasAnalogOutputEvent) {
        event.output = true;
    }

    fn analog_output(&self, _level: &dyn LevelHost, event: &mut mod_api::AnalogOutputEvent) {
        event.output = packager::output(event.dimension.key().id(), [event.pos.x, event.pos.y, event.pos.z]);
    }

    /// `PackagerBlock.useItemOn`.
    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut mod_api::UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        let level = host.level(click.dimension.key().id())?;
        let held = click.stack.map(|s| s.item().id(&*host));
        if passes_to_block(&*host, level, click.pos, held.as_deref()) {
            return None;
        }
        let player = host.player(click.player)?;
        let living = LivingRef::new(player.entity());
        let stack = click.stack.cloned();
        let _ = packager::with(host, level, click.pos, |host, at, p| {
            if p.anim > 0 {
                return;
            }
            match p.held.take() {
                None => {
                    let Some(stack) = stack.filter(|s| package::is_package(&*host, s)) else { return };
                    if !packager::unwrap(host, at, p, &stack, true) {
                        return;
                    }
                    packager::unwrap(host, at, p, &stack, false);
                    let _ = living.set_hand_item(host, click.hand, stack.shrink(1));
                    crate::fx::play_at_block(host, level, crate::fx::sounds::DEPOT_PLOP, click.pos, 1.0, 1.0);
                }
                Some(b) => {
                    let _ = player.give_stack(host, b);
                    if let Some(at) = player.entity().position(&*host) {
                        let _ = level.play_sound(host, "minecraft:entity.item.pickup", at, mod_api::SoundSource::Players, 0.2, 1.0);
                    }
                }
            }
        });
        Some(InteractionResult::Success)
    }
}

/// What `PackagerBlock.useItemOn` passes on to the item: a wrench, a factory gauge, a stock
/// link onto an unlinked packager, a frogport, and a funnel (which skips the block's use).
fn passes_to_block(host: &dyn Host, level: LevelRef, pos: [i32; 3], held: Option<&str>) -> bool {
    match held {
        Some("create:wrench" | "create:factory_gauge" | "create:package_frogport") => true,
        Some("create:stock_link") => level.block_property(host, pos, "linked").as_deref() != Some("true"),
        // `FunnelItem.funnelItemAlwaysPlacesWhenUsed`: a funnel skips the block's use.
        Some("create:andesite_funnel" | "create:brass_funnel") => true,
        _ => false,
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for PackagerEntity {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let Some(level) = host.level(host.dimension()) else { return };
        let Some(at) = At::of(&*host, level, event.pos) else { return };
        let mut p = Packager::load(&*host, &event.entity.nbt);
        let ticked = packager::tick(host, &at, &mut p);
        if !ticked.changed {
            *event.reply = mod_api::BlockEntityTickReply::Unchanged;
            return;
        }
        p.save(&*host, &mut event.entity.nbt);
        if ticked.sync {
            crate::features::shared().kinetics.sync(level.dimension_id(), event.pos);
        }
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let mut tag = Compound::new();
        for k in ["HeldBox", "InsertedBox", "AnimationTicks", "AnimationInward", packager::ANIM_START] {
            if let Some(v) = event.entity.nbt.get(&k.into()) {
                tag.insert(k.into(), v.clone());
            }
        }
        Some(tag)
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        render::draw(host, event.pos, &event.entity.nbt, &mut *event.draw);
    }

    /// `destroy`: the held package and every queued one drop.
    fn pre_remove_side_effects(&self, level: &mut dyn mod_api::LevelRandomHost, event: &mut mod_api::PreRemoveSideEffectsEvent<'_>) {
        let _ = level;
        let nbt = &event.entity.nbt;
        event.drops.extend(package::load_known(nbt.get(&"HeldBox".into())));
        if let Some(Tag::List(queued)) = nbt.get(&"QueuedExitingPackages".into()) {
            for q in queued {
                let Tag::Compound(q) = q else { continue };
                let Some(stack) = package::load_known(q.get(&"item_stack".into())) else { continue };
                let count = match q.get(&"count".into()) {
                    Some(Tag::Int(n)) => *n,
                    _ => 1,
                };
                for _ in 0..count.max(0) {
                    event.drops.push(stack.clone());
                }
            }
        }
    }
}

/// The item hatch's block entity (its filter).
struct HatchEntity;

#[mod_api::horizon_part]
impl BlockPart for HatchEntity {
    /// `ItemHatchBlock.useItemOn` with an empty hand (a held item is answered earlier, in
    /// `use_item_on_block`, so a sneaking click with an item still reaches the hatch).
    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut mod_api::UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        if click.stack.is_some() || click.hand != Hand::Main {
            return None;
        }
        let level = host.level(click.dimension.key().id())?;
        let sneaking = crate::wrench::sneaking(&*host, click.player_entity_id);
        Some(hatch::deposit(host, level, click.pos, click.player, sneaking))
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for HatchEntity {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        *event.reply = mod_api::BlockEntityTickReply::Unchanged;
        let Some(level) = host.level(host.dimension()) else { return };
        if hatch::due(&*host, level, event.pos, &event.entity.nbt) {
            event.entity.nbt.remove(&hatch::CLOSE_AT.into());
            *event.reply = mod_api::BlockEntityTickReply::default();
            CLOSING.lock().unwrap().push((level.dimension_id().to_owned(), event.pos));
        }
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let mut tag = Compound::new();
        if let Some(v) = event.entity.nbt.get(&crate::logistics::filter::FILTER.into()) {
            tag.insert(crate::logistics::filter::FILTER.into(), v.clone());
        }
        Some(tag)
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        hatch::draw(host, event.pos, &event.entity.nbt, &mut *event.draw);
    }

    /// `FilteringBehaviour.destroy`: a filter item in the slot drops.
    fn pre_remove_side_effects(&self, level: &mut dyn mod_api::LevelRandomHost, event: &mut mod_api::PreRemoveSideEffectsEvent<'_>) {
        let _ = level;
        if let Some(f) = crate::logistics::filter::of_nbt(&event.entity.nbt)
            && let Some(stack) = package::load_known(Some(&Tag::Compound(f)))
        {
            event.drops.push(stack);
        }
    }
}

static VALUE_BOXES: &[ValueBoxes] = &[ValueBoxes {
    block: hatch::HATCH,
    kinds: &[value_box::Kind::Filter],
    slot: hatch::filter_slot,
    board: hatch::filter_board,
}];

/// Blocks a packager placed beside prefers to face away from (`getCapability(ItemHandler.BLOCK)`
/// isn't reachable while the game asks for the placed state, so these are the containers by
/// name).
fn is_inventory(id: &str) -> bool {
    let path = id.split_once(':').map_or(id, |(_, p)| p);
    if id.starts_with("minecraft:") {
        return matches!(
            path,
            "chest" | "trapped_chest" | "barrel" | "hopper" | "dispenser" | "dropper" | "furnace" | "blast_furnace"
                | "smoker" | "brewing_stand" | "crafter" | "chiseled_bookshelf" | "decorated_pot"
        ) || path.ends_with("shulker_box")
            || path.ends_with("copper_chest");
    }
    id.starts_with("create:")
        && (matches!(
            path,
            "item_vault" | "depot" | "basin" | "creative_crate" | "mechanical_crafter" | "chute" | "smart_chute"
                | "item_drain" | "deployer" | "millstone" | "weighted_ejector" | "portable_storage_interface"
        ) || path.ends_with("toolbox"))
}

/// `Direction.orderedByNearest`: the six directions by how closely the look follows them.
fn ordered_by_nearest(yaw: f32, pitch: f32) -> [Dir; 6] {
    let p = pitch.to_radians();
    let y = -yaw.to_radians();
    let (sp, cp) = (p.sin(), p.cos());
    let (sy, cy) = (y.sin(), y.cos());
    let east = sy > 0.0;
    let up = sp < 0.0;
    let south = cy > 0.0;
    let fx = if east { sy } else { -sy };
    let fy = if up { -sp } else { sp };
    let fz = if south { cy } else { -cy };
    let dx = fx * cp;
    let dz = fz * cp;
    let x = if east { Dir::East } else { Dir::West };
    let yd = if up { Dir::Up } else { Dir::Down };
    let z = if south { Dir::South } else { Dir::North };
    let make = |a: Dir, b: Dir, c: Dir| [a, b, c, c.opposite(), b.opposite(), a.opposite()];
    if fx > fz {
        if fy > dx {
            make(yd, x, z)
        } else if dz > fy {
            make(x, z, yd)
        } else {
            make(x, yd, z)
        }
    } else if fy > dz {
        make(yd, z, x)
    } else if dx > fy {
        make(z, x, yd)
    } else {
        make(z, yd, x)
    }
}

fn api_to_dir(d: mod_api::Direction) -> Dir {
    match d {
        mod_api::Direction::Down => Dir::Down,
        mod_api::Direction::Up => Dir::Up,
        mod_api::Direction::North => Dir::North,
        mod_api::Direction::South => Dir::South,
        mod_api::Direction::West => Dir::West,
        mod_api::Direction::East => Dir::East,
    }
}

fn dir_name(d: Dir) -> &'static str {
    d.name()
}

impl Feature for Boxes {
    fn name(&self) -> &'static str {
        "packages::boxes"
    }

    fn register(&self, registrar: &mut dyn Registrar, _context: &RegistrationContext) {
        let packagers = registrar.block_entity_type("packager").blocks(&["packager"]).build();
        let attached = registrar.block_entity_part(&packagers, PackagerEntity);
        debug_assert!(attached.is_ok(), "the packager part attaches once: {attached:?}");
        let repackagers = registrar.block_entity_type("repackager").blocks(&["repackager"]).build();
        let attached = registrar.block_entity_part(&repackagers, PackagerEntity);
        debug_assert!(attached.is_ok(), "the repackager part attaches once: {attached:?}");
        let hatches = registrar.block_entity_type("item_hatch").blocks(&["item_hatch"]).build();
        let attached = registrar.block_entity_part(&hatches, HatchEntity);
        debug_assert!(attached.is_ok(), "the hatch part attaches once: {attached:?}");
        for name in [packager::PACKAGER, packager::REPACKAGER] {
            let key = registrar.block_key(name);
            registrar.block_capability_before_game(&mod_api::ITEMS, &key, |_, at, _, _| {
                Some(Box::new(packager::PackagerItems { level: at.level, pos: at.pos })
                    as Box<dyn mod_api::ResourceHandler<mod_api::ItemResource>>)
            });
        }
        package_filter::register(registrar);
        let mut known: Vec<&str> = package::STYLES.iter().map(|s| s.id).collect();
        known.extend(["create:filter", "create:attribute_filter", package_filter::ITEM]);
        package::remember_keys(registrar, &known);
    }

    fn component_types(&self, types: &mut Vec<String>) {
        types.extend(package::COMPONENTS.iter().map(|s| s.to_string()));
    }

    fn level_tick(&self, host: &mut dyn ServerHost, level: LevelRef) {
        let dim = level.dimension_id().to_owned();
        let take = |queue: &Mutex<Vec<(String, [i32; 3])>>| {
            let mut q = queue.lock().unwrap();
            let (mine, rest): (Vec<_>, Vec<_>) = q.drain(..).partition(|(d, _)| *d == dim);
            *q = rest;
            let mut out: Vec<[i32; 3]> = mine.into_iter().map(|(_, p)| p).collect();
            out.sort();
            out.dedup();
            out
        };
        // `PackagerBlock.neighborChanged`: POWERED follows the signal, and a rising edge activates.
        for pos in take(&REDSTONE) {
            let Some(at) = At::of(&*host, level, pos) else { continue };
            let was = level.block_property(&*host, pos, "powered").as_deref() == Some("true");
            let now = level.has_neighbor_signal(&*host, pos);
            if was == now {
                continue;
            }
            crate::kinetics::world::set_property(host, level, pos, "powered", if now { "true" } else { "false" });
            if !was {
                let _ = packager::with(host, level, at.pos, packager::activate);
            }
        }
        for pos in take(&PLACED) {
            if At::of(&*host, level, pos).is_none() {
                continue;
            }
            let now = level.has_neighbor_signal(&*host, pos);
            let was = level.block_property(&*host, pos, "powered").as_deref() == Some("true");
            if now != was {
                crate::kinetics::world::set_property(host, level, pos, "powered", if now { "true" } else { "false" });
            }
        }
        for pos in take(&CLOSING) {
            if level.block(&*host, pos).is_some_and(|b| b.id(&*host) == hatch::HATCH) {
                crate::kinetics::world::set_property(host, level, pos, "open", "false");
            }
        }
    }

    fn entity_place(&self, host: &mut dyn ServerHost, event: &mut mod_api::EntityPlaceEvent) -> Flow {
        let placed = host.block_state_string(event.state).unwrap_or_default();
        let id = placed.split('[').next().unwrap_or_default();
        if id == packager::PACKAGER || id == packager::REPACKAGER {
            let dim = host.dimension().to_owned();
            PLACED.lock().unwrap().push((dim, [event.pos.x, event.pos.y, event.pos.z]));
        }
        Flow::Continue
    }

    fn state_for_placement(&self, level: &dyn LevelHost, event: &mod_api::StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        let id = level.state_block(event.state)?;
        let ctx = event.context;
        let pos = [ctx.pos.x, ctx.pos.y, ctx.pos.z];
        match id {
            // `ItemHatchBlock.getStateForPlacement`: on the side of a block only, facing into it.
            hatch::HATCH => {
                let face = api_to_dir(ctx.face);
                if face.axis() == crate::kinetics::geometry::Axis::Y {
                    return Some(None);
                }
                let s = level.state_with_property(event.state, "facing", dir_name(face.opposite()))?;
                let s = level.state_with_property(s, "open", "false").unwrap_or(s);
                Some(Some(s))
            }
            // `PackagerBlock.getStateForPlacement`: away from an inventory beside it, nearest the
            // look first; else facing the player (away from them when sneaking).
            packager::PACKAGER | packager::REPACKAGER => {
                let order = ordered_by_nearest(ctx.yaw, ctx.pitch);
                let mut facing = None;
                for face in order {
                    let n = face.normal();
                    let at = [pos[0] + n[0], pos[1] + n[1], pos[2] + n[2]];
                    let Some(state) = level.block_state(at) else { continue };
                    let Some(nid) = level.state_block(state) else { continue };
                    if nid != packager::PACKAGER && nid != packager::REPACKAGER && is_inventory(nid) {
                        facing = Some(face.opposite());
                        break;
                    }
                }
                let facing = facing.unwrap_or(if ctx.sneaking { order[0] } else { order[0].opposite() });
                let s = level.state_with_property(event.state, "facing", dir_name(facing))?;
                // `POWERED` from the neighbours' signal isn't readable here: `entity_place`
                // queues it for after the tick.
                Some(Some(s))
            }
            _ => None,
        }
    }

    fn right_click_item(&self, mut host: HostSide, event: &mut mod_api::RightClickItemEvent<'_>) -> Flow {
        if package_filter::right_click(host.reborrow(), event) == Flow::Cancel {
            return Flow::Cancel;
        }
        open_package(host, event)
    }

    fn use_item_on_block(&self, host: HostSide, event: &mut mod_api::UseItemOnBlockEvent<'_>) -> Flow {
        // `ItemHatchHandler`: the hatch takes the click even when sneaking with an item, so it
        // answers before the item's use.
        if event.phase != UsePhase::ItemBeforeBlock {
            return Flow::Continue;
        }
        let click = event.click;
        // A click on the filter slot is the slot's (`ValueSettingsInputHandler` runs first).
        let on_slot = |h: &dyn Host, level: LevelRef| {
            let face = Dir::from_offset(click.hit.face);
            face.is_some_and(|face| {
                let nbt = h.block_entity(level, click.pos).and_then(|e| e.data(h));
                value_box::find(h, level, click.pos, face, click.hit.point, nbt.as_ref(), false).is_some()
            })
        };
        match host {
            HostSide::Server(h) => {
                let Some(level) = h.level(click.dimension.key().id()) else { return Flow::Continue };
                if !level.block(&*h, click.pos).is_some_and(|b| b.id(&*h) == hatch::HATCH) || on_slot(&*h, level) {
                    return Flow::Continue;
                }
                if click.hand != Hand::Main {
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
                let sneaking = crate::wrench::sneaking(&*h, click.player_entity_id);
                let result = hatch::deposit(h, level, click.pos, click.player, sneaking);
                if result == InteractionResult::Pass {
                    return Flow::Continue;
                }
                *event.cancellation_result = result;
                Flow::Cancel
            }
            HostSide::Client(h) => {
                let Some(level) = h.level(click.dimension.key().id()) else { return Flow::Continue };
                if !level.block(&*h, click.pos).is_some_and(|b| b.id(&*h) == hatch::HATCH) || on_slot(&*h, level) {
                    return Flow::Continue;
                }
                let sneaking = crate::wrench::sneaking(&*h, click.player_entity_id);
                let wrench = click.stack.is_some_and(|s| s.item().id(&*h) == "create:wrench");
                if sneaking && wrench {
                    return Flow::Continue;
                }
                *event.cancellation_result = InteractionResult::Success;
                Flow::Cancel
            }
        }
    }

    fn client_use(&self, host: &dyn ClientHost, event: &mod_api::UseItemOnBlockEvent<'_>) -> Option<InteractionResult> {
        if event.phase != UsePhase::Block {
            return None;
        }
        let click = event.click;
        let level = host.level(click.dimension.key().id())?;
        let id = level.block(host, click.pos)?.id(host);
        if id == hatch::HATCH && click.stack.is_none() {
            return Some(InteractionResult::Success);
        }
        if id != packager::PACKAGER && id != packager::REPACKAGER {
            return None;
        }
        let held = click.stack.map(|s| s.item().id(host));
        if passes_to_block(host, level, click.pos, held.as_deref()) {
            return None;
        }
        Some(InteractionResult::Success)
    }

    fn client_tick(&self, host: &mut dyn ClientHost) {
        package_filter::client_tick(host);
    }

    fn item_tooltip(&self, host: &dyn ClientHost, event: &mut mod_api::ItemTooltipEvent<'_>) {
        package_filter::tooltip(host, event);
        package_tooltip(host, event);
    }

    fn screen_render(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
        package_filter::render(host, event);
    }

    fn screen_mouse_pressed(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        if host.mod_screen() != Some("create") {
            return Flow::Continue;
        }
        package_filter::mouse_pressed(host, event)
    }

    fn screen_key_pressed(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> Flow {
        if host.mod_screen() != Some("create") {
            return Flow::Continue;
        }
        package_filter::key_pressed(host, event)
    }

    fn screen_char_typed(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> Flow {
        if host.mod_screen() != Some("create") {
            return Flow::Continue;
        }
        package_filter::char_typed(host, event)
    }

    fn parts(&self) -> &'static [Part] {
        render::PARTS
    }

    fn value_boxes(&self) -> &'static [ValueBoxes] {
        VALUE_BOXES
    }
}

/// `PackageItem.use` / `useOn` when sneaking: `open`. The box goes, its contents go into the
/// inventory (what doesn't fit drops), with a pop.
fn open_package(host: HostSide, event: &mut mod_api::RightClickItemEvent<'_>) -> Flow {
    let click = event.click;
    let h: &dyn Host = match &host {
        HostSide::Server(h) => &**h,
        HostSide::Client(h) => &**h,
    };
    if !package::is_package(h, click.stack) || !crate::wrench::sneaking(h, click.player_entity_id) {
        return Flow::Continue;
    }
    if let HostSide::Server(host) = host {
        let Some(player) = host.player(click.player) else { return Flow::Continue };
        let living = LivingRef::new(player.entity());
        let stack = click.stack.clone();
        let items = package::items(&*host, &stack);
        let _ = living.set_hand_item(host, click.hand, stack.shrink(1));
        // A spawn egg spawns its mob a block ahead of the player (one egg of the stack).
        let ahead = player.entity().position(&*host).zip(player.entity().rotation(&*host)).map(|(p, [yaw, _])| {
            let (s, c) = yaw.to_radians().sin_cos();
            [(p[0] - f64::from(s)).floor() + 0.5, p[1].floor(), (p[2] + f64::from(c)).floor() + 0.5]
        });
        let dim = click.dimension.key().id().to_owned();
        for item in items {
            let id = item.item().id(&*host);
            let mut left = Some(item);
            if let (Some(kind), Some(at), Some(egg)) = (id.strip_suffix("_spawn_egg"), ahead, left.as_ref()) {
                let kind = spawn_egg_entity(egg).unwrap_or_else(|| kind.to_owned());
                if host.summon(&dim, &kind, at, Compound::new()).is_some() {
                    left = left.and_then(|s| s.shrink(1));
                }
            }
            if let Some(item) = left {
                let _ = player.give_stack(host, item);
            }
        }
        if let Some(level) = host.level(click.dimension.key().id()) {
            crate::fx::play_at_block(host, level, crate::fx::sounds::PACKAGE_POP, click.pos, 1.0, 1.0);
        }
    }
    *event.cancellation_result = InteractionResult::Success;
    Flow::Cancel
}

/// The entity a spawn egg names in its `minecraft:entity_data` component, if it has one.
fn spawn_egg_entity(stack: &mod_api::ItemStack) -> Option<String> {
    let comps = stack.components()?.as_nbt();
    let Some(Tag::Compound(data)) = comps.get(&"minecraft:entity_data".into()) else { return None };
    match data.get(&"id".into()) {
        Some(Tag::String(s)) => Some(s.to_string_lossy()),
        _ => None,
    }
}

/// `PackageItem.appendHoverText`: `→ address` in gold, then up to three of its stacks
/// (`name xN`) and "and N more...".
fn package_tooltip(host: &dyn ClientHost, event: &mut mod_api::ItemTooltipEvent<'_>) {
    if !package::is_package(host, event.stack) {
        return;
    }
    let mut lines: Vec<Text> = Vec::new();
    if package::has_address(event.stack) {
        lines.push(crate::ui::colored(Text::literal(format!("→ {}", package::address(event.stack))), 0xFFAA00, false));
    }
    let contents = package::contents(host, event.stack);
    let has_contents = event
        .stack
        .components()
        .is_some_and(|c| c.as_nbt().get(&package::CONTENTS.into()).is_some());
    if has_contents {
        let (mut visible, mut skipped) = (0, 0);
        for s in contents.iter().flatten() {
            if s.item().id(host).ends_with("_spawn_egg") {
                continue;
            }
            if visible > 2 {
                skipped += 1;
                continue;
            }
            visible += 1;
            let name = s.display_name(host).unwrap_or_else(|| Text::literal(s.item().id(host)));
            lines.push(crate::ui::colored(name.append(Text::literal(format!(" x{}", s.count()))), 0xAAAAAA, false));
        }
        if skipped > 0 {
            let more = Text::translate("container.shulkerBox.more", vec![Text::literal(skipped.to_string())]);
            let mut style = mod_api::text::TextStyle::default();
            style.italic = Some(true);
            lines.push(more.with_style(style));
        }
    }
    let at = 1.min(event.lines.len());
    for (i, l) in lines.into_iter().enumerate() {
        event.lines.insert(at + i, (l, u32::MAX));
    }
}
