#!/usr/bin/env python3
"""In-game check of the moving structure carry and seats, with the structure demo mod.

Runs a real single-player game (horizon-ctl, offscreen on its own Xvfb) with structdemo.hmod and plays
the demo's scenes as a player would:

- fast: the floor slides 2 blocks a tick east. The player stands on it, then walks, then jumps; a
  NoAI pig and a stick lie on it. Afterwards each must still be on the floor.
- turn: the floor goes 1 block a tick through a 90 degree left turn. Once standing, once seated on
  the floor's seat (an interaction entity kept on it by structure_attach_entity), with a pig seated
  too: the player must stay put in the floor's frame and turn their view with it.

Smoothness is measured from the game's per-frame log (HORIZON_STRUCTURE_FRAME_LOG): the player's drawn
position in the structure's frame must not jump between frames while standing or seated.

    python3 fork-mods/structure-demo/ingame_check.py --target <dir with horizon-client, horizon-ctl,
        horizon-wasm-std.wasm> --display :117 --shots <dir>

Everything the game writes goes under the checkout's .local/e0-ingame (or --work).
"""
import argparse
import json
import math
import os
import re
import shutil
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
Y = 120


class Game:
    def __init__(self, args):
        self.target = Path(args.target)
        self.work = Path(args.work)
        self.socket = Path(args.socket)
        self.display = args.display
        self.shots = Path(args.shots)
        self.xvfb = None

    def ctl(self, *a, check=True, timeout=120):
        out = subprocess.run([str(self.target / 'horizon-ctl'), '--socket', str(self.socket), *map(str, a)],
                             capture_output=True, text=True, timeout=timeout)
        text = out.stdout.strip()
        try:
            value = json.loads(text.splitlines()[-1]) if text else {}
        except json.JSONDecodeError:
            value = {'raw': text}
        if check and isinstance(value, dict) and 'error' in value:
            raise RuntimeError(f'{a}: {value["error"]}')
        return value

    def cmd(self, line):
        return ' '.join(self.ctl('command', line).get('chat', []))

    def up(self, resources):
        shutil.rmtree(self.work, ignore_errors=True)
        game = self.work / 'game'
        (game / 'horizon-mods').mkdir(parents=True)
        shutil.copy2(HERE / 'target/horizon-mod/structdemo.hmod', game / 'horizon-mods/structdemo.hmod')
        (game / 'horizon-mods.txt').write_text('mod.structdemo:true\n')
        (game / 'options.txt').write_text('renderDistance:6\nsimulationDistance:6\n')
        env = dict(os.environ, DISPLAY=self.display, HORIZON_NO_AUDIO='1', HORIZON_LAUNCHER_NO_SELF_UPDATE='1',
                   HORIZON_STRUCTURE_FRAME_LOG='1')
        for key in ('HORIZON_HOME', 'HORIZON_LAUNCHER_HOME', 'XDG_DATA_HOME', 'XDG_CONFIG_HOME'):
            (self.work / 'home' / key).mkdir(parents=True)
            env[key] = str(self.work / 'home' / key)
        if not Path(f'/tmp/.X11-unix/X{self.display[1:]}').exists():
            self.xvfb = subprocess.Popen(['Xvfb', self.display, '-screen', '0', '1280x720x24', '-nolisten', 'tcp'],
                                         stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                                         start_new_session=True)
            time.sleep(1)
        subprocess.run([str(self.target / 'horizon-ctl'), '--socket', str(self.socket), 'launch', '--world', 'e0',
                        '--creative', '--offscreen', '--wait', '--game', str(self.target / 'horizon-client'),
                        '--resources', str(resources), '--game-dir', str(game)],
                       env=env, cwd=game, check=True, stdout=subprocess.DEVNULL, timeout=900)
        for line in ('gamerule advance_time false', 'gamerule spawn_mobs false', 'time set noon',
                     'gamerule spawn_monsters false'):
            self.cmd(line)

    def relaunch(self, resources):
        """Saves, quits and opens the same world again."""
        self.ctl('quit', check=False, timeout=120)
        self.wait_gone(120)
        log = self.work / 'home' / 'HORIZON_HOME' / 'logs' / 'latest.log'
        if log.exists():
            shutil.copy2(log, self.work / 'before-reload.log')
        game = self.work / 'game'
        env = dict(os.environ, DISPLAY=self.display, HORIZON_NO_AUDIO='1', HORIZON_LAUNCHER_NO_SELF_UPDATE='1',
                   HORIZON_STRUCTURE_FRAME_LOG='1')
        for key in ('HORIZON_HOME', 'HORIZON_LAUNCHER_HOME', 'XDG_DATA_HOME', 'XDG_CONFIG_HOME'):
            env[key] = str(self.work / 'home' / key)
        subprocess.run([str(self.target / 'horizon-ctl'), '--socket', str(self.socket), 'launch', '--world', 'e0',
                        '--creative', '--offscreen', '--wait', '--game', str(self.target / 'horizon-client'),
                        '--resources', str(resources), '--game-dir', str(game)],
                       env=env, cwd=game, check=True, stdout=subprocess.DEVNULL, timeout=900)

    def down(self):
        try:
            self.ctl('quit', check=False, timeout=60)
        except Exception:
            pass
        if self.xvfb:
            self.xvfb.terminate()

    def wait_gone(self, limit):
        """Until no game answers on the socket (a quitting game saves first)."""
        import socket as sk
        end = time.time() + limit
        while time.time() < end:
            s = sk.socket(sk.AF_UNIX, sk.SOCK_STREAM)
            try:
                s.connect(str(self.socket))
            except OSError:
                return
            finally:
                s.close()
            time.sleep(0.5)
        raise RuntimeError(f'the game on {self.socket} did not quit in {limit} s')

    def log_lines(self):
        # The game's own log (HORIZON_HOME/logs/latest.log); the copy beside the socket is
        # only written by some launches.
        log = self.work / 'home' / 'HORIZON_HOME' / 'logs' / 'latest.log'
        return log.read_text(errors='replace').splitlines() if log.exists() else []

    def shot(self, name):
        self.shots.mkdir(parents=True, exist_ok=True)
        path = self.shots / f'{name}.png'
        self.ctl('key', 'f1', 'tap', check=False)
        self.ctl('screenshot', str(path), check=False)
        self.ctl('key', 'f1', 'tap', check=False)
        return path

    def state(self):
        s = self.ctl('state')
        p = s.get('position') if isinstance(s, dict) else None
        if isinstance(p, dict):
            s['position'] = [p.get('x'), p.get('y'), p.get('z')]
        if isinstance(s, dict) and 'yaw' not in s and isinstance(s.get('player'), dict):
            s.update(s['player'])
        return s

    def entity_pos(self, selector):
        text = self.cmd(f'data get entity {selector} Pos')
        nums = re.findall(r'(-?\d+(?:\.\d+)?(?:E-?\d+)?)d', text)
        return [float(v) for v in nums[:3]] if len(nums) >= 3 else None

    def structure(self):
        """The first demo structure's pivot from /structdemo status."""
        text = self.cmd('structdemo status')
        m = re.search(r'blocks at (-?[\d.]+) (-?[\d.]+) (-?[\d.]+)', text)
        return [float(v) for v in m.groups()] if m else None


def frames(lines, since):
    """Parsed structure-frame lines after index `since`: (t, pose, heading, player, local, yaw, riding)."""
    out = []
    pat = re.compile(r'structure-frame ([\d.]+) #\d+ alpha [\d.]+ pose (\S+) (\S+) (\S+) heading (\S+) '
                     r'player Some\(\[([^\]]+)\]\) local Some\(\[([^\]]+)\]\) yaw (\S+) riding (\S+)')
    for line in lines[since:]:
        m = pat.search(line)
        if not m:
            continue
        g = m.groups()
        out.append((float(g[0]), [float(v) for v in g[1:4]], float(g[4]),
                    [float(v) for v in g[5].split(',')], [float(v) for v in g[6].split(',')], float(g[7]), g[8]))
    return out


def worst_step(fs, moving_only=True):
    """The largest frame-to-frame change of the player's position in the structure's frame, among
    frames where the structure moved, and how many such frames there were."""
    worst, n = 0.0, 0
    for a, b in zip(fs, fs[1:]):
        if moving_only and math.dist(a[1], b[1]) < 1e-6 and abs(a[2] - b[2]) < 1e-6:
            continue
        if math.dist(a[3], b[3]) > 8:  # a teleport or another structure's line
            continue
        n += 1
        worst = max(worst, math.dist(a[4], b[4]))
    return worst, n


def check_fast(g, out):
    bx, bz = 0, 0
    g.cmd(f'forceload add {bx - 16} {bz - 16} {bx + 120} {bz + 16}')
    g.cmd(f'fill {bx - 4} {Y - 4} {bz - 3} {bx + 100} {Y - 4} {bz + 3} minecraft:stone')
    g.cmd(f'fill {bx - 4} {Y} {bz - 3} {bx + 100} {Y + 6} {bz + 3} minecraft:air')
    g.ctl('tp', bx + 0.5, Y + 3, bz + 4.5)
    time.sleep(1)
    print(g.cmd('structdemo poses'))  # the server's poses into the log through Host::log
    print(g.cmd(f'structdemo fast {bx} {Y} {bz} 40'))
    # On the floor: the player in the middle, a NoAI pig and a stick on the corners.
    g.ctl('tp', bx + 0.5, Y + 2, bz + 0.5)
    g.cmd(f'summon pig {bx + 1.5} {Y + 2} {bz + 1.5} {{NoAI:1b,Tags:["e0"]}}')
    g.cmd(f'summon item {bx - 0.5} {Y + 2.1} {bz - 0.5} {{Item:{{id:"minecraft:stick",count:1}},Tags:["e0"],PickupDelay:32767}}')
    g.ctl('look', 90, 55)  # facing west, against the motion, looking down: the floor, pig and stick in view
    since = len(g.log_lines())
    t0 = time.time()
    samples = []
    walked = jumped = False
    shot_mid = None
    # Hold (60 ticks) + 40 moving + 20 rest: watch until the floor has stopped.
    while time.time() - t0 < 30:
        s = g.state()
        samples.append((time.time() - t0, s.get('position'), s.get('on_ground')))
        pivot = g.structure()
        if pivot and pivot[0] > bx + 10 and not walked:
            g.ctl('move', 'right', 0.2)  # walk a step across the 3-wide floor (north) while it moves
            walked = True
        elif pivot and pivot[0] > bx + 30 and not jumped:
            g.ctl('jump')
            jumped = True
        elif pivot and pivot[0] > bx + 50 and shot_mid is None:
            shot_mid = g.shot('fast_moving')
        if pivot and pivot[0] >= bx + 80 and jumped:
            break
    time.sleep(0.3)
    pivot = g.structure()
    s = g.state()
    p = s.get('position')
    fs = frames(g.log_lines(), since)
    on = pivot and p and abs(p[0] - pivot[0]) <= 1.6 and abs(p[2] - pivot[2]) <= 1.6 and pivot[1] + 0.4 < p[1] < pivot[1] + 2.6  # on the floor or its stairs
    out.append(('fast: the player stood, walked and jumped on a floor at 2 blocks a tick and is still on it',
                bool(on), f'pivot {pivot} player {p} walked {walked} jumped {jumped}'))
    pig = g.entity_pos('@e[type=pig,tag=e0,limit=1]')
    item = g.entity_pos('@e[type=item,tag=e0,limit=1]')
    for name, pos in (('pig', pig), ('stick', item)):
        ok = pivot and pos and abs(pos[0] - pivot[0]) <= 1.6 and abs(pos[2] - pivot[2]) <= 1.6 and pos[1] >= pivot[1] + 0.4
        out.append((f'fast: the {name} lying on it is still on it', bool(ok), f'pivot {pivot} {name} {pos}'))
    still = [f for f in fs]
    worst, n = worst_step(still)
    out.append(('fast: per-frame log captured while it moved', n > 20, f'{n} moving frames'))
    # Standing still (before the walk): the drawn player keeps its place in the floor's frame.
    out.append(('fast: no jitter: largest frame-to-frame step of the player in the floor\'s frame (walk/jump included) < 0.6',
                worst < 0.6, f'{worst:.4f} over {n} frames'))
    print(g.cmd('structdemo poses'))
    logged = [l for l in g.log_lines()[since:] if '[structdemo] structdemo pose #' in l]
    out.append(('Host::log: the mod\'s per-tick pose lines are in the game log, tagged with the mod',
                len(logged) > 40, f'{len(logged)} lines, e.g. {logged[len(logged) // 2] if logged else None}'))
    g.cmd('kill @e[tag=e0]')
    g.cmd('structdemo stop')
    return fs


def check_seated_mob(g, out):
    """A mob riding a seat stays on it through the turn, on the server and in the window."""
    bx, bz = 0, 220
    g.cmd(f'forceload add {bx - 16} {bz - 48} {bx + 48} {bz + 16}')
    g.cmd(f'fill {bx - 4} {Y} {bz - 40} {bx + 40} {Y + 6} {bz + 4} minecraft:air')
    g.ctl('tp', bx + 0.5, Y + 3, bz + 6.5)
    time.sleep(1)
    print(g.cmd(f'structdemo turn {bx} {Y} {bz}'))
    g.cmd(f'summon pig {bx - 0.5} {Y + 2} {bz + 1.5} {{NoAI:1b,Tags:["e0m"]}}')
    print(g.cmd('ride @e[type=pig,tag=e0m,limit=1] mount @e[type=interaction,limit=1,sort=nearest]'))
    t0 = time.time()
    worst, seen = 0.0, 0
    while time.time() - t0 < 25:
        # Seat and rider from one command (one tick): separate reads would be ticks apart.
        text = g.cmd('structdemo status')
        m = re.search(r'blocks at (-?[\d.]+) (-?[\d.]+) (-?[\d.]+)', text)
        pivot = [float(v) for v in m.groups()] if m else None
        r = re.search(r'seat \d+ at Some\(\[(-?[\d.]+), (-?[\d.]+), (-?[\d.]+)\]\) kept at \S+ \S+ \S+ '
                      r'riders \[\[(-?[\d.]+), (-?[\d.]+), (-?[\d.]+)\]', text)
        if r:
            v = [float(x) for x in r.groups()]
            worst = max(worst, math.dist([v[0], v[2]], [v[3], v[5]]))
            seen += 1
        if pivot and pivot[2] < bz - 10 and not getattr(g, '_mob_shot', False):
            g.ctl('tp', pivot[0] + 4.5, Y + 4, pivot[2] + 4.5)
            g.ctl('look', 135, 25)
            time.sleep(0.4)
            g.shot('turn_seated_pig')
            g._mob_shot = True
        if pivot and pivot[2] <= bz - 27.5:
            break
        time.sleep(0.2)
    out.append(('seat: a pig riding the seat stays with it through the turn (server)', seen > 5 and worst < 0.3,
                f'largest pig-seat distance {worst:.3f} over {seen} reads'))
    g.cmd('kill @e[tag=e0m]')
    g.cmd('structdemo stop')


def check_vehicle_teleport(g, out):
    """Item 5: a passenger follows a vehicle moved with entity_teleport_to."""
    bx, bz = 40, 0
    g.cmd(f'forceload add {bx - 16} {bz - 16} {bx + 32} {bz + 16}')
    g.cmd(f'fill {bx - 2} {Y - 1} {bz - 2} {bx + 20} {Y - 1} {bz + 2} minecraft:stone')
    g.cmd(f'summon minecart {bx + 0.5} {Y} {bz + 0.5} {{Tags:["e0v"],Passengers:[{{id:"minecraft:pig",NoAI:1b,Tags:["e0v"]}}]}}')
    time.sleep(0.5)
    said = g.cmd(f'structdemo carry {bx} {Y} {bz} 10')
    m = re.search(r'vehicle at Some\(\[(-?[\d.]+), (-?[\d.]+), (-?[\d.]+)\]\)', said)
    r = re.search(r'rider \d+ at Some\(\[(-?[\d.]+), (-?[\d.]+), (-?[\d.]+)\]\) riding true', said)
    ok = bool(m and r) and abs(float(m.group(1)) - (bx + 10.5)) < 0.1 and math.dist(
        [float(m.group(1)), float(m.group(3))], [float(r.group(1)), float(r.group(3))]) < 0.5
    out.append(('vehicle teleport: the pig in a minecart moved with entity_teleport_to is still riding, beside it',
                ok, said))
    g.cmd('kill @e[tag=e0v]')


def check_thrown(g, out):
    """Item 5: spawn_entity with SpawnBody::Thrown makes a flying snowball."""
    bx, bz = 40, 20
    g.cmd(f'forceload add {bx - 16} {bz - 16} {bx + 16} {bz + 16}')
    said = g.cmd(f'structdemo throw {bx} {Y + 10} {bz}')
    pos = g.entity_pos('@e[type=snowball,limit=1,sort=nearest]')
    out.append(('thrown: spawn_entity with SpawnBody::Thrown made a snowball',
                'spawned Some(' in said and pos is not None, f'{said} | snowball at {pos}'))


def check_turn(g, out, seated):
    bx, bz = 0, 40 if not seated else 100
    g.cmd(f'forceload add {bx - 16} {bz - 48} {bx + 48} {bz + 16}')
    g.cmd(f'fill {bx - 4} {Y} {bz - 40} {bx + 40} {Y + 6} {bz + 4} minecraft:air')
    g.ctl('tp', bx + 0.5, Y + 3, bz + 4.5)
    time.sleep(1)
    print(g.cmd(f'structdemo turn {bx} {Y} {bz}'))
    tag = 'seated' if seated else 'standing'
    if seated:
        g.ctl('tp', bx - 0.5, Y + 2, bz + 2.5)
        time.sleep(0.5)
        print(g.cmd('ride @s mount @e[type=interaction,limit=1,sort=nearest]'))
    else:
        g.ctl('tp', bx + 0.5, Y + 2, bz + 0.5)
    g.ctl('look', -90, 15)  # facing east, the way it goes
    time.sleep(0.5)
    yaw0 = g.state().get('yaw')
    since = len(g.log_lines())
    t0 = time.time()
    shot = None
    while time.time() - t0 < 30:
        pivot = g.structure()
        if pivot and pivot[2] < bz - 6 and shot is None:
            shot = g.shot(f'turn_{tag}')
        if pivot and pivot[2] <= bz - 27.5:
            break
        time.sleep(0.2)
    time.sleep(0.3)
    s = g.state()
    p, yaw1 = s.get('position'), s.get('yaw')
    pivot = g.structure()
    fs = frames(g.log_lines(), since)
    turned = (yaw1 - yaw0) if (yaw0 is not None and yaw1 is not None) else None
    # A quarter turn to the left (east to north) is yaw -90.
    out.append((f'turn ({tag}): the view turned with the floor (about -90)',
                turned is not None and abs(turned + 90) < 8, f'yaw {yaw0} -> {yaw1}'))
    on = pivot and p and math.dist([p[0], p[2]], [pivot[0], pivot[2]]) <= 2.3
    out.append((f'turn ({tag}): still on the floor after the turn', bool(on), f'pivot {pivot} player {p}'))
    worst, n = worst_step(fs)
    # Standing, the turned boxes of the blocks beside the player nudge it up to ~0.12 a tick
    # between quarter turns (a documented limit), so one long frame may show that much.
    limit = 0.05 if seated else 0.15
    out.append((f'turn ({tag}): no jitter: largest frame-to-frame step in the floor\'s frame < {limit}',
                n > 20 and worst < limit, f'{worst:.4f} over {n} frames'))
    if seated:
        g.ctl('key', 'shift', 'tap', check=False)
    g.cmd('structdemo stop')
    return fs


def check_reload(g, out, resources):
    """A seat kept on a structure is found again after the world is saved and opened again."""
    bx, bz = 0, 160
    g.cmd(f'forceload add {bx - 16} {bz - 16} {bx + 16} {bz + 16}')
    g.cmd(f'fill {bx - 4} {Y} {bz - 3} {bx + 4} {Y + 6} {bz + 3} minecraft:air')
    g.ctl('tp', bx + 0.5, Y + 3, bz + 4.5)
    time.sleep(1)
    print(g.cmd(f'structdemo fast {bx} {Y} {bz} 4000'))
    time.sleep(1)
    before = g.cmd('structdemo status')
    g.relaunch(resources)
    g.ctl('tp', bx + 0.5, Y + 3, bz + 4.5)
    time.sleep(2)
    after = g.cmd('structdemo status')
    m = re.search(r'seat \d+ at Some\(\[(-?[\d.]+), (-?[\d.]+), (-?[\d.]+)\]\) kept at (-?[\d.]+) (-?[\d.]+) (-?[\d.]+)', after)
    ok = bool(m) and math.dist([float(v) for v in m.groups()[:3]], [float(v) for v in m.groups()[3:]]) < 0.05
    out.append(('reload: the seat is attached again after a save and reload, where the structure keeps it',
                ok, f'before: {before} | after: {after}'))
    g.cmd('structdemo stop')


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--target', required=True)
    ap.add_argument('--resources', default='/srv/homeserver/minecraft/horizon/resources')
    ap.add_argument('--display', default=':117')
    ap.add_argument('--socket', default=f'/tmp/claude-{os.getuid()}/e0.sock')
    ap.add_argument('--work', default=str(HERE.parents[1] / '.local/e0-ingame'))
    ap.add_argument('--shots', default=str(HERE.parents[1] / '.local/e0-ingame-shots'))
    ap.add_argument('--only', nargs='*')
    args = ap.parse_args()
    g = Game(args)
    out = []
    try:
        g.up(args.resources)
        only = set(args.only or ['fast', 'turn', 'seated', 'mob', 'vehicle', 'thrown', 'reload'])
        if 'fast' in only:
            check_fast(g, out)
        if 'turn' in only:
            check_turn(g, out, seated=False)
        if 'seated' in only:
            check_turn(g, out, seated=True)
        if 'mob' in only:
            check_seated_mob(g, out)
        if 'vehicle' in only:
            check_vehicle_teleport(g, out)
        if 'thrown' in only:
            check_thrown(g, out)
        if 'reload' in only:
            check_reload(g, out, args.resources)
    except Exception as e:
        out.append(('the checks went on', False, f'error: {e}'))
    finally:
        before = Path(args.work) / 'before-reload.log'
        lines = (before.read_text(errors='replace').splitlines() if before.exists() else []) + g.log_lines()
        (Path(args.work) / 'frames.log').write_text('\n'.join(l for l in lines if 'structure-frame' in l or 'structdemo' in l))
        g.down()
    bad = 0
    for what, ok, detail in out:
        print(f'{"PASS" if ok else "FAIL"} {what} [{detail}]')
        bad += not ok
    sys.exit(1 if bad else 0)


if __name__ == '__main__':
    main()
