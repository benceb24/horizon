# Create player-action parity

The same scripted player input played in real Create 6.0.10 (NeoForge 1.21.1 client, single player) and in
Horizon's Create port (single player), compared probe by probe: [player.py](player.py), how to run and add
scenarios in [README.md](README.md#player-action-parity-playerpy). Screenshot pairs (Java left, Horizon right)
stay in `.local/create-player/shots/` (Minecraft's and Create's art: never committed).

## Mismatches found (run of 2026-12-03, branch t3/create-player-parity) and what became of them

1. **Creative depot click duplicated the stack** (`depot_press_sheets`): fixed on t3/fix-create-port-parity.
   The hand's stack goes on the depot and the hand empties in creative too (`setItemInHand(hand, EMPTY)`).
2. **Super glue leaves no glue entity** (`glue_piston`, "glued"): two clicks with super glue on two stacked
   planks give Create one `create:super_glue` entity (centre 3.5, 0, 2.5); Horizon has none. Open.
3. **Extension pole faced the other way** (`glue_piston`): fixed. Create places a pole facing into the block
   it is placed against (`clickedFace.getOpposite()`). Nozzles, redstone links, display links and desk bells
   (clicked face), crates, copycat bars, elevator contacts and brackets (look direction) and valve handles
   (hand crank rule) were on the same wrong generic rule and were fixed with it. Create's pole placement
   helper (a pole clicked on a pole extends the line) is ported.
4. **Millstone lost wheat** (`millstone_wheat`): fixed. Landed items now stack onto the input slot
   (`MillstoneInventoryHandler.insertItem`), and only items with a milling recipe go in. The timing already
   matched. The scenario now throws the wheat from standing on the millstone: thrown from beside it,
   vanilla's random throw spread decided how many landed on top. Only the wheat left compares; flour and
   seeds are chance outputs.
5. **No `waterlogged` property** on the port's shaft, cogwheels, depot, pole and 31 other Create blocks
   whose Java state has it in code only: fixed (`prepare.py` `CODE_WATERLOGGED`). The engine gives a mod
   block that declares `waterlogged` on a dry template water in its wet states, makes it a
   `SimpleWaterloggedBlock` and schedules its water on shape updates. The new `waterlogged_shaft` scenario
   checks it against Create: bucket in, flow, bucket out, and placing into a source. The comparison no
   longer treats dry `waterlogged=false` as absent.

Matching: everything but the glue entity. That covers the bearing started, stopped and broken while
turning by right-clicks; small and large water wheels turned by bucket-poured water; the chain drive line;
the speed controller with a large cog; the depot + press making sheets; the millstone; and the waterlogged
shaft.

Not covered yet (`draft: true` in the scenario files, with the reason): cart contraption with a drill, belt
pressing, brass mixing, mechanical arm between depots, deployer casing, fan washing, saw, cobblestone drill,
pump into a tank. Their Java side doesn't do what the scenario means yet (reach, hidden faces, motors facing
away); each needs a layout pass against the Java run (`player.py show NAME`). Spouts, crushing wheels and the
wheat farm with harvesters have no scenario yet.

Timing note: Horizon's control socket costs game time per action, so the same script reaches a probe at a
later tick on Horizon (the tick columns below); waits are relative to the previous step, so this only
matters for probes taken right after a burst of clicks.

<!-- generated: player.py compare -->

| scenario | feature | verdict | probes matching |
|---|---|---|---:|
| [`waterlogged_shaft`](#waterlogged-shaft) | kinetics | MATCH | 2/2 |

### waterlogged_shaft

Standing on the floor: a shaft placed on the floor and a bucket of water poured onto it (it takes the water in, which flows out over the floor), a second shaft placed into a water source in a hole in the floor, then the first shaft's water taken back with an empty bucket.

**MATCH** (2/2 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| wet | 61/90 | ✓ |  |
| drained | 155/192 | ✓ |  |
<!-- /generated -->
