//! Table cloths (`TableClothBlock`, `TableClothBlockEntity`, `TableClothFilteringBehaviour`,
//! `TableClothFilterSlot`, `TableClothBlockItem`).
//!
//! A cloth shows up to four items players put on it. A cloth item programmed at a stock keeper
//! (the request screen's "Configure" while holding it) is a shop when placed: it shows the
//! encoded order, its price tag (a filter slot with a count, owner only) sets the payment, and a
//! click writes a shopping list for the stock keeper to fill ([`super::list`]).
//!
//! Block entity data, Create's keys: `Items` (the items put on it), `Facing` (2D data value),
//! `RequestData` (`AutoRequestData`, its `target_offset` relative to the cloth), `OwnerUUID`,
//! and the price tag's `Filter` / `FilterAmount` (`FilteringBehaviour`).
//!
//! Every cloth has a block entity here (Create makes one only once something is put on it, the
//! `entity` state property); "has items or is a shop" stands in for that property.

use mod_api::{Compound, Hand, Host, InteractionResult, ItemStack, LevelRef, LivingRef, PlayerRef, ServerHost, Tag, Text};

use crate::kinetics::geometry::Dir;
use crate::packages::network::logistics;
use crate::packages::network::order::{AutoRequest, Order};

pub const ITEMS: &str = "Items";
pub const FACING: &str = "Facing";
pub const REQUEST_DATA: &str = "RequestData";
pub const OWNER: &str = "OwnerUUID";

/// The cloths (`AllBlocks.TABLE_CLOTHS` and the three material ones), full ids.
pub const BLOCKS: [&str; 19] = [
    "create:white_table_cloth",
    "create:orange_table_cloth",
    "create:magenta_table_cloth",
    "create:light_blue_table_cloth",
    "create:yellow_table_cloth",
    "create:lime_table_cloth",
    "create:pink_table_cloth",
    "create:gray_table_cloth",
    "create:light_gray_table_cloth",
    "create:cyan_table_cloth",
    "create:purple_table_cloth",
    "create:blue_table_cloth",
    "create:brown_table_cloth",
    "create:green_table_cloth",
    "create:red_table_cloth",
    "create:black_table_cloth",
    "create:andesite_table_cloth",
    "create:brass_table_cloth",
    "create:copper_table_cloth",
];

pub fn is_cloth_id(id: &str) -> bool {
    BLOCKS.contains(&id)
}

pub fn is_cloth(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    level.block(host, pos).is_some_and(|b| is_cloth_id(&b.id(host)))
}

/// `Direction.from2DDataValue` / `get2DDataValue`.
pub fn dir_of_2d(v: i32) -> Dir {
    [Dir::South, Dir::West, Dir::North, Dir::East][v.rem_euclid(4) as usize]
}

pub fn dir_2d(d: Dir) -> i32 {
    match d {
        Dir::South => 0,
        Dir::West => 1,
        Dir::North => 2,
        Dir::East => 3,
        _ => 0,
    }
}

fn int(c: &Compound, k: &str) -> i32 {
    match c.get(&k.into()) {
        Some(Tag::Int(v)) => *v,
        Some(Tag::Byte(v)) => i32::from(*v),
        _ => 0,
    }
}

/// A cloth's saved state.
#[derive(Clone, Debug, Default)]
pub struct Cloth {
    /// `manuallyAddedItems`, as saved.
    pub items: Vec<Compound>,
    pub facing: i32,
    pub request: Option<AutoRequest>,
    pub owner: Option<u128>,
}

impl Cloth {
    pub fn load(host: &dyn Host, c: &Compound) -> Cloth {
        let items = match c.get(&ITEMS.into()) {
            Some(Tag::List(l)) => l
                .iter()
                .filter_map(|t| match t {
                    Tag::Compound(c) if !c.is_empty() => Some(c.clone()),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        };
        let request = match c.get(&REQUEST_DATA.into()) {
            Some(Tag::Compound(r)) => Some(AutoRequest::load(host, r)),
            _ => None,
        };
        Cloth { items, facing: int(c, FACING).rem_euclid(4), request, owner: logistics::uuid_of(c.get(&OWNER.into())) }
    }

    /// The keys this writes (the price tag's keys are left alone).
    pub fn save(&self, host: &dyn Host, c: &mut Compound) {
        c.insert(ITEMS.into(), Tag::List(self.items.iter().cloned().map(Tag::Compound).collect()));
        c.insert(FACING.into(), Tag::Int(self.facing));
        let request = self.request.clone().unwrap_or_else(empty_request);
        if let Tag::Compound(r) = request.save(host) {
            c.insert(REQUEST_DATA.into(), Tag::Compound(r));
        }
        match self.owner {
            Some(o) => {
                c.insert(OWNER.into(), logistics::uuid_tag(o));
            }
            None => {
                c.remove(&OWNER.into());
            }
        }
    }

    /// `isShop`: an encoded order.
    pub fn is_shop(&self) -> bool {
        self.request.as_ref().is_some_and(|r| !r.order.is_empty())
    }

    /// Create's `entity` state: something was put on it, or it is a shop.
    pub fn has_be(&self) -> bool {
        self.is_shop() || !self.items.is_empty()
    }

    /// `requestData.targetOffset().offset(worldPosition)`: the stock ticker's position.
    pub fn ticker_pos(&self, pos: [i32; 3]) -> Option<[i32; 3]> {
        let r = self.request.as_ref()?;
        Some([0, 1, 2].map(|i| pos[i] + r.target_offset[i]))
    }

    pub fn facing_dir(&self) -> Dir {
        dir_of_2d(self.facing)
    }
}

/// `new AutoRequestData()`.
pub fn empty_request() -> AutoRequest {
    AutoRequest { order: Order::default(), address: String::new(), target_offset: [0, 0, 0], target_dim: "null".into(), valid: false }
}

pub fn load(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<(Cloth, Compound)> {
    if !is_cloth(host, level, pos) {
        return None;
    }
    let data = host.block_entity(level, pos)?.data(host)?;
    Some((Cloth::load(host, &data), data))
}

/// Loads the cloth, runs `f`, writes it back and tells clients.
pub fn with<R>(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], f: impl FnOnce(&mut dyn ServerHost, &mut Cloth) -> R) -> Option<R> {
    let (mut cloth, mut data) = load(&*host, level, pos)?;
    let out = f(host, &mut cloth);
    cloth.save(&*host, &mut data);
    let e = host.block_entity(level, pos)?;
    let _ = e.replace_data(host, data);
    crate::features::shared().kinetics.sync(level.dimension_id(), pos);
    Some(out)
}

// --- The price tag (`TableClothFilteringBehaviour`). ---

/// `getPaymentItem`: the price tag's filter (None for none).
pub fn payment_item(host: &dyn Host, data: &Compound) -> Option<ItemStack> {
    crate::logistics::filter::of_nbt(data).and_then(|f| ItemStack::from_nbt(host, &f))
}

/// `getPaymentAmount`: the count, 1 without a filter. Create keeps the count at 1 or more.
pub fn payment_amount(host: &dyn Host, data: &Compound) -> i32 {
    if payment_item(host, data).is_none() {
        return 1;
    }
    match data.get(&crate::logistics::filter::AMOUNT.into()) {
        Some(Tag::Int(n)) => (*n).max(1),
        _ => 1,
    }
}

/// `mayInteract`: no owner, or the owner.
pub fn may_set_price(cloth: &Cloth, player: u128) -> bool {
    cloth.owner.is_none_or(|o| o == player)
}

/// `TableClothFilterSlot.getLocalOffset`.
pub fn price_slot(cloth: &Cloth, side_occluded: bool) -> [f64; 3] {
    let v = if side_occluded { [8.0, 0.75, 15.25] } else { [12.0, -2.75, 16.75] };
    rotate_y([v[0] / 16.0, v[1] / 16.0, v[2] / 16.0], -yrot(cloth.facing_dir()))
}

/// `Direction.toYRot`.
pub fn yrot(d: Dir) -> f32 {
    match d {
        Dir::South => 0.0,
        Dir::West => 90.0,
        Dir::North => 180.0,
        Dir::East => 270.0,
        _ => 0.0,
    }
}

/// `VecHelper.rotateCentered(v, deg, Y)`.
pub fn rotate_y(v: [f64; 3], deg: f32) -> [f64; 3] {
    let a = f64::from(deg).to_radians();
    let (s, c) = (a.sin(), a.cos());
    let (x, z) = (v[0] - 0.5, v[2] - 0.5);
    [x * c + z * s + 0.5, v[1], z * c - x * s + 0.5]
}

/// `sideOccluded` as the server last worked it out (`lazyTick`), sent to clients in the cloth's
/// data: a client can't read block shapes (`level_block_shape` is server-only), so working it out
/// there drew the side price tag and hid the price item under the floor (G2).
pub const SIDE_OCCLUDED: &str = "HorizonSideOccluded";

/// The cloth's `sideOccluded`: the stored flag, else worked out (on the server).
pub fn side_occluded_of(host: &dyn Host, level: LevelRef, pos: [i32; 3], facing: Dir, data: &Compound) -> bool {
    match data.get(&SIDE_OCCLUDED.into()) {
        Some(Tag::Byte(b)) => *b != 0,
        _ => side_occluded(host, level, pos, facing),
    }
}

/// `TableClothBlockEntity.lazyTick` (every 10 ticks): store `sideOccluded`; true when it changed.
pub fn lazy_tick(host: &dyn Host, level: LevelRef, pos: [i32; 3], data: &mut Compound) -> bool {
    let facing = Cloth::load(host, data).facing_dir();
    let now = side_occluded(host, level, pos, facing);
    if matches!(data.get(&SIDE_OCCLUDED.into()), Some(Tag::Byte(b)) if (*b != 0) == now) {
        return false;
    }
    data.insert(SIDE_OCCLUDED.into(), Tag::Byte(i8::from(now)));
    true
}

/// `lazyTick`'s `sideOccluded`: another cloth in front, or a full face below in front. Server
/// only (block shapes).
pub fn side_occluded(host: &dyn Host, level: LevelRef, pos: [i32; 3], facing: Dir) -> bool {
    let o = facing.normal();
    let front = [pos[0] + o[0], pos[1] + o[1], pos[2] + o[2]];
    if is_cloth(host, level, front) {
        return true;
    }
    let below = [front[0], front[1] - 1, front[2]];
    crate::fluids::pipes::solid_face(host, level, below, crate::logistics::funnel::api_dir(facing.opposite()))
}

// --- Clicks (`TableClothBlock.useItemOn`, `TableClothBlockEntity.use`). ---

fn red(key: &str) -> Text {
    crate::ui::colored(crate::ui::lang(key), 0xFF5555, false)
}

fn status(host: &mut dyn ServerHost, player: PlayerRef, text: Text) {
    let _ = player.action_bar(host, text);
}

/// `useItemOn` on the server. None passes the click on (the item is used as usual).
pub fn use_item_on(host: &mut dyn ServerHost, level: LevelRef, click: &mod_api::BlockClick<'_>) -> Option<InteractionResult> {
    let pos = click.pos;
    if click.hit.face == [0, -1, 0] {
        return None;
    }
    let player = host.player(click.player)?;
    if player.may_build(&*host) == Some(false) {
        return None;
    }
    let sneaking = crate::wrench::sneaking(&*host, click.player_entity_id);
    let held_id = click.stack.map(|s| s.item().id(&*host));
    // The placement helper: a cloth on a cloth goes beside it.
    if held_id.as_deref().is_some_and(is_cloth_id) {
        if sneaking {
            return None;
        }
        return Some(place_beside(host, level, click).unwrap_or(InteractionResult::Success));
    }
    let (cloth, _) = load(&*host, level, pos)?;
    if (sneaking || click.stack.is_none()) && !cloth.has_be() {
        return None;
    }
    Some(use_cloth(host, level, pos, player))
}

/// `TableClothBlock.PlacementHelper`: the nearest replaceable side (by the hit), never up or
/// down.
fn place_beside(host: &mut dyn ServerHost, level: LevelRef, click: &mod_api::BlockClick<'_>) -> Option<InteractionResult> {
    let pos = click.pos;
    let hit = click.hit.point;
    let centre = pos.map(|v| f64::from(v) + 0.5);
    let mut dirs = [Dir::North, Dir::South, Dir::West, Dir::East];
    dirs.sort_by(|a, b| {
        let d = |d: &Dir| {
            let o = d.normal();
            let p = [centre[0] + f64::from(o[0]) * 0.5, centre[1], centre[2] + f64::from(o[2]) * 0.5];
            (p[0] - hit[0]).powi(2) + (p[2] - hit[2]).powi(2)
        };
        d(a).total_cmp(&d(b))
    });
    let target = dirs
        .into_iter()
        .map(|d| {
            let o = d.normal();
            [pos[0] + o[0], pos[1], pos[2] + o[2]]
        })
        .find(|p| {
            let id = level.block(&*host, *p).map(|b| b.id(&*host)).unwrap_or_default();
            crate::fluids::pipes::replaceable(&*host, level, *p, &id)
        })?;
    let stack = click.stack?;
    let id = stack.item().id(&*host);
    let state = host.block_state_id(&id)?;
    level.set_block(host, target, state, mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS).ok()?;
    let at = target.map(|v| f64::from(v) + 0.5);
    let _ = level.play_sound(host, "minecraft:block.wool.place", at, mod_api::SoundSource::Blocks, 1.0, 0.8);
    let creative = host.player(click.player).and_then(|p| p.is_creative(&*host)).unwrap_or(false);
    if !creative {
        crate::processing::application::use_up(host, click.player, click.hand, stack);
    }
    Some(InteractionResult::Success)
}

/// `TableClothBlockEntity.use`.
pub fn use_cloth(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], player: PlayerRef) -> InteractionResult {
    let Some((cloth, _)) = load(&*host, level, pos) else { return InteractionResult::Pass };
    if cloth.is_shop() {
        super::list::use_shop(host, level, pos, player);
        return InteractionResult::Success;
    }
    let living = LivingRef::new(player.entity());
    let held = living.hand_item(&*host, Hand::Main);
    let at = pos.map(|v| f64::from(v) + 0.5);
    match held {
        None => {
            if cloth.items.is_empty() {
                return InteractionResult::Success;
            }
            let mut taken = None;
            let _ = with(host, level, pos, |_, c| taken = c.items.pop());
            if let Some(c) = taken
                && let Some(s) = ItemStack::from_nbt(&*host, &c)
            {
                let _ = living.set_hand_item(host, Hand::Main, Some(s));
            }
            let _ = level.play_sound(host, "minecraft:entity.item_frame.remove_item", at, mod_api::SoundSource::Blocks, 0.5, 1.0);
        }
        Some(stack) => {
            if cloth.items.len() >= 4 {
                return InteractionResult::Success;
            }
            let _ = level.play_sound(host, "minecraft:entity.item_frame.add_item", at, mod_api::SoundSource::Blocks, 0.5, 1.0);
            let mut one = stack.clone();
            let _ = one.set_count(1);
            let Some(saved) = one.to_nbt(&*host) else { return InteractionResult::Success };
            let facing = player_facing(&*host, player).opposite();
            let _ = with(host, level, pos, |_, c| {
                c.items.push(saved);
                c.facing = dir_2d(facing);
            });
            // Create shrinks the held stack in creative too.
            let _ = living.set_hand_item(host, Hand::Main, stack.shrink(1));
        }
    }
    InteractionResult::Success
}

/// `player.getDirection()`.
pub fn player_facing(host: &dyn Host, player: PlayerRef) -> Dir {
    let yaw = player.entity().rotation(host).map_or(0.0, |r| r[0]);
    crate::placement::horizontal_looking(yaw)
}

// --- Placement (`setPlacedBy`) and drops (`getDrops`, `destroy`). ---

/// What `setPlacedBy` writes, worked out while the place hook runs (the block entity comes
/// later): the request data read from the item, the owner, the facing.
pub fn placed(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], player: PlayerRef, stack: &ItemStack) -> Option<Cloth> {
    let mut data = AutoRequest::read(&*host, stack)?;
    // `AutoRequestData.readFromItem`.
    data.target_offset = [0, 1, 2].map(|i| data.target_offset[i] - pos[i]);
    let o = data.target_offset;
    let close = f64::from(o[0]).powi(2) + f64::from(o[1]).powi(2) + f64::from(o[2]).powi(2) < 128.0 * 128.0;
    data.valid = close && data.target_dim == level.dimension_id();
    let key = if data.valid { "redstone_requester.keeper_connected" } else { "redstone_requester.keeper_too_far_away" };
    let text = if data.valid { crate::ui::lang(key) } else { red(key) };
    status(host, player, text);
    Some(Cloth {
        items: Vec::new(),
        facing: dir_2d(player_facing(&*host, player).opposite()),
        request: Some(data),
        owner: Some(player.uuid()),
    })
}

/// Writes what [`placed`] worked out, once the block entity exists.
pub fn apply_placed(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], placed: Cloth) {
    let _ = with(host, level, pos, |_, c| {
        c.request = placed.request;
        c.owner = placed.owner;
        c.facing = placed.facing;
    });
}

/// `getDrops`: a shop drops its cloth with the request data (the ticker's position made
/// absolute again, `writeToItem`). Works on the saved compound: drops have no host.
pub fn drop_components(data: &Compound, pos: [i32; 3]) -> Option<Tag> {
    let Some(Tag::Compound(r)) = data.get(&REQUEST_DATA.into()) else { return None };
    let entries = |c: &Compound| match c.get(&"entries".into()) {
        Some(Tag::List(l)) => !l.is_empty(),
        _ => false,
    };
    let shop = match r.get(&"encoded_request".into()) {
        Some(Tag::Compound(o)) => match o.get(&"ordered_stacks".into()) {
            Some(Tag::Compound(s)) => entries(s),
            _ => entries(o),
        },
        _ => false,
    };
    if !shop {
        return None;
    }
    let mut r = r.clone();
    let o = match r.get(&"target_offset".into()) {
        Some(Tag::IntArray(v)) if v.len() == 3 => [v[0], v[1], v[2]],
        _ => [0, 0, 0],
    };
    r.insert("target_offset".into(), Tag::IntArray(vec![pos[0] + o[0], pos[1] + o[1], pos[2] + o[2]]));
    Some(Tag::Compound(r))
}

/// `destroy`: the items put on it drop (players breaking it; see [`super::Shop::break_block`]).
pub fn drop_items(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    let Some((cloth, _)) = load(&*host, level, pos) else { return };
    if cloth.items.is_empty() {
        return;
    }
    let _ = with(host, level, pos, |_, c| c.items.clear());
    for c in &cloth.items {
        if let Some(s) = ItemStack::from_nbt(&*host, c) {
            let _ = level.pop_resource(host, pos, s);
        }
    }
}
