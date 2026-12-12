# Architecture: feature → files → checks

The 40 areas changed most often in the 30 days to 2026-10-23 (commits on main touching the area; `game.rs` is
counted only for the game loop because nearly every gameplay change touches it). Rules and build/test commands are in [AGENTS.md](../AGENTS.md).

[horizon-game](../crates/horizon-game/src/main.rs) builds the development binary named
`horizon-client`. The [official executable](../crates/horizon-official/src/main.rs) registers
Horizon features before starting the same game. Gameplay and its tests live in the
[horizon-client library](../crates/horizon-client/src/lib.rs). The executable has no test target.

[The reusable library](../crates/horizon-client-lib/Cargo.toml) builds the control tool and probes
without gameplay, so gameplay edits need no probe rebuild. Gameplay re-exports its API and
aliases itself as `horizon_client` to preserve imports and mod targets. As modules move to
`horizon-gameplay` (logical server) or `horizon-client-gameplay` (client only), follow the shim
at the old path in `game/`.

Paths: `L/` = `crates/horizon-client/src/` (or `crates/horizon-client-render/src/`
for modules moved there under `horizon_client::<module>`), `G/` = `crates/horizon-client/src/game/`, `W/` =
`crates/horizon-world/src/`, `K/` = `crates/horizon-client-core/src/`, `C/` = `crates/horizon-command/src/`,
`I/` = `crates/horizon-items/src/`, `R/` = `crates/horizon-client-render/src/`, `N/` = `crates/horizon-client-input/src/`.
Checks: a bare name is a harness (`python3 tools/parity.py <name>`, script `tools/test_<name>_parity.py`);
`lan_e2e <check>` is `python3 tools/lan_e2e.py --check <check>`.

For the full set of harnesses a file can affect, ask the runner:
`printf '%s\n' <paths> > /tmp/p.txt && python3 tools/parity.py --changed-files /tmp/p.txt --list`.
Client probes are built with `-p horizon-client-lib`; the game with `-p horizon-game`.
Because the probe library does not compile gameplay, its dep-info does not include `game.rs`
or `game/`. Exact harness counts still depend on refreshed records and reachability; use the
command above to inspect the selection rather than relying on historical counts.

| # | Area (commits) | Files | Checks |
|---|---|---|---|
| 1 | Game loop, tick order, frame pacing (554) | `L/game.rs` (`fn tick`, `fn tick_world`, `fn render`), `G/runtime/window_handler.rs` (`about_to_wait`), `L/clock.rs`, `N/window.rs`, `R/spans.rs` | game_loop, frame_limiter, interaction_input, tick |
| 2 | Mobs in the game loop, spawning (166) | `G/mobs/creatures/mod.rs`, `G/mobs/natural_spawning.rs`, `L/mobs/spawning.rs`, `L/mobs/spawn_rules.rs`, `L/mobs/spawn_selection.rs`, `L/mobs/finalize.rs`, `G/mobs/spawner.rs`, `G/mobs/trial_spawner.rs` | natural_spawn, spawn_rules, finalize_spawn, spawner, trial_spawner, mob_ai |
| 3 | World save and load (163) | `L/save.rs`, `G/world/saving.rs`, `G/world/persist.rs` (entities), `L/entity_nbt.rs`, `K/block_entity_nbt.rs`, `W/region.rs`, `crates/horizon-core/src/nbt.rs` | save_roundtrip, world_reopen, world, datafix; `cargo test -p horizon-client --test generation_saves` |
| 4 | World generation (153) | `W/worldgen.rs`, `W/worldgen/` (`generator*.rs`, `feature_graph.rs`, `structure/`, `placement/`), `L/vanillagen.rs` | chunk_generation, worldgen, server_world_gen, world_spawn, feature_graph, feature_placement, decoration and the other worldgen harnesses |
| 5 | Multiplayer client, packets in (145) | `G/network/remote/apply_packet.rs` (`fn apply_packet_body`), `G/network/remote/tick.rs` (`fn tick_remote_body`), `G/network/remote/`, `L/net.rs` | dedicated_server, server_entities, lan_e2e (all) |
| 6 | Agent control, horizon-ctl (145) | `L/control.rs`, `L/bin/horizon-ctl/`, `G/runtime/control.rs`, `G/runtime/agent/mod.rs`, `G/runtime/events.rs`, `G/runtime/ui_control.rs` | `python3 tools/agent_control_e2e.py`; `cargo test -p horizon-client-lib --bin horizon-ctl` |
| 7 | CI and release (134) | `.github/workflows/` (`ci.yml`, `parity.yml`, `release.yml`, `launcher.yml`), `tools/ci/`, `tools/parity.py`, `tools/pr_ready.py` | `python3 -m unittest discover -s tests`; actionlint (`.github/actionlint.yaml`) |
| 8 | LAN host: connections, play state, tracking (133) | `L/lan/` (`conn.rs`, `hub.rs` + `hub/`, `chunks.rs`, `entity.rs`, `tracking.rs`, `guest.rs`, `playerdata.rs`), `G/network/lan/mod.rs` | lan, lan_e2e (all), `cargo test -p horizon-client --test lan_bot` |
| 9 | Renderer core (132) | `R/gfx.rs` (`Renderer::new`, `Renderer::render`), `R/gfx/` (cull, occlusion, translucency, upload, timing, lod) | client_graphics, culling_rays, translucency; `horizon-client --benchmark standard` |
| 10 | Launcher (124) | `launcher/src/` (`main.rs`, `backend.rs`, `cli.rs`, `mcp.rs`, `servers_page.rs`) | `cd launcher && cargo test`; `python3 tools/launcher_mcp_e2e.py` |
| 11 | Mob types and species (117) | `L/mobs.rs`, `L/mobs/species.rs`, `L/mobs/data.rs`, `L/mobs/living.rs`, `L/mobs/drops.rs`, `L/mobs/gear.rs` | mob_attributes, entity_attribute, entity_death_loot, mob_ai |
| 12 | Guests' actions on a server (98) | `G/network/lan_actions/` (`turns.rs`: `fn as_guest`, `tick.rs`: `fn tick_guests`), `G/lan_{attributes,pvp,chat,crafting,stations,trading,mount_menu,waypoints}.rs` | server_player_combat, server_player_damage, server_player_targets, lan_e2e (all) |
| 13 | Modpack porting, mod content (97) | `crates/horizon-port-pack/`, `L/mod_content.rs`, `tools/port_*.py` | `cargo test -p horizon-port-pack`; `python3 tools/mod_port_harness.py` |
| 14 | Mob AI (96) | `L/mobs/ai.rs`, `goals.rs`, `brain.rs`, `*_brain.rs`, `nav.rs`, `path.rs`, `control.rs` | mob_ai (probe `examples/mob_ai_probe.rs`; known failure on main: drowned_*, #290) |
| 15 | Items and item use (96) | `I/items.rs`, `I/item_data.rs`, `G/items/hand.rs`, `G/items/consume.rs`, `G/items/using_item.rs`, `G/items/potions.rs`, `R/effects.rs`, `G/items/item_actions.rs` (`fn use_item`), `G/items/use_hand.rs` (`fn use_hand`) | use_item_on, item_use, item_use_lifecycle, consumable, consume_effect, status_effect |
| 16 | Options and settings screens (93) | `R/options_ui.rs`, `G/interface/options.rs`, `R/settings.rs`, `R/options_file.rs`, `R/graphics_ui.rs`, `R/graphics.rs` | options, toggle_keys |
| 17 | HUD, chat, tab list (93) | `R/hud.rs`, `R/hud_layout.rs`, `R/hud_overlays.rs`, `R/chat.rs`, `G/interface/chat.rs`, `R/tab_list.rs`, `L/locator_bar.rs`, `G/interface/locator_bar.rs`; Horizon's overlays around them: `R/hud_kit/` + `G/interface/hud_room.rs` ([ui-kit.md](ui-kit.md)) | hud, tab_list, locator_bar, chat_screen, secure_chat |
| 18 | Command execution (88) | `G/administration/commands/mod.rs`, `G/administration/commands/*.rs`, `L/scoreboard_cmd.rs`, `L/data_cmd.rs`, `K/scoreboard.rs`, `G/administration/functions.rs` | command_exec (corpus `tools/command_exec_corpus.py`), scoreboard, server_ops_feedback, lan_e2e commands |
| 19 | Chunk streaming, light, tickets (85) | `R/streaming.rs`, `R/world.rs`, `R/chunk.rs`, `R/chunk_map.rs`, `R/light.rs`, `L/ticket_levels.rs`, `L/tick_chunk_membership.rs`, `G/world/world_loading.rs`, `G/world/world_entry.rs` | light, chunk_status, random_tick_sections; `cargo test -p horizon-client --test streaming_meshes` |
| 20 | Mob models and animation (78) | `L/mobs/render.rs`, `L/mobs/anim.rs`, `L/mobs/body_anim.rs`, `L/mobs/keyframes.rs`, `R/entity.wgsl` | entity_model |
| 21 | Block behaviour, server side (78) | `W/level/` (`mod.rs`, `tick.rs`, `hooks.rs`, `data.rs`, `redstone.rs`, `place.rs`), `G/blocks/block_entity_ticks.rs`, `G/blocks/moving_pistons.rs` | block_update, redstone, random_tick, simple_block, piston_movement, block_entity_tickers |
| 22 | Player movement and collision (75) | `L/motion.rs` + `L/motion/`, `R/collisions.rs`, `W/entity_move.rs`, `W/player_travel.rs`, `W/collision.rs` | collision, entity_move, player_travel, living_motion, climbing, swimming; `python3 tools/test_native_scene_motion.py` |
| 23 | Resource packs and models (65) | `R/packs.rs` + `R/packs/`, `R/pack_screen.rs`, `R/atlas_sources.rs`, `R/sprites.rs`, `R/model_library.rs`, `G/world/packs/mod.rs`, `L/mobs/cem.rs`, `L/mobs/cem_anim.rs`, `R/block_entity_cem.rs`, `crates/horizon-assets/`, `crates/horizon-optifine/` | resource_pack, pack_selection, pack_screen, model_resolution, item_model, mipmap |
| 24 | Container menus and inventory (61) | `L/menu.rs`, `L/container_screen.rs`, `R/containers.rs`, `L/creative.rs`; `G/interface/menu_clicks.rs` (`fn menu_ops`, `fn click_inventory`), `G/interface/inventory_input.rs`, `G/interface/inventory_slots.rs` | menu_click, container_screen, creative, lan_e2e containers clicks |
| 25 | Workstations (60) | `L/stations.rs`, `G/blocks/stations.rs`, `I/enchant.rs`, `R/brewing.rs` | enchanting, screen_layout, lan_e2e brewing loom stonecutter grindstone anvil smithing |
| 26 | Crafting and the recipe book (59) | `L/crafting.rs`, `L/recipe_book.rs`, `L/recipe_book_screen.rs`, `G/items/recipe_book.rs`, `G/blocks/machines/mod.rs`, `G/blocks/machines/crafter.rs` | recipe, recipe_book, recipe_book_view, place_recipe, ghost_recipe, crafter |
| 27 | Vehicles and mounts (54) | `G/entities/boats/mod.rs`, `G/entities/boat_passengers.rs`, `G/entities/minecarts.rs`, `G/mobs/mounts.rs`, `G/interface/mount_menu.rs`, `G/mobs/llamas.rs`, `G/entities/passengers.rs` | server_entities, lan_e2e boats minecarts riding mounts |
| 28 | Villagers, trading, raids (50) | `L/mobs/villager*.rs`, `L/merchant.rs`, `G/items/trading.rs`, `G/mobs/villagers.rs`, `L/raid.rs`, `G/mobs/raids/mod.rs`, `L/gossip.rs` | trading, raid, mob_ai |
| 29 | Title, worlds, startup (49) | `L/title.rs` + `L/title/`, `G/interface/startup_menu.rs`, `R/title_edition.rs`, `G/runtime/loading_window.rs` (the first renderer, `start_game`), `G/runtime/resource_load.rs` (the startup resource load) | world_options; `cargo test -p horizon-client --lib title` |
| 30 | Dedicated server, horizon-server (48) | `G/interface/dedicated/mod.rs`, `G/interface/dedicated/status.rs`, `crates/horizon-server/`, `crates/horizon-server-files/` | dedicated_server, server_files, user_cache, online_mode, server_ops_feedback |
| 31 | Particles and client effects (46) | `R/particles.rs`, `G/interface/render_tick.rs`, `G/interface/level_particles.rs`, `L/animate_tick.rs` | particle_providers, block_particles, entity_particles, emitter_particles, marker_particles |
| 32 | Bosses and the End (45) | `G/mobs/dragon.rs`, `G/mobs/wither.rs`, `G/world/end.rs` | server_dragon, forced_end, end_podium, end_gateway |
| 33 | Protocol and packets (44) | `crates/horizon-protocol/src/` (`packets/play.rs`, `entity_data.rs`, `connection.rs`) | dedicated_server, online_mode, secure_chat; `cargo test -p horizon-protocol` |
| 34 | Multiplayer and LAN screens, friends (44) | `L/multiplayer.rs`, `G/network/lan_screen.rs`, `G/network/friends.rs` + `G/network/friends/` (screen, tunnel), `crates/horizon-friends/`, `crates/horizon-relay/` | lan, world_options; `python3 tools/test_friends.py` |
| 35 | Dispensers (43) | `G/blocks/dispenser.rs`, `G/interface/dispense_fixture.rs` (the harness side) | dispenser |
| 36 | Audio and music (38) | `R/audio.rs`, `R/sound_engine.rs`, `R/sound_events.rs`, `L/music.rs`, `G/interface/music.rs`, `L/ambience.rs`, `G/interface/subtitle_hud.rs` | sound_engine, sound_event, music, situational_music, ambient_sound, subtitle |
| 37 | Integrated server and levels (34) | `G/world/integrated.rs`, `G/world/levels.rs`, `G/world/server_travel.rs` | server_dimension_players, server_dimension_item, `lan_e2e` (server-thread by default; portals, levels, distance, lava) |
| 38 | Command parsing (34) | `C/` (`args.rs`, `selector.rs`, `tree_*.rs`, `vanilla.rs`); `cargo test -p horizon-command` | command_parse (corpus `tools/command_parse_corpus.py`) |
| 39 | Benchmarks (34) | `L/benchmark.rs`, `tools/perf_bench.py`, `crates/horizon-system/`, `crates/horizon-bench/` | `python3 -m unittest tests.test_perf_bench`; [benchmark.md](benchmark.md) |
| 40 | Explosions and TNT (31) | `G/entities/explosion.rs`, `G/entities/tnt.rs`, `G/blocks/nether_portal.rs`, `G/entities/vehicle_teleport.rs` | sulfur_portal_blast (calculator oracle; actual portal, `/tp` and mod cross-level arrivals, immediate item merges, transient TNT portal protection and disk reset); lan_e2e blast |

Portal arrival regressions run with `python3 tools/test_sulfur_portal_blast_parity.py`
and prepared 26.3 resources in `HORIZON_TEST_RESOURCES`. The harness supplies private
game/XDG/launcher homes and serializes the gameplay tests. To use an already built
gameplay test binary in an equivalently isolated directory, select
`portal_arrival_effects_ --include-ignored --test-threads 1` (seven tests).
`ItemEntity.teleport` merges once immediately after recreation on both arrival
paths, using the existing item-cell index and preserving the surviving entity's
identity and age. `PrimedTnt.teleport` sets a live-only flag: its explosion ignores
Nether portal resistance and does not destroy those blocks. Fresh TNT and TNT
recreated from a chunk save use the ordinary calculator; `/data` updates of the
same live TNT do not clear the flag, as in 26.3.
Construction/join callback regressions also cover nested spawns and logically
removed incoming or neighbouring items, before the native removal sweep.

Controller glyphs (`R/pad_glyph.rs`, drawn by the gameplay guide, notices, splitscreen prompts and declared
buttons) are part of the same kit: [ui-kit.md](ui-kit.md) says how to ask for one and how to test it.

## Crates

[Workspace membership](../Cargo.toml) and [dependency rules](layers.md) answer different questions.
The launcher, telemetry server and mod registry have separate manifests outside the game workspace.

| Crate | Owns |
|---|---|
| `horizon-client` | Gameplay, including dedicated mode. See [the game loop](#how-game-is-organised). |
| `horizon-client-lib` | [Reusable modules and re-exports](../crates/horizon-client/src/client_lib.rs), including the older paths for items, commands, core, input and rendering. |
| `horizon-gameplay` | Vanilla's logical side, what the server jar holds (common code included), moved out of `horizon-client` module by module. Engine layer, not yet portable: `portable.pending` lets it take `horizon-client-lib` until the types it needs move down. No dependency on `horizon-client-gameplay` |
| `horizon-client-gameplay` | Client-only gameplay moved out of `horizon-client`: depends on `horizon-client-lib` and portable crates, never on `horizon-gameplay`. Engine layer, desktop |
| `horizon-items`, `horizon-command` | Block and item data, Brigadier parsing and suggestions. Gameplay handles use and execution. |
| `horizon-client-core`, `horizon-client-input`, `horizon-client-render` | Shared data types, input bindings and window options, world rendering and screens. Rendering must stay independent of gameplay. |
| `horizon-world` | Vanilla world data with no gameplay loop: NBT, regions, chunks, `datafix/`, `worldgen/`, `level/` (server-side block behaviour, ticks, redstone), entity physics, items, effects, food, damage |
| `horizon-core` | Simulation primitives: Java `Random`s, `jmath` (HotSpot-exact `Math`), positions, noise, density, paletted storage, `version.rs` (the pinned version) |
| `horizon-protocol` | Network protocol 777: codecs, framing, encryption, `packets/{handshake,status,login,configuration,play}.rs`, `entity_data.rs` |
| `horizon-assets` | Resource decoding: block-state and item models, baking, atlases |
| `horizon-prepare` | Builds `.local/horizon-client/26.3` from the player's own Minecraft install (runs the Java exporters) |
| `horizon-server` | `horizon-server`: `server.toml`, CLI, supervisor of the headless game ([hosting.md](hosting.md)) |
| `horizon-server-files` | `server.properties`, eula, ops/whitelist/bans, usercache |
| `horizon-anticheat` | The dedicated server's anticheat, on by default (`combat` and `ground` act; `timer` and `prediction` log only): `[anticheat]` settings, violation levels, the checks' rules; the hub runs them (`lan/anticheat.rs`) ([anticheat.md](anticheat.md)) |
| `horizon-cosmetics` | Cosmetic items Horizon clients draw on players (off by default): the item format, bones and animations ([cosmetics.md](cosmetics.md)) |
| `horizon-addresses` | Every built-in address of an outside service vanilla doesn't contact (Horizon layer; [layers.md](layers.md#built-in-addresses)) |
| `horizon-friends`, `horizon-relay` | Play with Friends: invite codes, encrypted tunnel, the relay ([play-with-friends.md](play-with-friends.md)) |
| `horizon-mods`, `cargo-horizon-mod` | Content mods (`.hmod`: manifest, content fence, no code), the registry index and `.hpack`, and `cargo horizon-mod` (`new`, `build`, `run`, `check`, `registry`) ([mods.md](mods.md)). Code mods are native, built by the launcher ([native-mods.md](native-mods.md)) |
| `horizon-port-pack` | Porting Java modpacks ([modpacks.md](modpacks.md)) |
| `horizon-optifine` | OptiFine-format pack files below every feature that reads them: `.properties`, the name/range/block matchers, paths and `optifine/` folders, and custom entity models (`cem/`: `.jem`/`.jpm` parsing and baking) |
| `horizon-polytone` | Polytone-format pack files (`assets/*/polytone/`), read clean-room from the public wiki: targets, biome and dimension modifiers and their environment attribute layers (#11486) |
| `horizon-shader-api` | Horizon's own WGSL shader packs ([api/shaders.md](api/shaders.md)): `horizon-shaders.toml`, the `.hshader` package; shared by the game, the launcher and the registry |
| `horizon-shaders` | Shader packs (the `shaders/` folder format), rebuilt clean-room from a written spec of the format; no wgpu |
| `horizon-theme` | Design tokens and fonts for the launcher, the game's own menus and the website |
| `horizon-perf-format` | The `.hzperf` capture contract ([perf-platform.md](perf-platform.md) §3): `proto/horizon/perf/v1/capture.proto`, its generated types, the gzip writer and its thread. No Horizon dependencies; nothing in the game reads a capture |
| `horizon-telemetry`, `horizon-telemetry-server`, `horizon-bench` | Opt-in data collection, its ingest server, the benchmark report format |
| `horizon-system` | The machine the game runs on (OS, CPU, memory, drive, power, GPU maker and memory), for the crash report, the renderer's GPU info and telemetry |
| `horizon-platform` | The platform's public API: what the Horizon layer may use of the engine ([layers.md](layers.md)); re-exports `horizon-system` today |
| `horizon-hooks`, `horizon-game`, `horizon-official`, `horizon-heartbeat` | The layer seam: the engine's hooks for crates above it, the game an executable starts, the official executable (shipped as `horizon-client`) that registers Horizon's in-game parts, the first of them ([layers.md](layers.md#how-a-horizon-crate-plugs-in)) |
| `horizon-dualsense`, `horizon-threads`, `horizon-release-sign`, `horizon-bots`, `xtask` | DualSense and Xbox One output, thread priorities, signed release checksums, load-test bots, repo tasks |
| `launcher/` | GPUI launcher: `main.rs` (UI), `backend.rs` (installs, updates), `cli.rs`, `mcp.rs`, `*_page.rs` |

Other top-level folders: `tools/` (harnesses and dev scripts), `tests/` (Python unit tests: `python3 -m unittest discover -s tests`), `mods/horizon/src/test/java/dev/horizonlab/parity/` (Java oracles), `docs/`, `.github/workflows/`. The website (playhorizon.dev) is the private `horizon-rust/horizon-site`: its build reads `README.md`, `launcher/links.json`, `docs/api/`, `roadmap/roadmap.json` and `crates/horizon-theme/tokens.css` from main.

## `horizon-client`: where things live

Use the feature table above for files and checks. For modules that appear to be missing,
[the build script](../crates/horizon-client/build.rs) discovers gameplay modules under `G/`
and writes the declarations included by [game.rs](../crates/horizon-client/src/game.rs).
For a `horizon_client::` import, follow [the re-exports](../crates/horizon-client/src/client_lib.rs).

| When the change crosses subsystems | Start here |
|---|---|
| Window events and controls | `G/runtime/window_handler.rs` → `G/interface/` for play input, pointer capture and controller menus. Bindings live in `N/`. |
| Drawing a frame | `G/interface/frame_geometry.rs` assembles world overlays. `R/gfx/` renders them. See [HUD and menu layout](ui-kit.md). |
| Player actions | `game.rs` for mining, `G/items/` for held items and drops, `G/entities/melee.rs` for attacks. |
| Containers | `G/interface/inventory_input.rs` handles input, `inventory_slots.rs` draws slots and `L/menu.rs` implements vanilla clicks. |
| Multiplayer | `G/network/remote/mod.rs` exposes mod points. Follow each `*_body` into its feature file, especially `apply_packet.rs` and `tick.rs`. |
| Mods and extras | `G/runtime/hot_paths/mods.rs` for hooks, `G/interface/extras/` for settings integration and `G/entities/pvp.rs` for [PvP](pvp.md). |
| Automation | [Agent control](agent-control.md) covers the socket, CLI and MCP boundaries. |

## How `Game` is organised

Keep shared state private to `Game` and its descendants. Feature modules add `impl Game` blocks.
Read-only data comes from `Resources` and `PackResources` (`G/runtime/resource_tables.rs`).

In `Game::tick`, a connected window (`remote`) predicts movement and processes server updates.
Only a logical server ticks levels. Check `integrated` for the window's server thread,
`serving` for its server role, `options.dedicated` for dedicated mode and `lan` for network hosting.

Shared gameplay assumes one current player and level. [Guest turns](../crates/horizon-client/src/game/network/lan_actions/turns.rs)
temporarily swap a guest into `Game` for one action. [Level ticks](server-levels.md) do the same for dimensions.
If a server change is missing on the client, check the block log, level events and entity tracking
(`L/lan/tracking.rs` and `G/network/lan_entities.rs`).

## Single player runs on a server thread

`game/world/integrated.rs` runs a second `Game` (`serving`) on a "Server thread" with one level per dimension; the window joins it as a client through memory (`remote`), exactly as a LAN guest or a dedicated server's player does. A window's `Game` never ticks a world itself: the old in-frame path is gone (`--in-frame` and `--no-server-thread` only print a notice; `HORIZON_SERVER_THREAD` is ignored). Open `[server-thread]` issues list the gaps left.

Single player, LAN guests and dedicated servers all run the server code, so a fix there serves all three. When you change how the server and its clients talk (packets, tracking, guests, the server thread itself), check it there:

```sh
cargo run --profile fast -p horizon-game -- --resources .local/horizon-client/26.3 --world T                 # server thread
python3 tools/lan_e2e.py --check <name>                  # host on its server thread, guest is a server client
python3 tools/parity.py dedicated_server server_entities server_player_damage
```
