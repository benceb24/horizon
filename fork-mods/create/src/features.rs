//! The seams new parts of the port plug into, so that a new feature never edits `lib.rs` or the
//! shared tables.
//!
//! A feature is a module with a `pub static FEATURE` whose type implements [`Feature`], listed
//! once in [`FEATURES`]. Every method has a default that does nothing, so a feature implements
//! only what it needs. There are two kinds of methods:
//!
//! - **Hooks.** `lib.rs` runs the port's own code for a hook first, then each feature in
//!   [`FEATURES`] order. They have the signatures of `mod_api::Hooks`, except that
//!   [`Feature::level_tick`] is the server's level tick only, and only when the level's game time
//!   advanced (a frozen level, `/tick freeze`, ticks no feature). For a hook that answers
//!   ([`mod_api::Flow`], `Option<_>`), the first answer that is not "go on" wins: a feature after
//!   it is not asked.
//! - **Tables.** Static data the shared code reads after its own entries: [`Feature::kinetic`]
//!   (kinetic blocks: the network, the kinetic block entity's tick, client sync and drawing),
//!   [`Feature::parts`] (partial models resolved like `render::PARTS`, fetched with
//!   `shared().models.get(part, dir)`), [`Feature::value_boxes`], [`Feature::goggles`] and
//!   [`Feature::actors`] (movement behaviours on contraptions). Per-click answers are methods:
//!   [`Feature::client_use`], [`Feature::wrench`] and [`Feature::structure_click`].
//!
//! Shared state (the kinetic network, fluids, partial models, the recipe book) is in
//! [`shared`], set before any feature's `register` runs. Data that must survive a reload lives in
//! block entity data, structure data or a [`crate::saved::Saved`], never only in a static.
//!
//! A hook this trait doesn't forward is added by the orchestrator: one method here and one
//! forwarder in `lib.rs`.

use std::sync::{Arc, OnceLock};

use mod_api::{
    BlockEntityDrawContext, BlockEntitySubmitEvent, BlockEntityTickEvent, BlockState, ClientHost,
    Compound, Flow, Host, HostSide, InteractionResult, LevelRef, LevelHost, MovingStructureId,
    MovingStructureInfo, PlayerRef, Registrar, RegistrationContext, ServerHost, Text,
};

use crate::kinetics::geometry::Dir;
use crate::kinetics::kinds::Desc;
use crate::logistics::value_box;

/// Every feature, in the order hooks run them.
pub static FEATURES: &[&dyn Feature] = &[
    &crate::kinetics::more::FEATURE,
    &crate::logistics::more::FEATURE,
    &crate::contraptions::seats::FEATURE,
    &crate::contraptions::more::FEATURE,
    &crate::trains::track::FEATURE,
    &crate::trains::graph::FEATURE,
    &crate::trains::station::FEATURE,
    &crate::trains::motion::FEATURE,
    &crate::trains::driving::FEATURE,
    &crate::trains::signal::FEATURE,
    &crate::trains::navigation::FEATURE,
    &crate::trains::schedule_ui::FEATURE,
    &crate::redstone::link::FEATURE,
    &crate::redstone::logic::FEATURE,
    &crate::redstone::logic::observer::FEATURE,
    &crate::redstone::logic::threshold::FEATURE,
    &crate::redstone::logic::nixie::FEATURE,
    &crate::redstone::logic::controller::FEATURE,
    &crate::redstone::display::FEATURE,
    &crate::packages::boxes::FEATURE,
    &crate::packages::conveyor::FEATURE,
    &crate::packages::network::FEATURE,
    &crate::packages::ticker::FEATURE,
    &crate::packages::gauge::FEATURE,
    &crate::packages::shop::FEATURE,
    &crate::equipment::gadgets::FEATURE,
    &crate::equipment::storage::FEATURE,
    &crate::schematics::core::FEATURE,
    &crate::schematics::cannon::FEATURE,
    &crate::decoration::FEATURE,
    &crate::ponder::FEATURE,
    &crate::fx::FEATURE,
];

/// The state the port's own code keeps for the session, for features to use.
pub struct Shared {
    pub kinetics: Arc<crate::kinetics::world::Kinetics>,
    pub fluids: Arc<crate::fluids::transport::Fluids>,
    pub models: Arc<crate::render::Models>,
    pub book: Arc<crate::processing::recipes::Book>,
}

static SHARED: OnceLock<Shared> = OnceLock::new();

/// Set once by `lib.rs` before the features register.
pub(crate) fn set_shared(shared: Shared) {
    let _ = SHARED.set(shared);
}

/// The session's shared state. Set before any hook runs a feature.
pub fn shared() -> &'static Shared {
    SHARED.get().expect("features::shared is set in register")
}

/// A kinetic block a feature adds: the network, the kinetic block entity (`create:kinetic`) and
/// the block behaviour treat it as one of `kinds::KINETIC_BLOCKS`.
#[derive(Clone, Copy)]
pub struct KineticBlock {
    /// Its path in Create's namespace (`sequenced_gearshift`).
    pub path: &'static str,
    /// What the block is to the network in a state (`kinds::describe` for Create's own): axis,
    /// shafts, cogs, how it splits rotation, its stress impact and capacity per rpm, and how
    /// `render::draw` draws it (`Look::None` when [`KineticBlock::draw`] draws it all).
    pub describe: fn(prop: &dyn Fn(&str) -> Option<String>) -> Option<Desc>,
    /// Whether its block entity ticks on the server.
    pub ticks: bool,
    /// Its block entity's server tick (only with `ticks`). The reply is left as it is: set
    /// `BlockEntityTickReply::Unchanged` when nothing changed.
    pub tick: Option<fn(&mut dyn ServerHost, &mut BlockEntityTickEvent<'_>)>,
    /// The block entity data keys clients receive besides the network's own (speed, stress).
    pub sync: &'static [&'static str],
    /// Drawing after `render::draw` (which draws the shafts and cogs its `Look` names).
    pub draw: Option<fn(&dyn ClientHost, &mut BlockEntitySubmitEvent<'_>)>,
}

impl KineticBlock {
    /// A block that doesn't tick, sync extra data or draw more than its `Look`.
    pub const fn new(path: &'static str, describe: fn(&dyn Fn(&str) -> Option<String>) -> Option<Desc>) -> Self {
        KineticBlock { path, describe, ticks: false, tick: None, sync: &[], draw: None }
    }
}

/// A partial model: its name, the model, the direction it points in its file (as `render::PARTS`).
/// Resolved in every direction; fetch with `shared().models.get(name, dir)`.
pub type Part = (&'static str, &'static str, Dir);

/// The value boxes of a feature's block (`ValueBoxTransform` + its behaviours): see
/// [`value_box`]. The board for an option or value comes from `board`.
#[derive(Clone, Copy)]
pub struct ValueBoxes {
    /// The block's full id (`create:sequenced_gearshift`).
    pub block: &'static str,
    /// Its behaviours, in Create's order.
    pub kinds: &'static [value_box::Kind],
    /// Where behaviour `which` sits on `side`, or None where that face has none.
    pub slot: fn(&dyn Host, LevelRef, [i32; 3], u8, Dir) -> value_box::Offset,
    /// The board a behaviour shows.
    pub board: fn(&dyn Host, value_box::Found, Option<&Compound>) -> value_box::Board,
}

/// Goggle lines for a feature's block (`IHaveGoggleInformation.addToGoggleTooltip`), added
/// after the port's own (the kinetic stats of a kinetic block).
#[derive(Clone, Copy)]
pub struct Goggles {
    /// The block's path in Create's namespace.
    pub path: &'static str,
    pub lines: fn(&dyn Host, BlockState, &Compound, &mut Vec<Text>),
}

/// A movement behaviour (`MovementBehaviour`) a feature adds: the block works while a
/// contraption carries it. Its controller ticks it with the port's own actors, every tick
/// (the feature checks `isActive` itself); a block with no `facing` reads as facing up.
#[derive(Clone, Copy)]
pub struct Actor {
    /// The block's full id.
    pub block: &'static str,
    /// The name saved in the controller's data (unique among actors).
    pub name: &'static str,
    /// `getActiveAreaOffset`: how far along its facing from its centre it works.
    pub reach: f64,
    /// One tick on the server.
    pub tick: fn(&mut dyn ServerHost, &mut ActorTick<'_>),
    /// Its moving parts, drawn by its block entity on the structure (`renderInContraption`),
    /// in the block's frame. None: the block entity draws it as usual.
    pub draw: Option<fn(&dyn ClientHost, &mut ActorDraw<'_>)>,
}

/// One actor's tick (`MovementContext`).
pub struct ActorTick<'a> {
    pub level: LevelRef,
    pub structure: MovingStructureId,
    pub info: &'a MovingStructureInfo,
    /// Its position in the structure.
    pub local: [i32; 3],
    pub facing: Dir,
    /// `MovementContext.data`, kept between ticks.
    pub data: &'a mut Compound,
    /// Where its active point is in the world, and the block that is in.
    pub world: [f64; 3],
    pub grid: [i32; 3],
    /// `motion` and `relativeMotion` since the last tick.
    pub motion: [f64; 3],
    pub relative: [f64; 3],
    /// `visitNewPosition` is due (it reached a new block, or the first movement).
    pub visit: bool,
    /// `firstMovement`: clear it once visited.
    pub first: bool,
    /// `stall`: set to hold the contraption still.
    pub stall: bool,
}

/// One carried actor's drawing.
pub struct ActorDraw<'a> {
    pub pos: [i32; 3],
    pub structure: u64,
    pub facing: Dir,
    pub draw: &'a mut dyn BlockEntityDrawContext,
}

/// A part of the port: hooks it runs and tables it adds. See the module documentation.
#[allow(unused_variables)]
pub trait Feature: Sync {
    /// A short name, for logs.
    fn name(&self) -> &'static str;

    // Registration and data loads.

    /// After the port's own registration: block entity types, parts, payloads, keys.
    fn register(&self, registrar: &mut dyn Registrar, context: &RegistrationContext) {}
    /// Data component types the feature's items use.
    fn component_types(&self, types: &mut Vec<String>) {}
    /// Every server data load (`AddServerReloadListenersEvent`).
    fn server_reload(&self, host: &dyn Host) {}
    fn register_commands(&self, host: &mut dyn ServerHost, event: &mut mod_api::RegisterCommandsEvent<'_>) {}
    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut mod_api::RunModCommandEvent<'_>) -> Flow {
        Flow::Continue
    }
    fn register_particle_providers(
        &self,
        context: &RegistrationContext,
        event: &mut mod_api::RegisterParticleProvidersEvent<'_>,
    ) {
    }
    fn standalone_models(&self, context: &RegistrationContext, event: &mut mod_api::StandaloneModelsEvent<'_>) {}
    fn models_baked(&self, host: &mut dyn ClientHost) {}

    // Ticks.

    /// A server level tick in which the level's game time advanced, after the port's own work.
    fn level_tick(&self, host: &mut dyn ServerHost, level: LevelRef) {}
    fn client_tick(&self, host: &mut dyn ClientHost) {}

    // Player input.

    fn right_click_block(&self, host: HostSide, event: &mut mod_api::RightClickBlockEvent<'_>) -> Flow {
        Flow::Continue
    }
    /// A use on a block (both sides). On the client, an answer cancels with
    /// `event.cancellation_result`, as `client_use::answer` does.
    fn use_item_on_block(&self, host: HostSide, event: &mut mod_api::UseItemOnBlockEvent<'_>) -> Flow {
        Flow::Continue
    }
    fn right_click_item(&self, host: HostSide, event: &mut mod_api::RightClickItemEvent<'_>) -> Flow {
        Flow::Continue
    }
    fn right_click_empty(&self, host: &mut dyn ClientHost, event: &mut mod_api::RightClickEmptyEvent) {}
    fn interaction_key(
        &self,
        host: &mut dyn ClientHost,
        event: &mut mod_api::InteractionKeyMappingTriggeredEvent,
    ) -> Flow {
        Flow::Continue
    }
    fn movement_input(&self, host: &dyn ClientHost, event: &mut mod_api::MovementInputEvent) {}
    fn mouse_scrolling(&self, host: &mut dyn ClientHost, event: &mut mod_api::MouseScrollingEvent) -> Flow {
        Flow::Continue
    }
    fn entity_interact(
        &self,
        host: HostSide,
        event: &mut mod_api::EntityInteractEvent<'_>,
    ) -> Option<InteractionResult> {
        None
    }
    fn entity_place(&self, host: &mut dyn ServerHost, event: &mut mod_api::EntityPlaceEvent) -> Flow {
        Flow::Continue
    }
    /// The state the feature's block is placed in (`getStateForPlacement`), asked before the
    /// port's own placement rules: Some answers (`Some(None)` refuses the placement).
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mod_api::StateForPlacementEvent<'_>,
    ) -> Option<Option<mod_api::BlockState>> {
        None
    }
    fn block_drops(&self, level: &dyn LevelHost, event: &mut mod_api::BlockDropsEvent<'_>) -> Flow {
        Flow::Continue
    }
    fn item_attribute_modifier(&self, event: &mut mod_api::ItemAttributeModifierEvent<'_>) {}
    /// A player breaks a block (`BreakEvent`); the breaker is `host.players().acting_player()`.
    fn break_block(&self, host: &mut dyn ServerHost, event: &mut mod_api::BreakBlockEvent<'_>) -> Flow {
        Flow::Continue
    }

    /// A player starts breaking a block (`LeftClickBlock`, server); the player is
    /// `host.players().acting_player()`.
    fn left_click_block(&self, host: &mut dyn ServerHost, event: &mut mod_api::LeftClickBlockEvent) -> Flow {
        Flow::Continue
    }
    /// A container click before the game runs it; [`Flow::Cancel`] vetoes it.
    fn container_click(&self, host: &mut dyn ServerHost, event: &mut mod_api::ContainerClickEvent<'_>) -> Flow {
        Flow::Continue
    }
    /// `PlayerLoggedInEvent`.
    fn player_logged_in(&self, host: &mut dyn ServerHost, event: &mut mod_api::PlayerLoggedInEvent<'_>) {}

    // Combat.

    /// `LivingKnockBackEvent`.
    fn living_knockback(
        &self,
        level: &mut dyn mod_api::LevelRandomHost,
        event: &mut mod_api::LivingKnockbackEvent<'_>,
    ) -> Flow {
        Flow::Continue
    }
    /// `LivingIncomingDamageEvent`.
    fn living_incoming_damage(
        &self,
        level: &mut dyn mod_api::LevelRandomHost,
        event: &mut mod_api::LivingIncomingDamageEvent<'_>,
    ) -> Flow {
        Flow::Continue
    }

    // Menus and screens. A menu's own screen (`menu_screen`) is a `MenuPart` the feature
    // registers in `register`.

    fn menu_clicked(&self, host: &mut dyn ServerHost, event: &mut mod_api::MenuClickedEvent) {}
    fn menu_closed(&self, host: &mut dyn ServerHost, event: &mut mod_api::MenuClosedEvent) {}
    fn screen_render(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {}
    fn screen_mouse_pressed(
        &self,
        host: &dyn ClientHost,
        event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        Flow::Continue
    }
    fn screen_mouse_released(
        &self,
        host: &dyn ClientHost,
        event: &mut mod_api::ScreenMouseButtonReleasedPreEvent<'_>,
    ) -> Flow {
        Flow::Continue
    }
    fn screen_mouse_scrolled(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenMouseScrolledPreEvent<'_>) -> Flow {
        Flow::Continue
    }
    fn screen_mouse_dragged(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenMouseDraggedPreEvent<'_>) -> Flow {
        Flow::Continue
    }
    fn screen_key_pressed(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> Flow {
        Flow::Continue
    }
    fn screen_char_typed(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> Flow {
        Flow::Continue
    }

    // Drawing.

    /// The HUD (`gui_render_post`).
    fn gui_render(&self, host: &dyn ClientHost, event: &mut mod_api::GuiRenderPostEvent<'_>) {}
    fn item_tooltip(&self, host: &dyn ClientHost, event: &mut mod_api::ItemTooltipEvent<'_>) {}
    /// World geometry (`submit_custom_geometry`): lines, quads, model instances.
    fn world_draw(&self, host: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {}
    fn render_frame_pre(&self, host: &mut dyn ClientHost, event: &mut mod_api::RenderFramePreEvent) {}

    // Tables.

    fn kinetic(&self) -> &'static [KineticBlock] {
        &[]
    }
    fn parts(&self) -> &'static [Part] {
        &[]
    }
    fn value_boxes(&self) -> &'static [ValueBoxes] {
        &[]
    }
    fn goggles(&self) -> &'static [Goggles] {
        &[]
    }
    fn actors(&self) -> &'static [Actor] {
        &[]
    }

    // Per-click answers.

    /// The client's answer to a use on a block (`client_use::answer`), asked after the port's
    /// own: Some ends the click with it.
    fn client_use(&self, host: &dyn ClientHost, event: &mod_api::UseItemOnBlockEvent<'_>) -> Option<InteractionResult> {
        None
    }
    /// A wrench used on a block (`IWrenchable.onWrenched`), asked before the port's own turning:
    /// Some when the feature handled it.
    fn wrench(&self, host: &mut dyn ServerHost, click: &mod_api::BlockClick<'_>) -> Option<InteractionResult> {
        None
    }
    /// The carried blocks of a structure (by its data, as clients have it) whose use this
    /// feature takes: a client's view ray on one sends the click to the server
    /// (`contraptions::interact`), which calls [`Feature::structure_click`].
    fn structure_targets(&self, data: &Compound) -> Vec<[i32; 3]> {
        Vec::new()
    }
    /// A player used the carried block at `local` of structure `structure` (in reach; one of
    /// [`Feature::structure_targets`]). True when handled.
    fn structure_click(
        &self,
        host: &mut dyn ServerHost,
        player: PlayerRef,
        structure: MovingStructureId,
        local: [i32; 3],
    ) -> bool {
        false
    }
}

/// Asks each feature in turn; the first `Flow::Cancel` stops the others and is the answer.
pub fn first_cancel(mut ask: impl FnMut(&dyn Feature) -> Flow) -> Flow {
    for f in FEATURES {
        if ask(*f) == Flow::Cancel {
            return Flow::Cancel;
        }
    }
    Flow::Continue
}

/// Whether `level`'s game time moved since this was last asked for it (false while the level is
/// frozen: `level_tick_post` still fires then, block entities don't tick).
pub fn game_time_advanced(host: &dyn Host, level: LevelRef) -> bool {
    static LAST: std::sync::Mutex<Vec<(String, i64)>> = std::sync::Mutex::new(Vec::new());
    let Some(time) = level.game_time(host) else {
        return false;
    };
    let mut last = LAST.lock().unwrap();
    let dim = level.dimension_id();
    match last.iter_mut().find(|(d, _)| d == dim) {
        Some((_, t)) if *t == time => false,
        Some((_, t)) => {
            *t = time;
            true
        }
        None => {
            last.push((dim.to_owned(), time));
            true
        }
    }
}

/// Every feature's kinetic blocks.
pub fn kinetic_blocks() -> &'static [KineticBlock] {
    static ALL: OnceLock<Vec<KineticBlock>> = OnceLock::new();
    ALL.get_or_init(|| FEATURES.iter().flat_map(|f| f.kinetic().iter().copied()).collect())
}

/// The feature kinetic block with this path.
pub fn kinetic_block(path: &str) -> Option<&'static KineticBlock> {
    kinetic_blocks().iter().find(|k| k.path == path)
}

/// Every feature's partial models.
pub fn parts() -> impl Iterator<Item = Part> {
    FEATURES.iter().flat_map(|f| f.parts().iter().copied())
}

/// The value boxes a feature gives the block `id`.
pub fn value_boxes(id: &str) -> Option<&'static ValueBoxes> {
    FEATURES.iter().flat_map(|f| f.value_boxes().iter()).find(|v| v.block == id)
}

/// Every feature's goggle lines for the block `path`.
pub fn goggles(path: &str) -> impl Iterator<Item = &'static Goggles> {
    FEATURES.iter().flat_map(|f| f.goggles().iter()).filter(move |g| g.path == path)
}

/// Every feature's actors, in a fixed order (an actor's index is its place here).
pub fn actors() -> &'static [Actor] {
    static ALL: OnceLock<Vec<Actor>> = OnceLock::new();
    ALL.get_or_init(|| FEATURES.iter().flat_map(|f| f.actors().iter().copied()).collect())
}

/// A feature with no hooks or tables yet: the stub each later package starts from.
pub struct Stub(pub &'static str);

impl Feature for Stub {
    fn name(&self) -> &'static str {
        self.0
    }
}
