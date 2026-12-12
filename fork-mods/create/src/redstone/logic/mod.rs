//! Create's redstone logic blocks. Package R1 owns this file and the diodes, latches, analog lever,
//! contact, rose quartz lamp and desk bell; package R2 owns `observer.rs`, `threshold.rs`,
//! `nixie.rs` and `controller.rs` (plan risk 23), each its own [`crate::features::Feature`] listed
//! in [`crate::features::FEATURES`].

pub mod observer;
pub mod threshold;
pub mod nixie;
pub mod controller;

/// R1's logic blocks.
pub struct Logic;

pub static FEATURE: Logic = Logic;

impl crate::features::Feature for Logic {
    fn name(&self) -> &'static str {
        "redstone::logic"
    }
}
