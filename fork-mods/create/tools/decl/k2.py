"""Block and item declarations of package K2 (see prepare.py, "Feature packages' declarations").

The weighted ejector's outline (`AllShapes.CASING_13PX`), its block entity (the kinetic one).
The creative crate's outline (`CRATE_BLOCK_SHAPE`) and block entity (its filter).
"""
import shapes as _s

SHAPES = {
    "weighted_ejector": _s.fixed([[0, 0, 0, 16, 13, 16]]),
    "creative_crate": _s.fixed([[1, 0, 1, 15, 14, 15]]),
}

BLOCK_ENTITIES = {"weighted_ejector", "creative_crate"}
