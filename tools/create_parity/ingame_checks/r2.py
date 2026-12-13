"""In-game checks of package R2 (see ingame.py; helpers in ingame_lib.py): the smart observer
(`content_observer`), the threshold switch (`stockpile_switch`), nixie tubes and the linked
controller, by a player's clicks and keys. Each check has its own area far from the others'."""
from ingame_lib import *  # noqa: F401,F403

SHOTS = Path('/home/benceb/workspaces/horizon/.local/create-95/shots/r2')


def shot(name):
    SHOTS.mkdir(parents=True, exist_ok=True)
    path = SHOTS / f'{name}.png'
    clean_shot(path)
    return path


def lit(x, y, z):
    return 'lit=true' in block(x, y, z)


def player_pos():
    p = ctl('state').get('player', {})
    pos = p.get('pos') or p.get('position') or [0, 0, 0]
    if isinstance(pos, dict):
        pos = [pos.get('x', 0), pos.get('y', 0), pos.get('z', 0)]
    return pos


def place_against(item, x, y, z, face):
    """The player places `item` against the `face` side of the block at x y z, from two blocks out."""
    hold(item, 16)
    dx, dz = {'east': (1, 0), 'west': (-1, 0), 'south': (0, 1), 'north': (0, -1)}[face]
    ctl('tp', x + 0.5 + 2.5 * dx, y, z + 0.5 + 2.5 * dz)
    time.sleep(0.5)
    # Turn first: the server places with the look from before `interact` turns the player.
    ctl('look-at-block', x, y, z, face)
    time.sleep(0.3)
    # Sneaking, as players do: a plain click on a chest opens it instead.
    ctl('key', 'shift', 'down')
    time.sleep(0.5)
    ctl('interact', x, y, z, face)
    time.sleep(0.3)
    ctl('key', 'shift', 'up')
    wait_ticks(3)


def check_observer():
    """A player places a smart observer against a chest: it faces the chest, stays off while the chest
    is empty, gives a signal (a lamp lights) once an item is in it, and goes off when it is taken out."""
    x, z = 5200, 0
    arena(x, z)
    c = (x + 4, Y, z + 4)
    cmd(f'setblock {c[0]} {Y} {c[2]} minecraft:chest[facing=south]')
    place_against('create:content_observer', *c, 'east')
    o = (c[0] + 1, Y, c[2])
    placed = block(*o)
    out = [('placed against a chest, the observer faces it (facing=west)',
            'content_observer' in placed and 'facing=west' in placed, placed)]
    cmd(f'setblock {o[0] + 1} {Y} {o[2]} minecraft:redstone_lamp')
    wait_ticks(10)
    out.append(('empty chest: off', 'powered=false' in block(*o) and not lit(o[0] + 1, Y, o[2]), block(*o)))
    cmd(f'item replace block {c[0]} {Y} {c[2]} container.0 with minecraft:cobblestone 5')
    wait_ticks(10)
    out.append(('an item in the chest powers it and the lamp beside it lights',
                'powered=true' in block(*o) and lit(o[0] + 1, Y, o[2]), f'{block(*o)} | {block(o[0] + 1, Y, o[2])}'))
    ctl('tp', o[0] + 0.5, Y + 1, o[2] + 3)
    ctl('look-at', o[0] + 0.5, Y + 0.5, o[2] + 0.5)
    time.sleep(1.5)
    s = shot('observer_on')
    cmd(f'item replace block {c[0]} {Y} {c[2]} container.0 with minecraft:air')
    wait_ticks(12)
    out.append(('emptied, it goes off', 'powered=false' in block(*o), block(*o)))
    out.append(('screenshot (look at it: observer facing the chest, lamp lit)', s.exists(), str(s)))
    return out


def check_threshold():
    """A player places a threshold switch against a chest; 192 items in it (above the default 128)
    power it, 32 (below 64) turn it off; a click opens its screen."""
    x, z = 5400, 0
    arena(x, z)
    c = (x + 4, Y, z + 4)
    cmd(f'setblock {c[0]} {Y} {c[2]} minecraft:chest[facing=south]')
    place_against('create:stockpile_switch', *c, 'east')
    s_ = (c[0] + 1, Y, c[2])
    placed = block(*s_)
    out = [('placed against a chest, the switch faces it', 'stockpile_switch' in placed and 'facing=west' in placed, placed)]
    cmd(f'setblock {s_[0] + 1} {Y} {s_[2]} minecraft:redstone_lamp')
    for i in range(3):
        cmd(f'item replace block {c[0]} {Y} {c[2]} container.{i} with minecraft:cobblestone 64')
    wait_ticks(30)
    on = block(s_[0] + 1, Y, s_[2])
    out.append(('192 items: the lamp beside it lights', 'lit=true' in on, f'{block(*s_)} | {on} | {nbt(*s_)[:200]}'))
    for i in range(3):
        cmd(f'item replace block {c[0]} {Y} {c[2]} container.{i} with minecraft:air')
    cmd(f'item replace block {c[0]} {Y} {c[2]} container.0 with minecraft:cobblestone 32')
    wait_ticks(30)
    off = block(s_[0] + 1, Y, s_[2])
    out.append(('32 items: off again', 'lit=false' in off, f'{block(*s_)} | {off}'))
    to_hand_empty()
    ctl('tp', s_[0] + 0.5, Y, s_[2] + 2.5)
    time.sleep(0.5)
    ctl('look-at', s_[0] + 0.5, Y + 0.3, s_[2] + 1.0)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    time.sleep(1.0)
    status = ctl('status', check=False)
    out.append(('a click opens the threshold switch screen', status.get('screen') not in (None, 'playing'), str(status.get('screen'))))
    path = SHOTS / 'threshold_screen.png'
    SHOTS.mkdir(parents=True, exist_ok=True)
    ctl('screenshot', str(path))
    ctl('close', check=False)
    time.sleep(0.5)
    out.append(('screenshot (look at it: the switch screen with its two marks)', path.exists(), str(path)))
    return out


def check_nixie():
    """A nixie tube shows the signal next to it (RedstoneStrength 15 by a redstone block); a name tag
    used on a row of two writes its text over both (two letters a tube); a dye recolours the row; an
    empty hand clears the text."""
    x, z = 5600, 0
    arena(x, z)
    a, b = (x + 4, Y, z + 4), (x + 4, Y, z + 5)
    for p in (a, b):
        cmd(f'setblock {p[0]} {Y} {p[2]} create:nixie_tube[double_face=floor,facing=north]')
    cmd(f'setblock {a[0] - 1} {Y} {a[2]} minecraft:redstone_block')
    wait_ticks(6)
    data = nbt(*a)
    out = [('a redstone block beside it: RedstoneStrength 15', 'RedstoneStrength: 15' in data, data[:200])]
    cmd(f'setblock {a[0] - 1} {Y} {a[2]} minecraft:air')
    wait_ticks(6)
    hold('minecraft:name_tag[custom_name="Hi!?"]', 1)
    ctl('tp', a[0] + 2.5, Y, a[2] + 0.5)
    time.sleep(0.5)
    # A tube block holds two tubes with a gap at z + 0.5: aim at one of them.
    ctl('look-at', a[0] + 0.5, Y + 0.3, a[2] + 0.25)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(4)
    da, db = nbt(*a), nbt(*b)
    # A floor tube's row runs from behind its facing (`getLeftNixieDirection`): b, south, is first.
    out.append(('a name tag writes its text on both tubes (b index 0, a index 1)',
                'CustomText' in da and 'CustomText' in db and 'CustomTextIndex: 1' in da
                and 'CustomTextIndex: 0' in db and 'Hi!?' in da,
                f'{da[:160]} | {db[:160]}'))
    ctl('tp', a[0] + 2.5, Y + 1, a[2] + 1)
    ctl('look-at', a[0] + 0.5, Y + 0.3, a[2] + 1)
    time.sleep(1.5)
    s1 = shot('nixie_text')
    hold('minecraft:red_dye', 1)
    ctl('tp', a[0] + 2.5, Y, a[2] + 0.5)
    time.sleep(0.5)
    ctl('look-at', a[0] + 0.5, Y + 0.3, a[2] + 0.25)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(4)
    out.append(('a red dye recolours the row', 'red_nixie_tube' in block(*a) and 'red_nixie_tube' in block(*b),
                f'{block(*a)} | {block(*b)} | {nbt(*b)[:120]}'))
    ctl('tp', a[0] + 2.5, Y + 1, a[2] + 1)
    ctl('look-at', a[0] + 0.5, Y + 0.3, a[2] + 1)
    time.sleep(1.5)
    s2 = shot('nixie_red')
    to_hand_empty()
    ctl('tp', a[0] + 2.5, Y, a[2] + 0.5)
    time.sleep(0.5)
    ctl('look-at', a[0] + 0.5, Y + 0.3, a[2] + 0.25)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(4)
    da = nbt(*a)
    out.append(('an empty hand clears the text (back to the signal)', 'CustomText' not in da and 'RedstoneStrength' in da, da[:160]))
    out.append(('screenshots (look at them: "Hi" "!?" in orange, then red)', s1.exists() and s2.exists(), f'{s1} {s2}'))
    return out


def check_controller():
    """A player binds a linked controller's forward key to a receiver link (use on the link, press W),
    turns it on (use in the air) and holds W: the lamp at the receiver lights and the player doesn't
    walk; releasing W turns it off; Escape turns the controller off. On a bookless lectern the controller
    goes onto it; a click uses it (W lights the lamp); a sneaking click takes it off again."""
    x, z = 5800, 0
    arena(x, z)
    rx = (x + 4, Y, z + 4)
    nbt_ = '{FrequencyFirst:{id:"minecraft:diamond",count:1},FrequencyLast:{id:"minecraft:emerald",count:1}}'
    cmd(f'setblock {rx[0]} {Y} {rx[2]} create:redstone_link[facing=up,receiver=true]{nbt_}')
    cmd(f'setblock {rx[0] + 1} {Y} {rx[2]} minecraft:redstone_lamp')
    hold('create:linked_controller', 1)
    ctl('tp', rx[0] + 0.5, Y, rx[2] + 2.2)
    time.sleep(0.5)
    ctl('look-at', rx[0] + 0.5, Y + 0.1, rx[2] + 0.2)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    time.sleep(0.5)
    ctl('key', 'w', 'down')
    wait_ticks(4)
    ctl('key', 'w', 'up')
    wait_ticks(4)
    held = cmd('data get entity @s SelectedItem')
    out = [('use on the link, then W: the forward key takes the link frequencies (slots 0 and 1)',
            'linked_controller_items' in held and 'diamond' in held and 'emerald' in held, held[:260])]
    out.append(('the bind status line', 'bound' in action_bar().lower() or 'key_bound' in action_bar(), action_bar()))
    ctl('look', 0, -80)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    time.sleep(0.5)
    before = player_pos()
    ctl('key', 'w', 'down')
    wait_ticks(15)
    on = lit(rx[0] + 1, Y, rx[2])
    after = player_pos()
    moved = sum((after[i] - before[i]) ** 2 for i in range(3)) ** 0.5
    out.append(('on, holding W lights the lamp at the receiver', on, block(rx[0] + 1, Y, rx[2])))
    out.append(('the player stays put while W is held', moved < 0.05, f'moved {moved:.3f}'))
    ctl('key', 'w', 'up')
    wait_ticks(10)
    out.append(('releasing W turns it off', not lit(rx[0] + 1, Y, rx[2]), block(rx[0] + 1, Y, rx[2])))
    ctl('key', 'escape', 'tap')
    time.sleep(0.5)
    ctl('close', check=False)
    before = player_pos()
    ctl('key', 'w', 'down')
    wait_ticks(10)
    ctl('key', 'w', 'up')
    after = player_pos()
    moved = sum((after[i] - before[i]) ** 2 for i in range(3)) ** 0.5
    out.append(('after Escape, W walks again and the lamp stays off',
                moved > 0.3 and not lit(rx[0] + 1, Y, rx[2]), f'moved {moved:.2f}'))
    # The lectern.
    le = (x + 4, Y, z + 9)
    cmd(f'setblock {le[0]} {Y} {le[2]} minecraft:lectern[facing=south]')
    ctl('tp', le[0] + 0.5, Y, le[2] + 1.6)
    time.sleep(0.5)
    ctl('look-at', le[0] + 0.5, Y + 0.85, le[2] + 0.5)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(4)
    placed = block(*le)
    data = nbt(*le)
    out.append(('used on a bookless lectern, the controller goes onto it (lectern_controller, ControllerData)',
                'lectern_controller' in placed and 'diamond' in data, f'{placed} | {data[:200]}'))
    out.append(('creative keeps the controller in hand', 'linked_controller' in cmd('data get entity @s SelectedItem'), ''))
    ctl('tp', le[0] + 0.5, Y, le[2] + 1.6)
    ctl('look-at', le[0] + 0.5, Y + 0.85, le[2] + 0.5)
    time.sleep(1.0)
    s = shot('lectern_controller')
    to_hand_empty()
    ctl('look-at', le[0] + 0.5, Y + 0.85, le[2] + 0.5)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(6)
    user = nbt(*le)
    ctl('key', 'w', 'down')
    wait_ticks(15)
    on = lit(rx[0] + 1, Y, rx[2])
    ctl('key', 'w', 'up')
    out.append(('a click uses the lectern (User) and W lights the lamp', 'User' in user and on,
                f'{user[:200]} | {block(rx[0] + 1, Y, rx[2])}'))
    wait_ticks(10)
    # While in use the controller takes the sneak key too (as in Create): Escape first.
    ctl('key', 'escape', 'tap')
    time.sleep(0.5)
    ctl('close', check=False)
    wait_ticks(4)
    had = count_of('create:linked_controller')
    ctl('key', 'shift', 'down')
    time.sleep(0.5)
    ctl('look-at', le[0] + 0.5, Y + 0.85, le[2] + 0.5)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    time.sleep(0.3)
    ctl('key', 'shift', 'up')
    wait_ticks(6)
    back = block(*le)
    items = cmd(f'execute if entity @e[type=item,x={le[0]},y={Y},z={le[2]},distance=..3,sort=nearest,nbt={{Item:{{id:"create:linked_controller"}}}}]')
    # The player stands next to it: the dropped controller may already be picked up.
    now = count_of('create:linked_controller')
    out.append(('a sneaking click puts the lectern back and drops the controller (on the ground or picked up)',
                back.startswith('minecraft:lectern') and ('passed' in items.lower() or now > had),
                f'{back} | {items} | controllers {had} -> {now}'))
    out.append(('screenshot (look at it: the controller on the lectern)', s.exists(), str(s)))
    return out


CHECKS = {'r2_observer': check_observer, 'r2_threshold': check_threshold, 'r2_nixie': check_nixie,
          'r2_controller': check_controller}
SMOKE = ['r2_observer', 'r2_controller']
