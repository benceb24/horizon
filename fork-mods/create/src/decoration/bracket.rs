//! Brackets (`decoration/bracket`: `BracketBlock`, `BracketBlockItem`,
//! `BracketedBlockEntityBehaviour`).
//!
//! A wooden or metal bracket isn't a block of its own in the world: used on a shaft, a cogwheel
//! or a fluid pipe it is kept in that block's block entity data as `Bracket` (the bracket's block
//! state, as `NbtUtils.writeBlockState` writes it) and drawn with it. The block keeps working; a
//! wrench takes the bracket off first; the bracket drops when the block goes.

use mod_api::{
    BlockEntitySubmitEvent, ClientHost, Compound, Flow, Host, HostSide, InteractionResult, ItemStack,
    LevelRef, ServerHost, SoundSource, Tag,
};

use crate::kinetics::geometry::{Axis, Dir};

/// `BracketedBlockEntityBehaviour`'s key.
pub const BRACKET: &str = "Bracket";

/// `BracketBlock.BracketType`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Type {
    Pipe,
    Cog,
    Shaft,
}

impl Type {
    fn name(self) -> &'static str {
        match self {
            Type::Pipe => "pipe",
            Type::Cog => "cog",
            Type::Shaft => "shaft",
        }
    }
}

/// The bracket blocks (`BracketBlock`).
fn is_bracket(id: &str) -> bool {
    matches!(id, "create:wooden_bracket" | "create:metal_bracket")
}

/// Blocks with a `BracketedBlockEntityBehaviour` that may hold one (`canHaveBracket`): the simple
/// shafts (`BracketedKineticBlockEntity`, `AbstractSimpleShaftBlock`), the fluid pipe
/// (`FluidPipeBlockEntity`, not encased) and the glass pipe (`StraightPipeBlockEntity`).
fn bracket_type(block: &str) -> Option<Type> {
    match block {
        "create:shaft" => Some(Type::Shaft),
        "create:cogwheel" | "create:large_cogwheel" => Some(Type::Cog),
        "create:fluid_pipe" | "create:glass_fluid_pipe" => Some(Type::Pipe),
        _ => None,
    }
}

fn block_of(state: &str) -> &str {
    state.split('[').next().unwrap_or(state)
}

fn props_of(state: &str) -> Vec<(&str, &str)> {
    state
        .split_once('[')
        .map(|(_, p)| p.trim_end_matches(']'))
        .unwrap_or("")
        .split(',')
        .filter_map(|kv| kv.split_once('='))
        .collect()
}

/// `FluidPropagator.getStraightPipeAxis` for a fluid pipe's state string: the axis of a pipe open
/// at exactly both ends of one axis.
fn straight_pipe_axis(state: &str) -> Option<Axis> {
    let props = props_of(state);
    if let Some((_, a)) = props.iter().find(|(k, _)| *k == "axis") {
        return Axis::parse(a);
    }
    let open = |d: Dir| props.iter().any(|(k, v)| *k == d.name() && *v == "true");
    let mut found = None;
    let mut connections = 0;
    for axis in Axis::ALL {
        let (a, b) = (open(Dir::of(axis, false)), open(Dir::of(axis, true)));
        connections += usize::from(a) + usize::from(b);
        if a && b {
            if found.is_some() {
                return None;
            }
            found = Some(axis);
        }
    }
    found.filter(|_| connections == 2)
}

/// The target block's axis (`getSuitableBracket(BlockState, Direction)`).
fn target_axis(state: &str, kind: Type) -> Option<Axis> {
    match kind {
        Type::Pipe => straight_pipe_axis(state),
        _ => props_of(state).iter().find(|(k, _)| *k == "axis").and_then(|(_, a)| Axis::parse(a)),
    }
}

/// `BracketBlock.getSuitableBracket`: the bracket's state on that face, if the block's axis
/// crosses it.
fn suitable(bracket: &str, target: Option<Axis>, face: Dir, kind: Type) -> Option<String> {
    let axis = face.axis();
    let target = target?;
    if target == axis {
        return None;
    }
    let along_first = if axis != Axis::Z { target == Axis::Z } else { target == Axis::Y };
    Some(format!(
        "{bracket}[axis_along_first={},facing={},type={}]",
        !along_first,
        face.name(),
        kind.name()
    ))
}

/// The bracket a block entity holds, as a state string (`Name[props]`).
fn read(nbt: &Compound) -> Option<String> {
    let Some(Tag::Compound(c)) = nbt.get(&BRACKET.into()) else { return None };
    let Some(Tag::String(name)) = c.get(&"Name".into()) else { return None };
    let name = name.to_string_lossy().to_string();
    if !is_bracket(&name) {
        return None;
    }
    let mut props: Vec<(String, String)> = match c.get(&"Properties".into()) {
        Some(Tag::Compound(p)) => p
            .iter()
            .filter_map(|(k, v)| match v {
                Tag::String(s) => Some((k.to_string_lossy().to_string(), s.to_string_lossy().to_string())),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    props.sort();
    let inner: Vec<String> = props.iter().map(|(k, v)| format!("{k}={v}")).collect();
    Some(format!("{name}[{}]", inner.join(",")))
}

/// `NbtUtils.writeBlockState`.
fn write(state: &str) -> Tag {
    let mut c = Compound::new();
    c.insert("Name".into(), Tag::String(block_of(state).into()));
    let mut p = Compound::new();
    for (k, v) in props_of(state) {
        p.insert(k.into(), Tag::String(v.into()));
    }
    c.insert("Properties".into(), Tag::Compound(p));
    Tag::Compound(c)
}

/// Whether the block entity at `pos` holds a bracket (`isBracketPresent`).
pub fn has_bracket(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    host.block_entity(level, pos)
        .and_then(|e| e.data(host))
        .is_some_and(|nbt| read(&nbt).is_some())
}

/// The brackets' `SoundType`s (place, break): scaffolding and netherite block.
fn sound(bracket: &str) -> (&'static str, &'static str) {
    if bracket.starts_with("create:metal_bracket") {
        ("minecraft:block.netherite_block.place", "minecraft:block.netherite_block.break")
    } else {
        ("minecraft:block.scaffolding.place", "minecraft:block.scaffolding.break")
    }
}

fn item_of(host: &dyn Host, bracket: &str) -> Option<ItemStack> {
    crate::processing::items::stack_of(host, block_of(bracket), 1)
}

fn sync(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    crate::features::shared().kinetics.sync(level.dimension_id(), pos);
    let _ = host;
}

/// `BracketBlockItem.useOn` (both sides: a client answers as the server will, so it never places
/// the bracket as a block).
pub fn use_item_on_block(host: HostSide, event: &mut mod_api::UseItemOnBlockEvent<'_>) -> Flow {
    if event.phase != mod_api::UsePhase::ItemAfterBlock {
        return Flow::Continue;
    }
    let click = event.click;
    let h: &dyn Host = match &host {
        HostSide::Server(h) => &**h,
        HostSide::Client(h) => &**h,
    };
    let Some(stack) = click.stack.filter(|s| s.count() > 0) else { return Flow::Continue };
    let item = stack.item().id(h);
    if !is_bracket(&item) {
        return Flow::Continue;
    }
    let Some(level) = h.level(click.dimension.key().id()) else { return Flow::Continue };
    let state = level.block_state(h, click.pos).and_then(|s| h.block_state_string(s)).unwrap_or_default();
    let Some(kind) = bracket_type(block_of(&state)) else {
        *event.cancellation_result = InteractionResult::Fail;
        return Flow::Cancel;
    };
    *event.cancellation_result = InteractionResult::Success;
    let HostSide::Server(host) = host else { return Flow::Cancel };
    let face = Dir::from_offset(click.hit.face).unwrap_or(Dir::Up);
    let target = target_axis(&state, kind);
    let suitable_state = suitable(&item, target, face, kind).or_else(|| {
        let player = host.player(click.player)?;
        let [yaw, pitch] = player.entity().rotation(&*host)?;
        suitable(&item, target, Dir::nearest_looking(yaw, pitch).opposite(), kind)
    });
    let Some(new) = suitable_state else { return Flow::Cancel };
    let pos = click.pos;
    let Some(entity) = host.block_entity(level, pos) else { return Flow::Cancel };
    let old = entity.data(&*host).as_ref().and_then(read);
    if old.as_deref() == Some(new.as_str()) {
        return Flow::Cancel;
    }
    let at = pos.map(|v| f64::from(v) + 0.5);
    let _ = level.play_sound(host, sound(&new).0, at, SoundSource::Blocks, 0.75, 1.0);
    // `applyBracket`.
    let mut data = Compound::new();
    data.insert(BRACKET.into(), write(&new));
    let _ = entity.merge_data(host, data);
    sync(host, level, pos);
    // `updateNeighbourShapes`: pipes beside it look again (a bracketed pipe joins only along its axis).
    if kind == Type::Pipe {
        refresh_pipes_around(host, level, pos);
    }
    if let Some(player) = host.player(click.player)
        && !player.is_creative(&*host).unwrap_or(false)
    {
        let _ = mod_api::LivingRef::new(player.entity()).set_hand_item(host, click.hand, stack.clone().shrink(1));
        if let Some(back) = old.as_deref().and_then(|b| item_of(&*host, b)) {
            let _ = player.give_stack(host, back);
        }
    }
    Flow::Cancel
}

fn refresh_pipes_around(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    for d in Dir::ALL {
        let n = d.normal();
        crate::fluids::pipes::refresh_pipe(host, level, [pos[0] + n[0], pos[1] + n[1], pos[2] + n[2]]);
    }
}

/// `BracketedBlockEntityBehaviour.removeBracket`: takes the bracket off the block entity at `pos`
/// (with its break sound) and gives back its item.
fn remove(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<ItemStack> {
    let entity = host.block_entity(level, pos)?;
    let mut nbt = entity.data(&*host)?;
    let bracket = read(&nbt)?;
    nbt.remove(&BRACKET.into());
    let _ = entity.replace_data(host, nbt);
    let at = pos.map(|v| f64::from(v) + 0.5);
    // `levelEvent(2001)`: the break sound (`SoundType` volume 1 and pitch 1 → (1+1)/2, 0.8).
    let _ = level.play_sound(host, sound(&bracket).1, at, SoundSource::Blocks, 1.0, 0.8);
    sync(host, level, pos);
    item_of(&*host, &bracket)
}

/// `IWrenchableWithBracket.onWrenched`: a wrench takes the bracket off first (to the player's
/// inventory unless creative); a fluid pipe then looks at its neighbours again.
pub fn wrench(host: &mut dyn ServerHost, click: &mod_api::BlockClick<'_>) -> Option<InteractionResult> {
    if crate::wrench::sneaking(&*host, click.player_entity_id) {
        return None;
    }
    let level = host.level(click.dimension.key().id())?;
    let state = level.block_state(&*host, click.pos).and_then(|s| host.block_state_string(s))?;
    bracket_type(block_of(&state))?;
    if !has_bracket(&*host, level, click.pos) {
        return None;
    }
    let stack = remove(host, level, click.pos)?;
    let player = host.player(click.player)?;
    if !player.is_creative(&*host).unwrap_or(false) {
        let _ = player.give_stack(host, stack);
    }
    if block_of(&state) == "create:fluid_pipe" {
        crate::fluids::pipes::refresh_pipe(host, level, click.pos);
    }
    if bracket_type(block_of(&state)) == Some(Type::Pipe) {
        refresh_pipes_around(host, level, click.pos);
    }
    Some(InteractionResult::Success)
}

/// Brackets of blocks removed since the last level tick (`onRemove` pops them).
static REMOVED: std::sync::Mutex<Vec<([i32; 3], String)>> = std::sync::Mutex::new(Vec::new());

/// `AbstractSimpleShaftBlock.onRemove` / `FluidPipeBlock.onRemove`: called from the shafts' and
/// pipes' `pre_remove_side_effects` with the removed block entity's data.
pub fn removed(pos: [i32; 3], nbt: &Compound) {
    if let Some(b) = read(nbt) {
        REMOVED.lock().unwrap().push((pos, b));
    }
}

/// Pops the brackets of removed blocks (`Block.popResource`).
pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef) {
    let mine: Vec<_> = {
        let mut all = REMOVED.lock().unwrap();
        let (mine, rest): (Vec<_>, Vec<_>) = all.drain(..).partition(|(p, _)| level.is_loaded(&*host, *p));
        *all = rest;
        mine
    };
    for (p, b) in mine {
        if let Some(stack) = item_of(&*host, &b) {
            let _ = level.pop_resource(host, p, stack);
        }
    }
}

/// `BracketedKineticBlockModel` / `PipeAttachmentModel`: the bracket's model drawn with the block.
pub fn draw(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    let Some(bracket) = read(&event.entity.nbt) else { return };
    let Some(key) = host.block_key(block_of(&bracket)) else { return };
    let props = props_of(&bracket);
    event.draw.block(key, &props);
}

/// Whether a pipe at `pos` keeps its shape (`FluidPipeBlock.updateBlockState` returns the state
/// as is while a bracket holds it).
pub fn pipe_frozen(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    has_bracket(host, level, pos)
}

/// `FluidPipeBlock.canConnectTo` for a pipe neighbour: a bracketed pipe only joins along its
/// straight axis.
pub fn pipe_joins(host: &dyn Host, level: LevelRef, npos: [i32; 3], axis: Axis) -> bool {
    if !has_bracket(host, level, npos) {
        return true;
    }
    let state = level.block_state(host, npos).and_then(|s| host.block_state_string(s)).unwrap_or_default();
    straight_pipe_axis(&state) == Some(axis)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bracket_hangs_across_the_shaft() {
        // A shaft along x clicked on its top: a floor bracket along x (Create's `!alongFirst`
        // with alongFirst = target == Z for a y face).
        assert_eq!(
            suitable("create:wooden_bracket", Some(Axis::X), Dir::Up, Type::Shaft).as_deref(),
            Some("create:wooden_bracket[axis_along_first=true,facing=up,type=shaft]")
        );
        // A z shaft clicked on its top: along_first = false.
        assert_eq!(
            suitable("create:metal_bracket", Some(Axis::Z), Dir::Down, Type::Cog).as_deref(),
            Some("create:metal_bracket[axis_along_first=false,facing=down,type=cog]")
        );
        // A face on the shaft's own axis takes none.
        assert_eq!(suitable("create:wooden_bracket", Some(Axis::Y), Dir::Up, Type::Shaft), None);
    }

    #[test]
    fn straight_pipes_have_an_axis() {
        assert_eq!(
            straight_pipe_axis("create:fluid_pipe[down=false,east=true,north=false,south=false,up=false,waterlogged=false,west=true]"),
            Some(Axis::X)
        );
        assert_eq!(
            straight_pipe_axis("create:fluid_pipe[down=false,east=true,north=true,south=false,up=false,waterlogged=false,west=true]"),
            None
        );
    }
}
