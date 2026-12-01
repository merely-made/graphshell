#!/usr/bin/env bash
# Copyright 2026 Mark Alan Boykin
# SPDX-License-Identifier: MPL-2.0
# Build `djinn` as a development release on this host (Graphshell long-runs
# D41, D5 (12)): the commit, whether tracked files differ from it, and the
# version NEXT_PATCH-dev.YYYYMMDDHHMMSS from the commit's UTC committer time
# go to the build as DJINN_BUILD_*, which only the djinn binary reads. Extra
# arguments go to cargo. Symbols are stripped, as the installed resident's
# were, which keeps it well under Luggage's 128 MiB artifact limit (D45).
# Prints the binary's path and its own account.
set -euo pipefail
export LC_ALL=C
repo=$(git -C "$(dirname -- "$0")" rev-parse --show-toplevel)
manifest=$repo/host/ports/mere-resident/Cargo.toml
package=$(sed -n 's/^version = "\([0-9]*\.[0-9]*\.[0-9]*\)"$/\1/p' "$manifest" | head -n 1)
[[ $package =~ ^([0-9]+)\.([0-9]+)\.([0-9]+)$ ]] || {
    echo "build-dev: $manifest has no plain MAJOR.MINOR.PATCH version" >&2; exit 2;
}
next="${BASH_REMATCH[1]}.${BASH_REMATCH[2]}.$((BASH_REMATCH[3] + 1))"
commit=$(git -C "$repo" rev-parse HEAD)
stamp=$(TZ=UTC0 git -C "$repo" show -s --format=%cd --date=format-local:%Y%m%d%H%M%S HEAD)
dirty=0
[[ -z $(git -C "$repo" status --porcelain --untracked-files=no) ]] || dirty=1
export DJINN_BUILD_VERSION="$next-dev.$stamp"
export DJINN_BUILD_COMMIT="$commit"
export DJINN_BUILD_DIRTY="$dirty"
cd "$repo/host"
cargo build --release -p mere-resident --bin djinn \
    --config 'profile.release.strip="symbols"' "$@"
binary=${CARGO_TARGET_DIR:-$repo/host/target}/release/djinn
expected=$(printf '{"version":"%s","commit":"%s","dirty":%s}' "$DJINN_BUILD_VERSION" \
    "$commit" "$([[ $dirty = 1 ]] && echo true || echo false)")
reported=$("$binary" --version)
[[ $reported = "$expected" ]] || {
    echo "build-dev: the binary reports $reported, not $expected" >&2; exit 1;
}
echo "$binary"
echo "$reported"
