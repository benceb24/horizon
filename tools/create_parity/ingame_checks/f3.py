"""In-game checks of package F3: Create on E2's draw calls (see ingame.py; helpers in ingame_lib.py).

A survival player:

- `f3_ponder`: opens the shaft's scene from the inventory (hold W). While it plays, two frames half a
  second apart differ (shafts turn); paused with the identify key (Q), two frames a second apart are
  the same (the scene's clock drives its block entities, so kinetic parts stop too). Then shots of
  scenes with the parts E2 made drawable: outlines behind blocks (shaft encasing), the pink sheep
  sheared by a deployer, super glue crumbs, the windmill structure's harvester blade.
- `f3_hologram`: a deployed schematic (stone bricks, stairs, a log, glass, a shaft, wool, a door, a
  torch: SC2's file) shows its hologram while the schematic is held, and not otherwise.
- `f3_ghost`: holding a shaft while looking at the end of a placed shaft shows the placement helper's
  ghost shaft (see-through, breathing) where a click would put it, and not with an empty hand.

Screenshots go to .local/create-95/shots/f3 (CREATE_SHOTS overrides).
"""
import os
import subprocess
import time
from pathlib import Path

from ingame_lib import *  # noqa: F401,F403
from ingame_checks import p3 as _p3
from ingame_checks import sc2 as _sc2

SHOTS = Path(os.environ.get('CREATE_SHOTS', '/home/benceb/workspaces/horizon/.local/create-95/shots/f3'))
ITEMS = ['create:shaft', 'create:deployer', 'create:windmill_bearing', 'create:linear_chassis']
X0, Z0 = 3400, 3000


def shot(name, hud=True):
    SHOTS.mkdir(parents=True, exist_ok=True)
    path = SHOTS / f'{name}.png'
    if hud:
        ctl('screenshot', str(path))
    else:
        clean_shot(path)
    return str(path)


def gray(png, crop):
    """The grey pixels of `crop` (x, y, w, h in window pixels) of a screenshot, via ffmpeg."""
    x, y, w, h = crop
    return subprocess.run(['ffmpeg', '-loglevel', 'error', '-i', png, '-vf', f'crop={w}:{h}:{x}:{y}', '-f', 'rawvideo',
                           '-pix_fmt', 'gray', '-'], capture_output=True, check=True).stdout


def changed(a, b, crop, step=24):
    """How many pixels of `crop` differ by more than `step` grey levels between two screenshots."""
    pa, pb = gray(a, crop), gray(b, crop)
    return sum(1 for u, v in zip(pa, pb) if abs(u - v) > step)


def give_items():
    cmd('gamerule send_command_feedback false')  # `settle()` turns it back on after each check
    cmd('clear @s')
    for i, item in enumerate(ITEMS):
        cmd(f'item replace entity @s inventory.{i} with {item} 1')
    time.sleep(0.5)


def open_scene(item):
    opened = _p3.hold_w_to_open(item)
    return opened, f'screen {_p3.screen_id()}'


def seek(fraction):
    """A click on the progress bar at `fraction` of its length (`PonderProgressBar.onClick`)."""
    w, h = _p3.gui_size()
    x0 = w / 2 - 110
    ctl('click-at', x0 + (w - 2 * x0) * fraction, h - 25)
    time.sleep(0.3)


def close_scene():
    ctl('key', 'e', 'tap')
    time.sleep(1.0)


def f3_ponder():
    out = []
    cmd('gamemode survival')
    give_items()
    # The scene's middle, where the shafts are (window pixels; the UI is drawn at 1280x720).
    crop = (400, 160, 480, 360)
    opened, detail = open_scene('create:shaft')
    out.append(('holding W over a shaft opens its scene', opened, detail))
    if opened:
        time.sleep(6.0)
        a = shot('01_shaft_running_a')
        time.sleep(0.5)
        b = shot('02_shaft_running_b')
        running = changed(a, b, crop)
        ctl('key', 'q', 'tap')
        time.sleep(0.5)
        c = shot('03_shaft_paused_a')
        time.sleep(1.0)
        d = shot('04_shaft_paused_b')
        paused = changed(c, d, crop)
        out.append(('the scene moves while it plays and stands still while paused (Q)',
                    running > 150 and paused < 20, f'{running} px changed in 0.5 s playing, {paused} px in 1 s paused'))
        ctl('key', 'q', 'tap')
        # Next scene: encasing, outlines around shafts that blocks stand in front of.
        ctl('key', 'd', 'tap')
        for t in (2, 4, 6, 8):
            time.sleep(2.0)
            shot(f'05_encasing_t{t * 20}')
        close_scene()
    # The deployer's filter scene: a pink sheep, sheared by the deployer. Scenes run at half speed
    # while a text shows, so the shots seek with the progress bar (to the keyframe before a click).
    opened, detail = open_scene('create:deployer')
    out.append(('holding W over a deployer opens its scene', opened, detail))
    if opened:
        time.sleep(1.0)
        for f in (0.5, 0.7, 0.99):
            seek(f)
            for t in (1, 3, 5):
                time.sleep(2.0 if t > 1 else 1.0)
                shot(f'10_deployer_at{int(f * 100)}_{t}s')
        close_scene()
    # Linear chassis: super glue crumbs on the chassis' sides (Create's ticks 381, 466, 551).
    opened, detail = open_scene('create:linear_chassis')
    out.append(('holding W over a linear chassis opens its scene', opened, detail))
    if opened:
        start = time.time()
        while time.time() - start < 45:
            shot(f'20_glue_{int((time.time() - start) * 10):03d}')
            time.sleep(0.3)
        close_scene()
    # The windmill structure scene (the bearing's second): its harvester's blade turns once the
    # structure spins (after the last keyframe).
    opened, detail = open_scene('create:windmill_bearing')
    out.append(('holding W over a windmill bearing opens its scene', opened, detail))
    if opened:
        ctl('key', 'd', 'tap')
        time.sleep(2.0)
        seek(0.99)
        for t in (3, 6, 9, 12):
            time.sleep(3.0)
            shot(f'30_windmill_end_{t}s')
        time.sleep(0.25)
        shot('31_windmill_end_12s_b')
        close_scene()
    ctl('close', check=False)
    cmd('gamemode creative')
    return out


def f3_hologram():
    out = []
    _sc2.write_file()
    _sc2.setup_area(X0, Z0)
    floor = (X0 + 3, Y - 1, Z0 - 14)
    anchor = _sc2.prepare_schematic(floor, x0=X0)
    out.append(('the schematic is deployed', anchor is not None, str(anchor)))
    ax, ay, az = anchor if anchor else (floor[0], Y, floor[2])
    cmd('gamemode survival')
    to_hand('create:schematic')
    ctl('tp', ax - 2.5, ay + 2, az - 3.5)
    time.sleep(0.5)
    ctl('look-at', ax + 1.5, ay + 0.5, az + 1.5)
    wait_ticks(10)
    held = shot('40_hologram_held', hud=False)
    to_hand_empty()
    wait_ticks(10)
    empty = shot('41_hologram_not_held', hud=False)
    diff = changed(held, empty, (240, 120, 800, 480))
    out.append(('holding the schematic shows its hologram', diff > 5000, f'{diff} px differ held vs not'))
    # Closer, from the west, past the glass.
    to_hand('create:schematic')
    ctl('tp', ax - 2.0, ay + 1, az + 1.5)
    time.sleep(0.5)
    ctl('look-at', ax + 1.5, ay + 0.5, az + 1.5)
    wait_ticks(10)
    shot('42_hologram_side', hud=False)
    cmd('gamemode creative')
    return out


def f3_ghost():
    out = []
    arena(X0 + 40, Z0)
    cmd('gamemode survival')
    cmd('clear @s')
    sx, sz = X0 + 44, Z0 + 4
    cmd(f'setblock {sx} {Y} {sz} create:shaft[axis=x]')
    ctl('tp', sx + 0.5, Y, sz + 3.0)
    time.sleep(0.5)
    # The shaft's east end: the helper puts the next shaft east of it.
    to_hand_empty()
    ctl('look-at', sx + 0.97, Y + 0.5, sz + 0.5)
    wait_ticks(10)
    empty = shot('50_ghost_empty_hand', hud=False)
    cmd('item replace entity @s weapon.mainhand with create:shaft 8')
    wait_ticks(10)
    held = shot('51_ghost_shaft_held', hud=False)
    diff = changed(held, empty, (520, 220, 480, 280), step=12)
    out.append(('holding a shaft at a shaft end shows the ghost shaft', diff > 300, f'{diff} px differ held vs empty'))
    ctl('look-at', sx + 0.97, Y + 0.5, sz + 0.5)
    ctl('mouse', 'right', 'click')
    wait_ticks(10)
    placed = block(sx + 1, Y, sz)
    out.append(('a click puts the shaft where the ghost was', 'create:shaft' in placed, placed))
    cmd('gamemode creative')
    return out


CHECKS = {'f3_ponder': f3_ponder, 'f3_hologram': f3_hologram, 'f3_ghost': f3_ghost}
