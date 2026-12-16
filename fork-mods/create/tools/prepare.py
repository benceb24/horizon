#!/usr/bin/env python3
"""Prepare the Create port's resources from the player's own copy of Create.

Create's art (textures, models, sounds, its hand-written blockstates and lang) is All Rights
Reserved, so it is never committed here. This script builds `assets/` and `data/` (both
git-ignored) from the original Create jar the player supplies, the way Horizon prepares
Minecraft's own files from the player's copy:

1. `horizon-port-pack check <jar>` carries the jar's assets and data over to 26.3's formats
   (item definitions, recipe ingredients, loot-table conditions).
2. The carried files the port uses are copied into `assets/` and `data/`.
3. The port's own block and item declarations (`data/create/horizon/`) are written from the rule
   tables below and `shapes.py`: templates by state properties and material, shapes from Create's
   `AllShapes`, render layers from Create's block registrations.
4. `tools/decl/*.py` (one file per feature package) add to the tables: blocks, items, shapes, tags,
   defaults (`load_decls`, below).
5. `content/` (the port's own committed files) is laid over the result.

Usage:
    python3 tools/prepare.py --jar create-1.21.1-6.0.10.jar [--resources <prepared 26.3 root>]
        [--port-pack <horizon-port-pack binary>]

`--resources` (the prepared game data, default `.local/horizon-client/26.3` in the checkout) is
read for the vanilla templates' state properties.
"""

import argparse
import copy
import hashlib
import importlib.util
import json
import re
import os
import shutil
import subprocess
import sys
import tempfile
import zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
MOD = HERE.parent
REPO = MOD.parent.parent
sys.path.insert(0, str(HERE))
import datacheck  # noqa: E402
import shapes  # noqa: E402

CREATE_JAR_SHA512 = (
    "11cc8fc049d2f67f6548c7abfada6b82a3adb5c7ca410a742de04bbca76e03862c518721b88d806f6e6d768a4d68531f"
    "db903a85859b25d1484d550cc7bafd4b"
)
CREATE_JAR = "create-1.21.1-6.0.10.jar"

COLOURS = shapes.COLOURS

# ---------------------------------------------------------------------------------------------
# Which carried files the port keeps.

KEEP_ASSETS = [
    "assets/create/blockstates", "assets/create/models", "assets/create/textures", "assets/create/lang",
    "assets/create/sounds", "assets/create/sounds.json", "assets/create/particles", "assets/create/items",
    "assets/create/equipment", "assets/minecraft/atlases",
    # Ponder's scene structures (`.nbt`), read by the port's ponder (P3). The port pack doesn't carry
    # them: `copy_kept` takes what the carry lacks straight from the jar.
    "assets/create/ponder",
]
KEEP_DATA = [
    "data/create/recipe", "data/create/loot_table", "data/create/tags", "data/create/advancement",
    "data/create/damage_type", "data/minecraft/tags", "data/c/tags",
    # Zinc ore and the striated stones generate through their NeoForge biome modifiers
    # (`neoforge:add_features`, which the game reads). The striated stones' `create:layered_ore`
    # becomes the game's `horizon:layered_ore` (`write_worldgen`).
    "data/create/worldgen", "data/create/neoforge/biome_modifier",
]
# Kept paths the port pack doesn't carry: copied from the jar unchanged.
FROM_JAR = {"assets/create/ponder"}
# Recipe folders of Create's own recipe types: kept as data, read by the port's code.
CREATE_RECIPE_TYPES = [
    "pressing", "mixing", "milling", "crushing", "splashing", "haunting", "compacting", "cutting",
    "deploying", "filling", "emptying", "item_application", "sandpaper_polishing", "mechanical_crafting",
    "sequenced_assembly", "manual_application",
]

# ---------------------------------------------------------------------------------------------
# Block declarations.

# Blocks that are not blocks of their own in the port yet (fluids are declared as fluids later).
SKIP_BLOCKS = {"chocolate", "honey"}

# Blocks with no item of their own (Create registers them without one).
NO_ITEM = {
    "andesite_belt_funnel", "brass_belt_funnel", "belt", "copycat_base", "crushing_wheel_controller",
    "encased_fluid_pipe", "fake_track", "glass_fluid_pipe", "large_bogey", "small_bogey", "lectern_controller",
    "lit_blaze_burner", "mechanical_piston_head", "metal_girder_encased_shaft", "minecart_anchor",
    "powered_shaft", "pulley_magnet", "rope", "steam_whistle_extension", "water_wheel_structure", "copycat_bars",
} | {f"{c}_nixie_tube" for c in COLOURS} | {f"{c}_sail" for c in COLOURS if c != "white"}

# State properties Create's blocks have in code but their blockstate files don't name (an
# invisible block's single variant): `WaterWheelStructuralBlock.FACING` points at the wheel,
# `CrushingWheelControllerBlock.FACING` is the way it crushes.
CODE_PROPERTIES = {
    "water_wheel_structure": {"facing": ["north", "east", "south", "west", "up", "down"]},
    "crushing_wheel_controller": {"facing": ["north", "east", "south", "west", "up", "down"]},
    # `BlazeBurnerBlock`: HorizontalDirectionalBlock with `HEAT_LEVEL` (drawn by its renderer).
    "blaze_burner": {"facing": ["north", "south", "west", "east"],
                     "blaze": ["none", "smouldering", "fading", "kindled", "seething"]},
}

# Blocks whose Java state has `waterlogged` (`ProperWaterloggedBlock` and other
# `SimpleWaterloggedBlock`s adding `WATERLOGGED` in `createBlockStateDefinition`) although their
# blockstate file never names it: every variant draws the same wet or dry.
CODE_WATERLOGGED = {
    "shaft", "powered_shaft", "cogwheel", "large_cogwheel", "depot", "piston_extension_pole",
    "mechanical_piston_head", "fluid_pipe", "glass_fluid_pipe", "mechanical_pump", "metal_girder",
    "metal_girder_encased_shaft", "copycat_panel", "copycat_step", "fake_track", "minecart_anchor",
    "pulley_magnet", "rope", "track_station",
} | {f"{c}_seat" for c in COLOURS}

# What a block's states are drawn from, by its blockstate's property set.
SHAPED_TEMPLATES = [
    # (properties the blockstate names, template, name test)
    ({"type"}, "minecraft:stone_slab", lambda n: n.endswith("_slab")),
    ({"facing", "half", "shape"}, "minecraft:stone_stairs", lambda n: n.endswith("_stairs")),
    ({"east", "north", "south", "up", "west"}, "minecraft:cobblestone_wall", lambda n: n.endswith("_wall")),
    ({"east", "north", "south", "west"}, "minecraft:glass_pane", lambda n: n.endswith("_pane")),
    ({"east", "north", "south", "west"}, "minecraft:iron_bars", lambda n: n.endswith("_bars")),
    ({"facing", "half", "hinge", "open", "visible"}, "minecraft:oak_door", lambda n: n.endswith("_door")),
    ({"facing", "half", "open"}, "minecraft:oak_trapdoor", lambda n: n.endswith("_trapdoor")),
    ({"facing", "waterlogged"}, "minecraft:ladder", lambda n: n.endswith("_ladder")),
    ({"bottom"}, "minecraft:scaffolding", lambda n: n.endswith("_scaffolding")),
    ({"axis"}, "minecraft:quartz_pillar", lambda n: n.endswith("_pillar") or "cardboard_block" in n),
]

# The material a block is made of: (template with no states of its own, sound block).
MATERIALS = {
    "stone": ("minecraft:andesite", None),
    "metal": ("minecraft:iron_block", None),
    "soft_metal": ("minecraft:gold_block", None),
    "copper": ("minecraft:iron_block", "minecraft:copper_block"),
    "netherite": ("minecraft:netherite_block", None),
    "wood": ("minecraft:spruce_planks", "minecraft:stripped_spruce_wood"),
    "glass": ("minecraft:glass", None),
    "wool": ("minecraft:white_wool", None),
    "deepslate": ("minecraft:deepslate_bricks", None),
    "tuff": ("minecraft:tuff", None),
    "calcite": ("minecraft:calcite", None),
    "dripstone": ("minecraft:dripstone_block", None),
    "cardboard": ("minecraft:white_wool", "minecraft:chiseled_bookshelf"),
}

STONES = ["andesite", "asurine", "calcite", "crimsite", "deepslate", "diorite", "dripstone", "granite",
          "limestone", "ochrum", "scorchia", "scoria", "tuff", "veridium"]


def material(name):
    if any(k in name for k in ("window", "framed_glass", "tiled_glass")) and "pane" not in name:
        return "glass"
    if name.endswith("_pane"):
        return "glass"
    if any(name.endswith(s) for s in ("_seat", "_sail", "sail_frame")) or "table_cloth" in name and not any(
            name.startswith(m) for m in ("andesite", "brass", "copper")):
        return "wool"
    if "cardboard" in name or name.endswith("_postbox"):
        return "cardboard" if "cardboard" in name else "wood"
    if "copper" in name or name in ("fluid_tank", "fluid_pipe", "encased_fluid_pipe", "glass_fluid_pipe",
                                    "smart_fluid_pipe", "fluid_valve", "mechanical_pump", "spout",
                                    "item_drain", "hose_pulley", "portable_fluid_interface", "steam_engine",
                                    "steam_whistle", "steam_whistle_extension", "creative_fluid_tank", "copper_backtank"):
        return "copper"
    if "netherite" in name:
        return "netherite"
    if name.startswith("brass") or name in ("brass_block", "rotation_speed_controller", "mechanical_crafter",
                                             "sequenced_gearshift", "stockpile_switch", "content_observer",
                                             "brass_tunnel", "brass_funnel", "smart_chute", "mechanical_arm",
                                             "deployer", "elevator_pulley", "display_link", "stock_link",
                                             "packager", "repackager", "factory_gauge", "redstone_requester"):
        return "soft_metal"
    if name.endswith("_bracket") and name.startswith("wooden"):
        return "wood"
    if name in ("andesite_casing", "brass_casing", "copper_casing", "railway_casing", "shadow_steel_casing",
                "refined_radiance_casing", "andesite_door", "train_door", "train_trapdoor", "item_vault",
                "cart_assembler", "controller_rail", "mechanical_bearing", "windmill_bearing", "clockwork_bearing",
                "rope_pulley", "schematic_table", "lectern_controller", "cuckoo_clock", "mysterious_cuckoo_clock",
                "water_wheel", "large_water_wheel", "water_wheel_structure", "hand_crank", "wooden_bracket",
                "mechanical_harvester", "mechanical_plough", "mechanical_saw", "turntable", "clipboard", "basin",
                "chain_conveyor", "package_frogport"):
        return "wood" if name not in ("basin", "item_vault", "chain_conveyor") else "metal"
    if any(name.endswith(s) for s in ("_block",)) and any(m in name for m in ("zinc", "industrial_iron",
                                                                            "weathered_iron", "andesite_alloy",
                                                                            "experience", "rose_quartz")):
        return "metal"
    if name.endswith("_toolbox") or name.endswith("_valve_handle") or name.endswith("_nixie_tube"):
        return "metal"
    for stone in ("deepslate", "tuff", "calcite", "dripstone"):
        if stone in name:
            return stone
    return "stone"


# Kinetic and machine blocks drawn by their block entity: the chunk mesh leaves their model out.
# Shafts and cogwheels: `BracketedKineticBlockModel` gives the chunk only a bracket; the rest return
# `RenderShape.ENTITYBLOCK_ANIMATED` in Create (`CrushingWheelBlock`, `HandCrankBlock` and the
# valve handles, `LargeWaterWheelBlock`, `TurntableBlock`, `BeltBlock` without a casing,
# `GantryShaftBlock`).
ANIMATED = {"shaft", "cogwheel", "large_cogwheel", "powered_shaft", "crushing_wheel", "hand_crank",
            "large_water_wheel", "turntable", "belt", "copper_valve_handle", "gantry_shaft"} | {
    f"{c}_valve_handle" for c in COLOURS}
# Full blocks Create registers with `noOcclusion` (their block entity draws parts inside, lit by
# the light in the block's own cell, which an occluding block would keep at 0). The fan draws its
# parts with its neighbours' light in Create; here it doesn't occlude either.
NO_OCCLUSION = {"gearbox", "clutch", "gearshift", "crushing_wheel", "mechanical_press", "mechanical_mixer",
                "millstone", "water_wheel", "encased_fan", "andesite_encased_shaft", "brass_encased_shaft",
                "andesite_encased_cogwheel", "brass_encased_cogwheel", "andesite_encased_large_cogwheel",
                "brass_encased_large_cogwheel",
                # Also `noOcclusion` in `AllBlocks`: their models leave the casing open.
                "encased_chain_drive", "adjustable_chain_gearshift", "sequenced_gearshift", "mechanical_crafter",
                "rope_pulley", "hose_pulley", "sticker", "flywheel"}
# `WaterWheelStructuralBlock`: RenderShape.INVISIBLE.
INVISIBLE = {"water_wheel_structure", "crushing_wheel_controller"}

# Blocks whose models need a cut-out layer (Create adds the layer in code: `addLayer`).
CUTOUT = {
    "andesite_bars", "brass_bars", "copper_bars", "andesite_scaffolding", "brass_scaffolding", "copper_scaffolding",
    "andesite_ladder", "brass_ladder", "copper_ladder", "andesite_door", "brass_door", "copper_door",
    "framed_glass_door", "train_door", "framed_glass_trapdoor", "train_trapdoor", "basin", "depot",
    "mechanical_press", "mechanical_mixer", "millstone", "encased_fan", "turntable", "chute", "smart_chute",
    "mechanical_arm", "deployer", "spout", "item_drain", "blaze_burner", "lit_blaze_burner", "cuckoo_clock",
    "mysterious_cuckoo_clock", "sail_frame", "fluid_tank", "creative_fluid_tank", "item_vault", "metal_girder",
    "metal_girder_encased_shaft", "metal_bracket", "wooden_bracket", "hand_crank", "water_wheel",
    "large_water_wheel", "crushing_wheel", "andesite_funnel", "brass_funnel", "andesite_tunnel", "brass_tunnel",
    "weighted_ejector", "mechanical_crafter", "schematicannon", "gantry_carriage", "gantry_shaft",
    "rotation_speed_controller", "stockpile_switch", "content_observer", "nozzle", "mechanical_pump",
    "fluid_pipe", "glass_fluid_pipe", "smart_fluid_pipe", "fluid_valve", "steam_engine", "steam_whistle", "clutch", "gearshift",
    "gearbox", "encased_chain_drive", "adjustable_chain_gearshift", "andesite_encased_shaft",
    "brass_encased_shaft", "andesite_encased_cogwheel", "brass_encased_cogwheel",
    "andesite_encased_large_cogwheel", "brass_encased_large_cogwheel", "flywheel", "speedometer",
    "stressometer", "mechanical_bearing", "windmill_bearing", "clockwork_bearing", "elevator_pulley",
    "rope_pulley", "hose_pulley", "track", "track_station", "track_signal", "track_observer",
    "mechanical_drill", "mechanical_saw", "mechanical_harvester", "mechanical_plough", "mechanical_roller",
    "portable_storage_interface", "portable_fluid_interface", "contraption_controls", "controls",
    "display_link", "display_board", "nixie_tube", "redstone_link", "redstone_contact", "analog_lever",
    "pulse_repeater", "pulse_extender", "pulse_timer", "powered_latch", "powered_toggle_latch",
    "desk_bell", "item_hatch", "package_frogport", "packager", "repackager", "stock_ticker", "stock_link",
    "factory_gauge", "redstone_requester", "chain_conveyor", "placard", "clipboard", "copper_backtank",
    "netherite_backtank", "peculiar_bell", "haunted_bell", "sticker", "piston_extension_pole",
    "mechanical_piston", "sticky_mechanical_piston", "mechanical_piston_head", "cart_assembler", "controller_rail",
    "linear_chassis", "secondary_linear_chassis", "radial_chassis", "creative_motor", "creative_crate",
    "schematic_table", "steam_whistle_extension", "toolbox", "lectern_controller", "minecart_anchor",
    "copycat_panel", "copycat_step", "copycat_bars",
} | {f"{c}_{k}" for c in COLOURS for k in ("seat", "toolbox", "valve_handle", "postbox", "nixie_tube",
                                            "table_cloth", "sail")} | {"copper_valve_handle"}
TRANSLUCENT = set()

# Full blocks that let light and neighbours' faces through.
SOLID_FULL = {
    "andesite_casing", "brass_casing", "copper_casing", "railway_casing", "shadow_steel_casing",
    "refined_radiance_casing", "andesite_alloy_block", "brass_block", "zinc_block", "raw_zinc_block",
    "industrial_iron_block", "weathered_iron_block", "experience_block", "rose_quartz_block", "rose_quartz_tiles",
    "small_rose_quartz_tiles", "zinc_ore", "deepslate_zinc_ore", "rose_quartz_lamp", "item_vault",
    "creative_crate", "gearbox", "clutch", "gearshift", "encased_chain_drive", "adjustable_chain_gearshift",
    "sequenced_gearshift", "andesite_encased_shaft", "brass_encased_shaft", "encased_fan", "mechanical_bearing",
    "windmill_bearing", "clockwork_bearing", "linear_chassis", "secondary_linear_chassis", "radial_chassis",
    "cardboard_block", "bound_cardboard_block", "mechanical_crafter", "deployer", "portable_storage_interface",
    "portable_fluid_interface", "crushing_wheel", "sticker",
}
FULL_DECOR_PREFIXES = ("cut_", "polished_cut_", "small_", "layered_")


def is_decor_stone(name):
    if name in STONES or name in ("limestone", "scoria", "scorchia"):
        return True
    return name.startswith(FULL_DECOR_PREFIXES) and not any(
        name.endswith(s) for s in ("_slab", "_stairs", "_wall"))


ORE_TEMPLATES = {"zinc_ore": "minecraft:iron_ore", "deepslate_zinc_ore": "minecraft:deepslate_iron_ore"}
SPECIAL_TEMPLATES = {
    # Copper shingles and tiles keep their own look; they don't weather in the port.
    "rose_quartz_lamp": "minecraft:redstone_lamp",
    "andesite_table_cloth": "minecraft:white_carpet",
    "brass_table_cloth": "minecraft:white_carpet",
    "copper_table_cloth": "minecraft:white_carpet",
    **{f"{c}_table_cloth": "minecraft:white_carpet" for c in COLOURS},
}

# Default values of declared properties (the first value otherwise).
PREFERRED_DEFAULTS = {"facing": "north", "axis": "y", "horizontal_axis": "z", "axis_along_first": "true",
                      "powered": "false", "waterlogged": "false", "part": "single", "shape": "straight",
                      "flame_type": "none", "type": "default", "state": "retracted", "size": "small",
                      "casing": "false", "slope": "horizontal", "attachment": "floor", "face": "floor",
                      "bottom": "true", "top": "true"}

# Defaults Create gives particular blocks.
DEFAULT_OVERRIDES = {"basin": {"facing": "down"}, "chute": {"facing": "down", "shape": "normal"},
                     "smart_chute": {"facing": "down"},
                     # `PulleyBlock`'s `HORIZONTAL_AXIS` ("axis", x or z): x first.
                     "rope_pulley": {"axis": "x"}, "hose_pulley": {"axis": "x"},
                     # `FluidPipeBlock` (a `PipeBlock`) registers no default: every side's first value, true.
                     "fluid_pipe": {d: "true" for d in ("north", "south", "east", "west", "up", "down")},
                     # `FluidTankBlock` registers `SHAPE` WINDOW.
                     "fluid_tank": {"shape": "window"}, "creative_fluid_tank": {"shape": "window"},
                     # `BeltFunnelBlock` registers `SHAPE` RETRACTED.
                     "andesite_belt_funnel": {"shape": "retracted"}, "brass_belt_funnel": {"shape": "retracted"},
                     # `ChainDriveBlock` registers `PART` NONE.
                     "encased_chain_drive": {"part": "none"}, "adjustable_chain_gearshift": {"part": "none"},
                     # `CartAssemblerBlock` registers `RAIL_TYPE` POWERED_RAIL.
                     "cart_assembler": {"rail_type": "powered_rail"},
                     # `TrackBlock` registers `SHAPE` ZO (straight along z), `turn` (`HAS_BE`) false; the
                     # first listed value would be `ae`, an ascending piece.
                     "track": {"shape": "zo"}}

# The complete value lists of enum properties a blockstate may list only part of.
KNOWN_ENUMS = {
    "facing": ["down", "up", "north", "south", "west", "east"],
    "axis": ["x", "y", "z"],
}


def blockstate_properties(path):
    d = json.loads(path.read_text())
    props = {}

    def add(k, v):
        for part in str(v).lower().split("|"):
            props.setdefault(k, [])
            if part not in props[k]:
                props[k].append(part)

    if "variants" in d:
        for key in d["variants"]:
            if not key:
                continue
            for kv in key.split(","):
                k, v = kv.split("=")
                add(k, v)
    else:
        def walk(when):
            if not isinstance(when, dict):
                return
            for k, v in when.items():
                if k in ("OR", "AND"):
                    for c in v:
                        walk(c)
                else:
                    add(k, v)

        for part in d.get("multipart", []):
            walk(part.get("when", {}))
    out = {}
    for k, vs in props.items():
        if set(vs) <= {"true", "false"}:
            out[k] = ["false", "true"]
        elif k in KNOWN_ENUMS and set(vs) <= set(KNOWN_ENUMS[k]):
            # Horizontal-only facings stay horizontal.
            if k == "facing" and not ({"up", "down"} & set(vs)):
                out[k] = ["north", "south", "west", "east"]
            else:
                out[k] = KNOWN_ENUMS[k]
        else:
            out[k] = vs
    return out


def template_properties(resources):
    facts = json.loads((resources / "facts.json").read_text())
    props = {}
    for entry in facts["states"]:
        block = entry[0]
        state = entry[4] if len(entry) > 4 and isinstance(entry[4], dict) else {}
        for k, v in state.get("properties", {}).items():
            props.setdefault(block, {}).setdefault(k, set()).add(v)
        props.setdefault(block, {})
    return props


def choose_template(name, bs_props):
    names = set(bs_props)
    for want, template, test in SHAPED_TEMPLATES:
        if test(name) and want <= names | {"waterlogged"}:
            return template
    if name in ORE_TEMPLATES:
        return ORE_TEMPLATES[name]
    if name in SPECIAL_TEMPLATES:
        return SPECIAL_TEMPLATES[name]
    return MATERIALS[material(name)][0]


def fit_shapes(table, bs_props, own):
    """Keep a shape table's rows for the values the block has; the rest fall back to a full cube."""
    keyed = table.get("properties", [])
    if not keyed:
        return table
    if len(keyed) != 1:
        return table if all(p in bs_props or p in own for p in keyed) else None
    prop = keyed[0]
    values = bs_props.get(prop) or sorted(own.get(prop, ()))
    if not values:
        return None
    rows = {k: v for k, v in table["values"].items() if k in values}
    out = {"properties": keyed, "values": rows}
    if set(rows) != set(values):
        out["default"] = table.get("default", [[0, 0, 0, 1, 1, 1]])
    return out


# Blocks Create registers with `requiresCorrectToolForDrops` (in `AllBlocks`, the sliding doors and
# `palettesIronBlock` of `BuilderTransformers`); the palette stones and copper blocks copy a vanilla
# block that requires it (`initialProperties(() -> Blocks.X)`). Everything else, Create's machines
# above all, drops by hand (`SharedProperties`), whatever the port's vanilla template does.
REQUIRES_TOOL = {
    "zinc_ore", "deepslate_zinc_ore", "raw_zinc_block", "zinc_block", "andesite_alloy_block", "brass_block",
    "experience_block", "rose_quartz_block", "rose_quartz_tiles", "small_rose_quartz_tiles",
    "andesite_table_cloth", "brass_table_cloth", "copper_table_cloth", "industrial_iron_block",
    "weathered_iron_block", "andesite_door", "brass_door", "copper_door", "train_door", "framed_glass_door",
}


def requires_tool(name):
    base = name
    for suffix in ("_slab", "_stairs", "_wall"):
        base = base.removesuffix(suffix)
    return (name in REQUIRES_TOOL or is_decor_stone(base)
            or ("copper" in name and name.endswith(("_shingles", "_tiles", "_shingle_slab", "_shingle_stairs",
                                                     "_tile_slab", "_tile_stairs"))))


# `HORIZONTAL_AXIS` blocks: their `axis` is x or z.
HORIZONTAL_AXIS = {"item_vault", "andesite_tunnel", "brass_tunnel", "rotation_speed_controller",
                   "sequenced_gearshift", "metal_girder_encased_shaft", "cardboard_block", "bound_cardboard_block",
                   "redstone_requester", "small_bogey", "large_bogey"}


def vanilla_tag(resources, name, seen=None):
    """The blocks of a vanilla block tag in the prepared resources, nested tags followed."""
    seen = seen if seen is not None else set()
    path = resources / "data" / "minecraft" / "tags" / "block" / f"{name}.json"
    if name in seen or not path.exists():
        return set()
    seen.add(name)
    out = set()
    for v in json.loads(path.read_text()).get("values", []):
        v = v if isinstance(v, str) else v.get("id", "")
        if v.startswith("#"):
            out |= vanilla_tag(resources, v[1:].split(":", 1)[-1], seen)
        else:
            out.add(v if ":" in v else f"minecraft:{v}")
    return out


def blocks_motion(decl, motion_templates):
    """`BlockStateBase.blocksMotion` (`isSolid`, `calculateSolid`) for the block's default shape: a
    full cube when the port declares no shape (then its template decides), else the shape's bounds
    averaging at least 0.7291666 a side or a full block high. The game's fluid currents
    (`#minecraft:blocks_fluid_flow`) and heightmaps read it: a Create block outside it lets water
    beside it flow as if into air (a water wheel's flow then cancels out)."""
    shapes_ = decl.get("collision_shapes") or decl.get("shapes")
    if not shapes_:
        return decl["template"] in motion_templates
    boxes = shapes_.get("default") or next(iter(shapes_.get("values", {}).values()), [])
    if not boxes:
        return False
    lo = [min(b[i] for b in boxes) for i in range(3)]
    hi = [max(b[i + 3] for b in boxes) for i in range(3)]
    size = [h - l for l, h in zip(lo, hi)]
    return sum(size) / 3 >= 0.7291666666666666 or size[1] >= 1.0


def write_tag(data, namespace, name, values):
    """Add `values` to a block tag file in `data` (kept: `replace` false, earlier values stay)."""
    path = data / namespace / "tags" / "block" / f"{name}.json"
    old = json.loads(path.read_text()).get("values", []) if path.exists() else []
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps({"replace": False, "values": old + [v for v in values if v not in old]},
                               indent=1) + "\n")


def block_declaration(name, bs_props, tprops, info):
    template = choose_template(name, bs_props)
    own = tprops.get(template)
    if own is None:
        raise SystemExit(f"{name}: template {template} is not in the prepared data")
    decl = {"template": template}
    if template == "minecraft:scaffolding":
        # The engine's scaffolding collision rule is keyed to the vanilla block; without this
        # flag a metal scaffolding has no collision shape and every placement is "obstructed".
        decl["scaffolding_collision"] = True
    props = {}
    if info:
        if "hardness" in info:
            props["hardness"] = info["hardness"]
        if "blast_resistance" in info:
            props["explosion_resistance"] = info["blast_resistance"]
    props["requires_tool"] = requires_tool(name)
    mat = material(name)
    sound = MATERIALS[mat][1]
    if template in ("minecraft:stone_slab", "minecraft:stone_stairs", "minecraft:cobblestone_wall",
                    "minecraft:quartz_pillar", "minecraft:iron_bars", "minecraft:oak_door",
                    "minecraft:oak_trapdoor", "minecraft:ladder", "minecraft:scaffolding", "minecraft:glass_pane",
                    "minecraft:white_carpet"):
        sound = sound or (MATERIALS[mat][0] if mat not in ("stone",) else None)
    if sound and sound != template:
        props["sounds"] = sound
    if name in ANIMATED:
        props["render_shape"] = "ENTITYBLOCK_ANIMATED"
    if name in INVISIBLE:
        props["render_shape"] = "INVISIBLE"
    shaped = shapes.SHAPES.get(name)
    full = (name in SOLID_FULL or is_decor_stone(name) or template.startswith("minecraft:stone_")
            or template in ("minecraft:cobblestone_wall", "minecraft:glass_pane", "minecraft:iron_bars",
                            "minecraft:oak_door", "minecraft:oak_trapdoor", "minecraft:ladder",
                            "minecraft:scaffolding", "minecraft:quartz_pillar", "minecraft:white_carpet",
                            "minecraft:glass", "minecraft:redstone_lamp", "minecraft:iron_ore",
                            "minecraft:deepslate_iron_ore")
            or name.endswith(("_shingles", "_tiles")) or mat == "glass")
    if not full or name in NO_OCCLUSION:
        props["occludes"] = False
    if props:
        decl["properties"] = props
    declared = {}
    defaults = {}
    for k, values in bs_props.items():
        if k in own:
            continue
        declared[k] = {"type": "boolean"} if values == ["false", "true"] else {"type": "enum", "values": values}
        want = DEFAULT_OVERRIDES.get(name, {}).get(k) or PREFERRED_DEFAULTS.get(k)
        if want in values:
            defaults[k] = want
        elif values == ["false", "true"]:
            defaults[k] = "false"
        else:
            defaults[k] = values[0]
    if declared:
        decl["state_properties"] = declared
        decl["default_state"] = defaults
    if shaped:
        shaped = fit_shapes(shaped, bs_props, own)
        if shaped:
            decl["shapes"] = shaped
    coll = shapes.COLLISION.get(name)
    if coll and "shapes" in decl:
        coll = fit_shapes(coll, bs_props, own)
        if coll:
            decl["collision_shapes"] = coll
    if name in NO_ITEM:
        decl["item"] = False
    return decl


# ---------------------------------------------------------------------------------------------
# Item declarations.

ITEM_TEMPLATES = {
    "bar_of_chocolate": "minecraft:cookie", "sweet_roll": "minecraft:bread", "honeyed_apple": "minecraft:apple",
    "chocolate_glazed_berries": "minecraft:sweet_berries", "builders_tea": "minecraft:honey_bottle",
    "cardboard_sword": "minecraft:wooden_sword",
    "cardboard_helmet": "minecraft:leather_helmet", "cardboard_chestplate": "minecraft:leather_chestplate",
    "cardboard_leggings": "minecraft:leather_leggings", "cardboard_boots": "minecraft:leather_boots",
    # `AllArmorMaterials.COPPER` (2, 4, 3, 1 armour) is 26.3's copper armour; the netherite gear is
    # vanilla netherite's material.
    "copper_diving_helmet": "minecraft:copper_helmet", "copper_diving_boots": "minecraft:copper_boots",
    "netherite_diving_helmet": "minecraft:netherite_helmet", "netherite_diving_boots": "minecraft:netherite_boots",
    "copper_backtank": "minecraft:copper_chestplate", "netherite_backtank": "minecraft:netherite_chestplate",
    "tree_fertilizer": "minecraft:bone_meal",
}
# `AllItems` `stacksTo(1)` (goggles, wrench, linked controller, wand of symmetry, shopping list, the
# schematics), `ZapperItem` (worldshaper) and the items with durability. Schedules, filters, clipboards,
# blueprints and the contraption carts stack to 64 in Create.
ONE_STACK = {"wrench", "goggles", "extendo_grip", "potato_cannon", "handheld_worldshaper", "wand_of_symmetry",
             "linked_controller", "super_glue", "sand_paper", "red_sand_paper", "shopping_list",
             "empty_schematic", "schematic", "schematic_and_quill", "package", "rare_package"}
# The buckets come with the world fluids (`FLUIDS` below): the game makes `<fluid>_bucket`.
NOT_ITEMS = {"copper_backtank_placeable", "netherite_backtank_placeable", "chocolate_bucket",
             "honey_bucket"}
# Blocks whose item is an item of its own (`BacktankItem`: a chestplate that places the block when used
# on one, as `copper_backtank_placeable` does in Create): the block declares no item of its own and
# names the wearable one (`block_item`), the item names the block.
ITEM_OVER_BLOCK = {"copper_backtank", "netherite_backtank"}
# `PackageStyles.STYLES`, registered by `AllItems` with no lang key of their own: every package item is
# named by `PackageItem.getDescriptionId` ("item.create.package", "item.create.rare_package"), stacks to 1
# (`BuilderTransformers.packageItem`) and is in `create:packages`.
PACKAGE_ITEMS = ([f"cardboard_package_{w}x{h}" for w, h in ((12, 12), (10, 12), (10, 8), (12, 10))]
                 + [f"rare_{n}_package" for n in ("creeper", "darcy", "evan", "jinx", "kryppers", "simi",
                                                   "starlotte", "thunder", "up", "vector")])

# Create's fluids (`AllFluids`). Chocolate and honey exist in the world: `levelDecreasePerBlock(2)`,
# `tickRate(25)`, `slopeFindDistance(3)`, a bucket each. Tea and potions are `VirtualFluid`s, only tanks
# hold them. Milk is NeoForge's (`NeoForgeMod.enableMilkFluid`), which Horizon has no fluid for: the port
# declares `create:milk` for tanks and puts it in `c:milk`, the tag Create's recipes ask for. Their
# textures are pre-coloured: no tint (`SolidRenderedPlaceableFluidType` colours only the fog).
WORLD_FLUID = {"tick_delay": 25, "drop_off": 2, "slope_find_distance": 3, "source_conversion": False,
               "bucket": True}
FLUIDS = {
    "chocolate": {"sprite": "create:fluid/chocolate_still", "world": WORLD_FLUID},
    "honey": {"sprite": "create:fluid/honey_still", "world": WORLD_FLUID},
    "tea": {"sprite": "create:fluid/tea_still"},
    "potion": {"sprite": "create:fluid/potion_still"},
    "milk": {"sprite": "create:fluid/milk_still"},
}


def write_fluids(data, assets):
    """The fluids' declarations, `c:milk`, and Create's fluid textures in the block atlas (Create
    stitches them through NeoForge's fluid models; a sprite here must be on the atlas)."""
    out = data / "create" / "horizon" / "fluid"
    out.mkdir(parents=True, exist_ok=True)
    for name, decl in FLUIDS.items():
        (out / f"{name}.json").write_text(json.dumps(decl, indent=1) + "\n")
    milk = data / "c" / "tags" / "fluid" / "milk.json"
    milk.parent.mkdir(parents=True, exist_ok=True)
    milk.write_text(json.dumps({"replace": False, "values": ["create:milk"]}, indent=1) + "\n")
    atlas = assets / "minecraft" / "atlases" / "blocks.json"
    blocks = json.loads(atlas.read_text())
    source = {"type": "directory", "source": "fluid", "prefix": "fluid/"}
    if source not in blocks["sources"]:
        blocks["sources"].append(source)
    atlas.write_text(json.dumps(blocks, indent=1) + "\n")


# ---------------------------------------------------------------------------------------------
# Create's `RuntimeDataGenerator`: the cutting recipes of every wood (log -> stripped log, logs ->
# planks, planks -> stairs, slabs...) and the washing of concrete powder, which Create makes when
# the game starts from the item registry. Ported to run over the game's items here.

STRIPPED_PREFIX = re.compile(r"(\w*)??stripped_(\w*)(_log|_wood|_stem|_hyphae|_block|(?<!_)wood)()$")
STRIPPED_SUFFIX = re.compile(r"(\w*)(_log|_wood|_stem|_hyphae|_block|(?<!_)wood)(\w*)_stripped(\w*)")
NON_STRIPPED = re.compile(r"^(?!stripped_)([a-z_]+)(_log|_wood|_stem|_hyphae|(?<!bioshroom)_block)(([a-z_]+)(?<!_stripped))?$")
COLOURS_CONCRETE = None


def runtime_recipes(data, items):
    """`RuntimeDataGenerator.insertIntoPack` over `items` (`namespace:path` ids, registry order)."""
    known = set(items)
    out = {}
    tags = {}

    def recipe(kind, rid, ingredient, result, count=1, duration=None):
        body = {"type": f"create:{kind}", "ingredients": [ingredient],
                "results": [{"id": result, "count": count} if count != 1 else {"id": result}]}
        if duration:
            body["processing_time"] = duration
        out[f"{kind}/runtime_generated/compat/{rid}"] = body

    def wood(inp, outp, amount=1):
        if outp in known:
            ns, path = inp.split(":")
            recipe("cutting", f"{ns}/{path}_to_{outp.split(':')[1]}", {"item": inp}, outp, amount, 50)

    for item in items:
        ns, path = item.split(":")
        m = STRIPPED_PREFIX.search(path)
        found = m is not None
        stripped_in_prefix = found
        if not found:
            m = STRIPPED_SUFFIX.search(path)
            found = m is not None
        no_stripped = False
        if not found and f"{ns}:stripped_{path}" not in known and f"{ns}:{path}_stripped" not in known:
            m = NON_STRIPPED.search(path)
            found = m is not None
            no_stripped = True
        if found:
            prefix = m.group(1) or "" if stripped_in_prefix else ""
            suffix = (m.group(3) or "") + (m.group(4) or "") if not stripped_in_prefix and not no_stripped else ""
            kind = m.group(3 if stripped_in_prefix else 2)
            name = m.group(2 if stripped_in_prefix else 1)
            base = f"{ns}:{name}" + ("wood" if kind == "wood" else "")
            non_stripped = f"{ns}:{prefix}{name}{kind}{suffix}"
            planks = base + "_planks"
            count = 3 if "block" in kind else 6
            if not no_stripped:
                if non_stripped in known:
                    wood(non_stripped, item)
                wood(item, planks, count)
            elif planks in known:
                tag = f"create:runtime_generated/compat/{ns}/{base.split(':')[1]}"
                tags.setdefault(tag, []).append(item)
                if planks in known:
                    recipe("cutting", f"{ns}/tag_runtime_generated/compat/{ns}/{base.split(':')[1]}_to_{planks.split(':')[1]}",
                           {"tag": tag}, planks, count, 50)
            if "_wood" not in path and "_hyphae" not in path and planks in known:
                for suffix_, amount in (("_stairs", 1), ("_slab", 2), ("_fence", 1), ("_fence_gate", 1), ("_door", 1),
                                        ("_trapdoor", 1), ("_pressure_plate", 1), ("_button", 1), ("_sign", 1)):
                    wood(planks, base + suffix_, amount)
        # `washingRecipes`: concrete powder washes into concrete.
        if path.endswith("_concrete_powder") and f"{ns}:{path[:-len('_powder')]}" in known:
            concrete = f"{ns}:{path[:-len('_powder')]}"
            recipe("splashing", f"{ns}/{path}_to_{concrete.split(':')[1]}", {"item": item}, concrete)
    for rel, body in out.items():
        f = data / "create" / "recipe" / (rel + ".json")
        f.parent.mkdir(parents=True, exist_ok=True)
        f.write_text(json.dumps(body, indent=1) + "\n")
    for tag, values in tags.items():
        ns, path = tag.split(":")
        f = data / ns / "tags" / "item" / (path + ".json")
        f.parent.mkdir(parents=True, exist_ok=True)
        f.write_text(json.dumps({"replace": False, "values": values}, indent=1) + "\n")
    print(f"generated {len(out)} runtime recipes")


def known_fluids():
    """Every fluid registry name the declarations make: a world fluid's flowing form too."""
    names = set()
    for name, decl in FLUIDS.items():
        names.add(f"create:{name}")
        if "world" in decl:
            names.add(f"create:flowing_{name}")
    return names
# Items that are also blocks' items are declared by the block (item: true).


# What Create's item classes give an item beyond its template: `SandPaperItem` (durability 8), super glue (99),
# goggles worn on the head (`GogglesItem`, equippable), the empty blaze burner placing the burner
# without a blaze (`BlazeBurnerBlockItem`; the mod's placement rule reads the item).
ITEM_EXTRA = {
    "sand_paper": {"components": {"minecraft:max_damage": 8, "minecraft:damage": 0}},
    "red_sand_paper": {"components": {"minecraft:max_damage": 8, "minecraft:damage": 0}},
    # `AllItems.SUPER_GLUE`: `durability(99)`.
    "super_glue": {"components": {"minecraft:max_damage": 99, "minecraft:damage": 0}},
    "goggles": {"components": {"minecraft:equippable": {"slot": "head", "equip_sound": "minecraft:item.armor.equip_gold"}}},
    "empty_blaze_burner": {"block": "create:blaze_burner"},
}
# Create's armour textures (`textures/models/armor/<layer>_layer_<n>.png`, n 2 for leggings) as 26.3
# equipment assets, and the items wearing them.
EQUIPMENT = {"copper_diving": "copper_diving", "netherite_diving": "netherite_diving", "cardboard": "cardboard"}
EQUIP_SOUNDS = {"copper_diving": "create:copper_armor_equip", "netherite_diving": "minecraft:item.armor.equip_netherite",
                "cardboard": "minecraft:item.armor.equip_leather"}
WORN = {
    "copper_diving_helmet": ("head", "copper_diving"), "copper_backtank": ("chest", "copper_diving"),
    "copper_diving_boots": ("feet", "copper_diving"), "netherite_diving_helmet": ("head", "netherite_diving"),
    "netherite_backtank": ("chest", "netherite_diving"), "netherite_diving_boots": ("feet", "netherite_diving"),
    "cardboard_helmet": ("head", "cardboard"), "cardboard_chestplate": ("chest", "cardboard"),
    "cardboard_leggings": ("legs", "cardboard"), "cardboard_boots": ("feet", "cardboard"),
}


def write_equipment(assets):
    """`assets/create/equipment/<asset>.json` and its textures, from Create's armour layers."""
    out = {}
    for asset, layer in EQUIPMENT.items():
        layers = {}
        for n, kind in ((1, "humanoid"), (2, "humanoid_leggings")):
            src = assets / "create" / "textures" / "models" / "armor" / f"{layer}_layer_{n}.png"
            if not src.exists():
                continue
            dst = assets / "create" / "textures" / "entity" / "equipment" / kind / f"{asset}.png"
            dst.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(src, dst)
            layers[kind] = [{"texture": f"create:{asset}"}]
        if layers:
            path = assets / "create" / "equipment" / f"{asset}.json"
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(json.dumps({"layers": layers}, indent=1) + "\n")
            out[asset] = True
    return out


def item_declaration(name, equipment=()):
    decl = {"template": ITEM_TEMPLATES.get(name, "minecraft:iron_ingot")}
    if name in ONE_STACK or name in PACKAGE_ITEMS:
        decl["max_stack_size"] = 1
    if name in PACKAGE_ITEMS:
        key = "item.create.rare_package" if name.startswith("rare_") else "item.create.package"
        decl["components"] = {"minecraft:item_name": {"translate": key}}
    decl.update(json.loads(json.dumps(ITEM_EXTRA.get(name, {}))))
    if name in ITEM_OVER_BLOCK:
        decl["block"] = f"create:{name}"
    if name in WORN and WORN[name][1] in equipment:
        slot, asset = WORN[name]
        decl.setdefault("components", {})["minecraft:equippable"] = {
            "slot": slot, "asset_id": f"create:{asset}", "equip_sound": EQUIP_SOUNDS[asset]}
    return decl


# ---------------------------------------------------------------------------------------------
# NeoForge's convention tags Create's recipes use, with their vanilla members (`c:` is not vanilla's).

DYES = COLOURS
WOODS = ["oak", "spruce", "birch", "jungle", "acacia", "dark_oak", "mangrove", "cherry", "pale_oak"]
CONVENTION_ITEM_TAGS = {
    "ingots/copper": ["minecraft:copper_ingot"], "ingots/iron": ["minecraft:iron_ingot"],
    "ingots/gold": ["minecraft:gold_ingot"], "ingots/netherite": ["minecraft:netherite_ingot"],
    "nuggets/iron": ["minecraft:iron_nugget"], "nuggets/gold": ["minecraft:gold_nugget"],
    "nuggets/copper": ["minecraft:copper_nugget"],
    "rods/wooden": ["minecraft:stick"], "gunpowders": ["minecraft:gunpowder"],
    "glass_blocks": ["minecraft:glass", "#c:glass_blocks/colorless", "minecraft:tinted_glass"]
    + [f"minecraft:{c}_stained_glass" for c in DYES],
    "glass_blocks/colorless": ["minecraft:glass"],
    "glass_panes": ["#c:glass_panes/colorless"] + [f"minecraft:{c}_stained_glass_pane" for c in DYES],
    "glass_panes/colorless": ["minecraft:glass_pane"],
    "barrels": ["#c:barrels/wooden"], "barrels/wooden": ["minecraft:barrel"],
    "stones": ["minecraft:stone", "minecraft:andesite", "minecraft:diorite", "minecraft:granite", "minecraft:tuff",
               "minecraft:deepslate"],
    "cobblestones": ["minecraft:cobblestone", "minecraft:cobbled_deepslate", "minecraft:mossy_cobblestone"],
    "slimeballs": ["minecraft:slime_ball"], "strings": ["minecraft:string"], "leathers": ["minecraft:leather"],
    "eggs": ["minecraft:egg"], "netherracks": ["minecraft:netherrack"], "feathers": ["minecraft:feather"],
    "chests/wooden": ["minecraft:chest", "minecraft:trapped_chest"],
    "storage_blocks/iron": ["minecraft:iron_block"], "storage_blocks/copper": ["minecraft:copper_block"],
    "storage_blocks/gold": ["minecraft:gold_block"], "obsidians": ["minecraft:obsidian"],
    "storage_blocks/raw_iron": ["minecraft:raw_iron_block"], "storage_blocks/raw_copper": ["minecraft:raw_copper_block"],
    "storage_blocks/raw_gold": ["minecraft:raw_gold_block"],
    "storage_blocks": ["#c:storage_blocks/iron", "#c:storage_blocks/copper", "#c:storage_blocks/gold",
                       "#c:storage_blocks/raw_iron", "#c:storage_blocks/raw_copper", "#c:storage_blocks/raw_gold"],
    "gems/lapis": ["minecraft:lapis_lazuli"],
    "gems/diamond": ["minecraft:diamond"], "gems/emerald": ["minecraft:emerald"], "gems/quartz": ["minecraft:quartz"],
    "gems/amethyst": ["minecraft:amethyst_shard"], "dusts/redstone": ["minecraft:redstone"],
    "dusts/glowstone": ["minecraft:glowstone_dust"], "raw_materials/iron": ["minecraft:raw_iron"],
    "raw_materials/gold": ["minecraft:raw_gold"], "raw_materials/copper": ["minecraft:raw_copper"],
    "sands": ["#c:sands/colorless", "#c:sands/red"], "gravels": ["minecraft:gravel"],
    "crops/wheat": ["minecraft:wheat"], "seeds/wheat": ["minecraft:wheat_seeds"],
    "ender_pearls": ["minecraft:ender_pearl"], "bones": ["minecraft:bone"], "rods/blaze": ["minecraft:blaze_rod"],
    **{f"dyes/{c}": [f"minecraft:{c}_dye"] for c in DYES},
    "dyes": [f"#c:dyes/{c}" for c in DYES],
    # NeoForge's `c:stripped_logs` and `c:stripped_woods`: logs and stems; woods and hyphae.
    "stripped_logs": [f"minecraft:stripped_{w}_log" for w in WOODS]
    + ["minecraft:stripped_crimson_stem", "minecraft:stripped_warped_stem", "minecraft:stripped_bamboo_block"],
    "stripped_woods": [f"minecraft:stripped_{w}_wood" for w in WOODS]
    + ["minecraft:stripped_crimson_hyphae", "minecraft:stripped_warped_hyphae"],
    "sands/colorless": ["minecraft:sand"], "sands/red": ["minecraft:red_sand"],
}


def write_convention_tags(data, vanilla_blocks):
    """Add the vanilla members to the convention tags, keeping the entries Create adds to them. A tag
    whose vanilla members are blocks (`vanilla_blocks`, the game's block registry) is a block tag
    too, as NeoForge's are: the decision depends on the registry only, so every run writes the same
    files (it once guessed from the names, and stripped logs and woods lost their block tags)."""
    block_tags = set()
    changed = True
    while changed:
        changed = False
        for name, values in CONVENTION_ITEM_TAGS.items():
            if name in block_tags:
                continue
            if all((v[3:] in block_tags) if v.startswith("#c:") else v in vanilla_blocks for v in values):
                block_tags.add(name)
                changed = True
    for name, values in sorted(CONVENTION_ITEM_TAGS.items()):
        for kind in ("item", "block"):
            if kind == "block" and name not in block_tags:
                continue
            path = data / "c" / "tags" / kind / f"{name}.json"
            entries = json.loads(path.read_text()).get("values", []) if path.exists() else []
            for v in values:
                if v not in entries:
                    entries.append(v)
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(json.dumps({"replace": False, "values": entries}, indent=1) + "\n")


def write_placement_table(data):
    """`gen/placement.rs`: the blocks whose facing or axis the port declares (no vanilla template
    places them), for the generic placement Part."""
    rows = []
    for path in sorted((data / "create" / "horizon" / "block").glob("*.json")):
        decl = json.loads(path.read_text())
        props = decl.get("state_properties", {})
        keys = [k for k in ("facing", "axis", "horizontal_axis", "face") if k in props]
        if not keys:
            continue
        facing = props.get("facing", {}).get("values", [])
        kind = "none"
        if "facing" in props:
            kind = "facing6" if "up" in facing else "facing4"
        elif "axis" in props:
            kind = "axis"
        elif "horizontal_axis" in props:
            kind = "horizontal_axis"
        rows.append(f'    ("{path.stem}", Placement::{kind.title().replace("_", "")}),')
    gen = MOD / "src"
    gen.mkdir(exist_ok=True)
    (gen / "gen_placement.rs").write_text(
        "// Generated by tools/prepare.py: the Create blocks with a facing or axis of their own.\n"
        "pub const DECLARED: &[(&str, Placement)] = &[\n" + "\n".join(rows) + "\n];\n")


# ---------------------------------------------------------------------------------------------
# Creative tabs (`AllCreativeModeTabs.RegistrateDisplayItemsGenerator`): the base tab lists Create's flat
# items, then its blocks, then its items drawn in 3D, each in registration order
# (`tools/create_order.json`, read from Create's classes), less the exclusions; items shown only in
# search stay out of the tab.

TAB_EXCLUDED = {
    "incomplete_precision_mechanism", "incomplete_reinforced_sheet", "incomplete_track", "chromatic_compound",
    "shadow_steel", "refined_radiance", "copper_backtank_placeable", "netherite_backtank_placeable",
    "minecart_contraption", "furnace_minecart_contraption", "chest_minecart_contraption", "schematic",
    "shopping_list", "andesite_encased_shaft", "brass_encased_shaft", "andesite_encased_cogwheel",
    "brass_encased_cogwheel", "andesite_encased_large_cogwheel", "brass_encased_large_cogwheel",
    "mysterious_cuckoo_clock", "elevator_contact", "shadow_steel_casing", "refined_radiance_casing",
    # `TagDependentIngredientItem.shouldHide`: no ore of these metals in the game.
    "crushed_raw_osmium", "crushed_raw_platinum", "crushed_raw_silver", "crushed_raw_tin", "crushed_raw_lead",
    "crushed_raw_quicksilver", "crushed_raw_aluminum", "crushed_raw_uranium", "crushed_raw_nickel",
}
TAB_SEARCH_ONLY = ({"blaze_cake_base"} | {f"{c}_valve_handle" for c in COLOURS}
                   | {f"{c}_seat" for c in COLOURS if c != "red"} | {f"{c}_table_cloth" for c in COLOURS if c != "red"}
                   | {f"{c}_postbox" for c in COLOURS if c != "white"}
                   | {f"{c}_toolbox" for c in COLOURS if c != "brown"})
# (item, anchor, before?): `makeOrderings`.
TAB_ORDERINGS = [("empty_blaze_burner", "blaze_burner", True), ("schedule", "track_station", True),
                 ("vertical_gearbox", "gearbox", False)]
# `AllCreativeModeTabs`: the standard packages each go right after the packager (so the last of
# `PackageStyles.STANDARD_BOXES` ends up first); the rare ones are left out (`RARE_BOXES`).
TAB_ORDERINGS += [(n, "packager", False) for n in PACKAGE_ITEMS if not n.startswith("rare_")]
TAB_EXCLUDED |= {n for n in PACKAGE_ITEMS if n.startswith("rare_")}


def gui_3d(assets, item):
    """`BakedModel.isGui3d` of an item's model: its `gui_light` (from the model or a parent) is `side`,
    the default; `item/generated` and `item/handheld` are `front`."""
    path = assets / "create" / "items" / f"{item}.json"
    if not path.exists():
        return True
    model = None

    def find(v):
        nonlocal model
        if model is None and isinstance(v, dict):
            if isinstance(v.get("model"), str):
                model = v["model"]
                return
            for x in v.values():
                find(x)
        elif model is None and isinstance(v, list):
            for x in v:
                find(x)

    find(json.loads(path.read_text()))
    for _ in range(16):
        if model is None:
            return True
        ns, rel = model.split(":", 1) if ":" in model else ("minecraft", model)
        if ns == "minecraft" and rel in ("item/generated", "item/handheld", "item/handheld_rod"):
            return False
        f = assets / ns / "models" / f"{rel}.json"
        if not f.exists():
            return ns != "minecraft" or not rel.startswith("item/")
        body = json.loads(f.read_text())
        if "gui_light" in body:
            return body["gui_light"] == "side"
        model = body.get("parent")
    return True


def write_creative_tabs(data, assets, declared_blocks, declared_items):
    order = json.loads((HERE / "create_order.json").read_text())
    blocks = set(declared_blocks) - NO_ITEM - ITEM_OVER_BLOCK
    items = set(declared_items) | {f"{n}_bucket" for n, d in FLUIDS.items() if "world" in d}
    shown = lambda n: n not in TAB_EXCLUDED and n not in TAB_SEARCH_ONLY  # noqa: E731
    registered = [n for n in order["items"] if n in items] + [f"{n}_bucket" for n in order["fluids"]
                                                              if f"{n}_bucket" in items]
    registered += sorted(items - set(registered))
    flat = [n for n in registered if shown(n) and not gui_3d(assets, n)]
    solid = [n for n in registered if shown(n) and gui_3d(assets, n)]
    base_blocks = [n for n in order["base_blocks"] if n in blocks and shown(n)]
    palette = [n for n in order["palette_blocks"] if n in blocks and shown(n)]
    missing = blocks - set(order["base_blocks"]) - set(order["palette_blocks"])
    base_blocks += sorted(n for n in missing if shown(n))
    base = flat + base_blocks + solid
    for item, anchor, before in TAB_ORDERINGS:
        if anchor in base and item in base:
            base.remove(item)
            i = base.index(anchor)
            base.insert(i if before else i + 1, item)
    tabs = data / "create" / "horizon" / "creative_tab"
    tabs.mkdir(parents=True, exist_ok=True)
    (tabs / "base.json").write_text(json.dumps(
        {"title": "itemGroup.create.base", "icon": "create:cogwheel", "items": [f"create:{n}" for n in base]},
        indent=1) + "\n")
    (tabs / "palettes.json").write_text(json.dumps(
        {"title": "itemGroup.create.palettes", "icon": "create:ornate_iron_window",
         "items": [f"create:{n}" for n in palette]}, indent=1) + "\n")


# ---------------------------------------------------------------------------------------------
# Worldgen.

def write_worldgen(data, resources):
    """Zinc ore takes 26.3's iron ore targets (26.3 splits stone from deepslate by height,
    `height_specific_ore_replaceables`) with Create's vein size; the striated stones' layered ore is
    the game's `horizon:layered_ore` (the same configuration); `create:config_filter` (Create's
    config switch) becomes vanilla's biome filter."""
    features = data / "create" / "worldgen" / "feature"
    iron = json.loads((resources / "data/minecraft/worldgen/feature/ore_iron.json").read_text())
    zinc = json.loads(json.dumps(iron).replace("minecraft:deepslate_iron_ore", "create:deepslate_zinc_ore")
                      .replace("minecraft:iron_ore", "create:zinc_ore"))
    zinc["size"] = 12
    (features / "zinc_ore.json").write_text(json.dumps(zinc, indent=1) + "\n")
    for path in sorted(features.glob("*.json")):
        feature = json.loads(path.read_text())
        if feature.get("type") == "create:layered_ore":
            feature["type"] = "horizon:layered_ore"
            path.write_text(json.dumps(feature, indent=1) + "\n")
    for placed in sorted((data / "create" / "worldgen" / "placed_feature").glob("*.json")):
        feature = json.loads(placed.read_text())
        for modifier in feature.get("placement", []):
            if modifier.get("type") == "create:config_filter":
                modifier.clear()
                modifier["type"] = "minecraft:biome"
        placed.write_text(json.dumps(feature, indent=1) + "\n")


# ---------------------------------------------------------------------------------------------
# Recipes.

def write_special_recipes(data):
    """`create:toolbox_dyeing` (`ToolboxDyeingRecipe`: a toolbox and a dye make that colour's toolbox,
    keeping its contents) as 26.3's transmute recipes, one per colour, as vanilla dyes shulker
    boxes. `create:item_copying` has no data form: it stays out (`filter_recipes`)."""
    folder = data / "create" / "recipe" / "crafting" / "curiosities"
    (folder / "toolbox_dyeing.json").unlink(missing_ok=True)
    for c in COLOURS:
        (folder / f"toolbox_dyeing_{c}.json").write_text(json.dumps({
            "type": "minecraft:crafting_transmute", "category": "misc", "group": "create:toolbox_dyeing",
            "input": "#create:toolboxes", "material": f"#c:dyes/{c}", "result": {"id": f"create:{c}_toolbox"},
        }, indent=1) + "\n")


# Vanilla tags 26.3 renamed since 1.21.1.
RENAMED_TAGS = {"minecraft:convertable_to_mud": "minecraft:convertible_to_mud"}


def upgrade_recipe(body, resources):
    """26.3 names for what Create's 1.21.1 recipes name. `neoforge:block_tag` (an item whose block is
    in a block tag) becomes the list of the tag's blocks' items, which the mod reads as any of them."""
    def walk(v):
        if isinstance(v, dict):
            if v.get("type") == "neoforge:block_tag":
                tag = RENAMED_TAGS.get(v["tag"], v["tag"])
                return [{"item": b} for b in sorted(vanilla_tag(resources, tag.split(":", 1)[1]))]
            if isinstance(v.get("tag"), str):
                v["tag"] = RENAMED_TAGS.get(v["tag"], v["tag"])
            return {k: walk(x) for k, x in v.items()}
        if isinstance(v, list):
            return [walk(x) for x in v]
        return v
    return walk(body)


def filter_recipes(data, resources):
    """Leave out the recipes the port can't use: a type nobody reads (Create's special crafting
    types), or an item, fluid or tag that doesn't exist (other mods' metals; the game refuses a
    recipe over one missing ingredient, and an empty tag never matches). `check_data.py` reports
    the same problems on the result."""
    content = datacheck.Content(data, resources)
    root = data / "create" / "recipe"
    dropped = []
    for path in sorted(root.rglob("*.json")):
        text = path.read_text()
        body = upgrade_recipe(json.loads(text), resources)
        kind = body.get("type", "")
        if kind.startswith("minecraft:") or kind.removeprefix("create:") in CREATE_RECIPE_TYPES:
            why = sorted(set(content.problems(datacheck.recipe_refs(body))))
        else:
            why = [f"type {kind}: no handler"]
        if why:
            path.unlink()
            dropped.append((str(path.relative_to(root)), why))
        elif json.dumps(body) != json.dumps(json.loads(text)):
            path.write_text(json.dumps(body, indent=1) + "\n")
    def other_mods(why):
        """Every problem is another mod's item or a convention tag only other mods fill."""
        return all(w.split()[-1].split(":")[0].lstrip("#") not in ("minecraft", "create")
                   for w in why if not w.startswith("type"))
    compat = [d for d in dropped if not d[1][0].startswith("type") and other_mods(d[1])]
    print(f"left out {len(dropped)} recipes ({len(compat)} for other mods' materials)")
    for rel, why in dropped:
        if (rel, why) not in compat:
            print(f"  {rel}: {'; '.join(why)}")


def prune_tags(data, known_blocks, known_items):
    """Leave out tag entries naming Create content the port doesn't have yet (its fluids, its
    contraption entities) and references to convention tags nobody defines: vanilla refuses a
    whole tag over one missing entry."""
    pruned = 0
    for path in data.glob("*/tags/**/*.json"):
        kind = path.relative_to(data).parts[2]
        tag = json.loads(path.read_text())
        keep = []
        for v in tag.get("values", []):
            ident = v["id"] if isinstance(v, dict) else v
            if isinstance(v, dict) and not v.get("required", True):
                keep.append(v)
                continue
            if ident.startswith("#"):
                ns, rest = ident[1:].split(":", 1)
                if ns in ("c", "create") and not (data / ns / "tags" / kind / f"{rest}.json").exists():
                    pruned += 1
                    continue
            elif ident.startswith("create:"):
                ok = ((kind == "block" and ident in known_blocks) or (kind == "item" and ident in known_items)
                      or (kind == "fluid" and ident in known_fluids()))
                if not ok:
                    pruned += 1
                    continue
            keep.append(v)
        tag["values"] = keep
        path.write_text(json.dumps(tag, indent=1) + "\n")
    print(f"left out {pruned} tag entries")


# ---------------------------------------------------------------------------------------------


def sha512(path):
    h = hashlib.sha512()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def copy_tree(src_root, rel, dst_root):
    src = src_root / rel
    if not src.exists():
        return 0
    n = 0
    if src.is_file():
        (dst_root / rel).parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(src, dst_root / rel)
        return 1
    for path in src.rglob("*"):
        if path.is_file():
            out = dst_root / path.relative_to(src_root)
            out.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(path, out)
            n += 1
    return n


def set_render_type(assets, blockstate, layer):
    """Give the models a blockstate names the render layer Create sets for the block in code."""
    d = json.loads(blockstate.read_text())
    models = set()

    def note(v):
        for m in (v if isinstance(v, list) else [v]):
            if isinstance(m, dict) and "model" in m:
                models.add(m["model"])

    for v in d.get("variants", {}).values():
        note(v)
    for part in d.get("multipart", []):
        note(part.get("apply"))
    for model in models:
        ns, path = model.split(":", 1) if ":" in model else ("minecraft", model)
        if ns != "create":
            continue
        f = assets / "create" / "models" / f"{path}.json"
        if not f.exists():
            continue
        m = json.loads(f.read_text())
        if "render_type" not in m:
            m["render_type"] = f"minecraft:{layer}"
            f.write_text(json.dumps(m, indent=1))


# The water wheels in their default material (`WaterWheelBlockEntity.material`: spruce planks):
# `WaterWheelRenderer.generateModel` swaps the oak textures the OBJ models name for the material's.
WHEEL_MATERIALS = {
    "block/water_wheel/wheel_spruce": "create:block/water_wheel/wheel",
    "block/large_water_wheel/block_spruce": "create:block/large_water_wheel/block",
    "block/large_water_wheel/block_extension_spruce": "create:block/large_water_wheel/block_extension",
}



def hide_bare_obj_objects(assets):
    """OBJ models: objects whose faces name no material (Create's `Bounding` helper boxes, many
    blocks across) are hidden through the model's `visibility`. NeoForge's loader skips such faces;
    the engine bakes them as missing-texture quads (ENGINE_REQUESTS: C2)."""
    for f in sorted((assets / "create" / "models").rglob("*.json")):
        try:
            model = json.loads(f.read_text())
        except ValueError:
            continue
        if model.get("loader") != "neoforge:obj" or ":" not in model.get("model", ""):
            continue
        ns, rel = model["model"].split(":", 1)
        obj = assets / ns / rel
        if not obj.exists():
            continue
        bare, dressed = set(), set()
        current, material = "", ""
        for line in obj.read_text(errors="replace").splitlines():
            words = line.split()
            if not words:
                continue
            if words[0] in ("o", "g"):
                current = words[1] if len(words) > 1 else ""
            elif words[0] == "usemtl":
                material = words[1] if len(words) > 1 else ""
            elif words[0] == "f":
                (dressed if material else bare).add(current)
        hide = sorted(bare - dressed)
        if not hide:
            continue
        visibility = model.setdefault("visibility", {})
        for name in hide:
            visibility.setdefault(name, False)
        f.write_text(json.dumps(model, indent=1) + "\n")

def write_wheel_models(assets):
    for path, parent in WHEEL_MATERIALS.items():
        out = assets / "create" / "models" / f"{path}.json"
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_text(json.dumps({
            "parent": parent,
            "textures": {"log": "block/spruce_log", "log_top": "block/spruce_log_top",
                         "planks": "block/spruce_planks", "particle": "block/spruce_planks"},
        }, indent=1) + "\n")


# ---------------------------------------------------------------------------------------------
# Feature packages' declarations: `tools/decl/<package>.py`, one file per package, so packages add
# blocks and items without editing this file. Each file may define any of:
#
#   BLOCKS          {name: {...}}       merged into the generated `data/create/horizon/block/<name>.json`
#                                       (nested dicts merge, a None value deletes the key); a name with no
#                                       Create blockstate is a new block and must give "template".
#   ITEMS           {name: {...}}       the same for `item/<name>.json`; a name Create's lang doesn't list
#                                       is declared too (template `minecraft:iron_ingot` unless given).
#   SHAPES          {name: table}       outline shape tables, as `shapes.SHAPES` (replace the base entry).
#   COLLISION       {name: table}       collision shape tables, as `shapes.COLLISION`.
#   TAGS            {"block"|"item"|"fluid": {"ns:path": [values]}}   added to the tag files.
#   DEFAULTS        {name: {property: value}}   default state values, as `DEFAULT_OVERRIDES`.
#   BLOCK_ENTITIES  {name, ...}         blocks the package gives a block entity (checked to be declared).
#   NO_ITEM         {name, ...}         blocks without an item of their own, as `NO_ITEM`.
#   KEEP_ASSETS     [path, ...]         more carried paths to keep, as `KEEP_ASSETS` (`data/...` works too).
#   MODELS          {path: model}       port-made models written to `assets/create/models/<path>.json`.
#
# Two packages naming the same block, item, shape or default is an error (each name has one owner);
# tag values and the sets merge.

DECL_DIR = HERE / "decl"
DECL_DICTS = ("BLOCKS", "ITEMS", "SHAPES", "COLLISION", "DEFAULTS", "MODELS")
DECL_SETS = ("BLOCK_ENTITIES", "NO_ITEM")


def load_decls(folder=DECL_DIR):
    """Every `tools/decl/*.py` merged: {key: value} with the keys above."""
    out = {k: {} for k in DECL_DICTS} | {k: set() for k in DECL_SETS} | {"TAGS": {}, "KEEP_ASSETS": [], "POST": []}
    owner = {}
    for path in sorted(folder.glob("*.py")) if folder.exists() else ():
        if path.name.startswith("_"):
            continue
        spec = importlib.util.spec_from_file_location(f"create_decl_{path.stem}", path)
        mod = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(mod)
        for key in DECL_DICTS:
            for name, value in getattr(mod, key, {}).items():
                if (key, name) in owner:
                    raise SystemExit(f"decl: {key}[{name!r}] is declared by both {owner[key, name]} and {path.name}")
                owner[key, name] = path.name
                out[key][name] = value
        for key in DECL_SETS:
            out[key] |= set(getattr(mod, key, ()))
        for kind, tags in getattr(mod, "TAGS", {}).items():
            if kind not in ("block", "item", "fluid", "entity_type"):
                raise SystemExit(f"decl: {path.name}: TAGS kind {kind!r} (block, item, fluid or entity_type)")
            for tag, values in tags.items():
                have = out["TAGS"].setdefault(kind, {}).setdefault(tag, [])
                have += [v for v in values if v not in have]
        out["KEEP_ASSETS"] += [k for k in getattr(mod, "KEEP_ASSETS", ()) if k not in out["KEEP_ASSETS"]]
        if hasattr(mod, "post_prepare"):
            out["POST"].append(mod.post_prepare)  # post_prepare(mod_dir): after everything but content/
    return out


def merge_decl(base, extra):
    """`extra` laid over `base` (nested dicts merge, None deletes): a new dict."""
    out = copy.deepcopy(base)
    for k, v in extra.items():
        if v is None:
            out.pop(k, None)
        elif isinstance(v, dict) and isinstance(out.get(k), dict):
            out[k] = merge_decl(out[k], v)
        else:
            out[k] = copy.deepcopy(v)
    return out


def apply_decl_tables(decls):
    """The packages' shapes, defaults and item-less blocks into the base tables, before declaring."""
    shapes.SHAPES.update(decls["SHAPES"])
    shapes.COLLISION.update(decls["COLLISION"])
    for name, props in decls["DEFAULTS"].items():
        DEFAULT_OVERRIDES[name] = {**DEFAULT_OVERRIDES.get(name, {}), **props}
    NO_ITEM.update(decls["NO_ITEM"])


def write_decl_tags(data, tags):
    for kind, by_tag in tags.items():
        for tag, values in by_tag.items():
            ns, rel = tag.lstrip("#").split(":", 1)
            path = data / ns / "tags" / kind / f"{rel}.json"
            old = json.loads(path.read_text()).get("values", []) if path.exists() else []
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(json.dumps({"replace": False, "values": old + [v for v in values if v not in old]},
                                       indent=1) + "\n")


def copy_kept(carry, jar, rels, dst):
    """Copy the kept paths from the carried tree; a path the carry lacks comes from the jar as is."""
    n = 0
    names = None
    for rel in rels:
        got = copy_tree(carry, rel, dst)
        if got == 0:
            if names is None:
                with zipfile.ZipFile(jar) as z:
                    names = z.namelist()
            with zipfile.ZipFile(jar) as z:
                for name in names:
                    if (name == rel or name.startswith(rel.rstrip("/") + "/")) and not name.endswith("/"):
                        out = dst / name
                        out.parent.mkdir(parents=True, exist_ok=True)
                        out.write_bytes(z.read(name))
                        got += 1
        n += got
    return n


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--jar", required=True, type=Path, help=f"the original {CREATE_JAR}")
    ap.add_argument("--resources", type=Path, default=REPO / ".local/horizon-client/26.3")
    ap.add_argument("--port-pack", type=Path, default=REPO / "target/debug/horizon-port-pack")
    ap.add_argument("--block-info", type=Path,
                    help="create-adapted's data/create/.wiki/block_info (MIT): hardness and blast resistance")
    ap.add_argument("--allow-other-jar", action="store_true", help="skip the jar's SHA-512 check")
    args = ap.parse_args()

    if not args.allow_other_jar and sha512(args.jar) != CREATE_JAR_SHA512:
        raise SystemExit(f"{args.jar} is not {CREATE_JAR} (SHA-512 differs); pass --allow-other-jar to try anyway")
    if not (args.resources / "facts.json").exists():
        raise SystemExit(f"{args.resources} has no facts.json: pass the prepared 26.3 resources with --resources")
    if not args.port_pack.exists():
        raise SystemExit(f"{args.port_pack} is missing: cargo build -p horizon-port-pack-cli")
    decls = load_decls()
    apply_decl_tables(decls)

    with tempfile.TemporaryDirectory(prefix="create-carry-") as tmp:
        tmp = Path(tmp)
        subprocess.run([str(args.port_pack), "check", str(args.jar), str(tmp / "out")], check=True,
                       stdout=subprocess.DEVNULL)
        carry = tmp / "out" / "carry"
        for top in ("assets", "data"):
            shutil.rmtree(MOD / top, ignore_errors=True)
        n = 0
        for rel in KEEP_ASSETS + KEEP_DATA:
            n += copy_tree(carry, rel, MOD) if rel not in FROM_JAR else 0
        # What the carry doesn't hold (ponder's structures, packages' own paths): from the jar as is.
        n += copy_kept(carry, args.jar, sorted(FROM_JAR) + decls["KEEP_ASSETS"], MOD)
        # The recipes of blocks the port pack found no template for (it leaves them `outside`):
        # the port declares those blocks itself. Carried to 26.3's shape all the same.
        n += copy_tree(tmp / "out" / "outside", "data/create/recipe", MOD)
        print(f"carried {n} files")

    assets = MOD / "assets"
    data = MOD / "data"
    tprops = template_properties(args.resources)
    info_dir = args.block_info
    blockstates = sorted((assets / "create" / "blockstates").glob("*.json"))
    write_wheel_models(assets)
    hide_bare_obj_objects(assets)
    for path, model in decls["MODELS"].items():
        model_file = assets / "create" / "models" / f"{path}.json"
        model_file.parent.mkdir(parents=True, exist_ok=True)
        model_file.write_text(json.dumps(model, indent=1) + "\n")
    out_blocks = data / "create" / "horizon" / "block"
    out_blocks.mkdir(parents=True, exist_ok=True)
    declared_blocks = []
    motion = []
    motion_templates = vanilla_tag(args.resources, "blocks_motion")
    for bs in blockstates:
        name = bs.stem
        if name in SKIP_BLOCKS:
            bs.unlink()
            continue
        info = None
        if info_dir and (info_dir / f"{name}.json").exists():
            info = json.loads((info_dir / f"{name}.json").read_text())
        bs_props = blockstate_properties(bs)
        for k, values in CODE_PROPERTIES.get(name, {}).items():
            bs_props.setdefault(k, values)
        if name in CODE_WATERLOGGED:
            bs_props.setdefault("waterlogged", ["false", "true"])
        if name in HORIZONTAL_AXIS:
            # `HORIZONTAL_AXIS`: x or z only (`KNOWN_ENUMS` would add y, which has no model).
            bs_props["axis"] = ["x", "z"]
        decl = block_declaration(name, bs_props, tprops, info)
        if name in decls["BLOCKS"]:
            decl = merge_decl(decl, decls["BLOCKS"][name])
        if blocks_motion(decl, motion_templates):
            motion.append(f"create:{name}")
        (out_blocks / f"{name}.json").write_text(json.dumps(decl, indent=1) + "\n")
        declared_blocks.append(name)
        if name in CUTOUT:
            set_render_type(assets, bs, "cutout_mipped" if name not in TRANSLUCENT else "translucent")
    # Packages' blocks Create has no blockstate for (their models and blockstates come from content/).
    for name in sorted(set(decls["BLOCKS"]) - set(declared_blocks) - SKIP_BLOCKS):
        base = {"item": False} if name in NO_ITEM else {}
        if name in shapes.SHAPES:
            base["shapes"] = shapes.SHAPES[name]
            if name in shapes.COLLISION:
                base["collision_shapes"] = shapes.COLLISION[name]
        decl = merge_decl(base, decls["BLOCKS"][name])
        if "template" not in decl:
            raise SystemExit(f"decl: block {name} has no Create blockstate: give it a \"template\"")
        if blocks_motion(decl, motion_templates):
            motion.append(f"create:{name}")
        (out_blocks / f"{name}.json").write_text(json.dumps(decl, indent=1) + "\n")
        declared_blocks.append(name)
    missing = sorted(set(decls["BLOCK_ENTITIES"]) - set(declared_blocks))
    if missing:
        raise SystemExit(f"decl: BLOCK_ENTITIES names blocks nobody declares: {missing}")
    write_tag(data, "minecraft", "blocks_motion", motion)

    # Items: Create's own (lang `item.create.*`), less those the blocks declare.
    lang = json.loads((assets / "create" / "lang" / "en_us.json").read_text())
    items = sorted({k[len("item.create."):] for k in lang if k.startswith("item.create.") and k.count(".") == 2}
                   | set(PACKAGE_ITEMS) | set(decls["ITEMS"]))
    clash = sorted(n for n in decls["ITEMS"] if n in declared_blocks and n not in ITEM_OVER_BLOCK)
    if clash:
        raise SystemExit(f"decl: ITEMS names blocks' own items (give them in BLOCKS instead): {clash}")
    out_items = data / "create" / "horizon" / "item"
    out_items.mkdir(parents=True, exist_ok=True)
    declared_items = []
    equipment = write_equipment(assets)
    for name in items:
        if (name in declared_blocks and name not in ITEM_OVER_BLOCK) or name in NOT_ITEMS:
            continue
        if not ((assets / "create" / "items" / f"{name}.json").exists()
                or (MOD / "content" / "assets" / "create" / "items" / f"{name}.json").exists()):
            print(f"  item {name}: no item definition, left out")
            continue
        decl = item_declaration(name, equipment)
        if name in decls["ITEMS"]:
            decl = merge_decl(decl, decls["ITEMS"][name])
        (out_items / f"{name}.json").write_text(json.dumps(decl, indent=1) + "\n")
        declared_items.append(name)
    for name in ITEM_OVER_BLOCK:
        path = out_blocks / f"{name}.json"
        decl = json.loads(path.read_text())
        decl["item"] = False
        decl["block_item"] = f"create:{name}"  # pick-block and `asItem`: the wearable item
        path.write_text(json.dumps(decl, indent=1) + "\n")

    # Item definitions for blocks without one, and none for blocks without items.
    for name in declared_blocks:
        if name in NO_ITEM:
            (assets / "create" / "items" / f"{name}.json").unlink(missing_ok=True)

    known = ({f"create:{n}" for n in declared_items}
             | {f"create:{n}" for n in declared_blocks if n not in NO_ITEM and n not in ITEM_OVER_BLOCK}
             | {f"create:{n}_bucket" for n, d in FLUIDS.items() if "world" in d})
    print(f"declared {len(declared_blocks)} blocks, {len(declared_items)} items")

    write_creative_tabs(data, assets, declared_blocks, declared_items)
    write_worldgen(data, args.resources)
    vanilla_blocks = {entry[0] for entry in json.loads((args.resources / "facts.json").read_text())["states"]}
    write_convention_tags(data, vanilla_blocks)
    vanilla_items = sorted(f"minecraft:{p.stem}" for p in (args.resources / "assets/minecraft/items").glob("*.json"))
    runtime_recipes(data, vanilla_items + sorted(known))
    write_fluids(data, assets)
    write_placement_table(data)
    write_decl_tags(data, decls["TAGS"])
    prune_tags(data, known_blocks={f"create:{n}" for n in declared_blocks}, known_items=known)
    write_special_recipes(data)
    filter_recipes(data, args.resources)

    for post in decls["POST"]:
        post(MOD)

    # The port's own files over everything.
    content = MOD / "content"
    if content.exists():
        for path in content.rglob("*"):
            if path.is_file():
                out = MOD / path.relative_to(content)
                out.parent.mkdir(parents=True, exist_ok=True)
                shutil.copy2(path, out)
    print("prepared assets/ and data/")


if __name__ == "__main__":
    main()
