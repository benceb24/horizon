//! No Prior Work: an anvil's result keeps no prior work penalty (`minecraft:repair_cost`), so
//! repairing, combining or renaming an item never makes the next anvil use dearer, and the level
//! cost leaves out the penalty the inputs already carried. A WebAssembly mod, built against this
//! checkout's API, on the `anvil_update` hook (`AnvilUpdateEvent`).
use mod_api::{AnvilUpdateEvent, Flow, Hooks, HostSide, ItemStack, Tag};

/// The mod's id, as Options > Mods knows it.
pub const ID: &str = "no_prior_work";

/// The `minecraft:repair_cost` component: the prior work penalty vanilla doubles on each anvil use.
struct RepairCost;
impl mod_api::Component for RepairCost {
    type Value = i32;
    fn id(&self) -> &str {
        "minecraft:repair_cost"
    }
    fn decode(&self, value: &Tag) -> Option<i32> {
        match value {
            Tag::Int(value) => Some(*value),
            _ => None,
        }
    }
    fn encode(&self, value: i32) -> Tag {
        Tag::Int(value)
    }
}

fn prior_work(stack: &ItemStack) -> i32 {
    stack.get(&RepairCost).unwrap_or(0).max(0)
}

/// Vanilla's answer without the prior work penalty: the output loses its `repair_cost` (the
/// default, 0), and the level cost drops the inputs' penalty vanilla added, staying at least 1
/// so the result can still be taken.
pub fn waive(update: &mut mod_api::item::menu::AnvilUpdate) {
    let Some(output) = update.output.as_mut() else {
        return;
    };
    output.remove(&RepairCost);
    let tax = prior_work(&update.left) + update.right.as_ref().map_or(0, prior_work);
    if update.xp_cost > 0 {
        update.xp_cost = (update.xp_cost - tax).max(1);
    }
}

#[derive(Default)]
struct NoPriorWork;

#[mod_api::horizon_mod]
impl Hooks for NoPriorWork {
    fn anvil_update(&self, host: HostSide<'_>, event: &mut AnvilUpdateEvent<'_>) -> Flow {
        let on = match host {
            HostSide::Server(host) => host.on(ID),
            HostSide::Client(host) => host.on(ID),
        };
        if on {
            waive(event.update);
        }
        Flow::Continue
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::item::menu::AnvilUpdate;
    use mod_api::item::stations::AnvilResult;

    fn sword(prior_work: i32) -> ItemStack {
        let _ = mod_api::__private::resolve_items(["minecraft:iron_sword"]);
        let mut stack = ItemStack::of(mod_api::__private::item_key("minecraft:iron_sword").unwrap());
        if prior_work > 0 {
            stack.set(&RepairCost, prior_work).unwrap();
        }
        stack
    }

    #[test]
    fn the_result_carries_no_penalty_and_the_cost_drops_the_inputs_penalty() {
        // Vanilla: inputs with 7 and 3 prior work, price 5 => cost 7 + 3 + 5, output at 15.
        let vanilla = AnvilResult {
            result: Some(sword(15)),
            cost: 15,
            repair_item_count_cost: 0,
            only_renaming: false,
        };
        let mut update = AnvilUpdate::new(sword(7), Some(sword(3)), None, &vanilla);
        waive(&mut update);
        assert_eq!(prior_work(update.output.as_ref().unwrap()), 0);
        assert_eq!(update.output.as_ref().unwrap().get(&RepairCost), None);
        assert_eq!(update.xp_cost, 5);

        // A cost made only of penalty still costs a level, so the result can be taken.
        let vanilla = AnvilResult { result: Some(sword(3)), cost: 2, ..vanilla };
        let mut update = AnvilUpdate::new(sword(1), Some(sword(1)), None, &vanilla);
        waive(&mut update);
        assert_eq!(update.xp_cost, 1);
    }

    #[test]
    fn no_result_stays_no_result() {
        let vanilla = AnvilResult::default();
        let mut update = AnvilUpdate::new(sword(63), None, Some("x".into()), &vanilla);
        waive(&mut update);
        assert_eq!((update.output, update.xp_cost), (None, 0));
    }
}
