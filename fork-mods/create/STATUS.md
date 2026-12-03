# Create port: status

Branches: `t3/create-wasm-port` (slices 1 to 4 part 1), `t3/continue-create-mod-port` (this file's
current state). Each slice ends built, checked and committed.

**How it is checked.** `tools/create_parity/` (see its README and REPORT) plays the same scenes on a
NeoForge server with Create 6.0.10 and on a Horizon server with this port, over RCON, and diffs block
states, block entity data and items; its visual pass puts a Java client and a Horizon client side by
side. Latest functional run: 96 of 97 compared scenarios match (`mixing_timing` is within one 4-tick
sample). Player actions (wrench, crank, placement, sneaking) were checked in an offscreen game through
`horizon-ctl` (hold `shift` with `key shift down`: `interact --sneak` clicks before the server hears the
sneak).

**Engine/API changes in this fork:** a wasm guest's `host.tags()` reaches the tags service from any hook
(it trapped with `Missing("tags")` outside loot hooks; `crates/horizon-mod-api-gen`, host side only).
Everything else is built on the existing API.

## Content

- 641 of Create's 643 blocks declared (`chocolate` and `honey` are fluids: not yet), 92 items, two
  creative tabs. Templates by state properties and material; state properties Create sets in code
  (`water_wheel_structure` and `crushing_wheel_controller` facing, the blaze burner's `blaze` and
  facing) added by `tools/prepare.py`.
- Drops: blocks drop by hand except those Create marks `requiresCorrectToolForDrops` (ores, metal
  blocks, palette stones, copper, sliding doors...).
- Render shapes as Create: shafts, cogwheels, crushing wheels, cranks, the large water wheel,
  turntables and belts are drawn by their block entity only; the wheel structure is invisible; the
  full machines Create marks `noOcclusion` don't occlude (so their inner parts aren't black).
- Recipes: vanilla types craft; Create's 16 types are mod-read for the machines.

## Kinetics

- Network solved per change (`src/kinetics/network.rs`): Create's speed modifiers, stress and
  capacity, overstress, max speed 256. Matches Create tick for tick in the harness (speeds,
  directions, ratios, gearboxes, encased parts, stress/capacity, overstress threshold).
- Conflicts as Create resolves them by order: a creative motor placed against a running line follows
  it and adds its capacity (`Driven`, `CreativeMotorBlockEntity.initialize`); a crank or wheel that
  turns against its network breaks; overspeed and unclosed gear loops break the block the rotation
  comes from.
- Generators: hand crank (any item or empty hand, backwards while sneaking, exhaustion), water
  wheels (small and large; the large one's 3x3 structure is placed, kept and broken with it, its rim
  per `LARGE_OFFSETS`, bubble columns count), creative motor (`ScrollValue`, int or float).
- Clutch and gearshift follow redstone.
- Rendering (`src/render.rs`): as Create's renderers: rotation offset 22.5/11.25, `rpm * 0.3`
  degrees per tick about the positive axis, gearbox and split-shaft halves about their own face's axis
  signed from the source side (`SourceFace`), encased cogs with their cog, water wheels in spruce,
  crank shaft and handle, fan propeller at 5x speed (80 to 1280).
- Placement (`src/placement.rs`): Create's `getStateForPlacement` per block (pillars, cogwheels,
  encased cogs, directional, motor, crank, press, fan, large wheel with its room check, burner).
- Wrench: turns blocks; sneaking picks Create blocks (and `create:wrench_pickup`) into the inventory.

## Processing

- Depot (takes items landing on it), press (depot, belt, basin, world), millstone (takes items as they
  land, still or not), basin (takes items as they land), mixer (30 rpm minimum, recipe duration,
  continues at the bottom), blaze burner (Create's fuel, `blaze` state, renders the blaze), compacting.
- Crushing wheels: a downward pair turning against each other crushes what falls into the gap
  (`crushing` then `milling`), Create's timing; living entities take 4 damage. Sideways/upward
  crushers aren't ported (only the downward controller).
- Encased fan: the current on its facing side, catalysts (water, fire/campfires, lava, soul fire,
  burner heat), bulk processing with Create's timing, blasting burns what can't be smelted, entities
  pushed and pulled every tick.

## Logistics

- Horizontal belts: connector, items carried as item entities, pressing on belts, depot hand-over,
  eject at the end, the whole belt removed when one part breaks (shafts back at the pulleys).
- Chutes, straight down (`logistics/chute.rs`): gravity speed, take up to 16 from an inventory above
  or an item falling in, pass to the inventory or empty chute below or drop out; item drawn falling.
- Funnels on inventories (`logistics/funnel.rs`): extracting (1 item per 8 ticks, dropped in front,
  blocked while one lies there) or collecting (items entering the front); redstone pauses them; the
  wrench switches the mode. Checked in the game (chest, chutes, chest; funnel on a chest's side and
  top; redstone).
- Inventories are reached through the item capability (`logistics/inventory.rs`).

## Not done yet (next)

- Logistics: vertical/sloped belts, belt casings and tunnels, diagonal and fan-driven chutes, smart
  chutes, belt funnels, filters, mechanical arm, deployer, item vaults.
- Fluids: chocolate/honey, tanks, pipes, pumps, spouts, item drains, basin fluids.
- Processing: saws; mixers running shapeless crafting; basin side outputs.
- Power: steam engine; valve handles turn like cranks (not by a set angle).
- Polish: connected textures for casings and windows (Horizon reads OptiFine CTM; Create's sheets
  would need converting at prepare time), items lying flat on belts (they are item entities here),
  belt texture scrolling, machine particles, goggles overlay, copper weathering, striated stone layers.
- Contraptions: the engine's moving structures landed on `t3/moving-structures`; bearings,
  pistons, gantries, rope pulleys and cart assemblers are to be built on it.
