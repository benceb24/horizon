#!/usr/bin/env python3
"""Lays out the Apple Silicon (arm64) macOS launcher and game, cross-built on Linux, in one folder.

    horizon/
      Horizon Launcher.app   the launcher; installs game/ at its first start and selects it
                             (launcher/src/bundled.rs looks beside the app and in its Resources)
      game/                  the release folder, as tools/windows_bundle.py makes it: the four programs,
                             the wasm runtime, PLAY.txt, the exporters' sources, developer.json
      mods/                  the .hmod files, copied into the selected instance at startup
      README.txt

Every program and the app are signed ad hoc with rcodesign (Apple Silicon runs nothing unsigned).
Build first (tools/macos_bundle.sh does both), then:

    python3 tools/macos_bundle.py --wasm-std PATH/horizon-wasm-std.wasm --dir ~/horizon-sync-mac --mods dist/mods

--dir replaces what an earlier run put there and leaves other files (Syncthing's .stfolder) alone.
"""
import argparse
import hashlib
import io
import json
import math
import re
import shutil
import struct
import subprocess
import sys
import tarfile
import tempfile
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(REPO / "tools"))
from windows_bundle import ARCHIVED  # noqa: E402  (what a release folder takes from the checkout)

TARGET = "aarch64-apple-darwin"
APP = "Horizon Launcher.app"
PROGRAMS = ["horizon-ctl", "horizon-prepare", "horizon-server"]
# The programs whose link asks for the guests' main-thread stack (packaging/executable_link.rs).
BIG_STACK = ["horizon-client", "horizon-server"]
LC_MAIN = 0x80000028
LC_CODE_SIGNATURE = 0x1D

README = """Horizon for macOS on Apple Silicon (a local build)

1. Keep this folder together: "Horizon Launcher.app" finds game/ and mods/ beside it.
   (Moving the app alone, to Applications say, loses them: move the whole folder, or put
   game/ and mods/ into the app's Contents/Resources.)
2. The programs are signed ad hoc, not by an Apple developer. Files that arrived by Syncthing
   carry no quarantine mark, so the app normally just opens. If macOS says it "can't be opened"
   or "is damaged", or the launcher doesn't find the game beside it (a quarantined app runs
   from a random read-only copy), clear the mark once, in Terminal (type the command, then
   drag this folder onto the window for its path):
       xattr -dr com.apple.quarantine ~/{folder}
   or right-click the app, Open, then Open again (System Settings > Privacy & Security >
   Open Anyway on newer macOS).
3. Open "Horizon Launcher.app". At its first start it installs game/ as the version
   {tag} and selects it; nothing is downloaded from GitHub, and the launcher doesn't
   update itself (a new bundle is its update).
4. Press Play. The first time it prepares Horizon from your own Minecraft 26.3: it finds
   Prism Launcher's files by itself (~/Library/Application Support/PrismLauncher;
   Settings > Game > Minecraft folder picks another). Preparing compiles small Java
   exporters, so it needs a JDK 25 (javac): `brew install openjdk@25`, or any JDK 25 that
   /usr/libexec/java_home finds.

Mods: the .hmod files in mods/ are copied into the selected instance's horizon-mods/ folder
when the launcher starts; turn them on in the game's Options > Mods.

No Microsoft account is needed: the game plays offline under the name it keeps
(set HORIZON_PLAYER_NAME for another). Online-mode servers need a signed-in account.

Without the launcher: in game/, run
    ./horizon-prepare --prepare --prism-dir ~/Library/Application\\ Support/PrismLauncher
    ./horizon-prepare sounds --assets-dir ~/Library/Application\\ Support/PrismLauncher/assets
    ./horizon-client --resources .local/horizon-client/26.3

Built from commit {revision}.
"""


def git(*args: str) -> bytes:
    return subprocess.run(["git", *args], cwd=REPO, check=True, capture_output=True).stdout


def launcher_version() -> str:
    text = (REPO / "launcher/Cargo.toml").read_text()
    match = re.search(r'^version = "([^"]+)"', text, re.M)
    if not match:
        raise SystemExit("launcher/Cargo.toml has no version")
    return match.group(1)


def rcodesign(*args: str) -> None:
    subprocess.run([shutil.which("rcodesign") or "rcodesign", *args], check=True, capture_output=True)


def sign(path: Path, identifier: str | None = None) -> None:
    """Signs ad hoc (no certificate given). `rcodesign verify` rejects every ad hoc signature
    ("no cryptographic signature present"), so `check_signature` checks the hashes instead."""
    args = ["sign"]
    if identifier:
        args += ["--binary-identifier", identifier]
    rcodesign(*args, str(path))


def load_commands(data: bytes):
    """A 64-bit Mach-O's load commands: (cmd, offset of the command)."""
    ncmds = struct.unpack_from("<I", data, 16)[0]
    offset = 32
    for _ in range(ncmds):
        cmd, size = struct.unpack_from("<II", data, offset)
        yield cmd, offset
        offset += size


def check_signature(program: Path, special: dict[int, Path] | None = None) -> None:
    """Checks that `program`'s code directory hashes its pages as they are, and the files in its
    special slots (1: Info.plist, 3: the app's CodeResources); raises when one doesn't match."""
    data = program.read_bytes()
    command = next((o for cmd, o in load_commands(data) if cmd == LC_CODE_SIGNATURE), None)
    if command is None:
        raise SystemExit(f"{program}: not signed")
    dataoff, datasize = struct.unpack_from("<II", data, command + 8)
    blob = data[dataoff : dataoff + datasize]
    magic, _, count = struct.unpack_from(">III", blob, 0)
    assert magic == 0xFADE0CC0, f"{program}: no embedded signature"
    directory = None
    for i in range(count):
        slot, offset = struct.unpack_from(">II", blob, 12 + 8 * i)
        if slot == 0:
            directory = blob[offset:]
    if directory is None or struct.unpack_from(">I", directory, 0)[0] != 0xFADE0C02:
        raise SystemExit(f"{program}: no code directory")
    flags, hash_offset, _, special_slots, code_slots, code_limit = struct.unpack_from(">IIIIII", directory, 12)
    hash_size, hash_type, _, page_log = struct.unpack_from(">BBBB", directory, 36)
    digest = {1: "sha1", 2: "sha256"}[hash_type]
    page = 1 << page_log
    if code_limit != dataoff or code_slots != -(-code_limit // page):
        raise SystemExit(f"{program}: the signature covers {code_limit} bytes, not {dataoff}")
    for i in range(code_slots):
        chunk = data[i * page : min((i + 1) * page, code_limit)]
        want = directory[hash_offset + i * hash_size : hash_offset + (i + 1) * hash_size]
        if hashlib.new(digest, chunk).digest()[:hash_size] != want:
            raise SystemExit(f"{program}: page {i} doesn't match its signature")
    for slot, path in (special or {}).items():
        if slot > special_slots:
            raise SystemExit(f"{program}: the signature has no slot {slot} for {path.name}")
        want = directory[hash_offset - slot * hash_size : hash_offset - (slot - 1) * hash_size]
        if hashlib.new(digest, path.read_bytes()).digest()[:hash_size] != want:
            raise SystemExit(f"{program}: {path.name} doesn't match its signature")
    if not flags & 0x2:  # CS_ADHOC
        raise SystemExit(f"{program}: not an ad hoc signature")


def main_thread_stack() -> int:
    """The main thread's stack packaging/executable_link.rs asks of the macOS linker:
    GUEST_STACK_BYTES + 2 * HOST_HEADROOM."""
    text = (REPO / "crates/horizon-guest-stack/src/guest_stack_constants.rs").read_text()

    def constant(name: str) -> int:
        expression = re.search(rf"const {name}: usize = ([0-9 *_]+);", text)
        if not expression:
            raise SystemExit(f"guest_stack_constants.rs has no {name}")
        return math.prod(int(factor.replace("_", "")) for factor in expression.group(1).split("*"))

    return constant("GUEST_STACK_BYTES") + 2 * constant("HOST_HEADROOM")


def set_stack_size(program: Path, size: int) -> None:
    """Writes the main thread's stack size into LC_MAIN, what ld64's `-stack_size` does: LLVM's
    ld64.lld only warns that it doesn't implement the flag. The signature is redone after."""
    data = bytearray(program.read_bytes())
    command = next((o for cmd, o in load_commands(data) if cmd == LC_MAIN), None)
    if command is None:
        raise SystemExit(f"{program}: no LC_MAIN")
    struct.pack_into("<Q", data, command + 16, size)
    program.write_bytes(bytes(data))


def is_arm64_macho(path: Path) -> bool:
    with open(path, "rb") as f:
        head = f.read(8)
    # MH_MAGIC_64, little endian, then CPU_TYPE_ARM64 (0x0100000c).
    return head == bytes.fromhex("cffaedfe0c000001")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--game", type=Path, default=REPO / "target" / TARGET / "release")
    parser.add_argument(
        "--launcher", type=Path, default=REPO / "launcher/target" / TARGET / "release/horizon-launcher"
    )
    parser.add_argument("--wasm-std", type=Path, required=True)
    parser.add_argument("--dir", type=Path, required=True, help="the folder to write the tree into")
    parser.add_argument("--mods", type=Path, help="a folder of .hmod files, copied as mods/")
    args = parser.parse_args()

    client = args.game / "horizon-official"
    programs = [client, args.launcher, *(args.game / p for p in PROGRAMS)]
    missing = [str(p) for p in [*programs, args.wasm_std] if not p.is_file()]
    if missing:
        print("missing: " + ", ".join(missing), file=sys.stderr)
        return 1
    wrong = [str(p) for p in programs if not is_arm64_macho(p)]
    if wrong:
        print("not arm64 Mach-O programs: " + ", ".join(wrong), file=sys.stderr)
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
        shutil.copy2(client, game / "horizon-client")
        for program in PROGRAMS:
            shutil.copy2(args.game / program, game / program)
        # The release's identifiers (game-build.yml): dev.horizon.client, dev.horizon.ctl, ...
        for program in ["horizon-client", *PROGRAMS]:
            (game / program).chmod(0o755)
            if program in BIG_STACK:
                set_stack_size(game / program, main_thread_stack())
            sign(game / program, "dev.horizon." + program.removeprefix("horizon-"))
            check_signature(game / program)
        shutil.copy2(args.wasm_std, game / "horizon-wasm-std.wasm")
        # The game program alone, as signed: a commit that leaves it as it was installs no new version.
        digest = hashlib.sha256()
        with open(game / "horizon-client", "rb") as f:
            for block in iter(lambda: f.read(1 << 20), b""):
                digest.update(block)
        bundle = digest.hexdigest()[:16]
        (game / "developer.json").write_text(json.dumps({"revision": revision, "bundle": bundle}))

        # The app, as packaging/macos/package.sh makes it.
        contents = root / APP / "Contents"
        (contents / "MacOS").mkdir(parents=True)
        (contents / "Resources").mkdir()
        shutil.copy2(args.launcher, contents / "MacOS/horizon-launcher")
        (contents / "MacOS/horizon-launcher").chmod(0o755)
        shutil.copy2(REPO / "packaging/icons/horizon.icns", contents / "Resources/horizon.icns")
        plist = (REPO / "packaging/macos/Info.plist").read_text().replace("@VERSION@", launcher_version())
        (contents / "Info.plist").write_text(plist)
        (contents / "PkgInfo").write_text("APPL????")
        sign(root / APP)
        check_signature(
            contents / "MacOS/horizon-launcher",
            {1: contents / "Info.plist", 3: contents / "_CodeSignature/CodeResources"},
        )

        tag = f"developer-{bundle}"
        folder = args.dir.expanduser()
        (root / "README.txt").write_text(README.format(tag=tag, revision=revision, folder=folder.name))
        if args.mods:
            (root / "mods").mkdir()
            for mod in sorted(args.mods.glob("*.hmod")):
                shutil.copy2(mod, root / "mods" / mod.name)

        # Replace only what this script writes; Syncthing's own files (.stfolder) stay.
        folder.mkdir(parents=True, exist_ok=True)
        for name in [APP, "README.txt", "game", "mods"]:
            old = folder / name
            if old.is_dir():
                shutil.rmtree(old)
            elif old.exists():
                old.unlink()
            if (root / name).exists():
                shutil.move(str(root / name), str(old))
    print(f"{folder}: version {tag}, commit {revision[:12]}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
