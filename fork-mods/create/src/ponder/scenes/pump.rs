//! Create's `PumpScenes` (P4b), transliterated (see `status/p3.md`).
#![allow(non_snake_case, unused_mut, unused_variables, unused_imports, unused_parens, clippy::all)]

use crate::ponder::prelude::*;
use crate::ponder::builder::{flip_dir, fluid_particle, jitter, pipe_axis_state, simple_particle};

pub fn flow(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("mechanical_pump_flow", "Fluid Transportation using Mechanical Pumps");
      scene.world().import_create_fluids();
      scene.configure_base_plate(0, 0, 5);
      scene.show_base_plate();
      scene.world().multiply_kinetic_speed(util.everywhere(), -1.0);
      scene.idle(5);
      let mut pumpPos = util.at(2, 1, 1);
      let mut tank1 = util.from_to(0, 2, 3, 0, 1, 3);
      let mut tank2 = util.from_to(4, 2, 3, 4, 1, 3);
      let mut pipes = util.from_to(3, 1, 3, 1, 1, 1);
      let mut largeCog = util.position(5, 0, 1);
      let mut kinetics = util.from_to(5, 1, 0, 2, 1, 0);
      let mut leverPos = util.at(4, 2, 0);
      let mut pump = util.position_at(pumpPos);
      scene.world().set_block(pumpPos, pipe_axis_state("x"), false);
      scene.world().show_section(tank1.clone(), Dir::Down);
      scene.idle(5);
      scene.world().show_section(tank2.clone(), Dir::Down);
      scene.idle(5);
      scene.world().show_section(pipes.clone(), Dir::North);
      scene.idle(15);
      scene.world().destroy_block(pumpPos);
      scene.world().restore_blocks(pump.clone());
      scene.world().modify_block(pumpPos, move |s| flip_dir(s, "facing"), false);
      scene.world().set_kinetic_speed(pump.clone(), 0.0);
      scene.idle(15);
      scene.overlay()
         .show_text(60)
         .text("Mechanical Pumps govern the flow of their attached pipe networks")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.top_of(pumpPos));
      scene.idle(70);
      scene.world().show_section(largeCog.clone(), Dir::Up);
      scene.idle(5);
      scene.world().show_section(kinetics.clone(), Dir::South);
      scene.world().show_section(util.position_at(leverPos), Dir::South);
      scene.idle(10);
      scene.world().set_kinetic_speed(pump.clone(), 64.0);
      scene.world().propagate_pipe_change(pumpPos);
      scene.effects().rotation_direction_indicator(offset(pumpPos, Dir::North, 1));
      scene.idle(15);
      scene.overlay()
         .show_text(60)
         .text("Their arrow indicates the direction of flow")
         .attach_key_frame()
         .place_near_target()
         .point_at(vsub(util.top_of(pumpPos), [0.5, 0.125, 0.0]));
      let mut bb1 = Aabb::new([0.0; 3], [0.0; 3]).inflate(0.25, 0.25, 0.0).move_by(0.0, 0.0, 0.25);
      let mut bb2 = Aabb::new([0.0; 3], [0.0; 3]).inflate(0.25, 0.25, 1.25);
      scene.idle(65);
      let mut in_ = new_slot();
      let mut out = new_slot();
      scene.overlay().chase_bounding_box_outline(Palette::Input, in_, bb1.move_v(util.center_of_xyz(3, 1, 3)), 3);
      scene.idle(2);
      scene.overlay().chase_bounding_box_outline(Palette::Input, in_, bb2.move_v(util.center_of_xyz(3, 1, 2)), 50);
      scene.idle(10);
      scene.overlay()
         .show_text(50)
         .text("The network behind is now pulling fluids...")
         .attach_key_frame()
         .place_near_target()
         .colored(Palette::Input)
         .point_at(util.center_of_xyz(3, 1, 2));
      scene.idle(60);
      scene.overlay().chase_bounding_box_outline(Palette::Output, out, bb1.move_v(vadd(util.center_of_xyz(1, 1, 1), [0.0, 0.0, -0.5])), 3);
      scene.idle(2);
      scene.overlay().chase_bounding_box_outline(Palette::Output, out, bb2.move_v(util.center_of_xyz(1, 1, 2)), 50);
      scene.idle(10);
      scene.overlay()
         .show_text(50)
         .text("...while the network in front is transferring it outward")
         .place_near_target()
         .colored(Palette::Output)
         .point_at(util.center_of_xyz(1, 1, 2));
      scene.idle(70);
      scene.world().toggle_redstone_power(util.from_to(4, 2, 0, 4, 1, 0));
      scene.effects().indicate_redstone(leverPos);
      scene.world().multiply_kinetic_speed(util.from_to(3, 1, 0, 2, 1, 1), -1.0);
      scene.effects().rotation_direction_indicator(offset(pumpPos, Dir::North, 1));
      scene.world().propagate_pipe_change(pumpPos);
      scene.idle(15);
      scene.overlay()
         .show_text(60)
         .text("The pumps direction is unaffected by the input rotation")
         .colored(Palette::Red)
         .place_near_target()
         .attach_key_frame()
         .point_at(vsub(util.top_of(pumpPos), [0.5, 0.125, 0.0]));
      scene.idle(25);
      scene.overlay().chase_bounding_box_outline(Palette::Red, in_, Aabb::of(offset(leverPos, Dir::Down, 1)), 30);
      scene.idle(45);
      scene.overlay().show_controls(util.top_of(pumpPos), Pointing::Down, 40).right_click().with_item(item("create:wrench"));
      scene.idle(7);
      scene.world().modify_block(pumpPos, move |s| *s = s.clone().with("facing", "east"), true);
      scene.overlay()
         .show_text(70)
         .attach_key_frame()
         .point_at(util.center_of_xyz(2, 1, 1))
         .place_near_target()
         .text("Instead, a Wrench can be used to reverse the direction");
      scene.world().propagate_pipe_change(pumpPos);
      scene.idle(40);
      scene.overlay().chase_bounding_box_outline(Palette::Input, in_, bb1.move_v(util.center_of_xyz(3, 1, 3)), 3);
      scene.idle(2);
      scene.overlay().chase_bounding_box_outline(Palette::Input, in_, bb2.move_v(util.center_of_xyz(3, 1, 2)), 30);
      scene.idle(15);
      scene.overlay().chase_bounding_box_outline(Palette::Output, out, bb1.move_v(vadd(util.center_of_xyz(1, 1, 1), [0.0, 0.0, -0.5])), 3);
      scene.idle(2);
      scene.overlay().chase_bounding_box_outline(Palette::Output, out, bb2.move_v(util.center_of_xyz(1, 1, 2)), 30);
      scene.idle(25);
}

pub fn speed(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("mechanical_pump_speed", "Throughput of Mechanical Pumps");
      scene.world().import_create_fluids();
      scene.configure_base_plate(0, 0, 5);
      scene.show_base_plate();
      scene.idle(5);
      let mut largeCog = util.position(5, 0, 3);
      let mut cogs = util.from_to(5, 1, 4, 2, 1, 4).add(util.position(2, 1, 3));
      let mut pumpPos = util.at(2, 1, 2);
      let mut pump = util.position_at(pumpPos);
      let mut tank1 = util.from_to(4, 1, 2, 4, 2, 2);
      let mut tank2 = util.from_to(0, 1, 2, 0, 2, 2);
      let mut megapipe1 = util.from_to(0, 3, 5, 1, 4, 2);
      let mut megapipe2 = util.from_to(3, 3, 1, 5, 6, 2);
      scene.world().modify_block(pumpPos, move |s| *s = s.clone().with("facing", "west"), false);
      scene.world().add_fluid(util.at(0, 1, 2), "Fluids", "minecraft:water", -3000.0);
      scene.world().multiply_kinetic_speed(util.everywhere(), 0.125);
      let mut east = offset(pumpPos, Dir::East, 1);
      scene.world().set_block(east, State::new("minecraft:air"), false);
      scene.world().set_block(east, State::new("create:glass_fluid_pipe").with("axis", "x"), false);
      scene.world().set_block(offset(pumpPos, Dir::South, 1), State::new("create:cogwheel").with("axis", "x"), false);
      let mut southPump = util.position_at(offset(pumpPos, Dir::South, 1));
      scene.world().set_kinetic_speed(southPump.clone(), 4.0);
      scene.world().set_kinetic_speed(pump.clone(), 0.0);
      scene.world().show_section(pump.clone(), Dir::Down);
      scene.idle(10);
      let mut mp1 = scene.world().show_independent_section(megapipe1.clone(), Dir::East);
      scene.world().move_section(mp1, util.of(0.0, -3.0, 0.0), 0);
      scene.idle(5);
      let mut mp2 = scene.world().show_independent_section(megapipe2.clone(), Dir::West);
      scene.world().move_section(mp2, util.of(0.0, -3.0, 0.0), 0);
      scene.idle(15);
      scene.overlay()
         .show_text(70)
         .attach_key_frame()
         .point_at(util.top_of(pumpPos))
         .place_near_target()
         .text("Regardless of speed, Mechanical Pumps affect pipes connected up to 16 blocks away");
      scene.idle(75);
      scene.world().hide_independent_section(mp1, Dir::West);
      scene.idle(5);
      scene.world().hide_independent_section(mp2, Dir::East);
      scene.idle(15);
      scene.world().show_section(tank1.clone(), Dir::Down);
      scene.idle(2);
      scene.world().show_section(util.position_at(east), Dir::Down);
      scene.idle(5);
      let mut west = offset(pumpPos, Dir::West, 1);
      scene.world().show_section(util.position_at(west), Dir::Down);
      scene.idle(2);
      scene.world().show_section(tank2.clone(), Dir::Down);
      scene.idle(5);
      scene.world().show_section(largeCog.clone(), Dir::Up);
      scene.world().show_section(cogs.clone(), Dir::South);
      scene.idle(10);
      scene.world().set_kinetic_speed(util.position_at(pumpPos), -4.0);
      scene.effects().rotation_speed_indicator(pumpPos);
      scene.world().propagate_pipe_change(pumpPos);
      scene.idle(40);
      scene.world().multiply_kinetic_speed(util.everywhere(), 8.0);
      scene.effects().rotation_speed_indicator(pumpPos);
      scene.world().propagate_pipe_change(pumpPos);
      scene.idle(20);
      scene.overlay()
         .show_text(60)
         .attach_key_frame()
         .point_at(util.top_of(pumpPos))
         .place_near_target()
         .text("Speeding up the input rotation changes the speed of flow propagation...");
      scene.idle(70);
      scene.overlay()
         .show_text(50)
         .point_at(util.block_surface(util.at(0, 1, 2), Dir::West))
         .place_near_target()
         .text("...and the speed at which fluids are transferred");
      scene.idle(60);
      let mut pipeState = (State::new("create:fluid_pipe").with("down", false))
         .with("up", false);
      scene.world().set_kinetic_speed(util.everywhere(), 0.0);
      scene.idle(10);
      scene.world().set_block(east, pipeState.clone(), true);
      scene.world().set_block(west, pipeState.clone(), true);
      scene.world()
         .set_block(offset(east, Dir::North, 1), (pipeState.clone().with("north", false)).with("east", false), false);
      scene.world()
         .set_block(offset(east, Dir::South, 1), (pipeState.clone().with("south", false)).with("east", false), false);
      scene.world().show_section(util.position_at(offset(east, Dir::North, 1)), Dir::Down);
      scene.world().show_section(util.position_at(offset(east, Dir::South, 1)), Dir::Down);
      let mut northPump = util.position_at(offset(pumpPos, Dir::North, 1));
      scene.world()
         .set_block(offset(west, Dir::North, 1), (pipeState.clone().with("north", false)).with("west", false), false);
      scene.world()
         .set_block(offset(west, Dir::South, 1), (pipeState.clone().with("south", false)).with("west", false), false);
      scene.world().show_section(util.position_at(offset(west, Dir::North, 1)), Dir::Down);
      scene.world().show_section(util.position_at(offset(west, Dir::South, 1)), Dir::Down);
      scene.world().restore_blocks(southPump.clone());
      scene.world().modify_block(offset(pumpPos, Dir::South, 1), move |s| *s = s.clone().with("facing", "west"), true);
      scene.world().set_kinetic_speed(util.everywhere(), 0.0);
      scene.world().show_section(northPump.clone(), Dir::Down);
      scene.world().modify_block(offset(pumpPos, Dir::North, 1), move |s| *s = s.clone().with("facing", "east"), false);
      scene.idle(4);
      scene.world().set_kinetic_speed(util.everywhere(), -16.0);
      scene.world().set_kinetic_speed(northPump.clone(), 16.0);
      scene.world().set_kinetic_speed(southPump.clone(), 16.0);
      scene.world().set_kinetic_speed(largeCog.clone(), 8.0);
      scene.idle(20);
      scene.overlay()
         .show_outline_with_text(util.from_to(2, 1, 1, 2, 1, 3), 60)
         .attach_key_frame()
         .colored(Palette::Green)
         .point_at(util.top_of(pumpPos))
         .place_near_target()
         .text("Pumps can combine their throughputs within shared pipe networks");
      scene.idle(70);
      scene.idle(30);
      scene.overlay().show_controls(util.top_of(offset(pumpPos, Dir::North, 1)), Pointing::Down, 30).right_click().with_item(item("create:wrench"));
      scene.idle(7);
      scene.world().modify_block(offset(pumpPos, Dir::North, 1), move |s| *s = s.clone().with("facing", "west"), true);
      scene.idle(30);
      scene.overlay()
         .show_text(70)
         .attach_key_frame()
         .point_at(vsub(util.top_of(offset(pumpPos, Dir::North, 1)), [0.5, 0.125, 0.0]))
         .place_near_target()
         .text("Ensure that all of them are facing in the same direction");
      scene.idle(40);
      scene.world().multiply_kinetic_speed(util.everywhere(), 4.0);
      scene.effects().rotation_speed_indicator(pumpPos);
      scene.effects().rotation_speed_indicator(offset(pumpPos, Dir::North, 1));
      scene.effects().rotation_speed_indicator(offset(pumpPos, Dir::South, 1));
      scene.world().propagate_pipe_change(pumpPos);
      scene.world().propagate_pipe_change(offset(pumpPos, Dir::North, 1));
      scene.world().propagate_pipe_change(offset(pumpPos, Dir::South, 1));
      scene.idle(100);
      scene.world().multiply_kinetic_speed(util.everywhere(), -1.0);
      scene.effects().rotation_speed_indicator(pumpPos);
      scene.effects().rotation_speed_indicator(offset(pumpPos, Dir::North, 1));
      scene.effects().rotation_speed_indicator(offset(pumpPos, Dir::South, 1));
      scene.world().propagate_pipe_change(pumpPos);
      scene.world().propagate_pipe_change(offset(pumpPos, Dir::North, 1));
      scene.world().propagate_pipe_change(offset(pumpPos, Dir::South, 1));
}


pub fn register(r: &mut Registry) {
    r.for_components(&["mechanical_pump"])
        .add_story_board("mechanical_pump/flow", flow, &[FLUIDS, KINETIC_APPLIANCES])
        .add_story_board("mechanical_pump/speed", speed, &[]);
}
