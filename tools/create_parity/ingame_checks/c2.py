"""In-game checks of package C2 (see ingame.py; helpers in ingame_lib.py): the mechanical roller, the
portable fluid interface, minecart couplings, a cart's own chest as contraption storage, and pistons,
pulleys and clockwork bearings removed while they run, by a survival player's clicks and walks."""
from ingame_lib import *  # noqa: F401,F403

SHOTS = Path('/home/benceb/workspaces/horizon/.local/create-95/shots/c2')


def shot(name):
    SHOTS.mkdir(parents=True, exist_ok=True)
    path = SHOTS / f'{name}.png'
    clean_shot(path)
    return str(path)


def click_top(x, y, z, hx, hz, item, count=8):
    """A click with `item` on the top of the block at x y z at (hx, hz) within it, from a stone
    pillar two blocks south (a survival player falls from anywhere else)."""
    cmd(f'fill {x} {y - 1} {z + 2} {x} {y} {z + 2} minecraft:stone')
    click_at((x + hx, y + 0.97, z + hz), (x + 0.5, y + 1, z + 2.5), item, count)
    cmd(f'fill {x} {y - 1} {z + 2} {x} {y} {z + 2} minecraft:air')


def cart_x(x0, z0, dx=18, dz=1):
    """The X of the nearest minecart in the box from (x0, Y - 2, z0), or None."""
    out = cmd(f'data get entity @e[type=minecart,x={x0},y={Y - 2},z={z0},dx={dx},dy=6,dz={dz},limit=1,sort=nearest] Pos')
    if '[' not in out:
        return None
    try:
        return float(out.split('[')[1].split(',')[0].rstrip('d'))
    except ValueError:
        return None


def cart_still(x0, z0, limit=600):
    last = cart_x(x0, z0)
    for _ in range(limit // 10):
        wait_ticks(10)
        now = cart_x(x0, z0)
        if now is None or last is not None and abs(now - last) < 0.01:
            return now
        last = now
    return last


def click_at(point, eye, item=None, count=1):
    """A right click on `point` from `eye` (feet position), holding `item` (empty hand without)."""
    if item:
        hold(item, count)
    else:
        to_hand_empty()
    ctl('tp', *eye)
    time.sleep(0.4)
    ctl('look-at', *point)
    time.sleep(0.4)
    ctl('mouse', 'right', 'click')
    wait_ticks(4)


def cart_row(x, r, length=14):
    """A rail row east from x + 2 with stone stops, and a cart assembler the player puts on it looking
    east (its contraption's front east) at x + 4."""
    cmd(f'fill {x + 2} {Y} {r} {x + length + 1} {Y} {r} minecraft:rail[shape=east_west]')
    cmd(f'setblock {x + 1} {Y} {r} minecraft:stone')
    cmd(f'setblock {x + length + 2} {Y} {r} minecraft:stone')
    ctl('tp', x + 2.5, Y, r + 0.5)
    time.sleep(1)
    hold('create:cart_assembler', 1)
    ctl('look-at', x + 4.5, Y + 0.06, r + 0.5)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(4)
    return block(x + 4, Y, r)


def cart_on(x, r, chest=False):
    """A cart (a chest minecart with `chest`) on the assembler at x + 4."""
    hold('minecraft:chest_minecart' if chest else 'minecraft:minecart', 1)
    ctl('tp', x + 2.5, Y, r + 0.5)
    time.sleep(0.5)
    ctl('look-at', x + 4.0, Y + 0.3, r + 0.5)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(10)


def power(x, r):
    """A redstone block north of the assembler at x + 4 (it assembles)."""
    cmd(f'setblock {x + 4} {Y} {r - 1} minecraft:redstone_block')
    wait_ticks(30)


def check_roller():
    """A mechanical roller on a cart contraption, set up by a survival player: put beside the cart's
    casing it faces away from the player; its paving filter set with a click; pushed along, it breaks
    the dirt and planks in its way, takes the stone floor up and paves it with cobblestone from the
    contraption's chest, filling a hole; on the ground a roller goes one block up (its wheel resting on
    the ground) and a roller put beside it takes its filter."""
    out = []
    x, z = 3600, 0
    arena(x, z)
    r = z + 4
    side = r + 1
    assembler = cart_row(x, r)
    out.append(('the assembler is on the rail', 'cart_assembler' in assembler, assembler))
    cmd(f'setblock {x + 4} {Y + 1} {r} create:andesite_casing')
    cmd(f'setblock {x + 4} {Y + 2} {r} minecraft:chest[facing=south]{{Items:[{{Slot:0b,id:"minecraft:cobblestone",count:64}}]}}')
    cmd('gamemode survival')
    # The roller on the casing's south side, put by a player looking west at it: it faces east.
    click_at((x + 4.6, Y + 1.5, r + 1.0), (x + 7.5, Y, side + 0.6), 'create:mechanical_roller')
    roller = block(x + 4, Y + 1, side)
    out.append(('a roller put by a player looking west faces east', 'mechanical_roller' in roller and 'facing=east' in roller,
                roller))
    # Its filter: cobblestone, clicked onto the box at the back of its top (south half).
    click_top(x + 4, Y + 1, side, 0.3125, 0.6875, 'minecraft:cobblestone')
    filt = nbt(x + 4, Y + 1, side, 'Filter')
    out.append(('a click with cobblestone on its filter box sets the paving block', 'cobblestone' in filt, filt))
    # In its way: dirt on the floor, planks a block up, a hole in the floor.
    cmd(f'setblock {x + 8} {Y} {side} minecraft:dirt')
    cmd(f'setblock {x + 9} {Y + 1} {side} minecraft:oak_planks')
    cmd(f'setblock {x + 11} {Y - 1} {side} minecraft:air')
    cmd('gamemode creative')
    cart_on(x, r)
    power(x, r)
    cmd('gamemode survival')
    taken = block(x + 4, Y + 1, side)
    out.append(('the cart took the roller with the assembler powered', 'air' in taken, taken))
    walk_into(x + 2.6, r + 0.5, -90, 1.2)
    ctl('tp', x + 8.5, Y + 1, side + 4.5)
    ctl('look-at', x + 8.5, Y, side + 0.5)
    seen = None
    for _ in range(30):
        wait_ticks(10)
        at = cart_x(x, r)
        if seen is None and at is not None and at > x + 8.6:
            seen = shot('roller_paving')
        if at is not None and at > x + 13:
            break
    end = cart_still(x, r)
    floor = [block(x + i, Y - 1, side) for i in range(6, 12)]
    paved = sum('cobblestone' in b for b in floor)
    out.append(('the stone floor it ran over is cobblestone now', paved == len(floor), f'{floor}; cart at {end}'))
    out.append(('it broke the dirt and the planks in its way',
                'air' in block(x + 8, Y, side) and 'air' in block(x + 9, Y + 1, side),
                f'{block(x + 8, Y, side)} {block(x + 9, Y + 1, side)}'))
    out.append(('it filled the hole', 'cobblestone' in block(x + 11, Y - 1, side), block(x + 11, Y - 1, side)))
    left = nbt(x + 4, Y + 2, r)  # assembled: the chest rides the cart, so this is air
    rail_ok = all('rail' in block(x + i, Y, r) for i in range(5, 12))
    out.append(('the rails it ran along are still there', rail_ok, left[:80]))
    ctl('tp', end - 1.5 if end else x + 12, Y + 1, side + 3.5)
    ctl('look-at', end or x + 13, Y + 0.5, side + 0.5)
    out.append(('a screenshot of the cart and its roller', True, shot('roller_after')))

    # On the ground: a roller goes one block up; one beside it takes its filter.
    g = z + 10
    click_at((x + 3.5, Y, g + 0.5), (x + 6.5, Y, g + 0.5), 'create:mechanical_roller')
    up = block(x + 3, Y + 1, g)
    out.append(('a roller put on the ground sits a block up, facing east', 'mechanical_roller' in up and 'facing=east' in up
                and 'air' in block(x + 3, Y, g), f'{block(x + 3, Y, g)} / {up}'))
    click_top(x + 3, Y + 1, g, 0.3125, 0.6875, 'minecraft:andesite')
    click_at((x + 3.5, Y, g + 1.5), (x + 6.5, Y, g + 1.5), 'create:mechanical_roller')
    wait_ticks(6)
    other = nbt(x + 3, Y + 1, g + 1, 'Filter')
    out.append(('a roller put beside it takes its paving block', 'andesite' in other, f'{block(x + 3, Y + 1, g + 1)} {other}'))
    ctl('tp', x + 5.5, Y + 2, g + 3.5)
    ctl('look-at', x + 3.5, Y + 1.5, g + 1)
    out.append(('a screenshot of the rollers on the ground', True, shot('roller_ground')))
    cmd('gamemode creative')
    return out


CHECKS = {
    'roller': check_roller,
}
SMOKE = []
