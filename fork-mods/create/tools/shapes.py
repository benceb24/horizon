"""Block outlines ported from Create's `AllShapes` (MIT), as Horizon shape tables.

Coordinates are Create's: texels, 16 to a block. `pole`, `directional`, `horizontal` and
`horizontal_axis` mirror catnip's `VoxelShaper.forAxis`, `forDirectional`, `forHorizontal` and
`forHorizontalAxis`: a shape drawn for one direction or axis, turned for the others.
"""

DIRECTIONS = ["down", "up", "north", "south", "west", "east"]
HORIZONTAL = ["north", "south", "west", "east"]


def _norm(box):
    x1, y1, z1, x2, y2, z2 = box
    return [min(x1, x2), min(y1, y2), min(z1, z2), max(x1, x2), max(y1, y2), max(z1, z2)]


def _map(boxes, f):
    out = []
    for b in boxes:
        a = f(b[0], b[1], b[2])
        c = f(b[3], b[4], b[5])
        out.append(_norm([*a, *c]))
    return out


# A shape drawn pointing up, turned to point `d`.
_FROM_UP = {
    "up": lambda x, y, z: (x, y, z),
    "down": lambda x, y, z: (x, 16 - y, 16 - z),
    "north": lambda x, y, z: (x, z, 16 - y),
    "south": lambda x, y, z: (x, 16 - z, y),
    "east": lambda x, y, z: (y, 16 - x, z),
    "west": lambda x, y, z: (16 - y, x, z),
}

# A shape drawn facing south, turned about Y to face `d`.
_FROM_SOUTH = {
    "south": lambda x, y, z: (x, y, z),
    "north": lambda x, y, z: (16 - x, y, 16 - z),
    "west": lambda x, y, z: (16 - z, y, x),
    "east": lambda x, y, z: (z, y, 16 - x),
}

_OPPOSITE = {"north": "south", "south": "north", "east": "west", "west": "east", "up": "down", "down": "up"}


def directional(boxes, base="up"):
    """`forDirectional(base)`: one shape per facing."""
    if base != "up":
        # Bring the drawn shape back to pointing up first.
        inverse = {"down": "down", "north": "south", "south": "north", "east": "west", "west": "east"}
        if base in ("north", "south", "east", "west"):
            # Drawn facing `base`: the rotation that took up to `base` taken backwards.
            boxes = _map(boxes, _invert(_FROM_UP[base]))
        else:
            boxes = _map(boxes, _FROM_UP[inverse[base]])
    return {d: _map(boxes, _FROM_UP[d]) for d in DIRECTIONS}


def _invert(f):
    # The rotations are permutations of axes with reflections: find the inverse numerically.
    import itertools

    probe = [(1, 2, 3), (16 - 1, 2, 3), (1, 16 - 2, 3), (1, 2, 16 - 3)]
    for g in _FROM_UP.values():
        if all(tuple(round(v, 6) for v in g(*f(*p))) == p for p in probe):
            return g
    # Fall back to a brute-force search over the 48 signed permutations.
    for perm in itertools.permutations(range(3)):
        for flips in itertools.product((False, True), repeat=3):
            def g(x, y, z, perm=perm, flips=flips):
                v = (x, y, z)
                return tuple(16 - v[perm[i]] if flips[i] else v[perm[i]] for i in range(3))

            if all(tuple(round(v, 6) for v in g(*f(*p))) == p for p in probe):
                return g
    raise ValueError("no inverse")


def horizontal(boxes, base="south"):
    """`forHorizontal(base)`: one shape per horizontal facing."""
    if base != "south":
        boxes = _map(boxes, _invert(_FROM_SOUTH[base]))
    return {d: _map(boxes, _FROM_SOUTH[d]) for d in HORIZONTAL}


def pole(boxes):
    """`forAxis()`: drawn along Y."""
    return {
        "y": [list(b) for b in boxes],
        "x": _map(boxes, lambda x, y, z: (y, x, z)),
        "z": _map(boxes, lambda x, y, z: (x, z, y)),
    }


def horizontal_axis(boxes):
    """`forHorizontalAxis()`: drawn along Z."""
    return {"z": [list(b) for b in boxes], "x": _map(boxes, lambda x, y, z: (z, y, x))}


def table(prop, shapes):
    """A Horizon `shapes` table keyed by one property, in blocks."""
    return {
        "properties": [prop],
        "values": {k: [[round(v / 16, 6) for v in b] for b in boxes] for k, boxes in shapes.items()},
    }


def fixed(boxes):
    return {"default": [[round(v / 16, 6) for v in b] for b in boxes]}


SIX_POLE = [[5, 0, 5, 11, 16, 11]]
FOUR_POLE = [[6, 0, 6, 10, 16, 10]]
SMALL_GEAR = [[2, 6, 2, 14, 10, 14]] + SIX_POLE
LARGE_GEAR = [[0, 6, 0, 16, 10, 16]] + SIX_POLE
# Full block minus the centre column (Create's MECHANICAL_PROCESSOR_SHAPE erases 4..12).
PROCESSOR = [[0, 0, 0, 16, 16, 4], [0, 0, 12, 16, 16, 16], [0, 0, 4, 4, 16, 12], [12, 0, 4, 16, 16, 12]]
BASIN = [
    [0, 2, 0, 16, 16, 2], [0, 2, 14, 16, 16, 16], [0, 2, 2, 2, 16, 14], [14, 2, 2, 16, 16, 14],
    [2, 0, 2, 14, 2, 14],
]

# Shapes for the blocks that have one, as (property, shaper) or a fixed list.
SHAPES = {
    "shaft": table("axis", pole(SIX_POLE)),
    "powered_shaft": table("axis", pole(SIX_POLE)),
    "cogwheel": table("axis", pole(SMALL_GEAR)),
    "large_cogwheel": table("axis", pole(LARGE_GEAR)),
    "hand_crank": table("facing", directional([[5, 0, 5, 11, 6, 11], [1, 3, 1, 15, 8, 15]])),
    "copper_valve_handle": table("facing", directional([[5, 0, 5, 11, 4, 11], [1, 3, 1, 15, 8, 15]])),
    "creative_motor": table("facing", directional([[3, 0, 3, 13, 14, 13]])),
    "mechanical_press": fixed(PROCESSOR),
    "mechanical_mixer": fixed(PROCESSOR),
    "basin": fixed(BASIN),
    "millstone": fixed([[0, 0, 0, 16, 6, 16], [2, 6, 2, 14, 16, 14]]),
    "depot": fixed([[0, 0, 0, 16, 13, 16]]),
    # `ItemDrainBlock`: `CASING_13PX`.
    "item_drain": fixed([[0, 0, 0, 16, 13, 16]]),
    "turntable": fixed([[1, 4, 1, 15, 8, 15], [5, 0, 5, 11, 4, 11]]),
    "blaze_burner": fixed([[1, 0, 1, 15, 14, 15]]),
    "lit_blaze_burner": fixed([[1, 0, 1, 15, 14, 15]]),
    "spout": fixed([[1, 2, 1, 15, 14, 15], [2, 0, 2, 14, 16, 14]]),
    "mechanical_arm": fixed([[2, 0, 2, 14, 10, 14], [3, 0, 3, 13, 14, 13], [0, 0, 0, 16, 6, 16]]),
    "cuckoo_clock": fixed([[1, 0, 1, 15, 16, 15]]),
    "mysterious_cuckoo_clock": fixed([[1, 0, 1, 15, 16, 15]]),
    "rotation_speed_controller": fixed([[0, 0, 0, 16, 4, 16], [1, 1, 1, 15, 13, 15], [0, 8, 0, 16, 14, 16]]),
    "schematicannon": fixed([[1, 0, 1, 15, 8, 15], [0.5, 8, 0.5, 15.5, 11, 15.5]]),
    "stock_ticker": fixed([[1, 0, 1, 15, 4, 15], [2, 0, 2, 14, 16, 14]]),
    "mechanical_pump": table("facing", directional([[2, 0, 2, 14, 16, 14]])),
    "speedometer": None,  # gauge shapes depend on two properties; full block for now
    "stressometer": None,
    "piston_extension_pole": table("facing", directional(FOUR_POLE)),
    "gantry_shaft": table("facing", directional([[4, 0, 4, 12, 16, 12]])),
    "metal_bracket": None,
    "desk_bell": table("facing", directional([[3, 0, 3, 13, 3, 13], [4, 0, 4, 12, 9, 12]])),
    "placard": table("facing", directional([[2, 0, 2, 14, 3, 14]])),
    "display_link": table("facing", directional([[1, 0, 1, 15, 6, 15], [3, 5, 3, 13, 9, 13]])),
    "stock_link": table("facing", directional([[1, 0, 1, 15, 5, 15]])),
    "nozzle": table("facing", directional([[2, 0, 2, 14, 14, 14], [1, 13, 1, 15, 15, 15]])),
    "portable_storage_interface": table("facing", directional([[0, 0, 0, 16, 14, 16]])),
    "portable_fluid_interface": table("facing", directional([[0, 0, 0, 16, 14, 16]])),
    "elevator_pulley": table("facing", horizontal(
        [[0, 0, 0, 16, 16, 2], [0, 0, 14, 16, 16, 16], [2, 0, 2, 14, 14, 14]], "east")),
    "item_hatch": table("facing", horizontal([[1, 0, 0, 15, 16, 2], [2, 2, 0, 14, 13, 3.8],
                                              [2, 4, 0, 14, 11, 5.8], [2, 6, 0, 14, 9, 7.8]])),
    "belt": fixed([[0, 0, 0, 16, 13, 16]]),
    "chute": fixed([[1, 8, 1, 15, 16, 15], [2, 0, 2, 14, 8, 14]]),
    # `SawBlock.getShape`: `CASING_12PX` (items dropped on an upward saw rest at 12 px).
    "mechanical_saw": table("facing", directional([[0, 0, 0, 16, 12, 16]])),
    # `CrushingWheelControllerBlock`: the default full outline (the crosshair takes the gap).
    "crushing_wheel_controller": fixed([[0, 0, 0, 16, 16, 16]]),
    "smart_chute": fixed([[1, 8, 1, 15, 16, 15], [2, 0, 2, 14, 8, 14]]),
}

# `FunnelBlock.getShape`: floor (facing up), ceiling (down), wall (drawn facing north).
FUNNEL_WALL = [[2, 2, 14, 14, 14, 18], [1, 8, 12, 15, 15, 14], [0.1, 13, 7, 15.9, 15, 11],
               [0.1, 9, 8, 15.9, 13, 12], [0.1, 5, 9, 15.9, 9, 13], [0.1, 1, 10, 15.9, 5, 14],
               [0.1, -1, 11, 15.9, 1, 15]]
_funnel = dict(horizontal(FUNNEL_WALL, "north"))
_funnel["up"] = [[2, -2, 2, 14, 8, 14], [1, 1, 1, 15, 8, 15], [0, 4, 0, 16, 10, 16]]
_funnel["down"] = [[2, 8, 2, 14, 18, 14], [1, 8, 1, 15, 15, 15], [0, 6, 0, 16, 12, 16]]
for _m in ["andesite", "brass"]:
    SHAPES[f"{_m}_funnel"] = table("facing", _funnel)

SMART_PIPE_FLOOR = [
    [4, 4, 0, 12, 12, 16], [3, 3, 3, 13, 13, 13], [5, 13, 3, 11, 14, 11],
    [5, 14, 4, 11, 15, 10], [5, 15, 5, 11, 16, 9], [5, 16, 6, 11, 17, 8],
]
SMART_PIPE_WALL = [
    [4, 0, 4, 12, 16, 12], [3, 3, 3, 13, 13, 13], [5, 5, 13, 11, 13, 14],
    [5, 6, 14, 11, 12, 15], [5, 7, 15, 11, 11, 16], [5, 8, 16, 11, 10, 17],
]
STEAM_ENGINE_FLOOR = [[1, 0, 1, 15, 3, 15], [3, 0, 3, 13, 15, 13], [1, 5, 4, 15, 13, 12]]
STEAM_ENGINE_CEILING = [[1, 13, 1, 15, 16, 15], [3, 1, 3, 13, 16, 13], [1, 3, 4, 15, 11, 12]]
STEAM_ENGINE_WALL = [[1, 1, 0, 15, 15, 3], [3, 3, 0, 13, 13, 15], [1, 4, 5, 15, 12, 13]]


def attached(floor, wall, ceiling, by_axis=False):
    shapes = {}
    for face, boxes in (("floor", floor), ("wall", wall), ("ceiling", ceiling)):
        by_facing = horizontal(boxes)
        if by_axis and face != "wall":
            axes = horizontal_axis(boxes)
            by_facing = {d: axes["x" if d in ("east", "west") else "z"] for d in HORIZONTAL}
        shapes.update({f"{face},{d}": b for d, b in by_facing.items()})
    result = table("face", shapes)
    result["properties"].append("facing")
    return result


SHAPES["smart_fluid_pipe"] = attached(
    SMART_PIPE_FLOOR, SMART_PIPE_WALL, _map(SMART_PIPE_FLOOR, lambda x, y, z: (x, 16 - y, z)),
)
SHAPES["steam_engine"] = attached(STEAM_ENGINE_FLOOR, STEAM_ENGINE_WALL, STEAM_ENGINE_CEILING, by_axis=True)

# Per-colour families share one shape.
COLOURS = ["white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray", "light_gray",
           "cyan", "purple", "blue", "brown", "green", "red", "black"]
for _c in COLOURS:
    SHAPES[f"{_c}_seat"] = fixed([[0, 0, 0, 16, 8, 16]])
    SHAPES[f"{_c}_valve_handle"] = SHAPES["copper_valve_handle"]
    SHAPES[f"{_c}_toolbox"] = table("facing", horizontal([[1, 0, 4, 15, 9, 12]], "north"))
    SHAPES[f"{_c}_postbox"] = table("facing", horizontal([[2, 0, 0, 14, 14, 16]]))
    SHAPES[f"{_c}_table_cloth"] = fixed([[0, 0, 0, 16, 1, 16]])
for _m in ["andesite", "brass", "copper"]:
    SHAPES[f"{_m}_table_cloth"] = fixed([[0, 0, 0, 16, 1, 16]])
SHAPES["toolbox"] = None

# `CART_ASSEMBLER` (`forHorizontalAxis`), by the assembler's two rail shapes.
_CART = horizontal_axis([[0, 12, 0, 16, 16, 16], [-2, 0, 1, 18, 14, 15]])
SHAPES["cart_assembler"] = table("shape", {"north_south": _CART["z"], "east_west": _CART["x"]})

# Collision shapes that differ from the outline.
COLLISION = {
    # `CartAssemblerBlock.getCollisionShape`: none for minecarts, which run through it as a rail
    # (Create gives players `CART_ASSEMBLER_PLAYER_COLLISION` and others a full block; the engine
    # has one collision shape for every entity, and carts must pass).
    "cart_assembler": table("shape", {"north_south": [], "east_west": []}),
    # `CRUSHING_WHEEL_CONTROLLER_COLLISION`: items wait on it while the wheels crush a stack.
    "crushing_wheel_controller": table("facing", directional([[0, 0, 0, 16, 13, 16]], base="down")),
    "basin": fixed([[0, 2, 0, 16, 5, 16], [0, 5, 0, 16, 13, 2], [0, 5, 14, 16, 13, 16], [0, 5, 2, 2, 13, 14],
                    [14, 5, 2, 16, 13, 14], [2, 0, 2, 14, 2, 14]]),
}
for _c in COLOURS:
    COLLISION[f"{_c}_seat"] = fixed([[0, 0, 0, 16, 6, 16]])
