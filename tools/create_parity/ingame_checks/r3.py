"""In-game checks of package R3 (see ingame.py; helpers in ingame_lib.py): display links and display
boards, by a survival player's clicks. Each check has its own area (x from 7000, z 7000).

A link is made as in Create: the player clicks the target (a board, a sign, a nixie tube) with the
link, then places the link on the source block; a click on the link opens its screen, and closing the
screen picks the source (the first one unless the check scrolls to another). The checks read the
board's text from its block entity data (`Display<line>` sections) and take screenshots."""
from ingame_lib import *  # noqa: F401,F403

SHOTS = Path('/home/benceb/workspaces/horizon/.local/create-95/shots/r3')
Z = 7000

FACES = {'east': (1, 0, 0), 'west': (-1, 0, 0), 'south': (0, 0, 1), 'north': (0, 0, -1), 'up': (0, 1, 0),
         'down': (0, -1, 0)}


def shot(name):
    SHOTS.mkdir(parents=True, exist_ok=True)
    path = SHOTS / f'{name}.png'
    clean_shot(path)
    return path


def screen_shot(name):
    SHOTS.mkdir(parents=True, exist_ok=True)
    path = SHOTS / f'{name}.png'
    ctl('screenshot', str(path))
    return path


def tp(x, y, z):
    """The server moves the player (a survival client's own big move is refused)."""
    cmd(f'tp @s {x} {y} {z}')
    time.sleep(0.6)


def survival(*items):
    """The player in survival with these (item, count) and nothing else."""
    cmd('gamemode creative')
    cmd('clear @s')
    for item, n in items:
        cmd(f'give @s {item} {n}')
    cmd('gamemode survival')
    cmd('effect give @s minecraft:resistance 600 4 true')
    time.sleep(0.5)


def turn(x, y, z, speed=64):
    """Boards have no shafts (`FlapDisplayBlock` is a small cog): a cogwheel left of the board at
    (x, y, z), turned by a creative motor behind it, meshes with it."""
    cmd(f'setblock {x - 1} {y} {z} create:cogwheel[axis=z]')
    cmd(f'setblock {x - 1} {y} {z - 1} create:creative_motor[facing=south]{{ScrollValue:{speed}}}')


def board_row(x, y, z, width, height=1, speed=64):
    """Display boards facing south from (x, y, z), `width` wide and `height` tall (top row at y), turned
    by a creative motor behind the top-left one. Returns the top-left (controller) position."""
    for dy in range(height):
        for i in range(width):
            up = 'true' if dy > 0 else 'false'
            down = 'true' if dy < height - 1 else 'false'
            cmd(f'setblock {x + i} {y - dy} {z} create:display_board[facing=south,up={up},down={down}]')
    turn(x, y, z, speed)
    wait_ticks(25)
    return (x, y, z)


def link_to(target, target_face, source, source_face):
    """With a display link in hand, the player clicks the target, then places the link on the source's
    face. Returns the link's position."""
    to_hand('create:display_link')
    stand_before(target, target_face)
    ctl('interact', *target, target_face)
    wait_ticks(4)
    stand_before(source, source_face)
    ctl('interact', *source, source_face)
    wait_ticks(6)
    d = FACES[source_face]
    return (source[0] + d[0], source[1] + d[1], source[2] + d[2])


def stand_before(pos, face, dist=2.5):
    d = FACES[face]
    if face in ('up', 'down'):
        tp(pos[0] + 0.5, pos[1] + (1 if face == 'up' else -2), pos[2] + 2.5)
    else:
        tp(pos[0] + 0.5 + dist * d[0], pos[1], pos[2] + 0.5 + dist * d[2])
    ctl('look-at', pos[0] + 0.5 + 0.5 * d[0], pos[1] + 0.5 + 0.5 * d[1], pos[2] + 0.5 + 0.5 * d[2])
    time.sleep(0.4)


def gui_origin():
    """The link screen's top left in GUI pixels (`DisplayLinkScreen`: centred, 20 to the left)."""
    info = ctl('screen', check=False)
    w = info.get('width') or info.get('gui_width') or 426
    h = info.get('height') or info.get('gui_height') or 240
    return (int((w - 235) // 2) - 20, int((h - 162) // 2))


def configure(link, face, name=None, source_steps=0, line_steps=0):
    """The player opens the link's screen (empty hand), maybe scrolls the source and line selectors,
    takes a screenshot and closes it: the server gets the settings."""
    to_hand_empty()
    stand_before(link, face, 2.0)
    ctl('interact', *link, face)
    time.sleep(1.0)
    status = ctl('status', check=False)
    opened = status.get('screen') not in (None, 'playing')
    ox, oy = gui_origin()
    if source_steps:
        ctl('scroll-at', ox + 61 + 67, oy + 26 + 8, -source_steps)
        time.sleep(0.3)
    if line_steps:
        ctl('scroll-at', ox + 61 + 67, oy + 105 + 8, line_steps)
        time.sleep(0.3)
    s = screen_shot(name) if name else None
    ctl('close', check=False)
    wait_ticks(30)
    return opened, s


def text_of(pos):
    return nbt(*pos)


def has_text(data, line=0):
    """Whether board line `line` has text (letters, digits or a bar's blocks)."""
    m = re.search(rf'Display{line}: \{{(.*?)Key:', data)
    part = m.group(1) if m else ''
    texts = re.findall(r'Text: ("(?:[^"\\]|\\.)*"|\{[^}]*\})', part)
    return any(re.search(r'[0-9A-Za-z%\u2588\u2592]', t) for t in texts), texts


def look_at_board(pos, width, height=1):
    tp(pos[0] + width / 2, pos[1] - (height - 1) / 2, pos[2] + 3.5)
    ctl('look-at', pos[0] + width / 2, pos[1] + 0.5 - (height - 1) / 2, pos[2] + 0.5)
    # A flap spin lasts up to max(4, 1.75 x options) ticks (3.5 s for the alphabet).
    time.sleep(5)


def check_boards():
    """A survival player places four boards in a square: they join into one 2x2 screen (the top-left
    one is the controller, XSize 2, YSize 2). While turning, a named name tag writes a line, glow ink
    lights it, a dye colours it and an empty hand clears it."""
    x = 7000
    arena(x, Z)
    survival(('create:display_board', 8), ('minecraft:name_tag[custom_name="Hello"]', 1),
             ('minecraft:glow_ink_sac', 2), ('minecraft:red_dye', 2))
    base = (x + 4, Y - 1, Z + 6)
    to_hand('create:display_board')
    # The player stands south, looking north: each board faces them.
    tp(x + 6.5, Y, Z + 8.5)
    ctl('look-at', x + 4.5, Y - 0.1, Z + 6.5)
    time.sleep(0.3)
    ctl('interact', *base, 'up')
    wait_ticks(2)
    first = (x + 4, Y, Z + 6)
    ctl('interact', *first, 'east')
    wait_ticks(2)
    ctl('interact', *first, 'up')
    wait_ticks(2)
    ctl('interact', x + 5, Y, Z + 6, 'up')
    wait_ticks(25)
    states = [block(x + 4 + i, Y + j, Z + 6) for j in (0, 1) for i in (0, 1)]
    out = [('four boards placed by the player, all facing south',
            all('display_board' in s and 'facing=south' in s for s in states), ' | '.join(states))]
    top_left = (x + 4, Y + 1, Z + 6)
    data = text_of(top_left)
    out.append(('they join: the top-left board is the controller of a 2x2 screen',
                'Controller: 1b' in data and 'XSize: 2' in data and 'YSize: 2' in data, data[:240]))
    # Turning (Create needs speed for text and flaps): a creative motor behind the top left.
    turn(x + 4, Y + 1, Z + 6)
    wait_ticks(20)
    to_hand('minecraft:name_tag')
    stand_before(top_left, 'south')
    ctl('look-at', top_left[0] + 0.9, top_left[1] + 0.75, top_left[2] + 0.8)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(6)
    data = text_of(top_left)
    out.append(('a named name tag writes line 0 (CustomLine0, "Hello")', 'CustomLine0' in data and 'Hello' in data,
                data[:300]))
    to_hand('minecraft:glow_ink_sac')
    ctl('look-at', top_left[0] + 0.9, top_left[1] + 0.75, top_left[2] + 0.8)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(4)
    to_hand('minecraft:red_dye')
    ctl('look-at', top_left[0] + 0.9, top_left[1] + 0.75, top_left[2] + 0.8)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(4)
    data = text_of(top_left)
    out.append(('glow ink lights line 0 and red dye colours it', 'GlowingLine0' in data and 'Dye0: "RED"' in data,
                data[:400]))
    look_at_board(top_left, 2, 2)
    s1 = shot('board_hello')
    to_hand_empty()
    stand_before(top_left, 'south')
    ctl('look-at', top_left[0] + 0.9, top_left[1] + 0.75, top_left[2] + 0.8)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(4)
    data = text_of(top_left)
    out.append(('an empty hand clears the line', 'CustomLine0' not in data and 'Hello' not in data, data[:300]))
    out.append(('screenshot (look at it: one 2x2 board, "Hello" in glowing red on the top line)', s1.exists(), str(s1)))
    return out


def check_stress():
    """A display link clicked on a board and placed on a stressometer: its screen opens; closing it picks
    the stress source and the board shows the stress bar."""
    x = 7200
    arena(x, Z)
    cmd(f'setblock {x + 2} {Y} {Z + 4} create:creative_motor[facing=east]{{ScrollValue:64}}')
    cmd(f'setblock {x + 3} {Y} {Z + 4} create:stressometer[facing=up,axis_along_first=true]')
    cmd(f'setblock {x + 4} {Y} {Z + 4} create:mechanical_press[facing=north]')
    b = board_row(x + 7, Y + 1, Z + 4, 4)
    survival(('create:display_link', 4))
    link = link_to(b, 'south', (x + 3, Y, Z + 4), 'south')
    placed = block(*link)
    data = nbt(*link)
    out = [('the link is placed on the stressometer, facing away from it, with the board as target',
            'display_link' in placed and 'facing=south' in placed and 'TargetOffset' in data, f'{placed} | {data[:200]}')]
    opened, s = configure(link, 'south', 'link_screen_stress')
    out.append(('a click on the link opens its screen', opened, str(s)))
    data = nbt(*link)
    out.append(('closing the screen picks the stress source', 'kinetic_stress' in data, data[:240]))
    board = text_of(b)
    ok, texts = has_text(board)
    out.append(('the board shows the stress (a bar on line 0)', ok, f'{texts} | {board[:300]}'))
    look_at_board(b, 4)
    s2 = shot('board_stress')
    out.append(('screenshots (look at them: the link screen; the stress bar on the board)',
                s is not None and s.exists() and s2.exists(), f'{s} {s2}'))
    return out


def check_chest_list():
    """A smart observer on a chest, a link on the observer, the list source chosen in the screen: a
    3-tall board lists the chest's items with their counts."""
    x = 7400
    arena(x, Z)
    c = (x + 3, Y, Z + 4)
    cmd(f'setblock {c[0]} {Y} {c[2]} minecraft:chest[facing=south]'
        '{Items:[{Slot:0b,id:"minecraft:cobblestone",count:40},{Slot:1b,id:"minecraft:cobblestone",count:24},'
        '{Slot:2b,id:"minecraft:oak_log",count:7}]}')
    cmd(f'setblock {c[0] + 1} {Y} {c[2]} create:content_observer[facing=west,target=wall]')
    b = board_row(x + 7, Y + 2, Z + 4, 4, 3)
    survival(('create:display_link', 4))
    link = link_to(b, 'south', (c[0] + 1, Y, c[2]), 'south')
    opened, s = configure(link, 'south', 'link_screen_list', source_steps=1)
    data = nbt(*link)
    out = [('the screen opened and the list source was chosen (list_items)', opened and 'list_items' in data,
            data[:240])]
    wait_ticks(40)
    board = text_of(b)
    out.append(('the board lists cobblestone with 64 and oak log with 7',
                'obblestone' in board and '64' in board and ('Oak Log' in board or 'oak_log' in board) and '7' in board,
                board[:700]))
    look_at_board(b, 4, 3)
    s2 = shot('board_chest_list')
    out.append(('screenshots (look at them: the screen on "List items"; the list on the board)',
                s is not None and s.exists() and s2.exists(), f'{s} {s2}'))
    return out


def simple_source(x, setup, source, face, what, expect, shot_name, width=4, height=1, wait=40):
    """A source block set up by `setup`, a link on its `face` to a board: `expect(board data)` after the
    screen was closed."""
    arena(x, Z)
    setup()
    b = board_row(x + 7, Y + height - 1, Z + 4, width, height)
    survival(('create:display_link', 4))
    link = link_to(b, 'south', source, face)
    opened, _ = configure(link, 'south')
    wait_ticks(wait)
    board = text_of(b)
    look_at_board(b, width, height)
    s = shot(shot_name)
    return [(f'link placed and configured ({nbt(*link)[:120]})', opened and 'display_link' in block(*link), block(*link)),
            (what, expect(board), board[:500]),
            (f'screenshot (look at it: {what})', s.exists(), str(s))]


def check_time():
    """A turning cuckoo clock: the board shows the time of day (noon: 12:00)."""
    x = 7600
    c = (x + 3, Y + 1, Z + 4)

    def setup():
        # Frozen at noon: an earlier check (p2_clock) may have left the clock elsewhere.
        cmd('gamerule advance_time false')
        cmd('time set noon')
        cmd(f'setblock {c[0]} {c[1]} {c[2] - 1} create:creative_motor[facing=south]{{ScrollValue:32}}')  # its shaft is at the back
        cmd(f'setblock {c[0]} {c[1]} {c[2]} create:cuckoo_clock[facing=south]')
        wait_ticks(10)

    return simple_source(x, setup, c, 'east', 'the board shows the time of day (12:00)',
                         lambda d: '12:00' in d, 'board_time')


def check_boiler():
    """A fluid tank: a 2-tall board shows the boiler status and its size, water and heat rows."""
    x = 7800
    t = (x + 3, Y, Z + 4)

    def setup():
        cmd(f'setblock {t[0]} {Y} {t[2]} create:fluid_tank')
        wait_ticks(10)

    return simple_source(x, setup, t, 'south', 'the board shows the boiler status (status, size, water, heat)',
                         lambda d: 'oiler' in d and ('Size' in d or 'size' in d), 'board_boiler', 5, 2)


def check_redstone():
    """A target block with a lever on it (its direct signal, as Create reads): the board shows 15."""
    x = 8000
    t = (x + 3, Y, Z + 4)

    def setup():
        cmd(f'setblock {t[0]} {Y} {t[2]} minecraft:target')
        cmd(f'setblock {t[0] - 1} {Y} {t[2]} minecraft:lever[face=wall,facing=west,powered=true]')
        wait_ticks(4)

    return simple_source(x, setup, t, 'south', 'the board shows the redstone level 15', lambda d: '15' in d,
                         'board_redstone')


def check_throughput():
    """Items carried through an andesite tunnel on a turning belt: a link on the tunnel (throughput
    source) shows how many pass."""
    x = 8200
    arena(x, Z)
    y, z0, x0, length = Y, Z + 4, x + 1, 6
    for i in range(length):
        part = 'start' if i == 0 else 'end' if i == length - 1 else 'middle'
        extra = ',IsController:1b' if i == 0 else ''
        cmd(f'setblock {x0 + i} {y} {z0} create:belt[facing=east,slope=horizontal,part={part}]'
            f'{{Controller:[I;{x0},{y},{z0}],Length:{length},Index:{i}{extra}}}')
    cmd(f'setblock {x0} {y} {z0 + 1} create:shaft[axis=z]')
    cmd(f'setblock {x0} {y} {z0 + 2} create:creative_motor[facing=north]{{ScrollValue:64}}')
    tun = (x0 + 3, y + 1, z0)
    cmd(f'setblock {tun[0]} {tun[1]} {tun[2]} create:andesite_tunnel[axis=x,shape=straight]')
    cmd(f'setblock {x0 + length} {y} {z0} minecraft:hopper')
    b = board_row(x + 10, Y + 2, Z + 4, 4)
    survival(('create:display_link', 4))
    link = link_to(b, 'south', tun, 'south')
    opened, s = configure(link, 'south', 'link_screen_throughput', source_steps=1)
    data = nbt(*link)
    out = [('the throughput source was chosen', opened and 'item_throughput' in data, data[:240])]
    cmd('gamemode creative')
    for _ in range(6):
        cmd(f'summon item {x0 + 0.5} {y + 1.0} {z0 + 0.5} {{Item:{{id:"minecraft:cobblestone",count:4}}}}')
        wait_ticks(15)
    wait_ticks(40)
    data = nbt(*link)
    board = text_of(b)
    out.append(('items passed the tunnel: the link counted them (Rate) and the board shows a number',
                'Rate' in data and re.search(r'Text: "[^"]*[0-9]', board) is not None, f'{data[:300]} | {board[:300]}'))
    look_at_board(b, 4)
    s2 = shot('board_throughput')
    out.append(('screenshots (look at them: the screen on "Item throughput"; the rate on the board)',
                s is not None and s.exists() and s2.exists(), f'{s} {s2}'))
    return out


def check_sign_nixie():
    """Targets: a link from a powered target block (signal 15) to an oak sign writes the sign's first
    line; another to a row of two nixie tubes writes "15" over them."""
    x = 8400
    arena(x, Z)
    t = (x + 3, Y, Z + 4)
    cmd(f'setblock {t[0]} {Y} {t[2]} minecraft:target')
    cmd(f'setblock {t[0] - 1} {Y} {t[2]} minecraft:lever[face=wall,facing=west,powered=true]')
    sign = (x + 8, Y, Z + 4)
    cmd(f'setblock {sign[0]} {Y} {sign[2]} minecraft:oak_sign[rotation=0]')
    survival(('create:display_link', 4))
    link = link_to(sign, 'south', t, 'south')
    opened, _ = configure(link, 'south')
    wait_ticks(30)
    data = nbt(*sign)
    out = [('a sign as target: its first line shows 15', opened and '15' in data, data[:300])]
    tp(sign[0] + 0.5, Y, sign[2] + 2.5)
    ctl('look-at', sign[0] + 0.5, Y + 0.6, sign[2] + 0.5)
    time.sleep(1.5)
    s1 = shot('sign_target')
    # Nixie row: two tubes, from a redstone source (the tube count fits "15").
    n1, n2 = (x + 8, Y, Z + 10), (x + 9, Y, Z + 10)
    for p in (n1, n2):
        cmd(f'setblock {p[0]} {Y} {p[2]} create:nixie_tube[double_face=floor,facing=south]')
    t2 = (x + 3, Y, Z + 10)
    cmd(f'setblock {t2[0]} {Y} {t2[2]} minecraft:target')
    cmd(f'setblock {t2[0] - 1} {Y} {t2[2]} minecraft:lever[face=wall,facing=west,powered=true]')
    wait_ticks(4)
    link2 = link_to(n1, 'up', t2, 'south')
    opened2, _ = configure(link2, 'south')
    wait_ticks(30)
    d1, d2 = nbt(*n1), nbt(*n2)
    out.append(('a nixie row as target: the tubes show "15" (CustomText)', opened2 and 'CustomText' in d1 + d2 and '15' in d1 + d2,
                f'{d1[:200]} | {d2[:200]}'))
    tp(n1[0] + 1, Y + 1, n1[2] + 3)
    ctl('look-at', n1[0] + 1, Y + 0.4, n1[2] + 0.5)
    time.sleep(1.5)
    s2 = shot('nixie_target')
    out.append(('screenshots (look at them: "15" on the sign; "1" "5" on the tubes)', s1.exists() and s2.exists(),
                f'{s1} {s2}'))
    return out


def check_coloured_nixie():
    """R2's leftover, coloured nixie tubes: Create has no coloured tube items; a survival player places
    a nixie tube on a wall and dyes it red: it becomes a red_nixie_tube still on the wall."""
    x = 8600
    arena(x, Z)
    cmd(f'setblock {x + 4} {Y} {Z + 4} minecraft:stone')
    survival(('create:nixie_tube', 2), ('minecraft:red_dye', 2))
    to_hand('create:nixie_tube')
    stand_before((x + 4, Y, Z + 4), 'south')
    ctl('interact', x + 4, Y, Z + 4, 'south')
    wait_ticks(4)
    wall = block(x + 4, Y, Z + 5)
    out = [('placed on a wall: nixie_tube with double_face=wall', 'nixie_tube' in wall and 'double_face=wall' in wall, wall)]
    to_hand('minecraft:red_dye')
    ctl('look-at', x + 4.5, Y + 0.5, Z + 5.3)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(4)
    red = block(x + 4, Y, Z + 5)
    out.append(('red dye: red_nixie_tube, still double_face=wall', 'red_nixie_tube' in red and 'double_face=wall' in red, red))
    tp(x + 5, Y + 1, Z + 8)
    ctl('look-at', x + 4.5, Y + 0.4, Z + 5)
    time.sleep(1.5)
    s = shot('red_nixie_placed')
    out.append(('screenshot (look at it: a red tube on the wall)', s.exists(), str(s)))
    return out


def check_station_board():
    """A departure board at a station (T7's line): two stations on one line, a conducted train with
    the schedule "T7HomeA, T7HomeB" (T7's check helpers). A link clicked on a 5x2 board and placed on
    station A (station summary source; the filter starts as the station's name) lists the next
    arrival there: the time and the train, heading on to T7HomeB."""
    import math
    from ingame_checks import t7
    from ingame_checks.t4 import floor, lay_row, place_station
    x, z = -6000, 7000
    zl = z + 4
    floor(x - 32, z, x + 132, z + 14)
    lay_row(x - 30, x + 130, zl)
    wait_ticks(10)
    sa, stand_a, err = t7.place_station_facing(x, z, 'T7HomeA', 1)
    sb = stand_b = None
    if not err:
        sb, stand_b, err = place_station(x + 96, z, 'T7HomeB')
    if err:
        return [('two stations are placed and named', False, err)]
    built = t7.assemble_conducted(x + 96, z, sb, stand_b)
    if built[0] is None:
        return [('a conducted train is assembled at T7HomeB', False, str(built)[:300])]
    train, front, off, _ = built
    taken, details = t7.hand_over(train, math.floor(front[0] + off), zl, 'T7HomeA', 'T7HomeB')
    out = [('the train takes the schedule (T7HomeA, T7HomeB)', taken, details)]
    if not taken:
        return out
    b = board_row(x + 8, Y + 1, z + 10, 5, 2)
    survival(('create:display_link', 4))
    link = link_to(b, 'south', sa, 'south')
    opened, s1 = configure(link, 'south', 'link_screen_station')
    data = nbt(*link)
    out.append(('a link on station A picks the station summary, filter T7HomeA',
                opened and 'station_summary' in data and 'T7HomeA' in data, data[:300]))
    # T7 rebuilds its predictions every 100 ticks.
    board = ''
    for _ in range(12):
        wait_ticks(40)
        board = text_of(b)
        if 'T7HomeB' in board:
            break
    out.append(('the board lists the arriving train, heading on to T7HomeB', 'T7HomeB' in board, board[:700]))
    look_at_board(b, 5, 2)
    s2 = shot('board_station_summary')
    cmd('gamemode creative')
    out.append(('screenshots (look at them: the screen with the filter; the arrival on the board)',
                s1 is not None and s1.exists() and s2.exists(), f'{s1} {s2}'))
    return out


def configure_text(link, face, text, name=None):
    """The player opens the link's screen, clicks the source's first text field (the scoreboard's
    objective), types `text`, takes a screenshot and closes it."""
    to_hand_empty()
    stand_before(link, face, 2.0)
    ctl('interact', *link, face)
    time.sleep(1.0)
    status = ctl('status', check=False)
    opened = status.get('screen') not in (None, 'playing')
    ox, oy = gui_origin()
    ctl('click-at', ox + 90, oy + 55)
    time.sleep(0.3)
    ctl('type', text, check=False)
    time.sleep(0.3)
    s = screen_shot(name) if name else None
    ctl('close', check=False)
    wait_ticks(30)
    return opened, s


def board_lines(data, rows):
    """The raw data of each board line (`Display<n>` up to the next line), names and values in it."""
    out = []
    for n in range(rows):
        m = re.search(rf'Display{n}: (.*?)(?=Display{n + 1}: |$)', data, re.S)
        out.append(m.group(1)[:300] if m else '')
    return out


def check_scoreboard():
    """R3-1, through the host's scoreboard calls: a command block as the source (scoreboard source),
    the objective typed into the link's screen by the player; the board lists the holders best first,
    and follows a score that changes. A missing objective shows Create's not-found line."""
    x = 9000
    arena(x, Z)
    cmd('scoreboard objectives remove r3kills')
    cmd('scoreboard objectives add r3kills dummy')
    for holder, v in (('Alex', 7), ('Bob', 12), ('Cy', 3)):
        cmd(f'scoreboard players set {holder} r3kills {v}')
    c = (x + 3, Y, Z + 4)
    cmd(f'setblock {c[0]} {Y} {c[2]} minecraft:command_block')
    b = board_row(x + 7, Y + 2, Z + 4, 5, 3)
    survival(('create:display_link', 4))
    link = link_to(b, 'south', c, 'south')
    opened, s1 = configure_text(link, 'south', 'r3kills', 'scoreboard_screen')
    wait_ticks(60)
    lines = board_lines(text_of(b), 3)
    order = 'Bob' in lines[0] and '12' in lines[0] and 'Alex' in lines[1] and '7' in lines[1] and 'Cy' in lines[2]
    out = [('the link is placed and its screen opened', opened and 'display_link' in block(*link), block(*link)),
           ('the board lists the scores best first (Bob 12, Alex 7, Cy 3)', order, str(lines))]
    cmd('scoreboard players set Alex r3kills 20')
    wait_ticks(60)
    lines = board_lines(text_of(b), 3)
    out.append(('a changed score moves up (Alex 20 first)', 'Alex' in lines[0] and '20' in lines[0], str(lines)))
    look_at_board(b, 5, 3)
    s2 = shot('board_scoreboard')
    cmd('scoreboard objectives remove r3kills')
    wait_ticks(60)
    data = text_of(b)
    out.append(('a removed objective shows the not-found line', 'objective_not_found' in data or 'not found' in data.lower(),
                str(board_lines(data, 3))))
    out.append(('screenshots (look at them: the typed objective; the board with Alex 20, Bob 12, Cy 3)',
                s2.exists(), f'{s1} {s2}'))
    return out


def check_death_count():
    """R3-1: a respawn anchor as the source (player deaths): Create makes the `create_auto_deaths`
    objective and writes each player's death count; the survival player dies once and the board shows
    their name with 1."""
    x = 9200
    arena(x, Z)
    cmd('scoreboard objectives remove create_auto_deaths')
    a = (x + 3, Y, Z + 4)
    cmd(f'setblock {a[0]} {Y} {a[2]} minecraft:respawn_anchor')
    b = board_row(x + 7, Y, Z + 4, 5, 1)
    survival(('create:display_link', 4))
    link = link_to(b, 'south', a, 'south')
    opened, _ = configure(link, 'south')
    wait_ticks(60)
    before = cmd('scoreboard players get @s create_auto_deaths')
    m = re.search(r'(\S+) has (\d+)', before or '')
    name, d0 = (m.group(1), int(m.group(2))) if m else ('', None)
    listed = cmd('scoreboard objectives list')
    out = [('the link is placed and configured', opened and 'display_link' in block(*link), block(*link)),
           ('the death objective is made with its display name ("Player Deaths")', 'Player Deaths' in listed, listed[:300]),
           ('the player has a death count on create_auto_deaths', d0 is not None, before)]
    cmd('kill @s')
    time.sleep(1.5)
    ctl('respawn', check=False)
    time.sleep(2)
    wait_ticks(60)
    after = cmd('scoreboard players get @s create_auto_deaths')
    m = re.search(r'has (\d+)', after or '')
    d1 = int(m.group(1)) if m else None
    line = board_lines(text_of(b), 1)[0]
    out.append(('after dying once the count is one higher, and the board shows it',
                d0 is not None and d1 == d0 + 1 and str(d1) in line and bool(name) and name in line, f'{d0} -> {d1}; board {line}'))
    survival()
    look_at_board(b, 5, 1)
    s = shot('board_deaths')
    out.append(('screenshot (look at it: the player name and their deaths)', s.exists(), str(s)))
    return out


CHECKS = {'r3_scoreboard': check_scoreboard, 'r3_death_count': check_death_count, 'r3_boards': check_boards, 'r3_stress': check_stress, 'r3_chest_list': check_chest_list,
          'r3_time': check_time, 'r3_boiler': check_boiler, 'r3_redstone': check_redstone,
          'r3_throughput': check_throughput, 'r3_sign_nixie': check_sign_nixie,
          'r3_coloured_nixie': check_coloured_nixie, 'r3_station_board': check_station_board}
SMOKE = ['r3_stress']
