//! Display links and display boards. Package R3 of the Create-95 plan.
//!
//! - [`link`]: the display link (`DisplayLinkBlock`, `DisplayLinkBlockEntity`,
//!   `ClickToLinkBlockItem`): it reads the block behind it with a [`sources::Source`] and writes
//!   the text to the [`targets::Target`] it was linked to.
//! - [`board`] and [`board_draw`]: the flap display board (`FlapDisplayBlock`,
//!   `FlapDisplayBlockEntity`, `FlapDisplayRenderer`): boards in a rectangle join into one screen
//!   whose flaps flip to new text while turned.
//! - [`screen`]: the link's settings screen.
//! - [`train`]: what train sources read; package T7 feeds it (see that module).
//!
//! Other packages tell links when their block changed with [`notify_gatherers`] and
//! [`item_received`].

pub mod board;
pub mod board_draw;
pub mod link;
pub mod scores;
pub mod screen;
pub mod sources;
pub mod targets;
pub mod train;

use std::sync::Mutex;

use mod_api::{
    BlockEntityPart, BlockEntityTicksEvent, BlockEntityUpdateTagEvent, BlockPart, BlockState, ClientHost, Compound, Flow,
    Host, HostSide, InteractionResult, LevelHost, LevelRef, PayloadId, Registrar, RegistrationContext, ServerHost,
    SoundSource, Text, UsePhase,
};

use crate::features::{Feature, KineticBlock};
use crate::kinetics::geometry::Dir;

pub use train::{observed_train, train_status};

/// `DisplayLinkBlock.notifyGatherers`: the links reading the block at `pos` refresh.
pub fn notify_gatherers(dim: &str, pos: [i32; 3]) {
    link::queue_notify(dim, pos);
}

/// `DisplayLinkBlockEntity.updateGatheredData` for the link at `pos`, on the next level tick (a
/// factory gauge wired to it changed: `FactoryPanelSupportBehaviour.notifyLink`).
pub fn refresh_link(dim: &str, pos: [i32; 3]) {
    link::queue_update(dim, pos);
}

/// `ItemThroughputDisplaySource.itemReceived` (from a brass tunnel's `onItemTransferred`): the
/// links reading the block at `pos` count `amount` items.
pub fn item_received(_host: &dyn Host, level: LevelRef, pos: [i32; 3], amount: i32) {
    link::queue_received(level.dimension_id(), pos, amount);
}

fn dir_of(d: mod_api::Direction) -> Dir {
    Dir::from_offset(crate::fluids::dir_vec(d)).unwrap_or(Dir::Up)
}

/// The stack's `minecraft:custom_name`.
fn custom_name(host: &dyn Host, stack: &mod_api::ItemStack) -> Option<Text> {
    let nbt = stack.to_nbt(host)?;
    let Some(mod_api::Tag::Compound(comps)) = nbt.get(&"components".into()) else { return None };
    host.text_from_nbt(comps.get(&"minecraft:custom_name".into())?).ok().flatten()
}

fn id_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> String {
    level.block(host, pos).map(|b| b.id(host)).unwrap_or_default()
}

// --- The link block. ---

struct LinkBlock;

#[mod_api::horizon_part]
impl BlockPart for LinkBlock {
    fn neighbor_changed(&self, _level: &mut dyn mod_api::LevelTicksHost, event: &mut mod_api::NeighborChangedEvent) {
        let p = event.pos;
        link::queue_check(event.dimension.key().id(), [p.x, p.y, p.z]);
    }

    fn on_block_state_change(&self, level: mod_api::LevelSide, event: &mut mod_api::OnBlockStateChangeEvent) {
        let mod_api::LevelSide::Server(level) = level else { return };
        if event.predicted || level.state_block(event.new) != Some(link::BLOCK) {
            return;
        }
        let p = event.pos;
        link::queue_check(event.dimension.key().id(), [p.x, p.y, p.z]);
    }
}

struct LinkEntity;

#[mod_api::horizon_part]
impl BlockPart for LinkEntity {}

#[mod_api::horizon_part]
impl BlockEntityPart for LinkEntity {
    /// `FactoryPanelSupportBehaviour.destroy`: the gauges wired to it forget it.
    fn pre_remove_side_effects(&self, _level: &mut dyn mod_api::LevelRandomHost, event: &mut mod_api::PreRemoveSideEffectsEvent<'_>) {
        let p = event.pos;
        crate::packages::gauge::support::link_removed([p.x, p.y, p.z], &event.entity.nbt);
    }

    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut mod_api::BlockEntityTickEvent<'_>) {
        link::tick(host, event);
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let mut tag = Compound::new();
        for key in [link::TARGET_OFFSET, link::TARGET_LINE, link::SOURCE, link::TARGET_TYPE, link::PULSE, crate::packages::gauge::support::LINKED_GAUGES] {
            if let Some(v) = event.entity.nbt.get(&key.into()) {
                tag.insert(key.into(), v.clone());
            }
        }
        Some(tag)
    }
}

// --- The board block. ---

/// Boards placed (`onPlace`'s scheduled tick) and removed (`onRemove`, with the old facing).
static BOARD_EVENTS: Mutex<Vec<(String, [i32; 3], Option<Dir>)>> = Mutex::new(Vec::new());

struct BoardBlock;

#[mod_api::horizon_part]
impl BlockPart for BoardBlock {
    fn update_shape(&self, level: &mut dyn mod_api::LevelTicksHost, event: &mut mod_api::UpdateShapeEvent) -> Option<BlockState> {
        let view: &dyn LevelHost = &*level;
        let new = board::update_shape(&view, event.state, dir_of(event.direction), event.neighbour);
        (new != event.state).then_some(new)
    }

    fn on_block_state_change(&self, level: mod_api::LevelSide, event: &mut mod_api::OnBlockStateChangeEvent) {
        let mod_api::LevelSide::Server(level) = level else { return };
        if event.predicted {
            return;
        }
        let was = level.state_block(event.old) == Some(board::BLOCK);
        let is = level.state_block(event.new) == Some(board::BLOCK);
        let dim = event.dimension.key().id().to_owned();
        let p = [event.pos.x, event.pos.y, event.pos.z];
        if was && !is {
            let facing = level.state_property(event.old, "facing").and_then(Dir::parse);
            BOARD_EVENTS.lock().unwrap().push((dim, p, facing));
        } else if is && !was {
            BOARD_EVENTS.lock().unwrap().push((dim, p, None));
        }
    }
}

fn board_events(host: &mut dyn ServerHost, level: LevelRef) {
    let dim = level.dimension_id().to_owned();
    let mine: Vec<_> = {
        let mut q = BOARD_EVENTS.lock().unwrap();
        let (mine, rest): (Vec<_>, Vec<_>) = q.drain(..).partition(|e| e.0 == dim);
        *q = rest;
        mine
    };
    for (_, pos, removed) in mine.into_iter().take(256) {
        match removed {
            Some(facing) => board::removed(host, level, pos, facing),
            None => board::placed_tick(host, level, pos),
        }
    }
}

/// `FlapDisplayBlock.getStateForPlacement`: the facing of the board it was placed against
/// (unless sneaking), joined to its column.
fn board_placement(level: &dyn LevelHost, event: &mod_api::StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
    if level.state_block(event.state) != Some(board::BLOCK) {
        return None;
    }
    let ctx = event.context;
    let pos = [ctx.pos.x, ctx.pos.y, ctx.pos.z];
    let face = crate::fluids::dir_vec(ctx.face);
    let on = [pos[0] - face[0], pos[1] - face[1], pos[2] - face[2]];
    let other = level.block_state(on).filter(|s| level.state_block(*s) == Some(board::BLOCK));
    let state = match other.and_then(|o| level.state_property(o, "facing")) {
        Some(f) if !ctx.sneaking => level.state_with_property(event.state, "facing", f)?,
        _ => {
            let rule = crate::placement::Rule::Generic(crate::placement::declared("display_board")?);
            crate::placement::place(level, event, rule)??
        }
    };
    Some(Some(board::update_column(&level, pos, state)))
}

/// `FlapDisplayBlock.useItemOn` (without the placement helper): an empty hand clears a line, glow
/// ink lights it, a named name tag or a clipboard writes it, a dye colours it.
fn board_use(host: HostSide, event: &mut mod_api::UseItemOnBlockEvent<'_>) -> Flow {
    if event.phase != UsePhase::Block {
        return Flow::Continue;
    }
    let click = event.click;
    let h: &dyn Host = match &host {
        HostSide::Server(h) => &**h,
        HostSide::Client(h) => &**h,
    };
    let Some(level) = h.level(click.dimension.key().id()) else { return Flow::Continue };
    if id_at(h, level, click.pos) != board::BLOCK || crate::wrench::sneaking(h, click.player_entity_id) {
        return Flow::Continue;
    }
    let Some(controller) = board::controller(h, level, click.pos) else { return Flow::Continue };
    let Some(data) = h.block_entity(level, controller).and_then(|e| e.data(h)) else { return Flow::Continue };
    let running = board::running(&data);
    let y_size = crate::kinetics::world::get_i32(&data, board::Y_SIZE).max(1);
    let y = click.hit.point[1] - f64::from(click.hit.face[1]) * 0.125;
    let line = board::line_index_at(controller[1], y, y_size);
    let stack = click.stack.filter(|s| s.count() > 0);
    let item = stack.map(|s| s.item().id(h)).unwrap_or_default();
    enum Act {
        Clear,
        Glow,
        Write { name: Option<Text>, clipboard: bool, dye: Option<&'static str> },
    }
    let act = if stack.is_none() {
        if !running {
            return Flow::Continue;
        }
        Act::Clear
    } else if item == "minecraft:glow_ink_sac" {
        Act::Glow
    } else {
        let name = stack.filter(|_| item == "minecraft:name_tag").and_then(|s| custom_name(h, s));
        let clipboard = item == crate::equipment::storage::clipboard::ID;
        let display = name.is_some() || clipboard;
        let dye = item
            .strip_prefix("minecraft:")
            .and_then(|p| p.strip_suffix("_dye"))
            .and_then(|c| crate::redstone::logic::nixie::COLOURS.iter().map(|e| e.0).find(|&n| n == c));
        if !display && dye.is_none() {
            return Flow::Continue;
        }
        if dye.is_none() && !running {
            return Flow::Continue;
        }
        Act::Write { name, clipboard, dye }
    };
    if let HostSide::Server(host) = host {
        let lines: Vec<Option<Text>> = match &act {
            Act::Write { clipboard: true, .. } => {
                let (content, _) = crate::equipment::storage::clipboard::Content::of_stack(&*host, stack.unwrap());
                let page = content.previously_opened_page.max(0) as usize;
                content
                    .pages
                    .get(page)
                    .map(|entries| entries.iter().flat_map(|e| e.text.split('\n').map(|s| Some(Text::literal(s)))).collect::<Vec<_>>())
                    .unwrap_or_default()
            }
            _ => Vec::new(),
        };
        let sound = match &act {
            Act::Glow => Some("minecraft:item.ink_sac.use"),
            Act::Write { dye: Some(_), clipboard: false, .. } => Some("minecraft:item.dye.use"),
            _ => None,
        };
        if let Some(id) = sound {
            let at = [click.pos[0] as f64 + 0.5, click.pos[1] as f64 + 0.5, click.pos[2] as f64 + 0.5];
            level.play_sound(host, id, at, SoundSource::Blocks, 1.0, 1.0);
        }
        board::with_controller(host, level, controller, |host, nbt| {
            let mut screen = board::Screen::read(nbt);
            let n = screen.lines.len();
            match &act {
                Act::Clear => board::apply_text_manually(&*host, &mut screen, line, None),
                Act::Glow => {
                    if line < n {
                        screen.glowing[line] = true;
                    }
                }
                Act::Write { clipboard: true, .. } => {
                    for (i, t) in lines.iter().enumerate() {
                        board::apply_text_manually(&*host, &mut screen, line + i, t.as_ref());
                    }
                }
                Act::Write { name, dye, .. } => {
                    if let Some(t) = name {
                        board::apply_text_manually(&*host, &mut screen, line, Some(t));
                    }
                    if let Some(c) = dye
                        && line < n
                    {
                        screen.dye[line] = (*c != "white").then(|| (*c).to_owned());
                    }
                }
            }
            screen.write(nbt);
        });
    }
    *event.cancellation_result = InteractionResult::Success;
    Flow::Cancel
}

/// `DisplayLinkBlock.useWithoutItem`: the settings screen opens on the client (not when sneaking
/// or holding a wrench).
fn link_use(host: HostSide, event: &mut mod_api::UseItemOnBlockEvent<'_>) -> Flow {
    if event.phase != UsePhase::Block {
        return Flow::Continue;
    }
    let click = event.click;
    let h: &dyn Host = match &host {
        HostSide::Server(h) => &**h,
        HostSide::Client(h) => &**h,
    };
    let Some(level) = h.level(click.dimension.key().id()) else { return Flow::Continue };
    if id_at(h, level, click.pos) != link::BLOCK || crate::wrench::sneaking(h, click.player_entity_id) {
        return Flow::Continue;
    }
    if click.stack.is_some_and(|s| s.count() > 0 && s.item().id(h) == "create:wrench") {
        return Flow::Continue;
    }
    if let HostSide::Client(host) = &host
        && click.hand == mod_api::Hand::Main
    {
        screen::request_open(&**host, click.dimension.key().id(), click.pos);
    }
    *event.cancellation_result = InteractionResult::Success;
    Flow::Cancel
}

// --- The feature. ---

pub struct Display;

pub static FEATURE: Display = Display;

static KINETIC: [KineticBlock; 1] = [KineticBlock {
    path: "display_board",
    describe: board::describe,
    ticks: true,
    tick: Some(board::tick),
    sync: &board::SYNC,
    draw: Some(board_draw::draw),
}];

impl Feature for Display {
    fn name(&self) -> &'static str {
        "redstone::display"
    }

    fn register(&self, registrar: &mut dyn Registrar, _context: &RegistrationContext) {
        let key = registrar.block_key(link::BLOCK);
        registrar.block_part(key, LinkBlock);
        let ty = registrar.block_entity_type("display_link").blocks(&["display_link"]).build();
        let attached = registrar.block_entity_part(&ty, LinkEntity);
        debug_assert!(attached.is_ok(), "display_link: {attached:?}");
        let key = registrar.block_key(board::BLOCK);
        registrar.block_part(key, BoardBlock);
        let mut payloads = registrar.payload_handlers();
        let mut view = payloads.registrar("1");
        let token = view.play_to_server_typed::<screen::Configure>(PayloadId("create:configure_data_gatherer".into()), |p, cx| {
            let player = cx.player().map_err(|e| format!("{e:?}"))?;
            let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
            let config = screen::decode(&p.config);
            link::configure(host, player, &p.dimension, [p.x.0, p.y.0, p.z.0], config, p.line.0);
            Ok(())
        });
        let _ = screen::SEND.set(token);
    }

    fn component_types(&self, types: &mut Vec<String>) {
        types.push(link::LINK_DATA.to_owned());
    }

    fn kinetic(&self) -> &'static [KineticBlock] {
        &KINETIC
    }

    fn level_tick(&self, host: &mut dyn ServerHost, level: LevelRef) {
        board_events(host, level);
        link::level_tick(host, level);
    }

    fn client_tick(&self, host: &mut dyn ClientHost) {
        screen::client_tick(host);
        board_draw::client_tick(host);
    }

    fn right_click_block(&self, host: HostSide, event: &mut mod_api::RightClickBlockEvent<'_>) -> Flow {
        link::right_click_block(host, event)
    }

    fn use_item_on_block(&self, host: HostSide, event: &mut mod_api::UseItemOnBlockEvent<'_>) -> Flow {
        match event.phase {
            UsePhase::ItemAfterBlock => link::use_item_on_block(host, event),
            UsePhase::Block => {
                let h: &dyn Host = match &host {
                    HostSide::Server(h) => &**h,
                    HostSide::Client(h) => &**h,
                };
                let Some(level) = h.level(event.click.dimension.key().id()) else { return Flow::Continue };
                match id_at(h, level, event.click.pos).as_str() {
                    board::BLOCK => board_use(host, event),
                    link::BLOCK => link_use(host, event),
                    _ => Flow::Continue,
                }
            }
            _ => Flow::Continue,
        }
    }

    fn client_use(&self, host: &dyn ClientHost, event: &mod_api::UseItemOnBlockEvent<'_>) -> Option<InteractionResult> {
        link::client_use(host, event)
    }

    fn state_for_placement(&self, level: &dyn LevelHost, event: &mod_api::StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        board_placement(level, event)
    }

    fn screen_render(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
        screen::render(host, event);
    }

    fn screen_mouse_pressed(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        if !screen::is_open() {
            return Flow::Continue;
        }
        screen::mouse_pressed(host, event)
    }

    fn screen_mouse_scrolled(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenMouseScrolledPreEvent<'_>) -> Flow {
        if !screen::is_open() {
            return Flow::Continue;
        }
        screen::mouse_scrolled(host, event)
    }

    fn screen_key_pressed(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> Flow {
        if !screen::is_open() {
            return Flow::Continue;
        }
        screen::key_pressed(host, event)
    }

    fn screen_char_typed(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> Flow {
        if !screen::is_open() {
            return Flow::Continue;
        }
        screen::char_typed(host, event)
    }
}
