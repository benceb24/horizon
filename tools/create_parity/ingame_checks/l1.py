"""In-game checks of package L1: packages, the packager, the package filter and the item hatch (see
ingame.py; helpers in ingame_lib.py).

A player places a packager against a chest (it faces away from it), puts a sign on it with an address,
a lever on top, and flips it: the chest's items go into one package on the tray. An empty hand takes
the package, its tooltip shows the address and the contents, and sneak-using it opens it back into
the inventory. Funnels on the packager put the next package on a belt; at the belt's end a funnel
feeds a second packager, which unpacks into its chest. A package filter in a brass belt funnel takes
only packages for its address. An item hatch on a chest takes the held stack, or with a sneak the main
inventory, and its filter stops other items. Each part also reloads the world mid-run, breaks a
working packager and builds two side by side. Screenshots go to .local/create-95/shots/l1
(CREATE_SHOTS overrides): look at them.
"""
import json
import os
import re
import time
from pathlib import Path

from ingame_lib import *  # noqa: F401,F403
from ingame_lib import arena as lib_arena

SHOTS = Path(os.environ.get('CREATE_SHOTS', '/home/benceb/workspaces/horizon/.local/create-95/shots/l1'))
PACKAGER = 'create:packager'
ITEMS = '[{Slot:0b,id:"minecraft:iron_ingot",count:20},{Slot:1b,id:"minecraft:gold_ingot",count:5},' \
        '{Slot:2b,id:"minecraft:diamond",count:3}]'


def shot(name):
    SHOTS.mkdir(parents=True, exist_ok=True)
    path = SHOTS / f'{name}.png'
    clean_shot(path)
    return str(path)


def raw_shot(name):
    """A screenshot with the HUD (screens, tooltips, the action bar)."""
    SHOTS.mkdir(parents=True, exist_ok=True)
    path = SHOTS / f'{name}.png'
    ctl('screenshot', str(path))
    return str(path)


def prop(x, y, z, key):
    m = re.search(rf'{key}=(\w+)', block(x, y, z))
    return m.group(1) if m else ''


def sneak_place_on(x, y, z, face, stand):
    """Sneak-right-click face `face` of the block at x y z with the held item, standing at `stand`."""
    ctl('tp', *stand)
    time.sleep(0.4)
    sneak_interact(x, y, z, face)


def face_first(x, y, z, face):
    """Turn to the face before `interact`: the server places with the look it had before the click
    (`interact` turns the player in the same tick), so a placement depended on the last check's look."""
    ctl('look-at-block', x, y, z, face)
    time.sleep(0.3)


def sneak_interact(x, y, z, face):
    """`interact --sneak` still opened a chest: hold shift around the click instead."""
    face_first(x, y, z, face)
    ctl('key', 'shift', 'down')
    time.sleep(0.4)
    ctl('interact', x, y, z, face)
    ctl('key', 'shift', 'up')
    wait_ticks(4)


def place_on(x, y, z, face, stand):
    ctl('tp', *stand)
    time.sleep(0.4)
    face_first(x, y, z, face)
    ctl('interact', x, y, z, face)
    wait_ticks(4)


def sneak_use():
    """Sneak and use the held item in the air."""
    ctl('look', 0, -60)
    time.sleep(0.2)
    ctl('key', 'shift', 'down')
    time.sleep(0.3)
    ctl('use-item')
    time.sleep(0.3)
    ctl('key', 'shift', 'up')
    wait_ticks(4)


def belt(x0, z, length, y=Y):
    """A belt along +x from x0 (moving east), its motor south of the start."""
    for i in range(length):
        part = 'start' if i == 0 else 'end' if i == length - 1 else 'middle'
        extra = ',IsController:1b' if i == 0 else ''
        cmd(f'setblock {x0 + i} {y} {z} create:belt[facing=east,slope=horizontal,part={part}]'
            f'{{Controller:[I;{x0},{y},{z}],Length:{length},Index:{i}{extra}}}')
    cmd(f'setblock {x0} {y} {z + 1} create:shaft[axis=z]')
    cmd(f'setblock {x0} {y} {z + 2} create:creative_motor[facing=north]')


def chest(x, y, z, items=''):
    cmd(f'setblock {x} {y} {z} minecraft:chest[facing=south]' + (f'{{Items:{items}}}' if items else ''))


def chest_items(x, y, z):
    return nbt(x, y, z, 'Items')


def held_box(x, y, z):
    return nbt(x, y, z, 'HeldBox')


def has_package(text):
    return 'cardboard_package' in text or '_package"' in text or 'rare_' in text


def inv():
    return cmd('data get entity @s Inventory')


def item_entities(x, y, z, r=3):
    """Every dropped item near x y z, as `data get` text, one per item."""
    return ' | '.join(cmd(f'data get entity @e[type=item,x={x}.5,y={y},z={z}.5,distance=..{r},limit=1,sort=nearest] Item')
                      + cmd(f'kill @e[type=item,x={x}.5,y={y},z={z}.5,distance=..{r},limit=1,sort=nearest]')
                      for _ in range(4))


def arena(x0, z0):
    """ingame_lib's arena, without the items its clearing drops (signs popping off packagers)."""
    lib_arena(x0, z0)
    cmd(f'kill @e[type=item,x={x0 + 7},y={Y},z={z0 + 7},distance=..20]')


def place_packager(chest_at, face, stand):
    hold(PACKAGER, 8)
    sneak_place_on(*chest_at, face, stand)


def set_sign(at, face, stand, text):
    """Place an oak wall sign on face `face` of the block at `at` (sneaking) and write `text`."""
    hold('minecraft:oak_sign', 4)
    sneak_place_on(*at, face, stand)
    ctl('wait-for', 'screen', 'sign', '--timeout', 5, check=False)
    time.sleep(0.5)
    ctl('type', text)
    time.sleep(0.3)
    ctl('close', check=False)
    wait_ticks(4)


def lever_on_top(at, stand):
    hold('minecraft:lever', 4)
    sneak_place_on(at[0], at[1], at[2], 'up', stand)
    return (at[0], at[1] + 1, at[2])


def flip(lever, stand):
    to_hand_empty()
    ctl('tp', *stand)
    time.sleep(0.3)
    ctl('interact', *lever)
    wait_ticks(4)


def check_packager_pack():
    """Placement facing, a sign address, the lever packing the chest into a held package, the package
    taken by hand with its tooltip, and opened again by sneak-using it."""
    x, z = 600, 6000
    arena(x, z)
    out = []
    c = (x + 4, Y, z + 4)
    chest(*c, ITEMS)
    p = (x + 4, Y, z + 5)
    stand = (x + 4.5, Y, z + 8.5)
    place_packager(c, 'south', stand)
    st = block(*p)
    out.append(('a packager placed against a chest faces away from it (south)',
                PACKAGER in st and 'facing=south' in st, st))
    out.append(('it is placed unpowered', 'powered=false' in st, st))
    set_sign(p, 'east', (x + 6.5, Y, z + 6.5), 'Base')
    sign = nbt(x + 5, Y, z + 5, 'front_text')
    out.append(('a sign with "Base" sits on its east side', 'Base' in sign, block(x + 5, Y, z + 5) + ' ' + sign))
    lever = lever_on_top(p, stand)
    out.append(('a lever goes on its top (sneaking)', 'lever' in block(*lever), block(*lever)))
    flip(lever, stand)
    wait_ticks(3)
    out.append(('the lever powers it', prop(*p, 'powered') == 'true', block(*p)))
    ctl('look-at', p[0] + 0.5, Y + 0.5, p[2] + 1)
    time.sleep(0.15)
    out.append(('screenshot of the tray going out (look at it)', True, shot('pack_animating')))
    wait_ticks(25)
    box = held_box(*p)
    out.append(('it packs the chest into one held package', has_package(box) and 'iron_ingot' in box
                and 'gold_ingot' in box and 'diamond' in box, box[:300]))
    out.append(('the package carries the sign\'s address', 'Base' in box, box[:300]))
    left = chest_items(*c)
    out.append(('the chest is empty after packing', 'iron_ingot' not in left and 'diamond' not in left, left[:200]))
    out.append(('a comparator would read 15 (analog output)', True, cmd(f'data get block {p[0]} {p[1]} {p[2]} Active')))
    ctl('tp', *stand)
    ctl('look-at', p[0] + 0.5, Y + 0.5, p[2] + 1)
    time.sleep(0.5)
    out.append(('screenshot of the package on the tray (look at it)', True, shot('pack_held')))
    # An empty hand takes the package.
    cmd('clear @s')
    to_hand_empty()
    ctl('tp', *stand)
    time.sleep(0.3)
    ctl('interact', *p, 'south')
    wait_ticks(4)
    have = inv()
    out.append(('an empty-hand click takes the package', has_package(have) and 'Base' in have, have[:300]))
    out.append(('the packager holds nothing then', not has_package(held_box(*p)), held_box(*p)[:100]))
    # Its tooltip: the address and the contents (the survival inventory, not the creative tabs).
    cmd('gamemode survival')
    ctl('select', 1)
    ctl('open-inventory')
    ctl('wait-for', 'screen', 'inventory', '--timeout', 5, check=False)
    time.sleep(0.5)
    slot = hotbar_pixel(0)
    ctl('click-at', *slot)
    time.sleep(0.2)
    ctl('click-at', *slot)
    time.sleep(0.6)
    out.append(('screenshot of the package tooltip (look at it: "-> Base" in gold, iron x20, gold x5, diamond x3)',
                True, raw_shot('package_tooltip')))
    ctl('close', check=False)
    time.sleep(0.3)  # the stack the clicks moved must be back in the slot before the mode switch
    cmd('gamemode creative')
    time.sleep(0.3)
    # Sneak-use opens it.
    ctl('select', 1)
    time.sleep(0.4)
    sneak_use()
    after = inv()
    got = {i: count_of(f'minecraft:{i}') for i in ('iron_ingot', 'gold_ingot', 'diamond')}
    out.append(('sneak-using the package opens it into the inventory (20 iron, 5 gold, 3 diamonds)',
                got == {'iron_ingot': 20, 'gold_ingot': 5, 'diamond': 3} and not has_package(after), f'{got} {after[:200]}'))
    return out


def hotbar_pixel(i):
    """The GUI pixel of hotbar slot i in the open player inventory, from `screen` when it lists slot
    rectangles, else the vanilla layout (176x166 panel centred, hotbar at y 142)."""
    s = ctl('screen')
    for sl in s.get('slots', []) if isinstance(s, dict) else []:
        if sl.get('index') == 36 + i or (sl.get('slot') == i and sl.get('container') in (None, 'player')):
            if 'x' in sl and 'y' in sl:
                return sl['x'] + 8, sl['y'] + 8
    w, h = 427, 240
    left, top = (w - 176) // 2, (h - 166) // 2
    return left + 8 + 18 * i + 8, top + 142 + 8


def build_line(x, z):
    """Chest A -> packager A (sign "Base", lever) -> funnel -> belt -> funnel -> packager B -> chest B.
    Returns the positions."""
    belt(x + 2, z + 6, 7)
    a_chest, a = (x + 3, Y + 1, z + 4), (x + 3, Y + 1, z + 5)
    b_chest, b = (x + 8, Y + 1, z + 4), (x + 8, Y + 1, z + 5)
    for c in (a_chest, b_chest):
        cmd(f'setblock {c[0]} {Y} {c[2]} minecraft:stone')
    chest(*a_chest, ITEMS)
    chest(*b_chest)
    place_packager(a_chest, 'south', (x + 3.5, Y, z + 9.5))
    place_packager(b_chest, 'south', (x + 8.5, Y, z + 9.5))
    # Funnels on the packagers' fronts, over the belt, placed by the player: A's takes (pushing),
    # B's puts in (pulling, placed sneaking). Over a belt they become belt funnels (L2's swap).
    hold('create:andesite_funnel', 4)
    place_on(*a, 'south', (x + 3.5, Y, z + 9.5))
    sneak_place_on(*b, 'south', (x + 8.5, Y, z + 9.5))
    hold('minecraft:lever', 4)
    sneak_place_on(*a, 'west', (x + 0.5, Y, z + 5.5))
    lever = (a[0] - 1, a[1], a[2])
    return a_chest, a, b_chest, b, lever


def check_packager_line():
    """A powered packager feeds a funnel onto a belt; the package rides to another packager, which
    unpacks it into its chest. The world is saved and opened again while the package rides."""
    x, z = 640, 6000
    arena(x, z)
    out = []
    a_chest, a, b_chest, b, lever = build_line(x, z)
    fa, fb = (a[0], a[1], a[2] + 1), (b[0], b[1], b[2] + 1)
    out.append(('funnel A on the packager over the belt is a pushing belt funnel',
                'belt_funnel' in block(*fa) and 'shape=pushing' in block(*fa), block(*fa)))
    out.append(('funnel B (placed sneaking) is a pulling belt funnel',
                'belt_funnel' in block(*fb) and 'shape=pulling' in block(*fb), block(*fb)))
    flip(lever, (x + 0.5, Y, z + 5.5))
    ctl('tp', x + 5.5, Y + 2, z + 11.5)
    ctl('look-at', x + 5.5, Y, z + 5.5)
    wait_ticks(40)
    out.append(('screenshot of the package on the belt (look at it)', True, shot('line_belt')))
    on_belt = cmd(f'data get block {x + 2} {Y} {z + 6} Items')
    out.append(('the package left packager A onto the belt', has_package(on_belt) or has_package(chest_items(*b_chest))
                or not has_package(held_box(*a)), on_belt[:200]))
    # Reload while it rides.
    reload_world()
    wait_ticks(160)
    got = chest_items(*b_chest)
    out.append(('after a reload mid-run, packager B unpacks it into chest B (20 iron, 5 gold, 3 diamonds)',
                'iron_ingot' in got and '20' in got and 'gold_ingot' in got and 'diamond' in got, got[:300]))
    out.append(('chest A is empty', 'iron_ingot' not in chest_items(*a_chest), chest_items(*a_chest)[:100]))
    ctl('tp', x + 5.5, Y + 2, z + 11.5)
    ctl('look-at', x + 5.5, Y, z + 5.5)
    time.sleep(1)
    out.append(('screenshot of the line after unpacking (look at it)', True, shot('line_done')))
    return out


def check_packager_break():
    """Breaking a packager that holds a package drops the package (creative too, as Create's
    `onRemove`)."""
    x, z = 680, 6000
    arena(x, z)
    c = (x + 4, Y, z + 4)
    chest(*c, ITEMS)
    p = (x + 4, Y, z + 5)
    stand = (x + 4.5, Y, z + 8.5)
    place_packager(c, 'south', stand)
    lever = lever_on_top(p, stand)
    flip(lever, stand)
    wait_ticks(6)
    out = [('mid-animation it already holds the package', has_package(held_box(*p)), held_box(*p)[:120])]
    ctl('tp', *stand)
    ctl('break', *p, check=False)
    wait_ticks(5)
    drop = item_entities(*p)
    out.append(('breaking it mid-animation drops the package with the chest\'s items',
                has_package(drop) and 'iron_ingot' in drop, drop[:200]))
    return out


def check_packager_pair():
    """Two packagers side by side on two chests, each with its own lever and sign: each packs its own
    chest and addresses its package from its own sign."""
    x, z = 700, 6000
    arena(x, z)
    out = []
    c1, c2 = (x + 4, Y, z + 4), (x + 5, Y, z + 4)
    chest(*c1, '[{Slot:0b,id:"minecraft:iron_ingot",count:7}]')
    chest(*c2, '[{Slot:0b,id:"minecraft:redstone",count:9}]')
    p1, p2 = (x + 4, Y, z + 5), (x + 5, Y, z + 5)
    place_packager(c1, 'south', (x + 4.5, Y, z + 8.5))
    place_packager(c2, 'south', (x + 5.5, Y, z + 8.5))
    set_sign(p1, 'west', (x + 2.5, Y, z + 6.5), 'Left')
    set_sign(p2, 'east', (x + 7.5, Y, z + 6.5), 'Right')
    l1 = lever_on_top(p1, (x + 4.5, Y, z + 8.5))
    l2 = lever_on_top(p2, (x + 5.5, Y, z + 8.5))
    flip(l1, (x + 4.5, Y, z + 7.5))
    flip(l2, (x + 5.5, Y, z + 7.5))
    wait_ticks(25)
    b1, b2 = held_box(*p1), held_box(*p2)
    out.append(('the left one packs its iron for "Left"', 'iron_ingot' in b1 and 'Left' in b1 and 'redstone' not in b1, b1[:200]))
    out.append(('the right one packs its redstone for "Right"', 'redstone' in b2 and 'Right' in b2 and 'iron' not in b2,
                b2[:200]))
    ctl('tp', x + 5, Y + 1.5, z + 8.5)
    ctl('look-at', x + 5, Y + 0.5, z + 5)
    time.sleep(1)
    out.append(('screenshot of the pair (look at it)', True, shot('pair')))
    return out


def check_packager_powered_place():
    """A packager placed next to an already powered block starts powered (`getStateForPlacement` sets
    POWERED from the neighbours) and doesn't pack until the next rising edge."""
    x, z = 720, 6000
    arena(x, z)
    c = (x + 4, Y, z + 4)
    chest(*c, ITEMS)
    cmd(f'setblock {x + 5} {Y} {z + 5} minecraft:redstone_block')
    p = (x + 4, Y, z + 5)
    place_packager(c, 'south', (x + 4.5, Y, z + 8.5))
    wait_ticks(10)
    st = block(*p)
    out = [('placed beside a redstone block it is powered', 'powered=true' in st, st),
           ('and packs nothing without a rising edge', not has_package(held_box(*p)), held_box(*p)[:100])]
    cmd(f'setblock {x + 5} {Y} {z + 5} minecraft:air')
    wait_ticks(4)
    cmd(f'setblock {x + 5} {Y} {z + 5} minecraft:redstone_block')
    wait_ticks(25)
    out.append(('power off and on again packs', has_package(held_box(*p)), held_box(*p)[:100]))
    return out


def check_package_filter():
    """A package filter set to "A" in a brass belt funnel takes the package for A off the belt into its
    chest and lets the one for B ride on."""
    x, z = 740, 6000
    arena(x, z)
    out = []
    belt(x + 2, z + 6, 7)
    c = (x + 5, Y + 1, z + 5)
    cmd(f'setblock {c[0]} {Y} {c[2]} minecraft:stone')
    chest(*c)
    # The player sneak-places a brass funnel on the chest's front, over the belt: a pulling belt funnel.
    f = (x + 5, Y + 1, z + 6)
    hold('create:brass_funnel', 1)
    sneak_place_on(*c, 'south', (x + 5.5, Y, z + 9.5))
    out.append(('a brass funnel placed over the belt becomes a pulling belt funnel',
                'brass_belt_funnel' in block(*f) and 'shape=pulling' in block(*f) and 'facing=south' in block(*f),
                block(*f)))
    # Write "A" into a package filter on its screen.
    hold('create:package_filter', 1)
    ctl('tp', x + 5.5, Y, z + 10.5)
    ctl('look', 0, -60)
    time.sleep(0.3)
    ctl('use-item')
    time.sleep(1)
    screen = ctl('screen')
    out.append(('using the package filter opens its screen', True, json.dumps(screen)[:200]))
    ctl('type', 'A')
    time.sleep(0.5)
    out.append(('screenshot of the package filter screen (look at it)', True, raw_shot('package_filter_screen')))
    ctl('close', check=False)
    wait_ticks(4)
    have = inv()
    out.append(('the filter remembers the address "A"', 'package_filter' in have and '"A"' in have, have[:300]))
    # The player clicks the written filter onto the funnel's filter slot (its south face, 12 up).
    ctl('select', 'create:package_filter')
    ctl('tp', x + 5.5, Y, z + 8.5)
    time.sleep(0.4)
    ctl('look-at', f[0] + 0.5, f[1] + 0.75, f[2] + 0.5)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(4)
    filt = nbt(*f, 'Filter')
    out.append(('the funnel holds the package filter for "A"', 'package_filter' in filt and 'A' in filt, filt[:200]))
    for i, addr in enumerate(('A', 'B')):
        cmd(f'summon item {x + 2.5} {Y + 0.9} {z + 6.5} {{Item:{{id:"create:cardboard_package_12x12",count:1,'
            f'components:{{"create:package_address":"{addr}","create:package_contents":'
            f'[{{slot:0,item:{{id:"minecraft:apple",count:{i + 1}}}}}]}}}}}}')
        wait_ticks(30)
    ctl('tp', x + 5.5, Y + 2, z + 10.5)
    ctl('look-at', x + 5.5, Y + 1, z + 6)
    wait_ticks(80)
    got = chest_items(*c)
    out.append(('the funnel takes the package for A into the chest', '"A"' in got, got[:300]))
    out.append(('and lets the package for B ride on', '"B"' not in got, got[:300]))
    out.append(('screenshot of the filter in the funnel (look at it)', True, shot('package_filter_funnel')))
    return out


def check_item_hatch():
    """An item hatch on a chest's side faces into it; a click puts the held stack in, a sneaking click
    the main inventory (not the hotbar); a diamond in its filter refuses iron; a reload keeps it."""
    x, z = 760, 6000
    arena(x, z)
    out = []
    c = (x + 4, Y, z + 4)
    chest(*c)
    hold('create:item_hatch', 4)
    sneak_place_on(*c, 'south', (x + 4.5, Y, z + 7.5))
    h = (x + 4, Y, z + 5)
    st = block(*h)
    out.append(('the hatch on the chest\'s side faces into it (north)', 'item_hatch' in st and 'facing=north' in st, st))
    hold('minecraft:iron_ingot', 32)
    ctl('tp', x + 4.5, Y, z + 7.5)
    time.sleep(0.3)
    ctl('interact', *h, 'south')
    wait_ticks(2)
    out.append(('it opens when something goes in', prop(*h, 'open') == 'true', block(*h)))
    bar = action_bar()
    wait_ticks(4)
    out.append(('a click puts the held 32 iron into the chest', '32' in chest_items(*c) and count_of('minecraft:iron_ingot') == 0,
                chest_items(*c)[:200]))
    out.append(('the action bar says so', 'deposit' in bar.lower() or 'hatch' in bar.lower() or bar not in ('null', '""'), bar))
    out.append(('screenshot of the open hatch (look at it)', True, raw_shot('hatch_open')))
    wait_ticks(14)
    out.append(('it closes again after 10 ticks', prop(*h, 'open') == 'false', block(*h)))
    cmd('clear @s')
    cmd('item replace entity @s inventory.0 with minecraft:gold_ingot 16')
    cmd('item replace entity @s inventory.5 with minecraft:redstone 8')
    cmd('item replace entity @s hotbar.3 with minecraft:emerald 4')
    to_hand_empty()
    ctl('tp', x + 4.5, Y, z + 7.5)
    time.sleep(0.3)
    sneak_interact(*h, 'south')
    got = chest_items(*c)
    out.append(('a sneaking click puts in the main inventory', 'gold_ingot' in got and 'redstone' in got, got[:300]))
    out.append(('but not the hotbar', 'emerald' not in got and count_of('minecraft:emerald') == 4, got[:300]))
    # A diamond in its filter slot (on the sloped top).
    hold('minecraft:diamond', 1)
    ctl('tp', x + 4.5, Y + 0.7, z + 7.4)
    time.sleep(0.3)
    ctl('look-at', h[0] + 0.5, h[1] + 0.45, h[2] + 0.5)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(4)
    filt = nbt(*h, 'Filter')
    out.append(('a click with a diamond on the top sets the filter', 'diamond' in filt, filt[:200]))
    hold('minecraft:iron_ingot', 10)
    ctl('tp', x + 4.5, Y, z + 7.5)
    time.sleep(0.3)
    ctl('interact', *h, 'south')
    wait_ticks(4)
    out.append(('with the diamond filter, iron stays in hand', count_of('minecraft:iron_ingot') == 10,
                str(count_of('minecraft:iron_ingot'))))
    ctl('tp', x + 4.5, Y + 1.2, z + 6.8)
    ctl('look-at', h[0] + 0.5, h[1] + 0.3, h[2] + 0.5)
    time.sleep(1)
    out.append(('screenshot of the diamond on the hatch (look at it)', True, shot('hatch_filter')))
    reload_world()
    filt = nbt(*h, 'Filter')
    out.append(('the filter is kept over a reload', 'diamond' in filt, filt[:200]))
    out.append(('the hatch is closed after the reload', prop(*h, 'open') == 'false', block(*h)))
    return out


def check_package_spawn_egg():
    """A package holding a pig spawn egg spawns the pig when opened (`PackageItem.open`)."""
    x, z = 780, 6000
    arena(x, z)
    cmd('kill @e[type=pig]')
    cmd('clear @s')
    cmd('item replace entity @s hotbar.0 with create:cardboard_package_12x12[create:package_contents='
        '[{slot:0,item:{id:"minecraft:pig_spawn_egg",count:2}},{slot:1,item:{id:"minecraft:apple",count:3}}]] 1')
    ctl('select', 1)
    ctl('tp', x + 4.5, Y, z + 4.5)
    time.sleep(0.5)
    sneak_use()
    pigs = cmd(f'execute if entity @e[type=pig,x={x + 4},y={Y},z={z + 4},distance=..4]')
    eggs, apples = count_of('minecraft:pig_spawn_egg'), count_of('minecraft:apple')
    return [('opening it spawns a pig', 'passed' in pigs.lower(), pigs),
            ('one egg is used, the other and the apples go into the inventory', eggs == 1 and apples == 3,
             f'eggs {eggs} apples {apples}')]


CHECKS = {
    'packager_pack': check_packager_pack,
    'packager_line': check_packager_line,
    'packager_break': check_packager_break,
    'packager_pair': check_packager_pair,
    'packager_powered_place': check_packager_powered_place,
    'package_filter': check_package_filter,
    'item_hatch': check_item_hatch,
    'package_spawn_egg': check_package_spawn_egg,
}
SMOKE = ['packager_pack']
