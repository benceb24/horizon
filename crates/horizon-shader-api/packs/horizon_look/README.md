# Horizon Shaders

An optional Horizon WGSL pack for the Overworld. Select **Horizon Shaders**
under **Options > Horizon Settings > Shader Packs**. The pack keeps vanilla's
sun, moon, stars and clouds, and uses the game's upscaler.

## Third-party

The tone curve adapts the Reinhard luminance function from
[Bevy 0.18.1](https://github.com/bevyengine/bevy/blob/v0.18.1/crates/bevy_core_pipeline/src/tonemapping/tonemapping_shared.wgsl).
Bevy credits [64's tonemapping article](https://64.github.io/tonemapping/).
The adaptation scales the shoulder to the display headroom and cancels the
division by luminance, so black stays finite.
