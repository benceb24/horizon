"""In-game checks of package P3: ponder (see ingame.py; helpers in ingame_lib.py).

- `ponder`: a survival player opens the inventory and hovers a shaft: the tooltip says "Hold [W] to
  Ponder"; holding W fills the bar and opens the shaft's scene, which plays (screenshots at fixed
  times), pauses with the identify key (Q), is scrubbed by a click on the progress bar, turned by a
  drag and stepped to the next scene (D); E closes it back to the inventory.
- `ponder_scenes`: the same player holds W over a cogwheel, a belt, a press and a mixer and each scene
  opens and plays (a screenshot each at a fixed time).

Screenshots go to .local/create-95/shots/p3 (CREATE_SHOTS overrides).
"""
import json
import os
import subprocess
import time
from pathlib import Path

from ingame_lib import *  # noqa: F401,F403

SHOTS = Path(os.environ.get('CREATE_SHOTS', '/home/benceb/workspaces/horizon/.local/create-95/shots/p3'))
ITEMS = ['create:shaft', 'create:cogwheel', 'create:belt_connector', 'create:mechanical_press',
         'create:mechanical_mixer']


def shot(name):
    SHOTS.mkdir(parents=True, exist_ok=True)
    path = SHOTS / f'{name}.png'
    ctl('screenshot', str(path))
    return str(path)


def screen_id():
    s = ctl('status', check=False)
    return s.get('screen') if isinstance(s, dict) else None


def slot_rect(screen, item, gui):
    """The GUI rectangle (x, y, w, h) of the player inventory slot holding `item`: `screen` names the
    slot, the vanilla inventory layout (176 by 166, centred, recipe book closed) places it."""
    left, top = (gui[0] - 176) // 2, (gui[1] - 166) // 2
    for slot in screen.get('slots', []):
        if slot.get('item') != item:
            continue
        n = slot['slot']
        if 9 <= n <= 35:
            return [left + 8 + (n % 9) * 18, top + 84 + (n // 9 - 1) * 18, 16, 16]
        if 0 <= n <= 8:
            return [left + 8 + n * 18, top + 142, 16, 16]
    return None


def bar_fill(png):
    """How many window pixels of the progress bar are filled: the bright run along the bar's middle row
    (GUI y h-26, from x w/2-110), via ffmpeg."""
    gw, gh = gui_size()
    k = 1280 / gw
    x, y, w = int((gw / 2 - 110) * k), int((gh - 26) * k), int(220 * k)
    out = subprocess.run(['ffmpeg', '-loglevel', 'error', '-i', png, '-vf', f'crop={w}:1:{x}:{y}', '-f', 'rawvideo',
                          '-pix_fmt', 'gray', '-'], capture_output=True, check=True).stdout
    lit = [i for i, v in enumerate(out) if v > 30]
    return max(lit) + 1 if lit else 0


_QUIET = []


def give_items():
    if not _QUIET:  # once: a second set prints an error line in chat
        cmd('gamerule send_command_feedback false')
        _QUIET.append(True)
    cmd('clear @s')
    for i, item in enumerate(ITEMS):
        cmd(f'item replace entity @s inventory.{i} with {item} 1')
    time.sleep(0.5)


def hover(item):
    """Opens the inventory (if needed) and puts the mouse on `item`'s slot. Returns the slot's rect."""
    if screen_id() in (None, 'playing'):
        ctl('open-inventory')
        time.sleep(0.8)
    screen = ctl('screen')
    r = slot_rect(screen, item, gui_size())
    if r is None:
        raise RuntimeError(f'no slot holds {item}: {json.dumps(screen)[:600]}')
    ctl('scroll-at', r[0] + r[2] / 2, r[1] + r[3] / 2, 0)
    time.sleep(0.4)
    return r


def hold_w_to_open(item):
    """Holds W over `item` until a screen other than the inventory opens (at most 4 s)."""
    hover(item)
    ctl('key', 'w', 'down')
    opened = False
    try:
        for _ in range(40):
            time.sleep(0.1)
            if screen_id() not in ('inventory', None, 'playing'):
                opened = True
                break
    finally:
        ctl('key', 'w', 'up')
    return opened


def gui_size():
    return ctl('ui', check=False).get('gui_size') or [427, 240]


def ponder():
    out = []
    cmd('gamemode survival')
    give_items()
    hover('create:shaft')
    shot('01_shaft_tooltip')
    ctl('key', 'w', 'down')
    time.sleep(0.5)
    shot('02_shaft_hold_w')
    opened = False
    for _ in range(40):
        time.sleep(0.1)
        if screen_id() not in ('inventory', None, 'playing'):
            opened = True
            break
    ctl('key', 'w', 'up')
    out.append(('holding W over a shaft in the inventory opens a screen', opened, f'screen {screen_id()}'))
    if not opened:
        return out
    # Fixed scene times: the scene runs at 20 ticks a second from when it opened.
    time.sleep(1.0)
    shot('03_shaft_relay_t20')
    time.sleep(2.0)
    shot('04_shaft_relay_t60')
    time.sleep(3.0)
    shot('05_shaft_relay_t120')
    # Identify (Q) pauses: replay, wait a second, Q; the bar's fill stays put while paused.
    ctl('key', 's', 'tap')
    time.sleep(1.0)
    ctl('key', 'q', 'tap')
    time.sleep(0.3)
    a = bar_fill(shot('06_identify_paused'))
    time.sleep(1.5)
    b = bar_fill(shot('07_identify_paused_later'))
    out.append(('identify (Q) pauses the scene', 0 < a and abs(a - b) <= 1, f'bar fill {a} px, 1.5 s later {b} px'))
    ctl('key', 'q', 'tap')
    w, h = gui_size()
    # Scrub: a click at a quarter of the progress bar. Create seeks to the keyframe at or before the
    # click (`PonderProgressBar.onClick`), so the fill drops from full to at most a quarter.
    time.sleep(4.0)
    before = bar_fill(shot('08_before_scrub'))
    bar_x0 = w / 2 - 110
    ctl('click-at', bar_x0 + (w - 2 * bar_x0) * 0.25, h - 25)
    time.sleep(0.3)
    fill = bar_fill(shot('09_scrubbed_quarter'))
    full = int(220 * 1280 / w)
    out.append(('a click on the progress bar seeks back to a keyframe', fill <= full / 4 + 3 and before > full / 4 + 3,
                f'bar fill {before} px before, {fill} of {full} px after a click at a quarter'))
    # Turn the scene with a drag across its middle.
    ctl('drag-at', w / 2, h / 2, w / 2 + 40, h / 2, w / 2 + 80, h / 2 + 10)
    time.sleep(0.5)
    shot('10_turned')
    # Next scene (D): the shaft's second scene, encasing.
    ctl('key', 'd', 'tap')
    time.sleep(2.0)
    shot('11_next_shaft_encasing_t40')
    time.sleep(3.0)
    shot('12_next_shaft_encasing_t100')
    ctl('key', 'e', 'tap')
    time.sleep(1.0)
    back = screen_id()
    out.append(('E closes the scene back to the inventory', back == 'inventory', f'screen {back}'))
    ctl('close', check=False)
    cmd('gamemode creative')
    return out


def ponder_scenes():
    out = []
    cmd('gamemode survival')
    give_items()
    for item, name, wait in [('create:cogwheel', 'cogwheel', 4.0), ('create:belt_connector', 'belt', 6.0),
                             ('create:mechanical_press', 'press', 6.0), ('create:mechanical_mixer', 'mixer', 8.0)]:
        opened = hold_w_to_open(item)
        out.append((f'holding W over a {name} opens its scene', opened, f'screen {screen_id()}'))
        if not opened:
            ctl('close', check=False)
            continue
        time.sleep(2.0)
        shot(f'20_{name}_t40')
        time.sleep(wait)
        shot(f'21_{name}_t{40 + int(wait * 20)}')
        ctl('key', 'e', 'tap')
        time.sleep(1.0)
    ctl('close', check=False)
    cmd('gamemode creative')
    return out


CHECKS = {'ponder': ponder, 'ponder_scenes': ponder_scenes}
SMOKE = ['ponder']
