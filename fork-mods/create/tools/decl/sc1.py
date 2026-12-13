"""Block and item declarations of package SC1 (see prepare.py, "Feature packages' declarations").

The schematic table (`SchematicTableBlock`) has a block entity holding its two slots (input:
empty schematic, schematic and quill or schematic; output) and the upload's progress; its menu
is `create:schematic_table` (`content/data/create/horizon/menu/schematic_table.json`). Outline
`AllShapes.SCHEMATICS_TABLE`, collision `TABLE_POLE_SHAPE`; pistons can't push it.
"""

import shapes as _s

BLOCK_ENTITIES = {"schematic_table"}

BLOCKS = {
    # A menu-class template: the engine opens block menus only for those (`interact.rs` OpenMenu).
    "schematic_table": {"template": "minecraft:crafting_table", "properties": {"push_reaction": "IMMOVEABLE"}, "menu": "create:schematic_table"},
}

SHAPES = {"schematic_table": _s.table("facing", _s.horizontal([[4, 0, 4, 12, 12, 12], [0, 11, 2, 16, 14, 14]], base="south"))}
COLLISION = {"schematic_table": _s.fixed([[4, 0, 4, 12, 2, 12], [5, 2, 5, 11, 14, 11]])}
