//! Host method declarations; access defaults and game forwarders are generated.
#![allow(unused_variables)]
use crate::*;
/// The server host's methods of the `moving_structures` area, implemented by the game and reached through [`ServerHost`].
#[horizon_mod_api_macros::host_area]
pub trait MovingStructuresServerHost {
    /// Side: server.
    /// Takes `assembly.blocks` out of `level` into one moving structure (Create's
    /// `Contraption.assemble` and `removeBlocksFromWorld`) and numbers it. Each position's
    /// state and block entity data are kept; air is left out. The blocks are removed as a
    /// piston moves them (no drops, no block entity contents spilled, `UPDATE_MOVE_BY_PISTON`),
    /// so their neighbours hear the change once all of them are gone. The structure starts with
    /// its pivot at `anchor + pivot`, unturned, still. Every Horizon client near it is sent it
    /// at the end of the server's tick, draws it, and collides with it. It is saved with the
    /// world. Refused with nothing changed: not on a server ([`MovingStructureError::Unavailable`]),
    /// a stale handle, a level that is not the one being ticked (`LevelNotActive`: call from a
    /// hook of that level), no block but air (`Empty`), more than
    /// [`MOVING_STRUCTURE_MAX_BLOCKS`] blocks, a block more than [`MOVING_STRUCTURE_MAX_REACH`]
    /// from the anchor, a position not loaded or outside the build height, a full level, or a
    /// pivot that is not finite. API @API:moving_structures@.
    #[access(WorldOnly)]
    fn assemble_structure(
        &mut self,
        level: LevelRef,
        assembly: &StructureAssembly,
    ) -> Result<MovingStructureId, MovingStructureError>;
    /// Side: server.
    /// Puts structure `id`'s blocks back into its level (Create's `Contraption.addBlocksToWorld`):
    /// its turn snapped to the nearest quarter turns ([`nearest_quarter_turns`]) and its pivot's
    /// position rounded to the nearest whole-block offset, each state turned with it (vanilla's
    /// `BlockState.rotate` about y, the `facing`, `axis` and `half` properties about x and z), its
    /// block entity data loaded back. A block already in its place is broken (with its drops)
    /// first; where that block is unbreakable, or has a collision box the carried block lacks,
    /// the carried block is dropped there as its loot instead. The
    /// structure is gone after; clients forget it. Refused with nothing changed for an unknown
    /// id, off a server, and while its level is not the one being ticked (`LevelNotActive`).
    #[access(WorldOnly)]
    fn disassemble_structure(
        &mut self,
        id: MovingStructureId,
    ) -> Result<DisassemblyReport, MovingStructureError>;
    /// Side: server.
    /// Takes structure `id` away without putting its blocks back, and gives them (as
    /// [`Self::structure_blocks`] lists them): Create's minecart contraption item keeps a
    /// picked-up contraption this way (`MinecartContraptionItem.create`). Clients forget it; its
    /// seat goes with it. Refused as `disassemble_structure`.
    #[access(WorldOnly)]
    fn remove_structure(
        &mut self,
        id: MovingStructureId,
    ) -> Result<Vec<CarriedBlock>, MovingStructureError>;
    /// Side: server.
    /// Makes a moving structure in `level` from `blocks` (positions relative to
    /// `assembly.anchor`) without taking anything out of the level: a contraption put back from
    /// an item (`MinecartContraptionItem.addContraptionToMinecart`). `assembly`'s kind, data and
    /// pivot are used, its `blocks` are not. It starts as `assemble_structure`'s do, with its
    /// pivot at `anchor + pivot`, unturned, still. Refused as `assemble_structure` (no block is
    /// `Empty`, a block past the reach is `TooFar`).
    #[access(WorldOnly)]
    fn restore_structure(
        &mut self,
        level: LevelRef,
        assembly: &StructureAssembly,
        blocks: &[CarriedBlock],
    ) -> Result<MovingStructureId, MovingStructureError>;
    /// Side: server.
    /// Moves structure `id` to `pose` now. Clients draw it moving there smoothly over the tick,
    /// and what stands on it is carried. A mod that drives a structure (a bearing's angle, a
    /// piston's extension) calls this once per tick. `Unknown`, `NotFinite` (a rotation whose
    /// length is not within 1e-3 of 1 is refused, a shorter error is normalised away), or
    /// `Unavailable` off a server.
    #[access(WorldOnly)]
    fn set_structure_pose(
        &mut self,
        id: MovingStructureId,
        pose: StructurePose,
    ) -> Result<(), MovingStructureError>;
    /// Side: server.
    /// Sets how structure `id` moves by itself from the next server tick on
    /// ([`StructureMotion`]), until changed: a steady motion costs no call per tick. Refused as
    /// `set_structure_pose`.
    #[access(WorldOnly)]
    fn set_structure_motion(
        &mut self,
        id: MovingStructureId,
        motion: StructureMotion,
    ) -> Result<(), MovingStructureError>;
    /// Side: server.
    /// Replaces structure `id`'s mod data (saved with it). `Unknown` or `Unavailable`.
    #[access(WorldOnly)]
    fn set_structure_data(
        &mut self,
        id: MovingStructureId,
        data: Compound,
    ) -> Result<(), MovingStructureError>;
    /// Side: server.
    /// Replaces the block entity data of the block structure `id` carries at local `pos`
    /// (None clears it): what a moving inventory holds (Create's contraption storage, a drill
    /// filling a carried chest). It is loaded back with the block on disassembly and saved with
    /// the structure; clients aren't sent it. `Unknown` for an unknown id or no carried block
    /// at `pos`, `Unavailable` off a server.
    #[access(WorldOnly)]
    fn set_structure_block_entity(
        &mut self,
        id: MovingStructureId,
        pos: [i32; 3],
        nbt: Option<Compound>,
    ) -> Result<(), MovingStructureError>;
    /// Side: server.
    /// Replaces the state and block entity data of the block structure `id` carries at
    /// `block.pos` with `block.state` and `block.nbt` (Create's `Contraption.setBlock` through
    /// `AbstractContraptionEntity.setBlock`: a sliding door on a train opening at a station, an
    /// elevator's doors). Clients are sent the new form at the end of the tick and draw it and
    /// collide with it; the server's collision follows at once; it is saved with the structure and
    /// disassembly puts back the new state. `Unknown` for an unknown id or no carried block at
    /// `block.pos` (a structure doesn't grow), `Empty` for air (a carried block isn't taken out),
    /// `Unavailable` off a server or for a state the game doesn't know.
    #[access(WorldOnly)]
    fn set_structure_block(
        &mut self,
        id: MovingStructureId,
        block: &CarriedBlock,
    ) -> Result<(), MovingStructureError>;
    /// Side: server.
    /// Seats structure `id` on `vehicle` (None: it gets off): the vehicle then counts as ridden,
    /// as Create's contraption entity riding a minecart makes it (`isVehicle`): a cart slows as
    /// a ridden one does and takes no other rider. The structure doesn't move with it: the mod
    /// still sets its pose. Not saved with the world (the mod seats it again after a load); it
    /// ends with the structure. `Unknown` for an unknown id or a stale vehicle handle,
    /// `Unavailable` off a server.
    #[access(WorldOnly)]
    fn set_structure_vehicle(
        &mut self,
        id: MovingStructureId,
        vehicle: Option<EntityRef>,
    ) -> Result<(), MovingStructureError>;
    /// Side: server.
    /// Keeps `entity` at local point `local` of structure `id` (anchor-relative, in blocks):
    /// Create's seats on a contraption or a train carriage. After poses are set each tick (by
    /// the structure's motion and again after the level's `level_tick_post`), the server puts
    /// the entity at `pose × local`, turning nothing; what rides it rides along, and a mob
    /// riding it turns with the structure. Clients are told, and draw the entity and its riders
    /// (the window's own player too) at the structure's drawn pose each frame, so a seat never
    /// lags its structure; a player riding it turns their view with the structure
    /// (`ContraptionPlayerPassengerRotation`). The attachment is saved with the structure (by
    /// the entity's UUID) and found again when the entity loads. An entity attached elsewhere
    /// moves to this structure. It ends with `structure_detach_entity` or when the structure is
    /// disassembled or removed; the entity stays where it is then. While the entity is gone
    /// (unloaded, killed or discarded) nothing is placed and the attachment waits for its UUID,
    /// so a mod detaches an entity it killed. `Unknown` for an unknown structure, a stale or unknown
    /// entity or a player (players ride a seat instead), `NotFinite` for a local point that
    /// isn't finite, `Unavailable` off a server.
    #[access(WorldOnly)]
    fn structure_attach_entity(
        &mut self,
        id: MovingStructureId,
        entity: EntityRef,
        local: [f64; 3],
    ) -> Result<(), MovingStructureError>;
    /// Side: server.
    /// Lets `entity` go from the structure it is attached to (`structure_attach_entity`): it
    /// stays where it is. The structure it was attached to, or None when it was attached to
    /// none (and off a server).
    #[access(WorldOnly)]
    fn structure_detach_entity(&mut self, entity: EntityRef) -> Option<MovingStructureId>;
    /// Side: server.
    /// The entities attached to structure `id`, oldest first; an attached entity whose chunk
    /// isn't loaded yet is left out until it loads. Empty for an unknown id and off a server.
    #[access(WorldOnly)]
    fn structure_attached(&self, id: MovingStructureId) -> Vec<AttachedEntity>;
    /// Side: server.
    /// What the server knows of structure `id`, or None for an unknown id and off a server.
    #[access(WorldOnly)]
    fn structure_info(&self, id: MovingStructureId) -> Option<MovingStructureInfo>;
    /// Side: server.
    /// The blocks structure `id` carries, by local position (y, then z, then x), or None for
    /// an unknown id and off a server. A drill or a harvester reads them once and keeps them:
    /// they don't change while it moves.
    #[access(WorldOnly)]
    fn structure_blocks(&self, id: MovingStructureId) -> Option<Vec<CarriedBlock>>;
    /// Side: server.
    /// The structures of `level`, oldest first: after the world loads, a mod finds its own again
    /// by [`MovingStructureInfo::kind`]. Empty for a stale handle and off a server.
    #[access(WorldOnly)]
    fn level_structures(&self, level: LevelRef) -> Vec<MovingStructureId>;
}
/// The client host's methods of the `moving_structures` area, implemented by the game and reached through [`crate::ClientHost`].
#[horizon_mod_api_macros::host_area]
pub trait MovingStructuresClientHost {
    /// Side: client.
    /// The structures this client was sent (those near its player), with their pose this tick:
    /// what a client mod draws extra parts on (a drill's turning head) with
    /// [`MovingStructureInfo::to_world`]. The mod data is the server's at assembly or its last
    /// `set_structure_data`. Empty off a client and while none is near.
    #[access(WorldOnly)]
    fn client_structures(&self) -> Vec<MovingStructureInfo>;
    /// Side: client.
    /// The entities the server attached to structure `id` (`structure_attach_entity`), with
    /// where the window draws each this frame. A client mod draws or picks a seat from it.
    /// Empty for a structure this client doesn't hold, and off a client.
    #[access(WorldOnly)]
    fn client_structure_attached(&self, id: MovingStructureId) -> Vec<ClientAttachedEntity>;
}
