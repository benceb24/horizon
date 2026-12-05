//! The `player_desired_pose` hook: declarations the mod API generator reads (see `hooks/mod.rs`).

pub trait Hooks {
    /// The player's pose update (`Player.updatePlayerPose`) picked the pose it wants
    /// (`Player.getDesiredPose`): `pose` arrives as vanilla's, standing or crouching, and a mod may
    /// change it, so a mod can make a player crawl (`Pose::Swimming`) on open ground. Vanilla's
    /// fit checks follow the answer as they follow its own pick: a pose that doesn't fit falls back
    /// to crouching, then crawling, and a crawling player stands up only where standing fits.
    /// `entity` is the player's id. Asked only when vanilla wants standing or crouching and the
    /// player isn't flying, a spectator or a passenger; a pose a player never takes stands. Fires
    /// on both sides, the client's own prediction and the server's copy of each player, with the
    /// loop `context` of the side that ticks the player: register the mod on both, and answer the
    /// same on both so the client's box and the server's agree. Beyond NeoForge: there is no
    /// counterpart. Diverges from upstream: new hook.
    #[notes = r#"## Player desired pose

- **`player_desired_pose(context, entity, pose)`**: edit the pose `Player.updatePlayerPose` wants for the player before vanilla's fit checks, so a mod can make a player crawl (`Pose::Swimming`) on demand, without the trapdoor trick. It is asked only when vanilla wants `Standing` or `Crouching` and the player is not flying, a spectator or a passenger; sleeping, swimming, gliding and Riptide's spin keep their pose. The fit checks after it are vanilla's: a pose that doesn't fit falls back to crouching, then crawling, and a crawling player stands back up only where standing fits. It fires on both sides (the client's prediction and replayed ticks, and the server's copy of every player) with the loop `context` of the side that ticks the player, so a mod registers on both and gives both the same answer: the server's box is the one it checks moves with, and the pose it sends other players. With no listener the cost is one `listened` branch per pose update. Beyond NeoForge (no counterpart); Diverges from upstream: new hook."#]
    #[hook(
        side = "both",
        contract = "listen",
        context = "loop",
        cancellable = false,
        version = 2,
        target = "horizon_client_lib::motion::native_player_desired_pose",
        neoforge = "none (vanilla Player.getDesiredPose; NeoForge adds no event or extension for it)"
    )]
    fn player_desired_pose();
}
