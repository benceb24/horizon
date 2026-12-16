"""Block and item declarations of package L6 (see prepare.py, "Feature packages' declarations")."""
_COLOURS = ["white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray", "light_gray",
            "cyan", "purple", "blue", "brown", "green", "red", "black"]
BLOCK_ENTITIES = ({f"{c}_table_cloth" for c in _COLOURS} | {"andesite_table_cloth", "brass_table_cloth",
                  "copper_table_cloth"} | {f"{c}_postbox" for c in _COLOURS})

# `TableClothModel`: the draped corners (partials `table_cloth/{south_west,...}`, retextured to the
# cloth's own sprite) join the quads of one side each (`get2DDataValue`: S→SW, W→NW, N→NE, E→SE) and
# are skipped when that side, or the side clockwise of it, is culled. A block model can't name two
# cull faces, so the corners are laid into the shared parent `table_cloth/block` with the first one.
_CORNERS = {"south_west": "south", "north_west": "west", "north_east": "north", "south_east": "east"}


def post_prepare(mod_dir):
    import json
    folder = mod_dir / "assets" / "create" / "models" / "block" / "table_cloth"
    base = folder / "block.json"
    if not base.exists():
        return
    model = json.loads(base.read_text())
    elements = model["elements"]
    for corner, side in _CORNERS.items():
        part = folder / f"{corner}.json"
        if not part.exists():
            continue
        for e in json.loads(part.read_text()).get("elements", []):
            for face in e.get("faces", {}).values():
                face["texture"] = "#0"
                face["cullface"] = side
            if e not in elements:  # a second prepare run over the same file
                elements.append(e)
    model["elements"] = elements
    base.write_text(json.dumps(model, indent=1) + "\n")
