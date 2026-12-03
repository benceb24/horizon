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
import shutil
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
WORK = ROOT / '.local' / 'create-ingame'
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


CHECKS = {'depot': check_depot, 'chain': check_chain, 'water_wheel': check_water_wheel, 'saw': check_saw, 'encase_crank': check_encase_crank,
          'buckets': check_buckets}


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument('only', nargs='*')
    p.add_argument('--resources', type=Path, default=DEFAULT_RESOURCES)
    p.add_argument('--keep', action='store_true')
    args = p.parse_args()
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
