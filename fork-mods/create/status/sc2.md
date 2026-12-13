# SC2 — schematicannon (and SC1 follow-ups)

Branch `t3/port-schematicannon`, game build `g2` (no engine change; wasm mod only).

## Where things are
`src/schematics/cannon/`:
- `entity.rs` — `SchematicannonBlockEntity` on the server: `tickPrinter` (up to 1000 skips a tick),
  `initializePrinter`, `shouldPlace` / `shouldIgnoreBlockState` with the four replace modes, skip
  missing, skip block entities, fuel (`refillFuelIfPossible`: slot first, then gunpowder from the
  inventories beside it; 400 shots per gunpowder; a creative crate beside it: no fuel, no items),
  `findInventories` (6 sides, every 30 ticks and 100 while running), `LaunchedItem` (flight time
  `max(10, sqrt(sqrt(d²)) * 4)`, lands with `placeSchematicBlock`: not extended, not waterlogged,
  composter/cauldron emptied, flags 18, `#create:safe_nbt` data, then the door's / tall plant's
  upper half and the bed's head), `tickPaperPrinter` (book → checklist, 0.05 a tick),
  `finishedPrinting`, `ConfigureSchematicannonPacket`, `setPlacedBy` (default yaw).
- `printer.rs` — the walk (`SchematicPrinter` as the cannon uses it: box order, deferred blocks,
  entities last) and its saved keys.
- `requirement.rs` — `ItemRequirement` (special cases: slabs, eggs, pickles, snow, farmland/path,
  tall grass/fern, encased shafts/cogs/pipes, blaze burner, belts, item frames, armor stands) and
  `MaterialChecklist` (the written book, 5 entries a page, gathered / missing marks).
- `client.rs` — `SchematicannonRenderer` (connector and pipe aimed at the target, interpolated
  between targets, recoil, launched blocks drawn as blocks at 0.3 on their arc with the spins, items
  for entities, the 10-cloud puff) and `SchematicannonScreen` (fuel, progress, checklist progress,
  status with the missing item, play/pause/stop with indicators, placement options with tooltips
  and the shift descriptions, slot hints, fuel tooltip, the big cannon item).
- `mod.rs` — registration (block entity, 5-slot container with menu `create:schematicannon`, slot
  rules, item part, payload `create:configure_schematicannon`), the menu's data slots.
- `tools/decl/sc2.py`, `content/data/create/horizon/menu/schematicannon.json`.

State: everything Create saves is in the block entity's data under Create's keys (`Status`, `State`,
`Running`, `Progress`, `PaperProgress`, `RemainingFuel`, `AmountPlaced`, `AmountToPlace`,
`MissingItem`, `Options`, `Printer`, `FlyingBlocks`, `DefaultYaw`). The loaded schematic and the
cooldowns are in memory, as Create's are; after a restart the cannon loads the schematic again and
restarts the walk, skipping what stands (as Create does). Flying blocks carry `HorizonLaunched`
(game time) so clients animate them without a sync each tick; the screen reads the menu's data
slots.

## Checked in game (`ingame.py sc2`, survival, screenshots in `.local/create-95/shots/sc2/`)
- `cannon_prints`: placed from the hotbar in survival (item used up), chest + barrel of blocks
  beside it, opened with an empty hand; schematic, book and one gunpowder put in by clicks; status
  "ready"; the checklist book comes out listing the blocks (stone bricks ×2 ...); play → blocks fly
  (`flight_*.png`: pipe aimed at the build, a wool block mid-arc), "finished", the empty schematic
  in the output, the block list equals the schematic (door both halves, torch, stairs, log axis,
  Create shaft), both inventories emptied exactly, fuel 400 − 9.
- `cannon_missing_skip_reload`: two cannons side by side without glass. The first pauses on
  "missingBlock" (screen shows "Missing Item:" + glass); save and quit, open again mid-print: it
  keeps its schematic and progress; play + glass in the chest → finished, full list. The second,
  with "skip missing" set by clicks in its screen, finishes with everything but the glass.
- `cannon_broken_running`: mined with a pickaxe while printing: drops itself, the schematic and
  the gunpowder; blocks it had not shot yet stay unbuilt (blocks in flight are lost, as in Create).

## SC1 follow-ups (with g2)
- Hologram from `render_assets().block_state_models` (opaque; coloured-quad fallback kept for
  states without models or over the instance budget) — `shots/sc1/print_hologram.png`.
- Table folder button → `host.open_data_folder("schematics")` (not clicked in the check: it opens
  a file manager).
- 256 KB upload limit only when `has_singleplayer_server()` is false (not checked in game: needs a
  dedicated server).
- `sc1` check uses the real Left Alt (`horizon-ctl key alt`) for the tool wheel; no rebinding.
- Sample files recreated in `/home/benceb/workspaces/horizon/.local/sc1/nbt/{vanilla,create}`
  (`plains_small_house_1.nbt` from the 26.3 client jar, `gauges.nbt` from Create 6.0.10's jar). Run
  with `SC1_SAMPLES=/home/benceb/workspaces/horizon/.local/sc1/nbt` from a worktree. Both sc1
  checks pass (house 153 blocks, gauges 37 blocks).

## Not done / differences
- Belts are placed block by block, not as `LaunchedItem.ForBelt` (`BeltConnectorItem.createBelts`):
  a printed belt's block entities don't link up. They fly as a shaft, as in Create.
- A clipboard in the list printer slot is accepted but gives a written book (no clipboard
  checklist: X2's clipboard data isn't used here).
- Water: Create's printer puts water back into waterlogged positions at the end; not ported.
- Entities (item frames, armor stands) are launched and summoned by the code but not checked in game.
- Sounds (launch, finish) are played on the server but not heard in the checks (audio off).
- Neighbour inventories are looked up every 30 ticks (and 100 while running), not on
  `neighborChanged` (no hook used): a chest placed beside a running cannon counts within 1.5 s.
- The screen is 251 tall like Create's: at 1280×720 (GUI scale 3) its top is clipped, as in Create.
- `player.py sc2` (block-list parity against Java Create) not run; the in-game check compares with
  the schematic file instead.
- No ENGINE_REQUESTS filed.
