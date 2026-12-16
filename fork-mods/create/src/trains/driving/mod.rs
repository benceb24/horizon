//! Driving by hand, the train HUD, train sounds and doors. Package T5 of the Create-95 plan.
//!
//! - [`controls`]: `ControlsInteractionBehaviour` (a click on carried controls takes control),
//!   `ControlsServerHandler` (held keys, 30-tick timeout), `CarriageContraptionEntity.control`
//!   (W/S speed, A/D steer, space approaches a station, sneak lets go), the HUD and honk packets'
//!   server halves, the prompts (`TrainPromptPacket`).
//! - [`search`]: `Navigation.search` bounded, `findNearestApproachable`, `findPathTo`,
//!   `startNavigation` for the driver's approach, and a stand-in for `Navigation.tick`'s
//!   approach speed until T7's navigation drives it ([`set_navigation_drives`]).
//! - [`client`]: `ControlsHandler` (keys read through `movement_input` and held off the player),
//!   `TrainHUD` (speed, throttle, prompt, direction), scroll for the throttle, the whistle key.
//! - [`sounds`]: `CarriageSounds` (steam chuffs, wheel loops, the steam release on stopping, the
//!   manual whistle).
//! - [`doors`]: `SlidingDoorMovementBehaviour.tickOpen` for carriages at a station
//!   (`getTrainStationDoorControl`, the station's `DoorControl`).

pub mod client;
pub mod controls;
pub mod doors;
pub mod levers;
pub mod search;
pub mod sounds;

use std::sync::atomic::{AtomicBool, Ordering};

use mod_api::{
    ClientHost, Compound, Flow, LevelRef, MovingStructureId, PlayerRef, Registrar,
    RegistrationContext, ServerHost,
};

pub struct Driving;

pub static FEATURE: Driving = Driving;

/// `AllConfigs.server().trains.manualTrainSpeedModifier` (default).
pub const MANUAL_SPEED_MODIFIER: f64 = 0.75;

static NAVIGATION_DRIVES: AtomicBool = AtomicBool::new(false);

/// T7's `Navigation.tick` says it drives every train with a destination (the driver's approach
/// too). Until then [`search::approach_tick`] drives the approach the driver started.
pub fn set_navigation_drives(yes: bool) {
    NAVIGATION_DRIVES.store(yes, Ordering::Relaxed);
}

pub fn navigation_drives() -> bool {
    NAVIGATION_DRIVES.load(Ordering::Relaxed)
}

fn before_move(host: &mut dyn ServerHost, level: LevelRef, trains: &[u128]) {
    controls::tick(host, level, trains);
    if !navigation_drives() {
        search::approach_tick(host, trains);
    }
}

fn after_move(host: &mut dyn ServerHost, level: LevelRef, moved: &[(u128, f64)]) {
    doors::tick(host, level, moved);
}

impl crate::features::Feature for Driving {
    fn name(&self) -> &'static str {
        "trains::driving"
    }

    fn register(&self, registrar: &mut dyn Registrar, _context: &RegistrationContext) {
        controls::register(registrar);
        levers::register(registrar);
        crate::trains::motion::add_hooks(crate::trains::motion::Hooks { before_move, after_move });
    }

    fn level_tick(&self, host: &mut dyn ServerHost, level: LevelRef) {
        controls::level_tick(host, level);
    }

    fn client_tick(&self, host: &mut dyn ClientHost) {
        client::tick(host);
        levers::client_tick(host);
        sounds::tick(host);
    }

    fn movement_input(&self, host: &dyn ClientHost, event: &mut mod_api::MovementInputEvent) {
        client::movement_input(host, event);
    }

    fn mouse_scrolling(&self, host: &mut dyn ClientHost, event: &mut mod_api::MouseScrollingEvent) -> Flow {
        client::mouse_scrolling(host, event)
    }

    fn gui_render(&self, host: &dyn ClientHost, event: &mut mod_api::GuiRenderPostEvent<'_>) {
        client::gui_render(host, event);
    }

    fn parts(&self) -> &'static [crate::features::Part] {
        levers::PARTS
    }

    fn structure_targets(&self, data: &Compound) -> Vec<[i32; 3]> {
        controls::controls_of(data).into_iter().map(|(p, _)| p).collect()
    }

    fn structure_click(&self, host: &mut dyn ServerHost, player: PlayerRef, structure: MovingStructureId, local: [i32; 3]) -> bool {
        controls::structure_click(host, player, structure, local)
    }

}
