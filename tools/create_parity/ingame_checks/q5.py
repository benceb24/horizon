"""In-game checks of package Q5 (PLAN-Q.md): carried train controls take every click, schedules stack
and one is used at the handover, carriages load and unload through portable storage interfaces, coal
in a carried chest raises the top speed, Escape lets go of the controls.

Area: x 0-2000, z 24000. Trains are built as T4's and T7's checks build them. Screenshots go to
.local/create-95/shots/q5 (CREATE_SHOTS overrides): look at them.
"""
import math
import os
import time
from pathlib import Path

from ingame_lib import *  # noqa: F401,F403
from ingame_checks import t4
from ingame_checks import t5
from ingame_checks import t7

SHOTS = Path(os.environ.get('CREATE_SHOTS', '/home/benceb/workspaces/horizon/.local/create-95/shots/q5'))
Z = 24000


def shot(name, hud=False):
    SHOTS.mkdir(parents=True, exist_ok=True)
    path = SHOTS / f'{name}.png'
    if hud:
        ctl('screenshot', str(path))
    else:
        clean_shot(path)
    return str(path)


def click_controls(controls, want='Now controlling'):
    """One empty-hand right-click on the carried controls; the action bar once it shows `want`
    (at most 2 s; no second click)."""
    ctl('look-at', controls[0] + 0.5, controls[1] + 0.4, controls[2] + 0.5)
    wait_ticks(2)
    ctl('mouse', 'right', 'click')
    wait_ticks(2)
    return t5.bar_showing(want)


def train_with_chest(x, z, name, east):
    """T4's one-carriage train (controls at its west end, facing west) with a chest in the middle of
    the carriage, on a track from x-20 to x+east. Returns (station, front, train id) or an error."""
    orig = t4.glue

    def glue_with_chest(a, b, stand_at):
        # The carriage runs from its fence at x+3 (a) to its controls at x-1: the chest goes between.
        cmd(f'setblock {x + 1} {Y + 3} {z + 4} minecraft:chest[facing=south]')
        return orig(a, b, stand_at)

    t4.glue = glue_with_chest
    try:
        station, built = t4.build_train(x, z, name, carriages=1, west=20, east=east)
    finally:
        t4.glue = orig
    if isinstance(built, str) or built[0] is None:
        return str(built)[:300]
    return station, built[0], built[1]


def check_controls_clicks():
    """20 right-clicks in a row on carried controls: each one takes control or lets go, in turn."""
    x, z = 200, Z
    out = []
    station, built = t4.build_train(x, z, 'Q5Click', carriages=1, west=20, east=40)
    if isinstance(built, str) or built[0] is None:
        out.append(('a one-carriage train is assembled', False, str(built)[:300]))
        return out
    cmd('gamemode survival')
    to_hand_empty()
    controls = (x - 1, Y + 3, z + 4)
    cmd(f'tp @s {x + 0.5} {Y + 3} {z + 4.5}')
    wait_ticks(20)
    results = []
    for i in range(20):
        want = 'Now controlling' if i % 2 == 0 else 'Stopped controlling'
        bar = click_controls(controls, want)
        results.append((i + 1, want in bar, bar))
    good = sum(1 for _, ok, _ in results if ok)
    out.append(('20 clicks on the carried controls in a row: each takes control or lets go in turn',
                good == 20, f'{good}/20 ' + '; '.join(f'{i}:{b}' for i, ok, b in results if not ok)[:600]))
    # Escape lets go (`ControlsHandler.tick`: the escape key held).
    bar = click_controls(controls)
    taken = 'Now controlling' in bar
    wait_ticks(15)  # the levers come up (`equipAnimation`)
    out.append(('screenshot of the controls while driving: cover and two levers up', True, shot('controls_driving')))
    key_ = 'escape'
    # The pause screen opens too and the single-player game stops: real time, not game ticks.
    ctl('key', key_, 'down')
    try:
        time.sleep(0.4)
    finally:
        ctl('key', key_, 'up')
    time.sleep(0.4)
    bar2 = action_bar()
    ctl('close', check=False)
    wait_ticks(5)
    s0, f0, _ = t4.train_line(built[1])
    ctl('key', 'w', 'down')
    wait_ticks(20)
    ctl('key', 'w', 'up')
    s1, f1, _ = t4.train_line(built[1])
    out.append(('Escape lets go of the controls ("Stopped controlling"; W no longer drives)',
                taken and 'Stopped controlling' in bar2 and s1 == 0.0, f'{bar} -> {bar2}; speed {s0} -> {s1}'))
    out.append(('screenshot of the carriage with its controls', True, shot('controls')))
    cmd('gamemode creative')
    return out


def check_schedule_stack():
    """Sturdy sheet and paper craft 4 schedules into one stack (Create stacks them to 64)."""
    x, z = 600, Z
    arena(x, z)
    cmd('clear @s')
    cmd('gamemode survival')
    for item, n in (('create:sturdy_sheet', 2), ('minecraft:paper', 2)):
        cmd(f'give @s {item} {n}')
    wait_ticks(5)
    table = (x + 1, Y, z + 1)
    cmd(f'setblock {table[0]} {Y} {table[2]} minecraft:crafting_table')
    made = craft(table, 'crafting/kinetics/schedule', 2, content())
    stacks = [(q['slot'], q['count']) for q in inv_slots() if q['item'] == 'create:schedule']
    cmd('gamemode creative')
    return [('crafting twice gives 8 schedules in one stack (4 a craft, stacking)',
             made == 8 and len(stacks) == 1 and stacks[0][1] == 8, f'made {made}; stacks {stacks}')]


ITEM_IRON = '{id:"minecraft:iron_ingot",count:1}'


def cargo_schedule(load, drop):
    """To `load`, wait until more than 15 iron is aboard; to `drop`, wait until less than 1 is."""
    def entry(name, op, threshold):
        cond = ('{Id:"create:item_threshold",Data:{Threshold:"%s",Operator:%d,Measure:0,Item:%s}}'
                % (threshold, op, ITEM_IRON))
        return '{Instruction:{Id:"create:destination",Data:{Text:"%s"}},Conditions:[[%s]]}' % (name, cond)
    return '{Entries:[%s,%s],Cyclic:1b}' % (entry(load, 0, 15), entry(drop, 1, 1))


# Where the carriage's interface stands when the train has stopped at the loading station (x of the
# station's area + this), heading west, its rear first. Measured in game (the detail of the check
# prints the front then).
LOAD_DX = 7


def check_cargo():
    """A train with a chest and an interface loads iron at one station through a standing interface fed
    by a hopper, leaves when more than 15 are aboard, unloads at the other station into a hopper and
    chest, and leaves there when it is empty. A stack of 4 schedules: the handover uses one."""
    x, z = 1000, Z
    zl = z + 4
    D = 96
    out = []
    t4.floor(x - 32, z, x + D + 36, z + 12)
    t4.lay_row(x - 30, x + D + 34, zl)
    wait_ticks(10)
    _, _, err = t7.place_station_facing(x, z, 'Q5Load', 1)
    sb = stand_b = None
    if not err:
        sb, stand_b, err = t4.place_station(x + D, z, 'Q5Drop')
    if err:
        out.append(('two stations are placed and named', False, err))
        return out
    # The carriage (T7's double-ended one) gets a chest and, under it in the floor, an interface
    # facing south.
    orig = t7.glue

    def glue_with_cargo(a, b, stand_at):
        cx = x + D + 1
        cmd(f'setblock {cx} {Y + 3} {zl} minecraft:chest[facing=south]')
        cmd(f'setblock {cx} {Y + 2} {zl} create:portable_storage_interface[facing=south]')
        return orig(a, b, stand_at)

    t7.glue = glue_with_cargo
    try:
        built = t7.assemble_conducted(x + D, z, sb, stand_b)
    finally:
        t7.glue = orig
    ok = built[0] is not None
    out.append(('a double-ended train with a chest and an interface is assembled', ok, str(built)[:300]))
    if not ok:
        return out
    train, front, off, _ = built
    # Unloading: a standing interface facing the carriage's, a hopper under it into a chest.
    ux = x + D + 1
    cmd(f'setblock {ux} {Y + 2} {zl + 2} create:portable_storage_interface[facing=north]')
    cmd(f'setblock {ux} {Y + 1} {zl + 2} minecraft:hopper[facing=south]')
    cmd(f'setblock {ux} {Y + 1} {zl + 3} minecraft:chest[facing=north]')
    # Loading: a chest of iron over a hopper into a standing interface.
    lx = x + LOAD_DX
    cmd(f'setblock {lx} {Y + 2} {zl + 2} create:portable_storage_interface[facing=north]')
    cmd(f'setblock {lx} {Y + 2} {zl + 3} minecraft:hopper[facing=north]')
    cmd(f'setblock {lx} {Y + 3} {zl + 3} minecraft:chest[facing=north]{{Items:[{{Slot:0b,id:"minecraft:iron_ingot",count:16}}]}}')
    wait_ticks(5)
    # The handover: a stack of 4 written schedules; one goes to the train.
    cmd('clear @s create:schedule')
    cmd(f'give @s create:schedule[create:train_schedule={cargo_schedule("Q5Load", "Q5Drop")}] 4')
    cmd('gamemode survival')
    wait_ticks(4)
    to_hand('create:schedule')
    bar = t7.click_blaze(math.floor(front[0] + off), zl)
    n = t7.nav_until(train, 2)
    left = count_of('create:schedule')
    cmd('gamemode creative')
    out.append(('handing a stack of 4 schedules to the conductor uses one (3 left)',
                n.get('schedule') == 2 and left == 3, f'{bar}; left {left}; {n.get("text", "")[:200]}'))
    if n.get('schedule') != 2:
        return out
    n, t_a = t7.wait_for(train, lambda n: n['station'] == 'Q5Load', 90)
    _, fa, _ = t4.train_line(train)
    out.append(('it drives to the loading station', t_a is not None, f'front {fa}; {n.get("text", "")[:200]}'))
    if t_a is None:
        return out
    t4.stand_at(lx - 2, Y + 4, zl + 6)
    ctl('look-at', lx + 0.5, Y + 2.5, zl + 1.0)
    wait_ticks(10)
    out.append(('screenshot of the interfaces joined at the loading station', True, shot('cargo_load')))
    n, t_leave = t7.wait_for(train, lambda n: n['station'] != 'Q5Load', 60)
    src = nbt(lx, Y + 3, zl + 3, 'Items')
    out.append(('it leaves the loading station once more than 15 iron is aboard (the source chest is empty)',
                t_leave is not None and 'iron_ingot' not in src, f'waited {t_leave and t_leave - t_a} ticks; chest {src[:120]}'))
    n, t_b = t7.wait_for(train, lambda n: n['station'] == 'Q5Drop' and n['arrivals'] >= 2, 90)
    out.append(('it comes back to the unloading station', t_b is not None, n.get('text', '')[:200]))
    if t_b is None:
        return out
    n, t_go = t7.wait_for(train, lambda n: n['station'] != 'Q5Drop', 90)
    got = nbt(ux, Y + 1, zl + 3, 'Items')
    count = sum(int(c) for c in __import__('re').findall(r'count: (\d+)', got))
    out.append(('it unloads through the interface into the hopper and chest (16 iron) and leaves when empty',
                t_go is not None and count == 16 and 'iron_ingot' in got,
                f'chest {got[:160]}; waited {t_go and t_go - t_b} ticks'))
    return out


def check_fuel():
    """Coal in a carried chest: the driven train's top speed goes from 21 m/s to 30 m/s
    (`poweredTrainTopSpeed` 40 m/s x 0.75 for a driver)."""
    x, z = 0, Z + 200
    out = []
    built = train_with_chest(x, z, 'Q5Fuel', 520)
    if isinstance(built, str):
        out.append(('a one-carriage train with a chest is assembled', False, built))
        return out
    station, front, tid = built
    cmd('gamemode survival')
    to_hand_empty()
    controls = (x - 1, Y + 3, z + 4)
    cmd(f'tp @s {x + 0.5} {Y + 3} {z + 4.5}')
    wait_ticks(20)
    bar = click_controls(controls)
    out.append(('the driver takes control', 'Now controlling' in bar, bar))
    ctl('key', 'w', 'down')
    # Until the speed stops rising: a loaded machine runs fewer server ticks in a client wait, and
    # a fixed 170-tick hold read 19.95 m/s while the train still sped up.
    wait_ticks(120)
    s1, f1, _ = t4.train_line(tid)
    for _ in range(20):
        wait_ticks(20)
        s2, f2, _ = t4.train_line(tid)
        if s1 is not None and s2 is not None and abs(s2 - s1) < 0.05:
            break
        s1, f1 = s2, f2
    ctl('key', 'w', 'up')
    out.append(('without fuel W tops out at 21 m/s', s1 is not None and abs(s1 - 21.0) < 0.6, f'{s1} at {f1}'))
    t_stop = time.time() + 30
    ctl('key', 's', 'down')
    while time.time() < t_stop:
        s, f, _ = t4.train_line(tid)
        if s is not None and abs(s) < 0.3:
            break
        time.sleep(0.2)
    ctl('key', 's', 'up')
    wait_ticks(20)
    # Let go (sneak), walk to the chest, put coal in it, take the controls again.
    ctl('key', 'shift', 'down')
    wait_ticks(5)
    ctl('key', 'shift', 'up')
    _, f, _ = t4.train_line(tid)
    shift = f[0] - front[0]
    cmd('give @s minecraft:coal 2')
    wait_ticks(4)
    to_hand('minecraft:coal')
    chest = (x + 1 + shift, Y + 3, z + 4)
    cmd(f'tp @s {x + 1.5 + shift} {Y + 3} {z + 5.5}')
    wait_ticks(10)
    ctl('look-at', chest[0] + 0.5, chest[1] + 0.5, chest[2] + 0.6)
    wait_ticks(3)
    ctl('mouse', 'right', 'click')
    ctl('wait-for', 'screen', 'container', '--timeout', 10, check=False)
    time.sleep(0.5)
    inv = [s for s in inv_slots() if s['item'] == 'minecraft:coal']
    if inv:
        ctl('click-slot', inv[0]['slot'], 'shift')
        time.sleep(0.4)
    ctl('close', check=False)
    wait_ticks(5)
    left = count_of('minecraft:coal')
    out.append(('the coal goes into the carried chest', left == 0, f'coal left in the inventory {left}'))
    to_hand_empty()
    cmd(f'tp @s {x + 0.5 + shift} {Y + 3} {z + 4.5}')
    wait_ticks(10)
    bar = click_controls((controls[0] + shift, controls[1], controls[2]))
    ctl('key', 'w', 'down')
    samples = []
    for _ in range(30):
        wait_ticks(20)
        s, f, _ = t4.train_line(tid)
        samples.append(s)
        if len(samples) >= 12 and None not in samples[-2:] and abs(samples[-1] - samples[-2]) < 0.05:
            break
    ctl('key', 'w', 'up')
    out.append(('screenshot of the HUD driving on coal', True, shot('fuel_hud', hud=True)))
    top = max(s for s in samples if s is not None) if any(s is not None for s in samples) else None
    out.append(('with coal in the carried chest W tops out at 30 m/s', top is not None and abs(top - 30.0) < 0.6,
                f'{bar}; speeds {samples}'))
    t_stop = time.time() + 30
    ctl('key', 's', 'down')
    while time.time() < t_stop:
        s, f, _ = t4.train_line(tid)
        if s is not None and abs(s) < 0.3:
            break
        time.sleep(0.2)
    ctl('key', 's', 'up')
    ctl('key', 'shift', 'down')
    wait_ticks(5)
    ctl('key', 'shift', 'up')
    cmd('gamemode creative')
    return out


CHECKS = {
    'q5_controls_clicks': check_controls_clicks,
    'q5_schedule_stack': check_schedule_stack,
    'q5_cargo': check_cargo,
    'q5_fuel': check_fuel,
}
SMOKE = []
