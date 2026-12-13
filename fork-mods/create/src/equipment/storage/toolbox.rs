//! The toolbox block and its block entity (`ToolboxBlock`, `ToolboxBlockEntity`,
//! `ToolboxInventory`, `ToolboxMenu`, `ToolboxRenderer`).
//!
//! Storage: the block entity's container (32 slots, saved by the game as `Items`) is what the
//! menu shows; each tick mirrors it into Create's own layout, `Inventory: {Items: [{Slot, ...}],
//! Size: 32, Compartments: [8 stacks]}`, with `UniqueId` (an int-array UUID) and `CustomName`
//! beside it. The compartments' filters live only in `Inventory.Compartments`. Clients get the
//! whole compound (the radial menu reads the filters and stacks of boxes near the player).
//!
//! The item: `create:toolbox_inventory` (`{items: {items: {"<slot>": stack}, size: 32},
//! filters: [stack or {}]}`) and `create:toolbox_uuid` (int-array UUID), as Create's loot table
//! and `getCloneItemStack` write them. Placing the item reads them back (`setPlacedBy`).

use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::{
    BlockEntityPart, BlockEntitySubmitEvent, BlockEntityTickEvent, BlockEntityTicksEvent, BlockEntityUpdateTagEvent,
    BlockPart, ClientHost, Compound, Flow, Hand, Host, HostSide, InteractionResult, ItemPart, ItemResource, ItemStack,
    HostTransaction, LevelRef, MenuSlotRulesEvent, PlayerRef, Registrar, Screen, ScreenDrawEvent, ScreenEvent, ServerHost, Tag,
    TerrainModelOptions,
};

use super::inventory::{self as inv, COMPARTMENTS, SLOTS, STACKS_PER_COMPARTMENT, Slot};
use crate::kinetics::geometry::Dir;
use crate::kinetics::world as kw;

pub const MENU: &str = "create:toolbox";
pub const INVENTORY_COMPONENT: &str = "create:toolbox_inventory";
pub const UUID_COMPONENT: &str = "create:toolbox_uuid";
pub const INVENTORY: &str = "Inventory";
pub const COMPARTMENTS_KEY: &str = "Compartments";
pub const UNIQUE_ID: &str = "UniqueId";
pub const CUSTOM_NAME: &str = "CustomName";
/// Players with this box's menu open (`AnimatedContainerBehaviour.openCount`), for the lid.
pub const OPEN_COUNT: &str = "OpenCount";

pub const COLOURS: [&str; 16] = [
    "white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray", "light_gray", "cyan", "purple",
    "blue", "brown", "green", "red", "black",
];

/// The colour of a toolbox block id (`create:red_toolbox` -> `red`).
pub fn colour_of(id: &str) -> Option<&'static str> {
    let path = id.strip_prefix("create:")?.strip_suffix("_toolbox")?;
    COLOURS.iter().copied().find(|c| *c == path)
}

pub fn is_toolbox(id: &str) -> bool {
    colour_of(id).is_some()
}

// --- Stacks as `inventory` slots. ---

pub type Stack = Slot<ItemStack>;

fn key_of(host: &dyn Host, stack: &ItemStack) -> String {
    let mut nbt = stack.to_nbt(host).unwrap_or_default();
    nbt.remove(&"count".into());
    format!("{:?}", nbt)
}

pub fn slot_of(host: &dyn Host, stack: &ItemStack) -> Option<Stack> {
    if stack.count() == 0 {
        return None;
    }
    Some(Slot {
        key: key_of(host, stack),
        id: stack.item().id(host),
        count: stack.count(),
        max: host.max_stack_size(stack.item()).unwrap_or(64).max(1),
        stack: stack.clone(),
    })
}

pub fn stack_of(slot: &Stack) -> ItemStack {
    let mut s = slot.stack.clone();
    let _ = s.set_count(slot.count);
    s
}

fn stack_from_nbt(host: &dyn Host, tag: &Tag) -> Option<ItemStack> {
    match tag {
        Tag::Compound(c) if !c.is_empty() => ItemStack::from_nbt(host, c).filter(|s| s.count() > 0),
        _ => None,
    }
}

fn stack_nbt(host: &dyn Host, stack: Option<&ItemStack>) -> Tag {
    Tag::Compound(stack.and_then(|s| s.to_nbt(host)).unwrap_or_default())
}

/// The compartments' filters kept in `Inventory.Compartments` (8, empty ones as `{}`).
pub fn filters_of(host: &dyn Host, nbt: &Compound) -> Vec<Option<Stack>> {
    let list = match nbt.get(&INVENTORY.into()) {
        Some(Tag::Compound(i)) => match i.get(&COMPARTMENTS_KEY.into()) {
            Some(Tag::List(l)) => l.clone(),
            _ => Vec::new(),
        },
        _ => Vec::new(),
    };
    let mut out: Vec<Option<Stack>> =
        list.iter().map(|t| stack_from_nbt(host, t).and_then(|s| slot_of(host, &s))).collect();
    // `deserializeNBT`: anything but eight resets them.
    if out.len() != COMPARTMENTS {
        out = vec![None; COMPARTMENTS];
    }
    out
}

/// The stacks mirrored in `Inventory.Items` (what clients read).
pub fn items_of(host: &dyn Host, nbt: &Compound) -> Vec<Option<Stack>> {
    let mut out = vec![None; SLOTS];
    if let Some(Tag::Compound(i)) = nbt.get(&INVENTORY.into())
        && let Some(Tag::List(l)) = i.get(&"Items".into())
    {
        for t in l {
            let Tag::Compound(c) = t else { continue };
            let slot = kw::get_i32(c, "Slot");
            if (0..SLOTS as i32).contains(&slot)
                && let Some(s) = ItemStack::from_nbt(host, c)
            {
                out[slot as usize] = slot_of(host, &s);
            }
        }
    }
    out
}

/// `Inventory`: Create's `ItemStackHandler.serializeNBT` plus `Compartments`.
fn inventory_nbt(host: &dyn Host, slots: &[Option<Stack>], filters: &[Option<Stack>]) -> Compound {
    let mut items = Vec::new();
    for (i, s) in slots.iter().enumerate() {
        if let Some(s) = s
            && let Some(mut c) = stack_of(s).to_nbt(host)
        {
            c.insert("Slot".into(), Tag::Int(i as i32));
            items.push(Tag::Compound(c));
        }
    }
    let mut out = Compound::new();
    out.insert("Items".into(), Tag::List(items));
    out.insert("Size".into(), Tag::Int(SLOTS as i32));
    out.insert(
        COMPARTMENTS_KEY.into(),
        Tag::List(filters.iter().map(|f| stack_nbt(host, f.as_ref().map(|f| &f.stack))).collect()),
    );
    out
}

/// A random UUID as Java's int array (`UUID.randomUUID`, version 4).
pub fn random_uuid(seed: u64) -> Vec<i32> {
    let mut x = seed ^ 0x9E37_79B9_7F4A_7C15;
    let mut next = || {
        x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = x;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    };
    let (a, b) = (next(), next());
    let a = (a & !0xF000) | 0x4000;
    let b = (b & 0x3FFF_FFFF_FFFF_FFFF) | 0x8000_0000_0000_0000;
    vec![(a >> 32) as i32, a as i32, (b >> 32) as i32, b as i32]
}

pub fn uuid_of(nbt: &Compound) -> Option<Vec<i32>> {
    match nbt.get(&UNIQUE_ID.into()) {
        Some(Tag::IntArray(a)) if a.len() == 4 => Some(a.clone()),
        _ => None,
    }
}

// --- The block entity. ---

/// The toolbox whose menu `player` has open (`isOpenInContainer`): the menu's first slot is
/// backed by the box.
pub fn open_by(host: &dyn Host, player: PlayerRef) -> Option<(String, [i32; 3])> {
    let menu = player.container_menu(host)?;
    if menu.kind(host).flatten().as_deref() != Some(MENU) {
        return None;
    }
    match menu.slot_backing(host, 0)? {
        mod_api::MenuSlotBacking::BlockEntity { level, pos, .. } => Some((level.dimension_id().to_owned(), pos)),
        _ => None,
    }
}

/// How many players have the box's menu open (`openCount`), for the lid.
fn open_count(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> i32 {
    let dim = level.dimension_id();
    level
        .online_players(host)
        .unwrap_or_default()
        .into_iter()
        .filter(|p| open_by(host, *p).is_some_and(|(d, q)| d == dim && q == pos))
        .count() as i32
}

pub struct ToolboxEntity;

#[mod_api::horizon_part]
impl BlockPart for ToolboxEntity {}

#[mod_api::horizon_part]
impl BlockEntityPart for ToolboxEntity {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let Some(level) = host.level(host.dimension()) else { return };
        let pos = event.pos;
        let entity = &mut event.entity;
        if entity.items.len() < SLOTS {
            entity.items.resize(SLOTS, None);
        }
        let mut slots: Vec<Option<Stack>> =
            entity.items.iter().take(SLOTS).map(|s| s.as_ref().and_then(|s| slot_of(&*host, s))).collect();
        let before = slots.clone();
        let mut filters = filters_of(&*host, &entity.nbt);
        let mut changed = false;
        // `onContentsChanged` settles on the server.
        for c in 0..COMPARTMENTS {
            inv::settle(&mut slots, c);
        }
        changed |= inv::fill_filters(&slots, &mut filters);
        // `tickPlayers`: equipped hotbar slots kept half full.
        changed |= super::handler::tick_players(host, level, pos, &mut slots, &filters);
        if slots != before {
            for (i, s) in slots.iter().enumerate() {
                entity.items[i] = s.as_ref().map(stack_of);
            }
            changed = true;
        }
        let mut nbt_changed = false;
        if uuid_of(&entity.nbt).is_none() {
            let seed = (pos[0] as u64) << 40 ^ (pos[1] as u64) << 20 ^ pos[2] as u64 ^ level.game_time(&*host).unwrap_or(0) as u64;
            entity.nbt.insert(UNIQUE_ID.into(), Tag::IntArray(random_uuid(seed)));
            nbt_changed = true;
        }
        let inventory = Tag::Compound(inventory_nbt(&*host, &slots, &filters));
        if entity.nbt.get(&INVENTORY.into()) != Some(&inventory) {
            entity.nbt.insert(INVENTORY.into(), inventory);
            nbt_changed = true;
        }
        let open = open_count(&*host, level, pos);
        if kw::get_i32(&entity.nbt, OPEN_COUNT) != open {
            entity.nbt.insert(OPEN_COUNT.into(), Tag::Int(open));
            nbt_changed = true;
        }
        if nbt_changed {
            crate::features::shared().kinetics.sync(level.dimension_id(), pos);
        }
        super::handler::loaded(level.dimension_id(), pos);
        *event.reply = if changed || nbt_changed {
            mod_api::BlockEntityTickReply::Changed
        } else {
            mod_api::BlockEntityTickReply::Unchanged
        };
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        Some(event.entity.nbt.clone())
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        draw(host, event);
    }

    /// `ToolboxMenu.addSlots` and `ToolboxScreen.init`: the first slot of each compartment
    /// around the box, the other three off screen; the player inventory at (8, 165) of the menu,
    /// which sits 30 + 11 in from the screen's left (`setWindowSize(30 + BG.w, ...)`,
    /// `setWindowOffset(-11, 0)`).
    fn screen(&self, _host: &dyn Host, _event: &mut ScreenEvent<'_>) -> Option<Screen> {
        let bg = crate::ui::textures::TOOLBOX;
        let player = crate::ui::textures::PLAYER_INVENTORY;
        let (x, y) = (79.0, 37.0);
        let xs = [x, x + 33.0, x + 66.0, x + 66.0 + 6.0, x + 66.0, x + 33.0, x, x - 6.0];
        let ys = [y, y - 6.0, y, y + 33.0, y + 66.0, y + 66.0 + 6.0, y + 66.0, y + 33.0];
        let mut slots = Vec::with_capacity(SLOTS);
        for c in 0..COMPARTMENTS {
            slots.push(Some([xs[c], ys[c]]));
            // Create's hidden slots sit at (-10000, -10000): off screen but still in the menu,
            // so shift-clicks fill them (a `None` slot would leave the menu).
            for _ in 1..STACKS_PER_COMPARTMENT {
                slots.push(Some([-10000.0, -10000.0]));
            }
        }
        Some(Screen {
            width: 30.0 + bg.w,
            height: bg.h + player.h - 24.0,
            slots,
            inventory_x: 8.0,
            inventory_y: 165.0,
            own_labels: true,
            own_background: true,
            recipe_book: None,
            recipe_book_toggle: None,
        })
    }

    fn screen_draw(&self, host: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        super::radial::draw_toolbox_background(host, event);
    }
}

/// `ToolboxMenu`'s slots: one kind per compartment (`ToolboxInventory.isItemValid`), no
/// shulker boxes (`canFitInsideContainerItems`).
pub struct ToolboxMenu;

#[mod_api::horizon_part]
impl mod_api::MenuPart for ToolboxMenu {
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.container != mod_api::MenuContainer::Main || event.slot >= SLOTS {
            return;
        }
        let id = event.stack.item().id(host);
        if id.ends_with("shulker_box") {
            event.may_place = false;
            return;
        }
        let Some(stack) = slot_of(host, event.stack) else { return };
        let compartment = event.slot / STACKS_PER_COMPARTMENT;
        let filters = event
            .context
            .pos
            .and_then(|p| {
                let level = host.level(host.dimension())?;
                host.block_entity(level, p)?.data(host)
            })
            .map(|nbt| filters_of(host, &nbt))
            .unwrap_or_else(|| vec![None; COMPARTMENTS]);
        let others: Vec<Option<Stack>> = (0..STACKS_PER_COMPARTMENT)
            .map(|i| compartment * STACKS_PER_COMPARTMENT + i)
            .filter(|i| *i != event.slot)
            .map(|i| event.context.slot(mod_api::MenuContainer::Main, i).and_then(|s| slot_of(host, s)))
            .collect();
        let others: Vec<Option<&Stack>> = others.iter().map(|o| o.as_ref()).collect();
        event.may_place &= inv::may_place(filters[compartment].as_ref(), &stack, &others, false);
    }
}

fn dye_colour(id: &str) -> Option<&'static str> {
    let c = id.strip_prefix("minecraft:")?.strip_suffix("_dye")?;
    COLOURS.iter().copied().find(|x| *x == c)
}

/// `ToolboxBlock.useItemOn`, before the game opens the menu: a dye of another colour dyes the
/// box (both sides answer); otherwise the game opens the menu.
pub fn use_item_on_block(host: HostSide, event: &mut mod_api::UseItemOnBlockEvent<'_>) -> Flow {
    if event.phase != mod_api::UsePhase::Block {
        return Flow::Continue;
    }
    let click = event.click;
    let h: &dyn Host = match &host {
        HostSide::Server(h) => &**h,
        HostSide::Client(h) => &**h,
    };
    let Some(level) = h.level(click.dimension.key().id()) else { return Flow::Continue };
    let Some(block) = level.block(h, click.pos).map(|b| b.id(h)) else { return Flow::Continue };
    let Some(colour) = colour_of(&block) else { return Flow::Continue };
    if crate::wrench::sneaking(h, click.player_entity_id) {
        return Flow::Continue;
    }
    let dye = click.stack.filter(|s| s.count() > 0).and_then(|s| dye_colour(&s.item().id(h)));
    if let Some(dye) = dye
        && dye != colour
    {
        if let HostSide::Server(host) = host {
            dye_box(host, level, click.pos, dye);
        }
        *event.cancellation_result = InteractionResult::Success;
        return Flow::Cancel;
    }
    Flow::Continue
}

/// `BlockHelper.copyProperties` onto the dye's toolbox; the contents stay (Create keeps the
/// block entity when a toolbox becomes another toolbox).
fn dye_box(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], colour: &str) {
    let Some(state) = level.block_state(&*host, pos) else { return };
    let old = host.block_state_string(state).unwrap_or_default();
    let props = old.find('[').map(|i| &old[i..]).unwrap_or("");
    let Some(new) = host.block_state_id(&format!("create:{colour}_toolbox{props}")) else { return };
    let entity = host.block_entity(level, pos);
    let data = entity.and_then(|e| e.data(&*host)).unwrap_or_default();
    let items: Vec<Option<ItemStack>> =
        (0..SLOTS as u32).map(|i| entity.and_then(|e| e.item_slot(&*host, i).ok().flatten())).collect();
    if level.set_block(host, pos, new, mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS).is_err() {
        return;
    }
    restore(host, level, pos, &data, &items);
}

/// Writes a box's data and container back (after the block changed under it).
fn restore(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], data: &Compound, items: &[Option<ItemStack>]) {
    let Some(entity) = host.block_entity(level, pos) else { return };
    let _ = entity.merge_data(host, data.clone());
    let _ = host.transaction(|host, tx| {
        for (i, s) in items.iter().enumerate() {
            let _ = entity.set_item_slot(host, tx, i as u32, s.clone());
        }
        Ok::<(), ()>(())
    });
    crate::features::shared().kinetics.sync(level.dimension_id(), pos);
}

/// The item of a box (`getCloneItemStack` with its components): `create:toolbox_inventory`,
/// `create:toolbox_uuid` and the box's name.
pub fn item_of(host: &dyn Host, block_id: &str, data: &Compound, items: &[Option<ItemStack>]) -> Option<ItemStack> {
    let key = host.item_key(&mod_api::Identifier::parse(block_id).ok()?)?;
    let mut stack = ItemStack::new(key, 1)?;
    let mut contents = Compound::new();
    for (i, s) in items.iter().enumerate() {
        if let Some(s) = s.as_ref().filter(|s| s.count() > 0)
            && let Some(c) = s.to_nbt(host)
        {
            contents.insert(i.to_string().as_str().into(), Tag::Compound(c));
        }
    }
    let mut slots = Compound::new();
    slots.insert("items".into(), Tag::Compound(contents));
    slots.insert("size".into(), Tag::Int(SLOTS as i32));
    let filters = filters_of(host, data);
    let mut inventory = Compound::new();
    inventory.insert("items".into(), Tag::Compound(slots));
    inventory.insert(
        "filters".into(),
        Tag::List(filters.iter().map(|f| stack_nbt(host, f.as_ref().map(|f| &f.stack))).collect()),
    );
    let mut patch = Compound::new();
    patch.insert(INVENTORY_COMPONENT.into(), Tag::Compound(inventory));
    if let Some(uuid) = uuid_of(data) {
        patch.insert(UUID_COMPONENT.into(), Tag::IntArray(uuid));
    }
    if let Some(name) = data.get(&CUSTOM_NAME.into()) {
        patch.insert("minecraft:custom_name".into(), name.clone());
    }
    let _ = stack.apply_components(&patch);
    Some(stack)
}

/// `ToolboxBlock.setPlacedBy`: the box takes the item's contents, UUID and name.
pub fn placed(host: &mut dyn ServerHost, event: &mod_api::OnBlockPlacedByEvent<'_>) {
    let Some(level) = host.level(host.dimension()) else { return };
    let Some(components) = event.stack.components().map(|c| c.as_nbt().clone()) else { return };
    let mut data = Compound::new();
    let mut items: Vec<Option<ItemStack>> = vec![None; SLOTS];
    if let Some(Tag::Compound(inv)) = components.get(&INVENTORY_COMPONENT.into()) {
        if let Some(Tag::Compound(slots)) = inv.get(&"items".into())
            && let Some(Tag::Compound(list)) = slots.get(&"items".into())
        {
            for (k, v) in list {
                let Ok(i) = k.to_string_lossy().parse::<usize>() else { continue };
                if i < SLOTS {
                    items[i] = stack_from_nbt(&*host, v);
                }
            }
        }
        let filters = match inv.get(&"filters".into()) {
            Some(Tag::List(l)) => l.clone(),
            _ => Vec::new(),
        };
        let mut i = Compound::new();
        i.insert(COMPARTMENTS_KEY.into(), Tag::List(filters));
        data.insert(INVENTORY.into(), Tag::Compound(i));
    }
    if let Some(Tag::IntArray(uuid)) = components.get(&UUID_COMPONENT.into()) {
        data.insert(UNIQUE_ID.into(), Tag::IntArray(uuid.clone()));
    }
    if let Some(name) = components.get(&"minecraft:custom_name".into()) {
        data.insert(CUSTOM_NAME.into(), name.clone());
    }
    restore(host, level, event.pos, &data, &items);
}

/// The toolbox items: placing one restores what it carried.
pub struct ToolboxItem;

#[mod_api::horizon_part]
impl ItemPart for ToolboxItem {
    fn on_block_placed_by(&self, host: &mut dyn ServerHost, event: &mut mod_api::OnBlockPlacedByEvent<'_>) {
        placed(host, event);
    }
}

/// `ToolboxBlock.attack`: a player (not sneaking or otherwise) hitting the box picks it up with
/// what it holds, after the boxes' equipped players are let go (`unequipTracked`).
pub fn attack(host: &mut dyn ServerHost, player: PlayerRef, level: LevelRef, pos: [i32; 3], block_id: &str) -> bool {
    if player.is_spectator(&*host) == Some(true) {
        return false;
    }
    super::handler::unequip_tracked(host, level, pos);
    let Some(entity) = host.block_entity(level, pos) else { return false };
    let data = entity.data(&*host).unwrap_or_default();
    let items: Vec<Option<ItemStack>> = (0..SLOTS as u32).map(|i| entity.item_slot(&*host, i).ok().flatten()).collect();
    let Some(stack) = item_of(&*host, block_id, &data, &items) else { return false };
    let before = level.block_state(&*host, pos);
    let _ = level.destroy_block(host, pos, false, None, false);
    if level.block_state(&*host, pos) != before {
        give_back(host, player, stack);
    }
    true
}

/// `Inventory.placeItemBackInInventory`: the selected slot when it is empty or stacks, then
/// anywhere, then dropped.
pub fn give_back(host: &mut dyn ServerHost, player: PlayerRef, stack: ItemStack) {
    let _ = player.give_stack(host, stack);
}

/// The box's drops (`block_drops`): the loot table's toolbox item with the box's components.
pub fn drops(level: &dyn mod_api::LevelHost, event: &mut mod_api::BlockDropsEvent<'_>) -> Flow {
    let Some(block) = level.state_block(event.state) else { return Flow::Continue };
    if !is_toolbox(block) {
        return Flow::Continue;
    }
    let Some(entity) = event.block_entity else { return Flow::Continue };
    let Some(data) = level.block_entity_data(entity) else { return Flow::Continue };
    let Some(key) = DROP_KEYS.lock().unwrap().iter().find(|(c, _)| block.ends_with(&format!(":{c}_toolbox"))).map(|e| e.1)
    else {
        return Flow::Continue;
    };
    for d in event.drops.iter_mut() {
        if d.stack.item() != key {
            continue;
        }
        let mut patch = Compound::new();
        let mut contents = Compound::new();
        if let Some(Tag::List(items)) = data.get(&"Items".into()) {
            for t in items {
                let Tag::Compound(c) = t else { continue };
                let slot = kw::get_i32(c, "Slot");
                let mut c = c.clone();
                c.remove(&"Slot".into());
                contents.insert(slot.to_string().as_str().into(), Tag::Compound(c));
            }
        }
        let mut slots = Compound::new();
        slots.insert("items".into(), Tag::Compound(contents));
        slots.insert("size".into(), Tag::Int(SLOTS as i32));
        let mut inventory = Compound::new();
        inventory.insert("items".into(), Tag::Compound(slots));
        let filters = match data.get(&INVENTORY.into()) {
            Some(Tag::Compound(i)) => match i.get(&COMPARTMENTS_KEY.into()) {
                Some(Tag::List(l)) if l.len() == COMPARTMENTS => l.clone(),
                _ => vec![Tag::Compound(Compound::new()); COMPARTMENTS],
            },
            _ => vec![Tag::Compound(Compound::new()); COMPARTMENTS],
        };
        inventory.insert("filters".into(), Tag::List(filters));
        patch.insert(INVENTORY_COMPONENT.into(), Tag::Compound(inventory));
        if let Some(uuid) = uuid_of(&data) {
            patch.insert(UUID_COMPONENT.into(), Tag::IntArray(uuid));
        }
        if let Some(name) = data.get(&CUSTOM_NAME.into()) {
            patch.insert("minecraft:custom_name".into(), name.clone());
        }
        let _ = d.stack.apply_components(&patch);
    }
    Flow::Continue
}

/// The toolbox items' keys by colour (block drops have no `Host` to name an item by).
pub static DROP_KEYS: Mutex<Vec<(&'static str, mod_api::ItemKey)>> = Mutex::new(Vec::new());

pub fn register(registrar: &mut dyn Registrar) {
    let blocks: Vec<String> = COLOURS.iter().map(|c| format!("{c}_toolbox")).collect();
    let names: Vec<&str> = blocks.iter().map(|s| s.as_str()).collect();
    let ty = registrar.block_entity_type("toolbox").blocks(&names).build();
    let _ = registrar.block_entity_part(&ty, ToolboxEntity);
    registrar.menu_part(MENU, ToolboxMenu);
    let mut keys = DROP_KEYS.lock().unwrap();
    for c in COLOURS {
        let id = format!("create:{c}_toolbox");
        let block = registrar.block_key(&id);
        // `ToolboxBlockEntity.registerCapabilities`: the whole inventory from every side.
        let all: Vec<usize> = (0..SLOTS).collect();
        registrar.block_container(
            &block,
            mod_api::ModContainer {
                slots: SLOTS,
                faces: std::array::from_fn(|_| all.clone()),
                inputs: all.clone(),
                outputs: all.clone(),
                menu: Some(MENU.into()),
            },
        );
        registrar.block_container_keeps_contents(&block);
        let item = registrar.item_key(&id);
        registrar.item_part(item, ToolboxItem);
        keys.push((c, item));
    }
}

/// A click in a toolbox menu (`ToolboxMenu.clicked`), before the game runs it:
///
/// - a pickup with a stack that shares the clicked compartment goes to its last slot (so the
///   compartment fills past its first stack);
/// - an empty-handed pickup on an empty compartment forgets its filter.
pub fn container_click(host: &mut dyn ServerHost, event: &mut mod_api::ContainerClickEvent<'_>) -> Flow {
    if event.mode != 0 || event.slot < 0 || event.slot as usize >= SLOTS || event.window == 0 {
        return Flow::Continue;
    }
    let Some(player) = host.player(event.player) else { return Flow::Continue };
    let Some((dim, pos)) = open_by(&*host, player) else { return Flow::Continue };
    let Some(level) = host.level(&dim) else { return Flow::Continue };
    let slot = event.slot as usize;
    let compartment = slot / STACKS_PER_COMPARTMENT;
    let carried = event.carried.and_then(|s| slot_of(&*host, s));
    let clicked = event.clicked.and_then(|s| slot_of(&*host, s));
    match (carried, clicked) {
        (None, None) => {
            let Some(entity) = host.block_entity(level, pos) else { return Flow::Continue };
            let data = entity.data(&*host).unwrap_or_default();
            let mut filters = filters_of(&*host, &data);
            if filters[compartment].is_some() {
                filters[compartment] = None;
                let mut inventory = match data.get(&INVENTORY.into()) {
                    Some(Tag::Compound(c)) => c.clone(),
                    _ => Compound::new(),
                };
                inventory.insert(
                    COMPARTMENTS_KEY.into(),
                    Tag::List(filters.iter().map(|f| stack_nbt(&*host, f.as_ref().map(|f| &f.stack))).collect()),
                );
                let mut write = Compound::new();
                write.insert(INVENTORY.into(), Tag::Compound(inventory));
                let _ = entity.merge_data(host, write);
                crate::features::shared().kinetics.sync(&dim, pos);
            }
            Flow::Continue
        }
        (Some(carried), Some(clicked)) if inv::can_share(&clicked, &carried) && slot % STACKS_PER_COMPARTMENT != 3 => {
            let Some(menu) = player.container_menu(&*host) else { return Flow::Continue };
            let target = mod_api::ItemPlace::MenuSlot { menu, slot: compartment * STACKS_PER_COMPARTMENT + 3 };
            let cursor = menu.cursor();
            let amount = if event.button == 1 { 1 } else { carried.count };
            let resource = ItemResource::of(&carried.stack);
            let _ = host.transaction(|host, tx| {
                let fit = target.insert(host, tx, &resource, amount);
                if fit == 0 || cursor.extract(host, tx, &resource, fit) == fit { Ok(()) } else { Err(()) }
            });
            Flow::Cancel
        }
        _ => Flow::Continue,
    }
}

// --- Drawing (`ToolboxRenderer`). ---

/// Lid and drawers as the client last drew them: position -> (lid, drawers, time).
static ANIM: Mutex<Option<HashMap<[i32; 3], (f32, f32, f64)>>> = Mutex::new(None);

/// `AngleHelper`-style turn of the box's model: the partials are drawn for a box facing north.
fn facing_angle(facing: Dir) -> f32 {
    // `rotateYDegrees(-facing.getOpposite().toYRot())`.
    match facing {
        Dir::North => 0.0,
        Dir::East => -90.0,
        Dir::South => -180.0,
        _ => -270.0,
    }
}

fn draw(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    let Some(colour) = colour_of(event.block) else { return };
    let facing = crate::redstone::state::prop(host, event.state, "facing").and_then(|f| Dir::parse(&f)).unwrap_or(Dir::North);
    let open = kw::get_i32(&event.entity.nbt, OPEN_COUNT) > 0;
    let draw = &mut *event.draw;
    let now = draw.animation_time();
    // `lid.chase(open, 0.2, LINEAR)`, `drawers.chase(open, 0.2, EXP)`, by elapsed ticks.
    let (lid, drawers) = {
        let mut guard = ANIM.lock().unwrap();
        let map = guard.get_or_insert_with(HashMap::new);
        let e = map.entry(event.pos).or_insert((if open { 1.0 } else { 0.0 }, if open { 1.0 } else { 0.0 }, now));
        let dt = ((now - e.2).max(0.0) as f32).min(20.0);
        let target = if open { 1.0 } else { 0.0 };
        let mut lid = e.0;
        let mut drawers = e.1;
        let mut t = dt;
        while t > 0.0 {
            let step = t.min(1.0);
            let d = (target - lid).clamp(-0.2 * step, 0.2 * step);
            lid += d;
            drawers += (target - drawers) * (0.2 * step);
            t -= step;
        }
        *e = (lid, drawers, now);
        (lid, drawers)
    };
    let models = &crate::features::shared().models;
    let centre = [0.5, 0.5, 0.5];
    let angle = facing_angle(facing);
    if let Some(model) = models.get(&format!("toolbox_lid_{colour}"), Dir::North) {
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], angle, centre);
        draw.rotate_about([1.0, 0.0, 0.0], 135.0 * lid, [0.0, 0.375, 0.75]);
        let _ = draw.terrain_model(model, TerrainModelOptions::default());
        draw.pop();
    }
    if let Some(model) = models.get("toolbox_drawer", Dir::North) {
        for offset in [0.0f32, 1.0] {
            draw.push();
            draw.rotate_about([0.0, 1.0, 0.0], angle, centre);
            draw.translate([0.0, offset / 8.0, -drawers * 0.175 * (2.0 - offset)]);
            let _ = draw.terrain_model(model, TerrainModelOptions::default());
            draw.pop();
        }
    }
}

/// The partial models the renderer draws.
pub fn parts() -> &'static [crate::features::Part] {
    &[
        ("toolbox_drawer", "create:block/toolbox/drawer", Dir::North),
        ("toolbox_lid_white", "create:block/toolbox/lid/white", Dir::North),
        ("toolbox_lid_orange", "create:block/toolbox/lid/orange", Dir::North),
        ("toolbox_lid_magenta", "create:block/toolbox/lid/magenta", Dir::North),
        ("toolbox_lid_light_blue", "create:block/toolbox/lid/light_blue", Dir::North),
        ("toolbox_lid_yellow", "create:block/toolbox/lid/yellow", Dir::North),
        ("toolbox_lid_lime", "create:block/toolbox/lid/lime", Dir::North),
        ("toolbox_lid_pink", "create:block/toolbox/lid/pink", Dir::North),
        ("toolbox_lid_gray", "create:block/toolbox/lid/gray", Dir::North),
        ("toolbox_lid_light_gray", "create:block/toolbox/lid/light_gray", Dir::North),
        ("toolbox_lid_cyan", "create:block/toolbox/lid/cyan", Dir::North),
        ("toolbox_lid_purple", "create:block/toolbox/lid/purple", Dir::North),
        ("toolbox_lid_blue", "create:block/toolbox/lid/blue", Dir::North),
        ("toolbox_lid_brown", "create:block/toolbox/lid/brown", Dir::North),
        ("toolbox_lid_green", "create:block/toolbox/lid/green", Dir::North),
        ("toolbox_lid_red", "create:block/toolbox/lid/red", Dir::North),
        ("toolbox_lid_black", "create:block/toolbox/lid/black", Dir::North),
    ]
}

/// What a client knows of a box near it (its copy of the block entity): filters and stacks.
pub struct ClientBox {
    pub pos: [i32; 3],
    pub colour: &'static str,
    pub uuid: Vec<i32>,
    pub name: Option<String>,
    pub filters: Vec<Option<Stack>>,
    pub items: Vec<Option<Stack>>,
}

pub fn client_box(host: &dyn ClientHost, level: LevelRef, pos: [i32; 3]) -> Option<ClientBox> {
    let block = level.block(host, pos)?.id(host);
    let colour = colour_of(&block)?;
    let nbt = host.block_entity(level, pos)?.data(host)?;
    Some(ClientBox {
        pos,
        colour,
        uuid: uuid_of(&nbt)?,
        name: nbt.get(&CUSTOM_NAME.into()).and_then(super::radial::plain_name),
        filters: filters_of(host, &nbt),
        items: items_of(host, &nbt),
    })
}

/// The main hand's stack and whether it is empty, for a click's checks.
pub fn held(host: &dyn Host, player: PlayerRef) -> Option<ItemStack> {
    mod_api::LivingRef::new(player.entity()).hand_item(host, Hand::Main).filter(|s| s.count() > 0)
}
