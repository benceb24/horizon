//! Create's `ChuteScenes`, transliterated call for call (see `status/p3.md`, `status/p4a.md`).

#![allow(non_snake_case, unused_mut, unused_variables, unused_assignments, unused_parens, clippy::all)]

use crate::ponder::prelude::*;

pub fn downward(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("chute", "Transporting Items downward via Chutes");
      scene.configure_base_plate(0, 0, 5);
      scene.scale_scene_view(0.9);
      scene.world().show_section(util.layer(0), Dir::Up);
      let mut top = scene.world().show_independent_section(util.from_to(3, 3, 3, 3, 4, 3), Dir::Down);
      let mut bottom = scene.world().show_independent_section(util.from_to(3, 2, 3, 3, 1, 3), Dir::Down);
      scene.world().move_section(bottom, util.of(-2.0, 0.0, -1.0), 0);
      scene.world().move_section(top, util.of(0.0, 0.0, -1.0), 0);
      scene.idle(20);
      let mut stack = item("minecraft:copper_block");
      scene.world().create_item_entity(util.center_of(util.at(3, 3, 2)), util.of(0.0, -0.1, 0.0), stack.clone());
      scene.idle(20);
      let mut remove = scene.world()
         .create_item_entity(util.center_of(util.at(1, 5, 2)), util.of(0.0, 0.1, 0.0), stack.clone());
      scene.idle(15);
      scene.world().discard_entity(remove);
      scene.overlay()
         .show_text(60)
         .attach_key_frame()
         .point_at(util.top_of(util.at(1, 2, 2)))
         .place_near_target()
         .text("Chutes can transport items vertically from and to inventories");
      scene.idle(70);
      scene.world().discard_items();
      scene.world().move_section(bottom, util.of(1.0, 0.0, 0.0), 10);
      scene.world().move_section(top, util.of(-1.0, 0.0, 0.0), 10);
      scene.idle(20);
      scene.overlay()
         .show_controls(util.block_surface(util.at(2, 3, 2), Dir::North), Pointing::Right, 40)
         .right_click()
         .with_item(item("create:wrench"));
      scene.idle(7);
      scene.world().modify_block(util.at(3, 3, 3), |s| *s = s.clone().with("shape", "window"), false);
      scene.overlay()
         .show_text(50)
         .attach_key_frame()
         .point_at(util.block_surface(util.at(2, 3, 2), Dir::West))
         .place_near_target()
         .text("Using the Wrench, a window can be created");
      scene.idle(60);
      scene.overlay()
         .show_controls(util.block_surface(util.at(2, 2, 2), Dir::North), Pointing::Right, 40)
         .right_click()
         .with_item(item("create:industrial_iron_block"));
      scene.idle(7);
      scene.world().modify_block(util.at(3, 2, 3), |s| *s = s.clone().with("shape", "encased"), false);
      scene.overlay()
         .show_text(50)
         .point_at(util.block_surface(util.at(2, 2, 2), Dir::West))
         .place_near_target()
         .text("Using Industrial Iron Blocks, chutes can be encased");
      scene.idle(10);

      for i in 0..8 {
         scene.idle(10);
         scene.world().create_item_on_belt_like(util.at(3, 3, 3), Dir::Up, stack.clone());
      }

      scene.idle(20);
      scene.world().hide_independent_section(bottom, Dir::East);
      scene.world().hide_independent_section(top, Dir::East);
      scene.idle(15);
      scene.add_keyframe();
      scene.rotate_camera_y(-90.0);
      scene.world().modify_block(util.at(2, 2, 1), |s| *s = s.clone().with("shape", "normal"), false);
      scene.world().modify_block(util.at(2, 3, 2), |s| *s = s.clone().with("shape", "intersection"), false);
      scene.world().show_section(util.from_to(2, 1, 1, 2, 2, 1), Dir::Down);
      scene.idle(30);
      let mut chuteItem = item("create:chute");
      scene.overlay().show_controls(util.block_surface(util.at(2, 2, 1), Dir::South), Pointing::Left, 30).right_click().with_item(chuteItem.clone());
      scene.idle(7);
      scene.world().show_section(util.position(2, 3, 2), Dir::North);
      scene.world().restore_blocks(util.position(2, 2, 1));
      scene.idle(15);
      scene.idle(20);
      scene.overlay().show_controls(util.block_surface(util.at(2, 3, 2), Dir::South), Pointing::Left, 30).right_click().with_item(chuteItem.clone());
      scene.idle(7);
      scene.world().show_section(util.position(2, 4, 3), Dir::North);
      scene.idle(10);
      scene.world().restore_blocks(util.position(2, 3, 2));
      scene.idle(25);
      scene.overlay()
         .show_text(70)
         .attach_key_frame()
         .point_at(util.block_surface(util.at(2, 4, 3), Dir::West))
         .place_near_target()
         .text("Placing chutes targeting the side faces of another will make it diagonal");
      scene.idle(15);
      scene.rotate_camera_y(90.0);
      scene.idle(35);
      let mut side = Dir::North;

      for i in 0..3 {
         let n = side.normal();
         remove = scene.world()
            .create_item_entity(
               util.center_of(offset(util.at(2, 6, 3), side, 1)),
               vadd(util.of(0.0, 0.1, 0.0), [n[0] as f64 * -0.1, 0.0, n[2] as f64 * -0.1]),
               stack.clone()
            );
         scene.idle(12);
         scene.world().create_item_on_belt_like(util.at(2, 4, 3), Dir::Up, stack.clone());
         scene.world().discard_entity(remove);
         scene.idle(3);
         side = match side { Dir::North => Dir::East, Dir::East => Dir::South, Dir::South => Dir::West, _ => Dir::North };
      }

      scene.idle(10);
      scene.overlay().show_controls(util.block_surface(util.at(2, 1, 1), Dir::North), Pointing::Right, 50).with_item(stack.clone());
      scene.mark_as_finished();
}

pub fn upward(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("chute_upward", "Transporting Items upward via Chutes");
      scene.configure_base_plate(0, 0, 5);
      scene.scale_scene_view(0.9);
      scene.show_base_plate();
      let mut chute = util.from_to(1, 2, 2, 1, 4, 2);
      scene.world().set_blocks(chute.clone(), State::new("minecraft:air"), false);
      scene.world().show_section(util.position(1, 1, 2), Dir::Up);
      scene.idle(20);
      scene.world().restore_blocks(chute.clone());
      scene.world().show_section(chute.clone(), Dir::Down);
      scene.idle(20);
      scene.world().set_kinetic_speed(util.position(1, 1, 2), 0.0);
      let mut surface = util.block_surface(util.at(1, 2, 2), Dir::West);
      scene.overlay()
         .show_text(70)
         .text("Using Encased Fans at the top or bottom, a Chute can move items upward")
         .attach_key_frame()
         .point_at(surface)
         .place_near_target();
      scene.idle(80);
      scene.overlay()
         .show_controls(util.block_surface(util.at(1, 2, 2), Dir::North), Pointing::Right, 50)
         .with_item(item("create:goggles"));
      scene.overlay()
         .show_text(70)
         .text("Inspecting chutes with Engineers' Goggles reveals information about the movement direction")
         .attach_key_frame()
         .point_at(surface)
         .place_near_target();
      scene.idle(80);
      scene.world().show_section(util.from_to(2, 2, 2, 4, 1, 5).add(util.position(3, 0, 5)), Dir::Down);
      let mut stack = item("minecraft:copper_block");
      scene.world().create_item_on_belt(util.at(4, 1, 2), Dir::East, stack.clone());
      scene.idle(10);
      scene.rotate_camera_y(60.0);
      scene.overlay()
         .show_text(70)
         .text("On the 'blocked' end, items will have to be inserted/taken from the sides")
         .attach_key_frame()
         .point_at(vadd(util.center_of(util.at(3, 1, 2)), [0.0, 0.1875, 0.0]))
         .place_near_target();
      scene.idle(32);
      scene.world().flap_funnel(util.at(2, 2, 2), false);
      scene.world().remove_items_from_belt(util.at(2, 1, 2));
      scene.world().create_item_on_belt_like(util.at(1, 2, 2), Dir::East, stack.clone());
}

pub fn smart(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("smart_chute", "Filtering Items using Smart Chutes");
      scene.configure_base_plate(0, 0, 5);
      scene.scale_scene_view(0.9);
      let mut lever = util.from_to(0, 1, 2, 1, 3, 2);
      let mut smarty = util.at(2, 3, 2);
      scene.world().show_section(util.layer(0), Dir::Up);
      scene.idle(5);
      scene.world().show_section(util.from_to(2, 1, 2, 2, 2, 2), Dir::Down);
      scene.idle(10);
      scene.world().show_section(util.position(2, 3, 2), Dir::Down);
      scene.overlay()
         .show_text(60)
         .text("Smart Chutes are vertical chutes with additional control")
         .attach_key_frame()
         .point_at(util.block_surface(smarty, Dir::West))
         .place_near_target();
      scene.idle(70);
      let mut filter = vadd(util.block_surface(smarty, Dir::North), [0.0, 0.1875, 0.0]);
      scene.overlay().show_filter_slot_input_side(filter, Dir::North, 70);
      scene.idle(10);
      scene.rotate_camera_y(20.0);
      scene.overlay()
         .show_text(60)
         .text("Items in the filter slot specify what to extract or transfer")
         .attach_key_frame()
         .point_at(vadd(filter, [0.0, 0.0, 0.125]))
         .place_near_target();
      scene.idle(60);
      scene.world().show_section(util.position(2, 4, 2), Dir::Down);
      scene.idle(15);
      let mut copper = item("minecraft:iron_ingot");
      scene.overlay().show_controls(vadd(filter, [0.0, 0.125, 0.0]), Pointing::Down, 40).right_click().with_item(copper.clone());
      scene.idle(7);
      scene.world().set_filter_data(util.position_at(smarty), copper.clone());

      for i in 0..18 {
         scene.idle(10);
         scene.world().create_item_on_belt_like(util.at(2, 2, 2), Dir::Up, copper.clone());
         if i == 8 {
            scene.rotate_camera_y(-20.0);
            scene.overlay().show_controls(vadd(filter, [0.0, 0.125, 0.0]), Pointing::Down, 40).right_click();
            scene.overlay()
               .show_text(50)
               .text("Use the value panel to specify the extracted stack size")
               .attach_key_frame()
               .point_at(vadd(filter, [0.0, 0.0, 0.125]))
               .place_near_target();
         }

         if i == 13 {
            scene.world().show_section(lever.clone(), Dir::North);
         }
      }

      scene.world().toggle_redstone_power(lever.clone().add(util.position_at(smarty)));
      scene.effects().indicate_redstone(util.at(0, 3, 2));
      scene.overlay()
         .show_text(50)
         .text("Redstone power will prevent Smart Chutes from acting.")
         .attach_key_frame()
         .colored(Palette::Red)
         .point_at(util.block_surface(util.at(0, 2, 2), Dir::Up))
         .place_near_target();
      scene.idle(70);
      scene.world().toggle_redstone_power(lever.clone().add(util.position_at(smarty)));
      scene.mark_as_finished();

      for i in 0..8 {
         scene.idle(10);
         scene.world().create_item_on_belt_like(util.at(2, 2, 2), Dir::Up, copper.clone());
      }
}

/// `AllCreatePonderScenes.register`, the `ChuteScenes` part.
pub fn register(r: &mut Registry) {
      r.for_components(&["chute"])
         .add_story_board("chute/downward", downward, &[LOGISTICS])
         .add_story_board("chute/upward", upward, &[]);
      r.for_components(&["chute", "smart_chute"]).add_story_board("chute/smart", smart, &[]);
}
