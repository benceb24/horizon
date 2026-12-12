"""Block and item declarations of package X1 (see prepare.py, "Feature packages' declarations").

The backtank blocks are kinetic block entities (`BacktankBlockEntity`: Air, Timer,
CapacityEnchantment), outlined as `AllShapes.BACKTANK`. The potato cannon (durability 100) and
extendo grip (durability 200, uncommon) take Create's item properties (`AllItems`).
"""

import shapes as _s

BLOCK_ENTITIES = {"copper_backtank", "netherite_backtank"}

# `AllShapes.BACKTANK`: a 10x12x10 tank with a six-voxel pole up the middle.
_BACKTANK = _s.fixed([[3, 0, 3, 13, 12, 13]] + _s.SIX_POLE)
SHAPES = {"copper_backtank": _BACKTANK, "netherite_backtank": _BACKTANK}

ITEMS = {
    "potato_cannon": {"components": {"minecraft:max_damage": 100, "minecraft:damage": 0}},
    "extendo_grip": {
        "components": {"minecraft:max_damage": 200, "minecraft:damage": 0, "minecraft:rarity": "uncommon"},
    },
}
