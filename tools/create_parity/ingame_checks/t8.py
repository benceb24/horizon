"""In-game checks of package T8: the schedule item and its screen (see ingame.py; helpers in
ingame_lib.py).

- `schedule`: two named stations stand on a track ("Central", "Cobble Yard"). A survival player
  right-clicks a schedule, which opens Create's schedule screen. With clicks, scrolls and typing it
  adds a destination (typing "C" lists both stations, nearest first; a click takes "Central"),
  makes its wait 10 s, appends cargo idle, adds an alternative column with an item threshold (an
  iron ingot picked from the inventory into the ghost slot, "> 32"), a redstone link condition (two
  frequency items, shift-clicked) and a passenger condition (2 players); adds a rename ("Express")
  and a throttle (90 %); moves the throttle up, duplicates the rename and deletes the copy; turns
  looping off and closes the screen. The item's `create:train_schedule` must hold exactly that, in
  Create's keys; it is the same after the screen is opened again and after a world reload.

Screenshots go to .local/create-95/shots/t8 (CREATE_SHOTS overrides). The arena is at x -2600.
"""
import os
import re
import time
from pathlib import Path

from ingame_lib import *  # noqa: F401,F403
from ingame_checks.t4 import floor, lay_row, place_station

SHOTS = Path(os.environ.get('CREATE_SHOTS', '/home/benceb/workspaces/horizon/.local/create-95/shots/t8'))
X, Z = -2600, 2600

# Vanilla's default font advances (glyph width + 1) for the characters the summaries use.
NARROW = {' ': 4, '!': 2, "'": 2, ',': 2, '.': 2, ':': 2, ';': 2, '|': 2, 'i': 2, 'l': 3, 't': 4,
          'I': 4, '[': 4, ']': 4, '(': 4, ')': 4, '*': 4, '{': 4, '}': 4, '"': 4, 'f': 5, 'k': 5,
          '<': 5, '>': 5, '@': 7, '~': 7}


def width(s):
    return sum(NARROW.get(c, 6) for c in s)


def field(text, item):
    """`getFieldSize(32, summary)`."""
    return max(width(text) + (20 if item else 0) + 16, 32)


def shot(name, hud=True):
    SHOTS.mkdir(parents=True, exist_ok=True)
    path = SHOTS / f'{name}.png'
    if hud:
        ctl('screenshot', str(path))
    else:
        clean_shot(path)
    return str(path)


def origin():
    """The schedule window's top left at GUI scale 2 (640 by 360)."""
    return (640 - 256) // 2, (360 - 226) // 2


def click(x, y, right=False):
    if right:
        ctl('click-at', x, y, 'right')
    else:
        ctl('click-at', x, y)
    time.sleep(0.35)


def scroll(x, y, steps):
    """One wheel step at a time (Create's inputs move by one per event)."""
    for _ in range(abs(steps)):
        ctl('scroll-at', x, y, 1 if steps > 0 else -1)
        time.sleep(0.12)
    time.sleep(0.2)


def schedule_nbt():
    return cmd('data get entity @s SelectedItem.components."create:train_schedule"')


def check_schedule():
    out = []
    floor(X - 4, Z - 2, X + 40, Z + 12)
    lay_row(X - 2, X + 38, Z + 4)
    time.sleep(1.0)
    _, _, err = place_station(X, Z, 'Central')
    _, _, err2 = place_station(X + 24, Z, 'Cobble Yard')
    out.append(('two named stations on the track', err is None and err2 is None, f'{err} {err2}'))
    cmd('gamemode survival')
    cmd('clear @s')
    cmd('item replace entity @s hotbar.0 with create:schedule')
    cmd('item replace entity @s hotbar.1 with minecraft:iron_ingot 5')
    cmd('item replace entity @s hotbar.2 with minecraft:redstone 5')
    cmd('item replace entity @s hotbar.3 with minecraft:lapis_lazuli 5')
    ctl('select', 1)
    ctl('options-set', 'guiScale', '2', check=False)
    cmd(f'tp @s {X + 4.5} {Y} {Z + 9.5} 180 0')
    time.sleep(1.0)
    l, t = origin()
    lx, ly = l + 77, t + 92
    ctl('use-item')
    time.sleep(1.2)
    out.append(('a right click opens the schedule screen', ctl('status', check=False).get('screen') == 'mod',
                str(ctl('status', check=False).get('screen'))))
    shot('empty')

    # Entry 1: a destination, by the suggestion.
    click(l + 50, t + 30)
    click(lx + 20, ly + 3)
    ctl('type', 'C')
    time.sleep(0.6)
    shot('suggestions')
    click(lx + 10, t + 105 + 6)
    time.sleep(0.3)
    shot('destination_editor')
    click(l + 233, t + 96)
    # Its wait: 5 s → 10 s.
    click(l + 60, t + 62)
    scroll(lx + 12, ly + 4, 5)
    shot('delay_editor')
    click(l + 233, t + 96)
    # Append cargo idle under it (type list: delay → idle is six down).
    w1 = field('Wait: 10s', False)
    click(l + 51 + w1 // 2, t + 53 + 18 + 5)
    scroll(l + 120, t + 72, -6)
    click(l + 233, t + 96)
    w1 = max(w1, field('Cargo Idle: 5s', False))
    # An alternative column: item threshold, iron ingot in the ghost slot, > 32.
    click(l + 51 + w1 + 10 + 7, t + 53 + 8)
    scroll(l + 120, t + 72, -3)
    click(l + 46 + 18 + 8, t + 198 + 8)
    click(l + 54 + 8, t + 88 + 8)
    click(lx + 29 + 12, ly + 3)
    for k in ('right', 'right', 'right', 'backspace', 'backspace', 'backspace'):
        ctl('key', k, 'tap', check=False)
    ctl('type', '32')
    time.sleep(0.3)
    shot('threshold_editor')
    click(l + 233, t + 96)
    c2 = l + 51 + w1 + 10
    w2 = field('> 32', True)
    # Redstone link under it, two frequency items shift-clicked in.
    click(c2 + w2 // 2, t + 53 + 18 + 5)
    scroll(l + 120, t + 72, -4)
    ctl('key', 'shift', 'down')
    time.sleep(0.2)
    click(l + 46 + 36 + 8, t + 198 + 8)
    click(l + 46 + 54 + 8, t + 198 + 8)
    ctl('key', 'shift', 'up')
    time.sleep(0.2)
    shot('redstone_editor')
    click(l + 233, t + 96)
    w2 = max(w2, field('Link On', True))
    # Passengers under that: 2 players.
    click(c2 + w2 // 2, t + 53 + 36 + 5)
    scroll(l + 120, t + 72, -5)
    scroll(lx + 12, ly + 4, 2)
    click(l + 233, t + 96)
    shot('conditions')

    # Entry 2: rename "Express"; entry 3: throttle 90 %.
    h0 = 22 + 24 + 3 * 18
    click(l + 50, t + 25 + h0 + 10 + 7)
    scroll(l + 120, t + 72, -3)
    click(lx + 20, ly + 3)
    ctl('type', 'Express')
    time.sleep(0.3)
    click(l + 233, t + 96)
    click(l + 50, t + 25 + h0 + 10 + 26 + 10 + 7)
    scroll(l + 120, t + 72, -4)
    scroll(lx + 12, ly + 4, -2)
    shot('throttle_editor')
    click(l + 233, t + 96)
    top2 = t + 25 + h0 + 10 + 26 + 10
    shot('three_entries')
    # Move the throttle up, duplicate the rename now third, delete the copy.
    click(l + 225, top2 + 14)
    click(l + 211, top2 + 20)
    shot('duplicated')
    click(l + 211, top2 + 7)
    # Looping off, then close.
    click(l + 30, t + 205)
    shot('final')
    click(l + 223, t + 205)
    time.sleep(1.0)
    s = schedule_nbt()
    out.append(('closing it writes create:train_schedule', 'Entries' in s, s[:300]))
    order = re.findall(r'Id: "create:(destination|rename|throttle)"', s)
    out.append(('three entries: destination, throttle (moved up), rename (copy deleted)',
                order == ['destination', 'throttle', 'rename'], str(order)))
    out.append(('the destination is "Central" (the suggestion)', 'Text: "Central"' in s, ''))
    conds = re.findall(r'Id: "create:(delay|idle|item_threshold|redstone_link|player_count)"', s)
    out.append(('conditions: [delay, idle] or [item threshold, redstone link, 2 players]',
                conds == ['delay', 'idle', 'item_threshold', 'redstone_link', 'player_count'], str(conds)))
    out.append(('the wait is 10 seconds', re.search(r'Value: 10, TimeUnit: 1|TimeUnit: 1, Value: 10', s) is not None, ''))
    out.append(('the item threshold holds an iron ingot and "32"',
                'Threshold: "32"' in s and re.search(r'Item: \{[^}]*iron_ingot', s) is not None, ''))
    out.append(('the redstone link has the two frequency items',
                re.search(r'Frequency: \[\{[^}]*redstone[^}]*\}, \{[^}]*lapis_lazuli', s) is not None, ''))
    out.append(('2 players', 'Count: 2' in s, ''))
    out.append(('rename "Express", throttle 90', 'Text: "Express"' in s and 'Value: 90' in s, ''))
    out.append(('looping is off', 'Cyclic: 0b' in s, ''))
    out.append(('a throttle keeps no Conditions', re.search(r'throttle"[^\]]*?\}, Conditions', s) is None, ''))
    # Opened again it shows the same; after a reload the item still has it.
    ctl('use-item')
    time.sleep(1.2)
    shot('reopened')
    ctl('key', 'esc', 'tap')
    time.sleep(1.0)
    again = schedule_nbt()
    out.append(('opening and closing it again keeps the schedule', again == s, again[:200]))
    reload_world()
    ctl('select', 1)
    time.sleep(0.5)
    after = schedule_nbt()
    out.append(('the schedule survives a world reload', after == s, after[:200]))
    ctl('options-set', 'guiScale', '0', check=False)
    cmd('gamemode creative')
    return out


CHECKS = {'schedule': check_schedule}
SMOKE = ['schedule']
