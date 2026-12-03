# gpui-fast-apple

GPUI with gpui-fast rendering and layout optimizations.

Source and documentation: [https://github.com/longbridge/gpui-fast](https://github.com/longbridge/gpui-fast).

Forked from Zed's GPUI; distributed under Apache-2.0.

Use the core as `gpui = { package = "gpui-fast", version = "0.1.15" }` to preserve paths emitted by its macros.

Patched for Horizon: `build.rs` picks its work by the target, not the host, and a host without Xcode's
`xcrun` (a cross-build from Linux) stitches the Metal shaders for compilation at startup
(`newLibraryWithSource`, cfg `gpui_runtime_shaders`) instead of building a metallib.
