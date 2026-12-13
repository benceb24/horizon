//! Create's `SteamScenes`, transliterated call for call (see `status/p3.md`, `status/p4a.md`).

#![allow(non_snake_case, unused_mut, unused_variables, unused_assignments, unused_parens, clippy::all)]

use crate::ponder::prelude::*;

pub fn whistle(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("steam_whistle", "Setting up Steam Whistles");
      scene.configure_base_plate(0, 0, 5);
      scene.show_base_plate();
      let mut tank = util.from_to(3, 1, 2, 3, 2, 2);
      let mut boiler = util.from_to(2, 2, 2, 2, 3, 2);
      let mut leverPos = util.at(1, 3, 2);
      let mut lever = util.position_at(leverPos);
      let mut whistleArea = util.from_to(2, 3, 1, 2, 7, 1);
      let mut whistlePos = util.at(2, 3, 1);
      let mut campfire = util.position(2, 1, 2);
      scene.idle(15);
      let mut tankElement = scene.world().show_independent_section(tank.clone(), Dir::Down);
      scene.world().move_section(tankElement, util.of(-1.0, 0.0, 0.0), 0);
      scene.idle(10);
      let mut whistleElement = scene.world().show_independent_section(whistleArea.clone(), Dir::South);
      scene.world().move_section(whistleElement, util.of(0.0, -1.0, 0.0), 0);
      scene.idle(15);
      scene.world().move_section(tankElement, util.of(0.0, -1000.0, 0.0), 0);
      scene.world().hide_independent_section_in_place(tankElement);
      let mut boilerElement = scene.world().show_independent_section_immediately(boiler.clone());
      scene.world().move_section(boilerElement, util.of(0.0, -1.0, 0.0), 0);
      scene.effects().indicate_success(util.at(2, 1, 2));
      scene.idle(25);
      scene.overlay()
         .show_text(70)
         .attach_key_frame()
         .text("Steam Whistles can be placed on a Fluid Tank")
         .point_at(util.block_surface(util.at(2, 2, 2), Dir::North))
         .place_near_target();
      scene.idle(60);
      scene.world().move_section(boilerElement, util.of(0.0, 1.0, 0.0), 15);
      scene.world().move_section(whistleElement, util.of(0.0, 1.0, 0.0), 15);
      scene.idle(10);
      scene.world().show_section(campfire.clone(), Dir::North);
      scene.idle(15);
      scene.overlay()
         .show_text(50)
         .attach_key_frame()
         .text("If the tank receives sufficient heat...")
         .point_at(util.block_surface(util.at(2, 1, 2), Dir::West))
         .place_near_target();
      scene.idle(40);
      scene.world().show_section(lever.clone(), Dir::Down);
      scene.idle(20);
      scene.world().toggle_redstone_power(whistleArea.clone());
      scene.world().toggle_redstone_power(lever.clone());
      scene.effects().indicate_redstone(leverPos);
      scene.idle(10);
      scene.overlay()
         .show_text(70)
         .attach_key_frame()
         .text("...the Whistle will play a note when activated")
         .point_at(util.block_surface(util.at(2, 3, 2), Dir::North))
         .place_near_target();
      scene.idle(10);
      scene.world().toggle_redstone_power(whistleArea.clone());
      scene.world().toggle_redstone_power(lever.clone());
      scene.idle(20);
      scene.world().toggle_redstone_power(whistleArea.clone());
      scene.world().toggle_redstone_power(lever.clone());
      scene.effects().indicate_redstone(leverPos);
      scene.idle(20);
      scene.world().toggle_redstone_power(whistleArea.clone());
      scene.world().toggle_redstone_power(lever.clone());
      scene.idle(40);
      scene.overlay()
         .show_controls(util.block_surface(util.at(2, 3, 1), Dir::East), Pointing::Right, 50)
         .with_item(item("create:steam_whistle"))
         .right_click();
      scene.idle(6);
      let mut extension = State::new("create:steam_whistle_extension");
      scene.world().set_block(offset(whistlePos, Dir::Up, 1), extension.clone(), false);
      scene.idle(20);
      scene.overlay()
         .show_text(70)
         .attach_key_frame()
         .text("Use a Whistle item on the block to lower its pitch")
         .point_at(util.block_surface(util.at(2, 3, 2), Dir::North))
         .place_near_target();
      scene.idle(40);
      scene.overlay()
         .show_controls(util.block_surface(util.at(2, 3, 1), Dir::East), Pointing::Right, 2)
         .with_item(item("create:steam_whistle"))
         .right_click();
      scene.idle(6);
      scene.world().cycle_block_property(offset(whistlePos, Dir::Up, 1), "shape");
      scene.idle(4);
      scene.overlay()
         .show_controls(util.block_surface(util.at(2, 3, 1), Dir::East), Pointing::Right, 2)
         .with_item(item("create:steam_whistle"))
         .right_click();
      scene.idle(6);
      scene.world().set_block(offset(whistlePos, Dir::Up, 2), extension.clone(), false);
      scene.world().cycle_block_property(offset(whistlePos, Dir::Up, 1), "shape");
      scene.idle(4);
      scene.overlay()
         .show_controls(util.block_surface(util.at(2, 3, 1), Dir::East), Pointing::Right, 2)
         .with_item(item("create:steam_whistle"))
         .right_click();
      scene.idle(6);
      scene.world().cycle_block_property(offset(whistlePos, Dir::Up, 2), "shape");
      scene.idle(4);
      scene.overlay()
         .show_controls(util.block_surface(util.at(2, 3, 1), Dir::East), Pointing::Right, 2)
         .with_item(item("create:steam_whistle"))
         .right_click();
      scene.idle(6);
      scene.world().cycle_block_property(offset(whistlePos, Dir::Up, 2), "shape");
      scene.world().set_block(offset(whistlePos, Dir::Up, 3), extension, false);
      scene.idle(20);
      scene.overlay()
         .show_controls(util.block_surface(util.at(2, 3, 1), Dir::East), Pointing::Right, 50)
         .with_item(item("create:wrench"))
         .right_click();
      scene.idle(6);

      for i in 0..4 {
         scene.world().cycle_block_property(offset(whistlePos, Dir::Up, i), "size");
         scene.idle(1);
      }

      scene.idle(20);
      scene.overlay()
         .show_text(70)
         .attach_key_frame()
         .text("Cycle between three different octaves using a Wrench")
         .point_at(util.block_surface(util.at(2, 3, 2), Dir::North))
         .place_near_target();
      scene.idle(40);
      scene.overlay()
         .show_controls(util.block_surface(util.at(2, 3, 1), Dir::East), Pointing::Right, 4)
         .with_item(item("create:wrench"))
         .right_click();
      scene.idle(6);

      for i in 0..4 {
         scene.world().cycle_block_property(offset(whistlePos, Dir::Up, i), "size");
         scene.idle(1);
      }

      scene.idle(20);
      scene.world().toggle_redstone_power(whistleArea.clone());
      scene.world().toggle_redstone_power(lever.clone());
      scene.effects().indicate_redstone(leverPos);
      scene.idle(20);
      scene.world().toggle_redstone_power(whistleArea.clone());
      scene.world().toggle_redstone_power(lever.clone());
      scene.idle(20);
      scene.overlay().show_controls(util.block_surface(util.at(2, 3, 1), Dir::Down), Pointing::Up, 80).with_item(item("create:goggles"));
      scene.idle(6);
      scene.overlay()
         .show_text(70)
         .attach_key_frame()
         .colored(Palette::Blue)
         .text("Engineer's Goggles can help to find out the current pitch of a Whistle")
         .point_at(util.block_surface(util.at(2, 3, 2), Dir::North))
         .place_near_target();
      scene.idle(40);
}

pub fn engine(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("steam_engine", "Setting up Steam Engines");
      scene.configure_base_plate(0, 0, 7);
      scene.set_scene_offset_y(-1.0);
      scene.scale_scene_view(0.9);
      scene.show_base_plate();
      let mut fakeGround = util.from_to(4, 0, 0, 2, 0, 0);
      let mut fakeGroundElement = scene.world().show_independent_section(fakeGround.clone(), Dir::Up);
      scene.world().move_section(fakeGroundElement, util.of(1.0, 0.0, 1.0), 0);
      let mut campfires = util.from_to(4, 1, 4, 5, 1, 3);
      let mut burners = util.from_to(3, 1, 3, 2, 1, 4);
      let mut tank = util.from_to(4, 2, 3, 5, 2, 4);
      let mut boiler1 = util.from_to(5, 4, 2, 4, 4, 1);
      let mut boiler2 = util.from_to(5, 7, 6, 4, 4, 5);
      let mut boiler3 = util.from_to(5, 4, 3, 4, 11, 4);
      let mut engine = util.position(2, 2, 3);
      let mut engine1 = util.from_to(3, 4, 1, 2, 4, 1);
      let mut engine1ShaftPos = util.at(1, 4, 1);
      let mut engine1Shaft = util.position(1, 4, 1);
      let mut pumpCogs = util.from_to(6, 1, 7, 6, 1, 2);
      let mut largeCog = util.position(5, 0, 7);
      let mut pump1 = util.from_to(5, 2, 2, 4, 1, 1);
      let mut pump2 = util.from_to(5, 2, 7, 4, 1, 6);
      let mut pump3 = util.from_to(2, 3, 7, 1, 1, 6);
      scene.world().modify_block(util.at(4, 2, 7), |s| *s = s.clone().with("facing", "south"), false);
      scene.world().modify_block(util.at(1, 2, 7), |s| *s = s.clone().with("facing", "south"), false);
      scene.world().modify_block(util.at(2, 3, 7), |s| *s = s.clone().with("facing", "south"), false);
      scene.idle(15);
      let mut tankElement = scene.world().show_independent_section(tank.clone(), Dir::Down);
      scene.world().move_section(tankElement, util.of(0.0, -1.0, 0.0), 0);
      scene.idle(10);
      let mut engineElement = scene.world().show_independent_section(engine.clone(), Dir::East);
      scene.world().move_section(engineElement, util.of(1.0, -1.0, 0.0), 0);
      scene.idle(15);
      scene.world().move_section(tankElement, util.of(0.0, -1000.0, 0.0), 0);
      scene.world().hide_independent_section_in_place(tankElement);
      let mut boilerElement = scene.world().show_independent_section_immediately(boiler1.clone());
      scene.world().move_section(boilerElement, util.of(0.0, -3.0, 2.0), 0);
      scene.effects().indicate_success(util.at(5, 1, 3));
      scene.effects().indicate_success(util.at(4, 1, 3));
      scene.effects().indicate_success(util.at(5, 1, 4));
      scene.effects().indicate_success(util.at(4, 1, 4));
      scene.idle(25);
      scene.overlay()
         .show_text(50)
         .attach_key_frame()
         .text("Steam Engines can be placed on a Fluid Tank")
         .point_at(util.block_surface(util.at(3, 1, 3), Dir::West))
         .place_near_target();
      scene.idle(60);
      scene.overlay()
         .show_controls(util.block_surface(util.at(3, 1, 3), Dir::Up), Pointing::Down, 60)
         .with_item(item("create:shaft"))
         .right_click();
      scene.idle(10);
      scene.world().set_block(engine1ShaftPos, State::new("create:shaft").with("axis", "z"), false);
      let mut engineShaftElement = scene.world().show_independent_section_in_place(engine1Shaft.clone());
      scene.world().move_section(engineShaftElement, util.of(0.0, -3.0, 2.0), 0);
      scene.idle(5);
      scene.world().move_section(engineElement, util.of(0.0, -1000.0, 0.0), 0);
      scene.world().hide_independent_section_in_place(engineElement);
      engineElement = scene.world().show_independent_section_immediately(engine1.clone());
      scene.world().move_section(engineElement, util.of(0.0, -3.0, 2.0), 0);
      scene.world().set_block(engine1ShaftPos, State::new("create:powered_shaft").with("axis", "z"), false);
      scene.effects().indicate_success(util.at(1, 1, 3));
      scene.idle(40);
      scene.overlay()
         .show_text(80)
         .attach_key_frame()
         .colored(Palette::Blue)
         .text("Clicking the engine with a Shaft creates the Kinetic Output")
         .point_at(util.center_of(util.at(1, 1, 3)))
         .place_near_target();
      scene.idle(90);
      scene.world().multiply_kinetic_speed(largeCog.clone(), -1.0);
      scene.world().multiply_kinetic_speed(pumpCogs.clone(), -1.0);
      scene.world().multiply_kinetic_speed(pump1.clone(), -1.0);
      scene.world().multiply_kinetic_speed(pump2.clone(), -1.0);
      scene.world().move_section(boilerElement, util.of(0.0, 1.0, 0.0), 15);
      scene.world().move_section(engineElement, util.of(0.0, 1.0, 0.0), 15);
      scene.world().move_section(engineShaftElement, util.of(0.0, 1.0, 0.0), 15);
      scene.idle(10);
      scene.world().show_section(campfires.clone(), Dir::North);
      scene.idle(10);
      scene.world().hide_independent_section(fakeGroundElement, Dir::Down);
      scene.world().show_section(largeCog.clone(), Dir::Up);
      scene.idle(5);
      scene.world().show_section(pump1.clone(), Dir::Down);
      scene.idle(5);
      scene.world().show_section(pumpCogs.clone(), Dir::West);
      scene.idle(25);
      scene.overlay()
         .show_text(60)
         .attach_key_frame()
         .text("With sufficient Heat, Water and Boiler space...")
         .point_at(util.block_surface(util.at(4, 2, 4), Dir::Up))
         .place_near_target();
      scene.idle(30);
      scene.world().set_kinetic_speed(engine1Shaft.clone(), 16.0);
      scene.effects().create_redstone_particles(util.at(3, 2, 3), 16777215, 10);
      scene.idle(40);
      scene.overlay()
         .show_text(60)
         .text("...they will generate Rotational Force")
         .point_at(util.block_surface(util.at(1, 2, 3), Dir::North))
         .place_near_target();
      scene.idle(70);
      scene.overlay()
         .show_outline_with_text(util.from_to(5, 2, 3, 4, 2, 4), 50)
         .attach_key_frame()
         .text("The minimal setup requires 4 Fluid Tanks")
         .point_at(util.block_surface(util.at(4, 2, 4), Dir::Up))
         .place_near_target();
      scene.idle(60);
      scene.world().hide_section(campfires.clone(), Dir::South);
      scene.idle(15);
      let mut burnersElement = scene.world().show_independent_section(burners.clone(), Dir::South);
      scene.world().move_section(burnersElement, util.of(2.0, 0.0, 0.0), 0);
      scene.idle(25);
      scene.overlay()
         .show_controls(util.block_surface(util.at(4, 1, 3), Dir::East), Pointing::Right, 60)
         .with_item(item("minecraft:oak_log"))
         .right_click();
      scene.idle(10);
      scene.world()
         .set_blocks(
            burners.clone(), State::new("create:blaze_burner").with("heat_level", "kindled"), false
         );
      scene.idle(5);
      scene.world().set_kinetic_speed(engine1Shaft.clone(), 64.0);
      scene.effects().create_redstone_particles(util.at(3, 2, 3), 16777215, 10);
      scene.idle(40);
      scene.overlay()
         .show_text(80)
         .text("With the help of Blaze Burners, the power output can be increased")
         .attach_key_frame()
         .point_at(util.block_surface(util.at(4, 1, 3), Dir::West))
         .place_near_target();
      scene.idle(90);
      scene.world().hide_section(pump1.clone(), Dir::Up);
      scene.idle(5);
      scene.world().hide_independent_section(boilerElement, Dir::South);
      scene.idle(10);
      boilerElement = scene.world().show_independent_section(boiler2.clone(), Dir::South);
      scene.world().move_section(boilerElement, util.of(0.0, -2.0, -2.0), 0);
      scene.idle(10);
      let mut pumpElement = scene.world().show_independent_section(pump2.clone(), Dir::Down);
      scene.world().move_section(pumpElement, util.of(0.0, 0.0, -5.0), 0);
      scene.idle(20);
      let mut target = util.block_surface(util.at(4, 3, 3), Dir::West);
      scene.overlay().show_text(80).text("Higher power levels require more Water, Size and Heat").attach_key_frame().point_at(target).place_near_target();
      scene.idle(90);
      scene.overlay().show_controls(vadd(target, [0.0, 0.0, 0.5]), Pointing::Down, 60).with_item(item("create:goggles"));
      scene.idle(6);
      scene.overlay()
         .show_text(80)
         .text("The boiler's current power level can be inspected with Engineer's Goggles")
         .attach_key_frame()
         .colored(Palette::Blue)
         .point_at(vadd(target, [0.0, 0.0, 0.5]))
         .place_near_target();
      scene.idle(90);
      scene.world().show_section_and_merge(util.from_to(3, 4, 6, 1, 4, 6), Dir::East, boilerElement);
      scene.idle(5);
      scene.world().set_kinetic_speed(util.position(1, 4, 6), 64.0);
      scene.world().show_section_and_merge(util.from_to(3, 5, 6, 1, 5, 6), Dir::East, boilerElement);
      scene.idle(5);
      scene.world().set_kinetic_speed(util.position(1, 5, 6), -64.0);
      scene.world().show_section_and_merge(util.from_to(3, 5, 5, 1, 5, 5), Dir::East, boilerElement);
      scene.idle(5);
      scene.world().set_kinetic_speed(util.position(1, 5, 5), -64.0);
      scene.world().show_section_and_merge(util.from_to(1, 4, 7, 1, 5, 7), Dir::North, boilerElement);
      scene.idle(5);
      scene.world().set_kinetic_speed(util.position(1, 5, 7), -64.0);
      scene.world().set_kinetic_speed(util.position(1, 4, 7), 64.0);
      scene.idle(20);
      scene.overlay()
         .show_text(100)
         .text("With each added power level, an additional Engine can output at full capacity")
         .attach_key_frame()
         .colored(Palette::Green)
         .point_at(util.block_surface(util.at(1, 3, 3), Dir::North))
         .place_near_target();
      scene.idle(110);
      scene.overlay()
         .show_text(30)
         .text("Lvl 4")
         .colored(Palette::Blue)
         .point_at(util.block_surface(util.at(4, 4, 4), Dir::West))
         .place_near_target();
      scene.idle(40);
      scene.overlay()
         .show_outline_with_text(util.from_to(3, 2, 3, 3, 3, 4), 30)
         .text("4 Engines")
         .colored(Palette::Blue)
         .point_at(util.block_surface(util.at(3, 3, 4), Dir::Up))
         .place_near_target();
      scene.idle(30);
      scene.world().hide_independent_section(pumpElement, Dir::Up);
      scene.idle(5);
      scene.world().hide_independent_section(boilerElement, Dir::South);
      scene.world().hide_independent_section(engineElement, Dir::South);
      scene.world().hide_independent_section(engineShaftElement, Dir::South);
      scene.idle(20);
      scene.overlay().show_controls(util.of(5.0, 2.0, 4.0), Pointing::Down, 10).with_item(item("create:blaze_cake")).right_click();
      scene.idle(6);
      scene.world()
         .set_blocks(
            burners.clone(), State::new("create:blaze_burner").with("heat_level", "seething"), false
         );
      scene.idle(15);
      boilerElement = scene.world().show_independent_section(boiler3.clone(), Dir::South);
      scene.world().move_section(boilerElement, util.of(0.0, -2.0, 0.0), 0);
      scene.idle(10);
      pumpElement = scene.world().show_independent_section(pump3.clone(), Dir::Down);
      scene.world().move_section(pumpElement, util.of(3.0, 0.0, -5.0), 0);
      scene.idle(20);
      let mut cogsElement = scene.world().show_independent_section(util.position(1, 1, 7), Dir::North);
      scene.world().move_section(cogsElement, util.of(0.0, -2.0, -2.0), 0);
      let mut previous: Option<Selection> = None;
      let mut previousForward = false;

      for y in 4..9 {
         if y != 6 {
            for left in [true, false] {
               let mut z = if left ^ (y % 2 == 0) { 3 } else { 4 };
               if let Some(p) = previous.clone() {
                  scene.world().set_kinetic_speed(p, if previousForward { 64.0 } else { -64.0 });
               }

               let row = util.from_to(3, y, z, 1, y, z);
               previous = Some(row.clone());
               scene.world().show_section_and_merge(row, Dir::East, boilerElement);
               previousForward = y % 2 == 0;
               scene.idle(5);
            }
         }

         scene.world().show_section_and_merge(util.position(1, y, 7), Dir::North, cogsElement);
         scene.world().set_kinetic_speed(util.position(1, y, 7), if y % 2 == 0 { 64.0 } else { -64.0 });
      }

      scene.world().set_kinetic_speed(previous.clone().unwrap_or_else(Selection::empty), 64.0);
      scene.overlay()
         .show_text(30)
         .text("Lvl 8")
         .colored(Palette::Blue)
         .point_at(util.block_surface(util.at(4, 4, 3), Dir::North))
         .place_near_target();
      scene.idle(40);
      scene.overlay()
         .show_outline_with_text(util.from_to(3, 2, 3, 3, 6, 4), 30)
         .text("8 Engines")
         .colored(Palette::Blue)
         .point_at(util.block_surface(util.at(3, 3, 4), Dir::Up))
         .place_near_target();
      scene.idle(30);
}

/// `AllCreatePonderScenes.register`, the `SteamScenes` part.
pub fn register(r: &mut Registry) {
      r.for_components(&["steam_whistle"]).add_story_board("steam_whistle", whistle, &[]);
      r.for_components(&["steam_engine"]).add_story_board("steam_engine", engine, &[]);
}
