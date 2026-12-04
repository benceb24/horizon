# Horizon Shaders: plan

A minimal, engine-native look that gets most of the visual value of the `shaders/` pack played today
(Complementary Reimagined) at a fraction of its cost. Plan only; nothing here is built yet.

**Target:** stable 100–120 fps at 2560×1440 on an Apple M5 MacBook Air (Metal), MetalFX temporal at
Quality–Balanced (the world drawn at about 1707×960 down to 1506×847). FSR 3.1 elsewhere.

**Shape of the solution:** one built-in pack in Horizon's own WGSL format (shader API 0.2), id `horizon_look`, shown
as "Horizon Shaders" in Options > Horizon Settings > Shader Packs. It is **not picked by default**: without it the
game is vanilla's look and no pack code runs. Nearly everything is new files; section 6 lists every upstream file
touched, and that list was the constraint used to choose between designs.

## 1. What exists, what is missing

Read from `docs/api/shaders.md`, `docs/api/shaders-reference-0.2.md`, `crates/horizon-shader-api/`,
`crates/horizon-client-render/src/gfx/native_*.rs` and `gfx/world_post.rs`.

| Feature | Already there (API 0.2) | Missing |
| --- | --- | --- |
| Sun shadows | `[shadow]`: one distorted depth map from the sun or moon, terrain and entities, sizes and on/off driven by options (`native_shadow.rs`); `shadow_map`, `shadow_sampler` (2×2 PCF), `shadow_position` in the material and entity stages | Nothing for v1. The map is redrawn **every frame** (Shadow Cache in `pack_post.rs` is for `shaders/` packs only). An "every other frame" key is an engine addition, planned only if measurements need it (WP5b) |
| Sky, atmosphere | `[sky]` stage, with vanilla's sun, moon, stars and clouds kept on top | Nothing |
| Distance fog | `[frame] fog = "pack"` with `vanilla_fog(position)`, `fog_environment`, `fog_render`; the material stage also draws far terrain (LOD tiles), so fog and sky meet there | What Horizon draws itself (particles, clouds, hand, dropped items) keeps vanilla's fog: accepted |
| Tone mapping, grading | `[tonemap]`, once per window pixel, HDR-aware (`frame.headroom`) | Nothing |
| Water | Material stage: `fluid`, `normal`, `opaque_depth`, `opaque_color` (the world behind the water), `screen`. A planar mirror exists (`[reflection]`) but redraws the world | Nothing. The mirror is **not used**: screen-space reflection inside the material instead |
| Waving plants | `[vertex]` stage, applied to the world and the shadow map; `[[materials]]` ids by sprite or block | Nothing |
| Upscaler (MetalFX, FSR 3.1), jitter, motion | A pack **without a `[[post]]` chain**, with the default `blend = "gamma"` and a `[tonemap]` that never reads `previous`, keeps the engine's resolve and upscaling (`Capabilities::engine_upscale`, `native_pack.rs`; `resolve_taa_staged` in the frame). Jitter, depth reprojection and entity motion are then the engine's | Nothing, **as long as the pack has no `[[post]]` chain**. This rule decides the bloom design below |
| Bloom | `[[post]]` with `output` and `scale` (1, 0.5, 0.25) | A pack with any `[[post]]` pass loses the engine's upscaler (the last pass must draw the picture). Bloom needs a small API addition: passes that only write outputs, read by `[tonemap]` (WP6) |
| Built-in pack | Packs are only read from the `shaderpacks/` folder (`shader_pack_list.rs`); five example packs in `crates/horizon-shader-api/packs/` are not shipped | A way to ship one with the game (WP1) |
| Translated option names | Pack and option names are shown as the manifest writes them (`shader_ui.rs`, `o.name.clone()`) | A lookup through `lang::get` (WP1) |
| Per-pass GPU time | `horizon-ctl gpu-passes on|detail`, `bench`, `stats`, F3; `screenshot-sequence` under `HORIZON_STILL` for repeatable pictures | A small driver around them (WP0) |

Design rules that follow:

- **No `[[post]]` chain, no `blend = "linear"`, no `[motion]`, no `[reflection]`, no `[ray_tracing]`.** All of them
  either lose the engine's upscaler or redraw the world.
- **Don't read `tint`, `shade`, `ao` or `face`** in the material or vertex stage: they make the world load again and
  cost a third more terrain memory. Light from `shaded_tint`, `lightmap`, `light`, `normal`.
- **Overworld only.** Where `frame.dimension` is not the Overworld, and under water, lava, blindness and darkness,
  the pack returns vanilla's colour and `vanilla_fog`. Night uses the same code with the moon as the light.
- Follow `docs/hdr-passes.md`: no clamp to 1 before the tone curve, float targets, no NaN or infinity.

## 2. Budget on the M5

Reported on the M5 at 2560×1440: vanilla world about 5 ms at native and barely less at lower sizes (bound by
geometry, not pixels); MetalFX about 1 ms (reduced since); whole GPU frame about 8 ms native. Complementary: about
21 ms of pack passes at native, 44 fps.

So with the upscaler on, the frame before any shader is roughly 5 (world) + 1 (upscaler) + 1 to 1.5 (HUD, tone
curve, output) = **7 to 7.5 ms**. That leaves **about 2.5 ms for 100 fps (10 ms)** and **under 1 ms for 120 fps
(8.3 ms)**. An Air has no fan: keep 15% spare for heat. The honest target is therefore: Medium preset at 100 fps,
Low preset at 120 fps.

Costs below are what the pack adds over vanilla, at about 1.6 million pixels drawn. All are estimates to be replaced
by WP0's calibration.

| Feature | Kind | M5 estimate | Notes |
| --- | --- | --- | --- |
| Shadow map draw, 1536², 96 blocks | geometry | 1.0–1.5 ms | The largest and least certain item: the M5 is geometry-bound |
| Shadow lookup and sun lighting (4 rotated taps) | pixels | 0.3–0.4 ms | Noise per pixel and frame; the temporal upscaler smooths it |
| Sky and fog (analytic, no lookup tables) | pixels | 0.1–0.2 ms | |
| Water: waves, depth tint, sky reflection | pixels | 0.2–0.3 ms | Only on water pixels; plus about 0.2 ms for the engine's copy of the world behind it |
| Water: terrain reflection (8 to 12 depth steps) | pixels | 0.2–0.4 ms | Only on water pixels |
| Waving leaves and plants | geometry | under 0.1 ms | A few sines per vertex, world and shadow map |
| Tone curve and grade, at 1440p | pixels | 0.1–0.2 ms | Takes the place of Horizon's own curve |
| Bloom (quarter-size, 3 small passes) | pixels | 0.3–0.5 ms | |
| **Sum** | | **2.4–3.8 ms** | |

Presets (documented option sets; the defaults are Medium):

| Preset | What is on | M5 estimate | Aim |
| --- | --- | --- | --- |
| Low | sky, fog, tone curve, water with sky reflection, waving | about 0.8 ms | 120 fps |
| Medium | Low + shadows 1536² over 96 blocks | about 2.2–2.6 ms | 100 fps |
| High | Medium + terrain reflection + bloom, shadows 2048² over 128 blocks | about 3.5–4.5 ms | 80–90 fps |

**Cut list, in order, when Medium is over 2.5 ms:** (1) terrain reflection stays High-only; (2) bloom stays
High-only, or is dropped whole (it is the only feature that needs an engine change); (3) shadows down to 1024² over
64 blocks; (4) shadow map every other frame (WP5b, an engine addition); (5) reading `opaque_color` (refraction),
keeping depth tint only; (6) entity shadows; (7) shadows off by default (Medium becomes Low).

### Inferring the M5 from the RX 5700 XT

Nobody can run agents on the Mac, so every pass is measured here and scaled by one of two ratios:

- **Geometry ratio** `kg` = M5 world ms ÷ 5700 XT world ms, both vanilla, same spot, same render distance, native.
  Used for the shadow map draw and waving.
- **Pixel ratio** `kp` = M5 Complementary pack ms ÷ 5700 XT Complementary pack ms, same spot, native. Used for
  everything drawn per pixel.

The M5 side of both is already reported (5 ms and 21 ms). WP0 measures the 5700 XT side with `gpu-passes`. Until
then use `kg` ≈ 2.5 and `kp` ≈ 2 as guesses. Two things make it more exact at no agent cost: the place, render
distance and far-terrain setting the M5 numbers were taken at, and, once a first pack exists, one run by the user of
WP0's `perf.py` on the Mac (it writes one JSON file to send back). Acceptance for each package is stated in M5
milliseconds and checked as `measured here × ratio`, within ±30%.

## 3. Reference and measurement tool (WP0)

A new folder `tools/shader_look/`, about 400 lines of Python over `horizon-ctl`, nothing in the game:

- `spots.json`: a fixed seed, 6 places (plains, forest edge, ocean shore, desert, snowy hills, a far view over
  LOD terrain) each with a camera pose, and 5 times of day (sunrise, noon, afternoon, sunset, midnight), clear
  weather. Each place names a few rectangles: sky at the zenith, sky at the horizon, far terrain in fog, sunlit
  ground, shadowed ground, near water, far water.
- `capture.py --pack PATH|none --out DIR`: starts the game offscreen in scratch folders (CLAUDE.md's rules), opens
  the world, and for each place and time runs `/tp`, `time`, then a screenshot under `HORIZON_STILL`
  (`screenshot-sequence` for packs), at 1707×960.
- `sample.py`: the mean linear colour and luminance of each rectangle, to `colours.json`.
- `compare.py`: one HTML page per place with vanilla, the reference pack and Horizon Shaders side by side, and a
  table of colour differences per rectangle.
- `perf.py --pack ...`: at three of the places, `gpu-passes on` and `bench 10`, written as JSON with the ratios
  applied. The same script is what the user runs on the Mac.

The reference pack is the user's own copy of Complementary with their own options file, passed by path. Its
screenshots stay under `.local/shader_look/` (ignored by git); the small table of sampled colours may be committed.
Only its **output** is measured: nobody opens its source, and no constant comes from it. "Matches" is fuzzy on
purpose: the ratio of sunlit to shadowed ground within 25%, hue of sky, fog and water within a visible but small
difference (ΔE2000 under about 10), and the user's own screenshots as the final judge.

## 4. Work packages

Seven packages, one of them optional, each a few hours. Each is merged after its own acceptance checks; there are no
separate review packages. To keep parallel agents apart, WP1 creates **every file with stubs**, and each later
package owns its own files:

```
crates/horizon-shader-api/packs/horizon_look/
  horizon-shaders.toml   WP1; later packages add only their own marked block of options
  common.wgsl            WP1  shared helpers, noise, the atmosphere function (sky, fog and reflections all call it)
  look.wgsl              WP1 stub, WP5  every tunable colour and strength, nothing else
  sky.wgsl  tonemap.wgsl WP1  (WP6 adds one line to tonemap.wgsl)
  material.wgsl entity.wgsl  WP1  thin: call hl_light, hl_water, hl_fog and return
  lighting.wgsl          WP1 stub, WP2
  water.wgsl             WP1 stub, WP3
  vertex.wgsl            WP1 stub, WP4
  bloom_down.wgsl bloom_blur.wgsl   WP6
  README.md LICENSE      WP1  (third-party notices, see section 5)
```

| | Package | Depends on | Parallel with | Model |
| --- | --- | --- | --- | --- |
| WP0 | Measurement tool, baselines, ratios | none | WP1 | Gemini 4 Neon |
| WP1 | Pack skeleton, shipping it built-in, sky, fog, tone curve | none | WP0 | GPT-6.2 Sol |
| WP2 | Soft sun shadows and lighting | WP1 | WP3, WP4, WP6 | Opus |
| WP3 | Water | WP1 | WP2, WP4, WP6 | GPT-6.2 Sol (Opus if it stalls) |
| WP4 | Waving leaves and plants | WP1 | WP2, WP3, WP6 | Gemini 4 Neon |
| WP5 | Matching the reference, presets, budget, docs | WP0, WP2–WP4 | none | Opus |
| WP6 | Bloom (optional; the only engine change of size) | WP1 | WP2–WP4 | Opus |

**WP0. Measurement tool.** Files: `tools/shader_look/` only. Done when: `capture.py` gives the same picture twice
for vanilla and for the reference pack; `compare.py` makes its page; `perf.py` reports the vanilla world pass and
the reference pack's passes on the 5700 XT at 2560×1440 native, and the two ratios are written into
`tools/shader_look/README.md`.

**WP1. Skeleton, built-in, sky, fog, tone curve.** Files: the pack folder above; new
`crates/horizon-client-render/src/builtin_packs.rs`; the upstream edits 1 to 4 of section 6.

- `builtin_packs.rs` holds the pack's files (`include_bytes!`) and one function that writes them to
  `shaderpacks/horizon_look/` in the game folder when the folder is missing or carries an older version and its
  marker file is untouched (a player's edited copy is never overwritten). Called once at start; not from
  `shader_pack_list::scan`, whose tests count folders. From there on it is an ordinary pack: no other code changes.
- Sky: one analytic function of view direction and sun height (zenith and horizon colours, a warm band near a low
  sun, a glow around the sun, night), no lookup tables, vanilla's sun, moon, stars and clouds kept.
- Fog: `[frame] fog = "pack"`; fog colour is the sky function along the view ray, so far terrain fades into the sky
  it stands against; density from height and distance, never less than `vanilla_fog`.
- Tone curve: one of Bevy's tonemappers adapted to `frame.headroom`, then exposure, contrast, saturation, warmth.
- Options and names in the manifest in English, with matching keys in the game's `en_us.json`.
- Done when: `horizon-shader check` passes; the pack appears in the menu, is not picked on a fresh game folder, and
  the game is byte-identical to before while it is not picked (`tools/test_frame_identity_parity.py`); with FSR 3.1
  at Quality the log shows the upscaler running under the pack; Nether, End and underwater look like vanilla;
  added cost within the Low budget (about 0.4 ms on the M5 scale without water).

**WP2. Shadows and lighting.** Files: `lighting.wgsl`, the `[shadow]` block and its options in the manifest.
Sun colour and ambient from `look.wgsl`; sunlight × shadow added on `shaded_tint` and `lightmap` so caves and block
light stay vanilla's; 4 taps on a disc rotated by per-pixel, per-frame noise; bias that follows the map's
distortion; fade to sky-light-only shading over the last fifth of the shadow distance, so far terrain has no seam.
Entities through the same function. Options: on/off, resolution (1024, 1536, 2048), distance (64, 96, 128).
Done when: no acne or peter-panning on flat ground and walls at noon and at a low sun, no shimmer while walking,
no visible edge at the shadow distance; the shadow pass and lookup are within the Medium budget on the M5 scale.

**WP3. Water.** File: `water.wgsl`. Wave normals from two or three scrolling noise octaves (analytic or the pack's
own small noise PNG, made by the agent); Fresnel between the water's own colour and the reflected sky function;
depth tint and opacity from `opaque_depth` so shallows are clear and deep water darkens; a little refraction from
`opaque_color`; behind the `water_reflections` option, 8 to 12 steps through `opaque_depth` for terrain
reflections, falling back to the sky where a ray leaves the screen. Lava and other translucents untouched. Done
when: shore, open sea, a river in a forest and far (LOD) water all read as water with no hard line where LOD
starts; no flicker under the upscaler while turning; within the water rows of the budget.

**WP4. Waving.** Files: `vertex.wgsl`, the `[[materials]]` block. Leaves, grass, ferns, flowers, crops, vines,
lily pads: small, slow displacement (at most about 0.06 block; top vertices only for plants), stronger in rain,
off at zero sky light (indoors). The engine has no motion vectors for it, so amplitude stays small. Done when:
plants move, their shadows follow, no ghost trails under FSR at Balanced, block outlines still fit.

**WP5. Matching, presets, budget, docs.** Files: `look.wgsl`, manifest defaults, new `docs/horizon-shaders.md`,
one line in `docs/graphics.md`. Tune `look.wgsl` against WP0's page until section 3's fuzzy match holds at all six
places and five times; set the three presets; run `perf.py`, apply the cut list until Medium fits. **WP5b, only if
the shadow draw is still over budget after cuts 1 to 3:** a `[shadow]` key that redraws the map every second frame
and keeps the previous frame's `shadow_view_proj` in between (about 60 lines in `native_shadow.rs` and
`native_pack.rs`, plus the key in `manifest.rs`). Done when: the user accepts the side-by-side page, and Medium is
at or under 2.5 ms on the M5 scale.

**WP6. Bloom (optional).** Engine addition: a pack whose every `[[post]]` pass has an `output` has no chain picture,
so `PostStage::chain()` stays false and the engine's upscaler stays on; such passes read the world at its drawn
size before the resolve; `[tonemap]` may name outputs it reads (`reads = ["bloom"]`); a `[[post]]` pass takes an
`option` that leaves it out when 0. Pack side: one pass that keeps what is brighter than paper white and shrinks
to quarter size (13 taps, Bevy's downsample with its firefly guard), two blur passes, one sample added in
`tonemap.wgsl` before the curve. Done when: existing packs build from the same WGSL as before (the crate's name
tests), the upscaler still runs under the pack, the sun, lava and torches glow without flicker while turning, and
with the option at 0 the passes do not run.

## 5. Sources and licences

- Complementary Reimagined: output measured only (section 3). No code, no constants, no file read.
- Bevy (MIT or Apache-2.0): its tonemapping and bloom WGSL may be adapted. Keep whatever notices the source file
  carries for the curve chosen. Wgpu examples and learn-wgpu (MIT or Apache-2.0) the same way.
- Attribution goes in three places: a header comment in each adapted `.wgsl`, the pack's `LICENSE` and a
  "Third-party" section of its `README.md` (both are allowed in a pack and travel with it). The pack itself is
  `MIT OR Apache-2.0`.
- Nothing GPL, nothing of unknown licence, no other shader pack's source.

## 6. Upstream files touched

Everything else is a new file (the pack folder, `builtin_packs.rs`, `tools/shader_look/`, two docs).
`gfx.rs` is not touched by any package.

| # | File | Package | Size | Why it can't live outside |
| --- | --- | --- | --- | --- |
| 1 | `crates/horizon-client-render/src/lib.rs` | WP1 | 1 line | Declares the new module |
| 2 | The game's start, where the `shaderpacks` folder is first used (beside `shader_packs_dir`, `crates/horizon-client/src/game/interface/options.rs`) | WP1 | 1–3 lines | One call to install the built-in pack |
| 3 | `crates/horizon-client-render/src/shader_ui.rs` | WP1 | about 6 lines | Pack, page and option names go through `lang::get`, falling back to the manifest's text |
| 4 | `crates/horizon-client/assets/horizon/lang/en_us.json` | WP1–WP4, WP6 | about 30 keys, added | The translation-ready strings; other languages are left alone (machine text stays unreviewed) |
| 5 | `docs/graphics.md` | WP5 | 1 line | Points to the new doc |
| 6 | `crates/horizon-shader-api/src/manifest.rs`, `check.rs` | WP6 | about 80 lines, added branches | The output-only chain, `[tonemap] reads`, `[[post]] option` |
| 7 | `crates/horizon-client-render/src/gfx/native_post.rs` | WP6 | about 120 lines | `chain()` and the tonemap's extra bindings |
| 8 | `docs/api/shaders.md`, `docs/api/shaders-reference-0.2.md` | WP6 | a changelog entry; the reference is generated | The API's own rule: a test fails when the reference drifts |
| 9 | `native_shadow.rs`, `native_pack.rs`, `manifest.rs` | WP5b, only if needed | about 60 lines | Skipping the shadow draw can only happen where it is drawn |

Without WP6 and WP5b the whole feature costs upstream **about 10 lines of code in three files, plus added language
keys**. Designs rejected because of this list: a shadow pass or G-buffer of our own in the renderer; cascaded
shadow maps; the planar water mirror with new culling; a `[[post]]` chain with the pack's own temporal upscaler;
motion vectors for waving terrain; a preset switch in the settings screen (presets are documented option sets).

## 7. Risks

- **The shadow draw on the M5** may cost more than estimated, since the machine is geometry-bound. Mitigation: it
  has its own options, the cut list, and WP5b.
- **The ratios are rough**, and the M5 figures were taken at an unknown place. Mitigation: the user's one `perf.py`
  run on the Mac after WP1 or WP2, before tuning is finished.
- **The upscaler under a native pack on Metal** is known from the code, not from a run: WP1 confirms it with FSR
  on Vulkan, the Mac only through the user.
- **Noise in shadows and reflections** relies on the temporal upscaler; with anti-aliasing off it shows as grain.
  The pack reads `frame.jitter`: when it is zero it uses a fixed pattern instead.
- **No motion vectors for waving plants or water waves**: small ghosting possible at Balanced; amplitude is capped.
- **Fog mismatch** on what the engine draws itself (clouds, particles, the hand) at long range.
- **Translucent blending in gamma** (`blend = "gamma"` is needed for the upscaler) makes water over bright sand
  slightly different from a linear blend; tuned around in WP3.
- **Manifest conflicts** between parallel packages: each adds one marked block; merge in the order WP4, WP3, WP2.
- **MSAA** is not planned for; the presets assume it off with the upscaler on.

## 8. Out of scope for v1

Volumetric clouds and light shafts; PBR and LabPBR materials, normal and specular maps, parallax; rain, puddles and
wet surfaces; Nether and End looks (they stay vanilla); coloured block-light, ray tracing; ambient occlusion beyond
vanilla's; shadows on far terrain; cascaded shadows; caustics and an underwater look; auroras, custom stars or
moon; depth of field, motion blur, lens effects; frame-generation changes; a `shaders/`-format version of the pack.
