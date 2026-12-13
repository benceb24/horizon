//! Sand paper (`SandPaperItem`): held use polishes the item in the other hand, or one lying where
//! the player looks (`create:sandpaper_polishing`), over 32 ticks with the eating animation;
//! letting go early hands the item back; each polish wears the paper by one (durability 8).
//! Deployers holding it polish what is under them (`DeployerBlockEntity.getRecipe`). Used on a
//! block (`useOn`), it scrapes a stage of oxidation off copper (`AXE_SCRAPE`), else its wax
//! (`AXE_WAX_OFF`), as an axe would.
//!
//! Create keeps the item being polished in the paper's `SAND_PAPER_POLISHING` component; the port
//! keeps it on the server by player, which a server restart in the middle of a use loses.

use std::sync::Mutex;

use mod_api::{Host, HostSide, HostTransaction, InteractionResult, ItemPart, ItemPlace, ItemResource, ItemStack, ServerHost};

use super::items::{self, HostTags};
use super::recipes::{Book, Recipe};

pub struct SandPaperItem {
    pub book: std::sync::Arc<Book>,
}

/// What each player is polishing.
static POLISHING: Mutex<Vec<(u128, ItemStack)>> = Mutex::new(Vec::new());

pub fn is_sand_paper(id: &str) -> bool {
    matches!(id, "create:sand_paper" | "create:red_sand_paper")
}

/// `SandPaperPolishingRecipe.getMatchingRecipes(..).get(0)`.
pub fn recipe_for(host: &dyn Host, book: &Book, item: &str) -> Option<Recipe> {
    let tags = HostTags(host);
    book.of(host, "create:sandpaper_polishing")
        .iter()
        .find(|r| r.takes_one(item, &tags))
        .cloned()
}

fn other(hand: mod_api::Hand) -> mod_api::Hand {
    match hand {
        mod_api::Hand::Main => mod_api::Hand::Off,
        mod_api::Hand::Off => mod_api::Hand::Main,
    }
}

/// The stack in `hand` of `player`, by inventory slot.
fn in_hand(host: &mut dyn ServerHost, player: u128, hand: mod_api::Hand) -> Option<ItemStack> {
    let p = host.player(player)?;
    let slot = match hand {
        mod_api::Hand::Off => 40,
        mod_api::Hand::Main => p.selected_slot(&*host)? as u32,
    };
    p.inventory_slots(&*host)?
        .into_iter()
        .find(|(s, _)| *s == slot)
        .map(|(_, st)| st)
}

/// `use`: picks the item to polish and lets the use start, or refuses it.
fn start(host: &mut dyn ServerHost, book: &Book, player: u128, hand: mod_api::Hand) -> Option<InteractionResult> {
    if POLISHING.lock().unwrap().iter().any(|(p, _)| *p == player) {
        return None;
    }
    let other_hand = other(hand);
    if let Some(stack) = in_hand(host, player, other_hand)
        && recipe_for(&*host, book, &items::item_id(&*host, &stack)).is_some()
    {
        let place = ItemPlace::PlayerHand { player, hand: other_hand };
        let resource = ItemResource::of(&stack);
        let taken = host
            .transaction(|host, tx| Ok::<_, ()>(place.extract(host, tx, &resource, 1)))
            .unwrap_or(0);
        if taken == 1 {
            let mut one = stack.clone();
            let _ = one.set_count(1);
            POLISHING.lock().unwrap().push((player, one));
            return None;
        }
    }
    // An item lying where the player looks: within a block of the point 1.5 ahead of the eyes and
    // 3 of the player (`getPlayerPOVHitResult` in the port is the point in front).
    let p = host.player(player)?;
    let level = p.level(&*host)?;
    let entity = p.entity();
    let pos = entity.position(&*host)?;
    let [yaw, pitch] = entity.rotation(&*host)?;
    let (y, x) = (yaw.to_radians() as f64, pitch.to_radians() as f64);
    let look = [-y.sin() * x.cos(), -x.sin(), y.cos() * x.cos()];
    for reach in [1.0f64, 2.0, 3.0] {
        let at = [pos[0] + look[0] * reach, pos[1] + 1.62 + look[1] * reach, pos[2] + look[2] * reach];
        let min = [at[0] - 1.0, at[1] - 1.0, at[2] - 1.0];
        let max = [at[0] + 1.0, at[1] + 1.0, at[2] + 1.0];
        for e in level.entities_in(&*host, min, max).unwrap_or_default() {
            let Some(item) = host.item_entity(e) else { continue };
            let Some(stack) = item.stack(&*host) else { continue };
            let Some(ep) = e.position(&*host) else { continue };
            let d = ((ep[0] - pos[0]).powi(2) + (ep[1] - pos[1]).powi(2) + (ep[2] - pos[2]).powi(2)).sqrt();
            if d > 3.0 || recipe_for(&*host, book, &items::item_id(&*host, &stack)).is_none() {
                continue;
            }
            let mut one = stack.clone();
            let _ = one.set_count(1);
            if stack.count() <= 1 {
                let _ = e.discard(host);
            } else {
                let mut rest = stack.clone();
                let _ = rest.set_count(stack.count() - 1);
                let _ = item.set_stack(host, rest);
            }
            POLISHING.lock().unwrap().push((player, one));
            return None;
        }
    }
    Some(InteractionResult::Fail)
}

/// What `player` is polishing (`SAND_PAPER_POLISHING`), for the use effects.
pub fn polishing(player: u128) -> Option<ItemStack> {
    POLISHING.lock().unwrap().iter().find(|(p, _)| *p == player).map(|(_, s)| s.clone())
}

fn take(player: u128) -> Option<ItemStack> {
    let mut list = POLISHING.lock().unwrap();
    let i = list.iter().position(|(p, _)| *p == player)?;
    Some(list.remove(i).1)
}

/// `finishUsingItem`: the polished item (and the polished item's remainder) to the player, the
/// paper worn by one. Returns the paper's new stack (`None`: it broke) when something was polished.
pub fn finish(host: &mut dyn ServerHost, book: &Book, player: u128, paper: &ItemStack) -> Option<Option<ItemStack>> {
    let polishing = take(player)?;
    let id = items::item_id(&*host, &polishing);
    let polished = recipe_for(&*host, book, &id)
        .and_then(|r| r.results.first().cloned())
        .and_then(|o| items::stack_of(&*host, &o.item, o.count))
        .unwrap_or(polishing);
    if let Some(p) = host.player(player) {
        let _ = p.give_stack(host, polished);
    }
    Some(super::application::hurt(&*host, paper, 1))
}

/// `releaseUsing`: the item goes back to the player.
pub fn release(host: &mut dyn ServerHost, player: u128) {
    if let Some(stack) = take(player)
        && let Some(p) = host.player(player)
    {
        let _ = p.give_stack(host, stack);
    }
}

/// The block an axe's scrape or wax-off makes of `block` (`WeatheringCopper.getPrevious`,
/// `HoneycombItem.WAX_OFF_BY_BLOCK`), named as vanilla and Create name their copper: one stage
/// of oxidation less, else the wax gone; and whether it was the wax.
pub fn scraped(block: &str) -> Option<(String, bool)> {
    let (ns, path) = block.split_once(':')?;
    for (from, to) in [("oxidized_", "weathered_"), ("weathered_", "exposed_"), ("exposed_", "")] {
        if let Some(rest) = path.strip_prefix(from) {
            // The plain block is `copper_block`, not `copper`.
            let base = if to.is_empty() && rest == "copper" { "copper_block".to_owned() } else { format!("{to}{rest}") };
            return Some((format!("{ns}:{base}"), false));
        }
    }
    let rest = path.strip_prefix("waxed_")?;
    let base = if rest == "copper" { "copper_block" } else { rest };
    Some((format!("{ns}:{base}"), true))
}

/// The state `scraped` turns the block at `pos` into, its properties kept, and whether it was
/// the wax.
fn scraped_state(host: &dyn Host, level: mod_api::LevelRef, pos: [i32; 3]) -> Option<(mod_api::BlockState, bool)> {
    let state = level.block_state(host, pos)?;
    let name = host.block_state_string(state)?;
    let (block, props) = match name.split_once('[') {
        Some((b, p)) => (b, format!("[{p}")),
        None => (name.as_str(), String::new()),
    };
    let (to, wax) = scraped(block)?;
    let new = host.block_state_id(&format!("{to}{props}")).or_else(|| host.block_state_id(&to))?;
    Some((new, wax))
}

/// `SandPaperItem.useOn`: scrapes the block, the paper worn by one outside creative.
fn use_on_block(host: &mut dyn ServerHost, event: &mod_api::UseOnEvent<'_>) -> Option<InteractionResult> {
    let player = host.player(event.player)?;
    let level = player.level(&*host)?;
    let (state, wax) = scraped_state(&*host, level, event.pos)?;
    let at = event.pos.map(|c| c as f64 + 0.5);
    let seed = level.game_time(&*host).unwrap_or(0) as u64 ^ (event.pos[0] as u64).rotate_left(20) ^ event.pos[2] as u64;
    let pitch = 1.0 + (items::Rng::new(seed).next_f32() * 0.5 - 1.0) / 5.0;
    level.play_sound(host, "create:sanding_long", at, mod_api::SoundSource::Players, 1.0, pitch);
    // `LevelEvent.PARTICLES_SCRAPE` (3005) or `PARTICLES_WAX_OFF` (3004).
    let _ = level.level_event(host, if wax { 3004 } else { 3005 }, event.pos, 0);
    let flags = mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS;
    let _ = level.set_block(host, event.pos, state, flags);
    if !player.is_creative(&*host).unwrap_or(false) {
        super::application::use_up(host, event.player, event.hand, event.stack);
    }
    Some(InteractionResult::Success)
}

#[mod_api::horizon_part]
impl ItemPart for SandPaperItem {
    fn use_on(&self, host: HostSide<'_>, event: &mut mod_api::UseOnEvent<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Client(host) => {
                let level = host.local_player().and_then(|p| p.level(&*host))?;
                scraped_state(&*host, level, event.pos).map(|_| InteractionResult::Success)
            }
            HostSide::Server(host) => use_on_block(host, event),
        }
    }

    fn use_item(&self, host: HostSide<'_>, event: &mut mod_api::UseItemEvent<'_>) -> Option<InteractionResult> {
        match host {
            // The client can't tell what the server will find: it starts the use, which the
            // server's refusal ends.
            HostSide::Client(_) => None,
            HostSide::Server(host) => start(host, &self.book, event.player, event.hand),
        }
    }

    fn use_duration(&self, _host: &dyn Host, event: &mut mod_api::UseDurationEvent<'_>) {
        event.duration = 32;
    }

    fn on_use_tick(&self, host: HostSide<'_>, event: &mut mod_api::OnUseTickEvent<'_>) {
        crate::fx::machines::sanding_tick(host, event.entity, event.remaining);
    }

    fn use_animation(&self, _host: &dyn mod_api::ClientHost, event: &mut mod_api::UseAnimationEvent<'_>) {
        *event.animation = mod_api::UseAnimation::Eat;
    }

    fn release_using(&self, host: HostSide<'_>, _event: &mut mod_api::ReleaseUsingEvent<'_>) {
        if let HostSide::Server(host) = host
            && let Some(player) = host.players().acting_player()
        {
            release(host, player.uuid());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::scraped;

    #[test]
    fn sand_paper_scrapes_one_stage_then_the_wax() {
        assert_eq!(scraped("minecraft:oxidized_cut_copper"), Some(("minecraft:weathered_cut_copper".into(), false)));
        assert_eq!(scraped("minecraft:exposed_copper"), Some(("minecraft:copper_block".into(), false)));
        assert_eq!(scraped("minecraft:waxed_copper"), Some(("minecraft:copper_block".into(), true)));
        assert_eq!(scraped("minecraft:waxed_exposed_copper_door"), Some(("minecraft:exposed_copper_door".into(), true)));
        assert_eq!(scraped("create:weathered_copper_shingles"), Some(("create:exposed_copper_shingles".into(), false)));
        assert_eq!(scraped("minecraft:copper_block"), None);
    }
}
