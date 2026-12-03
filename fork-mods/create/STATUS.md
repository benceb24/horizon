# Create port: status

Branches: `t3/create-wasm-port` (slices 1 to 4 part 1), `t3/continue-create-mod-port`,
`t3/create-mod-fluids-logistics` (this file's current state). Each slice ends built, checked and committed.

**How it is checked.** `tools/create_parity/` (see its README and REPORT) plays the same scenes on a
NeoForge server with Create 6.0.10 and on a Horizon server with this port, over RCON, and diffs block
states, block entity data and items; its visual pass puts a Java client and a Horizon client side by
side. Latest functional run: 115 of 116 compared scenarios match (`mixing_timing` is within one 4-tick
sample), the fluid, vault, crafting-in-basin, saw and belt-inventory scenarios included. Player actions (wrench, crank, placement, sneaking) were checked in an offscreen game through
`horizon-ctl` (hold `shift` with `key shift down`: `interact --sneak` clicks before the server hears the
sneak).

**Engine/API changes in this fork:** a wasm guest's `host.tags()` reaches the tags service from any hook
(it trapped with `Missing("tags")` outside loot hooks; `crates/horizon-mod-api-gen`, host side only).
`BlockEntityDrawContext::fluid_box` draws a mod's fluid with the still sprite and tint an item holding
it draws (it refused everything but water and lava; `native_fluid_render.rs`). Everything else is built
on the existing API.

## Content

- 641 of Create's 643 blocks declared, plus `chocolate` and `honey` as world fluids (`levelDecreasePerBlock`
  2, `tickRate` 25, `slopeFindDistance` 3, their own still and flowing sprites, a bucket each), `tea`,
  `potion` and `milk` as tank-only fluids (`create:milk` stands in for NeoForge's milk, in `c:milk`), 90
  items, two creative tabs. Templates by state properties and material; state properties Create sets in code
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
- Generators: hand crank (any item or empty hand, backwards while sneaking, exhaustion), valve
  handles (each use turns them 45 degrees at 32 rpm, not while driven, a 4-tick cooldown; the whole
  handle turns; the set angle isn't adjustable yet), water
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
  continues at the bottom; shapeless crafting recipes of more than one ingredient too), blaze burner
  (Create's fuel, `blaze` state, renders the blaze), compacting (crafting recipes of 4 or 9 of one
  ingredient too, `canCompress`).
- Crushing wheels: a downward pair turning against each other crushes what falls into the gap
  (`crushing` then `milling`), Create's timing; living entities take 4 damage. Sideways/upward
  crushers aren't ported (only the downward controller).
- Encased fan: the current on its facing side, catalysts (water, fire/campfires, lava, soul fire,
  burner heat), bulk processing with Create's timing, blasting burns what can't be smelted, entities
  pushed and pulled every tick.

## Fluids

- Fluid tanks (`fluids/tank.rs`): Create's `ConnectivityHandler` (columns up to 3 wide, 32 high, 8 buckets
  a block, the controller holding the fluid), `top`/`bottom` and window shapes, splitting when a part
  breaks (a block's worth back to each part; a controller removed by `/setblock` loses its fluid, as
  its data is gone before the port hears of it), creative tanks; drawn as `FluidTankRenderer`.
- Pipes, encased, glass and smart pipes, valves (axis from the state), pumps (`fluids/transport.rs`):
  Create's three layers ported as they are: pumps spread pressure over the pipes to the endpoints within
  16 (`distributePressureTo`, branches split it), flows creep across each face, `FluidNetwork` moves
  `pressure / 2` mB a tick from a source endpoint to the ones the flows reach. Open ends take source
  blocks (endless water stays), full cauldrons and beehives, and place what they push.
- Every fluid block of the port answers the game's `FLUIDS` capability (`fluids/tanks.rs`), so buckets,
  other mods' pipes and the game reach them; Create's pipes reach other blocks' handlers through it.
- Spout: fills the item on a depot two below (`create:filling`, bottles, buckets) at Create's timing.
- Item drain: items landing on it cross it, are emptied in the middle (`create:emptying`, buckets,
  potions) and leave on the far side; empty hand takes the item.
- Basin: two input and two output tanks (a bucket each, no fluid twice); mixing and compacting use and
  make fluids. Buckets fill and empty tanks, basins, spouts and drains.
- Not yet: hose pulley, valve handles opening valves by rotation, smart pipe filters, fluid reactions
  where flows meet (water and lava), boilers, rims/drains drawn on pipe ends, fluid particles.

- Mechanical saw facing up (`processing/saw.rs`): items landing on it go in one at a time, Create's
  `create:cutting` recipes (cycling when several fit) at `|rpm| / 24` speed, results thrown out the
  way the blade turns or handed to a depot, belt or drain. The wood recipes Create generates when the
  game starts (`RuntimeDataGenerator`: log to stripped log to planks, planks to stairs, slabs...,
  concrete powder washing) are generated by `tools/prepare.py` from the game's items.

## Logistics

- Horizontal belts: connector; items carried in the belt's own inventory as Create's
  `BeltInventory` (kept by the start part, a block apart, `|rpm| / 480` a tick, drawn lying on the
  belt between ticks), items landing on it go in, a press over it holds and presses one of a stack per
  cycle, fans process what passes through their current, the end hands over to a depot, drain or
  belt, waits at a solid face or ejects; the whole belt removed when one part breaks (shafts back at the
  pulleys), dropping what it carried.
- Chutes, straight down (`logistics/chute.rs`): gravity speed, take up to 16 from an inventory above
  or an item falling in, pass to the inventory or empty chute below or drop out; item drawn falling.
- Funnels on inventories (`logistics/funnel.rs`): extracting (1 item per 8 ticks, dropped in front,
  blocked while one lies there) or collecting (items entering the front); redstone pauses them; the
  wrench switches the mode. Checked in the game (chest, chutes, chest; funnel on a chest's side and
  top; redstone).
- Item vaults (`logistics/vault.rs`): Create's horizontal structures (along x or z, up to 3 wide and
  3x as long, `large` at 3 wide), 20 stacks a block, one inventory through the item capability in
  Create's slot order, split when a part is removed (also by `/setblock`), placed along a vault they
  are placed against. A full hopper placed beside a brand-new vault can hand it one item a tick before
  the structure forms (the port forms structures after the level's block entities tick).
- Inventories are reached through the item capability (`logistics/inventory.rs`).

## Not done yet (next)

- Logistics: vertical/sloped belts, belt casings and tunnels, diagonal and fan-driven chutes, smart
  chutes, belt funnels, filters, mechanical arm, deployer, item vaults.
- Processing: sideways saws breaking blocks (tree felling); the saw's blade and items drawn; basin
  side outputs; spouts over belts.
- Power: steam engine.
- Polish: connected textures for casings and windows (Horizon reads OptiFine CTM; Create's sheets
  would need converting at prepare time),
  belt texture scrolling, machine particles, goggles overlay, copper weathering, striated stone layers.
- Contraptions: the engine's moving structures landed on `t3/moving-structures`; bearings,
  pistons, gantries, rope pulleys and cart assemblers are to be built on it.
