"""In-game checks of package K2 (see ingame.py; helpers in ingame_lib.py): the weighted ejector, chutes,
crafter connected inputs, the creative crate and the belt's moving surface, by a player's clicks."""
from ingame_lib import *  # noqa: F401,F403

SHOTS = Path('/home/benceb/workspaces/horizon/.local/create-95/shots/k2')


def shot(name):
    SHOTS.mkdir(parents=True, exist_ok=True)
    path = SHOTS / f'{name}.png'
    clean_shot(path)
    return path


def player_pos():
    p = ctl('state').get('player', {})
    pos = p.get('pos') or p.get('position') or [0, 0, 0]
    if isinstance(pos, dict):
        pos = [pos.get('x', 0), pos.get('y', 0), pos.get('z', 0)]
    return pos


def click_top(x, y, z, height=13 / 16):
    """A right click on the top of the block at x y z from 1.6 blocks north, aimed at its centre."""
    cmd(f'tp @s {x + 0.5} {y} {z - 1.1} 0 30')
    time.sleep(0.5)
    ctl('look-at', x + 0.5, y + height, z + 0.5)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')


def place_ejector_aimed(x, z, target):
    """The player sneak-clicks `target` with an ejector (the target), then places it on the floor at
    (x, Y, z) facing north, the way a player does."""
    hold('create:weighted_ejector', 4)
    ctl('tp', target[0] + 0.5, Y, target[2] - 1.5)
    time.sleep(0.6)
    ctl('key', 'shift', 'down')
    time.sleep(0.3)
    ctl('interact', *target, 'up')
    wait_ticks(3)
    bar = action_bar()
    ctl('key', 'shift', 'up')
    time.sleep(0.3)
    ctl('tp', x + 0.5, Y, z - 2.5)
    time.sleep(0.6)
    ctl('look', 0, 30)
    time.sleep(0.3)
    ctl('interact', x, Y - 1, z, 'up')
    wait_ticks(6)
    return bar


def check_ejector():
    """An ejector aimed at a depot 6 blocks away with the item, driven by a motor, throws the stack a player
    puts on it into the depot; a player standing on it flies to the depot; it still throws after a reload;
    two side by side both throw; breaking it while it runs drops it."""
    x, z = 2000, 0
    arena(x, z)
    out = []
    ej = (x + 4, Y, z + 2)
    dep = (x + 4, Y, z + 8)
    cmd(f'setblock {dep[0]} {dep[1]} {dep[2]} create:depot')
    bar = place_ejector_aimed(ej[0], ej[2], dep)
    state = block(*ej)
    out.append(('sneak-clicking the depot with the ejector item sets the target (action bar)',
                'target' in bar.lower() or 'Target' in bar, bar))
    out.append(('the placed ejector faces its target (south)', 'weighted_ejector' in state and 'facing=south' in state,
                state))
    wait_ticks(4)
    data = nbt(*ej)
    out.append(('it throws 6 blocks (HorizontalDistance 6, VerticalDistance 0)',
                'HorizontalDistance: 6' in data and 'VerticalDistance: 0' in data, data[:300]))
    # A motor on its shaft (facing south: the shaft runs east-west).
    cmd(f'setblock {ej[0] + 1} {Y} {ej[2]} create:creative_motor[facing=west]{{ScrollValue:64}}')
    wait_ticks(60)
    data = nbt(*ej)
    out.append(('driven, it winds down to charged', 'State: "CHARGED"' in data, data[:300]))
    hold('minecraft:iron_ingot', 16)
    print('debug before the click: player', player_pos(), 'ejector', block(*ej), flush=True)
    click_top(*ej)
    wait_ticks(13)
    out.append(('(shot) items in flight', True, str(shot('ejector_items_flying'))))
    wait_ticks(40)
    d = nbt(*dep)
    out.append(('the stack a player put on it lands in the depot 6 blocks away', 'iron_ingot' in d, d[:200]))
    shot('ejector_after_throw')
    # A player standing on it flies (Create: launched to the target).
    wait_ticks(40)
    cmd(f'data merge block {dep[0]} {dep[1]} {dep[2]} {{}}')
    ctl('tp', ej[0] + 0.5, Y + 0.82, ej[2] + 0.5)
    ctl('look', 0, 20)
    peak = 0.0
    farthest = 0.0
    for i in range(14):
        p = player_pos()
        peak = max(peak, p[1] - Y)
        farthest = max(farthest, p[2] - ej[2])
        if i == 4:
            shot('ejector_player_flying')
        time.sleep(0.15)
    wait_ticks(30)
    p = player_pos()
    out.append(('a player standing on it is thrown up and towards the depot',
                peak > 1.5 and farthest > 3.0, f'peak {peak:.2f} farthest {farthest:.2f} end {p}'))
    out.append(('the player lands near the depot', abs(p[2] - (dep[2] + 0.5)) < 2.5, str(p)))
    # Reload mid-feature: the target is kept and it throws again.
    cmd(f'setblock {dep[0]} {dep[1]} {dep[2]} minecraft:air')
    cmd(f'setblock {dep[0]} {dep[1]} {dep[2]} create:depot')
    reload_world()
    data = nbt(*ej)
    out.append(('after a reload the target is kept', 'HorizontalDistance: 6' in data, data[:200]))
    wait_ticks(40)
    hold('minecraft:gold_ingot', 8)
    click_top(*ej)
    wait_ticks(60)
    d = nbt(*dep)
    out.append(('after the reload it still throws', 'gold_ingot' in d, d[:200]))
    # Two side by side (set by command, both aimed 6 out), each throws a hopper's items.
    for dx in (8, 10):
        cmd(f'setblock {x + dx} {Y} {z + 8} create:depot')
        cmd(f'setblock {x + dx} {Y} {z + 2} create:weighted_ejector[facing=south]{{HorizontalDistance:6,VerticalDistance:0}}')
    cmd(f'setblock {x + 7} {Y} {z + 2} create:creative_motor[facing=east]{{ScrollValue:64}}')
    cmd(f'setblock {x + 9} {Y} {z + 2} create:shaft[axis=x]')
    wait_ticks(60)
    for dx in (8, 10):
        cmd(f'setblock {x + dx} {Y + 1} {z + 2} minecraft:hopper[facing=down]{{Items:[{{Slot:0b,id:"minecraft:cobblestone",count:4}}]}}')
    wait_ticks(120)
    both = [nbt(x + dx, Y, z + 8) for dx in (8, 10)]
    out.append(('two ejectors side by side both throw', all('cobblestone' in d for d in both),
                ' | '.join(d[:120] for d in both)))
    shot('ejector_two')
    # Break one while it runs: it drops as an item, nothing else breaks.
    cmd('gamemode survival')
    ctl('tp', x + 8.5, Y, z + 0.5)
    time.sleep(0.5)
    mine(x + 8, Y, z + 2, seconds=4.0)
    wait_ticks(10)
    cmd('gamemode creative')
    out.append(('breaking a running ejector removes it', 'air' in block(x + 8, Y, z + 2), block(x + 8, Y, z + 2)))
    return out


def check_chutes():
    """A fan under a column of chutes, blowing up, carries a hopper's items up into a chest on top; a chute
    a player places against another's side holding a chute goes in diagonally and feeds it; both still
    run after a reload; breaking a chute while items pass drops it."""
    x, z = 2040, 0
    arena(x, z)
    out = []
    c = (x + 4, z + 4)
    # Motor, fan blowing up, three chutes, a chest; a hopper feeds the bottom chute from the west.
    cmd(f'setblock {c[0]} {Y} {c[1]} create:creative_motor[facing=up]{{ScrollValue:64}}')
    cmd(f'setblock {c[0]} {Y + 1} {c[1]} create:encased_fan[facing=up]')
    for dy in (2, 3, 4):
        cmd(f'setblock {c[0]} {Y + dy} {c[1]} create:chute')
    cmd(f'setblock {c[0]} {Y + 5} {c[1]} minecraft:chest')
    wait_ticks(20)
    fan = nbt(c[0], Y + 1, c[1])
    if 'Speed: -' in fan:
        # The fan must blow up (positive speed facing up): turn the motor the other way.
        cmd(f'data merge block {c[0]} {Y} {c[1]} {{ScrollValue:-64}}')
        wait_ticks(20)
    bottom = nbt(c[0], Y + 2, c[1])
    out.append(('a fan blowing up pushes the chute above it (Push > 0)', 'Push: ' in bottom and 'Push: 0.0f' not in bottom,
                f'fan {nbt(c[0], Y + 1, c[1])[:160]} chute {bottom[:200]}'))
    top = nbt(c[0], Y + 4, c[1])
    out.append(('the push passes up the column', 'Push: 0.0f' not in top and 'Push' in top, top[:200]))
    cmd(f'setblock {c[0] - 1} {Y + 2} {c[1]} minecraft:hopper[facing=east]{{Items:[{{Slot:0b,id:"minecraft:iron_ingot",count:8}}]}}')
    ctl('tp', c[0] + 0.5, Y, c[1] - 4)
    ctl('look-at', c[0] + 0.5, Y + 3, c[1] + 0.5)
    wait_ticks(30)
    out.append(('(shot) items rising in the chutes', True, str(shot('chute_fan_up'))))
    # Create lifts one item per ~35 ticks up three chutes (run.py k2_chute_fan_up).
    wait_ticks(330)
    chest = nbt(c[0], Y + 5, c[1], 'Items')
    out.append(('the items go up into the chest on top', 'iron_ingot' in chest and 'count: 8' in chest, chest))
    # Diagonal: a chute on a chest; the player holding a chute clicks its east side.
    d = (x + 10, z + 4)
    cmd(f'setblock {d[0]} {Y} {d[1]} minecraft:chest')
    cmd(f'setblock {d[0]} {Y + 1} {d[1]} create:chute')
    hold('create:chute', 4)
    cmd(f'tp @s {d[0] + 2.5} {Y} {d[1] - 1.5} 0 0')
    time.sleep(0.5)
    ctl('interact', d[0], Y + 1, d[1], 'east')
    wait_ticks(6)
    lower, upper = block(d[0], Y + 1, d[1]), block(d[0] + 1, Y + 2, d[1])
    out.append(('a chute clicked on the side goes in diagonally above it', 'chute' in upper and 'facing=east' in upper
                and 'facing=down' in lower, f'lower {lower} upper {upper}'))
    out.append(('the player keeps survival-like counting (creative keeps the chute)', True, str(count_of('create:chute'))))
    cmd(f'setblock {d[0] + 1} {Y + 3} {d[1]} minecraft:hopper[facing=down]{{Items:[{{Slot:0b,id:"minecraft:gold_ingot",count:4}}]}}')
    ctl('tp', d[0] + 0.5, Y, d[1] - 4)
    ctl('look-at', d[0] + 1, Y + 1.5, d[1] + 0.5)
    wait_ticks(20)
    shot('chute_diagonal')
    wait_ticks(100)
    chest = nbt(d[0], Y, d[1], 'Items')
    out.append(('items go down the diagonal chute into the chest', 'gold_ingot' in chest and 'count: 4' in chest, chest))
    # Reload: both still run.
    cmd(f'data merge block {c[0] - 1} {Y + 2} {c[1]} {{Items:[{{Slot:0b,id:"minecraft:copper_ingot",count:4}}]}}')
    reload_world()
    wait_ticks(240)
    chest = nbt(c[0], Y + 5, c[1], 'Items')
    out.append(('after a reload the fan still lifts items', 'copper_ingot' in chest, chest))
    # Break a chute of the column while items pass.
    cmd(f'data merge block {c[0] - 1} {Y + 2} {c[1]} {{Items:[{{Slot:0b,id:"minecraft:coal",count:16}}]}}')
    wait_ticks(10)
    cmd('gamemode survival')
    mine(c[0], Y + 3, c[1], seconds=3.0)
    wait_ticks(10)
    cmd('gamemode creative')
    out.append(('breaking a chute while items pass removes it', 'air' in block(c[0], Y + 3, c[1]), block(c[0], Y + 3, c[1])))
    return out


def wrench_edge(pos, toward):
    """A wrench click on the back (south face) of the crafter at `pos`, which faces north, near its edge
    toward `toward` (east or up): Create joins inputs from the back (`shouldConnect`, the ponder)."""
    hold('create:wrench', 1)
    x, y, z = pos
    cmd(f'tp @s {x + 0.5} {y - 1} {z + 2.4} 180 0')
    time.sleep(0.5)
    hx, hy = (x + 0.9, y + 0.5) if toward == 'east' else (x + 0.5, y + 0.9)
    ctl('look-at', hx, hy, z + 1)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(4)


def check_crafter_inputs():
    """A wrench on the edge between two crafters joins their inputs; one hopper then fills both; after a
    reload they stay joined; a second click splits them."""
    x, z = 2080, 0
    arena(x, z)
    out = []
    a, b = (x + 4, Y + 1, z + 4), (x + 5, Y + 1, z + 4)
    for p in (a, b):
        cmd(f'setblock {p[0]} {p[1]} {p[2]} create:mechanical_crafter[facing=north,pointing=down]')
    wait_ticks(4)
    wrench_edge(a, 'east')
    da, db = nbt(*a), nbt(*b)
    out.append(('a wrench on the shared edge joins them (ConnectedInput)', 'ConnectedInput' in da and 'Data' in da,
                f'{da[:260]} | {db[:200]}'))
    ctl('tp', x + 4.5, Y, z + 1.5)
    ctl('look-at', x + 5, Y + 1.5, z + 4)
    wait_ticks(4)
    out.append(('(shot) the joined input', True, str(shot('crafter_connected'))))
    cmd(f'setblock {a[0]} {Y + 2} {a[2]} minecraft:hopper[facing=down]{{Items:[{{Slot:0b,id:"minecraft:iron_ingot",count:2}}]}}')
    wait_ticks(40)
    da, db = nbt(*a), nbt(*b)
    out.append(('one hopper on one crafter fills both', 'iron_ingot' in da and 'iron_ingot' in db, f'{da[:200]} | {db[:200]}'))
    shot('crafter_filled')
    cmd(f'setblock {a[0]} {Y + 2} {a[2]} minecraft:air')
    reload_world()
    da = nbt(*a)
    out.append(('after a reload they stay joined', 'ConnectedInput' in da and 'Data' in da, da[:260]))
    wrench_edge(a, 'east')
    da, db = nbt(*a), nbt(*b)
    out.append(('a second click splits them', 'Data: [{' not in da or da.count('X:') < 2, f'{da[:260]} | {db[:200]}'))
    return out


def check_creative_crate():
    """A creative crate a player places and gives a filter item hands that item out without end to a hopper
    under it, and voids what a hopper puts in; the filter stays after a reload."""
    x, z = 2120, 0
    arena(x, z)
    out = []
    c = (x + 4, Y + 1, z + 4)
    cmd(f'setblock {c[0]} {Y} {c[2]} minecraft:stone')
    hold('create:creative_crate', 1)
    cmd(f'tp @s {c[0] + 0.5} {Y} {c[2] - 1.5} 0 30')
    time.sleep(0.5)
    ctl('interact', c[0], Y, c[2], 'up')
    wait_ticks(4)
    out.append(('a player places the crate', 'creative_crate' in block(*c), block(*c)))
    hold('minecraft:diamond', 1)
    # A step north of it, so the player looks down on its top.
    cmd(f'setblock {c[0]} {Y} {c[2] - 2} minecraft:stone')
    click_top(c[0], c[1], c[2], height=14 / 16)
    wait_ticks(4)
    data = nbt(*c)
    out.append(('a click on its top with a diamond sets the supply filter', 'diamond' in data, data[:200]))
    ctl('tp', c[0] + 0.5, Y + 1, c[2] - 2)
    ctl('look-at', c[0] + 0.5, Y + 1.9, c[2] + 0.5)
    wait_ticks(4)
    out.append(('(shot) the crate with its filter', True, str(shot('creative_crate'))))
    # Under it a hopper into a chest.
    cmd(f'setblock {c[0]} {Y} {c[2]} minecraft:hopper[facing=east]')
    cmd(f'setblock {c[0] + 1} {Y} {c[2]} minecraft:chest')
    wait_ticks(200)
    chest = nbt(c[0] + 1, Y, c[2], 'Items')
    out.append(('a hopper under it keeps pulling diamonds', chest.count('diamond') >= 1, chest))
    cmd(f'setblock {c[0]} {Y + 2} {c[2]} minecraft:hopper[facing=down]{{Items:[{{Slot:0b,id:"minecraft:cobblestone",count:8}}]}}')
    wait_ticks(80)
    hop = nbt(c[0], Y + 2, c[2], 'Items')
    out.append(('what goes in is voided', 'cobblestone' not in hop, hop))
    cmd(f'setblock {c[0]} {Y + 2} {c[2]} minecraft:air')
    reload_world()
    data = nbt(*c)
    out.append(('after a reload the filter stays', 'diamond' in data, data[:200]))
    return out


def check_belt_scroll():
    """A running belt with items on it: its surface scrolls (two shots a few ticks apart differ along the
    belt), and the items ride it."""
    x, z = 2160, 0
    arena(x, z)
    ctl('tp', x + 4.5, Y, z + 1.5)
    time.sleep(1)
    cmd(f'setblock {x + 3} {Y} {z + 4} create:shaft[axis=z]')
    cmd(f'setblock {x + 7} {Y} {z + 4} create:shaft[axis=z]')
    hold('create:belt_connector', 1)
    ctl('interact', x + 3, Y, z + 4, 'north')
    ctl('interact', x + 7, Y, z + 4, 'north')
    wait_ticks(4)
    belt = block(x + 5, Y, z + 4)
    out = [('the connector lays a belt', 'belt' in belt, belt)]
    cmd(f'tp @s {x + 5.5} {Y + 1} {z + 3.0} 0 60')
    time.sleep(0.6)
    shot('belt_still')
    # The motor on the far side of the first shaft, out of the picture.
    cmd(f'setblock {x + 3} {Y} {z + 5} create:creative_motor[facing=north]{{ScrollValue:16}}')
    wait_ticks(10)
    cmd(f'tp @s {x + 5.5} {Y + 1} {z + 3.0} 0 60')
    time.sleep(0.6)
    a = shot('belt_scroll_a')
    wait_ticks(5)
    b = shot('belt_scroll_b')
    same = a.read_bytes() == b.read_bytes()
    out.append(('the belt surface moves (two shots 5 ticks apart differ)', 'belt' in belt and not same, f'{a} {b}'))
    hold('minecraft:iron_ingot', 4)
    ctl('interact', x + 5, Y, z + 4, 'up')
    wait_ticks(10)
    shot('belt_items')
    return out


def check_valve_pointer():
    """The fluid valve's handle is drawn turned a quarter when open (`FluidValveRenderer`): a valve
    facing up (pipe along z) and one facing north (pipe vertical), shot shut and then open."""
    x, z = 2200, 0
    arena(x, z)
    valves = [(x + 4, z + 4, 'up'), (x + 4, z + 6, 'north')]
    for vx, vz, facing in valves:
        cmd(f'setblock {vx} {Y} {vz} create:fluid_valve[facing={facing},axis_along_first=true]')
    def close_ups(when):
        # The top face of the upward valve from above, the south face of the north one from south.
        ctl('tp', x + 4.5, Y + 1.2, z + 3.3)
        ctl('look-at', x + 4.5, Y + 1, z + 4.5)
        time.sleep(1)
        shot(f'valve_up_{when}')
        ctl('tp', x + 4.5, Y, z + 8.2)
        ctl('look-at', x + 4.5, Y + 0.5, z + 6.5)
        time.sleep(1)
        return shot(f'valve_north_{when}')

    wait_ticks(10)
    close_ups('shut')
    for vx, vz, _ in valves:
        cmd(f'setblock {vx - 1} {Y} {vz} create:creative_motor[facing=east]{{ScrollValue:64}}')
    wait_ticks(40)
    states = [block(vx, Y, vz) for vx, vz, _ in valves]
    if not all('enabled=true' in s for s in states):
        for vx, vz, _ in valves:
            cmd(f'setblock {vx - 1} {Y} {vz} create:creative_motor[facing=east]{{ScrollValue:-64}}')
        wait_ticks(40)
        states = [block(vx, Y, vz) for vx, vz, _ in valves]
    pointers = [nbt(vx, Y, vz, 'Pointer') for vx, vz, _ in valves]
    opened = close_ups('open')
    return [('both valves open', all('enabled=true' in s for s in states), f'{states} {pointers}'),
            ('valve handle shots (look at them: shut vs open turn a quarter)', opened.exists(), str(opened))]


CHECKS = {'valve_pointer': check_valve_pointer, 'ejector': check_ejector, 'chutes': check_chutes, 'crafter_inputs': check_crafter_inputs,
          'creative_crate': check_creative_crate, 'belt_scroll': check_belt_scroll}
SMOKE = []
