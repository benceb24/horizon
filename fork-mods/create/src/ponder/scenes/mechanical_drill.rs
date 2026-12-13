//! Create's `MechanicalDrillScenes`, transliterated call for call (see `status/p3.md`, `status/p4a.md`).

#![allow(non_snake_case, unused_mut, unused_variables, unused_assignments, unused_parens, clippy::all)]

use crate::ponder::prelude::*;

pub fn breaker(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("mechanical_drill", "Breaking Blocks with the Mechanical Drill");
      scene.configure_base_plate(0, 0, 5);
      scene.world().set_kinetic_speed(util.layer(0), -8.0);
      scene.world().set_kinetic_speed(util.layer(1), 16.0);
      scene.world().show_section(util.layer(0), Dir::Up);
      scene.idle(5);
      scene.world().show_section(util.from_to(4, 1, 2, 5, 1, 2), Dir::Down);
      scene.idle(10);
      scene.world().show_section(util.position(3, 1, 2), Dir::East);
      scene.idle(20);
      let mut breakingPos = util.at(2, 1, 2);
      scene.world().show_section(util.position(2, 1, 2), Dir::Down);
      scene.idle(5);

      for i in 0..10 {
         scene.idle(10);
         scene.world().increment_block_breaking_progress(breakingPos);
         if i == 1 {
            scene.overlay()
               .show_text(80)
               .attach_key_frame()
               .place_near_target()
               .point_at(util.top_of(breakingPos))
               .text("When given Rotational Force, a Mechanical Drill will break blocks directly in front of it");
         }
      }

      scene.world().hide_section(util.position_at(breakingPos), Dir::Up);
      let mut plankEntity = scene.world()
         .create_item_entity(util.center_of(breakingPos), util.of(0.0, 0.1, 0.0), item("minecraft:oak_planks"));
      scene.idle(20);
      scene.idle(15);
      scene.world().discard_entity(plankEntity);
      scene.world().modify_kinetic_speed(util.everywhere(), |f| 4.0 * f);
      scene.effects().rotation_speed_indicator(offset(breakingPos, Dir::East, 3));
      scene.idle(5);
      scene.world().set_block(breakingPos, State::new("minecraft:oak_planks"), false);
      scene.world().show_section(util.position_at(breakingPos), Dir::Down);
      scene.idle(5);

      for ix in 0..10 {
         scene.idle(3);
         scene.world().increment_block_breaking_progress(breakingPos);
         if ix == 2 {
            scene.overlay()
               .show_text(80)
               .attach_key_frame()
               .place_near_target()
               .point_at(util.top_of(offset(breakingPos, Dir::East, 1)))
               .text("Its mining speed depends on the Rotational Input");
         }
      }

      scene.world().create_item_entity(util.center_of(breakingPos), util.of(0.0, 0.1, 0.0), item("minecraft:oak_planks"));
      scene.idle(50);
}

pub fn contraption(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("mechanical_drill_contraption", "Using Mechanical Drills on Contraptions");
      scene.configure_base_plate(0, 0, 6);
      scene.world().show_section(util.layer(0), Dir::Up);
      let mut kinetics = util.from_to(5, 1, 2, 5, 1, 6);
      scene.idle(5);
      let mut pistonHead = scene.world().show_independent_section(util.from_to(5, 1, 1, 7, 1, 1), Dir::Down);
      scene.world().move_section(pistonHead, util.of(0.0, 0.0, 1.0), 0);
      scene.world().show_section(kinetics.clone(), Dir::Down);
      scene.idle(5);
      let mut contraption = scene.world().show_independent_section(util.from_to(4, 2, 3, 4, 1, 2), Dir::Down);
      scene.idle(5);
      scene.world().show_section_and_merge(util.position(3, 1, 3), Dir::East, contraption);
      scene.idle(5);
      scene.world().show_section_and_merge(util.position(3, 1, 2), Dir::East, contraption);
      scene.world().show_section_and_merge(util.position(3, 2, 3), Dir::East, contraption);
      scene.idle(5);
      scene.world().show_section_and_merge(util.position(3, 2, 2), Dir::East, contraption);
      scene.overlay()
         .show_text(60)
         .attach_key_frame()
         .place_near_target()
         .point_at(util.top_of(util.at(3, 2, 3)))
         .text("Whenever Drills are moved as part of an animated Contraption...");
      scene.idle(70);
      let mut drills = util.from_to(3, 1, 2, 3, 2, 3);
      let mut planks = util.from_to(1, 1, 2, 1, 2, 3);
      scene.world().show_section(planks.clone(), Dir::Down);
      scene.world().set_kinetic_speed(util.position(4, 0, 6), -8.0);
      scene.world().set_kinetic_speed(kinetics.clone(), 16.0);
      scene.world().set_kinetic_speed(drills.clone(), 16.0);
      scene.world().move_section(pistonHead, util.of(-1.0, 0.0, 0.0), 20);
      scene.world().move_section(contraption, util.of(-1.0, 0.0, 0.0), 20);
      scene.idle(20);
      scene.world().set_kinetic_speed(drills.clone(), 64.0);
      let mut p1 = util.at(1, 1, 2);
      let mut p2 = util.at(1, 1, 3);
      let mut p3 = util.at(1, 2, 2);
      let mut p4 = util.at(1, 2, 3);

      for i in 0..10 {
         scene.idle(3);
         scene.world().increment_block_breaking_progress(p1);
         scene.world().increment_block_breaking_progress(p2);
         scene.world().increment_block_breaking_progress(p3);
         scene.world().increment_block_breaking_progress(p4);
         if i == 2 {
            scene.overlay().show_text(80).place_near_target().point_at(util.top_of(p3)).text("...they will break blocks the contraption runs them into");
         }
      }

      let mut m = util.of(-0.1, 0.0, 0.0);
      let mut itm = item("minecraft:oak_planks");
      scene.world().create_item_entity(util.center_of(p1), m, itm.clone());
      scene.world().create_item_entity(util.center_of(p2), m, itm.clone());
      scene.world().create_item_entity(util.center_of(p3), m, itm.clone());
      scene.world().create_item_entity(util.center_of(p4), m, itm.clone());
      scene.world().set_kinetic_speed(drills.clone(), 16.0);
      scene.world().move_section(pistonHead, util.of(-1.0, 0.0, 0.0), 20);
      scene.world().move_section(contraption, util.of(-1.0, 0.0, 0.0), 20);
      scene.idle(20);
      scene.world().set_kinetic_speed(drills.clone(), 0.0);
      scene.idle(20);
      scene.world().modify_kinetic_speed(util.everywhere(), |f| -f);
      scene.world().move_section(pistonHead, util.of(2.0, 0.0, 0.0), 40);
      scene.world().move_section(contraption, util.of(2.0, 0.0, 0.0), 40);
      scene.world().hide_section(planks.clone(), Dir::Up);
      scene.idle(40);
      scene.world().set_blocks(planks.clone(), State::new("minecraft:oak_planks"), false);
      scene.world().discard_items();
      scene.world().glue_block_onto(util.at(4, 3, 2), Dir::Down, contraption);
      scene.overlay()
         .show_text(60)
         .attach_key_frame()
         .place_near_target()
         .point_at(util.block_surface(util.at(4, 3, 2), Dir::West))
         .shared_text("storage_on_contraption");
      scene.idle(70);
      scene.world().show_section(planks.clone(), Dir::Down);
      scene.world().modify_kinetic_speed(util.everywhere(), |f| -f);
      scene.world().set_kinetic_speed(drills.clone(), 16.0);
      scene.world().move_section(pistonHead, util.of(-1.0, 0.0, 0.0), 20);
      scene.world().move_section(contraption, util.of(-1.0, 0.0, 0.0), 20);
      scene.idle(20);
      scene.world().set_kinetic_speed(drills.clone(), 64.0);

      for ix in 0..10 {
         scene.idle(3);
         scene.world().increment_block_breaking_progress(p1);
         scene.world().increment_block_breaking_progress(p2);
         scene.world().increment_block_breaking_progress(p3);
         scene.world().increment_block_breaking_progress(p4);
      }

      scene.world().set_kinetic_speed(drills.clone(), 16.0);
      scene.world().move_section(pistonHead, util.of(-1.0, 0.0, 0.0), 20);
      scene.world().move_section(contraption, util.of(-1.0, 0.0, 0.0), 20);
      scene.idle(20);
      scene.world().set_kinetic_speed(drills.clone(), 0.0);
      scene.idle(10);
      scene.overlay().show_controls(util.top_of_xyz(2, 3, 2), Pointing::Down, 60).with_item(item("minecraft:oak_planks"));
      scene.idle(20);
}

/// `AllCreatePonderScenes.register`, the `MechanicalDrillScenes` part.
pub fn register(r: &mut Registry) {
      r.for_components(&["mechanical_drill"])
         .add_story_board("mechanical_drill/breaker", breaker, &[KINETIC_APPLIANCES])
         .add_story_board("mechanical_drill/contraption", contraption, &[CONTRAPTION_ACTOR]);
}
