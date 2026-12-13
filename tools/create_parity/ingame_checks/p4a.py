"""In-game checks of package P4a: the ponder scene groups ported in P4a (see ingame.py and p3.py).

- `ponder_p4a`: a survival player holds W over one item of each of the 16 scene groups (arm, bearings,
  chain drive, chassis, chute, crafter, deployer, fan, funnels, gantry, drill, saw, piston, pulley,
  tunnels, steam). The item's first scene opens and plays to its end (the progress bar fills) with the
  ponder screen still open, so the mod didn't trap; screenshots early, mid-way and at the end.
- `ponder_p4a_all`: the same items; every further scene of the item (D) opens, is sought to its last
  keyframe by a click near the bar's end (which replays every instruction before it) and plays on for
  a few seconds without the screen closing; a screenshot after opening and one after the seek.

Screenshots go to .local/create-95/shots/p4a (CREATE_SHOTS overrides).
"""
import os
import time
from pathlib import Path

from ingame_lib import *  # noqa: F401,F403
from ingame_checks import p3

SHOTS = Path(os.environ.get('CREATE_SHOTS', '/home/benceb/workspaces/horizon/.local/create-95/shots/p4a'))

# (group, item, number of scenes the item lists), in AllCreatePonderScenes' order for the item.
GROUPS = [
    ('arm', 'create:mechanical_arm', 4),
    ('bearing', 'create:windmill_bearing', 2),
    ('bearing_mech', 'create:mechanical_bearing', 3),
    ('bearing_clock', 'create:clockwork_bearing', 1),
    ('sail', 'create:white_sail', 1),
    ('sail_frame', 'create:sail_frame', 1),
    ('chain_drive', 'create:encased_chain_drive', 2),
    ('chassis', 'create:linear_chassis', 2),
    ('chassis_radial', 'create:radial_chassis', 1),
    ('super_glue', 'create:super_glue', 1),
    ('chute', 'create:chute', 3),
    ('crafter', 'create:mechanical_crafter', 3),
    ('deployer', 'create:deployer', 5),
    ('fan', 'create:encased_fan', 2),
    ('funnel', 'create:andesite_funnel', 6),
    ('gantry', 'create:gantry_carriage', 4),
    ('gantry_shaft', 'create:gantry_shaft', 1),
    ('drill', 'create:mechanical_drill', 2),
    ('saw', 'create:mechanical_saw', 3),
    ('piston', 'create:mechanical_piston', 3),
    ('pulley', 'create:rope_pulley', 4),
    ('tunnel', 'create:andesite_tunnel', 1),
    ('tunnel_brass', 'create:brass_tunnel', 2),
    ('steam_whistle', 'create:steam_whistle', 1),
    ('steam_engine', 'create:steam_engine', 1),
]
# One item per scene group (the 16 Java files) for the play-to-the-end check.
FULL = ['arm', 'bearing_mech', 'chain_drive', 'chassis', 'chute', 'crafter', 'deployer', 'fan', 'funnel',
        'gantry', 'drill', 'saw', 'piston', 'pulley', 'tunnel', 'steam_engine']


def shot(name):
    SHOTS.mkdir(parents=True, exist_ok=True)
    path = SHOTS / f'{name}.png'
    ctl('screenshot', str(path))
    return str(path)


def give_items():
    cmd('gamerule send_command_feedback false')
    cmd('clear @s')
    for i, (_, item, _) in enumerate(GROUPS):
        slot = f'inventory.{i}' if i < 27 else f'hotbar.{i - 27}'
        cmd(f'item replace entity @s {slot} with {item} 1')
    time.sleep(0.5)


def full_px():
    w, _ = p3.gui_size()
    return int(220 * 1280 / w)


def play_to_end(name, timeout):
    """Waits until the progress bar is full or the screen closes. Returns (finished, seconds, screen)."""
    full = full_px()
    start = time.time()
    screen = p3.screen_id()
    mid_shot = False
    while time.time() - start < timeout:
        time.sleep(2.0)
        screen = p3.screen_id()
        if screen in ('inventory', None, 'playing'):
            return False, time.time() - start, screen
        fill = p3.bar_fill(shot(f'{name}_progress'))
        if not mid_shot and fill >= full // 2:
            shot(f'{name}_b_mid')
            mid_shot = True
        if fill >= full - 2:
            return True, time.time() - start, screen
    return False, time.time() - start, screen


def _only(groups):
    """`CREATE_P4A_ONLY=sail,pulley` limits a run to those groups."""
    only = [g for g in os.environ.get('CREATE_P4A_ONLY', '').split(',') if g]
    return [g for g in groups if not only or g in only]


def ponder_p4a():
    out = []
    cmd('gamemode survival')
    give_items()
    items = {g: item for g, item, _ in GROUPS}
    for group in _only(FULL):
        item = items[group]
        opened = p3.hold_w_to_open(item)
        if not opened:
            out.append((f'holding W over {item} opens its first scene', False, f'screen {p3.screen_id()}'))
            ctl('close', check=False)
            continue
        time.sleep(1.5)
        shot(f'{group}_0_a_start')
        done, secs, screen = play_to_end(f'{group}_0', 150)
        shot(f'{group}_0_c_end')
        try:
            os.remove(SHOTS / f'{group}_0_progress.png')
        except OSError:
            pass
        out.append((f'{item}: the first scene plays to its end', done, f'{secs:.0f} s, screen {screen}'))
        ctl('key', 'e', 'tap')
        time.sleep(1.0)
    ctl('close', check=False)
    cmd('gamemode creative')
    return out


def ponder_p4a_all():
    out = []
    cmd('gamemode survival')
    give_items()
    w, h = p3.gui_size()
    bar_x0 = w / 2 - 110
    for group, item, count in GROUPS:
        if group not in _only([group]):
            continue
        opened = p3.hold_w_to_open(item)
        if not opened:
            out.append((f'holding W over {item} opens its scenes', False, f'screen {p3.screen_id()}'))
            ctl('close', check=False)
            continue
        ok, notes = True, []
        for n in range(count):
            if n > 0:
                ctl('key', 'd', 'tap')
            time.sleep(2.5)
            shot(f'all_{group}_{n}_a_open')
            # Seek near the end: replays every instruction up to the last keyframe.
            ctl('click-at', bar_x0 + (w - 2 * bar_x0) * 0.985, h - 25)
            time.sleep(3.0)
            fill = p3.bar_fill(shot(f'all_{group}_{n}_b_sought'))
            screen = p3.screen_id()
            alive = screen not in ('inventory', None, 'playing')
            notes.append(f'{n}:{fill}px')
            if not alive:
                ok = False
                notes.append(f'closed after scene {n} ({screen})')
                break
        out.append((f'{item}: all {count} scenes open, seek to their end and keep playing', ok, ', '.join(notes)))
        ctl('key', 'e', 'tap')
        time.sleep(1.0)
    ctl('close', check=False)
    cmd('gamemode creative')
    return out


CHECKS = {'ponder_p4a': ponder_p4a, 'ponder_p4a_all': ponder_p4a_all}
