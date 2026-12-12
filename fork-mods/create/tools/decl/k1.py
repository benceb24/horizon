"""Block and item declarations of package K1 (see prepare.py, "Feature packages' declarations").

The sequenced gearshift's block entity (its instructions and run state), and the vertical gearbox
item (`VerticalGearboxItem`: places a gearbox on a horizontal axis; the mod's placement rule reads
the item).
"""

BLOCK_ENTITIES = {"sequenced_gearshift"}

ITEMS = {
    "vertical_gearbox": {
        "block": "create:gearbox",
        "components": {"minecraft:item_name": {"translate": "item.create.vertical_gearbox"}},
    },
}

import shapes as _s

BLOCK_ENTITIES |= {"flywheel", "steam_whistle"}

# `FlywheelBlock`: drawn by its block entity (`RenderShape.ENTITYBLOCK_ANIMATED`), outlined as
# `AllShapes.LARGE_GEAR` on its axis.
BLOCKS = {"flywheel": {"properties": {"render_shape": "ENTITYBLOCK_ANIMATED"}}}
SHAPES = {"flywheel": _s.table("axis", _s.pole(_s.LARGE_GEAR))}
