"""In-game checks of package E4 (engine batch, game build g5; see ingame.py, helpers in ingame_lib.py),
at x 0-2000, z 20000.

- `e4_bearing_containers`: a chest, a hopper, an item vault and a toolbox with items, each on its own
  bearing. Nothing drops when they assemble; after a world reload while they turn, they are put down
  with exactly the items they had, and nothing lies around.
- `e4_linear_chests`: a chest with items on a piston, a rope pulley, a gantry carriage and a minecart
  (cart assembler). Same counts; the piston and pulley go through a reload while assembled.
- `e4_train_chest`: a chest with items on a one-carriage train assembled at a station (T4's way),
  through a reload, then disassembled from the station screen.
- `e4_look_click`: `look-at-block` at once followed by `interact` (and by `mouse right click`) places a
  furnace facing the player, 10 of 10, with no wait: the click waits until the new look is sent.

Create (`Contraption.removeBlocksFromWorld`) calls `removeBlockEntity` before it takes each block, so a
container spills nothing; its items ride in the carried data and come back with the block.
Screenshots go to .local/create-95/shots/e4.
"""
import json
import re
import time
from pathlib import Path

from ingame_lib import *  # noqa: F401,F403

SHOTS = Path('/home/benceb/workspaces/horizon/.local/create-95/shots/e4')
Z0 = 20000

# What each container holds: {item: count}.
LOAD = {'minecraft:diamond': 5, 'minecraft:gold_ingot': 17, 'minecraft:cobblestone': 64}


def shot(name):
    SHOTS.mkdir(parents=True, exist_ok=True)
    path = SHOTS / f'{name}.png'
    clean_shot(path)
    return str(path)


def stacks(text):
    """{item: total count} of the item stacks in a `data get` reply (each stack is an innermost
    `{...}` with an id and a count)."""
    total = {}
    for obj in re.findall(r'\{[^{}]*\}', text):
        m_id = re.search(r'\bid: ?"([^"]+)"', obj)
        m_n = re.search(r'\bcount: ?(\d+)', obj)
        if m_id and m_n:
            total[m_id.group(1)] = total.get(m_id.group(1), 0) + int(m_n.group(1))
    return total


def contents(x, y, z):
    return stacks(nbt(x, y, z))


def fill(x, y, z, step=1):
    """Put LOAD into the container at x y z, one stack per slot (every `step`th slot: a toolbox keeps
    one item per compartment of 4), as `/item replace block` does."""
    for i, (item, n) in enumerate(LOAD.items()):
        cmd(f'item replace block {x} {y} {z} container.{i * step} with {item} {n}')


# A chest as the explore repro set it: its items in the setblock's NBT.
CHEST = ('minecraft:chest[facing=south]{Items:[' + ','.join(
    f'{{Slot:{i}b,id:"{item}",count:{n}}}' for i, (item, n) in enumerate(LOAD.items())) + ']}')


def loose_items(x, y, z, r=8):
    """How many items lie within r of x y z, counted by stack size (each item entity tagged, read
    and untagged in turn)."""
    cmd('tag @e[tag=e4q] remove e4q')
    cmd(f'tag @e[type=item,x={x},y={y},z={z},distance=..{r}] add e4q')
    total = 0
    for _ in range(64):
        t = cmd('data get entity @e[tag=e4q,limit=1] Item')
        c = re.search(r'count: (\d+)', t)
        if 'has the following' not in t or not c:
            break
        total += int(c.group(1))
        cmd('tag @e[tag=e4q,limit=1] remove e4q')
    return total


def sees_items(x, y, z):
    """The item count works: a summoned stack of 3 is seen (then it goes)."""
    cmd(f'summon item {x} {y} {z} {{Item:{{id:"minecraft:stick",count:3}},PickupDelay:32767}}')
    wait_ticks(2)
    n = loose_items(x, y, z, r=3)
    clear_items(x, y, z, r=3)
    return n == 3, f'{n} of 3 summoned sticks seen'


def clear_items(x, y, z, r=12):
    cmd(f'kill @e[type=item,x={x},y={y},z={z},distance=..{r}]')


def found(blocks, name):
    """The first position in `blocks` holding a block whose id has `name`."""
    for p in blocks:
        if name in block(*p):
            return p
    return None


def same(got):
    return got == LOAD


def bearing_rig(x, z, container, setup=None):
    """Motor, clutch held by a lever, a bearing facing up, a slime block and `container` on it
    (filled with LOAD). Returns (lever, container position)."""
    c = (x + 4, z + 4)
    cmd(f'setblock {c[0]} {Y} {c[1]} create:creative_motor[facing=up]{{ScrollValue:8}}')
    cmd(f'setblock {c[0]} {Y + 1} {c[1]} create:clutch[axis=y,powered=true]')
    cmd(f'setblock {c[0] + 1} {Y + 1} {c[1]} minecraft:lever[face=wall,facing=east,powered=true]')
    cmd(f'setblock {c[0]} {Y + 2} {c[1]} create:mechanical_bearing[facing=up]')
    cmd(f'setblock {c[0]} {Y + 3} {c[1]} minecraft:slime_block')
    cmd(f'setblock {c[0]} {Y + 4} {c[1]} {container}')
    if 'chest' not in container:
        fill(c[0], Y + 4, c[1], 4 if 'toolbox' in container else 1)
    return (c[0] + 1, Y + 1, c[1]), (c[0], Y + 4, c[1])


def e4_bearing_containers():
    x0 = 0
    arena(x0, Z0)
    cmd(f'fill {x0 + 16} {Y - 1} {Z0 - 2} {x0 + 50} {Y - 1} {Z0 + 16} minecraft:stone')
    cmd(f'fill {x0 + 16} {Y} {Z0 - 2} {x0 + 50} {Y + 8} {Z0 + 16} minecraft:air')
    cmd(f'forceload add {x0 - 2} {Z0 - 2} {x0 + 50} {Z0 + 16}')
    kinds = {'chest': CHEST, 'hopper': 'minecraft:hopper[facing=down]',
             'vault': 'create:item_vault', 'toolbox': 'create:brown_toolbox[facing=south]'}
    rigs = {}
    out = [('the check counts loose items', *sees_items(x0 + 8, Y + 1, Z0 + 12))]
    for i, (name, state) in enumerate(kinds.items()):
        lever, at = bearing_rig(x0 + 10 * i, Z0, state)
        had = contents(*at)
        rigs[name] = (lever, at, had)
        # A toolbox spreads a stack over its compartment's 4 slots: its own count is the reference.
        out.append((f'{name}: filled before assembly', set(had) == set(LOAD), json.dumps(had)))
    mid = (x0 + 20, Y + 3, Z0 + 4)
    clear_items(*mid, r=30)
    for name, (lever, at, had) in rigs.items():
        ctl('tp', lever[0] + 1.5, Y, lever[2] + 0.5)
        time.sleep(0.5)
        flip_lever(*lever)
    wait_ticks(30)
    for name, (lever, at, had) in rigs.items():
        taken = block(*at)
        out.append((f'{name}: went onto the turning bearing', 'air' in taken, taken))
    n = loose_items(*mid, r=30)
    out.append(('nothing dropped when the four assembled', n == 0, f'{n} items'))
    ctl('tp', x0 + 20.5, Y, Z0 - 1.5)
    ctl('look-at', x0 + 20.5, Y + 4, Z0 + 4.5)
    time.sleep(1)
    out.append(('screenshot of the four turning (look at it)', True, shot('bearings_turning')))
    reload_world()
    wait_ticks(20)
    for name, (lever, at, had) in rigs.items():
        ctl('tp', lever[0] + 1.5, Y, lever[2] + 0.5)
        time.sleep(0.5)
        flip_lever(*lever)
    wait_ticks(60)
    for name, (lever, at, had) in rigs.items():
        got = contents(*at)
        out.append((f'{name}: put down after the reload with exactly its items', kinds[name].split('[')[0].split('{')[0] in block(*at)
                    and got == had, f'{block(*at)} {json.dumps(got)}'))
    n = loose_items(*mid, r=30)
    out.append(('nothing lies around after they were put down', n == 0, f'{n} items'))
    return out


def e4_linear_chests():
    x0 = 100
    arena(x0, Z0)
    cmd(f'fill {x0 + 16} {Y - 1} {Z0 - 2} {x0 + 40} {Y - 1} {Z0 + 16} minecraft:stone')
    cmd(f'fill {x0 + 16} {Y} {Z0 - 2} {x0 + 40} {Y + 10} {Z0 + 16} minecraft:air')
    cmd(f'forceload add {x0 - 2} {Z0 - 2} {x0 + 40} {Z0 + 16}')
    out = []
    centre = (x0 + 15, Y + 2, Z0 + 8)
    chest = CHEST
    # A piston pushing a chest east (slow: it is still out when the world reloads).
    r = Z0 + 2
    for i in range(1, 4):
        cmd(f'setblock {x0 + i} {Y} {r} create:piston_extension_pole[facing=east]')
    cmd(f'setblock {x0 + 4} {Y} {r} create:mechanical_piston[facing=east,state=retracted,axis_along_first=false]')
    cmd(f'setblock {x0 + 5} {Y} {r} {chest}')
    # A rope pulley lowering a chest.
    p = (x0 + 4, Y + 6, Z0 + 8)
    cmd(f'setblock {p[0]} {p[1]} {p[2]} create:rope_pulley[axis=x]')
    cmd(f'setblock {p[0]} {p[1] - 1} {p[2]} {chest}')
    clear_items(*centre, r=30)
    cmd(f'setblock {x0 + 4} {Y} {r + 1} create:shaft[axis=z]')
    cmd(f'setblock {x0 + 4} {Y} {r + 2} create:creative_motor[facing=north]{{ScrollValue:8}}')
    cmd(f'setblock {p[0] - 1} {p[1]} {p[2]} create:creative_motor[facing=east]{{ScrollValue:8}}')
    wait_ticks(20)
    out.append(('piston: the chest went onto the structure', 'air' in block(x0 + 5, Y, r), block(x0 + 5, Y, r)))
    out.append(('pulley: the chest went onto the structure', 'air' in block(p[0], p[1] - 1, p[2]),
                block(p[0], p[1] - 1, p[2])))
    n = loose_items(*centre, r=30)
    out.append(('piston, pulley: nothing dropped at assembly', n == 0, f'{n} items'))
    ctl('tp', x0 + 8.5, Y, Z0 + 12.5)
    ctl('look-at', x0 + 5.5, Y + 2, Z0 + 5)
    time.sleep(1)
    out.append(('screenshot of the moving piston and pulley chests (look at it)', True, shot('piston_pulley')))
    reload_world()
    wait_ticks(10)
    cmd(f'setblock {x0 + 4} {Y} {r + 2} minecraft:air')
    cmd(f'setblock {p[0] - 1} {p[1]} {p[2]} minecraft:air')
    wait_ticks(30)
    row = [(x0 + i, Y, r) for i in range(5, 14)]
    at = found(row, 'chest')
    got = contents(*at) if at else {}
    out.append(('piston: put down after the reload with exactly its items', bool(at) and same(got), f'{at} {json.dumps(got)}'))
    column = [(p[0], y, p[2]) for y in range(p[1] - 1, Y - 1, -1)]
    at = found(column, 'chest')
    got = contents(*at) if at else {}
    out.append(('pulley: put down after the reload with exactly its items', bool(at) and same(got), f'{at} {json.dumps(got)}'))

    # A gantry carriage carrying a chest along its shaft (it puts the chest down at the end).
    g = Z0 + 12
    cmd(f'fill {x0 + 3} {Y} {g} {x0 + 14} {Y} {g} create:gantry_shaft[facing=east,part=middle,powered=false]')
    cmd(f'setblock {x0 + 3} {Y} {g} create:gantry_shaft[facing=east,part=start,powered=false]')
    cmd(f'setblock {x0 + 14} {Y} {g} create:gantry_shaft[facing=east,part=end,powered=false]')
    cmd(f'setblock {x0 + 5} {Y + 1} {g} create:gantry_carriage[facing=up,axis_along_first=false]')
    cmd(f'setblock {x0 + 5} {Y + 2} {g} {chest}')
    cmd(f'setblock {x0 + 2} {Y} {g} create:creative_motor[facing=east]{{ScrollValue:16}}')
    wait_ticks(10)
    out.append(('gantry: the chest went onto the carriage', 'air' in block(x0 + 5, Y + 2, g), block(x0 + 5, Y + 2, g)))
    n = loose_items(x0 + 8, Y + 2, g, r=8)
    out.append(('gantry: nothing dropped at assembly', n == 0, f'{n} items'))
    wait_ticks(160)
    at = found([(x0 + i, Y + 2, g) for i in range(3, 15)], 'chest')
    got = contents(*at) if at else {}
    out.append(('gantry: put down at the end with exactly its items', bool(at) and same(got), f'{at} {json.dumps(got)}'))
    n = loose_items(*centre, r=30)
    out.append(('piston, pulley, gantry: nothing lies around afterwards', n == 0, f'{n} items'))
    return out


def e4_cart_chest():
    """A chest on a cart assembler is taken by a minecart and put down on the next assembler (the
    base `carts` check's scene, a chest where its planks go)."""
    x, z = 200, Z0
    arena(x, z)
    r = z + 4

    def click_rail(bx):
        ctl('look-at', bx + 0.5, Y + 0.06, r + 0.5)
        time.sleep(0.3)
        ctl('mouse', 'right', 'click')
        wait_ticks(4)
    cmd(f'fill {x + 2} {Y} {r} {x + 14} {Y} {r} minecraft:rail[shape=east_west]')
    cmd(f'setblock {x + 1} {Y} {r} minecraft:stone')
    cmd(f'setblock {x + 15} {Y} {r} minecraft:stone')
    cmd(f'setblock {x + 2} {Y - 1} {r} minecraft:redstone_block')
    cmd(f'setblock {x + 2} {Y} {r} minecraft:powered_rail[shape=east_west]')
    cmd(f'setblock {x + 3} {Y} {r} minecraft:powered_rail[shape=east_west]')
    ctl('tp', x + 3.5, Y, z + 2.8)
    time.sleep(1)
    hold('create:cart_assembler', 4)
    click_rail(x + 3)
    hold('minecraft:redstone_block', 4)
    ctl('tp', x + 3.5, Y, z + 1.5)
    time.sleep(1)
    ctl('place', x + 3, Y, r - 1)
    cmd(f'setblock {x + 3} {Y + 1} {r} {CHEST}')
    ctl('tp', x + 12.5, Y, z + 2.8)
    time.sleep(1)
    hold('create:cart_assembler', 4)
    click_rail(x + 12)
    clear_items(x + 8, Y, r, r=14)
    out = [('cart: assemblers placed, chest filled', 'cart_assembler' in block(x + 3, Y, r)
            and 'cart_assembler' in block(x + 12, Y, r) and same(contents(x + 3, Y + 1, r)),
            f'{block(x + 3, Y, r)} {block(x + 12, Y, r)} {json.dumps(contents(x + 3, Y + 1, r))}')]
    ctl('tp', x + 2.5, Y, z + 2.8)
    time.sleep(1)
    hold('minecraft:minecart', 1)
    click_rail(x + 2)
    wait_ticks(12)
    out.append(('cart: the chest went onto the cart', 'air' in block(x + 3, Y + 1, r), block(x + 3, Y + 1, r)))
    n = loose_items(x + 8, Y, r, r=14)
    out.append(('cart: nothing dropped at assembly', n == 0, f'{n} items'))
    wait_ticks(120)
    got = contents(x + 12, Y + 1, r)
    out.append(('cart: put down on the second assembler with exactly its items',
                'chest' in block(x + 12, Y + 1, r) and same(got), f'{block(x + 12, Y + 1, r)} {json.dumps(got)}'))
    n = loose_items(x + 8, Y, r, r=14)
    out.append(('cart: nothing lies around afterwards', n == 0, f'{n} items'))
    return out


def e4_train_chest():
    """T4's one-carriage train with a chest where its back fence goes; reload; disassembled from the
    station screen."""
    from ingame_checks import t4
    from ingame_checks.t3 import click_track, window, assembly_info, DIRS
    x, z = 300, Z0
    out = []
    t4.floor(x - 32, z, x + 40, z + 12)
    t4.lay_row(x - 30, x + 38, z + 4)
    wait_ticks(10)
    station, stand, err = t4.place_station(x, z, 'E4Chest')
    if err:
        return [('train: station placed', False, err)]
    t4.open_station(station, stand)
    left, top = window(200, 127)
    ctl('click-at', left + 84 + 13, top + 65 + 9)
    time.sleep(0.8)
    ctl('close', check=False)
    wait_ticks(30)
    d, length, offs, text = assembly_info(station)
    if d != 'west':
        return [('train: assembly area', False, f'{d} {length} {text[-120:]}')]
    dx, dz = DIRS[d]
    target = (x + 4, Y, z + 4)
    hold('create:railway_casing', 64)
    bogeys = []
    for i in (0, 4):
        t = (target[0] + dx * (i + 1), Y, target[2] + dz * (i + 1))
        click_track(t[0], t[2], 0, 1)
        bogeys.append((t[0], Y + 1, t[2]))
    if any('bogey' not in block(*b) for b in bogeys):
        return [('train: bogeys', False, ' '.join(block(*b) for b in bogeys))]
    b0, b1 = bogeys
    xa, xb = sorted((b0[0], b1[0]))
    cmd(f'fill {xa} {Y + 2} {z + 4} {xb} {Y + 2} {z + 4} minecraft:oak_planks')
    cmd(f'setblock {b1[0]} {Y + 3} {z + 4} create:controls[facing={d}]')
    chest = (b0[0], Y + 3, z + 4)
    cmd(f'setblock {chest[0]} {chest[1]} {chest[2]} {CHEST}')
    wait_ticks(3)
    t4.glue(b0, (b1[0], Y + 3, z + 4), ((xa + xb) / 2 + 0.5, Y + 1, z + 8.5))
    clear_items(*chest, r=12)
    t4.open_station(station, stand)
    left, top = window(200, 178)
    time.sleep(0.5)
    ctl('click-at', left + 94 + 13, top + 178 - 24 + 9)
    wait_ticks(20)
    time.sleep(0.5)
    ctl('close', check=False)
    wait_ticks(5)
    out.append(('train: the chest went onto the train', 'air' in block(*chest), f'{block(*chest)} '
                f'{nbt(*station, "LastException")[-120:]}'))
    n = loose_items(*chest, r=12)
    out.append(('train: nothing dropped at assembly', n == 0, f'{n} items'))
    reload_world()
    wait_ticks(10)
    to_hand_empty()
    t4.open_station(station, stand)
    left, top = window(200, 127)
    ctl('click-at', left + 94 + 13, top + 65 + 9)
    wait_ticks(20)
    time.sleep(0.5)
    ctl('close', check=False)
    wait_ticks(10)
    got = contents(*chest)
    out.append(('train: put back after the reload with exactly its items', 'chest' in block(*chest) and same(got),
                f'{block(*chest)} {json.dumps(got)}'))
    n = loose_items(*chest, r=12)
    out.append(('train: nothing lies around afterwards', n == 0, f'{n} items'))
    return out


# A furnace placed facing the player: the direction from the pillar to the player.
FACING = {(0, -2): 'south', (2, 0): 'west', (0, 2): 'north', (-2, 0): 'east'}


def e4_look_click():
    x, z = 400, Z0
    arena(x, z)
    c = (x + 8, z + 8)
    for (dx, dz) in FACING:
        cmd(f'setblock {c[0] + dx} {Y} {c[1] + dz} minecraft:stone')
    cmd(f'tp @s {c[0] + 0.5} {Y} {c[1] + 0.5} 0 0')
    time.sleep(0.5)
    hold('minecraft:furnace', 64)
    order = [(0, -2), (2, 0), (0, 2), (-2, 0), (0, -2), (0, 2), (2, 0), (-2, 0), (0, -2), (2, 0)]
    out = []
    for how in ('interact', 'mouse'):
        right, seen = 0, []
        for (dx, dz) in order:
            p = (c[0] + dx, Y, c[1] + dz)
            ctl('look-at-block', *p, 'up')
            if how == 'interact':
                ctl('interact', *p, 'up')
            else:
                ctl('mouse', 'right', 'click')
                wait_ticks(3)
            state = block(p[0], Y + 1, p[2])
            want = FACING[(dx, dz)]
            right += f'facing={want}' in state
            seen.append(f'{want}:{state.split("[")[-1][:30]}')
            cmd(f'setblock {p[0]} {Y + 1} {p[2]} minecraft:air')
        out.append((f'look-at-block, then at once {how}: the furnace faces the player 10 of 10', right == 10,
                    f'{right}/10 {" ".join(seen)}'))
    return out


CHECKS = {'e4_bearing_containers': e4_bearing_containers, 'e4_linear_chests': e4_linear_chests,
          'e4_cart_chest': e4_cart_chest, 'e4_train_chest': e4_train_chest, 'e4_look_click': e4_look_click}
