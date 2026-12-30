#!/usr/bin/env bash
# Run host-side unit tests for the pure logic crate.
#
# The repository's .cargo/config.toml enables `build-std` for the ESP32 target,
# which conflicts with the prebuilt host std when compiling tests. Run the
# dependency-free core crate from a temporary copy to avoid loading that
# config and without creating a separate lockfile in the source tree.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
HOST="$(rustc -vV | sed -n 's/^host: //p')"
WORKDIR="$(mktemp -d)"
trap 'rm -rf "$WORKDIR"' EXIT

cp -R "$ROOT/crates/core" "$WORKDIR/core"
cd "$WORKDIR/core"
exec cargo test --offline --target "$HOST" "$@"
