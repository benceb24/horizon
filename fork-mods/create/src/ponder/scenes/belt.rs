//! Create's `BeltScenes`, transliterated call for call (see `status/p3.md`).

#![allow(non_snake_case, unused_mut, clippy::all)]

use crate::ponder::prelude::*;

pub fn belt_connector(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("belt_connector", "Using Mechanical Belts");
      scene.configure_base_plate(0, 0, 5);
      scene.show_base_plate();
      scene.world().show_section(util.position(3, 0, 5), Dir::Up);
      scene.idle(5);
      scene.world().show_section(util.from_to(4, 1, 3, 4, 1, 5), Dir::Down);
      let mut shafts = scene.world().show_independent_section(util.from_to(0, 1, 3, 4, 1, 3), Dir::Down);
      scene.world().move_section(shafts, util.of(0.0, 0.0, -1.0), 0);
      scene.world().set_kinetic_speed(util.position(0, 1, 3), 0.0);
      scene.idle(20);
      let mut backEnd = util.at(4, 1, 2);
      let mut frontEnd = util.at(0, 1, 2);
      let mut beltItem = item("create:belt_connector");
      let mut backEndCenter = util.center_of(backEnd);
      let mut connectBB = Aabb::new(backEndCenter, backEndCenter);
      // The z shaft's shape.
      let mut shaftBB = Aabb::new([0.375, 0.375, 0.0], [0.625, 0.625, 1.0]);
      scene.overlay().show_controls(util.top_of(backEnd), Pointing::Down, 57).right_click().with_item(beltItem.clone());
      scene.idle(7);
      scene.overlay().chase_bounding_box_outline(Palette::Green, backEnd, shaftBB.move_pos(backEnd), 42);
      scene.overlay().chase_bounding_box_outline(Palette::Black, backEndCenter, connectBB, 50);
      scene.idle(20);
      scene.overlay().show_controls(util.top_of(frontEnd), Pointing::Down, 37).right_click().with_item(beltItem.clone());
      scene.idle(7);
      scene.overlay().chase_bounding_box_outline(Palette::Green, frontEnd, shaftBB.move_pos(frontEnd), 17);
      scene.overlay().chase_bounding_box_outline(Palette::Black, backEndCenter, connectBB.expand_towards(-4.0, 0.0, 0.0), 20);
      scene.idle(20);
      scene.world().move_section(shafts, util.of(0.0, -2.0, 0.0), 0);
      scene.world().show_section(util.from_to(0, 1, 2, 4, 1, 2), Dir::South);
      scene.idle(20);
      scene.overlay()
         .show_text(80)
         .text("Right-Clicking two shafts with a belt item will connect them together")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.top_of_xyz(2, 1, 2));
      scene.idle(90);
      let mut falseSelection = util.top_of(offset(backEnd, Dir::South, 1));
      scene.overlay().show_controls(falseSelection, Pointing::Down, 37).right_click().with_item(beltItem.clone());
      scene.idle(7);
      scene.overlay().chase_bounding_box_outline(Palette::Red, backEnd, shaftBB.move_pos(offset(backEnd, Dir::South, 1)), 50);
      scene.overlay()
         .show_text(80)
         .colored(Palette::Red)
         .text("Accidental selections can be canceled with Right-Click while Sneaking")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.center_of(offset(backEnd, Dir::South, 1)));
      scene.idle(43);
      scene.overlay().show_controls(falseSelection, Pointing::Down, 20).right_click().with_item(beltItem.clone()).while_sneaking();
      scene.idle(60);
      let mut shaftLocation = offset(frontEnd, Dir::East, 1);
      scene.overlay().show_controls(util.top_of(shaftLocation), Pointing::Down, 50).right_click().with_item(item("create:shaft"));
      scene.idle(7);
      scene.world().modify_block(shaftLocation, |s| *s = s.clone().with("part", "pulley"), true);
      scene.idle(10);
      scene.overlay()
         .show_text(43)
         .text("Additional Shafts can be added throughout the Belt")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.block_surface(shaftLocation, Dir::North));
      scene.idle(50);
      let mut attachedShafts = util.from_to(0, 1, 1, 1, 1, 1);
      scene.world().show_section(attachedShafts.clone(), Dir::South);
      scene.world().set_kinetic_speed(attachedShafts.clone(), 32.0);
      scene.idle(10);
      scene.effects().rotation_direction_indicator(util.at(0, 1, 1));
      scene.effects().rotation_direction_indicator(util.at(1, 1, 1));
      scene.idle(20);
      scene.overlay()
         .show_text(50)
         .text("Shafts connected via Belts will rotate with Identical Speed and Direction")
         .place_near_target()
         .point_at(util.block_surface(util.at(0, 1, 1), Dir::North));
      scene.idle(60);
      scene.world().hide_section(attachedShafts.clone(), Dir::North);
      scene.idle(20);
      scene.overlay().show_controls(util.top_of(shaftLocation), Pointing::Down, 50).right_click().with_item(item("create:wrench"));
      scene.idle(7);
      scene.world().modify_block(shaftLocation, |s| *s = s.clone().with("part", "middle"), true);
      scene.idle(10);
      scene.overlay()
         .show_text(50)
         .text("Added shafts can be removed using the wrench")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.block_surface(shaftLocation, Dir::North));
      scene.idle(70);
      scene.overlay().show_controls(util.top_of(offset(shaftLocation, Dir::East, 1)), Pointing::Down, 50).right_click().with_item(item("minecraft:blue_dye"));
      scene.idle(7);
      scene.world().modify_block_entity_nbt(util.from_to(0, 1, 2, 4, 1, 2), |nbt| put_string(nbt, "Dye", "BLUE"));
      scene.idle(20);
      scene.overlay()
         .show_text(80)
         .colored(Palette::Blue)
         .text("Mechanical Belts can be dyed for aesthetic purposes")
         .place_near_target()
         .point_at(util.top_of(offset(shaftLocation, Dir::East, 1)));
      scene.idle(50);
}

pub fn directions(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("belt_directions", "Valid Orientations for Mechanical Belts");
      scene.configure_base_plate(0, 0, 5);
      scene.set_scene_offset_y(-1.0);
      scene.show_base_plate();
      scene.idle(5);
      let mut leftShaft = scene.world().show_independent_section(util.position(4, 1, 0), Dir::Down);
      let mut rightShaft = scene.world().show_independent_section(util.position(0, 1, 0), Dir::Down);
      scene.world().move_section(leftShaft, util.of(0.0, 0.0, 2.0), 0);
      scene.world().move_section(rightShaft, util.of(0.0, 0.0, 2.0), 0);
      scene.idle(1);
      scene.world().move_section(leftShaft, util.of(-1.0, 0.0, 0.0), 10);
      scene.world().move_section(rightShaft, util.of(1.0, 1.0, 0.0), 10);
      scene.idle(20);
      let mut from = util.center_of_xyz(3, 1, 2);
      let mut to = util.center_of_xyz(1, 2, 2);
      scene.overlay().show_line(Palette::Red, from, to, 70);
      scene.idle(10);
      scene.overlay().show_line(Palette::Green, vadd(to, [-1.0, -1.0, 0.0]), from, 60);
      scene.overlay().show_line(Palette::Green, vadd(from, [0.0, 3.0, 0.0]), from, 60);
      scene.idle(20);
      scene.overlay().show_text(60).colored(Palette::Red).place_near_target().point_at(to).text("Belts cannot connect in arbitrary directions");
      scene.idle(70);
      from = util.center_of_xyz(4, 1, 2);
      to = util.center_of_xyz(0, 1, 2);
      scene.world().move_section(leftShaft, util.of(1.0, 0.0, 0.0), 10);
      scene.world().move_section(rightShaft, util.of(-1.0, -1.0, 0.0), 10);
      scene.idle(10);
      scene.overlay().show_line(Palette::Green, from, to, 40);
      scene.idle(10);
      scene.overlay().show_text(40).colored(Palette::Green).place_near_target().point_at(to).attach_key_frame().text("1. They can connect horizontally");
      scene.idle(20);
      let mut firstBelt = util.from_to(4, 1, 1, 0, 1, 1);
      let mut belt = scene.world().show_independent_section(firstBelt.clone(), Dir::South);
      scene.world().move_section(belt, util.of(0.0, 0.0, 1.0), 0);
      scene.idle(20);
      scene.world().hide_independent_section(belt, Dir::South);
      scene.idle(15);
      from = util.center_of_xyz(3, 3, 2);
      to = util.center_of_xyz(1, 1, 2);
      scene.world().move_section(leftShaft, util.of(-1.0, 2.0, 0.0), 10);
      scene.world().move_section(rightShaft, util.of(1.0, 0.0, 0.0), 10);
      scene.idle(10);
      scene.world().rotate_section(leftShaft, 0.0, 0.0, 25.0, 5);
      scene.world().rotate_section(rightShaft, 0.0, 0.0, 25.0, 5);
      scene.overlay().show_line(Palette::Green, from, to, 40);
      scene.idle(10);
      scene.overlay().show_text(40).colored(Palette::Green).place_near_target().point_at(to).attach_key_frame().text("2. They can connect diagonally");
      scene.idle(20);
      let mut secondBelt = util.from_to(3, 3, 2, 1, 1, 2);
      belt = scene.world().show_independent_section(secondBelt.clone(), Dir::South);
      scene.idle(20);
      scene.world().hide_independent_section(belt, Dir::South);
      scene.idle(15);
      from = util.center_of_xyz(2, 4, 2);
      to = util.center_of_xyz(2, 1, 2);
      scene.world().move_section(leftShaft, util.of(-1.0, 1.0, 0.0), 10);
      scene.world().move_section(rightShaft, util.of(1.0, 0.0, 0.0), 10);
      scene.idle(10);
      scene.world().rotate_section(rightShaft, 0.0, 0.0, -25.0, 5);
      scene.overlay().show_line(Palette::Green, from, to, 40);
      scene.idle(10);
      scene.overlay().show_text(40).colored(Palette::Green).place_near_target().point_at(to).attach_key_frame().text("3. They can connect vertically");
      scene.idle(20);
      let mut thirdBelt = util.from_to(2, 1, 3, 2, 4, 3);
      belt = scene.world().show_independent_section(thirdBelt.clone(), Dir::South);
      scene.world().move_section(belt, util.of(0.0, 0.0, -1.0), 0);
      scene.idle(20);
      scene.world().hide_independent_section(belt, Dir::South);
      scene.idle(15);
      from = util.center_of_xyz(4, 1, 2);
      to = util.center_of_xyz(0, 1, 2);
      scene.world().move_section(leftShaft, util.of(2.0, -3.0, 0.0), 10);
      scene.world().move_section(rightShaft, util.of(-2.0, 0.0, 0.0), 10);
      scene.idle(10);
      scene.world().rotate_section(rightShaft, 90.0, 0.0, -25.0, 5);
      scene.world().rotate_section(leftShaft, 90.0, 0.0, -50.0, 5);
      scene.overlay().show_line(Palette::Green, from, to, 60);
      scene.idle(10);
      scene.overlay()
         .show_text(60)
         .colored(Palette::Green)
         .place_near_target()
         .point_at(to)
         .attach_key_frame()
         .text("4. And they can connect vertical shafts horizontally");
      scene.idle(20);
      let mut fourthBelt = util.from_to(4, 1, 4, 0, 1, 4);
      belt = scene.world().show_independent_section(fourthBelt.clone(), Dir::Down);
      scene.world().move_section(belt, util.of(0.0, 0.001953125, -2.0), 0);
      scene.idle(40);
      scene.world().hide_independent_section(belt, Dir::Up);
      scene.idle(15);
      scene.world().hide_independent_section(leftShaft, Dir::Up);
      scene.world().hide_independent_section(rightShaft, Dir::Up);
      scene.idle(15);
      scene.world().show_section(firstBelt.clone(), Dir::Down);
      scene.idle(5);
      scene.world().show_section(secondBelt.clone(), Dir::Down);
      scene.idle(5);
      scene.world().show_section(thirdBelt.clone(), Dir::Down);
      scene.idle(5);
      scene.world().show_section(fourthBelt.clone(), Dir::Down);
      scene.idle(10);
      scene.overlay().show_text(160).text("These are all possible directions. Belts can span any Length between 2 and 20 blocks");
      scene.mark_as_finished();
}

pub fn transport(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("belt_transport", "Using Mechanical Belts for Logistics");
      scene.configure_base_plate(0, 0, 5);
      scene.set_scene_offset_y(-1.0);
      scene.world().modify_kinetic_speed(util.everywhere(), |f| -0.6 * f);
      scene.show_base_plate();
      scene.idle(5);
      scene.world().show_section(util.from_to(1, 1, 3, 2, 1, 5), Dir::Down);
      scene.idle(20);
      scene.world().show_section(util.from_to(2, 1, 2, 4, 3, 2), Dir::South);
      scene.idle(5);
      scene.world().show_section(util.from_to(1, 1, 2, 0, 1, 2), Dir::South);
      scene.idle(10);
      scene.special().move_point_of_interest(util.at(2, 2, 0));
      let mut stack = item("minecraft:copper_block");
      let mut item = scene.world().create_item_entity(util.center_of_xyz(0, 4, 2), util.of(0.0, 0.0, 0.0), stack.clone());
      scene.idle(13);
      scene.world().discard_entity(item);
      let mut beltEnd = util.at(0, 1, 2);
      scene.world().create_item_on_belt(beltEnd, Dir::Down, stack.clone());
      scene.idle(20);
      let mut parrot = scene.special().create_birb(vadd(util.top_of_xyz(0, 1, 2), [0.0, -0.1875, 0.0]), ParrotPose::FacePointOfInterest);
      scene.special().move_parrot(parrot, util.of(1.78, 0.0, 0.0), 40);
      scene.special().move_point_of_interest(util.at(1, 1, 3));
      scene.overlay().show_text(60).place_near_target().point_at(util.top_of(beltEnd)).text("Moving belts will transport Items and other Entities");
      scene.idle(20);
      item = scene.world().create_item_entity(util.center_of_xyz(0, 4, 2), util.of(0.0, 0.0, 0.0), stack.clone());
      scene.special().move_point_of_interest(util.at(0, 3, 2));
      scene.idle(10);
      scene.special().move_point_of_interest(beltEnd);
      scene.idle(3);
      scene.world().discard_entity(item);
      scene.world().create_item_on_belt(beltEnd, Dir::Down, stack.clone());
      scene.idle(8);
      scene.special().move_point_of_interest(util.at(3, 2, 1));
      scene.special().move_parrot(parrot, util.of(2.1, 2.1, 0.0), 60);
      scene.idle(20);
      scene.special().move_point_of_interest(util.at(5, 5, 2));
      scene.idle(30);
      scene.special().move_point_of_interest(util.at(2, 1, 5));
      scene.idle(10);
      scene.special().move_parrot(parrot, util.of(0.23, 0.0, 0.0), 5);
      scene.idle(5);
      scene.world().set_kinetic_speed(util.everywhere(), 0.0);
      scene.idle(10);
      scene.world().discard_items();
      scene.special().move_point_of_interest(util.at(2, 5, 4));
      let mut topOf = vadd(util.top_of(util.at(3, 2, 2)), [-0.1, 0.3, 0.0]);
      scene.overlay().show_controls(topOf, Pointing::Down, 60).right_click();
      scene.idle(10);
      scene.overlay()
         .show_text(60)
         .place_near_target()
         .point_at(vsub(topOf, [0.0, 0.1, 0.0]))
         .attach_key_frame()
         .text("Right-Click with an empty hand to take items off a belt");
      scene.idle(20);
      scene.world().remove_items_from_belt(util.at(3, 2, 2));
      scene.effects().indicate_success(util.at(3, 2, 2));
      scene.idle(20);
      scene.special().change_birb_pose(parrot, ParrotPose::FaceCursor);
}

pub fn belts_can_be_encased(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("belt_casing", "Encasing Belts");
      scene.configure_base_plate(0, 0, 5);
      scene.set_scene_offset_y(-1.0);
      scene.show_base_plate();
      scene.idle(5);
      scene.world().show_section(util.layers_from(1), Dir::Down);
      scene.idle(20);
      let mut brassCasingItem = item("create:brass_casing");
      let mut andesiteCasingItem = item("create:andesite_casing");
      let mut beltPos = util.at(3, 1, 0);
      let mut beltPos2 = util.at(0, 2, 3);
      let mut beltPos3 = util.at(1, 4, 4);
      scene.overlay().show_controls(util.top_of(beltPos), Pointing::Down, 20).right_click().with_item(brassCasingItem.clone());
      scene.idle(7);
      scene.world().modify_block(beltPos, |s| *s = s.clone().with("casing", true), true);
      scene.idle(20);
      scene.overlay().show_controls(util.top_of(beltPos2), Pointing::Down, 20).right_click().with_item(andesiteCasingItem.clone());
      scene.idle(7);
      scene.world().modify_block(beltPos2, |s| *s = s.clone().with("casing", true), true);
      scene.world()
         .modify_block_entity_nbt(
            util.position_at(beltPos2), |nbt| put_string(nbt, "Casing", "ANDESITE")
         );
      scene.idle(20);
      scene.overlay().show_controls(util.block_surface(beltPos3, Dir::East), Pointing::Right, 20).right_click().with_item(brassCasingItem.clone());
      scene.idle(7);
      scene.world().modify_block(beltPos3, |s| *s = s.clone().with("casing", true), true);
      scene.idle(20);
      scene.overlay()
         .show_text(80)
         .text("Brass or Andesite Casing can be used to decorate Mechanical Belts")
         .attach_key_frame()
         .point_at(util.center_of(beltPos2));
      scene.idle(40);
      let mut brassBelts: Vec<Pos> = Vec::new();
      let mut andesiteBelts: Vec<Pos> = Vec::new();

      for z in 1..=3 {
         brassBelts.push(offset(beltPos, Dir::South, z));
      }

      for x in 1..=3 {
         brassBelts.push(offset(offset(beltPos3, Dir::East, x), Dir::Down, x));
      }

      for x in 1..=3 {
         andesiteBelts.push(offset(beltPos2, Dir::East, x));
      }

      // Java shuffles both lists at random; a fixed shuffle keeps the scene repeatable.
      andesiteBelts.swap(0, 2);
      brassBelts.swap(1, 4);
      brassBelts.swap(0, 5);

      for pos in andesiteBelts {
         scene.idle(4);
         scene.world().modify_block(pos, |s| *s = s.clone().with("casing", true), true);
         scene.world()
            .modify_block_entity_nbt(
               util.position_at(pos), |nbt| put_string(nbt, "Casing", "ANDESITE")
            );
      }

      for pos in brassBelts {
         scene.idle(4);
         scene.world().modify_block(pos, |s| *s = s.clone().with("casing", true), true);
      }

      scene.idle(30);
      scene.add_keyframe();
      scene.overlay().show_controls(util.top_of(offset(beltPos, Dir::South, 1)), Pointing::Down, 40).right_click().with_item(item("create:wrench"));
      scene.idle(7);
      scene.world().modify_block(offset(beltPos, Dir::South, 1), |s| *s = s.clone().with("casing", false), true);
      scene.overlay()
         .show_text(80)
         .text("A wrench can be used to remove the casing")
         .place_near_target()
         .point_at(util.block_surface(offset(beltPos, Dir::South, 1), Dir::West));
}

pub fn depot(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("depot", "Using Depots");
      scene.configure_base_plate(0, 0, 5);
      scene.show_base_plate();
      scene.idle(5);
      scene.world().set_block(util.at(3, 2, 2), State::new("minecraft:water"), false);
      let mut depotPos = util.at(2, 1, 2);
      scene.world().show_section(util.position(2, 1, 2), Dir::Down);
      let mut topOf = util.top_of(depotPos);
      scene.overlay().show_text(60).attach_key_frame().text("Depots can serve as 'stationary' belt elements").place_near_target().point_at(topOf);
      scene.idle(70);
      scene.overlay().show_controls(topOf, Pointing::Down, 20).right_click().with_item(item("minecraft:copper_block"));
      scene.idle(7);
      scene.world().create_item_on_belt_like(depotPos, Dir::North, item("minecraft:copper_block"));
      scene.idle(10);
      scene.overlay().show_text(70).attach_key_frame().text("Right-Click to manually place or remove Items from it").place_near_target().point_at(topOf);
      scene.idle(80);
      scene.overlay().show_controls(topOf, Pointing::Down, 20).right_click();
      scene.idle(7);
      scene.world().remove_items_from_belt(depotPos);
      scene.effects().indicate_success(depotPos);
      scene.idle(20);
      scene.world().show_section(util.position_at(offset(depotPos, Dir::Up, 2)), Dir::South);
      scene.overlay()
         .show_text(70)
         .attach_key_frame()
         .text("Just like Mechanical Belts, it can provide items to processing")
         .place_near_target()
         .point_at(util.block_surface(offset(depotPos, Dir::Up, 2), Dir::West));
      let mut bottle = item("minecraft:bucket");
      scene.world().create_item_on_belt_like(depotPos, Dir::North, bottle.clone());
      scene.idle(20);
      scene.world().modify_block_entity_nbt(util.position_at(offset(depotPos, Dir::Up, 2)), |nbt| put_int(nbt, "ProcessingTicks", 20));
      scene.idle(20);
      scene.world().remove_items_from_belt(depotPos);
      scene.world().create_item_on_belt_like(depotPos, Dir::Up, item("minecraft:water_bucket"));
      scene.world().modify_block_entity_nbt(util.position_at(offset(depotPos, Dir::Up, 2)), |nbt| put_bool(nbt, "Splash", true));
      scene.idle(30);
      scene.world().remove_items_from_belt(depotPos);
      scene.world().hide_section(util.position_at(offset(depotPos, Dir::Up, 2)), Dir::South);
      scene.idle(20);
      let mut spout = scene.world().show_independent_section(util.position_at(offset(offset(depotPos, Dir::Up, 2), Dir::West, 1)), Dir::South);
      scene.world().move_section(spout, util.of(1.0, 0.0, 0.0), 0);
      let mut pressPos = offset(offset(depotPos, Dir::Up, 2), Dir::West, 1);
      let mut copper = item("minecraft:copper_ingot");
      scene.world().create_item_on_belt_like(depotPos, Dir::North, copper.clone());
      let mut depotCenter = util.center_of(depotPos);
      scene.idle(10);
      scene.world().press_start(pressPos, PressMode::Belt);
      scene.idle(15);
      scene.world().press_particles(vadd(depotCenter, [0.0, 0.5, 0.0]), copper.clone());
      scene.world().remove_items_from_belt(depotPos);
      let mut sheet = item("create:copper_sheet");
      scene.world().create_item_on_belt_like(depotPos, Dir::Up, sheet.clone());
      scene.idle(20);
      scene.world().hide_independent_section(spout, Dir::South);
      scene.idle(10);
      let mut fanSelect = util.from_to(4, 1, 3, 5, 2, 2).add(util.position(3, 1, 2)).add(util.position(5, 0, 2));
      scene.world().show_section(fanSelect.clone(), Dir::South);
      let mut water = scene.world().show_independent_section(util.position(3, 1, 0), Dir::South);
      scene.world().move_section(water, util.of(0.0, 1.0, 2.0), 0);
      scene.idle(30);
      scene.world().hide_section(fanSelect.clone(), Dir::South);
      scene.world().hide_independent_section(water, Dir::South);
      scene.idle(30);
      scene.world().show_section(util.from_to(2, 1, 4, 2, 1, 5).add(util.position(2, 0, 5)), Dir::Down);
      let mut armPos = util.at(2, 1, 4);
      scene.overlay()
         .show_text(70)
         .attach_key_frame()
         .text("...as well as provide Items to Mechanical Arms")
         .place_near_target()
         .point_at(util.block_surface(armPos, Dir::West));
      scene.idle(20);
      scene.world().instruct_arm(armPos);
      scene.idle(37);
      scene.world().remove_items_from_belt(depotPos);
      scene.world().instruct_arm(armPos);
}


/// `AllCreatePonderScenes.register`, the belt part.
pub fn register(r: &mut Registry) {
      r.for_components(&["belt_connector"])
         .add_story_board("belt/connect", belt_connector, &[KINETIC_RELAYS])
         .add_story_board("belt/directions", directions, &[])
         .add_story_board("belt/transport", transport, &[LOGISTICS])
         .add_story_board("belt/encasing", belts_can_be_encased, &[]);
      r.for_components(&["andesite_casing", "brass_casing"]).add_story_board("belt/encasing", belts_can_be_encased, &[]);
      r.for_components(&["depot"]).add_story_board("depot", depot, &[]);
}
