"""Block declarations of package F2 (Create-95 follow-ups): the peculiar and haunted bells
(`AbstractBellBlock`), their shapes (`AllShapes.BELL_*`) and block entities."""
import shapes

BELLS = ("peculiar_bell", "haunted_bell")

BLOCK_ENTITIES = set(BELLS)

# `AbstractBellBlock.getShape`: by attachment, each `forHorizontal(SOUTH)`.
_BELL = {
    "floor": [[0, 0, 5, 16, 11, 11], [3, 1, 3, 13, 13, 13]],
    "single_wall": [[5, 5, 8, 11, 11, 16], [3, 1, 3, 13, 13, 13]],
    "double_wall": [[5, 5, 0, 11, 11, 16], [3, 1, 3, 13, 13, 13]],
    "ceiling": [[0, 5, 5, 16, 16, 11], [3, 1, 3, 13, 13, 13]],
}


def _bell_shape():
    values = {}
    for attachment, boxes in _BELL.items():
        for facing, rotated in shapes.horizontal(boxes).items():
            values[f"{attachment},{facing}"] = [[round(v / 16, 6) for v in b] for b in rotated]
    return {"properties": ["attachment", "facing"], "values": values}


SHAPES = {name: _bell_shape() for name in BELLS}
