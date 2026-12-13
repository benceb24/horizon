//! Create's `DetectorScenes` (P4b), transliterated (see `status/p3.md`).
#![allow(non_snake_case, unused_mut, unused_variables, unused_imports, unused_parens, clippy::all)]

use crate::ponder::prelude::*;
use super::packager::DEFAULT_BOX;
use crate::ponder::builder::{flip_dir, fluid_particle, jitter, pipe_axis_state, simple_particle};

pub fn smart_observer(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("smart_observer", "Advanced detection with Smart Observers");
      scene.configure_base_plate(0, 0, 5);
      scene.show_base_plate();
      scene.idle(5);
      let mut chuteObserver = util.from_to(0, 1, 4, 0, 2, 4);
      let mut chute = util.from_to(1, 1, 4, 1, 3, 4);
      let mut pipe = util.from_to(3, 1, 4, 3, 3, 4);
      let mut pipeObserver = util.from_to(4, 1, 4, 4, 2, 4);
      let mut redstoneDust = util.from_to(1, 1, 2, 0, 1, 2);
      let mut belt = util.from_to(1, 1, 1, 3, 1, 1);
      let mut chest = util.position(2, 1, 0);
      let mut amethyst = util.position(3, 1, 0);
      let mut largeCog = util.position(5, 0, 2);
      let mut smallCogs = util.from_to(3, 1, 2, 4, 1, 2);
      let mut observerPos = util.at(2, 1, 2);
      let mut funnelPos = util.at(3, 2, 1);
      let mut funnelChest = util.from_to(4, 1, 1, 4, 2, 1);
      scene.world().show_section(util.position_at(observerPos), Dir::Down);
      scene.idle(10);
      scene.overlay()
         .show_text(60)
         .text("Smart Observers can be used to detect a variety of events")
         .point_at(util.block_surface(observerPos, Dir::West))
         .place_near_target();
      scene.idle(50);
      scene.world().show_section(redstoneDust.clone(), Dir::East);
      scene.idle(5);
      let mut chestLink = scene.world().show_independent_section(chest.clone(), Dir::South);
      scene.world().move_section(chestLink, util.of(0.0, 0.0, 1.0), 0);
      scene.idle(15);
      let mut copperIngot = item("minecraft:copper_ingot");
      let mut amethystItem = item("minecraft:amethyst_block");
      scene.overlay().show_controls(util.block_surface(offset(observerPos, Dir::North, 1), Dir::North), Pointing::Right, 40).with_item(copperIngot.clone());
      scene.idle(7);
      scene.world().toggle_redstone_power(util.position_at(observerPos));
      scene.world().toggle_redstone_power(redstoneDust.clone());
      scene.effects().indicate_redstone(observerPos);
      scene.idle(15);
      scene.overlay()
         .show_text(60)
         .text("It can detect items or fluids inside of generic containers")
         .attach_key_frame()
         .point_at(util.block_surface(observerPos, Dir::West))
         .place_near_target();
      scene.idle(65);
      scene.overlay().show_centered_scroll_input(observerPos, Dir::Up, 10);
      scene.idle(5);
      scene.overlay().show_controls(util.block_surface(observerPos, Dir::Up), Pointing::Down, 60).right_click().with_item(amethystItem.clone());
      scene.idle(7);
      scene.world().set_filter_data(util.position_at(observerPos), amethystItem.clone());
      scene.world().toggle_redstone_power(util.position_at(observerPos));
      scene.world().toggle_redstone_power(redstoneDust.clone());
      scene.idle(25);
      scene.overlay()
         .show_text(60)
         .text("The filter slot can be used to look for specific contents only")
         .attach_key_frame()
         .point_at(util.block_surface(observerPos, Dir::Up))
         .place_near_target();
      scene.idle(50);
      scene.world().hide_independent_section(chestLink, Dir::East);
      scene.idle(10);
      let mut amethystLink = scene.world().show_independent_section(amethyst.clone(), Dir::East);
      scene.world().move_section(amethystLink, util.of(-1.0, 0.0, 1.0), 0);
      scene.idle(15);
      scene.world().toggle_redstone_power(util.position_at(observerPos));
      scene.world().toggle_redstone_power(redstoneDust.clone());
      scene.effects().indicate_redstone(observerPos);
      scene.idle(15);
      scene.overlay()
         .show_text(50)
         .text("It also activates when the block itself matches the filter")
         .attach_key_frame()
         .point_at(util.block_surface(offset(observerPos, Dir::North, 1), Dir::West))
         .place_near_target();
      scene.idle(45);
      scene.world().hide_independent_section(amethystLink, Dir::East);
      scene.world().toggle_redstone_power(util.position_at(observerPos));
      scene.world().toggle_redstone_power(redstoneDust.clone());
      scene.idle(15);
      scene.world().show_section(largeCog.clone(), Dir::Up);
      scene.idle(5);
      scene.world().show_section(smallCogs.clone(), Dir::Down);
      scene.world().show_section(belt.clone(), Dir::South);
      scene.idle(15);
      scene.world().set_filter_data(util.position(0, 2, 4), copperIngot.clone());
      scene.world().show_section(chuteObserver.clone(), Dir::Down);
      scene.idle(2);
      scene.world().set_filter_data(util.position(4, 2, 4), item("minecraft:lava_bucket"));
      scene.world().show_section(pipeObserver.clone(), Dir::Down);
      scene.idle(5);
      scene.world().show_section(chute.clone(), Dir::West);
      scene.idle(2);
      scene.world().show_section(pipe.clone(), Dir::East);
      scene.idle(10);
      scene.overlay()
         .show_text(60)
         .text("Additionally, smart observers can monitor belts, chutes and pipes")
         .attach_key_frame()
         .point_at(util.block_surface(observerPos, Dir::Up))
         .place_near_target();
      scene.idle(60);
      scene.world().create_item_on_belt(util.at(3, 1, 1), Dir::East, amethystItem.clone());
      scene.idle(15);
      scene.world().toggle_redstone_power(util.position_at(observerPos));
      scene.world().toggle_redstone_power(redstoneDust.clone());
      scene.effects().indicate_redstone(observerPos);
      scene.idle(13);
      scene.world().toggle_redstone_power(util.position_at(observerPos));
      scene.world().toggle_redstone_power(redstoneDust.clone());
      scene.idle(25);
      scene.world().show_section(funnelChest.clone(), Dir::West);
      scene.idle(5);
      scene.world().show_section(util.position_at(funnelPos), Dir::Down);
      scene.idle(5);
      let mut observerLink = scene.world().make_section_independent(util.position_at(observerPos));
      scene.world().move_section(observerLink, util.of(1.0, 1.0, 0.0), 10);
      scene.world().hide_section(redstoneDust.clone(), Dir::East);
      scene.idle(20);
      scene.overlay()
         .show_text(60)
         .text("...and will emit a pulse, if an item enters or exits a funnel")
         .attach_key_frame()
         .point_at(util.block_surface(offset(offset(observerPos, Dir::Up, 1), Dir::East, 1), Dir::West))
         .place_near_target();
      scene.idle(60);

      for i in 0..3 {
         scene.world().create_item_on_belt(util.at(3, 1, 1), Dir::East, amethystItem.clone());
         scene.world().toggle_redstone_power(util.position_at(observerPos));
         scene.effects().indicate_redstone(offset(offset(observerPos, Dir::Up, 1), Dir::East, 1));
         scene.idle(5);
         scene.world().toggle_redstone_power(util.position_at(observerPos));
         scene.idle(25);
      }
}

pub fn threshold_switch(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("threshold_switch", "Monitoring with the Threshold Switch");
      scene.configure_base_plate(0, 1, 5);
      let mut fluidTank = util.from_to(1, 1, 5, 1, 3, 5);
      let mut pulley = util.from_to(3, 2, 3, 2, 2, 3);
      let mut pulleyPos = util.at(2, 2, 3);
      let mut switchPos = util.at(1, 1, 3);
      let mut redstone = util.from_to(1, 1, 2, 1, 1, 1);
      let mut chest = util.from_to(3, 1, 3, 2, 1, 3);
      let mut belt = util.from_to(3, 0, 0, 3, 0, 6);
      let mut cogs = util.from_to(4, 0, 6, 5, 0, 6).add(util.position(5, 0, 5));
      let mut inFunnel = util.position(3, 1, 2);
      let mut outFunnel = util.position(3, 1, 4);
      let mut baseStrip = util.from_to(1, 0, 1, 1, 0, 5);
      let mut basePlate = util.from_to(0, 0, 1, 2, 0, 5).add(util.from_to(4, 0, 5, 4, 0, 1));
      scene.world().show_section(basePlate.clone(), Dir::Up);
      let mut stripLink = scene.world().show_independent_section(baseStrip.clone(), Dir::Up);
      scene.world().move_section(stripLink, util.of(2.0, 0.0, 0.0), 0);
      scene.idle(5);
      scene.world().show_section(util.position_at(switchPos), Dir::Down);
      scene.idle(10);
      scene.world().show_section(chest.clone(), Dir::West);
      scene.idle(10);
      scene.world().cycle_block_property(switchPos, "level");
      scene.idle(5);
      scene.overlay()
         .show_text(60)
         .text("Threshold Switches monitor the fill level of containers")
         .point_at(util.block_surface(switchPos, Dir::North))
         .place_near_target();
      scene.idle(60);
      scene.world().hide_independent_section(stripLink, Dir::Down);
      scene.idle(15);
      scene.world().show_section(cogs.clone(), Dir::West);
      scene.world().show_section(belt.clone(), Dir::North);
      scene.idle(5);
      scene.world().show_section(inFunnel.clone(), Dir::Down);
      scene.idle(10);
      scene.world().show_section(redstone.clone(), Dir::South);
      let mut ironIngot = items("minecraft:iron_ingot", 32);

      for i in 0..5 {
         scene.world().create_item_on_belt(util.at(3, 0, 0), Dir::North, ironIngot.clone());
         scene.idle(10);
         scene.world().remove_items_from_belt(util.at(3, 0, 2));
         scene.world().flap_funnel(util.at(3, 1, 2), false);
         if (i % 2 == 1) {
            scene.world().cycle_block_property(switchPos, "level");
         }
      }

      scene.add_lazy_keyframe();
      scene.world().create_item_on_belt(util.at(3, 0, 0), Dir::North, ironIngot.clone());
      scene.world().remove_items_from_belt(util.at(3, 0, 2));
      scene.world().multiply_kinetic_speed(util.everywhere(), 0.125);
      scene.idle(10);
      let mut upper = vadd(util.block_surface(switchPos, Dir::North), [0.0, 0.1875, 0.0]);
      scene.overlay().show_line(Palette::Red, vadd(upper, [0.125, 0.0, 0.0]), vsub(upper, [0.125, 0.0, 0.0]), 60);
      scene.overlay()
         .show_text(70)
         .text("When the inventory content exceeds the upper threshold...")
         .colored(Palette::Red)
         .point_at(vsub(upper, [0.125, 0.0, 0.0]))
         .place_near_target();
      scene.idle(60);
      scene.world().remove_items_from_belt(util.at(3, 0, 2));
      scene.world().flap_funnel(util.at(3, 1, 2), false);
      scene.world().cycle_block_property(switchPos, "level");
      scene.effects().indicate_redstone(switchPos);
      scene.world().toggle_redstone_power(redstone.clone());
      scene.idle(20);
      scene.overlay()
         .show_text(50)
         .text("...the switch will change its redstone output")
         .point_at(util.block_surface(offset(switchPos, Dir::North, 1), Dir::Down))
         .place_near_target();
      scene.idle(50);
      scene.world().show_section(outFunnel.clone(), Dir::Down);
      scene.world().toggle_redstone_power(outFunnel.clone());
      scene.idle(15);
      scene.world().multiply_kinetic_speed(util.everywhere(), 8.0);

      for ix in 0..5 {
         scene.idle(10);
         scene.world().create_item_on_belt(util.at(3, 0, 4), Dir::North, ironIngot.clone());
         if (ix % 3 == 1) {
            scene.world()
               .modify_block(switchPos, move |s| { let v = s.get("level").and_then(|v| v.parse::<i32>().ok()).unwrap_or(0); s.set("level", (v - 1).to_string()); }, false);
         }
      }

      scene.world().multiply_kinetic_speed(util.everywhere(), 0.125);
      let mut lower = vadd(util.block_surface(switchPos, Dir::North), [0.0, -0.1875, 0.0]);
      scene.overlay().show_line(Palette::Green, vadd(lower, [0.125, 0.0, 0.0]), vsub(lower, [0.125, 0.0, 0.0]), 60);
      scene.overlay()
         .show_text(70)
         .text("The signal stays until the lower threshold is reached")
         .attach_key_frame()
         .colored(Palette::Green)
         .point_at(vsub(lower, [0.125, 0.0, 0.0]))
         .place_near_target();
      scene.idle(30);

      for ixx in 0..3 {
         scene.idle(10);
         scene.world().create_item_on_belt(util.at(3, 0, 4), Dir::North, ironIngot.clone());
         if (ixx % 3 == 2) {
            scene.world()
               .modify_block(switchPos, move |s| { let v = s.get("level").and_then(|v| v.parse::<i32>().ok()).unwrap_or(0); s.set("level", (v - 1).to_string()); }, false);
         }
      }

      scene.world().toggle_redstone_power(redstone.clone());
      scene.idle(40);
      scene.overlay()
         .show_text(90)
         .text("The redstone output can now be used to control item supply, keeping the buffer filled")
         .point_at(util.block_surface(offset(switchPos, Dir::North, 1), Dir::Down))
         .attach_key_frame()
         .place_near_target();
      scene.idle(100);
      scene.add_keyframe();
      scene.overlay().show_line(Palette::Green, vadd(lower, [0.125, 0.0, 0.0]), vsub(lower, [0.125, 0.0, 0.0]), 105);
      scene.idle(5);
      scene.overlay().show_line(Palette::Red, vadd(upper, [0.125, 0.0, 0.0]), vsub(upper, [0.125, 0.0, 0.0]), 100);
      scene.idle(15);
      scene.overlay().show_controls(util.block_surface(switchPos, Dir::Up), Pointing::Down, 60).right_click();
      scene.idle(7);
      scene.overlay().show_text(70).text("The specific thresholds can be changed in the UI").point_at(vsub(upper, [0.125, 0.0, 0.0])).place_near_target();
      scene.idle(80);
      scene.overlay().show_centered_scroll_input(switchPos, Dir::Up, 70);
      scene.overlay()
         .show_text(70)
         .text("A filter can help to only count specific contents toward the total")
         .point_at(util.block_surface(switchPos, Dir::Up))
         .attach_key_frame()
         .place_near_target();
      scene.idle(80);
      scene.world().hide_section(belt.clone(), Dir::South);
      scene.world().hide_section(cogs.clone(), Dir::East);
      scene.idle(2);
      scene.world().hide_section(inFunnel.clone(), Dir::East);
      scene.idle(2);
      scene.world().hide_section(chest.clone(), Dir::East);
      scene.idle(2);
      scene.world().hide_section(outFunnel.clone(), Dir::East);
      scene.idle(9);
      let mut stripLink = scene.world().show_independent_section(baseStrip.clone(), Dir::Up);
      scene.world().move_section(stripLink, util.of(2.0, 0.0, 0.0), 0);
      scene.idle(5);
      let mut tankLink = scene.world().show_independent_section(fluidTank.clone(), Dir::Down);
      scene.world().move_section(tankLink, util.of(1.0, 0.0, -2.0), 0);
      scene.idle(10);
      scene.world().cycle_block_property(switchPos, "level");
      scene.world().cycle_block_property(switchPos, "level");
      scene.idle(15);
      scene.overlay()
         .show_text(70)
         .text("Fluid buffers can be monitored in a similar fashion")
         .point_at(util.block_surface(switchPos, Dir::North))
         .attach_key_frame()
         .place_near_target();
      scene.idle(80);
      scene.world().hide_independent_section(tankLink, Dir::South);
      scene.world().hide_section(redstone.clone(), Dir::North);
      let mut switchLink = scene.world().make_section_independent(util.position_at(switchPos));
      scene.idle(10);
      scene.world().move_section(switchLink, util.of(0.0, 1.0, 0.0), 15);
      scene.world().modify_block(switchPos, move |s| *s = s.clone().with("level", 0), false);
      scene.idle(5);
      scene.world().show_section(pulley.clone(), Dir::Down);
      scene.idle(15);
      let mut hole = scene.world().make_section_independent(util.position(2, 0, 3));
      scene.world().hide_independent_section(hole, Dir::Down);
      scene.overlay()
         .show_text(70)
         .text("...as well as, curiously, the length of an extended rope pulley")
         .point_at(util.block_surface(offset(switchPos, Dir::Up, 1), Dir::North))
         .attach_key_frame()
         .place_near_target();
      scene.idle(10);
      scene.world().set_kinetic_speed(pulley.clone(), 32.0);
      scene.world().move_pulley(pulleyPos, 15.0, 205);

      for ixxx in 0..4 {
         scene.idle(5);
         scene.world().cycle_block_property(switchPos, "level");
         scene.idle(45);
         if (ixxx == 1) {
            scene.mark_as_finished();
         }
      }

      scene.idle(5);
      scene.world().cycle_block_property(switchPos, "level");
      scene.world().set_kinetic_speed(pulley.clone(), 0.0);
}


pub fn register(r: &mut Registry) {
    r.for_components(&["content_observer"]).add_story_board("smart_observer", smart_observer, &[]);
    r.for_components(&["stockpile_switch"]).add_story_board("threshold_switch", threshold_switch, &[]);
}
