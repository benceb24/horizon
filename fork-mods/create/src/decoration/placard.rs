//! The placard (`decoration/placard`: `PlacardBlock`, `PlacardBlockEntity`, `PlacardRenderer`).
//!
//! An item put on it with a click stays shown on its face; clicking it again with the same item
//! (and components) powers it for 19 ticks with Create's confirm sound, another item plays the
//! deny sound. The item drops when the placard is broken.

use mod_api::{
    BlockEntityPart, BlockEntitySubmitEvent, BlockEntityTickEvent, BlockEntityTicksEvent, BlockPart, BlockState,
    BlockUpdateFlags, ClientHost, Compound, Host, InteractionResult, ItemStack, LevelHost, LevelRef, LivingRef,
    NeighbourUpdate, ServerHost, SoundSource, Tag,
};

use crate::kinetics::geometry::Dir;
use crate::kinetics::world as kw;
use crate::redstone::state::{prop, with_bool};

/// Create's keys.
pub const ITEM: &str = "Item";
pub const POWERED_TICKS: &str = "PoweredTicks";

fn face_dir(d: mod_api::Direction) -> Dir {
    Dir::from_offset(crate::fluids::dir_vec(d)).unwrap_or(Dir::Up)
}

fn offset(p: [i32; 3], d: Dir) -> [i32; 3] {
    let n = d.normal();
    [p[0] + n[0], p[1] + n[1], p[2] + n[2]]
}

/// `getConnectedDirection`: where its back is.
fn connected(host: &dyn Host, state: BlockState) -> Dir {
    match prop(host, state, "face").as_deref() {
        Some("floor") => Dir::Up,
        Some("ceiling") => Dir::Down,
        _ => prop(host, state, "facing").and_then(|f| Dir::parse(&f)).unwrap_or(Dir::North),
    }
}

/// `updateNeighbours`: around it and around the block it hangs on.
fn update_neighbours(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], state: BlockState) {
    let back = connected(&*host, state).opposite();
    let _ = level.update_neighbors(host, pos, state, NeighbourUpdate::Neighbours);
    let _ = level.update_neighbors(host, offset(pos, back), state, NeighbourUpdate::Neighbours);
}

fn held(host: &dyn Host, nbt: &Compound) -> Option<ItemStack> {
    match nbt.get(&ITEM.into()) {
        Some(Tag::Compound(c)) => ItemStack::from_nbt(host, c).filter(|s| s.count() > 0),
        _ => None,
    }
}

/// `useItemOn`.
fn use_on(host: &mut dyn ServerHost, click: &mod_api::BlockClick<'_>, state: BlockState) -> Option<InteractionResult> {
    if crate::wrench::sneaking(&*host, click.player_entity_id) {
        return None;
    }
    let level = host.level(click.dimension.key().id())?;
    let pos = click.pos;
    let entity = host.block_entity(level, pos)?;
    let nbt = entity.data(&*host).unwrap_or_default();
    let in_block = held(&*host, &nbt);
    let in_hand = click.stack.filter(|s| s.count() > 0).cloned();
    let at = pos.map(|v| f64::from(v) + 0.5);
    let player = host.player(click.player)?;
    match (in_hand, in_block) {
        (Some(hand), None) => {
            let _ = level.play_sound(host, "minecraft:entity.item_frame.add_item", at, SoundSource::Blocks, 1.0, 1.0);
            let mut one = hand.clone();
            let _ = one.set_count(1);
            let mut write = Compound::new();
            if let Some(c) = one.to_nbt(&*host) {
                write.insert(ITEM.into(), Tag::Compound(c));
            }
            let _ = entity.merge_data(host, write);
            if !player.is_creative(&*host).unwrap_or(false) {
                let _ = LivingRef::new(player.entity()).set_hand_item(host, click.hand, hand.shrink(1));
            }
            crate::features::shared().kinetics.sync(level.dimension_id(), pos);
            Some(InteractionResult::Success)
        }
        (None, _) => Some(InteractionResult::Fail),
        (Some(_), Some(_)) if prop(&*host, state, "powered").as_deref() == Some("true") => Some(InteractionResult::Fail),
        (Some(hand), Some(inside)) => {
            // `ItemStack.isSameItemSameComponents` (a filter's own test is not ported).
            if !(hand.same_item(&inside) && hand.same_components(&inside)) {
                let _ = level.play_sound(host, "create:deny", at, SoundSource::Blocks, 1.0, 1.0);
                return Some(InteractionResult::Success);
            }
            let _ = level.play_sound(host, "create:confirm", at, SoundSource::Blocks, 1.0, 1.0);
            let powered = with_bool(&*host, state, "powered", true)?;
            let _ = level.set_block(host, pos, powered, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
            update_neighbours(host, level, pos, state);
            let mut write = Compound::new();
            write.insert(POWERED_TICKS.into(), Tag::Int(19));
            let _ = entity.merge_data(host, write);
            crate::features::shared().kinetics.sync(level.dimension_id(), pos);
            let options = crate::fx::options("minecraft:dust");
            if let Some(options) = options {
                let back = connected(&*host, state).normal().map(f64::from);
                let c = [0, 1, 2].map(|i| at[i] - back[i] * 0.45);
                let spread = back.map(|v| if v == 0.0 { 0.25 } else { 0.0 });
                crate::fx::send(host, level, &options, None, c, spread, 0.0, 10);
            }
            Some(InteractionResult::Success)
        }
    }
}

/// `PlacardBlock.attack` (survival only, as `Block.attack` is): a hit gives the shown item back
/// (`placeItemBackInInventory`) with the item frame's remove sound. The dig goes on, as in Create.
pub fn left_click_block(host: &mut dyn ServerHost, event: &mut mod_api::LeftClickBlockEvent) -> mod_api::Flow {
    let flow = mod_api::Flow::Continue;
    let block = host.block_state_string(event.state).unwrap_or_default();
    if block.split('[').next() != Some("create:placard") {
        return flow;
    }
    let Some(player) = host.players().acting_player() else { return flow };
    if player.is_creative(&*host).unwrap_or(false) || player.is_spectator(&*host).unwrap_or(false) {
        return flow;
    }
    let Some(level) = player.level(&*host) else { return flow };
    let pos = event.pos;
    let Some(entity) = host.block_entity(level, pos) else { return flow };
    let nbt = entity.data(&*host).unwrap_or_default();
    let Some(stack) = held(&*host, &nbt) else { return flow };
    let _ = player.give_stack(host, stack);
    let at = pos.map(|v| f64::from(v) + 0.5);
    let _ = level.play_sound(host, "minecraft:entity.item_frame.remove_item", at, SoundSource::Blocks, 1.0, 1.0);
    let mut nbt = nbt;
    nbt.remove(&ITEM.into());
    let _ = entity.replace_data(host, nbt);
    crate::features::shared().kinetics.sync(level.dimension_id(), pos);
    flow
}

/// Items of placards removed since the last level tick.
static REMOVED: std::sync::Mutex<Vec<([i32; 3], Compound)>> = std::sync::Mutex::new(Vec::new());

/// Pops the removed placards' items.
pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef) {
    let removed: Vec<_> = {
        let mut all = REMOVED.lock().unwrap();
        let (mine, rest): (Vec<_>, Vec<_>) = all.drain(..).partition(|(p, _)| level.is_loaded(&*host, *p));
        *all = rest;
        mine
    };
    for (p, c) in removed {
        if let Some(stack) = ItemStack::from_nbt(&*host, &c) {
            let _ = level.spawn_item(host, p[0] as f64 + 0.5, p[1] as f64 + 0.5, p[2] as f64 + 0.5, stack, 10);
        }
    }
}

/// The placard block.
pub struct PlacardBlock;

#[mod_api::horizon_part]
impl BlockPart for PlacardBlock {
    /// `FaceAttachedHorizontalDirectionalBlock.getStateForPlacement`, a floor placard turned round.
    fn state_for_placement(&self, level: &dyn LevelHost, event: &mut mod_api::StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        let ctx = event.context;
        let horizontal = crate::placement::horizontal_looking(ctx.yaw);
        let looking = Dir::nearest_looking(ctx.yaw, ctx.pitch);
        let clicked = Some(face_dir(ctx.face).opposite()).filter(|_| !ctx.replace_clicked);
        let pos = [ctx.pos.x, ctx.pos.y, ctx.pos.z];
        let holds = |d: Dir| {
            level
                .block_state(offset(pos, d))
                .and_then(|s| level.state_block(s).map(|b| !matches!(b, "minecraft:air" | "minecraft:cave_air" | "minecraft:water")))
                .unwrap_or(false)
        };
        let order = clicked.into_iter().chain([looking]).chain(Dir::ALL);
        let pick = order.clone().find(|&d| holds(d)).or_else(|| order.clone().next())?;
        let (face, facing) = crate::redstone::logic::lever::placement(pick, horizontal);
        let facing = if face == "floor" { facing.opposite() } else { facing };
        let s = level.state_with_property(event.state, "face", face)?;
        let s = level.state_with_property(s, "facing", facing.name())?;
        Some(Some(s))
    }

    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut mod_api::UseItemOnEvent<'_>) -> Option<InteractionResult> {
        use_on(host, event.click, event.state)
    }

    fn is_signal_source(&self, _level: &dyn LevelHost, event: &mut mod_api::IsSignalSourceEvent) {
        event.source = true;
    }

    fn block_signal(&self, level: &dyn LevelHost, event: &mut mod_api::BlockSignalEvent) {
        if !event.direct && level.state_property(event.state, "powered") == Some("true") {
            event.signal = 15;
        }
    }
}

/// `PlacardBlockEntity`.
pub struct PlacardEntity;

#[mod_api::horizon_part]
impl BlockPart for PlacardEntity {}

#[mod_api::horizon_part]
impl BlockEntityPart for PlacardEntity {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let ticks = kw::get_i32(&event.entity.nbt, POWERED_TICKS);
        if ticks == 0 {
            *event.reply = mod_api::BlockEntityTickReply::Unchanged;
            return;
        }
        event.entity.nbt.insert(POWERED_TICKS.into(), Tag::Int(ticks - 1));
        if ticks - 1 <= 0 {
            let dim = host.dimension().to_owned();
            let Some(level) = host.level(&dim) else { return };
            let pos = event.pos;
            if let Some(state) = level.block_state(&*host, pos) {
                if let Some(off) = with_bool(&*host, state, "powered", false) {
                    let _ = level.set_block(host, pos, off, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
                    update_neighbours(host, level, pos, state);
                }
            }
        }
    }

    /// `onRemove`: the item pops out (on the level's next tick: no host here to read it).
    fn pre_remove_side_effects(&self, _level: &mut dyn mod_api::LevelRandomHost, event: &mut mod_api::PreRemoveSideEffectsEvent<'_>) {
        if let Some(Tag::Compound(c)) = event.entity.nbt.get(&ITEM.into()) {
            REMOVED.lock().unwrap().push(([event.pos.x, event.pos.y, event.pos.z], c.clone()));
        }
    }

    fn block_entity_update_tag(&self, event: &mut mod_api::BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let mut tag = Compound::new();
        for key in [ITEM, POWERED_TICKS] {
            if let Some(v) = event.entity.nbt.get(&key.into()) {
                tag.insert(key.into(), v.clone());
            }
        }
        Some(tag)
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        draw(host, event);
    }
}

/// `PlacardRenderer.renderSafe`.
fn draw(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    let Some(stack) = held(host, &event.entity.nbt) else {
        return;
    };
    let state = event.state;
    let facing = prop(host, state, "facing").and_then(|f| Dir::parse(&f)).unwrap_or(Dir::North);
    let face = prop(host, state, "face").unwrap_or_default();
    let draw = &mut *event.draw;
    let yaw = (if face == "ceiling" { 180.0 } else { 0.0 }) + 180.0 + horizontal_angle(facing);
    let pitch = match face.as_str() {
        "ceiling" => -90.0,
        "floor" => 90.0,
        _ => 0.0,
    };
    draw.push();
    draw.translate([0.5, 0.5, 0.5]);
    draw.rotate_about([0.0, 1.0, 0.0], yaw, [0.0; 3]);
    draw.rotate_about([1.0, 0.0, 0.0], pitch, [0.0; 3]);
    draw.translate([0.0, 0.0, 0.28125]);
    // `isGui3d`: block items draw at 0.5, flat items at 0.375.
    let block_item = host.block_key(&stack.item().id(host)).is_some();
    let s = if block_item { 0.5 } else { 0.375 };
    draw.scale([s; 3]);
    draw.item(&stack, mod_api::ItemDisplayContext::Fixed, None, 0);
    draw.pop();
}

/// `AngleHelper.horizontalAngle`.
fn horizontal_angle(d: Dir) -> f32 {
    match d {
        Dir::South => 0.0,
        Dir::West => -90.0,
        Dir::North => 180.0,
        Dir::East => 90.0,
        _ => 0.0,
    }
}

pub fn register(registrar: &mut dyn mod_api::Registrar) {
    let ty = registrar.block_entity_type("placard").blocks(&["placard"]).build();
    let attached = registrar.block_entity_part(&ty, PlacardEntity);
    debug_assert!(attached.is_ok(), "placard: {attached:?}");
    let key = registrar.block_key("create:placard");
    registrar.block_part(key, PlacardBlock);
}
