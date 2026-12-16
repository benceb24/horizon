"""In-game checks of package P2: connected textures and decoration blocks (see ingame.py; helpers in
ingame_lib.py).

A survival player places everything by clicks, far from the other packages' areas (x 6000, z 6000).

- `p2_walls`: walls of casings, framed glass, windows, tanks, vaults, chassis and girder poles,
  built by the player; screenshots of each (`walls_*.png`) to compare with Java Create's gallery
  shots (`gallery.py p2 --states`, see status/p2.md).
- `p2_doors`: two andesite doors side by side become a pair; a click opens both (the block model
  hides while the door slides: `door_sliding.png`), a second click closes both and the model comes
  back; a lever beside one door opens the pair (`isDoorPowered`); the world is saved and opened
  again with the pair open; a brass (sliding) door opens alone; a door mined while open drops.

- `p2_clock`: a cuckoo clock placed by the player on a turning shaft shows the time (hand
  screenshots at 7:00 and 15:00) and plays its pig show at noon (`Animation` in its data).
- `p2_placard`: a placard on a wall takes a diamond from the hand, pulses (powered, then off after
  20 ticks) when clicked with another diamond, and drops the diamond when mined.
- `p2_girders`: a girder on the floor is a pole; one against its side is a beam on that axis.
- `p2_nozzle`: a nozzle on a blowing fan pushes a dropped item away from it.

Screenshots go to .local/create-95/shots/p2 (CREATE_SHOTS overrides).
"""
import os
import time
from pathlib import Path

from ingame_lib import *  # noqa: F401,F403

SHOTS = Path(os.environ.get('CREATE_SHOTS', '/home/benceb/workspaces/horizon/.local/create-95/shots/p2'))
X0, Z0 = 6000, 6000


def shot(name, hud=False):
    SHOTS.mkdir(parents=True, exist_ok=True)
    path = SHOTS / f'{name}.png'
    if hud:
        ctl('screenshot', str(path))
    else:
        clean_shot(path)
    return str(path)


def prop(state, key):
    inner = state.split('[', 1)[1].rstrip(']') if '[' in state else ''
    return dict(kv.split('=') for kv in inner.split(',') if '=' in kv).get(key)


def place_on_floor(item, x, z, stand, y=Y):
    """The player at `stand` (x, z, yaw) puts `item` on the floor block below (x, y, z) with a click
    on its top face."""
    sx, sz, yaw = stand
    cmd(f'tp @s {sx} {y} {sz} {yaw} 30')
    time.sleep(0.4)
    to_hand(item)
    ctl('look-at', x + 0.5, y - 0.01, z + 0.5)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    time.sleep(0.5)


def place_against(item, x, y, z, face, stand):
    """A click on face `face` of the block at x y z, standing at `stand` (x, y, z)."""
    cmd(f'tp @s {stand[0]} {stand[1]} {stand[2]}')
    time.sleep(0.4)
    to_hand(item)
    off = {'up': (0.5, 0.99, 0.5), 'down': (0.5, 0.01, 0.5), 'north': (0.5, 0.5, 0.01), 'south': (0.5, 0.5, 0.99),
           'west': (0.01, 0.5, 0.5), 'east': (0.99, 0.5, 0.5)}[face]
    ctl('look-at', x + off[0], y + off[1], z + off[2])
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    time.sleep(0.4)


def click_block(x, y, z, at=(0.5, 0.5, 0.5)):
    to_hand_empty()
    ctl('look-at', x + at[0], y + at[1], z + at[2])
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    time.sleep(0.4)


def p2_doors():
    out = []
    x, z = X0 + 4, Z0 + 4
    arena(X0, Z0)
    cmd('gamemode survival')
    cmd('clear @s')
    cmd('give @s create:andesite_door 3')
    cmd('give @s create:brass_door 1')
    cmd('give @s minecraft:lever 1')
    cmd('give @s minecraft:iron_pickaxe 1')
    # Two doors side by side, the player south of them looking north: the second takes the right hinge.
    for dx in (0, 1):
        place_on_floor('create:andesite_door', x + dx, z, (x + dx + 0.5, z + 3.5, 180))
    lo = [block(x + dx, Y, z) for dx in (0, 1)]
    up_ = [block(x + dx, Y + 1, z) for dx in (0, 1)]
    out.append(('two doors placed by the player, both halves, a left and a right hinge',
                all('andesite_door' in s for s in lo + up_) and [prop(s, 'hinge') for s in lo] == ['left', 'right']
                and prop(lo[0], 'visible') == 'true', f'{lo}'))
    out.append(('the doors came out of the hand', count_of('create:andesite_door') == 1,
                f'{count_of("create:andesite_door")} left'))
    cmd(f'tp @s {x + 1.0} {Y} {z + 3.5} 180 10')
    time.sleep(1)
    shot('door_closed')
    # A click on the left door opens both; slowed down to see the slide.
    cmd('tick rate 4')
    click_block(x, Y, z, (0.5, 0.5, 0.9))
    time.sleep(0.6)
    shot('door_sliding')
    time.sleep(2.5)
    cmd('tick rate 20')
    time.sleep(0.5)
    lo = [block(x + dx, Y, z) for dx in (0, 1)]
    out.append(('a click opens the pair, the block model hidden (visible=false)',
                all(prop(s, 'open') == 'true' and prop(s, 'visible') == 'false' for s in lo), f'{lo}'))
    shot('door_open')
    # The open door's outline is beside the doorway now (SlidingDoorShapes): click the door where it is.
    click_block(x, Y, z, (0.05, 0.5, 0.9))
    wait_ticks(20)
    lo = [block(x + dx, Y, z) for dx in (0, 1)]
    out.append(('a second click closes both, the model is back once the slide settles',
                all(prop(s, 'open') == 'false' and prop(s, 'visible') == 'true' for s in lo), f'{lo}'))
    # A lever on the floor beside the right door powers the pair.
    place_on_floor('minecraft:lever', x + 2, z, (x + 2.5, z + 2.5, 180))
    cmd(f'tp @s {x + 2.5} {Y} {z + 2.5} 180 40')
    time.sleep(0.4)
    flip_lever(x + 2, Y, z)
    wait_ticks(6)
    lo = [block(x + dx, Y, z) for dx in (0, 1)]
    out.append(('a lever beside the right door opens both (isDoorPowered)',
                all(prop(s, 'open') == 'true' for s in lo) and prop(lo[1], 'powered') == 'true', f'{lo}'))
    shot('door_lever_open')
    # Saved and opened again: still open, hidden.
    reload_world()
    lo = [block(x + dx, Y, z) for dx in (0, 1)]
    out.append(('after a reload the pair is still open', all(prop(s, 'open') == 'true' for s in lo), f'{lo}'))
    cmd('gamemode survival')
    cmd(f'tp @s {x + 2.5} {Y} {z + 2.5} 180 40')
    time.sleep(0.5)
    flip_lever(x + 2, Y, z)
    wait_ticks(20)
    lo = [block(x + dx, Y, z) for dx in (0, 1)]
    out.append(('the lever off closes both', all(prop(s, 'open') == 'false' and prop(s, 'visible') == 'true' for s in lo),
                f'{lo}'))
    # A brass door alone: no partner.
    bx = x + 5
    place_on_floor('create:brass_door', bx, z, (bx + 0.5, z + 3.5, 180))
    cmd(f'tp @s {bx + 0.5} {Y} {z + 2.5} 180 10')
    time.sleep(0.4)
    click_block(bx, Y, z, (0.5, 0.5, 0.9))
    wait_ticks(4)
    b = block(bx, Y, z)
    a = [block(x + dx, Y, z) for dx in (0, 1)]
    out.append(('a lone brass door opens alone', prop(b, 'open') == 'true' and all(prop(s, 'open') == 'false' for s in a),
                b))
    # Mined while open: the door drops.
    to_hand('minecraft:iron_pickaxe')
    cmd(f'tp @s {bx + 0.5} {Y} {z + 2.0} 180 10')
    time.sleep(0.3)
    before = count_of('create:brass_door')
    # The open sliding door stands beside the doorway (its hinge side).
    ctl('look-at', bx + 0.05, Y + 0.5, z + 0.9)
    time.sleep(0.2)
    ctl('mouse', 'left', 'down')
    end = time.time() + 6
    while time.time() < end and 'brass_door' in block(bx, Y, z):
        time.sleep(0.1)
    ctl('mouse', 'left', 'up')
    wait_ticks(4)
    dropped = cmd(f'execute if entity @e[type=item,x={bx + 0.5},y={Y},z={z + 0.5},distance=..2,nbt={{Item:{{id:"create:brass_door"}}}}]')
    # The drop lands at the doorway, about at the edge of the player's pickup reach: step onto it.
    cmd(f'tp @s {bx + 0.5} {Y} {z + 0.5}')
    wait_ticks(20)
    out.append(('an open door mined with a pickaxe drops itself',
                'air' in block(bx, Y, z) and count_of('create:brass_door') == before + 1,
                f'{block(bx, Y, z)}, item entity: {dropped}, {count_of("create:brass_door")} in hand'))
    return out




def stand_on_platform(x0, z_wall, width):
    """A stone walkway a block up, 2 blocks south of the wall, so the player looks down onto the
    tops it clicks (within the 4.5 block reach)."""
    cmd(f'fill {x0 - 1} {Y + 1} {z_wall + 2} {x0 + width} {Y + 1} {z_wall + 2} minecraft:stone')


def build_column(item, x, z, height, z_wall=None):
    """`height` blocks of `item` stacked at (x, z) by clicks on the top of the block below, from the
    walkway (`stand_on_platform`)."""
    zw = z if z_wall is None else z_wall
    for k in range(height):
        cmd(f'tp @s {x + 0.5} {Y + 2} {zw + 2.5} 180 60')
        time.sleep(0.3)
        to_hand(item)
        ctl('look-at', x + 0.5, Y + k - 0.01, z + 0.5)
        time.sleep(0.25)
        ctl('mouse', 'right', 'click')
        time.sleep(0.35)


WALLS = [
    ['create:andesite_casing', 'create:brass_casing', 'create:copper_casing', 'create:framed_glass'],
    ['create:oak_window', 'create:linear_chassis', 'create:fluid_tank', 'create:metal_girder'],
]


def p2_walls():
    out = []
    cmd('gamemode survival')
    cmd('time set 6000')
    for row, items in enumerate(WALLS):
        x0, z0 = X0 + 40 + row * 20, Z0
        arena(x0, z0)
        cmd('clear @s')
        for item in items:
            cmd(f'give @s {item} 16')
        zw = z0 + 6
        stand_on_platform(x0, zw, 16)
        for i, item in enumerate(items):
            for dx in range(3):
                build_column(item, x0 + 1 + i * 4 + dx, zw, 3)
        placed = {item: sum(item.split(':')[1] in block(x0 + 1 + i * 4 + dx, Y + k, zw)
                            for dx in range(3) for k in range(3)) for i, item in enumerate(items)}
        out.append((f'row {row}: the player built 3 by 3 walls of {", ".join(i.split(":")[1] for i in items)}',
                    all(v == 9 for v in placed.values()), f'{placed}'))
        cmd(f'fill {x0 - 1} {Y + 1} {zw + 2} {x0 + 16} {Y + 1} {zw + 2} minecraft:air')
        cmd(f'tp @s {x0 + 8.5} {Y} {zw + 9.5} 180 0')
        ctl('look-at', x0 + 8.5, Y + 1.5, zw + 0.5)
        time.sleep(2)
        shot(f'walls_{row}')
        for i, item in enumerate(items):
            cmd(f'tp @s {x0 + 2.5 + i * 4} {Y} {zw + 4.0} 180 0')
            ctl('look-at', x0 + 2.5 + i * 4, Y + 1.5, zw + 0.5)
            time.sleep(1.2)
            shot(f'walls_{item.split(":")[1]}')
    # Tanks: the column of three is one tank three high (Create's multiblock).
    x0, zw = X0 + 60, Z0 + 6
    tanks = [nbt(x0 + 9 + dx, Y, zw, 'Height') for dx in range(3)]
    out.append(('each tank column is one tank 3 high', all('3' in t for t in tanks), f'{tanks}'))
    # Item vaults: three in a row by clicks on the side make one vault (large=false, one axis).
    cmd(f'give @s create:item_vault 3')
    vx, vz = X0 + 50, Z0 + 10
    for dx in (2, 1, 0):
        # Farthest first, so the ray doesn't meet a placed vault. Standing west of the spot and looking east: the vault lies along x.
        cmd(f'tp @s {vx + dx - 1.5} {Y} {vz + 0.5} 270 30')
        time.sleep(0.3)
        to_hand('create:item_vault')
        ctl('look-at', vx + dx + 0.5, Y - 0.01, vz + 0.5)
        time.sleep(0.25)
        ctl('mouse', 'right', 'click')
        time.sleep(0.35)
    vaults = [block(vx + dx, Y, vz) for dx in range(3)]
    out.append(('three vaults in a row placed', all('item_vault' in v for v in vaults), f'{vaults}'))
    cmd(f'tp @s {vx + 1.5} {Y + 1} {vz + 4.5} 180 25')
    time.sleep(1.2)
    shot('walls_item_vault')
    return out


def p2_clock():
    out = []
    x0, z0 = X0 + 100, Z0
    arena(x0, z0)
    cmd('gamemode survival')
    cmd('clear @s')
    cmd('give @s create:cuckoo_clock 1')
    x, z = x0 + 5, z0 + 5
    cmd('time set 1000')
    # A creative motor behind (north of) where the clock goes, turning its shaft.
    cmd(f'setblock {x} {Y} {z - 1} create:creative_motor[facing=south]')
    place_on_floor('create:cuckoo_clock', x, z, (x + 0.5, z + 2.5, 180))
    st = block(x, Y, z)
    out.append(('the player placed the clock facing them', 'cuckoo_clock' in st and prop(st, 'facing') == 'south', st))
    wait_ticks(10)
    speed = nbt(x, Y, z, 'Speed')
    out.append(('the clock turns with the motor', any(c.isdigit() and c != '0' for c in speed.split(':')[-1]), speed))
    # Close to the face, as a spectator (the camera goes below the floor's top).
    cmd('gamemode spectator')
    cmd(f'tp @s {x + 0.5} {Y - 1} {z + 1.6} 180 0')
    ctl('look-at', x + 0.5, Y + 0.4, z + 0.9)
    time.sleep(1.5)
    shot('clock_0700')
    cmd('time set 9000')
    time.sleep(1.5)
    shot('clock_1500')
    cmd('gamemode survival')
    cmd(f'tp @s {x + 0.5} {Y} {z + 2.5} 180 10')
    cmd('time set 6000')
    wait_ticks(4)
    anim = nbt(x, Y, z, 'HorizonAnimation')
    out.append(('at noon the pig show starts', anim.rstrip().endswith('1'), anim))
    # The check world's daylight doesn't advance: past noon, so the show doesn't start again.
    cmd('time set 7000')
    wait_ticks(40)
    shot('clock_noon_show')
    wait_ticks(70)
    anim = nbt(x, Y, z, 'HorizonAnimation')
    out.append(('the show ends after 100 ticks', anim.rstrip().endswith('0'), anim))
    cmd('time set noon')  # later checks (r3_time) expect the session's noon
    return out


def p2_placard():
    out = []
    x0, z0 = X0 + 120, Z0
    arena(x0, z0)
    cmd('gamemode survival')
    cmd('clear @s')
    cmd('give @s create:placard 1')
    cmd('give @s minecraft:diamond 2')
    cmd('give @s minecraft:iron_pickaxe 1')
    x, z = x0 + 5, z0 + 5
    cmd(f'setblock {x} {Y} {z} minecraft:stone')
    cmd(f'setblock {x + 1} {Y} {z + 1} minecraft:redstone_lamp')
    place_against('create:placard', x, Y, z, 'south', (x + 0.5, Y, z + 3.0))
    pz = z + 1
    st = block(x, Y, pz)
    out.append(('a placard on the wall', 'placard' in st and prop(st, 'face') == 'wall', st))
    to_hand('minecraft:diamond')
    ctl('look-at', x + 0.5, Y + 0.5, pz + 0.1)
    time.sleep(0.25)
    ctl('mouse', 'right', 'click')
    wait_ticks(4)
    held = nbt(x, Y, pz, 'Item')
    out.append(('a click with a diamond puts it on the placard', 'diamond' in held and count_of('minecraft:diamond') == 1,
                f'{held}, {count_of("minecraft:diamond")} left'))
    cmd(f'tp @s {x + 0.5} {Y} {pz + 1.8} 180 15')
    time.sleep(1)
    shot('placard_item')
    to_hand('minecraft:diamond')
    ctl('look-at', x + 0.5, Y + 0.5, pz + 0.1)
    time.sleep(0.25)
    ctl('mouse', 'right', 'click')
    wait_ticks(2)
    st = block(x, Y, pz)
    lamp = block(x + 1, Y, z + 1)
    out.append(('the same item again pulses it (powered, the lamp beside lights)',
                prop(st, 'powered') == 'true' and prop(lamp, 'lit') == 'true', f'{st} / {lamp}'))
    wait_ticks(25)
    st = block(x, Y, pz)
    out.append(('the pulse ends', prop(st, 'powered') == 'false', st))
    before = count_of('minecraft:diamond')
    out.append(('the second diamond stayed in the hand', before == 1, f'{before}'))
    to_hand('minecraft:iron_pickaxe')
    cmd(f'tp @s {x + 0.5} {Y} {pz + 1.5} 180 10')
    time.sleep(0.4)
    ctl('look-at', x + 0.5, Y + 0.5, pz + 0.05)
    time.sleep(0.3)
    ctl('mouse', 'left', 'down')
    end = time.time() + 4
    while time.time() < end and 'placard' in block(x, Y, pz):
        time.sleep(0.05)
    ctl('mouse', 'left', 'up')
    wait_ticks(20)
    out.append(('mined, the placard drops the diamond', 'air' in block(x, Y, pz) and count_of('minecraft:diamond') == before + 1
                and count_of('create:placard') == 1, f'{count_of("minecraft:diamond")} diamonds'))
    return out


def p2_girders():
    out = []
    x0, z0 = X0 + 140, Z0
    arena(x0, z0)
    cmd('gamemode survival')
    cmd('clear @s')
    cmd('give @s create:metal_girder 4')
    x, z = x0 + 5, z0 + 5
    place_on_floor('create:metal_girder', x, z, (x + 0.5, z + 2.5, 180))
    pole = block(x, Y, z)
    out.append(('a girder on the floor is a pole', prop(pole, 'axis') == 'y' and prop(pole, 'x') == 'false'
                and prop(pole, 'z') == 'false', pole))
    # The pole is 8 pixels wide: click its east side at x + 0.74.
    cmd(f'tp @s {x + 2.5} {Y} {z + 2.5}')
    time.sleep(0.4)
    to_hand('create:metal_girder')
    ctl('look-at', x + 0.74, Y + 0.5, z + 0.5)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    time.sleep(0.4)
    beam = block(x + 1, Y, z)
    out.append(('one against its side is a beam along x', prop(beam, 'x') == 'true' and prop(beam, 'z') == 'false', beam))
    # A beam spans its block along x: click its east end.
    cmd(f'tp @s {x + 3.5} {Y} {z + 2.5}')
    time.sleep(0.4)
    to_hand('create:metal_girder')
    ctl('look-at', x + 1.99, Y + 0.5, z + 0.5)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    time.sleep(0.4)
    beam2 = block(x + 2, Y, z)
    out.append(('the next beam joins on', prop(beam2, 'x') == 'true', beam2))
    cmd(f'tp @s {x + 1.5} {Y + 1} {z + 3.5} 180 20')
    time.sleep(1.2)
    shot('girders')
    return out


def p2_nozzle():
    out = []
    x0, z0 = X0 + 160, Z0
    arena(x0, z0)
    cmd('gamemode survival')
    cmd('clear @s')
    cmd('give @s create:nozzle 1')
    x, z = x0 + 5, z0 + 5
    # A fan facing up, turned by a creative motor under it (the fan's shaft is at its back).
    cmd(f'setblock {x} {Y - 1} {z} create:creative_motor[facing=up]')
    cmd(f'setblock {x} {Y} {z} create:encased_fan[facing=up]')
    place_against('create:nozzle', x, Y, z, 'up', (x + 0.5, Y, z + 2.5))
    st = block(x, Y + 1, z)
    out.append(('the nozzle went on the fan', 'nozzle' in st and prop(st, 'facing') == 'up', st))
    wait_ticks(10)
    cmd(f'tp @s {x + 0.5} {Y} {z + 6.5} 180 10')
    speed = nbt(x, Y, z, 'Speed')
    cmd(f'summon minecraft:item {x + 2.5} {Y} {z + 0.5} {{Item:{{id:"minecraft:cobblestone",count:1}},PickupDelay:400}}')
    wait_ticks(40)
    pos = cmd(f'data get entity @e[type=item,limit=1,sort=nearest,x={x + 0.5},y={Y + 1},z={z + 0.5},distance=..30] Pos')
    import re
    nums = [float(v) for v in re.findall(r'(-?\d+\.?\d*)d', pos)]
    moved = nums[0] - (x + 2.5) if nums else 0
    out.append(('the fan turns', '16' in speed or '-16' in speed, speed))
    out.append(('the item 2 blocks from the nozzle moved along the air (+ away, - in)', abs(moved) > 0.3,
                f'{pos} ({moved:+.2f} blocks)'))
    return out


CHECKS = {'p2_doors': p2_doors, 'p2_walls': p2_walls, 'p2_clock': p2_clock, 'p2_placard': p2_placard,
          'p2_girders': p2_girders, 'p2_nozzle': p2_nozzle}
SMOKE = []
