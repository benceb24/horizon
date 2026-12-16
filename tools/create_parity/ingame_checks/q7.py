"""In-game checks of package Q7: saved cannon shots, the wand of symmetry, the crafting blueprint
(see ingame.py; helpers in ingame_lib.py). Area: x 0-400, z 26000.

- `q7_cannon_save`: with the world's ticks frozen, a survival player fires a potato at a pig; the
  game is saved and quit with the potato in the air, opened again, and the potato flies on and
  takes 5 from the pig.
- `q7_wand_wall`: a survival player puts the wand's mirror down facing north and builds a small
  wall south of it: each block comes up mirrored north of it and costs two dirt.
- `q7_wand_break`: breaking a block of that wall breaks its mirrored copy, whose drop lands where
  the player broke theirs.
- `q7_wand_screen`: sneak-use opens the wand's screen; the wheel on the mirror field picks
  "Rectangular", the confirm button closes it, and the next block placed comes up four times.
- `q7_blueprint`: a blueprint is hung on a wall, its recipe set to sticks in its screen; a click
  crafts sticks from the inventory, and the recipe survives a save and reload.

Screenshots go to .local/create-95/shots/q7 (CREATE_SHOTS overrides).
"""
import os
import re
import time
from pathlib import Path

from ingame_lib import *  # noqa: F401,F403

SHOTS = Path(os.environ.get('CREATE_SHOTS', '/home/benceb/workspaces/horizon/.local/create-95/shots/q7'))
Z = 26000


def shot(name):
    SHOTS.mkdir(parents=True, exist_ok=True)
    path = SHOTS / f'{name}.png'
    clean_shot(path)
    return str(path)


def num(text, default=None):
    m = re.search(r'(-?\d+(?:\.\d+)?)[fdbsL]?\s*$', text.strip())
    return float(m.group(1)) if m else default


def health(selector):
    return num(cmd(f'data get entity {selector} Health'))


def flying_potatoes():
    out = cmd('execute if entity @e[tag=create_potato_projectile]')
    m = re.search(r'Count: (\d+)|(\d+)', out)
    return int(next(g for g in m.groups() if g)) if m else 0


def check_cannon_save():
    x = 0
    arena(x, Z)
    out = []
    cmd('kill @e[type=!player,distance=..40]')
    cmd('gamemode survival')
    cmd('clear @s')
    cmd(f'summon minecraft:pig {x + 4.5} {Y} {Z + 8.5} {{NoAI:1b,PersistenceRequired:1b,Tags:["q7pig"]}}')
    cmd('item replace entity @s hotbar.0 with create:potato_cannon')
    cmd('item replace entity @s hotbar.1 with minecraft:potato 16')
    ctl('select', 1)
    cmd(f'tp @s {x + 4.5} {Y} {Z + 0.5} 0 0')
    time.sleep(1.0)
    before = health('@e[tag=q7pig,limit=1]')
    cmd('tick freeze')
    time.sleep(0.3)
    ctl('look-at', x + 4.5, Y + 0.8, Z + 8.5)  # the pig's back, as the shot drops on the way
    time.sleep(0.4)
    ctl('mouse', 'right', 'click')
    time.sleep(1.0)
    in_air = flying_potatoes()
    out.append(('frozen: the potato hangs in the air', in_air >= 1 and health('@e[tag=q7pig,limit=1]') == before,
                f'projectiles {in_air}, pig {health("@e[tag=q7pig,limit=1]")}'))
    shot('cannon_frozen')
    # Save and quit with it in flight, then open the world again (the freeze isn't saved).
    # The file is read on the title screen: the game writes it every tick while a shot flies, and a
    # read during a write found it empty.
    ctl('pause')
    time.sleep(0.5)
    ctl('click-button', 'Save and Quit to Title')
    ctl('wait-for', 'screen', 'title', '--timeout', 60, check=False)
    time.sleep(2)
    dat = WORK / 'game/saves/ingame/horizon-mod-data/create/potato_projectiles.dat'
    size = dat.stat().st_size if dat.exists() else 0
    ctl('open', 'ingame')
    ctl('wait-ready', 120)
    time.sleep(2)
    out.append(("the world's potato_projectiles.dat lists a shot", size > 60, f'{size} bytes'))
    cmd('tick unfreeze')
    time.sleep(3.0)
    after = health('@e[tag=q7pig,limit=1]')
    out.append(('after the reload the potato flies on and takes 5 from the pig', before == 10 and after == 5,
                f'{before} -> {after}'))
    out.append(('no projectile is left over', flying_potatoes() == 0, str(flying_potatoes())))
    cmd('kill @e[tag=q7pig]')
    cmd('gamemode creative')
    return out


def wand_setup(x):
    """A survival player with the wand in slot 1 and 64 dirt in slot 2, the wand's mirror on the
    floor at (x+5, Y, Z+5), placed facing north (a plane across z)."""
    arena(x, Z)
    cmd('kill @e[type=item,distance=..40]')
    cmd('gamemode survival')
    cmd('clear @s')
    cmd('item replace entity @s hotbar.0 with create:wand_of_symmetry')
    cmd('item replace entity @s hotbar.1 with minecraft:dirt 64')
    ctl('select', 1)
    cmd(f'tp @s {x + 5.5} {Y} {Z + 9.5} 180 30')
    time.sleep(1.0)
    ctl('look-at-block', x + 5, Y - 1, Z + 5, 'up')
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    time.sleep(0.5)
    return cmd('data get entity @s Inventory[0].components')


WALL = [(4, 0), (5, 0), (6, 0), (5, 1), (4, 1)]  # (dx, dy) of the blocks at z+7, all below the eye


def check_wand_wall():
    x = 100
    out = []
    wand = wand_setup(x)
    out.append(('a click on the floor puts the mirror there, on, across z',
                '"create:symmetry_wand_enable": 1b' in wand and 'plane' in wand and 'orientation_index: 0' in wand,
                wand))
    ctl('select', 2)
    time.sleep(0.5)
    placed = 0
    for dx, dy in WALL:
        before = count_of('minecraft:dirt')
        ctl('place', x + dx, Y + dy, Z + 7)
        time.sleep(0.6)
        if 'dirt' in block(x + dx, Y + dy, Z + 7):
            placed += 1
            spent = before - count_of('minecraft:dirt')
            copy = block(x + dx, Y + dy, Z + 3)
            out.append((f'block at +{dx},+{dy}: a copy north of the mirror, two dirt spent', 'dirt' in copy and spent == 2,
                        f'copy {copy}, spent {spent}'))
        else:
            out.append((f'block at +{dx},+{dy} placed', False, block(x + dx, Y + dy, Z + 7)))
    out.append(('the wall cost two dirt a block', count_of('minecraft:dirt') == 64 - 2 * placed,
                f'{count_of("minecraft:dirt")} left after {placed}'))
    cmd(f'tp @s {x + 9.5} {Y + 2} {Z + 5.5} 90 20')
    time.sleep(0.5)
    ctl('look-at', x + 5.5, Y + 1.0, Z + 5.5)
    time.sleep(1.0)
    shot('wand_wall')
    cmd('gamemode creative')
    return out


def check_wand_break():
    x = 100
    out = []
    # The wall from q7_wand_wall, rebuilt if that check didn't run.
    wand_setup(x)
    for dx, dy in WALL:
        cmd(f'setblock {x + dx} {Y + dy} {Z + 7} minecraft:dirt')
        cmd(f'setblock {x + dx} {Y + dy} {Z + 3} minecraft:dirt')
    ctl('select', 3)  # an empty hand
    cmd(f'tp @s {x + 4.5} {Y} {Z + 9.5} 180 30')
    time.sleep(0.6)
    ctl('break', x + 4, Y, Z + 7, '--timeout', 10)
    time.sleep(0.6)
    out.append(('breaking a wall block breaks its copy too',
                'air' in block(x + 4, Y, Z + 7) and 'air' in block(x + 4, Y, Z + 3),
                f'{block(x + 4, Y, Z + 7)} / {block(x + 4, Y, Z + 3)}'))
    # Both drops land where the player broke theirs (`Block.dropResources` at the broken block's
    # position): none by the copy, two by the player's block.
    time.sleep(0.5)
    near_copy = cmd(f'execute if entity @e[type=item,x={x + 4},y={Y},z={Z + 3},dx=1,dy=1,dz=1]')
    near_own = cmd(f'execute if entity @e[type=item,x={x + 3},y={Y - 1},z={Z + 6},dx=3,dy=3,dz=3]')
    cmd(f'tp @s {x + 4.5} {Y} {Z + 7.5} 180 30')
    time.sleep(1.5)
    got = count_of('minecraft:dirt')
    out.append(("both drops lie at the player's block, none by the copy; the player picks up two",
                'failed' in near_copy.lower() and got == 66,
                f'by copy: {near_copy!r}, by own: {near_own!r}, dirt {got}'))
    cmd(f'tp @s {x + 4.5} {Y} {Z + 9.5} 180 30')
    time.sleep(0.5)
    ctl('break', x + 5, Y + 1, Z + 7, '--timeout', 10)
    time.sleep(0.6)
    out.append(('a second break mirrors too', 'air' in block(x + 5, Y + 1, Z + 3), block(x + 5, Y + 1, Z + 3)))
    cmd('gamemode creative')
    return out


def check_wand_screen():
    x = 200
    out = []
    wand_setup(x)
    ctl('select', 1)
    time.sleep(0.4)
    # Sneak + use in the air opens the screen.
    cmd(f'tp @s {x + 5.5} {Y} {Z + 9.5} 0 -60')
    time.sleep(0.5)
    ctl('key', 'shift', 'down')
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    time.sleep(0.3)
    ctl('key', 'shift', 'up')
    time.sleep(0.8)
    status = ctl('status')
    out.append(('sneak-use opens the wand screen', status.get('screen') not in (None, 'playing'), str(status.get('screen'))))
    SHOTS.mkdir(parents=True, exist_ok=True)
    ctl('screenshot', str(SHOTS / 'wand_screen_plane.png'))
    # The window is 188x101, centred 20 left: at 427x240 its corner is (99, 69). The mirror field
    # is at +45,+21 (109x18); one wheel step down picks the next mirror (selection inputs invert).
    ctl('scroll-at', 99 + 45 + 50, 69 + 21 + 9, -1)
    time.sleep(0.5)
    ctl('screenshot', str(SHOTS / 'wand_screen_rectangular.png'))
    ctl('click-at', 99 + 188 - 33 + 9, 69 + 101 - 24 + 9)
    time.sleep(1.0)
    wand = cmd('data get entity @s Inventory[0].components')
    out.append(('the confirm button closes it and the wand takes a rectangular mirror',
                ctl('status').get('screen') in (None, 'playing') and 'cross_plane' in wand, wand))
    # A block placed now is copied three times (across x, across z, and both).
    ctl('select', 2)
    cmd(f'tp @s {x + 7.5} {Y} {Z + 9.5} 180 30')
    time.sleep(0.6)
    before = count_of('minecraft:dirt')
    ctl('place', x + 7, Y, Z + 7)
    time.sleep(0.8)
    copies = [block(x + 3, Y, Z + 7), block(x + 7, Y, Z + 3), block(x + 3, Y, Z + 3)]
    spent = before - count_of('minecraft:dirt')
    out.append(('a rectangular mirror copies a block to three places (four dirt spent)',
                all('dirt' in c for c in copies) and spent == 4, f'{copies}, spent {spent}'))
    cmd(f'tp @s {x + 5.5} {Y + 3} {Z + 11.5} 180 35')
    time.sleep(0.5)
    ctl('look-at', x + 5.5, Y + 0.5, Z + 5.5)
    time.sleep(0.8)
    shot('wand_rectangular')
    cmd('gamemode creative')
    return out


def blueprint_click(x, sneak=False):
    """A right click on the middle section of the blueprint on the wall at z+3."""
    ctl('look-at', x + 5.5, Y + 1.5, Z + 4.3)
    time.sleep(0.4)
    if sneak:
        ctl('key', 'shift', 'down')
        time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    time.sleep(0.6)
    if sneak:
        ctl('key', 'shift', 'up')
        time.sleep(0.3)


def check_blueprint():
    x = 300
    out = []
    arena(x, Z)
    cmd('kill @e[type=!player,distance=..40]')
    cmd(f'fill {x + 2} {Y} {Z + 3} {x + 8} {Y + 3} {Z + 3} minecraft:stone')
    cmd('gamemode survival')
    cmd('clear @s')
    cmd('item replace entity @s hotbar.0 with create:crafting_blueprint')
    cmd('item replace entity @s hotbar.1 with minecraft:oak_planks 8')
    ctl('select', 1)
    cmd(f'tp @s {x + 5.5} {Y} {Z + 7.5} 180 0')
    time.sleep(1.0)
    # Hung on the wall's south face it takes the largest size that fits: 3x3 round the click.
    ctl('look-at-block', x + 5, Y + 1, Z + 3, 'south')
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    time.sleep(0.8)
    sections = cmd(f'execute if entity @e[type=interaction,tag=create.blueprint,x={x},y={Y - 1},z={Z},dx=10,dy=6,dz=8]')
    out.append(('the blueprint hangs as a 3x3 (nine sections) and leaves the hand',
                'Count: 9' in sections and count_of('create:crafting_blueprint') == 0, sections))
    # A click on an empty section opens its recipe screen.
    blueprint_click(x)
    status = ctl('status')
    out.append(('a click on an empty section opens the recipe screen', status.get('screen') not in (None, 'playing'),
                str(status.get('screen'))))
    # The screen at 427x240: the panel (179x109) at (124, 9), the player's items below from
    # (125, 122); the planks are listed first. Pick them up and put them in the grid's top
    # middle and centre: the recipe is found (4 sticks).
    ctl('click-at', 125 + 8 + 8, 122 + 18 + 8)
    time.sleep(0.3)
    ctl('click-at', 124 + 47 + 8, 9 + 21 + 8)
    time.sleep(0.3)
    ctl('click-at', 124 + 47 + 8, 9 + 39 + 8)
    time.sleep(0.8)
    SHOTS.mkdir(parents=True, exist_ok=True)
    ctl('screenshot', str(SHOTS / 'blueprint_screen.png'))
    ctl('click-at', 124 + 179 - 33 + 9, 9 + 109 - 24 + 9)
    time.sleep(0.8)
    out.append(('the confirm button closes it', ctl('status').get('screen') in (None, 'playing'), str(ctl('status').get('screen'))))
    # A click now crafts from the inventory: two planks for four sticks.
    blueprint_click(x)
    out.append(('a click crafts sticks from the inventory',
                count_of('minecraft:stick') == 4 and count_of('minecraft:oak_planks') == 6,
                f'sticks {count_of("minecraft:stick")}, planks {count_of("minecraft:oak_planks")}'))
    blueprint_click(x, sneak=True)
    out.append(('a sneaking click crafts until the planks run out',
                count_of('minecraft:stick') == 16 and count_of('minecraft:oak_planks') == 0,
                f'sticks {count_of("minecraft:stick")}, planks {count_of("minecraft:oak_planks")}'))
    cmd(f'tp @s {x + 5.5} {Y + 1} {Z + 8.5} 180 10')
    time.sleep(0.5)
    ctl('look-at', x + 5.5, Y + 1.5, Z + 4)
    time.sleep(0.8)
    shot('blueprint_wall')
    # The recipe survives a save and reload.
    reload_world()
    cmd(f'tp @s {x + 5.5} {Y} {Z + 7.5} 180 0')
    cmd('item replace entity @s hotbar.1 with minecraft:oak_planks 2')
    time.sleep(1.0)
    blueprint_click(x)
    out.append(('after a reload the section still crafts sticks', count_of('minecraft:stick') == 20,
                f'sticks {count_of("minecraft:stick")}, planks {count_of("minecraft:oak_planks")}'))
    shot('blueprint_reloaded')
    # The blueprint comes down with its wall (`HangingEntity.tick` checks every 100 ticks) and
    # drops as an item. (A punch would clear the recipe or break it, but the game doesn't record
    # attacks on interactions yet: ENGINE_REQUESTS.md.)
    cmd(f'fill {x + 2} {Y} {Z + 3} {x + 8} {Y + 3} {Z + 3} minecraft:air')
    time.sleep(6.5)
    gone = cmd(f'execute if entity @e[type=interaction,tag=create.blueprint,x={x},y={Y - 1},z={Z},dx=10,dy=6,dz=8]')
    shown = cmd(f'execute if entity @e[type=item_display,tag=create.blueprint,x={x},y={Y - 1},z={Z},dx=10,dy=6,dz=8]')
    dropped = cmd(f'execute if entity @e[type=item,x={x},y={Y - 1},z={Z},dx=10,dy=6,dz=8,nbt={{Item:{{id:"create:crafting_blueprint"}}}}]')
    out.append(('without its wall the blueprint comes down and drops as an item',
                'failed' in gone.lower() and 'failed' in shown.lower() and 'passed' in dropped.lower(),
                f'interactions: {gone!r}, displays: {shown!r}, item: {dropped!r}'))
    cmd('gamemode creative')
    return out


CHECKS = {
    'q7_cannon_save': check_cannon_save,
    'q7_wand_wall': check_wand_wall,
    'q7_wand_break': check_wand_break,
    'q7_wand_screen': check_wand_screen,
    'q7_blueprint': check_blueprint,
}
SMOKE = []
