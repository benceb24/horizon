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


def cart_still(x0, z0, limit=600, dx=18):
    last = cart_x(x0, z0, dx)
    for _ in range(limit // 10):
        wait_ticks(10)
        now = cart_x(x0, z0, dx)
        if now is None or last is not None and abs(now - last) < 0.01:
            return now
        last = now
    return last


def goto(x, y, z):
    """Moves the player there (the server's `/tp` too: right after a gamemode change the
    client's own move doesn't hold)."""
    cmd(f'tp @s {x} {y} {z}')
    time.sleep(0.2)
    ctl('tp', x, y, z)


def walk(x, z, yaw, seconds=1.0):
    goto(x, Y, z)
    walk_into(x, z, yaw, seconds)


def click_at(point, eye, item=None, count=1):
    """A right click on `point` from `eye` (feet position), holding `item` (empty hand without)."""
    if item:
        hold(item, count)
    else:
        to_hand_empty()
    goto(*eye)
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
    goto(x + 2.5, Y, r + 0.5)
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
    goto(x + 2.5, Y, r + 0.5)
    time.sleep(0.5)
    ctl('look-at', x + 4.0, Y + 0.3, r + 0.5)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(10)


def glue(a, b, face, stand):
    """Super glue from block a to block b (a click on `face` of each), standing at `stand`, so the cart
    assembler takes them with its anchor (Create 0.5: only glued blocks go along)."""
    hold('create:super_glue', 1)
    goto(*stand)
    time.sleep(0.5)
    for at in (a, b):
        ctl('look-at-block', *at, face)
        wait_ticks(4)
        ctl('mouse', 'right', 'click')
        wait_ticks(4)
    said = action_bar()
    return said if ('Applying' in said or 'success' in said) else ''  # noqa: E501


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
    click_at((x + 4.5, Y + 1.5, r + 1.0), (x + 6.5, Y, side + 1.5), 'create:mechanical_roller')
    roller = block(x + 4, Y + 1, side)
    if 'mechanical_roller' not in roller:
        near = {(dx, dy, dz): block(x + 4 + dx, Y + 1 + dy, r + dz) for dx in (-1, 0, 1, 2) for dy in (-1, 0, 1) for dz in (0, 1, 2)}
        roller += ' near: ' + str({k: v for k, v in near.items() if 'air' not in v and 'stone' != v[10:15]})[:400]
        roller += ' ' + shot('roller_place_debug')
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
    glued = glue((x + 4, Y + 2, r), (x + 4, Y + 1, side), 'south', (x + 4.5, Y, side + 2.5))
    out.append(('super glue joins the chest, the casing and the roller', bool(glued), glued or action_bar()))
    cart_on(x, r)
    power(x, r)
    cmd('gamemode survival')
    taken = block(x + 4, Y + 1, side)
    out.append(('the cart took the roller with the assembler powered', 'air' in taken, taken))
    walk(x + 2.6, r + 0.5, -90, 1.2)
    goto(x + 8.5, Y + 1, side + 4.5)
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
    goto(end - 1.5 if end else x + 12, Y + 1, side + 3.5)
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
    goto(x + 5.5, Y + 2, g + 3.5)
    ctl('look-at', x + 3.5, Y + 1.5, g + 1)
    out.append(('a screenshot of the rollers on the ground', True, shot('roller_ground')))
    cmd('gamemode creative')
    return out


def survival_mine(x, y, z, tool='minecraft:diamond_pickaxe', seconds=4.0):
    """A survival player breaks the block at x y z with `tool` (from its north side)."""
    hold(tool, 1)
    cmd('gamemode survival')
    mine(x, y, z, seconds)
    wait_ticks(10)
    cmd('gamemode creative')
    return 'air' in block(x, y, z) or 'piston_head' in block(x, y, z)


def check_removed_running():
    """A piston, a rope pulley and a clockwork bearing broken by a survival player while they move
    their structure: the structure is put down where it was (snapped to the grid), not left in the
    air; the piston's head and poles go back too (`MechanicalPistonBlockEntity.remove`)."""
    out = []
    x, z = 3600, 40
    arena(x, z)
    # The piston: poles behind, planks in front, turning; broken after a second.
    r = z + 2
    for i in range(3):
        cmd(f'setblock {x + 1 + i} {Y} {r} create:piston_extension_pole[facing=east]')
    cmd(f'setblock {x + 4} {Y} {r} create:mechanical_piston[facing=east,state=retracted,axis_along_first=false]')
    cmd(f'setblock {x + 5} {Y} {r} minecraft:oak_planks')
    cmd(f'setblock {x + 4} {Y} {r + 1} create:shaft[axis=z]')
    cmd(f'setblock {x + 4} {Y} {r + 2} create:creative_motor[facing=north]{{ScrollValue:16}}')
    wait_ticks(20)
    moving = 'air' in block(x + 5, Y, r)
    out.append(('the piston pushes the planks out', moving, block(x + 5, Y, r)))
    broke = survival_mine(x + 4, Y, r)
    wait_ticks(20)
    row = [block(x + i, Y, r) for i in range(5, 10)]
    planks = [x + 5 + i for i, b in enumerate(row) if 'oak_planks' in b]
    head = [x + 5 + i for i, b in enumerate(row) if 'mechanical_piston_head' in b]
    out.append(('broken while running, the piston puts the planks down in front',
                broke and len(planks) == 1, f'{row}'))
    out.append(('its head goes back right behind the planks', bool(planks) and head == [planks[0] - 1], f'{row}'))
    goto(x + 6.5, Y + 1, r + 4.5)
    ctl('look-at', x + 6.5, Y, r + 0.5)
    out.append(('a screenshot of the broken piston row', True, shot('removed_piston')))

    # The rope pulley: planks on a rope, lowering; the pulley broken.
    p = z + 8
    cmd(f'setblock {x + 4} {Y + 5} {p} create:rope_pulley[axis=x]')
    cmd(f'setblock {x + 4} {Y + 4} {p} minecraft:oak_planks')
    cmd(f'setblock {x + 3} {Y + 5} {p} create:creative_motor[facing=east]{{ScrollValue:16}}')
    wait_ticks(30)
    lowered = 'air' in block(x + 4, Y + 4, p)
    out.append(('the pulley lowers the planks', lowered, block(x + 4, Y + 4, p)))
    cmd(f'setblock {x + 4} {Y + 4} {p - 1} minecraft:stone')
    cmd('gamemode survival')
    hold('minecraft:diamond_axe', 1)
    aim = None
    # Two tries: on a loaded machine the first press can start before the move has settled.
    for _ in range(2):
        goto(x + 4.5, Y + 5, p - 0.5)
        time.sleep(0.8)
        ctl('look-at', x + 4.5, Y + 5.5, p)
        time.sleep(0.3)
        aim = ctl('looking-at')
        ctl('mouse', 'left', 'down')
        end = time.time() + 6
        while time.time() < end and 'air' not in block(x + 4, Y + 5, p):
            time.sleep(0.05)
        ctl('mouse', 'left', 'up')
        if 'air' in block(x + 4, Y + 5, p):
            break
    cmd('gamemode creative')
    wait_ticks(20)
    column = [block(x + 4, Y + i, p) for i in range(0, 5)]
    out.append(('broken while lowering, the pulley puts the planks down in the column',
                'air' in block(x + 4, Y + 5, p) and sum('oak_planks' in b for b in column) == 1,
                f'{column} pulley: {block(x + 4, Y + 5, p)} aim: {json.dumps((aim or {}).get("block"))[:120]}'))

    # The clockwork bearing: its hand up and turning; the bearing broken.
    c = z + 13
    cmd(f'setblock {x + 4} {Y + 1} {c} create:clockwork_bearing[facing=up]')
    cmd(f'setblock {x + 4} {Y + 2} {c} minecraft:oak_planks')
    cmd(f'setblock {x + 4} {Y} {c} create:creative_motor[facing=up]{{ScrollValue:8}}')
    wait_ticks(30)
    up = nbt(x + 4, Y + 1, c, 'Running')
    out.append(('the clockwork bearing raised its hand', '1b' in up, up))
    broke = survival_mine(x + 4, Y + 1, c)
    wait_ticks(20)
    hand = block(x + 4, Y + 2, c)
    out.append(('broken while running, its hand is put down above it', broke and 'oak_planks' in hand, hand))
    return out


def check_cart_chest():
    """A drill on a chest minecart's contraption keeps what it breaks in the cart's own chest
    (`MountedContraption.addExtraInventories`)."""
    out = []
    x, z = 3600, 80
    arena(x, z)
    r = z + 4
    out.append(('the assembler is on the rail', 'cart_assembler' in cart_row(x, r), block(x + 4, Y, r)))
    cmd(f'setblock {x + 4} {Y + 1} {r} create:mechanical_drill[facing=east]')
    cmd(f'setblock {x + 9} {Y + 1} {r} minecraft:cobblestone')
    cart_on(x, r, chest=True)
    power(x, r)
    out.append(('the chest cart took the drill', 'air' in block(x + 4, Y + 1, r), block(x + 4, Y + 1, r)))
    walk(x + 2.6, r + 0.5, -90, 1.2)
    for _ in range(25):
        wait_ticks(10)
        if 'air' in block(x + 9, Y + 1, r) and (cart_x(x, r) or 0) > x + 10:
            break
    items = cmd(f'data get entity @e[type=chest_minecart,x={x},y={Y - 2},z={r},dx=18,dy=6,dz=1,limit=1,sort=nearest] Items')
    out.append(('the drill broke the cobblestone', 'air' in block(x + 9, Y + 1, r), block(x + 9, Y + 1, r)))
    out.append(('what it broke is in the cart\'s chest', 'cobblestone' in items, items[:200]))
    return out


def check_fluid_interface():
    """A tank on a cart contraption, filled by a survival player with a water bucket, drains through
    a moving fluid interface into a standing one as the cart passes: the contraption waits at the
    interface, a pump draws the water into a tank behind it."""
    out = []
    x, z = 3600, 120
    arena(x, z)
    r = z + 8
    out.append(('the assembler is on the rail', 'cart_assembler' in cart_row(x, r), block(x + 4, Y, r)))
    cmd(f'setblock {x + 4} {Y + 1} {r} create:andesite_casing')
    cmd(f'setblock {x + 4} {Y + 1} {r - 1} create:portable_fluid_interface[facing=north]')
    cmd(f'setblock {x + 4} {Y + 2} {r} create:fluid_tank')
    # The standing side: interface facing south, a pump drawing from it into a tank, a motor.
    cmd(f'setblock {x + 9} {Y + 1} {r - 3} create:portable_fluid_interface[facing=south]')
    cmd(f'setblock {x + 9} {Y + 1} {r - 4} create:mechanical_pump[facing=north]')
    cmd(f'setblock {x + 9} {Y + 1} {r - 5} create:fluid_tank')
    cmd(f'setblock {x + 10} {Y + 1} {r - 4} create:cogwheel[axis=z]')
    cmd(f'setblock {x + 10} {Y + 1} {r - 5} create:creative_motor[facing=south]{{ScrollValue:64}}')
    # A survival player pours two buckets into the cart's tank.
    cmd('gamemode survival')
    for _ in range(2):
        click_at((x + 4.5, Y + 2.5, r + 1.0), (x + 4.5, Y + 1, r + 2.6), 'minecraft:water_bucket')
        wait_ticks(4)
    cmd('gamemode creative')
    held = nbt(x + 4, Y + 2, r, 'Fluids')
    out.append(('two water buckets fill the cart\'s tank', '2000' in held, held))
    glued = glue((x + 4, Y + 1, r - 1), (x + 4, Y + 2, r), 'north', (x + 4.5, Y, r - 3.5))
    out.append(('super glue joins the interface, the casing and the tank', bool(glued), glued or action_bar()))
    cart_on(x, r)
    power(x, r)
    out.append(('the cart took the tank and the interface', 'air' in block(x + 4, Y + 2, r), block(x + 4, Y + 2, r)))
    walk(x + 2.6, r + 0.5, -90, 1.2)
    waited = None
    lit = ''
    for _ in range(40):
        wait_ticks(5)
        at = cart_x(x, r)
        t = nbt(x + 9, Y + 1, r - 3, 'Timer')
        if at is not None and abs(at - (x + 9.5)) < 0.8 and waited is None:
            waited = at
            lit = t
            goto(x + 11.5, Y + 2, r + 2.5)
            ctl('look-at', x + 9.5, Y + 1.5, r - 1.5)
            shot('fluid_interface_connected')
        got = nbt(x + 9, Y + 1, r - 5, 'Fluids')
        if 'water' in got and (at or 0) > x + 11:
            break
    got = nbt(x + 9, Y + 1, r - 5, 'Fluids')
    out.append(('the cart waits at the standing interface', waited is not None, f'{waited} timer {lit}'))
    out.append(('the water goes through the interfaces into the standing tank', 'water' in got, got))
    return out


def click_cart(cx, r):
    """A right click on the cart at cx on row r from two blocks south, the crosshair moved up the cart
    until it is on it; the aim is returned."""
    goto(cx, Y, r + 2.4)
    time.sleep(0.4)
    aim = None
    for dy in (0.4, 0.55, 0.25):
        ctl('look-at', cx, Y + dy, r + 0.5)
        time.sleep(0.3)
        aim = ctl('looking-at')
        if (aim or {}).get('kind') == 'entity':
            break
    ctl('mouse', 'right', 'click')
    wait_ticks(6)
    return aim


def check_coupling():
    """A survival player couples a cart contraption, rolled off its assembler, to a plain cart behind it
    (a click on each with a coupling, which it uses up); pushed, the pair keeps its distance (Create's
    whole-block length at the click); a wrench takes the coupling off and gives it back. (On the
    assembler the cart can't be clicked: the assembler's outline covers it, in Create too.)"""
    out = []
    x, z = 3600, 160
    arena(x + 17, z)
    arena(x, z)
    r = z + 4
    out.append(('the assembler is on the rail', 'cart_assembler' in cart_row(x, r, 30), block(x + 4, Y, r)))
    cmd(f'setblock {x + 4} {Y + 1} {r} create:andesite_casing')
    cart_on(x, r)
    power(x, r)
    walk(x + 2.6, r + 0.5, -90, 1.0)
    cart_still(x, r, dx=34)
    wait_ticks(60)
    front = cart_still(x, r, dx=34)
    # A plain cart a few blocks behind it.
    behind = int(front or x + 15) - 4
    hold('minecraft:minecart', 1)
    goto(behind + 0.5, Y, r + 2.4)
    time.sleep(0.5)
    ctl('look-at', behind + 0.5, Y + 0.06, r + 0.5)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(10)

    def xs():
        found = []
        for sel in ('sort=nearest', 'sort=furthest'):
            said = cmd(f'data get entity @e[type=minecart,x={x},y={Y - 2},z={r},dx=34,dy=6,dz=1,limit=1,{sel}] Pos')
            if '[' in said:
                try:
                    found.append(float(said.split('[')[1].split(',')[0].rstrip('d')))
                except ValueError:
                    pass
        return sorted(found)

    before = xs()
    out.append(('two carts on the row, the contraption rolled off', len(before) == 2 and front is not None
                and front > x + 8, f'{before} front {front}'))
    cmd('gamemode survival')
    cmd('clear @s create:minecart_coupling')
    hold('create:minecart_coupling', 2)
    for cx in reversed(before):
        aim = click_cart(cx, r)
        out.append((f'the crosshair is on the cart at {cx:.1f}', (aim or {}).get('kind') == 'entity',
                    json.dumps((aim or {}).get('entity'))[:160]))
    # Create's length is the whole blocks between them at the click; read from before the clicks,
    # as the coupling starts pulling them to it at once.
    want = max(2, int(before[1] - before[0])) if len(before) == 2 else 3
    left = count_of('create:minecart_coupling')
    cmd('gamemode creative')
    out.append(('the coupling was used up', left == 1, f'{left} left'))
    # Pushed west by a player walking into the contraption from its far side.
    walk(before[1] + 1.2 if before else x + 16, r + 0.5, 90, 1.0)
    wait_ticks(40)
    cart_still(x, r, dx=34)
    after = xs()
    gap = after[1] - after[0] if len(after) == 2 else None
    moved = len(after) == 2 and len(before) == 2 and after[0] < before[0] - 1.0 and after[1] < before[1] - 1.0
    out.append(('pushed, both carts move', moved, f'{before} -> {after}'))
    out.append((f'and keep their distance ({want} blocks)', gap is not None and abs(gap - want) < 0.5, f'gap {gap}'))
    goto((after[0] if after else x + 10) + 1.5, Y + 1.5, r + 3.5)
    ctl('look-at', (after[0] if after else x + 10) + 1.5, Y + 0.5, r + 0.5)
    out.append(('a screenshot of the coupled carts', True, shot('coupled')))
    cmd('gamemode survival')
    cmd('clear @s create:minecart_coupling')
    if len(after) == 2:
        hold('create:wrench', 1)
        click_cart(after[0], r)
    back = count_of('create:minecart_coupling')
    cmd('gamemode creative')
    out.append(('a wrench takes the coupling off and gives it back', back == 1, f'{back}'))
    walk((after[1] if after else x + 16) + 1.2, r + 0.5, 90, 0.5)
    wait_ticks(30)
    loose = xs()
    out.append(('then pushed, the contraption no longer keeps the plain cart at the length',
                len(loose) == 2 and len(after) == 2 and loose[1] < after[1] - 0.5 and abs((loose[1] - loose[0]) - want) > 0.3,
                f'{after} -> {loose}'))
    return out


CHECKS = {
    'roller': check_roller,
    'removed_running': check_removed_running,
    'cart_chest': check_cart_chest,
    'fluid_interface': check_fluid_interface,
    'coupling': check_coupling,
}
SMOKE = []
