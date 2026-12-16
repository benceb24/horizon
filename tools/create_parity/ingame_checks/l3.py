"""In-game checks of package L3: the logistics network, stock links and the redstone requester (see
ingame.py; helpers in ingame_lib.py).

A survival player hangs a stock link on a packager that sits on a chest (a new network), tunes a second
stock link by clicking the first and hangs it on a second packager (the same network), tunes a redstone
requester the same way and places it. In the requester's screen they pick items from their inventory,
scroll the amounts, type an address and close it. A lever pulse then makes the packagers send exactly
that order; an order bigger than the stock fails and sends nothing. The world is reloaded mid-way (the
network and the requester's order survive), a link is broken (its packager leaves the network), two
requesters work side by side, and a network of 24 links answers an order. Everything happens at
x 1200..1400, z 7200 (away from other checks). Screenshots go to .local/create-95/shots/l3
(CREATE_SHOTS overrides): look at them.
"""
import os
import re
import time
from pathlib import Path

from ingame_lib import *  # noqa: F401,F403
from ingame_lib import arena as lib_arena
from ingame_checks.l1 import hotbar_pixel

SHOTS = Path(os.environ.get('CREATE_SHOTS', '/home/benceb/workspaces/horizon/.local/create-95/shots/l3'))
PACKAGER = 'create:packager'
LINK = 'create:stock_link'
REQUESTER = 'create:redstone_requester'
ITEMS = '[{Slot:0b,id:"minecraft:iron_ingot",count:20},{Slot:1b,id:"minecraft:gold_ingot",count:5},' \
        '{Slot:2b,id:"minecraft:diamond",count:3}]'
COBBLE = '[{Slot:0b,id:"minecraft:cobblestone",count:10}]'
Z = 7200

# The requester screen at GUI scale 3 (427 x 240): Create's 232 x 228 window, centred.
LEFT, TOP = 97, 6


def ghost_slot(i):
    return LEFT + 27 + 20 * i + 8, TOP + 28 + 8


def inv_slot(i):
    """GUI pixel of the player's i-th stack (packed, hotbar first) in the screen."""
    x0, y0 = LEFT - 3, TOP + 124
    if i < 9:
        return x0 + 8 + i * 18 + 8, y0 + 18 + 58 + 8
    i -= 9
    return x0 + 8 + (i % 9) * 18 + 8, y0 + 18 + (i // 9) * 18 + 8


ADDRESS_BOX = (LEFT + 55 + 30, TOP + 68 + 5)
CONFIRM = (LEFT + 232 - 30 + 9, TOP + 120 - 25 + 9)
PARTIAL = (LEFT + 12 + 9, TOP + 120 - 25 + 9)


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


def prop(x, y, z, key):
    m = re.search(rf'{key}=(\w+)', block(x, y, z))
    return m.group(1) if m else ''


def arena(x0, z0):
    lib_arena(x0, z0)
    cmd(f'kill @e[type=item,x={x0 + 7},y={Y},z={z0 + 7},distance=..20]')


def chest(x, y, z, items=''):
    cmd(f'setblock {x} {y} {z} minecraft:chest[facing=south]' + (f'{{Items:{items}}}' if items else ''))


def chest_items(x, y, z):
    return nbt(x, y, z, 'Items')


def ordered(text, item):
    """The count of `item` in an order (`{count: N, item_stack: {count: 1, id: ...}}` entries)."""
    return sum(int(m.group(1)) for m in re.finditer(
        r'\{count: (\d+), item_stack: \{count: \d+, id: "minecraft:' + item + '"', text))


def clear_packager(x, y, z):
    """Takes the held and queued packages out of a packager (a merge of {} would keep the old box)."""
    cmd(f'data remove block {x} {y} {z} HeldBox')
    cmd(f'data modify block {x} {y} {z} QueuedExitingPackages set value []')


def count_in(text, item):
    """The count of `item` in `data get` text listing stacks (an order context's entries, which repeat the
    ordered item, are left out)."""
    total = 0
    text = re.sub(r'order_context: \{ordered_stacks: \{entries: \[.*?\]\}, ordered_crafts: \[[^\]]*\]\}', '', text)
    for m in re.finditer(r'\{[^{}]*\}', text):
        part = m.group(0)
        if f'"minecraft:{item}"' in part:
            c = re.search(r'count: (\d+)', part)
            total += int(c.group(1)) if c else 1
    return total


def freq(x, y, z):
    return nbt(x, y, z, 'Freq')


def freq_value(text):
    m = re.search(r'\[I; ?(-?\d+), ?(-?\d+), ?(-?\d+), ?(-?\d+)\]', text)
    return m.groups() if m else None


def survival_hold(item, count=1):
    cmd('clear @s')
    cmd(f'item replace entity @s hotbar.0 with {item} {count}')
    ctl('select', 1)
    time.sleep(0.6)


def place_on(x, y, z, face, stand, sneak=False):
    ctl('tp', *stand)
    time.sleep(0.4)
    # F6: the server places with the look from before `interact` turns the player: turn first.
    ctl('look-at-block', x, y, z, face)
    time.sleep(0.3)
    if sneak:
        ctl('key', 'shift', 'down')
        time.sleep(0.4)
    ctl('interact', x, y, z, face)
    if sneak:
        ctl('key', 'shift', 'up')
    wait_ticks(4)


def click_block(at, stand):
    """A plain click on the block at `at` (whichever face is in view: a stock link is a thin plate)."""
    ctl('tp', *stand)
    time.sleep(0.4)
    ctl('interact', *at)
    wait_ticks(4)


def mainhand():
    return cmd('data get entity @s SelectedItem')


def packages(x, y, z):
    """The held package and the queued ones of the packager at x y z, as text."""
    return nbt(x, y, z, 'HeldBox') + ' ' + nbt(x, y, z, 'QueuedExitingPackages')


def build_line(x, z, items, sneak_place=True):
    """A chest with `items` at (x, Y, z), a packager on its south side (placed by the player)."""
    chest(x, Y, z, items)
    cmd('gamemode creative')
    survival_hold(PACKAGER, 2)
    place_on(x, Y, z, 'south', (x + 0.5, Y, z + 3.5), sneak=sneak_place)
    return (x, Y, z + 1)


def hang_link(packager, stand):
    """The held stock link onto the packager's top (a plain click: an unlinked packager passes it)."""
    place_on(*packager, 'up', stand)
    wait_ticks(4)
    return (packager[0], packager[1] + 1, packager[2])


def setup_network(x):
    """Chest A (iron, gold, diamonds) + packager + link, chest B (cobblestone) + packager + link tuned
    from the first. Returns (out, pa, link_a, pb, link_b)."""
    out = []
    pa = build_line(x + 4, Z + 4, ITEMS)
    pb = build_line(x + 8, Z + 4, COBBLE)
    cmd('gamemode survival')
    survival_hold(LINK)
    link_a = hang_link(pa, (pa[0] + 0.5, Y, pa[2] + 2.5))
    st = block(*link_a)
    out.append(('a stock link clicked onto a packager hangs on its top (face=floor)',
                LINK in st and 'face=floor' in st, st))
    out.append(('the action bar says a new network started', 'new_network' in action_bar() or 'network' in action_bar().lower(),
                action_bar()))
    wait_ticks(25)
    out.append(('the packager knows it is linked', prop(*pa, 'linked') == 'true', block(*pa)))
    fa = freq_value(freq(*link_a))
    out.append(('the link has a network (Freq)', fa is not None, freq(*link_a)))
    # Tune a second link from the first.
    survival_hold(LINK)
    click_block(link_a, (link_a[0] + 0.5, Y, link_a[2] + 2.5))
    held = mainhand()
    out.append(('clicking the link with another stock link tunes it (its block entity data takes the Freq)',
                fa is not None and 'Freq' in held and all(v in held for v in fa), held[:300]))
    out.append(('the action bar says it was tuned', 'tuned' in action_bar().lower(), action_bar()))
    out.append(('the first link is still one link (no second block placed above it)',
                'air' in block(link_a[0], Y + 2, link_a[2]), block(link_a[0], Y + 2, link_a[2])))
    link_b = hang_link(pb, (pb[0] + 0.5, Y, pb[2] + 2.5))
    out.append(('the tuned link joins the same network', freq_value(freq(*link_b)) == fa, freq(*link_b)))
    out.append(('the action bar says it connected', 'connected' in action_bar().lower(), action_bar()))
    return out, pa, link_a, pb, link_b, fa


def check_stock_link_network():
    """Placing, tuning and joining: two packagers on one network, the packager's `linked` state, the
    tooltip of a tuned item, clearing it in the air, the network kept over a reload."""
    x = 1200
    arena(x, Z)
    out, pa, link_a, pb, link_b, fa = setup_network(x)
    ctl('tp', x + 6.5, Y + 1, Z + 9.5)
    ctl('look-at', x + 6.5, Y + 0.5, Z + 5)
    time.sleep(0.5)
    out.append(('screenshot of two packagers with stock links on top (look at it)', True, shot('links')))
    # The tooltip of a tuned item, then clearing it with a use in the air.
    survival_hold(LINK)
    click_block(link_a, (link_a[0] + 0.5, Y, link_a[2] + 2.5))
    ctl('open-inventory')
    ctl('wait-for', 'screen', 'inventory', '--timeout', 5, check=False)
    time.sleep(0.4)
    slot = hotbar_pixel(0)
    ctl('click-at', *slot)
    time.sleep(0.2)
    ctl('click-at', *slot)
    time.sleep(0.6)
    out.append(('screenshot of the tuned stock link in the inventory (horizon-ctl cannot hover, so no tooltip shows)',
                True, raw_shot('tuned_tooltip')))
    ctl('close', check=False)
    time.sleep(0.3)
    ctl('look', 0, -60)
    time.sleep(0.3)
    ctl('use-item')
    wait_ticks(4)
    held = mainhand()
    out.append(('using a tuned link in the air clears it', 'Freq' not in held and 'stock_link' in held, held[:200]))
    # The network survives a reload.
    reload_world()
    wait_ticks(30)
    out.append(('after a reload the links keep their network', freq_value(freq(*link_a)) == fa
                and freq_value(freq(*link_b)) == fa, freq(*link_a) + ' ' + freq(*link_b)))
    out.append(('after a reload the packager is still linked', prop(*pa, 'linked') == 'true', block(*pa)))
    data = WORK / 'game' / 'saves' / 'ingame' / 'horizon-mod-data' / 'create' / 'create_logistics.dat'
    found = list((WORK / 'game').rglob('create_logistics.dat'))
    out.append(('the networks are saved (create_logistics.dat)', bool(found), str(found[:1] or data)))
    cmd('gamemode creative')
    return out


def open_requester(r):
    to_hand_empty()
    ctl('tp', r[0] + 0.5, Y, r[2] + 2.5)
    time.sleep(0.3)
    ctl('interact', *r, 'south')
    time.sleep(1.0)


def check_redstone_requester():
    """The requester's screen sets an order; a pulse sends exactly it from the network; a bigger order
    fails; the order survives a reload; a broken link leaves the network."""
    x = 1260
    arena(x, Z)
    out, pa, link_a, pb, link_b, fa = setup_network(x)
    # Tune a requester from a link and place it on the floor.
    survival_hold(REQUESTER)
    click_block(link_b, (link_b[0] + 0.5, Y, link_b[2] + 2.5))
    held = mainhand()
    out.append(('clicking a link with a requester tunes it', fa is not None and all(v in held for v in fa), held[:200]))
    r = (x + 6, Y, Z + 9)
    place_on(r[0], Y - 1, r[2], 'up', (r[0] + 0.5, Y, r[2] + 3.5))
    out.append(('the requester is placed', REQUESTER in block(*r), block(*r)))
    out.append(('it is on the same network', freq_value(freq(*r)) == fa, freq(*r)))
    # The screen: iron x7 and gold x2 to "Out".
    cmd('clear @s')
    cmd('item replace entity @s hotbar.0 with minecraft:iron_ingot 1')
    cmd('item replace entity @s hotbar.1 with minecraft:gold_ingot 1')
    time.sleep(0.5)
    open_requester(r)
    out.append(('right-clicking the requester opens its screen', ctl('status').get('screen') not in (None, 'playing'),
                str(ctl('status').get('screen'))))
    ctl('click-at', *inv_slot(0))
    ctl('click-at', *ghost_slot(0))
    ctl('click-at', *inv_slot(1))
    ctl('click-at', *ghost_slot(1))
    ctl('scroll-at', *ghost_slot(0), 6)
    ctl('scroll-at', *ghost_slot(1), 1)
    ctl('click-at', *ADDRESS_BOX)
    ctl('type', 'Out')
    time.sleep(0.5)
    out.append(('screenshot of the requester screen (look at it: iron 7, gold 2, address Out)', True,
                raw_shot('requester_screen')))
    ctl('click-at', *CONFIRM)
    time.sleep(1.0)
    req = nbt(*r, 'EncodedRequest')
    out.append(('closing the screen saves the order (7 iron, 2 gold)',
                ordered(req, 'iron_ingot') == 7 and ordered(req, 'gold_ingot') == 2, req[:300]))
    out.append(('and the address', 'Out' in nbt(*r, 'EncodedAddress'), nbt(*r, 'EncodedAddress')))
    # A lever on top, flipped.
    survival_hold('minecraft:lever')
    place_on(*r, 'up', (r[0] + 0.5, Y, r[2] + 2.5), sneak=True)
    lever = (r[0], Y + 1, r[2])
    to_hand_empty()
    ctl('tp', r[0] + 0.5, Y, r[2] + 2.5)
    ctl('interact', *lever)
    wait_ticks(6)
    sent = packages(*pa)
    out.append(('a pulse makes the packager send one package for "Out"', 'Out' in sent and 'package' in sent, sent[:300]))
    out.append(('it holds exactly 7 iron and 2 gold', count_in(sent, 'iron_ingot') == 7 and count_in(sent, 'gold_ingot') == 2
                and count_in(sent, 'diamond') == 0, sent[:400]))
    left = chest_items(*(pa[0], Y, pa[2] - 1))
    out.append(('the chest has 13 iron and 3 gold left', count_in(left, 'iron_ingot') == 13 and count_in(left, 'gold_ingot') == 3,
                left[:200]))
    out.append(('the other packager sends nothing', 'package' not in packages(*pb), packages(*pb)[:100]))
    out.append(('the requester reads success (comparator 15)', '1b' in nbt(*r, 'Success'), nbt(*r, 'Success')))
    out.append(('the link flashed', 'HorizonPulse' in nbt(*link_a), nbt(*link_a, 'HorizonPulse')))
    ctl('tp', r[0] + 0.5, Y + 1, r[2] + 3.5)
    ctl('look-at', pa[0] + 0.5, Y + 0.5, pa[2] + 0.5)
    time.sleep(0.3)
    out.append(('screenshot of the packager sending (look at it)', True, shot('requester_sent')))
    # Take the package away, flip the lever off.
    clear_packager(*pa)
    ctl('interact', *lever)
    wait_ticks(4)
    # Too much: 30 iron without partial requests.
    cmd('clear @s')
    cmd('item replace entity @s hotbar.0 with minecraft:iron_ingot 1')
    time.sleep(0.4)
    open_requester(r)
    ctl('scroll-at', *ghost_slot(0), 23)
    ctl('click-at', *ghost_slot(1))
    ctl('click-at', *CONFIRM)
    time.sleep(1.0)
    req = nbt(*r, 'EncodedRequest')
    out.append(('the order is now 30 iron', ordered(req, 'iron_ingot') == 30 and ordered(req, 'gold_ingot') == 0, req[:200]))
    ctl('interact', *lever)
    wait_ticks(6)
    out.append(('a pulse with too little stock sends nothing', 'package' not in packages(*pa), packages(*pa)[:200]))
    out.append(('and the requester reads failure', '0b' in nbt(*r, 'Success'), nbt(*r, 'Success')))
    ctl('tp', r[0] + 0.5, Y + 1, r[2] + 2.5)
    ctl('look-at', r[0] + 0.5, Y + 1.5, r[2] + 0.5)
    out.append(('screenshot right after the denied order (a crit spark over it)', True, shot('requester_denied')))
    left = chest_items(pa[0], Y, pa[2] - 1)
    out.append(('the chest keeps its 13 iron', count_in(left, 'iron_ingot') == 13, left[:200]))
    ctl('interact', *lever)
    wait_ticks(4)
    # Allow partial: then the 13 iron go.
    open_requester(r)
    ctl('click-at', *PARTIAL)
    ctl('click-at', *CONFIRM)
    time.sleep(1.0)
    out.append(('"allow partial" is saved', '1b' in nbt(*r, 'AllowPartial'), nbt(*r, 'AllowPartial')))
    # The order survives a reload; then a pulse sends what there is.
    reload_world()
    wait_ticks(30)
    req = nbt(*r, 'EncodedRequest')
    out.append(('after a reload the requester keeps its order and address', ordered(req, 'iron_ingot') == 30
                and 'Out' in nbt(*r, 'EncodedAddress'), req[:200]))
    to_hand_empty()
    ctl('tp', r[0] + 0.5, Y, r[2] + 2.5)
    ctl('interact', *lever)
    wait_ticks(8)
    sent = packages(*pa)
    out.append(('with partial requests allowed, a pulse after the reload sends the 13 iron there are',
                count_in(sent, 'iron_ingot') == 13, sent[:300]))
    clear_packager(*pa)
    ctl('interact', *lever)
    wait_ticks(4)
    # Break link B in survival: packager B leaves the network.
    cmd('gamemode survival')
    to_hand_empty()
    cmd('clear @s')
    mine(*link_b, seconds=6)
    wait_ticks(25)
    out.append(('a survival player breaks link B', 'air' in block(*link_b), block(*link_b)))
    out.append(('packager B is no longer linked', prop(*pb, 'linked') == 'false', block(*pb)))
    cmd('gamemode creative')
    return out


def check_requesters_side_by_side():
    """Two requesters on one network, each with its own order (set as data), each sending its own."""
    x = 1320
    arena(x, Z)
    out, pa, link_a, pb, link_b, fa = setup_network(x)
    f = 'I;' + ','.join(fa) if fa else ''
    for i, (item, n, addr) in enumerate([('iron_ingot', 3, 'A'), ('cobblestone', 4, 'B')]):
        rx = x + 5 + 2 * i
        order = (f'{{ordered_stacks:{{entries:[{{item_stack:{{id:"minecraft:{item}",count:1}},count:{n}}}]}},'
                 f'ordered_crafts:[]}}')
        cmd(f'setblock {rx} {Y} {Z + 9} {REQUESTER}[axis=x]{{Freq:[{f}],EncodedRequest:{order},EncodedAddress:"{addr}"}}')
    wait_ticks(4)
    for i in range(2):
        cmd(f'setblock {x + 5 + 2 * i} {Y} {Z + 10} minecraft:redstone_block')
        wait_ticks(4)
    wait_ticks(4)
    a, b = packages(*pa), packages(*pb)
    out.append(('requester 1 makes packager A send 3 iron to A', count_in(a, 'iron_ingot') == 3 and '"A"' in a, a[:300]))
    out.append(('requester 2 makes packager B send 4 cobblestone to B', count_in(b, 'cobblestone') == 4 and '"B"' in b, b[:300]))
    ctl('tp', x + 6.5, Y + 2, Z + 13.5)
    ctl('look-at', x + 6.5, Y, Z + 7)
    time.sleep(0.4)
    out.append(('screenshot of two requesters side by side (look at it)', True, shot('side_by_side')))
    return out


def check_logistics_large():
    """24 packagers with stock links on one network (set as data): an order needing one item from each
    goes out from all of them in one pulse, and the game keeps running (the mod isn't stopped)."""
    x = 1380
    arena(x, Z)
    f = 'I;11,22,33,44'
    for i in range(24):
        px, pz = x + (i % 12), Z + 2 + 4 * (i // 12)
        cmd(f'setblock {px} {Y} {pz} minecraft:chest[facing=south]{{Items:[{{Slot:0b,id:"minecraft:emerald",count:2}}]}}')
        cmd(f'setblock {px} {Y} {pz + 1} {PACKAGER}[facing=south]')
        cmd(f'setblock {px} {Y + 1} {pz + 1} {LINK}[face=floor,facing=north]{{Freq:[{f}]}}')
    wait_ticks(30)
    order = '{ordered_stacks:{entries:[{item_stack:{id:"minecraft:emerald",count:1},count:24}]},ordered_crafts:[]}'
    cmd(f'setblock {x + 6} {Y} {Z + 12} {REQUESTER}[axis=x]{{Freq:[{f}],EncodedRequest:{order},EncodedAddress:"Big"}}')
    wait_ticks(2)
    cmd(f'setblock {x + 6} {Y} {Z + 13} minecraft:redstone_block')
    wait_ticks(10)
    sent = sum(count_in(packages(x + (i % 12), Y, Z + 3 + 4 * (i // 12)), 'emerald') for i in range(24))
    out = [('an order of 24 emeralds (2 in each chest) goes out as 24 emeralds in packages', sent == 24, f'{sent} emeralds in packages')]
    out.append(('the requester reads success', '1b' in nbt(x + 6, Y, Z + 12, 'Success'), nbt(x + 6, Y, Z + 12, 'Success')))
    log = (WORK / 'game').rglob('latest.log')
    stopped = any('stopped its group' in p.read_text(errors='ignore') for p in log)
    out.append(('the mod kept running (no wasm stop in the log)', not stopped, 'stopped' if stopped else 'ok'))
    return out


CHECKS = {
    'stock_link_network': check_stock_link_network,
    'redstone_requester': check_redstone_requester,
    'requesters_side_by_side': check_requesters_side_by_side,
    'logistics_large': check_logistics_large,
}
SMOKE = ['stock_link_network']
