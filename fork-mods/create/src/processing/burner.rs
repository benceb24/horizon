//! The blaze burner (`BlazeBurnerBlock`, `BlazeBurnerBlockEntity`).
//!
//! The block entity keeps Create's `fuelLevel` (none, normal, special) and `burnTimeRemaining`;
//! the heat the basin and the fan read is the block state `blaze` (`HEAT_LEVEL`), which the tick
//! keeps in step (`updateBlockState`): smouldering without fuel, kindled while burning normal fuel
//! (fading under 1.25% of the 10000-tick capacity), seething on special fuel, which falls back to
//! normal fuel for 5000 ticks when it runs out.

use mod_api::{
    Compound, HostTransaction, InteractionResult, ItemPlace, ItemResource, ServerHost, Tag,
};

use crate::kinetics::world::get_i32;

use super::items::{self, HostTags};
use super::recipes::TagCheck;

pub const FUEL_LEVEL: &str = "fuelLevel";
pub const BURN_TIME: &str = "burnTimeRemaining";
const MAX_HEAT_CAPACITY: i32 = 10_000;
const INSERTION_THRESHOLD: i32 = 500;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Fuel {
    None = 0,
    Normal = 1,
    Special = 2,
}

impl Fuel {
    fn of(i: i32) -> Fuel {
        match i {
            1 => Fuel::Normal,
            2 => Fuel::Special,
            _ => Fuel::None,
        }
    }
}

/// `BlazeBurnerBlock.HeatLevel`, as the block state names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum HeatLevel {
    None,
    Smouldering,
    Fading,
    Kindled,
    Seething,
}

impl HeatLevel {
    pub fn name(self) -> &'static str {
        match self {
            HeatLevel::None => "none",
            HeatLevel::Smouldering => "smouldering",
            HeatLevel::Fading => "fading",
            HeatLevel::Kindled => "kindled",
            HeatLevel::Seething => "seething",
        }
    }

    pub fn parse(s: &str) -> HeatLevel {
        match s {
            "smouldering" => HeatLevel::Smouldering,
            "fading" => HeatLevel::Fading,
            "kindled" => HeatLevel::Kindled,
            "seething" => HeatLevel::Seething,
            _ => HeatLevel::None,
        }
    }
}

/// `getHeatLevel`.
pub fn heat_level(fuel: Fuel, burn: i32) -> HeatLevel {
    match fuel {
        Fuel::Special => HeatLevel::Seething,
        Fuel::Normal => {
            if (burn as f64) / (MAX_HEAT_CAPACITY as f64) < 0.0125 {
                HeatLevel::Fading
            } else {
                HeatLevel::Kindled
            }
        }
        Fuel::None => HeatLevel::Smouldering,
    }
}

/// One server tick (`tick`): the fuel burns down. Returns the heat level the block state should
/// show; `nbt` is changed in place.
pub fn tick(nbt: &mut Compound) -> HeatLevel {
    let mut fuel = Fuel::of(get_i32(nbt, FUEL_LEVEL));
    let mut burn = get_i32(nbt, BURN_TIME);
    if burn > 0 {
        burn -= 1;
    }
    if burn <= 0 {
        if fuel == Fuel::Special {
            fuel = Fuel::Normal;
            burn = MAX_HEAT_CAPACITY / 2;
        } else {
            fuel = Fuel::None;
        }
    }
    nbt.insert(FUEL_LEVEL.into(), Tag::Int(fuel as i32));
    nbt.insert(BURN_TIME.into(), Tag::Int(burn));
    heat_level(fuel, burn)
}

/// The fuel an item gives (`tryUpdateFuel`): Create's superheated fuel data map (the blaze cake,
/// 3200 ticks), else the item's furnace burn time, else Create's regular fuel tag (1600).
pub fn fuel_of(id: &str, tags: &dyn TagCheck) -> Option<(Fuel, i32)> {
    if id == "create:blaze_cake" {
        return Some((Fuel::Special, 3200));
    }
    if tags.item_in_tag(id, "create:blaze_burner_fuel/special") {
        return Some((Fuel::Special, 3200));
    }
    if let Some(t) = furnace_burn_time(id, tags) {
        return Some((Fuel::Normal, t));
    }
    if tags.item_in_tag(id, "create:blaze_burner_fuel/regular") {
        return Some((Fuel::Normal, 1600));
    }
    None
}

/// Vanilla's furnace fuels (`FuelValues.vanillaBurnTimes`).
fn furnace_burn_time(id: &str, tags: &dyn TagCheck) -> Option<i32> {
    let by_id = match id {
        "minecraft:lava_bucket" => Some(20000),
        "minecraft:coal_block" => Some(16000),
        "minecraft:blaze_rod" => Some(2400),
        "minecraft:coal" | "minecraft:charcoal" => Some(1600),
        "minecraft:dried_kelp_block" => Some(4001),
        "minecraft:bamboo_mosaic" | "minecraft:bamboo_mosaic_stairs" => Some(300),
        "minecraft:bamboo_mosaic_slab" => Some(150),
        "minecraft:crafting_table"
        | "minecraft:cartography_table"
        | "minecraft:fletching_table"
        | "minecraft:smithing_table"
        | "minecraft:loom"
        | "minecraft:bookshelf"
        | "minecraft:chiseled_bookshelf"
        | "minecraft:lectern"
        | "minecraft:composter"
        | "minecraft:chest"
        | "minecraft:trapped_chest"
        | "minecraft:barrel"
        | "minecraft:daylight_detector"
        | "minecraft:jukebox"
        | "minecraft:note_block"
        | "minecraft:ladder"
        | "minecraft:bow"
        | "minecraft:fishing_rod" => Some(300),
        "minecraft:crossbow" => Some(300),
        "minecraft:stick" | "minecraft:bowl" | "minecraft:dead_bush" => Some(100),
        "minecraft:bamboo" | "minecraft:scaffolding" => Some(50),
        "minecraft:wooden_sword"
        | "minecraft:wooden_shovel"
        | "minecraft:wooden_pickaxe"
        | "minecraft:wooden_axe"
        | "minecraft:wooden_hoe" => Some(200),
        "minecraft:azalea" | "minecraft:flowering_azalea" | "minecraft:mangrove_roots" => Some(100),
        _ => None,
    };
    if by_id.is_some() {
        return by_id;
    }
    const TAGS: [(&str, i32); 15] = [
        ("minecraft:logs", 300),
        ("minecraft:planks", 300),
        ("minecraft:bamboo_blocks", 300),
        ("minecraft:wooden_stairs", 300),
        ("minecraft:wooden_slabs", 150),
        ("minecraft:wooden_trapdoors", 300),
        ("minecraft:wooden_pressure_plates", 300),
        ("minecraft:wooden_fences", 300),
        ("minecraft:fence_gates", 300),
        ("minecraft:wooden_doors", 200),
        ("minecraft:wooden_buttons", 100),
        ("minecraft:saplings", 100),
        ("minecraft:wool", 100),
        ("minecraft:wool_carpets", 67),
        ("minecraft:boats", 1200),
    ];
    TAGS.iter()
        .find(|(tag, _)| tags.item_in_tag(id, tag))
        .map(|(_, t)| *t)
}

/// `tryUpdateFuel` with a player's hand (`forceOverflow`): the new burn time, None when the
/// burner takes nothing.
pub fn take_fuel(current: (Fuel, i32), new: (Fuel, i32)) -> Option<(Fuel, i32)> {
    let (active, remaining) = current;
    let (fuel, mut burn) = new;
    if fuel < active {
        return None;
    }
    if fuel == active {
        if remaining <= INSERTION_THRESHOLD {
            burn += remaining;
        } else if fuel == Fuel::Normal {
            if remaining < MAX_HEAT_CAPACITY {
                burn = (remaining + burn).min(MAX_HEAT_CAPACITY);
            } else {
                burn = remaining;
            }
        } else {
            return None;
        }
    }
    Some((fuel, burn))
}

/// A right-click on a burner with fuel (`BlazeBurnerBlock.useItemOn`, `tryInsert`).
pub fn on_use(
    host: &mut dyn ServerHost,
    click: &mod_api::BlockClick<'_>,
) -> Option<InteractionResult> {
    let stack = click.stack?;
    let player = host.players().acting_player()?;
    let level = player.level(&*host)?;
    let heat = level
        .block_property(&*host, click.pos, "blaze")
        .map(|b| HeatLevel::parse(&b))
        .unwrap_or(HeatLevel::None);
    let id = items::item_id(&*host, stack);
    if heat == HeatLevel::None {
        // Flint and steel lights an empty burner: a lit burner (`LIT_BLAZE_BURNER`), the
        // flint and steel worn by one outside creative.
        if id != "minecraft:flint_and_steel" {
            return None;
        }
        let at = click.pos.map(|c| c as f64 + 0.5);
        let seed = level.game_time(&*host).unwrap_or(0) as u64;
        let pitch = 0.8 + 0.4 * super::items::Rng::new(seed).next_f32();
        level.play_sound(host, "minecraft:item.flintandsteel.use", at, mod_api::SoundSource::Blocks, 1.0, pitch);
        if !player.is_creative(&*host).unwrap_or(false) {
            super::application::use_up(host, click.player, click.hand, stack);
        }
        let state = host.block_state_id("create:lit_blaze_burner")?;
        let flags = mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS;
        let _ = level.set_block(host, click.pos, state, flags);
        return Some(InteractionResult::Success);
    }
    let new = fuel_of(&id, &HostTags(&*host))?;
    let entity = host.block_entity(level, click.pos)?;
    let data = entity.data(&*host).unwrap_or_default();
    let current = (
        Fuel::of(get_i32(&data, FUEL_LEVEL)),
        get_i32(&data, BURN_TIME),
    );
    let Some((fuel, burn)) = take_fuel(current, new) else {
        return Some(InteractionResult::Pass);
    };
    let creative = player.is_creative(&*host).unwrap_or(false);
    if !creative {
        let place = ItemPlace::PlayerHand {
            player: click.player,
            hand: click.hand,
        };
        let resource = ItemResource::of(stack);
        let _ = host.transaction(|host, tx| Ok::<_, ()>(place.extract(host, tx, &resource, 1)));
        if id == "minecraft:lava_bucket"
            && let Some(bucket) = items::stack_of(&*host, "minecraft:bucket", 1)
        {
            let _ = player.give_stack(host, bucket);
        }
    }
    let mut out = Compound::new();
    out.insert(FUEL_LEVEL.into(), Tag::Int(fuel as i32));
    out.insert(BURN_TIME.into(), Tag::Int(burn));
    let _ = entity.merge_data(host, out);
    crate::fx::machines::burner_fed(host, level, click.pos, fuel == Fuel::Special, heat_level(fuel, burn) != heat);
    Some(InteractionResult::Success)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heat_follows_the_fuel() {
        assert_eq!(heat_level(Fuel::None, 0), HeatLevel::Smouldering);
        assert_eq!(heat_level(Fuel::Normal, 1600), HeatLevel::Kindled);
        assert_eq!(heat_level(Fuel::Normal, 124), HeatLevel::Fading);
        assert_eq!(heat_level(Fuel::Normal, 125), HeatLevel::Kindled);
        assert_eq!(heat_level(Fuel::Special, 1), HeatLevel::Seething);
    }

    #[test]
    fn special_fuel_falls_back_to_half_a_burner_of_normal() {
        let mut nbt = Compound::new();
        nbt.insert(FUEL_LEVEL.into(), Tag::Int(2));
        nbt.insert(BURN_TIME.into(), Tag::Int(1));
        assert_eq!(tick(&mut nbt), HeatLevel::Kindled);
        assert_eq!(get_i32(&nbt, BURN_TIME), 5000);
        assert_eq!(get_i32(&nbt, FUEL_LEVEL), 1);
    }

    #[test]
    fn a_hand_tops_normal_fuel_up_to_the_capacity_and_never_downgrades() {
        assert_eq!(
            take_fuel((Fuel::Normal, 9000), (Fuel::Normal, 1600)),
            Some((Fuel::Normal, 10000))
        );
        assert_eq!(
            take_fuel((Fuel::Normal, 400), (Fuel::Normal, 1600)),
            Some((Fuel::Normal, 2000))
        );
        assert_eq!(take_fuel((Fuel::Special, 100), (Fuel::Normal, 1600)), None);
        assert_eq!(
            take_fuel((Fuel::Special, 3000), (Fuel::Special, 3200)),
            None
        );
        assert_eq!(
            take_fuel((Fuel::None, 0), (Fuel::Special, 3200)),
            Some((Fuel::Special, 3200))
        );
    }
}
