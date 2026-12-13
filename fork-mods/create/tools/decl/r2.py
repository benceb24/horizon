"""Block and item declarations of package R2 (see prepare.py, "Feature packages' declarations").

The smart observer (`content_observer`), the threshold switch (`stockpile_switch`), the nixie
tubes and the lectern controller: their block entities, Create's default states, and the nixie
tubes' outlines (`AllShapes.NIXIE_TUBE`, `NIXIE_TUBE_CEILING`, `NIXIE_TUBE_WALL`).
"""
import shapes as _s

_COLOURS = ["white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray", "light_gray",
            "cyan", "purple", "blue", "brown", "green", "red", "black"]
NIXIES = ["nixie_tube"] + [f"{c}_nixie_tube" for c in _COLOURS if c != "orange"]

# `NixieTubeBlock.getShape`: floor and ceiling by `facing.getClockWise().getAxis()` (drawn along Z),
# the walls by facing (drawn facing south).
_FLOOR = _s.horizontal_axis([[9, 0, 5, 15, 12, 11], [1, 0, 5, 7, 12, 11]])
_CEILING = _s.horizontal_axis([[9, 4, 5, 15, 16, 11], [1, 4, 5, 7, 16, 11]])
_WALL = _s.horizontal([[5, 9, 0, 11, 15, 12], [5, 1, 0, 11, 7, 12]])
_nixie = {}
for _d in _s.HORIZONTAL:
    # clockwise(north) = east: the x axis.
    _axis = "x" if _d in ("north", "south") else "z"
    _nixie[f"floor,{_d}"] = _FLOOR[_axis]
    _nixie[f"ceiling,{_d}"] = _CEILING[_axis]
    _nixie[f"wall,{_d}"] = _WALL[_d]
    _nixie[f"wall_reversed,{_d}"] = _WALL[_d]
_NIXIE = _s.table("double_face", _nixie)
_NIXIE["properties"].append("facing")

SHAPES = {n: _NIXIE for n in NIXIES}

# `DirectedDirectionalBlock`: TARGET defaults to WALL; `NixieTubeBlock`: FACE defaults to FLOOR;
# `LecternControllerBlock`: HAS_BOOK true.
DEFAULTS = {
    "content_observer": {"target": "wall"},
    "stockpile_switch": {"target": "wall"},
    "lectern_controller": {"has_book": "true"},
    **{n: {"double_face": "floor"} for n in NIXIES},
}

BLOCK_ENTITIES = {"content_observer", "stockpile_switch", "lectern_controller", *NIXIES}
