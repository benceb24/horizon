"""In-game checks of package Q6 (see ingame.py; helpers in ingame_lib.py): copycat panels and steps, the
rose quartz lamp and the linked controller's frequency menu, by a survival player's clicks. Area: x 0-2000,
z 25000."""
from ingame_lib import *  # noqa: F401,F403

SHOTS = Path('/home/benceb/workspaces/horizon/.local/create-95/shots/q6')
Z = 25000


def shot(name):
    SHOTS.mkdir(parents=True, exist_ok=True)
    path = SHOTS / f'{name}.png'
    clean_shot(path)
    return path


def survival(*items):
    """The player in survival with these (item, count) and nothing else."""
    cmd('gamemode creative')
    cmd('clear @s')
    for item, n in items:
        cmd(f'give @s {item} {n}')
    cmd('gamemode survival')
    cmd('effect give @s minecraft:resistance 600 4 true')
    time.sleep(0.5)


def tp(x, y, z, yaw=None, pitch=None):
    rot = f' {yaw} {pitch}' if yaw is not None else ''
    cmd(f'tp @s {x} {y} {z}{rot}')
    time.sleep(0.6)


def material(pos):
    """The copycat's `Material` (Name and Properties) as the server keeps it."""
    return nbt(*pos, 'Material').replace(' ', '')


def click_with(item, pos, aim, stand):
    """The player stands at `stand`, holds `item` (None: an empty hand) and right-clicks at `aim`."""
    if item:
        to_hand(item)
    else:
        to_hand_empty()
    tp(*stand)
    ctl('look-at', *aim)
    time.sleep(0.4)
    ctl('mouse', 'right', 'click')
    wait_ticks(4)


def check_copycats():
    """A survival player places a wall of three copycat panels against stone and three steps on the floor,
    gives each a material by clicking it (oak planks, stone bricks, an oak log), turns the log panel with a
    second log click, reloads the world, takes one material back with a wrench and breaks a step: each
    material item is used up once and comes back once."""
    x = 0
    arena(x, Z)
    wall_z = Z + 4
    cmd(f'fill {x + 2} {Y} {wall_z} {x + 6} {Y + 2} {wall_z} minecraft:stone')
    survival(('create:copycat_panel', 4), ('create:copycat_step', 4), ('minecraft:oak_planks', 3),
             ('minecraft:stone_bricks', 3), ('minecraft:oak_log', 4), ('create:wrench', 1))
    out = []
    panels = [(x + 3 + i, Y, wall_z + 1) for i in range(3)]
    to_hand('create:copycat_panel')
    for p in panels:
        tp(p[0] + 0.5, Y, p[2] + 2.5)
        ctl('look-at-block', p[0], Y, wall_z, 'south')
        time.sleep(0.4)
        ctl('interact', p[0], Y, wall_z, 'south')
        wait_ticks(3)
    states = [block(*p) for p in panels]
    out.append(('the player places three panels against the wall (facing south, on the wall)',
                all('copycat_panel' in s and 'facing=south' in s for s in states), ' | '.join(states)))
    steps = [(x + 3 + i, Y, Z + 9) for i in range(3)]
    to_hand('create:copycat_step')
    for p in steps:
        tp(p[0] + 0.5, Y, p[2] + 2.5, 180, 30)
        ctl('interact', p[0], Y - 1, p[2], 'up')
        wait_ticks(3)
    states = [block(*p) for p in steps]
    out.append(('three steps placed on the floor (bottom half, facing north: away from the player)',
                all('copycat_step' in s and 'half=bottom' in s and 'facing=north' in s for s in states),
                ' | '.join(states)))
    mats = ['minecraft:oak_planks', 'minecraft:stone_bricks', 'minecraft:oak_log']
    for p, m in zip(panels, mats):
        click_with(m, p, (p[0] + 0.5, Y + 0.5, p[2] + 3.0 / 16 + 0.001), (p[0] + 0.5, Y, p[2] + 2.5))
    for p, m in zip(steps, mats):
        # The step's open south face (it fills the north half's bottom).
        click_with(m, p, (p[0] + 0.5, Y + 0.25, p[2] + 0.501), (p[0] + 0.5, Y, p[2] + 2.5))
    got = [material(p) for p in panels + steps]
    want = ['oak_planks', 'stone_bricks', 'oak_log'] * 2
    out.append(('each click gives the copycat its material (Material in its block entity)',
                all(w in g for g, w in zip(got, want)), ' | '.join(g[-90:] for g in got)))
    counts = {m: count_of(m) for m in mats}
    out.append(('each material item was used up once (planks 1, bricks 1, logs 2 left)',
                counts == {'minecraft:oak_planks': 1, 'minecraft:stone_bricks': 1, 'minecraft:oak_log': 2}, str(counts)))
    log_panel = panels[2]
    before = material(log_panel)
    click_with('minecraft:oak_log', log_panel, (log_panel[0] + 0.5, Y + 0.5, log_panel[2] + 3.0 / 16 + 0.001),
               (log_panel[0] + 0.5, Y, log_panel[2] + 2.5))
    after = material(log_panel)
    out.append(('a second log click turns the log (cycleMaterial: axis z -> x), using no log',
                'axis:"z"' in before and 'axis:"x"' in after and count_of('minecraft:oak_log') == 2,
                f'{before[-60:]} -> {after[-60:]}'))
    tp(x + 4.5, Y + 1, Z + 13.5)
    ctl('look-at', x + 4.5, Y + 0.5, Z + 6)
    time.sleep(1.5)
    s1 = shot('copycats_wall_and_steps')
    reload_world()
    kept = [material(p) for p in panels + steps]
    out.append(('after a reload every copycat keeps its material',
                all(w in g for g, w in zip(kept, want)), ' | '.join(g[-60:] for g in kept)))
    tp(x + 4.5, Y + 1, Z + 13.5)
    ctl('look-at', x + 4.5, Y + 0.5, Z + 6)
    time.sleep(2.0)
    s2 = shot('copycats_after_reload')
    # The wrench takes the planks back off the first panel.
    p = panels[0]
    click_with('create:wrench', p, (p[0] + 0.5, Y + 0.5, p[2] + 3.0 / 16 + 0.001), (p[0] + 0.5, Y, p[2] + 2.5))
    back = material(p)
    out.append(('a wrench click takes the planks back (copycat base again, the planks in the inventory)',
                'copycat_base' in back and count_of('minecraft:oak_planks') == 2 and 'copycat_panel' in block(*p),
                f'{back[-60:]} | planks {count_of("minecraft:oak_planks")}'))
    # Breaking the stone brick step drops the step and the bricks.
    st = steps[1]
    to_hand_empty()
    mine(st[0], st[1], st[2], seconds=8)
    wait_ticks(10)
    tp(st[0] + 0.5, Y, st[2] + 0.5)
    wait_ticks(30)
    gone = 'air' in block(*st)
    bricks, steps_left = count_of('minecraft:stone_bricks'), count_of('create:copycat_step')
    out.append(('breaking the brick step drops the step and its bricks (both picked up)',
                gone and bricks == 2 and steps_left == 2, f'{block(*st)} | bricks {bricks} | steps {steps_left}'))
    out.append(('screenshots (look at them: oak, stone brick and log panels on the wall, the same steps; '
                'the same after the reload)', s1.exists() and s2.exists(), f'{s1} {s2}'))
    return out


def lamp(pos):
    s = block(*pos)
    return ('powering=true' in s, 'powered=true' in s, s)


def check_lamp():
    """Three rose quartz lamps in a row and a redstone lamp beside the last: a lever on the first makes it
    glow and power; a lever on the last takes over (the first goes dark, the redstone lamp lights); a
    wrench toggles a lamp."""
    x = 200
    arena(x, Z)
    survival(('create:rose_quartz_lamp', 3), ('minecraft:lever', 2), ('create:wrench', 1))
    lamps = [(x + 4 + i, Y, Z + 4) for i in range(3)]
    to_hand('create:rose_quartz_lamp')
    for p in lamps:
        tp(p[0] + 0.5, Y, p[2] + 2.5, 180, 40)
        ctl('interact', p[0], Y - 1, p[2], 'up')
        wait_ticks(3)
    out = [('the player places three lamps (dark, unpowered)',
            all(lamp(p)[2].startswith('create:rose_quartz_lamp') and not lamp(p)[0] for p in lamps),
            ' | '.join(lamp(p)[2] for p in lamps))]
    cmd(f'setblock {lamps[2][0] + 1} {Y} {lamps[2][2]} minecraft:redstone_lamp')
    # Levers on the lamps' south faces.
    levers = [(lamps[0][0], Y, lamps[0][2] + 1), (lamps[2][0], Y, lamps[2][2] + 1)]
    to_hand('minecraft:lever')
    for p, l in zip((lamps[0], lamps[2]), levers):
        tp(l[0] + 0.5, Y, l[2] + 2.0)
        ctl('look-at-block', p[0], Y, p[2], 'south')
        time.sleep(0.3)
        ctl('interact', p[0], Y, p[2], 'south')
        wait_ticks(3)
    out.append(('two levers placed on the lamps', all('lever' in block(*l) for l in levers),
                ' | '.join(block(*l) for l in levers)))
    to_hand_empty()
    tp(levers[0][0] + 0.5, Y, levers[0][2] + 1.5)
    flip_lever(*levers[0])
    wait_ticks(4)
    first = [lamp(p) for p in lamps]
    out.append(('a lever turned on makes the first lamp glow (powered, powering) and only it',
                first[0][0] and first[0][1] and not first[1][0] and not first[2][0], ' | '.join(s for *_, s in first)))
    s1 = shot('lamp_first')
    tp(levers[1][0] + 0.5, Y, levers[1][2] + 1.5)
    flip_lever(*levers[1])
    wait_ticks(4)
    second = [lamp(p) for p in lamps]
    red = block(lamps[2][0] + 1, Y, lamps[2][2])
    out.append(('a second lever takes over: the last lamp glows, the first goes dark but stays powered',
                second[2][0] and not second[0][0] and second[0][1], ' | '.join(s for *_, s in second)))
    out.append(('the powering lamp lights the redstone lamp beside it', 'lit=true' in red, red))
    tp(x + 5.5, Y + 1, Z + 8.5)
    ctl('look-at', x + 5.5, Y + 0.5, Z + 4.5)
    time.sleep(1.0)
    s2 = shot('lamp_takeover')
    click_with('create:wrench', lamps[1], (lamps[1][0] + 0.5, Y + 0.5, lamps[1][2] + 1.001),
               (lamps[1][0] + 0.5, Y, lamps[1][2] + 2.5))
    out.append(('a wrench click toggles the middle lamp on', lamp(lamps[1])[0], lamp(lamps[1])[2]))
    out.append(('screenshots (look at them: the first lamp glowing pink; then the last one and the redstone lamp)',
                s1.exists() and s2.exists(), f'{s1} {s2}'))
    return out


def check_controller():
    """A sneaking use of a linked controller in the air opens its menu; the player picks a diamond and an
    emerald into the forward key's two slots, confirms, turns the controller on and holds W: a receiver
    link on diamond + emerald lights the lamp beside it."""
    x = 400
    arena(x, Z)
    rx = (x + 4, Y, Z + 4)
    nbt_ = '{FrequencyFirst:{id:"minecraft:diamond",count:1},FrequencyLast:{id:"minecraft:emerald",count:1}}'
    cmd(f'setblock {rx[0]} {Y} {rx[2]} create:redstone_link[facing=up,receiver=true]{nbt_}')
    cmd(f'setblock {rx[0] + 1} {Y} {rx[2]} minecraft:redstone_lamp')
    survival()
    cmd('item replace entity @s hotbar.0 with create:linked_controller 1')
    cmd('item replace entity @s hotbar.1 with minecraft:diamond 1')
    cmd('item replace entity @s hotbar.2 with minecraft:emerald 1')
    ctl('select', 1)
    tp(rx[0] + 0.5, Y, rx[2] + 3.5, 180, -60)
    ctl('key', 'shift', 'down')
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    time.sleep(0.3)
    ctl('key', 'shift', 'up')
    time.sleep(0.8)
    screen = ctl('status', check=False).get('screen')
    out = [('a sneaking use in the air opens the controller menu', screen not in (None, 'playing'), f'screen {screen}')]
    gw, gh = ctl('ui', check=False).get('gui_size') or [427, 240]
    # `LinkedControllerScreen`: the 179 x 109 background over the inventory, centred.
    ox, oy = (gw - 179) // 2 + 1, (gh - 221) // 2
    inv_y = oy + 109 + 4 + 18 + 58 + 8
    ghost = [(ox + 12 + 8, oy + 34 + 8), (ox + 12 + 8, oy + 52 + 8)]
    for hot, g in zip((1, 2), ghost):
        ctl('click-at', ox + 8 + hot * 18 + 8, inv_y)
        time.sleep(0.2)
        ctl('click-at', *g)
        wait_ticks(4)
    s1 = shot('controller_menu')
    ctl('click-at', ox + 179 - 33 + 9, oy + 109 - 24 + 9)  # confirm, at the background's bottom right
    time.sleep(0.8)
    screen = ctl('status', check=False).get('screen')
    out.append(('confirm closes the menu', screen in (None, 'playing'), f'screen {screen}'))
    held = cmd('data get entity @s SelectedItem')
    out.append(('the forward key\'s slots hold the diamond and the emerald', 'diamond' in held and 'emerald' in held, held[:300]))
    out.append(('the frequency items stay in the inventory', count_of('minecraft:diamond') == 1 and count_of('minecraft:emerald') == 1,
                f'diamond {count_of("minecraft:diamond")} emerald {count_of("minecraft:emerald")}'))
    ctl('mouse', 'right', 'click')
    time.sleep(0.5)
    ctl('key', 'w', 'down')
    wait_ticks(15)
    lamp_state = block(rx[0] + 1, Y, rx[2])
    ctl('key', 'w', 'up')
    out.append(('on, holding W lights the lamp at the receiver', 'lit=true' in lamp_state, lamp_state))
    ctl('key', 'escape', 'tap')
    time.sleep(0.5)
    ctl('close', check=False)
    out.append(('screenshot (look at it: diamond and emerald in the two left slots)', s1.exists(), str(s1)))
    return out


CHECKS = {'q6_copycats': check_copycats, 'q6_lamp': check_lamp, 'q6_controller': check_controller}
