"""Block declarations of package Q6 (see prepare.py, "Feature packages' declarations").

Copycat panels and steps (`CopycatPanelBlock`, `CopycatStepBlock`): their state properties, Create's
outlines (`AllShapes.CASING_3PX`, `STEP_BOTTOM`, `STEP_TOP`) and the block entity
(`CopycatBlockEntity`) that keeps the material. Create's blockstates point every state at
`minecraft:air` and its `CopycatModel` draws the material; here the block entity draws it
(`src/decoration/copycat/`), and `post_prepare` gives the hidden block model the copycat base's
particle so breaking it scatters something.

The rose quartz lamp (`RoseQuartzLampBlock`) glows by `powering`, as Create's `lightLevel` says.
"""
import json

import shapes as _s

_COPYCATS = ("copycat_panel", "copycat_step")

BLOCKS = {
    # `CopycatPanelBlock`: FACING (default up) and WATERLOGGED.
    "copycat_panel": {
        "state_properties": {"facing": {"type": "enum", "values": list(_s.DIRECTIONS)}},
        "default_state": {"facing": "up"},
    },
    # `CopycatStepBlock`: HALF (default bottom), HORIZONTAL_FACING (default south), WATERLOGGED.
    "copycat_step": {
        "state_properties": {
            "half": {"type": "enum", "values": ["top", "bottom"]},
            "facing": {"type": "enum", "values": list(_s.HORIZONTAL)},
        },
        "default_state": {"half": "bottom", "facing": "south"},
    },
    "rose_quartz_lamp": {
        "state_light": {"properties": ["powering"], "values": {"true": 15, "false": 0}},
    },
}

_step = {}
for _d, _boxes in _s.horizontal([[0, 0, 8, 16, 8, 16]], "south").items():
    _step[f"bottom,{_d}"] = _boxes
for _d, _boxes in _s.horizontal([[0, 8, 8, 16, 16, 16]], "south").items():
    _step[f"top,{_d}"] = _boxes
_STEP = _s.table("half", _step)
_STEP["properties"].append("facing")

# In the declarations themselves: Create's blockstates name no properties, so `fit_shapes` would drop
# a `SHAPES` entry keyed by them.
BLOCKS["copycat_panel"]["shapes"] = _s.table("facing", _s.directional([[0, 0, 0, 16, 3, 16]]))
BLOCKS["copycat_step"]["shapes"] = _STEP

BLOCK_ENTITIES = set(_COPYCATS)


def post_prepare(mod_dir):
    """Every copycat state draws an empty model with the copycat base's particle."""
    assets = mod_dir / "assets" / "create"
    model = assets / "models" / "block" / "copycat_base" / "horizon_hidden.json"
    model.parent.mkdir(parents=True, exist_ok=True)
    model.write_text(json.dumps({"textures": {"particle": "create:block/copycat_base"}, "elements": []}) + "\n")
    for name in _COPYCATS:
        path = assets / "blockstates" / f"{name}.json"
        path.write_text(json.dumps({"variants": {"": {"model": "create:block/copycat_base/horizon_hidden"}}},
                                   indent=2) + "\n")
