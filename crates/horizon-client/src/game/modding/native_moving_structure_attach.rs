//! Entities kept at a point of a moving structure (`structure_attach_entity`): Create's seats on a
//! contraption or a train carriage. The server puts each at `pose × local` after the poses are
//! set each tick; clients are told (`horizon:structure_sync` riders) and put their copies of it,
//! and of what stands on the structure, at the pose they draw, so nothing lags its structure.
//! A player riding one, or standing on a structure, turns their view with it each frame
//! (Create's `ContraptionPlayerPassengerRotation`).
use super::Game;
use super::commands::Target;
use super::native_moving_structures::{Attached, Body, Pose};
use glam::DVec3;
use horizon_core::geometry::Vec3;
use mod_api::{
    AttachedEntity, ClientAttachedEntity, EntityRef, MovingStructureError as Refused,
    MovingStructureId,
};

/// The heading of `rotation` in vanilla yaw degrees (from south towards west), or None when it
/// turns its forward direction near vertical.
pub(crate) fn heading(rotation: glam::DQuat) -> Option<f64> {
    let forward = rotation * DVec3::Z;
    (forward.y.abs() < 0.9 && forward.x.hypot(forward.z) > 0.1)
        .then(|| -forward.x.atan2(forward.z).to_degrees())
}

/// The shortest turn from `from` to `to`, in degrees.
fn angle_diff(from: f64, to: f64) -> f64 {
    (to - from + 540.0).rem_euclid(360.0) - 180.0
}

/// Whether feet at level point `feet` are over `body` at `pose`: inside its footprint (half a
/// block of margin) and no lower than its lowest block, no more than a few blocks over its top.
/// A player who jumped off its floor stays in its frame while this holds.
pub(crate) fn over(body: &Body, pose: Pose, feet: DVec3) -> bool {
    let local = pose.to_local(body.pivot, feet);
    let [lo, hi] = body.bounds;
    let within =
        |k: usize| local[k] >= f64::from(lo[k]) - 0.5 && local[k] <= f64::from(hi[k]) + 1.5;
    within(0) && within(2) && local.y >= f64::from(lo[1]) && local.y <= f64::from(hi[1]) + 1.0 + 4.0
}

impl Game<'_> {
    /// `ServerHost::structure_attach_entity`.
    pub(super) fn structure_attach_entity(
        &mut self,
        id: MovingStructureId,
        entity: EntityRef,
        local: [f64; 3],
    ) -> Result<(), Refused> {
        if !self.is_logical_server() {
            return Err(Refused::Unavailable);
        }
        self.moving_structures_ready();
        if !local.iter().all(|v| v.is_finite()) {
            return Err(Refused::NotFinite);
        }
        if !self.moving_structures.bodies.contains_key(&id.raw()) {
            return Err(Refused::Unknown);
        }
        match self.native_entity_target(entity) {
            None | Some(Target::Player | Target::Guest(_)) => return Err(Refused::Unknown),
            Some(_) => {}
        }
        let uuid = self.entity_uuid(entity);
        let _ = self.structure_detach_entity(entity);
        let Some(body) = self.moving_structures.bodies.get_mut(&id.raw()) else {
            return Err(Refused::Unknown);
        };
        body.attached.push(Attached {
            entity: Some(entity.id()),
            uuid: uuid.map(horizon_client::lan::playerdata::uuid_ints),
            local: DVec3::from_array(local),
        });
        body.attached_dirty = true;
        self.moving_structures.dirty = true;
        // Placed at once, so a rider seated this tick sits where the seat is.
        self.place_attached_entities();
        Ok(())
    }

    /// `ServerHost::structure_detach_entity`.
    pub(super) fn structure_detach_entity(
        &mut self,
        entity: EntityRef,
    ) -> Option<MovingStructureId> {
        if !self.is_logical_server() || self.native_lifecycle.epoch() != Some(entity.epoch()) {
            return None;
        }
        self.moving_structures_ready();
        let structures = &mut self.moving_structures;
        for (id, body) in structures.bodies.iter_mut() {
            if let Some(i) = body
                .attached
                .iter()
                .position(|a| a.entity == Some(entity.id()))
            {
                body.attached.remove(i);
                body.attached_dirty = true;
                structures.dirty = true;
                return Some(MovingStructureId::from_raw(*id));
            }
        }
        None
    }

    /// `ServerHost::structure_attached`.
    pub(super) fn structure_attached(&self, id: MovingStructureId) -> Vec<AttachedEntity> {
        if !self.is_logical_server() {
            return Vec::new();
        }
        let (Some(body), Some(epoch)) = (
            self.moving_structures.bodies.get(&id.raw()),
            self.native_lifecycle.epoch(),
        ) else {
            return Vec::new();
        };
        body.attached
            .iter()
            .filter_map(|a| {
                Some(AttachedEntity::new(
                    EntityRef::new(epoch, a.entity?),
                    a.local.to_array(),
                ))
            })
            .collect()
    }

    /// `ClientHost::client_structure_attached`.
    pub(super) fn client_structure_attached(
        &self,
        id: MovingStructureId,
    ) -> Vec<ClientAttachedEntity> {
        if self.remote.is_none() {
            return Vec::new();
        }
        let Some(body) = self.moving_structures.held.get(&id.raw()) else {
            return Vec::new();
        };
        let pose = body
            .shown
            .lerp(body.pose, self.clock.fraction().clamp(0.0, 1.0));
        body.attached
            .iter()
            .filter_map(|a| {
                let drawn = pose.to_world(body.pivot, a.local);
                Some(ClientAttachedEntity::new(
                    a.entity?,
                    a.local.to_array(),
                    drawn.to_array(),
                ))
            })
            .collect()
    }

    /// On the server, for the level being ticked: each attached entity goes to its point at its
    /// structure's pose now, an entity waiting to load is looked for by its UUID, and an entity
    /// that is gone waits for its UUID again. A mob riding one turns with the structure. Run
    /// after the structures move by their motion and again after `level_tick_post`, where mods
    /// set poses.
    pub(in crate::game) fn place_attached_entities(&mut self) {
        if !self.is_logical_server() || self.moving_structures.bodies.is_empty() {
            return;
        }
        let Some(epoch) = self.native_lifecycle.epoch() else {
            return;
        };
        let level = self.dim.key();
        // (structure, attachment index, entity, where, yaw turn since it was last placed)
        let mut work: Vec<(u64, usize, Option<u32>, [f64; 3], f32)> = Vec::new();
        for (sid, body) in self.moving_structures.in_level(level, false) {
            if body.attached.is_empty() {
                continue;
            }
            let turn = match (heading(body.pose.rotation), heading(body.placed.rotation)) {
                (Some(now), Some(then)) => angle_diff(then, now) as f32,
                _ => 0.0,
            };
            for (k, a) in body.attached.iter().enumerate() {
                let found = a
                    .entity
                    .filter(|e| {
                        self.native_entity_target(EntityRef::new(epoch, *e))
                            .is_some()
                    })
                    .or_else(|| {
                        let uuid = horizon_client::lan::playerdata::ints_uuid(a.uuid?);
                        self.entity_by_uuid(mod_api::EntityUuid(uuid))
                            .map(|e| e.id())
                    });
                let at = body.pose.to_world(body.pivot, a.local).to_array();
                work.push((sid, k, found, at, turn));
            }
        }
        for (sid, k, found, at, turn) in work {
            if let Some(body) = self.moving_structures.bodies.get_mut(&sid)
                && let Some(a) = body.attached.get_mut(k)
                && a.entity != found
            {
                a.entity = found;
                body.attached_dirty = true;
            }
            let Some(id) = found else {
                continue;
            };
            let Some(t) = self.native_entity_target(EntityRef::new(epoch, id)) else {
                continue;
            };
            let was = self.target_position(t);
            self.put_attached(t, at);
            // Its mob riders were placed in their own tick, before the seat moved: move them
            // by what the seat moved, so they don't trail it by a tick.
            let by = was.map_or(Vec3::ZERO, |w| {
                Vec3::new(at[0] - w[0], at[1] - w[1], at[2] - w[2])
            });
            for m in self.mobs.iter_mut().filter(|m| m.extra.mount == Some(id)) {
                if by != Vec3::ZERO {
                    m.position = m.position.add_vector(by);
                    m.needs_sync = true;
                }
                if turn != 0.0 {
                    m.yaw += turn;
                    m.body_yaw += turn;
                    m.head_yaw += turn;
                }
            }
        }
        for body in self.moving_structures.bodies.values_mut() {
            if body.level == level {
                body.placed = body.pose;
            }
        }
    }

    /// Puts entity `t` at `at` in place, keeping what rides it and what it rides.
    fn put_attached(&mut self, t: Target, at: [f64; 3]) {
        let v = Vec3::new(at[0], at[1], at[2]);
        match t {
            Target::Player | Target::Guest(_) => {}
            Target::Mob(id) => {
                if let Some(m) = self.mobs.iter_mut().find(|m| m.id == id) {
                    if m.position != v {
                        m.position = v;
                        m.needs_sync = true;
                    }
                    m.velocity = Vec3::ZERO;
                    m.fall_distance = 0.0;
                    m.ai.nav.stop();
                }
            }
            Target::Other(id) => {
                if let Some(i) = self.others.iter().position(|e| e.id == id) {
                    self.others.update(i, |o| o.position = v);
                }
            }
            other => {
                if self.target_position(other) != Some(at) {
                    self.teleport_to(other, at, None, false);
                }
            }
        }
    }

    /// On a client, after its structures took this tick's poses: its copies of the entities
    /// attached to them and of those standing on them go to their points at the pose drawn
    /// from (the tick before) and to (now), so they are drawn with the structure.
    pub(in crate::game) fn place_client_riders(&mut self) {
        let structures = &mut self.moving_structures;
        structures.drawn_attached.clear();
        if structures.held.is_empty() {
            return;
        }
        let level = self.dim.key();
        let me = self.remote.as_ref().map(|r| r.entity_id as u32);
        let mut placements = Vec::new();
        for (&sid, body) in structures.held.iter() {
            if body.level != level {
                continue;
            }
            let attached = body
                .attached
                .iter()
                .filter_map(|a| Some((a.entity?, a.local)));
            for (entity, local) in attached {
                let from = body.shown.to_world(body.pivot, local);
                let to = body.pose.to_world(body.pivot, local);
                structures.drawn_attached.insert(entity, (sid, from, to));
                placements.push((entity, from, to));
            }
            for &(entity, local) in &body.standing {
                if Some(entity) == me {
                    continue;
                }
                let from = body.shown.to_world(body.pivot, local);
                let to = body.pose.to_world(body.pivot, local);
                placements.push((entity, from, to));
            }
        }
        for (entity, from, to) in placements {
            self.put_client_copy(entity, from, to);
        }
    }

    /// Puts the client's copy of entity `id` at `to`, drawn from `from` over the tick.
    fn put_client_copy(&mut self, id: u32, from: DVec3, to: DVec3) {
        let (f, v) = (
            Vec3::new(from.x, from.y, from.z),
            Vec3::new(to.x, to.y, to.z),
        );
        if let Some(i) = self.interactions.get_mut(&(id as i32)) {
            i.position = v;
        } else if let Some(i) = self.others.iter().position(|e| e.id == id) {
            self.others.update(i, |o| o.position = v);
        } else if let Some(m) = self.mobs.iter_mut().find(|m| m.id == id) {
            m.previous = f;
            m.position = v;
            m.velocity = Vec3::ZERO;
        } else if let Some(i) = self.dropped.iter().position(|e| e.id == id) {
            self.dropped.update(i, |item| {
                item.previous = f;
                item.position = v;
                item.velocity = Vec3::ZERO;
            });
        } else if let Some(a) = self.armor_stands.iter_mut().find(|a| a.id == id) {
            a.previous = f;
            a.position = v;
        }
    }

    /// Where the client draws attached entity `id` from and to over this tick, if it is one.
    pub(in crate::game) fn attached_drawn(&self, id: u32) -> Option<(DVec3, DVec3)> {
        self.moving_structures
            .drawn_attached
            .get(&id)
            .map(|&(_, from, to)| (from, to))
    }

    /// Once a frame, on a client: the window's player turns its view with the structure it
    /// rides a seat of or stands on, by how much the drawn structure turned since the last frame.
    pub(in crate::game) fn turn_with_moving_structure(&mut self) {
        self.log_moving_structure_frame();
        let structures = &mut self.moving_structures;
        let on = self
            .riding
            .and_then(|r| structures.drawn_attached.get(&r).map(|&(sid, _, _)| sid))
            .or(structures.carried_by);
        let Some(sid) = on else {
            structures.frame_turn = None;
            return;
        };
        let Some(body) = structures.held.get(&sid) else {
            structures.frame_turn = None;
            return;
        };
        let alpha = self.clock.fraction().clamp(0.0, 1.0);
        let Some(yaw) = heading(body.shown.rotation.slerp(body.pose.rotation, alpha)) else {
            structures.frame_turn = None;
            return;
        };
        let last = structures.frame_turn.replace((sid, yaw));
        let Some((was, before)) = last else {
            return;
        };
        if was != sid {
            return;
        }
        let turn = angle_diff(before, yaw) as f32;
        if turn == 0.0 {
            return;
        }
        self.yaw += turn;
        if let Some(player) = self.player.as_mut() {
            player.yaw += turn;
        }
    }
}

impl Game<'_> {
    /// With `HORIZON_STRUCTURE_FRAME_LOG` set, a debug line a frame for each structure the window
    /// holds: its drawn pose, and the window's player drawn in its frame (where a rider or a
    /// player standing on it should stay put). How smoothness is measured; off by default.
    fn log_moving_structure_frame(&self) {
        static ON: std::sync::LazyLock<bool> =
            std::sync::LazyLock::new(|| std::env::var_os("HORIZON_STRUCTURE_FRAME_LOG").is_some());
        if !*ON || self.moving_structures.held.is_empty() {
            return;
        }
        let alpha = self.clock.fraction().clamp(0.0, 1.0);
        let player = self.player.as_ref().map(|p| {
            let (a, b) = (self.previous_position, p.position);
            DVec3::new(a.x, a.y, a.z).lerp(DVec3::new(b.x, b.y, b.z), alpha)
        });
        for (id, body) in &self.moving_structures.held {
            let pose = body.shown.lerp(body.pose, alpha);
            let p = pose.position;
            let local = player.map(|feet| pose.to_local(body.pivot, feet));
            log::info!(
                "structure-frame {:.6} #{id} alpha {alpha:.4} pose {:.4} {:.4} {:.4} heading {:.3} player {:?} local {:?} yaw {:.3} riding {:?}",
                self.started.elapsed().as_secs_f64(),
                p.x,
                p.y,
                p.z,
                heading(pose.rotation).unwrap_or(f64::NAN),
                player.map(|v| [v.x, v.y, v.z].map(|c| (c * 1e4).round() / 1e4)),
                local.map(|v| [v.x, v.y, v.z].map(|c| (c * 1e4).round() / 1e4)),
                self.yaw,
                self.riding,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DQuat;

    #[test]
    fn heading_follows_a_turn_about_the_vertical_axis() {
        // A quarter turn counterclockwise from above takes south to east: yaw -90.
        let q = DQuat::from_axis_angle(DVec3::Y, 90f64.to_radians());
        assert!((heading(q).unwrap() + 90.0).abs() < 1e-9);
        assert!(heading(DQuat::from_axis_angle(DVec3::X, 90f64.to_radians())).is_none());
        assert!((angle_diff(170.0, -170.0) - 20.0).abs() < 1e-9);
        assert!((angle_diff(-170.0, 170.0) + 20.0).abs() < 1e-9);
    }
}
