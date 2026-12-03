//! The empty blaze burner (`BlazeBurnerBlockItem` without a captured blaze): it places the
//! burner with no blaze in it (`blaze=none`), and used on a blaze (`interactLivingEntity`) or a
//! spawner of blazes (`useOn`, `#create:blaze_burner_capturable`) it becomes a blaze burner.

use mod_api::{
    HostTransaction,
    Compound, Host, HostSide, InteractionResult, ItemPart, ItemPlace, ItemResource, ServerHost,
    SoundSource, Tag,
};

use super::items;

pub struct EmptyBurnerItem;

const CAPTURABLE: &str = "create:blaze_burner_capturable";

fn capturable(host: &dyn Host, entity_type: &str) -> bool {
    let (Some(registry), Some(id)) = (items::ident("minecraft:entity_type"), items::ident(entity_type)) else {
        return false;
    };
    let entry = mod_api::RegistryEntry::new(registry, id);
    host.registry_entry_in_tag(&entry, CAPTURABLE).unwrap_or(false)
}

/// The entity ids a spawner may spawn: `SpawnPotentials`, else `SpawnData`.
fn spawner_entities(data: &Compound) -> Vec<String> {
    fn id_of(spawn: &Compound) -> Option<String> {
        match spawn.get(&"entity".into()) {
            Some(Tag::Compound(e)) => match e.get(&"id".into()) {
                Some(Tag::String(s)) => Some(s.to_string_lossy().to_string()),
                _ => None,
            },
            _ => None,
        }
    }
    let mut out = Vec::new();
    if let Some(Tag::List(list)) = data.get(&"SpawnPotentials".into()) {
        for t in list {
            if let Tag::Compound(c) = t
                && let Some(Tag::Compound(d)) = c.get(&"data".into())
                && let Some(id) = id_of(d)
            {
                out.push(id);
            }
        }
    }
    if out.is_empty()
        && let Some(Tag::Compound(d)) = data.get(&"SpawnData".into())
        && let Some(id) = id_of(d)
    {
        out.push(id);
    }
    out
}

fn spawns_capturable(host: &dyn Host, level: mod_api::LevelRef, pos: [i32; 3]) -> bool {
    let data = host.block_entity(level, pos).and_then(|e| e.data(host)).unwrap_or_default();
    spawner_entities(&data).iter().any(|e| capturable(host, e))
}

/// `giveBurnerItemTo`: one empty burner taken (not in creative), a blaze burner given.
fn give_burner(host: &mut dyn ServerHost, player: u128, hand: mod_api::Hand, stack: &mod_api::ItemStack) {
    let Some(p) = host.player(player) else { return };
    if !p.is_creative(&*host).unwrap_or(false) {
        let place = ItemPlace::PlayerHand { player, hand };
        let resource = ItemResource::of(stack);
        let _ = host.transaction(|host, tx| Ok::<_, ()>(place.extract(host, tx, &resource, 1)));
    }
    if let Some(filled) = items::stack_of(&*host, "create:blaze_burner", 1) {
        let _ = p.give_stack(host, filled);
    }
}

/// `spawnCaptureEffects` on the server: the sounds (the client's flames are left out).
fn capture_sounds(host: &mut dyn ServerHost, level: mod_api::LevelRef, at: [f64; 3]) {
    level.play_sound(host, "minecraft:entity.blaze.hurt", at, SoundSource::Hostile, 0.25, 0.75);
    level.play_sound(host, "minecraft:block.fire.extinguish", at, SoundSource::Hostile, 0.5, 0.75);
}

#[mod_api::horizon_part]
impl ItemPart for EmptyBurnerItem {
    /// `useOn` on a spawner of capturable mobs: the burner is filled. Anywhere else the item's
    /// own use places the empty burner (its declaration's `block`).
    fn use_on(&self, host: HostSide<'_>, event: &mut mod_api::UseOnEvent<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Client(host) => {
                let level = host.local_player().and_then(|p| p.level(&*host))?;
                (level.block(&*host, event.pos)?.id(&*host) == "minecraft:spawner"
                    && spawns_capturable(&*host, level, event.pos))
                .then_some(InteractionResult::Success)
            }
            HostSide::Server(host) => {
                let player = host.players().acting_player()?;
                let level = player.level(&*host)?;
                let pos = event.pos;
                if level.block(&*host, pos)?.id(&*host) != "minecraft:spawner"
                    || !spawns_capturable(&*host, level, pos)
                {
                    return None;
                }
                let c = [pos[0] as f64 + 0.5, pos[1] as f64 + 0.5, pos[2] as f64 + 0.5];
                capture_sounds(host, level, c);
                give_burner(host, event.player, event.hand, event.stack);
                Some(InteractionResult::Success)
            }
        }
    }

    fn item_interact_mob(
        &self,
        host: HostSide<'_>,
        event: &mut mod_api::ItemInteractMobEvent<'_>,
    ) -> Option<InteractionResult> {
        match host {
            HostSide::Client(host) => {
                let entity = host.entity(event.entity as u32)?;
                let kind = entity.kind(&*host)?.id(&*host);
                // `interactLivingEntity` ends the click (FAIL in Create: no swing) once it captures.
                capturable(&*host, &kind).then_some(InteractionResult::Consume)
            }
            HostSide::Server(host) => {
                let entity = host.entity(event.entity as u32)?;
                let kind = entity.kind(&*host)?.id(&*host);
                if !capturable(&*host, &kind) {
                    return None;
                }
                let player = host.players().acting_player()?;
                let level = player.level(&*host)?;
                let at = entity.position(&*host).unwrap_or([0.0; 3]);
                capture_sounds(host, level, at);
                give_burner(host, player.uuid(), event.hand, event.stack);
                let _ = entity.remove(host, mod_api::RemovalReason::Discarded);
                Some(InteractionResult::Consume)
            }
        }
    }
}
