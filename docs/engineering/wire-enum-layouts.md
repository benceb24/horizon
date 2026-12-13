# Frozen fieldless Wire enum layout pins

The baseline freezes 151 fieldless derives at
`5c6c41f19f64c26231e0e49be505c5e2b1439be9` (native, default features, opt0).
New enums need no pins, even if they share a leaf name. The
[generator](../../tools/generate_wire_enum_goldens.py) checks qualified identities.

When removing a type or its fieldless Wire derive, remove its entries from
the [manifest](../../tools/fixtures/wire_enum_layouts.json) and the
[identity inventory](../../tools/fixtures/wire_enum_baseline_identities.json)
in the same PR. Add its identity to the manifest's `retired_identities`.
Never retire a live derive. The two keyframe animation enums became non-Wire
in arismoko/horizon#2983. The manifest also records compiler-guided path
corrections for EditKey and ProvidedBy (rustc E0603).

There are 148 absolute pins. HookId alone came from generator output among
the 151. Generated provider and host enums carry payloads. HookId grows with
each hook, so its captured hash is historical. Compare its folded layout with
a [runtime reference](../../crates/horizon-mod-vocab/src/wire/mod.rs) over
[this build's names](../../crates/horizon-mod-vocab/build.rs). Keep the names
out of version control and use a test-only black box to avoid another large
compile-time expression.

## Reproduce the original capture

Use the frozen base BEFORE the fold, with the same compiler for the library and
diagnostic. The producer is committed as `tools/capture_wire_enum_layouts.py`.
The following commands are for an explicit developer capture, not CI or the carry
validation. Keep their artifacts together; do not substitute incompatible rlibs.

```sh
mkdir -p target/wire-layout-capture
# The diagnostic flag forces a recorded rustc invocation even with warm outputs.
env -u RUSTC_WRAPPER RUSTC_BOOTSTRAP=1 CARGO_INCREMENTAL=0 \
  cargo rustc --locked -p horizon-mod-vocab --lib -vv -- -Ztime-passes \
  2> target/wire-layout-capture/build.log
env -u RUSTC_WRAPPER RUSTC_BOOTSTRAP=1 cargo rustc --locked \
  -p horizon-mod-vocab --lib -- -Zunpretty=expanded \
  > target/wire-layout-capture/expanded.rs
python3 tools/capture_wire_enum_layouts.py \
  --base 5c6c41f19f64c26231e0e49be505c5e2b1439be9 \
  --build-log target/wire-layout-capture/build.log \
  --expanded target/wire-layout-capture/expanded.rs \
  --output target/wire-layout-capture/pins.json \
  --identities-output target/wire-layout-capture/identities.json
```

Keep the [capture tool](../../tools/capture_wire_enum_layouts.py)'s unsafe
Rust-ABI probe in the private diagnostic directory. Use matching compiled
runtime dependencies, never proc-macro metadata. Inspect the results and
preserve both alias corrections. Changing an old encoding requires independent
contract review before replacing expected values.

## Check after the fold

```sh
mkdir -p target/wire-goldens
env -u RUSTC_WRAPPER RUSTC_BOOTSTRAP=1 cargo rustc --locked \
  -p horizon-mod-vocab --lib -- -Zunpretty=expanded \
  > target/wire-goldens/expanded.rs
python3 tools/generate_wire_enum_goldens.py --expanded target/wire-goldens/expanded.rs --check
cargo test --locked -p horizon-mod-vocab --lib existing_fieldless_enum_layouts_match_baseline
```

Omit `--check` only to regenerate the Rust test from frozen pins. The
wasm-mods fixture job verifies discovery and layouts. It does not run the
capture tool. Expansion emits no rlib, so unset the wrapper to avoid sccache
failure. A new capture needs matching compiled artifacts from that revision.
Bootstrap enables diagnostics only. Production builds are unchanged.

Coverage is native/default-feature affected derives, not inactive target/feature
branches or manual codecs. Explicit unchanged manual exclusions: external
Direction, EquipmentSlot, GameMode, UseAnimation, ConnectionKind, AttachmentWrite;
and local Reduction's deliberate compact-u8 encoding. Payload enums/structs are
outside the const-fold change. Small independent golden-byte/hash tests separately
guard against mechanically captured implementation mistakes.

## Intentional ingredient-shape contract change

Issue arismoko/horizon#3737 adds `Shape::CustomDisplay` at ordinal 3. Compound, intersection and
difference retain ordinals 0, 1 and 2; `ingredient_shape_contract_keeps_existing_tags_and_adds_custom_display_at_three`
checks their literal bytes. The Shape pin records the approved four-variant
contract, independently mixing the literal variant names with the original
FNV layout algorithm. Its original captured hash remains in `baseline_hash`.
The other frozen pins and the identity inventory remain unchanged.

## Intentional explosion-interaction contract change

Issue arismoko/horizon#3929 gives `ExplosionInteraction` vanilla's five values in vanilla's
order: `None` 0, `Block` 1, `Mob` 2, `Tnt` 3 (was 2) and `Trigger` 4, a clean
break with the host call that takes it. `explosion_interactions_cross_in_vanillas_order`
checks their literal bytes. The pin records the five-variant contract,
independently mixing the literal variant names with the original FNV layout
algorithm; the captured hash remains in `baseline_hash`.
