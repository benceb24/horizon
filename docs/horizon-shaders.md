# Horizon Shaders

Horizon Shaders (`horizon_look`) is a shader pack that ships with the game. It gives the Overworld a new sky, distance haze, a
tone curve, soft sun shadows, water with waves and reflections, and (optionally) waving plants. It is written in
Horizon's own WGSL pack format ([shaders.md](api/shaders.md)), so it keeps the engine's anti-aliasing and
upscaler (FSR 3.1, MetalFX). The Nether, the End, underwater, blindness and darkness keep vanilla's look.

It is **not picked by default**. Pick **Horizon Shaders** under **Options → Video Settings... → Shaders →
Shader Packs...**. Without it, no pack code runs. The game writes the pack to
`shaderpacks/horizon_look/` in the game folder on start. If you edit your copy, the game keeps your edits.

The design and the work packages are in [horizon-shader-plan.md](horizon-shader-plan.md). The pack's files are in
`crates/horizon-shader-api/packs/horizon_look/`.

## Presets

A preset is a set of the pack's options; the game has no preset switch. The defaults are **Medium**.

| Preset | Shadows | Shadow resolution, distance | Waving Plants | Water terrain reflections | M5 estimate, MetalFX Quality / Balanced | Aim on the M5 at 2560×1440 |
| --- | --- | --- | --- | --- | --- | --- |
| Low | off | n/a | off | off | 1.2 / 1.1 ms | about 120 fps |
| **Medium** (default) | on | 1024, 64 blocks | off | off | 2.3 / 2.2 ms | about 100–105 fps |
| High | on | 1536, 96 blocks | on | on | 4.4 / 4.2 ms | about 85 fps |
| (Max) | on | 2048, 128 blocks | on | on | 6.0 / 5.8 ms | about 75 fps |

The colour options (Exposure 0.6, Contrast 1.0, Saturation 1.1, Warmth 0.0) are the same in every preset.

**Waving Plants is off in Medium.** On a GPU that is limited by geometry, like the M5, waving costs about 0.8 ms.
That is about as much as the shadow map. Each corner of terrain is moved in the world pass and again in the shadow
pass. Turn it on if your frame rate allows it.

### How the estimates are made

The estimates come from measurements on an RX 5700 XT (Vulkan, frame cap off), at three places and noon, with
[`tools/shader_look/perf.py`](../tools/shader_look/perf.py). Runs repeat within 1%. They are scaled to the M5 with
the ratios that WP0 measured ([tools/shader_look/README.md](../tools/shader_look/README.md)). Geometry work is
multiplied by `kg` = 5.43. That is the shadow map's passes and the waving share of the world pass. Everything
else is multiplied by `kp` = 2.08. [`tools/shader_look/budget.py`](../tools/shader_look/budget.py) does the split.
The world is measured at the upscaler's render size: 1707×960 for Quality and 1506×847 for Balanced. The tone curve
runs at the window's size, so its native time is used.

| Preset | 5700 XT added, native / Quality size | M5 shadow-map draw (geometry) | M5 per-pixel work, Quality |
| --- | --- | --- | --- |
| Low | 0.98 / 0.54 ms | 0 | 1.22 ms |
| Medium | 1.26 / 0.77 ms | 1.07 ms | 1.28 ms |
| High | 1.67 / 1.17 ms | 2.99 ms (with waving: 0.62 of it) | 1.38 ms |
| Max | 1.99 / 1.48 ms | 4.57 ms | 1.42 ms |

The frame rates assume the M5's frame without a pack: 7–7.5 ms with the upscaler on (plan §2). Medium then takes
9.3–9.8 ms, which leaves only 2–7% spare at 100 fps. The plan wants 15% spare for heat, because an Air has no fan.
Expect Medium to settle nearer 90–100 fps over a long session. All of this is an estimate made from
the ratios. One run of `perf.py` on the Mac (`python3 tools/shader_look/perf.py --pack horizon:horizon_look --out
m5.json`) would replace the estimates with measurements.

### What any pack costs, and what this one adds

A pack with stages that do almost nothing still adds about 0.5 ms on the 5700 XT at native size. That is about
0.75 ms on the M5 at Quality. The time goes to the engine's path for packs: the material stage in the world pass,
the sky and tone-curve passes, and the copy of the world behind water. That is why Low misses the plan's 0.8 ms.
The pack's own code in Low costs about 0.45 ms on the M5.

In the world pass, shading code costs time even when a branch is not taken. The terrain has a lot of overdraw, and
a larger shader has fewer fragments in flight. Keep new code in `material.wgsl` small, and put rare work behind
`override` options (a disabled option costs nothing). An `if` that depends on a uniform still costs time.

Cuts made, following the plan's cut list: terrain reflections are only in High; bloom is not in the pack (WP6);
shadows default to 1024 texels over 64 blocks; and waving is off by default. Waving was not on the list, but it
cost more than the plan's estimate of 0.1 ms. Refraction (reading `opaque_color`) cost less than 0.01 ms, so it
stays. The every-other-frame shadow redraw (WP5b) was not needed for Medium.

## The look

The look was tuned against Complementary Reimagined r5.10.1 with default options. Only its screenshots were
measured. None of its code, constants or files were read. WP0's tool captures the same six places at five times
of day. It then compares rectangles of sky, haze, sunlit and shaded ground, and water as colour differences
(ΔE2000):

| Mean ΔE2000 to the reference | Sunrise | Noon | Afternoon | Sunset | Midnight | All |
| --- | --- | --- | --- | --- | --- | --- |
| Vanilla | 21.0 | 14.8 | 14.8 | 23.9 | 9.0 | 16.7 |
| Pack before WP5 | 19.4 | 13.8 | 13.9 | 21.3 | 8.5 | 15.4 |
| Pack after WP5 | 7.1 | 5.7 | 7.0 | 9.6 | 4.0 | 6.7 |

Most regions are now under the plan's ΔE of about 10. The plan also asks that the ratio of sunlit to shaded
ground be within 25% of the reference's. That holds at 6 of the 10 daytime samples. Under trees and on snowy
slopes the pack's shade stays darker than the reference's. The pack keeps vanilla's own occlusion and light there.
Your own screenshots are the final judge.

Every colour and strength is in `look.wgsl`:

- **Tone curve** (`tonemap.wgsl`). It is linear up to 60% of the display's white, then an exponential shoulder.
  The colour is scaled by luminance, so hues stay the same. Exposure defaults to +0.6 stops. The pack's first
  curve was Reinhard, which halved paper white in SDR and made the picture grey.
- **Sky** (`common.wgsl`, `hl_atmosphere`). Day and night have horizon and zenith colours. At dawn and dusk a tint
  covers the whole sky. It is warmest low down and toward the sun. The fog colour is the same function along the
  view ray, so far terrain fades into the sky behind it.
- **Haze.** It starts at a quarter of the render distance and is thicker low down. It is lighter than before, and
  never less than vanilla's fog.
- **Light** (`lighting.wgsl`). Vanilla's lit colour is the base. On top of it go sunlight and its shadow, a soft
  blue fill from the open sky, a warm tint at dawn and dusk, an afterglow on faces toward a sun just below the
  horizon, and a dimmer, bluer night. Leaves are lit from both sides and let some sun through their own shade.
- **Water** (`water.wgsl`). The waves are three octaves of value noise. Each octave is turned and drifts its own
  way, so no rows of regular waves form. The water is clearer in the shallows. Toward the render distance all
  water takes one fixed depth, so the near water and the far terrain's water meet without an edge.

## Checking a change

```sh
cargo build --profile fast -p horizon-shader-api --bin horizon-shader
target/fast/horizon-shader check crates/horizon-shader-api/packs/horizon_look
cargo test -p horizon-shader-api
# pictures and numbers (tools/shader_look/README.md); a pack folder is picked by its path
python3 tools/shader_look/capture.py --pack crates/horizon-shader-api/packs/horizon_look --out .local/shader_look/horizon
python3 tools/shader_look/perf.py --pack crates/horizon-shader-api/packs/horizon_look --size 1707x960 --out .local/shader_look/perf_q.json
python3 tools/shader_look/budget.py .local/shader_look/perf_vanilla_q.json .local/shader_look/perf_q.json --tonemap-native 0.086
```

`perf.py --options FILE` takes a preset as the pack's option values, one `id=value` per line. A bool is 0 or 1,
and a choice is its index: Medium is `hl_shadows=1`, `hl_shadow_resolution=0`, `hl_shadow_distance=0`,
`hl_waving=0`, `water_reflections=0`.
