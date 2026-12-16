//! Connected textures and decoration blocks. Package P2 of the Create-95 plan.
//!
//! Connected textures are not code: `tools/ct.py` (run by `prepare.py`) turns Create's sheets into
//! OptiFine CTM rules the engine reads from the mod's assets. The blocks:
//! - [`doors`]: sliding and folding doors, with [`doors::set_open`] for other packages;
//! - [`girder`]: metal girders joining into beams and poles;
//! - [`placard`]: shows an item and pulses when clicked with the same item;
//! - [`clock`]: the cuckoo clocks, showing the time of day;
//! - [`nozzle`]: spreads a fan's air in every direction;
//! - [`bracket`]: wooden and metal brackets on shafts and pipes;
//! - [`bell`]: the peculiar and haunted bells (Create's `equipment/bell`), with soul pulses;
//! - [`templates`]: Create's rules on the metal scaffolding and ladders;
//! - [`copycat`]: copycat panels and steps, drawn as their material (package Q6).

pub mod bell;
pub mod bracket;
pub mod clock;
pub mod copycat;
pub mod doors;
pub mod girder;
pub mod nozzle;
pub mod placard;
pub mod templates;

use mod_api::{Registrar, RegistrationContext};

use crate::features::{Feature, KineticBlock, Part};

/// The doors' and the clock's partial models.
static PARTS: [Part; 12] = {
    let mut all = [doors::PARTS[0]; 12];
    let mut i = 0;
    while i < 4 {
        all[i] = doors::PARTS[i];
        i += 1;
    }
    while i < 10 {
        all[i] = clock::PARTS[i - 4];
        i += 1;
    }
    while i < 12 {
        all[i] = bell::PARTS[i - 10];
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
        bell::register(registrar);
        templates::register(registrar);
        copycat::register(registrar);
        let key = registrar.block_key("create:metal_girder");
        registrar.block_part(key, girder::GirderBlock);
    }

    fn level_tick(&self, host: &mut dyn mod_api::ServerHost, level: mod_api::LevelRef) {
        placard::level_tick(host, level);
        bracket::level_tick(host, level);
        bell::level_tick(host, level);
        copycat::level_tick(host, level);
    }

    fn register_particle_providers(&self, _context: &RegistrationContext, event: &mut mod_api::RegisterParticleProvidersEvent<'_>) {
        bell::register_particle_providers(event);
    }

    fn use_item_on_block(&self, mut host: mod_api::HostSide, event: &mut mod_api::UseItemOnBlockEvent<'_>) -> mod_api::Flow {
        if copycat::use_item_on_block(host.reborrow(), event) == mod_api::Flow::Cancel {
            return mod_api::Flow::Cancel;
        }
        bracket::use_item_on_block(host, event)
    }

    fn wrench(&self, host: &mut dyn mod_api::ServerHost, click: &mod_api::BlockClick<'_>) -> Option<mod_api::InteractionResult> {
        bracket::wrench(host, click).or_else(|| copycat::wrench(host, click))
    }

    fn break_block(&self, host: &mut dyn mod_api::ServerHost, event: &mut mod_api::BreakBlockEvent<'_>) -> mod_api::Flow {
        copycat::break_block(host, event)
    }

    /// Create's client answers (`isClientSide → SUCCESS`) for the clicks copycats take.
    fn client_use(&self, host: &dyn mod_api::ClientHost, event: &mod_api::UseItemOnBlockEvent<'_>) -> Option<mod_api::InteractionResult> {
        if event.phase != mod_api::UsePhase::Block {
            return None;
        }
        copycat::client_use(host, event.click)
    }

    fn left_click_block(&self, host: &mut dyn mod_api::ServerHost, event: &mut mod_api::LeftClickBlockEvent) -> mod_api::Flow {
        placard::left_click_block(host, event)
    }

    fn parts(&self) -> &'static [Part] {
        &PARTS
    }

    fn kinetic(&self) -> &'static [KineticBlock] {
        &clock::KINETIC
    }
}
