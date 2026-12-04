#!/usr/bin/env python3
"""Capture repeatable offscreen screenshots for shader look comparison (WP0).

Usage:
    python3 tools/shader_look/capture.py --pack PATH|none --out DIR [--options FILE]
"""

import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
EXE = ".exe" if os.name == "nt" else ""
DEFAULT_SPOTS = HERE / "spots.json"


def find_bins(bin_dir=None):
    """Locate horizon-ctl and horizon-client binaries."""
    candidates = []
    if bin_dir:
        candidates.append(Path(bin_dir))
    for rel in ("target/fast", "target/release", "target/debug"):
        candidates.append(ROOT / rel)
    for d in candidates:
        ctl, client = d / f"horizon-ctl{EXE}", d / f"horizon-client{EXE}"
        if ctl.is_file() and client.is_file():
            return ctl, client
    ctl_which = shutil.which("horizon-ctl")
    client_which = shutil.which("horizon-client")
    if ctl_which and client_which:
        return Path(ctl_which), Path(client_which)
    raise FileNotFoundError(
        "horizon-ctl / horizon-client not found; build with "
        "`cargo build --profile fast -p horizon-game -p horizon-client-lib --bin horizon-client --bin horizon-ctl` "
        "or pass --bin-dir"
    )


def find_resources(resources=None):
    """Locate prepared 26.3 resources folder."""
    candidates = [
        resources,
        os.environ.get("HORIZON_RESOURCES"),
        ROOT / ".local/horizon-client/26.3",
        Path("/home/benceb/workspaces/horizon/.local/horizon-client/26.3"),
        Path("/srv/homeserver/minecraft/horizon/resources"),
    ]
    for c in candidates:
        if c and Path(c).is_dir():
            return Path(c)
    raise FileNotFoundError("vanilla 26.3 resources not found; pass --resources DIR")


def stage_pack(game_dir, pack, options_file=None):
    """Copy a shader pack (and optional .txt options) into game_dir/shaderpacks; return pickedShaderPack value."""
    if not pack or pack.lower() == "none":
        return ""
    p = Path(pack)
    if not p.exists():
        if pack.startswith("horizon:"):
            return pack
        raise FileNotFoundError(f"shader pack not found: {pack}")
    sp_dir = Path(game_dir) / "shaderpacks"
    sp_dir.mkdir(parents=True, exist_ok=True)
    dst = sp_dir / p.name
    if p.is_dir():
        shutil.copytree(p, dst)
    else:
        shutil.copy2(p, dst)
    opt_src = Path(options_file) if options_file else Path(f"{p}.txt")
    if opt_src.is_file():
        shutil.copy2(opt_src, sp_dir / f"{p.name}.txt")
    return p.name


class GameSession:
    """Isolated offscreen Horizon game driven via horizon-ctl."""

    def __init__(self, ctl_path, client_path, resources, seed, width, height,
                 render_distance=12, pack=None, options_file=None,
                 lod_distance=0, still=True, extra_graphics=""):
        self.ctl_path = Path(ctl_path)
        self.client_path = Path(client_path)
        self.resources = Path(resources)
        self.seed = str(seed)
        self.width = int(width)
        self.height = int(height)
        self.render_distance = int(render_distance)
        self.tmp = Path(tempfile.mkdtemp(prefix="hz_look_"))
        self.game_dir = self.tmp / "game"
        self.game_dir.mkdir()
        self.sock_dir = Path(tempfile.mkdtemp(prefix="hzlk"))
        self.socket = self.sock_dir / "ctl.sock"
        self.xvfb = None

        self.env = dict(
            os.environ,
            HORIZON_HOME=str(self.tmp / "home"),
            HORIZON_LAUNCHER_HOME=str(self.tmp / "launcher"),
            XDG_DATA_HOME=str(self.tmp / "xdg_data"),
            XDG_CONFIG_HOME=str(self.tmp / "xdg_config"),
            HORIZON_LAUNCHER_NO_SELF_UPDATE="1",
            HORIZON_NO_AUDIO="1",
        )
        if still:
            self.env["HORIZON_STILL"] = "1"
        else:
            self.env.pop("HORIZON_STILL", None)
        self.env.pop("HORIZON_SHADER_PACK", None)

        picked = stage_pack(self.game_dir, pack, options_file)
        self.picked_pack = picked
        graphics = (
            f"lodDistance:{lod_distance}\n"
            f"taa:false\n"
            f"fxaa:false\n"
            f"upscaling:native\n"
            f"frameGeneration:off\n"
            f"shadowCache:false\n"
            f"hdr:false\n"
            f"pickedShaderPack:{picked}\n"
            f"{extra_graphics}"
        )
        (self.game_dir / "horizon-graphics.txt").write_text(graphics)
        opts = (
            "chunkSectionFadeInTime:0.0\n"
            "enableVsync:false\n"
            "maxFps:260\n"
            "fov:0.0\n"
            "chatVisibility:2\n"
            "renderClouds:\"true\"\n"
            "pauseOnLostFocus:false\n"
        )
        (self.game_dir / "options.txt").write_text(opts)

    def ctl(self, *words, timeout=300, check=True):
        res = subprocess.run(
            [str(self.ctl_path), "--socket", str(self.socket), "--timeout", str(timeout), *map(str, words)],
            cwd=self.game_dir, env=self.env, capture_output=True, text=True,
            encoding="utf-8", errors="replace",
        )
        if check and res.returncode != 0:
            raise RuntimeError(f"horizon-ctl {' '.join(map(str, words))}: {res.stdout}{res.stderr}"[:2000])
        text = res.stdout.strip()
        try:
            return json.loads(text) if text.startswith(("{", "[")) else text
        except json.JSONDecodeError:
            return text

    def launch(self):
        if (sys.platform.startswith("linux")
                and not any(self.env.get(k) for k in ("DISPLAY", "WAYLAND_DISPLAY", "WAYLAND_SOCKET"))
                and shutil.which("Xvfb")):
            r_fd, w_fd = os.pipe()
            self.xvfb = subprocess.Popen(
                ["Xvfb", "-displayfd", str(w_fd), "-screen", "0", "1280x720x24", "-nolisten", "tcp", "-noreset"],
                pass_fds=(w_fd,), stdout=subprocess.DEVNULL, stderr=subprocess.PIPE,
            )
            os.close(w_fd)
            buf = b""
            while b"\n" not in buf:
                chunk = os.read(r_fd, 64)
                if not chunk:
                    break
                buf += chunk
            os.close(r_fd)
            disp = buf.decode().strip()
            if not disp.isdigit():
                err = self.xvfb.stderr.read().decode(errors="replace") if self.xvfb.stderr else ""
                raise RuntimeError(f"Xvfb failed to start: {err}")
            self.env["DISPLAY"] = f":{disp}"
        self.ctl(
            "launch", "--game", self.client_path, "--resources", self.resources,
            "--world", "look", "--seed", self.seed, "--creative", "--offscreen", "--wait",
            "--game-dir", self.game_dir, "--name", "ShaderLook",
            "--width", self.width, "--height", self.height,
            "--render-distance", self.render_distance,
            timeout=600,
        )
        self.ctl("close", check=False)
        for cmd in (
            "gamerule send_command_feedback false",
            "gamerule advance_time false",
            "gamerule advance_weather false",
            "gamerule spawn_mobs false",
            "weather clear 1000000",
            "gamemode spectator @s",
        ):
            self.ctl("command", cmd)
        self.ctl("key", "f1", "tap")
        self.ctl("wait", 10)

    def move_and_settle(self, pos, yaw, pitch, lod_distance=0, max_wait=240):
        x, y, z = pos
        self.ctl("command", f"tp @s {x} {y} {z} {yaw} {pitch}")
        self.ctl("look", yaw, pitch)
        self.ctl("wait-ready", max_wait, timeout=max_wait + 30)
        deadline = time.monotonic() + max_wait
        while time.monotonic() < deadline:
            st = self.ctl("status")
            terrain_busy = st.get("terrain_loading", False) or st.get("pending_chunks", 0) > 0 or st.get("dirty_light", 0) > 0
            lod_busy = False
            if lod_distance > 0:
                lod = st.get("lod") or {}
                target = lod.get("target_tiles", 0)
                sampled = lod.get("sampled_target_tiles", 0)
                wanted = lod.get("detail_target_columns", 0)
                refined = lod.get("refined_target_columns", 0)
                lod_busy = target == 0 or sampled < target or refined < wanted
            if not terrain_busy and not lod_busy:
                break
            time.sleep(0.5)
        self.ctl("command", "kill @e[type=!player]")
        self.ctl("wait", 40)

    def close(self):
        try:
            self.ctl("quit", timeout=60, check=False)
        except (OSError, subprocess.SubprocessError):
            pass
        if self.xvfb is not None:
            self.xvfb.terminate()
            try:
                self.xvfb.wait(timeout=5)
            except subprocess.TimeoutExpired:
                self.xvfb.kill()
        shutil.rmtree(self.tmp, ignore_errors=True)
        shutil.rmtree(self.sock_dir, ignore_errors=True)

    def __enter__(self):
        try:
            self.launch()
        except BaseException:
            self.close()
            raise
        return self

    def __exit__(self, *_):
        self.close()


def parse_size(text):
    w, h = text.lower().split("x", 1)
    return int(w), int(h)


def capture(pack, out_dir, spots_file=DEFAULT_SPOTS, options_file=None,
            spot_ids=None, time_ids=None, size=None, frames=16, step_ms=16.666667,
            bin_dir=None, resources=None):
    cfg = json.loads(Path(spots_file).read_text())
    w, h = parse_size(size) if size else tuple(cfg["size"])
    rd = cfg.get("render_distance", 12)
    times = cfg["times"]
    if time_ids:
        times = {k: times[k] for k in time_ids}
    spots = [s for s in cfg["spots"] if not spot_ids or s["id"] in spot_ids]

    ctl, client = find_bins(bin_dir)
    res_dir = find_resources(resources)
    out = Path(out_dir).resolve()
    out.mkdir(parents=True, exist_ok=True)

    # Group by lod_distance so non-LOD spots use screenshot-sequence and LOD spots load far terrain.
    groups = {}
    for s in spots:
        groups.setdefault(int(s.get("lod_distance", 0)), []).append(s)

    captured = []
    for lod_dist, group in groups.items():
        with GameSession(ctl, client, res_dir, cfg["seed"], w, h, rd,
                         pack=pack, options_file=options_file,
                         lod_distance=lod_dist, still=True) as game:
            is_pack = bool(game.picked_pack)
            seq_frames = frames if is_pack else 2
            for spot in group:
                game.move_and_settle(spot["pos"], spot["yaw"], spot["pitch"], lod_distance=lod_dist)
                for tname, ticks in times.items():
                    game.ctl("time", ticks)
                    game.ctl("wait", 20 if lod_dist == 0 else 60)
                    png = out / f"{spot['id']}_{tname}.png"
                    if lod_dist == 0:
                        game.ctl("screenshot-sequence", seq_frames, step_ms, png, timeout=300)
                    else:
                        game.ctl("screenshot", png, timeout=180)
                    captured.append(png.name)
                    print(f"captured {png.name}", flush=True)

    meta = {
        "pack": pack or "none",
        "size": [w, h],
        "render_distance": rd,
        "seed": cfg["seed"],
        "files": captured,
    }
    (out / "meta.json").write_text(json.dumps(meta, indent=2) + "\n")
    return out


def main(argv=None):
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--pack", default="none", help="Shader pack path (.zip, folder, .hshader, horizon:<id>) or 'none'")
    p.add_argument("--out", required=True, help="Output directory for screenshots")
    p.add_argument("--options", help="Optional shader pack .txt options file")
    p.add_argument("--spots-file", default=str(DEFAULT_SPOTS), help="Path to spots.json")
    p.add_argument("--spots", help="Comma-separated spot IDs to capture")
    p.add_argument("--times", help="Comma-separated time IDs to capture")
    p.add_argument("--size", help="Override capture size WxH (default from spots.json, 1707x960)")
    p.add_argument("--frames", type=int, default=16, help="Frames for screenshot-sequence with a shader pack")
    p.add_argument("--step-ms", type=float, default=16.666667, help="Frame step ms for screenshot-sequence")
    p.add_argument("--bin-dir", help="Directory holding horizon-ctl and horizon-client")
    p.add_argument("--resources", help="Path to prepared 26.3 resources")
    a = p.parse_args(argv)
    capture(
        pack=a.pack, out_dir=a.out, spots_file=a.spots_file, options_file=a.options,
        spot_ids=a.spots.split(",") if a.spots else None,
        time_ids=a.times.split(",") if a.times else None,
        size=a.size, frames=a.frames, step_ms=a.step_ms,
        bin_dir=a.bin_dir, resources=a.resources,
    )


if __name__ == "__main__":
    main()
