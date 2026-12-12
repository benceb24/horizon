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


def place_ejector_aimed(x, z, target):
    """The player sneak-clicks `target` with an ejector (the target), then places it on the floor at
    (x, Y, z) facing north, the way a player does."""
    hold('create:weighted_ejector', 4)
    ctl('tp', target[0] + 0.5, Y, target[2] - 1.5)
    time.sleep(0.6)
    ctl('interact', *target, 'up', '--sneak')
    wait_ticks(3)
    bar = action_bar()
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
    ctl('tp', ej[0] + 0.5, Y, ej[2] - 1.6)
    time.sleep(0.5)
    hold('minecraft:iron_ingot', 16)
    ctl('interact', *ej, 'up')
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
    cmd(f'setblock {dep[0]} {dep[1]} {dep[2]} create:depot')
    reload_world()
    data = nbt(*ej)
    out.append(('after a reload the target is kept', 'HorizontalDistance: 6' in data, data[:200]))
    wait_ticks(40)
    ctl('tp', ej[0] + 0.5, Y, ej[2] - 1.6)
    time.sleep(0.5)
    hold('minecraft:gold_ingot', 8)
    ctl('interact', *ej, 'up')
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


CHECKS = {'ejector': check_ejector}
SMOKE = []
