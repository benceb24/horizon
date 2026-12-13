//! Create's `ArmScenes`, transliterated call for call (see `status/p3.md`, `status/p4a.md`).

#![allow(non_snake_case, unused_mut, unused_variables, unused_assignments, unused_parens, clippy::all)]

use crate::ponder::prelude::*;

pub fn setup(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("mechanical_arm", "Setting up Mechanical Arms");
      scene.configure_base_plate(0, 0, 5);
      scene.show_base_plate();
      let mut armItem = item("create:mechanical_arm");
      let mut armPos = util.at(2, 1, 2);
      let mut armSel = util.position_at(armPos);
      let mut inputDepot = util.at(4, 2, 1);
      let mut depotSurface = util.block_surface(inputDepot, Dir::North);
      let mut armSurface = util.block_surface(armPos, Dir::West);
      scene.idle(20);
      scene.world().set_kinetic_speed(armSel.clone(), 0.0);
      scene.world().show_section(armSel.clone(), Dir::Down);
      scene.idle(10);
      scene.effects().indicate_redstone(armPos);
      scene.overlay()
         .show_outline_with_text(armSel.clone(), 70)
         .attach_key_frame()
         .colored(Palette::Red)
         .text("Mechanical Arms have to be assigned their in- and outputs before they are placed")
         .point_at(armSurface)
         .place_near_target();
      scene.idle(80);
      scene.world().show_section(util.from_to(4, 1, 1, 4, 2, 1), Dir::Down);
      scene.world().show_section(util.from_to(0, 1, 1, 0, 2, 1), Dir::Down);
      scene.world().hide_section(armSel.clone(), Dir::Up);
      scene.idle(20);
      scene.overlay().show_controls(depotSurface, Pointing::Right, 50).right_click().with_item(armItem.clone());
      scene.idle(7);
      let mut depotBounds = Aabb::new([0.0, 0.0, 0.0], [1.0, 13.0 / 16.0, 1.0]);
      scene.overlay().chase_bounding_box_outline(Palette::Input, new_slot(), depotBounds.move_by(4.0, 2.0, 1.0), 400);
      scene.overlay()
         .show_text(70)
         .attach_key_frame()
         .colored(Palette::Input)
         .text("Right-Click inventories while holding the Arm to assign them as Targets")
         .point_at(util.block_surface(inputDepot, Dir::West))
         .place_near_target();
      scene.idle(80);
      let mut outputDepot = util.at(0, 2, 1);
      scene.overlay().show_controls(util.block_surface(outputDepot, Dir::North), Pointing::Right, 20).right_click().with_item(armItem.clone());
      scene.idle(7);
      let mut second = new_slot();
      scene.overlay().chase_bounding_box_outline(Palette::Input, second, depotBounds.move_by(0.0, 2.0, 1.0), 100);
      scene.idle(25);
      scene.overlay().show_controls(util.block_surface(outputDepot, Dir::North), Pointing::Right, 30).right_click().with_item(armItem.clone());
      scene.idle(7);
      scene.overlay().chase_bounding_box_outline(Palette::Output, second, depotBounds.move_by(0.0, 2.0, 1.0), 280);
      scene.overlay()
         .show_text(70)
         .colored(Palette::Output)
         .text("Right-Click again to toggle between Input (Blue) and Output (Yellow)")
         .point_at(util.block_surface(outputDepot, Dir::West))
         .place_near_target();
      scene.idle(80);
      scene.world().show_section(util.position(1, 1, 0), Dir::Down);
      scene.idle(15);
      scene.overlay().chase_bounding_box_outline(Palette::Input, new_slot(), depotBounds.move_by(1.0, 1.0, 0.0), 43);
      scene.overlay()
         .show_text(50)
         .colored(Palette::White)
         .text("Left-Click components to remove their Selection")
         .point_at(util.block_surface(util.at(1, 1, 0), Dir::West))
         .place_near_target();
      scene.idle(35);
      scene.overlay().show_controls(util.top_of(util.at(1, 1, 0)), Pointing::Down, 30).left_click().with_item(armItem.clone());
      scene.idle(50);
      scene.world().show_section(armSel.clone(), Dir::Down);
      scene.idle(10);
      let mut armTop = vadd(armSurface, [0.5, 1.5, 0.0]);
      scene.overlay()
         .show_text(70)
         .attach_key_frame()
         .colored(Palette::Green)
         .text("Once placed, the Mechanical Arm will target the blocks selected previously")
         .point_at(armTop)
         .place_near_target();
      scene.idle(80);
      scene.effects().indicate_success(armPos);
      scene.world().show_section(util.from_to(2, 1, 5, 2, 1, 3).add(util.position(2, 0, 5)), Dir::Down);
      let mut copper = item("minecraft:copper_ingot");
      scene.world().create_item_on_belt_like(inputDepot, Dir::South, copper.clone());
      scene.idle(10);
      scene.world().set_kinetic_speed(armSel.clone(), -48.0);
      scene.idle(20);
      scene.world().instruct_arm_to(armPos, "MOVE_TO_INPUT", None, 1);
      scene.idle(24);
      scene.world().remove_items_from_belt(inputDepot);
      scene.world().instruct_arm_to(armPos, "SEARCH_OUTPUTS", Some(copper.clone()), -1);
      scene.idle(20);
      scene.world().instruct_arm_to(armPos, "MOVE_TO_OUTPUT", Some(copper.clone()), 1);
      scene.idle(24);
      scene.world().create_item_on_belt_like(outputDepot, Dir::Up, copper.clone());
      scene.world().instruct_arm_to(armPos, "SEARCH_INPUTS", None, -1);
      scene.idle(44);
      scene.world().show_section(util.from_to(1, 1, 4, 1, 3, 4), Dir::Down);
      scene.idle(5);
      scene.world().show_section(util.position(4, 1, 2), Dir::Down);
      scene.idle(5);
      scene.overlay().chase_bounding_box_outline(Palette::Output, new_slot(), depotBounds.move_by(0.0, 2.0, 1.0), 60);
      scene.idle(5);
      scene.overlay().chase_bounding_box_outline(Palette::Input, new_slot(), depotBounds.move_by(4.0, 2.0, 1.0), 60);
      scene.idle(5);
      scene.overlay().chase_bounding_box_outline(Palette::Output, new_slot(), depotBounds.move_by(1.0, 1.0, 0.0), 60);
      scene.idle(5);
      scene.overlay().chase_bounding_box_outline(Palette::Input, new_slot(), depotBounds.move_by(1.0, 3.0, 4.0), 60);
      scene.idle(5);
      scene.overlay().chase_bounding_box_outline(Palette::Input, new_slot(), depotBounds.move_by(4.0, 1.0, 2.0), 60);
      scene.idle(5);
      scene.overlay()
         .show_text(80)
         .attach_key_frame()
         .text("They can have any amount of in- and outputs within their range")
         .point_at(util.block_surface(util.at(1, 3, 4), Dir::West))
         .place_near_target();
      inputDepot = util.at(1, 3, 4);
      outputDepot = util.at(1, 1, 0);
      copper = item("minecraft:copper_block");
      scene.world().create_item_on_belt_like(inputDepot, Dir::South, copper.clone());
      scene.idle(20);
      scene.world().instruct_arm_to(armPos, "MOVE_TO_INPUT", None, 2);
      scene.idle(24);
      scene.world().remove_items_from_belt(inputDepot);
      scene.world().instruct_arm_to(armPos, "SEARCH_OUTPUTS", Some(copper.clone()), -1);
      scene.idle(20);
      scene.world().instruct_arm_to(armPos, "MOVE_TO_OUTPUT", Some(copper.clone()), 0);
      scene.idle(24);
      scene.world().create_item_on_belt_like(outputDepot, Dir::Up, copper.clone());
      scene.world().instruct_arm_to(armPos, "SEARCH_INPUTS", None, -1);
      scene.world().hide_section(util.from_to(4, 2, 1, 4, 1, 1), Dir::Up);
      scene.idle(2);
      scene.world().hide_section(util.from_to(1, 1, 4, 1, 3, 4), Dir::Up);
      scene.idle(5);
      scene.world().hide_section(util.from_to(0, 1, 1, 0, 2, 1), Dir::Up);
      scene.idle(2);
      scene.world().hide_section(util.position(1, 1, 0), Dir::Up);
      scene.idle(5);
      scene.world().hide_section(util.position(4, 1, 2), Dir::Up);
      scene.idle(15);
      scene.world().show_section(util.from_to(4, 1, 3, 4, 2, 3), Dir::North);
      scene.idle(5);
      scene.world().show_section(util.from_to(0, 1, 3, 0, 2, 3), Dir::North);
      scene.idle(15);
      let mut in_ = new_slot();
      let mut out = new_slot();
      let mut chestBounds = Aabb::new([0.0625, 0.0, 0.0625], [0.9375, 0.875, 0.9375]);
      let mut funnelBounds = Aabb::new([0.0, 0.0, 0.5], [1.0, 1.0, 1.0]);
      scene.overlay().chase_bounding_box_outline(Palette::Red, in_, chestBounds.move_by(4.0, 2.0, 3.0), 120);
      scene.overlay().chase_bounding_box_outline(Palette::Red, out, chestBounds.move_by(0.0, 2.0, 3.0), 120);
      scene.overlay()
         .show_text(80)
         .attach_key_frame()
         .text("However, not every type of Inventory can be interacted with directly")
         .colored(Palette::Red)
         .place_near_target()
         .point_at(util.block_surface(util.at(0, 2, 3), Dir::West));
      scene.idle(90);
      scene.world().show_section(util.from_to(4, 1, 2, 4, 2, 2), Dir::South);
      scene.idle(5);
      scene.world().show_section(util.position(0, 2, 2), Dir::South);
      scene.idle(10);
      scene.overlay().chase_bounding_box_outline(Palette::Input, in_, depotBounds.move_by(4.0, 1.0, 2.0), 80);
      scene.idle(5);
      scene.overlay().chase_bounding_box_outline(Palette::Output, out, funnelBounds.move_by(0.0, 2.0, 2.0), 80);
      scene.idle(5);
      scene.overlay()
         .show_text(60)
         .text("Funnels and Depots can help to Bridge that gap")
         .colored(Palette::Output)
         .place_near_target()
         .point_at(vadd(util.top_of(util.at(0, 2, 2)), [0.0, 0.0, 0.25]));
      scene.idle(70);
      let mut sword = item("minecraft:golden_sword");
      inputDepot = util.at(4, 1, 2);
      scene.overlay().show_controls(util.top_of(inputDepot), Pointing::Right, 30).with_item(sword.clone());
      scene.world().create_item_on_belt_like(inputDepot, Dir::South, sword.clone());
      scene.idle(20);
      scene.world().instruct_arm_to(armPos, "MOVE_TO_INPUT", None, 0);
      scene.idle(24);
      scene.world().remove_items_from_belt(inputDepot);
      scene.world().instruct_arm_to(armPos, "SEARCH_OUTPUTS", Some(sword.clone()), -1);
      scene.idle(20);
      scene.world().instruct_arm_to(armPos, "MOVE_TO_OUTPUT", Some(sword.clone()), 2);
      scene.idle(24);
      scene.world().flap_funnel(util.at(0, 2, 2), false);
      scene.world().instruct_arm_to(armPos, "SEARCH_INPUTS", None, -1);
      scene.idle(5);
      scene.overlay().show_controls(util.block_surface(util.at(0, 2, 3), Dir::West), Pointing::Left, 30).with_item(sword.clone());
}

pub fn filtering(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("mechanical_arm_filtering", "Filtering Outputs of the Mechanical Arm");
      scene.configure_base_plate(0, 0, 6);
      scene.scale_scene_view(0.9);
      scene.world().set_kinetic_speed(util.from_to(4, 1, 4, 6, 0, 5), 0.0);
      scene.world().show_section(util.layer(0), Dir::Up);
      scene.idle(10);
      scene.world().show_section(util.from_to(4, 1, 4, 5, 1, 5), Dir::Down);
      scene.idle(10);

      for x in 0..2 {
         scene.idle(3);
         scene.world().show_section(util.position(x + 1, 1, 4), Dir::Down);
      }

      for y in 0..3 {
         for x in 0..3 {
            scene.world().show_section(util.position(if y == 1 { x + 3 } else { 5 - x }, y + 1, 1), Dir::Down);
            scene.idle(2);
         }
      }

      scene.world().show_section(util.position(6, 1, 1), Dir::West);
      scene.world().show_section(util.position(2, 1, 1), Dir::East);
      let mut sand = items("minecraft:sand", 64);
      let mut sulphur = items("minecraft:gunpowder", 64);
      scene.world().create_item_on_belt_like(util.at(2, 1, 4), Dir::South, sand.clone());
      scene.world().create_item_on_belt_like(util.at(1, 1, 4), Dir::South, sulphur.clone());
      scene.overlay().show_outline_with_text(util.from_to(2, 1, 4, 1, 1, 4), 60).text("Inputs").place_near_target().colored(Palette::Input);
      scene.idle(50);
      scene.overlay().show_outline_with_text(util.from_to(5, 3, 1, 3, 1, 1), 40).text("Outputs").place_near_target().colored(Palette::Output);
      scene.idle(50);
      scene.overlay()
         .show_text(80)
         .attach_key_frame()
         .text("Sometimes it is desirable to restrict targets of the Arm by matching a filter")
         .place_near_target()
         .point_at(util.block_surface(util.at(3, 3, 1), Dir::West));
      scene.idle(90);
      scene.rotate_camera_y(-120.0);
      scene.idle(20);
      scene.overlay()
         .show_outline_with_text(util.position(4, 1, 4), 80)
         .colored(Palette::Red)
         .text("Mechanical Arms by themselves do not provide any options for filtering")
         .place_near_target();
      scene.idle(90);

      for y in 0..3 {
         scene.world().show_section(util.from_to(5, y + 1, 2, 3, y + 1, 2), Dir::North);
         scene.idle(2);
      }

      let mut filterSlot = util.of(3.5, 3.75, 2.6);
      scene.overlay().show_filter_slot_input_side(filterSlot, Dir::North, 80);
      scene.idle(10);
      scene.overlay()
         .show_text(80)
         .attach_key_frame()
         .colored(Palette::Green)
         .point_at(filterSlot)
         .text("Brass Funnels as Targets do however communicate their own filter to the Arm")
         .place_near_target();
      scene.idle(90);

      for y in 0..3 {
         for x in 0..3 {
            let mut itm = if (x + y) % 2 == 0 { sulphur.clone() } else { sand.clone() };
            scene.overlay().show_controls(vadd(filterSlot, [(2 - x) as f64, (-y) as f64, 0.0]), Pointing::Left, 5).right_click().with_item(itm.clone());
            scene.idle(7);
            scene.world().set_filter_data(util.position(5 - x, 3 - y, 2), itm.clone());
            scene.idle(4);
         }
      }

      scene.world().set_kinetic_speed(util.from_to(4, 1, 4, 6, 0, 5), 24.0);
      scene.world().multiply_kinetic_speed(util.position(5, 1, 5), -1.0);
      scene.world().multiply_kinetic_speed(util.position(4, 1, 4), 2.0);
      scene.idle(10);
      let mut armPos = util.at(4, 1, 4);
      scene.world().instruct_arm_to(armPos, "MOVE_TO_INPUT", None, 1);
      scene.idle(24);
      scene.world().instruct_arm_to(armPos, "SEARCH_OUTPUTS", Some(sand.clone()), -1);
      scene.idle(20);
      scene.overlay()
         .show_text(80)
         .attach_key_frame()
         .point_at(util.top_of_xyz(2, 1, 4))
         .text("The Arm is smart enough not to pick up items it couldn't distribute")
         .place_near_target();
      scene.idle(90);

      for i in 0..4 {
         let mut index = i * 2 + 1;
         scene.world().instruct_arm_to(armPos, "MOVE_TO_OUTPUT", Some(sand.clone()), index);
         scene.idle(24);
         let mut funnelPos = util.at(5 - index % 3, 1 + index / 3, 2);
         scene.world().flap_funnel(funnelPos, false);
         scene.world().instruct_arm_to(armPos, "SEARCH_INPUTS", if i == 3 { None } else { Some(sand.clone()) }, -1);
         scene.world().crafter_insert(offset(funnelPos, Dir::North, 1), sand.clone());
         scene.idle(10);
      }

      scene.world().instruct_arm_to(armPos, "MOVE_TO_INPUT", None, 0);
      scene.idle(24);
      scene.world().instruct_arm_to(armPos, "SEARCH_OUTPUTS", Some(sulphur.clone()), -1);
      scene.idle(20);
      scene.rotate_camera_y(120.0);
      scene.world().set_crafting_result(util.at(3, 1, 1), item("minecraft:tnt"));

      for i in 0..5 {
         let mut index = i * 2;
         scene.world().instruct_arm_to(armPos, "MOVE_TO_OUTPUT", Some(sulphur.clone()), index);
         scene.idle(24);
         let mut funnelPos = util.at(3 + index % 3, 1 + index / 3, 2);
         scene.world().flap_funnel(funnelPos, false);
         scene.world().instruct_arm_to(armPos, "SEARCH_INPUTS", if i == 4 { None } else { Some(sulphur.clone()) }, -1);
         scene.world().crafter_insert(offset(funnelPos, Dir::North, 1), sulphur.clone());
         scene.idle(10);
      }

      scene.idle(120);
}

pub fn modes(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("mechanical_arm_modes", "Distribution modes of the Mechanical Arm");
      scene.configure_base_plate(0, 1, 5);
      scene.world().set_block(util.at(3, 1, 0), State::new("minecraft:barrier"), false);
      scene.world().show_section(util.layer(0), Dir::Up);
      scene.idle(5);
      scene.world().show_section(util.from_to(3, 1, 4, 4, 1, 5), Dir::Down);
      scene.idle(5);
      scene.world().show_section(util.from_to(1, 1, 4, 1, 2, 5), Dir::North);
      scene.idle(5);
      scene.world().show_section(util.from_to(1, 1, 1, 5, 1, 2), Dir::South);
      scene.idle(10);
      let mut depotBox = Aabb::new([0.0, 0.0, 0.0], [1.0, 13.0 / 16.0, 1.0]);
      let mut beltBox = depotBox.contract(0.0, -0.1875, 0.0).inflate(1.0, 0.0, 0.0);
      let mut depotPos = util.at(1, 1, 4);
      let mut armPos = util.at(3, 1, 4);
      scene.overlay().chase_bounding_box_outline(Palette::Input, "depotBox", depotBox.move_by(1.0, 1.0, 4.0), 60);
      scene.overlay().show_text(30).text("Input").point_at(util.block_surface(depotPos, Dir::West)).place_near_target().colored(Palette::Input);
      scene.idle(40);
      scene.overlay().chase_bounding_box_outline(Palette::Output, "depotBox", beltBox.move_by(2.0, 1.0, 2.0), 40);
      scene.overlay()
         .show_text(40)
         .text("Outputs")
         .point_at(util.block_surface(util.at(1, 1, 2), Dir::West))
         .place_near_target()
         .colored(Palette::Output);
      scene.idle(50);
      let mut itm = item("minecraft:snowball");
      scene.world().create_item_on_belt_like(depotPos, Dir::South, itm.clone());
      scene.overlay()
         .show_text(60)
         .attach_key_frame()
         .text("Whenever an Arm has to choose between multiple valid outputs...")
         .point_at(util.block_surface(util.at(2, 1, 2), Dir::Up))
         .place_near_target()
         .colored(Palette::Output);
      scene.idle(70);
      let mut scrollSlot = util.of(3.5, 1.1875, 4.0);
      scene.overlay().show_filter_slot_input_side(scrollSlot, Dir::North, 120);
      scene.overlay().show_text(50).text("...it will act according to its setting").point_at(scrollSlot).place_near_target();
      scene.idle(60);
      scene.overlay().show_controls(scrollSlot, Pointing::Right, 40).right_click();
      scene.idle(10);
      scene.overlay().show_text(50).text("The value panel will allow you to configure it").point_at(scrollSlot).place_near_target();
      scene.idle(60);
      let mut blockage = scene.world().show_independent_section(util.position(4, 1, 0), Dir::Up);
      scene.world().move_section(blockage, util.of(-1.0, 0.0, 0.0), 0);

      for i in 0..20 {
         if i == 2 {
            scene.overlay()
               .show_text(60)
               .attach_key_frame()
               .text("Round Robin mode simply cycles through all outputs that are available")
               .point_at(util.block_surface(util.at(2, 1, 2), Dir::Up))
               .place_near_target()
               .colored(Palette::Output);
         }

         if i != 6 {
            if i == 7 {
               scene.overlay()
                  .show_text(60)
                  .attach_key_frame()
                  .text("If an output is unable to take more items, it will be skipped")
                  .point_at(util.block_surface(util.at(3, 1, 2), Dir::Up))
                  .place_near_target()
                  .colored(Palette::Green);
            }

            if i == 12 {
               scene.world().move_section(blockage, util.of(-1.0, 0.0, 0.0), 10);
               scene.world().set_block(util.at(3, 1, 0), State::new("minecraft:barrier"), false);
            }

            let mut index = i % 3;
            if i == 13 {
               scene.world().set_block(util.at(2, 1, 0), State::new("minecraft:barrier"), false);
               let mut blockage2 = scene.world().show_independent_section(util.position(4, 1, 0), Dir::Up);
               scene.world().move_section(blockage2, util.of(-2.0, 0.0, 0.0), 0);
               scene.overlay()
                  .show_text(60)
                  .attach_key_frame()
                  .text("Prefer First prioritizes the outputs selected earliest when configuring this Arm")
                  .point_at(util.block_surface(util.at(3, 1, 2), Dir::Up))
                  .place_near_target()
                  .colored(Palette::Green);
               index = 0;
            }

            if i == 14 {
               index = 1;
            }

            if i == 15 {
               index = 1;
            }

            if i >= 16 {
               index = 2;
            }

            scene.idle(5);
            scene.world().instruct_arm_to(armPos, "MOVE_TO_INPUT", None, 0);
            scene.idle(12);
            scene.world().instruct_arm_to(armPos, "SEARCH_OUTPUTS", Some(itm.clone()), -1);
            scene.world().remove_items_from_belt(depotPos);
            scene.idle(5);
            if i == 9 {
               scene.overlay()
                  .show_text(80)
                  .attach_key_frame()
                  .text("Forced Round Robin mode will never skip outputs, and instead wait until they are free")
                  .point_at(util.block_surface(util.at(3, 1, 2), Dir::Up))
                  .place_near_target()
                  .colored(Palette::Red);
               scene.idle(40);
               scene.world().move_section(blockage, util.of(1.0, 0.0, 0.0), 10);
               scene.world().set_block(util.at(3, 1, 0), State::new("minecraft:air"), false);
               scene.idle(50);
               scene.world().multiply_kinetic_speed(util.from_to(1, 1, 1, 5, 0, 3), 2.0);
            }

            scene.world().instruct_arm_to(armPos, "MOVE_TO_OUTPUT", Some(itm.clone()), index);
            scene.world().create_item_on_belt_like(depotPos, Dir::South, itm.clone());
            scene.idle(12);
            scene.world().instruct_arm_to(armPos, "SEARCH_INPUTS", None, -1);
            scene.world().create_item_on_belt(util.at(3 - index, 1, 2), Dir::Up, itm.clone());
         }
      }
}

pub fn redstone(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("mechanical_arm_redstone", "Controlling Mechanical Arms with Redstone");
      scene.configure_base_plate(0, 0, 5);
      scene.world().show_section(util.layer(0), Dir::Up);
      scene.idle(5);
      scene.world().show_section(util.from_to(1, 1, 3, 2, 1, 4), Dir::Down);
      scene.idle(5);
      scene.world().show_section(util.from_to(3, 1, 5, 4, 1, 3), Dir::West);
      scene.idle(5);
      scene.world().show_section(util.position(4, 1, 2), Dir::South);
      scene.idle(5);
      scene.world().show_section(util.from_to(2, 1, 1, 4, 1, 1), Dir::East);
      scene.idle(10);
      let mut redstone = util.from_to(1, 1, 0, 1, 1, 2);
      scene.world().show_section(redstone.clone(), Dir::South);
      let mut armPos = util.at(1, 1, 3);
      let mut leverPos = util.at(1, 1, 0);
      let mut itm = item("minecraft:redstone_ore");
      scene.world().create_item_on_belt_like(util.at(4, 1, 1), Dir::South, itm.clone());

      for i in 0..3 {
         scene.idle(12);
         if i == 1 {
            scene.world().toggle_redstone_power(redstone.clone());
            scene.effects().indicate_redstone(leverPos);
            scene.idle(10);
            scene.overlay()
               .show_text(60)
               .colored(Palette::Red)
               .attach_key_frame()
               .point_at(util.top_of(armPos))
               .place_near_target()
               .text("When powered by Redstone, Mechanical Arms will not activate");
            scene.idle(70);
            scene.world().toggle_redstone_power(redstone.clone());
         }

         if i == 2 {
            scene.idle(60);
            scene.world().toggle_redstone_power(redstone.clone());
            scene.idle(3);
            scene.world().toggle_redstone_power(redstone.clone());
            scene.effects().indicate_redstone(leverPos);
         }

         scene.world().instruct_arm_to(armPos, "MOVE_TO_INPUT", None, 0);
         scene.idle(18);
         scene.world().instruct_arm_to(armPos, "SEARCH_OUTPUTS", Some(itm.clone()), -1);
         scene.world().remove_items_from_belt(util.at(3, 1, 1));
         scene.idle(5);
         if i == 1 {
            scene.world().toggle_redstone_power(redstone.clone());
            scene.effects().indicate_redstone(leverPos);
            scene.overlay().show_text(60).point_at(util.top_of(armPos)).place_near_target().text("Before stopping, it will finish any started cycles");
         }

         scene.idle(10);
         if i == 2 {
            scene.overlay()
               .show_text(100)
               .colored(Palette::Green)
               .attach_key_frame()
               .point_at(util.top_of(armPos))
               .place_near_target()
               .text("Thus, a negative pulse can be used to trigger exactly one activation cycle");
         }

         scene.world().instruct_arm_to(armPos, "MOVE_TO_OUTPUT", Some(itm.clone()), 0);
         scene.world().create_item_on_belt_like(util.at(4, 1, 1), Dir::South, itm.clone());
         scene.idle(18);
         scene.world().instruct_arm_to(armPos, "SEARCH_INPUTS", None, -1);
         scene.world().create_item_on_belt(util.at(3, 1, 3), Dir::Up, itm.clone());
      }

      scene.idle(5);
}

/// `AllCreatePonderScenes.register`, the `ArmScenes` part.
pub fn register(r: &mut Registry) {
      r.for_components(&["mechanical_arm"])
         .add_story_board("mechanical_arm/setup", setup, &[ARM_TARGETS])
         .add_story_board("mechanical_arm/filter", filtering, &[])
         .add_story_board("mechanical_arm/modes", modes, &[])
         .add_story_board("mechanical_arm/redstone", redstone, &[]);
}
