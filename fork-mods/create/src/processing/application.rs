//! `ManualApplicationRecipe.manualApplicationRecipesApplyInWorld`: right-clicking a block with
//! the second ingredient of a `create:item_application` recipe whose first ingredient is the
//! block's item turns the block into the recipe's first result (andesite alloy on a stripped log
//! makes an andesite casing). Runs from the `use_item_on_block` hook on both sides: the client
//! answers `SUCCESS` (Create cancels `RightClickBlock` there too) and the server acts.

use mod_api::{
    HostTransaction,
    Compound, Host, InteractionResult, ItemPlace, ItemResource, ItemStack, LevelRef, ServerHost,
    SoundSource, Tag,
};

use super::items::{self, HostTags};
use super::recipes::{Book, Recipe};

/// The recipe a click with `held` on the block `block` (its item id) runs: `testBlock` and the
/// held ingredient, first match.
pub fn recipe_for(host: &dyn Host, book: &Book, block: &str, held: &str) -> Option<Recipe> {
    let tags = HostTags(host);
    book.of(host, "create:item_application")
        .iter()
        .find(|r| {
            r.ingredients.len() == 2
                && r.ingredients[0].test(block, &tags)
                && r.ingredients[1].test(held, &tags)
        })
        .cloned()
}

/// What the click answers, `None` when no recipe applies (the click goes on as usual).
pub fn client_answer(host: &dyn Host, book: &Book, click: &mod_api::BlockClick<'_>) -> Option<InteractionResult> {
    let level = host.level(click.dimension.key().id())?;
    let held = items::item_id(host, click.stack?);
    let block = level.block(host, click.pos)?.id(host);
    if block == "minecraft:air" {
        return None;
    }
    recipe_for(host, book, &block, &held).map(|_| InteractionResult::Success)
}

/// The server's side of the click.
pub fn apply(host: &mut dyn ServerHost, book: &Book, click: &mod_api::BlockClick<'_>) -> Option<InteractionResult> {
    let stack = click.stack?;
    let level = host.level(click.dimension.key().id())?;
    let held = items::item_id(&*host, stack);
    let block = level.block(&*host, click.pos)?.id(&*host);
    if block == "minecraft:air" {
        return None;
    }
    let recipe = recipe_for(&*host, book, &block, &held)?;
    let pos = click.pos;
    let centre = [pos[0] as f64 + 0.5, pos[1] as f64 + 0.5, pos[2] as f64 + 0.5];
    level.play_sound(host, "minecraft:block.copper.break", centre, SoundSource::Players, 1.0, 1.45);
    let transformed = transform(&*host, level, pos, &recipe);
    let _ = level.destroy_block(host, pos, false, None, false);
    if let Some(state) = transformed {
        let _ = level.set_block(
            host,
            pos,
            state,
            mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS,
        );
    }
    // `rollResults` of the results after a block result.
    let mut rng = items::Rng::new(
        (pos[0] as u64).wrapping_mul(31) ^ (pos[2] as u64).wrapping_mul(17) ^ level.game_time(&*host).unwrap_or(0) as u64,
    );
    let rest = if transformed.is_some() { &recipe.results[1..] } else { &recipe.results[..] };
    for (id, n) in items::roll(rest, &mut rng) {
        if let Some(s) = items::stack_of(&*host, &id, n) {
            let _ = level.pop_resource(host, pos, s);
        }
    }
    let player = host.player(click.player);
    let creative = player.and_then(|p| p.is_creative(&*host)).unwrap_or(false);
    let unbreakable = has_component(&*host, stack, "minecraft:unbreakable");
    if !unbreakable && !recipe.keep_held && !creative {
        use_up(host, click.player, click.hand, stack);
    }
    Some(InteractionResult::Success)
}

/// `transformBlock`: the first result's block, with the clicked block's properties it shares
/// (`BlockHelper.copyProperties`), or air when the result isn't a block.
fn transform(host: &dyn Host, level: LevelRef, pos: [i32; 3], recipe: &Recipe) -> Option<mod_api::BlockState> {
    let result = &recipe.results.first()?.item;
    host.block_key(result)?;
    let mut props = Vec::new();
    for key in ["axis", "facing", "horizontal_facing", "waterlogged"] {
        if let Some(v) = level.block_property(host, pos, key) {
            props.push(format!("{key}={v}"));
        }
    }
    // Only the properties the result has: try them one by one.
    let mut kept: Vec<String> = Vec::new();
    for p in props {
        let mut with = kept.clone();
        with.push(p.clone());
        if host.block_state_id(&format!("{result}[{}]", with.join(","))).is_some() {
            kept = with;
        }
    }
    if kept.is_empty() {
        host.block_state_id(result)
    } else {
        host.block_state_id(&format!("{result}[{}]", kept.join(",")))
    }
}

fn components(host: &dyn Host, stack: &ItemStack) -> Option<Compound> {
    match stack.to_nbt(host)?.get(&"components".into()) {
        Some(Tag::Compound(c)) => Some(c.clone()),
        _ => None,
    }
}

pub fn has_component(host: &dyn Host, stack: &ItemStack, key: &str) -> bool {
    components(host, stack).is_some_and(|c| c.get(&key.into()).is_some())
}

/// `ItemStack.hurtAndBreak(1)` on a copy: `None` when it breaks.
pub fn hurt(host: &dyn Host, stack: &ItemStack, amount: i32) -> Option<ItemStack> {
    let max = components(host, stack)
        .and_then(|c| match c.get(&"minecraft:max_damage".into()) {
            Some(Tag::Int(m)) => Some(*m),
            _ => None,
        })
        .or_else(|| host.max_damage(stack.item()).map(|m| m as i32))
        .filter(|m| *m > 0)?;
    let mut nbt = stack.to_nbt(host)?;
    let mut comps = match nbt.get(&"components".into()) {
        Some(Tag::Compound(c)) => c.clone(),
        _ => Compound::new(),
    };
    let damage = match comps.get(&"minecraft:damage".into()) {
        Some(Tag::Int(d)) => *d,
        _ => 0,
    } + amount;
    if damage >= max {
        return None;
    }
    comps.insert("minecraft:damage".into(), Tag::Int(damage));
    nbt.insert("components".into(), Tag::Compound(comps));
    ItemStack::from_nbt(host, &nbt)
}

/// Whether the stack wears instead of being used up.
pub fn damageable(host: &dyn Host, stack: &ItemStack) -> bool {
    host.max_damage(stack.item()).is_some_and(|m| m > 0)
}

/// The held item is used once: damaged when it wears (`hurtAndBreak`), otherwise one taken
/// and its crafting remainder handed back.
pub fn use_up(host: &mut dyn ServerHost, player: u128, hand: mod_api::Hand, stack: &ItemStack) {
    let place = ItemPlace::PlayerHand { player, hand };
    let resource = ItemResource::of(stack);
    let damaged = damageable(&*host, stack).then(|| hurt(&*host, stack, 1));
    let _ = host.transaction(|host, tx| {
        let taken = place.extract(host, tx, &resource, 1);
        if taken == 1
            && let Some(Some(worn)) = &damaged
        {
            place.insert(host, tx, &ItemResource::of(worn), 1);
        }
        Ok::<_, ()>(())
    });
    if damaged.as_ref().is_some_and(Option::is_none) {
        let level = host.player(player).and_then(|p| p.level(&*host));
        if let (Some(level), Some(at)) = (level, host.player(player).and_then(|p| p.entity().position(&*host))) {
            level.play_sound(host, "minecraft:entity.item.break", at, SoundSource::Players, 0.8, 1.0);
        }
    }
    let remainder = match items::item_id(&*host, stack).as_str() {
        id if id.ends_with("_bucket") && id != "minecraft:bucket" => Some("minecraft:bucket"),
        "minecraft:potion" | "minecraft:honey_bottle" | "minecraft:experience_bottle" => Some("minecraft:glass_bottle"),
        _ => None,
    };
    if let Some(r) = remainder
        && let Some(s) = items::stack_of(&*host, r, 1)
        && let Some(p) = host.player(player)
    {
        let _ = p.give_stack(host, s);
    }
}
