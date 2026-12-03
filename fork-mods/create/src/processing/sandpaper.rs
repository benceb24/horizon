//! Sand paper (`SandPaperItem`): held use polishes the item in the other hand, or one lying where
//! the player looks (`create:sandpaper_polishing`), over 32 ticks with the eating animation;
//! letting go early hands the item back; each polish wears the paper by one (durability 8).
//! Deployers holding it polish what is under them (`DeployerBlockEntity.getRecipe`).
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

#[mod_api::horizon_part]
impl ItemPart for SandPaperItem {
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
