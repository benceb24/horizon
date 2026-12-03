//! Chutes (`ChuteBlockEntity`), straight down: one stack falls through each at gravity's 4
//! chutes a second (`getItemMotion` without fans: -4/20 a tick), from position 1 (top) to 0.
//! Below half way it must have somewhere to go: an inventory below (`insertItemStacked`), the
//! chute below once that one is empty, or the open air (dropped out 12/16 under the centre at
//! -0.25 a tick); else it waits at the middle. An empty chute takes up to 16 of the first item from
//! an inventory above (`handleInputFromAbove`) or an item falling into its top.
//!
//! Smart chutes filter what they take (see `input`). Not ported: diagonal chutes, fans pushing
//! items up.

use mod_api::{
    Compound, Direction, HostTransaction, ItemStack, LevelRef, ModContainer, ServerHost, Tag,
};

use crate::kinetics::world::{f32_tag, get_f32};

use super::inventory;

pub const SLOTS: usize = 1;
pub const POSITION: &str = "ItemPosition";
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
    matches!(
        id_at(host, level, pos).as_deref(),
        Some("create:chute" | "create:smart_chute")
    )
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
fn chute_slot(
    host: &dyn mod_api::Host,
    level: LevelRef,
    pos: [i32; 3],
) -> Option<Option<ItemStack>> {
    let entity = host.block_entity(level, pos)?;
    entity.item_slot(host, 0).ok()
}

fn put_in_chute(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    stack: ItemStack,
) -> bool {
    let Some(entity) = host.block_entity(level, pos) else {
        return false;
    };
    let ok = host
        .transaction(|host, tx| {
            entity
                .set_item_slot(host, tx, 0, Some(stack.clone()))
                .map_err(|_| ())
        })
        .is_ok();
    if ok {
        let mut data = Compound::new();
        data.insert(POSITION.into(), f32_tag(1.0));
        let _ = entity.merge_data(host, data);
    }
    ok
}

/// `handleDownwardOutput`: true when the item could go (or went, with `apply`).
fn output(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    slot: &mut Option<ItemStack>,
    apply: bool,
) -> bool {
    let Some(item) = slot.clone() else {
        return false;
    };
    let below = [pos[0], pos[1] - 1, pos[2]];
    if is_chute(&*host, level, below) {
        let free = chute_slot(&*host, level, below).is_some_and(|s| s.is_none());
        if free && apply && put_in_chute(host, level, below, item) {
            *slot = None;
        }
        return free;
    }
    if inventory::has_items(host, level, below, Some(Direction::Up)) {
        if !apply {
            // `insertItemStacked` simulated: room for at least one.
            return true;
        }
        let before = item.count();
        let rest = inventory::insert(host, level, below, Some(Direction::Up), item);
        let moved = rest.as_ref().map_or(before, |r| before - r.count());
        *slot = rest;
        return moved > 0;
    }
    if solid(&*host, level, below) {
        return false;
    }
    if apply {
        let at = [
            pos[0] as f64 + 0.5,
            pos[1] as f64 + 0.5 - 12.0 / 16.0,
            pos[2] as f64 + 0.5,
        ];
        let _ =
            level.spawn_item_with_motion(host, at[0], at[1], at[2], item, [0.0, -0.25, 0.0], 10);
        *slot = None;
    }
    true
}

/// Take an item: from an inventory above, or one falling into the chute's top.
///
/// A smart chute (`SmartChuteBlockEntity`) takes only what its filter lets through, its filter's
/// amount from an inventory (64 when not set; exactly that many unless "up to"), and nothing
/// while powered.
fn input(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    nbt: &Compound,
) -> Option<ItemStack> {
    let above = [pos[0], pos[1] + 1, pos[2]];
    if is_chute(&*host, level, above) {
        return None;
    }
    let smart = id_at(&*host, level, pos).as_deref() == Some("create:smart_chute");
    if smart && level.block_property(&*host, pos, "powered").as_deref() == Some("true") {
        return None;
    }
    let filter = smart.then(|| super::filter::of_nbt(nbt)).flatten();
    let accepts = |host: &dyn mod_api::Host, s: &ItemStack| {
        filter.as_ref().is_none_or(|f| super::filter::test(host, f, s))
    };
    if inventory::has_items(host, level, above, Some(Direction::Down)) {
        let (amount, exact) = if smart {
            let (n, up_to) = super::filter::amount(nbt);
            (n, !up_to)
        } else {
            (EXTRACT, false)
        };
        let got = inventory::extract(host, level, above, Some(Direction::Down), amount, accepts)?;
        if exact && got.count() < amount {
            let _ = inventory::insert(host, level, above, Some(Direction::Down), got);
            return None;
        }
        return Some(got);
    }
    // `ChuteBlock.updateEntityAfterFallOn`: an item falling into the open top.
    let lo = [
        pos[0] as f64 + 0.1,
        pos[1] as f64 + 0.5,
        pos[2] as f64 + 0.1,
    ];
    let hi = [lo[0] + 0.8, pos[1] as f64 + 1.2, lo[2] + 0.8];
    for entity in level.entities_in(&*host, lo, hi)? {
        let Some(item) = host.item_entity(entity) else {
            continue;
        };
        let Some(stack) = item.stack(&*host) else {
            continue;
        };
        if !accepts(&*host, &stack) {
            continue;
        }
        let _ = entity.discard(host);
        return Some(stack);
    }
    None
}

/// One server tick of a chute; true when its block entity changed.
pub fn tick(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    slots: &mut [Option<ItemStack>],
    nbt: &mut Compound,
) -> bool {
    if slots.len() < SLOTS {
        return false;
    }
    if slots[0].is_none() {
        if let Some(stack) = input(host, level, pos, nbt) {
            slots[0] = Some(stack);
            nbt.insert(POSITION.into(), f32_tag(1.0));
            return true;
        }
        return false;
    }
    let position = match nbt.get(&POSITION.into()) {
        Some(Tag::Float(_)) => get_f32(nbt, POSITION),
        // Put in by a hopper or funnel: it starts at the top.
        _ => 1.0,
    };
    let mut next = position + MOTION;
    if next < 0.5 {
        if !output(host, level, pos, &mut slots[0], false) {
            next = 0.5;
        } else if next < 0.0 {
            output(host, level, pos, &mut slots[0], true);
            next = if slots[0].is_some() { position } else { 0.0 };
        }
    }
    if slots[0].is_none() {
        nbt.remove(&POSITION.into());
        return true;
    }
    nbt.insert(POSITION.into(), f32_tag(next));
    true
}
