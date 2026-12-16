"""In-game checks of package P1b (see ingame.py; helpers in ingame_lib.py and p1.py): the machine
effects P1 left out (steam engine, basin fluids, the lit burner, the crushing gap, fan wind, eggs at a
burner, sand paper), the rotation indicators seen on screen and from every source, and the P1 effects
nobody had run in game (ambience, crank, value board, confirm/deny, crafter, deployer on a belt, pipe
leaks, contraptions put down).

Sounds are counted where they arrive (`HORIZON_NO_AUDIO`), as in p1.py: `/fxcount` on the client,
`/c fx counts` on the server. The effects a player meets in survival (wind, sand paper, eggs) are
done by a survival player. Screenshots go to shots/p1b/."""
from ingame_lib import *  # noqa: F401,F403
from ingame_checks import base, p1
from ingame_checks.p1 import client_counts, expect, reset, server_particles, server_sounds, total, watch

SHOTS = Path('/home/benceb/workspaces/horizon/.local/create-95/shots/p1b')
X0, Z0 = 700, 700


def shot(name):
    SHOTS.mkdir(parents=True, exist_ok=True)
    path = SHOTS / f'{name}.png'
    clean_shot(path)
    return path


def fresh(x=X0, z=Z0):
    p1.fresh(x, z)


def goggles(on=True):
    cmd(f'item replace entity @s armor.head with {"create:goggles" if on else "minecraft:air"}')
    time.sleep(0.3)


def indicator_counts(cparts):
    keys = ['', '.hidden', '.lost', '.ticked', '.near', '.far']
    return {k or 'spawned': cparts.get('create:rotation_indicator' + k, 0) for k in keys}


# ---- Rotation indicators ----

def p1b_indicators():
    """`KineticBlock.setPlacedBy` → `spawnRotationIndicators`: a player in goggles places a shaft on
    a turning motor: twenty sparks circle it and are drawn (close shot from above)."""
    x, z = X0, Z0
    fresh(x, z)
    cmd(f'setblock {x + 3} {Y} {z + 4} create:creative_motor[facing=east]{{ScrollValue:16}}')
    goggles()
    wait_ticks(5)
    reset()
    hold('create:shaft', 4)
    SHOTS.mkdir(parents=True, exist_ok=True)
    for _ in range(3):
        ctl('tp', x + 5.5, Y, z + 1.5)
        ctl('look-at', x + 3.96, Y + 0.5, z + 4.5)
        time.sleep(0.4)
        ctl('key', 'f1', 'tap')  # no HUD: the sparks live 10 to 41 ticks, shoot them at once
        time.sleep(0.3)
        ctl('mouse', 'right', 'click')
        for i, ticks in enumerate((3, 3, 4)):
            wait_ticks(ticks)
            ctl('screenshot', str(SHOTS / f'indicators_tick_{i}.png'))
        ctl('key', 'f1', 'tap')
        if 'shaft' in block(x + 4, Y, z + 4):
            break
    to_hand_empty()
    ctl('tp', x + 4.5, Y, z + 2.6)
    ctl('look-at', x + 4.5, Y + 0.5, z + 4.5)
    wait_ticks(4)
    early = shot('indicators_early')
    wait_ticks(4)
    path = shot('indicators')
    wait_ticks(30)
    _, cparts = client_counts()
    goggles(False)
    n = indicator_counts(cparts)
    st = block(x + 4, Y, z + 4)
    return [('the player placed a shaft against the motor', 'shaft' in st, st),
            ('twenty sparks spawned and none removed for a missed spawn or no goggles',
             n['spawned'] == 20 and n['.hidden'] == 0 and n['.lost'] == 0, str(n)),
            ('they lived and stayed near the shaft', n['.ticked'] >= 20 and n['.near'] >= 15, str(n)),
            ('indicator screenshots 3, 6 and 10 ticks after placing, then later (look at them: green stars '
             'spread round the shaft)', path.exists(),
             ' '.join(str(SHOTS / f'indicators_tick_{i}.png') for i in range(3)) + f' {early} {path}')]


def p1b_indicators_helper():
    """`ShaftBlock.PlacementHelper` → `KineticBlock.onPlace`… → `spawnRotationIndicators`: a shaft put
    on a turning shaft's end through the placement helper sparks too."""
    x, z = X0, Z0
    fresh(x, z)
    cmd(f'setblock {x + 2} {Y} {z + 4} create:creative_motor[facing=east]{{ScrollValue:32}}')
    cmd(f'setblock {x + 3} {Y} {z + 4} create:shaft[axis=x]')
    goggles()
    wait_ticks(5)
    reset()
    hold('create:shaft', 4)
    for _ in range(3):
        ctl('tp', x + 3.5, Y, z + 2.0)
        ctl('look-at', x + 3.98, Y + 0.5, z + 4.5)
        time.sleep(0.4)
        ctl('mouse', 'right', 'click')
        wait_ticks(2)
        if 'shaft' in block(x + 4, Y, z + 4):
            break
    to_hand_empty()
    ctl('look-at', x + 4.5, Y + 0.5, z + 4.5)
    wait_ticks(4)
    path = shot('indicators_helper')
    wait_ticks(10)
    _, cparts = client_counts()
    goggles(False)
    n = indicator_counts(cparts)
    st = block(x + 4, Y, z + 4)
    return [('the helper put a shaft on the shaft\'s end', 'shaft' in st, st),
            ('sparks on the helper-placed shaft', n['spawned'] >= 20, str(n)),
            ('helper screenshot (look at it)', path.exists(), str(path))]


def p1b_crank():
    """`HandCrankBlockEntity`: a player in goggles holds use on a crank on a shaft: CRANKING while it
    turns, and the speed it starts generating sparks (`GeneratingKineticBlockEntity.updateGeneratedRotation`)."""
    x, z = X0, Z0
    fresh(x, z)
    cmd(f'setblock {x + 4} {Y} {z + 4} create:shaft[axis=y]')
    cmd(f'setblock {x + 4} {Y + 1} {z + 4} create:hand_crank[facing=up]')
    goggles()
    wait_ticks(5)
    reset()
    ctl('tp', x + 4.5, Y, z + 2.2)
    time.sleep(0.4)
    to_hand_empty()
    ctl('look-at', x + 4.5, Y + 1.3, z + 4.5)
    time.sleep(0.3)
    ctl('mouse', 'right', 'down')
    wait_ticks(8)
    path = shot('crank')
    wait_ticks(20)
    ctl('mouse', 'right', 'up')
    wait_ticks(6)
    sounds, cparts = client_counts()
    goggles(False)
    n = indicator_counts(cparts)
    out = []
    expect(out, 'the crank creaked', sounds, ['create:cranking'])
    out.append(('the crank\'s new speed sparked', n['spawned'] >= 20, str(n)))
    out.append(('crank screenshot (look at it)', path.exists(), str(path)))
    return out


# ---- Not ported before ----

def p1b_steam():
    """`SteamEngineBlockEntity.spawnParticles` and `BoilerData` sounds: a kindled boiler with pumped
    water turns an engine; each half turn puffs a steam jet, the pool plays the candle hiss and STEAM."""
    x, z = X0, Z0
    fresh(x, z)
    cmd(f'fill {x + 0} {Y - 1} {z + 4} {x + 3} {Y - 1} {z + 6} minecraft:stone')
    cmd(f'fill {x + 1} {Y} {z + 4} {x + 1} {Y} {z + 6} minecraft:water')
    cmd(f'fill {x + 4} {Y} {z + 4} {x + 5} {Y + 1} {z + 5} create:fluid_tank')
    cmd(f'setblock {x + 4} {Y - 1} {z + 4} create:blaze_burner[blaze=kindled]{{fuelLevel:1,burnTimeRemaining:10000}}')
    cmd(f'setblock {x + 2} {Y} {z + 5} create:fluid_pipe[east=true,west=true,north=false,south=false,up=false,down=false]')
    cmd(f'setblock {x + 3} {Y} {z + 5} create:mechanical_pump[facing=east]')
    cmd(f'setblock {x + 2} {Y + 1} {z + 5} create:creative_motor[facing=east]{{ScrollValue:64}}')
    cmd(f'setblock {x + 3} {Y + 1} {z + 5} create:cogwheel[axis=x]')
    cmd(f'setblock {x + 6} {Y} {z + 4} create:steam_engine[face=wall,facing=east]')
    cmd(f'setblock {x + 8} {Y} {z + 4} create:powered_shaft[axis=z]')
    wait_ticks(100)
    reset()
    watch(x + 7, Y, z + 4, (1.5, 1.0, -2.5))
    wait_ticks(10)
    path = shot('steam')
    wait_ticks(60)
    sounds, cparts = client_counts()
    heat = nbt(x + 4, Y, z + 4, 'Boiler')
    out = [('the boiler runs', 'ActiveHeat' in heat, heat[:160])]
    expect(out, 'steam jets', cparts, ['create:steam_jet'], 4)
    expect(out, 'the boiler hissed (candle extinguish)', sounds, ['minecraft:block.candle.extinguish'])
    expect(out, 'and steamed', sounds, ['create:steam'])
    out.append(('steam screenshot (look at it: white puffs at the engine)', path.exists(), str(path)))
    return out


def p1b_basin():
    """`BasinBlockEntity.createFluidParticles`: a basin with two fluids sprinkles their colours on
    the surface (`BasinFluidParticle`)."""
    x, z = X0, Z0
    fresh(x, z)
    cmd(f'setblock {x + 4} {Y} {z + 4} create:basin')
    cmd(f'data merge block {x + 4} {Y} {z + 4} '
        '{Fluids:[{id:"minecraft:water",amount:500},{id:"minecraft:lava",amount:500},{},{}]}')
    reset()
    cmd(f'tp @s {x + 4.5} {Y + 1} {z + 3.0} 0 55')  # over the rim, looking down at the surface
    time.sleep(0.4)
    wait_ticks(60)
    path = shot('basin')
    _, cparts = client_counts()
    out = [('the basin holds both fluids', 'lava' in nbt(x + 4, Y, z + 4, 'Fluids'), nbt(x + 4, Y, z + 4, 'Fluids')[:160])]
    expect(out, 'fluid specks on the surface', cparts, ['create:basin_fluid'], 6)
    out.append(('basin screenshot (look at it: blue and orange specks)', path.exists(), str(path)))
    return out


def p1b_lit_burner():
    """`LitBlazeBurnerBlock.animateTick` (large smoke, lava or soul, crackle) and
    `BlazeBurnerBlock.animateTick` (crackle while it burns). The lit burners are measured alone first:
    a kindled burner's block entity smokes too (`BlazeBurnerBlockEntity.spawnParticles`)."""
    x, z = X0, Z0
    fresh(x, z)
    cmd(f'setblock {x + 4} {Y} {z + 4} create:lit_blaze_burner[flame_type=regular]')
    cmd(f'setblock {x + 6} {Y} {z + 4} create:lit_blaze_burner[flame_type=soul]')
    reset()
    watch(x + 6, Y, z + 4, (0.0, 1.0, -3.0))
    t0 = gametime()
    wait_ticks(200)
    t1 = gametime()
    path = shot('lit_burner')
    sounds, cparts = client_counts()
    t2 = gametime()
    out = []
    expect(out, 'large smoke over the lit burners', cparts, ['minecraft:large_smoke'], 3)
    # Each lit burner smokes once per vanilla `animateTick` pick on it (P1b-1: the engine's
    # `block_animate_tick` hook): about vanilla's rate, from the camera block (feet + 1.62 eye).
    feet = (x + 6.5, Y + 1.0, z + 1.5)
    eye_block = (int(feet[0] // 1), int((feet[1] + 1.62) // 1), int(feet[2] // 1))
    per_tick = sum(vanilla_picks([b[i] - eye_block[i] for i in range(3)])
                   for b in ((x + 4, Y, z + 4), (x + 6, Y, z + 4)))
    lo, hi = per_tick * (t1 - t0), per_tick * (t2 - t0)
    smoke = total(cparts, 'minecraft:large_smoke')
    out.append(('lit burner smoke comes at vanilla animateTick odds (between 0.6x and 1.5x of the expected count)',
                0.6 * lo <= smoke <= 1.5 * hi, f'smoke {smoke}; expected {lo:.1f}..{hi:.1f} ({per_tick:.4f}/tick, ticks {t1 - t0}..{t2 - t0})'))
    expect(out, 'lava sparks from the regular one', cparts, ['minecraft:lava'])
    expect(out, 'souls from the soul one', cparts, ['minecraft:soul'])
    cmd(f'setblock {x + 8} {Y} {z + 4} create:blaze_burner[blaze=kindled]{{fuelLevel:1,burnTimeRemaining:10000}}')
    wait_ticks(200)
    sounds, _ = client_counts()
    crackles = total(sounds, 'minecraft:block.campfire.crackle')  # counted since the reset
    out.append(('crackling (lit burners, then with a kindled burner too)', crackles >= 2, f'crackle={crackles} (want >= 2)'))
    out.append(('lit burner screenshot (look at it)', path.exists(), str(path)))
    return out


def gametime():
    m = re.search(r'(\d+)', cmd('time query gametime'))
    return int(m.group(1)) if m else 0


def vanilla_picks(d):
    """Average `ClientLevel.animateTick` picks a tick on a block `d` from the camera block: each tick
    667 picks of `nextInt(r) - nextInt(r)` per axis for r = 16 and r = 32."""
    def p(r):
        out = 1.0
        for v in d:
            out *= max(0, r - abs(v)) / (r * r)
        return out
    return 667 * (p(16) + p(32))


def p1b_crusher_crit():
    """`CrushingWheelControllerBlock.animateTick`: crits in a valid gap."""
    x, z = X0, Z0
    fresh(x, z)
    cmd(f'setblock {x + 4} {Y + 1} {z + 4} create:creative_motor[facing=south]{{ScrollValue:64}}')
    cmd(f'setblock {x + 6} {Y + 1} {z + 4} create:creative_motor[facing=south]{{ScrollValue:-64}}')
    cmd(f'setblock {x + 4} {Y + 1} {z + 5} create:crushing_wheel[axis=z]')
    cmd(f'setblock {x + 6} {Y + 1} {z + 5} create:crushing_wheel[axis=z]')
    wait_ticks(10)
    reset()
    watch(x + 5, Y + 1, z + 5, (0.0, 1.5, -3.0))
    wait_ticks(100)
    _, cparts = client_counts()
    ctrl = block(x + 5, Y + 1, z + 5)
    out = [('a valid gap', 'valid=true' in ctrl, ctrl)]
    expect(out, 'crits in the gap', cparts, ['minecraft:crit'], 8)
    return out


def p1b_fan_wind():
    """`AirCurrent.Client.tickClientPlayerSounds`: a survival player in a fan's air hears the wind
    (the elytra flying sound) while it blows on them."""
    x, z = X0, Z0
    fresh(x, z)
    cmd(f'setblock {x + 2} {Y} {z + 6} create:creative_motor[facing=east]{{ScrollValue:128}}')
    cmd(f'setblock {x + 3} {Y} {z + 6} create:encased_fan[facing=east]')
    cmd(f'fill {x + 7} {Y} {z + 5} {x + 7} {Y + 2} {z + 7} minecraft:glass')
    wait_ticks(10)
    reset()
    cmd('gamemode survival')
    ctl('tp', x + 6.5, Y, z + 6.5)
    ctl('look', 90, 0)
    wait_ticks(40)
    sounds, _ = client_counts()
    cmd('gamemode creative')
    out = []
    expect(out, 'the wind on the player', sounds, ['minecraft:item.elytra.flying'])
    return out


def p1b_egg():
    """`BlazeBurnerBlockEntity` + `thrownEggsGetEatenByBurner`: a survival player throws an egg at a
    smouldering burner: it eats it (BLAZE_MUNCH), lights up and the egg doesn't break."""
    x, z = X0, Z0
    fresh(x, z)
    cmd(f'setblock {x + 4} {Y} {z + 4} create:blaze_burner[blaze=smouldering]')
    reset()
    cmd('gamemode survival')
    hold('minecraft:egg', 4)
    ctl('tp', x + 4.5, Y, z + 1.5)
    ctl('look-at', x + 4.5, Y + 0.6, z + 4.5)
    time.sleep(0.4)
    ctl('use-item')
    wait_ticks(20)
    sounds, _ = client_counts()
    st = block(x + 4, Y, z + 4)
    fuel = nbt(x + 4, Y, z + 4)
    cmd('gamemode creative')
    out = [('the burner lit up', 'smouldering' not in st, f'{st} {fuel[:160]}')]
    expect(out, 'it munched the egg', sounds, ['create:blaze_munch'])
    return out


def p1b_sandpaper():
    """`SandPaperItem.triggerUseEffects`: a survival player polishing rose quartz hears sanding every
    7 ticks from the 6th and sees crumbs of the quartz at their mouth (base check `sandpaper` acts)."""
    reset()
    results = base.check_sandpaper()
    sounds = server_sounds()
    parts = server_particles()
    expect(results, 'sanding sounded while polishing', sounds, ['create:sanding_short'], 3)
    expect(results, 'crumbs of the quartz', parts, ['minecraft:item'], 10)
    return results


# ---- P1's effects, run in game ----

def p1b_ambience():
    """`SoundScapes`: a big turning network around the player starts the kinetic hum (a minecart's
    rumble) and the cogs' grinding."""
    x, z = X0, Z0
    fresh(x, z)
    cmd(f'setblock {x + 1} {Y} {z + 2} create:creative_motor[facing=east]{{ScrollValue:64}}')
    # Cogwheels in a row along their axis turn together; neighbouring rows mesh.
    cmd(f'fill {x + 2} {Y} {z + 2} {x + 14} {Y} {z + 8} create:cogwheel[axis=x]')
    reset()
    ctl('tp', x + 8.5, Y + 1, z + 8.5)
    wait_ticks(60)
    sounds, _ = client_counts()
    out = []
    expect(out, 'the cogs grind', sounds, ['create:cogs'])
    expect(out, 'the kinetic hum', sounds, ['minecraft:entity.minecart.inside'])
    return out


def p1b_value_board():
    """`ValueSettingsScreen`: a player holds use on a motor's value box: the board opens, and moving
    along it ticks SCROLL_VALUE."""
    x, z = X0, Z0
    fresh(x, z)
    cmd(f'setblock {x + 4} {Y} {z + 4} create:creative_motor[facing=east]{{ScrollValue:48}}')
    ctl('tp', x + 4.5, Y, z + 1.5)
    time.sleep(1)
    to_hand_empty()
    reset()
    ctl('look-at', x + 4.5 - 1 / 16, Y + 0.5, z + 4.0 + 3.5 / 16)
    time.sleep(0.5)
    ctl('mouse', 'right', 'down')
    wait_ticks(15)
    screen = ctl('status', check=False).get('screen')
    # The board follows the cursor: sweep it across the middle of the screen.
    from ingame_checks import p3
    w, h = p3.gui_size()
    pts = [v for i in range(7) for v in (w // 2 - 60 + 20 * i, h // 2)]
    ctl('drag-at', *pts, check=False)
    wait_ticks(4)
    path = shot('value_board')
    ctl('release', check=False)
    wait_ticks(2)
    ctl('close', check=False)
    wait_ticks(4)
    sounds, _ = client_counts()
    out = [('the board opened', screen not in (None, 'playing'), str(screen))]
    expect(out, 'moving along it ticked', sounds, ['create:scroll_value'])
    out.append(('board screenshot', path.exists(), str(path)))
    return out


def p1b_confirm_deny():
    """CONFIRM: a backtank fills up (`playFilledEffect`). DENY: a survival player pastes a filter item
    filter with no filter item on them (`FilteringBehaviour.readFromClipboard`)."""
    x, z = X0, Z0
    fresh(x, z)
    # A backtank's shaft is on its top.
    cmd(f'setblock {x + 2} {Y} {z + 4} create:copper_backtank{{Air:890}}')
    fx, fz = x + 6, z + 4
    cmd(f'setblock {fx} {Y} {fz} minecraft:chest')
    cmd(f'setblock {fx + 2} {Y} {fz} minecraft:chest')
    cmd(f'setblock {fx} {Y} {fz + 1} create:brass_funnel[facing=south,extracting=true]{{Filter:{{id:"create:filter",count:1}}}}')
    cmd(f'setblock {fx + 2} {Y} {fz + 1} create:brass_funnel[facing=south,extracting=true]')
    reset()
    ctl('tp', x + 2.5, Y, z + 2.0)
    cmd(f'setblock {x + 2} {Y + 1} {z + 4} create:creative_motor[facing=down]{{ScrollValue:256}}')
    wait_ticks(60)
    s1, _ = client_counts()
    air = nbt(x + 2, Y, z + 4, 'Air')
    cmd('clear @s')
    hold('create:clipboard', 1)
    cmd(f'tp @s {fx + 1.5} {Y} {fz + 3.5} 180 20')
    time.sleep(0.6)
    ctl('look-at', fx + 0.5, Y + 0.2, fz + 1.4)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    time.sleep(1.0)
    cmd('gamemode survival')
    ctl('look-at', fx + 2.5, Y + 0.2, fz + 1.4)
    time.sleep(0.3)
    ctl('mouse', 'left', 'click')
    wait_ticks(10)
    s2, _ = client_counts()
    cmd('gamemode creative')
    out = [('the backtank filled', air.strip().endswith('900') or '900' in air, air)]
    expect(out, 'it confirmed', s1, ['create:confirm'])
    out.append(('the paste without a filter item was refused', 'create:filter' not in nbt(fx + 2, Y, fz + 1, 'Filter'),
                nbt(fx + 2, Y, fz + 1, 'Filter')[:120]))
    expect(out, 'with the deny sound', s2, ['create:deny'])
    return out


def p1b_crafter():
    """`MechanicalCrafterBlockEntity`: clicks as the grid assembles, the craft sound (base check `crafters` acts)."""
    reset()
    results = base.check_crafters()
    sounds, _ = client_counts()
    expect(results, 'crafter clicks', sounds, ['create:crafter_click'])
    expect(results, 'the craft', sounds, ['create:crafter_craft'])
    return results


def p1b_deployer_belt():
    """`BeltDeployerCallbacks.activate`: a deployer with sand paper over a belt polishes the rose quartz
    riding it: the pickup sound and the sanding."""
    x, z = X0, Z0
    fresh(x, z)
    cmd(f'setblock {x + 3} {Y} {z + 4} create:shaft[axis=z]')
    cmd(f'setblock {x + 7} {Y} {z + 4} create:shaft[axis=z]')
    ctl('tp', x + 5.5, Y, z + 1.5)
    time.sleep(0.6)
    hold('create:belt_connector', 1)
    ctl('interact', x + 3, Y, z + 4, 'north')
    ctl('interact', x + 7, Y, z + 4, 'north')
    wait_ticks(4)
    belt = block(x + 5, Y, z + 4)
    # `Mode:"USE"`: a deployer set by command without a mode punches (`NBTHelper.readEnum` takes the
    # first value), and a punching deployer leaves belt items alone (`BeltDeployerCallbacks`).
    cmd(f'setblock {x + 5} {Y + 2} {z + 4} create:deployer[facing=down,axis_along_first=false]'
        '{Mode:"USE",HeldItem:{id:"create:sand_paper",count:1}}')
    cmd(f'setblock {x + 5} {Y + 2} {z + 5} create:creative_motor[facing=north]{{ScrollValue:64}}')
    cmd(f'setblock {x + 3} {Y} {z + 5} create:creative_motor[facing=north]{{ScrollValue:16}}')
    wait_ticks(10)
    reset()
    # One on each side of the deployer: whichever way the belt runs, one passes under it.
    for bx in (x + 4, x + 6):
        cmd(f'summon item {bx + 0.5} {Y + 1.0} {z + 4.5} {{Item:{{id:"create:rose_quartz",count:1}}}}')
    wait_ticks(20)
    riding = nbt(x + 3, Y, z + 4, 'Items')
    watch(x + 5, Y, z + 4, (0.0, 2.5, -2.5))
    states = []
    for _ in range(12):
        wait_ticks(15)
        states.append(nbt(x + 5, Y + 2, z + 4, 'State').split(':')[-1].strip())
    path = shot('deployer_belt')
    sounds, _ = client_counts()
    vanilla = server_sounds()
    out = [('a belt under the deployer', 'belt' in belt, belt),
           ('the quartz on the belt 20 ticks in (info)', True, riding[:200])]
    expect(out, f'the sanding on the belt (deployer states {states})', sounds, ['create:sanding_short'])
    expect(out, 'the deployer picked the item up', vanilla, ['minecraft:entity.item.pickup'])
    polished = cmd(f'execute if entity @e[type=item,x={x + 5},y={Y},z={z + 4},distance=..6,nbt={{Item:{{id:"create:polished_rose_quartz"}}}}]')
    out.append(('polished quartz on the belt (info)', True, f'{polished} {path}'))
    return out


def p1b_pipe_leak():
    """`PipeConnection` flow out of an open end: a pump pushing water out of a pipe pours drops."""
    x, z = X0, Z0
    fresh(x, z)
    cmd(f'fill {x + 1} {Y - 1} {z + 4} {x + 1} {Y - 1} {z + 4} minecraft:water')
    cmd(f'setblock {x + 2} {Y - 1} {z + 4} create:fluid_pipe[east=true,west=true,north=false,south=false,up=false,down=false]')
    cmd(f'setblock {x + 3} {Y - 1} {z + 4} create:mechanical_pump[facing=east]')
    cmd(f'setblock {x + 4} {Y - 1} {z + 4} create:fluid_pipe[east=true,west=true,north=false,south=false,up=false,down=false]')
    # The pump turns as a cog: a cogwheel on it, driven by a motor beside that.
    cmd(f'setblock {x + 2} {Y} {z + 4} create:creative_motor[facing=east]{{ScrollValue:64}}')
    cmd(f'setblock {x + 3} {Y} {z + 4} create:cogwheel[axis=x]')
    cmd(f'fill {x + 5} {Y - 1} {z + 3} {x + 7} {Y - 2} {z + 5} minecraft:air')
    reset()
    watch(x + 5, Y - 1, z + 4, (0.0, 1.0, -3.0))
    wait_ticks(80)
    path = shot('pipe_leak')
    parts = server_particles()
    drops = {k: v for k, v in parts.items() if 'rotation_indicator' not in k}
    out = [('drops poured from the open end', sum(drops.values()) >= 10, str(parts)),
           ('pipe screenshot (look at it)', path.exists(), str(path))]
    return out


def disassembled(out, what, sounds, assembled_too=True):
    """Create plays CONTRAPTION_ASSEMBLE only from bearings, pistons and gantries; the put-down sound
    comes from the entity (and again from a bearing or piston)."""
    if assembled_too:
        expect(out, f'{what}: assembled sound', sounds, ['create:contraption_assemble'])
    expect(out, f'{what}: put-down sound', sounds, ['create:contraption_disassemble'])


def p1b_piston():
    """`MechanicalPistonBlockEntity.disassemble`: a piston pushes planks out; its motor taken away,
    it puts them down with the sound (twice: entity and piston)."""
    x, z = X0, Z0
    fresh(x, z)
    r = z + 6
    for i in range(3):
        cmd(f'setblock {x + 1 + i} {Y} {r} create:piston_extension_pole[facing=east]')
    cmd(f'setblock {x + 4} {Y} {r} create:mechanical_piston[facing=east,state=retracted,axis_along_first=false]')
    cmd(f'setblock {x + 5} {Y} {r} minecraft:oak_planks')
    reset()
    cmd(f'setblock {x + 4} {Y} {r + 1} create:shaft[axis=z]')
    cmd(f'setblock {x + 4} {Y} {r + 2} create:creative_motor[facing=north]{{ScrollValue:16}}')
    watch(x + 6, Y, r, (0.0, 1.5, -4.0))
    wait_ticks(30)
    cmd(f'setblock {x + 4} {Y} {r + 2} minecraft:air')
    wait_ticks(20)
    sounds, _ = client_counts()
    out = []
    disassembled(out, 'piston', sounds)
    return out


def p1b_pulley():
    """`PulleyBlockEntity.disassemble`: a rope pulley lowers planks; motor gone, it puts them down."""
    x, z = X0, Z0
    fresh(x, z)
    cmd(f'setblock {x + 4} {Y + 5} {z + 6} create:rope_pulley[axis=x]')
    cmd(f'setblock {x + 4} {Y + 4} {z + 6} minecraft:oak_planks')
    reset()
    cmd(f'setblock {x + 3} {Y + 5} {z + 6} create:creative_motor[facing=east]{{ScrollValue:16}}')
    watch(x + 4, Y + 3, z + 6, (0.0, 0.0, -4.0))
    wait_ticks(30)
    cmd(f'setblock {x + 3} {Y + 5} {z + 6} minecraft:air')
    wait_ticks(20)
    sounds, _ = client_counts()
    out = []
    disassembled(out, 'pulley', sounds, assembled_too=False)
    return out


def p1b_clockwork():
    """`ClockworkBearingBlockEntity`: a clockwork bearing raises its hand when its motor starts and
    puts it down when the motor goes: the entity's put-down sound only (Create's clockwork bearing
    plays no assemble sound of its own). (Create also toggles it on an empty-hand click; the port
    doesn't take clicks on it.)"""
    x, z = X0, Z0
    fresh(x, z)
    cmd(f'setblock {x + 4} {Y + 1} {z + 4} create:clockwork_bearing[facing=up]')
    cmd(f'setblock {x + 4} {Y + 2} {z + 4} minecraft:oak_planks')
    reset()
    cmd(f'setblock {x + 4} {Y} {z + 4} create:creative_motor[facing=up]{{ScrollValue:8}}')
    wait_ticks(30)
    up = nbt(x + 4, Y + 1, z + 4, 'Running')
    cmd(f'setblock {x + 4} {Y} {z + 4} minecraft:air')
    wait_ticks(20)
    sounds, _ = client_counts()
    out = [('the clockwork bearing raised its hand', '1b' in up, up)]
    disassembled(out, 'clockwork', sounds, assembled_too=False)
    return out


def p1b_gantry():
    """`GantryCarriageBlockEntity`: a carriage runs to the end of its shaft and puts its load down
    (base check `gantry_parts` acts)."""
    reset()
    results = base.check_gantry_parts()
    wait_ticks(200)
    sounds, _ = client_counts()
    disassembled(results, 'gantry', sounds)
    return results


def p1b_carts():
    """`CartAssemblerBlockEntity`: a cart picks the planks up at one assembler and puts them down at
    the next (base check `carts` acts)."""
    reset()
    results = base.check_carts()
    sounds, _ = client_counts()
    disassembled(results, 'cart', sounds, assembled_too=False)
    return results


CHECKS = {
    'p1b_indicators': p1b_indicators, 'p1b_indicators_helper': p1b_indicators_helper, 'p1b_crank': p1b_crank,
    'p1b_steam': p1b_steam, 'p1b_basin': p1b_basin, 'p1b_lit_burner': p1b_lit_burner,
    'p1b_crusher_crit': p1b_crusher_crit, 'p1b_fan_wind': p1b_fan_wind, 'p1b_egg': p1b_egg,
    'p1b_sandpaper': p1b_sandpaper, 'p1b_ambience': p1b_ambience, 'p1b_value_board': p1b_value_board,
    'p1b_confirm_deny': p1b_confirm_deny, 'p1b_crafter': p1b_crafter, 'p1b_deployer_belt': p1b_deployer_belt,
    'p1b_pipe_leak': p1b_pipe_leak, 'p1b_piston': p1b_piston, 'p1b_pulley': p1b_pulley,
    'p1b_clockwork': p1b_clockwork, 'p1b_gantry': p1b_gantry, 'p1b_carts': p1b_carts,
}
SMOKE = []
