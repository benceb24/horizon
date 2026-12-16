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


def clear_chat():
    """F3+D: vanilla clears the chat, so a HUD screenshot shows the world."""
    ctl('key', 'f3', 'down')
    ctl('key', 'd', 'tap')
    ctl('key', 'f3', 'up')
    time.sleep(0.2)


def hud_shot(name):
    """A screenshot with the HUD: F1 also hides the block outline."""
    SHOTS.mkdir(parents=True, exist_ok=True)
    path = SHOTS / f'{name}.png'
    clear_chat()
    ctl('screenshot', str(path))
    return str(path)


def shape(x, y, z):
    m = re.search(r'shape=(\w+)', block(x, y, z))
    return m.group(1) if m else block(x, y, z)


def lay(x, z, dx, dz, y=Y):
    """Places a track at x y z the way a player does, looking along (dx, dz) at the floor below."""
    cmd(f'tp @s {x + 0.5 - 2.2 * dx} {y} {z + 0.5 - 2.2 * dz}')
    time.sleep(0.4)
    ctl('look-at', x + 0.5, y, z + 0.5)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(3)


def tp_settled(x, y, z, timeout=3.0):
    """ingame_lib.tp_settled (Q5 found a fixed 0.4 s sleep after a `tp` let a click on a carried
    blaze burner miss)."""
    import ingame_lib
    return ingame_lib.tp_settled(x, y, z, timeout)


def click_track(x, z, from_dx, from_dz, y=Y, sneak=False):
    """Right-clicks the track at x y z with what is in hand, standing two blocks off along (from_dx,
    from_dz)."""
    tp_settled(x + 0.5 + 2.5 * from_dx, y, z + 0.5 + 2.5 * from_dz)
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


def select_track(x, z, from_dx, from_dz, y=Y, ticks=40):
    """A track-targeting item (signal, station, observer) clicked on the track at x y z, then the
    action bar once it says the track is selected (or after `ticks`). The client keeps the
    selection in the held item, which the server's answer updates: a placement clicked before the
    answer arrived placed nothing (two_trains lost one signal of twelve so). Never clicks again."""
    cmd('title @s actionbar ""')
    click_track(x, z, from_dx, from_dz, y)
    bar = action_bar()
    for _ in range(ticks // 2):
        if 'selected' in bar.lower():
            break
        wait_ticks(2)
        bar = action_bar()
    return bar


def connections(x, y, z):
    return nbt(x, y, z, 'Connections')


def curve_along(x, z, dx, dz, y=Y, reach=14):
    """The `Connections` of the first curve-carrying track (turn=true) walking from x y z along
    (dx, dz): a curve starts where the straight pieces end (`end1Extent`), not at the clicked track.
    '' when there is none."""
    for i in range(reach):
        at = (x + dx * i, y, z + dz * i)
        if 'turn=true' in block(*at):
            return connections(*at)
    return ''


def joined(*ends):
    return any('Positions' in curve_along(*e) for e in ends)


def connect(a, b, a_from, b_from, ya=Y, yb=Y):
    """Selects track a, then uses the track on b; the action bar right after."""
    click_track(a[0], a[1], *a_from, y=ya)
    click_track(b[0], b[1], *b_from, y=yb)
    return action_bar()


def check_track_lay():
    x, z = 0, 0
    arena(x, z)
    hold(TRACK, 64)
    out = []
    for i in reversed(range(4)):
        lay(x + 2, z + 2 + i, 0, 1)
    shapes = [shape(x + 2, Y, z + 2 + i) for i in range(4)]
    out.append(('four tracks laid looking south run north-south (zo)', shapes == ['zo'] * 4, ' '.join(shapes)))
    for i in reversed(range(4)):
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
    ctl('look-at', x + 2.5, Y + 0.25, z + 3.5)
    ctl('mouse', 'right', 'click')
    wait_ticks(3)
    above = block(x + 2, Y + 1, z + 3)
    out.append(('no track on top of a track', TRACK not in above, above))
    # That use selected the track (as in Create): sneak-use clears it.
    click_track(x + 2, z + 3, -1, 0, sneak=True)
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
    cmd(f'tp @s {x + 8.5} {Y + 1.5} {z + 10.5}')
    ctl('look-at', x + 8, Y, z + 8.5)
    time.sleep(1)
    out.append(('close screenshot of the diagonals (look at it)', True, shot('lay_diagonal')))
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
    ends = [(x + 2, z + 2, 1, 0), (x + 12, z + 12, 0, -1)]
    ca = curve_along(*ends[0])
    out = [('connecting two ends 10 blocks apart lays a curve', joined(*ends), f'{bar} | {ca[:160]}')]
    used = before - after
    out.append(('the curve took tracks from the inventory', used > 0, f'{before} -> {after}'))
    both = [curve_along(*e) for e in ends]
    out.append(('both ends carry the curve, one of them as primary', all('Positions' in c for c in both)
                and sum('Primary: 1b' in c for c in both) == 1, ' / '.join(c[:80] for c in both)))
    cmd(f'tp @s {x + 14.5} {Y + 5} {z + 0.5}')
    ctl('look-at', x + 8, Y, z + 8)
    time.sleep(1.5)
    out.append(('screenshot of the curve (look at it)', True, shot('curve')))
    # Break it: hold attack on the middle of the curve.
    # The curve runs on a 7.5 radius about (x+5, z+10); its middle is near (x+10.3, z+4.7).
    cmd(f'tp @s {x + 8.5} {Y} {z + 7.5}')
    time.sleep(0.5)
    ctl('look-at', x + 10.3, Y + 0.15, z + 4.7)
    time.sleep(0.5)
    looking = ctl('looking-at', check=False)
    # `pickCurves` makes the block pick a miss while a curve is under the view: no vanilla outline
    # on the floor behind it, and a use with a block in hand places nothing there.
    out.append(('screenshot: the curve\'s own segment outline, no block outline behind it (look at it)', True,
                hud_shot('curve_pick')))
    floor = [(x + i, Y - 1, z + k) for i in range(9, 13) for k in range(2, 7)]
    floor_before = [block(*f) for f in floor]
    above = [(f[0], Y, f[2]) for f in floor]
    cmd('item replace entity @s hotbar.1 with minecraft:dirt 4')
    ctl('select', 2)
    time.sleep(0.5)
    ctl('mouse', 'right', 'click')
    wait_ticks(4)
    placed = [a for a in above if 'dirt' in block(*a)]
    out.append(('a use with dirt aimed at the curve places nothing on the floor behind it', not placed,
                f'{placed} {count_of("minecraft:dirt")} dirt'))
    ctl('select', 1)
    time.sleep(0.5)
    ctl('mouse', 'left', 'down')
    time.sleep(3.0)
    out.append(('screenshot: the vanilla crack on the curve\'s track block while breaking (look at it)', True,
                hud_shot('curve_crack')))
    end = time.time() + 20
    while time.time() < end and joined(*ends):
        time.sleep(0.5)
    ctl('mouse', 'left', 'up')
    out.append(('holding attack on the curve leaves the floor behind it alone', [block(*f) for f in floor] == floor_before,
                ' '.join(sorted(set(block(*f) for f in floor)))))
    # The tracks drop where the curve broke: walk there to pick them up.
    cmd(f'tp @s {x + 10.3} {Y} {z + 4.7}')
    wait_ticks(40)
    gone = not joined(*ends)
    out.append(('holding attack on the curve breaks it', gone, json.dumps(looking)[:200]))
    back = count_of(TRACK)
    # The straight pieces the connection laid stay; the curve's own tracks come back.
    straight = sum(TRACK in block(x + i, Y, z + 2) for i in range(3, 12)) + \
        sum(TRACK in block(x + 12, Y, z + k) for k in range(3, 12))
    out.append(('breaking it gives the curve\'s tracks back (paid minus the straight pieces)',
                back - after == used - straight, f'{after} -> {back} (paid {used}, {straight} straight pieces stay)'))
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
    j = joined((x + 2, z + 2, 1, 0), (x + 5, z + 5, 0, -1))
    out = [('a 90 degree turn over 3 blocks is refused as too sharp', not j and 'Turn too sharp' in bar, bar)]
    # The failed try keeps the selection; sneak-using clears it.
    click_track(x + 2, z + 2, -1, 0, sneak=True)
    bar = action_bar()
    out.append(('sneak-using clears the selection', 'Selection Cleared' in bar, bar))
    # Second point on the same track.
    lay(x + 8, z + 10, 1, 0)
    bar = connect((x + 8, z + 10), (x + 8, z + 10), (-1, 0), (-1, 0))
    out.append(('selecting the same track twice asks for a second point', 'select a second point' in bar, bar))
    click_track(x + 8, z + 10, -1, 0, sneak=True)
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
    j1 = joined((x + 1, z + 3, 1, 0), (x + 13, z + 6, -1, 0))
    j2 = joined((x + 1, z + 9, 1, 0), (x + 13, z + 12, -1, 0))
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
    bar = connect((x + 1, z + 6), (x + 13, z + 6), (-1, 0), (1, 0), yb=Y + 2)
    j = joined((x + 1, z + 6, 1, 0, Y), (x + 13, z + 6, -1, 0, Y + 2))
    out = [('a track 2 up and 12 along joins with a slope curve', j, bar)]
    cmd(f'tp @s {x + 6.5} {Y + 2} {z + 11.5}')
    ctl('look-at', x + 7, Y + 1, z + 6)
    time.sleep(1.5)
    out.append(('screenshot of the slope (look at it)', True, shot('slope')))
    return out


def check_track_girder():
    x, z = 100, 0
    arena(x, z)
    # On two pillars, so the girders under the curve hang in the air.
    h = Y + 4
    cmd(f'fill {x + 2} {Y} {z + 2} {x + 2} {h - 1} {z + 2} minecraft:stone')
    cmd(f'fill {x + 12} {Y} {z + 12} {x + 12} {h - 1} {z + 12} minecraft:stone')
    cmd(f'fill {x - 1} {h - 1} {z + 1} {x + 1} {h - 1} {z + 3} minecraft:stone')
    cmd(f'fill {x + 11} {h - 1} {z + 13} {x + 13} {h - 1} {z + 15} minecraft:stone')
    hold(TRACK, 64)
    lay(x + 2, z + 2, 1, 0, y=h)
    lay(x + 12, z + 12, 0, -1, y=h)
    cmd('item replace entity @s weapon.offhand with create:metal_girder 64')
    time.sleep(0.5)
    bar = connect((x + 2, z + 2), (x + 12, z + 12), (-1, 0), (0, 1), ya=h, yb=h)
    c = curve_along(x + 2, z + 2, 1, 0, h) + curve_along(x + 12, z + 12, 0, -1, h)
    # `TrackPaver.paveStraight`: wall-like blocks go under each rail, beside the centre line.
    under = [block(x + i, h - 1, z + k) for i in (3, 4) for k in (1, 3)]
    out = [('with girders in the off hand the curve has girders', 'Girder: 1b' in c, f'{bar} {c[:160]}'),
           ('girders go under the straight pieces', all('metal_girder' in u for u in under), ' '.join(under))]
    cmd('item replace entity @s weapon.offhand with minecraft:air')
    cmd(f'tp @s {x + 13.5} {Y} {z + 1.5}')
    ctl('look-at', x + 8, h - 1, z + 7)
    time.sleep(1.5)
    out.append(('screenshot of the girder curve (look at it)', True, shot('girder')))
    return out


def check_track_reload():
    """The curves of the checks above survive saving and opening the world again."""
    keys = [((61, 9, 1, 0), (73, 12, -1, 0)), ((61, 3, 1, 0), (73, 6, -1, 0)), ((102, 2, 1, 0, Y + 4), (112, 12, 0, -1, Y + 4))]
    before = [curve_along(*a) + curve_along(*b) for a, b in keys]
    reload_world()
    after = [curve_along(*a) + curve_along(*b) for a, b in keys]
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
