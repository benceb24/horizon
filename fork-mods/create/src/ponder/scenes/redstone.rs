//! Create's `RedstoneScenes, RedstoneScenes2` (P4b), transliterated (see `status/p3.md`).
#![allow(non_snake_case, unused_mut, unused_variables, unused_imports, unused_parens, clippy::all)]

use crate::ponder::prelude::*;
use super::packager::DEFAULT_BOX;
use crate::ponder::builder::{flip_dir, fluid_particle, jitter, pipe_axis_state, simple_particle};

pub fn sticker(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("sticker", "Attaching blocks using the Sticker");
      scene.configure_base_plate(0, 0, 5);
      scene.show_base_plate();
      scene.idle(5);
      let mut redstone = util.from_to(0, 2, 2, 2, 2, 2);
      let mut stickerPos = util.at(2, 2, 2);
      let mut stickerSelect = util.position_at(stickerPos);
      let mut buttonPos = util.at(0, 2, 2);
      let mut bearingPos = util.at(2, 1, 2);
      scene.world().show_section(util.from_to(2, 1, 2, 0, 2, 2).substract(stickerSelect.clone()), Dir::Down);
      scene.idle(10);
      let mut sticker = scene.world().show_independent_section(stickerSelect.clone(), Dir::Down);
      scene.idle(10);
      let mut plank = scene.world().show_independent_section(util.position(2, 2, 1), Dir::South);
      scene.world().configure_center_of_rotation(sticker, util.center_of(stickerPos));
      scene.world().configure_center_of_rotation(plank, util.center_of(stickerPos));
      scene.overlay()
         .show_text(60)
         .text("Stickers are ideal for Redstone-controlled block attachment")
         .attach_key_frame()
         .point_at(util.block_surface(stickerPos, Dir::West))
         .place_near_target();
      scene.idle(70);
      scene.world().toggle_redstone_power(redstone.clone());
      scene.world().modify_block(stickerPos, move |s| *s = s.clone().with("extended", true), false);
      scene.effects().indicate_redstone(buttonPos);
      scene.idle(20);
      scene.world().toggle_redstone_power(redstone.clone());
      scene.idle(20);
      scene.overlay()
         .show_text(60)
         .text("Upon receiving a signal, it will toggle its state")
         .point_at(util.block_surface(stickerPos, Dir::West))
         .place_near_target();
      scene.idle(70);
      scene.world().rotate_bearing(bearingPos, 540.0, 80);
      scene.world().rotate_section(sticker, 0.0, 540.0, 0.0, 80);
      scene.world().rotate_section(plank, 0.0, 540.0, 0.0, 80);
      scene.overlay()
         .show_text(70)
         .text("If it is now moved in a contraption, the block will move with it")
         .point_at(util.top_of(stickerPos))
         .place_near_target();
      scene.idle(90);
      scene.add_keyframe();
      scene.world().toggle_redstone_power(redstone.clone());
      scene.world().modify_block(stickerPos, move |s| *s = s.clone().with("extended", false), false);
      scene.effects().indicate_redstone(buttonPos);
      scene.idle(20);
      scene.world().toggle_redstone_power(redstone.clone());
      scene.idle(20);
      scene.overlay()
         .show_text(60)
         .text("Toggled once again, the block is no longer attached")
         .point_at(util.block_surface(stickerPos, Dir::West))
         .place_near_target();
      scene.idle(70);
      scene.world().rotate_bearing(bearingPos, 540.0, 80);
      scene.world().rotate_section(sticker, 0.0, 540.0, 0.0, 80);
}

pub fn contact(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("redstone_contact", "Redstone Contacts");
      scene.configure_base_plate(0, 0, 5);
      scene.show_base_plate();
      scene.idle(5);
      let mut contactAndRedstone = util.from_to(1, 1, 0, 1, 1, 2);
      let mut topContact = util.position(1, 2, 2);
      scene.world().toggle_redstone_power(contactAndRedstone.clone());
      scene.world().toggle_redstone_power(topContact.clone());
      scene.world().show_section(contactAndRedstone.clone(), Dir::Down);
      let mut bearingPos = util.at(3, 1, 2);
      scene.idle(25);
      let mut contact = scene.world().show_independent_section(topContact.clone(), Dir::Down);
      scene.idle(10);
      scene.world().toggle_redstone_power(topContact.clone());
      scene.world().toggle_redstone_power(contactAndRedstone.clone());
      scene.effects().indicate_redstone(util.at(1, 1, 2));
      scene.idle(10);
      scene.overlay()
         .show_text(60)
         .attach_key_frame()
         .place_near_target()
         .point_at(util.of(1.0, 2.0, 2.5))
         .text("Redstone Contacts facing each other will emit a redstone signal");
      scene.idle(70);
      scene.world().show_section(util.position_at(bearingPos), Dir::Down);
      scene.idle(10);
      scene.world().show_section_and_merge(util.from_to(2, 2, 2, 4, 2, 2), Dir::Down, contact);
      scene.idle(10);
      scene.effects().super_glue(util.at(1, 2, 2), Dir::East, true);
      scene.world().configure_center_of_rotation(contact, util.center_of(bearingPos));
      let mut speed = 2;
      scene.idle(10);
      scene.world().rotate_bearing(bearingPos, 10.0, speed);
      scene.world().rotate_section(contact, 0.0, 10.0, 0.0, speed);
      scene.idle(speed);
      scene.world().toggle_redstone_power(topContact.clone());
      scene.world().toggle_redstone_power(contactAndRedstone.clone());
      scene.effects().indicate_redstone(util.at(1, 1, 2));
      scene.world().rotate_bearing(bearingPos, 340.0, 34 * speed);
      scene.world().rotate_section(contact, 0.0, 340.0, 0.0, 34 * speed);
      scene.add_keyframe();
      scene.idle(34 * speed);
      scene.overlay()
         .show_text(100)
         .place_near_target()
         .point_at(util.of(1.0, 1.5, 2.5))
         .text("This still applies when one of them is part of a moving Contraption");

      for i in 0..5 {
         scene.world().toggle_redstone_power(topContact.clone());
         scene.world().toggle_redstone_power(contactAndRedstone.clone());
         scene.effects().indicate_redstone(util.at(1, 1, 2));
         scene.world().rotate_bearing(bearingPos, 20.0, 2 * speed);
         scene.world().rotate_section(contact, 0.0, 20.0, 0.0, 2 * speed);
         scene.idle(2 * speed);
         scene.world().toggle_redstone_power(topContact.clone());
         scene.world().toggle_redstone_power(contactAndRedstone.clone());
         scene.world().rotate_bearing(bearingPos, 340.0, 34 * speed);
         scene.world().rotate_section(contact, 0.0, 340.0, 0.0, 34 * speed);
         scene.idle(34 * speed);
         if (i == 0) {
            scene.mark_as_finished();
         }
      }

      scene.world().toggle_redstone_power(topContact.clone());
      scene.world().toggle_redstone_power(contactAndRedstone.clone());
      scene.world().rotate_bearing(bearingPos, 10.0, speed);
      scene.world().rotate_section(contact, 0.0, 10.0, 0.0, speed);
}

pub fn pulse_extender(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("pulse_extender", "Controlling signals using Pulse Extenders");
      scene.configure_base_plate(0, 0, 5);
      scene.world().show_section(util.layer(0), Dir::Up);
      let mut circuitPos = util.at(2, 1, 2);
      let mut leverPos = util.at(4, 1, 2);
      scene.world().modify_block_entity_nbt(util.position_at(circuitPos), move |nbt| put_int(nbt, "ScrollValue", 30));
      scene.world().show_section(util.layers_from(1).substract(util.position_at(circuitPos)), Dir::Up);
      scene.idle(10);
      scene.world().show_section(util.position_at(circuitPos), Dir::Down);
      scene.idle(20);
      let mut circuitTop = vadd(util.block_surface(circuitPos, Dir::Down), [0.0, 0.1875, 0.0]);
      scene.overlay().show_text(70).text("Pulse Extenders can lengthen a signal passing through").attach_key_frame().place_near_target().point_at(circuitTop);
      scene.idle(60);
      scene.effects().indicate_redstone(leverPos);
      scene.world().toggle_redstone_power(util.from_to(4, 1, 2, 2, 1, 2));
      scene.idle(2);
      scene.world().toggle_redstone_power(util.from_to(1, 1, 2, 0, 1, 2));
      scene.idle(15);
      scene.overlay().show_text(60).text("They activate after a short delay...").place_near_target().point_at(util.top_of(util.at(0, 1, 2)));
      scene.idle(50);
      scene.effects().indicate_redstone(leverPos);
      scene.world().toggle_redstone_power(util.from_to(4, 1, 2, 2, 1, 2));
      scene.idle(30);
      scene.world().cycle_block_property(circuitPos, "powering");
      scene.world().toggle_redstone_power(util.position(1, 1, 2));
      scene.idle(1);
      scene.world().toggle_redstone_power(util.position(0, 1, 2));
      scene.idle(15);
      scene.overlay().show_text(40).text("...and cool down for the configured duration").place_near_target().point_at(util.top_of(util.at(0, 1, 2)));
      scene.idle(50);
      scene.overlay().show_repeater_scroll_input(circuitPos, 60);
      scene.overlay().show_controls(circuitTop, Pointing::Down, 60).right_click();
      scene.idle(10);
      scene.overlay().show_text(60).text("Using the value panel, the discharge time can be configured").attach_key_frame().place_near_target().point_at(circuitTop);
      scene.world().modify_block_entity_nbt(util.position_at(circuitPos), move |nbt| put_int(nbt, "ScrollValue", 120));
      scene.idle(70);
      scene.effects().indicate_redstone(leverPos);
      scene.world().toggle_redstone_power(util.from_to(4, 1, 2, 2, 1, 2));
      scene.idle(2);
      scene.world().toggle_redstone_power(util.from_to(1, 1, 2, 0, 1, 2));
      scene.idle(20);
      scene.effects().indicate_redstone(leverPos);
      scene.world().toggle_redstone_power(util.from_to(4, 1, 2, 2, 1, 2));
      scene.idle(15);
      scene.overlay().show_text(50).text("The configured duration can range up to an hour").place_near_target().point_at(circuitTop);
      scene.idle(70);
      scene.world().cycle_block_property(circuitPos, "powering");
      scene.world().toggle_redstone_power(util.position(1, 1, 2));
      scene.idle(1);
      scene.world().toggle_redstone_power(util.position(0, 1, 2));
      scene.idle(15);
}

pub fn pulse_repeater(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("pulse_repeater", "Controlling signals using Pulse Repeaters");
      scene.configure_base_plate(0, 0, 5);
      scene.world().show_section(util.layer(0), Dir::Up);
      let mut circuitPos = util.at(2, 1, 2);
      let mut leverPos = util.at(4, 1, 2);
      scene.world().modify_block_entity_nbt(util.position_at(circuitPos), move |nbt| put_int(nbt, "ScrollValue", 30));
      scene.world().show_section(util.layers_from(1).substract(util.position_at(circuitPos)), Dir::Up);
      scene.idle(10);
      scene.world().show_section(util.position_at(circuitPos), Dir::Down);
      scene.idle(20);
      let mut circuitTop = vadd(util.block_surface(circuitPos, Dir::Down), [0.0, 0.1875, 0.0]);
      scene.effects().indicate_redstone(leverPos);
      scene.world().toggle_redstone_power(util.from_to(4, 1, 2, 2, 1, 2));
      scene.idle(30);
      scene.world().cycle_block_property(circuitPos, "powering");
      scene.world().toggle_redstone_power(util.from_to(1, 1, 2, 0, 1, 2));
      scene.idle(2);
      scene.world().cycle_block_property(circuitPos, "powering");
      scene.world().toggle_redstone_power(util.position(1, 1, 2));
      scene.idle(1);
      scene.world().toggle_redstone_power(util.position(0, 1, 2));
      scene.idle(15);
      scene.overlay().show_text(60).text("Pulse Repeaters emit a short pulse after a delay").attach_key_frame().place_near_target().point_at(circuitTop);
      scene.world().toggle_redstone_power(util.from_to(4, 1, 2, 2, 1, 2));
      scene.idle(70);
      scene.overlay().show_repeater_scroll_input(circuitPos, 60);
      scene.overlay().show_controls(circuitTop, Pointing::Down, 60).right_click();
      scene.idle(10);
      scene.overlay().show_text(60).text("Using the value panel, the charge time can be configured").attach_key_frame().place_near_target().point_at(circuitTop);
      scene.world().modify_block_entity_nbt(util.position_at(circuitPos), move |nbt| put_int(nbt, "ScrollValue", 120));
      scene.idle(70);
      scene.effects().indicate_redstone(leverPos);
      scene.world().toggle_redstone_power(util.from_to(4, 1, 2, 2, 1, 2));
      scene.idle(60);
      scene.overlay().show_text(50).text("Configured delays can range up to an hour").place_near_target().point_at(circuitTop);
      scene.idle(60);
      scene.world().cycle_block_property(circuitPos, "powering");
      scene.world().toggle_redstone_power(util.from_to(1, 1, 2, 0, 1, 2));
      scene.idle(2);
      scene.world().cycle_block_property(circuitPos, "powering");
      scene.world().toggle_redstone_power(util.position(1, 1, 2));
      scene.idle(1);
      scene.world().toggle_redstone_power(util.position(0, 1, 2));
}

pub fn powered_latch(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("powered_latch", "Controlling signals using the Powered Latch");
      scene.configure_base_plate(0, 0, 5);
      scene.world().show_section(util.layer(0), Dir::Up);
      let mut circuitPos = util.at(2, 1, 2);
      let mut buttonPos = util.at(4, 1, 2);
      let mut circuitTop = vadd(util.block_surface(circuitPos, Dir::Down), [0.0, 0.1875, 0.0]);
      scene.world().show_section(util.layers_from(1).substract(util.position_at(circuitPos)), Dir::Up);
      scene.idle(10);
      scene.world().show_section(util.position_at(circuitPos), Dir::Down);
      scene.idle(20);
      scene.overlay().show_text(40).attach_key_frame().text("Powered Latches are redstone controllable Levers").place_near_target().point_at(circuitTop);
      scene.idle(50);
      scene.effects().indicate_redstone(buttonPos);
      scene.world().toggle_redstone_power(util.from_to(4, 1, 2, 0, 1, 2));
      scene.world().cycle_block_property(circuitPos, "powering");
      scene.idle(30);
      scene.world().toggle_redstone_power(util.from_to(4, 1, 2, 3, 1, 2));
      let mut bb = Aabb::of(circuitPos).inflate(-0.48, -0.45, -0.05).move_by(0.575, -0.45, 0.0);
      scene.overlay().chase_bounding_box_outline(Palette::Green, bb, bb, 40);
      scene.overlay().show_text(40).colored(Palette::Green).text("Signals at the back switch it on").place_near_target().point_at(bb.center());
      scene.idle(60);
      scene.effects().indicate_redstone(util.at(2, 1, 0));
      scene.world().toggle_redstone_power(util.from_to(2, 1, 0, 2, 1, 1));
      scene.world().toggle_redstone_power(util.from_to(2, 1, 2, 0, 1, 2));
      scene.world().cycle_block_property(circuitPos, "powering");
      scene.idle(30);
      scene.world().toggle_redstone_power(util.from_to(2, 1, 0, 2, 1, 1));
      bb = Aabb::of(circuitPos).inflate(-0.05, -0.45, -0.48).move_by(0.0, -0.45, 0.575);
      let mut bb2 = Aabb::of(circuitPos).inflate(-0.05, -0.45, -0.48).move_by(0.0, -0.45, -0.575);
      scene.overlay().chase_bounding_box_outline(Palette::Red, bb, bb, 40);
      scene.overlay().chase_bounding_box_outline(Palette::Red, bb2, bb2, 40);
      scene.overlay().show_text(40).colored(Palette::Red).text("Signals from the side switch it back off").place_near_target().point_at(bb2.center());
      scene.idle(50);
      scene.add_keyframe();
      scene.idle(10);
      scene.overlay().show_controls(circuitTop, Pointing::Down, 40).right_click();
      scene.idle(7);
      scene.world().toggle_redstone_power(util.from_to(2, 1, 2, 0, 1, 2));
      scene.world().cycle_block_property(circuitPos, "powering");
      scene.idle(10);
      scene.overlay().show_text(50).text("Powered latches can also be toggled manually").place_near_target().point_at(circuitTop);
      scene.idle(60);
      scene.overlay().show_controls(circuitTop, Pointing::Down, 40).right_click();
      scene.idle(7);
      scene.world().toggle_redstone_power(util.from_to(2, 1, 2, 0, 1, 2));
      scene.world().cycle_block_property(circuitPos, "powering");
      scene.idle(10);
}

pub fn powered_toggle_latch(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("powered_toggle_latch", "Controlling signals using the Powered Toggle Latch");
      scene.configure_base_plate(0, 0, 5);
      scene.world().show_section(util.layer(0), Dir::Up);
      let mut circuitPos = util.at(2, 1, 2);
      let mut buttonPos = util.at(4, 1, 2);
      let mut circuitTop = vadd(util.block_surface(circuitPos, Dir::Down), [0.0, 0.1875, 0.0]);
      scene.world().show_section(util.layers_from(1).substract(util.position_at(circuitPos)), Dir::Up);
      scene.idle(10);
      scene.world().show_section(util.position_at(circuitPos), Dir::Down);
      scene.idle(20);
      scene.overlay().show_text(40).attach_key_frame().text("Powered Toggle Latches are redstone controllable Levers").place_near_target().point_at(circuitTop);
      scene.idle(50);
      scene.effects().indicate_redstone(buttonPos);
      scene.world().toggle_redstone_power(util.from_to(4, 1, 2, 0, 1, 2));
      scene.world().cycle_block_property(circuitPos, "powering");
      scene.idle(30);
      scene.world().toggle_redstone_power(util.from_to(4, 1, 2, 3, 1, 2));
      let mut bb = Aabb::of(circuitPos).inflate(-0.48, -0.45, -0.05).move_by(0.575, -0.45, 0.0);
      scene.overlay().chase_bounding_box_outline(Palette::Green, bb, bb, 40);
      scene.overlay().show_text(40).colored(Palette::Green).text("Signals at the back will toggle its state").place_near_target().point_at(bb.center());
      scene.idle(60);
      scene.effects().indicate_redstone(buttonPos);
      scene.world().toggle_redstone_power(util.from_to(4, 1, 2, 0, 1, 2));
      scene.world().cycle_block_property(circuitPos, "powering");
      scene.idle(30);
      scene.world().toggle_redstone_power(util.from_to(4, 1, 2, 3, 1, 2));
      scene.overlay().chase_bounding_box_outline(Palette::Red, bb, bb, 40);
      scene.overlay().show_text(30).colored(Palette::Red).text("...on and back off").place_near_target().point_at(bb.center());
      scene.idle(50);
      scene.add_keyframe();
      scene.idle(10);
      scene.overlay().show_controls(circuitTop, Pointing::Down, 40).right_click();
      scene.idle(7);
      scene.world().toggle_redstone_power(util.from_to(2, 1, 2, 0, 1, 2));
      scene.world().cycle_block_property(circuitPos, "powering");
      scene.idle(10);
      scene.overlay().show_text(50).text("Powered toggle latches can also be toggled manually").place_near_target().point_at(circuitTop);
      scene.idle(60);
      scene.overlay().show_controls(circuitTop, Pointing::Down, 40).right_click();
      scene.idle(7);
      scene.world().toggle_redstone_power(util.from_to(2, 1, 2, 0, 1, 2));
      scene.world().cycle_block_property(circuitPos, "powering");
      scene.idle(10);
}

pub fn analog_lever(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("analog_lever", "Controlling signals using the Analog Lever");
      scene.configure_base_plate(0, 0, 5);
      let mut wireLocations: [Pos; 15] = [
         util.at(2, 1, 1),
         util.at(2, 1, 0),
         util.at(1, 1, 0),
         util.at(0, 1, 0),
         util.at(0, 1, 1),
         util.at(0, 1, 2),
         util.at(0, 1, 3),
         util.at(0, 1, 4),
         util.at(1, 1, 4),
         util.at(2, 1, 4),
         util.at(3, 1, 4),
         util.at(4, 1, 4),
         util.at(4, 1, 3),
         util.at(4, 1, 2),
         util.at(4, 1, 1)
      ];
      let mut leverSelection = util.from_to(2, 1, 2, 2, 2, 2);
      let mut lamp = util.position(4, 1, 0);
      let mut leverPos = util.at(2, 2, 2);
      let mut leverVec = vadd(util.center_of(leverPos), [0.0, -0.25, 0.0]);
      scene.world().show_section(util.layers_from(0).substract(lamp.clone()).substract(leverSelection.clone()), Dir::Up);
      scene.idle(5);
      scene.world().show_section(lamp.clone(), Dir::Down);
      scene.idle(10);
      scene.world().show_section(leverSelection.clone(), Dir::Down);
      scene.idle(20);
      scene.overlay()
         .show_text(60)
         .text("Analog Levers make for a compact and precise source of redstone power")
         .place_near_target()
         .attach_key_frame()
         .point_at(leverVec);
      scene.idle(70);
      scene.overlay().show_controls(leverVec, Pointing::Down, 40).right_click();
      scene.idle(7);

      for i in 0..7 {
         scene.idle(2);
         let mut state = i + 1;
         scene.world().modify_block_entity_nbt(leverSelection.clone(), move |nbt| put_int(nbt, "State", state));
         scene.world().modify_block(wireLocations[i as usize], move |s| s.set("power", (8 - state).to_string()), false);
         scene.effects().indicate_redstone(wireLocations[i as usize]);
      }

      scene.idle(20);
      scene.overlay().show_text(60).attach_key_frame().text("Right-click to increase its analog power output").place_near_target().point_at(leverVec);
      scene.idle(70);
      scene.overlay().show_controls(leverVec, Pointing::Down, 40).right_click().while_sneaking();
      scene.idle(7);

      for i in ((0) + 1..=7).rev() {
         scene.idle(2);
         let mut state = i - 1;
         if (i > 4) {
            scene.world().modify_block_entity_nbt(leverSelection.clone(), move |nbt| put_int(nbt, "State", state));
            scene.effects().indicate_redstone(wireLocations[state as usize]);
         }

         scene.world().modify_block(wireLocations[i as usize], move |s| s.set("power", (if state > 2 { 0 } else { 3 - state }).to_string()), false);
      }

      scene.world().modify_block(wireLocations[0 as usize], move |s| s.set("power", (4).to_string()), false);
      scene.idle(20);
      scene.overlay().show_text(60).attach_key_frame().text("Right-click while Sneaking to decrease the power output again").place_near_target().point_at(leverVec);
      scene.idle(70);
      scene.overlay().show_controls(leverVec, Pointing::Down, 40).right_click();
      scene.idle(7);

      for i in 0..15 {
         scene.idle(2);
         let mut state = i + 1;
         if (i >= 4) {
            scene.world().modify_block_entity_nbt(leverSelection.clone(), move |nbt| put_int(nbt, "State", state));
            scene.effects().indicate_redstone(wireLocations[i as usize]);
         }

         scene.world().modify_block(wireLocations[i as usize], move |s| s.set("power", (16 - state).to_string()), false);
      }

      scene.world().toggle_redstone_power(lamp.clone());
      scene.effects().indicate_redstone(leverPos);
      scene.effects().indicate_redstone(util.at(4, 1, 1));
      scene.idle(20);
}

pub fn nixie_tube(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("nixie_tube", "Using Nixie Tubes");
      scene.configure_base_plate(0, 0, 5);
      scene.world().show_section(util.layer(0).add(util.from_to(2, 1, 1, 2, 1, 2)), Dir::Up);
      scene.idle(10);
      scene.world().show_section(util.position(2, 1, 3), Dir::Down);
      scene.idle(20);
      let mut tubes = util.from_to(3, 1, 3, 1, 1, 3);
      scene.effects().indicate_redstone(util.at(2, 1, 1));
      scene.world().modify_block_entity_nbt(util.position(2, 1, 1), move |nbt| put_int(nbt, "State", 11));
      scene.world().modify_block(util.at(2, 1, 2), move |s| *s = s.clone().with("power", 11), false);
      scene.world().modify_block_entity_nbt(tubes.clone(), move |nbt| put_int(nbt, "RedstoneStrength", 11));
      scene.idle(20);
      let mut centerTube = util.center_of_xyz(2, 1, 3);
      scene.overlay()
         .show_text(60)
         .attach_key_frame()
         .text("When powered by Redstone, Nixie Tubes will display the signal strength")
         .place_near_target()
         .point_at(util.block_surface(util.at(2, 1, 3), Dir::West));
      scene.idle(70);
      scene.world().hide_section(util.position(2, 1, 3), Dir::Up);
      scene.idle(5);
      scene.world().hide_section(util.from_to(2, 1, 1, 2, 1, 2), Dir::North);
      scene.idle(10);
      scene.world().modify_block_entity_nbt(tubes.clone(), move |nbt| put_int(nbt, "RedstoneStrength", 0));
      scene.world().show_section(tubes.clone(), Dir::Down);
      scene.idle(20);
      let mut clipboard = item("create:clipboard");
      // Create shows a written clipboard (`ClipboardContent` type WRITTEN); here a plain one.
      scene.overlay().show_controls(vadd(centerTube, [1.0, 0.35, 0.0]), Pointing::Down, 40).right_click().with_item(clipboard.clone());
      scene.idle(7);

      for i in 0..3 {
         let mut index = i;
         // `Component.literal("CREATE")`, saved as its text.
         scene.world().modify_block_entity_nbt(util.position(3 - i, 1, 3), move |nbt| {
            nbt.remove(&"RedstoneStrength".into());
            nbt.insert("RawCustomText".into(), mod_api::Tag::String("CREATE".into()));
            nbt.insert("CustomText".into(), mod_api::Tag::String("CREATE".into()));
            put_int(nbt, "CustomTextIndex", index);
         });
      }

      scene.idle(10);
      scene.world().show_section(util.position(4, 1, 3), Dir::Down);
      scene.idle(10);
      scene.special().create_birb(util.top_of(util.at(0, 0, 3)), ParrotPose::Dance);
      scene.idle(20);
      scene.overlay()
         .show_text(80)
         .attach_key_frame()
         .place_near_target()
         .text("Using written Clipboards, custom text can be displayed")
         .point_at(vadd(util.top_of(util.at(3, 1, 3)), [-0.75, -0.05, 0.0]));
      scene.idle(90);
      scene.overlay()
         .show_controls(util.block_surface(util.at(3, 1, 3), Dir::Up), Pointing::Down, 30)
         .with_item(item("minecraft:blue_dye"));
      scene.idle(7);
      scene.world()
         .set_blocks(
            util.from_to(1, 1, 3, 3, 1, 3),
            State::new("create:blue_nixie_tube").with("facing", "west"),
            false
         );
      // The new blocks lose their block entity data here; Create's dye keeps the text.
      for i in 0..3 {
         let mut index = i;
         scene.world().modify_block_entity_nbt(util.position(3 - i, 1, 3), move |nbt| {
            nbt.insert("RawCustomText".into(), mod_api::Tag::String("CREATE".into()));
            nbt.insert("CustomText".into(), mod_api::Tag::String("CREATE".into()));
            put_int(nbt, "CustomTextIndex", index);
         });
      }
      scene.idle(10);
      scene.overlay()
         .show_text(80)
         .colored(Palette::Blue)
         .text("Right-Click with Dye to change their display colour")
         .attach_key_frame()
         .point_at(vadd(util.top_of(util.at(3, 1, 3)), [-0.75, -0.05, 0.0]))
         .place_near_target();
      scene.idle(60);
}

pub fn redstone_link(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("redstone_link", "Using Redstone Links");
      scene.configure_base_plate(0, 0, 5);
      scene.world().show_section(util.layer(0).add(util.from_to(3, 1, 1, 2, 1, 1)), Dir::Up);
      scene.idle(5);
      scene.world().show_section(util.from_to(4, 1, 3, 0, 2, 3), Dir::Down);
      scene.idle(10);
      let mut redstone = util.from_to(3, 1, 1, 1, 1, 1);
      let mut leverPos = util.at(3, 1, 1);
      let mut link1Pos = util.at(1, 1, 1);
      let mut link2Pos = util.at(1, 2, 2);
      let mut link3Pos = util.at(3, 2, 2);
      let mut link1Select = util.position_at(link1Pos);
      let mut link2Select = util.position_at(link2Pos);
      let mut link3Select = util.position_at(link3Pos);
      let mut link1Vec = vadd(util.block_surface(link1Pos, Dir::Down), [0.0, 0.1875, 0.0]);
      let mut link2Vec = vadd(util.block_surface(link2Pos, Dir::South), [0.0, 0.0, -0.1875]);
      let mut link3Vec = vadd(util.block_surface(link3Pos, Dir::South), [0.0, 0.0, -0.1875]);
      scene.world().show_section(link1Select.clone(), Dir::Down);
      scene.idle(5);
      scene.world().show_section(link2Select.clone(), Dir::Down);
      scene.idle(5);
      scene.world().show_section(link3Select.clone(), Dir::Down);
      scene.idle(10);
      scene.overlay().show_text(50).attach_key_frame().text("Redstone Links can transmit redstone signals wirelessly").place_near_target().point_at(link1Vec);
      scene.idle(60);
      scene.overlay().show_controls(link2Vec, Pointing::Up, 40).right_click().while_sneaking();
      scene.idle(7);
      scene.world().cycle_block_property(link2Pos, "receiver");
      scene.idle(10);
      scene.overlay().show_text(50).text("Right-click while Sneaking to toggle receive mode").place_near_target().point_at(link2Vec);
      scene.idle(60);
      scene.overlay().show_controls(link3Vec, Pointing::Up, 40).right_click().with_item(item("create:wrench"));
      scene.idle(7);
      scene.world().cycle_block_property(link3Pos, "receiver");
      scene.idle(10);
      scene.overlay().show_text(50).text("A simple Right-click with a Wrench can do the same").place_near_target().point_at(link3Vec);
      scene.idle(70);
      scene.add_keyframe();
      scene.idle(10);
      scene.world().toggle_redstone_power(redstone.clone());
      scene.effects().indicate_redstone(leverPos);
      scene.idle(5);
      scene.world().toggle_redstone_power(util.from_to(3, 2, 3, 1, 2, 2));
      scene.effects().indicate_redstone(link2Pos);
      scene.effects().indicate_redstone(link3Pos);
      scene.idle(10);
      scene.overlay()
         .show_text(70)
         .colored(Palette::Green)
         .text("Receivers emit the redstone power of transmitters within 256 blocks")
         .place_near_target()
         .point_at(link2Vec);
      scene.idle(80);
      scene.world().toggle_redstone_power(redstone.clone());
      scene.idle(5);
      scene.world().toggle_redstone_power(util.from_to(3, 2, 3, 1, 2, 2));
      scene.idle(20);
      let mut frontSlot = vadd(link1Vec, [0.0, 0.025, -0.15]);
      let mut backSlot = vadd(link1Vec, [0.0, 0.025, 0.15]);
      let mut top2Slot = vadd(link2Vec, [0.0, 0.15, 0.0]);
      let mut bottom2Slot = vadd(link2Vec, [0.0, -0.2, 0.0]);
      let mut top3Slot = vadd(link3Vec, [0.0, 0.15, 0.0]);
      let mut bottom3Slot = vadd(link3Vec, [0.0, -0.2, 0.0]);
      scene.add_keyframe();
      scene.idle(10);
      scene.overlay().show_filter_slot_input_side(frontSlot, Dir::Up, 100);
      scene.overlay().show_filter_slot_input_side(backSlot, Dir::Up, 100);
      scene.idle(10);
      scene.overlay().show_text(50).text("Placing items in the two slots can specify a Frequency").place_near_target().point_at(backSlot);
      scene.idle(60);
      let mut iron = item("minecraft:iron_ingot");
      let mut gold = item("minecraft:gold_ingot");
      let mut sapling = item("minecraft:oak_sapling");
      scene.overlay().show_controls(frontSlot, Pointing::Up, 30).with_item(iron.clone());
      scene.idle(7);
      scene.overlay().show_controls(backSlot, Pointing::Down, 30).with_item(sapling.clone());
      scene.world().set_be_stack(link1Select.clone(), "FrequencyLast", Some(iron.clone()));
      scene.idle(7);
      scene.world().set_be_stack(link1Select.clone(), "FrequencyFirst", Some(sapling.clone()));
      scene.idle(20);
      scene.overlay().show_controls(bottom2Slot, Pointing::Up, 30).with_item(iron.clone());
      scene.idle(7);
      scene.overlay().show_controls(top2Slot, Pointing::Down, 30).with_item(sapling.clone());
      scene.world().set_be_stack(link2Select.clone(), "FrequencyLast", Some(iron.clone()));
      scene.idle(7);
      scene.world().set_be_stack(link2Select.clone(), "FrequencyFirst", Some(sapling.clone()));
      scene.idle(20);
      scene.overlay().show_controls(bottom3Slot, Pointing::Up, 30).with_item(gold.clone());
      scene.idle(7);
      scene.overlay().show_controls(top3Slot, Pointing::Down, 30).with_item(sapling.clone());
      scene.world().set_be_stack(link3Select.clone(), "FrequencyLast", Some(gold.clone()));
      scene.idle(7);
      scene.world().set_be_stack(link3Select.clone(), "FrequencyFirst", Some(sapling.clone()));
      scene.idle(20);
      scene.world().toggle_redstone_power(redstone.clone());
      scene.effects().indicate_redstone(leverPos);
      scene.idle(2);
      scene.world().toggle_redstone_power(util.from_to(1, 2, 2, 1, 2, 3));
      scene.overlay().show_text(90).attach_key_frame().text("Only the links with matching Frequencies will communicate").place_near_target().point_at(link2Vec);
      scene.idle(30);

      for i in 0..4 {
         if (i % 2 == 1) {
            scene.effects().indicate_redstone(leverPos);
         }

         scene.world().toggle_redstone_power(redstone.clone());
         scene.idle(2);
         scene.world().toggle_redstone_power(util.from_to(1, 2, 2, 1, 2, 3));
         scene.idle(20);
      }
}

pub fn rose_quartz_lamp(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("rose_quartz_lamp", "Rose Quartz Lamps");
      scene.configure_base_plate(0, 0, 7);
      let mut centerLamp = util.at(3, 1, 3);
      let mut input = util.from_to(3, 1, 1, 3, 1, 2);
      let mut button = util.position(3, 1, 1);
      let mut wire = util.position(3, 1, 2);
      let mut output = util.from_to(5, 1, 2, 5, 1, 1);
      let mut comparator = util.from_to(1, 1, 3, 0, 1, 3);
      scene.show_base_plate();
      scene.idle(15);
      let mut rowElement = scene.world().show_independent_section(util.position_at(centerLamp), Dir::Down);
      scene.idle(5);
      scene.world().show_section(input.clone(), Dir::South);
      scene.idle(15);
      scene.world().toggle_redstone_power(input.clone());
      scene.effects().indicate_redstone(util.at(3, 1, 1));
      scene.world().cycle_block_property(centerLamp, "powering");
      scene.idle(15);
      scene.overlay()
         .show_text(70)
         .point_at(util.block_surface(centerLamp, Dir::West))
         .place_near_target()
         .attach_key_frame()
         .text("Rose Quartz Lamps activate on a Redstone signal");
      scene.idle(5);
      scene.world().toggle_redstone_power(button.clone());
      scene.idle(55);
      scene.world().hide_section(input.clone(), Dir::East);
      scene.idle(10);
      let mut outputElement = scene.world().show_independent_section(output.clone(), Dir::East);
      scene.world().move_section(outputElement, util.of(-2.0, 0.0, 0.0), 0);
      scene.idle(10);
      scene.world().toggle_redstone_power(wire.clone());
      scene.world().toggle_redstone_power(output.clone());
      scene.idle(5);
      scene.overlay()
         .show_text(70)
         .point_at(util.block_surface(centerLamp, Dir::West))
         .place_near_target()
         .text("They will continue to emit redstone power afterwards");
      scene.idle(60);
      scene.world().hide_independent_section(outputElement, Dir::North);
      scene.world().show_section_and_merge(util.position_at(offset(centerLamp, Dir::West, 1)), Dir::East, rowElement);
      scene.idle(3);
      scene.world().show_section_and_merge(util.position_at(offset(centerLamp, Dir::East, 1)), Dir::West, rowElement);
      scene.idle(25);
      scene.overlay()
         .show_text(50)
         .point_at(util.block_surface(util.at(2, 1, 3), Dir::West))
         .place_near_target()
         .attach_key_frame()
         .text("When multiple lamps are arranged in a group...");
      scene.idle(40);
      let mut inputElement = scene.world().show_independent_section(input.clone(), Dir::South);
      scene.world().move_section(inputElement, util.of(1.0, 0.0, 0.0), 0);
      scene.idle(15);
      scene.world().toggle_redstone_power(input.clone());
      scene.effects().indicate_redstone(util.at(4, 1, 1));
      scene.world().cycle_block_property(centerLamp, "powering");
      scene.world().cycle_block_property(offset(centerLamp, Dir::East, 1), "powering");
      scene.idle(15);
      scene.overlay()
         .show_text(80)
         .point_at(util.block_surface(util.at(4, 1, 3), Dir::Up))
         .place_near_target()
         .text("...activating a Lamp will focus the signal to it, deactivating all others");
      scene.idle(5);
      scene.world().toggle_redstone_power(button.clone());
      scene.idle(60);
      scene.world().hide_independent_section(inputElement, Dir::North);
      scene.world().move_section(rowElement, util.of(1.0, 0.0, 0.0), 10);
      scene.idle(15);
      scene.world().show_section_and_merge(comparator.clone(), Dir::East, rowElement);
      scene.idle(15);
      scene.world().toggle_redstone_power(comparator.clone());
      scene.world().modify_block_entity_nbt(comparator.clone(), move |nbt| put_int(nbt, "RedstoneStrength", 13));
      scene.idle(25);
      scene.overlay()
         .show_text(80)
         .point_at(util.block_surface(util.at(1, 1, 3), Dir::West))
         .place_near_target()
         .attach_key_frame()
         .text("Comparators output based on the distance to a powered lamp");
      scene.idle(90);
      scene.overlay().show_controls(util.top_of(offset(centerLamp, Dir::East, 2)), Pointing::Down, 20).right_click().with_item(item("create:wrench"));
      scene.idle(6);
      scene.world().cycle_block_property(offset(centerLamp, Dir::East, 1), "powering");
      scene.world().toggle_redstone_power(comparator.clone());
      scene.world().modify_block_entity_nbt(comparator.clone(), move |nbt| put_int(nbt, "RedstoneStrength", 0));
      scene.idle(20);
      scene.overlay().show_controls(util.top_of(centerLamp), Pointing::Down, 20).right_click().with_item(item("create:wrench"));
      scene.idle(6);
      scene.world().cycle_block_property(offset(centerLamp, Dir::West, 1), "powering");
      scene.world().toggle_redstone_power(comparator.clone());
      scene.world().modify_block_entity_nbt(comparator.clone(), move |nbt| put_int(nbt, "RedstoneStrength", 15));
      scene.idle(20);
      scene.overlay()
         .show_text(80)
         .point_at(util.block_surface(util.at(3, 1, 3), Dir::Up))
         .place_near_target()
         .attach_key_frame()
         .text("The Lamps can also be toggled manually using a Wrench");
      scene.idle(50);
}

pub fn pulse_timer(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("pulse_timer", "Redstone output of the Pulse Timer");
      scene.configure_base_plate(0, 0, 5);
      scene.world().show_section(util.layer(0), Dir::Up);
      let mut circuitPos = util.at(2, 1, 2);
      let mut leverPos = util.at(4, 1, 2);
      let mut circuitTop = vadd(util.block_surface(circuitPos, Dir::Down), [0.0, 0.1875, 0.0]);
      scene.world().modify_block_entity_nbt(util.position_at(circuitPos), move |nbt| put_int(nbt, "ScrollValue", 30));
      scene.world().show_section(util.from_to(1, 1, 2, 0, 1, 2), Dir::Up);
      scene.idle(10);
      scene.world().show_section(util.position_at(circuitPos), Dir::Down);
      scene.idle(8);

      for i in 0..1 {
         scene.idle(12);
         scene.world().cycle_block_property(circuitPos, "powering");
         scene.world().toggle_redstone_power(util.from_to(1, 1, 2, 0, 1, 2));
         scene.idle(2);
         scene.world().cycle_block_property(circuitPos, "powering");
         scene.world().toggle_redstone_power(util.position(1, 1, 2));
         scene.idle(1);
         scene.world().toggle_redstone_power(util.position(0, 1, 2));
         scene.idle(15);
      }

      scene.overlay().show_text(60).text("Pulse Timers repeatedly emit short pulses").attach_key_frame().place_near_target().point_at(circuitTop);
      scene.idle(13);

      for i in 0..3 {
         scene.world().cycle_block_property(circuitPos, "powering");
         scene.world().toggle_redstone_power(util.from_to(1, 1, 2, 0, 1, 2));
         scene.idle(2);
         scene.world().cycle_block_property(circuitPos, "powering");
         scene.world().toggle_redstone_power(util.position(1, 1, 2));
         scene.idle(1);
         scene.world().toggle_redstone_power(util.position(0, 1, 2));
         scene.idle(27);
      }

      scene.overlay().show_repeater_scroll_input(circuitPos, 60);
      scene.overlay().show_controls(circuitTop, Pointing::Down, 60).right_click();
      scene.idle(10);
      scene.overlay().show_text(60).text("Using the value panel, the time interval can be configured").attach_key_frame().place_near_target().point_at(circuitTop);
      scene.world().modify_block_entity_nbt(util.position_at(circuitPos), move |nbt| put_int(nbt, "ScrollValue", 100));
      scene.idle(70);
      scene.world().show_section(util.from_to(3, 1, 2, 4, 1, 2), Dir::West);
      scene.idle(20);
      scene.world().cycle_block_property(circuitPos, "powering");
      scene.world().toggle_redstone_power(util.from_to(1, 1, 2, 0, 1, 2));
      scene.idle(2);
      scene.world().cycle_block_property(circuitPos, "powering");
      scene.world().toggle_redstone_power(util.position(1, 1, 2));
      scene.idle(1);
      scene.world().toggle_redstone_power(util.position(0, 1, 2));
      scene.idle(10);
      scene.effects().indicate_redstone(leverPos);
      scene.world().toggle_redstone_power(util.from_to(4, 1, 2, 2, 1, 2));
      scene.idle(30);
      scene.overlay()
         .show_text(60)
         .text("Powering the input side will pause and reset them")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.top_of_xyz(4, 0, 2));
      scene.idle(70);
      scene.world().hide_section(util.from_to(3, 1, 2, 4, 1, 2), Dir::East);
      scene.idle(5);
      scene.world().cycle_block_property(circuitPos, "powered");
      scene.world().hide_section(util.position(0, 1, 2), Dir::West);
      scene.idle(10);
      scene.overlay().show_controls(vadd(circuitTop, [-0.375, 0.0, 0.375]), Pointing::Down, 60).right_click();
      scene.idle(10);
      scene.world().cycle_block_property(circuitPos, "inverted");
      scene.world().toggle_redstone_power(util.position(1, 1, 2));
      scene.overlay()
         .show_text(60)
         .text("Right-click the circuit base to invert the output")
         .attach_key_frame()
         .place_near_target()
         .point_at(vadd(circuitTop, [-0.375, 0.0, 0.375]));
      scene.idle(70);
      let mut link = scene.world().show_independent_section(util.position(0, 1, 4), Dir::East);
      scene.world().move_section(link, util.of(0.0, 0.0, -2.0), 0);
      scene.idle(10);
      scene.world().cycle_block_property(circuitPos, "powering");
      scene.world().toggle_redstone_power(util.from_to(1, 1, 2, 0, 1, 2));
      scene.idle(3);
      scene.world().cycle_block_property(circuitPos, "powering");
      scene.world().toggle_redstone_power(util.position(1, 1, 2));
      scene.idle(1);
      scene.world().toggle_redstone_power(util.position(0, 1, 2));
      scene.idle(10);
      scene.overlay()
         .show_text(80)
         .text("This helps trigger mechanisms that activate only without a redstone signal")
         .place_near_target()
         .point_at(util.center_of_xyz(0, 1, 2));
      scene.idle(86);
      scene.world().cycle_block_property(circuitPos, "powering");
      scene.world().toggle_redstone_power(util.from_to(1, 1, 2, 0, 1, 2));
      scene.idle(3);
      scene.world().cycle_block_property(circuitPos, "powering");
      scene.world().toggle_redstone_power(util.position(1, 1, 2));
      scene.idle(1);
      scene.world().toggle_redstone_power(util.position(0, 1, 2));
      scene.idle(10);
      scene.mark_as_finished();
      scene.idle(86);
      scene.world().cycle_block_property(circuitPos, "powering");
      scene.world().toggle_redstone_power(util.from_to(1, 1, 2, 0, 1, 2));
      scene.idle(3);
      scene.world().cycle_block_property(circuitPos, "powering");
      scene.world().toggle_redstone_power(util.position(1, 1, 2));
      scene.idle(1);
      scene.world().toggle_redstone_power(util.position(0, 1, 2));
}


pub fn register(r: &mut Registry) {
    r.for_components(&["sticker"]).add_story_board("sticker", sticker, &[CONTRAPTION_ASSEMBLY]);
    r.for_components(&["redstone_contact"]).add_story_board("redstone_contact", contact, &[]);
    r.for_components(&["pulse_extender"]).add_story_board("pulse_extender", pulse_extender, &[]);
    r.for_components(&["pulse_repeater"]).add_story_board("pulse_repeater", pulse_repeater, &[]);
    r.for_components(&["powered_latch"]).add_story_board("powered_latch", powered_latch, &[]);
    r.for_components(&["powered_toggle_latch"]).add_story_board("powered_toggle_latch", powered_toggle_latch, &[]);
    r.for_components(&["analog_lever"]).add_story_board("analog_lever", analog_lever, &[]);
    r.for_components(&["nixie_tube"]).add_story_board("nixie_tube", nixie_tube, &[]);
    r.for_components(&["redstone_link"]).add_story_board("redstone_link", redstone_link, &[]);
    // `RedstoneScenes2`.
    r.for_components(&["rose_quartz_lamp"]).add_story_board("rose_quartz_lamp", rose_quartz_lamp, &[]);
    r.for_components(&["pulse_timer"]).add_story_board("pulse_timer", pulse_timer, &[]);
}
