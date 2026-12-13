//! Create's `EjectorScenes` (P4b), transliterated (see `status/p3.md`).
#![allow(non_snake_case, unused_mut, unused_variables, unused_imports, unused_parens, clippy::all)]

use crate::ponder::prelude::*;
use crate::ponder::builder::{flip_dir, fluid_particle, jitter, pipe_axis_state, simple_particle};

pub fn ejector(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("weighted_ejector", "Using Weighted Ejectors");
      scene.configure_base_plate(0, 0, 5);
      scene.show_base_plate();
      let mut ejectorPos = util.at(4, 1, 2);
      let mut ejectorS = util.position_at(ejectorPos);
      let mut targetPos = util.at(0, 1, 2);
      let mut targetS = util.position_at(targetPos);
      scene.world().set_block(targetPos, State::new("create:andesite_casing"), false);
      scene.idle(5);
      scene.world().show_section(targetS.clone(), Dir::Down);
      scene.idle(10);
      let mut asStack = item("create:weighted_ejector");
      scene.overlay().show_controls(util.top_of(targetPos), Pointing::Down, 50).right_click().while_sneaking().with_item(asStack.clone());
      scene.idle(7);
      let mut slot = new_slot();
      scene.overlay().chase_bounding_box_outline(Palette::Output, slot, Aabb::of(targetPos), 160);
      scene.overlay()
         .show_text(70)
         .attach_key_frame()
         .colored(Palette::Output)
         .text("Sneak and Right-Click holding an Ejector to select its target location")
         .point_at(util.block_surface(targetPos, Dir::West))
         .place_near_target();
      scene.idle(80);
      scene.overlay().show_controls(util.top_of(ejectorPos), Pointing::Down, 50).right_click().with_item(asStack.clone());
      scene.idle(7);
      scene.world().set_kinetic_speed(ejectorS.clone(), 0.0);
      // `State` RETRACTING with `ForceAngle` 1: the lid starts up and winds down.
      scene.world().ejector_state(ejectorS.clone(), "RETRACTING");
      scene.world().show_section(ejectorS.clone(), Dir::Down);
      scene.idle(10);
      scene.overlay()
         .show_text(60)
         .colored(Palette::Output)
         .text("The placed ejector will now launch objects to the marked location")
         .point_at(util.block_surface(ejectorPos, Dir::West))
         .place_near_target();
      scene.idle(70);
      slot = new_slot();
      let mut bb = Aabb::of(offset(ejectorPos, Dir::West, 1));
      scene.overlay().chase_bounding_box_outline(Palette::Output, slot, bb, 20);
      scene.idle(10);
      scene.overlay().chase_bounding_box_outline(Palette::Green, slot, bb.expand_towards(-15.0, 15.0, 0.0), 100);
      scene.idle(10);
      scene.overlay()
         .show_text(60)
         .attach_key_frame()
         .colored(Palette::Green)
         .text("A valid target can be at any height or distance within range")
         .point_at(util.block_surface(targetPos, Dir::West))
         .place_near_target();
      scene.idle(70);
      scene.overlay().chase_bounding_box_outline(Palette::Red, new_slot(), bb.move_by(-2.0, 0.0, -1.0), 60);
      scene.idle(10);
      scene.overlay()
         .show_text(50)
         .colored(Palette::Red)
         .text("They cannot however be off to a side")
         .point_at(util.block_surface(offset(offset(targetPos, Dir::North, 1), Dir::East, 1), Dir::West))
         .place_near_target();
      scene.idle(70);
      scene.overlay()
         .show_outline_with_text(util.position_at(offset(ejectorPos, Dir::West, 1)), 70)
         .colored(Palette::Output)
         .text("If no valid Target was selected, it will simply target the block directly in front")
         .place_near_target();
      scene.idle(80);
      scene.world().show_section(util.position(3, 0, 5), Dir::Up);
      scene.world().show_section(util.from_to(4, 1, 5, 4, 1, 3), Dir::Down);
      scene.idle(12);
      scene.world().set_kinetic_speed(ejectorS.clone(), 32.0);
      scene.idle(10);
      scene.overlay()
         .show_text(50)
         .attach_key_frame()
         .text("Supply Rotational Force in order to charge it up")
         .point_at(util.top_of_xyz(4, 1, 3))
         .place_near_target();
      scene.idle(60);
      let mut copperBlock = item("minecraft:copper_block");
      let mut copperIngot = item("minecraft:copper_ingot");
      scene.overlay().show_controls(vadd(util.top_of(ejectorPos), [0.5, 0.0, 0.0]), Pointing::Right, 30).with_item(copperBlock.clone());
      scene.idle(7);
      scene.world().create_item_on_belt_like(ejectorPos, Dir::North, copperBlock.clone());
      scene.idle(20);
      scene.overlay().show_text(50).text("Items placed on the ejector cause it to trigger").point_at(util.top_of(ejectorPos)).place_near_target();
      scene.idle(60);
      scene.world().discard_items();
      scene.world().hide_section(targetS.clone(), Dir::South);
      scene.idle(15);
      scene.world().restore_blocks(targetS.clone());
      scene.world().show_section(targetS.clone(), Dir::South);
      scene.idle(10);
      scene.world().create_item_on_belt_like(targetPos, Dir::South, copperIngot.clone());
      scene.idle(20);
      scene.world().create_item_on_belt_like(ejectorPos, Dir::South, copperBlock.clone());
      scene.overlay()
         .show_text(60)
         .attach_key_frame()
         .text("If Inventories are targeted, the ejector will wait until there is space")
         .point_at(util.top_of(targetPos))
         .place_near_target();
      scene.idle(70);
      scene.effects().indicate_success(targetPos);
      scene.world().remove_items_from_belt(targetPos);
      scene.idle(40);
      scene.world().hide_section(targetS.clone(), Dir::North);
      scene.idle(15);
      scene.world().set_block(targetPos, State::new("create:andesite_casing"), false);
      scene.world().show_section(targetS.clone(), Dir::North);
      let mut input = vadd(util.block_surface(ejectorPos, Dir::West), [0.0, -0.125, 0.0]);
      let mut topOfSlot = vadd(input, [0.0, 0.125, 0.0]);
      scene.overlay().show_controls(topOfSlot, Pointing::Down, 60).right_click();
      scene.overlay().show_filter_slot_input_side(input, Dir::West, 80);
      scene.idle(10);
      scene.overlay()
         .show_text(80)
         .attach_key_frame()
         .text("Using the value panel, a required Stack Size can be configured")
         .point_at(vadd(input, [0.0, 0.0, 0.125]))
         .place_near_target();
      scene.world().modify_block_entity_nbt(ejectorS.clone(), move |nbt| put_int(nbt, "ScrollValue", 10));
      scene.idle(90);
      scene.world().show_section(util.from_to(5, 1, 0, 4, 1, 1), Dir::Down);
      scene.world().show_section(util.position(5, 0, 1), Dir::Up);
      scene.idle(15);
      let mut beltPos = util.at(4, 1, 0);
      scene.world().create_item_on_belt_like(beltPos, Dir::Up, copperBlock.clone());
      scene.overlay()
         .show_text(100)
         .text("It is now limited to this stack size, and only activates when its held stack reaches this amount")
         .point_at(util.top_of(ejectorPos))
         .place_near_target();

      for i in 0..4 {
         scene.idle(20);
         scene.world().create_item_on_belt_like(beltPos, Dir::Up, copperBlock.clone());
      }

      scene.idle(20);
      scene.world().create_item_on_belt_like(beltPos, Dir::Up, items(&copperBlock.id, 15));
      scene.idle(80);
      scene.world().hide_section(util.from_to(5, 1, 0, 4, 1, 1), Dir::Up);
      scene.world().hide_section(util.position(5, 0, 1), Dir::Down);
      scene.idle(30);
      scene.world().discard_items();
      scene.add_keyframe();
      let mut birb = scene.special().create_birb(vadd(util.top_of(ejectorPos), [0.0, -0.1875, 0.0]), ParrotPose::Flappy);
      scene.idle(15);
      scene.world().ejector_activate(ejectorPos);
      scene.special().move_parrot(birb, util.of(-2.0, 3.0, 0.0), 5);
      scene.special().rotate_parrot(birb, 0.0, 720.0, 0.0, 21);
      scene.idle(5);
      scene.special().move_parrot(birb, util.of(-1.0, 0.0, 0.0), 3);
      scene.idle(3);
      scene.special().move_parrot(birb, util.of(-0.75, -1.0, 0.0), 6);
      scene.idle(6);
      scene.special().move_parrot(birb, util.of(-0.25, -1.8125, 0.0), 12);
      scene.idle(15);
      scene.special().change_birb_pose(birb, ParrotPose::FaceCursor);
      scene.overlay()
         .show_text(80)
         .text("Mobs and Players will always trigger an Ejector when stepping on it")
         .point_at(util.top_of(targetPos))
         .place_near_target();
      scene.idle(50);
}

pub fn split_y(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("weighted_ejector_tunnel", "Splitting item stacks using Weighted Ejectors");
      let mut coverbelt = util.from_to(3, 1, 1, 2, 1, 0);
      scene.configure_base_plate(0, 0, 5);
      scene.world().show_section(util.layer(0), Dir::Up);
      scene.idle(5);
      scene.world().show_section(util.from_to(4, 1, 5, 0, 1, 3), Dir::Down);
      scene.idle(5);
      scene.world().show_section(util.position(2, 2, 3), Dir::Down);
      scene.idle(10);
      scene.world().show_section(util.position(2, 1, 2), Dir::South);
      scene.idle(5);
      scene.world().show_section(util.from_to(4, 1, 2, 3, 1, 2), Dir::South);
      scene.idle(10);
      let mut ejectorPos = util.at(2, 1, 2);
      scene.overlay()
         .show_text(80)
         .attach_key_frame()
         .text("Combined with Brass Tunnels, Ejectors can split item stacks by specific amounts")
         .point_at(util.top_of(ejectorPos))
         .place_near_target();
      scene.idle(90);
      let mut tunnel = util.at(2, 2, 3);
      scene.overlay().show_controls(util.top_of(tunnel), Pointing::Down, 80).show_icon(crate::ui::icons::I_TUNNEL_PREFER_NEAREST);
      scene.idle(10);
      scene.overlay().show_centered_scroll_input(tunnel, Dir::Up, 100);
      scene.idle(10);
      scene.overlay()
         .show_text(100)
         .attach_key_frame()
         .colored(Palette::Blue)
         .text("First, configure the Brass Tunnel to 'Prefer Nearest', in order to prioritize its side output")
         .point_at(util.top_of(tunnel))
         .place_near_target();
      scene.idle(110);
      let mut input = vsub(util.block_surface(ejectorPos, Dir::North), [0.0, 0.125, 0.0]);
      let mut topOfSlot = vadd(input, [0.0, 0.125, 0.0]);
      scene.overlay().show_filter_slot_input_side(input, Dir::North, 80);
      scene.idle(10);
      scene.overlay()
         .show_text(80)
         .attach_key_frame()
         .text("The Stack Size set on the Ejector now determines the amount to be split off")
         .point_at(topOfSlot)
         .place_near_target();
      scene.world().modify_block_entity_nbt(util.position(2, 1, 2), move |nbt| put_int(nbt, "ScrollValue", 10));
      scene.idle(90);
      scene.overlay().show_controls(util.top_of(util.at(4, 1, 3)), Pointing::Down, 20).with_item(item("minecraft:copper_ingot"));
      scene.world().show_section(coverbelt.clone(), Dir::South);
      scene.idle(7);
      scene.world().create_item_on_belt(util.at(4, 1, 3), Dir::Up, items("minecraft:copper_ingot", 64));
      scene.idle(40);
      scene.world().multiply_kinetic_speed(util.everywhere(), 0.0625);
      scene.overlay()
         .show_text(80)
         .attach_key_frame()
         .text("While a new stack of the configured size exits the side output...")
         .point_at(util.block_surface(util.at(2, 1, 1), Dir::West))
         .place_near_target();
      scene.idle(90);
      scene.overlay()
         .show_text(80)
         .text("...the remainder will continue on its path")
         .point_at(util.block_surface(util.at(0, 1, 3), Dir::Up))
         .place_near_target();
      scene.idle(90);
      scene.world().multiply_kinetic_speed(util.everywhere(), 16.0);
}

pub fn redstone(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("weighted_ejector_redstone", "Controlling Weighted Ejectors with Redstone");
      scene.configure_base_plate(0, 0, 5);
      scene.world().show_section(util.layer(0), Dir::Up);
      scene.idle(5);
      scene.world().show_section(util.from_to(4, 1, 3, 4, 1, 5), Dir::Down);
      scene.idle(5);
      scene.world().show_section(util.from_to(0, 1, 2, 0, 2, 2), Dir::Down);
      scene.idle(10);
      scene.world().show_section(util.position(4, 1, 2), Dir::South);
      scene.idle(5);
      let mut redstone = util.from_to(3, 1, 2, 2, 1, 2);
      scene.world().show_section(redstone.clone(), Dir::East);
      let mut ejectorPos = util.at(4, 1, 2);
      let mut topOf = util.top_of(offset(ejectorPos, Dir::Up, 2));
      let mut copper = item("minecraft:copper_ingot");

      for i in 0..3 {
         scene.world().create_item_entity(topOf, util.of(0.0, 0.1, 0.0), copper.clone());
         scene.idle(12);
         scene.world().discard_items();
         scene.world().create_item_on_belt_like(ejectorPos, Dir::Up, copper.clone());
         scene.idle(20);
         if (i == 1) {
            scene.world().toggle_redstone_power(redstone.clone());
            scene.effects().indicate_redstone(util.at(2, 1, 2));
            scene.world().modify_block_entity_nbt(util.position(4, 1, 2), move |nbt| put_bool(nbt, "Powered", true));
         }
      }

      scene.idle(10);
      scene.overlay()
         .show_text(60)
         .colored(Palette::Red)
         .attach_key_frame()
         .point_at(util.top_of(ejectorPos))
         .place_near_target()
         .text("When powered by Redstone, Ejectors will not activate");
      scene.idle(70);
      scene.world().toggle_redstone_power(redstone.clone());
      scene.idle(2);
      scene.world().modify_block_entity_nbt(util.position(4, 1, 2), move |nbt| put_bool(nbt, "Powered", false));
      scene.idle(5);
      scene.world().hide_section(redstone.clone(), Dir::West);
      scene.idle(30);
      let mut observer = scene.world().show_independent_section(util.position(4, 1, 1), Dir::South);
      scene.world().move_section(observer, util.of(0.5, 1.5, -0.5), 0);
      scene.world().rotate_section(observer, 0.0, -150.0, 0.0, 0);
      scene.idle(20);
      scene.world().move_section(observer, util.of(-0.5, -1.5, 0.5), 10);
      scene.world().rotate_section(observer, 0.0, 150.0, 0.0, 10);
      scene.world().show_section(util.position(4, 1, 0), Dir::South);
      let mut observerRedstone = util.from_to(4, 1, 1, 4, 1, 0);

      for ix in 0..6 {
         scene.world().create_item_entity(topOf, util.of(0.0, 0.1, 0.0), copper.clone());
         scene.idle(12);
         scene.world().discard_items();
         scene.world().create_item_on_belt_like(ejectorPos, Dir::Up, copper.clone());
         scene.idle(1);
         scene.world().toggle_redstone_power(observerRedstone.clone());
         scene.effects().indicate_redstone(util.at(4, 1, 1));
         scene.idle(3);
         scene.world().toggle_redstone_power(observerRedstone.clone());
         scene.idle(16);
         if (ix == 3) {
            scene.mark_as_finished();
         }

         if (ix == 1) {
            scene.overlay()
               .show_text(60)
               .attach_key_frame()
               .point_at(util.block_surface(util.at(4, 1, 1), Dir::North))
               .place_near_target()
               .text("Observers can detect when Ejectors activate");
         }
      }
}


pub fn register(r: &mut Registry) {
    r.for_components(&["weighted_ejector"])
        .add_story_board("weighted_ejector/eject", ejector, &[])
        .add_story_board("weighted_ejector/split", split_y, &[])
        .add_story_board("weighted_ejector/redstone", redstone, &[]);
}
