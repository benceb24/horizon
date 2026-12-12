"""In-game checks of package T1, track (see ingame.py; helpers in ingame_lib.py).

A player lays track by look, connects two track ends with the track item (straight, 90 degree turn,
S-bend, slope), gets refused for a too-sharp turn, pays tracks in survival and gets them back when
breaking the curve, keeps curves over a reload, and lays girders under a curve with girders in the
off hand. Screenshots go to .local/create-95/shots/t1 (CREATE_SHOTS overrides): look at them.
"""
import json
import os
import re
import time
from pathlib import Path

from ingame_lib import *  # noqa: F401,F403

SHOTS = Path(os.environ.get('CREATE_SHOTS', '/home/benceb/workspaces/horizon/.local/create-95/shots/t1'))
TRACK = 'create:track'


def shot(name):
    SHOTS.mkdir(parents=True, exist_ok=True)
    path = SHOTS / f'{name}.png'
    clean_shot(path)
    return str(path)


def shape(x, y, z):
    m = re.search(r'shape=(\w+)', block(x, y, z))
    return m.group(1) if m else block(x, y, z)


def lay(x, z, dx, dz, y=Y):
    """Places a track at x y z the way a player does, looking along (dx, dz) at the floor below."""
    cmd(f'tp @s {x + 0.5 - 2.2 * dx} {y} {z + 0.5 - 2.2 * dz}')
    time.sleep(0.4)
    ctl('look-at-block', x, y - 1, z, 'up')
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(3)


def click_track(x, z, from_dx, from_dz, y=Y, sneak=False):
    """Right-clicks the track at x y z with what is in hand, standing two blocks off along (from_dx,
    from_dz)."""
    cmd(f'tp @s {x + 0.5 + 2.5 * from_dx} {y} {z + 0.5 + 2.5 * from_dz}')
    time.sleep(0.4)
    ctl('look-at', x + 0.5, y + 0.1, z + 0.5)
    time.sleep(0.3)
    if sneak:
        ctl('key', 'shift', 'down')
        time.sleep(0.2)
    ctl('mouse', 'right', 'click')
    if sneak:
        time.sleep(0.2)
        ctl('key', 'shift', 'up')
    wait_ticks(3)


def connections(x, y, z):
    return nbt(x, y, z, 'Connections')


def connect(a, b, a_from, b_from):
    """Selects track a, then uses the track on b; the action bar right after."""
    click_track(a[0], a[1], *a_from)
    click_track(b[0], b[1], *b_from)
    return action_bar()


def check_track_lay():
    x, z = 0, 0
    arena(x, z)
    hold(TRACK, 64)
    out = []
    for i in range(4):
        lay(x + 2, z + 2 + i, 0, 1)
    shapes = [shape(x + 2, Y, z + 2 + i) for i in range(4)]
    out.append(('four tracks laid looking south run north-south (zo)', shapes == ['zo'] * 4, ' '.join(shapes)))
    for i in range(4):
        lay(x + 5 + i, z + 2, 1, 0)
    shapes = [shape(x + 5 + i, Y, z + 2) for i in range(4)]
    out.append(('four tracks laid looking east run east-west (xo)', shapes == ['xo'] * 4, ' '.join(shapes)))
    lay(x + 6, z + 8, 1, 1)
    lay(x + 10, z + 8, 1, -1)
    d = [shape(x + 6, Y, z + 8), shape(x + 10, Y, z + 8)]
    out.append(('tracks laid looking diagonally are diagonal (pd, nd)', sorted(d) == ['nd', 'pd'], ' '.join(d)))
    # A track on top of a track is refused (canSurvive).
    cmd(f'tp @s {x + 2.5} {Y + 1} {z + 0.5}')
    time.sleep(0.3)
    ctl('look-at-block', x + 2, Y, z + 3, 'up')
    ctl('mouse', 'right', 'click')
    wait_ticks(3)
    above = block(x + 2, Y + 1, z + 3)
    out.append(('no track on top of a track', TRACK not in above, above))
    # Against a step, a straight track slopes up towards it (ae: ascending east).
    cmd(f'setblock {x + 13} {Y} {z + 12} minecraft:stone')
    lay(x + 12, z + 12, 1, 0)
    s = shape(x + 12, Y, z + 12)
    out.append(('a track laid towards a step slopes up to it (ae)', s == 'ae', s))
    # A straight connection crosses the north-south row: a crossing forms where they meet.
    lay(x + 0, z + 4, 1, 0)
    a = connect((x + 0, z + 4), (x + 4, z + 4), (-1, 0), (1, 0))
    c = shape(x + 2, Y, z + 4)
    out.append(('a straight connection across a track makes a crossing (cr_o)', c == 'cr_o',
                f'{c} {a} ' + ' '.join(shape(x + i, Y, z + 4) for i in range(5))))
    cmd(f'tp @s {x + 6.5} {Y + 6} {z + 15.5}')
    ctl('look-at', x + 6, Y, z + 5)
    time.sleep(1)
    out.append(('screenshot of laid track (look at it)', True, shot('lay')))
    return out


def check_track_curve():
    """Survival: a 90 degree turn over 10 by 10 blocks costs tracks; breaking it gives them back."""
    x, z = 20, 0
    arena(x, z)
    hold(TRACK, 64)
    lay(x + 2, z + 2, 1, 0)        # xo at the start
    lay(x + 12, z + 12, 0, 1)      # zo at the end
    cmd('gamemode survival')
    cmd('clear @s')
    hold(TRACK, 64)
    before = count_of(TRACK)
    bar = connect((x + 2, z + 2), (x + 12, z + 12), (-1, 0), (0, 1))
    wait_ticks(5)
    after = count_of(TRACK)
    ca, cb = connections(x + 2, Y, z + 2), connections(x + 12, Y, z + 12)
    joined = 'Positions' in ca or 'Positions' in cb
    out = [('connecting two ends 10 blocks apart lays a curve', joined, f'{bar} | {ca[:160]}')]
    used = before - after
    out.append(('the curve took tracks from the inventory', used > 0, f'{before} -> {after}'))
    turn = [block(x + 2, Y, z + 2), block(x + 12, Y, z + 12)]
    out.append(('both ends carry the curve (turn=true somewhere)', any('turn=true' in t for t in turn), ' '.join(turn)))
    cmd(f'tp @s {x + 14.5} {Y + 5} {z + 0.5}')
    ctl('look-at', x + 8, Y, z + 8)
    time.sleep(1.5)
    out.append(('screenshot of the curve (look at it)', True, shot('curve')))
    # Break it: hold attack on the middle of the curve.
    cmd(f'tp @s {x + 6.5} {Y} {z + 9.5}')
    time.sleep(0.5)
    ctl('look-at', x + 9.2, Y + 0.1, z + 5.8)
    time.sleep(0.5)
    looking = ctl('looking-at', check=False)
    ctl('mouse', 'left', 'down')
    end = time.time() + 20
    while time.time() < end and 'Positions' in connections(x + 2, Y, z + 2) + connections(x + 12, Y, z + 12):
        time.sleep(0.5)
    ctl('mouse', 'left', 'up')
    wait_ticks(40)  # the dropped tracks are picked up
    gone = 'Positions' not in connections(x + 2, Y, z + 2) + connections(x + 12, Y, z + 12)
    out.append(('holding attack on the curve breaks it', gone, json.dumps(looking)[:200]))
    back = count_of(TRACK)
    out.append(('breaking it gives its tracks back', back > after and back >= before - 2,
                f'{after} -> {back} (paid {used})'))
    ends = [shape(x + 2, Y, z + 2), shape(x + 12, Y, z + 12)]
    out.append(('the end tracks stay', ends == ['xo', 'zo'], ' '.join(ends)))
    cmd('gamemode creative')
    return out


def check_track_refused():
    x, z = 40, 0
    arena(x, z)
    hold(TRACK, 64)
    lay(x + 2, z + 2, 1, 0)
    lay(x + 5, z + 5, 0, 1)
    bar = connect((x + 2, z + 2), (x + 5, z + 5), (-1, 0), (0, 1))
    joined = 'Positions' in connections(x + 2, Y, z + 2) + connections(x + 5, Y, z + 5)
    out = [('a 90 degree turn over 3 blocks is refused as too sharp', not joined and 'too_sharp' in bar, bar)]
    # Second point on the same track.
    lay(x + 8, z + 10, 1, 0)
    bar = connect((x + 8, z + 10), (x + 8, z + 10), (-1, 0), (-1, 0))
    out.append(('selecting the same track twice asks for a second point', 'second_point' in bar, bar))
    click_track(x + 8, z + 10, -1, 0, sneak=True)
    out.append(('sneak-using clears the selection', 'selection_cleared' in action_bar(), action_bar()))
    return out


def check_track_s_bend():
    x, z = 60, 0
    arena(x, z)
    hold(TRACK, 64)
    for (a, b) in [((x + 1, z + 3), (x + 13, z + 6)), ((x + 1, z + 9), (x + 13, z + 12))]:
        lay(a[0], a[1], 1, 0)
        lay(b[0], b[1], 1, 0)
    bar = connect((x + 1, z + 3), (x + 13, z + 6), (-1, 0), (1, 0))
    bar2 = connect((x + 1, z + 9), (x + 13, z + 12), (-1, 0), (1, 0))
    j1 = 'Positions' in connections(x + 1, Y, z + 3) + connections(x + 13, Y, z + 6)
    j2 = 'Positions' in connections(x + 1, Y, z + 9) + connections(x + 13, Y, z + 12)
    out = [('an S-bend between parallel tracks 3 apart joins', j1, bar),
           ('a second S-bend beside it joins too', j2, bar2)]
    cmd(f'tp @s {x + 7.5} {Y + 6} {z + 15.5}')
    ctl('look-at', x + 7, Y, z + 7)
    time.sleep(1.5)
    out.append(('screenshot of two S-bends (look at it)', True, shot('s_bend')))
    return out


def check_track_slope():
    """A straight connection up 2 blocks over 12 makes a sloped curve (no slope blocks)."""
    x, z = 80, 0
    arena(x, z)
    cmd(f'fill {x + 10} {Y} {z} {x + 16} {Y + 1} {z + 16} minecraft:stone')
    hold(TRACK, 64)
    lay(x + 1, z + 6, 1, 0)
    lay(x + 13, z + 6, 1, 0, y=Y + 2)
    bar = connect((x + 1, z + 6), (x + 13, z + 6), (-1, 0), (1, 0))
    joined = 'Positions' in connections(x + 1, Y, z + 6) + connections(x + 13, Y + 2, z + 6)
    out = [('a track 2 up and 12 along joins with a slope curve', joined, bar)]
    cmd(f'tp @s {x + 7.5} {Y + 4} {z + 13.5}')
    ctl('look-at', x + 7, Y + 1, z + 6)
    time.sleep(1.5)
    out.append(('screenshot of the slope (look at it)', True, shot('slope')))
    return out


def check_track_girder():
    x, z = 100, 0
    arena(x, z)
    hold(TRACK, 64)
    lay(x + 2, z + 2, 1, 0)
    lay(x + 12, z + 12, 0, 1)
    cmd('item replace entity @s weapon.offhand with create:metal_girder 64')
    time.sleep(0.5)
    bar = connect((x + 2, z + 2), (x + 12, z + 12), (-1, 0), (0, 1))
    c = connections(x + 2, Y, z + 2) + connections(x + 12, Y, z + 12)
    out = [('with girders in the off hand the curve has girders', 'Girder: 1b' in c, f'{bar} {c[:160]}')]
    cmd('item replace entity @s weapon.offhand with minecraft:air')
    cmd(f'tp @s {x + 14.5} {Y + 5} {z + 0.5}')
    ctl('look-at', x + 8, Y, z + 8)
    time.sleep(1.5)
    out.append(('screenshot of the girder curve (look at it)', True, shot('girder')))
    return out


def check_track_reload():
    """The curves of the checks above survive saving and opening the world again."""
    keys = [((60 + 1, Y, 9), (60 + 13, Y, 12)), ((60 + 1, Y, 3), (60 + 13, Y, 6)), ((100 + 2, Y, 2), (100 + 12, Y, 12))]
    before = [connections(*a) + connections(*b) for a, b in keys]
    reload_world()
    after = [connections(*a) + connections(*b) for a, b in keys]
    same = [('Positions' in b) == ('Positions' in a) for a, b in zip(after, before)]
    out = [('curves are the same after a reload', all(same) and any('Positions' in a for a in after),
            ' '.join(str('Positions' in a) for a in after))]
    cmd(f'tp @s {60 + 7.5} {Y + 6} {15.5}')
    ctl('look-at', 60 + 7, Y, 7)
    time.sleep(2)
    out.append(('screenshot after the reload (look at it)', True, shot('reload')))
    return out


CHECKS = {
    'track_lay': check_track_lay,
    'track_curve': check_track_curve,
    'track_refused': check_track_refused,
    'track_s_bend': check_track_s_bend,
    'track_slope': check_track_slope,
    'track_girder': check_track_girder,
    'track_reload': check_track_reload,
}
SMOKE = ['track_lay']
