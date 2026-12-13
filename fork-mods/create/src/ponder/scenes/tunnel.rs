//! Create's `TunnelScenes`, transliterated call for call (see `status/p3.md`, `status/p4a.md`).

#![allow(non_snake_case, unused_mut, unused_variables, unused_assignments, unused_parens, clippy::all)]

use crate::ponder::prelude::*;

pub fn andesite(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("andesite_tunnel", "Using Andesite Tunnels");
      scene.configure_base_plate(0, 0, 5);
      scene.world().cycle_block_property(util.at(2, 1, 2), "casing");
      scene.world().show_section(util.layer(0), Dir::Up);
      scene.idle(5);
      scene.world().show_section(util.from_to(4, 1, 5, 4, 1, 3), Dir::Down);
      scene.idle(5);
      scene.world().show_section(util.from_to(4, 1, 2, 0, 1, 2), Dir::South);
      scene.idle(10);
      let mut tunnels: Vec<Link> = Vec::new();

      for i in 0..3 {
         tunnels.push(scene.world().show_independent_section(util.position(1 + i, 2, 4), Dir::Down));
         scene.world().move_section(tunnels[i as usize], util.of(0.0, 0.0, -2.0), 0);
         scene.idle(4);
      }

      for i in 0..3 {
         scene.world().cycle_block_property(util.at(1 + i, 1, 2), "casing");
         scene.world()
            .modify_block_entity_nbt(
               util.position(1 + i, 1, 2), |nbt| put_string(nbt, "Casing", "ANDESITE")
            );
         scene.idle(4);
      }

      scene.overlay()
         .show_text(60)
         .attach_key_frame()
         .point_at(util.top_of(util.at(1, 2, 2)))
         .place_near_target()
         .text("Andesite Tunnels can be used to cover up your belts");
      scene.idle(70);

      for i in 0..3 {
         scene.world().cycle_block_property(util.at(1 + i, 1, 2), "casing");
         scene.world().hide_independent_section(tunnels[i as usize], Dir::Up);
         scene.idle(4);
      }

      scene.idle(10);
      scene.world().show_section(util.from_to(2, 1, 0, 0, 1, 1), Dir::South);
      scene.idle(10);
      scene.world().show_section(util.position(2, 2, 2), Dir::Down);
      scene.idle(10);
      scene.world().cycle_block_property(util.at(2, 1, 2), "casing");
      scene.overlay()
         .show_text(60)
         .attach_key_frame()
         .point_at(util.block_surface(util.at(2, 2, 2), Dir::North))
         .place_near_target()
         .text("Whenever an Andesite Tunnel has connections to the sides...");
      scene.idle(70);
      scene.overlay().show_controls(util.top_of(util.at(4, 1, 2)), Pointing::Down, 20).with_item(item("minecraft:copper_ingot"));
      scene.idle(7);
      scene.world().create_item_on_belt(util.at(4, 1, 2), Dir::Up, items("minecraft:copper_ingot", 64));
      scene.idle(40);
      scene.world().multiply_kinetic_speed(util.everywhere(), 0.0625);
      scene.overlay()
         .show_text(80)
         .attach_key_frame()
         .text("...they will split exactly one item off of any passing stacks")
         .point_at(util.block_surface(util.at(2, 1, 0), Dir::West))
         .place_near_target();
      scene.idle(90);
      scene.overlay()
         .show_text(80)
         .text("The remainder will continue on its path")
         .point_at(util.block_surface(util.at(0, 1, 2), Dir::Up))
         .place_near_target();
      scene.idle(90);
      scene.world().multiply_kinetic_speed(util.everywhere(), 16.0);
}

pub fn brass(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("brass_tunnel", "Using Brass Tunnels");
      scene.configure_base_plate(1, 0, 5);
      scene.world().cycle_block_property(util.at(3, 1, 2), "casing");
      scene.world().show_section(util.layer(0), Dir::Up);
      scene.idle(5);
      scene.world().show_section(util.from_to(5, 1, 5, 5, 1, 3), Dir::Down);
      scene.idle(5);
      scene.world().show_section(util.from_to(5, 1, 2, 1, 1, 2), Dir::South);
      scene.idle(10);
      let mut tunnels: Vec<Link> = Vec::new();

      for i in 0..3 {
         tunnels.push(scene.world().show_independent_section(util.position(2 + i, 2, 4), Dir::Down));
         scene.world().move_section(tunnels[i as usize], util.of(0.0, 0.0, -2.0), 0);
         scene.idle(4);
      }

      for i in 0..3 {
         scene.world().cycle_block_property(util.at(2 + i, 1, 2), "casing");
         scene.world()
            .modify_block_entity_nbt(
               util.position(2 + i, 1, 2), |nbt| put_string(nbt, "Casing", "BRASS")
            );
         scene.idle(4);
      }

      scene.overlay()
         .show_text(60)
         .attach_key_frame()
         .point_at(util.top_of(util.at(2, 2, 2)))
         .place_near_target()
         .text("Brass Tunnels can be used to cover up your belts");
      scene.idle(70);

      for i in 0..3 {
         scene.world().cycle_block_property(util.at(2 + i, 1, 2), "casing");
         scene.world().hide_independent_section(tunnels[i as usize], Dir::Up);
         scene.idle(4);
      }

      scene.idle(10);
      scene.world().show_section(util.from_to(3, 1, 0, 1, 1, 1), Dir::South);
      scene.idle(10);
      scene.world().show_section(util.position(3, 2, 2), Dir::Down);
      scene.idle(10);
      scene.world().cycle_block_property(util.at(3, 1, 2), "casing");
      scene.idle(10);
      let mut tunnelPos = util.at(3, 2, 2);

      for d in [Dir::South, Dir::West, Dir::North, Dir::East] {
         if d != Dir::South {
            let mut filter = get_tunnel_filter_vec(util, tunnelPos, d);
            scene.overlay().show_filter_slot_input_side(filter, d, 40);
            scene.idle(3);
         }
      }

      scene.overlay()
         .show_text(60)
         .attach_key_frame()
         .point_at(get_tunnel_filter_vec(util, tunnelPos, Dir::West))
         .place_near_target()
         .text("Brass Tunnels have filter slots on each open side");
      scene.idle(70);
      scene.rotate_camera_y(70.0);
      scene.idle(20);
      let mut tunnelFilterVec = get_tunnel_filter_vec(util, tunnelPos, Dir::East);
      scene.overlay().show_filter_slot_input_side(tunnelFilterVec, Dir::East, 10);
      scene.overlay()
         .show_text(60)
         .attach_key_frame()
         .point_at(tunnelFilterVec)
         .place_near_target()
         .text("Filters on inbound connections simply block non-matching items");
      let mut copper = item("minecraft:copper_ingot");
            scene.world().set_tunnel_filter(tunnelPos, Dir::East, Some(copper.clone()));
      scene.overlay().show_controls(tunnelFilterVec, Pointing::Down, 30).with_item(copper.clone());
      let mut zinc = item("create:zinc_ingot");
      scene.world().create_item_on_belt(util.at(5, 1, 2), Dir::East, zinc.clone());
      scene.idle(70);
      scene.world().multiply_kinetic_speed(util.everywhere(), -2.0);
      scene.idle(20);
      scene.rotate_camera_y(-70.0);
      scene.world().multiply_kinetic_speed(util.everywhere(), -0.5);
      scene.idle(20);
      scene.world().set_tunnel_filter(tunnelPos, Dir::East, None);
      tunnelFilterVec = get_tunnel_filter_vec(util, tunnelPos, Dir::North);
      scene.overlay().show_filter_slot_input_side(tunnelFilterVec, Dir::North, 40);
      tunnelFilterVec = get_tunnel_filter_vec(util, tunnelPos, Dir::West);
      scene.overlay().show_filter_slot_input_side(tunnelFilterVec, Dir::West, 40);
      scene.overlay()
         .show_text(60)
         .attach_key_frame()
         .point_at(tunnelFilterVec)
         .place_near_target()
         .text("Filters on outbound connections can be used to sort items by type");
      scene.idle(70);
      scene.overlay().show_controls(tunnelFilterVec, Pointing::Left, 30).with_item(copper.clone());
      scene.world().set_tunnel_filter(tunnelPos, Dir::West, Some(copper.clone()));
      scene.idle(4);
      tunnelFilterVec = get_tunnel_filter_vec(util, tunnelPos, Dir::North);
      scene.overlay().show_controls(tunnelFilterVec, Pointing::Right, 30).with_item(zinc.clone());
      scene.world().set_tunnel_filter(tunnelPos, Dir::North, Some(zinc.clone()));
      scene.world().multiply_kinetic_speed(util.everywhere(), 1.5);

      for i in 0..6 {
         scene.world().create_item_on_belt(util.at(5, 1, 2), Dir::East, if i % 2 == 0 { zinc.clone() } else { copper.clone() });
         scene.idle(12);
      }

      scene.idle(30);
      scene.world().set_tunnel_filter(tunnelPos, Dir::North, None);
      scene.world().set_tunnel_filter(tunnelPos, Dir::West, None);
      scene.idle(10);
      let mut tunnelTop = util.top_of(tunnelPos);
      scene.overlay().show_centered_scroll_input(tunnelPos, Dir::Up, 120);
      scene.overlay()
         .show_text(120)
         .attach_key_frame()
         .point_at(tunnelTop)
         .place_near_target()
         .text("Whenever a passing item has multiple valid exits, the distribution mode will decide how to handle it");

      for i in 0..3 {
         scene.idle(40);
         scene.world().create_item_on_belt(util.at(5, 1, 2), Dir::East, items("create:brass_ingot", 63));
      }

      scene.idle(30);
      scene.world().hide_section(util.position(3, 2, 2), Dir::Up);
      scene.idle(5);
      scene.world().hide_section(util.from_to(5, 1, 2, 1, 1, 0), Dir::Up);
      scene.idle(15);
      let mut newBelt = scene.world()
         .show_independent_section(util.from_to(3, 3, 2, 0, 3, 4).add(util.from_to(5, 3, 3, 4, 3, 3)), Dir::Down);
      scene.world().move_section(newBelt, util.of(0.0, -2.0, -1.0), 0);
      scene.idle(15);

      for i in 0..3 {
         scene.idle(4);
         scene.world().show_section_and_merge(util.position(3, 4, 2 + i), Dir::Down, newBelt);
      }

      scene.overlay()
         .show_outline_with_text(util.from_to(3, 1, 1, 3, 2, 3), 80)
         .attach_key_frame()
         .place_near_target()
         .text("Brass Tunnels on parallel belts will form a group");
      scene.idle(90);
      let mut item1 = item("minecraft:carrot");
      let mut item2 = item("minecraft:honey_bottle");
      let mut item3 = item("minecraft:sweet_berries");
      tunnelFilterVec = get_tunnel_filter_vec(util, tunnelPos, Dir::West);
      let mut newTunnelPos = offset(offset(tunnelPos, Dir::Up, 2), Dir::South, 1);
      scene.overlay().show_controls(vadd(tunnelFilterVec, [0.0, 0.0, -1.0]), Pointing::Right, 20).with_item(item1.clone());
      scene.world().set_tunnel_filter(offset(newTunnelPos, Dir::North, 1), Dir::West, Some(item1.clone()));
      scene.idle(4);
      scene.overlay().show_controls(tunnelFilterVec, Pointing::Down, 20).with_item(item2.clone());
      scene.world().set_tunnel_filter(newTunnelPos, Dir::West, Some(item2.clone()));
      scene.idle(4);
      scene.overlay().show_controls(vadd(tunnelFilterVec, [0.0, 0.0, 1.0]), Pointing::Left, 20).with_item(item3.clone());
      scene.world().set_tunnel_filter(offset(newTunnelPos, Dir::South, 1), Dir::West, Some(item3.clone()));
      scene.idle(30);
      scene.overlay().show_text(80).point_at(tunnelTop).place_near_target().text("Incoming Items will now be distributed across all connected exits");
      scene.idle(90);
      let mut beltPos = util.at(5, 3, 3);
      let mut m = util.of(0.0, 0.1, 0.0);
      let mut spawn = util.center_of(util.at(5, 3, 2));
      scene.world().create_item_entity(spawn, m, item1.clone());
      scene.idle(12);
      scene.world().create_item_on_belt(beltPos, Dir::Up, item1.clone());
      scene.world().discard_items();
      scene.world().create_item_entity(spawn, m, item2.clone());
      scene.idle(12);
      scene.world().create_item_on_belt(beltPos, Dir::Up, item2.clone());
      scene.world().discard_items();
      scene.world().create_item_entity(spawn, m, item3.clone());
      scene.idle(12);
      scene.world().create_item_on_belt(beltPos, Dir::Up, item3.clone());
      scene.world().discard_items();
      scene.idle(50);
      scene.world().show_section_and_merge(util.position(3, 5, 2), Dir::Down, newBelt);
      scene.overlay()
         .show_text(80)
         .point_at(util.block_surface(offset(offset(tunnelPos, Dir::Up, 1), Dir::North, 1), Dir::West))
         .place_near_target()
         .text("For this, items can also be inserted into the Tunnel block directly");
      scene.idle(20);
      beltPos = util.at(3, 3, 3);
      spawn = util.center_of(util.at(3, 5, 1));
      scene.world().create_item_entity(spawn, m, item1.clone());
      scene.idle(12);
      scene.world().create_item_on_belt(beltPos, Dir::East, item1.clone());
      scene.world().discard_items();
      scene.world().create_item_entity(spawn, m, item2.clone());
      scene.idle(12);
      scene.world().create_item_on_belt(beltPos, Dir::East, item2.clone());
      scene.world().discard_items();
      scene.world().create_item_entity(spawn, m, item3.clone());
      scene.idle(12);
      scene.world().create_item_on_belt(beltPos, Dir::East, item3.clone());
      scene.world().discard_items();
      scene.idle(30);
}

pub fn brass_modes(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("brass_tunnel_modes", "Distribution Modes of the Brass Tunnel");
      scene.configure_base_plate(0, 1, 5);
      let mut barrier = State::new("minecraft:barrier");
      scene.world().set_block(util.at(1, 1, 0), barrier.clone(), false);
      scene.world().show_section(util.layer(0), Dir::Up);
      scene.idle(5);
      scene.world().show_section(util.from_to(1, 1, 1, 5, 1, 5).add(util.from_to(3, 2, 5, 1, 2, 5)), Dir::Down);
      scene.idle(10);

      for i in 0..3 {
         scene.world().show_section(util.position(3 - i, 2, 3), Dir::Down);
         scene.idle(4);
      }

      let mut tunnelTop = util.top_of(util.at(2, 2, 3));
      scene.overlay().show_controls(tunnelTop, Pointing::Down, 80).right_click();
      scene.idle(7);
      scene.overlay().show_centered_scroll_input(util.at(2, 2, 3), Dir::Up, 120);
      scene.overlay().show_text(120).attach_key_frame().point_at(tunnelTop).place_near_target().text("The distribution behaviour of Brass Tunnels can be configured");
      scene.idle(130);
            let mut blockage = scene.world().show_independent_section(util.position(4, 1, 0), Dir::Up);
      scene.world().move_section(blockage, util.of(-3.0, 0.0, 0.0), 0);
      let mut modeVec = util.of(4.0, 2.5, 3.0);
      scene.overlay().show_controls(modeVec, Pointing::Right, 140).show_icon(crate::ui::icons::I_TUNNEL_SPLIT);
      let mut blockage2: Link = 0;

      for i in 0..32 {
         if i < 30 {
            scene.world().create_item_on_belt(util.at(1, 1, 5), Dir::East, items("minecraft:snowball", 12));
         }

         scene.idle(if i > 8 { 30 } else { 40 });
         if i == 0 {
            scene.overlay()
               .show_text(80)
               .attach_key_frame()
               .point_at(tunnelTop)
               .place_near_target()
               .text("'Split' will attempt to distribute the stack evenly between available outputs");
         }

         if i == 2 {
            scene.overlay()
               .show_text(60)
               .text("If an output is unable to take more items, it will be skipped")
               .point_at(util.block_surface(util.at(1, 1, 2), Dir::Up))
               .place_near_target()
               .colored(Palette::Green);
         }

         if i == 4 {
            scene.overlay().show_controls(modeVec, Pointing::Right, 140).show_icon(crate::ui::icons::I_TUNNEL_FORCED_SPLIT);
            scene.world()
               .modify_block_entity_nbt(util.position_at(util.at(1, 2, 3)), |nbt| put_int(nbt, "ScrollValue", 1));
         }

         if i == 5 {
            scene.overlay()
               .show_text(80)
               .attach_key_frame()
               .text("'Forced Split' will never skip outputs, and instead wait until they are free")
               .point_at(util.block_surface(util.at(1, 1, 2), Dir::Up))
               .place_near_target()
               .colored(Palette::Red);
            scene.idle(60);
            scene.world().move_section(blockage, util.of(-1.0, 0.0, 0.0), 10);
            scene.world().set_block(util.at(1, 1, 0), State::new("minecraft:air"), false);
            scene.world().multiply_kinetic_speed(util.everywhere(), 1.5);
         }

         if i == 7 {
            scene.world()
               .modify_block_entity_nbt(util.position_at(util.at(1, 2, 3)), |nbt| put_int(nbt, "ScrollValue", 2));
            scene.overlay().show_controls(modeVec, Pointing::Right, 140).show_icon(crate::ui::icons::I_TUNNEL_ROUND_ROBIN);
            scene.overlay()
               .show_text(80)
               .attach_key_frame()
               .point_at(tunnelTop)
               .place_near_target()
               .text("'Round Robin' keeps stacks whole, and cycles through outputs iteratively");
         }

         if i == 7 {
            scene.world().move_section(blockage, util.of(1.0, 0.0, 0.0), 10);
            scene.world().set_block(util.at(1, 1, 0), barrier.clone(), false);
         }

         if i == 13 {
            scene.overlay()
               .show_text(60)
               .text("Once Again, if an output is unable to take more items, it will be skipped")
               .place_near_target()
               .point_at(util.block_surface(util.at(1, 1, 2), Dir::Up))
               .colored(Palette::Green);
         }

         if i == 15 {
            scene.overlay().show_controls(modeVec, Pointing::Right, 140).show_icon(crate::ui::icons::I_TUNNEL_FORCED_ROUND_ROBIN);
            scene.world()
               .modify_block_entity_nbt(util.position_at(util.at(1, 2, 3)), |nbt| put_int(nbt, "ScrollValue", 3));
         }

         if i == 16 {
            scene.overlay()
               .show_text(50)
               .attach_key_frame()
               .place_near_target()
               .text("'Forced Round Robin' never skips outputs")
               .point_at(util.block_surface(util.at(1, 1, 2), Dir::Up))
               .colored(Palette::Red);
            scene.idle(30);
            scene.world().move_section(blockage, util.of(-1.0, 0.0, 0.0), 10);
            scene.world().set_block(util.at(1, 1, 0), State::new("minecraft:air"), false);
         }

         if i == 19 {
            scene.overlay().show_controls(modeVec, Pointing::Right, 140).show_icon(crate::ui::icons::I_TUNNEL_PREFER_NEAREST);
            scene.world()
               .modify_block_entity_nbt(util.position_at(util.at(1, 2, 3)), |nbt| put_int(nbt, "ScrollValue", 4));
            scene.world().move_section(blockage, util.of(1.0, 0.0, 0.0), 10);
            scene.world().set_block(util.at(1, 1, 0), barrier.clone(), false);
            scene.overlay()
               .show_text(70)
               .attach_key_frame()
               .text("'Prefer Nearest' prioritizes the outputs closest to the items' input location")
               .point_at(util.block_surface(util.at(1, 1, 2), Dir::Up))
               .place_near_target()
               .colored(Palette::Green);
         }

         if i == 21 {
            scene.world().set_block(util.at(2, 1, 0), State::new("minecraft:barrier"), false);
            blockage2 = scene.world().show_independent_section(util.position(4, 1, 0), Dir::Up);
            scene.world().move_section(blockage2, util.of(-2.0, 0.0, 0.0), 0);
         }

         if i == 25 {
            scene.world().hide_independent_section(blockage, Dir::Down);
            scene.world().set_block(util.at(1, 1, 0), State::new("minecraft:air"), false);
            scene.world().hide_independent_section(blockage2, Dir::Down);
            scene.world().set_block(util.at(2, 1, 0), State::new("minecraft:air"), false);
         }

         if i == 26 {
            scene.overlay().show_controls(modeVec, Pointing::Right, 140).show_icon(crate::ui::icons::I_TUNNEL_RANDOMIZE);
            scene.world()
               .modify_block_entity_nbt(util.position_at(util.at(1, 2, 3)), |nbt| put_int(nbt, "ScrollValue", 5));
         }

         if i == 27 {
            scene.overlay()
               .show_text(70)
               .attach_key_frame()
               .text("'Randomize' will distribute whole stacks to randomly picked outputs")
               .point_at(tunnelTop)
               .place_near_target();
         }
      }

      scene.world().hide_section(util.from_to(3, 2, 5, 1, 2, 5), Dir::Up);
      scene.idle(10);
      scene.overlay().show_controls(modeVec, Pointing::Right, 140).show_icon(crate::ui::icons::I_TUNNEL_SYNCHRONIZE);
      scene.world()
         .modify_block_entity_nbt(util.position_at(util.at(1, 2, 3)), |nbt| put_int(nbt, "ScrollValue", 6));
      scene.idle(30);
      scene.overlay().show_text(70).attach_key_frame().text("'Synchronize Inputs' is a unique setting for Brass Tunnels").point_at(tunnelTop).place_near_target();
      let mut item1 = item("minecraft:carrot");
      let mut item2 = item("minecraft:honey_bottle");
      let mut item3 = item("create:polished_rose_quartz");
      scene.world().create_item_on_belt(util.at(3, 1, 4), Dir::Up, item1.clone());
      scene.world().create_item_on_belt(util.at(2, 1, 4), Dir::Up, item2.clone());
      scene.world().create_item_on_belt(util.at(3, 1, 5), Dir::South, item1.clone());
      scene.world().create_item_on_belt(util.at(2, 1, 5), Dir::South, item2.clone());
      scene.idle(80);
      scene.world().create_item_on_belt(util.at(2, 1, 5), Dir::South, item2.clone());
      scene.rotate_camera_y(-90.0);
      scene.idle(20);
      scene.world().multiply_kinetic_speed(util.everywhere(), 0.5);
      scene.overlay()
         .show_text(70)
         .text("Items are only allowed past if every tunnel in the group has one waiting")
         .point_at(util.block_surface(util.at(2, 1, 4), Dir::Up))
         .place_near_target()
         .colored(Palette::Output);
      scene.idle(60);
      scene.world().create_item_on_belt(util.at(1, 1, 5), Dir::South, item3.clone());
      scene.idle(90);
      scene.rotate_camera_y(90.0);
      scene.overlay()
         .show_text(100)
         .text("This ensures that all affected belts supply items at the same rate")
         .point_at(util.block_surface(util.at(1, 2, 3), Dir::West))
         .place_near_target()
         .colored(Palette::Green);
}

/// `AllCreatePonderScenes.register`, the `TunnelScenes` part.
pub fn register(r: &mut Registry) {
      r.for_components(&["andesite_tunnel"]).add_story_board("tunnels/andesite", andesite, &[]);
      r.for_components(&["brass_tunnel"])
         .add_story_board("tunnels/brass", brass, &[])
         .add_story_board("tunnels/brass_modes", brass_modes, &[]);
}

/// `getTunnelFilterVec`: half a block out of the tunnel's side, a bit up.
fn get_tunnel_filter_vec(util: &Util, pos: Pos, d: Dir) -> V3 {
      let n = d.normal();
      vadd(util.center_of(pos), [n[0] as f64 * 0.5, 0.3, n[2] as f64 * 0.5])
}
