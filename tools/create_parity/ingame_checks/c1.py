"""In-game checks of package C1 (see ingame.py; helpers in ingame_lib.py): seats on the ground and on
contraptions, contraption controls and the elevator, by a player's clicks, scrolls and sneaks."""
import re

from ingame_lib import *  # noqa: F401,F403

SHOTS = Path('/home/benceb/workspaces/horizon/.local/create-95/shots/c1')


def shot(name):
    SHOTS.mkdir(parents=True, exist_ok=True)
    path = SHOTS / f'{name}.png'
    clean_shot(path)
    return path


def riding(who='@p'):
    """Whether `who` rides a seat entity (and the command's answer)."""
    said = cmd(f'execute as {who} on vehicle if entity @s[tag=create.seat]')
    return 'passed' in said.lower(), said


def player_pos():
    p = ctl('state').get('player', {})
    return p.get('pos') or p.get('position')


def click_seat(x, y, z, item=None, side=False):
    """A right click on the top of the seat block at x y z (its south side with `side`, past a mob
    sitting on it), from two blocks south."""
    if item:
        hold(item, 1)
    else:
        to_hand_empty()
    ctl('tp', x + 0.5, y, z + 2.5)
    time.sleep(0.4)
    if side:
        ctl('look-at', x + 0.5, y + 0.15, z + 1.0)
    else:
        ctl('look-at', x + 0.5, y + 0.5, z + 0.35)
    time.sleep(0.4)
    ctl('mouse', 'right', 'click')
    wait_ticks(4)


def sneak():
    ctl('key', 'shift', 'down')
    wait_ticks(4)
    ctl('key', 'shift', 'up')
    wait_ticks(4)


def check_seat_ground():
    """A player sits on a seat with a click and leaves with sneak; a pig landing on a seat sits on it and a
    player's click takes its place; a dye recolours the seat; seated through a world reload; a broken seat
    puts its sitter off."""
    x, z = 3000, 0
    arena(x, z)
    s = (x + 4, Y, z + 4)
    cmd(f'setblock {s[0]} {s[1]} {s[2]} create:red_seat')
    click_seat(*s)
    sat, said = riding()
    state = ctl('state')
    out = [('a click on a seat seats the player', sat, f'{said} | {json.dumps(state.get("player"))[:300]}')]
    ctl('look', 180, 20)
    time.sleep(0.5)
    shot('seated_ground')
    sneak()
    left, said = riding()
    out.append(('sneaking gets the player off', not left, f'{said} {player_pos()}'))
    wait_ticks(4)
    gone = cmd(f'execute if entity @e[type=interaction,tag=create.seat,x={s[0]},y={s[1]},z={s[2]},distance=..2]')
    out.append(('the empty seat entity goes away', 'passed' not in gone.lower(), gone))
    # A pig dropped onto the seat sits down on it.
    cmd(f'summon minecraft:pig {s[0] + 0.5} {s[1] + 1.2} {s[2] + 0.5}')
    wait_ticks(30)
    pig, said = riding('@e[type=pig,limit=1,sort=nearest]')
    out.append(('a pig landing on a seat sits on it', pig, said))
    ctl('tp', s[0] + 0.5, Y, s[2] + 3.5)
    ctl('look-at', s[0] + 0.5, Y + 0.6, s[2] + 0.5)
    time.sleep(0.6)
    shot('pig_seated')
    click_seat(*s, side=True)
    sat, said = riding()
    pig, psaid = riding('@e[type=pig,limit=1,sort=nearest]')
    out.append(('a click on the pig\'s seat puts the player there and the pig off', sat and not pig, f'{said} / {psaid}'))
    sneak()
    cmd('kill @e[type=pig]')
    # A dye of another colour recolours it.
    click_seat(*s, item='minecraft:lime_dye')
    out.append(('lime dye turns the red seat lime', 'lime_seat' in block(*s), block(*s)))
    # Seated through a reload.
    click_seat(*s)
    before, _ = riding()
    reload_world()
    wait_ticks(20)
    after, said = riding()
    out.append(('still seated after a world reload', before and after, f'{before} -> {said} {player_pos()}'))
    # The seat broken under them: off.
    cmd(f'setblock {s[0]} {s[1]} {s[2]} minecraft:air')
    wait_ticks(6)
    off, said = riding()
    out.append(('breaking the seat puts the sitter off', not off, said))
    return out


def offset_of(x, y, z):
    """A piston's or pulley's `Offset` from its block entity."""
    found = re.search(r'Offset: ([-0-9.E]+)f', nbt(x, y, z))
    return float(found.group(1)) if found else None


def check_seat_carried():
    """A player sitting on a seat stays seated when a piston, a bearing or a gantry takes the seat along,
    is carried with it (through a world reload while it moves), and is still seated on the seat block
    where the contraption puts it down."""
    x, z = 3040, 0
    cmd('ride @s dismount')
    arena(x, z)
    out = []
    # A piston pushing the seat east.
    r = z + 4
    for i in range(-2, 4):
        cmd(f'setblock {x + i} {Y} {r} create:piston_extension_pole[facing=east]')
    cmd(f'setblock {x + 4} {Y} {r} create:mechanical_piston[facing=east,state=retracted,axis_along_first=false]')
    cmd(f'setblock {x + 5} {Y} {r} create:red_seat')
    click_seat(x + 5, Y, r)
    sat, said = riding()
    out.append(('piston: seated on the seat before it moves', sat, said))
    cmd(f'setblock {x + 4} {Y} {r + 1} create:shaft[axis=z]')
    cmd(f'setblock {x + 4} {Y} {r + 2} create:creative_motor[facing=north]{{ScrollValue:8}}')
    wait_ticks(40)
    p1 = player_pos()
    wait_ticks(20)
    p2 = player_pos()
    sat, said = riding()
    moved = p1 and p2 and p2[0] > p1[0] + 0.2
    out.append(('piston: the sitter is carried east with the seat', sat and moved, f'{said} {p1} -> {p2}'))
    shot('piston_seat_moving')
    reload_world()
    wait_ticks(20)
    p3 = player_pos()
    wait_ticks(20)
    p4 = player_pos()
    sat, said = riding()
    out.append(('piston: after a reload while moving, still seated and still carried', sat and p3 and p4
                and p4[0] > p3[0] + 0.1, f'{said} {p3} -> {p4}'))
    cmd(f'setblock {x + 4} {Y} {r + 2} minecraft:air')
    wait_ticks(20)
    seat_x = [i for i in range(5, 16) if 'seat' in block(x + i, Y, r)]
    sat, said = riding()
    out.append(('piston: put down, the seat block is back further east and the player still sits on it',
                sat and seat_x and seat_x[0] > 5, f'{said} seat at x+{seat_x} {player_pos()}'))
    sneak()

    # A bearing turning the seat (on its top) with a stone arm.
    b = (x + 10, Y, z + 10)
    cmd(f'setblock {b[0]} {b[1]} {b[2]} create:mechanical_bearing[facing=up]')
    cmd(f'setblock {b[0]} {b[1] + 1} {b[2]} create:blue_seat')
    click_seat(b[0], b[1] + 1, b[2])
    sat, said = riding()
    out.append(('bearing: seated before it turns', sat, said))
    cmd(f'setblock {b[0]} {b[1] - 1} {b[2]} create:creative_motor[facing=up]{{ScrollValue:8}}')
    wait_ticks(30)
    y1 = ctl('state').get('player', {}).get('yaw')
    wait_ticks(20)
    y2 = ctl('state').get('player', {}).get('yaw')
    sat, said = riding()
    out.append(('bearing: the sitter stays seated while it turns', sat and 'air' in block(b[0], b[1] + 1, b[2]),
                f'{said} yaw {y1} -> {y2} {block(b[0], b[1] + 1, b[2])}'))
    shot('bearing_seat_turning')
    cmd(f'setblock {b[0]} {b[1] - 1} {b[2]} minecraft:air')
    wait_ticks(20)
    sat, said = riding()
    out.append(('bearing: put down, the seat is back and the player sits on it',
                sat and 'seat' in block(b[0], b[1] + 1, b[2]), f'{said} {block(b[0], b[1] + 1, b[2])}'))
    sneak()

    # A gantry carriage carrying the seat on its top along the shaft.
    gx, gr = x + 1, z + 13
    cmd(f'fill {gx + 1} {Y} {gr} {gx + 12} {Y} {gr} create:gantry_shaft[facing=east,part=middle,powered=false]')
    cmd(f'setblock {gx + 1} {Y} {gr} create:gantry_shaft[facing=east,part=start,powered=false]')
    cmd(f'setblock {gx + 12} {Y} {gr} create:gantry_shaft[facing=east,part=end,powered=false]')
    cmd(f'setblock {gx + 3} {Y + 1} {gr} create:gantry_carriage[facing=up,axis_along_first=false]')
    cmd(f'setblock {gx + 3} {Y + 2} {gr} create:green_seat')
    click_seat(gx + 3, Y + 2, gr)
    sat, said = riding()
    out.append(('gantry: seated before it moves', sat, said))
    cmd(f'setblock {gx} {Y} {gr} create:creative_motor[facing=east]{{ScrollValue:16}}')
    wait_ticks(30)
    q1 = player_pos()
    wait_ticks(20)
    q2 = player_pos()
    sat, said = riding()
    out.append(('gantry: the sitter is carried along the shaft', sat and q1 and q2 and abs(q2[0] - q1[0]) > 0.2,
                f'{said} {q1} -> {q2}'))
    shot('gantry_seat_moving')
    cmd(f'setblock {gx} {Y} {gr} minecraft:air')
    wait_ticks(20)
    sat, said = riding()
    seats = [i for i in range(1, 13) if 'seat' in block(gx + i, Y + 2, gr)]
    out.append(('gantry: put down, the player still sits on the seat block', sat and bool(seats), f'{said} {seats}'))
    sneak()
    return out


def check_controls():
    """Contraption controls on a piston's drill contraption: a click mid-run switches the drill off (it
    passes through the stone in its way without breaking it, as Create's collision lets actors pass and
    the switched-off drill does no work; Create's status message shows), another click switches it back
    on and it breaks the next stone."""
    x, z = 3080, 0
    cmd('ride @s dismount')
    arena(x, z)
    r = z + 6
    for i in range(-2, 4):
        cmd(f'setblock {x + i} {Y} {r} create:piston_extension_pole[facing=east]')
    cmd(f'setblock {x + 4} {Y} {r} create:mechanical_piston[facing=east,state=retracted,axis_along_first=false]')
    cmd(f'setblock {x + 5} {Y} {r} minecraft:slime_block')
    cmd(f'setblock {x + 5} {Y + 1} {r} create:contraption_controls[facing=north]')
    cmd(f'setblock {x + 6} {Y} {r} create:mechanical_drill[facing=east]')
    cmd(f'setblock {x + 9} {Y} {r} minecraft:stone')
    cmd(f'setblock {x + 12} {Y} {r} minecraft:stone')
    to_hand_empty()
    ctl('tp', x + 5.5, Y, r - 2.5)
    time.sleep(0.5)
    cmd(f'setblock {x + 4} {Y} {r + 1} create:shaft[axis=z]')
    cmd(f'setblock {x + 4} {Y} {r + 2} create:creative_motor[facing=north]{{ScrollValue:32}}')
    wait_ticks(10)

    def click_controls():
        off = offset_of(x + 4, Y, r) or 0.0
        ctl('tp', x + 5.5 + off, Y, r - 2.5)
        time.sleep(0.3)
        off = offset_of(x + 4, Y, r) or 0.0
        ctl('look-at', x + 5.5 + off + 0.1, Y + 1.6, r)
        time.sleep(0.1)
        ctl('mouse', 'right', 'click')
        wait_ticks(3)
        return action_bar()

    status = click_controls()
    out = [('a click on the moving controls switches the actors off', 'off' in status.lower(), status)]
    shot('controls_off')
    passed = None
    for _ in range(40):
        wait_ticks(5)
        o = offset_of(x + 4, Y, r) or 0.0
        if o >= 3.6:
            passed = o
            break
    stone = block(x + 9, Y, r)
    out.append(('switched off, the drill goes through the stone without breaking it',
                passed is not None and stone == 'minecraft:stone', f'offset {passed} {stone}'))
    status2 = click_controls()
    out.append(('a second click switches the actors back on', 'on' in status2.lower() and 'off' not in status2.lower(),
                status2))
    wait_ticks(160)
    stone2 = block(x + 12, Y, r)
    out.append(('switched on, the drill breaks the next stone', stone2 != 'minecraft:stone', stone2))
    return out


def check_elevator():
    """An elevator with three contacts: a click on the turning pulley takes the cabin; the column's
    contacts become elevator contacts and the cabin's floor lights; a floor named in the contact screen
    shows on the cabin's controls; scrolling on the controls picks a floor and a click sends the cabin
    there; a redstone pulse on another contact calls it; a second click on the pulley puts it down."""
    x, z = 3120, 0
    cmd('ride @s dismount')
    arena(x, z)
    c = (x + 5, z + 5)
    top = Y + 10
    cmd(f'fill {x} {Y} {z} {x + 10} {top + 1} {z + 10} minecraft:air')
    cmd(f'setblock {c[0]} {top} {c[1]} create:elevator_pulley[facing=north]')
    cmd(f'setblock {c[0] - 1} {top} {c[1]} create:creative_motor[facing=east]{{ScrollValue:64}}')
    # The cabin: slime, its contact east, controls on top, a seat south.
    cmd(f'setblock {c[0]} {Y + 1} {c[1]} minecraft:slime_block')
    cmd(f'setblock {c[0] + 1} {Y + 1} {c[1]} create:redstone_contact[facing=east]')
    cmd(f'setblock {c[0]} {Y + 2} {c[1]} create:contraption_controls[facing=north]')
    cmd(f'setblock {c[0]} {Y + 1} {c[1] + 1} create:yellow_seat')
    floors = [Y + 1, Y + 4, Y + 7]
    for fy in floors:
        cmd(f'setblock {c[0] + 2} {fy} {c[1]} create:redstone_contact[facing=west]')
    out = []
    # The player clicks the pulley from a stand beside it.
    cmd(f'setblock {c[0]} {top - 1} {c[1] - 2} minecraft:stone')
    to_hand_empty()
    ctl('tp', c[0] + 0.5, top, c[1] - 1.5)
    time.sleep(0.6)
    ctl('look-at', c[0] + 0.15, top + 0.3, c[1])
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(20)
    converted = [block(c[0] + 2, fy, c[1]) for fy in floors]
    out.append(('a click on the pulley takes the cabin', 'air' in block(c[0], Y + 1, c[1]),
                f'{block(c[0], Y + 1, c[1])} {nbt(c[0], top, c[1])[:300]}'))
    out.append(('the column\'s redstone contacts become elevator contacts', all('elevator_contact' in b for b in converted),
                ' '.join(converted)))
    lit = block(c[0] + 2, Y + 1, c[1])
    out.append(('the floor the cabin is on lights its contact', 'powering=true' in lit, lit))
    names = [nbt(c[0] + 2, fy, c[1], 'ShortName') for fy in floors]
    out.append(('unnamed floors are numbered 0, 1, 2', all(f'"{i}"' in n for i, n in enumerate(names)), ' | '.join(names)))
    # The top floor named in its contact screen.
    cmd(f'setblock {c[0] + 3} {floors[2] - 1} {c[1]} minecraft:stone')
    ctl('tp', c[0] + 3.5, floors[2], c[1] + 0.5)
    time.sleep(0.6)
    ctl('look-at-block', c[0] + 2, floors[2], c[1], 'east')
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(6)
    shot('contact_screen')
    ctl('key', 'backspace', 'tap')
    ctl('type', 'R')
    ctl('key', 'tab', 'tap')
    ctl('type', 'Roof')
    time.sleep(0.3)
    shot('contact_screen_named')
    ctl('key', 'enter', 'tap')
    wait_ticks(10)
    short = nbt(c[0] + 2, floors[2], c[1], 'ShortName')
    long = nbt(c[0] + 2, floors[2], c[1], 'LongName')
    out.append(('the contact screen names the floor', '"R"' in short and 'Roof' in long, f'{short} {long}'))
    # Into the cabin's seat (a carried seat), facing the controls.
    cmd(f'tp @s {c[0] + 0.5} {Y + 1} {c[1] + 2.5} 180 30')
    time.sleep(0.6)
    ctl('look-at', c[0] + 0.5, Y + 1.5, c[1] + 1.4)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(10)
    sat, said = riding()
    out.append(('a player sits in the cabin\'s seat', sat, said))
    ctl('look-at', c[0] + 0.5, Y + 2.6, c[1] + 0.6)
    wait_ticks(30)
    shot('cabin_controls_floor0')
    ctl('scroll-at', 0, 0, 2)
    wait_ticks(4)
    shot('cabin_controls_picked_roof')
    ctl('mouse', 'right', 'click')
    wait_ticks(25)
    ctl('look-at', c[0] + 0.5, top, c[1] + 0.5)
    time.sleep(0.3)
    shot('cabin_moving_belt')
    wait_ticks(95)
    lit_top = block(c[0] + 2, floors[2], c[1])
    lit_bottom = block(c[0] + 2, floors[0], c[1])
    out.append(('scrolling on the controls and a click send the cabin to the picked floor, whose contact lights',
                'powering=true' in lit_top and 'powering=false' in lit_bottom, f'{lit_top} {lit_bottom} {player_pos()}'))
    shot('cabin_at_roof')
    # A redstone pulse on the middle contact calls it.
    cmd(f'setblock {c[0] + 3} {floors[1]} {c[1]} minecraft:redstone_block')
    wait_ticks(4)
    cmd(f'setblock {c[0] + 3} {floors[1]} {c[1]} minecraft:air')
    wait_ticks(120)
    lit_mid = block(c[0] + 2, floors[1], c[1])
    out.append(('a redstone pulse on a contact calls the cabin there', 'powering=true' in lit_mid,
                f'{lit_mid} {player_pos()}'))
    sneak()
    # Put down where it is.
    ctl('tp', c[0] + 0.5, top, c[1] - 1.5)
    time.sleep(0.6)
    ctl('look-at', c[0] + 0.15, top + 0.3, c[1])
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(10)
    out.append(('a second click on the pulley puts the cabin down at the floor',
                block(c[0], floors[1], c[1]) == 'minecraft:slime_block', block(c[0], floors[1], c[1])))
    ctl('tp', c[0] + 4.5, floors[1] + 1, c[1] + 4.5)
    time.sleep(0.5)
    ctl('look-at', c[0] + 0.5, floors[1] + 2, c[1] + 0.5)
    time.sleep(0.6)
    shot('elevator_put_down')
    return out


CHECKS = {'c1_seat_ground': check_seat_ground, 'c1_seat_carried': check_seat_carried,
          'c1_controls': check_controls, 'c1_elevator': check_elevator}
SMOKE = []
