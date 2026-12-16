#!/usr/bin/env python3
"""Player checks: the Create port in a real single-player game (the window is a client of its own server
thread, as players play), driven through horizon-ctl with real clicks and placements.

    python3 tools/create_parity/ingame.py                 # every check
    python3 tools/create_parity/ingame.py depot chain     # some
    python3 tools/create_parity/ingame.py smoke           # the quick subset run after every merge
    python3 tools/create_parity/ingame.py t1              # every check of a package (ingame_checks/t1.py)
    python3 tools/create_parity/ingame.py --list          # the checks, their package, smoke or not
    python3 tools/create_parity/ingame.py --keep          # leave the game running afterwards

The checks live in ingame_checks/<package>.py (base.py: the checks from before the split), each with
`CHECKS = {name: function}` and optionally `SMOKE = [names]`; helpers are in ingame_lib.py. Two packages
naming the same check is an error.

Needs target/fast/{horizon-client,horizon-ctl,horizon-wasm-std.wasm} (use_build.sh links a shared
build), the built create.hmod, prepared 26.3 resources (--resources) and Xvfb. Everything the game
writes goes to .local/create-ingame (CLAUDE.md: fresh homes, no audio). The RCON harness (run.py) can't
see these: clicks predicted on the client, placement state from the player's look, fluids a bucket pours.
After each check the game goes back to the playing screen in creative (`ingame_lib.settle`), so one
failed check doesn't fail the rest. Each check prints `PASS|FAIL <check>: <what> [<detail>]` lines and
then `TIME <check> <seconds>s`.
"""
import argparse
import importlib
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import ingame_lib as lib  # noqa: E402

# An old create.hmod for the upgrade checks, built once (see game/old-hmod/README.md).
OLD_HMOD = Path('/home/benceb/workspaces/horizon/.local/create-95/game/old-hmod/create.hmod')


def load_checks():
    """(checks {name: function}, smoke [names], owner {name: package}), base first, then by name."""
    checks, smoke, owner = {}, [], {}
    files = sorted((HERE / 'ingame_checks').glob('*.py'), key=lambda p: (p.stem != 'base', p.stem))
    for path in files:
        if path.name.startswith('_'):
            continue
        mod = importlib.import_module(f'ingame_checks.{path.stem}')
        for name, fn in getattr(mod, 'CHECKS', {}).items():
            if name in owner:
                raise SystemExit(f'check {name!r} is in both ingame_checks/{owner[name]}.py and {path.name}')
            owner[name] = path.stem
            checks[name] = fn
        for name in getattr(mod, 'SMOKE', ()):
            if name not in checks or owner[name] != path.stem:
                raise SystemExit(f'{path.name}: SMOKE names {name!r}, not one of its own CHECKS')
            smoke.append(name)
    return checks, smoke, owner


def select(only, checks, smoke, owner):
    """The check names `only` asks for (check names, package names, `smoke`), in suite order."""
    if not only:
        return list(checks)
    want = set()
    for word in only:
        if word == 'smoke':
            want |= set(smoke)
        elif word in checks:
            want.add(word)
        elif word in set(owner.values()) or (HERE / 'ingame_checks' / f'{word}.py').exists():
            want |= {n for n, o in owner.items() if o == word}
        else:
            raise SystemExit(f'no check or package {word!r} (try --list)')
    return [n for n in checks if n in want]


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument('only', nargs='*', help='check names, package names (base, t1, ...) or smoke')
    p.add_argument('--resources', type=Path, default=lib.DEFAULT_RESOURCES)
    p.add_argument('--keep', action='store_true')
    p.add_argument('--list', action='store_true', help='list the checks and stop')
    p.add_argument('--old-hmod', type=Path, default=OLD_HMOD if OLD_HMOD.exists() else None,
                   help=f'a create.hmod of an older port, for the *_upgrade checks (default {OLD_HMOD} when it exists)')
    args = p.parse_args()
    checks, smoke, owner = load_checks()
    if args.list:
        for name in checks:
            print(f"{name:24} {owner[name]:6} {'smoke' if name in smoke else ''}")
        return
    names = select(args.only, checks, smoke, owner)
    lib.RESOURCES[0] = args.resources
    lib.OLD_HMOD[0] = args.old_hmod
    xvfb = lib.up(args.resources, 'ingame')
    failed = 0
    try:
        for name in names:
            started = time.time()
            try:
                results = checks[name]()
            except Exception as e:  # noqa: BLE001 - a broken check is a failure, keep going
                results = [(name, False, f'error: {e}')]
            for what, ok, detail in results:
                # ok None: skipped (a setup the run wasn't given, such as --old-hmod); not a failure.
                failed += ok is not None and not ok
                status = 'SKIP' if ok is None else 'PASS' if ok else 'FAIL'
                print(f"{status} {name}: {what} [{detail}]", flush=True)
            try:
                lib.settle()
            except Exception as e:  # noqa: BLE001 - the game itself is gone: later checks say so
                print(f'FAIL {name}: the game went back to playing after the check [error: {e}]', flush=True)
                failed += 1
            print(f'TIME {name} {time.time() - started:.0f}s', flush=True)
    finally:
        if not args.keep:
            lib.ctl('quit', check=False)
            time.sleep(3)
            if xvfb:
                xvfb.terminate()
    sys.exit(1 if failed else 0)


if __name__ == '__main__':
    main()
