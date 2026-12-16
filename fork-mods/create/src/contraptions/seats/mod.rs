//! Seats, contraption controls and the elevator. Package C1 of the Create-95 plan.
//!
//! - [`seat`]: sitting on seats, on the ground and on contraptions (`seat::{sit, sitter_at,
//!   seats_of}` for trains and others).
//! - [`controls`]: contraption controls, switching a contraption's actors off and on.
//! - [`elevator`]: the elevator pulley, its contacts and floor selection.

pub mod controls;
pub mod elevator;
pub mod elevator_doors;
pub mod seat;

use mod_api::{
    ClientHost, Compound, Flow, HostSide, InteractionResult, LevelRef, MovingStructureId, PlayerRef, Registrar,
    RegistrationContext, ServerHost,
};

use crate::contraptions::actors::Kind;
use crate::features::Actor;

pub struct Seats;

pub static FEATURE: Seats = Seats;

macro_rules! seat_actors {
    ($($colour:literal),*) => {
        &[$(Actor {
            block: concat!("create:", $colour, "_seat"),
            name: concat!("seat_", $colour),
            reach: 0.0,
            tick: seat::actor_tick,
            draw: None,
        }),*,
        controls::ACTOR]
    };
}

static ACTORS: &[Actor] = seat_actors!(
    "white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray", "light_gray", "cyan", "purple",
    "blue", "brown", "green", "red", "black"
);

/// Whether an actor kind is one of the seats.
pub fn is_seat_kind(kind: Kind) -> bool {
    match kind {
        Kind::Feature(i) => crate::features::actors()
            .get(usize::from(i))
            .is_some_and(|a| a.name.starts_with("seat_")),
        _ => false,
    }
}

impl crate::features::Feature for Seats {
    fn name(&self) -> &'static str {
        "contraptions::seats"
    }

    fn register(&self, registrar: &mut dyn Registrar, context: &RegistrationContext) {
        controls::register(registrar, context);
        elevator::register(registrar, context);
    }

    fn level_tick(&self, host: &mut dyn ServerHost, level: LevelRef) {
        seat::level_tick(host, level);
        controls::level_tick(host, level);
        elevator::level_tick(host, level);
    }

    fn client_tick(&self, host: &mut dyn ClientHost) {
        elevator::client_tick(host);
    }

    fn use_item_on_block(&self, host: HostSide, event: &mut mod_api::UseItemOnBlockEvent<'_>) -> Flow {
        let HostSide::Server(h) = host else {
            return Flow::Continue;
        };
        if event.phase != mod_api::UsePhase::Block {
            return Flow::Continue;
        }
        let answer = seat::use_on(h, &event.click)
            .or_else(|| controls::use_on(h, &event.click))
            .or_else(|| elevator::use_on(h, &event.click));
        match answer {
            Some(r) => {
                *event.cancellation_result = r;
                Flow::Cancel
            }
            None => Flow::Continue,
        }
    }

    fn client_use(&self, host: &dyn ClientHost, event: &mod_api::UseItemOnBlockEvent<'_>) -> Option<InteractionResult> {
        if event.phase != mod_api::UsePhase::Block {
            return None;
        }
        seat::client_use(host, &event.click)
            .or_else(|| controls::client_use(host, &event.click))
            .or_else(|| elevator::client_use(host, &event.click))
    }

    fn mouse_scrolling(&self, host: &mut dyn ClientHost, event: &mut mod_api::MouseScrollingEvent) -> Flow {
        elevator::mouse_scrolling(host, event)
    }

    fn gui_render(&self, host: &dyn ClientHost, event: &mut mod_api::GuiRenderPostEvent<'_>) {
        elevator::gui_render(host, event);
    }

    fn screen_render(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
        elevator::screen_render(host, event);
    }

    fn screen_mouse_pressed(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        elevator::screen_mouse_pressed(host, event)
    }

    fn screen_key_pressed(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> Flow {
        elevator::screen_key_pressed(host, event)
    }

    fn screen_char_typed(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> Flow {
        elevator::screen_char_typed(host, event)
    }

    fn kinetic(&self) -> &'static [crate::features::KineticBlock] {
        elevator::KINETIC
    }

    fn parts(&self) -> &'static [crate::features::Part] {
        static ALL: std::sync::OnceLock<Vec<crate::features::Part>> = std::sync::OnceLock::new();
        ALL.get_or_init(|| [controls::PARTS, elevator::PARTS].concat())
    }

    fn value_boxes(&self) -> &'static [crate::features::ValueBoxes] {
        controls::VALUE_BOXES
    }

    fn actors(&self) -> &'static [Actor] {
        ACTORS
    }

    fn structure_targets(&self, data: &Compound) -> Vec<[i32; 3]> {
        let mut out = seat::seats_of(data);
        out.extend(controls::controls_of(data));
        out
    }

    fn structure_click(&self, host: &mut dyn ServerHost, player: PlayerRef, structure: MovingStructureId, local: [i32; 3]) -> bool {
        seat::structure_click(host, player, structure, local) || controls::structure_click(host, player, structure, local)
    }
}
