"""In-game checks of package L5: the factory gauge (see ingame.py; helpers in ingame_lib.py).

A survival player tunes gauges from a stock link and hangs them up with real clicks:

- `gauge_restock`: an untuned gauge refuses to go up; a tuned one on a packager is a restocker. The
  player clicks iron onto its panel, holds use on it to pick a target of 10 on the value board, opens
  its screen and types the address. The network's packager then sends 10 iron to that address and the
  gauge counts them as promised (no second order). The world is reloaded with the promise open; the
  delivery (put in by command: no frogports here) settles it and the gauge reads satisfied; taking
  items out makes it order the difference.
- `gauge_recipe`: four gauges on one wall block (iron, stick and two spare panels), an iron-shovel
  gauge on the next block. From the shovel gauge's screen the player connects the iron and stick
  panels as inputs (clicking them in connection mode), turns on the crafting recipe the screen found,
  types an address and sets a target of 1: the packager sends 1 iron and 2 sticks with the recipe to
  that address, and the shovel gauge counts 1 shovel promised. Breaking one of the four panels takes
  only that one (and drops a gauge).

Everything happens at x 1500..1640, z 8000 (L4 uses z 7600). Screenshots go to .local/create-95/shots/l5
(CREATE_SHOTS overrides): look at them.
"""
import math
import os
import re
import time
from pathlib import Path

from ingame_lib import *  # noqa: F401,F403
from ingame_checks import l3

SHOTS = Path(os.environ.get('CREATE_SHOTS', '/home/benceb/workspaces/horizon/.local/create-95/shots/l5'))
GAUGE = 'create:factory_gauge'
Z = 8000
SLOTS = {'top_left': (1, 1), 'top_right': (0, 1), 'bottom_left': (1, 0), 'bottom_right': (0, 0)}

# The gauge's screens at GUI scale 3 (427 x 240), centred.
GW = 200


def panel_origin(restocker):
    h = (40 if restocker else 96) + 64
    return (427 - GW) // 2, (240 - h) // 2, h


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


# --- Geometry (FactoryPanelBlock.getXRot/getYRot, FactoryPanelSlotPositioning). ---

def _rot(v, deg, axis):
    a = math.radians(deg)
    s, c = math.sin(a), math.cos(a)
    x, y, z = v
    if axis == 'x':
        return [x, y * c - z * s, z * c + y * s]
    return [x * c + z * s, y, z * c - x * s]


def _rc(v, deg, axis):
    r = _rot([v[0] - 0.5, v[1] - 0.5, v[2] - 0.5], deg, axis)
    return [r[0] + 0.5, r[1] + 0.5, r[2] + 0.5]


def orientation(pos):
    st = block(*pos)
    face = re.search(r'face=(\w+)', st)
    facing = re.search(r'facing=(\w+)', st)
    return (face.group(1) if face else 'floor', facing.group(1) if facing else 'south')


def slot_point(pos, slot, lift=0.0):
    """The world point of a panel's centre (lifted off the plate by `lift`)."""
    face, facing = orientation(pos)
    xrot = {'ceiling': 90, 'floor': -90}.get(face, 0)
    yrot = {'south': 0, 'west': -90, 'north': 180, 'east': -270}[facing] + (180 if face == 'ceiling' else 0)
    sx, sy = SLOTS[slot]
    v = [0.25 + sx * 0.5, 0.09375 + lift, 0.25 + sy * 0.5]
    v = _rc(v, 180, 'y')
    v = _rc(v, xrot + 90, 'x')
    v = _rc(v, yrot, 'y')
    return [pos[i] + v[i] for i in range(3)]


def active_slots(pos):
    data = nbt(*pos)
    return [s for s in SLOTS if re.search(rf'\b{s}: \{{', data)]


def panel(pos, slot, key=''):
    return nbt(*pos, f'{slot}{"." + key if key else ""}')


def num(text):
    m = re.search(r'(-?\d+)', text.split(':', 1)[-1] if ':' in text else text)
    return int(m.group(1)) if m else None


def aim(pos, slot, stand):
    ctl('tp', *stand)
    time.sleep(0.4)
    ctl('look-at', *slot_point(pos, slot, 0.02))
    time.sleep(0.3)


def click_panel(pos, slot, stand):
    aim(pos, slot, stand)
    ctl('mouse', 'right', 'click')
    wait_ticks(4)


def set_target(pos, slot, stand, dx, row0=True):
    """Holds use on the panel and lets go `dx` GUI pixels right of where the board opened (in the
    items row when `row0`: the board opens on the stacks row of a new panel)."""
    to_hand_empty()
    aim(pos, slot, stand)
    ctl('mouse', 'right', 'down')
    ctl('wait-for', 'screen', 'create', check=False)
    time.sleep(1.0)
    path = raw_shot(f'board_{slot}')
    ctl('click-at', 213.3 + dx, 120 - (11 if row0 else 0), 'right', check=False)
    ctl('mouse', 'right', 'up', check=False)
    wait_ticks(6)
    ctl('close', check=False)
    return path


def open_screen(pos, slot, stand):
    to_hand_empty()
    click_panel(pos, slot, stand)
    time.sleep(0.8)
    return ctl('status').get('screen')


def tuned_gauges(link, n):
    """`n` gauges in the hand, tuned by clicking the stock link."""
    l3.survival_hold(GAUGE, n)
    l3.click_block(link, (link[0] + 0.5, Y, link[2] + 2.5))
    return l3.mainhand()


def iron_line(x, items):
    """Chest + packager (player placed) + a stock link hung on it in survival: the network."""
    pa = l3.build_line(x, Z + 4, items)
    cmd('gamemode survival')
    l3.survival_hold(l3.LINK)
    link = l3.hang_link(pa, (pa[0] + 0.5, Y, pa[2] + 2.5))
    wait_ticks(25)
    return pa, link


def check_gauge_restock():
    x = 1500
    l3.arena(x, Z)
    out = []
    pa, link = iron_line(x + 4, '[{Slot:0b,id:"minecraft:iron_ingot",count:64}]')
    fa = l3.freq_value(l3.freq(*link))
    out.append(('the network has a stock link', fa is not None, l3.freq(*link)))
    # The restocked packager on its own chest (empty).
    cmd('gamemode creative')
    pr = l3.build_line(x + 10, Z + 4, '')
    cmd('gamemode survival')
    g = (pr[0], Y + 1, pr[2])
    stand = (pr[0] + 0.5, Y, pr[2] + 2.5)
    # An untuned gauge refuses.
    l3.survival_hold(GAUGE, 1)
    l3.place_on(*pr, 'up', stand)
    out.append(('an untuned gauge is not placed', GAUGE not in block(*g), block(*g)))
    out.append(('the action bar says to tune it first', 'tune' in action_bar().lower(), action_bar()))
    held = tuned_gauges(link, 1)
    out.append(('clicking the stock link with a gauge tunes it', fa is not None and all(v in held for v in fa), held[:200]))
    l3.place_on(*pr, 'up', stand)
    st = block(*g)
    out.append(('the tuned gauge goes on the packager (face=floor)', GAUGE in st and 'face=floor' in st, st))
    slots = active_slots(g)
    out.append(('it has one panel', len(slots) == 1, str(slots)))
    if len(slots) != 1:
        return out
    s = slots[0]
    out.append(('the panel is on the stock link\'s network', fa is not None and all(v in panel(g, s, 'Freq') for v in fa),
                panel(g, s, 'Freq')))
    wait_ticks(25)
    out.append(('a gauge on a packager is a restocker', '1b' in nbt(*g, 'Restocker'), nbt(*g, 'Restocker')))
    # The item to watch: iron clicked onto the panel.
    l3.survival_hold('minecraft:iron_ingot', 1)
    click_panel(g, s, stand)
    out.append(('clicking iron onto the panel sets it as the panel\'s item', 'iron_ingot' in panel(g, s, 'Filter'),
                panel(g, s, 'Filter')))
    out.append(('the player keeps the iron', 'iron_ingot' in l3.mainhand(), l3.mainhand()[:120]))
    # The target: 10 items on the value board.
    board = set_target(g, s, stand, 24)
    amount, upto = panel(g, s, 'FilterAmount'), panel(g, s, 'UpTo')
    out.append(('holding use on the panel and picking 10 items on the board sets the target', num(amount) == 10 and '1b' in upto,
                f'{amount} {upto} board: {board}'))
    # The address in its screen.
    screen = open_screen(g, s, stand)
    out.append(('a click with an empty hand opens the gauge screen', screen not in (None, 'playing'), str(screen)))
    left, top, h = panel_origin(True)
    ctl('click-at', left + 36 + 40, top + h - 51 + 5)
    ctl('type', 'R')
    time.sleep(0.4)
    out.append(('screenshot of the restocker screen (look at it: iron, address R)', True, raw_shot('restock_screen')))
    ctl('click-at', left + GW - 33 + 9, top + h - 25 + 9)
    time.sleep(1.0)
    out.append(('closing it saves the address', '"R"' in panel(g, s, 'RecipeAddress'), panel(g, s, 'RecipeAddress')))
    # The order (the request timer is 100 ticks).
    wait_ticks(130)
    sent = l3.packages(*pa)
    out.append(('the network\'s packager sends 10 iron to R', l3.count_in(sent, 'iron_ingot') == 10 and '"R"' in sent, sent[:300]))
    out.append(('the gauge counts them promised', num(panel(g, s, 'LastPromised')) == 10, panel(g, s, 'LastPromised')))
    ctl('tp', g[0] + 0.5, Y + 1.6, g[2] + 2.2)
    ctl('look-at', g[0] + 0.5, Y + 1.1, g[2] + 0.5)
    time.sleep(0.5)
    out.append(('screenshot of the restocker gauge on the packager (look at it)', True, shot('restocker')))
    # A reload with the promise open: no second order.
    reload_world()
    wait_ticks(140)
    sent = l3.packages(*pa)
    out.append(('after a reload the promise holds (still one order of 10)', l3.count_in(sent, 'iron_ingot') == 10,
                f"{panel(g, s, 'LastPromised')} {sent[:200]}"))
    # The delivery: 10 iron into the restocked chest.
    l3.clear_packager(*pa)
    cmd(f'item replace block {pr[0]} {Y} {pr[2] - 1} container.0 with minecraft:iron_ingot 10')
    wait_ticks(30)
    out.append(('the delivered iron settles the promise and the gauge is satisfied',
                '1b' in panel(g, s, 'Satisfied') and num(panel(g, s, 'LastPromised')) == 0 and num(panel(g, s, 'LastLevel')) == 10,
                f"{panel(g, s, 'Satisfied')} {panel(g, s, 'LastPromised')} {panel(g, s, 'LastLevel')}"))
    # Taking 6 out: it orders 6.
    cmd(f'item replace block {pr[0]} {Y} {pr[2] - 1} container.0 with minecraft:iron_ingot 4')
    wait_ticks(130)
    sent = l3.packages(*pa)
    out.append(('down to 4, it orders the missing 6', l3.count_in(sent, 'iron_ingot') == 6, sent[:300]))
    cmd('gamemode creative')
    return out


def check_gauge_recipe():
    x = 1570
    l3.arena(x, Z)
    out = []
    pa, link = iron_line(x + 2, '[{Slot:0b,id:"minecraft:iron_ingot",count:20},{Slot:1b,id:"minecraft:stick",count:20}]')
    fa = l3.freq_value(l3.freq(*link))
    cmd(f'fill {x + 6} {Y} {Z + 10} {x + 10} {Y + 2} {Z + 10} minecraft:stone')
    w1, w2 = (x + 7, Y + 1, Z + 10), (x + 9, Y + 1, Z + 10)
    g1, g2 = (w1[0], w1[1], w1[2] + 1), (w2[0], w2[1], w2[2] + 1)
    stand1 = (g1[0] + 0.5, Y, g1[2] + 2.0)
    stand2 = (g2[0] + 0.5, Y, g2[2] + 2.0)
    held = tuned_gauges(link, 5)
    out.append(('five gauges tuned from the stock link', fa is not None and all(v in held for v in fa), held[:120]))
    l3.place_on(*w1, 'south', stand1)
    st = block(*g1)
    out.append(('a gauge goes on the wall (face=wall, facing=south)', GAUGE in st and 'face=wall' in st and 'facing=south' in st, st))
    for s in SLOTS:
        if s not in active_slots(g1):
            click_panel(g1, s, stand1)
    slots = active_slots(g1)
    out.append(('clicking its empty spots with tuned gauges adds three more panels (four on one block)', len(slots) == 4, str(slots)))
    out.append(('each panel used a gauge from the hand', l3.mainhand().count('factory_gauge') >= 1 and count_of(GAUGE) == 1,
                f'{count_of(GAUGE)} left'))
    l3.place_on(*w2, 'south', stand2)
    out_slots = active_slots(g2)
    out.append(('the fifth gauge goes on the next wall block', len(out_slots) == 1, str(out_slots)))
    if len(slots) != 4 or len(out_slots) != 1:
        return out
    p_iron, p_stick, p_spare = slots[0], slots[1], slots[3]
    p_out = out_slots[0]
    for pos, s, item, stand in ((g1, p_iron, 'minecraft:iron_ingot', stand1), (g1, p_stick, 'minecraft:stick', stand1),
                                (g2, p_out, 'minecraft:iron_shovel', stand2)):
        l3.survival_hold(item, 1)
        click_panel(pos, s, stand)
    out.append(('the panels watch iron, sticks and iron shovels',
                'iron_ingot' in panel(g1, p_iron, 'Filter') and 'stick' in panel(g1, p_stick, 'Filter')
                and 'iron_shovel' in panel(g2, p_out, 'Filter'),
                f"{panel(g1, p_iron, 'Filter')} {panel(g1, p_stick, 'Filter')} {panel(g2, p_out, 'Filter')}"))
    wait_ticks(10)
    out.append(('the iron panel shows the network\'s 20 iron', num(panel(g1, p_iron, 'LastLevel')) == 20,
                panel(g1, p_iron, 'LastLevel')))
    # Connect the inputs from the shovel gauge's screen.
    left, top, h = panel_origin(False)
    for src in (p_iron, p_stick):
        open_screen(g2, p_out, stand2)
        ctl('click-at', left + 31 + 9, top + 47 + 9)
        time.sleep(0.6)
        bar = action_bar()
        to_hand_empty()
        click_panel(g1, src, stand1)
        bar2 = action_bar()
        out.append((f'"new input" then a click on the {src} panel connects it (the action bar names both items)',
                    'Now using' in bar2 and ('Iron' in bar2 or 'Stick' in bar2) and 'Shovel' in bar2,
                    f'{bar} -> {bar2}'))
        wait_ticks(4)
    tb = panel(g2, p_out, 'TargetedBy')
    out.append(('the shovel panel has both inputs', tb.count('position') == 2, tb[:300]))
    out.append(('the iron panel knows it feeds the shovel panel', 'pos' in panel(g1, p_iron, 'Targeting'), panel(g1, p_iron, 'Targeting')))
    # Crafting on, the address, the target.
    open_screen(g2, p_out, stand2)
    time.sleep(0.4)
    out.append(('screenshot of the recipe gauge screen before (look at it: two inputs, a 3x3 button)', True,
                raw_shot('recipe_screen')))
    ctl('click-at', left + 31 + 9, top + 27 + 9)
    time.sleep(0.4)
    ctl('click-at', left + 36 + 40, top + h - 51 + 5)
    ctl('type', 'Crafter')
    time.sleep(0.4)
    out.append(('screenshot with crafting on (look at it: the shovel recipe grid)', True, raw_shot('recipe_screen_crafting')))
    ctl('click-at', left + GW - 33 + 9, top + h - 25 + 9)
    time.sleep(1.0)
    craft = panel(g2, p_out, 'Craft')
    out.append(('the recipe is saved (iron and two sticks in the grid)', craft.count('iron_ingot') == 1 and craft.count('stick') == 2,
                craft[:300]))
    out.append(('and the address', 'Crafter' in panel(g2, p_out, 'RecipeAddress'), panel(g2, p_out, 'RecipeAddress')))
    set_target(g2, p_out, stand2, 5)
    out.append(('the board sets a target of 1', num(panel(g2, p_out, 'FilterAmount')) == 1, panel(g2, p_out, 'FilterAmount')))
    wait_ticks(130)
    sent = l3.packages(*pa)
    out.append(('the packager sends 1 iron and 2 sticks to Crafter', l3.count_in(sent, 'iron_ingot') == 1
                and l3.count_in(sent, 'stick') == 2 and 'Crafter' in sent, sent[:400]))
    out.append(('the package carries the recipe (an order context with a craft)', 'ordered_crafts: [{' in sent, sent[:600]))
    out.append(('the shovel panel counts 1 shovel promised', num(panel(g2, p_out, 'LastPromised')) == 1,
                panel(g2, p_out, 'LastPromised')))
    ctl('tp', x + 8.5, Y + 1, Z + 13.5)
    ctl('look-at', x + 8.5, Y + 1.5, Z + 10.9)
    time.sleep(0.5)
    out.append(('screenshot of the gauges and their paths (look at it)', True, shot('recipe_gauges')))
    # Breaking one of the four panels.
    cmd('clear @s')
    cmd('item replace entity @s hotbar.0 with minecraft:iron_pickaxe')
    ctl('select', 1)
    aim(g1, p_spare, stand1)
    ctl('mouse', 'left', 'down')
    for _ in range(12):
        time.sleep(0.5)
        if p_spare not in active_slots(g1):
            break
    ctl('mouse', 'left', 'up')
    wait_ticks(10)
    left_slots = active_slots(g1)
    out.append(('breaking one panel takes only that one', GAUGE in block(*g1) and len(left_slots) == 3 and p_spare not in left_slots,
                str(left_slots)))
    drops = cmd(f'execute if entity @e[type=item,x={g1[0]},y={g1[1]},z={g1[2]},distance=..3,nbt={{Item:{{id:"{GAUGE}"}}}}]')
    out.append(('and drops a gauge', 'passed' in drops.lower() or count_of(GAUGE) >= 1, drops))
    cmd('gamemode creative')
    return out


CHECKS = {
    'gauge_restock': check_gauge_restock,
    'gauge_recipe': check_gauge_recipe,
}
SMOKE = ['gauge_restock']
