"""In-game checks of package E3 (engine batch D; see ingame.py, helpers in ingame_lib.py): what E3 changed
in the engine, seen by a real player in single player (x 7400, z 6000).

- `e3_water_crumbs`: P1-1. Water's terrain particles use water's particle sprite and the biome's water
  colour (`BlockTintSources.waterParticles`): a burst of water block crumbs over a stone floor shows
  blue specks; stone crumbs beside them stay grey.
- `e3_basin_water`: F5-1. A survival player pours a water bucket into a basin and, standing on the
  block beside it, sees the fluid surface 10 ticks later and still 60 ticks later. (From f5's lower
  camera spot the rim hides a half-full basin's surface at 11/16, in vanilla too.)

Screenshots go to .local/create-95/shots/e3.
"""
import subprocess
import time
from pathlib import Path

from ingame_lib import *  # noqa: F401,F403
from ingame_checks import f5

SHOTS = Path('/home/benceb/workspaces/horizon/.local/create-95/shots/e3')
X0, Z0 = 7400, 6000


def shot(name):
    SHOTS.mkdir(parents=True, exist_ok=True)
    path = SHOTS / f'{name}.png'
    clean_shot(path)
    return str(path)


def rgb(png, crop):
    """The (r, g, b) pixels of `crop` (x, y, w, h in window pixels) of a screenshot, via ffmpeg."""
    x, y, w, h = crop
    raw = subprocess.run(['ffmpeg', '-loglevel', 'error', '-i', png, '-vf', f'crop={w}:{h}:{x}:{y}', '-f', 'rawvideo',
                          '-pix_fmt', 'rgb24', '-'], capture_output=True, check=True).stdout
    return [tuple(raw[i:i + 3]) for i in range(0, len(raw), 3)]


def blue(pixels):
    """How many pixels are clearly blue (water's tint), not grey."""
    return sum(1 for r, g, b in pixels if b > r + 40 and b > g + 10)


def e3_water_crumbs():
    arena(X0, Z0)
    cmd('gamemode spectator')
    ctl('tp', X0 + 6.5, Y + 4, Z0 + 4.5)
    time.sleep(0.4)
    ctl('look-at', X0 + 6.5, Y, Z0 + 6.5)
    time.sleep(0.8)
    # Water crumbs (west) show on the right of the screen, stone crumbs (east) on the left, both over
    # the grey stone floor (the camera looks south). The HUD
    # goes first: crumbs live 4 to 20 ticks.
    ctl('key', 'f1', 'tap')
    time.sleep(0.5)
    for _ in range(3):
        cmd(f'particle minecraft:block{{block_state:"minecraft:water"}} {X0 + 5.5} {Y + 0.5} {Z0 + 6.5} '
            f'0.4 0.2 0.4 0 400 force')
        cmd(f'particle minecraft:block{{block_state:"minecraft:stone"}} {X0 + 7.5} {Y + 0.5} {Z0 + 6.5} '
            f'0.4 0.2 0.4 0 400 force')
    SHOTS.mkdir(parents=True, exist_ok=True)
    p = str(SHOTS / 'water_crumbs.png')
    ctl('screenshot', p)
    ctl('key', 'f1', 'tap')
    # The two bursts touch near x 640: each crop stops short of it.
    water, stone = blue(rgb(p, (670, 120, 330, 480))), blue(rgb(p, (280, 120, 330, 480)))
    cmd('gamemode creative')
    return [('water crumbs are blue (biome water colour)', water >= 200, f'blue pixels {water}'),
            ('stone crumbs beside them stay grey', stone < max(50, water // 20), f'blue pixels {stone} (water {water})')]


def e3_basin_water():
    x, z = X0, Z0 + 20
    f5.fresh(x, z)
    bx, bz = x + 4, z + 4
    cmd(f'setblock {bx} {Y} {bz} create:basin')
    f5.survival()
    f5.pour(bx, Y, bz, 'minecraft:water_bucket')
    data = nbt(bx, Y, bz, 'Fluids')
    # Standing on the stone north of the basin (where the pour left the player), looking into it.
    cmd(f'tp @s {bx + 0.5} {Y + 1} {bz - 0.5}')
    time.sleep(0.4)
    ctl('look-at', bx + 0.5, Y + 0.5, bz + 0.5)
    time.sleep(0.5)
    wait_ticks(10)
    soon = shot('basin_water_10t')
    wait_ticks(50)
    later = shot('basin_water_60t')
    cmd('gamemode creative')
    # The basin's opening fills the middle of the screen from this spot.
    crop = (340, 160, 600, 400)
    a, b = blue(rgb(soon, crop)), blue(rgb(later, crop))
    return [('a bucket of water went in', 'water' in data, data[:120]),
            ('the water shows in the basin 10 ticks after the pour', a >= 1500, f'blue pixels {a} ({soon})'),
            ('and still 60 ticks after', b >= 1500, f'blue pixels {b} ({later})')]


CHECKS = {
    'e3_water_crumbs': e3_water_crumbs,
    'e3_basin_water': e3_basin_water,
}
