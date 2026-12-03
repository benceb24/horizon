#!/usr/bin/env python3
"""Player checks: the Create port in a real single-player game (the window is a client of its own server
thread, as players play), driven through horizon-ctl with real clicks and placements.

    python3 tools/create_parity/ingame.py                 # every check
    python3 tools/create_parity/ingame.py depot chain     # some
    python3 tools/create_parity/ingame.py --keep          # leave the game running afterwards

Needs target/fast/{horizon-client,horizon-ctl,horizon-wasm-std.wasm}, the built create.hmod, prepared 26.3
resources (--resources) and Xvfb. Everything the game writes goes to .local/create-ingame (CLAUDE.md: fresh
homes, no audio). The RCON harness (run.py) can't see these: clicks predicted on the client, placement
state from the player's look, fluids a bucket pours.
"""
import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
WORK = Path(os.environ.get('CREATE_INGAME_WORK', ROOT / '.local' / 'create-ingame'))
TARGET = Path(os.environ.get('CARGO_TARGET_DIR', ROOT / 'target')) / 'fast'
DISPLAY = os.environ.get('CREATE_INGAME_DISPLAY', ':96')
SOCKET = Path(os.environ.get('CREATE_INGAME_SOCKET', f'/tmp/create-ingame-{os.getuid()}.sock'))
DEFAULT_RESOURCES = Path('/srv/homeserver/minecraft/horizon/resources')
# A platform away from spawn, over the generated terrain.
Y = 120


def ctl(*args, check=True):
    out = subprocess.run([str(TARGET / 'horizon-ctl'), '--socket', str(SOCKET), *map(str, args)],
                         capture_output=True, text=True, timeout=300)
    text = out.stdout.strip()
    try:
        value = json.loads(text.splitlines()[-1]) if text else {}
    except json.JSONDecodeError:
        value = {'raw': text}
    if check and isinstance(value, dict) and 'error' in value:
        raise RuntimeError(f'{args}: {value["error"]}')
    return value


def cmd(line):
    return ' '.join(ctl('command', line).get('chat', []))


def nbt(x, y, z, path=''):
    return cmd(f'data get block {x} {y} {z} {path}'.strip())


def block(x, y, z):
    return ctl('block', x, y, z).get('state', '')


def hold(item, count=64):
    cmd(f'item replace entity @s hotbar.0 with {item} {count}')
    ctl('select', 1)
    time.sleep(0.5)  # the server's slot change reaches the client


def wait_ticks(n):
    ctl('wait', n)


def up(resources, world):
    shutil.rmtree(WORK, ignore_errors=True)
    game = WORK / 'game'
    (game / 'horizon-mods').mkdir(parents=True)
    shutil.copy2(ROOT / 'fork-mods/create/target/horizon-mod/create.hmod', game / 'horizon-mods/create.hmod')
    (game / 'horizon-mods.txt').write_text('mod.create:true\n')
    (game / 'options.txt').write_text('renderDistance:4\nsimulationDistance:4\n')
    env = dict(os.environ, DISPLAY=DISPLAY, HORIZON_NO_AUDIO='1', HORIZON_LAUNCHER_NO_SELF_UPDATE='1')
    for key in ('HORIZON_HOME', 'HORIZON_LAUNCHER_HOME', 'XDG_DATA_HOME', 'XDG_CONFIG_HOME'):
        (WORK / 'home' / key).mkdir(parents=True)
        env[key] = str(WORK / 'home' / key)
    xvfb = None
    if not Path(f'/tmp/.X11-unix/X{DISPLAY[1:]}').exists():
        xvfb = subprocess.Popen(['Xvfb', DISPLAY, '-screen', '0', '1280x720x24', '-nolisten', 'tcp'],
                                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
        time.sleep(1)
    subprocess.run([str(TARGET / 'horizon-ctl'), '--socket', str(SOCKET), 'launch', '--world', world, '--creative',
                    '--offscreen', '--wait', '--game', str(TARGET / 'horizon-client'), '--resources', str(resources),
                    '--game-dir', str(game)], env=env, cwd=game, check=True, stdout=subprocess.DEVNULL, timeout=600)
    cmd('gamerule advance_time false')
    cmd('gamerule spawn_mobs false')
    cmd('time set noon')
    return xvfb


def arena(x0, z0):
    """A clear stone floor at Y-1 from (x0, z0), 16 by 16, the player standing south of it."""
    cmd(f'forceload add {x0 - 2} {z0 - 2} {x0 + 16} {z0 + 16}')
    cmd(f'fill {x0 - 2} {Y - 1} {z0 - 2} {x0 + 16} {Y - 1} {z0 + 16} minecraft:stone')
    cmd(f'fill {x0 - 2} {Y} {z0 - 2} {x0 + 16} {Y + 8} {z0 + 16} minecraft:air')
    ctl('tp', x0 + 0.5, Y, z0 + 0.5)
    time.sleep(1)


# --- checks: each returns a list of (what, ok, detail) -----------------------------------------------------

def check_depot():
    x, z = 0, 0
    arena(x, z)
    ctl('tp', x + 4.5, Y, z + 0.5)
    hold('create:depot', 4)
    ctl('place', x + 4, Y, z + 4)
    hold('minecraft:iron_ingot', 16)
    ctl('interact', x + 4, Y, z + 4, 'up')
    wait_ticks(5)
    held = nbt(x + 4, Y, z + 4, 'Items')
    out = [('a right-click with 16 ingots puts them on the depot', 'iron_ingot' in held and '16' in held, held)]
    # A press two above, driven by a motor the player places against it.
    hold('create:mechanical_press', 4)
    cmd(f'setblock {x + 3} {Y + 2} {z + 4} minecraft:stone')
    ctl('tp', x + 5.5, Y, z + 2.5)
    time.sleep(1)
    ctl('interact', x + 3, Y + 2, z + 4, 'east')
    facing = block(x + 4, Y + 2, z + 4)
    side = 'north' if 'facing=north' in facing or 'facing=south' in facing else 'east'
    hold('create:creative_motor', 4)
    ctl('interact', x + 4, Y + 2, z + 4, side)
    wait_ticks(200)
    held = nbt(x + 4, Y, z + 4, 'Items')
    out.append(('the press over it makes iron sheets', 'iron_sheet' in held, held))
    return out


def check_chain():
    x, z = 20, 0
    arena(x, z)
    ctl('tp', x + 4.5, Y, z + 0.5)
    hold('create:encased_chain_drive', 8)
    cmd(f'setblock {x + 3} {Y} {z + 4} minecraft:stone')
    ctl('place', x + 4, Y, z + 4)
    ctl('place', x + 5, Y, z + 4)
    ctl('place', x + 6, Y, z + 4)
    wait_ticks(4)
    states = [block(x + i, Y, z + 4) for i in (4, 5, 6)]
    parts = [s.split('part=')[1].split(',')[0].rstrip(']') if 'part=' in s else '?' for s in states]
    out = [('three chain drives in a row chain up (start, middle, end)', sorted(parts) == ['end', 'middle', 'start'],
            ' '.join(states))]
    axis = states[0].split('axis=')[1][0] if 'axis=' in states[0] else 'y'
    cmd(f'setblock {x + 3} {Y} {z + 4} minecraft:air')
    face = {'x': 'west', 'y': 'up', 'z': 'north'}[axis]
    hold('create:creative_motor', 4)
    ctl('interact', x + 4, Y, z + 4, face)
    wait_ticks(10)
    speeds = [nbt(x + i, Y, z + 4, 'Speed') for i in (4, 5, 6)]
    out.append(('a motor on the first turns the last', all('16.0f' in s for s in speeds), ' | '.join(speeds)))
    return out


def check_water_wheel():
    x, z = 40, 0
    arena(x, z)
    # A wheel on the floor; water poured on a ledge above beside it falls past its side.
    ctl('tp', x + 2.5, Y, z + 4.5)
    hold('create:water_wheel', 2)
    ctl('look', 0, 0)
    ctl('place', x + 4, Y, z + 4)
    state = block(x + 4, Y, z + 4)
    axis_x = 'facing=east' in state or 'facing=west' in state
    ledge = (x + 4, Y + 1, z + 6) if axis_x else (x + 6, Y + 1, z + 4)
    cmd(f'setblock {ledge[0]} {ledge[1]} {ledge[2]} minecraft:stone')
    face = 'north' if axis_x else 'west'
    hold('minecraft:water_bucket', 1)
    ctl('tp', x + 2.5, Y, z + 2.5)
    ctl('look-at-block', *ledge, face)
    ctl('use-item')
    wait_ticks(30)
    speed = nbt(x + 4, Y, z + 4, 'Speed')
    out = [('a bucket of water falling past a placed wheel turns it', 'Speed' not in speed and '0.0f' not in speed
            and 'f' in speed, f'{state} speed {speed}')]
    hold('create:shaft', 8)
    shaft_face = state.split('facing=')[1].rstrip(']') if 'facing=' in state else 'north'
    ctl('interact', x + 4, Y, z + 4, shaft_face, check=False)
    wait_ticks(5)
    return out


def check_saw():
    x, z = 60, 0
    arena(x, z)
    ctl('tp', x + 4.5, Y, z + 3.7)
    time.sleep(1)
    hold('create:mechanical_saw', 4)
    ctl('look', 0, 70)  # down at the floor in front, facing south
    time.sleep(0.5)
    ctl('mouse', 'right', 'click')
    wait_ticks(4)
    ctl('tp', x + 4.5, Y, z + 1.5)
    state = block(x + 4, Y, z + 4)
    # Placed on the floor looking south: facing up, its shaft across the look (z), not flipped.
    out = [('a saw placed on the floor faces up, its shaft along the look',
            'facing=up' in state and 'axis_along_first=false' in state and 'flipped=true' in state, state)]
    hold('create:creative_motor', 4)
    ctl('interact', x + 4, Y, z + 4, 'north')
    wait_ticks(5)
    speed = nbt(x + 4, Y, z + 4, 'Speed')
    out.append(('a motor on its shaft drives it', 'f' in speed and '0.0f' not in speed, speed))
    return out


def check_encase_crank():
    x, z = 80, 0
    arena(x, z)
    ctl('tp', x + 4.5, Y, z + 1.5)
    time.sleep(1)
    cmd(f'setblock {x + 4} {Y} {z + 4} create:shaft[axis=z]')
    cmd(f'setblock {x + 4} {Y} {z + 5} create:cogwheel[axis=z]')
    wait_ticks(2)
    hold('create:andesite_casing', 8)
    ctl('interact', x + 4, Y, z + 4, 'up')
    wait_ticks(4)
    state = block(x + 4, Y, z + 4)
    out = [('a casing used on a shaft encases it (and is not placed beside it)',
            'andesite_encased_shaft[axis=z]' in state and 'casing' not in block(x + 4, Y + 1, z + 4), state)]
    hold('create:hand_crank', 4)
    ctl('interact', x + 4, Y, z + 4, 'north')
    crank = block(x + 4, Y, z + 3)
    hold('minecraft:stick', 1)
    # A player holds use on a crank (a use every 4 ticks keeps it turning).
    ctl('look-at-block', x + 4, Y, z + 3, 'north')
    ctl('mouse', 'right', 'down')
    time.sleep(1)
    speed = nbt(x + 4, Y, z + 5, 'Speed')
    ctl('mouse', 'right', 'up')
    out.append(('a hand crank placed on it and turned drives the cogwheel behind',
                'crank' in crank and '0.0f' not in speed and 'f' in speed, f'{crank} {speed}'))
    return out


def check_buckets():
    x, z = 100, 0
    arena(x, z)
    ctl('tp', x + 4.5, Y, z + 1.5)
    time.sleep(1)
    cmd(f'setblock {x + 4} {Y} {z + 4} create:fluid_tank')
    cmd(f'setblock {x + 6} {Y} {z + 4} create:item_drain')
    wait_ticks(2)
    hold('minecraft:water_bucket', 1)
    ctl('interact', x + 4, Y, z + 4, 'north')
    wait_ticks(4)
    tank = nbt(x + 4, Y, z + 4)
    spilled = block(x + 4, Y, z + 3)
    out = [('a water bucket fills a fluid tank without pouring water in front',
            'water' in tank and 'water' not in spilled, f'{tank[:160]} | in front: {spilled}')]
    ctl('tp', x + 6.5, Y, z + 1.5)
    time.sleep(1)
    hold('minecraft:water_bucket', 1)
    ctl('interact', x + 6, Y, z + 4, 'up')
    wait_ticks(4)
    drain = nbt(x + 6, Y, z + 4)
    out.append(('a water bucket empties into an item drain', 'water' in drain
                and 'water' not in block(x + 6, Y + 1, z + 4), drain[:160]))
    return out


def inventory_count(item):
    inv = ctl('inventory')
    return json.dumps(inv).count(item), inv


def count_of(item):
    """How many of `item` the player has, from `clear @s <item> 0` (it counts without clearing)."""
    out = cmd(f'clear @s {item} 0')
    digits = [int(w) for w in out.replace('.', ' ').split() if w.isdigit()]
    return digits[0] if digits else 0


def check_casing():
    """`create:item_application` by hand: andesite alloy on a stripped log makes an andesite casing."""
    x, z = 120, 0
    arena(x, z)
    cmd('gamemode survival')
    ctl('tp', x + 4.5, Y, z + 1.5)
    time.sleep(1)
    cmd(f'setblock {x + 4} {Y} {z + 4} minecraft:stripped_oak_log[axis=y]')
    hold('create:andesite_alloy', 4)
    ctl('interact', x + 4, Y, z + 4, 'north')
    wait_ticks(4)
    state = block(x + 4, Y, z + 4)
    left = count_of('create:andesite_alloy')
    out = [('andesite alloy on a stripped log makes an andesite casing', 'andesite_casing' in state, state),
           ('one alloy is used (survival)', left == 3, f'{left} left')]
    cmd(f'setblock {x + 6} {Y} {z + 4} minecraft:stripped_spruce_wood[axis=x]')
    hold('minecraft:copper_ingot', 2)
    ctl('interact', x + 6, Y, z + 4, 'north')
    wait_ticks(4)
    state = block(x + 6, Y, z + 4)
    out.append(('a copper ingot on stripped wood makes a copper casing', 'copper_casing' in state, state))
    cmd('gamemode creative')
    return out


def check_burner():
    """The empty blaze burner: placed empty, and it captures a blaze."""
    x, z = 140, 0
    arena(x, z)
    cmd('gamemode survival')
    cmd('difficulty easy')
    ctl('tp', x + 4.5, Y, z + 1.5)
    time.sleep(1)
    hold('create:empty_blaze_burner', 2)
    ctl('place', x + 4, Y, z + 4)
    wait_ticks(4)
    state = block(x + 4, Y, z + 4)
    out = [('the empty burner places a burner without a blaze', 'blaze_burner' in state and 'blaze=none' in state, state)]
    cmd(f'summon minecraft:blaze {x + 4.5} {Y} {z + 2.5} {{NoAI:1b,Silent:1b}}')
    wait_ticks(4)
    blaze = [e for e in ctl('entities', 6, 'blaze').get('entities', [])]
    if blaze:
        ctl('interact-entity', blaze[0]['id'])
        wait_ticks(4)
    filled = count_of('create:blaze_burner')
    gone = not ctl('entities', 6, 'blaze').get('entities', [])
    out.append(('using it on a blaze captures it: a blaze burner, the blaze gone', filled == 1 and gone,
                f'burners {filled}, blaze gone {gone}, {len(blaze)} found'))
    hold('create:blaze_burner', 1)
    ctl('place', x + 6, Y, z + 4)
    wait_ticks(4)
    state = block(x + 6, Y, z + 4)
    out.append(('a blaze burner places with its blaze (smouldering)', 'blaze=smouldering' in state, state))
    cmd('difficulty peaceful')
    cmd('gamemode creative')
    return out


def check_sandpaper():
    """Sand paper held in use polishes the rose quartz in the other hand."""
    x, z = 160, 0
    arena(x, z)
    cmd('gamemode survival')
    ctl('tp', x + 4.5, Y, z + 1.5)
    time.sleep(1)
    cmd('item replace entity @s weapon.offhand with create:rose_quartz 2')
    hold('create:sand_paper', 1)
    ctl('look', 0, 0)
    ctl('use-item', '--hold', 2.5)
    wait_ticks(5)
    polished = count_of('create:polished_rose_quartz')
    raw = count_of('create:rose_quartz')
    paper = cmd('data get entity @s SelectedItem')
    out = [('holding use polishes one rose quartz', polished == 1 and raw == 1, f'polished {polished}, raw {raw}'),
           ('the paper wears by one', 'damage' in paper and '1' in paper, paper[:200])]
    cmd('gamemode creative')
    return out


def check_wrench_drops():
    """A sneaking wrench picks up a block that needs a pickaxe (it used to drop nothing)."""
    x, z = 180, 0
    arena(x, z)
    cmd('gamemode survival')
    ctl('tp', x + 4.5, Y, z + 1.5)
    time.sleep(1)
    cmd(f'setblock {x + 4} {Y} {z + 4} create:mechanical_press[facing=north]')
    hold('create:wrench', 1)
    ctl('key', 'shift', 'down')
    time.sleep(0.3)
    ctl('interact', x + 4, Y, z + 4, 'north')
    ctl('key', 'shift', 'up')
    wait_ticks(4)
    got = count_of('create:mechanical_press')
    gone = 'air' in block(x + 4, Y, z + 4)
    cmd('gamemode creative')
    return [('sneak-wrenching a press picks it up into the inventory', got == 1 and gone, f'{got} in inventory, removed {gone}')]


def check_belts():
    """A broken belt part on a pulley drops its shaft; creative placement keeps the connector."""
    x, z = 200, 0
    arena(x, z)
    ctl('tp', x + 4.5, Y, z + 1.5)
    time.sleep(1)
    cmd(f'setblock {x + 3} {Y} {z + 4} create:shaft[axis=z]')
    cmd(f'setblock {x + 6} {Y} {z + 4} create:shaft[axis=z]')
    hold('create:belt_connector', 1)
    ctl('interact', x + 3, Y, z + 4, 'north')
    ctl('interact', x + 6, Y, z + 4, 'north')
    wait_ticks(4)
    belt = block(x + 4, Y, z + 4)
    kept = count_of('create:belt_connector')
    out = [('the connector lays a belt and creative keeps the connector', 'belt' in belt and kept == 1, f'{belt} kept {kept}')]
    cmd(f'setblock {x + 3} {Y} {z + 4} minecraft:air destroy')
    wait_ticks(4)
    items = cmd(f'execute if entity @e[type=item,x={x + 3},y={Y},z={z + 4},distance=..3,nbt={{Item:{{id:"create:shaft"}}}}]')
    out.append(('breaking the start part drops its shaft', 'passed' in items.lower() or 'test passed' in items.lower(), items))
    return out


def check_crafters():
    """Four crafters placed against each other point their arrows together and craft a table."""
    x, z = 220, 0
    arena(x, z)
    cmd('gamemode survival')
    ctl('tp', x + 4.5, Y, z + 1.5)
    time.sleep(1)
    cmd(f'setblock {x + 4} {Y} {z + 4} minecraft:chest')
    for p in [(4, 1), (5, 1), (4, 2), (5, 2)]:
        cmd(f'setblock {x + p[0]} {Y + p[1]} {z + 4} create:mechanical_crafter[facing=north,pointing=down]')
    cmd(f'setblock {x + 5} {Y + 1} {z + 4} create:mechanical_crafter[facing=north,pointing=right]')
    # Crafters have no shaft: a cogwheel beside them drives them.
    cmd(f'setblock {x + 3} {Y + 1} {z + 4} create:cogwheel[axis=z]')
    cmd(f'setblock {x + 3} {Y + 1} {z + 5} create:creative_motor[facing=north]{{ScrollValue:64}}')
    wait_ticks(4)
    hold('minecraft:oak_planks', 4)
    for p in [(4, 1), (5, 1), (4, 2), (5, 2)]:
        ctl('interact', x + p[0], Y + p[1], z + 4, 'north')
        wait_ticks(2)
    planks = count_of('minecraft:oak_planks')
    wait_ticks(300)
    chest = nbt(x + 4, Y, z + 4, 'Items')
    cmd('gamemode creative')
    return [("a click on each crafter's front puts one plank in", planks == 0, f'{planks} planks left'),
            ('they craft a crafting table into the chest', 'crafting_table' in chest, chest)]


def check_goggles():
    """Goggles worn on the head; looking at a motor shows the goggle overlay (screenshot)."""
    x, z = 240, 0
    arena(x, z)
    ctl('tp', x + 4.5, Y, z + 1.5)
    time.sleep(1)
    cmd(f'setblock {x + 4} {Y} {z + 4} create:creative_motor[facing=east]')
    cmd(f'setblock {x + 5} {Y} {z + 4} create:speedometer[facing=north]')
    cmd(f'setblock {x + 6} {Y} {z + 4} create:mechanical_press[facing=east]')
    hold('create:goggles', 1)
    ctl('use-item')
    wait_ticks(4)
    head = json.dumps(ctl('inventory'))
    worn = 'goggles' in head and '"armor"' in head and head.index('goggles') > head.index('"armor"')
    ctl('look-at-block', x + 5, Y, z + 4, 'north')
    time.sleep(1)
    shot = WORK / 'goggles.png'
    ctl('screenshot', str(shot))
    return [('using goggles puts them on the head', worn, head[:160]),
            ('overlay screenshot taken (look at it)', shot.exists(), str(shot))]


def check_turntable():
    """Mobs, armor stands, items and the player standing on a turning table turn with it."""
    x, z = 260, 0
    arena(x, z)
    cmd(f'setblock {x + 4} {Y - 1} {z + 4} create:creative_motor[facing=up]{{ScrollValue:32}}')
    cmd(f'setblock {x + 4} {Y} {z + 4} create:turntable')
    cmd(f'setblock {x + 6} {Y - 1} {z + 4} create:creative_motor[facing=up]{{ScrollValue:32}}')
    cmd(f'setblock {x + 6} {Y} {z + 4} create:turntable')
    cmd(f'summon minecraft:armor_stand {x + 4.5} {Y + 0.5} {z + 4.5} {{Rotation:[0f,0f]}}')
    cmd(f'summon minecraft:item {x + 6.5} {Y + 0.6} {z + 4.5} {{Item:{{id:"minecraft:stick",count:1}},PickupDelay:32767}}')
    wait_ticks(40)
    stand = cmd(f'data get entity @e[type=armor_stand,limit=1,sort=nearest,x={x + 4},y={Y},z={z + 4}] Rotation')
    item = cmd(f'data get entity @e[type=item,limit=1,sort=nearest,x={x + 6},y={Y},z={z + 4}] Rotation')
    # The player walks onto a third table and stands still on it.
    cmd(f'setblock {x + 4} {Y - 1} {z + 8} create:creative_motor[facing=up]{{ScrollValue:32}}')
    cmd(f'setblock {x + 4} {Y} {z + 8} create:turntable')
    ctl('tp', x + 4.5, Y + 0.5, z + 8.5)
    ctl('look', 0, 30)
    time.sleep(1)
    before = ctl('state').get('player', {}).get('yaw')
    time.sleep(2)
    after = ctl('state').get('player', {}).get('yaw')
    turned = before is not None and after is not None and abs(after - before) > 10
    return [('an armor stand on a turning turntable turns', '[0.0f, 0.0f]' not in stand and 'entity data' in stand, stand),
            ('an item on a turning turntable turns', '[0.0f, 0.0f]' not in item and 'entity data' in item, item),
            ('the player standing on it turns with it', turned, f'yaw {before} -> {after}')]


def check_gauge():
    """A comparator the player places reading a running speedometer powers (Create's dial signal)."""
    x, z = 280, 0
    arena(x, z)
    cmd(f'setblock {x + 4} {Y} {z + 4} create:creative_motor[facing=east]{{ScrollValue:64}}')
    cmd(f'setblock {x + 5} {Y} {z + 4} create:speedometer[facing=up,axis_along_first=true]')
    wait_ticks(10)
    # Standing on the gauge looking east: the comparator's input faces the player, the gauge.
    ctl('tp', x + 5.5, Y + 1, z + 4.5)
    time.sleep(1)
    hold('minecraft:comparator', 1)
    # Looking east (yaw -90) at the floor beyond: the comparator's input faces the gauge.
    ctl('look-at-block', x + 6, Y - 1, z + 4, 'up')
    ctl('mouse', 'right', 'click')
    wait_ticks(6)
    comparator = block(x + 6, Y, z + 4)
    signal = nbt(x + 6, Y, z + 4, 'OutputSignal')
    return [('a placed comparator reads the speedometer', 'powered=true' in comparator, f'{comparator} {signal}')]


def check_burner_flint():
    """Flint and steel lights an empty blaze burner (a lit burner), as Create's `useItemOn`."""
    x, z = 300, 0
    arena(x, z)
    cmd(f'setblock {x + 4} {Y} {z + 4} create:blaze_burner[blaze=none]')
    ctl('tp', x + 4.5, Y, z + 2.5)
    time.sleep(1)
    cmd('gamemode survival')
    hold('minecraft:flint_and_steel', 1)
    ctl('interact', x + 4, Y, z + 4, 'up')
    wait_ticks(4)
    state = block(x + 4, Y, z + 4)
    worn = cmd('data get entity @s SelectedItem')
    cmd('gamemode creative')
    return [('flint and steel lights the empty burner', 'lit_blaze_burner' in state, state),
            ('the flint and steel wears by one', '"minecraft:damage": 1' in worn, worn)]


def check_sandpaper_copper():
    """Sand paper used on copper scrapes a stage of oxidation off, then the wax."""
    x, z = 320, 0
    arena(x, z)
    cmd(f'setblock {x + 4} {Y} {z + 4} minecraft:oxidized_cut_copper')
    cmd(f'setblock {x + 6} {Y} {z + 4} minecraft:waxed_exposed_copper')
    ctl('tp', x + 5.5, Y, z + 2.5)
    time.sleep(1)
    cmd('gamemode survival')
    hold('create:sand_paper', 1)
    ctl('interact', x + 4, Y, z + 4, 'up')
    wait_ticks(4)
    ctl('interact', x + 6, Y, z + 4, 'up')
    wait_ticks(4)
    first, second = block(x + 4, Y, z + 4), block(x + 6, Y, z + 4)
    worn = cmd('data get entity @s SelectedItem')
    cmd('gamemode creative')
    return [('sand paper scrapes oxidized cut copper to weathered', 'weathered_cut_copper' in first, first),
            ('sand paper takes the wax off', second.startswith('minecraft:exposed_copper'), second),
            ('the paper wears by one a use', '"minecraft:damage": 2' in worn, worn)]


def check_lava_honey():
    """Lava a player pours beside honey hardens: flowing lava into limestone (chocolate: scoria)."""
    x, z = 340, 0
    arena(x, z)
    out = []
    for i, (fluid, stone) in enumerate([('create:honey', 'limestone'), ('create:chocolate', 'scoria')]):
        zz = z + 3 + 6 * i
        # A trench along x: the honey at its west end, lava poured two blocks east.
        cmd(f'fill {x + 1} {Y - 1} {zz - 1} {x + 8} {Y} {zz + 1} minecraft:glass')
        cmd(f'fill {x + 2} {Y} {zz} {x + 7} {Y} {zz} minecraft:air')
        cmd(f'setblock {x + 2} {Y} {zz} {fluid}')
        # Standing on the trench's wall, pouring lava down into it.
        ctl('tp', x + 6.5, Y + 1, zz + 1.5)
        time.sleep(1)
        hold('minecraft:lava_bucket', 1)
        ctl('look-at-block', x + 6, Y - 1, zz, 'up')
        ctl('mouse', 'right', 'click')
        wait_ticks(120)
        found = ctl('blocks', x + 2, Y, zz, x + 7, Y, zz)
        out.append((f'lava meeting {fluid} makes {stone}', f'create:{stone}' in json.dumps(found), json.dumps(found)[:200]))
    return out


def check_viewer():
    """Create's recipe viewer beside the inventory: the item list, a click on an item showing how it
    is made (a page with a back button), a right click on a machine showing what it does."""
    x, z = 360, 0
    arena(x, z)
    time.sleep(3)  # the index builds a category a tick after joining
    cmd('gamemode survival')  # the creative screen has no panel
    ctl('open-inventory')
    time.sleep(1.5)
    out = []

    def labels():
        return [w.get('label') or w.get('id') for w in ctl('ui').get('widgets', [])]

    def shot(name):
        path = WORK / f'viewer_{name}.png'
        ctl('screenshot', str(path))
        return path

    items = labels()
    out.append(('the panel lists Create items', 'Andesite Casing' in items, shot('items')))
    ctl('click', 'andesite-casing')
    time.sleep(1)
    page = labels()
    out.append(('a click on andesite casing shows its recipes (back button)', 'Back' in page, shot('casing')))
    ctl('click', 'back')
    time.sleep(1)
    # The millstone's page of the panel, then a right click on it.
    for _ in range(12):
        if 'Millstone' in labels():
            break
        ctl('click', 'next-page')
        time.sleep(0.3)
    ctl('click', 'millstone', 'right')
    time.sleep(1)
    uses = labels()
    out.append(('a right click on the millstone shows what it mills', 'Back' in uses, shot('millstone')))
    ctl('close')
    cmd('gamemode creative')
    return out


def check_carts():
    """Cart assemblers placed by clicking rails, a cart placed on a powered rail: the cart picks up
    the planks a player put on the first assembler, carries them and puts them down at the second."""
    x, z = 280, 0
    arena(x, z)
    r = z + 4

    def click_rail(bx):
        # A rail's outline is two pixels high: aim at its middle and right-click as a player does
        # (`interact` looks for a visible full face).
        ctl('look-at', bx + 0.5, Y + 0.06, r + 0.5)
        time.sleep(0.3)
        ctl('mouse', 'right', 'click')
        wait_ticks(4)
    cmd(f'fill {x + 2} {Y} {r} {x + 14} {Y} {r} minecraft:rail[shape=east_west]')
    cmd(f'setblock {x + 1} {Y} {r} minecraft:stone')
    cmd(f'setblock {x + 15} {Y} {r} minecraft:stone')
    cmd(f'setblock {x + 2} {Y - 1} {r} minecraft:redstone_block')
    cmd(f'setblock {x + 2} {Y} {r} minecraft:powered_rail[shape=east_west]')
    cmd(f'setblock {x + 3} {Y} {r} minecraft:powered_rail[shape=east_west]')
    ctl('tp', x + 3.5, Y, z + 2.8)
    time.sleep(1)
    hold('create:cart_assembler', 4)
    click_rail(x + 3)
    wait_ticks(4)
    first = block(x + 3, Y, r)
    hold('minecraft:redstone_block', 4)
    ctl('tp', x + 3.5, Y, z + 1.5)
    time.sleep(1)
    ctl('place', x + 3, Y, r - 1)
    hold('minecraft:oak_planks', 4)
    ctl('place', x + 3, Y + 1, r)
    wait_ticks(4)
    on_top = block(x + 3, Y + 1, r)
    ctl('tp', x + 12.5, Y, z + 2.8)
    time.sleep(1)
    hold('create:cart_assembler', 4)
    click_rail(x + 12)
    wait_ticks(4)
    second = block(x + 12, Y, r)
    ctl('tp', x + 2.5, Y, z + 2.8)
    time.sleep(1)
    hold('minecraft:minecart', 1)
    click_rail(x + 2)
    ctl('tp', x + 7.5, Y + 1, z - 1.5)
    ctl('look-at', x + 7.5, Y + 1, r)
    shots = []
    for i in range(3):
        wait_ticks(4)
        shot = WORK / f'cart_{i}.png'
        ctl('screenshot', str(shot))
        shots.append(str(shot))
    wait_ticks(120)
    left = block(x + 3, Y + 1, r)
    put = block(x + 12, Y + 1, r)
    return [('the assembler used on a powered rail becomes a powered-rail assembler', 'cart_assembler' in first and 'rail_type=powered_rail' in first, first),
            ('the assembler used on a plain rail becomes a regular one', 'cart_assembler' in second and 'rail_type=regular' in second, second),
            ('planks placed on the assembler', 'oak_planks' in on_top, on_top),
            ('the cart took the planks off the first assembler', 'air' in left, left),
            ('the cart put them down on the second assembler', 'oak_planks' in put, put),
            ('screenshots of the cart carrying them (look at them)', all(Path(p).exists() for p in shots), ' '.join(shots))]


def check_deployer_down():
    """A down-facing deployer given cobblestone by a click on its front places it on the floor
    (its fake player used to stand in that cell and block the placement)."""
    x, z = 300, 0
    arena(x, z)
    cmd(f'setblock {x + 4} {Y + 2} {z + 4} create:deployer[facing=down,axis_along_first=false]{{Mode:"USE"}}')
    cmd(f'setblock {x + 4} {Y + 2} {z + 5} create:creative_motor[facing=north]{{ScrollValue:64}}')
    ctl('tp', x + 4.5, Y, z + 2.6)
    time.sleep(1)
    hold('minecraft:cobblestone', 8)
    ctl('interact', x + 4, Y + 2, z + 4, 'down')
    wait_ticks(80)
    placed = block(x + 4, Y, z + 4)
    return [('the deployer places the cobblestone under it', 'cobblestone' in placed, placed)]


def bearing_state(x, y, z):
    data = nbt(x, y, z)
    running = 'Running: 1b' in data
    found = re.search(r'(?<![A-Za-z])Angle: ([-0-9.E]+)f', data)
    angle = found.group(1) if found else '?'
    return running, angle, data


def clean_shot(path):
    """A screenshot without the HUD and chat (F1)."""
    ctl('key', 'f1', 'tap')
    time.sleep(0.5)
    ctl('screenshot', str(path))
    ctl('key', 'f1', 'tap')


def click_bearing(x, z):
    """An empty-hand click on the bearing's north face, off its value box (the face's corner)."""
    ctl('tp', x + 4.5, Y + 1, z + 2.5)
    ctl('look-at', x + 4.12, Y + 1.12, z + 4.0)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')


def check_bearing():
    """A mechanical bearing the player places on a running motor, with a block on it: Create starts it
    with an empty-hand click (speed alone doesn't change), stops it the same way with the block put
    back square, restarts, follows a speed change, stops when its source goes, and comes back
    assembled after a world reload."""
    x, z = 320, 0
    arena(x, z)
    cmd(f'setblock {x + 4} {Y} {z + 4} create:creative_motor[facing=up]')
    # Up on a block beside it, as a player builds.
    cmd(f'setblock {x + 4} {Y} {z + 2} minecraft:stone')
    ctl('tp', x + 4.5, Y + 1, z + 2.5)
    time.sleep(1)
    motor = block(x + 4, Y, z + 4)
    hold('create:mechanical_bearing', 4)
    ctl('look-at-block', x + 4, Y, z + 4, 'up')
    ctl('mouse', 'right', 'click')
    wait_ticks(4)
    bearing = block(x + 4, Y + 1, z + 4)
    hold('minecraft:stone', 4)
    ctl('look-at-block', x + 4, Y + 1, z + 4, 'up')
    ctl('mouse', 'right', 'click')
    wait_ticks(10)
    out = [('a bearing the player places on a motor faces up and a block goes on top',
            'facing=up' in bearing and block(x + 4, Y + 2, z + 4) == 'minecraft:stone',
            f'{motor} {bearing} {block(x + 4, Y + 2, z + 4)}')]
    running, _, _ = bearing_state(x + 4, Y + 1, z + 4)
    out.append(('placing a block on a turning bearing does not start it (Create too)', not running, running))
    # An empty-hand click starts it.
    to_hand_empty()
    click_bearing(x, z)
    wait_ticks(10)
    running, a1, data = bearing_state(x + 4, Y + 1, z + 4)
    wait_ticks(10)
    _, a2, _ = bearing_state(x + 4, Y + 1, z + 4)
    out.append(('an empty-hand click assembles it and it turns', running and a1 != a2
                and 'air' in block(x + 4, Y + 2, z + 4), f'{a1} -> {a2}'))
    shot = WORK / 'bearing_running.png'
    ctl('tp', x + 4.5, Y + 1, z + 2.5)
    ctl('look-at', x + 4.5, Y + 2.5, z + 4.5)
    time.sleep(1)
    clean_shot(shot)
    # The same click stops it: the stone back above it, square.
    click_bearing(x, z)
    wait_ticks(6)
    running, _, _ = bearing_state(x + 4, Y + 1, z + 4)
    out.append(('a second click stops it and puts the block back', not running
                and block(x + 4, Y + 2, z + 4) == 'minecraft:stone', block(x + 4, Y + 2, z + 4)))
    shot2 = WORK / 'bearing_stopped.png'
    ctl('look-at', x + 4.5, Y + 2.5, z + 4.5)
    time.sleep(1)
    clean_shot(shot2)
    # Restart, then a faster motor (the value board's packet path: hold use on its box).
    click_bearing(x, z)
    wait_ticks(6)
    _, b1, _ = bearing_state(x + 4, Y + 1, z + 4)
    wait_ticks(10)
    _, b2, _ = bearing_state(x + 4, Y + 1, z + 4)
    out.append(('a third click restarts it', bearing_state(x + 4, Y + 1, z + 4)[0] and b1 != b2, f'{b1} -> {b2}'))
    # The world saved and opened again while it runs.
    cmd('save-all flush')
    wait_ticks(10)
    ctl('quit', check=False)
    time.sleep(5)
    relaunch()
    ctl('tp', x + 4.5, Y + 1, z + 2.5)
    time.sleep(2)
    wait_ticks(20)
    running, c1, data = bearing_state(x + 4, Y + 1, z + 4)
    wait_ticks(10)
    _, c2, _ = bearing_state(x + 4, Y + 1, z + 4)
    out.append(('after a reload it still runs and turns', running and c1 != c2, f'{c1} -> {c2}'))
    ctl('look-at', x + 4.5, Y + 2.5, z + 4.5)
    time.sleep(1)
    shot3 = WORK / 'bearing_reloaded.png'
    clean_shot(shot3)
    # Its source broken: speed 0, the block put back square.
    cmd(f'setblock {x + 4} {Y} {z + 4} minecraft:air')
    wait_ticks(10)
    running, _, _ = bearing_state(x + 4, Y + 1, z + 4)
    out.append(('without its motor it stops and puts the block back', not running
                and block(x + 4, Y + 2, z + 4) == 'minecraft:stone', block(x + 4, Y + 2, z + 4)))
    time.sleep(1)
    shot4 = WORK / 'bearing_unpowered.png'
    clean_shot(shot4)
    # Running again (a new motor), then the player breaks the bearing: the stone is put back,
    # not left hanging where the bearing stopped.
    # (A new source is a speed change: it assembles by itself.)
    cmd(f'setblock {x + 4} {Y} {z + 4} create:creative_motor[facing=up]')
    wait_ticks(10)
    running, _, _ = bearing_state(x + 4, Y + 1, z + 4)
    to_hand_empty()
    ctl('look-at', x + 4.88, Y + 1.15, z + 4.0)
    ctl('mouse', 'left', 'down')
    time.sleep(1.5)
    ctl('mouse', 'left', 'up')
    wait_ticks(10)
    out.append(('breaking it while it runs puts the stone back', running and 'air' in block(x + 4, Y + 1, z + 4)
                and block(x + 4, Y + 2, z + 4) == 'minecraft:stone', f'{running} {block(x + 4, Y + 2, z + 4)}'))
    ctl('look-at', x + 4.5, Y + 2.5, z + 4.5)
    time.sleep(1)
    shot5 = WORK / 'bearing_broken.png'
    clean_shot(shot5)
    out.append(('screenshots (look at them)', shot.exists(), f'{shot} {shot2} {shot3} {shot4} {shot5}'))
    return out


def check_bearing_crank():
    """A sideways bearing turned by a hand crank the player holds: it assembles when the crank turns
    and puts its block back square when the crank stops; turning the crank again restarts it."""
    x, z = 340, 0
    arena(x, z)
    cmd(f'setblock {x + 4} {Y} {z + 4} create:mechanical_bearing[facing=east]')
    cmd(f'setblock {x + 5} {Y} {z + 4} minecraft:oak_planks')
    ctl('tp', x + 2.5, Y, z + 1.5)
    time.sleep(1)
    hold('create:hand_crank', 2)
    ctl('look-at-block', x + 4, Y, z + 4, 'west')
    ctl('mouse', 'right', 'click')
    wait_ticks(4)
    crank_state = block(x + 3, Y, z + 4)
    out = [('a crank placed on the bearing\'s back', 'hand_crank' in crank_state, crank_state)]
    for round_ in (1, 2):
        to_hand_empty()
        ctl('look-at-block', x + 3, Y, z + 4)
        ctl('mouse', 'right', 'down')
        time.sleep(1.2)
        running, angle, _ = bearing_state(x + 4, Y, z + 4)
        shot = WORK / f'bearing_crank_{round_}.png'
        clean_shot(shot)
        ctl('mouse', 'right', 'up')
        out.append((f'turning the crank runs it (round {round_})', running and angle not in ('0.0', '?'), angle))
        wait_ticks(40)
        running, angle, _ = bearing_state(x + 4, Y, z + 4)
        planks = block(x + 5, Y, z + 4)
        out.append((f'the crank let go, it stops with the planks square (round {round_})',
                    not running and 'oak_planks' in planks, f'{planks} angle {angle}'))
    return out


def turning(x, y, z, ticks=10):
    """The bearing at x y z runs and its angle moves over `ticks`: (ok, detail)."""
    running, a1, _ = bearing_state(x, y, z)
    wait_ticks(ticks)
    running2, a2, _ = bearing_state(x, y, z)
    return running and running2 and a1 != a2, f'{a1} -> {a2}'


def click_side(x, y, z):
    """An empty-hand click on the north face of the block at x y z, off its value box, from two blocks
    north (the way a player clicks a bearing's side)."""
    to_hand_empty()
    cmd(f'tp @s {x + 0.5} {y} {z - 1.5} 0 0')
    time.sleep(0.5)
    ctl('look-at', x + 0.12, y + 0.12, z)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')


def mine(x, y, z, seconds=2.0):
    """Holds attack on the north face of the block at x y z until it breaks (at most `seconds`), and
    lets go then, before the block behind it goes too."""
    cmd(f'tp @s {x + 0.5} {y} {z - 1.5} 0 0')
    time.sleep(0.5)
    ctl('look-at', x + 0.5, y + 0.3, z)
    time.sleep(0.3)
    ctl('mouse', 'left', 'down')
    end = time.time() + seconds
    while time.time() < end and 'air' not in block(x, y, z):
        time.sleep(0.05)
    ctl('mouse', 'left', 'up')


def user_sequence(x, z, out, tag, survival=False):
    """The player's own sequence on a bearing standing at (x, Y, z) facing up with dirt on top and a
    motor under it: it runs once powered (or after one click), a click stops it with the dirt back
    square, a click starts it again, and breaking it (a pickaxe in survival) puts the dirt back with
    nothing left hanging; placed again on the same spot it runs, and one click stops it."""
    wait_ticks(10)
    running, _, _ = bearing_state(x, Y, z)
    clicks = 0
    if not running:
        click_side(x, Y, z)
        clicks = 1
        wait_ticks(6)
    ok, angles = turning(x, Y, z)
    out.append((f'{tag}: powered, it runs after {clicks} click(s) and turns', ok and 'air' in block(x, Y + 1, z),
                f'{angles} above: {block(x, Y + 1, z)}'))
    click_side(x, Y, z)
    wait_ticks(6)
    running, angle, _ = bearing_state(x, Y, z)
    out.append((f'{tag}: one click stops it, the dirt back square', not running and block(x, Y + 1, z) == 'minecraft:dirt'
                and angle in ('0.0', '?'), f'{running} {angle} {block(x, Y + 1, z)}'))
    click_side(x, Y, z)
    wait_ticks(6)
    ok, angles = turning(x, Y, z)
    out.append((f'{tag}: one more click starts it again', ok, angles))
    if survival:
        cmd('gamemode survival')
        hold('minecraft:diamond_pickaxe', 1)
        mine(x, Y, z, 3.0)
        cmd('gamemode creative')
    else:
        to_hand_empty()
        mine(x, Y, z, 0.6)
    wait_ticks(10)
    out.append((f'{tag}: broken while it runs, the dirt is put back', 'air' in block(x, Y, z)
                and block(x, Y + 1, z) == 'minecraft:dirt', f'{block(x, Y, z)} {block(x, Y + 1, z)}'))
    # Placed again on the motor, under the dirt: a new speed, so it starts by itself (Create).
    hold('create:mechanical_bearing', 4)
    # Close enough to look down at it: a bearing faces away from where the player looks.
    cmd(f'tp @s {x + 0.5} {Y} {z - 0.7} 0 0')
    time.sleep(0.5)
    ctl('look-at', x + 0.5, Y, z + 0.5)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(10)
    running, _, _ = bearing_state(x, Y, z)
    if not running:
        click_side(x, Y, z)
        wait_ticks(6)
    ok, angles = turning(x, Y, z)
    out.append((f'{tag}: placed again on the same spot it runs', ok and 'facing=up' in block(x, Y, z), angles))
    click_side(x, Y, z)
    wait_ticks(6)
    running, _, _ = bearing_state(x, Y, z)
    out.append((f'{tag}: and one click stops it', not running and block(x, Y + 1, z) == 'minecraft:dirt',
                block(x, Y + 1, z)))


def check_bearing_user():
    """The player's report, step by step: a bearing placed on the floor, dirt put on it, then powered
    (a motor under it), started, stopped and restarted by clicks, broken while it runs (by hand in
    creative, by pickaxe in survival) and placed again; two bearings side by side where breaking one
    must leave the other running; and a bearing whose saved data names a structure that isn't there
    (a world saved by an older version)."""
    x, z = 400, 0
    arena(x, z)
    out = []
    for i, survival in enumerate((False, True)):
        bx = x + 3 + 5 * i
        cmd(f'tp @s {bx + 0.5} {Y} {z + 3.3} 0 0')
        time.sleep(0.5)
        hold('create:mechanical_bearing', 4)
        ctl('look-at', bx + 0.5, Y, z + 4.5)
        time.sleep(0.3)
        ctl('mouse', 'right', 'click')
        wait_ticks(4)
        hold('minecraft:dirt', 4)
        ctl('look-at', bx + 0.5, Y + 1, z + 4.5)
        time.sleep(0.3)
        ctl('mouse', 'right', 'click')
        wait_ticks(4)
        placed = block(bx, Y, z + 4), block(bx, Y + 1, z + 4)
        # Powered: the floor under it becomes a running motor.
        cmd(f'setblock {bx} {Y - 1} {z + 4} create:creative_motor[facing=up]')
        out.append((f'{"survival" if survival else "creative"}: bearing and dirt placed by the player',
                    'facing=up' in placed[0] and placed[1] == 'minecraft:dirt', f'{placed}'))
        user_sequence(bx, z + 4, out, 'survival' if survival else 'creative', survival)
    # Two bearings side by side, both running: breaking one leaves the other's blocks turning.
    for bx in (x + 3, x + 4):
        cmd(f'setblock {bx} {Y} {z + 10} create:mechanical_bearing[facing=up]')
        cmd(f'setblock {bx} {Y + 1} {z + 10} minecraft:dirt')
        cmd(f'setblock {bx} {Y - 1} {z + 10} create:creative_motor[facing=up]')
    wait_ticks(10)
    both = bearing_state(x + 3, Y, z + 10)[0] and bearing_state(x + 4, Y, z + 10)[0]
    to_hand_empty()
    mine(x + 3, Y, z + 10, 0.6)
    wait_ticks(25)
    ok, angles = turning(x + 4, Y, z + 10)
    out.append(('side by side: breaking one leaves the other turning', both and ok
                and 'air' in block(x + 4, Y + 1, z + 10) and block(x + 3, Y + 1, z + 10) == 'minecraft:dirt',
                f'{both} {angles} {block(x + 3, Y + 1, z + 10)} {block(x + 4, Y + 1, z + 10)}'))
    click_side(x + 4, Y, z + 10)
    wait_ticks(6)
    out.append(('side by side: one click stops the other', not bearing_state(x + 4, Y, z + 10)[0]
                and block(x + 4, Y + 1, z + 10) == 'minecraft:dirt', block(x + 4, Y + 1, z + 10)))
    # Saved data naming a structure that isn't there: it doesn't pretend to run.
    cmd(f'setblock {x + 10} {Y - 1} {z + 10} create:creative_motor[facing=up]')
    cmd(f'setblock {x + 10} {Y + 1} {z + 10} minecraft:dirt')
    cmd(f'setblock {x + 10} {Y} {z + 10} create:mechanical_bearing[facing=up]'
        '{Running:1b,HorizonStructure:424242L,Angle:33.0f}')
    wait_ticks(10)
    ok, angles = turning(x + 10, Y, z + 10)
    out.append(('stale saved data: it assembles its own blocks and turns', ok and 'air' in block(x + 10, Y + 1, z + 10),
                f'{angles} {block(x + 10, Y + 1, z + 10)}'))
    click_side(x + 10, Y, z + 10)
    wait_ticks(6)
    out.append(('stale saved data: one click stops it', not bearing_state(x + 10, Y, z + 10)[0]
                and block(x + 10, Y + 1, z + 10) == 'minecraft:dirt', block(x + 10, Y + 1, z + 10)))
    return out


OLD_HMOD = [None]


def swap_mod(hmod):
    shutil.copy2(hmod, WORK / 'game' / 'horizon-mods' / 'create.hmod')


def check_bearing_upgrade():
    """A world played with an older Create port (`--old-hmod`): bearings running when it was saved,
    one broken while it ran (that version left its blocks hanging), two side by side. Opened with
    this version: the hanging blocks are put back, the running bearings still turn and stop with one
    click, and the player's own sequence works on them."""
    if not OLD_HMOD[0]:
        return [('needs --old-hmod (a create.hmod built before the bearing fixes)', False, '')]
    x, z = 440, 0
    new = WORK / 'create-new.hmod'
    shutil.copy2(WORK / 'game' / 'horizon-mods' / 'create.hmod', new)
    ctl('quit', check=False)
    time.sleep(5)
    swap_mod(OLD_HMOD[0])
    relaunch()
    arena(x, z)
    # A: running, kept. B: running, then broken (the old version leaves its dirt hanging). C, D: side by side.
    scenes = {'A': (x + 3, z + 4), 'B': (x + 8, z + 4), 'C': (x + 3, z + 10), 'D': (x + 4, z + 10)}
    for bx, bz in scenes.values():
        cmd(f'setblock {bx} {Y} {bz} create:mechanical_bearing[facing=up]')
        cmd(f'setblock {bx} {Y + 1} {bz} minecraft:dirt')
        cmd(f'setblock {bx} {Y - 1} {bz} create:creative_motor[facing=up]')
    wait_ticks(20)
    old = {k: bearing_state(bx, Y, bz)[0] for k, (bx, bz) in scenes.items()}
    bx, bz = scenes['B']
    cmd(f'setblock {bx} {Y} {bz} minecraft:air')
    wait_ticks(10)
    hanging = block(bx, Y + 1, bz)
    out = [('old version: all four ran, the broken one left its dirt out of the world',
            all(old.values()) and 'air' in hanging, f'{old} {hanging}')]
    cmd('save-all flush')
    wait_ticks(10)
    ctl('quit', check=False)
    time.sleep(5)
    swap_mod(new)
    relaunch()
    ctl('tp', x + 4.5, Y, z + 1.5)
    time.sleep(2)
    wait_ticks(60)
    bx, bz = scenes['B']
    out.append(('upgraded: the blocks the broken bearing left hanging are put back',
                block(bx, Y + 1, bz) == 'minecraft:dirt', block(bx, Y + 1, bz)))
    for k in 'ACD':
        bx, bz = scenes[k]
        ok, angles = turning(bx, Y, bz)
        out.append((f'upgraded: bearing {k} still runs and turns', ok and 'air' in block(bx, Y + 1, bz), angles))
    # Breaking C leaves D turning.
    bx, bz = scenes['C']
    to_hand_empty()
    mine(bx, Y, bz, 0.6)
    wait_ticks(25)
    dx, dz = scenes['D']
    ok, angles = turning(dx, Y, dz)
    out.append(('upgraded: breaking one of two side by side leaves the other turning',
                ok and block(bx, Y + 1, bz) == 'minecraft:dirt', f'{angles} {block(bx, Y + 1, bz)}'))
    ax, az = scenes['A']
    user_sequence(ax, az, out, 'upgraded A')
    return out


def check_speed_controller():
    """A rotation speed controller the player places under a large cogwheel (placed with the helper)
    turns that cogwheel at its set speed, and the value board changes it."""
    x, z = 360, 0
    arena(x, z)
    cmd(f'setblock {x + 2} {Y} {z + 4} create:creative_motor[facing=east]{{ScrollValue:16}}')
    ctl('tp', x + 4.5, Y, z + 1.5)
    time.sleep(1)
    hold('create:shaft', 8)
    ctl('look-at-block', x + 3, Y - 1, z + 4, 'up')
    ctl('mouse', 'right', 'click')
    wait_ticks(4)
    hold('create:rotation_speed_controller', 2)
    ctl('look-at-block', x + 4, Y - 1, z + 4, 'up')
    ctl('mouse', 'right', 'click')
    wait_ticks(4)
    controller = block(x + 4, Y, z + 4)
    hold('create:large_cogwheel', 2)
    ctl('look-at-block', x + 4, Y, z + 4, 'up')
    ctl('mouse', 'right', 'click')
    wait_ticks(10)
    cog = block(x + 4, Y + 1, z + 4)
    out = [('a controller on the shaft line and a large cogwheel used on it goes on top, across',
            'axis=x' in controller and 'large_cogwheel[axis=z]' in cog, f'{controller} {cog}')]
    speed = nbt(x + 4, Y + 1, z + 4, 'Speed')
    out.append(('the cogwheel turns at the set speed (16)', '16.0f' in speed, speed))
    # A shaft out of the cogwheel's side reads the same speed.
    # Hold use on the controller's value box (south side) and pick 64 on the board.
    to_hand_empty()
    ctl('tp', x + 4.5, Y, z + 2.5)
    time.sleep(0.5)
    ctl('look-at', x + 4.5, Y + 11 / 16, z + 4 + 0.5 / 16 - 0.001)
    time.sleep(0.5)
    shot = WORK / 'speed_controller_hover.png'
    ctl('screenshot', str(shot))
    ctl('mouse', 'right', 'down')
    ctl('wait-for', 'screen', 'create', check=False)
    time.sleep(1)
    shot2 = WORK / 'speed_controller_board.png'
    ctl('screenshot', str(shot2))
    # The board opens with 16 under the mouse (the window's centre); 64 lies 54 GUI pixels right
    # (one pixel a value, a milestone gap every 32). Letting go there confirms it.
    ctl('click-at', 213.3 + 54, 120, 'right', check=False)
    ctl('mouse', 'right', 'up', check=False)
    wait_ticks(10)
    value = nbt(x + 4, Y, z + 4, 'ScrollValue')
    speed2 = nbt(x + 4, Y + 1, z + 4, 'Speed')
    out.append(('the board sets its speed and the cogwheel follows', value.strip() != '' and 'ScrollValue' not in value
                and value.split(':')[-1].strip() in speed2, f'{value} {speed2}'))
    out.append(('hover and board screenshots (look at them)', shot.exists(), f'{shot} {shot2}'))
    return out


def check_placement_helpers():
    """Create's placement helpers: a shaft used on a shaft extends the line, a cogwheel on a
    cogwheel goes beside it, a large cogwheel on a cogwheel diagonally."""
    x, z = 380, 0
    arena(x, z)
    cmd(f'setblock {x + 4} {Y} {z + 4} create:shaft[axis=x]')
    cmd(f'setblock {x + 5} {Y} {z + 4} create:shaft[axis=x]')
    ctl('tp', x + 4.5, Y, z + 1.5)
    time.sleep(1)
    hold('create:shaft', 8)
    # Aim at the east half of the east shaft's top.
    ctl('look-at', x + 5.8, Y + 11 / 16, z + 4.5)
    time.sleep(0.5)
    shot = WORK / 'helper_shaft.png'
    ctl('screenshot', str(shot))
    ctl('mouse', 'right', 'click')
    wait_ticks(4)
    out = [('a shaft used on a shaft goes at the line\'s end', 'shaft[axis=x]' in block(x + 6, Y, z + 4)
            and 'air' in block(x + 5, Y + 1, z + 4), f'{block(x + 6, Y, z + 4)} above: {block(x + 5, Y + 1, z + 4)}')]
    cmd(f'setblock {x + 4} {Y} {z + 8} create:cogwheel[axis=y]')
    ctl('tp', x + 4.5, Y, z + 6.0)
    time.sleep(0.5)
    hold('create:cogwheel', 8)
    # The cogwheel's top near its west edge, off the shaft.
    ctl('look-at', x + 4.2, Y + 0.6, z + 8.5)
    time.sleep(0.5)
    shot2 = WORK / 'helper_cog.png'
    ctl('screenshot', str(shot2))
    ctl('mouse', 'right', 'click')
    wait_ticks(4)
    out.append(('a cogwheel on a cogwheel goes beside it on its axis', 'cogwheel[axis=y]' in block(x + 3, Y, z + 8),
                block(x + 3, Y, z + 8)))
    hold('create:large_cogwheel', 8)
    ctl('look-at', x + 4.25, Y + 0.6, z + 8.75)
    time.sleep(0.5)
    ctl('mouse', 'right', 'click')
    wait_ticks(4)
    placed = [p for p in ((x + 5, z + 9), (x + 5, z + 7), (x + 3, z + 9), (x + 3, z + 7))
              if 'large_cogwheel' in block(p[0], Y, p[1])]
    out.append(('a large cogwheel on a cogwheel goes diagonally beside it', len(placed) == 1, placed))
    out.append(('preview screenshots (look at them)', shot.exists(), f'{shot} {shot2}'))
    return out


def check_value_hover():
    """Looking at a value box shows Create's hover tip under the crosshair (label in gold, then what a
    click does), the box outlined and its value; a filter slot says "Click with item to set"."""
    x, z = 400, 0
    arena(x, z)
    cmd(f'setblock {x + 4} {Y} {z + 4} create:creative_motor[facing=east]{{ScrollValue:48}}')
    cmd(f'setblock {x + 7} {Y} {z + 4} create:smart_chute')
    ctl('tp', x + 4.5, Y, z + 1.5)
    time.sleep(1)
    to_hand_empty()
    # The motor's north box: its centre, set back a sixteenth from the face behind its shaft.
    ctl('look-at', x + 4.5 - 1 / 16, Y + 0.5, z + 4.0 + 3.5 / 16)
    time.sleep(1)
    motor = WORK / 'hover_motor.png'
    ctl('screenshot', str(motor))
    ctl('tp', x + 7.5, Y, z + 1.5)
    time.sleep(0.5)
    ctl('look-at', x + 7.5, Y + 11 / 16, z + 4.0)
    time.sleep(1)
    chute = WORK / 'hover_chute.png'
    ctl('screenshot', str(chute))
    return [('hover screenshots (look at them: tip, outline, value)', motor.exists() and chute.exists(),
             f'{motor} {chute}')]


def relaunch():
    """Open the same world again in a new game (after `quit`)."""
    game = WORK / 'game'
    env = dict(os.environ, DISPLAY=DISPLAY, HORIZON_NO_AUDIO='1', HORIZON_LAUNCHER_NO_SELF_UPDATE='1')
    for key in ('HORIZON_HOME', 'HORIZON_LAUNCHER_HOME', 'XDG_DATA_HOME', 'XDG_CONFIG_HOME'):
        env[key] = str(WORK / 'home' / key)
    subprocess.run([str(TARGET / 'horizon-ctl'), '--socket', str(SOCKET), 'launch', '--world', 'ingame',
                    '--offscreen', '--wait', '--game', str(TARGET / 'horizon-client'), '--resources', str(RESOURCES[0]),
                    '--game-dir', str(game)], env=env, cwd=game, check=True, stdout=subprocess.DEVNULL, timeout=600)


# --- the survival walk: raw materials to precision mechanisms by crafting tables and machines -----------

DATA = ROOT / 'fork-mods' / 'create' / 'data'
RESOURCES = [DEFAULT_RESOURCES]


def content():
    sys.path.insert(0, str(ROOT / 'fork-mods' / 'create' / 'tools'))
    import datacheck  # noqa: E402
    return datacheck.Content(DATA, RESOURCES[0])


def inv_slots():
    """Every inventory slot holding something: {slot, item, count}."""
    found = []

    def walk(v):
        if isinstance(v, dict):
            if 'slot' in v and v.get('item'):
                found.append(v)
            else:
                for x in v.values():
                    walk(x)
        elif isinstance(v, list):
            for x in v:
                walk(x)

    walk(ctl('inventory'))
    return [s for s in found if isinstance(s['slot'], int) and 0 <= s['slot'] <= 35]


def matches(ingredient, item, tags):
    """A 26.3 ingredient (`"id"`, `"#tag"`, a list of them) or Create's (`{"item"}`, `{"tag"}`)."""
    if isinstance(ingredient, list):
        return any(matches(i, item, tags) for i in ingredient)
    if isinstance(ingredient, dict):
        ingredient = ingredient.get('item') or '#' + ingredient.get('tag', '')
    if ingredient.startswith('#'):
        return item in (tags.tag_members('item', ingredient[1:]) or ())
    return item == ingredient


def craft(table, rel, times=1, tags=None):
    """Craft `rel` (a recipe under data/create/recipe, or minecraft:<name> from the game's) `times` times at the
    crafting table at `table`, by clicks: each ingredient picked up and right-clicked into its cells."""
    if rel.startswith('minecraft:'):
        r = json.loads((RESOURCES[0] / 'data/minecraft/recipe' / f'{rel[10:]}.json').read_text())
    else:
        r = json.loads((DATA / 'create' / 'recipe' / f'{rel}.json').read_text())
    if r['type'].endswith('crafting_shaped'):
        cells = {row * 3 + col: r['key'][c] for row, line in enumerate(r['pattern'])
                 for col, c in enumerate(line) if c != ' '}
    else:
        cells = dict(enumerate(r['ingredients']))
    result = r['result']['id']
    before = count_of(result)
    cmd(f'tp @s {table[0] + 0.5} {table[1]} {table[2] - 1.5}')
    time.sleep(0.3)
    ctl('interact', *table)
    ctl('wait-for', 'screen', 'inventory', '--timeout', 10, check=False)
    time.sleep(0.3)
    plan = {}
    for cell, ingredient in cells.items():
        have = [s for s in inv_slots() if matches(ingredient, s['item'], tags)]
        if not have:
            ctl('close')
            raise RuntimeError(f'{rel}: nothing in the inventory for {ingredient}')
        plan.setdefault(max(have, key=lambda s: s['count'])['slot'], []).append(cell)
    for slot, targets in plan.items():
        ctl('click-slot', slot)
        for cell in targets:
            for _ in range(times):
                ctl('click-slot', 100 + cell, 'right')
        ctl('click-slot', slot)
    time.sleep(0.3)
    for _ in range(times):
        ctl('click-slot', 200, 'shift')
        time.sleep(0.2)
    ctl('close')
    time.sleep(0.5)
    made = count_of(result) - before
    return made


def free_hotbar_slot():
    """An empty hotbar slot (0-8), the last one emptied into the main inventory when none is."""
    used = {s['slot'] for s in inv_slots() if s['slot'] <= 8}
    free = [i for i in range(9) if i not in used]
    if free:
        return free[-1]
    ctl('open-inventory')
    time.sleep(0.3)
    ctl('click-slot', 8, 'shift')
    ctl('close')
    time.sleep(0.3)
    return 8


def to_hand(item, n=None):
    """Select the stack of `item` (moved into the hotbar's first slot when it isn't in the hotbar), or `n`
    of them split off into an empty hotbar slot."""
    have = [s for s in inv_slots() if s['item'] == item]
    if not have:
        raise RuntimeError(f'no {item} to hold')
    slot = max(have, key=lambda s: s['count'])['slot']
    if n is not None and n < max(s['count'] for s in have):
        free = free_hotbar_slot()
        ctl('open-inventory')
        time.sleep(0.3)
        ctl('click-slot', slot)
        for _ in range(n):
            ctl('click-slot', free, 'right')
        ctl('click-slot', slot)
        ctl('close')
        ctl('select', free + 1)
        time.sleep(0.5)
        return
    if slot > 8:
        ctl('open-inventory')
        time.sleep(0.3)
        ctl('click-slot', slot)
        ctl('click-slot', 0)
        ctl('click-slot', slot)
        ctl('close')
        slot = 0
    ctl('select', slot + 1)
    time.sleep(0.5)


def crank(pos, seconds):
    """Hold use on a hand crank (32 rpm while held)."""
    to_hand_empty()
    ctl('look-at-block', *pos)
    ctl('mouse', 'right', 'down')
    time.sleep(seconds)
    ctl('mouse', 'right', 'up')


def to_hand_empty():
    """Select an empty hotbar slot."""
    ctl('select', free_hotbar_slot() + 1)
    time.sleep(0.3)


def take_back(pos, face='up'):
    to_hand_empty()
    ctl('interact', *pos, *([face] if face else []))
    wait_ticks(4)


def press_all(depot, crank_pos, item, result, n):
    """Put `n` of `item` on the depot (the whole stack held) and crank the press over it until `n` `result`
    lie there, then take them."""
    to_hand(item, n)
    ctl('interact', *depot, 'up')
    wait_ticks(4)
    for _ in range(40):
        crank(crank_pos, 3)
        held = nbt(*depot, 'Items')
        if item.split(':')[1] not in held.replace(result.split(':')[1], ''):
            break
    take_back(depot)
    return count_of(result)


def check_survival():
    out = []
    try:
        survival_walk(out)
    except Exception as e:  # noqa: BLE001 - keep what passed before the failure
        out.append(('the walk went on', False, f'error: {e}'))
    cmd('gamemode creative')
    return out


def survival_walk(out):
    """A fresh survival player given raw materials only gets, by crafting tables and machines it places and
    works itself: andesite alloy, shafts, cogwheels, an andesite casing, a water wheel, a press, a mixer, a
    basin, a fluid tank, an item vault, brass, electron tubes and a precision mechanism."""
    x, z = 300, 0
    arena(x, z)
    tags = content()
    cmd('clear @s')
    cmd('gamemode survival')
    cmd('effect give @s minecraft:saturation infinite 0 true')
    for item, n in [('oak_log', 48), ('andesite', 48), ('iron_ingot', 64), ('copper_ingot', 16), ('gold_ingot', 8),
                    ('create:zinc_ingot', 8), ('quartz', 2), ('redstone', 16), ('sand', 2), ('sugar_cane', 6),
                    ('netherrack', 1), ('iron_ingot', 16)]:
        cmd(f'give @s {item if ":" in item else "minecraft:" + item} {n}')
    wait_ticks(10)

    def got(what, item, made):
        out.append((what, made > 0, f'{item}: {made}'))
        if made <= 0:
            raise RuntimeError(f'could not make {item}; stopping the walk')

    # A crafting table, crafted and placed by the player.
    cmd('tp @s ' + ' '.join(map(str, (x + 2.5, Y, z + 1.5))))
    time.sleep(0.5)
    ctl('open-inventory')
    time.sleep(0.3)
    log = next(s['slot'] for s in inv_slots() if s['item'] == 'minecraft:oak_log')
    ctl('click-slot', log)
    for _ in range(16):
        ctl('click-slot', 100, 'right')
    ctl('click-slot', log)
    ctl('click-slot', 200, 'shift')
    planks_slot = next(s['slot'] for s in inv_slots() if s['item'] == 'minecraft:oak_planks')
    ctl('click-slot', planks_slot)
    for cell in (100, 101, 102, 103):
        ctl('click-slot', cell, 'right')
    ctl('click-slot', planks_slot)
    ctl('click-slot', 200, 'shift')
    ctl('close')
    time.sleep(0.5)
    to_hand('minecraft:crafting_table')
    table = (x + 2, Y, z + 3)
    ctl('place', *table)
    wait_ticks(4)
    if 'crafting_table' not in block(*table):
        raise RuntimeError(f'crafting table not placed: {block(*table)}')

    craft(table, 'minecraft:iron_nugget', 6, tags)
    got('andesite alloy (andesite and iron nuggets, crafting table)', 'create:andesite_alloy',
        craft(table, 'crafting/materials/andesite_alloy', 24, tags))
    got('shafts', 'create:shaft', craft(table, 'crafting/kinetics/shaft', 2, tags))
    got('cogwheels', 'create:cogwheel', craft(table, 'crafting/kinetics/cogwheel', 12, tags))
    got('large cogwheels', 'create:large_cogwheel', craft(table, 'crafting/kinetics/large_cogwheel_from_little', 5, tags))
    craft(table, 'minecraft:stick', 1, tags)
    craft(table, 'minecraft:iron_axe', 1, tags)

    # Andesite casings: a log placed, stripped with the axe, alloy applied, broken and picked up.
    cmd('tp @s ' + ' '.join(map(str, (x + 4.5, Y, z + 4.5))))
    time.sleep(0.5)
    for i in range(6):
        spot = (x + 2 + i, Y, z + 6)
        cmd('tp @s ' + ' '.join(map(str, (x + 4.5, Y, z + 3.5))))
        time.sleep(0.3)
        to_hand('minecraft:oak_log')
        ctl('place', *spot)
        wait_ticks(2)
        to_hand('minecraft:iron_axe')
        ctl('interact', *spot, 'up')
        wait_ticks(2)
        to_hand('create:andesite_alloy')
        ctl('interact', *spot, 'up')
        wait_ticks(2)
        ctl('break', *spot)
        wait_ticks(10)
        ctl('collect', 6, check=False)
    got('andesite casings (alloy on stripped logs, broken)', 'create:andesite_casing', count_of('create:andesite_casing'))
    got('a water wheel', 'create:water_wheel', craft(table, 'crafting/kinetics/water_wheel', 1, tags))
    craft(table, 'minecraft:iron_block', 1, tags)
    got('a mechanical press', 'create:mechanical_press', craft(table, 'crafting/kinetics/mechanical_press', 1, tags))
    craft(table, 'crafting/kinetics/depot', 2, tags)
    craft(table, 'crafting/kinetics/hand_crank', 3, tags)

    # The press over a depot, driven by a hand crank: iron, copper and gold sheets.
    depot = (x + 6, Y, z + 9)
    cmd('tp @s ' + ' '.join(map(str, (x + 6.5, Y, z + 6.5))))
    time.sleep(0.5)
    to_hand('create:depot')
    ctl('place', *depot)
    cmd(f'setblock {x + 5} {Y + 2} {z + 9} minecraft:stone')
    to_hand('create:mechanical_press')
    ctl('interact', x + 5, Y + 2, z + 9, 'east')
    wait_ticks(4)
    press = (x + 6, Y + 2, z + 9)
    state = block(*press)
    side = 'north' if 'facing=north' in state or 'facing=south' in state else 'east'
    to_hand('create:hand_crank')
    ctl('interact', *press, side)
    wait_ticks(4)
    crank_pos = (press[0] + (1 if side == 'east' else 0), press[1], press[2] - (1 if side == 'north' else 0))
    if 'hand_crank' not in block(*crank_pos):
        raise RuntimeError(f'crank not placed at {crank_pos}: {block(*crank_pos)} (press {state})')
    got('iron sheets (press on a depot, hand crank)', 'create:iron_sheet',
        press_all(depot, crank_pos, 'minecraft:iron_ingot', 'create:iron_sheet', 14))
    got('copper sheets', 'create:copper_sheet', press_all(depot, crank_pos, 'minecraft:copper_ingot', 'create:copper_sheet', 4))

    got('a basin', 'create:basin', craft(table, 'crafting/kinetics/basin', 1, tags))
    got('a whisk', 'create:whisk', craft(table, 'crafting/kinetics/whisk', 1, tags))
    got('a mechanical mixer', 'create:mechanical_mixer', craft(table, 'crafting/kinetics/mechanical_mixer', 1, tags))
    craft(table, 'minecraft:oak_slab', 1, tags)
    craft(table, 'minecraft:barrel', 2, tags)
    got('a fluid tank (copper sheets and a barrel)', 'create:fluid_tank', craft(table, 'crafting/kinetics/fluid_tank', 1, tags))
    got('an item vault (iron sheets and a barrel)', 'create:item_vault', craft(table, 'crafting/kinetics/item_vault', 1, tags))
    got('an empty blaze burner', 'create:empty_blaze_burner',
        craft(table, 'crafting/kinetics/empty_blaze_burner', 1, tags))

    # Brass: a blaze caught in the burner, fed a log; a basin on it, the mixer over it turned by a crank.
    burner = (x + 10, Y, z + 9)
    cmd('tp @s ' + ' '.join(map(str, (x + 10.5, Y, z + 6.5))))
    time.sleep(0.5)
    cmd('difficulty easy')
    cmd(f'summon minecraft:blaze {x + 10.5} {Y} {z + 7.5} {{NoAI:1b,Silent:1b}}')
    wait_ticks(4)
    to_hand('create:empty_blaze_burner')
    blaze = ctl('entities', 6, 'blaze').get('entities', [])
    if blaze:
        ctl('interact-entity', blaze[0]['id'])
        wait_ticks(4)
    cmd('difficulty peaceful')
    to_hand('create:blaze_burner')
    ctl('place', *burner)
    wait_ticks(2)
    # A log burns 15 s (its furnace time).
    for _ in range(8):
        to_hand('minecraft:oak_log')
        ctl('interact', *burner, 'north')
        wait_ticks(2)
    to_hand('create:basin')
    ctl('place', burner[0], Y + 1, burner[2])
    basin = (burner[0], Y + 1, burner[2])
    # Ingots thrown in from beside it (a basin takes what lands in it), before the mixer covers it.
    cmd(f'setblock {x + 10} {Y + 1} {z + 8} minecraft:stone')
    cmd(f'tp @s {x + 10.5} {Y + 2} {z + 8.5}')
    time.sleep(0.5)
    for item in ('minecraft:copper_ingot', 'create:zinc_ingot'):
        to_hand(item, 4)
        ctl('look-at', basin[0] + 0.5, basin[1] + 0.5, basin[2] + 0.6)
        ctl('drop', 'all')
        wait_ticks(10)
    # The rest is reached from a step up.
    cmd(f'fill {x + 10} {Y} {z + 6} {x + 10} {Y + 2} {z + 6} minecraft:stone')
    cmd(f'tp @s {x + 10.5} {Y + 3} {z + 6.5}')
    time.sleep(0.5)
    cmd(f'setblock {x + 9} {Y + 3} {z + 9} minecraft:stone')
    to_hand('create:mechanical_mixer')
    ctl('interact', x + 9, Y + 3, z + 9, 'east')
    cmd(f'setblock {x + 11} {Y + 2} {z + 9} minecraft:stone')
    to_hand('create:cogwheel')
    ctl('interact', x + 11, Y + 2, z + 9, 'up')
    to_hand('create:hand_crank')
    ctl('interact', x + 11, Y + 3, z + 9, 'up')
    wait_ticks(4)
    setup = [block(*burner), block(*basin), block(x + 10, Y + 3, z + 9), block(x + 11, Y + 3, z + 9),
             block(x + 11, Y + 4, z + 9)]
    # The mixer starts over whenever the crank stops: hold it for whole recipes.
    for _ in range(8):
        crank((x + 11, Y + 4, z + 9), 10)
        if 'zinc_ingot' not in nbt(*basin):
            break
    take_back(basin, None)
    got(f'brass ingots (heated mixing; {setup})', 'create:brass_ingot', count_of('create:brass_ingot'))

    # Electron tubes: rose quartz polished with sand paper in the other hand.
    craft(table, 'minecraft:paper', 1, tags)
    got('sand paper', 'create:sand_paper', craft(table, 'crafting/materials/sand_paper', 1, tags))
    got('rose quartz', 'create:rose_quartz', craft(table, 'crafting/materials/rose_quartz', 2, tags))
    to_hand('create:rose_quartz')
    ctl('key', 'f', 'tap')
    time.sleep(0.5)
    to_hand('create:sand_paper')
    ctl('look', 0, 0)
    for _ in range(2):
        ctl('use-item', '--hold', 2.5)
        wait_ticks(5)
    ctl('key', 'f', 'tap')
    got('polished rose quartz (sand paper)', 'create:polished_rose_quartz', count_of('create:polished_rose_quartz'))
    got('electron tubes', 'create:electron_tube', craft(table, 'crafting/materials/electron_tube', 1, tags))

    # A deployer (brass hand) over the depot: a precision mechanism by its sequence, the held item swapped
    # for each step.
    cmd(f'tp @s {x + 6.5} {Y} {z + 6.5}')
    time.sleep(0.5)
    got('brass sheets', 'create:brass_sheet', press_all(depot, crank_pos, 'create:brass_ingot', 'create:brass_sheet', 4))
    got('golden sheets', 'create:golden_sheet', press_all(depot, crank_pos, 'minecraft:gold_ingot', 'create:golden_sheet', 3))
    got('a brass hand', 'create:brass_hand', craft(table, 'crafting/kinetics/brass_hand', 1, tags))
    got('a deployer', 'create:deployer', craft(table, 'crafting/kinetics/deployer', 1, tags))
    cmd('tp @s ' + ' '.join(map(str, (x + 6.5, Y, z + 6.5))))
    time.sleep(0.5)
    # The press makes way for the deployer: picked up with the hand (machines drop themselves).
    ctl('break', *crank_pos)
    ctl('break', *press)
    wait_ticks(10)
    ctl('collect', 6, check=False)
    cmd('tp @s ' + ' '.join(map(str, (x + 6.5, Y, z + 6.5))))
    time.sleep(0.3)
    # `getFacingForPlacement`: facing away from the look, so placed looking up (over 45 degrees) it faces
    # down. The look reaches the server before the click.
    cmd(f'tp @s {x + 6.1} {Y} {z + 8.69}')
    time.sleep(0.5)
    to_hand('create:deployer')
    ctl('look-at-block', x + 5, Y + 2, z + 9, 'east')
    wait_ticks(5)
    ctl('interact', x + 5, Y + 2, z + 9, 'east')
    wait_ticks(4)
    deployer = press
    state = block(*deployer)
    if 'facing=down' not in state:
        raise RuntimeError(f'the deployer placed looking up faces elsewhere: {state}')
    # `DirectionalAxisKineticBlock`: facing down, `axis_along_first` puts the shaft along x.
    if 'axis_along_first=true' in state:
        cmd(f'tp @s {x + 8.5} {Y} {z + 9.5}')
        side, dcrank, stand = 'east', (deployer[0] + 1, deployer[1], deployer[2]), (x + 8.5, Y, z + 9.5)
    else:
        cmd(f'tp @s {x + 6.5} {Y} {z + 6.5}')
        side, dcrank, stand = 'north', (deployer[0], deployer[1], deployer[2] - 1), (x + 6.5, Y, z + 6.5)
    time.sleep(0.5)
    to_hand('create:hand_crank')
    ctl('interact', *deployer, side)
    wait_ticks(4)
    if 'hand_crank' not in block(*dcrank):
        raise RuntimeError(f'crank not placed on the deployer ({state}) at {dcrank}: {block(*dcrank)}')
    craft(table, 'minecraft:iron_nugget', 1, tags)
    cmd('tp @s ' + ' '.join(map(str, stand)))
    time.sleep(0.5)
    # Create rolls the result: a precision mechanism 120 times in 148, else scrap. Up to three sheets.
    made, attempts, steps = 0, 0, []
    while made == 0 and attempts < 3:
        attempts += 1
        to_hand('create:golden_sheet', 1)
        ctl('interact', *depot, 'up')
        wait_ticks(2)
        for loop in range(5):
            for item in ('create:cogwheel', 'create:large_cogwheel', 'minecraft:iron_nugget'):
                to_hand(item)
                ctl('interact', *deployer, 'down')
                wait_ticks(2)
                before = nbt(*depot, 'Items')
                for _ in range(4):
                    crank(dcrank, 5)
                    after = nbt(*depot, 'Items')
                    if after != before:
                        break
                steps.append(after.split('data:')[-1][:70])
        take_back(depot)
        made = count_of('create:precision_mechanism')
    out.append(('a precision mechanism (sequenced assembly, a deployer over a depot)', made > 0,
                f'{made} after {attempts} sheet(s); deployer {state}; last steps {steps[-3:]}'))


def check_items():
    """Backtanks are worn and placed; blaze cakes stack to 64 and place nothing."""
    x, z = 340, 0
    arena(x, z)
    cmd('gamemode survival')
    cmd('clear @s')
    cmd(f'tp @s {x + 4.5} {Y} {z + 1.5}')
    time.sleep(0.5)
    cmd('give @s create:copper_backtank 2')
    wait_ticks(10)
    to_hand('create:copper_backtank')
    ctl('look', 0, -60)
    ctl('use-item')
    wait_ticks(4)
    chest = cmd('data get entity @s equipment.chest')
    out = [('a copper backtank used in the air is worn', 'copper_backtank' in chest, chest[:160])]
    to_hand('create:copper_backtank')
    ctl('place', x + 4, Y, z + 4)
    wait_ticks(4)
    state = block(x + 4, Y, z + 4)
    out.append(('used on the floor it places the backtank block', 'copper_backtank' in state, state))
    cmd('give @s create:blaze_cake 64')
    wait_ticks(2)
    cakes = [s for s in inv_slots() if s['item'] == 'create:blaze_cake']
    out.append(('blaze cakes stack to 64', [s['count'] for s in cakes] == [64], str(cakes)))
    to_hand('create:blaze_cake')
    ctl('place', x + 6, Y, z + 4, check=False)
    wait_ticks(4)
    out.append(('a blaze cake places no cake', 'cake' not in block(x + 6, Y, z + 4), block(x + 6, Y, z + 4)))
    cmd('gamemode creative')
    return out


def check_striated():
    """New chunks have Create's striated stone layers (`horizon:layered_ore`)."""
    found = {}
    for i, (px, pz) in enumerate([(4000, 4000), (-4000, 4000), (4000, -4000)]):
        cmd(f'tp @s {px} 100 {pz}')
        cmd('effect give @s minecraft:slow_falling 60 0 true')
        wait_ticks(200)
        for stone in ('asurine', 'crimsite', 'ochrum', 'veridium', 'limestone'):
            if stone in found:
                continue
            hits = ctl('find-block', f'create:{stone}', 96, check=False)
            if hits.get('count'):
                found[stone] = (hits['count'], hits['nearest'][0]['pos'])
    # A layered ore is one pattern (one striated stone) per blob, in one chunk in 18.
    return [('striated stones generate in new chunks', len(found) >= 1, json.dumps(found)[:300])]


def flip_lever(x, y, z):
    """Right-click a lever as a player does (its outline is small: aim at its middle)."""
    ctl('look-at', x + 0.5, y + 0.5, z + 0.5)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(4)


def shoot(name, at, look):
    ctl('tp', *at)
    ctl('look-at', *look)
    time.sleep(0.5)
    shot = WORK / f'{name}.png'
    ctl('screenshot', str(shot))
    return str(shot)


def bearing_scene(x, z, rpm, extra=()):
    """Motor, clutch (held by a lever), bearing facing up and a slime block carrying a chest, a
    shaft, a cogwheel and a drill: blocks drawn by block-entity renderers."""
    c = (x + 4, z + 4)
    cmd(f'setblock {c[0]} {Y} {c[1]} create:creative_motor[facing=up]{{ScrollValue:{rpm}}}')
    cmd(f'setblock {c[0]} {Y + 1} {c[1]} create:clutch[axis=y,powered=true]')
    cmd(f'setblock {c[0] + 1} {Y + 1} {c[1]} minecraft:lever[face=wall,facing=east,powered=true]')
    cmd(f'setblock {c[0]} {Y + 2} {c[1]} create:mechanical_bearing[facing=up]')
    cmd(f'setblock {c[0]} {Y + 3} {c[1]} minecraft:slime_block')
    cmd(f'setblock {c[0]} {Y + 4} {c[1]} minecraft:chest[facing=south]'
        '{Items:[{Slot:0b,id:"minecraft:diamond",count:5}]}')
    cmd(f'setblock {c[0] + 1} {Y + 3} {c[1]} create:shaft[axis=x]')
    cmd(f'setblock {c[0]} {Y + 3} {c[1] + 1} create:cogwheel[axis=z]')
    cmd(f'setblock {c[0] - 1} {Y + 3} {c[1]} create:mechanical_drill[facing=west]')
    for line in extra:
        cmd(line)
    return c


def check_contraption_parts():
    """Blocks drawn by block-entity renderers ride a turning bearing: a chest, a shaft, a
    cogwheel and a drill's head (they used to be invisible on every moving structure)."""
    x, z = 320, 0
    arena(x, z)
    c = bearing_scene(x, z, 8)
    ctl('tp', c[0] + 2.5, Y, c[1] + 0.5)
    time.sleep(1)
    flip_lever(c[0] + 1, Y + 1, c[1])
    wait_ticks(30)
    running = nbt(c[0], Y + 2, c[1], 'Running')
    taken = block(c[0], Y + 4, c[1])
    # From the floor, 5 blocks off, looking up at the carried blocks.
    shots = [shoot(f'parts_{i}', (c[0] + 0.5, Y, c[1] - 4.5), (c[0] + 0.5, Y + 3.5, c[1] + 0.5))
             for i in range(2)]
    wait_ticks(40)
    shots.append(shoot('parts_side', (c[0] + 4.5, Y, c[1] + 3.5), (c[0] + 0.5, Y + 3.5, c[1] + 0.5)))
    return [('the bearing turns after the lever is flipped', '1b' in running, running),
            ('the chest went onto the structure', 'air' in taken, taken),
            ('screenshots of the chest, shaft, cog and drill head turning (look at them)',
             all(Path(p).exists() for p in shots), ' '.join(shots))]


def check_contraption_chest():
    """A player opens a chest a turning bearing carries, shift-clicks its diamonds out, and the
    chest put back down when the bearing stops is empty."""
    x, z = 340, 0
    arena(x, z)
    c = bearing_scene(x, z, 1)
    ctl('tp', c[0] + 2.5, Y, c[1] + 0.5)
    time.sleep(1)
    flip_lever(c[0] + 1, Y + 1, c[1])
    wait_ticks(20)
    cmd('clear @s')
    ctl('select', 2)
    # From the floor south of it, looking up at the chest (nothing in the level is in the way).
    ctl('tp', c[0] + 0.5, Y, c[1] + 3.0)
    time.sleep(1)
    ctl('look-at', c[0] + 0.5, Y + 4.5, c[1] + 0.5)
    time.sleep(0.5)
    ctl('mouse', 'right', 'click')
    wait_ticks(10)
    screen = json.dumps(ctl('ui', check=False))
    shot = WORK / 'chest_menu.png'
    ctl('screenshot', str(shot))
    ctl('click-slot', 300, 'shift')  # the container's first slot (client slot ids)
    wait_ticks(10)
    got = count_of('minecraft:diamond')
    ctl('close', check=False)
    wait_ticks(5)
    ctl('tp', c[0] + 2.5, Y, c[1] + 0.5)
    time.sleep(0.5)
    flip_lever(c[0] + 1, Y + 1, c[1])
    wait_ticks(40)
    left = nbt(c[0], Y + 4, c[1], 'Items')
    return [('the carried chest opens on use', 'diamond' in screen or got == 5, screen[:200]),
            ('a shift-click takes its 5 diamonds', got == 5, f'{got} diamonds; {shot}'),
            ('the chest put back down is empty', 'diamond' not in left and 'chest' in block(c[0], Y + 4, c[1]), left)]


def check_gantry_parts():
    """A gantry carriage a player sets off with a lever carries a chest, a shaft and a drill
    along its shaft; the carriage's own shaft and cogs are drawn while it moves."""
    x, z = 360, 0
    arena(x, z)
    r = z + 4
    cmd(f'setblock {x + 1} {Y} {r} create:creative_motor[facing=east]{{ScrollValue:16}}')
    cmd(f'setblock {x + 2} {Y} {r} create:clutch[axis=x,powered=true]')
    cmd(f'setblock {x + 2} {Y} {r - 1} minecraft:lever[face=wall,facing=north,powered=true]')
    cmd(f'fill {x + 3} {Y} {r} {x + 12} {Y} {r} create:gantry_shaft[facing=east,part=middle,powered=false]')
    cmd(f'setblock {x + 3} {Y} {r} create:gantry_shaft[facing=east,part=start,powered=false]')
    cmd(f'setblock {x + 12} {Y} {r} create:gantry_shaft[facing=east,part=end,powered=false]')
    cmd(f'setblock {x + 5} {Y + 1} {r} create:gantry_carriage[facing=up,axis_along_first=false]')
    cmd(f'setblock {x + 5} {Y + 2} {r} minecraft:slime_block')
    cmd(f'setblock {x + 5} {Y + 3} {r} minecraft:chest')
    cmd(f'setblock {x + 5} {Y + 2} {r + 1} create:shaft[axis=z]')
    cmd(f'setblock {x + 5} {Y + 2} {r - 1} create:mechanical_drill[facing=north]')
    ctl('tp', x + 2.5, Y, r - 2.5)
    time.sleep(1)
    flip_lever(x + 2, Y, r - 1)
    wait_ticks(20)
    taken = block(x + 5, Y + 1, r)
    shots = [shoot(f'gantry_{i}', (x + 5.5, Y, r - 3), (x + 5, Y + 1.5, r + 0.5)) for i in range(2)]
    wait_ticks(120)
    landed = [block(x + i, Y + 1, r) for i in range(3, 13)]
    return [('the carriage left its place', 'air' in taken, taken),
            ('it was put down further along the shaft', any('gantry_carriage' in b for b in landed), ' '.join(landed)),
            ('screenshots of the moving carriage, chest, shaft and drill (look at them)',
             all(Path(p).exists() for p in shots), ' '.join(shots))]


def check_radial_chassis():
    """A radial chassis a player makes sticky with a slime ball carries the blocks round it on a
    bearing."""
    x, z = 380, 0
    arena(x, z)
    c = (x + 4, z + 4)
    cmd(f'setblock {c[0]} {Y} {c[1]} create:creative_motor[facing=up]{{ScrollValue:8}}')
    cmd(f'setblock {c[0]} {Y + 1} {c[1]} create:clutch[axis=y,powered=true]')
    cmd(f'setblock {c[0] + 1} {Y + 1} {c[1]} minecraft:lever[face=wall,facing=east,powered=true]')
    cmd(f'setblock {c[0]} {Y + 2} {c[1]} create:mechanical_bearing[facing=up]')
    cmd(f'setblock {c[0]} {Y + 3} {c[1]} create:radial_chassis[axis=y]')
    cmd(f'setblock {c[0] - 1} {Y + 3} {c[1]} minecraft:oak_planks')
    cmd(f'setblock {c[0] - 2} {Y + 3} {c[1]} minecraft:oak_planks')
    cmd(f'setblock {c[0] - 1} {Y + 3} {c[1] - 1} minecraft:oak_planks')
    cmd(f'setblock {c[0] + 1} {Y + 3} {c[1]} minecraft:stone')
    ctl('tp', c[0] + 0.5, Y, c[1] + 2.5)
    time.sleep(1)
    hold('minecraft:slime_ball', 4)
    # A first slime ball on the free south face makes that side sticky.
    ctl('interact', c[0], Y + 3, c[1], 'south')
    wait_ticks(4)
    # A second click on a sticky side makes every side sticky (`ChassisBlock.useItemOn`).
    ctl('interact', c[0], Y + 3, c[1], 'south')
    wait_ticks(4)
    sticky = block(c[0], Y + 3, c[1])
    ctl('tp', c[0] + 2.5, Y, c[1] + 0.5)
    time.sleep(0.5)
    flip_lever(c[0] + 1, Y + 1, c[1])
    wait_ticks(20)
    after = [block(c[0] - 1, Y + 3, c[1]), block(c[0] - 2, Y + 3, c[1]), block(c[0] + 1, Y + 3, c[1])]
    shot = shoot('radial', (c[0] + 0.5, Y + 6, c[1] + 4.5), (c[0] + 0.5, Y + 3, c[1] + 0.5))
    return [('two slime balls make every side sticky', 'sticky_west=true' in sticky and 'sticky_east=true' in sticky, sticky),
            ('the blocks within the radius went with it', all('air' in a for a in after), after),
            ('screenshot (look at it)', Path(shot).exists(), shot)]


def check_cart_activator():
    """A cart contraption passing a powered activator rail is put off its cart there, as the rail
    ejects a cart's passengers; the cart rolls on empty."""
    x, z = 400, 0
    arena(x, z)
    r = z + 4

    def click_rail(bx):
        ctl('look-at', bx + 0.5, Y + 0.06, r + 0.5)
        time.sleep(0.3)
        ctl('mouse', 'right', 'click')
        wait_ticks(4)
    cmd(f'fill {x + 2} {Y} {r} {x + 14} {Y} {r} minecraft:rail[shape=east_west]')
    cmd(f'setblock {x + 1} {Y} {r} minecraft:stone')
    cmd(f'setblock {x + 15} {Y} {r} minecraft:stone')
    cmd(f'setblock {x + 2} {Y - 1} {r} minecraft:redstone_block')
    cmd(f'setblock {x + 2} {Y} {r} minecraft:powered_rail[shape=east_west]')
    cmd(f'setblock {x + 3} {Y} {r} minecraft:powered_rail[shape=east_west]')
    cmd(f'setblock {x + 9} {Y - 1} {r} minecraft:redstone_block')
    cmd(f'setblock {x + 9} {Y} {r} minecraft:activator_rail[shape=east_west,powered=true]')
    ctl('tp', x + 3.5, Y, z + 2.8)
    time.sleep(1)
    hold('create:cart_assembler', 4)
    click_rail(x + 3)
    hold('minecraft:redstone_block', 4)
    ctl('tp', x + 3.5, Y, z + 1.5)
    time.sleep(1)
    ctl('place', x + 3, Y, r - 1)
    hold('minecraft:oak_planks', 4)
    ctl('place', x + 3, Y + 1, r)
    wait_ticks(4)
    ctl('tp', x + 2.5, Y, z + 2.8)
    time.sleep(1)
    hold('minecraft:minecart', 1)
    click_rail(x + 2)
    wait_ticks(100)
    around = {i: block(x + i, Y + 1, r) for i in range(7, 12)}
    put = [i for i, b in around.items() if 'oak_planks' in b]
    carts = cmd(f'execute if entity @e[type=minecart,x={x + 10},y={Y},z={r},dx=5,dy=2,dz=1]')
    return [('the contraption was put down at the activator rail', bool(put), around),
            ('the cart rolled on past it', 'passed' in carts.lower() or 'test passed' in carts.lower(), carts)]


def check_furnace_cart():
    """A furnace cart picks up a chest of coal on an assembler and burns a coal from it to run on."""
    x, z = 420, 0
    arena(x, z)
    r = z + 4

    def click_rail(bx):
        ctl('look-at', bx + 0.5, Y + 0.06, r + 0.5)
        time.sleep(0.3)
        ctl('mouse', 'right', 'click')
        wait_ticks(4)
    cmd(f'fill {x + 2} {Y} {r} {x + 14} {Y} {r} minecraft:rail[shape=east_west]')
    cmd(f'setblock {x + 1} {Y} {r} minecraft:stone')
    cmd(f'setblock {x + 15} {Y} {r} minecraft:stone')
    cmd(f'setblock {x + 2} {Y - 1} {r} minecraft:redstone_block')
    cmd(f'setblock {x + 2} {Y} {r} minecraft:powered_rail[shape=east_west]')
    cmd(f'setblock {x + 3} {Y} {r} minecraft:powered_rail[shape=east_west]')
    ctl('tp', x + 3.5, Y, z + 2.8)
    time.sleep(1)
    hold('create:cart_assembler', 4)
    click_rail(x + 3)
    hold('minecraft:redstone_block', 4)
    ctl('tp', x + 3.5, Y, z + 1.5)
    time.sleep(1)
    ctl('place', x + 3, Y, r - 1)
    hold('minecraft:chest', 1)
    ctl('place', x + 3, Y + 1, r)
    wait_ticks(4)
    cmd(f'item replace block {x + 3} {Y + 1} {r} container.0 with minecraft:coal 2')
    ctl('tp', x + 2.5, Y, z + 2.8)
    time.sleep(1)
    hold('minecraft:furnace_minecart', 1)
    click_rail(x + 2)
    wait_ticks(30)
    fuel = cmd('data get entity @e[type=furnace_minecart,limit=1,sort=nearest] Fuel')
    taken = block(x + 3, Y + 1, r)
    digits = [int(w) for w in fuel.replace('s', ' ').split() if w.isdigit()]
    return [('the furnace cart took the chest', 'air' in taken, taken),
            ('it burns a coal from the chest', bool(digits) and digits[-1] > 3000, fuel)]


def check_cart_pickup():
    """A wrench used on a cart carrying a contraption picks both up into a minecart contraption
    item; the item used on a rail puts the cart and its contraption back."""
    x, z = 440, 0
    arena(x, z)
    r = z + 4
    cmd(f'fill {x + 2} {Y} {r} {x + 14} {Y} {r} minecraft:rail[shape=east_west]')
    cmd(f'setblock {x + 1} {Y} {r} minecraft:stone')
    cmd(f'setblock {x + 15} {Y} {r} minecraft:stone')
    cmd(f'setblock {x + 4} {Y} {r} create:cart_assembler[shape=east_west,rail_type=regular]')
    cmd(f'setblock {x + 4} {Y} {r - 1} minecraft:redstone_block')
    cmd(f'setblock {x + 4} {Y + 1} {r} minecraft:chest')
    cmd(f'item replace block {x + 4} {Y + 1} {r} container.0 with minecraft:diamond 3')
    cmd(f'summon minecraft:minecart {x + 3.5} {Y} {r + 0.5} {{Motion:[0.3d,0.0d,0.0d]}}')
    wait_ticks(80)
    taken = block(x + 4, Y + 1, r)
    # The cart stopped against the stone at the east end: find it there.
    ctl('tp', x + 13.5, Y, z + 1.5)
    time.sleep(1)
    hold('create:wrench', 1)
    ctl('look-at', x + 14.5, Y + 0.35, r + 0.1)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(10)
    item = count_of('create:minecart_contraption')
    carts = cmd(f'execute if entity @e[type=minecart,x={x},y={Y - 2},z={r - 3},dx=16,dy=6,dz=6]')
    shot = WORK / 'cart_pickup.png'
    ctl('screenshot', str(shot))
    # Put back on a rail further along, facing east.
    ctl('select', 'create:minecart_contraption')
    time.sleep(0.5)
    ctl('tp', x + 8.5, Y, z + 1.5)
    time.sleep(1)
    ctl('look-at', x + 8.5, Y + 0.06, r + 0.5)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(10)
    back = cmd(f'execute if entity @e[type=minecart,x={x + 7},y={Y - 1},z={r - 1},dx=3,dy=3,dz=3]')
    shot2 = WORK / 'cart_placed.png'
    ctl('screenshot', str(shot2))
    # The chest it carries kept its diamonds: open it on the cart and shift-click them out.
    cmd('clear @s minecraft:diamond')
    ctl('select', 5)
    ctl('look-at', x + 8.5, Y + 1.5, r + 0.5)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(10)
    ctl('click-slot', 300, 'shift')
    wait_ticks(10)
    kept = count_of('minecraft:diamond')
    ctl('close', check=False)
    return [('the cart took the chest', 'air' in taken, taken),
            ('a wrench click picks the cart contraption up as an item', item >= 1, f'{item} items'),
            ('the cart is gone with it', 'Test failed' in carts or 'failed' in carts.lower(), carts),
            ('the item used on a rail puts a cart back there', 'passed' in back.lower(), f'{back}; {shot}; {shot2}'),
            ('the chest it carries kept its 3 diamonds', kept == 3, f'{kept} diamonds')]


def cart_x(x0, z0, dx=18, dz=1):
    """The X of the nearest minecart in the box from (x0, Y - 2, z0), or None."""
    out = cmd(f'data get entity @e[type=minecart,x={x0},y={Y - 2},z={z0},dx={dx},dy=6,dz={dz},limit=1] Pos')
    if '[' not in out:
        return None
    try:
        return float(out.split('[')[1].split(',')[0].rstrip('d'))
    except ValueError:
        return None


def cart_still(x0, z0, limit=400):
    """Wait until the minecart in the row stops (a ridden cart keeps 0.997 of its speed a tick)."""
    last = cart_x(x0, z0)
    for _ in range(limit // 10):
        wait_ticks(10)
        now = cart_x(x0, z0)
        if now is None or last is not None and abs(now - last) < 0.01:
            return now
        last = now
    return last


def walk_into(x, z, yaw, seconds=1.0, y=Y):
    """The player stands at (x, z) facing `yaw` and walks forward into what is there."""
    ctl('tp', x, y, z)
    ctl('look', yaw, 10)
    time.sleep(0.5)
    ctl('move', 'forward', seconds)


def wrench_cart(at, row):
    """A wrench click on the cart standing at X `at` in row `row`, from the north side."""
    hold('create:wrench', 1)
    ctl('tp', at, Y, row - 1.5)
    time.sleep(1)
    ctl('look-at', at, Y + 0.45, row + 0.5)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(10)


def reload_world():
    """Save and quit to the title screen, then open the world again."""
    ctl('pause')
    time.sleep(0.5)
    ctl('click-button', 'Save and Quit to Title')
    ctl('wait-for', 'screen', 'title', '--timeout', 60, check=False)
    time.sleep(2)
    ctl('open', 'ingame')
    ctl('wait-ready', 120)
    time.sleep(2)


def check_cart_rolls():
    """A cart carrying a contraption rolls as a ridden cart does (the player's report: it could be
    picked up but never rolled): a player walking into it pushes it, a slope sends it down, a
    powered rail beside a block starts it; after a wrench pickup and placement too, and after the
    world is reloaded."""
    out = []
    try:
        cart_rolls(out)
    except Exception as e:  # noqa: BLE001 - keep what passed before the failure
        out.append(('the checks went on', False, f'error: {e}'))
    return out


def cart_rolls(out):
    x, z = 460, 0
    arena(x, z)
    r, s, p = z + 2, z + 7, z + 12

    def click_rail(bx, row, y=Y):
        ctl('look-at', bx + 0.5, y + 0.06, row + 0.5)
        time.sleep(0.3)
        ctl('mouse', 'right', 'click')
        wait_ticks(4)

    # Row r: a regular assembler, planks on it, a cart the player puts on it, then powers it.
    cmd(f'fill {x + 2} {Y} {r} {x + 15} {Y} {r} minecraft:rail[shape=east_west]')
    cmd(f'setblock {x + 1} {Y} {r} minecraft:stone')
    cmd(f'setblock {x + 16} {Y} {r} minecraft:stone')
    ctl('tp', x + 4.5, Y, r - 2.4)
    time.sleep(1)
    hold('create:cart_assembler', 4)
    click_rail(x + 4, r)
    hold('minecraft:oak_planks', 4)
    ctl('place', x + 4, Y + 1, r)
    wait_ticks(4)
    # The cart goes on from the rail's end (its long sides are the movement mode's value boxes).
    hold('minecraft:minecart', 1)
    ctl('tp', x + 2.5, Y, r + 0.5)
    time.sleep(1)
    ctl('look-at', x + 4.0, Y + 0.3, r + 0.5)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(10)
    ctl('tp', x + 4.5, Y, r - 2.4)
    time.sleep(1)
    hold('minecraft:redstone_block', 4)
    ctl('place', x + 4, Y, r - 1)
    wait_ticks(30)
    taken = block(x + 4, Y + 1, r)
    out.append(('the cart put on the assembler took the planks once powered', 'air' in taken, taken))
    before = cart_x(x, r)
    walk_into(x + 2.6, r + 0.5, -90)
    wait_ticks(10)
    after = cart_x(x, r)
    out.append(('walking into the cart contraption pushes it along the rails',
                before is not None and after is not None and after - before > 0.5, f'{before} -> {after}'))
    shot = WORK / 'cart_pushed.png'
    ctl('tp', x + 9.5, Y + 1, r - 3.5)
    ctl('look-at', x + 9.5, Y + 1, r + 0.5)
    wait_ticks(4)
    ctl('screenshot', str(shot))
    end = cart_still(x, r)
    out.append(('it rolls on to the end of the line', end is not None and end > x + 14, f'{end}'))

    # Row s: a slope down to the east; the cart contraption, picked up with a wrench and put
    # back on the slope, rolls down it.
    cmd(f'fill {x + 2} {Y} {s} {x + 4} {Y} {s} minecraft:stone')
    cmd(f'fill {x + 2} {Y + 1} {s} {x + 4} {Y + 1} {s} minecraft:rail[shape=east_west]')
    cmd(f'setblock {x + 5} {Y} {s} minecraft:rail[shape=ascending_west]')
    cmd(f'fill {x + 6} {Y} {s} {x + 15} {Y} {s} minecraft:rail[shape=east_west]')
    cmd(f'setblock {x + 16} {Y} {s} minecraft:stone')
    wrench_cart(end or x + 15, r)
    picked = count_of('create:minecart_contraption')
    out.append(('a wrench picks the cart contraption up', picked >= 1, f'{picked} items'))
    ctl('select', 'create:minecart_contraption')
    time.sleep(0.5)
    ctl('tp', x + 5.5, Y + 1, s - 2 + 0.5)
    time.sleep(1)
    click_rail(x + 5, s, Y + 0.5)
    wait_ticks(20)
    down = cart_x(x, s)
    out.append(('put back on a slope it rolls down', down is not None and down > x + 7, f'{down}'))
    at = cart_still(x, s)
    # A walk into it pushes it back the way it came (west), the stone it stopped at gone.
    cmd(f'setblock {x + 16} {Y} {s} minecraft:air')
    walk_into(at + 1.6, s + 0.5, 90)
    wait_ticks(10)
    back = cart_x(x, s)
    out.append(('the placed cart contraption is pushed by walking into it',
                at is not None and back is not None and at - back > 0.5, f'{at} -> {back}'))
    at = cart_still(x, s)

    # Row p: put back on a powered rail beside a block, it starts away from the block.
    cmd(f'setblock {x + 1} {Y} {p} minecraft:stone')
    cmd(f'setblock {x + 2} {Y - 1} {p} minecraft:redstone_block')
    cmd(f'setblock {x + 2} {Y} {p} minecraft:powered_rail[shape=east_west]')
    cmd(f'fill {x + 3} {Y} {p} {x + 15} {Y} {p} minecraft:rail[shape=east_west]')
    cmd(f'setblock {x + 16} {Y} {p} minecraft:stone')
    wrench_cart(at, s)
    ctl('select', 'create:minecart_contraption')
    time.sleep(0.5)
    ctl('tp', x + 1.5, Y + 1, p + 0.5)
    time.sleep(1)
    click_rail(x + 2, p)
    # Side on while it runs: the carried planks stay on the cart.
    ctl('tp', x + 6.5, Y, p - 4.5)
    ctl('look-at', x + 6.5, Y + 0.8, p + 0.5)
    rolling = []
    for i in range(3):
        shot_i = WORK / f'cart_rolling_{i}.png'
        clean_shot(shot_i)
        rolling.append(str(shot_i))
    wait_ticks(30)
    launched = cart_x(x, p)
    out.append(('put back on a powered rail beside a block it starts off', launched is not None and launched > x + 5,
                f'{launched}'))
    at = cart_still(x, p)

    # Reload: it is still pushed, and still goes down a slope.
    reload_world()
    at = cart_x(x, p)
    cmd(f'setblock {x + 16} {Y} {p} minecraft:air')
    if at is not None:
        walk_into(at + 1.6, p + 0.5, 90)
        wait_ticks(10)
    moved = cart_x(x, p)
    out.append(('after a reload walking into it still pushes it',
                at is not None and moved is not None and at - moved > 0.5, f'{at} -> {moved}'))
    shot2 = WORK / 'cart_reloaded.png'
    ctl('tp', x + 9.5, Y + 1, p - 3.5)
    ctl('look-at', x + 9.5, Y + 1, p + 0.5)
    wait_ticks(4)
    ctl('screenshot', str(shot2))
    out.append(('screenshots (look at them)', shot.exists() and shot2.exists(), ' '.join([str(shot), str(shot2), *rolling])))


def has_entity(x, y, z):
    return 'not a block entity' not in nbt(x, y, z)


def harvester_crops(cells):
    """Ripe wheat on farmland in each (x, z) cell at Y + 1."""
    for cx, cz in cells:
        cmd(f'setblock {cx} {Y} {cz} minecraft:farmland[moisture=7]')
        cmd(f'setblock {cx} {Y + 1} {cz} minecraft:wheat[age=7]')


def check_harvester():
    """Harvesters a player places against each side of a block (and on top) face away from it and
    have a block entity, which draws the blade (they had none: no blade at all). Carried by a
    bearing, a piston, a gantry and a cart the blade rolls with the move; the bearing's harvester
    cuts ripe wheat and replants it."""
    x, z = 480, 0
    arena(x, z)
    out = []
    hold('create:mechanical_harvester', 16)
    # One stone per side, the player south of them; the top one faces the player.
    sides = {'north': (x + 1, z + 3), 'east': (x + 4, z + 3), 'west': (x + 11, z + 3), 'south': (x + 14, z + 3)}
    step = {'north': (0, -1), 'south': (0, 1), 'east': (1, 0), 'west': (-1, 0)}
    for face, (bx, bz) in sides.items():
        cmd(f'setblock {bx} {Y} {bz} minecraft:stone')
    for face, (bx, bz) in sides.items():
        # The player stands off that side, 3 blocks out.
        ctl('tp', bx + 0.5 + 3 * step[face][0], Y, bz + 0.5 + 3 * step[face][1])
        time.sleep(0.5)
        ctl('interact', bx, Y, bz, face)
        wait_ticks(5)
        hx, hz = bx + step[face][0], bz + step[face][1]
        state = block(hx, Y, hz)
        out.append((f'a harvester placed on a {face} side faces {face}',
                    'mechanical_harvester' in state and f'facing={face}' in state, state))
        out.append((f'the {face} harvester has a block entity (draws the blade)', has_entity(hx, Y, hz),
                    nbt(hx, Y, hz)[:120]))
    bx, bz = x + 7, z + 3
    cmd(f'setblock {bx} {Y} {bz} minecraft:stone')
    ctl('tp', bx + 0.5, Y, bz + 3.5)
    time.sleep(0.5)
    ctl('interact', bx, Y, bz, 'up')
    wait_ticks(5)
    state = block(bx, Y + 1, bz)
    out.append(('one placed on top faces the player', 'facing=south' in state, state))
    ctl('tp', x + 7.5, Y, z + 7.5)
    ctl('look-at', x + 7.5, Y + 0.5, z + 3.5)
    time.sleep(1)
    standing = WORK / 'harvester_standing.png'
    clean_shot(standing)

    # A bearing turning a casing with a harvester on its west side over ripe wheat.
    c = (x + 4, z + 9)
    cmd(f'setblock {c[0]} {Y} {c[1]} create:mechanical_bearing[facing=up]')
    cmd(f'setblock {c[0]} {Y + 1} {c[1]} create:andesite_casing')
    cmd(f'setblock {c[0] - 1} {Y + 1} {c[1]} create:mechanical_harvester[facing=west]')
    ring = [(c[0], c[1] - 1), (c[0] + 1, c[1]), (c[0], c[1] + 1)]
    harvester_crops(ring)
    cmd(f'setblock {c[0]} {Y - 1} {c[1]} create:creative_motor[facing=up]{{ScrollValue:16}}')
    ctl('tp', c[0] + 0.5, Y, c[1] - 3.5)
    ctl('look-at', c[0] + 0.5, Y + 1.5, c[1] + 0.5)
    wait_ticks(40)
    shots = []
    for i in range(2):
        shot = WORK / f'harvester_bearing_{i}.png'
        clean_shot(shot)
        shots.append(str(shot))
        wait_ticks(7)
    wait_ticks(160)
    cut = [block(cx, Y + 1, cz) for cx, cz in ring]
    out.append(('a bearing turns the harvester', bearing_state(c[0], Y, c[1])[0], ''))
    out.append(('the bearing\'s harvester cuts the ripe wheat and replants it',
                all('wheat' in b and 'age=7' not in b for b in cut), ' '.join(cut)))

    # A piston pushes one east (`piston_harvester`), shot while it moves.
    x = x + 20
    arena(x, z)
    r = z + 13
    for i in range(3):
        cmd(f'setblock {x + 1 + i} {Y} {r} create:piston_extension_pole[facing=east]')
    cmd(f'setblock {x + 4} {Y} {r} create:mechanical_piston[facing=east,state=retracted,axis_along_first=false]')
    cmd(f'setblock {x + 5} {Y} {r} create:mechanical_harvester[facing=east]')
    cmd(f'setblock {x + 4} {Y} {r + 1} create:shaft[axis=z]')
    cmd(f'setblock {x + 4} {Y} {r + 2} create:creative_motor[facing=north]{{ScrollValue:8}}')
    ctl('tp', x + 7.5, Y, r - 2.5)
    ctl('look-at', x + 7, Y + 0.4, r + 0.5)
    wait_ticks(10)
    for i in range(2):
        shot = WORK / f'harvester_piston_{i}.png'
        clean_shot(shot)
        shots.append(str(shot))
        wait_ticks(5)

    # A gantry carriage carries one on a slime block, facing north.
    gx, gr = x + 1, z + 6
    cmd(f'setblock {gx} {Y} {gr} create:creative_motor[facing=east]{{ScrollValue:8}}')
    cmd(f'fill {gx + 1} {Y} {gr} {gx + 12} {Y} {gr} create:gantry_shaft[facing=east,part=middle,powered=false]')
    cmd(f'setblock {gx + 1} {Y} {gr} create:gantry_shaft[facing=east,part=start,powered=false]')
    cmd(f'setblock {gx + 12} {Y} {gr} create:gantry_shaft[facing=east,part=end,powered=false]')
    cmd(f'setblock {gx + 3} {Y + 1} {gr} create:gantry_carriage[facing=up,axis_along_first=false]')
    cmd(f'setblock {gx + 3} {Y + 2} {gr} minecraft:slime_block')
    cmd(f'setblock {gx + 3} {Y + 2} {gr - 1} create:mechanical_harvester[facing=north]')
    ctl('tp', gx + 5.5, Y, gr - 3.5)
    ctl('look-at', gx + 5, Y + 2, gr)
    wait_ticks(20)
    for i in range(2):
        shot = WORK / f'harvester_gantry_{i}.png'
        clean_shot(shot)
        shots.append(str(shot))
        wait_ticks(5)
    out.append(('screenshots: standing harvesters in every facing, then on a bearing, a piston and a gantry '
                '(look at them: slim plate, arms, blade drum in front)',
                standing.exists() and all(Path(p).exists() for p in shots), f'{standing} ' + ' '.join(shots)))
    return out


def check_harvester_upgrade():
    """A world played with an older port (`--old-hmod`), whose harvesters had no block entity: a
    standing one and one a running bearing carries when it was saved. Opened with this version both
    get one, so their blades are drawn."""
    if not OLD_HMOD[0]:
        return [('needs --old-hmod (a create.hmod built before harvesters had block entities)', False, '')]
    x, z = 500, 0
    new = WORK / 'create-new.hmod'
    shutil.copy2(WORK / 'game' / 'horizon-mods' / 'create.hmod', new)
    ctl('quit', check=False)
    time.sleep(5)
    swap_mod(OLD_HMOD[0])
    relaunch()
    arena(x, z)
    cmd(f'setblock {x + 3} {Y} {z + 4} minecraft:stone')
    cmd(f'setblock {x + 3} {Y} {z + 5} create:mechanical_harvester[facing=south]')
    c = (x + 8, z + 5)
    cmd(f'setblock {c[0]} {Y} {c[1]} create:mechanical_bearing[facing=up]')
    cmd(f'setblock {c[0]} {Y + 1} {c[1]} create:andesite_casing')
    cmd(f'setblock {c[0] - 1} {Y + 1} {c[1]} create:mechanical_harvester[facing=west]')
    cmd(f'setblock {c[0]} {Y - 1} {c[1]} create:creative_motor[facing=up]{{ScrollValue:4}}')
    wait_ticks(20)
    out = [('old version: the standing harvester has no block entity', not has_entity(x + 3, Y, z + 5),
            nbt(x + 3, Y, z + 5)[:80]),
           ('old version: the bearing runs', bearing_state(c[0], Y, c[1])[0], '')]
    cmd('save-all flush')
    wait_ticks(10)
    ctl('quit', check=False)
    time.sleep(5)
    swap_mod(new)
    relaunch()
    ctl('tp', x + 5.5, Y, z + 9.5)
    ctl('look-at', x + 5.5, Y + 0.5, z + 5.0)
    time.sleep(2)
    wait_ticks(40)
    out.append(('upgraded: the standing harvester has a block entity', has_entity(x + 3, Y, z + 5),
                nbt(x + 3, Y, z + 5)[:120]))
    shot = WORK / 'harvester_upgrade.png'
    clean_shot(shot)
    out.append(('upgraded: screenshot of both blades (look at it)', shot.exists(), str(shot)))


# --- super glue: Create's player flow (`SuperGlueSelectionHandler`) ---------------------------------------

def glue_areas():
    """The glued areas the server saved (`horizon-mod-data/create/glue.txt`), as sets of corner tuples."""
    out = set()
    for f in (WORK / 'game').rglob('horizon-mod-data/create/glue.txt'):
        for line in f.read_text().splitlines():
            parts = line.split()
            if len(parts) == 7:
                out.add(tuple(int(v) for v in parts[1:]))
    return out


def action_bar():
    return json.dumps(ctl('messages', 1).get('actionbar'))


def glue_click(x, y, z, face='up', settle=4):
    """A right-click on a face of the block at x y z, after the hover had a few ticks (the handler
    works out the box on the tick the crosshair moves)."""
    ctl('look-at-block', x, y, z, face)
    wait_ticks(settle)
    ctl('mouse', 'right', 'click')
    wait_ticks(2)


def glue_held(survival):
    if survival:
        cmd('gamemode survival')
    hold('create:super_glue', 1)


def check_glue():
    """Super glue as a Create player uses it: glue in the main hand, a click on one corner, a click on
    the other (the second confirms when the blocks between are joined), sneak-clicking discards, punching
    a glued box removes it, glue in the off hand glues a placed block to the one it went against; the
    glued blocks go with a piston and a bearing, and the glue stays after a reload. Survival wears the
    glue (two uses an area, Create's own count); creative doesn't."""
    x, z = 480, 0
    arena(x, z)
    out = []
    before = glue_areas()

    # 1. Survival, glue in the main hand: the stone in front of a piston and gold to its side.
    for i in (1, 2, 3):
        cmd(f'setblock {x + i} {Y} {z + 6} create:piston_extension_pole[facing=east]')
    cmd(f'setblock {x + 4} {Y} {z + 6} create:mechanical_piston[facing=east,state=retracted,axis_along_first=false]')
    cmd(f'setblock {x + 5} {Y} {z + 6} minecraft:stone')
    cmd(f'setblock {x + 5} {Y} {z + 5} minecraft:gold_block')
    cmd(f'tp @s {x + 5.5} {Y} {z + 2.5} 0 0')
    time.sleep(1)
    glue_held(survival=True)
    glue_click(x + 5, Y, z + 6)
    first = action_bar()
    out.append(('a click on a block picks the first corner', 'First position' in first or 'first_pos' in first, first))
    ctl('look-at-block', x + 5, Y, z + 5, 'up')
    wait_ticks(4)
    hover = action_bar()
    out.append(('hovering the second corner asks to click again', 'confirm' in hover, hover))
    shot = WORK / 'glue_selecting.png'
    ctl('screenshot', str(shot))
    ctl('mouse', 'right', 'click')
    wait_ticks(4)
    done = action_bar()
    added = glue_areas() - before
    want = (x + 5, Y, z + 5, x + 5, Y, z + 6)
    out.append(('the second click glues the box', want in added and ('Applying' in done or 'success' in done),
                f'{sorted(added)} {done}'))
    held = ctl('inventory').get('hotbar', [{}])[0]
    out.append(('survival: one area wears the glue by 2 (of 99)', isinstance(held, dict) and held.get('damage') == 2,
                json.dumps(held)))
    cmd('gamemode creative')
    # Power: the piston pushes east and takes the gold with the stone.
    cmd(f'setblock {x + 4} {Y} {z + 7} create:shaft[axis=z]')
    cmd(f'setblock {x + 4} {Y} {z + 8} create:creative_motor[facing=north]')
    for _ in range(20):
        wait_ticks(20)
        if any(block(x + i, Y, z + 5) == 'minecraft:gold_block' for i in range(6, 12)):
            break
    wait_ticks(10)
    gold = [i for i in range(5, 12) if block(x + i, Y, z + 5) == 'minecraft:gold_block']
    out.append(('a piston carries the block glued to the side of the one in front', gold and gold[0] > 5,
                f'gold at x+{gold}'))
    moved = {g for g in glue_areas() if g[2] == z + 5 or g[5] == z + 5}
    out.append(('the glue moves with the blocks', any(g[0] > x + 5 for g in moved), f'{sorted(moved)}'))

    # 2. Creative, a bearing: gold glued beside the block on its top goes round with it.
    bx, bz = x + 12, z + 12
    cmd(f'setblock {bx} {Y} {bz} create:mechanical_bearing[facing=up]')
    cmd(f'setblock {bx} {Y + 1} {bz} minecraft:stone')
    cmd(f'setblock {bx + 1} {Y + 1} {bz} minecraft:gold_block')
    cmd(f'tp @s {bx + 0.5} {Y} {bz - 2.5} 0 0')
    time.sleep(1)
    glue_held(survival=False)
    before = glue_areas()
    glue_click(bx, Y + 1, bz, 'north')
    glue_click(bx + 1, Y + 1, bz, 'north')
    added = glue_areas() - before
    out.append(('creative: two clicks glue the blocks on a bearing', (bx, Y + 1, bz, bx + 1, Y + 1, bz) in added,
                f'{sorted(added)}'))
    held = ctl('inventory').get('hotbar', [{}])[0]
    out.append(('creative: the glue is not worn', isinstance(held, dict) and not held.get('damage'), json.dumps(held)))
    # Powered after the glue: a new speed starts it (else a click does).
    cmd(f'setblock {bx} {Y - 1} {bz} create:creative_motor[facing=up]')
    wait_ticks(10)
    if not bearing_state(bx, Y, bz)[0]:
        click_side(bx, Y, bz)
        wait_ticks(10)
    running = bearing_state(bx, Y, bz)[0]
    out.append(('the bearing takes the glued gold along', running and 'air' in block(bx + 1, Y + 1, bz),
                f'{running} {block(bx + 1, Y + 1, bz)}'))
    shot2 = WORK / 'glue_bearing.png'
    cmd(f'tp @s {bx + 0.5} {Y} {bz - 3.5} 0 0')
    ctl('look-at', bx + 0.5, Y + 1.5, bz + 0.5)
    time.sleep(1)
    clean_shot(shot2)
    click_side(bx, Y, bz)
    wait_ticks(10)
    back = [b for b in ((bx + 1, bz), (bx - 1, bz), (bx, bz + 1), (bx, bz - 1))
            if block(b[0], Y + 1, b[1]) == 'minecraft:gold_block']
    out.append(('stopped, the gold is put back beside the top block', len(back) == 1, f'{back}'))

    # 3. Sneak-clicking after the first corner discards it; the next click starts over.
    cmd(f'fill {x + 2} {Y} {z + 12} {x + 4} {Y} {z + 12} minecraft:oak_planks')
    cmd(f'tp @s {x + 3.5} {Y} {z + 10.5} 0 0')
    time.sleep(1)
    hold('create:super_glue', 1)
    before = glue_areas()
    glue_click(x + 2, Y, z + 12)
    ctl('key', 'shift', 'down')
    wait_ticks(4)
    glue_click(x + 4, Y, z + 12)
    discarded = action_bar()
    ctl('key', 'shift', 'up')
    wait_ticks(4)
    glue_click(x + 4, Y, z + 12)
    out.append(('sneak-clicking discards the selection', glue_areas() == before
                and ('discarded' in discarded or 'abort' in discarded), discarded))
    # 4. The selection needs joined blocks: a gap between them can't be confirmed.
    cmd(f'setblock {x + 3} {Y} {z + 12} minecraft:air')
    glue_click(x + 2, Y, z + 12)
    ctl('look-at-block', x + 4, Y, z + 12, 'up')
    wait_ticks(4)
    apart = action_bar()
    ctl('mouse', 'right', 'click')
    wait_ticks(4)
    out.append(('blocks with a gap between are not glued', glue_areas() == before
                and ('connected' in apart or 'cannot_reach' in apart), apart))
    ctl('key', 'shift', 'down')
    ctl('mouse', 'right', 'click')
    ctl('key', 'shift', 'up')
    wait_ticks(2)

    # 5. Punching a glued box with glue in hand removes it, and breaks nothing.
    cmd(f'setblock {x + 3} {Y} {z + 12} minecraft:oak_planks')
    glue_click(x + 2, Y, z + 12)
    glue_click(x + 3, Y, z + 12)
    glued = glue_areas() - before
    ctl('look-at-block', x + 2, Y, z + 12, 'up')
    wait_ticks(4)
    ctl('mouse', 'left', 'click')
    wait_ticks(6)
    out.append(('punching the glued box removes it, the blocks stay', glued and not (glue_areas() & glued)
                and block(x + 2, Y, z + 12) == 'minecraft:oak_planks', f'{sorted(glued)} {block(x + 2, Y, z + 12)}'))

    # 6. Glue only in the off hand: clicks select nothing; a block placed with it is glued on.
    to_hand_empty()
    cmd('item replace entity @s weapon.offhand with create:super_glue')
    time.sleep(0.5)
    before = glue_areas()
    glue_click(x + 2, Y, z + 12)
    glue_click(x + 3, Y, z + 12)
    out.append(('off hand only: the clicks glue nothing', glue_areas() == before, f'{sorted(glue_areas() - before)}'))
    hold('minecraft:stone', 4)
    glue_click(x + 4, Y, z + 12)
    placed = block(x + 4, Y + 1, z + 12)
    added = glue_areas() - before
    out.append(('off hand: a placed block is glued to the block it went on', placed == 'minecraft:stone'
                and (x + 4, Y, z + 12, x + 4, Y + 1, z + 12) in added, f'{placed} {sorted(added)}'))
    cmd('item replace entity @s weapon.offhand with minecraft:air')

    # 7. A reload keeps the glue, and holding glue outlines it.
    kept = glue_areas()
    reload_world()
    out.append(('after a reload the glue is still there', glue_areas() == kept, f'{len(kept)} areas'))
    hold('create:super_glue', 1)
    cmd(f'tp @s {x + 3.5} {Y + 1} {z + 9.5} 0 30')
    ctl('look-at', x + 3.5, Y + 0.5, z + 12.5)
    wait_ticks(10)
    shot3 = WORK / 'glue_outlines.png'
    clean_shot(shot3)
    out.append(('screenshots (look at them)', shot.exists() and shot2.exists() and shot3.exists(),
                ' '.join(map(str, (shot, shot2, shot3)))))
    return out




def drill_through(x0, row, wall, out, what, shot, ticks=200):
    """Watch the cart in `row` while its leading drill meets the stone at (`wall`, Y + 1): the cart
    waits at the stone (its drill no deeper than Create lets it: the active area 0.65 ahead of the
    drill's centre, plus a tick's motion), the drill breaks it, and the cart goes on."""
    samples = []
    held = None
    for _ in range(ticks // 2):
        wait_ticks(2)
        stone = 'stone' in block(wall, Y + 1, row)
        at = cart_x(x0, row, dx=20)
        samples.append((stone, at))
        if stone and held is None and at is not None and at > wall - 0.8:
            # At the stone: two cart positions a tick apart while the stone stands, then a
            # screenshot side on.
            ctl('tp', wall - 0.5, Y, row - 3.5)
            ctl('look-at', wall - 0.5, Y + 1, row + 0.5)
            first = cart_x(x0, row, dx=20)
            wait_ticks(1)
            second = cart_x(x0, row, dx=20)
            still_there = 'stone' in block(wall, Y + 1, row)
            clean_shot(shot)
            held = (first, second, still_there)
        if not stone and at is not None and at > wall + 0.6:
            break
    standing = [a for s, a in samples if s and a is not None]
    broken = any(not s for s, _ in samples)
    deepest = max(standing) if standing else None
    after = samples[-1][1] if samples else None
    out.append((f'{what}: its drill breaks the stone it runs into', broken,
                f'stone {"gone" if broken else "still there"} after {len(samples) * 2} sampled ticks'))
    # The drill's block is above the cart: at cart X > wall - 0.5 it would be inside the stone.
    waits = (held is not None and held[2] and None not in held[:2] and abs(held[1] - held[0]) < 0.02)
    out.append((f'{what}: the cart waits at the stone while the drill breaks it (no driving into it)',
                deepest is not None and deepest < wall - 0.5 + 0.35 and waits,
                f'deepest cart X {deepest} (stone face at {wall}); at the stone {held}'))
    out.append((f'{what}: the cart goes on once it is broken', broken and after is not None and after > wall,
                f'{after}; {shot}'))
    return after


def check_cart_drill():
    """The player's report: a cart contraption's drill went into the block without drilling. A drill
    leading a cart breaks what it runs into while the cart waits (`BlockBreakingMovementBehaviour`,
    `MinecartController.setStalledExternally`), however the cart moves: pushed by a player walking
    into it, down a slope after a wrench put it back on the rails, off a powered rail, and pushed
    again after the world was reloaded."""
    out = []
    try:
        cart_drill(out)
    except Exception as e:  # noqa: BLE001 - keep what passed before the failure
        out.append(('the checks went on', False, f'error: {e}'))
    return out


def cart_drill(out):
    x, z = 480, 0
    arena(x, z)
    r, s, p, t = z + 2, z + 6, z + 10, z + 14

    def click_rail(bx, row, y=Y):
        ctl('look-at', bx + 0.5, y + 0.06, row + 0.5)
        time.sleep(0.3)
        ctl('mouse', 'right', 'click')
        wait_ticks(4)

    def pick_up(at, row):
        # Earlier checks leave their own cart contraptions in the shared inventory.
        cmd('clear @s create:minecart_contraption')
        wrench_cart(at, row)
        n = count_of('create:minecart_contraption')
        ctl('select', 'create:minecart_contraption')
        time.sleep(0.5)
        return n

    # Row r: a regular assembler the player puts on the rail looking east (its arrow east, so the
    # contraption's front is east), a drill facing east on it, a cart, power: then a walk into it.
    cmd(f'fill {x + 2} {Y} {r} {x + 15} {Y} {r} minecraft:rail[shape=east_west]')
    cmd(f'setblock {x + 1} {Y} {r} minecraft:stone')
    cmd(f'setblock {x + 16} {Y} {r} minecraft:stone')
    ctl('tp', x + 2.5, Y, r + 0.5)
    time.sleep(1)
    hold('create:cart_assembler', 4)
    click_rail(x + 4, r)
    assembler = block(x + 4, Y, r)
    out.append(('the assembler put on the rail looking east points east', 'backwards=true' in assembler, assembler))
    cmd(f'setblock {x + 4} {Y + 1} {r} create:mechanical_drill[facing=east]')
    cmd(f'setblock {x + 10} {Y + 1} {r} minecraft:stone')
    hold('minecraft:minecart', 1)
    ctl('look-at', x + 4.0, Y + 0.3, r + 0.5)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(10)
    ctl('tp', x + 4.5, Y, r - 2.4)
    time.sleep(1)
    hold('minecraft:redstone_block', 4)
    ctl('place', x + 4, Y, r - 1)
    wait_ticks(30)
    taken = block(x + 4, Y + 1, r)
    out.append(('the cart took the drill once the assembler was powered', 'air' in taken, taken))
    walk_into(x + 2.6, r + 0.5, -90)
    end = drill_through(x, r, x + 10, out, 'pushed by walking', WORK / 'cart_drill_pushed.png')
    end = cart_still(x, r) or end

    # Row s: picked up with a wrench and put back at the top of a slope down to the east.
    cmd(f'fill {x + 2} {Y} {s} {x + 4} {Y} {s} minecraft:stone')
    cmd(f'fill {x + 2} {Y + 1} {s} {x + 4} {Y + 1} {s} minecraft:rail[shape=east_west]')
    cmd(f'setblock {x + 5} {Y} {s} minecraft:rail[shape=ascending_west]')
    cmd(f'fill {x + 6} {Y} {s} {x + 15} {Y} {s} minecraft:rail[shape=east_west]')
    cmd(f'setblock {x + 16} {Y} {s} minecraft:stone')
    cmd(f'setblock {x + 11} {Y + 1} {s} minecraft:stone')
    picked = pick_up(end or x + 15, r)
    out.append(('a wrench picks the drill cart up', picked >= 1, f'{picked} items'))
    # Put down on the level rails at the top from the west, looking east (a contraption put down
    # faces the player's way), then a walk sends it over the edge.
    ctl('tp', x + 1.5, Y + 1, s + 0.5)
    time.sleep(1)
    click_rail(x + 3, s, Y + 1)
    cmd(f'setblock {x + 1} {Y} {s} minecraft:stone')
    walk_into(x + 1.6, s + 0.5, -90, y=Y + 1)
    end = drill_through(x, s, x + 11, out, 'put back on a slope', WORK / 'cart_drill_slope.png')
    end = cart_still(x, s) or end

    # Row p: put back on a powered rail beside a block, it sets off east.
    cmd(f'setblock {x + 1} {Y} {p} minecraft:stone')
    cmd(f'setblock {x + 2} {Y - 1} {p} minecraft:redstone_block')
    cmd(f'setblock {x + 2} {Y} {p} minecraft:powered_rail[shape=east_west]')
    cmd(f'fill {x + 3} {Y} {p} {x + 15} {Y} {p} minecraft:rail[shape=east_west]')
    cmd(f'setblock {x + 16} {Y} {p} minecraft:stone')
    cmd(f'setblock {x + 10} {Y + 1} {p} minecraft:stone')
    pick_up(end or x + 15, s)
    ctl('tp', x + 2.5, Y, p - 2 + 0.8)
    time.sleep(1)
    click_rail(x + 2, p)
    end = drill_through(x, p, x + 10, out, 'off a powered rail', WORK / 'cart_drill_powered.png')
    end = cart_still(x, p) or end

    # Row t: put down standing, the world reloaded, then a walk into it.
    cmd(f'fill {x + 2} {Y} {t} {x + 15} {Y} {t} minecraft:rail[shape=east_west]')
    cmd(f'setblock {x + 1} {Y} {t} minecraft:stone')
    cmd(f'setblock {x + 16} {Y} {t} minecraft:stone')
    # Far enough that the walk has ended when it gets there (a walking player still nudges a
    # stalled cart, in Create too).
    cmd(f'setblock {x + 12} {Y + 1} {t} minecraft:stone')
    pick_up(end or x + 15, p)
    ctl('tp', x + 2.5, Y, t + 0.5)
    time.sleep(1)
    click_rail(x + 4, t)
    wait_ticks(20)
    reload_world()
    at = cart_x(x, t)
    if at is not None:
        walk_into(at - 1.6, t + 0.5, -90)
    drill_through(x, t, x + 12, out, 'pushed after a reload', WORK / 'cart_drill_reloaded.png')


CHECKS = {'depot': check_depot, 'chain': check_chain, 'water_wheel': check_water_wheel, 'saw': check_saw, 'encase_crank': check_encase_crank,
          'buckets': check_buckets, 'casing': check_casing, 'burner': check_burner, 'sandpaper': check_sandpaper,
          'wrench_drops': check_wrench_drops, 'belts': check_belts, 'crafters': check_crafters, 'goggles': check_goggles,
          'turntable': check_turntable, 'gauge': check_gauge, 'burner_flint': check_burner_flint,
          'sandpaper_copper': check_sandpaper_copper, 'lava_honey': check_lava_honey, 'viewer': check_viewer,
          'carts': check_carts, 'deployer_down': check_deployer_down, 'survival': check_survival,
          'items': check_items, 'striated': check_striated,
          'contraption_parts': check_contraption_parts, 'contraption_chest': check_contraption_chest,
          'gantry_parts': check_gantry_parts, 'radial_chassis': check_radial_chassis,
          'cart_activator': check_cart_activator, 'furnace_cart': check_furnace_cart,
          'cart_pickup': check_cart_pickup, 'cart_rolls': check_cart_rolls, 'cart_drill': check_cart_drill, 'bearing': check_bearing,
          'bearing_crank': check_bearing_crank, 'speed_controller': check_speed_controller,
          'placement_helpers': check_placement_helpers, 'value_hover': check_value_hover,
          'bearing_user': check_bearing_user, 'bearing_upgrade': check_bearing_upgrade,
          'harvester': check_harvester, 'harvester_upgrade': check_harvester_upgrade,
          'glue': check_glue}


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument('only', nargs='*')
    p.add_argument('--resources', type=Path, default=DEFAULT_RESOURCES)
    p.add_argument('--keep', action='store_true')
    p.add_argument('--old-hmod', type=Path, help='a create.hmod of an older port, for bearing_upgrade')
    args = p.parse_args()
    RESOURCES[0] = args.resources
    OLD_HMOD[0] = args.old_hmod
    xvfb = up(args.resources, 'ingame')
    failed = 0
    try:
        for name, check in CHECKS.items():
            if args.only and name not in args.only:
                continue
            try:
                results = check()
            except Exception as e:  # noqa: BLE001 - a broken check is a failure, keep going
                results = [(name, False, f'error: {e}')]
            for what, ok, detail in results:
                failed += not ok
                print(f"{'PASS' if ok else 'FAIL'} {name}: {what} [{detail}]", flush=True)
    finally:
        if not args.keep:
            ctl('quit', check=False)
            time.sleep(3)
            if xvfb:
                xvfb.terminate()
    sys.exit(1 if failed else 0)


if __name__ == '__main__':
    main()
