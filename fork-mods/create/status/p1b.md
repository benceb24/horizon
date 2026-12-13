# P1b: the rest of the machine effects, indicators on screen, P1 checked in game

Branch `t3/create-p1b-effects-audio`. Wasm only, built on g3. Code in `src/fx/**` (new:
`steam.rs`, `basin.rs`, `animate.rs`, `wind.rs`; changed: `indicators.rs`, `machines.rs`,
`client.rs`, `fx.rs`). Checks: `tools/create_parity/ingame_checks/p1b.py`
(`ingame.py p1b`). Screenshots: `.local/create-95/shots/p1b/`.

## Rotation indicators: why they were never on screen

Every spark got the same size and lifetime. The port seeded both from the spawn position, and
all twenty share it. So they stacked into one spark at one spot, and all died after 11 ticks.
P1's screenshots came about 20 ticks after the spawn, when they were all gone.

Create gives each spark a random lifetime (10 + 0..31). The `age·age/lifetime` term in the
angle then spreads them along the arc. The port now seeds from the engine's random start
velocity and lifetime. Shots 3, 6 and 10 ticks after placing show the green star by the shaft
(`indicators_tick_*.png`).

New sources, as in Create:
- placement helper (shaft on shaft): `placement_helpers::place` → `fx::indicators::queue`;
- generator speed change (`GeneratingKineticBlockEntity.updateGeneratedRotation`): the speed
  write in `kinetics/world.rs` → `fx::indicators::speed_written` (own source, speed level changed).
  Seen with a hand crank.

## Ported now

| Effect | Create source | How |
|---|---|---|
| Steam jet, boiler hiss (candle extinguish + STEAM, `SoundPool(4,2)`) | `SteamEngineBlockEntity.spawnParticles`, `BoilerData` | `fx/steam.rs`, from the engine's submit; `create:steam_jet` provider |
| Basin fluid specks | `BasinBlockEntity.createFluidParticles`, `BasinFluidParticle` | `fx/basin.rs`; basin update tag now carries `Fluids`; `create:basin_fluid` sprite (own 4×4 white PNG in `content/`) |
| Lit burner smoke/lava/soul/crackle, burner crackle, crushing gap crit | `LitBlazeBurnerBlock`, `BlazeBurnerBlock`, `CrushingWheelControllerBlock.animateTick` | `fx/animate.rs`: scans one 33×33 layer a tick near the camera with vanilla's sampling odds (ENGINE_REQUEST P1b-1) |
| Fan wind on players (elytra loop, fades) | `AirCurrent.Client.tickClientPlayerSounds` | `fx/wind.rs` |
| Eggs eaten by a burner (+80 burn, BLAZE_MUNCH) | `BlazeBurnerBlockEntity` / `thrownEggsGetEatenByBurner` | `machines::egg_impact`, `projectile_impact` hook in `lib.rs` |
| Sand paper eating sound + crumbs | `SandPaperItem.triggerUseEffects` | `machines::sanding_tick`, `on_use_tick` in `sandpaper.rs` |

Also: the cog ambience and UI sounds (`play_ui`: scroll value) are now counted by the probe.

## In game (final run `ingame.py p1 smoke p1b`)

211 checks, 208 pass; 3 fail, all in `p1b_deployer_belt` (see Not done). `p1_indicators`
and `p1b_basin` were changed after that run and pass on their own rerun (20 sparks for 1 shaft).
Counts below are from that run. Sounds are counted, not heard (`HORIZON_NO_AUDIO`).

| Check | Result |
|---|---|
| Indicators: player placement (goggles) | 20 spawned, 0 hidden/lost, 20 near; star visible in `indicators_tick_1.png` |
| Indicators: placement helper (shaft on shaft) | 20 |
| Indicators: hand crank starts (generator speed change) | 20; CRANKING 5 |
| Steam engine on a kindled boiler | jets 7, candle hiss 7, STEAM 7 (no jet caught in the one screenshot) |
| Basin, water + lava | 18–50 specks; orange speck in `basin.png` |
| Lit burners (regular, soul) + kindled burner | large smoke 107, lava 4, soul 7, crackle 5 |
| Crushing gap | crits 14 in 100 ticks |
| Fan wind on a survival player | elytra loop started |
| Survival player throws an egg at a smouldering burner | lit (kindled), BLAZE_MUNCH |
| Survival sand paper polish | sanding 6, quartz crumbs 50 |
| Kinetic ambience (91 cogs + motor) | cogs started, minecart hum started |
| Value board (hold use on a motor's box, sweep) | board opens, SCROLL_VALUE 1 |
| Backtank fills / clipboard paste of a filter-item filter without one | CONFIRM 1 / DENY 1, filter not pasted |
| Crafters craft a table | crafter_click 4, crafter_craft 1 |
| Pump out of an open pipe | 78 drops |
| Piston / pulley / clockwork / gantry / cart put down | disassemble 2 / 1 / 1 / 1 / 1; assemble only for piston and gantry (as Create) |
| Deployer with sand paper over a belt | **fails**: no sanding, no pickup |

Screenshots I looked at: indicators (3 ticks: none yet; 6 and 10: green star by the shaft), crank,
steam, basin, lit burner, pipe, value board, deployer belt. Lit burner smoke and lava, the board
and the pipe pour look right.

## Not done

- **Deployer sanding off a belt** (a standing deployer polishing item entities): behaviour
  isn't ported in `deployer.rs` ("Not ported: sandpaper polishing" for world items). No effect
  without it.
- **Deployer on a belt doesn't work at all** in my check: the quartz rides the belt under a
  down-facing deployer holding sand paper (`HeldItem`), the deployer cycles
  EXPANDING/WAITING/RETRACTING, but the belt never holds the item for it. The item rolls off,
  unpolished. The fx call (`belt_deployed`) is in place but is never reached. Owner: belts/deployer.
- **Filter deny** (`FilteringBehaviour.setFilter` refused): only Create's contraption controls,
  roller and table cloth refuse a filter, and none of them has a filter slot in the port yet.
  Nothing to hook.
- **Wrench cog bump** (`ScrollValueHandler.wrenchCog.bump`): the port has no custom wrench item
  renderer for the spinning gear. Needs one first.
- **Clockwork bearing click:** Create toggles it on an empty-hand click
  (`ClockworkBearingBlock.useItemOn`); the port only assembles it on a speed change. The check
  uses the motor. Owner: contraptions.
- The basin draws no fluid surface on the client (the specks float over an empty-looking basin):
  `render::draw_basin` doesn't draw what is in `Fluids`, or its kept draw doesn't refresh. Not
  fx. Owner: basin rendering.
- Basin swirl while a mixer runs (`moving`) is ported but not checked in game (needs a mixing
  recipe running).

## Shared files (one-line calls)

`lib.rs` (steam engine submit, basin update tag + submit, `hears_projectile_impacts` /
`projectile_impact` forwarders), `placement_helpers.rs`, `kinetics/world.rs`,
`processing/sandpaper.rs` (`polishing()` + `on_use_tick`).

`horizon-mod.toml`'s sha change is not committed.
