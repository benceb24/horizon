//! Create's `StockLinkScenes` (P4b), transliterated (see `status/p3.md`).
#![allow(non_snake_case, unused_mut, unused_variables, unused_imports, unused_parens, clippy::all)]

use crate::ponder::prelude::*;
use super::packager::DEFAULT_BOX;
use crate::ponder::builder::{flip_dir, fluid_particle, jitter, pipe_axis_state, simple_particle};

pub fn stock_link(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("stock_link", "Logistics Networks and the Stock Link");
      scene.configure_base_plate(0, 0, 7);
      scene.world().show_section(util.layer(0), Dir::Up);
      let mut vault = util.from_to(4, 1, 4, 5, 2, 5);
      let mut chest = util.from_to(2, 1, 4, 2, 1, 5);
      let mut packager1 = util.at(4, 1, 3);
      let mut packager2 = util.at(2, 1, 3);
      let mut link1 = util.at(4, 2, 3);
      let mut link2 = util.at(2, 2, 3);
      let mut lever = util.at(1, 2, 2);
      let mut analog = util.at(1, 2, 3);
      let mut casing = util.position(1, 1, 3);
      let mut requester = util.from_to(5, 1, 1, 4, 1, 1);
      let mut seat = util.at(5, 1, 1);
      let mut ticker = util.at(4, 1, 1);
      let mut packager1S = util.position_at(packager1);
      let mut packager2S = util.position_at(packager2);
      let mut link1S = util.position_at(link1);
      let mut link2S = util.position_at(link2);
      scene.idle(10);
      let mut linkL = scene.world().show_independent_section(link2S.clone(), Dir::Down);
      scene.world().move_section(linkL, util.of(0.0, -1.0, 0.0), 0);
      scene.idle(25);
      scene.overlay()
         .show_text(70)
         .attach_key_frame()
         .text("When placed, Stock Links create a new stock network")
         .point_at(util.center_of(offset(link2, Dir::Down, 1)))
         .place_near_target();
      scene.idle(80);
      let mut linkItem = item("create:stock_link");
      scene.overlay().show_controls(util.top_of(offset(link2, Dir::Down, 1)), Pointing::Down, 50).right_click().with_item(linkItem.clone());
      scene.idle(5);
      let mut bb1 = Aabb::of(offset(link2, Dir::Down, 1));
      scene.overlay().chase_bounding_box_outline(Palette::Blue, link2, bb1.deflate(0.45), 10);
      scene.idle(1);
      bb1 = bb1.deflate(0.0625).contract(0.0, 0.5, 0.0);
      scene.overlay().chase_bounding_box_outline(Palette::Blue, link2, bb1, 50);
      scene.idle(26);
      scene.overlay()
         .show_text(80)
         .text("Right-click an existing link before placing it to bind them")
         .attach_key_frame()
         .colored(Palette::Blue)
         .place_near_target()
         .point_at(util.center_of(offset(link2, Dir::Down, 1)));
      scene.idle(40);
      scene.world().show_section_and_merge(link1S.clone(), Dir::Down, linkL);
      scene.idle(20);
      scene.overlay().chase_bounding_box_outline(Palette::Green, link1, bb1.move_v(util.of(2.0, 0.0, 0.0)), 40);
      scene.overlay().chase_bounding_box_outline(Palette::Green, link2, bb1, 40);
      scene.overlay()
         .show_line(
            Palette::Green,
            vsub(util.center_of(offset(link1, Dir::Down, 1)), [0.0, 0.25, 0.0]),
            vsub(util.center_of(offset(link2, Dir::Down, 1)), [0.0, 0.25, 0.0]),
            40
         );
      scene.idle(60);
      scene.world().cycle_block_property(packager1, "linked");
      scene.world().cycle_block_property(packager2, "linked");
      scene.world().move_section(linkL, util.of(0.0, 1.25, 0.0), 15);
      scene.idle(10);
      scene.world().show_section(packager1S.clone(), Dir::North);
      scene.idle(2);
      scene.world().show_section(packager2S.clone(), Dir::North);
      scene.idle(5);
      scene.world().move_section(linkL, util.of(0.0, -0.25, 0.0), 10);
      scene.idle(10);
      scene.world().cycle_block_property(packager1, "linked");
      scene.world().cycle_block_property(packager2, "linked");
      scene.effects().indicate_success(packager1);
      scene.effects().indicate_success(packager2);
      scene.idle(40);
      scene.overlay()
         .show_text(100)
         .text("Stock-linked packagers make their inventory available to the network")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.of(2.0, 1.5, 3.0));
      scene.idle(40);
      scene.world().show_section(chest.clone(), Dir::North);
      scene.idle(5);
      scene.world().show_section(vault.clone(), Dir::North);
      scene.idle(20);
      scene.overlay().show_outline(Palette::Blue, link1, chest.clone(), 120);
      scene.overlay().show_outline(Palette::Blue, link2, vault.clone(), 120);
      scene.idle(30);
      scene.world().show_section(requester.clone(), Dir::Down);
      scene.idle(3);
      scene.special().create_birb(util.center_of(seat), ParrotPose::FacePointOfInterest);
      scene.idle(20);
      scene.overlay().show_outline(Palette::Blue, seat, util.position(4, 1, 1), 100);
      scene.overlay()
         .show_text(100)
         .text("Other components on the network can now find and request their items")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.center_of(util.at(4, 1, 1)));
      scene.idle(110);
      scene.effects().indicate_success(ticker);
      scene.idle(5);
      super::packager::link_effect(scene, link1);
      super::packager::packager_create(scene, packager1, item(DEFAULT_BOX));
      scene.idle(3);
      super::packager::link_effect(scene, link2);
      super::packager::packager_create(scene, packager2, item(DEFAULT_BOX));
      scene.idle(30);
      scene.overlay()
         .show_text(100)
         .text("On request, items from the inventories will be placed into packages")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.of(2.0, 1.5, 3.0));
      scene.idle(120);
      scene.overlay()
         .show_text(100)
         .text("Stock Link signals have unlimited range, but packages require transportation")
         .attach_key_frame()
         .colored(Palette::Blue)
         .place_near_target()
         .point_at(util.center_of(util.at(2, 2, 3)));
      scene.idle(110);
      scene.world().show_section(casing.clone(), Dir::East);
      scene.idle(10);
      let mut leverL = scene.world().show_independent_section(util.position_at(lever), Dir::Down);
      scene.world().move_section(leverL, util.of(0.0, 0.0, 1.0), 0);
      scene.idle(20);
      scene.world().toggle_redstone_power(util.from_to(1, 2, 2, 2, 2, 3));
      scene.effects().indicate_redstone(offset(link2, Dir::West, 1));
      scene.idle(10);
      scene.overlay().show_controls(util.center_of(link2), Pointing::Down, 40).with_item(item("minecraft:barrier"));
      scene.idle(20);
      scene.overlay()
         .show_text(80)
         .text("Full redstone power will stop a link from broadcasting")
         .attach_key_frame()
         .colored(Palette::Red)
         .place_near_target()
         .point_at(vadd(util.center_of(util.at(2, 2, 3)), [-0.25, 0.0, 0.0]));
      scene.idle(70);
      scene.world().toggle_redstone_power(util.from_to(1, 2, 2, 2, 2, 3));
      scene.idle(10);
      scene.world().hide_independent_section(leverL, Dir::South);
      scene.idle(10);
      let mut leverSelection = util.position_at(analog);
      scene.world().show_section(leverSelection.clone(), Dir::Down);
      scene.idle(20);
      scene.effects().indicate_redstone(analog);
      scene.world().toggle_redstone_power(util.position(2, 2, 3));

      for i in 0..10 {
         let mut state = i + 1;
         scene.world().modify_block_entity_nbt(leverSelection.clone(), move |nbt| put_int(nbt, "State", state));
         scene.idle(2);
      }

      scene.idle(20);
      scene.overlay()
         .show_text(100)
         .text("Analog power lowers the priority of a link, causing others to act first")
         .attach_key_frame()
         .colored(Palette::Red)
         .place_near_target()
         .point_at(vadd(util.center_of(util.at(2, 2, 3)), [-0.25, 0.0, 0.0]));
      scene.idle(80);
}


pub fn register(r: &mut Registry) {
    r.for_components(&["stock_link"]).add_story_board("high_logistics/stock_link", stock_link, &[]);
}
