//! Create's `DeployerScenes`, transliterated call for call (see `status/p3.md`, `status/p4a.md`).

#![allow(non_snake_case, unused_mut, unused_variables, unused_assignments, unused_parens, clippy::all)]

use crate::ponder::prelude::*;

pub fn filter(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("deployer", "Using the Deployer");
      scene.configure_base_plate(0, 0, 5);
      let mut potPosition = util.at(1, 1, 2);
      let mut deployerPos = util.at(3, 1, 2);
      let mut deployerSelection = util.position_at(deployerPos);
      scene.world().set_block(potPosition, State::new("minecraft:air"), false);
      scene.world().show_section(util.layer(0).add(util.position(1, 1, 2)), Dir::Up);
      scene.idle(5);
      scene.world().show_section(util.from_to(3, 1, 3, 3, 1, 5), Dir::Down);
      scene.idle(10);
      scene.world().show_section(deployerSelection.clone(), Dir::South);
      scene.idle(10);
      scene.overlay()
         .show_text(60)
         .place_near_target()
         .point_at(util.top_of(deployerPos))
         .text("Given Rotational Force, a Deployer can imitate player interactions");
      scene.world().move_deployer(deployerPos, 1.0, 25);
      scene.idle(26);
      scene.world().move_deployer(deployerPos, -1.0, 25);
      scene.idle(44);
      scene.overlay()
         .show_outline_with_text(util.position_at(offset(deployerPos, Dir::West, 2)), 60)
         .text("It will always interact with the position 2 blocks in front of itself")
         .attach_key_frame()
         .place_near_target()
         .colored(Palette::Green)
         .attach_key_frame();
      scene.world().move_deployer(deployerPos, 1.0, 25);
      scene.idle(26);
      scene.world().move_deployer(deployerPos, -1.0, 25);
      scene.idle(20);
      scene.world().show_section(util.from_to(2, 1, 3, 2, 1, 1), Dir::Down);
      scene.idle(24);
      scene.overlay().show_text(50).point_at(util.top_of(offset(deployerPos, Dir::West, 1))).text("Blocks directly in front will not obstruct it").place_near_target();
      scene.world().move_deployer(deployerPos, 1.0, 25);
      scene.idle(26);
      scene.world().move_deployer(deployerPos, -1.0, 25);
      scene.idle(34);
      scene.world().hide_section(util.from_to(2, 1, 3, 2, 1, 1), Dir::Up);
      scene.idle(20);
      let mut actions = ["Place Blocks,", "Use Items,", "Activate Blocks,", "Harvest blocks", "and Attack Mobs"];
      scene.overlay().show_text(80).attach_key_frame().independent(40).place_near_target().text("Deployers can:");
      let mut y = 60;

      for s in actions.clone() {
         scene.idle(15);
         scene.overlay().show_text(50).colored(Palette::Medium).place_near_target().independent(y).text(s);
         y += 16;
      }

      scene.idle(50);
      let mut pot = item("minecraft:flower_pot");
      let mut frontVec = vadd(util.block_surface(deployerPos, Dir::West), [-0.125, 0.0, 0.0]);
      scene.overlay().show_controls(frontVec, Pointing::Down, 40).right_click().with_item(pot.clone());
      scene.idle(7);
      scene.world().set_deployer_held(deployerSelection.clone(), pot);
      scene.idle(10);
      scene.overlay().show_text(40).attach_key_frame().place_near_target().point_at(frontVec).text("Right-click the front to give it an Item to use");
      scene.idle(40);
      scene.world().move_deployer(deployerPos, 1.0, 25);
      scene.idle(26);
      scene.world().restore_blocks(util.position_at(potPosition));
      scene.world().clear_deployer_held(deployerSelection.clone());
      scene.world().move_deployer(deployerPos, -1.0, 25);
      scene.idle(20);
      scene.world().show_section(util.position_at(offset(deployerPos, Dir::Up, 1)), Dir::Down);
      let mut tulip = item("minecraft:red_tulip");
      let mut entitySpawn = util.top_of(offset(deployerPos, Dir::Up, 3));
      let mut entity1 = scene.world().create_item_entity(entitySpawn, util.of(0.0, 0.2, 0.0), tulip.clone());
      scene.idle(17);
      scene.world().discard_entity(entity1);
      scene.world().set_deployer_held(deployerSelection.clone(), tulip);
      scene.idle(10);
      scene.overlay().show_text(40).place_near_target().point_at(util.of(3.0, 2.5, 3.0)).text("Items can also be inserted automatically");
      scene.idle(30);
      scene.world().move_deployer(deployerPos, 1.0, 25);
      scene.idle(26);
      scene.world().set_block(potPosition, State::new("minecraft:potted_red_tulip"), false);
      scene.world().clear_deployer_held(deployerSelection.clone());
      scene.world().move_deployer(deployerPos, -1.0, 25);
      scene.idle(25);
      scene.world().hide_section(util.position_at(potPosition), Dir::Up);
      scene.world().hide_section(util.position_at(offset(deployerPos, Dir::Up, 1)), Dir::East);
      scene.idle(20);
      let mut filterSlot = vadd(util.top_of(deployerPos), [0.125, 0.0, 0.0]);
      scene.overlay().show_filter_slot_input_side(filterSlot, Dir::Up, 80);
      scene.overlay().show_text(40).attach_key_frame().place_near_target().point_at(filterSlot).text("Deployers carry a filter slot");
      scene.idle(50);
      let mut shears = item("minecraft:shears");
      scene.overlay().show_controls(filterSlot, Pointing::Down, 40).right_click().with_item(shears.clone());
      scene.idle(7);
      scene.world().set_filter_data(deployerSelection.clone(), shears.clone());
      scene.overlay().show_text(60).place_near_target().point_at(filterSlot).text("When a filter is set, it activates only while holding a matching item");
      scene.idle(70);
      // `entity.setColor(DyeColor.PINK)`, facing 210°.
      let mut pink = mod_api::Compound::new();
      pink.insert("Color".into(), mod_api::Tag::Byte(6));
      let mut sheep = scene.world().create_entity_with("minecraft:sheep", util.top_of(util.at(1, 0, 2)), 210.0, pink);
      scene.idle(20);
      scene.world().show_section(util.position_at(offset(deployerPos, Dir::Up, 1)), Dir::West);
      entity1 = scene.world().create_item_entity(entitySpawn, util.of(0.0, 0.2, 0.0), shears.clone());
      scene.idle(17);
      scene.world().discard_entity(entity1);
      scene.world().set_deployer_held(deployerSelection.clone(), shears.clone());
      scene.idle(10);
      scene.overlay().show_text(60).place_near_target().point_at(util.of(3.0, 2.5, 3.0)).text("Only items matching the filter can now be inserted...");
      scene.idle(70);
      scene.world().move_deployer(deployerPos, 1.0, 25);
      scene.idle(26);
      scene.world().modify_entity_data(sheep, |data| {
         data.insert("Sheared".into(), mod_api::Tag::Byte(1));
      });
      scene.effects()
         .emit_particles(
            vadd(util.top_of(offset(deployerPos, Dir::West, 2)), [0.0, -0.25, 0.0]),
            Emitter::WithinBlockSpace(EmitKind::Dust { argb: 0xFFF39DB5, size: 0.12 }, [0.0; 3]),
            25.0,
            1
         );
      scene.world().move_deployer(deployerPos, -1.0, 25);
      scene.world().show_section(util.position_at(offset(deployerPos, Dir::North, 1)), Dir::South);
      scene.idle(25);
      scene.overlay().show_text(80).place_near_target().point_at(util.of(3.5, 1.25, 1.25)).text("...and only non-matching items will be extracted");
      scene.world().flap_funnel(offset(deployerPos, Dir::North, 1), true);
      scene.world()
         .create_item_entity(
            vsub(util.center_of(offset(deployerPos, Dir::North, 1)), [0.0, 0.45, 0.0]), util.of(0.0, 0.0, -0.1), item("minecraft:pink_wool")
         );
      scene.mark_as_finished();

      for i in 0..10 {
         scene.idle(26);
         scene.world().move_deployer(deployerPos, 1.0, 25);
         scene.idle(26);
         scene.world().move_deployer(deployerPos, -1.0, 25);
         scene.idle(26);
      }
}

pub fn modes(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("deployer_modes", "Modes of the Deployer");
      scene.configure_base_plate(0, 0, 5);
      scene.world().show_section(util.layer(0), Dir::Up);
      scene.idle(5);
      scene.world().show_section(util.from_to(3, 1, 3, 3, 1, 5), Dir::Down);
      scene.idle(10);
      let mut deployerPos = util.at(3, 1, 2);
      let mut frontVec = vadd(util.block_surface(deployerPos, Dir::West), [-0.125, 0.0, 0.0]);
      let mut grassBlock = util.position(1, 1, 2);
      let mut deployerSelection = util.position_at(deployerPos);
      scene.world().show_section(deployerSelection.clone(), Dir::Down);
      scene.idle(10);
      scene.world().show_section(grassBlock.clone(), Dir::Down);
      scene.idle(10);
      let mut tool = item("minecraft:golden_hoe");
      scene.overlay().show_controls(util.top_of(deployerPos), Pointing::Down, 30).with_item(tool.clone());
      scene.idle(7);
      scene.world().set_deployer_held(deployerSelection.clone(), tool.clone());
      scene.idle(45);
      scene.world().set_kinetic_speed(util.position(2, 0, 5), 16.0);
      scene.world().set_kinetic_speed(util.layer(1), -32.0);
      scene.world().move_deployer(deployerPos, 1.0, 25);
      scene.overlay()
         .show_text(60)
         .attach_key_frame()
         .place_near_target()
         .point_at(util.top_of_xyz(1, 1, 2))
         .text("By default, a Deployer imitates a Right-click interaction");
      scene.idle(26);
      scene.world().replace_blocks(grassBlock.clone(), State::new("minecraft:farmland"), false);
      scene.world().move_deployer(deployerPos, -1.0, 25);
      scene.idle(46);
      scene.overlay().show_controls(frontVec, Pointing::Left, 40).right_click().with_item(item("create:wrench"));
      scene.idle(7);
      scene.world().modify_block_entity_nbt(deployerSelection.clone(), |nbt| put_string(nbt, "Mode", "PUNCH"));
      scene.idle(45);
      scene.overlay()
         .show_text(60)
         .attach_key_frame()
         .place_near_target()
         .point_at(util.top_of_xyz(1, 1, 2))
         .text("Using a Wrench, it can be set to imitate a Left-click instead");
      let mut breakingPos = offset(deployerPos, Dir::West, 2);

      for i in 0..4 {
         scene.idle(26);
         scene.world().move_deployer(deployerPos, 1.0, 25);
         scene.idle(26);
         scene.world().increment_block_breaking_progress(breakingPos);
         scene.world().increment_block_breaking_progress(breakingPos);
         scene.world().increment_block_breaking_progress(breakingPos);
         scene.world().move_deployer(deployerPos, -1.0, 25);
         if i == 3 {
            scene.world().create_item_entity(util.center_of(breakingPos), util.of(0.0, 0.0, 0.0), item("minecraft:dirt"));
         }

         scene.idle(26);
         if i == 0 {
            scene.mark_as_finished();
         }
      }
}

pub fn processing(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("deployer_processing", "Processing Items using Deployers");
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
      let mut tool = item("create:sand_paper");
      scene.overlay().show_controls(vadd(util.block_surface(offset(pressPos, Dir::Down, 1), Dir::East), [0.0, 0.15, 0.0]), Pointing::Right, 30).with_item(tool.clone());
      scene.idle(7);
      scene.world().set_deployer_held(pressS.clone(), tool.clone());
      scene.idle(25);
      let mut pressSide = util.block_surface(pressPos, Dir::West);
      scene.overlay()
         .show_text(60)
         .point_at(pressSide)
         .place_near_target()
         .attach_key_frame()
         .text("With a fitting held item, Deployers can process items provided beneath them");
      scene.idle(80);
      scene.overlay()
         .show_text(60)
         .point_at(vsub(pressSide, [0.0, 2.0, 0.0]))
         .place_near_target()
         .text("The Input items can be dropped or placed on a Depot under the Deployer");
      scene.idle(50);
      let mut quartz = item("create:rose_quartz");
      scene.world().create_item_on_belt_like(depotPos, Dir::North, quartz.clone());
      let mut depotCenter = util.center_of(offset(depotPos, Dir::South, 1));
      scene.overlay().show_controls(depotCenter, Pointing::Up, 30).with_item(quartz.clone());
      scene.idle(10);
      let mut targetV = vsub(util.center_of(pressPos), [0.0, 1.65, 0.0]);
      scene.world().move_deployer(pressPos, 1.0, 30);
      scene.idle(30);
      scene.world().move_deployer(pressPos, -1.0, 30);
      // `SandPaperItem.spawnParticles`: crumbs of the stack.
      scene.world().press_particles(targetV, quartz.clone());
      scene.world().remove_items_from_belt(depotPos);
      let mut polished = item("create:polished_rose_quartz");
      scene.world().create_item_on_belt_like(depotPos, Dir::Up, polished.clone());
      scene.idle(10);
      scene.overlay().show_controls(depotCenter, Pointing::Up, 50).with_item(polished.clone());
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
      let mut ingot = scene.world().create_item_on_belt(beltPos, Dir::South, quartz.clone());
      scene.idle(15);
      let mut ingot2 = scene.world().create_item_on_belt(beltPos, Dir::South, quartz.clone());
      scene.idle(15);
      scene.world().stall_belt_item(ingot, true);
      scene.world().move_deployer(pressPos, 1.0, 30);
      scene.overlay().show_text(50).point_at(pressSide).place_near_target().attach_key_frame().text("The Deployer will hold and process them automatically");
      scene.idle(30);
      scene.world().move_deployer(pressPos, -1.0, 30);
      // `SandPaperItem.spawnParticles`: crumbs of the stack.
      scene.world().press_particles(targetV, quartz.clone());
      scene.world().remove_items_from_belt(offset(pressPos, Dir::Down, 2));
      ingot = scene.world().create_item_on_belt(offset(pressPos, Dir::Down, 2), Dir::Up, polished.clone());
      scene.world().stall_belt_item(ingot, true);
      scene.idle(15);
      scene.world().stall_belt_item(ingot, false);
      scene.idle(15);
      scene.world().stall_belt_item(ingot2, true);
      scene.world().move_deployer(pressPos, 1.0, 30);
      scene.idle(30);
      scene.world().move_deployer(pressPos, -1.0, 30);
      // `SandPaperItem.spawnParticles`: crumbs of the stack.
      scene.world().press_particles(targetV, quartz.clone());
      scene.world().remove_items_from_belt(offset(pressPos, Dir::Down, 2));
      ingot2 = scene.world().create_item_on_belt(offset(pressPos, Dir::Down, 2), Dir::Up, polished.clone());
      scene.world().stall_belt_item(ingot2, true);
      scene.idle(15);
      scene.world().stall_belt_item(ingot2, false);
}

pub fn redstone(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("deployer_redstone", "Controlling Deployers with Redstone");
      scene.configure_base_plate(0, 0, 5);
      scene.world().show_section(util.layer(0), Dir::Up);
      scene.idle(5);
      scene.world().show_section(util.from_to(3, 1, 5, 3, 1, 3), Dir::Down);
      let mut deployerPos = util.at(3, 1, 3);
      let mut redstone = util.from_to(3, 1, 1, 3, 1, 2);
      let mut leverPos = util.at(3, 1, 1);
      scene.world().toggle_redstone_power(redstone.clone());
      scene.idle(26);
      scene.world().move_deployer(deployerPos, 1.0, 30);
      scene.idle(31);
      scene.world().move_deployer(deployerPos, -1.0, 30);
      scene.world().show_section(redstone.clone(), Dir::South);
      scene.idle(31);
      scene.world().toggle_redstone_power(redstone.clone());
      scene.effects().indicate_redstone(leverPos);
      scene.idle(10);
      scene.overlay()
         .show_text(60)
         .colored(Palette::Red)
         .attach_key_frame()
         .point_at(util.top_of(deployerPos))
         .place_near_target()
         .text("When powered by Redstone, Deployers will not activate");
      scene.idle(70);
      scene.world().toggle_redstone_power(redstone.clone());
      scene.idle(10);
      scene.world().move_deployer(deployerPos, 1.0, 30);
      scene.idle(10);
      scene.world().toggle_redstone_power(redstone.clone());
      scene.effects().indicate_redstone(leverPos);
      scene.idle(21);
      scene.overlay()
         .show_text(60)
         .point_at(util.top_of(deployerPos))
         .place_near_target()
         .text("Before stopping, the Deployer will finish any started cycles");
      scene.world().move_deployer(deployerPos, -1.0, 30);
      scene.idle(70);
      scene.world().toggle_redstone_power(redstone.clone());
      scene.idle(3);
      scene.world().toggle_redstone_power(redstone.clone());
      scene.effects().indicate_redstone(leverPos);
      scene.world().move_deployer(deployerPos, 1.0, 30);
      scene.overlay()
         .show_text(100)
         .colored(Palette::Green)
         .attach_key_frame()
         .point_at(util.top_of(deployerPos))
         .place_near_target()
         .text("Thus, a negative pulse can be used to trigger exactly one activation cycle");
      scene.idle(31);
      scene.world().move_deployer(deployerPos, -1.0, 30);
      scene.idle(40);
}

pub fn contraption(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("deployer_contraption", "Using Deployers on Contraptions");
      scene.configure_base_plate(0, 0, 6);
      scene.scale_scene_view(0.9);
      let mut flowers = util.from_to(4, 1, 1, 1, 1, 1);
      scene.world().replace_blocks(flowers.clone(), State::new("minecraft:air"), false);
      let mut kinetics = util.from_to(5, 1, 6, 5, 1, 3);
      let mut deployerPos = util.at(4, 1, 3);
      let mut deployerSelection = util.position_at(deployerPos);
      scene.world().cycle_block_property(deployerPos, "axis_along_first");
      scene.world().show_section(util.layer(0).add(flowers.clone()), Dir::Up);
      scene.idle(5);
      let mut pistonHead = scene.world().show_independent_section(util.from_to(5, 1, 2, 8, 1, 2), Dir::Down);
      scene.world().move_section(pistonHead, util.of(0.0, 0.0, 1.0), 0);
      scene.world().show_section(kinetics.clone(), Dir::Down);
      scene.idle(5);
      let mut contraption = scene.world().show_independent_section(deployerSelection.clone(), Dir::Down);
      scene.idle(5);
      scene.world().glue_block_onto(util.at(4, 2, 3), Dir::Down, contraption);
      scene.overlay()
         .show_text(60)
         .attach_key_frame()
         .place_near_target()
         .point_at(util.block_surface(deployerPos, Dir::West))
         .text("Whenever Deployers are moved as part of an animated Contraption...");
      scene.idle(70);
      scene.world().set_kinetic_speed(util.position(4, 0, 6), -8.0);
      scene.world().set_kinetic_speed(kinetics.clone(), 16.0);
      scene.world().move_section(pistonHead, util.of(-3.0, 0.0, 0.0), 100);
      scene.world().move_section(contraption, util.of(-3.0, 0.0, 0.0), 100);

      for x in 0..4 {
         scene.world().move_deployer(deployerPos, 1.0, 9);
         scene.idle(10);
         scene.world().move_deployer(deployerPos, -1.0, 9);
         scene.world().restore_blocks(util.position(4 - x, 1, 1));
         scene.idle(18);
      }

      scene.overlay()
         .show_outline_with_text(flowers.clone(), 90)
         .attach_key_frame()
         .colored(Palette::Green)
         .text("They activate at each visited location, using items from inventories anywhere on the contraption");
      scene.idle(100);
      scene.world().hide_section(flowers.clone(), Dir::Up);
      scene.idle(15);
      scene.world().replace_blocks(flowers.clone(), State::new("minecraft:air"), false);
      scene.world().show_section(flowers.clone(), Dir::Up);
      let mut filterSlot = vadd(util.block_surface(offset(deployerPos, Dir::West, 3), Dir::West), [0.0, 0.0, 0.125]);
      scene.overlay().show_filter_slot_input_side(filterSlot, Dir::West, 80);
      scene.overlay().show_text(60).attach_key_frame().place_near_target().point_at(filterSlot).text("The Filter slot can be used to specify which items to pull");
      scene.idle(70);
      let mut poppy = item("minecraft:poppy");
      scene.overlay().show_controls(filterSlot, Pointing::Down, 30).with_item(poppy.clone());
      scene.idle(7);
      scene.world().set_filter_data(deployerSelection.clone(), poppy.clone());
      scene.idle(25);
      scene.world().set_kinetic_speed(util.position(4, 0, 6), 8.0);
      scene.world().set_kinetic_speed(kinetics.clone(), -16.0);
      scene.world().move_section(pistonHead, util.of(3.0, 0.0, 0.0), 100);
      scene.world().move_section(contraption, util.of(3.0, 0.0, 0.0), 100);

      for x in 0..4 {
         scene.world().move_deployer(deployerPos, 1.0, 9);
         scene.idle(10);
         scene.world().move_deployer(deployerPos, -1.0, 9);
         scene.world().set_block(util.at(1 + x, 1, 1), State::new("minecraft:poppy"), false);
         scene.idle(18);
      }
}

/// `AllCreatePonderScenes.register`, the `DeployerScenes` part.
pub fn register(r: &mut Registry) {
      r.for_components(&["deployer"])
         .add_story_board("deployer/filter", filter, &[KINETIC_APPLIANCES])
         .add_story_board("deployer/modes", modes, &[])
         .add_story_board("deployer/processing", processing, &[])
         .add_story_board("deployer/redstone", redstone, &[])
         .add_story_board("deployer/contraption", contraption, &[CONTRAPTION_ACTOR]);
}
