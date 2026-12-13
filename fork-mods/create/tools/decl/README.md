# Package declarations

`tools/prepare.py` reads every `*.py` here (files starting with `_` are skipped) and lays them over its
own tables, so a feature package declares its blocks and items without editing `prepare.py`. Each
package owns `decl/<id>.py`. A file may define:

| Name | Type | What it does |
|---|---|---|
| `BLOCKS` | `{name: {...}}` | Merged into the generated `data/create/horizon/block/<name>.json` (nested dicts merge, `None` deletes a key). A name with no Create blockstate is a new block and must give `"template"`; its blockstate and models go in `content/`. |
| `ITEMS` | `{name: {...}}` | The same for `item/<name>.json`. A name Create's lang doesn't list is declared too (template `minecraft:iron_ingot` unless given). It needs an item definition in the carried assets or `content/assets/create/items/`. Blocks' own items go in `BLOCKS`. |
| `SHAPES` | `{name: table}` | Outline shapes, as `shapes.SHAPES` (replaces the base entry). |
| `COLLISION` | `{name: table}` | Collision shapes, as `shapes.COLLISION`. |
| `TAGS` | `{"block"\|"item"\|"fluid"\|"entity_type": {"ns:path": [values]}}` | Added to the tag files (merged across packages). |
| `DEFAULTS` | `{name: {property: value}}` | Default state values, as `DEFAULT_OVERRIDES`. |
| `BLOCK_ENTITIES` | `{name, ...}` | Blocks the package gives a block entity; `prepare.py` fails if one isn't declared. |
| `NO_ITEM` | `{name, ...}` | Blocks without an item of their own. |
| `KEEP_ASSETS` | `[path, ...]` | More paths of the jar to keep (`assets/...` or `data/...`); taken from the port pack's carry, or from the jar unchanged when the carry lacks them. |
| `post_prepare` | `fn(mod_dir)` | Called after the generated files are written, before `content/` is laid over (e.g. P2's connected textures, `tools/ct.py`). |

Two files naming the same block, item, shape or default fail the run: every name has one owner.

Example (`decl/t1.py`):

```python
import shapes  # tools/shapes.py helpers: directional, horizontal, table, ...

BLOCKS = {"track": {"properties": {"hardness": 0.8}}}
SHAPES = {"track": shapes.fixed([[0, 0, 0, 16, 3, 16]])}
TAGS = {"block": {"minecraft:mineable/pickaxe": ["create:track"]}}
BLOCK_ENTITIES = {"track"}
```

After changing a file here, rerun `prepare.py` and rebuild the mod.
