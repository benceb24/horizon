//! Create's `TrackObserverScenes` (P4b), transliterated (see `status/p3.md`).
#![allow(non_snake_case, unused_mut, unused_variables, unused_imports, unused_parens, clippy::all)]

use crate::ponder::prelude::*;
use crate::ponder::builder::{flip_dir, fluid_particle, jitter, pipe_axis_state, simple_particle};

pub fn observe(scene: &mut SceneBuilder<'_>, util: &Util) {
      scene.title("track_observer", "Detecting Trains");
      scene.configure_base_plate(1, 1, 9);
      scene.scale_scene_view(0.65);
      scene.set_scene_offset_y(-1.0);
      scene.show_base_plate();
      scene.world().toggle_controls(util.at(5, 3, 7));
      scene.special().move_point_of_interest(util.at(-10, 2, 7));
      let mut observer = util.position(5, 1, 4);
      let mut redstone = util.from_to(5, 1, 3, 5, 1, 2);
      let mut train1 = util.from_to(7, 2, 6, 3, 3, 8);
      let mut train2 = util.from_to(11, 2, 6, 8, 3, 8);
      let mut train2a = util.from_to(11, 2, 3, 8, 3, 5);
      let mut train2b = util.from_to(11, 2, 0, 8, 3, 2);

      for i in (0..=10).rev() {
         scene.world().show_section(util.position(i, 1, 7), Dir::Down);
         scene.idle(1);
      }

      scene.idle(10);
      let mut target = util.top_of_xyz(5, 0, 7);
      let mut bb = Aabb::new(target, target).move_by(0.0, 0.125, 0.0);
      scene.overlay().show_controls(target, Pointing::Down, 40).right_click().with_item(item("create:track_observer"));
      scene.idle(6);
      scene.overlay().chase_bounding_box_outline(Palette::Green, bb, bb, 1);
      scene.overlay().chase_bounding_box_outline(Palette::Green, bb, bb.inflate(0.45, 0.0625, 0.45), 60);
      scene.idle(10);
      scene.overlay().show_text(50).point_at(target).place_near_target().colored(Palette::Green).text("Select a Train Track then place the Observer nearby");
      scene.idle(20);
      scene.world().show_section(observer.clone(), Dir::Down);
      scene.idle(15);
      scene.overlay().chase_bounding_box_outline(Palette::Green, bb, Aabb::of(util.at(5, 1, 4)), 20);
      scene.idle(25);
      scene.overlay()
         .show_text(70)
         .point_at(util.block_surface(util.at(5, 1, 4), Dir::West))
         .attach_key_frame()
         .place_near_target()
         .text("The Observer will detect any Trains passing over the marker");
      scene.idle(20);
      scene.world().show_section(redstone.clone(), Dir::South);
      scene.idle(30);
      let mut trainInstance1 = scene.world().show_independent_section(train1.clone(), Dir::West);
      scene.world().move_section(trainInstance1, util.of(6.0, 0.0, 0.0), 0);
      scene.world().move_section(trainInstance1, util.of(-16.0, 0.0, 0.0), 80);
      scene.world().animate_bogey(util.at(5, 2, 7), 16.0, 80);
      let mut birb = scene.special().create_birb(util.center_of_xyz(12, 3, 7), ParrotPose::FacePointOfInterest);
      scene.special().move_parrot(birb, util.of(-16.0, 0.0, 0.0), 80);
      scene.idle(10);
      let mut trainInstance2 = scene.world().show_independent_section(train2.clone(), Dir::West);
      scene.world().move_section(trainInstance2, util.of(4.0, 0.0, 0.0), 0);
      scene.world().move_section(trainInstance2, util.of(-14.0, 0.0, 0.0), 70);
      scene.world().animate_bogey(util.at(9, 2, 7), 14.0, 70);
      let mut add = redstone.clone().add(observer.clone());
      scene.idle(13);
      scene.world().toggle_redstone_power(add.clone());
      scene.effects().indicate_redstone(util.at(5, 1, 4));
      scene.idle(20);
      scene.world().hide_independent_section(trainInstance1, Dir::West);
      scene.special().hide_element(birb, Dir::West);
      scene.idle(10);
      scene.world().toggle_redstone_power(add.clone());
      scene.idle(5);
      scene.world().hide_independent_section(trainInstance2, Dir::West);
      scene.idle(20);
      let mut target = util.top_of_xyz(5, 1, 4);
      Aabb::new(target, target);
      scene.overlay().show_centered_scroll_input(util.at(5, 1, 4), Dir::Up, 60);
      scene.overlay()
         .show_text(80)
         .point_at(util.top_of_xyz(5, 1, 4))
         .attach_key_frame()
         .place_near_target()
         .text("Observers can be filtered to activate for matching cargo");
      scene.idle(40);
      let mut waterBucket = item("minecraft:water_bucket");
      scene.overlay().show_controls(target, Pointing::Down, 30).with_item(waterBucket.clone());
      scene.idle(6);
      scene.world().set_filter_data(observer.clone(), waterBucket.clone());
      scene.idle(50);
      let mut trainInstance1 = scene.world().show_independent_section(train1.clone(), Dir::West);
      scene.world().move_section(trainInstance1, util.of(6.0, 0.0, 0.0), 0);
      scene.world().move_section(trainInstance1, util.of(-16.0, 0.0, 0.0), 80);
      scene.world().animate_bogey(util.at(5, 2, 7), 16.0, 80);
      let mut birb = scene.special().create_birb(util.center_of_xyz(12, 3, 7), ParrotPose::FacePointOfInterest);
      scene.special().move_parrot(birb, util.of(-16.0, 0.0, 0.0), 80);
      scene.idle(10);
      let mut trainInstance2 = scene.world().show_independent_section(train2b.clone(), Dir::West);
      scene.world().move_section(trainInstance2, util.of(4.0, 0.0, 6.0), 0);
      scene.world().move_section(trainInstance2, util.of(-14.0, 0.0, 0.0), 70);
      scene.world().animate_bogey(util.at(9, 2, 1), 14.0, 80);
      scene.idle(33);
      scene.world().hide_independent_section(trainInstance1, Dir::West);
      scene.special().hide_element(birb, Dir::West);
      scene.idle(10);
      scene.world().hide_independent_section(trainInstance2, Dir::West);
      scene.idle(20);
      let mut trainInstance1 = scene.world().show_independent_section(train1.clone(), Dir::West);
      scene.world().move_section(trainInstance1, util.of(6.0, 0.0, 0.0), 0);
      scene.world().move_section(trainInstance1, util.of(-16.0, 0.0, 0.0), 80);
      scene.world().animate_bogey(util.at(5, 2, 7), 16.0, 80);
      let mut birb = scene.special().create_birb(util.center_of_xyz(12, 3, 7), ParrotPose::FacePointOfInterest);
      scene.special().move_parrot(birb, util.of(-16.0, 0.0, 0.0), 80);
      scene.idle(10);
      let mut trainInstance2 = scene.world().show_independent_section(train2a.clone(), Dir::West);
      scene.world().move_section(trainInstance2, util.of(4.0, 0.0, 3.0), 0);
      scene.world().move_section(trainInstance2, util.of(-14.0, 0.0, 0.0), 70);
      scene.world().animate_bogey(util.at(9, 2, 4), 14.0, 70);
      scene.idle(13);
      scene.world().toggle_redstone_power(add.clone());
      scene.effects().indicate_redstone(util.at(5, 1, 4));
      scene.idle(20);
      scene.world().hide_independent_section(trainInstance1, Dir::West);
      scene.special().hide_element(birb, Dir::West);
      scene.idle(10);
      scene.world().toggle_redstone_power(add.clone());
      scene.idle(5);
      scene.world().hide_independent_section(trainInstance2, Dir::West);
}


pub fn register(r: &mut Registry) {
    r.for_components(&["track_observer"]).add_story_board("train_observer", observe, &[]);
}
