//! The `block_animate_tick` hook: declarations the mod API generator reads (see `hooks/mod.rs`).

pub trait Hooks {
    /// `Block.animateTick` for a mod block, on the window's client: the ambient effects a block
    /// shows by itself (smoke over a lit burner, a crackle now and then, drips). Heard where
    /// vanilla's `ClientLevel.animateTick` picks the block: each client tick, 667 random blocks
    /// within 16 and 667 within 32 of the camera's block, nearer ones more often, so a block is
    /// heard about as often as a vanilla torch. Spawn particles with `host.add_particle` and
    /// sounds with the client host. Heard after the tick's vanilla animate effects, once per
    /// pick (a block picked twice is heard twice). Only states a part listens to are recorded;
    /// with no such part, the picks cost nothing more. Not in screen scenes. Diverges from
    /// upstream: new hook.
    #[hook(
        side = "client",
        contract = "listen",
        scope = "block",
        key = "state",
        neoforge = "none (vanilla Block.animateTick; NeoForge adds no event or extension for it)"
    )]
    fn block_animate_tick();
}
