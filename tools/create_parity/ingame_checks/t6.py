"""In-game checks of package T6, signals and track observers (see ingame.py; helpers in ingame_lib.py).

A row of track gets two signals, placed the way a player does (the signal item clicked on the track,
then on the floor beside it): the report counts the new signal groups, and while the player holds a
signal item the track shows each group in its colour. `/c occupy <pos>` puts a test train on the track
(trains that move come with package T4): the signal guarding that block turns red, then green when it
leaves. A comparator reads 15 from a red signal, a powered signal is red, a wrench makes a signal a
cross signal (yellow when the signal after it is red), and an observer is powered while a train is on
its spot. The state survives a reload, a broken signal leaves the graph, and a second row beside the
first keeps its own groups. Screenshots go to .local/create-95/shots/t6 (CREATE_SHOTS overrides):
look at them.
"""
import os
import re
import time
from pathlib import Path

from ingame_lib import *  # noqa: F401,F403
from ingame_checks.t2 import click_track, place_on_floor, report, row
from ingame_checks import t1

SHOTS = Path(os.environ.get('CREATE_SHOTS', '/home/benceb/workspaces/horizon/.local/create-95/shots/t6'))
SIGNAL = 'create:track_signal'
OBSERVER = 'create:track_observer'


def shot(name, hud=False):
    SHOTS.mkdir(parents=True, exist_ok=True)
    path = SHOTS / f'{name}.png'
    if hud:
        ctl('screenshot', str(path))
    else:
        clean_shot(path)
    return str(path)


def state(x, z, y=Y):
    m = re.search(r'(RED|GREEN|YELLOW|INVALID)', nbt(x, y, z, 'State'))
    return m.group(1) if m else None


def occupy(x, z, y=Y):
    cmd(f'c occupy {x} {y} {z}')
    wait_ticks(25)


def unoccupy():
    cmd('c occupy clear')
    wait_ticks(5)


def put_signal(item, x, z, side_dz, from_dx=-1):
    """The item clicked on the track at x z (standing off to the west and to `side_dz`), then placed on
    the floor two blocks to that side."""
    hold(item, 8)
    t1.select_track(x, z, from_dx, side_dz)
    place_on_floor(x, z + 2 * side_dz)
    wait_ticks(5)
    return (x, z + 2 * side_dz)


def close_up(x, z):
    """The camera north of the signals (at z+4), close and a little above them."""
    to_hand_empty()
    cmd(f'setblock {x + 8} {Y + 1} {z} minecraft:barrier')
    cmd(f'tp @s {x + 8.5} {Y + 2} {z + 0.5}')
    time.sleep(0.4)
    ctl('look-at', x + 8.5, Y + 0.5, z + 4.5)
    time.sleep(1.5)


def check_signals():
    x, z = 160, 0
    arena(x, z)
    out = []
    unoccupy()
    hold('create:track', 64)
    row(x + 1, x + 15, z + 6)
    n0, g0, graphs0, _ = report()
    a = put_signal(SIGNAL, x + 6, z + 6, -1)
    b = put_signal(SIGNAL, x + 11, z + 6, -1)
    n1, g1, graphs1, text = report()
    out.append(('two signals placed with their item: the network has two signals, its one group split in three',
                any(g[1] == 2 for g in graphs1) and g1 == (g0 or 0) + 3, text[-300:]))
    wait_ticks(5)
    out.append(('both signals are green with no train', state(*a) == 'GREEN' and state(*b) == 'GREEN',
                f'{state(*a)} {state(*b)} {block(a[0], Y, a[1])}'))
    # The coloured groups, shown while the item is held.
    hold(SIGNAL, 8)
    cmd(f'setblock {x + 8} {Y + 6} {z + 11} minecraft:barrier')
    cmd(f'tp @s {x + 8.5} {Y + 7} {z + 11.5}')
    time.sleep(0.5)
    ctl('look-at', x + 8.5, Y, z + 5)
    time.sleep(2)
    out.append(('screenshot: three coloured blocks of track while a signal item is held (look at it)', True,
                shot('groups_overlay')))
    # Comparators north of both signals, reading them.
    for p in (a, b):
        cmd(f'setblock {p[0]} {Y} {p[1] - 1} minecraft:comparator[facing=south]')
    wait_ticks(4)
    # Which way they face: a train in the middle block turns one of them red.
    occupy(x + 9, z + 6)
    sa, sb = state(*a), state(*b)
    east = sa == 'RED'
    out.append(('a train between the signals: the one guarding that block turns red, the other stays green',
                (sa, sb) in (('RED', 'GREEN'), ('GREEN', 'RED')), f'{sa} {sb}'))
    close_up(x, z)
    out.append(('screenshot: one red light (look at it)', True, shot('red_light')))
    # The lamps face along the track: from the west, along the row of signals.
    cmd(f'tp @s {x + 3.5} {Y} {z + 3.5}')
    time.sleep(0.4)
    ctl('look-at', x + 6.5, Y + 0.6, z + 4.5)
    time.sleep(1.5)
    out.append(('screenshot: the lamps from along the track, one lit red (look at it)', True, shot('red_lamps')))
    # The comparator beside the red one (placed before the train came, it hears the change).
    red, green = (a, b) if east else (b, a)
    comp = nbt(red[0], Y, red[1] - 1, 'OutputSignal')
    out.append(('a comparator reads 15 from the red signal', re.search(r'\b15\b', comp) is not None, comp))
    unoccupy()
    wait_ticks(20)
    out.append(('the train gone: both green again, the comparator 0',
                state(*a) == 'GREEN' and state(*b) == 'GREEN' and re.search(r'\b0\b', nbt(red[0], Y, red[1] - 1, 'OutputSignal')) is not None,
                f'{state(*a)} {state(*b)} {nbt(red[0], Y, red[1] - 1, "OutputSignal")}'))
    # A lever beside a signal powers it: forced red.
    lever = (green[0] + 1, green[1])
    cmd(f'setblock {lever[0]} {Y} {lever[1]} minecraft:lever[face=floor,facing=north]')
    cmd(f'setblock {lever[0]} {Y + 1} {lever[1] - 3} minecraft:barrier')
    cmd(f'tp @s {lever[0] + 0.5} {Y + 2} {lever[1] - 2.5}')
    time.sleep(0.5)
    to_hand_empty()
    ctl('interact', lever[0], Y, lever[1], 'up')
    wait_ticks(5)
    out.append(('a lever on beside a signal: powered and red',
                'powered=true' in block(green[0], Y, green[1]) and state(*green) == 'RED',
                f'{block(green[0], Y, green[1])} {state(*green)} {block(*lever[:1], Y, lever[1])}'))
    to_hand_empty()
    ctl('interact', lever[0], Y, lever[1], 'up')
    wait_ticks(10)
    out.append(('the lever off: unpowered (4 ticks later) and green again',
                'powered=false' in block(green[0], Y, green[1]) and state(*green) == 'GREEN',
                f'{block(green[0], Y, green[1])} {state(*green)}'))
    # Chain: the first signal (the one trains meet first) made a cross signal with a wrench, and a
    # train in the block after the second signal: second red, first yellow.
    first, second = (a, b) if east else (b, a)
    after = (x + 13, z + 6) if east else (x + 3, z + 6)
    hold('create:wrench', 1)
    cmd(f'tp @s {first[0] + 0.5} {Y} {first[1] - 2.0}')
    time.sleep(0.4)
    ctl('look-at', first[0] + 0.5, Y + 0.5, first[1] + 0.5)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(5)
    bar = action_bar()
    out.append(('a wrench on a signal: it turns into a cross signal ("Allow passage if section fully traversable")',
                'cross_signal' in block(first[0], Y, first[1]) and ('traversable' in bar or 'cross_signal' in bar),
                f'{block(first[0], Y, first[1])} {bar}'))
    occupy(*after)
    s1, s2 = state(*first), state(*second)
    # Create's cross signal: green only when every path after it is free; its one path is red.
    out.append(('a train after the second signal: the second is red, the cross signal before it red too',
                s2 == 'RED' and s1 == 'RED', f'{s1} {s2}'))
    close_up(x, z)
    out.append(('screenshot: cross signal and the signal after it, both red (look at it)', True, shot('chain')))
    # A reload keeps the signals' groups and states.
    reload_world()
    unoccupy()
    occupy(*after)
    n2, g2, graphs2, text = report()
    out.append(('after a reload: same groups, the cross signal stays, the chain still works',
                g2 == g1 and 'cross_signal' in block(first[0], Y, first[1]) and state(*second) == 'RED'
                and state(*first) == 'RED', f'{g2} {g1} {state(*first)} {state(*second)} ' + text[-200:]))
    unoccupy()
    # A second row beside the first, with its own signal, keeps to itself.
    hold('create:track', 64)
    row(x + 1, x + 15, z + 12)
    c = put_signal(SIGNAL, x + 6, z + 12, 1)
    occupy(x + 9, z + 12)
    occupy(x + 3, z + 12)
    out.append(('a second row beside it: trains on it leave the first row green',
                state(*a) == 'GREEN' and state(*b) == 'GREEN' and state(*c) == 'RED', f'{state(*a)} {state(*b)} {state(*c)}'))
    unoccupy()
    # Breaking a signal takes it off the graph and joins its blocks back.
    mine(first[0], Y, first[1])
    wait_ticks(5)
    n3, g3, graphs3, text = report()
    two_before = sum(1 for g in graphs2 if g[1] == 2)
    two_after = sum(1 for g in graphs3 if g[1] == 2)
    out.append(('a signal broken: it leaves the graph (the first row has one signal left), the other still works',
                'air' in block(first[0], Y, first[1]) and two_after == two_before - 1 and state(*second) == 'GREEN',
                f'{two_before} {two_after} {state(*second)} ' + text[-300:]))
    return out


def check_observer():
    x, z = 190, 0
    arena(x, z)
    out = []
    unoccupy()
    hold('create:track', 64)
    row(x + 1, x + 15, z + 6)
    o = put_signal(OBSERVER, x + 8, z + 6, -1)
    _, _, graphs, text = report()
    out.append(('an observer placed with its item is bound to the track', 'TargetTrack' in nbt(o[0], Y, o[1]),
                nbt(o[0], Y, o[1])[-200:]))
    cmd(f'setblock {o[0] + 1} {Y} {o[1]} minecraft:redstone_lamp')
    wait_ticks(3)
    out.append(('no train: not powered', 'powered=false' in block(*o[:1], Y, o[1]), block(o[0], Y, o[1])))
    occupy(x + 8, z + 6)
    out.append(('a train on its spot: powered, and the lamp beside it lit',
                'powered=true' in block(o[0], Y, o[1]) and 'lit=true' in block(o[0] + 1, Y, o[1]),
                f'{block(o[0], Y, o[1])} {block(o[0] + 1, Y, o[1])}'))
    to_hand_empty()
    cmd(f'tp @s {x + 8.5} {Y + 4} {z + 9.5}')
    ctl('look-at', x + 8.5, Y, z + 5)
    time.sleep(1.5)
    out.append(('screenshot: observer overlay on the track and the lit lamp (look at it)', True, shot('observer')))
    unoccupy()
    wait_ticks(12)
    out.append(('the train gone: off again (8 ticks later)', 'powered=false' in block(o[0], Y, o[1]), block(o[0], Y, o[1])))
    # A filter: with an item in it, a test train (no cargo) doesn't power it.
    hold('minecraft:coal', 1)
    cmd(f'tp @s {o[0] + 0.5} {Y + 1.6} {o[1] + 1.8}')
    time.sleep(0.4)
    ctl('look-at', o[0] + 0.5, Y + 0.97, o[1] + 0.5)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(5)
    filt = nbt(o[0], Y, o[1], 'Filter')
    occupy(x + 8, z + 6)
    out.append(('a filter set by clicking the top with coal: a train without coal leaves it off',
                'coal' in filt and 'powered=false' in block(o[0], Y, o[1]), f'{filt} {block(o[0], Y, o[1])}'))
    unoccupy()
    return out


def state_at(p):
    return state(p[0], p[1])


def check_train_signals():
    """A real train (T4) driven east past two signals: the one behind it turns red while it is in
    the block between them, then the next one when it has passed that too."""
    from ingame_checks.t4 import build_train, train_line, cruise
    x, z = 300, 40
    out = []
    unoccupy()
    station, built = build_train(x, z, 'T6Sig', carriages=1, west=10, east=110)
    ok = isinstance(built, tuple) and built[0] is not None
    out.append(('a one-carriage train is assembled (T4)', ok, str(built)[:300]))
    if not ok:
        return out
    name = built[1]
    a = put_signal(SIGNAL, x + 40, z + 4, -1)
    b = put_signal(SIGNAL, x + 70, z + 4, -1)
    wait_ticks(10)
    out.append(('two signals ahead of it, both green', state_at(a) == 'GREEN' and state_at(b) == 'GREEN',
                f'{state_at(a)} {state_at(b)}'))
    cruise(name, 10)
    seen = {}
    end = time.time() + 60
    while time.time() < end:
        _, f, _ = train_line(name)
        if f is None:
            time.sleep(0.3)
            continue
        # The carriage is about 5 blocks long: its back is past a signal 8 blocks after the front.
        if x + 52 <= f[0] <= x + 66 and 'between' not in seen:
            seen['between'] = (f[0], state_at(a), state_at(b))
            stand = (x + 55, Y + 6, z + 12)
            cmd(f'setblock {stand[0]} {stand[1] - 1} {stand[2]} minecraft:barrier')
            cmd(f'tp @s {stand[0] + 0.5} {stand[1]} {stand[2] + 0.5}')
            ctl('look-at', x + 55, Y, z + 4)
            to_hand_empty()
            time.sleep(0.3)
            seen['shot'] = shot('train_between')
        if f[0] >= x + 82 and 'past' not in seen:
            seen['past'] = (f[0], state_at(a), state_at(b))
            cmd(f'c train {name} stop')
            break
        time.sleep(0.2)
    btw = seen.get('between')
    out.append(('the train between the signals: the first (behind it) is red, the second green',
                btw is not None and btw[1] == 'RED' and btw[2] == 'GREEN', str(btw)))
    out.append(('screenshot: train between the signals, the one behind it red (look at it)', 'shot' in seen,
                seen.get('shot', '')))
    past = seen.get('past')
    out.append(('the train past the second: the second is red, the first green again',
                past is not None and past[1] == 'GREEN' and past[2] == 'RED', str(past)))
    return out


CHECKS = {
    'signals': check_signals,
    'train_signals': check_train_signals,
    'observer': check_observer,
}
SMOKE = ['signals']
