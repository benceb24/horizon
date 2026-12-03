# Create parity report

Create 6.0.10 on NeoForge 21.1.233 (Minecraft 1.21.1) against Horizon's Create port (`fork-mods/create`,
last changed in `94fa52d998`) on Horizon's dedicated server (26.3), built from branch `t3/create-parity`.
How it runs: [README.md](README.md). Raw results: `.local/create-parity/results/<scenario>.json` (both sides'
commands, raw command output and normalized values).

**Current state (re-run on `t3/create-cart-contraptions`): 193 of 195 compared scenarios match
(`mixing_timing`, and `deployer_sandpaper_polish`, which already differed: the deployer polishes once and its paper is gone).
New: `scenarios/carts.json` (cart assemblers and minecart contraptions, 5 scenes) all match; the moving
deployer `deployer_piston_paves` matches (the engine's fake player no longer obstructs its own placement).
Earlier: 180 of 182 on `t3/create-contraptions`; 152 of 153 on `t3/create-logistics-features`;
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
| logistics | 8 | 8 | 0 | 0 | 0 | 25/25 |
| arm_deployer | 10 | 10 | 0 | 0 | 0 | 35/35 |
| processing | 41 | 39 | 1 | 1 | 0 | 186/187 |
| fluids | 11 | 11 | 0 | 0 | 0 | 33/33 |
| actors | 9 | 9 | 0 | 0 | 0 | 181/181 |
| contraptions | 11 | 11 | 0 | 0 | 0 | 133/133 |
| belts | 11 | 11 | 0 | 0 | 0 | 39/39 |
| Survival progression: sand paper, sequenced assembly, stonecutting saws, fan catalysts and depots, valves | 8 | 7 | 1 | 0 | 0 | 19/21 |
| tunnels_filters | 10 | 10 | 0 | 0 | 0 | 28/28 |
| breaking | 19 | 19 | 0 | 0 | 0 | 19/19 |
| carts | 5 | 5 | 0 | 0 | 0 | 20/20 |
| contraptions_more | 10 | 10 | 0 | 0 | 0 | 202/202 |
| kinetics | 37 | 36 | 0 | 1 | 0 | 97/98 |
| hose | 3 | 3 | 0 | 0 | 0 | 9/9 |
| fluid_controls | 3 | 3 | 0 | 0 | 0 | 6/6 |
| steam | 1 | 1 | 0 | 0 | 0 | 10/10 |

### logistics

#### `andesite_tunnel_splits`: MATCH (4/4)

Andesite tunnel at a cross junction (depots on both sides): a stack of 5 entering it leaves one item on each depot, the rest ride on.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 203 | south depot | iron_ingot x1 | iron_ingot x1 | ✓ |
| 203 | north depot | iron_ingot x1 | iron_ingot x1 | ✓ |
| 203 | end depot | iron_ingot x3 | iron_ingot x3 | ✓ |
| 203 | tunnel shape | `create:andesite_tunnel[shape=cross]` | `create:andesite_tunnel[shape=cross]` | ✓ |

#### `belt_funnel_blocking_end`: MATCH (5/5)

Brass belt funnel facing against the belt (retracted) on its last part: items stop under it and go into the chest; a full chest holds them there.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 83 | chest | empty | empty | ✓ |
| 83 | belt | iron_ingot x3 @3.1 | iron_ingot x3 @3.07 | ✓ |
| 163 | belt with a full chest | iron_ingot x1 @3.1; iron_ingot x3 @4.5 | iron_ingot x1 @3.07; iron_ingot x3 @4.5 | ✓ |
| 163 | chest at the end | stone x1728 | stone x1728 | ✓ |
| 163 | loose items | empty | empty | ✓ |

#### `belt_funnel_pulls_into_chest`: MATCH (2/2)

Andesite belt funnel across the belt (pulling) over its middle part takes what passes into the chest behind it.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 63 | chest | empty | empty | ✓ |
| 63 | belt | iron_ingot x5 @2.44 | iron_ingot x5 @2.4 | ✓ |

#### `belt_funnel_pushes_onto_belt`: MATCH (4/4)

Andesite belt funnel (pushing) puts the chest's items onto the belt one every 8 ticks; they ride to a depot.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 20 | belt +20 | iron_ingot x1 @2.07 | iron_ingot x1 @2.07 | ✓ |
| 20 | chest +20 | iron_ingot x2 | iron_ingot x2 | ✓ |
| 320 | depot | iron_ingot x1 | iron_ingot x1 | ✓ |
| 320 | chest | empty | empty | ✓ |

#### `vault_hopper_fills_controller`: MATCH (3/3)

A hopper over the far end of a 3-long vault puts its items into the structure's first slots, the controller's (one inventory). The hopper is filled once the structure stands (the port forms structures after the level's block entities tick, Create in the vault's own tick: a hopper placed full beside a new vault can hand one item to the part before).


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 65 | controller | empty | empty | ✓ |
| 65 | far end | empty | empty | ✓ |
| 65 | hopper | empty | empty | ✓ |

#### `vault_split_on_break`: MATCH (2/2)

Breaking the middle of a 3-long vault leaves two single vaults.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 20 | west length | `1` | `1` | ✓ |
| 20 | east length | `1` | `1` | ✓ |

#### `vaults_join_along_x`: MATCH (2/2)

Three item vaults in a row along x form one structure 1 wide and 3 long, led by the west one.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 10 | length | `3` | `3` | ✓ |
| 10 | width | `1` | `1` | ✓ |

#### `vaults_two_wide`: MATCH (3/3)

A 4x2x2 block of vaults along x: 2 wide, 4 long, not `large` (that is 3 wide).


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 10 | length | `4` | `4` | ✓ |
| 10 | width | `2` | `2` | ✓ |
| 10 | large | `create:item_vault[large=false]` | `create:item_vault[large=false]` | ✓ |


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


### processing

#### `basin_accepts_thrown_items`: MATCH (2/2)

Items thrown into a basin go in.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 30 | basin | andesite x5 | andesite x5 | ✓ |
| 30 | item entities | empty | empty | ✓ |

#### `basin_break_drops_contents`: MATCH (1/1)

Breaking a basin drops the basin and its items.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 35 | drops | basin x1, andesite x5 | basin x1, andesite x5 | ✓ |

#### `blaze_burner_states`: MATCH (2/2)

Blaze burner block states Create uses (blaze=none/smouldering/kindled/seething/fading) and whether a fueled burner ticks down.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 20 | heat state | `create:blaze_burner[blaze=kindled]` | `create:blaze_burner[blaze=kindled]` | ✓ |
| 20 | burn time left | `9980` | `9980` | ✓ |

#### `compacting_crafting_nuggets`: MATCH (1/1)

A press over a basin compacts nine iron nuggets with the crafting recipe (`canCompress`: 9 of one ingredient).


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 300 | basin | iron_ingot x1 | iron_ingot x1 | ✓ |

#### `compacting_not_enough`: MATCH (1/1)

Eight snow blocks: not enough for the recipe.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 300 | basin | snow_block x8 | snow_block x8 | ✓ |

#### `compacting_snow_to_ice`: MATCH (6/6)

Press over a basin compacts nine snow blocks into ice.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 20 | basin @20 | snow_block x9 | snow_block x9 | ✓ |
| 60 | basin @60 | snow_block x9 | snow_block x9 | ✓ |
| 100 | basin @100 | ice x1 | ice x1 | ✓ |
| 140 | basin @140 | ice x1 | ice x1 | ✓ |
| 200 | basin @200 | ice x1 | ice x1 | ✓ |
| 300 | basin @300 | ice x1 | ice x1 | ✓ |

#### `depot_accepts_dropped_item`: MATCH (2/2)

An item dropped onto an empty depot goes into it (Create: DepotBlock.updateEntityAfterFallOn).


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 20 | depot | iron_ingot x3 | iron_ingot x3 | ✓ |
| 20 | item entities | empty | empty | ✓ |

#### `depot_break_drops_contents`: MATCH (1/1)

Breaking a depot drops the depot and what it holds.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 25 | drops | depot x1, iron_ingot x5 | depot x1, iron_ingot x5 | ✓ |

#### `fan_blasting_lava_beef`: MATCH (3/3)

Fan at 64 rpm through a lava source; raw beef 5.5 blocks out, past the lava's spread, held in the stream by a stone wall: blasting on food.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 60 | items @60 | beef x2 | beef x2 | ✓ |
| 260 | items @260 | empty | empty | ✓ |
| 260 | where | empty | empty | ✓ |

#### `fan_blasting_raw_iron`: MATCH (4/4)

Fan through a kindled blaze burner: raw iron -> iron ingot.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 60 | items near the stream @60 | raw_iron x2 | raw_iron x2 | ✓ |
| 160 | items near the stream @160 | iron_ingot x2 | iron_ingot x2 | ✓ |
| 320 | items near the stream @320 | iron_ingot x2 | iron_ingot x2 | ✓ |
| 320 | where | iron_ingot x2 @6.2,0.0,0.5 | iron_ingot x2 @6.1,0.0,0.5 | ✓ |

#### `fan_haunting_potato`: MATCH (4/4)

Fan through soul fire: potato -> poisonous potato.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 60 | items near the stream @60 | potato x2 | potato x2 | ✓ |
| 160 | items near the stream @160 | poisonous_potato x2 | poisonous_potato x2 | ✓ |
| 320 | items near the stream @320 | poisonous_potato x2 | poisonous_potato x2 | ✓ |
| 320 | where | poisonous_potato x2 @6.2,0.0,0.5 | poisonous_potato x2 @6.1,0.0,0.5 | ✓ |

#### `fan_no_catalyst_push`: MATCH (3/3)

Fan with nothing in front: items are only pushed (Create pushes entities in the air current).


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 20 | items near the stream @20 | stone x1 | stone x1 | ✓ |
| 40 | items near the stream @40 | stone x1 | stone x1 | ✓ |
| 40 | where | stone x1 @4.9,0.0,0.5 | stone x1 @4.9,0.0,0.5 | ✓ |

#### `fan_out_of_reach`: MATCH (1/1)

Campfire catalyst, beef 8 blocks out (16 rpm reach is about 4): not processed.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 300 | items far out | beef x1 | beef x1 | ✓ |

#### `fan_reversed_pull`: MATCH (2/2)

Fan at -16 rpm pulls air: items in front of the campfire still smoked?


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 300 | items | beef x1 | beef x1 | ✓ |
| 300 | where | beef x1 @3.1,0.0,0.5 | beef x1 @3.1,0.0,0.5 | ✓ |

#### `fan_smoking_beef`: MATCH (4/4)

Fan through a lit campfire: raw beef -> cooked beef.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 60 | items near the stream @60 | beef x3 | beef x3 | ✓ |
| 160 | items near the stream @160 | cooked_beef x3 | cooked_beef x3 | ✓ |
| 320 | items near the stream @320 | cooked_beef x3 | cooked_beef x3 | ✓ |
| 320 | where | cooked_beef x3 @6.2,0.0,0.5 | cooked_beef x3 @6.1,0.0,0.5 | ✓ |

#### `fan_vertical_up`: MATCH (1/1)

Fan facing up blows items upward through a campfire? (catalyst below the items).

- command refused on **oracle**: `setblock 0 -57 0 minecraft:air` → `Could not set the block`
- command refused on **horizon**: `setblock 0 -57 0 minecraft:air` → `Could not set the block`

| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 200 | items around | white_wool x1 | white_wool x1 | ✓ |

#### `fan_washing_magma`: MATCH (4/4)

Fan at 128 rpm (reach about 11.5) through a water source; items 9.5 blocks out, past the water's spread: fan at 128 rpm through a water source, a stone wall 9 blocks out keeps the items (pushed by the air and the water) inside the stream.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 60 | items @60 | magma_block x2 | magma_block x2 | ✓ |
| 180 | items @180 | obsidian x2 | obsidian x2 | ✓ |
| 340 | items @340 | obsidian x2 | obsidian x2 | ✓ |
| 340 | where | obsidian x2 @9.9,0.0,0.5 | obsidian x2 @9.9,0.0,0.5 | ✓ |

#### `fan_washing_wool`: MATCH (4/4)

Fan at 128 rpm (reach about 11.5) through a water source; items 9.5 blocks out, past the water's spread: fan at 128 rpm through a water source, a stone wall 9 blocks out keeps the items (pushed by the air and the water) inside the stream.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 60 | items @60 | red_wool x2 | red_wool x2 | ✓ |
| 180 | items @180 | white_wool x2 | white_wool x2 | ✓ |
| 340 | items @340 | white_wool x2 | white_wool x2 | ✓ |
| 340 | where | white_wool x2 @9.9,0.0,0.5 | white_wool x2 @9.9,0.0,0.5 | ✓ |

#### `millstone_128rpm`: MATCH (6/6)

Millstone at 128 rpm: faster milling.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 20 | millstone @20 | cobblestone x4 | cobblestone x4 | ✓ |
| 40 | millstone @40 | cobblestone x3, gravel x1 | cobblestone x3, gravel x1 | ✓ |
| 60 | millstone @60 | cobblestone x3, gravel x1 | cobblestone x3, gravel x1 | ✓ |
| 80 | millstone @80 | cobblestone x2, gravel x2 | cobblestone x2, gravel x2 | ✓ |
| 120 | millstone @120 | cobblestone x1, gravel x3 | cobblestone x1, gravel x3 | ✓ |
| 160 | millstone @160 | gravel x4 | gravel x4 | ✓ |

#### `millstone_cobblestone`: MATCH (8/8)

Millstone at 16 rpm: cobblestone -> gravel (processing_time 250).


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 20 | millstone @20 | cobblestone x2 | cobblestone x2 | ✓ |
| 100 | millstone @100 | cobblestone x2 | cobblestone x2 | ✓ |
| 200 | millstone @200 | cobblestone x2 | cobblestone x2 | ✓ |
| 260 | millstone @260 | cobblestone x1, gravel x1 | cobblestone x1, gravel x1 | ✓ |
| 300 | millstone @300 | cobblestone x1, gravel x1 | cobblestone x1, gravel x1 | ✓ |
| 400 | millstone @400 | cobblestone x1, gravel x1 | cobblestone x1, gravel x1 | ✓ |
| 520 | millstone @520 | gravel x2 | gravel x2 | ✓ |
| 600 | millstone @600 | gravel x2 | gravel x2 | ✓ |

#### `millstone_timing`: MATCH (30/30)

Millstone at 128 rpm with 2 cobblestone, sampled every 2 ticks: when each gravel appears.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 20 | millstone @20 | cobblestone x2 | cobblestone x2 | ✓ |
| 22 | millstone @22 | cobblestone x2 | cobblestone x2 | ✓ |
| 24 | millstone @24 | cobblestone x2 | cobblestone x2 | ✓ |
| 26 | millstone @26 | cobblestone x2 | cobblestone x2 | ✓ |
| 28 | millstone @28 | cobblestone x2 | cobblestone x2 | ✓ |
| 30 | millstone @30 | cobblestone x2 | cobblestone x2 | ✓ |
| 32 | millstone @32 | cobblestone x2 | cobblestone x2 | ✓ |
| 34 | millstone @34 | cobblestone x1, gravel x1 | cobblestone x1, gravel x1 | ✓ |
| 36 | millstone @36 | cobblestone x1, gravel x1 | cobblestone x1, gravel x1 | ✓ |
| 38 | millstone @38 | cobblestone x1, gravel x1 | cobblestone x1, gravel x1 | ✓ |
| 40 | millstone @40 | cobblestone x1, gravel x1 | cobblestone x1, gravel x1 | ✓ |
| 42 | millstone @42 | cobblestone x1, gravel x1 | cobblestone x1, gravel x1 | ✓ |
| 44 | millstone @44 | cobblestone x1, gravel x1 | cobblestone x1, gravel x1 | ✓ |
| 46 | millstone @46 | cobblestone x1, gravel x1 | cobblestone x1, gravel x1 | ✓ |
| 48 | millstone @48 | cobblestone x1, gravel x1 | cobblestone x1, gravel x1 | ✓ |
| 50 | millstone @50 | cobblestone x1, gravel x1 | cobblestone x1, gravel x1 | ✓ |
| 52 | millstone @52 | cobblestone x1, gravel x1 | cobblestone x1, gravel x1 | ✓ |
| 54 | millstone @54 | cobblestone x1, gravel x1 | cobblestone x1, gravel x1 | ✓ |
| 56 | millstone @56 | cobblestone x1, gravel x1 | cobblestone x1, gravel x1 | ✓ |
| 58 | millstone @58 | cobblestone x1, gravel x1 | cobblestone x1, gravel x1 | ✓ |
| 60 | millstone @60 | cobblestone x1, gravel x1 | cobblestone x1, gravel x1 | ✓ |
| 62 | millstone @62 | cobblestone x1, gravel x1 | cobblestone x1, gravel x1 | ✓ |
| 64 | millstone @64 | cobblestone x1, gravel x1 | cobblestone x1, gravel x1 | ✓ |
| 66 | millstone @66 | cobblestone x1, gravel x1 | cobblestone x1, gravel x1 | ✓ |
| 68 | millstone @68 | gravel x2 | gravel x2 | ✓ |
| 70 | millstone @70 | gravel x2 | gravel x2 | ✓ |
| 72 | millstone @72 | gravel x2 | gravel x2 | ✓ |
| 74 | millstone @74 | gravel x2 | gravel x2 | ✓ |
| 76 | millstone @76 | gravel x2 | gravel x2 | ✓ |
| 78 | millstone @78 | gravel x2 | gravel x2 | ✓ |

#### `millstone_unpowered`: MATCH (2/2)

Millstone with no rotation picks items up but doesn't mill.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 300 | millstone | cobblestone x1 | cobblestone x1 | ✓ |
| 300 | left on top | empty | empty | ✓ |

#### `millstone_wheat_chance`: INFO (1/1)

Millstone: wheat -> flour with chance outputs (counts may differ by RNG).

Not a parity check: chance outputs: both sides draw from their own random source.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 1200 | millstone | wheat_flour x9, wheat x1, wheat_seeds x1 | wheat_flour x9, wheat x1, wheat_seeds x1 | ✓ |

#### `mixing_andesite_alloy`: MATCH (9/9)

Mixer over a basin: andesite + iron nugget -> andesite alloy. The mixer is a cogwheel in Create (no shaft): a y cogwheel beside it drives it. Motor at 64 rpm: Create's mixer needs at least medium speed (30 rpm).


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 20 | basin @20 | andesite x2, iron_nugget x2 | andesite x2, iron_nugget x2 | ✓ |
| 40 | basin @40 | andesite x2, iron_nugget x2 | andesite x2, iron_nugget x2 | ✓ |
| 60 | basin @60 | andesite x2, iron_nugget x2 | andesite x2, iron_nugget x2 | ✓ |
| 80 | basin @80 | andesite_alloy x1, andesite x1, iron_nugget x1 | andesite_alloy x1, andesite x1, iron_nugget x1 | ✓ |
| 100 | basin @100 | andesite_alloy x1, andesite x1, iron_nugget x1 | andesite_alloy x1, andesite x1, iron_nugget x1 | ✓ |
| 140 | basin @140 | andesite_alloy x2 | andesite_alloy x2 | ✓ |
| 200 | basin @200 | andesite_alloy x2 | andesite_alloy x2 | ✓ |
| 300 | basin @300 | andesite_alloy x2 | andesite_alloy x2 | ✓ |
| 300 | mixer | speed 64 (theor. 64), stress 256/1.04858e+06 | speed 64 (theor. 64), stress 256/1.04858e+06 | ✓ |

#### `mixing_below_medium_speed`: MATCH (2/2)

Mixer at 16 rpm: below Create's minimum (medium, 30 rpm) for the mixer, so nothing mixes.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 300 | basin | andesite x2, iron_nugget x2 | andesite x2, iron_nugget x2 | ✓ |
| 300 | mixer | speed 16 (theor. 16), stress 64/262144 | speed 16 (theor. 16), stress 64/262144 | ✓ |

#### `mixing_brass_heated`: MATCH (5/5)

Copper + zinc over a kindled blaze burner -> 2 brass. Burner lit through NBT. Motor at 64 rpm: Create's mixer needs at least medium speed (30 rpm).


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 40 | basin @40 | zinc_ingot x2, copper_ingot x2 | zinc_ingot x2, copper_ingot x2 | ✓ |
| 100 | basin @100 | brass_ingot x2, zinc_ingot x1, copper_ingot x1 | brass_ingot x2, zinc_ingot x1, copper_ingot x1 | ✓ |
| 200 | basin @200 | brass_ingot x4 | brass_ingot x4 | ✓ |
| 300 | basin @300 | brass_ingot x4 | brass_ingot x4 | ✓ |
| 300 | burner | `9700` | `9700` | ✓ |

#### `mixing_brass_unheated`: MATCH (1/1)

Copper + zinc without heat: brass needs a heated basin, nothing happens. Motor at 64 rpm: Create's mixer needs at least medium speed (30 rpm).


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 300 | basin | zinc_ingot x1, copper_ingot x1 | zinc_ingot x1, copper_ingot x1 | ✓ |

#### `mixing_shapeless_crafting`: MATCH (1/1)

Create's mixer runs shapeless crafting recipes of more than one ingredient: gunpowder, blaze powder and coal make three fire charges (64 rpm).


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 200 | basin | fire_charge x3 | fire_charge x3 | ✓ |

#### `mixing_timing`: MISMATCH (24/25)

Mixer at 64 rpm over andesite + iron nugget, sampled every 4 ticks: when each alloy appears.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 48 | basin @48 | andesite x2, iron_nugget x2 | andesite x2, iron_nugget x2 | ✓ |
| 52 | basin @52 | andesite x2, iron_nugget x2 | andesite x2, iron_nugget x2 | ✓ |
| 56 | basin @56 | andesite x2, iron_nugget x2 | andesite x2, iron_nugget x2 | ✓ |
| 60 | basin @60 | andesite x2, iron_nugget x2 | andesite x2, iron_nugget x2 | ✓ |
| 64 | basin @64 | andesite x2, iron_nugget x2 | andesite x2, iron_nugget x2 | ✓ |
| 68 | basin @68 | andesite x2, iron_nugget x2 | andesite x2, iron_nugget x2 | ✓ |
| 72 | basin @72 | andesite x2, iron_nugget x2 | andesite x2, iron_nugget x2 | ✓ |
| 76 | basin @76 | andesite_alloy x1, andesite x1, iron_nugget x1 | andesite_alloy x1, andesite x1, iron_nugget x1 | ✓ |
| 80 | basin @80 | andesite_alloy x1, andesite x1, iron_nugget x1 | andesite_alloy x1, andesite x1, iron_nugget x1 | ✓ |
| 84 | basin @84 | andesite_alloy x1, andesite x1, iron_nugget x1 | andesite_alloy x1, andesite x1, iron_nugget x1 | ✓ |
| 88 | basin @88 | andesite_alloy x1, andesite x1, iron_nugget x1 | andesite_alloy x1, andesite x1, iron_nugget x1 | ✓ |
| 92 | basin @92 | andesite_alloy x1, andesite x1, iron_nugget x1 | andesite_alloy x1, andesite x1, iron_nugget x1 | ✓ |
| 96 | basin @96 | andesite_alloy x1, andesite x1, iron_nugget x1 | andesite_alloy x1, andesite x1, iron_nugget x1 | ✓ |
| 100 | basin @100 | andesite_alloy x1, andesite x1, iron_nugget x1 | andesite_alloy x1, andesite x1, iron_nugget x1 | ✓ |
| 104 | basin @104 | andesite_alloy x1, andesite x1, iron_nugget x1 | andesite_alloy x1, andesite x1, iron_nugget x1 | ✓ |
| 108 | basin @108 | andesite_alloy x1, andesite x1, iron_nugget x1 | andesite_alloy x1, andesite x1, iron_nugget x1 | ✓ |
| 112 | basin @112 | andesite_alloy x1, andesite x1, iron_nugget x1 | andesite_alloy x1, andesite x1, iron_nugget x1 | ✓ |
| 116 | basin @116 | andesite_alloy x1, andesite x1, iron_nugget x1 | andesite_alloy x1, andesite x1, iron_nugget x1 | ✓ |
| 120 | basin @120 | andesite_alloy x1, andesite x1, iron_nugget x1 | andesite_alloy x2 | **✗** |
| 124 | basin @124 | andesite_alloy x2 | andesite_alloy x2 | ✓ |
| 128 | basin @128 | andesite_alloy x2 | andesite_alloy x2 | ✓ |
| 132 | basin @132 | andesite_alloy x2 | andesite_alloy x2 | ✓ |
| 136 | basin @136 | andesite_alloy x2 | andesite_alloy x2 | ✓ |
| 140 | basin @140 | andesite_alloy x2 | andesite_alloy x2 | ✓ |
| 144 | basin @144 | andesite_alloy x2 | andesite_alloy x2 | ✓ |

#### `mixing_unpowered`: MATCH (1/1)

Mixer with no rotation: nothing mixes.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 200 | basin | andesite x1, iron_nugget x1 | andesite x1, iron_nugget x1 | ✓ |

#### `press_depot_64rpm`: MATCH (6/6)

Press at 64 rpm: a shorter cycle.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 10 | depot @10 | iron_ingot x2 | iron_ingot x2 | ✓ |
| 20 | depot @20 | iron_sheet x1, iron_ingot x1 | iron_sheet x1, iron_ingot x1 | ✓ |
| 30 | depot @30 | iron_sheet x1, iron_ingot x1 | iron_sheet x1, iron_ingot x1 | ✓ |
| 40 | depot @40 | iron_sheet x1, iron_ingot x1 | iron_sheet x1, iron_ingot x1 | ✓ |
| 60 | depot @60 | iron_sheet x2 | iron_sheet x2 | ✓ |
| 80 | depot @80 | iron_sheet x2 | iron_sheet x2 | ✓ |

#### `press_depot_no_recipe`: MATCH (2/2)

Dirt on a pressed depot: no recipe, the press stays idle.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 200 | depot | dirt_path x1 | dirt_path x1 | ✓ |
| 200 | press running | `0` | `0` | ✓ |

#### `press_depot_one_ingot`: MATCH (8/8)

Press over a depot (16 rpm) with one iron ingot: when the sheet appears. Oracle: ingot dropped on the depot; port: put into the depot slot (`item replace`), see depot_accepts_dropped_item.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 20 | depot @20 | iron_ingot x1 | iron_ingot x1 | ✓ |
| 40 | depot @40 | iron_ingot x1 | iron_ingot x1 | ✓ |
| 60 | depot @60 | iron_ingot x1 | iron_ingot x1 | ✓ |
| 80 | depot @80 | iron_sheet x1 | iron_sheet x1 | ✓ |
| 100 | depot @100 | iron_sheet x1 | iron_sheet x1 | ✓ |
| 120 | depot @120 | iron_sheet x1 | iron_sheet x1 | ✓ |
| 160 | depot @160 | iron_sheet x1 | iron_sheet x1 | ✓ |
| 160 | press | speed 16 (theor. 16), stress 128/262144 | speed 16 (theor. 16), stress 128/262144 | ✓ |

#### `press_depot_sugar_cane`: MATCH (3/3)

Pressing sugar cane into paper (a vanilla item recipe).


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 100 | depot @100 | paper x1, sugar_cane x1 | paper x1, sugar_cane x1 | ✓ |
| 200 | depot @200 | paper x2 | paper x2 | ✓ |
| 300 | depot @300 | paper x2 | paper x2 | ✓ |

#### `press_depot_three_ingots`: MATCH (7/7)

Press over a depot with a stack of three ingots: one per cycle or all at once.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 60 | depot @60 | iron_ingot x3 | iron_ingot x3 | ✓ |
| 100 | depot @100 | iron_sheet x1, iron_ingot x2 | iron_sheet x1, iron_ingot x2 | ✓ |
| 140 | depot @140 | iron_sheet x1, iron_ingot x2 | iron_sheet x1, iron_ingot x2 | ✓ |
| 200 | depot @200 | iron_sheet x2, iron_ingot x1 | iron_sheet x2, iron_ingot x1 | ✓ |
| 260 | depot @260 | iron_sheet x2, iron_ingot x1 | iron_sheet x2, iron_ingot x1 | ✓ |
| 320 | depot @320 | iron_sheet x3 | iron_sheet x3 | ✓ |
| 400 | depot @400 | iron_sheet x3 | iron_sheet x3 | ✓ |

#### `press_depot_timing`: MATCH (11/11)

Press over a depot at 16 rpm, sampled every 4 ticks around the press stroke: the tick the sheet appears.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 40 | depot @40 | iron_ingot x1 | iron_ingot x1 | ✓ |
| 44 | depot @44 | iron_ingot x1 | iron_ingot x1 | ✓ |
| 48 | depot @48 | iron_ingot x1 | iron_ingot x1 | ✓ |
| 52 | depot @52 | iron_ingot x1 | iron_ingot x1 | ✓ |
| 56 | depot @56 | iron_ingot x1 | iron_ingot x1 | ✓ |
| 60 | depot @60 | iron_ingot x1 | iron_ingot x1 | ✓ |
| 64 | depot @64 | iron_sheet x1 | iron_sheet x1 | ✓ |
| 68 | depot @68 | iron_sheet x1 | iron_sheet x1 | ✓ |
| 72 | depot @72 | iron_sheet x1 | iron_sheet x1 | ✓ |
| 76 | depot @76 | iron_sheet x1 | iron_sheet x1 | ✓ |
| 80 | press head (Create: Running, port: Running) | `1` | `1` | ✓ |

#### `press_world_item`: MATCH (5/5)

Press over an iron ingot lying on the ground two blocks below.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 40 | ground items @40 | iron_ingot x2 | iron_ingot x2 | ✓ |
| 80 | ground items @80 | iron_ingot x2 | iron_ingot x2 | ✓ |
| 120 | ground items @120 | iron_ingot x2 | iron_ingot x2 | ✓ |
| 200 | ground items @200 | iron_ingot x2 | iron_ingot x2 | ✓ |
| 300 | ground items @300 | iron_ingot x2 | iron_ingot x2 | ✓ |

#### `press_world_item_one_below`: MATCH (2/2)

An ingot on a block right under the press (one block below): out of reach in Create?


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 100 | items on stone @100 | iron_sheet x1 | iron_sheet x1 | ✓ |
| 200 | items on stone @200 | iron_sheet x1 | iron_sheet x1 | ✓ |

#### `saw_cuts_log`: MATCH (3/3)

A saw facing up (16 rpm) strips an oak log dropped on it (`create:cutting`) and throws the result out the way its blade turns.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 20 | saw @20 | oak_log x1 | oak_log x1 | ✓ |
| 120 | items around @120 | stripped_oak_log x1 | stripped_oak_log x1 | ✓ |
| 120 | saw @120 | empty | empty | ✓ |

#### `saw_cuts_planks_stack`: MATCH (1/1)

Four stripped oak logs on the saw: each becomes six planks, all thrown out together.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 150 | items around @150 | oak_planks x12, stripped_oak_log x1 | oak_planks x12, stripped_oak_log x1 | ✓ |

#### `saw_onto_depot`: MATCH (2/2)

The saw hands its result to a depot on the side its blade turns to.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 120 | depot north | empty | empty | ✓ |
| 120 | items around | oak_log x1 | oak_log x1 | ✓ |


### fluids

#### `basin_dough_by_mixing`: MATCH (2/2)

Mixer (64 rpm) over a basin with a bucket of water and wheat flour: dough, the water used.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 200 | basin items | dough x1 | dough x1 | ✓ |
| 200 | basin fluids | empty | empty | ✓ |

#### `drain_empties_bucket`: MATCH (2/2)

A water bucket dropped onto an item drain: its water goes into the drain, the empty bucket goes on and out.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 60 | drain @60 | water x1000 | water x1000 | ✓ |
| 60 | buckets around | bucket x1 | bucket x1 | ✓ |

#### `pump_pool_into_tank`: MATCH (6/6)

A pump (16 rpm through a meshing cogwheel) pulls from an endless water pool through an open pipe end and pushes into a fluid tank: how much has arrived over time (pressure 16, transfer 8 mB a tick once the flows are complete).


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 40 | tank @40 | empty | empty | ✓ |
| 80 | tank @80 | water x296 | water x280 | ✓ |
| 160 | tank @160 | water x936 | water x920 | ✓ |
| 320 | tank @320 | water x2216 | water x2200 | ✓ |
| 320 | pump | speed -16 (theor. -16), stress 64/262144 | speed -16 (theor. -16), stress 64/262144 | ✓ |
| 320 | pool source | `minecraft:water[level=0]` | `minecraft:water[level=0]` | ✓ |

#### `pump_reversed_pushes_into_world`: MATCH (2/2)

The pump turned the other way (facing west) pushes from the tank out of the open pipe end: a water source appears there once a bucket went through.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 300 | tank @300 | water x3000 | water x3000 | ✓ |
| 300 | water placed | `minecraft:water[level=0]` | `minecraft:water[level=0]` | ✓ |

#### `pump_single_source_into_tank`: MATCH (2/2)

The same pump line with one water source (not endless): the source is taken, one bucket arrives.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 200 | tank @200 | water x1000 | water x1000 | ✓ |
| 200 | source gone | `minecraft:air` | `minecraft:air` | ✓ |

#### `spout_fills_bottle`: MATCH (3/3)

A spout two blocks over a depot holding a glass bottle, a bucket of water in the spout: the water bottle and what the spout has left.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 10 | depot @10 | glass_bottle x1 | glass_bottle x1 | ✓ |
| 40 | depot @40 | potion x1 | potion x1 | ✓ |
| 40 | spout @40 | water x750 | water x750 | ✓ |

#### `spout_honeyed_apple`: MATCH (2/2)

Create's filling recipe: an apple under a spout of honey becomes a honeyed apple (250 mB).


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 60 | depot @60 | honeyed_apple x2 | honeyed_apple x2 | ✓ |
| 60 | spout @60 | honey x500 | honey x500 | ✓ |

#### `spout_over_belt`: MATCH (4/4)

A spout over a belt's middle part fills two glass bottles riding under it, one after the other; they ride on to a depot.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 73 | belt +70 | glass_bottle x2 @2.5 | glass_bottle x2 @2.5 | ✓ |
| 273 | depot | potion x1 | potion x1 | ✓ |
| 273 | belt after | potion x1 @4.75 | potion x1 @4.75 | ✓ |
| 273 | spout | water x500 | water x500 | ✓ |

#### `tank_break_top`: MATCH (3/3)

A 1x2 tank with 12 buckets of water loses its top block: the bottom one keeps its own 8 buckets, the rest is lost.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 15 | before | water x12000 | water x12000 | ✓ |
| 25 | after | water x8000 | water x8000 | ✓ |
| 25 | height after | `1` | `1` | ✓ |

#### `tanks_square_two_by_two`: MATCH (3/3)

Four tanks in a square form one 2x2 structure with corner windows.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 10 | width | `2` | `2` | ✓ |
| 10 | nw window | `create:fluid_tank[shape=window_nw]` | `create:fluid_tank[shape=window_nw]` | ✓ |
| 10 | se window | `create:fluid_tank[shape=window_se]` | `create:fluid_tank[shape=window_se]` | ✓ |

#### `tanks_stack_into_one`: MATCH (4/4)

Two fluid tanks placed one on the other form one structure 1 wide and 2 high (the bottom one leads it).


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 10 | height | `2` | `2` | ✓ |
| 10 | width | `1` | `1` | ✓ |
| 10 | bottom state | `create:fluid_tank[bottom=true,top=false]` | `create:fluid_tank[bottom=true,top=false]` | ✓ |
| 10 | top state | `create:fluid_tank[bottom=false,top=true]` | `create:fluid_tank[bottom=false,top=true]` | ✓ |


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


### belts

#### `belt_break_middle`: MATCH (4/4)

Breaking one middle belt block: Create removes the whole belt and drops the belt and shafts at its ends.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 10 | start block | `create:shaft` | `create:shaft` | ✓ |
| 10 | end block | `create:shaft` | `create:shaft` | ✓ |
| 10 | block next to break | `minecraft:air` | `minecraft:air` | ✓ |
| 10 | drops | belt_connector x1 | belt_connector x1 | ✓ |

#### `belt_carries_item`: MATCH (6/6)

5-block belt (16 rpm) carries an iron ingot from its start onto a depot past its end.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 23 | belt items +20 | iron_ingot x1 @1.1 | iron_ingot x1 @1.07 | ✓ |
| 63 | belt items +40 | iron_ingot x1 @2.44 | iron_ingot x1 @2.4 | ✓ |
| 123 | belt items +60 | iron_ingot x1 @4.44 | iron_ingot x1 @4.4 | ✓ |
| 223 | depot after | iron_ingot x1 | iron_ingot x1 | ✓ |
| 223 | belt speed | speed -16 (theor. -16), stress 0/262144 | speed -16 (theor. -16), stress 0/262144 | ✓ |
| 223 | loose item entities | empty | empty | ✓ |

#### `belt_downward_depot`: MATCH (3/3)

Downward belt hands an item at its foot to a depot.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 33 | belt items +30 | iron_ingot x1 @1.44 | iron_ingot x1 @1.4 | ✓ |
| 183 | depot | iron_ingot x1 | iron_ingot x1 | ✓ |
| 183 | belt after | empty | empty | ✓ |

#### `belt_kinetics`: MATCH (3/3)

The belt joins the network: speed at both pulleys and the middle, stress.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 5 | start | speed 16 (theor. 16), stress 0/262144 | speed 16 (theor. 16), stress 0/262144 | ✓ |
| 5 | middle | speed 16 (theor. 16), stress 0/262144 | speed 16 (theor. 16), stress 0/262144 | ✓ |
| 5 | end | speed 16 (theor. 16), stress 0/262144 | speed 16 (theor. 16), stress 0/262144 | ✓ |

#### `belt_no_depot_rolls_off`: MATCH (2/2)

Belt with nothing past its end: the item leaves the belt.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 253 | on belt | empty | empty | ✓ |
| 253 | item entities near the belt (on the ground) | iron_ingot x1 @8.3,0.0,0.5 | iron_ingot x1 @8.3,0.0,0.5 | ✓ |

#### `belt_press`: MATCH (4/4)

Press over the middle of a belt presses each ingot passing under it; results ride on to a depot.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 103 | belt +100 | iron_ingot x2 @2.5 | iron_ingot x2 @2.5 | ✓ |
| 303 | depot +300 | iron_sheet x1 | iron_sheet x1 | ✓ |
| 603 | depot +600 | iron_sheet x1 | iron_sheet x1 | ✓ |
| 603 | belt +600 | iron_sheet x1 @4.75 | iron_sheet x1 @4.75 | ✓ |

#### `belt_reversed`: MATCH (2/2)

Motor on the other side reverses the belt: an item put near the end moves back to the start and off it.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 33 | belt items +30 | iron_ingot x1 @2.56 | iron_ingot x1 @2.6 | ✓ |
| 33 | belt speed | speed 16 (theor. 16), stress 0/262144 | speed 16 (theor. 16), stress 0/262144 | ✓ |

#### `belt_sideways_kinetics`: MATCH (3/3)

Sideways belt on vertical shafts: driven at one pulley, the other turns.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 5 | start | speed -16 (theor. -16), stress 0/262144 | speed -16 (theor. -16), stress 0/262144 | ✓ |
| 5 | end | speed -16 (theor. -16), stress 0/262144 | speed -16 (theor. -16), stress 0/262144 | ✓ |
| 5 | shaft on end | speed -16 (theor. -16), stress 0/262144 | speed -16 (theor. -16), stress 0/262144 | ✓ |

#### `belt_speed_64`: MATCH (1/1)

Belt at 64 rpm: item travel per tick.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 23 | belt items +20 | iron_ingot x1 @3.1 | iron_ingot x1 @2.97 | ✓ |

#### `belt_upward_carries`: MATCH (6/6)

A short horizontal belt feeds a 4-long upward belt (16 rpm): the item rides up and leaves the top.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 63 | feeder +60 | empty | empty | ✓ |
| 63 | slope +60 | iron_ingot x1 @0.44 | iron_ingot x1 @0.41 | ✓ |
| 103 | slope +100 | iron_ingot x1 @1.77 | iron_ingot x1 @1.74 | ✓ |
| 103 | speed at the top | speed -16 (theor. -16), stress 0/262144 | speed -16 (theor. -16), stress 0/262144 | ✓ |
| 223 | slope +220 | empty | empty | ✓ |
| 223 | items around | iron_ingot x1 @8.4,0.0,0.5 | iron_ingot x1 @8.4,0.0,0.5 | ✓ |

#### `belt_vertical_kinetics`: MATCH (5/5)

Vertical belt: driven at its bottom pulley, turns its top pulley and a shaft on it; an item dropped on it stays an entity.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 5 | bottom | speed 16 (theor. 16), stress 0/262144 | speed 16 (theor. 16), stress 0/262144 | ✓ |
| 5 | top | speed 16 (theor. 16), stress 0/262144 | speed 16 (theor. 16), stress 0/262144 | ✓ |
| 5 | shaft on top | speed 16 (theor. 16), stress 0/262144 | speed 16 (theor. 16), stress 0/262144 | ✓ |
| 45 | belt inventory | empty | empty | ✓ |
| 45 | item | iron_ingot x1 | iron_ingot x1 | ✓ |


### Survival progression: sand paper, sequenced assembly, stonecutting saws, fan catalysts and depots, valves

#### `belt_sturdy_sheet`: MATCH (3/3)

Sequenced assembly on a belt: powdered obsidian is filled with lava by a spout, then pressed twice, and arrives at the depot as a sturdy sheet.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 403 | depot | empty | empty | ✓ |
| 403 | belt | sturdy_sheet x1 @5.17 | sturdy_sheet x1 @5.14 | ✓ |
| 403 | spout | lava x500 | lava x500 | ✓ |

#### `crafters_two_by_two`: MATCH (6/6)

Four mechanical crafters facing north, arrows leading to the bottom-left one, driven by a cogwheel beside them (crafters have no shaft), each given a plank: they craft a crafting table into the chest the last one points at. (The planks are set with the crafters: Create's `data merge` reloads a kinetic block entity with speed 0.)


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 205 | chest | crafting_table x1 | crafting_table x1 | ✓ |
| 205 | last crafter | empty | empty | ✓ |
| 205 | crafter speed | speed 64 (theor. 64), stress 512/1.04858e+06 | speed 64 (theor. 64), stress 512/1.04858e+06 | ✓ |
| 205 | crafter [3, 1, 0] | empty | empty | ✓ |
| 205 | crafter [2, 2, 0] | empty | empty | ✓ |
| 205 | crafter [3, 2, 0] | empty | empty | ✓ |

#### `deployer_sandpaper_polish`: MISMATCH (0/2)

A deployer holding sand paper over a depot polishes the rose quartz on it (`create:sandpaper_polishing` comes first for sand paper in `getRecipe`); the paper wears.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 200 | depot | polished_rose_quartz x2 | polished_rose_quartz x1, rose_quartz x1 | **✗** |
| 200 | deployer | sand_paper x2 | empty | **✗** |

#### `deployer_sequenced_step`: MATCH (2/2)

The first step of the precision mechanism (`create:sequenced_assembly`): a deployer holding cogwheels turns a golden sheet on a depot into an incomplete precision mechanism.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 120 | depot | incomplete_precision_mechanism x1 | incomplete_precision_mechanism x1 | ✓ |
| 120 | deployer | cogwheel x6 | cogwheel x6 | ✓ |

#### `fan_washes_depot`: MATCH (2/2)

A fan's washing air processes the item a depot holds (`tickAffectedHandlers`).


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 60 | depot @60 | red_wool x1 | red_wool x1 | ✓ |
| 260 | depot @260 | white_wool x1 | white_wool x1 | ✓ |

#### `fan_waterlogged_washing`: MATCH (1/1)

A fan blowing through a waterlogged slab washes wool (`SplashingType.isValidAt` reads the block's fluid).


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 340 | items | white_wool x1 | white_wool x1 | ✓ |

#### `fluid_valve_opens`: MATCH (3/3)

A fluid valve turning forwards opens (`enabled`) once its pointer has turned.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 0 | valve shut | `create:fluid_valve[enabled=false]` | `create:fluid_valve[enabled=false]` | ✓ |
| 40 | valve speed | speed 64 (theor. 64), stress 0/1.04858e+06 | speed 64 (theor. 64), stress 0/1.04858e+06 | ✓ |
| 40 | valve @40 | `create:fluid_valve[enabled=true]` | `create:fluid_valve[enabled=true]` | ✓ |

#### `saw_stonecutting`: MATCH (2/2)

A saw facing up cuts smooth stone with vanilla's stonecutting recipe (`allowStonecuttingOnSaw`): smooth stone slabs.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 120 | items around | smooth_stone_slab x2 | smooth_stone_slab x2 | ✓ |
| 120 | saw | empty | empty | ✓ |


### tunnels_filters

#### `brass_funnel_amount_exact`: MATCH (2/2)

Extracting brass funnel with an exact amount of 4 takes iron 4 at a time (8 of 9), leaving the last one.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 120 | source | iron_ingot x5 | iron_ingot x5 | ✓ |
| 120 | dropped | iron_ingot x4 | iron_ingot x4 | ✓ |

#### `brass_funnel_filter_extracts`: MATCH (2/2)

Extracting brass funnel on a chest, filtered to gold: takes the gold (a whole stack up to 64) and leaves the iron.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 40 | chest | iron_ingot x5 | iron_ingot x5 | ✓ |
| 40 | dropped | gold_ingot x7 | gold_ingot x7 | ✓ |

#### `brass_tunnel_round_robin`: MATCH (4/4)

Brass tunnel in round robin: three stacks sent one after another go to the south side, the north side and on.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 283 | south depot | iron_ingot x2 | iron_ingot x2 | ✓ |
| 283 | north depot | gold_ingot x3 | gold_ingot x3 | ✓ |
| 283 | end depot | copper_ingot x4 | copper_ingot x4 | ✓ |
| 283 | tunnel | empty | empty | ✓ |

#### `brass_tunnel_split`: MATCH (4/4)

Brass tunnel (split) at a cross junction hands a stack of 6 out evenly: 2 to each side depot, 2 on along the belt.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 203 | south depot | iron_ingot x2 | iron_ingot x2 | ✓ |
| 203 | north depot | iron_ingot x2 | iron_ingot x2 | ✓ |
| 203 | end depot | iron_ingot x2 | iron_ingot x2 | ✓ |
| 203 | tunnel | empty | empty | ✓ |

#### `saw_fells_logs`: MATCH (4/4)

Sideways saw at 64 rpm cuts the bottom log of a 4-log column: the whole column drops as logs.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 20 | saw | speed -64 (theor. -64), stress 256/1.04858e+06 | speed -64 (theor. -64), stress 256/1.04858e+06 | ✓ |
| 20 | cut +20 | `minecraft:oak_log` | `minecraft:oak_log` | ✓ |
| 100 | column | `minecraft:air` | `minecraft:air` | ✓ |
| 100 | drops | oak_log x4 | oak_log x4 | ✓ |

#### `saw_fells_tree_with_leaves`: MATCH (4/4)

Sideways saw fells a log column and the leaves its logs hold (distance 1 and 2), not leaves of another tree.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 120 | top leaf | `minecraft:air` | `minecraft:air` | ✓ |
| 120 | far leaf | `minecraft:air` | `minecraft:air` | ✓ |
| 120 | other tree | `minecraft:oak_leaves` | `minecraft:oak_leaves` | ✓ |
| 120 | trunk top | `minecraft:air` | `minecraft:air` | ✓ |

#### `saw_ignores_stone`: MATCH (1/1)

A sideways saw doesn't cut stone.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 100 | stone | `minecraft:stone` | `minecraft:stone` | ✓ |

#### `saw_recipe_filter`: MATCH (3/3)

An upward saw with a filter (`forRecipes`, `outputMatchesFilter`) cuts oak planks only into the recipe whose result the filter names: slabs, not the first of the nine planks recipes.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 20 | saw @20 | oak_planks x1, oak_slab x1 | oak_planks x1, oak_slab x1 | ✓ |
| 160 | items around @160 | oak_slab x4 | oak_slab x4 | ✓ |
| 160 | saw @160 | oak_slab x1 | oak_slab x1 | ✓ |

#### `smart_chute_filter`: MATCH (2/2)

Smart chute filtered to gold between two chests passes the gold only.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 60 | top | iron_ingot x5 | iron_ingot x5 | ✓ |
| 60 | bottom | gold_ingot x7 | gold_ingot x7 | ✓ |

#### `smart_chute_powered`: MATCH (2/2)

A powered smart chute takes nothing.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 60 | top | iron_ingot x5 | iron_ingot x5 | ✓ |
| 60 | bottom | empty | empty | ✓ |


### breaking

#### `break_andesite_encased_cogwheel`: MATCH (1/1)

`setblock ... destroy` of create:andesite_encased_cogwheel[axis=x]: what it drops.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 5 | drops | cogwheel x1 | cogwheel x1 | ✓ |

#### `break_andesite_encased_shaft`: MATCH (1/1)

`setblock ... destroy` of create:andesite_encased_shaft[axis=x]: what it drops.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 5 | drops | shaft x1 | shaft x1 | ✓ |

#### `break_basin`: MATCH (1/1)

`setblock ... destroy` of create:basin: what it drops.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 5 | drops | basin x1 | basin x1 | ✓ |

#### `break_blaze_burner`: MATCH (1/1)

`setblock ... destroy` of create:blaze_burner: what it drops.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 5 | drops | empty_blaze_burner x1 | empty_blaze_burner x1 | ✓ |

#### `break_blaze_burner_lit`: MATCH (1/1)

Breaking a kindled blaze burner.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 5 | drops | blaze_burner x1 | blaze_burner x1 | ✓ |

#### `break_clutch`: MATCH (1/1)

`setblock ... destroy` of create:clutch[axis=x]: what it drops.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 5 | drops | clutch x1 | clutch x1 | ✓ |

#### `break_cogwheel`: MATCH (1/1)

`setblock ... destroy` of create:cogwheel[axis=x]: what it drops.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 5 | drops | cogwheel x1 | cogwheel x1 | ✓ |

#### `break_creative_motor`: MATCH (1/1)

`setblock ... destroy` of create:creative_motor[facing=up]: what it drops.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 5 | drops | creative_motor x1 | creative_motor x1 | ✓ |

#### `break_depot`: MATCH (1/1)

`setblock ... destroy` of create:depot: what it drops.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 5 | drops | depot x1 | depot x1 | ✓ |

#### `break_encased_fan`: MATCH (1/1)

`setblock ... destroy` of create:encased_fan[facing=up]: what it drops.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 5 | drops | encased_fan x1 | encased_fan x1 | ✓ |

#### `break_gearbox`: MATCH (1/1)

`setblock ... destroy` of create:gearbox[axis=y]: what it drops.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 5 | drops | gearbox x1 | gearbox x1 | ✓ |

#### `break_gearshift`: MATCH (1/1)

`setblock ... destroy` of create:gearshift[axis=x]: what it drops.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 5 | drops | gearshift x1 | gearshift x1 | ✓ |

#### `break_hand_crank`: MATCH (1/1)

`setblock ... destroy` of create:hand_crank[facing=up]: what it drops.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 5 | drops | hand_crank x1 | hand_crank x1 | ✓ |

#### `break_large_cogwheel`: MATCH (1/1)

`setblock ... destroy` of create:large_cogwheel[axis=x]: what it drops.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 5 | drops | large_cogwheel x1 | large_cogwheel x1 | ✓ |

#### `break_mechanical_mixer`: MATCH (1/1)

`setblock ... destroy` of create:mechanical_mixer: what it drops.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 5 | drops | mechanical_mixer x1 | mechanical_mixer x1 | ✓ |

#### `break_mechanical_press`: MATCH (1/1)

`setblock ... destroy` of create:mechanical_press[facing=east]: what it drops.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 5 | drops | mechanical_press x1 | mechanical_press x1 | ✓ |

#### `break_millstone`: MATCH (1/1)

`setblock ... destroy` of create:millstone: what it drops.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 5 | drops | millstone x1 | millstone x1 | ✓ |

#### `break_shaft`: MATCH (1/1)

`setblock ... destroy` of create:shaft[axis=x]: what it drops.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 5 | drops | shaft x1 | shaft x1 | ✓ |

#### `break_water_wheel`: MATCH (1/1)

`setblock ... destroy` of create:water_wheel[facing=up]: what it drops.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 5 | drops | water_wheel x1 | water_wheel x1 | ✓ |


### carts

#### `cart_assembles_and_turns`: MATCH (5/5)

A cart running east over a powered regular cart assembler takes the furnace on it; an unpowered regular assembler at x=8 pointing the other way (backwards) puts it down there, turned half round.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 2 | furnace taken | `minecraft:air` | `minecraft:air` | ✓ |
| 82 | start empty | `minecraft:air` | `minecraft:air` | ✓ |
| 82 | put down at x=8 | `minecraft:furnace[facing=south]` | `minecraft:furnace[facing=south]` | ✓ |
| 82 | nothing at x=9 | `minecraft:air` | `minecraft:air` | ✓ |
| 82 | nothing at x=7 | `minecraft:air` | `minecraft:air` | ✓ |

#### `cart_brakes_and_puts_down`: MATCH (3/3)

The same cart reaching an unpowered powered-rail assembler (DISASSEMBLE_BRAKE) at x=6: an andesite casing with a torch on it is put down there.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 80 | casing at x=6 | `create:andesite_casing` | `create:andesite_casing` | ✓ |
| 80 | torch at x=6 | `minecraft:torch` | `minecraft:torch` | ✓ |
| 80 | nothing left at start | `minecraft:air` | `minecraft:air` | ✓ |

#### `cart_drill_breaks_on_the_way`: MATCH (4/4)

Both assemblers point east (backwards): a cart carries planks, slime on them and an east-facing drill stuck to the slime, facing the way it runs; stone stands in the drill's way at x=4: the drill breaks it (the cart waits), and the contraption is put down at x=10.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 300 | stone in the way | `minecraft:air` | `minecraft:air` | ✓ |
| 300 | planks at x=10 | `minecraft:oak_planks` | `minecraft:oak_planks` | ✓ |
| 300 | slime at x=10 | `minecraft:slime_block` | `minecraft:slime_block` | ✓ |
| 300 | drill at x=11 | `create:mechanical_drill[facing=east]` | `create:mechanical_drill[facing=east]` | ✓ |

#### `cart_drill_trails_behind`: MATCH (4/4)

The same, but both assemblers point west (the default): the contraption turns half round to face west while the cart runs east, so the drill trails and the stone stays; put down unturned at x=10.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 300 | stone in the way | `minecraft:stone` | `minecraft:stone` | ✓ |
| 300 | planks at x=10 | `minecraft:oak_planks` | `minecraft:oak_planks` | ✓ |
| 300 | slime at x=10 | `minecraft:slime_block` | `minecraft:slime_block` | ✓ |
| 300 | drill at x=11 | `create:mechanical_drill[facing=east]` | `create:mechanical_drill[facing=east]` | ✓ |

#### `cart_rotation_locked`: MATCH (4/4)

As cart_drill_trails_behind, but the first assembler's movement mode is rotation locked (ScrollValue 2): the contraption keeps its turn, the drill leads and breaks the stone.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 300 | stone in the way | `minecraft:air` | `minecraft:air` | ✓ |
| 300 | planks at x=10 | `minecraft:oak_planks` | `minecraft:oak_planks` | ✓ |
| 300 | slime at x=10 | `minecraft:slime_block` | `minecraft:slime_block` | ✓ |
| 300 | drill at x=11 | `create:mechanical_drill[facing=east]` | `create:mechanical_drill[facing=east]` | ✓ |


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

#### `deployer_piston_paves`: MATCH (26/26)

A piston carries a down-facing deployer (USE) and a chest of 16 cobblestone: the deployer takes cobblestone from the chest and places it on the ground under each block it reaches.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 300 | offset +300 | `6.0` | `6.0` | ✓ |
| 300 | paved x=1 | `minecraft:air` | `minecraft:air` | ✓ |
| 300 | paved x=2 | `minecraft:cobblestone` | `minecraft:cobblestone` | ✓ |
| 300 | paved x=3 | `minecraft:cobblestone` | `minecraft:cobblestone` | ✓ |
| 300 | paved x=4 | `minecraft:cobblestone` | `minecraft:cobblestone` | ✓ |
| 300 | paved x=5 | `minecraft:cobblestone` | `minecraft:cobblestone` | ✓ |
| 300 | paved x=6 | `minecraft:cobblestone` | `minecraft:cobblestone` | ✓ |
| 300 | paved x=7 | `minecraft:cobblestone` | `minecraft:cobblestone` | ✓ |
| 300 | paved x=8 | `minecraft:cobblestone` | `minecraft:cobblestone` | ✓ |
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
| 300 | chest at x=7 | cobblestone x9 | cobblestone x9 | ✓ |
| 300 | deployer hand at x=8 | empty | empty | ✓ |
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


### kinetics

#### `clutch`: MATCH (5/5)

Clutch passes rotation unpowered and cuts it when powered (redstone block), then reconnects.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 5 | after, unpowered | speed 16 (theor. 16), stress 0/262144 | speed 16 (theor. 16), stress 0/262144 | ✓ |
| 10 | clutch state powered | `create:clutch[powered=true]` | `create:clutch[powered=true]` | ✓ |
| 10 | after, powered | speed 0 (theor. 0), stress 0/0 | speed 0 (theor. 0), stress 0/0 | ✓ |
| 10 | before, powered | speed 16 (theor. 16), stress 0/262144 | speed 16 (theor. 16), stress 0/262144 | ✓ |
| 15 | after, unpowered again | speed 16 (theor. 16), stress 0/262144 | speed 16 (theor. 16), stress 0/262144 | ✓ |

#### `cogwheel_mesh`: MATCH (5/5)

Small cogwheels meshing side by side turn the other way; a shaft through a cog keeps its speed.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 5 | driven cog | speed 16 (theor. 16), stress 0/262144 | speed 16 (theor. 16), stress 0/262144 | ✓ |
| 5 | cog above | speed -16 (theor. -16), stress 0/262144 | speed -16 (theor. -16), stress 0/262144 | ✓ |
| 5 | cog beside that | speed 16 (theor. 16), stress 0/262144 | speed 16 (theor. 16), stress 0/262144 | ✓ |
| 5 | shaft off 3rd cog | speed 16 (theor. 16), stress 0/262144 | speed 16 (theor. 16), stress 0/262144 | ✓ |
| 5 | shaft through 1st cog | speed 16 (theor. 16), stress 0/262144 | speed 16 (theor. 16), stress 0/262144 | ✓ |

#### `cogwheel_vertical`: MATCH (3/3)

Cogwheels on a vertical axis.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 5 | cog 1 | speed 16 (theor. 16), stress 0/262144 | speed 16 (theor. 16), stress 0/262144 | ✓ |
| 5 | cog 2 | speed -16 (theor. -16), stress 0/262144 | speed -16 (theor. -16), stress 0/262144 | ✓ |
| 5 | cog 3 | speed 16 (theor. 16), stress 0/262144 | speed 16 (theor. 16), stress 0/262144 | ✓ |

#### `encased_cogwheel`: MATCH (3/3)

Encased cogwheel with a shaft side, meshing with an encased cog next to it.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 5 | encased cog | speed 16 (theor. 16), stress 0/262144 | speed 16 (theor. 16), stress 0/262144 | ✓ |
| 5 | encased cog above | speed -16 (theor. -16), stress 0/262144 | speed -16 (theor. -16), stress 0/262144 | ✓ |
| 5 | open cog beside | speed -16 (theor. -16), stress 0/262144 | speed -16 (theor. -16), stress 0/262144 | ✓ |

#### `encased_shaft`: MATCH (2/2)

Andesite encased shaft passes rotation like a shaft.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 5 | encased | speed 16 (theor. 16), stress 0/262144 | speed 16 (theor. 16), stress 0/262144 | ✓ |
| 5 | shaft after | speed 16 (theor. 16), stress 0/262144 | speed 16 (theor. 16), stress 0/262144 | ✓ |

#### `gear_loop_conflict`: MATCH (4/4)

Four cogs in a square: an odd loop can't turn consistently.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 10 | cog a | `create:cogwheel` | `create:cogwheel` | ✓ |
| 10 | cog b | `create:cogwheel` | `create:cogwheel` | ✓ |
| 10 | cog c | `create:cogwheel` | `create:cogwheel` | ✓ |
| 10 | large d | `create:large_cogwheel` | `create:large_cogwheel` | ✓ |

#### `gearbox_axis_y`: MATCH (5/5)

Gearbox (axis y) fed along x: straight through reverses, the corners turn.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 5 | gearbox | speed 16 (theor. 16), stress 0/262144 | speed 16 (theor. 16), stress 0/262144 | ✓ |
| 5 | out east | speed -16 (theor. -16), stress 0/262144 | speed -16 (theor. -16), stress 0/262144 | ✓ |
| 5 | out south | speed 16 (theor. 16), stress 0/262144 | speed 16 (theor. 16), stress 0/262144 | ✓ |
| 5 | out north | speed -16 (theor. -16), stress 0/262144 | speed -16 (theor. -16), stress 0/262144 | ✓ |
| 5 | shaft on gearbox axis | speed 0 (theor. 0), stress 0/0 | speed 0 (theor. 0), stress 0/0 | ✓ |

#### `gearbox_axis_z`: MATCH (2/2)

Gearbox (axis z) fed along x: outputs east, up and down.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 5 | out east | speed -16 (theor. -16), stress 0/262144 | speed -16 (theor. -16), stress 0/262144 | ✓ |
| 5 | out up | speed 16 (theor. 16), stress 0/262144 | speed 16 (theor. 16), stress 0/262144 | ✓ |

#### `gearshift`: MATCH (4/4)

Gearshift passes rotation unpowered and reverses it when powered.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 5 | after, unpowered | speed 16 (theor. 16), stress 0/262144 | speed 16 (theor. 16), stress 0/262144 | ✓ |
| 10 | gearshift state | `create:gearshift[powered=true]` | `create:gearshift[powered=true]` | ✓ |
| 10 | after, powered | speed -16 (theor. -16), stress 0/262144 | speed -16 (theor. -16), stress 0/262144 | ✓ |
| 15 | after, unpowered again | speed 16 (theor. 16), stress 0/262144 | speed 16 (theor. 16), stress 0/262144 | ✓ |

#### `hand_crank_by_nbt`: INFO (0/1)

A crank set turning through NBT (InUse). Create only starts a crank from a player's click, so the oracle stays still; shows what the port does with the same data.

Not a parity check: Create turns a crank only from a player's click; the oracle stays still by design.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 2 | crank | speed 0 (theor. 0), stress 0/0 | speed 32 (theor. 32), stress 0/256 | **✗** |

#### `large_to_large`: MATCH (2/2)

Two large cogs at right angles (x and z axes), on both diagonals.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 5 | z large cog | speed 16 (theor. 16), stress 0/262144 | speed 16 (theor. 16), stress 0/262144 | ✓ |
| 5 | shaft off it | speed 16 (theor. 16), stress 0/262144 | speed 16 (theor. 16), stress 0/262144 | ✓ |

#### `large_to_large_other_diagonal`: MATCH (1/1)

Large cogs at right angles, the other diagonal (sign check).


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 5 | z large cog | speed -16 (theor. -16), stress 0/262144 | speed -16 (theor. -16), stress 0/262144 | ✓ |

#### `large_to_small`: MATCH (2/2)

Large cog driving a small cog diagonally (double speed).


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 5 | small cog | speed -32 (theor. -32), stress 0/262144 | speed -32 (theor. -32), stress 0/262144 | ✓ |
| 5 | shaft off small | speed -32 (theor. -32), stress 0/262144 | speed -32 (theor. -32), stress 0/262144 | ✓ |

#### `large_water_wheel_place`: MATCH (3/3)

setblock of a large water wheel: Create adds its 3x3 structure blocks.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 5 | block above | `create:water_wheel_structure` | `create:water_wheel_structure` | ✓ |
| 5 | block below | `create:water_wheel_structure` | `create:water_wheel_structure` | ✓ |
| 5 | block diagonal | `create:water_wheel_structure` | `create:water_wheel_structure` | ✓ |

#### `motor_down`: MATCH (1/1)

Motor facing down.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 5 | shaft bottom | speed -16 (theor. -16), stress 0/262144 | speed -16 (theor. -16), stress 0/262144 | ✓ |

#### `motor_line_east`: MATCH (4/4)

Creative motor facing east drives four x shafts.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 5 | motor | speed 16 (theor. 16), stress 0/262144 | speed 16 (theor. 16), stress 0/262144 | ✓ |
| 5 | shaft 1 | speed 16 (theor. 16), stress 0/262144 | speed 16 (theor. 16), stress 0/262144 | ✓ |
| 5 | shaft 4 | speed 16 (theor. 16), stress 0/262144 | speed 16 (theor. 16), stress 0/262144 | ✓ |
| 45 | shaft 4 later | speed 16 (theor. 16), stress 0/262144 | speed 16 (theor. 16), stress 0/262144 | ✓ |

#### `motor_line_west`: MATCH (2/2)

Motor facing west: the speed's sign follows the facing's axis direction.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 5 | motor | speed -16 (theor. -16), stress 0/262144 | speed -16 (theor. -16), stress 0/262144 | ✓ |
| 5 | shaft 1 | speed -16 (theor. -16), stress 0/262144 | speed -16 (theor. -16), stress 0/262144 | ✓ |

#### `motor_north`: MATCH (1/1)

Motor facing north drives z shafts.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 5 | shaft 1 | speed -16 (theor. -16), stress 0/262144 | speed -16 (theor. -16), stress 0/262144 | ✓ |

#### `motor_south`: MATCH (1/1)

Motor facing south drives z shafts.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 5 | shaft 3 | speed 16 (theor. 16), stress 0/262144 | speed 16 (theor. 16), stress 0/262144 | ✓ |

#### `motor_speed_64`: MATCH (2/2)

Motor set to 64 rpm through its block entity.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 5 | motor | speed 64 (theor. 64), stress 0/1.04858e+06 | speed 64 (theor. 64), stress 0/1.04858e+06 | ✓ |
| 5 | shaft 3 | speed 64 (theor. 64), stress 0/1.04858e+06 | speed 64 (theor. 64), stress 0/1.04858e+06 | ✓ |

#### `motor_speed_negative`: MATCH (1/1)

Motor set to -128 rpm.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 5 | shaft 3 | speed -128 (theor. -128), stress 0/2.09715e+06 | speed -128 (theor. -128), stress 0/2.09715e+06 | ✓ |

#### `motor_up`: MATCH (1/1)

Motor facing up drives a vertical shaft column.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 5 | shaft top | speed 16 (theor. 16), stress 0/262144 | speed 16 (theor. 16), stress 0/262144 | ✓ |

#### `opposed_motors_break`: MATCH (8/8)

Two motors facing each other on one shaft line (+16 against -16).


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 10 | motor west speed | speed 16 (theor. 16), stress 0/524288 | speed 16 (theor. 16), stress 0/524288 | ✓ |
| 10 | shaft 2 speed | speed 16 (theor. 16), stress 0/524288 | speed 16 (theor. 16), stress 0/524288 | ✓ |
| 10 | shaft 1 | `create:shaft` | `create:shaft` | ✓ |
| 10 | shaft 2 | `create:shaft` | `create:shaft` | ✓ |
| 10 | shaft 3 | `create:shaft` | `create:shaft` | ✓ |
| 10 | motor east | `create:creative_motor` | `create:creative_motor` | ✓ |
| 10 | motor west | `create:creative_motor` | `create:creative_motor` | ✓ |
| 10 | drops | empty | empty | ✓ |

#### `overspeed_breaks`: MATCH (4/4)

A 256 rpm motor through large->small cogs (512 rpm): Create breaks the fast block.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 10 | small cog | `create:cogwheel` | `create:cogwheel` | ✓ |
| 10 | large cog | `minecraft:air` | `minecraft:air` | ✓ |
| 10 | drops | large_cogwheel x1 | large_cogwheel x1 | ✓ |
| 10 | shaft behind | speed 256 (theor. 256), stress 0/4.1943e+06 | speed 256 (theor. 256), stress 0/4.1943e+06 | ✓ |

#### `overstress_recovers`: MATCH (2/2)

Overstressed water wheel network (5 presses) recovers when one press is removed.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 80 | press, overstressed | speed 0 (theor. -8), stress 320/256 **overstressed** | speed 0 (theor. -8), stress 320/256 **overstressed** | ✓ |
| 90 | press after removing one | speed -8 (theor. -8), stress 256/256 | speed -8 (theor. -8), stress 256/256 | ✓ |

#### `remove_and_replace_shaft`: MATCH (4/4)

Removing a middle shaft stops what's behind it; putting it back restarts it.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 5 | end, connected | speed 16 (theor. 16), stress 0/262144 | speed 16 (theor. 16), stress 0/262144 | ✓ |
| 10 | end, cut | speed 0 (theor. 0), stress 0/0 | speed 0 (theor. 0), stress 0/0 | ✓ |
| 10 | front, cut | speed 16 (theor. 16), stress 0/262144 | speed 16 (theor. 16), stress 0/262144 | ✓ |
| 15 | end, reconnected | speed 16 (theor. 16), stress 0/262144 | speed 16 (theor. 16), stress 0/262144 | ✓ |

#### `remove_motor`: MATCH (1/1)

Removing the source stops the network.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 10 | shaft 3 | speed 0 (theor. 0), stress 0/0 | speed 0 (theor. 0), stress 0/0 | ✓ |

#### `shaft_wrong_axis`: MATCH (2/2)

A z shaft next to an east motor isn't connected.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 5 | z shaft | speed 0 (theor. 0), stress 0/0 | speed 0 (theor. 0), stress 0/0 | ✓ |
| 5 | x shaft beyond | speed 0 (theor. 0), stress 0/0 | speed 0 (theor. 0), stress 0/0 | ✓ |

#### `small_to_large`: MATCH (2/2)

Small cog driving a large cog diagonally (half speed).


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 5 | large cog | speed -8 (theor. -8), stress 0/262144 | speed -8 (theor. -8), stress 0/262144 | ✓ |
| 5 | shaft off large | speed -8 (theor. -8), stress 0/262144 | speed -8 (theor. -8), stress 0/262144 | ✓ |

#### `stress_machines`: MATCH (5/5)

Stress of a millstone, mixers and a fan, each on its own motor; the mixer is driven only as a cogwheel in Create.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 5 | millstone | speed 16 (theor. 16), stress 64/262144 | speed 16 (theor. 16), stress 64/262144 | ✓ |
| 5 | mixer under a motor (no shaft in Create) | speed 0 (theor. 0), stress 0/0 | speed 0 (theor. 0), stress 0/0 | ✓ |
| 5 | mixer meshed with a y cog | speed 16 (theor. 16), stress 64/262144 | speed 16 (theor. 16), stress 64/262144 | ✓ |
| 5 | fan | speed 16 (theor. 16), stress 32/262144 | speed 16 (theor. 16), stress 32/262144 | ✓ |
| 5 | press | speed 16 (theor. 16), stress 128/262144 | speed 16 (theor. 16), stress 128/262144 | ✓ |

#### `stress_mixed_ratio`: MATCH (2/2)

Stress counts each block at its own speed: a press behind a large->small step-up (32 rpm) on a 16 rpm motor.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 5 | press on 32 rpm side | speed -32 (theor. -32), stress 384/262144 | speed -32 (theor. -32), stress 384/262144 | ✓ |
| 5 | press on 16 rpm side | speed 16 (theor. 16), stress 384/262144 | speed 16 (theor. 16), stress 384/262144 | ✓ |

#### `stress_presses`: MATCH (2/2)

Stress of three presses on a 16 rpm motor (Create: 8 su/rpm each).


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 5 | motor | speed 16 (theor. 16), stress 384/262144 | speed 16 (theor. 16), stress 384/262144 | ✓ |
| 5 | last press | speed 16 (theor. 16), stress 384/262144 | speed 16 (theor. 16), stress 384/262144 | ✓ |

#### `water_wheel_at_capacity`: MATCH (2/2)

Water wheel against four presses (256 su of 256): runs.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 80 | wheel | speed -8 (theor. -8), stress 256/256 | speed -8 (theor. -8), stress 256/256 | ✓ |
| 80 | last press | speed -8 (theor. -8), stress 256/256 | speed -8 (theor. -8), stress 256/256 | ✓ |

#### `water_wheel_falling_water`: MATCH (3/3)

Water wheel (axis x) with water falling past its north side.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 80 | wheel | speed -8 (theor. -8), stress 0/256 | speed -8 (theor. -8), stress 0/256 | ✓ |
| 80 | shaft | speed -8 (theor. -8), stress 0/256 | speed -8 (theor. -8), stress 0/256 | ✓ |
| 160 | wheel later | speed -8 (theor. -8), stress 0/256 | speed -8 (theor. -8), stress 0/256 | ✓ |

#### `water_wheel_other_side`: MATCH (2/2)

Same wheel with the water on the south side (direction check).


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 80 | wheel | speed 8 (theor. 8), stress 0/256 | speed 8 (theor. 8), stress 0/256 | ✓ |
| 160 | wheel later | speed 8 (theor. 8), stress 0/256 | speed 8 (theor. 8), stress 0/256 | ✓ |

#### `water_wheel_overstress`: MATCH (3/3)

Water wheel against five presses (5 x 8 su/rpm x 8 rpm = 320 su > 256 su): overstressed.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 80 | wheel | speed 0 (theor. -8), stress 320/256 **overstressed** | speed 0 (theor. -8), stress 320/256 **overstressed** | ✓ |
| 80 | last press | speed 0 (theor. -8), stress 320/256 **overstressed** | speed 0 (theor. -8), stress 320/256 **overstressed** | ✓ |
| 160 | last press later | speed 0 (theor. -8), stress 320/256 **overstressed** | speed 0 (theor. -8), stress 320/256 **overstressed** | ✓ |

#### `water_wheel_still_water`: MATCH (1/1)

A water source block beside the wheel (no flow) turns nothing.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 80 | wheel | speed 0 (theor. 0), stress 0/0 | speed 0 (theor. 0), stress 0/0 | ✓ |


### hose

#### `hose_drains_bottomless_water`: MATCH (3/3)

A stopped hose reaches 10,571 connected water sources. With water source conversion disabled it pumps into a tank and leaves sampled sources intact.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 460 | pumped water | water x8000 | water x8000 | ✓ |
| 460 | water at hose depth | `minecraft:water[level=0]` | `minecraft:water[level=0]` | ✓ |
| 460 | far upper source | `minecraft:water[level=0]` | `minecraft:water[level=0]` | ✓ |

#### `hose_drains_two_sources`: MATCH (3/3)

A rotating hose pulley lowers into a walled two-source pool. A pump drains both sources into a tank on the pulley’s fluid side.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 200 | drained water | water x2000 | water x2000 | ✓ |
| 200 | source under hose | `minecraft:air` | `minecraft:air` | ✓ |
| 200 | source beside hose | `minecraft:air` | `minecraft:air` | ✓ |

#### `hose_fills_two_cells`: MATCH (3/3)

A lowered hose pulley accepts water from a pump and places two source blocks in a walled basin.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 200 | empty supply | empty | empty | ✓ |
| 200 | source under hose | `minecraft:water[level=0]` | `minecraft:water[level=0]` | ✓ |
| 200 | source beside hose | `minecraft:water[level=0]` | `minecraft:water[level=0]` | ✓ |


### fluid_controls

#### `pumped_water_meets_lava_source`: MATCH (2/2)

A pump feeds a pipe opening into a lava source. Water hardens the source into obsidian.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 200 | spill product | `minecraft:obsidian` | `minecraft:obsidian` | ✓ |
| 200 | pipe survives | `create:fluid_pipe` | `create:fluid_pipe` | ✓ |

#### `smart_pipe_filters_bucket_fluid`: MATCH (2/2)

A lava bucket filter stops pumped water. A water bucket filter then lets the same pump fill the destination tank.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 100 | rejected water | empty | empty | ✓ |
| 220 | accepted water | water x848 | water x848 | ✓ |

#### `water_and_lava_collide_inside_pipe`: MATCH (2/2)

Two pumps push water and lava into opposite ends of one pipe. The pipe drops and cobblestone takes its place.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 48 | collision product | `minecraft:cobblestone` | `minecraft:cobblestone` | ✓ |
| 48 | broken pipe drop | fluid_pipe x1 | fluid_pipe x1 | ✓ |


### steam

#### `steam_boiler_levels_and_stress`: MATCH (10/10)

Two engines on an eight-block boiler share one heat level, reach full speed at two levels, fall back to passive heat, and stop once the pumped water runs out.


| tick | probe | Create (oracle) | Horizon port | |
|---:|---|---|---|---|
| 100 | boiler is opaque | `create:fluid_tank[shape=plain]` | `create:fluid_tank[shape=plain]` | ✓ |
| 100 | kindled heat | `1` | `1` | ✓ |
| 100 | kindled loaded engine | speed -48 (theor. -48), stress 384/8192 | speed -48 (theor. -48), stress 384/8192 | ✓ |
| 100 | kindled second engine | speed -48 (theor. -48), stress 0/8192 | speed -48 (theor. -48), stress 0/8192 | ✓ |
| 120 | superheated boiler | `2` | `2` | ✓ |
| 120 | superheated loaded engine | speed -64 (theor. -64), stress 512/16384 | speed -64 (theor. -64), stress 512/16384 | ✓ |
| 140 | passive boiler | `1` | `1` | ✓ |
| 140 | passive loaded engine | speed -16 (theor. -16), stress 128/1024 | speed -16 (theor. -16), stress 128/1024 | ✓ |
| 290 | water supply stopped | `0.0` | `0.0` | ✓ |
| 290 | dry engine | speed 0 (theor. 0), stress 0/0 | speed 0 (theor. 0), stress 0/0 | ✓ |

<!-- /generated -->
