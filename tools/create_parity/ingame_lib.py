"""Shared helpers of the in-game checks (`ingame.py`): horizon-ctl calls, starting the game, arenas,
the inventory, crafting by clicks. A check module (`ingame_checks/<package>.py`) starts with
`from ingame_lib import *` and defines `CHECKS = {name: function}`; each function returns a list of
(what, ok, detail).

Environment: CREATE_INGAME_WORK (game dir, default .local/create-ingame), CREATE_INGAME_DISPLAY
(Xvfb display, started when missing), CREATE_INGAME_SOCKET (horizon-ctl socket, keep it short),
CARGO_TARGET_DIR (binaries in <it>/fast: tools/create_parity/use_build.sh).
"""
import json
import os
import re
import shutil
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
WORK = Path(os.environ.get('CREATE_INGAME_WORK', ROOT / '.local' / 'create-ingame'))
TARGET = Path(os.environ.get('CARGO_TARGET_DIR', ROOT / 'target')) / 'fast'
DISPLAY = os.environ.get('CREATE_INGAME_DISPLAY', ':96')
SOCKET = Path(os.environ.get('CREATE_INGAME_SOCKET', f'/tmp/create-ingame-{os.getuid()}.sock'))
DEFAULT_RESOURCES = Path('/srv/homeserver/minecraft/horizon/resources')
# A platform away from spawn, over the generated terrain.
Y = 120


def ctl(*args, check=True):
    out = subprocess.run([str(TARGET / 'horizon-ctl'), '--socket', str(SOCKET), *map(str, args)],
                         capture_output=True, text=True, timeout=300)
    text = out.stdout.strip()
    try:
        value = json.loads(text.splitlines()[-1]) if text else {}
    except json.JSONDecodeError:
        value = {'raw': text}
    if check and isinstance(value, dict) and 'error' in value:
        raise RuntimeError(f'{args}: {value["error"]}')
    return value


def cmd(line):
    return ' '.join(ctl('command', line).get('chat', []))


def nbt(x, y, z, path=''):
    return cmd(f'data get block {x} {y} {z} {path}'.strip())


def block(x, y, z):
    return ctl('block', x, y, z).get('state', '')


def hold(item, count=64):
    cmd(f'item replace entity @s hotbar.0 with {item} {count}')
    ctl('select', 1)
    time.sleep(0.5)  # the server's slot change reaches the client


def wait_ticks(n):
    ctl('wait', n)


def up(resources, world):
    shutil.rmtree(WORK, ignore_errors=True)
    game = WORK / 'game'
    (game / 'horizon-mods').mkdir(parents=True)
    shutil.copy2(ROOT / 'fork-mods/create/target/horizon-mod/create.hmod', game / 'horizon-mods/create.hmod')
    (game / 'horizon-mods.txt').write_text('mod.create:true\n')
    (game / 'options.txt').write_text('renderDistance:4\nsimulationDistance:4\n')
    env = dict(os.environ, DISPLAY=DISPLAY, HORIZON_NO_AUDIO='1', HORIZON_LAUNCHER_NO_SELF_UPDATE='1')
    for key in ('HORIZON_HOME', 'HORIZON_LAUNCHER_HOME', 'XDG_DATA_HOME', 'XDG_CONFIG_HOME'):
        (WORK / 'home' / key).mkdir(parents=True)
        env[key] = str(WORK / 'home' / key)
    xvfb = None
    if not Path(f'/tmp/.X11-unix/X{DISPLAY[1:]}').exists():
        xvfb = subprocess.Popen(['Xvfb', DISPLAY, '-screen', '0', '1280x720x24', '-nolisten', 'tcp'],
                                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
        time.sleep(1)
    subprocess.run([str(TARGET / 'horizon-ctl'), '--socket', str(SOCKET), 'launch', '--world', world, '--creative',
                    '--offscreen', '--wait', '--game', str(TARGET / 'horizon-client'), '--resources', str(resources),
                    '--game-dir', str(game)], env=env, cwd=game, check=True, stdout=subprocess.DEVNULL, timeout=600)
    cmd('gamerule advance_time false')
    cmd('gamerule spawn_mobs false')
    cmd('time set noon')
    return xvfb


def tp_settled(x, y, z, timeout=3.0):
    """`/tp`s the player to (x, y, z), then waits until the client has the player there. A look-at
    sent before the client applies the teleport aims from the old spot; a fixed sleep wasn't always
    enough on a loaded machine. The height is loose: a player put in the air starts to fall at
    once. Returns the client's position."""
    cmd(f'tp @s {x} {y} {z}')
    end = time.time() + timeout
    p = None
    while time.time() < end:
        p = (ctl('status', check=False).get('player') or {}).get('position')
        if isinstance(p, dict):
            p = (p.get('x'), p.get('y'), p.get('z'))
        if p and None not in p and abs(p[0] - x) < 0.05 and abs(p[2] - z) < 0.05 and abs(p[1] - y) < 3:
            break
        time.sleep(0.05)
    time.sleep(0.15)
    return p


def arena(x0, z0):
    """A clear stone floor at Y-1 from (x0, z0), 16 by 16, the player standing south of it."""
    cmd(f'forceload add {x0 - 2} {z0 - 2} {x0 + 16} {z0 + 16}')
    cmd(f'fill {x0 - 2} {Y - 1} {z0 - 2} {x0 + 16} {Y - 1} {z0 + 16} minecraft:stone')
    cmd(f'fill {x0 - 2} {Y} {z0 - 2} {x0 + 16} {Y + 8} {z0 + 16} minecraft:air')
    ctl('tp', x0 + 0.5, Y, z0 + 0.5)
    time.sleep(1)


def inventory_count(item):
    inv = ctl('inventory')
    return json.dumps(inv).count(item), inv


def count_of(item):
    """How many of `item` the player has, from `clear @s <item> 0` (it counts without clearing)."""
    out = cmd(f'clear @s {item} 0')
    digits = [int(w) for w in out.replace('.', ' ').split() if w.isdigit()]
    return digits[0] if digits else 0


def clean_shot(path):
    """A screenshot without the HUD and chat (F1)."""
    ctl('key', 'f1', 'tap')
    time.sleep(0.5)
    ctl('screenshot', str(path))
    ctl('key', 'f1', 'tap')


def click_side(x, y, z):
    """An empty-hand click on the north face of the block at x y z, off its value box, from two blocks
    north (the way a player clicks a bearing's side)."""
    to_hand_empty()
    cmd(f'tp @s {x + 0.5} {y} {z - 1.5} 0 0')
    time.sleep(0.5)
    ctl('look-at', x + 0.12, y + 0.12, z)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')


def mine(x, y, z, seconds=2.0):
    """Holds attack on the north face of the block at x y z until it breaks (at most `seconds`), and
    lets go then, before the block behind it goes too."""
    cmd(f'tp @s {x + 0.5} {y} {z - 1.5} 0 0')
    time.sleep(0.5)
    ctl('look-at', x + 0.5, y + 0.3, z)
    time.sleep(0.3)
    ctl('mouse', 'left', 'down')
    end = time.time() + seconds
    while time.time() < end and 'air' not in block(x, y, z):
        time.sleep(0.05)
    ctl('mouse', 'left', 'up')


OLD_HMOD = [None]


def swap_mod(hmod):
    shutil.copy2(hmod, WORK / 'game' / 'horizon-mods' / 'create.hmod')


def relaunch():
    """Open the same world again in a new game (after `quit`)."""
    game = WORK / 'game'
    env = dict(os.environ, DISPLAY=DISPLAY, HORIZON_NO_AUDIO='1', HORIZON_LAUNCHER_NO_SELF_UPDATE='1')
    for key in ('HORIZON_HOME', 'HORIZON_LAUNCHER_HOME', 'XDG_DATA_HOME', 'XDG_CONFIG_HOME'):
        env[key] = str(WORK / 'home' / key)
    # The old game can still be saving under load when `quit` returns: a launch then failed and every
    # later check with it. Wait for it to go, and try a second time.
    game_gone()
    err = ''
    for _ in range(2):
        run = subprocess.run([str(TARGET / 'horizon-ctl'), '--socket', str(SOCKET), 'launch', '--world', 'ingame',
                              '--offscreen', '--wait', '--game', str(TARGET / 'horizon-client'), '--resources',
                              str(RESOURCES[0]), '--game-dir', str(game)], env=env, cwd=game,
                             stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, timeout=600)
        if run.returncode == 0:
            return
        err = run.stdout.strip()[-400:]
        game_gone()
        time.sleep(5)
    raise RuntimeError(f'the game did not start again: {err}')


def game_gone(timeout=90):
    """Wait until no game answers on the socket (True), at most `timeout` seconds."""
    end = time.time() + timeout
    while time.time() < end:
        if ctl('status', check=False).get('kind') == 'connection':
            return True
        time.sleep(1)
    return False


# --- data, inventory and crafting by clicks (the survival walk's helpers) --------------------------------

DATA = ROOT / 'fork-mods' / 'create' / 'data'
RESOURCES = [DEFAULT_RESOURCES]


def content():
    sys.path.insert(0, str(ROOT / 'fork-mods' / 'create' / 'tools'))
    import datacheck  # noqa: E402
    return datacheck.Content(DATA, RESOURCES[0])


def inv_slots():
    """Every inventory slot holding something: {slot, item, count}."""
    found = []

    def walk(v):
        if isinstance(v, dict):
            if 'slot' in v and v.get('item'):
                found.append(v)
            else:
                for x in v.values():
                    walk(x)
        elif isinstance(v, list):
            for x in v:
                walk(x)

    walk(ctl('inventory'))
    return [s for s in found if isinstance(s['slot'], int) and 0 <= s['slot'] <= 35]


def matches(ingredient, item, tags):
    """A 26.3 ingredient (`"id"`, `"#tag"`, a list of them) or Create's (`{"item"}`, `{"tag"}`)."""
    if isinstance(ingredient, list):
        return any(matches(i, item, tags) for i in ingredient)
    if isinstance(ingredient, dict):
        ingredient = ingredient.get('item') or '#' + ingredient.get('tag', '')
    if ingredient.startswith('#'):
        return item in (tags.tag_members('item', ingredient[1:]) or ())
    return item == ingredient


def craft(table, rel, times=1, tags=None):
    """Craft `rel` (a recipe under data/create/recipe, or minecraft:<name> from the game's) `times` times at the
    crafting table at `table`, by clicks: each ingredient picked up and right-clicked into its cells."""
    if rel.startswith('minecraft:'):
        r = json.loads((RESOURCES[0] / 'data/minecraft/recipe' / f'{rel[10:]}.json').read_text())
    else:
        r = json.loads((DATA / 'create' / 'recipe' / f'{rel}.json').read_text())
    if r['type'].endswith('crafting_shaped'):
        cells = {row * 3 + col: r['key'][c] for row, line in enumerate(r['pattern'])
                 for col, c in enumerate(line) if c != ' '}
    else:
        cells = dict(enumerate(r['ingredients']))
    result = r['result']['id']
    before = count_of(result)
    cmd(f'tp @s {table[0] + 0.5} {table[1]} {table[2] - 1.5}')
    time.sleep(0.3)
    ctl('interact', *table)
    ctl('wait-for', 'screen', 'inventory', '--timeout', 10, check=False)
    time.sleep(0.3)
    plan = {}
    for cell, ingredient in cells.items():
        have = [s for s in inv_slots() if matches(ingredient, s['item'], tags)]
        if not have:
            ctl('close')
            raise RuntimeError(f'{rel}: nothing in the inventory for {ingredient}')
        plan.setdefault(max(have, key=lambda s: s['count'])['slot'], []).append(cell)
    for slot, targets in plan.items():
        ctl('click-slot', slot)
        for cell in targets:
            for _ in range(times):
                ctl('click-slot', 100 + cell, 'right')
        ctl('click-slot', slot)
    time.sleep(0.3)
    for _ in range(times):
        ctl('click-slot', 200, 'shift')
        time.sleep(0.2)
    ctl('close')
    time.sleep(0.5)
    made = count_of(result) - before
    return made


def free_hotbar_slot():
    """An empty hotbar slot (0-8), the last one emptied into the main inventory when none is."""
    used = {s['slot'] for s in inv_slots() if s['slot'] <= 8}
    free = [i for i in range(9) if i not in used]
    if free:
        return free[-1]
    ctl('open-inventory')
    time.sleep(0.3)
    ctl('click-slot', 8, 'shift')
    ctl('close')
    time.sleep(0.3)
    return 8


def to_hand(item, n=None):
    """Select the stack of `item` (moved into the hotbar's first slot when it isn't in the hotbar), or `n`
    of them split off into an empty hotbar slot."""
    have = [s for s in inv_slots() if s['item'] == item]
    if not have:
        raise RuntimeError(f'no {item} to hold')
    slot = max(have, key=lambda s: s['count'])['slot']
    if n is not None and n < max(s['count'] for s in have):
        free = free_hotbar_slot()
        ctl('open-inventory')
        time.sleep(0.3)
        ctl('click-slot', slot)
        for _ in range(n):
            ctl('click-slot', free, 'right')
        ctl('click-slot', slot)
        ctl('close')
        ctl('select', free + 1)
        time.sleep(0.5)
        return
    if slot > 8:
        ctl('open-inventory')
        time.sleep(0.3)
        ctl('click-slot', slot)
        ctl('click-slot', 0)
        ctl('click-slot', slot)
        ctl('close')
        slot = 0
    ctl('select', slot + 1)
    time.sleep(0.5)


def crank(pos, seconds):
    """Hold use on a hand crank (32 rpm while held)."""
    to_hand_empty()
    ctl('look-at-block', *pos)
    ctl('mouse', 'right', 'down')
    time.sleep(seconds)
    ctl('mouse', 'right', 'up')


def to_hand_empty():
    """Select an empty hotbar slot."""
    ctl('select', free_hotbar_slot() + 1)
    time.sleep(0.3)


def take_back(pos, face='up'):
    to_hand_empty()
    ctl('interact', *pos, *([face] if face else []))
    wait_ticks(4)


def flip_lever(x, y, z):
    """Right-click a lever as a player does (its outline is small: aim at its middle)."""
    ctl('look-at', x + 0.5, y + 0.5, z + 0.5)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(4)


def shoot(name, at, look):
    ctl('tp', *at)
    ctl('look-at', *look)
    time.sleep(0.5)
    shot = WORK / f'{name}.png'
    ctl('screenshot', str(shot))
    return str(shot)


def walk_into(x, z, yaw, seconds=1.0, y=Y):
    """The player stands at (x, z) facing `yaw` and walks forward into what is there."""
    ctl('tp', x, y, z)
    ctl('look', yaw, 10)
    time.sleep(0.5)
    ctl('move', 'forward', seconds)


def reload_world():
    """Save and quit to the title screen, then open the world again."""
    ctl('pause')
    time.sleep(0.5)
    ctl('click-button', 'Save and Quit to Title')
    ctl('wait-for', 'screen', 'title', '--timeout', 60, check=False)
    time.sleep(2)
    ctl('open', 'ingame')
    ctl('wait-ready', 120)
    time.sleep(2)


def action_bar():
    return json.dumps(ctl('messages', 1).get('actionbar'))


def settle():
    """Back to the playing screen, in creative, after a check: a failed check can leave a screen open,
    the player in survival, the game on the title screen or gone, which made every later check fail too."""
    for _ in range(5):
        status = ctl('status', check=False)
        if 'error' in status:
            # Gone, or still quitting: wait until it is gone, then start it again.
            if game_gone(30):
                relaunch()
            continue
        screen = status.get('screen')
        if screen in (None, 'playing'):
            break
        if screen == 'title':  # left on the title screen: open the world again
            ctl('open', 'ingame', check=False)
            ctl('wait-ready', 120, check=False)
            continue
        if screen == 'dead':  # killed in a check: every later click would fail
            ctl('respawn', check=False)
            time.sleep(1)
            continue
        ctl('close', check=False)
        time.sleep(0.5)
    cmd('gamemode creative')
    # A check may turn command replies off (p3 does); later checks read them.
    cmd('gamerule send_command_feedback true')
    # A check that stops while the game is frozen (q3, q7, r1, l2 freeze it) left every later
    # machine standing still.
    cmd('tick unfreeze')
    # A full run's gives fill the inventory: a later `give` then lands nowhere (q2's empty
    # schematic did). Empty it when only a few slots are left.
    if len(inv_slots()) >= 30:
        cmd('clear @s')
