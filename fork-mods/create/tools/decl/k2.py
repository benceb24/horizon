"""Block and item declarations of package K2 (see prepare.py, "Feature packages' declarations").

The weighted ejector's outline (`AllShapes.CASING_13PX`), its block entity (the kinetic one).
The creative crate's outline (`CRATE_BLOCK_SHAPE`) and block entity (its filter).
"""
import shapes as _s

SHAPES = {
    "weighted_ejector": _s.fixed([[0, 0, 0, 16, 13, 16]]),
    "creative_crate": _s.fixed([[1, 0, 1, 15, 14, 15]]),
}

# Never drawn: it names the belts' scroll sprites, which no Create model does, so the game stitches
# them (a moving belt draws its surface from them: `render::belt_scroll`).
MODELS = {
    "block/horizon/scroll_sprites": {
        "textures": {"a": "create:block/belt_scroll", "b": "create:block/belt_diagonal_scroll"},
        "elements": [{
            "from": [7, 7, 7],
            "to": [9, 9, 9],
            "faces": {"north": {"uv": [0, 0, 2, 2], "texture": "#a"},
                      "south": {"uv": [0, 0, 2, 2], "texture": "#b"}},
        }],
    },
}

BLOCK_ENTITIES = {"weighted_ejector", "creative_crate"}
