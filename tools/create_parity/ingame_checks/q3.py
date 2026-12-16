"""In-game checks of package Q3 (see ingame.py; helpers in ingame_lib.py): the track line (belt, deployers,
press making track from stone slabs a survival player drops), a chute taking items off a belt below, an
ejector shooting into a belt funnel, crafting in the stock ticker's request screen, the shop's price count,
riding chain conveyors and the funnel flap. Areas at x 0-2000, z 22000."""
import re

from ingame_lib import *  # noqa: F401,F403

SHOTS = Path('/home/benceb/workspaces/horizon/.local/create-95/shots/q3')
Z0 = 22000


def shot(name):
    SHOTS.mkdir(parents=True, exist_ok=True)
    path = SHOTS / f'{name}.png'
    clean_shot(path)
    return str(path)


def speed_of(x, y, z):
    m = re.search(r'Speed: (-?[\d.]+)', nbt(x, y, z))
    return float(m.group(1)) if m else 0.0


def chest_count(x, y, z, item):
    """How many `item` the container at x y z holds."""
    text = nbt(x, y, z, 'Items')
    total = 0
    for entry in re.findall(r'\{[^{}]*\}', text):
        if f'"{item}"' in entry:
            c = re.search(r'count: (\d+)', entry)
            total += int(c.group(1)) if c else 1
    return total


def lay_belt(x0, z, length):
    """A belt along x from (x0, Y, z) to (x0 + length - 1, Y, z), laid by the player with the connector
    between two shafts (first click at x0: the belt faces east). Returns True when every part is belt."""
    cmd(f'setblock {x0} {Y} {z} create:shaft[axis=z]')
    cmd(f'setblock {x0 + length - 1} {Y} {z} create:shaft[axis=z]')
    hold('create:belt_connector', 4)
    for x in (x0, x0 + length - 1):
        cmd(f'tp @s {x + 0.5} {Y} {z + 2.5}')
        time.sleep(0.4)
        ctl('look-at-block', x, Y, z, 'south')
        time.sleep(0.3)
        ctl('mouse', 'right', 'click')
        wait_ticks(4)
    wait_ticks(4)
    return all('belt' in block(x0 + i, Y, z) for i in range(length))


def check_track_line():
    """The survival track line (REPORT-2 item 6): a 9-long belt running east, two deployers holding iron
    nuggets and a press over it, chests behind funnels at both ends. A survival player drops 3 stacks of 20
    stone slabs on its west end; at least 55 tracks come out in the east chest (Create's sequenced assembly
    `track`: deploy a nugget, deploy a nugget, press)."""
    out = []
    x, z = 0, Z0
    arena(x, z)
    bx, bz = x + 3, z + 6
    ok = lay_belt(bx, bz, 9)
    out.append(('the belt laid with the connector', ok, [block(bx + i, Y, bz).split('[')[0] for i in (0, 4, 8)]))
    # The motor on the west pulley's shaft, from the north. Belt items run west at positive speed on a belt
    # facing east (`getMovementFacing`), so pick the motor's sign that makes the belt run east.
    cmd(f'setblock {bx} {Y} {bz - 1} create:creative_motor[facing=south]{{ScrollValue:32}}')
    wait_ticks(10)
    sp = speed_of(bx, Y, bz)
    if sp > 0:
        cmd(f'setblock {bx} {Y} {bz - 1} minecraft:air')
        cmd(f'setblock {bx} {Y} {bz - 1} create:creative_motor[facing=south]{{ScrollValue:-32}}')
        wait_ticks(10)
        sp = speed_of(bx, Y, bz)
    facing = re.search(r'facing=(\w+)', block(bx, Y, bz))
    out.append(('the belt runs east (facing east, negative speed)',
                sp < 0 and facing and facing.group(1) == 'east', f'speed {sp} {block(bx, Y, bz)}'))
    # Chests behind funnels at both ends.
    cmd(f'setblock {bx + 10} {Y} {bz} minecraft:chest')
    cmd(f'setblock {bx + 9} {Y} {bz} create:andesite_funnel[facing=west]')
    cmd(f'setblock {bx - 2} {Y} {bz} minecraft:chest')
    cmd(f'setblock {bx - 1} {Y} {bz} create:andesite_funnel[facing=east]')
    # Deployers and a press over the belt, driven from a motor at the west end of their shaft line.
    cmd(f'setblock {bx + 1} {Y + 2} {bz} create:creative_motor[facing=east]{{ScrollValue:64}}')
    cmd(f'setblock {bx + 2} {Y + 2} {bz} create:shaft[axis=x]')
    cmd(f'setblock {bx + 3} {Y + 2} {bz} create:deployer[facing=down,axis_along_first=true]{{Mode:"USE"}}')
    cmd(f'setblock {bx + 4} {Y + 2} {bz} create:deployer[facing=down,axis_along_first=true]{{Mode:"USE"}}')
    cmd(f'setblock {bx + 5} {Y + 2} {bz} create:shaft[axis=x]')
    cmd(f'setblock {bx + 6} {Y + 2} {bz} create:mechanical_press[facing=east]')
    wait_ticks(10)
    for dx in (3, 4):
        cmd(f'data merge block {bx + dx} {Y + 2} {bz} {{HeldItem:{{id:"minecraft:iron_nugget",count:64}}}}')
    out.append(('deployers and press turn', all(abs(speed_of(bx + dx, Y + 2, bz)) > 0 for dx in (3, 4, 6)),
                [speed_of(bx + dx, Y + 2, bz) for dx in (3, 4, 6)]))
    # The survival player drops 3 x 20 slabs from 2 blocks above the west end.
    cmd('clear @s')
    cmd('give @s minecraft:stone_slab 60')
    cmd('gamemode survival')
    for i in range(3):
        cmd(f'tp @s {bx + 0.5} {Y + 2} {bz + 0.5}')
        stand_block = f'setblock {bx} {Y + 1} {bz} minecraft:barrier'
        cmd(stand_block)
        time.sleep(0.4)
        to_hand('minecraft:stone_slab', 20)
        ctl('look', 0, 90)
        time.sleep(0.3)
        ctl('drop', 'all')
        wait_ticks(5)
        cmd(f'setblock {bx} {Y + 1} {bz} minecraft:air')
        cmd(f'tp @s {bx + 4.5} {Y} {bz + 3.5}')
        wait_ticks(30)
        if i == 0:
            on = ''
            for _ in range(8):
                on = cmd(f'data get block {bx} {Y} {bz} Items')
                if 'stone_slab' in on:
                    break
                wait_ticks(5)
            out.append(('the stack dropped on the west end is on the belt, not an item entity',
                        'stone_slab' in on, on[:240]))
        wait_ticks(170)
    # Wait until the slabs are used up: the belt empty, or no new track for 400 ticks (at most 4000 ticks).
    last, still, waited = -1, 0, 0
    while waited < 4000 and still < 4:
        wait_ticks(100)
        waited += 100
        n = chest_count(bx + 10, Y, bz, 'create:track')
        if n >= 60 or 'Items: [{' not in nbt(bx, Y, bz, 'Items') and n == last:
            break
        still = still + 1 if n == last else 0
        last = n
    tracks = chest_count(bx + 10, Y, bz, 'create:track')
    west = nbt(bx - 2, Y, bz, 'Items')
    belt = nbt(bx, Y, bz, 'Items')
    out.append(('60 stone slabs dropped by a survival player make at least 55 tracks', tracks >= 55,
                f'tracks {tracks}; east chest {nbt(bx + 10, Y, bz, "Items")[:200]}; west chest {west[:120]}; '
                f'belt {belt[:900]}; waited {waited} ticks after the drops; deployers {[nbt(bx + dx, Y + 2, bz, "HeldItem")[-60:] for dx in (3, 4)]}'))
    cmd('gamemode creative')
    cmd(f'tp @s {bx + 4.5} {Y + 3} {bz + 5.5}')
    time.sleep(0.5)
    ctl('look-at', bx + 4.5, Y + 1, bz + 0.5)
    time.sleep(0.5)
    out.append(('(shot) the track line', True, shot('track_line')))
    return out


def check_chute_belt():
    """A chute over a moving belt, a fan on top of the column pulling up (`extractFromBelt`): stacks a
    player drops on the belt are taken off it at the chute, rise to the top chute, and an extracting
    funnel on its side drops them into a hopper and a chest. Nothing is lost: what the chute misses runs
    into the chest at the belt's end."""
    out = []
    x, z = 40, Z0
    arena(x, z)
    bx, bz = x + 2, z + 6
    ok = lay_belt(bx, bz, 7)
    out.append(('the belt laid with the connector', ok, block(bx, Y, bz)))
    cmd(f'setblock {bx} {Y} {bz - 1} create:creative_motor[facing=south]{{ScrollValue:32}}')
    wait_ticks(10)
    if speed_of(bx, Y, bz) > 0:  # run east (towards the chute and the end chest)
        cmd(f'setblock {bx} {Y} {bz - 1} minecraft:air')
        cmd(f'setblock {bx} {Y} {bz - 1} create:creative_motor[facing=south]{{ScrollValue:-32}}')
        wait_ticks(10)
    cmd(f'setblock {bx + 8} {Y} {bz} minecraft:chest')
    cmd(f'setblock {bx + 7} {Y} {bz} create:andesite_funnel[facing=west]')
    cx = bx + 4
    cmd(f'setblock {cx} {Y + 1} {bz} create:chute')
    cmd(f'setblock {cx} {Y + 2} {bz} create:chute')
    cmd(f'setblock {cx} {Y + 3} {bz} create:encased_fan[facing=down]')
    cmd(f'setblock {cx} {Y + 4} {bz} create:creative_motor[facing=down]{{ScrollValue:64}}')
    wait_ticks(20)
    m = re.search(r'Pull: (-?[\d.]+)', nbt(cx, Y + 1, bz))
    if not m or float(m.group(1)) <= 0:
        cmd(f'setblock {cx} {Y + 4} {bz} minecraft:air')
        cmd(f'setblock {cx} {Y + 4} {bz} create:creative_motor[facing=down]{{ScrollValue:-64}}')
        wait_ticks(30)
    low = nbt(cx, Y + 1, bz)
    out.append(('the fan on top pulls the column up (Pull > 0 in the chute over the belt)',
                bool(re.search(r'Pull: [1-9]', low)), low[:200]))
    # The extracting funnel on the top chute's east side, a hopper under its mouth into a chest.
    cmd(f'setblock {cx + 1} {Y + 2} {bz} create:andesite_funnel[facing=east,extracting=true]')
    cmd(f'setblock {cx + 1} {Y + 1} {bz} minecraft:hopper[facing=east]')
    cmd(f'setblock {cx + 2} {Y + 1} {bz} minecraft:chest')
    # A survival player drops 3 stacks of 6 iron ingots on the belt's west end, a while apart.
    cmd('clear @s')
    cmd('give @s minecraft:iron_ingot 18')
    cmd('gamemode survival')
    for i in range(3):
        cmd(f'setblock {bx} {Y + 1} {bz} minecraft:barrier')
        cmd(f'tp @s {bx + 0.5} {Y + 2} {bz + 0.5}')
        time.sleep(0.4)
        to_hand('minecraft:iron_ingot', 6)
        ctl('look', 0, 90)
        time.sleep(0.3)
        ctl('drop', 'all')
        wait_ticks(5)
        cmd(f'setblock {bx} {Y + 1} {bz} minecraft:air')
        cmd(f'tp @s {bx + 3.5} {Y} {bz + 3.5}')
        if i == 0:
            cmd(f'tp @s {cx + 2.5} {Y + 1} {bz + 4.5}')
            time.sleep(0.4)
            ctl('look-at', cx + 0.5, Y + 1.5, bz + 0.5)
            wait_ticks(30)
            out.append(('(shot) the chute over the belt', True, shot('chute_belt')))
        wait_ticks(60)
    wait_ticks(200)
    cmd('gamemode creative')
    up = chest_count(cx + 2, Y + 1, bz, 'minecraft:iron_ingot')
    end = chest_count(bx + 8, Y, bz, 'minecraft:iron_ingot')
    inside = sum(chest_count(cx, Y + dy, bz, 'minecraft:iron_ingot') for dy in (1, 2))
    out.append(('the chute takes stacks off the moving belt into the chest beside its top',
                up >= 6, f'chest by the chute {up}; end chest {end}; in the chutes {inside}; hopper '
                f'{nbt(cx + 1, Y + 1, bz, "Items")[:100]}'))
    out.append(('nothing is lost (18 ingots in the chests, chutes and hopper)',
                up + end + inside + chest_count(cx + 1, Y + 1, bz, 'minecraft:iron_ingot') == 18,
                f'{up} + {end} + {inside}'))
    return out


def check_ejector_funnel():
    """A weighted ejector aimed at a funnel on top of a chest throws what a hopper gives it straight into
    the funnel (`getTargetOpenInv`: the funnel's direct input); a second ejector with a belt funnel on top
    facing back hands its items to that funnel's chest instead of throwing (`tryExportingToBeltFunnel`)."""
    out = []
    x, z = 80, Z0
    arena(x, z)
    ej = (x + 4, Y, z + 2)
    cmd(f'setblock {ej[0]} {Y} {ej[2] + 4} minecraft:chest')
    cmd(f'setblock {ej[0]} {Y + 1} {ej[2] + 4} create:andesite_funnel[facing=up]')
    cmd(f'setblock {ej[0]} {Y} {ej[2]} create:weighted_ejector[facing=south]{{HorizontalDistance:4,VerticalDistance:1}}')
    cmd(f'setblock {ej[0] + 1} {Y} {ej[2]} create:creative_motor[facing=west]{{ScrollValue:64}}')
    wait_ticks(60)
    out.append(('driven, it winds down to charged', 'State: "CHARGED"' in nbt(*ej), nbt(*ej)[:200]))
    cmd(f'setblock {ej[0]} {Y + 1} {ej[2]} minecraft:hopper[facing=down]{{Items:[{{Slot:0b,id:"minecraft:cobblestone",count:4}}]}}')
    ctl('tp', ej[0] + 3.5, Y, ej[2] + 2.5)
    ctl('look-at', ej[0] + 0.5, Y + 1.5, ej[2] + 2.5)
    wait_ticks(12)
    out.append(('(shot) items flying to the funnel', True, shot('ejector_to_funnel')))
    wait_ticks(150)
    got = chest_count(ej[0], Y, ej[2] + 4, 'minecraft:cobblestone')
    loose = cmd(f'execute if entity @e[type=item,x={ej[0]},y={Y},z={ej[2] + 4},distance=..3]')
    out.append(('the ejector throws into the funnel on the chest (4 cobblestone, none on the ground)',
                got == 4 and 'passed' not in loose.lower(), f'chest {got}; loose items: {loose}'))
    # A belt funnel on top of a second ejector facing back (north, `getFacing().getOpposite()`): on a
    # chest south of the ejector's top, placed by a sneaking player from the north.
    e2 = (x + 10, Y, z + 4)
    cmd(f'setblock {e2[0]} {Y} {e2[2]} create:weighted_ejector[facing=south]{{HorizontalDistance:4,VerticalDistance:0}}')
    cmd(f'setblock {e2[0]} {Y} {e2[2] + 4} create:depot')
    cmd(f'setblock {e2[0]} {Y + 1} {e2[2] + 1} minecraft:chest')
    cmd(f'setblock {e2[0]} {Y} {e2[2] + 1} minecraft:stone')
    ctl('close', check=False)
    hold('create:andesite_funnel', 4)
    cmd(f'tp @s {e2[0] + 0.5} {Y + 1} {e2[2] - 1.5}')
    time.sleep(0.4)
    ctl('key', 'shift', 'down')  # a player sneaks to place against a chest
    time.sleep(0.3)
    ctl('look-at-block', e2[0], Y + 1, e2[2] + 1, 'north')
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    time.sleep(0.2)
    ctl('key', 'shift', 'up')
    wait_ticks(5)
    funnel = block(e2[0], Y + 1, e2[2])
    out.append(('a funnel placed against the chest over the ejector becomes a pulling belt funnel facing back',
                'belt_funnel' in funnel and 'facing=north' in funnel and 'pulling' in funnel, funnel))
    cmd(f'setblock {e2[0] + 1} {Y} {e2[2]} create:creative_motor[facing=west]{{ScrollValue:64}}')
    wait_ticks(60)
    # A hopper beside it (the funnel covers its top) hands it the stack.
    cmd(f'setblock {e2[0] - 1} {Y} {e2[2]} minecraft:hopper[facing=east]{{Items:[{{Slot:0b,id:"minecraft:gold_ingot",count:8}}]}}')
    ctl('tp', e2[0] + 2.5, Y + 1, e2[2] - 2.5)  # from the north-east: the funnel's face
    ctl('look-at', e2[0] + 0.5, Y + 1.3, e2[2] + 0.5)
    wait_ticks(30)
    out.append(('(shot) the ejector with a belt funnel on top', True, shot('ejector_belt_funnel')))
    wait_ticks(160)
    chest = chest_count(e2[0], Y + 1, e2[2] + 1, 'minecraft:gold_ingot')
    depot = nbt(e2[0], Y, e2[2] + 4)
    out.append(('with the belt funnel on top it hands the stack to the funnel\'s chest, not the depot',
                chest == 8 and 'gold_ingot' not in depot, f'chest {chest}; depot {depot[:120]}; ejector {nbt(*e2)[:160]}'))
    return out


def check_shop_overlay():
    """A shop (3 gold for 2 emeralds) beside a stock ticker on a network holding 5 gold: looking at the
    cloth shows Create's trade overlay over the hotbar (the price, an arrow, the order; lit while in
    stock); looking at the price tag shows its count (2) in the box (`getCountLabelForValueBox`)."""
    from ingame_checks import l4
    out = []
    x, z = 120, Z0
    l4.arena(x, z)
    first, pa, link_a, pb, fa = l4.setup_network(x, z)
    out.extend(first)
    t = (x + 6, Y, z + 10)
    l4.place_ticker(link_a, t, out)
    cmd('gamemode creative')
    c = (t[0] + 3, Y, t[2])
    req = ('{encoded_request:{ordered_stacks:{entries:[{item_stack:{id:"minecraft:gold_ingot",count:1},count:3}]},'
           'ordered_crafts:[]},encoded_target_address:"Shop",target_offset:[I;-3,0,0],'
           'target_dim:"minecraft:overworld",is_valid:1b}')
    cmd(f'setblock {c[0]} {Y} {c[2]} create:white_table_cloth{{RequestData:{req},Facing:0,'
        f'Filter:{{id:"minecraft:emerald",count:1}},FilterAmount:2}}')
    wait_ticks(10)
    out.append(('the cloth is a shop with a price', 'RequestData' in nbt(*c) and 'emerald' in nbt(*c), nbt(*c)[:300]))
    cmd('clear @s')
    to_hand_empty()
    # The back half of the cloth (away from the price tag), from the south.
    ctl('tp', c[0] + 0.5, Y, c[2] + 2.0)
    time.sleep(0.4)
    ctl('look-at', c[0] + 0.5, Y + 0.06, c[2] + 0.3)
    wait_ticks(220)  # the ticker's stock reaches the client, and the chat fades
    SHOTS.mkdir(parents=True, exist_ok=True)
    path = SHOTS / 'shop_overlay.png'
    ctl('screenshot', str(path))
    out.append(('(shot) the trade overlay over the hotbar: 2 emeralds -> 3 gold, lit (look at it)', True, str(path)))
    # The price tag: its count in the box.
    ctl('look-at', c[0] + 0.5, Y + 0.75 / 16, c[2] + 15.25 / 16)
    wait_ticks(10)
    path = SHOTS / 'shop_price_count.png'
    ctl('screenshot', str(path))
    out.append(('(shot) the price tag looked at shows its count 2 (look at it)', True, str(path)))
    return out


CHECKS = {
    'track_line': check_track_line,
    'chute_belt': check_chute_belt,
    'ejector_funnel': check_ejector_funnel,
    'shop_overlay': check_shop_overlay,
}
SMOKE = []
