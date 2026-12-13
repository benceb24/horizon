# P4a: ponder scenes, first half

16 of Create's scene classes are now transliterated into `src/ponder/scenes/`, one file each. That is 59 scenes, registered to the same items as `AllCreatePonderScenes`:

| File | Scenes | Items |
|---|---|---|
| arm.rs | setup, filtering, modes, redstone | mechanical_arm |
| bearing.rs | windmill source/structure, sail, sail_frame, mechanical anchor/modes/stabilized, clockwork | windmill_bearing, white_sail, sail_frame, mechanical_bearing, clockwork_bearing |
| chain_drive.rs | relay, gearshift | encased_chain_drive, adjustable_chain_gearshift |
| chassis.rs | linear group/attachment, radial, super glue | linear/secondary_linear/radial chassis |
| chute.rs | downward, upward, smart | chute, smart_chute |
| crafter.rs | setup, connect, covers | mechanical_crafter, crafter_slot_cover |
| deployer.rs | filter, modes, processing, redstone, contraption | deployer |
| fan.rs | direction, processing | encased_fan |
| funnel.rs | intro, direction, compat, redstone, transposer, brass | andesite_funnel, brass_funnel |
| gantry.rs | intro (shaft, pinion), redstone, direction, subgantry | gantry_shaft, gantry_carriage |
| mechanical_drill.rs | breaker, contraption | mechanical_drill |
| mechanical_saw.rs | processing, breaker, contraption | mechanical_saw |
| piston.rs | anchor, poles, modes | mechanical/sticky piston, piston_extension_pole |
| pulley.rs | moving, modes, multi, attachment | rope_pulley |
| tunnel.rs | andesite, brass, brass modes | andesite_tunnel, brass_tunnel |
| steam.rs | whistle, engine | steam_whistle, steam_engine |

The bulk came from `tools/create_parity/ponder_convert.py` plus scripted clean-up passes, then hand fixes. Property names were checked against the blockstates.

## Added to builder.rs

These are appended at the end of the file, in a separate `impl World` block. They write the NBT that the existing block-entity renderers read:

- `move_deployer`: writes State, Timer and Reach. `move_pulley`: writes Offset and Running, so the rope is drawn.
- `instruct_arm_to`, `set_filter_data`, `crafter_insert`, `set_tunnel_filter`, `set_depot_item`, `clear_deployer_held`.
- `set_entity_motion`, `change_item_entities_to`, `show_independent_section_in_place` / `hide_independent_section_in_place`.
- `Effects::create_redstone_particles` and `simple_particle(kind, motion)`.
- `IntoSlot` for `Link` and `Aabb`.

Create's animate-BE deltas are relative: the target is the value at the start plus the delta. `animate_be` does the same.

## Approximations (not drawn)

These calls are kept as no-ops:

- funnel flap
- crafter connect and crafting result
- parrot rotation
- super glue
- harvester animation

The sheep is a plain sheep: its colour and shearing aren't shown. Sandpaper particles use the press particles. Brass tunnel modes set ScrollValue. The noise drawn for belts and the arm's partial models is engine request P3-5. No new engine requests.

## In-game check (g2 build, survival player, Xvfb)

Run with `tools/create_parity/ingame.py ponder_p4a ponder_p4a_all`. `CREATE_P4A_ONLY=a,b` limits a run to the named groups.

- `ponder_p4a`: holding W over one item per class opens its first scene, which then plays until the bar is full. 16/16 PASS, from 9 s (fan) to 66 s (steam engine).
- `ponder_p4a_all`: for each of 25 items, D steps through every scene. Each scene is sought to its end and keeps playing. 25/25 PASS. white_sail was rerun after fixing its registration id.
- Screenshots are in `.local/create-95/shots/p4a/`. I looked at fan, arm, deployer, steam engine, mechanical bearing, pulley (rope drawn after the fix), crafter, funnel, brass tunnel and sail. The scenes, text and items look right, apart from the P3-5 belt and arm noise.
