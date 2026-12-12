#!/usr/bin/env bash
# Point this worktree at a shared game build instead of building the game here.
#
#     tools/create_parity/use_build.sh g0        # or g1, g2, old-hmod, ...
#
# Symlinks horizon-client, horizon-server, horizon-ctl, horizon-wasm-std.wasm, cargo-horizon-mod and
# horizon-port-pack from $CREATE95_GAME/<build>/ (default .local/create-95/game in the main checkout)
# into target/fast and target/release, so ingame.py, run.py and player.py find them. Existing real
# files there are moved aside to <name>.local once, never deleted.
set -euo pipefail

build="${1:?usage: use_build.sh <build>  (a folder under the shared game dir, e.g. g0)}"
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
games="${CREATE95_GAME:-/home/benceb/workspaces/horizon/.local/create-95/game}"
src="$games/$build"
[ -d "$src" ] || { echo "no build at $src" >&2; exit 1; }
target="${CARGO_TARGET_DIR:-$root/target}"

for profile in fast release; do
    mkdir -p "$target/$profile"
    for name in horizon-client horizon-server horizon-ctl horizon-wasm-std.wasm cargo-horizon-mod horizon-port-pack; do
        dst="$target/$profile/$name"
        if [ ! -e "$src/$name" ]; then
            # Not in this build (yet): drop a stale link to another build, keep real files.
            [ -L "$dst" ] && rm "$dst"
            continue
        fi
        if [ -e "$dst" ] && [ ! -L "$dst" ]; then
            mv "$dst" "$dst.local"
        fi
        ln -sfn "$src/$name" "$dst"
    done
done
commit="$(cat "$src/BUILD" 2>/dev/null || echo unknown)"
echo "using $build ($commit) in $target/{fast,release}"
for name in horizon-client horizon-server horizon-ctl horizon-wasm-std.wasm cargo-horizon-mod horizon-port-pack; do
    [ -e "$src/$name" ] || echo "  missing in $build: $name" >&2
done
