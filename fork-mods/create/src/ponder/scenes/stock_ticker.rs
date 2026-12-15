//! Create's `StockTickerScenes` (P4b), transliterated (see `status/p3.md`).
#![allow(non_snake_case, unused_mut, unused_variables, unused_imports, unused_parens, clippy::all)]

use crate::ponder::prelude::*;
use super::packager::DEFAULT_BOX;
use crate::ponder::builder::{flip_dir, fluid_particle, jitter, pipe_axis_state, simple_particle};

pub fn stock_ticker(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("stock_ticker", "Ordering items with Stock tickers");
      scene.configure_base_plate(0, 0, 7);
      scene.scale_scene_view(0.925);
      scene.set_scene_offset_y(-0.5);
      scene.show_base_plate();
      let mut link1 = util.at(3, 3, 5);
      let mut link2 = util.at(5, 3, 5);
      let mut pack1 = util.at(3, 2, 5);
      let mut pack2 = util.at(5, 2, 5);
      let mut fun1 = util.at(3, 2, 4);
      let mut fun2 = util.at(5, 2, 4);
      let mut link1S = util.position_at(link1);
      let mut link2S = util.position_at(link2);
      let mut pack1S = util.position_at(pack1);
      let mut pack2S = util.position_at(pack2);
      let mut fun1S = util.position_at(fun1);
      let mut fun2S = util.position_at(fun2);
      let mut vault = util.from_to(4, 1, 6, 5, 3, 6);
      let mut chest = util.from_to(3, 1, 6, 3, 2, 6);
      let mut scaff2 = util.position(5, 1, 5);
      let mut scaff1 = util.position(3, 1, 5);
      let mut belt1 = util.from_to(6, 1, 4, 2, 1, 4);
      let mut cog1 = util.position(6, 1, 3);
      let mut largeCog1 = util.position(7, 0, 3);
      let mut cog2 = util.position(2, 1, 6);
      let mut largeCog2 = util.position(2, 0, 7);
      let mut belt2 = util.from_to(1, 1, 6, 1, 1, 1);
      let mut trapdoor = util.position(1, 1, 0);
      let mut cannon = util.position(2, 1, 3);
      let mut ticker = util.at(3, 1, 1);
      let mut tickerS = util.position(3, 1, 1);
      let mut seat = util.position(4, 1, 1);
      scene.idle(10);
      let mut linkL = scene.world().show_independent_section(link1S.clone(), Dir::Down);
      scene.world().move_section(linkL, util.of(0.0, -2.0, 0.0), 0);
      scene.idle(15);
      let mut linkItem = item("create:stock_ticker");
      scene.overlay().show_controls(util.top_of(offset(link1, Dir::Down, 2)), Pointing::Down, 50).right_click().with_item(linkItem.clone());
      scene.idle(5);
      let mut bb1 = Aabb::of(offset(link1, Dir::Down, 2));
      scene.overlay().chase_bounding_box_outline(Palette::Blue, link1, bb1.deflate(0.45), 10);
      scene.idle(1);
      bb1 = bb1.deflate(0.0625).contract(0.0, 0.5, 0.0);
      scene.overlay().chase_bounding_box_outline(Palette::Blue, link1, bb1, 50);
      scene.idle(26);
      scene.overlay()
         .show_text(100)
         .text("Right-click a Stock link before placement to connect to its network")
         .attach_key_frame()
         .colored(Palette::Blue)
         .place_near_target()
         .point_at(util.center_of(offset(link1, Dir::Down, 2)));
      scene.idle(40);
      scene.world().show_section(tickerS.clone(), Dir::Down);
      scene.idle(20);
      scene.overlay().chase_bounding_box_outline(Palette::Green, ticker, Aabb::of(ticker), 40);
      scene.overlay().chase_bounding_box_outline(Palette::Green, link1, bb1, 40);
      scene.overlay()
         .show_line(
            Palette::Green, vsub(util.center_of(ticker), [0.0, 0.25, 0.0]), vsub(util.center_of(offset(link1, Dir::Down, 2)), [0.0, 0.25, 0.0]), 40
         );
      scene.idle(60);
      scene.world().cycle_block_property(pack1, "linked");
      scene.world().cycle_block_property(pack2, "linked");
      scene.world().move_section(linkL, util.of(0.0, 2.25, 0.0), 15);
      scene.idle(5);
      scene.world().show_section(scaff1.clone(), Dir::North);
      scene.world().show_section(scaff2.clone(), Dir::North);
      scene.idle(8);
      scene.world().show_section(pack1S.clone(), Dir::North);
      scene.idle(2);
      scene.world().show_section(pack2S.clone(), Dir::North);
      scene.world().show_section(link2S.clone(), Dir::Down);
      scene.idle(2);
      scene.world().move_section(linkL, util.of(0.0, -0.25, 0.0), 10);
      scene.idle(10);
      scene.world().cycle_block_property(pack1, "linked");
      scene.world().cycle_block_property(pack2, "linked");
      scene.effects().indicate_success(pack1);
      scene.effects().indicate_success(pack2);
      scene.idle(15);
      scene.world().show_section(chest.clone(), Dir::North);
      scene.idle(2);
      scene.world().show_section(vault.clone(), Dir::North);
      scene.idle(10);
      scene.overlay().show_outline(Palette::Blue, link1, util.position(3, 2, 6), 120);
      scene.overlay().show_outline(Palette::Blue, link2, util.from_to(4, 2, 6, 5, 3, 6), 120);
      scene.idle(30);
      scene.overlay()
         .show_text(100)
         .text("Stock-linked packagers make their attached inventory available to the network")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.block_surface(util.at(3, 2, 5), Dir::West));
      scene.idle(110);
      scene.overlay().show_outline(Palette::Blue, ticker, tickerS.clone(), 40);
      scene.overlay()
         .show_text(80)
         .text("Stock tickers can order items from these inventories")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.center_of(ticker));
      scene.idle(90);
      scene.world().show_section(seat.clone(), Dir::West);
      scene.idle(10);
      scene.special().create_birb(util.center_of(offset(ticker, Dir::East, 1)), ParrotPose::FacePointOfInterest);
      let mut keeper = vadd(util.block_surface(offset(ticker, Dir::East, 1), Dir::West), [0.0, 0.5, 0.0]);
      scene.overlay()
         .show_text(80)
         .text("Seated mobs or blaze burners in front of it act as the Stock Keeper")
         .attach_key_frame()
         .place_near_target()
         .point_at(keeper);
      scene.idle(90);
      scene.overlay().show_controls(util.top_of(offset(ticker, Dir::East, 1)), Pointing::Down, 50).right_click();
      scene.idle(10);
      scene.overlay().show_text(80).text("Right-click the keeper to start ordering items").attach_key_frame().place_near_target().point_at(keeper);
      scene.idle(60);
      scene.effects().indicate_success(ticker);
      scene.idle(5);
      super::packager::link_effect(scene, link1);
      let mut box1 = item(DEFAULT_BOX);
      let mut box2 = item(DEFAULT_BOX);
      super::packager::packager_create(scene, pack1, box1.clone());
      scene.idle(3);
      super::packager::link_effect(scene, link2);
      super::packager::packager_create(scene, pack2, box2.clone());
      scene.idle(30);
      scene.overlay()
         .show_text(100)
         .text("When an order is submitted, the items will be placed into packages")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.center_of(util.at(3, 2, 5)));
      scene.idle(80);
      scene.world().show_section(largeCog1.clone(), Dir::Up);
      scene.world().show_section(largeCog2.clone(), Dir::Up);
      scene.idle(5);
      scene.world().show_section(cog1.clone(), Dir::Down);
      scene.world().show_section(cog2.clone(), Dir::Down);
      scene.idle(5);
      scene.world().show_section(belt1.clone(), Dir::Down);
      scene.world().show_section(belt2.clone(), Dir::East);
      scene.idle(10);
      scene.world().show_section(trapdoor.clone(), Dir::South);
      scene.idle(5);
      scene.world().show_section(fun1S.clone(), Dir::Down);
      scene.idle(5);
      scene.world().show_section(fun2S.clone(), Dir::Down);
      scene.idle(10);
      scene.world().create_item_on_belt(util.at(3, 1, 4), Dir::South, box1.clone());
      super::packager::packager_clear(scene, pack1);
      scene.idle(5);
      scene.world().create_item_on_belt(util.at(5, 1, 4), Dir::South, box2.clone());
      super::packager::packager_clear(scene, pack2);
      scene.idle(20);
      scene.overlay()
         .show_text(80)
         .text("From there, they can be transported to the request point")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.center_of(util.at(1, 1, 3)));
      scene.idle(110);
      scene.world().hide_section(largeCog2.clone(), Dir::Down);
      scene.world().hide_section(largeCog1.clone(), Dir::Down);
      scene.idle(2);
      scene.world().hide_section(belt1.clone(), Dir::North);
      scene.world().hide_section(belt2.clone(), Dir::West);
      scene.world().hide_section(cog2.clone(), Dir::West);
      scene.world().hide_section(cog1.clone(), Dir::North);
      scene.world().hide_section(trapdoor.clone(), Dir::West);
      scene.world().hide_section(fun1S.clone(), Dir::North);
      scene.world().hide_section(fun2S.clone(), Dir::North);
      scene.idle(30);
      let mut filterItem = item("create:attribute_filter");
      scene.overlay().show_controls(util.top_of(ticker), Pointing::Down, 100).right_click().with_item(filterItem.clone());
      scene.idle(10);
      scene.overlay()
         .show_text(100)
         .text("Using attribute or list filters, categories can be added to the item listings")
         .attach_key_frame()
         .colored(Palette::Blue)
         .place_near_target()
         .point_at(util.center_of(ticker));
      scene.idle(110);
      scene.overlay()
         .show_text(80)
         .text("Right-click the Stock ticker to open the category editor")
         .colored(Palette::Blue)
         .place_near_target()
         .point_at(util.center_of(ticker));
      scene.idle(100);
      scene.world().show_section(cannon.clone(), Dir::Down);
      scene.overlay()
         .show_text(80)
         .text("Stock tickers can also order blocks required for the schematicannon")
         .colored(Palette::Blue)
         .attach_key_frame()
         .place_near_target()
         .point_at(util.center_of(util.at(2, 1, 3)));
      scene.idle(100);
      let mut clipboardItem = item("create:clipboard");
      scene.overlay().show_controls(keeper, Pointing::Down, 100).right_click().with_item(clipboardItem.clone());
      scene.idle(10);
      scene.overlay()
         .show_text(80)
         .text("Simply hand the printed clipboard it generated to the Stock keeper")
         .colored(Palette::Blue)
         .place_near_target()
         .point_at(keeper);
      scene.idle(50);
}

pub fn stock_ticker_address(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("stock_ticker_address", "Addressing a Stock ticker order");
      scene.configure_base_plate(0, 0, 9);
      scene.scale_scene_view(0.875);
      scene.set_scene_offset_y(-1.0);
      scene.show_base_plate();
      let mut vault = util.from_to(6, 1, 6, 8, 3, 8);
      let mut pack = util.at(7, 2, 5);
      let mut link = util.at(7, 3, 5);
      let mut belt1 = util.from_to(8, 1, 4, 2, 1, 4).add(util.position(4, 2, 4));
      let mut belt2 = util.from_to(4, 1, 0, 3, 1, 3);
      let mut largeCog = util.position(2, 0, 9);
      let mut cog = util.from_to(3, 1, 5, 3, 1, 9);
      let mut frog = util.position(7, 1, 1);
      let mut postBox = util.from_to(6, 1, 2, 6, 2, 2);
      let mut seat = util.at(1, 1, 6);
      let mut tickerS = util.from_to(2, 1, 6, 2, 2, 6);
      let mut ticker = util.at(2, 2, 6);
      let mut funnel = util.position(7, 2, 4);
      let mut linkAndPackager = util.from_to(7, 1, 5, 7, 3, 5);
      let mut seatS = util.position(1, 1, 6);
      scene.idle(10);
      scene.world().show_section(vault.clone(), Dir::Down);
      scene.world().show_section(linkAndPackager.clone(), Dir::South);
      scene.idle(5);
      scene.world().show_section(tickerS.clone(), Dir::Down);
      scene.world().show_section(seatS.clone(), Dir::East);
      scene.idle(10);
      scene.special().create_birb(util.center_of(seat), ParrotPose::FacePointOfInterest);
      scene.idle(20);
      scene.overlay()
         .show_text(90)
         .text("When ordering items, a target address can be set in the request")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.center_of(ticker));
      scene.idle(100);
      scene.effects().indicate_success(ticker);
      super::packager::link_effect(scene, link);
      scene.overlay().show_text(40).colored(Palette::Green).text("→ Workshop").place_near_target().point_at(util.center_of(ticker));
      scene.idle(10);
      let mut box1 = item(DEFAULT_BOX);
      super::packager::packager_create(scene, pack, box1.clone());
      scene.idle(50);
      scene.overlay()
         .show_text(90)
         .text("This address will be on all packages created for the request")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.block_surface(pack, Dir::West));
      scene.idle(50);
      scene.world().show_section(belt1.clone(), Dir::West);
      scene.world().show_section(cog.clone(), Dir::West);
      scene.world().show_section(largeCog.clone(), Dir::Up);
      scene.idle(5);
      scene.world().show_section(belt2.clone(), Dir::South);
      scene.idle(45);
      scene.rotate_camera_y(-15.0);
      scene.idle(15);
      scene.overlay().show_controls(util.of(4.0, 2.825, 4.5), Pointing::Down, 60).with_item(item("create:package_filter"));
      scene.idle(10);
      scene.overlay().show_filter_slot_input(util.of(4.1, 2.825, 4.5), 50);
      scene.idle(30);
      scene.overlay()
         .show_text(70)
         .text("Using package filters, this can control where the packages will go")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.of(4.0, 2.825, 4.5));
      scene.idle(60);
      scene.world().show_section(funnel.clone(), Dir::Down);
      scene.idle(15);
      scene.world().create_item_on_belt(util.at(7, 1, 4), Dir::South, box1.clone());
      super::packager::packager_clear(scene, pack);
      scene.idle(15);
      scene.world().multiply_kinetic_speed(util.everywhere(), 0.03125);
      scene.idle(10);
      scene.overlay()
         .show_text(50)
         .text("→ Workshop")
         .colored(Palette::Output)
         .place_near_target()
         .point_at(util.block_surface(util.at(6, 2, 4), Dir::West));
      scene.overlay().show_text(50).colored(Palette::Blue).text("Workshop").place_near_target().point_at(util.of(4.0, 2.825, 4.5));
      scene.idle(60);
      scene.world().multiply_kinetic_speed(util.everywhere(), 32.0);
      scene.idle(60);
      super::packager::package_hops_off_belt(scene, util.at(2, 1, 4), Dir::West, box1.clone());
      scene.idle(40);
      scene.effects().indicate_success(ticker);
      super::packager::link_effect(scene, link);
      scene.overlay().show_text(40).colored(Palette::Green).text("→ Factory").place_near_target().point_at(util.center_of(ticker));
      scene.idle(10);
      let mut box2 = item(DEFAULT_BOX);
      super::packager::packager_create(scene, pack, box2.clone());
      scene.idle(20);
      scene.world().create_item_on_belt(util.at(7, 1, 4), Dir::South, box2.clone());
      super::packager::packager_clear(scene, pack);
      scene.idle(15);
      scene.world().multiply_kinetic_speed(util.everywhere(), 0.03125);
      scene.idle(10);
      scene.overlay()
         .show_text(30)
         .text("→ Factory")
         .colored(Palette::Output)
         .place_near_target()
         .point_at(util.block_surface(util.at(6, 2, 4), Dir::West));
      scene.overlay().show_text(30).colored(Palette::Blue).text("Workshop").place_near_target().point_at(util.of(4.0, 2.825, 4.5));
      scene.idle(40);
      scene.world().multiply_kinetic_speed(util.everywhere(), 32.0);
      scene.idle(90);
      super::packager::package_hops_off_belt(scene, util.at(4, 1, 0), Dir::North, box2.clone());
      scene.idle(5);
      scene.world().hide_section(belt1.clone(), Dir::West);
      scene.world().hide_section(cog.clone(), Dir::West);
      scene.world().hide_section(largeCog.clone(), Dir::Down);
      scene.world().hide_section(funnel.clone(), Dir::Up);
      scene.idle(5);
      scene.world().hide_section(belt2.clone(), Dir::North);
      scene.rotate_camera_y(15.0);
      scene.idle(15);
      let mut extrasL = scene.world().show_independent_section(postBox.clone(), Dir::Down);
      scene.world().move_section(extrasL, util.of(-3.0, 0.0, 2.0), 0);
      scene.idle(5);
      scene.world().show_section_and_merge(frog.clone(), Dir::Down, extrasL);
      scene.idle(20);
      scene.overlay()
         .show_text(100)
         .text("Aside from filters, Frogports and Postboxes have package routing abilities")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.block_surface(util.at(3, 2, 4), Dir::North));
      scene.idle(110);
      scene.overlay()
         .show_text(80)
         .text("Inspect them to find out more about their behaviour")
         .place_near_target()
         .point_at(util.block_surface(util.at(3, 2, 4), Dir::North));
      scene.idle(90);
}


pub fn register(r: &mut Registry) {
    r.for_components(&["stock_ticker"])
        .add_story_board("high_logistics/stock_ticker", stock_ticker, &[])
        .add_story_board("high_logistics/stock_ticker_address", stock_ticker_address, &[]);
}
