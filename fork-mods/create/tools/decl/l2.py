"""Block and item declarations of package L2 (see prepare.py, "Feature packages' declarations").

The chain conveyor (`ChainConveyorBlock`: kinetic, its block entity holds the chains and the
packages on them) and the package frogport (`FrogportBlock`, `PackagePortBlockEntity`: 18 package
slots in the menu `create:package_port`, `content/data/create/horizon/menu/package_port.json`).
A menu needs a menu-class template, so the frogport takes the crafting table's, with Create's
`softMetal` strength and netherite sounds.

Also the belt funnels' outlines (`BeltFunnelBlock.getShape`, `AllShapes.BELT_FUNNEL_*`), which had
none (a full cube hid the brass funnel's filter slot).
"""

import shapes

BLOCK_ENTITIES = {"package_frogport"}

BLOCKS = {
    "package_frogport": {
        "template": "minecraft:crafting_table",
        "menu": "create:package_port",
        "properties": {
            # `SharedProperties.softMetal`: GOLD_BLOCK strength; `SoundType.NETHERITE_BLOCK`.
            "hardness": 3.0, "explosion_resistance": 6.0, "requires_tool": True,
            "sounds": "minecraft:netherite_block", "occludes": False,
        },
    },
}

# `ChainConveyorBlock.getShape`: `AllShapes.CHAIN_CONVEYOR_INTERACTION` (outline beyond the
# block); its collision is a full block.
SHAPES = {
    "chain_conveyor": shapes.fixed([
        [-10, 2, 0, 26, 14, 16], [0, 2, -10, 16, 14, 26], [-5, 2, -5, 21, 14, 21], [0, 0, 0, 16, 16, 16],
    ]),
    # `FrogportBlock.getShape`: `AllShapes.PACKAGE_PORT`.
    "package_frogport": shapes.fixed([[0, 0, 0, 16, 4, 16], [2, 2, 2, 14, 14, 14]]),
}
COLLISION = {
    "chain_conveyor": shapes.fixed([[0, 0, 0, 16, 16, 16]]),
}

_BELT_FUNNEL = {
    "retracted": [[2, -2, 14, 14, 14, 18], [0, -5, 8, 16, 16, 14]],
    "extended": [[2, -2, 14, 14, 14, 18], [3, -4, 10, 13, 13, 14], [2, -4, 6, 14, 14, 10], [0, -5, 0, 16, 16, 6]],
    "perpendicular": [
        [2, -2, 14, 14, 14, 18], [1, 8, 12, 15, 15, 14], [0.1, 13, 7, 15.9, 15, 11], [0.1, 9, 8, 15.9, 13, 12],
        [0.1, 5, 9, 15.9, 9, 13], [0.1, 1, 10, 15.9, 5, 14], [0.1, -3, 11, 15.9, 1, 15],
    ],
}


def _belt_funnel_shape():
    values = {}
    for facing in shapes.HORIZONTAL:
        for shape, kind in (("retracted", "retracted"), ("extended", "extended"),
                            ("pushing", "perpendicular"), ("pulling", "perpendicular")):
            boxes = shapes.horizontal(_BELT_FUNNEL[kind], "north")[facing]
            values[f"{facing},{shape}"] = [[round(v / 16, 6) for v in b] for b in boxes]
    return {"properties": ["facing", "shape"], "values": values}


for _m in ("andesite", "brass"):
    SHAPES[f"{_m}_belt_funnel"] = _belt_funnel_shape()
