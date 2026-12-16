//! Package C2's contraption pieces: the mechanical roller, the portable fluid interface, minecart
//! couplings, the sticker (Q4), and putting back the structure of a piston, pulley or clockwork bearing removed
//! while it runs.

pub mod coupling;
pub mod fluid_interface;
pub mod removed;
pub mod roller;
pub mod sticker;

use mod_api::{HostSide, LevelRef, Registrar, RegistrationContext, ServerHost};

use mod_api::Flow;

use crate::features::{Actor, Part, ValueBoxes};

pub struct More;

pub static FEATURE: More = More;

static ACTORS: &[Actor] = &[roller::ACTOR, fluid_interface::ACTOR];

static PARTS: [Part; 9] = [
    roller::PARTS[0],
    roller::PARTS[1],
    fluid_interface::PARTS[0],
    fluid_interface::PARTS[1],
    fluid_interface::PARTS[2],
    coupling::PARTS[0],
    coupling::PARTS[1],
    coupling::PARTS[2],
    sticker::PARTS[0],
];

impl crate::features::Feature for More {
    fn name(&self) -> &'static str {
        "contraptions::more"
    }

    fn register(&self, registrar: &mut dyn Registrar, context: &RegistrationContext) {
        roller::register(registrar, context);
        fluid_interface::register(registrar, context);
        coupling::register(registrar);
        sticker::register(registrar);
    }

    fn level_tick(&self, host: &mut dyn ServerHost, level: LevelRef) {
        removed::level_tick(host, level);
        roller::level_tick(host, level);
        coupling::level_tick(host, level);
        sticker::level_tick(host, level);
    }

    fn use_item_on_block(&self, host: HostSide, event: &mut mod_api::UseItemOnBlockEvent<'_>) -> Flow {
        roller::use_item_on_block(host, event)
    }

    fn world_draw(&self, host: &dyn mod_api::ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
        coupling::world_draw(host, event);
    }

    fn parts(&self) -> &'static [Part] {
        &PARTS
    }

    fn value_boxes(&self) -> &'static [ValueBoxes] {
        roller::VALUE_BOXES
    }

    fn actors(&self) -> &'static [Actor] {
        ACTORS
    }
}
