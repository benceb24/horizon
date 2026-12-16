"""In-game checks of package T4: trains move on the track (see ingame.py; helpers in ingame_lib.py).

A player builds a two-carriage train at a station the way T3's check does (station item on the
track, "create train", casing bogeys, glued planks, assemble), then `/c train <name> speed 10`
drives it. The checks read where the train's front is over time against speed x time (server game
time), ride on it, reload the world and leave 200 blocks while it runs, follow it through a curve
and stop it at the end of the track; a second train run into the first crashes both. Screenshots
go to .local/create-95/shots/t4 (CREATE_SHOTS overrides): look at them.
"""
import json
import os
import re
import time
from pathlib import Path

from ingame_lib import *  # noqa: F401,F403
from ingame_checks.t3 import click_block, click_track, window, assembly_info, DIRS
from ingame_checks import t1

SHOTS = Path(os.environ.get('CREATE_SHOTS', '/home/benceb/workspaces/horizon/.local/create-95/shots/t4'))
TRACK = 'create:track'
STATION = 'create:track_station'


def shot(name, hud=False):
    SHOTS.mkdir(parents=True, exist_ok=True)
    path = SHOTS / f'{name}.png'
    if hud:
        ctl('screenshot', str(path))
    else:
        clean_shot(path)
    return str(path)


def stand_at(x, y, z):
    """Puts the player on a barrier at (x, y, z) so a camera spot in the air holds still."""
    bx, by, bz = int(x // 1), int(y // 1) - 1, int(z // 1)
    cmd(f'setblock {bx} {by} {bz} minecraft:barrier')
    cmd(f'tp @s {bx + 0.5} {by + 1} {bz + 0.5}')


def floor(x0, z0, x1, z1):
    """Stone at Y-1 and air above over the box, force-loaded."""
    cmd(f'forceload add {x0} {z0} {x1} {z1}')
    for xa in range(x0, x1 + 1, 32):
        xb = min(x1, xa + 31)
        cmd(f'fill {xa} {Y - 1} {z0} {xb} {Y - 1} {z1} minecraft:stone')
        cmd(f'fill {xa} {Y} {z0} {xb} {Y + 8} {z1} minecraft:air')


def game_time():
    out = cmd('time query gametime')
    m = re.search(r'(\d+)', out)
    return int(m.group(1)) if m else 0


def train_line(name):
    """The `/c train <name>` line: (speed m/s, front position or None, the text)."""
    out = cmd(f'c train {name}')
    speed = re.search(r'speed (-?[\d.]+) m/s', out)
    front = re.search(r'front (-?[\d.]+) (-?[\d.]+) (-?[\d.]+)', out)
    return (float(speed.group(1)) if speed else None,
            tuple(float(v) for v in front.groups()) if front else None, out)


def player_pos():
    p = (ctl('status', check=False).get('player') or {}).get('position')
    if isinstance(p, dict):
        return (p.get('x'), p.get('y'), p.get('z'))
    return tuple(p) if p else None


def open_station(station, stand):
    to_hand_empty()
    click_block(*station, face='south', stand=stand)
    # The screen opens with the server's answer: a button clicked before it is open hits the world.
    ctl('wait-for', 'screen', 'mod', '--timeout', 10, check=False)
    time.sleep(0.8)


def glue(a, b, stand):
    """Super glue from block a to block b (two clicks on their south faces), standing at `stand`."""
    hold('create:super_glue', 1)
    cmd(f'tp @s {stand[0]} {stand[1]} {stand[2]}')
    time.sleep(0.5)
    ctl('look-at-block', *a, 'south')
    wait_ticks(4)
    first = (ctl('state', check=False) or {}).get('looking_at')
    ctl('mouse', 'right', 'click')
    wait_ticks(2)
    bar1 = action_bar()
    ctl('look-at-block', *b, 'south')
    wait_ticks(4)
    second = (ctl('state', check=False) or {}).get('looking_at')
    ctl('mouse', 'right', 'click')
    wait_ticks(4)
    # What the client aimed at and said at each click, for a failed assembly's detail.
    return f'{action_bar()} (first {bar1} at {first}; second at {second})'



def lay_row(x0, x1, z):
    """Straight track along x at z from x0 to x1."""
    for xa in range(x0, x1 + 1, 60):
        cmd(f'fill {xa} {Y} {z} {min(x1, xa + 59)} {Y} {z} {TRACK}[shape=xo]')


def place_station(x, z, name):
    """A station at x+4, z+6 bound to the track at x+4, z+4 and named `name`. Returns (station,
    stand, error)."""
    target = (x + 4, Y, z + 4)
    hold(STATION, 4)
    click_track(target[0], target[2], -1, 1)
    station = (x + 4, Y, z + 6)
    stand = (x + 4.5, Y, z + 8.5)
    click_block(station[0], Y - 1, station[2], stand=stand)
    if 'TargetTrack' not in nbt(*station):
        return station, stand, f'station not bound: {block(*station)}'
    open_station(station, stand)
    left, top = window(200, 127)
    ctl('click-at', left + 100, top + 7)
    time.sleep(0.3)
    ctl('type', name)
    ctl('key', 'enter', 'tap')
    wait_ticks(10)
    ctl('close', check=False)
    wait_ticks(5)
    return station, stand, None


def train_ids():
    """The 5-character id starts of the trains `/create trains` lists (the five nearest)."""
    return re.findall(r'┬(\w{5}):', cmd('create trains'))


def assemble(x, z, station, stand, name, carriages=2):
    """Puts the station in assembly mode, makes bogeys with casing, glued plank wagons (controls on
    the first) and assembles them as train `name`. The front faces east, towards the station.
    Returns (front, details) with front None on failure."""
    known = train_ids()
    open_station(station, stand)
    left, top = window(200, 127)
    ctl('click-at', left + 84 + 13, top + 65 + 9)
    time.sleep(0.8)
    ctl('close', check=False)
    wait_ticks(30)
    d, length, offs, text = assembly_info(station)
    if d != 'west':
        return None, f'assembly area: {d} {length} {text[-120:]}'
    dx, dz = DIRS[d]
    target = (x + 4, Y, z + 4)

    def track_at(i):
        return (target[0] + dx * (i + 1), Y, target[2] + dz * (i + 1))

    hold('create:railway_casing', 64)
    bogeys = []
    for k in range(carriages):
        for i in (8 * k, 8 * k + 4):
            t = track_at(i)
            click_track(t[0], t[2], 0, 1)
            bogeys.append((t[0], Y + 1, t[2]))
    missing = [b for b in bogeys if 'bogey' not in block(*b)]
    if missing:
        return None, f'bogeys missing at {missing}'
    for k in range(carriages):
        b0, b1 = bogeys[2 * k], bogeys[2 * k + 1]
        xa, xb = sorted((b0[0], b1[0]))
        cmd(f'fill {xa} {Y + 2} {z + 4} {xb} {Y + 2} {z + 4} minecraft:oak_planks')
        top_block = (b1[0], Y + 3, z + 4)
        if k == 0:
            cmd(f'setblock {top_block[0]} {Y + 3} {z + 4} create:controls[facing={d}]')
        else:
            cmd(f'setblock {top_block[0]} {Y + 3} {z + 4} minecraft:oak_fence')
        cmd(f'setblock {b0[0]} {Y + 3} {z + 4} minecraft:oak_fence')
        wait_ticks(3)
        glue(b0, top_block, ((xa + xb) / 2 + 0.5, Y + 1, z + 8.5))
    retried = ''
    for attempt in range(2):
        open_station(station, stand)
        left, top = window(200, 178)
        time.sleep(0.5)
        shot(f'assemble_screen_{x}')
        ctl('click-at', left + 94 + 13, top + 178 - 24 + 9)
        wait_ticks(20)
        time.sleep(0.5)
        ctl('close', check=False)
        wait_ticks(5)
        new = [i for i in train_ids() if i not in known]
        if new:
            break
        error = nbt(*station, 'LastException')
        if 'Found no elements' not in error or 'assembling=true' not in block(*station):
            # A real failure: the station saved why, or left assembly mode.
            return None, ('no new train', error[-160:], block(*station)[-60:])
        # No error and still assembling: the click never reached the station (seen once
        # in ~10 combined runs). Click again, and say so in the details.
        retried = f' (assemble click retried: {nbt(*station)[-120:]})'
    if not new:
        return None, ('no new train' + retried, nbt(*station, 'LastException')[-160:])
    _, front, line = train_line(new[0])
    return front, (new[0], line + retried)


def build_train(x, z, name, carriages=2, west=30, east=150):
    """A track row along x at z+4 from x-west to x+east, a station at x+4 named `name`, and a
    train of `carriages` carriages assembled there. Returns (station, (front, details))."""
    floor(x - west - 2, z, x + east + 2, z + 12)
    lay_row(x - west, x + east, z + 4)
    wait_ticks(10)
    station, stand, err = place_station(x, z, name)
    if err:
        return station, err
    front, details = assemble(x, z, station, stand, name, carriages)
    return station, (front, *details)


def cruise(name, mps):
    return cmd(f'c train {name} speed {mps}')


def wait_speed(name, mps, timeout=15):
    end = time.time() + timeout
    speed = None
    while time.time() < end:
        speed, _, _ = train_line(name)
        if speed is not None and abs(speed - mps) < 0.05:
            return speed
        time.sleep(0.5)
    return speed


def check_train_runs():
    """A two-carriage train at 10 m/s on a long straight: front position per game tick against
    speed x time, a rider carried, a reload and 200 blocks away while it runs, the end of track."""
    x, z = 400, 0
    name = 'T4Run'
    out = []
    station, built = build_train(x, z, name)
    ok = isinstance(built, tuple) and built[0] is not None
    out.append(('a two-carriage train is assembled at the station', ok, str(built)[:300]))
    if not ok:
        return out
    name = built[1]
    # Stand on the first carriage's planks.
    cmd(f'tp @s {x + 1.5} {Y + 3} {z + 4.5}')
    wait_ticks(10)
    rider0 = player_pos()
    cruise(name, 10)
    speed = wait_speed(name, 10.0)
    out.append(('"/c train T4Run speed 10" brings it to 10 m/s (Create\'s acceleration)',
                speed is not None and abs(speed - 10.0) < 0.05, f'speed {speed}'))
    # Front against speed x time over game ticks.
    t0, (_, f0, _) = game_time(), train_line(name)
    p0 = player_pos()
    wait_ticks(40)
    t1_, (_, f1, line) = game_time(), train_line(name)
    p1 = player_pos()
    ticks = t1_ - t0
    moved = (f1[0] - f0[0]) if f0 and f1 else None
    want = 0.5 * ticks
    out.append(('its front moves speed x time along the track (0.5 blocks per game tick)',
                moved is not None and abs(moved - want) <= 1.0 and abs(f1[2] - (z + 4.5)) < 0.01,
                f'{moved} blocks in {ticks} ticks (want {want}); {line}'))
    ridden = (p1[0] - p0[0]) if p0 and p1 else None
    out.append(('a player standing on the carriage rides along',
                ridden is not None and moved is not None and abs(ridden - moved) <= 2.0 and p1[1] > Y + 2.5,
                f'rider moved {ridden} (train {moved}); from {rider0} to {p1}'))
    # Look at it from beside while it runs.
    # Stand on a barrier ahead of it and a bit to the side (a creative player falls otherwise).
    bx = int(f1[0]) + 16
    cmd(f'setblock {bx} {Y + 3} {z + 10} minecraft:barrier')
    cmd(f'tp @s {bx + 0.5} {Y + 4} {z + 10.5}')
    ctl('look-at', bx - 6, Y + 1.5, z + 4.5)
    time.sleep(0.4)
    out.append(('screenshot of the running train from beside (look at it)', True, shot('running')))
    # A reload mid-run: it keeps going.
    _, fa, _ = train_line(name)
    reload_world()
    wait_ticks(20)
    speed, fb, line = train_line(name)
    out.append(('after a reload it keeps going at 10 m/s', speed is not None and abs(speed - 10.0) < 0.05
                and fa and fb and fb[0] > fa[0] + 5, f'{fa} -> {fb}; {line}'))
    # 200 blocks away for a while, then back: it went on.
    cmd(f'tp @s {x} {Y + 10} {z + 220}')
    ta, (_, fa, _) = game_time(), train_line(name)
    wait_ticks(30)
    tb, (_, fb, line) = game_time(), train_line(name)
    cmd(f'tp @s {fb[0] if fb else x} {Y + 4} {z + 14.5}')
    out.append(('with the player 200 blocks away the train goes on', fa and fb and abs((fb[0] - fa[0]) - 0.5 * (tb - ta)) <= 1.5,
                f'{fa} -> {fb} in {tb - ta} ticks; {line}'))
    # The end of the track: it stops there, and the owner hears why.
    end = time.time() + 30
    while time.time() < end:
        speed, f, line = train_line(name)
        if speed == 0.0:
            break
        time.sleep(0.5)
    msgs = json.dumps(ctl('messages', 10))
    out.append(('it stops at the end of the track', speed == 0.0 and f and f[0] > x + 140, line))
    # Create's status text, not this check's own "c train" feedback.
    out.append(('the owner is told: end of track', 'reached the end of its Track' in msgs
                and 'Information about Train' in msgs, msgs[-400:]))
    ex = int(f[0] - 6) if f else x
    cmd(f'setblock {ex} {Y + 2} {z + 10} minecraft:barrier')
    cmd(f'tp @s {ex + 0.5} {Y + 3} {z + 10.5}')
    ctl('look-at', (f[0] - 8) if f else x, Y + 1, z + 4.5)
    time.sleep(0.6)
    out.append(('screenshot of the train at the end of the track (look at it)', True, shot('end_of_track')))
    return out


def follow_shot(name, label, until, timeout=40):
    """Screenshots train `name` from above-behind once `until(front)` holds."""
    end = time.time() + timeout
    while time.time() < end:
        _, f, _ = train_line(name)
        if f and until(f):
            stand_at(f[0] - 4, Y + 9, f[2] - 8)
            ctl('look-at', f[0] - 2, Y + 1, f[2])
            time.sleep(0.3)
            return shot(label), f
        time.sleep(0.2)
    return None, None


def check_train_curve():
    """The train runs from the straight through a 90 degree curve onto a south-going line: it
    stays on the track (no derailing), the carriages turn with the curve and the bogeys under
    them; it ends on the south line."""
    x, z = 700, 0
    name = 'T4Curve'
    out = []
    floor(x - 32, z, x + 46, z + 70)
    lay_row(x - 30, x + 30, z + 4)
    cmd(f'fill {x + 40} {Y} {z + 14} {x + 40} {Y} {z + 66} {TRACK}[shape=zo]')
    wait_ticks(10)
    hold(TRACK, 64)
    bar = t1.connect((x + 30, z + 4), (x + 40, z + 14), (-1, 0), (0, 1))
    wait_ticks(10)
    joined = t1.joined((x + 30, z + 4, 1, 0), (x + 40, z + 14, 0, -1))
    out.append(('a 90 degree curve joins the straight to the south line', joined, bar))
    if not joined:
        return out
    station, stand, err = place_station(x, z, name)
    if err:
        out.append(('the station is placed', False, err))
        return out
    front, details = assemble(x, z, station, stand, name, 2)
    out.append(('a two-carriage train is assembled', front is not None, str(details)[:300]))
    if front is None:
        return out
    name = details[0]
    cruise(name, 10)
    shots = []
    for label, until in [('curve_entry', lambda f: f[0] > x + 31),
                         ('curve_middle', lambda f: f[2] > z + 8),
                         ('curve_exit', lambda f: f[2] > z + 16)]:
        path, f = follow_shot(name, label, until)
        shots.append((label, path, f))
    for label, path, f in shots:
        out.append((f'screenshot of the train {label.replace("_", " ")} (look at it)', path is not None, f'{path} front {f}'))
    end = time.time() + 30
    line = ''
    while time.time() < end:
        speed, f, line = train_line(name)
        if f and f[2] > z + 40:
            break
        time.sleep(0.5)
    out.append(('it comes through the curve onto the south line without derailing',
                f is not None and f[2] > z + 40 and abs(f[0] - (x + 40.5)) < 0.05 and 'derailed' not in line, line))
    # Look along the train from behind on the south line.
    cmd(f'c train {name} stop')
    wait_speed(name, 0.0, 20)
    _, f, _ = train_line(name)
    if f:
        stand_at(f[0] + 6, Y + 4, f[2] - 22)
        ctl('look-at', f[0], Y + 1, f[2] - 10)
        time.sleep(0.6)
        out.append(('screenshot of the stopped train on the south line (look at it)', True, shot('after_curve')))
    return out


def check_train_crash():
    """Two trains on one line: the second, driven at 10 m/s into the first standing ahead,
    crashes; both derail and stop, and their owner hears of the collision."""
    x, z = 1000, 0
    out = []
    floor(x - 32, z, x + 92, z + 12)
    lay_row(x - 30, x + 90, z + 4)
    wait_ticks(10)
    station, stand, err = place_station(x, z, 'Depot')
    if err:
        out.append(('the station is placed', False, err))
        return out
    front, details = assemble(x, z, station, stand, 'Depot', 1)
    out.append(('the first train is assembled', front is not None, str(details)[:200]))
    if front is None:
        return out
    # Drive the first one away down the line and stop it there.
    a = details[0]
    cmd(f'c train {a} speed 10')
    end = time.time() + 30
    while time.time() < end:
        _, f, _ = train_line(a)
        if f and f[0] > x + 40:
            break
        time.sleep(0.3)
    cmd(f'c train {a} stop')
    wait_speed(a, 0.0, 20)
    front2, details = assemble(x, z, station, stand, 'Depot', 1)
    out.append(('a second train is assembled at the same station', front2 is not None, str(details)[:200]))
    if front2 is None:
        return out
    b = details[0]
    cmd(f'c train {b} speed 10')
    end = time.time() + 30
    lines = ''
    while time.time() < end:
        lines = cmd(f'c train {a}') + cmd(f'c train {b}')
        if lines.count('derailed') >= 2:
            break
        time.sleep(0.3)
    stand_at(x + 40, Y + 6, z + 14.5)
    ctl('look-at', x + 40, Y + 1, z + 4.5)
    time.sleep(0.6)
    out.append(('the trains collide: both are derailed', lines.count('derailed') >= 2, lines[-400:]))
    msgs = json.dumps(ctl('messages', 20))
    out.append(('the owner is told of the collision', 'Collision with other Train' in msgs, msgs[-300:]))
    out.append(('screenshot after the crash (look at it)', True, shot('crash')))
    return out


CHECKS = {
    'train_runs': check_train_runs,
    'train_curve': check_train_curve,
    'train_crash': check_train_crash,
}
SMOKE = []


def check_train_slope():
    """The train runs up a slope curve (2 up over 12 along, as T1 lays it) at 10 m/s: the carriages
    pitch with it and it carries on along the upper line without derailing."""
    x, z = 1300, 0
    name = 'T4Slope'
    out = []
    floor(x - 32, z, x + 122, z + 12)
    cmd(f'fill {x + 40} {Y} {z} {x + 122} {Y + 1} {z + 12} minecraft:stone')
    lay_row(x - 30, x + 30, z + 4)
    cmd(f'fill {x + 42} {Y + 2} {z + 4} {x + 120} {Y + 2} {z + 4} {TRACK}[shape=xo]')
    wait_ticks(10)
    hold(TRACK, 64)
    bar = t1.connect((x + 30, z + 4), (x + 42, z + 4), (-1, 0), (1, 0), yb=Y + 2)
    wait_ticks(10)
    joined = t1.joined((x + 30, z + 4, 1, 0, Y), (x + 42, z + 4, -1, 0, Y + 2))
    out.append(('a slope curve joins the low line to the line 2 up', joined, bar))
    if not joined:
        return out
    station, stand, err = place_station(x, z, name)
    if err:
        out.append(('the station is placed', False, err))
        return out
    front, details = assemble(x, z, station, stand, name, 2)
    out.append(('a two-carriage train is assembled', front is not None, str(details)[:300]))
    if front is None:
        return out
    name = details[0]
    cruise(name, 10)
    end = time.time() + 30
    mid = None
    while time.time() < end:
        _, f, _ = train_line(name)
        if f and f[0] > x + 38:
            stand_at(f[0] - 6, Y + 3, z + 11)
            ctl('look-at', f[0] - 6, Y + 2, z + 4.5)
            time.sleep(0.2)
            mid = shot('slope_climb')
            break
        time.sleep(0.2)
    out.append(('screenshot of the train on the slope (look at it)', mid is not None, str(mid)))
    end = time.time() + 30
    line, f = '', None
    while time.time() < end:
        speed, f, line = train_line(name)
        if f and f[0] > x + 75:
            break
        time.sleep(0.4)
    out.append(('it climbs onto the upper line at 10 m/s without derailing',
                f is not None and f[0] > x + 75 and abs(f[1] - (Y + 3)) < 0.05 and 'derailed' not in line
                and speed is not None and abs(speed - 10.0) < 0.05, line))
    cmd(f'c train {name} stop')
    wait_speed(name, 0.0, 20)
    return out

CHECKS['train_slope'] = check_train_slope
