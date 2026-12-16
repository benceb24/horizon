#!/usr/bin/env python3
"""Exploratory Create playtest (Q1): what a survival player would try that the checks in
ingame_checks/ don't. Each scene builds a small machine the way a player would (placements and clicks
where the player's input matters, commands for scaffolding), then pokes at it: breaking parts
mid-run, odd orientations, wrong placements, a save and reload, several machines at once.

    python3 tools/create_parity/explore.py                  # every scene
    python3 tools/create_parity/explore.py kinetics belts   # some (scene names or area prefixes)
    python3 tools/create_parity/explore.py --list
    python3 tools/create_parity/explore.py --keep           # leave the game running

Each scene prints `OK|BAD|INFO <scene>: <what> [<detail>]` lines (BAD: differs from Create) and takes
screenshots into $CREATE_EXPLORE_SHOTS (default .local/create-95/playtest/q1-shots). Look at them.
Environment as ingame.py (CREATE_INGAME_DISPLAY, CREATE_INGAME_SOCKET, CREATE_INGAME_WORK).
"""
import argparse
import os
import re
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import ingame_lib as lib  # noqa: E402
from ingame_lib import (Y, action_bar, arena, block, clean_shot, cmd, count_of, ctl, hold, inv_slots,  # noqa: E402
                        nbt, reload_world, to_hand, to_hand_empty, wait_ticks)

SHOTS = Path(os.environ.get('CREATE_EXPLORE_SHOTS',
                            '/home/benceb/workspaces/horizon/.local/create-95/playtest/q1-shots'))
RESULTS = []


def report(scene, ok, what, detail=''):
    tag = {True: 'OK', False: 'BAD', None: 'INFO'}[ok]
    line = f'{tag} {scene}: {what} [{str(detail)[:300]}]'
    print(line, flush=True)
    RESULTS.append(line)


def shot(name, frm=None, at=None, hud=False):
    SHOTS.mkdir(parents=True, exist_ok=True)
    if frm:
        cmd(f'tp @s {frm[0]} {frm[1]} {frm[2]}')
        time.sleep(0.6)
    if at:
        ctl('look-at', *at)
    time.sleep(1.0)
    path = SHOTS / f'{name}.png'
    if hud:
        ctl('screenshot', str(path))
    else:
        clean_shot(path)
    return str(path)


def num(text, key=None):
    """The first number in a `data get` reply (after `key` when given)."""
    if key:
        m = re.search(rf'{key}: (-?[\d.]+)', text)
        return float(m.group(1)) if m else None
    m = re.search(r'data: (-?[\d.]+)', text)
    return float(m.group(1)) if m else None


def speed(x, y, z):
    return num(nbt(x, y, z, 'Speed')) or 0.0


def items_near(x, y, z, r=2.5, item=None):
    """Item entities near a block centre: [(id, count)]."""
    sel = f'@e[type=item,x={x + 0.5},y={y + 0.5},z={z + 0.5},distance=..{r}]'
    out = cmd(f'data get entity {sel} Item')
    found = re.findall(r'count: (\d+), id: "([\w:]+)"', out) or [(c, i) for i, c in re.findall(r'id: "([\w:]+)", count: (\d+)', out)]
    res = [(i, int(c)) for c, i in found]
    if item:
        res = [r_ for r_ in res if r_[0] == item]
    return res


def all_items_near(x, y, z, r=3):
    """Every item entity near a block (one `data get` per entity, by a tag)."""
    out = []
    cmd(f'tag @e[type=item,x={x + 0.5},y={y + 0.5},z={z + 0.5},distance=..{r}] add q1')
    for _ in range(40):
        t = cmd('data get entity @e[tag=q1,limit=1] Item')
        if 'No entity' in t or 'found' in t.lower() and 'has the following' not in t:
            break
        m = re.search(r'id: "([\w:]+)"', t)
        c = re.search(r'count: (\d+)', t)
        if not m:
            break
        out.append((m.group(1), int(c.group(1)) if c else 1))
        cmd('tag @e[tag=q1,limit=1] remove q1')
    cmd('tag @e[tag=q1] remove q1')
    return out


def click_face(x, y, z, face=None, stand=None, sneak=False):
    """A right click on a face of the block at x y z with what is in hand (shift held when `sneak`),
    standing at `stand`. The look reaches the server before the click (F6: placement uses the yaw from
    before the click otherwise)."""
    if stand:
        cmd(f'tp @s {stand[0]} {stand[1]} {stand[2]}')
        time.sleep(0.4)
    ctl('look-at-block', x, y, z, *([face] if face else []))
    time.sleep(0.3)
    if sneak:
        ctl('key', 'shift', 'down')
        time.sleep(0.2)
    ctl('mouse', 'right', 'click')
    if sneak:
        time.sleep(0.2)
        ctl('key', 'shift', 'up')
    wait_ticks(3)


def player_place(item, x, y, z, stand=None, face=None, against=None, sneak=False):
    """The player holds `item` and places it at x y z (clicking `face` of the block `against` when
    given). Returns the placed state."""
    hold(item, 64)
    if against:
        click_face(*against, face=face, stand=stand, sneak=sneak)
    else:
        if stand:
            cmd(f'tp @s {stand[0]} {stand[1]} {stand[2]}')
            time.sleep(0.4)
        ctl('place', x, y, z, *(['--sneak'] if sneak else []), check=False)
    wait_ticks(3)
    return block(x, y, z)


def stand(x, y, z):
    """The player on a barrier at block (x, y-1, z), so a spot in the air holds still."""
    cmd(f'setblock {x} {y - 1} {z} minecraft:barrier')
    cmd(f'tp @s {x + 0.5} {y} {z + 0.5}')
    time.sleep(0.4)


def throw(item, n, at, frm=None):
    """A stack of n `item` dropped onto the point `at` (an item entity there, still): a player's throw is
    vanilla, and scripted throws miss small targets; what matters is what the machine does with it."""
    cmd(f'summon minecraft:item {at[0]} {at[1]} {at[2]} {{Item:{{id:"{item}",count:{n}}},PickupDelay:40,Motion:[0.0,0.0,0.0]}}')
    wait_ticks(10)


def look_click(x, y, z, right=True):
    ctl('look-at', x, y, z)
    time.sleep(0.3)
    ctl('mouse', 'right' if right else 'left', 'click')
    wait_ticks(3)


def screen():
    return ctl('status', check=False).get('screen')


SCENES = {}


def scene(area):
    def deco(fn):
        name = f'{area}_{fn.__name__}'

        def run():
            started = time.time()
            try:
                fn(name)
            except Exception as e:  # noqa: BLE001 - one broken scene doesn't stop the rest
                report(name, False, 'the scene broke', f'error: {e}')
            try:
                lib.settle()
            except Exception as e:  # noqa: BLE001
                report(name, False, 'back to playing after the scene', f'error: {e}')
            print(f'TIME {name} {time.time() - started:.0f}s', flush=True)
        SCENES[name] = run
        return fn
    return deco


# --- Kinetics -------------------------------------------------------------------------------------

@scene('kinetics')
def break_midrun(s):
    """A motor drives a shaft line; the player breaks a middle shaft (survival, by hand) and puts it back."""
    x, z = 1000, 0
    arena(x, z)
    cmd(f'setblock {x + 2} {Y} {z + 4} create:creative_motor[facing=east]')
    for i in range(3, 10):
        cmd(f'setblock {x + i} {Y} {z + 4} create:shaft[axis=x]')
    cmd(f'setblock {x + 10} {Y} {z + 4} create:mechanical_press[facing=east]')
    wait_ticks(10)
    report(s, speed(x + 10, Y, z + 4) != 0, 'the press at the end turns', speed(x + 10, Y, z + 4))
    cmd('gamemode survival')
    cmd('clear @s')
    to_hand_empty()
    cmd(f'tp @s {x + 6.5} {Y} {z + 6.5}')
    time.sleep(0.4)
    ctl('break', x + 6, Y, z + 4, '--timeout', 10, check=False)
    wait_ticks(10)
    report(s, 'air' in block(x + 6, Y, z + 4), 'a survival player breaks the middle shaft by hand', block(x + 6, Y, z + 4))
    report(s, speed(x + 10, Y, z + 4) == 0 and speed(x + 8, Y, z + 4) == 0, 'everything past the gap stops',
           f'press {speed(x + 10, Y, z + 4)} shaft {speed(x + 8, Y, z + 4)}')
    ctl('collect', 4, check=False)
    wait_ticks(5)
    got = count_of('create:shaft')
    report(s, got == 1, 'the broken shaft drops itself and is picked up', got)
    if got:
        to_hand('create:shaft')
        cmd(f'tp @s {x + 6.5} {Y} {z + 6.5}')
        time.sleep(0.3)
        click_face(x + 5, Y, z + 4, 'east')
        wait_ticks(10)
        report(s, 'shaft' in block(x + 6, Y, z + 4) and speed(x + 10, Y, z + 4) != 0,
               'clicking the shaft end with a shaft fills the gap and the press turns again',
               f'{block(x + 6, Y, z + 4)} press {speed(x + 10, Y, z + 4)}')
    cmd('gamemode creative')


@scene('kinetics')
def speed_conflict(s):
    """Two motors face to face on one shaft line, the second placed after the first.

    Create (oracle, scenarios/opposed_motors_break.json and q2.json): the later motor finds the network
    already driven and follows it at the same speed; nothing pops. Turning the follower the other way
    with its value board pops it (GeneratingKineticBlockEntity.applyNewSpeed)."""
    x, z = 1040, 0
    arena(x, z)
    cmd(f'setblock {x + 2} {Y} {z + 4} create:creative_motor[facing=east]{{ScrollValue:16}}')
    for i in range(3, 8):
        cmd(f'setblock {x + i} {Y} {z + 4} create:shaft[axis=x]')
    wait_ticks(5)
    cmd(f'setblock {x + 8} {Y} {z + 4} create:creative_motor[facing=west]{{ScrollValue:16}}')
    wait_ticks(20)
    states = [block(x + i, Y, z + 4) for i in range(2, 9)]
    popped = any('air' in st for st in states)
    speeds = [speed(x + i, Y, z + 4) for i in range(2, 9)]
    report(s, not popped and speeds[0] == 16 and speeds[-1] == 16 and all(v == 16 for v in speeds[1:-1]),
           'a second motor placed facing the first follows the line at 16 rpm; nothing pops (as Create)',
           f'{[st.split("[")[0] for st in states]} speeds {speeds}')
    # Different speeds the same way: also a conflict in Create (only equal speeds may join).
    arena(x, z + 20)
    cmd(f'setblock {x + 2} {Y} {z + 24} create:creative_motor[facing=east]{{ScrollValue:16}}')
    for i in range(3, 8):
        cmd(f'setblock {x + i} {Y} {z + 24} create:shaft[axis=x]')
    cmd(f'setblock {x + 7} {Y} {z + 25} create:cogwheel[axis=x]')
    cmd(f'setblock {x + 7} {Y} {z + 24} create:cogwheel[axis=x]')
    wait_ticks(5)
    # Two cogwheels side by side on parallel axes mesh and must turn opposite: a shaft joining them is a
    # gear conflict.
    cmd(f'setblock {x + 8} {Y} {z + 25} create:shaft[axis=x]')
    cmd(f'setblock {x + 8} {Y} {z + 24} create:shaft[axis=x]')
    cmd(f'setblock {x + 9} {Y} {z + 24} create:gearbox[axis=y]')
    wait_ticks(20)
    report(s, None, 'a meshed cog loop through a gearbox (looks only)',
           [block(x + i, Y, z + 24).split('[')[0] for i in range(2, 10)])
    shot(f'{s}', frm=(x + 5.5, Y + 3, z + 10.5), at=(x + 5, Y, z + 4))


@scene('kinetics')
def overstress(s):
    """A hand crank (8 su capacity at 32 rpm... 256 su) on many presses overstresses; the stressometer and
    goggles show it; removing load recovers."""
    x, z = 1080, 0
    arena(x, z)
    cmd(f'setblock {x + 2} {Y} {z + 4} create:water_wheel[facing=east]')
    cmd(f'fill {x + 3} {Y} {z + 4} {x + 13} {Y} {z + 4} create:shaft[axis=x]')
    cmd(f'setblock {x + 3} {Y} {z + 4} create:stressometer[facing=north]')
    for i in range(4, 14, 2):
        cmd(f'setblock {x + i} {Y + 1} {z + 4} create:mechanical_press[facing=north]')
        cmd(f'setblock {x + i} {Y} {z + 4} create:cogwheel[axis=x]')
        cmd(f'setblock {x + i} {Y + 1} {z + 4} create:cogwheel[axis=x]')
    # A creative motor with ten fans: creative motors have (nearly) infinite capacity.
    cmd(f'setblock {x + 2} {Y} {z + 8} create:creative_motor[facing=east]{{ScrollValue:256}}')
    for i in range(3, 13):
        cmd(f'setblock {x + i} {Y} {z + 8} create:gearbox[axis=y]')
        cmd(f'setblock {x + i} {Y} {z + 7} create:encased_fan[facing=north]')
    wait_ticks(20)
    o = nbt(x + 3, Y, z + 8)
    st = num(o, 'Stress') or 0
    report(s, 'Overstressed: 0b' in o and st >= 10 * 2 * 256 * 0.99,
           'ten fans at 256 rpm on a creative motor: stress 5120 su, not overstressed', o[:200])
    # A hand crank (capacity 8 su per rpm... 256 su at 32 rpm) on eight fans (2 su/rpm each: 512 su).
    cmd(f'setblock {x + 2} {Y} {z + 12} create:hand_crank[facing=west]')
    for i in range(3, 11):
        cmd(f'setblock {x + i} {Y} {z + 12} create:gearbox[axis=y]')
        cmd(f'setblock {x + i} {Y} {z + 11} create:encased_fan[facing=north]')
    to_hand_empty()
    cmd(f'tp @s {x + 1.5} {Y} {z + 13.5}')
    time.sleep(0.3)
    ctl('look-at-block', x + 2, Y, z + 12, 'west')
    ctl('mouse', 'right', 'down')
    time.sleep(1.5)
    o = nbt(x + 5, Y, z + 12)
    ctl('mouse', 'right', 'up')
    report(s, 'Overstressed: 1b' in o, 'a hand crank (256 su) on eight fans (512 su at 32 rpm) overstresses', o[:240])
    # Take fans away while it is held: it recovers.
    for i in range(3, 8):
        cmd(f'setblock {x + i} {Y} {z + 11} minecraft:air')
    ctl('look-at-block', x + 2, Y, z + 12, 'west')
    ctl('mouse', 'right', 'down')
    time.sleep(1.5)
    o = nbt(x + 9, Y, z + 12)
    ctl('mouse', 'right', 'up')
    report(s, 'Overstressed: 0b' in o and (num(o, 'Speed') or 0) != 0,
           'three fans left (192 su): the crank turns them', o[:240])
    shot(s, frm=(x + 7.5, Y + 2, z + 16.5), at=(x + 7, Y, z + 8))


@scene('kinetics')
def reload_running(s):
    """A running water-wheel line, a running belt with items and a bearing mid-turn survive save and quit."""
    x, z = 1120, 0
    arena(x, z)
    cmd(f'fill {x + 3} {Y} {z + 4} {x + 6} {Y} {z + 4} create:shaft[axis=x]')
    cmd(f'setblock {x + 7} {Y} {z + 4} create:speedometer[facing=north]')
    cmd(f'setblock {x + 8} {Y} {z + 4} create:shaft[axis=x]')
    cmd(f'setblock {x + 9} {Y} {z + 4} create:mechanical_bearing[facing=up]')
    cmd(f'setblock {x + 9} {Y} {z + 4} create:mechanical_bearing[facing=east]')
    cmd(f'fill {x + 10} {Y - 1} {z + 3} {x + 10} {Y + 1} {z + 5} minecraft:oak_planks')
    cmd(f'fill {x + 10} {Y - 1} {z + 3} {x + 10} {Y - 1} {z + 5} minecraft:stone')
    cmd(f'setblock {x + 10} {Y} {z + 3} minecraft:stone')
    wait_ticks(5)
    # Glue isn't needed for the single plank in front; turning starts the bearing.
    cmd(f'setblock {x + 2} {Y} {z + 4} create:creative_motor[facing=east]{{ScrollValue:32}}')
    wait_ticks(30)
    before = nbt(x + 9, Y, z + 4)
    report(s, 'oak_planks' not in block(x + 10, Y, z + 4), 'the bearing assembled on a click (planks lifted)',
           before[:200])
    sp_before = speed(x + 7, Y, z + 4)
    reload_world()
    cmd(f'tp @s {x + 9.5} {Y} {z + 10.5}')
    time.sleep(3)
    wait_ticks(40)
    after = nbt(x + 9, Y, z + 4)
    report(s, speed(x + 7, Y, z + 4) == sp_before and sp_before != 0, 'the shaft line runs at the same speed after a reload',
           f'{sp_before} -> {speed(x + 7, Y, z + 4)}')
    report(s, 'HorizonActorAngle' in after and 'oak_planks' not in block(x + 10, Y, z + 4) and not all_items_near(x + 10, Y, z + 4, 4),
           'the bearing still turns its planks after a reload (not dropped, not doubled)',
           f'{after[:200]} block there {block(x + 10, Y, z + 4)}')
    ents = cmd(f'execute if entity @e[type=!player,type=!item,x={x + 10},y={Y},z={z + 4},distance=..3]')
    report(s, None, 'entities near the bearing after reload', ents)
    shot(s, frm=(x + 9.5, Y + 1, z + 10.5), at=(x + 10, Y, z + 4))
    # Stop it with a click: blocks go back.
    to_hand_empty()
    cmd(f'tp @s {x + 9.5} {Y} {z + 1.5}')
    time.sleep(0.4)
    ctl('look-at', x + 9.12, Y + 0.12, z + 4)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(40)
    placed = [block(x + 10, Y + dy, z + dz) for dy in (0, 1) for dz in (3, 4, 5)]
    report(s, 'oak_planks' in block(x + 10, Y, z + 4) and not all_items_near(x + 10, Y, z + 4, 4),
           'a click after the reload stops it: the planks are back in place, nothing dropped',
           f'{[p.split("[")[0] for p in placed]} drops {all_items_near(x + 10, Y, z + 4, 4)}')


@scene('kinetics')
def wrench_running(s):
    """The wrench rotates a running cogwheel and a gearbox; sneak-wrench picks up a running press."""
    x, z = 1160, 0
    arena(x, z)
    cmd(f'setblock {x + 2} {Y} {z + 4} create:creative_motor[facing=east]')
    cmd(f'setblock {x + 3} {Y} {z + 4} create:shaft[axis=x]')
    cmd(f'setblock {x + 4} {Y} {z + 4} create:gearbox[axis=y]')
    cmd(f'setblock {x + 4} {Y} {z + 5} create:shaft[axis=z]')
    cmd(f'setblock {x + 4} {Y} {z + 6} create:mechanical_press[facing=north]')
    wait_ticks(10)
    sp = speed(x + 4, Y, z + 6)
    cmd('gamemode survival')
    cmd('clear @s')
    hold('create:wrench', 1)
    cmd(f'tp @s {x + 6.5} {Y} {z + 6.5}')
    time.sleep(0.3)
    click_face(x + 4, Y, z + 6, 'east')
    wait_ticks(5)
    st = block(x + 4, Y, z + 6)
    report(s, None, 'the wrench on the running press turns it', f'{st} speed {speed(x + 4, Y, z + 6)} (was {sp})')
    click_face(x + 4, Y, z + 6, 'east', sneak=True)
    wait_ticks(5)
    got = count_of('create:mechanical_press')
    report(s, 'air' in block(x + 4, Y, z + 6) and got == 1, 'sneak + wrench picks the running press up into the inventory',
           f'{block(x + 4, Y, z + 6)} got {got}')
    cmd('gamemode creative')


# --- Power ----------------------------------------------------------------------------------------

@scene('power')
def water_wheel_bucket(s):
    """A player places a water wheel against a shaft and pours a bucket of water from above, the way
    players start: does it turn and drive a millstone? Then a large water wheel in a river."""
    x, z = 1200, 0
    arena(x, z)
    cmd(f'fill {x + 3} {Y} {z + 8} {x + 3} {Y} {z + 8} minecraft:stone')
    cmd(f'setblock {x + 3} {Y + 1} {z + 8} create:shaft[axis=x]')
    cmd(f'setblock {x + 4} {Y + 1} {z + 8} create:speedometer[facing=up,axis_along_first=true]')
    wheel = (x + 2, Y + 1, z + 8)
    st = player_place('create:water_wheel', *wheel, stand=(x + 0.5, Y, z + 10.5), against=(x + 3, Y + 1, z + 8), face='west')
    report(s, 'water_wheel' in st, 'the water wheel placed against the shaft end', st)
    cmd(f'setblock {x + 2} {Y + 2} {z + 10} minecraft:stone')
    hold('minecraft:water_bucket', 1)
    stand(x + 2, Y + 3, z + 12)
    ctl('look-at-block', x + 2, Y + 2, z + 10, 'up')
    time.sleep(0.3)
    ctl('use-item', check=False)
    wait_ticks(80)
    report(s, speed(*wheel) != 0 and speed(x + 3, Y + 1, z + 8) != 0,
           'a bucket poured beside the wheel: the water falling past it turns it and its shaft',
           f'wheel {speed(*wheel)} shaft {speed(x + 3, Y + 1, z + 8)} {block(*wheel)}')
    shot(f'{s}_wheel', frm=(x + 0.5, Y + 2, z + 13.5), at=(x + 2.5, Y + 1, z + 8.5))
    # A millstone on a motor: wheat clicked in, flour taken out by hand.
    cmd(f'setblock {x + 4} {Y - 1} {z + 4} create:creative_motor[facing=up]{{ScrollValue:64}}')
    cmd(f'setblock {x + 4} {Y} {z + 4} create:millstone')
    cmd(f'setblock {x + 4} {Y} {z + 6} minecraft:air')
    throw('minecraft:wheat', 16, (x + 4.5, Y + 1.0, z + 4.5), (x + 4, Y + 1, z + 2))
    cmd(f'tp @s {x + 4.5} {Y} {z + 1.5}')
    wait_ticks(20)
    report(s, 'wheat' in nbt(x + 4, Y, z + 4), 'wheat thrown on top goes into the millstone', nbt(x + 4, Y, z + 4)[:200])
    wait_ticks(300)
    to_hand_empty()
    click_face(x + 4, Y, z + 4, 'north')
    wait_ticks(4)
    flour = count_of('create:wheat_flour')
    report(s, flour > 0, 'an empty-hand click takes the flour out', f'{flour} {nbt(x + 4, Y, z + 4)[:160]}')



@scene('power')
def windmill_break(s):
    """A player-built windmill (sails placed by hand, glue-free), assembled, then the bearing broken while
    it turns: in Create the structure disassembles in place first (no lost blocks)."""
    x, z = 1240, 0
    arena(x, z)
    b = (x + 6, Y + 4, z + 10)
    cmd(f'fill {b[0]} {Y} {b[2]} {b[0]} {b[1] - 1} {b[2]} minecraft:stone')
    cmd(f'setblock {b[0]} {b[1]} {b[2]} create:windmill_bearing[facing=north]')
    cmd(f'setblock {b[0]} {b[1]} {b[2] - 1} minecraft:oak_planks')
    for dx, dy in [(1, 0), (2, 0), (-1, 0), (-2, 0), (0, 1), (0, 2), (0, -1), (0, -2)]:
        cmd(f'setblock {b[0] + dx} {b[1] + dy} {b[2] - 1} create:white_sail[facing=north]')
    cmd(f'setblock {b[0]} {b[1]} {b[2] + 1} create:shaft[axis=z]')
    to_hand_empty()
    cmd(f'tp @s {b[0] + 2.5} {b[1]} {b[2] + 1.5}')
    ctl('look-at', b[0] + 1, b[1] + 0.5, b[2] + 0.5)
    ctl('mouse', 'right', 'click')
    wait_ticks(60)
    report(s, speed(b[0], b[1], b[2] + 1) != 0, 'the windmill assembles and turns the shaft behind it',
           speed(b[0], b[1], b[2] + 1))
    shot(f'{s}_turning', frm=(b[0] + 0.5, Y, z + 1.5), at=(b[0] + 0.5, b[1] + 0.5, b[2] - 0.5))
    cmd('gamemode survival')
    cmd(f'tp @s {b[0] + 0.5} {b[1]} {b[2] + 2.5}')
    time.sleep(0.4)
    hold('minecraft:iron_pickaxe', 1)
    ctl('break', *b, '--timeout', 10, check=False)
    wait_ticks(20)
    left = [block(b[0] + dx, b[1] + dy, b[2] - 1) for dx, dy in
            [(0, 0), (1, 0), (2, 0), (-1, 0), (-2, 0), (0, 1), (0, 2), (0, -1), (0, -2)]]
    n = sum(('sail' in t or 'planks' in t) for t in left)
    report(s, n == 9, 'breaking the turning bearing in survival puts all 9 blocks back in the world',
           f'{n}/9 {[t.split("[")[0] for t in left]}')
    ents = cmd(f'execute if entity @e[type=!player,type=!item,x={b[0]},y={b[1]},z={b[2]},distance=..4]')
    report(s, 'fail' in ents.lower() or 'Test failed' in ents, 'no structure entity is left behind', ents)
    cmd('gamemode creative')
    shot(f'{s}_after', frm=(b[0] + 0.5, Y, z + 1.5), at=(b[0] + 0.5, b[1] + 0.5, b[2] - 0.5))


@scene('power')
def steam_player_built(s):
    """A 2x2x2 boiler a player builds: tanks placed by hand, a burner under it with a log, an engine
    placed on the tank side, a shaft; water from a bucket into the tank (does a bucket fill it?)."""
    x, z = 1280, 0
    arena(x, z)
    o = (x + 6, Y, z + 6)
    cmd(f'setblock {o[0]} {Y} {o[2]} create:blaze_burner[blaze=smouldering,facing=north]')
    for dx, dz in ((1, 0), (0, 1), (1, 1)):
        cmd(f'setblock {o[0] + dx} {Y} {o[2] + dz} minecraft:stone')
    cmd(f'fill {o[0]} {Y + 1} {o[2]} {o[0] + 1} {Y + 2} {o[2] + 1} create:fluid_tank')
    st = block(o[0], Y + 1, o[2])
    wait_ticks(5)
    tank = nbt(o[0], Y + 1, o[2])
    report(s, None, 'player-placed tanks join into one tank', f'{st} | {tank[:200]}')
    # Engine on the east side of the tank, shaft beyond it.
    stand(o[0] + 4, Y + 1, o[2])
    eng = player_place('create:steam_engine', o[0] + 2, Y + 1, o[2], against=(o[0] + 1, Y + 1, o[2]), face='east')
    report(s, 'steam_engine' in eng, 'the engine placed on the tank side attaches to it', eng)
    stand(o[0] + 3, Y + 1, o[2] + 2)
    # SteamEngineBlock.getShaftPos: two blocks out from the engine; any axis but the facing's.
    cmd(f'setblock {o[0] + 4} {Y} {o[2]} minecraft:stone')
    sh = player_place('create:shaft', o[0] + 4, Y + 1, o[2], against=(o[0] + 4, Y, o[2]), face='up')
    report(s, None, 'a shaft placed two blocks out from the engine (Create turns it into a powered shaft)', sh)
    # Water: buckets clicked onto the tank.
    # Water: Create's boiler needs a steady inflow (buckets don't count): a pump from a water pool.
    cmd(f'fill {o[0] - 5} {Y} {o[2] - 1} {o[0] - 3} {Y + 1} {o[2] + 1} minecraft:stone')
    # Three sources across the pipe's end: the middle one, which the pipe drains, refills (vanilla).
    cmd(f'fill {o[0] - 3} {Y + 1} {o[2] - 1} {o[0] - 3} {Y + 1} {o[2] + 1} minecraft:water')
    cmd(f'setblock {o[0] - 2} {Y + 1} {o[2]} create:fluid_pipe[east=true,west=true,north=false,south=false,up=false,down=false]')
    cmd(f'setblock {o[0] - 1} {Y + 1} {o[2]} create:mechanical_pump[facing=east]')
    cmd(f'setblock {o[0] - 1} {Y + 2} {o[2]} create:cogwheel[axis=x]')
    cmd(f'setblock {o[0] - 2} {Y + 2} {o[2]} create:creative_motor[facing=east]{{ScrollValue:64}}')
    wait_ticks(40)
    tank = nbt(o[0], Y + 1, o[2])
    report(s, None, 'a pump feeds the boiler water', tank[:240])
    hold('minecraft:oak_log', 16)
    click_face(o[0], Y, o[2], 'north', stand=(o[0] + 0.5, Y, o[2] - 1.5))
    wait_ticks(5)
    burner = block(o[0], Y, o[2])
    report(s, 'kindled' in burner, 'a log fed to the burner kindles it', burner)
    wait_ticks(100)
    shaft_speed = speed(o[0] + 4, Y + 1, o[2])
    report(s, shaft_speed != 0, 'the engine turns its shaft (1 burner, 1 engine, pumped water)',
           f'{shaft_speed} | {nbt(o[0], Y + 1, o[2], "Boiler")[:200]}')
    shot(s, frm=(o[0] + 5.5, Y + 2, o[2] + 5.5), at=(o[0] + 1, Y + 1, o[2]))


# --- Processing -----------------------------------------------------------------------------------

@scene('processing')
def crushing_throw(s):
    """Crushing wheels turned by a motor; the player throws raw ores in from above."""
    x, z = 1320, 0
    arena(x, z)
    cmd(f'fill {x + 3} {Y} {z + 4} {x + 6} {Y} {z + 6} minecraft:stone')
    cmd(f'setblock {x + 4} {Y + 1} {z + 5} create:crushing_wheel[axis=z]')
    cmd(f'setblock {x + 6} {Y + 1} {z + 5} create:crushing_wheel[axis=z]')
    cmd(f'fill {x + 4} {Y + 1} {z + 3} {x + 4} {Y + 1} {z + 4} create:shaft[axis=z]')
    cmd(f'setblock {x + 4} {Y + 1} {z + 2} create:creative_motor[facing=south]{{ScrollValue:-64}}')
    cmd(f'fill {x + 6} {Y + 1} {z + 3} {x + 6} {Y + 1} {z + 4} create:shaft[axis=z]')
    cmd(f'setblock {x + 6} {Y + 1} {z + 2} create:creative_motor[facing=south]{{ScrollValue:64}}')
    cmd(f'fill {x + 5} {Y} {z + 5} {x + 5} {Y} {z + 5} minecraft:air')
    cmd(f'setblock {x + 5} {Y - 1} {z + 5} minecraft:hopper')
    cmd(f'setblock {x + 5} {Y - 2} {z + 5} minecraft:chest')
    wait_ticks(10)
    report(s, 'facing=down' in block(x + 5, Y + 1, z + 5), 'wheels turning inward at the top make a downward controller', f'{speed(x + 4, Y + 1, z + 5)} {speed(x + 6, Y + 1, z + 5)} '
           f'{block(x + 5, Y + 1, z + 5)}')
    throw('create:raw_zinc', 8, (x + 5.5, Y + 1.9, z + 5.5), (x + 5, Y + 3, z + 8))
    cmd(f'tp @s {x + 5.5} {Y} {z + 10.5}')
    wait_ticks(30)
    report(s, None, 'items around the wheels 30 ticks after the throw', all_items_near(x + 5, Y + 1, z + 5, 4))
    wait_ticks(170)
    report(s, None, 'the wheel holding the stack after 200 ticks', nbt(x + 4, Y + 1, z + 5, 'Crush')[:300])
    wait_ticks(200)  # raw ores take 250 ticks to crush, faster per tick for a stack
    report(s, None, 'raw or crushed zinc the player picked up', f'{count_of("create:raw_zinc")} {count_of("create:crushed_raw_zinc")}')
    chest = nbt(x + 5, Y - 2, z + 5, 'Items')
    report(s, None, 'hopper under the gap; items within 8 blocks', f'{nbt(x + 5, Y - 1, z + 5, "Items")} {all_items_near(x + 5, Y, z + 5, 8)}')
    report(s, None, 'items left around the wheels and the controller', f'{all_items_near(x + 5, Y + 1, z + 5, 4)} {nbt(x + 5, Y + 1, z + 5)[:200]}')
    report(s, 'crushed_raw_zinc' in chest, 'raw zinc thrown on the turning wheels falls through crushed', chest[:200])
    shot(s, frm=(x + 5.5, Y + 3, z + 10.5), at=(x + 5, Y + 1, z + 5))


@scene('processing')
def basin_reload(s):
    """Brass in a heated basin under a mixer; the game is saved and reloaded mid-mix."""
    x, z = 1360, 0
    arena(x, z)
    cmd(f'setblock {x + 4} {Y} {z + 4} create:blaze_burner[blaze=kindled,facing=north]{{fuelLevel:1,burnTimeRemaining:20000}}')
    cmd(f'setblock {x + 4} {Y + 1} {z + 4} create:basin')
    cmd(f'setblock {x + 4} {Y + 3} {z + 4} create:mechanical_mixer')
    cmd(f'setblock {x + 3} {Y + 3} {z + 4} create:cogwheel[axis=y]')
    cmd(f'setblock {x + 3} {Y + 2} {z + 4} create:creative_motor[facing=up]{{ScrollValue:64}}')
    cmd(f'setblock {x + 5} {Y + 1} {z + 4} minecraft:stone')
    for item in ('minecraft:copper_ingot', 'create:zinc_ingot'):
        for _ in range(3):
            throw(item, 4, (x + 4.5, Y + 1.5, z + 4.5), (x + 5, Y + 2, z + 4))
            if item.split(':')[1] in nbt(x + 4, Y + 1, z + 4):
                break
            cmd(f'kill @e[type=item,distance=..6]')
    b = nbt(x + 4, Y + 1, z + 4)
    report(s, 'zinc' in b and 'copper' in b, 'ingots thrown in from beside go into the basin (the mixer over it)', b[:200])
    report(s, None, 'mixer and burner', f'{nbt(x + 4, Y + 3, z + 4)[:200]} | {block(x + 4, Y, z + 4)}')
    wait_ticks(20)
    reload_world()
    cmd(f'tp @s {x + 6.5} {Y} {z + 6.5}')
    time.sleep(2)
    wait_ticks(300)
    b = nbt(x + 4, Y + 1, z + 4)
    # Create's recipe gives 2 brass per copper + zinc: 4 + 4 make 8.
    report(s, 'brass_ingot' in b and 'count: 8' in b.split('brass_ingot')[0][-40:] + b.split('brass_ingot')[1][:40],
           'after a reload mid-mix the basin finishes: 8 brass (2 a pair), no lost or doubled items', b[:300])
    shot(s, frm=(x + 6.5, Y + 2, z + 7.5), at=(x + 4, Y + 1, z + 4))


@scene('processing')
def saw_and_drill(s):
    """A saw cutting logs on a belt; a drill on a piston mining a wall; a saw cutting a tree."""
    x, z = 1400, 0
    arena(x, z)
    # A sideways saw turns about its facing, its shaft behind it (SawBlock).
    cmd(f'setblock {x + 3} {Y} {z + 4} create:mechanical_saw[facing=east,axis_along_first=false]')
    cmd(f'setblock {x + 2} {Y} {z + 4} create:creative_motor[facing=east]')
    wait_ticks(5)
    report(s, None, 'saw state and speed', f'{block(x + 3, Y, z + 4)} {speed(x + 3, Y, z + 4)}')
    for dy in range(0, 5):
        cmd(f'setblock {x + 4} {Y + dy} {z + 4} minecraft:oak_log')
    for dy in range(3, 6):
        for dx in (-1, 0, 1):
            cmd(f'setblock {x + 4 + dx} {Y + dy} {z + 3} minecraft:oak_leaves[persistent=true]')
    wait_ticks(240)
    logs = [block(x + 4, Y + dy, z + 4) for dy in range(5)]
    drops = all_items_near(x + 4, Y, z + 4, 6)
    report(s, all('air' in t for t in logs), 'a saw facing a tree trunk fells the whole tree', [t.split('[')[0] for t in logs])
    report(s, None, 'drops after felling', drops)
    # Drill on a block
    cmd(f'setblock {x + 2} {Y} {z + 8} create:creative_motor[facing=east]')
    cmd(f'setblock {x + 3} {Y} {z + 8} create:mechanical_drill[facing=east]')
    cmd(f'setblock {x + 4} {Y} {z + 8} minecraft:stone')
    wait_ticks(100)
    report(s, 'air' in block(x + 4, Y, z + 8), 'a drill at 16 rpm mines the stone in front of it within 5 s',
           f'{block(x + 4, Y, z + 8)} drill speed {speed(x + 3, Y, z + 8)} drops {all_items_near(x + 4, Y, z + 8, 2)}')
    shot(s, frm=(x + 6.5, Y + 2, z + 11.5), at=(x + 3, Y, z + 6))


# --- Fan processing -------------------------------------------------------------------------------

@scene('fan')
def thrown_items(s):
    """Items thrown into a fan's air stream through lava, fire and soul fire (not on depots)."""
    x, z = 1440, 0
    arena(x, z)
    out = {}
    for row, (src, inp, want) in enumerate([('create:blaze_burner[blaze=kindled]{fuelLevel:1,burnTimeRemaining:20000}', 'minecraft:iron_ore', 'iron_ingot'),
                                            ('minecraft:campfire[lit=true]', 'minecraft:beef', 'cooked_beef'),
                                            ('minecraft:soul_campfire[lit=true]', 'minecraft:potato', 'poisonous_potato')]):
        zz = z + 2 + row * 6
        cmd(f'setblock {x + 2} {Y} {zz} create:creative_motor[facing=east]')
        cmd(f'setblock {x + 3} {Y} {zz} create:encased_fan[facing=east]')
        base = 'minecraft:soul_sand' if 'soul' in src else 'minecraft:netherrack'
        cmd(f'setblock {x + 4} {Y - 1} {zz} {base}')
        cmd(f'setblock {x + 4} {Y} {zz} {src}')
        cmd(f'fill {x + 5} {Y} {zz - 1} {x + 9} {Y + 2} {zz - 1} minecraft:glass')
        cmd(f'fill {x + 5} {Y} {zz + 1} {x + 9} {Y + 2} {zz + 1} minecraft:glass')
        cmd(f'fill {x + 10} {Y} {zz} {x + 10} {Y + 2} {zz} minecraft:glass')
        wait_ticks(5)
        throw(inp, 4, (x + 6.5, Y + 0.6, zz + 0.5))
        out[want] = (x + 6, zz)
        cmd(f'tp @s {x + 6.5} {Y} {zz + 3.5}')
        wait_ticks(10)
        report(s, None, f'thrown {inp}: items 10 ticks later', all_items_near(x + 7, Y, zz, 3.5))
    wait_ticks(300)
    for want, (ix, zz) in out.items():
        got = all_items_near(ix + 2, Y, zz, 2.8)
        report(s, any(want in i for i, _ in got), f'thrown items in the air stream become {want}', got)
    shot(s, frm=(x + 7.5, Y + 4, z + 15.5), at=(x + 6, Y, z + 6))


# --- Belts and logistics --------------------------------------------------------------------------

@scene('belts')
def player_belt_line(s):
    """A belt laid with the connector between two player-placed shafts (one diagonal-up attempt),
    items dropped on it run into a funnel and a chest; the belt is broken mid-run with items on it."""
    x, z = 1480, 0
    arena(x, z)
    cmd(f'setblock {x + 3} {Y} {z + 5} create:shaft[axis=z]')
    hold('create:belt_connector', 4)
    cmd('gamemode survival')
    cmd(f'setblock {x + 11} {Y} {z + 5} create:shaft[axis=z]')
    click_face(x + 3, Y, z + 5, 'south', stand=(x + 3.5, Y, z + 7.5))
    click_face(x + 11, Y, z + 5, 'south', stand=(x + 10.5, Y, z + 7.5))
    wait_ticks(5)
    belt = [block(x + i, Y, z + 5) for i in range(3, 12)]
    report(s, all('belt' in b for b in belt), 'a survival player lays an 9-long belt with the connector',
           f'{[b.split("[")[0] for b in belt]} connectors left {count_of("create:belt_connector")}')
    cmd('gamemode creative')
    cmd(f'setblock {x + 3} {Y} {z + 4} create:creative_motor[facing=south]')
    wait_ticks(5)
    report(s, None, 'belt speed', nbt(x + 3, Y, z + 5)[:160])
    # A funnel at the end into a chest.
    cmd(f'setblock {x + 13} {Y} {z + 5} minecraft:chest')
    cmd(f'setblock {x + 12} {Y} {z + 5} create:andesite_funnel[facing=west]')
    cmd(f'setblock {x + 1} {Y} {z + 5} minecraft:chest')
    cmd(f'setblock {x + 2} {Y} {z + 5} create:andesite_funnel[facing=east]')
    cmd('gamemode creative')
    throw('minecraft:cobblestone', 32, (x + 7.5, Y + 0.9, z + 5.5), (x + 7, Y + 1, z + 8))
    cmd(f'tp @s {x + 7.5} {Y} {z + 12.5}')
    wait_ticks(20)
    report(s, None, 'items near the belt 20 ticks after the throw; cobblestone in the inventory',
           f'{all_items_near(x + 7, Y, z + 5, 7)} {count_of("minecraft:cobblestone")}')
    wait_ticks(180)
    chest = nbt(x + 13, Y, z + 5, 'Items') + ' | ' + nbt(x + 1, Y, z + 5, 'Items')
    report(s, 'cobblestone' in chest and 'count: 32' in chest, 'a stack dropped on the belt runs into the funnel and chest (all 32)', chest[:200])
    # Items on it, then break a middle segment: Create drops the items and the whole belt breaks into
    # connectors.
    throw('minecraft:cobblestone', 16, (x + 7.5, Y + 0.9, z + 5.5), (x + 7, Y + 1, z + 8))
    cmd('gamemode survival')
    cmd(f'tp @s {x + 7.5} {Y} {z + 7.5}')
    hold('minecraft:iron_pickaxe', 1)
    ctl('break', x + 7, Y, z + 5, '--timeout', 10, check=False)
    wait_ticks(10)
    belt = [block(x + i, Y, z + 5) for i in range(4, 11)]
    report(s, not any('belt' in b for b in belt), 'breaking a middle segment removes the whole belt (Create)',
           [b.split('[')[0] for b in belt])
    drops = all_items_near(x + 7, Y, z + 5, 7)
    report(s, any('belt_connector' in i for i, _ in drops) and any('cobblestone' in i for i, _ in drops),
           'it drops the belt connectors and the items that were on it', drops)
    cmd('gamemode creative')
    shot(s, frm=(x + 7.5, Y + 3, z + 10.5), at=(x + 7, Y, z + 5))


@scene('belts')
def ejector_target(s):
    """A weighted ejector whose target the player picks with the ejector item (click the target block,
    then place), launching items onto a depot 4 blocks away."""
    x, z = 1520, 0
    arena(x, z)
    cmd(f'setblock {x + 4} {Y - 1} {z + 4} create:creative_motor[facing=up]')
    cmd(f'setblock {x + 4} {Y + 0} {z + 10} create:depot')
    hold('create:weighted_ejector', 1)
    click_face(x + 4, Y, z + 10, 'up', stand=(x + 4.5, Y, z + 7.5), sneak=True)
    wait_ticks(3)
    bar = action_bar()
    cmd(f'setblock {x + 4} {Y - 1} {z + 4} minecraft:stone')
    click_face(x + 4, Y - 1, z + 4, 'up', stand=(x + 4.5, Y, z + 1.5))
    st = block(x + 4, Y, z + 4)
    axis_x = 'facing=north' in st or 'facing=south' in st
    if axis_x:
        cmd(f'setblock {x + 3} {Y} {z + 4} create:creative_motor[facing=east]{{ScrollValue:64}}')
    else:
        cmd(f'setblock {x + 4} {Y} {z + 3} create:creative_motor[facing=south]{{ScrollValue:64}}')
    wait_ticks(80)  # it takes items only once wound up (CHARGED), as Create's
    wait_ticks(5)
    ej = block(x + 4, Y, z + 4)
    report(s, 'weighted_ejector' in ej, 'the ejector placed after picking a target', f'{ej} {bar}')
    report(s, None, 'ejector data', nbt(x + 4, Y, z + 4)[:250])
    hold('minecraft:iron_ingot', 8)
    click_face(x + 4, Y, z + 4, 'up', stand=(x + 4.5, Y + 1, z + 1.5))
    wait_ticks(5)
    report(s, None, 'ejector right after the click', nbt(x + 4, Y, z + 4)[-250:])
    wait_ticks(120)
    d = nbt(x + 4, Y, z + 10)
    report(s, 'iron_ingot' in d, 'items put on the ejector land on the target depot', d[:200])
    shot(s, frm=(x + 8.5, Y + 2, z + 7.5), at=(x + 4, Y, z + 7))


@scene('belts')
def arm_targets(s):
    """A mechanical arm: the player selects a chest (input) and a depot (output) with the arm item
    before placing it; it moves items over."""
    x, z = 1560, 0
    arena(x, z)
    cmd(f'setblock {x + 3} {Y} {z + 6} create:depot{{Items:[{{Slot:0b,id:"minecraft:iron_ingot",count:10}}]}}')
    cmd(f'setblock {x + 7} {Y} {z + 6} create:depot')
    hold('create:mechanical_arm', 1)
    click_face(x + 3, Y, z + 6, 'north', stand=(x + 3.5, Y, z + 3.5))
    wait_ticks(2)
    sc = screen()
    bar0 = action_bar()
    report(s, sc in (None, 'playing'), 'a click on the input depot with the arm item selects it', f'{sc} {bar0}')
    if sc not in (None, 'playing'):
        ctl('close', check=False)
        time.sleep(0.4)
    click_face(x + 7, Y, z + 6, 'north', stand=(x + 7.5, Y, z + 3.5))
    wait_ticks(2)
    click_face(x + 7, Y, z + 6, 'north')  # a second click turns it into an output (Create: cycleMode)
    wait_ticks(2)
    bar = action_bar()
    cmd(f'setblock {x + 5} {Y - 1} {z + 6} minecraft:stone')
    click_face(x + 5, Y - 1, z + 6, 'up', stand=(x + 5.5, Y, z + 3.5))
    # The arm is a small cog (no shaft): a cogwheel beside it on a motor.
    cmd(f'setblock {x + 5} {Y} {z + 7} create:cogwheel[axis=y]')
    cmd(f'setblock {x + 5} {Y - 1} {z + 7} create:creative_motor[facing=up]{{ScrollValue:64}}')
    wait_ticks(5)
    report(s, 'mechanical_arm' in block(x + 5, Y, z + 6), 'the arm placed after selecting targets', f'{bar} {nbt(x + 5, Y, z + 6)[:200]}')
    wait_ticks(300)
    d = nbt(x + 7, Y, z + 6)
    c = nbt(x + 3, Y, z + 6, 'Items')
    report(s, 'iron_ingot' in d, 'the arm moves ingots from one depot to the other', f'out {d[:150]} in {c[:100]}')
    report(s, None, 'the arm after 300 ticks', nbt(x + 5, Y, z + 6)[:600])
    shot(f'{s}_arm', frm=(x + 5.5, Y + 2, z + 2.5), at=(x + 5, Y, z + 6))
    shot(s, frm=(x + 5.5, Y + 2, z + 10.5), at=(x + 5, Y, z + 6))


@scene('belts')
def chute_and_vault(s):
    """Items dropped into a chute stack fall into an item vault a player assembled from 4 blocks; a
    smart chute with a filter lets only iron through."""
    x, z = 1600, 0
    arena(x, z)
    o = (x + 5, Y, z + 6)
    for dx in (0, 1):
        for dz in (0, 1):
            cmd(f'setblock {o[0] + dx} {Y} {o[2] + dz} create:item_vault')
    wait_ticks(5)
    v = nbt(*o)
    report(s, None, 'four vault blocks join (controller data)', v[:200])
    cmd(f'setblock {o[0]} {Y + 1} {o[2]} create:chute')
    cmd(f'setblock {o[0]} {Y + 2} {o[2]} create:chute')
    hold('minecraft:iron_ingot', 64)
    cmd(f'tp @s {o[0] + 0.5} {Y + 5} {o[2] + 0.5}')
    ctl('look', 0, 90)
    time.sleep(0.3)
    ctl('drop', 'all')
    wait_ticks(80)
    vt = nbt(*o)
    report(s, 'iron_ingot' in vt, 'a stack dropped into a chute ends in the vault under it', vt[:200])
    # Break one vault block in survival: Create keeps items in the rest (vault splits).
    cmd('gamemode survival')
    hold('minecraft:iron_pickaxe', 1)
    cmd(f'tp @s {o[0] + 3.5} {Y} {o[2] + 1.5}')
    ctl('break', o[0] + 1, Y, o[2] + 1, '--timeout', 10, check=False)
    wait_ticks(10)
    left = nbt(*o)
    drops = all_items_near(o[0] + 1, Y, o[2] + 1, 4)
    report(s, None, 'breaking one of four vault blocks: what stays and what drops', f'{left[:200]} drops {drops}')
    cmd('gamemode creative')


# --- Contraptions ---------------------------------------------------------------------------------

@scene('contraptions')
def bearing_chest_reload(s):
    """A bearing turning a glued chest full of items and a furnace; saved and reloaded mid-turn, then
    stopped: the chest keeps its items, nothing is doubled or dropped."""
    x, z = 1680, 0
    arena(x, z)
    cmd(f'setblock {x + 4} {Y + 1} {z + 6} create:mechanical_bearing[facing=up]')
    cmd(f'setblock {x + 4} {Y + 2} {z + 6} minecraft:chest{{Items:[{{Slot:0b,id:"minecraft:diamond",count:17}},{{Slot:5b,id:"minecraft:iron_ingot",count:64}}]}}')
    cmd(f'setblock {x + 5} {Y + 2} {z + 6} minecraft:oak_planks')
    cmd(f'setblock {x + 3} {Y + 2} {z + 6} minecraft:oak_planks')
    wait_ticks(3)
    # Turning starts it (Create assembles a bearing when its speed changes).
    cmd(f'setblock {x + 4} {Y} {z + 6} create:creative_motor[facing=up]{{ScrollValue:8}}')
    wait_ticks(40)
    lifted = 'chest' not in block(x + 4, Y + 2, z + 6)
    report(s, lifted and not all_items_near(x + 4, Y + 2, z + 6, 5), 'turning assembles the bearing with the chest on it, nothing dropped',
           f'{block(x + 4, Y + 2, z + 6)} drops {all_items_near(x + 4, Y + 2, z + 6, 5)}')
    shot(f'{s}_turning', frm=(x + 4.5, Y + 1, z + 1.5), at=(x + 4.5, Y + 2, z + 6.5))
    reload_world()
    cmd(f'tp @s {x + 4.5} {Y} {z + 2.5}')
    time.sleep(3)
    wait_ticks(30)
    report(s, 'chest' not in block(x + 4, Y + 2, z + 6) and not all_items_near(x + 4, Y + 2, z + 6, 5),
           'after the reload it is still assembled (turning), nothing dropped',
           f'drops {all_items_near(x + 4, Y + 2, z + 6, 5)} {nbt(x + 4, Y + 1, z + 6)[:160]}')
    shot(f'{s}_after_reload', frm=(x + 4.5, Y + 1, z + 1.5), at=(x + 4.5, Y + 2, z + 6.5))
    # Stopping the motor stops it; Create keeps it assembled until clicked. A click takes it apart.
    to_hand_empty()
    cmd(f'tp @s {x + 4.5} {Y} {z + 3.5}')
    time.sleep(0.4)
    ctl('look-at', x + 4.12, Y + 1.12, z + 6)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(60)
    items = nbt(x + 4, Y + 2, z + 6, 'Items')
    report(s, 'count: 17' in items and 'count: 64' in items, 'stopped after a reload: the chest is back with 17 diamonds and 64 iron',
           f'{block(x + 4, Y + 2, z + 6)} {items[:200]}')
    drops = all_items_near(x + 4, Y + 2, z + 6, 5)
    report(s, not drops, 'nothing dropped around it', drops)


@scene('contraptions')
def chest_dup_lever(s):
    """The suite's bearing scene (clutch held by a lever, slime block, chest with 5 diamonds): the lever
    starts it. Does assembling drop the chest's diamonds while the carried chest keeps them?"""
    from ingame_checks.base import bearing_scene
    x, z = 1700, 40
    arena(x, z)
    c = bearing_scene(x, z, 4)
    ctl('tp', c[0] + 2.5, Y, c[1] + 0.5)
    time.sleep(1)
    lib.flip_lever(c[0] + 1, Y + 1, c[1])
    wait_ticks(30)
    drops = all_items_near(c[0], Y + 4, c[1], 6)
    report(s, 'chest' not in block(c[0], Y + 4, c[1]) and not drops, 'assembled by the lever: the chest is carried and nothing dropped',
           f'{block(c[0], Y + 4, c[1])} drops {drops}')
    lib.flip_lever(c[0] + 1, Y + 1, c[1])
    wait_ticks(60)
    items = nbt(c[0], Y + 4, c[1], 'Items')
    drops = all_items_near(c[0], Y + 4, c[1], 6)
    report(s, 'count: 5' in items and not drops, 'stopped: the chest is back with its 5 diamonds and none lie around',
           f'{items[:120]} drops {drops}')


# --- Fluids ---------------------------------------------------------------------------------------

@scene('fluids')
def spout_drain(s):
    """Buckets clicked into an item drain; a spout fills bottles on a depot from the drain via a pump."""
    x, z = 1720, 0
    arena(x, z)
    cmd(f'setblock {x + 3} {Y} {z + 6} create:item_drain')
    hold('minecraft:water_bucket', 1)
    cmd(f'tp @s {x + 3.5} {Y + 1} {z + 8.5}')
    time.sleep(0.3)
    click_face(x + 3, Y, z + 6, 'up')
    wait_ticks(10)
    report(s, 'water' in nbt(x + 3, Y, z + 6) and count_of('minecraft:bucket') >= 1,
           'a water bucket clicked on an item drain empties into it', nbt(x + 3, Y, z + 6)[:200])
    cmd(f'setblock {x + 4} {Y} {z + 6} create:mechanical_pump[facing=east]')
    cmd(f'setblock {x + 4} {Y + 1} {z + 6} create:cogwheel[axis=x]')
    cmd(f'setblock {x + 3} {Y + 1} {z + 6} create:creative_motor[facing=east]')
    cmd(f'setblock {x + 5} {Y} {z + 6} create:fluid_pipe[east=true,west=true,north=false,south=false,up=false,down=false]')
    cmd(f'setblock {x + 6} {Y} {z + 6} create:fluid_pipe[west=true,down=true,east=false,north=false,south=false,up=true]')
    cmd(f'setblock {x + 6} {Y + 1} {z + 6} create:fluid_pipe[down=true,east=true,west=false,north=false,south=false,up=false]')
    cmd(f'setblock {x + 7} {Y + 1} {z + 6} create:spout')
    cmd(f'setblock {x + 7} {Y - 1} {z + 6} create:depot')
    cmd(f'setblock {x + 7} {Y} {z + 6} minecraft:air')
    cmd(f'setblock {x + 7} {Y - 1} {z + 6} minecraft:stone')
    cmd(f'setblock {x + 7} {Y} {z + 6} create:depot')
    cmd(f'setblock {x + 7} {Y + 2} {z + 6} create:spout')
    cmd(f'setblock {x + 7} {Y + 1} {z + 6} minecraft:air')
    cmd(f'setblock {x + 6} {Y + 2} {z + 6} create:fluid_pipe[down=true,east=true,west=false,north=false,south=false,up=false]')
    cmd(f'setblock {x + 6} {Y + 1} {z + 6} create:fluid_pipe[down=true,up=true,east=false,west=false,north=false,south=false]')
    hold('minecraft:glass_bottle', 1)
    cmd(f'tp @s {x + 7.5} {Y} {z + 8.5}')
    time.sleep(0.3)
    click_face(x + 7, Y, z + 6, 'up')
    wait_ticks(100)
    d = nbt(x + 7, Y, z + 6)
    report(s, 'potion' in d, 'the spout fills a bottle on the depot with water from the drain', d[:200])
    shot(s, frm=(x + 5.5, Y + 2, z + 10.5), at=(x + 5, Y, z + 6))


@scene('fluids')
def hose_lake(s):
    """A hose pulley over a 5x5x3 lake (75 sources) drains it through a pump into a tank."""
    x, z = 1760, 0
    arena(x, z)
    cmd(f'fill {x + 2} {Y - 5} {z + 2} {x + 8} {Y - 1} {z + 8} minecraft:stone')
    cmd(f'fill {x + 3} {Y - 4} {z + 3} {x + 7} {Y - 2} {z + 7} minecraft:water')
    cmd(f'setblock {x + 5} {Y - 1} {z + 5} minecraft:air')
    # Hose facing north: its shaft only on its clockwise side (east), as HosePulleyBlock.
    cmd(f'setblock {x + 5} {Y} {z + 5} create:hose_pulley[facing=north]')
    cmd(f'setblock {x + 6} {Y} {z + 5} create:creative_motor[facing=west]{{ScrollValue:64}}')
    # Its fluid side is west (the RCON scenario hose.json's layout): pump facing west, cog over it, tank.
    cmd(f'setblock {x + 4} {Y} {z + 5} create:mechanical_pump[facing=west]')
    cmd(f'setblock {x + 4} {Y + 1} {z + 5} create:cogwheel[axis=x]')
    cmd(f'setblock {x + 3} {Y + 1} {z + 5} create:creative_motor[facing=east]{{ScrollValue:64}}')
    cmd(f'fill {x + 2} {Y} {z + 4} {x + 3} {Y + 2} {z + 6} minecraft:air')
    cmd(f'setblock {x + 3} {Y + 1} {z + 5} create:creative_motor[facing=east]{{ScrollValue:64}}')
    cmd(f'fill {x + 3} {Y} {z + 5} {x + 3} {Y} {z + 5} create:fluid_tank')
    cmd(f'fill {x + 2} {Y} {z + 5} {x + 2} {Y + 2} {z + 5} create:fluid_tank')

    def water_left():
        # Sources only: a source taken leaves flowing water behind, which would still count.
        r = cmd(f'execute store result score @s q1 run clone {x + 3} {Y - 4} {z + 3} {x + 7} {Y - 2} {z + 7} {x + 3} {Y - 4} {z + 3} filtered minecraft:water[level=0] force')
        m = re.search(r'(\d+) block', r)
        if m:
            return int(m.group(1))
        return 0 if re.search(r'no blocks|0 blocks', r, re.I) else -1

    def in_tanks():
        cells = [(x + 3, Y, z + 5)] + [(x + 2, Y + dy, z + 5) for dy in range(3)]
        return sum(int(a) for c in cells for a in re.findall(r'amount: (\d+)', nbt(*c)))
    # A lake with sources side by side makes new sources (vanilla), so it would never run dry.
    cmd('gamerule water_source_conversion false')
    left = water_left()
    tried = []
    # A west-facing motor at -64 turns the hose 64 (lowering); try that first.
    for hose_rpm in (-64, 64):
        for pump_rpm in (64, -64):
            # Replacing a motor with the same block state only swaps its data and the network never
            # re-solves (a player can't do that either): take both motors away first, then put them back.
            cmd(f'setblock {x + 6} {Y} {z + 5} minecraft:air')
            cmd(f'setblock {x + 3} {Y + 1} {z + 5} minecraft:air')
            wait_ticks(3)
            cmd(f'setblock {x + 6} {Y} {z + 5} create:creative_motor[facing=west]{{ScrollValue:{hose_rpm}}}')
            cmd(f'setblock {x + 3} {Y + 1} {z + 5} create:creative_motor[facing=east]{{ScrollValue:{pump_rpm}}}')
            wait_ticks(200)
            left = water_left()
            tried.append((hose_rpm, pump_rpm, left, in_tanks()))
            if 0 <= left < 75 or in_tanks() > 0:
                break
        if 0 <= left < 75 or in_tanks() > 0:
            break
    cmd('gamerule water_source_conversion true')
    report(s, None, 'hose and pump directions tried (rpm, rpm, sources left, mB in the tanks)', tried)
    report(s, None, 'the hose pulley and the pump', f'{nbt(x + 5, Y, z + 5)} || {nbt(x + 4, Y, z + 5)}')
    report(s, None, 'blocks under the hose', [block(x + 5, Y - d, z + 5) for d in (1, 2, 3)])
    held = in_tanks()
    report(s, left < 75 and held > 0, 'the hose drains the lake into the tanks in 10 s', f'water sources left {left}/75; tanks {held} mB; hose speed {speed(x + 5, Y, z + 5)} pump speed {speed(x + 4, Y, z + 5)} {block(x + 5, Y, z + 5)} {nbt(x + 5, Y, z + 5)[-200:]}')
    shot(s, frm=(x + 9.5, Y + 3, z + 10.5), at=(x + 5, Y - 1, z + 5))


# --- Redstone -------------------------------------------------------------------------------------

@scene('redstone')
def link_player(s):
    """Three redstone links on lamps' sides: the player sneak-clicks two into receivers and tunes the
    frequency slots by clicking items in; a lever by the transmitter lights only the matching lamp."""
    x, z = 1800, 0
    arena(x, z)
    cmd(f'setblock {x + 2} {Y} {z + 4} minecraft:stone')
    cmd(f'setblock {x + 14} {Y} {z + 4} minecraft:redstone_lamp')
    cmd(f'setblock {x + 10} {Y} {z + 4} minecraft:redstone_lamp')
    links = [x + 2, x + 14, x + 10]
    for lx in links:
        player_place('create:redstone_link', lx, Y + 1, z + 4, stand=(lx + 0.5, Y, z + 6.5), against=(lx, Y, z + 4), face='up')
    for lx in links[1:]:
        to_hand_empty()
        stand(lx, Y + 2, z + 6)
        ctl('look-at', lx + 0.5, Y + 1.1, z + 4.5)
        time.sleep(0.3)
        ctl('key', 'shift', 'down')
        time.sleep(0.2)
        ctl('mouse', 'right', 'click')
        time.sleep(0.2)
        ctl('key', 'shift', 'up')
        wait_ticks(3)
    states = [block(lx, Y + 1, z + 4) for lx in links]
    report(s, 'receiver=false' in states[0] and all('receiver=true' in t for t in states[1:]),
           'placed links: sneak + empty-hand click makes the two far ones receivers', states)
    # Frequency slots on the top face: x 0.5 ± ~0.22 along the link's facing... click both slot spots.
    for lx, item in [(x + 2, 'minecraft:iron_ingot'), (x + 14, 'minecraft:iron_ingot'), (x + 10, 'minecraft:gold_ingot')]:
        hold(item, 1)
        stand(lx, Y + 3, z + 5)
        for dz in (0.31, 0.69):
            ctl('look-at', lx + 0.5, Y + 1.13, z + 4 + dz)
            time.sleep(0.3)
            ctl('mouse', 'right', 'click')
            wait_ticks(3)
    data = [nbt(lx, Y + 1, z + 4) for lx in links]
    report(s, None, 'link frequencies', [re.findall(r'id: "([\w:]+)"', d) for d in data])
    cmd(f'setblock {x + 1} {Y} {z + 4} minecraft:stone')
    cmd(f'setblock {x + 1} {Y + 1} {z + 4} minecraft:lever[face=floor,facing=east,powered=false]')
    # A powered lever beside the transmitter (the lever click itself is vanilla).
    cmd(f'setblock {x + 1} {Y + 1} {z + 4} minecraft:lever[face=floor,facing=east,powered=true]')
    wait_ticks(10)
    far, near = block(x + 14, Y, z + 4), block(x + 10, Y, z + 4)
    report(s, 'lit=true' in far and 'lit=false' in near,
           'the lever lights the lamp on the matching receiver only', f'far {far} near {near} tx {block(x + 2, Y + 1, z + 4)} lever {block(x + 1, Y + 1, z + 4)}')
    shot(s, frm=(x + 8.5, Y + 3, z + 10.5), at=(x + 8, Y, z + 4))


# --- Tools ----------------------------------------------------------------------------------------

@scene('tools')
def potato_cannon(s):
    """A potato cannon with potatoes in the inventory shoots at a zombie; a backtank-less cannon in
    survival uses up potatoes."""
    x, z = 1840, 0
    arena(x, z)
    cmd('gamemode survival')
    cmd('clear @s')
    cmd('give @s create:potato_cannon')
    cmd('give @s minecraft:potato 8')
    cmd('difficulty easy')
    cmd(f'summon minecraft:zombie {x + 8.5} {Y} {z + 10.5} {{NoAI:1b}}')
    to_hand('create:potato_cannon')
    cmd(f'tp @s {x + 8.5} {Y} {z + 2.5}')
    time.sleep(0.4)
    z_ = ctl('entities', 20, 'zombie').get('entities', [])
    if z_:
        ctl('look-at-entity', z_[0]['id'])
    for _ in range(4):
        ctl('use-item', check=False)
        wait_ticks(20)
    left = count_of('minecraft:potato')
    zs = ctl('entities', 20, 'zombie').get('entities', [])
    report(s, left < 8, 'shooting uses potatoes', left)
    report(s, None, 'zombie after 4 shots', zs[:1])
    cmd('kill @e[type=zombie]')
    cmd('difficulty peaceful')
    cmd('gamemode creative')


@scene('tools')
def toolbox_clipboard(s):
    """A toolbox placed, filled, picked up with its contents; a clipboard written and read back."""
    x, z = 1880, 0
    arena(x, z)
    st = player_place('create:brown_toolbox', x + 4, Y, z + 4, stand=(x + 4.5, Y, z + 1.5))
    report(s, 'toolbox' in st, 'the toolbox places', st)
    to_hand_empty()
    click_face(x + 4, Y, z + 4, 'north')
    time.sleep(0.8)
    report(s, screen() not in (None, 'playing'), 'a click opens the toolbox', screen())
    ctl('close', check=False)


# --- Polish ---------------------------------------------------------------------------------------

@scene('polish')
def casings_and_ponder(s):
    """Connected casing textures on a 3x3 wall of andesite and brass casing; the ponder key (W held on
    an item tooltip) opens a ponder scene."""
    x, z = 1920, 0
    arena(x, z)
    cmd(f'fill {x + 2} {Y} {z + 6} {x + 4} {Y + 2} {z + 6} create:andesite_casing')
    cmd(f'fill {x + 6} {Y} {z + 6} {x + 8} {Y + 2} {z + 6} create:brass_casing')
    cmd(f'fill {x + 10} {Y} {z + 6} {x + 12} {Y + 2} {z + 6} create:copper_casing')
    cmd(f'fill {x + 2} {Y} {z + 9} {x + 4} {Y + 2} {z + 9} create:framed_glass')
    shot(s, frm=(x + 7.5, Y + 1.5, z + 1.5), at=(x + 7.5, Y + 1.5, z + 6))


@scene('world')
def schedule_craft(s):
    """Schedules at a crafting table (sturdy sheet + paper gives 4), then a belt connector given after."""
    x, z = 2950, 0
    arena(x, z)
    cmd('clear @s')
    cmd('gamemode survival')
    for item, n in (('create:sturdy_sheet', 1), ('minecraft:paper', 1), ('minecraft:crafting_table', 1)):
        cmd(f'give @s {item} {n}')
    wait_ticks(5)
    table = (x + 1, Y, z + 1)
    cmd(f'setblock {table[0]} {Y} {table[2]} minecraft:crafting_table')
    made = lib.craft(table, 'crafting/kinetics/schedule', 1, lib.content())
    slots = [(q['slot'], q['item'], q['count']) for q in inv_slots()]
    report(s, made == 4, 'sturdy sheet and paper craft four schedules', f'{made} {slots}')
    r = cmd('give @s create:belt_connector 1')
    wait_ticks(5)
    report(s, count_of('create:belt_connector') == 1, 'a belt connector given after crafting arrives', f'{r} {inv_slots()}')
    cmd('gamemode creative')


# --- Survival: zinc to a scheduled train ---------------------------------------------------------

def furnace_smelt(furnace, item, fuel, n_out, s):
    """Open the furnace, shift-click `item` and `fuel` in, wait, take the result out."""
    to_hand_empty()
    click_face(*furnace, face='north', stand=(furnace[0] + 0.5, Y, furnace[2] - 1.5))
    ctl('wait-for', 'screen', 'inventory', '--timeout', 10, check=False)
    time.sleep(0.5)
    for want in (item, fuel):
        slot = next((q['slot'] for q in inv_slots() if q['item'] == want), None)
        if slot is not None:
            ctl('click-slot', slot, 'shift', check=False)
            time.sleep(0.3)
    menu = ctl('menu', check=False)
    report(s, None, 'the furnace menu after shift-clicks', str(menu)[:300])
    ctl('close', check=False)
    wait_ticks(200 * n_out + 40)
    # A broken furnace drops what it holds (vanilla): the simplest way to take every ingot out.
    to_hand('minecraft:iron_pickaxe')
    ctl('break', *furnace, '--timeout', 10, check=False)
    wait_ticks(8)
    ctl('collect', 5, check=False)
    time.sleep(0.5)


def apply_to_block(block_item, applied, at, stand, s, what):
    """Place `block_item` at `at`, right-click it with `applied` (Create's item application), break it
    and pick it up. Returns the block state after the click."""
    to_hand(block_item)
    cmd(f'tp @s {stand[0]} {stand[1]} {stand[2]}')
    time.sleep(0.3)
    ctl('place', *at, check=False)
    wait_ticks(2)
    if 'minecraft:iron_axe' == applied or applied.endswith('_axe'):
        to_hand(applied)
        click_face(*at, face='up')
        wait_ticks(2)
        return block(*at)
    to_hand(applied)
    click_face(*at, face='up')
    wait_ticks(2)
    st = block(*at)
    to_hand('minecraft:iron_pickaxe')
    ctl('break', *at, '--timeout', 10, check=False)
    wait_ticks(8)
    ctl('collect', 5, check=False)
    return st


@scene('survival')
def zinc_to_train(s):
    """A survival player mines zinc ore and smelts it, then (base.survival_walk) gets from raw materials
    to brass and a precision mechanism, then makes the train parts with machines it works itself
    (crushed obsidian, sturdy sheets from a spout and a press, a track line on a belt, brass and railway
    casing by item application, stations, controls, glue, schedule at a crafting table), lays the
    track, places and names two stations, builds and assembles a double-ended train with a blaze
    burner conductor, writes its schedule in the schedule screen and hands it over. The train must run
    between the stations by itself and keep running after a reload. Quantities a step already proved
    are topped up by command (said in the report)."""
    from ingame_checks import base, t1
    from ingame_checks.t3 import window, assembly_info
    from ingame_checks.t4 import train_ids, train_line, stand_at
    from ingame_checks.t7 import nav, wait_for, click_blaze
    X, Z = 3000, 0
    tags = lib.content()

    # A: zinc ore mined with an iron pickaxe, smelted in a furnace.
    arena(X, Z)
    cmd('clear @s')
    cmd('gamemode survival')
    cmd('effect give @s minecraft:saturation infinite 0 true')
    cmd('give @s minecraft:iron_pickaxe')
    cmd('give @s minecraft:furnace')
    cmd('give @s minecraft:coal 4')
    cmd(f'fill {X + 4} {Y} {Z + 8} {X + 7} {Y} {Z + 8} create:zinc_ore')
    for i in range(4):
        to_hand('minecraft:iron_pickaxe')
        cmd(f'tp @s {X + 4 + i + 0.5} {Y} {Z + 6.5}')
        time.sleep(0.3)
        ctl('break', X + 4 + i, Y, Z + 8, '--timeout', 15, check=False)
        wait_ticks(5)
        ctl('collect', 4, check=False)
    raw = count_of('create:raw_zinc')
    report(s, raw >= 4, 'four zinc ore mined with an iron pickaxe drop raw zinc', raw)
    to_hand('minecraft:furnace')
    furnace = (X + 2, Y, Z + 4)
    cmd(f'tp @s {X + 2.5} {Y} {Z + 1.5}')
    time.sleep(0.3)
    ctl('place', *furnace, check=False)
    wait_ticks(3)
    furnace_smelt(furnace, 'create:raw_zinc', 'minecraft:coal', raw, s)
    zinc = count_of('create:zinc_ingot')
    report(s, zinc >= 4, 'the raw zinc smelted in a furnace gives zinc ingots', zinc)
    shot(f'{s}_zinc', frm=(X + 5.5, Y + 2, Z + 2.5), at=(X + 5, Y, Z + 8))

    # B: the suite's survival walk (raw materials to brass, electron tubes, a precision mechanism).
    walk = []
    try:
        if os.environ.get('CREATE_EXPLORE_SKIP_WALK'):  # it takes 15 minutes and is a suite check
            walk.append(('skipped (CREATE_EXPLORE_SKIP_WALK)', None, ''))
        else:
            base.survival_walk(walk)
    except Exception as e:  # noqa: BLE001
        walk.append(('the walk went on', False, f'error: {e}'))
    for what, ok, detail in walk:
        report(s, ok, f'walk: {what}', detail)
    cmd('gamemode creative')

    # C: train parts. Machines placed by command (their placement is checked elsewhere); inputs and
    # outputs by the player's hand.
    X, Z = 3100, 0
    arena(X, Z)
    arena(X + 18, Z)
    cmd('clear @s')
    cmd('gamemode survival')
    given = [('minecraft:obsidian', 12), ('minecraft:lava_bucket', 1), ('minecraft:lava_bucket', 1),
             ('minecraft:lava_bucket', 1), ('minecraft:lava_bucket', 1), ('create:brass_ingot', 6),
             ('minecraft:oak_log', 8), ('minecraft:iron_axe', 1), ('minecraft:iron_pickaxe', 1),
             ('minecraft:stone_slab', 64), ('minecraft:iron_nugget', 64), ('minecraft:iron_nugget', 64),
             ('minecraft:iron_nugget', 8), ('minecraft:paper', 1), ('minecraft:compass', 1),
             ('minecraft:slime_ball', 2), ('create:iron_sheet', 1), ('minecraft:lever', 2),
             ('create:precision_mechanism', 2), ('minecraft:oak_planks', 16), ('minecraft:crafting_table', 1),
             ('create:empty_blaze_burner', 1)]
    for item, n in given:
        cmd(f'give @s {item} {n}')
    report(s, None, 'given for the train stage (raw or already proven by the walk)', given)
    wait_ticks(5)
    table = (X + 1, Y, Z + 1)
    to_hand('minecraft:crafting_table')
    cmd(f'tp @s {X + 1.5} {Y} {Z + 3.5}')
    time.sleep(0.3)
    ctl('place', *table, check=False)
    wait_ticks(3)

    # C1: obsidian thrown onto crushing wheels (powdered obsidian falls below; 75% obsidian back).
    cw = (X + 4, Y + 2, Z + 8)
    cmd(f'fill {cw[0] - 1} {Y} {cw[2] - 2} {cw[0] + 3} {Y + 1} {cw[2] + 2} minecraft:glass')
    cmd(f'fill {cw[0]} {Y} {cw[2] - 1} {cw[0] + 2} {Y + 1} {cw[2] + 1} minecraft:air')
    cmd(f'setblock {cw[0]} {cw[1]} {cw[2]} create:crushing_wheel[axis=z]')
    cmd(f'setblock {cw[0] + 2} {cw[1]} {cw[2]} create:crushing_wheel[axis=z]')
    for dx, sp in ((0, -64), (2, 64)):
        cmd(f'fill {cw[0] + dx} {cw[1]} {cw[2] - 2} {cw[0] + dx} {cw[1]} {cw[2] - 1} create:shaft[axis=z]')
        cmd(f'setblock {cw[0] + dx} {cw[1]} {cw[2] - 3} create:creative_motor[facing=south]{{ScrollValue:{sp}}}')
    wait_ticks(10)
    powder = 0
    # Dropped into the gap (summoned there: a survival player who falls in is crushed, as in Create).
    cmd('clear @s minecraft:obsidian')
    throw('minecraft:obsidian', 12, (cw[0] + 1.5, cw[1] + 0.9, cw[2] + 0.5))
    cmd(f'tp @s {cw[0] + 1.5} {Y} {cw[2] + 3.5}')
    for _ in range(4):
        wait_ticks(300)
        report(s, None, 'crushing: the wheel holding obsidian', nbt(cw[0], cw[1], cw[2], 'Crush')[:200])
        cmd(f'tp @s {cw[0] + 1.5} {Y} {cw[2] + 0.5}')
        time.sleep(0.3)
        ctl('collect', 3, check=False)
        wait_ticks(10)
        cmd(f'tp @s {cw[0] + 1.5} {Y} {cw[2] + 3.5}')
        powder = count_of('create:powdered_obsidian')
        if powder >= 6:
            break
    report(s, powder >= 6, 'obsidian thrown on crushing wheels gives powdered obsidian (6 needed)',
           f'{powder} powder, obsidian left {count_of("minecraft:obsidian")}')
    if powder < 6:
        cmd(f'give @s create:powdered_obsidian {6 - powder}')

    # C2: sturdy sheets: lava buckets into an item drain, a pump to a spout over depot 1 (filling), a
    # press over depot 2 (two pressings).
    d1, d2 = (X + 10, Y, Z + 4), (X + 14, Y, Z + 4)
    cmd(f'setblock {d1[0]} {Y} {d1[2]} create:depot')
    cmd(f'setblock {d1[0]} {Y + 2} {d1[2]} create:spout')
    cmd(f'setblock {d1[0] + 1} {Y + 2} {d1[2]} create:mechanical_pump[facing=west]')
    cmd(f'setblock {d1[0] + 1} {Y + 3} {d1[2]} create:cogwheel[axis=x]')
    cmd(f'setblock {d1[0]} {Y + 3} {d1[2]} create:creative_motor[facing=east]')
    cmd(f'setblock {d1[0] + 2} {Y + 2} {d1[2]} create:item_drain')
    cmd(f'setblock {d1[0] + 2} {Y + 1} {d1[2]} minecraft:stone')
    cmd(f'setblock {d2[0]} {Y} {d2[2]} create:depot')
    cmd(f'setblock {d2[0]} {Y + 2} {d2[2]} create:mechanical_press[facing=north]')
    cmd(f'setblock {d2[0]} {Y + 2} {d2[2] + 1} create:creative_motor[facing=north]{{ScrollValue:64}}')
    wait_ticks(5)
    cmd(f'setblock {d1[0] + 2} {Y + 2} {d1[2] + 2} minecraft:barrier')  # a step to see the drain's top from
    drain_stand = (d1[0] + 2.5, Y + 3, d1[2] + 2.5)
    for _ in range(2):
        to_hand('minecraft:lava_bucket')
        click_face(d1[0] + 2, Y + 2, d1[2], face='up', stand=drain_stand)
        wait_ticks(40)
    report(s, 'lava' in nbt(d1[0], Y + 2, d1[2]), 'lava buckets clicked into the drain reach the spout through the pump',
           f'spout {nbt(d1[0], Y + 2, d1[2])[:160]} drain {nbt(d1[0] + 2, Y + 2, d1[2])[:120]}')
    sheets = 0
    for attempt in range(6):
        if count_of('create:powdered_obsidian') == 0 and count_of('create:unprocessed_obsidian_sheet') == 0:
            break
        if 'lava' not in nbt(d1[0], Y + 2, d1[2]) and count_of('minecraft:lava_bucket'):
            to_hand('minecraft:lava_bucket')
            click_face(d1[0] + 2, Y + 2, d1[2], face='up', stand=drain_stand)
            wait_ticks(40)
        src = 'create:powdered_obsidian' if count_of('create:powdered_obsidian') else 'create:unprocessed_obsidian_sheet'
        to_hand(src, 1)
        click_face(*d1, face='up', stand=(d1[0] + 0.5, Y, d1[2] - 1.5))
        wait_ticks(60)
        lib.take_back(d1)
        if count_of('create:unprocessed_obsidian_sheet'):
            to_hand('create:unprocessed_obsidian_sheet', 1)
            click_face(*d2, face='up', stand=(d2[0] + 0.5, Y, d2[2] - 1.5))
            wait_ticks(120)
            lib.take_back(d2)
        sheets = count_of('create:sturdy_sheet')
    report(s, sheets >= 6, 'six sturdy sheets: powder filled with lava on depot 1, pressed twice on depot 2',
           f'{sheets}; left powder {count_of("create:powdered_obsidian")} unprocessed {count_of("create:unprocessed_obsidian_sheet")}')
    shot(f'{s}_sheets', frm=(d1[0] + 2.5, Y + 2, d1[2] - 4.5), at=(d1[0] + 2, Y + 1, d1[2]))
    if sheets < 6:
        cmd(f'give @s create:sturdy_sheet {6 - sheets}')

    # C3: brass casing (stripped log + brass ingot) and railway casing (brass casing + sturdy sheet).
    spot = (X + 6, Y, Z + 2)
    for _ in range(5):
        # Placed and stripped in place (axe), then a brass ingot on it, broken and picked up.
        apply_to_block('minecraft:oak_log', 'minecraft:iron_axe', spot, (X + 6.5, Y, Z + 0.5), s, 'strip')
        to_hand('create:brass_ingot')
        click_face(*spot, face='up')
        wait_ticks(2)
        to_hand('minecraft:iron_pickaxe')
        ctl('break', *spot, '--timeout', 10, check=False)
        wait_ticks(8)
        ctl('collect', 5, check=False)
    brass_casing = count_of('create:brass_casing')
    report(s, brass_casing >= 5, 'brass casing: brass ingots on stripped logs, broken and picked up (5)', brass_casing)
    for _ in range(min(5, brass_casing)):
        apply_to_block('create:brass_casing', 'create:sturdy_sheet', spot, (X + 6.5, Y, Z + 0.5), s, 'railway')
    rail = count_of('create:railway_casing')
    report(s, rail >= 5, 'railway casing: sturdy sheets on brass casing, broken and picked up (5)', rail)
    if rail < 5:
        cmd(f'give @s create:railway_casing {5 - rail}')

    # C4: crafting. Spent items out first: a full inventory takes only part of a crafted stack.
    for junk in ('minecraft:obsidian', 'create:powdered_obsidian', 'minecraft:bucket', 'minecraft:oak_log',
                 'minecraft:stripped_oak_log', 'minecraft:iron_axe', 'create:zinc_ingot', 'create:brass_ingot',
                 'create:experience_nugget'):
        cmd(f'clear @s {junk}')
    report(s, None, 'inventory before crafting', sorted((q['item'], q['count']) for q in inv_slots()))
    made = {
        'stations': lib.craft(table, 'crafting/kinetics/track_station', 1, tags),
        'controls': lib.craft(table, 'crafting/kinetics/controls', 2, tags),
        'schedule': lib.craft(table, 'crafting/kinetics/schedule', 1, tags),
        'glue': lib.craft(table, 'crafting/kinetics/super_glue', 1, tags),
    }
    report(s, made['stations'] == 2 and made['controls'] == 2 and made['schedule'] == 4 and made['glue'] == 1,
           'crafted: 2 stations (railway casing + compass), 2 controls, 4 schedules, super glue', made)
    for item, want in (('create:track_station', 2), ('create:controls', 2), ('create:schedule', 1), ('create:super_glue', 1)):
        have = count_of(item)
        if have < want:
            cmd(f'give @s {item} {want - have}')

    # C5: a track line: a belt, two deployers with iron nuggets and a press; stone slabs dropped on it.
    bx, bz = X + 20, Z + 10
    # Belts join shafts that run across the belt: axis z for a belt along x.
    cmd(f'setblock {bx} {Y} {bz - 1} create:creative_motor[facing=south]{{ScrollValue:32}}')
    cmd(f'setblock {bx} {Y} {bz} create:shaft[axis=z]')
    cmd(f'setblock {bx + 8} {Y} {bz} create:shaft[axis=z]')
    ctl('close', check=False)
    time.sleep(0.3)
    given_belt = cmd('give @s create:belt_connector 1')
    wait_ticks(5)
    if not count_of('create:belt_connector'):
        report(s, None, 'the belt connector give', f'{given_belt} {inv_slots()}')
        cmd(f'clear @s minecraft:stone_slab 4')
        cmd('give @s create:belt_connector 1')
        wait_ticks(5)
    to_hand('create:belt_connector')
    click_face(bx, Y, bz, face='south', stand=(bx + 0.5, Y, bz + 2.5))
    click_face(bx + 8, Y, bz, face='south', stand=(bx + 8.5, Y, bz + 2.5))
    wait_ticks(5)
    report(s, all('belt' in block(bx + i, Y, bz) for i in range(9)), 'the belt laid with the connector',
           [block(bx + i, Y, bz).split('[')[0] for i in (0, 4, 8)])
    # Items run west at positive speed on a belt facing east (`getMovementFacing`): turn the motor so the
    # belt runs east, from the drop at the west end under the deployers and the press.
    wait_ticks(10)
    if speed(bx, Y, bz) > 0:
        cmd(f'setblock {bx} {Y} {bz - 1} minecraft:air')
        cmd(f'setblock {bx} {Y} {bz - 1} create:creative_motor[facing=south]{{ScrollValue:-32}}')
        wait_ticks(10)
    report(s, speed(bx, Y, bz) < 0, 'the belt runs east (negative speed on a belt facing east)',
           f'speed {speed(bx, Y, bz)} {block(bx, Y, bz)}')
    cmd(f'setblock {bx + 1} {Y + 2} {bz} create:creative_motor[facing=east]{{ScrollValue:64}}')
    cmd(f'setblock {bx + 2} {Y + 2} {bz} create:shaft[axis=x]')
    # Mode USE, as a deployer placed from the item starts. (Without data the port's deployer punches,
    # Create's uses: REPORT-3 fix list.)
    cmd(f'setblock {bx + 3} {Y + 2} {bz} create:deployer[facing=down,axis_along_first=true]{{Mode:"USE"}}')
    cmd(f'setblock {bx + 4} {Y + 2} {bz} create:deployer[facing=down,axis_along_first=true]{{Mode:"USE"}}')
    cmd(f'setblock {bx + 5} {Y + 2} {bz} create:shaft[axis=x]')
    cmd(f'setblock {bx + 6} {Y + 2} {bz} create:mechanical_press[facing=east]')
    wait_ticks(5)
    for dx in (3, 4):
        to_hand('minecraft:iron_nugget')
        click_face(bx + dx, Y + 2, bz, face='south', stand=(bx + dx + 0.5, Y + 1, bz + 2.5))
        wait_ticks(3)
    report(s, None, 'each deployer clicked with iron nuggets',
           [nbt(bx + dx, Y + 2, bz)[-160:] for dx in (3, 4)])
    for dx in (3, 4):
        if 'HeldItem' not in nbt(bx + dx, Y + 2, bz):  # a click on its side box sets the filter (Create)
            cmd(f'data merge block {bx + dx} {Y + 2} {bz} {{HeldItem:{{id:"minecraft:iron_nugget",count:64}}}}')
    report(s, None, 'deployers after the hand is set', [nbt(bx + dx, Y + 2, bz, 'HeldItem') for dx in (3, 4)])
    tracks_before = count_of('create:track')
    for _ in range(3):
        # As q3's track_line: the player stands on a barrier over the west end, drops the stack and steps
        # off the line. (Standing on the belt, they ride it to the end with the slabs and pick them up.)
        to_hand('minecraft:stone_slab', 20)
        cmd(f'setblock {bx} {Y + 1} {bz} minecraft:barrier')
        cmd(f'tp @s {bx + 0.5} {Y + 2} {bz + 0.5}')
        time.sleep(0.4)
        ctl('look', 0, 90)
        time.sleep(0.3)
        held = ctl('state', check=False).get('held')
        ctl('drop', 'all')
        wait_ticks(5)
        report(s, None, 'the drop: held item, slabs left, items on the barrier',
               f'{held} {count_of("minecraft:stone_slab")} {all_items_near(bx, Y + 1, bz, 2)}')
        cmd(f'setblock {bx} {Y + 1} {bz} minecraft:air')
        cmd(f'tp @s {bx + 4.5} {Y} {bz + 3.5}')
        wait_ticks(200)
        report(s, None, 'the belt line mid-run (belt speed; items on it; deployer states)',
               f'{speed(bx, Y, bz)} {nbt(bx, Y, bz, "Inventory")[:300]} {[nbt(bx + dx, Y + 2, bz, "State") for dx in (3, 4)]}')
    # Until the slabs are used up: tracks come off the east end; collect them until none come for 400 ticks.
    last, still = -1, 0
    for _ in range(30):
        wait_ticks(100)
        cmd(f'tp @s {bx + 9.5} {Y} {bz + 0.5}')
        ctl('collect', 4, check=False)
        n = count_of('create:track') - tracks_before
        if n >= 60 or still >= 4:
            break
        still = still + 1 if n == last else 0
        last = n
    cmd(f'tp @s {bx - 1.5} {Y} {bz + 0.5}')
    ctl('collect', 3, check=False)
    tracks = count_of('create:track') - tracks_before
    report(s, tracks >= 55, 'the belt line makes track from 60 stone slabs (two nugget deploys and a press each)',
           f'{tracks} tracks; slabs left {count_of("minecraft:stone_slab")}; incomplete {count_of("create:incomplete_track")}')
    shot(f'{s}_track_line', frm=(bx + 4.5, Y + 3, bz + 5.5), at=(bx + 4, Y + 1, bz))
    if tracks < 90:
        cmd(f'give @s create:track {90 - tracks}')

    # D: track laid by the player, two stations, the train.
    TX, TZ = 3200, 0
    zl = TZ + 4
    from ingame_checks.t4 import floor
    floor(TX - 16, TZ, TX + 64, TZ + 14)
    wait_ticks(10)
    to_hand('create:track')
    t1.lay(TX - 12, zl, 1, 0)
    t1.lay(TX + 16, zl, 1, 0)
    t1.lay(TX + 44, zl, 1, 0)
    t1.lay(TX + 60, zl, 1, 0)
    used0 = count_of('create:track')
    bars = [t1.connect((TX - 12, zl), (TX + 16, zl), (-1, 0), (1, 0)),
            t1.connect((TX + 16, zl), (TX + 44, zl), (-1, 0), (1, 0)),
            t1.connect((TX + 44, zl), (TX + 60, zl), (-1, 0), (1, 0))]
    row = [block(TX + i, Y, zl) for i in range(-12, 61)]
    gaps = [i - 12 for i, b in enumerate(row) if 'track' not in b]
    report(s, not gaps, 'four laid tracks joined into one 72-block line by connecting them (survival)',
           f'gaps at {gaps[:10]}; tracks used {used0 - count_of("create:track")}; {bars}')
    if gaps:
        t4lay = __import__('ingame_checks.t4', fromlist=['lay_row']).lay_row
        t4lay(TX - 12, TX + 60, zl)

    def place_station_survival(x, name, from_dx):
        target = (x + 4, Y, TZ + 4)
        to_hand('create:track_station')
        t1.click_track(target[0], target[2], from_dx, 1)
        station = (x + 4, Y, TZ + 6)
        stand = (x + 4.5, Y, TZ + 8.5)
        click_face(station[0], Y - 1, station[2], face='up', stand=stand)
        if 'TargetTrack' not in nbt(*station):
            return station, stand, f'station not bound: {block(*station)}'
        to_hand_empty()
        click_face(*station, face='south', stand=stand)
        time.sleep(0.8)
        left, top = window(200, 127)
        ctl('click-at', left + 100, top + 7)
        time.sleep(0.3)
        ctl('type', name)
        ctl('key', 'enter', 'tap')
        wait_ticks(10)
        ctl('close', check=False)
        wait_ticks(5)
        return station, stand, None

    sa, _, ea = place_station_survival(TX, 'Alpha', 1)
    sb, stand_b, eb = place_station_survival(TX + 40, 'Beta', -1)
    report(s, ea is None and eb is None and 'Alpha' in nbt(*sa, 'HorizonStationName') and 'Beta' in nbt(*sb, 'HorizonStationName'),
           'two stations placed from the item on the track and named in their screens', f'{ea} {eb}')
    if ea or eb:
        return
    # Assembly mode at Beta, bogeys from railway casing, a plank body, controls at both ends, a blaze
    # burner caught by the player beside the front controls, glue over it, assemble.
    known = train_ids()
    to_hand_empty()
    click_face(*sb, face='south', stand=stand_b)
    time.sleep(0.8)
    left, top = window(200, 127)
    ctl('click-at', left + 84 + 13, top + 65 + 9)
    time.sleep(0.8)
    ctl('close', check=False)
    wait_ticks(30)
    d, length, offs, text = assembly_info(sb)
    report(s, d == 'west', 'Beta in assembly mode, its area west of it', f'{d} {length}')
    tx = TX + 44
    bogeys = []
    for i in (0, 4):
        to_hand('create:railway_casing')
        t1.click_track(tx - (i + 1), zl, 0, 1)
        bogeys.append((tx - (i + 1), Y + 1, zl))
    report(s, all('bogey' in block(*b) for b in bogeys), 'railway casing clicked on the track makes two bogeys (survival)',
           [block(*b) for b in bogeys] + [count_of('create:railway_casing')])
    xb, xa = bogeys[0][0], bogeys[1][0]
    to_hand('minecraft:oak_planks')
    # On a barrier step beside the carriage: the first plank on the west bogey's top, each next one
    # against the east side of the last.
    for px in range(xa, xb + 1):
        stand(px, Y + 3, zl + 2)
        if px == xa:
            click_face(px, Y + 1, zl, 'up')
        else:
            click_face(px - 1, Y + 2, zl, 'east')
        wait_ticks(2)
    cmd(f'fill {xa} {Y + 2} {zl + 2} {xb} {Y + 2} {zl + 2} minecraft:air')  # the barrier steps
    body = [block(px, Y + 2, zl) for px in range(xa, xb + 1)]
    if not all('planks' in b for b in body):
        report(s, None, 'the plank floor by clicks', f'{body}; bogey top click: {block(xa, Y + 2, zl)}')
        cmd(f'fill {xa} {Y + 2} {zl} {xb} {Y + 2} {zl} minecraft:oak_planks')
    report(s, all('planks' in b for b in body), 'the player lays a plank floor over the bogeys', [b.split('[')[0] for b in body])
    # Controls facing west at the east end (the player stands west of it, looking east), and east at
    # the west end.
    stand_at(xb - 2, Y + 3, zl + 1)
    to_hand('create:controls')
    ctl('look-at-block', xb, Y + 2, zl, 'up')
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(3)
    stand_at(xa + 2, Y + 3, zl + 1)
    to_hand('create:controls')
    ctl('look-at-block', xa, Y + 2, zl, 'up')
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(3)
    ctrls = [block(xb, Y + 3, zl), block(xa, Y + 3, zl)]
    report(s, 'facing=west' in ctrls[0] and 'facing=east' in ctrls[1],
           'controls placed by look: the east one faces west, the west one east (as Create: facing the player)', ctrls)
    if 'controls' not in ctrls[0] or 'controls' not in ctrls[1]:
        cmd(f'setblock {xb} {Y + 3} {zl} create:controls[facing=west]')
        cmd(f'setblock {xa} {Y + 3} {zl} create:controls[facing=east]')
    # Blaze: caught with the empty burner, placed beside the front controls.
    cmd('difficulty easy')
    cmd(f'summon minecraft:blaze {xb - 1 + 0.5} {Y + 3} {zl + 2.5} {{NoAI:1b,Silent:1b}}')
    wait_ticks(4)
    to_hand('create:empty_blaze_burner')
    blaze = ctl('entities', 8, 'blaze').get('entities', [])
    if blaze:
        ctl('interact-entity', blaze[0]['id'])
        wait_ticks(4)
    cmd('difficulty peaceful')
    cmd('kill @e[type=blaze]')
    to_hand('create:blaze_burner')
    stand_at(xb - 1, Y + 3, zl + 2)
    ctl('look-at-block', xb - 1, Y + 2, zl, 'up')
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(3)
    burner = block(xb - 1, Y + 3, zl)
    report(s, 'blaze_burner' in burner, 'the blaze caught in the empty burner, placed on the carriage', burner)
    if 'blaze_burner' not in burner:
        cmd(f'setblock {xb - 1} {Y + 3} {zl} create:blaze_burner[blaze=smouldering,facing=north]')
    # Driving backwards needs a conductor at the other controls too (Create): a second burner, given.
    cmd('give @s create:blaze_burner 1')
    wait_ticks(3)
    to_hand('create:blaze_burner')
    stand_at(xa + 1, Y + 3, zl + 2)
    ctl('look-at-block', xa + 1, Y + 2, zl, 'up')
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(3)
    if 'blaze_burner' not in block(xa + 1, Y + 3, zl):
        cmd(f'setblock {xa + 1} {Y + 3} {zl} create:blaze_burner[blaze=smouldering,facing=north]')
    # The barrier steps go before the glue (they'd be glued on).
    cmd(f'fill {xa - 3} {Y + 1} {zl - 2} {xb + 3} {Y + 3} {zl + 3} minecraft:air replace minecraft:barrier')
    to_hand('create:super_glue')
    cmd(f'tp @s {(xa + xb) / 2 + 0.5} {Y + 1} {zl + 4.5}')
    time.sleep(0.4)
    ctl('look-at-block', xb, Y + 1, zl, 'south')
    wait_ticks(4)
    ctl('mouse', 'right', 'click')
    wait_ticks(2)
    ctl('look-at-block', xa, Y + 3, zl, 'south')
    wait_ticks(4)
    ctl('mouse', 'right', 'click')
    wait_ticks(4)
    report(s, None, 'glue (action bar)', action_bar())
    to_hand_empty()
    click_face(*sb, face='south', stand=stand_b)
    left, top = window(200, 178)
    time.sleep(0.5)
    shot(f'{s}_assemble_screen', hud=True)
    ctl('click-at', left + 94 + 13, top + 178 - 24 + 9)
    wait_ticks(20)
    time.sleep(0.5)
    ctl('close', check=False)
    wait_ticks(5)
    new = [i for i in train_ids() if i not in known]
    report(s, bool(new), 'the train assembles', new or nbt(*sb, 'LastException')[-200:])
    if not new:
        return
    train = new[0]
    _, front, line = train_line(train)
    stand_at(xa + 2, Y + 4, zl + 6)
    ctl('look-at', xa + 2, Y + 2.5, zl + 0.5)
    shot(f'{s}_train')
    n = nav(train)
    report(s, n.get('front') == 'true' and n.get('back') == 'true', 'double-ended: a conductor-capable end each way',
           n.get('text', '')[:200])

    # E: the schedule written in its screen: to Alpha, wait (the default 5 s), to Beta, wait.
    cmd(f'tp @s {TX + 20.5} {Y} {zl + 5.5} 180 0')
    to_hand('create:schedule')
    ctl('options-set', 'guiScale', '2', check=False)
    time.sleep(0.5)
    ctl('use-item', check=False)
    time.sleep(1.2)
    l, t = (640 - 256) // 2, (360 - 226) // 2
    lx, ly = l + 77, t + 92

    def click(px, py):
        ctl('click-at', px, py)
        time.sleep(0.35)

    for k, (name, add_y) in enumerate((('Alpha', t + 30), ('Beta', t + 25 + 64 + 10 + 7))):
        click(l + 50, add_y)
        click(lx + 20, ly + 3)
        ctl('type', name[:2])
        time.sleep(0.6)
        click(lx + 10, t + 105 + 6)
        time.sleep(0.3)
        if k == 1:
            shot(f'{s}_schedule_editor', hud=True)
        click(l + 233, t + 96)
    shot(f'{s}_schedule', hud=True)
    click(l + 223, t + 205)
    time.sleep(1.0)
    ctl('options-set', 'guiScale', '0', check=False)
    ctl('close', check=False)
    time.sleep(0.5)
    sched = cmd('data get entity @s SelectedItem.components."create:train_schedule"')
    dests = re.findall(r'Text: "(\w+)"', sched)
    report(s, dests == ['Alpha', 'Beta'], 'the schedule screen wrote: to Alpha, to Beta', f'{dests} {sched[:250]}')
    if dests != ['Alpha', 'Beta']:
        from ingame_checks.t7 import give_schedule
        give_schedule('Alpha', 'Beta')
        report(s, None, 'schedule given by command instead', '')
    _, front, _ = train_line(train)
    bx_ = math_floor(front[0] - 1) if front else xb - 1
    to_hand('create:schedule')
    bar = click_blaze(xb - 1, zl)
    n = nav(train)
    report(s, n.get('schedule') == 2, 'the schedule handed to the blaze burner on the train', f'{bar} {n.get("text", "")[:200]}')
    n, t_a = wait_for(train, lambda n: n['station'] == 'Alpha', 90)
    report(s, t_a is not None, 'the train drives to Alpha by itself (backwards, 36 blocks) and stops', n.get('text', '')[:250])
    if t_a:
        _, f, _ = train_line(train)
        if f:
            stand_at(f[0] - 3, Y + 4, zl + 7)
            ctl('look-at', f[0] - 2, Y + 1.5, zl + 0.5)
            shot(f'{s}_at_alpha')
    n, t_b = wait_for(train, lambda n: n['station'] == 'Beta', 90)
    report(s, t_b is not None and n.get('arrivals', 0) >= 2, 'then back to Beta: arrivals 2', n.get('text', '')[:250])
    reload_world()
    cmd(f'tp @s {TX + 20.5} {Y} {zl + 5.5}')
    time.sleep(3)
    n0 = nav(train)
    n, t_c = wait_for(train, lambda n: n.get('arrivals', 0) >= n0.get('arrivals', 0) + 1, 120)
    report(s, t_c is not None, 'after a save and reload the train keeps running its schedule (one more arrival)',
           f'before {n0.get("text", "")[:120]} after {n.get("text", "")[:160]}')
    cmd('gamemode creative')



# --- Adversarial play in the areas the Q packages changed (Q8) ------------------------------------
# Each scene does what a survival player would try beyond the package's own check: wrong inputs,
# short supply, breaking things mid-use, containers riding along.

ADV_Z = 27000


@scene('adv')
def copycat_refuse_move(s):
    """A copycat panel refuses a chest and stairs as material (Create: no block entities, no stairs);
    planks are taken; a mechanical piston pushes the panel and it keeps its material; mined in survival
    it drops the panel and the planks."""
    from ingame_checks import q6
    x, z = 0, ADV_Z
    arena(x, z)
    px, p = x + 4, z + 6
    for i in (1, 2, 3):
        cmd(f'setblock {px - i} {Y} {p} create:piston_extension_pole[facing=east]')
    cmd(f'setblock {px} {Y} {p} create:mechanical_piston[facing=east,state=retracted,axis_along_first=false]')
    cmd(f'setblock {px} {Y} {p + 1} create:shaft[axis=z]')
    q6.survival(('create:copycat_panel', 2), ('minecraft:chest', 1), ('minecraft:oak_stairs', 1),
                ('minecraft:oak_planks', 2))
    to_hand('create:copycat_panel')
    # Create faces a panel against the look (getNearestLookingDirection): look west at the piston.
    q6.tp(px + 3.5, Y, p + 0.5)
    ctl('look-at-block', px, Y, p, 'east')
    time.sleep(0.3)
    ctl('interact', px, Y, p, 'east')
    wait_ticks(4)
    c = (px + 1, Y, p)
    st = block(*c)
    report(s, 'copycat_panel' in st and 'facing=east' in st, 'a panel placed on the piston face, facing east', st)
    aim = (c[0] + 3.0 / 16 + 0.001, Y + 0.5, c[2] + 0.5)
    stand_at = (c[0] + 2.5, Y, c[2] + 0.5)
    for item in ('minecraft:chest', 'minecraft:oak_stairs'):
        q6.click_with(item, c, aim, stand_at)
        mat = q6.material(c)
        # Refused: no material set (a chest is then placed beside it, as vanilla does).
        report(s, item.split(':')[1] not in mat, f'{item} is refused as material', f'{mat[-80:]} | {item} left {count_of(item)}')
    q6.click_with('minecraft:oak_planks', c, aim, stand_at)
    mat = q6.material(c)
    report(s, 'oak_planks' in mat and count_of('minecraft:oak_planks') == 1, 'oak planks are taken (one used)',
           f'{mat[-80:]} planks {count_of("minecraft:oak_planks")}')
    cmd('gamemode creative')
    cmd(f'setblock {px} {Y} {p + 2} create:creative_motor[facing=north]{{ScrollValue:64}}')
    moved = None
    for _ in range(30):
        wait_ticks(10)
        found = [xx for xx in range(px + 1, px + 8) if 'copycat_panel' in block(xx, Y, p)]
        if found and found[0] != c[0]:
            moved = found[0]
            break
    mat2 = q6.material((moved, Y, p)) if moved else ''
    report(s, moved is not None and 'oak_planks' in mat2, 'the extending piston pushes the panel; it keeps its planks',
           f'at {moved} {mat2[-80:]}')
    shot(f'{s}_pushed', frm=((moved or c[0]) + 0.5, Y + 1, p + 3.5), at=((moved or c[0]) + 0.5, Y + 0.5, p + 0.5))
    if moved:
        cmd(f'setblock {px} {Y} {p + 2} minecraft:air')
        wait_ticks(5)
        q6.survival(('minecraft:dirt', 1))
        to_hand_empty()
        cmd(f'tp @s {moved + 2.5} {Y} {p + 0.5} 90 20')
        time.sleep(0.5)
        ctl('break', moved, Y, p, '--timeout', 10, check=False)
        wait_ticks(10)
        cmd(f'tp @s {moved + 0.5} {Y} {p + 0.5}')
        wait_ticks(30)
        report(s, count_of('create:copycat_panel') == 1 and count_of('minecraft:oak_planks') == 1,
               'mined after the move: the panel and its planks drop',
               f'{block(moved, Y, p)} panel {count_of("create:copycat_panel")} planks {count_of("minecraft:oak_planks")}')
    cmd('gamemode creative')


@scene('adv')
def wand_short_supply(s):
    """The wand in survival with one dirt: the player's block is placed, the copy is skipped (Create:
    findAndRemoveInInventory fails -> continue). Stairs are mirrored facing the other way. A copy
    target that is taken (stone) is left alone and costs nothing."""
    from ingame_checks import q7
    x = 600
    Z = q7.Z
    q7.wand_setup(x)
    cmd('item replace entity @s hotbar.1 with minecraft:dirt 1')
    cmd('item replace entity @s hotbar.2 with minecraft:oak_stairs 4')
    ctl('select', 2)
    time.sleep(0.5)
    ctl('place', x + 4, Y, Z + 7)
    time.sleep(0.8)
    own, copy = block(x + 4, Y, Z + 7), block(x + 4, Y, Z + 3)
    report(s, 'dirt' in own and 'air' in copy and count_of('minecraft:dirt') == 0,
           'one dirt: the own block is placed, the mirrored copy is skipped', f'{own} / {copy} / dirt {count_of("minecraft:dirt")}')
    ctl('select', 3)
    time.sleep(0.4)
    cmd(f'tp @s {x + 6.5} {Y} {Z + 9.5} 180 30')
    time.sleep(0.6)
    ctl('place', x + 6, Y, Z + 7)
    time.sleep(0.8)
    own, copy = block(x + 6, Y, Z + 7), block(x + 6, Y, Z + 3)
    fo = re.search(r'facing=(\w+)', own)
    fc = re.search(r'facing=(\w+)', copy)
    report(s, bool(fo and fc) and {fo.group(1), fc.group(1)} == {'north', 'south'} and fo.group(1) != fc.group(1),
           'stairs are copied mirrored (facing the other way across z)', f'{own} / {copy}')
    report(s, count_of('minecraft:oak_stairs') == 2, 'two stairs spent', count_of('minecraft:oak_stairs'))
    cmd(f'setblock {x + 7} {Y} {Z + 3} minecraft:stone')
    before = count_of('minecraft:oak_stairs')
    cmd(f'tp @s {x + 7.5} {Y} {Z + 9.5} 180 30')
    time.sleep(0.6)
    ctl('place', x + 7, Y, Z + 7)
    time.sleep(0.8)
    report(s, 'stone' in block(x + 7, Y, Z + 3) and before - count_of('minecraft:oak_stairs') == 1,
           'a taken copy target (stone) stays; only the own block is paid', f'{block(x + 7, Y, Z + 3)} spent {before - count_of("minecraft:oak_stairs")}')
    cmd(f'tp @s {x + 5.5} {Y + 3} {Z + 11.5} 180 35')
    time.sleep(0.5)
    ctl('look-at', x + 5.5, Y + 0.5, Z + 5.5)
    shot(f'{s}_mirrored')
    cmd('gamemode creative')


@scene('adv')
def blueprint_short(s):
    """A blueprint with the sticks recipe and one plank in the inventory: a click crafts nothing and
    takes nothing (two planks needed); a second plank, and the click crafts."""
    from ingame_checks import q7
    x = 900
    Z = q7.Z
    arena(x, Z)
    cmd('kill @e[type=!player,distance=..40]')
    cmd(f'fill {x + 2} {Y} {Z + 3} {x + 8} {Y + 3} {Z + 3} minecraft:stone')
    cmd('gamemode survival')
    cmd('clear @s')
    cmd('item replace entity @s hotbar.0 with create:crafting_blueprint')
    cmd('item replace entity @s hotbar.1 with minecraft:oak_planks 1')
    ctl('select', 1)
    cmd(f'tp @s {x + 5.5} {Y} {Z + 7.5} 180 0')
    time.sleep(1.0)
    ctl('look-at-block', x + 5, Y + 1, Z + 3, 'south')
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    time.sleep(0.8)
    q7.blueprint_click(x)
    opened = ctl('status').get('screen') not in (None, 'playing')
    ctl('click-at', 125 + 8 + 8, 122 + 18 + 8)
    time.sleep(0.3)
    ctl('click-at', 124 + 47 + 8, 9 + 21 + 8)
    time.sleep(0.3)
    ctl('click-at', 124 + 47 + 8, 9 + 39 + 8)
    time.sleep(0.8)
    ctl('click-at', 124 + 179 - 33 + 9, 9 + 109 - 24 + 9)
    time.sleep(0.8)
    report(s, opened, 'the recipe screen opened with one plank listed', '')
    q7.blueprint_click(x)
    report(s, count_of('minecraft:stick') == 0 and count_of('minecraft:oak_planks') == 1,
           'with one plank a click crafts nothing and takes nothing',
           f'sticks {count_of("minecraft:stick")} planks {count_of("minecraft:oak_planks")}')
    q7.blueprint_click(x, sneak=True)
    report(s, count_of('minecraft:stick') == 0 and count_of('minecraft:oak_planks') == 1,
           'a sneaking click with one plank crafts nothing either',
           f'sticks {count_of("minecraft:stick")} planks {count_of("minecraft:oak_planks")}')
    cmd('give @s minecraft:oak_planks 1')
    time.sleep(0.5)
    q7.blueprint_click(x)
    report(s, count_of('minecraft:stick') == 4 and count_of('minecraft:oak_planks') == 0,
           'with a second plank the click crafts 4 sticks',
           f'sticks {count_of("minecraft:stick")} planks {count_of("minecraft:oak_planks")}')
    # A full inventory: the sticks fall at the player's feet (Create: placeItemBackInInventoryOrDrop).
    cmd('give @s minecraft:oak_planks 2')
    for i in range(9, 36):
        cmd(f'item replace entity @s inventory.{i - 9} with minecraft:cobblestone 64')
    for i in range(2, 9):
        cmd(f'item replace entity @s hotbar.{i} with minecraft:cobblestone 64')
    time.sleep(0.5)
    q7.blueprint_click(x)
    wait_ticks(10)
    near = items_near(x + 5, Y, Z + 7, 3, 'minecraft:stick')
    report(s, count_of('minecraft:oak_planks') == 0 and (count_of('minecraft:stick') == 8 or near),
           'with a full inventory the crafted sticks stack or drop, nothing is lost',
           f'sticks {count_of("minecraft:stick")} dropped {near} planks {count_of("minecraft:oak_planks")}')
    cmd('clear @s')
    cmd('gamemode creative')


@scene('adv')
def sticker_chest(s):
    """A sticker on a sticky mechanical piston sticks to a chest holding 20 diamonds, pulls it back and
    pushes it out again, then lets go: the chest still holds 20 and nothing lies around."""
    from ingame_checks import q4
    x, z = 1200, ADV_Z
    p = z + 4
    arena(x, z)
    px = x + 4
    for i in (1, 2, 3):
        cmd(f'setblock {px - i} {Y} {p} create:piston_extension_pole[facing=east]')
    cmd(f'setblock {px} {Y} {p} create:sticky_mechanical_piston[facing=east,state=retracted,axis_along_first=false]')
    cmd(f'setblock {px + 1} {Y} {p} create:sticker[facing=east]')
    cmd(f'setblock {px + 5} {Y} {p} minecraft:chest[facing=south]{{Items:[{{Slot:3b,id:"minecraft:diamond",count:20}}]}}')
    cmd(f'setblock {px + 4} {Y + 1} {p} minecraft:stone')
    cmd(f'setblock {px + 4} {Y + 1} {p + 1} minecraft:stone_button[face=wall,facing=south]')
    cmd(f'setblock {px} {Y} {p + 1} create:shaft[axis=z]')

    def where(name):
        return [xx for xx in range(px, px + 8) if name in block(xx, Y, p)]

    def run(speed, want):
        cmd(f'setblock {px} {Y} {p + 2} minecraft:air')
        wait_ticks(2)
        cmd(f'setblock {px} {Y} {p + 2} create:creative_motor[facing=north]{{ScrollValue:{speed}}}')
        for _ in range(30):
            wait_ticks(10)
            if where('sticker') == [want]:
                break
        wait_ticks(10)

    run(64, px + 4)
    q4.press_button(px + 4, Y + 1, p)
    report(s, 'extended=true' in block(px + 4, Y, p), 'the sticker sticks to the chest', block(px + 4, Y, p))
    wait_ticks(25)
    run(-64, px + 1)
    report(s, where('chest') == [px + 2], 'the retracting piston pulls the chest back', f'chest {where("chest")}')
    run(64, px + 4)
    q4.press_button(px + 4, Y + 1, p)
    wait_ticks(25)
    run(-64, px + 1)
    ch = where('chest')
    items = nbt(ch[0], Y, p, 'Items') if ch else ''
    drops = all_items_near(px + 3, Y, p, 6)
    report(s, ch == [px + 5] and 'count: 20' in items and not drops,
           'out again and let go: the chest stays out, with its 20 diamonds, nothing dropped',
           f'chest {ch} {items[:120]} drops {drops}')


@scene('adv')
def coupled_cart_punch(s):
    """A chest platform on two coupled carts (two powered regular assemblers, so it stands still); a
    survival player punches the back cart until it breaks: the contraption is put down, the chest keeps
    its 5 diamonds, the broken cart drops one minecart and nothing else is doubled."""
    from ingame_checks import q4
    x, z = 1500, ADV_Z
    r = z + 2
    cmd('ride @s dismount')
    arena(x, z)
    cmd(f'fill {x + 1} {Y} {r} {x + 15} {Y} {r} minecraft:rail[shape=east_west]')
    cmd(f'setblock {x} {Y} {r} minecraft:stone')
    cmd(f'setblock {x + 16} {Y} {r} minecraft:stone')
    for ax in (x + 3, x + 6):
        cmd(f'setblock {ax} {Y} {r} create:cart_assembler[shape=east_west,rail_type=controller_rail,'
            'backwards=true,powered=false]')
    for ax in (x + 3, x + 6):
        q4.place_cart(ax, Y, r)
    carts = q4.carts_in(x, r, 16, 1)
    report(s, len(carts) == 2, 'a cart in each assembler', carts)
    cmd(f'fill {x + 3} {Y + 1} {r} {x + 6} {Y + 1} {r} minecraft:oak_planks')
    cmd(f'setblock {x + 6} {Y + 2} {r} minecraft:chest[facing=south]{{Items:[{{Slot:0b,id:"minecraft:diamond",count:5}}]}}')
    said = q4.glue((x + 3, Y + 1, r), (x + 6, Y + 2, r), 'south', (x + 4.5, Y, r + 2.5))
    q4.goto(x + 4.5, Y, r + 4.5)
    cmd(f'fill {x + 3} {Y} {r - 1} {x + 6} {Y} {r - 1} minecraft:redstone_block')
    wait_ticks(10)
    lifted = 'air' in block(x + 6, Y + 2, r)
    report(s, lifted, 'powered, the platform rides the two carts', f'{said} {block(x + 6, Y + 2, r)}')
    if not lifted:
        return
    for _ in range(20):  # they run east off the assemblers and stop at the end of the line
        wait_ticks(10)
        carts = q4.carts_in(x, r, 18, 1)
        if len(carts) == 2 and min(c[0] for c in carts) > x + 8.5:
            break
    report(s, None, 'carts after the launch', carts)
    back = min(carts, key=lambda c: c[0]) if carts else (x + 3.5, Y, r + 0.5)
    cmd('gamemode survival')
    cmd('clear @s')
    cmd('item replace entity @s hotbar.0 with minecraft:iron_sword')
    ctl('select', 1)
    q4.goto(back[0], Y, r + 2.2)
    time.sleep(0.5)
    aimed = []
    for _ in range(6):
        cs = q4.carts_in(x, r, 18, 1)
        if cs:
            back = min(cs, key=lambda c: c[0])
        cmd(f'tp @s {back[0]} {Y} {r + 2.2}')
        wait_ticks(2)
        ctl('look-at', back[0], Y + 0.4, back[2])
        wait_ticks(3)
        aimed.append(ctl('state', check=False).get('looking_at'))
        ctl('mouse', 'left', 'click')
        wait_ticks(15)
        if len(q4.carts_in(x, r, 18, 1)) < 2:
            break
    report(s, None, 'what the crosshair was on at each hit', str(aimed)[:300])
    wait_ticks(20)
    left = q4.carts_in(x, r, 18, 1)
    report(s, len(left) == 1, 'punches break the back cart', left)
    wait_ticks(20)
    chest = q4.find_block('chest', range(x + 1, x + 17), [Y + 1, Y + 2, Y + 3], range(r - 1, r + 2))
    items = nbt(*chest, 'Items') if chest else ''
    drops = all_items_near(x + 9, Y, r, 9) + [('picked up minecart', count_of('minecraft:minecart'))]
    report(s, chest is not None and 'count: 5' in items, 'the contraption is put down, the chest has its 5 diamonds',
           f'{chest} {items[:100]}')
    carts_dropped = sum(c for i, c in drops if 'minecart' in i)
    report(s, carts_dropped <= 1 and not any(i == 'minecraft:diamond' for i, _ in drops),
           'only the broken cart drops (one minecart), no diamonds lie around', drops)
    shot(f'{s}_after', frm=(x + 10.5, Y + 2, r + 5.5), at=(x + 10.5, Y + 1, r + 0.5))
    cmd('gamemode creative')


@scene('adv')
def train_fuel_kinds(s):
    """Train fuel from a carried chest holding only dirt: no burn, 21 m/s. Then a lava bucket goes in:
    30 m/s (Create's burnFuel takes any furnace fuel, and gives the bucket back)."""
    from ingame_checks import q5, t4
    x, z = 0, ADV_Z + 400
    built = q5.train_with_chest(x, z, 'Q8Fuel', 520)
    if isinstance(built, str):
        report(s, False, 'a one-carriage train with a chest is assembled', built)
        return
    station, front, tid = built
    cmd('gamemode survival')
    cmd('clear @s')
    controls = (x - 1, Y + 3, z + 4)

    def drive(shift, ticks):
        cmd(f'tp @s {x + 0.5 + shift} {Y + 3} {z + 4.5}')
        wait_ticks(20)
        bar = q5.click_controls((controls[0] + shift, controls[1], controls[2]))
        ctl('key', 'w', 'down')
        top = None
        for _ in range(ticks // 20):
            wait_ticks(20)
            sp, f, _ = t4.train_line(tid)
            if sp is not None:
                top = sp if top is None else max(top, sp)
        ctl('key', 'w', 'up')
        stop = time.time() + 30
        ctl('key', 's', 'down')
        while time.time() < stop:
            sp, f, _ = t4.train_line(tid)
            if sp is not None and abs(sp) < 0.3:
                break
            time.sleep(0.2)
        ctl('key', 's', 'up')
        wait_ticks(20)
        ctl('key', 'shift', 'down')
        wait_ticks(5)
        ctl('key', 'shift', 'up')
        wait_ticks(10)
        _, f, _ = t4.train_line(tid)
        return top, bar, (f[0] - front[0]) if f else shift

    def put(item, shift):
        cmd(f'give @s {item} 1')
        wait_ticks(4)
        to_hand(item)
        chest = (x + 1 + shift, Y + 3, z + 4)
        cmd(f'tp @s {x + 1.5 + shift} {Y + 3} {z + 5.5}')
        wait_ticks(10)
        ctl('look-at', chest[0] + 0.5, chest[1] + 0.5, chest[2] + 0.6)
        wait_ticks(3)
        ctl('mouse', 'right', 'click')
        ctl('wait-for', 'screen', 'container', '--timeout', 10, check=False)
        time.sleep(0.5)
        inv = [sl for sl in inv_slots() if sl['item'] == item]
        if inv:
            ctl('click-slot', inv[0]['slot'], 'shift')
            time.sleep(0.4)
        ctl('close', check=False)
        wait_ticks(5)
        return count_of(item) == 0

    ok = put('minecraft:dirt', 0)
    top, bar, shift = drive(0, 200)
    report(s, ok and top is not None and abs(top - 21.0) < 0.6, 'dirt in the chest is no fuel: tops out at 21 m/s', f'{bar} {top}')
    ok = put('minecraft:lava_bucket', shift)
    report(s, ok, 'the lava bucket goes into the carried chest', f'shift {shift:.2f}')
    top, bar, shift = drive(shift, 240)
    report(s, top is not None and abs(top - 30.0) < 0.6, 'a lava bucket in the chest is fuel: 30 m/s', f'{bar} {top}')
    shot(f'{s}_hud', hud=True)
    cmd('gamemode creative')


@scene('adv')
def chain_ride_break(s):
    """Riding a chain conveyor with the wrench, the far conveyor is broken under the rider: they drop
    off and land (not stuck in the air, no fall damage beyond vanilla's from ~3 blocks)."""
    from ingame_checks import l2, q3
    x, z = 1800, ADV_Z
    l2.arena(x, z)
    a, b = (x + 2, Y + 3, z + 8), (x + 12, Y + 3, z + 8)
    cmd(f'fill {a[0]} {Y} {a[2]} {a[0]} {Y + 1} {a[2]} minecraft:stone')
    cmd(f'setblock {a[0]} {Y + 2} {a[2]} create:creative_motor[facing=up]{{ScrollValue:64}}')
    cmd(f'fill {b[0]} {Y} {b[2]} {b[0]} {Y + 2} {b[2]} minecraft:stone')
    cmd(f'setblock {a[0]} {a[1]} {a[2]} create:chain_conveyor')
    cmd(f'setblock {b[0]} {b[1]} {b[2]} create:chain_conveyor')
    l2.survival([(l2.CHAIN, 8), ('create:wrench', 1)])
    cmd('effect clear @s')
    to_hand(l2.CHAIN)
    l2.place_on(*a, 'south', (a[0] + 0.5, Y, a[2] + 2.5))
    l2.place_on(*b, 'south', (b[0] + 0.5, Y, b[2] + 2.5))
    wait_ticks(20)
    to_hand('create:wrench')
    cmd(f'tp @s {x + 4.5} {Y} {z + 11}')
    time.sleep(0.5)
    ctl('look-at', x + 4.5, Y + 3.375, z + 9.22)
    time.sleep(0.5)
    ctl('mouse', 'right', 'click')
    wait_ticks(30)
    riding = q3.player_pos()
    report(s, riding[1] > Y + 0.4, 'the wrench click hangs the player on the chain', riding)
    hp = cmd('data get entity @s Health')
    chains0 = count_of(l2.CHAIN)
    # The player, still hanging on, mines the far conveyor (a pickaxe, survival).
    cmd('item replace entity @s hotbar.8 with minecraft:iron_pickaxe')
    ctl('select', 9)
    ctl('look-at', b[0] + 0.5, b[1] + 0.5, b[2] + 0.5)
    ctl('break', *b, '--timeout', 10, check=False)
    report(s, None, 'the far conveyor after the break', block(*b))
    wait_ticks(60)
    end = q3.player_pos()
    hp2 = cmd('data get entity @s Health')
    report(s, abs(end[1] - Y) < 0.2, 'with the far conveyor broken the rider lets go and lands', f'{riding} -> {end}')
    report(s, None, 'health before / after the drop', f'{hp.split()[-1:]} -> {hp2.split()[-1:]}')
    wait_ticks(20)
    floor_items = all_items_near(x + 7, Y, z + 8, 9)
    chains = sum(c for i, c in floor_items if 'chain' in i) + count_of(l2.CHAIN) - chains0
    report(s, chains >= 1, 'the broken conveyor drops its chains (on the floor or picked up)',
           f'{chains}: inventory {chains0} -> {count_of(l2.CHAIN)}, floor {floor_items}')
    cmd('gamemode creative')


@scene('adv')
def ticker_craft_short(s):
    """The request screen's craft offer when the network holds only 5 iron (9 needed for a block):
    no package goes out and the chest keeps its 5 (Create offers only what the stock can make)."""
    from ingame_checks import q3
    orig = q3.cmd
    q3.cmd = lambda line: orig(line.replace('iron_ingot",count:18', 'iron_ingot",count:5'))
    old_shots = q3.SHOTS
    q3.SHOTS = SHOTS / s
    try:
        res = q3.check_craft_order()
    finally:
        q3.cmd = orig
        q3.SHOTS = old_shots
    for what, ok, detail in res:
        if 'block of iron comes out' in what:
            report(s, not ok, 'with 5 iron no block of iron is crafted', detail)
        elif 'exactly 9' in what:
            report(s, '5 left' in str(detail), 'the network chest keeps its 5 iron', detail)
        elif what.startswith('(shot)'):
            report(s, None, what, detail)
        else:
            report(s, ok, what, detail)


@scene('adv')
def schematic_chest_print(s):
    """A schematic of a chest with diamonds printed by a survival cannon: Create prints the chest
    empty (BlockHelper.prepareBlockEntityData: no #safe_nbt, no writer), so a cannon can't copy items."""
    from ingame_checks import q2
    build = {(0, 0, 0): ('minecraft:stone_bricks', {}), (1, 0, 0): ('minecraft:chest', {'facing': 'south'})}
    name = 'q8_chest.nbt'
    q2.write_file(name, build, (2, 1, 1))
    # The chest's items in the file, as a save with the quill writes them.
    path = q2._sc1.FOLDER() / name
    _, root = q2.nbtfile.read(path)
    for b in root['blocks'][1][1]:
        if b['pos'][1][1] == [1, 0, 0]:
            b['nbt'] = (10, {'id': (8, 'minecraft:chest'),
                             'Items': (9, (10, [{'Slot': (1, 0), 'id': (8, 'minecraft:diamond'), 'count': (3, 7)}]))})
    q2.nbtfile.write(path, '', root)
    anchor, cannon, got = q2.print_file(name, q2.X0 + 900, {'minecraft:stone_bricks': 4, 'minecraft:chest': 2})
    report(s, got == 'finished', 'the cannon prints the chest schematic', f'{got} {anchor}')
    if anchor:
        items = nbt(anchor[0] + 1, anchor[1], anchor[2], 'Items')
        report(s, 'diamond' not in items, 'the printed chest is empty (no items copied)', f'{block(anchor[0] + 1, anchor[1], anchor[2])} {items[:120]}')



@scene('adv')
def belt_drop_standing(s):
    """A survival player standing on a running belt drops 20 slabs at their feet (C5's stand): Create's
    belt takes an item that lands on it (BeltBlock.updateEntityAfterFallOn), so they ride off before
    the 40-tick pickup delay ends and the player doesn't get them back."""
    x, z = 2100, ADV_Z
    arena(x, z)
    bx, bz = x + 2, z + 6
    cmd(f'setblock {bx} {Y} {bz - 1} create:creative_motor[facing=south]{{ScrollValue:-32}}')
    cmd(f'setblock {bx} {Y} {bz} create:shaft[axis=z]')
    cmd(f'setblock {bx + 8} {Y} {bz} create:shaft[axis=z]')
    cmd('gamemode survival')
    cmd('clear @s')
    cmd('give @s create:belt_connector 1')
    wait_ticks(5)
    to_hand('create:belt_connector')
    click_face(bx, Y, bz, face='south', stand=(bx + 0.5, Y, bz + 2.5))
    click_face(bx + 8, Y, bz, face='south', stand=(bx + 8.5, Y, bz + 2.5))
    cmd(f'setblock {bx + 9} {Y} {bz} minecraft:chest[facing=west]')
    wait_ticks(10)
    report(s, speed(bx, Y, bz) != 0 and 'belt' in block(bx + 4, Y, bz), 'a running belt', f'{speed(bx, Y, bz)} {block(bx, Y, bz)}')
    for how in ('standing on the belt', 'on a barrier above it'):
        cmd('clear @s minecraft:stone_slab')
        cmd('give @s minecraft:stone_slab 20')
        if how.startswith('on a barrier'):
            cmd(f'setblock {bx + 1} {Y + 1} {bz} minecraft:barrier')
            cmd(f'tp @s {bx + 1.5} {Y + 2} {bz + 0.5}')
        else:
            cmd(f'tp @s {bx + 1.5} {Y + 2} {bz + 0.5}')
        time.sleep(0.6)
        to_hand('minecraft:stone_slab', 20)
        ctl('look', 0, 90)
        time.sleep(0.3)
        ctl('drop', 'all')
        wait_ticks(15)
        inv = ' '.join(nbt(bx + i, Y, bz, 'Inventory') for i in (0,))
        ents = all_items_near(bx + 4, Y, bz, 6)
        pos = ctl('state', check=False).get('player', {}).get('position')
        report(s, None, f'{how}: 15 ticks after the drop (belt inventory; item entities; player)',
               f'{inv[:200]} | {ents} | {pos}')
        wait_ticks(60)
        back = count_of('minecraft:stone_slab')
        cmd(f'setblock {bx + 1} {Y + 1} {bz} minecraft:air')
        cmd(f'tp @s {bx + 4.5} {Y} {bz + 3.5}')
        wait_ticks(200)
        chest = nbt(bx + 9, Y, bz, 'Items')
        report(s, back == 0, f'{how}: the belt takes the slabs, the player does not get them back',
               f'player has {back}; chest {chest[:120]}; floor {all_items_near(bx + 4, Y, bz, 8)}')
        cmd(f'data merge block {bx + 9} {Y} {bz} {{Items:[]}}')
        cmd('kill @e[type=item,distance=..20]')
    cmd('gamemode creative')


def math_floor(v):
    import math
    return math.floor(v)


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument('only', nargs='*')
    p.add_argument('--list', action='store_true')
    p.add_argument('--keep', action='store_true')
    p.add_argument('--resources', type=Path, default=lib.DEFAULT_RESOURCES)
    a = p.parse_args()
    if a.list:
        print('\n'.join(SCENES))
        sys.exit(0)
    names = [n for n in SCENES if not a.only or any(n == w or n.startswith(w) for w in a.only)]
    lib.RESOURCES[0] = a.resources
    xvfb = lib.up(a.resources, 'ingame')  # reload_world reopens 'ingame'
    cmd('scoreboard objectives add q1 dummy')
    try:
        for n in names:
            SCENES[n]()
    finally:
        out = SHOTS.parent / 'q1-explore.log'
        with out.open('a') as f:
            f.write('\n'.join(RESULTS) + '\n')
        if not a.keep:
            ctl('quit', check=False)
            time.sleep(3)
            if xvfb:
                xvfb.terminate()
