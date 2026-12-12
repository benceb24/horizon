//! The extendo grip (`ExtendoGripItem`): held in either hand it adds 3 blocks of reach, held in
//! both 5 (`single_range_attribute_modifier`, `double_range_attribute_modifier`); breaking,
//! placing and hitting with it costs durability or a worn backtank's air.
//!
//! Create adds the modifier to `block_interaction_range` only and picks entities on the client
//! with that range (`dontMissEntitiesWhenYouHaveHighReachDistance`), telling the server with
//! `ExtendoGripInteractionPacket`. Horizon has no client pick hook, so the same modifier also goes
//! on `entity_interaction_range`: the entity reach a player gets is the one Create gives.

use mod_api::{
    AttributeModifier, AttributeOperation, EntityRef, EquipmentSlot, Hand, Host, Identifier, LevelRef, LivingRef,
    ModifierLifetime, ServerHost,
};

use super::backtank;

/// `CEquipment.maxExtendoGripActions`.
pub const MAX_USES: i32 = 1000;
const SINGLE: &str = "create:single_range_attribute_modifier";
const DOUBLE: &str = "create:double_range_attribute_modifier";
const ATTRIBUTES: [&str; 2] = ["minecraft:block_interaction_range", "minecraft:entity_interaction_range"];

fn holds(host: &dyn Host, living: LivingRef, hand: Hand) -> bool {
    living.hand_item(host, hand).is_some_and(|s| s.item().id(host) == super::EXTENDO_GRIP)
}

/// `isHoldingExtendoGrip`.
pub fn is_holding(host: &dyn Host, entity: EntityRef) -> bool {
    let living = LivingRef::new(entity);
    holds(host, living, Hand::Main) || holds(host, living, Hand::Off)
}

fn has(host: &dyn Host, living: LivingRef, attribute: &str, id: &str) -> bool {
    living
        .attribute_modifiers(host, attribute)
        .is_some_and(|m| m.iter().any(|m| m.id.to_string() == id))
}

fn set(host: &mut dyn ServerHost, living: LivingRef, id: &str, amount: f64, on: bool) {
    let Ok(ident) = Identifier::parse(id) else { return };
    for attribute in ATTRIBUTES {
        let present = has(&*host, living, attribute, id);
        if on && !present {
            let modifier = AttributeModifier::new(ident.clone(), amount, AttributeOperation::AddValue);
            let _ = living.add_attribute_modifier(host, attribute, modifier, ModifierLifetime::Transient);
        } else if !on && present {
            let _ = living.remove_attribute_modifier(host, attribute, &ident);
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
        set(host, living, SINGLE, 3.0, single);
        set(host, living, DOUBLE, 5.0, dual);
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
