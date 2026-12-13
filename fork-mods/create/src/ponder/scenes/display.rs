//! Create's `DisplayScenes` (P4b), transliterated (see `status/p3.md`).
#![allow(non_snake_case, unused_mut, unused_variables, unused_imports, clippy::all)]

use crate::ponder::prelude::*;
use super::packager::DEFAULT_BOX;
use crate::ponder::builder::{flip_dir, fluid_particle, jitter, pipe_axis_state, simple_particle};

pub fn link(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("display_link", "Setting up Display Links");
      scene.configure_base_plate(0, 0, 5);
      scene.show_base_plate();
      let mut depotPos = util.at(3, 1, 1);
      let mut depot = util.position(3, 1, 1);
      let mut linkPos = util.at(2, 1, 1);
      let mut link = util.position_at(linkPos);
      let mut board = util.at(3, 2, 3);
      let mut fullBoard = util.from_to(3, 2, 3, 1, 1, 3);
      let mut largeCog = util.position(3, 0, 5);
      let mut smallCog = util.from_to(4, 1, 5, 4, 1, 3);
      let mut cuckoo = util.position(3, 2, 1);
      let mut stresso = util.position(3, 3, 1);
      let mut content = util.from_to(4, 4, 1, 3, 4, 1);
      let mut dirt = util.position(3, 5, 1);
      let mut lectern = util.position(2, 2, 4);
      let mut sign = util.position(2, 1, 4);
      let mut nixies = util.from_to(3, 3, 4, 1, 3, 4);
      scene.idle(15);
      scene.world().show_section(util.position(2, 1, 2), Dir::Down);
      scene.idle(10);
      scene.overlay()
         .show_text(70)
         .attach_key_frame()
         .text("Display Links can be used to visualise dynamic information")
         .point_at(util.block_surface(util.at(2, 1, 2), Dir::West))
         .place_near_target();
      scene.idle(60);
      scene.world().hide_section(util.position(2, 1, 2), Dir::Up);
      scene.idle(5);
      scene.world().show_section(largeCog.clone(), Dir::Up);
      scene.world().show_section(smallCog.clone(), Dir::West);
      scene.idle(5);
      scene.world().show_section(fullBoard.clone(), Dir::North);
      scene.idle(25);
      let mut target = util.of(3.5, 2.75, 3.25);
      scene.overlay().show_controls(target, Pointing::Right, 60).with_item(item("create:display_link")).right_click();
      scene.idle(6);
      scene.overlay().chase_bounding_box_outline(Palette::Output, link.clone(), Aabb::of(board).expand_towards(-2.0, -1.0, 0.0).deflate(0.0, 0.0, 0.1875), 60);
      scene.idle(35);
      scene.overlay()
         .show_text(70)
         .text("First, right-click the target display...")
         .point_at(vadd(target, [-1.0, 0.0, 0.0]))
         .colored(Palette::Output)
         .attach_key_frame()
         .place_near_target();
      scene.idle(60);
      scene.world().show_section(depot.clone(), Dir::Down);
      scene.idle(10);
      scene.world().show_section(link.clone(), Dir::East);
      scene.idle(20);
      scene.overlay()
         .show_outline_with_text(depot.clone(), 70)
         .text("...then attach it to the block to read from")
         .point_at(util.center_of(linkPos))
         .colored(Palette::Input)
         .place_near_target();
      scene.idle(60);
      let mut item = item("create:propeller");
      scene.world().create_item_on_belt_like(depotPos, Dir::South, item.clone());
      scene.idle(20);
      scene.overlay().show_controls(util.top_of(linkPos), Pointing::Down, 60).right_click();
      scene.idle(20);
      scene.overlay()
         .show_text(80)
         .text("Open the Interface to select and configure what is sent")
         .point_at(util.center_of(linkPos))
         .attach_key_frame()
         .place_near_target();
      scene.idle(80);
      scene.effects().indicate_success(linkPos);
      scene.world().set_display_board_text(board, 1, item.get_hover_name());
      scene.world().flash_display_link(linkPos);
      scene.idle(50);
      scene.world().remove_items_from_belt(depotPos);
      item = item("create:blaze_cake");
      scene.world().create_item_on_belt_like(depotPos, Dir::South, item.clone());
      scene.world().set_display_board_text(board, 1, item.get_hover_name());
      scene.world().flash_display_link(linkPos);
      scene.idle(20);
      scene.overlay()
         .show_text(80)
         .text("The display will now receive information from the link")
         .point_at(vadd(target, [-2.45, -0.5, 0.0]))
         .attach_key_frame()
         .place_near_target();
      scene.idle(30);
      scene.world().remove_items_from_belt(depotPos);
      item = item("create:display_board");
      scene.world().create_item_on_belt_like(depotPos, Dir::South, item.clone());
      scene.world().set_display_board_text(board, 1, item.get_hover_name());
      scene.world().flash_display_link(linkPos);
      scene.idle(50);
      scene.world().hide_section(depot.clone(), Dir::South);
      scene.idle(5);
      scene.world().set_display_board_text(board, 1, CommonComponents.EMPTY);
      scene.world().flash_display_link(linkPos);
      scene.idle(5);
      let mut dirtElement = scene.world().show_independent_section(dirt.clone(), Dir::South);
      scene.world().move_section(dirtElement, util.of(0.0, -4.0, 0.0), 0);
      scene.idle(25);
      scene.overlay()
         .show_outline_with_text(depot.clone(), 50)
         .text("Not every block can act as a source")
         .point_at(util.top_of(depotPos))
         .attach_key_frame()
         .colored(Palette::Red)
         .place_near_target();
      scene.idle(60);
      scene.world().hide_independent_section(dirtElement, Dir::South);
      scene.idle(10);
      let mut stressElement = scene.world().show_independent_section(stresso.clone(), Dir::South);
      scene.world().move_section(stressElement, util.of(0.0, -2.0, 0.0), 0);
      scene.idle(10);
      scene.world().set_display_board_text(board, 1, Component.literal("1024 ").append(CreateLang.translate_direct("generic.unit.stress")));
      scene.world().flash_display_link(linkPos);
      scene.idle(40);
      scene.world().hide_independent_section(stressElement, Dir::South);
      scene.idle(10);
      let mut chestElement = scene.world().show_independent_section(content.clone(), Dir::South);
      scene.world().move_section(chestElement, util.of(0.0, -3.0, 0.0), 0);
      scene.idle(10);
      scene.world().set_display_board_text(board, 1, Component.literal("418 ").append(item("minecraft:deepslate").get_hover_name()));
      scene.world().set_display_board_text(board, 2, Component.literal("14 ").append(item("create:cogwheel").get_hover_name()));
      scene.world().flash_display_link(linkPos);
      scene.idle(40);
      scene.world().hide_independent_section(chestElement, Dir::South);
      scene.idle(10);
      scene.overlay()
         .show_text(90)
         .text("Each compatible block provides unique information")
         .point_at(util.top_of(depotPos))
         .attach_key_frame()
         .colored(Palette::Green)
         .place_near_target();
      let mut cuckooElement = scene.world().show_independent_section(cuckoo.clone(), Dir::South);
      scene.world().move_section(cuckooElement, util.of(0.0, -1.0, 0.0), 0);
      scene.idle(10);
      scene.world().set_display_board_text(board, 1, Component.literal("6:00 ").append(CreateLang.translate_direct("generic.daytime.pm")));
      scene.world().set_display_board_text(board, 2, CommonComponents.EMPTY);
      scene.world().flash_display_link(linkPos);
      scene.idle(90);
      scene.world().hide_section(fullBoard.clone(), Dir::South);
      scene.world().hide_section(largeCog.clone(), Dir::Down);
      scene.world().hide_section(smallCog.clone(), Dir::East);
      scene.idle(10);
      let mut signElement = scene.world().show_independent_section(sign.clone(), Dir::South);
      scene.world().move_section(signElement, util.of(0.0, 0.0, -1.0), 0);
      scene.idle(10);
      scene.world().flash_display_link(linkPos);
      scene.idle(5);
      scene.world().hide_independent_section(signElement, Dir::South);
      scene.idle(10);
      let mut lecternElement = scene.world().show_independent_section(lectern.clone(), Dir::South);
      scene.world().move_section(lecternElement, util.of(0.0, -1.0, -1.0), 0);
      scene.idle(10);
      scene.world().flash_display_link(linkPos);
      scene.idle(5);
      scene.world().hide_independent_section(lecternElement, Dir::South);
      scene.idle(10);
      scene.overlay()
         .show_text(90)
         .text("The Display Link can work with several different displays")
         .point_at(util.block_surface(util.at(1, 1, 3), Dir::West))
         .attach_key_frame()
         .colored(Palette::Green)
         .place_near_target();
      let mut nixieElement = scene.world().show_independent_section(nixies.clone(), Dir::South);
      scene.world().move_section(nixieElement, util.of(0.0, -2.0, -1.0), 0);
      scene.idle(10);
      scene.world().flash_display_link(linkPos);
      scene.idle(60);
}

pub fn board(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("display_board", "Using Display Boards");
      scene.configure_base_plate(0, 0, 5);
      scene.show_base_plate();
      let mut largeCog = util.position(5, 0, 1);
      let mut cogs = util.from_to(4, 1, 1, 4, 1, 3);
      let mut depotPos = util.at(3, 1, 1);
      let mut depot = util.position(3, 1, 1);
      let mut linkPos = util.at(2, 1, 1);
      let mut link = util.position_at(linkPos);
      let mut board = util.at(3, 2, 3);
      let mut fullBoard = util.from_to(3, 2, 3, 1, 1, 3);
      scene.world().set_kinetic_speed(fullBoard.clone(), 0.0);
      scene.idle(15);

      for y in 1..=2 {
         for x in (1..=3).rev() {
            scene.world().show_section(util.position(x, y, 3), Dir::Down);
            scene.idle(2);
         }

         scene.idle(2);
      }

      scene.idle(10);
      scene.overlay()
         .show_text(70)
         .attach_key_frame()
         .text("Display Boards are a scalable alternative to the sign")
         .point_at(util.block_surface(util.at(1, 2, 3), Dir::West))
         .place_near_target();
      scene.idle(80);
      scene.rotate_camera_y(60.0);
      scene.idle(20);
      scene.world().show_section(cogs.clone(), Dir::Down);
      scene.world().show_section(largeCog.clone(), Dir::Up);
      scene.idle(10);
      scene.world().set_kinetic_speed(fullBoard.clone(), 32.0);
      scene.world().multiply_kinetic_speed(util.position(3, 1, 3), -1.0);
      scene.world().multiply_kinetic_speed(util.position(2, 2, 3), -1.0);
      scene.world().multiply_kinetic_speed(util.position(1, 1, 3), -1.0);
      scene.overlay()
         .show_text(50)
         .text("They require Rotational Force to operate")
         .point_at(util.block_surface(util.at(3, 1, 3), Dir::East))
         .attach_key_frame()
         .place_near_target();
      scene.idle(40);
      scene.rotate_camera_y(-60.0);
      scene.idle(20);
      let mut target = util.of(3.95, 2.75, 3.25);
      let mut clipboard = item("create:clipboard");
      clipboard.set(AllDataComponents.CLIPBOARD_CONTENT, ClipboardContent.EMPTY.set_type(ClipboardOverrides.ClipboardType.WRITTEN));
      scene.overlay().show_controls(target, Pointing::Right, 40).with_item(clipboard.clone()).right_click();
      scene.idle(6);
      scene.world().set_display_board_text(board, 0, Component.literal("Create"));
      scene.idle(25);
      scene.overlay()
         .show_text(50)
         .text("Static text can be applied using written Clipboards")
         .point_at(vadd(target, [-2.0, 0.0, 0.0]))
         .attach_key_frame()
         .place_near_target();
      scene.idle(80);
      scene.world().show_section(depot.clone(), Dir::Down);
      scene.idle(10);
      scene.world().show_section(link.clone(), Dir::East);
      scene.idle(15);
      scene.overlay().chase_bounding_box_outline(Palette::Input, depot.clone(), Aabb::of(linkPos).contract(-0.5, 0.0, 0.0), 60);
      scene.idle(5);
      scene.overlay().chase_bounding_box_outline(Palette::Output, link.clone(), Aabb::of(board).expand_towards(-2.0, -1.0, 0.0).deflate(0.0, 0.0, 0.1875), 60);
      scene.idle(20);
      scene.overlay()
         .show_text(70)
         .text("And dynamic text through the use of Display Links")
         .point_at(vadd(target, [-2.0, 0.0, 0.0]))
         .attach_key_frame()
         .colored(Palette::Output)
         .place_near_target();
      scene.idle(50);
      let mut item = item("create:propeller");
      scene.world().create_item_on_belt_like(depotPos, Dir::South, item.clone());
      scene.world().set_display_board_text(board, 1, item.get_hover_name());
      scene.world().flash_display_link(linkPos);
      scene.idle(50);
      scene.world().remove_items_from_belt(depotPos);
      item = item("create:blaze_cake");
      scene.world().create_item_on_belt_like(depotPos, Dir::South, item.clone());
      scene.world().set_display_board_text(board, 1, item.get_hover_name());
      scene.world().flash_display_link(linkPos);
      scene.idle(50);
      scene.world().remove_items_from_belt(depotPos);
      item = item("create:display_board");
      scene.world().create_item_on_belt_like(depotPos, Dir::South, item.clone());
      scene.world().set_display_board_text(board, 1, item.get_hover_name());
      scene.world().flash_display_link(linkPos);
      scene.idle(50);
      scene.overlay().show_controls(target, Pointing::Right, 40).with_item(item("minecraft:pink_dye")).right_click();
      scene.idle(6);
      scene.world().dye_display_board(board, 0, DyeColor.PINK);
      scene.idle(25);
      scene.overlay()
         .show_text(70)
         .text("Dyes can be applied to individual lines of the board")
         .point_at(vadd(target, [-2.0, 0.0, 0.0]))
         .attach_key_frame()
         .place_near_target();
      scene.idle(25);
      scene.overlay().show_controls(vadd(target, [0.0, -0.5, 0.0]), Pointing::Right, 40).with_item(item("minecraft:lime_dye")).right_click();
      scene.idle(6);
      scene.world().dye_display_board(board, 1, DyeColor.LIME);
      scene.idle(55);
      scene.overlay().show_controls(target, Pointing::Right, 40).right_click();
      scene.idle(6);
      scene.world().set_display_board_text(board, 0, CommonComponents.EMPTY);
      scene.idle(25);
      scene.overlay()
         .show_text(70)
         .text("Lines can be reset by clicking them with an empty hand")
         .point_at(vadd(target, [-2.0, 0.0, 0.0]))
         .attach_key_frame()
         .place_near_target();
      scene.idle(40);
}

pub fn redstone(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("display_link_redstone", "Redstone Control");
      scene.configure_base_plate(0, 0, 5);
      scene.show_base_plate();
      let mut depotPos = util.at(3, 1, 1);
      let mut depot = util.position(3, 1, 1);
      let mut linkPos = util.at(2, 1, 1);
      let mut link = util.position_at(linkPos);
      let mut board = util.at(3, 2, 3);
      let mut fullBoard = util.from_to(3, 2, 3, 1, 1, 3);
      let mut largeCog = util.position(3, 0, 5);
      let mut smallCog = util.from_to(4, 1, 5, 4, 1, 3);
      let mut redstone = util.from_to(1, 1, 1, 0, 1, 1);
      let mut leverPos = util.at(0, 1, 1);
      scene.world().show_section(largeCog.clone(), Dir::Up);
      scene.world().show_section(smallCog.clone(), Dir::West);
      scene.idle(5);
      scene.world().show_section(fullBoard.clone(), Dir::North);
      scene.idle(25);
      let mut target = util.of(3.5, 2.75, 3.25);
      scene.world().show_section(depot.clone(), Dir::Down);
      scene.idle(10);
      scene.world().show_section(link.clone(), Dir::East);
      scene.idle(10);
      scene.world().flash_display_link(linkPos);
      scene.world().set_display_board_text(board, 1, item("minecraft:calcite").get_hover_name());
      scene.idle(10);
      scene.world().show_section(redstone.clone(), Dir::East);
      scene.idle(20);
      scene.world().toggle_redstone_power(redstone.clone());
      scene.world().toggle_redstone_power(link.clone());
      scene.effects().indicate_redstone(leverPos);
      scene.idle(20);
      scene.overlay()
         .show_text(80)
         .colored(Palette::Red)
         .attach_key_frame()
         .point_at(util.top_of(linkPos))
         .place_near_target()
         .text("When powered by Redstone, Display Links stop sending updates");
      scene.idle(50);
      scene.world().remove_items_from_belt(depotPos);
      let mut item = item("minecraft:amethyst_block");
      scene.world().create_item_on_belt_like(depotPos, Dir::South, item.clone());
      scene.idle(20);
      scene.idle(30);
      scene.world().remove_items_from_belt(depotPos);
      item = item("minecraft:gold_block");
      scene.world().create_item_on_belt_like(depotPos, Dir::South, item.clone());
      scene.idle(50);
      scene.world().toggle_redstone_power(redstone.clone());
      scene.world().toggle_redstone_power(link.clone());
      scene.effects().indicate_redstone(leverPos);
      scene.idle(1);
      scene.world().flash_display_link(linkPos);
      scene.world().set_display_board_text(board, 1, item.get_hover_name());
      scene.idle(15);
      scene.overlay()
         .show_text(100)
         .colored(Palette::Green)
         .attach_key_frame()
         .point_at(vadd(target, [-2.45, -0.5, 0.0]))
         .place_near_target()
         .text("Once unpowered, the Timer is reset and new info is sent immediately");
      scene.idle(100);
      scene.world().hide_section(depot.clone(), Dir::South);
      scene.world().set_block(util.at(4, 1, 0), State::new("minecraft:redstone_block"), false);
      scene.idle(10);
      let mut redstoneBlock = scene.world().show_independent_section(util.position(4, 1, 0), Dir::South);
      scene.world().move_section(redstoneBlock, util.of(-1.0, 0.0, 1.0), 0);
      scene.idle(10);
      scene.world().flash_display_link(linkPos);
      scene.world().set_display_board_text(board, 1, CommonComponents.EMPTY);
      scene.idle(25);
      scene.overlay()
         .show_outline_with_text(depot.clone(), 80)
         .colored(Palette::Red)
         .attach_key_frame()
         .point_at(util.top_of(linkPos))
         .place_near_target()
         .text("Signals emitted from the source do not affect the Link");
      scene.idle(70);
}


pub fn register(r: &mut Registry) {
}
