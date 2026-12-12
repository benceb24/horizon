"""Block and item declarations of package L1 (see prepare.py, "Feature packages' declarations")."""

# `AllBlockEntityTypes.PACKAGER`, `REPACKAGER`, `ITEM_HATCH`: registered by `src/packages/boxes`.
BLOCK_ENTITIES = {"packager", "repackager", "item_hatch"}

import shapes  # noqa: E402

# `ItemHatchBlock.getShape`: `ITEM_HATCH.get(FACING.getOpposite())` (the hatch faces into the
# container, its plate lies against it), not `get(FACING)` as the base table has it.
_HATCH = shapes.horizontal([[1, 0, 0, 15, 16, 2], [2, 2, 0, 14, 13, 3.8], [2, 4, 0, 14, 11, 5.8], [2, 6, 0, 14, 9, 7.8]])
_OPPOSITE = {"north": "south", "south": "north", "west": "east", "east": "west"}
SHAPES = {"item_hatch": shapes.table("facing", {d: _HATCH[_OPPOSITE[d]] for d in _HATCH})}
