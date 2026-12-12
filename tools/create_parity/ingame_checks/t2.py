"""In-game checks of package T2, the track graph (see ingame.py; helpers in ingame_lib.py).

A player lays track by look, breaks a piece and lays it again, and `/create trains` (Create's railway
report) follows at once: networks split and merge, a 90 degree curve joins its own network. A station
and a signal item are clicked on a track (the action bar answers as Create's does, the overlay shows)
and placed beside it: the report lists them, they survive a reload, and breaking the station takes it
off the graph. Two rows side by side stay two networks. Screenshots go to .local/create-95/shots/t2
(CREATE_SHOTS overrides): look at them.
"""
import os
import re
import time
from pathlib import Path

from ingame_lib import *  # noqa: F401,F403

SHOTS = Path(os.environ.get('CREATE_SHOTS', '/home/benceb/workspaces/horizon/.local/create-95/shots/t2'))
TRACK = 'create:track'
STATION = 'create:track_station'
SIGNAL = 'create:track_signal'


def shot(name, hud=False):
    SHOTS.mkdir(parents=True, exist_ok=True)
    path = SHOTS / f'{name}.png'
    if hud:
        ctl('screenshot', str(path))
    else:
        clean_shot(path)
    return str(path)


def lay(x, z, dx, dz, y=Y):
    """Places a track at x y z the way a player does, looking along (dx, dz) at the floor below."""
    cmd(f'tp @s {x + 0.5 - 2.2 * dx} {y} {z + 0.5 - 2.2 * dz}')
    time.sleep(0.4)
    ctl('look-at-block', x, y - 1, z, 'up')
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(3)


def click_track(x, z, from_dx, from_dz, y=Y, sneak=False):
    """Right-clicks the track at x y z with what is in hand, standing off along (from_dx, from_dz)."""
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


def place_on_floor(x, z, y=Y):
    """Right-clicks the floor's top at x y-1 z with the held block, from two blocks south."""
    cmd(f'tp @s {x + 0.5} {y} {z + 2.5}')
    time.sleep(0.4)
    ctl('look-at-block', x, y - 1, z, 'up')
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(5)


def report():
    """`/create trains`: (networks, signal groups, [(nodes, signals, stations) of the nearest graphs], text)."""
    wait_ticks(3)
    text = cmd('create trains')
    def num(label):
        m = re.search(label + r': (\d+)', text)
        return int(m.group(1)) if m else None
    graphs = []
    for m in re.finditer(r'(\w{5}) with (\d+) Nodes((?: -> \d+ (?:Signals|Stations))*)', text):
        sig = re.search(r'-> (\d+) Signals', m.group(3))
        sta = re.search(r'-> (\d+) Stations', m.group(3))
        graphs.append((int(m.group(2)), int(sig.group(1)) if sig else 0, int(sta.group(1)) if sta else 0))
    return num('Track Networks'), num('Signal Groups'), graphs, text


def clear_railways():
    """The arenas of earlier checks may hold track: the report counts every network."""
    return report()[0] or 0


def check_track_graph():
    x, z = 100, 0
    arena(x, z)
    before = clear_railways()
    hold(TRACK, 64)
    out = []
    for i in range(7):
        lay(x + 2 + i, z + 4, 1, 0)
    n, groups, graphs, text = report()
    out.append(('seven tracks laid: one more network, two nodes, one signal group',
                n == before + 1 and (2, 0, 0) in graphs and groups == n, text[-300:]))
    mine(x + 5, Y, z + 4)
    n2, _, graphs2, text = report()
    out.append(('a piece broken in the middle: the network splits in two', n2 == before + 2, text[-300:]))
    lay(x + 5, z + 4, 1, 0)
    n3, _, _, text = report()
    out.append(('laid again: the two merge back', n3 == before + 1, text[-300:]))
    # A second row beside it (side by side) is a network of its own.
    for i in range(7):
        lay(x + 2 + i, z + 6, 1, 0)
    n4, _, _, text = report()
    out.append(('a parallel row two blocks away is a second network', n4 == before + 2, text[-300:]))
    # A 90 degree turn between two tracks (T1's connection): one network with the curve's nodes.
    lay(x + 2, z + 9, 1, 0)
    lay(x + 10, z + 15, 0, 1)
    click_track(x + 2, z + 9, -1, 0)
    click_track(x + 10, z + 15, 0, 1)
    curved = 'turn=true' in block(x + 2, Y, z + 9)
    n5, _, graphs5, text = report()
    out.append(('a 90 degree curve between two tracks is one network with at least 3 nodes',
                curved and n5 == before + 3 and any(g[0] >= 3 for g in graphs5), f'curve placed {curved}; ' + text[-300:]))
    cmd(f'tp @s {x + 6.5} {Y + 9} {z + 19.5}')
    ctl('look-at', x + 6, Y, z + 7)
    time.sleep(1)
    out.append(('screenshot of the rows and the curve (look at it)', True, shot('graph_rows')))
    # The report survives a reload with the same networks.
    reload_world()
    n6, _, graphs6, text = report()
    out.append(('after a reload the report is the same', n6 == n5 and sorted(graphs6) == sorted(graphs5), text[-300:]))
    # Breaking the curve's end track takes the curve off (the curve's network loses it).
    mine(x + 10, Y, z + 15)
    n7, _, graphs7, text = report()
    out.append(('the curve broken at one end: its network is a single track again',
                n7 == before + 3 and not any(g[0] >= 3 for g in graphs7[:3] if g not in graphs), text[-300:]))
    return out


def selected_pos():
    return cmd('data get entity @s SelectedItem.components')


def check_track_targets():
    x, z = 130, 0
    arena(x, z)
    hold(TRACK, 64)
    out = []
    for i in range(10):
        lay(x + 2 + i, z + 4, 1, 0)
    hold(STATION, 4)
    click_track(x + 5, z + 4, -1, 0)
    bar = action_bar()
    comps = selected_pos()
    out.append(('a station item clicked on a track: "Targeted track selected" and the item remembers it',
                ('Targeted track selected' in bar or 'track_target.set' in bar)
                and 'track_targeting_item_selected_pos' in comps, f'{bar} {comps[-200:]}'))
    # The overlay: the held item shows Create's station marker on the selected track.
    cmd(f'tp @s {x + 5.5} {Y + 2} {z + 7.5}')
    ctl('look-at', x + 5.5, Y, z + 4.5)
    time.sleep(1.5)
    out.append(('screenshot of the station overlay on the track (look at it)', True, shot('station_overlay', hud=True)))
    place_on_floor(x + 5, z + 6)
    data = nbt(x + 5, Y, z + 6)
    bar = action_bar()
    out.append(('placed beside it: bound to the track (TargetTrack in its data, "Successfully bound")',
                'TargetTrack' in data and ('Successfully bound' in bar or 'track_target.success' in bar),
                f'{bar} {data[-200:]}'))
    _, _, graphs, text = report()
    out.append(('the report lists one station on the network', any(g[2] == 1 for g in graphs), text[-300:]))
    # A signal two blocks on, from the other side.
    hold(SIGNAL, 4)
    click_track(x + 8, z + 4, 1, 0)
    place_on_floor(x + 8, z + 2)
    _, _, graphs, text = report()
    out.append(('a signal placed the same way: one signal and one station', any(g[1] == 1 and g[2] == 1 for g in graphs),
                text[-300:]))
    # The station's own spot is occupied for a signal (Create's OCCUPIED).
    click_track(x + 5, z + 4, -1, 0)
    bar = action_bar()
    out.append(('a signal on the station\'s spot is refused: "Targeted track is occupied"',
                'occupied' in bar, bar))
    # Clicking off a track with nothing selected: "Right-click the targeted train track first".
    to_hand_empty()
    hold(SIGNAL, 4)
    place_on_floor(x + 13, z + 10)
    bar = action_bar()
    out.append(('placing with no track selected is refused', 'Right-click the targeted' in bar or 'missing' in bar,
                f'{bar} {block(x + 13, Y, z + 10)}'))
    cmd(f'tp @s {x + 6.5} {Y + 4} {z + 9.5}')
    ctl('look-at', x + 6.5, Y, z + 4)
    time.sleep(1)
    out.append(('screenshot of the station and signal beside the track (look at it)', True, shot('targets')))
    station_id = nbt(x + 5, Y, z + 6, 'Id')
    reload_world()
    _, _, graphs, text = report()
    out.append(('after a reload: still one signal and one station, the station keeps its id',
                any(g[1] == 1 and g[2] == 1 for g in graphs) and nbt(x + 5, Y, z + 6, 'Id') == station_id, text[-300:]))
    mine(x + 5, Y, z + 6)
    _, _, graphs, text = report()
    out.append(('the station broken: it leaves the graph, the signal stays',
                any(g[1] == 1 and g[2] == 0 for g in graphs) and not any(g[2] for g in graphs), text[-300:]))
    # Breaking the track under the signal's point drops the point too.
    mine(x + 8, Y, z + 4)
    mine(x + 7, Y, z + 4)
    mine(x + 9, Y, z + 4)
    _, _, graphs, text = report()
    out.append(('the track under the signal broken: no signal left on any graph', not any(g[1] for g in graphs), text[-300:]))
    return out


CHECKS = {
    'track_graph': check_track_graph,
    'track_targets': check_track_targets,
}
SMOKE = ['track_graph']
