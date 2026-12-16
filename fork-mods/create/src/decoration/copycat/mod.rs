//! Copycat panels and steps (`decoration/copycat`: `CopycatBlock`, `CopycatBlockEntity`,
//! `CopycatPanelBlock`, `CopycatStepBlock`, `CopycatPanelModel`, `CopycatStepModel`).
//!
//! A copycat takes the look of a block: clicking it with a block item that is a full cube (or in
//! `#create:copycat_allow`) keeps that block's state as its `Material` and the item as `Item` in
//! its block entity. Clicking it again with the same block turns the material (`cycleMaterial`:
//! a log's axis, a furnace's facing, a lamp's light). A wrench takes the material back (to the
//! inventory unless creative); breaking the copycat drops it, except in creative.
//!
//! Create's blockstates point at `minecraft:air` and its `CopycatModel` crops the material's
//! quads to the panel or step. Here the block model is empty (`tools/decl/q6.py`) and the block
//! entity draws the material's faces ([`draw`]): the material's own sides
//! (`ClientHost::block_sprites`) cut to the same pieces Create's models cut, and moved where
//! Create moves them, so neighbouring copycats line up as the material's blocks would.
//!
//! Not ported: the panel's and step's placement helpers (`PlacementHelpers`), iron bars and
//! trapdoors as panel materials (`CopycatSpecialCases`), connected textures across copycats, the
//! material's hardness, sound and light (`getDestroyProgress`, `getSoundType`, `getLightEmission`).

pub mod draw;

use mod_api::{
    BlockEntityPart, BlockEntitySubmitEvent, BlockPart, BlockState, ClientHost, Compound, Flow, Host, HostBlockStates, HostSide,
    InteractionResult, ItemStack, LevelHost, LevelRef, LivingRef, ServerHost, SoundSource, Tag,
};

use crate::kinetics::geometry::{Axis, Dir};

/// Create's keys.
pub const ITEM: &str = "Item";
pub const MATERIAL: &str = "Material";

/// `AllBlocks.COPYCAT_BASE`: the material of a copycat with none.
pub const BASE: &str = "create:copycat_base";

pub const PANEL: &str = "create:copycat_panel";
pub const STEP: &str = "create:copycat_step";

pub fn is_copycat(block: &str) -> bool {
    matches!(block, PANEL | STEP)
}

fn block_of(state: &str) -> &str {
    state.split('[').next().unwrap_or(state)
}

/// The material's state (`NbtUtils.readBlockState`: `Name` and `Properties`), as `/setblock`
/// writes it; the copycat base when there is none.
pub fn material(nbt: &Compound) -> String {
    let Some(Tag::Compound(m)) = nbt.get(&MATERIAL.into()) else { return BASE.to_owned() };
    let Some(Tag::String(name)) = m.get(&"Name".into()) else { return BASE.to_owned() };
    let mut props: Vec<(String, String)> = match m.get(&"Properties".into()) {
        Some(Tag::Compound(p)) => p
            .iter()
            .filter_map(|(k, v)| match v {
                Tag::String(s) => Some((k.to_string_lossy().to_string(), s.to_string_lossy().to_string())),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    let name = name.to_string_lossy().to_string();
    props.sort();
    if props.is_empty() {
        name
    } else {
        let p: Vec<String> = props.iter().map(|(k, v)| format!("{k}={v}")).collect();
        format!("{name}[{}]", p.join(","))
    }
}

/// `NbtUtils.writeBlockState` of a state written as `/setblock` takes it.
pub fn material_tag(state: &str) -> Compound {
    let mut c = Compound::new();
    let (name, props) = match state.split_once('[') {
        Some((n, p)) => (n, p.trim_end_matches(']')),
        None => (state, ""),
    };
    c.insert("Name".into(), Tag::String(name.into()));
    let mut p = Compound::new();
    for kv in props.split(',').filter(|s| !s.is_empty()) {
        if let Some((k, v)) = kv.split_once('=') {
            p.insert(k.into(), Tag::String(v.into()));
        }
    }
    if !p.is_empty() {
        c.insert("Properties".into(), Tag::Compound(p));
    }
    c
}

/// `hasCustomMaterial`.
pub fn has_custom_material(nbt: &Compound) -> bool {
    block_of(&material(nbt)) != BASE
}

fn props_of(state: &str) -> Vec<(String, String)> {
    state
        .split_once('[')
        .map(|(_, p)| p.trim_end_matches(']'))
        .unwrap_or("")
        .split(',')
        .filter_map(|kv| kv.split_once('=').map(|(k, v)| (k.to_owned(), v.to_owned())))
        .collect()
}

fn with_props(block: &str, props: &[(String, String)]) -> String {
    if props.is_empty() {
        return block.to_owned();
    }
    let p: Vec<String> = props.iter().map(|(k, v)| format!("{k}={v}")).collect();
    format!("{block}[{}]", p.join(","))
}

fn set_prop(state: &str, key: &str, value: &str) -> String {
    let mut props = props_of(state);
    for (k, v) in props.iter_mut() {
        if k == key {
            *v = value.to_owned();
        }
    }
    with_props(block_of(state), &props)
}

/// The values a property of `block` takes, in the block's order (Java's `Property.getPossibleValues`).
fn values_of(host: &dyn Host, block: mod_api::BlockKey, key: &str) -> Option<Vec<String>> {
    let defs = host.block_states().definition(block)?;
    defs.into_iter().find(|p| p.name == key).map(|p| p.values)
}

/// What kind of orientation a property is, as `BlockStateProperties` names them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Orient {
    /// `FACING`: six directions.
    Facing,
    /// `HORIZONTAL_FACING`.
    HorizontalFacing,
    /// `AXIS`.
    Axis,
    /// `HORIZONTAL_AXIS`.
    HorizontalAxis,
}

fn orient_of(key: &str, values: &[String]) -> Option<Orient> {
    let has = |v: &str| values.iter().any(|x| x == v);
    match key {
        "facing" if has("up") && has("down") && values.len() == 6 => Some(Orient::Facing),
        "facing" if values.len() == 4 && has("north") && has("east") => Some(Orient::HorizontalFacing),
        "axis" if values.len() == 3 => Some(Orient::Axis),
        "axis" if values.len() == 2 && has("x") && has("z") => Some(Orient::HorizontalAxis),
        _ => None,
    }
}

/// `CopycatBlock.getAcceptedBlockState`: the material `stack` gives a copycat, turned to the
/// clicked `face`; None when it isn't a block or Create refuses it. `level` reads shapes; on the
/// client a shape it can't read doesn't refuse.
pub fn accepted(host: &dyn Host, level: LevelRef, pos: [i32; 3], stack: &ItemStack, face: Option<Dir>) -> Option<String> {
    if stack.count() == 0 {
        return None;
    }
    let block = host.item_block(stack.item())?;
    let name = mod_api::BlockMetadata::name(&host.block_states(), block).ok()?.to_owned();
    if is_copycat(&name) || name == "minecraft:air" {
        return None;
    }
    let default = host.block_state_default(block)?;
    if host.block_in_tag(block, "create:copycat_allow") != Some(true) {
        if host.block_in_tag(block, "create:copycat_deny") == Some(true) {
            return None;
        }
        // `instanceof EntityBlock`, `instanceof StairBlock`.
        if host.block_states().has_block_entity(default) == Some(true) {
            return None;
        }
        if host.block_in_tag(block, "minecraft:stairs") == Some(true) {
            return None;
        }
        // The outline must span the whole block; the collision must not be empty.
        if let Some(outline) = level.block_shape(host, default, pos, mod_api::BlockShapeKind::Outline) {
            if outline.is_empty() || !bounds_full(&outline) {
                return None;
            }
        }
        if let Some(collision) = level.block_shape(host, default, pos, mod_api::BlockShapeKind::Collision) {
            if collision.is_empty() {
                return None;
            }
        }
    }
    let mut state = host.block_state_string(default)?;
    if let Some(face) = face {
        let axis = face.axis();
        for (key, _) in props_of(&state) {
            let Some(values) = values_of(host, block, &key) else { continue };
            match orient_of(&key, &values) {
                Some(Orient::Facing) => state = set_prop(&state, &key, face.name()),
                Some(Orient::HorizontalFacing) if axis != Axis::Y => state = set_prop(&state, &key, face.name()),
                Some(Orient::Axis) => state = set_prop(&state, &key, axis.name()),
                Some(Orient::HorizontalAxis) if axis != Axis::Y => state = set_prop(&state, &key, axis.name()),
                _ => {}
            }
        }
    }
    Some(state)
}

fn bounds_full(boxes: &[[f64; 6]]) -> bool {
    let mut b = [f64::MAX, f64::MAX, f64::MAX, f64::MIN, f64::MIN, f64::MIN];
    for x in boxes {
        for i in 0..3 {
            b[i] = b[i].min(x[i]);
            b[i + 3] = b[i + 3].max(x[i + 3]);
        }
    }
    let e = 1e-6;
    b[0].abs() < e && b[1].abs() < e && b[2].abs() < e && (b[3] - 1.0).abs() < e && (b[4] - 1.0).abs() < e && (b[5] - 1.0).abs() < e
}

/// `CopycatBlockEntity.cycleMaterial`: the material turned once, or None when it can't turn.
pub fn cycled(host: &dyn Host, material: &str) -> Option<String> {
    let block = host.block_state_id(material)?.block();
    let props = props_of(material);
    let get = |k: &str| props.iter().find(|(p, _)| p == k).map(|(_, v)| v.as_str());
    let cycle = |key: &str| -> Option<String> {
        let values = values_of(host, block, key)?;
        let now = values.iter().position(|v| Some(v.as_str()) == get(key))?;
        Some(set_prop(material, key, &values[(now + 1) % values.len()]))
    };
    // A trapdoor's half, when it is open (`TrapDoorBlock.HALF`, `OPEN`).
    if get("half").is_some() && get("open") == Some("true") {
        return cycle("half");
    }
    if let Some(values) = values_of(host, block, "facing") {
        match orient_of("facing", &values) {
            Some(Orient::Facing) => return cycle("facing"),
            Some(Orient::HorizontalFacing) => {
                let d = Dir::parse(get("facing")?)?;
                return Some(set_prop(material, "facing", crate::wrench::clockwise(d, Axis::Y).name()));
            }
            _ => {}
        }
    }
    if get("axis").is_some() {
        return cycle("axis");
    }
    if get("lit").is_some() {
        return cycle("lit");
    }
    if get("powering").is_some() {
        return cycle("powering");
    }
    None
}

fn sync(level: LevelRef, pos: [i32; 3]) {
    crate::features::shared().kinetics.sync(level.dimension_id(), pos);
}

fn offset(p: [i32; 3], d: Dir) -> [i32; 3] {
    let n = d.normal();
    [p[0] + n[0], p[1] + n[1], p[2] + n[2]]
}

/// `CopycatBlockEntity.setMaterial`: a new material block takes the exact state of a neighbouring
/// copycat of the same state that already has that block (so a wall of logs lines up).
fn set_material(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], mut material: String) {
    let Some(entity) = host.block_entity(level, pos) else { return };
    let nbt = entity.data(&*host).unwrap_or_default();
    let wrapper = level.block_state(&*host, pos).and_then(|s| host.block_state_string(s)).unwrap_or_default();
    if block_of(&self::material(&nbt)) != block_of(&material) {
        for d in Dir::ALL {
            let n = offset(pos, d);
            let same = level.block_state(&*host, n).and_then(|s| host.block_state_string(s)).is_some_and(|s| s == wrapper);
            if !same {
                continue;
            }
            let Some(other) = host.block_entity(level, n).and_then(|e| e.data(&*host)) else { continue };
            let other = self::material(&other);
            if block_of(&other) == block_of(&material) {
                material = other;
                break;
            }
        }
    }
    let mut write = Compound::new();
    write.insert(MATERIAL.into(), Tag::Compound(material_tag(&material)));
    let _ = entity.merge_data(host, write);
    sync(level, pos);
}

fn set_item(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], stack: Option<&ItemStack>) {
    let Some(entity) = host.block_entity(level, pos) else { return };
    let mut nbt = entity.data(&*host).unwrap_or_default();
    match stack.and_then(|s| {
        let mut one = s.clone();
        let _ = one.set_count(1);
        one.to_nbt(&*host)
    }) {
        Some(c) => {
            nbt.insert(ITEM.into(), Tag::Compound(c));
        }
        None => {
            nbt.remove(&ITEM.into());
        }
    }
    let _ = entity.replace_data(host, nbt);
}

fn consumed(host: &dyn Host, nbt: &Compound) -> Option<ItemStack> {
    match nbt.get(&ITEM.into()) {
        Some(Tag::Compound(c)) => ItemStack::from_nbt(host, c).filter(|s| s.count() > 0),
        _ => None,
    }
}

fn material_sound(host: &dyn Host, material: &str) -> Option<mod_api::BlockSoundType> {
    host.block_states().sound(host.block_state_id(material)?)
}

/// `CopycatBlock.useItemOn`: apply a material, or turn the one it has.
fn use_on(host: &mut dyn ServerHost, click: &mod_api::BlockClick<'_>) -> Option<InteractionResult> {
    let stack = click.stack.filter(|s| s.count() > 0)?;
    let level = host.level(click.dimension.key().id())?;
    let pos = click.pos;
    let face = Dir::from_offset(click.hit.face);
    let material = accepted(&*host, level, pos, stack, face)?;
    let nbt = host.block_entity(level, pos)?.data(&*host).unwrap_or_default();
    let current = self::material(&nbt);
    let at = pos.map(|v| f64::from(v) + 0.5);
    if block_of(&current) == block_of(&material) {
        let turned = cycled(&*host, &current)?;
        set_material(host, level, pos, turned);
        let _ = level.play_sound(host, "minecraft:entity.item_frame.add_item", at, SoundSource::Blocks, 0.75, 0.95);
        return Some(InteractionResult::Success);
    }
    if has_custom_material(&nbt) {
        return None;
    }
    set_material(host, level, pos, material.clone());
    set_item(host, level, pos, Some(stack));
    if let Some(sound) = material_sound(&*host, &material) {
        let _ = level.play_sound(host, &sound.place, at, SoundSource::Blocks, 1.0, 0.75);
    }
    let player = host.player(click.player)?;
    if !player.is_creative(&*host).unwrap_or(false) {
        let _ = LivingRef::new(player.entity()).set_hand_item(host, click.hand, stack.clone().shrink(1));
    }
    Some(InteractionResult::Success)
}

/// The client's answer for the same click (Create: `isClientSide → SUCCESS`), so it doesn't place
/// the held block against the copycat or try the off hand.
pub fn client_use(host: &dyn ClientHost, click: &mod_api::BlockClick<'_>) -> Option<InteractionResult> {
    let stack = click.stack.filter(|s| s.count() > 0)?;
    let level = host.level(click.dimension.key().id())?;
    let block = level.block(host, click.pos)?.id(host);
    if !is_copycat(&block) || crate::wrench::sneaking(host, click.player_entity_id) {
        return None;
    }
    let material = accepted(host, level, click.pos, stack, Dir::from_offset(click.hit.face))?;
    let nbt = host.block_entity(level, click.pos).and_then(|e| e.data(host)).unwrap_or_default();
    let current = self::material(&nbt);
    if block_of(&current) == block_of(&material) {
        return cycled(host, &current).map(|_| InteractionResult::Success);
    }
    (!has_custom_material(&nbt)).then_some(InteractionResult::Success)
}

/// `CopycatBlock.onWrenched`: the wrench takes the material back (into the inventory unless
/// creative) and leaves the copycat base. None when it has no material (the wrench turns it).
fn take_back(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], player: u128) -> Option<InteractionResult> {
    let block = level.block(&*host, pos)?.id(&*host);
    if !is_copycat(&block) {
        return None;
    }
    let nbt = host.block_entity(level, pos)?.data(&*host).unwrap_or_default();
    if !has_custom_material(&nbt) {
        return None;
    }
    let player = host.player(player)?;
    if !player.is_creative(&*host).unwrap_or(false) {
        if let Some(stack) = consumed(&*host, &nbt) {
            let _ = player.give_stack(host, stack);
        }
    }
    // `levelEvent(2001)`: the material's break sound ((volume + 1) / 2, pitch × 0.8).
    if let Some(sound) = material_sound(&*host, &material(&nbt)) {
        let at = pos.map(|v| f64::from(v) + 0.5);
        let _ = level.play_sound(host, &sound.break_sound, at, SoundSource::Blocks, (sound.volume + 1.0) / 2.0, sound.pitch * 0.8);
    }
    set_material(host, level, pos, BASE.to_owned());
    set_item(host, level, pos, None);
    sync(level, pos);
    Some(InteractionResult::Success)
}

/// A wrench click (not sneaking): `onWrenched`.
pub fn wrench(host: &mut dyn ServerHost, click: &mod_api::BlockClick<'_>) -> Option<InteractionResult> {
    if crate::wrench::sneaking(&*host, click.player_entity_id) {
        return None;
    }
    let level = host.level(click.dimension.key().id())?;
    take_back(host, level, click.pos, click.player)
}

/// `CopycatBlock.onSneakWrenched` calls `onWrenched` before the wrench picks the block up: the
/// material goes back first, then the port's own pickup (`wrench::sneak_use`) goes on.
pub fn use_item_on_block(host: HostSide, event: &mut mod_api::UseItemOnBlockEvent<'_>) -> Flow {
    let HostSide::Server(host) = host else { return Flow::Continue };
    let click = event.click;
    if event.phase != mod_api::UsePhase::ItemBeforeBlock
        || !click.stack.is_some_and(|s| s.count() > 0 && s.item().id(&*host) == "create:wrench")
        || !crate::wrench::sneaking(&*host, click.player_entity_id)
    {
        return Flow::Continue;
    }
    if let Some(level) = host.level(click.dimension.key().id()) {
        let _ = take_back(host, level, click.pos, click.player);
    }
    Flow::Continue
}

/// `CopycatBlock.playerWillDestroy`: a creative player's break drops no material.
pub fn break_block(host: &mut dyn ServerHost, event: &mut mod_api::BreakBlockEvent<'_>) -> Flow {
    let flow = Flow::Continue;
    let block = host.block_state_string(event.state).unwrap_or_default();
    if !is_copycat(block_of(&block)) {
        return flow;
    }
    let Some(player) = host.players().acting_player() else { return flow };
    if !player.is_creative(&*host).unwrap_or(false) {
        return flow;
    }
    let Some(level) = player.level(&*host) else { return flow };
    set_item(host, level, event.pos, None);
    flow
}

/// Materials of copycats removed since the last level tick (`onRemove` pops the consumed item).
static REMOVED: std::sync::Mutex<Vec<([i32; 3], Compound)>> = std::sync::Mutex::new(Vec::new());

/// Pops the removed copycats' items.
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

/// `CopycatStepBlock.getStateForPlacement`: facing the way the player looks; the top half when
/// placed under a block or on the upper half of a side.
fn step_placement(level: &dyn LevelHost, event: &mut mod_api::StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
    let ctx = event.context;
    let facing = crate::placement::horizontal_looking(ctx.yaw);
    let s = level.state_with_property(event.state, "facing", facing.name())?;
    let top = match ctx.face {
        mod_api::Direction::Up => false,
        mod_api::Direction::Down => true,
        _ => ctx.hit[1] - f64::from(ctx.pos.y) > 0.5,
    };
    let s = level.state_with_property(s, "half", if top { "top" } else { "bottom" })?;
    Some(Some(s))
}

/// The copycat blocks.
pub struct CopycatBlock {
    step: bool,
}

#[mod_api::horizon_part]
impl BlockPart for CopycatBlock {
    fn state_for_placement(&self, level: &dyn LevelHost, event: &mut mod_api::StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        if self.step { step_placement(level, event) } else { None }
    }

    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut mod_api::UseItemOnEvent<'_>) -> Option<InteractionResult> {
        if crate::wrench::sneaking(&*host, event.click.player_entity_id) {
            return None;
        }
        if event.click.stack.is_some_and(|s| s.item().id(&*host) == "create:wrench") {
            return None;
        }
        use_on(host, event.click)
    }
}

/// `CopycatBlockEntity`.
pub struct CopycatEntity;

#[mod_api::horizon_part]
impl BlockPart for CopycatEntity {}

#[mod_api::horizon_part]
impl BlockEntityPart for CopycatEntity {
    /// `onRemove`: the consumed item pops out (on the level's next tick: no host here to read it).
    fn pre_remove_side_effects(&self, _level: &mut dyn mod_api::LevelRandomHost, event: &mut mod_api::PreRemoveSideEffectsEvent<'_>) {
        if let Some(Tag::Compound(c)) = event.entity.nbt.get(&ITEM.into()) {
            REMOVED.lock().unwrap().push(([event.pos.x, event.pos.y, event.pos.z], c.clone()));
        }
    }

    fn block_entity_update_tag(&self, event: &mut mod_api::BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let mut tag = Compound::new();
        for key in [ITEM, MATERIAL] {
            if let Some(v) = event.entity.nbt.get(&key.into()) {
                tag.insert(key.into(), v.clone());
            }
        }
        Some(tag)
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        draw::draw(host, event);
    }
}

pub fn register(registrar: &mut dyn mod_api::Registrar) {
    let ty = registrar.block_entity_type("copycat").blocks(&["copycat_panel", "copycat_step"]).build();
    let attached = registrar.block_entity_part(&ty, CopycatEntity);
    debug_assert!(attached.is_ok(), "copycat: {attached:?}");
    let panel = registrar.block_key(PANEL);
    registrar.block_part(panel, CopycatBlock { step: false });
    let step = registrar.block_key(STEP);
    registrar.block_part(step, CopycatBlock { step: true });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn material_tags_round_trip_in_setblock_order() {
        let tag = material_tag("minecraft:oak_log[axis=x]");
        let mut nbt = Compound::new();
        nbt.insert(MATERIAL.into(), Tag::Compound(tag));
        assert_eq!(material(&nbt), "minecraft:oak_log[axis=x]");
        assert_eq!(material(&Compound::new()), BASE);
        assert!(has_custom_material(&nbt));
    }

    #[test]
    fn orientation_properties_are_told_apart_by_their_values() {
        let v = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(orient_of("facing", &v(&["north", "east", "south", "west", "up", "down"])), Some(Orient::Facing));
        assert_eq!(orient_of("facing", &v(&["north", "south", "west", "east"])), Some(Orient::HorizontalFacing));
        assert_eq!(orient_of("axis", &v(&["x", "y", "z"])), Some(Orient::Axis));
        assert_eq!(orient_of("axis", &v(&["x", "z"])), Some(Orient::HorizontalAxis));
    }
}
