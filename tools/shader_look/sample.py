#!/usr/bin/env python3
"""Sample mean linear RGB and luminance of spot rectangles into colours.json (WP0).

Usage:
    python3 tools/shader_look/sample.py --dir DIR [--out FILE]
"""

import argparse
import json
import struct
import zlib
from pathlib import Path

HERE = Path(__file__).resolve().parent
DEFAULT_SPOTS = HERE / "spots.json"

SRGB_TO_LINEAR = [
    (c / 255.0) / 12.92 if (c / 255.0) <= 0.04045 else (((c / 255.0) + 0.055) / 1.055) ** 2.4
    for c in range(256)
]


def linear_to_srgb_byte(v):
    v = max(0.0, min(1.0, v))
    s = 12.92 * v if v <= 0.0031308 else 1.055 * (v ** (1.0 / 2.4)) - 0.055
    return max(0, min(255, int(round(s * 255.0))))


def read_png_rgb(path):
    """Decode an 8-bit RGB or RGBA PNG using stdlib only; returns (width, height, bpp, rows)."""
    data = Path(path).read_bytes()
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError(f"{path}: not a PNG")
    at, idat, header = 8, [], None
    while at < len(data):
        length, kind = struct.unpack(">I4s", data[at:at + 8])
        body = data[at + 8:at + 8 + length]
        if kind == b"IHDR":
            header = struct.unpack(">IIBBBBB", body)
        elif kind == b"IDAT":
            idat.append(body)
        at += 12 + length
    width, height, depth, colour, _, _, interlace = header
    if interlace or depth != 8 or colour not in (2, 6):
        raise ValueError(f"{path}: unsupported PNG format depth={depth} colour={colour} interlace={interlace}")
    bpp = 3 if colour == 2 else 4
    raw = zlib.decompress(b"".join(idat))
    stride = width * bpp
    rows, prev = [], bytearray(stride)
    for y in range(height):
        off = y * (stride + 1)
        filt = raw[off]
        row = bytearray(raw[off + 1:off + 1 + stride])
        if filt == 1:
            for i in range(bpp, stride):
                row[i] = (row[i] + row[i - bpp]) & 255
        elif filt == 2:
            for i in range(stride):
                row[i] = (row[i] + prev[i]) & 255
        elif filt == 3:
            for i in range(stride):
                left = row[i - bpp] if i >= bpp else 0
                row[i] = (row[i] + ((left + prev[i]) >> 1)) & 255
        elif filt == 4:
            for i in range(stride):
                a = row[i - bpp] if i >= bpp else 0
                b = prev[i]
                c = prev[i - bpp] if i >= bpp else 0
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                row[i] = (row[i] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        rows.append(row)
        prev = row
    return width, height, bpp, rows


def sample_rect(width, height, bpp, rows, rect):
    """Mean linear RGB and Rec.709 luminance of normalized rect [x0, y0, x1, y1]."""
    x0 = max(0, min(width - 1, int(round(rect[0] * width))))
    y0 = max(0, min(height - 1, int(round(rect[1] * height))))
    x1 = max(x0 + 1, min(width, int(round(rect[2] * width))))
    y1 = max(y0 + 1, min(height, int(round(rect[3] * height))))
    sr = sg = sb = 0.0
    count = (x1 - x0) * (y1 - y0)
    lut = SRGB_TO_LINEAR
    a, b = x0 * bpp, x1 * bpp
    for y in range(y0, y1):
        row = rows[y]
        sr += sum(map(lut.__getitem__, row[a:b:bpp]))
        sg += sum(map(lut.__getitem__, row[a + 1:b + 1:bpp]))
        sb += sum(map(lut.__getitem__, row[a + 2:b + 2:bpp]))
    r, g, b = sr / count, sg / count, sb / count
    lum = 0.2126 * r + 0.7152 * g + 0.0722 * b
    hex_col = f"#{linear_to_srgb_byte(r):02x}{linear_to_srgb_byte(g):02x}{linear_to_srgb_byte(b):02x}"
    return {
        "linear_rgb": [round(r, 6), round(g, 6), round(b, 6)],
        "luminance": round(lum, 6),
        "srgb_hex": hex_col,
    }


def sample_dir(img_dir, spots_file=DEFAULT_SPOTS, out_file=None):
    cfg = json.loads(Path(spots_file).read_text())
    img_dir = Path(img_dir)
    result = {"spots": {}}
    for spot in cfg["spots"]:
        sid = spot["id"]
        spot_out = {}
        for tname in cfg["times"]:
            png = img_dir / f"{sid}_{tname}.png"
            if not png.is_file():
                continue
            w, h, bpp, rows = read_png_rgb(png)
            spot_out[tname] = {
                rname: sample_rect(w, h, bpp, rows, rect)
                for rname, rect in spot["rects"].items()
            }
        if spot_out:
            result["spots"][sid] = spot_out
    dest = Path(out_file) if out_file else img_dir / "colours.json"
    dest.parent.mkdir(parents=True, exist_ok=True)
    dest.write_text(json.dumps(result, indent=2) + "\n")
    return result, dest


def main(argv=None):
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--dir", required=True, help="Directory containing captured PNGs")
    p.add_argument("--spots-file", default=str(DEFAULT_SPOTS), help="Path to spots.json")
    p.add_argument("--out", help="Output JSON path (default: DIR/colours.json)")
    a = p.parse_args(argv)
    _, dest = sample_dir(a.dir, a.spots_file, a.out)
    print(f"wrote {dest}")


if __name__ == "__main__":
    main()
