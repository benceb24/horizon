# Create player-action parity

The same scripted player input played in real Create 6.0.10 (NeoForge 1.21.1 client, single player) and in
Horizon's Create port (single player), compared probe by probe: [player.py](player.py), how to run and add
scenarios in [README.md](README.md#player-action-parity-playerpy). Screenshot pairs (Java left, Horizon right)
stay in `.local/create-player/shots/` (Minecraft's and Create's art: never committed).

## Mismatches found (run of 2026-12-03, branch t3/expand-create-player-parity)

Every scenario checked on the Java side first (screenshots and probes show the machine doing its
job in real Create). Of 23 (with `waterlogged_shaft`), 14 match and 9 differ (run of t3/fix-create-port-parity). Screenshot pairs (Java left, Horizon right) are in
`.local/create-player/shots/`; the step and tick columns are in the tables below.

| # | scenario | step | what differs (Java → Horizon) | shots |
|---|---|---|---|---|
| 1 | `pump_tank` | built, pumped | A mechanical pump placed **while sneaking** faces the look direction in Create (`facing=east`); Horizon faces it the other way (`west`), so the water stays in the west tank instead of moving east. | `pump_tank-01-pair.png` |
| 2 | `spout_bottles` | built, filled | The same sneak placement: the pump on the spout faces `down` in Create, `up` in Horizon. Create pumps the tank's 1000 mB into the spout and fills both glass bottles on the depot (2 water bottles); Horizon leaves the water in the tank and the bottles empty. | `spout_bottles-01-pair.png` |
| 3 | `saw_logs` | sawn | Oak logs dropped onto a turning (16 rpm) upward-facing saw: Create strips all 4 and throws them off; Horizon's saw leaves the 4 logs lying on it. | `saw_logs-02-pair.png` |
| 4 | `harvester_piston_wheat` | harvested | A harvester pushed by a piston through grown wheat: Create harvests the first wheat, drops wheat and seeds and replants it (`age=0`); Horizon removes it with no drops and no replanting. Where the harvester stops on the second wheat, Create's farmland turns to dirt; Horizon's stays farmland. | `harvester_piston_wheat-01-pair.png` |
| 5 | `crushing_wheels_cobble` | crushed | 4 cobblestone dropped into a crushing wheel pair: Create gives 4 gravel; Horizon 2 gravel, and 2 cobblestone come back out uncrushed. The crosshair also differs: aimed at the gap, Create's controller takes the hit (`1 0 2 up`), Horizon's has no outline (`miss`). | `crushing_wheels_cobble-02-pair.png` |
| 6 | `glue_remove` | glued, glue removed | Horizon draws the glue box but has no `create:super_glue` entity. Left-clicking the glued planks with super glue in hand removes the glue in Create (planks stay); in Horizon it breaks the lower plank and the glue box stays. | `glue_remove-01-pair.png` |
| 7 | `glue_piston` | glued | No `create:super_glue` entity (as 6). The port keeps glued areas in the world's mod data, not as entities, so this probe can't see them on Horizon; the push itself matches. (The extension pole's facing, wrong here before, is fixed on t3/fix-create-port-parity.) | `glue_piston-00-pair.png` |
| 8 | `belt_pressing` | pressed | 4 iron ingots dropped onto a belt under a press: Create ends with 2 iron sheets off the belt's end; Horizon has 3 by the end of the window (2 off the end, 1 on the belt), and is still pressing an ingot at the first sample: more sheets from the same drop. | `belt_pressing-02-pair.png` |
| 10 | `cart_wrench_pickup` | crosshair | Sneaking with a wrench, aimed at the cart on its assembler: Create's crosshair is on the minecart, Horizon's on the assembler's west face. The pickup and placing back still match. | — |

Matching: bearing start/stop/break, cart contraption with a glued drill pushed by the player into stone
(drills it), wrench pickup and place-back of the cart, brass mixing (heated basin, 4 brass), mechanical arm
between depots, deployer making andesite casing, fan washing (crushed iron to nuggets, gravel washed),
millstone, cobblestone generator with a drill, small and large water wheels, chain drives, speed controller,
and, since t3/fix-create-port-parity, the creative depot click (`depot_press_sheets`, 4/4) and waterlogging
(`waterlogged_shaft`: bucket in, flow, bucket out, placing into a source). The comparison is strict about
`waterlogged` again, now that the port's shaft, cogwheels, depot, pole and other Create blocks with it in
code have the property.

The first pass's "millstone mills faster" no longer reproduces: its wheat was thrown from the ledge and only
part of it landed on Java's millstone. The player now stands on the millstone and drops it, and both sides
leave 2 wheat at the same point.

Timing note: Horizon's control socket costs game time per action, so the same script reaches a probe at a
later tick on Horizon (the tick columns below); waits are relative to the previous step, so this only
matters for probes taken right after a burst of clicks.

<!-- generated: player.py compare -->

| scenario | feature | verdict | probes matching |
|---|---|---|---:|
| [`bearing_start_stop_break`](#bearing-start-stop-break) | contraptions | MATCH | 4/4 |
| [`cart_drill`](#cart-drill) | contraptions | MATCH | 2/2 |
| [`cart_wrench_pickup`](#cart-wrench-pickup) | contraptions | MISMATCH | 3/4 |
| [`glue_piston`](#glue-piston) | contraptions | MISMATCH | 1/2 |
| [`glue_remove`](#glue-remove) | contraptions | MISMATCH | 1/2 |
| [`harvester_piston_wheat`](#harvester-piston-wheat) | contraptions | MISMATCH | 1/2 |
| [`arm_depots`](#arm-depots) | factories | MATCH | 2/2 |
| [`belt_pressing`](#belt-pressing) | factories | MISMATCH | 2/3 |
| [`cobble_drill`](#cobble-drill) | factories | MATCH | 2/2 |
| [`crushing_wheels_cobble`](#crushing-wheels-cobble) | factories | MISMATCH | 1/3 |
| [`deployer_casing`](#deployer-casing) | factories | MATCH | 2/2 |
| [`fan_washing`](#fan-washing) | factories | MATCH | 3/3 |
| [`millstone_wheat`](#millstone-wheat) | factories | MATCH | 2/2 |
| [`mixing_brass`](#mixing-brass) | factories | MATCH | 2/2 |
| [`saw_logs`](#saw-logs) | factories | MISMATCH | 2/3 |
| [`pump_tank`](#pump-tank) | fluids | MISMATCH | 0/2 |
| [`spout_bottles`](#spout-bottles) | fluids | MISMATCH | 0/2 |
| [`chain_drive_line`](#chain-drive-line) | kinetics | MATCH | 1/1 |
| [`speed_controller_large_cog`](#speed-controller-large-cog) | kinetics | MATCH | 1/1 |
| [`water_wheel_large`](#water-wheel-large) | kinetics | MATCH | 1/1 |
| [`water_wheel_small`](#water-wheel-small) | kinetics | MATCH | 2/2 |
| [`waterlogged_shaft`](#waterlogged-shaft) | kinetics | MATCH | 2/2 |
| [`depot_press_sheets`](#depot-press-sheets) | processing | MATCH | 4/4 |

### bearing_start_stop_break

From the high stand looking down: a creative motor on the floor, a mechanical bearing on it (facing up), oak planks on the bearing. Right-click the bearing (empty hand) to start, again to stop, again to start, then break the bearing while it turns.

**MATCH** (4/4 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| built | 48/63 | ✓ |  |
| started | 101/116 | ✓ |  |
| stopped | 183/201 | ✓ |  |
| broken while turning | 256/280 | ✓ |  |

### cart_drill

Rails on the floor (west to east), a cart assembler clicked onto the middle rail while looking east, oak planks on the assembler, a mechanical drill on the planks' east face (placed looking west, so it faces east), super glue clicked on the planks then the drill, a redstone block beside the assembler and a minecart put on it: the cart contraption assembles. The player walks east into it and pushes it along the rails into a stone block at drill height.

**MATCH** (2/2 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| assembled | 138/234 | ✓ |  |
| pushed and drilled | 287/391 | ✓ |  |

### cart_wrench_pickup

The cart contraption of `cart_drill` built the same way, then picked up from the assembler by sneak-right-clicking the minecart with a wrench, and the contraption item placed back on a rail further east.

**MISMATCH** (3/4 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| crosshair (what each click rested on) | -/- | ✗ | `aim [0, 0, 2, 'west', -0.2, 0]`: entity minecraft:minecart → 0 0 2 west |
| assembled | 137/249 | ✓ |  |
| picked up | 160/288 | ✓ |  |
| placed back | 198/338 | ✓ |  |

### glue_piston

Standing east of the build looking west: an extension pole and a mechanical piston placed in a row from a stone block, two planks stacked in front of the piston, super glue clicked on the lower then the upper plank, a creative motor on the piston's south face (its shaft runs north-south; on the north face it turns the retracting way): the piston pushes both planks.

**MISMATCH** (1/2 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| glued ([shots](/tmp/claude-1000/-home-benceb--t3-worktrees-horizon-t3-272a6cc2-25d25d5f789b2d1b/759da064-c495-48d4-a092-ef63139d839c/scratchpad/cp.N4a1/shots/glue_piston-00-pair.png)) | 46/78 | ✗ | `entities create:super_glue`: [["create:super_glue",1,3.5,0.0,2.5]] → [] |
| pushed | 125/167 | ✓ |  |

### glue_remove

Standing on the floor north of the build: two oak planks stacked, super glue clicked on the lower then the upper plank (one glue area), then the glue removed by left-clicking the glued planks with super glue in hand.

**MISMATCH** (1/2 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| glued ([shots](/tmp/claude-1000/-home-benceb--t3-worktrees-horizon-t3-272a6cc2-25d25d5f789b2d1b/759da064-c495-48d4-a092-ef63139d839c/scratchpad/cp.N4a1/shots/glue_remove-00-pair.png)) | 32/60 | ✗ | `entities create:super_glue`: [["create:super_glue",1,1.5,0.0,2.5]] → [] |
| glue removed | 48/82 | ✓ |  |

### harvester_piston_wheat

A wheat farm harvested by a moving contraption: two extension poles and a mechanical piston placed in a row from a stone block (looking west, so the piston faces east), oak planks on the piston's front, a mechanical harvester on the planks' south face (facing south), three grown wheat on farmland in the harvester's path; a creative motor on the piston's south face (its shaft runs north-south; on the north face it turns the retracting way) pushes the planks and harvester two blocks east.

**MISMATCH** (1/2 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| built | 48/87 | ✓ |  |
| harvested ([shots](/tmp/claude-1000/-home-benceb--t3-worktrees-horizon-t3-272a6cc2-25d25d5f789b2d1b/759da064-c495-48d4-a092-ef63139d839c/scratchpad/cp.N4a1/shots/harvester_piston_wheat-01-pair.png)) | 172/230 | ✗ | `blocks / 5,0,3`: minecraft:wheat[age=0] → null<br>`blocks / 6,-1,3`: minecraft:dirt → minecraft:farmland[moisture=7]<br>`entities minecraft:item`: ["minecraft:wheat","minecraft:wheat_seeds"] → [] |

### arm_depots

A creative motor on the floor (facing up) with a cogwheel on it, a stone block beside it; two depots on the floor either side; a mechanical arm in hand clicks the west depot (input) and the east depot twice (output), then is placed on the stone, meshing with the cogwheel; iron ingots right-clicked onto the input depot.

**MATCH** (2/2 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| built | 71/120 | ✓ |  |
| moved | 386/442 | ✓ |  |

### belt_pressing

Standing on the floor north of the build: two shafts placed against the north faces of stone blocks (axis z), a belt connector clicked on one shaft then the other (a belt four long, west to east), a creative motor on the east pulley's north face (the belt runs west), a press placed against a stone pillar's north face two above the belt's second segment with its own motor; iron ingots dropped onto the belt's east part ride under the press and fall off the west end.

**MISMATCH** (2/3 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| belt | 31/79 | ✓ |  |
| built | 60/145 | ✓ |  |
| pressed ([shots](/tmp/claude-1000/-home-benceb--t3-worktrees-horizon-t3-272a6cc2-25d25d5f789b2d1b/759da064-c495-48d4-a092-ef63139d839c/scratchpad/cp.N4a1/shots/belt_pressing-02-pair.png)) | 385/493 | ✗ | `be -1,0,2 / contents / minecraft:iron_ingot`: null → 1 |

### cobble_drill

A cobblestone generator: a stone trench on the floor with a hole at one end, lava poured at the other end and water beside the hole; a creative motor placed against the ledge's south face (facing south) and a mechanical drill against the motor, facing the cell where lava and water make cobblestone.

**MATCH** (2/2 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| placed | 18/30 | ✓ |  |
| drilling | 335/366 | ✓ |  |

### crushing_wheels_cobble

Two crushing wheels with a one-block gap (axis north-south: the west one placed against a stone block's south face, the east one against a stone block's north face), each with a creative motor on its free face, so they turn against each other, inwards; a hole under the gap; cobblestone dropped into the gap from the edge of a stone block above it comes out as gravel.

**MISMATCH** (1/3 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| crosshair (what each click rested on) | -/- | ✗ | `aim [1.5, 1, 2.9]`: 1 0 2 up → miss |
| built | 52/86 | ✓ |  |
| crushed ([shots](/tmp/claude-1000/-home-benceb--t3-worktrees-horizon-t3-272a6cc2-25d25d5f789b2d1b/759da064-c495-48d4-a092-ef63139d839c/scratchpad/cp.N4a1/shots/crushing_wheels_cobble-02-pair.png)) | 678/730 | ✗ | `entities minecraft:item`: [["minecraft:gravel",4]] → [["minecraft:cobblestone",3],["minecraft:gravel",1]] |

### deployer_casing

Standing on the floor beside the build: a depot on the floor, a deployer placed looking up against a stone pillar's west face two above it (so it faces down, its shaft north-south), a creative motor on the deployer's north face, andesite alloy right-clicked into the deployer's front (bottom), a stripped oak log right-clicked onto the depot: the deployer makes andesite casing.

**MATCH** (2/2 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| placed | 27/46 | ✓ |  |
| deployed | 244/284 | ✓ |  |

### fan_washing

Standing on the floor east of the build looking west: a creative motor placed against a stone block, an encased fan placed against the motor (blowing east), a depot placed two blocks east of the fan, a bucket of water poured against the fan's front between two stone blocks; crushed raw iron right-clicked onto the depot, washed, taken back, then gravel on the depot.

**MATCH** (3/3 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| placed | 33/65 | ✓ |  |
| washed | 341/386 | ✓ |  |
| gravel washed | 823/879 | ✓ |  |

### millstone_wheat

A creative motor on the floor, a millstone on it; the player stands on the millstone and drops wheat onto it; after milling the flour is taken out with an empty hand.

**MATCH** (2/2 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| milled | 352/389 | ✓ |  |
| taken out | 430/466 | ✓ |  |

### mixing_brass

A blaze burner on the floor, a basin on it, the burner fed with coal (kindled); the player stands in the basin and drops copper and zinc ingots into it. Then a creative motor on the floor with two shafts and a large cogwheel stacked on it, and a mechanical mixer placed against a stone pillar two above the basin, diagonal to the large cogwheel (geared up to 32 rpm: 16 is too slow for mixing): the heated mix makes brass.

**MATCH** (2/2 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| filled | 123/188 | ✓ |  |
| mixed | 446/517 | ✓ |  |

### saw_logs

From the high stand looking down: a mechanical saw placed on the floor (facing up), a creative motor placed against the saw's shaft end, oak logs thrown onto the saw from the ledge.

**MISMATCH** (2/3 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| saw placed | 14/24 | ✓ |  |
| placed | 27/50 | ✓ |  |
| sawn ([shots](/tmp/claude-1000/-home-benceb--t3-worktrees-horizon-t3-272a6cc2-25d25d5f789b2d1b/759da064-c495-48d4-a092-ef63139d839c/scratchpad/cp.N4a1/shots/saw_logs-02-pair.png)) | 442/482 | ✗ | `entities minecraft:item`: [["minecraft:oak_log",3],["minecraft:stripped_oak_log",1]] → [["minecraft:oak_log",4]] |

### pump_tank

Standing on the floor north of the build: a mechanical pump placed sneaking while looking east (so it pumps east), a fluid tank either side of it, a cogwheel on the pump's north face (the pump is driven through its cog) and a creative motor on the cogwheel's east face; the west tank filled with a water bucket: the pump moves the water into the east tank.

**MISMATCH** (0/2 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| built | 54/94 | ✗ | `blocks / 0,0,2`: create:mechanical_pump[facing=east,waterlogged=false] → create:mechanical_pump[facing=west,waterlogged=false] |
| pumped ([shots](/tmp/claude-1000/-home-benceb--t3-worktrees-horizon-t3-272a6cc2-25d25d5f789b2d1b/759da064-c495-48d4-a092-ef63139d839c/scratchpad/cp.N4a1/shots/pump_tank-01-pair.png)) | 268/328 | ✗ | `be -1,0,2 / fluids / minecraft:water`: null → 1000<br>`be 1,0,2 / fluids / minecraft:water`: 1000 → null<br>`blocks / 0,0,2`: create:mechanical_pump[facing=east,waterlogged=false] → create:mechanical_pump[facing=west,waterlogged=false] |

### spout_bottles

A depot on the floor; from a stone platform above, a spout placed against a stone pillar two above the depot, a mechanical pump placed sneaking on the spout's top while looking down (pumping down), a creative motor on a stone block beside the spout with a cogwheel on it meshing with the pump, a fluid tank on the pump; the tank filled with a water bucket, glass bottles right-clicked onto the depot: the spout fills them.

**MISMATCH** (0/2 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| built | 61/109 | ✗ | `blocks / 1,3,2`: create:mechanical_pump[facing=down,waterlogged=false] → create:mechanical_pump[facing=up,waterlogged=false] |
| filled ([shots](/tmp/claude-1000/-home-benceb--t3-worktrees-horizon-t3-272a6cc2-25d25d5f789b2d1b/759da064-c495-48d4-a092-ef63139d839c/scratchpad/cp.N4a1/shots/spout_bottles-01-pair.png)) | 293/367 | ✗ | `be 1,0,2 / contents / minecraft:glass_bottle`: null → 2<br>`be 1,0,2 / contents / minecraft:potion`: 2 → null<br>`be 1,4,2 / fluids / minecraft:water`: null → 1000<br>`blocks / 1,3,2`: create:mechanical_pump[facing=down,waterlogged=false] → create:mechanical_pump[facing=up,waterlogged=false] |

### chain_drive_line

Standing on the floor east of the build looking west, three encased chain drives placed in a row east of a creative motor (placed against a stone block), then a shaft on top of the middle drive.

**MATCH** (1/1 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| running | 52/89 | ✓ |  |

### speed_controller_large_cog

A rotation speed controller placed against a stone block, a creative motor placed on its east side, a large cogwheel placed on top of the controller.

**MATCH** (1/1 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| running | 36/62 | ✓ |  |

### water_wheel_large

A large water wheel placed against the north face of a stone pillar (its middle one up, axis z), water poured against the west face of a pillar east of its rim, so it falls past the rim.

**MATCH** (1/1 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| turning | 78/100 | ✓ |  |

### water_wheel_small

A water wheel placed on the floor (facing north), a bucket of water poured against the north face of a stone ledge east of it, so the water falls past the wheel's east side; then a shaft placed on the wheel's north face.

**MATCH** (2/2 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| turning | 59/76 | ✓ |  |
| shaft on the wheel | 104/130 | ✓ |  |

### waterlogged_shaft

Standing on the floor: a shaft placed on the floor and a bucket of water poured onto it (it takes the water in, which flows out over the floor), a second shaft placed into a water source in a hole in the floor, then the first shaft's water taken back with an empty bucket.

**MATCH** (2/2 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| wet | 60/88 | ✓ |  |
| drained | 154/191 | ✓ |  |

### depot_press_sheets

A depot placed on the floor, 16 iron ingots right-clicked onto it, a stone pillar beside it, a press placed against the pillar two above the depot, a creative motor placed against the press. After 10 s the sheets are taken back with an empty hand.

**MATCH** (4/4 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| ingots on the depot | 16/30 | ✓ |  |
| built | 65/111 | ✓ |  |
| pressed | 271/318 | ✓ |  |
| taken back | 325/379 | ✓ |  |
<!-- /generated -->
