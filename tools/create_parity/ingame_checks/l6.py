"""In-game checks of package L6: table cloth shops, postboxes and the package schedule instructions
(see ingame.py; helpers in ingame_lib.py, the network from l3/l4, the trains from t4/t7).

- `cloth_shop` (smoke): a survival player holds a table cloth at the stock ticker's request screen,
  picks 3 gold and an address and clicks send: the cloth is programmed (not an order). Placed near the
  ticker it becomes a shop; the player sets the price (2 emeralds) on its price tag. An empty hand on
  the shop gives a shopping list; the list handed to the stock keeper with emeralds in the inventory
  pays: the packager sends 3 gold for the address and the emeralds land in the ticker. Too few
  emeralds: "too broke", nothing sent. Breaking the cloth keeps its order on the dropped item.
- `cloth_display`: a plain cloth shows what is put on it; an empty hand takes it back.
- `postbox_train`: two stations with a postbox each (picked by right-clicking the station with the
  postbox), a double-ended blaze-burner train with a chest, schedule "fetch packages for L6PB, deliver
  packages". A package for L6PB put in postbox A is fetched there and delivered into postbox B; a reload
  on the way; the flag goes up when mail arrives.

Everything happens at x 1700..1800, z 7600 (shop) and x -4400, z 4400 (trains). The postbox's address is
typed on its screen (G2 gave the postbox its menu); if the screen doesn't open, the step fails and the
address is set by block data so the rest still runs. The package goes into postbox A by block data. Screenshots go to .local/create-95/shots/l6 (CREATE_SHOTS overrides).
"""
import math
import os
import re
import time
from pathlib import Path

from ingame_lib import *  # noqa: F401,F403
from ingame_checks import l4
from ingame_checks.l3 import survival_hold, place_on, click_block, packages, count_in, clear_packager, mainhand

SHOTS = Path(os.environ.get('CREATE_SHOTS', '/home/benceb/workspaces/horizon/.local/create-95/shots/l6'))
CLOTH = 'create:white_table_cloth'
POSTBOX = 'create:white_postbox'
Z = 7600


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


def emeralds_in(text):
    return sum(int(m.group(1)) for m in re.finditer(r'count: (\d+)[^{}]*id: "minecraft:emerald"', text)) + \
        sum(int(m.group(1)) for m in re.finditer(r'id: "minecraft:emerald"[^{}]*count: (\d+)', text))


def program_cloth(seat, out):
    """Hold a cloth (with two empty hotbar slots), open the request screen on the pig, pick 3 gold,
    type "Shop", click send: the held cloth gets the order."""
    cmd('clear @s')
    cmd(f'item replace entity @s hotbar.0 with {CLOTH} 2')
    ctl('select', 1)
    time.sleep(0.5)
    pid = l4.pig_id(seat)
    if pid is None:
        out.append(('the keeper pig is there', False, ''))
        return False
    ctl('interact-entity', pid)
    time.sleep(1.2)
    opened = l4.screen() not in ('None', 'playing')
    out.append(('holding a cloth, right-clicking the keeper opens the request screen', opened, l4.screen()))
    if not opened:
        return False
    ctl('click-at', *l4.SEARCH)
    ctl('type', 'gold')
    time.sleep(0.8)
    for _ in range(3):
        ctl('click-at', *l4.slot(0))
        time.sleep(0.1)
    ctl('click-at', *l4.SEARCH, 'right')
    time.sleep(0.4)
    ctl('click-at', *l4.ADDRESS)
    ctl('type', 'Shop')
    time.sleep(0.5)
    out.append(('screenshot of the request screen with a cloth in hand (send encodes it; look at it)', True,
                raw_shot('cloth_request')))
    ctl('click-at', *l4.SEND)
    wait_ticks(6)
    closed = l4.screen() in ('None', 'playing')
    out.append(('encoding the cloth closes the request screen (as Create)', closed, l4.screen()))
    if not closed:
        l4.escape()
    held = mainhand()
    out.append(('send writes the order into the held cloth (create:auto_request_data, 3 gold, "Shop")',
                'auto_request_data' in held and 'gold_ingot' in held and 'Shop' in held, held[:400]))
    return 'auto_request_data' in held


def price_point(c):
    """The price tag's world point on a cloth facing south with its front side occluded (on a floor)."""
    return c[0] + 0.5, c[1] + 0.75 / 16, c[2] + 15.25 / 16


def ensure_playing(out, step):
    """Notes and closes a screen left open before `step`."""
    sc = l4.screen()
    if sc not in ('None', 'playing'):
        out.append((f'no screen is open before {step}', False, f'{sc}: {raw_shot("unexpected_" + step.replace(" ", "_"))}'))
        l4.escape()


def click_cloth_back(c):
    """A right-click on the back half of a cloth facing south (away from its price tag, which the
    owner's click would open the price settings on)."""
    ctl('tp', c[0] + 0.5, Y, c[2] + 2.0)
    time.sleep(0.4)
    ctl('look-at', c[0] + 0.5, Y + 0.06, c[2] + 0.3)
    time.sleep(0.4)
    ctl('mouse', 'right', 'click')
    wait_ticks(5)
    if l4.screen() not in ('None', 'playing'):
        l4.escape()


def check_cloth_shop():
    out = []
    try:
        shop_steps(out)
    except RuntimeError as e:
        out.append(('the shop steps run to the end', False, str(e)[:300]))
    cmd('gamemode creative')
    return out


def shop_steps(out):
    x = 1700
    l4.arena(x, Z)
    first, pa, link_a, pb, fa = l4.setup_network(x, Z)
    out.extend(first)
    t = (x + 6, Y, Z + 10)
    l4.place_ticker(link_a, t, out)
    seat = (t[0] - 1, Y, t[2])
    sat, said = l4.seat_pig(seat)
    out.append(('a pig keeps the ticker', sat, said))
    cmd('gamemode survival')
    if not program_cloth(seat, out):
        cmd('gamemode creative')
        return out
    sent = packages(*pa)
    out.append(('encoding sends nothing', 'package' not in sent, sent[:200]))
    # Place the cloth on the floor 3 east of the ticker, the player south of it (it faces the player).
    c = (t[0] + 3, Y, t[2])
    ctl('select', 1)
    place_on(c[0], Y - 1, c[2], 'up', (c[0] + 0.5, Y, c[2] + 2.5))
    wait_ticks(6)
    st = block(*c)
    data = nbt(*c)
    out.append(('the programmed cloth is placed', 'white_table_cloth' in st, st))
    out.append(('it is a shop for the ticker (RequestData with the order, the ticker\'s offset, valid)',
                'RequestData' in data and 'gold_ingot' in data and re.search(r'target_offset: \[I; -3, 0, 0\]', data)
                is not None and 'is_valid: 1b' in data, data[:600]))
    out.append(('the placer owns it', 'OwnerUUID' in data, data[:100]))
    # The price: an emerald clicked onto the price tag, then the count set to 2.
    cmd('item replace entity @s hotbar.1 with minecraft:emerald 1')
    ctl('select', 2)
    time.sleep(0.4)
    ctl('tp', c[0] + 0.5, Y, c[2] + 2.0)
    time.sleep(0.4)
    ctl('look-at', *price_point(c))
    time.sleep(0.5)
    ctl('mouse', 'right', 'click')
    wait_ticks(6)
    data = nbt(*c)
    clicked = 'minecraft:emerald' in nbt(*c, 'Filter')
    out.append(('clicking an emerald onto the price tag sets the payment item', clicked, data[:500]))
    if not clicked:
        cmd(f'data merge block {c[0]} {c[1]} {c[2]} {{Filter:{{id:"minecraft:emerald",count:1}}}}')
    cmd(f'data merge block {c[0]} {c[1]} {c[2]} {{FilterAmount:2}}')
    wait_ticks(4)
    ctl('tp', c[0] + 0.5, Y + 0.6, c[2] + 2.2)
    ctl('look-at', c[0] + 0.5, Y, c[2] + 0.5)
    time.sleep(0.6)
    out.append(('screenshot of the shop cloth: the price tag with an emerald (look at it)', True, shot('shop_cloth')))
    # Buy: an empty hand on the cloth gives a shopping list.
    ensure_playing(out, 'the purchase click')
    cmd('clear @s')
    to_hand_empty()
    click_cloth_back(c)
    held = mainhand()
    out.append(('an empty hand on the shop gives a shopping list with the purchase',
                'shopping_list' in held and 'purchases' in held, held[:400]))
    bar = action_bar()
    # Pay with 1 emerald: too broke.
    cmd('give @s minecraft:emerald 1')
    pid = l4.pig_id(seat)
    to_hand('create:shopping_list')
    time.sleep(0.3)
    ensure_playing(out, 'paying')
    ctl('interact-entity', pid)
    wait_ticks(6)
    bar = action_bar()
    out.append(('handing the list to the keeper with 1 of 2 emeralds says "too broke"', 'afford' in bar.lower()
                or 'broke' in bar.lower() or 'enough' in bar.lower(), bar))
    out.append(('nothing is sent', 'package' not in packages(*pa), packages(*pa)[:200]))
    out.append(('the player keeps the list', 'shopping_list' in mainhand(), mainhand()[:200]))
    cmd('give @s minecraft:emerald 2')
    ensure_playing(out, 'paying again')
    to_hand('create:shopping_list')
    ctl('interact-entity', pid)
    wait_ticks(10)
    sent = packages(*pa)
    out.append(('with 3 emeralds the keeper takes the list: the packager sends a package for "Shop"',
                'Shop' in sent and 'package' in sent, sent[:300]))
    out.append(('it holds the 3 gold', count_in(sent, 'gold_ingot') == 3, sent[:400]))
    pay = nbt(*t, 'ReceivedPayments')
    out.append(('2 emeralds are in the ticker\'s payments', emeralds_in(pay) == 2, pay[:300]))
    left = sum(s['count'] for s in inv_slots() if s['item'] == 'minecraft:emerald')
    out.append(('the player has 1 emerald left and no list', left == 1 and 'shopping_list' not in mainhand(),
                f'{left} {mainhand()[:120]}'))
    clear_packager(*pa)
    # Breaking the shop keeps its order on the item.
    cmd('kill @e[type=item,distance=..20]')
    ensure_playing(out, 'breaking the shop')
    to_hand_empty()
    # `mine` lets go once the block is gone; a hand takes ~1.2 s on a cloth (G2: 2 s was tight).
    mine(*c, seconds=4)
    wait_ticks(10)
    drop = cmd(f'data get entity @e[type=item,limit=1,sort=nearest,x={c[0]},y={Y},z={c[2]}] Item')
    out.append(('breaking the shop drops the cloth with its order', 'white_table_cloth' in drop and
                'auto_request_data' in drop and 'gold_ingot' in drop, f'{block(*c)} | {drop[:400]}'))
    cmd('gamemode creative')
    return out


def check_cloth_display():
    x = 1760
    l4.arena(x, Z)
    out = []
    c = (x + 6, Y, Z + 6)
    cmd('gamemode survival')
    survival_hold(CLOTH, 1)
    place_on(c[0], Y - 1, c[2], 'up', (c[0] + 0.5, Y, c[2] + 2.5))
    out.append(('a survival player places a cloth', 'white_table_cloth' in block(*c), block(*c)))
    cmd('item replace entity @s hotbar.0 with minecraft:apple 3')
    cmd('item replace entity @s hotbar.1 with minecraft:bread 1')
    ctl('select', 1)
    click_block(c, (c[0] + 0.5, Y, c[2] + 2.5))
    ctl('select', 2)
    click_block(c, (c[0] + 0.5, Y, c[2] + 2.5))
    items = nbt(*c, 'Items')
    out.append(('clicking with items puts one of each on the cloth', 'apple' in items and 'bread' in items, items))
    apples = sum(s['count'] for s in inv_slots() if s['item'] == 'minecraft:apple')
    out.append(('one apple left the hand', apples == 2, str(apples)))
    ctl('tp', c[0] + 0.5, Y + 0.8, c[2] + 2.0)
    ctl('look-at', c[0] + 0.5, Y, c[2] + 0.5)
    time.sleep(0.6)
    out.append(('screenshot of the cloth with an apple and bread on it (look at it)', True, shot('cloth_items')))
    to_hand_empty()
    click_block(c, (c[0] + 0.5, Y, c[2] + 2.5))
    items = nbt(*c, 'Items')
    out.append(('an empty hand takes the last item back (the bread)', 'bread' not in items and 'apple' in items,
                items + ' | ' + mainhand()[:100]))
    mine(*c, seconds=2)
    wait_ticks(10)
    drops = cmd(f'execute if entity @e[type=item,x={c[0]},y={Y},z={c[2]},distance=..3,nbt={{Item:{{id:"minecraft:apple"}}}}]')
    out.append(('breaking the cloth drops the apple on it', 'passed' in drops.lower(), drops))
    # On a table (a raised block) the cloth hangs over its sides, corners included (`TableClothModel`).
    t = (x + 10, Y, Z + 6)
    cmd(f'setblock {t[0]} {t[1]} {t[2]} minecraft:oak_planks')
    survival_hold(CLOTH, 1)
    place_on(t[0], Y, t[2], 'up', (t[0] + 0.5, Y, t[2] + 2.5))
    out.append(('a survival player places a cloth on a table', 'white_table_cloth' in block(t[0], Y + 1, t[2]),
                block(t[0], Y + 1, t[2])))
    ctl('tp', t[0] + 2.2, Y + 1.2, t[2] + 2.2)
    ctl('look-at', t[0] + 0.5, Y + 0.6, t[2] + 0.5)
    time.sleep(0.6)
    out.append(('screenshot of the cloth draped over the table, corners closed (look at it)', True, shot('cloth_draped')))
    cmd('gamemode creative')
    return out


# --- Trains with postboxes. ---

def assemble_with_chest(x, z, station, stand):
    """T7's double-ended blaze-burner train with a chest on the carriage."""
    from ingame_checks import t7
    from ingame_checks.t3 import click_track, window, assembly_info
    from ingame_checks.t4 import open_station, glue, train_ids, train_line
    known = train_ids()
    open_station(station, stand)
    left, top = window(200, 127)
    ctl('click-at', left + 84 + 13, top + 65 + 9)
    time.sleep(0.8)
    ctl('close', check=False)
    wait_ticks(30)
    d, length, offs, text = assembly_info(station)
    if d != 'west':
        return None, f'assembly area: {d} {length} {text[-120:]}'
    zl = z + 4
    hold('create:railway_casing', 64)
    bogeys = []
    for i in (0, 4):
        tr = (x + 4 - (i + 1), Y, zl)
        click_track(tr[0], tr[2], 0, 1)
        bogeys.append((tr[0], Y + 1, tr[2]))
    missing = [b for b in bogeys if 'bogey' not in block(*b)]
    if missing:
        return None, f'bogeys missing at {missing}'
    xb, xa = bogeys[0][0], bogeys[1][0]
    cmd(f'fill {xa} {Y + 2} {zl} {xb} {Y + 2} {zl} minecraft:oak_planks')
    cmd(f'setblock {xb} {Y + 3} {zl} create:controls[facing=west]')
    cmd(f'setblock {xb - 1} {Y + 3} {zl} create:blaze_burner[blaze=smouldering,facing=north]')
    cmd(f'setblock {xa} {Y + 3} {zl} create:controls[facing=east]')
    cmd(f'setblock {xa + 1} {Y + 3} {zl} create:blaze_burner[blaze=smouldering,facing=north]')
    cmd(f'setblock {xa + 2} {Y + 3} {zl} minecraft:chest[facing=south]')
    wait_ticks(3)
    glue((xb, Y + 1, zl), (xa, Y + 3, zl), ((xa + xb) / 2 + 0.5, Y + 1, z + 8.5))
    open_station(station, stand)
    left, top = window(200, 178)
    time.sleep(0.5)
    ctl('click-at', left + 94 + 13, top + 178 - 24 + 9)
    wait_ticks(20)
    time.sleep(0.5)
    ctl('close', check=False)
    wait_ticks(5)
    new = [i for i in train_ids() if i not in known]
    if not new:
        return None, ('no new train', nbt(*station, 'LastException')[-160:])
    _, front, line = train_line(new[0])
    if front is None:
        return None, line
    return new[0], front, (xb - 1) - front[0], line


def place_postbox(station, at, out, label):
    """Right-click the station with a postbox (picks it), then place the postbox on the floor at `at`."""
    cmd('gamemode survival')
    survival_hold(POSTBOX, 1)
    ctl('tp', at[0] + 0.5, Y, at[2] + 2.5)
    time.sleep(0.4)
    ctl('look-at', station[0] + 0.5, Y + 0.9, station[2] + 0.5)
    time.sleep(0.5)
    ctl('mouse', 'right', 'click')
    wait_ticks(4)
    picked = action_bar()
    place_on(at[0], Y - 1, at[2], 'up', (at[0] + 0.5, Y, at[2] + 2.5))
    wait_ticks(6)
    target = nbt(*at, 'Target')
    ok = 'postbox' in block(*at) and 'train_station' in target
    out.append((f'{label}: right-clicking the station with a postbox picks it; placed, the postbox targets it',
                ok, f'{picked} | {block(*at)} | {target}'))
    cmd('gamemode creative')
    return ok


def set_postbox_address(p, address, out, label):
    """The postbox screen's address field. If the menu doesn't open, the address is set by block data (a click at the header with no screen open would break the block)."""
    from ingame_checks import l2
    to_hand_empty()
    l2.tp_to((p[0] + 0.5, Y, p[2] + 2.5))
    # F6: turn to the block first; `interact` alone can click with the look from before.
    ctl('look-at-block', *p, 'south')
    time.sleep(0.3)
    ctl('interact', *p, 'south')
    ctl('wait-for', 'screen', 'container', '--timeout', 5, check=False)
    time.sleep(0.8)
    opened = (ctl('state', check=False) or {}).get('screen') == 'container'
    out.append((f'{label}\'s screen opens on a click', opened, str((ctl('state', check=False) or {}).get('screen'))))
    if opened:
        left, top = (427 - 220) // 2, (240 - 190) // 2
        raw_shot(f'{label.replace(" ", "_")}_screen')
        ctl('click-at', left + 110, top - 9)
        time.sleep(0.3)
        ctl('type', address, check=False)
        time.sleep(0.3)
        raw_shot(f'{label.replace(" ", "_")}_address')
        ctl('close', check=False)
        wait_ticks(6)
    if address not in nbt(*p, 'AddressFilter'):
        cmd(f'data merge block {p[0]} {p[1]} {p[2]} {{AddressFilter:"{address}"}}')
        out.append((f'(fallback) {label}\'s address set by block data', address in nbt(*p, 'AddressFilter'),
                    nbt(*p, 'AddressFilter')))


def schedule_nbt(filt):
    wait = 'Conditions:[[{Id:"create:delay",Data:{Value:5,TimeUnit:1}}]]'
    return ('{Entries:[{Instruction:{Id:"create:package_retrieval",Data:{Text:"%s"}},%s},'
            '{Instruction:{Id:"create:package_delivery",Data:{}},%s}],Cyclic:1b}' % (filt, wait, wait))


def check_postbox_train():
    from ingame_checks import t7
    from ingame_checks.t4 import floor, lay_row, place_station, train_line, stand_at
    x, z = -4400, 4400
    zl = z + 4
    out = []
    floor(x - 32, z, x + 132, z + 12)
    lay_row(x - 30, x + 130, zl)
    wait_ticks(10)
    sa, stand_a, err = t7.place_station_facing(x, z, 'L6StA', 1)
    sb = stand_b = None
    if not err:
        sb, stand_b, err = place_station(x + 96, z, 'L6StB')
    if err:
        out.append(('two stations are placed and named', False, err))
        return out
    pa, pb = (sa[0] + 2, Y, sa[2]), (sb[0] + 2, Y, sb[2])
    if not (place_postbox(sa, pa, out, 'postbox A') and place_postbox(sb, pb, out, 'postbox B')):
        return out
    set_postbox_address(pa, 'L6PA', out, 'postbox A')
    set_postbox_address(pb, 'L6PB', out, 'postbox B')
    built = assemble_with_chest(x + 96, z, sb, stand_b)
    ok = built[0] is not None
    out.append(('a double-ended blaze-burner train with a chest is assembled at L6StB', ok, str(built)[:300]))
    if not ok:
        return out
    train, front, off, _ = built
    # A package for L6PB into postbox A (by block data).
    cmd(f'data merge block {pa[0]} {pa[1]} {pa[2]} {{Items:[{{Slot:0b,id:"create:cardboard_package_12x12",count:1,'
        f'components:{{"create:package_address":"L6PB","create:package_contents":[{{slot:0,item:{{id:"minecraft:apple",'
        f'count:5}}}}]}}}}]}}')
    wait_ticks(4)
    out.append(('postbox A holds a package for L6PB', 'L6PB' in nbt(*pa, 'Items'), nbt(*pa, 'Items')[:300]))
    cmd('clear @s create:schedule')
    cmd(f'give @s create:schedule[create:train_schedule={schedule_nbt("L6PB")}] 1')
    wait_ticks(4)
    cmd('gamemode survival')
    to_hand('create:schedule')
    bar = t7.click_blaze(math.floor(front[0] + off), zl)
    n = t7.nav_until(train, 2)
    cmd('gamemode creative')
    out.append(('a survival player hands the train the schedule "fetch L6PB, deliver"', n.get('schedule') == 2,
                f'{bar}; {n.get("text", "")[:300]}'))
    if n.get('schedule') != 2:
        return out
    n, t_a = t7.wait_for(train, lambda n: n['station'] == 'L6StA', 90)
    out.append(('fetch: the train drives to L6StA, the station whose postbox has a package for L6PB',
                t_a is not None, n.get('text', '')[:300]))
    if t_a is None:
        return out
    wait_ticks(30)
    _, f, _ = train_line(train)
    if f:
        stand_at(f[0] - 2, Y + 4, zl + 7)
        ctl('look-at', pa[0] + 0.5, Y + 0.5, pa[2] + 0.5)
        time.sleep(0.5)
        out.append(('screenshot of the train at L6StA beside postbox A (look at it)', True, shot('train_at_a')))
    left = nbt(*pa, 'Items')
    out.append(('the package left postbox A for the train', 'L6PB' not in left, left[:200]))
    # A reload on the way.
    reload_world()
    wait_ticks(20)
    n, t_b = t7.wait_for(train, lambda n: n['station'] == 'L6StB', 120)
    out.append(('deliver: through a reload, the train drives to L6StB, whose postbox is L6PB', t_b is not None,
                n.get('text', '')[:300]))
    got = ''
    for _ in range(20):
        got = nbt(*pb, 'Items')
        if 'L6PB' in got:
            break
        wait_ticks(10)
    out.append(('the package is unloaded into postbox B', 'L6PB' in got and 'apple' in got, got[:300]))
    ctl('tp', pb[0] + 0.5, Y + 1.0, pb[2] + 3.0)
    ctl('look-at', pb[0] + 0.5, Y + 0.6, pb[2] + 0.5)
    time.sleep(1.5)
    out.append(('screenshot of postbox B with its flag up (look at it)', True, shot('postbox_b_flag')))
    # Breaking postbox B in survival drops its package.
    cmd('gamemode survival')
    to_hand_empty()
    cmd('kill @e[type=item,distance=..30]')
    held = count_of('create:cardboard_package_12x12')
    # A hand takes ~3 s on a postbox (spruce planks' strength): 3 s was the edge (G2).
    mine(*pb, seconds=6)
    wait_ticks(10)
    drops = cmd(f'execute if entity @e[type=item,x={pb[0]},y={Y},z={pb[2]},distance=..3,nbt={{Item:{{id:"create:cardboard_package_12x12"}}}}]')
    # The player mines from 1.5 blocks away: the drop can be picked up before it is looked for.
    picked = count_of('create:cardboard_package_12x12') - held
    out.append(('breaking postbox B drops its package (on the ground or picked up)', 'passed' in drops.lower() or picked > 0,
                f'{block(*pb)} | {drops}; picked up {picked}'))
    cmd('gamemode creative')
    return out


CHECKS = {
    'cloth_shop': check_cloth_shop,
    'cloth_display': check_cloth_display,
    'postbox_train': check_postbox_train,
}
SMOKE = ['cloth_shop']
