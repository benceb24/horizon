# Create player-action parity

The same scripted player input played in real Create 6.0.10 (NeoForge 1.21.1 client, single player) and in
Horizon's Create port (single player), compared probe by probe: [player.py](player.py), how to run and add
scenarios in [README.md](README.md#player-action-parity-playerpy). Screenshot pairs (Java left, Horizon right)
stay in `.local/create-player/shots/` (Minecraft's and Create's art: never committed).

## Mismatches found (run of 2026-12-03, branch t3/create-player-parity)

1. **Creative depot click duplicates the stack** (`depot_press_sheets`, steps "ingots on the depot", "taken
   back"): right-clicking a depot with 16 iron ingots in creative puts them on the depot and Create takes them
   from the hand; Horizon leaves the 16 in the hand too (after taking the sheets back: Java 14 ingots, Horizon
   30). Pressing itself matches (2 sheets after 200 ticks on both).
2. **Super glue leaves no glue entity** (`glue_piston`, "glued"): two clicks with super glue on two stacked
   planks give Create one `create:super_glue` entity (centre 3.5, 0, 2.5); Horizon has none.
3. **Extension pole faces the other way** (`glue_piston`, "glued"): a pole placed against a stone block's east
   face while looking west is `facing=west` in Create and `facing=east` in Horizon.
4. **Millstone mills faster** (`millstone_wheat`, "milled"): 4 wheat thrown onto a 16 rpm millstone, 300
   ticks later Create holds 1 flour + 2 unmilled wheat; Horizon 2 flour, no wheat left. (Create's seed output
   is a chance roll; only the flour/wheat counts are meaningful.)
5. **No `waterlogged` property** on the port's shaft, large cogwheel, depot and piston extension pole (Create
   has it on all, `false` when dry): seen in `chain_drive_line`, `speed_controller_large_cog`,
   `water_wheel_small`, `depot_press_sheets`, `glue_piston`. The comparison folds dry `waterlogged=false`
   into "absent" so it doesn't hide other differences; a waterlogged block still compares.

Matching: the bearing started, stopped and broken while turning by right-clicks (`bearing_start_stop_break`,
4/4), small and large water wheels turned by bucket-poured water, the chain drive line, the speed controller
with a large cog, and the depot + press making sheets.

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
| [`bearing_start_stop_break`](#bearing-start-stop-break) | contraptions | MATCH | 4/4 |
| [`glue_piston`](#glue-piston) | contraptions | MISMATCH | 0/2 |
| [`millstone_wheat`](#millstone-wheat) | factories | MISMATCH | 0/2 |
| [`chain_drive_line`](#chain-drive-line) | kinetics | MATCH | 1/1 |
| [`speed_controller_large_cog`](#speed-controller-large-cog) | kinetics | MATCH | 1/1 |
| [`water_wheel_large`](#water-wheel-large) | kinetics | MATCH | 1/1 |
| [`water_wheel_small`](#water-wheel-small) | kinetics | MATCH | 2/2 |
| [`depot_press_sheets`](#depot-press-sheets) | processing | MISMATCH | 2/4 |

### bearing_start_stop_break

From the high stand looking down: a creative motor on the floor, a mechanical bearing on it (facing up), oak planks on the bearing. Right-click the bearing (empty hand) to start, again to stop, again to start, then break the bearing while it turns.

**MATCH** (4/4 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| built | 35/114 | ✓ |  |
| started | 83/185 | ✓ |  |
| stopped | 165/290 | ✓ |  |
| broken while turning | 238/390 | ✓ |  |

### glue_piston

Standing east of the build looking west: an extension pole and a mechanical piston placed in a row from a stone block, two planks stacked in front of the piston, super glue clicked on the lower then the upper plank, a creative motor on the piston's top: the piston pushes both planks.

**MISMATCH** (0/2 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| glued ([shots](/home/benceb/.t3/worktrees/horizon/t3-12d1f6f8-669fa3f1f3f615b3/.local/create-player/shots/glue_piston-00-pair.png)) | 46/148 | ✗ | `blocks / 1,0,2`: create:piston_extension_pole[facing=west] → create:piston_extension_pole[facing=east]<br>`entities create:super_glue`: [["create:super_glue",1,3.5,0.0,2.5]] → [] |
| pushed ([shots](/home/benceb/.t3/worktrees/horizon/t3-12d1f6f8-669fa3f1f3f615b3/.local/create-player/shots/glue_piston-01-pair.png)) | 124/250 | ✗ | `blocks / 1,0,2`: create:piston_extension_pole[facing=west] → create:piston_extension_pole[facing=east] |

### millstone_wheat

A creative motor on the floor, a millstone on it, wheat thrown onto the millstone; after milling the flour is taken out with an empty hand.

**MISMATCH** (0/2 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| milled ([shots](/home/benceb/.t3/worktrees/horizon/t3-12d1f6f8-669fa3f1f3f615b3/.local/create-player/shots/millstone_wheat-00-pair.png)) | 341/441 | ✗ | `be 1,1,1 / contents / create:wheat_flour`: 1 → 2<br>`be 1,1,1 / contents / minecraft:wheat`: 2 → null |
| taken out ([shots](/home/benceb/.t3/worktrees/horizon/t3-12d1f6f8-669fa3f1f3f615b3/.local/create-player/shots/millstone_wheat-01-pair.png)) | 424/539 | ✗ | `be 1,1,1 / contents / minecraft:wheat`: 1 → null<br>`inventory / minecraft:wheat_seeds`: 1 → null |

### chain_drive_line

Standing on the floor east of the build looking west, three encased chain drives placed in a row east of a creative motor (placed against a stone block), then a shaft on top of the middle drive.

**MATCH** (1/1 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| running | 52/148 | ✓ |  |

### speed_controller_large_cog

A rotation speed controller placed against a stone block, a creative motor placed on its east side, a large cogwheel placed on top of the controller.

**MATCH** (1/1 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| running | 35/98 | ✓ |  |

### water_wheel_large

A large water wheel placed against the north face of a stone pillar (its middle one up, axis z), water poured against the west face of a pillar east of its rim, so it falls past the rim.

**MATCH** (1/1 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| turning | 77/120 | ✓ |  |

### water_wheel_small

A water wheel placed on the floor (facing north), a bucket of water poured against the north face of a stone ledge east of it, so the water falls past the wheel's east side; then a shaft placed on the wheel's north face.

**MATCH** (2/2 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| turning | 57/102 | ✓ |  |
| shaft on the wheel | 100/166 | ✓ |  |

### depot_press_sheets

A depot placed on the floor, 16 iron ingots right-clicked onto it, a stone pillar beside it, a press placed against the pillar two above the depot, a creative motor placed against the press. After 10 s the sheets are taken back with an empty hand.

**MISMATCH** (2/4 probes)


| probe | tick (java/horizon) | | what differs (java → horizon) |
|---|---|---|---|
| ingots on the depot ([shots](/home/benceb/.t3/worktrees/horizon/t3-12d1f6f8-669fa3f1f3f615b3/.local/create-player/shots/depot_press_sheets-00-pair.png)) | 18/56 | ✗ | `inventory / minecraft:iron_ingot`: null → 16 |
| built | 67/198 | ✓ |  |
| pressed | 273/412 | ✓ |  |
| taken back ([shots](/home/benceb/.t3/worktrees/horizon/t3-12d1f6f8-669fa3f1f3f615b3/.local/create-player/shots/depot_press_sheets-03-pair.png)) | 330/484 | ✗ | `inventory / minecraft:iron_ingot`: 14 → 30 |
<!-- /generated -->
