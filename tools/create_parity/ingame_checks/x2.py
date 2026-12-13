"""In-game checks of package X2: toolbox and clipboard (see ingame.py; helpers in ingame_lib.py).

- `toolbox`: a survival player places a toolbox, opens it with a click and shift-clicks 4 stacks of
  8 kinds in (a 9th kind stays out); the toolbelt key (Left Alt) opens the radial menu, a click on
  a compartment equips it into the selected hotbar slot (half a stack), which the box refills as
  the player uses it; the menu's centre puts it back. It survives a reload, a hit picks the box up
  with its contents (the hotbar slot let go), placing it brings them back, a dye recolours it, and
  two boxes side by side give the box choice.
- `clipboard`: a survival player writes lines on two pages, ticks one, closes and opens it again;
  placed on a wall it shows the same lines and is picked up with them; it copies a brass funnel's
  filter and amount with a right click and pastes them on another funnel with a left click, also
  after a reload.

Screenshots go to .local/create-95/shots/x2 (CREATE_SHOTS overrides). The arena is at x -2000 (far
from the other checks' blocks).
"""
import json
import os
import re
import time
from pathlib import Path

from ingame_lib import *  # noqa: F401,F403

SHOTS = Path(os.environ.get('CREATE_SHOTS', '/home/benceb/workspaces/horizon/.local/create-95/shots/x2'))
X, Z = -2000, 2000
KINDS = ['minecraft:cobblestone', 'minecraft:dirt', 'minecraft:oak_planks', 'minecraft:sand',
         'minecraft:gravel', 'minecraft:andesite', 'minecraft:diorite', 'minecraft:granite']


def shot(name, hud=False):
    SHOTS.mkdir(parents=True, exist_ok=True)
    path = SHOTS / f'{name}.png'
    if hud:
        ctl('screenshot', str(path))
    else:
        clean_shot(path)
    return str(path)


def gui_size():
    s = ctl('state', check=False)
    w = s.get('gui_width') or s.get('screen', {}).get('gui_width') if isinstance(s, dict) else None
    return w


def items_in_box(x, y, z):
    """The stacks the box holds: (slot, item, count) from its block entity data."""
    out = nbt(x, y, z, 'Items')
    found = re.findall(r'\{[^{}]*?Slot:\s*(\d+)b?[^{}]*?id:\s*"([^"]+)"[^{}]*?\}|'
                       r'\{[^{}]*?id:\s*"([^"]+)"[^{}]*?Slot:\s*(\d+)b?[^{}]*?\}', out)
    stacks = []
    for a, b, c, d in found:
        stacks.append((int(a or d), b or c))
    return stacks, out


def box_count(x, y, z):
    return len(items_in_box(x, y, z)[0])


def selected_item():
    return cmd('data get entity @s SelectedItem')


def held_count():
    m = re.search(r'count:\s*(\d+)', selected_item())
    return int(m.group(1)) if m else 0


def toolbox_data():
    return cmd('data get entity @s NeoForgeData')


def radial_click(dx, dy):
    """Hold the toolbelt key, click at an offset from the screen's centre, let the key go."""
    ctl('key', 'alt', 'down')
    time.sleep(0.6)
    w, h = gui_dims()
    ctl('click-at', w // 2 + dx, h // 2 + dy)
    time.sleep(0.3)
    ctl('key', 'alt', 'up')
    time.sleep(0.8)


def gui_dims():
    """The GUI size (scale 3 at 1280x720 unless the options say otherwise)."""
    scale = 3
    try:
        opts = ctl('options-get', 'guiScale', check=False)
        v = json.dumps(opts)
        m = re.search(r'"value":\s*"?(\d+)', v)
        if m and int(m.group(1)) > 0:
            scale = int(m.group(1))
    except Exception:  # noqa: BLE001
        pass
    return 1280 // scale, 720 // scale


def place_box(x, y, z, item='create:brown_toolbox'):
    cmd(f'item replace entity @s hotbar.0 with {item}')
    ctl('select', 1)
    time.sleep(0.6)
    cmd(f'tp @s {x + 0.5} {y} {z + 2.5} 180 30')
    time.sleep(0.5)
    ctl('place', x, y, z)
    time.sleep(0.8)
    return block(x, y, z)


def open_box(x, y, z):
    ctl('select', 9)
    time.sleep(0.3)
    ctl('interact', x, y, z, 'south')
    time.sleep(1.0)
    return ctl('status', check=False).get('screen')


def close_screen():
    """Esc only while a screen is open (Esc on the playing screen opens the game menu)."""
    if ctl('status', check=False).get('screen') not in (None, '', 'none', 'playing'):
        ctl('key', 'esc', 'tap')
        time.sleep(0.8)


def check_toolbox():
    out = []
    arena(X, Z)
    cmd('kill @e[type=item,distance=..40]')
    cmd('gamemode survival')
    cmd('clear @s')
    # Create's toolbox screen is 293 high: scale 3 (240 high) cuts its top off.
    ctl('options-set', 'guiScale', '2', check=False)
    bx, by, bz = X + 4, Y, Z + 4
    state = place_box(bx, by, bz)
    out.append(('a player places a toolbox', 'brown_toolbox' in state, state))
    # Fill the inventory: 4 stacks of each of the first 8 kinds, 9th kind in the last slot.
    cmd('clear @s')
    slot = 0
    for kind in KINDS[:8]:
        for _ in range(4):
            where = f'hotbar.{slot}' if slot < 9 else f'inventory.{slot - 9}'
            cmd(f'item replace entity @s {where} with {kind} 64')
            slot += 1
    cmd(f'item replace entity @s inventory.26 with {KINDS[7].replace("granite", "polished_granite")} 64')
    time.sleep(0.8)
    screen = open_box(bx, by, bz)
    out.append(('a click opens the toolbox menu', screen not in (None, '', 'none', 'playing'), str(screen)))
    shot('toolbox_menu_empty', hud=True)
    # Hotbar first: the 8 kinds fill the 8 compartments before the 9th kind (last slot) comes up.
    for s in list(range(0, 9)) + list(range(9, 36)):
        ctl('click-slot', s, 'shift')
    time.sleep(0.8)
    shot('toolbox_menu_full', hud=True)
    ctl('key', 'esc', 'tap')
    time.sleep(1.0)
    stacks, raw = items_in_box(bx, by, bz)
    kinds_in = {i for _, i in stacks}
    out.append(('32 stacks of 8 kinds go in', len(stacks) == 32 and len(kinds_in) == 8, f'{len(stacks)} stacks, {sorted(kinds_in)}'))
    out.append(('a 9th kind stays in the inventory', count_of('minecraft:polished_granite') == 64,
                str(count_of('minecraft:polished_granite'))))
    comps = nbt(bx, by, bz, 'Inventory.Compartments')
    out.append(('each compartment remembers its kind (Inventory.Compartments)', comps.count('id:') == 8, comps[:300]))
    # Equip compartment 1 (the top slot) into hotbar slot 3.
    cmd('clear @s minecraft:polished_granite')
    ctl('select', 3)
    cmd(f'tp @s {bx + 0.5} {by} {bz + 3.5} 180 20')
    time.sleep(0.8)
    ctl('key', 'alt', 'down')
    time.sleep(0.8)
    shot('radial_select_item', hud=True)
    w, h = gui_dims()
    ctl('click-at', w // 2, h // 2 - 40)
    time.sleep(0.3)
    ctl('key', 'alt', 'up')
    time.sleep(1.5)
    item = selected_item()
    m = re.search(r'id:\s*"([^"]+)"', item)
    kind = m.group(1) if m else '?'
    out.append(('the radial menu equips a compartment: half a stack in the hotbar slot',
                held_count() == 32, item[:200]))
    out.append(('the equipped slot is in the player data (CreateToolboxData)', 'CreateToolboxData' in toolbox_data(),
                toolbox_data()[:200]))
    shot('hud_equipped', hud=True)
    # Use some: the box tops it up again.
    for _ in range(5):
        ctl('drop')
    time.sleep(1.5)
    out.append(('a used equipped slot is refilled to half a stack', held_count() == 32, str(held_count())))
    # Reload with it equipped.
    reload_world()
    cmd('gamemode survival')
    ctl('select', 3)
    time.sleep(1.0)
    for _ in range(3):
        ctl('drop')
    time.sleep(2.0)
    out.append(('after a reload the box keeps its stacks and still refills the slot',
                box_count(bx, by, bz) >= 31 and held_count() == 32, f'{box_count(bx, by, bz)} stacks, held {held_count()}'))
    shot('hud_after_reload', hud=True)
    # Unequip from the menu's centre.
    ctl('key', 'alt', 'down')
    time.sleep(0.8)
    shot('radial_unequip', hud=True)
    w, h = gui_dims()
    ctl('click-at', w // 2, h // 2)
    time.sleep(0.3)
    ctl('key', 'alt', 'up')
    time.sleep(1.5)
    out.append(('the centre of the radial menu puts the slot back', held_count() == 0, selected_item()[:200]))
    # Equip again, then hit the box: it is picked up with what it holds and lets the slot go.
    radial_click(0, -40)
    equipped = held_count()
    held_before = equipped
    to_hand_empty()
    cmd(f'tp @s {bx + 0.5} {by} {bz + 2.5} 180 30')
    time.sleep(0.5)
    ctl('look-at', bx + 0.5, by + 0.3, bz + 0.5)
    time.sleep(0.3)
    ctl('mouse', 'left', 'click')
    time.sleep(1.5)
    gone = 'air' in block(bx, by, bz)
    inv = json.dumps(ctl('inventory'))
    out.append(('a hit picks the toolbox up', gone and 'brown_toolbox' in inv, block(bx, by, bz)))
    out.append(('the equipped stack went back into the box first', held_before == 32 and count_of(kind) == 0,
                f'equipped {held_before} {kind}, left in inventory {count_of(kind)}'))
    ctl('select', 'create:brown_toolbox')
    time.sleep(0.5)
    item = selected_item()
    out.append(('the toolbox item carries create:toolbox_inventory', 'create:toolbox_inventory' in item, item[:300]))
    # Place it back: the contents come back.
    cmd(f'tp @s {bx + 0.5} {by} {bz + 2.5} 180 30')
    time.sleep(0.5)
    ctl('place', bx, by, bz)
    time.sleep(1.5)
    out.append(('placing it again restores its contents', box_count(bx, by, bz) >= 31, f'{box_count(bx, by, bz)} stacks'))
    # Dye.
    cmd('item replace entity @s hotbar.8 with minecraft:red_dye 4')
    ctl('select', 9)
    time.sleep(0.6)
    ctl('interact', bx, by, bz, 'south')
    time.sleep(1.0)
    st = block(bx, by, bz)
    out.append(('a red dye makes it a red toolbox with the same contents', 'red_toolbox' in st and box_count(bx, by, bz) >= 31,
                f'{st}, {box_count(bx, by, bz)} stacks'))
    close_screen()
    # A second box beside: the menu asks which box.
    place_box(bx + 2, by, bz, 'create:blue_toolbox')
    cmd(f'tp @s {bx + 1.5} {by} {bz + 3.5} 180 20')
    ctl('select', 4)
    time.sleep(0.8)
    ctl('key', 'alt', 'down')
    time.sleep(0.8)
    shot('radial_two_boxes', hud=True)
    ctl('key', 'alt', 'up')
    time.sleep(0.5)
    shot('two_boxes_world')
    ctl('options-set', 'guiScale', '0', check=False)
    cmd('gamemode creative')
    return out


def funnel_nbt(x, y, z):
    return nbt(x, y, z)


def clipboard_screen_open():
    return ctl('status', check=False).get('screen') == 'mod'


def check_clipboard():
    out = []
    arena(X + 40, Z)
    cx, cz = X + 44, Z + 4
    cmd('kill @e[type=item,distance=..40]')
    cmd('gamemode survival')
    cmd('clear @s')
    ctl('options-set', 'guiScale', '2', check=False)
    time.sleep(1.0)
    w, h = gui_dims()
    gx, gy = (w - 256) // 2, (h - 256) // 2 - 8
    cmd('item replace entity @s hotbar.0 with create:clipboard')
    ctl('select', 1)
    cmd(f'tp @s {cx + 0.5} {Y} {cz + 3.5} 180 -30')
    time.sleep(0.8)
    ctl('use-item')
    time.sleep(1.2)
    shot('clipboard_open_empty', hud=True)
    ctl('type', 'Iron ingots')
    ctl('key', 'enter', 'tap')
    ctl('type', 'Gold')
    time.sleep(0.3)
    # Tick the first line's box.
    ctl('click-at', gx + 46, gy + 53)
    time.sleep(0.4)
    # Next page and a line on it.
    ctl('click-at', gx + 176 + 11, gy + 229 + 6)
    time.sleep(0.4)
    ctl('type', 'Page two')
    time.sleep(0.4)
    shot('clipboard_page_two', hud=True)
    ctl('click-at', gx + 53 + 11, gy + 229 + 6)
    time.sleep(0.5)
    shot('clipboard_page_one', hud=True)
    ctl('key', 'esc', 'tap')
    time.sleep(1.0)
    item = selected_item()
    out.append(('closing it writes the lines into create:clipboard_content',
                'Iron ingots' in item and 'Gold' in item and 'Page two' in item, item[:400]))
    out.append(('the ticked line is saved checked', bool(re.search(r'checked:\s*1b[^}]*text:\s*"Iron ingots"', item)) or
                bool(re.search(r'text:\s*"Iron ingots"[^}]*checked:\s*1b', item)), item[:300]))
    out.append(('the clipboard is "written"', 'type: "written"' in item, ''))
    # Open again: the same lines.
    ctl('use-item')
    time.sleep(1.2)
    shot('clipboard_reopened', hud=True)
    ctl('key', 'esc', 'tap')
    time.sleep(0.8)
    # Place it on a wall (sneaking), open it with an empty hand, pick it up with a hit.
    cmd(f'setblock {cx} {Y} {cz} minecraft:stone')
    cmd(f'tp @s {cx + 0.5} {Y} {cz + 2.5} 180 0')
    time.sleep(0.6)
    ctl('key', 'shift', 'down')
    ctl('look-at', cx + 0.5, Y + 0.5, cz + 1.0)
    time.sleep(0.4)
    ctl('mouse', 'right', 'click')
    time.sleep(0.4)
    ctl('key', 'shift', 'up')
    time.sleep(1.0)
    st = block(cx, Y, cz + 1)
    out.append(('placed on a wall it is a written clipboard', 'clipboard' in st and 'written=true' in st, st))
    data = nbt(cx, Y, cz + 1)
    out.append(('the placed clipboard keeps the lines', 'Iron ingots' in data, data[:300]))
    to_hand_empty()
    ctl('look-at', cx + 0.5, Y + 0.5, cz + 0.95)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    time.sleep(1.2)
    out.append(('a click with an empty hand opens the placed clipboard', clipboard_screen_open(), str(ctl('status', check=False).get('screen'))))
    shot('clipboard_block_screen', hud=True)
    close_screen()
    shot('clipboard_on_wall')
    ctl('look-at', cx + 0.5, Y + 0.5, cz + 0.95)
    ctl('mouse', 'left', 'click')
    time.sleep(1.2)
    item = selected_item()
    out.append(('a hit picks it up into the empty hand with its lines', 'air' in block(cx, Y, cz + 1) and 'Iron ingots' in item,
                f'{block(cx, Y, cz + 1)} | {item[:200]}'))
    # Copy a brass funnel's filter and amount, paste on another funnel.
    fx, fz = cx + 4, cz
    cmd(f'setblock {fx} {Y} {fz} minecraft:chest')
    cmd(f'setblock {fx + 2} {Y} {fz} minecraft:chest')
    cmd(f'setblock {fx} {Y} {fz + 1} create:brass_funnel[facing=south,extracting=true]'
        '{Filter:{id:"minecraft:iron_ingot",count:1},FilterAmount:16,UpTo:0b}')
    cmd(f'setblock {fx + 2} {Y} {fz + 1} create:brass_funnel[facing=south,extracting=true]')
    time.sleep(1.0)
    ctl('select', 'create:clipboard')
    cmd(f'tp @s {fx + 1.5} {Y} {fz + 3.5} 180 20')
    time.sleep(0.6)
    ctl('look-at', fx + 0.5, Y + 0.2, fz + 1.4)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    time.sleep(1.0)
    copied = selected_item()
    bar = action_bar()
    out.append(('a right click copies the funnel (copied_values Filtering)', 'Filtering' in copied and 'iron_ingot' in copied,
                f'{bar} | {copied[:300]}'))
    # Reload before pasting.
    reload_world()
    cmd('gamemode survival')
    ctl('select', 'create:clipboard')
    cmd(f'tp @s {fx + 1.5} {Y} {fz + 3.5} 180 20')
    time.sleep(1.0)
    ctl('look-at', fx + 2.5, Y + 0.2, fz + 1.4)
    time.sleep(0.3)
    ctl('mouse', 'left', 'click')
    time.sleep(1.0)
    pasted = funnel_nbt(fx + 2, Y, fz + 1)
    out.append(('a left click pastes the filter and amount on the other funnel (after a reload)',
                'iron_ingot' in pasted and re.search(r'FilterAmount:\s*16', pasted) is not None, pasted[:300]))
    shot('funnels_pasted')
    # A filter item as the filter needs one in a survival player's inventory.
    cmd(f'data merge block {fx} {Y} {fz + 1} {{Filter:{{id:"create:filter",count:1}}}}')
    time.sleep(0.5)
    ctl('look-at', fx + 0.5, Y + 0.2, fz + 1.4)
    ctl('mouse', 'right', 'click')
    time.sleep(0.8)
    ctl('look-at', fx + 2.5, Y + 0.2, fz + 1.4)
    ctl('mouse', 'left', 'click')
    time.sleep(0.8)
    without = funnel_nbt(fx + 2, Y, fz + 1)
    cmd('item replace entity @s inventory.0 with create:filter 1')
    time.sleep(0.5)
    ctl('mouse', 'left', 'click')
    time.sleep(0.8)
    with_item = funnel_nbt(fx + 2, Y, fz + 1)
    out.append(('a filter item is pasted only when the player has one, which it takes',
                'create:filter' not in without and 'create:filter' in with_item and count_of('create:filter') == 0,
                f'{without[:120]} | {with_item[:120]} | left {count_of("create:filter")}'))
    ctl('options-set', 'guiScale', '0', check=False)
    cmd('gamemode creative')
    return out


CHECKS = {'toolbox': check_toolbox, 'clipboard': check_clipboard}
SMOKE = []
