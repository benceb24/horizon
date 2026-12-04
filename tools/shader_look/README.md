# Shader Look Measurement Tool (WP0)

Scripts over `horizon-ctl` for repeatable offscreen captures, linear-colour sampling,
side-by-side HTML comparisons, and 2560×1440 per-pass GPU benchmarks
([docs/horizon-shader-plan.md](../../docs/horizon-shader-plan.md) §2–§3).

All four scripts use the Python standard library only (no Pillow or NumPy required), run
each game session in fresh `mktemp` scratch directories (`HORIZON_NO_AUDIO=1`, fresh
`HORIZON_HOME` / `XDG_*`), and auto-launch `Xvfb` on headless Linux when no display is set.

## Files

- `spots.json`: fixed seed (`2603001`), 6 spots (`plains`, `forest_edge`, `ocean_shore`,
  `desert`, `snowy_hills`, `far_lod`), 5 clear-weather times of day (`sunrise` 23400,
  `noon` 6000, `afternoon` 9000, `sunset` 12500, `midnight` 18000), normalized sampling
  rectangles (`sky_zenith`, `sky_horizon`, `far_fog`, `sunlit_ground`, `shadowed_ground`,
  `near_water`, `far_water`), and calibrated `kg`/`kp` ratios.
- `capture.py`: captures all spots × times at 1707×960 under `HORIZON_STILL=1`
  (`screenshot-sequence` for non-LOD spots; `screenshot` after full LOD tile/detail settle
  for `far_lod`, since `screenshot-sequence` requires `lodDistance == 0`).
- `sample.py`: decodes PNGs and computes mean linear RGB, Rec.709 luminance, and sRGB hex
  for each rectangle into `colours.json`.
- `compare.py`: builds one HTML page per spot (`<out>/<spot>.html` + `index.html`) with
  Vanilla, Reference, and Horizon Shaders side by side plus CIEDE2000 (ΔE2000) and
  sunlit/shadowed luminance ratio tables.
- `perf.py`: runs `gpu-passes on` and `bench 10` at 2560×1440 native across the 3 perf
  spots (`plains`, `forest_edge`, `ocean_shore`) and applies `kg` / `kp` to estimate M5 ms.
- `budget.py`: from a vanilla and a pack `perf.py` report at the same size, the pack's added
  GPU time split into geometry (shadow passes, `--world-geometry` for a `[vertex]` stage) and
  pixels, scaled to the M5; `--tonemap-native` for runs at an upscaler's render size. The
  presets' numbers are in [docs/horizon-shaders.md](../../docs/horizon-shaders.md).

## Usage

Build `horizon-client` and `horizon-ctl` first (or pass `--bin-dir`):

```sh
cargo build --profile fast -p horizon-game -p horizon-client-lib --bin horizon-client --bin horizon-ctl
```

Capture vanilla and a reference pack (screenshots stay under `.local/shader_look/`, git-ignored):

```sh
python3 tools/shader_look/capture.py --pack none --out .local/shader_look/vanilla
python3 tools/shader_look/capture.py --pack /path/to/ComplementaryReimagined.zip --out .local/shader_look/reference
# Optional: pass --options /path/to/ComplementaryReimagined.zip.txt (auto-detected if beside the zip)
# Optional: capture Horizon Shaders once WP1 exists:
# python3 tools/shader_look/capture.py --pack horizon:horizon_look --out .local/shader_look/horizon
```

Sample rectangles and build the comparison pages:

```sh
python3 tools/shader_look/sample.py --dir .local/shader_look/vanilla
python3 tools/shader_look/sample.py --dir .local/shader_look/reference
python3 tools/shader_look/compare.py \
  --vanilla .local/shader_look/vanilla \
  --reference .local/shader_look/reference \
  --out .local/shader_look/compare
# Add --horizon .local/shader_look/horizon once Horizon Shaders is captured.
```

Run the 2560×1440 native GPU pass benchmark (also works directly on macOS / Apple Silicon):

```sh
python3 tools/shader_look/perf.py --pack none --out .local/shader_look/perf_vanilla.json
python3 tools/shader_look/perf.py --pack /path/to/ComplementaryReimagined.zip --out .local/shader_look/perf_reference.json
```

## RX 5700 XT Baseline and M5 Ratios

Measured on **AMD Radeon RX 5700 XT (RADV NAVI10)**, Mesa 25.0.7 Vulkan, offscreen
**2560×1440 native**, `render_distance = 12`, `lodDistance = 0`, `taa = false`, `hdr = false`,
`bench 10` at noon (`tick 6000`), uncontended GPU:

### Vanilla (`--pack none`)

| Spot | `World` (ms) | `World after culling` (ms) | `Occlusion test` (ms) |
| --- | ---: | ---: | ---: |
| `plains` | 0.341 | 0.067 | 0.051 |
| `forest_edge` | 0.592 | 0.074 | 0.056 |
| `ocean_shore` | 1.831 | 0.291 | 0.557 |
| **Mean** | **0.921** | **0.144** | **0.222** |

*(A second run gave a `World` mean of 0.931 ms — within 1%.)*

### Reference Pack (`ComplementaryReimagined_r5.10.1.zip`, default options)

| Spot | `shader_passes` total (ms) | `gbuffers_terrain` (ms) | `shadow` (ms) | `deferred1` (ms) | `composite1` (ms) | `gbuffers_water` (ms) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `plains` | 8.062 | 2.298 | 1.153 | 1.045 | 1.010 | 0.032 |
| `forest_edge` | 9.529 | 3.579 | 1.009 | 1.068 | 0.977 | 0.057 |
| `ocean_shore` | 12.658 | 2.980 | 1.815 | 1.291 | 1.220 | 1.488 |
| **Mean** | **10.083** | **2.952** | **1.326** | **1.135** | **1.069** | **0.526** |

Other mean passes: `gbuffers_skybasic` 0.708 ms, `composite6` 0.632 ms, `composite` 0.510 ms,
`composite7` 0.389 ms, `composite5` 0.205 ms, `shadow (translucent)` 0.191 ms, `final` 0.106 ms,
`world` 0.102 ms, `composite4` 0.095 ms, `mipmaps` 0.110 ms combined.

### Derived M5 / RX 5700 XT Scaling Ratios

Using the reported Apple M5 MacBook Air 2560×1440 native numbers from
[docs/horizon-shader-plan.md](../../docs/horizon-shader-plan.md) §2 (`5.0 ms` vanilla world,
`21.0 ms` Complementary pack passes):

- **Geometry ratio `kg`** = `5.0 ms / 0.921 ms` = **`5.43`** (for shadow map draw and vertex waving)
- **Pixel ratio `kp`** = `21.0 ms / 10.083 ms` = **`2.08`** (for per-pixel passes)

Notes:
- `kp = 2.08` closely matches the plan's initial estimate (`~2.0`).
- `kg = 5.43` is higher than the plan's initial guess (`~2.5`) because the M5 vanilla world
  number (`5 ms`) was measured at an unknown spot/render distance while the RX 5700 XT runs
  `RD = 12` at `0.921 ms` (`1.065 ms` including `World after culling`, which would give `4.69`).
  Running `perf.py` once on the M5 Mac against the same `spots.json` will replace these with
  exact same-scene ratios.

## Repeatability Notes

- All non-LOD spots (`plains`, `forest_edge`, `ocean_shore`, `desert`, `snowy_hills`) use
  `screenshot-sequence` under `HORIZON_STILL=1` and verified **pixel-for-pixel identical**
  across independent runs for both vanilla and Complementary Reimagined.
- `far_lod` (`lodDistance = 32`) is pixel-identical for vanilla; under Complementary
  Reimagined `screenshot-sequence` refuses `lodDistance > 0`, so `capture.py` falls back to
  `screenshot` after full LOD tile/detail completion, repeating within ΔE2000 ≤ 0.14 across
  all sampled rectangles.
