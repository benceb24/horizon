"""In-game checks of package T2, the track graph (see ingame.py; helpers in ingame_lib.py).

Rows of track are laid with /fill (a player laying track beside track gets slopes from T1's step check
for now); a player breaks a piece, it is set again, and `/create trains` (Create's railway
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


def lay(x, z, dx, dz, y=Y, back=2.2):
    """Places a track at x y z the way a player does, looking along (dx, dz) at the floor below from
    `back` blocks behind it."""
    cmd(f'tp @s {x + 0.5 - back * dx} {y} {z + 0.5 - back * dz}')
    time.sleep(0.4)
    ctl('look-at-block', x, y - 1, z, 'up')
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(3)


def row(x0, x1, z, y=Y):
    """A straight east-west row. Laid with /fill: a track laid by a player beside another track
    turns into a slope (T1's step check reads the neighbouring track as a sturdy step)."""
    cmd(f'fill {x0} {y} {z} {x1} {y} {z} {TRACK}[shape=xo]')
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


def mine_from_south(x, y, z, seconds=2.0):
    """Holds attack on the south face of the block at x y z until it breaks (a curve leaving its north
    end would take the click otherwise)."""
    cmd(f'tp @s {x + 0.5} {y} {z + 2.5} 180 0')
    time.sleep(0.5)
    ctl('look-at', x + 0.5, y + 0.1, z + 1)
    time.sleep(0.3)
    ctl('mouse', 'left', 'down')
    end = time.time() + seconds
    while time.time() < end and 'air' not in block(x, y, z):
        time.sleep(0.05)
    ctl('mouse', 'left', 'up')


def report():
    """`/create trains`: (networks, signal groups, [(nodes, signals, stations) of the nearest graphs], text)."""
    wait_ticks(3)
    text = cmd('create trains')
    def num(label):
        m = re.search(label + r': (\d+)', text)
        return int(m.group(1)) if m else None
    graphs = []
    for m in re.finditer(r'(\w{5}) with (\d+) Nodes((?:\s+-> \d+ (?:Signals|Stations))*)', text):
        sig = re.search(r'-> (\d+) Signals', m.group(3))
        sta = re.search(r'-> (\d+) Stations', m.group(3))
        graphs.append((int(m.group(2)), int(sig.group(1)) if sig else 0, int(sta.group(1)) if sta else 0))
    return num('Track Networks'), num('Signal Groups'), graphs, text


def clear_railways():
    """The arenas of earlier checks may hold track: the report counts every network."""
    return report()[0] or 0


def check_track_graph():
    # Away from every other check's track (T1's girder check uses x 100, z 0): graphs other
    # checks left behind are never among the report's nearest ones here.
    x, z = 100, -2600
    arena(x, z)
    before = clear_railways()
    hold(TRACK, 64)
    out = []
    row(x + 2, x + 8, z + 4)
    n, groups, graphs, text = report()
    out.append(('seven tracks: one more network, two nodes, one signal group',
                n == before + 1 and (2, 0, 0) in graphs and groups == n, text[-300:]))
    mine(x + 5, Y, z + 4)
    n2, _, graphs2, text = report()
    out.append(('a piece broken in the middle: the network splits in two', n2 == before + 2, text[-300:]))
    cmd(f'setblock {x + 5} {Y} {z + 4} {TRACK}[shape=xo]')
    n3, _, _, text = report()
    out.append(('laid again: the two merge back', n3 == before + 1, text[-300:]))
    # A second row beside it (side by side) is a network of its own.
    row(x + 2, x + 8, z + 2)
    n4, _, _, text = report()
    out.append(('a parallel row two blocks away is a second network', n4 == before + 2, text[-300:]))
    # A 90 degree turn between two tracks (T1's connection, as `connect` in t1.py): one network with
    # the curve's nodes. The arena's floor ends at z+16: more floor south of it, so the player
    # clicking the second end from the south stands on it.
    cmd(f'fill {x - 2} {Y - 1} {z + 17} {x + 16} {Y - 1} {z + 22} minecraft:stone')
    cmd(f'fill {x - 2} {Y} {z + 17} {x + 16} {Y + 8} {z + 22} minecraft:air')
    lay(x + 2, z + 6, 1, 0)
    lay(x + 12, z + 16, 0, 1)
    click_track(x + 2, z + 6, -1, 0)
    click_track(x + 12, z + 16, 0, 1)
    wait_ticks(5)
    bar = action_bar()
    # The curve starts where T1's straight pieces end (`end1Extent`), not at the clicked track.
    west = curve_end(x + 2, z + 6, 1, 0)
    south = curve_end(x + 12, z + 16, 0, -1)
    curved = west is not None and south is not None
    n5, _, graphs5, text = report()
    out.append(('a 90 degree curve (10 by 10) between two tracks is one network with at least 3 nodes',
                curved and n5 == before + 3 and any(g[0] >= 3 for g in graphs5), f'curve placed {curved} {bar}; ' + text[-300:]))
    cmd(f'setblock {x + 7} {Y + 11} {z + 21} minecraft:barrier')
    cmd(f'tp @s {x + 7.5} {Y + 12} {z + 21.5}')
    time.sleep(0.5)
    ctl('look-at', x + 7, Y, z + 8)
    time.sleep(1.5)
    out.append(('screenshot of the rows and the curve (look at it)', True, shot('graph_rows')))
    # The report survives a reload with the same networks.
    reload_world()
    n6, _, graphs6, text = report()
    out.append(('after a reload the report is the same', n6 == n5 and sorted(graphs6) == sorted(graphs5), text[-300:]))
    # Breaking the track the curve starts from takes the curve off: its other end lets go, and the
    # straight pieces either side are networks of two nodes each.
    if south is not None:
        mine_from_south(x + 12, Y, south)
    wait_ticks(5)
    n7, _, graphs7, text = report()
    gone = curve_end(x + 2, z + 6, 1, 0) is None
    out.append(('the curve broken at one end: the other end lets go, no network has the curve\'s nodes any more',
                # The report lists the 5 nearest graphs: the 4 nearest are this check's own.
                curved and gone and n7 == before + 4 and not any(g[0] >= 3 for g in graphs7[:4]),
                f"{south} {block(x + 12, Y, south or 0)} " + text[-300:]))
    return out


def curve_end(x, z, dx, dz, reach=12, y=Y):
    """The z (or x, walking along x) of the first track holding a curve (turn=true) from x y z along
    (dx, dz); None when there is none."""
    for i in range(reach):
        at = (x + dx * i, y, z + dz * i)
        if 'turn=true' in block(*at):
            return at[2] if dz else at[0]
    return None


def selected_pos():
    return cmd('data get entity @s SelectedItem.components')


def check_track_targets():
    x, z = 130, 0
    arena(x, z)
    hold(TRACK, 64)
    out = []
    row(x + 2, x + 11, z + 4)
    hold(STATION, 4)
    click_track(x + 5, z + 4, -1, 1)
    bar = action_bar()
    comps = selected_pos()
    out.append(('a station item clicked on a track: "Targeted track selected" and the item remembers it',
                ('Targeted track selected' in bar or 'track_target.set' in bar)
                and 'track_targeting_item_selected_pos' in comps, f'{bar} {comps[-200:]}'))
    # The overlay: the held item shows Create's station marker on the selected track.
    cmd(f'tp @s {x + 5.5} {Y + 3} {z + 9.5}')
    ctl('look-at', x + 5.5, Y, z + 4.5)
    time.sleep(1.5)
    out.append(('screenshot of the station overlay on the track (look at it)', True, shot('station_overlay')))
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
    click_track(x + 8, z + 4, 1, -1)
    place_on_floor(x + 8, z + 2)
    _, _, graphs, text = report()
    out.append(('a signal placed the same way: one signal and one station', any(g[1] == 1 and g[2] == 1 for g in graphs),
                text[-300:]))
    # The station's own spot is occupied for a signal (Create's OCCUPIED).
    click_track(x + 5, z + 4, -1, 1)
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
