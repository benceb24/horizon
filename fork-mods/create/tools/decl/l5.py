"""Block and item declarations of package L5 (see prepare.py, "Feature packages' declarations").

The factory gauge (`FactoryPanelBlock`): its block entity (`AllBlockEntityTypes.FACTORY_PANEL`,
registered by `src/packages/gauge`), its outline and its (empty) collision.
"""
import shapes

BLOCK_ENTITIES = {"factory_gauge"}

# `FactoryPanelBlock.getShape`: Create joins the outlines of the panels present
# (`FactoryPanelBlockEntity.getShape`); Horizon's outlines are per state, so the gauge keeps
# `AllShapes.FACTORY_PANEL_FALLBACK` (a 2-texel plate against the block it hangs on, up for a
# floor gauge), which covers all four panel slots. Clicks pick the panel by where they hit.
SHAPES = {
    "factory_gauge": shapes.attached(
        [[0, 0, 0, 16, 2, 16]],
        [[0, 0, 0, 16, 16, 2]],
        [[0, 14, 0, 16, 16, 16]],
    ),
}

# `getCollisionShape`: nothing for entities (players walk through gauges).
COLLISION = {
    "factory_gauge": shapes.table("face", {f"{f},{d}": [] for f in ("floor", "wall", "ceiling") for d in shapes.HORIZONTAL}),
}
COLLISION["factory_gauge"]["properties"].append("facing")
