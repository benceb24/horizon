//! The frogport (`FrogportBlockEntity`, `PackagePortBlockEntity`, `PackagePortTarget`
//! `ChainConveyorFrogportTarget`, `PackagePortAutomationInventoryWrapper`, `FrogportSounds`).
//!
//! Storage: the block entity's container (18 slots, saved by the game as `Items`) is Create's
//! `Inventory`; the menu shows it. The rest is Create's keys: `Target`, `AddressFilter`,
//! `AcceptsPackages`, `PlacedYaw`, `AnimatedPackage`, `Deposit`, `FailedLastExport`, `Goggles`.
//!
//! Create's `LerpedFloat` animations are game times here (clients don't tick block entities):
//! `HorizonAnim` (the catch or deposit started, chasing 0.1 a tick), `HorizonAnticipate` (a
//! package is near) and `HorizonOpenAt`/`HorizonOpen` (the menu opened or closed, chasing 0.35).
//! Sounds play on the server where Create plays them on the client.

use mod_api::{
    BlockEntityPart, BlockEntitySubmitEvent, BlockEntityTickEvent, BlockEntityTicksEvent, BlockEntityUpdateTagEvent,
    BlockPart, ClientHost, Compound, Direction, Host, InteractionResult, ItemResource, ItemStack, LevelRef,
    MenuSlotRulesEvent, PlayerRef, ResourceHandler, Screen, ScreenDrawEvent, ScreenEvent, ServerHost, Tag, Transaction,
};

use super::chain::{self, Pos, pos_tag, read_pos};
use super::conveyor;
use crate::kinetics::world::{bool_tag, f32_tag, get_bool, get_f32};
use crate::packages::boxes::package;

pub const BLOCK: &str = "create:package_frogport";
pub const MENU: &str = "create:package_port";
pub const SLOTS: usize = 18;
/// `packagePortRange`.
pub const RANGE: f64 = 5.0;

pub const TARGET: &str = "Target";
pub const ADDRESS: &str = "AddressFilter";
pub const ACCEPTS: &str = "AcceptsPackages";
pub const YAW: &str = "PlacedYaw";
pub const ANIMATED: &str = "AnimatedPackage";
pub const DEPOSIT: &str = "Deposit";
pub const FAILED: &str = "FailedLastExport";
pub const GOGGLES: &str = "Goggles";
pub const ANIM: &str = "HorizonAnim";
pub const EXPORTED: &str = "HorizonExported";
pub const ANTICIPATE: &str = "HorizonAnticipate";
pub const OPEN: &str = "HorizonOpen";
pub const OPEN_AT: &str = "HorizonOpenAt";

/// `ChainConveyorFrogportTarget`: the conveyor (`relative_pos`, from the port), the point on its
/// wheel or chain, and whether it was set while the conveyor turned backwards.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub relative: Pos,
    pub chain_pos: f32,
    pub connection: Option<Pos>,
    pub flipped: bool,
}

impl Target {
    pub fn read(nbt: &Compound) -> Option<Target> {
        let Some(Tag::Compound(t)) = nbt.get(&TARGET.into()) else { return None };
        match t.get(&"type".into()) {
            Some(Tag::String(s)) if s.to_string_lossy() == "create:chain_conveyor" => {}
            _ => return None,
        }
        Some(Target {
            relative: read_pos(t.get(&"relative_pos".into()))?,
            chain_pos: get_f32(t, "chain_pos"),
            connection: read_pos(t.get(&"connection".into())),
            flipped: get_bool(t, "flipped"),
        })
    }

    pub fn tag(&self) -> Tag {
        let mut t = Compound::new();
        t.insert("type".into(), Tag::String("create:chain_conveyor".into()));
        t.insert("relative_pos".into(), pos_tag(self.relative));
        t.insert("chain_pos".into(), f32_tag(self.chain_pos));
        if let Some(c) = self.connection {
            t.insert("connection".into(), pos_tag(c));
        }
        t.insert("flipped".into(), bool_tag(self.flipped));
        Tag::Compound(t)
    }

    pub fn conveyor(&self, port: Pos) -> Pos {
        add(port, self.relative)
    }
}

fn add(a: Pos, b: Pos) -> Pos {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn string(nbt: &Compound, key: &str) -> String {
    match nbt.get(&key.into()) {
        Some(Tag::String(s)) => s.to_string_lossy(),
        _ => String::new(),
    }
}

fn long(nbt: &Compound, key: &str) -> Option<i64> {
    match nbt.get(&key.into()) {
        Some(Tag::Long(v)) => Some(*v),
        _ => None,
    }
}

/// `getFilterString`: the address filter, or None while the port only sends.
pub fn filter(nbt: &Compound) -> Option<String> {
    let accepts = !nbt.contains_key(&ACCEPTS.into()) || get_bool(nbt, ACCEPTS);
    accepts.then(|| string(nbt, ADDRESS))
}

pub fn is_port(host: &dyn Host, level: LevelRef, pos: Pos) -> bool {
    level.block(host, pos).is_some_and(|b| b.id(host) == BLOCK)
}

fn animating(nbt: &Compound) -> bool {
    nbt.contains_key(&ANIM.into())
}

/// `isBackedUp`, from outside the port's tick.
fn backed_up(host: &dyn Host, level: LevelRef, pos: Pos) -> bool {
    let Some(e) = host.block_entity(level, pos) else { return true };
    (0..SLOTS as u32).all(|i| e.item_slot(host, i).ok().flatten().is_some())
}

/// `ChainConveyorBlockEntity.exportToPort`: the port at `pos` catches the package unless it is
/// busy or full (`startAnimation(box, false)`).
pub fn catch(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, item: &Compound) -> bool {
    if !is_port(&*host, level, pos) {
        return false;
    }
    let Some(data) = host.block_entity(level, pos).and_then(|e| e.data(&*host)) else { return false };
    if animating(&data) || backed_up(&*host, level, pos) {
        return false;
    }
    let time = level.game_time(&*host).unwrap_or(0);
    let mut write = Compound::new();
    write.insert(ANIM.into(), Tag::Long(time));
    write.insert(ANIMATED.into(), Tag::Compound(item.clone()));
    write.insert(DEPOSIT.into(), bool_tag(false));
    write.insert(EXPORTED.into(), bool_tag(false));
    let Some(e) = host.block_entity(level, pos) else { return false };
    if e.merge_data(host, write).is_err() {
        return false;
    }
    crate::fx::play_at_block(host, level, crate::fx::sounds::FROGPORT_OPEN, pos, 0.5, 1.0);
    crate::fx::play_at_block(host, level, crate::fx::sounds::FROGPORT_CATCH, pos, 1.0, 1.0);
    crate::features::shared().kinetics.sync(level.dimension_id(), pos);
    true
}

/// `sendAnticipate`: a package coming its way opens the frog's mouth (when it has room).
pub fn anticipate(host: &mut dyn ServerHost, level: LevelRef, pos: Pos) {
    if !is_port(&*host, level, pos) {
        return;
    }
    let Some(data) = host.block_entity(level, pos).and_then(|e| e.data(&*host)) else { return };
    let time = level.game_time(&*host).unwrap_or(0);
    if animating(&data) || long(&data, ANTICIPATE).is_some_and(|t| time - t < 10 && time >= t) {
        return;
    }
    if backed_up(&*host, level, pos) {
        return;
    }
    let mut write = Compound::new();
    write.insert(ANTICIPATE.into(), Tag::Long(time));
    if let Some(e) = host.block_entity(level, pos) {
        let _ = e.merge_data(host, write);
    }
    crate::features::shared().kinetics.sync(level.dimension_id(), pos);
}

/// `ChainConveyorFrogportTarget.export`.
fn export(host: &mut dyn ServerHost, level: LevelRef, port: Pos, t: &Target, item: Option<Compound>) -> bool {
    let at = t.conveyor(port);
    let Some((c, data)) = conveyor::load(&*host, level, at) else { return false };
    if t.connection.is_some_and(|off| !c.connections.contains(&off)) {
        return false;
    }
    match item {
        None => {
            get_f32(&data, crate::kinetics::world::SPEED) != 0.0 && conveyor::can_accept_for(&*host, level, at, t.connection)
        }
        Some(item) => conveyor::hang(host, level, at, t.connection, t.chain_pos, item),
    }
}

/// `ChainConveyorFrogportTarget.register`: the port tells the conveyor where it takes
/// packages, swapping to the chain's other end when the conveyor now turns the other way.
fn register(host: &mut dyn ServerHost, level: LevelRef, port: Pos, t: &mut Target, filter: Option<&str>) -> bool {
    let mut changed = false;
    let mut at = t.conveyor(port);
    let Some((c, data)) = conveyor::load(&*host, level, at) else { return false };
    let speed = get_f32(&data, crate::kinetics::world::SPEED);
    if let Some(off) = t.connection
        && (speed < 0.0) != t.flipped
    {
        conveyor::deregister_port(level, at, neg(t.relative), filter);
        let other = add(at, off);
        if !conveyor::is_conveyor(&*host, level, other) {
            return false;
        }
        let reversed = conveyor::reversed_now(&data, c.reversed);
        let s = chain::stats(at, off, reversed);
        t.chain_pos = s.length - t.chain_pos;
        t.connection = Some(chain::neg(off));
        t.flipped = !t.flipped;
        t.relative = [other[0] - port[0], other[1] - port[1], other[2] - port[2]];
        at = other;
        changed = true;
    }
    let ok = match t.connection {
        None => true,
        Some(off) => conveyor::load(&*host, level, at).is_some_and(|(o, _)| o.connections.contains(&off)),
    };
    if ok && let Some(filter) = filter {
        conveyor::register_port(
            level,
            at,
            neg(t.relative),
            conveyor::Port { chain_pos: t.chain_pos, connection: t.connection, filter: filter.to_owned() },
        );
    }
    changed
}

fn neg(p: Pos) -> Pos {
    chain::neg(p)
}

/// The players with this port's menu open (`openTracker.openCount`).
fn open_count(host: &dyn Host, level: LevelRef, pos: Pos) -> usize {
    let dim = level.dimension_id();
    level
        .online_players(host)
        .unwrap_or_default()
        .into_iter()
        .filter(|p| open_by(host, *p).is_some_and(|(d, q)| d == dim && q == pos))
        .count()
}

pub fn open_by(host: &dyn Host, player: PlayerRef) -> Option<(String, Pos)> {
    let menu = player.container_menu(host)?;
    if menu.kind(host).flatten().as_deref() != Some(MENU) {
        return None;
    }
    match menu.slot_backing(host, 0)? {
        mod_api::MenuSlotBacking::BlockEntity { level, pos, .. } => Some((level.dimension_id().to_owned(), pos)),
        _ => None,
    }
}

/// The frogport's block entity.
pub struct PortEntity;

#[mod_api::horizon_part]
impl BlockPart for PortEntity {
    fn has_analog_output(&self, _level: &dyn mod_api::LevelHost, event: &mut mod_api::HasAnalogOutputEvent) {
        event.output = true;
    }

    /// `FrogportBlock.useItemOn` / `use`: goggles go on the frog; the rest opens the menu.
    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut mod_api::UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        let held = click.stack.map(|s| s.item().id(&*host));
        if held.as_deref() != Some("create:goggles") || click.hand != mod_api::Hand::Main {
            return None;
        }
        let level = host.level(click.dimension.key().id())?;
        let data = host.block_entity(level, click.pos)?.data(&*host)?;
        if get_bool(&data, GOGGLES) {
            return None;
        }
        let mut write = Compound::new();
        write.insert(GOGGLES.into(), bool_tag(true));
        let _ = host.block_entity(level, click.pos)?.merge_data(host, write);
        let at = click.pos.map(|v| f64::from(v) + 0.5);
        let _ = level.play_sound(host, "minecraft:item.armor.equip_gold", at, mod_api::SoundSource::Blocks, 0.5, 1.0);
        crate::features::shared().kinetics.sync(level.dimension_id(), click.pos);
        Some(InteractionResult::Success)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for PortEntity {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let Some(level) = host.level(host.dimension()) else { return };
        let pos = event.pos;
        let entity = &mut *event.entity;
        let changed = tick(host, level, pos, &mut entity.nbt, &mut entity.items);
        if !changed {
            *event.reply = mod_api::BlockEntityTickReply::Unchanged;
        }
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        Some(event.entity.nbt.clone())
    }

    /// `getRenderBoundingBox`: up to its target (in reach).
    fn block_entity_render_bounding_box(&self, _host: &dyn ClientHost, event: &mut mod_api::BlockEntityRenderBoundingBoxEvent<'_>) {
        let r = RANGE as f32 + 1.0;
        for i in 0..3 {
            event.bounds[i] = event.bounds[i].min(-r);
            event.bounds[i + 3] = event.bounds[i + 3].max(1.0 + r);
        }
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        super::render::draw_port(host, event.pos, &event.entity.nbt, &mut *event.draw);
    }

    /// `destroy`: the package in its mouth drops (the container's own slots drop as the game
    /// drops containers). The conveyor forgets the port on its next tick, and its route times out.
    fn pre_remove_side_effects(&self, _level: &mut dyn mod_api::LevelRandomHost, event: &mut mod_api::PreRemoveSideEffectsEvent<'_>) {
        let nbt = &event.entity.nbt;
        if !get_bool(nbt, EXPORTED) {
            event.drops.extend(package::load_known(nbt.get(&ANIMATED.into())));
        }
    }

    /// `PackagePortMenu` and `PackagePortScreen.init`: 2 rows of 9 at (27, 9), the player's
    /// inventory at (38, 108); the address field sits on the header above the window.
    fn screen(&self, _host: &dyn Host, _event: &mut ScreenEvent<'_>) -> Option<Screen> {
        let bg = crate::ui::textures::FROGPORT_BG;
        let player = crate::ui::textures::PLAYER_INVENTORY;
        let mut slots = Vec::with_capacity(SLOTS);
        for row in 0..2 {
            for col in 0..9 {
                slots.push(Some([27.0 + col as f32 * 18.0, 9.0 + row as f32 * 18.0]));
            }
        }
        Some(Screen {
            width: bg.w,
            height: bg.h + player.h,
            slots,
            inventory_x: 38.0,
            inventory_y: 108.0,
            own_labels: true,
            own_background: true,
            recipe_book: None,
            recipe_book_toggle: None,
        })
    }

    fn screen_draw(&self, host: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        super::screen::draw_background(host, event);
    }
}

/// The port's tick; true when it changed.
fn tick(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, nbt: &mut Compound, items: &mut Vec<Option<ItemStack>>) -> bool {
    if items.len() < SLOTS {
        items.resize(SLOTS, None);
    }
    let time = level.game_time(&*host).unwrap_or(0);
    let before = (nbt.clone(), items.clone());
    let mut sync = false;

    // The menu opening and closing (`manualOpenAnimationProgress`, `onOpenedManually`, `close`).
    let open = open_count(&*host, level, pos) > 0;
    if open != get_bool(nbt, OPEN) {
        nbt.insert(OPEN.into(), bool_tag(open));
        nbt.insert(OPEN_AT.into(), Tag::Long(time));
        if open {
            crate::fx::play_at_block(host, level, crate::fx::sounds::FROGPORT_OPEN, pos, 0.5, 1.0);
        } else {
            let pitch = 1.25 + (time.rem_euclid(16) as f32 / 16.0) * 0.25;
            crate::fx::play_at_block(host, level, crate::fx::sounds::FROGPORT_CLOSE, pos, 1.0, pitch);
        }
        sync = true;
    }

    let mut target = Target::read(nbt);

    // The catch or deposit (`tick` with `isAnimationInProgress`).
    if let Some(start) = long(nbt, ANIM) {
        let value = ((time - start) as f32 * 0.1).clamp(0.0, 1.0);
        let prev = ((time - 1 - start) as f32 * 0.1).clamp(0.0, 1.0);
        let deposit = get_bool(nbt, DEPOSIT);
        let item = match nbt.get(&ANIMATED.into()) {
            Some(Tag::Compound(c)) => Some(c.clone()),
            _ => None,
        };
        if deposit {
            if prev < 0.2 && value >= 0.2
                && let Some(t) = &target
                && let Some(at) = conveyor::point(&*host, level, t.conveyor(pos), t.chain_pos, t.connection)
            {
                let _ = level.play_sound(host, "minecraft:block.chain.step", at, mod_api::SoundSource::Blocks, 0.25, 1.2);
            }
            if value > 0.5 && !get_bool(nbt, EXPORTED) {
                if let Some(item) = item.clone() {
                    let sent = target.as_ref().is_some_and(|t| export(host, level, pos, t, Some(item.clone())));
                    if !sent {
                        drop_item(host, level, pos, &item);
                    }
                }
                nbt.insert(EXPORTED.into(), bool_tag(true));
                sync = true;
            }
        }
        if value >= 1.0 {
            if !deposit && let Some(item) = item {
                if let Some(stack) = package::load(&*host, Some(&Tag::Compound(item.clone()))) {
                    if let Some(left) = package::insert_stacked(&*host, items, stack) {
                        let _ = level.pop_resource(host, pos, left);
                    }
                }
            }
            for k in [ANIM, ANIMATED, DEPOSIT, EXPORTED, ANTICIPATE] {
                nbt.remove(&k.into());
            }
            sync = true;
        }
    }

    // `lazyTick` (every 10 ticks, staggered by position).
    let seed = (pos[0].wrapping_mul(31) ^ pos[1].wrapping_mul(17) ^ pos[2].wrapping_mul(7)) as i64;
    if (time + seed).rem_euclid(10) == 0 {
        let f = filter(nbt);
        if let Some(t) = target.as_mut()
            && register(host, level, pos, t, f.as_deref())
        {
            nbt.insert(TARGET.into(), t.tag());
            sync = true;
        }
        if !animating(nbt) {
            let was = get_bool(nbt, FAILED);
            let failed = push_below(host, level, pos, items, f.as_deref());
            if failed != was {
                if failed {
                    nbt.insert(FAILED.into(), Tag::Byte(1));
                } else {
                    nbt.remove(&FAILED.into());
                }
                sync = true;
            }
            if let Some(t) = &target
                && let Some(item) = pull(host, level, pos, t, items, f.as_deref())
            {
                nbt.insert(ANIM.into(), Tag::Long(time));
                nbt.insert(ANIMATED.into(), Tag::Compound(item));
                nbt.insert(DEPOSIT.into(), bool_tag(true));
                nbt.insert(EXPORTED.into(), bool_tag(false));
                crate::fx::play_at_block(host, level, crate::fx::sounds::FROGPORT_OPEN, pos, 0.5, 1.0);
                crate::fx::play_at_block(host, level, crate::fx::sounds::FROGPORT_DEPOSIT, pos, 1.0, 1.0);
                sync = true;
            }
        }
    }

    if sync {
        crate::features::shared().kinetics.sync(level.dimension_id(), pos);
    }
    (nbt.clone(), items.clone()) != before
}

fn drop_item(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, item: &Compound) {
    if let Some(stack) = package::load(&*host, Some(&Tag::Compound(item.clone()))) {
        let _ = level.pop_resource(host, pos, stack);
    }
}

/// `tryPushingToAdjacentInventories`: one of each package the port may hand out goes into the
/// inventory below; true when one didn't fit (`failedLastExport`).
fn push_below(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, items: &mut [Option<ItemStack>], filter: Option<&str>) -> bool {
    let below = [pos[0], pos[1] - 1, pos[2]];
    if items.iter().all(|s| s.is_none()) || is_port(&*host, level, below) || host.block_entity(level, below).is_none() {
        return false;
    }
    if !crate::logistics::inventory::has_items(host, level, below, Some(Direction::Up)) {
        return false;
    }
    let mut failed = false;
    for slot in items.iter_mut() {
        let Some(stack) = slot.clone() else { continue };
        if !may_extract(&*host, &stack, filter) {
            continue;
        }
        let mut one = stack.clone();
        let _ = one.set_count(1);
        match crate::logistics::inventory::insert(host, level, below, Some(Direction::Up), one) {
            None => *slot = stack.shrink(1),
            Some(_) => failed = true,
        }
    }
    failed
}

/// `PackagePortAutomationInventoryWrapper.extractItem`: only packages for this port leave it.
fn may_extract(host: &dyn Host, stack: &ItemStack, filter: Option<&str>) -> bool {
    package::is_package(host, stack) && filter.is_some_and(|f| package::match_address(&package::address(stack), f))
}

/// `insertItem`: packages not for this port come in.
fn may_insert(host: &dyn Host, stack: &ItemStack, filter: Option<&str>) -> bool {
    package::is_package(host, stack) && !filter.is_some_and(|f| package::match_address(&package::address(stack), f))
}

/// `tryPullingFromOwnAndAdjacentInventories`: a package not for this port, from its own slots
/// or the inventory below, starts its way onto the chain.
fn pull(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    t: &Target,
    items: &mut [Option<ItemStack>],
    filter: Option<&str>,
) -> Option<Compound> {
    if !export(host, level, pos, t, None) {
        return None;
    }
    // `tryPullingFrom(inventory)`.
    for slot in items.iter_mut() {
        let Some(stack) = slot.clone() else { continue };
        let ok = package::is_package(&*host, &stack)
            && filter.is_none_or(|f| !package::match_address(&package::address(&stack), f));
        if !ok {
            continue;
        }
        let mut one = stack.clone();
        let _ = one.set_count(1);
        let saved = one.to_nbt(&*host)?;
        *slot = stack.shrink(1);
        return Some(saved);
    }
    let below = [pos[0], pos[1] - 1, pos[2]];
    if is_port(&*host, level, below) || host.block_entity(level, below).is_none() {
        return None;
    }
    let packager = level.block(&*host, below).is_some_and(|b| {
        let id = b.id(&*host);
        id == crate::packages::boxes::packager::PACKAGER || id == crate::packages::boxes::packager::REPACKAGER
    });
    let filter = filter.map(str::to_owned);
    let taken = crate::logistics::inventory::extract(host, level, below, Some(Direction::Up), 1, move |h, s| {
        package::is_package(h, s)
            && (filter.is_none() || packager || !package::match_address(&package::address(s), filter.as_deref().unwrap_or("")))
    })?;
    taken.to_nbt(&*host)
}

/// `itemHandler`: the port's slots as automation sees them.
pub struct PortItems {
    pub level: LevelRef,
    pub pos: Pos,
}

impl PortItems {
    fn slot(&self, host: &dyn Host, index: usize) -> Option<ItemStack> {
        host.block_entity(self.level, self.pos)?.item_slot(host, index as u32).ok().flatten()
    }
    fn filter(&self, host: &dyn Host) -> Option<String> {
        host.block_entity(self.level, self.pos)?.data(host).and_then(|d| filter(&d))
    }
    fn set(&self, host: &mut dyn ServerHost, tx: &Transaction, index: usize, stack: Option<ItemStack>) -> bool {
        let Some(e) = host.block_entity(self.level, self.pos) else { return false };
        e.set_item_slot(host, tx, index as u32, stack).is_ok()
    }
}

impl ResourceHandler<ItemResource> for PortItems {
    fn size(&self, _host: &mut dyn ServerHost) -> usize {
        SLOTS
    }
    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<ItemResource> {
        self.slot(&*host, index).map(|s| ItemResource::of(&s))
    }
    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        self.slot(&*host, index).map_or(0, |s| s.count())
    }
    fn capacity(&self, host: &mut dyn ServerHost, _index: usize, resource: &ItemResource) -> u32 {
        host.max_stack_size(resource.item()).unwrap_or(64)
    }
    fn is_valid(&self, host: &mut dyn ServerHost, _index: usize, resource: &ItemResource) -> bool {
        package::is_package(&*host, resource.as_stack())
    }
    fn insert(&self, host: &mut dyn ServerHost, tx: &Transaction, index: usize, resource: &ItemResource, amount: u32) -> u32 {
        let f = self.filter(&*host);
        if !may_insert(&*host, resource.as_stack(), f.as_deref()) {
            return 0;
        }
        let cap = self.capacity(host, index, resource);
        let have = self.slot(&*host, index);
        let (count, went) = match &have {
            None => (0, amount.min(cap)),
            Some(s) if resource.matches(s) => (s.count(), amount.min(cap.saturating_sub(s.count()))),
            Some(_) => return 0,
        };
        if went == 0 {
            return 0;
        }
        let Some(stack) = resource.to_stack(count + went) else { return 0 };
        if self.set(host, tx, index, Some(stack)) { went } else { 0 }
    }
    fn extract(&self, host: &mut dyn ServerHost, tx: &Transaction, index: usize, resource: &ItemResource, amount: u32) -> u32 {
        let Some(have) = self.slot(&*host, index) else { return 0 };
        if !resource.matches(&have) {
            return 0;
        }
        let f = self.filter(&*host);
        if !may_extract(&*host, &have, f.as_deref()) {
            return 0;
        }
        let took = amount.min(have.count());
        let rest = (have.count() > took).then(|| resource.to_stack(have.count() - took)).flatten();
        if self.set(host, tx, index, rest) { took } else { 0 }
    }
}

/// `PackagePortMenu`'s slots: packages only (`SmartInventory` with `isPackage`).
pub struct PortMenu;

#[mod_api::horizon_part]
impl mod_api::MenuPart for PortMenu {
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.container != mod_api::MenuContainer::Main || event.slot >= SLOTS {
            return;
        }
        event.may_place &= package::is_package(host, event.stack);
    }
}

/// `PackagePortConfigurationPacket`: the screen's address and send/receive choice.
pub fn configure(host: &mut dyn ServerHost, player: PlayerRef, pos: Pos, address: &str, accepts: bool) {
    let Some(level) = player.entity().level(&*host) else { return };
    if crate::packages::shop::postbox::is_postbox(&*host, level, pos) {
        return crate::packages::shop::postbox::configure(host, player, pos, address, accepts);
    }
    if !is_port(&*host, level, pos) {
        return;
    }
    let Some(at) = player.entity().position(&*host) else { return };
    let centre = pos.map(|v| f64::from(v) + 0.5);
    if (0..3).map(|i| (at[i] - centre[i]).powi(2)).sum::<f64>() > 20.0 * 20.0 {
        return;
    }
    let Some(data) = host.block_entity(level, pos).and_then(|e| e.data(&*host)) else { return };
    let address: String = address.chars().take(25).collect();
    let old = filter(&data);
    if string(&data, ADDRESS) == address && filter(&data).is_some() == accepts {
        return;
    }
    // `filterChanged`: the old route goes, the new one registers.
    if let Some(t) = Target::read(&data) {
        conveyor::deregister_port(level, t.conveyor(pos), neg(t.relative), old.as_deref());
    }
    let mut write = Compound::new();
    write.insert(ADDRESS.into(), Tag::String(address.as_str().into()));
    write.insert(ACCEPTS.into(), bool_tag(accepts));
    if let Some(e) = host.block_entity(level, pos) {
        let _ = e.merge_data(host, write);
    }
    if let Some(mut t) = Target::read(&data) {
        let f = accepts.then_some(address.as_str());
        if register(host, level, pos, &mut t, f) {
            let mut write = Compound::new();
            write.insert(TARGET.into(), t.tag());
            if let Some(e) = host.block_entity(level, pos) {
                let _ = e.merge_data(host, write);
            }
        }
    }
    crate::features::shared().kinetics.sync(level.dimension_id(), pos);
}

/// `FrogportBlock.setPlacedBy` and `PackagePortPlacementPacket`: the frog faces away from the
/// player (rounded to 11.25°), and takes the chain point its placer picked when it is in
/// reach.
pub fn placed(host: &dyn Host, level: LevelRef, pos: Pos, player: PlayerRef, pending: Option<(Pos, f32, Option<Pos>)>) -> Compound {
    let mut write = Compound::new();
    if let Some(at) = player.entity().position(&*host) {
        let dx = f64::from(pos[0]) + 0.5 - at[0];
        let dz = f64::from(pos[2]) + 0.5 - at[2];
        let yaw = (dx.atan2(dz).to_degrees() as f32 / 11.25).round() * 11.25;
        write.insert(YAW.into(), f32_tag(yaw));
    }
    write.insert(ACCEPTS.into(), bool_tag(true));
    write.insert(ADDRESS.into(), Tag::String("".into()));
    if let Some((conv, chain_pos, connection)) = pending {
        let point = conveyor::point(&*host, level, conv, chain_pos, connection);
        let bottom = [f64::from(pos[0]) + 0.5, f64::from(pos[1]), f64::from(pos[2]) + 0.5];
        let ok = point.is_some_and(|p| {
            let d = (0..3).map(|i| (p[i] - bottom[i]).powi(2)).sum::<f64>().sqrt();
            p[1] >= bottom[1] && d <= RANGE + 2.0
        });
        if ok {
            // `setup`: flipped while the conveyor turns backwards.
            let flipped = conveyor::load(&*host, level, conv)
                .is_some_and(|(_, d)| get_f32(&d, crate::kinetics::world::SPEED) < 0.0);
            let t = Target {
                relative: [conv[0] - pos[0], conv[1] - pos[1], conv[2] - pos[2]],
                chain_pos,
                connection,
                flipped,
            };
            write.insert(TARGET.into(), t.tag());
        }
    }
    write
}

/// Writes what [`placed`] worked out, once the frogport's block entity exists.
pub fn apply_placed(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, write: Compound) {
    if let Some(e) = host.block_entity(level, pos) {
        let _ = e.merge_data(host, write);
    }
    crate::features::shared().kinetics.sync(level.dimension_id(), pos);
}

/// `validateDiff`: why a frogport at `placed` can't reach `target` (None: it can).
pub fn validate(target: [f64; 3], placed: Pos) -> Option<&'static str> {
    let source = [f64::from(placed[0]) + 0.5, f64::from(placed[1]), f64::from(placed[2]) + 0.5];
    let diff = [target[0] - source[0], target[1] - source[1], target[2] - source[2]];
    if diff[1] < 0.0 {
        return Some("create.package_port.cannot_reach_down");
    }
    if (diff[0] * diff[0] + diff[1] * diff[1] + diff[2] * diff[2]).sqrt() > RANGE {
        return Some("create.package_port.too_far");
    }
    None
}

/// The yaw the frog faces (`getYaw`): towards its target, else where it was placed.
pub fn yaw(port: Pos, nbt: &Compound, target_point: Option<[f64; 3]>) -> f32 {
    match target_point {
        Some(p) => {
            let dx = p[0] - (f64::from(port[0]) + 0.5);
            let dz = p[2] - (f64::from(port[2]) + 0.5);
            (dx.atan2(dz).to_degrees() as f32) + 180.0
        }
        None => get_f32(nbt, YAW),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reach_rules_follow_create() {
        // A point 3 blocks up and 2 across is in reach; below the frog's feet or past 5 is not.
        assert_eq!(validate([2.5, 3.0, 0.5], [0, 0, 0]), None);
        assert_eq!(validate([0.5, -0.5, 0.5], [0, 0, 0]), Some("create.package_port.cannot_reach_down"));
        assert_eq!(validate([6.0, 0.5, 0.5], [0, 0, 0]), Some("create.package_port.too_far"));
    }

    #[test]
    fn target_round_trips_through_nbt() {
        let t = Target { relative: [1, 2, -3], chain_pos: 4.5, connection: Some([5, 0, 0]), flipped: true };
        let mut nbt = Compound::new();
        nbt.insert(TARGET.into(), t.tag());
        assert_eq!(Target::read(&nbt), Some(t));
    }
}
