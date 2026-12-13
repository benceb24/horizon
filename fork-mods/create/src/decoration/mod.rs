//! Connected textures and decoration blocks. Package P2 of the Create-95 plan.
//!
//! Connected textures are not code: `tools/ct.py` (run by `prepare.py`) turns Create's sheets into
//! OptiFine CTM rules the engine reads from the mod's assets. The blocks:
//! - [`doors`]: sliding and folding doors, with [`doors::set_open`] for other packages;
//! - [`girder`]: metal girders joining into beams and poles;
//! - [`placard`]: shows an item and pulses when clicked with the same item;
//! - [`clock`]: the cuckoo clocks, showing the time of day;
//! - [`nozzle`]: spreads a fan's air in every direction.

pub mod clock;
pub mod doors;
pub mod girder;
pub mod nozzle;
pub mod placard;

use mod_api::{Registrar, RegistrationContext};

use crate::features::{Feature, KineticBlock, Part};

/// The doors' and the clock's partial models.
static PARTS: [Part; 10] = {
    let mut all = [doors::PARTS[0]; 10];
    let mut i = 0;
    while i < 4 {
        all[i] = doors::PARTS[i];
        i += 1;
    }
    while i < 10 {
        all[i] = clock::PARTS[i - 4];
        i += 1;
    }
    all
};

/// P2's blocks.
pub struct Decoration;

pub static FEATURE: Decoration = Decoration;

impl Feature for Decoration {
    fn name(&self) -> &'static str {
        "decoration"
    }

    fn register(&self, registrar: &mut dyn Registrar, _context: &RegistrationContext) {
        doors::register(registrar);
        placard::register(registrar);
        nozzle::register(registrar);
        let key = registrar.block_key("create:metal_girder");
        registrar.block_part(key, girder::GirderBlock);
    }

    fn level_tick(&self, host: &mut dyn mod_api::ServerHost, level: mod_api::LevelRef) {
        placard::level_tick(host, level);
    }

    fn parts(&self) -> &'static [Part] {
        &PARTS
    }

    fn kinetic(&self) -> &'static [KineticBlock] {
        &clock::KINETIC
    }
}
