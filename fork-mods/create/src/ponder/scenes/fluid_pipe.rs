//! Create's `PipeScenes` (P4b), transliterated (see `status/p3.md`).
#![allow(non_snake_case, unused_mut, unused_variables, unused_imports, unused_parens, clippy::all)]

use crate::ponder::prelude::*;
use crate::ponder::builder::{flip_dir, fluid_particle, jitter, pipe_axis_state, simple_particle};

pub fn flow(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("fluid_pipe_flow", "Moving Fluids using Copper Pipes");
      scene.world().import_create_fluids();
      scene.configure_base_plate(0, 0, 5);
      scene.show_base_plate();
      scene.idle(5);
      let mut pipeState = (State::new("create:fluid_pipe").with("up", false))
         .with("down", false);
      scene.world()
         .set_block(
            util.at(2, 1, 1), (pipeState.clone().with("north", false)).with("south", false), false
         );
      scene.world()
         .set_block(
            util.at(1, 1, 2), (pipeState.clone().with("west", false)).with("east", false), false
         );
      let mut largeCog = util.position(5, 0, 1);
      let mut kinetics = util.from_to(5, 1, 0, 3, 1, 0);
      let mut tank = util.from_to(4, 1, 2, 4, 2, 2);
      let mut tank2 = util.from_to(0, 1, 3, 0, 2, 3);
      let mut strayPipes = util.from_to(2, 1, 2, 2, 2, 2).add(util.from_to(1, 2, 2, 1, 3, 2));
      scene.world().show_section(tank.clone(), Dir::Down);
      scene.idle(5);
      scene.world().show_section(tank2.clone(), Dir::Down);
      scene.world().add_fluid(util.at(4, 1, 2), "Fluids", "minecraft:lava", 10000.0);
      scene.idle(10);

      for i in (1..=4).rev() {
         scene.world().show_section(util.position(i, 1, 1), if i == 4 { Dir::South } else { Dir::East });
         scene.idle(3);
      }

      scene.overlay()
         .show_text(60)
         .text("Fluid Pipes can connect two or more fluid sources and targets")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.top_of_xyz(1, 1, 1));

      for i in 2..=3 {
         scene.world().show_section(util.position(1, 1, i), Dir::North);
         scene.idle(3);
      }

      scene.idle(60);
      scene.overlay().show_controls(util.center_of_xyz(2, 1, 1), Pointing::Down, 40).right_click().with_item(item("create:wrench"));
      scene.idle(7);
      scene.world().restore_blocks(util.position(2, 1, 1));
      scene.overlay()
         .show_text(70)
         .attach_key_frame()
         .point_at(util.center_of_xyz(2, 1, 1))
         .place_near_target()
         .text("Using a wrench, a straight pipe segment can be given a window");
      scene.idle(40);
      scene.overlay().show_controls(util.center_of_xyz(1, 1, 2), Pointing::Down, 10).right_click().with_item(item("create:wrench"));
      scene.idle(7);
      scene.world().restore_blocks(util.position(1, 1, 2));
      scene.idle(40);
      let mut center = util.center_of_xyz(2, 1, 2);
      let mut bb = Aabb::new(center, center).inflate_all(0.16666667);
      let mut bb1 = bb.move_by(-0.5, 0.0, 0.0);
      let mut bb2 = bb.move_by(0.0, 0.0, -0.5);
      scene.world().show_section(strayPipes.clone(), Dir::Down);
      scene.idle(10);
      scene.overlay().chase_bounding_box_outline(Palette::Red, bb1, bb, 1);
      scene.overlay().chase_bounding_box_outline(Palette::Red, bb2, bb, 1);
      scene.idle(1);
      scene.overlay().chase_bounding_box_outline(Palette::Red, bb1, bb1, 50);
      scene.overlay().chase_bounding_box_outline(Palette::Red, bb2, bb2, 50);
      scene.idle(10);
      scene.overlay()
         .show_text(55)
         .attach_key_frame()
         .point_at(util.center_of_xyz(2, 1, 2))
         .place_near_target()
         .colored(Palette::Red)
         .text("Windowed pipes will not connect to any other adjacent pipe segments");
      scene.idle(60);
      scene.world().hide_section(strayPipes.clone(), Dir::Up);
      scene.idle(10);
      let mut pumpPos = util.at(3, 1, 1);
      scene.world().set_block(pumpPos, State::new("create:mechanical_pump").with("facing", "west"), true);
      scene.idle(10);
      scene.world().show_section(largeCog.clone(), Dir::Up);
      scene.world().show_section(kinetics.clone(), Dir::South);
      scene.idle(10);
      scene.world().multiply_kinetic_speed(util.everywhere(), 0.25);
      scene.world().set_kinetic_speed(util.position_at(pumpPos), 8.0);
      scene.world().propagate_pipe_change(pumpPos);
      scene.overlay()
         .show_text(70)
         .attach_key_frame()
         .point_at(util.top_of(pumpPos))
         .place_near_target()
         .text("Powered by Mechanical Pumps, the Pipes can transport Fluids");
      scene.idle(85);
      scene.overlay().show_outline_with_text(tank.clone(), 40).colored(Palette::Red).place_near_target().text("No fluid is being extracted at first");
      scene.idle(70);
      scene.overlay().show_outline(Palette::Green, new_slot(), tank.clone(), 100);
      scene.idle(5);
      scene.overlay().show_outline(Palette::Green, new_slot(), tank2.clone(), 100);
      scene.idle(5);
      scene.overlay().show_text(100).attach_key_frame().independent0().text("Once the flow connects them, the endpoints gradually transfer their contents");
      scene.overlay()
         .show_line(
            Palette::Green,
            util.block_surface(util.at(4, 2, 2), Dir::West),
            util.block_surface(util.at(0, 2, 3), Dir::East),
            80
         );
      scene.world().multiply_kinetic_speed(util.everywhere(), 2.0);
      scene.world().propagate_pipe_change(pumpPos);
      scene.effects().rotation_speed_indicator(pumpPos);
      scene.idle(120);
      scene.overlay()
         .show_text(60)
         .text("Thus, the Pipe blocks themselves never 'physically' contain any fluid")
         .place_near_target()
         .point_at(util.top_of_xyz(1, 1, 1));
      scene.idle(50);
}

pub fn interaction(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("fluid_pipe_interaction", "Draining and Filling fluid containers");
      scene.world().import_create_fluids();
      scene.configure_base_plate(0, 1, 5);
      scene.show_base_plate();
      scene.idle(5);
      let mut pumpPos = util.at(2, 1, 4);
      let mut largeCog = util.position(5, 0, 4);
      let mut kinetics = util.from_to(5, 1, 5, 2, 1, 5);
      let mut pipes = util.from_to(1, 1, 4, 3, 1, 3).add(util.position(3, 1, 2));
      let mut tank = util.from_to(4, 1, 3, 4, 2, 3);
      let mut drain = util.position(1, 1, 2);
      let mut basin = util.position(3, 1, 1);
      let mut waterSourceS = util.position(1, 1, 1);
      let mut waterTargetS = util.position(4, 1, 1);
      let mut waterTarget2S = util.from_to(4, 0, 0, 4, 1, 0);
      scene.world().set_kinetic_speed(util.position_at(pumpPos), 0.0);
      scene.world().show_section(pipes.clone(), Dir::Down);
      scene.idle(10);
      scene.world().show_section(basin.clone(), Dir::South);
      scene.idle(5);
      scene.world().show_section(drain.clone(), Dir::South);
      scene.idle(5);
      scene.world().show_section(tank.clone(), Dir::West);
      scene.overlay()
         .show_text(60)
         .text("Endpoints of a pipe network can interact with a variety of blocks")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.block_surface(util.at(1, 1, 3), Dir::North));
      scene.idle(60);
      scene.world().show_section(largeCog.clone(), Dir::Up);
      scene.idle(5);
      scene.world().show_section(kinetics.clone(), Dir::North);
      scene.idle(10);
      scene.world().multiply_kinetic_speed(util.everywhere(), 0.5);
      scene.world().set_kinetic_speed(util.position_at(pumpPos), 32.0);
      let mut drainPos = util.at(1, 1, 2);
      scene.world().add_fluid(drainPos, "Fluids", "minecraft:water", 1500.0);
      scene.idle(50);
      scene.overlay().show_outline(Palette::Medium, new_slot(), drain.clone(), 40);
      scene.idle(5);
      scene.overlay().show_outline(Palette::Medium, new_slot(), tank.clone(), 40);
      scene.idle(5);
      scene.overlay().show_outline(Palette::Medium, new_slot(), basin.clone(), 40);
      scene.idle(5);
      scene.overlay()
         .show_text(60)
         .text("Any block with fluid storage capabilities can be filled or drained")
         .attach_key_frame()
         .colored(Palette::Medium)
         .place_near_target()
         .point_at(util.block_surface(drainPos, Dir::Up));
      scene.idle(100);
      scene.world().hide_section(drain.clone(), Dir::North);
      scene.idle(5);
      scene.world().hide_section(tank.clone(), Dir::East);
      scene.idle(5);
      scene.world().set_block(drainPos, State::new("minecraft:air"), false);
      scene.world().propagate_pipe_change(pumpPos);
      scene.world().hide_section(basin.clone(), Dir::North);
      scene.idle(5);
      scene.world().set_block(util.at(3, 1, 1), State::new("minecraft:air"), false);
      scene.idle(5);
      scene.world().set_block(util.at(3, 1, 3), State::new("create:glass_fluid_pipe").with("axis", "z"), false);
      scene.idle(10);
      scene.world().propagate_pipe_change(pumpPos);
      let mut water = scene.world().show_independent_section(waterSourceS.clone(), Dir::Down);
      scene.world().move_section(water, util.of(0.0, 0.0, 1.0), 0);
      scene.idle(10);
      scene.world().set_block(drainPos, State::new("minecraft:water"), false);
      scene.idle(20);
      scene.overlay()
         .show_text(60)
         .text("Source blocks right in front of an open end can be picked up...")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.block_surface(drainPos, Dir::South));
      scene.idle(40);
      scene.world().set_block(offset(drainPos, Dir::North, 1), State::new("minecraft:air"), false);
      scene.idle(40);
      let mut target = scene.world().show_independent_section(waterTargetS.clone(), Dir::Up);
      scene.world().move_section(target, util.of(-1.0, 0.0, 0.0), 0);
      scene.idle(5);
      scene.world().show_section_and_merge(waterTarget2S.clone(), Dir::Up, target);
      scene.overlay()
         .show_text(60)
         .text("...while spilling into empty spaces can create fluid sources")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.block_surface(util.at(3, 1, 2), Dir::North));
      scene.idle(80);
      scene.world().hide_independent_section(target, Dir::Down);
      scene.idle(5);
      scene.world().set_block(drainPos, State::new("minecraft:bee_nest").with("honey_level", 5), false);
      scene.world().show_section(drain.clone(), Dir::Down);
      scene.world().set_block(util.at(3, 1, 2), State::new("create:fluid_tank"), false);
      scene.world().propagate_pipe_change(pumpPos);
      scene.idle(15);
      scene.overlay()
         .show_text(60)
         .text("Pipes can also extract fluids from a handful of other blocks directly")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.top_of(drainPos));
      scene.idle(60);
      scene.world().set_block(drainPos, State::new("minecraft:bee_nest").with("honey_level", 0), false);
}

pub fn encasing(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("encased_fluid_pipe", "Encasing Fluid Pipes");
      scene.world().import_create_fluids();
      scene.configure_base_plate(0, 0, 5);
      scene.show_base_plate();
      scene.idle(5);
      scene.world().show_section(util.position(2, 0, 5), Dir::Up);
      scene.idle(5);
      scene.world().show_section(util.layer(1), Dir::Down);
      scene.idle(15);
      let mut copperEncased = (State::new("create:encased_fluid_pipe").with("south", true))
         .with("west", true);
      let mut casingItem = item("create:copper_casing");
      scene.overlay().show_controls(util.top_of_xyz(3, 1, 1), Pointing::Down, 60).right_click().with_item(casingItem.clone());
      scene.idle(7);
      scene.world().set_block(util.at(3, 1, 1), copperEncased.clone(), true);
      scene.idle(10);
      scene.overlay()
         .show_text(60)
         .place_near_target()
         .text("Copper Casing can be used to decorate Fluid Pipes")
         .attach_key_frame()
         .point_at(util.top_of_xyz(3, 1, 1));
      scene.idle(70);
      scene.world().destroy_block(util.at(2, 1, 1));
      scene.world()
         .modify_block(
            util.at(1, 1, 1), move |s| *s = (s.clone().with("east", false)).with("north", true), false
         );
      scene.idle(5);
      scene.overlay().show_line(Palette::Red, util.of(1.5, 1.75, 1.0), util.of(1.5, 1.75, 2.0), 80);
      scene.idle(5);
      scene.add_keyframe();
      scene.overlay().show_line(Palette::Green, util.of(3.5, 2.0, 1.5), util.of(3.5, 2.0, 2.0), 80);
      scene.overlay().show_line(Palette::Green, util.of(3.0, 2.0, 1.5), util.of(3.5, 2.0, 1.5), 80);
      scene.idle(25);
      scene.overlay()
         .show_text(60)
         .place_near_target()
         .text("Aside from being concealed, Encased Pipes are locked into their connectivity state")
         .point_at(util.block_surface(util.at(3, 1, 1), Dir::West));
      scene.idle(70);
      let mut defaultState = pipe_axis_state("none");

      scene.world()
         .set_block(
            util.at(3, 2, 1), (defaultState.clone().with("east", true)).with("west", true), false
         );
      scene.world()
         .set_block(util.at(1, 2, 1), (defaultState.clone().with("up", true)).with("down", true), false);
      scene.world().show_section(util.layer(2), Dir::Down);
      scene.idle(10);
      scene.world()
         .modify_block(util.at(1, 1, 1), move |s| *s = (s.clone().with("up", true)).with("north", false), false);
      scene.idle(20);
      scene.overlay()
         .show_text(60)
         .place_near_target()
         .colored(Palette::Red)
         .text("It will no longer react to any neighbouring blocks being added or removed")
         .attach_key_frame()
         .point_at(util.center_of_xyz(3, 2, 1));
      scene.idle(20);
}

pub fn valve(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("valve_pipe", "Controlling Fluid flow using Valves");
      scene.world().import_create_fluids();
      scene.configure_base_plate(0, 0, 5);
      scene.show_base_plate();
      let mut cogs = util.from_to(5, 0, 2, 5, 1, 2);
      let mut tank1 = util.from_to(3, 1, 3, 3, 2, 3);
      let mut tank2 = util.from_to(1, 1, 3, 1, 2, 3);
      let mut valvePos = util.at(2, 1, 1);
      let mut handlePos = util.at(2, 2, 1);
      let mut pumpPos = util.at(4, 1, 2);
      let mut pipes1 = util.from_to(4, 1, 3, 4, 1, 1);
      let mut pipes2 = util.from_to(3, 1, 1, 1, 1, 1);
      let mut pipes3 = util.from_to(0, 1, 1, 0, 1, 3);
      scene.world().set_kinetic_speed(pipes1.clone(), 0.0);
      scene.world().propagate_pipe_change(pumpPos);
      scene.world().set_block(valvePos, pipe_axis_state("x"), false);
      scene.world().set_block(util.at(3, 1, 1), State::new("minecraft:air"), false);
      scene.world()
         .set_block(util.at(3, 1, 1), State::new("create:glass_fluid_pipe").with("axis", "x"), false);
      scene.idle(5);
      scene.world().show_section(tank1.clone(), Dir::North);
      scene.idle(5);
      scene.world().show_section(tank2.clone(), Dir::North);
      scene.idle(10);
      scene.world().show_section(pipes1.clone(), Dir::West);
      scene.idle(5);
      scene.world().show_section(pipes2.clone(), Dir::South);
      scene.idle(5);
      scene.world().show_section(pipes3.clone(), Dir::East);
      scene.idle(15);
      scene.world().destroy_block(valvePos);
      scene.world().restore_blocks(util.position_at(valvePos));
      scene.overlay()
         .show_text(60)
         .place_near_target()
         .text("Valve pipes help control fluids propagating through pipe networks")
         .attach_key_frame()
         .point_at(util.block_surface(valvePos, Dir::West));
      scene.idle(75);
      scene.world().show_section(cogs.clone(), Dir::West);
      scene.idle(10);
      scene.world().set_kinetic_speed(util.position_at(pumpPos), 64.0);
      scene.world().propagate_pipe_change(pumpPos);
      scene.overlay()
         .show_text(60)
         .place_near_target()
         .text("Their shaft input controls whether fluid is currently allowed through")
         .attach_key_frame()
         .point_at(util.top_of(valvePos));
      scene.idle(60);
      let mut handleLink = scene.world().show_independent_section(util.position_at(handlePos), Dir::Down);
      scene.idle(15);
      let mut valveKinetics = util.from_to(2, 1, 1, 2, 2, 1);
      scene.world().set_kinetic_speed(valveKinetics.clone(), 16.0);
      scene.world().rotate_section(handleLink, 0.0, 90.0, 0.0, 22);
      scene.effects().rotation_speed_indicator(handlePos);
      
      scene.idle(22);
      scene.world().modify_block(valvePos, move |s| *s = s.clone().with("enabled", true), false);
      scene.effects().indicate_success(valvePos);
      scene.idle(5);
      scene.world().set_kinetic_speed(valveKinetics.clone(), 0.0);
      scene.overlay()
         .show_text(60)
         .place_near_target()
         .text("Given Rotational Force in the opening direction, the valve will open up")
         .attach_key_frame()
         .point_at(util.block_surface(valvePos, Dir::North));
      scene.idle(90);
      scene.overlay()
         .show_text(50)
         .place_near_target()
         .text("It can be closed again by reversing the input rotation")
         .attach_key_frame()
         .point_at(util.block_surface(valvePos, Dir::North));
      scene.idle(40);
      scene.world().set_kinetic_speed(valveKinetics.clone(), -16.0);
      scene.world().rotate_section(handleLink, 0.0, -90.0, 0.0, 22);
      scene.effects().rotation_speed_indicator(handlePos);
      
      scene.idle(22);
      scene.world().modify_block(valvePos, move |s| *s = s.clone().with("enabled", false), false);
      scene.effects().indicate_redstone(valvePos);
      scene.world().propagate_pipe_change(pumpPos);
      scene.idle(5);
      scene.world().set_kinetic_speed(valveKinetics.clone(), 0.0);
}

pub fn smart(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("smart_pipe", "Controlling Fluid flow using Smart Pipes");
      scene.world().import_create_fluids();
      scene.configure_base_plate(1, 0, 5);
      scene.show_base_plate();
      scene.idle(5);
      let mut tank1 = util.from_to(4, 1, 3, 4, 2, 3);
      let mut tank2 = util.from_to(4, 1, 4, 4, 2, 4);
      let mut additionalPipes = util.from_to(3, 1, 4, 1, 1, 4);
      let mut mainPipes = util.from_to(3, 1, 3, 1, 1, 1);
      let mut kinetics1 = util.from_to(0, 0, 2, 0, 0, 5);
      let mut kinetics2 = util.position(1, 0, 5);
      let mut basinPos = util.at(4, 1, 1);
      let mut pumpPos = util.at(1, 1, 2);
      let mut pump = util.position(1, 1, 2);
      let mut basin = util.position_at(basinPos);
      let mut smartPos = util.at(3, 1, 1);
      scene.world().add_fluid(basinPos, "Fluids", "create:milk", 1000.0);
      scene.world().set_block(util.at(3, 1, 3), pipe_axis_state("x"), false);
      scene.world().set_block(smartPos, pipe_axis_state("x"), false);
      scene.world()
         .set_block(util.at(2, 1, 3), State::new("create:glass_fluid_pipe").with("axis", "x"), false);
      scene.world()
         .set_block(
            util.at(1, 1, 3),
            (pipe_axis_state("x").with("north", true))
               .with("west", false),
            false
         );
      scene.world().show_section(basin.clone(), Dir::Down);
      scene.idle(5);
      scene.world().show_section(tank1.clone(), Dir::Down);
      scene.idle(5);
      scene.world().show_section(mainPipes.clone(), Dir::East);
      scene.idle(15);
      scene.world().destroy_block(smartPos);
      scene.world().restore_blocks(util.position_at(smartPos));
      let mut filterVec = vsub(util.top_of(smartPos), [0.25, 0.0, 0.0]);
      scene.overlay().show_text(50).place_near_target().text("Smart pipes can help control flows by fluid type").point_at(filterVec);
      scene.idle(60);
      scene.overlay()
         .show_outline_with_text(util.position_at(basinPos), 80)
         .place_near_target()
         .colored(Palette::Green)
         .text("When placed directly at the source, they can specify the type of fluid to extract")
         .attach_key_frame()
         .point_at(filterVec);
      scene.idle(90);
      let mut bucket = item("create:chocolate_bucket");
      let mut milkBucket = item("minecraft:milk_bucket");
      scene.overlay().show_controls(filterVec, Pointing::Down, 80).right_click().with_item(bucket.clone());
      scene.idle(7);
      scene.world().set_filter_data(util.position(3, 1, 1), bucket.clone());
      scene.idle(10);
      scene.overlay()
         .show_text(60)
         .place_near_target()
         .attach_key_frame()
         .text("Simply Right-Click their filter slot with any item containing the desired fluid")
         .point_at(filterVec);
      scene.idle(50);
      scene.world().show_section(kinetics2.clone(), Dir::West);
      scene.world().set_kinetic_speed(kinetics2.clone(), 24.0);
      scene.idle(5);
      scene.world().show_section(kinetics1.clone(), Dir::East);
      scene.world().set_kinetic_speed(kinetics1.clone(), -24.0);
      scene.idle(10);
      scene.world().set_kinetic_speed(pump.clone(), 48.0);
      scene.world().propagate_pipe_change(pumpPos);
      scene.idle(100);
      scene.world().set_kinetic_speed(util.everywhere(), 0.0);
      scene.world().propagate_pipe_change(pumpPos);
      scene.idle(15);
      scene.world().show_section(tank2.clone(), Dir::Down);
      scene.world().show_section(additionalPipes.clone(), Dir::North);
      scene.world().set_block(util.at(3, 1, 1), pipe_axis_state("x"), true);
      scene.idle(10);

      for i in 0..3 {
         let mut pos = util.at(1 + i, 1, 3);
         scene.world().destroy_block(pos);
         scene.world().restore_blocks(util.position_at(pos));
         scene.idle(2);
      }

      scene.idle(15);
      scene.world().add_fluid(basinPos, "Fluids", "create:chocolate", 1000.0);
      scene.idle(10);
      scene.overlay()
         .show_text(80)
         .place_near_target()
         .colored(Palette::Green)
         .text("When placed further down a pipe network, smart pipes will only let matching fluids continue")
         .attach_key_frame()
         .point_at(vadd(filterVec, [-1.0, 0.0, 2.0]));
      scene.idle(90);
      scene.overlay().show_controls(vadd(filterVec, [-1.0, 0.0, 3.0]), Pointing::Down, 30).right_click().with_item(milkBucket.clone());
      scene.idle(7);
      scene.world().set_filter_data(util.position(2, 1, 4), milkBucket.clone());
      scene.idle(30);
      scene.overlay().show_controls(vadd(filterVec, [-1.0, 0.0, 2.0]), Pointing::Down, 30).right_click().with_item(bucket.clone());
      scene.idle(7);
      scene.world().set_filter_data(util.position(2, 1, 3), bucket.clone());
      scene.idle(30);
      scene.world().set_kinetic_speed(kinetics2.clone(), 24.0);
      scene.world().set_kinetic_speed(kinetics1.clone(), -24.0);
      scene.world().set_kinetic_speed(pump.clone(), 48.0);
      scene.world().propagate_pipe_change(pumpPos);
      scene.effects().rotation_speed_indicator(pumpPos);
      scene.idle(40);
}


pub fn register(r: &mut Registry) {
    r.for_components(&["fluid_pipe"])
        .add_story_board("fluid_pipe/flow", flow, &[FLUIDS])
        .add_story_board("fluid_pipe/interaction", interaction, &[])
        .add_story_board("fluid_pipe/encasing", encasing, &[]);
    r.for_components(&["copper_casing"]).add_story_board("fluid_pipe/encasing", encasing, &[]);
    r.for_components(&["fluid_valve"]).add_story_board("fluid_valve", valve, &[FLUIDS, KINETIC_APPLIANCES]);
    r.for_components(&["smart_fluid_pipe"]).add_story_board("smart_pipe", smart, &[FLUIDS]);
}
