"""Block and item declarations of package T1 (see prepare.py, "Feature packages' declarations").

Track (`TrackBlock`, `TrackVoxelShapes`, `AllShapes.TRACK_*`) and fake track (`FakeTrackBlock`).
"""

import shapes


def _boxes_minus(boxes, cut):
    """`Shapes.join(.., ONLY_FIRST)` for axis-aligned boxes: each box with `cut` taken out."""
    out = []
    for b in boxes:
        lo = [max(b[i], cut[i]) for i in range(3)]
        hi = [min(b[i + 3], cut[i + 3]) for i in range(3)]
        if any(lo[i] >= hi[i] for i in range(3)):
            out.append(list(b))
            continue
        rest = list(b)
        for axis in range(3):
            if rest[axis] < lo[axis]:
                piece = list(rest)
                piece[axis + 3] = lo[axis]
                out.append(piece)
                rest[axis] = lo[axis]
            if rest[axis + 3] > hi[axis]:
                piece = list(rest)
                piece[axis] = hi[axis]
                out.append(piece)
                rest[axis + 3] = hi[axis]
    return out


# `TrackVoxelShapes.orthogonal`, drawn for NORTH (`TRACK_ORTHO.forHorizontal(NORTH)`).
ORTHO = [[-14, 0, 0, 30, 4, 16]]
# `longOrthogonalZOffset`, drawn for SOUTH.
ORTHO_LONG = [[-14, 0, 0, 30, 4, 24]]


def _ascending():
    out = [[-14, 0, 0, 30, 4, 4]]
    for i in range(6):
        off = (i + 1) * 2
        out.append([-14, off, off, 30, 4 + off, 4 + off])
    return out


def _diagonal():
    out = [[0, 0, 0, 16, 4, 16]]
    for i in range(6):
        off = (i + 1) * 2
        out.append([off, 0, off, 16 + off, 4, 16 + off])
        out.append([-off, 0, -off, 16 - off, 4, 16 - off])
    out = _boxes_minus(out, [20, 0, 20, 36, 4, 36])
    out = _boxes_minus(out, [-20, 0, -20, -4, 4, -4])
    out.append([8, 0, 8, 24, 4, 24])
    out.append([-8, 0, -8, 8, 4, 8])
    return out


def _from_north(boxes, d):
    """`forHorizontal(NORTH)` turned to `d`."""
    return shapes.horizontal(boxes, base="north")[d]


ORTHO_BY = {d: _from_north(ORTHO, d) for d in shapes.HORIZONTAL}
ASC = shapes.horizontal(_ascending(), base="south")
DIAG = shapes.horizontal(_diagonal(), base="south")
LONG = shapes.horizontal(ORTHO_LONG, base="south")

TRACK_SHAPES = {
    "ae": ASC["east"], "aw": ASC["west"], "an": ASC["north"], "as": ASC["south"],
    "cr_d": DIAG["south"] + DIAG["east"],
    "cr_ndx": DIAG["south"] + ORTHO_BY["east"],
    "cr_ndz": DIAG["south"] + ORTHO_BY["south"],
    "cr_o": ORTHO_BY["south"] + ORTHO_BY["east"],
    # `TRACK_CROSS_DIAG_ORTHO.get(EAST)` / `TRACK_CROSS_ORTHO_DIAG.get(EAST)`: the south shapes
    # turned east.
    "cr_pdx": shapes._map(DIAG["south"] + ORTHO_BY["south"], shapes._FROM_SOUTH["east"]),
    "cr_pdz": shapes._map(DIAG["south"] + ORTHO_BY["east"], shapes._FROM_SOUTH["east"]),
    "nd": DIAG["south"], "pd": DIAG["east"],
    "xo": ORTHO_BY["east"], "zo": ORTHO_BY["south"],
    "te": LONG["east"], "tw": LONG["west"], "ts": LONG["south"], "tn": LONG["north"],
    "none": [[0, 0, 0, 16, 4, 16]],
}

COLLIDE = [[0, 0, 0, 16, 2, 16]]

BLOCKS = {
    # `strength(0.8F).sound(SoundType.METAL).noOcclusion()`.
    "track": {"properties": {"hardness": 0.8, "explosion_resistance": 0.8, "sounds": "minecraft:iron_block",
                             "occludes": False}},
    # `noCollission().noOcclusion().replaceable()`, no shape, drawn as air.
    "fake_track": {"template": "minecraft:structure_void",
                   "properties": {"occludes": False}},
}

SHAPES = {
    "track": shapes.table("shape", TRACK_SHAPES),
    "fake_track": {"default": []},
}

COLLISION = {
    # Slopes have none (`getCollisionShape`), the rest a 2-pixel slab.
    "track": shapes.table("shape", {k: ([] if k in ("ae", "aw", "an", "as") else COLLIDE) for k in TRACK_SHAPES}),
    "fake_track": {"default": []},
}

TAGS = {"block": {"minecraft:mineable/pickaxe": ["create:track"]}}

BLOCK_ENTITIES = {"track"}
