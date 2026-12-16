//! The potato cannon (`PotatoCannonItem`) and its projectiles (`PotatoProjectileEntity`).
//!
//! A wasm mod can't tick or draw an entity type of its own, so a projectile is simulated here,
//! on the server, with `PotatoProjectileEntity.tick` and `AbstractHurtingProjectile.tick`'s
//! steps (Create's gravity and drag per type, then vanilla's 0.1 acceleration along the motion
//! and its water inertia), its hits found with `level_clip` and `level_ray_trace_entities`
//! (`ProjectileUtil.getHitResultOnMoveVector`, margin 0.3). It is shown by an unsaved
//! `minecraft:item_display` (ground context) moved each tick, turned the way its render mode
//! (`AllPotatoProjectileRenderModes`) turns it. The displays aren't saved: the projectiles in
//! flight are kept in the world's data by [`super::saved_shots`] and started again on load.

use std::sync::Mutex;

use mod_api::{
    ClipBlock, ClipFluid, Compound, EntityRef, EquipmentSlot, Hand, Host, HostSide, InteractionResult,
    ItemStack, LevelRef, ParticleOptions, PlayerRef, ServerHost, Tag, Transformation,
};

use super::backtank;
use super::saved_shots;
use super::types::{self, BlockHit, Hit, ProjectileType, Render};
use crate::fx::{self, sounds};

/// `CEquipment.maxPotatoCannonShots`: free shots a full copper backtank gives.
pub const MAX_USES: i32 = 200;
/// `CreateDamageSources.potatoCannon`.
const DAMAGE_TYPE: &str = "create:potato_cannon";
/// A projectile is ended after this many ticks in flight (it would leave the loaded world).
const MAX_AGE: i32 = 1200;

/// One projectile in flight.
struct Projectile {
    dimension: String,
    display: EntityRef,
    pos: [f64; 3],
    motion: [f64; 3],
    kind: &'static ProjectileType,
    stack: ItemStack,
    owner: Option<EntityRef>,
    /// The owner's UUID: found again after a reload once they are back.
    owner_uuid: Option<u128>,
    left_owner: bool,
    age: i32,
    recovery: f32,
    /// `stuckEntity`, `stuckOffset`, `stuckFallSpeed`.
    stuck: Option<(EntityRef, [f64; 3], f64)>,
    /// The stuck entity's UUID, for the saved data.
    stuck_uuid: Option<u128>,
    /// `entityRandom`: a per-projectile number for the tumbling and spinning modes.
    random: u32,
    dead: bool,
}

static FLYING: Mutex<Vec<Projectile>> = Mutex::new(Vec::new());

/// A small random source (xorshift), seeded from the game time and the shooter.
pub struct Rand(u64);

impl Rand {
    pub fn new(seed: u64) -> Rand {
        Rand(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    pub fn next_f64(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    pub fn next_int(&mut self, bound: i32) -> i32 {
        if bound <= 0 { 0 } else { (self.next_f64() * f64::from(bound)) as i32 }
    }
}

// Vector helpers.
pub fn add(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn scale(a: [f64; 3], s: f64) -> [f64; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn length(a: [f64; 3]) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}
pub fn normalize(a: [f64; 3]) -> [f64; 3] {
    let l = length(a);
    if l < 1.0e-4 { [0.0; 3] } else { scale(a, 1.0 / l) }
}
fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// `Vec3.xRot` then `Vec3.yRot` (radians), as `getGunBarrelVec` turns the hand offset.
fn x_rot(v: [f64; 3], a: f64) -> [f64; 3] {
    let (s, c) = a.sin_cos();
    [v[0], v[1] * c + v[2] * s, v[2] * c - v[1] * s]
}
fn y_rot(v: [f64; 3], a: f64) -> [f64; 3] {
    let (s, c) = a.sin_cos();
    [v[0] * c + v[2] * s, v[1], v[2] * c - v[0] * s]
}

/// `ShootableGadgetItemMethods.getGunBarrelVec` for a right-handed player.
pub fn barrel_vec(eye: [f64; 3], rot: [f32; 2], main_hand: bool, offset: [f64; 3]) -> [f64; 3] {
    let yaw = f64::from(rot[0] / -180.0) * std::f64::consts::PI;
    let pitch = f64::from(rot[1] / -180.0) * std::f64::consts::PI;
    let flip = if main_hand { -1.0 } else { 1.0 };
    add(eye, y_rot(x_rot([flip * offset[0], offset[1], offset[2]], pitch), yaw))
}

/// `VecHelper.rotate(v, deg, Axis.Z)`.
fn rotate_z(v: [f64; 3], deg: f64) -> [f64; 3] {
    let (s, c) = deg.to_radians().sin_cos();
    [v[0] * c - v[1] * s, v[1] * c + v[0] * s, v[2]]
}

/// `VecHelper.lookAt(vec, fwd)`: `vec` in the frame whose z is `fwd`.
fn look_at(v: [f64; 3], fwd: [f64; 3]) -> [f64; 3] {
    let fwd = normalize(fwd);
    let mut up = [0.0, 1.0, 0.0];
    let d = dot(fwd, up);
    if d.abs() > 1.0 - 1.0e-3 {
        up = [0.0, 0.0, if d > 0.0 { 1.0 } else { -1.0 }];
    }
    let right = normalize(cross(fwd, up));
    let up = normalize(cross(right, fwd));
    [
        v[0] * right[0] + v[1] * up[0] + v[2] * fwd[0],
        v[0] * right[1] + v[1] * up[1] + v[2] * fwd[1],
        v[0] * right[2] + v[1] * up[2] + v[2] * fwd[2],
    ]
}

/// The ammo `Player.getProjectile` finds for a cannon: the off hand, the main hand, then the
/// inventory in slot order; with its inventory slot and type.
fn find_ammo(host: &dyn Host, player: PlayerRef) -> Option<(u32, ItemStack, &'static ProjectileType)> {
    let slots = player.inventory_slots(host)?;
    let selected = player.selected_slot(host).unwrap_or(0) as u32;
    let typed = |slot: u32| {
        slots
            .iter()
            .find(|(s, _)| *s == slot)
            .and_then(|(_, st)| types::for_item(&st.item().id(host)).map(|t| (slot, st.clone(), t)))
    };
    typed(40).or_else(|| typed(selected)).or_else(|| {
        slots.iter().filter(|(s, _)| *s < 41).find_map(|(s, st)| {
            types::for_item(&st.item().id(host)).map(|t| (*s, st.clone(), t))
        })
    })
}

/// The ammo the local player would fire, on the client (its own inventory, no slot numbers).
pub fn client_ammo(host: &dyn Host, player: PlayerRef) -> Option<(ItemStack, &'static ProjectileType)> {
    let living = mod_api::LivingRef::new(player.entity());
    for hand in [Hand::Off, Hand::Main] {
        if let Some(st) = living.hand_item(host, hand)
            && let Some(t) = types::for_item(&st.item().id(host))
        {
            return Some((st, t));
        }
    }
    player
        .inventory(host)?
        .into_iter()
        .find_map(|st| types::for_item(&st.item().id(host)).map(|t| (st, t)))
}

/// `PotatoCannonItem.use` on the server.
pub fn fire(host: &mut dyn ServerHost, player_uuid: u128, hand: Hand, held: &ItemStack) -> Option<InteractionResult> {
    let player = host.player(player_uuid)?;
    let entity = player.entity();
    let (slot, ammo, kind) = find_ammo(&*host, player)?;
    let level = player.level(&*host)?;
    let eye = entity.eye_position(&*host)?;
    let rot = entity.rotation(&*host)?;
    let main = hand == Hand::Main;
    let barrel = barrel_vec(eye, rot, main, [0.75, -0.15, 1.5]);
    let correction = sub(barrel_vec(eye, rot, main, [-0.05, 0.0, 0.0]), eye);
    let look = entity.view_vector(&*host)?;
    let motion = scale(normalize(add(look, correction)), 2.0 * kind.velocity);
    let time = level.game_time(&*host).unwrap_or(0) as u64;
    let mut rand = Rand::new(time ^ (player_uuid as u64));
    let pitch = kind.sound_pitch as f32 + (rand.next_f64() as f32 - 0.5) / 4.0;
    let spray = kind.split > 1;
    let spray_base = rotate_z([0.0, 0.1, 0.0], 360.0 * rand.next_f64());
    let spray_change = 360.0 / f64::from(kind.split);
    let recovery = recovery_chance(&*host, held);
    let mut one = ammo.clone();
    let _ = one.set_count(1);
    for i in 0..kind.split {
        let mut split = motion;
        if spray {
            let imperfection = 40.0 * (rand.next_f64() - 0.5);
            let offset = rotate_z(spray_base, f64::from(i) * spray_change + imperfection);
            split = add(motion, look_at(offset, motion));
        }
        let r = rand.next_int(1 << 20) as u32;
        spawn(host, level, barrel, split, kind, &one, Some(entity), if i == 0 { recovery } else { 0.0 }, r);
        if let Some(p) = FLYING.lock().unwrap().last_mut() {
            p.owner_uuid = Some(player_uuid);
        }
    }
    // Listed for the save at once: a frozen world doesn't tick until it is saved.
    snapshot(host);
    let creative = player.is_creative(&*host).unwrap_or(false);
    if !creative {
        let _ = player.set_inventory_slot(host, slot, ammo.shrink(1));
    }
    if !backtank::can_absorb_damage(host, player, MAX_USES) {
        let slot = if main { EquipmentSlot::MainHand } else { EquipmentSlot::OffHand };
        let _ = mod_api::LivingRef::new(entity).hurt_and_break(host, slot, 1);
    }
    // `ShootableGadgetItemMethods.applyCooldown`.
    let other = mod_api::LivingRef::new(entity).hand_item(&*host, if main { Hand::Off } else { Hand::Main });
    let both = other.is_some_and(|s| s.item().id(&*host) == super::POTATO_CANNON);
    let ticks = if both { kind.reload_ticks * 2 / 3 } else { kind.reload_ticks };
    if ticks > 0 {
        let group = host.item_cooldown_group(held);
        let _ = player.set_item_cooldown(host, &group, ticks);
    }
    // `PotatoCannonPacket`: the launch sound and the ammo's particles at the barrel.
    fx::play(host, level, sounds::FWOOMP, barrel, 1.0, pitch);
    let dir = normalize(look);
    item_particles(host, level, &one, add(barrel, scale(dir, 0.25)), 2, 0.05);
    Some(InteractionResult::Success)
}

/// `setEnchantmentEffectsFromCannon`: `create:potato_recovery` gives 0.125 + 0.125 a level.
fn recovery_chance(host: &dyn Host, cannon: &ItemStack) -> f32 {
    let level = cannon
        .components()
        .and_then(|c| match c.as_nbt().get(&"minecraft:enchantments".into()) {
            Some(Tag::Compound(e)) => match e.get(&"levels".into()) {
                Some(Tag::Compound(l)) => l.get(&"create:potato_recovery".into()).cloned(),
                _ => e.get(&"create:potato_recovery".into()).cloned(),
            },
            _ => None,
        })
        .and_then(|t| match t {
            Tag::Int(v) => Some(v),
            _ => None,
        })
        .unwrap_or(0);
    let _ = host;
    if level > 0 { 0.125 + level as f32 * 0.125 } else { 0.0 }
}

#[allow(clippy::too_many_arguments)]
fn spawn(
    host: &mut dyn ServerHost,
    level: LevelRef,
    at: [f64; 3],
    motion: [f64; 3],
    kind: &'static ProjectileType,
    stack: &ItemStack,
    owner: Option<EntityRef>,
    recovery: f32,
    random: u32,
) {
    let Some(display) = summon_display(host, level, at, kind, stack) else { return };
    let mut p = Projectile {
        dimension: level.dimension_id().to_owned(),
        display,
        pos: at,
        motion,
        kind,
        stack: stack.clone(),
        owner,
        owner_uuid: None,
        left_owner: false,
        age: 0,
        recovery,
        stuck: None,
        stuck_uuid: None,
        random,
        dead: false,
    };
    turn(host, &mut p, 0.0);
    FLYING.lock().unwrap().push(p);
}

/// The unsaved display that shows a projectile.
fn summon_display(
    host: &mut dyn ServerHost,
    level: LevelRef,
    at: [f64; 3],
    kind: &'static ProjectileType,
    stack: &ItemStack,
) -> Option<EntityRef> {
    let mut nbt = Compound::new();
    if let Some(item) = stack.to_nbt(&*host) {
        nbt.insert("item".into(), Tag::Compound(item));
    }
    nbt.insert("item_display".into(), Tag::String("ground".into()));
    let billboard = if matches!(kind.render, Render::TowardMotion { .. }) { "fixed" } else { "center" };
    nbt.insert("billboard".into(), Tag::String(billboard.into()));
    nbt.insert("teleport_duration".into(), Tag::Int(1));
    nbt.insert("interpolation_duration".into(), Tag::Int(1));
    nbt.insert("Tags".into(), Tag::List(vec![Tag::String("create_potato_projectile".into())]));
    let dim = level.dimension_id().to_owned();
    let id = host.summon(&dim, "minecraft:item_display", at, nbt)?;
    let display = host.entity(id)?;
    let _ = display.set_saved(host, false);
    Some(display)
}

/// Shots read from the world's data, waiting for their chunk to load.
static PENDING: Mutex<Vec<saved_shots::Shot>> = Mutex::new(Vec::new());

/// Starts again the saved shots of `level` whose chunk is loaded. On a world's first tick the
/// file is read; projectiles of a world closed before are forgotten.
fn restore(host: &mut dyn ServerHost, level: LevelRef) {
    let fresh = saved_shots::SHOTS.with(&*host, |s| !s.restored);
    if fresh {
        let shots = saved_shots::SHOTS.with_mut(&*host, |s| {
            s.restored = true;
            s.shots.clone()
        });
        FLYING.lock().unwrap().clear();
        *PENDING.lock().unwrap() = shots;
    }
    let dim = level.dimension_id().to_owned();
    let ready: Vec<saved_shots::Shot> = {
        let mut pending = PENDING.lock().unwrap();
        if pending.is_empty() {
            return;
        }
        let (ready, wait): (Vec<_>, Vec<_>) = std::mem::take(&mut *pending)
            .into_iter()
            .partition(|s| s.dimension == dim && level.is_loaded(&*host, s.pos.map(|v| v.floor() as i32)));
        *pending = wait;
        ready
    };
    for shot in ready {
        let kind = types::by_name(&shot.kind).unwrap_or_else(types::fallback);
        let Some(stack) = ItemStack::from_nbt(&*host, &shot.item) else { continue };
        let Some(display) = summon_display(host, level, shot.pos, kind, &stack) else { continue };
        let owner = shot.owner.and_then(|u| host.entity_by_uuid(mod_api::EntityUuid(u)));
        let stuck = shot
            .stuck
            .and_then(|(u, offset, fall)| Some((host.entity_by_uuid(mod_api::EntityUuid(u))?, offset, fall)));
        let mut p = Projectile {
            dimension: dim.clone(),
            display,
            pos: shot.pos,
            motion: shot.motion,
            kind,
            stack,
            owner,
            owner_uuid: shot.owner,
            left_owner: shot.left_owner,
            age: shot.age,
            recovery: shot.recovery as f32,
            stuck_uuid: stuck.and(shot.stuck.map(|s| s.0)),
            stuck,
            random: shot.random,
            dead: false,
        };
        turn(host, &mut p, 0.0);
        FLYING.lock().unwrap().push(p);
    }
}

/// Writes the projectiles in flight (and those still waiting) to the world's data, while there
/// are any or the file still lists some.
fn snapshot(host: &mut dyn ServerHost) {
    let flying = FLYING.lock().unwrap();
    let pending = PENDING.lock().unwrap();
    let listed = saved_shots::SHOTS.with(&*host, |s| !s.shots.is_empty());
    if flying.is_empty() && pending.is_empty() && !listed {
        return;
    }
    let mut shots = pending.clone();
    for p in flying.iter().filter(|p| !p.dead) {
        let Some(item) = p.stack.to_nbt(&*host) else { continue };
        shots.push(saved_shots::Shot {
            dimension: p.dimension.clone(),
            pos: p.pos,
            motion: p.motion,
            kind: p.kind.name.to_owned(),
            item,
            owner: p.owner_uuid,
            left_owner: p.left_owner,
            age: p.age,
            recovery: f64::from(p.recovery),
            stuck: p.stuck.zip(p.stuck_uuid).map(|((_, offset, fall), u)| (u, offset, fall)),
            random: p.random,
        });
    }
    drop((flying, pending));
    saved_shots::SHOTS.with_mut(&*host, |s| s.shots = shots);
}

/// `AllPotatoProjectileRenderModes`: the display's rotation for this tick.
fn turn(host: &mut dyn ServerHost, p: &mut Projectile, partial: f32) {
    let Some(display) = host.display(p.display) else { return };
    let t = p.age as f32 + partial;
    let rotation = if let Some((_, offset, _)) = p.stuck {
        // `StuckToEntity`: turned toward where it hit.
        quat_y((offset[0].atan2(offset[2]) as f32).to_degrees())
    } else {
        match p.kind.render {
            Render::Billboard => [0.0, 0.0, 0.0, 1.0],
            Render::Tumble => {
                let r16 = (p.random % 16) as f32;
                let r32 = ((p.random >> 4) % 32) as f32;
                mul(quat_z(t * 2.0 * r16), quat_x(t * r32))
            }
            Render::TowardMotion { sprite_angle, spin } => {
                let d = p.motion;
                let yaw = (d[0].atan2(d[2]) as f32).to_degrees();
                let horiz = (d[0] * d[0] + d[2] * d[2]).sqrt();
                let pitch = 270.0 + (d[1].atan2(-horiz) as f32).to_degrees();
                let spin = t * 20.0 * spin as f32 + (p.random % 360) as f32;
                mul(mul(mul(quat_y(yaw), quat_x(pitch)), quat_y(spin)), quat_z(-(sprite_angle as f32)))
            }
        }
    };
    let transformation = Transformation {
        translation: [0.0; 3],
        left_rotation: rotation,
        scale: [1.0; 3],
        right_rotation: [0.0, 0.0, 0.0, 1.0],
    };
    let _ = display.set_transformation(host, transformation);
    let _ = display.set_start_interpolation(host, 0);
}

fn quat_axis(axis: [f32; 3], deg: f32) -> [f32; 4] {
    let (s, c) = (deg.to_radians() / 2.0).sin_cos();
    [axis[0] * s, axis[1] * s, axis[2] * s, c]
}
fn quat_x(deg: f32) -> [f32; 4] {
    quat_axis([1.0, 0.0, 0.0], deg)
}
fn quat_y(deg: f32) -> [f32; 4] {
    quat_axis([0.0, 1.0, 0.0], deg)
}
fn quat_z(deg: f32) -> [f32; 4] {
    quat_axis([0.0, 0.0, 1.0], deg)
}
fn mul(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}

fn item_particles(host: &mut dyn ServerHost, level: LevelRef, stack: &ItemStack, at: [f64; 3], count: i32, speed: f64) {
    let Some(key) = fx::particle("minecraft:item") else { return };
    let mut options = ParticleOptions::simple(key);
    options.item_stack = Some(stack.clone());
    let _ = level.send_particles(host, &options, None, at, [0.0; 3], speed, count);
}

/// One server tick of every projectile in `level`.
pub fn tick(host: &mut dyn ServerHost, level: LevelRef) {
    restore(host, level);
    let mut flying = std::mem::take(&mut *FLYING.lock().unwrap());
    let dim = level.dimension_id();
    for p in flying.iter_mut().filter(|p| p.dimension == dim) {
        tick_one(host, level, p);
        if p.dead {
            let _ = p.display.discard(host);
        }
    }
    flying.retain(|p| !p.dead);
    {
        let mut guard = FLYING.lock().unwrap();
        flying.append(&mut guard);
        *guard = flying;
    }
    snapshot(host);
}

fn tick_one(host: &mut dyn ServerHost, level: LevelRef, p: &mut Projectile) {
    p.age += 1;
    if p.age > MAX_AGE || host.display(p.display).is_none() {
        p.dead = true;
        return;
    }
    // `PotatoProjectileEntity.tick`.
    if let Some((target, offset, fall)) = p.stuck {
        let alive = host.living(target).and_then(|l| l.alive(&*host)).unwrap_or(false);
        let Some(tpos) = target.position(&*host).filter(|_| alive) else {
            p.stuck = None;
            return finish_tick(host, level, p);
        };
        if p.pos[1] < tpos[1] - 0.1 {
            pop(host, level, p, p.pos);
            p.dead = true;
            return;
        }
        let fall = fall + 0.007 * p.kind.gravity;
        let offset = [offset[0], offset[1] - fall, offset[2]];
        p.stuck = Some((target, offset, fall));
        p.pos = add(tpos, offset);
    } else {
        p.motion = scale(add(p.motion, [0.0, -0.05 * p.kind.gravity, 0.0]), p.kind.drag);
    }
    finish_tick(host, level, p);
}

/// `AbstractHurtingProjectile.tick` after Create's part.
fn finish_tick(host: &mut dyn ServerHost, level: LevelRef, p: &mut Projectile) {
    let block = p.pos.map(|v| v.floor() as i32);
    if p.owner.is_none()
        && let Some(u) = p.owner_uuid
    {
        p.owner = host.entity_by_uuid(mod_api::EntityUuid(u));
    }
    let owner_gone = p.owner.is_some_and(|o| o.position(&*host).is_none());
    if owner_gone || !level.is_loaded(&*host, block) {
        p.dead = true;
        return;
    }
    if p.stuck.is_none() {
        update_left_owner(&*host, p);
        let from = p.pos;
        let mut to = add(from, p.motion);
        let block_hit = level.clip(&*host, from, to, ClipBlock::Collider, ClipFluid::None).filter(|h| !h.miss);
        if let Some(h) = &block_hit {
            to = h.location;
        }
        let exclude = if p.left_owner { None } else { p.owner };
        let entity_hit = level
            .ray_trace_entities(&*host, from, to, 0.3, exclude)
            .unwrap_or_default()
            .into_iter()
            .find(|h| hittable(&*host, h.entity, p.display));
        if let Some(h) = entity_hit {
            hit_entity(host, level, p, h.entity, h.location);
        } else if let Some(h) = block_hit {
            hit_block(host, level, p, h.block, h.face, h.location);
        }
        if p.dead {
            return;
        }
    }
    let next = add(p.pos, p.motion);
    let in_water = level.block_state(&*host, block).and_then(|s| host.block_state_string(s)).is_some_and(|s| {
        s.starts_with("minecraft:water") || s.contains("waterlogged=true")
    });
    let inertia = if in_water { 0.8 } else { 1.0 };
    if p.stuck.is_none() {
        p.motion = scale(add(p.motion, scale(normalize(p.motion), 0.1)), inertia);
        p.pos = next;
    }
    let _ = p.display.teleport_to(host, p.pos, None);
    turn(host, p, 0.0);
}

/// `Projectile.checkLeftOwner`: the owner can't be hit until the projectile has cleared it.
fn update_left_owner(host: &dyn Host, p: &mut Projectile) {
    if p.left_owner {
        return;
    }
    let Some(owner) = p.owner else {
        p.left_owner = true;
        return;
    };
    let Some([min, max]) = owner.bounding_box(host) else {
        p.left_owner = true;
        return;
    };
    // The owner's box grown by its motion and 1 against the projectile's 0.25 box.
    let r = 0.125;
    let inside = (0..3).all(|i| {
        let lo = if i == 1 { p.pos[1] } else { p.pos[i] - r };
        let hi = if i == 1 { p.pos[1] + 0.25 } else { p.pos[i] + r };
        hi > min[i] - 1.0 && lo < max[i] + 1.0
    });
    if !inside {
        p.left_owner = true;
    }
}

/// `canHitEntity`: what a projectile can hit (`isPickable` and alive), not other displays.
fn hittable(host: &dyn Host, e: EntityRef, own: EntityRef) -> bool {
    if e == own {
        return false;
    }
    if host.living(e).is_some() {
        return host.living(e).and_then(|l| l.alive(host)).unwrap_or(false);
    }
    let kind = e.kind(host).map(|k| k.id(host)).unwrap_or_default();
    kind.contains("boat") || kind.contains("minecart") || kind == "minecraft:end_crystal"
}

/// `pop`: item particles at the hit and the hit sound.
fn pop(host: &mut dyn ServerHost, level: LevelRef, p: &Projectile, at: [f64; 3]) {
    item_particles(host, level, &p.stack, at, 7, 0.1);
    fx::play(host, level, sounds::POTATO_HIT, p.pos, 1.0, 1.0);
}

fn drop_or_recover(host: &mut dyn ServerHost, level: LevelRef, p: &Projectile, rand: &mut Rand) {
    let at = p.pos;
    if rand.next_f64() <= f64::from(p.recovery) && p.recovery > 0.0 {
        let mut one = p.stack.clone();
        let _ = one.set_count(1);
        let _ = level.spawn_item(host, at[0], at[1], at[2], one, 10);
    } else if !p.kind.drop_stack.is_empty()
        && let Some(key) = mod_api::Identifier::parse(p.kind.drop_stack).ok().and_then(|id| host.item_key(&id))
        && let Some(st) = ItemStack::new(key, 1)
    {
        let _ = level.spawn_item(host, at[0], at[1], at[2], st, 10);
    }
}

/// `PotatoProjectileEntity.onHitEntity` (server side).
fn hit_entity(host: &mut dyn ServerHost, level: LevelRef, p: &mut Projectile, target: EntityRef, at: [f64; 3]) {
    let kind = p.kind;
    let damage = kind.damage as f32;
    let knockback = kind.knockback;
    pop(host, level, p, at);
    let target_kind = target.kind(&*host).map(|k| k.id(&*host)).unwrap_or_default();
    if target_kind == "minecraft:wither" {
        // `WitherBoss.isPowered` (below half health) ignores the hit; Horizon can't read it, so a
        // wither under half health is treated as powered.
        let half = host
            .living(target)
            .and_then(|l| Some(l.health(&*host)? <= l.max_health(&*host)? / 2.0))
            .unwrap_or(false);
        if half {
            return;
        }
    }
    let mut rand = Rand::new(p.random as u64 ^ p.age as u64);
    if let Some(action) = kind.pre_entity_hit
        && entity_action(host, action, &p.stack, target, &mut rand)
    {
        return;
    }
    let enderman = target_kind == "minecraft:enderman";
    let fire = target.fire_ticks(&*host).unwrap_or(0);
    let hurt = target.hurt(host, DAMAGE_TYPE, damage, Some(p.display), p.owner).unwrap_or(false);
    if !hurt {
        let _ = target.set_remaining_fire_ticks(host, fire);
        p.dead = true;
        return;
    }
    if enderman {
        return;
    }
    let kept = kind.on_entity_hit.is_some_and(|a| entity_action(host, a, &p.stack, target, &mut rand));
    if !kept {
        drop_or_recover(host, level, p, &mut rand);
    }
    let Some(living) = host.living(target) else {
        fx::play(host, level, sounds::POTATO_HIT, p.pos, 1.0, 1.0);
        p.dead = true;
        return;
    };
    if kind.reload_ticks < 10 {
        let _ = target.set_invulnerable_time(host, kind.reload_ticks + 10);
    }
    if knockback > 0.0 {
        let m = normalize([p.motion[0], 0.0, p.motion[2]]);
        if m != [0.0; 3] {
            apply_knockback(host, living, knockback * 0.6, -m[0], -m[2]);
        }
    }
    let alive = living.alive(&*host).unwrap_or(false);
    if kind.sticky && alive {
        // `setStuckEntity`.
        let tpos = target.position(&*host).unwrap_or(p.pos);
        p.stuck = Some((target, sub(p.pos, tpos), 0.0));
        p.stuck_uuid = mod_api::backend_mut_of(host).and_then(|b| b.entity_uuid(target));
        p.motion = [0.0; 3];
    } else {
        p.dead = true;
    }
}

/// `LivingEntity.knockback(strength, x, z)`.
pub fn apply_knockback(host: &mut dyn ServerHost, living: mod_api::LivingRef, strength: f64, x: f64, z: f64) {
    let resistance = living.attribute_value(&*host, "minecraft:knockback_resistance").unwrap_or(0.0);
    let strength = strength * (1.0 - resistance);
    if strength <= 0.0 {
        return;
    }
    let entity = living.entity();
    let old = entity.velocity(&*host).unwrap_or([0.0; 3]);
    let d = scale(normalize([x, 0.0, z]), strength);
    let on_ground = entity.on_ground(&*host).unwrap_or(false);
    let v = [old[0] / 2.0 - d[0], if on_ground { (old[1] / 2.0 + strength).min(0.4) } else { old[1] }, old[2] / 2.0 - d[2]];
    if let Some(player) = backtank::player_of(host, entity) {
        let _ = player.set_velocity(host, v);
    } else {
        let _ = entity.set_velocity(host, v);
    }
}

fn effect(host: &mut dyn ServerHost, target: EntityRef, id: &str, duration: i32, amplifier: i32) {
    let (Some(living), Some(key)) = (host.living(target), host.effect_key(id)) else { return };
    let e = mod_api::ActiveEffect::new(key, duration, amplifier, false, true, true);
    let _ = living.add_effect(host, &e);
}

/// An entity hit action; true when it took the hit (`execute`'s answer).
fn entity_action(host: &mut dyn ServerHost, action: Hit, stack: &ItemStack, target: EntityRef, rand: &mut Rand) -> bool {
    match action {
        Hit::SetOnFire(ticks) => {
            let _ = target.set_remaining_fire_ticks(host, ticks);
            false
        }
        Hit::Potion { effect: id, level, ticks, recoverable } => {
            effect(host, target, id, ticks, level - 1);
            !recoverable
        }
        Hit::Food { effects, recoverable } => {
            if host.living(target).is_some() {
                for (id, duration, amplifier, probability) in effects {
                    if rand.next_f64() < *probability {
                        effect(host, target, id, *duration, *amplifier);
                    }
                }
            }
            !recoverable
        }
        Hit::Chorus(diameter) => {
            let Some(living) = host.living(target) else { return false };
            let Some(at) = target.position(&*host) else { return false };
            for _ in 0..16 {
                let x = at[0] + (rand.next_f64() - 0.5) * diameter;
                let y = at[1] + f64::from(rand.next_int(diameter as i32) - (diameter / 2.0) as i32);
                let z = at[2] + (rand.next_f64() - 0.5) * diameter;
                if living.random_teleport(host, [x, y.max(-64.0), z], None) {
                    let fox = target.kind(&*host).is_some_and(|k| k.id(&*host) == "minecraft:fox");
                    let sound = if fox { "minecraft:entity.fox.teleport" } else { "minecraft:item.chorus_fruit.teleport" };
                    if let Some(level) = target.level(&*host) {
                        let _ = level.play_sound(host, sound, at, mod_api::SoundSource::Players, 1.0, 1.0);
                    }
                    let _ = target.play_sound(host, sound, 1.0, 1.0);
                    if backtank::player_of(host, target).is_none() {
                        let _ = target.set_velocity(host, [0.0; 3]);
                    }
                    return true;
                }
            }
            false
        }
        Hit::CureZombieVillager => {
            // A weakened zombie villager starts curing (`mobInteract` with a golden apple);
            // anything else gets the golden apple's food effects (not recoverable).
            let weak = host
                .effect_key("minecraft:weakness")
                .and_then(|w| host.living(target).and_then(|l| l.effect(&*host, w)))
                .is_some();
            let zombie = target.kind(&*host).is_some_and(|k| k.id(&*host) == "minecraft:zombie_villager");
            if zombie && weak {
                return cure_zombie_villager(host, target);
            }
            effect(host, target, "minecraft:regeneration", 100, 1);
            effect(host, target, "minecraft:absorption", 2400, 0);
            true
        }
        Hit::SuspiciousStew => {
            if let Some(Tag::List(list)) =
                stack.components().and_then(|c| c.as_nbt().get(&"minecraft:suspicious_stew_effects".into()).cloned())
            {
                for e in list {
                    let Tag::Compound(e) = e else { continue };
                    let id = match e.get(&"id".into()) {
                        Some(Tag::String(s)) => s.to_string_lossy().to_string(),
                        _ => continue,
                    };
                    let duration = match e.get(&"duration".into()) {
                        Some(Tag::Int(d)) => *d,
                        _ => 160,
                    };
                    effect(host, target, &id, duration, 0);
                }
            }
            false
        }
    }
}

/// `ZombieVillager.mobInteract` with a golden apple from Create's converter: starts the cure.
fn cure_zombie_villager(host: &mut dyn ServerHost, target: EntityRef) -> bool {
    let mut nbt = Compound::new();
    // `startConverting`: 3600 to 6000 ticks, strength from weakness, as vanilla's random would.
    nbt.insert("ConversionTime".into(), Tag::Int(4800));
    let _ = target.merge_nbt(host, nbt);
    effect(host, target, "minecraft:strength", 4800, 0);
    let _ = target.play_sound(host, "minecraft:entity.zombie_villager.cure", 1.0, 1.0);
    true
}

/// `PotatoProjectileEntity.onHitBlock` (server side).
fn hit_block(
    host: &mut dyn ServerHost,
    level: LevelRef,
    p: &mut Projectile,
    pos: [i32; 3],
    face: mod_api::BlockFace,
    at: [f64; 3],
) {
    pop(host, level, p, at);
    let mut rand = Rand::new(p.random as u64 ^ 0x5bd1);
    let took = p.kind.on_block_hit.is_some_and(|a| block_action(host, level, a, pos, face, at));
    if !took {
        drop_or_recover(host, level, p, &mut rand);
    }
    p.dead = true;
}

fn face_offset(face: mod_api::BlockFace) -> [i32; 3] {
    use mod_api::BlockFace::*;
    match face {
        Down => [0, -1, 0],
        Up => [0, 1, 0],
        North => [0, 0, -1],
        South => [0, 0, 1],
        West => [-1, 0, 0],
        East => [1, 0, 0],
        _ => [0, 0, 0],
    }
}

fn is_air(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    level
        .block_state(host, pos)
        .and_then(|s| host.block_state_string(s))
        .is_some_and(|s| s.ends_with(":air") || s.starts_with("minecraft:air") || s.starts_with("minecraft:cave_air"))
}

/// A block hit action; true when it took the hit.
fn block_action(
    host: &mut dyn ServerHost,
    level: LevelRef,
    action: BlockHit,
    pos: [i32; 3],
    face: mod_api::BlockFace,
    at: [f64; 3],
) -> bool {
    if !level.is_loaded(&*host, pos) {
        return true;
    }
    let o = face_offset(face);
    let place = [pos[0] + o[0], pos[1] + o[1], pos[2] + o[2]];
    let replaceable = level
        .block_state(&*host, place)
        .and_then(|s| mod_api::backend_of(&*host).and_then(|b| b.block_state_replaceable(s)))
        .unwrap_or(false);
    match action {
        // `PlantCrop`: Create plants only blocks that are NeoForge `SpecialPlantable`s. Vanilla's
        // crop blocks (potatoes, carrots) are not, so in Create 6.0.10 a potato or carrot never
        // plants: the action answers false and the projectile drops its (empty) drop stack.
        BlockHit::PlantCrop(_) => {
            let _ = replaceable;
            false
        }
        BlockHit::PlaceOnGround(block) => {
            if !replaceable {
                return false;
            }
            let Some(state) = host.block_state_id(block) else { return false };
            if face == mod_api::BlockFace::Up {
                let flags = mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS;
                let _ = level.set_block(host, place, state, flags);
            } else {
                let mut y = at[1] - 0.5;
                if !is_air(&*host, level, [place[0], place[1] + 1, place[2]]) {
                    y = y.min(f64::from(place[1]));
                }
                if !is_air(&*host, level, [place[0], place[1] - 1, place[2]]) {
                    y = y.max(f64::from(place[1]));
                }
                let dim = level.dimension_id().to_owned();
                let at = [f64::from(place[0]) + 0.5, y, f64::from(place[2]) + 0.5];
                let _ = host.spawn_falling_block(&dim, state, at, [0.0; 3], mod_api::Falling::default());
            }
            true
        }
    }
}

/// What the item part answers on each side (`PotatoCannonItem.use`).
pub fn use_item(host: HostSide<'_>, event: &mut mod_api::UseItemEvent<'_>) -> Option<InteractionResult> {
    match host {
        HostSide::Client(host) => {
            let player = host.local_player()?;
            client_ammo(&*host, player).map(|_| InteractionResult::Success)
        }
        HostSide::Server(host) => fire(host, event.player, event.hand, event.stack),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn barrel_sits_right_of_and_ahead_of_the_eye() {
        // Facing south (yaw 0), level: the main hand's barrel is to the player's right (-x),
        // 0.15 down and 1.5 ahead (+z).
        let b = barrel_vec([0.0, 0.0, 0.0], [0.0, 0.0], true, [0.75, -0.15, 1.5]);
        assert!((b[0] + 0.75).abs() < 1e-9 && (b[1] + 0.15).abs() < 1e-9 && (b[2] - 1.5).abs() < 1e-9);
    }

    #[test]
    fn look_at_keeps_the_forward_axis() {
        let v = look_at([0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
        assert!((v[0] - 1.0).abs() < 1e-9 && v[1].abs() < 1e-9 && v[2].abs() < 1e-9);
    }
}
