//! The logistics network, stock links and the redstone requester (package L3 of the Create-95
//! plan).
//!
//! - [`logistics`]: networks (`GlobalLogisticsManager`, saved), the links present now, network
//!   summaries, orders sent to packagers (`LogisticsManager`), promises (`RequestPromiseQueue`).
//! - [`link`]: the stock link block and block entity.
//! - [`link_item`]: the linked block items (tuning to a network).
//! - [`requester`]: the redstone requester; [`screen`]: its screen.
//! - [`order`]: `PackageOrderWithCrafts` and `AutoRequestData`.
//!
//! # API for L4 (stock ticker) and L5 (factory gauge)
//!
//! - [`summary`]`(host, id, accurate)`: what network `id` holds (`getSummaryOfNetwork`).
//! - [`request`]`(host, id, order, address, kind)`: sends an order (`broadcastPackageRequest`).
//! - [`promises`]`(host, id, f)`: the network's promise queue (`getQueuedPromises`).
//! - [`logistics::may_interact`], [`logistics::may_administrate`], [`logistics::set_locked`],
//!   [`logistics::is_locked`], [`logistics::unloaded_link_count`]: ownership and the lock.
//! - [`link_item::LinkItem`]: attach it to the stock ticker's item for tuning;
//!   [`link_item::network_of_stack`], [`link_item::tune_stack`].
//! - [`requester::program`]: `programRequester` (a requester item set up from the ticker).
//! - Network ids are `u128` UUIDs, saved as Create does (`Freq`, an int array of four):
//!   [`logistics::uuid_of`], [`logistics::uuid_tag`].

pub mod link;
pub mod link_item;
pub mod logistics;
pub mod order;
pub mod requester;
pub mod screen;

use std::sync::OnceLock;

use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockEntityTicksEvent, BlockEntityUpdateTagEvent, BlockPart, BlockState,
    ClientHost, Compound, Flow, Host, InteractionResult, LevelHost, LevelRef, ParticleKey, ParticleOptions, Registrar,
    RegistrationContext, ServerHost, Tag, UsePhase,
};

use crate::features::Feature;
use crate::kinetics::geometry::Dir;
pub use logistics::{NetworkSummary, PromiseQueue, RequestType};
pub use order::Order;

pub struct Network;

pub static FEATURE: Network = Network;

static WIFI: OnceLock<ParticleKey> = OnceLock::new();

/// Create's `WiFiParticle`.
pub fn wifi_particle() -> Option<ParticleOptions> {
    WIFI.get().copied().map(ParticleOptions::simple)
}

fn game_time(host: &dyn Host) -> i64 {
    host.level("minecraft:overworld").and_then(|l| l.game_time(host)).unwrap_or(0)
}

/// `LogisticsManager.getSummaryOfNetwork(id, accurate)`.
pub fn summary(host: &mut dyn ServerHost, id: u128, accurate: bool) -> NetworkSummary {
    let now = game_time(&*host);
    logistics::summary(host, id, accurate, now)
}

/// `LogisticsManager.broadcastPackageRequest(id, kind, order, null, address)`: false when the
/// order is empty or a packager it needs is too busy for `kind`.
pub fn request(host: &mut dyn ServerHost, id: u128, order: &Order, address: &str, kind: RequestType) -> bool {
    let now = game_time(&*host);
    logistics::broadcast(host, id, kind, order, address, now)
}

/// `GlobalLogisticsManager.getQueuedPromises(id)`: runs `f` on the network's promises (None for
/// an unknown network). Changes are saved.
pub fn promises<R>(host: &dyn ServerHost, id: u128, f: impl FnOnce(&mut PromiseQueue) -> R) -> Option<R> {
    logistics::with_promises(host, id, f)
}

// --- The stock link. ---

struct LinkEntity;

#[mod_api::horizon_part]
impl BlockPart for LinkEntity {
    fn neighbor_changed(&self, _level: &mut dyn mod_api::LevelTicksHost, event: &mut mod_api::NeighborChangedEvent) {
        link::CHANGED
            .lock()
            .unwrap()
            .push((event.dimension.key().id().to_owned(), [event.pos.x, event.pos.y, event.pos.z]));
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for LinkEntity {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let dim = host.dimension().to_owned();
        let now = game_time(&*host);
        if now % 20 == 0 {
            CHECK.lock().unwrap().push((dim.clone(), event.pos));
        }
        if !link::tick(&dim, event.pos, &mut event.entity.nbt, now) {
            *event.reply = mod_api::BlockEntityTickReply::Unchanged;
        }
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let mut tag = Compound::new();
        for k in [link::FREQ, link::POWER, link::PULSE] {
            if let Some(v) = event.entity.nbt.get(&k.into()) {
                tag.insert(k.into(), v.clone());
            }
        }
        Some(tag)
    }

    /// `destroy` → `linkRemoved`.
    fn pre_remove_side_effects(&self, _level: &mut dyn mod_api::LevelRandomHost, event: &mut mod_api::PreRemoveSideEffectsEvent<'_>) {
        if let Some(id) = logistics::uuid_of(event.entity.nbt.get(&link::FREQ.into())) {
            link::REMOVED.lock().unwrap().push(([event.pos.x, event.pos.y, event.pos.z], id, 0));
        }
    }
}

/// Links that look again whether their packager knows it is linked (the packager's
/// `lazyTick` → `recheckIfLinksPresent`).
static CHECK: std::sync::Mutex<Vec<(String, [i32; 3])>> = std::sync::Mutex::new(Vec::new());

// --- The redstone requester. ---

struct RequesterEntity;

#[mod_api::horizon_part]
impl BlockPart for RequesterEntity {
    fn neighbor_changed(&self, _level: &mut dyn mod_api::LevelTicksHost, event: &mut mod_api::NeighborChangedEvent) {
        requester::CHANGED
            .lock()
            .unwrap()
            .push((event.dimension.key().id().to_owned(), [event.pos.x, event.pos.y, event.pos.z]));
    }

    fn should_check_weak_power(&self, _level: &dyn LevelHost, event: &mut mod_api::ShouldCheckWeakPowerEvent) {
        event.check = false;
    }

    fn has_analog_output(&self, _level: &dyn LevelHost, event: &mut mod_api::HasAnalogOutputEvent) {
        event.output = true;
    }

    fn analog_output(&self, _level: &dyn LevelHost, event: &mut mod_api::AnalogOutputEvent) {
        event.output = requester::output(event.dimension.key().id(), [event.pos.x, event.pos.y, event.pos.z]);
    }

    /// `useWithoutItem` → `use`: not sneaking, the screen opens (if the network allows).
    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut mod_api::UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        if crate::wrench::sneaking(&*host, click.player_entity_id) {
            return None;
        }
        let level = host.level(click.dimension.key().id())?;
        let player = host.player(click.player)?;
        if let Some(freq) = link::freq_at(&*host, level, click.pos)
            && !logistics::may_interact(&*host, freq, click.player)
        {
            let text = crate::ui::colored(crate::ui::lang("logistically_linked.protected"), 0xFF5555, false);
            let _ = player.action_bar(host, text);
            return Some(InteractionResult::Success);
        }
        screen::open_for(host, player, click.pos);
        Some(InteractionResult::Success)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for RequesterEntity {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    /// Keeps a network (a requester set by command has none) and the comparator output.
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let dim = host.dimension().to_owned();
        let nbt = &mut event.entity.nbt;
        let success = matches!(nbt.get(&requester::SUCCESS.into()), Some(Tag::Byte(b)) if *b != 0);
        requester::note_output(&dim, event.pos, &requester::Requester { success, ..Default::default() });
        if logistics::uuid_of(nbt.get(&link::FREQ.into())).is_none() {
            let now = game_time(&*host) as u64;
            let id = logistics::random_uuid(now ^ ((event.pos[0] as u64) << 32) ^ event.pos[2] as u64);
            nbt.insert(link::FREQ.into(), logistics::uuid_tag(id));
            return;
        }
        *event.reply = mod_api::BlockEntityTickReply::Unchanged;
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let mut tag = Compound::new();
        for k in requester::SYNCED {
            if let Some(v) = event.entity.nbt.get(&(*k).into()) {
                tag.insert((*k).into(), v.clone());
            }
        }
        Some(tag)
    }
}

impl Feature for Network {
    fn name(&self) -> &'static str {
        "packages::network"
    }

    fn register(&self, registrar: &mut dyn Registrar, _context: &RegistrationContext) {
        let links = registrar.block_entity_type("packager_link").blocks(&["stock_link"]).build();
        let attached = registrar.block_entity_part(&links, LinkEntity);
        debug_assert!(attached.is_ok(), "the stock link part attaches once: {attached:?}");
        let requesters = registrar.block_entity_type("redstone_requester").blocks(&["redstone_requester"]).build();
        let attached = registrar.block_entity_part(&requesters, RequesterEntity);
        debug_assert!(attached.is_ok(), "the requester part attaches once: {attached:?}");
        for item in [link::STOCK_LINK, requester::REQUESTER] {
            let key = registrar.item_key(item);
            registrar.item_part(key, link_item::LinkItem);
        }
        screen::register(registrar);
        let _ = WIFI.set(registrar.particle_key("create:wifi"));
    }

    fn component_types(&self, types: &mut Vec<String>) {
        types.push(order::AUTO_REQUEST_DATA.to_owned());
    }

    fn level_tick(&self, host: &mut dyn ServerHost, level: LevelRef) {
        let now = level.game_time(&*host).unwrap_or(0);
        link::level_tick(host, level, now);
        requester::level_tick(host, level, now);
        let dim = level.dimension_id().to_owned();
        let checks: Vec<[i32; 3]> = {
            let mut q = CHECK.lock().unwrap();
            let (mine, rest): (Vec<_>, Vec<_>) = q.drain(..).partition(|(d, _)| *d == dim);
            *q = rest;
            mine.into_iter().map(|(_, p)| p).collect()
        };
        for pos in checks {
            if let Some(c) = link::connected(&*host, level, pos) {
                let n = c.opposite().normal();
                link::recheck_packager(host, level, [pos[0] + n[0], pos[1] + n[1], pos[2] + n[2]]);
            }
        }
        if dim == "minecraft:overworld" {
            logistics::tick_promises(&*host);
        }
    }

    fn state_for_placement(&self, level: &dyn LevelHost, event: &mod_api::StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        let id = level.state_block(event.state)?;
        let ctx = event.context;
        match id {
            // `FaceAttachedHorizontalDirectionalBlock.getStateForPlacement` (it survives
            // anywhere, so the first looking direction: the clicked face's opposite), then
            // `PackagerLinkBlock`: on a ceiling it faces the other way.
            link::STOCK_LINK => {
                let horizontal = crate::placement::horizontal_looking(ctx.yaw);
                let first = if ctx.replace_clicked {
                    Dir::nearest_looking(ctx.yaw, ctx.pitch)
                } else {
                    face_dir(ctx.face).opposite()
                };
                let (face, mut facing) = crate::redstone::logic::lever::placement(first, horizontal);
                if face == "ceiling" {
                    facing = facing.opposite();
                }
                let s = level.state_with_property(event.state, "face", face)?;
                let s = level.state_with_property(s, "facing", facing.name())?;
                crate::placement::with_water(level, event, Some(Some(s)))
            }
            // `RedstoneRequesterBlock.getStateForPlacement`: along the player's horizontal look
            // (`POWERED` is set right after: the placement hook can't read signals).
            requester::REQUESTER => {
                let axis = crate::placement::horizontal_looking(ctx.yaw).axis();
                let s = level.state_with_property(event.state, "axis", axis.name())?;
                Some(Some(s))
            }
            _ => None,
        }
    }

    fn client_use(&self, host: &dyn ClientHost, event: &mod_api::UseItemOnBlockEvent<'_>) -> Option<InteractionResult> {
        if event.phase != UsePhase::Block {
            return None;
        }
        let click = event.click;
        let level = host.level(click.dimension.key().id())?;
        let id = level.block(host, click.pos)?.id(host);
        if id == requester::REQUESTER && !crate::wrench::sneaking(host, click.player_entity_id) {
            return Some(InteractionResult::Success);
        }
        None
    }

    fn client_tick(&self, host: &mut dyn ClientHost) {
        screen::client_tick(host);
    }

    fn screen_render(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
        screen::render(host, event);
    }

    fn screen_mouse_pressed(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        if host.mod_screen() != Some("create") || !screen::is_open() {
            return Flow::Continue;
        }
        screen::mouse_pressed(host, event)
    }

    fn screen_mouse_released(&self, host: &dyn ClientHost, _event: &mut mod_api::ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
        screen::mouse_released(host);
        Flow::Continue
    }

    fn screen_mouse_scrolled(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenMouseScrolledPreEvent<'_>) -> Flow {
        if host.mod_screen() != Some("create") || !screen::is_open() {
            return Flow::Continue;
        }
        screen::scrolled(host, event)
    }

    fn screen_key_pressed(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> Flow {
        if host.mod_screen() != Some("create") || !screen::is_open() {
            return Flow::Continue;
        }
        screen::key_pressed(host, event)
    }

    fn screen_char_typed(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> Flow {
        if host.mod_screen() != Some("create") || !screen::is_open() {
            return Flow::Continue;
        }
        screen::char_typed(host, event)
    }
}

fn face_dir(d: mod_api::Direction) -> Dir {
    match d {
        mod_api::Direction::Down => Dir::Down,
        mod_api::Direction::Up => Dir::Up,
        mod_api::Direction::North => Dir::North,
        mod_api::Direction::South => Dir::South,
        mod_api::Direction::West => Dir::West,
        mod_api::Direction::East => Dir::East,
    }
}
