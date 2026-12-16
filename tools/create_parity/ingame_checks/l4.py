"""In-game checks of package L4: the stock ticker, its request screen and its category screen (see
ingame.py; helpers in ingame_lib.py, the network set-up from l3.py, the chain line from l2.py).

A survival player tunes a stock ticker by clicking a stock link with it and places it. A pig dropped
on a seat beside it becomes the stock keeper. Right-clicking the pig opens the request screen with the
whole network's stock; the player types in the search box, clicks amounts, types an address and sends:
the packagers send exactly that. The lock button locks the network. Clicking the ticker opens the
category screen; the player adds a category with a filter from their inventory and a typed name, and
the request screen groups the list by it. A lit blaze burner beside a ticker is a keeper too; with no
keeper the ticker says so. An order addressed to a frogport on a chain conveyor is delivered into the
chest under it. Breaking the ticker drops its category filters. Everything happens at x 1500..1660,
z 7600 (away from other checks). Screenshots go to .local/create-95/shots/l4 (CREATE_SHOTS overrides):
look at them.
"""
import os
import re
import time
from pathlib import Path

from ingame_lib import *  # noqa: F401,F403
from ingame_lib import arena as lib_arena
from ingame_checks import l3
from ingame_checks.l3 import (ITEMS, COBBLE, LINK, PACKAGER, build_line, hang_link, survival_hold, place_on,
                              click_block, packages, count_in, freq, freq_value, clear_packager, chest_items, mainhand)

SHOTS = Path(os.environ.get('CREATE_SHOTS', '/home/benceb/workspaces/horizon/.local/create-95/shots/l4'))
TICKER = 'create:stock_ticker'
Z = 7600

# The request screen at GUI scale 3 (427 x 240): 226 wide, 216 high, at (100, 12).
RX, RY, RH = 100, 12, 216
SEARCH = (RX + 71 + 40, RY + 22 + 4)
ADDRESS = (RX + 27 + 40, RY + RH - 36 + 5)
SEND = (RX + 143 + 39, RY + RH - 39 + 9)
LOCK = (RX + 186 + 7, RY + 18 + 7)


def slot(col, row=0):
    """GUI pixel of a stock entry (no categories): items at (124, 45), 4 down, 20 apart."""
    return RX + 24 + 8 + 20 * col, RY + 33 + 4 + 8 + 20 * row


# The category screen: 192 x 131 at (117, 54); the editor's slot, name, confirm and inventory.
CX, CY = 117, 54
NEW = (CX + 20 + 8, CY + 24 + 8)
CARD = (CX + 20 + 60, CY + 24 + 8)
CAT_CONFIRM = (CX + 192 - 25 + 9, CY + 131 - 25 + 9)
FILTER_SLOT = (CX + 16 + 8, CY + 24 + 8)
NAME = (CX + 47 + 40, CY + 28 + 5)
EDIT_CONFIRM = (CX + 167 + 9, CY + 59 + 9)


def cat_inv(i):
    return CX + 10 + 8 + i * 18 + 8, CY + 88 + 18 + 58 + 8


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
    cmd(f'kill @e[type=item,x={x0 + 7},y={Y},z={z0 + 7},distance=..20]')
    cmd(f'kill @e[type=pig,x={x0 + 7},y={Y},z={z0 + 7},distance=..20]')


def screen():
    return str(ctl('status').get('screen'))


def escape():
    ctl('key', 'escape', 'tap')
    time.sleep(0.6)


def setup_network(x, z):
    """Chest A (20 iron, 5 gold, 3 diamonds) + packager + link and chest B (10 cobblestone) + packager +
    link tuned from the first, by a survival player (as in l3). Returns (out, pa, link_a, pb, fa)."""
    out = []
    pa = build_line(x + 4, z + 4, ITEMS)
    pb = build_line(x + 8, z + 4, COBBLE)
    cmd('gamemode survival')
    survival_hold(LINK)
    link_a = hang_link(pa, (pa[0] + 0.5, Y, pa[2] + 2.5))
    wait_ticks(10)
    fa = freq_value(freq(*link_a))
    survival_hold(LINK)
    click_block(link_a, (link_a[0] + 0.5, Y, link_a[2] + 2.5))
    link_b = hang_link(pb, (pb[0] + 0.5, Y, pb[2] + 2.5))
    out.append(('two packagers on one network (set up by clicks)', fa is not None and freq_value(freq(*link_b)) == fa,
                freq(*link_a) + ' ' + freq(*link_b)))
    return out, pa, link_a, pb, fa


def place_ticker(link, at, out):
    """Tune a ticker by clicking `link` with it, then place it on the floor at `at` (the player south)."""
    survival_hold(TICKER)
    click_block(link, (link[0] + 0.5, Y, link[2] + 2.5))
    held = mainhand()
    fl = freq_value(freq(*link))
    out.append(('clicking a stock link with a stock ticker tunes it', fl is not None and all(v in held for v in fl),
                held[:200]))
    place_on(at[0], Y - 1, at[2], 'up', (at[0] + 0.5, Y, at[2] + 3.5))
    st = block(*at)
    out.append(('the ticker is placed facing the player (south)', TICKER in st and 'facing=south' in st, st))
    out.append(('it is on the link\'s network', freq_value(freq(*at)) == fl, freq(*at)))


def seat_pig(seat):
    cmd(f'setblock {seat[0]} {seat[1]} {seat[2]} create:red_seat')
    cmd(f'summon minecraft:pig {seat[0] + 0.5} {seat[1] + 1.2} {seat[2] + 0.5}')
    wait_ticks(30)
    said = cmd(f'execute as @e[type=pig,limit=1,sort=nearest,x={seat[0]},y={seat[1]},z={seat[2]}] '
               f'on vehicle if entity @s[tag=create.seat]')
    return 'passed' in said.lower() or 'test passed' in said.lower(), said


def pig_id(at):
    ctl('tp', at[0] + 0.5, Y, at[2] + 2.5)
    time.sleep(0.4)
    pigs = ctl('entities', 6, 'pig').get('entities', [])
    return pigs[0]['id'] if pigs else None


def open_by_pig(seat):
    to_hand_empty()
    pid = pig_id(seat)
    if pid is None:
        return False
    ctl('interact-entity', pid)
    time.sleep(1.2)
    return screen() not in ('None', 'playing')


def riding_player():
    said = cmd('execute as @p on vehicle if entity @s[tag=create.seat]')
    return 'passed' in said.lower()


def check_ticker_order():
    """Tune and place a ticker, seat a keeper, open the screen on the pig, search, pick amounts, type an
    address and send: the packager sends exactly that, the chest loses it; lock; the address is kept."""
    x = 1500
    arena(x, Z)
    out, pa, link_a, pb, fa = setup_network(x, Z)
    t = (x + 6, Y, Z + 10)
    place_ticker(link_a, t, out)
    seat = (t[0] - 1, Y, t[2])
    sat, said = seat_pig(seat)
    out.append(('a pig sits on the seat beside the ticker', sat, said))
    cmd('gamemode survival')
    opened = open_by_pig(seat)
    out.append(('right-clicking the seated pig opens the request screen', opened, screen()))
    out.append(('the player did not sit down instead', not riding_player(), ''))
    time.sleep(0.6)
    out.append(('screenshot of the stock screen: iron 20, cobblestone 10, gold 5, diamond 3 (look at it)', True,
                raw_shot('request_open')))
    # Search "gold": only the gold stays.
    ctl('click-at', *SEARCH)
    ctl('type', 'gold')
    time.sleep(0.8)
    out.append(('screenshot after typing "gold" in the search box (only gold ingots listed)', True, raw_shot('search_gold')))
    for _ in range(3):
        ctl('click-at', *slot(0))
        time.sleep(0.1)
    # Clear the search (right-click) and add 2 diamonds by scrolling over them... clicks are enough.
    ctl('click-at', *SEARCH, 'right')
    time.sleep(0.6)
    ctl('click-at', *ADDRESS)
    ctl('type', 'Home')
    time.sleep(0.5)
    out.append(('screenshot with 3 gold in the order row and the address "Home" (look at it)', True,
                raw_shot('request_order')))
    ctl('click-at', *SEND)
    wait_ticks(4)
    out.append(('screenshot right after sending ("Request Sent" banner)', True, raw_shot('request_sent')))
    wait_ticks(8)
    sent = packages(*pa)
    out.append(('the packager sends one package for "Home"', 'Home' in sent and 'package' in sent, sent[:300]))
    out.append(('it holds exactly 3 gold', count_in(sent, 'gold_ingot') == 3 and count_in(sent, 'iron_ingot') == 0,
                sent[:400]))
    left = chest_items(pa[0], Y, pa[2] - 1)
    out.append(('the chest has 2 gold left', count_in(left, 'gold_ingot') == 2, left[:200]))
    out.append(('the other packager sends nothing', 'package' not in packages(*pb), packages(*pb)[:100]))
    out.append(('the ticker keeps the address', 'Home' in nbt(*t, 'PreviousAddress'), nbt(*t, 'PreviousAddress')))
    clear_packager(*pa)
    # An order bigger than the stock is cut to the stock: shift-click iron (a stack) with 20 there.
    ctl('click-at', *SEARCH)
    ctl('type', 'iron')
    time.sleep(0.8)
    ctl('key', 'shift', 'down')
    time.sleep(0.2)
    ctl('click-at', *slot(0))
    ctl('key', 'shift', 'up')
    time.sleep(0.3)
    out.append(('screenshot of shift-clicked iron (capped at the 20 in stock)', True, raw_shot('request_iron')))
    ctl('click-at', *SEND)
    wait_ticks(12)
    sent = packages(*pa)
    out.append(('shift-click orders all 20 iron (not more than there are)', count_in(sent, 'iron_ingot') == 20, sent[:300]))
    clear_packager(*pa)
    # Lock.
    ctl('click-at', *LOCK)
    time.sleep(0.6)
    out.append(('screenshot after clicking the lock (locked icon)', True, raw_shot('request_locked')))
    escape()
    out.append(('Escape closes the screen', screen() in ('None', 'playing'), screen()))
    opened = open_by_pig(seat)
    time.sleep(0.6)
    out.append(('reopened, the address field shows "Home" and the lock stays locked (look at it)', opened,
                raw_shot('request_reopened')))
    ctl('click-at', *LOCK)
    time.sleep(0.4)
    escape()
    cmd('gamemode creative')
    return out


def check_ticker_categories():
    """The ticker's category screen: a category with a filter from the inventory and a typed name; the
    filter leaves the inventory; the request screen groups by it; through a reload; breaking the ticker
    drops the filter; no keeper: the ticker says so."""
    x = 1540
    arena(x, Z)
    out, pa, link_a, pb, fa = setup_network(x, Z)
    t = (x + 6, Y, Z + 10)
    place_ticker(link_a, t, out)
    # No keeper yet.
    to_hand_empty()
    click_block(t, (t[0] + 0.5, Y, t[2] + 2.5))
    bar = action_bar()
    out.append(('without a keeper, clicking the ticker says the keeper is missing',
                'seat a mob' in bar.lower(), bar))
    out.append(('and opens nothing', screen() in ('None', 'playing'), screen()))
    seat = (t[0] - 1, Y, t[2])
    sat, said = seat_pig(seat)
    out.append(('a pig sits on the seat beside the ticker', sat, said))
    cmd('gamemode survival')
    cmd('clear @s')
    cmd('item replace entity @s hotbar.0 with create:filter[create:filter_items=[{slot:0,item:{id:"minecraft:iron_ingot",'
        'count:1}},{slot:1,item:{id:"minecraft:gold_ingot",count:1}}]] 1')
    time.sleep(0.5)
    ctl('select', 2)
    time.sleep(0.3)
    click_block(t, (t[0] + 0.5, Y, t[2] + 2.5))
    time.sleep(0.8)
    out.append(('with a keeper, clicking the ticker opens the category screen', screen() not in ('None', 'playing'),
                screen()))
    out.append(('screenshot of the empty category screen with "+" (look at it)', True, raw_shot('categories_empty')))
    ctl('click-at', *NEW)
    time.sleep(0.5)
    ctl('click-at', *cat_inv(0))
    time.sleep(0.2)
    ctl('click-at', *FILTER_SLOT)
    time.sleep(0.3)
    ctl('click-at', CX + 47 + 122, NAME[1])  # the field's right end: the caret after "New Category"
    for _ in range(14):
        ctl('key', 'backspace', 'tap')
    ctl('type', 'Metals')
    time.sleep(0.4)
    out.append(('screenshot of the category editor: the filter in the slot, the name "Metals"', True,
                raw_shot('category_editor')))
    ctl('click-at', *EDIT_CONFIRM)
    time.sleep(0.4)
    out.append(('screenshot of the list with the "Metals" card', True, raw_shot('categories_one')))
    ctl('click-at', *CAT_CONFIRM)
    wait_ticks(8)
    out.append(('the confirm button closes the screen', screen() in ('None', 'playing'), screen()))
    cats = nbt(*t, 'Categories')
    out.append(('the ticker saves the category: the filter with the name "Metals"',
                'create:filter' in cats and '"Metals"' in cats, cats[:400]))
    has = cmd('clear @s create:filter 0')
    out.append(('the filter left the player\'s inventory', 'No items' in has or 'found 0' in has.lower()
                or not re.search(r'[1-9]', has), has))
    opened = open_by_pig(seat)
    time.sleep(0.8)
    out.append(('screenshot of the request screen grouped: "Metals" (iron, gold) above the rest (look at it)', opened,
                raw_shot('request_grouped')))
    # Collapse "Metals" by clicking its header (hidden for this player, saved on close).
    ctl('click-at', RX + 24 + 30, RY + 33 + 8)
    time.sleep(0.6)
    out.append(('screenshot with "Metals" collapsed', True, raw_shot('request_collapsed')))
    escape()
    wait_ticks(4)
    hidden = nbt(*t, 'HiddenCategories')
    out.append(('closing the screen saves the collapsed category for the player', 'Indices' in hidden and '0' in hidden,
                hidden[:300]))
    reload_world()
    wait_ticks(30)
    cats = nbt(*t, 'Categories')
    out.append(('after a reload the category is still there', '"Metals"' in cats, cats[:200]))
    # Break the ticker in survival: the filter drops.
    cmd('gamemode survival')
    cmd('kill @e[type=pig,limit=1,sort=nearest]')
    cmd(f'setblock {seat[0]} {seat[1]} {seat[2]} minecraft:air')
    cmd('clear @s')
    to_hand_empty()
    mine(*t, seconds=8)
    wait_ticks(10)
    out.append(('a survival player breaks the ticker', 'air' in block(*t), block(*t)))
    drops = cmd(f'execute if entity @e[type=item,x={t[0]},y={Y},z={t[2]},distance=..4,nbt={{Item:{{id:"create:filter"}}}}]')
    # The player mines from 1.5 blocks away: the drop can be picked up before it is looked for.
    picked = count_of('create:filter')
    out.append(('its category filter drops (on the ground or picked up)', 'passed' in drops.lower() or picked > 0,
                f'{drops}; picked up {picked}'))
    cmd('gamemode creative')
    return out


def check_blaze_keeper():
    """A lit blaze burner beside a ticker keeps it: right-clicking the burner opens the request screen."""
    x = 1580
    arena(x, Z)
    out, pa, link_a, pb, fa = setup_network(x, Z)
    t = (x + 6, Y, Z + 10)
    place_ticker(link_a, t, out)
    burner = (t[0] - 1, Y, t[2])
    cmd(f'setblock {burner[0]} {burner[1]} {burner[2]} create:blaze_burner[blaze=smouldering,facing=south]')
    wait_ticks(4)
    cmd('gamemode survival')
    to_hand_empty()
    click_block(burner, (burner[0] + 0.5, Y, burner[2] + 2.5))
    time.sleep(1.0)
    out.append(('right-clicking a lit blaze burner beside the ticker opens the request screen',
                screen() not in ('None', 'playing'), screen()))
    out.append(('screenshot of the request screen kept by a blaze (look at it)', True, raw_shot('blaze_keeper')))
    escape()
    cmd('gamemode creative')
    return out


def check_ticker_frogport():
    """An order addressed to a frogport: the packager's package is pulled by the frogport on top of it,
    rides the chain and lands in the chest under the far frogport ("Base")."""
    from ingame_checks import l2
    l2.SHOTS = SHOTS
    x, z = 1620, Z
    arena(x, z)
    out = []
    l2.survival([(l2.CONVEYOR, 2), (l2.CHAIN, 10), (l2.FROGPORT, 2), (TICKER, 1)])
    a, b = l2.build_pair(x, z)
    wait_ticks(20)
    strand_z, strand_y = z + 9.217, Y + 1.375
    # The source: chest (gold) south of a packager facing north, a stock link on the packager's west side.
    p = (x + 5, Y, z + 10)
    cmd(f'setblock {p[0]} {Y} {p[2] + 1} minecraft:chest[facing=south]{{Items:[{{Slot:0b,id:"minecraft:gold_ingot",count:8}}]}}')
    cmd(f'setblock {p[0]} {Y} {p[2]} {PACKAGER}[facing=north]')
    link = (p[0] - 1, Y, p[2])
    cmd(f'setblock {link[0]} {Y} {link[2]} {LINK}[face=wall,facing=west]{{Freq:[I;5,6,7,8]}}')
    fa, fb = (p[0], Y + 1, p[2]), (x + 10, Y, z + 10)
    chest = (fb[0], Y - 1, fb[2])
    cmd(f'setblock {chest[0]} {chest[1]} {chest[2]} minecraft:chest[facing=south]')
    wait_ticks(20)
    for port in (fa, fb):
        stand = (port[0] + 0.5, Y, z + 12.5)
        l2.tp_to(stand)
        l2.pick_chain_and_place((port[0] + 0.5, strand_y, strand_z), port, stand)
    out.append(('a frogport sits on the packager', l2.FROGPORT in block(*fa), block(*fa)))
    out.append(('the far frogport is placed', l2.FROGPORT in block(*fb), block(*fb)))
    try:
        l2.set_address(fb, (fb[0] + 0.5, Y, z + 12.5), 'Base')
    except RuntimeError as e:
        out.append(('(L2) the far frogport\'s screen opens for its address (else set as data)', False,
                    str(e)[:300] + ' | ' + nbt(*fb)[:300]))
        cmd(f'data merge block {fb[0]} {fb[1]} {fb[2]} {{AddressFilter:"Base"}}')
    out.append(('the far frogport\'s address is "Base"', 'Base' in nbt(*fb, 'AddressFilter'), nbt(*fb, 'AddressFilter')))
    # The ticker, tuned from the link, a keeper beside it.
    t = (x + 2, Y, z + 13)
    survival_hold(TICKER)
    click_block(link, (link[0] + 0.5, Y, link[2] + 2.5))
    place_on(t[0], Y - 1, t[2], 'up', (t[0] + 0.5, Y, t[2] + 2.5))
    out.append(('the ticker is on the link\'s network', freq_value(freq(*t)) == ('5', '6', '7', '8'), freq(*t)))
    seat = (t[0] - 1, Y, t[2])
    sat, said = seat_pig(seat)
    out.append(('a pig keeps the ticker', sat, said))
    cmd('gamemode survival')
    opened = open_by_pig(seat)
    out.append(('the request screen opens', opened, screen()))
    for _ in range(4):
        ctl('click-at', *slot(0))
        time.sleep(0.1)
    ctl('click-at', *ADDRESS)
    ctl('type', 'Base')
    time.sleep(0.3)
    raw_shot('frogport_order')
    ctl('click-at', *SEND)
    time.sleep(0.4)
    escape()
    before = nbt(*chest, 'Items').count('cardboard_package')
    delivered = ''
    for _ in range(40):
        items = nbt(*chest, 'Items')
        if items.count('cardboard_package') > before:
            delivered = items
            break
        wait_ticks(10)
    out.append(('the package for "Base" is delivered by frogport into the far chest',
                bool(delivered) and 'Base' in delivered, delivered[:300] or nbt(*fa)[:200]))
    out.append(('it holds the 4 gold', count_in(delivered, 'gold_ingot') == 4, delivered[:400]))
    ctl('tp', x + 7.5, Y + 2, z + 14.5)
    ctl('look-at', x + 7.5, Y, z + 9)
    time.sleep(0.4)
    out.append(('screenshot of the line (look at it)', True, shot('frogport_line')))
    cmd('gamemode creative')
    return out


CHECKS = {
    'ticker_order': check_ticker_order,
    'ticker_categories': check_ticker_categories,
    'ticker_blaze_keeper': check_blaze_keeper,
    'ticker_frogport': check_ticker_frogport,
}
SMOKE = ['ticker_order']
