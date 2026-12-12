# SC1 — schematic table, schematic, schematic and quill

Branch `t3/create-schematic-table-item-quill` (head: see `git log`), game build `g1`.

## For SC2 (schematicannon): the data model and the placement

Everything a printer needs is in `src/schematics/core/`, independent of the client:

- `template.rs` — the data model. `Schematic { size, palette: Vec<State>, blocks: Vec<Block>,
  entities: Vec<Entity>, data_version }`, read and written as vanilla's structure file
  (`Schematic::from_file` / `to_file`, gzip NBT; `palette` or the first of `palettes`; `size` as an
  int list or int array). Files Java Create and vanilla write load unchanged and write back equal
  (`files_on_disk_load_and_round_trip`: 140 Create ponder files and 36 vanilla village houses).
  Palettes are read in both forms: 26.3 writes `{id, properties}`, older files (Java Create
  1.21.1) `{Name, Properties}`. We write the 26.3 form; `State::to_legacy_nbt` gives the old one,
  which the datafixer (`upgrade`) is fed for older files.
  `State` is a block id with sorted properties (`State::parse("minecraft:oak_stairs[facing=east]")`,
  `to_command()` for `block_state_id`). `Builder` is `fillFromWorld`'s order (full blocks, others,
  block entities; each by y, x, z; palette in first-seen order).
  - `Schematic::placed(anchor, settings, with_air) -> Vec<Placed { pos, state, nbt }>`: every block
    where the placement puts it, its state mirrored then turned (structure void always left out).
  - `Schematic::placed_entities(anchor, settings)`, `bounds(anchor, settings)` (inclusive box).
- `transform.rs` — the placement. `Settings { rotation: Rotation, mirror: Mirror }` with vanilla's
  names (`none`, `clockwise_90`, ...; `left_right`, `front_back`) and ordinals (the sync packet's).
  `Placement::new(anchor, settings).world(local)` = `StructureTemplate.calculateRelativePosition`
  with the pivot at 0 (mirror first: LEFT_RIGHT flips z, FRONT_BACK flips x; then CW90 → (-z, y, x),
  CCW90 → (z, y, -x), 180 → (-x, y, -z)), plus the anchor. `transform_state` turns and mirrors a
  state by its properties (facing, axis, rotation 0-15, north/east/south/west, hinge, chest type,
  stair shape, rail shapes, orientation, ...), as `BlockState.rotate/mirror` do for vanilla's blocks.
- `printer.rs` — `SchematicPrinter`'s walk: `Printer::new(&schematic, anchor, settings, with_air)`,
  `next() -> Option<Target::Block { pos, state, nbt } | Target::Entity { pos, yaw, nbt }>`; the box
  x fastest, then z, then y; deferred blocks (gantry carriage, mechanical arm, torches, rails, doors,
  ...) after the rest; entities last. `save()` / `restore()` keep the place across restarts with
  Create's keys (`CurrentPos`, `Anchor`, `EntityProgress`, `PrintStage`, `DeferredBlocks`).
- `server.rs`
  - `load_upload(host, owner, file)`: the file a schematic item names, from the world's
    `horizon-mod-data/create/uploaded_schematics/<owner>/<file>` (Create's `uploaded_schematics`).
  - `upgrade(host, &mut schematic)`: palette, block entity and entity data brought up to the game's
    DataVersion (`upgrade_block_state_nbt` etc.) when the file is older; a file without one is
    treated as 500, as vanilla does.
  - `place_block(host, level, pos, &state, nbt)` (`BlockHelper.placeSchematicBlock` as the creative
    print uses it) and `summon(...)` for entities.
- `mod.rs` — `Item::of(stack)` reads a schematic item's placement (`create:schematic_file`,
  `_owner`, `_deployed`, `_anchor`, `_rotation`, `_mirror`, `_bounds`); `new_schematic(file, owner,
  size)` is `SchematicItem.create`.

## Where files live (plan risk 8)
- Client: `horizon-mod-data/create/schematics/` in the game folder (the mod's `data_files`). The quill
  saves there; the table lists and uploads from there. Java Create's files copied in work as they are.
- Server: the world's `horizon-mod-data/create/uploaded_schematics/<player>/` (`world_data_files`),
  10 files per player (the oldest goes, `maxSchematics`).
- A save is read on the server (it has every block entity's full data, which the client lacks) and
  the file is sent back to the client in pieces; with "convert" the server also keeps it as an upload
  and turns the quill into a schematic (`InstantSchematicPacket`).

## Works
- Schematic and quill (`SchematicAndQuillHandler`): use picks the first, then the second corner (the
  block hit, the one above for a top face that can't be replaced, 75 blocks out); ctrl picks a point
  in the air `range` out, ctrl-scroll changes the range (1-100) or, with both corners set, pushes the
  face under the view in or out (with the dimensions in the action bar); sneak-use discards; the
  outline in Create's colour with the moved face highlighted. A third use opens the prompt
  (`SchematicPromptScreen`: name field 35 chars, discard / save / save-and-convert buttons, Enter
  saves); the file name is slugged and numbered past taken ones (`findFirstValidFilename`), the
  fallback name when empty; "saved" in the action bar when the file arrives.
- Export (`SchematicExport`): plain air left out, structure void → air, block entity data, entities
  (not players), DataVersion. Read over ticks (8192 blocks a tick).
- Schematic table (`SchematicTableBlock/BlockEntity/Menu/Screen`): template `minecraft:crafting_table`
  (the engine opens block menus only for menu-class templates) with `"menu": "create:schematic_table"`
  in its block file; Create's shape, facing on
  placement, immovable; the menu's two slots (input takes empty schematics, schematic and quills and
  schematics; output takes nothing) and the player inventory where Create puts them; the screen's
  background, title (uploading / finished), file list (scroll selection, natural sort), upload,
  refresh and folder buttons, progress bar (chased as Create's), the schematic drawn big beside it.
  Upload (`ClientSchematicLoader` / `ServerSchematicLoader`): begin, 1024-byte pieces every 11
  ticks, finish; the empty schematic used up at the start; idle uploads time out after 600 ticks;
  the schematic item (owner, file, bounds) put in the output.
- Schematic (`SchematicHandler`, `SchematicTransformation`, tools, `ToolSelectionScreen`,
  `SchematicHotbarSlotOverlay`): the hotbar slot marker; the tool wheel on the `create.keyinfo.toolmenu`
  key (Left Alt, rebindable in Controls): hold, scroll, let go; Deploy / Move / Move Y / Rotate / Flip
  / Print with Create's rules (`getAnchor`, `fromAnchor`, `toSettings` — both mirrors are a half
  turn); the box outline, the face under the view, the rotate axis; the placement synced to the
  server item 10 ticks after a change (`SchematicSyncPacket`); Print (creative) places the whole
  schematic at once (`SchematicPlacePacket`), over ticks for big ones, then the schematic is
  undeployed.
- Hologram: see "Differences".

## Differences from Create (and why)
- The hologram is see-through coloured faces (each block's map colour, shaded by face), not block
  models: a mod can't draw an arbitrary block state's model yet (ENGINE_REQUESTS SC1-1, E0's request).
  It shows exactly where the print will put each block. The turn and flip snap (the move eases).
- The folder button can't open the OS file browser (SC1-3).
- No 256 KB upload limit on dedicated servers (no single-player query, SC1-4).
- `SchematicEditScreen` (the exact-placement screen) is not ported yet.
- Brittle-block deferral uses a name list (torch, rail, button, door, ...) instead of
  `BlockMovementChecks.isBrittle`.

## Checked in game (`ingame.py sc1`, all PASS, build g1 + this branch's hmod)
Real player actions on an offscreen client; shots in `.local/create-95/shots/sc1/`.
- `schematic_save_print`: a 3x2x3 build (chest with diamonds, stairs, log, shaft, torch...) picked
  with two quill clicks (the far corner out of reach, through the outline clip), saved as "SC1 Test"
  through the prompt → `sc1_test.nbt` with the same 10 blocks and the chest's items; table upload
  turns an empty schematic into it; deploy + Print places the same blocks and the diamonds; a second
  print turned once on the tool wheel turns the stairs (east → south) and the log (x → z).
- `schematic_files`: a vanilla 26.3 village house (`plains_small_house_1.nbt`, 153 blocks) and a
  Java Create ponder file (`gauges.nbt`, 37 blocks) copied into the folder, picked from the table's
  list, uploaded and printed in full.
- Shots looked at: quill outline, save prompt, table list/done, tool wheel (Create's layout and
  texts), hologram, printed builds.
- Not checked in game: the Move/Flip tools by hand (Rotate and Print are), ctrl range/face resize,
  dedicated-server uploads by several players.

The check rebinds the tool menu key to G (horizon-ctl has no Alt key, SC1-2) and relaunches.
