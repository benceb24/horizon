"""In-game checks of package T5: driving trains by hand, the HUD, train sounds, doors at stations
(see ingame.py; helpers in ingame_lib.py).

A train is built as T4's check builds it (station, casing bogeys, glued planks, controls on the
first carriage), then a survival player stands on the carriage, right-clicks the controls with an
empty hand and drives with the keys alone: W speeds up, S brakes, the mouse wheel lowers the
throttle, holding space near a second station pulls the train in and stops it there, the sprint
key blows the whistle, sneak lets go. A sliding door on the carriage opens the platform door in
front of it at the station. A junction: holding D takes the branch, A keeps to the main line.
Speeds and positions are read with `/c train <id>` over game time. Screenshots go to
.local/create-95/shots/t5 (CREATE_SHOTS overrides): look at them.
"""
import json
import os
import re
import time
from pathlib import Path

from ingame_lib import *  # noqa: F401,F403
from ingame_checks import t1
from ingame_checks import t4
from ingame_checks import p1

SHOTS = Path(os.environ.get('CREATE_SHOTS', '/home/benceb/workspaces/horizon/.local/create-95/shots/t5'))
DOOR = 'create:train_door'


def shot(name, hud=True):
    SHOTS.mkdir(parents=True, exist_ok=True)
    path = SHOTS / f'{name}.png'
    if hud:
        ctl('screenshot', str(path))
    else:
        clean_shot(path)
    return str(path)


def key(name, action):
    ctl('key', name, action)


def speed_of(name):
    s, f, line = t4.train_line(name)
    return s, f, line


def sample(name, ticks, step=10):
    """(game time, speed, front x) every `step` ticks for `ticks`."""
    out = []
    for _ in range(max(1, ticks // step)):
        s, f, _ = speed_of(name)
        out.append((t4.game_time(), s, f[0] if f else None, f[2] if f else None))
        wait_ticks(step)
    return out


def door_states(x, y, z):
    return block(x, y, z)


def put_door(x, y, z, facing='north'):
    for half, dy in (('lower', 0), ('upper', 1)):
        cmd(f'setblock {x} {y + dy} {z} {DOOR}[facing={facing},half={half},hinge=left,open=false,powered=false,visible=true]')


def bar_showing(want, ticks=40):
    """The action bar once it shows `want`, or after `ticks` game ticks. The client shows the
    server's answer to a click when its next frame reads the packet; on a loaded machine that came
    after a fixed 6-tick read (Q5: the server toggled every click, the client took control, and the
    read still saw the old bar or none). This waits for the answer; it never clicks again."""
    bar = action_bar()
    for _ in range(ticks // 2):
        if want in bar:
            break
        wait_ticks(2)
        bar = action_bar()
    return bar


def take_control(controls, stand):
    """Stands at `stand` on the carriage and right-clicks the controls with an empty hand."""
    to_hand_empty()
    tp_settled(*stand)
    wait_ticks(4)
    ctl('look-at', controls[0] + 0.5, controls[1] + 0.4, controls[2] + 0.5)
    wait_ticks(4)
    st = ctl('state', check=False) or {}
    ctl('mouse', 'right', 'click')
    wait_ticks(2)
    bar = bar_showing('Now controlling')
    if 'Now controlling' not in bar:
        # Where the client had the player and what it aimed at, for the failed check's detail.
        pos = (ctl('status', check=False).get('player') or {}).get('position')
        bar = f'{bar} (client player {pos}, looking at {st.get("looking_at")})'
    return bar


def check_drive():
    """Takes control by clicking, W/S, the wheel, space near a station, the whistle, sneak."""
    x, z = 8400, 8400
    name = 'T5Drive'
    D = 120
    out = []
    t4.floor(x - 32, z, x + 162, z + 12)
    t4.lay_row(x - 30, x + 160, z + 4)
    wait_ticks(10)
    # The second station first, so the first one's train is the one assembled.
    st_b, stand_b, err = t4.place_station(x + D, z, 'Bravo')
    if err:
        out.append(('the second station is placed', False, err))
        return out
    station, stand, err = t4.place_station(x, z, name)
    if err:
        out.append(('the station is placed', False, err))
        return out
    # Counted from before the train exists: its wheel loops start when the client first sees it.
    p1.reset()
    # A train door on the first carriage's south side (x+1), glued with the rest.
    cmd(f'setblock {x + 1} {Y + 1} {z + 5} minecraft:air')
    front, details = assemble_with_door(x, z, station, stand, name)
    out.append(('a two-carriage train with controls and a door is assembled', front is not None, str(details)[:300]))
    if front is None:
        return out
    tid = details[0]
    # The platform door at the second station, where the carriage door will stand.
    cmd(f'fill {x + 1 + D} {Y} {z + 5} {x + 1 + D} {Y + 1} {z + 5} minecraft:stone')
    put_door(x + 1 + D, Y + 2, z + 5)
    cmd('gamemode survival')
    controls = (x - 1, Y + 3, z + 4)
    bar = take_control(controls, (x + 0.5, Y + 3, z + 4.5))
    out.append(('right-clicking the carried controls takes control ("Now controlling")',
                'Now controlling' in bar or 'start_controlling' in bar, bar))
    p_before = t4.player_pos()
    # W: it speeds up while held.
    key('w', 'down')
    samples = sample(tid, 60, 10)
    p_after = t4.player_pos()
    speeds = [s for _, s, _, _ in samples]
    rising = all(b is not None and a is not None and b >= a for a, b in zip(speeds, speeds[1:])) and speeds[-1] > 3
    out.append(('holding W speeds the train up', rising, f'{samples}'))
    held = p_before and p_after and abs((p_after[0] - p_before[0]) - (samples[-1][2] - samples[0][2])) < 6
    out.append(('the player is held at the controls (moves with the train, W does not walk)', bool(held),
                f'player {p_before} -> {p_after}'))
    out.append(('screenshot of the HUD while driving (speed bar, throttle, arrow)', True, shot('hud_driving')))
    key('w', 'up')
    # S: brakes.
    s0, _, _ = speed_of(tid)
    key('s', 'down')
    wait_ticks(20)
    s1, f1, _ = speed_of(tid)
    key('s', 'up')
    out.append(('holding S brakes', s0 is not None and s1 is not None and s1 < s0 - 1, f'{s0} -> {s1}'))
    # The wheel: throttle down to a third, then the top speed is a third.
    for _ in range(12):
        ctl('scroll-at', 640, 360, -1)
        time.sleep(0.05)
    wait_ticks(15)
    key('w', 'down')
    wait_ticks(80)
    s2, f2, _ = speed_of(tid)
    out.append(('the mouse wheel lowers the throttle: W tops out lower (21 m/s x 6/18 = 7 m/s)',
                s2 is not None and abs(s2 - 7.0) < 0.6, f'speed {s2} front {f2}'))
    out.append(('screenshot of the HUD with the throttle lowered', True, shot('hud_throttle')))
    # The whistle (sprint) while driving.
    key('ctrl', 'down')
    wait_ticks(10)
    key('ctrl', 'up')
    wait_ticks(25)
    sounds, _ = p1.client_counts()
    out.append(('the train sounds while it drives: steam chuffs and the wheel loops (client counts)',
                sounds.get('create:steam', 0) >= 5 and sounds.get('create:train2', 0) >= 1 and sounds.get('create:train', 0) >= 1,
                str({k: v for k, v in sounds.items() if 'train' in k or 'steam' in k or 'whistle' in k})))
    out.append(('the sprint key blows the train whistle (the large whistle: whistle_train_manual_low)',
                sounds.get('create:whistle_train_manual_low', 0) >= 1 and sounds.get('create:whistle_train_manual_low_end', 0) >= 1,
                str({k: v for k, v in sounds.items() if 'whistle' in k})))
    # Space near the second station: approach and stop there.
    want_front = front[0] + D
    end = time.time() + 60
    while time.time() < end:
        _, f, _ = speed_of(tid)
        if f and f[0] > want_front - 30:
            break
        time.sleep(0.2)
    key('space', 'down')
    wait_ticks(4)
    out.append(('screenshot of the approach prompt bar', True, shot('hud_approach')))
    key('w', 'up')
    end = time.time() + 40
    s, f, line = None, None, ''
    while time.time() < end:
        s, f, line = speed_of(tid)
        if s == 0.0 and f and f[0] > want_front - 5:
            break
        time.sleep(0.3)
    wait_ticks(20)
    sounds, _ = p1.client_counts()
    out.append(('coming to rest it lets off steam (steam release on arrival)', sounds.get('create:steam_release', 0) >= 1,
                str({k: v for k, v in sounds.items() if 'steam' in k or 'extinguish' in k})))
    out.append(('holding space near the second station pulls in and stops at it',
                s == 0.0 and f is not None and abs(f[0] - want_front) < 0.6, f'want front x {want_front}; {line}'))
    wait_ticks(10)
    out.append(('screenshot of "Arrived at Bravo" while holding space at the station', True, shot('hud_arrived')))
    key('space', 'up')
    # The platform door opened at the station.
    wait_ticks(5)
    door = block(x + 1 + D, Y + 2, z + 5)
    out.append(('the platform door in front of the carriage door opens at the station', 'open=true' in door, door))
    ctl('look-at', x + 1 + D + 0.5, Y + 2.5, z + 5.5)
    out.append(('screenshot of the open platform door', True, shot('door_open', hud=False)))
    # Sneak lets go; then W walks again.
    key('shift', 'down')
    wait_ticks(10)
    key('shift', 'up')
    wait_ticks(5)
    bar = bar_showing('Stopped controlling')
    out.append(('sneaking lets go ("Stopped controlling")', 'Stopped controlling' in bar or 'stop_controlling' in bar, bar))
    out += carried_door(x, z, D, tid, want_front)
    return out


def walk_north(px, pz, seconds=1.5):
    """The player stands at (px, Y+2, pz) facing north and walks forward; returns where they end."""
    cmd(f'tp @s {px:.3f} {Y + 2} {pz:.3f} 180 0')
    wait_ticks(10)
    ctl('move', 'forward', seconds)
    wait_ticks(10)
    return t4.player_pos()


def carried_door(x, z, D, tid, want_front):
    """The carried sliding door itself opens at the station (T5-1, `toggleDoor` through
    `set_structure_block`): a survival player on the platform walks north through the platform door
    and the carriage's door. After the train has left the station its door is closed again: the same
    walk at the door's new place is stopped by it."""
    out = []
    _, f, _ = speed_of(tid)
    off = (f[0] - want_front) if f else 0.0
    # A platform to walk from (the station block at x+D+4 is left alone).
    cmd(f'fill {x + D - 4} {Y} {z + 5} {x + D + 2} {Y + 1} {z + 6} minecraft:stone')
    door_x = x + 1 + D + off
    cmd('gamemode spectator')
    cmd(f'tp @s {door_x + 2.5:.3f} {Y + 4} {z + 7.5}')
    wait_ticks(10)
    ctl('look-at', door_x + 0.5, Y + 2.5, z + 4.5)
    time.sleep(0.5)
    out.append(('screenshot of the carriage door slid open at the station (from the platform)', True,
                shot('carried_door_open', hud=False)))
    cmd('gamemode survival')
    p = walk_north(door_x + 0.5, z + 6.5)
    through = p is not None and p[2] < z + 4.7
    out.append(('a player walks from the platform through the open carriage door (carried door state open)',
                through, f'train offset {off:.2f}; player ends at {p}'))
    # The train leaves: its door closes (and the platform door with it).
    cmd(f'fill {x + D + 8} {Y} {z + 5} {x + D + 38} {Y + 1} {z + 6} minecraft:stone')
    cmd(f'tp @s {x + D + 20.5} {Y + 2} {z + 9.5}')
    wait_ticks(5)
    t4.cruise(tid, 5)
    wait_ticks(40)
    t4.cruise(tid, 0)
    end = time.time() + 30
    while time.time() < end:
        s, f2, _ = speed_of(tid)
        if s == 0.0:
            break
        time.sleep(0.3)
    _, f2, line = speed_of(tid)
    wait_ticks(10)
    platform = block(x + 1 + D, Y + 2, z + 5)
    out.append(('the platform door closes when the train has left', 'open=false' in platform, platform))
    moved = (f2[0] - f[0]) if f and f2 else 0.0
    door_x2 = door_x + moved
    ok_place = 7 < moved < 30
    out.append(('the train left the station (moved 7..30 blocks)', ok_place, f'moved {moved:.2f}; {line}'))
    if ok_place:
        cmd('gamemode spectator')
        cmd(f'tp @s {door_x2 + 2.5:.3f} {Y + 4} {z + 7.5}')
        wait_ticks(10)
        ctl('look-at', door_x2 + 0.5, Y + 2.5, z + 4.5)
        time.sleep(0.5)
        out.append(('screenshot of the carriage door closed again after leaving', True, shot('carried_door_closed', hud=False)))
        cmd('gamemode survival')
        p2 = walk_north(door_x2 + 0.5, z + 6.5)
        stopped = p2 is not None and p2[2] > z + 5.1
        out.append(('the closed carriage door stops the same walk away from the station', stopped,
                    f'door x {door_x2:.2f}; player ends at {p2}'))
    return out


def assemble_with_door(x, z, station, stand, name):
    """t4.assemble with a train door in the first carriage's south side."""
    orig = t4.glue

    def glue_with_door(a, b, stand_at):
        if a[0] == x + 3:  # the first carriage (bogeys at x+3 and x-1)
            put_door(x + 1, Y + 2, z + 4)
            cmd(f'setblock {x + 2} {Y + 3} {z + 4} create:steam_whistle[facing=north,powered=false,size=large,wall=false]')
        return orig(a, b, stand_at)

    t4.glue = glue_with_door
    try:
        return t4.assemble(x, z, station, stand, name, 2)
    finally:
        t4.glue = orig


def drive_until(tid, keys, until, timeout=40):
    """Holds `keys` until `until(front)` holds; returns the last front."""
    for k in keys:
        key(k, 'down')
    end = time.time() + timeout
    f = None
    try:
        while time.time() < end:
            _, f, _ = speed_of(tid)
            if f and until(f):
                break
            time.sleep(0.2)
    finally:
        for k in keys:
            key(k, 'up')
    return f


def stop(tid, timeout=30):
    """Brakes: S while moving forward, W while moving backward (S backward drives on)."""
    s, _, _ = speed_of(tid)
    brake = 'w' if s is not None and s < 0 else 's'
    key(brake, 'down')
    end = time.time() + timeout
    try:
        while time.time() < end:
            s, f, _ = speed_of(tid)
            if s is not None and (abs(s) < 0.3 or (s > 0) == (brake == 'w')):
                break
            time.sleep(0.2)
    finally:
        key(brake, 'up')
    wait_ticks(20)
    return speed_of(tid)


def check_junction():
    """A branch curves south off the main line: W with D takes it, back with S, then W with A keeps
    to the main line. A reload while driving lets go of the controls; a click takes them again."""
    x, z = 8400, 8460
    name = 'T5Fork'
    out = []
    t4.floor(x - 32, z, x + 92, z + 40)
    t4.lay_row(x - 30, x + 90, z + 4)
    cmd(f'fill {x + 40} {Y} {z + 14} {x + 40} {Y} {z + 38} create:track[shape=zo]')
    wait_ticks(10)
    hold('create:track', 64)
    bar = t1.connect((x + 30, z + 4), (x + 40, z + 14), (-1, 0), (0, 1))
    wait_ticks(10)
    joined = t1.joined((x + 30, z + 4, 1, 0), (x + 40, z + 14, 0, -1))
    out.append(('a branch curves south off the straight (a junction)', joined, bar))
    if not joined:
        return out
    station, stand, err = t4.place_station(x, z, name)
    if err:
        out.append(('the station is placed', False, err))
        return out
    front, details = t4.assemble(x, z, station, stand, name, 1)
    out.append(('a one-carriage train is assembled', front is not None, str(details)[:300]))
    if front is None:
        return out
    tid = details[0]
    cmd('gamemode survival')
    controls = (x - 1, Y + 3, z + 4)
    bar = take_control(controls, (x + 0.5, Y + 3, z + 4.5))
    out.append(('the player takes control', 'Now controlling' in bar, bar))
    # A reload mid-drive: control is let go (Create doesn't keep it); the train coasts to a stop.
    key('w', 'down')
    wait_ticks(30)
    key('w', 'up')
    reload_world()
    wait_ticks(20)
    s0, _, _ = speed_of(tid)
    key('w', 'down')
    wait_ticks(20)
    key('w', 'up')
    s1, _, line = speed_of(tid)
    out.append(('after a reload W no longer drives it (control was let go)', s1 is not None and s0 is not None and s1 <= s0 + 0.01,
                f'{s0} -> {s1}; {line}'))
    end = time.time() + 30
    while time.time() < end:
        s, _, _ = speed_of(tid)
        if s == 0.0:
            break
        time.sleep(0.5)
    # The client eases a carriage into the server's poses over a few ticks: the coast after the
    # reload (a train saved moving) ends about a block further on, and a click aimed at the server's
    # last pose at once missed the controls the client still drew behind it (seen only when the
    # train coasted: 8429.73 failed, 8411 passed).
    wait_ticks(20)
    _, f, _ = speed_of(tid)
    shift = (f[0] - front[0]) if f else 0.0
    bar = take_control((controls[0] + shift, Y + 3, z + 4), (x + 0.5 + shift, Y + 3, z + 4.5))
    out.append(('a click on the controls takes control again', 'Now controlling' in bar, bar))
    f = drive_until(tid, ['w', 'd'], lambda f: f[2] > z + 12 or f[0] > x + 46)
    s, f2, line = stop(tid)
    out.append(('W with D at the junction takes the branch south', f2 is not None and f2[2] > z + 10 and 'derailed' not in line, line))
    # (The driver stays at the controls: more than 8 blocks away lets go.) Look at the track ahead.
    if f2:
        ctl('look-at', f2[0] - 3, Y, f2[2] + 4)
        time.sleep(0.4)
    out.append(('screenshot of the train on the branch', True, shot('junction_branch', hud=False)))
    # Back past the junction with S (slow: a quarter speed backwards).
    f = drive_until(tid, ['s'], lambda f: f[2] < z + 4.6 and f[0] < x + 24, timeout=90)
    _, _, stop_line = stop(tid)
    out.append(('S drives it back onto the main line behind the junction', f is not None and f[0] < x + 24, f'{f} {stop_line}'))
    f = drive_until(tid, ['w', 'a'], lambda f: f[0] > x + 50 or f[2] > z + 8)
    s, f3, line = stop(tid)
    out.append(('W with A keeps to the main line past the junction',
                f3 is not None and f3[0] > x + 45 and abs(f3[2] - (z + 4.5)) < 0.1, line))
    key('shift', 'down')
    wait_ticks(10)
    key('shift', 'up')
    # From above the junction: the train past it on the main line, the branch empty.
    cmd('gamemode creative')
    t4.stand_at(x + 34, Y + 12, z + 20)
    ctl('look-at', x + 40, Y, z + 6)
    time.sleep(0.6)
    out.append(('screenshot of the junction from above after the run', True, shot('junction_main', hud=False)))
    return out


CHECKS = {
    't5_drive': check_drive,
    't5_junction': check_junction,
}
SMOKE = []
