//! The potato cannon, extendo grip and backtank. Package X1 of the Create-95 plan.
//!
//! - [`cannon`]: `PotatoCannonItem` and its projectiles, simulated by the mod.
//! - [`types`]: Create's projectile types (`data/create/create/potato_projectile`).
//! - [`extendo`]: `ExtendoGripItem`'s reach and wear.
//! - [`backtank`]: the backtank block and item, `BacktankUtil`, and the diving helmet's breath.
//!
//! The HUD's remaining air (`RemainingAirOverlay`) is drawn here.

pub mod backtank;
pub mod cannon;
pub mod extendo;
pub mod saved_shots;
pub mod types;

use mod_api::{
    ClientHost, Flow, HostSide, InteractionResult, ItemPart, LevelRef, Registrar, RegistrationContext, ServerHost,
};

use crate::equipment::{blueprint, symmetry};
use crate::features::{Feature, KineticBlock, Part};
use crate::kinetics::geometry::Dir;

pub const POTATO_CANNON: &str = "create:potato_cannon";
pub const EXTENDO_GRIP: &str = "create:extendo_grip";

/// The backtank items' keys, in `backtank::BACKTANKS` order (block drops have no `Host` to name
/// an item by).
/// Entity ids of the causing entities of hits since the last level tick
/// (`bufferLivingAttackEvent`: a player among them wears their grip).
static HIT_BY: std::sync::Mutex<Vec<i32>> = std::sync::Mutex::new(Vec::new());

/// `lastActiveDamageSource`: the direct entity of the last hit, and whether that is a player
/// (a `player_attack`), for the next knockback.
static LAST_HIT: std::sync::Mutex<Option<(i32, bool)>> = std::sync::Mutex::new(None);

/// The grip's item key (the combat hooks have no `Host` to name an item by).
static GRIP_KEY: std::sync::OnceLock<mod_api::ItemKey> = std::sync::OnceLock::new();

static BACKTANK_KEYS: std::sync::OnceLock<[mod_api::ItemKey; 2]> = std::sync::OnceLock::new();

pub struct X1;

pub static FEATURE: X1 = X1;

static KINETIC: &[KineticBlock] = &[
    KineticBlock {
        path: "copper_backtank",
        describe: backtank::describe,
        ticks: true,
        tick: Some(backtank::tick),
        sync: &[backtank::AIR],
        draw: Some(backtank::draw),
    },
    KineticBlock {
        path: "netherite_backtank",
        describe: backtank::describe,
        ticks: true,
        tick: Some(backtank::tick),
        sync: &[backtank::AIR],
        draw: Some(backtank::draw),
    },
];

static PARTS: &[Part] = &[
    ("copper_backtank_shaft", "create:block/copper_backtank/block_shaft_input", Dir::North),
    ("copper_backtank_cogs", "create:block/copper_backtank/block_cogs", Dir::North),
    ("netherite_backtank_shaft", "create:block/netherite_backtank/block_shaft_input", Dir::North),
    ("netherite_backtank_cogs", "create:block/netherite_backtank/block_cogs", Dir::North),
    // The wand of symmetry's mirrors (`crate::equipment::symmetry::PARTS`).
    ("symmetry_plane", "create:block/symmetry_effect/plane", Dir::North),
    ("symmetry_crossplane", "create:block/symmetry_effect/crossplane", Dir::North),
    ("symmetry_tripleplane", "create:block/symmetry_effect/tripleplane", Dir::North),
];

/// The potato cannon's item behaviour.
struct CannonItem;

#[mod_api::horizon_part]
impl ItemPart for CannonItem {
    fn use_item(&self, host: HostSide<'_>, event: &mut mod_api::UseItemEvent<'_>) -> Option<InteractionResult> {
        cannon::use_item(host, event)
    }

    /// `useOn` is `use`: a click on a block fires too.
    fn use_on(&self, host: HostSide<'_>, event: &mut mod_api::UseOnEvent<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Client(host) => {
                let player = host.local_player()?;
                cannon::client_ammo(&*host, player).map(|_| InteractionResult::Success)
            }
            HostSide::Server(host) => {
                let stack = event.stack.clone();
                cannon::fire(host, event.player, event.hand, &stack)
            }
        }
    }

    fn item_bar(&self, host: &dyn ClientHost, event: &mut mod_api::ItemBarEvent<'_>) {
        if let Some(bar) = backtank::tool_bar(host, event.stack) {
            *event.bar = bar;
        }
    }
}

/// The extendo grip's item behaviour: its bar. Its wear is in the feature's hooks.
struct GripItem;

#[mod_api::horizon_part]
impl ItemPart for GripItem {
    fn item_bar(&self, host: &dyn ClientHost, event: &mut mod_api::ItemBarEvent<'_>) {
        if let Some(bar) = backtank::tool_bar(host, event.stack) {
            *event.bar = bar;
        }
    }
}

fn is_grip(stack: Option<&mod_api::ItemStack>) -> bool {
    stack.is_some_and(|s| GRIP_KEY.get() == Some(&s.item()))
}

/// The backtank items: the air bar, and the air a placed block takes.
struct BacktankItem;

#[mod_api::horizon_part]
impl ItemPart for BacktankItem {
    fn item_bar(&self, _host: &dyn ClientHost, event: &mut mod_api::ItemBarEvent<'_>) {
        *event.bar = Some((backtank::backtank_bar_width(event.stack), backtank::BAR_COLOR));
    }

    fn on_block_placed_by(&self, host: &mut dyn ServerHost, event: &mut mod_api::OnBlockPlacedByEvent<'_>) {
        backtank::placed(host, event);
    }
}

fn backtank_block(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> Option<String> {
    let id = level.block(host, pos)?.id(host);
    backtank::is_backtank(&id).then_some(id)
}

impl Feature for X1 {
    fn name(&self) -> &'static str {
        "equipment::gadgets"
    }

    fn register(&self, registrar: &mut dyn Registrar, _context: &RegistrationContext) {
        let cannon = registrar.item_key(POTATO_CANNON);
        registrar.item_part(cannon, CannonItem);
        let grip = registrar.item_key(EXTENDO_GRIP);
        registrar.item_part(grip, GripItem);
        let _ = GRIP_KEY.set(grip);
        let keys = backtank::BACKTANKS.map(|id| registrar.item_key(id));
        for key in keys {
            registrar.item_part(key, BacktankItem);
        }
        let _ = BACKTANK_KEYS.set(keys);
        symmetry::register(registrar);
        blueprint::register(registrar);
    }

    fn component_types(&self, types: &mut Vec<String>) {
        types.push(backtank::AIR_COMPONENT.to_string());
        types.push(symmetry::COMPONENT.to_string());
        types.push(symmetry::ENABLE.to_string());
    }

    fn level_tick(&self, host: &mut dyn ServerHost, level: LevelRef) {
        cannon::tick(host, level);
        let hits = std::mem::take(&mut *HIT_BY.lock().unwrap_or_else(|e| e.into_inner()));
        if !hits.is_empty()
            && let Some(players) = level.online_players(&*host)
        {
            for id in hits {
                if let Some(player) = players.iter().find(|p| p.entity().id() as i32 == id) {
                    extendo::damage(host, player.entity());
                }
            }
        }
        extendo::tick(host, level);
        backtank::breathe(host, level);
        symmetry::tick(host, level);
        blueprint::tick(host, level);
    }

    fn client_tick(&self, host: &mut dyn ClientHost) {
        symmetry::client_tick(host);
        blueprint::screen::client_tick(host);
    }

    fn world_draw(&self, host: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
        symmetry::world_draw(host, event);
    }

    fn screen_render(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
        symmetry::screen::render(host, event);
        blueprint::screen::render(host, event);
    }

    fn screen_mouse_pressed(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        if blueprint::screen::is_open() {
            return blueprint::screen::mouse_pressed(host, event);
        }
        symmetry::screen::mouse_pressed(host, event)
    }

    fn screen_mouse_scrolled(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenMouseScrolledPreEvent<'_>) -> Flow {
        symmetry::screen::scrolled(host, event)
    }

    /// A click on a crafting blueprint's section.
    fn entity_interact(&self, host: HostSide, event: &mut mod_api::EntityInteractEvent<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Server(h) => blueprint::interact(h, event),
            HostSide::Client(_) => None,
        }
    }

    fn kinetic(&self) -> &'static [KineticBlock] {
        KINETIC
    }

    fn parts(&self) -> &'static [Part] {
        PARTS
    }

    /// `BacktankBlock.useItemOn`: put the backtank on.
    fn use_item_on_block(&self, host: HostSide, event: &mut mod_api::UseItemOnBlockEvent<'_>) -> Flow {
        if event.phase != mod_api::UsePhase::Block || event.click.hand != mod_api::Hand::Main {
            return Flow::Continue;
        }
        let click = event.click;
        match host {
            HostSide::Server(host) => {
                let Some(level) = host.level(click.dimension.key().id()) else { return Flow::Continue };
                let Some(id) = backtank_block(&*host, level, click.pos) else { return Flow::Continue };
                if backtank::pick_up(host, click, &id) {
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
            }
            HostSide::Client(host) => {
                let Some(level) = host.level(click.dimension.key().id()) else { return Flow::Continue };
                if backtank_block(&*host, level, click.pos).is_none() {
                    return Flow::Continue;
                }
                let Some(player) = host.local_player() else { return Flow::Continue };
                if backtank::can_pick_up(&*host, player.entity(), click.stack) {
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
            }
        }
        Flow::Continue
    }

    /// The broken block's item keeps its air (`CopyComponentsFunction` of `BACKTANK_AIR`) and its
    /// other components (`BacktankBlock.getDrops`).
    fn block_drops(&self, level: &dyn mod_api::LevelHost, event: &mut mod_api::BlockDropsEvent<'_>) -> Flow {
        let Some(block_id) = level.state_block(event.state).map(str::to_owned) else { return Flow::Continue };
        if backtank::is_backtank(&block_id)
            && let Some(data) = event.block_entity.and_then(|be| level.block_entity_data(be))
        {
            for drop in event.drops.iter_mut() {
                let i = backtank::BACKTANKS.iter().position(|b| *b == block_id);
                let same = i.and_then(|i| BACKTANK_KEYS.get().map(|k| k[i])) == Some(drop.stack.item());
                if same {
                    drop.stack = backtank::stack_from_data(&drop.stack, &data);
                }
            }
        }
        Flow::Continue
    }

    /// `consumeDurabilityOnBlockBreak` (lowest priority: only a break no one canceled).
    fn break_block(&self, host: &mut dyn ServerHost, event: &mut mod_api::BreakBlockEvent<'_>) -> Flow {
        symmetry::broken(host, event);
        if !event.cancelled
            && let Some(player) = host.players().acting_player()
        {
            extendo::damage(host, player.entity());
        }
        Flow::Continue
    }

    /// `bufferLivingAttackEvent`: any hit a player causes (melee, arrow) wears the grip they
    /// hold. The hook has no server host, so the causing entity is worn on the level tick.
    fn living_incoming_damage(
        &self,
        _level: &mut dyn mod_api::LevelRandomHost,
        event: &mut mod_api::LivingIncomingDamageEvent<'_>,
    ) -> Flow {
        let source = event.source;
        *LAST_HIT.lock().unwrap_or_else(|e| e.into_inner()) =
            Some((source.direct, source.damage_type == "minecraft:player_attack"));
        if source.causing != 0 {
            HIT_BY.lock().unwrap_or_else(|e| e.into_inner()).push(source.causing);
        }
        Flow::Continue
    }

    /// `attacksByExtendoGripHaveMoreKnockback`: the first push after a player's hit gets +2
    /// strength while that player holds a grip.
    fn living_knockback(
        &self,
        _level: &mut dyn mod_api::LevelRandomHost,
        event: &mut mod_api::LivingKnockbackEvent<'_>,
    ) -> Flow {
        let Some((direct, player)) = LAST_HIT.lock().unwrap_or_else(|e| e.into_inner()).take() else {
            return Flow::Continue;
        };
        if player && direct == event.attacker && (is_grip(event.attacker_main) || is_grip(event.attacker_off)) {
            event.strength += 2.0;
        }
        Flow::Continue
    }

    /// `consumeDurabilityOnPlace`.
    fn entity_place(&self, host: &mut dyn ServerHost, event: &mut mod_api::EntityPlaceEvent) -> Flow {
        symmetry::placed(host, event);
        if let Some(placer) = event.placer {
            extendo::damage(host, placer);
        }
        Flow::Continue
    }

    /// `RemainingAirOverlay`: the air left, beside the hotbar, while the helmet breathes.
    fn gui_render(&self, host: &dyn ClientHost, event: &mut mod_api::GuiRenderPostEvent<'_>) {
        if event.gui_hidden {
            return;
        }
        let Some(player) = host.local_player() else { return };
        if player.is_creative(host).unwrap_or(false) || player.is_spectator(host).unwrap_or(false) {
            return;
        }
        let Some((time_left, backtank)) = backtank::visual_air(host) else { return };
        let [w, h] = event.batch.size();
        let fire_resistant = backtank.item().id(host).contains("netherite");
        let x = (w / 2.0).floor() + 90.0;
        let y = h - 53.0 + if fire_resistant { 9.0 } else { 0.0 };
        event.batch.item_stack(&backtank, [x, y], 16.0);
        // `StringUtil.formatTickDuration((timeLeft - 1) * 20)` at 20 ticks a second: m:ss.
        let seconds = (time_left - 1).max(0);
        let text = format!("{}:{:02}", seconds / 60, seconds % 60);
        let mut colour = 0xFFFF_FFFFu32;
        if time_left < 60 && time_left % 2 == 0 {
            // `Color.mixColors(red, white, max(timeLeft / 60, 0.25))`.
            let t = (time_left as f32 / 60.0).max(0.25);
            let g = (255.0 * t) as u32;
            colour = 0xFF00_0000 | (0xFF << 16) | (g << 8) | g;
        }
        event.batch.text(&text, [x + 16.0, y + 5.0], colour, true);
    }
}
