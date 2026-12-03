#!/usr/bin/env python3
"""Player-action parity: the same scripted player input played in real Create (a NeoForge 1.21.1 client with
Create 6.0.10, single player) and in Horizon with the Create port (single player), the worlds compared step by
step. Real Create decides what is right.

    python3 tools/create_parity/player.py up [--side java|horizon]     # start the clients (own displays: Java on a GPU Weston/Xwayland when possible, else Xvfb)
    python3 tools/create_parity/player.py run [NAME|FEATURE ...] [--side java|horizon]
    python3 tools/create_parity/player.py compare [NAME ...]           # verdicts + PLAYER_REPORT.md from saved runs
    python3 tools/create_parity/player.py down [--side java|horizon]

Scenarios: tools/create_parity/player_scenarios/*.yaml (README.md, "Player-action scenarios"). Each side's
run is saved in .local/create-player/runs/<side>/<name>.json, so a Horizon rerun after a fix compares against
the saved Java run without starting Java again. Screenshots stay in .local/create-player/shots (Minecraft's
and Create's art: never committed).

Java: mods/horizon/src/create-player-driver, a client mod that takes JSON lines on 127.0.0.1:$CREATE_PLAYER_PORT and
presses the client's own key mappings (use, attack, sneak, movement, hotbar) and turns the camera; commands run
only for setup and reads. Horizon: horizon-ctl's control socket (look-at, mouse, key), the same actions.
"""
import argparse
import json
import os
import re
import shutil
import socket
import subprocess
import sys
import threading
import time
from pathlib import Path

import yaml

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(HERE.parent))
import normalize  # noqa: E402
import snbt  # noqa: E402

ROOT = HERE.parents[1]
WORK = Path(os.environ.get('CREATE_PLAYER_WORK', ROOT / '.local' / 'create-player'))
RUNS = WORK / 'runs'
SHOTS = WORK / 'shots'
SCENARIOS = HERE / 'player_scenarios'
REPORT = HERE / 'PLAYER_REPORT.md'
NEOFORGE = '21.1.233'
os.environ.setdefault('HORIZON_NEOFORGE', NEOFORGE)
CREATE_JAR = Path(os.environ.get('CREATE_JAR', '/home/benceb/minecraft/create-plus/mods/create-1.21.1-6.0.10.jar'))
RESOURCES = Path(os.environ.get('HORIZON_RESOURCES', '/srv/homeserver/minecraft/horizon/resources'))
TARGET = Path(os.environ.get('CARGO_TARGET_DIR', ROOT / 'target')) / os.environ.get('CREATE_PLAYER_PROFILE', 'fast')
JAVA_DISPLAY = os.environ.get('CREATE_PLAYER_JAVA_DISPLAY', ':61')
HORIZON_DISPLAY = os.environ.get('CREATE_PLAYER_HORIZON_DISPLAY', ':62')
JAVA_PORT = int(os.environ.get('CREATE_PLAYER_PORT', 25741))
# Unix socket paths are limited to 108 bytes.
CTL_SOCKET = Path(os.environ.get('CREATE_PLAYER_SOCKET', f'/tmp/create-player-{os.getuid()}.sock'))
WIDTH, HEIGHT = 854, 480
WORLD = 'parity'
SEED = 1
# Scenario n plays at (n * SPACING, -60, 0): the flat world's first air layer, a fresh place per scenario
# (a structure left moving by one scenario never reaches the next).
SPACING = 64
# The cleared box around a scenario's origin, relative to it.
AREA = ((-8, 0, -8), (24, 14, 16))
JAVA_OPTIONS = {
    'version': '3955', 'renderDistance': '5', 'simulationDistance': '5', 'guiScale': '2', 'fov': '0.0',
    'pauseOnLostFocus': 'false', 'chatVisibility': '2', 'onboardAccessibility': 'false',
    'skipMultiplayerWarning': 'true', 'tutorialStep': 'none', 'narrator': '0', 'soundCategory_master': '0.0',
    'graphicsMode': '1', 'maxFps': '60', 'enableVsync': 'false', 'bobView': 'false', 'hideGui': 'false',
    'darkMojangStudiosBackground': 'true', 'autoJump': 'false', 'toggleCrouch': 'false', 'toggleSprint': 'false',
}
# Where a scenario's player stands (feet, yaw, pitch), relative to the origin: `player:` and `stand:`.
STANDS = {'low': [1.5, 1, -1.5, 0, 45], 'high': [2.5, 2, -0.5, 0, 45], 'floor': [1.5, 0, -0.5, 0, 45]}
# Block state properties only one side has, or that don't say anything a player sees: not compared.
IGNORED_PROPERTIES = set()


# --- coordinates -------------------------------------------------------------------------------------------

COORD = re.compile(r'([@#])\(\s*([-0-9.]+)\s*,\s*([-0-9.]+)\s*,\s*([-0-9.]+)\s*\)')
FACES = {'down': (0, -1, 0), 'up': (0, 1, 0), 'north': (0, 0, -1), 'south': (0, 0, 1), 'west': (-1, 0, 0),
         'east': (1, 0, 0)}


def fmt(v):
    return str(int(v)) if float(v).is_integer() else f'{v:.3f}'.rstrip('0')


class Place:
    """A scenario's origin: relative coordinates to world ones."""

    def __init__(self, origin):
        self.origin = origin

    def at(self, rel):
        return [o + float(d) for o, d in zip(self.origin, rel)]

    def block(self, rel):
        return [int(o + d) for o, d in zip(self.origin, rel)]

    def text(self, s):
        def sub(m):
            values = [fmt(o + float(d)) for o, d in zip(self.origin, m.groups()[1:])]
            return (' ' if m.group(1) == '@' else ',').join(values)
        return COORD.sub(sub, s)

    def face_point(self, rel, face, inset=0.499, offset=(0, 0)):
        """The middle of a block's face, just inside the block (on its plane, so a ray from its outer side hits that face first)."""
        n = FACES[face]
        p = [c + 0.5 + k * inset for c, k in zip(self.block(rel), n)]
        # `offset`: along the face's two other axes, in x, y, z order (off a value box in the face's middle).
        for axis, d in zip([i for i in range(3) if n[i] == 0], offset):
            p[axis] += d
        return p


# --- the two players ----------------------------------------------------------------------------------------

class Player:
    name = '?'

    def key(self, key, action):
        raise NotImplementedError

    def wait_ticks(self, n):
        target = self.gametime() + n
        deadline = time.monotonic() + n / 20 * 6 + 20
        while time.monotonic() < deadline:
            if self.gametime() >= target:
                return
            time.sleep(0.02)
        raise TimeoutError(f'{self.name}: {n} ticks did not pass')


class Java(Player):
    """The NeoForge client with Create and the player driver mod, over its socket."""
    name = 'java'

    def __init__(self):
        self.sock = None
        self.buf = b''

    def call(self, op, timeout=90, **args):
        if self.sock is None:
            self.sock = socket.create_connection(('127.0.0.1', JAVA_PORT), timeout=timeout)
            self.buf = b''
        self.sock.settimeout(timeout)
        self.sock.sendall((json.dumps(dict(op=op, **args)) + '\n').encode())
        while b'\n' not in self.buf:
            chunk = self.sock.recv(1 << 20)
            if not chunk:
                self.sock = None
                raise ConnectionError('java driver closed the connection')
            self.buf += chunk
        line, self.buf = self.buf.split(b'\n', 1)
        out = json.loads(line)
        if 'error' in out:
            raise RuntimeError(f'java {op}: {out["error"]}')
        return out

    def cmd(self, c):
        return self.call('commands', cmds=[c])['outs'][0]

    def gametime(self):
        return self.call('gametime')['time']

    def look_at(self, x, y, z):
        self.call('look_at', x=x, y=y, z=z)

    def key(self, key, action):
        self.call('key', key=key, action='click' if action == 'click' else action)

    def hit(self):
        """What the crosshair rests on: `x y z face`, `entity TYPE` or `miss`."""
        return self.call('status').get('hit')

    def select(self, slot):
        self.call('key', key=f'hotbar.{slot}', action='click')

    def release(self):
        self.call('release')

    def close_screen(self):
        if self.call('status').get('screen'):
            self.call('escape')

    def snapshot(self, box=None, cmds=(), inventory=False):
        args = {'cmds': list(cmds)}
        if box:
            args['box'] = box
        if inventory:
            args['inventory'] = True
        out = self.call('snapshot', **args)
        blocks = {(b[0], b[1], b[2]): b[3] for b in out.get('blocks', [])}
        inv = {k: (v[0], v[1]) for k, v in out.get('inventory', {}).items()}
        return {'time': out['time'], 'blocks': blocks, 'outs': out.get('outs', []), 'inventory': inv,
                'selected': out.get('selected')}

    def screenshot(self, path):
        subprocess.run(['ffmpeg', '-loglevel', 'error', '-y', '-f', 'x11grab', '-video_size', f'{WIDTH}x{HEIGHT}',
                        '-i', f'{JAVA_DISPLAY}.0', '-frames:v', '1', str(path)], check=True, timeout=30)


HORIZON_KEYS = {'use': ('mouse', 'right'), 'attack': ('mouse', 'left'), 'sneak': ('key', 'shift'),
                'forward': ('key', 'w'), 'back': ('key', 's'), 'left': ('key', 'a'), 'right': ('key', 'd'),
                'jump': ('key', 'space'), 'sprint': ('key', 'ctrl'), 'drop': ('key', 'q'),
                'swap': ('key', 'f'), 'inventory': ('key', 'e')}


class Horizon(Player):
    """Horizon's client (single player: a client of its own server thread) over its control socket."""
    name = 'horizon'

    def call(self, line, timeout=120):
        with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as s:
            s.settimeout(timeout)
            s.connect(str(CTL_SOCKET))
            s.sendall((line + '\n').encode())
            data = b''
            while not data.endswith(b'\n'):
                chunk = s.recv(1 << 20)
                if not chunk:
                    break
                data += chunk
        out = json.loads(data.decode() or '{}')
        if isinstance(out, dict) and out.get('error'):
            raise RuntimeError(f'horizon {line!r}: {out["error"]}')
        return out

    def cmd(self, c):
        out = self.call(f'command {c}')
        return '\n'.join(out.get('chat', [])) if isinstance(out, dict) else str(out)

    def gametime(self):
        return int(self.call('simulation')['game_time'])

    def look_at(self, x, y, z):
        self.call(f'look-at {x:.4f} {y:.4f} {z:.4f}')

    def key(self, key, action):
        kind, name = HORIZON_KEYS[key]
        self.call(f'{kind} {name} {"tap" if action == "click" and kind == "key" else action}')

    def select(self, slot):
        self.call(f'key {slot + 1} tap')

    def hit(self):
        out = self.call('looking-at')
        if not isinstance(out, dict):
            return str(out)
        b = out.get('block')
        # An entity in front of the block (`kind`) is what the crosshair rests on.
        if isinstance(b, dict) and out.get('kind') != 'entity':
            pos = b['pos']
            return f"{pos[0]} {pos[1]} {pos[2]} {b.get('face', '?')}"
        if out.get('entity'):
            e = out['entity']
            return f"entity {e.get('type', e) if isinstance(e, dict) else e}"
        return 'miss'


    def release(self):
        self.call('release')

    def close_screen(self):
        screen = self.call('screen')
        if isinstance(screen, dict) and screen.get('screen') not in (None, 'none', 'playing', ''):
            self.call('key esc tap')

    def snapshot(self, box=None, cmds=(), inventory=False):
        # The server thread runs on: freeze it so every read sees the same tick.
        frozen = len(cmds) + bool(box) + bool(inventory) > 1
        if frozen:
            self.cmd('tick freeze')
        try:
            t = self.gametime()
            blocks = {}
            if box:
                out = self.call('simulation blocks ' + ' '.join(map(str, box)))
                blocks = {(b[0], b[1], b[2]): b[3] for b in out.get('blocks', [])}
            outs = [self.cmd(c) for c in cmds]
            inv, selected = {}, None
            if inventory:
                inv, selected = self.inventory()
        finally:
            if frozen:
                self.cmd('tick unfreeze')
        return {'time': t, 'blocks': blocks, 'outs': outs, 'inventory': inv, 'selected': selected}

    def inventory(self):
        out = self.call('inventory')
        inv = {}
        for st in (out.get('hotbar') or []) + (out.get('main') or []):
            if st.get('item'):
                inv[str(st['slot'])] = (st['item'], int(st.get('count', 1)))
        for key, name in (('offhand', 'offhand'), ('carried', 'cursor')):
            st = out.get(key)
            if isinstance(st, list):
                st = st[0] if st else None
            if isinstance(st, dict) and st.get('item'):
                inv[name] = (st['item'], int(st.get('count', 1)))
            elif isinstance(st, dict) and st.get('id'):
                inv[name] = (st['id'], int(st.get('count', 1)))
        return inv, out.get('selected')

    def screenshot(self, path):
        self.call(f'screenshot {path}')
        for _ in range(100):
            if Path(path).exists():
                return
            time.sleep(0.1)


# --- playing a scenario -------------------------------------------------------------------------------------

def load_scenarios():
    out = []
    for f in sorted(SCENARIOS.glob('*.yaml')):
        doc = yaml.safe_load(f.read_text())
        for sc in doc['scenarios']:
            sc['feature'] = doc['feature']
            out.append(sc)
    # A scenario's place in the world follows its position in the full list: stable while names stay.
    for i, sc in enumerate(sorted(out, key=lambda s: s['name'])):
        sc['slot'] = i + 1
    return out


def gamerules(player):
    if player.name == 'java':
        return [('doDaylightCycle', 'false'), ('doWeatherCycle', 'false'), ('doMobSpawning', 'false'),
                ('randomTickSpeed', '0'), ('doFireTick', 'false'), ('sendCommandFeedback', 'true'),
                ('doImmediateRespawn', 'true')]
    return [('advance_time', 'false'), ('advance_weather', 'false'), ('spawn_mobs', 'false'),
            ('random_tick_speed', '0'), ('fire_spread_radius_around_player', '0'), ('send_command_feedback', 'true'),
            ('immediate_respawn', 'true')]


class Run:
    def __init__(self, player, sc):
        self.p = player
        self.sc = sc
        self.place = Place((sc['slot'] * SPACING, -60, 0))
        self.log = []
        self.probes = []
        self.t0 = None

    def note(self, what, **kw):
        self.log.append({'tick': self.tick(), 'step': what, **kw})

    def tick(self):
        return None if self.t0 is None else self.p.gametime() - self.t0

    def setup_cmd(self, c):
        c = self.place.text(c)
        out = self.p.cmd(c)
        bad = any(m in out for m in ('<--[HERE]', 'Unknown', 'Incorrect', 'Could not', 'Expected', 'Invalid',
                                     'not a valid', 'Error', 'error', 'Failed', 'Can\'t', 'can only stack'))
        self.log.append({'cmd': c, 'out': out[:300], 'error': bad})
        return out

    def prepare(self):
        p, pl = self.p, self.place
        a, b = pl.block(AREA[0]), pl.block(AREA[1])
        p.release()
        p.close_screen()
        for k, v in gamerules(p):
            p.cmd(f'gamerule {k} {v}')
        p.cmd('time set noon')
        p.cmd('weather clear')
        p.cmd('gamemode creative @s')
        # Stand in the area before clearing it, so its chunks are loaded on both sides.
        p.cmd(f'tp @s {pl.origin[0]} {pl.origin[1]} {pl.origin[2] - 6} 0 30')
        p.cmd(f'forceload add {a[0] - 16} {a[2] - 16} {b[0] + 16} {b[2] + 16}')
        p.wait_ticks(10)
        # Entities first: a killed Create contraption disassembles, putting its blocks back into the world.
        p.cmd('kill @e[type=!player]')
        p.wait_ticks(2)
        self.setup_cmd(f'fill {a[0]} {a[1]} {a[2]} {b[0]} {b[1]} {b[2]} minecraft:air')
        self.setup_cmd(f'fill {a[0]} {a[1] - 1} {a[2]} {b[0]} {a[1] - 1} {b[2]} '
                       f'{self.sc.get("floor", "minecraft:grass_block")}')
        p.cmd('kill @e[type=item]')  # what the clearing dropped
        p.cmd('clear @s')
        p.cmd('effect give @s minecraft:night_vision infinite 0 true')
        if self.sc.get('ledge', True):
            # Where the player stands: a stone ledge one block up north of the build (`low`), and a stand two
            # up (`high`) for clicks above eye level. Reach is 5 blocks in creative.
            self.setup_cmd('fill @(-4,0,-3) @(5,0,-1) minecraft:stone')
            self.setup_cmd('setblock @(2,1,-1) minecraft:stone')
        for g in self.sc.get('give', []):
            self.setup_cmd(f'item replace entity @s hotbar.{g["slot"]} with {g["item"]} {g.get("count", 1)}')
        for c in self.sc.get('setup', []):
            self.setup_cmd(c)
        player = self.sc.get('player', 'low')
        player = STANDS[player] if isinstance(player, str) else player
        x, y, z = pl.at(player[:3])
        mode = self.sc.get('gamemode')
        if mode:
            p.cmd(f'gamemode {mode} @s')
        p.cmd(f'tp @s {x:.3f} {y:.3f} {z:.3f} {player[3]} {player[4]}')
        p.select(self.sc.get('select', 0))
        p.wait_ticks(20)  # the client sees its items and position

    def aim(self, target):
        """`[x, y, z]` a point, `[x, y, z, face]` the middle of that face of a block, `[x, y, z, face, du, dv]`
        off its middle."""
        if len(target) >= 4:
            x, y, z = self.place.face_point(target[:3], target[3], offset=target[4:6])
        else:
            x, y, z = self.place.at(target)
        self.p.look_at(x, y, z)
        self.p.wait_ticks(2)  # the server gets the new look before the click
        hit = self.p.hit()
        parts = (hit or '').split()
        if len(parts) == 4 and all(re.fullmatch(r'-?\d+', v) for v in parts[:3]):  # relative to the origin
            hit = ' '.join(str(int(v) - o) for v, o in zip(parts[:3], self.place.origin)) + ' ' + parts[3]
        self.log.append({'aim': target, 'hit': hit})

    def click(self, key, target, sneak=False):
        if sneak:
            # Sneaking lowers the eye (1.62 -> 1.27): aim once crouched, or the ray passes under the target.
            self.p.key('sneak', 'down')
            self.p.wait_ticks(3)
        if target is not None:
            self.aim(target)
        self.p.key(key, 'click')
        self.p.wait_ticks(3)
        if sneak:
            self.p.key('sneak', 'up')
            self.p.wait_ticks(2)

    def hold(self, key, ticks, target=None):
        if target is not None:
            self.aim(target)
        self.p.key(key, 'down')
        self.p.wait_ticks(ticks)
        self.p.key(key, 'up')
        self.p.wait_ticks(2)

    def step(self, st):
        p = self.p
        kind = next(iter(st))
        arg = st[kind]
        if kind == 'wait':
            p.wait_ticks(int(arg))
        elif kind == 'cmd':
            self.setup_cmd(arg)
        elif kind == 'give':
            self.setup_cmd(f'item replace entity @s hotbar.{arg["slot"]} with {arg["item"]} {arg.get("count", 1)}')
            p.wait_ticks(4)
        elif kind in ('tp', 'stand'):
            arg = STANDS[arg] if isinstance(arg, str) else arg
            x, y, z = self.place.at(arg[:3])
            p.cmd(f'tp @s {x:.3f} {y:.3f} {z:.3f} {arg[3] if len(arg) > 3 else 0} {arg[4] if len(arg) > 4 else 0}')
            p.wait_ticks(5)
        elif kind == 'select':
            p.select(int(arg))
            p.wait_ticks(3)
        elif kind == 'look_at':
            self.aim(arg)
        elif kind in ('use', 'place'):
            self.click('use', arg)
        elif kind == 'use_sneak':
            self.click('use', arg, sneak=True)
        elif kind in ('attack', 'break'):
            self.click('attack', arg)
        elif kind == 'mine':
            self.hold('attack', int(arg.get('ticks', 40)), arg.get('at'))
        elif kind == 'hold_use':
            self.hold('use', int(arg.get('ticks', 20)), arg.get('at'))
        elif kind == 'key':
            if arg.get('click'):  # one press (drop, hotbar...): keys read as clicks, not held
                if arg.get('at'):
                    self.aim(arg['at'])
                for _ in range(int(arg.get('times', 1))):
                    p.key(arg['key'], 'click')
                    p.wait_ticks(2)
            else:
                self.hold(arg['key'], int(arg.get('ticks', 10)), arg.get('at'))
        elif kind == 'walk':
            if 'look' in arg:
                self.aim(arg['look'])
            self.hold(arg.get('dir', 'forward'), int(arg.get('ticks', 10)))
        elif kind == 'close':
            p.close_screen()
            p.wait_ticks(2)
        elif kind == 'probe':
            self.probe(st)
            return
        else:
            raise ValueError(f'unknown step {kind}')
        self.note(kind, arg=arg)

    def probe(self, st):
        """Reads what the probe asks for, at its tick and (with `window`) every `every` ticks after it."""
        window, every = int(st.get('window', 0)), int(st.get('every', 5))
        samples = []
        start = self.p.gametime()
        while True:
            samples.append(self.read(st))
            if self.p.gametime() - start + every > window:
                break
            self.p.wait_ticks(every)
        shot = None
        if st.get('shot', True):
            SHOTS.mkdir(parents=True, exist_ok=True)
            shot = SHOTS / f'{self.sc["name"]}-{len(self.probes):02d}-{self.p.name}.png'
            shot.unlink(missing_ok=True)
            if 'camera' in st:
                self.aim(st['camera'])
            try:
                self.p.screenshot(shot)
            except Exception as e:  # a picture is a help, not a result
                shot = None
                self.log.append({'screenshot_error': str(e)})
        self.probes.append({'probe': st['probe'], 'tick': start - self.t0, 'samples': samples,
                            'shot': str(shot) if shot else None, 'spec': {k: v for k, v in st.items()}})

    def read(self, st):
        pl = self.place
        cmds, keys = [], []
        for i, b in enumerate(st.get('be', [])):
            at = b if isinstance(b, list) else b['at']
            x, y, z = pl.block(at)
            cmds.append(f'data get block {x} {y} {z}')
            keys.append(('be', i))
        for i, e in enumerate(st.get('entities', [])):
            box = e.get('box', [AREA[0], AREA[1]])
            (x1, y1, z1), (x2, y2, z2) = pl.at(box[0]), pl.at(box[1])
            sel = (f'@e[type={e["type"]},x={fmt(x1)},y={fmt(y1)},z={fmt(z1)},dx={fmt(x2 - x1)},dy={fmt(y2 - y1)},'
                   f'dz={fmt(z2 - z1)}]')
            cmds.append(f'execute as {sel} run data get entity @s')
            keys.append(('entities', i))
        box = None
        if 'blocks' in st:
            spec = st['blocks']
            lo, hi = (spec if isinstance(spec, list) else [AREA[0], AREA[1]])
            box = pl.block(lo) + pl.block(hi)
        snap = self.p.snapshot(box, cmds, bool(st.get('inventory')))
        value = {}
        if box:
            # Create's crushing wheel controller is an `air()` block: Java's read skips it (`isAir`).
            value['blocks'] = {','.join(str(c - o) for c, o in zip(pos, pl.origin)): normal_state(s)
                               for pos, s in snap['blocks'].items()
                               if not s.startswith('create:crushing_wheel_controller')}
        for (kind, i), out in zip(keys, snap['outs']):
            if kind == 'be':
                spec = st['be'][i]
                fields = ['contents', 'speed'] if isinstance(spec, list) else spec.get('fields', ['contents', 'speed'])
                found = snbt.find_all(out) if 'has the following' in out else []
                nbt = found[0] if found else None
                value[f'be {",".join(map(str, spec if isinstance(spec, list) else spec["at"]))}'] = \
                    be_fields(self.p.name, nbt, fields, spec if isinstance(spec, dict) else {})
            else:
                spec = st['entities'][i]
                ents = snbt.find_all(out) if out else []
                if spec['type'] == GLUE and self.p.name == 'horizon':
                    # The port keeps glued areas in the world's mod data, not as entities.
                    box = spec.get('box', [AREA[0], AREA[1]])
                    ents = horizon_glue(pl.at(box[0]), [c + 1 for c in pl.at(box[1])])
                value[f'entities {spec["type"]}'] = entity_list(ents, spec, pl)
        if st.get('inventory'):
            value['inventory'] = inventory_counts(snap['inventory'], st['inventory'])
        return {'time': snap['time'] - self.t0, 'value': value}


def normal_state(s):
    if s.startswith(('minecraft:water[', 'minecraft:lava[')):
        # How far flowing water has spread is timing, not behaviour: only "fluid here" is compared.
        return s.split('[')[0] + ('' if 'level=0' in s else ' (flowing)')
    if '[' not in s or s.endswith(' (flowing)'):
        return s
    name, props = s[:-1].split('[', 1)
    kept = sorted(p for p in props.split(',') if p.split('=')[0] not in IGNORED_PROPERTIES)
    return f'{name}[{",".join(kept)}]' if kept else name


def be_fields(side, nbt, fields, spec):
    if nbt is None:
        return None
    side = 'oracle' if side == 'java' else 'horizon'
    out = {}
    for f in fields:
        if f == 'contents':
            out['contents'] = normalize.contents(nbt)
        elif f == 'speed':
            out['speed'] = normalize.kinetic(side, nbt)['speed']
        elif f == 'kinetic':
            out['kinetic'] = normalize.kinetic(side, nbt)
        elif f == 'fluids':
            out['fluids'] = normalize.fluids(nbt)
        elif f == 'kinds':  # which items, not how many (chance outputs)
            out['kinds'] = sorted(normalize.contents(nbt))
        elif isinstance(f, dict) and 'count' in f:  # how many of one item (0 when none): what's left to process
            out[f'count {f["count"]}'] = normalize.contents(nbt).get(f['count'], 0)
        else:  # a field path, the same on both sides or {java: path, horizon: path}
            path = f if isinstance(f, str) else f[side if side == 'horizon' else 'java']
            name = f if isinstance(f, str) else f['name']
            out[name] = dig(nbt, path)
    return out


def dig(nbt, path):
    for part in path.split('.'):
        if isinstance(nbt, dict):
            nbt = nbt.get(part)
        elif isinstance(nbt, list) and part.isdigit() and int(part) < len(nbt):
            nbt = nbt[int(part)]
        else:
            return None
    return nbt


GLUE = 'create:super_glue'


def horizon_glue(lo, hi):
    """The port's glued areas (`horizon-mod-data/create/glue.txt`: `dimension x1 y1 z1 x2 y2 z2`, corners
    inclusive) touching the box `lo`..`hi`, as `SuperGlueEntity` saves itself: `Pos` the box's bottom centre,
    `From`/`To` its corners relative to it."""
    path = WORK / 'horizon' / 'saves' / WORLD / 'horizon-mod-data' / 'create' / 'glue.txt'
    out = []
    for line in (path.read_text().splitlines() if path.exists() else []):
        parts = line.split()
        if len(parts) != 7 or parts[0] != 'minecraft:overworld':
            continue
        a = [int(v) for v in parts[1:4]]
        b = [int(v) + 1 for v in parts[4:7]]
        if not all(a[k] < hi[k] and b[k] > lo[k] for k in range(3)):
            continue
        pos = [(a[0] + b[0]) / 2, a[1], (a[2] + b[2]) / 2]
        out.append({'Pos': pos, 'From': [a[k] - pos[k] for k in range(3)], 'To': [b[k] - pos[k] for k in range(3)]})
    return out


def entity_list(ents, spec, pl):
    """Sorted [item or type, count, x, y, z] (positions relative to the origin, rounded to `round`); a glue
    area also gets its box's corners (`From`, `To`), relative to the origin."""
    step = float(spec.get('round', 0.5))
    out = []
    for e in ents:
        item = e.get('Item') or {}
        what = item.get('id') or spec['type']
        count = int(item.get('count', item.get('Count', 1))) if item else 1
        row = [what, count]
        if spec.get('positions', True) and 'Pos' in e:
            row += [round((float(e['Pos'][k]) - pl.origin[k]) / step) * step for k in range(3)]
            if 'From' in e and 'To' in e:
                row += [round((float(e['Pos'][k]) + float(e[c][k]) - pl.origin[k]) / step) * step
                        for c in ('From', 'To') for k in range(3)]
        out.append(row)
    if not spec.get('positions', True):
        merged = {}
        for what, count in out:
            merged[what] = merged.get(what, 0) + count
        if not spec.get('counts', True):  # which items, not how many (chance outputs, timing)
            return sorted(merged)
        return sorted([k, v] for k, v in merged.items())
    return sorted(out)


def inventory_counts(inv, spec):
    """`inventory: true`: item -> total count (with `cursor`); `inventory: slots`: slot -> [item, count]."""
    if spec == 'slots':
        return {k: list(v) for k, v in sorted(inv.items())}
    out = {}
    for k, (item, count) in inv.items():
        key = 'cursor ' + item if k == 'cursor' else item
        out[key] = out.get(key, 0) + count
    return dict(sorted(out.items()))


def play(player, sc):
    r = Run(player, sc)
    began = time.monotonic()
    error = None
    try:
        r.prepare()
        r.t0 = player.gametime()
        for st in sc['steps']:
            r.step(st)
    except Exception as e:
        error = f'{type(e).__name__}: {e}'
        try:
            player.release()
        except Exception:
            pass
    return {'name': sc['name'], 'feature': sc['feature'], 'side': player.name, 'origin': r.place.origin,
            'log': r.log, 'probes': r.probes, 'error': error, 'seconds': round(time.monotonic() - began, 1)}


# --- comparison --------------------------------------------------------------------------------------------

def compare_value(a, b, tol):
    return normalize.compare(a, b, tol)


def diff(a, b, tol, path=''):
    """Readable differences between two probe values: [(path, java, horizon)]."""
    if isinstance(a, dict) and isinstance(b, dict):
        out = []
        for k in sorted(set(a) | set(b), key=str):
            if k not in a:
                out.append((f'{path}{k}', None, b[k]))
            elif k not in b:
                out.append((f'{path}{k}', a[k], None))
            else:
                out += diff(a[k], b[k], tol, f'{path}{k} / ' if isinstance(a[k], dict) else f'{path}{k}')
        return out
    return [] if compare_value(a, b, tol) else [(path.rstrip(' /'), a, b)]


def renormalize(run):
    """Applies the current block state rules to a saved run, so changing them needs no rerun."""
    for pr in run.get('probes', []):
        for smp in pr['samples']:
            if 'blocks' in smp['value']:
                smp['value']['blocks'] = {k: normal_state(v) for k, v in smp['value']['blocks'].items()}


def verdict(java, horizon):
    renormalize(java)
    renormalize(horizon)
    rows = []
    jp, hp = java.get('probes', []), horizon.get('probes', [])
    for i in range(max(len(jp), len(hp))):
        a = jp[i] if i < len(jp) else None
        b = hp[i] if i < len(hp) else None
        if a is None or b is None:
            rows.append({'probe': (a or b)['probe'], 'match': False, 'missing': 'java' if a is None else 'horizon',
                         'diff': [], 'java_shot': a and a['shot'], 'horizon_shot': b and b['shot']})
            continue
        tol = float(a['spec'].get('tol', 0.05))
        ja, hb = a['samples'], b['samples']
        # In a window: Horizon reaches Java's first state, or Java reaches Horizon's first state.
        match = any(compare_value(ja[0]['value'], s['value'], tol) for s in hb) or \
            any(compare_value(s['value'], hb[0]['value'], tol) for s in ja)
        rows.append({'probe': a['probe'], 'tick': a['tick'], 'horizon_tick': b['tick'], 'match': match,
                     'diff': [] if match else diff(ja[0]['value'], hb[0]['value'], tol),
                     'java_shot': a['shot'], 'horizon_shot': b['shot']})
    # The clicks themselves: the same aim on both sides should rest on the same block face.
    jh = [(e['aim'], e['hit']) for e in java.get('log', []) if 'hit' in e]
    hh = [(e['aim'], e['hit']) for e in horizon.get('log', []) if 'hit' in e]
    click_diff = [(f'aim {a[0]}', a[1], b[1]) for a, b in zip(jh, hh) if a[1] != b[1]]
    if click_diff:
        rows.insert(0, {'probe': 'crosshair (what each click rested on)', 'tick': '-', 'horizon_tick': '-',
                        'match': False, 'diff': click_diff, 'java_shot': None, 'horizon_shot': None})
    errors = {s['side']: s['error'] for s in (java, horizon) if s.get('error')}
    cmd_errors = [{'side': s['side'], 'cmd': e['cmd'], 'out': e['out']}
                  for s in (java, horizon) for e in s.get('log', []) if e.get('error')]
    summary = 'ERROR' if errors else ('MATCH' if rows and all(r['match'] for r in rows) else 'MISMATCH')
    return {'summary': summary, 'rows': rows, 'errors': errors, 'command_errors': cmd_errors,
            'matched': sum(r['match'] for r in rows), 'probes': len(rows)}


def pair_shots(java, horizon, out):
    if not (java and horizon and Path(java).exists() and Path(horizon).exists()):
        return None
    subprocess.run(['ffmpeg', '-loglevel', 'error', '-y', '-i', java, '-i', horizon, '-filter_complex',
                    f'[0]scale={WIDTH}:{HEIGHT}[a];[1]scale={WIDTH}:{HEIGHT}[b];[a][b]hstack', str(out)], timeout=60)
    return str(out) if out.exists() else None


def short(v, limit=220):
    s = json.dumps(v, separators=(',', ':')) if not isinstance(v, str) else v
    return s if len(s) <= limit else s[:limit] + '…'


def cell(s):
    return str(s).replace('|', '\\|').replace('\n', ' ')


def compare(names):
    scenarios = {sc['name']: sc for sc in load_scenarios()}
    results = []
    # The report covers every scenario with both runs saved; `names` only picks what is printed.
    for name, sc in scenarios.items():
        jf, hf = RUNS / 'java' / f'{name}.json', RUNS / 'horizon' / f'{name}.json'
        if not (jf.exists() and hf.exists()):
            continue
        java, horizon = json.loads(jf.read_text()), json.loads(hf.read_text())
        v = verdict(java, horizon)
        for i, row in enumerate(v['rows']):
            row['pair'] = pair_shots(row.get('java_shot'), row.get('horizon_shot'), SHOTS / f'{name}-{i:02d}-pair.png')
        results.append({'name': name, 'feature': sc['feature'], 'what': sc.get('what', ''), 'verdict': v,
                        'seconds': {'java': java.get('seconds'), 'horizon': horizon.get('seconds')}})
        if not names or name in names or sc['feature'] in names:
            print(f"{sc['feature']:>14} {name:<36} {v['summary']:<9} {v['matched']}/{v['probes']}")
    write_report(results)
    return results


def write_report(results):
    start, end = '<!-- generated: player.py compare -->', '<!-- /generated -->'
    lines = [start, '', '| scenario | feature | verdict | probes matching |', '|---|---|---|---:|']
    for r in sorted(results, key=lambda r: (r['feature'], r['name'])):
        v = r['verdict']
        lines.append(f"| [`{r['name']}`](#{r['name'].replace('_', '-')}) | {r['feature']} | {v['summary']} | "
                     f"{v['matched']}/{v['probes']} |")
    for r in sorted(results, key=lambda r: (r['feature'], r['name'])):
        v = r['verdict']
        lines += ['', f"### {r['name']}", '', f"{r['what'].strip()}", '', f"**{v['summary']}** "
                  f"({v['matched']}/{v['probes']} probes)", '']
        for side, err in v['errors'].items():
            lines.append(f'- **{side} stopped:** `{cell(err)}`')
        for e in v['command_errors']:
            lines.append(f"- setup command refused on **{e['side']}**: `{cell(e['cmd'])}` → `{cell(e['out'][:160])}`")
        if v['rows']:
            lines += ['', '| probe | tick (java/horizon) | | what differs (java → horizon) |', '|---|---|---|---|']
            for row in v['rows']:
                mark = '✓' if row['match'] else '✗'
                if row.get('missing'):
                    what = f"not reached on {row['missing']}"
                else:
                    what = '<br>'.join(f'`{cell(p)}`: {cell(short(a))} → {cell(short(b))}' for p, a, b in row['diff'][:8])
                    if len(row['diff']) > 8:
                        what += f"<br>… {len(row['diff']) - 8} more"
                ticks = f"{row.get('tick', '?')}/{row.get('horizon_tick', '?')}"
                shot = f" ([shots]({row['pair']}))" if row.get('pair') and not row['match'] else ''
                lines.append(f"| {cell(row['probe'])}{shot} | {ticks} | {mark} | {what} |")
    lines.append(end)
    generated = '\n'.join(lines)
    text = REPORT.read_text() if REPORT.exists() else f'# Create player-action parity\n\n{start}\n{end}\n'
    if start in text and end in text:
        text = text[:text.index(start)] + generated + text[text.index(end) + len(end):]
    else:
        text += '\n' + generated + '\n'
    REPORT.write_text(text)
    (WORK / 'compare.json').write_text(json.dumps(results, indent=1, default=str))
    print(f'wrote {REPORT}')


# --- starting and stopping the clients ----------------------------------------------------------------------

def pid_path(name):
    return WORK / f'{name}.pid'


def spawn(name, command, env, cwd, log):
    proc = subprocess.Popen([str(c) for c in command], env=env, cwd=cwd, stdout=log, stderr=subprocess.STDOUT,
                            stdin=subprocess.DEVNULL, start_new_session=True)
    pid_path(name).write_text(str(proc.pid))
    return proc


def kill(name):
    f = pid_path(name)
    if not f.exists():
        return
    pid = int(f.read_text())
    try:
        os.killpg(pid, 15)
        for _ in range(40):
            os.killpg(pid, 0)
            time.sleep(0.5)
        os.killpg(pid, 9)
    except ProcessLookupError:
        pass
    f.unlink(missing_ok=True)
    if not name.endswith('-weston'):
        kill(f'{name}-weston')  # the compositor under a GPU display, after its Xwayland


def gpu_display():
    """Whether the Java client can have a GPU-backed X display: a headless Weston rendering on the GPU with a
    rootful Xwayland on it (screenshots grab its root window). CREATE_PLAYER_GPU=0 keeps Xvfb (software GL)."""
    return (os.environ.get('CREATE_PLAYER_GPU', '1') != '0' and shutil.which('weston') and shutil.which('Xwayland')
            and os.access('/dev/dri/renderD128', os.R_OK | os.W_OK))


def xvfb(name, display):
    kill(name)
    if Path(f'/tmp/.X11-unix/X{display[1:]}').exists():
        sys.exit(f'display {display} is taken: set CREATE_PLAYER_{name.split("-")[0].upper()}_DISPLAY')
    log = (WORK / f'{name}.log').open('w')
    # Only the Java client draws with GL; Horizon renders through Vulkan on the GPU by itself.
    if name.startswith('java') and gpu_display():
        run = WORK / f'{name}-run'
        shutil.rmtree(run, ignore_errors=True)
        run.mkdir(mode=0o700, parents=True)
        env = dict(os.environ, XDG_RUNTIME_DIR=str(run))
        env.pop('WAYLAND_DISPLAY', None)
        spawn(f'{name}-weston', ['weston', '--backend=headless', '--renderer=gl', '--socket=wl', f'--width={WIDTH}',
                                 f'--height={HEIGHT}'], env, WORK, log)
        for _ in range(100):
            if (run / 'wl').exists():
                break
            time.sleep(0.1)
        env['WAYLAND_DISPLAY'] = 'wl'
        spawn(name, ['Xwayland', display, '-geometry', f'{WIDTH}x{HEIGHT}', '-nolisten', 'tcp'], env, WORK, log)
    else:
        spawn(name, ['Xvfb', display, '-screen', '0', f'{WIDTH}x{HEIGHT}x24', '-nolisten', 'tcp'], dict(os.environ),
              WORK, log)
    for _ in range(50):
        if Path(f'/tmp/.X11-unix/X{display[1:]}').exists():
            return
        time.sleep(0.1)


def homes(base):
    """CLAUDE.md: fresh homes for anything a game writes outside its folder; no audio."""
    env = dict(os.environ)
    for key in ('HORIZON_HOME', 'HORIZON_LAUNCHER_HOME', 'XDG_DATA_HOME', 'XDG_CONFIG_HOME'):
        (base / key).mkdir(parents=True, exist_ok=True)
        env[key] = str(base / key)
    env['HORIZON_LAUNCHER_NO_SELF_UPDATE'] = '1'
    env['HORIZON_NO_AUDIO'] = '1'
    env['HOME'] = str(base)
    return env


def java_up():
    import neoforge_oracle
    import visual
    home = neoforge_oracle.LOCAL / f'client-{NEOFORGE}'
    neoforge_oracle.client()
    driver = neoforge_oracle.build(home, ROOT / 'mods/horizon/src/create-player-driver', 'create-player-driver.jar',
                                   neoforge_oracle.client_classpath(home))
    WORK.mkdir(parents=True, exist_ok=True)
    xvfb('java-xvfb', JAVA_DISPLAY)
    game = WORK / 'java'
    shutil.rmtree(game, ignore_errors=True)
    (game / 'mods').mkdir(parents=True)
    shutil.copy2(CREATE_JAR, game / 'mods' / CREATE_JAR.name)
    shutil.copy2(driver, game / 'mods' / driver.name)
    (game / 'options.txt').write_text(''.join(f'{k}:{v}\n' for k, v in JAVA_OPTIONS.items()))
    natives, assets = WORK / 'java-natives', WORK / 'java-assets'
    (assets / 'indexes').mkdir(parents=True, exist_ok=True)
    _, command = neoforge_oracle.client_command(
        'java', '3G', game, natives, assets, jvm=[f'-Dcreate.driver.port={JAVA_PORT}'],
        game=['--width', str(WIDTH), '--height', str(HEIGHT)])
    visual.extract_natives(neoforge_oracle.client()[3], natives)
    env = homes(WORK / 'java-home')
    env.update(DISPLAY=JAVA_DISPLAY, ALSOFT_DRIVERS='null')
    spawn('java-client', ['nice', '-n', '5'] + command, env, game, (WORK / 'java-client.log').open('w'))
    j = Java()
    deadline = time.monotonic() + 900
    while time.monotonic() < deadline:
        try:
            if j.call('status').get('title'):
                break
        except (OSError, ConnectionError):
            j.sock = None
        time.sleep(2)
    else:
        sys.exit('the Java client never reached its title screen: see ' + str(WORK / 'java-client.log'))
    j.call('create_world', name=WORLD, seed=SEED)
    while time.monotonic() < deadline:
        st = j.call('status')
        if st.get('player') and st.get('server') and not st.get('screen') and not st.get('overlay'):
            break
        time.sleep(2)
    else:
        sys.exit('the Java world never opened')
    j.wait_ticks(40)
    # Horizon opens the same flat world: Java's level.dat (seed, flat layers) is its template.
    flat_template(game / 'saves' / WORLD / 'level.dat', WORK / 'flat-level.dat')
    print('java: in the world')


def flat_template(src, dst):
    """Java's level.dat without NeoForge's mod list (Horizon would ask about the missing mods)."""
    import nbtfile
    name, root = nbtfile.read(src)
    root.pop('fml', None)
    data = root['Data'][1]
    for key in ('forgeLifecycle', 'neoDayTimeFraction', 'neoDayTimePerTick'):
        data.pop(key, None)
    data['WasModded'] = (1, 0)
    nbtfile.write(dst, name, root)


def horizon_up():
    WORK.mkdir(parents=True, exist_ok=True)
    xvfb('horizon-xvfb', HORIZON_DISPLAY)
    game = WORK / 'horizon'
    shutil.rmtree(game, ignore_errors=True)
    (game / 'horizon-mods').mkdir(parents=True)
    shutil.copy2(ROOT / 'fork-mods/create/target/horizon-mod/create.hmod', game / 'horizon-mods/create.hmod')
    (game / 'horizon-mods.txt').write_text('mod.create:true\n')
    (game / 'options.txt').write_text('renderDistance:5\nsimulationDistance:5\nautoJump:false\nguiScale:2\nchatVisibility:2\ntutorialStep:none\n')
    template = WORK / 'flat-level.dat'
    if template.exists():
        (game / 'saves' / WORLD).mkdir(parents=True)
        shutil.copy2(template, game / 'saves' / WORLD / 'level.dat')
    else:
        print('horizon: no flat-level.dat yet (start java first): the world is a normal one')
    env = homes(WORK / 'horizon-home')
    env['DISPLAY'] = HORIZON_DISPLAY
    CTL_SOCKET.unlink(missing_ok=True)
    log = (WORK / 'horizon-client.log').open('w')
    proc = subprocess.run([TARGET / 'horizon-ctl', '--socket', CTL_SOCKET, 'launch', '--world', WORLD, '--creative',
                           '--offscreen', '--wait', '--game', TARGET / 'horizon-client', '--resources', RESOURCES,
                           '--game-dir', game, '--width', str(WIDTH), '--height', str(HEIGHT)],
                          env=env, cwd=game, stdout=log, stderr=subprocess.STDOUT, timeout=900)
    if proc.returncode:
        sys.exit('horizon-ctl launch failed: see ' + str(WORK / 'horizon-client.log'))
    st = Horizon().call('status')
    pid = st.get('pid')
    if pid:
        pid_path('horizon-client').write_text(str(pid))
    print('horizon: in the world')


def horizon_down():
    try:
        Horizon().call('quit', timeout=30)
        time.sleep(3)
    except Exception:
        pass
    f = pid_path('horizon-client')
    if f.exists():
        try:
            os.kill(int(f.read_text()), 9)
        except ProcessLookupError:
            pass
        f.unlink(missing_ok=True)
    kill('horizon-xvfb')


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(dest='command', required=True)
    for name in ('up', 'down'):
        s = sub.add_parser(name)
        s.add_argument('--side', choices=['java', 'horizon'])
    r = sub.add_parser('run')
    r.add_argument('only', nargs='*')
    r.add_argument('--side', choices=['java', 'horizon'])
    r.add_argument('--no-compare', action='store_true')
    c = sub.add_parser('compare')
    c.add_argument('only', nargs='*')
    sh = sub.add_parser('show', help='one side\'s saved run, short: clicks (aim -> hit), refused commands, probes')
    sh.add_argument('name')
    sh.add_argument('--side', choices=['java', 'horizon'], default='java')
    sh.add_argument('--width', type=int, default=400)
    args = p.parse_args()
    if args.command == 'show':
        d = json.loads((RUNS / args.side / f'{args.name}.json').read_text())
        print(f"{d['side']} {d['name']} {d['seconds']} s {d['error'] or ''}")
        for e in d['log']:
            if 'hit' in e:
                print(f"  aim {e['aim']} -> {e['hit']}")
            elif e.get('error'):
                print(f"  REFUSED {e['cmd']} -> {e['out'][:150]}")
        for pr in d['probes']:
            for smp in pr['samples'][:1]:
                print(f"  [{pr['tick']}] {pr['probe']}: {json.dumps(smp['value'])[:args.width]}")
        return
    if args.command == 'up':
        if args.side != 'horizon':
            java_up()
        if args.side != 'java':
            horizon_up()
    elif args.command == 'down':
        if args.side != 'horizon':
            kill('java-client')
            kill('java-xvfb')
        if args.side != 'java':
            horizon_down()
    elif args.command == 'run':
        selected = set(args.only)
        # `draft: true` scenarios don't do what they mean in real Create yet: only run when named.
        scenarios = [sc for sc in load_scenarios()
                     if sc['name'] in selected or (not sc.get('draft') and (not selected or sc['feature'] in selected))]
        players = [P() for P, n in ((Java, 'java'), (Horizon, 'horizon')) if args.side in (None, n)]

        def run_side(player):
            (RUNS / player.name).mkdir(parents=True, exist_ok=True)
            for sc in scenarios:
                out = play(player, sc)
                (RUNS / player.name / f"{sc['name']}.json").write_text(json.dumps(out, indent=1, default=str))
                print(f"{player.name:>8} {sc['name']:<36} {out['seconds']:6.1f} s {out['error'] or ''}", flush=True)

        threads = [threading.Thread(target=run_side, args=(pl,)) for pl in players]
        for t in threads:
            t.start()
        for t in threads:
            t.join()
        if not args.no_compare:
            compare(selected)
    else:
        compare(set(args.only))


if __name__ == '__main__':
    main()
