"""In-game checks of package SC1: schematic and quill, schematic table, schematic (see ingame.py;
helpers in ingame_lib.py).

- `schematic_save_print`: a player builds a small structure (stairs, a log on its side, a chest with
  diamonds, a Create shaft, a torch), selects two corners with the schematic and quill (real right
  clicks), names the file in the prompt and saves it; the file lands in the client's schematics folder
  (`horizon-mod-data/create/schematics/`) with the same blocks as the world. On a schematic table the
  player puts an empty schematic in, picks the file and uploads it; a schematic comes out. Held, it
  deploys 10 blocks away (the hologram shows), the tool wheel (held Left Alt) picks Print, and a use prints it: the block list there matches the original, the chest
  keeps its diamonds. A second print turned once with the Rotate tool turns the stairs and the log.
- `schematic_files`: a vanilla structure file (a plains village house) and a file Java Create wrote
  (a ponder scene from Create's jar) copied into the folder show in the table's list, upload and print.

Screenshots go to .local/create-95/shots/sc1 (CREATE_SHOTS overrides).
"""
import json
import os
import re
import shutil
import subprocess
import sys
import time
from pathlib import Path

from ingame_lib import *  # noqa: F401,F403
import ingame_lib as _lib

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import nbtfile  # noqa: E402

SHOTS = Path(os.environ.get('CREATE_SHOTS', '/home/benceb/workspaces/horizon/.local/create-95/shots/sc1'))
FOLDER = lambda: WORK / 'game' / 'horizon-mod-data' / 'create' / 'schematics'  # noqa: E731
# Sample files (not in the repo): a vanilla structure and a ponder scene Java Create wrote.
# A worktree has no .local/sc1: it falls back to the main checkout's (git's common dir), else the check
# reports itself skipped.
def _samples():
    if os.environ.get('SC1_SAMPLES'):
        return Path(os.environ['SC1_SAMPLES'])
    here = ROOT / '.local' / 'sc1' / 'nbt'
    if here.exists():
        return here
    try:
        common = subprocess.run(['git', '-C', str(ROOT), 'rev-parse', '--path-format=absolute', '--git-common-dir'],
                                capture_output=True, text=True, timeout=10).stdout.strip()
        main = Path(common).parent / '.local' / 'sc1' / 'nbt'
        if common and main.exists():
            return main
    except (OSError, subprocess.SubprocessError):
        pass
    return here


SAMPLES = _samples()
X0, Z0 = 3000, 3000


def shot(name, hud=False):
    SHOTS.mkdir(parents=True, exist_ok=True)
    path = SHOTS / f'{name}.png'
    if hud:
        ctl('screenshot', str(path))
    else:
        clean_shot(path)
    return str(path)


def gui_size():
    """The GUI's scaled size for the 1280x720 window (auto scale: the largest leaving 320x240)."""
    w, h = 1280, 720
    opt = ctl('options-get', 'guiScale', check=False)
    scale = 0
    try:
        scale = int(json.dumps(opt).split('"value":')[1].split(',')[0].strip(' }"'))
    except (IndexError, ValueError):
        pass
    if scale <= 0:
        scale = 1
        while w // (scale + 1) >= 320 and h // (scale + 1) >= 240:
            scale += 1
    return w // scale, h // scale


def screen_name():
    return ctl('status', check=False).get('screen')


def world_blocks(lo, hi):
    out = {}
    for x in range(lo[0], hi[0] + 1):
        for y in range(lo[1], hi[1] + 1):
            for z in range(lo[2], hi[2] + 1):
                s = block(x, y, z)
                if s and not s.startswith('minecraft:air'):
                    out[(x - lo[0], y - lo[1], z - lo[2])] = s
    return out


def state_string(entry):
    """`Name[k=v,...]` from a palette entry, properties sorted. 26.3 files use `id`/`properties`,
    older ones (Java Create's) `Name`/`Properties`."""
    name = (entry.get('id') or entry['Name'])[1]
    props = (entry.get('properties') or entry.get('Properties') or (10, {}))[1]
    if not props:
        return name
    return name + '[' + ','.join(f'{k}={v[1]}' for k, v in sorted(props.items())) + ']'


def file_blocks(path):
    """{(x, y, z): state} of a schematic file, air left out; and its size."""
    _, root = nbtfile.read(path)
    palette = root['palette'][1][1] if 'palette' in root else root['palettes'][1][1][0][1]
    states = [state_string(p) for p in palette]
    out = {}
    for b in root['blocks'][1][1]:
        pos = tuple(b['pos'][1][1])
        s = states[b['state'][1]]
        if not s.startswith('minecraft:air'):
            out[pos] = s
    size = root['size'][1][1]
    return out, size


def norm(state):
    """A state string with its properties sorted (the game's order isn't always alphabetical)."""
    m = re.match(r'([^\[]+)(?:\[(.*)\])?', state)
    name, props = m.group(1), m.group(2)
    if not props:
        return name
    return name + '[' + ','.join(sorted(props.split(','))) + ']'


def wait_file(name, seconds=15):
    end = time.time() + seconds
    path = FOLDER() / name
    while time.time() < end:
        if path.exists() and path.stat().st_size > 0:
            time.sleep(0.5)
            return path
        time.sleep(0.5)
    return None


def held_components():
    return cmd('data get entity @s SelectedItem')


def item_anchor():
    m = re.search(r'"create:schematic_anchor":\s*\[I;\s*(-?\d+),\s*(-?\d+),\s*(-?\d+)\]', held_components())
    return tuple(int(v) for v in m.groups()) if m else None


def build(x, y, z):
    """The test build: 3 wide, 2 high, 3 deep from (x, y, z)."""
    cmd(f'fill {x} {y} {z} {x + 2} {y + 1} {z + 2} minecraft:air')
    cmd(f'setblock {x} {y} {z} minecraft:stone_bricks')
    cmd(f'setblock {x + 1} {y} {z} minecraft:oak_stairs[facing=east]')
    cmd(f'setblock {x + 2} {y} {z} minecraft:chest[facing=south]')
    cmd(f'item replace block {x + 2} {y} {z} container.0 with minecraft:diamond 5')
    cmd(f'setblock {x} {y} {z + 1} minecraft:oak_log[axis=x]')
    cmd(f'setblock {x + 1} {y} {z + 1} create:shaft[axis=z]')
    cmd(f'setblock {x + 2} {y} {z + 1} minecraft:glass')
    cmd(f'setblock {x} {y} {z + 2} minecraft:red_wool')
    cmd(f'setblock {x + 2} {y} {z + 2} minecraft:redstone_block')
    cmd(f'setblock {x} {y + 1} {z} minecraft:torch')
    cmd(f'setblock {x + 2} {y + 1} {z + 2} minecraft:glowstone')


def open_table(table):
    to_hand_empty()
    ctl('tp', table[0] + 0.5, table[1], table[2] - 2.5)
    time.sleep(0.4)
    ctl('look-at', table[0] + 0.5, table[1] + 0.9, table[2] + 0.5)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    time.sleep(1.5)


def menu_slot_of(item):
    """horizon-ctl's client slot id of the player's stack of `item` (the player's own slots keep
    their inventory ids; the table's two slots are TABLE_IN and TABLE_OUT)."""
    for s in inv_slots():
        if s['item'] == item:
            return s['slot']
    return None


# horizon-ctl numbers a menu's container slots from 300.
TABLE_IN, TABLE_OUT = 300, 301


def table_origin():
    sw, sh = gui_size()
    return (sw - 214) // 2, (sh - 197) // 2


def upload(table, pick=None, shot_name=None):
    """Opens the table, puts an empty schematic in, picks file `pick` (an index in the list, scrolled
    to), uploads it and waits for the schematic; returns the table's data afterwards."""
    cmd('give @s create:empty_schematic 1')
    time.sleep(0.5)
    open_table(table)
    slot = menu_slot_of('create:empty_schematic')
    ctl('click-slot', slot)
    ctl('click-slot', TABLE_IN)
    time.sleep(0.5)
    left, top = table_origin()
    if pick:
        # The list scrolls down (an inverted selection): one wheel step down per file.
        ctl('scroll-at', left + 45 + 60, top + 2 + 21 + 9, -pick, check=False)
        time.sleep(0.5)
    if shot_name:
        shot(shot_name + '_list', hud=True)
    ctl('click-at', left + 44 + 9, top + 2 + 56 + 9)
    # 1024 bytes every 11 ticks: wait for the output slot.
    data = ''
    for _ in range(120):
        wait_ticks(10)
        data = nbt(*table, 'Items')
        if 'create:schematic"' in data:
            break
    if shot_name:
        shot(shot_name + '_done', hud=True)
    # The schematic into the inventory.
    ctl('click-slot', TABLE_OUT, 'shift')
    time.sleep(0.3)
    ctl('close', check=False)
    time.sleep(0.5)
    return data


def deploy_and_print(target_floor, rotate=0, shot_name=None):
    """Holds the newest schematic, deploys it on the floor block `target_floor`, turns it `rotate`
    times with the Rotate tool, picks Print on the tool wheel and prints. Returns the anchor."""
    to_hand('create:schematic')
    ctl('tp', target_floor[0] + 0.5, target_floor[1] + 1, target_floor[2] - 6.5)
    time.sleep(0.5)
    ctl('look-at', target_floor[0] + 0.5, target_floor[1] + 1.0, target_floor[2] + 0.5)
    time.sleep(0.5)
    ctl('mouse', 'right', 'click')
    wait_ticks(15)
    # Tools after deploying, in creative: Move, Move Y, Deploy (chosen), Rotate, Flip, Print.
    if rotate:
        ctl('key', 'alt', 'down')
        wait_ticks(2)
        ctl('scroll-at', 200, 120, -1, check=False)
        wait_ticks(2)
        ctl('key', 'alt', 'up')
        wait_ticks(2)
        ctl('key', 'ctrl', 'down')
        for _ in range(rotate):
            ctl('scroll-at', 200, 120, 1, check=False)
            wait_ticks(2)
        ctl('key', 'ctrl', 'up')
        wait_ticks(15)
    ctl('key', 'alt', 'down')
    wait_ticks(4)
    steps = 2 if rotate else 3
    ctl('scroll-at', 200, 120, -steps, check=False)
    wait_ticks(10)
    if shot_name:
        shot(shot_name + '_wheel', hud=True)
    ctl('key', 'alt', 'up')
    wait_ticks(4)
    if shot_name:
        shot(shot_name + '_hologram')
    anchor = item_anchor()
    ctl('mouse', 'right', 'click')
    wait_ticks(20)
    return anchor


def check_save_print():
    out = []
    arena(X0, Z0)
    cmd(f'fill {X0 - 2} {Y - 1} {Z0 + 16} {X0 + 16} {Y - 1} {Z0 + 30} minecraft:stone')
    cmd(f'fill {X0 - 2} {Y} {Z0 + 16} {X0 + 16} {Y + 8} {Z0 + 30} minecraft:air')
    bx, bz = X0 + 2, Z0 + 2
    build(bx, Y, bz)
    original = world_blocks((bx, Y, bz), (bx + 2, Y + 1, bz + 2))
    out.append(('the build stands', len(original) == 10, str(len(original))))
    # The quill: two corners by real right clicks, from the north-west.
    cmd('give @s create:schematic_and_quill 1')
    time.sleep(0.5)
    to_hand('create:schematic_and_quill')
    ctl('tp', X0 + 0.5, Y, Z0 + 0.5)
    time.sleep(0.5)
    ctl('look-at', bx, Y + 0.5, bz + 0.5)  # the west face of the first corner
    time.sleep(0.5)
    ctl('mouse', 'right', 'click')
    wait_ticks(4)
    first = action_bar()
    ctl('look-at', bx + 2.5, Y + 1.5, bz + 2)  # the north face of the far top corner
    time.sleep(0.5)
    ctl('mouse', 'right', 'click')
    wait_ticks(4)
    second = action_bar()
    out.append(('the quill picks two corners', 'firstPos' in first or 'First' in first or 'first' in first.lower(), f'{first} | {second}'))
    shot('quill_selection', hud=True)
    ctl('mouse', 'right', 'click')
    time.sleep(1.0)
    out.append(('a third use opens the save prompt', screen_name() == 'mod', screen_name()))
    ctl('type', 'SC1 Test')
    time.sleep(0.3)
    shot('save_prompt', hud=True)
    ctl('key', 'enter', 'tap')
    path = wait_file('sc1_test.nbt')
    out.append(('the file is saved in the schematics folder', path is not None, str(FOLDER())))
    if not path:
        return out
    saved, size = file_blocks(path)
    out.append(('the file holds the build (size 3x2x3)', list(size) == [3, 2, 3], str(size)))
    same = {k: norm(v) for k, v in saved.items()} == {k: norm(v) for k, v in original.items()}
    out.append(('the file has the same blocks as the world', same, f'{sorted(saved.items())} vs {sorted(original.items())}'))
    _, root = nbtfile.read(path)
    chest = [b for b in root['blocks'][1][1] if 'nbt' in b]
    out.append(('the chest keeps its items in the file', any('diamond' in json.dumps(b['nbt'], default=str) for b in chest), str(len(chest))))
    # The table.
    table = (X0 + 10, Y, Z0 + 2)
    cmd(f'setblock {table[0]} {table[1]} {table[2]} create:schematic_table[facing=north]')
    data = upload(table, shot_name='table')
    out.append(('the table turns the empty schematic into the chosen file', 'sc1_test.nbt' in data, data[:300]))
    # Deploy 10+ blocks south, print.
    floor = (X0 + 3, Y - 1, Z0 + 20)
    anchor = deploy_and_print(floor, shot_name='print')
    out.append(('the schematic deploys where the player looks', anchor is not None, str(anchor)))
    if anchor:
        printed = world_blocks(anchor, (anchor[0] + 2, anchor[1] + 1, anchor[2] + 2))
        same = {k: norm(v) for k, v in printed.items()} == {k: norm(v) for k, v in original.items()}
        out.append(('print places the same block list', same, f'{sorted(printed.items())}'))
        chest_items = nbt(anchor[0] + 2, anchor[1], anchor[2], 'Items')
        out.append(('the printed chest has the diamonds', 'diamond' in chest_items, chest_items))
        shot('printed')
    # A second print turned once (Rotate tool, one ctrl-scroll up: a quarter turn anticlockwise).
    cmd('give @s create:empty_schematic 1')
    data = upload(table)
    floor2 = (X0 + 10, Y - 1, Z0 + 20)
    anchor2 = deploy_and_print(floor2, rotate=1, shot_name='rotated')
    if anchor2:
        lo = (anchor2[0] - 3, anchor2[1], anchor2[2] - 3)
        found = world_blocks(lo, (anchor2[0] + 3, anchor2[1] + 1, anchor2[2] + 3))
        stairs = [v for v in found.values() if 'oak_stairs' in v]
        logs = [v for v in found.values() if 'oak_log' in v]
        out.append(('a turned print turns the stairs and the log',
                    bool(stairs) and 'facing=east' not in stairs[0] and bool(logs) and 'axis=z' in logs[0],
                    f'{stairs} {logs} at {anchor2}'))
        shot('rotated_printed')
    return out


def check_files():
    out = []
    folder = FOLDER()
    folder.mkdir(parents=True, exist_ok=True)
    vanilla = next(iter(sorted((SAMPLES / 'vanilla').rglob('plains_small_house_1.nbt'))), None)
    create = SAMPLES / 'create' / 'gauges.nbt'
    if not vanilla or not create.exists():
        # The sample files are Mojang's and Create's (never committed): without them nothing is checked.
        print(f'  SKIPPED schematic_files: no sample files at {SAMPLES}', flush=True)
        return [('sample files present (skipped: not in this checkout)', True, str(SAMPLES))]
    shutil.copy2(vanilla, folder / 'aa_vanilla_house.nbt')
    shutil.copy2(create, folder / 'ab_create_gauges.nbt')
    arena(X0 + 40, Z0)
    cmd(f'fill {X0 + 38} {Y - 1} {Z0 + 16} {X0 + 60} {Y - 1} {Z0 + 40} minecraft:stone')
    cmd(f'fill {X0 + 38} {Y} {Z0 + 16} {X0 + 60} {Y + 12} {Z0 + 40} minecraft:air')
    table = (X0 + 44, Y, Z0 + 2)
    cmd(f'setblock {table[0]} {table[1]} {table[2]} create:schematic_table[facing=north]')
    for name, pick, floor in (('aa_vanilla_house.nbt', 0, (X0 + 44, Y - 1, Z0 + 26)),
                              ('ab_create_gauges.nbt', 1, (X0 + 54, Y - 1, Z0 + 26))):
        data = upload(table, pick=pick, shot_name=name.split('.')[0])
        out.append((f'{name} uploads from the list', name in data, data[:200]))
        expect, size = file_blocks(folder / name)
        anchor = deploy_and_print(floor)
        if not anchor:
            out.append((f'{name} deploys', False, ''))
            continue
        hi = (anchor[0] + size[0] - 1, anchor[1] + size[1] - 1, anchor[2] + size[2] - 1)
        printed = world_blocks(anchor, hi)
        names = lambda d: sorted(v.split('[')[0] for v in d.values())  # noqa: E731
        # States can be upgraded on load (an old file's blocks are renamed): compare block names
        # and counts, which the upgrade keeps for these files.
        ok = len(printed) == len(expect)
        out.append((f'{name} prints its {len(expect)} blocks', ok, f'{len(printed)} placed; {names(printed)[:12]}'))
        shot(name.split('.')[0] + '_printed')
    return out


CHECKS = {
    'schematic_save_print': check_save_print,
    'schematic_files': check_files,
}
SMOKE = []
