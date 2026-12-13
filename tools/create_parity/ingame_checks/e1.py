"""In-game checks of package E1 (engine batch B; see ingame.py, helpers in ingame_lib.py): the inputs
and client behaviour E1 fixed in the engine, checked by a real player in single player."""
from ingame_lib import *  # noqa: F401,F403

SHOTS = Path('/home/benceb/workspaces/horizon/.local/create-95/shots/e1')


def shot(name):
    SHOTS.mkdir(parents=True, exist_ok=True)
    path = SHOTS / f'{name}.png'
    clean_shot(path)
    return path


def player_pos():
    p = ctl('state').get('player', {})
    pos = p.get('pos') or p.get('position') or [0, 0, 0]
    if isinstance(pos, dict):
        pos = [pos.get('x', 0), pos.get('y', 0), pos.get('z', 0)]
    return pos


def check_seat_height():
    """C1-1: a player riding a `minecraft:interaction` sits on top of its box, as vanilla's passenger
    point (0, height, 0) less the player's 0.6 vehicle attachment: feet at the interaction's y for a
    0.6 high one, 0.4 above it for the default 1 high one (the client used to ignore the height)."""
    x, z = 1300, 0
    arena(x, z)
    out = []
    for height, tag in ((0.6, '{height:0.6f,width:0.6f}'), (1.0, '{}')):
        cmd('kill @e[type=minecraft:interaction]')
        at = (x + 4.5, Y + 0.25, z + 4.5)
        cmd(f'summon minecraft:interaction {at[0]} {at[1]} {at[2]} {tag}')
        wait_ticks(4)
        said = cmd('ride @s mount @e[type=minecraft:interaction,limit=1,sort=nearest]')
        wait_ticks(10)
        pos = player_pos()
        want = at[1] + height - 0.6
        out.append((f'feet on an interaction {height} high sit at its y + {height - 0.6:.1f}',
                    abs(pos[1] - want) < 0.02, f'feet y {pos[1]:.3f}, want {want:.3f} ({said})'))
        if height == 0.6:
            shot('seat_interaction')
        ctl('key', 'shift', 'tap')
        wait_ticks(4)
    cmd('kill @e[type=minecraft:interaction]')
    return out


def check_sneak_empty_hand():
    """R1-2: a sneaking player with empty hands right-clicks a redstone link and it turns into a
    receiver (Create's sneak-click); aimed after crouching, since the lower eye moves the ray."""
    x, z = 1340, 0
    arena(x, z)
    out = []
    cmd(f'setblock {x + 4} {Y} {z + 4} create:redstone_link[facing=up,receiver=false]')
    cmd(f'setblock {x + 8} {Y} {z + 4} minecraft:lever[face=floor,facing=north]')
    for target, aim in (((x + 4, Y, z + 4), (x + 4.5, Y + 0.15, z + 4.5)),
                        ((x + 8, Y, z + 4), (x + 8.5, Y + 0.3, z + 4.5))):
        ctl('tp', target[0] + 0.5, Y, target[2] + 2.2)
        time.sleep(0.5)
        to_hand_empty()
        ctl('key', 'shift', 'down')
        time.sleep(0.6)
        ctl('look-at', *aim)
        time.sleep(0.3)
        ctl('mouse', 'right', 'click')
        time.sleep(0.3)
        ctl('key', 'shift', 'up')
        wait_ticks(4)
    link = block(x + 4, Y, z + 4)
    out.append(('a sneaking empty-hand click makes the link a receiver', 'receiver=true' in link, link))
    lever = block(x + 8, Y, z + 4)
    out.append(('the same click flips a vanilla lever', 'powered=true' in lever, lever))
    return out


def check_alt_key():
    """SC1-2: horizon-ctl holds and lets go of Left Alt (Create's tool wheel key)."""
    out = []
    try:
        ctl('key', 'alt', 'down')
        time.sleep(0.3)
        ctl('key', 'alt', 'up')
        out.append(('horizon-ctl knows the alt key', True, 'down and up accepted'))
    except RuntimeError as error:
        out.append(('horizon-ctl knows the alt key', False, str(error)))
    return out


CHECKS = {'e1_seat_height': check_seat_height, 'e1_sneak_empty_hand': check_sneak_empty_hand,
          'e1_alt_key': check_alt_key}
