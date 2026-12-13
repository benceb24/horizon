"""In-game checks of package SC2: the schematicannon (see ingame.py; helpers in ingame_lib.py and sc1.py).

A small schematic file (stone bricks, stairs, a log on its side, glass, a Create shaft, wool, a door,
a torch) is copied into the client's schematics folder, uploaded at a schematic table and deployed
(the SC1 flow, in creative). Then, in survival:

- `cannon_prints`: the player places a cannon from the hotbar with chests of the blocks beside it,
  opens it with an empty hand, puts the schematic, a book and one gunpowder in, takes the checklist
  book out and presses play. The cannon shoots each block over (a screenshot mid-flight), finishes
  ("finished", the empty schematic in the output), the block list there equals the file's, the chests
  lost exactly what it placed, one gunpowder became 400 shots less the placed ones.
- `cannon_missing_skip_reload`: two cannons side by side, neither chest holding glass. The first waits
  on the glass (paused, "missingBlock", the missing item in its screen); the world is saved and opened
  again mid-print; play resumes it; glass put in the chest lets it finish with the full list. The
  second, with "skip missing" set in its screen, finishes without the glass.
- `cannon_broken_running`: a cannon mined while it prints drops its schematic and gunpowder, and the
  blocks it had not shot yet stay unbuilt.

Screenshots go to .local/create-95/shots/sc2 (CREATE_SHOTS overrides).
"""
import os
import re
import shutil
import time
from pathlib import Path

from ingame_lib import *  # noqa: F401,F403
from ingame_checks import sc1 as _sc1

import nbtfile

SHOTS = Path(os.environ.get('CREATE_SHOTS', '/home/benceb/workspaces/horizon/.local/create-95/shots/sc2'))
X0, Z0 = 3200, 3000
CANNON = 'create:schematicannon'
# horizon-ctl numbers a menu's container slots from 300: schematic, empty schematic out, book in,
# checklist out, gunpowder.
SLOT_SCHEMATIC, SLOT_EMPTY, SLOT_BOOK, SLOT_LIST, SLOT_GUNPOWDER = 300, 301, 302, 303, 304

# The schematic: (x, y, z) -> (name, properties).
STAIRS = ('minecraft:oak_stairs', {'facing': 'east', 'half': 'bottom', 'shape': 'straight', 'waterlogged': 'false'})
DOOR = {'facing': 'north', 'hinge': 'left', 'open': 'false', 'powered': 'false'}
BUILD = {
    (0, 0, 0): ('minecraft:stone_bricks', {}),
    (1, 0, 0): STAIRS,
    (2, 0, 0): ('minecraft:oak_log', {'axis': 'x'}),
    (0, 0, 1): ('minecraft:glass', {}),
    (1, 0, 1): ('create:shaft', {'axis': 'x', 'waterlogged': 'false'}),
    (2, 0, 1): ('minecraft:red_wool', {}),
    (0, 0, 2): ('minecraft:oak_door', dict(DOOR, half='lower')),
    (2, 0, 2): ('minecraft:stone_bricks', {}),
    (0, 1, 0): ('minecraft:torch', {}),
    (0, 1, 2): ('minecraft:oak_door', dict(DOOR, half='upper')),
}
MATERIALS = {'minecraft:stone_bricks': 2, 'minecraft:oak_stairs': 1, 'minecraft:oak_log': 1, 'minecraft:glass': 1,
             'create:shaft': 1, 'minecraft:red_wool': 1, 'minecraft:oak_door': 1, 'minecraft:torch': 1}
SHOTS_NEEDED = sum(MATERIALS.values())
FILE = 'sc2_cannon.nbt'


def shot(name, hud=False):
    SHOTS.mkdir(parents=True, exist_ok=True)
    path = SHOTS / f'{name}.png'
    if hud:
        ctl('screenshot', str(path))
    else:
        clean_shot(path)
    return str(path)


def state_text(name, props):
    if not props:
        return name
    return name + '[' + ','.join(f'{k}={v}' for k, v in sorted(props.items())) + ']'


def expected(anchor, without=()):
    out = {}
    for rel, (name, props) in BUILD.items():
        if name in without:
            continue
        out[rel] = state_text(name, props)
    return out


def write_file():
    """The schematic, as a structure file in the client's schematics folder."""
    palette, index = [], {}
    blocks = []
    for rel, (name, props) in sorted(BUILD.items()):
        key = state_text(name, props)
        if key not in index:
            index[key] = len(palette)
            entry = {'Name': (8, name)}
            if props:
                entry['Properties'] = (10, {k: (8, v) for k, v in props.items()})
            palette.append(entry)
        blocks.append({'pos': (9, (3, list(rel))), 'state': (3, index[key])})
    root = {
        'DataVersion': (3, 3955),
        'size': (9, (3, [3, 2, 3])),
        'palette': (9, (10, palette)),
        'blocks': (9, (10, blocks)),
        'entities': (9, (10, [])),
    }
    folder = _sc1.FOLDER()
    folder.mkdir(parents=True, exist_ok=True)
    nbtfile.write(folder / FILE, '', root)


def prepare_schematic(floor, x0=X0):
    """A schematic of the file, uploaded at a table and deployed on `floor` (creative). Returns the
    anchor."""
    cmd('gamemode creative')
    # Earlier checks (sc1) leave written schematics in the inventory; `to_hand` would pick theirs.
    cmd('clear @s create:schematic')
    table = (x0 + 14, Y, Z0 - 1)
    if not block(*table).startswith('create:schematic_table'):
        cmd(f'setblock {table[0]} {table[1]} {table[2]} create:schematic_table[facing=north]')
    files = sorted(p.name for p in _sc1.FOLDER().glob('*.nbt'))
    ctl('close', check=False)
    time.sleep(0.5)
    _sc1.upload(table, pick=files.index(FILE))
    to_hand('create:schematic')
    ctl('tp', floor[0] + 0.5, floor[1] + 1, floor[2] - 5.5)
    time.sleep(0.5)
    ctl('look-at', floor[0] + 0.5, floor[1] + 1.0, floor[2] + 0.5)
    time.sleep(0.5)
    ctl('mouse', 'right', 'click')
    wait_ticks(15)
    return _sc1.item_anchor()


def fill_chest(pos, items, kind='minecraft:chest'):
    cmd(f'setblock {pos[0]} {pos[1]} {pos[2]} {kind}')
    for i, (item, n) in enumerate(items.items()):
        cmd(f'item replace block {pos[0]} {pos[1]} {pos[2]} container.{i} with {item} {n}')


def place_cannon(pos):
    """The player places a cannon on the floor at `pos` from the hotbar, facing north."""
    cmd(f'give @s {CANNON} 1')
    time.sleep(0.5)
    to_hand(CANNON)
    ctl('tp', pos[0] + 0.5, pos[1], pos[2] + 2.5)
    time.sleep(0.4)
    ctl('look-at', pos[0] + 0.5, pos[1], pos[2] + 0.5)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(4)
    return block(*pos).startswith(CANNON)


def open_cannon(pos):
    to_hand_empty()
    ctl('tp', pos[0] + 0.5, pos[1], pos[2] + 2.5)
    time.sleep(0.4)
    ctl('look-at', pos[0] + 0.5, pos[1] + 0.6, pos[2] + 0.5)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    time.sleep(1.0)
    return ctl('status', check=False).get('screen')


def origin():
    sw, sh = _sc1.gui_size()
    return (sw - 235) // 2, (sh - 251) // 2


def press(rel):
    left, top = origin()
    ctl('click-at', left + rel[0] + 9, top + rel[1] + 9)
    time.sleep(0.4)


PLAY, PAUSE, STOP, SETTINGS, SKIP_MISSING = (75, 85), (93, 85), (111, 85), (8, 111), (111, 111)


def put(item, slot, right=False):
    s = _sc1.menu_slot_of(item)
    if s is None:
        return False
    if right:
        ctl('click-slot', s)
        ctl('click-slot', slot, 'right')
        ctl('click-slot', s)
    else:
        ctl('click-slot', s)
        ctl('click-slot', slot)
    time.sleep(0.3)
    return True


def status(pos):
    m = re.search(r'Status: "([^"]*)"', nbt(*pos))
    return m.group(1) if m else ''


def nbt_int(pos, key):
    m = re.search(key + r': (-?\d+)', nbt(*pos))
    return int(m.group(1)) if m else None


def wait_status(pos, want, ticks=600):
    got = ''
    for _ in range(ticks // 10):
        got = status(pos)
        if got in want:
            return got
        wait_ticks(10)
    return got


def wait_landed(pos, ticks=200):
    """Waits until nothing is in flight: "finished" comes with the last shot, before it lands."""
    for _ in range(ticks // 10):
        if 'TicksLeft' not in nbt(*pos, 'FlyingBlocks'):
            return True
        wait_ticks(10)
    return False


def world(anchor):
    return {k: _sc1.norm(v) for k, v in _sc1.world_blocks(anchor, (anchor[0] + 2, anchor[1] + 1, anchor[2] + 2)).items()}


def chest_counts(pos):
    data = nbt(*pos, 'Items')
    out = {}
    for m in re.finditer(r'count: (\d+), id: "([^"]+)"|id: "([^"]+)", count: (\d+)', data):
        item, n = (m.group(2), int(m.group(1))) if m.group(2) else (m.group(3), int(m.group(4)))
        out[item] = out.get(item, 0) + n
    return out


def setup_area(x0, z0):
    arena(x0, z0)
    cmd(f'forceload add {x0 - 2} {z0 - 30} {x0 + 16} {z0 + 2}')
    cmd(f'fill {x0 - 2} {Y - 1} {z0 - 30} {x0 + 16} {Y - 1} {z0 - 2} minecraft:stone')
    cmd(f'fill {x0 - 2} {Y} {z0 - 30} {x0 + 16} {Y + 8} {z0 - 2} minecraft:air')


def check_prints():
    out = []
    write_file()
    setup_area(X0, Z0)
    floor = (X0 + 3, Y - 1, Z0 - 14)
    anchor = prepare_schematic(floor)
    out.append(('the schematic deploys', anchor is not None, str(anchor)))
    if not anchor:
        return out
    cannon = (X0 + 4, Y, Z0 + 6)
    cmd('gamemode survival')
    cmd('give @s minecraft:gunpowder 1')
    cmd('give @s minecraft:book 1')
    out.append(('the player places the cannon in survival', place_cannon(cannon), block(*cannon)))
    out.append(('the cannon item is used up', count_of(CANNON) == 0, str(count_of(CANNON))))
    half = dict(list(MATERIALS.items())[:4])
    rest = dict(list(MATERIALS.items())[4:])
    east, west = (cannon[0] + 1, Y, cannon[2]), (cannon[0] - 1, Y, cannon[2])
    fill_chest(east, half)
    fill_chest(west, rest, 'minecraft:barrel')
    screen = open_cannon(cannon)
    out.append(('an empty hand opens the cannon screen', screen not in (None, 'playing'), str(screen)))
    put('create:schematic', SLOT_SCHEMATIC)
    put('minecraft:book', SLOT_BOOK)
    put('minecraft:gunpowder', SLOT_GUNPOWDER)
    wait_ticks(30)
    shot('screen_ready', hud=True)
    out.append(('the cannon reads the schematic (ready)', status(cannon) == 'ready', status(cannon)))
    items = nbt(*cannon, 'Items')
    out.append(('the list printer writes the checklist book', 'written_book' in items, items[:300]))
    ctl('click-slot', SLOT_LIST, 'shift')
    time.sleep(0.3)
    pages = cmd('data get entity @s Inventory')
    out.append(('the checklist lists the blocks to gather (2 stone bricks)',
                'block.minecraft.stone_bricks' in pages and 'x2' in pages, pages[-300:]))
    press(PLAY)
    wait_ticks(14)
    shot('screen_running', hud=True)
    ctl('close', check=False)
    time.sleep(0.3)
    # Watch from the side: blocks in flight between the cannon and the build.
    ctl('tp', cannon[0] + 3.5, Y, cannon[2] + 4.5)
    ctl('look-at', anchor[0] + 1.5, Y + 2, (cannon[2] + anchor[2]) / 2)
    for i in range(4):
        wait_ticks(5)
        shot(f'flight_{i}')
    got = wait_status(cannon, ('finished',), 900)
    out.append(('the cannon finishes', got == 'finished', got))
    out.append(('the last block lands', wait_landed(cannon), ''))
    built = world(anchor)
    want = expected(anchor)
    out.append(('the block list equals the schematic', built == {k: _sc1.norm(v) for k, v in want.items()},
                f'{sorted(built.items())} vs {sorted(want.items())}'))
    left = [chest_counts(east), chest_counts(west)]
    out.append(('the chests gave exactly the blocks', all(not c for c in left), str(left)))
    fuel = nbt_int(cannon, 'RemainingFuel')
    out.append(('one gunpowder: 400 shots less the placed ones', fuel == 400 - SHOTS_NEEDED, str(fuel)))
    items = nbt(*cannon, 'Items')
    out.append(('the empty schematic comes out', 'create:empty_schematic' in items and 'create:schematic"' not in items, items[:300]))
    out.append(('the player has the checklist book', count_of('minecraft:written_book') == 1, ''))
    ctl('tp', anchor[0] + 1.5, Y + 2, anchor[2] - 4.5)
    ctl('look-at', anchor[0] + 1.5, Y, anchor[2] + 1.5)
    time.sleep(0.5)
    shot('built')
    cmd('gamemode creative')
    return out


def check_missing_skip_reload():
    out = []
    write_file()
    x0 = X0 + 30
    setup_area(x0, Z0)
    no_glass = {k: v for k, v in MATERIALS.items() if k != 'minecraft:glass'}
    floors = [(x0 + 1, Y - 1, Z0 - 14), (x0 + 7, Y - 1, Z0 - 14)]
    cannons = [(x0 + 2, Y, Z0 + 6), (x0 + 8, Y, Z0 + 6)]
    anchors = []
    for floor, cannon in zip(floors, cannons):
        anchor = prepare_schematic(floor, x0)
        anchors.append(anchor)
        cmd('gamemode survival')
        cmd('give @s minecraft:gunpowder 1')
        place_cannon(cannon)
        fill_chest((cannon[0] + 1, Y, cannon[2]), no_glass)
        open_cannon(cannon)
        put('create:schematic', SLOT_SCHEMATIC)
        put('minecraft:gunpowder', SLOT_GUNPOWDER)
        wait_ticks(30)
        if cannon == cannons[1]:
            press(SETTINGS)
            press(SKIP_MISSING)
            wait_ticks(4)
            shot('screen_skip_missing', hud=True)
        press(PLAY)
        ctl('close', check=False)
        time.sleep(0.3)
    out.append(('both deploy', all(anchors), str(anchors)))
    if not all(anchors):
        return out
    a, b = cannons
    got = wait_status(a, ('missingBlock',), 600)
    out.append(('the first waits on the missing glass', got == 'missingBlock', got))
    open_cannon(a)
    wait_ticks(4)
    shot('screen_missing', hud=True)
    ctl('close', check=False)
    got_b = wait_status(b, ('finished',), 900)
    wait_landed(b)
    out.append(('the second, skipping missing blocks, finishes', got_b == 'finished', got_b))
    out.append(('the second built all but the glass', world(anchors[1]) == {k: _sc1.norm(v) for k, v in expected(anchors[1], without=('minecraft:glass',)).items()},
                str(sorted(world(anchors[1]).items()))))
    ctl('tp', a[0] + 3.5, Y + 1, a[2] - 3.5)
    ctl('look-at', a[0] + 3.5, Y + 1, a[2] - 18)
    time.sleep(0.5)
    shot('side_by_side')
    # Save, quit and open again while the first waits.
    placed_before = nbt_int(a, 'AmountPlaced')
    reload_world()
    cmd('gamemode survival')
    wait_ticks(20)
    st = status(a)
    out.append(('after a reload the cannon keeps its schematic and waits', st in ('ready', 'missingBlock', 'paused'), f'{st}, placed {placed_before}'))
    open_cannon(a)
    wait_ticks(4)
    press(PLAY)
    ctl('close', check=False)
    wait_ticks(40)
    cmd(f'item replace block {a[0] + 1} {Y} {a[2]} container.20 with minecraft:glass 1')
    got = wait_status(a, ('finished',), 900)
    wait_landed(a)
    out.append(('glass in the chest lets it finish', got == 'finished', got))
    out.append(('the first built the full list', world(anchors[0]) == {k: _sc1.norm(v) for k, v in expected(anchors[0]).items()},
                str(sorted(world(anchors[0]).items()))))
    cmd('gamemode creative')
    return out


def check_broken_running():
    out = []
    write_file()
    x0 = X0 + 60
    setup_area(x0, Z0)
    floor = (x0 + 3, Y - 1, Z0 - 14)
    anchor = prepare_schematic(floor, x0)
    if not anchor:
        return [('the schematic deploys', False, '')]
    cannon = (x0 + 4, Y, Z0 + 6)
    cmd('gamemode survival')
    cmd('give @s minecraft:gunpowder 3')
    cmd('give @s minecraft:iron_pickaxe 1')
    place_cannon(cannon)
    fill_chest((cannon[0] + 1, Y, cannon[2]), MATERIALS)
    open_cannon(cannon)
    put('create:schematic', SLOT_SCHEMATIC)
    put('minecraft:gunpowder', SLOT_GUNPOWDER)
    wait_ticks(30)
    press(PLAY)
    ctl('close', check=False)
    wait_ticks(35)
    placed = nbt_int(cannon, 'AmountPlaced') or 0
    to_hand('minecraft:iron_pickaxe')
    ctl('tp', cannon[0] + 0.5, Y, cannon[2] - 1.5)
    time.sleep(0.3)
    mine(*cannon, seconds=4.0)
    out.append(('the running cannon breaks', not block(*cannon).startswith(CANNON), block(*cannon)))
    at_break = len(world(anchor))
    wait_ticks(10)
    ctl('tp', cannon[0] + 0.5, Y, cannon[2] + 0.5)
    wait_ticks(20)
    out.append(('it drops its schematic', count_of('create:schematic') == 1, str(count_of('create:schematic'))))
    out.append(('it drops itself and its gunpowder', count_of(CANNON) == 1 and count_of('minecraft:gunpowder') >= 2,
                f'{count_of(CANNON)} {count_of("minecraft:gunpowder")}'))
    wait_ticks(60)
    built = world(anchor)
    # Blocks in flight at the break are lost with the cannon, as in Create.
    out.append(('no more blocks arrive after the break', 0 < len(built) == at_break < len(BUILD), f'{len(built)} built, {at_break} at the break'))
    cmd('gamemode creative')
    return out


CHECKS = {
    'cannon_prints': check_prints,
    'cannon_missing_skip_reload': check_missing_skip_reload,
    'cannon_broken_running': check_broken_running,
}
SMOKE = []
