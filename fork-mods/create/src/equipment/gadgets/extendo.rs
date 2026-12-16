//! The extendo grip (`ExtendoGripItem`): held in either hand it adds 3 blocks of reach, held in
//! both 5 (`single_range_attribute_modifier`, `double_range_attribute_modifier`); breaking,
//! placing and hitting with it costs durability or a worn backtank's air.
//!
//! Create adds the modifier to `block_interaction_range` only and picks entities on the client
//! with that range (`dontMissEntitiesWhenYouHaveHighReachDistance`), telling the server with
//! `ExtendoGripInteractionPacket`. Horizon has no client pick hook, so a modifier goes on
//! `entity_interaction_range` instead, sized so that the entity reach is the one Create gives:
//! Create picks entities out to the block range (less 0.5 in survival), so 4.5 + 3 - 0.5 = 7 in
//! survival (entity range 3, +4) and 5 + 3 = 8 in creative (entity range 5, +3), and 9 and 10
//! with two grips (+6, +5). One edge differs: Create tries the long pick only when the crosshair
//! isn't on a block, while an entity in front of a nearer block wins here, as in vanilla's pick.

use mod_api::{
    AttributeModifier, AttributeOperation, EntityRef, EquipmentSlot, Hand, Host, Identifier, LevelRef, LivingRef,
    ModifierLifetime, ServerHost,
};

use super::backtank;

/// `CEquipment.maxExtendoGripActions`.
pub const MAX_USES: i32 = 1000;
const SINGLE: &str = "create:single_range_attribute_modifier";
const DOUBLE: &str = "create:double_range_attribute_modifier";
const BLOCK: &str = "minecraft:block_interaction_range";
const ENTITY: &str = "minecraft:entity_interaction_range";

/// The (block, entity) modifier amounts for one grip or two, in survival or creative.
pub fn amounts(dual: bool, creative: bool) -> (f64, f64) {
    match (dual, creative) {
        (false, false) => (3.0, 4.0),
        (false, true) => (3.0, 3.0),
        (true, false) => (5.0, 6.0),
        (true, true) => (5.0, 5.0),
    }
}

fn holds(host: &dyn Host, living: LivingRef, hand: Hand) -> bool {
    living.hand_item(host, hand).is_some_and(|s| s.item().id(host) == super::EXTENDO_GRIP)
}

/// `isHoldingExtendoGrip`.
pub fn is_holding(host: &dyn Host, entity: EntityRef) -> bool {
    let living = LivingRef::new(entity);
    holds(host, living, Hand::Main) || holds(host, living, Hand::Off)
}

/// The amount of modifier `id` on `attribute`, if present.
fn present(host: &dyn Host, living: LivingRef, attribute: &str, id: &str) -> Option<f64> {
    living
        .attribute_modifiers(host, attribute)?
        .iter()
        .find(|m| m.id.to_string() == id)
        .map(|m| m.amount)
}

/// Puts modifier `id` with these (block, entity) amounts on, or takes it off (`None`). A modifier
/// of another amount (the player changed game mode) is replaced.
fn set(host: &mut dyn ServerHost, living: LivingRef, id: &str, amounts: Option<(f64, f64)>) {
    let Ok(ident) = Identifier::parse(id) else { return };
    for (attribute, amount) in [(BLOCK, amounts.map(|a| a.0)), (ENTITY, amounts.map(|a| a.1))] {
        let have = present(&*host, living, attribute, id);
        if have.is_some() && have != amount {
            let _ = living.remove_attribute_modifier(host, attribute, &ident);
        }
        if let Some(amount) = amount
            && have != Some(amount)
        {
            let modifier = AttributeModifier::new(ident.clone(), amount, AttributeOperation::AddValue);
            let _ = living.add_attribute_modifier(host, attribute, modifier, ModifierLifetime::Transient);
        }
    }
}

/// `holdingExtendoGripIncreasesRange`, each tick for each player in the level.
pub fn tick(host: &mut dyn ServerHost, level: LevelRef) {
    let Some(players) = level.online_players(&*host) else { return };
    for player in players {
        let living = LivingRef::new(player.entity());
        let main = holds(&*host, living, Hand::Main);
        let off = holds(&*host, living, Hand::Off);
        let dual = main && off;
        let single = main ^ off;
        let creative = player.is_creative(&*host).unwrap_or(false);
        set(host, living, SINGLE, single.then(|| amounts(false, creative)));
        set(host, living, DOUBLE, dual.then(|| amounts(true, creative)));
    }
}

/// `findAndDamageExtendoGrip`: the grip in the main hand, else the off hand, pays for an action.
pub fn damage(host: &mut dyn ServerHost, entity: EntityRef) {
    let Some(player) = backtank::player_of(host, entity) else { return };
    let living = LivingRef::new(entity);
    let slot = if holds(&*host, living, Hand::Main) {
        EquipmentSlot::MainHand
    } else if holds(&*host, living, Hand::Off) {
        EquipmentSlot::OffHand
    } else {
        return;
    };
    if !backtank::can_absorb_damage(host, player, MAX_USES) {
        let _ = living.hurt_and_break(host, slot, 1);
    }
}
