//! Using value boxes (`ValueSettingsInputHandler`, `ValueSettingsClient`,
//! `ValueSettingsScreen`, `ValueSettingsPacket`).
//!
//! A click on a value box (not sneaking) is taken from the block on both sides. A filter slot
//! that takes no amount sets its filter on the server at once (`onShortInteract`: the held item
//! becomes the filter, a filter item is moved into it, an empty hand clears it). Any other box
//! is played on the client: let go of use within 6 ticks and it is a short click (sent as the
//! packet, which sets a filter); hold it and the value board opens. Moving the mouse along the
//! board picks a row and a value; letting go of use sends them, and the server sets them
//! (`setValueSettings`).

use std::sync::{Mutex, OnceLock};

use mod_api::{
    ClientHost, Compound, Flow, Hand, Host, HostSide, InteractionResult, ItemStack, LevelRef,
    LivingRef, PayloadCodec, PayloadId, PlayerRef, Registrar, ServerHost, Tag, Text, ToServer,
    VarInt,
};

use super::value_box::{self, Found, Kind};
use crate::kinetics::geometry::Dir;
use crate::kinetics::world as kw;

/// What the client sends: a short click or the board's choice (`ValueSettingsPacket`).
#[derive(Debug, Clone, PayloadCodec)]
pub struct Packet {
    pub x: VarInt,
    pub y: VarInt,
    pub z: VarInt,
    pub behaviour: VarInt,
    pub row: VarInt,
    pub value: VarInt,
    /// A short click (`interactHand` set): the held item goes into the filter.
    pub short: bool,
    pub off_hand: bool,
    pub side: VarInt,
}

static SEND: OnceLock<ToServer<Packet>> = OnceLock::new();

/// Blocks whose block entity data changed and that clients should hear about, by dimension.
static CHANGED: Mutex<Vec<(String, [i32; 3], bool)>> = Mutex::new(Vec::new());

/// Blocks a setting changed (and whether their kinetic network did), for the mod to sync.
pub fn take_changed() -> Vec<(String, [i32; 3], bool)> {
    std::mem::take(&mut *CHANGED.lock().unwrap())
}

pub fn register(registrar: &mut dyn Registrar) {
    let mut payloads = registrar.payload_handlers();
    let mut view = payloads.registrar("1");
    let token = view.play_to_server_typed::<Packet>(
        PayloadId("create:value_settings".into()),
        |packet, cx| {
            let player = cx.player().map_err(|e| format!("{e:?}"))?;
            let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
            receive(host, player, &packet);
            Ok(())
        },
    );
    let _ = SEND.set(token);
}

fn dir(i: i32) -> Dir {
    [Dir::Down, Dir::Up, Dir::North, Dir::South, Dir::West, Dir::East][i.clamp(0, 5) as usize]
}

/// `ValueSettingsPacket.applySettings` on the server.
fn receive(host: &mut dyn ServerHost, player: PlayerRef, packet: &Packet) {
    let Some(level) = player.level(&*host) else {
        return;
    };
    let pos = [packet.x.0, packet.y.0, packet.z.0];
    // `BlockEntityConfigurationPacket`: within 20 blocks.
    if let Some(at) = player.entity().position(&*host) {
        let d: f64 = (0..3)
            .map(|i| (at[i] - (f64::from(pos[i]) + 0.5)).powi(2))
            .sum();
        if d > 20.0 * 20.0 {
            return;
        }
    }
    let Some(id) = level.block(&*host, pos).map(|b| b.id(&*host)) else {
        return;
    };
    let Some(&kind) = value_box::kinds(&id).get(packet.behaviour.0 as usize) else {
        return;
    };
    let found = Found {
        index: packet.behaviour.0 as u8,
        kind,
        side: dir(packet.side.0),
        settings: true,
    };
    if packet.short {
        let hand = if packet.off_hand { Hand::Off } else { Hand::Main };
        short_interact(host, level, pos, found, player, hand);
    } else {
        set_value(host, level, pos, found, packet.row.0, packet.value.0);
    }
}

/// `ValueSettingsInputHandler.canInteract`: not sneaking, not a spectator, may build.
pub fn can_interact(host: &dyn Host, player_entity: i32, player: Option<PlayerRef>) -> bool {
    if crate::wrench::sneaking(host, player_entity) {
        return false;
    }
    if let Some(p) = player
        && (p.is_spectator(host) == Some(true) || p.may_build(host) == Some(false))
    {
        return false;
    }
    true
}

/// `RightClickBlock` on either side: a click on a value box is the box's.
pub fn right_click(host: HostSide, event: &mut mod_api::RightClickBlockEvent<'_>) -> Flow {
    let click = event.click;
    let Some(face) = Dir::from_offset(click.hit.face) else {
        return Flow::Continue;
    };
    match host {
        HostSide::Server(host) => {
            let Some(level) = host.level(click.dimension.key().id()) else {
                return Flow::Continue;
            };
            let Some(id) = level.block(&*host, click.pos).map(|b| b.id(&*host)) else {
                return Flow::Continue;
            };
            if !value_box::has_boxes(&id) {
                return Flow::Continue;
            }
            let player = host.player(click.player);
            if !can_interact(&*host, click.player_entity_id, player)
                || holds_clipboard(&*host, click)
                || !crate::packages::shop::may_use_price_tag(&*host, level, click.pos, click.player)
            {
                return Flow::Continue;
            }
            let nbt = host.block_entity(level, click.pos).and_then(|e| e.data(&*host));
            let Some(found) =
                value_box::find(
                    &*host,
                    level,
                    click.pos,
                    face,
                    click.hit.point,
                    nbt.as_ref(),
                    holds_wrench(&*host, click),
                )
            else {
                return Flow::Continue;
            };
            *event.cancellation_result = InteractionResult::Success;
            if !found.settings
                && let Some(player) = player
            {
                short_interact(host, level, click.pos, found, player, click.hand);
            }
            Flow::Cancel
        }
        HostSide::Client(host) => {
            let Some(level) = host.level(click.dimension.key().id()) else {
                return Flow::Continue;
            };
            let mut state = CLIENT.lock().unwrap();
            // `cancelIfWarmupAlreadyStarted`: the held use repeating.
            if state.held.as_ref().is_some_and(|h| h.pos == click.pos) {
                *event.cancellation_result = InteractionResult::Fail;
                return Flow::Cancel;
            }
            let Some(id) = level.block(&*host, click.pos).map(|b| b.id(&*host)) else {
                return Flow::Continue;
            };
            if !value_box::has_boxes(&id)
                || !can_interact(&*host, click.player_entity_id, None)
                || holds_clipboard(&*host, click)
                || host.local_player().is_some_and(|p| !crate::packages::shop::may_use_price_tag(&*host, level, click.pos, p.uuid()))
            {
                return Flow::Continue;
            }
            let nbt = host.block_entity(level, click.pos).and_then(|e| e.data(&*host));
            let Some(found) =
                value_box::find(
                    &*host,
                    level,
                    click.pos,
                    face,
                    click.hit.point,
                    nbt.as_ref(),
                    holds_wrench(&*host, click),
                )
            else {
                return Flow::Continue;
            };
            *event.cancellation_result = InteractionResult::Success;
            if found.settings {
                state.held = Some(Held {
                    pos: click.pos,
                    found,
                    hand: click.hand,
                    ticks: 0,
                });
            }
            Flow::Cancel
        }
    }
}

fn holds_clipboard(host: &dyn Host, click: &mod_api::BlockClick<'_>) -> bool {
    click.hand == Hand::Main
        && click
            .stack
            .is_some_and(|s| s.item().id(host) == "create:clipboard")
}

/// `AllItemTags.TOOLS_WRENCH` in the clicking hand (a chassis' range needs one).
fn holds_wrench(host: &dyn Host, click: &mod_api::BlockClick<'_>) -> bool {
    click.stack.is_some_and(|s| s.item().id(host) == "create:wrench")
}

fn is_filter_item(id: &str) -> bool {
    matches!(id, "create:filter" | "create:attribute_filter" | "create:package_filter")
}

fn saved(host: &dyn Host, stack: &ItemStack) -> Compound {
    stack.to_nbt(host).unwrap_or_default()
}

fn without_count(mut c: Compound) -> Compound {
    c.remove(&"count".into());
    c
}

/// `FilteringBehaviour.onShortInteract`: the held item becomes the filter.
fn short_interact(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    found: Found,
    player: PlayerRef,
    hand: Hand,
) {
    if let Kind::Scroll(s) = found.kind {
        if let Some(short) = s.short {
            short(host, level, pos, player);
        }
        return;
    }
    if !matches!(found.kind, Kind::Filter | Kind::SidedFilter) {
        return;
    }
    let living = LivingRef::new(player.entity());
    let held = living.hand_item(&*host, hand);
    let held_id = held.as_ref().map(|s| s.item().id(&*host));
    // `canShortInteract`.
    if matches!(held_id.as_deref(), Some("create:wrench" | "create:mechanical_arm")) {
        return;
    }
    let Some(entity) = host.block_entity(level, pos) else {
        return;
    };
    let Some(nbt) = entity.data(&*host) else {
        return;
    };
    let creative = player.is_creative(&*host) == Some(true);
    // A filter item in the slot goes back to the player (in creative, unless they have one).
    if let Some(old) = value_box::filter_on(&nbt, found.kind, found.side)
        && let Some(old_stack) = ItemStack::from_nbt(&*host, &old)
        && is_filter_item(&old_stack.item().id(&*host))
    {
        let key = without_count(saved(&*host, &old_stack));
        let has = creative
            && player.inventory(&*host).is_some_and(|inv| {
                inv.iter().any(|s| without_count(saved(&*host, s)) == key)
            });
        if !has {
            let _ = player.give_stack(host, old_stack);
        }
    }
    let mut apply = held.clone();
    let filter_item = held_id.as_deref().is_some_and(is_filter_item);
    if filter_item && let Some(s) = apply.as_mut() {
        let _ = s.set_count(1);
    }
    // `setFilter` refused by the slot's predicate: the message and the deny.
    if let Some(a) = apply.as_ref()
        && let Some(id) = level.block(&*host, pos).map(|b| b.id(&*host))
        && !value_box::filter_allowed(&*host, &id, a)
    {
        let _ = player.action_bar(
            host,
            mod_api::Text::translate("create.logistics.filter.invalid_item".to_owned(), Vec::new()),
        );
        crate::fx::machines::deny_for(host, level, player.entity());
        return;
    }
    let filter_tag = Tag::Compound(apply.as_ref().map(|s| saved(&*host, s)).unwrap_or_default());
    let max = apply
        .as_ref()
        .and_then(|s| host.max_stack_size(s.item()))
        .unwrap_or(64) as i32;
    let mut write = Compound::new();
    match found.kind {
        Kind::Filter => {
            let (count, up_to) = super::filter::amount(&nbt);
            write.insert(super::filter::FILTER.into(), filter_tag);
            // `TableClothFilteringBehaviour.setFilter` keeps the count.
            let cloth = level.block(&*host, pos).is_some_and(|b| crate::packages::shop::cloth::is_cloth_id(&b.id(&*host)));
            if !up_to && apply.is_some() && !cloth {
                write.insert(super::filter::AMOUNT.into(), Tag::Int((count as i32).min(max)));
            }
        }
        _ => {
            let mut entry = value_box::side_entry(&nbt, found.side).unwrap_or_else(|| {
                let mut c = Compound::new();
                c.insert("Side".into(), Tag::Int(found.side.index() as i32));
                c.insert(super::filter::AMOUNT.into(), Tag::Int(64));
                c.insert(super::filter::UP_TO.into(), kw::bool_tag(true));
                c
            });
            entry.insert(super::filter::FILTER.into(), filter_tag);
            write.insert("Filters".into(), Tag::List(with_side(&nbt, found.side, entry)));
        }
    }
    let _ = entity.merge_data(host, write);
    if !creative
        && filter_item
        && let Some(s) = held
    {
        let rest = (s.count() > 1).then(|| {
            let mut r = s.clone();
            let _ = r.set_count(s.count() - 1);
            r
        });
        let _ = living.set_hand_item(host, hand, rest);
    }
    mark(level, pos, false);
}

/// `Filters` with the entry for `side` replaced.
fn with_side(nbt: &Compound, side: Dir, entry: Compound) -> Vec<Tag> {
    let mut list = match nbt.get(&"Filters".into()) {
        Some(Tag::List(l)) => l.clone(),
        _ => Vec::new(),
    };
    list.retain(|t| !matches!(t, Tag::Compound(c) if kw::get_i32(c, "Side") == side.index() as i32));
    list.push(Tag::Compound(entry));
    list
}

pub(crate) fn mark(level: LevelRef, pos: [i32; 3], kinetic: bool) {
    CHANGED
        .lock()
        .unwrap()
        .push((level.dimension_id().to_owned(), pos, kinetic));
}

/// `setValueSettings` of the behaviour found.
pub(crate) fn set_value(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    found: Found,
    row: i32,
    value: i32,
) {
    let Some(entity) = host.block_entity(level, pos) else {
        return;
    };
    let nbt = entity.data(&*host).unwrap_or_default();
    let mut write = Compound::new();
    let mut kinetic = false;
    match found.kind {
        Kind::Filter if level.block(&*host, pos).is_some_and(|b| crate::packages::shop::cloth::is_cloth_id(&b.id(&*host))) => {
            // `TableClothFilteringBehaviour.setValueSettings`: the price, at least 1.
            write.insert(super::filter::AMOUNT.into(), Tag::Int(value.max(1)));
        }
        Kind::Filter => {
            let max = super::filter::of_nbt(&nbt)
                .and_then(|f| ItemStack::from_nbt(&*host, &f))
                .and_then(|s| host.max_stack_size(s.item()))
                .unwrap_or(64) as i32;
            write.insert(super::filter::AMOUNT.into(), Tag::Int(value.clamp(1, max)));
            write.insert(super::filter::UP_TO.into(), kw::bool_tag(row == 0));
        }
        Kind::SidedFilter => return,
        Kind::Option(n) => {
            write.insert(kw::SCROLL_VALUE.into(), Tag::Int(value.clamp(0, n - 1)));
        }
        Kind::Scroll(s) => {
            write.insert(kw::SCROLL_VALUE.into(), Tag::Int((s.set)(row, value)));
        }
        Kind::Range => {
            let v = (value + 1).clamp(1, crate::contraptions::MAX_CHASSIS_RANGE);
            write.insert(kw::SCROLL_VALUE.into(), Tag::Int(v));
        }
        Kind::Speed => {
            let v = value.clamp(1, 256);
            write.insert(
                kw::SCROLL_VALUE.into(),
                Tag::Int(if row == 0 { -v } else { v }),
            );
            kinetic = true;
        }
    }
    let _ = entity.merge_data(host, write);
    mark(level, pos, kinetic);
}

// --- The client: holding the click and the board. ---

struct Held {
    pos: [i32; 3],
    found: Found,
    hand: Hand,
    ticks: i32,
}

struct Open {
    pos: [i32; 3],
    found: Found,
    board: value_box::Board,
    /// The value the board opened on.
    initial: (i32, i32),
    /// The window's top left (`guiLeft`, `guiTop`), placed on the first frame.
    origin: Option<[f32; 2]>,
    label_width: f32,
    hovered: (i32, i32),
    ticks_open: u32,
    /// Let go of use: the choice to send.
    confirm: Option<(i32, i32)>,
}

#[derive(Default)]
struct ClientState {
    held: Option<Held>,
    open: Option<Open>,
}

static CLIENT: Mutex<ClientState> = Mutex::new(ClientState {
    held: None,
    open: None,
});

fn send(host: &mut dyn ClientHost, packet: &Packet) {
    if let Some(token) = SEND.get() {
        let _ = token.send(host, packet);
    }
}

/// `ValueSettingsClient.tick`.
pub fn client_tick(host: &mut dyn ClientHost) {
    let mut state = CLIENT.lock().unwrap();
    if let Some(open) = state.open.as_mut() {
        open.ticks_open += 1;
        if let Some((row, value)) = open.confirm {
            let packet = Packet {
                x: VarInt(open.pos[0]),
                y: VarInt(open.pos[1]),
                z: VarInt(open.pos[2]),
                behaviour: VarInt(i32::from(open.found.index)),
                row: VarInt(row),
                value: VarInt(value),
                short: false,
                off_hand: false,
                side: VarInt(Dir::Up.index() as i32),
            };
            state.open = None;
            drop(state);
            send(host, &packet);
            host.mod_screen_close("create");
            return;
        }
        if host.mod_screen() != Some("create") && open.ticks_open > 2 {
            state.open = None;
        }
        return;
    }
    let Some(held) = state.held.as_mut() else {
        return;
    };
    let on_box = match host.crosshair_target() {
        Some(mod_api::CrosshairTarget::Block { pos, hit, .. })
            if [pos.x, pos.y, pos.z] == held.pos =>
        {
            let dim = host.dimension();
            host.level(&dim).and_then(|level| {
                let nbt = host.block_entity(level, held.pos).and_then(|e| e.data(&*host));
                let face = Dir::from_offset(hit.face)?;
                value_box::find(&*host, level, held.pos, face, hit.point, nbt.as_ref(), true)
                    .filter(|f| f.index == held.found.index)
                    .map(|f| (f, nbt))
            })
        }
        _ => None,
    };
    let Some((found, nbt)) = on_box else {
        state.held = None;
        return;
    };
    let use_down = host
        .mapping("key.use")
        .ok()
        .flatten()
        .is_some_and(|m| m.down);
    if !use_down {
        let packet = Packet {
            x: VarInt(held.pos[0]),
            y: VarInt(held.pos[1]),
            z: VarInt(held.pos[2]),
            behaviour: VarInt(i32::from(held.found.index)),
            row: VarInt(0),
            value: VarInt(0),
            short: true,
            off_hand: held.hand == Hand::Off,
            side: VarInt(held.found.side.index() as i32),
        };
        state.held = None;
        drop(state);
        send(host, &packet);
        return;
    }
    held.ticks += 1;
    if held.ticks <= 6 {
        return;
    }
    let pos = held.pos;
    state.held = None;
    let dim = host.dimension();
    let id = host
        .level(&dim)
        .and_then(|l| l.block(&*host, pos))
        .map(|b| b.id(&*host))
        .unwrap_or_default();
    let board = value_box::board(&*host, &id, found, nbt.as_ref());
    let initial = value_box::current(found, nbt.as_ref());
    let initial = (initial.0, initial.1.clamp(0, board.max));
    if host.mod_screen_open("create") {
        state.open = Some(Open {
            pos,
            found,
            board,
            initial,
            origin: None,
            label_width: 0.0,
            hovered: initial,
            ticks_open: 0,
            confirm: None,
        });
    }
}

/// Whether the create mod's own screen is the value board.
pub fn board_open() -> bool {
    CLIENT.lock().unwrap().open.is_some()
}

impl Open {
    fn scale(&self) -> f32 {
        if self.board.max > 128 { 1.0 } else { 2.0 }
    }

    fn icon_mode(&self) -> bool {
        !self.board.options.is_empty()
    }

    fn milestone_size(&self) -> f32 {
        if self.icon_mode() { 8.0 } else { 4.0 }
    }

    /// `getCoordinateOfValue`.
    fn coordinate(&self, row: i32, column: i32) -> [f32; 2] {
        let [left, top] = self.origin.unwrap_or_default();
        let m = self.board.milestone;
        let mut x = left
            + ((column.max(1) - 1) / m) as f32 * self.milestone_size()
            + column as f32 * self.scale()
            + 1.5;
        x += self.label_width + 14.0 + 4.0;
        if column % m == 0 {
            x += self.milestone_size() / 2.0;
        }
        if column > 0 {
            x += self.milestone_size();
        }
        let y = top + (row as f32 + 0.5) * 11.0 - 0.5;
        [x, y]
    }

    /// `getClosestCoordinate`.
    fn closest(&self, mouse: [f32; 2], milestones_only: bool) -> (i32, i32) {
        let rows = self.board.rows.len() as i32;
        let row = (0..rows)
            .min_by(|a, b| {
                let da = (self.coordinate(*a, 0)[1] - mouse[1]).abs();
                let db = (self.coordinate(*b, 0)[1] - mouse[1]).abs();
                da.total_cmp(&db)
            })
            .unwrap_or(0);
        let columns = if milestones_only {
            self.board.max / self.board.milestone + 1
        } else {
            self.board.max + 1
        };
        let value_of = |c: i32| {
            if milestones_only {
                (c * self.board.milestone).min(self.board.max)
            } else {
                c
            }
        };
        let column = (0..columns)
            .min_by(|a, b| {
                let da = (self.coordinate(row, value_of(*a))[0] - mouse[0]).abs();
                let db = (self.coordinate(row, value_of(*b))[0] - mouse[0]).abs();
                da.total_cmp(&db)
            })
            .unwrap_or(0);
        (row, value_of(column))
    }

    fn value_bar_width(&self) -> f32 {
        let milestones = (self.board.max / self.board.milestone + 1) as f32;
        (self.board.max + 1) as f32 * self.scale() + 1.0 + milestones * self.milestone_size()
    }
}

const SHEET: &str = "create:gui/value_settings";
const ICONS: &str = "create:gui/icons";

fn tr(host: &dyn ClientHost, key: &str) -> String {
    if !key.contains('.') {
        return key.to_owned();
    }
    host.text_string(&Text::translate(key, Vec::new()))
        .unwrap_or_else(|_| key.to_owned())
}

fn stretched(draw: &mut dyn mod_api::DrawContext, src: [f32; 4], dst: [f32; 4]) {
    draw.sprite(SHEET, src, dst, None);
}

/// `renderBrassFrame`.
fn brass_frame(draw: &mut dyn mod_api::DrawContext, x: f32, y: f32, w: f32, h: f32) {
    stretched(draw, [65.0, 9.0, 4.0, 4.0], [x, y, 4.0, 4.0]);
    stretched(draw, [70.0, 9.0, 4.0, 4.0], [x + w - 4.0, y, 4.0, 4.0]);
    stretched(draw, [65.0, 19.0, 4.0, 4.0], [x, y + h - 4.0, 4.0, 4.0]);
    stretched(draw, [70.0, 19.0, 4.0, 4.0], [x + w - 4.0, y + h - 4.0, 4.0, 4.0]);
    if h > 8.0 {
        stretched(draw, [65.0, 14.0, 3.0, 4.0], [x, y + 4.0, 3.0, h - 8.0]);
        stretched(draw, [71.0, 14.0, 3.0, 4.0], [x + w - 3.0, y + 4.0, 3.0, h - 8.0]);
    }
    if w > 8.0 {
        stretched(draw, [0.0, 24.0, w - 8.0, 3.0], [x + 4.0, y, w - 8.0, 3.0]);
        stretched(draw, [0.0, 27.0, w - 8.0, 3.0], [x + 4.0, y + h - 3.0, w - 8.0, 3.0]);
    }
}

/// `ValueSettingsScreen.renderWindow` (and its background).
pub fn render(host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
    if host.mod_screen() != Some("create") {
        return;
    }
    let mut state = CLIENT.lock().unwrap();
    let Some(open) = state.open.as_mut() else {
        return;
    };
    let draw = &mut *event.draw;
    let mouse = event.screen.mouse;
    let [sw, sh] = draw.size();
    let rows: Vec<String> = open.board.rows.iter().map(|r| tr(host, r)).collect();
    if open.origin.is_none() {
        open.label_width = if open.icon_mode() {
            -18.0
        } else {
            rows.iter().map(|r| draw.text_width(r)).fold(0.0, f32::max)
        };
        // Create centres the window and moves the mouse onto the current value; the port
        // places the window so the current value lies under the mouse.
        open.origin = Some([0.0, 0.0]);
        let at = open.coordinate(open.initial.0, open.initial.1);
        open.origin = Some([mouse[0] - at[0], mouse[1] - at[1]]);
    }
    let [x, y] = open.origin.unwrap_or_default();
    let fade = ((open.ticks_open as f32 + event.screen.partial_tick) / 20.0).min(1.0);
    draw.fill([0.0, 0.0, sw, sh], (((80.0 * fade) as u32) << 24) | 0x10_1010);

    let title = tr(host, open.board.title);
    let use_key = host
        .mapping("key.use")
        .ok()
        .flatten()
        .and_then(|m| host.text_string(&m.label).ok())
        .unwrap_or_default();
    let tip = tr(host, "create.gui.value_settings.release_to_confirm").replace("%1$s", &use_key);
    let window_width = open.label_width + 14.0 + open.value_bar_width() + 10.0;
    let window_height = rows.len() as f32 * 11.0;
    let mut fattest = draw.text_width(&tip).max(draw.text_width(&title));
    let options = open.board.options;
    if open.icon_mode() {
        for key in options {
            fattest = fattest.max(draw.text_width(&tr(host, key)));
        }
    }
    let fat_offset = ((fattest + 10.0 - (window_width + 13.0)).max(0.0) / 2.0).floor();
    let bg_width = (window_width + 13.0).max(fattest + 10.0);
    let fade_in = ((open.ticks_open as f32 + event.screen.partial_tick) / 4.0).clamp(0.0, 1.0);
    let fade_width = (bg_width * fade_in).floor();
    let fade_start = ((bg_width - fade_width) / 2.0).floor() - fat_offset;
    let extra = if open.icon_mode() { 46.0 } else { 33.0 };
    stretched(draw, [80.0, 9.0, 1.0, 1.0], [x - 11.0 + fade_start, y - 17.0, fade_width, window_height + extra]);
    stretched(draw, [80.0, 9.0, 1.0, 1.0], [x - 10.0 + fade_start, y - 18.0, fade_width - 2.0, 1.0]);
    stretched(draw, [80.0, 9.0, 1.0, 1.0], [x - 10.0 + fade_start, y - 17.0 + window_height + extra, fade_width - 2.0, 1.0]);
    if fade_width > fattest {
        let tx = x - 11.0 - fat_offset + (bg_width / 2.0).floor();
        draw.text(&title, [tx - (draw.text_width(&title) / 2.0).floor(), y - 14.0], 0xFFDD_DDDD, false);
        draw.text(&tip, [tx - (draw.text_width(&tip) / 2.0).floor(), y + window_height + extra - 27.0], 0xFFDD_DDDD, false);
    }
    let bar_width = open.value_bar_width();
    brass_frame(draw, x + open.label_width + 14.0, y - 3.0, bar_width + 8.0, window_height + 5.0);
    stretched(draw, [75.0, 9.0, 1.0, 1.0], [x + open.label_width + 17.0, y, bar_width + 2.0, window_height - 1.0]);
    let scale = open.scale();
    let milestones = open.board.max / open.board.milestone + 1;
    let mut ry = y;
    for row in &rows {
        let bar_x = x + open.label_width + 14.0 + 4.0;
        if !open.icon_mode() {
            stretched(draw, [0.0, 31.0, open.label_width + 8.0, 11.0], [x - 4.0, ry, open.label_width + 8.0, 11.0]);
            let mut w = 0.0;
            while w < bar_width {
                let part = (249.0 - 1.0f32).min(bar_width - w);
                stretched(draw, [7.0, 0.0, part, 8.0], [bar_x + w, ry + 1.0, part, 8.0]);
                w += 248.0;
            }
            draw.text(row, [x, ry + 1.0], 0xFF44_2000, false);
        }
        let mut mx = bar_x;
        for _ in 0..milestones {
            if open.icon_mode() {
                stretched(draw, [75.0, 14.0, 13.0, 8.0], [mx, ry + 1.0, 13.0, 8.0]);
            } else {
                stretched(draw, [0.0, 0.0, 7.0, 8.0], [mx, ry + 1.0, 7.0, 8.0]);
            }
            mx += open.milestone_size() + open.board.milestone as f32 * scale;
        }
        ry += 11.0;
    }
    if !open.icon_mode() {
        brass_frame(draw, x - 7.0, y - 3.0, open.label_width + 14.0, window_height + 5.0);
    }
    let shift = host.modifiers().shift();
    let closest = open.closest(mouse, shift);
    crate::fx::client::value_hovered(host, open.ticks_open, open.hovered, closest, open.board.max);
    open.hovered = closest;
    let at = open.coordinate(closest.0, closest.1);
    if open.icon_mode() {
        let cursor_x = at[0].floor() - 8.0 - 1.0;
        let cursor_y = at[1].floor() - 7.0;
        stretched(draw, [0.0, 44.0, 22.0, 20.0], [cursor_x - 2.0, cursor_y - 3.0, 22.0, 20.0]);
        let [u, v] = open.board.icons;
        let i = closest.1.clamp(0, options.len() as i32 - 1) as f32;
        draw.sprite(ICONS, [u + i * 16.0, v, 16.0, 16.0], [cursor_x + 1.0, cursor_y - 1.0, 16.0, 16.0], Some(0xFF44_2000));
        if fade_width > fattest
            && let Some(key) = options.get(closest.1 as usize)
        {
            let text = tr(host, key);
            let tw = draw.text_width(&text);
            draw.text(&text, [x - 11.0 - fat_offset + ((bg_width - tw) / 2.0).floor(), y + window_height + extra - 40.0], 0xFFFB_DC7D, false);
        }
    } else {
        let text = value_box::format(open.found, &open.board, closest.0, closest.1);
        let cw = (draw.text_width(&text) / 2.0).floor() * 2.0 + 3.0;
        let cx = at[0].floor() - (cw / 2.0).floor();
        let cy = at[1].floor() - 7.0;
        stretched(draw, [0.0, 9.0, 3.0, 14.0], [cx - 3.0, cy, 3.0, 14.0]);
        stretched(draw, [4.0, 9.0, cw.min(56.0), 14.0], [cx, cy, cw, 14.0]);
        stretched(draw, [61.0, 9.0, 3.0, 14.0], [cx + cw, cy, 3.0, 14.0]);
        draw.text(&text, [cx + 2.0, cy + 3.0], 0xFF44_2000, false);
    }
}

/// `ValueSettingsScreen.mouseReleased`: letting go of use confirms the value under the mouse.
pub fn mouse_released(button: i32, mouse: [f32; 2], shift: bool) -> bool {
    let mut state = CLIENT.lock().unwrap();
    let Some(open) = state.open.as_mut() else {
        return false;
    };
    if button != 1 {
        return false;
    }
    open.confirm = Some(open.closest(mouse, shift));
    true
}
