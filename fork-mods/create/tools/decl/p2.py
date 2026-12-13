"""Block and item declarations of package P2 (see prepare.py, "Feature packages' declarations").

Connected textures: `post_prepare` runs `tools/ct.py`, which turns Create's `*_connected.png` sheets
into OptiFine CTM rules under `assets/create/optifine/ctm/`.

Sliding doors (`SlidingDoorBlock`): a block entity on each (the lower half's works), Create's shapes
while open or sliding (`SlidingDoorShapes`), and the block model hidden in those states
(`getRenderShape` is `ENTITYBLOCK_ANIMATED` unless `visible`): `post_prepare` points every
`open=true` or `visible=false` variant of their blockstates at an empty model with the door's
particle, and the block entity draws the slide.
"""
import json
import itertools

DOORS = {"andesite_door": True, "brass_door": False, "copper_door": True, "train_door": False,
         "framed_glass_door": False}

BLOCK_ENTITIES = set(DOORS) | {"placard", "nozzle"}

# `GirderBlock`: an `axis` (the face it was placed on), everything off by default.
BLOCKS = {
    "metal_girder": {
        "state_properties": {"axis": {"type": "enum", "values": ["x", "y", "z"]}},
        "default_state": {"axis": "y", "top": "false", "bottom": "false", "x": "false", "z": "false"},
    },
}
# `VISIBLE` takes its first value, true, in the default state.
DEFAULTS = {name: {"visible": "true"} for name in DOORS}

# `DoorBlock` (closed, and open as vanilla turns it) and `SlidingDoorShapes` (open or sliding).
_V = {"south": [0, 0, 0, 16, 16, 3], "north": [0, 0, 13, 16, 16, 16], "west": [13, 0, 0, 16, 16, 16],
      "east": [0, 0, 0, 3, 16, 16]}
_SLIDE = {
    False: {("south", True): [-13, 0, 0, 3, 16, 3], ("south", False): [13, 0, 0, 29, 16, 3],
            ("west", True): [13, 0, -13, 16, 16, 3], ("west", False): [13, 0, 13, 16, 16, 29],
            ("north", True): [13, 0, 13, 29, 16, 16], ("north", False): [-13, 0, 13, 3, 16, 16],
            ("east", True): [0, 0, 13, 3, 16, 29], ("east", False): [0, 0, -13, 3, 16, 3]},
    True: {("south", True): [-3, 0, 0, 3, 16, 9], ("south", False): [13, 0, 0, 19, 16, 9],
           ("west", True): [7, 0, -3, 16, 16, 3], ("west", False): [7, 0, 13, 16, 16, 19],
           ("north", True): [13, 0, 7, 19, 16, 16], ("north", False): [-3, 0, 7, 3, 16, 16],
           ("east", True): [0, 0, 13, 9, 16, 19], ("east", False): [0, 0, -3, 9, 16, 3]},
}


def _door_shapes(folds):
    values = {}
    for facing, hinge, open_, visible in itertools.product(("north", "south", "west", "east"), ("left", "right"),
                                                            ("false", "true"), ("false", "true")):
        if open_ == "true" or visible == "false":
            box = _SLIDE[folds][facing, hinge == "right"]
        else:
            box = _V[facing]
        values[f"{facing},{hinge},{open_},{visible}"] = [[round(v / 16, 6) for v in box]]
    return {"properties": ["facing", "hinge", "open", "visible"], "values": values}


SHAPES = {name: _door_shapes(folds) for name, folds in DOORS.items()}
# `GirderBlock.getShape`: a pole, a beam along x or z, or both and a thicker pole.
_POLE, _BEAM_X, _BEAM_Z = [4, 0, 4, 12, 16, 12], [0, 2, 4, 16, 14, 12], [4, 2, 0, 12, 14, 16]
SHAPES["metal_girder"] = {"properties": ["x", "z"], "values": {
    k: [[round(v / 16, 6) for v in b] for b in boxes] for k, boxes in {
        "false,false": [_POLE], "true,false": [_BEAM_X], "false,true": [_BEAM_Z],
        "true,true": [[3, 0, 3, 13, 16, 13], _BEAM_X, _BEAM_Z]}.items()}}


def _hide_door_models(assets):
    """Open or sliding doors draw no block model (the block entity draws them)."""
    for door in DOORS:
        bs_path = assets / "create" / "blockstates" / f"{door}.json"
        if not bs_path.exists():
            continue
        bs = json.loads(bs_path.read_text())
        model = assets / "create" / "models" / "block" / door / "block_bottom.json"
        textures = json.loads(model.read_text()).get("textures", {}) if model.exists() else {}
        particle = textures.get("particle") or next(iter(textures.values()), "create:block/andesite_casing")
        hidden = f"create:block/{door}/horizon_hidden"
        out = assets / "create" / "models" / "block" / door / "horizon_hidden.json"
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_text(json.dumps({"textures": {"particle": particle}, "elements": []}) + "\n")
        for key in bs.get("variants", {}):
            props = dict(kv.split("=") for kv in key.split(","))
            if props.get("open") == "true" or props.get("visible") == "false":
                bs["variants"][key] = {"model": hidden}
        bs_path.write_text(json.dumps(bs, indent=1) + "\n")


def post_prepare(mod_dir):
    import ct
    assets = mod_dir / "assets"
    ct.write(assets)
    _hide_door_models(assets)
