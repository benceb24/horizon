//! Create's `DrainScenes` (P4b), transliterated (see `status/p3.md`).
#![allow(non_snake_case, unused_mut, unused_variables, unused_imports, unused_parens, clippy::all)]

use crate::ponder::prelude::*;

pub fn emptying(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("item_drain", "Emptying Fluid Containers using Item Drains");
      scene.world().import_create_fluids();
      scene.configure_base_plate(0, 0, 5);
      scene.show_base_plate();
      scene.idle(5);
      let mut drain = util.position(3, 1, 2);
      let mut drainPos = util.at(3, 1, 2);
      let mut pipes = util.from_to(3, 1, 3, 3, 1, 4).add(util.from_to(3, 2, 4, 2, 2, 4));
      let mut tank = util.from_to(1, 1, 4, 1, 3, 4);
      let mut largeCog = util.position(1, 0, 5);
      let mut kinetics = util.from_to(2, 1, 3, 2, 1, 5);
      let mut belt = util.from_to(2, 1, 2, 1, 1, 2);
      let mut beltPos = util.at(1, 1, 2);
      let mut drainLink = scene.world().show_independent_section(drain.clone(), Dir::Down);
      scene.world().move_section(drainLink, util.of(-1.0, 0.0, 0.0), 0);
      scene.idle(10);
      scene.overlay()
         .show_text(40)
         .text("Item Drains can extract fluids from items")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.block_surface(offset(drainPos, Dir::West, 1), Dir::Up));
      scene.idle(50);
      let mut lavaBucket = item("minecraft:lava_bucket");
      scene.overlay().show_controls(util.block_surface(offset(drainPos, Dir::West, 1), Dir::Up), Pointing::Down, 40).right_click().with_item(lavaBucket.clone());
      scene.idle(7);
      scene.world().set_fluid(util.position_at(drainPos), "Fluids", "minecraft:lava", 1000);
      scene.idle(10);
      scene.overlay()
         .show_text(50)
         .text("Right-click it to pour fluids from your held item into it")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.block_surface(offset(drainPos, Dir::West, 1), Dir::West));
      scene.idle(60);
      scene.world().set_fluid(util.position_at(drainPos), "Fluids", "minecraft:lava", 500);
      scene.world().move_section(drainLink, util.of(1.0, 0.0, 0.0), 7);
      scene.world().show_section(largeCog.clone(), Dir::Up);
      scene.idle(3);
      scene.world().show_section(kinetics.clone(), Dir::North);
      scene.idle(4);
      scene.world().show_section(belt.clone(), Dir::South);
      scene.idle(10);
      scene.overlay()
         .show_text(40)
         .text("When items are inserted from the side...")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.top_of(util.at(2, 1, 2)));
      scene.idle(40);
      scene.overlay().show_controls(util.top_of(beltPos), Pointing::Down, 20).with_item(lavaBucket.clone());
      scene.idle(7);
      scene.world().create_item_on_belt(beltPos, Dir::North, lavaBucket.clone());
      scene.idle(30);
      scene.overlay()
         .show_text(60)
         .text("...they roll across, emptying out their contained fluid")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.top_of(drainPos));
      scene.idle(40);
      scene.world().show_section(tank.clone(), Dir::Down);
      scene.idle(5);
      scene.world().show_section(pipes.clone(), Dir::North);
      scene.idle(20);
      scene.overlay()
         .show_text(90)
         .text("Pipe Networks can now pull the fluid from the drains' internal buffer")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.top_of(util.at(3, 1, 3)));
      scene.idle(50);
      scene.mark_as_finished();
      scene.idle(50);

      for i in 0..5 {
         scene.world().create_item_on_belt(beltPos, Dir::North, lavaBucket.clone());
         scene.idle(30);
      }
}


pub fn register(r: &mut Registry) {
    r.for_components(&["item_drain"]).add_story_board("item_drain", emptying, &[FLUIDS]);
}
