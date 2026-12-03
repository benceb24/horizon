//! The mechanical arm item (`ArmItem`, `ArmInteractionPointHandler`): before it is placed, clicks
//! on blocks it can work with pick them as its points (an input first, an output on the next
//! click); placing it hands it the picked points within range (`ArmPlacementPacket`).

use mod_api::{Flow, HostSide, InteractionResult, ItemPart, OnBlockPlacedByEvent, ServerHost};

use super::arm;

pub struct ArmItem;

#[mod_api::horizon_part]
impl ItemPart for ArmItem {
    fn on_block_placed_by(&self, host: &mut dyn ServerHost, event: &mut OnBlockPlacedByEvent<'_>) {
        let Some(player) = event.placer else { return };
        let Some(level) = host
            .player(player.uuid())
            .and_then(|p| p.level(&*host))
        else {
            return;
        };
        arm::placed(host, level, player.uuid(), event.pos);
    }
}

fn is_arm(host: &dyn mod_api::Host, stack: Option<&mod_api::ItemStack>) -> bool {
    stack.is_some_and(|s| s.item().id(host) == "create:mechanical_arm")
}

/// `rightClickingBlocksSelectsThem`: picks the clicked block when the arm can work with it.
pub fn right_click(host: HostSide, event: &mut mod_api::RightClickBlockEvent<'_>) -> Flow {
    let click = event.click;
    let picked = match host {
        HostSide::Server(host) => {
            if !is_arm(&*host, click.stack) {
                return Flow::Continue;
            }
            let Some(level) = host.level(click.dimension.key().id()) else {
                return Flow::Continue;
            };
            arm::select(&*host, level, click.player, click.pos)
        }
        HostSide::Client(host) => {
            if !is_arm(&*host, click.stack) {
                return Flow::Continue;
            }
            let Some(level) = host.level(click.dimension.key().id()) else {
                return Flow::Continue;
            };
            arm::Kind::primary(&*host, level, click.pos).is_some()
        }
    };
    if !picked {
        return Flow::Continue;
    }
    *event.cancellation_result = InteractionResult::Success;
    Flow::Cancel
}
