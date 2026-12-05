//! A real native trait mod answering `player_desired_pose`, driven by the prepared game's pose
//! update on each side: the client's own prediction and the server's copy of a player.
use super::Game;
use super::native_entity_refs::tests::{with_client_game, with_game};
use horizon_client::{
    chunk::Chunk,
    motion::{MotionWorld, PlayerMotion},
    pose::Pose,
};
use horizon_core::geometry::Vec3;
use mod_api::{Hooks, LoopContext, LoopSide, ModEntry, PlayerDesiredPoseEvent};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Crawl's answer: the player wants to crawl while `CRAWL` is set.
struct Crawl {
    side: LoopSide,
}

static CRAWL: AtomicBool = AtomicBool::new(false);

#[mod_api::__subscriptions]
impl Hooks for Crawl {
    fn player_desired_pose(
        &self,
        context: &dyn LoopContext,
        event: &mut PlayerDesiredPoseEvent<'_>,
    ) {
        assert_eq!(context.side(), self.side);
        assert_eq!(event.entity, 47);
        assert!(matches!(
            *event.pose,
            mod_api::Pose::Standing | mod_api::Pose::Crouching
        ));
        if CRAWL.load(Ordering::Relaxed) {
            *event.pose = mod_api::Pose::Swimming;
        }
    }
}

/// The poses a player takes, one pose update each: on open ground, crawling, standing up, under
/// a one-block ceiling (crawling on, then off: no room to stand), and flying with the crawl on.
fn poses(game: &mut Game<'_>, side: LoopSide) -> Vec<(Pose, f32)> {
    game.world
        .chunks
        .insert((0, 0), Arc::new(Chunk::empty(0, 0)));
    let stone = game
        .pack
        .assets
        .registry
        .default_state("minecraft:stone")
        .unwrap();
    for x in 0..16 {
        for z in 0..16 {
            game.world.set(x, 64, z, stone).unwrap();
        }
    }
    // A one-block gap: the ceiling over x 8..16 starts at y 66.
    for x in 8..16 {
        for z in 0..16 {
            game.world.set(x, 66, z, stone).unwrap();
        }
    }
    let mut player = PlayerMotion::new(game.motion, Vec3::new(3.5, 65.0, 3.5)).unwrap();
    player.entity_id = 47;
    player.client_side = side == LoopSide::Client;
    game.player = Some(player);
    let player = game.player.as_mut().unwrap();
    let mut world = MotionWorld {
        entities: &[],
        player,
        scene: &mut game.world,
        assets: &game.pack.assets,
        collision_binding: game.collision,
        resources: game.motion,
        health: &game.health_resources,
        tag_items: Some(game.res.items()),
        loop_context: &game.loop_context,
        damage_hooks: &game.damage_hooks,
        block_registries: Some(&game.ui.registries),
    };
    let mut seen = Vec::new();
    let mut step = |world: &mut MotionWorld<'_, '_, '_>, crawl: bool| {
        CRAWL.store(crawl, Ordering::Relaxed);
        if side == LoopSide::Server {
            world.server_player_pose_tick().unwrap();
        } else {
            world.update_player_pose().unwrap();
        }
        seen.push((world.player.pose, world.player.dimensions.height));
    };
    step(&mut world, false);
    step(&mut world, true);
    step(&mut world, false);
    // Crawl under the ceiling, then let go: there is no room to stand.
    step(&mut world, true);
    world.player.position = Vec3::new(11.5, 65.0, 3.5);
    step(&mut world, true);
    step(&mut world, false);
    // Back in the open, flying: the crawl isn't asked for.
    world.player.position = Vec3::new(3.5, 65.0, 3.5);
    world.player.flying = true;
    step(&mut world, true);
    CRAWL.store(false, Ordering::Relaxed);
    seen
}

fn exercise(game: &mut Game<'_>, side: LoopSide) {
    let run = |game: &mut Game<'_>, enabled| {
        let mods = if enabled {
            vec![ModEntry::new("crawl", Box::new(Crawl { side }))]
        } else {
            vec![]
        };
        mod_platform::testing::with_mods(mods.into(), || poses(game, side))
    };
    let stand = (Pose::Standing, 1.8);
    let crawl = (Pose::Swimming, 0.6);
    // Without the mod only the gap makes the player crawl (vanilla's fit check).
    assert_eq!(
        run(game, false),
        vec![stand, stand, stand, stand, crawl, crawl, stand],
        "{side:?}"
    );
    assert_eq!(
        run(game, true),
        vec![stand, crawl, stand, crawl, crawl, crawl, stand],
        "{side:?}"
    );
}

#[test]
#[ignore = "daily"]
fn a_mod_makes_the_player_crawl_on_open_ground_on_both_sides() {
    crate::entry::install_client_hooks();
    with_client_game(|game| exercise(game, LoopSide::Client));
    with_game(|game| exercise(game, LoopSide::Server));
}
