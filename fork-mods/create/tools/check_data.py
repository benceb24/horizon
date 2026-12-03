#!/usr/bin/env python3
"""Check the prepared data (`tools/prepare.py`'s `data/`): every recipe's ingredients and results, and
every loot table's entries, name items, fluids and tags that exist (a tag with at least one member),
and every block with an item drops something. Exits 1 when anything doesn't resolve.

    python3 fork-mods/create/tools/check_data.py [--resources <prepared 26.3 root>] [-v]
"""
import argparse
import json
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import datacheck  # noqa: E402

MOD = HERE.parent
# Blocks whose drops come from the mod's code, not their loot table (Create's is empty too):
# `ClipboardBlock.getDrops`, the mod's `block_drops` hook.
CODE_DROPS = {"clipboard"}
DEFAULT_RESOURCES = MOD.parent.parent / ".local/horizon-client/26.3"


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--resources", type=Path, default=DEFAULT_RESOURCES)
    ap.add_argument("--data", type=Path, default=MOD / "data")
    ap.add_argument("-v", "--verbose", action="store_true", help="also list what passed")
    args = ap.parse_args()
    content = datacheck.Content(args.data, args.resources)
    failed = 0
    recipes = sorted(args.data.glob("*/recipe/**/*.json"))
    for path in recipes:
        bad = content.problems(datacheck.recipe_refs(json.loads(path.read_text())))
        if bad:
            failed += 1
            print(f"recipe {path.relative_to(args.data)}: {'; '.join(sorted(set(bad)))}")
    tables = sorted(args.data.glob("*/loot_table/**/*.json"))
    for path in tables:
        bad = content.problems(datacheck.loot_refs(json.loads(path.read_text())))
        if bad:
            failed += 1
            print(f"loot table {path.relative_to(args.data)}: {'; '.join(sorted(set(bad)))}")
    # Every block with an item drops something (Create's blocks all have a loot table).
    for path in sorted((args.data / "create/horizon/block").glob("*.json")):
        if not json.loads(path.read_text()).get("item", True) or path.stem in CODE_DROPS:
            continue
        table = args.data / "create/loot_table/blocks" / f"{path.stem}.json"
        if not table.exists():
            failed += 1
            print(f"block create:{path.stem}: no loot table")
        elif not json.loads(table.read_text()).get("pools"):
            failed += 1
            print(f"block create:{path.stem}: its loot table has no pools")
    print(f"checked {len(recipes)} recipes, {len(tables)} loot tables: {failed} problems")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
