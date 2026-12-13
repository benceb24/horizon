//! The clipboard: its data (`ClipboardContent`, `ClipboardEntry`), the item and the block
//! (`ClipboardBlockItem`, `ClipboardBlock`, `ClipboardBlockEntity`), the edit packet
//! (`ClipboardEditPacket`), and copying settings between blocks
//! (`ClipboardValueSettingsHandler`).
//!
//! The item keeps Create's component, `create:clipboard_content`:
//!
//! ```text
//! {type: "empty" | "written" | "editing",
//!  pages: [[{checked: bool, text: <text component>, icon: <item stack or {}>, item_amount: int}, ...], ...],
//!  read_only: bool, previously_opened_page: int, copied_values: {<key>: {...}} (optional)}
//! ```
//!
//! A placed clipboard keeps the item's components in its block entity data as `components`
//! (`{"create:clipboard_content": {...}}`), and drops or picks up with them.

use std::sync::{Mutex, OnceLock};

use mod_api::{
    BlockEntityPart, BlockEntityUpdateTagEvent, BlockPart, ClientHost, Compound, Flow, Hand, Host, HostSide,
    InteractionResult, ItemPart, ItemStack, LevelRef, LivingRef, PayloadCodec, PayloadId, PlayerRef, Registrar,
    ServerHost, Tag, Text, ToServer, VarInt,
};

use crate::kinetics::geometry::Dir;
use crate::kinetics::world as kw;
use crate::logistics::value_box::{self, Found, Kind};

pub const ID: &str = "create:clipboard";
pub const COMPONENT: &str = "create:clipboard_content";
/// The block entity's copy of the item's components.
pub const COMPONENTS: &str = "components";
pub const MAX_PAGES: usize = 50;
const LINK: &str = "create:redstone_link";

// --- The data. ---

/// `ClipboardEntry`.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub checked: bool,
    /// The text as plain characters (what the editor edits).
    pub text: String,
    /// The text component as saved, kept while `text` is unchanged (styled checklist lines).
    pub raw: Option<Tag>,
    /// The icon's stack NBT (`displayItem`).
    pub icon: Option<Compound>,
    pub item_amount: i32,
}

impl Entry {
    pub fn new(checked: bool, text: &str) -> Self {
        Entry { checked, text: text.to_owned(), raw: None, icon: None, item_amount: 0 }
    }

    fn to_nbt(&self) -> Compound {
        let mut c = Compound::new();
        c.insert("checked".into(), kw::bool_tag(self.checked));
        let text = match &self.raw {
            Some(raw) => raw.clone(),
            None => Tag::String(self.text.as_str().into()),
        };
        c.insert("text".into(), text);
        c.insert("icon".into(), Tag::Compound(self.icon.clone().unwrap_or_default()));
        c.insert("item_amount".into(), Tag::Int(self.item_amount));
        c
    }

    fn from_nbt(host: &dyn Host, c: &Compound) -> Self {
        let raw = c.get(&"text".into()).cloned();
        let _ = host;
        let text = raw.as_ref().map(text_of).unwrap_or_default();
        let raw = raw.filter(|t| !matches!(t, Tag::String(_)));
        let icon = match c.get(&"icon".into()) {
            Some(Tag::Compound(i)) if !i.is_empty() => Some(i.clone()),
            _ => None,
        };
        Entry { checked: kw::get_bool(c, "checked"), text, raw, icon, item_amount: kw::get_i32(c, "item_amount") }
    }

    /// Sets the text the editor typed (the styled original is gone).
    pub fn set_text(&mut self, text: String) {
        if text != self.text {
            self.text = text;
            self.raw = None;
        }
    }
}

/// A text component tag's characters (`getString`), with a translated part as its key (the
/// screen shows the client's translation).
pub fn text_of(tag: &Tag) -> String {
    match tag {
        Tag::String(s) => s.to_string_lossy(),
        Tag::List(l) => l.iter().map(text_of).collect(),
        Tag::Compound(c) => {
            let mut out = match (c.get(&"text".into()), c.get(&"translate".into())) {
                (Some(Tag::String(t)), _) => t.to_string_lossy(),
                (_, Some(Tag::String(t))) => t.to_string_lossy(),
                _ => String::new(),
            };
            if let Some(extra) = c.get(&"extra".into()) {
                out.push_str(&text_of(extra));
            }
            out
        }
        _ => String::new(),
    }
}

/// `ClipboardOverrides.ClipboardType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Type {
    Empty,
    Written,
    Editing,
}

impl Type {
    fn name(self) -> &'static str {
        match self {
            Type::Empty => "empty",
            Type::Written => "written",
            Type::Editing => "editing",
        }
    }

    fn parse(s: &str) -> Self {
        match s {
            "written" => Type::Written,
            "editing" => Type::Editing,
            _ => Type::Empty,
        }
    }
}

/// `ClipboardContent`.
#[derive(Clone, Debug, PartialEq)]
pub struct Content {
    pub kind: Type,
    pub pages: Vec<Vec<Entry>>,
    pub read_only: bool,
    pub previously_opened_page: i32,
    pub copied_values: Option<Compound>,
}

impl Default for Content {
    /// `ClipboardContent.EMPTY`.
    fn default() -> Self {
        Content { kind: Type::Empty, pages: Vec::new(), read_only: false, previously_opened_page: 0, copied_values: None }
    }
}

impl Content {
    pub fn to_nbt(&self) -> Compound {
        let mut c = Compound::new();
        c.insert("type".into(), Tag::String(self.kind.name().into()));
        c.insert(
            "pages".into(),
            Tag::List(
                self.pages
                    .iter()
                    .map(|p| Tag::List(p.iter().map(|e| Tag::Compound(e.to_nbt())).collect()))
                    .collect(),
            ),
        );
        c.insert("read_only".into(), kw::bool_tag(self.read_only));
        c.insert("previously_opened_page".into(), Tag::Int(self.previously_opened_page));
        if let Some(v) = &self.copied_values {
            c.insert("copied_values".into(), Tag::Compound(v.clone()));
        }
        c
    }

    pub fn from_nbt(host: &dyn Host, c: &Compound) -> Self {
        let kind = match c.get(&"type".into()) {
            Some(Tag::String(s)) => Type::parse(&s.to_string_lossy()),
            _ => Type::Empty,
        };
        let pages = match c.get(&"pages".into()) {
            Some(Tag::List(l)) => l
                .iter()
                .map(|p| match p {
                    Tag::List(entries) => entries
                        .iter()
                        .filter_map(|e| match e {
                            Tag::Compound(e) => Some(Entry::from_nbt(host, e)),
                            _ => None,
                        })
                        .collect(),
                    _ => Vec::new(),
                })
                .collect(),
            _ => Vec::new(),
        };
        let copied_values = match c.get(&"copied_values".into()) {
            Some(Tag::Compound(v)) => Some(v.clone()),
            _ => None,
        };
        Content {
            kind,
            pages,
            read_only: kw::get_bool(c, "read_only"),
            previously_opened_page: kw::get_i32(c, "previously_opened_page"),
            copied_values,
        }
    }

    /// The content of a component map (`getOrDefault(CLIPBOARD_CONTENT, EMPTY)`), and whether
    /// it had one.
    pub fn of_components(host: &dyn Host, components: Option<&Compound>) -> (Self, bool) {
        match components.and_then(|c| c.get(&COMPONENT.into())) {
            Some(Tag::Compound(c)) => (Content::from_nbt(host, c), true),
            _ => (Content::default(), false),
        }
    }

    pub fn of_stack(host: &dyn Host, stack: &ItemStack) -> (Self, bool) {
        let components = stack.components().map(|c| c.as_nbt().clone());
        Content::of_components(host, components.as_ref())
    }
}

/// A clipboard stack with `content` (or without the component).
pub fn with_content(stack: &ItemStack, content: Option<&Content>) -> ItemStack {
    let mut s = stack.clone();
    let mut patch = Compound::new();
    match content {
        Some(c) => {
            patch.insert(COMPONENT.into(), Tag::Compound(c.to_nbt()));
        }
        None => {
            patch.insert(format!("!{COMPONENT}").as_str().into(), Tag::Compound(Compound::new()));
        }
    }
    let _ = s.apply_components(&patch);
    s
}

/// `ClipboardValueSettingsHandler.interact`'s merge: the other clipboard's lines this one lacks
/// (by text), on pages of at most twelve.
pub fn merge(into: &mut Content, from: &Content) {
    let mut add = Vec::new();
    for page in &from.pages {
        for entry in page {
            if into.pages.iter().flatten().any(|e| e.text == entry.text) {
                continue;
            }
            let mut e = Entry::new(entry.checked, &entry.text);
            e.raw = entry.raw.clone();
            add.push(e);
        }
    }
    for entry in add {
        let page = match into.pages.iter().position(|p| p.len() <= 11) {
            Some(i) => i,
            None => {
                into.pages.push(Vec::new());
                into.pages.len() - 1
            }
        };
        into.pages[page].push(entry);
        into.kind = Type::Written;
    }
}

// --- The edit packet. ---

/// `ClipboardEditPacket`: the content as NBT (None removes it), for the clipboard in a hotbar
/// slot, or the one at a block.
#[derive(Debug, Clone, PayloadCodec)]
pub struct Edit {
    pub hotbar: VarInt,
    pub content: Option<Vec<u8>>,
    pub block: Option<Vec<VarInt>>,
}

static EDIT: OnceLock<ToServer<Edit>> = OnceLock::new();

pub fn send_edit(host: &mut dyn ClientHost, hotbar: usize, content: Option<&Content>, block: Option<[i32; 3]>) {
    let Some(t) = EDIT.get() else { return };
    let p = Edit {
        hotbar: VarInt(hotbar as i32),
        content: content.map(|c| crate::nbt_file::write(&c.to_nbt())),
        block: block.map(|b| b.iter().map(|v| VarInt(*v)).collect()),
    };
    let _ = t.send(host, &p);
}

/// `ClipboardEditPacket.handle`.
fn receive(host: &mut dyn ServerHost, player: PlayerRef, p: &Edit) {
    let content = match &p.content {
        Some(bytes) => match crate::nbt_file::read(bytes) {
            Ok(c) => Some(Content::from_nbt(&*host, &c)),
            Err(_) => return,
        },
        None => None,
    };
    // `clipboardProcessor`: lines with click events are refused (the port keeps no click
    // events: plain text only).
    match p.block.as_ref().filter(|b| b.len() == 3) {
        Some(b) => {
            let pos = [b[0].0, b[1].0, b[2].0];
            let Some(level) = player.level(&*host) else { return };
            if !level.is_loaded(&*host, pos) {
                return;
            }
            // `canInteractWithBlock(pos, 20)`.
            let Some(at) = player.entity().position(&*host) else { return };
            let d: f64 = (0..3).map(|i| (at[i] - (pos[i] as f64 + 0.5)).powi(2)).sum();
            if d > 20.0 * 20.0 {
                return;
            }
            if level.block(&*host, pos).map(|b| b.id(&*host)).as_deref() != Some(ID) {
                return;
            }
            set_block_content(host, level, pos, content.as_ref());
        }
        None => {
            let slot = p.hotbar.0;
            if !(0..9).contains(&slot) {
                return;
            }
            let place = mod_api::ItemPlace::PlayerSlot { player: player.uuid(), slot };
            let Some(stack) = place.stack(host).filter(|s| s.count() > 0) else { return };
            if stack.item().id(&*host) != ID {
                return;
            }
            let new = with_content(&stack, content.as_ref());
            super::handler::set_player_slot(host, player, slot as usize, Some(new));
        }
    }
}

// --- The block. ---

/// The block entity's components (`components()`).
pub fn block_components(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<Compound> {
    let data = host.block_entity(level, pos)?.data(host)?;
    match data.get(&COMPONENTS.into()) {
        Some(Tag::Compound(c)) => Some(c.clone()),
        _ => Some(Compound::new()),
    }
}

/// Sets the block's content (`setComponents` with `CLIPBOARD_CONTENT` set or removed), then
/// `onEditedBy`'s `updateWrittenState`.
pub fn set_block_content(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], content: Option<&Content>) {
    let Some(entity) = host.block_entity(level, pos) else { return };
    let mut components = block_components(&*host, level, pos).unwrap_or_default();
    match content {
        Some(c) => {
            components.insert(COMPONENT.into(), Tag::Compound(c.to_nbt()));
        }
        None => {
            components.remove(&COMPONENT.into());
        }
    }
    let mut write = Compound::new();
    write.insert(COMPONENTS.into(), Tag::Compound(components));
    let _ = entity.merge_data(host, write);
    crate::features::shared().kinetics.sync(level.dimension_id(), pos);
    update_written(host, level, pos, content.is_some());
}

/// `updateWrittenState`: `written` follows whether the block has content.
fn update_written(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], written: bool) {
    let Some(state) = level.block_state(&*host, pos) else { return };
    let Some(s) = host.block_state_string(state) else { return };
    let want = if written { "written=true" } else { "written=false" };
    let other = if written { "written=false" } else { "written=true" };
    if !s.contains(other) {
        return;
    }
    let Some(new) = host.block_state_id(&s.replace(other, want)) else { return };
    let _ = level.set_block(host, pos, new, mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS);
}

/// The clipboard item of a placed clipboard (`getCloneItemStack`: its components).
pub fn item_of_block(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<ItemStack> {
    let key = host.item_key(&mod_api::Identifier::parse(ID).ok()?)?;
    let mut stack = ItemStack::new(key, 1)?;
    if let Some(c) = block_components(host, level, pos)
        && !c.is_empty()
    {
        let _ = stack.apply_components(&c);
    }
    Some(stack)
}

/// `ClipboardBlock.breakAndCollect`: the clipboard goes to the player's empty hand, or back
/// into the inventory.
pub fn break_and_collect(host: &mut dyn ServerHost, player: PlayerRef, level: LevelRef, pos: [i32; 3]) {
    let Some(stack) = item_of_block(&*host, level, pos) else { return };
    let before = level.block_state(&*host, pos);
    let _ = level.destroy_block(host, pos, false, None, false);
    if level.block_state(&*host, pos) == before {
        return;
    }
    let selected = player.selected_slot(&*host).unwrap_or(0);
    let place = mod_api::ItemPlace::PlayerSlot { player: player.uuid(), slot: selected as i32 };
    if place.stack(host).filter(|s| s.count() > 0).is_none() {
        super::handler::set_player_slot(host, player, selected, Some(stack));
    } else {
        let _ = player.give_stack(host, stack);
    }
}

pub struct ClipboardEntity;

#[mod_api::horizon_part]
impl BlockPart for ClipboardEntity {
    /// `ClipboardBlock.getStateForPlacement`: `FaceAttachedHorizontalDirectionalBlock`'s (the
    /// first of the nearest looking directions with a block to hang on), then facing turned
    /// round unless on a wall; `written` from the item's content (set when placed).
    fn state_for_placement(&self, level: &dyn mod_api::LevelHost, event: &mut mod_api::StateForPlacementEvent<'_>) -> Option<Option<mod_api::BlockState>> {
        let ctx = event.context;
        let horizontal = crate::placement::horizontal_looking(ctx.yaw);
        let looking = Dir::nearest_looking(ctx.yaw, ctx.pitch);
        let clicked = Dir::from_offset(crate::fluids::dir_vec(ctx.face))
            .map(|d| d.opposite())
            .filter(|_| !ctx.replace_clicked);
        let pos = [ctx.pos.x, ctx.pos.y, ctx.pos.z];
        let holds = |d: Dir| {
            let n = d.normal();
            level
                .block_state([pos[0] + n[0], pos[1] + n[1], pos[2] + n[2]])
                .and_then(|s| level.state_block(s).map(|b| !matches!(b, "minecraft:air" | "minecraft:cave_air" | "minecraft:water")))
                .unwrap_or(false)
        };
        let order = clicked.into_iter().chain([looking]).chain(Dir::ALL);
        let Some(pick) = order.clone().find(|&d| holds(d)) else { return Some(None) };
        let (face, facing) = crate::redstone::logic::lever::placement(pick, horizontal);
        let facing = if face == "wall" { facing } else { facing.opposite() };
        let s = level.state_with_property(event.state, "face", face)?;
        let s = level.state_with_property(s, "facing", facing.name())?;
        Some(Some(s))
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for ClipboardEntity {
    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        Some(event.entity.nbt.clone())
    }
}

/// The item: a use opens the screen (sneaking: placed); placing it gives the block its content.
pub struct ClipboardItem;

#[mod_api::horizon_part]
impl ItemPart for ClipboardItem {
    /// `useOn`: sneaking places it; otherwise `use`.
    fn use_on(&self, host: HostSide<'_>, event: &mut mod_api::UseOnEvent<'_>) -> Option<InteractionResult> {
        let h: &dyn Host = match &host {
            HostSide::Server(h) => &**h,
            HostSide::Client(h) => &**h,
        };
        if crate::wrench::sneaking(h, event.player_entity_id) {
            return None;
        }
        Some(use_item(host, event.hand, event.player, event.stack))
    }

    fn use_item(&self, host: HostSide<'_>, event: &mut mod_api::UseItemEvent<'_>) -> Option<InteractionResult> {
        Some(use_item(host, event.hand, event.player, event.stack))
    }

    /// `updateCustomBlockEntityTag` with vanilla's component copy: the block keeps the item's
    /// components, and is written when it has content.
    fn on_block_placed_by(&self, host: &mut dyn ServerHost, event: &mut mod_api::OnBlockPlacedByEvent<'_>) {
        let Some(level) = host.level(host.dimension()) else { return };
        let (content, has) = Content::of_stack(&*host, event.stack);
        set_block_content(host, level, event.pos, has.then_some(&content));
    }
}

/// `ClipboardBlockItem.use`: the main hand opens the screen (on the client) and the item becomes
/// "editing".
fn use_item(host: HostSide<'_>, hand: Hand, player: u128, stack: &ItemStack) -> InteractionResult {
    if hand == Hand::Off {
        return InteractionResult::Pass;
    }
    match host {
        HostSide::Client(h) => {
            let slot = h.local_player().and_then(|p| p.selected_slot(&*h)).unwrap_or(0);
            let components = stack.components().map(|c| c.as_nbt().clone());
            super::clipboard_screen::request_open(slot, components, None);
        }
        HostSide::Server(h) => {
            let (mut content, _) = Content::of_stack(&*h, stack);
            content.kind = Type::Editing;
            if let Some(p) = h.player(player) {
                let living = LivingRef::new(p.entity());
                let _ = living.set_hand_item(h, Hand::Main, Some(with_content(stack, Some(&content))));
            }
        }
    }
    InteractionResult::Success
}

/// Clicks on a placed clipboard with something other than a clipboard (`useWithoutItem`):
/// sneaking with an empty hand picks it up; otherwise the client opens its screen.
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
    if level.block(h, click.pos).map(|b| b.id(h)).as_deref() != Some(ID) {
        return Flow::Continue;
    }
    let held = click.stack.filter(|s| s.count() > 0);
    if held.is_some_and(|s| s.item().id(h) == ID) {
        return Flow::Continue;
    }
    let sneaking = crate::wrench::sneaking(h, click.player_entity_id);
    if sneaking && held.is_some() {
        return Flow::Continue;
    }
    if click.hand != Hand::Main {
        return Flow::Continue;
    }
    match host {
        HostSide::Server(host) => {
            if sneaking && let Some(player) = host.player(click.player) {
                break_and_collect(host, player, level, click.pos);
            }
        }
        HostSide::Client(host) => {
            if !sneaking {
                let slot = host.local_player().and_then(|p| p.selected_slot(&*host)).unwrap_or(0);
                let components = block_components(&*host, level, click.pos);
                super::clipboard_screen::request_open(slot, components, Some(click.pos));
            }
        }
    }
    *event.cancellation_result = InteractionResult::Success;
    Flow::Cancel
}

/// The clipboard's drop carries its components (`getDrops`): the port's own drop is a plain
/// clipboard.
pub fn drops(level: &dyn mod_api::LevelHost, event: &mut mod_api::BlockDropsEvent<'_>) -> Flow {
    if level.state_block(event.state) != Some(ID) {
        return Flow::Continue;
    }
    let Some(entity) = event.block_entity else { return Flow::Continue };
    let Some(data) = level.block_entity_data(entity) else { return Flow::Continue };
    let Some(Tag::Compound(components)) = data.get(&COMPONENTS.into()) else { return Flow::Continue };
    if components.is_empty() {
        return Flow::Continue;
    }
    let Some(key) = *DROP_KEY.lock().unwrap() else { return Flow::Continue };
    for d in event.drops.iter_mut() {
        if d.stack.item() == key {
            let _ = d.stack.apply_components(components);
        }
    }
    Flow::Continue
}

static DROP_KEY: Mutex<Option<mod_api::ItemKey>> = Mutex::new(None);

pub fn register(registrar: &mut dyn Registrar) {
    let ty = registrar.block_entity_type("clipboard").blocks(&["clipboard"]).build();
    let _ = registrar.block_entity_part(&ty, ClipboardEntity);
    let item = registrar.item_key(ID);
    registrar.item_part(item, ClipboardItem);
    *DROP_KEY.lock().unwrap() = Some(item);
    let mut payloads = registrar.payload_handlers();
    let mut view = payloads.registrar("1");
    let t = view.play_to_server_typed::<Edit>(PayloadId("create:clipboard_edit".into()), |p, cx| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
        receive(host, player, &p);
        Ok(())
    });
    let _ = EDIT.set(t);
}

// --- Copying settings (`ClipboardValueSettingsHandler`). ---

fn holds_clipboard(host: &dyn Host, player: PlayerRef) -> Option<ItemStack> {
    LivingRef::new(player.entity()).hand_item(host, Hand::Main).filter(|s| s.count() > 0 && s.item().id(host) == ID)
}

/// Whether the block can be copied from or pasted onto (`ClipboardCloneable` behaviours).
fn clonable(id: &str) -> bool {
    id == LINK || value_box::kinds(id).iter().any(|k| !matches!(k, Kind::SidedFilter))
}

/// `writeToClipboard` of each behaviour: the keys Create writes.
fn copy_values(host: &dyn Host, level: LevelRef, pos: [i32; 3], id: &str, side: Dir) -> Compound {
    let nbt = host.block_entity(level, pos).and_then(|e| e.data(host)).unwrap_or_default();
    let mut tag = Compound::new();
    if id == LINK {
        let mut f = Compound::new();
        for (key, name) in [(crate::redstone::link::FREQUENCY_FIRST, "First"), (crate::redstone::link::FREQUENCY_LAST, "Last")] {
            let stack = match nbt.get(&key.into()) {
                Some(Tag::Compound(c)) => c.clone(),
                _ => Compound::new(),
            };
            f.insert(name.into(), Tag::Compound(stack));
        }
        tag.insert("Frequencies".into(), Tag::Compound(f));
        return tag;
    }
    for (index, &kind) in value_box::kinds(id).iter().enumerate() {
        let found = Found { index: index as u8, kind, side, settings: true };
        match kind {
            Kind::Filter => {
                let mut f = Compound::new();
                if accepts_value_settings(host, level, pos, id, &nbt) {
                    let (row, value) = value_box::current(found, Some(&nbt));
                    f.insert("Value".into(), Tag::Int(value));
                    f.insert("Row".into(), Tag::Int(row));
                }
                let filter = value_box::filter_on(&nbt, kind, side).unwrap_or_default();
                f.insert("Filter".into(), Tag::Compound(filter));
                tag.insert("Filtering".into(), Tag::Compound(f));
            }
            // The brass tunnel's per-side filters aren't copied by the port (see status).
            Kind::SidedFilter => {}
            _ => {
                let (row, value) = value_box::current(found, Some(&nbt));
                let mut s = Compound::new();
                s.insert("Value".into(), Tag::Int(value));
                s.insert("Row".into(), Tag::Int(row));
                tag.insert("Settings".into(), Tag::Compound(s));
            }
        }
    }
    tag
}

/// `FilteringBehaviour.acceptsValueSettings`: the count shows (`isCountVisible`).
fn accepts_value_settings(host: &dyn Host, level: LevelRef, pos: [i32; 3], id: &str, nbt: &Compound) -> bool {
    let max = crate::logistics::filter::of_nbt(nbt)
        .and_then(|f| ItemStack::from_nbt(host, &f))
        .and_then(|s| host.max_stack_size(s.item()))
        .unwrap_or(64);
    value_box::shows_count(host, level, pos, id) && max > 1
}

fn is_filter_item(id: &str) -> bool {
    matches!(id, "create:filter" | "create:attribute_filter" | "create:package_filter")
}

/// `readFromClipboard` of each behaviour; true when any took something.
fn paste_values(host: &mut dyn ServerHost, player: PlayerRef, level: LevelRef, pos: [i32; 3], id: &str, side: Dir, tag: &Compound) -> bool {
    let get = |key: &str| match tag.get(&key.into()) {
        Some(Tag::Compound(c)) => c.clone(),
        _ => Compound::new(),
    };
    if id == LINK {
        let f = get("Frequencies");
        let (Some(Tag::Compound(first)), Some(Tag::Compound(last))) = (f.get(&"First".into()), f.get(&"Last".into())) else {
            return false;
        };
        let first = ItemStack::from_nbt(&*host, first);
        let last = ItemStack::from_nbt(&*host, last);
        crate::redstone::link::set_frequency(host, level, pos, true, first.as_ref());
        crate::redstone::link::set_frequency(host, level, pos, false, last.as_ref());
        return true;
    }
    let mut any = false;
    for (index, &kind) in value_box::kinds(id).iter().enumerate() {
        let found = Found { index: index as u8, kind, side, settings: true };
        match kind {
            Kind::Filter => any |= paste_filter(host, player, level, pos, id, found, &get("Filtering")),
            Kind::SidedFilter => {}
            _ => {
                let s = get("Settings");
                if s.get(&"Value".into()).is_some() && s.get(&"Row".into()).is_some() {
                    crate::logistics::value_settings::set_value(host, level, pos, found, kw::get_i32(&s, "Row"), kw::get_i32(&s, "Value"));
                    any = true;
                }
            }
        }
    }
    any
}

/// `FilteringBehaviour.readFromClipboard`: the amount (when the count shows), then the filter.
/// A filter item comes out of a survival player's inventory (one without data first); the
/// filter item it replaces goes back to them.
fn paste_filter(host: &mut dyn ServerHost, player: PlayerRef, level: LevelRef, pos: [i32; 3], id: &str, found: Found, tag: &Compound) -> bool {
    let Some(entity) = host.block_entity(level, pos) else { return false };
    let nbt = entity.data(&*host).unwrap_or_default();
    let mut upstream = false;
    if accepts_value_settings(&*host, level, pos, id, &nbt)
        && tag.get(&"Value".into()).is_some()
        && tag.get(&"Row".into()).is_some()
    {
        crate::logistics::value_settings::set_value(host, level, pos, found, kw::get_i32(tag, "Row"), kw::get_i32(tag, "Value"));
        upstream = true;
    }
    let Some(Tag::Compound(copied_nbt)) = tag.get(&"Filter".into()) else { return upstream };
    let creative = player.is_creative(&*host) == Some(true);
    let old = value_box::filter_on(&nbt, found.kind, found.side).and_then(|c| ItemStack::from_nbt(&*host, &c));
    let refund = old.filter(|s| is_filter_item(&s.item().id(&*host)) && !creative);
    let copied = if copied_nbt.is_empty() { None } else { ItemStack::from_nbt(&*host, copied_nbt) };
    if let Some(c) = &copied
        && is_filter_item(&c.item().id(&*host))
        && !creative
    {
        let kind = c.item();
        let same = refund.as_ref().is_some_and(|r| r.item() == kind);
        if !same && !take_filter_item(host, player, kind) {
            let name = Text::translate(
                "create.logistics.filter.requires_item_in_inventory".to_owned(),
                vec![Text::literal(c.item().id(&*host))],
            );
            let _ = player.action_bar(host, name);
            crate::fx::machines::deny_for(host, level, player.entity());
            return false;
        }
        if let Some(r) = refund.filter(|r| r.item() != kind) {
            let _ = player.give_stack(host, r);
        }
    } else if let Some(r) = refund {
        let _ = player.give_stack(host, r);
    }
    // `setFilter`.
    let nbt = entity.data(&*host).unwrap_or_default();
    let (count, up_to) = crate::logistics::filter::amount(&nbt);
    let mut write = Compound::new();
    write.insert(crate::logistics::filter::FILTER.into(), Tag::Compound(copied_nbt.clone()));
    if !up_to && let Some(c) = &copied {
        let max = host.max_stack_size(c.item()).unwrap_or(64);
        write.insert(crate::logistics::filter::AMOUNT.into(), Tag::Int(count.min(max) as i32));
    }
    let _ = entity.merge_data(host, write);
    crate::logistics::value_settings::mark(level, pos, false);
    true
}

/// `ItemHelper.extract` of one filter item of `kind`, preferring stacks without data.
fn take_filter_item(host: &mut dyn ServerHost, player: PlayerRef, kind: mod_api::ItemKey) -> bool {
    let Some(slots) = player.inventory_slots(&*host) else { return false };
    for prefer_plain in [true, false] {
        for (slot, stack) in &slots {
            if stack.count() == 0 || stack.item() != kind {
                continue;
            }
            let plain = stack.components().is_none_or(|c| c.as_nbt().is_empty());
            if plain != prefer_plain {
                continue;
            }
            let rest = (stack.count() > 1).then(|| {
                let mut r = stack.clone();
                let _ = r.set_count(stack.count() - 1);
                r
            });
            if super::handler::set_player_slot(host, player, *slot as usize, rest) {
                return true;
            }
        }
    }
    false
}

fn block_name(id: &str) -> Text {
    let (ns, path) = id.split_once(':').unwrap_or(("minecraft", id));
    Text::translate(format!("block.{ns}.{path}"), Vec::new())
}

fn message(host: &mut dyn ServerHost, player: PlayerRef, key: &str, id: &str) {
    let line = crate::ui::colored(
        Text::translate(format!("create.{key}"), vec![crate::ui::colored(block_name(id), 0xFFFFFF, false)]),
        0x55FF55,
        false,
    );
    let _ = player.action_bar(host, line);
}

/// `ClipboardValueSettingsHandler.interact` on the server, for a click with the clipboard in the
/// main hand; true when the click is the clipboard's.
fn interact(host: &mut dyn ServerHost, player: PlayerRef, level: LevelRef, pos: [i32; 3], face: Dir, paste: bool) -> bool {
    let Some(stack) = holds_clipboard(&*host, player) else { return false };
    if player.is_spectator(&*host) == Some(true) || player.entity().is_shift_key_down(&*host) == Some(true) {
        return false;
    }
    let Some(id) = level.block(&*host, pos).map(|b| b.id(&*host)) else { return false };
    let (mut content, _) = Content::of_stack(&*host, &stack);
    if id == ID {
        let (from, _) = Content::of_components(&*host, block_components(&*host, level, pos).as_ref());
        merge(&mut content, &from);
        set_held(host, player, &stack, &content);
        message(host, player, "clipboard.copied_from_clipboard", &id);
        return true;
    }
    if !clonable(&id) {
        return false;
    }
    if paste {
        let Some(tag) = content.copied_values.clone() else { return false };
        if paste_values(host, player, level, pos, &id, face, &tag) {
            message(host, player, "clipboard.pasted_to", &id);
        }
    } else {
        let tag = copy_values(&*host, level, pos, &id, face);
        if !tag.is_empty() {
            message(host, player, "clipboard.copied_from", &id);
            content.kind = Type::Written;
            content.copied_values = Some(tag);
            set_held(host, player, &stack, &content);
        }
    }
    true
}

fn set_held(host: &mut dyn ServerHost, player: PlayerRef, stack: &ItemStack, content: &Content) {
    let _ = LivingRef::new(player.entity()).set_hand_item(host, Hand::Main, Some(with_content(stack, Some(content))));
}

/// `rightClickToCopy` (both sides answer; the server does it).
pub fn right_click_block(host: HostSide, event: &mut mod_api::RightClickBlockEvent<'_>) -> Flow {
    let click = event.click;
    if click.hand != Hand::Main {
        return Flow::Continue;
    }
    let Some(face) = Dir::from_offset(click.hit.face) else { return Flow::Continue };
    let handled = match host {
        HostSide::Server(host) => {
            let Some(player) = host.player(click.player) else { return Flow::Continue };
            let Some(level) = host.level(click.dimension.key().id()) else { return Flow::Continue };
            interact(host, player, level, click.pos, face, false)
        }
        HostSide::Client(host) => {
            let held = click.stack.filter(|s| s.count() > 0).map(|s| s.item().id(&*host));
            let Some(level) = host.level(click.dimension.key().id()) else { return Flow::Continue };
            let id = level.block(&*host, click.pos).map(|b| b.id(&*host)).unwrap_or_default();
            held.as_deref() == Some(ID)
                && !crate::wrench::sneaking(&*host, click.player_entity_id)
                && (id == ID || clonable(&id))
        }
    };
    if handled {
        *event.cancellation_result = InteractionResult::Success;
        return Flow::Cancel;
    }
    Flow::Continue
}

/// `leftClickToPaste`, then `ClipboardBlock.attack` (a hit picks a clipboard up).
pub fn left_click_block(host: &mut dyn ServerHost, event: &mut mod_api::LeftClickBlockEvent) -> Flow {
    let Some(player) = host.players().acting_player() else { return Flow::Continue };
    let Some(level) = player.level(&*host) else { return Flow::Continue };
    let Some(face) = Dir::from_offset(event.face) else { return Flow::Continue };
    if interact(host, player, level, event.pos, face, true) {
        return Flow::Cancel;
    }
    let block = host.block_state_string(event.state).unwrap_or_default();
    if block.split('[').next() == Some(ID) {
        break_and_collect(host, player, level, event.pos);
        return Flow::Cancel;
    }
    Flow::Continue
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(lines: &[&str]) -> Vec<Entry> {
        lines.iter().map(|l| Entry::new(false, l)).collect()
    }

    #[test]
    fn merging_adds_missing_lines_on_pages_of_twelve() {
        let mut into = Content { pages: vec![page(&["a"; 11])], ..Content::default() };
        let from = Content { pages: vec![page(&["a", "b", "c"])], ..Content::default() };
        merge(&mut into, &from);
        // "a" is there already; "b" fills the page to twelve, "c" starts a new one.
        assert_eq!(into.pages.len(), 2);
        assert_eq!(into.pages[0].len(), 12);
        assert_eq!(into.pages[0][11].text, "b");
        assert_eq!(into.pages[1][0].text, "c");
        assert_eq!(into.kind, Type::Written);
    }
}
