"""In-game checks of package C1 (see ingame.py; helpers in ingame_lib.py): seats on the ground and on
contraptions, contraption controls and the elevator, by a player's clicks, scrolls and sneaks."""
from ingame_lib import *  # noqa: F401,F403

SHOTS = Path('/home/benceb/workspaces/horizon/.local/create-95/shots/c1')


def shot(name):
    SHOTS.mkdir(parents=True, exist_ok=True)
    path = SHOTS / f'{name}.png'
    clean_shot(path)
    return path


def riding(who='@p'):
    """Whether `who` rides a seat entity (and the command's answer)."""
    said = cmd(f'execute as {who} on vehicle if entity @s[tag=create.seat]')
    return 'passed' in said.lower(), said


def player_pos():
    p = ctl('state').get('player', {})
    return p.get('pos') or p.get('position')


def click_seat(x, y, z, item=None):
    """A right click on the top of the seat block at x y z, from two blocks south."""
    if item:
        hold(item, 1)
    else:
        to_hand_empty()
    ctl('tp', x + 0.5, y, z + 2.5)
    time.sleep(0.4)
    ctl('look-at', x + 0.5, y + 0.5, z + 0.35)
    time.sleep(0.4)
    ctl('mouse', 'right', 'click')
    wait_ticks(4)


def sneak():
    ctl('key', 'shift', 'down')
    wait_ticks(4)
    ctl('key', 'shift', 'up')
    wait_ticks(4)


def check_seat_ground():
    """A player sits on a seat with a click and leaves with sneak; a pig landing on a seat sits on it and a
    player's click takes its place; a dye recolours the seat; seated through a world reload; a broken seat
    puts its sitter off."""
    x, z = 3000, 0
    arena(x, z)
    s = (x + 4, Y, z + 4)
    cmd(f'setblock {s[0]} {s[1]} {s[2]} create:red_seat')
    click_seat(*s)
    sat, said = riding()
    state = ctl('state')
    out = [('a click on a seat seats the player', sat, f'{said} | {json.dumps(state.get("player"))[:300]}')]
    ctl('look', 180, 20)
    time.sleep(0.5)
    shot('seated_ground')
    sneak()
    left, said = riding()
    out.append(('sneaking gets the player off', not left, f'{said} {player_pos()}'))
    wait_ticks(4)
    gone = cmd(f'execute if entity @e[type=interaction,tag=create.seat,x={s[0]},y={s[1]},z={s[2]},distance=..2]')
    out.append(('the empty seat entity goes away', 'passed' not in gone.lower(), gone))
    # A pig dropped onto the seat sits down on it.
    cmd(f'summon minecraft:pig {s[0] + 0.5} {s[1] + 1.2} {s[2] + 0.5}')
    wait_ticks(30)
    pig, said = riding('@e[type=pig,limit=1,sort=nearest]')
    out.append(('a pig landing on a seat sits on it', pig, said))
    ctl('tp', s[0] + 0.5, Y, s[2] + 3.5)
    ctl('look-at', s[0] + 0.5, Y + 0.6, s[2] + 0.5)
    time.sleep(0.6)
    shot('pig_seated')
    click_seat(*s)
    sat, said = riding()
    pig, psaid = riding('@e[type=pig,limit=1,sort=nearest]')
    out.append(('a click on the pig\'s seat puts the player there and the pig off', sat and not pig, f'{said} / {psaid}'))
    sneak()
    cmd('kill @e[type=pig]')
    # A dye of another colour recolours it.
    click_seat(*s, item='minecraft:lime_dye')
    out.append(('lime dye turns the red seat lime', 'lime_seat' in block(*s), block(*s)))
    # Seated through a reload.
    click_seat(*s)
    before, _ = riding()
    reload_world()
    wait_ticks(20)
    after, said = riding()
    out.append(('still seated after a world reload', before and after, f'{before} -> {said} {player_pos()}'))
    # The seat broken under them: off.
    cmd(f'setblock {s[0]} {s[1]} {s[2]} minecraft:air')
    wait_ticks(6)
    off, said = riding()
    out.append(('breaking the seat puts the sitter off', not off, said))
    return out


CHECKS = {'c1_seat_ground': check_seat_ground}
SMOKE = []
