//! The schematicannon. Package SC2 of the Create-95 plan.
//!
//! Where things are:
//! - [`entity`]: the block entity on the server (`SchematicannonBlockEntity`): the print, fuel,
//!   items from the inventories beside it, blocks in flight (`LaunchedItem`), the checklist
//!   printer, the options (`ConfigureSchematicannonPacket`).
//! - [`printer`]: the walk over the schematic (`SchematicPrinter` as the cannon uses it).
//! - [`requirement`]: what a block or entity costs (`ItemRequirement`) and the checklist
//!   (`MaterialChecklist`).
//! - [`client`]: the renderer (`SchematicannonRenderer`) and the screen (`SchematicannonScreen`).
//!
//! The menu's data slots carry what the screen shows (status, progress, fuel, state, options);
//! the block entity's update tag carries what the renderer needs (target, flying blocks, the
//! default yaw, the missing item).

pub mod belt_print;
pub mod client;
pub mod entity;
pub mod printer;
pub mod requirement;

use std::sync::OnceLock;

use mod_api::{
    BlockEntityPart, BlockEntitySubmitEvent, BlockEntityTickEvent, BlockEntityTicksEvent, BlockEntityUpdateTagEvent, BlockPart,
    ClientHost, Compound, Flow, Host, HostSide, ItemPart, LevelRef, MenuButtonEvent, MenuSlotRulesEvent, ModContainer,
    OnBlockPlacedByEvent, PayloadCodec, PayloadId, Registrar, RegistrationContext, Screen, ScreenDrawEvent, ScreenEvent,
    ServerHost, ToServer,
};

use crate::features::Part;
use crate::kinetics::geometry::Dir;

pub const ID: &str = "create:schematicannon";
pub const MENU: &str = "create:schematicannon";
/// `MaterialChecklist.MAX_ENTRIES_PER_PAGE`.
pub const MAX_ENTRIES_PER_PAGE: usize = 5;

/// The status keys (`schematicannon.status.*`), by the index the menu's data slot sends.
pub const STATUSES: [&str; 18] = [
    "idle",
    "ready",
    "running",
    "paused",
    "stopped",
    "finished",
    "noGunpowder",
    "missingBlock",
    "skipping",
    "searching",
    "placing",
    "clearing",
    "targetNotLoaded",
    "targetOutsideRange",
    "schematicInvalid",
    "schematicNotPlaced",
    "schematicErrored",
    "schematicExpired",
];

/// The menu's data slots.
pub mod data {
    pub const STATUS: usize = 0;
    /// Thousandths.
    pub const PROGRESS: usize = 1;
    pub const PAPER: usize = 2;
    pub const FUEL: usize = 3;
    pub const STATE: usize = 4;
    /// Bit 0 creative crate, 1 skip missing, 2 replace block entities, 3–4 the replace mode.
    pub const FLAGS: usize = 5;
    pub const GUNPOWDER: usize = 6;
    pub const COUNT: usize = 7;
}

static PARTS: [Part; 2] = [
    ("schematicannon_connector", "create:block/schematicannon/connector", Dir::Up),
    ("schematicannon_pipe", "create:block/schematicannon/pipe", Dir::Up),
];

/// `ConfigureSchematicannonPacket`: the option's ordinal and its value; the cannon is named by
/// its position (Create reads it from the open menu).
#[derive(Debug, Clone, PayloadCodec)]
pub struct Configure {
    pub pos: Vec<i32>,
    pub option: i32,
    pub set: bool,
}

pub static SEND_CONFIGURE: OnceLock<ToServer<Configure>> = OnceLock::new();

struct CannonEntity;

#[mod_api::horizon_part]
impl BlockPart for CannonEntity {}

#[mod_api::horizon_part]
impl BlockEntityPart for CannonEntity {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        entity::tick(host, event);
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        Some(event.entity.nbt.clone())
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        client::draw(host, event);
    }

    fn pre_remove_side_effects(&self, _level: &mut dyn mod_api::LevelRandomHost, event: &mut mod_api::PreRemoveSideEffectsEvent<'_>) {
        entity::forget([event.pos.x, event.pos.y, event.pos.z]);
    }

    /// `SchematicannonMenu.addSlots`, `SchematicannonScreen.init` (213 wide, shifted 11 left:
    /// the window here is 22 wider so the centred box starts where Create's does).
    fn screen(&self, _host: &dyn Host, _event: &mut ScreenEvent<'_>) -> Option<Screen> {
        use crate::ui::textures::{PLAYER_INVENTORY, SCHEMATICANNON_BOTTOM, SCHEMATICANNON_TOP};
        Some(Screen {
            width: SCHEMATICANNON_TOP.w + 22.0,
            height: SCHEMATICANNON_TOP.h + SCHEMATICANNON_BOTTOM.h + 2.0 + PLAYER_INVENTORY.h,
            slots: vec![Some([15.0, 65.0]), Some([171.0, 65.0]), Some([134.0, 19.0]), Some([174.0, 19.0]), Some([15.0, 19.0])],
            inventory_x: 37.0,
            inventory_y: 161.0,
            own_labels: true,
            own_background: true,
            recipe_book: None,
            recipe_book_toggle: None,
        })
    }

    fn screen_draw(&self, host: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        client::draw_background(host, event);
    }

    fn menu_button(&self, _host: &mut dyn ServerHost, _event: &mut MenuButtonEvent<'_>) {}
}

/// The menu's slots: a schematic in 0, a book or clipboard in 2, gunpowder in 4; 1 and 3 are
/// outputs.
struct CannonMenu;

#[mod_api::horizon_part]
impl mod_api::MenuPart for CannonMenu {
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.container != mod_api::MenuContainer::Main {
            return;
        }
        let id = event.stack.item().id(host);
        match event.slot {
            0 => event.may_place = id == crate::schematics::core::SCHEMATIC,
            2 => event.may_place = id == "minecraft:book" || id == "minecraft:written_book" || id == "create:clipboard",
            4 => event.may_place = id == "minecraft:gunpowder",
            1 | 3 => event.may_place = false,
            _ => {}
        }
    }
}

/// The cannon item: where it faces (`SchematicannonBlock.setPlacedBy`).
struct CannonItem;

#[mod_api::horizon_part]
impl ItemPart for CannonItem {
    fn on_block_placed_by(&self, host: &mut dyn ServerHost, event: &mut OnBlockPlacedByEvent<'_>) {
        let Some(player) = event.placer else { return };
        let Some(level) = host.player(player.uuid()).and_then(|p| p.level(&*host)) else { return };
        entity::placed_by(host, level, event.pos, player.entity());
    }
}

fn configure(host: &mut dyn ServerHost, player: mod_api::PlayerRef, p: Configure) {
    if p.pos.len() < 3 {
        return;
    }
    let pos = [p.pos[0], p.pos[1], p.pos[2]];
    let Some(option) = entity::Opt::ALL.get(p.option as usize).copied() else { return };
    let Some(level): Option<LevelRef> = player.level(&*host) else { return };
    // The player has the cannon's menu open: in reach of it.
    let Some(at) = player.entity().position(&*host) else { return };
    let d2: f64 = (0..3).map(|i| (at[i] - (f64::from(pos[i]) + 0.5)).powi(2)).sum();
    if d2 > 64.0 {
        return;
    }
    let Some(state) = level.block_state(&*host, pos) else { return };
    if !host.block_state_string(state).is_some_and(|s| s.starts_with(ID)) {
        return;
    }
    entity::configure(host, level, pos, option, p.set);
}

pub struct Cannon;

pub static FEATURE: Cannon = Cannon;

impl crate::features::Feature for Cannon {
    fn name(&self) -> &'static str {
        "schematics::cannon"
    }

    fn register(&self, registrar: &mut dyn Registrar, _context: &RegistrationContext) {
        let ty = registrar.block_entity_type("schematicannon").blocks(&["schematicannon"]).build();
        let _ = registrar.block_entity_part(&ty, CannonEntity);
        let key = registrar.block_key(ID);
        registrar.menu_part(MENU, CannonMenu);
        registrar.block_container(
            &key,
            ModContainer { slots: 5, faces: Default::default(), inputs: Vec::new(), outputs: Vec::new(), menu: Some(MENU.into()) },
        );
        let item = registrar.item_key(ID);
        registrar.item_part(item, CannonItem);
        let mut payloads = registrar.payload_handlers();
        let mut r = payloads.registrar("1");
        let t = r.play_to_server_typed::<Configure>(PayloadId("create:configure_schematicannon".into()), |p, cx| {
            let player = cx.player().map_err(|e| format!("{e:?}"))?;
            let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
            configure(host, player, p);
            Ok(())
        });
        let _ = SEND_CONFIGURE.set(t);
    }

    fn parts(&self) -> &'static [Part] {
        &PARTS
    }

    fn client_tick(&self, host: &mut dyn ClientHost) {
        client::client_tick(host);
    }

    fn right_click_block(&self, host: HostSide, event: &mut mod_api::RightClickBlockEvent<'_>) -> Flow {
        client::right_click_block(host, event);
        Flow::Continue
    }

    fn screen_render(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
        client::screen_render(host, event);
    }

    fn screen_mouse_pressed(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        if client::mouse_pressed(host, event) {
            event.cancelled = true;
            return Flow::Cancel;
        }
        Flow::Continue
    }
}
