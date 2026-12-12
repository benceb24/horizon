"""Block and item declarations of package T3 (see prepare.py, "Feature packages' declarations")."""
import shapes

BLOCKS = {
    # `StationBlock.ASSEMBLING`: Create's blockstate file doesn't vary by it, so it isn't read
    # from there.
    "track_station": {
        "state_properties": {"assembling": {"type": "boolean"}},
        "default_state": {"assembling": "false"},
    },
    # `noOcclusion()` on both bogeys.
    "small_bogey": {"properties": {"occludes": False}},
}

# `StationBlock.getShape`: `AllShapes.STATION`.
SHAPES = {"track_station": shapes.fixed([[0, 0, 0, 16, 2, 16], [1, 0, 1, 15, 13, 15]])}

BLOCK_ENTITIES = {"track_station", "small_bogey", "large_bogey"}
