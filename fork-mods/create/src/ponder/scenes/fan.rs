//! Create's `FanScenes`, transliterated call for call (see `status/p3.md`, `status/p4a.md`).

#![allow(non_snake_case, unused_mut, unused_variables, unused_assignments, unused_parens, clippy::all)]

use crate::ponder::builder::simple_particle;
use crate::ponder::prelude::*;

pub fn direction(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("fan_direction", "Air flow of Encased Fans");
      scene.configure_base_plate(0, 1, 5);
      scene.world().show_section(util.layer(0), Dir::Up);
      scene.idle(5);
      scene.world().show_section(util.from_to(3, 1, 0, 3, 1, 5).add(util.position(3, 2, 4)), Dir::Down);
      scene.world().show_section(util.from_to(2, 1, 5, 1, 1, 5), Dir::Down);
      scene.idle(10);
      let mut fanPos = util.at(1, 1, 4);
      scene.world().show_section(util.position_at(fanPos), Dir::South);
      scene.idle(40);
      scene.effects().rotation_direction_indicator(offset(fanPos, Dir::South, 1));
      let mut flappyBirb = scene.special().create_birb(util.top_of_xyz(1, 0, 3), ParrotPose::Flappy);
      scene.idle(2);
      scene.special().rotate_parrot(flappyBirb, 0.0, 235.0, 0.0, 30);
      scene.special().move_parrot(flappyBirb, util.of(0.0, 0.0, -2.5), 30);
      scene.idle(20);
      scene.overlay()
         .show_text(80)
         .text("Encased Fans use Rotational Force to create an Air Current")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.top_of(fanPos));
      scene.idle(90);
      let mut leverPos = util.at(3, 2, 4);
      let mut reverse = util.from_to(3, 1, 5, 1, 1, 4);
      scene.world().toggle_redstone_power(util.from_to_at(leverPos, offset(leverPos, Dir::Down, 1)));
      scene.effects().indicate_redstone(leverPos);
      scene.add_keyframe();
      scene.world().modify_kinetic_speed(reverse.clone(), |f| -f);
      scene.effects().rotation_direction_indicator(offset(fanPos, Dir::South, 1));
      scene.special().rotate_parrot(flappyBirb, 0.0, 430.0, 0.0, 30);
      scene.special().move_parrot(flappyBirb, util.of(0.0, 0.0, 2.5), 30);
      scene.idle(31);
      scene.overlay()
         .show_text(60)
         .text("Strength and Direction of Flow depends on the Rotational Input")
         .place_near_target()
         .point_at(util.top_of(fanPos));
      scene.mark_as_finished();
      scene.idle(70);
      scene.world().toggle_redstone_power(util.from_to_at(leverPos, offset(leverPos, Dir::Down, 1)));
      scene.effects().indicate_redstone(leverPos);
      scene.world().modify_kinetic_speed(reverse.clone(), |f| -f);
      scene.world().modify_kinetic_speed(util.everywhere(), |f| 4.0 * f);
      scene.effects().rotation_speed_indicator(offset(fanPos, Dir::South, 1));
      scene.special().rotate_parrot(flappyBirb, 0.0, 980.0, 0.0, 30);
      scene.special().move_parrot(flappyBirb, util.of(0.0, 0.0, -20.0), 30);
}

pub fn processing(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("fan_processing", "Processing Items using Encased Fans");
      scene.configure_base_plate(1, 0, 5);
      scene.world().show_section(util.layer(0).substract(util.position(0, 0, 4)), Dir::Up);
      scene.idle(5);
      scene.world().show_section(util.from_to(6, 1, 2, 5, 1, 2).add(util.position(1, 1, 2)), Dir::Down);
      scene.idle(25);
      let mut blockPos = util.at(4, 1, 2);
      let mut blockInFront = scene.world().show_independent_section(util.position(3, 1, 0), Dir::South);
      scene.world().move_section(blockInFront, util.of(1.0, 0.0, 2.0), 0);
      scene.world().set_block(blockPos, State::new("minecraft:lava"), false);
      scene.idle(10);
      scene.overlay()
         .show_outline_with_text(util.from_to_at(blockPos, offset(blockPos, Dir::West, 2)), 80)
         .colored(Palette::Red)
         .text("When passing through lava, the Air Flow becomes Heated");
      scene.idle(80);
      let mut stack = item("minecraft:gold_ore");
      let mut smelted = item("minecraft:gold_ingot");
      let mut entityLink = scene.world()
         .create_item_entity(util.center_of(offset(offset(blockPos, Dir::West, 2), Dir::Up, 2)), util.of(0.0, 0.1, 0.0), stack.clone());
      scene.idle(15);
      scene.world().set_entity_motion(entityLink, [-0.2, 0.0, 0.0]);
      let mut itemVec = vadd(util.block_surface(util.at(1, 1, 2), Dir::East), [0.1, 0.0, 0.0]);
      scene.overlay().show_controls(itemVec, Pointing::Down, 20).with_item(stack.clone());
      scene.idle(20);
      scene.effects().emit_particles(vadd(itemVec, [0.0, 0.2, 0.0]), simple_particle("large_smoke", [0.0; 3]), 1.0, 60);
      scene.overlay()
         .show_text(80)
         .colored(Palette::White)
         .point_at(itemVec)
         .place_near_target()
         .attach_key_frame()
         .text("Items caught in the area will be smelted");
      scene.idle(60);
      scene.world().change_item_entities_to(smelted.clone());
      scene.idle(40);
      scene.overlay().show_controls(itemVec, Pointing::Down, 20).with_item(smelted.clone());
      scene.idle(20);
      scene.world().discard_items();
      scene.idle(20);
      scene.overlay().show_text(80).colored(Palette::Red).point_at(itemVec).place_near_target().text("Food items thrown here would be incinerated");
      scene.idle(40);
      let mut campfire = State::new("minecraft:fire");
      scene.world().hide_independent_section(blockInFront, Dir::North);
      scene.idle(15);
      scene.world().set_block(util.at(3, 1, 0), campfire.clone(), false);
      scene.world().set_block(blockPos, campfire, true);
      blockInFront = scene.world().show_independent_section(util.position(3, 1, 0), Dir::North);
      scene.world().move_section(blockInFront, util.of(1.0, 0.0, 2.0), 0);
      scene.idle(50);
      scene.overlay()
         .show_outline_with_text(util.from_to_at(blockPos, offset(blockPos, Dir::West, 2)), 60)
         .colored(Palette::Black)
         .attach_key_frame()
         .text("Instead, a setup for Smoking using Fire should be used for them");
      scene.idle(80);
      let mut water = State::new("minecraft:water");
      scene.world().hide_independent_section(blockInFront, Dir::North);
      scene.idle(15);
      scene.world().set_block(util.at(3, 1, 0), water.clone(), false);
      scene.world().set_block(blockPos, water, true);
      blockInFront = scene.world().show_independent_section(util.position(3, 1, 0), Dir::North);
      scene.world().move_section(blockInFront, util.of(1.0, 0.0, 2.0), 0);
      scene.idle(20);
      scene.overlay()
         .show_outline_with_text(util.from_to_at(blockPos, offset(blockPos, Dir::West, 2)), 60)
         .colored(Palette::Medium)
         .attach_key_frame()
         .text("Air Flows passing through water create a Washing Setup");
      scene.idle(70);
      stack = items("minecraft:red_sand", 16);
      let mut washed = items("minecraft:gold_nugget", 16);
      entityLink = scene.world().create_item_entity(util.center_of(offset(offset(blockPos, Dir::West, 2), Dir::Up, 2)), util.of(0.0, 0.1, 0.0), stack.clone());
      scene.idle(15);
      scene.world().set_entity_motion(entityLink, [-0.2, 0.0, 0.0]);
      scene.overlay().show_controls(itemVec, Pointing::Down, 20).with_item(stack.clone());
      scene.idle(20);
      scene.effects().emit_particles(vadd(itemVec, [0.0, 0.2, 0.0]), simple_particle("spit", [0.0; 3]), 1.0, 60);
      scene.overlay().show_text(50).colored(Palette::White).point_at(itemVec).place_near_target().text("Some interesting new processing can be done with it");
      scene.idle(60);
      scene.world().change_item_entities_to(washed.clone());
      scene.overlay().show_controls(itemVec, Pointing::Down, 20).with_item(washed.clone());
      scene.idle(20);
      scene.world().discard_items();
      scene.idle(20);
      scene.overlay()
         .show_text(100)
         .colored(Palette::Red)
         .point_at(util.top_of(offset(blockPos, Dir::East, 1)))
         .place_near_target()
         .attach_key_frame()
         .text("The Speed of the Fan does NOT affect the processing speed, only its range");
      scene.world().destroy_block(util.at(1, 1, 2));
      scene.idle(110);
      let mut cogs = scene.world()
         .make_section_independent(util.from_to(6, 1, 2, 6, 0, 3).add(util.from_to(4, 0, 2, 5, 0, 2)));
      scene.world().modify_kinetic_speed(util.position(5, 2, 2), |f| f / 3.0);
      scene.world().move_section(cogs, util.of(0.0, 1.0, 0.0), 15);
      scene.world().move_section(blockInFront, util.of(0.0, 1.0, 0.0), 15);
      scene.world().destroy_block(offset(blockPos, Dir::East, 1));
      scene.world().show_section(util.position_at(offset(offset(blockPos, Dir::East, 1), Dir::Up, 1)), Dir::Down);
      scene.world().set_block(offset(blockPos, Dir::Up, 1), State::new("minecraft:water"), false);
      let mut sand = item("minecraft:sand");
      let mut clay = item("minecraft:clay_ball");
      scene.idle(20);
      let mut depos = util.at(3, 4, 2);
      let mut depot = scene.world().show_independent_section(util.position_at(depos), Dir::Down);
      scene.world().move_section(depot, util.of(-1.0, -3.0, 0.0), 0);
      scene.world().create_item_on_belt_like(depos, Dir::North, sand.clone());
      scene.idle(10);
      let mut depotTop = vadd(util.top_of_xyz(2, 1, 2), [0.0, 0.25, 0.0]);
      scene.effects().emit_particles(depotTop, simple_particle("spit", [0.0; 3]), 0.5, 30);
      scene.idle(30);
      scene.world().set_depot_item(depos, clay.clone());
      scene.effects().emit_particles(depotTop, simple_particle("spit", [0.0; 3]), 0.5, 30);
      scene.overlay().show_text(90).point_at(depotTop).attach_key_frame().text("Fan Processing can also be applied to Items on Depots and Belts");
      scene.idle(100);
      scene.world().move_section(depot, util.of(-1.0, 0.0, 0.0), 15);
      scene.idle(15);
      let mut largeCog = scene.world().show_independent_section(util.position(1, 2, 4), Dir::Up);
      let mut belt = scene.world().show_independent_section(util.from_to(3, 3, 1, 1, 3, 3), Dir::Down);
      scene.world().move_section(largeCog, util.of(-1.0, -2.0, 0.0), 0);
      scene.world().move_section(belt, util.of(-1.0, -2.0, 0.0), 0);
      let mut transported = scene.world().create_item_on_belt(util.at(3, 3, 3), Dir::South, sand.clone());
      scene.idle(60);
      scene.effects().emit_particles(depotTop, simple_particle("spit", [0.0; 3]), 0.5, 25);
      scene.idle(25);
      scene.world().change_belt_item_to(transported, item("minecraft:clay_ball"));
      scene.effects().emit_particles(depotTop, simple_particle("spit", [0.0; 3]), 0.5, 25);
      scene.idle(60);
      scene.world().set_kinetic_speed(util.position(1, 2, 4).add(util.from_to(3, 3, 1, 1, 3, 3)), 0.0);
}

/// `AllCreatePonderScenes.register`, the `FanScenes` part.
pub fn register(r: &mut Registry) {
      r.for_components(&["encased_fan"])
         .add_story_board("fan/direction", direction, &[KINETIC_APPLIANCES])
         .add_story_board("fan/processing", processing, &[]);
}
