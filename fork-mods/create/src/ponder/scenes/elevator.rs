//! Create's `ElevatorScenes` (P4b), transliterated (see `status/p3.md`).
#![allow(non_snake_case, unused_mut, unused_variables, unused_imports, clippy::all)]

use crate::ponder::prelude::*;
use crate::ponder::builder::{flip_dir, fluid_particle, jitter, pipe_axis_state, simple_particle};

pub fn elevator(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("elevator_pulley", "Using the Elevator Pulley");
      scene.configure_base_plate(1, 0, 5);
      scene.scale_scene_view(0.85);
      scene.remove_shadow();
      scene.set_scene_offset_y(-1.5);
      let mut topFloor = util.from_to(5, 12, 0, 1, 12, 4);
      let mut midFloor = util.from_to(5, 6, 0, 1, 6, 4);
      let mut botFloor = util.from_to(5, 0, 0, 1, 0, 4);
      let mut topCutout = util.from_to(4, 12, 3, 2, 12, 1);
      let mut midCutout = util.from_to(4, 6, 3, 2, 6, 1);
      let mut botCutout = util.from_to(4, 0, 3, 2, 0, 1);
      let mut topContact = util.at(1, 13, 2);
      let mut midContact = util.at(1, 7, 2);
      let mut botContact = util.at(1, 1, 2);
      let mut outputRedstone = util.from_to(0, 0, 2, 0, 1, 2);
      let mut topInput = util.from_to(1, 13, 0, 1, 13, 1);
      let mut midInput = util.from_to(1, 7, 0, 1, 7, 1);
      let mut botInput = util.from_to(1, 1, 0, 1, 1, 1);
      let mut pole = util.from_to(6, 0, 3, 6, 17, 3).add(util.position(5, 17, 3));
      let mut cog = util.from_to(5, 18, 2, 4, 18, 2);
      let mut nixiePos = util.at(4, 13, 0);
      let mut linkPos = util.at(1, 14, 2);
      let mut doorPos = util.at(3, 14, 1);
      let mut controls = util.position(4, 14, 2);
      let mut pulleyPos = util.at(3, 18, 2);
      let mut camLink = scene.world().show_independent_section(topFloor.clone(), Dir::Up);
      scene.world().move_section(camLink, util.of(0.0, -12.0, 0.0), 0);
      scene.world().set_kinetic_speed(util.position_at(pulleyPos), 0.0);
      scene.idle(5);
      let mut pulleyLink = scene.world().show_independent_section(util.position_at(pulleyPos), Dir::Down);
      scene.world().move_section(pulleyLink, util.of(0.0, -16.0, 0.0), 0);
      scene.idle(15);
      scene.overlay()
         .show_text(60)
         .place_near_target()
         .point_at(util.block_surface(util.at(3, 2, 2), Dir::West))
         .text("Elevator Pulleys can move structures vertically between marked locations");
      scene.idle(60);
      scene.world().move_section(pulleyLink, util.of(0.0, 4.0, 0.0), 20);
      scene.world().set_blocks(topCutout.clone(), State::new("minecraft:air"), false);
      scene.idle(5);
      let mut elevatorLink = scene.world().show_independent_section(util.from_to(4, 13, 3, 2, 13, 1), Dir::Down);
      scene.world().move_section(elevatorLink, util.of(0.0, -13.0, 0.0), 0);
      scene.idle(10);
      scene.world().show_section_and_merge(util.from_to(4, 14, 1, 4, 16, 1), Dir::Down, elevatorLink);
      scene.idle(2);
      scene.world().show_section_and_merge(util.from_to(2, 14, 1, 2, 16, 1), Dir::Down, elevatorLink);
      scene.idle(2);
      scene.world().show_section_and_merge(util.from_to(4, 14, 3, 4, 16, 3), Dir::Down, elevatorLink);
      scene.idle(2);
      scene.world().show_section_and_merge(util.from_to(2, 14, 3, 2, 16, 3), Dir::Down, elevatorLink);
      scene.idle(10);
      scene.world().show_section_and_merge(util.from_to(4, 17, 1, 2, 17, 3), Dir::Down, elevatorLink);
      scene.overlay()
         .show_text(40)
         .place_near_target()
         .attach_key_frame()
         .point_at(util.block_surface(util.at(2, 2, 1), Dir::Up))
         .text("Start by constructing a cabin");
      scene.idle(30);
      scene.world().show_section_and_merge(util.position(2, 14, 2), Dir::West, elevatorLink);
      scene.idle(2);
      scene.world().show_section_and_merge(util.position(1, 13, 2), Dir::East, camLink);
      scene.idle(15);
      scene.world().toggle_redstone_power(util.from_to(2, 14, 2, 1, 13, 2));
      scene.idle(15);
      scene.overlay()
         .show_text(60)
         .place_near_target()
         .point_at(util.block_surface(util.at(1, 2, 1), Dir::Up))
         .text("Place a pair of Redstone Contacts facing each other...");
      scene.idle(55);
      let mut glue1 = Aabb::of(util.at(3, 4, 2));
      let mut glue2 = glue1.inflate(1.0, 0.0, 1.0).expand_towards(0.0, -4.0, 0.0);
      scene.overlay().show_controls(util.center_of_xyz(4, 3, 1), Pointing::Right, 60).with_item(item("create:super_glue"));
      scene.idle(7);
      scene.overlay().chase_bounding_box_outline(Palette::Green, glue1, glue1, 5);
      scene.idle(1);
      scene.overlay().chase_bounding_box_outline(Palette::Green, glue1, glue2, 90);
      scene.idle(10);
      scene.overlay()
         .show_outline_with_text(util.position(2, 1, 2), 80)
         .place_near_target()
         .colored(Palette::Green)
         .point_at(util.block_surface(util.at(1, 2, 1), Dir::Up))
         .text("...and glue one of them to your moving structure");
      scene.idle(70);
      scene.world().show_section_and_merge(controls.clone(), Dir::Down, elevatorLink);
      scene.idle(15);
      scene.effects().super_glue(util.at(4, 1, 2), Dir::Down, true);
      scene.overlay()
         .show_text(80)
         .place_near_target()
         .attach_key_frame()
         .point_at(util.block_surface(util.at(4, 1, 2), Dir::Up))
         .text("Contraption Controls can be attached to make floor selection easier");
      scene.idle(70);
      scene.world().show_section_and_merge(cog.clone(), Dir::Down, camLink);
      scene.world().show_section_and_merge(pole.clone(), Dir::Up, camLink);
      scene.idle(10);
      scene.world().set_kinetic_speed(util.position_at(pulleyPos), 64.0);
      scene.idle(5);
      scene.overlay()
         .show_text(60)
         .place_near_target()
         .point_at(util.block_surface(util.at(3, 6, 2), Dir::West))
         .text("Ensure that the pulley is supplied with Rotational Power");
      scene.idle(75);
      scene.overlay().show_controls(util.block_surface(util.at(3, 6, 2), Dir::North), Pointing::Right, 60).right_click();
      scene.idle(7);
      scene.effects().indicate_success(util.at(3, 6, 2));
      scene.world().toggle_redstone_power(util.position(1, 13, 2));
      scene.world()
         .set_block(
            topContact,
            (State::new("create:elevator_contact").with("facing", "east"))
               .with("powering", true),
            false
         );
      scene.world().move_pulley(pulleyPos, 1.0, 0);
      scene.overlay()
         .show_text(50)
         .place_near_target()
         .attach_key_frame()
         .point_at(util.block_surface(util.at(3, 6, 2), Dir::West))
         .text("Right-Clicking the pulley assembles the elevator");
      scene.idle(60);
      scene.overlay()
         .show_text(70)
         .place_near_target()
         .point_at(util.block_surface(util.at(1, 1, 2), Dir::Up))
         .text("The stationary contact now turns into an Elevator Contact");
      scene.idle(80);
      scene.overlay().show_controls(util.block_surface(util.at(1, 1, 2), Dir::Up), Pointing::Down, 60).right_click();
      scene.idle(7);
      scene.overlay()
         .show_outline_with_text(util.position(1, 1, 2), 60)
         .place_near_target()
         .colored(Palette::Blue)
         .point_at(util.block_surface(util.at(1, 1, 2), Dir::Up))
         .text("Elevator Contacts represent a 'floor' and can be configured");
      scene.idle(75);
      scene.world().move_section(elevatorLink, util.of(0.0, 7.0, 0.0), 15);
      scene.world().move_section(camLink, util.of(0.0, 7.0, 0.0), 15);
      scene.world().move_section(pulleyLink, util.of(0.0, 7.0, 0.0), 15);
      scene.add_lazy_keyframe();
      scene.world().set_blocks(midCutout.clone(), State::new("minecraft:air"), false);
      scene.idle(15);
      scene.world().show_section_and_merge(midFloor.clone(), Dir::East, camLink);
      scene.idle(5);
      scene.world().show_section_and_merge(util.position_at(midContact), Dir::Down, camLink);
      scene.idle(10);
      scene.effects().indicate_success(util.at(1, 2, 2));
      scene.world().set_block(midContact, State::new("create:elevator_contact").with("facing", "east"), false);
      scene.idle(15);
      let mut bb = Aabb::of(util.at(1, 8, 2));
      scene.overlay().chase_bounding_box_outline(Palette::White, bb, bb, 5);
      scene.idle(1);
      scene.overlay().chase_bounding_box_outline(Palette::White, bb, bb.expand_towards(0.0, -6.0, 0.0), 90);
      scene.idle(10);
      scene.overlay()
         .show_text(60)
         .place_near_target()
         .point_at(util.block_surface(util.at(1, 2, 2), Dir::Up))
         .text("Any redstone contact sharing this column will be converted");
      scene.idle(50);
      scene.world().show_section_and_merge(midInput.clone(), Dir::South, camLink);
      scene.idle(15);
      scene.world().toggle_redstone_power(midInput.clone());
      scene.effects().indicate_redstone(util.at(1, 2, 0));
      scene.world().cycle_block_property(midContact, "calling");
      scene.world().cycle_block_property(topContact, "powering");
      scene.world().move_section(elevatorLink, util.of(0.0, -6.0, 0.0), 60);
      scene.world().move_pulley(pulleyPos, 6.0, 60);
      scene.idle(20);
      scene.world().toggle_redstone_power(midInput.clone());
      scene.idle(10);
      scene.overlay()
         .show_text(60)
         .place_near_target()
         .point_at(util.block_surface(util.at(1, 1, 0), Dir::Up))
         .text("Supply a redstone pulse to call the elevator to the contact");
      scene.idle(30);
      scene.world().cycle_block_property(midContact, "calling");
      scene.world().cycle_block_property(midContact, "powering");
      scene.world().toggle_redstone_power(util.position(1, 7, 1));
      scene.idle(40);
      scene.overlay()
         .show_text(70)
         .place_near_target()
         .point_at(util.center_of(util.at(2, 3, 3)))
         .text("The movement speed depends on the rotation input on the pulley");
      scene.idle(80);
      scene.add_lazy_keyframe();
      scene.idle(10);
      scene.overlay().show_controls(util.block_surface(util.at(4, 2, 2), Dir::Up), Pointing::Down, 60).scroll();
      scene.idle(15);
      scene.overlay()
         .show_text(90)
         .place_near_target()
         .point_at(util.block_surface(util.at(4, 2, 2), Dir::Up))
         .text("Scroll and click on the controls block to choose a floor while on-board");
      scene.idle(85);
      scene.overlay().show_controls(util.block_surface(util.at(4, 2, 2), Dir::Up), Pointing::Down, 10).right_click();
      scene.idle(7);
      scene.world().cycle_block_property(midContact, "powering");
      scene.world().cycle_block_property(topContact, "calling");
      scene.world().toggle_redstone_power(util.position(1, 7, 1));
      scene.world().move_section(camLink, util.of(0.0, -7.0, 0.0), 60);
      scene.world().move_section(pulleyLink, util.of(0.0, -7.0, 0.0), 60);
      scene.world().move_section(elevatorLink, util.of(0.0, -1.0, 0.0), 60);
      scene.world().move_pulley(pulleyPos, -6.0, 60);
      scene.idle(60);
      scene.world().cycle_block_property(topContact, "powering");
      scene.world().cycle_block_property(topContact, "calling");
      scene.idle(15);
      scene.overlay().show_controls(util.block_surface(util.at(3, 6, 2), Dir::North), Pointing::Right, 60).right_click();
      scene.idle(7);
      scene.effects().indicate_success(util.at(3, 6, 2));
      scene.world().move_pulley(pulleyPos, -1.0, 0);
      scene.overlay()
         .show_text(80)
         .place_near_target()
         .attach_key_frame()
         .point_at(util.block_surface(util.at(3, 6, 2), Dir::West))
         .text("Right-Clicking the assembled pulley will turn the cabin back into blocks");
      scene.idle(90);
      scene.world().show_section_and_merge(util.from_to(doorPos, offset(doorPos, Dir::Up, 1)), Dir::Down, elevatorLink);
      scene.idle(20);
      scene.overlay().show_controls(util.block_surface(util.at(3, 6, 2), Dir::North), Pointing::Right, 60).right_click();
      scene.idle(7);
      scene.effects().indicate_success(util.at(3, 6, 2));
      scene.world().move_pulley(pulleyPos, 1.0, 0);
      scene.world().cycle_block_property(doorPos, "open");
      scene.world().cycle_block_property(doorPos, "visible");
      scene.world().cycle_block_property(offset(doorPos, Dir::Up, 1), "visible");
      scene.overlay()
         .show_text(80)
         .place_near_target()
         .attach_key_frame()
         .point_at(util.block_surface(util.at(3, 1, 1), Dir::North))
         .text("Sliding doors attached to the cabin will open and close automatically");
      scene.idle(90);
      scene.world().move_section(elevatorLink, util.of(0.0, 13.0, 0.0), 15);
      scene.world().move_section(camLink, util.of(0.0, 13.0, 0.0), 15);
      scene.world().move_section(pulleyLink, util.of(0.0, 13.0, 0.0), 15);
      scene.world().set_blocks(botCutout.clone(), State::new("minecraft:air"), false);
      scene.idle(15);
      scene.world().show_section_and_merge(botFloor.clone(), Dir::East, camLink);
      scene.idle(5);
      scene.world().show_section_and_merge(util.position_at(botContact), Dir::Down, camLink);
      scene.idle(10);
      scene.effects().indicate_success(util.at(1, 2, 2));
      scene.world().set_block(botContact, State::new("create:elevator_contact").with("facing", "east"), false);
      scene.idle(5);
      scene.world().show_section_and_merge(botInput.clone(), Dir::South, camLink);
      scene.idle(15);
      scene.world().toggle_redstone_power(botInput.clone());
      scene.effects().indicate_redstone(util.at(1, 2, 0));
      scene.world().cycle_block_property(botContact, "calling");
      scene.world().cycle_block_property(topContact, "powering");
      scene.world().move_section(elevatorLink, util.of(0.0, -12.0, 0.0), 50);
      scene.world().move_pulley(pulleyPos, 12.0, 50);
      scene.world().cycle_block_property(doorPos, "open");
      scene.world().cycle_block_property(doorPos, "visible");
      scene.world().cycle_block_property(offset(doorPos, Dir::Up, 1), "visible");
      scene.idle(20);
      scene.world().toggle_redstone_power(botInput.clone());
      scene.world().show_section_and_merge(outputRedstone.clone(), Dir::East, camLink);
      scene.idle(30);
      scene.world().cycle_block_property(botContact, "calling");
      scene.world().cycle_block_property(botContact, "powering");
      scene.world().toggle_redstone_power(util.position(1, 1, 1));
      scene.world().toggle_redstone_power(outputRedstone.clone());
      scene.world().cycle_block_property(doorPos, "open");
      scene.world().cycle_block_property(doorPos, "visible");
      scene.world().cycle_block_property(offset(doorPos, Dir::Up, 1), "visible");
      scene.idle(15);
      scene.overlay()
         .show_text(80)
         .place_near_target()
         .attach_key_frame()
         .point_at(util.top_of_xyz(0, 1, 2))
         .text("Elevator Contacts emit a signal while the cabin is on their floor");
      scene.idle(90);
      scene.overlay()
         .show_text(80)
         .place_near_target()
         .point_at(util.top_of_xyz(0, 1, 2))
         .text("This can be useful to trigger doors or special effects upon arrival");
      scene.idle(90);
      scene.world()
         .set_block(nixiePos, AllBlocks.NIXIE_TUBES.get(DyeColor.GREEN).get_default_state().with("facing", "west"), false);
      scene.world().move_section(camLink, util.of(0.0, -13.0, 0.0), 20);
      scene.world().move_section(pulleyLink, util.of(0.0, -13.0, 0.0), 20);
      scene.world().move_section(elevatorLink, util.of(0.0, -13.0, 0.0), 20);
      scene.idle(30);
      scene.world().show_section_and_merge(util.position_at(nixiePos), Dir::Down, camLink);
      scene.idle(15);
      scene.overlay()
         .show_controls(util.block_surface(util.at(4, 1, 0), Dir::Up), Pointing::Down, 15)
         .right_click()
         .with_item(item("create:display_link"));
      scene.world().toggle_redstone_power(util.position(1, 14, 2));
      scene.idle(15);
      scene.world().show_section_and_merge(util.position_at(linkPos), Dir::Down, camLink);
      scene.world().flash_display_link(linkPos);
      scene.world().modify_block_entity_nbt(util.position_at(nixiePos), NixieTubeBlockEntity.class, nbt -> {
         let mut component = Component.literal("0.0");
         nbt.put_string("RawCustomText", component.get_string());
         nbt.put_string("CustomText", Serializer.to_json(component, scene.world().get_holder_lookup_provider()));
      });
      scene.overlay()
         .show_text(90)
         .place_near_target()
         .attach_key_frame()
         .point_at(util.center_of_xyz(1, 2, 2))
         .text("Display Links on any of the contacts can show the current floor of the elevator");
      scene.idle(90);
      scene.world().show_section_and_merge(topInput.clone(), Dir::South, camLink);
      scene.idle(15);
      scene.world().toggle_redstone_power(topInput.clone());
      scene.effects().indicate_redstone(util.at(1, 2, 0));
      scene.world().cycle_block_property(topContact, "calling");
      scene.world().cycle_block_property(botContact, "powering");
      scene.world().move_section(elevatorLink, util.of(0.0, 12.0, 0.0), 70);
      scene.world().move_pulley(pulleyPos, -12.0, 70);
      scene.world().cycle_block_property(doorPos, "open");
      scene.world().cycle_block_property(doorPos, "visible");
      scene.world().cycle_block_property(offset(doorPos, Dir::Up, 1), "visible");
      scene.idle(20);
      scene.world().toggle_redstone_power(topInput.clone());
      scene.idle(10);
      scene.world().flash_display_link(linkPos);
      scene.world().modify_block_entity_nbt(util.position_at(nixiePos), NixieTubeBlockEntity.class, nbt -> {
         let mut component = Component.literal("1.0");
         nbt.put_string("RawCustomText", component.get_string());
         nbt.put_string("CustomText", Serializer.to_json(component, scene.world().get_holder_lookup_provider()));
      });
      scene.idle(40);
      scene.world().cycle_block_property(topContact, "calling");
      scene.world().cycle_block_property(topContact, "powering");
      scene.world().toggle_redstone_power(util.position(1, 13, 1));
      scene.world().cycle_block_property(doorPos, "open");
      scene.world().cycle_block_property(doorPos, "visible");
      scene.world().cycle_block_property(offset(doorPos, Dir::Up, 1), "visible");
      scene.world().flash_display_link(linkPos);
      scene.world().modify_block_entity_nbt(util.position_at(nixiePos), NixieTubeBlockEntity.class, nbt -> {
         let mut component = Component.literal("2.0");
         nbt.put_string("RawCustomText", component.get_string());
         nbt.put_string("CustomText", Serializer.to_json(component, scene.world().get_holder_lookup_provider()));
      });
}

pub fn multi_rope(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("elevator_pulley_multi_rope", "Synchronised Pulley Movement");
      scene.configure_base_plate(0, 0, 5);
      scene.set_scene_offset_y(-1.0);
      scene.scale_scene_view(0.95);
      scene.show_base_plate();
      scene.idle(5);
      let mut mainPulley = util.from_to(5, 0, 1, 5, 4, 1).add(util.from_to(4, 4, 1, 3, 4, 1));
      let mut pulley1 = util.at(3, 4, 1);
      let mut pulley2 = util.at(3, 4, 3);
      let mut pulley3 = util.at(1, 4, 3);
      let mut contraption = util.from_to(3, 1, 3, 1, 1, 1);
      let mut planksLink = scene.world().show_independent_section(contraption.clone(), Dir::Down);
      scene.idle(10);
      scene.world().show_section(mainPulley.clone(), Dir::West);
      scene.idle(4);
      scene.world().show_section(util.position_at(pulley2), Dir::Down);
      scene.idle(4);
      scene.world().show_section(util.position_at(pulley3), Dir::Down);
      scene.idle(15);
      scene.world().move_pulley(pulley1, 2.0, 20);
      scene.idle(20);
      scene.overlay().show_text(60).point_at(util.top_of(util.at(3, 1, 1))).place_near_target().text("Whenever a pulley assembles a contraption...");
      scene.idle(70);
      scene.world().move_pulley(pulley2, 2.0, 0);
      scene.world().move_pulley(pulley3, 2.0, 0);
      scene.idle(1);
      scene.world().move_pulley(pulley1, -2.0, 20);
      scene.world().move_pulley(pulley2, -2.0, 20);
      scene.world().move_pulley(pulley3, -2.0, 20);
      scene.world().move_section(planksLink, util.of(0.0, 2.0, 0.0), 20);
      scene.idle(20);
      scene.overlay()
         .show_text(80)
         .point_at(util.block_surface(util.at(1, 4, 3), Dir::West))
         .place_near_target()
         .text("...other pulleys on the same layer will connect to the structure");
      scene.idle(60);
      scene.world().move_pulley(pulley1, 2.0, 20);
      scene.world().move_pulley(pulley2, 2.0, 20);
      scene.world().move_pulley(pulley3, 2.0, 20);
      scene.world().move_section(planksLink, util.of(0.0, -2.0, 0.0), 20);
      scene.idle(20);
      scene.idle(20);
      scene.world().move_pulley(pulley1, -2.0, 20);
      scene.world().move_pulley(pulley2, -2.0, 20);
      scene.world().move_pulley(pulley3, -2.0, 20);
      scene.world().move_section(planksLink, util.of(0.0, 2.0, 0.0), 20);
      scene.idle(20);
      scene.overlay()
         .show_text(80)
         .point_at(util.block_surface(util.at(1, 4, 3), Dir::West))
         .place_near_target()
         .text("They do not require to be powered, the effect is purely cosmetic");
      scene.idle(60);
      scene.world().move_pulley(pulley1, 2.0, 20);
      scene.world().move_pulley(pulley2, 2.0, 20);
      scene.world().move_pulley(pulley3, 2.0, 20);
      scene.world().move_section(planksLink, util.of(0.0, -2.0, 0.0), 20);
      scene.idle(20);
}


pub fn register(r: &mut Registry) {
}
