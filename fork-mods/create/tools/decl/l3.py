"""Block and item declarations of package L3 (see prepare.py, "Feature packages' declarations")."""

import shapes  # noqa: E402

# `AllBlockEntityTypes.PACKAGER_LINK` (the stock link's), `REDSTONE_REQUESTER`: registered by
# `src/packages/network`.
BLOCK_ENTITIES = {"stock_link", "redstone_requester"}

# `PackagerLinkBlock.getShape`: `STOCK_LINK.get(getConnectedDirection(state))`, a 14x5x14 plate
# against the packager (up on a floor, down on a ceiling, the facing on a wall), not the facing
# alone as the base table has it.
SHAPES = {
    "stock_link": shapes.attached(
        [[1, 0, 1, 15, 5, 15]],
        [[1, 1, 0, 15, 15, 5]],
        [[1, 11, 1, 15, 16, 15]],
    ),
}
