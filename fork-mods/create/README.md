# Create for Horizon (fork port)

A port of [Create](https://github.com/Creators-of-Create/Create) (MIT code; the Create team) to
Horizon's Minecraft 26.3 as a WebAssembly mod against this checkout's mod API. Formats for the 26.x
line were checked against [Create: Adapted](https://github.com/AlexSensey/create-adapted) (MIT,
AlexSensey; it targets 26.2) and against the prepared 26.3 game data.

**Porting policy.** Upstream Horizon's `docs/modpacks.md` writes ports without reading the mod's
code. This is the user's personal fork, and the user chose to port from Create's MIT source: the
rules here (kinetic propagation, stress, recipe handling) are rewritten in Rust from Create's
classes (`RotationPropagator`, `KineticNetwork`, `KineticBlockEntity`, `BlockStressValues`...),
with Create's MIT licence and attribution kept in [LICENSE](LICENSE).

**Art.** Create's textures, models, sounds and lang are All Rights Reserved and are never
committed. `tools/prepare.py` builds `assets/` and `data/` (git-ignored) from the player's own
Create jar.

## Build

```sh
# once: the tools
cargo build -p cargo-horizon-mod -p horizon-port-pack-cli
# the art and data, from Create 6.0.10 for 1.21.1 (NeoForge), the jar Create: Adapted names:
#   https://modrinth.com/mod/create (create-1.21.1-6.0.10.jar)
python3 fork-mods/create/tools/prepare.py --jar /path/to/create-1.21.1-6.0.10.jar \
    --resources .local/horizon-client/26.3 \
    [--block-info /path/to/create-adapted/src/generated/resources/data/create/.wiki/block_info]
cd fork-mods/create && ../../target/debug/cargo-horizon-mod horizon-mod build --wasm
```

The package is `fork-mods/create/target/horizon-mod/create.hmod` (about 13 MB): copy it into the
instance's `horizon-mods/` and turn it on (`mod.create:true` in `horizon-mods.txt`, or Options >
Mods). The game beside it needs `horizon-wasm-std.wasm` (`cargo-horizon-mod horizon-mod wasm-std
<path>`, which `tools/windows_bundle.py --wasm-std` ships).

`prepare.py`:

1. runs `horizon-port-pack check` on the jar, which carries its assets and data over to 26.3
   (item definitions, recipe ingredients, loot-table conditions);
2. keeps Create's blockstates, models, textures, lang, sounds, recipes, loot tables and tags;
3. writes the port's block and item declarations (`data/create/horizon/`): vanilla templates
   chosen by state properties and material, the extra state properties Create's blocks have, shapes
   from Create's `AllShapes` (`tools/shapes.py`), hardness from Create: Adapted's block info, cut-out
   render layers Create sets in code, creative tabs;
4. adds NeoForge's `c:` convention tags Create's recipes use, with vanilla members, and leaves out
   tag entries for content the port doesn't have yet;
5. lays `content/` (the port's own files) over the result.

## Playing

What works today: Create's blocks and items with their recipes (crafting, and the machines'
pressing, milling, mixing, compacting, washing, smoking, blasting, haunting), zinc ore in new
worlds, the kinetic network with stress (shafts, cogwheels, gearboxes, clutches, gearshifts, hand
crank, water wheels, creative motor), the depot, mechanical press (on depots, belts, basins and
dropped items), millstone, basin with mechanical mixer and blaze burner heat, encased fan
processing, belts (horizontal, sloped, vertical), belt funnels, andesite tunnels, spouts, fluids,
item vaults, mechanical pistons, bearings (windmills too), rope pulleys, super glue, mechanical arms,
deployers, brass tunnels, brass funnel and smart chute filters, sideways saws felling trees, belt
casings and the wrench. Details and gaps: [STATUS.md](STATUS.md).

For the Windows install, `tools/windows_bundle.py --mods <folder with create.hmod>` puts the mod
beside the launcher, which copies `mods/*.hmod` into the selected instance's `horizon-mods/`.
