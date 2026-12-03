# Create port: status

Branches: `t3/create-wasm-port` (slices 1 to 4 part 1), `t3/continue-create-mod-port`,
`t3/create-mod-fluids-logistics`, `t3/create-logistics-contraptions`, `t3/create-logistics-features`, `t3/create-player-interactions`,
`t3/create-contraption-actors`, `t3/create-player-parity-qa`, `t3/create-survival-progression`, `t3/create-machine-visibility`, `t3/create-cart-contraptions`, `t3/create-data-gaps-1`, `t3/moving-contraption-rendering`, `t3/create-bearings-speed-helpers`, `t3/fix-bearing-save-click`, `t3/fix-create-cart-movement`, `t3/cart-drill-motion` (this file's current state). Each slice ends built, checked and committed.

## Cart drill fix (`t3/cart-drill-motion`)

From a player's report (single player): a cart contraption's drill rolled into a block without
breaking it. Reproduced in a real game with the earlier build (`ingame.py cart_drill`): a freshly
assembled cart pushed into stone drilled it, but once the cart had been picked up with a wrench and
put back (rolled down a slope or off a powered rail) or the world reloaded, it ran to the end of
its line with the drill through the stone. The cart's actor contexts (`MovementContext`) lived only
in the mod's in-memory controller map: `pick_up` stopped them and the placed cart started without
any, and a reload or a game restart dropped the map. A cart contraption now takes its actors up
again whenever its controller has none (Create saves them with the entity), and the motion a stall
holds goes with the structure's data (`CachedMotion`), so a cart stalled at a save goes on after
the reload. Also from Create: breakers on a cart contraption never break slower than speed 1
(`getBlockBreakingSpeed`'s `MountedContraption` lower limit; it was 1/128, about 4 s a stone for a
slowly pushed cart), and the cart's end of tick no longer writes stale structure data over the
actors' `Stalled`/`Anim` of the same tick (the drill head's spin). `cart_drill` checks a drill
leading the cart into stone pushed by walking, put back on a slope, put back on a powered rail,
and pushed after a reload: the stone breaks, the cart waits at it (drill no deeper than Create's
active area plus a tick) and goes on; screenshots show the crack. Not changed: clients draw the
cart up to ~0.4 of a block ahead of its structure for a moment when a fast cart stalls (the
drawn cart's lerp, rendering).

## Cart movement fix (`t3/fix-create-cart-movement`)

From a player's report (single player): a cart contraption assembled and picked up fine but never
rolled. Reproduced in a real game (`ingame.py cart_rolls`): walking into it moved it 0 blocks.
The carried blocks' collision boxes (a block wide) stopped the player's own move 0.01 short of the
cart's 0.98 box, so `AbstractMinecart.push` never saw the player touch it; Create's player moves
into the cart first and is put back out after (`ContraptionCollider`). The engine now counts a
player within 1/16 of a cart a structure rides as touching it (`push_carts`). Slopes and powered
rails already moved it. `cart_rolls` checks with player actions: assemble on a powered assembler,
push, roll to the end; wrench pickup, put back on a slope (rolls down) and pushed; put back on a
powered rail beside a block (starts off); pushed again after save, quit and reopen; screenshots
side on while it runs (the blocks stay on the cart). `carts`, `cart_pickup`, `cart_activator`,
`furnace_cart` still pass. Note for checks: a minecart used on an assembler's long side hits its
movement-mode value box (Create too); use the rail's end.

## Bearing follow-up (`t3/fix-bearing-save-click`)

The player still saw it on their own world (single player, 150–300 fps): a bearing needed several
clicks and a break and re-place to run, couldn't be stopped, its blocks jittered while turning,
and breaking it left them stuck. The earlier checks used a fresh world, one bearing, a low frame
rate and the server's angle only. Reproduced and fixed in game:

| report | cause | fix |
|---|---|---|
| blocks jitter while turning | the window took each pose as it arrived, partway through its own tick, and drew it back from the tick's start: the blocks jumped back a tick's turn every tick once frames are shorter than ticks (engine) | the client queues the server's poses and moves one per client tick (`advance_held_structures`); per-frame angles measured at 16 rpm: 6–235°/s before, 93–99°/s after |
| top not turning with its blocks | the top turned on the window's animation clock, unrelated to the structure's angle | it is drawn at the structure's drawn angle; square when stopped |
| breaking one bearing broke its neighbour | the removed bearing put back every bearing structure next to it; the neighbour kept running a structure that was gone (top spinning, nothing moving, a click "stopped" nothing) | a structure records its bearing (`Owner`); only the broken bearing's own is put back |
| clicks needed / can't stop in an older world | saved bearing data naming a structure that is gone or another's | a bearing checks each tick that it owns its structure, else it stands stopped (one click starts it); an old structure becomes its own |
| blocks stuck in the air in an older world | structures left by bearings broken before the last round are saved with the world and nothing put them back | every second, bearing structures no bearing runs (twice in a row, places loaded) are put back |

In game (`ingame.py bearing_user`, `bearing_upgrade --old-hmod <create.hmod built at 06a4854112>`, both
pass): placed, dirt on, powered, stop and restart by one click each, broken in creative and by
pickaxe in survival, placed again; two side by side; stale saved data; a world played with the old
port (one bearing broken while running) opened with this one. Also checked with Complementary on.
Not reproduced: the 150–300 fps of the player's machine (llvmpipe gives ~20 fps; the jitter was
shown by the drawn angle per frame instead).

## Bearings, speed controller, helpers round (`t3/create-bearings-speed-helpers`)

From a player's report (single player): a bearing was hard to start and its block got stuck in a
tilted pose; rotation speed controllers did nothing; placement helpers and value box texts were
missing. Each was reproduced in a real game with player actions (`ingame.py bearing bearing_crank
speed_controller placement_helpers value_hover`) and fixed:

| report | cause | fix |
|---|---|---|
| hard to start a bearing | the empty-hand click that assembles a mechanical bearing (`MechanicalBearingBlock.useItemOn`) wasn't ported: a bearing placed on an already turning shaft only started when its speed changed | the click assembles or disassembles it (on its next tick) |
| nothing could be put on a bearing by hand | the mechanical (new) and windmill (old) bearing answered every click from `use_without_item`, which vanilla also calls with an item in hand | they act on an empty hand only (`stack.isEmpty()`) |
| the block on top stuck, tilted | a bearing broken or replaced while running left its structure frozen in the air at its last angle (Create disassembles in `MechanicalBearingBlockEntity.remove`) | a removed bearing's structure is put back on the next tick (`bearing::removed`) |
| bearing top black under a block | lit by the block in front only, dark when a block sits there | the brightest neighbour (light spreads into Create's see-through blocks) |
| speed controllers did nothing | not a kinetic block at all | `rotation_speed_controller`: its shaft carries the line; a horizontal large cogwheel right above, across it, turns at its set speed (`ScrollValue`, 16; `getConveyedSpeed`) in the same network; value box on its sides, bracket drawn under the cog, placed across a cog above it |
| no placement helpers | not ported | `placement_helpers.rs`: shafts extend a shaft line (12 at most), cogwheels beside / diagonal to cogwheels (and integrated cogs), a large cogwheel on top of a controller; a translucent box shows where (Create draws the block itself, faded: the engine has no translucent model draw for mods) |
| no value box texts | not ported | `value_hover.rs`: Create's hover tip (label in gold, "Click and hold to edit" / "Click with item to set"), the box outlined on the face looked at and its value written in it |

Verified in game: start by click, stop by click (block back square), restart, speed change while
running (16 to 64 by the motor's board), crank turned and let go (twice), world reload while
assembled, motor removed, bearing broken while running; controller placed by the player under a
helper-placed large cogwheel at 16 then 64 rpm by its board; shaft and cogwheel helpers. RCON
scenarios `speed_controller_{default,64,negative,unpowered}` in `kinetics.json` match Create (speeds
and stress); the kinetics and contraption suites still match (61 of 61).
Not done: the value board's row labels (⟳ ⟲) draw as boxes (the font lacks them); clockwork
bearings and pistons removed while running still leave their structures (same fix needed).


## Moving contraption rendering round (`t3/moving-contraption-rendering`)

- **Block entities drawn on every moving structure** (engine, `native_moving_structure_draw.rs`;
  Create's `ClientContraption.renderedBlockEntities`). The server now sends clients each carried
  block's block-entity data (without `Items`; again when that part changes). Vanilla
  block-entity models (chests with the lid shut, sign text) are meshed with the structure; a mod
  block entity is drawn by its mod's `block_entity_submit` in its block's frame each frame (kept
  geometry is reused) and moved with the structure, with `HorizonCarriedBy` (the structure id)
  added to its data. The port answers it as Create does: carried kinetic parts stand still
  (`postprocessReadBlockEntity` sets speed 0), actors with a movement renderer
  (`disableBlockEntityRendering`: drills, deployers, interfaces) draw their moving parts in
  their own frame (`draw_carried_actor`), so they now show on gantries too. Saws keep their
  standing renderer (blade still).
- **Harvester blades**: harvesters had no block entity, so a standing one drew no blade at all
  (just the back plate and arms), and the blade drawn on a moving structure (by its controller)
  used the wrong native direction (Create's blade partial is drawn south), sitting 2/16 into the
  plate. Harvesters now have Create's `HarvesterBlockEntity` (`create:harvester`): standing, it
  draws the blade still (`HarvesterRenderer`, `manuallyAnimatedSpeed` 0); carried, it rolls by the
  distance moved (`HarvesterActorVisual`: `motion.length() * 16 / 6.5` rad in whole degrees ×1.25 a
  tick, not while stalled or moving backwards), on every kind of structure, gantries and carts too.
  Worlds saved before this: the engine gives a block a mod declares a block entity for an empty one
  when its chunk loads without it (as it did for mod-owned water cauldrons), and a structure
  assembled before carries one from its controller's next tick (`HorizonHarvesterEntities`).
  Placement: harvesters and ploughs faced away from the player's look (the generic rule, with a
  stale look after a turn); Create's `AttachedActorBlock` faces away from the side clicked, as the
  harvester or plough it is placed against faces, or towards the player on a top or bottom.
  Checked in game (`ingame.py harvester harvester_upgrade`, with and without Complementary).
- **Gantry carriage parts while moving**: the carriage assembles from its own block-entity
  tick, where its data is checked out, so it rode with none; the port now writes it onto the
  structure, and the carriage's shaft and pinion cog are drawn on the move.
- **Carried chest menus**: clicks worked on the server (pick up, split, place, shift-move); the
  client kept showing the old cursor, because the hub settles the cursor when the click arrives,
  before mods answer it. Engine fix: the cursor is sent again after a mod answers a click.
- **Furnace carts** burn coal or charcoal from the contraption's inventories when under 5 fuel
  and run at full speed while fuelled (`powerFurnaceCartWithFuelFromStorage`, on the engine's
  `MinecartRef` fuel).
- **Activator rails**: a powered one under a plain cart puts its contraption down there
  (`Minecart.activateMinecart` ejects, `OrientedContraptionEntity.stopRiding` disassembles).
- **Minecart contraption item**: a wrench used on a plain, furnace or chest cart carrying a
  contraption takes both into `create:(furnace_|chest_)minecart_contraption` (blocks, block
  entities, the contraption's and its actors' data in the item's custom data); the item used on
  a rail summons the cart and the contraption riding it, facing the player's way. Engine:
  `remove_structure` and `restore_structure`.
- Harness scenes added (`carts.json`): `cart_activator_rail_ejects`,
  `furnace_cart_burns_carried_coal`. Not run this round: the oracle's NeoForge install was gone
  from this machine (needs `run.py up` again).
- Not yet: minecart coupling, the cart's own inventory as storage (the engine has entity slots
  through `ENTITY_ITEMS`; the port's storage only knows carried blocks), banner patterns and
  player head skins on structures, a stalled-or-moving saw's active blade texture on a structure.

## Machine visibility round (`t3/create-machine-visibility`)

- **Recipe viewer** (`viewer.rs`, Create's JEI plugin on the engine's item panel): beside container
  screens (not the creative screen) the panel lists Create's creative tab items with a search; a
  click shows how an item is made, a right click its uses, one tab per category with its machine
  as the icon (a machine's uses list the categories it runs first). Crushing, milling, fan
  washing/smoking/blasting/haunting (the title names the catalyst), pressing, mixing (heated and
  superheated noted), automated shapeless, compacting, automated packing, deploying (item
  application included), spout filling, draining, sawing, block cutting, manual application, sand
  paper, mechanical crafting (5 x 5), sequenced assembly (input, each step's machine or added item,
  loops, the main result's and likeliest salvage's chance), and Create's own crafting table, furnace
  and stonecutter recipes. The index builds a category a client tick (all at once ran past the
  100 ms wasm budget and stopped the mod, server included). Engine: grid recipes up to 9 x 9.
  Not yet: R/U keys over inventory slots weren't seen working through `horizon-ctl key`
  (clicks on the panel work); the machine shows as the tab icon, not beside each recipe.
- **Gauges and comparators**: the port was right; the earlier check `/setblock`'d a comparator
  after the dial settled, which reads nothing in vanilla too (only `setPlacedBy` or a neighbour
  update makes a comparator look). A comparator the player places reads 9 at 64 rpm.
- **Turntable**: the local player turns with it (`TurntableHandler.gameRenderFrame`, through
  `set_local_rotation` from `render_frame_pre`; "on the ground" is the feet on the table's top, the
  client API has no on-ground read). Engine: `entity_set_rotation` now turns armor stands, items,
  orbs, boats and minecarts (it refused them). Armor stands match Create to the degree; a dropped
  item turns once where Create turns it 8 times in 30 ticks (not looked into; items don't show
  their yaw).
- **Smaller items**: flint and steel lights an empty burner (lit burner, worn by one); sand paper on
  copper scrapes a stage of oxidation, else the wax (`SandPaperItem.useOn`, vanilla and Create
  copper by name); lava beside or under honey becomes limestone, beside chocolate scoria, a source
  obsidian (`registerFluidInteractions`, from lava's fluid tick, so up to its tick delay later than
  Create's immediate change); crafters draw their lid, belt and arrow (`renderFast`). Not done:
  crafter connected inputs (`ConnectedInputHandler`).

Player checks (`ingame.py`, all 41 pass): `turntable gauge burner_flint sandpaper_copper
lava_honey viewer` are new; the viewer's item list, a recipe page, the millstone's uses and the
sequenced assembly page were looked at in screenshots. Not looked at: the crafter's lid, belt and
arrow drawing. Harness: `scenarios/machines.json` (gauges, turntable entities, lava reactions) and
an `entity` probe; full run 185 of 187 match (`mixing_timing` within its sample, `turntable_item`
above). The Horizon server's mod tripped the 100 ms budget once under machine load (load ~9) in
the full run; the 28 scenarios after it were rerun on a restarted server.


## Cart contraptions round (`t3/create-cart-contraptions`)

- **Deployers on contraptions place again.** The cause was the engine: a fake player's body (its
  feet 1.62 below the eye the API takes) stood in the cell a down-facing deployer places into,
  and the engine counted it in `isUnobstructed`. A Java `FakePlayer` is in no entity list; now
  the acting fake's body neither obstructs nor presses plates. Standing down-facing deployers had
  the same bug. Harness `deployer_piston_paves` matches.
- **Cart assemblers and minecart contraptions** (`contraptions/cart.rs`): the engine now takes a
  mod block in `#minecraft:rails` with a rail `shape` as track, and its `minecart_pass` part
  sees the carts. At most every 8 ticks the assembler acts on the cart by rail type and power
  (`getActionForCart`): assemble, disassemble, accelerate to 0.4 (away from a solid side, or the
  controller rail's way), brake to the centre. The blocks on top (never the assembler) become a
  `create:cart` structure seated on the cart (`set_structure_vehicle`: the cart slows as a
  ridden one and takes no rider), following it each tick, turned towards the way it runs
  (`updateOrientation`: 12° a tick, projected on the rail) by its movement mode (rotate, rotate
  but pause actors while turning, rotation locked: the assembler's value box, Create's icons).
  Actors work and stall the cart. It is put down turned to the assembler's arrow, or where it is
  when its cart is gone. Placing the assembler item on a straight rail builds it on that rail
  (`backwards` from the look), a rail item swaps the type; the assembler's outline is
  `CART_ASSEMBLER`, it has no collision (Create keeps one for players; the engine has one shape).
  The assembler that took a contraption draws its actors' parts (drill heads) while it is drawn.
  Clients draw a seated structure where they draw its cart (a remote cart lags ~3 ticks).
- Not yet (see the rendering round for what came since): minecart coupling, the cart's own
  inventory as contraption storage, players riding seats on carts.
- **In game** (single player, real clicks, `ingame.py carts deployer_down`, all pass): a player
  builds two assemblers by right-clicking a powered rail and a plain rail with the assembler item,
  places planks on one and a redstone block beside it, and puts a minecart on a powered rail: the
  cart takes the planks, speeds off and puts them down on the other assembler. Looked at in
  screenshots: the carried blocks ride on the cart (after the draw fix), a leading drill's head
  turns and the cart waits at stone with its crack showing. A down-facing deployer given
  cobblestone by a click on its front places it; a piston-carried one paved a row (screenshot).
  Not checked in game: the value box mode switch, rail-type swap by click, braking assemblers.
- Harness (`scenarios/carts.json`, 5 scenes, all matching Create): a powered regular assembler
  takes a furnace and a backwards one puts it down turned half round; a powered-rail assembler
  brakes and puts down a casing with a torch; a leading drill breaks stone (the cart waits); a
  trailing drill doesn't; rotation locked keeps the drill leading.


## Data gaps round (`t3/create-data-gaps-1`)

What `tools/prepare.py` writes, checked against what Create's recipes and code name:

- **Recipes for 74 blocks were never carried**: the port pack leaves the recipes of blocks it finds no
  vanilla template for in its `outside/` tree (fluid tank, item vault, deployer, clutch, gearshift,
  mechanical arm, funnels, tunnels, doors, chassis, pistons...). prepare.py now carries them too: the
  fluid tank, item vault and every other machine of those 74 can be crafted.
- **Recipes are kept by what they name**, not by scanning text for `create:` words (which dropped
  `mixing/cardboard_pulp` and `sequenced_assembly/track` over their tags, and the potion fillings over a
  component name): `tools/datacheck.py` resolves every item, fluid and tag a recipe names against the
  prepared game data and the port's own, and prepare.py leaves out only the recipes that don't resolve
  (other mods' metals and items, 509 of them; `vertical_gearbox`, which the port has no item for; the
  upgrade-aquatic fertilizer) or whose type nobody reads (`create:item_copying`: no data form and no
  crafting hook in the mod API). `mud_by_mixing`'s `neoforge:block_tag` becomes its blocks' items (26.3
  renamed the tag `convertible_to_mud`).
- **Toolbox dyeing**: 16 `minecraft:crafting_transmute` recipes (a toolbox and a dye, the contents kept),
  as vanilla dyes shulker boxes.
- **Potion fillings** (`filling/glowstone`, `gunpowder`, `redstone`): fluid ingredients read
  `neoforge:components` (`fluids`, the potion in `minecraft:potion_contents`); spouts match the potion.
- **Convention tags**: `c:barrels(/wooden)`, `c:gems/lapis`, `c:storage_blocks/raw_iron|raw_copper|raw_gold`,
  `minecraft:glass_pane` in `c:glass_panes/colorless`, all stripped logs, stems, woods and hyphae. A
  convention tag is a block tag too when all its vanilla members are blocks of the game's registry (it
  was guessed from the names: stripped logs and woods lost their block tags, which looked like the
  tags shrinking on a re-run). Two runs of prepare.py now write identical files.
- **Creative tabs in Create's order** (`AllCreativeModeTabs.RegistrateDisplayItemsGenerator`): flat
  items, blocks, then 3D items, in registration order (`tools/create_order.json`, ids read from
  Create's classes), Create's exclusions and search-only items (dyed seats, valve handles, toolboxes...)
  left out; the honey and chocolate buckets are in.
- **Items**: the blaze cake is a plain item (it was a placeable vanilla cake stacking to 1); the copper
  and netherite backtanks are chestplates (`BacktankItem`) that place their block when used on one
  (the block names them as its `block_item`); diving gear and cardboard armour wear Create's textures
  (equipment assets from its armour layers), copper gear 26.3's copper armour values (Create's
  `AllArmorMaterials.COPPER`).
- **Loot tables**: all 640 resolve and every block with an item drops something (the clipboard by
  code, as Create).
- **Striated stones generate**: Create's `create:layered_ore` is the game's `horizon:layered_ore`
  (`horizon-world`'s `worldgen/layered_ore.rs`, Create's `LayeredOreFeature` ported), placed by
  Create's own placed features and biome modifiers (overworld and nether).
- **Sequenced assembly never gave its main result**: `processing::items::Rng` barely mixed its seed,
  and the first draws of the assembly counter's seeds all came out near 0.86 (a scrap result every
  time). Seeds now go through SplitMix64. Every chance output (millstone, crushing, fans...) shares it.

Check: `tools/check_data.py` (every recipe and loot table resolves; 0 problems). In game,
`ingame.py survival` plays a fresh survival player from raw materials (logs, andesite, iron, copper,
zinc and gold ingots, quartz, redstone, sand, sugar cane, netherrack, and a summoned blaze) to a
precision mechanism through crafting tables and machines it places and turns by hand crank. All 25
steps pass: andesite alloy, shafts, cogwheels, large cogwheels, andesite casings (logs stripped with an
axe, alloy applied, broken), water wheel, press, iron and copper sheets (press over a depot), basin,
whisk, mixer, fluid tank, item vault, empty blaze burner, brass (a captured blaze fed logs under the
basin, ingots thrown in, the mixer cranked), sand paper, rose quartz polished, electron tube, brass and
golden sheets, brass hand, deployer (placed looking up, so facing down), and a precision mechanism
from its five loops with the deployer's item swapped each step. `ingame.py items`: a backtank used in
the air is worn and on the floor places its block; blaze cakes stack to 64 and place nothing.
`ingame.py striated`: asurine, crimsite, limestone, ochrum and veridium found in new chunks (counted;
no screenshot of a blob was taken).

## Survival progression round (`t3/create-survival-progression`)

What a survival player needs to get through the ages, from the gameplay audit:

- **Casings** (`processing/application.rs`, `ManualApplicationRecipe`): a `create:item_application`
  recipe's held ingredient used on its block (andesite alloy, copper or brass on stripped logs and
  wood, a sturdy sheet on a brass casing, string on a cardboard block) turns the block into the
  result, one item used outside creative. Deployers already applied these.
- **Blaze burners** (`processing/burner_item.rs`): the empty burner places the burner without a
  blaze (its declaration's `block`, the placement rule reads the item), captures a blaze it is used
  on (or a spawner of `#create:blaze_burner_capturable`).
- **Sand paper** (`processing/sandpaper.rs`): held use (32 ticks, eating animation) polishes the
  other hand's item or one lying ahead; letting go gives it back; the paper wears (8). Deployers
  with sand paper polish what is under them. The item being polished is kept by player on the
  server, not in the stack (a restart mid-use loses it).
- **Sequenced assembly** (`processing/assembly.rs`): deployer, press, spout and saw steps, loops and
  weighted results; the transitional item carries `create:sequenced_assembly` `{id, step, progress}`.
- **Mechanical crafters** (`processing/crafter.rs`): Create's phases and countdowns, chains along
  the arrows, grids, regular crafting first then `create:mechanical_crafting` (mirrored only when
  allowed), clicks on the front (an item in, back out, slot covers, stopping a craft), redstone
  start, the item capability (funnels, arms), placement against another crafter, the wrench on the
  front turning the arrow, items drawn on the front. Crafters have no shaft: cogs beside them drive
  them (as Create). Not yet: connected inputs, the arrow and lid drawing.
- **Goggles** (`goggles.rs`): worn on the head (equippable); looking at a kinetic block shows
  Create's goggle tooltip (stress impact, generator capacity, gauge speed and stress, tank fluid).
  Gauges answer comparators (`getAnalogOutputSignal`).
- **Fixes**: sneak-wrench pickup rolls `Block.getDrops` with the wrench (blocks needing a pickaxe
  dropped nothing); a belt part on a pulley drops its shaft; the connector isn't used in creative;
  the clipboard drops itself; wool counts as windmill sails; fans wash through waterlogged blocks,
  pass `#create:fan_transparent` blocks and process depots; saws take stonecutting recipes; fluid
  valves open and shut with their rotation (now kinetic); turntables turn what stands on them (not
  seen working in game, and players aren't turned: no client call turns the view); arms feed the
  gap of a crushing wheel pair; saws, drains, brass tunnels, crushing wheels and deployers' overflow
  spill what they hold when broken.
- Not changed, the audit was wrong: Create's hose pulley has no rope limit, and its crushing
  wheels read one wheel's speed as the port does.

Harness: `scenarios/progression.json` (sand paper on a deployer, a sequenced step, a sturdy sheet
on a belt, saw stonecutting, a waterlogged fan catalyst, a fan over a depot, a valve opening, four
crafters making a crafting table), all matching Create with real results. Full run: 179 of 180 match (`mixing_timing` within its 4-tick sample, as before). Player checks
(`ingame.py casing burner sandpaper wrench_drops belts crafters goggles turntable`): all pass but
the gauge comparator and the turntable; the goggle overlay was looked at in a screenshot.

## Player QA round (`t3/create-player-parity-qa`)

The RCON harness can't see what depends on a real client: single player runs a server thread with the
window as its remote client, and block Parts run on the server only. This round played the port as a
player (`tools/create_parity/ingame.py`: a single-player game, real clicks and placements through
`horizon-ctl`) and compared every block against Java Create (`tools/create_parity/gallery.py`).

Reported bugs, their causes and fixes:

| report | cause | fix |
|---|---|---|
| depot hands the items straight back | the client predicted PASS for the depot (Parts are server-only), so it sent the click again for the off hand, whose empty hand takes everything off a depot (creative: the stack doubled) | the mod answers clicks on its blocks on the client as Create does (`client_use.rs`, `use_item_on_block`): depot top, basin, millstone, drain, crank, valve handle, windmill bearing, deployer front, arm, burner fuel, casings, belt connector, wrench, buckets on tanks/basins/spouts/drains |
| small water wheel didn't rotate | not reproduced with bucket water falling past it or flowing under it (both turn it). Two real gaps found: no Create block was in `#minecraft:blocks_motion` (so `#blocks_fluid_flow`): water beside a Create block flowed as if into air; and the flow was rescored only every 60 ticks | prepare.py writes `#blocks_motion` from the shapes (`calculateSolid`); a neighbour change rescores the next tick (`WaterWheelBlock.updateShape`) |
| chain drive looks broken | chain drives defaulted to `part=end` (an open hollow model), occluded their neighbours (seen through into the terrain), never connected and weren't kinetic | `kinetics/chain_drive.rs`: `updateShape` on placement and neighbour changes, `areBlocksConnected`, the adjustable gearshift's analog modifier; `part=none` and no occlusion |
| saws look weird | engine: block-entity models without a `render_type` drew solid, so the blade's transparent texels showed as a plate; sideways saws drew a whole shaft through the blade | engine `terrain_model` takes the sprite's pass; a half shaft behind sideways saws; saws place as `DirectionalAxisKineticBlock` (`axis_along_first`, `flipped`) |

Also fixed this round: spinning block-entity models had their normals mangled (engine `place_turning`);
deployer clicks were measured from the wrong face (the hand side did nothing); casings used on shafts
and cogwheels encase them; buckets empty into item drains; the wrench turns belt funnels; smart chutes
follow redstone; pump cog, blaze head east/west and sideways belts turned the wrong way; tunnels and
other `HORIZONTAL_AXIS` blocks defaulted to a missing `axis=y` model (invisible); belt funnels defaulted
to `extended`; fluid tanks to no window; glass pipes had no cut-out layer; the large wheel's log ends were
oak; deployer reach, bearing angle/sails and piston offset/length now reach clients.

**Player checks** (`python3 tools/create_parity/ingame.py`, all passing): a right-click puts 16 ingots on a
depot and a press over it (motor placed by the player) makes sheets; three chain drives placed in a row
chain up and a motor on the first turns the last; a water wheel placed by the player turns from a bucket of
water falling past it; a saw placed on the floor faces up with its shaft along the look and a motor on its
shaft drives it; a casing on a shaft encases it; a hand crank placed on it and held turns the cogwheel
behind; a water bucket fills a tank without pouring water in front, and empties into an item drain.

**Interaction checklist** (in game, by real clicks): verified: depot (place, take back, press), press,
hand crank (held), chain drives, encasing, wrench-free shaft/motor placement against blocks, water wheel
with bucket water (falling and channel), fluid tank and item drain with buckets, saw placement; earlier
rounds: wrench turn/pickup, value boxes, filter screens, windmill bearing, super glue, funnels with chests.
Not verified in game this round: basin by hand, mixer, millstone by hand, deployer item swap (code fixed
from Create's source), belts with the connector, fans with real water/lava/fire, spout, pumps and pipes
placed by players, goggles, valve handles, large water wheel, steam engines (from the steam branch).

**Visual parity** (198 non-decorative blocks, default state, Java Create 6.0.10 left / Horizon right;
`gallery.py`): match after this round: chain drives, gearbox/clutch/gearshift, encased shafts and cogs,
saws (all facings), depot, basin, press, mixer, millstone, fan, burner, chute, funnels, belt funnels,
tunnels, vault, tanks, pump, drain, crushing wheel, water wheels, arm, crafter, piston, steam engine,
turntable, casings. Still different: Java's Flywheel draws no block-entity shafts in the test client, so
shafts and cogs are compared against Create's renderer code instead; no connected textures (casings,
tanks, vaults); missing block-entity parts for gauges' dials, the fluid valve pointer, the rope/hose
pulley coil, the chain conveyor, the weighted ejector plate, the copper backtank cog, tunnel and funnel
flaps; a lone fluid pipe placed by command draws two panels (Java straightens it); default states that
differ (only for `/setblock`): piston extension pole, content observer, desk bell, controller rail,
bearings. Boiler (steam branch): a tank with an engine keeps its windows and shows no gauge until it is
active, where Java's inactive boiler already has none / shows the gauge.

**How it is checked.** `tools/create_parity/` (see its README and REPORT) plays the same scenes on a
NeoForge server with Create 6.0.10 and on a Horizon server with this port, over RCON, and diffs block
states, block entity data and items; its visual pass puts a Java client and a Horizon client side by
side. Latest functional run (`t3/create-cart-contraptions`): 193 of 195 compared scenarios match (`deployer_sandpaper_polish` differs: the deployer polishes once and its paper is gone; `mixing_timing` is within one 4-tick
sample), the sloped belt, belt funnel, tunnel, spout-over-belt, piston, bearing and rope pulley
scenarios included. Player actions (wrench, crank, placement, sneaking) were checked in an offscreen game through
`horizon-ctl` (hold `shift` with `key shift down`: `interact --sneak` clicks before the server hears the
sneak).

Round `t3/create-player-interactions` added what players click: value boxes (filter slots and
the hold-to-open value board), the filter and attribute filter screens, saw recipe filters, items
drawn in upward saws and the crack overlay for saws and deployers. Checked in the game with real
clicks through `horizon-ctl` (Xvfb, GUI scale 3): a filter slot click sets the filter and draws it
in its slot; holding use on an extracting smart chute's slot opens Create's board and letting go
sets the amount; the list filter screen takes items (click then slot, shift-click) and its
buttons; the attribute filter adds attributes from a reference item; a windmill bearing starts
from an empty-hand click (it found sails didn't attach to the centre block, fixed); super glue's
two clicks glue a box.

Round `t3/create-logistics-features` added mechanical arms, deployers, filters, brass tunnels,
brass funnel and smart chute filtering, sideways saws (tree felling) and belt casings, with 19
more harness scenarios (each checked to move items or blocks on both sides).

In-game check (offscreen, `horizon-ctl` screenshots on an own Xvfb): pistons (poles, head and
carried blocks with a torch), bearings, windmill sails, arms (moving and carrying), deployers (hand
out and back, holding), brass tunnels, belt casings and saws felling a tree drawn as expected after
these fixes: full blocks' moving parts (a deployer's hand, a bearing's top) are lit by the light in
front of them (their own position is dark), depots show what an arm puts on them, and saws draw
their blade and shaft. The windmill's toggle wasn't clicked in that run.

**Engine/API changes in this fork:** a wasm guest's `host.tags()` reaches the tags service from any hook
(it trapped with `Missing("tags")` outside loot hooks; `crates/horizon-mod-api-gen`, host side only).
`BlockEntityDrawContext::fluid_box` draws a mod's fluid with the still sprite and tint an item holding
it draws (it refused everything but water and lava; `native_fluid_render.rs`).
`ServerHost::set_structure_block_entity` edits a carried block's block entity data (contraption
storage). Everything else is built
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
- Smart pipes read filled buckets and list filters. Water and lava harden at an outlet or break the
  pipe where their incoming flows meet.
- Hose pulleys lower a moving intake and transfer world sources through a 1.5-bucket buffer when
  stopped. They use Create's default 128-block range and bottomless fluid tag.
- Tanks with attached steam engines become boilers. Tank volume, heater blocks, and sampled water
  input limit boiler output. The tank shows a gauge and the attached engines drive powered shafts.
- Not yet: valve control by rotation, other mods' fluid collision reactions, rims and drains on pipe
  ends, fluid particles, and steam whistles.

- Sideways saws (`processing/tree_saw.rs`): turn about their facing (`SawBlock.getRotationAxis`),
  cut sawable blocks in front (logs, leaves, roots, stalks, cactus, bamboo, cane, kelp, chorus) in
  ten steps at `|rpm| / 100` against the hardness, and fell what the cut block held up
  (`TreeCutter.findTree`: the logs above, roots, their leaves by distance), the cut block cracking
  as it goes. Not yet: Dynamic Trees, tree attachments.
- Mechanical saw facing up (`processing/saw.rs`): items landing on it go in one at a time, Create's
  `create:cutting` recipes (cycling when several fit; with a filter only those whose result it
  lets through, `outputMatchesFilter`) at `|rpm| / 24` speed, drawn lying on the blade as
  `SawRenderer.renderItems`, results thrown out the
  way the blade turns or handed to a depot, belt or drain. The wood recipes Create generates when the
  game starts (`RuntimeDataGenerator`: log to stripped log to planks, planks to stairs, slabs...,
  concrete powder washing) are generated by `tools/prepare.py` from the game's items.

## Logistics

- Sloped, vertical and sideways belts (`BeltSlope`): the connector lays them between shafts on
  one axis (diagonal, straight up or down, or on vertical shafts), with `pulley` parts on shafts
  between; their parts turn together; items ride up and down diagonal belts (processing only on
  horizontal ones), vertical and sideways belts carry nothing, as in Create. Drawn with Create's
  diagonal models and turns.
- Items going onto belts use Create's side insertion (`tryInsertingFromSide`,
  `canInsertAtFromSide`, `insertedAt`/`insertedFrom`, the side offset towards each item's angle).
- Belt funnels (`logistics/funnel.rs`): a funnel placed against an inventory over a belt or depot
  becomes one (`FunnelItem`): pulling ones take what crosses the middle of their part, the whole
  stack, a funnel facing against the belt holding what doesn't fit; pushing ones put one item every
  8 ticks onto the belt from their side. Not yet: filters.
- Andesite tunnels (`logistics/tunnel.rs`): placed with Create's shape (`getTunnelState`), split
  one item of a stack to each open side of a junction. Not yet: brass tunnel distribution.
- Spouts over belts hold the item under them and fill it (`SpoutBlockEntity.whenItemHeld`).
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
- Mechanical arm (`logistics/arm.rs`, `arm_item.rs`): `ArmBlockEntity`'s phases, timing
  (`min(256, |rpm|) / 1024` of the way a tick, lazy ticks every 11), interaction points as Create
  saves them (`InteractionPoints`: `Type`, relative `Pos`, `Mode`) for depots (ejectors, upward
  saws), belts (holding the item it reaches for, `lockedExternally`), basins, chutes, funnels,
  millstones, burners, crushers, composters, jukeboxes and deployers; selection modes (round robin,
  forced round robin, prefer first); redstone stops it (read on neighbour changes, as Create);
  a use hands its item to the player. Clicking blocks with the arm item picks them (input first,
  then output), placing it takes those in range 5. Drawn as `ArmRenderer` (base, arms, head and
  claw from `ArmAngleTarget`, the held item). Not yet: the jukebox dance, crafters, the goggles.
- Deployer (`logistics/deployer.rs`): `DeployerBlockEntity`'s cycle (1000 by
  `clamp(|rpm| * 2, 8, 512)` out and back, 500 waiting), using its item as a player would through
  the engine's fake player (`PlayerRef::perform_action_scoped`: block use, `useOn`, placing
  blocks, `use`, entity interaction), punching (attacks; breaks blocks over cycles at an empty
  hand's speed off the ground), applying `create:deploying` and `create:item_application` recipes
  to what a depot or belt holds under it (`keep_held_item`, tools wear), its item handler
  (overflow, filter), a use on its back swapping items, the wrench there switching the mode, a
  deployer placed by a player using (one set without a mode punches, as Create reads it). Drawn as
  `DeployerRenderer` (pole, hand pose, held item); the block it punches cracks
  (`destroyBlockProgress`). Not yet: sandpaper, sequenced assembly, fist bumps, tool mining speeds.
- Filters (`logistics/filter.rs`): `Filter`/`FilterAmount`/`UpTo` as Create saves them; a plain
  item, the list filter (`create:filter_items`, respect components, blacklist) and the attribute
  filter (in_tag, added_by, placeable, consumable, enchanted, renamed, damaged, badly_damaged,
  not_stackable, has_name; whitelist any/all, blacklist), their components registered. Used by
  brass funnels (their amount, up to or exactly), smart chutes (also amount and power), deployers
  and brass tunnels.
- Value boxes (`logistics/value_box.rs`, `value_settings.rs`): each block's slots where Create puts
  them (`FunnelFilterSlotPositioning`, `SmartChuteFilterSlotPositioning`, `DeployerFilterSlot`,
  `SawFilterSlot`, `BrassTunnelFilterSlot`, the arm's and brass tunnel's mode slots, the creative
  motor's), hit within half a box as `testHit`. A click (not sneaking) sets a filter from the held
  item (`onShortInteract`: a filter item moves in, the old one comes back, an empty hand clears).
  Where the box takes a value (a brass funnel or smart chute that extracts, arm and tunnel modes,
  the motor's speed), holding use for 6 ticks opens Create's value board (the mod's own screen,
  drawn from `value_settings.png` and `icons.png`), placed so the current value is under the
  mouse (Create moves the mouse instead); letting go sends `ValueSettingsPacket`'s row and value
  (`create:value_settings` payload). Filters are drawn in their slots on every active face
  (`FilteringRenderer`). The hover tip, outline and value on the face looked at (`value_hover.rs`).
  Not yet: the clipboard.
- Filter screens (`logistics/filter_screen.rs`): using a list or attribute filter opens its screen,
  the mod's own screen with Create's textures and layout (not a container menu): the player's items
  below, packed in inventory order (the client API reads only non-empty stacks). Click an item then
  a slot to set it, shift-click to add it, click a slot with nothing picked to clear it; allow/deny
  and respect/ignore data; the attribute filter's reference item lists the attributes the port
  reads (`in_tag` isn't offered: tags of an item can't be listed), added as they are or inverted,
  in any/all/deny mode; trash clears. Edits go to the server (`create:filter_edit`) and are written
  into the held filter's components as `saveData` does.
- Brass tunnels (`logistics/brass_tunnel.rs`): take the stack riding in and hand it out after 2
  ticks, then every 10, in their mode (split, forced split, round robin, forced round robin, prefer
  nearest, randomize), filtered outputs first, side filters (`Filters`). Not yet: tunnels side by
  side sharing outputs, synchronize.
- Belt casings: andesite or brass casing used on a belt part; the wrench takes it off.

## Contraptions

On the engine's moving structures (`src/contraptions/`). The search carries what is stuck (slime,
honey), attached (torches, buttons, levers, ladders, signs, rails, carpets, doors, sails to every
neighbour in their plane) or glued to the start blocks; unmovable blocks (bedrock, obsidian...) stop it.

- Mechanical pistons: assemble the tick after their speed changes, push the line in front of the
  head (16 at most) or pull one block back when sticky, `clamp(rpm / 512, 0.49)` blocks a tick,
  stop at either end or when the carried blocks would hit a block, and put head, poles and blocks
  back. Create's quirks kept (a piston placed extended with a fresh block entity can't start
  pulling; losing the source keeps the fractional offset). Poles and head are drawn by the piston
  while moving (Create draws them in the contraption).
- Mechanical bearings: assemble when their speed changes or on an empty-hand click (which also
  stops them), put their blocks back when removed, turn `rpm * 0.3` degrees a tick, put the
  blocks back turned to the nearest quarter when they stop (`ROTATE_PLACE`). Windmill bearings
  toggle on use, need 8 sails, generate 1 rpm per 8 sails (1 to 16), 512 su.
- Rope pulleys: lower and raise what hangs under the magnet, bare rope picks up the first block it
  reaches; rope and magnet put back at the end. Not yet: mirrored pulleys side by side.
- Super glue (`SuperGlueSelectionHandler`, `SuperGlueSelectionPacket`, `SuperGlueRemovalPacket`,
  `SuperGlueHandler`): with glue in the main hand a click on a block picks the first corner, the box
  to the block under the crosshair is outlined with the blocks it would join (`searchGlueGroup`), the
  action bar says whether a click there confirms (closer than 24 blocks, the blocks joined), and a
  click on one of those blocks sends the box to the server, which checks it again and keeps it. The
  clicks are the client's (`interaction_key_mapping_triggered`): the server never sees them. Sneak-click
  discards the selection, punching an outlined box removes it, and glue never digs blocks. Glue in the
  off hand glues a placed block to the block it went against. 99 durability; survival wears 2 per
  area (Create's `collectGlueFromInventory` ignores `simulate`) and 1 per off-hand placement, creative
  none. Glue travels with contraptions. Kept in `horizon-mod-data/create/glue.txt`; the server sends
  each level's areas to its players (`create:glue_boxes`), outlined while glue is held
  (`contraptions/glue_view.rs`). Under a shaders/ pack the outlines go through the pack's lines program.
  Not ported: the glue face textures on the boxes, the slime particles. Checked in game:
  `ingame.py glue`.
- Actors (`contraptions/actors.rs`): drills, saws, harvesters and ploughs work while a piston,
  pulley, bearing or gantry carries them, ticked as `AbstractContraptionEntity.tickActors` before
  their controller, on the pose it set the tick before: each keeps Create's `MovementContext`
  (`BreakingPos`, `Progress`, `TicksUntilNextProgress`, `WaitingTicks`, position, motion,
  `firstMovement`, `stall`) in the controller's data. A drill or saw reaching a block it can
  break stalls the contraption until it is broken (`clamp(|animationSpeed| / 500, 1/128, 16)`
  against the hardness, falling blocks above taken first and a 10-tick wait after them); saws
  fell trees; harvesters cut ripe crops (and cane, leaves, bushes) and replant; ploughs break
  plants and till the ground under them with a fake player's diamond hoe; actors on a bearing's
  axis work every 20 ticks. What they gather goes into the inventories the contraption carries
  (chests, barrels, shulker boxes, dispensers, droppers, hoppers: `moveItemsToStorage`, through
  the engine's `set_structure_block_entity`), the rest drops at the actor. Drills and saws hurt
  what is in the block they reach. A drill, saw, harvester or plough facing the push direction
  ends a piston's line (`isNotSupportive`), and a contraption may move into what its actors
  can break (`isCollidingWithWorld`). Clients draw drill heads (turning, 700 while stalled) and
  harvester blades (rolling) from their own block entities on the structure; a bearing's top
  stops while an actor stalls it. In-game check (offscreen, real client): a piston pushed a
  drill through stone and cobblestone into its chest; a bearing's drill broke the stones around
  it (crack overlay, drops) and the drill block turned with the slime. Round
  `t3/create-contraptions` fixed what was left: the bearing's renderer kept (`keep()`) what it
  drew, so heads stayed at the assembly pose; drill heads pointed the wrong way everywhere (the
  head model points south, not up); a part drawn after `still()` took the spin before it (engine
  fix). Checked in game: standing and moving drill heads point out of the drill's front.
- Portable storage interfaces (`contraptions/psi.rs`, `PortableStorageInterfaceMovement`): a
  moving interface reaching a standing one that faces it connects them (`Timer`, `Distance`,
  `Powered`), the contraption stalls at it until nothing went through for 60 ticks, and the
  standing interface's item handler is all the contraption's inventories
  (`contraptions/storage.rs`). Drawn as `PortableStorageInterfaceRenderer` (middle and top out
  by the distance). Harness: a hopper empties a carried chest as in Create. Not checked in game
  (the in-game run was cut by the wasm budget, see below).
- Carried inventories open on a player's use (`contraptions/interact.rs`): the client casts the
  view against carried chests, barrels, shulker boxes, dispensers, droppers and hoppers and
  sends `create:contraption_interact`; the server opens a chest menu and writes it back into
  the structure (each tick while open, on close). Clicks are the mod's (`open_menu` moves
  nothing): pick up, place, split, shift-move, number keys. Checked in game: an empty-hand use on
  a chest on a stopped bearing opened it with its items; the click handling came after that check.
- Deployers on contraptions (`DeployerMovementBehaviour`): take an item their filter lets
  through from the inventories, use or punch through the shared `logistics::deployer::act`,
  stall while breaking, keep what they hold when the contraption stops, pole and hand drawn on
  the structure. A moving deployer paves (harness `deployer_piston_paves` matches since the
  engine's fake player stopped obstructing its own placement).
- Clockwork bearings (`contraptions/clockwork.rs`): hour hand (front block and what it holds)
  and minute hand (from the first block past the hour hand's straight run), turning to the day
  time at `|rpm| * 0.3` (hours at half) by `ClockHands` (hours first, minutes first, 24-hour
  dial), both put back unturned when the speed drops to 0; the top turns with the hour hand.
  Harness and in game (player-placed, 7:30) match Create's angles.
- Chassis (`contraptions/chassis.rs`): linear (joined chassis of the same kind and axis, the
  line off each sticky end up to the range, and off a plain end the way a piston pushes) and
  radial (blocks within the radius across the axis off each sticky side); slime balls or super
  glue make faces sticky (all, when the clicked one already is), sneaking empty-handed clears;
  range 1 to 16 (8) on the value box, with a wrench only. As in Create, every carried block now
  pushes what is in front of it the way a piston moves (`forcedDirection`). Harness matches;
  in game a player-placed linear chassis made sticky with a slime ball took its column.
- Mechanical drill standing still (`processing/drill.rs`): `BlockBreakingKineticBlockEntity`
  with the lazy tick, the head drawn turning. Not yet: the cobblestone generator shortcut.
- Movement modes (`ScrollValue`, the value box on the sides of pistons and bearings and the top
  of pulleys, Create's icons): always place, place only where it started (pistons at their
  starting extension, bearings within 22.5 degrees of their start), never place (the
  contraption is kept, waiting for the next change of speed).
- Placement: bearings and drills face as `DirectionalKineticBlock`, pistons, gantry carriages
  and deployers as `DirectionalAxisKineticBlock` (shaft lined up with one beside them), rope
  pulleys as `HorizontalAxisKineticBlock`. Not checked with a player's click yet.
- Gantries (`contraptions/gantry.rs`): a carriage on a gantry shaft takes itself, the block in
  front and what sticks to them when the shaft starts turning and can carry it (start, middle or
  end part by direction), moves `clamp(-rpm / 512, ±0.49)` a tick along the shaft from the
  mod's level tick (the moving gantry belongs to no block entity), stops where the shaft ends,
  is powered or stops turning, or when it would hit a block. A powered shaft turns the carriage
  through its pinion (`getGantryPinionModifier`); the carriage draws its shaft and its cogs
  turning at half its speed (`GantryCarriageRenderer`; checked in game standing). The
  carriage's parts and its actors are drawn while the gantry moves (rendering round).
- Not yet: cart assemblers and minecart contraptions (the assembler is no rail in the port: its
  `rail_shape` property, `minecart_pass`, a structure following the cart), seats, fluid
  interfaces, clockwork hands' actors on the minute hand.

## Not done yet (next)

- Logistics: diagonal and fan-driven chutes, connected brass tunnels.
- Processing: basin side outputs.
- Polish: connected textures for casings and windows (Horizon reads OptiFine CTM; Create's sheets
  would need converting at prepare time),
  belt texture scrolling, machine particles, goggles overlay, copper weathering.
- Contraptions: cart assemblers, seats (see Contraptions).
