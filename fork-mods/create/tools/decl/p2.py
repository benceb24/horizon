"""Block and item declarations of package P2 (see prepare.py, "Feature packages' declarations").

Connected textures: `post_prepare` runs `tools/ct.py`, which turns Create's `*_connected.png` sheets
into OptiFine CTM rules under `assets/create/optifine/ctm/`.
"""


def post_prepare(mod_dir):
    import ct
    ct.write(mod_dir / "assets")
