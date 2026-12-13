"""In-game checks of package E2 (engine batch C; see ingame.py, helpers in ingame_lib.py): the client
behaviour E2 changed in the engine, checked by a real player in single player (x 7000, z 6000).

- `e2_scaffold_outline`: F2-1. While a player holds a scaffolding's own item, `ScaffoldingBlock.getShape`
  is a full block: the crosshair on the open middle of a Create metal scaffolding picks the scaffolding
  (it used to pick the block behind it), and a click there climbs the column. With a pickaxe the
  middle stays open. Vanilla scaffolding behaves the same as before.

The ponder sprite fix (P3-5) shows in `ingame.py p3`'s belt and press shots.
Screenshots go to .local/create-95/shots/e2.
"""
import time
from pathlib import Path

from ingame_lib import *  # noqa: F401,F403

SHOTS = Path('/home/benceb/workspaces/horizon/.local/create-95/shots/e2')
X0, Z0 = 7000, 6000


def shot(name):
    SHOTS.mkdir(parents=True, exist_ok=True)
    path = SHOTS / f'{name}.png'
    clean_shot(path)
    return str(path)


def target_block():
    t = ctl('looking-at')
    if isinstance(t, dict):
        t = t.get('target', t)
        return f"{t.get('block', '')} {t.get('pos', '')}"
    return str(t)


def outline_case(item, block_id, x, z):
    """(open middle with a pickaxe, middle with the item held, column after a click there)."""
    cmd(f'setblock {x} {Y} {z - 1} minecraft:stone')
    cmd(f'setblock {x} {Y} {z} {block_id}')
    wait_ticks(5)
    cmd(f'tp @s {x + 0.5} {Y} {z + 2.5} 180 0')
    time.sleep(0.4)
    middle = (x + 0.5, Y + 0.45, z + 0.5)
    to_hand('minecraft:iron_pickaxe')
    ctl('look-at', *middle)
    time.sleep(0.5)
    open_pick = target_block()
    to_hand(item)
    ctl('look-at', *middle)
    time.sleep(0.5)
    held_pick = target_block()
    ctl('mouse', 'right', 'click')
    wait_ticks(10)
    column = [block(x, Y + dy, z) for dy in range(2)]
    return open_pick, held_pick, column


def e2_scaffold_outline():
    out = []
    arena(X0, Z0)
    cmd('gamemode survival')
    cmd('clear @s')
    cmd('give @s minecraft:iron_pickaxe 1')
    cmd('give @s create:andesite_scaffolding 4')
    cmd('give @s minecraft:scaffolding 4')
    time.sleep(0.5)
    for item, block_id, x in (('create:andesite_scaffolding', 'create:andesite_scaffolding', X0 + 3),
                              ('minecraft:scaffolding', 'minecraft:scaffolding', X0 + 8)):
        name = block_id.split(':')[1]
        open_pick, held_pick, column = outline_case(item, block_id, x, Z0 + 4)
        out.append((f'{name}: with a pickaxe the open middle picks the block behind',
                    'stone' in open_pick and name not in open_pick, open_pick))
        out.append((f'{name}: with its own item held the middle picks the scaffolding (full outline)',
                    name in held_pick, held_pick))
        out.append((f'{name}: a click on the middle climbs the column',
                    all(name in s for s in column), str(column)))
    cmd(f'tp @s {X0 + 5.5} {Y + 1} {Z0 + 9.5} 180 15')
    time.sleep(0.8)
    out.append(('both columns (screenshot)', True, shot('scaffold_columns')))
    cmd('gamemode creative')
    return out


CHECKS = {'e2_scaffold_outline': e2_scaffold_outline}
SMOKE = []
