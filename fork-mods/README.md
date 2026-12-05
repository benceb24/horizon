# Fork mods

WebAssembly mods built against this checkout's mod API (`crates/horizon-mod-api`), so they match this fork's
game with no SDK to fetch. Build one with `cargo horizon-mod build --wasm` in its folder (the tool:
`cargo build -p cargo-horizon-mod`, then `target/debug/cargo-horizon-mod horizon-mod build --wasm`); the
`.hmod` lands in `target/horizon-mod/`. Install it by copying it into the instance's `horizon-mods/` folder,
then turn it on in Options > Mods.

- `zoom/`: Horizon's official Zoom 3.0.3 (MIT), its source from the mirrored registry, rebuilt here.
- `minimap/`: the game's corner map switched on, with the options the built-in extra had.
- `no-prior-work/`: anvil uses add no prior work penalty, so repeated repairs never get "Too Expensive!".
- `crawl/`: press C (rebindable; a setting makes it a hold) to crawl anywhere, as under a trapdoor;
  on the `player_desired_pose` hook. Needs the mod on the server too (single player has it).
- `structure-demo/`: a test of the engine's moving structures (Create's contraptions): `/structdemo spin`
  and `slide` assemble a small floor, move it and put it back.
