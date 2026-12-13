"""F4: models for the mechanical crafter's connected textures (`CrafterCTBehaviour`).

Create swaps the crafter's face sprites for tiles of `crafter_side_connected` and
`brass_casing_connected` by block-entity data (crafters whose inputs are joined). The port's block
entity draws those tiles over the block (`processing/crafter_ct.rs`), from one model per face
direction holding only the crafter model's faces of that direction that Create shifts:
`brass_casing` on the front and back (`BRASS_CASING`), `crafter_side` elsewhere (`CRAFTER_SIDE`,
`CRAFTER_OTHERSIDE`). `post_prepare` cuts them out of Create's `mechanical_crafter/block.json`
into `models/block/horizon/crafter_ct/<direction>.json`.
"""
import json

# Never drawn: it names the connected sheets, which no Create model does, so the game stitches them.
MODELS = {
    "block/horizon/crafter_ct_sprites": {
        "textures": {"a": "create:block/crafter_side_connected", "b": "create:block/brass_casing_connected"},
        "elements": [{
            "from": [7, 7, 7],
            "to": [9, 9, 9],
            "faces": {"north": {"uv": [0, 0, 2, 2], "texture": "#a"},
                      "south": {"uv": [0, 0, 2, 2], "texture": "#b"}},
        }],
    },
}

# The sprite each face direction's shift starts from (`CTSpriteShiftEntry.getOriginal`), in the
# model's own frame: north is the crafter's front.
ORIGINAL = {"north": "create:block/brass_casing", "south": "create:block/brass_casing",
            "east": "create:block/crafter_side", "west": "create:block/crafter_side",
            "up": "create:block/crafter_side", "down": "create:block/crafter_side"}


def _resolve(textures, ref):
    seen = set()
    while isinstance(ref, str) and ref.startswith("#") and ref not in seen:
        seen.add(ref)
        ref = textures.get(ref[1:], ref)
    if isinstance(ref, str) and ":" not in ref and not ref.startswith("#"):
        ref = "minecraft:" + ref
    return ref


def face_models(block_model):
    """{direction: model} with only the faces of that direction showing its original sprite."""
    textures = block_model.get("textures", {})
    out = {}
    for d, sprite in ORIGINAL.items():
        elements = []
        for el in block_model.get("elements", []):
            face = el.get("faces", {}).get(d)
            if face is None or _resolve(textures, face.get("texture")) != sprite:
                continue
            kept = {k: v for k, v in el.items() if k != "faces"}
            face = {k: v for k, v in face.items() if k != "cullface"}
            kept["faces"] = {d: face}
            elements.append(kept)
        if elements:
            out[d] = {"textures": dict(textures), "elements": elements}
    return out


def write_models(assets):
    src = assets / "create" / "models" / "block" / "mechanical_crafter" / "block.json"
    if not src.exists():
        print("  f4: no mechanical_crafter/block.json, crafter connected textures skipped")
        return
    root = assets / "create" / "models" / "block" / "horizon" / "crafter_ct"
    root.mkdir(parents=True, exist_ok=True)
    for d, model in face_models(json.loads(src.read_text())).items():
        (root / f"{d}.json").write_text(json.dumps(model, indent=1) + "\n")


def post_prepare(mod_dir):
    write_models(mod_dir / "assets")
