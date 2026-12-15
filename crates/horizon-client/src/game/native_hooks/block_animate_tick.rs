use super::*;

impl Game<'_> {
    /// `Block.animateTick` of the mod block `state` at `pos`, picked by this client tick's
    /// `ClientLevel.animateTick` (`render_tick`). Delivered after the vanilla effects, with a
    /// `&mut dyn ClientHost`.
    pub(in crate::game) fn native_block_animate_tick(
        &mut self,
        state: BlockStateId,
        pos: BlockPos,
    ) {
        self.fire_block_animate_tick(state, pos);
    }
}
