//! The item hatch (`ItemHatchBlock`, `ItemHatchBlockEntity`, `HatchFilterSlot`,
//! `ItemHatchHandler`): placed on the side of a container, a click puts the held stack in; a
//! sneaking click puts in everything outside the hotbar. Its filter slot (a value box on top)
//! limits what goes in. It opens for 10 ticks when something went in.
//!
//! Block entity data: `Filter` (`FilteringBehaviour`, as every filter slot), and the port's
//! `HorizonCloseAt` (the game time it closes again, so a reload doesn't leave it open).

use mod_api::{Host, InteractionResult, LevelRef, ServerHost, Tag, Text};

use crate::kinetics::geometry::Dir;
use crate::logistics::value_box;

pub const HATCH: &str = "create:item_hatch";
pub const CLOSE_AT: &str = "HorizonCloseAt";

/// `ItemHatchBlock.useItemOn` on the server: the deposit. `sneaking` deposits the main
/// inventory, else only the selected hotbar slot.
pub fn deposit(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], player: u128, sneaking: bool) -> InteractionResult {
    let Some(facing) = level.block_property(&*host, pos, "facing").and_then(|f| Dir::parse(&f)) else {
        return InteractionResult::Pass;
    };
    let n = facing.normal();
    let target = [pos[0] + n[0], pos[1] + n[1], pos[2] + n[2]];
    if host.block_entity(level, target).is_none() || !crate::logistics::inventory::has_items(host, level, target, None) {
        return InteractionResult::Fail;
    }
    let Some(player) = host.player(player) else { return InteractionResult::Fail };
    let filter = crate::logistics::filter::of(&*host, level, pos);
    let deposit_hand = !sneaking;
    let Some(slots) = player.inventory_slots(&*host) else { return InteractionResult::Fail };
    let selected = player.selected_slot(&*host).unwrap_or(0) as u32;
    if !deposit_hand
        && let Some((_, held)) = slots.iter().find(|(i, _)| *i == selected)
    {
        let id = held.item().id(&*host);
        if id == "create:wrench"
            || crate::processing::recipes::TagCheck::item_in_tag(&crate::processing::items::HostTags(&*host), &id, "c:tools/wrench")
        {
            return InteractionResult::Pass;
        }
    }
    let mut any = false;
    for (i, item) in slots {
        if i >= 36 {
            continue;
        }
        let hotbar = i < 9;
        if hotbar != deposit_hand || (deposit_hand && i != selected) {
            continue;
        }
        let id = item.item().id(&*host);
        let fits = !id.ends_with("shulker_box") || super::package::is_package(&*host, &item);
        if !fits || filter.as_ref().is_some_and(|f| !crate::logistics::filter::test(&*host, f, &item)) {
            continue;
        }
        let before = item.count();
        let rest = crate::logistics::inventory::insert(host, level, target, None, item);
        if rest.as_ref().map_or(0, |r| r.count()) != before {
            any = true;
            let _ = player.set_inventory_slot(host, i, rest);
        }
    }
    if !any {
        return InteractionResult::Success;
    }
    crate::fx::play_at_block(host, level, crate::fx::sounds::ITEM_HATCH, pos, 1.0, 1.0);
    crate::kinetics::world::set_property(host, level, pos, "open", "true");
    if let Some(e) = host.block_entity(level, pos) {
        let mut c = mod_api::Compound::new();
        c.insert(CLOSE_AT.into(), Tag::Long(level.game_time(&*host).unwrap_or(0) + 10));
        let _ = e.merge_data(host, c);
    }
    let key = if deposit_hand { "create.item_hatch.deposit_item" } else { "create.item_hatch.deposit_inventory" };
    let _ = player.action_bar(host, Text::translate(key, Vec::new()));
    InteractionResult::Success
}

/// The block entity's tick: true when the hatch is due to close (`tick` of its scheduled tick).
pub fn due(host: &dyn Host, level: LevelRef, pos: [i32; 3], nbt: &mod_api::Compound) -> bool {
    let Some(Tag::Long(at)) = nbt.get(&CLOSE_AT.into()) else { return false };
    level.game_time(host).is_some_and(|now| now >= *at)
        && level.block_property(host, pos, "open").as_deref() == Some("true")
}

/// `HatchFilterSlot.getLocalOffset`: on the sloped top, turned with the hatch.
pub fn filter_slot(host: &dyn Host, level: LevelRef, pos: [i32; 3], which: u8, _side: Dir) -> value_box::Offset {
    if which != 0 {
        return None;
    }
    let facing = level.block_property(host, pos, "facing").and_then(|f| Dir::parse(&f)).unwrap_or(Dir::North);
    let (x, y, z) = (8.0 / 16.0, 5.15 / 16.0, 9.5 / 16.0);
    // `AngleHelper.horizontalAngle`, then `VecHelper.rotateCentered` about Y.
    let angle: f64 = match facing {
        Dir::South => 0.0,
        // `toYRot`, negated on the X axis.
        Dir::West => -90.0,
        Dir::North => 180.0,
        Dir::East => 90.0,
        _ => 0.0,
    };
    let (s, c) = angle.to_radians().sin_cos();
    let (dx, dz) = (x - 0.5, z - 0.5);
    Some([0.5 + dx * c + dz * s, y, 0.5 - dx * s + dz * c])
}

pub fn filter_board(host: &dyn Host, found: value_box::Found, nbt: Option<&mod_api::Compound>) -> value_box::Board {
    value_box::board(host, "create:brass_funnel", found, nbt)
}

/// `FilteringRenderer` with `HatchFilterSlot`: the filter item on the sloped top, turned with the
/// hatch and tipped back 45 degrees, at the slot's scale (`0.5 * 0.965`), then as
/// `ValueBoxRenderer.renderItemIntoValueBox` (a flat item half size and pushed in).
pub fn draw(host: &dyn mod_api::ClientHost, pos: [i32; 3], nbt: &mod_api::Compound, draw: &mut dyn mod_api::BlockEntityDrawContext) {
    let Some(level) = host.level(host.dimension()) else { return };
    let Some(filter) = crate::logistics::filter::of_nbt(nbt) else { return };
    let Some(stack) = mod_api::ItemStack::from_nbt(host, &filter) else { return };
    let Some(offset) = filter_slot(host, level, pos, 0, Dir::Up) else { return };
    let facing = level.block_property(host, pos, "facing").and_then(|f| Dir::parse(&f)).unwrap_or(Dir::North);
    let angle: f32 = match facing {
        Dir::West => -90.0,
        Dir::North => 180.0,
        Dir::East => 90.0,
        _ => 0.0,
    };
    crate::render_logistics::front_light(host, pos, Dir::Up, draw);
    draw.push();
    draw.translate([offset[0] as f32, offset[1] as f32, offset[2] as f32]);
    draw.rotate_about([0.0, 1.0, 0.0], angle, [0.0; 3]);
    draw.rotate_about([1.0, 0.0, 0.0], -45.0, [0.0; 3]);
    let slot = 0.5 * 0.965;
    draw.scale([slot, slot, slot]);
    let block_item = host.block_key(&stack.item().id(host)).is_some();
    let s = if block_item { 1.0 } else { 0.5 } + 1.0 / 64.0;
    draw.scale([s, s, s]);
    if !block_item {
        draw.translate([0.0, 0.0, -0.15]);
    }
    draw.item(&stack, mod_api::ItemDisplayContext::Fixed, None, 0);
    draw.pop();
}
