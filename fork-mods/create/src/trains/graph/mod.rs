//! The track graph, saved railways and track targets. Package T2 of the Create-95 plan.

pub mod location;
pub mod model;
pub mod occupancy;
pub mod propagate;
pub mod railways;
pub mod tracks;

pub static FEATURE: crate::features::Stub = crate::features::Stub("trains::graph");
