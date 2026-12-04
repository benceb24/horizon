# Horizon Shaders

An optional Horizon WGSL pack for the Overworld. Select **Horizon Shaders**
under **Options > Horizon Settings > Shader Packs**. The pack keeps vanilla's
sun, moon, stars and clouds, and uses the game's upscaler.

## Presets

The defaults are Medium. Waving Plants is off by default: on a GPU that is limited by geometry, it
costs about as much as the shadow map.

| Preset | Shadows | Resolution, distance | Waving Plants | Water terrain reflections |
| --- | --- | --- | --- | --- |
| Low | off | n/a | off | off |
| Medium | on | 1024, 64 | off | off |
| High | on | 1536, 96 | on | on |

## Third-party

No third-party code. Two published techniques are used, each named where it is used: interleaved
gradient noise (Jimenez, 2014) for the shadow taps, and the PCG hash (Jarzynski and Olano, JCGT 2020)
for the water's wave noise.

The look was tuned by measuring the output of Complementary Reimagined (screenshots only; no
code, constants or files of it were read). See `docs/horizon-shaders.md` in Horizon's repository.
