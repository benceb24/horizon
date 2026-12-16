"""The two servers the Create harness compares, both on 127.0.0.1 only.

- The oracle: NeoForge 21.1.233 (Minecraft 1.21.1) with Create 6.0.10 alone (it bundles Flywheel, Ponder
  and Registrate through jar-in-jar), installed by tools/neoforge_oracle.py under .local/neoforge-oracle and
  run in an eclipse-temurin:21 container with no restart policy (a test fixture).
- Horizon: the dedicated server (`horizon-server run`) built from this checkout, with the Create port's
  `create.hmod` in its `horizon-mods/`.

Both get a fresh flat world on every `up`. Nothing here touches another server or port 25565.
"""
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
WORK = ROOT / '.local' / 'create-parity'
PASSWORD = 'create-parity-local'

NEOFORGE = '21.1.233'
os.environ.setdefault('HORIZON_NEOFORGE', NEOFORGE)
sys.path.insert(0, str(ROOT / 'tools'))
import neoforge_oracle  # noqa: E402

ORACLE = {
    'name': 'oracle', 'container': os.environ.get('CREATE_PARITY_ORACLE_CONTAINER', 'horizon-create-parity-oracle'),
    'image': 'eclipse-temurin:21-jre',
    'port': int(os.environ.get('CREATE_PARITY_ORACLE_PORT', 25601)),
    'rcon': int(os.environ.get('CREATE_PARITY_ORACLE_RCON', 25611)),
}
HORIZON = {
    'name': 'horizon',
    'port': int(os.environ.get('CREATE_PARITY_HORIZON_PORT', 25602)),
    'rcon': int(os.environ.get('CREATE_PARITY_HORIZON_RCON', 25612)),
}

DEFAULT_CREATE_JAR = Path('/home/benceb/minecraft/create-plus/mods/create-1.21.1-6.0.10.jar')
DEFAULT_RESOURCES = Path('/srv/homeserver/minecraft/horizon/resources')

ORACLE_PROPERTIES = f"""level-type=minecraft\\:flat
online-mode=false
server-ip=0.0.0.0
server-port={ORACLE['port']}
enable-rcon=true
rcon.port={ORACLE['rcon']}
rcon.password={PASSWORD}
broadcast-rcon-to-ops=false
spawn-protection=0
view-distance=4
simulation-distance=4
generate-structures=false
spawn-monsters=false
spawn-animals=false
spawn-npcs=false
difficulty=peaceful
gamemode=creative
max-tick-time=-1
"""


def oracle_dir():
    return WORK / 'oracle'


def horizon_dir():
    return WORK / 'horizon'


def oracle_up(create_jar=DEFAULT_CREATE_JAR):
    """Installs NeoForge (once), lays out a fresh server folder and starts the container."""
    oracle_down()
    home = neoforge_oracle.install()
    run = oracle_dir()
    shutil.rmtree(run, ignore_errors=True)
    (run / 'mods').mkdir(parents=True)
    # Link the resolved path: a worktree's .local/neoforge-oracle is itself a symlink, and the container
    # only mounts the resolved folder.
    os.symlink((home / 'libraries').resolve(), run / 'libraries')
    shutil.copy2(create_jar, run / 'mods' / Path(create_jar).name)
    (run / 'eula.txt').write_text('eula=true\n')
    (run / 'server.properties').write_text(ORACLE_PROPERTIES)
    args = f'libraries/net/neoforged/neoforge/{NEOFORGE}/unix_args.txt'
    # The libraries link points into .local/neoforge-oracle: mount it (and the run folder) at the same path.
    mount = neoforge_oracle.LOCAL.resolve()
    command = ['docker', 'run', '-d', '--rm', '--name', ORACLE['container'], '--user', f'{os.getuid()}:{os.getgid()}',
               '-v', f'{mount}:{mount}:ro', '-v', f'{run}:{run}', '-w', str(run),
               '-p', f"127.0.0.1:{ORACLE['port']}:{ORACLE['port']}",
               '-p', f"127.0.0.1:{ORACLE['rcon']}:{ORACLE['rcon']}",
               '-e', 'HOME=/tmp', ORACLE['image'], 'java', '-Xmx3G', f'@{args}', 'nogui']
    subprocess.run(command, check=True, stdout=subprocess.DEVNULL)
    return run


def oracle_down():
    subprocess.run(['docker', 'stop', '-t', '60', ORACLE['container']], stdout=subprocess.DEVNULL,
                   stderr=subprocess.DEVNULL)


def horizon_binaries():
    target = Path(os.environ.get('CARGO_TARGET_DIR', ROOT / 'target')) / 'release'
    return target / 'horizon-server', target / 'horizon-client'


HORIZON_TOML_EXTRA = f"""
[properties]
enable-rcon = true
"rcon.port" = {HORIZON['rcon']}
"rcon.password" = "{PASSWORD}"
broadcast-rcon-to-ops = false
spawn-protection = 0
spawn-monsters = false
spawn-animals = false
spawn-npcs = false
pause-when-empty-seconds = 0
"""

_horizon_proc = None


def horizon_up(hmod, resources=DEFAULT_RESOURCES):
    """A fresh server folder with the Create port enabled; starts `horizon-server run` in the background."""
    global _horizon_proc
    horizon_down()
    server, client = horizon_binaries()
    for binary in (server, client):
        if not binary.exists():
            sys.exit(f'{binary} is missing: cargo build --release -p horizon-game --no-default-features '
                     f'--bin horizon-client && cargo build --release -p horizon-server')
    wasm_std = client.with_name('horizon-wasm-std.wasm')
    if not wasm_std.exists():
        sys.exit(f'{wasm_std} is missing: cargo-horizon-mod horizon-mod wasm-std {wasm_std}')
    run = horizon_dir()
    shutil.rmtree(run, ignore_errors=True)
    run.mkdir(parents=True)
    env = horizon_env(run)
    subprocess.run([str(server), 'init', '--eula', '--world', 'world', '--seed', '1', '--port', str(HORIZON['port']),
                    '--no-whitelist', '--offline', '--yes'], cwd=run, env=env, check=True,
                   stdout=subprocess.DEVNULL)
    toml = (run / 'server.toml').read_text()
    toml = set_key(toml, 'world', 'level_type', '"minecraft:flat"')
    toml = set_key(toml, 'world', 'generate_structures', 'false')
    toml = set_key(toml, 'world', 'game_mode', '"creative"')
    toml = set_key(toml, 'world', 'difficulty', '"peaceful"')
    toml = set_key(toml, 'server', 'bind', '"127.0.0.1"')
    toml = set_key(toml, 'server', 'view_distance', '4')
    toml = set_key(toml, 'server', 'simulation_distance', '4')
    toml = set_key(toml, 'engine', 'resources', f'"{resources}"')
    toml = set_key(toml, 'engine', 'path', f'"{client}"')
    toml = set_key(toml, 'engine', 'restart_on_crash', 'false')
    toml = set_key(toml, 'backups', 'every', '"0"')
    toml = set_key(toml, 'panel', 'bind', '""')
    toml = merge_properties(toml, HORIZON_TOML_EXTRA)
    (run / 'server.toml').write_text(toml)
    (run / 'horizon-mods').mkdir(exist_ok=True)
    shutil.copy2(hmod, run / 'horizon-mods' / 'create.hmod')
    (run / 'horizon-mods.txt').write_text('mod.create:true\n')
    log = (run / 'server-run.log').open('w')
    _horizon_proc = subprocess.Popen([str(server), 'run'], cwd=run, env=env, stdin=subprocess.PIPE, stdout=log,
                                     stderr=subprocess.STDOUT, start_new_session=True)
    (run / 'server-run.pid').write_text(str(_horizon_proc.pid))
    return run


def horizon_env(run):
    """CLAUDE.md: fresh homes for anything the game writes outside its folder; no audio."""
    home = run / 'home'
    env = dict(os.environ)
    for key, sub in (('HORIZON_HOME', 'horizon-home'), ('HORIZON_LAUNCHER_HOME', 'launcher-home'),
                     ('XDG_DATA_HOME', 'xdg-data'), ('XDG_CONFIG_HOME', 'xdg-config')):
        (home / sub).mkdir(parents=True, exist_ok=True)
        env[key] = str(home / sub)
    env['HORIZON_LAUNCHER_NO_SELF_UPDATE'] = '1'
    env['HORIZON_NO_AUDIO'] = '1'
    env['HORIZON_TEST_LOOPBACK'] = '1'
    return env


def horizon_down():
    global _horizon_proc
    pid_file = horizon_dir() / 'server-run.pid'
    pid = _horizon_proc.pid if _horizon_proc else (int(pid_file.read_text()) if pid_file.exists() else None)
    if pid is None:
        return
    try:
        os.killpg(pid, 2)  # Ctrl-C: `horizon-server run` stops the game cleanly
        for _ in range(60):
            os.killpg(pid, 0)
            time.sleep(1)
        os.killpg(pid, 9)
    except ProcessLookupError:
        pass
    _horizon_proc = None
    pid_file.unlink(missing_ok=True)


def set_key(toml, section, key, value):
    """Sets `key = value` in `[section]` of a server.toml `init` wrote, adding the section if needed."""
    lines = toml.splitlines()
    head = f'[{section}]'
    if head not in lines:
        lines += ['', head]
    start = lines.index(head) + 1
    end = next((i for i in range(start, len(lines)) if lines[i].startswith('[')), len(lines))
    for i in range(start, end):
        if lines[i].split('=')[0].strip() == key:
            lines[i] = f'{key} = {value}'
            return '\n'.join(lines) + '\n'
    lines.insert(end, f'{key} = {value}')
    return '\n'.join(lines) + '\n'


def merge_properties(toml, extra):
    for line in extra.strip().splitlines()[1:]:
        key, value = (s.strip() for s in line.split('=', 1))
        toml = set_key(toml, 'properties', key, value)
    return toml
