"""In-game checks of package P2: connected textures and decoration blocks (see ingame.py; helpers in
ingame_lib.py).

A survival player places everything by clicks, far from the other packages' areas (x 6000, z 6000).

- `p2_walls`: walls of casings, framed glass, windows, tanks, vaults, chassis and girder poles,
  built by the player; screenshots of each (`walls_*.png`) to compare with Java Create's gallery
  shots (`gallery.py p2 --states`, see status/p2.md).
- `p2_doors`: two andesite doors side by side become a pair; a click opens both (the block model
  hides while the door slides: `door_sliding.png`), a second click closes both and the model comes
  back; a lever beside one door opens the pair (`isDoorPowered`); the world is saved and opened
  again with the pair open; a brass (sliding) door opens alone; a door mined while open drops.

Screenshots go to .local/create-95/shots/p2 (CREATE_SHOTS overrides).
"""
import os
import time
from pathlib import Path

from ingame_lib import *  # noqa: F401,F403

SHOTS = Path(os.environ.get('CREATE_SHOTS', '/home/benceb/workspaces/horizon/.local/create-95/shots/p2'))
X0, Z0 = 6000, 6000


def shot(name, hud=False):
    SHOTS.mkdir(parents=True, exist_ok=True)
    path = SHOTS / f'{name}.png'
    if hud:
        ctl('screenshot', str(path))
    else:
        clean_shot(path)
    return str(path)


def prop(state, key):
    inner = state.split('[', 1)[1].rstrip(']') if '[' in state else ''
    return dict(kv.split('=') for kv in inner.split(',') if '=' in kv).get(key)


def place_on_floor(item, x, z, stand, y=Y):
    """The player at `stand` (x, z, yaw) puts `item` on the floor block below (x, y, z) with a click
    on its top face."""
    sx, sz, yaw = stand
    cmd(f'tp @s {sx} {y} {sz} {yaw} 30')
    time.sleep(0.4)
    to_hand(item)
    ctl('look-at', x + 0.5, y - 0.01, z + 0.5)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    time.sleep(0.5)


def place_against(item, x, y, z, face, stand):
    """A click on face `face` of the block at x y z, standing at `stand` (x, y, z)."""
    cmd(f'tp @s {stand[0]} {stand[1]} {stand[2]}')
    time.sleep(0.4)
    to_hand(item)
    off = {'up': (0.5, 0.99, 0.5), 'down': (0.5, 0.01, 0.5), 'north': (0.5, 0.5, 0.01), 'south': (0.5, 0.5, 0.99),
           'west': (0.01, 0.5, 0.5), 'east': (0.99, 0.5, 0.5)}[face]
    ctl('look-at', x + off[0], y + off[1], z + off[2])
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    time.sleep(0.4)


def click_block(x, y, z, at=(0.5, 0.5, 0.5)):
    to_hand_empty()
    ctl('look-at', x + at[0], y + at[1], z + at[2])
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    time.sleep(0.4)


def p2_doors():
    out = []
    x, z = X0 + 4, Z0 + 4
    arena(X0, Z0)
    cmd('gamemode survival')
    cmd('clear @s')
    cmd('give @s create:andesite_door 3')
    cmd('give @s create:brass_door 1')
    cmd('give @s minecraft:lever 1')
    cmd('give @s minecraft:iron_pickaxe 1')
    # Two doors side by side, the player south of them looking north: the second takes the right hinge.
    for dx in (0, 1):
        place_on_floor('create:andesite_door', x + dx, z, (x + dx + 0.5, z + 3.5, 180))
    lo = [block(x + dx, Y, z) for dx in (0, 1)]
    up_ = [block(x + dx, Y + 1, z) for dx in (0, 1)]
    out.append(('two doors placed by the player, both halves, a left and a right hinge',
                all('andesite_door' in s for s in lo + up_) and [prop(s, 'hinge') for s in lo] == ['left', 'right']
                and prop(lo[0], 'visible') == 'true', f'{lo}'))
    out.append(('the doors came out of the hand', count_of('create:andesite_door') == 1,
                f'{count_of("create:andesite_door")} left'))
    cmd(f'tp @s {x + 1.0} {Y} {z + 3.5} 180 10')
    time.sleep(1)
    shot('door_closed')
    # A click on the left door opens both; slowed down to see the slide.
    cmd('tick rate 4')
    click_block(x, Y, z, (0.5, 0.5, 0.9))
    time.sleep(0.6)
    shot('door_sliding')
    time.sleep(2.5)
    cmd('tick rate 20')
    time.sleep(0.5)
    lo = [block(x + dx, Y, z) for dx in (0, 1)]
    out.append(('a click opens the pair, the block model hidden (visible=false)',
                all(prop(s, 'open') == 'true' and prop(s, 'visible') == 'false' for s in lo), f'{lo}'))
    shot('door_open')
    # The open door's outline is beside the doorway now (SlidingDoorShapes): click the door where it is.
    click_block(x, Y, z, (0.05, 0.5, 0.9))
    wait_ticks(20)
    lo = [block(x + dx, Y, z) for dx in (0, 1)]
    out.append(('a second click closes both, the model is back once the slide settles',
                all(prop(s, 'open') == 'false' and prop(s, 'visible') == 'true' for s in lo), f'{lo}'))
    # A lever on the floor beside the right door powers the pair.
    place_on_floor('minecraft:lever', x + 2, z, (x + 2.5, z + 2.5, 180))
    cmd(f'tp @s {x + 2.5} {Y} {z + 2.5} 180 40')
    time.sleep(0.4)
    flip_lever(x + 2, Y, z)
    wait_ticks(6)
    lo = [block(x + dx, Y, z) for dx in (0, 1)]
    out.append(('a lever beside the right door opens both (isDoorPowered)',
                all(prop(s, 'open') == 'true' for s in lo) and prop(lo[1], 'powered') == 'true', f'{lo}'))
    shot('door_lever_open')
    # Saved and opened again: still open, hidden.
    reload_world()
    lo = [block(x + dx, Y, z) for dx in (0, 1)]
    out.append(('after a reload the pair is still open', all(prop(s, 'open') == 'true' for s in lo), f'{lo}'))
    cmd('gamemode survival')
    cmd(f'tp @s {x + 2.5} {Y} {z + 2.5} 180 40')
    time.sleep(0.5)
    flip_lever(x + 2, Y, z)
    wait_ticks(20)
    lo = [block(x + dx, Y, z) for dx in (0, 1)]
    out.append(('the lever off closes both', all(prop(s, 'open') == 'false' and prop(s, 'visible') == 'true' for s in lo),
                f'{lo}'))
    # A brass door alone: no partner.
    bx = x + 5
    place_on_floor('create:brass_door', bx, z, (bx + 0.5, z + 3.5, 180))
    cmd(f'tp @s {bx + 0.5} {Y} {z + 2.5} 180 10')
    time.sleep(0.4)
    click_block(bx, Y, z, (0.5, 0.5, 0.9))
    wait_ticks(4)
    b = block(bx, Y, z)
    a = [block(x + dx, Y, z) for dx in (0, 1)]
    out.append(('a lone brass door opens alone', prop(b, 'open') == 'true' and all(prop(s, 'open') == 'false' for s in a),
                b))
    # Mined while open: the door drops.
    to_hand('minecraft:iron_pickaxe')
    cmd(f'tp @s {bx + 0.5} {Y} {z + 2.0} 180 10')
    time.sleep(0.3)
    before = count_of('create:brass_door')
    # The open sliding door stands beside the doorway (its hinge side).
    ctl('look-at', bx + 0.05, Y + 0.5, z + 0.9)
    time.sleep(0.2)
    ctl('mouse', 'left', 'down')
    end = time.time() + 6
    while time.time() < end and 'brass_door' in block(bx, Y, z):
        time.sleep(0.1)
    ctl('mouse', 'left', 'up')
    wait_ticks(20)
    out.append(('an open door mined with a pickaxe drops itself',
                'air' in block(bx, Y, z) and count_of('create:brass_door') == before + 1,
                f'{block(bx, Y, z)}, {count_of("create:brass_door")} in hand'))
    return out


CHECKS = {'p2_doors': p2_doors}
SMOKE = []
