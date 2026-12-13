//! Connected textures and decoration blocks. Package P2 of the Create-95 plan.
//!
//! Connected textures are not code: `tools/ct.py` (run by `prepare.py`) turns Create's sheets into
//! OptiFine CTM rules the engine reads from the mod's assets. The blocks:
//! - [`doors`]: sliding and folding doors, with [`doors::set_open`] for other packages.

pub mod doors;

use mod_api::{Registrar, RegistrationContext};

use crate::features::{Feature, Part};

/// P2's blocks.
pub struct Decoration;

pub static FEATURE: Decoration = Decoration;

impl Feature for Decoration {
    fn name(&self) -> &'static str {
        "decoration"
    }

    fn register(&self, registrar: &mut dyn Registrar, _context: &RegistrationContext) {
        doors::register(registrar);
    }

    fn parts(&self) -> &'static [Part] {
        &doors::PARTS
    }
}
