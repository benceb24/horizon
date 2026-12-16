//! The wand of symmetry (`SymmetryWandItem`, `SymmetryHandler`, `ConfigureSymmetryWandPacket`,
//! `SymmetryEffectPacket`).
//!
//! A click on a block puts the wand's mirror on the block in front of the clicked face and turns
//! it on; a click in the air turns it off; sneaking opens the screen ([`screen`]) that picks the
//! mirror and its orientation. While a wand in the hotbar is on, a block the player places is
//! copied to the mirrored positions (taking a block from the inventory for each in survival)
//! and a block they break is broken at them too.
//!
//! Create copies the block inside the place event (NeoForge fires it after the block is set).
//! Horizon's `entity_place` comes before the block is written, so the copies are made on the
//! next level tick, once the placement stood: the stack has shrunk by then, which is what
//! Create's own payment for the first block ends up doing.
//!
//! Differences: the copies' shapes aren't updated against their neighbours (`updateShape`:
//! fences and panes keep their mirrored sides); the client draws the mirror of a wand anywhere
//! in the inventory (it can't tell hotbar slots apart); the effect lines are server particles.

pub mod mirror;
pub mod screen;

use std::sync::{Mutex, OnceLock};

use mod_api::{
    ClientHost, Compound, Hand, Host, HostSide, InteractionResult, ItemStack, LevelRef, LightCoords,
    LivingRef, ModelInstance, Overlay, ParticleOptions, PayloadCodec, PayloadId, PlayerRef, Registrar, ServerHost,
    Tag, ToServer, VarInt,
};

use self::mirror::{Kind, Mirror};
use crate::kinetics::geometry::Dir;
use crate::schematics::core::template::State;

pub const WAND: &str = "create:wand_of_symmetry";
pub const COMPONENT: &str = "create:symmetry_wand";
pub const ENABLE: &str = "create:symmetry_wand_enable";
/// `CEquipment.maxSymmetryWandRange`.
const RANGE: f64 = 50.0;

// The mirrors' partial models are in `gadgets::PARTS` (`symmetry_plane`, `symmetry_crossplane`,
// `symmetry_tripleplane`).

fn components(stack: &ItemStack) -> Option<Compound> {
    stack.components().map(|c| c.as_nbt().clone())
}

/// `getMirror` (an `EmptyMirror` at the origin when the wand has none) and `isEnabled`.
pub fn read(stack: &ItemStack) -> (Mirror, bool) {
    let c = components(stack);
    let mirror = match c.as_ref().and_then(|c| c.get(&COMPONENT.into())) {
        Some(Tag::Compound(m)) => Mirror::from_nbt(m),
        _ => Mirror::new(Kind::Empty, [0.0; 3]),
    };
    let enabled = matches!(c.as_ref().and_then(|c| c.get(&ENABLE.into())), Some(Tag::Byte(b)) if *b != 0);
    (mirror, enabled)
}

/// The wand with this mirror and enable flag.
pub fn with(stack: &ItemStack, mirror: &Mirror, enabled: bool) -> ItemStack {
    let mut out = stack.clone();
    let mut patch = Compound::new();
    patch.insert(COMPONENT.into(), Tag::Compound(mirror.to_nbt()));
    patch.insert(ENABLE.into(), Tag::Byte(i8::from(enabled)));
    let _ = out.apply_components(&patch);
    out
}

fn is_wand(host: &dyn Host, stack: &ItemStack) -> bool {
    stack.count() > 0 && stack.item().id(host) == WAND
}

/// `Player.getDirection`: the horizontal direction of a yaw.
fn horizontal(yaw: f32) -> Dir {
    match ((yaw / 90.0 + 0.5).floor() as i32) & 3 {
        0 => Dir::South,
        1 => Dir::West,
        2 => Dir::North,
        _ => Dir::East,
    }
}

// --- The item. ---

pub struct WandItem;

#[mod_api::horizon_part]
impl mod_api::ItemPart for WandItem {
    /// `useOn`.
    fn use_on(&self, host: HostSide<'_>, event: &mut mod_api::UseOnEvent<'_>) -> Option<InteractionResult> {
        let sneaking = match &host {
            HostSide::Server(h) => crate::wrench::sneaking(&**h, event.player_entity_id),
            HostSide::Client(h) => crate::wrench::sneaking(&**h, event.player_entity_id),
        };
        match host {
            HostSide::Client(_) => {
                if sneaking {
                    screen::request_open(event.hand, read(event.stack).0);
                }
            }
            HostSide::Server(h) => {
                let player = h.player(event.player)?;
                cooldown(h, player, event.stack);
                if !sneaking && event.hand == Hand::Main {
                    let pos = [0, 1, 2].map(|i| event.pos[i] + event.face[i]);
                    place_mirror(h, player, event.stack, pos);
                }
            }
        }
        Some(InteractionResult::Success)
    }

    /// `use`: sneaking opens the screen, otherwise the wand turns off.
    fn use_item(&self, host: HostSide<'_>, event: &mut mod_api::UseItemEvent<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Client(h) => {
                if crate::wrench::sneaking(&*h, event.player_entity_id) {
                    screen::request_open(event.hand, read(event.stack).0);
                }
            }
            HostSide::Server(h) => {
                if !crate::wrench::sneaking(&*h, event.player_entity_id) {
                    let player = h.player(event.player)?;
                    let (mirror, _) = read(event.stack);
                    let wand = with(event.stack, &mirror, false);
                    let _ = LivingRef::new(player.entity()).set_hand_item(h, event.hand, Some(wand));
                }
            }
        }
        Some(InteractionResult::Success)
    }
}

/// `getCooldowns().addCooldown(this, 5)`.
fn cooldown(host: &mut dyn ServerHost, player: PlayerRef, stack: &ItemStack) {
    let group = host.item_cooldown_group(stack);
    let _ = player.set_item_cooldown(host, &group, 5);
}

/// `useOn` on the server, main hand, not sneaking: the mirror moves to `pos` and turns on.
fn place_mirror(host: &mut dyn ServerHost, player: PlayerRef, stack: &ItemStack, pos: [i32; 3]) {
    let entity = player.entity();
    let yaw = entity.rotation(&*host).map_or(0.0, |r| r[0]);
    let facing = horizontal(yaw);
    let along_z = matches!(facing, Dir::North | Dir::South);
    let at = pos.map(f64::from);
    let (previous, _) = read(stack);
    let mirror = if previous.kind == Kind::Empty {
        let mut m = Mirror::new(Kind::Plane, at);
        m.set_orientation(if along_z { 0 } else { 1 });
        m
    } else {
        let mut m = previous;
        m.position = at;
        match m.kind {
            Kind::Plane => m.set_orientation(if along_z { 0 } else { 1 }),
            Kind::Cross => {
                let abs = (yaw % 90.0).abs();
                m.set_orientation(if abs > 22.0 && abs < 67.0 { 1 } else { 0 });
            }
            _ => {}
        }
        m
    };
    let wand = with(stack, &mirror, true);
    let _ = LivingRef::new(entity).set_hand_item(host, Hand::Main, Some(wand));
}

// --- Copying placed and broken blocks. ---

/// Placements heard this tick, copied on the next level tick: player, dimension, position and
/// the state placed.
static PLACED: Mutex<Vec<(u128, String, [i32; 3], String)>> = Mutex::new(Vec::new());

/// The wands in the player's hotbar (slot and stack), on the server.
fn hotbar_wands(host: &dyn Host, player: PlayerRef) -> Vec<(u32, ItemStack)> {
    player
        .inventory_slots(host)
        .unwrap_or_default()
        .into_iter()
        .filter(|(slot, s)| *slot < 9 && is_wand(host, s))
        .collect()
}

/// `SymmetryHandler.onBlockPlaced` (lowest priority, not when canceled).
pub fn placed(host: &mut dyn ServerHost, event: &mod_api::EntityPlaceEvent) {
    if event.cancelled {
        return;
    }
    let Some(placer) = event.placer else { return };
    let Some(player) = crate::equipment::gadgets::backtank::player_of(host, placer) else { return };
    if hotbar_wands(&*host, player).is_empty() {
        return;
    }
    let Some(state) = host.block_state_string(event.state) else { return };
    let Some(level) = player.level(&*host) else { return };
    let dim = level.dimension_id().to_owned();
    let pos = [event.pos.x, event.pos.y, event.pos.z];
    PLACED.lock().unwrap().push((player.uuid(), dim, pos, state));
}

/// Copies the placements heard since the last tick in `level`.
pub fn tick(host: &mut dyn ServerHost, level: LevelRef) {
    let dim = level.dimension_id();
    let mine: Vec<_> = {
        let mut all = PLACED.lock().unwrap();
        if all.is_empty() {
            return;
        }
        let (mine, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut *all).into_iter().partition(|p| p.1 == dim);
        *all = rest;
        mine
    };
    for (uuid, _, pos, state) in mine {
        let Some(player) = host.player(uuid) else { continue };
        // The placement stood (no later listener or the game refused it).
        let now = level.block_state(&*host, pos).and_then(|s| host.block_state_string(s));
        if now.as_deref().map(block_name) != Some(block_name(&state)) {
            continue;
        }
        for (_, wand) in hotbar_wands(&*host, player) {
            apply(host, level, player, &wand, pos, &State::parse(&state));
        }
    }
}

fn block_name(state: &str) -> &str {
    state.split('[').next().unwrap_or(state)
}

fn distance(a: [f64; 3], b: [i32; 3]) -> f64 {
    (0..3).map(|i| (a[i] - f64::from(b[i])).powi(2)).sum::<f64>().sqrt()
}

/// `SymmetryWandItem.apply`.
fn apply(host: &mut dyn ServerHost, level: LevelRef, player: PlayerRef, wand: &ItemStack, pos: [i32; 3], state: &State) {
    let (mirror, enabled) = read(wand);
    if !enabled || mirror.kind == Kind::Empty {
        return;
    }
    // `BlockItem.BY_BLOCK.containsKey`.
    if crate::schematics::cannon::requirement::block_item(&*host, &state.name).is_none() {
        return;
    }
    if distance(mirror.position, pos) > RANGE {
        return;
    }
    let creative = player.is_creative(&*host).unwrap_or(false);
    let mut targets = vec![pos];
    for (at, copy) in mirror.process(pos, state) {
        if at == pos || !unobstructed(&*host, level, at) {
            continue;
        }
        let Some(id) = host.block_state_id(&copy.to_command()) else { continue };
        if creative {
            if level.set_block(host, at, id, mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS).is_ok() {
                targets.push(at);
            }
            continue;
        }
        let Some(to_replace) = level.block_state(&*host, at) else { continue };
        let backend = mod_api::backend_of(&*host);
        let replaceable = backend.as_ref().and_then(|b| b.block_state_replaceable(to_replace)).unwrap_or(false);
        let unbreakable = backend.as_ref().and_then(|b| b.block_state_destroy_speed(to_replace)) == Some(-1.0);
        if !replaceable || unbreakable {
            continue;
        }
        if find_and_remove(host, player, &copy, 1) == 0 {
            continue;
        }
        if level.set_block(host, at, id, mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS).is_ok() {
            targets.push(at);
        }
    }
    effect(host, level, mirror.position, &targets);
}

/// `Level.isUnobstructed(state, pos, CollisionContext.of(player))`, for a full block: no living
/// thing stands in the cell.
fn unobstructed(host: &dyn Host, level: LevelRef, at: [i32; 3]) -> bool {
    let lo = at.map(f64::from);
    let hi = at.map(|v| f64::from(v) + 1.0);
    !level
        .entities_in(host, lo, hi)
        .unwrap_or_default()
        .into_iter()
        .any(|e| host.living(e).and_then(|l| l.alive(host)).unwrap_or(false))
}

/// `BlockHelper.findAndRemoveInInventory`: takes up to `amount` of the block's item (doubled for
/// a double slab, times the count of candles, pickles or eggs, plus the extra faces of a vine),
/// from the selected slot first, then the inventory in slot order. Returns how many it took.
fn find_and_remove(host: &mut dyn ServerHost, player: PlayerRef, state: &State, amount: i32) -> i32 {
    let Some(required) = crate::schematics::cannon::requirement::block_item(&*host, &state.name) else { return 0 };
    let mut amount = amount;
    if state.get("type") == Some("double") && state.name.ends_with("_slab") {
        amount *= 2;
    }
    for key in ["candles", "pickles", "eggs"] {
        if let Some(n) = state.get(key).and_then(|v| v.parse::<i32>().ok()) {
            amount *= n;
        }
    }
    if matches!(state.name.as_str(), "minecraft:vine" | "minecraft:glow_lichen" | "minecraft:sculk_vein") {
        let faces = ["up", "down", "north", "south", "east", "west"].iter().filter(|f| state.get(f) == Some("true")).count();
        amount += faces as i32 - 1;
    }
    let selected = player.selected_slot(&*host).unwrap_or(0) as u32;
    let mut slots = player.inventory_slots(&*host).unwrap_or_default();
    // Selected first, then 0..41 in order.
    slots.sort_by_key(|(s, _)| if *s == selected { -1 } else { i64::from(*s) });
    let mut found = 0;
    for (slot, stack) in slots {
        if found == amount {
            break;
        }
        if slot > 40 || stack.item() != required || stack.count() == 0 {
            continue;
        }
        let take = (stack.count() as i32).min(amount - found);
        let rest = stack.shrink(take as u32);
        let _ = player.set_inventory_slot(host, slot, rest);
        found += take;
    }
    found
}

/// `SymmetryHandler.onBlockDestroyed` / `SymmetryWandItem.remove` for each wand in the hotbar:
/// the copies of a block broken by the acting player go too (in survival only those of the
/// same block, dropping their items where the player broke theirs).
pub fn broken(host: &mut dyn ServerHost, event: &mod_api::BreakBlockEvent<'_>) {
    if event.cancelled {
        return;
    }
    let Some(player) = host.players().acting_player() else { return };
    let wands = hotbar_wands(&*host, player);
    if wands.is_empty() {
        return;
    }
    let Some(level) = player.level(&*host) else { return };
    let pos = event.pos;
    let og = host.block_state_string(event.state).unwrap_or_default();
    let creative = player.is_creative(&*host).unwrap_or(false);
    for (_, wand) in wands {
        let (mirror, enabled) = read(&wand);
        if !enabled || mirror.kind == Kind::Empty || distance(mirror.position, pos) > RANGE {
            continue;
        }
        let mut targets = vec![pos];
        for (at, _) in mirror.process(pos, &State::new("minecraft:air")) {
            if at == pos {
                continue;
            }
            let Some(here) = level.block_state(&*host, at).and_then(|s| host.block_state_string(s)) else { continue };
            if block_name(&here).ends_with(":air") {
                continue;
            }
            if !creative && block_name(&here) != block_name(&og) {
                continue;
            }
            targets.push(at);
            if creative {
                let _ = level.destroy_block(host, at, false, None, false);
                continue;
            }
            let tool = LivingRef::new(player.entity()).hand_item(&*host, Hand::Main);
            // `ItemStack.mineBlock`: a tool wears by one on a block that takes time to break.
            let speed = level
                .block_state(&*host, at)
                .and_then(|s| mod_api::backend_of(&*host).and_then(|b| b.block_state_destroy_speed(s)))
                .unwrap_or(0.0);
            let drops = level.destroy_block(host, at, true, tool.as_ref(), true).ok().flatten().unwrap_or_default();
            if speed != 0.0 && tool.is_some() {
                let _ = LivingRef::new(player.entity()).hurt_and_break(host, mod_api::EquipmentSlot::MainHand, 1);
            }
            // `Block.dropResources(state, level, pos, ...)` with the broken block's position.
            for stack in drops {
                let _ = level.spawn_item(host, f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.5, f64::from(pos[2]) + 0.5, stack, 10);
            }
        }
        effect(host, level, mirror.position, &targets);
    }
}

/// `SymmetryEffectPacket` / `SymmetryHandler.drawEffect`: a line of white dust from the mirror
/// to each block, an end rod spark at both ends.
fn effect(host: &mut dyn ServerHost, level: LevelRef, mirror: [f64; 3], targets: &[[i32; 3]]) {
    let from = mirror.map(|v| v.floor() as i32);
    let (Some(dust), Some(rod)) = (crate::fx::particle("minecraft:dust"), crate::fx::particle("minecraft:end_rod")) else {
        return;
    };
    let mut dust = ParticleOptions::simple(dust);
    dust.color = [1.0, 1.0, 1.0, 1.0];
    dust.scale = 1.0;
    let rod = ParticleOptions::simple(rod);
    for to in targets {
        let start = from.map(|v| f64::from(v) + 0.5);
        let end = to.map(|v| f64::from(v) + 0.5);
        let diff = [end[0] - start[0], end[1] - start[1], end[2] - start[2]];
        let len = (diff[0] * diff[0] + diff[1] * diff[1] + diff[2] * diff[2]).sqrt();
        if len < 1.0e-6 {
            continue;
        }
        let step = diff.map(|d| d / len * 0.8);
        let steps = (len / 0.8) as i32;
        for i in 3..steps - 1 {
            let at = [0, 1, 2].map(|k| start[k] + step[k] * f64::from(i));
            let _ = level.send_particles(host, &dust, None, at, [0.0; 3], 0.0, 1);
        }
        let near = [0, 1, 2].map(|k| start[k] + step[k] * 2.0);
        let far = [0, 1, 2].map(|k| start[k] + step[k] * f64::from(steps));
        let _ = level.send_particles(host, &rod, None, near, [0.0; 3], 0.0, 1);
        let _ = level.send_particles(host, &rod, None, far, [0.0; 3], 0.0, 1);
    }
}

// --- The screen's packet. ---

/// `ConfigureSymmetryWandPacket`: the hand and the mirror (as NBT).
#[derive(Debug, Clone, PayloadCodec)]
pub struct Configure {
    pub off_hand: VarInt,
    pub mirror: Vec<u8>,
}

static CONFIGURE: OnceLock<ToServer<Configure>> = OnceLock::new();

pub fn register(registrar: &mut dyn Registrar) {
    let item = registrar.item_key(WAND);
    registrar.item_part(item, WandItem);
    let mut payloads = registrar.payload_handlers();
    let mut view = payloads.registrar("1");
    let t = view.play_to_server_typed::<Configure>(PayloadId("create:configure_symmetry_wand".into()), |p, cx| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
        configure(host, player, &p);
        Ok(())
    });
    let _ = CONFIGURE.set(t);
}

pub fn send_configure(host: &mut dyn ClientHost, hand: Hand, mirror: &Mirror) {
    let Some(t) = CONFIGURE.get() else { return };
    let p = Configure {
        off_hand: VarInt(i32::from(hand == Hand::Off)),
        mirror: crate::nbt_file::write(&mirror.to_nbt()),
    };
    let _ = t.send(host, &p);
}

/// `ConfigureSymmetryWandPacket.handle`: the wand in that hand takes the mirror.
fn configure(host: &mut dyn ServerHost, player: PlayerRef, p: &Configure) {
    let hand = if p.off_hand.0 != 0 { Hand::Off } else { Hand::Main };
    let living = LivingRef::new(player.entity());
    let Some(stack) = living.hand_item(&*host, hand).filter(|s| is_wand(&*host, s)) else { return };
    let Ok(nbt) = crate::nbt_file::read(&p.mirror) else { return };
    let mirror = Mirror::from_nbt(&nbt);
    let (_, enabled) = read(&stack);
    let _ = living.set_hand_item(host, hand, Some(with(&stack, &mirror, enabled)));
}

// --- The client: the mirror in the world and its sparks. ---

/// The enabled mirrors of the local player's wands.
fn client_mirrors(host: &dyn ClientHost) -> Vec<Mirror> {
    let Some(player) = host.local_player() else { return Vec::new() };
    player
        .inventory(host)
        .unwrap_or_default()
        .into_iter()
        .filter(|s| is_wand(host, s))
        .map(|s| read(&s))
        .filter(|(m, on)| *on && m.kind != Kind::Empty)
        .map(|(m, _)| m)
        .collect()
}

static TICKS: Mutex<u32> = Mutex::new(0);

/// `SymmetryHandler.onClientTick`: every 10 ticks an end rod spark rises from each mirror.
pub fn client_tick(host: &mut dyn ClientHost) {
    screen::client_tick(host);
    let n = {
        let mut t = TICKS.lock().unwrap();
        *t = t.wrapping_add(1);
        *t
    };
    if n % 10 != 0 {
        return;
    }
    let Some(key) = crate::fx::particle("minecraft:end_rod") else { return };
    let options = ParticleOptions::simple(key);
    for m in client_mirrors(&*host) {
        let r = |k: u32| (((n.wrapping_mul(2_654_435_761).wrapping_add(k * 40_503)) >> 8) % 1000) as f64 / 1000.0;
        let at = [m.position[0] + 0.5 + (r(1) - 0.5) * 0.3, m.position[1] + 0.25, m.position[2] + 0.5 + (r(2) - 0.5) * 0.3];
        let _ = crate::fx::add(host, &options, at, [0.0, r(3) / 8.0, 0.0]);
    }
}

/// `SymmetryHandler.onRenderWorld`: the mirror's model bobbing over its block.
pub fn world_draw(host: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
    let mirrors = client_mirrors(host);
    if mirrors.is_empty() {
        return;
    }
    let models = &crate::features::shared().models;
    let time = host.level(host.dimension()).and_then(|l| l.game_time(host)).unwrap_or(0) as f64;
    let y_shift = ((time * 0.0625).sin() / 5.0) as f32;
    for m in mirrors {
        let Some(model) = m.kind.part().and_then(|p| models.get(p, Dir::North)) else { continue };
        let origin = m.position.map(f64::floor);
        let (s, c) = m.model_yaw().to_radians().sin_cos();
        // Translate (0, shift + 0.2, 0), then turn about y round the block's centre.
        let tx = 0.5 - (c * 0.5 + s * 0.5);
        let tz = 0.5 - (-s * 0.5 + c * 0.5);
        let transform = [c, 0.0, s, tx, 0.0, 1.0, 0.0, y_shift + 0.2, -s, 0.0, c, tz];
        let instance = ModelInstance::new(origin, transform, 0xFFFF_FFFF, LightCoords::FULL_BRIGHT, Overlay::NONE);
        let _ = event.draw.draw_model_instances(model, &[instance]);
    }
}
