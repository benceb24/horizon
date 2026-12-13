//! Create's `PistonScenes`, transliterated call for call (see `status/p3.md`, `status/p4a.md`).

#![allow(non_snake_case, unused_mut, unused_variables, unused_assignments, unused_parens, clippy::all)]

use crate::ponder::prelude::*;

pub fn movement(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("mechanical_piston", "Moving Structures using Mechanical Pistons");
      scene.configure_base_plate(0, 0, 5);
      scene.world().show_section(util.layer(0).add(util.position(0, 1, 2)), Dir::Up);
      let mut kinetics = util.from_to(3, 1, 3, 3, 1, 2);
      let mut piston = util.at(3, 1, 2);
      let mut leverPos = util.at(3, 2, 4);
      let mut shaft = util.at(3, 1, 3);
      scene.idle(5);
      scene.world().show_section(util.from_to(3, 1, 3, 3, 2, 5), Dir::Down);
      scene.idle(10);
      scene.world().show_section(util.position_at(piston), Dir::Down);
      let mut contraption = scene.world().show_independent_section(util.position(3, 1, 1), Dir::Down);
      scene.world().move_section(contraption, util.of(0.0, 0.0, 1.0), 0);
      scene.idle(20);
      scene.world().show_section_and_merge(util.position_at(offset(offset(piston, Dir::North, 1), Dir::East, 1)), Dir::Down, contraption);
      scene.idle(5);
      scene.world().show_section_and_merge(util.position_at(offset(offset(piston, Dir::North, 1), Dir::East, 2)), Dir::Down, contraption);
      scene.world().show_section_and_merge(util.position_at(offset(offset(piston, Dir::North, 1), Dir::West, 1)), Dir::Down, contraption);
      scene.idle(15);
      scene.effects().indicate_redstone(leverPos);
      scene.world().toggle_redstone_power(util.from_to_at(leverPos, offset(leverPos, Dir::Down, 1)));
      scene.world().modify_kinetic_speed(kinetics.clone(), |f| -f);
      scene.effects().rotation_direction_indicator(shaft);
      scene.world().move_section(contraption, util.of(-2.0, 0.0, 0.0), 40);
      scene.overlay()
         .show_text(55)
         .point_at(util.top_of(piston))
         .place_near_target()
         .attach_key_frame()
         .text("Mechanical Pistons can move blocks in front of them");
      scene.idle(65);
      scene.overlay()
         .show_text(45)
         .point_at(util.block_surface(shaft, Dir::South))
         .place_near_target()
         .text("Speed and direction of movement depend on the Rotational Input");
      scene.world().set_block(util.at(2, 1, 1), State::new("minecraft:air"), false);
      scene.world().set_block(util.at(0, 1, 2), State::new("minecraft:oak_planks"), false);
      scene.effects().indicate_redstone(leverPos);
      scene.world().toggle_redstone_power(util.from_to_at(leverPos, offset(leverPos, Dir::Down, 1)));
      scene.world().modify_kinetic_speed(kinetics.clone(), |f| -f);
      scene.effects().rotation_direction_indicator(shaft);
      scene.world().move_section(contraption, util.of(2.0, 0.0, 0.0), 40);
      scene.idle(60);
      scene.overlay()
         .show_controls(util.block_surface(piston, Dir::West), Pointing::Down, 30)
         .right_click()
         .with_item(item("minecraft:slime_ball"));
      scene.idle(7);
      scene.world().modify_block(offset(piston, Dir::North, 1), |s| *s = s.clone().with("type", "sticky"), false);
      scene.effects().super_glue(piston, Dir::West, true);
      scene.idle(33);
      scene.effects().indicate_redstone(leverPos);
      scene.world().toggle_redstone_power(util.from_to_at(leverPos, offset(leverPos, Dir::Down, 1)));
      scene.world().modify_kinetic_speed(kinetics.clone(), |f| -f);
      scene.effects().rotation_direction_indicator(shaft);
      scene.world().move_section(contraption, util.of(-2.0, 0.0, 0.0), 40);
      scene.idle(25);
      scene.overlay()
         .show_text(60)
         .point_at(util.top_of(piston))
         .place_near_target()
         .attach_key_frame()
         .text("Sticky Mechanical Pistons can pull the attached blocks back");
      scene.idle(20);
      scene.world().set_block(util.at(2, 1, 1), State::new("minecraft:oak_planks"), false);
      scene.world().set_block(util.at(0, 1, 2), State::new("minecraft:air"), false);
      scene.effects().indicate_redstone(leverPos);
      scene.world().toggle_redstone_power(util.from_to_at(leverPos, offset(leverPos, Dir::Down, 1)));
      scene.world().modify_kinetic_speed(kinetics.clone(), |f| -f);
      scene.effects().rotation_direction_indicator(shaft);
      scene.world().move_section(contraption, util.of(2.0, 0.0, 0.0), 40);
      scene.idle(50);
      scene.world().set_block(util.at(2, 1, 1), State::new("minecraft:air"), false);
      scene.world().replace_blocks(util.from_to(2, 3, 2, 2, 2, 0), State::new("minecraft:oak_planks"), false);
      scene.overlay()
         .show_outline(
            Palette::Green,
            "glue",
            util.from_to(2, 2, 3, 2, 1, 3).add(util.from_to(2, 1, 3, 2, 1, 1)).add(util.position(1, 1, 1)),
            40
         );
      scene.overlay().show_controls(util.center_of(util.at(2, 2, 0)), Pointing::Right, 40).with_item(item("create:super_glue"));
      let mut chassis = scene.world().show_independent_section(util.from_to(2, 2, 0, 2, 3, 2), Dir::Down);
      scene.world().move_section(chassis, util.of(0.0, -1.0, 1.0), 0);
      scene.add_keyframe();
      scene.idle(5);
      scene.world().show_section_and_merge(util.position(1, 2, 0), Dir::East, chassis);
      scene.idle(15);
      scene.effects().super_glue(offset(offset(piston, Dir::West, 1), Dir::North, 1), Dir::West, true);
      scene.overlay().show_text(80).point_at(util.top_of(offset(piston, Dir::West, 1))).place_near_target().shared_text("movement_anchors");
      scene.idle(90);
      scene.effects().indicate_redstone(leverPos);
      scene.world().toggle_redstone_power(util.from_to_at(leverPos, offset(leverPos, Dir::Down, 1)));
      scene.world().modify_kinetic_speed(kinetics.clone(), |f| -f);
      scene.effects().rotation_direction_indicator(shaft);
      scene.world().move_section(contraption, util.of(-2.0, 0.0, 0.0), 40);
      scene.world().move_section(chassis, util.of(-2.0, 0.0, 0.0), 40);
}

pub fn poles(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("piston_pole", "Piston Extension Poles");
      scene.configure_base_plate(0, 0, 5);
      scene.world().show_section(util.layer(0), Dir::Up);
      scene.world().modify_kinetic_speed(util.everywhere(), |f| -f);
      let mut kinetics = util.from_to(3, 1, 3, 3, 1, 2);
      let mut piston = util.at(3, 1, 2);
      scene.idle(5);
      scene.world().show_section(util.from_to(3, 1, 3, 3, 2, 5), Dir::Down);
      scene.idle(10);
      scene.world().show_section(util.position_at(piston), Dir::Down);
      let mut contraption = scene.world().show_independent_section(util.position(3, 1, 1), Dir::Down);
      scene.world().move_section(contraption, util.of(0.0, 0.0, 1.0), 0);
      scene.idle(20);
      let mut leverPos = util.at(3, 2, 4);
      scene.effects().indicate_redstone(leverPos);
      scene.world().toggle_redstone_power(util.from_to_at(leverPos, offset(leverPos, Dir::Down, 1)));
      scene.world().set_kinetic_speed(kinetics.clone(), 16.0);
      scene.idle(10);
      scene.overlay()
         .show_outline_with_text(util.position_at(piston), 50)
         .colored(Palette::Red)
         .place_near_target()
         .attach_key_frame()
         .text("Without attached Poles, a Mechanical Piston cannot move");
      scene.idle(60);
      scene.effects().indicate_redstone(leverPos);
      scene.world().toggle_redstone_power(util.from_to_at(leverPos, offset(leverPos, Dir::Down, 1)));
      scene.world().set_kinetic_speed(kinetics.clone(), 0.0);
      scene.idle(5);
      scene.world().show_section_and_merge(util.position_at(offset(offset(piston, Dir::North, 1), Dir::East, 1)), Dir::Down, contraption);
      scene.idle(5);
      scene.world().show_section_and_merge(util.position_at(offset(offset(piston, Dir::North, 1), Dir::East, 2)), Dir::Down, contraption);
      scene.idle(10);
      scene.overlay().show_outline(Palette::Red, new_slot(), util.from_to_at(offset(piston, Dir::East, 1), offset(piston, Dir::East, 2)), 100);
      scene.overlay()
         .show_outline_with_text(util.from_to_at(offset(piston, Dir::West, 1), offset(piston, Dir::West, 2)), 100)
         .text("The Length of pole added at its back determines the Extension Range")
         .attach_key_frame()
         .place_near_target()
         .colored(Palette::Green);
      scene.idle(110);
      scene.world().show_section_and_merge(util.position_at(offset(offset(piston, Dir::North, 1), Dir::West, 1)), Dir::East, contraption);
      scene.idle(10);
      let mut birb = scene.special().create_birb(util.top_of(offset(piston, Dir::West, 1)), ParrotPose::FaceCursor);
      scene.idle(15);
      scene.effects().indicate_redstone(leverPos);
      scene.world().toggle_redstone_power(util.from_to_at(leverPos, offset(leverPos, Dir::Down, 1)));
      scene.world().set_kinetic_speed(kinetics.clone(), 16.0);
      scene.world().move_section(contraption, util.of(-2.0, 0.0, 0.0), 40);
      scene.special().move_parrot(birb, util.of(-2.0, 0.0, 0.0), 40);
}

pub fn movement_modes(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("mechanical_piston_modes", "Movement Modes of the Mechanical Piston");
      scene.configure_base_plate(0, 0, 5);
      let mut rose = util.from_to(0, 2, 2, 0, 1, 2);
      scene.world().show_section(util.layer(0).add(rose.clone()), Dir::Up);
      let mut kinetics = util.from_to(3, 1, 3, 3, 1, 2);
      let mut piston = util.at(3, 1, 2);
      let mut leverPos = util.at(3, 2, 4);
      let mut shaft = util.at(3, 1, 3);
      scene.idle(5);
      scene.world().show_section(util.from_to(3, 1, 3, 3, 2, 5), Dir::Down);
      scene.idle(10);
      scene.world().show_section(util.position_at(piston), Dir::Down);
      let mut contraption = scene.world().show_independent_section(util.position(3, 1, 1), Dir::Down);
      scene.world().move_section(contraption, util.of(0.0, 0.0, 1.0), 0);
      scene.idle(20);
      scene.world().show_section_and_merge(util.position_at(offset(offset(piston, Dir::North, 1), Dir::East, 1)), Dir::Down, contraption);
      scene.idle(5);
      scene.world().show_section_and_merge(util.position_at(offset(offset(piston, Dir::North, 1), Dir::East, 2)), Dir::Down, contraption);
      scene.world().show_section_and_merge(util.position_at(offset(offset(piston, Dir::North, 1), Dir::West, 1)), Dir::Down, contraption);
      scene.idle(5);
      scene.world().show_section_and_merge(util.position_at(offset(offset(offset(piston, Dir::North, 1), Dir::West, 1), Dir::Up, 1)), Dir::Down, contraption);
      scene.idle(15);
      scene.effects().super_glue(offset(piston, Dir::West, 1), Dir::Up, true);
      scene.idle(10);
      scene.effects().indicate_redstone(leverPos);
      scene.world().toggle_redstone_power(util.from_to_at(leverPos, offset(leverPos, Dir::Down, 1)));
      scene.world().modify_kinetic_speed(kinetics.clone(), |f| -f);
      scene.effects().rotation_direction_indicator(shaft);
      scene.world().move_section(contraption, util.of(-2.0, 0.0, 0.0), 40);
      scene.idle(40);
      scene.world().destroy_block(util.at(0, 1, 2));
      scene.world().destroy_block(util.at(0, 2, 2));
      scene.idle(10);
      scene.overlay()
         .show_outline_with_text(rose.clone(), 70)
         .text("Whenever Pistons stop moving, the moved structure reverts to blocks")
         .attach_key_frame()
         .colored(Palette::Red);
      scene.idle(80);
      scene.effects().indicate_redstone(leverPos);
      scene.world().toggle_redstone_power(util.from_to_at(leverPos, offset(leverPos, Dir::Down, 1)));
      scene.world().modify_kinetic_speed(kinetics.clone(), |f| -f);
      scene.effects().rotation_direction_indicator(shaft);
      scene.world().move_section(contraption, util.of(2.0, 0.0, 0.0), 40);
      scene.world().hide_section(rose.clone(), Dir::Up);
      scene.idle(50);
      scene.world().set_block(util.at(0, 1, 2), State::new("minecraft:rose_bush"), false);
      scene.world()
         .set_block(util.at(0, 2, 2), State::new("minecraft:rose_bush").with("half", "upper"), false);
      scene.world().show_independent_section(rose.clone(), Dir::Down);
      let mut filter = vadd(util.top_of(piston), [0.125, 0.0, 0.0]);
      scene.overlay().show_filter_slot_input_side(filter, Dir::Up, 60);
      scene.overlay().show_controls(vadd(filter, [0.0, 0.125, 0.0]), Pointing::Down, 60).right_click();
      scene.overlay().show_text(70).point_at(vadd(filter, [-0.125, 0.0, 0.0])).place_near_target().attach_key_frame().shared_text("behaviour_modify_value_panel");
      scene.idle(80);
      scene.effects().indicate_redstone(leverPos);
      scene.world().toggle_redstone_power(util.from_to_at(leverPos, offset(leverPos, Dir::Down, 1)));
      scene.world().modify_kinetic_speed(kinetics.clone(), |f| -f);
      scene.effects().rotation_direction_indicator(shaft);
      scene.world().move_section(contraption, util.of(-2.0, 0.0, 0.0), 40);
      scene.idle(50);
      scene.overlay()
         .show_text(120)
         .colored(Palette::Green)
         .point_at(util.block_surface(util.at(0, 1, 2), Dir::West))
         .place_near_target()
         .text("It can be configured never to revert to solid blocks, or only at the location it started at");
}

/// `AllCreatePonderScenes.register`, the `PistonScenes` part.
pub fn register(r: &mut Registry) {
      r.for_components(&["mechanical_piston", "sticky_mechanical_piston"])
         .add_story_board("mechanical_piston/anchor", movement, &[KINETIC_APPLIANCES, MOVEMENT_ANCHOR]);
      r.for_components(&["mechanical_piston", "sticky_mechanical_piston", "piston_extension_pole"])
         .add_story_board("mechanical_piston/piston_pole", poles, &[]);
      r.for_components(&["mechanical_piston", "sticky_mechanical_piston"])
         .add_story_board("mechanical_piston/modes", movement_modes, &[]);
}
