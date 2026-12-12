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
pub mod types;

use mod_api::{
    ClientHost, Flow, HostSide, InteractionResult, ItemPart, LevelRef, Registrar, RegistrationContext, ServerHost,
};

use crate::features::{Feature, KineticBlock, Part};
use crate::kinetics::geometry::Dir;

pub const POTATO_CANNON: &str = "create:potato_cannon";
pub const EXTENDO_GRIP: &str = "create:extendo_grip";

/// The backtank items' keys, in `backtank::BACKTANKS` order (block drops have no `Host` to name
/// an item by).
/// Players who broke a block since the last level tick (see `block_drops`).
static BROKEN_BY: std::sync::Mutex<Vec<u128>> = std::sync::Mutex::new(Vec::new());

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

/// The extendo grip's item behaviour: its bar, and wear for hits made with it.
struct GripItem;

#[mod_api::horizon_part]
impl ItemPart for GripItem {
    fn item_bar(&self, host: &dyn ClientHost, event: &mut mod_api::ItemBarEvent<'_>) {
        if let Some(bar) = backtank::tool_bar(host, event.stack) {
            *event.bar = bar;
        }
    }

    /// `bufferLivingAttackEvent`: a hit made by a player holding the grip wears it.
    fn hurt_enemy(&self, host: &mut dyn ServerHost, event: &mut mod_api::HurtEnemyEvent<'_>) {
        let _ = event;
        if let Some(player) = host.players().acting_player() {
            extendo::damage(host, player.entity());
        }
    }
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
        let keys = backtank::BACKTANKS.map(|id| registrar.item_key(id));
        for key in keys {
            registrar.item_part(key, BacktankItem);
        }
        let _ = BACKTANK_KEYS.set(keys);
    }

    fn component_types(&self, types: &mut Vec<String>) {
        types.push(backtank::AIR_COMPONENT.to_string());
    }

    fn level_tick(&self, host: &mut dyn ServerHost, level: LevelRef) {
        cannon::tick(host, level);
        let broken = std::mem::take(&mut *BROKEN_BY.lock().unwrap_or_else(|e| e.into_inner()));
        for uuid in broken {
            if let Some(player) = host.player(uuid) {
                extendo::damage(host, player.entity());
            }
        }
        extendo::tick(host, level);
        backtank::breathe(host, level);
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
    /// other components (`BacktankBlock.getDrops`). A player holding the grip wears it.
    fn block_drops(&self, level: &dyn mod_api::LevelHost, event: &mut mod_api::BlockDropsEvent<'_>) -> Flow {
        // `consumeDurabilityOnBreak`: no break hook reaches features with a server host, so the
        // breaker is queued and its grip worn on the next level tick.
        if let Some(uuid) = event.breaker {
            BROKEN_BY.lock().unwrap_or_else(|e| e.into_inner()).push(uuid);
        }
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

    /// `consumeDurabilityOnPlace`.
    fn entity_place(&self, host: &mut dyn ServerHost, event: &mut mod_api::EntityPlaceEvent) -> Flow {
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
