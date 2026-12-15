//! Create's `HosePulleyScenes` (P4b), transliterated (see `status/p3.md`).
#![allow(non_snake_case, unused_mut, unused_variables, unused_imports, unused_parens, clippy::all)]

use crate::ponder::prelude::*;
use crate::ponder::builder::{flip_dir, fluid_particle, jitter, pipe_axis_state, simple_particle};

pub fn intro(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("hose_pulley", "Source Filling and Draining using Hose Pulleys");
      scene.world().import_create_fluids();
      scene.configure_base_plate(0, 0, 3);
      scene.set_scene_offset_y(-1.0);
      scene.scale_scene_view(0.9);
      scene.show_base_plate();
      scene.idle(5);
      let mut cogs = util.from_to(3, 1, 2, 3, 2, 2);
      let mut pipes = util.from_to(3, 1, 1, 3, 5, 1).add(util.position(2, 5, 1));
      let mut hosePos = util.at(1, 5, 1);
      let mut hose = util.position(1, 5, 1);
      let mut crank = util.position(0, 5, 1);
      let mut hoselink = scene.world().show_independent_section(hose.clone(), Dir::Up);
      scene.world().move_section(hoselink, util.of(0.0, -1.0, 0.0), 0);
      scene.idle(10);
      let mut shaftInput = util.block_surface(offset(hosePos, Dir::Down, 1), Dir::West);
      scene.overlay()
         .show_text(70)
         .text("Hose Pulleys can be used to fill or drain large bodies of Fluid")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.top_of(offset(hosePos, Dir::Down, 1)));
      scene.idle(80);
      scene.overlay()
         .show_text(80)
         .text("With the Kinetic Input, the height of the pulleys' hose can be controlled")
         .attach_key_frame()
         .place_near_target()
         .point_at(shaftInput);
      scene.idle(40);
      scene.world().show_section_and_merge(crank.clone(), Dir::East, hoselink);
      scene.idle(20);
      let mut kinetics = util.from_to(1, 5, 1, 0, 5, 1);
      scene.world().set_kinetic_speed(kinetics.clone(), 32.0);
      scene.world().move_hose(hosePos, 3.125, 50, 4.0);
      scene.idle(50);
      scene.world().set_kinetic_speed(kinetics.clone(), 0.0);
      scene.overlay()
         .show_text(80)
         .text("The Pulley retracts while the input rotation is inverted")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.center_of(offset(hosePos, Dir::Down, 3)));
      scene.idle(30);
      scene.world().set_kinetic_speed(kinetics.clone(), -32.0);
      scene.world().move_hose(hosePos, -1.0, 16, 4.0);
      scene.idle(16);
      scene.world().set_kinetic_speed(kinetics.clone(), 0.0);
      scene.idle(10);
      scene.rotate_camera_y(70.0);
      scene.idle(40);
      scene.overlay()
         .show_text(60)
         .text("On the opposite side, pipes can be connected")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.block_surface(offset(hosePos, Dir::Down, 1), Dir::East));
      scene.idle(70);
      scene.rotate_camera_y(-70.0);
      scene.idle(10);
      scene.world().show_section_and_merge(cogs.clone(), Dir::North, hoselink);
      scene.world().show_section_and_merge(pipes.clone(), Dir::West, hoselink);
      scene.world().show_section(util.from_to(0, 1, 0, 2, 2, 2), Dir::Up);
      scene.idle(10);
      scene.overlay()
         .show_text(70)
         .text("Attached pipe networks can either provide fluid to the hose...")
         .attach_key_frame()
         .point_at(util.center_of(util.at(3, 1, 1)));
      scene.idle(40);
      let mut blocks: Vec<Pos> = Vec::new();

      for y in 1..3 {
         blocks.push(util.at(1, y, 1));
         blocks.push(util.at(0, y, 1));
         blocks.push(util.at(1, y, 0));
         blocks.push(util.at(2, y, 1));
         blocks.push(util.at(1, y, 2));
         blocks.push(util.at(0, y, 0));
         blocks.push(util.at(2, y, 0));
         blocks.push(util.at(2, y, 2));
         blocks.push(util.at(0, y, 2));
      }

      for &blockPos in &blocks {
         scene.world().set_block(blockPos, State::new("minecraft:water"), false);
         scene.idle(3);
      }

      scene.idle(20);
      scene.world().modify_block(util.at(3, 2, 1), move |s| *s = s.clone().with("facing", "down"), true);
      scene.world().propagate_pipe_change(util.at(3, 2, 1));
      scene.idle(20);
      scene.world().set_kinetic_speed(kinetics.clone(), 32.0);
      scene.world().move_hose(hosePos, 1.0, 16, 4.0);
      scene.idle(16);
      scene.world().set_kinetic_speed(kinetics.clone(), 0.0);
      scene.idle(5);
      scene.overlay()
         .show_text(70)
         .text("...or pull from it, draining the pool instead")
         .attach_key_frame()
         .point_at(util.center_of(util.at(3, 1, 1)));
      scene.idle(40);
      blocks.reverse();

      for &blockPos in &blocks {
         scene.world().destroy_block(blockPos);
         scene.idle(3);
      }

      scene.idle(20);
      scene.overlay()
         .show_text(120)
         .text("Fill and Drain speed of the pulley depends entirely on the fluid networks' throughput")
         .place_near_target()
         .colored(Palette::Medium)
         .attach_key_frame()
         .point_at(util.center_of(util.at(3, 1, 1)));
      scene.idle(40);
      scene.mark_as_finished();
}

pub fn level(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("hose_pulley_level", "Fill and Drain level of Hose Pulleys");
      scene.world().import_create_fluids();
      scene.configure_base_plate(0, 0, 3);
      scene.set_scene_offset_y(-1.5);
      scene.scale_scene_view(0.9);
      scene.show_base_plate();
      let mut blocks: Vec<Pos> = Vec::new();

      for y in 1..4 {
         blocks.push(util.at(1, y, 1));
         blocks.push(util.at(0, y, 1));
         blocks.push(util.at(1, y, 0));
         blocks.push(util.at(2, y, 1));
         blocks.push(util.at(1, y, 2));
         blocks.push(util.at(0, y, 0));
         blocks.push(util.at(2, y, 0));
         blocks.push(util.at(2, y, 2));
         blocks.push(util.at(0, y, 2));
      }

      for &blockPos in &blocks {
         scene.world().set_block(blockPos, State::new("minecraft:water"), false);
      }

      scene.idle(5);
      let mut water = util.from_to(2, 1, 0, 0, 4, 2);
      scene.world().show_section(water.clone(), Dir::Up);
      scene.idle(10);
      let mut cogs = util.from_to(3, 1, 2, 3, 2, 2);
      let mut pipes = util.from_to(3, 1, 1, 3, 6, 1).add(util.position(2, 6, 1));
      let mut hosePos = util.at(1, 6, 1);
      let mut hose = util.position(1, 6, 1);
      let mut crank = util.position(0, 6, 1);
      let mut hoselink = scene.world().show_independent_section(hose.clone(), Dir::Down);
      scene.world().move_section(hoselink, util.of(0.0, -1.0, 0.0), 0);
      scene.idle(10);
      scene.world().show_section_and_merge(crank.clone(), Dir::East, hoselink);
      scene.idle(20);
      scene.overlay()
         .show_outline_with_text(util.position_at(offset(hosePos, Dir::Down, 1)), 50)
         .text("While fully retracted, the Hose Pulley cannot operate")
         .place_near_target()
         .colored(Palette::Red)
         .attach_key_frame()
         .point_at(util.block_surface(offset(hosePos, Dir::Down, 1), Dir::Up));
      scene.idle(55);
      scene.world().modify_block(util.at(3, 2, 1), move |s| *s = s.clone().with("facing", "down"), false);
      let mut kinetics = util.from_to(1, 6, 1, 0, 6, 1);
      scene.world().set_kinetic_speed(kinetics.clone(), 32.0);
      scene.world().move_hose(hosePos, 3.125, 50, 5.0);
      scene.idle(50);
      scene.world().set_kinetic_speed(kinetics.clone(), 0.0);
      scene.overlay()
         .show_text(40)
         .text("Draining runs from top to bottom")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.center_of(offset(hosePos, Dir::Down, 3)));
      scene.idle(10);
      scene.world().show_section_and_merge(cogs.clone(), Dir::North, hoselink);
      scene.world().show_section_and_merge(pipes.clone(), Dir::West, hoselink);
      scene.world().propagate_pipe_change(util.at(3, 2, 1));
      let mut surface = vsub(util.top_of_xyz(1, 3, 1), [0.0, 0.25, 0.0]);
      let mut bb = Aabb::new(surface, surface).inflate(1.5, 0.0, 1.5);
      scene.overlay().chase_bounding_box_outline(Palette::Medium, bb, bb, 3);
      scene.idle(3);
      scene.overlay().chase_bounding_box_outline(Palette::Medium, bb, bb.expand_towards(0.0, -2.0, 0.0), 70);
      scene.idle(20);
      blocks.reverse();
      for &blockPos in blocks.iter().take(18) {
         scene.world().destroy_block(blockPos);
         scene.idle(3);
      }

      scene.overlay().chase_bounding_box_outline(Palette::White, bb, bb.move_by(0.0, -2.0, 0.0), 60);
      scene.overlay()
         .show_text(60)
         .text("The surface level will end up just below where the hose ends")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.of(0.0, 1.875, 1.5));
      scene.idle(30);
      scene.idle(30);
      scene.world().hide_section(water.clone(), Dir::South);
      scene.idle(15);

      for &blockPos in &blocks {
         scene.world().destroy_block(blockPos);
      }

      scene.world().show_section(water.clone(), Dir::Up);
      scene.idle(15);
      scene.world().set_kinetic_speed(kinetics.clone(), -32.0);
      scene.world().move_hose(hosePos, -1.0, 16, 5.0);
      scene.world().modify_block(util.at(3, 2, 1), move |s| *s = s.clone().with("facing", "up"), true);
      scene.world().propagate_pipe_change(util.at(3, 2, 1));
      scene.idle(16);
      scene.world().set_kinetic_speed(kinetics.clone(), 0.0);
      scene.overlay().show_text(40).text("Filling runs from bottom to top").attach_key_frame().place_near_target().point_at(util.center_of(offset(hosePos, Dir::Down, 3)));
      scene.idle(10);
      scene.overlay().chase_bounding_box_outline(Palette::Medium, bb, bb.move_by(0.0, -2.75, 0.0), 3);
      scene.idle(3);
      scene.overlay().chase_bounding_box_outline(Palette::Medium, bb, bb.expand_towards(0.0, -2.75, 0.0), 120);
      scene.idle(20);
      scene.world().set_block(util.at(1, 3, 1), State::new("minecraft:water"), false);
      scene.idle(3);
      scene.world().set_block(util.at(1, 2, 1), State::new("minecraft:water"), false);
      scene.idle(3);
      blocks.reverse();

      for &blockPos in &blocks {
         scene.world().set_block(blockPos, State::new("minecraft:water"), false);
         scene.idle(3);
      }

      scene.overlay().chase_bounding_box_outline(Palette::White, bb, bb, 100);
      scene.overlay()
         .show_text(100)
         .text("The filled pool will not grow beyond the layer above the hose end")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.of(0.0, 3.875, 1.5));
      scene.idle(80);
}

pub fn infinite(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("hose_pulley_infinite", "Passively Filling and Draining large bodies of Fluid");
      scene.world().import_create_fluids();
      scene.configure_base_plate(0, 0, 5);
      scene.set_scene_offset_y(-0.5);
      scene.scale_scene_view(0.9);
      scene.show_base_plate();
      scene.idle(5);
      let mut tank = util.from_to(4, 1, 1, 4, 3, 1);
      let mut pipes = util.from_to(3, 1, 1, 2, 3, 2);
      let mut kinetics = util.from_to(5, 1, 2, 4, 2, 2).add(util.position(5, 0, 2));
      let mut hose = util.from_to(1, 3, 2, 0, 3, 2);
      let mut pumpPos = util.at(3, 2, 2);
      scene.world().multiply_kinetic_speed(kinetics.clone(), 0.25);
      scene.world().multiply_kinetic_speed(util.position_at(pumpPos), 0.25);
      scene.world().show_section(hose.clone(), Dir::Up);
      scene.idle(5);
      scene.world().show_section(tank.clone(), Dir::Down);
      scene.idle(10);
      scene.world().show_section(pipes.clone(), Dir::North);
      scene.idle(5);
      scene.world().show_section(kinetics.clone(), Dir::Down);
      scene.idle(10);
      scene.world().set_kinetic_speed(hose.clone(), 32.0);
      scene.world().move_hose(util.at(1, 3, 2), 3.125, 50, 2.0);
      scene.idle(10);
      let mut entryPoint = util.top_of_xyz(1, 0, 2);
      scene.overlay().show_text(60).text("When deploying the Hose Pulley into a large enough ocean...").attach_key_frame().place_near_target().point_at(entryPoint);
      scene.idle(40);
      scene.world().set_kinetic_speed(hose.clone(), 0.0);
      scene.world().modify_block(pumpPos, move |s| *s = s.clone().with("facing", "down"), true);
      scene.world().propagate_pipe_change(pumpPos);
      scene.idle(30);
      let mut pulleyPos = util.position(1, 3, 2);
      scene.overlay()
         .show_outline_with_text(pulleyPos.clone(), 60)
         .text("It will provide/dispose fluids without affecting the source")
         .attach_key_frame()
         .colored(Palette::Blue)
         .place_near_target()
         .point_at(util.top_of(util.at(1, 3, 2)));
      scene.idle(60);
      scene.world().add_fluid(util.at(4, 1, 1), "Fluids", "minecraft:water", 24000.0);
      scene.idle(20);
      scene.overlay()
         .show_text(60)
         .text("Pipe networks can limitlessly take fluids from/to such pulleys")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.block_surface(util.at(3, 2, 2), Dir::West));
      scene.idle(40);
}


pub fn register(r: &mut Registry) {
    r.for_components(&["hose_pulley"])
        .add_story_board("hose_pulley/intro", intro, &[FLUIDS, KINETIC_APPLIANCES])
        .add_story_board("hose_pulley/level", level, &[])
        .add_story_board("hose_pulley/infinite", infinite, &[]);
}
