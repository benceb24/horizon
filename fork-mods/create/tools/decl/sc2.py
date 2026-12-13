"""Block and item declarations of package SC2 (see prepare.py, "Feature packages' declarations").

The schematicannon (`SchematicannonBlock`): `initialProperties(Blocks.DISPENSER)`, pickaxe only.
Its block entity holds five slots (schematic, empty schematic out, book in, checklist out,
gunpowder) and the print; its menu is `create:schematicannon`
(`content/data/create/horizon/menu/schematicannon.json`). A menu-class template, so the engine
opens the menu on a click (`interact.rs` OpenMenu).
"""

BLOCK_ENTITIES = {"schematicannon"}

BLOCKS = {
    "schematicannon": {
        "template": "minecraft:crafting_table",
        "properties": {"hardness": 3.5, "explosion_resistance": 3.5, "sounds": "minecraft:stone", "requires_tool": True, "occludes": False},
        "menu": "create:schematicannon",
    },
}
