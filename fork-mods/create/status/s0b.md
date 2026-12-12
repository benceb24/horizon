# S0b — tooling seams

Branch `t3/create-95-tooling-seams`, game build g0 (f7a12b5a79).

## Works
- `tools/create_parity/ingame.py` is a loader: helpers in `ingame_lib.py`, the old checks in
  `ingame_checks/base.py` (moved unchanged except the harness fixes below), one empty
  `ingame_checks/<id>.py` per package (`CHECKS`, `SMOKE`). `ingame.py smoke` (17 checks, 3–4.5 min under
  load), `ingame.py <package>`, `--list`. Two files naming one check fail at start.
- After every check the runner goes back to playing in creative (`settle`): closes a screen, reopens the
  world from the title screen, or restarts a lost game. One failed check no longer fails the rest.
- `relaunch` waits for the old game to go and retries once (a bearing reload launch failed under load).
- `fork-mods/create/tools/prepare.py` merges `tools/decl/*.py` (`BLOCKS`, `ITEMS`, `SHAPES`, `COLLISION`,
  `TAGS`, `DEFAULTS`, `BLOCK_ENTITIES`, `NO_ITEM`, `KEEP_ASSETS`; see `tools/decl/README.md`). One empty
  `decl/<id>.py` per package.
- prepare.py fixes: `track` defaults to `shape=zo` (`TrackBlock.registerDefaultState` uses `TrackShape.ZO`;
  the plan said `xo`, Create says `zo`); the 4 `cardboard_package_*` and 10 `rare_*_package` items
  (stack 1, named by `item.create.package` / `item.create.rare_package` as `PackageItem.getDescriptionId`,
  in `create:packages`; standard ones after the packager in the creative tab, rare ones hidden, as
  `AllCreativeModeTabs`); `assets/create/ponder/**` kept (178 `.nbt`, copied from the jar: the port pack
  doesn't carry them).
- `tools/create_parity/use_build.sh <build>` links a shared game build into `target/{fast,release}`.
- `.local/create-95/ENGINE_REQUESTS.md` (format), `.local/create-95/locks/README.md`, `status/README.md`.
- `.local/create-95/game/old-hmod/create.hmod`: old Create code (2fe119d8ee) on the current mod API;
  ingame.py uses it by default for `bearing_upgrade` / `harvester_upgrade`.

## Harness faults fixed
- `viewer` left the inventory open (its item wasn't on the first page): pages from the first page,
  always closes.
- survival walk "no cogwheel to hold": the walk crafts parts for one sequenced assembly; a scrap roll
  (28 in 148) left nothing for the retry. A retry gets its 5+5+5 parts by command.
- `bearing_upgrade` needed an old hmod: built once (see above). An hmod built on the pre-merge API is
  refused by g0 (`ClientHost::clipboard_text`), so it is the old code built on the current API.
- `harvester_upgrade` returned None and crashed the whole run: returns its results.
- `water_wheel` poured from a stale look about one run in three: waits for the look.

## Checked in game (g0, Xvfb, scripted player)
- G0 baseline with the unchanged script: `.local/create-95/baseline/` (194 pass, 9 fail).
- New suite on g0, every check run at least once after the split: all pass except the known mod gaps
  (`gauge`, `cart_drill` overrun rows, `speed_controller` axis, `placement_helpers` shaft/cog) and one
  `glue` line once ("punching the glued box removes it", passed in the baseline): logs in the worktree's
  `.local/logs/{full-new,part-b,upgrades,viewer}.log`.
- `smoke`: 43/43 lines pass (`.local/logs/smoke3.log`).
- `prepared_data` (new base check): package items exist and stack to 1, a bare `setblock create:track` is
  `shape=zo`, with data from the new prepare.py and a rebuilt mod.
- prepare.py: two runs give identical output; against the old prepare.py the only differences are the
  listed fixes (track default, 14 item files, creative tab, `create:packages`, ponder folder). A test decl
  file merged blocks, a new block with its shape, items, tags, defaults; two files declaring one block fail.
- Screenshots looked at: `.local/create-95/shots/s0b/` (viewer recipe pages, harvester blades after the
  upgrade, contraption parts).

## Not checked, or not done
- The package items' displayed names and models weren't looked at in game (only that they exist).
- `bearing` placement facing passed in all my runs (it failed once in the report).

## Engine requests
- None.

## Notes for later packages
- New checks: `ingame_checks/<id>.py`, `from ingame_lib import *`, `CHECKS = {...}`, optionally `SMOKE`.
- New blocks and items: `tools/decl/<id>.py`, then rerun prepare.py (needs `horizon-port-pack`: not yet
  in g0; `cargo build -p horizon-port-pack-cli` gives `target/debug/horizon-port-pack`).
