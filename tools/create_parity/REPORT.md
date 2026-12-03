# Create parity report

Create 6.0.10 on NeoForge 21.1.233 (Minecraft 1.21.1) against Horizon's Create port (`fork-mods/create`,
last changed in `94fa52d998`) on Horizon's dedicated server (26.3), built from branch `t3/create-parity`.
How it runs: [README.md](README.md). Raw results: `.local/create-parity/results/<scenario>.json` (both sides'
commands, raw command output and normalized values).

**Current state (re-run on `t3/create-logistics-features`): 152 of 153 compared scenarios match;
`mixing_timing` still differs by at most one 4-tick sample.**

**Arm, deployer, tunnels, filters, saws (`scenarios/arm_deployer.json`, `tunnels_filters.json`):** all 19
match, each checked to move items or blocks on both sides. Arms carry whole stacks depot to depot, from a
belt (holding the item they reach for), into a funnel on a chest, round robin over two inputs and
outputs, and stop for redstone placed beside them (Create reads redstone on neighbour changes only: an
arm set next to an existing redstone block isn't locked). Deployers place blocks, punch dirt (five
cycles: Create's fake player digs at a fifth off the ground), apply andesite alloy to stripped logs on
a depot and on a belt, and refuse what their filter doesn't name. Found on the way: Create reads a
deployer with no `Mode` as punching (the enum's first value) and counts its fake player's `Inventory`;
a sideways saw turns about its facing (`SawBlock.getRotationAxis`), not the directional rule; side
filters given to a brass tunnel by command are dropped by Create (its sides aren't known at load), so
that case isn't compared. Brass tunnels split 6 into 2+2+2 and round robin three stacks; brass funnels
extract only their filter's item, 4 exactly when set; smart chutes filter and stop when powered; saws
fell a log column and its leaves.

**Current state (re-run on `t3/create-mod-fluids-logistics`): 115 of 116 compared scenarios match;
`mixing_timing` differs by at most one 4-tick sample (the first batch can start up to 3 ticks apart; each
batch then takes Create's 47 ticks at 64 rpm). Every finding listed below was fixed except where noted;
the visual pass matches for water wheels, gearboxes, burners, the gallery, mixer, press and belts, with
connected casing textures, items lying on belts and particles still missing.**

**Saw**: one log stripped, a stack of stripped logs cut one at a time (12 planks and one log left
after 150 ticks on both), match. Create makes its wood cutting recipes at start
(`RuntimeDataGenerator`); the port generates the same ones at prepare time.

**Belts** now keep their items in their own inventory, as Create: the harness reads both sides'
`Inventory.Items[].Pos`. Every belt scenario matches, the roll-off distance at the end (finding 16)
included, and pressing on a belt hands each sheet on as Create does.

**Fluids (`scenarios/fluids.json`, the `fluids` probe sums the fluid stacks in a block entity's data):**
all 9 match. A pump pulling from an endless pool through an open pipe end fills a tank at Create's
8 mB a tick (16 rpm) and starts within a tick of Create's; one source block is taken whole; a reversed
pump empties a tank out of the open end into a water source; stacked and 2x2 tanks form Create's
structures (height, width, `top`/`bottom`, corner windows); a spout fills a glass bottle (250 mB) and
honeys two apples (`create:filling`); an item drain empties a water bucket and sends the bucket on; a
mixer makes dough from flour and a basin's bucket of water. Found on the way: the port's item drain was
a full cube (an item landing rested above it): Create's is 13 px (`CASING_13PX`).

First pass (port at `94fa52d998`): **99 scenarios, 75 match, 22 mismatch, 2 informational.** Two full runs gave the same
verdicts. The kinetic core is right: speeds, directions, gear ratios, gearboxes, encased parts, stress,
capacity, the overstress threshold and water wheel flow all match tick for tick. What differs is around it:
redstone control, what breaks when the network fails, block entities' item pickup, block states the port
lacks, the fan's air current on entities, belts' teardown, and a few machines' timing.

## Mismatches by severity

### Breaks a build or loses items

1. **Clutch and gearshift ignore redstone** (`clutch`, `gearshift`). A redstone block next to them leaves
   `powered=false` in the port, so a clutch never disconnects and a gearshift never reverses. Create sets
   `powered=true` (`neighborChanged`) and then detaches (clutch: output 0 rpm) or reverses (gearshift:
   output -16 rpm).
2. **Breaking a blaze burner drops nothing** (`break_blaze_burner`, `break_blaze_burner_lit`). Create drops
   `create:empty_blaze_burner` for an empty one and `create:blaze_burner` for one with a blaze; the port's
   loot gives nothing, so the player loses the burner (and the blaze).
3. **Two motors facing each other: the port breaks one** (`opposed_motors_break`). Create keeps both and the
   line turns at 16 rpm with both capacities counted (524288 su); the port destroys the west motor (it drops
   as an item) and runs on one (262144 su).
4. **Overspeed breaks a different block** (`overspeed_breaks`): 256 rpm into a large cog meshed with a small
   cog (512 rpm). Create destroys the **large** cogwheel (the block the propagation came from; it drops a
   large cogwheel) and keeps the small one; the port destroys the small cog.
5. **Breaking one belt block leaves the rest of the belt** (`belt_break_middle`). Create removes the whole
   belt and puts shafts back at its two ends (`create:shaft` at the start and end, air between); the port
   removes only the broken block and leaves `create:belt` standing on both sides. Both drop one belt connector.
6. **Depots don't take dropped items** (`depot_accepts_dropped_item`). An item landing on a depot goes into
   it in Create (`DepotBlock.updateEntityAfterFallOn`); in the port it stays an item entity on top, so a depot
   can only be filled by hand or hopper. (The press scenarios fill the port's depot with `item replace` to test
   the press itself.)
7. **Mixer runs too slowly turning** (`mixing_below_medium_speed`). Create's mixer needs at least medium
   speed (`IRotate.SpeedLevel.MEDIUM`, 30 rpm by default: `getMinimumRequiredSpeedLevel`); at 16 rpm Create
   does nothing, the port mixes. Check the other machines Create gives a minimum speed level to.
8. **The fan cooks food that Create burns** (`fan_blasting_lava_beef`). Raw beef in a blasting air current
   (lava) is destroyed in Create (blasting only keeps items with a blasting recipe or a smelting recipe that
   isn't food; others are "processed" into nothing) and becomes cooked beef in the port.

### Missing behaviour

9. **The fan doesn't move entities** (`fan_smoking_beef`, `fan_blasting_raw_iron`, `fan_haunting_potato`,
   `fan_reversed_pull`). Create pushes items along the air current to its end (16 rpm: from x 4.5 to 6.2) and
   pulls them towards the fan when reversed (4.5 to 3.1); in the port items stay where they fell. The
   processing itself matches (smoking, blasting raw iron, haunting, washing, reach, reverse). STATUS.md
   lists this gap.
10. **Large water wheel: no 3x3 structure** (`large_water_wheel_place`). Create fills the ring around the
    wheel with `create:water_wheel_structure` on placement; the port places the centre only (STATUS.md lists
    it).
11. **Blaze burner has no `blaze` block state** (`blaze_burner_states`). Create's heat level is the block
    state `blaze=none|smouldering|kindled|fading|seething` (and `create:empty_blaze_burner` is its own block);
    the port keeps heat in `BurnTime`/`Seething` only, so `setblock ...[blaze=kindled]` fails, and anything
    reading the state (the model, comparators, `execute if block`) sees no heat. The burn time counts down the
    same (9980 after 20 ticks on both).
12. **Millstone doesn't pick up items while still** (`millstone_unpowered`). Create takes items dropped on
    an unpowered millstone into its input; the port leaves them on top until it turns.

### Timing and motion

13. **Mixer: second batch late** (`mixing_timing`, `mixing_andesite_alloy`; 64 rpm, 2 andesite + 2 nuggets).
    First alloy: Create tick 76, port tick 80. Second: Create 124, port after 144 (seen at 200).
14. **Press over a depot: third item late** (`press_depot_three_ingots`, 16 rpm). Sheets at ticks 100, 200,
    320 in Create; 100, 200 and then not before 400 in the port. One ingot and two ingots match exactly
    (`press_depot_timing`: first sheet at tick 64 on both; `press_depot_64rpm`).
15. **Millstone at 128 rpm: 2 ticks early on the second item** (`millstone_timing`: gravel at 34 and 68 in
    Create, 34 and 66 in the port). At 16 rpm both give gravel at 260 and 520.
16. **Items leave a belt's end slower** (`belt_no_depot_rolls_off`): the ingot lands at x 8.3 in Create and 7.3
    in the port. Travel along the belt matches at 16 and 64 rpm (within 0.15 block), and so do pressing on a
    belt and handing over to a depot.

### Informational, not parity checks

- `hand_crank_by_nbt`: Create starts a crank only from a player's click, so `InUse` set through NBT does
  nothing there; the port turns it (32 rpm, 256 su). Cranking itself needs a player (below).
- `millstone_wheat_chance`: chance outputs. Both mill 7 of 8 wheat in 1200 ticks (7 guaranteed flour); the
  chance extras were 4 flour + 3 seeds in Create and 1 flour + 1 seed in the port in this run, within chance
  for one run (one sample can't check the odds).

### What matches (no action)

Kinetics: motor facing each of the six directions, set speeds (64, -128 rpm), shafts on the wrong axis,
meshing small cogs (side by side and vertical), small to large (-8 rpm) and large to small (-32 rpm), large to
large at right angles (both diagonals), gearboxes on y and z axes, encased shaft and encased cogwheels, stress
of presses (128 su each at 16 rpm), millstone (64), fan (32), mixer (64 at 16 rpm, 256 at 64), stress at
mixed speeds, water wheels (8 rpm, 256 su, both flow sides, still water gives nothing), overstress at 320/256 and
running at 256/256, recovery after removing a press, removing and replacing a shaft, removing the motor, gear
loops. Processing: pressing (iron, sugar cane, no recipe), pressing an item one block below, compacting, mixing
brass with heat and not without, millstone (cobblestone at 16 and 128 rpm), basin pickup, washing, smoking,
blasting raw iron, haunting, fan reach and reverse, fans pointing up. Breaking: every other machine drops itself
(16 blocks), depots and basins drop their contents. Belts: kinetics, travel, reverse, belt pressing, depot
hand-over.

## Version differences (1.21.1 oracle, 26.3 port)

- Create runs only on 1.21.1; Horizon is 26.3. The scenarios use only blocks, items and recipes both have, and
  compare Create's own effects. 26.3 renamed game rules (`advance_time`, `spawn_mobs`...): the harness sends
  each side its own names.
- Field names differ (mapping in README.md); `/tick sprint` in 1.21.1 runs one tick more than asked (the harness
  corrects it). Create skips depot and press processing while the game is frozen, even under `/tick step`:
  the harness steps with sprints.
- Item entity physics differ slightly between 1.21.1 and 26.3, which can move where a dropped item comes to
  rest (relevant to 16 above, possibly).
- The port's creative motor speed is an int `MotorSpeed`; a float there is read as 0 rpm (the motor stops).
  Not a player-facing bug (players set it with the scroll wheel, not NBT), but tools writing NBT should know.

## Not comparable through commands

Player actions need a client: turning a hand crank, the wrench (rotation and sneak pickup), placement rules
(facing against neighbours), the belt connector, right-clicking depots, basins and burners. Rendering and
animation are in the visual pass below.

## Visual pass

Java: NeoForge 21.1.233 client with Create 6.0.10 (1.21.1 assets, Create's own renderers and Flywheel) under
Xvfb, joined to the oracle. Horizon: `horizon-client --offscreen --control` (26.3, the port's converted assets)
joined to the Horizon server. Both players in spectator mode, placed by the same `tp x y z yaw pitch`, 960x540;
each scene captured 1 to 8 times about 0.65 s apart while both games run. `python3 tools/create_parity/visual.py
up|capture|down` (scenes: `visual_scenes.json`). Side-by-side pairs (Java left, Horizon right) are in
`.local/create-parity/visual/<scene>/cam<N>-pair-<frame>.png`; they hold Mojang's and Create's art, so they
are not committed.

| scene | what differs (Java → Horizon) | likely cause |
|---|---|---|
| `water_wheels` | **Small water wheel: the wheel is missing.** Java draws the turning wooden wheel inside its frame; Horizon draws only the static frame with a black, empty inside. | the wheel is drawn by Create's block entity renderer (`WaterWheelRenderer`, a model built from the wheel's planks); the port draws no wheel part for `create:water_wheel` |
| `water_wheels` | **Large water wheel drawn twice.** Horizon shows about twice as many spokes as Java, two copies of the wheel overlapping at different angles; its planks are also lighter than Java's. | the block's static model and the port's turning copy are both drawn (the "static plus rotating" duplication players saw); the plank material differs (Create builds the wheel from its `Material` planks, spruce-coloured here) |
| `static_gallery` | Water wheel standing alone: tilted, black frame instead of a wheel (as above). | as above |
| `static_gallery` | Gearbox standing alone: Java shows the shaft end centred in each face; Horizon shows a dark hole with the shaft half off-centre. | the shaft halves (standalone `shaft_half` forms) are placed or rotated wrong when the gearbox isn't turning |
| `blaze_burner`, `static_gallery` | **No blaze in the burner.** Java draws the blaze head and flames (orange when kindled, blue when seething) and smoke/flame particles; Horizon draws an empty cage over a red base, the same for every heat. | no `blaze` block state (functional finding 11) and no `BlazeBurnerRenderer` part |
| `mixer_on_basin` | The mixer's pole sticks out above the mixer's top while the whisk is up; Java keeps it inside. No item particles while mixing (Java throws item particles out of the basin). Fewer items drawn in the basin. | the pole's offset follows the head with the wrong sign or origin; mixing particles (`spillParticle`) not ported |
| `press_on_depot` | Press head stroke matches. The press pole above the casing is lighter wood; the item on the depot is drawn off-centre (Java: centred, flat). | pole texture from the converted assets; depot item placement |
| `millstone_and_fan` | Fan: Java shows the air current's particles and pushes the beef along it; Horizon shows no fan particles and the beef stays put. Millstone matches. | air current particles and entity push not ported (functional finding 9) |
| `encased` | Two encased cogwheels next to each other: Java joins their casings (connected texture, the cogs visible through the seam); Horizon draws two separate casings. | connected textures are Create code (STATUS.md slice 1 gap) |
| `belt_items` | Belt and pulleys match; the ingot on the belt is drawn standing on its edge in Horizon (barely visible), lying flat in Java. Belt texture scrolling can't be judged from stills. | how the port draws items lying on a belt |
| `shafts_and_cogs`, `gearbox_turns`, `clutch_gearshift` | Models, textures and positions match; parts turn in both. | |

Rotation: shafts and cogs visibly turn at a similar rate in both games. At 16 rpm and about 0.65 s between
captures each frame is about 62°, which aliases with the cogs' 8-fold teeth, so these stills can't settle
direction or exact speed; a slower motor (1 to 4 rpm) or a recorded frame sequence would.

Version note: Java draws Create's 1.21.1 assets through Flywheel; Horizon draws the port's assets converted to
26.3 by `prepare.py`. Plank and pole shades may come from that conversion; the missing and doubled parts above
do not (they are renderer parts the port draws or omits). Horizon also shows 26.3's clouds and tutorial toast.

<!-- generated: run.py report -->

## Results by scenario

| feature | scenarios | match | mismatch | info only | error | probes matching |
|---|---:|---:|---:|---:|---:|---:|
| arm_deployer | 10 | 10 | 0 | 0 | 0 | 35/35 |
| actors | 9 | 9 | 0 | 0 | 0 | 181/181 |
| contraptions | 11 | 11 | 0 | 0 | 0 | 133/133 |
| contraptions_more | 10 | 9 | 1 | 0 | 0 | 193/202 |

### arm_deployer

#### `arm_belt_to_depot`: MATCH (8/8)

Arm takes the item riding a slow belt (holding it there as it reaches) and puts it on a depot.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 18 | belt +15 | copper_ingot x4 @0.94 | copper_ingot x4 @0.9 | ✓ |
| 18 | arm +15 | `SEARCH_INPUTS` | `SEARCH_INPUTS` | ✓ |
| 38 | belt +35 | empty | empty | ✓ |
| 38 | arm +35 | copper_ingot x4 | copper_ingot x4 | ✓ |
| 123 | depot | copper_ingot x4 | copper_ingot x4 | ✓ |
| 123 | arm | empty | empty | ✓ |
| 123 | belt | empty | empty | ✓ |
| 123 | loose | empty | empty | ✓ |

#### `arm_depot_to_depot`: MATCH (7/7)

Mechanical arm at 64 rpm takes a stack of 5 iron ingots from one depot and puts it on another.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 20 | arm +20 | empty | empty | ✓ |
| 20 | input +20 | iron_ingot x5 | iron_ingot x5 | ✓ |
| 40 | arm +40 | iron_ingot x5 | iron_ingot x5 | ✓ |
| 40 | output +40 | empty | empty | ✓ |
| 80 | input +80 | empty | empty | ✓ |
| 80 | output +80 | iron_ingot x5 | iron_ingot x5 | ✓ |
| 80 | arm +80 | empty | empty | ✓ |

#### `arm_depot_to_funnel_chest`: MATCH (2/2)

Arm puts what it takes into a funnel on a chest (the chest gets it).


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 120 | chest | redstone x7 | redstone x7 | ✓ |
| 120 | depot | empty | empty | ✓ |

#### `arm_redstone_locked`: MATCH (3/3)

Redstone placed next to a working arm stops it before it takes anything; taken away, it goes on. (An arm placed by a command beside a redstone block is not locked: Create reads the signal on neighbour changes only.)


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 82 | input | iron_ingot x5 | iron_ingot x5 | ✓ |
| 82 | output | empty | empty | ✓ |
| 162 | output after | iron_ingot x5 | iron_ingot x5 | ✓ |

#### `arm_round_robin`: MATCH (4/4)

Arm with two inputs (iron, gold) and two outputs: round robin puts one stack on each output.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 200 | output 1 | iron_ingot x3 | iron_ingot x3 | ✓ |
| 200 | output 2 | gold_ingot x2 | gold_ingot x2 | ✓ |
| 200 | inputs | empty | empty | ✓ |
| 200 | input 2 | empty | empty | ✓ |

#### `deployer_applies_on_depot`: MATCH (2/2)

Deployer facing down onto a depot applies andesite alloy to stripped oak logs (andesite casing), one per cycle.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 200 | depot | andesite_casing x2 | andesite_casing x2 | ✓ |
| 200 | deployer | andesite_alloy x2 | andesite_alloy x2 | ✓ |

#### `deployer_filter_refuses`: MATCH (2/2)

A deployer whose filter is gold refuses iron from a hopper above.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 60 | deployer | gold_ingot x5 | gold_ingot x5 | ✓ |
| 60 | hopper | iron_ingot x2 | iron_ingot x2 | ✓ |

#### `deployer_on_belt`: MATCH (3/3)

Deployer over a belt applies andesite alloy to the stripped logs riding under it; casings ride on to a depot.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 303 | end depot | andesite_casing x1 | andesite_casing x1 | ✓ |
| 303 | deployer | andesite_alloy x6 | andesite_alloy x6 | ✓ |
| 303 | belt | andesite_casing x1 @3.75 | andesite_casing x1 @3.75 | ✓ |

#### `deployer_places_block`: MATCH (2/2)

Deployer facing north at 64 rpm places the stone it holds two blocks ahead.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 100 | placed | `minecraft:stone` | `minecraft:stone` | ✓ |
| 100 | deployer | stone x6 | stone x6 | ✓ |

#### `deployer_punches_dirt`: MATCH (2/2)

Punching deployer holding a stick breaks the dirt two blocks ahead.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 60 | dirt +60 | `minecraft:dirt` | `minecraft:dirt` | ✓ |
| 200 | dirt +200 | `minecraft:air` | `minecraft:air` | ✓ |


### actors

#### `bearing_drill`: MATCH (40/40)

A bearing turns a drill (stuck on with slime) through four stones: it stops at each until the drill breaks it. Its motor is taken away at the end so the contraption is put down before the next scene.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 20 | angle +20 | `9.6` | `9.6` | ✓ |
| 20 | stone [2, 1, 0] +20 | `minecraft:stone` | `minecraft:stone` | ✓ |
| 20 | stone [0, 1, 2] +20 | `minecraft:stone` | `minecraft:stone` | ✓ |
| 20 | stone [0, 1, -2] +20 | `minecraft:stone` | `minecraft:stone` | ✓ |
| 20 | stone [-2, 1, 0] +20 | `minecraft:stone` | `minecraft:stone` | ✓ |
| 60 | angle +60 | `76.8` | `76.8` | ✓ |
| 60 | stone [2, 1, 0] +60 | `minecraft:air` | `minecraft:air` | ✓ |
| 60 | stone [0, 1, 2] +60 | `minecraft:stone` | `minecraft:stone` | ✓ |
| 60 | stone [0, 1, -2] +60 | `minecraft:stone` | `minecraft:stone` | ✓ |
| 60 | stone [-2, 1, 0] +60 | `minecraft:stone` | `minecraft:stone` | ✓ |
| 100 | angle +100 | `134.40004` | `134.40004` | ✓ |
| 100 | stone [2, 1, 0] +100 | `minecraft:air` | `minecraft:air` | ✓ |
| 100 | stone [0, 1, 2] +100 | `minecraft:stone` | `minecraft:stone` | ✓ |
| 100 | stone [0, 1, -2] +100 | `minecraft:air` | `minecraft:air` | ✓ |
| 100 | stone [-2, 1, 0] +100 | `minecraft:stone` | `minecraft:stone` | ✓ |
| 140 | angle +140 | `163.20006` | `163.20006` | ✓ |
| 140 | stone [2, 1, 0] +140 | `minecraft:air` | `minecraft:air` | ✓ |
| 140 | stone [0, 1, 2] +140 | `minecraft:stone` | `minecraft:stone` | ✓ |
| 140 | stone [0, 1, -2] +140 | `minecraft:air` | `minecraft:air` | ✓ |
| 140 | stone [-2, 1, 0] +140 | `minecraft:stone` | `minecraft:stone` | ✓ |
| 200 | angle +200 | `268.80008` | `268.80008` | ✓ |
| 200 | stone [2, 1, 0] +200 | `minecraft:air` | `minecraft:air` | ✓ |
| 200 | stone [0, 1, 2] +200 | `minecraft:air` | `minecraft:air` | ✓ |
| 200 | stone [0, 1, -2] +200 | `minecraft:air` | `minecraft:air` | ✓ |
| 200 | stone [-2, 1, 0] +200 | `minecraft:air` | `minecraft:air` | ✓ |
| 260 | angle +260 | `196.79991` | `196.79991` | ✓ |
| 260 | stone [2, 1, 0] +260 | `minecraft:air` | `minecraft:air` | ✓ |
| 260 | stone [0, 1, 2] +260 | `minecraft:air` | `minecraft:air` | ✓ |
| 260 | stone [0, 1, -2] +260 | `minecraft:air` | `minecraft:air` | ✓ |
| 260 | stone [-2, 1, 0] +260 | `minecraft:air` | `minecraft:air` | ✓ |
| 320 | angle +320 | `124.79971` | `124.79971` | ✓ |
| 320 | stone [2, 1, 0] +320 | `minecraft:air` | `minecraft:air` | ✓ |
| 320 | stone [0, 1, 2] +320 | `minecraft:air` | `minecraft:air` | ✓ |
| 320 | stone [0, 1, -2] +320 | `minecraft:air` | `minecraft:air` | ✓ |
| 320 | stone [-2, 1, 0] +320 | `minecraft:air` | `minecraft:air` | ✓ |
| 400 | angle +400 | `148.79958` | `148.79958` | ✓ |
| 400 | stone [2, 1, 0] +400 | `minecraft:air` | `minecraft:air` | ✓ |
| 400 | stone [0, 1, 2] +400 | `minecraft:air` | `minecraft:air` | ✓ |
| 400 | stone [0, 1, -2] +400 | `minecraft:air` | `minecraft:air` | ✓ |
| 400 | stone [-2, 1, 0] +400 | `minecraft:air` | `minecraft:air` | ✓ |

#### `drill_static`: MATCH (5/5)

A drill driven at 16 rpm breaks the stone in front of it and drops cobblestone.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 40 | progress +40 | `4` | `4` | ✓ |
| 40 | stone +40 | `minecraft:stone` | `minecraft:stone` | ✓ |
| 120 | stone +120 | `minecraft:air` | `minecraft:air` | ✓ |
| 120 | progress +120 | `0` | `0` | ✓ |
| 120 | drops +120 | cobblestone x1 | cobblestone x1 | ✓ |

#### `gantry_east_motor`: MATCH (42/42)

A gantry carriage with a plank on a seven-block gantry shaft driven from its start: where it rides and where it stops.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 10 | carriage x=0 +10 | `minecraft:air` | `minecraft:air` | ✓ |
| 10 | carriage x=1 +10 | `minecraft:air` | `minecraft:air` | ✓ |
| 10 | carriage x=2 +10 | `minecraft:air` | `minecraft:air` | ✓ |
| 10 | carriage x=3 +10 | `minecraft:air` | `minecraft:air` | ✓ |
| 10 | carriage x=4 +10 | `minecraft:air` | `minecraft:air` | ✓ |
| 10 | carriage x=5 +10 | `minecraft:air` | `minecraft:air` | ✓ |
| 10 | carriage x=6 +10 | `minecraft:air` | `minecraft:air` | ✓ |
| 40 | carriage x=0 +40 | `minecraft:air` | `minecraft:air` | ✓ |
| 40 | carriage x=1 +40 | `minecraft:air` | `minecraft:air` | ✓ |
| 40 | carriage x=2 +40 | `minecraft:air` | `minecraft:air` | ✓ |
| 40 | carriage x=3 +40 | `minecraft:air` | `minecraft:air` | ✓ |
| 40 | carriage x=4 +40 | `minecraft:air` | `minecraft:air` | ✓ |
| 40 | carriage x=5 +40 | `minecraft:air` | `minecraft:air` | ✓ |
| 40 | carriage x=6 +40 | `minecraft:air` | `minecraft:air` | ✓ |
| 80 | carriage x=0 +80 | `create:gantry_carriage` | `create:gantry_carriage` | ✓ |
| 80 | carriage x=1 +80 | `minecraft:air` | `minecraft:air` | ✓ |
| 80 | carriage x=2 +80 | `minecraft:air` | `minecraft:air` | ✓ |
| 80 | carriage x=3 +80 | `minecraft:air` | `minecraft:air` | ✓ |
| 80 | carriage x=4 +80 | `minecraft:air` | `minecraft:air` | ✓ |
| 80 | carriage x=5 +80 | `minecraft:air` | `minecraft:air` | ✓ |
| 80 | carriage x=6 +80 | `minecraft:air` | `minecraft:air` | ✓ |
| 160 | carriage x=0 +160 | `create:gantry_carriage` | `create:gantry_carriage` | ✓ |
| 160 | carriage x=1 +160 | `minecraft:air` | `minecraft:air` | ✓ |
| 160 | carriage x=2 +160 | `minecraft:air` | `minecraft:air` | ✓ |
| 160 | carriage x=3 +160 | `minecraft:air` | `minecraft:air` | ✓ |
| 160 | carriage x=4 +160 | `minecraft:air` | `minecraft:air` | ✓ |
| 160 | carriage x=5 +160 | `minecraft:air` | `minecraft:air` | ✓ |
| 160 | carriage x=6 +160 | `minecraft:air` | `minecraft:air` | ✓ |
| 300 | carriage x=0 +300 | `create:gantry_carriage` | `create:gantry_carriage` | ✓ |
| 300 | carriage x=1 +300 | `minecraft:air` | `minecraft:air` | ✓ |
| 300 | carriage x=2 +300 | `minecraft:air` | `minecraft:air` | ✓ |
| 300 | carriage x=3 +300 | `minecraft:air` | `minecraft:air` | ✓ |
| 300 | carriage x=4 +300 | `minecraft:air` | `minecraft:air` | ✓ |
| 300 | carriage x=5 +300 | `minecraft:air` | `minecraft:air` | ✓ |
| 300 | carriage x=6 +300 | `minecraft:air` | `minecraft:air` | ✓ |
| 300 | planks x=0 | `minecraft:oak_planks` | `minecraft:oak_planks` | ✓ |
| 300 | planks x=1 | `minecraft:air` | `minecraft:air` | ✓ |
| 300 | planks x=2 | `minecraft:air` | `minecraft:air` | ✓ |
| 300 | planks x=3 | `minecraft:air` | `minecraft:air` | ✓ |
| 300 | planks x=4 | `minecraft:air` | `minecraft:air` | ✓ |
| 300 | planks x=5 | `minecraft:air` | `minecraft:air` | ✓ |
| 300 | planks x=6 | `minecraft:air` | `minecraft:air` | ✓ |

#### `gantry_west_motor`: MATCH (42/42)

The same gantry driven from its end (the other way round).


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 10 | carriage x=0 +10 | `minecraft:air` | `minecraft:air` | ✓ |
| 10 | carriage x=1 +10 | `minecraft:air` | `minecraft:air` | ✓ |
| 10 | carriage x=2 +10 | `minecraft:air` | `minecraft:air` | ✓ |
| 10 | carriage x=3 +10 | `minecraft:air` | `minecraft:air` | ✓ |
| 10 | carriage x=4 +10 | `minecraft:air` | `minecraft:air` | ✓ |
| 10 | carriage x=5 +10 | `minecraft:air` | `minecraft:air` | ✓ |
| 10 | carriage x=6 +10 | `minecraft:air` | `minecraft:air` | ✓ |
| 40 | carriage x=0 +40 | `minecraft:air` | `minecraft:air` | ✓ |
| 40 | carriage x=1 +40 | `minecraft:air` | `minecraft:air` | ✓ |
| 40 | carriage x=2 +40 | `minecraft:air` | `minecraft:air` | ✓ |
| 40 | carriage x=3 +40 | `minecraft:air` | `minecraft:air` | ✓ |
| 40 | carriage x=4 +40 | `minecraft:air` | `minecraft:air` | ✓ |
| 40 | carriage x=5 +40 | `minecraft:air` | `minecraft:air` | ✓ |
| 40 | carriage x=6 +40 | `minecraft:air` | `minecraft:air` | ✓ |
| 80 | carriage x=0 +80 | `minecraft:air` | `minecraft:air` | ✓ |
| 80 | carriage x=1 +80 | `minecraft:air` | `minecraft:air` | ✓ |
| 80 | carriage x=2 +80 | `minecraft:air` | `minecraft:air` | ✓ |
| 80 | carriage x=3 +80 | `minecraft:air` | `minecraft:air` | ✓ |
| 80 | carriage x=4 +80 | `minecraft:air` | `minecraft:air` | ✓ |
| 80 | carriage x=5 +80 | `minecraft:air` | `minecraft:air` | ✓ |
| 80 | carriage x=6 +80 | `minecraft:air` | `minecraft:air` | ✓ |
| 160 | carriage x=0 +160 | `minecraft:air` | `minecraft:air` | ✓ |
| 160 | carriage x=1 +160 | `minecraft:air` | `minecraft:air` | ✓ |
| 160 | carriage x=2 +160 | `minecraft:air` | `minecraft:air` | ✓ |
| 160 | carriage x=3 +160 | `minecraft:air` | `minecraft:air` | ✓ |
| 160 | carriage x=4 +160 | `minecraft:air` | `minecraft:air` | ✓ |
| 160 | carriage x=5 +160 | `minecraft:air` | `minecraft:air` | ✓ |
| 160 | carriage x=6 +160 | `create:gantry_carriage` | `create:gantry_carriage` | ✓ |
| 300 | carriage x=0 +300 | `minecraft:air` | `minecraft:air` | ✓ |
| 300 | carriage x=1 +300 | `minecraft:air` | `minecraft:air` | ✓ |
| 300 | carriage x=2 +300 | `minecraft:air` | `minecraft:air` | ✓ |
| 300 | carriage x=3 +300 | `minecraft:air` | `minecraft:air` | ✓ |
| 300 | carriage x=4 +300 | `minecraft:air` | `minecraft:air` | ✓ |
| 300 | carriage x=5 +300 | `minecraft:air` | `minecraft:air` | ✓ |
| 300 | carriage x=6 +300 | `create:gantry_carriage` | `create:gantry_carriage` | ✓ |
| 300 | planks x=0 | `minecraft:air` | `minecraft:air` | ✓ |
| 300 | planks x=1 | `minecraft:air` | `minecraft:air` | ✓ |
| 300 | planks x=2 | `minecraft:air` | `minecraft:air` | ✓ |
| 300 | planks x=3 | `minecraft:air` | `minecraft:air` | ✓ |
| 300 | planks x=4 | `minecraft:air` | `minecraft:air` | ✓ |
| 300 | planks x=5 | `minecraft:air` | `minecraft:air` | ✓ |
| 300 | planks x=6 | `minecraft:oak_planks` | `minecraft:oak_planks` | ✓ |

#### `piston_drill`: MATCH (26/26)

A piston pushes a drill into stone and cobblestone: the contraption stalls while the drill breaks each block.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 30 | offset +30 | `0.03125` | `0.03125` | ✓ |
| 30 | stone +30 | `minecraft:stone` | `minecraft:stone` | ✓ |
| 30 | cobble +30 | `minecraft:cobblestone` | `minecraft:cobblestone` | ✓ |
| 60 | offset +60 | `0.03125` | `0.03125` | ✓ |
| 60 | stone +60 | `minecraft:stone` | `minecraft:stone` | ✓ |
| 60 | cobble +60 | `minecraft:cobblestone` | `minecraft:cobblestone` | ✓ |
| 90 | offset +90 | `0.5` | `0.53125` | ✓ |
| 90 | stone +90 | `minecraft:air` | `minecraft:air` | ✓ |
| 90 | cobble +90 | `minecraft:cobblestone` | `minecraft:cobblestone` | ✓ |
| 120 | offset +120 | `0.875` | `0.875` | ✓ |
| 120 | stone +120 | `minecraft:air` | `minecraft:air` | ✓ |
| 120 | cobble +120 | `minecraft:cobblestone` | `minecraft:cobblestone` | ✓ |
| 160 | offset +160 | `0.875` | `0.875` | ✓ |
| 160 | stone +160 | `minecraft:air` | `minecraft:air` | ✓ |
| 160 | cobble +160 | `minecraft:cobblestone` | `minecraft:cobblestone` | ✓ |
| 200 | offset +200 | `0.875` | `0.875` | ✓ |
| 200 | stone +200 | `minecraft:air` | `minecraft:air` | ✓ |
| 200 | cobble +200 | `minecraft:cobblestone` | `minecraft:cobblestone` | ✓ |
| 240 | offset +240 | `2.09375` | `2.125` | ✓ |
| 240 | stone +240 | `minecraft:air` | `minecraft:air` | ✓ |
| 240 | cobble +240 | `minecraft:air` | `minecraft:air` | ✓ |
| 300 | offset +300 | `3.0` | `3.0` | ✓ |
| 300 | stone +300 | `other` | `other` | ✓ |
| 300 | cobble +300 | `other` | `other` | ✓ |
| 400 | drill +400 | `create:mechanical_drill` | `create:mechanical_drill` | ✓ |
| 400 | drops +400 | cobblestone x2 | cobblestone x2 | ✓ |

#### `piston_drill_storage`: MATCH (5/5)

The same drill with a chest stuck on with slime: what it breaks goes into the chest.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 400 | drill | `create:mechanical_drill` | `create:mechanical_drill` | ✓ |
| 400 | chest | cobblestone x2 | cobblestone x2 | ✓ |
| 400 | loose drops | empty | empty | ✓ |
| 400 | slime | `minecraft:slime_block` | `minecraft:slime_block` | ✓ |
| 400 | chest block | `minecraft:chest` | `minecraft:chest` | ✓ |

#### `piston_harvester`: MATCH (7/7)

A harvester pushed over ripe wheat, half-grown wheat and ripe carrots: ripe crops are cut and replanted.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 60 | x=4 +60 | `minecraft:wheat[age=0]` | `minecraft:wheat[age=0]` | ✓ |
| 60 | x=5 +60 | `minecraft:wheat[age=3]` | `minecraft:wheat[age=3]` | ✓ |
| 60 | x=6 +60 | `minecraft:carrots[age=7]` | `minecraft:carrots[age=7]` | ✓ |
| 60 | offset +60 | `1.8125` | `1.84375` | ✓ |
| 200 | x=4 +200 | `other` | `other` | ✓ |
| 200 | x=5 +200 | `other` | `other` | ✓ |
| 200 | x=6 +200 | `create:mechanical_harvester` | `create:mechanical_harvester` | ✓ |

#### `piston_plough`: MATCH (6/6)

A plough pushed over grass: it breaks the plants it meets and tills the ground under it.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 200 | ground x=3 | `minecraft:dirt` | `minecraft:dirt` | ✓ |
| 200 | ground x=4 | `minecraft:grass_block` | `minecraft:grass_block` | ✓ |
| 200 | ground x=5 | `minecraft:dirt` | `minecraft:dirt` | ✓ |
| 200 | ground x=6 | `minecraft:grass_block` | `minecraft:grass_block` | ✓ |
| 200 | plant x=4 | `other` | `other` | ✓ |
| 200 | plant x=6 | `create:mechanical_plough` | `create:mechanical_plough` | ✓ |

#### `piston_saw_fells`: MATCH (8/8)

A saw pushed into a small oak: it cuts the trunk and fells the tree.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 30 | log +30 | `minecraft:oak_log` | `minecraft:oak_log` | ✓ |
| 30 | offset +30 | `0.03125` | `0.03125` | ✓ |
| 200 | y=0 +200 | `other` | `other` | ✓ |
| 200 | y=1 +200 | `minecraft:air` | `minecraft:air` | ✓ |
| 200 | y=2 +200 | `minecraft:air` | `minecraft:air` | ✓ |
| 200 | y=3 +200 | `minecraft:air` | `minecraft:air` | ✓ |
| 200 | saw +200 | `create:mechanical_saw` | `create:mechanical_saw` | ✓ |
| 200 | offset +200 | `0` | `0` | ✓ |


### contraptions

#### `bearing_place_returned`: MATCH (6/6)

Bearings that lose their motor a quarter turn in: one set to place only where it started keeps its block; one set to always place puts it down.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 30 | returned running | `1` | `1` | ✓ |
| 30 | returned angle | `96.000015` | `96.000015` | ✓ |
| 30 | always running | `0` | `0` | ✓ |
| 30 | returned front | `minecraft:air` | `minecraft:air` | ✓ |
| 30 | always front | `minecraft:oak_planks` | `minecraft:oak_planks` | ✓ |
| 38 | put down after cleanup | `0` | `0` | ✓ |

#### `bearing_turns_and_places`: MATCH (11/11)

Mechanical bearing facing up under planks with a torch on top and a wall torch on the side: it turns at 16 rpm and puts them down turned a quarter when its motor goes.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 10 | running | `1` | `1` | ✓ |
| 10 | angle +10 | `47.999996` | `47.999996` | ✓ |
| 10 | planks taken | `minecraft:air` | `minecraft:air` | ✓ |
| 10 | stone stays | `minecraft:stone` | `minecraft:stone` | ✓ |
| 25 | running after | `0` | `0` | ✓ |
| 25 | planks | `minecraft:oak_planks` | `minecraft:oak_planks` | ✓ |
| 25 | torch | `minecraft:torch` | `minecraft:torch` | ✓ |
| 25 | wall torch at (3, 2, 0) | `minecraft:air` | `minecraft:air` | ✓ |
| 25 | wall torch at (2, 2, -1) | `minecraft:wall_torch[facing=north]` | `minecraft:wall_torch[facing=north]` | ✓ |
| 25 | wall torch at (2, 2, 1) | `minecraft:air` | `minecraft:air` | ✓ |
| 25 | wall torch at (1, 2, 0) | `other` | `other` | ✓ |

#### `piston_blocked`: MATCH (12/12)

A piston pushing stone towards obsidian stops when the stone reaches it and puts everything down.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 150 | offset | `2.0` | `2.0` | ✓ |
| 150 | running | `0` | `0` | ✓ |
| 150 | block x=-2 | `minecraft:air` | `minecraft:air` | ✓ |
| 150 | block x=-1 | `minecraft:air` | `minecraft:air` | ✓ |
| 150 | block x=0 | `create:piston_extension_pole` | `create:piston_extension_pole` | ✓ |
| 150 | block x=1 | `create:piston_extension_pole` | `create:piston_extension_pole` | ✓ |
| 150 | block x=2 | `create:mechanical_piston[state=extended]` | `create:mechanical_piston[state=extended]` | ✓ |
| 150 | block x=3 | `create:piston_extension_pole` | `create:piston_extension_pole` | ✓ |
| 150 | block x=4 | `create:mechanical_piston_head` | `create:mechanical_piston_head` | ✓ |
| 150 | block x=5 | `minecraft:stone` | `minecraft:stone` | ✓ |
| 150 | block x=6 | `minecraft:obsidian` | `minecraft:obsidian` | ✓ |
| 150 | block x=7 | `minecraft:air` | `minecraft:air` | ✓ |

#### `piston_motor_north`: MATCH (18/18)

Mechanical piston (3 poles behind, retracted) driven from the north side: what it does with the stone, planks and torch in front.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 10 | running +10 | `1` | `1` | ✓ |
| 10 | offset +10 | `0.25` | `0.28125` | ✓ |
| 130 | offset +130 | `3.0` | `3.0` | ✓ |
| 130 | running +130 | `0` | `0` | ✓ |
| 130 | block x=-1 | `minecraft:air` | `minecraft:air` | ✓ |
| 130 | block x=0 | `minecraft:air` | `minecraft:air` | ✓ |
| 130 | block x=1 | `minecraft:air` | `minecraft:air` | ✓ |
| 130 | block x=2 | `create:mechanical_piston[state=extended]` | `create:mechanical_piston[state=extended]` | ✓ |
| 130 | block x=3 | `create:piston_extension_pole` | `create:piston_extension_pole` | ✓ |
| 130 | block x=4 | `create:piston_extension_pole` | `create:piston_extension_pole` | ✓ |
| 130 | block x=5 | `create:mechanical_piston_head` | `create:mechanical_piston_head` | ✓ |
| 130 | block x=6 | `minecraft:stone` | `minecraft:stone` | ✓ |
| 130 | block x=7 | `minecraft:oak_planks` | `minecraft:oak_planks` | ✓ |
| 130 | block x=8 | `minecraft:air` | `minecraft:air` | ✓ |
| 130 | torch x=4 | `minecraft:air` | `minecraft:air` | ✓ |
| 130 | torch x=5 | `minecraft:air` | `minecraft:air` | ✓ |
| 130 | torch x=6 | `minecraft:air` | `minecraft:air` | ✓ |
| 130 | torch x=7 | `minecraft:torch` | `minecraft:torch` | ✓ |

#### `piston_motor_south`: MATCH (18/18)

The same piston driven from the south side (the other way round).


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 10 | running +10 | `0` | `0` | ✓ |
| 10 | offset +10 | `0.0` | `0.0` | ✓ |
| 130 | offset +130 | `0.0` | `0.0` | ✓ |
| 130 | running +130 | `0` | `0` | ✓ |
| 130 | block x=-1 | `create:piston_extension_pole` | `create:piston_extension_pole` | ✓ |
| 130 | block x=0 | `create:piston_extension_pole` | `create:piston_extension_pole` | ✓ |
| 130 | block x=1 | `create:piston_extension_pole` | `create:piston_extension_pole` | ✓ |
| 130 | block x=2 | `create:mechanical_piston[state=retracted]` | `create:mechanical_piston[state=retracted]` | ✓ |
| 130 | block x=3 | `minecraft:stone` | `minecraft:stone` | ✓ |
| 130 | block x=4 | `minecraft:oak_planks` | `minecraft:oak_planks` | ✓ |
| 130 | block x=5 | `minecraft:air` | `minecraft:air` | ✓ |
| 130 | block x=6 | `minecraft:air` | `minecraft:air` | ✓ |
| 130 | block x=7 | `minecraft:air` | `minecraft:air` | ✓ |
| 130 | block x=8 | `minecraft:air` | `minecraft:air` | ✓ |
| 130 | torch x=4 | `minecraft:torch` | `minecraft:torch` | ✓ |
| 130 | torch x=5 | `minecraft:air` | `minecraft:air` | ✓ |
| 130 | torch x=6 | `minecraft:air` | `minecraft:air` | ✓ |
| 130 | torch x=7 | `minecraft:air` | `minecraft:air` | ✓ |

#### `piston_never_place`: MATCH (8/8)

The same piston set to never place (movement mode): it keeps the blocks moved when it reaches the end. Its mode is set back and its motor taken away at the end, so no held blocks stay in the air for the next scene (Horizon's structures aren't entities the clear removes).


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 130 | running | `1` | `1` | ✓ |
| 130 | offset | `3.0` | `3.0` | ✓ |
| 130 | x=3 | `minecraft:air` | `minecraft:air` | ✓ |
| 130 | x=4 | `minecraft:air` | `minecraft:air` | ✓ |
| 130 | x=5 | `minecraft:air` | `minecraft:air` | ✓ |
| 130 | x=6 | `minecraft:air` | `minecraft:air` | ✓ |
| 130 | x=7 | `minecraft:air` | `minecraft:air` | ✓ |
| 130 | torch | `minecraft:air` | `minecraft:air` | ✓ |

#### `piston_stopped_midway`: MATCH (12/12)

The piston loses its motor after 40 ticks: it puts everything down where it got to.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 50 | offset | `1.1875` | `1.21875` | ✓ |
| 50 | running | `0` | `0` | ✓ |
| 50 | block x=-1 | `minecraft:air` | `minecraft:air` | ✓ |
| 50 | block x=0 | `create:piston_extension_pole` | `create:piston_extension_pole` | ✓ |
| 50 | block x=1 | `create:piston_extension_pole` | `create:piston_extension_pole` | ✓ |
| 50 | block x=2 | `create:mechanical_piston` | `create:mechanical_piston` | ✓ |
| 50 | block x=3 | `create:mechanical_piston_head` | `create:mechanical_piston_head` | ✓ |
| 50 | block x=4 | `minecraft:stone` | `minecraft:stone` | ✓ |
| 50 | block x=5 | `minecraft:oak_planks` | `minecraft:oak_planks` | ✓ |
| 50 | block x=6 | `minecraft:air` | `minecraft:air` | ✓ |
| 50 | block x=7 | `minecraft:air` | `minecraft:air` | ✓ |
| 50 | block x=8 | `minecraft:air` | `minecraft:air` | ✓ |

#### `pulley_bare_rope`: MATCH (10/10)

A rope pulley with nothing hanging, over stone on the ground: the rope goes down to the stone.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 10 | running +10 | `1` | `1` | ✓ |
| 10 | offset +10 | `0.25` | `0.28125` | ✓ |
| 160 | offset | `3.0` | `3.0` | ✓ |
| 160 | running | `0` | `0` | ✓ |
| 160 | y=0 | `minecraft:stone` | `minecraft:stone` | ✓ |
| 160 | y=1 | `create:pulley_magnet` | `create:pulley_magnet` | ✓ |
| 160 | y=2 | `create:rope` | `create:rope` | ✓ |
| 160 | y=3 | `create:rope` | `create:rope` | ✓ |
| 160 | y=4 | `create:rope_pulley` | `create:rope_pulley` | ✓ |
| 160 | planks | `minecraft:air` | `minecraft:air` | ✓ |

#### `pulley_motor_east`: MATCH (10/10)

The same pulley driven from the east (the other way round).


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 10 | running +10 | `1` | `1` | ✓ |
| 10 | offset +10 | `0.75` | `0.71875` | ✓ |
| 160 | offset | `0.0` | `0.0` | ✓ |
| 160 | running | `0` | `0` | ✓ |
| 160 | y=0 | `minecraft:air` | `minecraft:air` | ✓ |
| 160 | y=1 | `minecraft:air` | `minecraft:air` | ✓ |
| 160 | y=2 | `minecraft:air` | `minecraft:air` | ✓ |
| 160 | y=3 | `minecraft:stone` | `minecraft:stone` | ✓ |
| 160 | y=4 | `create:rope_pulley` | `create:rope_pulley` | ✓ |
| 160 | planks | `minecraft:oak_planks` | `minecraft:oak_planks` | ✓ |

#### `pulley_motor_west`: MATCH (10/10)

Rope pulley with stone hanging under its magnet, driven from the west.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 10 | running +10 | `1` | `1` | ✓ |
| 10 | offset +10 | `1.25` | `1.28125` | ✓ |
| 160 | offset | `3.0` | `3.0` | ✓ |
| 160 | running | `0` | `0` | ✓ |
| 160 | y=0 | `minecraft:stone` | `minecraft:stone` | ✓ |
| 160 | y=1 | `create:pulley_magnet` | `create:pulley_magnet` | ✓ |
| 160 | y=2 | `create:rope` | `create:rope` | ✓ |
| 160 | y=3 | `create:rope` | `create:rope` | ✓ |
| 160 | y=4 | `create:rope_pulley` | `create:rope_pulley` | ✓ |
| 160 | planks | `minecraft:oak_planks` | `minecraft:oak_planks` | ✓ |

#### `sticky_piston_pulls_back`: MATCH (18/18)

A sticky piston pushes stone out, loses its motor, then turns the other way: it pulls the stone back (a piston placed extended can't start pulling: Create clamps by its stored offset).


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 120 | offset out | `2.0` | `2.0` | ✓ |
| 120 | block x=0 | `minecraft:air` | `minecraft:air` | ✓ |
| 120 | block x=1 | `minecraft:air` | `minecraft:air` | ✓ |
| 120 | block x=2 | `create:sticky_mechanical_piston[state=extended]` | `create:sticky_mechanical_piston[state=extended]` | ✓ |
| 120 | block x=3 | `create:piston_extension_pole` | `create:piston_extension_pole` | ✓ |
| 120 | block x=4 | `create:mechanical_piston_head` | `create:mechanical_piston_head` | ✓ |
| 120 | block x=5 | `minecraft:stone` | `minecraft:stone` | ✓ |
| 120 | block x=6 | `minecraft:oak_planks` | `minecraft:oak_planks` | ✓ |
| 120 | block x=7 | `minecraft:air` | `minecraft:air` | ✓ |
| 245 | offset back | `0.0` | `0.0` | ✓ |
| 245 | block x=0 back | `create:piston_extension_pole` | `create:piston_extension_pole` | ✓ |
| 245 | block x=1 back | `create:piston_extension_pole` | `create:piston_extension_pole` | ✓ |
| 245 | block x=2 back | `create:sticky_mechanical_piston[state=retracted]` | `create:sticky_mechanical_piston[state=retracted]` | ✓ |
| 245 | block x=3 back | `minecraft:stone` | `minecraft:stone` | ✓ |
| 245 | block x=4 back | `minecraft:air` | `minecraft:air` | ✓ |
| 245 | block x=5 back | `minecraft:air` | `minecraft:air` | ✓ |
| 245 | block x=6 back | `minecraft:oak_planks` | `minecraft:oak_planks` | ✓ |
| 245 | block x=7 back | `minecraft:air` | `minecraft:air` | ✓ |


### contraptions_more

#### `chassis_linear_group`: MATCH (18/18)

Two linear chassis along x, one above the other (a group): the upper one is sticky on its east end and takes the stones east of it; the planks on top aren't held.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 70 | block (3, 0, 0) | `other` | `other` | ✓ |
| 70 | block (3, 1, 0) | `minecraft:air` | `minecraft:air` | ✓ |
| 70 | block (3, 2, 0) | `minecraft:oak_planks` | `minecraft:oak_planks` | ✓ |
| 70 | block (4, 0, 0) | `other` | `other` | ✓ |
| 70 | block (4, 1, 0) | `minecraft:air` | `minecraft:air` | ✓ |
| 70 | block (4, 2, 0) | `minecraft:air` | `minecraft:air` | ✓ |
| 70 | block (5, 0, 0) | `create:linear_chassis` | `create:linear_chassis` | ✓ |
| 70 | block (5, 1, 0) | `create:linear_chassis` | `create:linear_chassis` | ✓ |
| 70 | block (5, 2, 0) | `minecraft:air` | `minecraft:air` | ✓ |
| 70 | block (6, 0, 0) | `minecraft:air` | `minecraft:air` | ✓ |
| 70 | block (6, 1, 0) | `minecraft:stone` | `minecraft:stone` | ✓ |
| 70 | block (6, 2, 0) | `minecraft:air` | `minecraft:air` | ✓ |
| 70 | block (7, 0, 0) | `minecraft:air` | `minecraft:air` | ✓ |
| 70 | block (7, 1, 0) | `minecraft:stone` | `minecraft:stone` | ✓ |
| 70 | block (7, 2, 0) | `minecraft:air` | `minecraft:air` | ✓ |
| 70 | block (8, 0, 0) | `minecraft:air` | `minecraft:air` | ✓ |
| 70 | block (8, 1, 0) | `minecraft:air` | `minecraft:air` | ✓ |
| 70 | block (8, 2, 0) | `minecraft:air` | `minecraft:air` | ✓ |

#### `chassis_linear_range_two`: MATCH (16/16)

The same with the range set to 2: the third block up stays.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 70 | block (3, 0, 0) | `other` | `other` | ✓ |
| 70 | block (3, 1, 0) | `minecraft:air` | `minecraft:air` | ✓ |
| 70 | block (3, 2, 0) | `minecraft:air` | `minecraft:air` | ✓ |
| 70 | block (3, 3, 0) | `minecraft:stone` | `minecraft:stone` | ✓ |
| 70 | block (4, 0, 0) | `other` | `other` | ✓ |
| 70 | block (4, 1, 0) | `minecraft:air` | `minecraft:air` | ✓ |
| 70 | block (4, 2, 0) | `minecraft:air` | `minecraft:air` | ✓ |
| 70 | block (4, 3, 0) | `minecraft:air` | `minecraft:air` | ✓ |
| 70 | block (5, 0, 0) | `create:linear_chassis` | `create:linear_chassis` | ✓ |
| 70 | block (5, 1, 0) | `minecraft:stone` | `minecraft:stone` | ✓ |
| 70 | block (5, 2, 0) | `minecraft:oak_planks` | `minecraft:oak_planks` | ✓ |
| 70 | block (5, 3, 0) | `minecraft:air` | `minecraft:air` | ✓ |
| 70 | block (6, 0, 0) | `minecraft:air` | `minecraft:air` | ✓ |
| 70 | block (6, 1, 0) | `minecraft:air` | `minecraft:air` | ✓ |
| 70 | block (6, 2, 0) | `minecraft:air` | `minecraft:air` | ✓ |
| 70 | block (6, 3, 0) | `minecraft:air` | `minecraft:air` | ✓ |

#### `chassis_linear_sticky_top`: MATCH (21/21)

A piston pushes a linear chassis (axis y, slime on top, range 8): it takes the column above it (not the planks beside the column).


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 10 | running +10 | `1` | `1` | ✓ |
| 70 | block (3, 0, 0) | `other` | `other` | ✓ |
| 70 | block (3, 1, 0) | `minecraft:air` | `minecraft:air` | ✓ |
| 70 | block (3, 2, 0) | `minecraft:air` | `minecraft:air` | ✓ |
| 70 | block (3, 3, 0) | `minecraft:air` | `minecraft:air` | ✓ |
| 70 | block (3, 4, 0) | `minecraft:air` | `minecraft:air` | ✓ |
| 70 | block (4, 0, 0) | `other` | `other` | ✓ |
| 70 | block (4, 1, 0) | `minecraft:air` | `minecraft:air` | ✓ |
| 70 | block (4, 2, 0) | `minecraft:air` | `minecraft:air` | ✓ |
| 70 | block (4, 3, 0) | `minecraft:air` | `minecraft:air` | ✓ |
| 70 | block (4, 4, 0) | `minecraft:air` | `minecraft:air` | ✓ |
| 70 | block (5, 0, 0) | `create:linear_chassis` | `create:linear_chassis` | ✓ |
| 70 | block (5, 1, 0) | `minecraft:stone` | `minecraft:stone` | ✓ |
| 70 | block (5, 2, 0) | `minecraft:oak_planks` | `minecraft:oak_planks` | ✓ |
| 70 | block (5, 3, 0) | `minecraft:stone` | `minecraft:stone` | ✓ |
| 70 | block (5, 4, 0) | `minecraft:stone` | `minecraft:stone` | ✓ |
| 70 | block (6, 0, 0) | `minecraft:air` | `minecraft:air` | ✓ |
| 70 | block (6, 1, 0) | `minecraft:oak_planks` | `minecraft:oak_planks` | ✓ |
| 70 | block (6, 2, 0) | `minecraft:air` | `minecraft:air` | ✓ |
| 70 | block (6, 3, 0) | `minecraft:air` | `minecraft:air` | ✓ |
| 70 | block (6, 4, 0) | `minecraft:air` | `minecraft:air` | ✓ |

#### `chassis_radial_bearing`: MATCH (58/58)

A radial chassis (radius 2, slime east and north) on a bearing at 16 rpm: it takes what is within its radius off those sides; stops after a quarter turn.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 10 | running +10 | `1` | `1` | ✓ |
| 10 | taken? (3, 2, 0) | `minecraft:air` | `minecraft:air` | ✓ |
| 10 | taken? (4, 2, 0) | `minecraft:air` | `minecraft:air` | ✓ |
| 10 | taken? (5, 2, 0) | `minecraft:stone` | `minecraft:stone` | ✓ |
| 10 | taken? (4, 2, -1) | `minecraft:air` | `minecraft:air` | ✓ |
| 10 | taken? (2, 2, -1) | `minecraft:air` | `minecraft:air` | ✓ |
| 10 | taken? (2, 2, -2) | `minecraft:air` | `minecraft:air` | ✓ |
| 10 | taken? (1, 2, 0) | `minecraft:stone` | `minecraft:stone` | ✓ |
| 10 | taken? (2, 2, 1) | `minecraft:stone` | `minecraft:stone` | ✓ |
| 27 | block (-1, 2, -3) | `minecraft:air` | `minecraft:air` | ✓ |
| 27 | block (-1, 2, -2) | `minecraft:air` | `minecraft:air` | ✓ |
| 27 | block (-1, 2, -1) | `minecraft:air` | `minecraft:air` | ✓ |
| 27 | block (-1, 2, 0) | `minecraft:air` | `minecraft:air` | ✓ |
| 27 | block (-1, 2, 1) | `minecraft:air` | `minecraft:air` | ✓ |
| 27 | block (-1, 2, 2) | `minecraft:air` | `minecraft:air` | ✓ |
| 27 | block (-1, 2, 3) | `minecraft:air` | `minecraft:air` | ✓ |
| 27 | block (0, 2, -3) | `minecraft:air` | `minecraft:air` | ✓ |
| 27 | block (0, 2, -2) | `minecraft:air` | `minecraft:air` | ✓ |
| 27 | block (0, 2, -1) | `minecraft:air` | `minecraft:air` | ✓ |
| 27 | block (0, 2, 0) | `minecraft:oak_planks` | `minecraft:oak_planks` | ✓ |
| 27 | block (0, 2, 1) | `minecraft:air` | `minecraft:air` | ✓ |
| 27 | block (0, 2, 2) | `minecraft:air` | `minecraft:air` | ✓ |
| 27 | block (0, 2, 3) | `minecraft:air` | `minecraft:air` | ✓ |
| 27 | block (1, 2, -3) | `minecraft:air` | `minecraft:air` | ✓ |
| 27 | block (1, 2, -2) | `minecraft:oak_planks` | `minecraft:oak_planks` | ✓ |
| 27 | block (1, 2, -1) | `minecraft:air` | `minecraft:air` | ✓ |
| 27 | block (1, 2, 0) | `minecraft:oak_planks` | `minecraft:oak_planks` | ✓ |
| 27 | block (1, 2, 1) | `minecraft:air` | `minecraft:air` | ✓ |
| 27 | block (1, 2, 2) | `minecraft:air` | `minecraft:air` | ✓ |
| 27 | block (1, 2, 3) | `minecraft:air` | `minecraft:air` | ✓ |
| 27 | block (2, 2, -3) | `minecraft:air` | `minecraft:air` | ✓ |
| 27 | block (2, 2, -2) | `minecraft:stone` | `minecraft:stone` | ✓ |
| 27 | block (2, 2, -1) | `minecraft:stone` | `minecraft:stone` | ✓ |
| 27 | block (2, 2, 0) | `create:radial_chassis` | `create:radial_chassis` | ✓ |
| 27 | block (2, 2, 1) | `minecraft:stone` | `minecraft:stone` | ✓ |
| 27 | block (2, 2, 2) | `minecraft:air` | `minecraft:air` | ✓ |
| 27 | block (2, 2, 3) | `minecraft:air` | `minecraft:air` | ✓ |
| 27 | block (3, 2, -3) | `minecraft:air` | `minecraft:air` | ✓ |
| 27 | block (3, 2, -2) | `minecraft:air` | `minecraft:air` | ✓ |
| 27 | block (3, 2, -1) | `minecraft:air` | `minecraft:air` | ✓ |
| 27 | block (3, 2, 0) | `minecraft:air` | `minecraft:air` | ✓ |
| 27 | block (3, 2, 1) | `minecraft:air` | `minecraft:air` | ✓ |
| 27 | block (3, 2, 2) | `minecraft:air` | `minecraft:air` | ✓ |
| 27 | block (3, 2, 3) | `minecraft:air` | `minecraft:air` | ✓ |
| 27 | block (4, 2, -3) | `minecraft:air` | `minecraft:air` | ✓ |
| 27 | block (4, 2, -2) | `minecraft:air` | `minecraft:air` | ✓ |
| 27 | block (4, 2, -1) | `minecraft:air` | `minecraft:air` | ✓ |
| 27 | block (4, 2, 0) | `minecraft:air` | `minecraft:air` | ✓ |
| 27 | block (4, 2, 1) | `minecraft:air` | `minecraft:air` | ✓ |
| 27 | block (4, 2, 2) | `minecraft:air` | `minecraft:air` | ✓ |
| 27 | block (4, 2, 3) | `minecraft:air` | `minecraft:air` | ✓ |
| 27 | block (5, 2, -3) | `minecraft:air` | `minecraft:air` | ✓ |
| 27 | block (5, 2, -2) | `minecraft:air` | `minecraft:air` | ✓ |
| 27 | block (5, 2, -1) | `minecraft:air` | `minecraft:air` | ✓ |
| 27 | block (5, 2, 0) | `minecraft:stone` | `minecraft:stone` | ✓ |
| 27 | block (5, 2, 1) | `minecraft:air` | `minecraft:air` | ✓ |
| 27 | block (5, 2, 2) | `minecraft:air` | `minecraft:air` | ✓ |
| 27 | block (5, 2, 3) | `minecraft:air` | `minecraft:air` | ✓ |

#### `clockwork_24_hour_dial`: MATCH (8/8)

The same clock on its 24-hour dial (ScrollValue 2) at 18:00 (day time 12000).


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 10 | hour angle +10 | `21.599998` | `21.599998` | ✓ |
| 100 | hour angle +100 | `90.0` | `90.0` | ✓ |
| 100 | minute angle +100 | `0.0` | `0.0` | ✓ |
| 105 | block (2, 1, 1) | `create:andesite_casing` | `create:andesite_casing` | ✓ |
| 105 | block (2, 2, 1) | `create:white_sail[facing=south]` | `create:white_sail[facing=south]` | ✓ |
| 105 | block (2, 0, 1) | `minecraft:air` | `minecraft:air` | ✓ |
| 105 | block (1, 1, 1) | `minecraft:air` | `minecraft:air` | ✓ |
| 105 | block (3, 1, 1) | `minecraft:air` | `minecraft:air` | ✓ |

#### `clockwork_hands_to_time`: MATCH (22/22)

Clockwork bearing facing south at 7:30 (day time 1500), 16 rpm: a casing with a sail is the hour hand, planks with two sails the minute hand; both turn to the time, then go down when the motor goes.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 10 | running +10 | `1` | `1` | ✓ |
| 10 | hour angle +10 | `21.599998` | `21.599998` | ✓ |
| 10 | minute angle +10 | `-43.199997` | `-43.199997` | ✓ |
| 10 | hour hand taken | `minecraft:air` | `minecraft:air` | ✓ |
| 10 | minute hand taken | `minecraft:air` | `minecraft:air` | ✓ |
| 100 | hour angle +100 | `150.0` | `150.0` | ✓ |
| 100 | minute angle +100 | `-180.0` | `-180.0` | ✓ |
| 105 | running after | `0` | `0` | ✓ |
| 105 | block (2, 1, 1) | `create:andesite_casing` | `create:andesite_casing` | ✓ |
| 105 | block (2, 2, 1) | `create:white_sail[facing=south]` | `create:white_sail[facing=south]` | ✓ |
| 105 | block (2, 0, 1) | `minecraft:air` | `minecraft:air` | ✓ |
| 105 | block (1, 1, 1) | `minecraft:air` | `minecraft:air` | ✓ |
| 105 | block (3, 1, 1) | `minecraft:air` | `minecraft:air` | ✓ |
| 105 | block (2, 1, 2) | `minecraft:oak_planks` | `minecraft:oak_planks` | ✓ |
| 105 | block (2, 2, 2) | `create:white_sail[facing=south]` | `create:white_sail[facing=south]` | ✓ |
| 105 | block (2, 3, 2) | `create:white_sail[facing=south]` | `create:white_sail[facing=south]` | ✓ |
| 105 | block (2, 0, 2) | `minecraft:air` | `minecraft:air` | ✓ |
| 105 | block (2, -1, 2) | `other` | `other` | ✓ |
| 105 | block (1, 1, 2) | `minecraft:air` | `minecraft:air` | ✓ |
| 105 | block (3, 1, 2) | `minecraft:air` | `minecraft:air` | ✓ |
| 105 | block (0, 1, 2) | `minecraft:air` | `minecraft:air` | ✓ |
| 105 | block (4, 1, 2) | `minecraft:air` | `minecraft:air` | ✓ |

#### `deployer_piston_paves`: MISMATCH (17/26)

A piston carries a down-facing deployer (USE) and a chest of 16 cobblestone: the deployer takes cobblestone from the chest and places it on the ground under each block it reaches.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 300 | offset +300 | `6.0` | `6.0` | ✓ |
| 300 | paved x=1 | `minecraft:air` | `minecraft:air` | ✓ |
| 300 | paved x=2 | `minecraft:cobblestone` | `minecraft:air` | **✗** |
| 300 | paved x=3 | `minecraft:cobblestone` | `minecraft:air` | **✗** |
| 300 | paved x=4 | `minecraft:cobblestone` | `minecraft:air` | **✗** |
| 300 | paved x=5 | `minecraft:cobblestone` | `minecraft:air` | **✗** |
| 300 | paved x=6 | `minecraft:cobblestone` | `minecraft:air` | **✗** |
| 300 | paved x=7 | `minecraft:cobblestone` | `minecraft:air` | **✗** |
| 300 | paved x=8 | `minecraft:cobblestone` | `minecraft:air` | **✗** |
| 300 | paved x=9 | `minecraft:air` | `minecraft:air` | ✓ |
| 300 | chest at x=1 | no block entity | no block entity | ✓ |
| 300 | deployer hand at x=2 | `None` | `None` | ✓ |
| 300 | chest at x=2 | no block entity | no block entity | ✓ |
| 300 | deployer hand at x=3 | `None` | `None` | ✓ |
| 300 | chest at x=3 | no block entity | no block entity | ✓ |
| 300 | deployer hand at x=4 | `None` | `None` | ✓ |
| 300 | chest at x=4 | no block entity | no block entity | ✓ |
| 300 | deployer hand at x=5 | `None` | `None` | ✓ |
| 300 | chest at x=5 | no block entity | no block entity | ✓ |
| 300 | deployer hand at x=6 | `None` | `None` | ✓ |
| 300 | chest at x=6 | no block entity | no block entity | ✓ |
| 300 | deployer hand at x=7 | `None` | `None` | ✓ |
| 300 | chest at x=7 | cobblestone x9 | cobblestone x15 | **✗** |
| 300 | deployer hand at x=8 | empty | count x1, id xminecraft:cobblestone | **✗** |
| 300 | chest at x=8 | no block entity | no block entity | ✓ |
| 300 | deployer hand at x=9 | `None` | `None` | ✓ |

#### `gantry_pinion_unpowered`: MATCH (14/14)

The same carriage under an unpowered shaft: the carriage moves along, its own speed stays 0.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 10 | carriage speed +10 | `None` | `None` | ✓ |
| 160 | carriage x=-1 | `other` | `other` | ✓ |
| 160 | planks x=-1 | `other` | `other` | ✓ |
| 160 | carriage x=0 | `create:gantry_carriage` | `create:gantry_carriage` | ✓ |
| 160 | planks x=0 | `minecraft:oak_planks` | `minecraft:oak_planks` | ✓ |
| 160 | carriage x=1 | `minecraft:air` | `minecraft:air` | ✓ |
| 160 | planks x=1 | `minecraft:air` | `minecraft:air` | ✓ |
| 160 | carriage x=2 | `minecraft:air` | `minecraft:air` | ✓ |
| 160 | planks x=2 | `minecraft:air` | `minecraft:air` | ✓ |
| 160 | carriage x=3 | `minecraft:air` | `minecraft:air` | ✓ |
| 160 | planks x=3 | `minecraft:air` | `minecraft:air` | ✓ |
| 160 | carriage x=4 | `minecraft:air` | `minecraft:air` | ✓ |
| 160 | planks x=4 | `minecraft:air` | `minecraft:air` | ✓ |
| 160 | carriage speed +160 at x=0 | `0.0` | `0.0` | ✓ |

#### `gantry_powered_pinion`: MATCH (4/4)

A powered gantry shaft driven at 16 rpm passes rotation through the pinion of the carriage on it (which stays put): the carriage turns.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 20 | carriage speed | `16.0` | `16.0` | ✓ |
| 20 | shaft speed | `16.0` | `16.0` | ✓ |
| 20 | carriage stays | `create:gantry_carriage` | `create:gantry_carriage` | ✓ |
| 20 | planks stay | `minecraft:oak_planks` | `minecraft:oak_planks` | ✓ |

#### `psi_piston_hopper`: MATCH (15/15)

A piston carries a chest of 10 diamonds and a portable storage interface past a standing interface over a hopper: the contraption stops at it, the hopper empties the chest into the chest below, and it goes on after the interface times out.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 40 | offset +40 | `0.0` | `0.0` | ✓ |
| 40 | interface connected +40 | `0` | `0` | ✓ |
| 100 | offset +100 | `0.0` | `0.0` | ✓ |
| 100 | hopper chest +100 | empty | empty | ✓ |
| 300 | offset +300 | `0.0` | `0.0` | ✓ |
| 300 | hopper chest +300 | empty | empty | ✓ |
| 300 | hopper +300 | empty | empty | ✓ |
| 300 | chest at x=1 | diamond x10 | diamond x10 | ✓ |
| 300 | chest at x=2 | no block entity | no block entity | ✓ |
| 300 | chest at x=3 | no block entity | no block entity | ✓ |
| 300 | chest at x=4 | no block entity | no block entity | ✓ |
| 300 | chest at x=5 | no block entity | no block entity | ✓ |
| 300 | chest at x=6 | no block entity | no block entity | ✓ |
| 300 | chest at x=7 | no block entity | no block entity | ✓ |
| 300 | chest at x=8 | no block entity | no block entity | ✓ |

<!-- /generated -->
