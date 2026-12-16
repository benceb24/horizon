# Moving structures

A moving structure is a set of blocks a server mod takes out of a level and moves as one rigid body:
Create's contraptions (a mechanical bearing's windmill, a mechanical piston's slab, a gantry, a rope
pulley, a minecart contraption). The engine keeps the structure, moves and turns it, draws it on
every Horizon client near it, lets players and entities stand on it and be pushed by it, saves it
with the world, and puts its blocks back when the mod asks. The mod decides when to assemble, how
the structure moves and when to stop, as Create's controllers do.

```rust,ignore
use mod_api::{StructureAssembly, StructureMotion, StructurePose, quaternion_axis_angle};

// In a hook of the level the blocks are in (a block entity tick, `level_tick_post`, a command):
let assembly = StructureAssembly::new(anchor, positions, [0.5, 0.5, 0.5]) // turn about the anchor's centre
    .with_kind("create:bearing")
    .with_data(my_data);
let id = host.assemble_structure(level, &assembly)?;

// Each tick, drive it: a bearing sets its angle...
let info = host.structure_info(id).unwrap();
host.set_structure_pose(id, StructurePose {
    position: info.pose.position,
    rotation: quaternion_axis_angle([0.0, 1.0, 0.0], angle_degrees),
})?;
// ...or let the engine move it with no call per tick.
host.set_structure_motion(id, StructureMotion {
    spin_axis: [0.0, 1.0, 0.0],
    spin_degrees: 4.5,
    ..StructureMotion::default()
})?;

// Later, from a hook of the same level: blocks go back, turned to the nearest quarter turns.
let report = host.disassemble_structure(id)?;
```

All of it is on `ServerHost` and works the same from a native and a WebAssembly mod. A call crosses the
wasm boundary once per structure, never once per block: a driven structure costs one
`set_structure_pose` per tick, a steadily moving one none.

## Coordinates

Blocks are kept at **local positions** relative to the **anchor** (`StructureAssembly::anchor`, local
`[0, 0, 0]`). The **pivot** is a local point (relative to the anchor's corner) the structure turns
about. Its **pose** is where the pivot is in the level and its turn, a unit quaternion `[x, y, z, w]`:

```text
world = pose.position + rotation * (local - pivot)
```

A new structure starts at `anchor + pivot`, unturned, so nothing moves on assembly. Quaternions turn
counterclockwise looking from the axis' positive end (`quaternion_axis_angle([0, 1, 0], 90)` takes
south to east, vanilla's `Rotation.COUNTERCLOCKWISE_90`). The vocabulary has the plain maths a mod
needs without asking the game: `quaternion_axis_angle`, `quaternion_mul`, `quaternion_rotate`,
`quaternion_inverse`, `pose_to_world` and `pose_to_local`, and on `MovingStructureInfo` the methods
`to_world`, `to_local` and `world_block` (the level block a carried block's centre is in now).

## Assembly

`host.assemble_structure(level, &assembly)` reads every position's state and block entity data, then
removes the blocks as a piston moves them (no drops, `UPDATE_MOVE_BY_PISTON`), and
only then tells their neighbours, so a torch or a rail on a carried block does not pop off on the
way. Each block entity leaves without its removal side effects (`UPDATE_SKIP_BLOCK_ENTITY_SIDEEFFECTS`,
as Create calls `removeBlockEntity` first): a chest spills nothing, since its items ride in the carried
data, and no part's `pre_remove_side_effects` runs. Air is left out; a waterlogged block leaves its
water behind. Which blocks to carry is the mod's
decision (Create's `BlockMovementChecks`: attached blocks, chassis, glue): the engine moves what it is
given.

It refuses with nothing changed, as `MovingStructureError`:

| Refusal | When |
| --- | --- |
| `Unavailable`, `Stale` | Off a server, or a level handle from an earlier open of the world |
| `LevelNotActive` | The level is not the one being ticked: call from a hook of that level |
| `Empty` | Every position was air |
| `TooManyBlocks { limit: 4096 }` | More blocks than `MOVING_STRUCTURE_MAX_BLOCKS` |
| `TooFar { limit: 64 }` | A block more than `MOVING_STRUCTURE_MAX_REACH` from the anchor along an axis |
| `NotLoaded { pos }` | A position outside the build height or in a chunk not loaded |
| `LevelFull { limit: 256 }` | The level already has `MOVING_STRUCTURE_MAX_PER_LEVEL` structures |
| `NotFinite` | A pivot, pose or motion with NaN or infinity, or a rotation not of unit length |

`StructureAssembly::kind` is your own name for the structure (`create:bearing`) and `data` your own
compound; both are saved with it and come back in `MovingStructureInfo`.

## Moving

- `set_structure_pose(id, pose)` puts it there now. Clients draw it moving there smoothly over the
  tick. A rotation within 1e-3 of unit length is normalised; a longer or shorter one is refused.
- `set_structure_motion(id, motion)` makes the engine add `velocity` (blocks per tick) to its position
  and turn it `spin_degrees` about `spin_axis` (through the pivot) every server tick, before the
  level's entities tick, until it is set again. `StructureMotion::default()` stops it.

The engine does not stop a structure at a wall: like Create's bearing and piston, the controller
checks where it may go. A disassembly into an occupied place drops what can't be placed.

## Disassembly

`host.disassemble_structure(id)` snaps the turn to the nearest of the 24 quarter-turn orientations
(`nearest_quarter_turns`) and the anchor to the nearest block, then places each block at its turned
position: its state turned with it (vanilla's `BlockState.rotate` about y, which mods' `rotate` part
answers; the `facing` and `axis` properties about x and z, kept where the block has no such value),
its block entity data loaded back, neighbours told once every block is in. A block already in a carried
block's place is broken (dropping what it drops) and the carried block placed, as Create's
`addBlocksToWorld` does; where that block can't be broken, or the carried block has no collision box
and it has one, the carried block's loot drops there instead. The `DisassemblyReport` gives where the anchor landed, the quarter turns
used (about x, then y, then z), and how many blocks were placed and dropped. The structure is gone
after, and its clients forget it.

Disassembly refuses `Unknown` for an id that is gone and `LevelNotActive` outside its level's tick.

## Reading structures

- `structure_info(id)`: level, kind, origin (the anchor's place at assembly), pivot, pose, motion,
  block count, local bounds and the mod's data.
- `structure_blocks(id)`: every `CarriedBlock` (local position, state, block entity data). They don't
  change while it moves, so read them once: a drill or a harvester keeps the positions of its actors
  and works out each tick where they are with `info.world_block(pos)`, then acts on the level there.
- `level_structures(level)`: the level's structures, oldest first. Structures are saved with the world
  (`data/horizon/moving_structures.dat`) and keep their numbers, so after a load a mod finds its own
  again by number (kept in a controller's block entity) or by `kind`.
- `set_structure_data(id, data)` replaces the mod's data; clients get it with the structure.
- `set_structure_block_entity(id, pos, nbt)` replaces the block entity data of the carried block at
  local `pos`: what a moving inventory holds (a drill filling a carried chest). It goes back into the
  level with the block on disassembly. Clients are sent the data without its `Items` (the form
  again when that part changes), to draw it from.
- `set_structure_block(id, &CarriedBlock::new(pos, state, nbt))` replaces the state and block entity
  data of the carried block at local `pos`, as Create's `Contraption.setBlock` opens a sliding door on
  a moving train. Clients get the new form at the end of the tick; drawing and collision follow it,
  and disassembly puts back the new state. Only blocks the structure carries can change; air is
  refused.
- `set_structure_vehicle(id, Some(entity))` seats the structure on an entity, as Create's
  contraption entity rides a minecart: the vehicle counts as ridden (a minecart slows as a ridden
  one and takes no other rider). The structure doesn't follow it by itself: the mod sets its pose
  each tick. The seat isn't saved; seat it again after a load.
- `remove_structure(id)` takes a structure away without putting its blocks back and returns them
  (`CarriedBlock`s, as `structure_blocks` lists them); `restore_structure(level, &assembly, &blocks)`
  makes one from such blocks, positioned about `assembly.anchor`, without touching the level. Create
  keeps a picked-up minecart contraption in an item this way.
- On a client, `host.client_structures()` lists the structures the client was sent with their pose
  this tick and the server's mod data: what a client mod draws extra parts on.

## Seats: entities kept on a structure

A structure has no passengers of its own. Create's seats on a contraption or a train carriage are an
entity of the mod's (a `minecraft:interaction`, say) that the engine keeps at a point of the structure:

```rust,ignore
let seat = host.summon(dimension, "minecraft:interaction", info.to_world(local), nbt)?;
host.structure_attach_entity(id, host.entity(seat)?, local)?; // local: anchor-relative, in blocks
// Later: host.structure_detach_entity(seat_ref) lets it go where it is.
```

- After the poses are set each tick (by a structure's motion, and again after the level's
  `level_tick_post`, where mods drive structures), the server puts each attached entity at
  `pose × local`. Only its position changes; it is not turned. What rides it rides along, and a mob
  riding it turns with the structure.
- Clients are told which entities are attached (`horizon:structure_sync`, kind 3) and put their copy
  of each, and its riders, at the pose the structure is *drawn* at, so a seat never lags its
  structure, even on a minecart or a fast train. The window's player riding one turns their view
  with the structure each frame, as Create's `ContraptionPlayerPassengerRotation` turns it.
- The attachment is saved with the structure by the entity's UUID; after a load the entity is found
  again when its chunk loads. `structure_attached(id)` lists the attached entities (those loaded);
  on a client `client_structure_attached(id)` lists them with where the window draws each this
  frame (for picking or drawing a seat).
- An entity is attached to one structure at a time: attaching it again moves it. Disassembly and
  `remove_structure` end every attachment of the structure; the entities stay where they are, so a
  mod discards its seat entities first. A player can't be attached (seat them on a seat instead).
- While an attached entity is gone (unloaded, killed or discarded) nothing is placed, and the
  attachment waits for its UUID. A mod detaches a seat it killed.

## Fast structures

A structure may move fast: trains reach 40 m/s, 2 blocks a tick. What stands on it is carried by the
point it stands on each tick, and the window's player is drawn moving over the tick as the structure
is, so riding stays smooth at any speed. A player who jumps on a moving structure stays in its frame
while over it (inside its footprint, above its lowest block): they land where they jumped from. One
who walks off its edge falls. Clients are also told each tick which items and mobs stand on a moving
structure and where, and draw them with it, so they don't trail behind the structure by the
entity sync's delay. `fork-mods/structure-demo` has the scenes that check it (`/structdemo fast`,
`/structdemo turn`).

## Logging from a mod

A WebAssembly mod has no standard output. `host.log(ModLogLevel::Info, "...")` (on every host, both
sides) writes a line into the game's log, marked with the mod's id (`[structdemo] ...`, log target
`horizon::mod`). Lines are cut at 4096 bytes, and past 200 lines a second a mod's lines are dropped
with one line saying how many.

## What touches a structure

- **Collision.** Each carried block's collision boxes stop the window's player and the server's items,
  primed TNT and falling blocks as a boat's box does (`EntityGetter.getEntityCollisions`), so they
  stand on it, walk on it and bump into it. A turned block's box is the box round its turned corners:
  exact for quarter turns. Between quarter turns it is too wide (up to 1.41 blocks at 45°); about
  the vertical axis its height stays exact (a turntable's top stays flat), but a player standing
  beside a block on a turning structure is nudged away from it a little each tick until the turn
  reaches a quarter. Gaps between blocks stay open.
- **Carrying.** A player, item or mob standing on a structure moves with the point it stands on,
  turned with it: a player on a turning platform goes round and turns its view with it. The window's
  player is carried by its client before it moves (its moves are its own), items and mobs by the
  server.
- **Pushing.** What a structure moves into is pushed out of it the shortest way, upward first, so a
  piston-moved slab shoves a player and a rising platform lifts what is on it.
- **The server's checks.** Standing on a structure counts as ground for the floating kick and the
  anticheat's ground check.

## On clients

The server tells each Horizon client a structure once it tracks the chunk of its pivot or one beside
it (`horizon:structure_sync`), then its pose each tick it moved, and forgets it for that client when
the client stops tracking it or it is disassembled. This works the same for single player (its
server thread), LAN guests and dedicated servers. A vanilla client is never sent structures and sees
the blocks vanish on assembly and come back on disassembly.

The client meshes a structure's blocks once from their baked models, leaving out faces between two of
its solid blocks, and moves the mesh to the pose between the last tick's and this tick's each frame.
Each block is lit by the level's light where it is now.

Carried block entities are drawn with the structure, as Create's contraption renderer draws its
`renderedBlockEntities`: vanilla block-entity models (a chest with its lid shut, a sign's text) are
meshed with the blocks (banner patterns and player heads' skins not yet), and a mod's block entity is drawn by its mod's
`block_entity_submit` each frame in its block's own frame, then moved with the structure. The mod
gets the carried data with `HorizonCarriedBy` (a long, the structure's id) added, and `event.pos`
is where the block was when the structure was put together: a renderer that sees the key draws
the block as it looks carried (Create stops its kinetic parts and draws its actors' moving parts
the way `renderInContraption` does). What a renderer keeps (`keep()`) with nothing turning is drawn
again without asking it until the structure is sent again.

## Limits and what is not there yet

- A structure is not an entity: it has no `EntityRef`, no passengers of its own (attach a seat
  entity with `structure_attach_entity`), and entity selectors do not find it.
- Carried blocks don't tick and their block entities don't run while carried (Create's
  `MovementBehaviour` actors are the mod's: read the blocks and act on the level).
- Mobs' own movement does not collide with structures yet: they are pushed out and carried by the
  server's pass each tick, but a mob walking into a structure's side is pushed back rather than
  stopped.
- A structure does not stop at a wall, and crossing into another level is not supported.
- The design for a fuller carrier (`docs/design/mod-api/moving-structures.md` in the repository, and
  its disabled pieces in `horizon-world::carrier`) remains the long-term direction: transactional
  ownership, oriented-box contact with swept stops, carried block entities that tick.
