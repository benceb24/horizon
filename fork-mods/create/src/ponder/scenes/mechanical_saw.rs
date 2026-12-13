//! Create's `MechanicalSawScenes`, transliterated call for call (see `status/p3.md`, `status/p4a.md`).

#![allow(non_snake_case, unused_mut, unused_variables, unused_assignments, unused_parens, clippy::all)]

use crate::ponder::prelude::*;

pub fn processing(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("mechanical_saw_processing", "Processing Items on the Mechanical Saw");
      scene.configure_base_plate(0, 0, 5);
      scene.world().show_section(util.layer(0), Dir::Up);
      let mut shaftPos = util.at(2, 1, 3);
      scene.world().set_block(shaftPos, State::new("create:shaft").with("axis", "z"), false);
      let mut sawPos = util.at(2, 1, 2);
      let mut sawSelect = util.position_at(sawPos);
      scene.world().modify_block_entity_nbt(sawSelect.clone(), |nbt| put_int(nbt, "RecipeIndex", 0));
      scene.idle(5);
      scene.world().show_section(util.from_to(2, 1, 3, 2, 1, 5), Dir::Down);
      scene.idle(10);
      scene.effects().rotation_direction_indicator(shaftPos);
      scene.world().show_section(sawSelect.clone(), Dir::Down);
      scene.idle(10);
      scene.overlay()
         .show_text(50)
         .attach_key_frame()
         .text("Upward facing Mechanical Saws can process a variety of items")
         .point_at(util.block_surface(sawPos, Dir::West))
         .place_near_target();
      scene.idle(45);
      let mut log = item("minecraft:oak_log");
      let mut strippedLog = item("minecraft:stripped_oak_log");
      let mut planks = item("minecraft:oak_planks");
      let mut itemSpawn = util.center_of(offset(offset(sawPos, Dir::Up, 1), Dir::West, 1));
      let mut logItem = scene.world().create_item_entity(itemSpawn, util.of(0.0, 0.0, 0.0), log.clone());
      scene.idle(12);
      scene.overlay().show_controls(itemSpawn, Pointing::Down, 20).with_item(log.clone());
      scene.idle(10);
      scene.world().set_entity_motion(logItem, util.of(0.05, 0.2, 0.0));
      scene.idle(12);
      scene.world().discard_entity(logItem);
      scene.world().create_item_on_belt_like(sawPos, Dir::West, log.clone());
      scene.idle(50);
      logItem = scene.world().create_item_entity(vadd(util.top_of(sawPos), [0.5, -0.1, 0.0]), util.of(0.05, 0.18, 0.0), strippedLog.clone());
      scene.idle(12);
      scene.overlay().show_controls(vadd(itemSpawn, [2.0, 0.0, 0.0]), Pointing::Down, 20).with_item(strippedLog.clone());
      scene.idle(30);
      scene.overlay()
         .show_text(60)
         .attach_key_frame()
         .text("The processed item always moves against the rotational input to the saw")
         .point_at(util.block_surface(sawPos, Dir::Up))
         .place_near_target();
      scene.idle(70);
      scene.world().modify_kinetic_speed(util.everywhere(), |f| -2.0 * f);
      scene.effects().rotation_direction_indicator(shaftPos);
      scene.world().set_entity_motion(logItem, util.of(-0.05, 0.2, 0.0));
      scene.idle(12);
      scene.world().discard_entity(logItem);
      scene.world().create_item_on_belt_like(sawPos, Dir::East, strippedLog.clone());
      scene.idle(25);
      logItem = scene.world().create_item_entity(vadd(util.top_of(sawPos), [-0.5, -0.1, 0.0]), util.of(-0.05, 0.18, 0.0), planks.clone());
      scene.idle(22);
      let mut otherBelt = util.from_to(3, 1, 3, 4, 1, 2);
      let mut belt = util.from_to(0, 1, 2, 1, 1, 3);
      scene.world().set_kinetic_speed(otherBelt.clone(), 0.0);
      scene.world().set_kinetic_speed(belt.clone(), 0.0);
      scene.world().modify_kinetic_speed(util.everywhere(), |f| -f);
      scene.world().discard_entity(logItem);
      scene.world().set_block(shaftPos, State::new("create:cogwheel").with("axis", "z"), true);
      scene.idle(3);
      scene.add_keyframe();
      scene.world().multiply_kinetic_speed(util.everywhere(), 0.5);
      let mut beltSection = scene.world().show_independent_section(belt.clone(), Dir::East);
      scene.world().move_section(beltSection, util.of(0.0, 100.0, 0.0), 0);
      scene.idle(1);
      scene.world().remove_items_from_belt(util.at(1, 1, 2));
      scene.idle(1);
      scene.world().set_kinetic_speed(belt.clone(), -64.0);
      scene.idle(1);
      scene.world().move_section(beltSection, util.of(0.0, -100.0, 0.0), 0);
      scene.idle(3);
      let mut otherBeltSection = scene.world().show_independent_section(otherBelt.clone(), Dir::West);
      scene.world().move_section(otherBeltSection, util.of(0.0, 100.0, 0.0), 0);
      scene.idle(1);
      scene.world().remove_items_from_belt(util.at(3, 1, 2));
      scene.idle(1);
      scene.world().set_kinetic_speed(otherBelt.clone(), -64.0);
      scene.idle(1);
      scene.world().move_section(otherBeltSection, util.of(0.0, -100.0, 0.0), 0);
      scene.idle(3);
      let mut stone = item("minecraft:stone");
      let mut firstBelt = util.at(0, 1, 2);
      scene.overlay()
         .show_text(60)
         .text("Saws can work in-line with Mechanical Belts")
         .point_at(util.block_surface(firstBelt, Dir::West))
         .place_near_target();
      scene.idle(40);
      scene.world().create_item_on_belt(firstBelt, Dir::West, stone.clone());
      scene.idle(40);
      let mut filter = util.of(2.5, 1.8125, 2.3125);
      scene.overlay().show_filter_slot_input_side(filter, Dir::Up, 80);
      scene.overlay()
         .show_text(80)
         .attach_key_frame()
         .text("When an ingredient has multiple possible outcomes, the filter slot can specify it")
         .point_at(filter)
         .place_near_target();
      scene.idle(90);
      let mut bricks = item("minecraft:stone_bricks");
      scene.overlay().show_controls(filter, Pointing::Down, 30).with_item(bricks.clone());
      scene.world().discard_items();
      scene.idle(7);
      scene.world().set_filter_data(util.position_at(sawPos), bricks.clone());
      scene.idle(10);
      scene.world().create_item_on_belt(firstBelt, Dir::West, stone.clone());
      scene.idle(50);
      scene.mark_as_finished();
      scene.overlay()
         .show_text(100)
         .text("Without filter, the Saw would cycle through all outcomes instead")
         .colored(Palette::Red)
         .point_at(filter)
         .place_near_target();
      scene.idle(65);
      scene.world().discard_items();
}

pub fn tree_cutting(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("mechanical_saw_breaker", "Cutting Trees with the Mechanical Saw");
      scene.configure_base_plate(0, 0, 5);
      scene.scale_scene_view(0.9);
      scene.world().set_block(util.at(2, 0, 2), State::new("minecraft:grass_block"), false);
      scene.world().show_section(util.layer(0).add(util.position(3, 1, 1)).add(util.position(1, 1, 2)), Dir::Up);
      scene.world().set_kinetic_speed(util.position(5, 0, 1), -8.0);
      scene.world().set_kinetic_speed(util.from_to(3, 1, 2, 5, 1, 2), 16.0);
      scene.idle(5);
      scene.world().show_section(util.from_to(4, 1, 2, 5, 1, 2), Dir::Down);
      scene.idle(10);
      scene.world().show_section(util.position(3, 1, 2), Dir::Down);
      scene.idle(20);
      scene.world().show_section(util.from_to(2, 1, 2, 2, 3, 2), Dir::Up);
      scene.world().show_section(util.layers_from(4), Dir::Up);
      let mut breakingPos = util.at(2, 1, 2);
      scene.idle(5);

      for i in 0..10 {
         scene.idle(10);
         scene.world().increment_block_breaking_progress(breakingPos);
         if i == 1 {
            scene.overlay()
               .show_text(80)
               .attach_key_frame()
               .place_near_target()
               .point_at(util.block_surface(breakingPos, Dir::West))
               .text("When given Rotational Force, a Mechanical Saw will cut trees directly in front of it");
         }
      }

      scene.world().replace_blocks(util.from_to(2, 2, 2, 2, 6, 2), State::new("minecraft:air"), true);
      scene.world().destroy_block(util.at(3, 5, 0));
      scene.world().destroy_block(util.at(0, 4, 1));
      scene.world().destroy_block(util.at(2, 6, 1));
      scene.world().destroy_block(util.at(1, 4, 0));
      scene.world().destroy_block(util.at(1, 6, 2));
      scene.world().destroy_block(util.at(1, 5, 3));
      scene.world().destroy_block(util.at(0, 4, 3));
      scene.world().replace_blocks(util.layers_from(4), State::new("minecraft:air"), false);

      for ix in 0..5 {
         let mut dropPos = util.center_of(offset(breakingPos, Dir::Up, ix));
         let mut distance = dist(dropPos, util.center_of(breakingPos));
         scene.world().create_item_entity(dropPos, util.of((-distance / 20.0), 0.0, 0.0), item("minecraft:oak_log"));
      }

      scene.idle(35);
      scene.world().destroy_block(util.at(1, 1, 2));
      scene.world().hide_section(util.layers_from(2).add(util.from_to(2, 1, 2, 1, 1, 3)), Dir::Up);
      scene.world().discard_items();
      scene.idle(15);
      scene.world().set_blocks(util.from_to(2, 1, 2, 1, 20, 3), State::new("minecraft:jungle_log"), false);
      scene.world().show_section(util.layers_from(2).add(util.from_to(2, 1, 2, 1, 1, 3)), Dir::Up);
      scene.idle(15);
      scene.world().hide_section(util.from_to(2, 1, 2, 1, 1, 3).substract(util.position_at(breakingPos)), Dir::West);
      scene.idle(10);
      scene.overlay()
         .show_outline_with_text(util.position_at(breakingPos), 90)
         .attach_key_frame()
         .colored(Palette::Green)
         .place_near_target()
         .text("In order to cut the tree fully, the Saw has to break the last block connecting it to the ground");
      scene.idle(25);

      for ix in 0..10 {
         scene.idle(10);
         scene.world().increment_block_breaking_progress(breakingPos);
      }

      for ix in 0..30 {
         scene.world().replace_blocks(util.from_to(2, ix + 1, 2, 1, ix + 1, 3), State::new("minecraft:air"), true);

         for x in 1..=2 {
            for z in 2..=3 {
               let mut dropPos = util.center_of_xyz(x, ix + 1, z);
               let mut distance = dist(dropPos, util.center_of(breakingPos));
               scene.world().create_item_entity(dropPos, util.of((-distance / 20.0), 0.0, 0.0), item("minecraft:jungle_log"));
            }
         }

         scene.idle(1);
      }
}

pub fn contraption(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("mechanical_saw_contraption", "Using Mechanical Saws on Contraptions");
      scene.configure_base_plate(1, 0, 6);
      scene.scale_scene_view(0.9);
      scene.world().set_block(util.at(2, 0, 3), State::new("minecraft:grass_block"), false);
      scene.world()
         .show_section(
            util.layer(0).add(util.position(3, 1, 1)).add(util.position(1, 1, 2)).add(util.position(2, 1, 4)), Dir::Up
         );
      let mut kinetics = util.from_to(6, 1, 2, 6, 1, 6);
      scene.idle(5);
      let mut pistonHead = scene.world().show_independent_section(util.from_to(6, 1, 1, 8, 1, 1), Dir::Down);
      scene.world().move_section(pistonHead, util.of(0.0, 0.0, 1.0), 0);
      scene.world().show_section(kinetics.clone(), Dir::Down);
      scene.idle(5);
      let mut contraption = scene.world().show_independent_section(util.from_to(5, 1, 3, 5, 1, 2), Dir::Down);
      scene.idle(5);
      scene.world().show_section_and_merge(util.position(4, 1, 3), Dir::East, contraption);
      scene.idle(5);
      scene.world().show_section_and_merge(util.position(4, 1, 2), Dir::East, contraption);
      scene.idle(5);
      scene.overlay()
         .show_text(60)
         .attach_key_frame()
         .place_near_target()
         .point_at(util.top_of(util.at(4, 1, 3)))
         .text("Whenever Saws are moved as part of an animated Contraption...");
      scene.idle(70);
      let mut saws = util.from_to(4, 1, 2, 4, 1, 3);
      let mut tree = util.from_to(2, 1, 3, 2, 7, 3).add(util.layers_from(3));
      scene.world().show_section(tree.clone(), Dir::Up);
      scene.world().set_kinetic_speed(util.position(5, 0, 6), -8.0);
      scene.world().set_kinetic_speed(kinetics.clone(), 16.0);
      scene.world().set_kinetic_speed(saws.clone(), 16.0);
      scene.world().move_section(pistonHead, util.of(-1.0, 0.0, 0.0), 20);
      scene.world().move_section(contraption, util.of(-1.0, 0.0, 0.0), 20);
      scene.idle(20);
      let mut breakingPos = util.at(2, 1, 3);

      for i in 0..10 {
         scene.idle(3);
         scene.world().increment_block_breaking_progress(breakingPos);
         if i == 2 {
            scene.overlay()
               .show_text(80)
               .place_near_target()
               .point_at(util.block_surface(breakingPos, Dir::West))
               .text("...they will cut any trees the contraption runs them into");
         }
      }

      scene.world().replace_blocks(util.from_to(2, 2, 3, 2, 6, 3), State::new("minecraft:air"), true);
      scene.world().destroy_block(util.at(4, 5, 1));
      scene.world().destroy_block(util.at(1, 4, 2));
      scene.world().destroy_block(util.at(3, 6, 2));
      scene.world().destroy_block(util.at(2, 4, 1));
      scene.world().destroy_block(util.at(2, 6, 3));
      scene.world().destroy_block(util.at(2, 5, 2));
      scene.world().destroy_block(util.at(1, 4, 2));
      scene.world().replace_blocks(util.layers_from(4), State::new("minecraft:air"), false);

      for ix in 0..5 {
         let mut dropPos = util.center_of(offset(breakingPos, Dir::Up, ix));
         let mut distance = dist(dropPos, util.center_of(breakingPos));
         scene.world().create_item_entity(dropPos, util.of((-distance / 20.0), 0.0, 0.0), item("minecraft:oak_log"));
      }

      scene.world().move_section(pistonHead, util.of(-1.0, 0.0, 0.0), 20);
      scene.world().move_section(contraption, util.of(-1.0, 0.0, 0.0), 20);
      scene.idle(20);
      scene.world().set_kinetic_speed(saws.clone(), 0.0);
      scene.idle(20);
      scene.world().modify_kinetic_speed(util.everywhere(), |f| -f);
      scene.world().move_section(pistonHead, util.of(2.0, 0.0, 0.0), 40);
      scene.world().move_section(contraption, util.of(2.0, 0.0, 0.0), 40);
      scene.world().hide_section(tree.clone(), Dir::Up);
      scene.idle(40);
      scene.world().restore_blocks(tree.clone());
      scene.world().discard_items();
      scene.world().glue_block_onto(util.at(5, 2, 2), Dir::Down, contraption);
      scene.overlay()
         .show_text(60)
         .attach_key_frame()
         .place_near_target()
         .point_at(util.block_surface(util.at(5, 2, 2), Dir::West))
         .shared_text("storage_on_contraption");
      scene.idle(70);
      scene.world().show_section(tree.clone(), Dir::Down);
      scene.world().modify_kinetic_speed(util.everywhere(), |f| -f);
      scene.world().set_kinetic_speed(saws.clone(), 16.0);
      scene.world().move_section(pistonHead, util.of(-1.0, 0.0, 0.0), 20);
      scene.world().move_section(contraption, util.of(-1.0, 0.0, 0.0), 20);
      scene.idle(20);

      for ix in 0..10 {
         scene.idle(3);
         scene.world().increment_block_breaking_progress(breakingPos);
      }

      scene.world().replace_blocks(util.from_to(2, 2, 3, 2, 6, 3), State::new("minecraft:air"), true);
      scene.world().destroy_block(util.at(4, 5, 1));
      scene.world().destroy_block(util.at(1, 4, 2));
      scene.world().destroy_block(util.at(3, 6, 2));
      scene.world().destroy_block(util.at(2, 4, 1));
      scene.world().destroy_block(util.at(2, 6, 3));
      scene.world().destroy_block(util.at(2, 5, 2));
      scene.world().destroy_block(util.at(1, 4, 2));
      scene.world().replace_blocks(util.layers_from(4), State::new("minecraft:air"), false);
      scene.world().move_section(pistonHead, util.of(-1.0, 0.0, 0.0), 20);
      scene.world().move_section(contraption, util.of(-1.0, 0.0, 0.0), 20);
      scene.idle(20);
      scene.world().set_kinetic_speed(saws.clone(), 0.0);
      scene.idle(10);
      scene.overlay().show_controls(util.top_of_xyz(3, 2, 2), Pointing::Down, 60).with_item(item("minecraft:oak_log"));
      scene.idle(20);
}

/// `AllCreatePonderScenes.register`, the `MechanicalSawScenes` part.
pub fn register(r: &mut Registry) {
      r.for_components(&["mechanical_saw"])
         .add_story_board("mechanical_saw/processing", processing, &[KINETIC_APPLIANCES])
         .add_story_board("mechanical_saw/breaker", tree_cutting, &[])
         .add_story_board("mechanical_saw/contraption", contraption, &[CONTRAPTION_ACTOR]);
}

/// `Vec3.distanceTo`.
fn dist(a: V3, b: V3) -> f64 {
      let d = vsub(a, b);
      (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}
