//! Create's `FluidTankScenes` (P4b), transliterated (see `status/p3.md`).
#![allow(non_snake_case, unused_mut, unused_variables, unused_imports, unused_parens, clippy::all)]

use crate::ponder::prelude::*;
use crate::ponder::builder::{flip_dir, fluid_particle, jitter, pipe_axis_state, simple_particle};

pub fn storage(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("fluid_tank_storage", "Storing Fluids in Fluid Tanks");
      scene.world().import_create_fluids();
      scene.configure_base_plate(0, 0, 5);
      scene.show_base_plate();
      scene.idle(5);
      let mut tankPos = util.at(3, 1, 2);
      let mut chocolate = util.from_to(1, 5, 0, 0, 8, 1);
      let mut tank = util.from_to(3, 1, 2, 3, 2, 2);
      let mut largeCog1 = util.position(3, 0, 5);
      let mut kinetics1 = util.from_to(2, 1, 5, 2, 1, 3).add(util.position(2, 2, 4));
      let mut largeCog2 = util.position(6, 0, 1);
      let mut comparatorStuff = util.from_to(2, 1, 1, 2, 1, 0);
      let mut pump = util.position(1, 1, 3);
      let mut pumpPos = util.at(1, 1, 3);
      let mut spoutstuff = util.from_to(3, 1, 0, 5, 3, 2).substract(tank.clone());
      let mut pipe = util.from_to(1, 1, 2, 1, 1, 5).add(util.position(1, 0, 5)).add(util.position(2, 1, 2));
      let mut tankLink = scene.world().show_independent_section(tank.clone(), Dir::North);
      scene.world().move_section(tankLink, util.of(0.0, 0.0, -1.0), 0);
      scene.idle(5);
      let mut chocLink = scene.world().show_independent_section(chocolate.clone(), Dir::North);
      scene.world().move_section(chocLink, util.of(2.0, -4.0, 3.0), 0);
      scene.idle(10);
      scene.overlay().show_outline(Palette::Green, chocLink, util.from_to(3, 1, 3, 2, 4, 4), 40);
      scene.idle(10);
      scene.overlay().show_line(Palette::Green, util.of(3.0, 1.0, 2.0), util.of(2.0, 1.0, 3.0), 30);
      scene.overlay().show_line(Palette::Green, util.of(3.0, 3.0, 2.0), util.of(2.0, 5.0, 3.0), 30);
      scene.overlay().show_line(Palette::Green, util.of(4.0, 3.0, 2.0), util.of(4.0, 5.0, 3.0), 30);
      scene.overlay().show_outline(Palette::Green, tankLink, util.from_to(3, 1, 1, 3, 2, 1), 40);
      scene.idle(10);
      scene.overlay()
         .show_text(40)
         .text("Fluid Tanks can be used to store large amounts of fluid")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.block_surface(util.at(3, 2, 1), Dir::West));
      scene.idle(50);
      scene.world().hide_independent_section(chocLink, Dir::Down);
      scene.idle(5);
      scene.world().add_fluid(tankPos, "Fluids", CHOCOLATE, 16000.0);
      scene.idle(25);
      scene.world().move_section(tankLink, util.of(0.0, 0.0, 1.0), 10);
      scene.idle(5);
      scene.world().set_kinetic_speed(pump.clone(), 0.0);
      scene.world().show_section(pipe.clone(), Dir::East);
      scene.world().modify_block(pumpPos, move |s| *s = s.clone().with("facing", "south"), false);
      scene.idle(10);
      scene.world().show_section(largeCog1.clone(), Dir::Up);
      scene.world().show_section(kinetics1.clone(), Dir::West);
      scene.idle(10);
      scene.world().set_block(util.at(1, -1, 5), State::new("create:fluid_tank"), false);
      scene.world().set_kinetic_speed(pump.clone(), -32.0);
      scene.idle(5);
      scene.world().propagate_pipe_change(pumpPos);
      scene.world().add_fluid(util.at(2, 0, 5), "Fluids", CHOCOLATE, 16000.0);
      scene.idle(20);

      for i in 0..4 {
         scene.world().add_fluid(tankPos, "Fluids", CHOCOLATE, -2000.0);
         scene.idle(5);
      }

      scene.overlay()
         .show_text(60)
         .text("Pipe networks can push and pull fluids from any side")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.center_of_xyz(1, 1, 2));
      scene.idle(40);
      scene.world().modify_block(pumpPos, move |s| *s = s.clone().with("facing", "north"), true);
      scene.world().propagate_pipe_change(pumpPos);

      for i in 0..4 {
         scene.world().add_fluid(tankPos, "Fluids", CHOCOLATE, 2000.0);
         scene.idle(5);
      }

      scene.idle(40);
      scene.world().hide_section(largeCog1.clone(), Dir::Down);
      scene.world().hide_section(kinetics1.clone(), Dir::South);
      scene.world().hide_section(pipe.clone(), Dir::West);
      scene.idle(10);
      scene.world().show_section(comparatorStuff.clone(), Dir::South);
      scene.idle(5);
      scene.world().move_section(tankLink, util.of(-1.0, 0.0, 0.0), 10);
      scene.idle(10);
      scene.world().toggle_redstone_power(comparatorStuff.clone());
      scene.world().modify_block_entity_nbt(util.position(2, 1, 0), move |nbt| put_int(nbt, "RedstoneStrength", 15));
      scene.overlay()
         .show_text(50)
         .text("The contained fluid can be measured by a Comparator")
         .attach_key_frame()
         .place_near_target()
         .point_at(vadd(util.block_surface(util.at(2, 1, 1), Dir::Down), [0.0, 0.125, 0.0]));
      scene.idle(50);
      scene.world().hide_section(comparatorStuff.clone(), Dir::East);
      scene.idle(20);
      let mut bucket = items("minecraft:bucket", 1);
      scene.overlay()
         .show_controls(util.block_surface(util.at(2, 2, 2), Dir::North), Pointing::Right, 40)
         .show_icon(crate::ui::icons::I_MTD_CLOSE)
         .with_item(bucket.clone());
      scene.idle(7);
      scene.overlay()
         .show_outline_with_text(util.from_to(2, 1, 2, 2, 2, 2), 70)
         .text("However, in Survival Mode Fluids cannot be added or taken manually")
         .attach_key_frame()
         .colored(Palette::Red)
         .place_near_target()
         .point_at(util.block_surface(util.at(2, 2, 2), Dir::West));
      scene.idle(80);
      scene.world().set_fluid(util.position(4, 3, 0), "Fluids", CHOCOLATE, 1000);
      scene.world().move_section(tankLink, util.of(0.0, 0.0, 1.0), 7);
      scene.world().multiply_kinetic_speed(spoutstuff.clone(), -1.0);
      scene.world().multiply_kinetic_speed(largeCog2.clone(), -1.0);
      scene.idle(7);
      let mut spoutLink = scene.world().show_independent_section(spoutstuff.clone(), Dir::South);
      let mut largeCogLink = scene.world().show_independent_section(largeCog2.clone(), Dir::Up);
      scene.world().move_section(spoutLink, util.of(-1.0, 0.0, 1.0), 0);
      scene.world().move_section(largeCogLink, util.of(-1.0, 0.0, 1.0), 0);
      scene.idle(20);
      scene.overlay().show_outline(Palette::Green, new_slot(), util.position(2, 1, 1), 50);
      scene.idle(5);
      scene.overlay().show_outline(Palette::Green, new_slot(), util.position(3, 3, 1), 50);
      scene.idle(5);
      scene.overlay()
         .show_text(80)
         .text("You can use Basins, Item Drains and Spouts to drain or fill fluid containing items")
         .attach_key_frame()
         .colored(Palette::Green)
         .place_near_target()
         .point_at(util.top_of_xyz(2, 1, 1));
      scene.idle(90);
      let mut chocBucket = item("create:chocolate_bucket");
      scene.world().create_item_on_belt_like(util.at(3, 1, 0), Dir::West, chocBucket.clone());
      scene.idle(40);
      scene.world().modify_block_entity_nbt(util.position(4, 3, 0), move |nbt| put_int(nbt, "ProcessingTicks", 20));
      scene.idle(20);
      scene.world().remove_items_from_belt(util.at(4, 1, 0));
      scene.world().create_item_on_belt_like(util.at(4, 1, 0), Dir::Up, chocBucket.clone());

      for i in 0..10 {
         scene.effects()
            .emit_particles(
               vadd(util.top_of_xyz(3, 1, 1), [0.0, 0.0625, 0.0]),
               fluid_particle(0xFF7A4A2E, jitter(i, 0.1)),
               1.0,
               1
            );
      }
}

pub fn sizes(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("fluid_tank_sizes", "Dimensions of a Fluid tank");
      scene.world().import_create_fluids();
      scene.configure_base_plate(0, 0, 6);
      scene.scale_scene_view(0.9);
      scene.show_base_plate();
      scene.idle(5);
      let mut single = util.position(0, 3, 0);
      let mut single2 = util.from_to(1, 2, 1, 0, 2, 0);
      let mut single3 = util.from_to(2, 1, 0, 0, 1, 2);
      let mut s1 = scene.world().show_independent_section(single.clone(), Dir::Down);
      scene.world().move_section(s1, util.of(2.0, -2.0, 2.0), 0);
      scene.idle(10);
      scene.overlay()
         .show_text(60)
         .text("Fluid Tanks can be combined to increase the total capacity")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.top_of_xyz(2, 1, 2));
      scene.idle(40);
      let mut s2 = scene.world().show_independent_section(single.clone(), Dir::Down);
      scene.world().move_section(s2, util.of(2.0, -2.0, 3.0), 0);
      scene.idle(5);
      let mut s3 = scene.world().show_independent_section(single.clone(), Dir::Down);
      scene.world().move_section(s3, util.of(3.0, -2.0, 3.0), 0);
      scene.idle(5);
      let mut s4 = scene.world().show_independent_section(single.clone(), Dir::Down);
      scene.world().move_section(s4, util.of(3.0, -2.0, 2.0), 0);
      scene.idle(10);
      scene.world().move_section(s1, util.of(0.0, -100.0, 0.0), 0);
      scene.world().move_section(s2, util.of(0.0, -100.0, 0.0), 0);
      scene.world().move_section(s3, util.of(0.0, -100.0, 0.0), 0);
      scene.world().move_section(s4, util.of(0.0, -100.0, 0.0), 0);
      let mut d = scene.world().show_independent_section_immediately(single2.clone());
      scene.world().move_section(d, util.of(2.0, -1.0, 2.0), 0);
      scene.effects().indicate_success(util.at(2, 1, 2));
      scene.effects().indicate_success(util.at(3, 1, 2));
      scene.effects().indicate_success(util.at(2, 1, 3));
      scene.effects().indicate_success(util.at(3, 1, 3));
      scene.world().hide_independent_section(s1, Dir::Down);
      scene.world().hide_independent_section(s2, Dir::Down);
      scene.world().hide_independent_section(s3, Dir::Down);
      scene.world().hide_independent_section(s4, Dir::Down);
      scene.idle(25);
      scene.overlay()
         .show_text(60)
         .text("Their base square can be up to 3 blocks wide...")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.top_of_xyz(2, 1, 2));
      scene.idle(40);
      let mut s1 = scene.world().show_independent_section(single.clone(), Dir::Down);
      scene.world().move_section(s1, util.of(2.0, -2.0, 4.0), 0);
      scene.idle(3);
      let mut s2 = scene.world().show_independent_section(single.clone(), Dir::Down);
      scene.world().move_section(s2, util.of(3.0, -2.0, 4.0), 0);
      scene.idle(3);
      let mut s3 = scene.world().show_independent_section(single.clone(), Dir::Down);
      scene.world().move_section(s3, util.of(4.0, -2.0, 4.0), 0);
      scene.idle(3);
      let mut s4 = scene.world().show_independent_section(single.clone(), Dir::Down);
      scene.world().move_section(s4, util.of(4.0, -2.0, 3.0), 0);
      scene.idle(3);
      let mut s5 = scene.world().show_independent_section(single.clone(), Dir::Down);
      scene.world().move_section(s5, util.of(4.0, -2.0, 2.0), 0);
      scene.idle(10);
      scene.world().move_section(d, util.of(0.0, -100.0, 0.0), 0);
      scene.world().move_section(s1, util.of(0.0, -100.0, 0.0), 0);
      scene.world().move_section(s2, util.of(0.0, -100.0, 0.0), 0);
      scene.world().move_section(s3, util.of(0.0, -100.0, 0.0), 0);
      scene.world().move_section(s4, util.of(0.0, -100.0, 0.0), 0);
      scene.world().move_section(s5, util.of(0.0, -100.0, 0.0), 0);
      let mut t = scene.world().show_independent_section_immediately(single3.clone());
      scene.world().move_section(t, util.of(2.0, 0.0, 2.0), 0);

      for i in 2..5 {
         for j in 2..5 {
            scene.effects().indicate_success(util.at(i, 1, j));
         }
      }

      scene.world().hide_independent_section(d, Dir::Down);
      scene.world().hide_independent_section(s1, Dir::Down);
      scene.world().hide_independent_section(s2, Dir::Down);
      scene.world().hide_independent_section(s3, Dir::Down);
      scene.world().hide_independent_section(s4, Dir::Down);
      scene.world().hide_independent_section(s5, Dir::Down);
      scene.idle(25);
      scene.world().hide_independent_section(t, Dir::Down);
      scene.idle(10);
      let mut full1 = util.from_to(5, 1, 0, 5, 6, 0);
      let mut full2 = util.from_to(4, 1, 1, 3, 6, 2);
      let mut full3 = util.from_to(0, 6, 5, 2, 1, 3);
      scene.world().show_section(full1.clone(), Dir::Down);
      scene.idle(5);
      scene.world().show_section(full2.clone(), Dir::Down);
      scene.idle(5);
      scene.world().show_section(full3.clone(), Dir::Down);
      scene.idle(10);
      let mut blockSurface = util.block_surface(util.at(3, 3, 1), Dir::West);
      scene.overlay().show_text(60).text("...and grow in height by more than 30 additional layers").attach_key_frame().place_near_target().point_at(blockSurface);
      scene.idle(70);
      scene.overlay()
         .show_controls(util.block_surface(util.at(3, 3, 1), Dir::North), Pointing::Right, 60)
         .right_click()
         .with_item(item("create:wrench"));
      scene.idle(7);
      scene.world().modify_blocks(full2.clone(), move |s| *s = s.clone().with("shape", "plain"), false);
      scene.idle(30);
      scene.overlay().show_text(60).text("Using a Wrench, a tanks' window can be toggled").attach_key_frame().place_near_target().point_at(blockSurface);
      scene.idle(50);
}

pub fn creative(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("creative_fluid_tank", "Creative Fluid Tanks");
      scene.world().import_create_fluids();
      scene.configure_base_plate(0, 0, 5);
      scene.show_base_plate();
      scene.idle(5);
      let mut largeCog = util.position(5, 0, 2);
      let mut cTank = util.from_to(3, 1, 1, 3, 2, 1);
      let mut tank = util.from_to(1, 1, 3, 1, 3, 3);
      let mut pipes = util.from_to(3, 1, 2, 2, 1, 3);
      let mut cog = util.position(4, 1, 2);
      let mut cTankPos = util.at(3, 1, 1);
      let mut pumpPos = util.at(3, 1, 2);
      let mut cTankLink = scene.world().show_independent_section(cTank.clone(), Dir::Down);
      scene.world().move_section(cTankLink, util.of(-1.0, 0.0, 1.0), 0);
      scene.overlay()
         .show_text(70)
         .text("Creative Fluid Tanks can be used to provide a bottomless supply of fluid")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.block_surface(util.at(2, 2, 2), Dir::West));
      scene.idle(80);
      let mut bucket = item("minecraft:lava_bucket");
      scene.overlay().show_controls(util.block_surface(util.at(2, 2, 2), Dir::North), Pointing::Right, 40).right_click().with_item(bucket.clone());
      scene.idle(7);
      scene.world().set_fluid(cTank.clone(), "Fluids", "minecraft:lava", 1000);
      scene.idle(5);
      scene.overlay()
         .show_text(50)
         .text("Right-Click with a fluid containing item to configure it")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.block_surface(util.at(2, 2, 2), Dir::West));
      scene.idle(60);
      scene.world().move_section(cTankLink, util.of(1.0, 0.0, -1.0), 6);
      scene.idle(7);
      scene.world().show_section(tank.clone(), Dir::Down);
      scene.idle(5);
      scene.rotate_camera_y(-30.0);
      scene.world().show_section(largeCog.clone(), Dir::Up);
      scene.world().show_section(cog.clone(), Dir::North);
      scene.world().show_section(pipes.clone(), Dir::North);
      scene.world().modify_block(pumpPos, move |s| *s = s.clone().with("facing", "south"), false);
      scene.world().propagate_pipe_change(pumpPos);
      scene.idle(40);
      scene.overlay()
         .show_text(70)
         .text("Pipe Networks can now endlessly draw the assigned fluid from the tank")
         .attach_key_frame()
         .point_at(util.block_surface(util.at(3, 1, 2), Dir::West));
      scene.idle(120);
      scene.world().modify_block(pumpPos, move |s| *s = s.clone().with("facing", "north"), true);
      scene.world().propagate_pipe_change(pumpPos);
      scene.idle(40);
      scene.overlay()
         .show_text(70)
         .text("Any Fluids pushed back into a Creative Fluid Tank will be voided")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.block_surface(util.at(3, 1, 2), Dir::West));
      scene.idle(40);
}


/// `AllFluids.CHOCOLATE`'s source.
const CHOCOLATE: &str = "create:chocolate";

pub fn register(r: &mut Registry) {
    r.for_components(&["fluid_tank"])
        .add_story_board("fluid_tank/storage", storage, &[FLUIDS])
        .add_story_board("fluid_tank/sizes", sizes, &[]);
    r.for_components(&["creative_fluid_tank"])
        .add_story_board("fluid_tank/storage_creative", creative, &[FLUIDS, CREATIVE])
        .add_story_board("fluid_tank/sizes_creative", sizes, &[]);
}
