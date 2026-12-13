//! `LogisticallyLinkedBlockItem` (the stock link's, the redstone requester's and the stock
//! ticker's item): used on a block of a network (not sneaking) it is tuned to that network
//! (`minecraft:block_entity_data` `{Freq, id}`), so the block it places joins it; used in the
//! air it forgets its network. A tuned item glints (`isFoil`; the port sets
//! `minecraft:enchantment_glint_override`).

use mod_api::{
    Host, HostSide, InteractionResult, ItemPart, ItemStack, LivingRef, OnBlockPlacedByEvent, ServerHost, Tag,
    Text, TooltipEvent, UseItemEvent, UseOnEvent,
};

use super::logistics::{self, uuid_of, uuid_tag};
use super::order::{component, set_component};

const BLOCK_ENTITY_DATA: &str = "minecraft:block_entity_data";
const GLINT: &str = "minecraft:enchantment_glint_override";

/// Blocks with a `LogisticallyLinkedBehaviour` (the ones an item can be tuned from).
pub const LINKED_BLOCKS: &[&str] = &[super::link::STOCK_LINK, super::requester::REQUESTER, "create:stock_ticker"];

/// The block entity type an item's block has (`addEntityType`).
pub fn be_type(item: &str) -> Option<&'static str> {
    match item {
        super::link::STOCK_LINK => Some(super::link::BE_TYPE),
        super::requester::REQUESTER => Some(super::requester::BE_TYPE),
        "create:stock_ticker" => Some("create:stock_ticker"),
        "create:factory_gauge" => Some("create:factory_panel"),
        _ => None,
    }
}

/// `networkFromStack`.
pub fn network_of_stack(stack: &ItemStack) -> Option<u128> {
    match component(stack, BLOCK_ENTITY_DATA)? {
        Tag::Compound(c) => uuid_of(c.get(&super::link::FREQ.into())),
        _ => None,
    }
}

/// `isTuned`: the item carries block entity data.
pub fn is_tuned(stack: &ItemStack) -> bool {
    component(stack, BLOCK_ENTITY_DATA).is_some()
}

/// `assignFrequency` without the message: `{Freq, id}` into the item's block entity data.
pub fn tune_stack(stack: &mut ItemStack, freq: u128, be_type: &str) {
    let mut tag = match component(stack, BLOCK_ENTITY_DATA) {
        Some(Tag::Compound(c)) => c,
        _ => mod_api::Compound::new(),
    };
    tag.insert(super::link::FREQ.into(), uuid_tag(freq));
    tag.insert("id".into(), Tag::String(be_type.into()));
    set_component(stack, BLOCK_ENTITY_DATA, Some(Tag::Compound(tag)));
    set_component(stack, GLINT, Some(Tag::Byte(1)));
}

fn untune(stack: &mut ItemStack) {
    set_component(stack, BLOCK_ENTITY_DATA, None);
    set_component(stack, GLINT, None);
}

fn sneaking(host: &dyn Host, entity_id: i32) -> bool {
    crate::wrench::sneaking(host, entity_id)
}

pub struct LinkItem;

#[mod_api::horizon_part]
impl ItemPart for LinkItem {
    /// `use`: a tuned item forgets its network.
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        if !is_tuned(event.stack) {
            return None;
        }
        match host {
            HostSide::Client(h) => {
                if let Some(p) = h.local_player().and_then(|p| p.entity().position(&*h)) {
                    let play = mod_api::SoundPlay::at("minecraft:entity.item_frame.remove_item", mod_api::SoundSource::Blocks, p).with_volume(0.75);
                    let _ = h.play_local_sound(&play, 0);
                }
                Some(InteractionResult::Success)
            }
            HostSide::Server(h) => {
                let player = h.player(event.player)?;
                let mut stack = event.stack.clone();
                untune(&mut stack);
                let _ = LivingRef::new(player.entity()).set_hand_item(h, event.hand, Some(stack));
                let _ = player.action_bar(h, crate::ui::lang("logistically_linked.cleared"));
                Some(InteractionResult::Success)
            }
        }
    }

    /// `useOn`: on a linked block (not sneaking) the item takes its network.
    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Client(h) => {
                if sneaking(&*h, event.player_entity_id) {
                    return None;
                }
                let level = h.local_player().and_then(|p| p.level(&*h))?;
                let id = level.block(&*h, event.pos)?.id(&*h);
                LINKED_BLOCKS.contains(&id.as_str()).then_some(InteractionResult::Success)
            }
            HostSide::Server(h) => {
                if sneaking(&*h, event.player_entity_id) {
                    return None;
                }
                let player = h.player(event.player)?;
                let level = player.level(&*h)?;
                let id = level.block(&*h, event.pos)?.id(&*h);
                if !LINKED_BLOCKS.contains(&id.as_str()) {
                    return None;
                }
                let freq = super::link::freq_at(&*h, level, event.pos)?;
                if !logistics::may_interact(&*h, freq, event.player) {
                    let text = crate::ui::colored(crate::ui::lang("logistically_linked.protected"), 0xFF5555, false);
                    let _ = player.action_bar(h, text);
                    return Some(InteractionResult::Success);
                }
                let item = event.stack.item().id(&*h);
                let mut stack = event.stack.clone();
                tune_stack(&mut stack, freq, be_type(&item).unwrap_or(super::link::BE_TYPE));
                let _ = LivingRef::new(player.entity()).set_hand_item(h, event.hand, Some(stack));
                let _ = player.action_bar(h, crate::ui::lang("logistically_linked.tuned"));
                Some(InteractionResult::Success)
            }
        }
    }

    /// `useOn`'s placement message, and the block's own `setPlacedBy`.
    fn on_block_placed_by(&self, host: &mut dyn ServerHost, event: &mut OnBlockPlacedByEvent<'_>) {
        let Some(level) = event
            .placer
            .and_then(|p| host.player(p.uuid()))
            .and_then(|p| p.level(&*host))
            .or_else(|| host.level(host.dimension()))
        else {
            return;
        };
        let item = event.stack.item().id(&*host);
        let tuned = is_tuned(event.stack);
        // The block's network: the item's, else a new one (`freqId = UUID.randomUUID()`).
        if let Some(e) = host.block_entity(level, event.pos)
            && let Some(mut data) = e.data(&*host)
        {
            let mut changed = false;
            if uuid_of(data.get(&super::link::FREQ.into())).is_none() {
                let now = level.game_time(&*host).unwrap_or(0) as u64;
                let id = logistics::random_uuid(now ^ ((event.pos[0] as u64) << 32) ^ event.pos[2] as u64);
                data.insert(super::link::FREQ.into(), uuid_tag(id));
                changed = true;
            }
            // `PackagerLinkBlock.setPlacedBy`: the placer owns a new network.
            if item == super::link::STOCK_LINK
                && let Some(p) = event.placer
            {
                data.insert(super::link::PLACED_BY.into(), uuid_tag(p.uuid()));
                changed = true;
            }
            if changed {
                let _ = e.replace_data(host, data);
            }
        }
        if item == super::link::STOCK_LINK {
            super::link::CHANGED.lock().unwrap().push((level.dimension_id().to_owned(), event.pos));
        }
        if item == super::requester::REQUESTER {
            super::requester::placed(host, level, event.pos, event.placer, event.stack);
        }
        if let Some(p) = event.placer {
            let key = if tuned { "logistically_linked.connected" } else { "logistically_linked.new_network_started" };
            if item != super::requester::REQUESTER || super::order::AutoRequest::read(&*host, event.stack).is_none() {
                let _ = p.action_bar(host, crate::ui::lang(key));
            }
        }
    }

    /// `appendHoverText`: "Linked to a network" and how to clear it; a programmed requester
    /// lists its order instead.
    fn tooltip(&self, host: &dyn mod_api::ClientHost, event: &mut TooltipEvent<'_>) {
        if !is_tuned(event.stack) {
            return;
        }
        let gold = crate::ui::colored(crate::ui::lang("logistically_linked.tooltip"), 0xFFAA00, false);
        event.lines.push((gold, u32::MAX));
        let programmed = event.stack.item().id(host) == super::requester::REQUESTER
            && component(event.stack, super::order::AUTO_REQUEST_DATA).is_some();
        if programmed {
            if let Some(data) = super::order::AutoRequest::read(host, event.stack) {
                for b in &data.order.stacks {
                    let name = b.stack.display_name(host).unwrap_or_else(|| Text::literal(b.stack.item().id(host)));
                    let line = name.append(Text::literal(format!(" x{}", b.count)));
                    event.lines.push((crate::ui::colored(line, 0xAAAAAA, false), u32::MAX));
                }
            }
            let clear = crate::ui::colored(crate::ui::lang("logistically_linked.tooltip_clear"), 0x555555, false);
            event.lines.push((clear, u32::MAX));
        } else {
            let clear = crate::ui::colored(crate::ui::lang("logistically_linked.tooltip_clear"), 0xAAAAAA, false);
            event.lines.push((clear, u32::MAX));
        }
    }
}

/// Whether `hand` holds a linked block item (for the requester's click).
pub fn holds_link_item(host: &dyn Host, stack: Option<&ItemStack>) -> bool {
    stack.is_some_and(|s| be_type(&s.item().id(host)).is_some())
}
