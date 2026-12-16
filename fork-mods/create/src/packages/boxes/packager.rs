//! The packager and the re-packager (`PackagerBlockEntity`, `PackagerItemHandler`,
//! `RepackagerBlockEntity`, `PackageRepackageHelper`, the unpacking handlers).
//!
//! A packager faces away from the inventory it works on (`FACING`; the inventory is behind it).
//! Powered (a rising edge, then every lazy tick while powered) it packs up to 9 stacks of that
//! inventory into a package, addressed from a sign on any side, and holds it (`HeldBox`) until a
//! funnel, chute, arm or player takes it. A package put into it (its item handler, or a click)
//! is unpacked into the inventory, if all of it fits. A re-packager packs the fragments of one
//! logistics order back into whole packages, and passes other packages through as they are.
//!
//! Block entity data, Create's keys (`read`/`write`):
//!
//! | Key | |
//! |---|---|
//! | `Active` | redstone powered (`redstonePowered`) |
//! | `AnimationTicks`, `AnimationInward` | the tray animation (20 ticks, inward when unpacking) |
//! | `SignAddress` | the address read from a sign |
//! | `HeldBox` | the package waiting to be taken (`{}` for none) |
//! | `InsertedBox` | the package last unpacked, drawn going in (`previouslyUnwrapped`) |
//! | `QueuedExitingPackages` | packages made while one was held (`[{item_stack, count}]`) |
//!
//! The port adds `HorizonAnimStart` (game time the animation started, for clients to draw it),
//! `HorizonCooldown` (`buttonCooldown`, not saved by Create) and `HorizonLazy` (the lazy tick
//! counter).
//!
//! For later packages: [`queue`] sends a list of [`Request`]s (`attemptToSend(queuedRequests)`),
//! [`summary`] reads what the packager's inventory holds (`getAvailableItems`), and
//! [`is_too_busy`] is `isTooBusyFor`.

use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::{
    Compound, Direction, Host, HostTransaction, ITEMS, ItemResource, ItemStack, LevelRef, ResourceHandler,
    ServerHost, Tag, Transaction,
};

use super::package;
use super::summary::{Big, OrderContext, Summary, same};
use crate::fx;
use crate::kinetics::geometry::Dir;

pub const PACKAGER: &str = "create:packager";
pub const REPACKAGER: &str = "create:repackager";

/// `PackagerBlockEntity.CYCLE`: one tray animation.
pub const CYCLE: i32 = 20;
/// `SmartBlockEntity`'s default lazy tick rate.
const LAZY_RATE: i32 = 10;

const ACTIVE: &str = "Active";
const INWARD: &str = "AnimationInward";
const TICKS: &str = "AnimationTicks";
const SIGN: &str = "SignAddress";
const HELD: &str = "HeldBox";
const INSERTED: &str = "InsertedBox";
const QUEUED: &str = "QueuedExitingPackages";
pub const ANIM_START: &str = "HorizonAnimStart";
const COOLDOWN: &str = "HorizonCooldown";
const LAZY: &str = "HorizonLazy";

/// One item kind a logistics order wants from this packager (`PackagingRequest`).
#[derive(Clone, Debug)]
pub struct Request {
    pub item: ItemStack,
    pub count: i32,
    pub address: String,
    pub link_index: i32,
    pub final_link: bool,
    /// The fragment counter carried from request to request of one link (`packageCounter`).
    pub package_counter: i32,
    pub order_id: i32,
    /// `PackageOrderWithCrafts`, as its NBT.
    pub context: Option<Tag>,
}

/// A packager's state (`PackagerBlockEntity` fields).
#[derive(Clone, Debug, Default)]
pub struct Packager {
    pub active: bool,
    pub inward: bool,
    pub anim: i32,
    pub anim_start: i64,
    pub sign_address: String,
    pub held: Option<ItemStack>,
    pub inserted: Option<ItemStack>,
    pub queue: Vec<Big>,
    pub cooldown: i32,
    pub lazy: i32,
}

fn flag(c: &Compound, k: &str) -> bool {
    matches!(c.get(&k.into()), Some(Tag::Byte(b)) if *b != 0)
}

fn int(c: &Compound, k: &str) -> i32 {
    match c.get(&k.into()) {
        Some(Tag::Int(i)) => *i,
        _ => 0,
    }
}

fn string(c: &Compound, k: &str) -> String {
    match c.get(&k.into()) {
        Some(Tag::String(s)) => s.to_string_lossy(),
        _ => String::new(),
    }
}

impl Packager {
    pub fn load(host: &dyn Host, c: &Compound) -> Packager {
        Packager {
            active: flag(c, ACTIVE),
            inward: flag(c, INWARD),
            anim: int(c, TICKS),
            anim_start: match c.get(&ANIM_START.into()) {
                Some(Tag::Long(l)) => *l,
                _ => 0,
            },
            sign_address: string(c, SIGN),
            held: package::load(host, c.get(&HELD.into())),
            inserted: package::load(host, c.get(&INSERTED.into())),
            queue: super::summary::load_list(host, c.get(&QUEUED.into())),
            cooldown: int(c, COOLDOWN),
            lazy: int(c, LAZY),
        }
    }

    pub fn save(&self, host: &dyn Host, c: &mut Compound) {
        c.insert(ACTIVE.into(), Tag::Byte(self.active as i8));
        c.insert(INWARD.into(), Tag::Byte(self.inward as i8));
        c.insert(TICKS.into(), Tag::Int(self.anim));
        c.insert(ANIM_START.into(), Tag::Long(self.anim_start));
        c.insert(SIGN.into(), Tag::String(self.sign_address.as_str().into()));
        c.insert(HELD.into(), package::save(host, self.held.as_ref()));
        c.insert(INSERTED.into(), package::save(host, self.inserted.as_ref()));
        c.insert(QUEUED.into(), super::summary::save_list(host, &self.queue));
        c.insert(COOLDOWN.into(), Tag::Int(self.cooldown));
        c.insert(LAZY.into(), Tag::Int(self.lazy));
    }

    /// `getAnalogOutputSignal`: 15 while it holds a package or animates.
    pub fn analog(&self) -> i32 {
        if self.held.is_some() || self.anim != 0 { 15 } else { 0 }
    }

    fn start_animation(&mut self, now: i64, inward: bool) {
        self.inward = inward;
        self.anim = CYCLE;
        self.anim_start = now;
    }
}

/// Where a packager is and what it is.
#[derive(Clone, Copy, Debug)]
pub struct At {
    pub level: LevelRef,
    pub pos: [i32; 3],
    pub facing: Dir,
    pub repackager: bool,
}

impl At {
    /// The packager at `pos`, if one is there.
    pub fn of(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<At> {
        let id = level.block(host, pos)?.id(host);
        let repackager = match id.as_str() {
            PACKAGER => false,
            REPACKAGER => true,
            _ => return None,
        };
        let facing = level.block_property(host, pos, "facing").and_then(|f| Dir::parse(&f)).unwrap_or(Dir::Up);
        Some(At { level, pos, facing, repackager })
    }

    /// The inventory it works on (`pos.relative(facing.getOpposite())`).
    pub fn target(&self) -> [i32; 3] {
        let n = self.facing.opposite().normal();
        [self.pos[0] + n[0], self.pos[1] + n[1], self.pos[2] + n[2]]
    }

    /// The side of the target it reaches (`oppositeOfBlockFacing`).
    pub fn side(&self) -> Option<Direction> {
        Some(crate::logistics::funnel::api_dir(self.facing))
    }

    fn powered(&self, host: &dyn Host) -> bool {
        self.level.block_property(host, self.pos, "powered").as_deref() == Some("true")
    }

    fn linked(&self, host: &dyn Host) -> bool {
        self.level.block_property(host, self.pos, "linked").as_deref() == Some("true")
    }

    /// `redstoneModeActive`: a re-packager always, a packager when no stock link is on it.
    pub fn redstone_mode(&self, host: &dyn Host) -> bool {
        self.repackager || !self.linked(host)
    }
}

/// The comparator output of each packager, as last written (`getAnalogOutputSignal` can't read
/// block entity data from where the game asks it).
static OUTPUTS: Mutex<Option<HashMap<(String, [i32; 3]), i32>>> = Mutex::new(None);

fn note_output(at: &At, p: &Packager) {
    let mut o = OUTPUTS.lock().unwrap();
    o.get_or_insert_with(HashMap::new).insert((at.level.dimension_id().to_owned(), at.pos), p.analog());
}

pub fn output(dimension: &str, pos: [i32; 3]) -> i32 {
    OUTPUTS.lock().unwrap().as_ref().and_then(|o| o.get(&(dimension.to_owned(), pos)).copied()).unwrap_or(0)
}

fn now(host: &dyn Host, level: LevelRef) -> i64 {
    level.game_time(host).unwrap_or(0)
}

// --- The inventory behind it. ---

/// `targetInventory.getInventory()`, minus packagers and portable storage interfaces
/// (`supportsBlockEntity`; another packager's handler is a `PackagerItemHandler`).
fn has_target(host: &mut dyn ServerHost, at: &At) -> bool {
    let t = at.target();
    let id = at.level.block(&*host, t).map(|b| b.id(&*host)).unwrap_or_default();
    if matches!(id.as_str(), PACKAGER | REPACKAGER | "create:portable_storage_interface") {
        return false;
    }
    at.level.capability(host, &ITEMS, t, at.side()).is_some()
}

/// `getAvailableItems`: what the inventory behind the packager at `pos` holds (empty without
/// one). A creative crate counts as `INF` of its item (`BottomlessItemHandler`).
pub fn summary(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Summary {
    let mut s = Summary::default();
    let Some(at) = At::of(&*host, level, pos) else { return s };
    if !has_target(host, &at) {
        return s;
    }
    let t = at.target();
    if level.block(&*host, t).is_some_and(|b| b.id(&*host) == "create:creative_crate") {
        if let Some(h) = level.capability(host, &ITEMS, t, at.side())
            && let Some(r) = h.resource(host, 0)
        {
            s.add(&*host, r.as_stack(), super::summary::INF);
        }
        return s;
    }
    let Some(h) = level.capability(host, &ITEMS, t, at.side()) else { return s };
    for i in 0..h.size(host) {
        let n = h.amount(host, i);
        if n == 0 {
            continue;
        }
        if let Some(r) = h.resource(host, i) {
            s.add(&*host, r.as_stack(), n as i32);
        }
    }
    s
}

/// `isTooBusyFor`: player orders wait past 50 queued packages, redstone ones past 20,
/// restocks past 10.
pub fn is_too_busy(host: &dyn Host, level: LevelRef, pos: [i32; 3], limit: usize) -> bool {
    let Some(data) = host.block_entity(level, pos).and_then(|e| e.data(host)) else { return true };
    super::summary::load_list(host, data.get(&QUEUED.into())).len() >= limit
}

// --- Unpacking. ---

/// Puts `items` into the handler at `pos` as `insertItemStacked` would, in `tx`; true when all
/// of it went in.
fn insert_all(host: &mut dyn ServerHost, tx: &Transaction, level: LevelRef, pos: [i32; 3], side: Option<Direction>, items: &[ItemStack]) -> bool {
    let Some(h) = level.capability(host, &ITEMS, pos, side) else { return false };
    let size = h.size(host);
    for stack in items {
        let resource = ItemResource::of(stack);
        let mut left = stack.count();
        for pass in 0..2 {
            for i in 0..size {
                if left == 0 {
                    break;
                }
                let here = h.amount(host, i);
                let same = h.resource(host, i).is_some_and(|r| r == resource);
                if (pass == 0 && here > 0 && same) || (pass == 1 && here == 0) {
                    left -= h.insert(host, tx, i, &resource, left).min(left);
                }
            }
        }
        if left > 0 {
            return false;
        }
    }
    true
}

/// The unpacking handlers (`UnpackingHandler.REGISTRY`): a creative crate voids the items, a
/// mechanical crafter given a recipe's crafting information places them by the pattern
/// (`unpack_into_crafter`, chosen in `unwrap`), and everything else takes them through its item handler (`DefaultUnpackingHandler`; the basin's
/// `packagerMode` only lifts its per-slot item rule, which the port's basin doesn't have).
///
/// Create's own simulation counts free space slot by slot; the port tries the real insertion in
/// a transaction and keeps it only when everything fit (the same answer, without Create's
/// counting quirks).
fn unpack(host: &mut dyn ServerHost, tx: &Transaction, at: &At, items: &[ItemStack]) -> bool {
    let t = at.target();
    let id = at.level.block(&*host, t).map(|b| b.id(&*host)).unwrap_or_default();
    match id.as_str() {
        "create:creative_crate" => true,
        _ => {
            if host.block_entity(at.level, t).is_none() {
                return false;
            }
            insert_all(host, tx, at.level, t, at.side(), items)
        }
    }
}

/// `CrafterUnpackingHandler`: each pattern slot's item goes into the crafter of the connected
/// input at that index (`input.getInventories`, the group in `invOrdering`), one item each, into
/// empty idle uncovered crafters only; anything left over refuses the package.
///
/// It is planned from the crafters' data first and written only for real (the crafter's item
/// handler writes its block entity at once, outside the transaction). Create then calls
/// `checkCompletedRecipe(true)`; the port leaves the start to the crafter's own lazy tick, which
/// starts a chain once every crafter in it holds an item (gaps need covers).
fn unpack_into_crafter(host: &mut dyn ServerHost, at: &At, items: &[ItemStack], context: &OrderContext, simulate: bool) -> bool {
    use crate::processing::crafter::{COVER, INVENTORY, PHASE};
    let t = at.target();
    let Some((pattern, _)) = context.crafts.first() else { return false };
    let members = crate::logistics::more::crafter_input::members(&*host, at.level, t);
    if members.is_empty() {
        return false;
    }
    let accepts = |host: &dyn Host, p: [i32; 3]| {
        let Some(d) = crate::kinetics::world::block_data(host, at.level, p) else { return false };
        let idle = !matches!(d.get(&PHASE.into()), Some(Tag::String(s)) if s.to_string_lossy() != "IDLE");
        let covered = matches!(d.get(&COVER.into()), Some(Tag::Byte(b)) if *b != 0);
        let empty = match d.get(&INVENTORY.into()) {
            Some(Tag::Compound(inv)) => !matches!(inv.get(&"Items".into()), Some(Tag::List(l)) if !l.is_empty()),
            _ => true,
        };
        idle && !covered && empty
    };
    let mut left: Vec<u32> = items.iter().map(|s| s.count()).collect();
    let mut plan: Vec<(usize, usize)> = Vec::new();
    for (i, slot) in pattern.iter().enumerate().take(members.len()) {
        let Some(target) = slot.as_ref().filter(|b| b.stack.count() > 0) else { continue };
        if !accepts(&*host, members[i]) {
            continue;
        }
        if let Some(k) = (0..items.len()).find(|k| left[*k] > 0 && same(&items[*k], &target.stack)) {
            left[k] -= 1;
            plan.push((i, k));
        }
    }
    if left.iter().any(|n| *n > 0) {
        return false;
    }
    if simulate {
        return true;
    }
    let Some(h) = at.level.capability(host, &ITEMS, t, at.side()) else { return false };
    let _ = host.transaction(|host, tx| {
        for (i, k) in &plan {
            h.insert(host, tx, *i, &ItemResource::of(&items[*k]), 1);
        }
        Ok::<(), ()>(())
    });
    true
}

/// `unwrapBox(box, simulate)`: unpack `stack` into the inventory behind (a re-packager puts the
/// package itself in). Starts the inward animation when done for real.
pub fn unwrap(host: &mut dyn ServerHost, at: &At, p: &mut Packager, stack: &ItemStack, simulate: bool) -> bool {
    if p.anim > 0 {
        return false;
    }
    let ok = if at.repackager {
        if !has_target(host, at) {
            return false;
        }
        let creative = at.level.block(&*host, at.target()).is_some_and(|b| b.id(&*host) == "create:creative_crate");
        let mut one = stack.clone();
        let _ = one.set_count(1);
        creative || run(host, simulate, |host, tx| insert_all(host, tx, at.level, at.target(), at.side(), &[one.clone()]))
    } else {
        let items = package::items(&*host, stack);
        if items.is_empty() {
            return true;
        }
        let context = package::order_context(stack);
        let crafting = context.as_ref().and_then(|c| OrderContext::load(&*host, c)).filter(|c| c.has_crafting_information());
        let crafter = at.level.block(&*host, at.target()).is_some_and(|b| b.id(&*host) == "create:mechanical_crafter");
        match crafting {
            Some(c) if crafter => unpack_into_crafter(host, at, &items, &c, simulate),
            _ => run(host, simulate, |host, tx| unpack(host, tx, at, &items)),
        }
    };
    if ok && !simulate {
        let mut one = stack.clone();
        let _ = one.set_count(1);
        p.inserted = Some(one);
        p.start_animation(now(&*host, at.level), true);
    }
    ok
}

/// Runs `f` in a transaction (nested in the open one, if any), keeping its writes only when it
/// says true and this isn't a simulation.
fn run(host: &mut dyn ServerHost, simulate: bool, f: impl FnOnce(&mut dyn ServerHost, &Transaction) -> bool) -> bool {
    host.transaction(|host, tx| {
        let ok = f(host, tx);
        if ok && !simulate { Ok(true) } else { Err(ok) }
    })
    .unwrap_or_else(|ok| ok)
}

// --- Packing. ---

/// `attemptToSend(queuedRequests)`: pack from the inventory behind. Without requests, up to 9
/// stacks of anything (a bulky item, a package or shulker box, alone); with them, exactly what
/// the first requests of one order and address want.
pub fn attempt_to_send(host: &mut dyn ServerHost, at: &At, p: &mut Packager, mut requests: Option<&mut Vec<Request>>) {
    if at.repackager {
        return attempt_to_repackage(host, at, p);
    }
    if requests.is_none() && (p.held.is_some() || p.anim != 0 || p.cooldown > 0) {
        return;
    }
    if !has_target(host, at) {
        return;
    }
    let (t, side, level) = (at.target(), at.side(), at.level);
    let mut extracted: Vec<Option<ItemStack>> = vec![None; package::SLOTS];
    let mut extracted_package: Option<ItemStack> = None;
    let mut any = false;
    let (mut fixed_address, mut fixed_order, mut link_index, mut final_link) = (None::<String>, 0, 0, false);
    let (mut index_at_link, mut final_at_link) = (0, false);
    let mut context: Option<Tag> = None;
    let queued = requests.is_some();
    if let Some(reqs) = requests.as_deref_mut()
        && let Some(first) = reqs.first_mut()
    {
        fixed_address = Some(first.address.clone());
        fixed_order = first.order_id;
        link_index = first.link_index;
        final_link = first.final_link;
        index_at_link = first.package_counter;
        first.package_counter += 1;
        context = first.context.clone();
    }
    let slots = crate::logistics::inventory::slots(host, level, t, side);
    'outer: for _ in 0..package::SLOTS {
        let mut continue_packing = true;
        while continue_packing {
            continue_packing = false;
            for slot in 0..slots {
                let want = match requests.as_deref() {
                    Some(r) => match r.first() {
                        Some(req) => req.count.min(64),
                        None => break 'outer,
                    },
                    None => 64,
                };
                if want <= 0 {
                    continue;
                }
                let Some(stack) = crate::logistics::inventory::extract_slot(host, level, t, side, slot, want as u32, true) else {
                    continue;
                };
                if let Some(r) = requests.as_deref()
                    && !r.first().is_some_and(|req| same(&stack, &req.item))
                {
                    continue;
                }
                let bulky = package::bulky(&*host, &stack);
                if bulky && any {
                    continue;
                }
                any = true;
                let left = package::insert_stacked(&*host, &mut extracted, stack.clone()).map_or(0, |s| s.count());
                let transferred = stack.count() - left;
                let _ = crate::logistics::inventory::extract_slot(host, level, t, side, slot, transferred, false);
                if package::is_package(&*host, &stack) {
                    extracted_package = Some(stack.clone());
                }
                let Some(reqs) = requests.as_deref_mut() else {
                    if bulky {
                        break 'outer;
                    }
                    continue;
                };
                reqs[0].count -= transferred as i32;
                if reqs[0].count == 0 {
                    final_at_link = true;
                    let previous = reqs[0].package_counter;
                    reqs.remove(0);
                    let Some(next) = reqs.first_mut() else { break 'outer };
                    if fixed_address.as_deref() != Some(next.address.as_str()) || fixed_order != next.order_id {
                        break 'outer;
                    }
                    next.package_counter = previous;
                    final_at_link = false;
                    continue_packing = true;
                    if next.context.is_some() {
                        context = next.context.clone();
                    }
                    if bulky {
                        break 'outer;
                    }
                    break;
                }
                if bulky {
                    break 'outer;
                }
            }
        }
    }
    if !any {
        if let Some(reqs) = requests
            && !reqs.is_empty()
        {
            reqs.remove(0);
        }
        return;
    }
    let seed = (now(&*host, level) as u64) ^ ((at.pos[0] as u64) << 20) ^ ((at.pos[2] as u64) << 40) ^ at.pos[1] as u64;
    let Some(mut created) = extracted_package.or_else(|| package::containing(&*host, &extracted, seed)) else {
        return;
    };
    package::set_address(&mut created, None);
    if let Some(a) = &fixed_address {
        package::set_address(&mut created, Some(a));
    }
    if queued {
        package::set_order(
            &mut created,
            &package::OrderData {
                order_id: fixed_order,
                link_index,
                is_final_link: final_link,
                fragment_index: index_at_link,
                is_final: final_at_link,
                order_context: context,
            },
        );
    }
    if !queued && !p.sign_address.trim().is_empty() {
        package::set_address(&mut created, Some(&p.sign_address));
    }
    if p.held.is_none() && p.anim == 0 {
        p.held = Some(created);
        p.start_animation(now(&*host, level), false);
    } else {
        p.queue.push(Big { stack: created, count: 1 });
    }
}

/// `RepackagerBlockEntity.attemptToSend`.
fn attempt_to_repackage(host: &mut dyn ServerHost, at: &At, p: &mut Packager) {
    if p.held.is_some() || p.anim != 0 || p.cooldown > 0 || !p.queue.is_empty() || !has_target(host, at) {
        return;
    }
    let (t, side, level) = (at.target(), at.side(), at.level);
    let slots = crate::logistics::inventory::slots(host, level, t, side);
    let mut collected: HashMap<i32, Vec<ItemStack>> = HashMap::new();
    let mut completed = -1;
    for slot in 0..slots {
        let Some(stack) = crate::logistics::inventory::extract_slot(host, level, t, side, slot, 1, true) else { continue };
        if !package::is_package(&*host, &stack) {
            continue;
        }
        let Some(order) = package::order(&stack) else {
            // Not a fragment: passed through as it is.
            let _ = crate::logistics::inventory::extract_slot(host, level, t, side, slot, 1, false);
            p.held = Some(stack);
            p.start_animation(now(&*host, level), false);
            sign_address_on_held(host, at, p);
            return;
        };
        let id = order.order_id;
        if id == -1 {
            continue;
        }
        let list = collected.entry(id).or_default();
        list.push(stack);
        if order_complete(list) {
            completed = id;
            break;
        }
    }
    if completed == -1 {
        return;
    }
    let boxes = repack(&*host, &collected[&completed], completed, now(&*host, level) as u64);
    for slot in 0..slots {
        let Some(stack) = crate::logistics::inventory::extract_slot(host, level, t, side, slot, 1, true) else { continue };
        if package::is_package(&*host, &stack) && package::order_id(&stack) == completed {
            let _ = crate::logistics::inventory::extract_slot(host, level, t, side, slot, 1, false);
        }
    }
    p.queue.extend(boxes);
}

fn sign_address_on_held(host: &mut dyn ServerHost, at: &At, p: &mut Packager) {
    update_sign_address(host, at, p);
    if !p.sign_address.trim().is_empty()
        && let Some(h) = p.held.as_mut()
    {
        package::set_address(h, Some(&p.sign_address));
    }
}

/// `PackageRepackageHelper.isOrderComplete`: every fragment of every link up to the final one.
pub fn order_complete(boxes: &[ItemStack]) -> bool {
    let orders: Vec<package::OrderData> = boxes.iter().filter_map(package::order).collect();
    let mut final_link = false;
    let mut link = 0;
    while link < 1000 && !final_link {
        let mut fragment = 0;
        loop {
            if fragment >= 1000 {
                break;
            }
            let Some(o) = orders.iter().find(|o| o.link_index == link && o.fragment_index == fragment) else {
                return false;
            };
            final_link = o.is_final_link;
            if o.is_final {
                break;
            }
            fragment += 1;
        }
        link += 1;
    }
    true
}

/// `PackageRepackageHelper.repack`: the contents of an order's fragments in new packages, in
/// the order's own order where it has one, each addressed and marked as order `order_id`.
pub fn repack(host: &dyn Host, boxes: &[ItemStack], order_id: i32, seed: u64) -> Vec<Big> {
    let mut exporting: Vec<Big> = Vec::new();
    let mut address = String::new();
    let mut context: Option<(Tag, OrderContext)> = None;
    let mut summary = Summary::default();
    for b in boxes {
        address = package::address(b);
        if let Some(o) = package::order(b)
            && let Some(tag) = o.order_context
            && let Some(c) = OrderContext::load(host, &tag)
            && !c.is_empty()
        {
            context = Some((tag, c));
        }
        for s in package::items(host, b) {
            summary.add_stack(host, &s);
        }
    }
    let mut ordered: Vec<Big> = Vec::new();
    if let Some((_, c)) = &context {
        let split = repack_by_recipes(host, &mut summary, c, seed);
        let none = split.is_empty();
        exporting.extend(split);
        if none {
            ordered = c.stacks.clone();
        }
    }
    let mut all = summary.entries.clone();
    let mut outputs: Vec<ItemStack> = Vec::new();
    loop {
        all.retain(|e| e.count != 0);
        if all.is_empty() {
            break;
        }
        let mut targeted = if ordered.is_empty() { None } else { Some(ordered.remove(0)) };
        for entry in all.iter_mut() {
            let mut target_amount = entry.count;
            if target_amount == 0 {
                continue;
            }
            if let Some(t) = &targeted {
                target_amount = t.count;
                if !same(&entry.stack, &t.stack) {
                    continue;
                }
            }
            let max = host.max_stack_size(entry.stack.item()).unwrap_or(64) as i32;
            while target_amount > 0 {
                let removed = target_amount.min(max).min(entry.count);
                if removed == 0 {
                    break;
                }
                let mut out = entry.stack.clone();
                let _ = out.set_count(removed as u32);
                target_amount -= removed;
                if let Some(t) = targeted.as_mut() {
                    t.count = target_amount;
                }
                entry.count -= removed;
                outputs.push(out);
            }
            if target_amount <= 0 || targeted.is_some() {
                break;
            }
        }
        // A targeted entry whose item is gone still counts as handled (Create moves on).
        let _ = targeted.take();
    }
    let mut slots: Vec<Option<ItemStack>> = vec![None; package::SLOTS];
    let mut current = 0;
    for (n, item) in outputs.into_iter().enumerate() {
        slots[current] = Some(item);
        current += 1;
        if current >= package::SLOTS {
            if let Some(b) = package::containing(host, &slots, seed.wrapping_add(n as u64)) {
                exporting.push(Big { stack: b, count: 1 });
            }
            slots = vec![None; package::SLOTS];
            current = 0;
        }
    }
    if slots.iter().any(Option::is_some)
        && let Some(b) = package::containing(host, &slots, seed.wrapping_add(99))
    {
        exporting.push(Big { stack: b, count: 1 });
    }
    for b in exporting.iter_mut() {
        package::set_address(&mut b.stack, Some(&address));
    }
    let last = exporting.len().saturating_sub(1);
    for (i, b) in exporting.iter_mut().enumerate() {
        let outbound = if i == last { context.as_ref().map(|(t, _)| t.clone()) } else { None };
        if package::order_id(&b.stack) == -1 {
            package::set_order(
                &mut b.stack,
                &package::OrderData {
                    order_id,
                    link_index: 0,
                    is_final_link: true,
                    fragment_index: 0,
                    is_final: true,
                    order_context: outbound,
                },
            );
        }
    }
    exporting
}

/// `repackBasedOnRecipes`: one package per recipe pattern (one of each ingredient in its grid
/// slot), as many as the contents allow, each marked with a random order id and its recipe.
fn repack_by_recipes(host: &dyn Host, summary: &mut Summary, c: &OrderContext, seed: u64) -> Vec<Big> {
    let mut out = Vec::new();
    for (k, (pattern, count)) in c.crafts.iter().enumerate() {
        let mut make = 0;
        'crafts: for _ in 0..*count {
            for b in pattern.iter().flatten() {
                if summary.count_of(&b.stack) <= 0 {
                    break 'crafts;
                }
                summary.add(host, &b.stack, -1);
            }
            make += 1;
        }
        let mut slots: Vec<Option<ItemStack>> = vec![None; package::SLOTS];
        for (i, b) in pattern.iter().enumerate().take(package::SLOTS) {
            slots[i] = b.as_ref().map(|b| {
                let mut s = b.stack.clone();
                let _ = s.set_count(1);
                s
            });
        }
        let Some(mut b) = package::containing(host, &slots, seed.wrapping_add(k as u64)) else { continue };
        let id = (seed.wrapping_mul(6364136223846793005).wrapping_add(k as u64) >> 33) as i32;
        package::set_order(
            &mut b,
            &package::OrderData {
                order_id: id,
                link_index: 0,
                is_final_link: true,
                fragment_index: 0,
                is_final: true,
                order_context: Some(OrderContext::single_recipe(host, pattern)),
            },
        );
        out.push(Big { stack: b, count: make });
    }
    out
}

// --- Signs. ---

/// The plain text of a saved text component (a string, or `{text, extra}`).
fn component_text(t: &Tag) -> String {
    match t {
        Tag::String(s) => {
            let s = s.to_string_lossy();
            // An old JSON form (`{"text":"..."}` or `"..."`): take the text values.
            if s.starts_with('{') || s.starts_with('"') {
                json_text(&s)
            } else {
                s
            }
        }
        Tag::Compound(c) => {
            let mut out = match c.get(&"text".into()) {
                Some(Tag::String(s)) => s.to_string_lossy(),
                _ => String::new(),
            };
            if let Some(Tag::List(extra)) = c.get(&"extra".into()) {
                for e in extra {
                    out.push_str(&component_text(e));
                }
            }
            out
        }
        Tag::List(l) => l.iter().map(component_text).collect(),
        _ => String::new(),
    }
}

/// The `"text"` values of a JSON text component, in order.
fn json_text(s: &str) -> String {
    if let Some(inner) = s.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        return inner.replace("\\\"", "\"");
    }
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find("\"text\"") {
        rest = &rest[i + 6..];
        let Some(q) = rest.find('"') else { break };
        rest = &rest[q + 1..];
        let mut value = String::new();
        let mut chars = rest.char_indices();
        let mut end = rest.len();
        while let Some((j, c)) = chars.next() {
            match c {
                '\\' => {
                    if let Some((_, e)) = chars.next() {
                        value.push(e);
                    }
                }
                '"' => {
                    end = j + 1;
                    break;
                }
                c => value.push(c),
            }
        }
        out.push_str(&value);
        rest = &rest[end.min(rest.len())..];
    }
    out
}

/// `getSign(side)`: the address on a sign at `pos`, front then back: its non-blank lines,
/// trimmed and joined by spaces.
pub fn sign_address(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<String> {
    let id = level.block(host, pos)?.id(host);
    if !id.ends_with("_sign") {
        return None;
    }
    let data = host.block_entity(level, pos)?.data(host)?;
    for key in ["front_text", "back_text"] {
        let Some(Tag::Compound(text)) = data.get(&key.into()) else { continue };
        let Some(Tag::List(messages)) = text.get(&"messages".into()) else { continue };
        let mut address = String::new();
        for m in messages {
            let line = component_text(m);
            if !line.trim().is_empty() {
                address.push_str(line.trim());
                address.push(' ');
            }
        }
        if !address.trim().is_empty() {
            return Some(address.trim().to_owned());
        }
    }
    None
}

/// `updateSignAddress`: the last sign around it with an address wins (in `Iterate.directions`
/// order: down, up, north, south, west, east).
pub fn update_sign_address(host: &dyn Host, at: &At, p: &mut Packager) {
    p.sign_address.clear();
    for d in [Dir::Down, Dir::Up, Dir::North, Dir::South, Dir::West, Dir::East] {
        let n = d.normal();
        let pos = [at.pos[0] + n[0], at.pos[1] + n[1], at.pos[2] + n[2]];
        if let Some(a) = sign_address(host, at.level, pos)
            && !a.trim().is_empty()
        {
            p.sign_address = a;
        }
    }
}

// --- Ticks and redstone. ---

/// What a tick changed.
pub struct Ticked {
    pub changed: bool,
    /// Clients need the new state (an animation started or a package came or went).
    pub sync: bool,
}

/// `tick` and `lazyTick` on the server.
pub fn tick(host: &mut dyn ServerHost, at: &At, p: &mut Packager) -> Ticked {
    let before = (p.held.clone(), p.anim, p.queue.len(), p.cooldown, p.inserted.clone());
    let mut sync = false;
    if p.cooldown > 0 {
        p.cooldown -= 1;
    }
    if p.anim == 0 {
        p.inserted = None;
        if !p.queue.is_empty() && p.held.is_none() {
            let entry = &mut p.queue[0];
            let mut one = entry.stack.clone();
            let _ = one.set_count(1);
            entry.count -= 1;
            if entry.count <= 0 {
                p.queue.remove(0);
            }
            p.held = Some(one);
            p.start_animation(now(&*host, at.level), false);
            sync = true;
        }
    } else {
        // Create plays these on the client; the server sends them to the players near it.
        if p.anim == CYCLE - if p.inward { 5 } else { 1 } {
            fx::play_at_block(host, at.level, fx::sounds::PACKAGER, at.pos, 1.0, 1.0);
        }
        if p.anim == if p.inward { 1 } else { 5 } {
            let c = at.pos.map(|v| f64::from(v) + 0.5);
            let _ = at.level.play_sound(host, "minecraft:block.iron_trapdoor.close", c, mod_api::SoundSource::Blocks, 0.25, 0.75);
        }
        p.anim -= 1;
        if p.anim == 0 {
            // `wakeTheFrogs`: a frogport above pulls the package (L2).
            sync = true;
        }
    }
    if p.lazy <= 0 {
        p.lazy = LAZY_RATE;
        if p.active {
            p.active = at.powered(&*host);
            if at.redstone_mode(&*host) {
                if !at.repackager {
                    update_sign_address(&*host, at, p);
                }
                let had = p.held.is_some();
                attempt_to_send(host, at, p, None);
                sync |= p.held.is_some() != had;
            }
        }
    } else {
        p.lazy -= 1;
    }
    note_output(at, p);
    let after = (p.held.clone(), p.anim, p.queue.len(), p.cooldown, p.inserted.clone());
    Ticked { changed: before != after || sync, sync }
}

/// `activate`: a rising redstone edge.
pub fn activate(host: &mut dyn ServerHost, at: &At, p: &mut Packager) {
    p.active = true;
    if at.redstone_mode(&*host) {
        if !at.repackager {
            update_sign_address(&*host, at, p);
        }
        attempt_to_send(host, at, p, None);
        if p.cooldown <= 0 {
            p.cooldown = 40;
        }
    }
    note_output(at, p);
}

// --- Outside its own tick. ---

/// Loads the packager at `pos`, runs `f` on it and writes it back (the client gets the change).
pub fn with<R>(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], f: impl FnOnce(&mut dyn ServerHost, &At, &mut Packager) -> R) -> Option<R> {
    let at = At::of(&*host, level, pos)?;
    let entity = host.block_entity(level, pos)?;
    let mut data = entity.data(&*host)?;
    let mut p = Packager::load(&*host, &data);
    let r = f(host, &at, &mut p);
    p.save(&*host, &mut data);
    note_output(&at, &p);
    let _ = entity.replace_data(host, data);
    Some(r)
}

/// `attemptToSend(queuedRequests)` on the packager at `pos`, for the logistics network (L3):
/// packs the first requests of one order into one package; call again while `requests` isn't
/// empty. The packages leave as the packager is emptied.
pub fn queue(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], requests: &mut Vec<Request>) {
    let _ = with(host, level, pos, |host, at, p| attempt_to_send(host, at, p, Some(requests)));
}

// --- The item handler. ---

/// `PackagerItemHandler`: one slot, the held package. Inserting a package unpacks it (only when
/// nothing is held or queued, and all of it fits); extracting takes the held package once its
/// animation is over.
pub struct PackagerItems {
    pub level: LevelRef,
    pub pos: [i32; 3],
}

impl PackagerItems {
    fn read(&self, host: &dyn Host) -> Option<Packager> {
        let data = host.block_entity(self.level, self.pos)?.data(host)?;
        Some(Packager::load(host, &data))
    }

    fn write(&self, host: &mut dyn ServerHost, p: &Packager) {
        let Some(entity) = host.block_entity(self.level, self.pos) else { return };
        let Some(mut data) = entity.data(&*host) else { return };
        p.save(&*host, &mut data);
        let _ = entity.replace_data(host, data);
        if let Some(at) = At::of(&*host, self.level, self.pos) {
            note_output(&at, p);
        }
    }
}

impl ResourceHandler<ItemResource> for PackagerItems {
    fn size(&self, _host: &mut dyn ServerHost) -> usize {
        1
    }
    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<ItemResource> {
        if index != 0 {
            return None;
        }
        self.read(&*host)?.held.as_ref().map(ItemResource::of)
    }
    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        if index != 0 {
            return 0;
        }
        self.read(&*host).and_then(|p| p.held).map_or(0, |h| h.count())
    }
    fn capacity(&self, host: &mut dyn ServerHost, _index: usize, resource: &ItemResource) -> u32 {
        u32::from(package::is_package(&*host, resource.as_stack()))
    }
    fn is_valid(&self, host: &mut dyn ServerHost, _index: usize, resource: &ItemResource) -> bool {
        package::is_package(&*host, resource.as_stack())
    }
    fn insert(&self, host: &mut dyn ServerHost, _tx: &Transaction, index: usize, resource: &ItemResource, amount: u32) -> u32 {
        if index != 0 || amount == 0 || !package::is_package(&*host, resource.as_stack()) {
            return 0;
        }
        let Some(at) = At::of(&*host, self.level, self.pos) else { return 0 };
        let Some(mut p) = self.read(&*host) else { return 0 };
        if p.held.is_some() || !p.queue.is_empty() {
            return 0;
        }
        let stack = resource.as_stack().clone();
        if !unwrap(host, &at, &mut p, &stack, false) {
            return 0;
        }
        self.write(host, &p);
        1
    }
    fn extract(&self, host: &mut dyn ServerHost, _tx: &Transaction, index: usize, resource: &ItemResource, amount: u32) -> u32 {
        if index != 0 || amount == 0 {
            return 0;
        }
        let Some(mut p) = self.read(&*host) else { return 0 };
        if p.anim != 0 {
            return 0;
        }
        let Some(held) = p.held.take() else { return 0 };
        if ItemResource::of(&held) != *resource {
            return 0;
        }
        let n = held.count();
        self.write(host, &p);
        n.min(amount)
    }
}
