//! Seats (`SeatBlock`, `SeatEntity`, `SeatInteractionBehaviour`, `SeatMovementBehaviour`).
//!
//! Create's `SeatEntity` is an invisible entity of its own that the sitter rides. A wasm mod has
//! no entity types of its own, so a seat here is a `minecraft:interaction` (risk 7 of the plan),
//! tagged [`TAG`], `0.25` wide and [`HEIGHT`] tall: a player riding it sits where Create's seat
//! puts them (`SeatEntity.positionRider`: the seat's 0.35 passenger point, 1/16 up, less the
//! rider's own vehicle attachment), and so does a pig.
//!
//! On a contraption a seat's entity is kept on the structure with the engine's
//! `structure_attach_entity`, made when someone sits down and dropped when they leave. Its tag
//! `create.seat.on.<structure>` remembers the structure, so that once the structure is put back
//! together in the world the seat lands on its seat block with its sitter
//! (`Contraption.addPassengersToWorld`), or goes, putting them off.

use mod_api::{
    EntityRef, Host, HostSide, InteractionResult, LevelRef, MobCategory, MovingStructureId, PlayerRef, ServerHost, Tag,
};

/// The tag every seat entity carries.
pub const TAG: &str = "create.seat";
/// The tag of a seat kept on a structure: this, then its id.
const ON: &str = "create.seat.on.";

/// The seat entity's height: Create's seat (0.35 tall) seats its rider 1/16 above its passenger
/// point; an interaction seats it on top of its box.
const HEIGHT: f32 = 0.4125;
const WIDTH: f32 = 0.25;

/// `DyeColor`, in Create's `AllBlocks.SEATS` order.
pub const COLOURS: [&str; 16] = [
    "white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray", "light_gray", "cyan", "purple",
    "blue", "brown", "green", "red", "black",
];

/// Whether `id` is one of the sixteen seats.
pub fn is_seat(id: &str) -> bool {
    colour_of(id).is_some()
}

/// A seat block's colour.
fn colour_of(id: &str) -> Option<&'static str> {
    let path = id.strip_prefix("create:")?.strip_suffix("_seat")?;
    COLOURS.iter().copied().find(|c| *c == path)
}

fn block_id(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> String {
    super::super::id_at(host, level, pos)
}

fn is_seat_entity(host: &dyn Host, e: EntityRef) -> bool {
    e.kind(host).is_some_and(|k| k.id(host) == "minecraft:interaction")
        && e.tags(host).is_some_and(|t| t.iter().any(|t| t == TAG))
}

/// The seat entities in the block at `pos` (`level.getEntitiesOfClass(SeatEntity.class, new AABB(pos))`).
pub fn seats_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Vec<EntityRef> {
    let lo = pos.map(|v| v as f64);
    let hi = lo.map(|v| v + 1.0);
    level
        .entities_in(host, lo, hi)
        .unwrap_or_default()
        .into_iter()
        .filter(|e| is_seat_entity(host, *e))
        .collect()
}

/// `SeatBlock.isSeatOccupied`.
pub fn occupied(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    !seats_at(host, level, pos).is_empty()
}

/// Who sits on the seat block at `pos`, if anyone.
pub fn sitter_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<EntityRef> {
    seats_at(host, level, pos)
        .into_iter()
        .find_map(|s| s.passengers(host).and_then(|p| p.first().copied()))
}

fn is_player(host: &dyn Host, e: EntityRef) -> bool {
    e.kind(host).is_some_and(|k| k.id(host) == "minecraft:player")
}

/// `SeatBlock.canBePickedUp`: a living entity that is no player, shulker or one of
/// `#create:ignore_seat`, and not hostile (`seatHostileMobs` is false by default).
pub fn can_be_picked_up(host: &dyn Host, e: EntityRef) -> bool {
    let Some(kind) = e.kind(host).map(|k| k.id(host)) else {
        return false;
    };
    if kind == "minecraft:player" || kind == "minecraft:shulker" || kind == "minecraft:interaction" {
        return false;
    }
    if in_entity_tag(host, &kind, "create:ignore_seat") {
        return false;
    }
    if e.classification(host).is_some_and(|c| !friendly(c)) {
        return false;
    }
    host.living(e).is_some()
}

/// `MobCategory.isFriendly`: every category but monsters.
fn friendly(c: MobCategory) -> bool {
    !matches!(c, MobCategory::Monster)
}

fn in_entity_tag(host: &dyn Host, id: &str, tag: &str) -> bool {
    let (Some(reg), Some(i)) = (
        crate::processing::items::ident("minecraft:entity_type"),
        crate::processing::items::ident(id),
    ) else {
        return false;
    };
    host.registry_entry_in_tag(&mod_api::RegistryEntry::new(reg, i), tag)
        .unwrap_or(false)
}

/// A new seat entity at `at` (its bottom centre), tagged with `extra` too.
fn summon(host: &mut dyn ServerHost, level: LevelRef, at: [f64; 3], extra: Option<&str>) -> Option<EntityRef> {
    let mut nbt = mod_api::Compound::new();
    nbt.insert("width".into(), Tag::Float(WIDTH.to_bits()));
    nbt.insert("height".into(), Tag::Float(HEIGHT.to_bits()));
    let mut tags = vec![Tag::String(TAG.into())];
    if let Some(t) = extra {
        tags.push(Tag::String(t.into()));
    }
    nbt.insert("Tags".into(), Tag::List(tags.into()));
    let id = host.summon(level.dimension_id(), "minecraft:interaction", at, nbt)?;
    host.entity(id)
}

/// `SeatBlock.sitDown`: `entity` sits on the seat block at `pos`.
pub fn sit(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], entity: EntityRef) -> bool {
    let at = [pos[0] as f64 + 0.5, pos[1] as f64, pos[2] as f64 + 0.5];
    let Some(seat) = summon(host, level, at, None) else {
        return false;
    };
    if entity.start_riding(host, seat, true) {
        return true;
    }
    let _ = seat.discard(host);
    false
}

/// `SeatBlock.getLeashed`: a mob the player leads within 10 blocks that can sit.
fn leashed(host: &dyn Host, level: LevelRef, player: EntityRef) -> Option<EntityRef> {
    let at = player.position(host)?;
    let lo = [at[0] - 10.3, at[1] - 10.0, at[2] - 10.3];
    let hi = [at[0] + 10.3, at[1] + 11.8, at[2] + 10.3];
    level.entities_in(host, lo, hi)?.into_iter().find(|e| {
        matches!(e.leash_holder(host), Some(mod_api::LeashHolder::Entity(h)) if h == player)
            && can_be_picked_up(host, *e)
    })
}

/// The dye colour a stack is (`DyeColor.getColor`), if it is a dye.
fn dye_of(host: &dyn Host, stack: Option<&mod_api::ItemStack>) -> Option<&'static str> {
    let id = stack.filter(|s| s.count() > 0).map(|s| crate::processing::items::item_id(host, s))?;
    let path = id.strip_prefix("minecraft:")?.strip_suffix("_dye")?;
    COLOURS.iter().copied().find(|c| *c == path)
}

/// What a use on the seat block at `click.pos` does (`SeatBlock.useItemOn`), on either side:
/// None to pass it on.
fn answer(host: &dyn Host, level: LevelRef, click: &mod_api::BlockClick<'_>) -> Option<Use> {
    let colour = colour_of(&block_id(host, level, click.pos))?;
    if crate::wrench::sneaking(host, click.player_entity_id) {
        return None;
    }
    match dye_of(host, click.stack) {
        Some(dye) if dye != colour => return Some(Use::Dye(dye)),
        _ => {}
    }
    match seats_at(host, level, click.pos).first() {
        Some(seat) => {
            let riders = seat.passengers(host).unwrap_or_default();
            if riders.first().is_some_and(|r| is_player(host, *r)) {
                None
            } else {
                Some(Use::Take(*seat))
            }
        }
        None => Some(Use::Sit),
    }
}

enum Use {
    Dye(&'static str),
    Take(EntityRef),
    Sit,
}

/// The server's side of a use on a seat.
pub fn use_on(host: &mut dyn ServerHost, click: &mod_api::BlockClick<'_>) -> Option<InteractionResult> {
    let level = host.level(click.dimension.key().id())?;
    let player = host.entity(u32::try_from(click.player_entity_id).ok()?)?;
    match answer(&*host, level, click)? {
        Use::Dye(dye) => {
            let waterlogged = level.block_property(&*host, click.pos, "waterlogged").unwrap_or("false".into());
            let state = host.block_state_id(&format!("create:{dye}_seat[waterlogged={waterlogged}]"))?;
            let _ = level.set_block(
                host,
                click.pos,
                state,
                mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS,
            );
        }
        Use::Take(seat) => {
            let _ = seat.eject_passengers(host);
            let _ = player.start_riding(host, seat, false);
        }
        Use::Sit => {
            let who = leashed(&*host, level, player).unwrap_or(player);
            sit(host, level, click.pos, who);
        }
    }
    Some(InteractionResult::Success)
}

/// The client's answer to a use on a seat (`isClientSide → SUCCESS`).
pub fn client_use(host: &dyn Host, click: &mod_api::BlockClick<'_>) -> Option<InteractionResult> {
    let level = host.level(click.dimension.key().id())?;
    answer(host, level, click).map(|_| InteractionResult::Success)
}

// --- Seats on contraptions. ---

fn on_tag(sid: MovingStructureId) -> String {
    format!("{ON}{}", sid.raw())
}

fn structure_of(host: &dyn Host, e: EntityRef) -> Option<(MovingStructureId, String)> {
    e.tags(host)?.into_iter().find_map(|t| {
        let raw = t.strip_prefix(ON)?.parse::<u64>().ok()?;
        Some((MovingStructureId::from_raw(raw), t))
    })
}

/// Where a seat at `local` keeps its entity on the structure (the seat block's bottom centre).
fn seat_point(local: [i32; 3]) -> [f64; 3] {
    [local[0] as f64 + 0.5, local[1] as f64, local[2] as f64 + 0.5]
}

/// The seat entity kept at the seat `local` of structure `sid`, if any.
fn attached_at(host: &dyn ServerHost, sid: MovingStructureId, local: [i32; 3]) -> Option<EntityRef> {
    let want = seat_point(local);
    host.structure_attached(sid)
        .into_iter()
        .find(|a| (0..3).all(|i| (a.local[i] - want[i]).abs() < 1e-3) && is_seat_entity(host, a.entity))
        .map(|a| a.entity)
}

/// Who sits on the seat `local` of structure `sid`.
pub fn sitter_on(host: &dyn ServerHost, sid: MovingStructureId, local: [i32; 3]) -> Option<EntityRef> {
    let seat = attached_at(host, sid, local)?;
    seat.passengers(host)?.first().copied()
}

/// The seats a structure carries (`Contraption.getSeats`), from its actors.
pub fn seats_of(data: &mod_api::Compound) -> Vec<[i32; 3]> {
    crate::contraptions::actors::shown(data)
        .actors
        .into_iter()
        .filter(|(_, kind, _)| super::is_seat_kind(*kind))
        .map(|(p, _, _)| p)
        .collect()
}

/// `AbstractContraptionEntity.addSittingPassenger`: `entity` sits on the seat `local` of
/// structure `sid`. A player takes the seat from a mob; nobody takes it from a player.
pub fn sit_on_structure(host: &mut dyn ServerHost, sid: MovingStructureId, local: [i32; 3], entity: EntityRef) -> bool {
    let Some(info) = host.structure_info(sid) else {
        return false;
    };
    let player = is_player(&*host, entity);
    // Off the seat it sits on now, if it sits on another of this structure.
    if let Some(vehicle) = entity.vehicle(&*host) {
        if structure_of(&*host, vehicle).is_some_and(|(s, _)| s == sid) {
            let _ = entity.stop_riding(host);
        }
    }
    let seat = match attached_at(&*host, sid, local) {
        Some(seat) => {
            if let Some(r) = seat.passengers(&*host).and_then(|p| p.first().copied()) {
                if is_player(&*host, r) || !player {
                    return false;
                }
                let _ = r.stop_riding(host);
            }
            seat
        }
        None => {
            let Some(level) = info.level.id(&*host).and_then(|d| host.level(&d)) else {
                return false;
            };
            let point = seat_point(local);
            let Some(seat) = summon(host, level, info.to_world(point), Some(&on_tag(sid))) else {
                return false;
            };
            if host.structure_attach_entity(sid, seat, point).is_err() {
                let _ = seat.discard(host);
                return false;
            }
            seat
        }
    };
    entity.start_riding(host, seat, true)
}

/// A player used the carried block `local` of `sid`: a seat seats them.
pub fn structure_click(host: &mut dyn ServerHost, player: PlayerRef, sid: MovingStructureId, local: [i32; 3]) -> bool {
    let Some(info) = host.structure_info(sid) else {
        return false;
    };
    if !seats_of(&info.data).contains(&local) {
        return false;
    }
    if player.entity().is_shift_key_down(&*host).unwrap_or(false) {
        return true;
    }
    sit_on_structure(host, sid, local, player.entity());
    true
}

/// A carried seat's tick (`SeatMovementBehaviour.visitNewPosition`, and
/// `SeatInteractionBehaviour.handleEntityCollision` for mobs touching it).
pub fn actor_tick(host: &mut dyn ServerHost, t: &mut crate::features::ActorTick<'_>) {
    let level = t.level;
    let sitter = sitter_on(&*host, t.structure, t.local);
    if t.visit {
        t.first = false;
        if let Some(sitter) = sitter {
            // Into a solid block (or a bottom slab) the sitter gets off on top of it.
            let id = block_id(&*host, level, t.grid);
            let slab = id.ends_with("_slab") && level.block_property(&*host, t.grid, "type").as_deref() == Some("bottom");
            let solid = slab || occludes(&*host, level, t.grid);
            if solid {
                let _ = sitter.stop_riding(host);
                let up = if slab { 0.5 } else { 1.0 };
                let at = [t.grid[0] as f64 + 0.5, t.grid[1] as f64 + 0.5 + up, t.grid[2] as f64 + 0.5];
                let _ = sitter.teleport_to(host, at, None);
            }
        }
    }
    if sitter.is_none() {
        // A mob in the seat's block sits down on it.
        let lo = t.grid.map(|v| v as f64);
        let hi = [lo[0] + 1.0, lo[1] + 1.0, lo[2] + 1.0];
        let mob = level
            .entities_in(&*host, lo, hi)
            .unwrap_or_default()
            .into_iter()
            .find(|e| e.vehicle(&*host).is_none() && can_be_picked_up(&*host, *e));
        if let Some(mob) = mob {
            sit_on_structure(host, t.structure, t.local, mob);
        }
    }
}

/// `BlockState.canOcclude`, near enough: a full collision cube.
fn occludes(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    level
        .block_state(host, pos)
        .and_then(|s| level.block_shape(host, s, pos, mod_api::BlockShapeKind::Collision))
        .is_some_and(|boxes| {
            boxes.iter().any(|b| {
                b[..3].iter().all(|v| *v <= 1e-6) && b[3..].iter().all(|v| *v >= 1.0 - 1e-6)
            })
        })
}

// --- Once a tick. ---

/// `SeatEntity.tick` for every seat near a player, and `SeatBlock.updateEntityAfterFallOn` for
/// the mobs standing on a seat block.
pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef) {
    let Some(players) = level.online_players(&*host) else {
        return;
    };
    let mut seen: Vec<u32> = Vec::new();
    for p in players {
        let Some(at) = p.entity().position(&*host) else {
            continue;
        };
        const R: f64 = 48.0;
        let lo = [at[0] - R, at[1] - R, at[2] - R];
        let hi = [at[0] + R, at[1] + R, at[2] + R];
        for e in level.entities_in(&*host, lo, hi).unwrap_or_default() {
            if seen.contains(&e.id()) {
                continue;
            }
            seen.push(e.id());
            if is_seat_entity(&*host, e) {
                tick_seat(host, level, e);
            } else if e.vehicle(&*host).is_none() && e.on_ground(&*host) == Some(true) {
                fall_on(host, level, e);
            }
        }
    }
}

/// A mob on the ground in a seat block's space sits on it.
fn fall_on(host: &mut dyn ServerHost, level: LevelRef, e: EntityRef) {
    let Some(at) = e.position(&*host) else {
        return;
    };
    let pos = at.map(|v| v.floor() as i32);
    if !is_seat(&block_id(&*host, level, pos)) || occupied(&*host, level, pos) {
        return;
    }
    if !can_be_picked_up(&*host, e) {
        return;
    }
    sit(host, level, pos, e);
}

fn tick_seat(host: &mut dyn ServerHost, level: LevelRef, seat: EntityRef) {
    let riders = seat.passengers(&*host).unwrap_or_default();
    if let Some((sid, tag)) = structure_of(&*host, seat) {
        let still = host.structure_attached(sid).iter().any(|a| a.entity == seat);
        if still {
            if riders.is_empty() {
                let _ = host.structure_detach_entity(seat);
                let _ = seat.discard(host);
            }
            return;
        }
        // The structure was put back: onto the seat block it landed on (`addPassengersToWorld`).
        let _ = seat.remove_tag(host, &tag);
        let Some(at) = seat.position(&*host) else {
            return;
        };
        let pos = [at[0].floor() as i32, (at[1] + 0.25).floor() as i32, at[2].floor() as i32];
        if is_seat(&block_id(&*host, level, pos)) && !riders.is_empty() {
            let to = [pos[0] as f64 + 0.5, pos[1] as f64, pos[2] as f64 + 0.5];
            let _ = seat.teleport_to(host, to, None);
            for r in &riders {
                if r.vehicle(&*host) != Some(seat) {
                    let _ = r.start_riding(host, seat, true);
                }
            }
            return;
        }
        let _ = seat.discard(host);
        return;
    }
    let Some(at) = seat.position(&*host) else {
        return;
    };
    let pos = at.map(|v| v.floor() as i32);
    if riders.is_empty() || !is_seat(&block_id(&*host, level, pos)) {
        let _ = seat.discard(host);
    }
}

/// The client's or server's use on a seat block, for the feature's hooks.
pub fn use_item_on_block(host: HostSide, event: &mut mod_api::UseItemOnBlockEvent<'_>) -> mod_api::Flow {
    let HostSide::Server(h) = host else {
        return mod_api::Flow::Continue;
    };
    if event.phase != mod_api::UsePhase::Block {
        return mod_api::Flow::Continue;
    }
    match use_on(h, &event.click) {
        Some(r) => {
            *event.cancellation_result = r;
            mod_api::Flow::Cancel
        }
        None => mod_api::Flow::Continue,
    }
}
