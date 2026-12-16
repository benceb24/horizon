"""In-game checks of package T3: bogeys, the station and train assembly (see ingame.py; helpers in
ingame_lib.py).

A player lays a row of track, clicks a station item on it and places the station beside it: the
station shows its flag and track overlay. Its screen opens on a click and renames it. "Create
train" puts it in assembly mode: casing clicked on the track makes bogeys (survival needs the
casing), the wrench switches a bogey's size, a lone bogey fails with Create's message, a glued
wagon with controls assembles into a train (the blocks become one moving structure), the train
survives a reload, and disassembly puts every block back where it was. Screenshots go to
.local/create-95/shots/t3 (CREATE_SHOTS overrides): look at them.
"""
import json
import os
import re
import time
from pathlib import Path

from ingame_lib import *  # noqa: F401,F403
from ingame_checks.t1 import tp_settled

SHOTS = Path(os.environ.get('CREATE_SHOTS', '/home/benceb/workspaces/horizon/.local/create-95/shots/t3'))
TRACK = 'create:track'
STATION = 'create:track_station'
DIRS = {'east': (1, 0), 'west': (-1, 0), 'south': (0, 1), 'north': (0, -1)}


def shot(name, hud=False):
    SHOTS.mkdir(parents=True, exist_ok=True)
    path = SHOTS / f'{name}.png'
    if hud:
        ctl('screenshot', str(path))
    else:
        clean_shot(path)
    return str(path)


def click_block(x, y, z, face='up', stand=None, sneak=False):
    """Right-clicks a face of the block at x y z with what is in hand, standing at `stand`."""
    if stand:
        cmd(f'tp @s {stand[0]} {stand[1]} {stand[2]}')
        time.sleep(0.4)
    ctl('look-at-block', x, y, z, face)
    time.sleep(0.3)
    if sneak:
        ctl('key', 'shift', 'down')
        time.sleep(0.2)
    ctl('mouse', 'right', 'click')
    if sneak:
        time.sleep(0.2)
        ctl('key', 'shift', 'up')
    wait_ticks(4)


def click_track(x, z, from_dx, from_dz, y=Y):
    """Right-clicks the track at x y z with what is in hand, standing off along (from_dx, from_dz)
    (as T2's check does)."""
    tp_settled(x + 0.5 + 2.5 * from_dx, y, z + 0.5 + 2.5 * from_dz)
    ctl('look-at', x + 0.5, y + 0.1, z + 0.5)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(4)


def gui_size():
    """The GUI's scaled size: `guiScale` from the options, auto as vanilla's `calculateScale` picks it
    (the largest scale leaving at least 320 by 240) for the 1280 by 720 window."""
    w, h = 1280, 720
    opt = ctl('options-get', 'guiScale', check=False)
    scale = 0
    try:
        scale = int(json.dumps(opt).split('"value":')[1].split(',')[0].strip(' }"'))
    except (IndexError, ValueError):
        scale = 0
    if scale <= 0:
        scale = 1
        while w // (scale + 1) >= 320 and h // (scale + 1) >= 240:
            scale += 1
    return w / scale, h / scale


def window(w, h):
    sw, sh = gui_size()
    return (sw - w) // 2, (sh - h) // 2


def screen_name():
    return ctl('status', check=False).get('screen')


def station_data(pos):
    return nbt(*pos)


def assembly_info(pos):
    """(direction, length, bogey offsets) of the station's synced assembly area."""
    text = nbt(*pos, 'HorizonAssembly')
    d = re.search(r'Dir: "(\w+)"', text)
    length = re.search(r'Length: (-?\d+)', text)
    bogeys = re.search(r'Bogeys: \[I;?\s*([-\d, ]*)\]', text)
    offs = [int(v) for v in bogeys.group(1).replace(' ', '').split(',') if v] if bogeys else []
    return (d.group(1) if d else None, int(length.group(1)) if length else 0, offs, text)


def blocks_in(x0, y0, z0, x1, y1, z1):
    out = {}
    for x in range(x0, x1 + 1):
        for y in range(y0, y1 + 1):
            for z in range(z0, z1 + 1):
                out[(x, y, z)] = block(x, y, z)
    return out


def check_station_assembly():
    x, z = 160, 0
    arena(x, z)
    out = []
    # The track: a row east-west at z+4.
    cmd(f'fill {x - 8} {Y} {z + 4} {x + 16} {Y} {z + 4} {TRACK}[shape=xo]')
    wait_ticks(5)
    target = (x + 4, Y, z + 4)
    # The station item clicked on the track from its west side, looking east, then placed beside it.
    hold(STATION, 4)
    click_track(target[0], target[2], -1, 1)
    station = (x + 4, Y, z + 6)
    click_block(station[0], Y - 1, station[2], stand=(x + 4.5, Y, z + 8.5))
    data = station_data(station)
    out.append(('the station placed with its item is bound to the track', 'TargetTrack' in data,
                f'{block(*station)} {data[-200:]}'))
    cmd(f'tp @s {x + 7.5} {Y + 2} {z + 7.5}')
    ctl('look-at', x + 4.5, Y, z + 4.5)
    time.sleep(1.5)
    out.append(('screenshot of the station: flag and track overlay (look at it)', True, shot('station_overlay')))

    # The station's screen: an empty-hand click opens it.
    to_hand_empty()
    click_block(*station, face='south', stand=(x + 4.5, Y, z + 8.5))
    time.sleep(0.8)
    out.append(('a click on the station opens its screen', screen_name() not in (None, 'playing'), str(screen_name())))
    out.append(('screenshot of the station screen (look at it)', True, shot('station_screen', hud=True)))
    # Rename it: a click on the title line, the new name typed, Enter.
    left, top = window(200, 127)
    ctl('click-at', left + 100, top + 7)
    time.sleep(0.3)
    ctl('type', 'Central')
    ctl('key', 'enter', 'tap')
    wait_ticks(10)
    named = nbt(*station, 'HorizonStationName')
    out.append(('the name typed in its screen names the station', 'Central' in named, named))
    # "Create train": the new train button switches to assembly mode.
    ctl('click-at', left + 84 + 13, top + 65 + 9)
    time.sleep(0.8)
    out.append(('screenshot of the assembly screen (look at it)', True, shot('assembly_screen', hud=True)))
    ctl('close', check=False)
    wait_ticks(30)
    state = block(*station)
    out.append(('"create train" puts the station in assembly mode', 'assembling=true' in state, state))
    d, length, offs, text = assembly_info(station)
    out.append(('the assembly area runs along the track', d in DIRS and length > 5, text[-200:]))
    if d not in DIRS:
        return out
    dx, dz = DIRS[d]

    def track_at(i):
        return (target[0] + dx * (i + 1), Y, target[2] + dz * (i + 1))

    def look_along(y_off=0):
        mid = track_at(2)
        # A barrier to stand on: a creative player falls otherwise.
        cmd(f'setblock {mid[0]} {Y + 5} {z + 12} minecraft:barrier')
        cmd(f'tp @s {mid[0] + 0.5} {Y + 6} {z + 12.5}')
        ctl('look-at', mid[0] + 0.5, Y + y_off, z + 4.5)

    look_along()
    time.sleep(1.5)
    out.append(('screenshot of the assembly overlay on the track (look at it)', True, shot('assembly_overlay')))

    # Survival without casing: Create's message.
    cmd('gamemode survival')
    to_hand_empty()
    t0 = track_at(0)
    click_track(t0[0], t0[2], 0, 1)
    bar = action_bar()
    out.append(('survival, no casing: "requires casing"', 'casing' in bar.lower(), bar))
    # With casing: a bogey on the track, one casing used.
    hold('create:railway_casing', 8)
    click_track(t0[0], t0[2], 0, 1)
    bogey0 = (t0[0], Y + 1, t0[2])
    bar = action_bar()
    left_casing = count_of('create:railway_casing')
    out.append(('casing on the station\'s first track makes a small bogey, one casing used',
                'small_bogey' in block(*bogey0) and left_casing == 7, f'{block(*bogey0)} {bar} casing {left_casing}'))
    cmd('gamemode creative')
    # One bogey alone: "nothing attached".
    click_block(*station, face='south', stand=(x + 4.5, Y, z + 8.5))
    time.sleep(0.8)
    left, top = window(200, 178)
    ctl('click-at', left + 94 + 13, top + 178 - 24 + 9)
    wait_ticks(10)
    time.sleep(0.5)
    failure = nbt(*station, 'LastException')
    out.append(('a lone bogey fails with Create\'s message ("nothing attached")', 'nothing_attached' in failure, failure))
    out.append(('screenshot of the failure in the assembly screen (look at it)', True, shot('assembly_failed', hud=True)))
    ctl('close', check=False)
    wait_ticks(5)
    # A second bogey too close is refused (the click passes), four blocks on is a bogey.
    t4 = track_at(4)
    click_track(t4[0], t4[2], 0, 1)
    bogey1 = (t4[0], Y + 1, t4[2])
    out.append(('casing four blocks on makes the second bogey', 'bogey' in block(*bogey1), block(*bogey1)))
    # The wrench switches a bogey's size.
    hold('create:wrench', 1)
    click_block(*bogey1, face='south', stand=(t4[0] + 0.5, Y, t4[2] + 2.5))
    out.append(('the wrench makes the second bogey large', 'large_bogey' in block(*bogey1), block(*bogey1)))
    click_block(*bogey1, face='south', stand=(t4[0] + 0.5, Y, t4[2] + 2.5))
    out.append(('again: small', 'small_bogey' in block(*bogey1), block(*bogey1)))
    look_along(2)
    time.sleep(1.5)
    out.append(('screenshot of the two bogeys on the track (look at it)', True, shot('bogeys')))

    # The wagon: planks over the bogeys, controls on top facing the assembly direction, glued.
    xa, xb = sorted((bogey0[0], bogey1[0]))
    za, zb = sorted((bogey0[2], bogey1[2]))
    cmd(f'fill {xa} {Y + 2} {za} {xb} {Y + 2} {zb} minecraft:oak_planks')
    cmd(f'setblock {bogey1[0]} {Y + 3} {bogey1[2]} create:controls[facing={d}]')
    cmd(f'setblock {bogey0[0]} {Y + 3} {bogey0[2]} minecraft:oak_fence')
    wait_ticks(3)
    hold('create:super_glue', 1)
    cmd(f'tp @s {(xa + xb) / 2 + 0.5} {Y + 1} {z + 8.5}')
    time.sleep(0.5)
    ctl('look-at-block', *bogey0, 'south')
    wait_ticks(4)
    ctl('mouse', 'right', 'click')
    wait_ticks(2)
    ctl('look-at-block', bogey1[0], Y + 3, bogey1[2], 'south')
    wait_ticks(4)
    ctl('mouse', 'right', 'click')
    wait_ticks(4)
    glue = action_bar()
    before = blocks_in(xa - 1, Y + 1, za - 1, xb + 1, Y + 3, zb + 1)
    # Assemble.
    to_hand_empty()
    click_block(*station, face='south', stand=(x + 4.5, Y, z + 8.5))
    time.sleep(0.8)
    left, top = window(200, 178)
    ctl('click-at', left + 94 + 13, top + 178 - 24 + 9)
    wait_ticks(20)
    time.sleep(0.5)
    taken = all('air' in block(*p) for p, s in before.items() if 'air' not in s)
    report = cmd('create trains')
    out.append(('the glued wagon with controls assembles: its blocks leave the level, the report lists a train',
                taken and 'Nearest Trains' in report, f'glue: {glue}; {nbt(*station, "LastException")[-150:]} {report[-300:]}'))
    out.append(('screenshot of the station screen with the train (look at it)', True, shot('station_with_train', hud=True)))
    out.append(('the station screen shows the train (a train name field)', 'HorizonTrain' in nbt(*station), nbt(*station, 'HorizonTrain')))
    ctl('close', check=False)
    wait_ticks(5)
    look_along(2)
    time.sleep(1.5)
    out.append(('screenshot of the assembled train (look at it)', True, shot('train')))
    # A reload keeps the parked train.
    reload_world()
    report = cmd('create trains')
    out.append(('the parked train survives a reload', 'Nearest Trains' in report and 'HorizonTrain' in nbt(*station), report[-300:]))
    # Disassembly: the station screen's disassemble button.
    to_hand_empty()
    click_block(*station, face='south', stand=(x + 4.5, Y, z + 8.5))
    time.sleep(0.8)
    left, top = window(200, 127)
    ctl('click-at', left + 94 + 13, top + 65 + 9)
    wait_ticks(20)
    time.sleep(0.5)
    ctl('close', check=False)
    wait_ticks(10)
    after = blocks_in(xa - 1, Y + 1, za - 1, xb + 1, Y + 3, zb + 1)
    diff = {p: (before[p], after[p]) for p in before if before[p].split('[')[0] != after[p].split('[')[0]}
    out.append(('disassembly puts every block back where it was', not diff, json.dumps({str(k): v for k, v in diff.items()})[:400]))
    out.append(('after disassembly the station is in assembly mode again', 'assembling=true' in block(*station), block(*station)))
    look_along(2)
    time.sleep(1.5)
    out.append(('screenshot after disassembly (look at it)', True, shot('disassembled')))
    return out


CHECKS = {
    'station_assembly': check_station_assembly,
}
SMOKE = []
