#!/bin/sh
# Cross-builds the Windows x64 game and launcher (cargo-xwin, the static C runtime as the release builds use)
# and refreshes the synced bundle folder: tools/windows_bundle.sh [WASM_STD] [DIR]
# WASM_STD: horizon-wasm-std.wasm (cargo run --locked -p cargo-horizon-mod -- wasm-std PATH); DIR: ~/horizon-sync.
# Builds go through /tmp/horizon-build (shared build slots) when it exists.
set -eu
repo=$(cd "$(dirname "$0")/.." && pwd)
wasm_std=${1:?the path of horizon-wasm-std.wasm}
dir=${2:-$HOME/horizon-sync}
slot=""
[ -x /tmp/horizon-build ] && slot=/tmp/horizon-build
export PATH="$HOME/.cargo/bin:$PATH"
export RUSTFLAGS="-C target-feature=+crt-static"
target=x86_64-pc-windows-msvc
cd "$repo"
$slot cargo xwin build -j 4 --release --locked --target $target \
    -p horizon-official --bin horizon-official -p horizon-client-lib --bin horizon-ctl \
    -p horizon-prepare --bin horizon-prepare -p horizon-server --bin horizon-server
cd launcher
$slot cargo xwin build -j 4 --release --locked --target $target
cd ..
python3 tools/windows_bundle.py --wasm-std "$wasm_std" --dir "$dir" --mods dist/mods
