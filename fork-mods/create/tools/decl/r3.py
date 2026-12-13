"""Block and item declarations of package R3 (see prepare.py, "Feature packages' declarations").

The display link (`DisplayLinkBlock`: a block entity that reads its source and writes its target)
and the display board (`FlapDisplayBlock`: a kinetic block whose controller holds the lines), with
the board's outline (`AllShapes.FLAP_DISPLAY`, drawn facing south).
"""
import shapes as _s

SHAPES = {"display_board": _s.table("facing", _s.horizontal([[0, 0, 3, 16, 16, 13]]))}

# `FlapDisplayBlock`: UP, DOWN and WATERLOGGED false; `DisplayLinkBlock`: POWERED false.
DEFAULTS = {
    "display_board": {"up": "false", "down": "false", "waterlogged": "false"},
    "display_link": {"powered": "false"},
}

BLOCK_ENTITIES = {"display_link", "display_board"}
