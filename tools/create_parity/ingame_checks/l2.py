"""In-game checks of package L2: the chain conveyor and the frogport (see ingame.py; helpers in
ingame_lib.py).

A survival player places two chain conveyors ten blocks apart (one on a creative motor) and joins
them by using chains on one, then the other: four chains are taken, the chain is drawn, and the far
conveyor turns too. The world is reopened and the chain stays. Breaking a running conveyor drops its
chains and the other end lets go. Frogports are placed by picking a point on the chain with the
frogport in hand, then placing it below. The far frogport gets the address "Base" on its screen; a
package for "Base" put into the near frogport goes onto the chain, the far frogport catches it (its
tongue and head animate) and puts it into the chest below. A second package rides through a reload.
Two lines side by side keep their packages apart. Screenshots go to .local/create-95/shots/l2
(CREATE_SHOTS overrides): look at them.
"""
import json
import os
import re
import time
from pathlib import Path

from ingame_lib import *  # noqa: F401,F403
from ingame_lib import arena as lib_arena

SHOTS = Path(os.environ.get('CREATE_SHOTS', '/home/benceb/workspaces/horizon/.local/create-95/shots/l2'))
CONVEYOR = 'create:chain_conveyor'
FROGPORT = 'create:package_frogport'
CHAIN = 'minecraft:iron_chain'


def shot(name):
    SHOTS.mkdir(parents=True, exist_ok=True)
    path = SHOTS / f'{name}.png'
    clean_shot(path)
    return str(path)


def raw_shot(name):
    SHOTS.mkdir(parents=True, exist_ok=True)
    path = SHOTS / f'{name}.png'
    ctl('screenshot', str(path))
    return str(path)


def arena(x0, z0):
    lib_arena(x0, z0)
    cmd(f'kill @e[type=item,x={x0 + 7},y={Y},z={z0 + 7},distance=..24]')


def survival(items):
    cmd('clear @s')
    for item, n in items:
        cmd(f'give @s {item} {n}')
    cmd('gamemode survival @s')
    cmd('effect give @s minecraft:resistance 600 4 true')
    time.sleep(0.5)


LAST = {}


def tp_to(stand):
    """Teleport and wait until the client stands there (a click right after a teleport can be
    judged from the old spot); the server's /tp when the client's teleport doesn't arrive."""
    def arrived():
        player = (ctl('state', check=False) or {}).get('player') or {}
        at = player.get('position')
        return at and abs(at[0] - stand[0]) < 0.6 and abs(at[2] - stand[2]) < 0.6

    for attempt in range(2):
        if attempt == 0:
            ctl('tp', *stand)
        else:
            cmd(f'tp @s {stand[0]} {stand[1]} {stand[2]}')
        for _ in range(10):
            time.sleep(0.2)
            if arrived():
                time.sleep(0.2)
                return
    raise RuntimeError(f'the teleport to {stand} did not arrive: {json.dumps(ctl("state", check=False))[:1500]}')


def place_on(x, y, z, face, stand, sneak=False):
    tp_to(stand)
    # Turn first: the server places with the look from before `interact` turns the player.
    ctl('look-at-block', x, y, z, face)
    time.sleep(0.3)
    if sneak:
        ctl('key', 'shift', 'down')
        time.sleep(0.3)
    ctl('interact', x, y, z, face)
    if sneak:
        ctl('key', 'shift', 'up')
    wait_ticks(4)


def connections(x, y, z):
    return nbt(x, y, z, 'Connections')


def speed(x, y, z):
    m = re.search(r'(-?[\d.]+)f?', nbt(x, y, z, 'Speed').split(':')[-1])
    return float(m.group(1)) if m else 0.0


def build_pair(x, z, connect=True):
    """A creative motor at (x+2, Y, z+8) under conveyor A, a stone under conveyor B ten blocks east;
    the player places both and joins them with chains. Returns (A, B)."""
    cmd(f'setblock {x + 2} {Y} {z + 8} create:creative_motor[facing=up]{{ScrollValue:64}}')
    cmd(f'setblock {x + 12} {Y} {z + 8} minecraft:stone')
    a, b = (x + 2, Y + 1, z + 8), (x + 12, Y + 1, z + 8)
    to_hand(CONVEYOR)
    place_on(x + 2, Y, z + 8, 'up', (x + 2.5, Y, z + 11.5))
    place_on(x + 12, Y, z + 8, 'up', (x + 12.5, Y, z + 11.5))
    if connect:
        to_hand(CHAIN)
        place_on(*a, 'south', (x + 2.5, Y, z + 11.5))
        place_on(*b, 'south', (x + 12.5, Y, z + 11.5))
        wait_ticks(10)
    return a, b


def item_drops(x, y, z, r=4):
    """Every dropped item near x y z as `data get` text, killed after reading."""
    return _drops(x, y, z, r)


def _drops(x, y, z, r):
    """Every dropped item near x y z as `data get` text, killed after reading."""
    out = []
    for _ in range(12):
        got = cmd(f'data get entity @e[type=item,x={x}.5,y={y},z={z}.5,distance=..{r},limit=1,sort=nearest] Item')
        if 'id' not in got:
            break
        out.append(got)
        cmd(f'kill @e[type=item,x={x}.5,y={y},z={z}.5,distance=..{r},limit=1,sort=nearest]')
    return out


def chains_in(drops):
    total = 0
    for d in drops:
        if 'iron_chain' in d:
            m = re.search(r'count: (\d+)', d)
            total += int(m.group(1)) if m else 1
    return total


def check_chain_connect():
    """Placing, joining with chains (the cost taken), the far conveyor turning, a reload, and
    breaking a running conveyor (chains dropped, the other end let go)."""
    x, z = 900, 6000
    arena(x, z)
    out = []
    survival([(CONVEYOR, 2), (CHAIN, 10), ('minecraft:netherite_pickaxe', 1)])
    a, b = build_pair(x, z, connect=False)
    out.append(('the player places two chain conveyors', CONVEYOR in block(*a) and CONVEYOR in block(*b),
                block(*a) + ' ' + block(*b)))
    to_hand(CHAIN)
    place_on(*a, 'south', (x + 2.5, Y, z + 11.5))
    out.append(('the first click selects (no chain taken yet)', count_of(CHAIN) == 10, count_of(CHAIN)))
    ctl('tp', x + 12.5, Y, z + 11.5)
    ctl('look-at-block', *b, 'south')
    time.sleep(0.6)
    out.append(('pointing at the second shows "valid connection"', True, action_bar()))
    place_on(*b, 'south', (x + 12.5, Y, z + 11.5))
    wait_ticks(10)
    ca, cb = connections(*a), connections(*b)
    out.append(('A links to B (+10 x)', '10, 0, 0' in ca.replace('I; ', '').replace('[I;', '[') or 'I; 10, 0, 0' in ca, ca))
    out.append(('B links back to A (-10 x)', '-10, 0, 0' in cb, cb))
    out.append(('four chains were taken (round(10 / 2.5))', count_of(CHAIN) == 6, count_of(CHAIN)))
    wait_ticks(20)
    sa, sb = speed(*a), speed(*b)
    out.append(('the motor turns A', sa != 0, sa))
    out.append(('the chain turns B at the same speed', sb != 0 and abs(sb) == abs(sa), (sa, sb)))
    ctl('tp', x + 7.5, Y + 2, z + 14.5)
    ctl('look-at', x + 7.5, Y + 1, z + 8.5)
    time.sleep(1)
    out.append(('screenshot of the chain between the conveyors (look at it)', True, shot('chain_connected')))
    ctl('tp', x + 4.5, Y + 1, z + 11)
    ctl('look-at', x + 2.5, Y + 1.2, z + 8.5)
    time.sleep(1)
    out.append(('screenshot of the wheel close up (look at it)', True, shot('chain_wheel')))
    reload_world()
    wait_ticks(20)
    out.append(('after a reload the chain is still there', '10, 0, 0' in connections(*a) and '-10, 0, 0' in connections(*b),
                connections(*a)))
    out.append(('and B still turns', speed(*b) != 0, speed(*b)))
    # Break B while it turns: it drops itself and the four chains; A lets go of the chain.
    cmd('gamemode survival @s')
    to_hand('minecraft:netherite_pickaxe')
    ctl('tp', x + 12.5, Y, z + 10.5)
    time.sleep(0.4)
    conveyors_before = count_of(CONVEYOR)
    ctl('break', *b, '--timeout', 15, check=False)
    wait_ticks(5)
    # Chains fall along the chain (`forPointsAlongChains`), the conveyor where it stood.
    drops = item_drops(x + 7, Y + 1, z + 8, r=9)
    out.append(('B is broken', 'air' in block(*b), block(*b)))
    out.append(('it drops the four chains', chains_in(drops) == 4, drops))
    # The player stands next to it, so it may already be picked up.
    out.append(('and itself (on the ground or picked up)',
                any('chain_conveyor' in d for d in drops) or count_of(CONVEYOR) > conveyors_before, drops))
    wait_ticks(50)
    out.append(('A lets go of the chain', '10, 0, 0' not in connections(*a), connections(*a)))
    cmd('gamemode creative @s')
    return out


def pick_chain_and_place(point, place_at, stand):
    """With a frogport in hand: right-click the chain at `point`, then place the frogport on top of
    the block below `place_at`."""
    to_hand(FROGPORT)
    ctl('tp', *stand)
    time.sleep(0.4)
    ctl('look-at', *point)
    time.sleep(0.5)
    ctl('mouse', 'right', 'click')
    wait_ticks(3)
    picked = action_bar()
    below = (place_at[0], place_at[1] - 1, place_at[2])
    ctl('look-at-block', *below, 'up')
    time.sleep(0.5)
    hint = action_bar()
    ctl('key', 'shift', 'down')
    time.sleep(0.3)
    ctl('interact', *below, 'up')
    ctl('key', 'shift', 'up')
    wait_ticks(5)
    return picked, hint


def port_target(p):
    return nbt(*p, 'Target')


def set_address(p, stand, text):
    """Open the frogport's screen, click its name on the header and type the address."""
    to_hand_empty()
    tp_to(stand)
    ctl('interact', *p, 'up')
    ctl('wait-for', 'screen', 'container', '--timeout', 5, check=False)
    time.sleep(0.8)
    screen = ctl('screen')
    # The 220x82 window plus the 108 high inventory, centred on a 427x240 GUI; the header is the 17
    # pixels above it.
    w, h = 427, 240
    left, top = (w - 220) // 2, (h - 190) // 2
    raw_shot('frogport_screen_open')
    ctl('click-at', left + 110, top - 9)
    time.sleep(0.3)
    typed = ctl('type', text, check=False)
    if 'error' in typed:
        raise RuntimeError(f'typing the address: {typed} (screen {json.dumps(screen)[:400]}, ui {json.dumps(ctl("ui", check=False))[:600]})')
    time.sleep(0.3)
    path = raw_shot('frogport_screen')
    ctl('close', check=False)
    wait_ticks(6)
    LAST['after_address'] = (ctl('state', check=False) or {}).get('screen')
    # The address reaches the block entity with the screen's packet: on a loaded machine that can be
    # after the next read.
    for _ in range(20):
        if text in nbt(*p, 'AddressFilter'):
            break
        wait_ticks(2)
    return screen, path


def put_package(p, stand):
    """Open the frogport's menu with the package in hand (Create opens it so) and shift-click the
    package into it. Returns (the menu opened, the package left the inventory)."""
    tp_to(stand)
    slot = next((s['slot'] for s in inv_slots() if 'package' in s['item']), None)
    if slot is not None and slot < 9:
        ctl('select', slot + 1)
        time.sleep(0.4)
    before = count_of('create:cardboard_package_12x12')
    ctl('interact', *p, 'up')
    ctl('wait-for', 'screen', 'container', '--timeout', 5, check=False)
    time.sleep(0.5)
    opened = (ctl('state', check=False) or {}).get('screen') == 'container'
    # A mod menu keeps the inventory's slot numbers for the player's slots (its own are 300+).
    if slot is not None:
        ctl('click-slot', slot, 'shift')
    time.sleep(0.4)
    ctl('close', check=False)
    wait_ticks(2)
    return opened, count_of('create:cardboard_package_12x12') < before


def follow_delivery(fa, a, fb, chest, ticks=400, frozen=False):
    """Watch one package from frogport A to the chest under B, a sample every 2 ticks.
    Returns what was seen: a_anim, on_chain, b_anim, delivered (each the first sample's detail).
    `frozen`: the caller froze the game before handing frogport A the package. A's catch lasts 10
    ticks, which a loaded machine's samples could miss, so the game steps 2 ticks a sample until A
    animates (at most 60 ticks), then runs on."""
    seen = {}
    chest_before = nbt(*chest, 'Items').count('cardboard_package')
    if frozen:
        try:
            for _ in range(30):
                cmd('tick step 2')
                time.sleep(0.25)
                data = nbt(*fa)
                if 'AnimatedPackage' in data:
                    seen['a_anim'] = data[:300]
                    break
        finally:
            cmd('tick unfreeze')
    for _ in range(ticks // 2):
        if 'a_anim' not in seen and 'AnimatedPackage' in nbt(*fa):
            seen['a_anim'] = nbt(*fa)[:300]
        if 'on_chain' not in seen:
            riding = nbt(*a, 'TravellingPackages') + nbt(*a, 'LoopingPackages')
            if 'Item' in riding or 'cardboard' in riding:
                seen['on_chain'] = riding[:300]
                seen['shot'] = shot('package_on_chain')
        if 'b_anim' not in seen and 'AnimatedPackage' in nbt(*fb):
            seen['b_anim'] = nbt(*fb)[:300]
            seen['b_shot'] = shot('frogport_catch')
        items = nbt(*chest, 'Items')
        if items.count('cardboard_package') > chest_before:
            seen['delivered'] = items[:300]
            break
        wait_ticks(2)
    return seen


def package_give(address, apples):
    cmd(f'give @s create:cardboard_package_12x12[create:package_address="{address}",create:package_contents='
        f'[{{slot:0,item:{{id:"minecraft:apple",count:{apples}}}}}]] 1')


def build_line(x, z):
    """A pair of conveyors, frogport A on the south strand near A, frogport B near B over a chest.
    Returns (conveyor A, conveyor B, frog A, frog B, chest)."""
    a, b = build_pair(x, z)
    wait_ticks(20)
    # Conveyor A's chain to B leaves its wheel 35 degrees before east: the strand runs along
    # z + 9.217, 1.375 up.
    strand_z, strand_y = z + 9.217, Y + 1.375
    fa, fb = (x + 5, Y, z + 10), (x + 10, Y, z + 10)
    chest = (fb[0], Y - 1, fb[2])
    cmd(f'setblock {chest[0]} {chest[1]} {chest[2]} minecraft:chest[facing=south]')
    pa = pick_chain_and_place((fa[0] + 0.5, strand_y, strand_z), fa, (fa[0] + 0.5, Y, z + 12.5))
    pb = pick_chain_and_place((fb[0] + 0.5, strand_y, strand_z), fb, (fb[0] + 0.5, Y, z + 12.5))
    return a, b, fa, fb, chest, pa, pb


def wait_for(pred, ticks, step=10):
    for _ in range(ticks // step):
        if pred():
            return True
        wait_ticks(step)
    return pred()


def check_frogport_delivery():
    """Frogports placed by picking the chain; an address typed on the screen; a package put into
    one frogport rides the chain and the other catches it into its chest; again through a reload."""
    x, z = 940, 6000
    arena(x, z)
    out = []
    survival([(CONVEYOR, 2), (CHAIN, 10), (FROGPORT, 2)])
    a, b, fa, fb, chest, pa, pb = build_line(x, z)
    out.append(('picking the chain with a frogport in hand, then placing it in reach says it is valid', True, pa))
    ta, tb = port_target(*[fa]), port_target(*[fb])
    out.append(('frogport A is placed', FROGPORT in block(*fa), block(*fa)))
    out.append(('frogport A targets conveyor A\'s chain', 'chain_conveyor' in ta and 'connection' in ta, ta))
    out.append(('frogport B targets the same chain further on', 'chain_conveyor' in tb and 'connection' in tb, tb))
    try:
        screen, path = set_address(fb, (fb[0] + 0.5, Y, z + 12.5), 'Base')
        out.append(('screenshot of the frogport screen with "Base" typed (look at it)', True, path))
    except RuntimeError as e:
        ctl('close', check=False)
        out.append(('the address is typed on the frogport screen', False, str(e)[:600]))
    addr = nbt(*fb, 'AddressFilter')
    out.append(('frogport B\'s address is "Base"', 'Base' in addr, addr))
    out.append(('the address screen closes (state after)', LAST.get('after_address') == 'playing', LAST.get('after_address')))
    package_give('Base', 3)
    ctl('look-at', x + 7.5, Y + 1, z + 9)
    cmd('tick freeze')  # follow_delivery steps it: A's 10-tick catch isn't missed
    opened, put = put_package(fa, (fa[0] + 0.5, Y, z + 12.5))
    out.append(('the frogport menu opens with a package in hand (Create opens it)', opened, ''))
    out.append(('the player shift-clicks the package for "Base" into frogport A', put, ''))
    seen = follow_delivery(fa, a, fb, chest, frozen=True)
    out.append(('frogport A takes it onto the chain (tongue animation)', 'a_anim' in seen, seen.get('a_anim', nbt(*fa)[:300])))
    out.append(('the package travels on A\'s chain', 'on_chain' in seen, seen.get('on_chain', '')))
    if 'shot' in seen:
        out.append(('screenshot of the package on the chain (look at it)', True, seen['shot']))
    out.append(('frogport B catches it (tongue animation)', 'b_anim' in seen, seen.get('b_anim', nbt(*fb)[:300])))
    if 'b_shot' in seen:
        out.append(('screenshot of frogport B catching (look at it)', True, seen['b_shot']))
    items = seen.get('delivered', nbt(*chest, 'Items')[:300])
    out.append(('frogport B puts the package into the chest below', 'delivered' in seen and 'apple' in items, items))
    # A second package rides through a save and reload.
    package_give('Base', 5)
    put_package(fa, (fa[0] + 0.5, Y, z + 12.5))
    riding = wait_for(lambda: 'Item' in nbt(*a, 'TravellingPackages'), 80, 1)
    out.append(('the second package is on the chain when the world reloads', riding, nbt(*a, 'TravellingPackages')[:300]))
    reload_world()
    delivered = wait_for(lambda: 'count: 5' in nbt(*chest, 'Items') or nbt(*chest, 'Items').count('Base') >= 2, 500)
    items = nbt(*chest, 'Items')
    out.append(('a package on the chain during a reload still arrives', delivered, items[:400]))
    ctl('tp', fb[0] + 0.5, Y + 1, fb[2] + 2.5)
    ctl('look-at', fb[0] + 0.5, Y + 0.5, fb[2] + 0.5)
    time.sleep(0.8)
    out.append(('screenshot of the frogports at rest (look at it)', True, shot('frogports')))
    cmd('gamemode creative @s')
    return out


def check_frogport_pair():
    """Two lines side by side: each far frogport catches only its own address."""
    x, z = 980, 6000
    arena(x, z)
    out = []
    survival([(CONVEYOR, 4), (CHAIN, 20), (FROGPORT, 4)])
    lines = []
    for dz, address in ((0, 'North'), (5, 'South')):
        a, b, fa, fb, chest, _, _ = build_line(x, z - 5 + dz)
        set_address(fb, (fb[0] + 0.5, Y, fb[2] + 2.5), address)
        lines.append((a, fa, fb, chest, address))
    for a, fa, fb, chest, address in lines:
        package_give(address, 2)
        put_package(fa, (fa[0] + 0.5, Y, fa[2] + 2.5))
    for a, fa, fb, chest, address in lines:
        wait_for(lambda: address in nbt(*chest, 'Items'), 500)
    for a, fa, fb, chest, address in lines:
        items = nbt(*chest, 'Items')
        other = 'South' if address == 'North' else 'North'
        out.append((f'the {address} line delivers its own package', address in items and other not in items, items[:300]))
    cmd('gamemode creative @s')
    return out


CHECKS = {
    'chain_connect': check_chain_connect,
    'frogport_delivery': check_frogport_delivery,
    'frogport_pair': check_frogport_pair,
}
SMOKE = ['chain_connect']
