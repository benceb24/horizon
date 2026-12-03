"""What the prepared data names, and whether it exists: the items, item tags, fluids and fluid tags
a recipe or loot table refers to, resolved against the prepared 26.3 game data (`--resources`) and
the port's own data (`data/`). `prepare.py` keeps only the recipes that resolve; `check_data.py`
reports what doesn't.

Recipes come in two shapes here: vanilla's 26.3 one (ingredients as `"minecraft:stick"` or
`"#c:rods/wooden"`, results `{"id": ...}`) for the crafting types, and Create's 1.21.1 one
(`{"item": ...}`, `{"tag": ...}`, fluids `{"fluid": ..., "amount": ...}`) for its own types, which
the mod reads itself."""

import json
from pathlib import Path

# Keys whose values (strings, lists, maps of them) are ingredients.
INGREDIENT_KEYS = {"key", "ingredients", "ingredient", "input", "material", "base", "addition", "template",
                   "children", "items", "sequence"}
# Keys that never name content.
SKIP_KEYS = {"type", "category", "group", "pattern", "show_notification", "processing_time", "heat_requirement",
             "keep_held_item", "loops", "neoforge:conditions", "components", "count", "chance",
             "material_count", "amount"}


def is_fluid_object(d):
    """A fluid ingredient or result: Create's item results count with `count`, fluids with `amount`."""
    return isinstance(d, dict) and "amount" in d


def recipe_refs(recipe):
    """Every (kind, id) a recipe names: kind is item, item_tag, fluid or fluid_tag."""
    out = []

    def fluid(d):
        for key in ("fluid", "fluids", "id"):
            v = d.get(key)
            if isinstance(v, str):
                out.append(("fluid_tag", v[1:]) if v.startswith("#") else ("fluid", v))
                return
            if isinstance(v, list):
                for x in v:
                    if isinstance(x, str):
                        out.append(("fluid_tag", x[1:]) if x.startswith("#") else ("fluid", x))
                return
        for key in ("tag", "fluid_tag"):
            if isinstance(d.get(key), str):
                out.append(("fluid_tag", d[key]))
                return
        out.append(("fluid", "<unreadable fluid ingredient>"))

    def walk(v, ingredient):
        if isinstance(v, str):
            if ingredient:
                out.append(("item_tag", v[1:]) if v.startswith("#") else ("item", v))
        elif isinstance(v, list):
            for x in v:
                walk(x, ingredient)
        elif isinstance(v, dict):
            if is_fluid_object(v):
                fluid(v)
                return
            for k, x in v.items():
                if k in SKIP_KEYS:
                    continue
                if k in ("item", "id") and isinstance(x, str):
                    out.append(("item", x))
                elif k == "tag" and isinstance(x, str):
                    out.append(("item_tag", x))
                elif k in ("result", "results", "transitional_item"):
                    walk(x, False)
                elif k in INGREDIENT_KEYS:
                    walk(x, True)
                else:
                    walk(x, ingredient)

    walk(recipe, False)
    return out


def loot_refs(table):
    """Every (kind, id) a loot table's entries name."""
    out = []

    def walk(v):
        if isinstance(v, dict):
            kind = str(v.get("type", "")).removeprefix("minecraft:")
            if kind == "item" and isinstance(v.get("name"), str):
                out.append(("item", v["name"]))
            elif kind == "tag" and isinstance(v.get("name"), str):
                out.append(("item_tag", v["name"]))
            for x in v.values():
                walk(x)
        elif isinstance(v, list):
            for x in v:
                walk(x)

    walk(table)
    return out


class Content:
    """The prepared items, fluids and tags."""

    def __init__(self, data, resources):
        self.data = Path(data)
        self.resources = Path(resources)
        self.items = {f"minecraft:{p.stem}" for p in (self.resources / "assets/minecraft/items").glob("*.json")}
        self.items.add("minecraft:air")
        for p in (self.data / "create/horizon/item").glob("*.json"):
            self.items.add(f"create:{p.stem}")
        for p in (self.data / "create/horizon/block").glob("*.json"):
            if json.loads(p.read_text()).get("item", True):
                self.items.add(f"create:{p.stem}")
        self.fluids = {"minecraft:empty", "minecraft:water", "minecraft:lava", "minecraft:flowing_water",
                       "minecraft:flowing_lava"}
        for p in (self.data / "create/horizon/fluid").glob("*.json"):
            decl = json.loads(p.read_text())
            self.fluids.add(f"create:{p.stem}")
            if "world" in decl:
                self.fluids.add(f"create:flowing_{p.stem}")
                if decl["world"].get("bucket"):
                    self.items.add(f"create:{p.stem}_bucket")
        self._cache = {}

    def _tag_files(self, kind, tag):
        ns, path = tag.split(":", 1) if ":" in tag else ("minecraft", tag)
        files = [self.data / ns / "tags" / kind / f"{path}.json"]
        if ns == "minecraft":
            files.append(self.resources / "data/minecraft/tags" / kind / f"{path}.json")
        return [f for f in files if f.exists()]

    def tag_exists(self, kind, tag):
        return bool(self._tag_files(kind, tag))

    def tag_members(self, kind, tag, seen=None):
        """The ids a tag holds, nested tags followed; None for a tag no file defines."""
        key = (kind, tag)
        if key in self._cache:
            return self._cache[key]
        files = self._tag_files(kind, tag)
        if not files:
            return None
        seen = (seen or set()) | {key}
        known = self.items if kind == "item" else self.fluids if kind == "fluid" else None
        out = set()
        for f in files:
            body = json.loads(f.read_text())
            for v in body.get("values", []):
                ident = v["id"] if isinstance(v, dict) else v
                if ident.startswith("#"):
                    if (kind, ident[1:]) in seen:
                        continue
                    out |= self.tag_members(kind, ident[1:], seen) or set()
                elif known is None or ident in known:
                    out.add(ident)
        self._cache[key] = out
        return out

    def problems(self, refs):
        """What of `refs` doesn't resolve: a missing item or fluid, a tag no file defines, an empty tag."""
        bad = []
        for kind, ident in refs:
            if kind == "item" and ident not in self.items:
                bad.append(f"unknown item {ident}")
            elif kind == "fluid" and ident not in self.fluids:
                bad.append(f"unknown fluid {ident}")
            elif kind in ("item_tag", "fluid_tag"):
                members = self.tag_members(kind.split("_")[0], ident)
                if members is None:
                    bad.append(f"undefined {kind.replace('_', ' ')} #{ident}")
                elif not members:
                    bad.append(f"empty {kind.replace('_', ' ')} #{ident}")
        return bad
