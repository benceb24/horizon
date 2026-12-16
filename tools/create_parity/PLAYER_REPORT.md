# Create player-action parity

The same scripted player input played in real Create 6.0.10 (NeoForge 1.21.1 client, single player) and in
Horizon's Create port (single player), compared probe by probe: [player.py](player.py), how to run and add
scenarios in [README.md](README.md#player-action-parity-playerpy). Screenshot pairs (Java left, Horizon right)
stay in `.local/create-player/shots/` (Minecraft's and Create's art: never committed).

## State (Horizon side rerun 2026-12-16, branch t3/create-q2-hose-kinetics, game build g4; Java runs of 2026-12-04)

All 23 scenarios still match. The RCON oracle (`run.py`) for q2, hose, kinetics, machines, processing,
steam, fluids, fluid_controls and progression: no mismatch (one fixed on that branch: a faster motor placed
against a running line the same way takes the line over, `motor_later_same_way_faster`).

Fixed earlier on t3/fix-create-parity-bugs:

| scenario | cause | fix |
|---|---|---|
| `pump_tank`, `spout_bottles` | The pump used the generic "face away from the look" rule. | `PumpBlock`: `DirectionalKineticBlock`'s rule (sneaking faces the look), then the fluid connection nearest that facing when it lies on another axis. `gantry_shaft` got its own rule too (lines up with a gantry shaft behind it). |
| `saw_logs` | The saw was a full cube, so dropped items rested above the reach of its intake. | `SawBlock.getShape`: `CASING_12PX` (`tools/shapes.py`). |
| `harvester_piston_wheat` | `isMovementNecessary` was "not replaceable", so the piston pushed the crops in front of the harvester along with it (no harvest, no replant); disassembly placed blocks with `UPDATE_KNOWN_SHAPE`, so farmland under the harvester never turned to dirt. | The full check (brittle or `#create:movable_empty_collider` move, other blocks without collision stay); the engine places disassembled blocks with Create's flags (67). |
| `crushing_wheels_cobble` | No controller in the gap: later items fell through uncrushed while one stack was crushed, and the crosshair missed. | The wheels keep Create's invisible `crushing_wheel_controller` in the gap (full outline, 13 px collision that holds the next items back); results start just under it. The harness skips the controller as Java's read skips `air()` blocks. Left: Horizon draws the controller's outline, vanilla draws none for an `air()` block. |
| `belt_pressing` | Not a port bug: four quick drops beside the belt made a race on both sides (a waiting ingot goes in only once the last one has moved a block, merges, or is picked back up after 2 s); Java itself put 2 ingots on the belt in some runs and 4 in another. | The scenario drops from a block out of pickup reach: all 4 go on, 4 sheets on both sides. |
| `cart_wrench_pickup` | The game's crosshair was right; the harness misread it: ctl `looking-at` only reported mobs, and `player.py` preferred the block over an entity in front of it. | `looking-at` falls back to the game's own crosshair pick for other entities; `player.py` follows its `kind`. |
| `glue_piston`, `glue_remove` (glued) | The port keeps glued areas in the world's mod data (`horizon-mod-data/create/glue.txt`), not as `create:super_glue` entities. | On Horizon the harness reads the areas from that file as the entity would save itself; glue rows on both sides now carry the box (`From`/`To`), so the boxes are compared, not only positions. |

The depot click, extension pole facing and `waterlogged` fixes came from t3/fix-create-port-parity.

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
| [`cart_wrench_pickup`](#cart-wrench-pickup) | contraptions | MATCH | 3/3 |
| [`glue_piston`](#glue-piston) | contraptions | MATCH | 2/2 |
| [`glue_remove`](#glue-remove) | contraptions | MATCH | 2/2 |
| [`harvester_piston_wheat`](#harvester-piston-wheat) | contraptions | MATCH | 2/2 |
| [`arm_depots`](#arm-depots) | factories | MATCH | 2/2 |
| [`belt_pressing`](#belt-pressing) | factories | MATCH | 3/3 |
| [`cobble_drill`](#cobble-drill) | factories | MATCH | 2/2 |
| [`crushing_wheels_cobble`](#crushing-wheels-cobble) | factories | MATCH | 2/2 |
| [`deployer_casing`](#deployer-casing) | factories | MATCH | 2/2 |
| [`fan_washing`](#fan-washing) | factories | MATCH | 3/3 |
| [`millstone_wheat`](#millstone-wheat) | factories | MATCH | 2/2 |
| [`mixing_brass`](#mixing-brass) | factories | MATCH | 2/2 |
| [`saw_logs`](#saw-logs) | factories | MATCH | 3/3 |
| [`pump_tank`](#pump-tank) | fluids | MATCH | 2/2 |
| [`spout_bottles`](#spout-bottles) | fluids | MATCH | 2/2 |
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
| built | 37/56 | ✓ |  |
| started | 80/105 | ✓ |  |
| stopped | 160/187 | ✓ |  |
| broken while turning | 230/262 | ✓ |  |

### cart_drill

Rails on the floor (west to east), a cart assembler clicked onto the middle rail while looking east, oak planks on the assembler, a mechanical drill on the planks' east face (placed looking west, so it faces east), super glue clicked on the planks then the drill, a redstone block beside the assembler and a minecart put on it: the cart contraption assembles. The player walks east into it and pushes it along the rails into a stone block at drill height.

**MATCH** (2/2 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| assembled | 138/210 | ✓ |  |
| pushed and drilled | 286/360 | ✓ |  |

### cart_wrench_pickup

The cart contraption of `cart_drill` built the same way, then picked up from the assembler by sneak-right-clicking the minecart with a wrench, and the contraption item placed back on a rail further east.

**MATCH** (3/3 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| assembled | 138/245 | ✓ |  |
| picked up | 161/282 | ✓ |  |
| placed back | 200/331 | ✓ |  |

### glue_piston

Standing east of the build looking west: an extension pole and a mechanical piston placed in a row from a stone block, two planks stacked in front of the piston, super glue clicked on the lower then the upper plank, a creative motor on the piston's south face (its shaft runs north-south; on the north face it turns the retracting way): the piston pushes both planks.

**MATCH** (2/2 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| glued | 43/70 | ✓ |  |
| pushed | 121/156 | ✓ |  |

### glue_remove

Standing on the floor north of the build: two oak planks stacked, super glue clicked on the lower then the upper plank (one glue area), then the glue removed by left-clicking the glued planks with super glue in hand.

**MATCH** (2/2 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| glued | 32/58 | ✓ |  |
| glue removed | 47/80 | ✓ |  |

### harvester_piston_wheat

A wheat farm harvested by a moving contraption: two extension poles and a mechanical piston placed in a row from a stone block (looking west, so the piston faces east), oak planks on the piston's front, a mechanical harvester on the planks' south face (facing south), three grown wheat on farmland in the harvester's path; a creative motor on the piston's south face (its shaft runs north-south; on the north face it turns the retracting way) pushes the planks and harvester two blocks east.

**MATCH** (2/2 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| built | 47/90 | ✓ |  |
| harvested | 170/230 | ✓ |  |

### arm_depots

A creative motor on the floor (facing up) with a cogwheel on it, a stone block beside it; two depots on the floor either side; a mechanical arm in hand clicks the west depot (input) and the east depot twice (output), then is placed on the stone, meshing with the cogwheel; iron ingots right-clicked onto the input depot.

**MATCH** (2/2 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| built | 65/121 | ✓ |  |
| moved | 378/443 | ✓ |  |

### belt_pressing

Standing on the floor north of the build: two shafts placed against the north faces of stone blocks (axis z), a belt connector clicked on one shaft then the other (a belt four long, west to east), a creative motor on the east pulley's north face (the belt runs west), a press placed against a stone pillar's north face two above the belt's second segment with its own motor; standing on a block east of the belt's end, two up, the player drops 4 iron ingots onto it: they go on one at a time (a waiting ingot goes in once the last one has moved a block on), ride under the press one by one and fall off the west end as 4 sheets. (Dropped from the floor beside the belt, the waiting ingots were picked back up after 2 s or merged first: a race on both sides, Java itself put 2 or 4 of them on the belt.)

**MATCH** (3/3 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| belt | 26/52 | ✓ |  |
| built | 53/99 | ✓ |  |
| pressed | 806/876 | ✓ |  |

### cobble_drill

A cobblestone generator: a stone trench on the floor with a hole at one end, lava poured at the other end and water beside the hole; a creative motor placed against the ledge's south face (facing south) and a mechanical drill against the motor, facing the cell where lava and water make cobblestone.

**MATCH** (2/2 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| placed | 16/32 | ✓ |  |
| drilling | 332/369 | ✓ |  |

### crushing_wheels_cobble

Two crushing wheels with a one-block gap (axis north-south: the west one placed against a stone block's south face, the east one against a stone block's north face), each with a creative motor on its free face, so they turn against each other, inwards; a hole under the gap; cobblestone dropped into the gap from the edge of a stone block above it comes out as gravel.

**MATCH** (2/2 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| built | 48/83 | ✓ |  |
| crushed | 671/724 | ✓ |  |

### deployer_casing

Standing on the floor beside the build: a depot on the floor, a deployer placed looking up against a stone pillar's west face two above it (so it faces down, its shaft north-south), a creative motor on the deployer's north face, andesite alloy right-clicked into the deployer's front (bottom), a stripped oak log right-clicked onto the depot: the deployer makes andesite casing.

**MATCH** (2/2 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| placed | 25/49 | ✓ |  |
| deployed | 241/286 | ✓ |  |

### fan_washing

Standing on the floor east of the build looking west: a creative motor placed against a stone block, an encased fan placed against the motor (blowing east), a depot placed two blocks east of the fan, a bucket of water poured against the fan's front between two stone blocks; crushed raw iron right-clicked onto the depot, washed, taken back, then gravel on the depot.

**MATCH** (3/3 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| placed | 34/64 | ✓ |  |
| washed | 342/385 | ✓ |  |
| gravel washed | 824/878 | ✓ |  |

### millstone_wheat

A creative motor on the floor, a millstone on it; the player stands on the millstone and drops wheat onto it; after milling the flour is taken out with an empty hand.

**MATCH** (2/2 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| milled | 352/393 | ✓ |  |
| taken out | 426/470 | ✓ |  |

### mixing_brass

A blaze burner on the floor, a basin on it, the burner fed with coal (kindled); the player stands in the basin and drops copper and zinc ingots into it. Then a creative motor on the floor with two shafts and a large cogwheel stacked on it, and a mechanical mixer placed against a stone pillar two above the basin, diagonal to the large cogwheel (geared up to 32 rpm: 16 is too slow for mixing): the heated mix makes brass.

**MATCH** (2/2 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| filled | 113/192 | ✓ |  |
| mixed | 431/522 | ✓ |  |

### saw_logs

From the high stand looking down: a mechanical saw placed on the floor (facing up), a creative motor placed against the saw's shaft end, oak logs thrown onto the saw from the ledge.

**MATCH** (3/3 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| saw placed | 13/25 | ✓ |  |
| placed | 26/53 | ✓ |  |
| sawn | 439/485 | ✓ |  |

### pump_tank

Standing on the floor north of the build: a mechanical pump placed sneaking while looking east (so it pumps east), a fluid tank either side of it, a cogwheel on the pump's north face (the pump is driven through its cog) and a creative motor on the cogwheel's east face; the west tank filled with a water bucket: the pump moves the water into the east tank.

**MATCH** (2/2 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| built | 52/98 | ✓ |  |
| pumped | 265/327 | ✓ |  |

### spout_bottles

A depot on the floor; from a stone platform above, a spout placed against a stone pillar two above the depot, a mechanical pump placed sneaking on the spout's top while looking down (pumping down), a creative motor on a stone block beside the spout with a cogwheel on it meshing with the pump, a fluid tank on the pump; the tank filled with a water bucket, glass bottles right-clicked onto the depot: the spout fills them.

**MATCH** (2/2 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| built | 59/112 | ✓ |  |
| filled | 291/369 | ✓ |  |

### chain_drive_line

Standing on the floor east of the build looking west, three encased chain drives placed in a row east of a creative motor (placed against a stone block), then a shaft on top of the middle drive.

**MATCH** (1/1 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| running | 49/88 | ✓ |  |

### speed_controller_large_cog

A rotation speed controller placed against a stone block, a creative motor placed on its east side, a large cogwheel placed on top of the controller.

**MATCH** (1/1 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| running | 36/60 | ✓ |  |

### water_wheel_large

A large water wheel placed against the north face of a stone pillar (its middle one up, axis z), water poured against the west face of a pillar east of its rim, so it falls past the rim.

**MATCH** (1/1 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| turning | 77/93 | ✓ |  |

### water_wheel_small

A water wheel placed on the floor (facing north), a bucket of water poured against the north face of a stone ledge east of it, so the water falls past the wheel's east side; then a shaft placed on the wheel's north face.

**MATCH** (2/2 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| turning | 56/74 | ✓ |  |
| shaft on the wheel | 99/123 | ✓ |  |

### waterlogged_shaft

Standing on the floor: a shaft placed on the floor and a bucket of water poured onto it (it takes the water in, which flows out over the floor), a second shaft placed into a water source in a hole in the floor, then the first shaft's water taken back with an empty bucket.

**MATCH** (2/2 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| wet | 59/89 | ✓ |  |
| drained | 152/191 | ✓ |  |

### depot_press_sheets

A depot placed on the floor, 16 iron ingots right-clicked onto it, a stone pillar beside it, a press placed against the pillar two above the depot, a creative motor placed against the press. After 10 s the sheets are taken back with an empty hand.

**MATCH** (4/4 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| ingots on the depot | 16/30 | ✓ |  |
| built | 61/105 | ✓ |  |
| pressed | 266/311 | ✓ |  |
| taken back | 320/370 | ✓ |  |
<!-- /generated -->
