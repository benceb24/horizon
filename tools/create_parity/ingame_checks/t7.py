"""In-game checks of package T7: trains run their schedules (see ingame.py; helpers in ingame_lib.py).

Trains are built the way T4's check builds them (station, casing bogeys, glued planks), but double
ended: controls at both ends and a lit blaze burner behind each, the blaze burners being Create's
conductors. A survival player gives each train a schedule by right-clicking a carried blaze burner
with it (`ScheduleItem` on a `ConductorBlockInteractionBehavior`).

- `conductor_handover` (smoke): one train, two stations on one line, "go to B, wait 5 s, go to A,
  wait 5 s" handed over by a click. The train drives there by itself, waits about 100 ticks and comes
  back; an empty hand on the blaze burner takes the schedule back.
- `two_trains`: two trains on one single line with a passing loop in the middle (signals at both ends
  of the loop, cross signals in front of the switches), each running between the two end stations
  in opposite directions for CREATE_T7_MINUTES minutes (10). Their arrivals are counted with
  `/c nav`; neither derails (a collision derails both), neither gets stuck; a reload in the middle
  and the player 400 blocks away for two minutes. `/c nav` also prints the prediction list that a
  display board shows.

Screenshots go to .local/create-95/shots/t7 (CREATE_SHOTS overrides): look at them.
"""
import json
import math
import os
import re
import time
from pathlib import Path

from ingame_lib import *  # noqa: F401,F403
from ingame_checks.t2 import place_on_floor
from ingame_checks.t3 import click_block, click_track, window, assembly_info, DIRS
from ingame_checks.t4 import floor, lay_row, place_station, open_station, glue, train_ids, train_line, stand_at, game_time
from ingame_checks import t1

SHOTS = Path(os.environ.get('CREATE_SHOTS', '/home/benceb/workspaces/horizon/.local/create-95/shots/t7'))
TRACK = 'create:track'
SIGNAL = 'create:track_signal'
MINUTES = float(os.environ.get('CREATE_T7_MINUTES', '10'))
NAV = re.compile(r'Nav (.+?): schedule (\d+), entry (\d+), state (\w+), paused (\w+), arrivals (\d+), '
                 r'station (.+?), destination (.+?) \(([-\d.]+) blocks\), signal (\w+), conductors (\w+)/(\w+), '
                 r'speed ([-\d.]+) m/s, derailed (\w+)')


def shot(name, hud=False):
    SHOTS.mkdir(parents=True, exist_ok=True)
    path = SHOTS / f'{name}.png'
    if hud:
        ctl('screenshot', str(path))
    else:
        clean_shot(path)
    return str(path)


def nav(train):
    """`/c nav <train>` parsed: a dict, or None (with the text in 'text')."""
    out = cmd(f'c nav {train}')
    m = NAV.search(out)
    if not m:
        return {'text': out}
    keys = ['name', 'schedule', 'entry', 'state', 'paused', 'arrivals', 'station', 'destination', 'dist',
            'signal', 'front', 'back', 'speed', 'derailed']
    d = dict(zip(keys, m.groups()))
    for k in ('schedule', 'entry', 'arrivals'):
        d[k] = int(d[k])
    d['speed'] = float(d['speed'])
    d['dist'] = float(d['dist'])
    d['derailed'] = d['derailed'] == 'true'
    d['text'] = out
    return d


def schedule_nbt(a, b, seconds=5):
    """Create's schedule component: go to `a`, wait, go to `b`, wait, again."""
    def entry(name):
        return ('{Instruction:{Id:"create:destination",Data:{Text:"%s"}},'
                'Conditions:[[{Id:"create:delay",Data:{Value:%d,TimeUnit:1}}]]}' % (name, seconds))
    return '{Entries:[%s,%s],Cyclic:1b}' % (entry(a), entry(b))


def place_station_facing(x, z, name, from_dx):
    """T4's `place_station`, but the station item clicked on the track from the east (from_dx 1:
    the station faces west, trains stop there heading west) or the west (-1, as T4)."""
    if from_dx < 0:
        return place_station(x, z, name)
    target = (x + 4, Y, z + 4)
    hold('create:track_station', 4)
    click_track(target[0], target[2], 1, 1)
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


def give_schedule(a, b):
    cmd(f'clear @s create:schedule')
    cmd(f'give @s create:schedule[create:train_schedule={schedule_nbt(a, b)}] 1')
    wait_ticks(4)


def assemble_conducted(x, z, station, stand):
    """Assembly mode at `station` (track at x+4, z+4), one carriage on casing bogeys at x+3 and x-1:
    controls facing west at its east end with a lit blaze burner west of them (the forward conductor),
    controls facing east at its west end with a blaze burner east of them (the backward one). Returns
    (id, front, blaze_offset from the front's x, line) or (None, details)."""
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
    zl = z + 4
    hold('create:railway_casing', 64)
    bogeys = []
    for i in (0, 4):
        t = (x + 4 - (i + 1), Y, zl)
        click_track(t[0], t[2], 0, 1)
        bogeys.append((t[0], Y + 1, t[2]))
    missing = [b for b in bogeys if 'bogey' not in block(*b)]
    if missing:
        return None, f'bogeys missing at {missing}'
    xb, xa = bogeys[0][0], bogeys[1][0]
    cmd(f'fill {xa} {Y + 2} {zl} {xb} {Y + 2} {zl} minecraft:oak_planks')
    cmd(f'setblock {xb} {Y + 3} {zl} create:controls[facing=west]')
    cmd(f'setblock {xb - 1} {Y + 3} {zl} create:blaze_burner[blaze=smouldering,facing=north]')
    cmd(f'setblock {xa} {Y + 3} {zl} create:controls[facing=east]')
    cmd(f'setblock {xa + 1} {Y + 3} {zl} create:blaze_burner[blaze=smouldering,facing=north]')
    wait_ticks(3)
    glued = glue((xb, Y + 1, zl), (xa, Y + 3, zl), ((xa + xb) / 2 + 0.5, Y + 1, z + 8.5))
    open_station(station, stand)
    left, top = window(200, 178)
    time.sleep(0.5)
    ctl('click-at', left + 94 + 13, top + 178 - 24 + 9)
    wait_ticks(20)
    time.sleep(0.5)
    ctl('close', check=False)
    wait_ticks(5)
    new = [i for i in train_ids() if i not in known]
    if not new:
        return None, ('no new train', nbt(*station, 'LastException')[-160:], f'glue: {glued}')
    _, front, line = train_line(new[0])
    if front is None:
        return None, line
    return new[0], front, (xb - 1) - front[0], line


def click_blaze(bx, zl, hand_empty=False):
    """A right-click on the carried blaze burner at (bx, Y+3, zl), standing south of it on the floor."""
    if hand_empty:
        to_hand_empty()
    p = t1.tp_settled(bx + 0.5, Y, zl + 3.5)
    ctl('look-at', bx + 0.5, Y + 3.5, zl + 1.0)
    time.sleep(0.4)
    st = ctl('state', check=False)
    ctl('mouse', 'right', 'click')
    wait_ticks(5)
    held = (st.get('held') or {}).get('item') if isinstance(st.get('held'), dict) else st.get('held')
    CLICK_AT[0] = (p, 'held', held, 'crosshair', st.get('looking_at'))
    return action_bar()


# The client's player position, held item and crosshair target at the last blaze burner click (for
# a failed check's detail).
CLICK_AT = [None]


def hand_over(train, bx, zl, a, b):
    """A survival player hands the schedule (a, b) to the train by clicking its blaze burner.
    Returns (taken, details)."""
    give_schedule(a, b)
    cmd('gamemode survival')
    wait_ticks(4)
    to_hand('create:schedule')
    bar = click_blaze(bx, zl)
    n = nav_until(train, 2)
    if 'following' not in bar:
        bar = action_bar()
    left = count_of('create:schedule')
    cmd('gamemode creative')
    return n.get('schedule') == 2 and left == 0, f'{bar} schedule left {left} (at the click: {CLICK_AT[0]}); {n.get("text", "")[:300]}'


def nav_until(train, schedule, ticks=60):
    """`nav(train)` once its schedule count is `schedule`, or after `ticks` game ticks. A click on a
    carried blaze burner is a mod payload the server runs on its next tick; on a loaded machine the
    check's next commands were answered first (the game log had "Nav ... schedule 0" before the
    server took the click, and the client's inventory still showed the schedule). This waits for
    the train's answer; it never clicks again."""
    n = nav(train)
    for _ in range(ticks // 2):
        if n.get('schedule') == schedule:
            break
        wait_ticks(2)
        n = nav(train)
    return n


def wait_for(train, pred, timeout):
    """Polls `/c nav train` until pred(nav) holds; the last nav and the game time then."""
    end = time.time() + timeout
    n = {}
    while time.time() < end:
        n = nav(train)
        if 'state' in n and pred(n):
            return n, game_time()
        time.sleep(0.4)
    return n, None


def check_conductor_handover():
    x, z = -4000, 4000
    zl = z + 4
    out = []
    floor(x - 32, z, x + 132, z + 12)
    lay_row(x - 30, x + 130, zl)
    wait_ticks(10)
    # HomeA faces west (trains stop there heading west), HomeB east; the train is built at HomeB.
    _, _, err = place_station_facing(x, z, 'T7HomeA', 1)
    sb = stand_b = None
    if not err:
        sb, stand_b, err = place_station(x + 96, z, 'T7HomeB')
    if err:
        out.append(('two stations are placed and named', False, err))
        return out
    built = assemble_conducted(x + 96, z, sb, stand_b)
    ok = built[0] is not None
    out.append(('a double-ended train with a blaze burner at each end is assembled', ok, str(built)[:300]))
    if not ok:
        return out
    train, front, off, _ = built
    n = nav(train)
    out.append(('both blaze burners count as conductors (forward and backward)',
                n.get('front') == 'true' and n.get('back') == 'true', n.get('text', '')[:300]))
    stand_at(front[0] - 3, Y + 4, zl + 6)
    ctl('look-at', front[0] - 3, Y + 2.5, zl + 0.5)
    time.sleep(0.6)
    out.append(('screenshot of the train with its blaze burners (look at it)', True, shot('handover_train')))
    taken, details = hand_over(train, math.floor(front[0] + off), zl, 'T7HomeA', 'T7HomeB')
    out.append(('a survival player right-clicks the carried blaze burner with a schedule: the train takes it '
                '(the item is used up)', taken, details))
    if not taken:
        return out
    n, t_arrive = wait_for(train, lambda n: n['station'] == 'T7HomeA', 60)
    out.append(('it drives backwards to T7HomeA by itself (its rear blaze burner leading) and stops there', t_arrive is not None and not n.get('derailed'),
                n.get('text', '')[:300]))
    if t_arrive is not None:
        _, f, _ = train_line(train)
        if f:
            stand_at(f[0] - 4, Y + 5, zl + 9)
            ctl('look-at', f[0] - 2, Y + 1.5, zl + 0.5)
            time.sleep(0.5)
            out.append(('screenshot of the train standing at T7HomeA (look at it)', True, shot('handover_at_a')))
    n, t_leave = wait_for(train, lambda n: n['station'] == 'none', 30)
    waited = (t_leave - t_arrive) if (t_arrive and t_leave) else None
    out.append(('it waits 5 s (about 100 ticks) at the station, then leaves',
                waited is not None and 95 <= waited <= 140, f'waited {waited} ticks; {n.get("text", "")[:200]}'))
    n, t_back = wait_for(train, lambda n: n['station'] == 'T7HomeB', 60)
    out.append(('it comes back forwards to T7HomeB: arrivals 2',
                t_back is not None and n.get('arrivals') == 2 and not n.get('derailed'), n.get('text', '')[:300]))
    if t_back is None:
        return out
    # An empty hand on the blaze burner takes the schedule back.
    _, f, _ = train_line(train)
    cmd('gamemode survival')
    wait_ticks(2)
    bar = click_blaze(math.floor(f[0] + off) if f else math.floor(front[0] + off), zl, hand_empty=True)
    n = nav_until(train, 0)
    if 'retrieved' not in bar.lower():
        bar = action_bar()
    have = count_of('create:schedule')
    cmd('gamemode creative')
    out.append(('an empty hand on the blaze burner takes the schedule back into the hand',
                n.get('schedule') == 0 and have == 1, f'{bar}; have {have}; {n.get("text", "")[:200]}'))
    return out


def put_sig(tx, tz, look_dx, fx, fz):
    """A signal bound to the track at (tx, tz) for trains going along look_dx (the player clicks the
    track looking that way), its block on the floor at (fx, fz)."""
    hold(SIGNAL, 16)
    side = 1 if fz > tz else -1
    picked = t1.select_track(tx, tz, -look_dx, side)
    place_on_floor(fx, fz)
    wait_ticks(4)
    # What happened, for the detail of a missing signal: the bar after the track click, the player
    # and what the client's crosshair was on.
    SIG_LOG[(fx, Y, fz)] = (picked, action_bar(), (ctl('status', check=False).get('player') or {}).get('position'))
    return (fx, Y, fz)


SIG_LOG = {}


def wrench(p):
    hold('create:wrench', 1)
    cmd(f'tp @s {p[0] + 0.5} {Y} {p[2] - 2.0}')
    time.sleep(0.4)
    ctl('look-at', p[0] + 0.5, Y + 0.5, p[2] + 0.5)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(5)
    return 'cross_signal' in block(*p)


def check_two_trains():
    x, z = -4000, 4200
    zl, zs = z + 4, z
    out = []
    floor(x - 32, z - 8, x + 232, z + 12)
    lay_row(x - 30, x + 230, zl)
    cmd(f'fill {x + 86} {Y} {zs} {x + 134} {Y} {zs} {TRACK}[shape=xo]')
    wait_ticks(10)
    hold(TRACK, 64)
    bar1 = t1.connect((x + 70, zl), (x + 86, zs), (-1, 0), (1, 0))
    wait_ticks(5)
    bar2 = t1.connect((x + 134, zs), (x + 150, zl), (-1, 0), (1, 0))
    wait_ticks(10)
    j1 = t1.joined((x + 86, zs, -1, 0)) or t1.joined((x + 70, zl, 1, 0))
    j2 = t1.joined((x + 134, zs, 1, 0)) or t1.joined((x + 150, zl, -1, 0))
    out.append(('a passing loop: two S-bends from the main line to a siding 4 blocks north', j1 and j2,
                f'{bar1} | {bar2}'))
    if not (j1 and j2):
        return out
    # A depot facing east at the west end, where the first train is built; T7West (facing west,
    # trains stop there heading west) east of it; T7East (facing east) at the east end, where the
    # second train is built.
    sa, stand_a, err = place_station(x, z, 'T7Depot')
    sb = stand_b = None
    if not err:
        _, _, err = place_station_facing(x + 30, z, 'T7West', 1)
    if not err:
        sb, stand_b, err = place_station(x + 196, z, 'T7East')
    if err:
        out.append(('the stations are placed and named', False, err))
        return out
    a = assemble_conducted(x, z, sa, stand_a)
    b = assemble_conducted(x + 196, z, sb, stand_b) if a[0] else (None, 'first failed')
    out.append(('two double-ended blaze-burner trains are assembled, one at each end',
                a[0] is not None and b[0] is not None, f'{str(a)[:200]} | {str(b)[:200]}'))
    if a[0] is None or b[0] is None:
        return out
    ta, fa, offa, _ = a
    tb, fb, offb, _ = b
    # Signals: on the main line west and east of the loop (W1, E1), on both branches near each end
    # (Wm Ws, Em Es), each with one signal per direction. In front of each switch a cross signal, so
    # a train waits before the switch until its whole way through the loop's end is free.
    sigs = {}
    for name, tx, tz, fz_east, fz_west in [
            ('W1', x + 64, zl, zl + 2, zl + 2), ('Wm', x + 92, zl, zl + 2, zl + 2),
            ('Ws', x + 92, zs, zs - 2, zs - 2), ('Em', x + 128, zl, zl + 2, zl + 2),
            ('Es', x + 128, zs, zs - 2, zs - 2), ('E1', x + 156, zl, zl + 2, zl + 2)]:
        sigs[name + '>'] = put_sig(tx, tz, 1, tx - 1, fz_east)
        sigs[name + '<'] = put_sig(tx, tz, -1, tx + 1, fz_west)
    # The server's block entity (the client's block view can lag behind the first placement).
    placed = {k: nbt(*p, 'id') for k, p in sigs.items()}
    missing = {k: v for k, v in placed.items() if 'track_signal' not in v}
    dirs = {k: re.search(r'data: (\d)b', nbt(*p, 'TargetDirection')) for k, p in sigs.items()}
    dirs = {k: (m.group(1) if m else None) for k, m in dirs.items()}
    pairs = [dirs[n + '>'] is not None and dirs[n + '>'] != dirs[n + '<'] for n in ('W1', 'Wm', 'Ws', 'Em', 'Es', 'E1')]
    out.append(('twelve signals placed with their item, two per boundary (one each way)',
                not missing and all(pairs),
                f'missing {missing} {[SIG_LOG.get(sigs[k]) for k in missing]}; directions {dirs}'))
    cross = ['W1>', 'Wm<', 'Ws<', 'Em>', 'Es>', 'E1<']
    crossed = [wrench(sigs[k]) for k in cross]
    out.append(('the six signals in front of the switches made cross signals with a wrench', all(crossed),
                str(dict(zip(cross, crossed)))))
    to_hand_empty()
    stand_at(x + 110, Y + 30, zl + 18)
    ctl('look-at', x + 110, Y, zl - 2)
    time.sleep(1.5)
    out.append(('screenshot of the line, the passing loop and its signals from above (look at it)', True,
                shot('loop_overview')))
    ok_a, det_a = hand_over(ta, math.floor(fa[0] + offa), zl, 'T7East', 'T7West')
    ok_b, det_b = hand_over(tb, math.floor(fb[0] + offb), zl, 'T7West', 'T7East')
    out.append(('a survival player hands each train its schedule by clicking a blaze burner', ok_a and ok_b,
                f'{det_a} | {det_b}'))
    if not (ok_a and ok_b):
        return out
    start = time.time()
    duration = MINUTES * 60
    log = []
    derailed = None
    last_arrival = {ta: (0, start), tb: (0, start)}
    stuck = None
    reloaded = away = passing = False
    siding = 0
    stations = {ta: [], tb: []}
    board = ''
    while time.time() - start < duration:
        el = time.time() - start
        if not reloaded and el > duration * 0.3:
            reloaded = True
            reload_world()
            wait_ticks(20)
            log.append(f'{el:.0f}s reload')
        if not away and el > duration * 0.45:
            away = True
            cmd(f'tp @s {x + 100} {Y + 20} {z + 400}')
            log.append(f'{el:.0f}s away')
        if away is True and el > duration * 0.45 + 120:
            away = 'back'
            stand_at(x + 110, Y + 30, zl + 18)
            ctl('look-at', x + 110, Y, zl - 2)
            log.append(f'{el:.0f}s back')
        for t in (ta, tb):
            n = nav(t)
            if 'state' not in n:
                log.append(f'{el:.0f}s {t}: {n["text"][:120]}')
                continue
            if n['derailed'] and derailed is None:
                derailed = (el, n['text'])
            if n['arrivals'] != last_arrival[t][0]:
                last_arrival[t] = (n['arrivals'], time.time())
                stations[t].append(n['station'])
            elif time.time() - last_arrival[t][1] > 120 and stuck is None:
                stuck = (el, n['text'])
        if not passing and away is not True:
            _, f1, _ = train_line(ta)
            _, f2, _ = train_line(tb)
            for f in (f1, f2):
                if f and abs(f[2] - (zs + 0.5)) < 0.1:
                    siding += 1
            if f1 and f2 and x + 76 < f1[0] < x + 144 and x + 76 < f2[0] < x + 144:
                passing = True
                stand_at((f1[0] + f2[0]) / 2, Y + 12, zl + 14)
                ctl('look-at', (f1[0] + f2[0]) / 2, Y + 1, zl - 2)
                time.sleep(0.2)
                shot('passing')
                log.append(f'{el:.0f}s passing {f1} {f2}')
        if 'Board:' in (n.get('text') or ''):
            board = n['text'][n['text'].index('Board:'):]
        if derailed or stuck:
            break
        time.sleep(3)
    na, nb = nav(ta), nav(tb)
    out.append((f'{MINUTES:g} minutes, two trains: no derailing (no collision)', derailed is None and not
                na.get('derailed') and not nb.get('derailed'), str(derailed or '') + ' ' + ' | '.join(log)[-500:]))
    out.append(('neither train goes 2 minutes without an arrival (no deadlock in the loop)', stuck is None,
                str(stuck or '')))
    want = max(2, int(MINUTES * 0.8))
    out.append((f'both keep arriving, alternating stations (at least {want} arrivals each)',
                na.get('arrivals', 0) >= want and nb.get('arrivals', 0) >= want
                and all(s[i] != s[i + 1] for s in stations.values() for i in range(len(s) - 1)),
                f'{ta} {na.get("arrivals")} {stations[ta]}; {tb} {nb.get("arrivals")} {stations[tb]}'))
    out.append(('they kept running through the reload and with the player 400 blocks away',
                reloaded and away == 'back' and len(stations[ta]) >= 2 and len(stations[tb]) >= 2, ' | '.join(log)[-300:]))
    out.append(('the trains pass each other in the loop: one takes the siding (seen there in polls)',
                siding > 0, f'{siding} polls with a train on the siding'))
    # Polls are 3 s apart, so catching both in the loop is luck: not a failure when missed.
    out.append(('screenshot of both trains in the loop at once, when a poll caught it (look at it)', True,
                str(SHOTS / 'passing.png') if passing else 'not caught in a poll'))
    out.append(('a display board\'s prediction list names both trains and both stations',
                'T7West' in board and 'T7East' in board, board[:300]))
    to_hand_empty()
    stand_at(x + 110, Y + 30, zl + 18)
    ctl('look-at', x + 110, Y, zl - 2)
    time.sleep(1.0)
    out.append(('screenshot at the end of the run (look at it)', True, shot('end_of_run')))
    return out


CHECKS = {
    'conductor_handover': check_conductor_handover,
    'two_trains': check_two_trains,
}
SMOKE = ['conductor_handover']
