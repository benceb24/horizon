//! Create's `TrackScenes` (P4b), transliterated (see `status/p3.md`).
#![allow(non_snake_case, unused_mut, unused_variables, unused_imports, unused_parens, clippy::all)]

use crate::ponder::prelude::*;
use crate::ponder::builder::{flip_dir, fluid_particle, jitter, pipe_axis_state, simple_particle};

pub fn placement(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("track_placement", "Placing Train Tracks");
      scene.configure_base_plate(0, 0, 15);
      scene.scale_scene_view(0.5);
      scene.show_base_plate();
      scene.idle(10);
      let mut bgTrack = scene.world().show_independent_section(util.position(11, 4, 9), Dir::Down);
      scene.world().move_section(bgTrack, util.of(0.0, -2.0, 0.0), 0);

      for i in (2..=11).rev() {
         scene.world().show_section_and_merge(util.position(i, 3, 9), Dir::Down, bgTrack);
         if (i == 5) {
            scene.world().show_section_and_merge(util.position(7, 4, 9), Dir::Down, bgTrack);
         }

         scene.idle(2);
      }

      scene.overlay().show_text(60).point_at(util.top_of_xyz(5, 0, 9)).place_near_target().text("A new type of rail designed for Train Contraptions");
      scene.idle(50);
      let mut fgTrack = scene.world().show_independent_section(util.position(3, 3, 5), Dir::Down);
      scene.world().move_section(fgTrack, util.of(0.0, -2.0, 0.0), 0);
      scene.idle(20);
      let mut startTrack = util.top_of_xyz(3, 0, 5);
      scene.overlay()
         .show_text(70)
         .point_at(startTrack)
         .place_near_target()
         .colored(Palette::Green)
         .attach_key_frame()
         .text("To place rows of track in bulk, click on an existing track");
      scene.idle(30);
      let mut trackStack = item("create:track");
      scene.overlay().show_controls(startTrack, Pointing::Down, 40).right_click().with_item(trackStack.clone());
      scene.overlay().show_controls(startTrack, Pointing::Down, 40).right_click().with_item(trackStack.clone());
      scene.idle(6);
      let mut bb = Aabb::of(util.at(3, 1, 5)).contract(0.0, 0.75, 0.0).inflate(0.0, 0.0, 0.85);
      scene.overlay().chase_bounding_box_outline(Palette::Green, startTrack, bb, 32);
      scene.idle(45);
      scene.overlay().show_controls(vadd(startTrack, [9.0, 0.0, 0.0]), Pointing::Down, 40).right_click().with_item(trackStack.clone());
      scene.idle(6);
      scene.overlay()
         .show_text(40)
         .point_at(util.top_of_xyz(12, 0, 5))
         .place_near_target()
         .colored(Palette::Green)
         .text("Then place or select a second track");
      scene.idle(20);
      scene.overlay().chase_bounding_box_outline(Palette::Green, startTrack, bb.expand_towards(9.0, 0.0, 0.0), 30);
      scene.world().show_section_and_merge(util.from_to(12, 3, 5, 4, 3, 5), Dir::West, fgTrack);
      scene.idle(55);
      scene.world().hide_independent_section(bgTrack, Dir::Up);
      scene.idle(7);
      scene.world().hide_independent_section(fgTrack, Dir::Up);
      scene.idle(25);
      scene.world().show_section(util.position(8, 1, 2), Dir::South);
      scene.idle(10);
      scene.add_keyframe();
      scene.overlay().show_controls(util.top_of_xyz(8, 0, 2), Pointing::Down, 15).right_click().with_item(trackStack.clone());
      scene.idle(15);
      scene.overlay().show_controls(util.top_of_xyz(2, 0, 8), Pointing::Down, 15).right_click().with_item(trackStack.clone());
      scene.idle(7);
      scene.world().show_section(util.position(2, 1, 8), Dir::Down);
      scene.idle(25);
      scene.overlay().show_text(60).point_at(util.top_of_xyz(7, 0, 7)).place_near_target().text("Tracks can also be placed as turns or slopes");
      scene.idle(40);
      scene.world().show_section(util.position(12, 1, 2), Dir::South);
      scene.idle(10);
      scene.overlay().show_controls(util.top_of_xyz(12, 0, 2), Pointing::Down, 10).right_click().with_item(trackStack.clone());
      scene.idle(15);
      scene.overlay().show_controls(util.top_of_xyz(2, 0, 12), Pointing::Down, 10).right_click().with_item(trackStack.clone());
      scene.idle(7);
      scene.world().show_section(util.from_to(12, 1, 3, 12, 1, 5), Dir::Down);
      scene.idle(3);
      scene.world().show_section(util.from_to(12, 1, 6, 6, 1, 12), Dir::Down);
      scene.idle(3);
      scene.world().show_section(util.from_to(5, 1, 12, 2, 1, 12), Dir::Down);
      scene.idle(25);
      scene.overlay()
         .show_text(70)
         .point_at(util.top_of_xyz(11, 0, 11))
         .colored(Palette::Green)
         .attach_key_frame()
         .place_near_target()
         .text("When connecting, tracks will try to make each turn equally sized");
      scene.idle(70);
      scene.world().hide_section(util.from_to(12, 1, 2, 12, 1, 5), Dir::North);
      scene.world().hide_section(util.from_to(5, 1, 12, 2, 1, 12), Dir::West);
      bb = Aabb::of(util.at(5, 1, 5)).contract(0.0, 0.75, 0.0).inflate(3.0, 0.0, 3.0).expand_towards(0.85, 0.0, 0.85);
      scene.overlay().chase_bounding_box_outline(Palette::Green, startTrack, bb, 32);
      scene.idle(20);
      scene.overlay().chase_bounding_box_outline(Palette::Green, startTrack, bb.move_by(4.0, 0.0, 4.0), 32);
      scene.idle(30);
      scene.world().hide_section(util.from_to(12, 1, 6, 6, 1, 12), Dir::Up);
      scene.idle(5);
      scene.world().show_section(util.position(12, 1, 2), Dir::South);
      scene.idle(20);
      scene.overlay().show_controls(util.top_of_xyz(12, 0, 2), Pointing::Down, 10).right_click().with_item(trackStack.clone());
      scene.idle(10);
      scene.overlay().show_controls(util.top_of_xyz(2, 0, 12), Pointing::Down, 60).right_click().with_item(trackStack.clone()).while_ctrl();
      scene.idle(10);
      scene.overlay()
         .show_text(60)
         .point_at(util.top_of_xyz(2, 0, 12))
         .colored(Palette::Green)
         .attach_key_frame()
         .place_near_target()
         .text("Holding the sprint key while connecting...");
      scene.idle(50);
      let mut longBend = scene.world().show_independent_section(util.position(2, 2, 12), Dir::Down);
      scene.world().move_section(longBend, util.of(0.0, -1.0, 0.0), 0);
      scene.idle(30);
      scene.overlay()
         .show_text(60)
         .point_at(util.center_of_xyz(9, 1, 9))
         .colored(Palette::Green)
         .place_near_target()
         .text("...will create the longest fitting bend instead");
      scene.idle(70);
      scene.world().hide_independent_section(longBend, Dir::Up);
      scene.world().hide_section(util.position(12, 1, 2), Dir::Up);
      scene.idle(5);
      scene.world().hide_section(util.from_to(8, 1, 2, 2, 1, 8), Dir::Up);
      scene.idle(25);
      let mut slopeStart = scene.world().show_independent_section(util.from_to(12, 6, 2, 12, 9, 12), Dir::Down);
      scene.world().move_section(slopeStart, util.of(0.0, -5.0, 0.0), 0);
      scene.idle(10);
      scene.world().show_section_and_merge(util.from_to(2, 6, 2, 2, 7, 4), Dir::Down, slopeStart);
      scene.world().show_section_and_merge(util.from_to(2, 6, 6, 2, 9, 8), Dir::Down, slopeStart);
      scene.world().show_section_and_merge(util.from_to(2, 6, 10, 2, 11, 12), Dir::Down, slopeStart);
      scene.idle(20);
      scene.overlay().show_controls(util.top_of_xyz(12, 3, 11), Pointing::Left, 30).with_item(trackStack.clone());
      scene.idle(4);
      let mut smoothStone = item("minecraft:smooth_stone");
      scene.overlay().show_controls(util.top_of_xyz(12, 3, 11), Pointing::Right, 26).with_item(smoothStone.clone());
      scene.idle(30);
      scene.overlay().show_controls(util.top_of_xyz(2, 6, 11), Pointing::Left, 30).with_item(trackStack.clone());
      scene.idle(4);
      scene.overlay().show_controls(util.top_of_xyz(2, 6, 11), Pointing::Right, 26).with_item(smoothStone.clone());
      scene.idle(10);
      scene.world().show_section_and_merge(util.position(2, 12, 11), Dir::Down, slopeStart);
      scene.idle(2);
      scene.world().show_section_and_merge(util.from_to(11, 8, 10, 3, 11, 12), Dir::Up, slopeStart);
      scene.idle(20);
      scene.overlay()
         .show_text(100)
         .point_at(util.block_surface(util.at(9, 3, 10), Dir::North))
         .place_near_target()
         .attach_key_frame()
         .text("Materials in the off-hand will be paved under tracks automatically");
      scene.idle(80);
      scene.overlay().show_controls(util.top_of_xyz(12, 2, 7), Pointing::Left, 30).with_item(trackStack.clone());
      scene.idle(4);
      smoothStone = item("minecraft:smooth_stone_slab");
      scene.overlay().show_controls(util.top_of_xyz(12, 2, 7), Pointing::Right, 26).with_item(smoothStone.clone());
      scene.idle(30);
      scene.overlay().show_controls(util.top_of_xyz(2, 4, 7), Pointing::Left, 30).with_item(trackStack.clone());
      scene.idle(4);
      scene.overlay().show_controls(util.top_of_xyz(2, 4, 7), Pointing::Right, 26).with_item(smoothStone.clone());
      scene.idle(10);
      scene.world().show_section_and_merge(util.position(2, 10, 7), Dir::Down, slopeStart);
      scene.idle(2);
      scene.world().show_section_and_merge(util.from_to(11, 7, 6, 3, 11, 8), Dir::Up, slopeStart);
      scene.idle(20);
      scene.overlay().show_controls(util.top_of_xyz(12, 1, 3), Pointing::Left, 30).with_item(trackStack.clone());
      scene.idle(4);
      smoothStone = item("create:metal_girder");
      scene.overlay().show_controls(util.top_of_xyz(12, 1, 3), Pointing::Right, 26).with_item(smoothStone.clone());
      scene.idle(30);
      scene.overlay().show_controls(util.top_of_xyz(2, 2, 3), Pointing::Left, 30).with_item(trackStack.clone());
      scene.idle(4);
      scene.overlay().show_controls(util.top_of_xyz(2, 2, 3), Pointing::Right, 26).with_item(smoothStone.clone());
      scene.idle(10);
      scene.world().show_section_and_merge(util.position(2, 8, 3), Dir::Down, slopeStart);
}

pub fn portal(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("track_portal", "Tracks and the Nether");
      scene.configure_base_plate(0, 0, 9);
      scene.scale_scene_view(0.65);
      scene.set_scene_offset_y(-1.0);
      scene.show_base_plate();
      scene.world().show_section(util.from_to(2, 1, 7, 6, 6, 7), Dir::Up);
      scene.idle(10);

      for i in 1..=5 {
         scene.world().show_section(util.position(4, 1, i), Dir::Down);
         scene.idle(2);
      }

      scene.world().toggle_controls(util.at(4, 3, 3));
      scene.idle(15);
      scene.overlay().show_text(60).point_at(util.top_of_xyz(4, 0, 6)).place_near_target().attach_key_frame().text("Tracks placed up against a nether portal...");
      scene.idle(50);
      scene.world().show_section(util.position(4, 1, 6), Dir::Down);
      scene.idle(20);
      scene.overlay().show_text(70).point_at(util.top_of_xyz(4, 0, 6)).place_near_target().text("...will attempt to create a paired track on the other side");
      scene.idle(40);
      let mut t1 = scene.world().show_independent_section(util.from_to(5, 2, 1, 3, 3, 2), Dir::Down);
      let mut t2 = scene.world().show_independent_section(util.from_to(5, 2, 3, 3, 3, 3), Dir::Down);
      let mut t3 = scene.world().show_independent_section(util.from_to(5, 2, 4, 3, 3, 5), Dir::Down);
      let mut birb = scene.special().create_birb(util.center_of_xyz(4, 3, 2), ParrotPose::FacePointOfInterest);
      scene.special().conductor_birb(birb, true);
      scene.special().move_point_of_interest(util.at(4, 4, 10));
      scene.add_keyframe();
      scene.idle(30);

      for e in [t1, t2, t3] {
         scene.world().move_section(e, util.of(0.0, 0.0, 6.0), 30);
      }

      scene.special().move_parrot(birb, util.of(0.0, 0.0, 5.6), 28);
      scene.world().animate_bogey(util.at(4, 2, 3), -6.0, 30);

      for e in [t3, t2, t1] {
         scene.idle(2);
         scene.world().hide_independent_section(e, Dir::South);
      }

      scene.world().hide_section(util.layers(0, 1), Dir::Up);
      scene.rotate_camera_y(360.0);
      scene.idle(15);
      scene.special().move_point_of_interest(util.at(4, 4, 0));
      let mut nether = scene.world().show_independent_section(util.layers(7, 1), Dir::Up);
      scene.world().move_section(nether, util.of(0.0, -7.0, 0.0), 0);
      scene.special().move_parrot(birb, util.of(0.0, 0.0, -0.1), 1);
      scene.idle(25);
      let mut s1 = scene.world().show_independent_section_in_place(util.from_to(5, 2, 1, 3, 3, 5));
      scene.world().rotate_section(s1, 0.0, 180.0, 0.0, 0);
      scene.world().move_section(s1, util.of(0.0, 0.0, 3.5), 0);
      scene.world().move_section(s1, util.of(0.0, 0.0, -3.5), 18);
      scene.special().move_parrot(birb, util.of(0.0, 0.0, -3.5), 18);
      scene.world().animate_bogey(util.at(4, 2, 3), -3.5, 18);
      scene.idle(30);
      scene.overlay()
         .show_text(70)
         .point_at(util.top_of(util.at(3, 2, 3)))
         .attach_key_frame()
         .place_near_target()
         .text("Trains on this track are now able to travel across dimensions");
      scene.idle(40);
}

pub fn chunks(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("track_chunks", "Traversing unloaded Chunks");
      scene.configure_base_plate(0, 0, 9);
      scene.scale_scene_view(0.65);
      scene.remove_shadow();
      scene.set_scene_offset_y(-1.0);
      scene.world().cycle_block_property(util.at(5, 3, 4), "blaze");
      let mut stationElement = scene.world().show_independent_section(util.from_to(0, 0, 0, 8, 0, 8), Dir::Up);
      let mut stationTrackElement = scene.world().show_independent_section(util.position(0, 2, 0), Dir::Up);
      scene.world().show_section(util.position(0, 3, 0), Dir::Down);
      scene.idle(10);
      let mut vPlatform = util.from_to(7, 1, 6, 1, 2, 8);
      let mut vStation = util.position(7, 1, 1);
      let mut dPlatform = util.from_to(7, 3, 6, 1, 4, 8);
      let mut dStation = util.position(1, 1, 1);
      let mut train = util.from_to(6, 2, 3, 2, 3, 5);
      let mut track = util.from_to(7, 1, 4, 37, 1, 4);
      scene.world().animate_train_station(util.at(7, 1, 1), true);
      scene.world().toggle_controls(util.at(4, 3, 4));

      for i in (2..=6).rev() {
         scene.world().show_section_and_merge(util.position(i, 1, 4), Dir::Down, stationTrackElement);
         scene.idle(2);
      }

      scene.world().show_section_and_merge(vPlatform.clone(), Dir::North, stationElement);
      scene.idle(5);
      scene.world().show_section_and_merge(vStation.clone(), Dir::Down, stationElement);
      let mut birb = scene.special().create_birb(util.center_of_xyz(2, 2, 7), ParrotPose::FacePointOfInterest);
      scene.special().move_point_of_interest(util.at(4, 3, 4));
      scene.idle(5);
      let mut trainElement = scene.world().show_independent_section(train.clone(), Dir::Down);
      scene.idle(10);
      let mut trackElement = scene.world().show_independent_section(track.clone(), Dir::East);
      scene.world().move_section(trackElement, util.of(-36.0, 0.0, 0.0), 0);
      scene.idle(15);
      scene.overlay()
         .show_text(60)
         .point_at(util.top_of_xyz(1, 0, 4))
         .place_near_target()
         .attach_key_frame()
         .text("Tracks stay functional outside of loaded chunks");
      scene.idle(60);
      scene.idle(30);
      scene.world().animate_train_station(util.at(7, 1, 1), false);
      scene.world().move_section(trackElement, util.of(12.0, 0.0, 0.0), 120);
      scene.world().move_section(stationElement, util.of(12.0, 0.0, 0.0), 120);
      scene.world().move_section(stationTrackElement, util.of(12.0, 0.0, 0.0), 120);
      scene.world().animate_bogey(util.at(4, 2, 4), 12.0, 120);
      scene.special().move_parrot(birb, util.of(12.0, 0.0, 0.0), 120);
      scene.idle(15);
      scene.world().hide_independent_section_in_place(stationElement);
      scene.special().hide_element(birb, Dir::Up);
      scene.idle(10);
      scene.world().hide_independent_section_in_place(trainElement);
      scene.idle(5);
      scene.overlay().chase_bounding_box_outline(Palette::Blue, trainElement, Aabb::of(util.at(4, 2, 4)).inflate(1.0, 0.75, 0.5), 280);
      scene.idle(15);
      scene.overlay()
         .show_text(60)
         .point_at(util.block_surface(util.at(3, 2, 4), Dir::West))
         .place_near_target()
         .colored(Palette::Blue)
         .attach_key_frame()
         .text("Trains will travel through inactive sections of the world without issue");
      scene.idle(70);
      scene.overlay()
         .show_text(60)
         .point_at(util.block_surface(util.at(3, 2, 4), Dir::West))
         .place_near_target()
         .colored(Palette::Blue)
         .attach_key_frame()
         .text("They will still stop at stations or red signals");
      scene.idle(50);
      scene.world().move_section(trackElement, util.of(19.0, 0.0, 0.0), 190);
      scene.world().move_section(stationTrackElement, util.of(19.0, 0.0, 0.0), 190);
      scene.world().animate_bogey(util.at(4, 2, 4), 19.0, 190);
      scene.idle(30);
      scene.overlay()
         .show_text(90)
         .point_at(util.block_surface(util.at(3, 2, 4), Dir::West))
         .place_near_target()
         .colored(Palette::Red)
         .attach_key_frame()
         .text("However, Drills and other on-board machines will not operate");
      scene.idle(80);
      let mut stationElement = scene.world().show_independent_section_in_place(util.from_to(0, 0, 0, 8, 0, 8).add(dStation.clone()));
      let mut dPlatformElement = scene.world().show_independent_section_in_place(dPlatform.clone());
      let mut birb = scene.special().create_birb(util.center_of_xyz(-2, 2, 7), ParrotPose::FacePointOfInterest);
      scene.world().move_section(dPlatformElement, util.of(-8.0, -2.0, 0.0), 0);
      scene.world().move_section(stationElement, util.of(-8.0, 0.0, 0.0), 0);
      scene.world().move_section(stationElement, util.of(8.0, 0.0, 0.0), 80);
      scene.world().move_section(dPlatformElement, util.of(8.0, 0.0, 0.0), 80);
      scene.special().move_parrot(birb, util.of(8.0, 0.0, 0.0), 80);
      scene.idle(30);
      let mut trainElement = scene.world().show_independent_section_in_place(train.clone());
      scene.idle(20);
      scene.overlay()
         .show_text(90)
         .point_at(util.block_surface(util.at(3, 2, 4), Dir::West))
         .place_near_target()
         .attach_key_frame()
         .text("Once near a Player, the train will re-appear");
      scene.idle(30);
      scene.world().animate_train_station(util.at(1, 1, 1), true);
      scene.idle(30);
}


pub fn register(r: &mut Registry) {
    // `TrackMaterial.allBlocks()`: Create's own material is the andesite track.
    r.for_components(&["track"])
        .add_story_board("train_track/placement", placement, &[])
        .add_story_board("train_track/portal", portal, &[])
        .add_story_board("train_track/chunks", chunks, &[]);
}
