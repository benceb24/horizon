"""In-game checks of package P4b: the ponder scene groups ported in P4b (see ingame.py, p3.py and p4a.py).

- `ponder_p4b`: a survival player holds W over one item of each of the 18 scene groups (spout, drain, pump,
  hose pulley, fluid tank, pipes, portable fluid interface, track, track observer, packager, chain conveyor
  and frogport, stock link, stock ticker, redstone, detectors, display link, ejector, elevator). The item's
  first scene opens and plays to its end (the progress bar fills) with the ponder screen still open, so the
  mod didn't trap; screenshots at the start, mid-way and at the end.
- `ponder_p4b_all`: every item P4b registers scenes for; every scene of the item (D steps on) opens, is
  sought to the middle and then to its last keyframe by clicks on the bar (each replays every instruction
  before it) and plays on without the screen closing; screenshots after opening, at the middle and at the
  end (three times per scene).

Screenshots go to .local/create-95/shots/p4b (CREATE_SHOTS overrides). `CREATE_P4B_ONLY=a,b` limits a run
to those groups.
"""
import os
import time
from pathlib import Path

from ingame_lib import *  # noqa: F401,F403
from ingame_checks import p3

SHOTS = Path(os.environ.get('CREATE_SHOTS', '/home/benceb/workspaces/horizon/.local/create-95/shots/p4b'))

# (group, item, number of scenes the item lists), in AllCreatePonderScenes' order for the item.
GROUPS = [
    ('spout', 'create:spout', 1),
    ('drain', 'create:item_drain', 1),
    ('pump', 'create:mechanical_pump', 2),
    ('hose', 'create:hose_pulley', 3),
    ('tank', 'create:fluid_tank', 2),
    ('tank_creative', 'create:creative_fluid_tank', 2),
    ('pipe', 'create:fluid_pipe', 3),
    ('copper_casing', 'create:copper_casing', 1),
    ('valve', 'create:fluid_valve', 1),
    ('smart_pipe', 'create:smart_fluid_pipe', 1),
    ('pfi', 'create:portable_fluid_interface', 1),
    ('track', 'create:track', 3),
    ('track_observer', 'create:track_observer', 1),
    ('packager', 'create:packager', 2),
    ('chain_conveyor', 'create:chain_conveyor', 1),
    ('frogport', 'create:package_frogport', 1),
    ('stock_link', 'create:stock_link', 1),
    ('stock_ticker', 'create:stock_ticker', 2),
    ('sticker', 'create:sticker', 1),
    ('contact', 'create:redstone_contact', 1),
    ('pulse_extender', 'create:pulse_extender', 1),
    ('pulse_repeater', 'create:pulse_repeater', 1),
    ('latch', 'create:powered_latch', 1),
    ('toggle_latch', 'create:powered_toggle_latch', 1),
    ('analog_lever', 'create:analog_lever', 1),
    ('nixie', 'create:nixie_tube', 1),
    ('redstone_link', 'create:redstone_link', 1),
    ('lamp', 'create:rose_quartz_lamp', 1),
    ('pulse_timer', 'create:pulse_timer', 1),
    ('smart_observer', 'create:content_observer', 1),
    ('threshold_switch', 'create:stockpile_switch', 1),
    ('display_link', 'create:display_link', 2),
    ('display_board', 'create:display_board', 1),
    ('ejector', 'create:weighted_ejector', 3),
    ('elevator', 'create:elevator_pulley', 2),
]
# One item per scene group (the 18 Java files) for the play-to-the-end check.
FULL = ['spout', 'drain', 'pump', 'hose', 'tank', 'pipe', 'pfi', 'track', 'track_observer', 'packager',
        'chain_conveyor', 'stock_link', 'stock_ticker', 'analog_lever', 'smart_observer', 'display_link',
        'ejector', 'elevator']


def shot(name):
    SHOTS.mkdir(parents=True, exist_ok=True)
    path = SHOTS / f'{name}.png'
    ctl('screenshot', str(path))
    return str(path)


def give_items(groups):
    """The groups' items in the inventory (36 slots at most)."""
    cmd('gamerule send_command_feedback false')
    cmd('clear @s')
    for i, (_, item, _) in enumerate(groups):
        slot = f'inventory.{i}' if i < 27 else f'hotbar.{i - 27}'
        cmd(f'item replace entity @s {slot} with {item} 1')
    time.sleep(0.5)


def batches(groups, n=36):
    return [groups[i:i + n] for i in range(0, len(groups), n)]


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
    only = [g for g in os.environ.get('CREATE_P4B_ONLY', '').split(',') if g]
    return [g for g in groups if not only or g in only]


def ponder_p4b():
    out = []
    cmd('gamemode survival')
    items = {g: item for g, item, _ in GROUPS}
    chosen = [(g, items[g], 1) for g in _only(FULL)]
    for batch in batches(chosen):
        give_items(batch)
        for group, item, _ in batch:
            opened = p3.hold_w_to_open(item)
            if not opened:
                out.append((f'holding W over {item} opens its first scene', False, f'screen {p3.screen_id()}'))
                ctl('close', check=False)
                continue
            time.sleep(1.5)
            shot(f'{group}_0_a_start')
            done, secs, screen = play_to_end(f'{group}_0', 180)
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


def ponder_p4b_all():
    out = []
    cmd('gamemode survival')
    w, h = p3.gui_size()
    bar_x0 = w / 2 - 110
    chosen = [g for g in GROUPS if g[0] in _only([g[0]])]
    for batch in batches(chosen):
        give_items(batch)
        for group, item, count in batch:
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
                # Seek to the middle, then near the end: each replays every instruction before it.
                ctl('click-at', bar_x0 + (w - 2 * bar_x0) * 0.5, h - 25)
                time.sleep(2.0)
                shot(f'all_{group}_{n}_b_mid')
                ctl('click-at', bar_x0 + (w - 2 * bar_x0) * 0.985, h - 25)
                time.sleep(3.0)
                fill = p3.bar_fill(shot(f'all_{group}_{n}_c_sought'))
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


CHECKS = {'ponder_p4b': ponder_p4b, 'ponder_p4b_all': ponder_p4b_all}
SMOKE = []
