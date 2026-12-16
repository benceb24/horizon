"""In-game checks of package Q4 (see ingame.py; helpers in ingame_lib.py): one contraption on two coupled
carts, the sticker, sliding doors on an elevator cabin, and redstone contacts carried by a piston and a
bearing. Area: x 0-2000, z 23000."""
from ingame_lib import *  # noqa: F401,F403
from ingame_checks.c2 import cart_x, glue, goto  # noqa: E402

SHOTS = Path('/home/benceb/workspaces/horizon/.local/create-95/shots/q4')
Z = 23000


def shot(name, at=None, look=None):
    """A screenshot without the HUD, from `at` looking at `look` when given."""
    SHOTS.mkdir(parents=True, exist_ok=True)
    if at:
        goto(*at)
        time.sleep(0.5)
    if look:
        ctl('look-at', *look)
        time.sleep(0.6)
    path = SHOTS / f'{name}.png'
    clean_shot(path)
    return str(path)


def carts_in(x0, z0, dx, dz):
    """The positions of the minecarts in the box from (x0, Y - 2, z0)."""
    out = cmd(f'execute as @e[type=minecart,x={x0},y={Y - 2},z={z0},dx={dx},dy=6,dz={dz}] run data get entity @s Pos')
    found = []
    for part in out.split('[')[1:]:
        try:
            found.append([float(v.strip().rstrip('d')) for v in part.split(']')[0].split(',')])
        except ValueError:
            pass
    return found


def place_cart(x, y, z):
    """A click with a minecart on the rail at x y z, standing on the rail 1.5 blocks west of it."""
    hold('minecraft:minecart', 1)
    goto(x - 1.0, Y, z + 0.5)
    time.sleep(0.5)
    ctl('look-at', x + 0.3, y + 0.1, z + 0.5)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(10)


def find_block(name, xs, ys, zs):
    for xx in xs:
        for yy in ys:
            for zz in zs:
                if name in block(xx, yy, zz):
                    return (xx, yy, zz)
    return None


def check_coupled_carts():
    """A chest platform built over two cart assemblers with a cart in each: powered, they couple the two
    carts and the platform rides both (Create's `CouplingContraption`). It runs east, round a curve and
    south, turning to face along the carts; it keeps going through a save and reload; on two
    unpowered assemblers at the end it comes apart there, turned south, with the chest's items."""
    out = []
    x, z = 100, Z
    r = z + 2
    cmd('ride @s dismount')
    arena(x, z)
    # The line: east along r, a curve, south along x + 14; stone stops at both ends.
    cmd(f'fill {x + 1} {Y} {r} {x + 13} {Y} {r} minecraft:rail[shape=east_west]')
    cmd(f'setblock {x + 14} {Y} {r} minecraft:rail[shape=south_west]')
    cmd(f'fill {x + 14} {Y} {r + 1} {x + 14} {Y} {r + 13} minecraft:rail[shape=north_south]')
    cmd(f'setblock {x} {Y} {r} minecraft:stone')
    cmd(f'setblock {x + 14} {Y} {r + 14} minecraft:stone')
    # Powered rails on both legs (redstone blocks in the floor) keep the pair going round the
    # curve, which costs a coupled pair speed.
    cmd(f'fill {x + 9} {Y - 1} {r} {x + 11} {Y - 1} {r} minecraft:redstone_block')
    cmd(f'fill {x + 9} {Y} {r} {x + 11} {Y} {r} minecraft:powered_rail[shape=east_west,powered=true]')
    cmd(f'fill {x + 14} {Y - 1} {r + 2} {x + 14} {Y - 1} {r + 5} minecraft:redstone_block')
    cmd(f'fill {x + 14} {Y} {r + 2} {x + 14} {Y} {r + 5} minecraft:powered_rail[shape=north_south,powered=true]')
    # Two launching assemblers (controller rail, backwards: east), unpowered for now.
    for ax in (x + 3, x + 6):
        cmd(f'setblock {ax} {Y} {r} create:cart_assembler[shape=east_west,rail_type=controller_rail,'
            'backwards=true,powered=false]')
    # Two plain ones at the end: unpowered regular rails take contraptions apart.
    for az in (r + 10, r + 13):
        cmd(f'setblock {x + 14} {Y} {az} create:cart_assembler[shape=north_south,rail_type=regular,powered=false]')
    # The carts first: the player can't stand under the platform.
    for ax in (x + 3, x + 6):
        place_cart(ax, Y, r)
    carts = carts_in(x, r, 16, 1)
    raw = cmd(f'execute as @e[type=minecart,x={x},y={Y - 2},z={r},dx=16,dy=6,dz=1] run data get entity @s Pos')
    out.append(('a cart in each assembler', len(carts) == 2, f'{carts} {raw[:200]}'))
    cmd(f'fill {x + 3} {Y + 1} {r} {x + 6} {Y + 1} {r} minecraft:oak_planks')
    cmd(f'setblock {x + 6} {Y + 2} {r} minecraft:chest[facing=south]{{Items:[{{Slot:0b,id:"minecraft:diamond",count:5}}]}}')
    said = glue((x + 3, Y + 1, r), (x + 6, Y + 2, r), 'south', (x + 4.5, Y, r + 2.5))
    out.append(('the platform and chest are glued by two clicks', bool(said), said))
    goto(x + 4.5, Y, r + 4.5)
    # Power both at once (redstone blocks north of the row).
    cmd(f'fill {x + 3} {Y} {r - 1} {x + 6} {Y} {r - 1} minecraft:redstone_block')
    wait_ticks(6)
    gone = 'air' in block(x + 3, Y + 1, r) and 'air' in block(x + 6, Y + 2, r)
    kept = 'cart_assembler' in block(x + 6, Y, r)
    out.append(('powered, the platform is taken onto the carts; both assemblers stay', gone and kept,
                f'{block(x + 3, Y + 1, r)} {block(x + 6, Y + 2, r)} {block(x + 6, Y, r)}'))
    # On the way: east, then round the curve.
    path = []
    seen_curve = None
    for _ in range(40):
        wait_ticks(4)
        cs = carts_in(x, r - 1, 17, 16)
        path.append(cs)
        if len(cs) == 2 and seen_curve is None and min(c[2] for c in cs) > r + 1.5 and max(c[0] for c in cs) > x + 13.5:
            seen_curve = cs
        if len(cs) == 2 and all(c[2] > r + 8 for c in cs):
            break
    trace = ' '.join(f'{[(round(c[0] - x, 1), round(c[2] - r, 1)) for c in cs]}' for cs in path[::3])
    out.append(('both carts run east and round the curve together', seen_curve is not None or
                (len(path[-1]) == 2 and all(c[2] > r + 3 for c in path[-1])), trace[:1500]))
    # The length on the south leg, before the end assemblers (it comes apart there).
    leg = [cs for cs in path if len(cs) == 2 and all(c[0] > x + 14 and r + 1.5 < c[2] < r + 9.5 for c in cs)]
    gaps = [abs(cs[0][2] - cs[1][2]) for cs in leg]
    out.append(('they keep the coupling length (3) after the curve', bool(gaps) and all(abs(g - 3) < 0.4 for g in gaps),
                f'gaps {[round(g, 2) for g in gaps]}'))
    wait_ticks(40)
    # The two end assemblers take it apart, turned south: planks along x + 14, the chest on them.
    wait_ticks(30)
    chest = find_block('chest', [x + 13, x + 14, x + 15], [Y + 1, Y + 2], range(r + 7, r + 15))
    planks = [zz for zz in range(r + 7, r + 15) if 'oak_planks' in block(x + 14, Y + 1, zz)]
    shot('coupled_apart', (x + 11.5, Y, r + 11.5), (x + 14.5, Y + 1.5, r + 11.5))
    found = ''
    if len(planks) != 4:
        found = ' '.join(f'{xx - x},{zz - r}' for xx in range(x + 8, x + 17) for zz in range(r - 1, r + 15)
                         if 'oak_planks' in block(xx, Y + 1, zz))
    out.append(('on two plain assemblers it comes apart, turned south along the rail', len(planks) == 4 and chest is not None
                and chest[0] == x + 14, f'planks z {planks} chest {chest} planks elsewhere {found}'))
    items = nbt(*chest, 'Items') if chest else ''
    out.append(('the chest still holds the 5 diamonds', 'diamond' in items and '5' in items, items[:200]))
    return out


def check_coupled_reload():
    """A coupled contraption standing still through a save and reload keeps both carts and its blocks,
    and still runs as one afterwards."""
    out = []
    x, z = 300, Z
    r = z + 2
    cmd('ride @s dismount')
    arena(x, z)
    arena(x + 17, z)
    cmd(f'fill {x + 1} {Y} {r} {x + 30} {Y} {r} minecraft:rail[shape=east_west]')
    cmd(f'setblock {x} {Y} {r} minecraft:stone')
    cmd(f'setblock {x + 31} {Y} {r} minecraft:stone')
    for ax in (x + 3, x + 6):
        cmd(f'setblock {ax} {Y} {r} create:cart_assembler[shape=east_west,rail_type=regular,powered=false]')
    for ax in (x + 3, x + 6):
        place_cart(ax, Y, r)
    cmd(f'fill {x + 3} {Y + 1} {r} {x + 6} {Y + 1} {r} minecraft:oak_planks')
    cmd(f'setblock {x + 6} {Y + 2} {r} minecraft:chest[facing=south]')
    glue((x + 3, Y + 1, r), (x + 6, Y + 2, r), 'south', (x + 4.5, Y, r + 2.5))
    goto(x + 4.5, Y, r + 4.5)
    cmd(f'fill {x + 3} {Y} {r - 1} {x + 6} {Y} {r - 1} minecraft:redstone_block')
    wait_ticks(10)
    # Pushed east off the assemblers by the player walking into the back cart (the power stays:
    # unpowered, the assemblers would take it apart again).
    walk_into(x + 1.6, r + 0.5, -90, 1.0)
    prev = None
    for _ in range(30):
        wait_ticks(10)
        a = sorted(carts_in(x, r - 1, 32, 2))
        if len(a) == 2 and a == prev:
            break
        prev = a
    before = sorted(carts_in(x, r - 1, 32, 2))
    out.append(('assembled, both carts rolled east off the assemblers', len(before) == 2 and before[0][0] > x + 6.5, f'{before}'))
    reload_world()
    time.sleep(3)
    wait_ticks(20)
    after = sorted(carts_in(x, r - 1, 32, 2))
    still = all('air' in block(x + i, Y + 1, r) for i in range(3, 7))
    out.append(('after a reload both carts are there and nothing was put down', len(after) == 2 and still, f'{after}'))
    shot('coupled_reloaded', (after[0][0] if after else x + 9, Y + 2.5, r + 4.5), ((after[0][0] if after else x + 9) + 1.5, Y + 1.5, r + 0.5))
    # The back cart sent west (the platform covers both carts, so a player can't reach one): the
    # front one follows through the coupling, still 3 apart.
    if after:
        cmd(f'execute positioned {x} {Y} {r + 0.5} as @e[type=minecart,x={x},y={Y - 2},z={r - 1},dx=32,dy=6,'
            f'dz=2,sort=nearest,limit=1] run data merge entity @s {{Motion:[-0.6d,0d,0d]}}')
    wait_ticks(40)
    moved = sorted(carts_in(x, r - 1, 32, 2))
    gap = moved[1][0] - moved[0][0] if len(moved) == 2 else None
    out.append(('sent west after the reload, the front cart follows, 3 apart', len(moved) == 2 and len(after) == 2
                and moved[0][0] < after[0][0] - 0.5 and gap is not None and abs(gap - 3) < 0.4, f'{after} -> {moved}'))
    return out


def press_button(x, y, z):
    """A click on the stone button on the south face of the block at x y z, from two blocks south."""
    to_hand_empty()
    goto(x + 0.5, Y, z + 2.5)
    time.sleep(0.4)
    ctl('look-at', x + 0.5, y + 0.5, z + 1.06)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(4)


def check_sticker():
    """A sticker on the face of a sticky mechanical piston: a button pulse makes it stick to the planks in
    front, the retracting piston pulls them back and pushes them out again, another pulse lets go, and
    the retracting piston leaves them there. (A retracted sticker's face holds nothing, so it doesn't
    push either: Create's `isNotSupportive`.)"""
    out = []
    x, z = 500, Z
    p = z + 4
    cmd('ride @s dismount')
    arena(x, z)
    px = x + 4
    for i in (1, 2, 3):
        cmd(f'setblock {px - i} {Y} {p} create:piston_extension_pole[facing=east]')
    cmd(f'setblock {px} {Y} {p} create:sticky_mechanical_piston[facing=east,state=retracted,axis_along_first=false]')
    cmd(f'setblock {px + 1} {Y} {p} create:sticker[facing=east]')
    cmd(f'setblock {px + 5} {Y} {p} minecraft:oak_planks')
    # A button on stone above where the sticker stands out (px + 4).
    for bx in (px + 4,):
        cmd(f'setblock {bx} {Y + 1} {p} minecraft:stone')
        cmd(f'setblock {bx} {Y + 1} {p + 1} minecraft:stone_button[face=wall,facing=south]')
    cmd(f'setblock {px} {Y} {p + 1} create:shaft[axis=z]')
    cmd(f'setblock {px} {Y} {p + 2} create:creative_motor[facing=north]{{ScrollValue:64}}')

    def where(name, lo=px, hi=px + 8):
        return [xx for xx in range(lo, hi) if name in block(xx, Y, p)]

    def run(speed, want_sticker):
        cmd(f'setblock {px} {Y} {p + 2} minecraft:air')
        wait_ticks(2)
        cmd(f'setblock {px} {Y} {p + 2} create:creative_motor[facing=north]{{ScrollValue:{speed}}}')
        for _ in range(30):
            wait_ticks(10)
            if where('sticker') == [want_sticker]:
                break
        wait_ticks(10)

    run(64, px + 4)
    out.append(('the piston pushes the sticker out to the planks', where('sticker') == [px + 4],
                f'sticker {where("sticker")} planks {where("oak_planks")}'))
    press_button(px + 4, Y + 1, p)
    st = block(px + 4, Y, p)
    out.append(('a button pulse makes it stick (extended)', 'extended=true' in st, f'{st} {block(px + 4, Y + 1, p + 1)}'))
    shot('sticker_stuck', (px + 4.5, Y + 1, p + 2.5), (px + 4.5, Y + 0.5, p + 0.5))
    wait_ticks(25)
    run(-64, px + 1)
    out.append(('the retracting piston pulls the stuck planks back', where('oak_planks') == [px + 2],
                f'sticker {where("sticker")} planks {where("oak_planks")}'))
    run(64, px + 4)
    out.append(('extending again, the stuck sticker pushes them out', where('oak_planks') == [px + 5],
                f'sticker {where("sticker")} planks {where("oak_planks")}'))
    press_button(px + 4, Y + 1, p)
    st = block(px + 4, Y, p)
    out.append(('another pulse lets go (retracted)', 'extended=false' in st, st))
    wait_ticks(25)
    run(-64, px + 1)
    out.append(('retracting leaves the planks there', where('oak_planks') == [px + 5] and where('sticker') == [px + 1],
                f'sticker {where("sticker")} planks {where("oak_planks")}'))
    shot('sticker_released', (px + 3.5, Y + 1.5, p + 3.5), (px + 3.5, Y + 0.5, p + 0.5))
    return out


def check_elevator_doors():
    """An elevator cabin with a sliding door on its south side, and a landing door in front of it at each
    of its two floors: at a floor the cabin's door and that floor's landing door are open; on the way
    both close; at the other floor that floor's doors open."""
    out = []
    x, z = 700, Z
    cmd('ride @s dismount')
    arena(x, z)
    c = (x + 5, z + 5)
    top = Y + 10
    cmd(f'fill {x} {Y} {z} {x + 10} {top + 1} {z + 10} minecraft:air')
    cmd(f'setblock {c[0]} {top} {c[1]} create:elevator_pulley[facing=north]')
    cmd(f'setblock {c[0] - 1} {top} {c[1]} create:creative_motor[facing=east]{{ScrollValue:64}}')
    # The cabin: slime with planks south of it (slime would take the landing's stone too), its
    # contact east, a sliding door standing on the planks.
    cmd(f'setblock {c[0]} {Y} {c[1]} minecraft:slime_block')
    cmd(f'setblock {c[0]} {Y} {c[1] + 1} minecraft:oak_planks')
    cmd(f'setblock {c[0] + 1} {Y} {c[1]} create:redstone_contact[facing=east]')
    cmd(f'setblock {c[0]} {Y + 1} {c[1] + 1} create:andesite_door[facing=north,half=lower,hinge=left,open=false]')
    cmd(f'setblock {c[0]} {Y + 2} {c[1] + 1} create:andesite_door[facing=north,half=upper,hinge=left,open=false]')
    floors = [Y, Y + 5]
    for fy in floors:
        cmd(f'setblock {c[0] + 2} {fy} {c[1]} create:redstone_contact[facing=west]')
        cmd(f'setblock {c[0]} {fy} {c[1] + 2} minecraft:stone')
        cmd(f'setblock {c[0]} {fy + 1} {c[1] + 2} create:andesite_door[facing=north,half=lower,hinge=right,open=false]')
        cmd(f'setblock {c[0]} {fy + 2} {c[1] + 2} create:andesite_door[facing=north,half=upper,hinge=right,open=false]')
    cmd(f'setblock {c[0]} {top - 1} {c[1] - 2} minecraft:stone')
    to_hand_empty()
    ctl('tp', c[0] + 0.5, top, c[1] - 1.5)
    time.sleep(0.6)
    ctl('look-at', c[0] + 0.15, top + 0.3, c[1])
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(30)

    def landing(fy):
        return block(c[0], fy + 1, c[1] + 2)

    taken = 'air' in block(c[0], Y, c[1])
    out.append(('a click on the pulley takes the cabin with its door', taken and 'air' in block(c[0], Y + 1, c[1] + 1),
                block(c[0], Y + 1, c[1] + 1)))
    out.append(('at the bottom floor its landing door opens', 'open=true' in landing(floors[0]), landing(floors[0])))
    out.append(('the top floor\'s landing door stays shut', 'open=false' in landing(floors[1]), landing(floors[1])))
    shot('elevator_door_open_bottom', (c[0] + 0.5, Y + 1, c[1] + 5.5), (c[0] + 0.5, Y + 2, c[1] + 1.5))
    shot('elevator_cabin_bottom', (c[0] + 3.5, Y + 2, c[1] + 4.5), (c[0] + 0.5, Y + 1.5, c[1] + 1))
    # Called to the top floor by a pulse on its contact.
    cmd(f'setblock {c[0] + 3} {floors[1]} {c[1]} minecraft:redstone_block')
    wait_ticks(4)
    cmd(f'setblock {c[0] + 3} {floors[1]} {c[1]} minecraft:air')
    closed_on_way = None
    for _ in range(40):
        wait_ticks(3)
        bottom = landing(floors[0])
        if 'open=false' in bottom and closed_on_way is None:
            closed_on_way = bottom
        if 'open=true' in landing(floors[1]):
            break
    out.append(('leaving, the bottom landing door closes', closed_on_way is not None, f'{closed_on_way} {landing(floors[0])}'))
    wait_ticks(20)
    out.append(('at the top floor its landing door opens', 'open=true' in landing(floors[1]), landing(floors[1])))
    out.append(('and the bottom one is shut', 'open=false' in landing(floors[0]), landing(floors[0])))
    cmd(f'setblock {c[0]} {floors[1]} {c[1] + 5} minecraft:barrier')  # something to stand on, unseen
    shot('elevator_door_open_top', (c[0] + 0.5, floors[1] + 1, c[1] + 5.5), (c[0] + 0.5, floors[1] + 2, c[1] + 1.5))
    # Put down at the top: the cabin's own door is open in the world.
    to_hand_empty()
    cmd(f'setblock {c[0]} {top - 1} {c[1] - 2} minecraft:stone')
    ctl('tp', c[0] + 0.5, top, c[1] - 1.5)
    time.sleep(0.6)
    ctl('look-at', c[0] + 0.15, top + 0.3, c[1])
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(30)
    door = block(c[0], floors[1] + 1, c[1] + 1)
    out.append(('put down at the top, the cabin\'s door is there', 'andesite_door' in door, door))
    return out


def lamp_lit_during(x, y, z, ticks):
    """Polls the lamp at x y z every 2 ticks for `ticks`: (lit seen, lit at the end)."""
    seen = False
    for _ in range(ticks // 2):
        if 'lit=true' in block(x, y, z):
            seen = True
        wait_ticks(2)
    return seen, 'lit=true' in block(x, y, z)


def check_carried_contacts():
    """A redstone contact carried by a mechanical piston, and one on a turning bearing arm: each lights
    a lamp beside a fixed contact as it passes face to face, and the lamp goes out when it has gone by.
    On the bearing the carried contact faces the way the arm has turned it."""
    out = []
    x, z = 900, Z
    cmd('ride @s dismount')
    arena(x, z)
    # Piston: a contact facing north on the piston's face, moving east past a fixed one facing south.
    p = z + 4
    px = x + 4
    for i in (1, 2, 3, 4):
        cmd(f'setblock {px - i} {Y} {p} create:piston_extension_pole[facing=east]')
    cmd(f'setblock {px} {Y} {p} create:sticky_mechanical_piston[facing=east,state=retracted,axis_along_first=false]')
    cmd(f'setblock {px + 1} {Y} {p} create:redstone_contact[facing=north]')
    cmd(f'setblock {px + 3} {Y} {p - 1} create:redstone_contact[facing=south]')
    cmd(f'setblock {px + 3} {Y} {p - 2} minecraft:redstone_lamp')
    cmd(f'setblock {px} {Y} {p + 1} create:shaft[axis=z]')
    wait_ticks(10)
    out.append(('the lamp starts dark', 'lit=false' in block(px + 3, Y, p - 2), block(px + 3, Y, p - 2)))
    cmd(f'setblock {px} {Y} {p + 2} create:creative_motor[facing=north]{{ScrollValue:16}}')
    seen, end = lamp_lit_during(px + 3, Y, p - 2, 400)
    where = [xx for xx in range(px, px + 8) if 'redstone_contact' in block(xx, Y, p)]
    out.append(('a contact carried by a piston lights the lamp as it passes', seen, f'carried contact now at {where}'))
    out.append(('and the lamp is dark once it has gone by', where == [px + 5] and not end, block(px + 3, Y, p - 2)))
    # Bearing: an arm east of a bearing facing up, the contact at its end facing east; the fixed contact
    # faces north at the spot the arm's end reaches after a quarter turn (south of the bearing).
    bx, bz = x + 6, z + 10
    cmd(f'setblock {bx} {Y} {bz} create:mechanical_bearing[facing=up]')
    cmd(f'setblock {bx} {Y + 1} {bz} minecraft:oak_planks')
    cmd(f'setblock {bx + 1} {Y + 1} {bz} minecraft:oak_planks')
    cmd(f'setblock {bx + 2} {Y + 1} {bz} create:redstone_contact[facing=east]')
    cmd(f'setblock {bx} {Y + 1} {bz + 3} create:redstone_contact[facing=north]')
    cmd(f'setblock {bx + 1} {Y + 1} {bz + 3} minecraft:redstone_lamp')
    glue((bx, Y + 1, bz), (bx + 2, Y + 1, bz), 'north', (bx + 1.5, Y, bz - 2.5))
    goto(bx + 4.5, Y, bz - 3.5)
    cmd(f'setblock {bx} {Y - 1} {bz} create:creative_motor[facing=up]{{ScrollValue:16}}')
    wait_ticks(10)
    if 'air' not in block(bx + 2, Y + 1, bz):
        click_side(bx, Y, bz)
        wait_ticks(10)
    started = 'air' in block(bx + 2, Y + 1, bz)
    out.append(('the bearing takes the arm with its contact', started, block(bx + 2, Y + 1, bz)))
    seen, _ = lamp_lit_during(bx + 1, Y + 1, bz + 3, 200)
    out.append(('the turned contact lights the lamp when it faces the fixed one', seen, block(bx + 1, Y + 1, bz + 3)))
    shot('contact_bearing', (bx + 0.5, Y + 4, bz + 6.5), (bx + 0.5, Y + 1, bz + 1.5))
    cmd(f'setblock {bx} {Y - 1} {bz} minecraft:air')
    return out


CHECKS = {
    'q4_coupled_carts': check_coupled_carts,
    'q4_coupled_reload': check_coupled_reload,
    'q4_sticker': check_sticker,
    'q4_elevator_doors': check_elevator_doors,
    'q4_carried_contacts': check_carried_contacts,
}
SMOKE = []
