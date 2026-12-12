//! The copper and netherite backtanks (`BacktankBlock`, `BacktankBlockEntity`, `BacktankItem`,
//! `BacktankUtil`) and the diving helmet's breathing (`DivingHelmetItem.breatheUnderwater`).
//!
//! A backtank's air is the `create:backtank_air` component on the item and `Air` in the block
//! entity (with `Timer` and `CapacityEnchantment`, Create's keys). Placed on a turning shaft it
//! fills; worn, it feeds a diving helmet's breathing and pays for potato cannon shots and extendo
//! grip actions instead of their durability.

use mod_api::{
    BlockEntitySubmitEvent, BlockEntityTickEvent, ClientHost, Compound, EntityRef, EquipmentSlot, Host, ItemStack,
    LevelRef, LivingRef, PlayerRef, ServerHost, Tag, TerrainModelOptions, Text,
};

use crate::fx::{self, sounds};
use crate::kinetics::geometry::{Axis, Dir};
use crate::kinetics::kinds::{Desc, Look};
use crate::kinetics::world::{SPEED, get_f32, get_i32};
use crate::render::{degrees_per_tick, rotation_offset};

/// `AllDataComponents.BACKTANK_AIR`.
pub const AIR_COMPONENT: &str = "create:backtank_air";
/// `CEquipment.airInBacktank` and `enchantedBacktankCapacity`.
pub const AIR_IN_BACKTANK: i32 = 900;
pub const CAPACITY_PER_LEVEL: i32 = 300;
/// `BacktankItem.BAR_COLOR`.
pub const BAR_COLOR: u32 = 0xEFEFEF;
/// Block entity keys (`BacktankBlockEntity.write`).
pub const AIR: &str = "Air";
pub const TIMER: &str = "Timer";
pub const CAPACITY: &str = "CapacityEnchantment";

/// The items in `#create:pressurized_air_sources`.
pub const BACKTANKS: [&str; 2] = ["create:copper_backtank", "create:netherite_backtank"];
pub const HELMETS: &[&str] = &["create:copper_diving_helmet", "create:netherite_diving_helmet"];

pub fn is_backtank(id: &str) -> bool {
    BACKTANKS.contains(&id)
}

/// `BacktankUtil.maxAir(enchantLevel)`.
pub fn max_air_for(capacity: i32) -> i32 {
    AIR_IN_BACKTANK + CAPACITY_PER_LEVEL * capacity
}

/// The level of an enchantment on a stack (`minecraft:enchantments`).
pub fn enchant_level(stack: &ItemStack, id: &str) -> i32 {
    let Some(Tag::Compound(e)) = stack.components().and_then(|c| c.as_nbt().get(&"minecraft:enchantments".into()).cloned())
    else {
        return 0;
    };
    let levels = match e.get(&"levels".into()) {
        Some(Tag::Compound(l)) => l.clone(),
        _ => e,
    };
    match levels.get(&id.into()) {
        Some(Tag::Int(v)) => *v,
        _ => 0,
    }
}

/// `BacktankUtil.maxAir(stack)`.
pub fn max_air(stack: &ItemStack) -> i32 {
    max_air_for(enchant_level(stack, "create:capacity"))
}

/// The raw `create:backtank_air` value (`BacktankItem.getRemainingAir`).
pub fn remaining_air(stack: &ItemStack) -> i32 {
    match stack.components().and_then(|c| c.as_nbt().get(&AIR_COMPONENT.into()).cloned()) {
        Some(Tag::Int(v)) => v,
        _ => 0,
    }
}

/// `BacktankUtil.getAir`.
pub fn air(stack: &ItemStack) -> i32 {
    remaining_air(stack).min(max_air(stack))
}

pub fn with_air(stack: &ItemStack, air: i32) -> ItemStack {
    let mut out = stack.clone();
    let mut patch = Compound::new();
    patch.insert(AIR_COMPONENT.into(), Tag::Int(air));
    let _ = out.apply_components(&patch);
    out
}

/// The armour slots and the inventory numbers `player_set_inventory_slot` takes for them.
const ARMOUR: [(EquipmentSlot, u32); 4] =
    [(EquipmentSlot::Feet, 36), (EquipmentSlot::Legs, 37), (EquipmentSlot::Chest, 38), (EquipmentSlot::Head, 39)];

/// `BacktankUtil.getAllWithAir`: worn backtanks with air, least air first.
pub fn all_with_air(host: &dyn Host, living: LivingRef) -> Vec<(EquipmentSlot, ItemStack)> {
    let mut all: Vec<(EquipmentSlot, ItemStack)> = ARMOUR
        .iter()
        .filter_map(|(slot, _)| living.equipment(host, *slot).map(|s| (*slot, s)))
        .filter(|(_, s)| is_backtank(&s.item().id(host)) && air(s) > 0)
        .collect();
    all.sort_by_key(|(_, s)| air(s));
    all
}

/// The player behind an entity, if it is one.
pub fn player_of(host: &mut dyn ServerHost, entity: EntityRef) -> Option<PlayerRef> {
    let kind = entity.kind(&*host)?.id(&*host);
    if kind != "minecraft:player" {
        return None;
    }
    let uuid = entity.uuid(host)?;
    host.player(uuid)
}

/// Writes a worn stack back in place (no equip sound), as Create's `ItemStack.set` does.
fn write_worn(host: &mut dyn ServerHost, living: LivingRef, slot: EquipmentSlot, stack: ItemStack) {
    if let Some(player) = player_of(host, living.entity())
        && let Some((_, n)) = ARMOUR.iter().find(|(s, _)| *s == slot)
    {
        let _ = player.update_inventory_slot(host, *n, stack);
    } else {
        let _ = living.set_equipment(host, slot, Some(stack));
    }
}

/// `BacktankUtil.consumeAir`.
pub fn consume_air(host: &mut dyn ServerHost, living: LivingRef, slot: EquipmentSlot, stack: &ItemStack, amount: i32) {
    let max = max_air(stack);
    let old = air(stack);
    let new = (old - amount).max(0);
    write_worn(host, living, slot, with_air(stack, new.min(max)));
    if let Some(player) = player_of(host, living.entity()) {
        warn(host, player, old as f32, new as f32, max as f32 / 10.0);
        warn(host, player, old as f32, new as f32, 1.0);
    }
}

/// `BacktankUtil.sendWarning`: a low or depleted warning when the air passes a threshold.
/// Create shows it as a subtitle; Horizon has no title call for mods, so it goes on the action bar.
fn warn(host: &mut dyn ServerHost, player: PlayerRef, air: f32, new: f32, threshold: f32) {
    if new > threshold || air <= threshold {
        return;
    }
    let depleted = threshold == 1.0;
    let key = if depleted { "create.backtank.depleted" } else { "create.backtank.low" };
    let entity = player.entity();
    if let (Some(level), Some(at)) = (entity.level(&*host), entity.position(&*host)) {
        fx::play(host, level, sounds::DENY, at, 1.0, 1.25);
        fx::play(host, level, sounds::STEAM, at, 0.5, 0.5);
    }
    let colour = if depleted { 0xFF5555 } else { 0xFFAA00 };
    let line = Text::literal("⚠ ")
        .with_style(styled(colour))
        .append(Text::translate(key, Vec::new()).with_style(styled(0xAAAAAA)));
    let _ = player.action_bar(host, line);
}

fn styled(rgb: u32) -> mod_api::text::TextStyle {
    let mut style = mod_api::text::TextStyle::default();
    style.color = Some(format!("#{rgb:06X}"));
    style
}

/// `BacktankUtil.canAbsorbDamage`: a worn backtank pays for one use of a tool that gives
/// `uses` free uses per full tank, or the tool takes the damage.
pub fn can_absorb_damage(host: &mut dyn ServerHost, player: PlayerRef, uses: i32) -> bool {
    if uses == 0 || player.is_creative(&*host).unwrap_or(false) {
        return true;
    }
    let living = LivingRef::new(player.entity());
    let all = all_with_air(&*host, living);
    let Some((slot, stack)) = all.first() else { return false };
    let cost = (AIR_IN_BACKTANK / uses).max(1);
    consume_air(host, living, *slot, stack, cost);
    true
}

/// `BacktankUtil.getBarWidth` / `getBarColor` for a tool, on the client: the worn backtanks'
/// bar while any has air, else the tool's own damage bar (None leaves vanilla's).
pub fn tool_bar(host: &dyn ClientHost, stack: &ItemStack) -> Option<Option<(i32, u32)>> {
    let player = host.local_player()?;
    let all = all_with_air(host, LivingRef::new(player.entity()));
    if all.is_empty() {
        return None;
    }
    let widths: Vec<i32> = all.iter().map(|(_, s)| backtank_bar_width(s)).collect();
    let width = (widths.iter().sum::<i32>() as f32 / widths.len() as f32).round() as i32;
    let _ = stack;
    Some(Some((width, BAR_COLOR)))
}

/// `BacktankItem.getBarWidth`.
pub fn backtank_bar_width(stack: &ItemStack) -> i32 {
    (13.0 * (remaining_air(stack) as f32 / max_air(stack) as f32).clamp(0.0, 1.0)).round() as i32
}

// The block.

/// `BacktankBlock`: a horizontal kinetic block turning on Y with a shaft only on top
/// (`hasShaftTowards(UP)`), stress impact 4 (`BuilderTransformers.backtank`).
pub fn describe(_prop: &dyn Fn(&str) -> Option<String>) -> Option<Desc> {
    Some(Desc { look: Look::None, impact: 4.0, ..Desc::new(Axis::Y, Dir::Up.bit()) })
}

/// `BacktankBlockEntity.tick` on the server: fills while turning and dry.
pub fn tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
    let nbt = &mut event.entity.nbt;
    let speed = get_f32(nbt, SPEED);
    let waterlogged = host
        .level(host.dimension())
        .and_then(|l| l.block_property(&*host, event.pos, "waterlogged"))
        .is_some_and(|v| v == "true");
    if speed == 0.0 || waterlogged {
        *event.reply = mod_api::BlockEntityTickReply::Unchanged;
        return;
    }
    let timer = get_i32(nbt, TIMER);
    if timer > 0 {
        nbt.insert(TIMER.into(), Tag::Int(timer - 1));
        return;
    }
    let max = max_air_for(get_i32(nbt, CAPACITY));
    let air = get_i32(nbt, AIR);
    if air == max {
        *event.reply = mod_api::BlockEntityTickReply::Unchanged;
        return;
    }
    let abs = speed.abs();
    let increment = ((abs as i32 - 100) / 20).clamp(1, 5);
    let air = (air + increment).min(max);
    nbt.insert(AIR.into(), Tag::Int(air));
    nbt.insert(TIMER.into(), Tag::Int(((128.0 - abs / 5.0) as i32 - 108).clamp(0, 20)));
    if air == max {
        let dim = host.dimension().to_owned();
        crate::features::shared().kinetics.sync(&dim, event.pos);
        if let Some(level) = host.level(&dim) {
            // `playFilledEffect` (Create plays it on the client when the full tank arrives).
            fx::play_at_block(host, level, sounds::CONFIRM, event.pos, 0.4, 1.0);
            if let Some(spit) = fx::options("minecraft:spit") {
                let c = event.pos.map(|v| f64::from(v) + 0.5);
                let _ = level.send_particles(host, &spit, None, c, [0.15, 0.05, 0.15], 0.1, 12);
            }
        }
    }
}

/// `BacktankRenderer`: the shaft input turning on Y and the cogs on the back turning at a
/// quarter of the speed about the block's east-west axis.
pub fn draw(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    let id = host.block_state_string(event.state).unwrap_or_default();
    let netherite = id.starts_with("create:netherite_backtank");
    let facing = crate::redstone::state::prop(host, event.state, "facing").and_then(|f| Dir::parse(&f)).unwrap_or(Dir::North);
    let speed = get_f32(&event.entity.nbt, SPEED);
    let models = &crate::features::shared().models;
    let (shaft, cogs) = if netherite {
        ("netherite_backtank_shaft", "netherite_backtank_cogs")
    } else {
        ("copper_backtank_shaft", "copper_backtank_cogs")
    };
    let draw = &mut *event.draw;
    let centre = [0.5, 0.5, 0.5];
    if let Some(model) = models.get(shaft, Dir::North) {
        let desc = Desc::new(Axis::Y, Dir::Up.bit());
        draw.spin([0.0, 1.0, 0.0], centre, degrees_per_tick(speed), rotation_offset(&desc, Axis::Y, event.pos));
        let _ = draw.terrain_model(model, TerrainModelOptions::default());
        draw.still();
    }
    if let Some(model) = models.get(cogs, Dir::North) {
        // `AngleHelper.horizontalAngle`: south 0, west 90, north 180, east 270.
        let angle = match facing {
            Dir::South => 0.0,
            Dir::West => 90.0,
            Dir::East => 270.0,
            _ => 180.0,
        };
        let turn = (draw.animation_time() as f32 * speed / 4.0) % 360.0;
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], 180.0 + angle, centre);
        draw.rotate_about([1.0, 0.0, 0.0], turn, [0.5, 0.40625, 0.6875]);
        let _ = draw.terrain_model(model, TerrainModelOptions::default());
        draw.pop();
    }
}

/// `BacktankBlock.setPlacedBy`: the placed block takes the item's air, capacity and name.
pub fn placed(host: &mut dyn ServerHost, event: &mod_api::OnBlockPlacedByEvent<'_>) {
    let Some(level) = host.level(host.dimension()) else { return };
    let Some(be) = host.block_entity(level, event.pos) else { return };
    let mut data = Compound::new();
    data.insert(AIR.into(), Tag::Int(remaining_air(event.stack)));
    data.insert(CAPACITY.into(), Tag::Int(enchant_level(event.stack, "create:capacity")));
    if let Some(c) = event.stack.components() {
        let mut patch = c.as_nbt().clone();
        patch.remove(&AIR_COMPONENT.into());
        data.insert("Components".into(), Tag::Compound(patch));
    }
    let _ = be.merge_data(host, data);
    let dim = host.dimension().to_owned();
    crate::features::shared().kinetics.sync(&dim, event.pos);
}

/// The item a backtank block gives back (`getCloneItemStack`): its own components and its air.
pub fn item_of(host: &dyn Host, level: LevelRef, pos: [i32; 3], block_id: &str) -> Option<ItemStack> {
    let key = host.item_key(&mod_api::Identifier::parse(block_id).ok()?)?;
    let stack = ItemStack::new(key, 1)?;
    let data = crate::kinetics::world::block_data(host, level, pos).unwrap_or_default();
    Some(stack_from_data(&stack, &data))
}

/// `stack` with a backtank block entity's components and air.
pub fn stack_from_data(stack: &ItemStack, data: &Compound) -> ItemStack {
    let mut stack = stack.clone();
    if let Some(Tag::Compound(patch)) = data.get(&"Components".into()) {
        let _ = stack.apply_components(patch);
    }
    with_air(&stack, get_i32(data, AIR))
}

/// `BacktankBlock.useItemOn`: an empty-chested player who isn't sneaking or holding a block
/// puts the backtank on.
pub fn can_pick_up(host: &dyn Host, player: EntityRef, main_hand: Option<&ItemStack>) -> bool {
    let living = LivingRef::new(player);
    if player.is_shift_key_down(host) == Some(true) {
        return false;
    }
    if main_hand.is_some_and(|s| host.item_block(s.item()).is_some()) {
        return false;
    }
    living.equipment(host, EquipmentSlot::Chest).is_none()
}

pub fn pick_up(host: &mut dyn ServerHost, click: &mod_api::BlockClick<'_>, block_id: &str) -> bool {
    let Some(player) = host.player(click.player) else { return false };
    let entity = player.entity();
    let main = LivingRef::new(entity).hand_item(&*host, mod_api::Hand::Main);
    if !can_pick_up(&*host, entity, main.as_ref()) || player.is_fake(&*host).unwrap_or(false) {
        return false;
    }
    let Some(level) = host.level(click.dimension.key().id()) else { return false };
    let Some(stack) = item_of(&*host, level, click.pos, block_id) else { return false };
    let at = click.pos.map(|v| f64::from(v) + 0.5);
    let _ = level.play_sound(host, "minecraft:entity.item.pickup", at, mod_api::SoundSource::Players, 0.75, 1.0);
    let _ = LivingRef::new(entity).set_equipment(host, EquipmentSlot::Chest, Some(stack));
    let _ = level.destroy_block(host, click.pos, false, None, false);
    true
}

// Breathing.

fn eye_in_water(host: &dyn Host, entity: EntityRef) -> bool {
    entity.eye_fluid(host).flatten().is_some_and(|f| f.contains("water"))
}

/// `DivingHelmetItem.breatheUnderwater` for each player in the level (the server's part: air
/// spent once a second, breath kept full under water).
pub fn breathe(host: &mut dyn ServerHost, level: LevelRef) {
    let Some(players) = level.online_players(&*host) else { return };
    let time = level.game_time(&*host).unwrap_or(0);
    for player in players {
        let entity = player.entity();
        let living = LivingRef::new(entity);
        let Some(helmet) = living.equipment(&*host, EquipmentSlot::Head) else { continue };
        let helmet_id = helmet.item().id(&*host);
        if !HELMETS.contains(&helmet_id.as_str()) {
            continue;
        }
        let lava = entity.is_in_lava(&*host).unwrap_or(false);
        let helmet_fire_resistant = helmet_id.contains("netherite");
        if !helmet_fire_resistant && lava {
            continue;
        }
        let can_breathe = !eye_in_water(&*host, entity);
        if can_breathe && !lava {
            continue;
        }
        let tanks = all_with_air(&*host, living);
        let Some((slot, first)) = tanks.first().cloned() else { continue };
        if lava && !tanks.iter().any(|(_, s)| s.item().id(&*host).contains("netherite")) {
            continue;
        }
        if time % 20 == 0 {
            consume_air(host, living, slot, &first, 1);
        }
        if !lava
            && let Some(max) = entity.max_air_supply(&*host)
        {
            let _ = entity.set_air_supply(host, max);
        }
    }
}

/// `DivingHelmetItem`'s client part: the air the local player's tanks hold while the helmet
/// is breathing for them (`VisualBacktankAir`), with the first backtank, for the HUD.
pub fn visual_air(host: &dyn ClientHost) -> Option<(i32, ItemStack)> {
    let player = host.local_player()?;
    let entity = player.entity();
    let living = LivingRef::new(entity);
    let helmet = living.equipment(host, EquipmentSlot::Head)?;
    let helmet_id = helmet.item().id(host);
    if !HELMETS.contains(&helmet_id.as_str()) {
        return None;
    }
    let lava = entity.is_in_lava(host).unwrap_or(false);
    if !helmet_id.contains("netherite") && lava {
        return None;
    }
    if !eye_in_water(host, entity) && !lava {
        return None;
    }
    let tanks = all_with_air(host, living);
    let first = tanks.first()?.1.clone();
    if lava && !tanks.iter().any(|(_, s)| s.item().id(host).contains("netherite")) {
        return None;
    }
    Some((tanks.iter().map(|(_, s)| air(s)).sum(), first))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capacity_adds_three_hundred_a_level() {
        assert_eq!(max_air_for(0), 900);
        assert_eq!(max_air_for(3), 1800);
    }
}
