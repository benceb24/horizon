"""In-game checks of package F6 (see ingame.py; helpers in ingame_lib.py): factory gauges wired to
redstone links and display links, train status and observed train names on display boards, and a
sample of R3's display sources not checked before. A survival player does the clicks.

- `f6_gauge_links`: a gauge watching 10 iron on a network with 64. From its screen ("new input") the
  player clicks a transmitter link on the same wall: a far receiver's lamp lights while the gauge is
  satisfied and goes out when the network drops to 5. A receiver link wired the same way powers the
  panel (`RedstonePowered`) when its frequency is on. A display link wired to the gauge shows the
  gauge status ("Iron") on a board. The links survive a reload; breaking one makes the gauge forget it.
- `f6_train_display`: T7's two-station line with a 30 s wait. A link on station A (train status
  source) shows the departure countdown while the train waits there; a link on a track observer
  shows the train's name while it passes.
- `f6_sources`: speedometer, cuckoo clock stopwatch, smart observer counts (items, fluids), fluid list,
  package address, threshold switch fill level, respawn anchor death count, lectern target.

Areas: x 21000..23000, z 9000 (trains at x -9000). Screenshots: .local/create-95/shots/f6."""
import math

from ingame_lib import *  # noqa: F401,F403
from ingame_checks import l3, l5, r3

SHOTS = Path('/home/benceb/workspaces/horizon/.local/create-95/shots/f6')
Z = 9000


def shot(name):
    SHOTS.mkdir(parents=True, exist_ok=True)
    path = SHOTS / f'{name}.png'
    clean_shot(path)
    return path


def raw_shot(name):
    SHOTS.mkdir(parents=True, exist_ok=True)
    path = SHOTS / f'{name}.png'
    ctl('screenshot', str(path))
    return path


def freq_nbt(first, last):
    return f'{{FrequencyFirst:{{id:"{first}",count:1}},FrequencyLast:{{id:"{last}",count:1}}}}'


def wire(g, s, stand, target, target_stand):
    """From the panel's screen, "new input", then a click on `target` (a link on the same wall)."""
    left, top, _ = l5.panel_origin(False)
    l5.open_screen(g, s, stand)
    ctl('click-at', left + 31 + 9, top + 47 + 9)
    time.sleep(0.6)
    to_hand_empty()
    ctl('tp', *target_stand)
    time.sleep(0.4)
    ctl('look-at', target[0] + 0.5, target[1] + 0.5, target[2] + 0.2)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(6)
    return action_bar()


def break_south(pos):
    """A pickaxe held on the block's south side until it breaks."""
    cmd('item replace entity @s hotbar.0 with minecraft:iron_pickaxe')
    ctl('select', 1)
    ctl('tp', pos[0] + 0.5, pos[1] - 1, pos[2] + 2.0)
    time.sleep(0.5)
    ctl('look-at', pos[0] + 0.5, pos[1] + 0.5, pos[2] + 0.2)
    time.sleep(0.3)
    ctl('mouse', 'left', 'down')
    end = time.time() + 4
    while time.time() < end and 'air' not in block(*pos):
        time.sleep(0.1)
    ctl('mouse', 'left', 'up')
    wait_ticks(6)


def lit(pos):
    return 'lit=true' in block(*pos)


def check_gauge_links():
    x = 21000
    z = l5.Z
    l3.arena(x, z)
    cmd(f'forceload add {x - 2} {z - 2} {x + 30} {z + 22}')
    cmd(f'fill {x - 2} {Y - 1} {z - 2} {x + 30} {Y - 1} {z + 22} minecraft:stone')
    for y0 in (Y, Y + 20):  # a fill is at most 32768 blocks
        cmd(f'fill {x - 2} {y0} {z - 2} {x + 30} {y0 + 19} {z + 22} minecraft:air')
    out = []
    pa, link = l5.iron_line(x + 4, '[{Slot:0b,id:"minecraft:iron_ingot",count:64}]')
    chest = (pa[0], Y, pa[2] - 1)
    cmd(f'fill {x + 6} {Y} {z + 10} {x + 14} {Y + 2} {z + 10} minecraft:stone')
    w = (x + 7, Y + 1, z + 10)
    g = (w[0], w[1], w[2] + 1)
    stand = (g[0] + 0.5, Y, g[2] + 2.0)
    l5.tuned_gauges(link, 1)
    l3.place_on(*w, 'south', stand)
    slots = l5.active_slots(g)
    out.append(('a tuned gauge goes on the wall with one panel', len(slots) == 1, f'{block(*g)} {slots}'))
    if len(slots) != 1:
        return out
    s = slots[0]
    l3.survival_hold('minecraft:iron_ingot', 1)
    l5.click_panel(g, s, stand)
    l5.set_target(g, s, stand, 24)
    wait_ticks(30)
    out.append(('the panel watches iron, target 10, and is satisfied (64 in the network)',
                'iron_ingot' in l5.panel(g, s, 'Filter') and l5.num(l5.panel(g, s, 'FilterAmount')) == 10
                and '1b' in l5.panel(g, s, 'Satisfied'),
                f"{l5.panel(g, s, 'Filter')} {l5.panel(g, s, 'FilterAmount')} {l5.panel(g, s, 'Satisfied')}"))
    # A transmitter link on the wall beside the gauge, a far receiver with a lamp.
    tx = (x + 9, Y + 1, z + 11)
    cmd(f'setblock {tx[0]} {tx[1]} {tx[2]} create:redstone_link[facing=south,receiver=false]'
        + freq_nbt('minecraft:diamond', 'minecraft:gold_ingot'))
    rx = (x + 24, Y, z + 4)
    lamp = (rx[0] + 1, Y, rx[2])
    cmd(f'setblock {rx[0]} {Y} {rx[2]} create:redstone_link[facing=up,receiver=true]'
        + freq_nbt('minecraft:diamond', 'minecraft:gold_ingot'))
    cmd(f'setblock {lamp[0]} {Y} {lamp[2]} minecraft:redstone_lamp')
    wait_ticks(10)
    out.append(('before wiring, the far lamp is off', not lit(lamp), block(*lamp)))
    bar = wire(g, s, stand, tx, (tx[0] + 0.5, Y, tx[2] + 2.0))
    wait_ticks(20)
    out.append(('"new input" and a click on the transmitter wires it (the action bar names the link)',
                'LinkedGauges' in nbt(*tx) and str(g[0]) in nbt(*tx, 'LinkedGauges'), f'{bar} | {nbt(*tx)[:300]}'))
    out.append(('the panel lists the link', str(tx[0]) in l5.panel(g, s, 'TargetedByLinks'),
                l5.panel(g, s, 'TargetedByLinks')[:300]))
    out.append(('the gauge is satisfied: the transmitter sends and the far lamp lights',
                lit(lamp), f'{block(*tx)} | {nbt(*tx, "Transmit")} | {block(*lamp)}'))
    # The hover label with the count, and the red path.
    to_hand_empty()
    ctl('tp', g[0] + 1.5, Y, g[2] + 2.5)
    time.sleep(0.4)
    ctl('look-at', *l5.slot_point(g, s, 0.02))
    time.sleep(1.0)
    s1 = shot('gauge_hover_link')
    # The network drops to 5: not satisfied, the lamp goes out.
    cmd(f'item replace block {chest[0]} {Y} {chest[2]} container.0 with minecraft:iron_ingot 5')
    wait_ticks(60)
    out.append(('down to 5 iron the gauge is not satisfied and the far lamp goes out',
                '0b' in l5.panel(g, s, 'Satisfied') and not lit(lamp),
                f"{l5.panel(g, s, 'Satisfied')} {l5.panel(g, s, 'LastLevel')} {block(*lamp)}"))
    cmd(f'item replace block {chest[0]} {Y} {chest[2]} container.0 with minecraft:iron_ingot 64')
    wait_ticks(60)
    out.append(('back to 64 the lamp lights again', lit(lamp), block(*lamp)))
    # A receiver link as an input: its signal powers the panel.
    rl = (x + 11, Y + 1, z + 11)
    cmd(f'setblock {rl[0]} {rl[1]} {rl[2]} create:redstone_link[facing=south,receiver=true]'
        + freq_nbt('minecraft:emerald', 'minecraft:emerald'))
    wait_ticks(4)
    bar2 = wire(g, s, stand, rl, (rl[0] + 0.5, Y, rl[2] + 2.0))
    wait_ticks(10)
    out.append(('a receiver link wired the same way is listed, the panel unpowered while its frequency is off',
                str(rl[0]) in l5.panel(g, s, 'TargetedByLinks') and '1b' not in l5.panel(g, s, 'RedstonePowered'),
                f"{bar2} | {l5.panel(g, s, 'TargetedByLinks')[:300]} {l5.panel(g, s, 'RedstonePowered')}"))
    src = (x + 24, Y, z + 7)
    cmd(f'setblock {src[0]} {Y} {src[2]} create:redstone_link[facing=up,receiver=false]'
        + freq_nbt('minecraft:emerald', 'minecraft:emerald'))
    cmd(f'setblock {src[0] + 1} {Y} {src[2]} minecraft:redstone_block')
    wait_ticks(20)
    out.append(('a transmitter on that frequency, powered: the panel is redstone powered',
                '1b' in l5.panel(g, s, 'RedstonePowered'), l5.panel(g, s, 'RedstonePowered')))
    cmd(f'setblock {src[0] + 1} {Y} {src[2]} minecraft:air')
    wait_ticks(20)
    out.append(('unpowered again when the transmitter goes quiet', '1b' not in l5.panel(g, s, 'RedstonePowered'),
                l5.panel(g, s, 'RedstonePowered')))
    # A display link: clicked on a board, placed on the wall, wired to the gauge.
    b = r3.board_row(x + 18, Y + 2, z + 15, 5)
    r3.survival(('create:display_link', 2))
    dl_wall = (x + 13, Y + 1, z + 10)
    dl = r3.link_to(b, 'south', dl_wall, 'south')
    out.append(('a display link goes on the wall, facing south', 'display_link' in block(*dl) and 'facing=south' in block(*dl),
                block(*dl)))
    bar3 = wire(g, s, stand, dl, (dl[0] + 0.5, Y, dl[2] + 2.0))
    wait_ticks(10)
    out.append(('wired to the gauge, the display link lists it', 'LinkedGauges' in nbt(*dl), f'{bar3} | {nbt(*dl)[:300]}'))
    opened, s2 = r3.configure(dl, 'south', None)
    data = nbt(*dl)
    out.append(('its screen picks the gauge status source', opened and 'gauge_status' in data, data[:300]))
    wait_ticks(40)
    board = r3.text_of(b)
    out.append(('the board shows the gauge status (Iron)', 'iron_ingot"' in board and 'minecraft:iron_ingot"}' not in board, board[:500]))
    r3.look_at_board(b, 5)
    s3 = shot('board_gauge_status')
    ctl('tp', x + 10.5, Y + 1, z + 15.5)
    ctl('look-at', x + 10.5, Y + 1.5, z + 10.9)
    time.sleep(1.0)
    s4 = shot('gauge_link_paths')
    # A reload: the wiring stays.
    reload_world()
    wait_ticks(60)
    out.append(('after a reload the links stay wired and the lamp is lit',
                str(tx[0]) in l5.panel(g, s, 'TargetedByLinks') and 'LinkedGauges' in nbt(*tx) and lit(lamp),
                f"{l5.panel(g, s, 'TargetedByLinks')[:200]} | {block(*lamp)}"))
    # Breaking the transmitter: the gauge forgets it, the lamp goes out.
    break_south(tx)
    wait_ticks(20)
    out.append(('breaking the transmitter: it is gone from the panel and the far lamp is off',
                'air' in block(*tx) and f'{tx[0]}, {tx[1]}' not in l5.panel(g, s, 'TargetedByLinks') and not lit(lamp),
                f"{block(*tx)} | {l5.panel(g, s, 'TargetedByLinks')[:300]} | {block(*lamp)}"))
    out.append(('screenshots (look at them: the hover label with the count; the board; the red, green paths)',
                s1.exists() and s3.exists() and s4.exists(), f'{s1} {s3} {s4}'))
    cmd('gamemode creative')
    return out


def check_train_display():
    from ingame_checks import t6, t7
    from ingame_checks.t4 import floor, lay_row, place_station
    x, z = -9000, 9000
    zl = z + 4
    floor(x - 32, z, x + 132, z + 18)
    lay_row(x - 30, x + 130, zl)
    wait_ticks(10)
    sa, stand_a, err = t7.place_station_facing(x, z, 'F6HomeA', 1)
    sb = stand_b = None
    if not err:
        sb, stand_b, err = place_station(x + 96, z, 'F6HomeB')
    if err:
        return [('two stations are placed and named', False, err)]
    o = t6.put_signal(t6.OBSERVER, x + 48, zl, 1)
    obs = (o[0], Y, o[1])
    out = [('a track observer is bound to the line', 'TargetTrack' in nbt(*obs), nbt(*obs)[-200:])]
    built = t7.assemble_conducted(x + 96, z, sb, stand_b)
    if built[0] is None:
        return out + [('a conducted train is assembled at F6HomeB', False, str(built)[:300])]
    train, front, off, _ = built
    # Boards and links before the train sets off.
    b1 = r3.board_row(x + 8, Y + 1, z + 12, 5)
    b2 = r3.board_row(x + 44, Y + 1, z + 12, 5)
    r3.survival(('create:display_link', 4))
    l1 = r3.link_to(b1, 'south', sa, 'south')
    opened1, s1 = r3.configure(l1, 'south', 'link_screen_train_status', source_steps=1)
    d1 = nbt(*l1)
    out.append(('a link on station A picks the train status source', opened1 and 'train_status' in d1, d1[:300]))
    l2 = r3.link_to(b2, 'south', obs, 'south')
    opened2, s2 = r3.configure(l2, 'south', 'link_screen_observed_train')
    d2 = nbt(*l2)
    out.append(('a link on the observer picks the observed train name source',
                opened2 and 'observed_train_name' in d2, d2[:300]))
    cmd('gamemode creative')
    old = t7.schedule_nbt.__defaults__
    t7.schedule_nbt.__defaults__ = (30,)
    try:
        taken, details = t7.hand_over(train, math.floor(front[0] + off), zl, 'F6HomeA', 'F6HomeB')
    finally:
        t7.schedule_nbt.__defaults__ = old
    out.append(('the train takes the schedule (F6HomeA, F6HomeB, 30 s waits)', taken, details))
    if not taken:
        return out
    name = ''
    seen_name = seen_status = ''
    t1 = t2 = ''
    states = set()
    shot_obs = shot_status = None
    end = time.time() + 150
    while time.time() < end and not (seen_name and seen_status):
        t2 = r3.text_of(b2)
        if not seen_name and r3.has_text(t2)[0]:
            seen_name = t2
            r3.look_at_board(b2, 5)
            shot_obs = shot('board_observed_train')
        t1 = r3.text_of(b1)
        states.add(t7.nav(train).get('state', '?'))
        if not seen_status and r3.has_text(t1)[0]:
            seen_status = t1
            r3.look_at_board(b1, 5)
            shot_status = shot('board_train_status')
        time.sleep(0.5)
    n = t7.nav(train)
    name = n.get('name', '') or ''
    out.append(('the observer board shows the train\'s name while it passes', bool(seen_name)
                and ('Train' in seen_name or (name and name in seen_name)), f'{name} | {seen_name[:400]}'))
    out.append(('the station board shows the departure countdown while the train waits at A', bool(seen_status),
                f'{seen_status[:400]} | last {t1[:300]} | states {sorted(states)}'))
    out.append(('screenshots (look at them: the train name; the countdown)',
                bool(shot_obs and shot_obs.exists() and shot_status and shot_status.exists()), f'{shot_obs} {shot_status}'))
    return out


def check_sources():
    x = 22000
    out = []

    # Speedometer: a motor at 64 rpm.
    def speed():
        cmd(f'setblock {x + 2} {Y} {Z + 4} create:creative_motor[facing=east]{{ScrollValue:64}}')
        cmd(f'setblock {x + 3} {Y} {Z + 4} create:speedometer[facing=up,axis_along_first=true]')
        wait_ticks(10)
    out += prefix('speedometer', simple(x, speed, (x + 3, Y, Z + 4), 'south', 'the board shows 64 (rpm)',
                                        lambda d: '64' in d, 'board_speed'))

    # Cuckoo clock stopwatch.
    x2 = x + 200
    c = (x2 + 3, Y + 1, Z + 4)

    def clock():
        cmd(f'setblock {c[0]} {c[1]} {c[2] - 1} create:creative_motor[facing=south]{{ScrollValue:32}}')
        cmd(f'setblock {c[0]} {c[1]} {c[2]} create:cuckoo_clock[facing=south]')
        wait_ticks(10)
    out += prefix('stopwatch', simple(x2, clock, c, 'east', 'the board shows a running stopwatch (m:ss)',
                                      lambda d: re.search(r'\d:\d\d', d) is not None, 'board_stopwatch', steps=1,
                                      want='stopwatch'))

    # Smart observer on a chest: item count.
    x3 = x + 400
    ch = (x3 + 3, Y, Z + 4)

    def chest():
        cmd(f'setblock {ch[0]} {Y} {ch[2]} minecraft:chest[facing=south]'
            '{Items:[{Slot:0b,id:"minecraft:cobblestone",count:40},{Slot:1b,id:"minecraft:oak_log",count:7}]}')
        cmd(f'setblock {ch[0] + 1} {Y} {ch[2]} create:content_observer[facing=west,target=wall]')
    out += prefix('item count', simple(x3, chest, (ch[0] + 1, Y, ch[2]), 'south', 'the board shows 47 items',
                                       lambda d: '47' in d, 'board_item_count', want='count_items'))

    # Smart observer on a fluid tank, filled by a player's water buckets: count and list.
    for i, (steps, want, what, expect, name) in enumerate((
            (2, 'count_fluids', 'the board shows 2 buckets of fluid', lambda d: '2' in d and 'B' in d, 'board_fluid_count'),
            (3, 'list_fluids', 'the board lists water', lambda d: 'Water' in d or 'water' in d, 'board_fluid_list'))):
        xi = x + 600 + 200 * i
        t = (xi + 3, Y, Z + 4)

        def tank(t=t):
            cmd(f'setblock {t[0]} {Y} {t[2]} create:fluid_tank')
            cmd(f'setblock {t[0] + 1} {Y} {t[2]} create:content_observer[facing=west,target=wall]')
            r3.survival(('minecraft:water_bucket', 1))
            time.sleep(0.6)
            for _ in range(2):
                to_hand('minecraft:water_bucket')
                r3.stand_before(t, 'south')
                ctl('mouse', 'right', 'click')
                wait_ticks(6)
                cmd('clear @s minecraft:bucket')
                cmd('give @s minecraft:water_bucket 1')
                time.sleep(0.6)
            cmd('clear @s')
            wait_ticks(4)
        out += prefix(want, simple(xi, tank, (t[0] + 1, Y, t[2]), 'south', what, expect, name, steps=steps, want=want,
                                   width=5, extra=lambda t=t: nbt(*t)[:200]))

    # Smart observer on a chest holding a package: its address.
    x5 = x + 1000
    pc = (x5 + 3, Y, Z + 4)

    def pkg():
        cmd(f'setblock {pc[0]} {Y} {pc[2]} minecraft:chest[facing=south]'
            '{Items:[{Slot:0b,id:"create:cardboard_package_12x12",count:1,components:{"create:package_address":"Mill",'
            '"create:package_contents":[{slot:0,item:{id:"minecraft:apple",count:3}}]}}]}')
        cmd(f'setblock {pc[0] + 1} {Y} {pc[2]} create:content_observer[facing=west,target=wall]')
    out += prefix('package address', simple(x5, pkg, (pc[0] + 1, Y, pc[2]), 'south', 'the board shows the address Mill',
                                            lambda d: 'Mill' in d, 'board_package_address', steps=4,
                                            want='read_package_address'))

    # Threshold switch on a chest a third full: the fill level bar.
    x6 = x + 1200
    sc = (x6 + 3, Y, Z + 4)

    def switch():
        items = ','.join(f'{{Slot:{i}b,id:"minecraft:cobblestone",count:64}}' for i in range(9))
        cmd(f'setblock {sc[0]} {Y} {sc[2]} minecraft:chest[facing=south]{{Items:[{items}]}}')
        cmd(f'setblock {sc[0] + 1} {Y} {sc[2]} create:stockpile_switch[facing=west]')
        wait_ticks(20)
    out += prefix('fill level', simple(x6, switch, (sc[0] + 1, Y, sc[2]), 'south', 'the board shows 33% (9 of 27 slots)',
                                       lambda d: '33%' in d, 'board_fill_level',
                                       want='fill_level', width=5))

    # Respawn anchor: the player's deaths.
    x7 = x + 1400
    ra = (x7 + 3, Y, Z + 4)

    def anchor():
        cmd(f'setblock {ra[0]} {Y} {ra[2]} minecraft:respawn_anchor')
        cmd('gamerule doImmediateRespawn true')
        cmd('gamemode survival')
        cmd('effect clear @s')
        cmd('kill @s')
        time.sleep(1.5)
        ctl('respawn', check=False)
        time.sleep(1.5)
        cmd('gamerule doImmediateRespawn false')
    out += prefix('death count', simple(x7, anchor, ra, 'south', 'the board lists the player with a death',
                                        lambda d: re.search(r'Text: "\s*[1-9]', d) is not None or '1' in d,
                                        'board_death_count', want='death', width=5, height=2, wait=120))

    # Lectern target: a target block with a lever, a link to a lectern with a book and quill.
    x8 = x + 1600
    arena(x8, Z)
    tg = (x8 + 3, Y, Z + 4)
    lec = (x8 + 8, Y, Z + 4)
    cmd(f'setblock {tg[0]} {Y} {tg[2]} minecraft:target')
    cmd(f'setblock {tg[0] - 1} {Y} {tg[2]} minecraft:lever[face=wall,facing=west,powered=true]')
    cmd(f'setblock {lec[0]} {Y} {lec[2]} minecraft:lectern[facing=south,has_book=true]'
        '{Book:{id:"minecraft:writable_book",count:1}}')
    r3.survival(('create:display_link', 2))
    link = r3.link_to(lec, 'south', tg, 'south')
    opened, _ = r3.configure(link, 'south')
    wait_ticks(60)
    book = nbt(*lec, 'Book')
    out.append(('lectern: the book and quill becomes a printed book with 15 on its page',
                opened and 'written_book' in book and '15' in book, book[:400]))
    ctl('tp', lec[0] + 0.5, Y + 1, lec[2] + 2.5)
    ctl('look-at', lec[0] + 0.5, Y + 0.9, lec[2] + 0.5)
    time.sleep(0.6)
    s = shot('lectern_printed')
    out.append(('lectern screenshot (look at it: the book on the lectern)', s.exists(), str(s)))
    cmd('gamemode creative')
    return out


def prefix(name, rows):
    return [(f'{name}: {what}', ok, detail) for what, ok, detail in rows]


def simple(x, setup, source, face, what, expect, shot_name, steps=0, want=None, width=4, height=1, wait=40, extra=None):
    """R3's `simple_source`, with the source scrolled `steps` down and the chosen source checked."""
    arena(x, Z)
    setup()
    b = r3.board_row(x + 7, Y + height - 1, Z + 4, width, height)
    r3.survival(('create:display_link', 4))
    link = r3.link_to(b, 'south', source, face)
    opened, _ = r3.configure(link, 'south', source_steps=steps)
    data = nbt(*link)
    wait_ticks(wait)
    board = r3.text_of(b)
    r3.look_at_board(b, width, height)
    s = shot(shot_name)
    rows = [('the link is placed and its source picked', opened and 'display_link' in block(*link)
             and (want is None or want in data), data[:240])]
    rows.append((what, expect(board), board[:500] + (' | ' + extra() if extra else '')))
    rows.append((f'screenshot (look at it: {what})', s.exists(), str(s)))
    cmd('gamemode creative')
    return rows


CHECKS = {'f6_gauge_links': check_gauge_links, 'f6_train_display': check_train_display, 'f6_sources': check_sources}
SMOKE = ['f6_gauge_links']
