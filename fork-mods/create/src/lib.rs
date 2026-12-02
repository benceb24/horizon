//! Create, ported to Horizon as a WebAssembly mod.
use mod_api::{Hooks, Registrar, RegistrationContext};

pub mod recipes;

/// The mod's session state.
#[derive(Default)]
pub struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn register(&self, registrar: &mut dyn Registrar, _context: &RegistrationContext) {
        recipes::register(registrar);
    }
}
