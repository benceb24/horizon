"""In-game checks of package K1 (see ingame.py; helpers in ingame_lib.py): the sequenced gearshift
and its screen, the flywheel, crushing wheels sideways and upwards, the vertical gearbox item, the
pump placed sneaking, the valve turned by rotation, the steam whistle."""
from ingame_lib import *  # noqa: F401,F403

Z0 = 600
# The window is 1280x720 at GUI scale 3: 427x240 GUI pixels.
GUI = (427, 240)


def angle_of(x, y, z):
    data = nbt(x, y, z)
    found = re.search(r'(?<![A-Za-z])Angle: ([-0-9.E]+)f', data)
    return (float(found.group(1)) if found else None), data


def sequencer_origin():
    """`SequencedGearshiftScreen`: 173x161, centred, 20 px left."""
    return (GUI[0] - 173) // 2 - 20, (GUI[1] - 161) // 2


def pull_lever(x, z):
    """The lever on the gearshift's east side (a wall lever facing east sits in the west part of
    its block): aim at its handle."""
    ctl('tp', x + 6.5, Y + 1, z + 2.5)
    time.sleep(0.3)
    ctl('look-at', x + 5.2, Y + 1.5, z + 4.5)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(2)


def check_sequenced_gearshift():
    """A sequenced gearshift the player places on a motor stands on the motor's shaft. In a built
    line (motor, gearshift, bearing with an x log on top): the player opens its screen with a click,
    sets the first row's speed, confirms; a lever pulse runs the program, the bearing assembles as
    its speed changes, turns 90° and puts the log back turned (axis z: Create's `ROTATE_PLACE`
    disassembles when the speed drops to 0); the world reload keeps the program; a second pulse
    turns it back."""
    x, z = 0, Z0
    arena(x, z)
    # Placement, beside the line.
    cmd(f'setblock {x + 10} {Y} {z + 4} create:creative_motor[facing=up]{{ScrollValue:16}}')
    ctl('tp', x + 10.5, Y, z + 1.5)
    time.sleep(1)
    hold('create:sequenced_gearshift', 4)
    ctl('look-at-block', x + 10, Y, z + 4, 'up')
    ctl('mouse', 'right', 'click')
    wait_ticks(4)
    gearshift = block(x + 10, Y + 1, z + 4)
    out = [('a sequenced gearshift placed on a motor stands vertical (the motor\'s shaft)',
            'sequenced_gearshift' in gearshift and 'vertical=true' in gearshift, gearshift)]
    # The line.
    cmd(f'setblock {x + 4} {Y} {z + 4} create:creative_motor[facing=up]{{ScrollValue:16}}')
    cmd(f'setblock {x + 4} {Y + 1} {z + 4} create:sequenced_gearshift[axis=z,vertical=true]')
    cmd(f'setblock {x + 4} {Y + 2} {z + 4} create:mechanical_bearing[facing=up]')
    cmd(f'setblock {x + 4} {Y + 3} {z + 4} minecraft:oak_log[axis=x]')
    cmd(f'setblock {x + 5} {Y + 1} {z + 4} minecraft:lever[face=wall,facing=east,powered=false]')
    wait_ticks(6)
    speed = nbt(x + 4, Y + 2, z + 4, 'Speed')
    out.append(('an idle gearshift passes nothing on', speed.split(':')[-1].strip() in ('0.0f', '') or 'Speed' in speed, speed))
    # Open the screen: an empty-hand click on the gearshift's side.
    to_hand_empty()
    ctl('tp', x + 4.5, Y, z + 2.5)
    time.sleep(0.5)
    ctl('look-at', x + 4.5, Y + 1.5, z + 4.0)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    time.sleep(1.5)
    screen = ctl('state').get('screen')
    out.append(('an empty-hand click opens its screen', screen == 'mod', screen))
    shot = WORK / 'sequencer_screen.png'
    ctl('screenshot', str(shot))
    ox, oy = sequencer_origin()
    # Row 0's speed input (x + 30 + 88, y + 20, 28x18): one wheel step.
    ctl('scroll-at', ox + 30 + 88 + 14, oy + 20 + 9, -1, check=False)
    time.sleep(0.5)
    shot2 = WORK / 'sequencer_screen_fast.png'
    ctl('screenshot', str(shot2))
    ctl('click-at', ox + 173 - 33 + 9, oy + 161 - 24 + 9, 'left', check=False)
    time.sleep(1)
    screen = ctl('state').get('screen')
    wait_ticks(4)
    program = nbt(x + 4, Y + 1, z + 4, 'Instructions')
    out.append(('the screen closes on confirm and the program is saved with the new speed',
                screen != 'mod' and 'TURN_ANGLE' in program and 'Modifier: "FORWARD"}' not in program.split('}, {')[0] + '}',
                f'screen {screen}; {program}'))
    out.append(('screen screenshots (look at them)', shot.exists(), f'{shot} {shot2}'))
    # A lever pulse runs the program.
    pull_lever(x, z)
    wait_ticks(4)
    running_state = block(x + 4, Y + 1, z + 4) + ' lever: ' + block(x + 5, Y + 1, z + 4)
    running, _, _ = bearing_running(x + 4, Y + 2, z + 4)
    out.append(('the lever runs it (state 1) and the bearing assembles', 'state=1' in running_state and running,
                running_state))
    shot3 = WORK / 'sequencer_turning.png'
    ctl('tp', x + 7.5, Y + 2, z + 1.5)
    ctl('look-at', x + 4.5, Y + 3, z + 4.5)
    time.sleep(0.3)
    clean_shot(shot3)
    wait_ticks(60)
    log = block(x + 4, Y + 3, z + 4)
    out.append(('it turns 90°, stops and puts the log back across (axis z)',
                'oak_log[axis=z' in log and not bearing_running(x + 4, Y + 2, z + 4)[0], log))
    # `run` at END: idle (index -1); the state drops to 0 only without a signal (the lever is on).
    idx = nbt(x + 4, Y + 1, z + 4, 'InstructionIndex')
    out.append(('idle after the program (index -1; state kept while powered, as Create)',
                idx.strip().endswith(': -1'), f'{idx} {block(x + 4, Y + 1, z + 4)}'))
    shot4 = WORK / 'sequencer_turned.png'
    clean_shot(shot4)
    out.append(('turning and turned screenshots (look at them)', shot4.exists(), f'{shot3} {shot4}'))
    cmd('save-all flush')
    wait_ticks(10)
    reload_world()
    program2 = nbt(x + 4, Y + 1, z + 4, 'Instructions')
    out.append(('after a reload the gearshift keeps its program', program2 == program, program2))
    # Lever off, then on again: another 90°.
    pull_lever(x, z)
    wait_ticks(4)
    pull_lever(x, z)
    wait_ticks(80)
    log = block(x + 4, Y + 3, z + 4)
    out.append(('a second pulse turns it another 90° (axis x again)', 'oak_log[axis=x' in log, log))
    return out


def bearing_running(x, y, z):
    data = nbt(x, y, z)
    return 'Running: 1b' in data, None, data


def check_flywheel():
    """A flywheel on a running motor turns (and passes the rotation through)."""
    x, z = 20, Z0
    arena(x, z)
    cmd(f'setblock {x + 4} {Y + 1} {z + 4} create:creative_motor[facing=east]{{ScrollValue:32}}')
    cmd(f'setblock {x + 5} {Y + 1} {z + 4} create:flywheel[axis=x]')
    cmd(f'setblock {x + 6} {Y + 1} {z + 4} create:shaft[axis=x]')
    wait_ticks(10)
    speed = nbt(x + 5, Y + 1, z + 4, 'Speed')
    through = nbt(x + 6, Y + 1, z + 4, 'Speed')
    shot = WORK / 'flywheel.png'
    ctl('tp', x + 5.5, Y + 1, z + 1.0)
    ctl('look-at', x + 5.5, Y + 1.5, z + 4.5)
    time.sleep(1.5)
    clean_shot(shot)
    return [('the flywheel turns with the motor', '32.0f' in speed, speed),
            ('a shaft out of its far end turns too', '32.0f' in through, through),
            ('flywheel screenshot (look at it)', shot.exists(), str(shot))]


def items_near(x, y, z, r=3):
    return cmd(f'execute if entity @e[type=item,x={x},y={y},z={z},distance=..{r}]')


def num_or_zero(text):
    m = re.search(r'(-?\d+(?:\.\d+)?)[fdbsL]?\s*$', text.strip())
    return float(m.group(1)) if m else 0.0


def check_crusher_orientations():
    """Crushing wheels standing up (axis y) crush sideways; wheels lying across x and turned the
    other way crush upwards. An item at the gap's intake side is pulled through, crushed and thrown
    out of the far side."""
    x, z = 40, Z0
    arena(x, z)
    out = []
    # Sideways: two wheels on axis y, one block apart along x, the gap between.
    # Create's wheels don't drive each other: a motor under each, turning opposite ways.
    cmd(f'setblock {x + 4} {Y - 1} {z + 4} create:creative_motor[facing=up]{{ScrollValue:64}}')
    cmd(f'setblock {x + 6} {Y - 1} {z + 4} create:creative_motor[facing=up]{{ScrollValue:-64}}')
    cmd(f'setblock {x + 4} {Y} {z + 4} create:crushing_wheel[axis=y]')
    cmd(f'setblock {x + 6} {Y} {z + 4} create:crushing_wheel[axis=y]')
    wait_ticks(10)
    ctrl = block(x + 5, Y, z + 4)
    facing = re.search(r'facing=(\w+)', ctrl)
    facing = facing.group(1) if facing else '?'
    out.append(('upright wheels make a sideways controller', facing in ('north', 'south'), ctrl))
    if facing in ('north', 'south'):
        dz = 1 if facing == 'south' else -1
        # Both wheels up to speed first (a wheel standing still pulls nothing).
        for _ in range(20):
            if all(abs(num_or_zero(nbt(x + dx, Y, z + 4, 'Speed'))) > 1 for dx in (4, 6)):
                break
            wait_ticks(2)
        # Slid in from the back, as off a belt's end: the controller's collision box fills 13 of
        # the gap's 16 pixels and leaves the intake side open. An item summoned at the box's edge
        # was pushed back out by the game as often as the wheels pulled it in.
        cmd(f'summon minecraft:item {x + 5.5} {Y + 0.1} {z + 4.5 - dz * 0.75} '
            f'{{Item:{{id:"minecraft:cobblestone",count:1}},PickupDelay:32767,Motion:[0.0,0.0,{dz * 0.15}]}}')
        wait_ticks(160)
        far = cmd(f'execute as @e[type=item,x={x + 5.5},y={Y},z={z + 4.5 + dz * 2},distance=..1.8] run data get entity @s Item.id')
        where = cmd(f'execute as @e[type=item,x={x + 5.5},y={Y},z={z + 4.5},distance=..6] run data get entity @s Pos')
        what = cmd(f'execute as @e[type=item,x={x + 5.5},y={Y},z={z + 4.5},distance=..6] run data get entity @s Item.id')
        out.append(('cobblestone fed from the back comes out crushed at the front', 'gravel' in far or 'flint' in far,
                    f'{far} | items: {what} at {where}; crush: {nbt(x + 4, Y, z + 4, "Crush")}'))
        shot = WORK / 'crusher_sideways.png'
        ctl('tp', x + 8.5, Y + 2, z + 4.5 + dz * 3)
        ctl('look-at', x + 5.5, Y + 0.5, z + 4.5)
        time.sleep(1)
        clean_shot(shot)
        out.append(('sideways screenshot (look at it)', shot.exists(), str(shot)))
    # Upwards: wheels on axis z, apart along x; the motor's sign picks up or down.
    for rpm in (64, -64):
        cmd(f'setblock {x + 4} {Y + 1} {z + 10} minecraft:air')
        cmd(f'setblock {x + 6} {Y + 1} {z + 10} minecraft:air')
        cmd(f'setblock {x + 4} {Y + 1} {z + 10} create:creative_motor[facing=south]{{ScrollValue:{rpm}}}')
        cmd(f'setblock {x + 6} {Y + 1} {z + 10} create:creative_motor[facing=south]{{ScrollValue:{-rpm}}}')
        cmd(f'setblock {x + 4} {Y + 1} {z + 11} create:crushing_wheel[axis=z]')
        cmd(f'setblock {x + 6} {Y + 1} {z + 11} create:crushing_wheel[axis=z]')
        wait_ticks(10)
        ctrl = block(x + 5, Y + 1, z + 11)
        if 'facing=up' in ctrl:
            break
    out.append(('lying wheels turned one way make an upward controller', 'facing=up' in ctrl, ctrl))
    if 'facing=up' in ctrl:
                # Inside the gap's lower part, as a chute below would push it in.
        cmd(f'summon minecraft:item {x + 5.5} {Y + 1.15} {z + 11.5} '
            f'{{Item:{{id:"minecraft:cobblestone",count:1}},PickupDelay:32767,Motion:[0.0,0.3,0.0]}}')
        wait_ticks(160)
        above = cmd(f'execute as @e[type=item,x={x + 5.5},y={Y + 2.5},z={z + 11.5},distance=..2.5] run data get entity @s Item.id')
        out.append(('cobblestone rising into the gap comes out on top crushed', 'gravel' in above or 'flint' in above, above))
        shot = WORK / 'crusher_up.png'
        ctl('tp', x + 5.5, Y + 2, z + 15.5)
        ctl('look-at', x + 5.5, Y + 1.5, z + 11.5)
        time.sleep(1)
        clean_shot(shot)
        out.append(('upward screenshot (look at it)', shot.exists(), str(shot)))
    return out


def check_vertical_gearbox():
    """The vertical gearbox item places a gearbox standing across the shaft beside it, and it turns
    a shaft above."""
    x, z = 60, Z0
    arena(x, z)
    cmd(f'setblock {x + 2} {Y} {z + 4} create:creative_motor[facing=east]{{ScrollValue:32}}')
    cmd(f'setblock {x + 3} {Y} {z + 4} create:shaft[axis=x]')
    ctl('tp', x + 4.5, Y, z + 1.5)
    time.sleep(1)
    hold('create:vertical_gearbox', 4)
    ctl('look-at-block', x + 4, Y - 1, z + 4, 'up')
    ctl('mouse', 'right', 'click')
    wait_ticks(4)
    box = block(x + 4, Y, z + 4)
    cmd(f'setblock {x + 4} {Y + 1} {z + 4} create:shaft[axis=y]')
    wait_ticks(6)
    speed = nbt(x + 4, Y + 1, z + 4, 'Speed')
    # With no shaft beside it: across the look (clockwise of facing north = east: axis x).
    ctl('tp', x + 4.5, Y, z + 10.5)
    ctl('look', 180, 30)
    time.sleep(0.5)
    ctl('look-at-block', x + 4, Y - 1, z + 8, 'up')
    ctl('mouse', 'right', 'click')
    wait_ticks(4)
    lone = block(x + 4, Y, z + 8)
    shot = WORK / 'vertical_gearbox.png'
    ctl('tp', x + 4.5, Y + 1, z + 1.5)
    ctl('look-at', x + 4.5, Y + 0.5, z + 4.5)
    time.sleep(1)
    clean_shot(shot)
    return [('a vertical gearbox beside an x shaft stands on axis z', 'gearbox[axis=z' in box, box),
            ('it turns a shaft above it', 'Speed' not in speed and speed.split(':')[-1].strip() not in ('0.0f', ''), speed),
            ('alone, it takes the axis across the look (facing north: x)', 'gearbox[axis=x' in lone, lone),
            ('vertical gearbox screenshot (look at it)', shot.exists(), str(shot))]


def check_pump_sneaking():
    """A pump placed while sneaking faces the way the player looks; without sneaking, towards them."""
    x, z = 80, Z0
    arena(x, z)
    ctl('tp', x + 4.5, Y, z + 10.2)
    ctl('look', 180, 0)
    time.sleep(1)
    hold('create:mechanical_pump', 4)
    # Sneak first: the eye drops, so aim afterwards.
    ctl('key', 'shift', 'down')
    time.sleep(0.5)
    ctl('look-at-block', x + 4, Y - 1, z + 7, 'up')
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(4)
    ctl('key', 'shift', 'up')
    time.sleep(0.3)
    sneaked = block(x + 4, Y, z + 7)
    ctl('look-at-block', x + 6, Y - 1, z + 7, 'up')
    ctl('mouse', 'right', 'click')
    wait_ticks(4)
    plain = block(x + 6, Y, z + 7)
    return [('sneaking, the pump faces the look (north)', 'facing=north' in sneaked, sneaked),
            ('standing, it faces the player (south)', 'facing=south' in plain, plain)]


def check_valve_rotation():
    """A fluid valve turned forwards opens (its pointer runs to 1, `enabled=true`) and shuts again
    when turned backwards (stopped, it stays: Create's chase speed is 0 then)."""
    x, z = 100, Z0
    arena(x, z)
    cmd(f'setblock {x + 4} {Y} {z + 4} create:fluid_valve[facing=up,axis_along_first=true]')
    cmd(f'setblock {x + 3} {Y} {z + 4} create:creative_motor[facing=east]{{ScrollValue:64}}')
    wait_ticks(4)
    if '0.0f' in nbt(x + 4, Y, z + 4, 'Speed') or 'Speed' in nbt(x + 4, Y, z + 4, 'Speed'):
        cmd(f'setblock {x + 4} {Y} {z + 4} create:fluid_valve[facing=up,axis_along_first=false]')
    wait_ticks(30)
    speed = nbt(x + 4, Y, z + 4, 'Speed')
    opened = block(x + 4, Y, z + 4)
    pointer = nbt(x + 4, Y, z + 4, 'Pointer')
    shot = WORK / 'valve_open.png'
    ctl('tp', x + 4.5, Y + 1, z + 1.5)
    ctl('look-at', x + 4.5, Y + 0.5, z + 4.5)
    time.sleep(1)
    clean_shot(shot)
    out = [('a valve turned forwards opens', 'enabled=true' in opened, f'{opened} {speed} {pointer}'),
           ('valve screenshot (look at it)', shot.exists(), str(shot))]
    cmd(f'setblock {x + 3} {Y} {z + 4} minecraft:air')
    cmd(f'setblock {x + 3} {Y} {z + 4} create:creative_motor[facing=east]{{ScrollValue:-64}}')
    wait_ticks(30)
    shut = block(x + 4, Y, z + 4)
    out.append(('it shuts when turned backwards', 'enabled=false' in shut, f'{shut} {nbt(x + 4, Y, z + 4, "Speed")}'))
    return out


def check_steam_whistle():
    """A steam whistle the player puts on a tank over a lit blaze burner, grown twice with another
    whistle: it stands facing the player, its pitch counts the extension (2), a redstone signal
    powers it and it sounds (`HorizonLit`); with the burner out it stops. On a tank's side it hangs
    on the wall; on stone it isn't placed."""
    x, z = 120, Z0
    arena(x, z)
    cmd(f'setblock {x + 4} {Y} {z + 4} create:blaze_burner[blaze=kindled]')
    cmd(f'setblock {x + 4} {Y + 1} {z + 4} create:fluid_tank')
    # A pillar to stand on, above the tank's top.
    cmd(f'fill {x + 4} {Y} {z + 1} {x + 4} {Y + 1} {z + 1} minecraft:stone')
    ctl('tp', x + 4.5, Y + 2, z + 1.5)
    time.sleep(1)
    hold('create:steam_whistle', 8)
    out0 = f'tank: {block(x + 4, Y + 1, z + 4)} burner: {block(x + 4, Y, z + 4)}'
    ctl('look-at-block', x + 4, Y + 1, z + 4, 'up')
    ctl('mouse', 'right', 'click')
    wait_ticks(4)
    whistle = block(x + 4, Y + 2, z + 4)
    out = [('on a tank\'s top it stands, facing the look (south, as Create)',
            'steam_whistle[' in whistle and 'wall=false' in whistle and 'facing=south' in whistle, f'{whistle} ({out0})')]
    for _ in range(2):
        ctl('look-at', x + 4.5, Y + 2.3, z + 4.2)
        ctl('mouse', 'right', 'click')
        wait_ticks(4)
    ext = block(x + 4, Y + 3, z + 4)
    wait_ticks(4)
    pitch = nbt(x + 4, Y + 2, z + 4, 'Pitch')
    out.append(('a whistle used on it twice grows one double extension; pitch 2',
                'shape=double' in ext and pitch.strip().endswith(': 2'), f'{ext} {pitch}'))
    cmd(f'setblock {x + 5} {Y + 2} {z + 4} minecraft:redstone_block')
    wait_ticks(6)
    lit = nbt(x + 4, Y + 2, z + 4, 'HorizonLit')
    out.append(('powered over a lit burner it sounds', 'powered=true' in block(x + 4, Y + 2, z + 4) and '1b' in lit,
                f'{block(x + 4, Y + 2, z + 4)} {lit}'))
    shot = WORK / 'whistle.png'
    ctl('tp', x + 4.5, Y + 2.5, z + 1.5)
    ctl('look-at', x + 4.5, Y + 2.5, z + 4.5)
    time.sleep(1)
    clean_shot(shot)
    out.append(('whistle screenshot (look at it)', shot.exists(), str(shot)))
    cmd(f'setblock {x + 4} {Y} {z + 4} create:blaze_burner[blaze=none]')
    wait_ticks(6)
    lit = nbt(x + 4, Y + 2, z + 4, 'HorizonLit')
    out.append(('with the burner out it stops', '0b' in lit, lit))
    # On the tank's west side: hangs on the wall, facing east (towards the tank).
    ctl('tp', x + 1.5, Y + 1, z + 4.5)
    time.sleep(0.5)
    ctl('look-at', x + 4.0, Y + 1.5, z + 4.5)
    ctl('mouse', 'right', 'click')
    wait_ticks(4)
    wall = block(x + 3, Y + 1, z + 4)
    out.append(('on a tank\'s side it hangs on the wall', 'wall=true' in wall and 'facing=east' in wall, wall))
    ctl('look-at', x + 2.5, Y, z + 6.5)
    ctl('mouse', 'right', 'click')
    wait_ticks(4)
    out.append(('on stone it isn\'t placed', 'whistle' not in block(x + 2, Y, z + 6), block(x + 2, Y, z + 6)))
    return out


CHECKS = {
    'steam_whistle': check_steam_whistle,
    'sequenced_gearshift': check_sequenced_gearshift,
    'flywheel': check_flywheel,
    'crusher_orientations': check_crusher_orientations,
    'vertical_gearbox': check_vertical_gearbox,
    'pump_sneaking': check_pump_sneaking,
    'valve_rotation': check_valve_rotation,
}
SMOKE = []
