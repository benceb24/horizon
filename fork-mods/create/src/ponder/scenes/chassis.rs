//! Create's `ChassisScenes`, transliterated call for call (see `status/p3.md`, `status/p4a.md`).

#![allow(non_snake_case, unused_mut, unused_variables, unused_assignments, unused_parens, clippy::all)]

use crate::ponder::prelude::*;

pub fn linear_group(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("linear_chassis_group", "Moving Linear Chassis in groups");
      scene.configure_base_plate(0, 0, 5);
      scene.world().show_section(util.layer(0), Dir::Up);
      scene.idle(5);
      scene.world().show_section(util.layer(1), Dir::Down);
      scene.idle(10);
      let mut centralChassis = util.at(2, 2, 2);
      let mut chassis = scene.world().show_independent_section(util.position_at(centralChassis), Dir::Down);
      scene.idle(10);
      scene.world().show_section_and_merge(util.position_at(offset(centralChassis, Dir::West, 1)), Dir::East, chassis);
      scene.idle(5);
      scene.world().show_section_and_merge(util.position_at(offset(centralChassis, Dir::East, 1)), Dir::West, chassis);
      scene.idle(4);
      scene.world().show_section_and_merge(util.position_at(offset(offset(centralChassis, Dir::East, 1), Dir::North, 1)), Dir::South, chassis);
      scene.idle(3);
      scene.world().show_section_and_merge(util.position_at(offset(centralChassis, Dir::Up, 1)), Dir::Down, chassis);
      scene.idle(2);
      scene.world().show_section_and_merge(util.position_at(offset(offset(centralChassis, Dir::Up, 1), Dir::East, 1)), Dir::Down, chassis);
      scene.idle(10);
      scene.overlay()
         .show_text(80)
         .attach_key_frame()
         .place_near_target()
         .text("Linear Chassis connect to identical Chassis blocks next to them")
         .point_at(util.top_of(util.at(2, 3, 2)));
      scene.idle(90);
      let mut bearingPos = util.at(2, 1, 2);
      scene.world().move_section(chassis, util.of(0.0, -9.765625E-4, 0.0), 0);
      scene.world().configure_center_of_rotation(chassis, util.center_of(bearingPos));
      scene.world().rotate_bearing(bearingPos, 360.0, 80);
      scene.world().rotate_section(chassis, 0.0, 360.0, 0.0, 80);
      scene.idle(20);
      scene.overlay()
         .show_text(80)
         .place_near_target()
         .text("When one is moved by a Contraption, the others are dragged with it")
         .point_at(util.top_of(util.at(2, 3, 2)));
      scene.idle(90);
      let mut wrong1 = util.position(2, 4, 2);
      let mut wrong2 = util.position(0, 2, 2);
      scene.add_keyframe();
      scene.world().show_section(wrong2.clone(), Dir::East);
      scene.idle(10);
      scene.world().show_section(wrong1.clone(), Dir::Down);
      scene.idle(10);
      scene.overlay().show_outline(Palette::Red, wrong2.clone(), wrong2.clone(), 80);
      scene.overlay()
         .show_outline_with_text(wrong1.clone(), 80)
         .colored(Palette::Red)
         .place_near_target()
         .text("Chassis of a different type or facing another direction will not attach");
      scene.idle(40);
      scene.world().rotate_bearing(bearingPos, 360.0, 80);
      scene.world().rotate_section(chassis, 0.0, 360.0, 0.0, 80);
      scene.idle(50);
}

pub fn linear_attachement(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("linear_chassis_attachment", "Attaching blocks using Linear Chassis");
      scene.configure_base_plate(0, 0, 5);
      scene.set_scene_offset_y(-1.0);
      scene.world().show_section(util.layer(0), Dir::Up);
      scene.idle(5);
      let mut chassisPos = util.at(2, 2, 2);
      let mut chassis = util.position_at(chassisPos);
      scene.world().show_section(util.layer(1), Dir::Down);
      scene.world().show_section(chassis.clone(), Dir::Down);
      scene.idle(10);
      scene.overlay()
         .show_controls(util.block_surface(chassisPos, Dir::West), Pointing::Left, 30)
         .right_click()
         .with_item(item("minecraft:slime_ball"));
      scene.idle(7);
      scene.world().modify_block(chassisPos, |s| *s = s.clone().with("sticky_bottom", true), false);
      scene.effects().super_glue(chassisPos, Dir::West, false);
      scene.idle(30);
      scene.overlay()
         .show_text(60)
         .text("The open faces of a Linear Chassis can be made Sticky")
         .place_near_target()
         .point_at(util.block_surface(chassisPos, Dir::West));
      scene.idle(70);
      scene.overlay()
         .show_controls(util.block_surface(chassisPos, Dir::West), Pointing::Left, 15)
         .right_click()
         .with_item(item("minecraft:slime_ball"));
      scene.idle(7);
      scene.world().modify_block(chassisPos, |s| *s = s.clone().with("sticky_top", true), false);
      scene.effects().super_glue(chassisPos, Dir::East, false);
      scene.idle(15);
      scene.overlay().show_text(60).text("Click again to make the opposite side sticky").place_near_target().point_at(util.top_of(chassisPos));
      scene.idle(10);
      scene.rotate_camera_y(60.0);
      scene.idle(35);
      scene.rotate_camera_y(-60.0);
      scene.idle(25);
      scene.overlay().show_controls(util.block_surface(chassisPos, Dir::West), Pointing::Left, 30).right_click().while_sneaking();
      scene.idle(7);
      scene.world().modify_block(chassisPos, |s| *s = s.clone().with("sticky_bottom", false), false);
      scene.effects().super_glue(chassisPos, Dir::West, false);
      scene.idle(30);
      scene.overlay()
         .show_text(60)
         .text("Sneak and Right-Click with an empty hand to remove the slime")
         .place_near_target()
         .point_at(util.block_surface(chassisPos, Dir::West));
      scene.idle(70);
      scene.world().hide_section(chassis.clone(), Dir::Up);
      scene.idle(20);
      let mut glassSection = scene.world().show_independent_section(util.position_at(offset(chassisPos, Dir::Up, 1)), Dir::Down);
      scene.world().move_section(glassSection, util.of(0.0, -1.0, 0.0), 0);
      scene.idle(25);
      scene.add_keyframe();
      scene.world().show_section_and_merge(util.from_to(2, 4, 2, 2, 5, 2), Dir::Down, glassSection);
      let mut topGlassSection = scene.world().show_independent_section(util.position(2, 6, 2), Dir::Down);
      scene.world().move_section(topGlassSection, util.of(0.0, -1.0, 0.0), 0);
      scene.idle(30);
      let mut column1 = util.from_to(2, 3, 2, 2, 3, 2);
      let mut column2 = util.from_to(2, 3, 2, 2, 4, 2);
      let mut column3 = util.from_to(2, 3, 2, 2, 5, 2);
      scene.overlay()
         .show_outline_with_text(column3.clone(), 80)
         .colored(Palette::Green)
         .text("Stickied faces of the Linear Chassis will attach a line of blocks in front of it")
         .place_near_target();
      scene.idle(90);
      let mut bearingPos = util.at(2, 1, 2);
      scene.world().configure_center_of_rotation(glassSection, util.center_of(bearingPos));
      scene.world().rotate_bearing(bearingPos, 180.0, 40);
      scene.world().rotate_section(glassSection, 0.0, 180.0, 0.0, 40);
      scene.world().rotate_section(topGlassSection, 0.0, 180.0, 0.0, 40);
      scene.idle(50);
      let mut blockSurface = util.block_surface(chassisPos, Dir::North);
      scene.overlay().show_centered_scroll_input(chassisPos, Dir::North, 50);
      scene.overlay().show_controls(blockSurface, Pointing::Up, 50).right_click().with_item(item("create:wrench"));
      scene.idle(10);
      scene.overlay().show_outline(Palette::White, chassis.clone(), column3.clone(), 20);
      scene.idle(10);
      scene.overlay().show_outline(Palette::White, chassis.clone(), column2.clone(), 20);
      scene.idle(10);
      scene.overlay().show_outline(Palette::White, chassis.clone(), column1.clone(), 20);
      scene.idle(10);
      scene.overlay().show_outline(Palette::White, chassis.clone(), column2.clone(), 15);
      scene.idle(10);
      scene.overlay().show_text(60).point_at(blockSurface).text("Using a Wrench, a precise Range can be specified for this chassis").place_near_target();
      scene.idle(70);
      scene.world().rotate_bearing(bearingPos, 180.0, 40);
      scene.world().rotate_section(glassSection, 0.0, 180.0, 0.0, 40);
      scene.idle(50);
      scene.world().rotate_section(topGlassSection, 0.0, 180.0, 0.0, 0);
      scene.world().show_section_and_merge(util.position(1, 3, 2), Dir::Up, glassSection);
      scene.world().show_section_and_merge(util.position(3, 3, 2), Dir::Up, glassSection);
      scene.world().show_section_and_merge(util.from_to(1, 4, 2, 1, 6, 2), Dir::Down, glassSection);
      scene.world().show_section_and_merge(util.from_to(3, 4, 2, 3, 6, 2), Dir::Down, glassSection);
      scene.add_keyframe();
      scene.idle(20);
      scene.overlay().show_centered_scroll_input(chassisPos, Dir::North, 50);
      scene.overlay().show_controls(blockSurface, Pointing::Up, 50).while_ctrl().right_click().with_item(item("create:wrench"));
      column1 = util.from_to(1, 3, 2, 3, 3, 2);
      column2 = util.from_to(1, 3, 2, 3, 4, 2);
      column3 = util.from_to(1, 3, 2, 3, 5, 2);
      scene.idle(10);
      scene.overlay().show_outline(Palette::White, chassis.clone(), column2.clone(), 20);
      scene.idle(10);
      scene.overlay().show_outline(Palette::White, chassis.clone(), column1.clone(), 20);
      scene.idle(10);
      scene.overlay().show_outline(Palette::White, chassis.clone(), column2.clone(), 20);
      scene.idle(10);
      scene.overlay().show_outline(Palette::White, chassis.clone(), column3.clone(), 15);
      scene.idle(10);
      scene.overlay().show_text(80).point_at(blockSurface).text("Holding CTRL adjusts the range of all connected Chassis Blocks").place_near_target();
      scene.idle(90);
      scene.world().rotate_bearing(bearingPos, 180.0, 40);
      scene.world().rotate_section(glassSection, 0.0, 180.0, 0.0, 40);
      scene.world().rotate_section(topGlassSection, 0.0, 180.0, 0.0, 40);
      scene.idle(50);
      let mut glueSurface = util.block_surface(offset(chassisPos, Dir::West, 1), Dir::North);
      scene.overlay()
         .show_text(80)
         .attach_key_frame()
         .point_at(glueSurface)
         .text("Attaching blocks to any other side requires the use of Super Glue")
         .place_near_target();
      scene.idle(90);
      scene.overlay().show_controls(glueSurface, Pointing::Down, 30).right_click().with_item(item("create:super_glue"));
      scene.idle(7);
      scene.overlay().chase_bounding_box_outline(Palette::Green, glueSurface, Aabb::of(util.at(1, 2, 2)).expand_towards(0.0, 0.0, -1.0), 40);
      scene.idle(20);
      let mut gluedPlank = scene.world().show_independent_section(util.position(3, 3, 1), Dir::South);
      scene.world().move_section(gluedPlank, util.of(-2.0, -1.0, 0.0), 0);
      scene.idle(15);
      scene.effects().super_glue(offset(chassisPos, Dir::West, 1), Dir::North, true);
      scene.idle(20);
      scene.world().hide_independent_section(glassSection, Dir::Up);
      scene.world().hide_independent_section(gluedPlank, Dir::Up);
      scene.world().hide_independent_section(topGlassSection, Dir::Up);
      scene.idle(15);
      scene.add_keyframe();
      let mut chain = scene.world().show_independent_section(util.position(2, 7, 2), Dir::Down);
      scene.world().configure_center_of_rotation(chain, util.center_of(bearingPos));
      scene.world().move_section(chain, util.of(0.0, -5.0, 0.0), 0);
      scene.idle(10);
      scene.world().show_section_and_merge(util.from_to(2, 8, 2, 3, 9, 2), Dir::Down, chain);
      scene.idle(10);
      scene.world().show_section_and_merge(util.from_to(3, 9, 1, 3, 9, 0), Dir::South, chain);
      scene.idle(10);
      scene.world().show_section_and_merge(util.from_to(2, 9, 0, 1, 9, 0), Dir::East, chain);
      scene.idle(20);
      scene.overlay()
         .show_text(80)
         .point_at(util.top_of(offset(chassisPos, Dir::Up, 2)))
         .text("Using these mechanics, structures of any shape can move as a Contraption")
         .place_near_target();
      scene.idle(30);
      scene.world().rotate_bearing(bearingPos, 720.0, 160);
      scene.world().rotate_section(chain, 0.0, 720.0, 0.0, 160);
}

pub fn radial(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("radial_chassis", "Attaching blocks using Radial Chassis");
      scene.configure_base_plate(0, 0, 5);
      scene.set_scene_offset_y(-1.0);
      scene.world().show_section(util.layer(0), Dir::Up);
      scene.idle(5);
      util.position(2, 4, 2);
      let mut chassisPos = util.at(2, 2, 2);
      let mut chassis = util.position_at(chassisPos);
      scene.world().show_section(util.layer(1), Dir::Down);
      scene.idle(10);
      let mut contraption = scene.world().show_independent_section(chassis.clone(), Dir::Down);
      scene.idle(5);
      let mut top = scene.world().show_independent_section(util.position_at(offset(chassisPos, Dir::Up, 1)), Dir::Down);
      scene.idle(10);
      scene.overlay()
         .show_text(50)
         .attach_key_frame()
         .place_near_target()
         .text("Radial Chassis connect to identical Chassis blocks in a row")
         .point_at(util.top_of(offset(chassisPos, Dir::Up, 1)));
      scene.idle(60);
      let mut bearingPos = util.at(2, 1, 2);
      scene.world().move_section(contraption, util.of(0.0, -9.765625E-4, 0.0), 0);
      scene.world().configure_center_of_rotation(contraption, util.center_of(bearingPos));
      scene.world().rotate_bearing(bearingPos, 360.0, 80);
      scene.world().rotate_section(contraption, 0.0, 360.0, 0.0, 80);
      scene.world().rotate_section(top, 0.0, 360.0, 0.0, 80);
      scene.idle(20);
      scene.overlay()
         .show_text(70)
         .place_near_target()
         .text("When one is moved by a Contraption, the others are dragged with it")
         .point_at(util.top_of(util.at(2, 3, 2)));
      scene.idle(80);
      scene.world().hide_independent_section(top, Dir::Up);
      scene.idle(15);
      scene.add_keyframe();
      scene.overlay()
         .show_controls(util.block_surface(chassisPos, Dir::West), Pointing::Left, 30)
         .right_click()
         .with_item(item("minecraft:slime_ball"));
      scene.idle(7);
      scene.world().modify_block(chassisPos, |sx| *sx = sx.clone().with("sticky_west", true), false);
      scene.effects().super_glue(chassisPos, Dir::West, false);
      scene.idle(30);
      scene.overlay()
         .show_text(60)
         .text("The side faces of a Radial Chassis can be made Sticky")
         .place_near_target()
         .point_at(util.block_surface(chassisPos, Dir::West));
      scene.idle(70);
      scene.overlay()
         .show_controls(util.block_surface(chassisPos, Dir::West), Pointing::Left, 15)
         .right_click()
         .with_item(item("minecraft:slime_ball"));
      scene.idle(7);
      scene.world()
         .modify_block(
            chassisPos,
            |sx| *sx = ((sx.clone().with("sticky_east", true)).with("sticky_north", true))
                  .with("sticky_south", true),
            false
         );
      scene.effects().super_glue(chassisPos, Dir::East, false);
      scene.effects().super_glue(chassisPos, Dir::South, false);
      scene.effects().super_glue(chassisPos, Dir::North, false);
      scene.idle(15);
      scene.overlay().show_text(60).text("Click again to make all other sides sticky").place_near_target().point_at(util.top_of(chassisPos));
      scene.idle(10);
      scene.rotate_camera_y(60.0);
      scene.idle(35);
      scene.rotate_camera_y(-60.0);
      scene.idle(25);
      scene.overlay().show_controls(util.block_surface(chassisPos, Dir::West), Pointing::Left, 30).right_click().while_sneaking();
      scene.idle(7);
      scene.world().modify_block(chassisPos, |sx| *sx = sx.clone().with("sticky_west", false), false);
      scene.effects().super_glue(chassisPos, Dir::West, false);
      scene.idle(30);
      scene.overlay()
         .show_text(60)
         .text("Sneak and Right-Click with an empty hand to remove the slime")
         .place_near_target()
         .point_at(util.block_surface(chassisPos, Dir::West));
      scene.idle(70);
      let mut s = util.position_at(offset(chassisPos, Dir::North, 1));
      let mut growing = s.clone();
      let mut r1 = util.from_to(1, 2, 1, 3, 2, 3).substract(chassis.clone());
      let mut r2 = r1.clone()
         .add(util.from_to(0, 2, 1, 0, 2, 3))
         .add(util.from_to(1, 2, 0, 3, 2, 0))
         .add(util.from_to(1, 2, 4, 3, 2, 4))
         .add(util.from_to(4, 2, 1, 4, 2, 3));
      let mut r3 = util.layer(2).add(util.from_to(-1, 2, 1, 5, 2, 3)).add(util.from_to(1, 2, -1, 3, 2, 5)).substract(chassis.clone());
      scene.add_keyframe();
      scene.world().show_section_and_merge(r1.clone(), Dir::Down, contraption);
      let mut outer = scene.world().show_independent_section(util.layer(2).substract(chassis.clone()).substract(r1.clone()), Dir::Down);
      scene.world().show_section(util.from_to(0, 3, 3, 1, 3, 4), Dir::Down);
      scene.idle(10);
      let mut blockSurface = util.block_surface(chassisPos, Dir::North);
      let mut bb = Aabb::new(blockSurface, blockSurface).inflate(0.501, 0.501, 0.0);
      scene.overlay().chase_bounding_box_outline(Palette::Green, bb, bb, 60);
      scene.overlay().show_outline(Palette::White, s.clone(), s.clone(), 80);
      scene.overlay().show_text(40).text("Whenever a Block is next to a sticky face...").place_near_target().point_at(vadd(blockSurface, [0.0, 0.5, 0.0]));
      scene.idle(60);
      let mut obj = growing.clone();
      for pos in r2.iter().collect::<Vec<_>>() {
         scene.idle(1);
         let mut add = obj.clone().add(util.position_at(pos));
         scene.overlay().show_outline(Palette::White, s.clone(), add.clone(), 3);
         obj = add;
      }
      scene.overlay()
         .show_outline_with_text(obj.clone(), 60)
         .colored(Palette::Green)
         .text("...it will attach all reachable blocks within a radius on that layer");
      scene.idle(70);
      scene.world().configure_center_of_rotation(outer, util.center_of(bearingPos));
      scene.world().rotate_bearing(bearingPos, 360.0, 80);
      scene.world().rotate_section(contraption, 0.0, 360.0, 0.0, 80);
      scene.world().rotate_section(outer, 0.0, 360.0, 0.0, 80);
      scene.idle(90);
      scene.add_keyframe();
      blockSurface = util.top_of(chassisPos);
      scene.overlay().show_centered_scroll_input(chassisPos, Dir::Up, 50);
      scene.overlay().show_controls(blockSurface, Pointing::Down, 50).right_click().with_item(item("create:wrench"));
      scene.idle(10);
      scene.overlay().show_outline(Palette::White, chassis.clone(), r2.clone(), 20);
      scene.idle(10);
      scene.overlay().show_outline(Palette::White, chassis.clone(), r3.clone(), 20);
      scene.idle(10);
      scene.overlay().show_outline(Palette::White, chassis.clone(), r2.clone(), 20);
      scene.idle(10);
      scene.overlay().show_outline(Palette::White, chassis.clone(), r1.clone(), 15);
      scene.idle(10);
      scene.overlay().show_text(60).point_at(blockSurface).text("Using a Wrench, a precise Radius can be specified for this chassis").place_near_target();
      scene.idle(70);
      scene.world().rotate_bearing(bearingPos, 360.0, 80);
      scene.world().rotate_section(contraption, 0.0, 360.0, 0.0, 80);
      scene.idle(90);
      scene.world().destroy_block(util.at(1, 2, 0));
      scene.idle(1);
      scene.world().destroy_block(util.at(1, 2, 1));
      scene.idle(1);
      scene.world().destroy_block(util.at(1, 2, 3));
      scene.idle(1);
      scene.world().destroy_block(util.at(1, 2, 4));
      scene.idle(10);
      let mut ignored = util.from_to(0, 2, 1, 0, 2, 3).add(util.position(1, 2, 2));
      scene.overlay().show_outline(Palette::Green, r2.clone(), r2.clone().substract(util.from_to(0, 2, 0, 1, 2, 4)), 80);
      scene.mark_as_finished();
      scene.overlay().show_outline_with_text(ignored.clone(), 80).colored(Palette::Red).text("Blocks not reachable by any sticky face will not attach");
}

pub fn super_glue(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("super_glue", "Attaching blocks using Super Glue");
      scene.configure_base_plate(0, 0, 5);
      scene.show_base_plate();
      scene.set_scene_offset_y(-1.0);
      scene.idle(15);
      let mut slab = util.from_to(0, 2, 2, 1, 2, 2);
      let mut pulley = util.from_to(2, 2, 2, 2, 4, 2);
      let mut pulleyPos = util.at(2, 4, 2);
      let mut kinetics = util.from_to(1, 4, 2, 2, 4, 2);
      let mut crankPos = util.at(1, 4, 2);
      let mut torch = util.position(1, 2, 3);
      let mut harvester = util.position(3, 2, 3);
      let mut lever = util.position(1, 1, 1);
      scene.world().set_blocks(util.from_to(2, 2, 2, 2, 3, 2), State::new("minecraft:air"), false);
      scene.world().show_section(util.from_to(1, 1, 2, 2, 1, 2), Dir::Down);
      scene.world().show_section(util.from_to(2, 2, 3, 2, 1, 3), Dir::Down);
      scene.idle(5);
      scene.world().show_section(util.from_to(4, 1, 2, 3, 1, 2), Dir::West);
      scene.idle(20);
      scene.overlay()
         .show_text(80)
         .text("Super Glue groups blocks together into moving contraptions")
         .place_near_target()
         .attach_key_frame()
         .point_at(util.top_of(util.at(2, 1, 2)));
      scene.idle(70);
      scene.overlay().show_controls(util.top_of_xyz(2, 2, 3), Pointing::Down, 40).with_item(item("create:super_glue")).right_click();
      scene.idle(6);
      scene.effects().indicate_success(util.at(2, 2, 3));
      scene.idle(45);
      scene.overlay()
         .show_controls(util.block_surface(util.at(1, 1, 2), Dir::Down), Pointing::Up, 40)
         .with_item(item("create:super_glue"))
         .right_click();
      scene.idle(6);
      let mut bb = Aabb::of(util.at(2, 2, 3));
      scene.overlay().chase_bounding_box_outline(Palette::Green, lever.clone(), bb, 1);
      scene.overlay().chase_bounding_box_outline(Palette::Green, lever.clone(), bb.expand_towards(-1.0, -1.0, -1.0), 285);
      scene.idle(25);
      scene.overlay()
         .show_text(70)
         .text("Clicking two endpoints creates a new 'glued' area")
         .place_near_target()
         .colored(Palette::Green)
         .attach_key_frame()
         .point_at(util.block_surface(util.at(1, 1, 2), Dir::West));
      scene.idle(80);
      bb = Aabb::of(util.at(3, 1, 3));
      scene.overlay().chase_bounding_box_outline(Palette::Green, crankPos, bb, 1);
      scene.overlay().chase_bounding_box_outline(Palette::Green, crankPos, bb.expand_towards(0.0, 0.0, -2.0), 66);
      scene.idle(20);
      scene.overlay()
         .show_text(70)
         .text("To remove a box, punch it with the glue item in hand")
         .place_near_target()
         .attach_key_frame()
         .point_at(util.block_surface(util.at(3, 1, 1), Dir::West));
      scene.idle(40);
      scene.overlay()
         .show_controls(util.block_surface(util.at(3, 1, 1), Dir::Up), Pointing::Down, 40)
         .with_item(item("create:super_glue"))
         .left_click();
      scene.idle(50);
      let mut toMove = util.from_to(1, 1, 2, 2, 1, 2).add(util.from_to(2, 2, 3, 2, 1, 3));
      scene.overlay()
         .show_outline_with_text(toMove.clone(), 70)
         .text("Adjacent blocks sharing an area will pull each other along")
         .place_near_target()
         .attach_key_frame()
         .point_at(util.block_surface(util.at(1, 1, 2), Dir::West));
      scene.idle(50);
      scene.world().show_section(pulley.clone(), Dir::Down);
      scene.idle(10);
      scene.world().show_section(util.position_at(crankPos), Dir::East);
      scene.idle(20);
      scene.world().move_pulley(pulleyPos, -1.0, 20);
      scene.world().set_kinetic_speed(kinetics.clone(), -24.0);
      let mut contraption = scene.world().make_section_independent(toMove.clone());
      scene.world().move_section(contraption, util.of(0.0, 1.0, 0.0), 20);
      scene.idle(20);
      scene.world().set_kinetic_speed(kinetics.clone(), 0.0);
      scene.idle(10);
      scene.world().move_pulley(pulleyPos, 1.0, 20);
      scene.world().set_kinetic_speed(kinetics.clone(), 24.0);
      scene.world().move_section(contraption, util.of(0.0, -1.0, 0.0), 20);
      scene.idle(20);
      scene.world().set_kinetic_speed(kinetics.clone(), 0.0);
      scene.idle(10);
      bb = Aabb::of(util.at(2, 2, 3));
      scene.overlay().chase_bounding_box_outline(Palette::Green, "0", bb.expand_towards(-1.0, -1.0, -1.0), 70);
      scene.idle(15);
      scene.world().show_section(slab.clone(), Dir::Down);
      bb = Aabb::of(util.at(2, 1, 2));
      scene.overlay().chase_bounding_box_outline(Palette::Green, "1", bb, 1);
      scene.overlay().chase_bounding_box_outline(Palette::Green, "1", bb.expand_towards(2.0, 0.0, 0.0), 55);
      scene.idle(15);
      bb = Aabb::of(util.at(1, 2, 2));
      scene.overlay().chase_bounding_box_outline(Palette::Green, "2", bb, 1);
      scene.overlay().chase_bounding_box_outline(Palette::Green, "2", bb.expand_towards(-1.0, 0.0, 0.0), 40);
      scene.overlay()
         .show_text(70)
         .text("Overlapping glue volumes will move together")
         .place_near_target()
         .colored(Palette::Green)
         .attach_key_frame()
         .point_at(util.block_surface(util.at(0, 2, 2), Dir::West));
      scene.idle(40);
      let mut cogs = scene.world()
         .make_section_independent(util.from_to(4, 1, 2, 3, 1, 2).add(util.from_to(1, 2, 2, 0, 2, 2)));
      scene.world().move_pulley(pulleyPos, -1.0, 20);
      scene.world().set_kinetic_speed(kinetics.clone(), -24.0);
      scene.world().move_section(contraption, util.of(0.0, 1.0, 0.0), 20);
      scene.world().move_section(cogs, util.of(0.0, 1.0, 0.0), 20);
      scene.idle(20);
      scene.world().set_kinetic_speed(kinetics.clone(), 0.0);
      scene.idle(10);
      scene.overlay()
         .show_outline(
            Palette::Green,
            cogs,
            util.from_to(4, 2, 2, 1, 2, 2).add(util.from_to(2, 3, 3, 2, 2, 3)).add(util.from_to(1, 3, 2, 0, 3, 2)),
            70
         );
      let mut brittles = scene.world().show_independent_section(lever.clone(), Dir::South);
      scene.world().move_section(brittles, util.of(0.0, 1.0, 0.0), 0);
      scene.idle(5);
      scene.world().show_section_and_merge(harvester.clone(), Dir::West, brittles);
      scene.idle(5);
      scene.world().show_section_and_merge(torch.clone(), Dir::East, brittles);
      scene.idle(25);
      scene.overlay()
         .show_text(80)
         .text("Blocks hanging on others usually do not require glue")
         .place_near_target()
         .colored(Palette::Blue)
         .attach_key_frame()
         .point_at(util.block_surface(util.at(1, 2, 2), Dir::North));
      scene.idle(80);
      scene.world().move_pulley(pulleyPos, 1.0, 20);
      scene.world().set_kinetic_speed(kinetics.clone(), 24.0);
      scene.world().move_section(cogs, util.of(0.0, -1.0, 0.0), 20);
      scene.world().move_section(brittles, util.of(0.0, -1.0, 0.0), 20);
      scene.world().move_section(contraption, util.of(0.0, -1.0, 0.0), 20);
      scene.idle(20);
      scene.world().set_kinetic_speed(kinetics.clone(), 0.0);
      scene.idle(10);
}

/// `AllCreatePonderScenes.register`, the `ChassisScenes` part.
pub fn register(r: &mut Registry) {
      r.for_components(&["linear_chassis", "secondary_linear_chassis"])
         .add_story_board("chassis/linear_group", linear_group, &[CONTRAPTION_ASSEMBLY])
         .add_story_board("chassis/linear_attachment", linear_attachement, &[]);
      r.for_components(&["radial_chassis"]).add_story_board("chassis/radial", radial, &[CONTRAPTION_ASSEMBLY]);
      r.for_components(&["super_glue"]).add_story_board("super_glue", super_glue, &[CONTRAPTION_ASSEMBLY]);
}
