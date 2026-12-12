"""Block and item declarations of package R1 (see prepare.py, "Feature packages' declarations").

Redstone links, brass diodes and latches, the analog lever, the redstone contact: their outlines
(`AllShapes.REDSTONE_BRIDGE`, vanilla `DiodeBlock.SHAPE`, vanilla `LeverBlock`'s), and the block
entities R1's code gives them.
"""
import shapes as _s

# `REDSTONE_BRIDGE`: `VERTICAL_TABLET_SHAPE` (3, 1, -1, 13, 15, 3) facing south, the square tablet
# (`LOGISTICAL_CONTROLLER` up) when vertical. The tablet's last texel inside the block it hangs on
# is left out (Horizon shapes stay in their block).
_LINK = _s.horizontal([[3, 1, 0, 13, 15, 3]], "south")
_LINK["up"] = [[2, 0, 2, 14, 3, 14]]
_LINK["down"] = [[2, 13, 2, 14, 16, 14]]

# Vanilla `DiodeBlock.SHAPE`.
_DIODE = _s.fixed([[0, 0, 0, 16, 2, 16]])

# Vanilla `LeverBlock` (`AnalogLeverBlock.getShape` asks the lever's): by `face`, then `facing`.
_LEVER_FLOOR_Z = [[5, 0, 4, 11, 6, 12]]
_LEVER_FLOOR_X = [[4, 0, 5, 12, 6, 11]]
_LEVER_CEILING_Z = [[5, 10, 4, 11, 16, 12]]
_LEVER_CEILING_X = [[4, 10, 5, 12, 16, 11]]
_LEVER_WALL = {
    "north": [[5, 4, 10, 11, 12, 16]],
    "south": [[5, 4, 0, 11, 12, 6]],
    "west": [[10, 4, 5, 16, 12, 11]],
    "east": [[0, 4, 5, 6, 12, 11]],
}
_lever = {}
for _d in _s.HORIZONTAL:
    _z = _d in ("north", "south")
    _lever[f"floor,{_d}"] = _LEVER_FLOOR_Z if _z else _LEVER_FLOOR_X
    _lever[f"ceiling,{_d}"] = _LEVER_CEILING_Z if _z else _LEVER_CEILING_X
    _lever[f"wall,{_d}"] = _LEVER_WALL[_d]
_LEVER = _s.table("face", _lever)
_LEVER["properties"].append("facing")

SHAPES = {
    "redstone_link": _s.table("facing", _LINK),
    "pulse_repeater": _DIODE,
    "pulse_extender": _DIODE,
    "pulse_timer": _DIODE,
    "powered_latch": _DIODE,
    "powered_toggle_latch": _DIODE,
    "analog_lever": _LEVER,
}

# The lever has no collision (`Blocks.LEVER`'s `noCollission`).
COLLISION = {
    "analog_lever": _s.fixed([]),
}

BLOCK_ENTITIES = {
    "redstone_link", "pulse_repeater", "pulse_extender", "pulse_timer", "analog_lever",
}
