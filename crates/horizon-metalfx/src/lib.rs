//! Apple's MetalFX upscalers (macOS 13 and later) under wgpu's Metal backend: the Objective-C
//! calls the renderer (`horizon-client-render`, which forbids unsafe code) can't make itself.
//! The renderer draws MetalFX's inputs and turns its output back into the frame with wgpu
//! (`gfx/world_post/metalfx.rs`); this crate makes the scalers, checks the textures it gets,
//! and encodes a scaler into a command buffer of its own.
//!
//! MetalFX is loaded at run time (`dlopen`), not linked: the game still starts on a macOS
//! without it, and its classes are reached through the Objective-C runtime by name.
//!
//! Empty on other platforms.

#[cfg(target_os = "macos")]
mod apple;
#[cfg(target_os = "macos")]
pub use apple::*;
