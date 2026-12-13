//! Create's `FunnelScenes`, transliterated call for call (see `status/p3.md`, `status/p4a.md`).

#![allow(non_snake_case, unused_mut, unused_variables, unused_assignments, unused_parens, clippy::all)]

use crate::ponder::prelude::*;

pub fn intro(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("funnel_intro", "Using funnels");
      scene.configure_base_plate(0, 1, 5);
      scene.world().show_section(util.layer(0), Dir::Up);
      scene.world().modify_kinetic_speed(util.everywhere(), |f| f / 2.0);
      scene.idle(10);
      let mut verticalFunnel = util.from_to(2, -1, 4, 2, 4, 4).add(util.from_to(1, 1, 4, 1, 4, 4));
      let mut beltFunnels = util.from_to(1, 2, 2, 3, 2, 2);
      let mut beltFunnelEnv = util.from_to(0, 1, 0, 5, 2, 2).substract(beltFunnels.clone());
      scene.world().show_section(beltFunnelEnv.clone(), Dir::Down);
      scene.idle(20);
      scene.world().show_section(beltFunnels.clone(), Dir::Down);
      let mut entryBeltPos = util.at(3, 1, 2);
      let mut exitBeltPos = util.at(1, 1, 2);
      let mut itemStack = item("create:brass_block");

      for i in 0..8 {
         scene.idle(8);
         scene.world().remove_items_from_belt(exitBeltPos);
         scene.world().flap_funnel(offset(exitBeltPos, Dir::Up, 1), false);
         if i == 2 {
            scene.rotate_camera_y(70.0);
         }

         if i < 6 {
            scene.world().create_item_on_belt(entryBeltPos, Dir::East, itemStack.clone());
         }
      }

      scene.rotate_camera_y(-70.0);
      scene.idle(10);
      let mut outputFunnel = util.position(1, 2, 4);
      scene.world().set_blocks(outputFunnel.clone(), State::new("minecraft:air"), false);
      scene.world().set_blocks(util.from_to(2, -1, 4, 2, 0, 4), State::new("create:andesite_casing"), true);
      let mut independentSection = scene.world().show_independent_section(verticalFunnel.clone(), Dir::Up);
      let mut topItemSpawn = util.center_of_xyz(2, 6, 4);
      let mut sideItemSpawn = vadd(util.center_of_xyz(1, 3, 4), [0.15, -0.45, 0.0]);
      let mut lastItemEntity: Option<Link> = None;

      for i in 0..4 {
         if let Some(l) = lastItemEntity {
            scene.world().discard_entity(l);
         }

         if i < 3 {
            lastItemEntity = Some(scene.world().create_item_entity(topItemSpawn, util.of(0.0, -0.4, 0.0), itemStack.clone()));
         }

         scene.idle(8);
      }

      scene.world().move_section(independentSection, util.of(0.0, 1.0, 0.0), 15);
      scene.idle(10);
      scene.world()
         .set_blocks(
            outputFunnel.clone(),
            (State::new("create:andesite_funnel").with("facing", "west"))
               .with("extracting", true),
            false
         );

      for i in 0..3 {
         scene.idle(8);
         scene.world().flap_funnel(util.at(1, 2, 4), false);
         scene.world().create_item_entity(sideItemSpawn, util.of(-0.05, 0.0, 0.0), itemStack.clone());
      }

      scene.idle(8);
      scene.overlay().show_text(360).text("Funnels are ideal for transferring items from and to inventories.").independent0();
      scene.mark_as_finished();
}

pub fn directionality(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("funnel_direction", "Direction of Transfer");
      scene.configure_base_plate(0, 0, 5);
      scene.world().show_section(util.layer(0), Dir::Up);
      scene.world().modify_kinetic_speed(util.everywhere(), |f| f / 2.0);
      scene.world().set_blocks(util.position(3, 1, 1), State::new("create:andesite_casing"), false);
      let mut topFunnel = util.at(3, 3, 2);
      let mut topFunnelSelection = util.position_at(topFunnel);
      let mut firstShow = util.from_to(3, 1, 2, 3, 2, 2);
      scene.idle(5);
      scene.world().show_section(firstShow.clone(), Dir::Down);
      scene.idle(15);
      let mut itemStack = item("create:brass_block");
      let mut topCenter = util.center_of(topFunnel);
      let mut topSide = util.block_surface(topFunnel, Dir::East);
      scene.world().show_section(topFunnelSelection.clone(), Dir::Down);
      scene.overlay().show_text(80).text("Placed normally, it pulls items from the inventory.").attach_key_frame().point_at(topCenter).place_near_target();
      scene.idle(45);
      let mut itemLink = scene.world().create_item_entity(topCenter, util.of(0.0, 0.25, 0.0), itemStack.clone());
      scene.idle(40);
      scene.world().discard_entity(itemLink);
      scene.world().hide_section(topFunnelSelection.clone(), Dir::Up);
      scene.idle(20);
      scene.world().modify_block(topFunnel, |s| *s = s.clone().with("extracting", false), false);
      scene.idle(5);
      scene.world().show_section(topFunnelSelection.clone(), Dir::Down);
      scene.overlay().show_controls(topCenter, Pointing::Down, 35).right_click().while_sneaking();
      scene.overlay().show_text(80).text("Placed while sneaking, it puts items into the inventory.").attach_key_frame().point_at(topCenter).place_near_target();
      scene.idle(45);
      itemLink = scene.world().create_item_entity(vadd(topCenter, [0.0, 3.0, 0.0]), util.of(0.0, -0.2, 0.0), itemStack.clone());
      scene.idle(10);
      scene.world().discard_entity(itemLink);
      scene.idle(45);
      scene.overlay().show_controls(topSide, Pointing::Right, 40).right_click().with_item(item("create:wrench"));
      scene.idle(10);
      scene.world().modify_block(topFunnel, |s| { let on = s.get("extracting") == Some("true"); s.set("extracting", if on { "false" } else { "true" }); }, true);
      scene.idle(10);
      scene.overlay().show_text(80).text("Using a wrench, the funnel can be flipped after placement.").attach_key_frame().point_at(topCenter).place_near_target();
      itemLink = scene.world().create_item_entity(topCenter, util.of(0.0, 0.25, 0.0), itemStack.clone());
      scene.idle(30);
      scene.overlay().show_controls(topSide, Pointing::Right, 40).right_click().with_item(item("create:wrench"));
      scene.idle(10);
      scene.world().modify_block(topFunnel, |s| { let on = s.get("extracting") == Some("true"); s.set("extracting", if on { "false" } else { "true" }); }, true);
      scene.idle(10);
      scene.world().discard_entity(itemLink);
      scene.idle(20);
      let mut sideFunnel = util.at(3, 2, 1);
      let mut sideFunnelSelection = util.from_to_at(offset(sideFunnel, Dir::Down, 1), sideFunnel);
      let mut sideCenter = util.center_of(sideFunnel);
      scene.world().modify_block(sideFunnel, |s| { let on = s.get("extracting") == Some("true"); s.set("extracting", if on { "false" } else { "true" }); }, false);
      scene.world().show_section(sideFunnelSelection.clone(), Dir::Down);
      scene.overlay().show_text(70).text("Same rules will apply for most orientations.").point_at(sideCenter).place_near_target();
      scene.idle(20);
      scene.world().flap_funnel(sideFunnel, true);
      itemLink = scene.world().create_item_entity(vsub(sideCenter, [0.0, 0.45, 0.0]), util.of(0.0, 0.0, -0.1), itemStack.clone());
      scene.idle(60);
      scene.world().hide_section(sideFunnelSelection.clone(), Dir::Up);
      scene.world().hide_section(topFunnelSelection.clone(), Dir::Up);
      scene.world().discard_entity(itemLink);
      scene.idle(20);
      let mut beltFunnelSetup = util.from_to(0, 1, 0, 2, 2, 5);
      let mut gearshiftAndLever = util.from_to(1, 1, 4, 1, 2, 4);
      let mut gearshiftedKinetics = util.from_to(1, 1, 2, 2, 1, 4);
      let mut topOfBeltFunnel = util.top_of_xyz(2, 2, 2);
      let mut beltPos = util.at(2, 1, 2);
      let mut cogPos = util.at(1, 1, 3);
      scene.world().show_section(beltFunnelSetup.clone(), Dir::Down);
      scene.overlay().show_text(140).text("Funnels on belts will extract/insert depending on its movement direction.").attach_key_frame().point_at(topOfBeltFunnel);
      scene.idle(15);

      for i in 0..2 {
         scene.world().create_item_on_belt(beltPos, Dir::East, itemStack.clone());
         scene.effects().rotation_direction_indicator(cogPos);
         scene.idle(50);
         scene.world().modify_blocks(gearshiftAndLever.clone(), |s| { let on = s.get("powered") == Some("true"); s.set("powered", if on { "false" } else { "true" }); }, false);
         scene.world().modify_kinetic_speed(gearshiftedKinetics.clone(), |f| -f);
         scene.effects().indicate_redstone(util.at(1, 2, 4));
         scene.effects().rotation_direction_indicator(cogPos);
         scene.idle(35);
         scene.world().remove_items_from_belt(beltPos);
         scene.world().flap_funnel(util.at(2, 2, 2), false);
         if i == 0 {
            scene.idle(50);
            scene.world().modify_blocks(gearshiftAndLever.clone(), |s| { let on = s.get("powered") == Some("true"); s.set("powered", if on { "false" } else { "true" }); }, false);
            scene.world().modify_kinetic_speed(gearshiftedKinetics.clone(), |f| -f);
            scene.effects().indicate_redstone(util.at(1, 2, 4));
         }
      }
}

pub fn compat(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("funnel_compat", "Funnel compatibility");
      scene.configure_base_plate(0, 0, 5);
      let mut sawFunnel = util.at(4, 2, 1);
      let mut depotFunnel = util.at(2, 2, 2);
      let mut drainFunnel = util.at(0, 2, 3);
      scene.world().show_section(util.layer(0), Dir::Up);
      let mut firstShow = util
         .layer(1)
         .add(util.position_at(offset(sawFunnel, Dir::South, 1)))
         .add(util.position_at(offset(depotFunnel, Dir::South, 1)))
         .add(util.position_at(offset(drainFunnel, Dir::South, 1)));
      scene.idle(5);
      scene.world().show_section(firstShow.clone(), Dir::Down);
      scene.idle(8);
      scene.overlay().show_text(360).text("Funnels should also interact nicely with a handful of other components.").attach_key_frame().independent(0);
      scene.idle(40);
      scene.world().show_section(util.position_at(sawFunnel), Dir::Down);
      scene.overlay().show_text(40).text("Vertical Saws").colored(Palette::Blue).place_near_target().point_at(util.center_of(offset(sawFunnel, Dir::Down, 1)));
      scene.idle(8);
      scene.world().create_item_on_belt_like(offset(sawFunnel, Dir::Down, 1), Dir::South, item("minecraft:oak_log"));
      scene.idle(40);
      scene.world().show_section(util.position_at(depotFunnel), Dir::Down);
      scene.overlay().show_text(40).text("Depots").colored(Palette::Blue).place_near_target().point_at(util.center_of(offset(depotFunnel, Dir::Down, 1)));
      scene.idle(8);
      scene.world().create_item_on_belt_like(offset(depotFunnel, Dir::Down, 1), Dir::South, item("minecraft:golden_pickaxe"));
      scene.idle(40);
      scene.world().show_section(util.position_at(drainFunnel), Dir::Down);
      scene.overlay().show_text(40).text("Item Drains").colored(Palette::Blue).place_near_target().point_at(util.center_of(offset(drainFunnel, Dir::Down, 1)));
      scene.idle(8);
      scene.world().create_item_on_belt_like(offset(drainFunnel, Dir::Down, 1), Dir::South, item("minecraft:water_bucket"));
      scene.idle(40);
      scene.mark_as_finished();
}

pub fn redstone(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("funnel_redstone", "Redstone control");
      scene.configure_base_plate(0, 0, 5);
      scene.world().show_section(util.layer(0), Dir::Up);
      scene.idle(5);
      scene.world().show_section(util.layers_from(1), Dir::Down);
      let mut itemStack = item("create:brass_block");
      let mut topItemSpawn = util.center_of_xyz(3, 6, 2);
      let mut lastItemEntity: Option<Link> = None;
      let mut lever = util.at(1, 2, 2);
      let mut redstone = util.at(2, 2, 2);
      let mut funnel = util.at(3, 2, 2);
      let mut redstoneBB = Aabb::of(funnel).inflate(-0.0625, -0.375, -0.0625).move_by(0.0, -0.3125, 0.0);

      for i in 0..4 {
         if let Some(l) = lastItemEntity {
            scene.world().discard_entity(l);
         }

         lastItemEntity = Some(scene.world().create_item_entity(topItemSpawn, util.of(0.0, -0.2, 0.0), itemStack.clone()));
         scene.idle(8);
         if i == 3 {
            scene.world().modify_block(lever, |s| { let on = s.get("powered") == Some("true"); s.set("powered", if on { "false" } else { "true" }); }, false);
            scene.world().modify_block(redstone, |s| *s = s.clone().with("power", 15), false);
            scene.world().modify_block(funnel, |s| { let on = s.get("powered") == Some("true"); s.set("powered", if on { "false" } else { "true" }); }, false);
            scene.effects().indicate_redstone(lever);
            scene.idle(4);
            scene.overlay().chase_bounding_box_outline(Palette::Red, funnel, redstoneBB, 80);
            scene.overlay()
               .show_text(80)
               .colored(Palette::Red)
               .text("Redstone power will prevent any funnel from acting")
               .point_at(util.block_surface(funnel, Dir::Down));
         } else {
            scene.idle(4);
         }
      }

      scene.idle(60);
}

pub fn brass(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("brass_funnel", "The Brass Funnel");
      scene.configure_base_plate(0, 0, 5);
      scene.world().show_section(util.layer(0), Dir::Up);
      scene.idle(5);
      let mut firstDepot = util.at(3, 1, 1);
      let mut secondDepot = util.at(1, 1, 1);
      let mut depots = util.from_to_at(firstDepot, secondDepot);
      let mut beltAndStuff = util.from_to(0, 1, 2, 4, 1, 2).add(util.from_to(0, 1, 3, 0, 2, 5));
      let mut withoutBelt = util.layers_from(1).substract(beltAndStuff.clone()).substract(depots.clone());
      scene.world().show_section(withoutBelt.clone(), Dir::Down);
      let mut independentSection = scene.world().show_independent_section(depots.clone(), Dir::Down);
      scene.world().move_section(independentSection, util.of(0.0, 0.0, 1.0), 0);
      let mut andesiteFunnel = util.at(3, 2, 2);
      let mut brassFunnel = util.at(1, 2, 2);
      let mut itemStack = item("create:brass_ingot");
      scene.idle(10);
      scene.overlay()
         .show_text(60)
         .text("Andesite Funnels can only ever extract single items.")
         .attach_key_frame()
         .point_at(util.top_of(andesiteFunnel))
         .place_near_target();
      scene.idle(10);
      scene.world().create_item_on_belt_like(offset(offset(andesiteFunnel, Dir::Down, 1), Dir::North, 1), Dir::South, itemStack.clone());
      scene.world().flap_funnel(andesiteFunnel, true);
      scene.idle(60);
      let mut filter = util.top_of(brassFunnel);
      scene.overlay().show_text(60).text("Brass Funnels can extract up to a full stack.").attach_key_frame().point_at(filter).place_near_target();
      scene.idle(10);
      scene.world().create_item_on_belt_like(offset(offset(brassFunnel, Dir::Down, 1), Dir::North, 1), Dir::South, items(&itemStack.id, 64));
      scene.world().flap_funnel(brassFunnel, true);
      scene.idle(60);
      filter = vadd(filter, [0.0, -0.3125, -0.09375]);
      scene.overlay().show_filter_slot_input_side(filter, Dir::North, 80);
      scene.overlay().show_controls(filter, Pointing::Down, 60).right_click();
      scene.idle(10);
      scene.overlay()
         .show_text(80)
         .text("The value panel allows for precise control over the extracted stack size.")
         .attach_key_frame()
         .point_at(filter)
         .place_near_target();
      scene.idle(90);
      scene.world().hide_independent_section(independentSection, Dir::North);
      scene.world().hide_section(util.position_at(brassFunnel), Dir::Up);
      scene.idle(20);
      scene.world().modify_block(brassFunnel, |s| { let on = s.get("shape") == Some("true"); s.set("shape", if on { "false" } else { "true" }); }, false);
      scene.world().show_section(util.position_at(brassFunnel), Dir::Down);
      scene.world().show_section(beltAndStuff.clone(), Dir::South);
      scene.idle(10);
      let mut dirt = item("minecraft:dirt");
      let mut gravel = item("minecraft:gravel");
      let mut emerald = item("minecraft:emerald");

      for i in 0..14 {
         if i < 12 {
            scene.world().create_item_on_belt(offset(andesiteFunnel, Dir::Down, 1), Dir::South, if i % 3 == 0 { dirt.clone() } else if i % 3 == 1 { gravel.clone() } else { emerald.clone() });
         }

         scene.idle(10);
         if i > 0 && (i < 3 || i % 3 == 0) {
            scene.world().remove_items_from_belt(offset(brassFunnel, Dir::Down, 1));
            scene.world().flap_funnel(brassFunnel, false);
         }

         // `modifyEntities(ItemEntity.class, e -> { if (e.getY() < 1) e.discard(); })`.
         scene.add_once(|p, _| p.entities.retain(|_, e| !(matches!(e.kind, crate::ponder::sim::EntityKind::Item { .. }) && e.pos[1] < 1.0)));
         if i == 2 {
            scene.overlay().show_filter_slot_input_side(filter, Dir::North, 40);
            scene.overlay().show_controls(filter, Pointing::Down, 60).right_click().with_item(emerald.clone());
            scene.idle(10);
            scene.overlay()
               .show_text(80)
               .text("Using items on the filter slot will restrict the funnel to only transfer matching stacks.")
               .attach_key_frame()
               .point_at(filter)
               .place_near_target();
            scene.world().set_filter_data(util.position_at(brassFunnel), emerald.clone());
         } else {
            scene.idle(10);
         }

         if i == 8 {
            scene.mark_as_finished();
         }
      }
}

pub fn transposer(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("funnel_transfer", "Direct transfer");
      scene.configure_base_plate(0, 0, 5);
      scene.world().show_section(util.layer(0), Dir::Up);
      scene.idle(5);
      let mut funnelPos = util.at(2, 2, 2);
      let mut funnelSelect = util.position_at(funnelPos);
      let mut rightChest = scene.world().show_independent_section(util.position(0, 2, 2), Dir::Down);
      let mut leftChest = scene.world().show_independent_section(util.position(4, 2, 2), Dir::Down);
      scene.world().move_section(rightChest, util.of(2.0, 1.0, 0.0), 0);
      scene.world().move_section(leftChest, util.of(-2.0, -1.0, 0.0), 0);
      scene.idle(5);
      scene.world().show_section(funnelSelect.clone(), Dir::Down);
      scene.idle(20);
      scene.overlay()
         .show_outline_with_text(funnelSelect.clone(), 40)
         .colored(Palette::Red)
         .text("Funnels cannot ever transfer between closed inventories directly.")
         .attach_key_frame()
         .place_near_target();
      scene.idle(50);
      scene.world().hide_section(funnelSelect.clone(), Dir::South);
      scene.idle(20);
      scene.world().set_blocks(funnelSelect.clone(), State::new("create:chute"), false);
      scene.world().show_section(funnelSelect.clone(), Dir::North);
      scene.idle(10);
      scene.overlay()
         .show_text(40)
         .colored(Palette::Green)
         .text("Chutes or Smart chutes might be more suitable for such purposes.")
         .attach_key_frame()
         .point_at(util.center_of(funnelPos))
         .place_near_target();
      scene.idle(50);
      scene.world().hide_section(funnelSelect.clone(), Dir::Up);
      scene.world().hide_independent_section(leftChest, Dir::Up);
      scene.world().hide_independent_section(rightChest, Dir::Up);
      scene.idle(20);
      let mut belt = util.layer(1);
      scene.world().set_blocks(funnelSelect.clone(), State::new("minecraft:air"), false);
      scene.world().show_section(belt.clone(), Dir::Down);
      scene.world().show_section(util.from_to(0, 2, 2, 4, 2, 2), Dir::Down);
      scene.overlay()
         .show_text(120)
         .colored(Palette::Green)
         .text("Same applies for horizontal movement. A mechanical belt should help here.")
         .point_at(util.top_of_xyz(1, 2, 2))
         .place_near_target();
      scene.mark_as_finished();
}

/// `AllCreatePonderScenes.register`, the `FunnelScenes` part.
pub fn register(r: &mut Registry) {
      r.for_components(&["brass_funnel"]).add_story_board("funnels/brass", brass, &[]);
      r.for_components(&["andesite_funnel", "brass_funnel"])
         .add_story_board("funnels/intro", intro, &[LOGISTICS])
         .add_story_board("funnels/direction", directionality, &[])
         .add_story_board("funnels/compat", compat, &[])
         .add_story_board("funnels/redstone", redstone, &[])
         .add_story_board("funnels/transposer", transposer, &[]);
      r.for_components(&["andesite_funnel"]).add_story_board("funnels/brass", brass, &[]);
}
