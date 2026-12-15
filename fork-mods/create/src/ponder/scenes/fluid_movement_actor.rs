//! Create's `FluidMovementActorScenes` (P4b), transliterated (see `status/p3.md`).
#![allow(non_snake_case, unused_mut, unused_variables, unused_imports, unused_parens, clippy::all)]

use crate::ponder::prelude::*;
use crate::ponder::builder::{flip_dir, fluid_particle, jitter, pipe_axis_state, simple_particle};

pub fn transfer(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("portable_fluid_interface", "Contraption Fluid Exchange");
      scene.world().import_create_fluids();
      scene.configure_base_plate(0, 0, 6);
      scene.scale_scene_view(0.95);
      scene.set_scene_offset_y(-1.0);
      scene.show_base_plate();
      scene.idle(5);
      let mut pipes = util.from_to(2, 1, 3, 0, 1, 3).add(util.position(0, 1, 4));
      let mut pumpPos = util.at(0, 1, 4);
      let mut kinetics = util.from_to(1, 1, 7, 1, 1, 4);
      let mut tank = util.from_to(0, 1, 5, 0, 3, 5);
      let mut largeCog = util.position(2, 0, 7);
      let mut ct1 = util.at(5, 3, 2);
      let mut ct2 = util.at(6, 3, 2);
      let mut st = util.at(0, 1, 5);
      let mut bucket = item("create:chocolate_bucket");
      scene.world().modify_block(pumpPos, move |s| *s = s.clone().with("facing", "north"), false);
      scene.world().add_fluid(st, "Fluids", CHOCOLATE, 10000.0);
      let mut bearing = util.at(5, 1, 2);
      scene.world().show_section(util.position_at(bearing), Dir::Down);
      scene.idle(5);
      let mut contraption = scene.world().show_independent_section(util.from_to(5, 2, 2, 6, 4, 2), Dir::Down);
      scene.world().configure_center_of_rotation(contraption, util.center_of(bearing));
      scene.idle(10);
      scene.world().rotate_bearing(bearing, 360.0, 70);
      scene.world().rotate_section(contraption, 0.0, 360.0, 0.0, 70);
      scene.overlay()
         .show_text(60)
         .point_at(util.top_of(offset(bearing, Dir::Up, 2)))
         .colored(Palette::Red)
         .place_near_target()
         .attach_key_frame()
         .text("Fluid Tanks on moving contraptions cannot be accessed by any pipes");
      scene.idle(70);
      let mut psi = util.at(4, 2, 2);
      scene.world().show_section_and_merge(util.position_at(psi), Dir::East, contraption);
      scene.idle(13);
      scene.effects().super_glue(psi, Dir::East, true);
      scene.overlay()
         .show_text(80)
         .point_at(util.top_of(psi))
         .colored(Palette::Green)
         .place_near_target()
         .attach_key_frame()
         .text("This component can interact with fluid tanks without the need to stop the contraption");
      scene.idle(90);
      let mut psi2 = offset(psi, Dir::West, 2);
      scene.world().show_section(util.position_at(psi2), Dir::Down);
      scene.overlay()
         .show_outline_with_text(util.position_at(offset(psi, Dir::West, 1)), 50)
         .colored(Palette::Red)
         .place_near_target()
         .attach_key_frame()
         .text("Place a second one with a gap of 1 or 2 blocks inbetween");
      scene.idle(55);
      scene.world().rotate_bearing(bearing, 360.0, 60);
      scene.world().rotate_section(contraption, 0.0, 360.0, 0.0, 60);
      scene.idle(20);
      scene.overlay()
         .show_text(40)
         .place_near_target()
         .point_at(util.of(3.0, 3.0, 2.5))
         .text("Whenever they pass by each other, they will engage in a connection");
      scene.idle(38);
      let mut both = util.from_to(2, 2, 2, 4, 2, 2);
      scene.world().modify_block_entity_nbt(both.clone(), move |nbt| {
         put_float(nbt, "Distance", 1.0);
         put_float(nbt, "Timer", 14.0);
      });
      scene.idle(17);
      scene.overlay().show_outline(Palette::Green, psi, util.from_to(5, 3, 2, 6, 4, 2), 80);
      scene.idle(10);
      scene.overlay()
         .show_outline_with_text(util.position_at(psi2), 70)
         .place_near_target()
         .colored(Palette::Green)
         .attach_key_frame()
         .text("While engaged, the stationary interface will represent ALL Tanks on the contraption");
      scene.idle(80);
      let mut p = scene.world().show_independent_section(tank.clone(), Dir::Down);
      scene.world().move_section(p, util.of(0.0, 0.0, -1.0), 0);
      scene.idle(5);
      scene.world().show_section_and_merge(pipes.clone(), Dir::East, p);
      scene.idle(5);
      scene.world().show_section_and_merge(largeCog.clone(), Dir::Up, p);
      scene.world().show_section_and_merge(kinetics.clone(), Dir::North, p);
      scene.idle(10);
      scene.overlay().show_text(70).place_near_target().point_at(util.top_of(pumpPos)).attach_key_frame().text("Fluid can now be inserted...");
      scene.idle(30);

      for i in 0..16 {
         if (i == 8) {
            scene.overlay()
               .show_controls(vadd(util.block_surface(util.at(5, 3, 2), Dir::West), [0.0, 0.5, 0.0]), Pointing::Left, 30)
               .with_item(bucket.clone());
         }

         scene.world().add_fluid(st, "Fluids", CHOCOLATE, -1000.0);
         scene.world().add_fluid(ct1, "Fluids", CHOCOLATE, 1000.0);
         scene.idle(2);
      }

      for i in 0..8 {
         scene.world().add_fluid(st, "Fluids", CHOCOLATE, -1000.0);
         scene.world().add_fluid(ct2, "Fluids", CHOCOLATE, 1000.0);
         scene.idle(2);
      }

      scene.idle(50);
      scene.overlay().show_text(40).place_near_target().point_at(util.top_of(pumpPos)).text("...or extracted from the contraption");
      scene.world().modify_block(pumpPos, move |s| *s = s.clone().with("facing", "south"), true);
      scene.world().propagate_pipe_change(pumpPos);
      scene.idle(30);

      for i in 0..8 {
         scene.world().add_fluid(ct2, "Fluids", CHOCOLATE, -1000.0);
         scene.world().add_fluid(st, "Fluids", CHOCOLATE, 1000.0);
         scene.idle(2);
      }

      for i in 0..16 {
         scene.world().add_fluid(ct1, "Fluids", CHOCOLATE, -1000.0);
         scene.world().add_fluid(st, "Fluids", CHOCOLATE, 1000.0);
         scene.idle(2);
      }

      scene.world().add_fluid(util.at(2, 2, 3), "Fluids", CHOCOLATE, -8000.0);
      scene.idle(50);
      scene.overlay()
         .show_text(120)
         .place_near_target()
         .attach_key_frame()
         .point_at(util.top_of(psi2))
         .text("After no contents have been exchanged for a while, the contraption will continue on its way");
      scene.world().modify_block_entity_nbt(both.clone(), move |nbt| put_float(nbt, "Timer", 2.0));
      scene.idle(15);
      scene.world().rotate_bearing(bearing, 270.0, 120);
      scene.world().rotate_section(contraption, 0.0, 270.0, 0.0, 120);
      scene.idle(100);
      scene.mark_as_finished();
}


/// `AllFluids.CHOCOLATE`'s source.
const CHOCOLATE: &str = "create:chocolate";

pub fn register(r: &mut Registry) {
    // Create lists `MovementActorScenes::psiRedstone` second; that group isn't ported.
    r.for_components(&["portable_fluid_interface"])
        .add_story_board("portable_interface/transfer_fluid", transfer, &[FLUIDS, CONTRAPTION_ACTOR]);
}
