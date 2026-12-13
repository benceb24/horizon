//! Create's `KineticsScenes`, transliterated call for call (see `status/p3.md`).

#![allow(non_snake_case, unused_mut, clippy::all)]

use crate::ponder::prelude::*;

pub fn shaft_as_relay(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("shaft", "Relaying rotational force using Shafts");
      scene.configure_base_plate(0, 0, 5);
      scene.world().show_section(util.layer(0), Dir::Up);
      let mut gaugePos = util.at(0, 1, 2);
      let mut gauge = util.position_at(gaugePos);
      scene.world().show_section(gauge.clone(), Dir::Up);
      scene.world().set_kinetic_speed(gauge.clone(), 0.0);
      scene.idle(5);
      scene.world().show_section(util.position(5, 1, 2), Dir::Down);
      scene.idle(10);

      for i in (1..=4).rev() {
         if i == 2 {
            scene.rotate_camera_y(70.0);
         }

         scene.idle(5);
         scene.world().show_section(util.position(i, 1, 2), Dir::Down);
      }

      scene.world().set_kinetic_speed(gauge.clone(), 64.0);
      scene.effects().indicate_success(gaugePos);
      scene.idle(10);
      scene.overlay().show_text(1000).place_near_target().text("Shafts will relay rotation in a straight line.").point_at(util.of(3.0, 1.5, 2.5));
      scene.idle(20);
      scene.mark_as_finished();
}

pub fn shafts_can_be_encased(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("shaft_casing", "Encasing Shafts");
      scene.configure_base_plate(0, 0, 5);
      scene.world().show_section(util.layer(0), Dir::Up);
      let mut shaft = util.cuboid([0, 1, 2], [5, 0, 2]);
      let mut andesite = util.position(3, 1, 2);
      let mut brass = util.position(1, 1, 2);
      scene.world().show_section(shaft.clone(), Dir::Down);
      scene.idle(20);
      let mut andesiteEncased = "create:andesite_encased_shaft";
      let mut andesiteCasingItem = item("create:andesite_casing");
      scene.overlay().show_controls(util.top_of_xyz(3, 1, 2), Pointing::Down, 60).right_click().with_item(andesiteCasingItem.clone());
      scene.idle(7);
      scene.world().set_blocks(andesite.clone(), State::new(andesiteEncased).with("axis", "x"), true);
      scene.world().set_kinetic_speed(shaft.clone(), 32.0);
      scene.idle(10);
      let mut brassEncased = "create:brass_encased_shaft";
      let mut brassCasingItem = item("create:brass_casing");
      scene.overlay().show_controls(util.top_of_xyz(1, 0, 2), Pointing::Up, 60).right_click().with_item(brassCasingItem.clone());
      scene.idle(7);
      scene.world().set_blocks(brass.clone(), State::new(brassEncased).with("axis", "x"), true);
      scene.world().set_kinetic_speed(shaft.clone(), 32.0);
      scene.idle(10);
      scene.overlay().show_text(100).place_near_target().text("Brass or Andesite Casing can be used to decorate Shafts").point_at(util.top_of_xyz(1, 1, 2));
      scene.idle(70);
}

pub fn cog_as_relay(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("cogwheel", "Relaying rotational force using Cogwheels");
      scene.configure_base_plate(0, 0, 5);
      let mut gauge = util.at(4, 1, 1);
      let mut gaugeSelect = util.position_at(gauge);
      scene.world().show_section(util.layer(0), Dir::Up);
      scene.world().show_section(gaugeSelect.clone(), Dir::Up);
      scene.world().set_kinetic_speed(gaugeSelect.clone(), 0.0);
      scene.idle(5);
      scene.world().show_section(util.from_to(1, 1, 3, 1, 1, 5), Dir::Down);
      scene.idle(10);

      for i in 1..=4 {
         scene.idle(5);
         if i == 2 {
            scene.world().show_section(util.position(0, 1, 2), Dir::Down);
         }

         scene.world().show_section(util.position(i, 1, 2), Dir::Down);
      }

      scene.world().set_kinetic_speed(gaugeSelect.clone(), 64.0);
      scene.effects().indicate_success(gauge);
      scene.idle(10);
      scene.overlay()
         .show_text(60)
         .text("Cogwheels will relay rotation to other adjacent cogwheels")
         .point_at(util.block_surface(util.at(0, 1, 2), Dir::East));
      scene.idle(60);
      scene.world().show_section(util.from_to(1, 1, 1, 2, 1, 1), Dir::South);
      scene.idle(10);
      scene.effects().rotation_direction_indicator(util.at(1, 1, 1));
      scene.effects().rotation_direction_indicator(util.at(2, 1, 1));
      scene.idle(20);
      scene.overlay()
         .show_text(100)
         .text("Neighbouring shafts connected like this will rotate in opposite directions")
         .place_near_target()
         .attach_key_frame()
         .point_at(util.block_surface(util.at(1, 1, 2), Dir::North));
      scene.idle(70);
}

pub fn large_cog_as_relay(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("large_cogwheel", "Relaying rotational force using Large Cogwheels");
      scene.configure_base_plate(1, 1, 5);
      scene.world().set_block(util.at(4, 2, 3), State::new("create:large_cogwheel").with("axis", "x"), false);
      scene.show_base_plate();
      scene.idle(5);
      scene.world().show_section(util.layer(1), Dir::Down);
      scene.idle(5);
      scene.world().show_section(util.position(3, 2, 4), Dir::North);

      for i in (1..=3).rev() {
         scene.idle(5);
         if i == 3 {
            scene.world().show_section(util.position(3, 2, 5), Dir::Down);
         }

         scene.world().show_section(util.position(3, 2, i), Dir::Down);
      }

      scene.overlay().show_text(70).text("Large cogwheels can connect to each other at right angles").place_near_target().point_at(util.center_of_xyz(3, 1, 4));
      scene.idle(70);
      scene.world().hide_section(util.from_to(3, 2, 1, 3, 2, 5), Dir::South);
      scene.idle(15);
      scene.world().modify_block(util.at(3, 2, 3), |s| *s = s.clone().with("axis", "x"), false);
      scene.world().set_kinetic_speed(util.from_to(1, 2, 3, 5, 2, 3), 16.0);
      scene.world().show_section(util.position(4, 2, 3), Dir::West);

      for i in (1..=3).rev() {
         scene.idle(5);
         if i == 3 {
            scene.world().show_section(util.position(5, 2, 3), Dir::Down);
         }

         scene.world().show_section(util.position(i, 2, 3), Dir::Down);
      }

      scene.idle(5);
      scene.overlay()
         .show_text(90)
         .text("It will help relaying conveyed speed to other axes of rotation")
         .place_near_target()
         .point_at(util.block_surface(util.at(1, 2, 3), Dir::West));
      scene.effects().rotation_speed_indicator(util.at(3, 1, 3));
      scene.effects().rotation_speed_indicator(util.at(4, 2, 3));
      scene.idle(60);
}

pub fn cogs_speed_up(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("cog_speedup", "Gearshifting with Cogs");
      scene.configure_base_plate(0, 0, 5);
      scene.world().show_section(util.layer(0), Dir::Up);
      scene.idle(5);
      scene.world().show_section(util.from_to(5, 1, 2, 4, 1, 2), Dir::Down);
      scene.idle(10);
      let mut lowerCog = util.at(3, 1, 2);
      let mut upperCog = util.at(3, 2, 3);
      let mut largeCogState = State::new("create:large_cogwheel").with("axis", "x");
      let mut smallCogState = State::new("create:cogwheel").with("axis", "x");
      scene.world().set_block(lowerCog, largeCogState.clone(), false);
      scene.world().set_block(upperCog, smallCogState.clone(), false);
      let mut upperShaftEnd = offset(upperCog, Dir::West, 3);
      let mut lowerShaftEnd = offset(lowerCog, Dir::West, 3);
      scene.world().set_kinetic_speed(util.from_to_at(upperCog, upperShaftEnd), -64.0);
      scene.world().show_section(util.from_to_at(lowerCog, upperCog), Dir::East);
      scene.overlay()
         .show_text(60)
         .text("Large and Small cogs can be connected diagonally")
         .place_near_target()
         .point_at(util.block_surface(upperCog, Dir::West));
      scene.idle(80);
      let mut gaugesSelect = util.from_to(0, 1, 2, 2, 2, 3);
      scene.world().show_section(gaugesSelect.clone(), Dir::Down);
      scene.overlay()
         .show_text(80)
         .text("Shifting from large to small cogs, the conveyed speed will be doubled")
         .colored(Palette::Green)
         .attach_key_frame()
         .place_near_target()
         .point_at(util.block_surface(util.at(1, 2, 3), Dir::North));
      scene.idle(30);
      scene.effects().rotation_speed_indicator(upperCog);
      scene.idle(60);
      scene.overlay()
         .show_text(30)
         .shared_text("rpm32")
         .colored(Palette::Fast)
         .place_near_target()
         .point_at(util.block_surface(upperShaftEnd, Dir::West));
      scene.idle(5);
      scene.overlay()
         .show_text(30)
         .shared_text("rpm16")
         .colored(Palette::Medium)
         .place_near_target()
         .point_at(util.block_surface(lowerShaftEnd, Dir::West));
      scene.idle(45);
      scene.world().set_kinetic_speed(util.from_to_at(lowerCog, upperShaftEnd), 0.0);
      let mut cogs = scene.world().make_section_independent(util.from_to_at(lowerCog, upperCog));
      scene.world().move_section(cogs, util.of(0.0, 1.0, 0.0), 5);
      scene.idle(5);
      scene.world().rotate_section(cogs, 180.0, 0.0, 0.0, 10);
      scene.idle(10);
      scene.world().set_block(lowerCog, smallCogState.clone(), false);
      scene.world().set_block(upperCog, largeCogState.clone(), false);
      scene.world().rotate_section(cogs, 180.0, 0.0, 0.0, 0);
      scene.world().move_section(cogs, util.of(0.0, -1.0, 0.0), 5);
      scene.idle(5);
      scene.world().set_kinetic_speed(util.from_to_at(lowerCog, lowerShaftEnd), 32.0);
      scene.world().set_kinetic_speed(util.from_to_at(upperCog, upperShaftEnd), -16.0);
      scene.overlay()
         .show_text(80)
         .text("Shifting the opposite way, the conveyed speed will be halved")
         .colored(Palette::Red)
         .attach_key_frame()
         .place_near_target()
         .point_at(util.block_surface(util.at(1, 2, 3), Dir::North));
      scene.idle(10);
      scene.effects().rotation_speed_indicator(upperCog);
      scene.idle(80);
      scene.overlay()
         .show_text(60)
         .shared_text("rpm8")
         .colored(Palette::Slow)
         .place_near_target()
         .point_at(util.block_surface(upperShaftEnd, Dir::West));
      scene.idle(5);
      scene.overlay()
         .show_text(60)
         .shared_text("rpm16")
         .colored(Palette::Medium)
         .place_near_target()
         .point_at(util.block_surface(lowerShaftEnd, Dir::West));
      scene.idle(40);
}

pub fn cogwheels_can_be_encased(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("cogwheel_casing", "Encasing Cogwheels");
      scene.configure_base_plate(0, 0, 5);
      scene.world().show_section(util.layer(0), Dir::Up);
      let mut large1 = util.position(4, 1, 3);
      let mut small1 = util.from_to(3, 1, 2, 3, 2, 2);
      let mut small2 = util.position(2, 1, 2);
      let mut large2 = util.from_to(1, 1, 3, 1, 1, 4);
      let mut shaft2 = util.position(2, 2, 2);
      scene.world().set_kinetic_speed(shaft2.clone(), 0.0);
      scene.idle(10);
      scene.world().show_section(large1.clone(), Dir::Down);
      scene.idle(5);
      scene.world().show_section(small1.clone(), Dir::Down);
      scene.world().show_section(small2.clone(), Dir::Down);
      scene.idle(5);
      scene.world().show_section(large2.clone(), Dir::East);
      scene.idle(20);
      let mut andesiteEncased = "create:andesite_encased_cogwheel";
      let mut andesiteCasingItem = item("create:andesite_casing");
      scene.overlay().show_controls(util.top_of_xyz(3, 0, 2), Pointing::Up, 100).right_click().with_item(andesiteCasingItem.clone());
      scene.idle(7);
      scene.world()
         .set_blocks(
            util.position(3, 1, 2),
            (State::new(andesiteEncased).with("axis", "y"))
               .with("top_shaft", true),
            true
         );
      scene.world().set_kinetic_speed(util.position(3, 1, 2), -32.0);
      scene.idle(15);
      scene.overlay().show_controls(util.top_of_xyz(2, 1, 2), Pointing::Down, 30).right_click().with_item(andesiteCasingItem.clone());
      scene.idle(7);
      scene.world().set_blocks(small2.clone(), State::new(andesiteEncased).with("axis", "y"), true);
      scene.world().set_kinetic_speed(small2.clone(), 32.0);
      scene.idle(15);
      let mut brassEncased = "create:brass_encased_large_cogwheel";
      let mut brassCasingItem = item("create:brass_casing");
      scene.overlay().show_controls(util.top_of_xyz(1, 0, 3), Pointing::Up, 60).right_click().with_item(brassCasingItem.clone());
      scene.idle(7);
      scene.world().set_blocks(util.position(1, 1, 3), State::new(brassEncased).with("axis", "y"), true);
      scene.world().set_kinetic_speed(util.position(1, 1, 3), -16.0);
      scene.idle(10);
      scene.overlay()
         .show_text(70)
         .place_near_target()
         .attach_key_frame()
         .text("Brass or Andesite Casing can be used to decorate Cogwheels")
         .point_at(util.top_of_xyz(1, 1, 3));
      scene.idle(80);
      let mut shaftLink = scene.world().show_independent_section(shaft2.clone(), Dir::Down);
      scene.idle(15);
      scene.overlay()
         .show_text(90)
         .place_near_target()
         .colored(Palette::Red)
         .attach_key_frame()
         .text("Components added after encasing will not connect to the shaft outputs")
         .point_at(util.center_of_xyz(2, 2, 2));
      scene.idle(90);
      scene.world().move_section(shaftLink, [0.0, 0.5, 0.0], 10);
      scene.idle(10);
      scene.add_keyframe();
      let mut wrenchHere = vadd(util.top_of_xyz(2, 1, 2), [0.25, 0.0, -0.25]);
      scene.overlay().show_controls(wrenchHere, Pointing::Right, 25).right_click().with_item(item("create:wrench"));
      scene.idle(7);
      scene.world().cycle_block_property(util.at(2, 1, 2), "top_shaft");
      scene.idle(15);
      scene.world().move_section(shaftLink, [0.0, -0.5, 0.0], 10);
      scene.idle(10);
      scene.world().set_kinetic_speed(shaft2.clone(), 32.0);
      scene.effects().rotation_direction_indicator(util.at(2, 2, 2));
      scene.idle(20);
      scene.overlay()
         .show_text(90)
         .place_near_target()
         .colored(Palette::Green)
         .text("The Wrench can be used to toggle connections")
         .point_at(vadd(wrenchHere, [-0.5, 0.0, 0.5]));
      scene.idle(40);
      scene.overlay().show_controls(wrenchHere, Pointing::Right, 25).right_click().with_item(item("create:wrench"));
      scene.idle(7);
      scene.world().cycle_block_property(util.at(2, 1, 2), "top_shaft");
      scene.world().set_kinetic_speed(shaft2.clone(), 0.0);
}

pub fn gearbox(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("gearbox", "Relaying rotational force using Gearboxes");
      scene.configure_base_plate(1, 1, 5);
      scene.set_scene_offset_y(-1.0);
      scene.world().show_section(util.layer(0), Dir::Up);
      scene.world().show_section(util.from_to(4, 1, 6, 3, 2, 5), Dir::Up);
      scene.idle(10);
      let mut largeCogBack = util.at(3, 2, 4);
      let mut largeCogLeft = util.at(4, 2, 3);
      let mut largeCogFront = util.at(3, 2, 2);
      let mut largeCogRight = util.at(2, 2, 3);
      scene.world().show_section(util.position_at(largeCogBack), Dir::South);
      scene.idle(5);
      scene.world().show_section(util.position_at(largeCogLeft), Dir::West);
      scene.world().show_section(util.position_at(offset(largeCogLeft, Dir::East, 1)), Dir::West);
      scene.world().show_section(util.position_at(largeCogRight), Dir::East);
      scene.world().show_section(util.position_at(offset(largeCogRight, Dir::West, 1)), Dir::East);
      scene.idle(5);
      scene.world().show_section(util.position_at(largeCogFront), Dir::South);
      scene.world().show_section(util.position_at(offset(largeCogFront, Dir::North, 1)), Dir::South);
      scene.idle(10);
      scene.overlay()
         .show_text(80)
         .colored(Palette::Red)
         .point_at(util.block_surface(offset(largeCogRight, Dir::West, 1), Dir::West))
         .place_near_target()
         .text("Jumping between axes of rotation can get bulky quickly");
      scene.idle(80);
      let mut gearbox = util.position(3, 2, 3);
      scene.world().hide_section(util.from_to(4, 2, 2, 2, 2, 4).substract(gearbox.clone()), Dir::Up);
      scene.idle(20);
      let mut defaultState = State::new("create:shaft");
      let mut cogState = State::new("create:cogwheel");
      scene.world().set_block(largeCogBack, defaultState.clone().with("axis", "z"), false);
      scene.world().set_block(largeCogFront, defaultState.clone().with("axis", "z"), false);
      scene.world().set_block(largeCogRight, defaultState.clone().with("axis", "x"), false);
      scene.world().set_block(largeCogLeft, defaultState.clone().with("axis", "x"), false);
      scene.world().show_section(util.from_to(4, 2, 2, 2, 2, 4), Dir::Down);
      scene.idle(20);
      scene.overlay()
         .show_text(80)
         .colored(Palette::Green)
         .point_at(util.top_of_xyz(3, 2, 3))
         .place_near_target()
         .attach_key_frame()
         .text("A gearbox is the more compact equivalent of this setup");
      scene.idle(90);
      scene.world().set_block(offset(largeCogFront, Dir::North, 1), cogState.clone().with("axis", "z"), true);
      scene.world().set_block(offset(largeCogRight, Dir::West, 1), cogState.clone().with("axis", "x"), true);
      scene.idle(10);
      scene.effects().rotation_direction_indicator(offset(largeCogFront, Dir::North, 1));
      scene.effects().rotation_direction_indicator(offset(largeCogRight, Dir::West, 1));
      scene.idle(15);
      scene.overlay().show_text(60).point_at(util.of(3.0, 2.5, 3.0)).place_near_target().text("Shafts around corners rotate in mirrored directions");
      scene.idle(70);
      scene.world().hide_section(util.from_to(1, 2, 3, 2, 2, 3), Dir::West);
      scene.world().hide_section(util.from_to(4, 2, 3, 5, 2, 3), Dir::East);
      scene.world().set_block(offset(largeCogBack, Dir::South, 1), cogState.clone().with("axis", "z"), true);
      scene.idle(10);
      scene.effects().rotation_direction_indicator(offset(largeCogFront, Dir::North, 1));
      scene.effects().rotation_direction_indicator(offset(largeCogBack, Dir::South, 1));
      scene.idle(15);
      scene.overlay().show_text(60).point_at(util.center_of_xyz(3, 2, 5)).place_near_target().text("Straight connections will be reversed");
}

pub fn clutch(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("clutch", "Controlling rotational force using a Clutch");
      scene.configure_base_plate(0, 0, 5);
      scene.world().show_section(util.layer(0), Dir::Up);
      let mut leverPos = util.at(3, 1, 0);
      scene.world().show_section(util.from_to_at(leverPos, offset(leverPos, Dir::South, 1)), Dir::Up);
      let mut gaugePos = util.at(0, 1, 2);
      let mut gauge = util.position_at(gaugePos);
      scene.world().show_section(gauge.clone(), Dir::Up);
      scene.world().set_kinetic_speed(gauge.clone(), 0.0);
      scene.idle(5);
      scene.world().show_section(util.position(5, 1, 2), Dir::Down);
      scene.idle(10);

      for i in (1..=4).rev() {
         scene.idle(5);
         scene.world().show_section(util.position(i, 1, 2), Dir::Down);
      }

      let mut clutch = util.at(3, 1, 2);
      scene.world().set_kinetic_speed(gauge.clone(), 32.0);
      scene.effects().indicate_success(gaugePos);
      scene.idle(10);
      scene.overlay().show_text(50).text("Clutches will relay rotation in a straight line").place_near_target().point_at(util.top_of(clutch));
      scene.idle(60);
      scene.world().toggle_redstone_power(util.from_to_at(leverPos, offset(leverPos, Dir::South, 2)));
      scene.effects().indicate_redstone(leverPos);
      scene.world().set_kinetic_speed(util.from_to(0, 1, 2, 2, 1, 2), 0.0);
      scene.idle(10);
      scene.idle(10);
      scene.overlay()
         .show_text(50)
         .colored(Palette::Red)
         .text("When powered by Redstone, it breaks the connection")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.top_of(clutch));
      scene.idle(70);
      scene.world().toggle_redstone_power(util.from_to_at(leverPos, offset(leverPos, Dir::South, 2)));
      scene.effects().indicate_redstone(leverPos);
      scene.world().set_kinetic_speed(util.from_to(0, 1, 2, 2, 1, 2), 32.0);
      scene.effects().indicate_success(gaugePos);
}

pub fn gearshift(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("gearshift", "Controlling rotational force using a Gearshift");
      scene.configure_base_plate(0, 0, 5);
      scene.world().show_section(util.layer(0), Dir::Up);
      let mut leverPos = util.at(3, 1, 0);
      scene.world().show_section(util.from_to_at(leverPos, offset(leverPos, Dir::South, 1)), Dir::Up);
      scene.idle(5);
      scene.world().show_section(util.position(5, 1, 2), Dir::Down);
      scene.idle(10);

      for i in (1..=4).rev() {
         scene.idle(5);
         scene.world().show_section(util.position(i, 1, 2), Dir::Down);
      }

      let mut gearshift = util.at(3, 1, 2);
      scene.idle(10);
      scene.overlay().show_text(50).place_near_target().text("Gearshifts will relay rotation in a straight line").point_at(util.top_of(gearshift));
      scene.idle(60);
      scene.world().toggle_redstone_power(util.from_to_at(leverPos, offset(leverPos, Dir::South, 2)));
      scene.effects().indicate_redstone(leverPos);
      scene.world().modify_kinetic_speed(util.from_to(0, 1, 2, 2, 2, 2), |f| -f);
      scene.effects().rotation_direction_indicator(offset(gearshift, Dir::East, 2));
      scene.effects().rotation_direction_indicator(offset(gearshift, Dir::West, 2));
      scene.idle(30);
      scene.overlay()
         .show_text(50)
         .colored(Palette::Red)
         .place_near_target()
         .text("When powered by Redstone, it reverses the transmission")
         .attach_key_frame()
         .point_at(util.top_of(gearshift));

      for _i in 0..3 {
         scene.idle(60);
         scene.world().toggle_redstone_power(util.from_to_at(leverPos, offset(leverPos, Dir::South, 2)));
         scene.effects().indicate_redstone(leverPos);
         scene.world().modify_kinetic_speed(util.from_to(0, 1, 2, 2, 2, 2), |f| -f);
         scene.effects().rotation_direction_indicator(offset(gearshift, Dir::East, 2));
         scene.effects().rotation_direction_indicator(offset(gearshift, Dir::West, 2));
      }
}

pub fn creative_motor(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("creative_motor", "Generating Rotational Force using Creative Motors");
      scene.configure_base_plate(0, 0, 5);
      scene.world().show_section(util.layer(0), Dir::Up);
      let mut motor = util.at(3, 1, 2);

      for i in 0..3 {
         scene.idle(5);
         scene.world().show_section(util.position(1 + i, 1, 2), Dir::Down);
      }

      scene.idle(10);
      scene.effects().rotation_speed_indicator(motor);
      scene.overlay()
         .show_text(50)
         .text("Creative motors are a compact and configurable source of Rotational Force")
         .place_near_target()
         .point_at(util.top_of(motor));
      scene.idle(70);
      let mut blockSurface = vadd(util.block_surface(motor, Dir::North), [0.0625, 0.0, 0.1875]);
      scene.overlay().show_filter_slot_input_side(blockSurface, Dir::North, 80);
      scene.overlay().show_controls(blockSurface, Pointing::Down, 60).right_click();
      scene.idle(20);
      scene.overlay().show_text(60).text("The generated speed can be configured on its input panels").attach_key_frame().place_near_target().point_at(blockSurface);
      scene.idle(10);
      scene.idle(50);
      scene.world().modify_kinetic_speed(util.from_to(1, 1, 2, 3, 1, 2), |f| 4.0 * f);
      scene.idle(10);
      scene.effects().rotation_speed_indicator(motor);
}

pub fn water_wheel(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("water_wheel", "Generating Rotational Force using Water Wheels");
      scene.configure_base_plate(0, 0, 5);
      scene.world().show_section(util.layer(0), Dir::Up);
      scene.idle(5);
      scene.world().show_section(util.from_to(3, 1, 3, 3, 2, 3), Dir::Down);
      scene.world().set_kinetic_speed(util.everywhere(), 0.0);
      let mut gaugePos = util.at(1, 2, 2);

      for i in 0..4 {
         scene.idle(5);
         scene.world().show_section(util.from_to_at(offset(offset(gaugePos, Dir::East, i), Dir::Down, 1), offset(gaugePos, Dir::East, i)), Dir::Down);
      }

      scene.idle(10);

      for i in 0..2 {
         scene.idle(5);
         scene.world().show_section(util.position(3, 3, 3 - i), Dir::Down);
      }

      scene.world().set_kinetic_speed(util.everywhere(), -8.0);
      scene.effects().indicate_success(gaugePos);
      let mut wheel = util.at(3, 2, 2);
      scene.effects().rotation_speed_indicator(wheel);
      scene.overlay().show_text(60).text("Water Wheels draw force from adjacent Water Currents").place_near_target().point_at(util.top_of(wheel));
      scene.idle(10);
      let mut bb = Aabb::of(wheel).inflate(0.0625, 0.0, 0.0);
      scene.overlay().chase_bounding_box_outline(Palette::Medium, new_slot(), bb.move_by(0.0, 1.0, 0.0).contract(0.0, 0.75, 0.0), 80);
      scene.idle(5);
      scene.overlay().chase_bounding_box_outline(Palette::Medium, new_slot(), bb.move_by(0.0, 0.0, -1.0).contract(0.0, 0.0, -0.75), 75);
      scene.idle(5);
      scene.overlay().chase_bounding_box_outline(Palette::Medium, new_slot(), bb.move_by(0.0, -1.0, 0.0).contract(0.0, -0.75, 0.0), 70);
      scene.idle(5);
      scene.overlay().chase_bounding_box_outline(Palette::Medium, new_slot(), bb.move_by(0.0, 0.0, 1.0).contract(0.0, 0.0, 0.75), 65);
      scene.idle(75);
      scene.add_keyframe();
      scene.world().show_section(util.position(3, 3, 1), Dir::Down);

      for i in 0..2 {
         scene.idle(5);
         scene.world().show_section(util.position(3, 2 - i, 1), Dir::Down);
      }

      scene.idle(10);
      scene.overlay()
         .show_text(50)
         .text("Covering additional sides will not improve its kinetic output further")
         .colored(Palette::Red)
         .place_near_target()
         .point_at(util.block_surface(wheel, Dir::North));
      scene.idle(80);
      scene.add_keyframe();
      let mut water = scene.world()
         .make_section_independent(util.from_to(3, 1, 1, 3, 3, 1).add(util.from_to(3, 3, 2, 3, 3, 3)));
      scene.world().move_section(water, util.of(1.0, 0.5, -0.5), 15);
      scene.idle(5);
      scene.world().set_kinetic_speed(util.everywhere(), 0.0);
      scene.idle(5);
      let mut crimsonPlanks = item("minecraft:crimson_planks");
      scene.overlay().show_controls(util.top_of(wheel), Pointing::Down, 20).right_click().with_item(crimsonPlanks.clone());
      scene.idle(7);
      scene.world().water_wheel_material(wheel, crimsonPlanks.clone());
      scene.overlay()
         .show_text(50)
         .text("Use wood planks on the wheel to change its appearance")
         .colored(Palette::Blue)
         .place_near_target()
         .point_at(util.block_surface(wheel, Dir::West));
      scene.idle(40);
      let mut birchPlanks = item("minecraft:birch_planks");
      scene.overlay().show_controls(util.top_of(wheel), Pointing::Down, 20).right_click().with_item(birchPlanks.clone());
      scene.idle(7);
      scene.world().water_wheel_material(wheel, birchPlanks.clone());
      scene.idle(40);
      let mut junglePlanks = item("minecraft:jungle_planks");
      scene.overlay().show_controls(util.top_of(wheel), Pointing::Down, 20).right_click().with_item(junglePlanks.clone());
      scene.idle(7);
      scene.world().water_wheel_material(wheel, junglePlanks.clone());
      scene.idle(20);
      scene.world().move_section(water, util.of(-1.0, -0.5, 0.5), 15);
      scene.idle(10);
      scene.world().set_kinetic_speed(util.everywhere(), -8.0);
      scene.effects().indicate_success(gaugePos);
}

pub fn large_water_wheel(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("large_water_wheel", "Generating Rotational Force using Large Water Wheels");
      scene.configure_base_plate(0, 0, 5);
      scene.world().show_section(util.layer(0).substract(util.position(3, 0, 0)), Dir::Up);
      let mut strip = scene.world().show_independent_section(util.from_to(1, 0, 0, 1, 0, 4), Dir::Up);
      scene.world().move_section(strip, util.of(2.0, 0.0, 0.0), 0);
      scene.idle(10);
      scene.world().show_section(util.from_to(3, 1, 3, 3, 2, 3), Dir::Down);
      scene.world().set_kinetic_speed(util.everywhere(), 0.0);
      let mut gaugePos = util.at(1, 1, 2);

      for i in 0..4 {
         scene.idle(5);
         if i == 0 {
            scene.world().hide_independent_section(strip, Dir::Down);
         }

         scene.world().show_section(util.position_at(offset(gaugePos, Dir::East, i)), Dir::Down);
      }

      scene.idle(10);

      for i in 0..3 {
         scene.idle(5);
         scene.world().show_section(util.position(3, 3, 3 - i), Dir::Down);
      }

      scene.world().set_kinetic_speed(util.everywhere(), -4.0);
      scene.effects().indicate_success(gaugePos);
      let mut wheel = util.at(3, 1, 2);
      scene.effects().rotation_speed_indicator(wheel);
      scene.overlay().show_text(60).text("Large Water Wheels draw force from adjacent Water Currents").place_near_target().point_at(util.top_of(wheel));
      scene.idle(10);
      let mut bb = Aabb::of(wheel).inflate(0.125, 1.0, 1.0);
      scene.overlay().chase_bounding_box_outline(Palette::Medium, new_slot(), bb.move_by(0.0, 3.0, 0.0).contract(0.0, 2.75, 0.0), 80);
      scene.idle(5);
      scene.overlay().chase_bounding_box_outline(Palette::Medium, new_slot(), bb.move_by(0.0, 0.0, -3.0).contract(0.0, 0.0, -2.75), 75);
      scene.idle(5);
      scene.overlay().chase_bounding_box_outline(Palette::Medium, new_slot(), bb.move_by(0.0, -3.0, 0.0).contract(0.0, -2.75, 0.0), 70);
      scene.idle(5);
      scene.overlay().chase_bounding_box_outline(Palette::Medium, new_slot(), bb.move_by(0.0, 0.0, 3.0).contract(0.0, 0.0, 2.75), 65);
      scene.idle(75);
      scene.add_keyframe();
      scene.world().show_section(util.position(3, 3, 0), Dir::Down);

      for i in 0..3 {
         scene.idle(5);
         scene.world().show_section(util.position(3, 2 - i, 0), Dir::Down);
      }

      scene.idle(10);
      scene.overlay()
         .show_text(50)
         .text("Covering additional sides will not improve its kinetic output further")
         .colored(Palette::Red)
         .place_near_target()
         .point_at(util.block_surface(wheel, Dir::North));
      scene.idle(80);
      scene.idle(10);
      scene.overlay()
         .show_text(70)
         .attach_key_frame()
         .text("These rotate only at half the speed of regular water wheels...")
         .colored(Palette::White)
         .place_near_target()
         .point_at(util.block_surface(gaugePos, Dir::North));
      scene.idle(78);
      scene.overlay()
         .show_text(60)
         .text("...but provide a substantially higher stress capacity")
         .colored(Palette::White)
         .place_near_target()
         .point_at(util.block_surface(gaugePos, Dir::West));
      scene.idle(80);
      scene.add_keyframe();
      let mut water = scene.world()
         .make_section_independent(util.from_to(3, 0, 0, 3, 3, 0).add(util.from_to(3, 3, 1, 3, 3, 3)));
      scene.world().move_section(water, util.of(1.0, 0.5, -0.5), 15);
      scene.idle(5);
      scene.world().set_kinetic_speed(util.everywhere(), 0.0);
      let mut target = offset(offset(wheel, Dir::South, 1), Dir::Up, 1);
      scene.idle(5);
      let mut crimsonPlanks = item("minecraft:crimson_planks");
      scene.overlay().show_controls(util.top_of(target), Pointing::Down, 20).right_click().with_item(crimsonPlanks.clone());
      scene.idle(7);
      scene.world().water_wheel_material(wheel, crimsonPlanks.clone());
      scene.overlay()
         .show_text(50)
         .text("Use wood planks on the wheel to change its appearance")
         .colored(Palette::Blue)
         .place_near_target()
         .point_at(util.block_surface(target, Dir::West));
      scene.idle(40);
      let mut birchPlanks = item("minecraft:birch_planks");
      scene.overlay().show_controls(util.top_of(target), Pointing::Down, 20).right_click().with_item(birchPlanks.clone());
      scene.idle(7);
      scene.world().water_wheel_material(wheel, birchPlanks.clone());
      scene.idle(40);
      let mut junglePlanks = item("minecraft:jungle_planks");
      scene.overlay().show_controls(util.top_of(target), Pointing::Down, 20).right_click().with_item(junglePlanks.clone());
      scene.idle(7);
      scene.world().water_wheel_material(wheel, junglePlanks.clone());
      scene.idle(20);
      scene.world().move_section(water, util.of(-1.0, -0.5, 0.5), 15);
      scene.idle(10);
      scene.world().set_kinetic_speed(util.everywhere(), -4.0);
      scene.effects().indicate_success(gaugePos);
}

pub fn hand_crank(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("hand_crank", "Generating Rotational Force using Hand Cranks");
      scene.configure_base_plate(0, 0, 5);
      scene.world().show_section(util.layer(0), Dir::Up);
      scene.idle(5);
      let mut gaugePos = util.at(1, 3, 3);
      let mut handlePos = util.at(2, 2, 2);
      let mut handleSelect = util.position_at(handlePos);
      scene.world().show_section(util.layers_from(1).substract(handleSelect.clone()), Dir::Down);
      scene.idle(10);
      scene.world().show_section(handleSelect.clone(), Dir::Down);
      scene.idle(20);
      let mut centerOf = util.center_of(handlePos);
      let mut sideOf = vadd(centerOf, [-0.5, 0.0, 0.0]);
      scene.overlay().show_text(70).text("Hand Cranks can be used by players to apply rotational force manually").place_near_target().point_at(sideOf);
      scene.idle(80);
      scene.overlay().show_controls(centerOf, Pointing::Down, 40).right_click();
      scene.idle(7);
      scene.world().set_kinetic_speed(util.everywhere(), 32.0);
      scene.world().modify_kinetic_speed(util.column(1, 3), |f| f * -2.0);
      scene.effects().rotation_direction_indicator(handlePos);
      scene.effects().indicate_success(gaugePos);
      scene.idle(10);
      scene.overlay().show_text(50).text("Hold Right-Click to rotate it Counter-Clockwise").attach_key_frame().place_near_target().point_at(sideOf);
      scene.idle(35);
      scene.world().set_kinetic_speed(util.everywhere(), 0.0);
      scene.idle(15);
      scene.overlay().show_controls(centerOf, Pointing::Down, 40).right_click().while_sneaking();
      scene.idle(7);
      scene.world().set_kinetic_speed(util.everywhere(), -32.0);
      scene.world().modify_kinetic_speed(util.column(1, 3), |f| f * -2.0);
      scene.effects().rotation_direction_indicator(handlePos);
      scene.effects().indicate_success(gaugePos);
      scene.idle(10);
      scene.overlay().show_text(90).text("Sneak and Hold Right-Click to rotate it Clockwise").attach_key_frame().place_near_target().point_at(sideOf);
      scene.idle(35);
      scene.world().set_kinetic_speed(util.everywhere(), 0.0);
      scene.idle(45);
}

pub fn valve_handle(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("valve_handle", "Precise rotation using Valve Handles");
      scene.configure_base_plate(0, 0, 5);
      scene.world().show_section(util.layer(0), Dir::Up);
      scene.idle(5);
      let mut armS = util.from_to(3, 2, 3, 1, 2, 3);
      let mut bearing = util.at(2, 2, 2);
      let mut valvePos = util.at(2, 2, 1);
      let mut centerOf = util.center_of(valvePos);
      let mut sideOf = vadd(centerOf, [-0.5, 0.0, 0.0]);
      let mut topOf = vadd(centerOf, [0.0, 0.5, 0.0]);
      scene.world().show_section(util.from_to_at(bearing, offset(bearing, Dir::Down, 1)), Dir::Down);
      scene.idle(3);
      let mut contraption = scene.world().show_independent_section(armS.clone(), Dir::North);
      scene.idle(3);
      let mut valve = scene.world().show_independent_section(util.position_at(valvePos), Dir::South);
      scene.world().rotate_section(valve, 0.0, 0.0, 45.0, 0);
      scene.idle(20);
      scene.overlay().show_text(70).text("Valve handles can be used to rotate components by a precise angle").place_near_target().point_at(sideOf);
      scene.idle(20);
      scene.world().rotate_section(valve, 0.0, 0.0, 45.0, 15);
      scene.world().rotate_section(contraption, 0.0, 0.0, 45.0, 15);
      scene.world().rotate_bearing(bearing, 45.0, 15);
      scene.world().set_kinetic_speed(util.everywhere(), 16.0);
      scene.idle(15);
      scene.world().set_kinetic_speed(util.everywhere(), 0.0);
      scene.idle(60);
      let mut blockSurface = vadd(util.center_of(valvePos), [0.0, 0.0, 0.25]);
      let mut point = Aabb::new(blockSurface, blockSurface);
      let mut expanded = point.inflate(0.125, 0.125, 0.0625);
      scene.overlay().chase_bounding_box_outline(Palette::White, blockSurface, point, 1);
      scene.idle(1);
      scene.overlay().chase_bounding_box_outline(Palette::White, blockSurface, expanded, 80);
      scene.overlay().show_controls(blockSurface, Pointing::Down, 60).right_click();
      scene.idle(10);
      scene.overlay().show_text(60).text("The angle can be configured on the input panel").attach_key_frame().place_near_target().point_at(blockSurface);
      scene.idle(70);
      scene.overlay().show_controls(topOf, Pointing::Down, 40).right_click();
      scene.idle(7);
      scene.world().rotate_section(valve, 0.0, 0.0, 90.0, 30);
      scene.world().rotate_section(contraption, 0.0, 0.0, 90.0, 30);
      scene.world().rotate_bearing(bearing, 90.0, 30);
      scene.world().set_kinetic_speed(util.everywhere(), 16.0);
      scene.idle(10);
      scene.overlay().show_text(40).text("Right-Click to activate one rotation").attach_key_frame().place_near_target().point_at(sideOf);
      scene.idle(20);
      scene.world().set_kinetic_speed(util.everywhere(), 0.0);
      scene.idle(25);
      scene.overlay().show_controls(topOf, Pointing::Down, 40).right_click().while_sneaking();
      scene.idle(7);
      scene.world().rotate_section(valve, 0.0, 0.0, -90.0, 30);
      scene.world().rotate_section(contraption, 0.0, 0.0, -90.0, 30);
      scene.world().rotate_bearing(bearing, -90.0, 30);
      scene.world().set_kinetic_speed(util.everywhere(), -16.0);
      scene.idle(10);
      scene.overlay().show_text(50).text("Sneak-Right-Click to activate it in the opposite direction").place_near_target().point_at(sideOf);
      scene.idle(15);
      scene.world().set_kinetic_speed(util.everywhere(), 0.0);
      scene.idle(40);
      blockSurface = vadd(util.top_of(bearing), [0.0, 0.0, -0.125]);
      point = Aabb::new(blockSurface, blockSurface);
      expanded = point.inflate(0.125, 0.0, 0.125);
      scene.overlay().chase_bounding_box_outline(Palette::White, blockSurface, point, 1);
      scene.idle(1);
      scene.overlay().chase_bounding_box_outline(Palette::White, blockSurface, expanded, 80);
      scene.idle(10);
      scene.overlay().show_text(70).text("Mind that Bearings have to be specifically told not to disassemble").place_near_target().point_at(blockSurface);
      scene.idle(90);
      scene.add_keyframe();
      scene.overlay().show_controls(topOf, Pointing::Down, 40).right_click().with_item(item("minecraft:blue_dye"));
      scene.idle(7);
      scene.world()
         .modify_block(
            valvePos,
            |s| *s = State::new("create:blue_valve_handle").with("facing", "north"),
            true
         );
      scene.idle(10);
      scene.overlay().show_text(70).text("Valve handles can be dyed for aesthetic purposes").place_near_target().colored(Palette::Blue).point_at(sideOf);
      scene.idle(60);
}

pub fn sequenced_gearshift(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("sequenced_gearshift", "Controlling Rotational Speed using Sequenced Gearshifts");
      scene.configure_base_plate(1, 0, 5);
      scene.show_base_plate();
      let mut redstone = util.from_to(3, 1, 0, 3, 1, 1);
      scene.world().show_section(util.position(6, 0, 3).add(redstone.clone()), Dir::Up);
      scene.idle(5);
      scene.world().show_section(util.from_to(6, 1, 2, 4, 1, 2), Dir::Down);
      let mut gearshiftPos = util.at(3, 1, 2);
      let mut gearshiftSelection = util.position_at(gearshiftPos);
      let mut bearingPos = util.at(1, 1, 2);
      let mut buttonPos = util.at(3, 1, 0);
      let mut outputKinetics = util.from_to(3, 1, 2, 1, 1, 2);
      scene.world().set_kinetic_speed(gearshiftSelection.clone(), 0.0);
      scene.idle(10);
      scene.world().show_section(gearshiftSelection.clone(), Dir::Down);
      scene.idle(10);
      scene.world().show_section(util.from_to(2, 1, 2, 1, 1, 2), Dir::East);
      scene.idle(10);
      let mut top = util.top_of(gearshiftPos);
      scene.overlay()
         .show_text(60)
         .text("Seq. Gearshifts relay rotation by following a timed list of instructions")
         .attach_key_frame()
         .point_at(top)
         .place_near_target();
      scene.idle(80);
      scene.overlay().show_controls(top, Pointing::Down, 40).right_click();
      scene.idle(7);
      scene.overlay()
         .show_outline_with_text(gearshiftSelection.clone(), 50)
         .colored(Palette::Blue)
         .text("Right-click it to open the Configuration UI")
         .point_at(top)
         .place_near_target();
      scene.idle(60);
      let mut contraption = scene.world().show_independent_section(util.from_to(0, 3, 2, 0, 0, 2), Dir::East);
      scene.world().configure_center_of_rotation(contraption, util.center_of(bearingPos));
      scene.idle(20);
      scene.world().toggle_redstone_power(redstone.clone());
      scene.effects().indicate_redstone(buttonPos);
      scene.world().cycle_block_property(gearshiftPos, "state");
      scene.world().set_kinetic_speed(outputKinetics.clone(), 16.0);
      scene.world().rotate_bearing(bearingPos, 90.0, 40);
      scene.world().rotate_section(contraption, 90.0, 0.0, 0.0, 40);
      scene.effects().rotation_direction_indicator(offset(gearshiftPos, Dir::West, 1));
      scene.idle(20);
      scene.world().toggle_redstone_power(redstone.clone());
      scene.idle(20);
      scene.overlay().show_text(80).text("Upon receiving a Redstone Signal, it will start running its configured sequence").attach_key_frame().point_at(top);
      scene.world().cycle_block_property(gearshiftPos, "state");
      scene.world().set_kinetic_speed(outputKinetics.clone(), -32.0);
      scene.world().rotate_bearing(bearingPos, -180.0, 40);
      scene.world().rotate_section(contraption, -180.0, 0.0, 0.0, 40);
      scene.effects().rotation_direction_indicator(offset(gearshiftPos, Dir::West, 1));
      scene.idle(40);
      scene.world().cycle_block_property(gearshiftPos, "state");
      scene.world().set_kinetic_speed(outputKinetics.clone(), 0.0);
      scene.idle(20);
      scene.world().cycle_block_property(gearshiftPos, "state");
      scene.world().set_kinetic_speed(outputKinetics.clone(), 16.0);
      scene.world().rotate_bearing(bearingPos, 90.0, 40);
      scene.world().rotate_section(contraption, 90.0, 0.0, 0.0, 40);
      scene.effects().rotation_direction_indicator(offset(gearshiftPos, Dir::West, 1));
      scene.idle(40);
      scene.world().cycle_block_property(gearshiftPos, "state");
      scene.world().cycle_block_property(gearshiftPos, "state");
      scene.world().set_kinetic_speed(outputKinetics.clone(), 0.0);
      scene.idle(20);
      scene.overlay()
         .show_text(70)
         .text("Once finished, it waits for the next Redstone Signal and starts over")
         .point_at(util.top_of(util.at(3, 0, 1)));
      scene.idle(80);
      scene.idle(20);
      scene.world().toggle_redstone_power(redstone.clone());
      scene.effects().indicate_redstone(buttonPos);
      scene.world().cycle_block_property(gearshiftPos, "state");
      scene.world().set_kinetic_speed(outputKinetics.clone(), 16.0);
      scene.world().rotate_bearing(bearingPos, 90.0, 40);
      scene.world().rotate_section(contraption, 90.0, 0.0, 0.0, 40);
      scene.effects().rotation_direction_indicator(offset(gearshiftPos, Dir::West, 1));
      scene.idle(20);
      scene.overlay()
         .show_text(60)
         .text("A redstone comparator can be used to read the current progress")
         .attach_key_frame()
         .point_at(util.top_of(util.at(3, 0, 1)));
      scene.world().hide_section(redstone.clone(), Dir::North);
      scene.idle(15);
      let mut wire = util.at(5, 1, 0);
      let mut nixie = util.position(4, 1, 0);
      scene.world().cycle_block_property(util.at(4, 1, 0), "facing");
      scene.world().cycle_block_property(util.at(4, 1, 0), "facing");
      let mut comparator = scene.world().show_independent_section(util.from_to(5, 1, 1, 4, 1, 0), Dir::South);
      scene.world().move_section(comparator, util.of(-2.0, 0.0, 0.0), 0);
      scene.world().toggle_redstone_power(util.position(5, 1, 1));
      scene.world().cycle_block_property(wire, "power");
      scene.world().modify_block_entity_nbt(nixie.clone(), |nbt| put_int(nbt, "RedstoneStrength", 1));
      scene.idle(5);
      scene.world().cycle_block_property(gearshiftPos, "state");
      scene.world().set_kinetic_speed(outputKinetics.clone(), -32.0);
      scene.world().rotate_bearing(bearingPos, -180.0, 40);
      scene.world().rotate_section(contraption, -180.0, 0.0, 0.0, 40);
      scene.effects().rotation_direction_indicator(offset(gearshiftPos, Dir::West, 1));
      scene.world().cycle_block_property(wire, "power");
      scene.world().modify_block_entity_nbt(nixie.clone(), |nbt| put_int(nbt, "RedstoneStrength", 2));
      scene.idle(40);
      scene.world().cycle_block_property(gearshiftPos, "state");
      scene.world().set_kinetic_speed(outputKinetics.clone(), 0.0);
      scene.world().cycle_block_property(wire, "power");
      scene.world().modify_block_entity_nbt(nixie.clone(), |nbt| put_int(nbt, "RedstoneStrength", 3));
      scene.idle(20);
      scene.world().cycle_block_property(gearshiftPos, "state");
      scene.world().set_kinetic_speed(outputKinetics.clone(), 16.0);
      scene.world().rotate_bearing(bearingPos, 90.0, 40);
      scene.world().rotate_section(contraption, 90.0, 0.0, 0.0, 40);
      scene.effects().rotation_direction_indicator(offset(gearshiftPos, Dir::West, 1));
      scene.world().cycle_block_property(wire, "power");
      scene.world().modify_block_entity_nbt(nixie.clone(), |nbt| put_int(nbt, "RedstoneStrength", 4));
      scene.idle(40);
      scene.world().cycle_block_property(gearshiftPos, "state");
      scene.world().cycle_block_property(gearshiftPos, "state");
      scene.world().modify_block(wire, |s| *s = s.clone().with("power", 0), false);
      scene.world().toggle_redstone_power(util.position(5, 1, 1));
      scene.world().modify_block_entity_nbt(nixie.clone(), |nbt| put_int(nbt, "RedstoneStrength", 0));
      scene.world().set_kinetic_speed(outputKinetics.clone(), 0.0);
}

pub fn speed_controller(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("rotation_speed_controller", "Using the Rotational Speed Controller");
      scene.configure_base_plate(0, 0, 5);
      scene.world().show_section(util.layer(0), Dir::Up);
      scene.idle(5);
      let mut cogPos = util.at(1, 2, 1);
      let mut gaugeSelect = util.position(1, 2, 3);
      scene.world().multiply_kinetic_speed(util.everywhere(), 0.5);
      scene.world().set_kinetic_speed(gaugeSelect.clone(), 0.0);
      scene.world().show_section(util.from_to(5, 1, 1, 2, 1, 1), Dir::Down);
      scene.world().show_section(util.from_to(1, 1, 3, 1, 2, 3), Dir::Down);
      scene.idle(10);
      let mut rsc = scene.world().show_independent_section(util.position(0, 1, 1), Dir::Down);
      scene.world().move_section(rsc, util.of(1.0, 0.0, 0.0), 0);
      let mut rsc2 = scene.world().show_independent_section(util.position(1, 1, 1), Dir::Down);
      scene.world().move_section(rsc2, util.of(0.0, -100.0, 0.0), 0);
      scene.idle(10);
      scene.world().show_section(util.position(1, 2, 1), Dir::Down);
      scene.idle(15);
      scene.effects().indicate_success(cogPos);
      scene.world().move_section(rsc2, util.of(0.0, 100.0, 0.0), 0);
      scene.world().move_section(rsc, util.of(0.0, -100.0, 0.0), 0);
      scene.idle(5);
      scene.world().show_section(util.position(1, 2, 2), Dir::Down);
      scene.idle(10);
      scene.world().set_kinetic_speed(gaugeSelect.clone(), 8.0);
      scene.effects().indicate_success(util.at(1, 2, 3));
      scene.overlay()
         .show_text(90)
         .place_near_target()
         .attach_key_frame()
         .point_at(util.block_surface(cogPos, Dir::North))
         .text("Rot. Speed Controllers relay rotation from their axis to a Large Cogwheel above them");
      scene.idle(100);
      let mut inputVec = util.of(1.5, 1.6875, 1.0);
      scene.overlay().show_filter_slot_input_side(inputVec, Dir::North, 60);
      scene.overlay()
         .show_text(70)
         .place_near_target()
         .attach_key_frame()
         .point_at(inputVec)
         .text("Using the value panel on its side, the conveyed speed can be configured");
      scene.idle(80);
      scene.overlay().show_controls(inputVec, Pointing::Up, 40).right_click();
      scene.idle(15);
      scene.world().multiply_kinetic_speed(util.from_to(1, 2, 1, 1, 2, 3), 4.0);
      scene.effects().rotation_speed_indicator(cogPos);
      scene.idle(55);
      scene.mark_as_finished();
      scene.overlay().show_controls(inputVec, Pointing::Up, 30).right_click();
      scene.idle(15);
      scene.world().multiply_kinetic_speed(util.from_to(1, 2, 1, 1, 2, 3), 4.0);
      scene.effects().rotation_speed_indicator(cogPos);
      scene.idle(55);
      scene.overlay().show_controls(inputVec, Pointing::Up, 30).right_click();
      scene.idle(15);
      scene.world().multiply_kinetic_speed(util.from_to(1, 2, 1, 1, 2, 3), -0.05);
      scene.effects().rotation_speed_indicator(cogPos);
      scene.idle(35);
}

pub fn speedometer(scene: &mut SceneBuilder<'_>, util: &Util) {
      gauge(scene, util, true);
}

pub fn stressometer(scene: &mut SceneBuilder<'_>, util: &Util) {
      gauge(scene, util, false);
}

pub fn creative_motor_mojang(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("creative_motor_mojang", "Mojang's Enigma");
      scene.set_next_up_enabled(false);
      scene.configure_base_plate(0, 0, 15);
      scene.scale_scene_view(0.55);
      scene.show_base_plate();
      scene.idle(15);
      scene.world().show_section(util.from_to(12, 1, 7, 12, 1, 2), Dir::West);
      scene.idle(3);
      scene.world().show_section(util.from_to(5, 1, 2, 7, 2, 1), Dir::East);
      scene.idle(3);
      scene.world().show_section(util.from_to(7, 1, 3, 7, 1, 8), Dir::North);
      scene.idle(3);
      scene.world().show_section(util.position(7, 2, 8), Dir::Down);
      scene.idle(3);
      scene.world().show_section(util.position(4, 1, 4), Dir::Down);
      scene.idle(3);
      scene.world().show_section(util.position(4, 1, 6), Dir::Down);
      scene.idle(3);
      scene.world().show_section(util.position(3, 1, 10), Dir::South);
      scene.idle(3);
      scene.world().show_section(util.position(1, 1, 11), Dir::East);
      scene.idle(3);
      scene.world().show_section(util.position(11, 1, 3), Dir::Down);
      scene.idle(3);
      scene.world().show_section(util.from_to(11, 2, 3, 11, 2, 7), Dir::North);
      scene.idle(3);
      scene.world().show_section(util.from_to(8, 1, 2, 10, 1, 2), Dir::Down);
      scene.idle(3);
      scene.world().show_section(util.position(11, 1, 2), Dir::South);
      scene.idle(3);
      scene.world().show_section(util.from_to(6, 1, 8, 5, 1, 8), Dir::East);
      scene.rotate_camera_y(-90.0);
      scene.idle(3);
      scene.world().show_section(util.position(12, 1, 10), Dir::Down);
      scene.idle(3);
      scene.world().show_section(util.position(11, 1, 12), Dir::Down);
      scene.idle(3);
      scene.world().show_section(util.from_to(8, 1, 8, 11, 1, 8), Dir::West);
      scene.idle(3);
      scene.world().show_section(util.from_to(5, 2, 8, 5, 3, 8), Dir::Down);
      scene.idle(3);
      scene.world().show_section(util.from_to(8, 1, 5, 8, 2, 7), Dir::West);
      scene.idle(3);
      scene.world().show_section(util.from_to(7, 3, 9, 8, 3, 8), Dir::Up);
      scene.idle(3);
      scene.world()
         .show_section(
            util.from_to(6, 3, 7, 9, 3, 7)
               .add(util.from_to(6, 3, 8, 6, 3, 10))
               .add(util.from_to(7, 3, 10, 9, 3, 10))
               .add(util.from_to(9, 3, 7, 9, 3, 9)),
            Dir::Down
         );
      scene.idle(3);
      scene.world().show_section(util.from_to(10, 4, 7, 6, 4, 10), Dir::Down);
      scene.idle(3);
      scene.world().show_section(util.from_to(8, 1, 13, 8, 2, 11), Dir::North);
      scene.idle(3);
      scene.idle(20);
}

fn gauge(scene: &mut SceneBuilder<'_>, util: &Util, speed: bool) {
      let mut component = if speed { "Speedometer" } else { "Stressometer" };
      let mut title = format!("Monitoring Kinetic information using the {component}");
      scene.title(if speed { "speedometer" } else { "stressometer" }, &title);
      scene.configure_base_plate(1, 0, 5);
      let mut gaugePos = util.at(2, 1, 3);
      scene.world().show_section(util.layer(0), Dir::Up);
      scene.idle(5);

      for x in (0..=6).rev() {
         scene.idle(2);
         scene.world().show_section(util.position(x, 1, 3), Dir::Down);
      }

      scene.idle(10);
      scene.world()
         .set_block(
            gaugePos, State::new(if speed { "create:speedometer" } else { "create:stressometer" }).with("facing", "up"), true
         );
      scene.world().set_kinetic_speed(util.position_at(gaugePos), 32.0);
      scene.idle(10);
      scene.overlay()
         .show_text(80)
         .text(&format!(
            "The {component} displays the current {}{}",
            if speed { "Speed" } else { "Stress Capacity" },
            if speed { " of attached components" } else { " of the attached kinetic network" }
         ))
         .attach_key_frame()
         .point_at(util.top_of(gaugePos))
         .place_near_target();
      scene.idle(90);
      if speed {
         scene.world().multiply_kinetic_speed(util.everywhere(), 4.0);
         scene.effects().rotation_speed_indicator(util.at(6, 1, 3));
         scene.idle(5);
         scene.effects().indicate_success(gaugePos);
      } else {
         let mut state = State::new("create:crushing_wheel").with("axis", "x");
         scene.world().set_block(util.at(5, 1, 3), state.clone(), true);
         scene.world().set_kinetic_speed(util.position(5, 1, 3), 32.0);
         scene.world().modify_block_entity_nbt(util.position_at(gaugePos), |nbt| put_float(nbt, "Value", 0.5));
         scene.effects().indicate_redstone(gaugePos);
         scene.idle(20);
         scene.world().set_block(util.at(4, 1, 3), state.clone(), true);
         scene.world().set_kinetic_speed(util.position(4, 1, 3), 32.0);
         scene.world().modify_block_entity_nbt(util.position_at(gaugePos), |nbt| put_float(nbt, "Value", 0.9));
         scene.effects().indicate_redstone(gaugePos);
         scene.idle(10);
      }

      scene.idle(30);
      let mut blockSurface = util.block_surface(gaugePos, Dir::North);
      scene.overlay().show_controls(blockSurface, Pointing::Right, 80).with_item(item("create:goggles"));
      scene.idle(7);
      scene.overlay()
         .show_text(80)
         .text("When wearing Engineers' Goggles, the player can get more detailed information from the Gauge")
         .attach_key_frame()
         .colored(Palette::Medium)
         .point_at(blockSurface)
         .place_near_target();
      scene.idle(100);
      let mut comparator = util.from_to(2, 1, 1, 2, 1, 2);
      scene.world().show_section(comparator.clone(), Dir::South);
      scene.idle(10);
      scene.world().toggle_redstone_power(comparator.clone());
      scene.effects().indicate_redstone(util.at(2, 1, 2));
      scene.idle(20);
      scene.overlay()
         .show_text(120)
         .text(&format!("Comparators can emit analog Redstone Signals relative to the {component}'s measurements"))
         .attach_key_frame()
         .colored(Palette::Red)
         .point_at(vadd(util.center_of_xyz(2, 1, 2), [0.0, -0.35, 0.0]))
         .place_near_target();
      scene.idle(130);
      scene.mark_as_finished();
}


/// `AllCreatePonderScenes.register`, the kinetics part.
pub fn register(r: &mut Registry) {
      r.for_components(&["shaft"]).add_story_board("shaft/relay", shaft_as_relay, &[KINETIC_RELAYS]);
      r.for_components(&["shaft", "andesite_encased_shaft", "brass_encased_shaft"])
         .add_story_board("shaft/encasing", shafts_can_be_encased, &[]);
      r.for_components(&["cogwheel"])
         .add_story_board("cog/small", cog_as_relay, &[KINETIC_RELAYS])
         .add_story_board("cog/speedup", cogs_speed_up, &[])
         .add_story_board("cog/encasing", cogwheels_can_be_encased, &[]);
      r.for_components(&["large_cogwheel"])
         .add_story_board("cog/speedup", cogs_speed_up, &[])
         .add_story_board("cog/large", large_cog_as_relay, &[KINETIC_RELAYS])
         .add_story_board("cog/encasing", cogwheels_can_be_encased, &[]);
      r.for_components(&["andesite_casing", "brass_casing"])
         .add_story_board("shaft/encasing", shafts_can_be_encased, &[]);
      r.for_components(&["gearbox", "vertical_gearbox"]).add_story_board("gearbox", gearbox, &[KINETIC_RELAYS]);
      r.for_components(&["clutch"]).add_story_board("clutch", clutch, &[KINETIC_RELAYS]);
      r.for_components(&["gearshift"]).add_story_board("gearshift", gearshift, &[KINETIC_RELAYS]);
      r.for_components(&["sequenced_gearshift"]).add_story_board("sequenced_gearshift", sequenced_gearshift, &[]);
      r.for_components(&["creative_motor"])
         .add_story_board("creative_motor", creative_motor, &[KINETIC_SOURCES])
         .add_story_board("creative_motor_mojang", creative_motor_mojang, &[]);
      r.for_components(&["water_wheel"]).add_story_board("water_wheel", water_wheel, &[KINETIC_SOURCES]);
      r.for_components(&["large_water_wheel"]).add_story_board("large_water_wheel", large_water_wheel, &[KINETIC_SOURCES]);
      r.for_components(&["hand_crank"]).add_story_board("hand_crank", hand_crank, &[KINETIC_SOURCES]);
      r.for_components(&["copper_valve_handle"]).add_story_board("valve_handle", valve_handle, &[KINETIC_SOURCES]);
      r.for_components(&DYED_VALVE_HANDLES).add_story_board("valve_handle", valve_handle, &[]);
      r.for_components(&["rotation_speed_controller"]).add_story_board("speed_controller", speed_controller, &[]);
      r.for_components(&["speedometer"]).add_story_board("gauges", speedometer, &[]);
      r.for_components(&["stressometer"]).add_story_board("gauges", stressometer, &[]);
}

const DYED_VALVE_HANDLES: [&str; 16] = [
      "white_valve_handle",
      "orange_valve_handle",
      "magenta_valve_handle",
      "light_blue_valve_handle",
      "yellow_valve_handle",
      "lime_valve_handle",
      "pink_valve_handle",
      "gray_valve_handle",
      "light_gray_valve_handle",
      "cyan_valve_handle",
      "purple_valve_handle",
      "blue_valve_handle",
      "brown_valve_handle",
      "green_valve_handle",
      "red_valve_handle",
      "black_valve_handle",
];
