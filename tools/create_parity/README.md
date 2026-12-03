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
