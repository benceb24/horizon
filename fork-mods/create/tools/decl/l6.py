"""Block and item declarations of package L6 (see prepare.py, "Feature packages' declarations")."""
_COLOURS = ["white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray", "light_gray",
            "cyan", "purple", "blue", "brown", "green", "red", "black"]
BLOCK_ENTITIES = ({f"{c}_table_cloth" for c in _COLOURS} | {"andesite_table_cloth", "brass_table_cloth",
                  "copper_table_cloth"} | {f"{c}_postbox" for c in _COLOURS})
