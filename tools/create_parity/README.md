# Create parity harness

Compares the real Create mod with Horizon's port of it (`fork-mods/create`) by playing the same scenes on two
servers through RCON and diffing what commands read back. Results: [REPORT.md](REPORT.md).

- **Oracle:** NeoForge 21.1.233 (Minecraft 1.21.1) with Create 6.0.10 and nothing else (Create carries
  Flywheel, Ponder and Registrate inside its jar). Installed by the repository's dev-only NeoForge tooling
  (`tools/neoforge_oracle.py install()`, under `.local/neoforge-oracle/21.1.233`) and run in an
  `eclipse-temurin:21-jre` container (`horizon-create-parity-oracle`, no restart policy) on
  `127.0.0.1:25601`, RCON `127.0.0.1:25611`.
- **Horizon:** the dedicated server built from this checkout (`target/release/horizon-server` beside
  `horizon-client` and `horizon-wasm-std.wasm`), the port's `create.hmod` in `horizon-mods/`, on
  `127.0.0.1:25602`, RCON `127.0.0.1:25612`.

Both get a fresh flat world, peaceful, offline, in `.local/create-parity/{oracle,horizon}`.

## Why not `tools/parity.py`

The repository's vanilla harnesses (`tools/test_<name>_parity.py`, a Java oracle class run on the 26.3 jars,
and a Rust probe) compare pure functions. Create's behaviour lives in block entities ticking in a running
world, and Create only exists for 1.21.1 on a mod loader, so this harness follows the per-mod harness of
[docs/modpacks.md §6](../../docs/modpacks.md#6-the-java-oracle-and-per-mod-harnesses) instead: the mod in a
dev-only NeoForge server (the same `tools/neoforge_oracle.py` install), the port in Horizon, both driven over a
socket. RCON is the socket: both servers already serve it, so no exporter mod and no probe binary are
needed, and the scenes are plain commands. Like `tools/mod_port_harness.py`, it needs the user's own jars,
so it isn't a `tools/parity.py` harness; its results stay in `.local/create-parity/results/`.

## Run

```sh
# once: the oracle's NeoForge (copies or downloads the 21.1.233 installer into .local/neoforge-oracle)
# Horizon's server, the mod tools and the mod:
cargo build --release -p horizon-game --no-default-features --bin horizon-client
cargo build --release -p horizon-server -p cargo-horizon-mod
python3 fork-mods/create/tools/prepare.py --jar <create-1.21.1-6.0.10.jar> --resources <prepared 26.3> \
    --port-pack <horizon-port-pack>
(cd fork-mods/create && ../../target/release/cargo-horizon-mod horizon-mod build --wasm)
target/release/cargo-horizon-mod horizon-mod wasm-std target/release/horizon-wasm-std.wasm

python3 tools/create_parity/run.py up --create-jar <create jar> --resources <prepared 26.3>
python3 tools/create_parity/run.py run                    # every scenario; or: run kinetics press_depot_one_ingot
python3 tools/create_parity/run.py down                   # stops both
```

`run` writes `.local/create-parity/results/<scenario>.json` (both sides' commands, raw output and normalized
probes) and refreshes the generated half of REPORT.md (`run.py report` does only that).

## Scenarios

`scenarios/<feature>.json`: each scenario has

- `setup`: commands for both servers; `oracle` / `horizon`: extra commands for one side, where the two
  can't share a command (a block entity field named differently, a block state the port lacks);
- `steps`: `{"tick": N}`, `{"cmd": "..."}` and probes:
  - `kinetic: [dx,dy,dz]`: speed, speed before overstress, overstressed, network stress and capacity;
  - `contents`: the item stacks a block entity holds;
  - `items` (`r`): item entities within `r` of a block's centre; `positions`: the same with positions;
  - `belt` (`axis`, `length`): items on a belt with their distance from the start;
  - `block` + `is`: the first of the listed block states the block matches (`execute if block`);
  - `nbt` + `key`: one field, named per side.
  - `entity` + `key` (`type`, `r`): one field of each entity of a type near a block (`Rotation.0`).

Coordinates are `@(dx,dy,dz)` (or `#(dx,dy,dz)` inside NBT int arrays), relative to the scene origin
`0 -60 0`, the first air layer of the flat world. The area around it is cleared before every scenario.

Time: both servers are frozen (`/tick freeze`) and advanced with `/tick sprint N`, which unfreezes the game
for N ticks. `/tick step` would be the obvious choice, but Create skips depot and press processing while the
game is frozen even during a step. `gametime` in the results is the measured number of ticks.

## Field mapping

| meaning | Create (Java) block entity NBT | Horizon port block entity NBT |
|---|---|---|
| speed a block turns at (rpm, 0 when overstressed) | `Speed`, taken as 0 when `Network.Stress > Network.Capacity` | `Speed` |
| speed before overstress | `Speed` | `Theoretical` |
| overstressed | `Network.Stress > Network.Capacity` (Create derives it on load) | `Overstressed` |
| network stress / capacity (su) | `Network.Stress` / `Network.Capacity` | `Stress` / `Capacity` |
| creative motor speed | `ScrollValue` | `ScrollValue` (the port also reads its older `MotorSpeed`) |
| blaze burner heat | block state `blaze=kindled` + `fuelLevel`, `burnTimeRemaining` | the same |
| items held | every stack in the NBT (`HeldItem.Item`, `OutputBuffer.Items`, `InputItems`, `OutputItems`, `InputInventory`, `OutputInventory`) | every stack in the NBT except `Display` (the clients' copy) |
| items on a belt | the controller's `Inventory.Items[]` (`Pos` from the start) | item entities above the belt, measured from the start block's edge |
| a belt | `create:belt` block entity per segment: `Controller`, `Length`, `Index`, `IsController` | block states only |

## What commands can't compare

- Anything a player does: hand crank turning (Create only turns it from a click), wrench rotation and
  sneak-pickup, placement rules (which way a block faces when placed against another), the belt connector,
  right-clicking depots, basins and burners. These need a client; see the screenshot note in REPORT.md.
- Rendering and client animation: rotating parts, press head and mixer whisk motion, belt texture
  scrolling, items drawn on depots and belts, goggles' overlay, particles and sounds.
- Exact random outcomes: chance outputs (milling wheat) draw from different random sources.

## Player-action parity (`player.py`)

The RCON harness above builds scenes with commands and compares logic. `player.py` instead plays the same
scripted **player input** in real Create and in Horizon, both single player, and compares the worlds step by
step: real Create decides what is right. Results: [PLAYER_REPORT.md](PLAYER_REPORT.md).

- **Java:** a NeoForge 21.1.233 client with Create 6.0.10 and `mods/horizon/src/create-player-driver` (a dev-only client mod, built by
  `neoforge_oracle.build` against the client classpath) on its own Xvfb display. The mod listens on
  `127.0.0.1:$CREATE_PLAYER_PORT` (default 25741) for JSON lines. Actions press the client's own key mappings
  (use, attack, sneak, movement, drop, hotbar keys) and turn the camera, so clicks go through
  `startUseItem`/`startAttack` as a player's do; reads run on the integrated server's thread (one tick).
  `up` creates a flat world (seed 1) and keeps its `level.dat` (minus NeoForge's mod list) as Horizon's template.
- **Horizon:** `horizon-ctl launch` of `target/fast/horizon-client` (needs `horizon-wasm-std.wasm` beside it)
  with the built `create.hmod`, on the same flat world; the same actions through the control socket
  (`look-at`, `mouse right click`, `key shift down`, `key 1 tap`), reads through `simulation blocks` and
  commands with the server thread frozen for the read.

```sh
python3 tools/create_parity/player.py up                     # both clients (Java first: it makes the world)
python3 tools/create_parity/player.py run                    # every non-draft scenario, both sides, then compare
python3 tools/create_parity/player.py run bearing_start_stop_break --side horizon   # rerun Horizon only
python3 tools/create_parity/player.py compare                # verdicts + PLAYER_REPORT.md from saved runs
python3 tools/create_parity/player.py show NAME --side java  # one side's run: clicks that missed, probe values
python3 tools/create_parity/player.py down
```

Each side's run is saved in `.local/create-player/runs/<side>/<name>.json`, so after a port fix only Horizon
needs rerunning. Ports and displays: `CREATE_PLAYER_PORT`, `CREATE_PLAYER_SOCKET`,
`CREATE_PLAYER_{JAVA,HORIZON}_DISPLAY` (default :61, :62), `CREATE_PLAYER_WORK`.

### Adding a scenario

Scenarios are YAML in `player_scenarios/<feature>.yaml`. Build things the way a player does: place blocks and
click; commands only for setup (items, plain terrain such as stone pillars, grown crops).

```yaml
  - name: my_scenario
    what: One paragraph: what the player builds and does.
    setup: ["setblock @(-1,0,2) minecraft:stone"]   # @(dx,dy,dz) relative to the scenario's origin
    give: [{slot: 0, item: "create:shaft", count: 8}]
    player: low            # or high / floor / [x, y, z, yaw, pitch]
    steps:
      - select: 0                       # hotbar key
      - place: [-1, 0, 2, east]         # look at that face of that block, right-click
      - use: [0, 0, 2, north, 0.35, 0.35]   # off the face's middle (value boxes sit there)
      - use_sneak: [0, 0, 2, up]
      - break: [0, 0, 2, north]         # left-click (creative breaks at once); mine: {at: [...], ticks: 40}
      - stand: high                     # step onto the stand two blocks up (clicks above eye level)
      - walk: {dir: forward, ticks: 30} # hold a movement key; key: {key: drop, click: true, times: 4}
      - wait: 200                       # game ticks
      - probe: what this checks
        blocks: [[-1, 0, 0], [3, 3, 3]] # block states in a box (true: the whole area)
        be: [{at: [0, 0, 2], fields: [speed, contents]}]   # also kinetic, fluids, kinds, {count: ITEM}, or an NBT path
        entities: [{type: "minecraft:item", positions: false}]   # counts: false: which items only (chance outputs)
        inventory: true
        window: 40                      # timing tolerance: sample every 5 ticks for 40 ticks
```

Every scenario gets its own place (origin `(64 * n, -60, 0)`), a cleared box, a stone ledge north of the build
(`low`: standing on it, eye 2.62 up; `high`: a stand one more block up) and night vision. Write it, run
`run NAME --side java`, and check `show NAME`: every click must rest on the face it aims at (a line `aim ... ->
...` means it didn't), and the Java probes must show the effect the scenario is about (sheets made, wheel
turning). Mark it `draft: true` with the reason until they do. Things that bit:

- Reach is 5 blocks in creative; a face is hit only from its outer side; anything in between takes the click.
- Create orients most blocks from the look direction (a motor faces away from the player unless placed against
  a shaft it can drive; chain drives take their axis from the look); look steeply down (`high`) to face up.
- Value boxes (bearing movement mode, motor speed) sit in the middle of side faces and take a click there.
- Water falling into a waterloggable wheel doesn't turn it: pour it so it falls past the wheel's side.
- Drop, hotbar and other press-once keys need `click: true` (a held key does nothing for them).
- `use_sneak` aims after crouching: the eye drops from 1.62 to 1.27, and an aim taken standing passes under
  the target (a wrench aimed at a cart dismantled the rail behind it).
- Aim at a block's real surface when it is lower than a full block (`[x.5, 0.8, z.5]` for a depot top seen
  from the floor, `0.6` for a belt): the face-centre aim of a full block passes over it.
- Placement: Create blocks face away from the look (`DirectionalKineticBlock`); sneaking faces them along it
  and ignores a neighbouring shaft. Look steeply up or down from close by to get `up`/`down`.
- Where the shaft is: mixers, arms and pumps are cogs (`ICogWheel`, no shaft): drive them with a meshing
  cogwheel. Deployers and pistons take theirs sideways (`axis_along_first`), not at the back. A motor on the
  wrong side of a piston turns it the retracting way: it stays retracted.
- Mixing needs 30 rpm (a creative motor gives 16): a large cogwheel diagonal to the mixer doubles it.
- Items reach a basin, belt or crusher only by falling onto it (right-clicking a basin or belt with items does
  nothing): stand in the basin, or on a block edge above, and drop; a dropped item that stays near the
  player is picked up again after 2 s. Where items wait their turn (a belt takes the next one only once the last has
  moved a block, a crusher one stack at a time), drop from out of pickup reach: else the result is a race
  between the 2 s pickup, item merging and the machine, on Java as well. Belts move items towards their controller end whatever the `facing`.
- Only glued (or chassis-held) blocks ride a cart contraption besides the block above the assembler; a cart
  assembler is placed by clicking a rail with it. Killing a contraption entity puts its blocks back, so
  `prepare` kills entities before clearing.

## In-game checks (`ingame.py`)

A real single-player game driven through horizon-ctl (clicks, placements, keys), for what RCON can't
see. Checks live in `ingame_checks/<package>.py` (`CHECKS = {name: function}`, optional `SMOKE`);
`ingame_checks/base.py` holds the checks from before the split, `ingame_lib.py` the shared helpers
(`from ingame_lib import *`). Each package owns its own check file; two files naming one check fail.

```sh
tools/create_parity/use_build.sh g0           # link a shared game build into target/{fast,release}
python3 tools/create_parity/ingame.py --list  # checks, their package, smoke membership
python3 tools/create_parity/ingame.py smoke   # ~3 min subset, run after merges
python3 tools/create_parity/ingame.py t1      # one package's checks
python3 tools/create_parity/ingame.py depot glue --keep
```

Set `CREATE_INGAME_DISPLAY` (own Xvfb `:N`, N >= 100), `CREATE_INGAME_SOCKET` (short, under
/tmp/claude-1000/) and `CREATE_INGAME_WORK` (a game dir under your worktree's `.local/`), and hold one
of the in-game locks (`flock .local/create-95/locks/ingame-1 ...`). After each check the runner goes
back to the playing screen in creative, so a failed check doesn't break the ones after it. The upgrade
checks use `.local/create-95/game/old-hmod/create.hmod` (old Create code on the current mod API).
