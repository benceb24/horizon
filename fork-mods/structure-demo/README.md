# Moving Structure Demo

The smallest use of the engine's moving structure API
([docs/modding/src/how-to/world/moving-structures.md](../../docs/modding/src/how-to/world/moving-structures.md)),
and its test in a real game. A WebAssembly mod against this checkout's mod API.

- `/structdemo spin <pos> <ticks>`: puts a gold block (the "bearing") at `pos`, builds a 3x3 oak
  floor above it with a furnace facing east and oak stairs facing north on it, assembles the floor
  into one structure turning about its centre block, spins it 4.5 degrees a tick about the vertical
  axis (`set_structure_motion`, no call per tick) and after `ticks` ticks puts it back
  (`disassemble_structure`). 20 ticks is a quarter turn: the furnace then faces north and the stairs
  west; 40 ticks a half turn.
- `/structdemo slide <pos> <ticks>`: the same floor, slid a tenth of a block east every tick by a pose
  the mod sets each tick (`set_structure_pose`), then put back: 30 ticks moves it three blocks east.
- `/structdemo fast <pos> <ticks>`: the same floor with a seat (a `minecraft:interaction` kept on
  its south-west block with `structure_attach_entity`). It holds still 60 ticks (time to step on,
  summon a mob or `/ride @p mount @e[type=interaction,limit=1,sort=nearest]`), slides 2 blocks a
  tick east for `ticks` ticks (a train at 40 m/s), rests 20 ticks and is put back, seat discarded.
- `/structdemo turn <pos>`: as `fast`, but at 1 block a tick along 20 blocks east, a quarter circle
  of radius 8 to the left (turning to face north) and 20 blocks north.
- `/structdemo poses`: logs each tick's pose of every moving demo structure into the game log with
  `Host::log` (`[structdemo] structdemo pose #1 tick 12 at ...`); again to stop.
- `/structdemo carry <pos> <dx>`: moves the vehicle with a rider nearest `pos` `dx` blocks east
  with `entity_teleport_to` and says where the vehicle and its riders are after.
- `/structdemo throw <pos>`: spawns a snowball thrown straight up (`spawn_entity`,
  `SpawnBody::Thrown`).
- `/structdemo status`: the level's structures and where they are, with each seat, where the
  structure keeps it and where its riders are.
- `/structdemo stop`: puts back every demo structure of the level now, also one a save brought
  back still spinning (found again with `level_structures` and its kind).

The result of each disassembly is broadcast in chat: `structdemo: #1 put back at [x, y, z], turns
[0, 1, 0], 11 placed, 0 dropped`.

## Build and run

```sh
cargo build -p cargo-horizon-mod
cd fork-mods/structure-demo && ../../target/debug/cargo-horizon-mod horizon-mod build --wasm
```

Copy `target/horizon-mod/structdemo.hmod` into the instance's `horizon-mods/` and turn it on
(`mod.structdemo:true` in `horizon-mods.txt`). Stand on the floor while it spins to ride it.

## In-game check

`python3 ingame_check.py --target <dir with horizon-client and horizon-ctl>` drives a real
player through every scene in an offscreen game (its own Xvfb display, a scratch game dir under
`.local/e0-ingame`) and prints PASS/FAIL lines: the fast floor (standing, walking, jumping; a
pig and a stick on it), the turn standing and seated, a pig on a seat, a passenger after
`entity_teleport_to`, a thrown spawn, `Host::log`, and a seat after a save and reload.
Screenshots go to `--shots`; the per-frame pose log (`HORIZON_STRUCTURE_FRAME_LOG`) is saved as
`frames.log` in the work dir.
