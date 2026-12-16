//! The schematic table, schematics and the schematic and quill. Package SC1 of the Create-95 plan.
//!
//! Where things are:
//! - [`template`] and [`transform`]: the schematic data model (vanilla's structure template
//!   file) and where a placement puts each block (anchor, rotation, mirror). Shared with the
//!   schematicannon (SC2), which also uses [`printer`] (`SchematicPrinter`).
//! - [`server`]: saving a selection from the world (`SchematicExport`, `InstantSchematicPacket`),
//!   uploads to a table (`ServerSchematicLoader`), the item's placement sync
//!   (`SchematicSyncPacket`) and the creative print (`SchematicPlacePacket`), the table's block
//!   entity and menu.
//! - [`files`]: the client's schematics folder (`ClientSchematicLoader`) and uploads from it.
//! - [`quill`]: the schematic and quill's selection and save prompt (`SchematicAndQuillHandler`,
//!   `SchematicPromptScreen`).
//! - [`handler`]: holding a schematic: hologram, tool wheel, deploy, move, rotate, flip, print
//!   (`SchematicHandler`, `SchematicTransformation`, `ToolSelectionScreen`, the tools,
//!   `SchematicEditScreen`).
//! - [`table_screen`]: the table's screen (`SchematicTableScreen`).
//!
//! Files: the client keeps schematics in `horizon-mod-data/create/schematics/` (the mod's data
//! files: a wasm mod has no shared `schematics/` folder); a server keeps uploads in the world's
//! `horizon-mod-data/create/uploaded_schematics/<player>/`. Both hold the same gzip NBT files
//! Java Create writes, so files copy between them unchanged.

pub mod edit_screen;
pub mod files;
pub mod handler;
pub mod printer;
pub mod quill;
pub mod server;
pub mod table_screen;
pub mod template;
pub mod transform;

use std::sync::OnceLock;

use mod_api::{
    ClientHost, Compound, Flow, Hand, HostSide, ItemKey, ItemStack, LevelRef, LivingRef, PayloadCodec,
    PayloadId, Registrar, RegistrationContext, ServerHost, Tag, Text, ToClient, ToServer,
};

use transform::{Mirror, Rotation, Settings};

pub const SCHEMATIC: &str = "create:schematic";
pub const SCHEMATIC_AND_QUILL: &str = "create:schematic_and_quill";
pub const EMPTY_SCHEMATIC: &str = "create:empty_schematic";
pub const TABLE: &str = "create:schematic_table";
pub const TABLE_MENU: &str = "create:schematic_table";
/// The tool wheel's key mapping (`create.keyinfo.toolmenu`), Left Alt unless rebound.
pub const TOOL_MENU_KEY: &str = "toolmenu";

/// `AllDataComponents.SCHEMATIC_*`.
pub const DEPLOYED: &str = "create:schematic_deployed";
pub const OWNER: &str = "create:schematic_owner";
pub const FILE: &str = "create:schematic_file";
pub const ANCHOR: &str = "create:schematic_anchor";
pub const ROTATION: &str = "create:schematic_rotation";
pub const MIRROR: &str = "create:schematic_mirror";
pub const BOUNDS: &str = "create:schematic_bounds";

/// `CSchematics`' defaults.
pub const MAX_SCHEMATICS: usize = 10;
pub const MAX_TOTAL_SIZE_KB: u64 = 256;
pub const MAX_PACKET_SIZE: usize = 1024;
pub const IDLE_TIMEOUT: u32 = 600;
pub const CREATIVE_PRINT_INCLUDES_AIR: bool = false;

static SCHEMATIC_KEY: OnceLock<ItemKey> = OnceLock::new();

pub fn schematic_key() -> Option<ItemKey> {
    SCHEMATIC_KEY.get().copied()
}

// --- The schematic item's components. ---

/// What a schematic item says about its placement (`SchematicItem.getSettings` and friends).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Item {
    pub file: Option<String>,
    pub owner: Option<String>,
    pub deployed: bool,
    pub anchor: [i32; 3],
    pub settings: Settings,
    pub bounds: Option<[i32; 3]>,
}

fn component<'a>(c: &'a Compound, k: &str) -> Option<&'a Tag> {
    c.get(&k.into())
}

fn pos_tag(t: Option<&Tag>) -> Option<[i32; 3]> {
    match t? {
        Tag::IntArray(v) if v.len() == 3 => Some([v[0], v[1], v[2]]),
        Tag::List(l) if l.len() == 3 => {
            let mut out = [0; 3];
            for (i, v) in l.iter().enumerate() {
                let Tag::Int(n) = v else { return None };
                out[i] = *n;
            }
            Some(out)
        }
        _ => None,
    }
}

fn str_tag(t: Option<&Tag>) -> Option<String> {
    match t? {
        Tag::String(s) => Some(s.to_string_lossy()),
        _ => None,
    }
}

impl Item {
    pub fn of(stack: &ItemStack) -> Item {
        let Some(c) = stack.components() else { return Item::default() };
        let c = c.as_nbt();
        Item {
            file: str_tag(component(c, FILE)),
            owner: str_tag(component(c, OWNER)),
            deployed: matches!(component(c, DEPLOYED), Some(Tag::Byte(b)) if *b != 0),
            anchor: pos_tag(component(c, ANCHOR)).unwrap_or([0; 3]),
            settings: Settings {
                rotation: str_tag(component(c, ROTATION)).map(|s| Rotation::parse(&s)).unwrap_or_default(),
                mirror: str_tag(component(c, MIRROR)).map(|s| Mirror::parse(&s)).unwrap_or_default(),
            },
            bounds: pos_tag(component(c, BOUNDS)),
        }
    }

    /// Writes the placement components onto `stack` (`SchematicSyncPacket.handle`).
    pub fn with_placement(stack: &ItemStack, deployed: bool, anchor: [i32; 3], settings: Settings) -> ItemStack {
        let mut out = stack.clone();
        let mut patch = stack.components().map(|c| c.as_nbt().clone()).unwrap_or_default();
        patch.insert(DEPLOYED.into(), Tag::Byte(deployed as i8));
        patch.insert(ANCHOR.into(), Tag::IntArray(anchor.to_vec()));
        patch.insert(ROTATION.into(), Tag::String(settings.rotation.name().into()));
        patch.insert(MIRROR.into(), Tag::String(settings.mirror.name().into()));
        let _ = out.set_components(patch);
        out
    }
}

/// `SchematicItem.create(level, schematic, owner)`: a fresh schematic, not deployed, its bounds
/// from the file.
pub fn new_schematic(file: &str, owner: &str, size: [i32; 3]) -> Option<ItemStack> {
    let mut stack = ItemStack::new(schematic_key()?, 1)?;
    let mut patch = Compound::new();
    patch.insert(DEPLOYED.into(), Tag::Byte(0));
    patch.insert(OWNER.into(), Tag::String(owner.into()));
    patch.insert(FILE.into(), Tag::String(file.into()));
    patch.insert(ANCHOR.into(), Tag::IntArray(vec![0, 0, 0]));
    patch.insert(ROTATION.into(), Tag::String("none".into()));
    patch.insert(MIRROR.into(), Tag::String("none".into()));
    patch.insert(BOUNDS.into(), Tag::IntArray(size.to_vec()));
    let _ = stack.set_components(patch);
    Some(stack)
}

/// The local player's main-hand stack, if it is `id`.
pub fn held(host: &dyn ClientHost, id: &str) -> Option<ItemStack> {
    let player = host.local_player()?;
    let stack = LivingRef::new(player.entity()).hand_item(host, Hand::Main)?;
    (stack.item().id(host) == id).then_some(stack)
}

/// `CreateLang.translate(key, args).sendStatus(player)`: an action bar line.
pub fn status(host: &mut dyn ClientHost, key: &str, args: Vec<Text>, color: Option<u32>) {
    let mut text = Text::translate(format!("create.{key}"), args);
    if let Some(c) = color {
        text = crate::ui::colored(text, c, false);
    }
    let _ = host.show_action_bar(text);
}

/// The player's main-hand stack on the server, if it is `id`.
pub fn held_server(host: &dyn mod_api::Host, player: mod_api::PlayerRef, id: &str) -> Option<ItemStack> {
    let stack = LivingRef::new(player.entity()).hand_item(host, Hand::Main)?;
    (stack.item().id(host) == id).then_some(stack)
}

// --- Payloads. ---

/// `InstantSchematicPacket` and the client's save (`SchematicExport` runs on the server, which
/// sends the file back): the file name, the two corners, whether to turn the quill into a
/// schematic at once.
#[derive(Debug, Clone, PayloadCodec)]
pub struct Export {
    pub name: String,
    pub corners: Vec<i32>,
    pub convert: bool,
}

/// A saved file on its way to the client's folder, in pieces.
#[derive(Debug, Clone, PayloadCodec)]
pub struct FilePiece {
    pub name: String,
    pub index: i32,
    pub total: i32,
    pub data: Vec<u8>,
    /// Empty, or a status key to show when the last piece is in (`failed`).
    pub status: String,
}

/// `SchematicUploadPacket`: `code` 0 begin (with `size`), 1 write (with `data`), 2 finish; the
/// table is named by its position (Create reads it from the open menu).
#[derive(Debug, Clone, PayloadCodec)]
pub struct Upload {
    pub code: i32,
    pub size: i64,
    pub schematic: String,
    pub data: Vec<u8>,
    pub table: Vec<i32>,
}

/// `SchematicSyncPacket`: the hotbar slot, and the placement.
#[derive(Debug, Clone, PayloadCodec)]
pub struct Sync {
    pub slot: i32,
    pub deployed: bool,
    pub anchor: Vec<i32>,
    pub rotation: i32,
    pub mirror: i32,
}

/// `SchematicPlacePacket`: print the schematic in this slot with this placement, at once.
#[derive(Debug, Clone, PayloadCodec)]
pub struct Place {
    pub slot: i32,
    pub anchor: Vec<i32>,
    pub rotation: i32,
    pub mirror: i32,
}

pub static SEND_EXPORT: OnceLock<ToServer<Export>> = OnceLock::new();
pub static SEND_FILE: OnceLock<ToClient<FilePiece>> = OnceLock::new();
pub static SEND_UPLOAD: OnceLock<ToServer<Upload>> = OnceLock::new();
pub static SEND_SYNC: OnceLock<ToServer<Sync>> = OnceLock::new();
pub static SEND_PLACE: OnceLock<ToServer<Place>> = OnceLock::new();

fn three(v: &[i32]) -> Option<[i32; 3]> {
    (v.len() >= 3).then(|| [v[0], v[1], v[2]])
}

fn register_payloads(registrar: &mut dyn Registrar) {
    let mut payloads = registrar.payload_handlers();
    let mut r = payloads.registrar("1");
    let t = r.play_to_server_typed::<Export>(PayloadId("create:schematic_export".into()), |p, cx| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
        if p.corners.len() == 6 {
            let a = [p.corners[0], p.corners[1], p.corners[2]];
            let b = [p.corners[3], p.corners[4], p.corners[5]];
            server::start_export(host, player, &p.name, a, b, p.convert);
        }
        Ok(())
    });
    let _ = SEND_EXPORT.set(t);
    let t = r.play_to_client_typed::<FilePiece>(PayloadId("create:schematic_file".into()), |p, _cx| {
        files::receive_piece(p);
        Ok(())
    });
    let _ = SEND_FILE.set(t);
    let t = r.play_to_server_typed::<Upload>(PayloadId("create:schematic_upload".into()), |p, cx| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
        server::upload(host, player, p);
        Ok(())
    });
    let _ = SEND_UPLOAD.set(t);
    let t = r.play_to_server_typed::<Sync>(PayloadId("create:schematic_sync".into()), |p, cx| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
        if let Some(anchor) = three(&p.anchor) {
            let settings = Settings { rotation: Rotation::from_ordinal(p.rotation as usize), mirror: Mirror::from_ordinal(p.mirror as usize) };
            server::sync(host, player, p.slot, p.deployed, anchor, settings);
        }
        Ok(())
    });
    let _ = SEND_SYNC.set(t);
    let t = r.play_to_server_typed::<Place>(PayloadId("create:schematic_place".into()), |p, cx| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
        if let Some(anchor) = three(&p.anchor) {
            let settings = Settings { rotation: Rotation::from_ordinal(p.rotation as usize), mirror: Mirror::from_ordinal(p.mirror as usize) };
            server::place(host, player, p.slot, anchor, settings);
        }
        Ok(())
    });
    let _ = SEND_PLACE.set(t);
}

// --- The feature. ---

pub struct Schematics;

pub static FEATURE: Schematics = Schematics;

impl crate::features::Feature for Schematics {
    fn name(&self) -> &'static str {
        "schematics::core"
    }

    fn register(&self, registrar: &mut dyn Registrar, _context: &RegistrationContext) {
        let _ = SCHEMATIC_KEY.set(registrar.item_key(SCHEMATIC));
        // `AllKeys.TOOL_MENU`: hold to focus the schematic tool wheel.
        registrar.register_key_mapping(
            mod_api::KeyRegistration::new(TOOL_MENU_KEY, "key.keyboard.left.alt")
                .label("create.keyinfo.toolmenu")
                .category("Create")
                .context(mod_api::KeyConflictContext::InGame),
        );
        server::register(registrar);
        register_payloads(registrar);
    }

    fn component_types(&self, types: &mut Vec<String>) {
        for t in [DEPLOYED, OWNER, FILE, ANCHOR, ROTATION, MIRROR, BOUNDS] {
            types.push(t.into());
        }
    }

    fn level_tick(&self, host: &mut dyn ServerHost, level: LevelRef) {
        server::level_tick(host, level);
    }

    fn client_tick(&self, host: &mut dyn ClientHost) {
        files::client_tick(host);
        quill::client_tick(host);
        edit_screen::client_tick(host);
        handler::client_tick(host);
        table_screen::client_tick(host);
    }

    fn right_click_block(&self, host: HostSide, event: &mut mod_api::RightClickBlockEvent<'_>) -> Flow {
        table_screen::right_click_block(host, event);
        Flow::Continue
    }

    fn interaction_key(&self, host: &mut dyn ClientHost, event: &mut mod_api::InteractionKeyMappingTriggeredEvent) -> Flow {
        if quill::interaction_key(host, event) || handler::interaction_key(host, event) {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn mouse_scrolling(&self, host: &mut dyn ClientHost, event: &mut mod_api::MouseScrollingEvent) -> Flow {
        let delta = event.scroll[1];
        if delta == 0.0 {
            return Flow::Continue;
        }
        if quill::mouse_scrolled(host, delta) || handler::mouse_scrolled(host, delta) {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn models_baked(&self, _host: &mut dyn ClientHost) {
        handler::models_baked();
    }

    fn world_draw(&self, host: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
        quill::draw(host, &mut *event.draw);
        handler::draw(host, &mut *event.draw);
    }

    fn gui_render(&self, host: &dyn ClientHost, event: &mut mod_api::GuiRenderPostEvent<'_>) {
        handler::gui_render(host, event);
    }

    fn item_tooltip(&self, host: &dyn ClientHost, event: &mut mod_api::ItemTooltipEvent<'_>) {
        handler::item_tooltip(host, event);
    }

    fn screen_render(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
        quill::screen_render(host, event);
        edit_screen::screen_render(host, event);
        handler::screen_render(host, event);
        table_screen::screen_render(host, event);
    }

    fn screen_mouse_pressed(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        if quill::mouse_pressed(host, event) || edit_screen::mouse_pressed(host, event) || handler::screen_mouse_pressed(host, event) || table_screen::mouse_pressed(host, event) {
            event.cancelled = true;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn screen_mouse_scrolled(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenMouseScrolledPreEvent<'_>) -> Flow {
        if edit_screen::scrolled(host, event) || handler::screen_scrolled(host, event) || table_screen::scrolled(host, event) {
            event.cancelled = true;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn screen_key_pressed(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> Flow {
        if quill::key_pressed(host, event) || edit_screen::key_pressed(host, event) || handler::screen_key_pressed(host, event) {
            event.cancelled = true;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn screen_char_typed(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> Flow {
        if quill::char_typed(host, event) || edit_screen::char_typed(host, event) || handler::screen_char_typed(host, event) {
            event.cancelled = true;
            return Flow::Cancel;
        }
        Flow::Continue
    }
}
