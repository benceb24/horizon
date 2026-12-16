//! Chutes (`ChuteBlockEntity`): one stack moves through each at `getItemMotion` a tick,
//! `(clamp((push + pull) / 64, -20, 20) - 4 when not pushed up) / 20`: down at gravity's 4 chutes
//! a second, faster with fans pulling from above, up when fans below push harder than gravity.
//!
//! An encased fan above blowing down gives its speed as `Pull`; one below blowing up as `Push`.
//! Pull adds up along the chute downwards (from every input chute), push spreads upwards (split
//! between a chute's input chutes). Create propagates both when chutes or fans change; the port
//! relaxes them one tick at a time from the neighbours' saved values (`updatePull`,
//! `updatePush`), which settles to the same numbers.
//!
//! Down: below half way the stack must have somewhere to go: an inventory below
//! (`insertItemStacked`), the chute it feeds (the one below, or for a diagonal chute the one below
//! and back from its facing, entered at 0.51), or the open air (dropped out 12/16 under the centre
//! at -0.25 a tick); else it waits at the middle. Up (`handleUpwardOutput`): an inventory above an
//! open chute, the input chute moving up fastest, or out of the open top at twice its speed.
//!
//! An empty chute takes up to 16 of the first item from an inventory it moves away from
//! (`handleInput`), an item falling into its top, and when moving up, items lying within its
//! `BottomAirFlowDistance` below (`findEntities`, every 5 ticks).
//!
//! Smart chutes filter what they take (see `input`). Shapes (`updateChuteState`) follow from the
//! chute's own tick. Moving up, an empty chute takes the stack at the middle of a belt below it (`extractFromBelt`).
//! Not ported: air particles.

use mod_api::{Compound, Direction, HostTransaction, ItemStack, LevelRef, ModContainer, ServerHost, Tag};

use crate::kinetics::geometry::Dir;
use crate::kinetics::world::{f32_tag, get_f32, get_i32, SPEED};

use super::inventory;

pub const SLOTS: usize = 1;
pub const POSITION: &str = "ItemPosition";
pub const PULL: &str = "Pull";
pub const PUSH: &str = "Push";
pub const BOTTOM: &str = "BottomAirFlowDistance";
/// Port: `entitySearchCooldown` and `airCurrentUpdateCooldown`.
const SEARCH: &str = "HorizonSearch";
/// `getItemMotion` with no fan: `-gravity / 20`.
pub const MOTION: f32 = -4.0 / 20.0;
/// `getExtractionAmount` for a plain chute, in `UPTO` mode.
const EXTRACT: u32 = 16;

/// Everything inserts into the one slot (`ChuteItemHandler`); nothing takes out of it.
pub fn container() -> ModContainer {
    ModContainer {
        slots: SLOTS,
        faces: std::array::from_fn(|_| vec![0]),
        inputs: vec![0],
        outputs: vec![],
        menu: None,
    }
}

fn id_at(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> Option<String> {
    level.block(host, pos).map(|b| b.id(host))
}

pub fn is_chute(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> bool {
    matches!(id_at(host, level, pos).as_deref(), Some("create:chute" | "create:smart_chute"))
}

/// `AbstractChuteBlock.getChuteFacing`: down for a smart chute, the `facing` of a chute.
pub fn facing(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> Option<Dir> {
    match id_at(host, level, pos).as_deref()? {
        "create:smart_chute" => Some(Dir::Down),
        "create:chute" => Some(
            level.block_property(host, pos, "facing").and_then(|f| Dir::parse(&f)).unwrap_or(Dir::Down),
        ),
        _ => None,
    }
}

/// `isOpenChute`: facing down, or a crossing.
fn is_open(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> bool {
    match facing(host, level, pos) {
        Some(Dir::Down) => true,
        Some(_) => level.block_property(host, pos, "shape").as_deref() == Some("intersection"),
        None => false,
    }
}

fn add(p: [i32; 3], d: Dir) -> [i32; 3] {
    let n = d.normal();
    [p[0] + n[0], p[1] + n[1], p[2] + n[2]]
}

fn below(p: [i32; 3]) -> [i32; 3] {
    [p[0], p[1] - 1, p[2]]
}

fn above(p: [i32; 3]) -> [i32; 3] {
    [p[0], p[1] + 1, p[2]]
}

/// `getTargetChute`: the chute this one feeds.
pub fn target(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> Option<[i32; 3]> {
    let f = facing(host, level, pos)?;
    let mut at = below(pos);
    if f != Dir::Down {
        at = add(at, f.opposite());
    }
    is_chute(host, level, at).then_some(at)
}

/// `getInputChutes`: the chutes feeding this one (above, and diagonals above facing towards it).
pub fn inputs(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> Vec<[i32; 3]> {
    let mut out = Vec::new();
    for d in [Dir::Down, Dir::North, Dir::South, Dir::West, Dir::East] {
        // `getInputChute(direction)` with direction = d.opposite().
        let mut at = above(pos);
        if d != Dir::Down {
            at = add(at, d);
        }
        if facing(host, level, at) == Some(d) {
            out.push(at);
        }
    }
    out
}

fn data(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> Option<Compound> {
    host.block_entity(level, pos)?.data(host)
}

/// The fan's speed when an encased fan at `pos` faces `way`.
fn fan(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3], way: Dir) -> Option<f32> {
    if id_at(host, level, pos).as_deref() != Some("create:encased_fan") {
        return None;
    }
    if level.block_property(host, pos, "facing").and_then(|f| Dir::parse(&f)) != Some(way) {
        return None;
    }
    Some(data(host, level, pos).map_or(0.0, |d| get_f32(&d, SPEED)))
}

/// `calculatePull`.
fn pull(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> f32 {
    if let Some(s) = fan(host, level, above(pos), Dir::Down) {
        return s;
    }
    inputs(host, level, pos).iter().filter_map(|p| data(host, level, *p)).map(|d| get_f32(&d, PULL)).sum()
}

/// `calculatePush`: the target's push split among its inputs.
fn push(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> f32 {
    if let Some(s) = fan(host, level, below(pos), Dir::Up) {
        return s;
    }
    let Some(t) = target(host, level, pos) else { return 0.0 };
    let branches = inputs(host, level, t).len().max(1) as f32;
    data(host, level, t).map_or(0.0, |d| get_f32(&d, PUSH)) / branches
}

/// `getItemMotion`.
pub fn item_motion(nbt: &Compound) -> f32 {
    let motion = (get_f32(nbt, PUSH) + get_f32(nbt, PULL)) * 0.015625;
    (motion.clamp(-20.0, 20.0) + if motion <= 0.0 { -4.0 } else { 0.0 }) / 20.0
}

/// `Block.canSupportRigidBlock` near enough: a full collision cube.
fn solid(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> bool {
    let Some(state) = level.block_state(host, pos) else {
        return true;
    };
    level
        .block_shape(host, state, pos, mod_api::BlockShapeKind::Collision)
        .unwrap_or_default()
        .iter()
        .any(|b| b[0] <= 0.0 && b[2] <= 0.0 && b[3] >= 1.0 && b[5] >= 1.0 && b[4] >= 1.0)
}

/// The slot of another chute.
fn chute_slot(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> Option<Option<ItemStack>> {
    let entity = host.block_entity(level, pos)?;
    entity.item_slot(host, 0).ok()
}

/// `canAcceptItem` of another chute: empty, and through a smart chute's filter.
fn chute_accepts(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3], stack: &ItemStack) -> bool {
    if !chute_slot(host, level, pos).is_some_and(|s| s.is_none()) {
        return false;
    }
    if id_at(host, level, pos).as_deref() == Some("create:smart_chute") {
        let nbt = data(host, level, pos).unwrap_or_default();
        if let Some(f) = super::filter::of_nbt(&nbt) {
            return super::filter::test(host, &f, stack);
        }
    }
    true
}

/// `setItem(stack, position)` on another chute.
fn put_in_chute(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], stack: ItemStack, position: f32) -> bool {
    let Some(entity) = host.block_entity(level, pos) else {
        return false;
    };
    let ok = host
        .transaction(|host, tx| entity.set_item_slot(host, tx, 0, Some(stack.clone())).map_err(|_| ()))
        .is_ok();
    if ok {
        let mut data = Compound::new();
        data.insert(POSITION.into(), f32_tag(position));
        let _ = entity.merge_data(host, data);
    }
    ok
}

fn funnel_facing(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> Option<Dir> {
    let id = id_at(host, level, pos)?;
    if !id.ends_with("funnel") || id.contains("belt_funnel") {
        return None;
    }
    level.block_property(host, pos, "facing").and_then(|f| Dir::parse(&f))
}

/// `handleDownwardOutput`: true when the item could go (or went, with `apply`).
fn output_down(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], slot: &mut Option<ItemStack>, apply: bool) -> bool {
    let Some(item) = slot.clone() else {
        return false;
    };
    let Some(dir) = facing(&*host, level, pos) else { return false };
    let under = below(pos);
    // `grabCapability(DOWN)`: not another chute (a smart chute is, unless moving up).
    if !is_chute(&*host, level, under) && inventory::has_items(host, level, under, Some(Direction::Up)) {
        if !apply {
            // `insertItemStacked` simulated: taken as room for at least one (no dry run through
            // the handler); a full inventory keeps the stack waiting at the bottom.
            return true;
        }
        let before = item.count();
        let rest = inventory::insert(host, level, under, Some(Direction::Up), item.clone());
        let moved = rest.as_ref().map_or(before, |r| before - r.count());
        *slot = rest;
        if moved > 0 || dir == Dir::Down {
            return moved > 0;
        }
    }
    if let Some(t) = target(&*host, level, pos) {
        let can = chute_accepts(&*host, level, t, &item);
        if apply && can && put_in_chute(host, level, t, item, if dir == Dir::Down { 1.0 } else { 0.51 }) {
            *slot = None;
        }
        return can;
    }
    if dir != Dir::Down || funnel_facing(&*host, level, under) == Some(Dir::Down) || solid(&*host, level, under) {
        return false;
    }
    if apply {
        let at = [pos[0] as f64 + 0.5, pos[1] as f64 + 0.5 - 12.0 / 16.0, pos[2] as f64 + 0.5];
        let _ = level.spawn_item_with_motion(host, at[0], at[1], at[2], item, [0.0, -0.25, 0.0], 10);
        *slot = None;
    }
    true
}

/// `handleUpwardOutput`.
fn output_up(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    slot: &mut Option<ItemStack>,
    motion: f32,
    apply: bool,
) -> bool {
    let Some(item) = slot.clone() else {
        return false;
    };
    let over = above(pos);
    if is_open(&*host, level, pos)
        && !is_chute(&*host, level, over)
        && inventory::has_items(host, level, over, Some(Direction::Down))
    {
        if !apply {
            return true;
        }
        let before = item.count();
        let rest = inventory::insert(host, level, over, Some(Direction::Down), item);
        let moved = rest.as_ref().map_or(before, |r| before - r.count());
        *slot = rest;
        return moved > 0;
    }
    let ins = inputs(&*host, level, pos);
    let mut best: Option<([i32; 3], f32)> = None;
    for c in &ins {
        if !chute_accepts(&*host, level, *c, &item) {
            continue;
        }
        let m = data(&*host, level, *c).map_or(MOTION, |d| item_motion(&d));
        if m < 0.0 {
            continue;
        }
        if best.is_none_or(|(_, b)| b < m) {
            best = Some((*c, m));
        }
    }
    if let Some((c, _)) = best {
        if apply && put_in_chute(host, level, c, item, 0.0) {
            *slot = None;
        }
        return true;
    }
    let solid_below_face = crate::fluids::pipes::solid_face(&*host, level, over, Direction::Down);
    if funnel_facing(&*host, level, over) == Some(Dir::Up) || solid_below_face || !ins.is_empty() {
        return false;
    }
    if apply {
        let at = [pos[0] as f64 + 0.5, pos[1] as f64 + 1.0, pos[2] as f64 + 0.5];
        let _ = level.spawn_item_with_motion(host, at[0], at[1], at[2], item, [0.0, f64::from(motion * 2.0), 0.0], 10);
        *slot = None;
    }
    true
}

/// Take an item from an inventory on `side` (above when moving down, below when moving up), or
/// one falling into the chute's top.
///
/// A smart chute (`SmartChuteBlockEntity`) takes only what its filter lets through, its filter's
/// amount from an inventory (64 when not set; exactly that many unless "up to"), and nothing
/// while powered.
fn input(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], nbt: &Compound, up: bool) -> Option<(ItemStack, f32)> {
    let smart = id_at(&*host, level, pos).as_deref() == Some("create:smart_chute");
    if smart && level.block_property(&*host, pos, "powered").as_deref() == Some("true") {
        return None;
    }
    let filter = smart.then(|| super::filter::of_nbt(nbt)).flatten();
    let accepts = |host: &dyn mod_api::Host, s: &ItemStack| filter.as_ref().is_none_or(|f| super::filter::test(host, f, s));
    let (from, side, start) = if up {
        (below(pos), Direction::Up, 0.0)
    } else {
        (above(pos), Direction::Down, 1.0)
    };
    // `grabCapability`: a chute is no inventory to another (a smart one below is, moving up).
    let from_chute = is_chute(&*host, level, from)
        && !(up && id_at(&*host, level, from).as_deref() == Some("create:smart_chute"));
    if !from_chute && inventory::has_items(host, level, from, Some(side)) {
        let (amount, exact) = if smart {
            let (n, up_to) = super::filter::amount(nbt);
            (n, !up_to)
        } else {
            (EXTRACT, false)
        };
        if let Some(got) = inventory::extract(host, level, from, Some(side), amount, accepts) {
            if exact && got.count() < amount {
                let _ = inventory::insert(host, level, from, Some(side), got);
            } else {
                return Some((got, start));
            }
        }
    }
    if up {
        return None;
    }
    if is_chute(&*host, level, above(pos)) {
        return None;
    }
    // `ChuteBlock.updateEntityAfterFallOn`: an item falling into the open top.
    let lo = [pos[0] as f64 + 0.1, pos[1] as f64 + 0.5, pos[2] as f64 + 0.1];
    let hi = [lo[0] + 0.8, pos[1] as f64 + 1.2, lo[2] + 0.8];
    for entity in level.entities_in(&*host, lo, hi)? {
        let Some(item) = host.item_entity(entity) else { continue };
        let Some(stack) = item.stack(&*host) else { continue };
        if !accepts(&*host, &stack) {
            continue;
        }
        let _ = entity.discard(host);
        return Some((stack, 1.0));
    }
    None
}

/// `findEntities`: moving up, items lying within the air flow below the chute are pulled in.
fn find_entities(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], nbt: &Compound) -> Option<(ItemStack, f32)> {
    let distance = f64::from(get_f32(nbt, BOTTOM));
    let c = [pos[0] as f64 + 0.5, pos[1] as f64 + 0.5, pos[2] as f64 + 0.5];
    let lo = [c[0] - 0.45, c[1] - distance - 0.5 - 0.45, c[2] - 0.45];
    let hi = [c[0] + 0.45, c[1] - 0.5 + 0.45, c[2] + 0.45];
    let smart = id_at(&*host, level, pos).as_deref() == Some("create:smart_chute");
    let filter = smart.then(|| super::filter::of_nbt(nbt)).flatten();
    for entity in level.entities_in(&*host, lo, hi)? {
        let Some(item) = host.item_entity(entity) else { continue };
        let Some(stack) = item.stack(&*host) else { continue };
        if filter.as_ref().is_some_and(|f| !super::filter::test(&*host, f, &stack)) {
            continue;
        }
        let y = entity.position(&*host).map_or(0.0, |p| p[1] + 0.125) - f64::from(pos[1]);
        let _ = entity.discard(host);
        return Some((stack, y as f32));
    }
    None
}

/// `extractFromBelt`: moving up and empty, a chute takes a stack lying at the middle of the belt
/// part below it (`beltBelow`: the first belt within the air flow, `updateAirFlow`), entered at
/// minus the gap between them. A smart chute takes only what its filter lets through.
fn extract_from_belt(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    nbt: &Compound,
    bottom: f32,
) -> Option<(ItemStack, f32)> {
    let smart = id_at(&*host, level, pos).as_deref() == Some("create:smart_chute");
    let gap = (1..=(bottom + 1.0).floor() as i32)
        .find(|i| id_at(&*host, level, [pos[0], pos[1] - i, pos[2]]).as_deref() == Some("create:belt"))?
        - 1;
    let filter = smart.then(|| super::filter::of_nbt(nbt)).flatten();
    let belt = [pos[0], pos[1] - gap - 1, pos[2]];
    let stack = super::belt::take_centered(host, level, belt, 0.5, |h, s| {
        filter.as_ref().is_none_or(|f| super::filter::test(h, f, s))
    })?;
    Some((stack, -(gap as f32)))
}

/// `updateAirFlow`'s pull distance below an upward chute: by `pull - push` (3 blocks from 128
/// rpm), none over another chute, cut short by the first solid block (`AirCurrent.getFlowLimit`).
fn bottom_distance(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3], nbt: &Compound) -> f32 {
    if item_motion(nbt) <= 0.0 {
        return get_f32(nbt, BOTTOM);
    }
    let speed = get_f32(nbt, PULL) - get_f32(nbt, PUSH);
    let mut max = if speed >= 128.0 {
        3.0
    } else if speed >= 64.0 {
        2.0
    } else if speed >= 32.0 {
        1.0
    } else {
        speed / 32.0
    };
    if is_chute(host, level, below(pos)) {
        max = 0.0;
    }
    if max <= 0.0 {
        return 0.0f32.max(max);
    }
    let mut limit = max;
    for i in 1..=(max.ceil() as i32) {
        let p = [pos[0], pos[1] - i, pos[2]];
        if solid(host, level, p) {
            limit = limit.min((i - 1) as f32);
            break;
        }
    }
    limit.max(0.0)
}

/// `updateChuteState`: a chute's shape (and a diagonal one with nothing to feed back to down).
fn chute_state(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> Option<(Dir, String)> {
    if id_at(host, level, pos).as_deref() != Some("create:chute") {
        return None;
    }
    let f = facing(host, level, pos)?;
    let mut shape = level.block_property(host, pos, "shape").unwrap_or_else(|| "normal".into());
    if f != Dir::Down && !is_chute(host, level, add(below(pos), f.opposite())) {
        return Some((Dir::Down, "normal".into()));
    }
    let over = above(pos);
    let conn = |d: Dir| {
        let at = add(over, d);
        id_at(host, level, at).as_deref() == Some("create:chute") && facing(host, level, at) == Some(d)
    };
    let c = [Dir::North, Dir::South, Dir::West, Dir::East].map(conn);
    let n = c.iter().filter(|v| **v).count();
    if f == Dir::Down {
        if n == 0 {
            if shape == "intersection" {
                shape = "normal".into();
            }
        } else {
            shape = "intersection".into();
        }
        return Some((f, shape));
    }
    let own = match f {
        Dir::North => c[0],
        Dir::South => c[1],
        Dir::West => c[2],
        _ => c[3],
    };
    let above_down = facing(host, level, over) == Some(Dir::Down);
    let funnel_down = funnel_facing(host, level, over) == Some(Dir::Down);
    shape = if n == 0 || (c[0] && c[1]) || (c[2] && c[3]) {
        "intersection".into()
    } else if n == 1 && own && !above_down && !funnel_down {
        if shape == "encased" { "encased".into() } else { "normal".into() }
    } else {
        "intersection".into()
    };
    Some((f, shape))
}

fn set_state(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], f: Dir, shape: &str) {
    let Some(state) = level.block_state(&*host, pos) else { return };
    let Some(full) = host.block_state_string(state) else { return };
    let Some((name, props)) = full.split_once('[') else { return };
    let props: Vec<String> = props
        .trim_end_matches(']')
        .split(',')
        .map(|kv| match kv.split_once('=') {
            Some(("facing", _)) => format!("facing={}", f.name()),
            Some(("shape", _)) => format!("shape={shape}"),
            _ => kv.to_owned(),
        })
        .collect();
    let Some(new) = host.block_state_id(&format!("{name}[{}]", props.join(","))) else { return };
    if new != state {
        let _ = level.set_block(host, pos, new, mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS);
    }
}

/// `ChuteItem.place` on a chute's side: a diagonal chute one block up and out, or the chute
/// already there turned to feed back down into it. Some when the click was taken.
pub fn place_diagonal(host: &mut dyn ServerHost, level: LevelRef, clicked: [i32; 3], face: Dir) -> Option<bool> {
    if !is_chute(&*host, level, clicked) || face.axis() == crate::kinetics::geometry::Axis::Y {
        return None;
    }
    let correct = above(add(clicked, face));
    let replaceable = level
        .block_state(&*host, correct)
        .is_some_and(|s| host.block_state_string(s).is_some_and(|n| n.starts_with("minecraft:air") || n.starts_with("minecraft:cave_air")));
    if replaceable {
        let state = host.block_state_id(&format!("create:chute[facing={},shape=normal,waterlogged=false]", face.name()))?;
        let _ = level.set_block(host, correct, state, mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS);
        if let Some((f, shape)) = chute_state(&*host, level, correct) {
            set_state(host, level, correct, f, &shape);
        }
        return Some(true);
    }
    if id_at(&*host, level, correct).as_deref() == Some("create:chute") && facing(&*host, level, correct) == Some(Dir::Down) {
        set_state(host, level, correct, face, "normal");
        if let Some((f, shape)) = chute_state(&*host, level, correct) {
            set_state(host, level, correct, f, &shape);
        }
        return Some(true);
    }
    Some(false)
}

/// One server tick of a chute; true when its block entity changed.
pub fn tick(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], slots: &mut [Option<ItemStack>], nbt: &mut Compound) -> bool {
    if slots.len() < SLOTS {
        return false;
    }
    let before = nbt.clone();
    let before_slot = slots[0].clone();
    // Shape and fans.
    if let Some((f, shape)) = chute_state(&*host, level, pos)
        && (facing(&*host, level, pos) != Some(f)
            || level.block_property(&*host, pos, "shape").as_deref() != Some(shape.as_str()))
    {
        set_state(host, level, pos, f, &shape);
    }
    let (p, q) = (pull(&*host, level, pos), push(&*host, level, pos));
    nbt.insert(PULL.into(), f32_tag(p));
    nbt.insert(PUSH.into(), f32_tag(q));
    let motion = item_motion(nbt);
    let bottom = bottom_distance(&*host, level, pos, nbt);
    nbt.insert(BOTTOM.into(), f32_tag(bottom));
    let search = get_i32(nbt, SEARCH);

    if slots[0].is_none() {
        let mut got = None;
        if motion < 0.0 {
            got = input(host, level, pos, nbt, false);
        } else if motion > 0.0 {
            got = input(host, level, pos, nbt, true);
            if got.is_none() {
                if search <= 0 {
                    nbt.insert(SEARCH.into(), Tag::Int(5));
                    if bottom > 0.0 || slots[0].is_none() {
                        got = find_entities(host, level, pos, nbt);
                    }
                } else {
                    nbt.insert(SEARCH.into(), Tag::Int(search - 1));
                }
            }
            if got.is_none() {
                got = extract_from_belt(host, level, pos, nbt, bottom);
            }
        }
        if let Some((stack, at)) = got {
            slots[0] = Some(stack);
            nbt.insert(POSITION.into(), f32_tag(at));
        }
        return *nbt != before || slots[0] != before_slot;
    }
    let position = match nbt.get(&POSITION.into()) {
        Some(Tag::Float(_)) => get_f32(nbt, POSITION),
        // Put in by a hopper or funnel (`setItem(stack)`): the end it moves away from.
        _ => {
            if motion < 0.0 { 1.0 } else { 0.0 }
        }
    };
    let mut next = position + motion;
    if motion < 0.0 && next < 0.5 {
        if !output_down(host, level, pos, &mut slots[0], false) {
            next = 0.5;
        } else if next < 0.0 {
            if slots[0].is_some() {
                output_down(host, level, pos, &mut slots[0], true);
            }
            next = if slots[0].is_some() { position } else { 0.0 };
        }
    } else if motion > 0.0 && next > 0.5 {
        if !output_up(host, level, pos, &mut slots[0], motion, false) {
            next = 0.5;
        } else if next > 1.0 {
            if slots[0].is_some() {
                output_up(host, level, pos, &mut slots[0], motion, true);
            }
            next = if slots[0].is_some() { position } else { 1.0 };
        }
    }
    if slots[0].is_none() {
        nbt.remove(&POSITION.into());
    } else {
        nbt.insert(POSITION.into(), f32_tag(next));
    }
    true
}

/// `ChuteItemHandler`: one slot that takes a stack only while empty (`canAcceptItem`, a smart
/// chute's filter too), put in at the end it moves away from (`setItem(stack)`); taking from it
/// leaves the rest where it is. The block container alone would stack a hopper's items in it.
pub struct ChuteItems {
    pub level: LevelRef,
    pub pos: [i32; 3],
}

impl mod_api::ResourceHandler<mod_api::ItemResource> for ChuteItems {
    fn size(&self, _host: &mut dyn ServerHost) -> usize {
        1
    }
    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<mod_api::ItemResource> {
        if index != 0 {
            return None;
        }
        chute_slot(&*host, self.level, self.pos)?.map(|s| mod_api::ItemResource::of(&s))
    }
    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        if index != 0 {
            return 0;
        }
        chute_slot(&*host, self.level, self.pos).flatten().map_or(0, |s| s.count())
    }
    fn capacity(&self, host: &mut dyn ServerHost, _index: usize, resource: &mod_api::ItemResource) -> u32 {
        host.max_stack_size(resource.item()).unwrap_or(64)
    }
    fn insert(
        &self,
        host: &mut dyn ServerHost,
        _tx: &mod_api::Transaction,
        index: usize,
        resource: &mod_api::ItemResource,
        amount: u32,
    ) -> u32 {
        let went = amount.min(self.capacity(host, index, resource));
        let Some(stack) = resource.to_stack(went) else {
            return 0;
        };
        if index != 0 || went == 0 || !chute_accepts(&*host, self.level, self.pos, &stack) {
            return 0;
        }
        let motion = data(&*host, self.level, self.pos).map_or(MOTION, |d| item_motion(&d));
        let at = if motion < 0.0 { 1.0 } else { 0.0 };
        if put_in_chute(host, self.level, self.pos, stack, at) { went } else { 0 }
    }
    fn extract(
        &self,
        host: &mut dyn ServerHost,
        tx: &mod_api::Transaction,
        index: usize,
        resource: &mod_api::ItemResource,
        amount: u32,
    ) -> u32 {
        let Some(Some(mut held)) = (index == 0).then(|| chute_slot(&*host, self.level, self.pos)).flatten() else {
            return 0;
        };
        if !resource.matches(&held) {
            return 0;
        }
        let took = amount.min(held.count());
        let rest = (took < held.count()).then(|| {
            let _ = held.set_count(held.count() - took);
            held
        });
        let Some(entity) = host.block_entity(self.level, self.pos) else {
            return 0;
        };
        if entity.set_item_slot(host, tx, 0, rest).is_ok() { took } else { 0 }
    }
}
