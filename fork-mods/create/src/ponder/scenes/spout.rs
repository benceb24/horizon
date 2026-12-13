//! Create's `SpoutScenes` (P4b), transliterated (see `status/p3.md`).
#![allow(non_snake_case, unused_mut, unused_variables, unused_imports, unused_parens, clippy::all)]

use crate::ponder::prelude::*;
use crate::ponder::builder::{fluid_particle, jitter};

pub fn filling(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("spout_filling", "Filling Items using a Spout");
      scene.world().import_create_fluids();
      scene.configure_base_plate(0, 0, 5);
      scene.show_base_plate();
      scene.idle(5);
      let mut depot = scene.world().show_independent_section(util.position(2, 1, 1), Dir::Down);
      scene.world().move_section(depot, util.of(0.0, 0.0, 1.0), 0);
      scene.idle(10);
      scene.world().modify_block(util.at(2, 3, 3), move |s| *s = s.clone().with("facing", "north"), false);
      let mut largeCog = util.position(3, 0, 5);
      let mut kinetics = util.from_to(2, 1, 5, 2, 2, 3);
      let mut tank = util.from_to(1, 1, 4, 1, 2, 4);
      let mut pipes = util.from_to(1, 3, 4, 2, 3, 3);
      let mut spoutS = util.position(2, 3, 2);
      let mut spoutPos = util.at(2, 3, 2);
      let mut depotPos = util.at(2, 1, 1);
      scene.world().show_section(spoutS.clone(), Dir::Down);
      scene.idle(10);
      let mut spoutSide = util.block_surface(spoutPos, Dir::West);
      scene.overlay().show_text(60).point_at(spoutSide).place_near_target().attach_key_frame().text("The Spout can fill fluid holding items provided beneath it");
      scene.idle(50);
      scene.world().show_section(tank.clone(), Dir::Down);
      scene.idle(5);
      scene.world().show_section(largeCog.clone(), Dir::Up);
      scene.world().show_section(kinetics.clone(), Dir::North);
      scene.world().show_section(pipes.clone(), Dir::North);
      scene.idle(20);
      let mut bucket = item("create:honey_bucket");
      scene.overlay()
         .show_controls(util.block_surface(util.at(2, 3, 2), Dir::North), Pointing::Right, 40)
         .show_icon(crate::ui::icons::I_MTD_CLOSE)
         .with_item(bucket.clone());
      scene.idle(7);
      scene.overlay()
         .show_outline_with_text(util.position(2, 3, 2), 50)
         .point_at(util.block_surface(util.at(2, 3, 2), Dir::West))
         .attach_key_frame()
         .colored(Palette::Red)
         .place_near_target()
         .text("The content of a Spout cannot be accessed manually");
      scene.idle(60);
      scene.overlay()
         .show_text(70)
         .point_at(util.block_surface(util.at(2, 3, 3), Dir::West))
         .colored(Palette::Green)
         .place_near_target()
         .text("Instead, Pipes can be used to supply it with fluids");
      scene.idle(90);
      scene.overlay()
         .show_text(60)
         .point_at(vsub(spoutSide, [0.0, 2.0, 0.0]))
         .attach_key_frame()
         .place_near_target()
         .text("The Input items can be placed on a Depot under the Spout");
      scene.idle(50);
      let mut bottle = item("minecraft:glass_bottle");
      scene.world().create_item_on_belt_like(depotPos, Dir::North, bottle.clone());
      let mut depotCenter = util.center_of(offset(depotPos, Dir::South, 1));
      scene.overlay().show_controls(depotCenter, Pointing::Up, 30).with_item(bottle.clone());
      scene.idle(10);
      scene.idle(20);
      scene.world().modify_block_entity_nbt(spoutS.clone(), move |nbt| put_int(nbt, "ProcessingTicks", 20));
      scene.idle(20);
      scene.world().remove_items_from_belt(depotPos);
      let mut potion = item("minecraft:honey_bottle");
      scene.world().create_item_on_belt_like(depotPos, Dir::Up, potion.clone());

      for i in 0..10 {
         scene.effects()
            .emit_particles(
               vadd(util.top_of(offset(depotPos, Dir::South, 1)), [0.0, 0.0625, 0.0]),
               fluid_particle(HONEY, jitter(i, 0.1)),
               1.0,
               1
            );
      }

      scene.idle(10);
      scene.overlay().show_controls(depotCenter, Pointing::Up, 50).with_item(potion.clone());
      scene.idle(60);
      scene.world().hide_independent_section(depot, Dir::North);
      scene.idle(5);
      scene.world().show_section(util.from_to(0, 1, 3, 0, 2, 3), Dir::Down);
      scene.idle(10);
      scene.world().show_section(util.from_to(4, 1, 2, 0, 2, 2), Dir::South);
      scene.idle(20);
      let mut beltPos = util.at(0, 1, 2);
      scene.overlay()
         .show_text(40)
         .point_at(util.block_surface(beltPos, Dir::West))
         .place_near_target()
         .attach_key_frame()
         .text("When items are provided on a belt...");
      scene.idle(30);
      let mut ingot = scene.world().create_item_on_belt(beltPos, Dir::South, bottle.clone());
      scene.idle(15);
      let mut ingot2 = scene.world().create_item_on_belt(beltPos, Dir::South, bottle.clone());
      scene.idle(15);
      scene.world().stall_belt_item(ingot, true);
      scene.world().modify_block_entity_nbt(spoutS.clone(), move |nbt| put_int(nbt, "ProcessingTicks", 20));
      scene.overlay().show_text(50).point_at(spoutSide).place_near_target().attach_key_frame().text("The Spout will hold and process them automatically");
      scene.idle(20);

      for i in 0..10 {
         scene.effects()
            .emit_particles(
               vadd(util.top_of(offset(depotPos, Dir::South, 1)), [0.0, 0.0625, 0.0]),
               fluid_particle(HONEY, jitter(i, 0.1)),
               1.0,
               1
            );
      }

      scene.world().remove_items_from_belt(offset(spoutPos, Dir::Down, 2));
      let mut ingot = scene.world().create_item_on_belt(offset(spoutPos, Dir::Down, 2), Dir::Up, potion.clone());
      scene.world().stall_belt_item(ingot, true);
      scene.idle(5);
      scene.world().stall_belt_item(ingot, false);
      scene.idle(15);
      scene.world().stall_belt_item(ingot2, true);
      scene.world().modify_block_entity_nbt(spoutS.clone(), move |nbt| put_int(nbt, "ProcessingTicks", 20));
      scene.idle(20);

      for i in 0..10 {
         scene.effects()
            .emit_particles(
               vadd(util.top_of(offset(depotPos, Dir::South, 1)), [0.0, 0.0625, 0.0]),
               fluid_particle(HONEY, jitter(i, 0.1)),
               1.0,
               1
            );
      }

      scene.world().remove_items_from_belt(offset(spoutPos, Dir::Down, 2));
      let mut ingot2 = scene.world().create_item_on_belt(offset(spoutPos, Dir::Down, 2), Dir::Up, potion.clone());
      scene.world().stall_belt_item(ingot2, true);
      scene.idle(5);
      scene.world().stall_belt_item(ingot2, false);
}


/// Honey's particle colour (`FluidFX.getFluidParticle`: the fluid's tint).
const HONEY: u32 = 0xFFF0A21C;

pub fn register(r: &mut Registry) {
    r.for_components(&["spout"]).add_story_board("spout", filling, &[FLUIDS]);
}
