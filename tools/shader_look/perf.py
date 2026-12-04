#!/usr/bin/env python3
"""Measure per-pass GPU times at 2560x1440 native and estimate M5 ms via kg/kp (WP0).

Usage:
    python3 tools/shader_look/perf.py --pack PATH|none --out FILE [--options FILE]
"""

import argparse
import json
import platform
from pathlib import Path

from capture import DEFAULT_SPOTS, GameSession, find_bins, find_resources, parse_size


def avg_maps(maps):
    if not maps:
        return {}
    n = len(maps)
    keys = sorted({k for m in maps for k in m})
    return {k: round(sum(m.get(k, 0.0) for m in maps) / n, 4) for k in keys}


def classify_pass(name):
    """Geometry passes scale with kg; per-pixel passes scale with kp."""
    low = name.lower()
    if low.startswith("world") or "shadow" in low or "gbuffers" in low:
        return "geometry"
    return "pixel"


def measure(pack, out_file, spots_file=DEFAULT_SPOTS, options_file=None,
            spot_ids=None, seconds=10, size=None, kg=None, kp=None,
            bin_dir=None, resources=None):
    cfg = json.loads(Path(spots_file).read_text())
    w, h = parse_size(size) if size else tuple(cfg.get("perf_size", [2560, 1440]))
    rd = cfg.get("render_distance", 12)
    ratios = cfg.get("ratios", {"kg": 2.5, "kp": 2.0})
    kg = float(ratios["kg"] if kg is None else kg)
    kp = float(ratios["kp"] if kp is None else kp)

    wanted = spot_ids or cfg.get("perf_spots") or [s["id"] for s in cfg["spots"][:3]]
    spots = [s for s in cfg["spots"] if s["id"] in wanted]
    ctl, client = find_bins(bin_dir)
    res_dir = find_resources(resources)

    results = []
    renderer_info = {}
    with GameSession(ctl, client, res_dir, cfg["seed"], w, h, rd,
                     pack=pack, options_file=options_file,
                     lod_distance=0, still=False) as game:
        game.ctl("gpu-passes", "on")
        st0 = game.ctl("status")
        renderer_info = st0.get("renderer") or {}
        for spot in spots:
            game.move_and_settle(spot["pos"], spot["yaw"], spot["pitch"], lod_distance=0)
            game.ctl("time", cfg["times"].get("noon", 6000))
            game.ctl("wait", 40)
            bench = game.ctl("bench", seconds, timeout=max(120, int(seconds) + 90))
            gpu_passes = bench.get("gpu_passes") or {}
            shader_passes = bench.get("shader_passes") or {}
            fps = bench.get("avg_fps")
            frame_ms = bench.get("p50_ms")
            gpu_ms = (bench.get("gpu") or {}).get("avg_ms")
            cpu_ms = (bench.get("cpu") or {}).get("avg_ms")
            results.append({
                "spot": spot["id"],
                "frames": bench.get("frames"),
                "fps": round(fps, 2) if fps is not None else None,
                "frame_ms": round(frame_ms, 4) if frame_ms is not None else None,
                "gpu_ms": round(gpu_ms, 4) if gpu_ms is not None else None,
                "cpu_ms": round(cpu_ms, 4) if cpu_ms is not None else None,
                "gpu_passes": gpu_passes,
                "shader_passes": shader_passes,
                "shader_passes_total_ms": round(sum(shader_passes.values()), 4),
            })
            print(
                f"{spot['id']}: fps={results[-1]['fps']} gpu_ms={results[-1]['gpu_ms']} "
                f"world={gpu_passes.get('World')} shader_total={round(sum(shader_passes.values()), 3)}",
                flush=True,
            )

    mean_gpu = avg_maps([r["gpu_passes"] for r in results])
    mean_shader = avg_maps([r["shader_passes"] for r in results])
    world_ms = mean_gpu.get("World", 0.0)
    shader_total_ms = round(sum(mean_shader.values()), 4)

    scaled_gpu = {
        k: round(v * (kg if classify_pass(k) == "geometry" else kp), 4)
        for k, v in mean_gpu.items()
    }
    scaled_shader = {
        k: round(v * (kg if classify_pass(k) == "geometry" else kp), 4)
        for k, v in mean_shader.items()
    }

    report = {
        "pack": pack or "none",
        "size": [w, h],
        "render_distance": rd,
        "seconds": seconds,
        "platform": platform.platform(),
        "renderer": renderer_info,
        "ratios": {"kg": kg, "kp": kp},
        "mean": {
            "fps": round(sum(r["fps"] or 0.0 for r in results) / len(results), 2),
            "gpu_ms": round(sum(r["gpu_ms"] or 0.0 for r in results) / len(results), 4),
            "world_ms": world_ms,
            "shader_passes_total_ms": shader_total_ms,
            "gpu_passes": mean_gpu,
            "shader_passes": mean_shader,
        },
        "m5_estimated": {
            "world_ms": round(world_ms * kg, 4),
            "shader_passes_total_ms": round(shader_total_ms * kp, 4),
            "gpu_passes": scaled_gpu,
            "shader_passes": scaled_shader,
        },
        "spots": results,
    }
    dest = Path(out_file)
    dest.parent.mkdir(parents=True, exist_ok=True)
    dest.write_text(json.dumps(report, indent=2) + "\n")
    print(f"wrote {dest}")
    return report


def main(argv=None):
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--pack", default="none", help="Shader pack path or 'none'")
    p.add_argument("--out", required=True, help="Output JSON report path")
    p.add_argument("--options", help="Optional shader pack .txt options file")
    p.add_argument("--spots-file", default=str(DEFAULT_SPOTS), help="Path to spots.json")
    p.add_argument("--spots", help="Comma-separated spot IDs (default: perf_spots from spots.json)")
    p.add_argument("--seconds", type=float, default=10.0, help="Seconds per bench run (default: 10)")
    p.add_argument("--size", help="Override resolution WxH (default: 2560x1440)")
    p.add_argument("--kg", type=float, help="Override geometry ratio (M5/5700XT)")
    p.add_argument("--kp", type=float, help="Override pixel ratio (M5/5700XT)")
    p.add_argument("--bin-dir", help="Directory holding horizon-ctl and horizon-client")
    p.add_argument("--resources", help="Path to prepared 26.3 resources")
    a = p.parse_args(argv)
    measure(
        pack=a.pack, out_file=a.out, spots_file=a.spots_file,
        options_file=a.options, spot_ids=a.spots.split(",") if a.spots else None,
        seconds=a.seconds, size=a.size, kg=a.kg, kp=a.kp,
        bin_dir=a.bin_dir, resources=a.resources,
    )


if __name__ == "__main__":
    main()
