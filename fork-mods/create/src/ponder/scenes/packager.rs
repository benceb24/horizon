//! Create's `PackagerScenes` (P4b), transliterated (see `status/p3.md`).
#![allow(non_snake_case, unused_mut, unused_variables, unused_imports, unused_parens, clippy::all)]

use crate::ponder::prelude::*;
use crate::ponder::builder::{flip_dir, fluid_particle, jitter, pipe_axis_state, simple_particle};

pub fn packager(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("packager", "Creating and unwrapping packages");
      scene.configure_base_plate(0, 0, 7);
      scene.show_base_plate();
      let mut chest1 = util.from_to(5, 2, 3, 5, 2, 4);
      let mut funnel1 = util.at(4, 2, 2);
      let mut funnel2 = util.at(1, 2, 2);
      let mut funnel1S = util.position_at(funnel1);
      let mut funnel2S = util.position_at(funnel2);
      let mut packager1 = util.at(5, 2, 2);
      let mut packager2 = util.at(1, 2, 3);
      let mut packager1S = util.position_at(packager1);
      let mut packager2S = util.position_at(packager2);
      let mut largeCog = util.position(7, 0, 3);
      let mut cogNBelt = util.from_to(6, 1, 2, 0, 1, 2).add(util.position(6, 1, 3));
      let mut lever = util.at(5, 3, 2);
      let mut scaff1 = util.from_to(5, 1, 3, 5, 1, 4);
      let mut scaff2 = util.from_to(1, 1, 3, 1, 1, 4);
      scene.idle(5);
      let mut chestL = scene.world().show_independent_section(chest1.clone(), Dir::Down);
      scene.world().move_section(chestL, util.of(-2.0, -1.0, 0.0), 0);
      scene.idle(10);
      let mut packagerL = scene.world().show_independent_section(packager1S.clone(), Dir::South);
      scene.world().move_section(packagerL, util.of(-2.0, -1.0, 0.0), 0);
      scene.idle(20);
      let mut dirt = item("minecraft:dirt");
      scene.overlay().show_controls(util.of(2.5, 3.0, 2.5), Pointing::Down, 40).with_item(dirt.clone());
      scene.idle(20);
      scene.overlay()
         .show_text(80)
         .text("Attach packagers to the inventory they should target")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.of(2.0, 2.5, 2.5));
      scene.idle(60);
      let mut leverL = scene.world().show_independent_section(util.position_at(lever), Dir::Down);
      scene.world().move_section(leverL, util.of(-2.0, -1.0, 0.0), 0);
      scene.idle(30);
      scene.world().toggle_redstone_power(util.from_to_at(lever, packager1));
      scene.effects().indicate_redstone(offset(offset(lever, Dir::West, 2), Dir::Down, 1));
      scene.idle(10);
      let mut box_ = item(DEFAULT_BOX);
      super::packager::packager_create(scene, packager1, box_.clone());
      scene.idle(30);
      scene.overlay()
         .show_text(80)
         .text("Given redstone power, it will pack items from the inventory into a package")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.block_surface(util.at(3, 1, 2), Dir::Up));
      scene.idle(30);
      scene.idle(80);
      scene.world().move_section(leverL, util.of(2.0, 1.0, 0.0), 10);
      scene.world().move_section(packagerL, util.of(2.0, 1.0, 0.0), 10);
      scene.world().move_section(chestL, util.of(2.0, 1.0, 0.0), 10);
      scene.world().show_section(scaff1.clone(), Dir::Up);
      scene.idle(10);
      scene.world().show_section(largeCog.clone(), Dir::Up);
      scene.world().show_section(cogNBelt.clone(), Dir::South);
      scene.idle(10);
      scene.world().show_section(funnel1S.clone(), Dir::Down);
      scene.idle(15);
      scene.world().create_item_on_belt(util.at(4, 1, 2), Dir::East, box_.clone());
      super::packager::packager_clear(scene, packager1);
      scene.idle(20);
      scene.world().toggle_redstone_power(util.from_to(5, 2, 2, 5, 3, 2));
      scene.idle(10);
      scene.world().multiply_kinetic_speed(util.everywhere(), 0.0625);
      scene.overlay()
         .show_text(70)
         .text("These can be picked up and transported like any other item")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.block_surface(util.at(3, 2, 2), Dir::East));
      scene.idle(80);
      scene.world().multiply_kinetic_speed(util.everywhere(), 16.0);
      scene.idle(10);
      scene.world().show_section(scaff2.clone(), Dir::Down);
      scene.idle(5);
      scene.world().show_section(packager2S.clone(), Dir::Down);
      scene.world().show_section(util.position(1, 2, 4), Dir::Down);
      scene.idle(10);
      scene.world().show_section(funnel2S.clone(), Dir::South);
      scene.rotate_camera_y(-15.0);
      scene.idle(40);
      scene.world().remove_items_from_belt(util.at(1, 1, 2));
      scene.world().flap_funnel(util.at(1, 2, 2), false);
      super::packager::packager_unpack(scene, packager2, box_.clone());
      scene.idle(20);
      scene.overlay().show_controls(util.top_of(util.at(1, 2, 4)), Pointing::Down, 40).with_item(dirt.clone());
      scene.idle(20);
      scene.overlay()
         .show_text(90)
         .text("Packages inserted will be destroyed, unpacking the contents into the inventory")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.block_surface(util.at(1, 2, 3), Dir::West));
      scene.idle(100);
      scene.world().toggle_redstone_power(util.from_to(5, 2, 2, 5, 3, 2));
      scene.effects().indicate_redstone(util.at(5, 3, 2));
      super::packager::packager_create(scene, packager1, box_.clone());
      scene.idle(25);
      scene.world().create_item_on_belt(util.at(4, 1, 2), Dir::East, box_.clone());
      super::packager::packager_clear(scene, packager1);
      scene.idle(30);
      scene.overlay().show_text(60).text("Full").colored(Palette::Red).place_near_target().point_at(util.top_of(util.at(1, 2, 4)));
      scene.idle(80);
      scene.overlay()
         .show_outline_with_text(util.from_to(1, 2, 3, 1, 2, 4), 90)
         .text("Packagers will not accept packages they cannot fully unpack")
         .colored(Palette::Red)
         .place_near_target()
         .attach_key_frame()
         .point_at(util.block_surface(util.at(1, 2, 3), Dir::West));
      scene.idle(40);
      super::packager::package_hops_off_belt(scene, util.at(0, 1, 2), Dir::West, box_.clone());
      scene.idle(40);
}

pub fn packager_address(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("packager_address", "Routing packages with an address");
      scene.configure_base_plate(0, 0, 9);
      scene.scale_scene_view(0.875);
      scene.show_base_plate();
      let mut frogport = util.position(7, 1, 1);
      let mut postbox = util.from_to(6, 1, 2, 6, 2, 2);
      let mut northBelt = util.from_to(3, 1, 3, 4, 1, 0);
      let mut initialKinetics = util.from_to(3, 1, 5, 3, 1, 9);
      let mut largeCog = util.position(2, 0, 9);
      let mut saw = util.from_to(2, 1, 5, 0, 1, 4);
      let mut eastBelt = util.from_to(3, 1, 4, 8, 1, 4);
      let mut tunnelS = util.position(4, 2, 4);
      let mut chest = util.from_to(7, 2, 8, 7, 2, 7);
      let mut scaffold = util.from_to(7, 1, 8, 7, 1, 7);
      let mut packager = util.at(7, 2, 6);
      let mut packagerAndLever = util.from_to(7, 2, 6, 7, 3, 6);
      let mut packagerBelt = util.from_to(7, 1, 6, 4, 1, 6);
      let mut funnel = util.at(6, 2, 6);
      let mut signS = util.position(7, 2, 5);
      scene.idle(10);
      let mut chestL = scene.world().show_independent_section(chest.clone(), Dir::Down);
      scene.world().move_section(chestL, util.of(-2.0, -1.0, -2.0), 0);
      scene.idle(5);
      scene.world().show_section_and_merge(packagerAndLever.clone(), Dir::South, chestL);
      scene.idle(20);
      scene.world().show_section_and_merge(signS.clone(), Dir::South, chestL);
      scene.idle(15);
      scene.overlay()
         .show_text(40)
         .text("Warehouse")
         .colored(Palette::Output)
         .place_near_target()
         .point_at(vadd(util.block_surface(util.at(5, 1, 4), Dir::North), [-0.5, 0.0, 0.0]));
      scene.idle(50);
      scene.overlay()
         .show_text(60)
         .text("When a sign is placed on a packager..")
         .attach_key_frame()
         .place_near_target()
         .point_at(vadd(util.block_surface(util.at(5, 1, 4), Dir::North), [-0.5, 0.0, 0.0]));
      scene.idle(50);
      scene.world().toggle_redstone_power(packagerAndLever.clone());
      scene.effects().indicate_redstone(util.at(5, 1, 4));
      let mut box_ = item(DEFAULT_BOX);
      super::packager::packager_create(scene, packager, box_.clone());
      scene.idle(20);
      scene.world().move_section(chestL, util.of(0.0, 1.0, 0.0), 10);
      scene.idle(10);
      scene.world().show_section_and_merge(scaffold.clone(), Dir::North, chestL);
      scene.world().show_section(largeCog.clone(), Dir::Up);
      scene.world().show_section(initialKinetics.clone(), Dir::North);
      scene.world().show_section_and_merge(packagerBelt.clone(), Dir::South, chestL);
      scene.idle(5);
      scene.world().show_section_and_merge(util.position_at(funnel), Dir::Down, chestL);
      scene.idle(15);
      super::packager::packager_clear(scene, packager);
      scene.world().create_item_on_belt(util.at(6, 1, 6), Dir::East, box_.clone());
      scene.idle(20);
      scene.world().multiply_kinetic_speed(util.everywhere(), 0.03125);
      scene.overlay()
         .show_text(40)
         .text("→ Warehouse")
         .colored(Palette::Output)
         .place_near_target()
         .point_at(util.block_surface(util.at(3, 2, 4), Dir::North));
      scene.idle(50);
      scene.overlay()
         .show_text(100)
         .text("Created packages will carry the written lines of text as their address")
         .attach_key_frame()
         .place_near_target()
         .point_at(vadd(util.block_surface(util.at(3, 2, 4), Dir::North), [-0.5, 0.0, 0.0]));
      scene.idle(120);
      scene.world().hide_independent_section(chestL, Dir::North);
      scene.idle(15);
      scene.world().remove_items_from_belt(util.at(5, 1, 6));
      scene.world().remove_items_from_belt(util.at(4, 1, 6));
      scene.idle(15);
      scene.world().show_section(eastBelt.clone(), Dir::West);
      scene.idle(5);
      scene.world().show_section(tunnelS.clone(), Dir::Down);
      scene.idle(5);
      scene.world().show_section(saw.clone(), Dir::East);
      scene.idle(5);
      scene.world().show_section(northBelt.clone(), Dir::South);
      scene.rotate_camera_y(-15.0);
      scene.idle(15);
      scene.overlay().show_controls(util.of(4.0, 2.825, 4.5), Pointing::Down, 60).with_item(item("create:package_filter"));
      scene.idle(10);
      scene.overlay().show_filter_slot_input(util.of(4.1, 2.825, 4.5), 50);
      scene.idle(30);
      scene.overlay()
         .show_text(70)
         .text("Package filters route packages based on their address")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.of(4.0, 2.825, 4.5));
      scene.idle(70);
      let mut warehouseBox = item(DEFAULT_BOX);
      let mut factoryBox = item(DEFAULT_BOX);
      scene.world().create_item_on_belt(util.at(6, 1, 4), Dir::East, warehouseBox.clone());
      scene.idle(10);
      scene.overlay()
         .show_text(50)
         .text("→ Warehouse")
         .colored(Palette::Output)
         .place_near_target()
         .point_at(util.block_surface(util.at(7, 2, 4), Dir::West));
      scene.overlay().show_text(50).colored(Palette::Blue).text("Factory").place_near_target().point_at(util.of(4.0, 2.825, 4.5));
      scene.idle(60);
      scene.world().multiply_kinetic_speed(util.everywhere(), 32.0);
      scene.idle(60);
      scene.world().create_item_on_belt(util.at(6, 1, 4), Dir::East, factoryBox.clone());
      scene.world().multiply_kinetic_speed(util.everywhere(), 0.03125);
      scene.idle(10);
      scene.overlay()
         .show_text(50)
         .text("→ Factory")
         .colored(Palette::Output)
         .place_near_target()
         .point_at(util.block_surface(util.at(7, 2, 4), Dir::West));
      scene.overlay().show_text(50).colored(Palette::Blue).text("Factory").place_near_target().point_at(util.of(4.0, 2.825, 4.5));
      scene.idle(60);
      scene.world().multiply_kinetic_speed(util.everywhere(), 32.0);
      scene.idle(40);
      super::packager::package_hops_off_belt(scene, util.at(4, 1, 0), Dir::North, warehouseBox.clone());
      scene.idle(40);
      scene.world().multiply_kinetic_speed(util.everywhere(), 0.03125);
      scene.overlay()
         .show_text(100)
         .text("For compactness, mechanical saws can unpack straight onto a belt")
         .attach_key_frame()
         .place_near_target()
         .point_at(util.top_of(util.at(2, 1, 4)));
      scene.idle(110);
      scene.world().multiply_kinetic_speed(util.everywhere(), 32.0);
      scene.idle(20);
      scene.world().hide_section(eastBelt.clone(), Dir::East);
      scene.idle(5);
      scene.world().hide_section(tunnelS.clone(), Dir::Up);
      scene.idle(5);
      scene.world().hide_section(saw.clone(), Dir::West);
      scene.idle(5);
      scene.world().hide_section(initialKinetics.clone(), Dir::Up);
      scene.world().hide_section(largeCog.clone(), Dir::Down);
      scene.world().hide_section(northBelt.clone(), Dir::North);
      scene.rotate_camera_y(15.0);
      scene.idle(15);
      let mut extrasL = scene.world().show_independent_section(postbox.clone(), Dir::Down);
      scene.world().move_section(extrasL, util.of(-3.0, 0.0, 2.0), 0);
      scene.idle(5);
      scene.world().show_section_and_merge(frogport.clone(), Dir::Down, extrasL);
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


// `PonderHilo`, shared by the high logistics scenes.

/// `PackageStyles.getDefaultBox()`: the first style.
pub const DEFAULT_BOX: &str = "create:cardboard_package_12x12";

/// `PonderHilo.packagerCreate`.
pub fn packager_create(scene: &mut SceneBuilder<'_>, pos: Pos, stack: Item) {
    scene.world().packager_animate(pos, stack, false);
}

/// `PonderHilo.packagerUnpack`.
pub fn packager_unpack(scene: &mut SceneBuilder<'_>, pos: Pos, stack: Item) {
    scene.world().packager_animate(pos, stack, true);
}

/// `PonderHilo.packagerClear`.
pub fn packager_clear(scene: &mut SceneBuilder<'_>, pos: Pos) {
    scene.world().packager_clear(pos);
}

/// `PonderHilo.packageHopsOffBelt`: the package leaves the belt's end as an entity, hopping
/// out over `side`. The port's scenes have no package entity; the package's item is used.
pub fn package_hops_off_belt(scene: &mut SceneBuilder<'_>, beltPos: Pos, side: Dir, stack: Item) -> Link {
    scene.world().remove_items_from_belt(beltPos);
    let n = side.normal();
    let at = [beltPos[0] as f64 + 0.5 + n[0] as f64 * 0.675, beltPos[1] as f64 + 0.875, beltPos[2] as f64 + 0.5 + n[2] as f64 * 0.675];
    let motion = [n[0] as f64 * 0.125, 0.125, n[2] as f64 * 0.125];
    scene.world().create_item_entity(at, motion, stack)
}

/// `PonderHilo.linkEffect`.
pub fn link_effect(scene: &mut SceneBuilder<'_>, pos: Pos) {
    scene.world().flash_display_link(pos);
    scene.effects().wifi_particle(pos);
}

/// `PonderHilo.requesterEffect`.
pub fn requester_effect(scene: &mut SceneBuilder<'_>, pos: Pos) {
    scene.effects().wifi_particle(pos);
}

pub fn register(r: &mut Registry) {
    r.for_components(&["packager"])
        .add_story_board("high_logistics/packager", packager, &[])
        .add_story_board("high_logistics/packager_address", packager_address, &[]);
}
