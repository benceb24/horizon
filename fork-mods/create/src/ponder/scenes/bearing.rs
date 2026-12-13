//! Create's `BearingScenes`, transliterated call for call (see `status/p3.md`, `status/p4a.md`).

#![allow(non_snake_case, unused_mut, unused_variables, unused_assignments, unused_parens, clippy::all)]

use crate::ponder::prelude::*;

pub fn windmills_as_source(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("windmill_source", "Generating Rotational Force using Windmill Bearings");
      scene.configure_base_plate(1, 1, 5);
      scene.set_scene_offset_y(-1.0);
      scene.scale_scene_view(0.9);
      scene.world().show_section(util.from_to(1, 0, 1, 5, 0, 5), Dir::Up);
      scene.world().set_block(util.at(2, -1, 0), State::new("create:white_sail").with("facing", "north"), false);
      scene.idle(5);
      let mut kinetics = util.from_to(3, 1, 1, 4, 1, 4);
      let mut largeCog = util.position(3, 2, 2);
      let mut windmill = util.at(3, 2, 1);
      scene.world().show_section(kinetics.clone().add(largeCog.clone()), Dir::Down);
      scene.idle(10);
      scene.world().show_section(util.position_at(windmill), Dir::Down);
      scene.idle(10);
      let mut anchorPos = offset(windmill, Dir::North, 1);
      scene.overlay()
         .show_outline_with_text(util.position_at(anchorPos), 60)
         .colored(Palette::Green)
         .point_at(util.block_surface(windmill, Dir::West))
         .attach_key_frame()
         .place_near_target()
         .text("Windmill Bearings attach to the block in front of them");
      scene.idle(50);
      let mut structure = scene.world().show_independent_section(util.position_at(anchorPos), Dir::South);
      scene.idle(10);

      for d in [Dir::Down, Dir::Up, Dir::North, Dir::South, Dir::West, Dir::East] {
         if d.axis() != crate::kinetics::geometry::Axis::Z {
            scene.world().show_section_and_merge(util.from_to_at(offset(anchorPos, d, 1), offset(anchorPos, d, 2)), d.opposite(), structure);
         }
      }

      scene.idle(10);
      scene.world().show_section_and_merge(util.from_to_at(offset(offset(anchorPos, Dir::Up, 1), Dir::East, 1), offset(offset(anchorPos, Dir::Up, 3), Dir::East, 1)), Dir::West, structure);
      scene.world().show_section_and_merge(util.from_to_at(offset(offset(anchorPos, Dir::Down, 1), Dir::West, 1), offset(offset(anchorPos, Dir::Down, 3), Dir::West, 1)), Dir::East, structure);
      scene.world().show_section_and_merge(util.from_to_at(offset(offset(anchorPos, Dir::East, 1), Dir::Down, 1), offset(offset(anchorPos, Dir::East, 3), Dir::Down, 1)), Dir::Up, structure);
      scene.world().show_section_and_merge(util.from_to_at(offset(offset(anchorPos, Dir::West, 1), Dir::Up, 1), offset(offset(anchorPos, Dir::West, 3), Dir::Up, 1)), Dir::Down, structure);
      scene.idle(5);

      for dx in [Dir::Down, Dir::Up, Dir::North, Dir::South, Dir::West, Dir::East] {
         if dx.axis() != crate::kinetics::geometry::Axis::Z {
            scene.effects().super_glue(offset(anchorPos, dx, 1), dx.opposite(), false);
         }
      }

      scene.idle(10);
      let mut bb1 = Aabb::of(util.at(5, 2, 0));
      let mut bb2 = Aabb::of(util.at(3, 4, 0));
      scene.overlay().chase_bounding_box_outline(Palette::Green, bb1, bb1, 1);
      scene.overlay().chase_bounding_box_outline(Palette::Green, bb1, bb1.expand_towards(-4.0, 0.0, 0.0), 75);
      scene.idle(5);
      scene.overlay().chase_bounding_box_outline(Palette::Green, bb2, bb2, 1);
      scene.overlay().chase_bounding_box_outline(Palette::Green, bb2, bb2.expand_towards(0.0, -4.0, 0.0), 80);
      scene.idle(10);
      scene.overlay().show_controls(util.center_of(util.at(5, 2, 0)), Pointing::Right, 40).with_item(item("create:super_glue"));
      scene.idle(15);
      scene.overlay()
         .show_text(60)
         .point_at(util.block_surface(util.at(1, 2, 0), Dir::North))
         .attach_key_frame()
         .place_near_target()
         .text("Create a movable structure with the help of Super Glue");
      scene.idle(70);
      scene.overlay()
         .show_text(80)
         .point_at(util.center_of_xyz(1, 3, 0))
         .attach_key_frame()
         .place_near_target()
         .text("If enough Sail-like blocks are included, this can act as a Windmill");
      scene.idle(70);
      scene.rotate_camera_y(-90.0);
      scene.idle(20);
      scene.overlay().show_controls(vsub(util.top_of(windmill), [0.5, 0.0, 0.0]), Pointing::Down, 60).right_click();
      scene.idle(7);
      scene.world().rotate_bearing(windmill, 360.0, 200);
      scene.world().rotate_section(structure, 0.0, 0.0, 360.0, 200);
      scene.world().set_kinetic_speed(largeCog.clone(), 4.0);
      scene.world().set_kinetic_speed(kinetics.clone(), -8.0);
      scene.effects().rotation_direction_indicator(offset(windmill, Dir::South, 1));
      let mut gaugePos = util.at(4, 1, 4);
      scene.effects().indicate_success(gaugePos);
      scene.idle(10);
      scene.overlay()
         .show_text(60)
         .point_at(vsub(util.top_of(windmill), [0.5, 0.0, 0.0]))
         .place_near_target()
         .attach_key_frame()
         .text("Activated with Right-Click, the Windmill Bearing will start providing Rotational Force");
      scene.idle(70);
      scene.overlay()
         .show_text(60)
         .point_at(util.block_surface(gaugePos, Dir::West))
         .colored(Palette::Slow)
         .place_near_target()
         .text("The Amount of Sail Blocks determine its Rotation Speed");
      scene.idle(90);
      let mut surface = vadd(util.block_surface(windmill, Dir::West), [0.0, 0.0, 0.125]);
      scene.overlay().show_controls(surface, Pointing::Down, 60).right_click();
      scene.overlay().show_filter_slot_input_side(surface, Dir::West, 50);
      scene.overlay().show_text(60).point_at(surface).attach_key_frame().place_near_target().text("Use the value panel to configure its rotation direction");
      scene.idle(36);
      scene.world().rotate_bearing(windmill, -135.0, 75);
      scene.world().rotate_section(structure, 0.0, 0.0, -135.0, 75);
      scene.world().modify_kinetic_speed(largeCog.clone(), |f| -f);
      scene.world().modify_kinetic_speed(kinetics.clone(), |f| -f);
      scene.effects().rotation_direction_indicator(offset(windmill, Dir::South, 1));
      scene.idle(69);
      scene.overlay().show_controls(vsub(util.top_of(windmill), [0.5, 0.0, 0.0]), Pointing::Down, 60).right_click();
      scene.idle(7);
      scene.world().rotate_bearing(windmill, -45.0, 0);
      scene.world().rotate_section(structure, 0.0, 0.0, -45.0, 0);
      scene.world().set_kinetic_speed(largeCog.clone(), 0.0);
      scene.world().set_kinetic_speed(kinetics.clone(), 0.0);
      scene.idle(10);
      scene.overlay()
         .show_text(60)
         .point_at(vsub(util.top_of(windmill), [0.5, 0.0, 0.0]))
         .place_near_target()
         .text("Right-click the Bearing anytime to stop and edit the Structure again");
      scene.idle(30);
}

pub fn windmills_any_structure(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("windmill_structure", "Windmill Contraptions");
      scene.configure_base_plate(1, 1, 5);
      scene.set_scene_offset_y(-1.0);
      scene.world().discard_mobs("minecraft:super_glue_entity");
      scene.world().show_section(util.layer(0), Dir::Up);
      scene.idle(5);
      let mut bearingPos = util.at(3, 1, 3);
      scene.world().show_section(util.position_at(bearingPos), Dir::Down);
      scene.idle(10);
      let mut contraption = scene.world().show_independent_section(util.position_at(offset(bearingPos, Dir::Up, 1)), Dir::Down);
      scene.idle(10);
      scene.world().show_section_and_merge(util.from_to(3, 2, 2, 3, 3, 1), Dir::South, contraption);
      scene.world().show_section_and_merge(util.from_to(3, 2, 4, 3, 3, 5), Dir::North, contraption);
      scene.idle(5);
      scene.world().show_section_and_merge(util.position(3, 1, 5), Dir::North, contraption);
      scene.world().show_section_and_merge(util.position(3, 4, 2), Dir::Down, contraption);
      scene.idle(5);
      scene.world().show_section_and_merge(util.position(2, 1, 5), Dir::East, contraption);
      scene.world().show_section_and_merge(util.position(3, 3, 3), Dir::Down, contraption);
      scene.idle(5);
      scene.effects().super_glue(offset(bearingPos, Dir::Up, 1), Dir::South, true);
      scene.effects().super_glue(offset(bearingPos, Dir::Up, 1), Dir::North, true);
      scene.idle(5);
      scene.effects().super_glue(util.at(3, 1, 5), Dir::Up, true);
      scene.idle(5);
      scene.effects().super_glue(util.at(3, 3, 3), Dir::Down, true);
      scene.idle(10);
      scene.overlay().show_outline(Palette::Blue, bearingPos, util.from_to(3, 2, 1, 3, 3, 2), 80);
      scene.overlay()
         .show_outline_with_text(util.from_to(3, 2, 4, 3, 3, 5), 80)
         .colored(Palette::Blue)
         .attach_key_frame()
         .text("Any Structure can count as a valid Windmill, as long as it contains at least 8 sail-like Blocks.");
      scene.idle(90);
      scene.overlay().show_controls(util.block_surface(bearingPos, Dir::West), Pointing::Left, 40).right_click();
      scene.idle(7);
      scene.mark_as_finished();
      scene.world().rotate_bearing(bearingPos, -720.0, 400);
      scene.world().rotate_section(contraption, 0.0, -720.0, 0.0, 400);
      scene.world().modify_block_entity_nbt(util.position(2, 1, 5), |nbt| put_float(nbt, crate::HARVESTER_ANIMATED_SPEED, -150.0));
      scene.idle(400);
      scene.world().modify_block_entity_nbt(util.position(2, 1, 5), |nbt| put_float(nbt, crate::HARVESTER_ANIMATED_SPEED, 0.0));
}

pub fn mechanical_bearing(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("mechanical_bearing", "Moving Structures using the Mechanical Bearing");
      scene.configure_base_plate(1, 1, 5);
      scene.set_scene_offset_y(-1.0);
      scene.world().show_section(util.layer(0), Dir::Up);
      scene.idle(5);
      scene.world().show_section(util.layer(1), Dir::Down);
      scene.idle(10);
      scene.world().show_section(util.layer(2), Dir::Down);
      scene.idle(10);
      let mut cog1 = util.position(6, 0, 4);
      let mut cog2 = util.position(5, 1, 4);
      let mut cog3 = util.position(4, 1, 3);
      let mut cog4 = util.position(3, 1, 3);
      let mut all = cog1.clone().add(cog2.clone()).add(cog3.clone()).add(cog4.clone());
      let mut bearingPos = util.at(3, 2, 3);
      scene.overlay()
         .show_outline_with_text(util.position_at(offset(bearingPos, Dir::Up, 1)), 60)
         .colored(Palette::Green)
         .point_at(util.block_surface(bearingPos, Dir::West))
         .place_near_target()
         .attach_key_frame()
         .text("Mechanical Bearings attach to the block in front of them");
      scene.idle(50);
      let mut plank = scene.world().show_independent_section(util.position_at(offset(offset(offset(bearingPos, Dir::Up, 1), Dir::East, 1), Dir::North, 1)), Dir::Down);
      scene.world().move_section(plank, util.of(-1.0, 0.0, 1.0), 0);
      scene.idle(20);
      scene.world().set_kinetic_speed(cog1.clone(), -8.0);
      scene.world().set_kinetic_speed(cog2.clone(), 8.0);
      scene.world().set_kinetic_speed(cog3.clone(), -16.0);
      scene.world().set_kinetic_speed(cog4.clone(), 16.0);
      scene.effects().rotation_speed_indicator(offset(bearingPos, Dir::Down, 1));
      scene.world().rotate_bearing(bearingPos, 360.0, 74);
      scene.world().rotate_section(plank, 0.0, 360.0, 0.0, 74);
      scene.overlay()
         .show_text(80)
         .point_at(util.top_of(offset(bearingPos, Dir::Up, 1)))
         .place_near_target()
         .attach_key_frame()
         .text("Upon receiving Rotational Force, it will assemble it into a Rotating Contraption");
      scene.idle(74);
      scene.world().set_kinetic_speed(all.clone(), 0.0);
      scene.idle(20);
      scene.world().hide_independent_section(plank, Dir::Up);
      scene.idle(15);
      let mut plank2 = util.position(4, 3, 2);
      let mut contraption = scene.world().show_independent_section(util.layers_from(3).substract(plank2.clone()), Dir::Down);
      scene.world().replace_blocks(util.from_to(2, 4, 3, 4, 3, 3), State::new("minecraft:oak_planks"), false);
      scene.idle(10);
      scene.overlay()
         .show_outline(
            Palette::Green, "glue", util.position(2, 4, 3).add(util.from_to(4, 3, 3, 2, 3, 3)).add(util.position(4, 3, 2)), 40
         );
      scene.overlay().show_controls(util.center_of(util.at(4, 3, 3)), Pointing::Right, 40).with_item(item("create:super_glue"));
      scene.idle(10);
      scene.world().show_section_and_merge(plank2.clone(), Dir::South, contraption);
      scene.idle(15);
      scene.effects().super_glue(util.at(4, 3, 2), Dir::South, true);
      scene.overlay().show_text(120).point_at(util.top_of(offset(bearingPos, Dir::Up, 1))).place_near_target().attach_key_frame().shared_text("movement_anchors");
      scene.idle(25);
      scene.world().configure_center_of_rotation(contraption, util.top_of(bearingPos));
      scene.world().set_kinetic_speed(cog1.clone(), -8.0);
      scene.world().set_kinetic_speed(cog2.clone(), 8.0);
      scene.world().set_kinetic_speed(cog3.clone(), -16.0);
      scene.world().set_kinetic_speed(cog4.clone(), 16.0);
      scene.effects().rotation_speed_indicator(offset(bearingPos, Dir::Down, 1));
      scene.world().rotate_bearing(bearingPos, 720.0, 148);
      scene.world().rotate_section(contraption, 0.0, 720.0, 0.0, 148);
      scene.idle(148);
      scene.world().set_kinetic_speed(all.clone(), 0.0);
}

pub fn bearing_modes(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("bearing_modes", "Movement Modes of the Mechanical Bearing");
      scene.configure_base_plate(1, 1, 6);
      scene.set_scene_offset_y(-1.0);
      let mut sideCog = util.position_at(util.at(7, 0, 3));
      let mut cogColumn = util.from_to(6, 1, 3, 6, 4, 3);
      let mut cogAndClutch = util.from_to(5, 3, 1, 5, 4, 2);
      let mut leverPos = util.at(5, 3, 1);
      scene.world().set_kinetic_speed(sideCog.clone(), 4.0);
      scene.world().set_kinetic_speed(cogColumn.clone(), -4.0);
      scene.world().set_kinetic_speed(cogAndClutch.clone(), 8.0);
      scene.world().toggle_redstone_power(cogAndClutch.clone());
      scene.world().show_section(util.layer(0), Dir::Up);
      scene.idle(5);
      scene.world().show_section(cogColumn.clone(), Dir::Down);
      scene.idle(5);
      scene.world().show_section(cogAndClutch.clone(), Dir::Down);
      scene.idle(10);
      let mut bearingPos = util.at(5, 2, 2);
      scene.world().show_section(util.position_at(bearingPos), Dir::Up);
      scene.idle(10);
      let mut contraption = scene.world().show_independent_section(util.from_to(5, 1, 2, 2, 1, 2), Dir::East);
      scene.world().configure_center_of_rotation(contraption, util.center_of(bearingPos));
      scene.idle(20);
      scene.world().toggle_redstone_power(cogAndClutch.clone());
      scene.effects().indicate_redstone(leverPos);
      scene.world().rotate_section(contraption, 0.0, 55.0, 0.0, 23);
      scene.world().rotate_bearing(bearingPos, 55.0, 23);
      scene.idle(24);
      scene.world().toggle_redstone_power(cogAndClutch.clone());
      scene.effects().indicate_redstone(leverPos);
      scene.world().rotate_section(contraption, 0.0, 35.0, 0.0, 0);
      scene.world().rotate_bearing(bearingPos, 35.0, 0);
      let mut target = util.top_of(offset(bearingPos, Dir::Down, 1));
      scene.overlay().show_line(Palette::Red, vadd(target, [-2.5, 0.0, 3.5]), target, 50);
      scene.overlay().show_line(Palette::Green, vadd(target, [0.0, 0.0, 4.5]), target, 50);
      scene.idle(50);
      scene.overlay()
         .show_text(100)
         .point_at(util.top_of(util.at(5, 0, 4)))
         .place_near_target()
         .colored(Palette::Red)
         .attach_key_frame()
         .text("When Stopped, the Bearing will place the structure at the nearest grid-aligned Angle");
      scene.idle(110);
      let mut blockSurface = vadd(util.block_surface(bearingPos, Dir::North), [0.0, 0.125, 0.0]);
      scene.overlay().show_filter_slot_input_side(blockSurface, Dir::North, 60);
      scene.overlay().show_controls(blockSurface, Pointing::Down, 60).right_click();
      scene.idle(10);
      scene.overlay().show_text(60).point_at(blockSurface).place_near_target().attach_key_frame().shared_text("behaviour_modify_value_panel");
      scene.idle(70);
      scene.world().modify_kinetic_speed(util.everywhere(), |f| -f);
      scene.world().toggle_redstone_power(cogAndClutch.clone());
      scene.effects().indicate_redstone(leverPos);
      scene.world().rotate_section(contraption, 0.0, -55.0, 0.0, 23);
      scene.world().rotate_bearing(bearingPos, -55.0, 23);
      scene.idle(24);
      scene.world().toggle_redstone_power(cogAndClutch.clone());
      scene.effects().indicate_redstone(leverPos);
      scene.idle(40);
      scene.overlay()
         .show_text(120)
         .colored(Palette::Green)
         .place_near_target()
         .point_at(util.block_surface(util.at(3, 1, 3), Dir::Up))
         .text("It can be configured never to revert to solid blocks, or only near the angle it started at");
      scene.idle(90);
}

pub fn stabilized_bearings(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("stabilized_bearings", "Stabilized Contraptions");
      scene.configure_base_plate(1, 1, 5);
      scene.set_scene_offset_y(-1.0);
      let mut beltAndBearing = util.from_to(3, 3, 4, 3, 1, 6);
      let mut largeCog = util.position(2, 0, 6);
      let mut parentBearingPos = util.at(3, 3, 4);
      let mut bearingPos = util.at(3, 4, 2);
      scene.world().show_section(util.layer(0), Dir::Up);
      scene.idle(5);
      scene.world().show_section(beltAndBearing.clone(), Dir::Down);
      scene.idle(10);
      let mut contraption = scene.world().show_independent_section(util.from_to(3, 3, 3, 3, 4, 3), Dir::South);
      scene.world().configure_center_of_rotation(contraption, util.center_of(parentBearingPos));
      scene.idle(20);
      scene.world().glue_block_onto(bearingPos, Dir::South, contraption);
      scene.idle(15);
      scene.overlay()
         .show_outline_with_text(util.position_at(bearingPos), 60)
         .text("Whenever Mechanical Bearings are themselves part of a moving Structure..")
         .attach_key_frame()
         .place_near_target();
      scene.idle(70);
      scene.world().set_kinetic_speed(largeCog.clone(), -8.0);
      scene.world().set_kinetic_speed(beltAndBearing.clone(), 16.0);
      scene.world().rotate_bearing(parentBearingPos, 360.0, 74);
      scene.world().rotate_section(contraption, 0.0, 0.0, 360.0, 74);
      scene.world().rotate_bearing(bearingPos, -360.0, 74);
      scene.idle(74);
      scene.world().set_kinetic_speed(largeCog.clone(), 0.0);
      scene.world().set_kinetic_speed(beltAndBearing.clone(), 0.0);
      scene.overlay()
         .show_text(60)
         .text("..they will attempt to keep themselves upright")
         .point_at(util.block_surface(bearingPos, Dir::North))
         .place_near_target();
      scene.idle(70);
      scene.overlay()
         .show_outline_with_text(util.position_at(offset(bearingPos, Dir::North, 1)), 60)
         .colored(Palette::Green)
         .text("Once again, the bearing will attach to the block in front of it")
         .attach_key_frame()
         .place_near_target();
      scene.idle(70);
      let mut subContraption = scene.world().show_independent_section(util.from_to(4, 4, 1, 2, 4, 1), Dir::South);
      scene.world().configure_center_of_rotation(subContraption, util.center_of(parentBearingPos));
      scene.world().configure_stabilization(subContraption, util.center_of(bearingPos));
      scene.idle(20);
      scene.overlay().show_text(80).text("As a result, the entire sub-Contraption will stay upright");
      scene.world().set_kinetic_speed(largeCog.clone(), -8.0);
      scene.world().set_kinetic_speed(beltAndBearing.clone(), 16.0);
      scene.world().rotate_bearing(parentBearingPos, 720.0, 148);
      scene.world().rotate_section(contraption, 0.0, 0.0, 720.0, 148);
      scene.world().rotate_bearing(bearingPos, -720.0, 148);
      scene.world().rotate_section(subContraption, 0.0, 0.0, 720.0, 148);
      scene.mark_as_finished();
      scene.idle(148);
      scene.world().set_kinetic_speed(largeCog.clone(), 0.0);
      scene.world().set_kinetic_speed(beltAndBearing.clone(), 0.0);
}

pub fn clockwork(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("clockwork_bearing", "Animating Structures using Clockwork Bearings");
      scene.configure_base_plate(1, 1, 5);
      scene.set_scene_offset_y(-1.0);
      let mut kinetics = util.from_to(3, 3, 4, 3, 1, 6);
      let mut largeCog = util.position(2, 0, 6);
      let mut bearingPos = util.at(3, 3, 3);
      scene.world().show_section(util.layer(0), Dir::Up);
      scene.idle(5);
      scene.world().show_section(kinetics.clone(), Dir::Down);
      scene.idle(10);
      scene.world().show_section(util.position_at(bearingPos), Dir::Down);
      scene.idle(10);
      scene.overlay()
         .show_outline_with_text(util.position_at(offset(bearingPos, Dir::North, 1)), 60)
         .colored(Palette::Green)
         .point_at(util.block_surface(bearingPos, Dir::West))
         .place_near_target()
         .attach_key_frame()
         .text("Clockwork Bearings attach to blocks in front of them");
      scene.idle(50);
      let mut plank = scene.world().show_independent_section(util.position(2, 3, 2), Dir::South);
      scene.world().move_section(plank, util.of(1.0, 0.0, 0.0), 0);
      scene.idle(20);
      scene.world().rotate_section(plank, 0.0, 0.0, 60.0, 25);
      scene.world().rotate_bearing(bearingPos, 60.0, 25);
      scene.world().set_kinetic_speed(kinetics.clone(), 8.0);
      scene.world().set_kinetic_speed(largeCog.clone(), -4.0);
      scene.idle(25);
      scene.overlay()
         .show_text(80)
         .point_at(util.block_surface(offset(bearingPos, Dir::North, 1), Dir::North))
         .place_near_target()
         .attach_key_frame()
         .text("Upon receiving Rotational Force, the structure will be rotated according to the hour of the day");
      scene.idle(90);
      scene.overlay().show_text(30).point_at(util.block_surface(offset(bearingPos, Dir::North, 1), Dir::North)).place_near_target().text("3:00");
      scene.world().rotate_section(plank, 0.0, 0.0, 30.0, 12);
      scene.world().rotate_bearing(bearingPos, 30.0, 12);
      scene.idle(42);
      scene.overlay().show_text(30).point_at(util.block_surface(offset(bearingPos, Dir::North, 1), Dir::North)).place_near_target().text("4:00");
      scene.world().rotate_section(plank, 0.0, 0.0, 30.0, 12);
      scene.world().rotate_bearing(bearingPos, 30.0, 12);
      scene.idle(42);
      scene.overlay().show_controls(util.top_of(bearingPos), Pointing::Down, 60).right_click();
      scene.idle(7);
      scene.world().rotate_section(plank, 0.0, 0.0, -120.0, 0);
      scene.world().rotate_bearing(bearingPos, -120.0, 0);
      scene.overlay()
         .show_text(60)
         .point_at(util.block_surface(bearingPos, Dir::West))
         .place_near_target()
         .attach_key_frame()
         .text("Right-Click the bearing to start or stop animating the structure");
      scene.idle(70);
      scene.world().hide_independent_section(plank, Dir::North);
      scene.idle(15);
      scene.world().replace_blocks(util.from_to(3, 3, 1, 3, 4, 2), State::new("minecraft:oak_planks"), false);
      let mut hourHand = scene.world().show_independent_section(util.from_to(3, 3, 1, 3, 5, 2), Dir::South);
      scene.world().configure_center_of_rotation(hourHand, util.center_of(bearingPos));
      scene.idle(15);
      scene.overlay().show_controls(util.center_of(util.at(3, 4, 1)), Pointing::Right, 40).with_item(item("create:super_glue"));
      scene.overlay()
         .show_outline_with_text(util.from_to(3, 3, 1, 3, 4, 2), 80)
         .place_near_target()
         .attach_key_frame()
         .colored(Palette::Green)
         .shared_text("movement_anchors");
      scene.idle(90);
      scene.overlay().show_controls(util.block_surface(bearingPos, Dir::West), Pointing::Left, 20).right_click();
      scene.idle(7);
      scene.world().rotate_section(hourHand, 0.0, 0.0, 120.0, 50);
      scene.world().rotate_bearing(bearingPos, 120.0, 50);
      scene.idle(60);
      scene.overlay()
         .show_outline_with_text(util.position_at(offset(bearingPos, Dir::North, 3)), 80)
         .place_near_target()
         .colored(Palette::Blue)
         .attach_key_frame()
         .text("In front of the Hour Hand, a second structure can be added");
      scene.idle(90);
      scene.overlay().show_controls(util.block_surface(bearingPos, Dir::West), Pointing::Left, 20).right_click();
      scene.idle(7);
      scene.world().rotate_section(hourHand, 0.0, 0.0, -120.0, 0);
      scene.world().rotate_bearing(bearingPos, -120.0, 0);
      scene.idle(10);
      scene.world()
         .set_block(util.at(3, 3, 0), State::new("minecraft:stone_brick_wall").with("south_wall", "tall"), false);
      let mut minuteHand = scene.world().show_independent_section(util.from_to(3, 3, 0, 3, 6, 0), Dir::South);
      scene.world().configure_center_of_rotation(minuteHand, util.center_of(bearingPos));
      scene.idle(30);
      scene.overlay().show_outline(Palette::Blue, minuteHand, util.from_to(3, 3, 0, 3, 6, 0), 85);
      scene.overlay()
         .show_outline_with_text(util.from_to(3, 3, 1, 3, 4, 2), 80)
         .place_near_target()
         .colored(Palette::Green)
         .text("Ensure that the two Structures are not glued to each other");
      scene.idle(90);
      scene.overlay().show_controls(util.block_surface(bearingPos, Dir::West), Pointing::Left, 20).right_click();
      scene.idle(7);
      scene.world().rotate_section(hourHand, 0.0, 0.0, 120.0, 50);
      scene.world().rotate_section(minuteHand, 0.0, 0.0, 180.0, 75);
      scene.world().rotate_bearing(bearingPos, 120.0, 50);
      scene.idle(90);
      scene.world().rotate_section(minuteHand, 0.0, 0.0, 6.0, 3);
      scene.overlay()
         .show_text(80)
         .place_near_target()
         .point_at(util.block_surface(offset(bearingPos, Dir::North, 3), Dir::North))
         .colored(Palette::Green)
         .text("The Second Structure will now rotate as the Minute Hand");
      scene.mark_as_finished();

      for i in 0..40 {
         scene.idle(23);
         scene.world().rotate_section(minuteHand, 0.0, 0.0, 6.0, 3);
         if i == 29 {
            scene.world().rotate_section(hourHand, 0.0, 0.0, 30.0, 20);
         }
      }
}

pub fn sail(scene: &mut SceneBuilder<'_>, util: &Util) {
      sails(scene, util, false);
}

pub fn sail_frame(scene: &mut SceneBuilder<'_>, util: &Util) {
      sails(scene, util, true);
}

fn sails(scene: &mut SceneBuilder<'_>, util: &Util, frame: bool) {
      let mut plural = if frame { "Sail Frames" } else { "Sails" };
      scene.title(if frame { "sail_frame" } else { "sail" }, &format!("Assembling Windmills using {plural}"));
      scene.configure_base_plate(0, 0, 5);
      scene.scale_scene_view(0.9);
      scene.world().show_section(util.layer(0), Dir::Up);
      scene.idle(5);
      let mut bearingPos = util.at(2, 1, 2);
      scene.world().show_section(util.position_at(bearingPos), Dir::Down);
      scene.idle(5);
      let mut plank = scene.world().show_independent_section(util.position_at(offset(bearingPos, Dir::Up, 1)), Dir::Down);
      scene.idle(10);

      for i in 0..3 {
         for d in [Dir::South, Dir::West, Dir::North, Dir::East] {
            let mut location = offset(offset(bearingPos, Dir::Up, i + 1), d, 1);
            if frame {
               scene.world()
                  .modify_block(
                     location,
                     |s| {
                        let facing = s.get("facing").unwrap_or("north").to_string();
                        *s = State::new("create:sail_frame").with("facing", facing);
                     },
                     false
                  );
            }

            scene.world().show_section_and_merge(util.position_at(location), d.opposite(), plank);
            scene.idle(2);
         }
      }

      scene.overlay()
         .show_text(70)
         .text(&format!("{plural} are handy blocks to create Windmills with"))
         .point_at(util.block_surface(util.at(1, 3, 2), Dir::West))
         .place_near_target()
         .attach_key_frame();
      scene.idle(80);
      scene.overlay()
         .show_outline_with_text(util.position_at(offset(bearingPos, Dir::Up, 1)), 80)
         .colored(Palette::Green)
         .text("They will attach to blocks and each other without the need of Super Glue or Chassis Blocks")
         .attach_key_frame()
         .place_near_target();
      scene.idle(40);
      scene.world().configure_center_of_rotation(plank, util.center_of(bearingPos));
      if !frame {
         scene.world().rotate_bearing(bearingPos, 180.0, 75);
         scene.world().rotate_section(plank, 0.0, 180.0, 0.0, 75);
         scene.idle(76);
         scene.world().rotate_bearing(bearingPos, 180.0, 0);
         scene.world().rotate_section(plank, 0.0, 180.0, 0.0, 0);
         scene.rotate_camera_y(-30.0);
         scene.idle(10);
         scene.overlay()
            .show_controls(util.block_surface(util.at(2, 3, 1), Dir::North), Pointing::Right, 30)
            .with_item(item("minecraft:blue_dye"));
         scene.idle(7);
         scene.world()
            .set_block(
               util.at(2, 3, 1), State::new("create:blue_sail").with("facing", "west"), false
            );
         scene.idle(10);
         scene.overlay()
            .show_text(40)
            .colored(Palette::Blue)
            .text("Right-Click with Dye to paint them")
            .attach_key_frame()
            .point_at(util.block_surface(util.at(2, 3, 1), Dir::West))
            .place_near_target();
         scene.idle(20);
         scene.overlay()
            .show_controls(util.block_surface(util.at(2, 3, 1), Dir::North), Pointing::Right, 30)
            .with_item(item("minecraft:blue_dye"));
         scene.idle(7);
         scene.world()
            .replace_blocks(
               util.from_to(2, 2, 1, 2, 4, 1),
               State::new("create:blue_sail").with("facing", "west"),
               false
            );
         scene.idle(20);
         scene.world().rotate_bearing(bearingPos, 90.0, 33);
         scene.world().rotate_section(plank, 0.0, 90.0, 0.0, 33);
         scene.idle(40);
         scene.overlay()
            .show_controls(util.block_surface(util.at(2, 3, 1), Dir::North), Pointing::Right, 30)
            .with_item(item("minecraft:shears"));
         scene.idle(7);
         scene.world().set_block(util.at(3, 3, 2), State::new("create:sail_frame").with("facing", "north"), false);
         scene.idle(10);
         scene.overlay()
            .show_text(40)
            .text("Right-Click with Shears to turn them back into frames")
            .attach_key_frame()
            .point_at(util.block_surface(util.at(2, 3, 1), Dir::West))
            .place_near_target();
         scene.idle(20);
         scene.overlay()
            .show_controls(util.block_surface(util.at(2, 3, 1), Dir::North), Pointing::Right, 30)
            .with_item(item("minecraft:shears"));
         scene.idle(7);
         scene.world()
            .replace_blocks(
               util.from_to(3, 2, 2, 3, 4, 2), State::new("create:sail_frame").with("facing", "north"), false
            );
         scene.idle(20);
      }

      scene.world().rotate_bearing(bearingPos, 720.0, 300);
      scene.world().rotate_section(plank, 0.0, 720.0, 0.0, 300);
}

/// `AllCreatePonderScenes.register`, the `BearingScenes` part.
pub fn register(r: &mut Registry) {
      r.for_components(&["windmill_bearing"])
         .add_story_board("windmill_bearing/source", windmills_as_source, &[KINETIC_SOURCES])
         .add_story_board("windmill_bearing/structure", windmills_any_structure, &[MOVEMENT_ANCHOR]);
      r.for_components(&["white_sail"]).add_story_board("sail", sail, &[]);
      r.for_components(&["sail_frame"]).add_story_board("sail", sail_frame, &[]);
      r.for_components(&["mechanical_bearing"])
         .add_story_board("mechanical_bearing/anchor", mechanical_bearing, &[KINETIC_APPLIANCES, MOVEMENT_ANCHOR])
         .add_story_board("mechanical_bearing/modes", bearing_modes, &[])
         .add_story_board("mechanical_bearing/stabilized", stabilized_bearings, &[CONTRAPTION_ACTOR]);
      r.for_components(&["clockwork_bearing"])
         .add_story_board("clockwork_bearing", clockwork, &[KINETIC_APPLIANCES, MOVEMENT_ANCHOR]);
}
