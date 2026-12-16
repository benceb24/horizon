"""In-game checks of package R1 (see ingame.py; helpers in ingame_lib.py): redstone links, brass
diodes, latches, the analog lever and the redstone contact, by a player's clicks where Create has them."""
from ingame_lib import *  # noqa: F401,F403

SHOTS = Path('/home/benceb/workspaces/horizon/.local/create-95/shots/r1')


def shot(name):
    SHOTS.mkdir(parents=True, exist_ok=True)
    path = SHOTS / f'{name}.png'
    clean_shot(path)
    return path


def lit(x, y, z):
    return 'lit=true' in block(x, y, z)


def place_on_floor(item, x, z):
    """The player places `item` on the top of the floor block under (x, Y, z)."""
    hold(item, 16)
    ctl('interact', x, Y - 1, z, 'up')
    wait_ticks(2)


def set_slot(x, z, first, item):
    """The player clicks `item` into a floor link's frequency slot (Create's slots on a link facing up:
    x 8/16, y 3/16, z 5.5/16, the first one 5/16 further south)."""
    hold(item, 1)
    ctl('tp', x + 0.5, Y, z + 2.2)
    time.sleep(0.4)
    ctl('look-at', x + 0.5, Y + 3.02 / 16, z + (5.5 + (5 if first else 0)) / 16)
    time.sleep(0.4)
    ctl('mouse', 'right', 'click')
    wait_ticks(3)


def sneak_click(x, y, z, aim):
    to_hand_empty()
    # Crouch first: the eye drops 0.35, so aiming before it would hit the floor in front of the thin link.
    ctl('key', 'shift', 'down')
    time.sleep(0.5)
    ctl('look-at', *aim)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    time.sleep(0.3)
    ctl('key', 'shift', 'up')
    wait_ticks(3)


def far_link(x, z, receiver, first, last):
    """A link set by command (far away, where the player is not), with a lamp next to receivers."""
    said = [cmd(f'forceload add {x} {z}')]
    for _ in range(20):
        wait_ticks(10)
        said.append(cmd(f'setblock {x} {Y - 1} {z} minecraft:stone'))
        if 'not loaded' not in said[-1]:
            break
    nbt_ = f'{{FrequencyFirst:{{id:"{first}",count:1}},FrequencyLast:{{id:"{last}",count:1}}}}'
    said.append(cmd(f'setblock {x} {Y} {z} create:redstone_link[facing=up,receiver={str(receiver).lower()}]{nbt_}'))
    if receiver:
        said.append(cmd(f'setblock {x + 1} {Y} {z} minecraft:redstone_lamp'))
    return ' / '.join(said[:2] + said[-2:])


def check_links():
    """Two links a player places and tunes to diamond + gold carry a lever's signal to a lamp 30 blocks
    away; a pair tuned diamond + iron does not; nothing carries 260 blocks, 250 does; the network
    survives a reload; breaking the transmitter turns the lamp off."""
    x, z = 1000, 0
    arena(x, z)
    cmd(f'fill {x + 16} {Y - 1} {z} {x + 34} {Y - 1} {z + 6} minecraft:stone')
    cmd(f'fill {x + 16} {Y} {z} {x + 34} {Y + 4} {z + 6} minecraft:air')
    tx, rx, mx = (x + 2, z + 2), (x + 32, z + 2), (x + 26, z + 2)
    out = []
    for at in (tx, rx, mx):
        ctl('tp', at[0] + 0.5, Y, at[1] + 2.5)
        time.sleep(0.6)
        place_on_floor('create:redstone_link', *at)
    placed = block(tx[0], Y, tx[1])
    out.append(('a player places a link on the floor (facing up, a transmitter)',
                'redstone_link' in placed and 'facing=up' in placed and 'receiver=false' in placed, placed))
    for at, last in ((tx, 'minecraft:gold_ingot'), (rx, 'minecraft:gold_ingot'), (mx, 'minecraft:iron_ingot')):
        set_slot(*at, True, 'minecraft:diamond')
        set_slot(*at, False, last)
    data = nbt(*rx[:1], Y, rx[1])
    out.append(('clicking items into the two slots sets the frequency (FrequencyFirst diamond, FrequencyLast gold)',
                'FrequencyFirst' in data and 'diamond' in data.split('FrequencyLast')[0]
                and 'gold_ingot' in data.split('FrequencyLast')[-1], data[:220]))
    for at in (rx, mx):
        ctl('tp', at[0] + 0.5, Y, at[1] + 2.2)
        time.sleep(0.5)
        cmd(f'setblock {at[0] + 1} {Y} {at[1]} minecraft:redstone_lamp')
        sneak_click(at[0], Y, at[1], (at[0] + 0.5, Y + 0.18, at[1] + 0.85))
    out.append(('a sneak-click with an empty hand makes it a receiver',
                'receiver=true' in block(rx[0], Y, rx[1]), block(rx[0], Y, rx[1])))
    # Probe: does a sneaking empty hand flip a vanilla lever here (it does in vanilla)?
    cmd(f'setblock {x + 8} {Y} {z + 8} minecraft:lever[face=floor,facing=north]')
    ctl('tp', x + 8.5, Y, z + 10.2)
    time.sleep(0.5)
    sneak_click(x + 8, Y, z + 8, (x + 8.5, Y + 0.3, z + 8.5))
    out.append(('(probe) a sneaking empty hand flips a vanilla lever', True, block(x + 8, Y, z + 8)))
    # Create's wrench swaps the mode too (`onWrenched`): the rest of the check goes on with it.
    for at in (rx, mx):
        if 'receiver=true' not in block(at[0], Y, at[1]):
            hold('create:wrench', 1)
            ctl('tp', at[0] + 0.5, Y, at[1] + 2.2)
            time.sleep(0.5)
            ctl('look-at', at[0] + 0.5, Y + 0.18, at[1] + 0.85)
            time.sleep(0.3)
            ctl('mouse', 'right', 'click')
            wait_ticks(3)
    out.append(('a wrench click makes it a receiver', 'receiver=true' in block(rx[0], Y, rx[1]),
                block(rx[0], Y, rx[1])))
    # Far receivers, same frequency: 250 blocks carries, 260 does not.
    said250 = far_link(tx[0] + 250, tx[1], True, 'minecraft:diamond', 'minecraft:gold_ingot')
    said260 = far_link(tx[0] + 260, tx[1], True, 'minecraft:diamond', 'minecraft:gold_ingot')
    cmd(f'setblock {tx[0] - 1} {Y} {tx[1]} minecraft:lever[face=floor,facing=north]')
    ctl('tp', tx[0] - 0.5, Y, tx[1] + 2.5)
    time.sleep(0.5)
    flip_lever(tx[0] - 1, Y, tx[1])
    wait_ticks(6)
    out.append(('a lever flipped by the player powers the transmitter',
                'powered=true' in block(tx[0], Y, tx[1]), block(tx[0], Y, tx[1])))
    out.append(('the lamp beside the receiver 30 blocks away lights', lit(rx[0] + 1, Y, rx[1]),
                block(rx[0] + 1, Y, rx[1])))
    out.append(('the receiver tuned diamond + iron stays dark', not lit(mx[0] + 1, Y, mx[1]),
                block(mx[0] + 1, Y, mx[1])))
    far = [cmd(f'execute if block {tx[0] + d} {Y} {tx[1]} minecraft:redstone_lamp[lit=true]') for d in (251, 261)]
    out.append(('a receiver 250 blocks away lights its lamp', 'passed' in far[0].lower(), f'{far[0]} | {said250}'))
    out.append(('a receiver 260 blocks away does not', 'failed' in far[1].lower() and 'redstone_link' in nbt(tx[0] + 260, Y, tx[1]),
                f'{far[1]} | {said260}'))
    ctl('tp', rx[0] + 0.5, Y + 1, rx[1] + 4.5)
    ctl('look-at', rx[0] + 1, Y, rx[1] + 0.5)
    time.sleep(1.5)
    s1 = shot('link_receiver_lit')
    ctl('tp', tx[0] + 0.5, Y + 1, tx[1] + 3)
    ctl('look-at', tx[0] + 0.5, Y, tx[1] + 0.5)
    time.sleep(1)
    s2 = shot('link_transmitter_items')
    reload_world()
    wait_ticks(10)
    out.append(('after a reload the lamp is still lit', lit(rx[0] + 1, Y, rx[1]), block(rx[0] + 1, Y, rx[1])))
    data = nbt(rx[0], Y, rx[1])
    out.append(('after a reload the receiver keeps its frequency', 'gold_ingot' in data, data[:200]))
    ctl('tp', tx[0] - 0.5, Y, tx[1] + 2.5)
    time.sleep(0.5)
    flip_lever(tx[0] - 1, Y, tx[1])
    wait_ticks(10)
    out.append(('the lever off turns the lamp off after the reload', not lit(rx[0] + 1, Y, rx[1]),
                block(rx[0] + 1, Y, rx[1])))
    flip_lever(tx[0] - 1, Y, tx[1])
    wait_ticks(8)
    on = lit(rx[0] + 1, Y, rx[1])
    mine(tx[0], Y, tx[1])
    wait_ticks(10)
    out.append(('breaking the transmitter while it sends turns the lamp off', on and not lit(rx[0] + 1, Y, rx[1]),
                f'on before: {on}; {block(tx[0], Y, tx[1])}'))
    out.append(('screenshots (look at them: lamp lit, items in the slots)', s1.exists() and s2.exists(), f'{s1} {s2}'))
    return out


def step(n=1):
    cmd(f'tick step {n}')
    time.sleep(0.15)


def trace(pos, prop, n):
    """`prop` of the block at `pos` after each of `n` single ticks (the game frozen)."""
    seen = []
    for _ in range(n):
        step()
        seen.append(f'{prop}=true' in block(*pos))
    return seen


def check_diodes():
    """Each brass diode follows the interval on its value box: a timer pulses every interval, an
    extender holds a 1-tick input for the interval, a repeater answers a held input after it; latches
    hold (toggle latch flips per rising edge, powered latch sets and resets)."""
    x, z = 1100, 0
    arena(x, z)
    out = []
    cmd('tick freeze')
    try:
        # Facing north: input from the north (z - 1), output to the south.
        t = (x + 2, Y, z + 4)
        cmd(f'setblock {t[0]} {Y} {t[2]} create:pulse_timer[facing=north]{{ScrollValue:10}}')
        seen = trace(t, 'powering', 45)
        rises = [i for i in range(1, len(seen)) if seen[i] and not seen[i - 1]]
        # The first pulse comes from wherever the counter stood when placed; the period after it.
        gaps = [b - a for a, b in zip(rises[1:], rises[2:])]
        out.append(('a pulse timer set to 10 ticks pulses every 10 ticks', bool(gaps) and all(g == 10 for g in gaps),
                    f'rises at {rises}'))
        e = (x + 5, Y, z + 4)
        cmd(f'setblock {e[0]} {Y} {e[2]} create:pulse_extender[facing=north]{{ScrollValue:10}}')
        step(5)
        cmd(f'setblock {e[0]} {Y} {e[2] - 1} minecraft:redstone_block')
        step()
        cmd(f'setblock {e[0]} {Y} {e[2] - 1} minecraft:air')
        seen = trace(e, 'powering', 25)
        out.append(('a pulse extender set to 10 holds a short input for about 10 ticks', 9 <= sum(seen) <= 12,
                    f'on for {sum(seen)} ticks: {"".join("1" if s else "0" for s in seen)}'))
        r = (x + 8, Y, z + 4)
        cmd(f'setblock {r[0]} {Y} {r[2]} create:pulse_repeater[facing=north]{{ScrollValue:10}}')
        step(5)
        cmd(f'setblock {r[0]} {Y} {r[2] - 1} minecraft:redstone_block')
        seen = trace(r, 'powering', 25)
        first = seen.index(True) + 1 if True in seen else None
        out.append(('a pulse repeater set to 10 answers a held input after about 10 ticks, briefly',
                    first is not None and 9 <= first <= 13 and sum(seen) <= 3,
                    f'first at {first}: {"".join("1" if s else "0" for s in seen)}'))
        cmd('tick unfreeze')
        # Latches, by player clicks and a button.
        tl = (x + 11, Y, z + 4)
        cmd(f'setblock {tl[0]} {Y} {tl[2]} create:powered_toggle_latch[facing=north]')
        cmd(f'setblock {tl[0]} {Y} {tl[2] + 1} minecraft:redstone_lamp')
        wait_ticks(4)

        def pulse():
            cmd(f'setblock {tl[0]} {Y} {tl[2] - 1} minecraft:redstone_block')
            wait_ticks(6)
            cmd(f'setblock {tl[0]} {Y} {tl[2] - 1} minecraft:air')
            wait_ticks(20)

        pulse()
        a = block(*tl)
        out.append(('a pulse from behind toggles the toggle latch on, and it holds after the pulse',
                    'powering=true' in a and lit(tl[0], Y, tl[2] + 1), a))
        pulse()
        b = block(*tl)
        out.append(('a second pulse toggles it off', 'powering=false' in b and not lit(tl[0], Y, tl[2] + 1), b))
        ctl('tp', tl[0] + 2.5, Y, tl[2] + 0.5)
        time.sleep(0.5)
        to_hand_empty()
        ctl('look-at', tl[0] + 0.6, Y + 0.1, tl[2] + 0.5)
        time.sleep(0.3)
        ctl('mouse', 'right', 'click')
        wait_ticks(4)
        c = block(*tl)
        out.append(('an empty-hand click toggles the latch by hand', 'powering=true' in c, c))
        pl = (x + 14, Y, z + 4)
        cmd(f'setblock {pl[0]} {Y} {pl[2]} create:powered_latch[facing=north]')
        cmd(f'setblock {pl[0]} {Y} {pl[2] + 1} minecraft:redstone_lamp')
        cmd(f'setblock {pl[0]} {Y} {pl[2] - 1} minecraft:redstone_block')
        wait_ticks(4)
        cmd(f'setblock {pl[0]} {Y} {pl[2] - 1} minecraft:air')
        wait_ticks(10)
        d = block(*pl)
        out.append(('a powered latch set by a pulse from behind stays on', 'powering=true' in d
                    and lit(pl[0], Y, pl[2] + 1), d))
        cmd(f'setblock {pl[0] - 1} {Y} {pl[2]} minecraft:redstone_block')
        wait_ticks(4)
        cmd(f'setblock {pl[0] - 1} {Y} {pl[2]} minecraft:air')
        wait_ticks(10)
        e2 = block(*pl)
        out.append(('a pulse from the side resets it, and it stays off', 'powering=false' in e2, e2))
        ctl('tp', x + 8, Y + 2, z + 8.5)
        ctl('look-at', x + 8, Y, z + 4.5)
        time.sleep(1)
        s = shot('diodes_latches')
        out.append(('screenshot (look at it: diodes, latches, lit lamp)', s.exists(), str(s)))
    finally:
        cmd('tick unfreeze')
    return out


def check_analog_lever():
    """A player places an analog lever and clicks it: each click raises it by one (a sneak-click lowers
    it), the comparator-free wire beside it shows the strength, 0 to 15."""
    x, z = 1200, 0
    arena(x, z)
    lv = (x + 4, Y, z + 4)
    ctl('tp', lv[0] + 0.5, Y, lv[2] + 2.5)
    time.sleep(0.6)
    place_on_floor('create:analog_lever', lv[0], lv[2])
    placed = block(*lv)
    out = [('a player places an analog lever on the floor', 'analog_lever' in placed and 'face=floor' in placed, placed)]
    cmd(f'setblock {lv[0] + 1} {Y} {lv[2]} minecraft:redstone_wire')
    to_hand_empty()
    ctl('look-at', lv[0] + 0.5, Y + 0.15, lv[2] + 0.5)
    time.sleep(0.3)
    for _ in range(7):
        ctl('mouse', 'right', 'click')
        time.sleep(0.25)
    wait_ticks(20)
    wire = block(lv[0] + 1, Y, lv[2])
    state = nbt(*lv, 'State')
    out.append(('seven clicks set strength 7 (State 7, wire power 7)', 'power=7' in wire and '7' in state,
                f'{state} | {wire}'))
    for _ in range(12):
        ctl('mouse', 'right', 'click')
        time.sleep(0.2)
    wait_ticks(20)
    wire = block(lv[0] + 1, Y, lv[2])
    out.append(('more clicks stop at 15', 'power=15' in wire, wire))
    # Aim again once crouched: the eye drops 0.35, so the old aim would hit the floor in front
    # (the same check bug E1 found for R1-2).
    ctl('key', 'shift', 'down')
    time.sleep(0.6)
    ctl('look-at', lv[0] + 0.5, Y + 0.15, lv[2] + 0.5)
    time.sleep(0.3)
    for _ in range(15):
        ctl('mouse', 'right', 'click')
        time.sleep(0.2)
    ctl('key', 'shift', 'up')
    wait_ticks(20)
    wire = block(lv[0] + 1, Y, lv[2])
    out.append(('sneak-clicks lower it to 0', 'power=0' in wire, wire))
    before = block(lv[0] + 1, Y, lv[2])
    level_before = before.split('power=')[1].split(',')[0]
    reload_world()
    wait_ticks(10)
    wire = block(lv[0] + 1, Y, lv[2])
    out.append((f'after a reload it still gives {level_before}', f'power={level_before},' in wire, wire))
    ctl('tp', lv[0] + 0.5, Y + 1, lv[2] + 2)
    ctl('look-at', lv[0] + 0.5, Y, lv[2] + 0.5)
    time.sleep(1.5)
    s = shot('analog_lever')
    ctl('tp', lv[0] + 2.5, Y, lv[2] + 0.5)
    ctl('look-at', lv[0] + 0.5, Y + 0.3, lv[2] + 0.5)
    time.sleep(1.5)
    side = shot('analog_lever_side')
    out.append(('screenshots (look at them: handle tilted by strength, red indicator)', s.exists() and side.exists(),
                f'{s} {side}'))
    return out


def check_contact():
    """Two redstone contacts facing each other power; a piston pushing one past the other fires the
    fixed one as the moving one passes (and it goes off after)."""
    x, z = 1300, 0
    arena(x, z)
    a = (x + 4, Y, z + 4)
    # The lamp first: a lamp set by command next to a powered block stays dark until an update (vanilla).
    cmd(f'setblock {a[0]} {Y + 1} {a[2]} minecraft:redstone_lamp')
    cmd(f'setblock {a[0]} {Y} {a[2]} create:redstone_contact[facing=east]')
    cmd(f'setblock {a[0] + 1} {Y} {a[2]} create:redstone_contact[facing=west]')
    wait_ticks(6)
    pair = block(*a)
    out = [('two contacts facing each other are powered', 'powered=true' in pair and lit(a[0], Y + 1, a[2]), pair)]
    cmd(f'setblock {a[0] + 1} {Y} {a[2]} minecraft:air')
    wait_ticks(6)
    alone = block(*a)
    out.append(('alone it goes off', 'powered=false' in alone, alone))
    # A sticky piston pushes a west-facing contact north past the fixed one; it facing west at x+5 passes
    # in front of the fixed contact at x+4 facing east.
    p = (a[0] + 1, Y, a[2] + 2)
    cmd(f'setblock {p[0]} {Y} {p[2]} minecraft:sticky_piston[facing=north]')
    cmd(f'setblock {p[0]} {Y} {p[2] - 1} create:redstone_contact[facing=west]')
    wait_ticks(6)
    lever = (p[0] + 1, Y, p[2])
    cmd(f'setblock {lever[0]} {Y} {lever[2]} minecraft:lever[face=floor,facing=north]')
    ctl('tp', lever[0] + 0.5, Y, lever[2] + 2.5)
    time.sleep(0.5)
    flip_lever(*lever)
    wait_ticks(8)
    now = block(*a)
    out.append(('a piston pushing a contact in front of the fixed one powers it',
                'powered=true' in now, f'{now} | moved: {block(a[0] + 1, Y, a[2])}'))
    flip_lever(*lever)
    wait_ticks(8)
    back = block(*a)
    out.append(('pulled back, the fixed contact goes off', 'powered=false' in back, back))
    return out


CHECKS = {'r1_links': check_links, 'r1_diodes': check_diodes, 'r1_analog_lever': check_analog_lever,
          'r1_contact': check_contact}
SMOKE = ['r1_links']
