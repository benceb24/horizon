use super::*;
use mod_api::ModBlockEntity;

/// `HORIZON_WASM_CALL_LOG_MS`: mod block entity ticks at least this long are logged with their
/// block and position (the wasm runtime logs the call itself, without them).
fn slow_tick_threshold() -> Option<u64> {
    static THRESHOLD: std::sync::OnceLock<Option<u64>> = std::sync::OnceLock::new();
    *THRESHOLD.get_or_init(|| std::env::var("HORIZON_WASM_CALL_LOG_MS").ok()?.trim().parse().ok())
}

impl Game<'_> {
    /// Tick the existing individual block entity moment. Unchosen replies use full write-back.
    pub(in crate::game) fn native_block_entity_tick(
        &mut self,
        reply: &mut mod_api::BlockEntityTickReply,
        pos: [i32; 3],
        entity: &mut ModBlockEntity,
    ) {
        self.fire_block_entity_tick(reply, pos, entity);
    }

    /// The tick of the mod block entity at `pos`.
    pub(in crate::game) fn tick_mod_block_entity_loaded(&mut self, pos: Pos) {
        let Some(BlockEntity::Mod(m)) = self.world.block_entities.get_mut(&pos) else {
            return;
        };
        let mut taken = std::mem::take(&mut **m);
        let placeholder_identity = m.revision().identity();
        let state = self.world.block(pos.0, pos.1, pos.2).0;
        let slots = self
            .world
            .block_entities
            .mod_container(state)
            .map_or(0, |c| c.slots);
        let mut items = taken.items.clone();
        if items.len() < slots {
            items.resize(slots, None);
        }
        let keeps_contents = self
            .pack
            .assets
            .registry
            .state(horizon_world::registry::BlockStateId(state))
            .is_some_and(|block| {
                mod_api::__private::parts_installation::block_container_keeps_contents(&block.name)
            });
        let parent = (
            self.block_entity_tick_key
                .replace(crate::game::block_entity_tick_items::Key {
                    pos,
                    placeholder_identity,
                    failure_generation: self.wasm_dispatch_failures.get(),
                    transaction_depth: self.transactions.len(),
                    unbalanced: false,
                    keeps_contents,
                }),
            self.block_entity_tick_items.take(),
        );
        let started = slow_tick_threshold().map(|limit| (limit, std::time::Instant::now()));
        let changed = self.api_block_entity_tick([pos.0, pos.1, pos.2], &mut taken, slots);
        if let Some((limit, started)) = started
            && started.elapsed().as_millis() >= u128::from(limit)
        {
            let block = self
                .pack
                .assets
                .registry
                .state(horizon_world::registry::BlockStateId(state))
                .map_or_else(String::new, |block| block.name.to_string());
            log::warn!(
                "slow mod block entity tick: {block} at {} {} {} took {} ms",
                pos.0,
                pos.1,
                pos.2,
                started.elapsed().as_millis()
            );
        }
        self.finish_tick_item_writeback(pos, taken, &items, parent, changed);
    }

    /// Restore only this tick's original placeholder, with no tick-only effects.
    pub(in crate::game) fn restore_unchanged_tick(&mut self, pos: Pos, taken: EngineBlockEntity) {
        if let Some(BlockEntity::Mod(entity)) = self.world.block_entities.get_mut(&pos)
            && self.block_entity_tick_key.is_some_and(|key| {
                key.pos == pos
                    && entity.id().is_empty()
                    && entity.revision().identity() == key.placeholder_identity
            })
        {
            **entity = taken;
        } else {
            self.drop_unreturned_tick_contents(pos, taken);
        }
    }

    /// A call removed or replaced its holder: a replacing write. Its container's stacks
    /// scatter, unless this is the holder's own tick and the block it began on keeps them
    /// (`block_container_keeps_contents`): then they go with the block entity, as for any
    /// removal that drops nothing.
    pub(in crate::game) fn drop_unreturned_tick_contents(
        &mut self,
        pos: Pos,
        taken: EngineBlockEntity,
    ) {
        if self
            .block_entity_tick_key
            .is_some_and(|key| key.pos == pos && key.keeps_contents)
        {
            return;
        }
        self.drop_unreturned_mod_contents(pos, taken);
    }
}
