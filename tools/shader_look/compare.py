#!/usr/bin/env python3
"""Generate per-place HTML side-by-side comparison pages with CIEDE2000 tables (WP0).

Usage:
    python3 tools/shader_look/compare.py --vanilla DIR --reference DIR [--horizon DIR] --out DIR
"""

import argparse
import html
import json
import math
import os
from pathlib import Path

from sample import DEFAULT_SPOTS, sample_dir


def linear_rgb_to_lab(rgb):
    """Linear sRGB [0..1] to CIE L*a*b* (D65)."""
    r, g, b = rgb
    x = (0.4124564 * r + 0.3575761 * g + 0.1804375 * b) / 0.95047
    y = (0.2126729 * r + 0.7151522 * g + 0.0721750 * b) / 1.00000
    z = (0.0193339 * r + 0.1191920 * g + 0.9503041 * b) / 1.08883

    def f(t):
        return t ** (1.0 / 3.0) if t > 0.008856 else 7.787 * t + 16.0 / 116.0

    fx, fy, fz = f(max(0.0, x)), f(max(0.0, y)), f(max(0.0, z))
    return 116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)


def delta_e_2000(rgb1, rgb2):
    """CIEDE2000 colour difference between two linear RGB triples."""
    L1, a1, b1 = linear_rgb_to_lab(rgb1)
    L2, a2, b2 = linear_rgb_to_lab(rgb2)
    C1, C2 = math.hypot(a1, b1), math.hypot(a2, b2)
    Cbar = 0.5 * (C1 + C2)
    G = 0.5 * (1.0 - math.sqrt((Cbar ** 7) / (Cbar ** 7 + 25.0 ** 7))) if Cbar > 0 else 0.0
    a1p, a2p = (1.0 + G) * a1, (1.0 + G) * a2
    C1p, C2p = math.hypot(a1p, b1), math.hypot(a2p, b2)
    h1p = math.degrees(math.atan2(b1, a1p)) % 360.0 if C1p > 1e-12 else 0.0
    h2p = math.degrees(math.atan2(b2, a2p)) % 360.0 if C2p > 1e-12 else 0.0

    dLp, dCp = L2 - L1, C2p - C1p
    if C1p * C2p == 0.0:
        dhp = 0.0
    else:
        dh = h2p - h1p
        dhp = dh - 360.0 if dh > 180.0 else dh + 360.0 if dh < -180.0 else dh
    dHp = 2.0 * math.sqrt(C1p * C2p) * math.sin(math.radians(dhp / 2.0))

    Lbp, Cbp = 0.5 * (L1 + L2), 0.5 * (C1p + C2p)
    if C1p * C2p == 0.0:
        hbp = h1p + h2p
    elif abs(h1p - h2p) <= 180.0:
        hbp = 0.5 * (h1p + h2p)
    else:
        hbp = 0.5 * (h1p + h2p + (360.0 if h1p + h2p < 360.0 else -360.0))

    T = (1.0 - 0.17 * math.cos(math.radians(hbp - 30.0))
         + 0.24 * math.cos(math.radians(2.0 * hbp))
         + 0.32 * math.cos(math.radians(3.0 * hbp + 6.0))
         - 0.20 * math.cos(math.radians(4.0 * hbp - 63.0)))
    SL = 1.0 + (0.015 * (Lbp - 50.0) ** 2) / math.sqrt(20.0 + (Lbp - 50.0) ** 2)
    SC = 1.0 + 0.045 * Cbp
    SH = 1.0 + 0.015 * Cbp * T
    dtheta = 30.0 * math.exp(-(((hbp - 275.0) / 25.0) ** 2))
    RC = 2.0 * math.sqrt((Cbp ** 7) / (Cbp ** 7 + 25.0 ** 7)) if Cbp > 0 else 0.0
    RT = -math.sin(math.radians(2.0 * dtheta)) * RC
    return math.sqrt((dLp / SL) ** 2 + (dCp / SC) ** 2 + (dHp / SH) ** 2 + RT * (dCp / SC) * (dHp / SH))


def load_colours(dir_path, spots_file):
    if not dir_path:
        return None
    d = Path(dir_path)
    cj = d / "colours.json"
    if cj.is_file():
        return json.loads(cj.read_text())
    data, _ = sample_dir(d, spots_file, cj)
    return data


def rel_img(out_dir, img_dir, filename):
    if not img_dir:
        return None
    p = Path(img_dir) / filename
    if not p.is_file():
        return None
    return os.path.relpath(p.resolve(), Path(out_dir).resolve()).replace(os.sep, "/")


def swatch(entry):
    if not entry:
        return "<td>—</td>"
    hx = html.escape(entry["srgb_hex"])
    lum = entry["luminance"]
    return f'<td><span class="sw" style="background:{hx}"></span>{hx} <small>Y={lum:.3f}</small></td>'


def ratio_row(label, entries):
    cells = [f"<td><b>{label}</b></td>"]
    ref_ratio = None
    for idx, e in enumerate(entries):
        sun = (e or {}).get("sunlit_ground", {}).get("luminance", 0.0)
        shd = (e or {}).get("shadowed_ground", {}).get("luminance", 0.0)
        if shd > 1e-6 and sun > 0:
            r = sun / shd
            if idx == 1:
                ref_ratio = r
            cells.append(f"<td>{r:.2f}x</td>")
        else:
            cells.append("<td>—</td>")
    if ref_ratio and entries[2]:
        sun = entries[2].get("sunlit_ground", {}).get("luminance", 0.0)
        shd = entries[2].get("shadowed_ground", {}).get("luminance", 0.0)
        if shd > 1e-6:
            pct = 100.0 * abs((sun / shd) - ref_ratio) / ref_ratio
            cls = "ok" if pct <= 25.0 else "warn"
            cells.append(f'<td class="{cls}">{pct:.1f}%</td>')
        else:
            cells.append("<td>—</td>")
    else:
        cells.append("<td>—</td>")
    return "<tr>" + "".join(cells) + "</tr>"


STYLE = """body{font-family:system-ui,sans-serif;background:#111;color:#eee;margin:20px}
a{color:#7cb7ff}.grid{display:grid;grid-template-columns:repeat(3,1fr);gap:10px;margin:10px 0}
figure{margin:0}figcaption{font-size:12px;color:#aaa;margin-bottom:4px}
img{width:100%;height:auto;border:1px solid #333;display:block}
.empty{aspect-ratio:16/9;border:1px dashed #444;display:flex;align-items:center;justify-content:center;color:#666}
table{border-collapse:collapse;font-size:13px;margin:8px 0 28px;width:100%}
th,td{border:1px solid #2b2b2b;padding:5px 8px;text-align:left}th{background:#1c1c1c}
.sw{display:inline-block;width:14px;height:14px;border:1px solid #555;vertical-align:middle;margin-right:6px}
.ok{color:#7ee787}.warn{color:#f2cc60}"""


def build_pages(vanilla_dir, ref_dir, out_dir, horizon_dir=None, spots_file=DEFAULT_SPOTS):
    cfg = json.loads(Path(spots_file).read_text())
    out = Path(out_dir).resolve()
    out.mkdir(parents=True, exist_ok=True)
    van_c = load_colours(vanilla_dir, spots_file)
    ref_c = load_colours(ref_dir, spots_file)
    hor_c = load_colours(horizon_dir, spots_file)

    links = []
    for spot in cfg["spots"]:
        sid, sname = spot["id"], spot["name"]
        links.append(f'<li><a href="{sid}.html">{html.escape(sname)} ({sid})</a></li>')
        sections = []
        for tname, ticks in cfg["times"].items():
            fname = f"{sid}_{tname}.png"
            figs = []
            for label, d in (("Vanilla", vanilla_dir), ("Reference", ref_dir), ("Horizon Shaders", horizon_dir)):
                src = rel_img(out, d, fname)
                media = f'<img src="{src}">' if src else '<div class="empty">not captured</div>'
                figs.append(f"<figure><figcaption>{label}</figcaption>{media}</figure>")
            vs = (van_c or {}).get("spots", {}).get(sid, {}).get(tname, {})
            rs = (ref_c or {}).get("spots", {}).get(sid, {}).get(tname, {})
            hs = (hor_c or {}).get("spots", {}).get(sid, {}).get(tname, {})
            rows = []
            for rname in spot["rects"]:
                ve, re_, he = vs.get(rname), rs.get(rname), hs.get(rname)
                if re_ and he:
                    de = delta_e_2000(re_["linear_rgb"], he["linear_rgb"])
                    de_cell = f'<td class="{"ok" if de <= 10.0 else "warn"}">{de:.1f}</td>'
                elif re_ and ve:
                    de = delta_e_2000(re_["linear_rgb"], ve["linear_rgb"])
                    de_cell = f"<td>{de:.1f} (van)</td>"
                else:
                    de_cell = "<td>—</td>"
                rows.append(f"<tr><td>{html.escape(rname)}</td>{swatch(ve)}{swatch(re_)}{swatch(he)}{de_cell}</tr>")
            if "sunlit_ground" in spot["rects"] and "shadowed_ground" in spot["rects"]:
                rows.append(ratio_row("sunlit / shadowed", (vs, rs, hs)))
            sections.append(
                f"<h2>{html.escape(tname)} (tick {ticks})</h2>"
                f'<div class="grid">{"".join(figs)}</div>'
                f"<table><thead><tr><th>Region</th><th>Vanilla</th><th>Reference</th>"
                f"<th>Horizon Shaders</th><th>&Delta;E2000 vs Ref</th></tr></thead>"
                f'<tbody>{"".join(rows)}</tbody></table>'
            )
        page = (
            f'<!doctype html><meta charset="utf-8"><title>{html.escape(sname)}</title>'
            f"<style>{STYLE}</style><p><a href='index.html'>&larr; All places</a></p>"
            f"<h1>{html.escape(sname)}</h1>{''.join(sections)}"
        )
        (out / f"{sid}.html").write_text(page)

    index = (
        f'<!doctype html><meta charset="utf-8"><title>Shader Look Comparison</title>'
        f"<style>{STYLE}</style><h1>Shader Look Comparison</h1><ul>{''.join(links)}</ul>"
    )
    (out / "index.html").write_text(index)
    return out


def main(argv=None):
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--vanilla", required=True, help="Vanilla captures directory")
    p.add_argument("--reference", required=True, help="Reference pack captures directory")
    p.add_argument("--horizon", help="Optional Horizon Shaders captures directory")
    p.add_argument("--out", required=True, help="Output directory for HTML pages")
    p.add_argument("--spots-file", default=str(DEFAULT_SPOTS), help="Path to spots.json")
    a = p.parse_args(argv)
    out = build_pages(a.vanilla, a.reference, a.out, a.horizon, a.spots_file)
    print(f"wrote {out / 'index.html'}")


if __name__ == "__main__":
    main()
