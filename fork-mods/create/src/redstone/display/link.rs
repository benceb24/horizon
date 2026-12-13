//! The display link (`DisplayLinkBlock`, `DisplayLinkBlockEntity`, `ClickToLinkBlockItem`,
//! `DisplayLinkBlockItem`, `DisplayLinkConfigurationPacket`): the server half. Its screen is in
//! [`super::screen`].
//!
//! A link sits on its source block (`facing` out of it) and writes to the block it was linked to:
//! the held link is clicked on the target first (the item remembers it in
//! `create:click_to_link_data`), then placed within 64 blocks, which saves `TargetOffset`. Every
//! `getPassiveRefreshTicks` (100 by default) an unpowered link reads its source and writes the
//! target (`updateGatheredData`); a signal holds it, and losing the signal refreshes at once
//! (`onNoLongerPowered`).
//!
//! Block entity data, Create's keys: `TargetOffset` (int array), `TargetLine`, `Source` (the
//! source's settings with its `Id`); clients also get `TargetType`.
//!
//! Every read and write of other blocks runs in the level tick, from queues: a block hook or the
//! link's own tick can't reach other block entities' data.

use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::text::TextStyle;
use mod_api::{
    BlockUpdateFlags, ClientHost, Compound, Flow, Hand, Host, HostSide, InteractionResult, ItemStack, LevelRef, LivingRef,
    PlayerRef, ServerHost, Tag, Text, TriState, UsePhase,
};

use super::sources::{self, Ctx, Source};
use super::targets::{self, Target};
use crate::kinetics::geometry::Dir;
use crate::kinetics::world as kw;
use crate::redstone::logic::observer::{api, offset};

pub const BLOCK: &str = "create:display_link";
pub const TARGET_OFFSET: &str = "TargetOffset";
pub const TARGET_LINE: &str = "TargetLine";
pub const SOURCE: &str = "Source";
pub const TARGET_TYPE: &str = "TargetType";
/// The port's own: counts the link's refreshes, for the bulb on clients (`sendPulseNextSync`).
pub const PULSE: &str = "HorizonPulse";
/// The item component of a held link that has a target (`ClickToLinkData`).
pub const LINK_DATA: &str = "create:click_to_link_data";
/// `displayLinkRange`.
pub const RANGE: f64 = 64.0;

type At = (String, [i32; 3]);

/// Links whose data must be gathered (`updateGatheredData`).
static UPDATES: Mutex<Vec<At>> = Mutex::new(Vec::new());
/// Links whose signal must be read (`neighborChanged`, a placement).
static CHECKS: Mutex<Vec<At>> = Mutex::new(Vec::new());
/// Blocks whose links must refresh (`notifyGatherers`).
static NOTIFY: Mutex<Vec<At>> = Mutex::new(Vec::new());
/// Items a tunnel passed on (`sendToGatherers` with `itemReceived`).
static RECEIVED: Mutex<Vec<(String, [i32; 3], i32)>> = Mutex::new(Vec::new());
/// Each link's ticks since its last refresh (`refreshTicks`, kept in memory as Create does).
static REFRESH: Mutex<Option<HashMap<At, i32>>> = Mutex::new(None);
/// Links placed by a held link with a target, waiting for their block entity.
static PLACED: Mutex<Vec<Placed>> = Mutex::new(Vec::new());

struct Placed {
    dim: String,
    pos: [i32; 3],
    offset: [i32; 3],
    player: u128,
    hand: Hand,
    ticks: u32,
}

pub(super) fn queue_update(dim: &str, pos: [i32; 3]) {
    UPDATES.lock().unwrap().push((dim.to_owned(), pos));
}

pub(super) fn queue_check(dim: &str, pos: [i32; 3]) {
    CHECKS.lock().unwrap().push((dim.to_owned(), pos));
}

pub(super) fn queue_notify(dim: &str, pos: [i32; 3]) {
    NOTIFY.lock().unwrap().push((dim.to_owned(), pos));
}

pub(super) fn queue_received(dim: &str, pos: [i32; 3], amount: i32) {
    RECEIVED.lock().unwrap().push((dim.to_owned(), pos, amount));
}

pub fn step(p: [i32; 3], d: Dir) -> [i32; 3] {
    offset(p, d)
}

pub fn block_pos_tag(p: [i32; 3]) -> Tag {
    Tag::IntArray(p.to_vec())
}

/// `NBTHelper.readBlockPos`: an int array, or Create's older `X`/`Y`/`Z` compound.
pub fn read_block_pos(t: Option<&Tag>) -> [i32; 3] {
    match t {
        Some(Tag::IntArray(v)) if v.len() == 3 => [v[0], v[1], v[2]],
        Some(Tag::Compound(c)) => [kw::get_i32(c, "X"), kw::get_i32(c, "Y"), kw::get_i32(c, "Z")],
        _ => [0; 3],
    }
}

/// The link's facing (out of its source).
pub fn facing(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<Dir> {
    level.block_property(host, pos, "facing").and_then(|f| Dir::parse(&f))
}

/// `getSourcePosition`: the first gauge wired to the link (F6), else the block behind it.
pub fn source_pos(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> [i32; 3] {
    let gauges = host.block_entity(level, pos).and_then(|e| e.data(host)).map(|d| crate::packages::gauge::support::linked_gauges(&d));
    if let Some(first) = gauges.and_then(|g| g.into_iter().next()) {
        return first.pos;
    }
    offset(pos, facing(host, level, pos).unwrap_or(Dir::Up).opposite())
}

/// `getTargetPosition`.
pub fn target_pos(pos: [i32; 3], nbt: &Compound) -> [i32; 3] {
    let o = read_block_pos(nbt.get(&TARGET_OFFSET.into()));
    [pos[0] + o[0], pos[1] + o[1], pos[2] + o[2]]
}

pub fn active_source(nbt: &Compound) -> Option<Source> {
    match nbt.get(&SOURCE.into()) {
        Some(Tag::Compound(c)) => match c.get(&"Id".into()) {
            Some(Tag::String(s)) => Source::parse(&s.to_string_lossy()),
            _ => None,
        },
        _ => None,
    }
}

fn is_link(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    level.block(host, pos).is_some_and(|b| b.id(host) == BLOCK)
}

// --- The block entity's tick. ---

/// `DisplayLinkBlockEntity.tick`: an active source refreshes every `getPassiveRefreshTicks`, unless
/// powered (`tickSource`).
pub fn tick(host: &mut dyn ServerHost, event: &mut mod_api::BlockEntityTickEvent<'_>) {
    *event.reply = mod_api::BlockEntityTickReply::Unchanged;
    let Some(src) = active_source(&event.entity.nbt) else { return };
    let dim = host.dimension().to_owned();
    let key = (dim.clone(), event.pos);
    let due = {
        let mut g = REFRESH.lock().unwrap();
        let n = g.get_or_insert_with(HashMap::new).entry(key).or_insert(0);
        *n += 1;
        if *n >= src.refresh_ticks() {
            *n = 0;
            true
        } else {
            false
        }
    };
    if due {
        let Some(level) = host.level(&dim) else { return };
        if level.block_property(&*host, event.pos, "powered").as_deref() != Some("true") {
            queue_update(&dim, event.pos);
        }
    }
}

fn reset_refresh(dim: &str, pos: [i32; 3]) {
    if let Some(m) = REFRESH.lock().unwrap().as_mut() {
        m.insert((dim.to_owned(), pos), 0);
    }
}

// --- Gathering (`updateGatheredData`). ---

/// `updateGatheredData`: the source read and the target written.
pub fn update(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    if !is_link(&*host, level, pos) {
        return;
    }
    let Some(entity) = host.block_entity(level, pos) else { return };
    let Some(mut data) = entity.data(&*host) else { return };
    let source = source_pos(&*host, level, pos);
    let target = target_pos(pos, &data);
    if !level.is_loaded(&*host, target) || !level.is_loaded(&*host, source) {
        return;
    }
    let before = data.clone();
    let kind = targets::at(&*host, level, target);
    let available = sources::for_block(&*host, level, source);
    match kind {
        Some(t) => {
            data.insert(TARGET_TYPE.into(), Tag::String(t.id().into()));
        }
        None => {
            data.remove(&TARGET_TYPE.into());
        }
    }
    let active = active_source(&data);
    if let Some(a) = active
        && !available.contains(&a)
    {
        data.remove(&SOURCE.into());
    }
    if let (Some(src), Some(t)) = (active_source(&data), kind) {
        let mut config = match data.get(&SOURCE.into()) {
            Some(Tag::Compound(c)) => c.clone(),
            _ => Compound::new(),
        };
        let line = kw::get_i32(&data, TARGET_LINE).max(0);
        let powered = level.block_property(&*host, pos, "powered").as_deref() == Some("true");
        let direction = facing(&*host, level, pos).unwrap_or(Dir::Up).opposite();
        let mut ctx = Ctx {
            level,
            link: pos,
            direction,
            source,
            target_pos: target,
            target: Some(t),
            config: &mut config,
            powered,
            flap_int: 0,
            flap_flag: None,
        };
        transfer(host, src, &mut ctx, t, line);
        data.insert(SOURCE.into(), Tag::Compound(config));
        data.insert(PULSE.into(), Tag::Int(kw::get_i32(&data, PULSE).wrapping_add(1)));
    }
    if data != before
        && let Some(entity) = host.block_entity(level, pos)
    {
        let _ = entity.replace_data(host, data);
        crate::features::shared().kinetics.sync(level.dimension_id(), pos);
    }
}

/// `DisplaySource.transferData`.
fn transfer(host: &mut dyn ServerHost, src: Source, ctx: &mut Ctx<'_>, target: Target, line: i32) {
    let stats = targets::stats(&*host, ctx.level, target, ctx.target_pos);
    if target == Target::Board {
        let flap = sources::flap_text(host, src, ctx, stats);
        targets::accept_flap(host, src, ctx, line.max(0) as usize, &flap);
        return;
    }
    let mut text = sources::text(host, src, ctx, stats);
    if text.is_empty() {
        text = vec![Text::literal("")];
    }
    targets::accept(host, ctx, line, &text);
}

/// `shouldBePowered`: a signal from any side but behind the facing.
fn should_be_powered(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    let facing = facing(host, level, pos).unwrap_or(Dir::Up);
    Dir::ALL.into_iter().any(|d| d.opposite() != facing && level.signal(host, offset(pos, d), api(d)).unwrap_or(0) != 0)
}

/// `neighborChanged`: the signal read again; losing it refreshes (`onNoLongerPowered`), and a
/// redstone-power source refreshes on any change beside it.
fn check(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    if !is_link(&*host, level, pos) {
        return;
    }
    let dim = level.dimension_id().to_owned();
    let powered = should_be_powered(&*host, level, pos);
    let was = level.block_property(&*host, pos, "powered").as_deref() == Some("true");
    let data = host.block_entity(level, pos).and_then(|e| e.data(&*host)).unwrap_or_default();
    let src = active_source(&data);
    if src == Some(Source::RedstonePower) && !powered {
        reset_refresh(&dim, pos);
        queue_update(&dim, pos);
    }
    if powered == was {
        return;
    }
    if let Some(s) = level.block_state(&*host, pos)
        && let Some(new) = crate::redstone::state::with_bool(&*host, s, "powered", powered)
    {
        let _ = level.set_block(host, pos, new, BlockUpdateFlags::CLIENTS);
    }
    if !powered && let Some(src) = src {
        reset_refresh(&dim, pos);
        // `onSignalReset` on the saved settings.
        if let Some(entity) = host.block_entity(level, pos) {
            let mut d = entity.data(&*host).unwrap_or_default();
            let mut config = match d.get(&SOURCE.into()) {
                Some(Tag::Compound(c)) => c.clone(),
                _ => Compound::new(),
            };
            let direction = facing(&*host, level, pos).unwrap_or(Dir::Up).opposite();
            let mut ctx = Ctx {
                level,
                link: pos,
                direction,
                source: source_pos(&*host, level, pos),
                target_pos: target_pos(pos, &d),
                target: None,
                config: &mut config,
                powered: false,
                flap_int: 0,
                flap_flag: None,
            };
            sources::on_signal_reset(&*host, src, &mut ctx);
            d.insert(SOURCE.into(), Tag::Compound(config));
            let _ = entity.replace_data(host, d);
        }
        queue_update(&dim, pos);
    }
}

/// `forEachAttachedGatherer`: the links on the six sides of `pos` reading it.
fn attached(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Vec<[i32; 3]> {
    Dir::ALL
        .into_iter()
        .filter_map(|d| {
            let at = offset(pos, d);
            (is_link(host, level, at) && facing(host, level, at) == Some(d)).then_some(at)
        })
        .collect()
}

/// `tickSource`.
fn tick_source(host: &dyn Host, level: LevelRef, pos: [i32; 3]) {
    reset_refresh(level.dimension_id(), pos);
    if level.block_property(host, pos, "powered").as_deref() != Some("true") {
        queue_update(level.dimension_id(), pos);
    }
}

// --- The configuration packet. ---

/// `DisplayLinkConfigurationPacket.applySettings`: the line, and the source with its settings
/// (merged into the old settings for the same source).
pub fn configure(host: &mut dyn ServerHost, player: PlayerRef, dim: &str, pos: [i32; 3], config: Compound, line: i32) {
    let Some(level) = host.level(dim) else { return };
    let Some(at) = player.entity().position(&*host) else { return };
    let d2: f64 = (0..3).map(|i| (f64::from(pos[i]) + 0.5 - at[i]).powi(2)).sum();
    if d2 > 20.0 * 20.0 || !is_link(&*host, level, pos) {
        return;
    }
    let Some(entity) = host.block_entity(level, pos) else { return };
    let mut data = entity.data(&*host).unwrap_or_default();
    data.insert(TARGET_LINE.into(), Tag::Int(line.max(0)));
    let new = match config.get(&"Id".into()) {
        Some(Tag::String(s)) => Source::parse(&s.to_string_lossy()),
        _ => None,
    };
    if let Some(src) = new {
        let mut merged = if active_source(&data) == Some(src) {
            let mut old = match data.get(&SOURCE.into()) {
                Some(Tag::Compound(c)) => c.clone(),
                _ => Compound::new(),
            };
            for (k, v) in config.iter() {
                old.insert(k.clone(), v.clone());
            }
            old
        } else {
            config
        };
        // `StationSummaryDisplaySource.populateData`: the filter starts as the station's name.
        let station = host
            .block_entity(level, source_pos(&*host, level, pos))
            .and_then(|e| e.data(&*host))
            .and_then(|d| match d.get(&"HorizonStationName".into()) {
                Some(Tag::String(s)) => Some(s.to_string_lossy()),
                _ => None,
            });
        sources::populate(src, &mut merged, station);
        data.insert(SOURCE.into(), Tag::Compound(merged));
    }
    let _ = entity.replace_data(host, data);
    crate::features::shared().kinetics.sync(level.dimension_id(), pos);
    if new.is_some() {
        update(host, level, pos);
    }
}

// --- Click to link (`ClickToLinkBlockItem`). ---

fn components(host: &dyn Host, stack: &ItemStack) -> Compound {
    match stack.to_nbt(host).unwrap_or_default().get(&"components".into()) {
        Some(Tag::Compound(c)) => c.clone(),
        _ => Compound::new(),
    }
}

/// The held link's target: position and dimension.
pub fn selection(host: &dyn Host, stack: &ItemStack) -> Option<([i32; 3], String)> {
    let c = components(host, stack);
    let Some(Tag::Compound(d)) = c.get(&LINK_DATA.into()) else { return None };
    let pos = read_block_pos(d.get(&"selected_pos".into()));
    let dim = match d.get(&"selected_dim".into()) {
        Some(Tag::String(s)) => s.to_string_lossy(),
        _ => "minecraft:overworld".into(),
    };
    Some((pos, dim))
}

fn is_link_item(host: &dyn Host, stack: Option<&ItemStack>) -> bool {
    stack.is_some_and(|s| s.count() > 0 && s.item().id(host) == BLOCK)
}

/// Writes (Some) or clears (None) the target of the link held in `hand`.
fn set_selection(host: &mut dyn ServerHost, player: PlayerRef, hand: Hand, sel: Option<([i32; 3], &str)>) {
    let living = LivingRef::new(player.entity());
    let Some(held) = living.hand_item(&*host, hand) else { return };
    if held.item().id(&*host) != BLOCK {
        return;
    }
    let mut nbt = held.to_nbt(&*host).unwrap_or_default();
    let mut c = components(&*host, &held);
    c.remove(&LINK_DATA.into());
    c.remove(&"minecraft:block_entity_data".into());
    if let Some((pos, dim)) = sel {
        c.insert(
            LINK_DATA.into(),
            Tag::compound([("selected_pos", block_pos_tag(pos)), ("selected_dim", Tag::String(dim.into()))]),
        );
    }
    if c.is_empty() {
        nbt.remove(&"components".into());
    } else {
        nbt.insert("components".into(), Tag::Compound(c));
    }
    if let Some(stack) = ItemStack::from_nbt(&*host, &nbt) {
        let _ = living.set_hand_item(host, hand, Some(stack));
    }
}

fn message(host: &mut dyn ServerHost, player: PlayerRef, key: &str, colour: Option<&str>) {
    let mut t = Text::translate(format!("create.display_link.{key}"), Vec::new());
    if let Some(c) = colour {
        let mut style = TextStyle::default();
        style.color = Some(c.into());
        t = t.with_style(style);
    }
    let _ = player.action_bar(host, t);
}

/// `linkableItemAlwaysPlacesWhenUsed`: a held link never uses the block it clicks, but a link.
pub fn right_click_block(host: HostSide, event: &mut mod_api::RightClickBlockEvent<'_>) -> Flow {
    let h: &dyn Host = match &host {
        HostSide::Server(h) => &**h,
        HostSide::Client(h) => &**h,
    };
    let click = event.click;
    if !is_link_item(h, click.stack) {
        return Flow::Continue;
    }
    let Some(level) = h.level(click.dimension.key().id()) else { return Flow::Continue };
    if !is_link(h, level, click.pos) {
        *event.use_block = TriState::False;
    }
    Flow::Continue
}

fn placed_pos(host: &dyn Host, level: LevelRef, click: &mod_api::BlockClick<'_>) -> [i32; 3] {
    let replaceable = level
        .block(host, click.pos)
        .map(|b| b.id(host))
        .is_some_and(|id| crate::fluids::pipes::replaceable(host, level, click.pos, &id));
    let f = click.hit.face;
    if replaceable { click.pos } else { [click.pos[0] + f[0], click.pos[1] + f[1], click.pos[2] + f[2]] }
}

fn in_range(a: [i32; 3], b: [i32; 3]) -> bool {
    let d2: f64 = (0..3).map(|i| f64::from(a[i] - b[i]).powi(2)).sum();
    d2 < RANGE * RANGE
}

/// `ClickToLinkBlockItem.useOn` on the server.
pub fn use_item_on_block(host: HostSide, event: &mut mod_api::UseItemOnBlockEvent<'_>) -> Flow {
    let HostSide::Server(host) = host else { return Flow::Continue };
    if event.phase != UsePhase::ItemAfterBlock {
        return Flow::Continue;
    }
    let click = event.click;
    if !is_link_item(&*host, click.stack) {
        return Flow::Continue;
    }
    let Some(player) = host.player(click.player) else { return Flow::Continue };
    let Some(level) = host.level(click.dimension.key().id()) else { return Flow::Continue };
    let dim = level.dimension_id().to_owned();
    let selected = click.stack.and_then(|s| selection(&*host, s));
    let answer = |event: &mut mod_api::UseItemOnBlockEvent<'_>, r: InteractionResult| {
        *event.cancellation_result = r;
        Flow::Cancel
    };
    let sneaking = crate::wrench::sneaking(&*host, click.player_entity_id);
    if sneaking && selected.is_some() {
        message(host, player, "clear", None);
        set_selection(host, player, click.hand, None);
        return answer(event, InteractionResult::Success);
    }
    let Some((sel, sel_dim)) = selected else {
        message(host, player, "set", None);
        set_selection(host, player, click.hand, Some((click.pos, &dim)));
        return answer(event, InteractionResult::Success);
    };
    let placed = placed_pos(&*host, level, click);
    if !in_range(sel, placed) || sel_dim != dim {
        message(host, player, "too_far", Some("red"));
        return answer(event, InteractionResult::Fail);
    }
    PLACED.lock().unwrap().push(Placed {
        dim,
        pos: placed,
        offset: [sel[0] - placed[0], sel[1] - placed[1], sel[2] - placed[2]],
        player: click.player,
        hand: click.hand,
        ticks: 0,
    });
    // The block item places the link; its target follows in the level tick.
    Flow::Continue
}

/// The client's answer to a held link's click.
pub fn client_use(host: &dyn ClientHost, event: &mod_api::UseItemOnBlockEvent<'_>) -> Option<InteractionResult> {
    let click = event.click;
    if event.phase != UsePhase::ItemAfterBlock || !is_link_item(host, click.stack) {
        return None;
    }
    let selected = click.stack.and_then(|s| selection(host, s));
    let Some((sel, sel_dim)) = selected else {
        return Some(InteractionResult::Success);
    };
    if crate::wrench::sneaking(host, click.player_entity_id) {
        return Some(InteractionResult::Success);
    }
    let level = host.level(click.dimension.key().id())?;
    if !in_range(sel, placed_pos(host, level, click)) || sel_dim != level.dimension_id() {
        return Some(InteractionResult::Fail);
    }
    None
}

// --- The level tick. ---

fn take_mine<T>(queue: &Mutex<Vec<T>>, dim: &str, of: impl Fn(&T) -> &str) -> Vec<T> {
    let mut g = queue.lock().unwrap();
    let all = std::mem::take(&mut *g);
    let (mine, rest): (Vec<T>, Vec<T>) = all.into_iter().partition(|e| of(e) == dim);
    *g = rest;
    mine
}

/// Most links gathered in one tick (the rest wait for the next).
const MAX_UPDATES: usize = 128;

pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef) {
    let dim = level.dimension_id().to_owned();
    // New links get their target.
    let placed = take_mine(&PLACED, &dim, |p| p.dim.as_str());
    let mut keep = Vec::new();
    for mut p in placed {
        if is_link(&*host, level, p.pos)
            && let Some(entity) = host.block_entity(level, p.pos)
        {
            let mut c = Compound::new();
            c.insert(TARGET_OFFSET.into(), block_pos_tag(p.offset));
            let _ = entity.merge_data(host, c);
            crate::features::shared().kinetics.sync(&dim, p.pos);
            queue_check(&dim, p.pos);
            if let Some(player) = host.player(p.player) {
                set_selection(host, player, p.hand, None);
                message(host, player, "success", Some("green"));
            }
        } else if p.ticks < 2 {
            p.ticks += 1;
            keep.push(p);
        }
    }
    PLACED.lock().unwrap().extend(keep);
    for (_, pos) in dedup(take_mine(&CHECKS, &dim, |e| e.0.as_str())) {
        check(host, level, pos);
    }
    for (_, pos) in dedup(take_mine(&NOTIFY, &dim, |e| e.0.as_str())) {
        for link in attached(&*host, level, pos) {
            tick_source(&*host, level, link);
        }
    }
    for (_, pos, amount) in take_mine(&RECEIVED, &dim, |e| e.0.as_str()) {
        let now = level.game_time(&*host).unwrap_or(0);
        for link in attached(&*host, level, pos) {
            if level.block_property(&*host, link, "powered").as_deref() == Some("true") {
                continue;
            }
            let Some(entity) = host.block_entity(level, link) else { continue };
            let mut d = entity.data(&*host).unwrap_or_default();
            let Some(src) = active_source(&d) else { continue };
            let mut config = match d.get(&SOURCE.into()) {
                Some(Tag::Compound(c)) => c.clone(),
                _ => continue,
            };
            let refresh = sources::item_received(src, &mut config, now, amount);
            d.insert(SOURCE.into(), Tag::Compound(config));
            let _ = entity.replace_data(host, d);
            if refresh {
                queue_update(&dim, link);
            }
        }
    }
    let mut updates = dedup(take_mine(&UPDATES, &dim, |e| e.0.as_str()));
    if updates.len() > MAX_UPDATES {
        let rest = updates.split_off(MAX_UPDATES);
        UPDATES.lock().unwrap().extend(rest);
    }
    for (_, pos) in updates {
        update(host, level, pos);
    }
}

fn dedup(mut v: Vec<At>) -> Vec<At> {
    v.sort();
    v.dedup();
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `closerThan(placed, 64)`: strictly within 64 blocks.
    #[test]
    fn range() {
        assert!(in_range([0, 0, 0], [63, 0, 0]));
        assert!(!in_range([0, 0, 0], [64, 0, 0]));
        assert!(!in_range([0, 0, 0], [40, 40, 40]));
    }

    #[test]
    fn positions() {
        assert_eq!(read_block_pos(Some(&block_pos_tag([1, -2, 3]))), [1, -2, 3]);
        let mut legacy = Compound::new();
        legacy.insert("X".into(), Tag::Int(4));
        legacy.insert("Y".into(), Tag::Int(5));
        legacy.insert("Z".into(), Tag::Int(-6));
        assert_eq!(read_block_pos(Some(&Tag::Compound(legacy))), [4, 5, -6]);
        let mut nbt = Compound::new();
        nbt.insert(TARGET_OFFSET.into(), block_pos_tag([0, 2, -1]));
        assert_eq!(target_pos([10, 64, 10], &nbt), [10, 66, 9]);
    }
}
