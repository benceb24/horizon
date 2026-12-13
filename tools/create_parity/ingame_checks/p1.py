"""In-game checks of package P1 (see ingame.py; helpers in ingame_lib.py): the sounds and particles of
the machines, counted where they arrive.

Sounds can't be heard here (`HORIZON_NO_AUDIO`), so the mod counts them: every sound packet that
reaches the client (`play_level_sound_at_position`) and every sound the client plays itself (the
kinetic ambience), by event id, read with the client command `/fxcount`; the particles the server
sends, by type, read with `/c fx counts`. Each check resets both, sets a machine up, lets a player
act where a player would (put the ingot on the depot, click the bearing, hold the wrench) and compares
the counts with what Create plays at that moment (the table in each check, from Create's source).
Screenshots of the particles go to shots/p1/."""
import re

from ingame_lib import *  # noqa: F401,F403

SHOTS = Path('/home/benceb/workspaces/horizon/.local/create-95/shots/p1')
X0, Z0 = 600, 600


def shot(name):
    SHOTS.mkdir(parents=True, exist_ok=True)
    path = SHOTS / f'{name}.png'
    clean_shot(path)
    return path


def fresh(x, z):
    """The arena, cleared of the items the last check left (a log the saw threw, a cobblestone)."""
    arena(x, z)
    cmd(f'kill @e[type=item,x={x + 8},y={Y},z={z + 8},distance=..24]')


def parse(line):
    """`fx <side> sounds{a=1,b=2} particles{c=3}` -> ({a: 1, b: 2}, {c: 3})."""
    def part(name):
        m = re.search(name + r'\{([^}]*)\}', line)
        out = {}
        for kv in (m.group(1).split(',') if m and m.group(1) else []):
            k, _, v = kv.rpartition('=')
            out[k] = int(v)
        return out
    return part('sounds'), part('particles')


def reset():
    cmd('c fx reset')
    for _ in range(3):
        ctl('chat', '/fxcount reset')
        time.sleep(0.5)
        if not any(client_counts()):
            break


LAST_SEQ = [0]


def client_counts():
    """The client's counts: a fresh `/fxcount` answer (numbered, newer than the last one read)."""
    for _ in range(4):
        ctl('chat', '/fxcount')
        time.sleep(0.5)
        msgs = json.dumps(ctl('messages', 20))
        found = [(int(n), body) for n, body in re.findall(r'fx client #(\d+) (sounds\{[^}]*\} particles\{[^}]*\})', msgs)]
        fresh = [f for f in found if f[0] > LAST_SEQ[0]]
        if fresh:
            n, body = max(fresh)
            LAST_SEQ[0] = n
            return parse(body)
    raise RuntimeError('no answer to /fxcount')


def server_particles():
    return parse(cmd('c fx counts'))[1]


def server_sounds():
    """The vanilla sounds the port's machines played (counted where they are played)."""
    return parse(cmd('c fx counts'))[0]


def total(counts, *ids):
    return sum(counts.get(i, 0) for i in ids)


def expect(out, what, counts, ids, at_least=1):
    n = total(counts, *ids)
    out.append((what, n >= at_least, f'{"+".join(ids)}={n} (want >= {at_least})'))


def wait_for_particle(pid, ticks, step=4):
    """Waits up to `ticks` until the server has sent a `pid` particle; True when it did."""
    for _ in range(0, ticks, step):
        if server_particles().get(pid, 0):
            return True
        wait_ticks(step)
    return False


def click_top(x, y, z, height=13 / 16):
    cmd(f'tp @s {x + 0.5} {y} {z - 1.1} 0 30')
    time.sleep(0.5)
    ctl('look-at', x + 0.5, y + height, z + 0.5)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')


def put_on_depot(x, y, z, item):
    """A player puts one `item` on the depot by clicking its top (again if the first click came
    before the world was ready)."""
    for _ in range(3):
        hold(item, 1)
        click_top(x, y, z)
        wait_ticks(4)
        if item.split(':')[1] in nbt(x, y, z, 'Items'):
            return True
    return False


def watch(x, y, z, frm=(0, 1.5, -3.5)):
    """Stand a few blocks off (x, y, z), looking at its middle."""
    ctl('tp', x + 0.5 + frm[0], y + frm[1], z + 0.5 + frm[2])
    ctl('look-at', x + 0.5, y + 0.5, z + 0.5)
    time.sleep(0.4)


def p1_press():
    """`PressingBehaviour`: the press comes down on the ingot a player put on the depot:
    MECHANICAL_PRESS_ACTIVATION (no wool under it: not the belt sound) and 15 crumbs of the ingot."""
    x, z = X0, Z0
    fresh(x, z)
    cmd(f'setblock {x + 4} {Y} {z + 4} create:depot')
    cmd(f'setblock {x + 2} {Y + 2} {z + 4} create:creative_motor[facing=east]{{ScrollValue:32}}')
    cmd(f'setblock {x + 3} {Y + 2} {z + 4} create:shaft[axis=x]')
    cmd(f'setblock {x + 4} {Y + 2} {z + 4} create:mechanical_press[facing=east]')
    reset()
    put_on_depot(x + 4, Y, z + 4, 'minecraft:iron_ingot')
    watch(x + 4, Y, z + 4, (1.5, 0.6, -2.0))
    out = []
    seen = wait_for_particle('minecraft:item', 120, 2)
    path = shot('press') if seen else None
    wait_ticks(10)
    sounds, _ = client_counts()
    parts = server_particles()
    expect(out, 'the press stroke sounded', sounds, ['create:mechanical_press_activation'])
    expect(out, 'its compounded event too', sounds, ['create:mechanical_press_activation_compounded_1'])
    out.append(('no belt sound off a belt', not total(sounds, 'create:mechanical_press_activation_belt'), str(sounds)))
    expect(out, '15 crumbs of the ingot', parts, ['minecraft:item'], 15)
    out.append(('press screenshot (look at it)', bool(path), str(path)))
    return out


def p1_mixer():
    """`MechanicalMixerBlockEntity`: MIXING when the head is down, crumbs of the basin's items while it mixes."""
    x, z = X0, Z0
    fresh(x, z)
    cmd(f'setblock {x + 4} {Y} {z + 4} create:basin')
    cmd(f'setblock {x + 4} {Y + 2} {z + 4} create:mechanical_mixer')
    cmd(f'setblock {x + 5} {Y + 2} {z + 4} create:cogwheel[axis=y]')
    cmd(f'setblock {x + 5} {Y + 3} {z + 4} create:creative_motor[facing=down]{{ScrollValue:64}}')
    reset()
    for item in ('minecraft:andesite', 'minecraft:iron_nugget'):
        cmd(f'summon item {x + 4.5} {Y + 1.2} {z + 4.5} {{Item:{{id:"{item}",count:4}}}}')
    watch(x + 4, Y + 1, z + 4, (2.0, 0.4, -2.0))
    seen = wait_for_particle('minecraft:item', 200, 4)
    path = shot('mixer') if seen else None
    wait_ticks(40)
    sounds, _ = client_counts()
    parts = server_particles()
    out = []
    expect(out, 'the mixer sounded', sounds, ['create:mixing'])
    expect(out, 'crumbs of the mix', parts, ['minecraft:item'], 4)
    out.append(('mixer screenshot (look at it)', bool(path), str(path)))
    return out


def p1_saw():
    """`SawBlockEntity`: SAW_ACTIVATE_WOOD at volume 3 when a log is cut, and crumbs while it cuts."""
    x, z = X0, Z0
    fresh(x, z)
    cmd(f'setblock {x + 4} {Y} {z + 4} create:mechanical_saw[facing=up,axis_along_first=false]')
    cmd(f'setblock {x + 4} {Y} {z + 6} create:creative_motor[facing=north]{{ScrollValue:32}}')
    cmd(f'setblock {x + 4} {Y} {z + 5} create:shaft[axis=z]')
    reset()
    cmd(f'summon item {x + 4.5} {Y + 1.2} {z + 4.5} {{Item:{{id:"minecraft:oak_log",count:1}}}}')
    watch(x + 4, Y, z + 4, (2.0, 0.8, -1.5))
    seen = wait_for_particle('minecraft:block', 160, 2)
    path = shot('saw') if seen else None
    wait_ticks(100)
    sounds, _ = client_counts()
    parts = server_particles()
    out = []
    expect(out, 'the saw cut the log with the wood sound', sounds, ['create:saw_activate_wood'])
    out.append(('not the stone one', not total(sounds, 'create:saw_activate_stone'), str(sounds)))
    # A block item's crumbs are the block's (`BlockParticleOption`), else the item's.
    expect(out, 'crumbs of the log', parts, ['minecraft:block'], 10)
    out.append(('saw screenshot (look at it)', bool(path), str(path)))
    return out


def p1_millstone():
    """`MillstoneBlockEntity`: crumbs of the input while it turns; the milling ambience
    (`SoundScapes`: crushing_1 and crushing_2 repeating) from the busy millstone."""
    x, z = X0, Z0
    fresh(x, z)
    cmd(f'setblock {x + 4} {Y} {z + 4} create:creative_motor[facing=up]{{ScrollValue:64}}')
    cmd(f'setblock {x + 4} {Y + 1} {z + 4} create:millstone')
    reset()
    cmd(f'summon item {x + 4.5} {Y + 2.1} {z + 4.5} {{Item:{{id:"minecraft:cobblestone",count:16}}}}')
    watch(x + 4, Y + 1, z + 4, (2.0, 1.0, -2.0))
    seen = wait_for_particle('minecraft:item', 120, 2)
    path = shot('millstone') if seen else None
    wait_ticks(80)
    sounds, _ = client_counts()
    parts = server_particles()
    out = []
    expect(out, 'crumbs while milling', parts, ['minecraft:item', 'minecraft:block'], 3)
    expect(out, 'the milling ambience', sounds, ['create:crushing_1', 'create:crushing_2'])
    out.append(('no crushing-wheel crunch from a millstone', not total(sounds, 'create:crushing_3'), str(sounds)))
    out.append(('millstone screenshot (look at it)', bool(path), str(path)))
    return out


def p1_crusher():
    """`CrushingWheelControllerBlockEntity`: crumbs of what falls between the wheels; the crushing
    ambience (crushing_1, 2 and 3)."""
    x, z = X0, Z0
    fresh(x, z)
    out = []
    ctrl = ''
    for rpm in (64, -64):
        cmd(f'setblock {x + 4} {Y + 1} {z + 4} create:creative_motor[facing=south]{{ScrollValue:{rpm}}}')
        cmd(f'setblock {x + 6} {Y + 1} {z + 4} create:creative_motor[facing=south]{{ScrollValue:{-rpm}}}')
        cmd(f'setblock {x + 4} {Y + 1} {z + 5} create:crushing_wheel[axis=z]')
        cmd(f'setblock {x + 6} {Y + 1} {z + 5} create:crushing_wheel[axis=z]')
        wait_ticks(10)
        ctrl = block(x + 5, Y + 1, z + 5)
        if 'facing=down' in ctrl:
            break
        cmd(f'fill {x + 4} {Y + 1} {z + 4} {x + 6} {Y + 1} {z + 5} minecraft:air')
    out.append(('wheels that crush downwards', 'facing=down' in ctrl, ctrl))
    reset()
    cmd(f'summon item {x + 5.5} {Y + 2.6} {z + 5.5} {{Item:{{id:"minecraft:cobblestone",count:8}}}}')
    watch(x + 5, Y + 1, z + 5, (0.0, 1.5, -3.0))
    seen = wait_for_particle('minecraft:block', 120, 2)
    path = shot('crusher') if seen else None
    wait_ticks(80)
    sounds, _ = client_counts()
    parts = server_particles()
    expect(out, 'crumbs between the wheels', parts, ['minecraft:block'], 4)
    expect(out, 'the crushing ambience', sounds, ['create:crushing_1', 'create:crushing_2', 'create:crushing_3'])
    out.append(('crusher screenshot (look at it)', bool(path), str(path)))
    return out


def p1_burner():
    """`BlazeBurnerBlockEntity.applyCreativeFuel`/`tryUpdateFuel`: a player feeds the burner coal:
    `entity.blaze.shoot` and a ring of 20 flames."""
    x, z = X0, Z0
    fresh(x, z)
    cmd(f'setblock {x + 4} {Y} {z + 4} create:blaze_burner[blaze=smouldering]')
    reset()
    hold('minecraft:coal', 4)
    watch(x + 4, Y, z + 4, (0.0, 0.0, -2.5))
    ctl('look-at', x + 4.5, Y + 0.5, z + 4.5)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(2)
    path = shot('burner')
    wait_ticks(10)
    sounds = server_sounds()
    parts = server_particles()
    out = []
    out.append(('the burner lit', 'blaze=' in block(x + 4, Y, z + 4) and 'smouldering' not in block(x + 4, Y, z + 4),
                block(x + 4, Y, z + 4)))
    expect(out, 'the blaze shot', sounds, ['minecraft:entity.blaze.shoot'])
    expect(out, '20 flames', parts, ['minecraft:flame'], 20)
    out.append(('burner screenshot (look at it)', path.exists(), str(path)))
    return out


def p1_spout():
    """`SpoutBlockEntity`: SPOUTING when it starts on the bottle, drops of water while it pours and a
    splash of 20 when the bottle fills."""
    x, z = X0, Z0
    fresh(x, z)
    cmd(f'setblock {x + 4} {Y} {z + 4} create:depot')
    cmd(f'setblock {x + 4} {Y + 2} {z + 4} create:spout')
    cmd(f'data merge block {x + 4} {Y + 2} {z + 4} {{Fluids:[{{id:"minecraft:water",amount:1000}}]}}')
    reset()
    put_on_depot(x + 4, Y, z + 4, 'minecraft:glass_bottle')
    watch(x + 4, Y + 1, z + 4, (1.5, 0.0, -2.0))
    seen = wait_for_particle('minecraft:block', 80, 2)
    path = shot('spout') if seen else None
    wait_ticks(40)
    sounds, _ = client_counts()
    parts = server_particles()
    out = []
    expect(out, 'the spout sounded', sounds, ['create:spout'])
    expect(out, 'water drops and the splash', parts, ['minecraft:block'], 20)
    out.append(('spout screenshot (look at it)', bool(path), str(path)))
    return out


def fan(kind, catalyst, pid, below=None):
    """A fan blowing east through `catalyst` onto a cobblestone held in the air by a glass wall:
    the air stream on the client (`create:air_flow`) and the processing type's particles on the item."""
    x, z = X0, Z0
    fresh(x, z)
    cmd(f'setblock {x + 2} {Y} {z + 6} create:creative_motor[facing=east]{{ScrollValue:64}}')
    cmd(f'setblock {x + 3} {Y} {z + 6} create:encased_fan[facing=east]')
    if below:
        cmd(f'setblock {x + 4} {Y - 1} {z + 6} {below}')
    cmd(f'setblock {x + 4} {Y} {z + 6} {catalyst}')
    cmd(f'fill {x + 8} {Y - 1} {z + 5} {x + 8} {Y + 2} {z + 7} minecraft:glass')
    wait_ticks(10)
    reset()
    cmd(f'summon item {x + 6.5} {Y + 0.2} {z + 6.5} {{Item:{{id:"minecraft:cobblestone",count:1}},PickupDelay:32767}}')
    ctl('tp', x + 5.5, Y + 0.5, z + 2.0)
    ctl('look-at', x + 5.5, Y + 0.3, z + 6.5)
    time.sleep(0.4)
    seen = wait_for_particle(pid, 160, 2)
    path = shot(f'fan_{kind}') if seen else None
    wait_ticks(20)
    _, cparts = client_counts()
    parts = server_particles()
    out = []
    expect(out, f'{kind}: the air stream', cparts, ['create:air_flow'], 10)
    expect(out, f'{kind}: the processing particles on the item', parts, [pid])
    out.append((f'{kind} screenshot (look at it)', bool(path), str(path)))
    return out


def p1_fan_smoking():
    """`SmokingType.spawnProcessingParticles`: POOF, 1 in 8 ticks, over a lit campfire."""
    return fan('smoking', 'minecraft:campfire[lit=true]', 'minecraft:poof')


def p1_fan_blasting():
    """`BlastingType`: LARGE_SMOKE, 1 in 8, through a kindled blaze burner (lava spreads onto the item)."""
    return fan('blasting', 'create:blaze_burner[blaze=kindled]{burnTimeRemaining:10000,fuelLevel:1}',
               'minecraft:large_smoke')


def p1_fan_haunting():
    """`HauntingType`: SOUL_FIRE_FLAME and SMOKE, 1 in 8, over soul fire."""
    return fan('haunting', 'minecraft:soul_fire', 'minecraft:soul_fire_flame', below='minecraft:soul_soil')


def p1_overstress():
    """`KineticEffectHandler.spawnEffect`: a water wheel turning five presses can't carry them: the
    network puffs smoke when it becomes overstressed."""
    x, z = X0, Z0
    fresh(x, z)
    cmd(f'setblock {x + 4} {Y + 1} {z + 6} create:water_wheel[facing=east]')
    cmd(f'fill {x + 5} {Y + 1} {z + 6} {x + 9} {Y + 1} {z + 6} create:mechanical_press[facing=east]')
    wait_ticks(5)
    reset()
    # On a glass post above the water the wheel spills, looking down at the presses.
    cmd(f'fill {x + 7} {Y + 1} {z + 2} {x + 7} {Y + 3} {z + 2} minecraft:glass')
    watch(x + 7, Y + 1, z + 6, (0.0, 3.0, -4.0))
    cmd(f'setblock {x + 4} {Y + 2} {z + 5} minecraft:water')
    seen = False
    for _ in range(30):
        wait_ticks(2)
        if client_counts()[1].get('minecraft:smoke', 0):
            seen = True
            break
    path = shot('overstress') if seen else None
    wait_ticks(10)
    _, cparts = client_counts()
    over = nbt(x + 7, Y + 1, z + 6, 'Overstressed')
    out = [('the presses are overstressed', 'true' in over or '1b' in over, over)]
    expect(out, 'smoke puffed from the overstressed blocks', cparts, ['minecraft:smoke'], 5)
    out.append(('overstress screenshot (look at it)', bool(path), str(path)))
    return out


def p1_contraption():
    """`MechanicalBearingBlockEntity.assemble`/`disassemble`: a player clicks the bearing: CONTRAPTION_ASSEMBLE;
    clicks again: CONTRAPTION_DISASSEMBLE (twice: the entity's and the bearing's)."""
    x, z = X0, Z0
    fresh(x, z)
    cmd(f'setblock {x + 4} {Y} {z + 4} create:creative_motor[facing=up]{{ScrollValue:8}}')
    cmd(f'setblock {x + 4} {Y + 1} {z + 4} create:mechanical_bearing[facing=up]')
    # A bearing tries to assemble when it starts turning (`onSpeedChanged`): with nothing on it
    # yet that does nothing, and the player's click is what assembles.
    wait_ticks(10)
    cmd(f'setblock {x + 4} {Y + 2} {z + 4} minecraft:oak_planks')
    reset()

    def running():
        return '1b' in nbt(x + 4, Y + 1, z + 4, 'Running')

    clicks = []
    for _ in range(3):  # a click that misses the bearing's side is clicked again
        click_side(x + 4, Y + 1, z + 4)
        wait_ticks(20)
        clicks.append(running())
        if clicks[-1]:
            break
    assembled = running()
    s1, _ = client_counts()
    for _ in range(3):
        click_side(x + 4, Y + 1, z + 4)
        wait_ticks(20)
        clicks.append(running())
        if not clicks[-1]:
            break
    s2, _ = client_counts()
    out = [('the player assembled the bearing', assembled, f'running after each click: {clicks}')]
    expect(out, 'assembling sounded', s1, ['create:contraption_assemble'])
    n = total(s2, 'create:contraption_disassemble')
    out.append(('disassembling sounded twice (the entity and the bearing)', n == 2, f'{n} ({s2})'))
    return out


def p1_wrench():
    """`IWrenchable.playRotateSound`: a player turns a gearbox with the wrench: WRENCH_ROTATE."""
    x, z = X0, Z0
    fresh(x, z)
    cmd(f'setblock {x + 4} {Y} {z + 4} create:gearbox[axis=x]')
    reset()
    hold('create:wrench', 1)
    cmd(f'tp @s {x + 4.5} {Y} {z + 2.5} 0 20')
    time.sleep(0.4)
    ctl('look-at', x + 4.5, Y + 0.5, z + 4.0)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(10)
    sounds, _ = client_counts()
    st = block(x + 4, Y, z + 4)
    return [('the gearbox turned', 'axis=x' not in st, st),
            ('the wrench sounded', total(sounds, 'create:wrench_rotate') >= 1, str(sounds))]


def p1_funnel():
    """`FunnelBlockEntity.flap`: a sideways funnel pulling items out of a chest flaps: FUNNEL_FLAP."""
    x, z = X0, Z0
    fresh(x, z)
    cmd(f'setblock {x + 4} {Y} {z + 4} minecraft:chest{{Items:[{{Slot:0b,id:"minecraft:cobblestone",count:4}}]}}')
    watch(x + 4, Y, z + 5, (0.0, 1.0, 2.5))
    reset()
    cmd(f'setblock {x + 4} {Y} {z + 5} create:andesite_funnel[facing=south,extracting=true]')
    wait_ticks(60)
    sounds, _ = client_counts()
    out = []
    expect(out, 'the funnel flapped', sounds, ['create:funnel_flap'])
    return out


def p1_indicators():
    """`KineticBlock.setPlacedBy` → `spawnRotationIndicators`: a player wearing goggles places a shaft
    against a turning motor's face: two ticks later twenty sparks circle it (green: slow). (A shaft
    put on a shaft goes through the placement helper, which doesn't call `setPlacedBy`.)"""
    x, z = X0, Z0
    fresh(x, z)
    cmd(f'setblock {x + 3} {Y} {z + 4} create:creative_motor[facing=east]{{ScrollValue:16}}')
    cmd('item replace entity @s armor.head with create:goggles')
    wait_ticks(5)
    reset()
    hold('create:shaft', 4)
    for _ in range(3):  # aim at the motor's east face, again if the click didn't place
        ctl('tp', x + 5.5, Y, z + 1.5)
        ctl('look-at', x + 3.96, Y + 0.5, z + 4.5)
        time.sleep(0.4)
        ctl('mouse', 'right', 'click')
        wait_ticks(2)
        if 'shaft' in block(x + 4, Y, z + 4):
            break
    to_hand_empty()  # no placement preview over the sparks
    ctl('look-at', x + 4.5, Y + 0.5, z + 4.5)
    wait_ticks(6)
    shot('indicators_early')
    wait_ticks(6)
    path = shot('indicators')
    _, cparts = client_counts()
    st = block(x + 4, Y, z + 4)
    cmd('item replace entity @s armor.head with minecraft:air')
    out = [('the player placed a shaft against the motor', 'shaft' in st, st)]
    n = cparts.get('create:rotation_indicator', 0)
    # A second click (the first not seen yet) puts another shaft on through the placement helper,
    # which sparks too (P1b): twenty per shaft placed.
    shafts = sum('shaft' in block(x + dx, Y, z + 4) for dx in (4, 5))
    out.append(('twenty rotation indicators per shaft placed', n == 20 * shafts, f'{n} for {shafts} shaft(s)'))
    out.append(('indicators screenshot (look at it)', path.exists(), str(path)))
    return out


CHECKS = {
    'p1_press': p1_press, 'p1_mixer': p1_mixer, 'p1_saw': p1_saw, 'p1_millstone': p1_millstone,
    'p1_crusher': p1_crusher, 'p1_burner': p1_burner, 'p1_spout': p1_spout,
    'p1_fan_smoking': p1_fan_smoking, 'p1_fan_blasting': p1_fan_blasting, 'p1_fan_haunting': p1_fan_haunting,
    'p1_overstress': p1_overstress, 'p1_contraption': p1_contraption, 'p1_wrench': p1_wrench,
    'p1_funnel': p1_funnel, 'p1_indicators': p1_indicators,
}
SMOKE = []
