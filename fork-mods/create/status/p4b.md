# P4b: ponder scenes, second half

18 of Create's scene classes are now transliterated into `src/ponder/scenes/`, one file each. That is 50 registrations (49 scene functions; pipe encasing is on two items), on the same items as `AllCreatePonderScenes`. No scene was skipped: every block is in the registry.

| File | Scenes | Items |
|---|---|---|
| spout.rs | filling | spout |
| drain.rs | emptying | item_drain |
| pump.rs | flow, speed | mechanical_pump |
| hose_pulley.rs | intro, level, infinite | hose_pulley |
| fluid_tank.rs | storage, sizes, creative storage, creative sizes | fluid_tank, creative_fluid_tank |
| fluid_pipe.rs | flow, interaction, encasing, valve, smart pipe | fluid_pipe, copper_casing, fluid_valve, smart_fluid_pipe |
| fluid_movement_actor.rs | transfer fluid | portable_fluid_interface |
| track.rs | placement, portal, chunks | track |
| track_observer.rs | observe | track_observer |
| packager.rs | packager, packager address | packager |
| frog_and_conveyor.rs | chain conveyor, frogport | chain_conveyor, package_frogport |
| stock_link.rs | stock link | stock_link |
| stock_ticker.rs | stock ticker, address | stock_ticker |
| redstone.rs | sticker, contact, pulse extender, pulse repeater, latch, toggle latch, analog lever, nixie tube, link, rose quartz lamp, pulse timer | the matching blocks |
| detector.rs | smart observer, threshold switch | content_observer, stockpile_switch |
| display.rs | display link, link redstone, display board | display_link, display_board |
| ejector.rs | eject, split, redstone | weighted_ejector |
| elevator.rs | elevator, multi rope | elevator_pulley |

Port names differ from Create for three blocks: SMART_OBSERVER is `content_observer`, THRESHOLD_SWITCH is `stockpile_switch`, ORANGE_NIXIE_TUBE is `nixie_tube`. `MovementActorScenes::psiRedstone` (second scene of portable_fluid_interface) belongs to another group and is not here.

## Added to builder.rs

Appended at the end, small helpers that write the NBT the port renderers read:

- Fluids: `import_create_fluids` turns Create's `TankContent`/`*Tanks` scene NBT into the port's `Fluids` list. `set_fluid`, `add_fluid`, `animate_fluid`, `move_hose` (HoseOffset/HoseMoving), `fluid_particle`, `pipe_axis_state`.
- Logistics: `packager_animate`, `packager_clear`, `frogport_animate`, `chain_connection`, `set_be_stack`.
- Ejector: `ejector_state`, `ejector_activate` (launch, then retract).
- Misc: `flip_dir`, `jitter`, `Aabb::move_v`, `Effects::wifi_particle`.

## Approximations (not drawn)

Port scenes don't tick block entities, so motion that Create gets from the BE tick is missing or emulated:

- Fluid flow in pipes and pump transfers. Tank and drain amounts change at once (`add_fluid`), not over time. The hose moves by `move_hose`.
- Chain conveyor packages don't travel; frogport and ejector item flights aren't shown (the lid animates).
- Display board text and dye (R3 not merged), display link flash, written clipboard, package addresses.
- Bogey wheels, train station flag, controls lever, conductor cap, the chain parrot (plain parrot).
- The packager renderer reads facing from the real world, so its tray may draw wrong in scenes.

These calls are no-ops with a comment. No new engine requests.

## In-game check (g3 build + this wasm mod, survival player, Xvfb)

Run with `tools/create_parity/ingame.py ponder_p4b ponder_p4b_all`. `CREATE_P4B_ONLY=a,b` limits a run to the named items.

- `ponder_p4b`: holding W over one item per group opens its first scene, which plays until the bar is full. 18/18 PASS, from 17 s (item_drain) to 95 s (elevator_pulley).
- `ponder_p4b_all`: for each of 35 items, D steps through every scene. Each scene opens, is sought to its end and keeps playing. 35/35 PASS (461 s).
- Screenshots are in `.local/create-95/shots/p4b/`. I looked at spout, packager, elevator, track, hose pulley (level), fluid tank sizes, nixie tube and ejector. Scenes, text and items are right. Nixie tubes draw the signal strength ("11"), but the clipboard text "CREATE" doesn't show in the scene, even though the scene writes `CustomText` again after the dye step. Cause not found; it is likely in how the nixie renderer reads the scene's data.

Final run: `ingame.py p3 p4a p4b smoke` under the ingame-2 lock, 269 PASS, 0 FAIL.
