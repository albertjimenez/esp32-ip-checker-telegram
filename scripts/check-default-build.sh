#!/usr/bin/env bash
# Verify the default (RTC-only) firmware build excludes the microSD feature
# and its FAT/SD dependencies. Run after building with `cargo build --release`.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TARGET="${CARGO_TARGET_DIR:-$ROOT/target}/xtensa-esp32-none-elf/release/telegram-esp32"

cd "$ROOT"

deps="$(cargo tree --locked --no-default-features -e normal \
  --target xtensa-esp32-none-elf)"
if printf '%s\n' "$deps" | grep -Eq '(^|[^[:alnum:]-])(embedded-fatfs|embedded-partitions|block-device-adapters) '; then
  echo "FAIL: default build includes sd-card-only dependencies:" >&2
  printf '%s\n' "$deps" | grep -E 'embedded-fatfs|embedded-partitions|block-device-adapters' >&2
  exit 1
fi

if [ ! -f "$TARGET" ]; then
  echo "FAIL: default firmware binary not found at $TARGET (build with cargo build --release first)" >&2
  exit 1
fi

if strings "$TARGET" | grep -Fq "Saved public IP to microSD"; then
  echo "FAIL: default firmware binary contains microSD code/strings" >&2
  exit 1
fi

echo "OK: default build excludes microSD feature and dependencies."
