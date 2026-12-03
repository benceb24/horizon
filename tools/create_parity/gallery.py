#!/usr/bin/env python3
"""Block gallery: every block state in a list, set alone on both servers and photographed close up by both
clients (the visual pass's Java client on the oracle, Horizon's on the port), Java left, Horizon right.

    python3 tools/create_parity/visual.py up                 # servers (run.py up) and clients first
    python3 tools/create_parity/gallery.py NAME --all         # the default state of every block the port declares
    python3 tools/create_parity/gallery.py NAME --states FILE # one block state per line, `#` comments
    python3 tools/create_parity/gallery.py NAME --states FILE --turning   # each on a creative motor's shaft

Writes .local/create-parity/gallery/NAME/<index>-<block>.png (a pair per state) and sheet-<k>.png contact sheets
(6 pairs each, in order) with index.txt naming them. The pictures hold Minecraft's and Create's art: never
committed.
"""
import argparse
import json
import math
import shutil
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import servers  # noqa: E402
import visual  # noqa: E402

OUT = servers.WORK / 'gallery'
BATCH = 24
SPACING = 4
# Where the row of blocks starts: away from the scenario area, on the flat world's grass.
ROW = (40, -60, 40)
# From the block's corner: above, in front (south), to the east; the second view from the north-west.
CAMERAS = [(1.9, 1.3, 2.5), (-0.9, 1.3, -1.5)]


def declared_blocks():
    root = servers.ROOT / 'fork-mods/create/data/create/horizon/block'
    return sorted(f'create:{p.stem}' for p in root.glob('*.json'))


def look(eye, target):
    dx, dy, dz = (t - e for t, e in zip(target, eye))
    yaw = math.degrees(math.atan2(-dx, dz))
    pitch = -math.degrees(math.atan2(dy, math.hypot(dx, dz)))
    return yaw, pitch


def crop_pair(java, horizon, out):
    w, h = 440, 400
    x, y = (visual.WIDTH - w) // 2, (visual.HEIGHT - h) // 2
    for _ in range(50):
        if horizon.exists():
            break
        time.sleep(0.1)
    subprocess.run(['ffmpeg', '-loglevel', 'error', '-y', '-i', str(java), '-i', str(horizon), '-filter_complex',
                    f'[0]crop={w}:{h}:{x}:{y}[a];[1]scale={visual.WIDTH}:{visual.HEIGHT},crop={w}:{h}:{x}:{y}[b];'
                    '[a][b]hstack', str(out)], timeout=30)


def sheets(out, pairs):
    """Contact sheets of 6 pairs (2 across, 3 down)."""
    index = []
    for k in range(0, len(pairs), 6):
        group = pairs[k:k + 6]
        while len(group) < 6:
            group.append(group[-1])
        inputs = sum((['-i', str(p)] for p in group), [])
        rows = ''.join(f'[{2 * r}][{2 * r + 1}]hstack[r{r}];' for r in range(3))
        sheet = out / f'sheet-{k // 6:03d}.png'
        subprocess.run(['ffmpeg', '-loglevel', 'error', '-y', *inputs, '-filter_complex',
                        rows + '[r0][r1][r2]vstack=inputs=3', str(sheet)], timeout=60)
        index.append(f'{sheet.name}: ' + ' | '.join(p.stem for p in pairs[k:k + 6]))
    (out / 'index.txt').write_text('\n'.join(index) + '\n')


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument('name')
    p.add_argument('--all', action='store_true')
    p.add_argument('--states', type=Path)
    p.add_argument('--turning', action='store_true', help='a creative motor under each block (16 rpm)')
    p.add_argument('--settle', type=float, default=2.5)
    p.add_argument('--views', type=int, default=1, help='1: from the south-east; 2: also from the north-west')
    args = p.parse_args()
    states = declared_blocks() if args.all else [
        line.strip() for line in args.states.read_text().splitlines() if line.strip() and not line.startswith('#')]
    out = OUT / args.name
    shutil.rmtree(out, ignore_errors=True)
    out.mkdir(parents=True)
    o, h = visual.sides()
    visual.prepare_viewers(o, h)
    x0, y0, z0 = ROW
    pairs = []
    for b in range(0, len(states), BATCH):
        batch = states[b:b + BATCH]
        x1 = x0 + SPACING * len(batch)
        for side in (o, h):
            side.cmd(f'forceload add {x0 - 8} {z0 - 8} {x1 + 8} {z0 + 8}')
            side.cmd(f'fill {x0 - 2} {y0} {z0 - 3} {x1 + 2} {y0 + 4} {z0 + 3} minecraft:air')
            side.cmd(f'fill {x0 - 2} {y0 - 1} {z0 - 3} {x1 + 2} {y0 - 1} {z0 + 3} minecraft:grass_block')
            side.cmd('kill @e[type=minecraft:item]')
            for i, line in enumerate(batch):
                x = x0 + SPACING * i
                state, *extras = [part.strip() for part in line.split('|')]
                for extra in extras:  # `dx dy dz state`: another block beside it (a motor, a shaft)
                    dx, dy, dz, other = extra.split(None, 3)
                    side.cmd(f'setblock {x + int(dx)} {y0 + int(dy)} {z0 + int(dz)} {other}')
                if args.turning:
                    side.cmd(f'setblock {x} {y0} {z0} create:creative_motor[facing=up]')
                    side.cmd(f'setblock {x} {y0 + 1} {z0} {state}')
                else:
                    side.cmd(f'setblock {x} {y0} {z0} {state}')
        time.sleep(3)
        for i, state in enumerate(batch):
            x = x0 + SPACING * i
            y = y0 + (1 if args.turning else 0)
            n = b + i
            state = state.split('|')[0].strip()
            safe = state.replace('create:', '').replace('[', '_').replace(']', '').replace('=', '-').replace(',', '_')
            for v, cam in enumerate(CAMERAS[:args.views]):
                feet = (x + cam[0], y + cam[1], z0 + cam[2])
                eye = (feet[0], feet[1] + 1.62, feet[2])
                yaw, pitch = look(eye, (x + 0.5, y + 0.5, z0 + 0.5))
                for side, name in ((o, visual.JAVA_NAME), (h, visual.HORIZON_NAME)):
                    side.cmd(f'tp {name} {feet[0]:.2f} {feet[1]:.2f} {feet[2]:.2f} {yaw:.1f} {pitch:.1f}')
                time.sleep(args.settle)
                jp, hp = out / f'{n:03d}-java.png', out / f'{n:03d}-horizon.png'
                visual.grab_java(jp)
                visual.grab_horizon(hp)
                pair = out / f'{n:03d}{"abc"[v]}-{safe}.png'
                crop_pair(jp, hp, pair)
                jp.unlink(missing_ok=True)
                hp.unlink(missing_ok=True)
                pairs.append(pair)
            print(n, state, flush=True)
    sheets(out, pairs)
    for side in (o, h):
        side.cmd(f'forceload remove all')
        side.cmd('tick freeze')
    json.dump(states, (out / 'states.json').open('w'), indent=0)


if __name__ == '__main__':
    main()
