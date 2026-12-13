//! Create's `PulleyScenes`, transliterated call for call (see `status/p3.md`, `status/p4a.md`).

#![allow(non_snake_case, unused_mut, unused_variables, unused_assignments, unused_parens, clippy::all)]

use crate::ponder::prelude::*;

pub fn movement(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("rope_pulley", "Moving Structures using Rope Pulleys");
      scene.configure_base_plate(0, 0, 5);
      scene.scale_scene_view(0.95);
      scene.set_scene_offset_y(-1.0);
      let mut reversable = util.from_to(2, 3, 4, 2, 4, 2);
      let mut leverPos = util.at(1, 2, 4);
      let mut pulleyPos = util.at(2, 4, 2);
      let mut redstoneStuff = util.from_to_at(leverPos, offset(leverPos, Dir::East, 1));
      scene.world().show_section(util.layer(0), Dir::Up);
      let mut plank = scene.world().show_independent_section(util.position(2, 1, 2), Dir::Up);
      scene.idle(5);
      scene.world().show_section(util.from_to(1, 4, 3, 2, 1, 4), Dir::Down);
      scene.idle(10);
      scene.world().show_section(util.position_at(pulleyPos), Dir::South);
      scene.idle(20);
      scene.world().toggle_redstone_power(redstoneStuff.clone());
      scene.effects().indicate_redstone(leverPos);
      scene.world().modify_kinetic_speed(reversable.clone(), |f| -f);
      scene.effects().rotation_direction_indicator(offset(pulleyPos, Dir::South, 1));
      scene.world().move_pulley(pulleyPos, 2.0, 40);
      scene.idle(45);
      scene.overlay()
         .show_text(60)
         .point_at(util.block_surface(pulleyPos, Dir::West))
         .attach_key_frame()
         .text("Rope Pulleys can move blocks vertically when given Rotational Force")
         .place_near_target();
      scene.idle(70);
      scene.world().toggle_redstone_power(redstoneStuff.clone());
      scene.effects().indicate_redstone(leverPos);
      scene.world().modify_kinetic_speed(reversable.clone(), |f| -f);
      scene.effects().rotation_direction_indicator(offset(pulleyPos, Dir::South, 1));
      scene.world().move_pulley(pulleyPos, -2.0, 40);
      scene.world().move_section(plank, util.of(0.0, 2.0, 0.0), 40);
      scene.idle(60);
      scene.overlay()
         .show_text(60)
         .point_at(util.block_surface(pulleyPos, Dir::South))
         .text("Direction and Speed of movement depend on the Rotational Input")
         .place_near_target();
      scene.world().toggle_redstone_power(redstoneStuff.clone());
      scene.effects().indicate_redstone(leverPos);
      scene.world().modify_kinetic_speed(reversable.clone(), |f| -f);
      scene.effects().rotation_direction_indicator(offset(pulleyPos, Dir::South, 1));
      scene.world().move_pulley(pulleyPos, 2.0, 40);
      scene.world().move_section(plank, util.of(0.0, -2.0, 0.0), 40);
      scene.idle(50);
      scene.world().hide_independent_section(plank, Dir::North);
      scene.idle(15);
      let mut chassis = scene.world().show_independent_section(util.from_to(2, 1, 1, 0, 2, 1), Dir::South);
      scene.world().move_section(chassis, util.of(1.0, 0.0, 1.0), 0);
      scene.world().replace_blocks(util.from_to(0, 2, 1, 2, 1, 1), State::new("minecraft:oak_planks"), false);
      scene.idle(5);
      scene.world().show_section_and_merge(util.position(2, 1, 0), Dir::South, chassis);
      scene.overlay()
         .show_outline(
            Palette::Green, "glue", util.position(3, 1, 1).add(util.from_to(1, 1, 2, 3, 1, 2)).add(util.position(1, 2, 2)), 40
         );
      scene.overlay().show_controls(util.center_of(util.at(2, 2, 0)), Pointing::Right, 40).with_item(item("create:super_glue"));
      scene.idle(15);
      scene.effects().super_glue(util.at(3, 1, 1), Dir::South, true);
      scene.overlay()
         .show_text(80)
         .point_at(util.block_surface(util.at(1, 2, 2), Dir::North))
         .place_near_target()
         .attach_key_frame()
         .shared_text("movement_anchors");
      scene.idle(90);
      scene.world().toggle_redstone_power(redstoneStuff.clone());
      scene.effects().indicate_redstone(leverPos);
      scene.world().modify_kinetic_speed(reversable.clone(), |f| -f);
      scene.effects().rotation_direction_indicator(offset(pulleyPos, Dir::South, 1));
      scene.world().move_pulley(pulleyPos, -2.0, 40);
      scene.world().move_section(chassis, util.of(0.0, 2.0, 0.0), 40);
      scene.idle(50);
      scene.world().toggle_redstone_power(redstoneStuff.clone());
      scene.effects().indicate_redstone(leverPos);
      scene.world().modify_kinetic_speed(reversable.clone(), |f| -f);
      scene.effects().rotation_direction_indicator(offset(pulleyPos, Dir::South, 1));
      scene.world().move_pulley(pulleyPos, 2.0, 40);
      scene.world().move_section(chassis, util.of(0.0, -2.0, 0.0), 40);
      scene.idle(50);
}

pub fn movement_modes(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("rope_pulley_modes", "Movement Modes of the Rope Pulley");
      scene.configure_base_plate(0, 0, 5);
      scene.scale_scene_view(0.95);
      scene.set_scene_offset_y(-1.0);
      let mut reversable = util.from_to(2, 3, 4, 2, 4, 2);
      let mut leverPos = util.at(1, 2, 4);
      let mut pulleyPos = util.at(2, 4, 2);
      let mut redstoneStuff = util.from_to_at(leverPos, offset(leverPos, Dir::East, 1));
      let mut flowerPos = util.at(2, 1, 2);
      scene.world().show_section(util.layer(0), Dir::Up);
      scene.world().show_section(util.position_at(flowerPos), Dir::Up);
      scene.idle(5);
      scene.world().show_section(util.from_to(1, 4, 3, 2, 1, 4), Dir::Down);
      scene.idle(10);
      scene.world().show_section(util.position_at(pulleyPos), Dir::South);
      let mut glass = scene.world().show_independent_section(util.position_at(offset(pulleyPos, Dir::Down, 1)), Dir::Up);
      scene.idle(20);
      scene.world().toggle_redstone_power(redstoneStuff.clone());
      scene.effects().indicate_redstone(leverPos);
      scene.world().modify_kinetic_speed(reversable.clone(), |f| -f);
      scene.effects().rotation_direction_indicator(offset(pulleyPos, Dir::South, 1));
      scene.world().move_pulley(pulleyPos, 2.0, 40);
      scene.world().move_section(glass, util.of(0.0, -2.0, 0.0), 40);
      scene.idle(40);
      scene.world().destroy_block(flowerPos);
      scene.idle(10);
      scene.overlay()
         .show_outline_with_text(util.position_at(flowerPos), 70)
         .text("Whenever Pulleys stop moving, the moved structure reverts to blocks")
         .attach_key_frame()
         .place_near_target()
         .colored(Palette::Red);
      scene.idle(80);
      scene.world().toggle_redstone_power(redstoneStuff.clone());
      scene.effects().indicate_redstone(leverPos);
      scene.world().modify_kinetic_speed(reversable.clone(), |f| -f);
      scene.effects().rotation_direction_indicator(offset(pulleyPos, Dir::South, 1));
      scene.world().move_pulley(pulleyPos, -2.0, 40);
      scene.world().move_section(glass, util.of(0.0, 2.0, 0.0), 40);
      scene.world().hide_section(util.position_at(flowerPos), Dir::Down);
      scene.idle(40);
      scene.world().set_block(flowerPos, State::new("minecraft:blue_orchid"), false);
      scene.world().show_section(util.position_at(flowerPos), Dir::Down);
      scene.overlay().show_centered_scroll_input(pulleyPos, Dir::Up, 60);
      scene.overlay().show_controls(util.top_of(pulleyPos), Pointing::Down, 60).right_click();
      scene.overlay().show_text(70).point_at(util.top_of(pulleyPos)).place_near_target().attach_key_frame().shared_text("behaviour_modify_value_panel");
      scene.idle(80);
      scene.world().toggle_redstone_power(redstoneStuff.clone());
      scene.effects().indicate_redstone(leverPos);
      scene.world().modify_kinetic_speed(reversable.clone(), |f| -f);
      scene.effects().rotation_direction_indicator(offset(pulleyPos, Dir::South, 1));
      scene.world().move_pulley(pulleyPos, 2.0, 40);
      scene.world().move_section(glass, util.of(0.0, -2.0, 0.0), 40);
      scene.idle(50);
      scene.overlay()
         .show_text(120)
         .colored(Palette::Green)
         .point_at(util.block_surface(flowerPos, Dir::West))
         .place_near_target()
         .text("It can be configured never to revert to solid blocks, or only at the location it started at");
      scene.idle(90);
}

pub fn attachment(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("rope_pulley_attachment", "Moving Pulleys as part of a Contraption");
      scene.configure_base_plate(0, 0, 5);
      scene.scale_scene_view(0.95);
      scene.set_scene_offset_y(-1.0);
      scene.world().show_section(util.layer(0), Dir::Up);
      scene.idle(5);
      let mut kinetics = util.from_to(4, 3, 2, 4, 1, 5);
      let mut largeCog = util.position(3, 0, 5);
      scene.world().show_section(kinetics.clone(), Dir::Down);
      let mut poles = scene.world().show_independent_section(util.from_to(4, 4, 2, 6, 4, 2), Dir::Down);
      scene.world().move_section(poles, util.of(0.0, -1.0, 0.0), 0);
      scene.idle(10);
      let mut pulleyPos = util.at(3, 3, 2);
      let mut pulley = scene.world().show_independent_section(util.position_at(pulleyPos), Dir::East);
      scene.idle(10);
      scene.world().show_section_and_merge(util.from_to(3, 1, 1, 3, 1, 2).add(util.position(3, 2, 1)), Dir::South, pulley);
      scene.idle(10);
      scene.overlay()
         .show_text(50)
         .point_at(util.block_surface(pulleyPos, Dir::West))
         .place_near_target()
         .attach_key_frame()
         .text("Whenever Pulleys are themselves being moved by a Contraption...");
      scene.idle(60);
      scene.world().set_kinetic_speed(largeCog.clone(), -16.0);
      scene.world().set_kinetic_speed(kinetics.clone(), 32.0);
      scene.effects().rotation_direction_indicator(util.at(4, 1, 5));
      scene.world().move_section(poles, util.of(-2.0, 0.0, 0.0), 40);
      scene.world().move_section(pulley, util.of(-2.0, 0.0, 0.0), 40);
      scene.idle(40);
      scene.overlay()
         .show_outline_with_text(util.from_to(1, 1, 1, 1, 1, 2), 50)
         .colored(Palette::Green)
         .place_near_target()
         .attach_key_frame()
         .text("...its attached structure will be dragged with it");
      scene.idle(60);
      scene.overlay()
         .show_text(80)
         .colored(Palette::Red)
         .point_at(util.top_of(offset(pulleyPos, Dir::West, 2)))
         .place_near_target()
         .text("Mind that pulleys are only movable while stopped");
      scene.idle(50);
}

pub fn multi_rope(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("rope_pulley_multi_rope", "Synchronised Pulley Movement");
      scene.configure_base_plate(0, 0, 5);
      scene.set_scene_offset_y(-1.0);
      scene.scale_scene_view(0.95);
      scene.world().show_section(util.layer(0), Dir::Up);
      scene.idle(5);
      let mut contraption = util.from_to(3, 1, 1, 1, 1, 3);
      let mut crankPos = util.at(3, 4, 0);
      let mut pulley1 = util.at(3, 4, 1);
      let mut pulley2 = util.at(3, 4, 3);
      let mut pulley3 = util.at(1, 4, 3);
      let mut kinetics = util.from_to(3, 4, 0, 3, 4, 1);
      let mut planksLink = scene.world().show_independent_section(contraption.clone(), Dir::Down);
      scene.idle(10);
      scene.world().show_section(util.position_at(pulley1), Dir::Down);
      scene.idle(4);
      scene.world().show_section(util.position_at(pulley2), Dir::Down);
      scene.idle(4);
      scene.world().show_section(util.position_at(pulley3), Dir::Down);
      scene.idle(4);
      scene.world().show_section(util.position_at(crankPos), Dir::South);
      scene.idle(15);
      scene.world().set_kinetic_speed(kinetics.clone(), 32.0);
      scene.world().move_pulley(pulley1, 2.0, 20);
      scene.idle(20);
      scene.world().set_kinetic_speed(kinetics.clone(), 0.0);
      scene.overlay().show_text(60).point_at(util.top_of(util.at(3, 1, 1))).place_near_target().text("Whenever a pulley assembles a contraption...");
      scene.idle(70);
      scene.world().move_pulley(pulley2, 2.0, 0);
      scene.world().move_pulley(pulley3, 2.0, 0);
      scene.idle(1);
      scene.world().set_kinetic_speed(kinetics.clone(), -32.0);
      scene.world().move_pulley(pulley1, -2.0, 20);
      scene.world().move_pulley(pulley2, -2.0, 20);
      scene.world().move_pulley(pulley3, -2.0, 20);
      scene.world().move_section(planksLink, util.of(0.0, 2.0, 0.0), 20);
      scene.idle(20);
      scene.world().set_kinetic_speed(kinetics.clone(), 0.0);
      scene.overlay()
         .show_text(80)
         .point_at(util.block_surface(util.at(1, 4, 3), Dir::West))
         .place_near_target()
         .text("...other pulleys on the same layer will connect to the structure");
      scene.idle(60);
      scene.world().set_kinetic_speed(kinetics.clone(), 32.0);
      scene.world().move_pulley(pulley1, 2.0, 20);
      scene.world().move_pulley(pulley2, 2.0, 20);
      scene.world().move_pulley(pulley3, 2.0, 20);
      scene.world().move_section(planksLink, util.of(0.0, -2.0, 0.0), 20);
      scene.idle(20);
      scene.world().set_kinetic_speed(kinetics.clone(), 0.0);
      scene.idle(20);
      scene.world().set_kinetic_speed(kinetics.clone(), 32.0);
      scene.world().move_pulley(pulley1, -2.0, 20);
      scene.world().move_pulley(pulley2, -2.0, 20);
      scene.world().move_pulley(pulley3, -2.0, 20);
      scene.world().move_section(planksLink, util.of(0.0, 2.0, 0.0), 20);
      scene.idle(20);
      scene.world().set_kinetic_speed(kinetics.clone(), 0.0);
      scene.overlay()
         .show_text(80)
         .point_at(util.block_surface(util.at(1, 4, 3), Dir::West))
         .place_near_target()
         .text("They do not require to be powered, the effect is purely cosmetic");
      scene.idle(60);
      scene.world().set_kinetic_speed(kinetics.clone(), 32.0);
      scene.world().move_pulley(pulley1, 2.0, 20);
      scene.world().move_pulley(pulley2, 2.0, 20);
      scene.world().move_pulley(pulley3, 2.0, 20);
      scene.world().move_section(planksLink, util.of(0.0, -2.0, 0.0), 20);
      scene.idle(20);
      scene.world().set_kinetic_speed(kinetics.clone(), 0.0);
}

/// `AllCreatePonderScenes.register`, the `PulleyScenes` part.
pub fn register(r: &mut Registry) {
      r.for_components(&["rope_pulley"])
         .add_story_board("rope_pulley/anchor", movement, &[KINETIC_APPLIANCES, MOVEMENT_ANCHOR])
         .add_story_board("rope_pulley/modes", movement_modes, &[])
         .add_story_board("rope_pulley/multi_rope", multi_rope, &[])
         .add_story_board("rope_pulley/attachment", attachment, &[]);
}
