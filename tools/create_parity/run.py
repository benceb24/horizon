#!/usr/bin/env python3
"""Create parity harness: Create 6.0.10 on NeoForge (the oracle) against Horizon's Create port.

    python3 tools/create_parity/run.py up [--create-jar JAR] [--hmod HMOD] [--resources DIR]
    python3 tools/create_parity/run.py run [SCENARIO_OR_FEATURE ...]   # both servers must be up
    python3 tools/create_parity/run.py report                          # REPORT.md from the last results
    python3 tools/create_parity/run.py down

`up` starts both servers on 127.0.0.1 (README.md); `run` plays each scenario in
tools/create_parity/scenarios/*.json on both at once, through RCON, and writes
.local/create-parity/results/<scenario>.json; `report` writes tools/create_parity/REPORT.md.
"""
import argparse
import json
import re
import sys
import threading
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import normalize  # noqa: E402
import servers  # noqa: E402
import snbt  # noqa: E402
from rcon import Rcon  # noqa: E402

RESULTS = servers.WORK / 'results'
ORIGIN = (0, -60, 0)
# The area each scenario may use, relative to ORIGIN; cleared before each one.
AREA = ((-6, 0, -10), (30, 12, 10))
ERROR_MARKS = ('<--[HERE]', 'Unknown', 'Invalid', 'Incorrect', 'Could not', 'Expected', 'does not have',
               'not a valid', 'Error', 'error', 'Failed')

COORD = re.compile(r'([@#])\(\s*([-0-9.]+)\s*,\s*([-0-9.]+)\s*,\s*([-0-9.]+)\s*\)')


def fmt(v):
    return str(int(v)) if float(v).is_integer() else f'{v:.3f}'.rstrip('0')


def place(text, origin=ORIGIN):
    """`@(dx,dy,dz)` -> absolute coordinates `x y z`; `#(dx,dy,dz)` -> `x,y,z` (for NBT int arrays)."""
    def sub(m):
        values = [fmt(o + float(d)) for o, d in zip(origin, m.groups()[1:])]
        return (' ' if m.group(1) == '@' else ',').join(values)
    return COORD.sub(sub, text)


def at(rel, origin=ORIGIN):
    return [o + d for o, d in zip(origin, rel)]


class Side:
    def __init__(self, name, port):
        self.name = name
        self.rcon = Rcon('127.0.0.1', port, servers.PASSWORD, timeout=60)
        self.lock = threading.Lock()
        self.frozen = False
        self.sprint = True
        self.sprint_bias = 0
        self.start_time = 0

    def connect(self, wait=0):
        self.rcon.connect(wait)
        return self

    def cmd(self, c):
        with self.lock:
            return self.rcon.command(c).strip()

    def gametime(self):
        out = self.cmd('time query gametime')
        m = re.search(r'(-?\d+)', out)
        return int(m.group(1)) if m else None

    def prepare_world(self):
        # Horizon's RCON answers before its game runs: wait for the game (up to 5 minutes).
        for _ in range(300):
            if "isn't running" not in self.cmd('time query gametime'):
                break
            time.sleep(1)
        a, b = at(AREA[0]), at(AREA[1])
        lo = ORIGIN[0] + AREA[0][0] - 16, ORIGIN[2] + AREA[0][2] - 16
        hi = ORIGIN[0] + AREA[1][0] + 16, ORIGIN[2] + AREA[1][2] + 16
        # 26.3 renamed the game rules (snake_case).
        rules = (('doDaylightCycle', 'false'), ('doWeatherCycle', 'false'), ('doMobSpawning', 'false'),
                 ('randomTickSpeed', '0')) if self.name == 'oracle' else \
            (('advance_time', 'false'), ('advance_weather', 'false'), ('spawn_mobs', 'false'),
             ('random_tick_speed', '0'))
        log = [self.cmd(f'forceload add {lo[0]} {lo[1]} {hi[0]} {hi[1]}')]
        log += [self.cmd(f'gamerule {k} {v}') for k, v in rules]
        log.append(self.cmd('tick freeze'))
        self.frozen = 'frozen' in log[-1].lower()
        return log

    def clear(self):
        a, b = at(AREA[0]), at(AREA[1])
        self.cmd(f'fill {a[0]} {a[1]} {a[2]} {b[0]} {b[1]} {b[2]} minecraft:air')
        self.cmd(f'fill {a[0]} {a[1] - 1} {a[2]} {b[0]} {a[1] - 1} {b[2]} minecraft:grass_block')
        self.cmd('kill @e[type=minecraft:item]')
        self.step(5)
        self.cmd('kill @e[type=minecraft:item]')

    def step(self, n):
        """Runs `n` game ticks on a frozen server and waits until the game time moved by `n`.

        `/tick sprint` where the server has it: Create skips depot and press processing while the game is
        frozen, even during `/tick step` (its behaviours check `isFrozen()`), and a sprint unfreezes the
        game for its ticks, then freezes it again. Else `/tick step`; else real time."""
        if not self.frozen:
            time.sleep(n / 20 + 0.2)
            return
        before = self.gametime()
        # Vanilla 1.21.1's sprint runs one tick more than asked; learn the overshoot and ask for less.
        out = self.cmd(f'tick sprint {max(1, n - self.sprint_bias)}') if self.sprint else ''
        if 'sprint' not in out.lower():
            self.sprint = False
            self.cmd(f'tick step {n}')
        deadline = time.monotonic() + n / 20 * 4 + 30
        while time.monotonic() < deadline:
            now = self.gametime()
            if now is not None and before is not None and now >= before + max(1, n - self.sprint_bias):
                if self.sprint:
                    self.wait_frozen()
                    now = self.gametime()
                    if n - self.sprint_bias >= 1 and now - before != n:
                        self.sprint_bias = max(0, self.sprint_bias + (now - before - n))
                return
            time.sleep(0.05 if n < 10 else 0.2)
        raise TimeoutError(f'{self.name}: {n} ticks did not pass')

    def wait_frozen(self):
        for _ in range(100):
            if 'frozen' in self.cmd('tick query').lower().split('\n')[0]:
                return
            time.sleep(0.05)

    def block_nbt(self, rel):
        x, y, z = at(rel)
        out = self.cmd(f'data get block {x} {y} {z}')
        found = snbt.find_all(out)
        return (found[0] if found else None), out

    def block_is(self, rel, candidates):
        x, y, z = at(rel)
        for c in candidates:
            out = self.cmd(f'execute if block {x} {y} {z} {c}')
            if 'passed' in out.lower():
                return c
        return 'other'

    def entities(self, rel, radius, kind='minecraft:item'):
        x, y, z = at(rel)
        sel = f'@e[type={kind},x={fmt(x + 0.5)},y={fmt(y + 0.5)},z={fmt(z + 0.5)},distance=..{radius}]'
        out = self.cmd(f'execute as {sel} run data get entity @s')
        return snbt.find_all(out), out


def run_scenario(side, sc, record):
    """Plays one scenario on one server; fills `record` (side's part of the result)."""
    side.clear()
    record['setup'] = []
    for c in sc.get('setup', []) + sc.get(side.name, []):
        c = place(c)
        out = side.cmd(c)
        record['setup'].append({'cmd': c, 'out': out, 'error': any(m in out for m in ERROR_MARKS)})
    ticks = 0
    start = side.gametime()
    record['probes'] = []
    for st in sc['steps']:
        if 'tick' in st:
            side.step(st['tick'])
            ticks += st['tick']
            continue
        if 'cmd' in st:
            c = place(st['cmd'])
            out = side.cmd(c)
            record['setup'].append({'cmd': c, 'out': out, 'at': ticks,
                                    'error': any(m in out for m in ERROR_MARKS)})
            continue
        if f'cmd_{side.name}' in st:
            c = place(st[f'cmd_{side.name}'])
            out = side.cmd(c)
            record['setup'].append({'cmd': c, 'out': out, 'at': ticks,
                                    'error': any(m in out for m in ERROR_MARKS)})
            continue
        if 'cmd_oracle' in st or 'cmd_horizon' in st:
            continue
        now = side.gametime()
        probe = {'probe': st['probe'], 'tick': ticks,
                 'gametime': None if now is None or start is None else now - start}
        if 'kinetic' in st:
            nbt, raw = side.block_nbt(st['kinetic'])
            probe['value'], probe['raw'] = normalize.kinetic(side.name, nbt), raw
        elif 'contents' in st:
            nbt, raw = side.block_nbt(st['contents'])
            probe['value'], probe['raw'] = normalize.contents(nbt), raw
        elif 'fluids' in st:
            nbt, raw = side.block_nbt(st['fluids'])
            probe['value'], probe['raw'] = normalize.fluids(nbt), raw
        elif 'block' in st:
            probe['value'] = side.block_is(st['block'], st['is'])
        elif 'items' in st:
            ents, raw = side.entities(st['items'], st.get('r', 1.5))
            probe['value'], probe['raw'] = normalize.entity_items(ents), raw
        elif 'nbt' in st:
            nbt, raw = side.block_nbt(st['nbt'])
            key = st['key'].get(side.name) if isinstance(st['key'], dict) else st['key']
            probe['value'] = None if nbt is None or key is None else dig(nbt, key)
            probe['raw'] = raw
        elif 'positions' in st:
            ents, raw = side.entities(st['positions'], st.get('r', 3))
            probe['value'] = sorted([e.get('Item', {}).get('id', '?'), int(e.get('Item', {}).get('count', 1))]
                                    + [round(float(e['Pos'][i]) - ORIGIN[i], 1) for i in range(3)] for e in ents)
            probe['raw'] = raw
        elif 'belt' in st:
            probe['value'], probe['raw'] = belt_items(side, st)
        elif 'entity' in st:
            ents, raw = side.entities(st['entity'], st.get('r', 1.5), st.get('type', 'minecraft:item'))
            probe['value'], probe['raw'] = [dig(e, st['key']) for e in ents], raw
        probe['tol'] = st.get('tol', 0.01)
        record['probes'].append(probe)


def dig(nbt, path):
    for part in path.split('.'):
        if isinstance(nbt, dict):
            nbt = nbt.get(part)
        elif isinstance(nbt, list) and part.isdigit() and int(part) < len(nbt):
            nbt = nbt[int(part)]
        else:
            return None
    return nbt


def belt_items(side, st):
    """Items on a belt as sorted [id, count, position from the start edge]: both keep them in the
    controller's (start part's) inventory, `Inventory.Items[].Pos`."""
    start, run_axis, sign, length = st['belt'], st['axis'], st.get('sign', 1), st['length']
    k = 'xyz'.index(run_axis)
    if True:
        nbt, raw = side.block_nbt(start)
        items = []
        for t in dig(nbt or {}, 'Inventory.Items') or []:
            item = t.get('Item', {})
            items.append([item.get('id'), int(item.get('count', 1)), round(float(t.get('Pos', 0)), 2)])
        return sorted(items, key=lambda i: i[2]), raw
    centre = [start[i] + (0.5 * (length - 1) * sign if i == k else 0) for i in range(3)]
    ents, raw = side.entities(centre, length / 2 + 1.5)
    edge = at(start)[k] + (0 if sign > 0 else 1)
    items = []
    for e in ents:
        item = e.get('Item', {})
        pos = (float(e['Pos'][k]) - edge) * sign
        # On the belt: above the ground (the belt's top is 13/16 up), within its length.
        if -0.5 <= pos <= length + 0.5 and float(e['Pos'][1]) - at(start)[1] >= 0.4:
            items.append([item.get('id'), int(item.get('count', 1)), round(pos, 2)])
    return sorted(items, key=lambda i: i[2]), raw


def load_scenarios(selected):
    out = []
    for f in sorted((HERE / 'scenarios').glob('*.json')):
        doc = json.loads(f.read_text())
        for sc in doc['scenarios']:
            sc['feature'] = doc['feature']
            if not selected or sc['name'] in selected or doc['feature'] in selected:
                out.append(sc)
    return out


def cmd_run(args):
    scenarios = load_scenarios(set(args.only))
    ports = {'oracle': servers.ORACLE['rcon'], 'horizon': servers.HORIZON['rcon']}
    sides = [Side(name, ports[name]).connect(5) for name in args.sides.split(',')]
    for s in sides:
        print(f'{s.name}: ' + ' | '.join(s.prepare_world()))
    RESULTS.mkdir(parents=True, exist_ok=True)
    for sc in scenarios:
        began = time.monotonic()
        result = {'name': sc['name'], 'feature': sc['feature'], 'what': sc.get('what', ''),
                  'informational': sc.get('informational'),
                  'oracle': {}, 'horizon': {}}
        errors = {}

        def play(side):
            try:
                run_scenario(side, sc, result[side.name])
            except Exception as e:  # recorded, the other side still runs
                errors[side.name] = f'{type(e).__name__}: {e}'

        threads = [threading.Thread(target=play, args=(s,)) for s in sides]
        result['sides'] = [s.name for s in sides]
        for t in threads:
            t.start()
        for t in threads:
            t.join()
        result['errors'] = errors
        result['verdict'] = verdict(result)
        (RESULTS / f"{sc['name']}.json").write_text(json.dumps(result, indent=1))
        print(f"{sc['feature']:>10} {sc['name']:<40} {result['verdict']['summary']:<9} "
              f"{time.monotonic() - began:5.1f} s {errors or ''}")
    if not args.no_report:
        write_report()


def verdict(result):
    o, h = result['oracle'].get('probes', []), result['horizon'].get('probes', [])
    rows = []
    for po, ph in zip(o, h):
        ok = normalize.compare(po.get('value'), ph.get('value'), po.get('tol', 0.01))
        rows.append({'probe': po['probe'], 'tick': po['tick'], 'oracle': po.get('value'),
                     'horizon': ph.get('value'), 'match': ok})
    setup_diff = []
    so, sh = result['oracle'].get('setup', []), result['horizon'].get('setup', [])
    for side, recs in (('oracle', so), ('horizon', sh)):
        for rec in recs:
            if rec['error']:
                setup_diff.append({'side': side, 'cmd': rec['cmd'], 'out': rec['out'][:300]})
    if result.get('errors') or len(o) != len(h):
        summary = 'ERROR'
    elif result.get('informational'):
        summary = 'INFO'
    elif all(r['match'] for r in rows):
        summary = 'MATCH'
    else:
        summary = 'MISMATCH'
    return {'summary': summary, 'rows': rows, 'command_errors': setup_diff,
            'matched': sum(r['match'] for r in rows), 'probes': len(rows)}


def show(v):
    if isinstance(v, dict) and set(v) >= {'speed', 'overstressed'}:
        return (f"speed {v['speed']:g} (theor. {v['theoretical']:g}), stress {v['stress']:g}/{v['capacity']:g}"
                + (' **overstressed**' if v['overstressed'] else ''))
    if v == {} or v == []:
        return 'empty'
    if isinstance(v, dict) and 'block_entity' in v:
        return 'no block entity'
    if isinstance(v, dict):
        return ', '.join(f'{k.split(":")[-1]} x{n}' for k, n in v.items())
    if isinstance(v, list):
        return '; '.join(f'{i[0].split(":")[-1]} x{i[1]} @{",".join(str(c) for c in i[2:])}'
                         if isinstance(i, list) else str(i) for i in v)
    return f'`{v}`'


def write_report():
    from report import write
    write(sorted(RESULTS.glob('*.json')), show)


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(dest='command', required=True)
    up = sub.add_parser('up')
    up.add_argument('--create-jar', type=Path, default=servers.DEFAULT_CREATE_JAR)
    up.add_argument('--hmod', type=Path, default=servers.ROOT / 'fork-mods/create/target/horizon-mod/create.hmod')
    up.add_argument('--resources', type=Path, default=servers.DEFAULT_RESOURCES)
    up.add_argument('--only', choices=['oracle', 'horizon'])
    sub.add_parser('down')
    r = sub.add_parser('run')
    r.add_argument('only', nargs='*', help='scenario names or features; default all')
    r.add_argument('--sides', default='oracle,horizon', help='debugging: run on one side only')
    r.add_argument('--no-report', action='store_true')
    sub.add_parser('report')
    args = p.parse_args()
    if args.command == 'up':
        if args.only != 'horizon':
            print('oracle:', servers.oracle_up(args.create_jar))
        if args.only != 'oracle':
            print('horizon:', servers.horizon_up(args.hmod, args.resources))
        for name, port in (('oracle', servers.ORACLE['rcon']), ('horizon', servers.HORIZON['rcon'])):
            if args.only and args.only != name:
                continue
            Rcon('127.0.0.1', port, servers.PASSWORD).connect(wait=600).close()
            print(f'{name}: RCON up on 127.0.0.1:{port}')
    elif args.command == 'down':
        servers.oracle_down()
        servers.horizon_down()
    elif args.command == 'run':
        cmd_run(args)
    else:
        write_report()


if __name__ == '__main__':
    main()
