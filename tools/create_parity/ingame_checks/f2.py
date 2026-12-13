"""In-game checks of package F2 (Create-95 follow-ups; see ingame.py, helpers in ingame_lib.py).

A survival player does everything by clicks, far from the other packages (x 6400, z 6000; the
cannon check beside SC2's, x 3320, z 3000).

- `f2_placard`: a hit on a placard holding a diamond gives the diamond back; the placard stays.
- `f2_brackets`: wooden and metal brackets clicked on a turning shaft and on a fluid pipe: kept in
  the block's data and drawn, the shaft still turns, a metal bracket replaces the wooden one (which
  comes back), a wrench takes it off, it survives a reload, mining the pipe drops it, and a bracket
  clicked on stone places nothing.
- `f2_bells`: a peculiar bell on the floor and on a wall (Create's attachments), rung from its side
  and by a lever (the bell swings: `bell_swing.png`); one hung above soul fire turns haunted, rung
  it pulses souls around (`haunted_pulse_*.png`), a held haunted bell shows them around the player
  (`haunted_held.png`); a mined bell drops itself.
- `f2_cannon_clipboard`: a clipboard in the schematicannon's list printer comes out as a read-only
  written clipboard checklist (opened: `cannon_clipboard.png`).
- `f2_templates`: train trapdoor (opens and closes by hand), experience block (mined, drops
  itself), metal ladders (climbed; they hang under a ladder when the wall below goes), metal bars
  (join), metal scaffolding (a column stays when its bottom is mined).

Screenshots go to .local/create-95/shots/f2 (CREATE_SHOTS overrides).
"""
import os
import re
import time
from pathlib import Path

from ingame_lib import *  # noqa: F401,F403

SHOTS = Path(os.environ.get('CREATE_SHOTS', '/home/benceb/workspaces/horizon/.local/create-95/shots/f2'))
X0, Z0 = 6400, 6000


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


def look_click(at, button='right'):
    ctl('look-at', *at)
    time.sleep(0.3)
    ctl('mouse', button, 'click')
    time.sleep(0.4)


def place_on_floor(item, x, z, stand, y=Y):
    sx, sz, yaw = stand
    cmd(f'tp @s {sx} {y} {sz} {yaw} 30')
    time.sleep(0.4)
    to_hand(item)
    look_click((x + 0.5, y - 0.01, z + 0.5))


def place_against(item, x, y, z, face, stand):
    cmd(f'tp @s {stand[0]} {stand[1]} {stand[2]}')
    time.sleep(0.4)
    to_hand(item)
    off = {'up': (0.5, 0.99, 0.5), 'down': (0.5, 0.01, 0.5), 'north': (0.5, 0.5, 0.01), 'south': (0.5, 0.5, 0.99),
           'west': (0.01, 0.5, 0.5), 'east': (0.99, 0.5, 0.5)}[face]
    look_click((x + off[0], y + off[1], z + off[2]))


def mine_at(x, y, z, aim, stand, seconds=4.0):
    """Holds attack on `aim` from `stand` until the block at x y z is gone."""
    cmd(f'tp @s {stand[0]} {stand[1]} {stand[2]}')
    time.sleep(0.4)
    to_hand('minecraft:iron_pickaxe')
    ctl('look-at', *aim)
    time.sleep(0.3)
    ctl('mouse', 'left', 'down')
    end = time.time() + seconds
    before = block(x, y, z)
    while time.time() < end and block(x, y, z) == before:
        time.sleep(0.05)
    ctl('mouse', 'left', 'up')
    wait_ticks(10)


def items_near(item, x, y, z, r=3):
    return 'passed' in cmd(f'execute positioned {x + 0.5} {y + 0.5} {z + 0.5} if entity '
                           f'@e[type=item,distance=..{r},nbt={{Item:{{id:"{item}"}}}}]')


def start(x0, z0, gives):
    arena(x0, z0)
    cmd('kill @e[type=item,distance=..40]')
    cmd('gamemode survival')
    cmd('clear @s')
    for g in gives:
        cmd(f'give @s {g}')
    time.sleep(0.5)


# --- Placard. ---

def f2_placard():
    out = []
    x0, z0 = X0, Z0
    start(x0, z0, ['create:placard 1', 'minecraft:diamond 1'])
    x, z = x0 + 5, z0 + 5
    cmd(f'setblock {x} {Y} {z} minecraft:stone')
    place_against('create:placard', x, Y, z, 'south', (x + 0.5, Y, z + 3.0))
    pz = z + 1
    to_hand('minecraft:diamond')
    look_click((x + 0.5, Y + 0.5, pz + 0.1))
    held = nbt(x, Y, pz, 'Item')
    out.append(('a diamond put on the placard', 'diamond' in held and count_of('minecraft:diamond') == 0, held))
    # `PlacardBlock.attack`: a hit (a short left click) gives the item back, the placard stays.
    to_hand_empty()
    cmd(f'tp @s {x + 0.5} {Y} {pz + 1.8} 180 15')
    time.sleep(0.4)
    look_click((x + 0.5, Y + 0.5, pz + 0.1), 'left')
    wait_ticks(4)
    held = nbt(x, Y, pz, 'Item')
    st = block(x, Y, pz)
    out.append(('a hit takes the diamond off into the inventory, the placard stays',
                'diamond' not in held and count_of('minecraft:diamond') == 1 and 'placard' in st,
                f'{held!r} / {count_of("minecraft:diamond")} diamonds / {st}'))
    time.sleep(0.5)
    shot('placard_emptied')
    return out


# --- Brackets. ---

def f2_brackets():
    out = []
    x0, z0 = X0 + 40, Z0
    start(x0, z0, ['create:wooden_bracket 2', 'create:metal_bracket 1', 'create:wrench 1', 'minecraft:iron_pickaxe 1'])
    x, z = x0 + 4, z0 + 4
    cmd(f'setblock {x} {Y} {z} create:creative_motor[facing=east]')
    for dx in (1, 2, 3):
        cmd(f'setblock {x + dx} {Y} {z} create:shaft[axis=x]')
    wait_ticks(10)
    shaft = (x + 2, Y, z)
    # A wooden bracket on the shaft's top.
    cmd(f'tp @s {x + 2.5} {Y} {z + 2.0} 180 50')
    time.sleep(0.4)
    to_hand('create:wooden_bracket')
    look_click((x + 2.5, Y + 0.62, z + 0.5))
    wait_ticks(4)
    br = nbt(*shaft, 'Bracket')
    out.append(('a wooden bracket clicked on the shaft goes into its data (facing up, type shaft)',
                'wooden_bracket' in br and 'facing: "up"' in br and 'type: "shaft"' in br, br))
    out.append(('one wooden bracket used', count_of('create:wooden_bracket') == 1, str(count_of('create:wooden_bracket'))))
    out.append(('the shaft still turns', '16' in nbt(x + 3, Y, z, 'Speed'), nbt(x + 3, Y, z, 'Speed')))
    cmd(f'tp @s {x + 2.5} {Y} {z + 2.2} 180 30')
    time.sleep(1.0)
    shot('bracket_shaft_wooden')
    # A metal one replaces it; the wooden one comes back.
    to_hand('create:metal_bracket')
    look_click((x + 2.5, Y + 0.62, z + 0.5))
    wait_ticks(4)
    br = nbt(*shaft, 'Bracket')
    out.append(('a metal bracket replaces it; the wooden one comes back',
                'metal_bracket' in br and count_of('create:wooden_bracket') == 2 and count_of('create:metal_bracket') == 0,
                f'{br} / wooden {count_of("create:wooden_bracket")}'))
    time.sleep(0.5)
    shot('bracket_shaft_metal')
    # A straight fluid pipe gets a wooden one on its side.
    pz = z + 5
    for dx in (1, 2, 3):
        cmd(f'setblock {x + dx} {Y} {pz} create:fluid_pipe[east=true,west=true,north=false,south=false,up=false,down=false]')
    wait_ticks(5)
    cmd(f'tp @s {x + 2.5} {Y} {pz + 2.2} 180 20')
    time.sleep(0.4)
    to_hand('create:wooden_bracket')
    look_click((x + 2.5, Y + 0.5, pz + 0.76))
    wait_ticks(4)
    br = nbt(x + 2, Y, pz, 'Bracket')
    out.append(('a wooden bracket on the pipe\'s side (type pipe)', 'wooden_bracket' in br and 'type: "pipe"' in br, br))
    time.sleep(0.5)
    shot('bracket_pipe')
    # On stone: nothing is placed.
    to_hand('create:wooden_bracket')
    cmd(f'tp @s {x + 8.5} {Y} {z + 10.5} 180 60')
    time.sleep(0.4)
    look_click((x + 8.5, Y - 0.01, z + 8.5))
    out.append(('a bracket clicked on stone places no block', 'air' in block(x + 8, Y, z + 8)
                and count_of('create:wooden_bracket') == 1, block(x + 8, Y, z + 8)))
    # Saved and opened again.
    reload_world()
    cmd('gamemode survival')
    br = nbt(*shaft, 'Bracket')
    out.append(('after a reload the shaft keeps its bracket', 'metal_bracket' in br, br))
    cmd(f'tp @s {x + 2.5} {Y} {z + 2.2} 180 30')
    time.sleep(1.5)
    shot('bracket_shaft_reloaded')
    # A wrench takes it off (to the inventory).
    cmd(f'tp @s {x + 2.5} {Y} {z + 2.0} 180 50')
    time.sleep(0.4)
    to_hand('create:wrench')
    look_click((x + 2.5, Y + 0.62, z + 0.5))
    wait_ticks(4)
    br = nbt(*shaft, 'Bracket')
    out.append(('a wrench takes the bracket off into the inventory; the shaft stays as it was',
                'bracket' not in br and count_of('create:metal_bracket') == 1 and 'axis=x' in block(*shaft),
                f'{br!r} / {block(*shaft)}'))
    # Mining the bracketed pipe drops its bracket.
    mine_at(x + 2, Y, pz, (x + 2.5, Y + 0.5, pz + 0.7), (x + 2.5, Y, pz + 2.0))
    out.append(('the mined pipe drops its bracket (or the player picked it up)',
                items_near('create:wooden_bracket', x + 2, Y, pz) or count_of('create:wooden_bracket') == 2,
                f'{block(x + 2, Y, pz)} / wooden {count_of("create:wooden_bracket")}'))
    return out


# --- Bells. ---

def ring_time(pos):
    m = re.search(r'RingTime: (-?\d+)L', nbt(*pos))
    return int(m.group(1)) if m else None


def f2_bells():
    out = []
    x0, z0 = X0 + 80, Z0
    start(x0, z0, ['create:peculiar_bell 3', 'minecraft:lever 1', 'minecraft:iron_pickaxe 1'])
    # On the floor, the player south of it looking north.
    x, z = x0 + 3, z0 + 3
    place_on_floor('create:peculiar_bell', x, z, (x + 0.5, z + 3.5, 180))
    st = block(x, Y, z)
    out.append(('a peculiar bell placed on the floor (attachment floor, facing north)',
                'peculiar_bell' in st and prop(st, 'attachment') == 'floor' and prop(st, 'facing') == 'north', st))
    # Rung from its south side: the bell swings.
    to_hand_empty()
    cmd(f'tp @s {x + 0.5} {Y} {z + 2.5} 180 10')
    time.sleep(0.4)
    cmd('tick rate 5')
    look_click((x + 0.5, Y + 0.45, z + 0.82))
    t1 = ring_time((x, Y, z))
    time.sleep(1.2)
    shot('bell_swing')
    cmd('tick rate 20')
    out.append(('an empty-hand click on its side rings it (RingTime set)', t1 is not None, nbt(x, Y, z)))
    # From the top: no ring (`canRingFrom`).
    wait_ticks(80)
    cmd(f'tp @s {x + 0.5} {Y + 1} {z + 1.5} 180 70')
    time.sleep(0.4)
    look_click((x + 0.5, Y + 0.99, z + 0.5))
    out.append(('a click on its top does not ring it', ring_time((x, Y, z)) == t1, str(ring_time((x, Y, z)))))
    # A lever beside it rings it.
    place_on_floor('minecraft:lever', x + 1, z, (x + 1.5, z + 2.5, 180))
    cmd(f'tp @s {x + 1.5} {Y} {z + 2.5} 180 40')
    time.sleep(0.4)
    before = ring_time((x, Y, z))
    flip_lever(x + 1, Y, z)
    wait_ticks(6)
    after = ring_time((x, Y, z))
    out.append(('a lever beside it rings it (powered)', after is not None and after != before
                and prop(block(x, Y, z), 'powered') == 'true', f'{before} -> {after} {block(x, Y, z)}'))
    # On a wall: single_wall, facing away from the wall.
    wx, wz = x0 + 8, z0 + 3
    cmd(f'setblock {wx} {Y + 1} {wz} minecraft:stone')
    place_against('create:peculiar_bell', wx, Y + 1, wz, 'south', (wx + 0.5, Y, wz + 3.0))
    st = block(wx, Y + 1, wz + 1)
    out.append(('a bell placed on a wall hangs from it (single_wall, facing north)',
                prop(st, 'attachment') == 'single_wall' and prop(st, 'facing') == 'north', st))
    cmd(f'tp @s {wx + 0.5} {Y} {wz + 3.5} 180 -10')
    time.sleep(1.0)
    shot('bell_wall')
    # Above soul fire it turns haunted.
    hx, hz = x0 + 12, z0 + 3
    cmd(f'setblock {hx} {Y - 1} {hz + 1} minecraft:soul_sand')
    cmd(f'setblock {hx} {Y} {hz + 1} minecraft:soul_fire')
    cmd(f'setblock {hx} {Y + 1} {hz} minecraft:stone')
    place_against('create:peculiar_bell', hx, Y + 1, hz, 'south', (hx + 0.5, Y, hz + 3.5))
    wait_ticks(10)
    st = block(hx, Y + 1, hz + 1)
    out.append(('a peculiar bell above soul fire turns into a haunted bell', 'haunted_bell' in st, st))
    # Rung from its east side: souls show where mobs could spawn.
    to_hand_empty()
    cmd(f'tp @s {hx + 2.5} {Y} {hz + 1.5} 90 0')
    time.sleep(0.4)
    look_click((hx + 0.82, Y + 1.4, hz + 1.5))
    t = ring_time((hx, Y + 1, hz + 1))
    out.append(('the haunted bell rings', t is not None and 'EffectTicks' in nbt(hx, Y + 1, hz + 1), nbt(hx, Y + 1, hz + 1)))
    # Rung again inside its recharge: refused.
    look_click((hx + 0.82, Y + 1.4, hz + 1.5))
    out.append(('rung again within 65 ticks: no ring', ring_time((hx, Y + 1, hz + 1)) == t,
                f'{t} -> {ring_time((hx, Y + 1, hz + 1))}'))
    cmd(f'tp @s {hx + 0.5} {Y + 4} {hz + 6.5} 180 35')
    for i in range(3):
        time.sleep(0.6)
        shot(f'haunted_pulse_{i}')
    # A held haunted bell pulses around the player.
    cmd('give @s create:haunted_bell 1')
    cmd(f'tp @s {x0 + 8.5} {Y} {z0 + 11.5} 0 60')
    time.sleep(0.4)
    to_hand('create:haunted_bell')
    time.sleep(2.0)
    shot('haunted_held')
    # Mined, the floor bell drops itself (picked up).
    n = count_of('create:peculiar_bell')
    mine_at(x, Y, z, (x + 0.5, Y + 0.45, z + 0.82), (x + 0.5, Y, z + 2.0))
    out.append(('a mined bell drops itself', 'air' in block(x, Y, z)
                and (count_of('create:peculiar_bell') == n + 1 or items_near('create:peculiar_bell', x, Y, z)),
                f'{block(x, Y, z)} {count_of("create:peculiar_bell")}'))
    return out


# --- Schematicannon checklist on a clipboard. ---

def f2_cannon_clipboard():
    from ingame_checks import sc2 as _sc2
    out = []
    x0 = _sc2.X0 + 120
    _sc2.write_file()
    _sc2.setup_area(x0, _sc2.Z0)
    floor = (x0 + 3, Y - 1, _sc2.Z0 - 14)
    anchor = _sc2.prepare_schematic(floor, x0)
    out.append(('the schematic deploys', anchor is not None, str(anchor)))
    if not anchor:
        return out
    cannon = (x0 + 4, Y, _sc2.Z0 + 6)
    cmd('gamemode survival')
    cmd('give @s create:clipboard 1')
    out.append(('the player places a cannon', _sc2.place_cannon(cannon), block(*cannon)))
    screen = _sc2.open_cannon(cannon)
    out.append(('the cannon screen opens', screen not in (None, 'playing'), str(screen)))
    _sc2.put('create:schematic', _sc2.SLOT_SCHEMATIC)
    _sc2.put('create:clipboard', _sc2.SLOT_BOOK)
    wait_ticks(40)
    items = nbt(*cannon, 'Items')
    out.append(('a clipboard in the list printer comes out as a written, read-only clipboard checklist',
                'create:clipboard' in items and 'read_only: 1b' in items and 'type: "written"' in items
                and 'block.minecraft.stone_bricks' in items, items[:400]))
    ctl('click-slot', _sc2.SLOT_LIST, 'shift')
    time.sleep(0.3)
    ctl('close', check=False)
    time.sleep(0.3)
    inv = cmd('data get entity @s Inventory')
    out.append(('the player takes it out (icons and amounts on its lines)',
                'create:clipboard_content' in inv and 'item_amount: 2' in inv, inv[-300:]))
    to_hand('create:clipboard')
    ctl('look', 0, -60)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    time.sleep(1.0)
    out.append(('opened, it shows the checklist (screenshot)', True, shot('cannon_clipboard', hud=True)))
    ctl('close', check=False)
    return out


# --- Template blocks. ---

def f2_templates():
    out = []
    x0, z0 = X0 + 120, Z0
    start(x0, z0, ['create:train_trapdoor 1', 'create:experience_block 1', 'create:andesite_ladder 3',
                   'create:andesite_bars 2', 'create:andesite_scaffolding 3', 'minecraft:iron_pickaxe 1'])
    # Train trapdoor: opened and closed by hand.
    x, z = x0 + 2, z0 + 3
    place_on_floor('create:train_trapdoor', x, z, (x + 0.5, z + 2.5, 180))
    st = block(x, Y, z)
    to_hand_empty()
    look_click((x + 0.5, Y + 0.1, z + 0.5))
    opened = block(x, Y, z)
    look_click((x + 0.5, Y + 0.5, z + 0.9))
    closed = block(x, Y, z)
    out.append(('a train trapdoor placed by the player opens and closes by hand',
                'train_trapdoor' in st and prop(opened, 'open') == 'true' and prop(closed, 'open') == 'false',
                f'{st} / {opened} / {closed}'))
    # Experience block: placed, mined with a pickaxe, drops itself.
    ex = x0 + 5
    place_on_floor('create:experience_block', ex, z, (ex + 0.5, z + 2.5, 180))
    placed = block(ex, Y, z)
    cmd(f'tp @s {ex + 0.5} {Y} {z + 2.5} 180 30')
    time.sleep(0.8)
    shot('experience_block')
    mine_at(ex, Y, z, (ex + 0.5, Y + 0.5, z + 0.99), (ex + 0.5, Y, z + 2.0))
    out.append(('an experience block placed and mined drops itself', 'experience_block' in placed
                and (count_of('create:experience_block') == 1 or items_near('create:experience_block', ex, Y, z)),
                f'{placed} / {count_of("create:experience_block")}'))
    # Metal ladders on a wall three high, climbed.
    lx, lz = x0 + 8, z0 + 3
    for dy in range(3):
        cmd(f'setblock {lx} {Y + dy} {lz} minecraft:stone')
    for dy in range(3):
        place_against('create:andesite_ladder', lx, Y + dy, lz, 'south', (lx + 0.5, Y, lz + 2.8))
    ladders = [block(lx, Y + dy, lz + 1) for dy in range(3)]
    out.append(('three andesite ladders on the wall', all('andesite_ladder' in s for s in ladders), str(ladders)))
    cmd(f'tp @s {lx + 0.5} {Y} {lz + 1.5} 180 -20')
    time.sleep(0.5)
    ctl('key', 'w', 'down')
    time.sleep(1.5)
    ctl('key', 'w', 'up')
    ypos = re.findall(r'(-?\d+(?:\.\d+)?)d', cmd('data get entity @s Pos'))
    climbed = float(ypos[1]) - Y if len(ypos) == 3 else 0
    out.append(('walking into them climbs', climbed > 0.8, f'{climbed:+.2f}'))
    time.sleep(0.5)
    cmd(f'tp @s {lx + 0.5} {Y} {lz + 4.5} 180 -10')
    time.sleep(0.8)
    shot('ladders')
    # The wall behind the lower two goes: they hang under the top one (`MetalLadderBlock.canSurvive`).
    cmd(f'setblock {lx} {Y} {lz} minecraft:air')
    cmd(f'setblock {lx} {Y + 1} {lz} minecraft:air')
    wait_ticks(5)
    ladders = [block(lx, Y + dy, lz + 1) for dy in range(3)]
    out.append(('with the wall behind them gone, the lower ladders hang under the top one',
                all('andesite_ladder' in s for s in ladders), str(ladders)))
    # Bars side by side join.
    bx, bz = x0 + 2, z0 + 9
    place_on_floor('create:andesite_bars', bx, bz, (bx + 0.5, bz + 2.5, 180))
    place_on_floor('create:andesite_bars', bx + 1, bz, (bx + 1.5, bz + 2.5, 180))
    a, b = block(bx, Y, bz), block(bx + 1, Y, bz)
    out.append(('two andesite bars side by side join (east / west)',
                prop(a, 'east') == 'true' and prop(b, 'west') == 'true', f'{a} / {b}'))
    cmd(f'tp @s {bx + 1.0} {Y} {bz + 3.0} 180 10')
    time.sleep(0.8)
    shot('bars')
    # Scaffolding: a column of three by clicks; its bottom mined, the rest stays.
    sx, sz = x0 + 10, z0 + 10
    place_on_floor('create:andesite_scaffolding', sx, sz, (sx + 0.5, sz + 2.5, 180))
    first = block(sx, Y, sz)
    wait_ticks(10)
    first = f'{first} -> {block(sx, Y, sz)} held {count_of("create:andesite_scaffolding")}'
    # ScaffoldingBlockItem: a click on a side face climbs the column (the top face extends it sideways).
    # Aimed at the frame's top rim: Horizon's client makes only vanilla scaffolding a full outline while
    # its item is held (ENGINE_REQUESTS), so a click on the open middle goes through to the floor.
    for dy in (0, 1):
        cmd(f'tp @s {sx + 0.5} {Y} {sz + 2.5}')
        time.sleep(0.4)
        to_hand('create:andesite_scaffolding')
        look_click((sx + 0.5, Y + 0.95, sz + 0.99))
    column = [block(sx, Y + dy, sz) for dy in range(3)]
    out.append(('three andesite scaffoldings stacked by clicks', all('andesite_scaffolding' in s for s in column), f'{column} first {first}'))
    cmd(f'tp @s {sx + 0.5} {Y} {sz + 3.5} 180 -10')
    time.sleep(0.8)
    shot('scaffolding')
    mine_at(sx, Y, sz, (sx + 0.5, Y + 0.95, sz + 0.99), (sx + 0.5, Y, sz + 2.0))
    wait_ticks(20)
    column = [block(sx, Y + dy, sz) for dy in range(3)]
    out.append(('its bottom mined, the two above stay (metal scaffolding never falls)',
                'air' in column[0] and all('andesite_scaffolding' in s for s in column[1:]), str(column)))
    return out


CHECKS = {'f2_placard': f2_placard, 'f2_brackets': f2_brackets, 'f2_bells': f2_bells,
          'f2_cannon_clipboard': f2_cannon_clipboard, 'f2_templates': f2_templates}
SMOKE = []

