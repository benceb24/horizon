# Create port: status

Branch `t3/create-wasm-port`. Each slice ends built, loaded in the game and committed.

No engine or mod API change was needed: everything is built on the existing API (block entity
parts and ticks, update tags, kept spinning geometry, standalone model forms, containers, mod-read
recipe types, biome modifiers). Checked in the game with the release build of the same commit
(`--offscreen` under Xvfb, driven through the control socket).

Not started: slice 5 (contraptions: bearings, pistons, gantries). Moving block structures needs
engine support (a moving-structure entity that carries and draws blocks); it is the next big piece.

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
- Parts Create draws with block entity renderers for machines (press head, mixer whisk, fan
  propeller) are invisible until slice 3.

## Slice 2: kinetics (done)

- One block entity type, `create:kinetic`, for the 25 kinetic blocks (`src/kinetics/kinds.rs`):
  shafts, cogwheels, large cogwheels, encased shafts and cogwheels, gearbox, clutch, gearshift,
  hand crank, water wheels, creative motor, and the machines' stress (press, mixer, millstone,
  fan, turntable, crushing wheel; gauges).
- The network (`src/kinetics/network.rs`) is solved from scratch for the blocks a change reaches,
  once per level tick (`level_tick_post`): sources fastest first, Create's speed modifiers (axis,
  gearbox sides, clutch/gearshift, small/large cogs 1:-1, 1:-2, large-large), stress
  `sum(impact*|rpm|)` against capacity `sum(capacity*|generated rpm|)`, overstress stops the
  network, opposed sources / gear loops that don't close / over 256 rpm break the block (as Create).
  Unit tests cover them without the game (`cargo test`).
- Generators: hand crank (32 rpm, 8 su/rpm, 10 ticks per click as `inUse`), water wheels
  (Create's flow score every 60 ticks, 8 rpm / size), creative motor (16 rpm, 16384 su/rpm).
- Each block entity stores `Speed` (0 when overstressed), `Theoretical`, `Overstressed`, `Stress`,
  `Capacity`; clients get them through the update tag.
- Rendering (`src/render.rs`): shafts and cogwheels draw their own model, gearboxes and encased
  shafts shaft halves (standalone forms of `create:block/shaft_half`), the crank its handle, the
  motor its shaft; all kept geometry spinning on the client clock at `rpm * 0.3` degrees per tick
  with Create's 22.5/11.25 degree offsets.
- Placement (`src/placement.rs`): Create's rules for kinetic blocks (line up with a neighbour's
  shaft, crank on the clicked face, motor towards a shaft, gearbox axis Y, press along a shaft);
  other blocks with a declared facing or axis face away from the player.
- Checked in the game: a motor drives shafts, a meshing cog turns the other way, the gearbox
  reverses straight through and turns the corner; a crank click turns its network at -32 rpm with
  a press at exactly its capacity (256 su); parts visibly turn between two frames.

Gaps of slice 2: water wheel tested only by unit test; the large water wheel's 3x3 structure blocks
are not placed; valve handles act as cranks; sneak-cranking backwards isn't read (the click has no
sneak flag); networks over 4096 blocks are solved in part; goggles' overlay is not drawn.

## Slice 3: processing (in progress)

- Create's recipes are parsed in the mod (`src/processing/recipes.rs`: item/tag/fluid
  ingredients, chance results, `processing_time`, `heat_requirement`) from the JSON the game keeps
  for the registered types. Tag membership goes through `registry_entry_in_tag` (the `tags()`
  service isn't reachable from a wasm block entity tick: it traps with `Missing("tags")`).
- Depot: 1 held slot + 8 output slots (`block_container`, so hoppers work), right-click on top
  puts the hand's stack down / takes everything back, items drawn on top from a `Display` list
  the server keeps (refreshed on `contents_changed`).
- Mechanical press: Create's 240-tick cycle at `lerp(|rpm|/512, 1, 60)` per tick, presses one
  item of a depot's stack two blocks below (output to the depot's buffer) or a dropped stack in the
  block below; head drawn moving (`getRenderedHeadOffset` x mode reach) every frame while running.
- Millstone: 1 input + 9 outputs, Create's timer (`processing_time` counted down by
  `clamp(|rpm|/16, 1, 512)`), picks up items dropped on top every 10 ticks, empty-hand click takes
  outputs; its inner stone spins.
- Checked in the game: iron ingots on a depot become iron sheets under a motor-driven press; wheat
  in a millstone becomes wheat flour; press head and depot items drawn.
- Basin: 9 input + 9 output slots (hoppers work), items thrown in are taken every 10 ticks, a
  click puts the hand's stack in / takes the outputs, items drawn inside.
- Mechanical mixer two blocks above a basin: Create's 40-tick cycle with
  `max(log2(512/rpm)*ceil(t/100*15)+1, 1)` mixing ticks; whisk, pole and cog drawn (whisk dips and
  spins faster at the bottom). Press over a basin runs `create:compacting`.
- Blaze burner: fed by hand (coal, charcoal, logs, planks, blaze rods...: kindled, up to 10000
  ticks, topped up below 500; a blaze cake: seething); `heat_requirement` reads it.
- Checked in the game: andesite + iron nuggets -> andesite alloy; copper + zinc -> 2 brass with a
  fed burner, and nothing without one.

- Encased fan bulk processing (`src/processing/fan.rs`): Create's air current (reach
  `lerp(|rpm|/256, 3, 20)`, against the facing for negative speed, stopped by full blocks),
  catalysts (water: washing; fire/lit campfire: smoking; lava/burning burner: blasting, else
  smelting; soul fire/soul campfire: haunting), whole stacks converted after
  `150*((count-1)/16+1)+1` ticks. Checked in the game: 3 raw beef -> cooked beef past a campfire,
  2 crushed raw copper -> 18 copper nuggets in water. The fan doesn't push or pull entities yet.

Gaps of slice 3: fluids in basins (recipes with fluid ingredients or results don't run; no
spouts, item drains, tanks or pipes), mixers don't run shapeless crafting recipes, crushing wheels
are not ported, the blaze in the burner isn't drawn, outputs
aren't pushed out of a basin's side (only taken by hand or hopper).

## World generation (done)

- Zinc ore and deepslate zinc ore generate in the overworld through Create's NeoForge biome
  modifier (`neoforge:add_features`, read by the game). The feature is rewritten for 26.3 at
  prepare time (vanilla iron ore's height-split targets with Create's vein size 12, and Create's
  `create:config_filter` placement replaced by `minecraft:biome`). Checked: 253 zinc ore and 441
  deepslate zinc ore in a 48x130x48 sample of a new world. The striated stone layers (asurine,
  crimsite, ochrum, veridium...) use Create's own `create:layered_ore` feature and don't generate.

## Slice 4: logistics (in progress)

- Mechanical belts, horizontal (`src/logistics/belt.rs`): a belt connector used on two shafts at
  one height, lined up across their axis and at most 20 apart, lays `start`/`middle`/`end` belt
  parts between them; the ends are pulleys in the kinetic network and every part turns together.
  Dropped items on the belt move `|rpm|/480` blocks a tick along `getMovementFacing`, kept on the
  middle line; at the end they go onto an empty depot, or roll off. Belt parts and pulley shafts
  drawn (the belt texture doesn't scroll).
- A press two blocks above a belt stops each stack it can press in the middle of that belt block
  and presses it one item a cycle (`BeltPressingCallbacks`); the results ride on.
- Checked in the game: two shafts 5 apart become a 6-block belt turning at 16 rpm; an iron ingot
  rides it onto the depot at its end; two iron ingots stop under a press, become iron sheets one
  by one and ride on to the depot.

Gaps of slice 4: sloped and vertical belts, belts carrying entities other than items, belt
casings, items placed on belts by hand, funnels, chutes, tunnels, the mechanical arm and the
deployer.

## Tools

- Wrench (`src/wrench.rs`): a click on a Create block with a placement rule (kinetic blocks, the
  machines, the blocks with a declared facing/axis) turns it about the clicked face's axis, as
  `IWrenchable.onWrenched` (facings clockwise, axes to the third axis). Checked: a gearbox turned
  from axis y to z. Sneak-wrench pickup isn't ported (the click carries no sneak flag).
