//! Bogeys, stations and train assembly. Package T3 of the Create-95 plan.
//!
//! - [`bogey`]: the small and large bogeys, their wrench and drawing.
//! - [`station`]: the station block entity, its drawing, clicks and edits.
//! - [`assembly`]: the assembly area, bogey placing, `assemble` and disassembly.
//! - [`train`]: the saved trains (`trains.dat`), one moving structure per carriage.
//! - [`screens`]: the station and assembly screens.

pub mod assembly;
pub mod bogey;
pub mod screens;
pub mod station;
pub mod train;

use mod_api::{ClientHost, Flow, HostSide, InteractionResult, LevelRef, Registrar, RegistrationContext, ServerHost};

pub struct Stations;

pub static FEATURE: Stations = Stations;

const PARTS: &[crate::features::Part] = &[
    ("bogey_frame", "create:block/track/bogey/bogey_frame", crate::kinetics::geometry::Dir::Up),
    ("bogey_wheel", "create:block/track/bogey/bogey_wheel", crate::kinetics::geometry::Dir::Up),
    ("bogey_drive", "create:block/track/bogey/bogey_drive", crate::kinetics::geometry::Dir::Up),
    ("bogey_drive_belt", "create:block/track/bogey/bogey_drive_belt", crate::kinetics::geometry::Dir::Up),
    ("bogey_drive_piston", "create:block/track/bogey/bogey_drive_piston", crate::kinetics::geometry::Dir::Up),
    ("bogey_drive_wheel", "create:block/track/bogey/bogey_drive_wheel", crate::kinetics::geometry::Dir::Up),
    ("bogey_drive_wheel_pin", "create:block/track/bogey/bogey_drive_wheel_pin", crate::kinetics::geometry::Dir::Up),
    ("bogey_shaft", "create:block/shaft", crate::kinetics::geometry::Dir::Up),
    ("station_flag_on", "create:block/track_station/flag_on", crate::kinetics::geometry::Dir::Up),
    ("station_flag_off", "create:block/track_station/flag_off", crate::kinetics::geometry::Dir::Up),
    ("station_flag_assemble", "create:block/track_station/flag_assemble", crate::kinetics::geometry::Dir::Up),
];

impl crate::features::Feature for Stations {
    fn name(&self) -> &'static str {
        "trains::station"
    }

    fn register(&self, registrar: &mut dyn Registrar, _context: &RegistrationContext) {
        let ty = registrar.block_entity_type("bogey").blocks(&["small_bogey", "large_bogey"]).build();
        let attached = registrar.block_entity_part(&ty, bogey::BogeyEntity);
        debug_assert!(attached.is_ok(), "the bogey part attaches once: {attached:?}");
        station::register(registrar);
        crate::trains::graph::set_train_report(train::report);
    }

    fn level_tick(&self, host: &mut dyn ServerHost, level: LevelRef) {
        station::level_tick(host, level);
    }

    fn client_tick(&self, host: &mut dyn ClientHost) {
        screens::client_tick(host);
    }

    fn use_item_on_block(&self, host: HostSide, event: &mut mod_api::UseItemOnBlockEvent<'_>) -> Flow {
        station::use_item_on_block(host, event)
    }

    fn client_use(&self, host: &dyn ClientHost, event: &mod_api::UseItemOnBlockEvent<'_>) -> Option<InteractionResult> {
        station::client_answer(host, event)
    }

    fn wrench(&self, host: &mut dyn ServerHost, click: &mod_api::BlockClick<'_>) -> Option<InteractionResult> {
        bogey::wrench(host, click)
    }

    fn parts(&self) -> &'static [crate::features::Part] {
        PARTS
    }

    fn screen_render(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
        screens::render(host, event);
    }

    fn screen_mouse_pressed(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        screens::mouse_pressed(host, event)
    }

    fn screen_key_pressed(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> Flow {
        screens::key_pressed(host, event)
    }

    fn screen_char_typed(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> Flow {
        screens::char_typed(host, event)
    }
}
