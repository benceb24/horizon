"""Block and item declarations of package X2 (see prepare.py, "Feature packages' declarations").

The toolboxes (`ToolboxBlock`, one per dye colour) have a block entity holding the 32 slots of
`ToolboxInventory` (8 compartments of 4 stacks) and open the menu `create:toolbox`
(`content/data/create/horizon/menu/toolbox.json`); a menu needs a menu-class template, so the
toolboxes take the crafting table's (Create's toolboxes are `SharedProperties::wooden` with wood
sounds, as the crafting table is). The clipboard (`ClipboardBlock`) has a block entity keeping the
item's `create:clipboard_content` under `components`. Outlines `AllShapes.TOOLBOX` (in shapes.py)
and `CLIPBOARD_FLOOR`, `CLIPBOARD_WALL`, `CLIPBOARD_CEILING`.
"""

import shapes as _s

COLOURS = _s.COLOURS

BLOCK_ENTITIES = {f"{c}_toolbox" for c in COLOURS} | {"clipboard"}

BLOCKS = {
    f"{c}_toolbox": {"template": "minecraft:crafting_table", "menu": "create:toolbox",
                     "properties": {"requires_tool": False, "occludes": False}}
    for c in COLOURS
}

SHAPES = {
    "clipboard": _s.attached([[3, 0, 1, 13, 1, 15]], [[3, 1, 0, 13, 15, 1]], [[3, 15, 1, 13, 16, 15]]),
}
