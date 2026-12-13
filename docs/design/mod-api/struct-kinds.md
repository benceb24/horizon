# Structs a mod builds and structs a mod receives

Contract for [arismoko/horizon#2862](https://github.com/arismoko/horizon/issues/2862). Every public struct in `horizon-mod-api`
and its vocabulary crate that forms the mod-authoring surface is exactly one of two kinds.

1. **A type a mod builds** (definitions, options, screens, declarations): public fields and `Default`. Write a
   literal with `..Default::default()` at the end, so a field added later never breaks the mod:

   ```rust,ignore
   let screen = Screen { width: 176.0, height: 166.0, ..Screen::default() };
   ```

   Where a field has no neutral value (an identity, such as a registry id), the type has a constructor that takes
   the required fields and leaves the rest at their defaults, and no `Default` that would invent one.
2. **A type a mod only receives** (event payloads, snapshots, contexts such as `HurtSource`, `Victim` or `Hit`):
   `#[non_exhaustive]`. A mod reads its fields but can't build it or match it without `..`. The game builds it
   through its crate's private built mirror and `From`.

The two can't overlap: `#[non_exhaustive]` forbids struct literals outside the crate.

## The check

Run `python tools/mod_api_struct_kinds.py --summary` for counts. Omit
`--summary` to list unclassified structs. The [regression ceiling](../../../tests/test_mod_api_struct_kinds.py)
accepts decreases without a shared edit. It cannot prove each new struct has a kind.

The [scanner](../../../tools/mod_api_struct_kinds.py) cannot expand macros or
build scripts or follow re-exports. It may count unused macro templates.
Only private built-mirror paths and explicitly marked, doc-hidden records
in the listed engine socket files qualify for those exclusions.

The batches go by module. Kind 2 is applied mechanically; which fields of a kind 1 type are required is decided by
hand. Each batch updates the samples and this book in the same PR, with no aliases or shims.
