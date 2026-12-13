//! Create's `ProcessingScenes`, transliterated call for call (see `status/p3.md`).

#![allow(non_snake_case, unused_mut, clippy::all)]

use crate::ponder::prelude::*;

pub fn millstone(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("millstone", "Processing Items in the Millstone");
      scene.configure_base_plate(0, 0, 5);
      let mut belt = util.from_to(1, 1, 5, 0, 1, 2).add(util.position(1, 2, 2));
      let mut beltCog = util.position(2, 0, 5);
      scene.world().show_section(util.layer(0).substract(beltCog.clone()), Dir::Up);
      let mut millstone = util.at(2, 2, 2);
      let mut millstoneSelect = util.position(2, 2, 2);
      let mut cogs = util.from_to(3, 1, 2, 3, 2, 2);
      scene.world().set_kinetic_speed(millstoneSelect.clone(), 0.0);
      scene.idle(5);
      scene.world().show_section(util.position(4, 1, 3), Dir::Down);
      scene.world().show_section(util.position(2, 1, 2), Dir::Down);
      scene.idle(10);
      scene.world().show_section(util.position_at(millstone), Dir::Down);
      scene.idle(10);
      let mut millstoneTop = util.top_of(millstone);
      scene.overlay().show_text(60).attach_key_frame().text("Millstones process items by grinding them").point_at(millstoneTop).place_near_target();
      scene.idle(70);
      scene.world().show_section(cogs.clone(), Dir::Down);
      scene.idle(10);
      scene.world().set_kinetic_speed(millstoneSelect.clone(), 32.0);
      scene.effects().indicate_success(millstone);
      scene.idle(10);
      scene.overlay()
         .show_text(60)
         .attach_key_frame()
         .colored(Palette::Green)
         .text("They can be powered from the side using cogwheels")
         .point_at(util.top_of(offset(millstone, Dir::East, 1)))
         .place_near_target();
      scene.idle(70);
      let mut itemStack = item("minecraft:wheat");
      let mut entitySpawn = util.top_of(offset(millstone, Dir::Up, 3));
      let mut entity1 = scene.world().create_item_entity(entitySpawn, util.of(0.0, 0.2, 0.0), itemStack.clone());
      scene.idle(18);
      scene.world().discard_entity(entity1);
      scene.world().millstone_input(millstone, Some(itemStack.clone()));
      scene.idle(10);
      scene.overlay().show_controls(millstoneTop, Pointing::Down, 30).with_item(itemStack.clone());
      scene.idle(7);
      scene.overlay().show_text(40).attach_key_frame().text("Throw or Insert items at the top").point_at(millstoneTop).place_near_target();
      scene.idle(60);
      scene.world().millstone_input(millstone, None);
      scene.overlay()
         .show_text(50)
         .text("After some time, the result can be obtained via Right-click")
         .point_at(util.block_surface(millstone, Dir::West))
         .place_near_target();
      scene.idle(60);
      let mut flour = item("create:wheat_flour");
      scene.overlay().show_controls(util.block_surface(millstone, Dir::North), Pointing::Right, 40).right_click().with_item(flour.clone());
      scene.idle(50);
      scene.add_keyframe();
      scene.world().show_section(beltCog.clone(), Dir::Up);
      scene.world().show_section(belt.clone(), Dir::East);
      scene.idle(15);
      let mut beltPos = util.at(1, 1, 2);
      scene.world().create_item_on_belt(beltPos, Dir::East, flour.clone());
      scene.idle(15);
      scene.world().create_item_on_belt(beltPos, Dir::East, item("minecraft:wheat_seeds"));
      scene.idle(20);
      scene.overlay()
         .show_text(50)
         .text("The outputs can also be extracted by automation")
         .point_at(vadd(util.block_surface(millstone, Dir::West), [-0.5, 0.4, 0.0]))
         .place_near_target();
      scene.idle(60);
}

pub fn crushing_wheels(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("crushing_wheels", "Processing Items with Crushing Wheels");
      scene.configure_base_plate(0, 0, 5);
      scene.scale_scene_view(0.9);
      let mut wheels = util.from_to(3, 2, 2, 1, 2, 2);
      let mut kinetics = util.from_to(0, 1, 5, 4, 1, 3);
      let mut kinetics2 = util.from_to(0, 2, 5, 4, 2, 3);
      let mut beltCog = util.position(5, 0, 1);
      scene.world().set_kinetic_speed(wheels.clone(), 0.0);
      scene.world().set_block(util.at(2, 3, 2), State::new("minecraft:air"), false);
      scene.world().show_section(util.layer(0).substract(beltCog.clone()), Dir::Up);
      scene.idle(5);
      let mut belt = util.from_to(4, 1, 2, 4, 4, 2)
         .add(util.from_to(4, 3, 3, 4, 4, 3))
         .add(util.position(3, 3, 2))
         .add(util.position(2, 3, 2));
      let mut bottomBelt = util.from_to(5, 1, 0, 2, 1, 0).add(util.from_to(2, 1, 2, 2, 1, 1));
      let mut center = util.at(2, 2, 2);
      let mut wWheel = util.position_at(offset(center, Dir::West, 1));
      let mut eWheel = util.position_at(offset(center, Dir::East, 1));
      scene.world().show_section(wWheel.clone(), Dir::South);
      scene.idle(3);
      scene.world().show_section(eWheel.clone(), Dir::South);
      scene.idle(10);
      let mut centerTop = util.top_of(center);
      scene.overlay().show_text(60).attach_key_frame().text("A pair of Crushing Wheels can grind items very effectively").point_at(centerTop).place_near_target();
      scene.idle(70);
      scene.world().show_section(kinetics.clone(), Dir::Down);
      scene.idle(3);
      scene.world().show_section(kinetics2.clone(), Dir::Down);
      scene.world().set_kinetic_speed(wWheel.clone(), -16.0);
      scene.world().set_kinetic_speed(eWheel.clone(), 16.0);
      scene.idle(5);
      scene.effects().rotation_direction_indicator(offset(center, Dir::West, 1));
      scene.effects().rotation_direction_indicator(offset(center, Dir::East, 1));
      scene.idle(10);
      scene.overlay()
         .show_text(60)
         .attach_key_frame()
         .text("Their Rotational Input has to make them spin into each other")
         .point_at(util.block_surface(offset(center, Dir::West, 1), Dir::North))
         .place_near_target();
      scene.idle(40);
      scene.effects().rotation_direction_indicator(offset(center, Dir::West, 1));
      scene.effects().rotation_direction_indicator(offset(center, Dir::East, 1));
      scene.idle(30);
      let mut input = item("minecraft:gold_ore");
      let mut output = item("minecraft:raw_gold");
      let mut entitySpawn = util.top_of(offset(center, Dir::Up, 2));
      let mut entity1 = scene.world().create_item_entity(entitySpawn, util.of(0.0, 0.2, 0.0), input.clone());
      scene.idle(18);
      scene.world().discard_entity(entity1);
      let mut blockSpace = scene.effects()
         .item_emitter_within_block_space(input.clone(), util.of(0.0, 0.0, 0.0));
      scene.effects().emit_particles(vadd(util.center_of(center), [0.0, -0.2, 0.0]), blockSpace.clone(), 3.0, 40);
      scene.idle(10);
      scene.overlay().show_controls(centerTop, Pointing::Down, 30).with_item(input.clone());
      scene.idle(7);
      scene.overlay().show_text(50).attach_key_frame().text("Items thrown or inserted into the top will get processed").point_at(centerTop).place_near_target();
      scene.idle(60);
      scene.world().create_item_entity(vadd(centerTop, [0.0, -1.4, 0.0]), util.of(0.0, 0.0, 0.0), output.clone());
      scene.idle(10);
      scene.world().create_item_entity(vadd(centerTop, [0.0, -1.4, 0.0]), util.of(0.0, 0.0, 0.0), output.clone());
      scene.overlay().show_controls(vadd(centerTop, [0.0, -2.0, 0.0]), Pointing::Up, 30).with_item(output.clone());
      scene.idle(40);
      scene.world().restore_blocks(util.position(2, 3, 2));
      scene.world().show_section(belt.clone(), Dir::Down);
      scene.idle(5);
      scene.world().show_section(beltCog.clone(), Dir::Up);
      scene.idle(5);
      scene.world().discard_items();
      scene.world().show_section(bottomBelt.clone(), Dir::South);
      scene.idle(5);
      scene.overlay()
         .show_text(50)
         .attach_key_frame()
         .text("Items can be inserted and picked up through automated means as well")
         .point_at(vadd(centerTop, [0.0, 0.5, 0.0]))
         .place_near_target();
      scene.idle(40);

      for i in 0..5 {
         if i < 4 {
            scene.world().create_item_on_belt(util.at(4, 4, 2), Dir::East, input.clone());
         }

         scene.idle(15);
         if i < 3 {
            scene.world().create_item_on_belt(util.at(4, 4, 2), Dir::East, input.clone());
         }

         scene.idle(15);
         if i > 0 {
            scene.world().create_item_on_belt(offset(center, Dir::Down, 1), Dir::Up, output.clone());
            scene.idle(15);
            scene.world().create_item_on_belt(offset(center, Dir::Down, 1), Dir::Up, output.clone());
         }

         scene.world().remove_items_from_belt(util.at(3, 3, 2));
         if i < 4 {
            scene.effects().emit_particles(vadd(util.center_of(center), [0.0, -0.2, 0.0]), blockSpace.clone(), 3.0, 28);
         }

         if i == 0 {
            scene.mark_as_finished();
         }
      }
}

pub fn pressing(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("mechanical_press", "Processing Items with the Mechanical Press");
      scene.configure_base_plate(0, 0, 5);
      scene.world().show_section(util.layer(0), Dir::Up);
      scene.idle(5);
      let mut depot = scene.world().show_independent_section(util.position(2, 1, 1), Dir::Down);
      scene.world().move_section(depot, util.of(0.0, 0.0, 1.0), 0);
      scene.idle(10);
      let mut pressS = util.position(2, 3, 2);
      let mut pressPos = util.at(2, 3, 2);
      let mut depotPos = util.at(2, 1, 1);
      scene.world().set_kinetic_speed(pressS.clone(), 0.0);
      scene.world().show_section(pressS.clone(), Dir::Down);
      scene.idle(10);
      scene.world().show_section(util.from_to(2, 1, 3, 2, 1, 5), Dir::North);
      scene.idle(3);
      scene.world().show_section(util.position(2, 2, 3), Dir::South);
      scene.idle(3);
      scene.world().show_section(util.position(2, 3, 3), Dir::North);
      scene.world().set_kinetic_speed(pressS.clone(), -32.0);
      scene.effects().indicate_success(pressPos);
      scene.idle(10);
      let mut pressSide = util.block_surface(pressPos, Dir::West);
      scene.overlay().show_text(60).point_at(pressSide).place_near_target().attach_key_frame().text("The Mechanical Press can process items provided beneath it");
      scene.idle(70);
      scene.overlay()
         .show_text(60)
         .point_at(vsub(pressSide, [0.0, 2.0, 0.0]))
         .place_near_target()
         .text("The Input items can be dropped or placed on a Depot under the Press");
      scene.idle(50);
      let mut copper = item("minecraft:copper_ingot");
      scene.world().create_item_on_belt_like(depotPos, Dir::North, copper.clone());
      let mut depotCenter = util.center_of(offset(depotPos, Dir::South, 1));
      scene.overlay().show_controls(depotCenter, Pointing::Up, 30).with_item(copper.clone());
      scene.idle(10);
      scene.world().press_start(pressPos, PressMode::Belt);
      scene.idle(30);
      scene.world().press_particles(vadd(depotCenter, [0.0, 0.5, 0.0]), copper.clone());
      scene.world().remove_items_from_belt(depotPos);
      let mut sheet = item("create:copper_sheet");
      scene.world().create_item_on_belt_like(depotPos, Dir::Up, sheet.clone());
      scene.idle(10);
      scene.overlay().show_controls(depotCenter, Pointing::Up, 50).with_item(sheet.clone());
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
      let mut ingot = scene.world().create_item_on_belt(beltPos, Dir::South, copper.clone());
      scene.idle(15);
      let mut ingot2 = scene.world().create_item_on_belt(beltPos, Dir::South, copper.clone());
      scene.idle(15);
      scene.world().stall_belt_item(ingot, true);
      scene.world().press_start(pressPos, PressMode::Belt);
      scene.overlay().show_text(50).point_at(pressSide).place_near_target().attach_key_frame().text("The Press will hold and process them automatically");
      scene.idle(30);
      scene.world().press_particles(vadd(depotCenter, [0.0, 0.5, 0.0]), copper.clone());
      scene.world().remove_items_from_belt(offset(pressPos, Dir::Down, 2));
      ingot = scene.world().create_item_on_belt(offset(pressPos, Dir::Down, 2), Dir::Up, sheet.clone());
      scene.world().stall_belt_item(ingot, true);
      scene.idle(15);
      scene.world().stall_belt_item(ingot, false);
      scene.idle(15);
      scene.world().stall_belt_item(ingot2, true);
      scene.world().press_start(pressPos, PressMode::Belt);
      scene.idle(30);
      scene.world().press_particles(vadd(depotCenter, [0.0, 0.5, 0.0]), copper.clone());
      scene.world().remove_items_from_belt(offset(pressPos, Dir::Down, 2));
      ingot2 = scene.world().create_item_on_belt(offset(pressPos, Dir::Down, 2), Dir::Up, sheet.clone());
      scene.world().stall_belt_item(ingot2, true);
      scene.idle(15);
      scene.world().stall_belt_item(ingot2, false);
}

pub fn mixing(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("mechanical_mixer", "Processing Items with the Mechanical Mixer");
      scene.configure_base_plate(0, 0, 5);
      scene.world().set_block(util.at(1, 1, 2), State::new("create:andesite_casing"), false);
      scene.world().show_section(util.layer(0), Dir::Up);
      scene.idle(5);
      scene.world().show_section(util.from_to(1, 4, 3, 1, 1, 5), Dir::Down);
      scene.idle(5);
      scene.world().show_section(util.position(1, 1, 2), Dir::Down);
      scene.idle(5);
      scene.world().show_section(util.position(1, 2, 2), Dir::Down);
      scene.idle(5);
      scene.world().show_section(util.position(1, 4, 2), Dir::South);
      scene.idle(5);
      scene.world().show_section(util.from_to(3, 1, 1, 1, 1, 1), Dir::South);
      scene.world().show_section(util.from_to(3, 1, 5, 3, 1, 2), Dir::South);
      scene.idle(20);
      let mut basin = util.at(1, 2, 2);
      let mut pressPos = util.at(1, 4, 2);
      let mut basinSide = util.block_surface(basin, Dir::West);
      let mut blue = item("minecraft:blue_dye");
      let mut red = item("minecraft:red_dye");
      let mut purple = item("minecraft:purple_dye");
      scene.overlay().show_text(60).point_at(basinSide).place_near_target().attach_key_frame().text("With a Mixer and Basin, some Crafting Recipes can be automated");
      scene.idle(40);
      scene.overlay().show_controls(util.top_of(basin), Pointing::Left, 30).with_item(blue.clone());
      scene.overlay().show_controls(util.top_of(basin), Pointing::Right, 30).with_item(red.clone());
      scene.idle(30);
      scene.world().mixer_start(pressPos, MIXER_BOTTOM);
      scene.world().create_item_on_belt_like(basin, Dir::Up, red.clone());
      scene.world().create_item_on_belt_like(basin, Dir::Up, blue.clone());
      scene.idle(80);
      scene.world().visualize_basin_output(basin, purple.clone());
      scene.idle(4);
      scene.world().create_item_on_belt(util.at(1, 1, 1), Dir::Up, purple.clone());
      scene.idle(30);
      scene.overlay()
         .show_text(80)
         .point_at(basinSide)
         .place_near_target()
         .attach_key_frame()
         .text("Available recipes include any Shapeless Crafting Recipe, plus a couple extra ones");
      scene.idle(80);
      scene.rotate_camera_y(-30.0);
      scene.idle(10);
      scene.world()
         .set_block(
            util.at(1, 1, 2),
            State::new("create:blaze_burner").with("heat_level", "kindled"),
            true
         );
      scene.idle(10);
      scene.overlay()
         .show_text(80)
         .point_at(vsub(basinSide, [0.0, 1.0, 0.0]))
         .place_near_target()
         .text("Some of those recipes may require the heat of a Blaze Burner");
      scene.idle(40);
      scene.rotate_camera_y(30.0);
      scene.idle(60);
      let mut filterPos = util.of(1.0, 2.75, 2.5);
      scene.overlay().show_filter_slot_input_side(filterPos, Dir::West, 100);
      scene.overlay()
         .show_text(100)
         .point_at(filterPos)
         .place_near_target()
         .attach_key_frame()
         .text("The filter slot can be used in case two recipes are conflicting.");
      scene.idle(80);
}

pub fn compacting(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("mechanical_press_compacting", "Compacting items with the Mechanical Press");
      scene.configure_base_plate(0, 0, 5);
      scene.world().set_block(util.at(1, 1, 2), State::new("create:andesite_casing"), false);
      scene.world().show_section(util.layer(0), Dir::Up);
      scene.idle(5);
      scene.world().show_section(util.from_to(1, 4, 3, 1, 1, 5), Dir::Down);
      scene.idle(5);
      scene.world().show_section(util.position(1, 1, 2), Dir::Down);
      scene.idle(5);
      scene.world().show_section(util.position(1, 2, 2), Dir::Down);
      scene.idle(5);
      scene.world().show_section(util.position(1, 4, 2), Dir::South);
      scene.idle(5);
      scene.world().show_section(util.from_to(3, 1, 1, 1, 1, 1), Dir::South);
      scene.world().show_section(util.from_to(3, 1, 5, 3, 1, 2), Dir::South);
      scene.idle(20);
      let mut basin = util.at(1, 2, 2);
      let mut pressPos = util.at(1, 4, 2);
      let mut basinSide = util.block_surface(basin, Dir::West);
      let mut copper = item("minecraft:copper_ingot");
      let mut copperBlock = item("minecraft:copper_block");
      scene.overlay().show_text(60).point_at(basinSide).place_near_target().attach_key_frame().text("Pressing items held in a Basin will cause them to be Compacted");
      scene.idle(40);
      scene.overlay().show_controls(util.top_of(basin), Pointing::Down, 30).with_item(copper.clone());
      scene.idle(30);
      scene.world().press_start(pressPos, PressMode::Basin);
      scene.idle(30);
      scene.world().compacting_particles(util.center_of(basin), copper.clone());
      scene.world().visualize_basin_output(basin, copperBlock.clone());
      scene.idle(4);
      scene.world().create_item_on_belt(util.at(1, 1, 1), Dir::Up, copperBlock.clone());
      scene.idle(30);
      scene.overlay()
         .show_text(80)
         .point_at(basinSide)
         .place_near_target()
         .attach_key_frame()
         .text("Compacting includes any filled 2x2 or 3x3 Crafting Recipe, plus a couple extra ones");
      scene.idle(30);
      let mut log = item("minecraft:oak_log");
      let mut bark = item("minecraft:oak_wood");
      scene.overlay().show_controls(util.top_of(basin), Pointing::Down, 30).with_item(log.clone());
      scene.idle(30);
      scene.world().press_start(pressPos, PressMode::Basin);
      scene.idle(30);
      scene.world().compacting_particles(util.center_of(basin), log.clone());
      scene.world().visualize_basin_output(basin, bark.clone());
      scene.idle(4);
      scene.world().create_item_on_belt(util.at(1, 1, 1), Dir::Up, bark.clone());
      scene.idle(30);
      scene.rotate_camera_y(-30.0);
      scene.idle(10);
      scene.world()
         .set_block(
            util.at(1, 1, 2),
            State::new("create:blaze_burner").with("heat_level", "kindled"),
            true
         );
      scene.idle(10);
      scene.overlay()
         .show_text(80)
         .point_at(vsub(basinSide, [0.0, 1.0, 0.0]))
         .place_near_target()
         .text("Some of those recipes may require the heat of a Blaze Burner");
      scene.idle(40);
      scene.rotate_camera_y(30.0);
      scene.idle(60);
      let mut filterPos = util.of(1.0, 2.75, 2.5);
      scene.overlay().show_filter_slot_input_side(filterPos, Dir::West, 100);
      scene.overlay()
         .show_text(100)
         .point_at(filterPos)
         .place_near_target()
         .attach_key_frame()
         .text("The filter slot can be used in case two recipes are conflicting.");
      scene.idle(80);
}

pub fn empty_blaze_burner(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("empty_blaze_burner", "Using Empty Blaze Burners");
      scene.configure_base_plate(0, 0, 5);
      scene.world().show_section(util.layer(0), Dir::Up);
      scene.idle(10);
      let mut center = util.at(2, 0, 2);
      scene.world().create_entity("minecraft:blaze", util.top_of(center), 180.0);
      scene.idle(20);
      scene.overlay().show_controls(util.center_of(offset(center, Dir::Up, 2)), Pointing::Down, 40).right_click().with_item(item("create:empty_blaze_burner"));
      scene.idle(10);
      scene.overlay()
         .show_text(60)
         .text("Right-click a Blaze with the empty burner to capture it")
         .attach_key_frame()
         .point_at(util.block_surface(offset(center, Dir::Up, 2), Dir::West))
         .place_near_target();
      scene.idle(50);
      scene.world().discard_mobs("minecraft:blaze");
      scene.idle(20);
      scene.world().show_section(util.position(2, 1, 2), Dir::Down);
      scene.idle(20);
      scene.overlay().show_controls(util.top_of(offset(center, Dir::Up, 1)), Pointing::Down, 40).right_click().with_item(item("create:empty_blaze_burner"));
      scene.idle(10);
      scene.overlay()
         .show_text(60)
         .text("Alternatively, Blazes can be collected from their Spawners directly")
         .attach_key_frame()
         .point_at(util.block_surface(offset(center, Dir::Up, 1), Dir::West))
         .place_near_target();
      scene.idle(50);
      scene.world().hide_section(util.position(2, 1, 2), Dir::Up);
      scene.idle(20);
      scene.world().show_section(util.position(1, 1, 2), Dir::Down);
      scene.idle(20);
      scene.world().modify_block(util.at(1, 1, 2), |s| *s = s.clone().with("heat_level", "kindled"), false);
      scene.overlay()
         .show_text(70)
         .text("You now have an ideal heat source for various machines")
         .attach_key_frame()
         .point_at(util.block_surface(offset(offset(center, Dir::West, 1), Dir::Up, 1), Dir::West))
         .place_near_target();
      scene.idle(80);
      scene.world().show_section(util.position(3, 1, 2), Dir::Down);
      scene.idle(20);
      scene.overlay().show_controls(util.top_of(offset(offset(center, Dir::East, 1), Dir::Up, 1)), Pointing::Down, 40).right_click().with_item(item("minecraft:flint_and_steel"));
      scene.idle(7);
      scene.world().set_block(util.at(3, 1, 2), State::new("create:lit_blaze_burner"), false);
      scene.idle(10);
      scene.overlay()
         .show_text(70)
         .text("For Aesthetic purposes, Empty Blaze Burners can also be lit using Flint and Steel")
         .attach_key_frame()
         .point_at(util.block_surface(offset(offset(center, Dir::East, 1), Dir::Up, 1), Dir::Up))
         .place_near_target();
      scene.idle(80);
      scene.overlay().show_controls(util.top_of(offset(offset(center, Dir::East, 1), Dir::Up, 1)), Pointing::Down, 40).right_click().with_item(item("minecraft:soul_sand"));
      scene.idle(7);
      scene.world()
         .modify_block(util.at(3, 1, 2), |s| *s = s.clone().with("flame_type", "soul"), false);
      scene.overlay()
         .show_text(60)
         .text("The flame can be transformed using a soul-infused item")
         .point_at(util.block_surface(offset(offset(center, Dir::East, 1), Dir::Up, 1), Dir::Up))
         .place_near_target();
      scene.idle(80);
      scene.overlay()
         .show_text(90)
         .colored(Palette::Red)
         .text("However, without a blaze they are not suitable for industrial heating")
         .point_at(util.block_surface(offset(offset(center, Dir::East, 1), Dir::Up, 1), Dir::Up))
         .place_near_target();
      scene.idle(70);
}

pub fn blaze_burner(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("blaze_burner", "Feeding Blaze Burners");
      scene.configure_base_plate(0, 0, 5);
      scene.show_base_plate();
      scene.idle(10);
      let mut burner = util.at(2, 1, 2);
      scene.world().show_section(util.position_at(burner), Dir::Down);
      scene.idle(10);
      scene.world().show_section(util.position_at(offset(burner, Dir::Up, 1)), Dir::Down);
      scene.idle(10);
      scene.overlay()
         .show_text(70)
         .attach_key_frame()
         .text("Blaze Burners can provide Heat to Items processed in a Basin")
         .point_at(util.block_surface(burner, Dir::West))
         .place_near_target();
      scene.idle(80);
      scene.world().hide_section(util.position_at(offset(burner, Dir::Up, 1)), Dir::Up);
      scene.idle(20);
      scene.world().set_block(offset(burner, Dir::Up, 1), State::new("minecraft:air"), false);
      scene.overlay().show_controls(util.top_of(burner), Pointing::Down, 15).right_click().with_item(item("minecraft:oak_planks"));
      scene.idle(7);
      scene.world().modify_block(burner, |s| *s = s.clone().with("heat_level", "kindled"), false);
      scene.idle(20);
      scene.overlay()
         .show_text(70)
         .attach_key_frame()
         .text("For this, the Blaze has to be fed with flammable items")
         .point_at(util.block_surface(burner, Dir::West))
         .place_near_target();
      scene.idle(80);
      scene.idle(20);
      scene.overlay().show_controls(util.top_of(burner), Pointing::Down, 30).right_click().with_item(item("create:blaze_cake"));
      scene.idle(7);
      scene.world().modify_block(burner, |s| *s = s.clone().with("heat_level", "seething"), false);
      scene.idle(20);
      scene.overlay()
         .show_text(80)
         .attach_key_frame()
         .colored(Palette::Medium)
         .text("With a Blaze Cake, the Burner can reach an even stronger level of heat")
         .point_at(util.block_surface(burner, Dir::West))
         .place_near_target();
      scene.idle(90);
      scene.world().set_deployer_held(util.position(4, 1, 2), item("create:blaze_cake"));
      scene.world().show_section(util.from_to(3, 0, 5, 2, 0, 5), Dir::Up);
      scene.idle(5);
      scene.world().show_section(util.from_to(4, 1, 2, 4, 1, 5), Dir::Down);
      scene.idle(5);
      scene.world().show_section(util.from_to(2, 1, 4, 2, 1, 5), Dir::Down);
      scene.idle(10);
      scene.overlay()
         .show_text(80)
         .attach_key_frame()
         .text("The feeding process can be automated using Deployers or Mechanical Arms")
         .point_at(util.block_surface(offset(burner, Dir::East, 2), Dir::Up));
      scene.idle(90);
}

pub fn basin(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("basin", "Processing Items in the Basin");
      scene.configure_base_plate(0, 0, 5);
      scene.world().show_section(util.layer(0), Dir::Up);
      scene.idle(5);
      scene.world().show_section(util.position(1, 1, 2), Dir::Down);
      scene.idle(10);
      let mut basinPos = util.at(1, 2, 2);
      scene.world().modify_block(basinPos, |s| *s = s.clone().with("facing", "down"), false);
      scene.world().show_section(util.position_at(basinPos), Dir::Down);
      scene.idle(10);
      let mut basinSide = util.block_surface(basinPos, Dir::West);
      scene.overlay().show_text(80).attach_key_frame().text("A Basin can hold Items and Fluids for Processing").point_at(basinSide).place_near_target();
      scene.idle(10);
      let mut stack = item("minecraft:brick");

      for _i in 0..4 {
         scene.world().create_item_entity(util.center_of(offset(basinPos, Dir::Up, 3)), util.of(0.0, 0.0, 0.0), stack.clone());
         scene.idle(10);
      }

      scene.idle(10);
      scene.overlay().show_controls(util.top_of(basinPos), Pointing::Down, 30).with_item(stack.clone());
      scene.idle(30);

      for d in [Dir::East, Dir::South, Dir::West, Dir::North] {
         scene.overlay().show_outline(Palette::Green, new_slot(), util.position_at(offset(offset(basinPos, Dir::Down, 1), d, 1)), 60);
         scene.idle(4);
      }

      scene.overlay()
         .show_text(80)
         .attach_key_frame()
         .colored(Palette::Green)
         .text("After a processing step, basins try to output below to the side of them")
         .point_at(basinSide)
         .place_near_target();
      scene.idle(90);
      let mut depot = scene.world().show_independent_section(util.position(3, 1, 1), Dir::East);
      scene.world().move_section(depot, util.of(-2.0, 0.0, 0.0), 0);
      scene.idle(10);
      scene.world().modify_block(basinPos, |s| *s = s.clone().with("facing", "north"), false);
      scene.idle(10);
      scene.overlay()
         .show_text(80)
         .attach_key_frame()
         .colored(Palette::Green)
         .text("When a valid component is present, the Basin will show an output faucet")
         .point_at(vadd(basinSide, [0.15, 0.0, -0.5]))
         .place_near_target();
      scene.idle(90);
      scene.world().hide_independent_section(depot, Dir::East);
      scene.idle(15);
      depot = scene.world().show_independent_section(util.position(0, 1, 1), Dir::East);
      scene.world().move_section(depot, util.of(1.0, 0.0, 0.0), 0);
      scene.idle(20);
      scene.world().hide_independent_section(depot, Dir::East);
      scene.overlay().show_text(80).text("A number of options are applicable here").point_at(util.center_of(util.at(1, 1, 1))).place_near_target();
      scene.idle(15);
      depot = scene.world().show_independent_section(util.position(1, 1, 0), Dir::East);
      scene.world().move_section(depot, util.of(0.0, 0.0, 1.0), 0);
      scene.idle(20);
      scene.world().hide_independent_section(depot, Dir::East);
      scene.idle(15);
      depot = scene.world().show_independent_section(util.position(1, 1, 1), Dir::East);
      scene.idle(20);
      scene.world().hide_independent_section(depot, Dir::East);
      scene.idle(15);
      depot = scene.world().show_independent_section(util.from_to(3, 1, 0, 2, 1, 0), Dir::East);
      scene.world().move_section(depot, util.of(-2.0, 0.0, 1.0), 0);
      scene.idle(20);
      scene.world().hide_independent_section(depot, Dir::East);
      scene.idle(15);
      depot = scene.world().show_independent_section(util.position(2, 1, 1), Dir::East);
      scene.world().move_section(depot, util.of(-1.0, 0.0, 0.0), 0);
      scene.idle(25);
      let mut pressPos = util.at(1, 4, 2);
      scene.world().show_section(util.position_at(pressPos), Dir::Down);
      scene.idle(5);
      scene.world().show_section(util.from_to(1, 4, 3, 1, 1, 5), Dir::North);
      scene.idle(10);
      scene.world().press_start(pressPos, PressMode::Basin);
      scene.idle(30);
      scene.world().compacting_particles(util.center_of(basinPos), stack.clone());
      scene.world().visualize_basin_output(basinPos, item("minecraft:bricks"));
      scene.idle(4);
      scene.overlay().show_controls(util.top_of(offset(offset(basinPos, Dir::Down, 1), Dir::North, 1)), Pointing::Right, 30).with_item(item("minecraft:bricks"));
      scene.overlay()
         .show_text(60)
         .attach_key_frame()
         .colored(Palette::Green)
         .text("Outputs will be caught by the inventory below")
         .point_at(vadd(basinSide, [0.0, -1.0, -1.0]))
         .place_near_target();
      scene.idle(70);
      scene.world().hide_independent_section(depot, Dir::North);
      scene.idle(10);
      scene.world().modify_block(basinPos, |s| *s = s.clone().with("facing", "down"), false);
      scene.idle(20);
      scene.overlay()
         .show_text(80)
         .attach_key_frame()
         .text("Without output faucet, the Basin will retain items created in its processing")
         .point_at(basinSide)
         .place_near_target();
      scene.idle(50);
      let mut nugget = item("create:copper_nugget");
      scene.overlay().show_controls(util.top_of(basinPos), Pointing::Right, 30).with_item(nugget.clone());
      scene.idle(30);
      scene.world().press_start(pressPos, PressMode::Basin);
      scene.idle(30);
      scene.world().compacting_particles(util.center_of(basinPos), nugget.clone());
      let mut ingot = item("minecraft:copper_ingot");
      scene.idle(30);
      scene.overlay().show_controls(util.top_of(basinPos), Pointing::Right, 30).with_item(ingot.clone());
      scene.idle(30);
      scene.world().press_start(pressPos, PressMode::Basin);
      scene.idle(30);
      scene.world().compacting_particles(util.center_of(basinPos), ingot.clone());
      let mut block = item("minecraft:copper_block");
      scene.idle(30);
      scene.overlay().show_controls(util.top_of(basinPos), Pointing::Right, 30).with_item(block.clone());
      scene.overlay()
         .show_text(70)
         .attach_key_frame()
         .colored(Palette::Green)
         .text("This can be useful if outputs should be re-used as ingredients")
         .point_at(basinSide)
         .place_near_target();
      scene.idle(80);
      scene.world().show_section(util.from_to(2, 2, 5, 4, 1, 2), Dir::Down);
      scene.rotate_camera_y(70.0);
      scene.world().create_item_on_belt(util.at(2, 1, 2), Dir::West, block.clone());
      scene.idle(40);
      scene.overlay()
         .show_text(70)
         .text("Desired outputs will then have to be extracted from the basin")
         .point_at(vsub(util.top_of(util.at(3, 1, 2)), [0.0, 0.1875, 0.0]))
         .place_near_target();
      scene.idle(80);
      let mut filter = util.of(2.5, 2.825, 2.5);
      scene.overlay().show_filter_slot_input_side(filter, Dir::East, 80);
      scene.overlay().show_text(70).text("A Filter might be necessary to avoid pulling out un-processed items").point_at(filter).place_near_target();
      scene.idle(40);
      scene.mark_as_finished();
}


/// How long the scenes' mixer stays down mixing (Create's recipe time for these mixes).
const MIXER_BOTTOM: i32 = 40;

/// `AllCreatePonderScenes.register`, the processing part.
pub fn register(r: &mut Registry) {
      r.for_components(&["millstone"]).add_story_board("millstone", millstone, &[]);
      r.for_components(&["crushing_wheel"]).add_story_board("crushing_wheel", crushing_wheels, &[]);
      r.for_components(&["mechanical_mixer"]).add_story_board("mechanical_mixer/mixing", mixing, &[]);
      r.for_components(&["mechanical_press"])
         .add_story_board("mechanical_press/pressing", pressing, &[])
         .add_story_board("mechanical_press/compacting", compacting, &[]);
      r.for_components(&["basin"])
         .add_story_board("basin", basin, &[])
         .add_story_board("mechanical_mixer/mixing", mixing, &[])
         .add_story_board("mechanical_press/compacting", compacting, &[]);
      r.for_components(&["empty_blaze_burner"]).add_story_board("empty_blaze_burner", empty_blaze_burner, &[]);
      r.for_components(&["blaze_burner"]).add_story_board("blaze_burner", blaze_burner, &[]);
}
