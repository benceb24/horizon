#!/usr/bin/env python3
"""Packs the Windows x64 launcher and game, cross-built on Linux, into one zip to unpack and run.

    horizon/
      horizon-launcher.exe   installs game/ at its first start and selects it (launcher/src/bundled.rs)
      game/                  the release folder xtask's `package` makes: the four programs, the wasm
                             runtime, PLAY.txt, the sources horizon-prepare compiles the exporters from
                             (no precompiled exporters: preparing needs a JDK 25), developer.json
      README.txt

Build first (see README.txt for the commands), then:

    python3 tools/windows_bundle.py --wasm-std PATH/horizon-wasm-std.wasm --out horizon-windows-x64.zip
    python3 tools/windows_bundle.py --wasm-std PATH/horizon-wasm-std.wasm --dir ~/horizon-sync --mods dist/mods

--dir writes the same tree unpacked into a folder (a synced one: Syncthing), replacing what an earlier run
put there and leaving other files alone; --mods adds a folder of .hmod files as mods/.
"""
import argparse
import hashlib
import io
import json
import shutil
import subprocess
import sys
import tarfile
import tempfile
import zipfile
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
TARGET = "x86_64-pc-windows-msvc"
# xtask's ARCHIVED: what a release folder takes from the checkout.
ARCHIVED = [
    "tools",
    "mods/horizon/src/test/java",
    "crates/horizon-prepare",
    "research-lock.json",
    "LICENSE",
    "LICENSES",
]
PROGRAMS = ["horizon-ctl.exe", "horizon-prepare.exe", "horizon-server.exe"]

README = """Horizon for Windows x64 (a local build)

1. Unpack this folder anywhere you can write to, and keep game/ beside horizon-launcher.exe.
2. Run horizon-launcher.exe. At its first start it installs game/ as the version
   {tag} and selects it; nothing is downloaded from GitHub.
3. Press Play. The first time it prepares Horizon from your own Minecraft 26.3: it finds
   Prism Launcher's files by itself (Settings > Game > Minecraft folder picks another).
   Preparing compiles small Java exporters, so it needs a JDK 25 (javac), on the PATH or
   in JAVA_HOME.

Mods: copy the .hmod files in mods/ into the instance's horizon-mods\ folder (Mods page >
Open folder), then turn them on in the game's Options > Mods.

No Microsoft account is needed: the game plays offline under the name it keeps
(set HORIZON_PLAYER_NAME for another). Online-mode servers need a signed-in account.

Without the launcher: in game/, run
    horizon-prepare.exe --prepare --prism-dir "%APPDATA%\\PrismLauncher"
    horizon-prepare.exe sounds --assets-dir "%APPDATA%\\PrismLauncher\\assets"
    horizon-client.exe --resources .local\\horizon-client\\26.3

Built from commit {revision}.
"""


def git(*args: str) -> bytes:
    return subprocess.run(["git", *args], cwd=REPO, check=True, capture_output=True).stdout


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--game", type=Path, default=REPO / "target" / TARGET / "release")
    parser.add_argument(
        "--launcher", type=Path, default=REPO / "launcher/target" / TARGET / "release/horizon-launcher.exe"
    )
    parser.add_argument("--wasm-std", type=Path, required=True)
    out = parser.add_mutually_exclusive_group(required=True)
    out.add_argument("--out", type=Path, help="a zip to write")
    out.add_argument("--dir", type=Path, help="a folder to write the tree into, unpacked")
    parser.add_argument("--mods", type=Path, help="a folder of .hmod files, copied as mods/")
    args = parser.parse_args()

    client = args.game / "horizon-official.exe"
    needed = [client, args.launcher, args.wasm_std, *(args.game / p for p in PROGRAMS)]
    missing = [str(p) for p in needed if not p.is_file()]
    if missing:
        print("missing: " + ", ".join(missing), file=sys.stderr)
        return 1
    if git("status", "--porcelain", "--untracked-files=no").strip():
        print("note: the checkout has uncommitted changes; the bundle names HEAD", file=sys.stderr)
    revision = git("rev-parse", "HEAD").decode().strip()

    with tempfile.TemporaryDirectory() as scratch:
        root = Path(scratch) / "horizon"
        game = root / "game"
        game.mkdir(parents=True)
        with tarfile.open(fileobj=io.BytesIO(git("archive", "--format=tar", "HEAD", *ARCHIVED))) as tar:
            tar.extractall(game, filter="data")
        shutil.copy2(REPO / "packaging/PLAY.txt", game / "PLAY.txt")
        shutil.copy2(client, game / "horizon-client.exe")
        for program in PROGRAMS:
            shutil.copy2(args.game / program, game / program)
        shutil.copy2(args.wasm_std, game / "horizon-wasm-std.wasm")
        # The game program alone: a commit that leaves it as it was installs no new version.
        digest = hashlib.sha256()
        with open(client, "rb") as f:
            for block in iter(lambda: f.read(1 << 20), b""):
                digest.update(block)
        bundle = digest.hexdigest()[:16]
        (game / "developer.json").write_text(json.dumps({"revision": revision, "bundle": bundle}))
        shutil.copy2(args.launcher, root / "horizon-launcher.exe")
        tag = f"developer-{bundle}"
        (root / "README.txt").write_text(README.format(tag=tag, revision=revision).replace("\n", "\r\n"))
        if args.mods:
            (root / "mods").mkdir()
            for mod in sorted(args.mods.glob("*.hmod")):
                shutil.copy2(mod, root / "mods" / mod.name)

        if args.dir:
            # Replace only what this script writes; Syncthing's own files (.stfolder) stay.
            args.dir.mkdir(parents=True, exist_ok=True)
            for name in ["horizon-launcher.exe", "README.txt", "game", "mods"]:
                old = args.dir / name
                if old.is_dir():
                    shutil.rmtree(old)
                elif old.exists():
                    old.unlink()
                if (root / name).exists():
                    shutil.move(str(root / name), str(old))
            print(f"{args.dir}: version {tag}, commit {revision[:12]}")
            return 0
        args.out.parent.mkdir(parents=True, exist_ok=True)
        with zipfile.ZipFile(args.out, "w", zipfile.ZIP_DEFLATED, compresslevel=6) as z:
            for path in sorted(root.rglob("*")):
                if path.is_file():
                    z.write(path, path.relative_to(root.parent).as_posix())
    print(f"{args.out} ({args.out.stat().st_size / 1e6:.0f} MB): version {tag}, commit {revision[:12]}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
