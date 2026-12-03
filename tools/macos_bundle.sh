#!/bin/sh
# Cross-builds the Apple Silicon macOS game and launcher on Linux and refreshes the synced bundle
# folder: tools/macos_bundle.sh [WASM_STD] [DIR]
# WASM_STD: horizon-wasm-std.wasm (cargo run --locked -p cargo-horizon-mod -- wasm-std PATH); DIR: ~/horizon-sync-mac.
# MODS: the folder of .hmod files to ship (default dist/mods).
# Needs: rustup target aarch64-apple-darwin; LLVM's clang and ld64.lld (/usr/lib/llvm-19); a macOS SDK
# in ~/.local/opt/macos-sdk (MACOS_SDK names another; the tarballs of github.com/joseluisq/macosx-sdks);
# rcodesign (apple-codesign) on the PATH. ~/.cargo/bin/aarch64-apple-darwin-clang{,++} wrap clang
# with the target, the SDK and lld. Builds go through /tmp/horizon-build (shared build slots) when it exists.
set -eu
repo=$(cd "$(dirname "$0")/.." && pwd)
wasm_std=${1:?the path of horizon-wasm-std.wasm}
dir=${2:-$HOME/horizon-sync-mac}
slot=""
[ -x /tmp/horizon-build ] && slot=/tmp/horizon-build
export PATH="$HOME/.cargo/bin:$PATH"
target=aarch64-apple-darwin
export SDKROOT=${MACOS_SDK:-$(ls -d "$HOME"/.local/opt/macos-sdk/MacOSX*.sdk | sort -V | tail -n 1)}
[ -d "$SDKROOT/usr/lib" ] || { echo "no macOS SDK at $SDKROOT" >&2; exit 1; }
export MACOSX_DEPLOYMENT_TARGET=11.0
export CARGO_TARGET_AARCH64_APPLE_DARWIN_LINKER=aarch64-apple-darwin-clang
export CC_aarch64_apple_darwin=aarch64-apple-darwin-clang
export CXX_aarch64_apple_darwin=aarch64-apple-darwin-clang++
export AR_aarch64_apple_darwin=/usr/lib/llvm-19/bin/llvm-ar
export BINDGEN_EXTRA_CLANG_ARGS_aarch64_apple_darwin="--target=arm64-apple-macos$MACOSX_DEPLOYMENT_TARGET -isysroot $SDKROOT"
cd "$repo"
$slot cargo build -j 4 --release --locked --target $target \
    -p horizon-official --bin horizon-official -p horizon-client-lib --bin horizon-ctl \
    -p horizon-prepare --bin horizon-prepare -p horizon-server --bin horizon-server
cd launcher
$slot cargo build -j 4 --release --locked --target $target
cd ..
python3 tools/macos_bundle.py --wasm-std "$wasm_std" --dir "$dir" --mods "${MODS:-dist/mods}"
