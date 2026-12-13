//! Create's `GantryScenes`, transliterated call for call (see `status/p3.md`, `status/p4a.md`).

#![allow(non_snake_case, unused_mut, unused_variables, unused_assignments, unused_parens, clippy::all)]

use crate::ponder::prelude::*;

pub fn intro_for_pinion(scene: &mut SceneBuilder<'_>, util: &Util) {
      intro(scene, util, true);
}

pub fn intro_for_shaft(scene: &mut SceneBuilder<'_>, util: &Util) {
      intro(scene, util, false);
}

pub fn redstone(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("gantry_redstone", "Gantry Power Propagation");
      scene.world().modify_kinetic_speed(util.everywhere(), |f| -f);
      let mut leverRedstone = util.from_to(3, 1, 0, 3, 1, 1);
      let mut shaft = util.from_to(0, 1, 2, 4, 1, 2);
      let mut shaftAndCog = util.from_to(0, 1, 2, 5, 1, 2);
      scene.configure_base_plate(0, 0, 5);
      scene.world().show_section(util.layer(0).add(leverRedstone.clone()), Dir::Up);
      scene.idle(10);
      scene.world().show_section(shaftAndCog.clone(), Dir::Down);
      scene.idle(10);
      let mut gantryPos = util.at(4, 2, 2);
      let mut gantry = scene.world().show_independent_section(util.position_at(gantryPos), Dir::Down);
      scene.idle(15);
      scene.world().move_section(gantry, util.of(-3.0, 0.0, 0.0), 40);
      scene.idle(40);
      scene.world().toggle_redstone_power(shaft.clone());
      scene.world().toggle_redstone_power(util.position(3, 1, 0));
      scene.world().toggle_redstone_power(util.position(3, 1, 1));
      scene.effects().indicate_redstone(util.at(3, 1, 0));
      scene.world().modify_kinetic_speed(util.position_at(gantryPos), |f| 32.0);
      scene.idle(40);
      let mut cogPos = util.at(1, 2, 1);
      scene.overlay()
         .show_text(60)
         .attach_key_frame()
         .colored(Palette::Red)
         .point_at(util.center_of(offset(offset(cogPos, Dir::Down, 1), Dir::South, 1)))
         .text("Redstone-powered gantry shafts stop moving their carriages")
         .place_near_target();
      scene.idle(70);
      let mut cogSelection = util.position_at(cogPos);
      scene.world().show_section(cogSelection.clone(), Dir::South);
      scene.world().modify_kinetic_speed(cogSelection.clone(), |f| 32.0);
      scene.overlay()
         .show_text(180)
         .colored(Palette::Green)
         .point_at(util.block_surface(cogPos, Dir::North))
         .text("Instead, its rotational force is relayed to the carriages' output shaft")
         .place_near_target();
      scene.idle(10);
      scene.effects().rotation_speed_indicator(cogPos);
      scene.mark_as_finished();
}

pub fn direction(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("gantry_direction", "Gantry Movement Direction");
      scene.configure_base_plate(0, 0, 5);
      scene.world().modify_kinetic_speed(util.everywhere(), |f| -f);
      scene.world().show_section(util.layer(0), Dir::Up);
      scene.idle(10);
      let mut shaftAndGearshiftAndLever = util.from_to(0, 1, 2, 5, 2, 2);
      let mut shafts = util.from_to(0, 1, 2, 3, 1, 2);
      scene.world().show_section(shaftAndGearshiftAndLever.clone(), Dir::Down);
      scene.overlay().show_text(60).text("Gantry Shafts can have opposite orientations").point_at(util.of(2.0, 1.5, 2.5)).place_near_target();
      scene.idle(60);
      let mut gantry1 = scene.world().show_independent_section(util.position(0, 1, 3), Dir::North);
      let mut gantry2 = scene.world().show_independent_section(util.position(3, 1, 3), Dir::North);
      scene.idle(10);
      scene.world().move_section(gantry1, util.of(1.0, 0.0, 0.0), 20);
      scene.world().move_section(gantry2, util.of(-1.0, 0.0, 0.0), 20);
      scene.overlay()
         .show_text(80)
         .attach_key_frame()
         .text("The movement direction of carriages depend on their shafts' orientation")
         .point_at(util.top_of_xyz(1, 1, 3))
         .place_near_target();
      scene.idle(80);
      let mut lastShaft = util.at(0, 1, 2);
      let mut flip = true;

      for i in 0..3 {
         scene.world().modify_blocks(util.from_to(4, 1, 2, 4, 2, 2), |s| {
            let on = s.get("powered") == Some("true");
            s.set("powered", if on { "false" } else { "true" });
         }, false);
         scene.effects().indicate_redstone(util.at(4, 2, 2));
         scene.world().move_section(gantry1, util.of(if flip { -1.0 } else { 1.0 }, 0.0, 0.0), 20);
         scene.world().move_section(gantry2, util.of(if flip { 1.0 } else { -1.0 }, 0.0, 0.0), 20);
         scene.world().modify_kinetic_speed(shafts.clone(), |f| -f);
         scene.effects().rotation_direction_indicator(offset(lastShaft, Dir::East, if flip { 1 } else { 0 }));
         scene.idle(20);
         if i == 0 {
            scene.overlay()
               .show_text(80)
               .attach_key_frame()
               .text("...as well as the rotation direction of the shaft")
               .point_at(util.block_surface(lastShaft, Dir::West))
               .place_near_target();
         }

         scene.idle(30);
         flip = !flip;
      }

      let mut kinetics = util.from_to(0, 2, 3, 3, 3, 3);
      let mut gears1 = util.from_to(0, 1, 3, 0, 3, 3);
      let mut gears2 = util.from_to(3, 1, 3, 3, 3, 3);
      scene.world().show_section(kinetics.clone(), Dir::Down);
      scene.world().show_section(util.from_to(0, 1, 0, 4, 1, 1), Dir::South);
      scene.idle(20);
      let mut leverPos = util.at(4, 1, 0);
      scene.world()
         .modify_blocks(
            util.from_to(1, 1, 0, 3, 1, 1),
            |s| {
               if s.get("power").is_some() {
                  s.set("power", "15");
               }
            },
            false
         );
      scene.world().toggle_redstone_power(util.position_at(leverPos));
      scene.world().toggle_redstone_power(shafts.clone());
      scene.effects().indicate_redstone(leverPos);
      scene.world().modify_kinetic_speed(gears1.clone(), |f| -32.0);
      scene.world().modify_kinetic_speed(gears2.clone(), |f| 32.0);
      scene.idle(20);
      scene.overlay()
         .show_text(120)
         .attach_key_frame()
         .text("Same rules apply for the propagated rotation")
         .point_at(util.top_of_xyz(0, 3, 3))
         .place_near_target();
      scene.idle(20);

      for flip2 in [true, false] {
         scene.effects().rotation_direction_indicator(util.at(0, 3, 3));
         scene.effects().rotation_direction_indicator(util.at(3, 3, 3));
         scene.idle(60);
         scene.world().modify_blocks(util.from_to(4, 1, 2, 4, 2, 2), |s| {
            let on = s.get("powered") == Some("true");
            s.set("powered", if on { "false" } else { "true" });
         }, false);
         scene.effects().indicate_redstone(util.at(4, 2, 2));
         scene.world().modify_kinetic_speed(gears1.clone(), |f| -f);
         scene.world().modify_kinetic_speed(gears2.clone(), |f| -f);
         if !flip2 {
            scene.effects().rotation_direction_indicator(util.at(0, 3, 3));
            scene.effects().rotation_direction_indicator(util.at(3, 3, 3));
            scene.mark_as_finished();
         }
      }
}

pub fn subgantry(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("gantry_cascaded", "Cascaded Gantries");
      scene.configure_base_plate(0, 0, 5);
      scene.set_scene_offset_y(-1.0);
      scene.world().modify_kinetic_speed(util.everywhere(), |f| -2.0 * f);
      scene.world().show_section(util.layer(0).add(util.column(5, 3)).add(util.from_to(2, 1, 3, 4, 1, 3)), Dir::Up);
      scene.idle(10);
      let mut gantryPos = util.at(5, 1, 2);
      let mut gantryPos2 = util.at(3, 2, 2);
      let mut gantry = scene.world().show_independent_section(util.position_at(gantryPos), Dir::South);
      scene.idle(5);
      scene.world().show_section_and_merge(util.from_to(0, 1, 2, 4, 1, 2), Dir::East, gantry);
      scene.idle(15);
      scene.world().move_section(gantry, util.of(0.0, 2.0, 0.0), 40);
      scene.overlay().show_text(60).attach_key_frame().text("Gantry shafts attach to a carriage without the need of super glue").independent(20);
      scene.idle(40);
      scene.world().modify_kinetic_speed(util.everywhere(), |f| -f);
      scene.world().move_section(gantry, util.of(0.0, -2.0, 0.0), 40);
      scene.idle(40);
      let mut secondGantry = scene.world().show_independent_section(util.position_at(gantryPos2), Dir::Down);
      scene.idle(15);
      scene.overlay().show_text(60).attach_key_frame().text("Same applies for carriages on moved Gantry Shafts").independent(20);
      scene.idle(15);
      scene.world().move_section(gantry, util.of(0.0, 2.0, 0.0), 40);
      scene.world().move_section(secondGantry, util.of(0.0, 2.0, 0.0), 40);
      scene.idle(40);
      let mut leverPos = util.at(2, 1, 3);
      scene.world().toggle_redstone_power(util.position_at(leverPos));
      scene.world().toggle_redstone_power(util.from_to(3, 1, 3, 4, 1, 3));
      scene.world().toggle_redstone_power(util.from_to(5, 1, 3, 5, 4, 3));
      scene.world().modify_kinetic_speed(util.from_to(0, 1, 2, 5, 1, 2), |f| -32.0);
      scene.effects().indicate_redstone(leverPos);
      scene.world().move_section(secondGantry, util.of(-3.0, 0.0, 0.0), 60);
      scene.idle(20);
      scene.overlay().show_text(120).text("Thus, a gantry system can be cascaded to cover multiple axes of movement").independent(20);
}

fn intro(scene: &mut SceneBuilder<'_>, util: &Util, pinion: bool) {
      let mut id = if pinion { "gantry_carriage" } else { "gantry_shaft" };
      let mut title = if pinion { "Using Gantry Carriages" } else { "Using Gantry Shafts" };
      scene.title(id, title);
      scene.world().modify_kinetic_speed(util.everywhere(), |f| -2.0 * f);
      scene.configure_base_plate(0, 0, 5);
      scene.world().show_section(util.layer(0), Dir::Up);
      scene.idle(10);
      scene.world().show_section(util.layer(1), Dir::Down);
      scene.idle(10);
      let mut gantry = scene.world().show_independent_section(util.layer(2), Dir::Down);
      scene.idle(10);
      let mut centralShaft = util.at(2, 1, 2);
      scene.world().move_section(gantry, util.of(-4.0, 0.0, 0.0), 60);
      let mut text = if pinion {
         "Gantry Carriages can mount to and slide along a Gantry Shaft."
      } else {
         "Gantry Shafts form the basis of a gantry setup. Attached Carriages will move along them."
      };
      scene.overlay().show_text(80).attach_key_frame().text(text).point_at(util.center_of(centralShaft));
      scene.idle(80);
      scene.world().hide_independent_section(gantry, Dir::Up);
      scene.idle(10);
      gantry = scene.world().show_independent_section(util.layer(2), Dir::Down);
      let mut gantryTop = util.top_of_xyz(4, 2, 2);
      scene.world().modify_kinetic_speed(util.everywhere(), |f| 0.0);
      scene.overlay().show_text(40).attach_key_frame().text("Gantry setups can move attached Blocks.").point_at(gantryTop).place_near_target();
      scene.idle(30);
      let mut planks = util.position(5, 3, 1);
      scene.world().show_section_and_merge(util.layers_from(3).substract(planks.clone()), Dir::Down, gantry);
      scene.world().replace_blocks(util.from_to(5, 3, 2, 3, 4, 2), State::new("minecraft:oak_planks"), false);
      scene.idle(10);
      scene.world().show_section_and_merge(planks.clone(), Dir::South, gantry);
      scene.idle(10);
      scene.overlay()
         .show_outline(
            Palette::Green, "glue", util.position(3, 4, 2).add(util.from_to(3, 3, 2, 5, 3, 2)).add(util.position(5, 3, 1)), 40
         );
      scene.overlay().show_controls(util.center_of(util.at(3, 3, 2)), Pointing::Up, 40).with_item(item("create:super_glue"));
      scene.effects().super_glue(util.at(5, 3, 1), Dir::South, true);
      scene.idle(20);
      scene.overlay()
         .show_text(80)
         .attach_key_frame()
         .shared_text("movement_anchors")
         .point_at(util.block_surface(util.at(3, 3, 2), Dir::West))
         .place_near_target();
      scene.idle(80);
      scene.world().modify_kinetic_speed(util.layer(0), |f| 32.0);
      scene.world().modify_kinetic_speed(util.layer(1), |f| -64.0);
      scene.world().move_section(gantry, util.of(-4.0, 0.0, 0.0), 60);
      scene.idle(20);
      scene.mark_as_finished();
}

/// `AllCreatePonderScenes.register`, the `GantryScenes` part.
pub fn register(r: &mut Registry) {
      r.for_components(&["gantry_shaft"])
         .add_story_board("gantry/intro", intro_for_shaft, &[KINETIC_APPLIANCES, MOVEMENT_ANCHOR]);
      r.for_components(&["gantry_carriage"])
         .add_story_board("gantry/intro", intro_for_pinion, &[KINETIC_APPLIANCES, MOVEMENT_ANCHOR]);
      r.for_components(&["gantry_shaft", "gantry_carriage"])
         .add_story_board("gantry/redstone", redstone, &[])
         .add_story_board("gantry/direction", direction, &[])
         .add_story_board("gantry/subgantry", subgantry, &[]);
}
