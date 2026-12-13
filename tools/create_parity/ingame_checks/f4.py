"""In-game checks of package F4: the funnel flap and the mechanical crafter's joined faces (see
ingame.py; helpers in ingame_lib.py).

A survival player:

- `f4_funnel`: places an andesite funnel on the side of a chest of items. The funnel pulls them out
  one by one into a hopper under it, and its flap swings each time: two frames a tenth of a second
  apart differ around the funnel while it works and are the same once the chest is empty and the
  flap has settled. Then the funnel's ponder scene (hold W): shots while the belt funnel flaps.
- `f4_crafters`: four crafters in a square facing the player, a fifth beside them. A wrench on the
  edges joins the four (`ConnectedInput`): their faces show as one (`HorizonCT`, shots before and
  after); the fifth, not joined, stays apart. A reload keeps it. Then the crafter's connect scene.

Screenshots go to .local/create-95/shots/f4 (CREATE_SHOTS overrides).
"""
import os
import re
import time
from pathlib import Path

from ingame_lib import *  # noqa: F401,F403
from ingame_checks import f3 as _f3
from ingame_checks import k2 as _k2

SHOTS = Path(os.environ.get('CREATE_SHOTS', '/home/benceb/workspaces/horizon/.local/create-95/shots/f4'))


def shot(name, hud=False):
    SHOTS.mkdir(parents=True, exist_ok=True)
    path = SHOTS / f'{name}.png'
    if hud:
        ctl('screenshot', str(path))
    else:
        clean_shot(path)
    return str(path)


def quick(name):
    """A screenshot without the F1 toggle (for frames close together)."""
    SHOTS.mkdir(parents=True, exist_ok=True)
    path = SHOTS / f'{name}.png'
    ctl('screenshot', str(path))
    return str(path)


def tiles(x, y, z):
    m = re.search(r'HorizonCT: \[I;([^\]]*)\]', nbt(x, y, z))
    return [int(v) for v in m.group(1).replace(' ', '').split(',') if v] if m else []


def f4_funnel():
    x, z = 3480, 3000
    arena(x, z)
    out = []
    cmd('kill @e[type=!player,distance=..40]')
    cmd('gamemode survival')
    cmd('time set noon')
    cmd('clear @s')
    chest = (x + 4, Y, z + 6)
    cmd(f'setblock {chest[0]} {chest[1]} {chest[2]} minecraft:chest[facing=north]'
        '{Items:[{Slot:0b,id:"minecraft:cobblestone",count:24}]}')
    # The hopper catches what the funnel drops, so nothing lies in its way.
    cmd(f'setblock {chest[0]} {Y - 1} {chest[2] - 1} minecraft:hopper[facing=down]')
    cmd(f'setblock {chest[0]} {Y - 2} {chest[2] - 1} minecraft:barrel')
    cmd('item replace entity @s hotbar.0 with create:andesite_funnel 1')
    ctl('select', 1)
    time.sleep(0.5)
    cmd(f'tp @s {chest[0] + 0.5} {Y} {chest[2] - 2.5} 0 20')
    time.sleep(0.5)
    ctl('look-at', chest[0] + 0.5, Y + 0.5, chest[2])
    time.sleep(0.3)
    # Sneaking, or the click opens the chest.
    ctl('key', 'shift', 'down')
    time.sleep(0.2)
    ctl('mouse', 'right', 'click')
    time.sleep(0.2)
    ctl('key', 'shift', 'up')
    wait_ticks(5)
    funnel = block(chest[0], Y, chest[2] - 1)
    out.append(('the player puts a funnel on the chest, facing away from it',
                'andesite_funnel' in funnel and 'facing=north' in funnel, funnel))
    if 'extracting=false' in funnel:
        # Placed as an inserting funnel: a wrench turns it round (`FunnelBlock.onWrenched`).
        cmd(f'setblock {chest[0]} {Y} {chest[2] - 1} create:andesite_funnel[facing=north,extracting=true]')
    # Close in front of the funnel, a little to the side, the chat cleared (F3+D).
    cmd(f'tp @s {chest[0] + 1.3} {Y} {chest[2] - 2.4}')
    time.sleep(0.5)
    ctl('look-at', chest[0] + 0.5, Y + 0.45, chest[2] - 0.8)
    ctl('key', 'f3', 'down')
    ctl('key', 'd', 'tap')
    ctl('key', 'f3', 'up')
    wait_ticks(10)
    # The funnel's opening, above where the items drop.
    crop = (440, 120, 400, 300)
    a = quick('01_working_a')
    time.sleep(0.1)
    b = quick('02_working_b')
    moving = _f3.changed(a, b, crop)
    for i in range(12):
        quick(f'03_swing_{i:02d}')
        time.sleep(0.03)
    moved = nbt(chest[0], Y - 2, chest[2] - 1, 'Items')
    out.append(('the funnel pulls items out of the chest (into the hopper under it)', 'cobblestone' in moved, moved[:160]))
    # Empty the chest: the flap settles (0.95 a tick: still after a few seconds).
    cmd(f'data merge block {chest[0]} {Y} {chest[2]} {{Items:[]}}')
    wait_ticks(200)
    c = quick('04_still_a')
    time.sleep(0.1)
    d = quick('05_still_b')
    still = _f3.changed(c, d, crop)
    out.append(('the flap swings while items pass and stands still after', moving > 30 and still < 10,
                f'{moving} px changed in 0.1 s working, {still} px when done'))
    out.append(('(shot) the flap mid-swing (look at it)', True, a))
    # The ponder scene: the belt funnel flaps as the items leave the belt (every 8 ticks from ~1.5 s).
    cmd('item replace entity @s inventory.0 with create:andesite_funnel 1')
    time.sleep(0.5)
    opened, detail = _f3.open_scene('create:andesite_funnel')
    out.append(('holding W over a funnel opens its scene', opened, detail))
    if opened:
        start = time.time()
        while time.time() - start < 4.5:
            quick(f'10_ponder_{int((time.time() - start) * 100):03d}')
            time.sleep(0.02 if time.time() - start > 1.5 else 0.2)
        _f3.close_scene()
    cmd('gamemode creative')
    return out


def f4_crafters():
    x, z = 3520, 3000
    arena(x, z)
    out = []
    cmd('kill @e[type=!player,distance=..40]')
    cmd('gamemode survival')
    square = [(x + 4, Y + 1, z + 4), (x + 5, Y + 1, z + 4), (x + 4, Y + 2, z + 4), (x + 5, Y + 2, z + 4)]
    lone = (x + 6, Y + 1, z + 4)
    for p in square + [lone]:
        cmd(f'setblock {p[0]} {p[1]} {p[2]} create:mechanical_crafter[facing=north,pointing=down]')
    wait_ticks(10)

    def view(name):
        cmd(f'tp @s {x + 2.5} {Y + 1} {z + 1.5}')
        time.sleep(0.4)
        ctl('look-at', x + 5.2, Y + 2, z + 4.5)
        wait_ticks(10)
        return shot(name)

    out.append(('(shot) apart before the wrench', True, view('20_crafters_apart')))
    before = [tiles(*p) for p in square]
    out.append(('crafters next to each other but not joined show no joined faces', all(not any(t) for t in before), str(before)))
    a, b, c, d = square
    _k2.wrench_edge(a, 'east')
    _k2.wrench_edge(a, 'up')
    _k2.wrench_edge(b, 'up')
    wait_ticks(10)
    after = [tiles(*p) for p in square]
    out.append(('a wrench on their edges joins all four (one controller)', 'ConnectedInput' in nbt(*d), nbt(*d)[:200]))
    out.append(('the four show joined faces (HorizonCT)', all(any(t) for t in after), str(after)))
    out.append(('the fifth beside them, not joined, stays apart', not any(tiles(*lone)), str(tiles(*lone))))
    out.append(('(shot) joined (look at it)', True, view('21_crafters_joined')))
    reload_world()
    wait_ticks(10)
    again = [tiles(*p) for p in square]
    out.append(('after a reload they still show joined', again == after, str(again)))
    view('22_crafters_reloaded')
    # Split one off again: its faces part.
    _k2.wrench_edge(b, 'up')
    wait_ticks(10)
    out.append(('(shot) one split off again', True, view('23_crafters_split')))
    # The connect scene: the crafters' faces join as the wrench connects them.
    cmd('item replace entity @s inventory.0 with create:mechanical_crafter 1')
    time.sleep(0.5)
    opened, detail = _f3.open_scene('create:mechanical_crafter')
    out.append(('holding W over a crafter opens its scenes', opened, detail))
    if opened:
        ctl('key', 'd', 'tap')
        time.sleep(1.5)
        for f in (0.3, 0.6, 0.95):
            _f3.seek(f)
            time.sleep(3.0)
            quick(f'30_connect_at{int(f * 100)}')
        _f3.close_scene()
    cmd('gamemode creative')
    return out


CHECKS = {'f4_funnel': f4_funnel, 'f4_crafters': f4_crafters}
