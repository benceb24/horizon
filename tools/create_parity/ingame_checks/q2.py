"""In-game checks of package Q2 (see ingame.py; helpers in ingame_lib.py): the hose pulley draining and
refilling a lake, motors on one line set by a player through the value board, and the schematicannon
printing a belt and a waterlogged stair.

- `q2_hose_lake`: the player places a hose pulley over a 75-source lake, a creative motor on its shaft
  side (speed set on the value board so the hose lowers), a mechanical pump on its fluid side and a
  fluid tank beyond (the tank widened and the pump's drive put in by commands). The hose lowers and the
  lake drains into the tank; the world is saved and opened again while the hose is down; the player
  turns the pump round with a wrench and the tank refills the lake.
- `q2_motors`: a motor placed against a line another motor drives follows it, nothing pops (Create's
  `CreativeMotorBlockEntity.initialize`). Set the other way on the value board it pops
  (`applyNewSpeed`); set faster the same way it drives the line, the first motor following.
- `q2_print_belt`: a schematic of a three-long belt printed by a cannon lands as one belt
  (`LaunchedItem.ForBelt`): driven by a motor, it carries an item end to end.
- `q2_print_waterlogged`: a schematic of a waterlogged stair prints the stair without its water, as
  Create's `placeSchematicBlock` does (`waterlogged` set false; Create 6.0.10 puts no water back).

Screenshots go to .local/create-95/shots/q2.
"""
import os
import re
import time
from pathlib import Path

from ingame_lib import *  # noqa: F401,F403
from ingame_checks import sc1 as _sc1
from ingame_checks import sc2 as _sc2

import nbtfile

SHOTS = Path(os.environ.get('CREATE_SHOTS', '/home/benceb/workspaces/horizon/.local/create-95/shots/q2'))
X0, Z0 = 100, 21000


def shot(name, hud=False):
    SHOTS.mkdir(parents=True, exist_ok=True)
    path = SHOTS / f'{name}.png'
    if hud:
        ctl('screenshot', str(path))
    else:
        clean_shot(path)
    return str(path)


def num(text, key):
    m = re.search(rf'\b{key}: (-?[\d.]+)', text)
    return float(m.group(1)) if m else None


def speed(x, y, z):
    return num(nbt(x, y, z), 'Speed') or 0.0


def click_face(pos, face, stand, sneak=False):
    """A right click on `face` of the block at `pos` with what is in hand, standing at `stand`."""
    cmd(f'tp @s {stand[0]} {stand[1]} {stand[2]}')
    time.sleep(0.5)
    ctl('look-at-block', *pos, face)
    time.sleep(0.4)
    if sneak:
        ctl('key', 'shift', 'down')
        time.sleep(0.2)
    ctl('mouse', 'right', 'click')
    if sneak:
        time.sleep(0.2)
        ctl('key', 'shift', 'up')
    wait_ticks(4)


def place(item, pos, face, stand, sneak=False):
    """The player holds `item` and clicks `face` of the block at `pos`."""
    hold(item, 16)
    time.sleep(0.5)
    click_face(pos, face, stand, sneak)


# --- the value board (`ValueSettingsScreen`; geometry from logistics/value_settings.rs) ------------

def board_x(column, milestone=32, scale=1.0, size=4.0):
    """`getCoordinateOfValue`'s x without the window's left edge."""
    x = ((max(column, 1) - 1) // milestone) * size + column * scale + 1.5
    if column % milestone == 0:
        x += size / 2
    if column > 0:
        x += size
    return x


def set_speed(pos, look, row, value, current=(1, 16)):
    """A player sets a motor's speed: holds use on its value box (`look`, a point on it), the board
    opens with the current value (`row` 0 is ⟳, a negative ScrollValue) under the cursor, the cursor
    moves to `row`/`value`, use is let go."""
    to_hand_empty()
    ctl('look-at', *look)
    time.sleep(0.5)
    ctl('mouse', 'right', 'down')
    wait_ticks(15)
    screen = ctl('status', check=False).get('screen')
    w, h = _sc1.gui_size()
    dx = board_x(value) - board_x(current[1])
    dy = (row - current[0]) * 11
    cx, cy = w // 2, h // 2
    # Letting go of use over the board confirms (`ValueSettingsScreen.mouseReleased`, button 1).
    ctl('drag-at', 'right', cx, cy, cx + dx / 2, cy + dy / 2, cx + dx, cy + dy, check=False)
    wait_ticks(4)
    ctl('release', check=False)
    wait_ticks(4)
    ctl('close', check=False)
    wait_ticks(6)
    return screen


def motor_box(pos, facing):
    """A point on a creative motor's value box: the middle of its north (or east) face, a pixel
    toward its back."""
    x, y, z = pos
    back = {'east': (-1, 0), 'west': (1, 0), 'north': (0, 1), 'south': (0, -1)}[facing]
    if facing in ('east', 'west'):
        return (x + 0.5 + back[0] / 16, y + 0.5, z), (x + 0.5, y, z - 1.6)
    return (x, y + 0.5, z + 0.5 + back[1] / 16), (x - 1.6, y, z + 0.5)


def scroll_value(pos):
    m = re.search(r'ScrollValue: (-?\d+)', nbt(*pos))
    return int(m.group(1)) if m else None


# --- hose pulley ---------------------------------------------------------------------------------

def water_left(x, z):
    """Water sources left in the lake (flowing water left where a source was taken doesn't count)."""
    r = cmd(f'execute store result score @s q2 run clone {x + 3} {Y - 4} {z + 3} {x + 7} {Y - 2} {z + 7} '
            f'{x + 3} {Y - 4} {z + 3} filtered minecraft:water[level=0] force')
    m = re.search(r'(\d+) block', r)
    if m:
        return int(m.group(1))
    return 0 if re.search(r'no blocks|0 blocks', r, re.I) else -1


def tank_amount(lo, hi):
    """Millibuckets in the tank blocks between `lo` and `hi` (Create keeps them in the controller)."""
    total = 0
    for tx in range(lo[0], hi[0] + 1):
        for ty in range(lo[1], hi[1] + 1):
            for tz in range(lo[2], hi[2] + 1):
                total += sum(int(a) for a in re.findall(r'amount: (\d+)', nbt(tx, ty, tz)))
    return total


def view_lake(x, z):
    """From the trench, through the lake's glass wall."""
    ctl('tp', x + 5.5, Y - 4, z + 11.5)
    ctl('look-at', x + 5.5, Y - 2.5, z + 6)
    time.sleep(0.5)


def wait_until(pred, ticks, every=20):
    for _ in range(ticks // every):
        if pred():
            return True
        wait_ticks(every)
    return pred()


def check_hose_lake():
    out = []
    x, z = X0, Z0
    arena(x, z)
    cmd('scoreboard objectives add q2 dummy')
    cmd('gamerule water_source_conversion false')
    try:
        cmd(f'fill {x + 2} {Y - 5} {z + 2} {x + 8} {Y - 1} {z + 8} minecraft:stone')
        cmd(f'fill {x + 3} {Y - 4} {z + 3} {x + 7} {Y - 2} {z + 7} minecraft:water')
        # A glass south wall and a ledge in front of it (the arena floats at Y), to see the lake from.
        cmd(f'fill {x + 3} {Y - 4} {z + 8} {x + 7} {Y - 2} {z + 8} minecraft:glass')
        cmd(f'fill {x + 2} {Y - 4} {z + 9} {x + 8} {Y - 1} {z + 12} minecraft:air')
        cmd(f'fill {x + 2} {Y - 5} {z + 9} {x + 8} {Y - 5} {z + 12} minecraft:stone')
        hose, motor, pump, tank = (x + 5, Y, z + 5), (x + 6, Y, z + 5), (x + 4, Y, z + 5), (x + 3, Y, z + 5)
        tank_box = ((x + 1, Y, z + 4), (x + 3, Y + 1, z + 6))
        cmd(f'setblock {x + 5} {Y - 1} {z + 5} minecraft:air')
        # A block south of the hose's place to click against; gone once the hose stands.
        cmd(f'setblock {x + 5} {Y} {z + 6} minecraft:stone')
        out.append(('the lake holds 75 sources', water_left(x, z) == 75, str(water_left(x, z))))
        place('create:hose_pulley', (x + 5, Y, z + 6), 'north', (x + 5.5, Y, z + 3.5))
        cmd(f'setblock {x + 5} {Y} {z + 6} minecraft:air')
        st = block(*hose)
        out.append(('the player places the hose pulley looking south: it faces north (shaft east, port west)',
                    'hose_pulley[facing=north' in st, st))
        place('create:creative_motor', hose, 'east', (x + 8.5, Y, z + 5.5))
        st = block(*motor)
        out.append(('a creative motor placed on its east face faces it', 'creative_motor[facing=west' in st, st))
        look, stand_at = motor_box(motor, 'west')
        cmd(f'tp @s {stand_at[0]} {stand_at[1]} {stand_at[2]}')
        time.sleep(0.5)
        screen = set_speed(motor, look, 0, 64)
        out.append(('the motor set to 64 ⟳ on the value board', scroll_value(motor) == -64,
                    f'screen {screen} ScrollValue {scroll_value(motor)}'))
        place('create:mechanical_pump', hose, 'west', (x + 1.5, Y, z + 5.5))
        st = block(*pump)
        out.append(('a pump placed on the hose\'s west face, looking east, faces west', 'facing=west' in st, st))
        place('create:fluid_tank', pump, 'west', (x + 0.5, Y, z + 5.5))
        out.append(('a fluid tank placed on the pump\'s far side', 'fluid_tank' in block(*tank), block(*tank)))
        # Scaffolding: the tank made 3 wide, 3 deep and 2 high (144 buckets), the pump's drive.
        cmd(f'fill {x + 1} {Y} {z + 4} {x + 3} {Y + 1} {z + 6} create:fluid_tank keep')
        cmd(f'setblock {x + 4} {Y + 1} {z + 5} create:cogwheel[axis=x]')
        cmd(f'setblock {x + 5} {Y + 1} {z + 5} create:creative_motor[facing=west]{{ScrollValue:64}}')
        wait_ticks(20)
        out.append(('the hose turns with the motor', speed(*hose) != 0, f'hose {speed(*hose)} motor {speed(*motor)}'))
        out.append(('the pump turns', speed(*pump) != 0, str(speed(*pump))))
        start = water_left(x, z)
        drained = wait_until(lambda: water_left(x, z) <= 50, 1200)
        left = water_left(x, z)
        out.append(('the hose lowers into the lake and drains a third of it into the tank',
                    drained and tank_amount(*tank_box) > 0,
                    f'water {start} -> {left}; tank {tank_amount(*tank_box)} mB; hose {nbt(*hose)[-160:]}'))
        view_lake(x, z)
        shot('hose_draining')
        reload_world()
        wait_ticks(20)
        mid = water_left(x, z)
        out.append(('after a save and reload the hose is still down and keeps draining',
                    wait_until(lambda: water_left(x, z) < mid, 300) and 'HoseOffset' in nbt(*hose),
                    f'{mid} -> {water_left(x, z)}; {nbt(*hose)[-160:]}'))
        wait_until(lambda: water_left(x, z) == 0, 2400)
        left = water_left(x, z)
        held = tank_amount(*tank_box)
        out.append(('the whole lake ends up in the tank', left == 0 and held >= 70000,
                    f'water left {left}; tank {held} mB'))
        view_lake(x, z)
        shot('hose_drained')
        # The player turns the pump round with a wrench: the tank feeds the hose, which fills the lake.
        hold('create:wrench', 1)
        time.sleep(0.5)
        click_face(pump, 'north', (x + 4.5, Y, z + 2.5))
        st = block(*pump)
        out.append(('the wrench turns the pump round', 'facing=east' in st, st))
        refilled = wait_until(lambda: water_left(x, z) >= 20, 1200)
        out.append(('the pump turned round fills the lake back from the tank', refilled,
                    f'water {water_left(x, z)}; tank {tank_amount(*tank_box)} mB'))
        view_lake(x, z)
        shot('hose_refilling')
    finally:
        cmd('gamerule water_source_conversion true')
    return out


# --- motors on one line ----------------------------------------------------------------------------

def check_motors():
    out = []
    x, z = X0 + 300, Z0
    arena(x, z)
    a, b = (x + 2, Y, z + 4), (x + 8, Y, z + 4)
    cmd(f'setblock {a[0]} {Y} {z + 4} create:creative_motor[facing=east]')
    cmd(f'fill {x + 3} {Y} {z + 4} {x + 7} {Y} {z + 4} create:shaft[axis=x]')
    wait_ticks(5)
    place('create:creative_motor', (x + 7, Y, z + 4), 'east', (x + 10.5, Y, z + 4.5))
    wait_ticks(10)
    states = [block(x + i, Y, z + 4).split('[')[0] for i in range(2, 9)]
    speeds = [speed(x + i, Y, z + 4) for i in range(2, 9)]
    out.append(('a motor placed against a running line faces it and follows it: nothing pops, all at 16',
                'creative_motor[facing=west' in block(*b) and all(v == 16 for v in speeds), f'{states} {speeds}'))
    look, stand_at = motor_box(b, 'west')
    cmd(f'tp @s {stand_at[0]} {stand_at[1]} {stand_at[2]}')
    time.sleep(0.5)
    # Faster the same way: ⟳ (negative ScrollValue) on a west-facing motor turns positive, as the line.
    set_speed(b, look, 0, 32)
    wait_ticks(10)
    speeds = [speed(x + i, Y, z + 4) for i in range(2, 9)]
    out.append(('set to 32 the same way, it drives the line at 32; the first motor follows',
                scroll_value(b) == -32 and all(v == 32 for v in speeds) and 'creative_motor' in block(*a),
                f'ScrollValue {scroll_value(b)} speeds {speeds}'))
    # A second line: the follower set the other way pops.
    z2 = z + 8
    a2, b2 = (x + 2, Y, z2), (x + 8, Y, z2)
    cmd(f'setblock {a2[0]} {Y} {z2} create:creative_motor[facing=east]')
    cmd(f'fill {x + 3} {Y} {z2} {x + 7} {Y} {z2} create:shaft[axis=x]')
    wait_ticks(5)
    place('create:creative_motor', (x + 7, Y, z2), 'east', (x + 10.5, Y, z2 + 0.5))
    wait_ticks(10)
    look, stand_at = motor_box(b2, 'west')
    cmd(f'tp @s {stand_at[0]} {stand_at[1]} {stand_at[2]}')
    time.sleep(0.5)
    held_before = count_of('create:creative_motor')
    set_speed(b2, look, 1, 32)
    wait_ticks(10)
    out.append(('set to 32 the other way, the second motor pops off (the line keeps the first one\'s 16)',
                'air' in block(*b2) and speed(x + 5, Y, z2) == 16 and 'creative_motor' in block(*a2),
                f'{block(*b2)} line {speed(x + 5, Y, z2)}'))
    drops = cmd(f'execute as @e[type=item,x={b2[0]},y={Y},z={z2},distance=..4] run data get entity @s Item.id')
    # The player stands next to it and may pick the drop up at once.
    picked = count_of('create:creative_motor') > held_before
    out.append(('the popped motor drops as an item (or the player beside it picked it up)',
                'creative_motor' in drops or picked, f'{drops[:200]} picked up {picked}'))
    ctl('tp', x + 5.5, Y + 3, z + 14.5)
    ctl('look-at', x + 5, Y, z + 6)
    shot('motors')
    return out


# --- printed belt and waterlogged stair ------------------------------------------------------------

BELT = {
    (0, 0, 0): ('create:belt', {'facing': 'east', 'part': 'start', 'slope': 'horizontal', 'casing': 'false', 'waterlogged': 'false'}),
    (1, 0, 0): ('create:belt', {'facing': 'east', 'part': 'middle', 'slope': 'horizontal', 'casing': 'false', 'waterlogged': 'false'}),
    (2, 0, 0): ('create:belt', {'facing': 'east', 'part': 'end', 'slope': 'horizontal', 'casing': 'false', 'waterlogged': 'false'}),
}
STAIR = {(0, 0, 0): ('minecraft:oak_stairs', {'facing': 'east', 'half': 'bottom', 'shape': 'straight', 'waterlogged': 'true'})}


def write_file(name, build, size):
    palette, index, blocks = [], {}, []
    for rel, (bname, props) in sorted(build.items()):
        key = _sc2.state_text(bname, props)
        if key not in index:
            index[key] = len(palette)
            entry = {'Name': (8, bname)}
            if props:
                entry['Properties'] = (10, {k: (8, v) for k, v in props.items()})
            palette.append(entry)
        blocks.append({'pos': (9, (3, list(rel))), 'state': (3, index[key])})
    root = {'DataVersion': (3, 3955), 'size': (9, (3, list(size))), 'palette': (9, (10, palette)),
            'blocks': (9, (10, blocks)), 'entities': (9, (10, []))}
    folder = _sc1.FOLDER()
    folder.mkdir(parents=True, exist_ok=True)
    nbtfile.write(folder / name, '', root)


def print_file(name, x0, materials):
    """Uploads `name`, deploys it north of a cannon at x0 and prints it in creative from a chest of
    `materials`. Returns (anchor, cannon, status)."""
    _sc2.setup_area(x0, Z0)
    floor = (x0 + 3, Y - 1, Z0 - 14)
    old = _sc2.FILE, _sc2.Z0
    _sc2.FILE, _sc2.Z0 = name, Z0
    try:
        anchor = _sc2.prepare_schematic(floor, x0)
    finally:
        _sc2.FILE, _sc2.Z0 = old
    if not anchor:
        return None, None, 'no anchor'
    cannon = (x0 + 4, Y, Z0 + 6)
    cmd(f'setblock {cannon[0]} {Y} {cannon[2]} {_sc2.CANNON}')
    _sc2.fill_chest((cannon[0] + 1, Y, cannon[2]), materials)
    cmd('give @s minecraft:gunpowder 1')
    time.sleep(0.5)
    _sc2.open_cannon(cannon)
    _sc2.put('create:schematic', _sc2.SLOT_SCHEMATIC)
    _sc2.put('minecraft:gunpowder', _sc2.SLOT_GUNPOWDER)
    wait_ticks(30)
    _sc2.press(_sc2.PLAY)
    ctl('close', check=False)
    got = _sc2.wait_status(cannon, ('finished',), 900)
    _sc2.wait_landed(cannon)
    wait_ticks(10)
    return anchor, cannon, got


def check_print_belt():
    out = []
    name = 'q2_belt.nbt'
    write_file(name, BELT, (3, 1, 1))
    x0 = X0 + 600
    anchor, cannon, got = print_file(name, x0, {'create:belt_connector': 4, 'create:shaft': 8})
    out.append(('the cannon prints the belt schematic', got == 'finished', f'{got} anchor {anchor}'))
    if not anchor:
        return out
    parts = [block(anchor[0] + i, anchor[1], anchor[2]) for i in range(3)]
    belts = [p for p in parts if p.startswith('create:belt')]
    out.append(('all three parts are belt (the middle one too: it lands as one belt)', len(belts) == 3, str(parts)))
    facing = re.search(r'facing=(\w+)', parts[0])
    ends = [re.search(r'part=(\w+)', p).group(1) if 'part=' in p else '' for p in parts]
    out.append(('one line: a start and an end at either end, a middle between',
                sorted([ends[0], ends[2]]) == ['end', 'start'] and ends[1] == 'middle', str(ends)))
    # Drive it: a motor on the north side of the west end's pulley (shaft along z).
    a = anchor
    cmd(f'setblock {a[0]} {a[1]} {a[2] - 1} create:creative_motor[facing=south]{{ScrollValue:64}}')
    wait_ticks(10)
    out.append(('the printed belt turns with a motor at its end', speed(a[0] + 1, a[1], a[2]) != 0,
                f'{[speed(a[0] + i, a[1], a[2]) for i in range(3)]}'))
    # An item dropped onto the middle rides to an end and off it.
    cmd(f'summon item {a[0] + 1.5} {a[1] + 1.2} {a[2] + 0.5} {{Item:{{id:"minecraft:iron_ingot",count:1}},PickupDelay:32767}}')
    wait_ticks(10)
    on_belt = 'iron_ingot' in nbt(*(a if 'start' in parts[0] else (a[0] + 2, a[1], a[2])))
    wait_ticks(60)
    ent = cmd(f'execute as @e[type=item,x={a[0] + 1},y={a[1]},z={a[2]},distance=..6] run data get entity @s Pos')
    xs = [float(v) for v in re.findall(r'\[(-?[\d.]+)d', ent)]
    moved = bool(xs) and (min(xs) < a[0] - 0.2 or max(xs) > a[0] + 3.2)
    out.append(('an item dropped on it goes onto the belt and is carried off an end', on_belt and moved,
                f'on belt {on_belt}; item x {xs} (belt x {a[0]}..{a[0] + 2}, facing {facing.group(1) if facing else None})'))
    ctl('tp', a[0] + 1.5, a[1] + 2, a[2] + 3.5)
    ctl('look-at', a[0] + 1.5, a[1], a[2] + 0.5)
    shot('printed_belt')
    return out


def check_print_waterlogged():
    out = []
    name = 'q2_stair.nbt'
    write_file(name, STAIR, (1, 1, 1))
    x0 = X0 + 900
    anchor, cannon, got = print_file(name, x0, {'minecraft:oak_stairs': 4})
    out.append(('the cannon prints the stair schematic', got == 'finished', f'{got} anchor {anchor}'))
    if not anchor:
        return out
    st = block(*anchor)
    out.append(('the stair lands without its water (Create sets waterlogged false; 6.0.10 puts none back)',
                'oak_stairs' in st and 'waterlogged=false' in st, st))
    return out


def check_schematic_edit():
    """`SchematicEditScreen`: sneak-use with a deployed schematic opens it; the player types an x,
    turns the rotation by scrolling over it and confirms: the schematic moves there, turned."""
    out = []
    name = 'q2_belt.nbt'
    write_file(name, BELT, (3, 1, 1))
    x0 = X0 + 1200
    _sc2.setup_area(x0, Z0)
    floor = (x0 + 3, Y - 1, Z0 - 14)
    old = _sc2.FILE, _sc2.Z0
    _sc2.FILE, _sc2.Z0 = name, Z0
    try:
        anchor = _sc2.prepare_schematic(floor, x0)
    finally:
        _sc2.FILE, _sc2.Z0 = old
    out.append(('the schematic deploys', anchor is not None, str(anchor)))
    if not anchor:
        return out
    to_hand('create:schematic')
    ctl('look-at', anchor[0] + 1.5, Y + 3, anchor[2] + 6.5)
    time.sleep(0.4)
    ctl('key', 'shift', 'down')
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    time.sleep(0.3)
    ctl('key', 'shift', 'up')
    time.sleep(1.0)
    screen = ctl('status', check=False).get('screen')
    out.append(('sneak-use with the schematic opens the edit screen', screen == 'mod', str(screen)))
    if screen != 'mod':
        return out
    sw, sh = _sc1.gui_size()
    left, top = (sw - 192) // 2 - 6, (sh - 123) // 2 + 2
    shot('edit_screen', hud=True)
    new_x = anchor[0] + 5
    ctl('click-at', left + 60, top + 30)
    time.sleep(0.6)
    wait_ticks(2)
    for _ in range(8):  # the caret to the end (horizon-ctl has no End key)
        ctl('key', 'right', 'tap')
    for _ in range(8):
        ctl('key', 'backspace', 'tap')
        time.sleep(0.1)
    shot('edit_screen_cleared', hud=True)
    ctl('type', 'a')  # refused: not a number (a lone '-' would be kept, as Create's filter)
    ctl('type', str(new_x))
    time.sleep(0.3)
    ctl('scroll-at', left + 100, top + 52, -1)
    time.sleep(0.4)
    shot('edit_screen_typed', hud=True)
    ctl('click-at', left + 192 - 33 + 8, top + 123 - 26 + 8)
    time.sleep(1.0)
    wait_ticks(20)
    screen = ctl('status', check=False).get('screen')
    moved = _sc1.item_anchor()
    comps = _sc1.held_components()
    out.append(('confirm closes it and moves the schematic to the typed x', screen in (None, 'playing') and moved is not None
                and moved[0] == new_x and moved[1] == anchor[1] and moved[2] == anchor[2], f'{screen} {anchor} -> {moved}'))
    out.append(('the rotation scrolled to clockwise 90 is kept', 'clockwise_90' in comps.lower() or '_rotation": 1' in comps
                or 'rotation: 1' in comps.lower(), comps[:300]))
    return out


CHECKS = {
    'q2_hose_lake': check_hose_lake,
    'q2_motors': check_motors,
    'q2_print_belt': check_print_belt,
    'q2_print_waterlogged': check_print_waterlogged,
    'q2_schematic_edit': check_schematic_edit,
}
SMOKE = []
