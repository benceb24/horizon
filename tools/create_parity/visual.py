#!/usr/bin/env python3
"""Visual pass: the same Create scenes, seen by a Java client on the oracle and by Horizon's client on the port.

    python3 tools/create_parity/visual.py up          # both clients join their servers (servers: run.py up)
    python3 tools/create_parity/visual.py capture [SCENE ...]
    python3 tools/create_parity/visual.py down

- Java: the NeoForge 21.1.233 client (tools/neoforge_oracle.py client()) with Create 6.0.10, on an Xvfb
  display, joining 127.0.0.1:25601 as `Bench`; frames grabbed from the display with ffmpeg (x11grab).
- Horizon: `horizon-client --offscreen --control --server 127.0.0.1:25602 --name Viewer`; frames from
  `horizon-ctl screenshot`.
Both players are put in spectator mode and placed through RCON (`tp NAME x y z yaw pitch`), so the two cameras
match. Each scene is captured several times a fixed real-time interval apart, both games running unfrozen, so
rotation direction and speed show between frames. Captures go to .local/create-parity/visual/<scene>/ (they
hold Minecraft's and Create's art: never committed).
"""
import argparse
import json
import os
import shutil
import subprocess
import sys
import time
import zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import servers  # noqa: E402
from run import Side, place, at  # noqa: E402

VIS = servers.WORK / 'visual'
DISPLAY = os.environ.get('CREATE_PARITY_DISPLAY', ':77')
WIDTH, HEIGHT = 960, 540
JAVA_NAME, HORIZON_NAME = 'Bench', 'Viewer'
CTL_SOCKET = Path(os.environ.get('CREATE_PARITY_CTL_SOCKET', f'/tmp/create-parity-ctl-{os.getuid()}.sock'))  # Unix socket paths are limited to 108 bytes

OPTIONS = {
    'version': '3955', 'renderDistance': '6', 'simulationDistance': '5', 'guiScale': '2', 'fov': '0.0',
    'pauseOnLostFocus': 'false', 'chatVisibility': '2', 'onboardAccessibility': 'false', 'skipMultiplayerWarning': 'true',
    'joinedFirstServer': 'true', 'tutorialStep': 'none', 'narrator': '0', 'soundCategory_master': '0.0',
    'graphicsMode': '1', 'maxFps': '60', 'enableVsync': 'false', 'bobView': 'false', 'darkMojangStudiosBackground': 'true',
}


def pid_file(name):
    return VIS / f'{name}.pid'


def spawn(name, command, env, cwd, log):
    """Starts `command` under the render group (`sg render`: the GPU device nodes), in its own session."""
    script = VIS / f'{name}.sh'
    script.write_text('#!/bin/sh\nexec ' + ' '.join(sh_quote(c) for c in command) + '\n')
    script.chmod(0o755)
    proc = subprocess.Popen(['sg', 'render', '-c', str(script)], env=env, cwd=cwd, stdout=log,
                            stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL, start_new_session=True)
    pid_file(name).write_text(str(proc.pid))
    return proc


def sh_quote(s):
    s = str(s)
    return s if s and all(c.isalnum() or c in '-_./:=@,+' for c in s) else "'" + s.replace("'", "'\\''") + "'"


def kill(name):
    f = pid_file(name)
    if not f.exists():
        return
    pid = int(f.read_text())
    try:
        os.killpg(pid, 15)
        for _ in range(30):
            os.killpg(pid, 0)
            time.sleep(0.5)
        os.killpg(pid, 9)
    except ProcessLookupError:
        pass
    f.unlink(missing_ok=True)


def extract_natives(jars, target):
    target.mkdir(parents=True, exist_ok=True)
    for jar in jars:
        if 'natives-' not in jar.name:
            continue
        with zipfile.ZipFile(jar) as archive:
            for n in archive.namelist():
                if n.endswith(('.so', '.dylib', '.jnilib', '.dll')):
                    out = target / Path(n).name
                    if not out.exists():
                        out.write_bytes(archive.read(n))


def java_up(create_jar):
    import neoforge_oracle
    VIS.mkdir(parents=True, exist_ok=True)
    kill('xvfb')
    log = (VIS / 'xvfb.log').open('w')
    xvfb = subprocess.Popen(['Xvfb', DISPLAY, '-screen', '0', f'{WIDTH}x{HEIGHT}x24', '-nolisten', 'tcp'],
                            stdout=log, stderr=subprocess.STDOUT, start_new_session=True)
    pid_file('xvfb').write_text(str(xvfb.pid))
    game_dir = servers.WORK / 'java-client'
    shutil.rmtree(game_dir, ignore_errors=True)
    (game_dir / 'mods').mkdir(parents=True)
    shutil.copy2(create_jar, game_dir / 'mods' / Path(create_jar).name)
    (game_dir / 'options.txt').write_text(''.join(f'{k}:{v}\n' for k, v in OPTIONS.items()))
    natives = servers.WORK / 'java-natives'
    assets = servers.WORK / 'java-assets'
    (assets / 'indexes').mkdir(parents=True, exist_ok=True)
    _, command = neoforge_oracle.client_command(
        'java', '3G', game_dir, natives, assets,
        game=['--width', str(WIDTH), '--height', str(HEIGHT), '--quickPlayMultiplayer',
              f"127.0.0.1:{servers.ORACLE['port']}"])
    extract_natives(neoforge_oracle.client()[3], natives)
    env = dict(os.environ, DISPLAY=DISPLAY, ALSOFT_DRIVERS='null', HOME=str(servers.WORK / 'java-home'))
    (servers.WORK / 'java-home').mkdir(exist_ok=True)
    spawn('java-client', command, env, game_dir, (VIS / 'java-client.log').open('w'))


def horizon_up(resources):
    _, client = servers.horizon_binaries()
    run = servers.WORK / 'horizon-client'
    shutil.rmtree(run, ignore_errors=True)
    run.mkdir(parents=True)
    env = servers.horizon_env(run)
    (run / 'horizon-mods').mkdir()
    shutil.copy2(servers.ROOT / 'fork-mods/create/target/horizon-mod/create.hmod', run / 'horizon-mods' / 'create.hmod')
    (run / 'horizon-mods.txt').write_text('mod.create:true\n')
    env['DISPLAY'] = DISPLAY  # winit wants a display even offscreen: the Xvfb the Java client uses
    command = [client, '--offscreen', '--control', '--control-socket', CTL_SOCKET, '--resources', resources,
               '--width', str(WIDTH), '--height', str(HEIGHT), '--render-distance', '6',
               '--server', f"127.0.0.1:{servers.HORIZON['port']}", '--name', HORIZON_NAME, '--game-dir', run]
    spawn('horizon-client', command, env, run, (VIS / 'horizon-client.log').open('w'))


def ctl(line, timeout=60):
    """One control-socket line (horizon-client --control): text line in, one JSON line out."""
    import socket
    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as sock:
        sock.settimeout(timeout)
        sock.connect(str(CTL_SOCKET))
        sock.sendall((line + '\n').encode())
        data = b''
        while not data.endswith(b'\n'):
            chunk = sock.recv(65536)
            if not chunk:
                break
            data += chunk
    return json.loads(data.decode() or '{}')


def wait_joined(side, name, timeout=600):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if name in side.cmd('list'):
            return True
        time.sleep(2)
    raise TimeoutError(f'{name} did not join {side.name}')


def sides():
    return Side('oracle', servers.ORACLE['rcon']).connect(5), Side('horizon', servers.HORIZON['rcon']).connect(5)


def prepare_viewers(o, h):
    for side, name in ((o, JAVA_NAME), (h, HORIZON_NAME)):
        side.cmd(f'gamemode spectator {name}')
        side.cmd('time set noon')
        side.cmd(f'effect give {name} minecraft:night_vision infinite 0 true')
        side.cmd('tick unfreeze')
        side.frozen = False


def grab_java(path):
    subprocess.run(['ffmpeg', '-loglevel', 'error', '-y', '-f', 'x11grab', '-video_size', f'{WIDTH}x{HEIGHT}',
                    '-i', f'{DISPLAY}.0', '-frames:v', '1', str(path)], check=True, timeout=30)


def grab_horizon(path):
    out = ctl(f'screenshot {path}')
    if out.get('ok') is False or 'error' in out:
        raise RuntimeError(json.dumps(out))


def pair(java, horizon, out):
    """Java left, Horizon right, one image."""
    for _ in range(50):  # the game writes its screenshot after the next frame
        if horizon.exists():
            break
        time.sleep(0.1)
    subprocess.run(['ffmpeg', '-loglevel', 'error', '-y', '-i', str(java), '-i', str(horizon), '-filter_complex',
                    f'[1]scale={WIDTH}:{HEIGHT}[h];[0][h]hstack', str(out)], timeout=30)


def capture(names):
    scenes = json.loads((HERE / 'visual_scenes.json').read_text())['scenes']
    o, h = sides()
    prepare_viewers(o, h)
    index = []
    for sc in scenes:
        if names and sc['name'] not in names:
            continue
        out = VIS / sc['name']
        shutil.rmtree(out, ignore_errors=True)
        out.mkdir(parents=True)
        for side in (o, h):
            side.clear()
            for c in sc.get('setup', []) + sc.get(side.name, []):
                side.cmd(place(c))
        time.sleep(sc.get('settle', 4))
        for side in (o, h):
            for c in sc.get('steps_after', []):
                side.cmd(place(c))
        cams = sc.get('cameras') or [sc['camera']]
        shots = []
        for ci, cam in enumerate(cams):
            x, y, z = at(cam['pos'])
            for side, name in ((o, JAVA_NAME), (h, HORIZON_NAME)):
                side.cmd(f"tp {name} {x} {y} {z} {cam['yaw']} {cam['pitch']}")
            time.sleep(3)  # chunks and the camera settle
            for k in range(sc.get('frames', 3)):
                began = time.monotonic()
                jp, hp = out / f'cam{ci}-java-{k}.png', out / f'cam{ci}-horizon-{k}.png'
                grab_java(jp)
                grab_horizon(hp)
                pair(jp, hp, out / f'cam{ci}-pair-{k}.png')
                shots.append({'camera': ci, 'frame': k, 'java': jp.name, 'horizon': hp.name,
                              'grab_seconds': round(time.monotonic() - began, 2)})
                time.sleep(max(0.0, sc.get('interval', 0.25) - (time.monotonic() - began)))
        (out / 'shots.json').write_text(json.dumps({'scene': sc, 'shots': shots}, indent=1))
        index.append(sc['name'])
        print(f"{sc['name']}: {len(shots)} pairs -> {out}")
    for side in (o, h):
        side.cmd('tick freeze')


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(dest='command', required=True)
    up = sub.add_parser('up')
    up.add_argument('--create-jar', type=Path, default=servers.DEFAULT_CREATE_JAR)
    up.add_argument('--resources', type=Path, default=servers.DEFAULT_RESOURCES)
    up.add_argument('--only', choices=['java', 'horizon'])
    c = sub.add_parser('capture')
    c.add_argument('scenes', nargs='*')
    sub.add_parser('down')
    args = p.parse_args()
    if args.command == 'up':
        VIS.mkdir(parents=True, exist_ok=True)
        o, h = sides()
        if args.only != 'horizon':
            java_up(args.create_jar)
        if args.only != 'java':
            horizon_up(args.resources)
        if args.only != 'horizon':
            wait_joined(o, JAVA_NAME)
            print('java client joined')
        if args.only != 'java':
            wait_joined(h, HORIZON_NAME)
            print('horizon client joined')
    elif args.command == 'capture':
        capture(set(args.scenes))
    else:
        kill('java-client')
        kill('horizon-client')
        kill('xvfb')


if __name__ == '__main__':
    main()
