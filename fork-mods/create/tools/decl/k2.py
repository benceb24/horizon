"""Block and item declarations of package K2 (see prepare.py, "Feature packages' declarations").

The weighted ejector's outline (`AllShapes.CASING_13PX`), its block entity (the kinetic one).
"""
import shapes as _s

SHAPES = {
    "weighted_ejector": _s.fixed([[0, 0, 0, 16, 13, 16]]),
}

BLOCK_ENTITIES = {"weighted_ejector"}
