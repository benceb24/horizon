//! Track blocks, curves and placement. Package T1 of the Create-95 plan.
//!
//! [`shape`] is the data other packages read (block state `shape`, block-entity `Connections`).

pub mod mth;
pub mod shape;

pub static FEATURE: crate::features::Stub = crate::features::Stub("trains::track");
