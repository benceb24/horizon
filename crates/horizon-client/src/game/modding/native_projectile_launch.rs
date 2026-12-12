//! Owner-created rotational throws, distinct from generic entity summoning.
use super::{Game, commands::Target};
use horizon_client::{
    items::ItemStack,
    projectiles::{Projectile, ProjectileKind},
};
use horizon_core::geometry::Vec3;
use mod_api::{EntityRef, EntitySpawn, Identifier, LevelRef, LivingRef, ProjectileRef};

impl Game<'_> {
    pub(super) fn spawn_projectile_from_rotation(
        &mut self,
        owner: LivingRef,
        entity_type: &Identifier,
        stack: &ItemStack,
        offset: f32,
        power: f32,
        inaccuracy: f32,
    ) -> Option<ProjectileRef> {
        if self.entity_ids_exhausted() {
            return None;
        }
        if self.remote.is_some() || ![offset, power, inaccuracy].into_iter().all(f32::is_finite) {
            return None;
        }
        let target = self.native_living_target(owner)?;
        if self
            .native_target_guest(target)
            .is_some_and(|guest| guest.dimension != self.dim.id())
        {
            return None;
        }
        // A stack whose `projectile_spawned` effects the engine cannot all
        // apply yet (arismoko/horizon#2670) is refused before anything is made or drawn,
        // rather than spawned without some of them.
        if !self.projectile_spawned_effects_applied(stack) {
            return None;
        }
        let mut carried = stack.clone();
        carried.count = 1;
        let kind = match entity_type.to_string().as_str() {
            "minecraft:snowball" => ProjectileKind::Snowball,
            "minecraft:egg" => ProjectileKind::Egg,
            "minecraft:ender_pearl" => ProjectileKind::EnderPearl,
            "minecraft:experience_bottle" => ProjectileKind::ExperienceBottle,
            "minecraft:wind_charge" => ProjectileKind::WindCharge,
            "minecraft:splash_potion" => ProjectileKind::Potion(Box::new(carried.clone()), false),
            "minecraft:lingering_potion" => ProjectileKind::Potion(Box::new(carried.clone()), true),
            id => ProjectileKind::Thrown(horizon_client::projectiles::thrown_type(id)?),
        };
        let entity = owner.entity();
        let [x, y, z] = self.entity_eye_position(entity)?;
        let [yaw, pitch] = self.entity_rotation(entity)?;
        let motion = self.native_entity_known_speed(entity)?;
        let on_ground = self.entity_on_ground(entity)?;
        let ((who, uuid, guest), vehicle) = self.native_projectile_owner_fields(Some(entity))?;
        // WindChargeItem's factory uses eye height directly; the other
        // supported factories use ThrowableItemProjectile's widened 0.1F offset.
        let start_y = if matches!(&kind, ProjectileKind::WindCharge) {
            y
        } else {
            y - f64::from(0.1_f32)
        };
        let mut shot = Projectile::new(kind, Vec3::new(x, start_y, z), who);
        (shot.owner_uuid, shot.guest, shot.owner_vehicle) = (uuid, guest, vehicle);
        shot.shoot_from_rotation(pitch, yaw, offset, power, inaccuracy, motion, on_ground);
        shot.item = Some(carried);
        self.next_entity += 1;
        shot.id = self.next_entity;
        let id = shot.id;
        // The explicit owner may be an inactive guest: launch listeners must
        // see that player's identity, not the player currently swapped into Game.
        // Projectile.spawnProjectile: the spawn effects read the supplied
        // stack, whatever its count, and never change it.
        match target {
            t @ (Target::Player | Target::Guest(_)) => {
                self.for_player(t, |game| game.spawn_projectile(shot, stack))?
            }
            _ => self.spawn_projectile(shot, stack),
        };
        self.projectile(self.entity(id)?)
    }
}

impl Game<'_> {
    /// `LevelRef::spawn_entity` with `SpawnBody::Thrown`: `EntityType.create`, `setPos`,
    /// `setItem`, the spawn's motion and rotation, then `Level.addFreshEntity`. No owner and
    /// no `projectile_spawned` effects (those belong to `Projectile.spawnProjectile`). None for
    /// a level not in place, a client, a kind that isn't a thrown item projectile, an empty
    /// stack, a position that isn't finite or a chunk that isn't loaded.
    pub(super) fn level_spawn_thrown(
        &mut self,
        level: LevelRef,
        kind: &str,
        pos: [f64; 3],
        item: &ItemStack,
        spawn: &EntitySpawn,
    ) -> Option<EntityRef> {
        if self.entity_ids_exhausted()
            || !self.level_in_place(level)
            || !pos.iter().all(|v| v.is_finite())
            || item.is_empty()
        {
            return None;
        }
        if !self
            .world
            .loaded(pos[0].floor() as i32, pos[2].floor() as i32)
        {
            return None;
        }
        let mut carried = item.clone();
        carried.count = 1;
        let kind = match kind {
            "minecraft:snowball" => ProjectileKind::Snowball,
            "minecraft:egg" => ProjectileKind::Egg,
            "minecraft:ender_pearl" => ProjectileKind::EnderPearl,
            "minecraft:experience_bottle" => ProjectileKind::ExperienceBottle,
            "minecraft:splash_potion" => ProjectileKind::Potion(Box::new(carried.clone()), false),
            "minecraft:lingering_potion" => ProjectileKind::Potion(Box::new(carried.clone()), true),
            id => ProjectileKind::Thrown(horizon_client::projectiles::thrown_type(id)?),
        };
        let mut shot = Projectile::new(kind, Vec3::new(pos[0], pos[1], pos[2]), None);
        let [vx, vy, vz] = spawn.velocity;
        shot.velocity = Vec3::new(vx, vy, vz);
        if let Some([yaw, pitch]) = spawn.rotation {
            (shot.yaw, shot.pitch) = (yaw, pitch);
            (shot.previous_yaw, shot.previous_pitch) = (yaw, pitch);
        }
        shot.item = Some(carried);
        let id = self.add_projectile(shot);
        Some(EntityRef::new(level.epoch(), id))
    }
}
