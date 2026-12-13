//! Create's `ChainDriveScenes`, transliterated call for call (see `status/p3.md`, `status/p4a.md`).

#![allow(non_snake_case, unused_mut, unused_variables, unused_assignments, unused_parens, clippy::all)]

use crate::ponder::prelude::*;

pub fn chain_drive_as_relay(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("chain_drive", "Relaying rotational force with Chain Drives");
      scene.configure_base_plate(0, 0, 5);
      scene.world().show_section(util.layer(0), Dir::Up);
      let mut gaugePos = util.at(0, 1, 3);
      let mut gauge = util.position_at(gaugePos);
      scene.world().show_section(gauge.clone(), Dir::Up);
      scene.world().set_kinetic_speed(gauge.clone(), 0.0);
      scene.idle(5);
      scene.world().show_section(util.from_to(5, 1, 2, 4, 1, 2), Dir::Down);
      scene.idle(10);

      for i in 0..3 {
         scene.idle(5);
         scene.world().show_section(util.position(3, 1, 2 - i), Dir::Down);
         if i != 0 {
            scene.world().show_section(util.position(3, 1, 2 + i), Dir::Down);
         }
      }

      scene.idle(10);
      scene.world().show_section(util.position_at(offset(gaugePos, Dir::East, 2)), Dir::Down);
      scene.idle(5);
      scene.world().show_section(util.position_at(offset(gaugePos, Dir::East, 1)), Dir::Down);
      scene.idle(5);
      scene.world().set_kinetic_speed(gauge.clone(), 64.0);
      scene.effects().indicate_success(gaugePos);
      scene.idle(20);
      scene.overlay()
         .show_text(60)
         .text("Chain Drives relay rotation to each other in a row")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.block_surface(util.at(3, 1, 4), Dir::West));
      scene.idle(60);
      let mut shafts = util.from_to(2, 1, 0, 2, 1, 1);
      let mut rotatedECD = util.at(3, 1, 0);
      let mut verticalShaft = util.from_to_at(offset(rotatedECD, Dir::Up, 1), offset(rotatedECD, Dir::Up, 2));
      scene.world().show_section(shafts.clone(), Dir::East);
      scene.idle(10);
      scene.effects().rotation_direction_indicator(util.at(2, 1, 0));
      scene.effects().rotation_direction_indicator(util.at(2, 1, 1));
      scene.idle(20);
      scene.overlay()
         .show_text(60)
         .text("All shafts connected like this will rotate in the same direction")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.block_surface(util.at(2, 1, 1), Dir::West));
      scene.idle(50);
      scene.world().hide_section(shafts.clone(), Dir::West);
      scene.idle(25);
      scene.add_keyframe();
      scene.overlay().show_controls(util.top_of(rotatedECD), Pointing::Down, 30).right_click().with_item(item("create:wrench"));
      scene.idle(7);
      scene.world().modify_block(rotatedECD, |s| *s = s.clone().with("axis", "y"), true);
      scene.idle(40);
      scene.world().show_section(verticalShaft.clone(), Dir::Down);
      scene.idle(10);
      scene.effects().rotation_direction_indicator(util.at(3, 3, 0));
      scene.idle(10);
      scene.overlay().show_text(60).text("Any part of the row can be rotated by 90 degrees").place_near_target().point_at(util.center_of_xyz(3, 2, 0));
      scene.mark_as_finished();
}

pub fn adjustable_chain_gearshift(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("chain_gearshift", "Controlling rotational speed with Chain Gearshifts");
      scene.configure_base_plate(0, 0, 5);
      scene.set_scene_offset_y(-1.0);
      scene.world().show_section(util.layer(0), Dir::Up);
      let mut leverPos = util.at(3, 1, 0);
      let mut eastDrive = util.at(3, 1, 2);
      let mut eastGauge = offset(eastDrive, Dir::Up, 3);
      let mut middleGauge = offset(offset(eastGauge, Dir::West, 1), Dir::Down, 1);
      let mut westGauge = offset(offset(eastGauge, Dir::West, 2), Dir::Down, 2);
      let mut lever = scene.world().show_independent_section(util.from_to_at(leverPos, offset(leverPos, Dir::South, 1)), Dir::Up);
      scene.idle(5);
      scene.world().show_section(util.from_to(4, 1, 3, 4, 2, 3), Dir::Down);
      scene.idle(10);
      scene.world().show_section(util.from_to_at(eastDrive, offset(eastDrive, Dir::West, 2)).add(util.position_at(offset(eastDrive, Dir::Up, 1))), Dir::Down);
      scene.idle(10);
      scene.overlay()
         .show_text(60)
         .text("Unpowered Chain Gearshifts behave exactly like Chain Drives")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.block_surface(eastDrive, Dir::North));
      scene.idle(60);
      scene.world().show_section(util.from_to_at(eastGauge, offset(eastGauge, Dir::Down, 1)), Dir::Down);
      scene.idle(5);
      scene.world().show_section(util.from_to_at(middleGauge, offset(middleGauge, Dir::Down, 1)), Dir::Down);
      scene.idle(5);
      scene.world().show_section(util.position_at(westGauge), Dir::Down);
      scene.idle(5);

      for gauge in [eastGauge, middleGauge, westGauge] {
         scene.idle(5);
         scene.overlay()
            .show_text(50)
            .shared_text(if gauge == eastGauge { "rpm16_source" } else { "rpm16" })
            .colored(Palette::Medium)
            .place_near_target()
            .point_at(util.block_surface(gauge, Dir::North));
      }

      scene.idle(60);
      scene.world().toggle_redstone_power(util.from_to_at(leverPos, offset(leverPos, Dir::South, 2)));
      scene.effects().indicate_redstone(leverPos);
      scene.world().modify_kinetic_speed(util.from_to_at(offset(westGauge, Dir::Down, 1), middleGauge), |f| 2.0 * f);
      scene.idle(10);
      let mut bb = Aabb::of(eastDrive);
      scene.overlay().chase_bounding_box_outline(Palette::Medium, eastDrive, bb, 160);
      scene.overlay().chase_bounding_box_outline(Palette::Fast, offset(eastDrive, Dir::West, 1), bb.move_by(-2.0, 0.0, 0.0).expand_towards(0.9375, 0.0, 0.0), 160);
      scene.idle(20);
      scene.overlay()
         .show_text(80)
         .text("When Powered, the speed transmitted to other Chain Drives in the row is doubled")
         .attach_key_frame()
         .place_near_target()
         .colored(Palette::Fast)
         .point_at(util.block_surface(offset(eastDrive, Dir::West, 2), Dir::West));
      scene.idle(80);

      for gauge in [eastGauge, middleGauge, westGauge] {
         scene.idle(5);
         scene.overlay()
            .show_text(70)
            .shared_text(if gauge == eastGauge { "rpm16_source" } else { "rpm32" })
            .colored(if gauge == eastGauge { Palette::Medium } else { Palette::Fast })
            .place_near_target()
            .point_at(util.block_surface(gauge, Dir::North));
      }

      scene.idle(80);
      scene.world().hide_section(util.from_to_at(eastDrive, offset(eastDrive, Dir::West, 2)), Dir::South);
      scene.idle(15);
      scene.world().toggle_redstone_power(util.from_to_at(leverPos, offset(leverPos, Dir::South, 2)));
      let mut newDriveSelect = util.from_to_at(offset(eastDrive, Dir::South, 2), offset(offset(eastDrive, Dir::South, 2), Dir::West, 2));
      let mut drives = scene.world().show_independent_section(newDriveSelect.clone(), Dir::North);
      scene.world().modify_kinetic_speed(util.from_to_at(offset(westGauge, Dir::Down, 1), middleGauge), |f| 0.5 * f);
      scene.world().set_kinetic_speed(newDriveSelect.clone(), -32.0);
      scene.world().move_section(drives, util.of(0.0, 0.0, -2.0), 0);
      scene.world().move_section(lever, util.of(-2.0, 0.0, 0.0), 10);
      scene.idle(40);
      scene.world().toggle_redstone_power(util.from_to_at(leverPos, offset(leverPos, Dir::South, 1)));
      scene.world().toggle_redstone_power(util.position(1, 1, 4));
      let mut analogPos = offset(leverPos, Dir::West, 2);
      scene.effects().indicate_redstone(analogPos);
      scene.world().modify_kinetic_speed(util.position_at(westGauge), |f| 0.5 * f);
      scene.idle(10);
      bb = Aabb::of(eastDrive);
      scene.overlay().chase_bounding_box_outline(Palette::Medium, eastDrive, bb.expand_towards(-0.9375, 0.0, 0.0), 160);
      scene.overlay().chase_bounding_box_outline(Palette::Slow, offset(eastDrive, Dir::West, 1), bb.move_by(-2.0, 0.0, 0.0), 160);
      scene.idle(20);
      scene.overlay()
         .show_text(80)
         .text("Whenever the Powered Gearshift is not at the source, its speed will be halved instead")
         .attach_key_frame()
         .place_near_target()
         .colored(Palette::Slow)
         .point_at(util.block_surface(offset(eastDrive, Dir::West, 2), Dir::West));
      scene.idle(80);

      for gauge in [eastGauge, middleGauge, westGauge] {
         scene.idle(5);
         scene.overlay()
            .show_text(180)
            .shared_text(if gauge == westGauge { "rpm8" } else { if gauge == eastGauge { "rpm16_source" } else { "rpm16" } })
            .colored(if gauge == westGauge { Palette::Slow } else { Palette::Medium })
            .place_near_target()
            .point_at(util.block_surface(gauge, Dir::North));
      }

      scene.idle(80);
      scene.overlay()
         .show_text(100)
         .text("In both cases, Chain Drives in the row always run at 2x the speed of the Powered Gearshift")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.block_surface(offset(eastDrive, Dir::West, 2), Dir::West));
      scene.idle(100);
      scene.world().toggle_redstone_power(util.from_to_at(leverPos, offset(leverPos, Dir::South, 2)));
      scene.world().toggle_redstone_power(util.position(1, 1, 4));
      scene.world().modify_kinetic_speed(util.position_at(westGauge), |f| 2.0 * f);
      scene.world().hide_independent_section(lever, Dir::Up);
      scene.idle(15);
      scene.world().show_section(util.from_to_at(analogPos, offset(analogPos, Dir::South, 1)), Dir::Down);
      scene.idle(15);
      scene.world().modify_block_entity_nbt(util.position_at(analogPos), |nbt| put_int(nbt, "State", 8));
      scene.world().modify_block(offset(analogPos, Dir::South, 1), |s| *s = s.clone().with("power", 8), false);
      scene.world().toggle_redstone_power(util.position(1, 1, 4));
      scene.world().modify_kinetic_speed(util.position_at(westGauge), |f| 0.75 * f);
      scene.effects().indicate_redstone(analogPos);
      scene.idle(20);
      scene.overlay()
         .show_text(100)
         .text("Using analog signals, the ratio can be adjusted more precisely between 1 and 2")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.block_surface(offset(eastDrive, Dir::West, 2), Dir::West));
      scene.idle(40);

      for gauge in [eastGauge, middleGauge, westGauge] {
         scene.idle(5);
         let mut textBuilder = scene.overlay()
            .show_text(180)
            .colored(if gauge == westGauge { Palette::Slow } else { Palette::Medium })
            .place_near_target()
            .point_at(util.block_surface(gauge, Dir::North));
         if gauge == westGauge {
            textBuilder.text("12 RPM");
         } else {
            textBuilder.shared_text(if gauge == eastGauge { "rpm16_source" } else { "rpm16" });
         }
      }
}

/// `AllCreatePonderScenes.register`, the `ChainDriveScenes` part.
pub fn register(r: &mut Registry) {
      r.for_components(&["encased_chain_drive"])
         .add_story_board("chain_drive/relay", chain_drive_as_relay, &[KINETIC_RELAYS]);
      r.for_components(&["encased_chain_drive", "adjustable_chain_gearshift"])
         .add_story_board("chain_drive/gearshift", adjustable_chain_gearshift, &[]);
}
