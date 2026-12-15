//! Create's `FrogAndConveyorScenes` (P4b), transliterated (see `status/p3.md`).
#![allow(non_snake_case, unused_mut, unused_variables, unused_imports, unused_parens, clippy::all)]

use crate::ponder::prelude::*;
use super::packager::DEFAULT_BOX;
use crate::ponder::builder::{flip_dir, fluid_particle, jitter, pipe_axis_state, simple_particle};

pub fn conveyor(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("chain_conveyor", "Relaying rotational force using Chain Conveyors");
      scene.configure_base_plate(0, 0, 9);
      scene.scale_scene_view(0.75);
      scene.set_scene_offset_y(-1.0);
      scene.world().show_section(util.layer(0), Dir::Up);
      let mut pole = util.from_to(1, 1, 6, 1, 3, 6);
      let mut cogs = util.position(8, 1, 2);
      let mut cogs2 = util.from_to(7, 1, 1, 7, 3, 1);
      let mut conv1 = util.at(7, 4, 1);
      let mut conv2 = util.at(1, 4, 7);
      let mut conv3 = util.at(1, 2, 4);
      let mut conv4 = util.at(7, 4, 7);
      connection(scene, conv1, conv2, false);
      connection(scene, conv1, conv3, false);
      connection(scene, conv1, conv4, false);
      let mut pole3 = util.position(1, 1, 4);
      let mut pole4 = util.from_to(7, 1, 7, 7, 3, 7);
      let mut cogsBelow = util.from_to(1, 2, 7, 1, 3, 7);
      let mut cogsAbove = util.position(1, 5, 7);
      let mut conv1S = util.position_at(conv1);
      let mut conv2S = util.position_at(conv2);
      let mut conv3S = util.position_at(conv3);
      let mut conv4S = util.position_at(conv4);
      scene.world().set_kinetic_speed(conv2S.clone(), 0.0);
      scene.idle(5);
      scene.world().show_section(cogs.clone(), Dir::East);
      scene.idle(5);
      scene.world().show_section(cogs2.clone(), Dir::Down);
      scene.idle(5);
      scene.world().show_section(conv1S.clone(), Dir::Down);
      let mut poleE = scene.world().show_independent_section(pole.clone(), Dir::Down);
      scene.world().move_section(poleE, util.of(0.0, 0.0, 1.0), 0);
      scene.idle(5);
      scene.world().show_section(conv2S.clone(), Dir::Down);
      scene.idle(20);
      let mut chainItem = item("minecraft:chain");
      scene.overlay().show_controls(util.top_of(conv1), Pointing::Down, 117).right_click().with_item(chainItem.clone());
      let mut c1 = util.center_of(conv1);
      let mut bb1 = Aabb::new(c1, c1);
      scene.overlay().chase_bounding_box_outline(Palette::Green, conv1, bb1, 10);
      scene.idle(1);
      scene.overlay().chase_bounding_box_outline(Palette::Green, conv1, bb1.inflate(1.0, 0.5, 1.0), 117);
      scene.idle(16);
      scene.overlay().show_controls(util.top_of(conv2), Pointing::Down, 100).right_click().with_item(chainItem.clone());
      let mut c2 = util.center_of(conv2);
      let mut bb2 = Aabb::new(c2, c2);
      scene.overlay().chase_bounding_box_outline(Palette::Green, conv2, bb2, 10);
      scene.idle(1);
      scene.overlay().chase_bounding_box_outline(Palette::Green, conv2, bb2.inflate(1.0, 0.5, 1.0), 100);
      scene.idle(10);
      connection(scene, conv1, conv2, true);
      scene.world().set_kinetic_speed(conv2S.clone(), -32.0);
      scene.overlay()
         .show_text(80)
         .text("Right-click two conveyors with chains to connect them")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.top_of(crate::ponder::selection::add(conv1, [-1, 0, -1])));
      scene.idle(90);
      scene.world().show_section(pole3.clone(), Dir::Down);
      scene.idle(3);
      scene.world().show_section(pole4.clone(), Dir::Down);
      scene.idle(6);
      scene.world().show_section(conv3S.clone(), Dir::Down);
      scene.idle(3);
      scene.world().show_section(conv4S.clone(), Dir::Down);
      scene.idle(12);
      connection(scene, conv1, conv3, true);
      scene.idle(3);
      connection(scene, conv1, conv4, true);
      scene.idle(20);
      scene.overlay()
         .show_text(70)
         .text("Chain conveyors relay rotational power between each other..")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.top_of(crate::ponder::selection::add(conv3, [-1, 0, -1])));
      scene.idle(60);
      scene.world().hide_independent_section(poleE, Dir::South);
      scene.idle(20);
      scene.world().show_section(cogsAbove.clone(), Dir::Down);
      scene.idle(3);
      scene.world().show_section(cogsBelow.clone(), Dir::Up);
      scene.idle(12);
      scene.effects().rotation_direction_indicator(offset(conv2, Dir::Up, 1));
      scene.idle(3);
      scene.effects().rotation_direction_indicator(offset(conv2, Dir::Down, 2));
      scene.idle(10);
      scene.overlay()
         .show_text(60)
         .text("..and connect to shafts above or below them")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.center_of(util.at(1, 2, 7)));
      scene.idle(60);
      scene.world().hide_section(cogsBelow.clone(), Dir::South);
      scene.idle(15);
      let mut poleE2 = scene.world().show_independent_section(pole.clone(), Dir::East);
      scene.world().move_section(poleE2, util.of(0.0, 0.0, 1.0), 0);
      scene.idle(10);
      scene.overlay().show_text(80).text("Right-click holding a wrench to start travelling on the chain").attach_key_frame().independent(30);
      scene.idle(40);
      let mut parrotStart = vadd(util.center_of(conv2), [0.0, -1.45, 1.0]);
      // `ChainConveyorParrotElement`: a parrot hanging from the chain by a wrench; the port's
      // scene parrot is a plain one, without the wrench and the swing.
      let mut parrot = scene.special().create_birb(parrotStart, ParrotPose::FacePointOfInterest);
      scene.special().move_point_of_interest(util.at(0, 3, 2));
      scene.idle(20);
      scene.special().move_parrot(parrot, util.of(-1.0, 0.0, -1.0), 14);
      scene.idle(14);
      scene.special().move_point_of_interest(util.at(7, 3, 0));
      scene.special().move_parrot(parrot, util.of(5.75, 0.0, -5.75), 90);
      scene.idle(65);
      scene.overlay()
         .show_text(60)
         .text("At a junction, face towards a chain to follow it")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.top_of(conv1));
      scene.idle(25);
      scene.special().move_point_of_interest(util.at(9, 3, 1));
      scene.special().move_parrot(parrot, util.of(1.0, 0.0, -1.0), 14);
      scene.idle(14);
      scene.special().move_point_of_interest(util.at(9, 3, 3));
      scene.special().move_parrot(parrot, util.of(0.5, 0.0, 0.0), 6);
      scene.idle(6);
      scene.special().move_point_of_interest(util.at(8, 3, 10));
      scene.special().move_parrot(parrot, util.of(0.5, 0.0, 0.5), 14);
      scene.idle(14);
      scene.special().move_parrot(parrot, util.of(0.0, 0.0, 7.0), 78);
      scene.idle(78);
      scene.special().hide_element(parrot, Dir::South);
}

pub fn frog_port(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("package_frogport", "Transporting packages between Frogports");
      scene.configure_base_plate(0, 0, 9);
      scene.scale_scene_view(0.75);
      scene.set_scene_offset_y(-1.0);
      let mut conv1 = util.at(1, 4, 7);
      let mut conv2 = util.at(7, 4, 7);
      let mut conv3 = util.at(7, 4, 1);
      let mut conv1S = util.position_at(conv1);
      let mut conv2S = util.position_at(conv2);
      let mut conv3S = util.position_at(conv3);
      let mut largeCog = util.position(2, 1, 8);
      let mut shaftPole = util.from_to(1, 1, 7, 1, 3, 7);
      let mut pole2 = util.from_to(7, 1, 7, 7, 3, 7);
      let mut pole3 = util.from_to(7, 1, 1, 7, 3, 1);
      let mut largeCog2 = util.position(9, 0, 1);
      let mut fromBelt = util.from_to(9, 1, 0, 6, 1, 0).add(util.from_to(5, 1, 0, 5, 1, 1));
      let mut fromFunnel = util.at(5, 2, 1);
      let mut logistics = util.from_to(2, 1, 2, 1, 1, 2);
      let mut toBelt = util.from_to(1, 1, 9, 0, 1, 9).add(util.from_to(0, 1, 8, 0, 1, 6)).add(util.from_to(1, 1, 5, 0, 1, 5));
      let mut toFunnel = util.at(1, 2, 5);
      let mut fromFrog = util.at(5, 2, 2);
      let mut toFrog = util.at(2, 2, 5);
      let mut fromFrogS = util.position_at(fromFrog);
      let mut toFrogS = util.position_at(toFrog);
      let mut casing = util.position(5, 1, 4);
      let mut fromBarrel = util.position(5, 1, 3);
      let mut toBarrel = util.position(3, 1, 5);
      let mut fromPackager = util.from_to(7, 1, 2, 5, 1, 2);
      let mut sign = util.position(4, 1, 2);
      let mut lever = util.at(6, 1, 1);
      let mut toPackager = util.from_to(2, 1, 4, 0, 1, 4);
      scene.world().show_section(util.layer(0).substract(largeCog2.clone()), Dir::Up);
      scene.idle(10);
      scene.world().show_section(largeCog.clone(), Dir::South);
      scene.idle(2);
      scene.world().show_section(shaftPole.clone(), Dir::Down);
      scene.idle(2);
      scene.world().show_section(pole2.clone(), Dir::Down);
      scene.idle(2);
      scene.world().show_section(pole3.clone(), Dir::Down);
      scene.idle(5);
      scene.world().show_section(conv1S.clone(), Dir::Down);
      scene.world().show_section(conv2S.clone(), Dir::Down);
      scene.world().show_section(conv3S.clone(), Dir::Down);
      scene.idle(25);
      let mut fromTarget = util.of(6.78, 4.37, 3.5);
      let mut frogItem = item("create:package_frogport");
      scene.overlay().show_controls(fromTarget, Pointing::Up, 50).right_click().with_item(frogItem.clone());
      scene.idle(5);
      let mut bb1 = Aabb::new(fromTarget, fromTarget);
      scene.overlay().chase_bounding_box_outline(Palette::White, conv1, bb1, 10);
      scene.idle(1);
      scene.overlay().chase_bounding_box_outline(Palette::White, conv1, bb1.inflate(0.025, 0.025, 0.025), 50);
      scene.idle(26);
      scene.overlay().show_text(80).text("Right-click a Chain Conveyor and place the Frogport nearby").attach_key_frame().place_near_target().point_at(fromTarget);
      scene.idle(40);
      let mut fromFrogE = scene.world().show_independent_section(fromFrogS.clone(), Dir::Down);
      scene.world().move_section(fromFrogE, util.of(0.0, -1.0, 0.0), 0);
      scene.idle(15);
      scene.overlay().chase_bounding_box_outline(Palette::Green, conv1, bb1.inflate(0.025, 0.025, 0.025), 50);
      let mut bb2 = Aabb::of(offset(fromFrog, Dir::Down, 1)).contract(0.0, 0.75, 0.0);
      scene.overlay().chase_bounding_box_outline(Palette::Green, conv2, bb2, 50);
      scene.idle(10);
      scene.overlay().show_line(Palette::Green, util.top_of(offset(fromFrog, Dir::Down, 1)), fromTarget, 40);
      scene.idle(45);
      scene.overlay().show_controls(util.top_of(offset(fromFrog, Dir::Down, 1)), Pointing::Down, 40).right_click();
      scene.idle(7);
      scene.overlay()
         .show_outline_with_text(util.position_at(offset(fromFrog, Dir::Down, 1)), 70)
         .attach_key_frame()
         .colored(Palette::Blue)
         .text("Assign it an address in the inventory UI")
         .point_at(util.top_of(offset(fromFrog, Dir::Down, 1)))
         .place_near_target();
      scene.idle(80);
      scene.world().move_section(fromFrogE, util.of(0.0, 1.0, 0.0), 10);
      scene.idle(10);
      let mut casingE = scene.world().show_independent_section(casing.clone(), Dir::North);
      scene.world().move_section(casingE, util.of(0.0, 0.0, -2.0), 0);
      scene.idle(5);
      scene.world().show_section(largeCog2.clone(), Dir::Up);
      scene.world().show_section(fromBelt.clone(), Dir::South);
      scene.idle(5);
      scene.world().show_section(util.position_at(fromFunnel), Dir::Down);
      scene.idle(10);
      let mut box_ = item(DEFAULT_BOX);
      scene.world().create_item_on_belt(util.at(5, 1, 0), Dir::North, box_.clone());
      scene.idle(5);
      scene.world().multiply_kinetic_speed(util.from_to(9, 0, 1, 5, 1, 0), 0.03125);
      scene.overlay()
         .show_text(60)
         .attach_key_frame()
         .text("If the address of an inserted package does not match it..")
         .point_at(util.top_of_xyz(5, 0, 3))
         .place_near_target();
      scene.idle(70);
      scene.overlay().show_text(40).colored(Palette::Blue).text("Albert").point_at(util.top_of(fromFrog)).place_near_target();
      scene.idle(5);
      scene.overlay().show_text(40).colored(Palette::Output).text("→ Peter").point_at(util.center_of(util.at(5, 2, 0))).place_near_target();
      scene.idle(50);
      scene.world().multiply_kinetic_speed(util.from_to(9, 0, 1, 5, 1, 0), 32.0);
      scene.idle(13);
      scene.world().remove_items_from_belt(util.at(5, 1, 1));
      scene.world().flap_funnel(fromFunnel, false);
      scene.idle(15);
      scene.world().frogport_animate(fromFrog, box_.clone(), true);
      scene.idle(15);
      scene.overlay().show_text(60).text("..the Frogport will place the package on the conveyor").point_at(vadd(fromTarget, [0.0, 0.0, 1.5])).place_near_target();
      scene.idle(95);
      scene.overlay()
         .show_text(60)
         .attach_key_frame()
         .colored(Palette::Red)
         .text("Packages spin in place if they have no valid destination")
         .point_at(util.of(6.5, 4.25, 7.5))
         .place_near_target();
      scene.idle(60);
      scene.world().show_section(util.position_at(offset(toFrog, Dir::Down, 1)), Dir::South);
      scene.idle(5);
      scene.world().show_section(toFrogS.clone(), Dir::Down);
      scene.idle(15);
      let mut toTarget = util.of(3.5, 4.37, 6.78);
      let mut bb3 = Aabb::new(toTarget, toTarget);
      let mut bb4 = Aabb::of(toFrog).contract(0.0, 0.75, 0.0);
      scene.overlay().chase_bounding_box_outline(Palette::Green, conv3, bb3.inflate(0.025, 0.025, 0.025), 80);
      scene.overlay().chase_bounding_box_outline(Palette::Green, lever, bb4, 80);
      scene.overlay().show_line(Palette::Green, util.top_of(toFrog), toTarget, 80);
      scene.idle(10);
      scene.overlay().show_text(70).text("More Frogports can be added anywhere on the chain network").attach_key_frame().place_near_target().point_at(toTarget);
      scene.idle(75);
      scene.overlay().show_text(70).colored(Palette::Blue).text("Peter").point_at(util.top_of(toFrog)).place_near_target();
      scene.idle(30);
      box_transfer(scene, conv1, conv2);
      scene.idle(50);
      scene.overlay()
         .show_text(70)
         .attach_key_frame()
         .text("Packages find their path to a matching frog on the chain network")
         .point_at(util.top_of(toFrog))
         .place_near_target();
      scene.idle(40);
      scene.world().show_section(toBelt.clone(), Dir::South);
      scene.idle(10);
      scene.world().show_section(util.position_at(toFunnel), Dir::Down);
      scene.idle(15);
      scene.world().create_item_on_belt(util.at(1, 1, 5), Dir::East, box_.clone());
      scene.idle(20);
      scene.world().hide_section(util.from_to(0, 1, 6, 0, 1, 9).add(util.position(1, 1, 9)), Dir::South);
      scene.world().set_kinetic_speed(util.from_to(1, 1, 5, 0, 1, 5), 0.0);
      scene.overlay().show_text(50).colored(Palette::Blue).text("Peter").point_at(util.top_of(toFrog)).place_near_target();
      scene.idle(5);
      scene.overlay().show_text(55).colored(Palette::Output).text("→ Peter").point_at(util.center_of(util.at(0, 2, 5))).place_near_target();
      scene.idle(60);
      scene.world().hide_section(util.from_to(1, 2, 5, 0, 1, 5), Dir::West);
      scene.world().hide_section(util.from_to(5, 2, 1, 5, 1, 0).add(util.from_to(6, 1, 0, 9, 1, 0)), Dir::North);
      scene.world().hide_section(util.position(9, 0, 1), Dir::Down);
      scene.idle(15);
      scene.world().hide_independent_section(casingE, Dir::West);
      scene.world().hide_section(util.position(2, 1, 5), Dir::West);
      scene.idle(15);
      let mut fromBarrelE = scene.world().show_independent_section(fromBarrel.clone(), Dir::West);
      scene.world().move_section(fromBarrelE, util.of(0.0, 0.0, -1.0), 0);
      let mut toBarrelE = scene.world().show_independent_section(toBarrel.clone(), Dir::West);
      scene.world().move_section(toBarrelE, util.of(-1.0, 0.0, 0.0), 0);
      scene.idle(20);
      scene.overlay()
         .show_outline_with_text(util.position_at(offset(fromFrog, Dir::Down, 1)).add(fromFrogS.clone()), 70)
         .attach_key_frame()
         .colored(Palette::Blue)
         .text("Frogports can directly interface with inventories below them")
         .point_at(util.top_of(offset(fromFrog, Dir::Down, 1)))
         .place_near_target();
      scene.idle(70);
      scene.world().hide_independent_section(fromBarrelE, Dir::West);
      scene.world().hide_independent_section(toBarrelE, Dir::East);
      scene.idle(15);
      scene.world().show_independent_section(fromPackager.clone(), Dir::West);
      let mut toPackagerE = scene.world().show_independent_section(toPackager.clone(), Dir::East);
      scene.world().move_section(toPackagerE, util.of(0.0, 0.0, 1.0), 0);
      let mut leverE = scene.world().show_independent_section(util.position_at(lever), Dir::Down);
      scene.world().move_section(leverE, util.of(-1.0, 0.0, 0.0), 0);
      scene.idle(15);
      scene.overlay()
         .show_text(90)
         .attach_key_frame()
         .text("This also works with packagers. Items can be packed and shipped directly")
         .point_at(util.block_surface(offset(fromFrog, Dir::Down, 1), Dir::West))
         .place_near_target();
      scene.idle(100);
      scene.world().show_section(sign.clone(), Dir::East);
      scene.idle(10);
      scene.overlay().show_text(80).colored(Palette::Blue).text("Albert").point_at(util.top_of(fromFrog)).place_near_target();
      scene.overlay().show_text(80).colored(Palette::Blue).text("Peter").point_at(util.top_of(toFrog)).place_near_target();
      scene.idle(20);
      scene.overlay()
         .show_outline_with_text(util.position_at(offset(fromFrog, Dir::Down, 1)).add(util.position_at(offset(offset(fromFrog, Dir::Down, 1), Dir::West, 1))), 70)
         .colored(Palette::Output)
         .text("Addresses packages to 'Peter'")
         .point_at(util.block_surface(offset(offset(fromFrog, Dir::Down, 1), Dir::West, 1), Dir::North))
         .place_near_target();
      scene.idle(80);
      scene.overlay()
         .show_controls(vadd(util.block_surface(util.at(6, 1, 2), Dir::Up), [0.5, 0.0, 0.0]), Pointing::Down, 40)
         .with_item(item("minecraft:diamond"));
      scene.idle(25);
      scene.add_keyframe();
      scene.effects().indicate_redstone(util.at(5, 1, 1));
      scene.world().toggle_redstone_power(util.from_to(5, 1, 2, 6, 1, 1));
      scene.idle(5);
      super::packager::packager_create(scene, util.at(5, 1, 2), box_.clone());
      scene.idle(30);
      scene.world().packager_clear(util.at(5, 1, 2));
      scene.world().frogport_animate(fromFrog, box_.clone(), true);
      scene.idle(40);
      box_transfer(scene, conv1, conv2);
      scene.idle(50);
      super::packager::packager_unpack(scene, util.at(2, 1, 4), box_.clone());
      scene.idle(20);
      scene.overlay()
         .show_controls(vadd(util.block_surface(util.at(0, 1, 5), Dir::Up), [0.5, 0.0, 0.0]), Pointing::Down, 40)
         .with_item(item("minecraft:diamond"));
      scene.idle(60);
      scene.overlay().show_controls(util.center_of(util.at(2, 2, 5)), Pointing::Right, 40).right_click().with_item(item("create:clipboard"));
      scene.idle(10);
      scene.overlay()
         .show_text(90)
         .attach_key_frame()
         .text("Right-click Frogports with a clipboard to collect their address")
         .point_at(util.block_surface(toFrog, Dir::West))
         .place_near_target();
      scene.idle(70);
      scene.world().show_section(logistics.clone(), Dir::Down);
      scene.idle(30);
      scene.overlay()
         .show_text(120)
         .text("Clipboards with collected names can help auto-complete address inputs in other UIs")
         .point_at(util.top_of(util.at(2, 1, 2)))
         .place_near_target();
      scene.idle(70);
}


/// `FrogAndConveyorScenes.connection`.
fn connection(scene: &mut SceneBuilder<'_>, p1: Pos, p2: Pos, connect: bool) {
    scene.world().chain_connection(p1, p2, connect);
}

/// `FrogAndConveyorScenes.boxTransfer`: the packages looping on `from` set off along the chain
/// to `to`. Ponder's level then ticks the conveyor, which carries them; the port's scenes don't
/// tick block entities, so the packages aren't moved here.
fn box_transfer(scene: &mut SceneBuilder<'_>, to: Pos, from: Pos) {}

pub fn register(r: &mut Registry) {
    r.for_components(&["chain_conveyor"]).add_story_board("high_logistics/chain_conveyor", conveyor, &[]);
    r.for_components(&["package_frogport"]).add_story_board("high_logistics/package_frogport", frog_port, &[]);
}
