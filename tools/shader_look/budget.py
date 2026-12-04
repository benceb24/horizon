#!/usr/bin/env python3
"""Estimate what a pack adds on the M5 from two perf.py reports at the same size (WP5).

Usage:
    python3 tools/shader_look/budget.py VANILLA.json PACK.json [--world-geometry MS] [--tonemap-native MS]

The added GPU time is split into geometry (the shadow map's passes, scaled by `kg`) and pixels (everything
else, scaled by `kp`). A `[vertex]` stage adds to the `World` pass but is geometry: pass its measured share
with `--world-geometry` (the `World` difference between the pack with and without waving). Measured at an
upscaler's render size, the tone curve still runs once per window pixel: `--tonemap-native` swaps the
measured tonemap time for the native one.
"""

import argparse
import json
from pathlib import Path

HERE = Path(__file__).resolve().parent


def is_geometry(name):
    low = name.lower()
    return "shadow" in low or low == "flatten"


def estimate(vanilla, pack, kg, kp, world_geometry=0.0, tonemap_native=None):
    v, p = vanilla["mean"], pack["mean"]
    added = p["gpu_ms"] - v["gpu_ms"]
    geometry = sum(ms for name, ms in p["gpu_passes"].items() if is_geometry(name)) + world_geometry
    pixel = added - geometry
    tonemap = p["shader_passes"].get("tonemap.wgsl", 0.0)
    if tonemap_native is not None:
        pixel += tonemap_native - tonemap
    return {
        "added_ms": round(added, 4),
        "geometry_ms": round(geometry, 4),
        "pixel_ms": round(pixel, 4),
        "m5_ms": round(geometry * kg + pixel * kp, 3),
        "m5_geometry_ms": round(geometry * kg, 3),
        "m5_pixel_ms": round(pixel * kp, 3),
    }


def main(argv=None):
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("vanilla", help="perf.py report without a pack")
    p.add_argument("pack", help="perf.py report with the pack, same size")
    p.add_argument("--world-geometry", type=float, default=0.0,
                   help="ms of the World pass that is geometry (a [vertex] stage)")
    p.add_argument("--tonemap-native", type=float, help="tonemap.wgsl ms at the window's native size")
    p.add_argument("--kg", type=float, help="geometry ratio (default from spots.json)")
    p.add_argument("--kp", type=float, help="pixel ratio (default from spots.json)")
    args = p.parse_args(argv)
    ratios = json.loads((HERE / "spots.json").read_text()).get("ratios", {"kg": 2.5, "kp": 2.0})
    kg = args.kg if args.kg is not None else ratios["kg"]
    kp = args.kp if args.kp is not None else ratios["kp"]
    vanilla = json.loads(Path(args.vanilla).read_text())
    pack = json.loads(Path(args.pack).read_text())
    result = estimate(vanilla, pack, kg, kp, args.world_geometry, args.tonemap_native)
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
