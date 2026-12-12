//! What moving structures do to what touches them (Create's `ContraptionCollider`, simplified):
//! their blocks' collision boxes stop players, items and other movers as an entity's box
//! (`EntityGetter.getEntityCollisions`) stops them; what stands on one is carried along with
//! it, turned with it; and what one moves into is pushed out of it. The window's player is
//! carried on its client (its own moves are its client's), the server's items and mobs on the
//! server, and the server's move checks count a structure as ground.
//!
//! A turned block's box is the box round its turned corners: exact for quarter turns, a little
//! large between them.
use super::Game;
use super::native_moving_structures::{Body, Pose};
use glam::DVec3;
use horizon_core::geometry::{Aabb, Vec3};

/// How far below an entity's feet a structure's box still counts as what it stands on.
const STAND_DEPTH: f64 = 0.1;
/// A carry further than this in one tick is a teleport of the structure, not a ride.
const MAX_CARRY: f64 = 8.0;

fn aabb([a, b, c, d, e, f]: [f64; 6]) -> Aabb {
    Aabb::new(Vec3::new(a, b, c), Vec3::new(d, e, f))
}

fn overlaps(a: &[f64; 6], b: &[f64; 6]) -> bool {
    a[0] < b[3] && a[3] > b[0] && a[1] < b[4] && a[4] > b[1] && a[2] < b[5] && a[5] > b[2]
}

/// The level box round local box `b` of a structure at `pose` turning about `pivot`.
pub(crate) fn world_box(pose: Pose, pivot: DVec3, b: &[f64; 6]) -> [f64; 6] {
    let mut lo = DVec3::splat(f64::INFINITY);
    let mut hi = DVec3::splat(f64::NEG_INFINITY);
    for i in 0..8 {
        let corner = DVec3::new(
            if i & 1 == 0 { b[0] } else { b[3] },
            if i & 2 == 0 { b[1] } else { b[4] },
            if i & 4 == 0 { b[2] } else { b[5] },
        );
        let w = pose.to_world(pivot, corner);
        lo = lo.min(w);
        hi = hi.max(w);
    }
    [lo.x, lo.y, lo.z, hi.x, hi.y, hi.z]
}

/// The level boxes of `body` at `pose` that meet `near`.
fn boxes_near(body: &Body, pose: Pose, near: &[f64; 6], out: &mut Vec<[f64; 6]>) {
    let reach = body.reach();
    let p = pose.position;
    let whole = [
        p.x - reach,
        p.y - reach,
        p.z - reach,
        p.x + reach,
        p.y + reach,
        p.z + reach,
    ];
    if !overlaps(&whole, near) {
        return;
    }
    out.extend(
        body.boxes
            .iter()
            .map(|b| world_box(pose, body.pivot, b))
            .filter(|w| overlaps(w, near)),
    );
}

/// Whether a mover with box `bounds` stands on `body` at `pose`: a point of its bottom face,
/// just below its feet, is inside one of the body's blocks.
pub(crate) fn stands_on(body: &Body, pose: Pose, bounds: &[f64; 6]) -> bool {
    let y = bounds[1] - STAND_DEPTH / 2.0;
    let (cx, cz) = ((bounds[0] + bounds[3]) / 2.0, (bounds[2] + bounds[5]) / 2.0);
    // Only off the very edge: a player who stepped onto a stair's rim overlaps it by little.
    let inset = 0.001;
    let points = [
        (cx, cz),
        (bounds[0] + inset, bounds[2] + inset),
        (bounds[3] - inset, bounds[2] + inset),
        (bounds[0] + inset, bounds[5] - inset),
        (bounds[3] - inset, bounds[5] - inset),
    ];
    points.iter().any(|&(x, z)| {
        let local = pose.to_local(body.pivot, DVec3::new(x, y, z));
        body.boxes.iter().any(|b| {
            // A little up into the block too: the mover rests on its top face.
            local.x >= b[0]
                && local.x <= b[3]
                && local.z >= b[2]
                && local.z <= b[5]
                && local.y >= b[1] - STAND_DEPTH
                && local.y <= b[4] + STAND_DEPTH
        })
    })
}

/// Where a point a mover stood on at `from` is at `to`, as an offset, and the turn about the
/// vertical axis in degrees of yaw (vanilla's: positive turns from south towards west).
pub(crate) fn carry(body: &Body, from: Pose, to: Pose, feet: DVec3) -> Option<(DVec3, f32)> {
    if from == to {
        return None;
    }
    let moved = to.to_world(body.pivot, from.to_local(body.pivot, feet)) - feet;
    if !moved.is_finite() || moved.length() > MAX_CARRY {
        return None;
    }
    let turn = to.rotation * from.rotation.inverse();
    let forward = turn * DVec3::Z;
    let yaw = if forward.y.abs() < 0.9 && forward.x.hypot(forward.z) > 0.1 {
        // The angle from south towards east, counterclockwise from above: yaw goes the other way.
        -(forward.x.atan2(forward.z).to_degrees()) as f32
    } else {
        0.0
    };
    Some((moved, yaw))
}

/// The smallest move that takes box `bounds` out of the level boxes `boxes`, one axis at a
/// time, the one with least overlap; zero when they don't meet. A box mostly above the one it
/// meets goes up.
pub(crate) fn push_out(bounds: &[f64; 6], boxes: &[[f64; 6]]) -> DVec3 {
    let mut b = *bounds;
    let mut total = DVec3::ZERO;
    for _ in 0..4 {
        let Some(hit) = boxes.iter().find(|w| overlaps(&b, w)) else {
            break;
        };
        let mut best = DVec3::ZERO;
        let mut least = f64::INFINITY;
        for axis in 0..3 {
            let up = hit[axis + 3] - b[axis];
            let down = b[axis + 3] - hit[axis];
            for (amount, sign) in [(up, 1.0), (down, -1.0)] {
                // Up is preferred: a mover a platform rises under rides it.
                let cost = if axis == 1 && sign > 0.0 {
                    amount * 0.5
                } else {
                    amount
                };
                if amount > 0.0 && cost < least {
                    least = cost;
                    best = DVec3::ZERO;
                    best[axis] = sign * (amount + 1e-7);
                }
            }
        }
        if least > 2.0 {
            break;
        }
        for k in 0..3 {
            b[k] += best[k];
            b[k + 3] += best[k];
        }
        total += best;
    }
    total
}

/// A client tick of the structures it holds: each is drawn over this tick from where it was to
/// the next pose the server sent, one server pose a tick. One more stays queued against the
/// next tick's packet coming late; more than that are skipped, so it never falls behind.
pub(crate) fn advance_held_structures(held: &mut std::collections::BTreeMap<u64, Body>) {
    for body in held.values_mut() {
        body.shown = body.pose;
        if let Some(next) = body.pending.pop_front() {
            body.pose = next;
            if let Some(standing) = body.next_standing.take() {
                body.standing = standing;
            }
        }
        while body.pending.len() > 1 {
            if let Some(next) = body.pending.pop_front() {
                body.pose = next;
            }
        }
    }
}

fn bounds_of(b: Aabb) -> [f64; 6] {
    let (lo, hi) = (b.min_position(), b.max_position());
    [lo.x, lo.y, lo.z, hi.x, hi.y, hi.z]
}

impl Game<'_> {
    /// Whether this game holds the server's structures (else a client's copies).
    fn structures_are_clients(&self) -> bool {
        !self.is_logical_server()
    }

    /// The level boxes of the structures of the window's or the server's level being ticked
    /// that meet `near`, for movers' collisions.
    pub(in crate::game) fn moving_structure_boxes(&self, near: [f64; 6]) -> Vec<Aabb> {
        let client = self.structures_are_clients();
        let structures = &self.moving_structures;
        if (client && structures.held.is_empty()) || (!client && structures.bodies.is_empty()) {
            return Vec::new();
        }
        let mut out = Vec::new();
        for (_, body) in structures.in_level(self.dim.key(), client) {
            boxes_near(body, body.pose, &near, &mut out);
        }
        out.into_iter().map(aabb).collect()
    }

    /// Before the window's player moves: carried by the structure it stood on since the last
    /// tick (or jumped from, while it is over it), pushed out of any that moved into it. Its
    /// copies of the entities on structures go where the structures are drawn
    /// (`place_client_riders`). The view turns with the structure each frame instead
    /// (`turn_with_moving_structure`).
    pub(in crate::game) fn carry_local_player(&mut self) {
        advance_held_structures(&mut self.moving_structures.held);
        self.moving_structures.carry_offset = DVec3::ZERO;
        self.place_client_riders();
        let leaving = std::mem::take(&mut self.moving_structures.leaving);
        if self.moving_structures.held.is_empty() && leaving.is_empty() {
            self.moving_structures.carried_by = None;
            return;
        }
        let level = self.dim.key();
        let mut moved = DVec3::ZERO;
        let mut on = None;
        let seated = self
            .riding
            .and_then(|r| self.moving_structures.drawn_attached.get(&r))
            .map(|&(sid, _, _)| sid);
        if let Some(sid) = seated {
            // A seat of a structure: the ride puts the player on it.
            on = Some(sid);
        } else if let Some(player) = self.player.as_ref() {
            let bounds = bounds_of(player.bounds());
            let feet = DVec3::new(player.position.x, player.position.y, player.position.z);
            for (sid, body) in self.moving_structures.in_level(level, true) {
                if stands_on(body, body.carried, &bounds) {
                    // Standing on it counts even in a tick it didn't move (a late pose), so a
                    // jump in the next tick still knows the frame it left.
                    if let Some((by, _)) = carry(body, body.carried, body.pose, feet) {
                        moved = by;
                    }
                    on = Some(sid);
                    break;
                }
            }
            if on.is_none() {
                for body in leaving.iter().filter(|b| b.level == level) {
                    if stands_on(body, body.carried, &bounds)
                        && let Some((by, _)) = carry(body, body.carried, body.pose, feet)
                    {
                        moved = by;
                        break;
                    }
                }
            }
            // In the air over the structure it jumped from: still in its frame, so a jump on
            // a fast platform lands where it was taken from.
            // `on_ground` can still be set in the tick the jump lifted the feet off the floor;
            // rising counts as in the air, standing on something else doesn't.
            if on.is_none()
                && moved == DVec3::ZERO
                && (!player.ground.on_ground || player.velocity.y > 0.0)
                && let Some(sid) = self.moving_structures.carried_by
                && let Some(body) = self.moving_structures.held.get(&sid)
                && body.level == level
                && super::native_moving_structure_attach::over(body, body.carried, feet)
            {
                if let Some((by, _)) = carry(body, body.carried, body.pose, feet) {
                    moved = by;
                }
                on = Some(sid);
            }
        }
        if std::env::var_os("HORIZON_STRUCTURE_FRAME_LOG").is_some()
            && let Some(player) = self.player.as_ref()
        {
            let feet = DVec3::new(player.position.x, player.position.y, player.position.z);
            let over = self.moving_structures.carried_by.and_then(|sid| {
                let body = self.moving_structures.held.get(&sid)?;
                Some((
                    super::native_moving_structure_attach::over(body, body.carried, feet),
                    body.carried.to_local(body.pivot, feet),
                ))
            });
            log::info!(
                "structure-carry was {:?} now {on:?} moved {moved:?} on_ground {} over {over:?} seated {seated:?}",
                self.moving_structures.carried_by,
                player.ground.on_ground,
            );
        }
        self.moving_structures.carried_by = on;
        for body in self.moving_structures.held.values_mut() {
            body.carried = body.pose;
        }
        if seated.is_some() {
            return;
        }
        let Some(player) = self.player.as_mut() else {
            return;
        };
        if moved != DVec3::ZERO {
            player.position = player
                .position
                .add_vector(Vec3::new(moved.x, moved.y, moved.z));
        }
        let bounds = bounds_of(player.bounds());
        let mut boxes = Vec::new();
        for (_, body) in self.moving_structures.in_level(level, true) {
            boxes_near(body, body.pose, &bounds, &mut boxes);
        }
        let push = push_out(&bounds, &boxes);
        if push != DVec3::ZERO {
            player.position = player
                .position
                .add_vector(Vec3::new(push.x, push.y, push.z));
            if push.y > 0.0 && player.velocity.y < 0.0 {
                player.velocity = Vec3::new(player.velocity.x, 0.0, player.velocity.z);
            }
        }
        self.moving_structures.carry_offset = moved + push;
    }

    /// On the server, as the structures of the level being ticked moved: its dropped items and
    /// mobs that stood on one are carried with it, and those one moved into are pushed out.
    pub(in crate::game) fn carry_on_moving_structures(&mut self) {
        let level = self.dim.key();
        let moving: Vec<u64> = self
            .moving_structures
            .in_level(level, false)
            .filter(|(_, b)| b.carried != b.pose)
            .map(|(id, _)| id)
            .collect();
        if moving.is_empty() {
            return;
        }
        let structures = &self.moving_structures;
        // Each carried entity's structure and its feet's local point after the carry, for the
        // clients (`Body::standing`).
        let ride =
            |bounds: [f64; 6], position: Vec3| -> Option<(DVec3, DVec3, Option<(u64, DVec3)>)> {
                let feet = DVec3::new(position.x, position.y, position.z);
                let mut moved = DVec3::ZERO;
                let mut on = None;
                let mut boxes = Vec::new();
                for id in &moving {
                    let body = &structures.bodies[id];
                    if on.is_none()
                        && stands_on(body, body.carried, &bounds)
                        && let Some((by, _)) = carry(body, body.carried, body.pose, feet)
                    {
                        moved = by;
                        on = Some((*id, body.pose.to_local(body.pivot, feet + by)));
                    }
                    let shifted = [
                        bounds[0] + moved.x,
                        bounds[1] + moved.y,
                        bounds[2] + moved.z,
                        bounds[3] + moved.x,
                        bounds[4] + moved.y,
                        bounds[5] + moved.z,
                    ];
                    boxes_near(body, body.pose, &shifted, &mut boxes);
                }
                let shifted = [0, 1, 2, 3, 4, 5].map(|k| bounds[k] + moved[k % 3]);
                let push = push_out(&shifted, &boxes);
                let total = moved + push;
                (total != DVec3::ZERO || on.is_some()).then_some((total, push, on))
            };
        let mut item_moves = Vec::new();
        for (i, item) in self.dropped.iter().enumerate() {
            if let Some(m) = ride(bounds_of(item.bounds()), item.position) {
                item_moves.push((i, m));
            }
        }
        let mut mob_moves = Vec::new();
        for (i, mob) in self.mobs.iter().enumerate() {
            if let Some(m) = ride(bounds_of(mob.bounds()), mob.position) {
                mob_moves.push((i, m));
            }
        }
        let mut standing: Vec<(u64, u32, DVec3)> = Vec::new();
        for &(i, (_, _, on)) in &item_moves {
            if let Some((sid, local)) = on {
                standing.push((sid, self.dropped[i].id, local));
            }
        }
        for &(i, (_, _, on)) in &mob_moves {
            if let Some((sid, local)) = on {
                standing.push((sid, self.mobs[i].id, local));
            }
        }
        for (i, (by, push, _)) in item_moves {
            self.dropped.update(i, |item| {
                item.position = item.position.add_vector(Vec3::new(by.x, by.y, by.z));
                if push.y > 0.0 && item.velocity.y < 0.0 {
                    item.velocity = Vec3::new(item.velocity.x, 0.0, item.velocity.z);
                    item.on_ground = true;
                }
            });
        }
        for (i, (by, push, _)) in mob_moves {
            self.mobs.update(i, |mob| {
                mob.position = mob.position.add_vector(Vec3::new(by.x, by.y, by.z));
                if push.y > 0.0 && mob.velocity.y < 0.0 {
                    mob.velocity = Vec3::new(mob.velocity.x, 0.0, mob.velocity.z);
                    mob.on_ground = true;
                }
            });
        }
        for body in self.moving_structures.bodies.values_mut() {
            if body.level == level {
                body.carried = body.pose;
            }
        }
        for (sid, entity, local) in standing {
            if let Some(body) = self.moving_structures.bodies.get_mut(&sid) {
                body.standing.push((entity, local));
            }
        }
    }

    /// The level boxes of every server structure, by level id, for the hub's move checks:
    /// a player on one stands on ground and does not float.
    pub(in crate::game) fn moving_structure_support(&self) -> Vec<(String, [f64; 6])> {
        let mut out = Vec::new();
        for body in self.moving_structures.bodies.values() {
            let Some(level) = mod_api::__private::dimension_id(body.level) else {
                continue;
            };
            out.extend(
                body.boxes
                    .iter()
                    .map(|b| (level.to_owned(), world_box(body.pose, body.pivot, b))),
            );
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DQuat;

    fn platform(pose: Pose) -> Body {
        // A 3x1x3 floor round the anchor, turning about its centre block's centre.
        let mut boxes = Vec::new();
        for x in -1..=1 {
            for z in -1..=1 {
                let (x, z) = (f64::from(x), f64::from(z));
                boxes.push([x, 0.0, z, x + 1.0, 1.0, z + 1.0]);
            }
        }
        Body::for_tests(DVec3::splat(0.5), [[-1, 0, -1], [1, 0, 1]], boxes, pose)
    }

    fn at(x: f64, y: f64, z: f64) -> Pose {
        Pose {
            position: DVec3::new(x, y, z),
            rotation: DQuat::IDENTITY,
        }
    }

    fn player_box(feet: DVec3) -> [f64; 6] {
        [
            feet.x - 0.3,
            feet.y,
            feet.z - 0.3,
            feet.x + 0.3,
            feet.y + 1.8,
            feet.z + 0.3,
        ]
    }

    #[test]
    fn a_pose_arriving_mid_tick_waits_for_the_next_tick_and_late_ones_catch_up() {
        let mut held = std::collections::BTreeMap::new();
        held.insert(1, platform(at(0.0, 0.0, 0.0)));
        let drawn = |held: &std::collections::BTreeMap<u64, Body>, alpha: f64| {
            let b = &held[&1];
            b.shown.lerp(b.pose, alpha).position.x
        };
        // One server pose a tick, arriving halfway through each client tick.
        held.get_mut(&1)
            .unwrap()
            .pending
            .push_back(at(1.0, 0.0, 0.0));
        advance_held_structures(&mut held);
        let mut last = drawn(&held, 0.0);
        for x in 2..6 {
            for alpha in [0.25, 0.5] {
                assert!(drawn(&held, alpha) >= last);
                last = drawn(&held, alpha);
            }
            held.get_mut(&1)
                .unwrap()
                .pending
                .push_back(at(f64::from(x), 0.0, 0.0));
            for alpha in [0.5, 0.75, 1.0] {
                assert!(drawn(&held, alpha) >= last, "went back at {x} {alpha}");
                last = drawn(&held, alpha);
            }
            advance_held_structures(&mut held);
            assert_eq!(drawn(&held, 0.0), last);
        }
        // Three came in one tick: it keeps one for the next and skips the rest.
        for x in 6..9 {
            held.get_mut(&1)
                .unwrap()
                .pending
                .push_back(at(f64::from(x), 0.0, 0.0));
        }
        advance_held_structures(&mut held);
        assert_eq!(held[&1].pose.position.x, 7.0);
        advance_held_structures(&mut held);
        assert_eq!(held[&1].pose.position.x, 8.0);
    }

    #[test]
    fn a_player_on_a_turning_platform_turns_with_it() {
        let still = at(10.5, 64.5, 10.5);
        let body = platform(still);
        // Standing on top of the east block's centre: its top is at y 65.
        let feet = DVec3::new(11.5, 65.0, 10.5);
        assert!(stands_on(&body, still, &player_box(feet)));
        let turned = Pose {
            rotation: DQuat::from_axis_angle(DVec3::Y, 90f64.to_radians()),
            ..still
        };
        let (moved, yaw) = carry(&body, still, turned, feet).unwrap();
        // A quarter turn counterclockwise from above takes east to north.
        assert!((feet + moved - DVec3::new(10.5, 65.0, 9.5)).length() < 1e-9);
        assert!((yaw + 90.0).abs() < 1e-4, "{yaw}");
    }

    #[test]
    fn a_player_in_the_air_beside_it_is_not_carried() {
        let still = at(10.5, 64.5, 10.5);
        let body = platform(still);
        assert!(!stands_on(
            &body,
            still,
            &player_box(DVec3::new(13.5, 65.0, 10.5))
        ));
        assert!(!stands_on(
            &body,
            still,
            &player_box(DVec3::new(10.5, 66.0, 10.5))
        ));
    }

    #[test]
    fn a_box_a_structure_moved_into_is_pushed_out_along_the_shallowest_side() {
        // A block pushed east 0.3 into a player standing beside it.
        let wall = [[0.0, 64.0, 0.0, 1.0, 65.0, 1.0]];
        let player = [0.8, 64.0, 0.2, 1.4, 65.8, 0.8];
        let push = push_out(&player, &wall);
        assert!(
            (push.x - 0.2).abs() < 1e-6 && push.y == 0.0 && push.z == 0.0,
            "{push}"
        );
        // A platform rising 0.25 into what stands on it lifts it.
        let floor = [[0.0, 64.0, 0.0, 3.0, 65.0, 3.0]];
        let standing = [1.0, 64.75, 1.0, 1.6, 66.55, 1.6];
        let push = push_out(&standing, &floor);
        assert!((push.y - 0.25).abs() < 1e-6, "{push}");
    }

    #[test]
    fn a_turned_block_box_is_the_box_round_its_corners() {
        let turned = Pose {
            position: DVec3::ZERO,
            rotation: DQuat::from_axis_angle(DVec3::Y, 45f64.to_radians()),
        };
        let w = world_box(turned, DVec3::splat(0.5), &[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]);
        let half = std::f64::consts::SQRT_2 / 2.0;
        assert!((w[0] + half).abs() < 1e-9 && (w[3] - half).abs() < 1e-9);
        assert!((w[1] + 0.5).abs() < 1e-9 && (w[4] - 0.5).abs() < 1e-9);
    }
}
