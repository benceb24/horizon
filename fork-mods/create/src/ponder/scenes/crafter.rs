//! Create's `CrafterScenes`, transliterated call for call (see `status/p3.md`, `status/p4a.md`).

#![allow(non_snake_case, unused_mut, unused_variables, unused_assignments, unused_parens, clippy::all)]

use crate::ponder::prelude::*;

pub fn setup(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("mechanical_crafter", "Setting up Mechanical Crafters");
      scene.configure_base_plate(0, 0, 5);
      scene.world().show_section(util.layer(0), Dir::Up);
      scene.world().modify_kinetic_speed(util.everywhere(), |f| 1.5 * f);
      let mut redstone = util.from_to(3, 1, 0, 3, 1, 1);
      let mut kinetics = util.from_to(4, 1, 2, 4, 1, 5);
      let mut depotPos = util.at(0, 1, 2);
      let mut crafters = util.from_to(1, 1, 2, 3, 3, 2);
      scene.world().modify_blocks(crafters.clone(), |s| *s = s.clone().with("pointing", "down"), false);
      scene.world().set_kinetic_speed(crafters.clone(), 0.0);

      for y in 0..3 {
         for x in 0..3 {
            scene.world().show_section(util.position(if y == 1 { x + 1 } else { 3 - x }, y + 1, 2), Dir::Down);
            scene.idle(2);
         }
      }

      scene.overlay()
         .show_text(70)
         .text("An array of Mechanical Crafters can be used to automate any Crafting Recipe")
         .point_at(util.block_surface(util.at(1, 2, 2), Dir::West))
         .attach_key_frame()
         .place_near_target();
      scene.idle(80);
      scene.overlay()
         .show_controls(util.block_surface(util.at(2, 3, 2), Dir::North), Pointing::Right, 40)
         .right_click()
         .with_item(item("create:wrench"));
      scene.idle(7);
      scene.world().cycle_block_property(util.at(2, 3, 2), "pointing");
      scene.idle(10);
      scene.overlay()
         .show_text(50)
         .text("Using a Wrench, the Crafters' paths can be arranged")
         .point_at(util.block_surface(util.at(2, 3, 2), Dir::North))
         .attach_key_frame()
         .place_near_target();
      scene.idle(60);
      let mut positions = [util.at(3, 1, 2), util.at(2, 1, 2), util.at(1, 1, 2)];

      for pos in positions.clone() {
         scene.overlay().show_controls(util.block_surface(pos, Dir::North), Pointing::Right, 10).right_click().with_item(item("create:wrench"));
         scene.idle(7);
         scene.world().cycle_block_property(pos, "pointing");
         scene.idle(15);
      }

      scene.overlay()
         .show_text(100)
         .text("For a valid setup, all paths have to converge into one exit at any side")
         .point_at(vadd(util.block_surface(util.at(1, 1, 2), Dir::West), [0.0, 0.0, -0.5]))
         .colored(Palette::Green)
         .attach_key_frame()
         .place_near_target();
      scene.idle(60);

      for c in [
         (util.at(3, 3, 2), util.at(3, 2, 2)),
         (util.at(3, 2, 2), util.at(3, 1, 2)),
         (util.at(2, 3, 2), util.at(1, 3, 2)),
         (util.at(3, 1, 2), util.at(2, 1, 2)),
         (util.at(1, 3, 2), util.at(1, 2, 2)),
         (util.at(2, 2, 2), util.at(2, 1, 2)),
         (util.at(1, 2, 2), util.at(1, 1, 2)),
         (util.at(2, 1, 2), util.at(1, 1, 2)),
         (util.at(1, 1, 2), util.at(0, 1, 2))
      ] {
         scene.idle(5);
         let mut p1 = vadd(util.block_surface(c.0, Dir::North), [0.0, 0.0, -0.125]);
         let mut p2 = vadd(util.block_surface(c.1, Dir::North), [0.0, 0.0, -0.125]);
         let mut point = Aabb::new(p1, p1);
         let mut line = Aabb::new(p1, p2);
         scene.overlay().chase_bounding_box_outline(Palette::Green, p1, point, 2);
         scene.idle(1);
         scene.overlay().chase_bounding_box_outline(Palette::Green, p1, line, 30);
      }

      scene.world().show_section(util.position_at(depotPos), Dir::East);
      scene.idle(20);
      scene.overlay()
         .show_text(60)
         .text("The outputs will be placed into the inventory at the exit")
         .point_at(util.block_surface(util.at(0, 1, 2), Dir::North))
         .place_near_target();
      scene.idle(70);
      scene.rotate_camera_y(60.0);
      scene.idle(20);
      scene.world().show_section(kinetics.clone(), Dir::North);
      scene.overlay()
         .show_text(60)
         .text("Mechanical Crafters require Rotational Force to operate")
         .point_at(util.block_surface(util.at(4, 1, 2), Dir::North))
         .attach_key_frame()
         .place_near_target();
      scene.idle(8);
      scene.world().set_kinetic_speed(crafters.clone(), -48.0);
      scene.world()
         .multiply_kinetic_speed(
            util.position(3, 2, 2).add(util.position(2, 3, 2)).add(util.position(1, 2, 2)).add(util.position(2, 1, 2)),
            -1.0
         );
      scene.idle(55);
      scene.rotate_camera_y(-60.0);
      scene.idle(40);
      let mut planks = item("minecraft:oak_planks");
      scene.overlay().show_controls(util.block_surface(util.at(1, 3, 2), Dir::North), Pointing::Right, 40).right_click().with_item(planks.clone());
      scene.idle(7);
      scene.world().crafter_insert(util.at(1, 3, 2), planks.clone());
      scene.idle(10);
      scene.overlay()
         .show_text(50)
         .text("Right-Click the front to insert Items manually")
         .point_at(util.block_surface(util.at(1, 3, 2), Dir::North))
         .attach_key_frame()
         .place_near_target();
      scene.idle(60);
      let mut redstoneDust = item("minecraft:redstone");
      let mut iron = item("minecraft:iron_ingot");
      let mut cobble = item("minecraft:cobblestone");
      scene.world().set_crafting_result(util.at(1, 1, 2), item("minecraft:piston"));
      scene.world().crafter_insert(util.at(2, 3, 2), planks.clone());
      scene.idle(5);
      scene.world().crafter_insert(util.at(3, 3, 2), planks.clone());
      scene.idle(5);
      scene.world().crafter_insert(util.at(3, 2, 2), cobble.clone());
      scene.idle(5);
      scene.world().crafter_insert(util.at(2, 2, 2), iron.clone());
      scene.idle(5);
      scene.world().crafter_insert(util.at(1, 2, 2), cobble.clone());
      scene.idle(5);
      scene.world().crafter_insert(util.at(1, 1, 2), cobble.clone());
      scene.idle(5);
      scene.world().crafter_insert(util.at(2, 1, 2), redstoneDust.clone());
      scene.idle(5);
      scene.world().crafter_insert(util.at(3, 1, 2), cobble.clone());
      scene.overlay()
         .show_text(80)
         .attach_key_frame()
         .text("Once every slot of a path contains an Item, the crafting process will begin")
         .point_at(util.block_surface(util.at(1, 3, 2), Dir::West))
         .place_near_target();
      scene.idle(180);
      scene.world().remove_items_from_belt(depotPos);
      let mut stick = item("minecraft:stick");
      scene.world().set_crafting_result(util.at(1, 1, 2), item("minecraft:iron_pickaxe"));
      scene.world().crafter_insert(util.at(1, 3, 2), iron.clone());
      scene.idle(2);
      scene.world().crafter_insert(util.at(2, 3, 2), iron.clone());
      scene.idle(2);
      scene.world().crafter_insert(util.at(3, 3, 2), iron.clone());
      scene.idle(2);
      scene.world().crafter_insert(util.at(2, 2, 2), stick.clone());
      scene.idle(2);
      scene.world().crafter_insert(util.at(2, 1, 2), stick.clone());
      scene.world().show_section(redstone.clone(), Dir::South);
      scene.idle(10);
      scene.overlay()
         .show_text(90)
         .attach_key_frame()
         .colored(Palette::Red)
         .text("For recipes not fully occupying the crafter setup, the start can be forced using a Redstone Pulse")
         .point_at(util.block_surface(util.at(1, 2, 2), Dir::North))
         .place_near_target();
      scene.idle(100);
      scene.effects().indicate_redstone(util.at(3, 1, 0));
      scene.world().toggle_redstone_power(redstone.clone());
      scene.idle(20);
      scene.world().toggle_redstone_power(redstone.clone());
}

pub fn connect(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("mechanical_crafter_connect", "Connecting Inventories of Crafters");
      scene.configure_base_plate(0, 0, 5);
      scene.world().show_section(util.layer(0), Dir::Up);

      for y in 0..3 {
         for x in 0..2 {
            scene.world().show_section(util.position(if y == 1 { x + 1 } else { 2 - x }, y + 1, 2), Dir::Down);
            scene.idle(2);
         }
      }
      let mut depotPos = util.at(0, 1, 2);
      let mut funnel = util.from_to(4, 1, 5, 4, 1, 2).add(util.from_to(3, 2, 2, 3, 1, 2));
      let mut kinetics = util.position(3, 3, 2).add(util.from_to(3, 3, 3, 3, 1, 3));
      scene.idle(5);
      scene.world().show_section(kinetics.clone(), Dir::North);
      scene.idle(5);
      scene.world().show_section(util.position_at(depotPos), Dir::East);
      scene.idle(10);
      scene.world().show_section(funnel.clone(), Dir::West);
      scene.rotate_camera_y(60.0);
      let mut planks = item("minecraft:oak_planks");
      scene.world().create_item_on_belt(util.at(4, 1, 2), Dir::East, planks.clone());
      scene.idle(22);
      scene.world().crafter_insert(util.at(2, 2, 2), planks.clone());
      scene.world().remove_items_from_belt(util.at(3, 1, 2));
      scene.world().flap_funnel(util.at(3, 2, 2), false);
      scene.overlay()
         .show_outline_with_text(util.position(2, 2, 2), 70)
         .attach_key_frame()
         .place_near_target()
         .point_at(util.block_surface(util.at(2, 2, 2), Dir::North))
         .text("Items can be inserted to Crafters automatically");
      scene.idle(80);
      scene.rotate_camera_y(-180.0);
      scene.idle(40);
      let mut v = util.block_surface(util.at(2, 2, 2), Dir::West);
      let mut bb = Aabb::new(v, v).inflate(0.125, 0.5, 0.5);
      v = vadd(v, [0.0, 0.0, 0.5]);
      scene.overlay().chase_bounding_box_outline(Palette::White, new_slot(), bb, 45);
      scene.overlay().show_controls(v, Pointing::Left, 40).right_click().with_item(item("create:wrench"));
      scene.idle(7);
      scene.world().connect_crafter_invs(util.at(2, 2, 2), util.at(1, 2, 2));
      scene.idle(40);
      scene.overlay()
         .show_outline_with_text(util.from_to(2, 2, 2, 1, 2, 2), 70)
         .attach_key_frame()
         .place_near_target()
         .point_at(v)
         .text("Using the Wrench at their backs, Mechanical Crafter inputs can be combined");
      scene.idle(80);
      scene.overlay().show_controls(vadd(v, [0.0, 1.0, 0.0]), Pointing::Left, 20).right_click().with_item(item("create:wrench"));
      scene.idle(7);
      scene.world().connect_crafter_invs(util.at(2, 3, 2), util.at(1, 3, 2));
      scene.idle(20);
      scene.overlay().show_controls(vadd(v, [0.0, -1.0, 0.0]), Pointing::Left, 20).right_click().with_item(item("create:wrench"));
      scene.idle(7);
      scene.world().connect_crafter_invs(util.at(2, 1, 2), util.at(1, 1, 2));
      scene.idle(20);
      scene.overlay().show_controls(vadd(v, [0.5, -0.5, 0.0]), Pointing::Left, 20).right_click().with_item(item("create:wrench"));
      scene.idle(7);
      scene.world().connect_crafter_invs(util.at(2, 1, 2), util.at(2, 2, 2));
      scene.idle(10);
      scene.overlay().show_controls(vadd(v, [0.5, 0.5, 0.0]), Pointing::Left, 20).right_click().with_item(item("create:wrench"));
      scene.idle(7);
      scene.world().connect_crafter_invs(util.at(2, 2, 2), util.at(2, 3, 2));
      scene.idle(20);
      scene.rotate_camera_y(120.0);
      scene.idle(40);
      scene.overlay()
         .show_outline_with_text(util.from_to(1, 1, 2, 2, 3, 2), 70)
         .attach_key_frame()
         .place_near_target()
         .text("All connected Crafters can now be accessed by the same input location");
      scene.idle(60);
      scene.overlay().show_controls(util.center_of(util.at(4, 2, 2)), Pointing::Down, 40).with_item(planks.clone());
      scene.idle(7);
      scene.world().create_item_on_belt(util.at(4, 1, 2), Dir::East, items(&planks.id, 16));
      scene.idle(22);
      scene.world().remove_items_from_belt(util.at(3, 1, 2));
      let mut positions = [
         util.at(2, 3, 2), util.at(1, 3, 2), util.at(1, 2, 2), util.at(2, 1, 2), util.at(1, 1, 2)
      ];
      scene.world().set_crafting_result(util.at(1, 1, 2), items("minecraft:oak_door", 3));

      for pos in positions.clone() {
         scene.world().crafter_insert(pos, planks.clone());
         scene.idle(1);
      }
}

pub fn covers(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("mechanical_crafter_covers", "Covering slots of Mechanical Crafters");
      scene.configure_base_plate(0, 0, 5);
      scene.world().show_section(util.layer(0), Dir::Up);
      scene.world().set_block(util.at(2, 2, 2), State::new("minecraft:air"), false);
      let mut kinetics = util.from_to(3, 1, 2, 3, 1, 5);
      scene.world().set_kinetic_speed(util.from_to(1, 2, 2, 3, 1, 2), 0.0);
      scene.world().show_section(util.position(3, 2, 2), Dir::East);
      scene.idle(5);
      scene.world().show_section(util.position(2, 1, 2), Dir::Down);
      scene.idle(5);
      scene.world().show_section(util.position(1, 2, 2), Dir::West);
      scene.idle(5);
      let mut iron = item("minecraft:iron_ingot");
      scene.world().crafter_insert(util.at(3, 2, 2), iron.clone());
      scene.idle(5);
      scene.world().crafter_insert(util.at(2, 1, 2), iron.clone());
      scene.idle(5);
      scene.world().crafter_insert(util.at(1, 2, 2), iron.clone());
      scene.idle(5);
      let mut emptyCrafter = util.position(2, 2, 2);
      scene.overlay()
         .show_outline_with_text(emptyCrafter.clone(), 90)
         .attach_key_frame()
         .colored(Palette::Red)
         .text("Some recipes will require additional Crafters to bridge gaps in the path")
         .place_near_target();
      scene.idle(70);
      scene.world().restore_blocks(emptyCrafter.clone());
      scene.world().set_crafting_result(util.at(2, 2, 2), item("minecraft:bucket"));
      scene.world().show_section(emptyCrafter.clone(), Dir::Down);
      scene.idle(10);
      scene.world().show_section(util.position(2, 3, 2), Dir::Down);
      scene.world().show_section(kinetics.clone(), Dir::North);
      scene.idle(5);
      scene.world().set_kinetic_speed(util.from_to(3, 1, 2, 1, 2, 2), -32.0);
      scene.world().set_kinetic_speed(util.position(3, 1, 2).add(emptyCrafter.clone()), 32.0);
      scene.idle(20);
      scene.overlay()
         .show_text(90)
         .attach_key_frame()
         .colored(Palette::Green)
         .point_at(util.block_surface(util.at(2, 2, 2), Dir::North))
         .text("Using Slot Covers, Crafters can be set to act as an Empty Slot in the arrangement")
         .place_near_target();
      scene.idle(100);
      scene.overlay()
         .show_controls(vadd(util.block_surface(util.at(2, 2, 2), Dir::North), [0.5, 0.0, 0.0]), Pointing::Right, 50)
         .with_item(item("create:crafter_slot_cover"))
         .right_click();
      scene.idle(7);
      scene.world().modify_block_entity_nbt(emptyCrafter.clone(), |nbt| put_bool(nbt, "Cover", true));
      scene.idle(130);
      scene.overlay()
         .show_controls(util.block_surface(util.at(2, 3, 2), Dir::West), Pointing::Left, 40)
         .with_item(item("minecraft:bucket"));
      scene.idle(50);
      scene.world().show_section(util.position(4, 2, 2), Dir::Down);
      scene.world().connect_crafter_invs(util.at(3, 2, 2), util.at(2, 2, 2));
      scene.idle(5);
      scene.world().connect_crafter_invs(util.at(2, 1, 2), util.at(2, 2, 2));
      scene.idle(5);
      scene.world().connect_crafter_invs(util.at(1, 2, 2), util.at(2, 2, 2));
      scene.idle(10);
      scene.overlay()
         .show_outline_with_text(util.from_to(3, 2, 2, 1, 2, 2).add(util.position(2, 1, 2)), 80)
         .attach_key_frame()
         .point_at(util.block_surface(util.at(2, 2, 2), Dir::North))
         .text("Shared Inputs created with the Wrench at the back can also reach across covered Crafters")
         .place_near_target();
      scene.idle(60);
      let mut ingot = scene.world().create_item_entity(util.center_of_xyz(4, 4, 2), util.of(0.0, 0.2, 0.0), iron.clone());
      scene.idle(17);
      scene.world().discard_entity(ingot);
      scene.world().crafter_insert(util.at(3, 2, 2), iron.clone());
      ingot = scene.world().create_item_entity(util.center_of_xyz(4, 4, 2), util.of(0.0, 0.2, 0.0), iron.clone());
      scene.idle(17);
      scene.world().discard_entity(ingot);
      scene.world().crafter_insert(util.at(2, 1, 2), iron.clone());
      ingot = scene.world().create_item_entity(util.center_of_xyz(4, 4, 2), util.of(0.0, 0.2, 0.0), iron.clone());
      scene.idle(17);
      scene.world().discard_entity(ingot);
      scene.world().crafter_insert(util.at(1, 2, 2), iron.clone());
}

/// `AllCreatePonderScenes.register`, the `CrafterScenes` part.
pub fn register(r: &mut Registry) {
      r.for_components(&["mechanical_crafter"])
         .add_story_board("mechanical_crafter/setup", setup, &[])
         .add_story_board("mechanical_crafter/connect", connect, &[]);
      r.for_components(&["mechanical_crafter", "crafter_slot_cover"])
         .add_story_board("mechanical_crafter/covers", covers, &[]);
}
