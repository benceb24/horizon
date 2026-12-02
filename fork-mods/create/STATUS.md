# Create port: status

Branch `t3/create-wasm-port`. Each slice ends built, loaded in the game and committed.

## Slice 1: content (done)

- 641 of Create's 643 blocks declared (`chocolate` and `honey` are fluids: later), 92 items, two
  creative tabs (`create:base`, `create:palettes`). Templates: stairs, slabs, walls, panes, bars,
  doors, trapdoors, ladders, scaffolding and pillars use the matching vanilla block; the rest use a
  material template (andesite, iron, gold, spruce planks, glass, wool...) with Create's extra state
  properties declared.
- Create's recipes load: vanilla crafting/smelting/stonecutting recipes craft; Create's 16 recipe
  types are registered as mod-read types (`src/recipes.rs`) for the machines to match.
- Loot tables, tags, lang, sounds: carried.
- Checked in the game (offscreen, `--offscreen` under Xvfb): the mod loads, blocks place with
  their textures and models.

Known gaps of slice 1:

- No placement rules yet: a block with a declared `facing`/`axis` is placed in its default state.
- Connected textures (casings, windows) are Create code: windows and casings show their base
  texture.
- Copper shingles and tiles don't weather; doors don't slide (they open like oak doors).
- Parts Create draws with block entity renderers (cogwheels, shafts, press head, mixer whisk, fan
  propeller, water wheel, crank handle) are invisible until slice 2/3.
