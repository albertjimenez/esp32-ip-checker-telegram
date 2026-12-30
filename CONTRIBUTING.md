# Contributing

Thanks for considering a contribution. Please keep changes focused and
embedded-friendly (`#![no_std]`, ESP32, `alloc` enabled).

## Development checks

```sh
source ~/export-esp.sh
export WIFI_SSID=dev-wifi WIFI_PASSWORD=dev-password \
  TELEGRAM_BOT_TOKEN=123456:dev-token TELEGRAM_CHAT_ID=123456789
cargo fmt --all -- --check
cargo clippy --all-features --workspace -- -D warnings
cargo build --release
cargo build --release --features sd-card
./scripts/check-default-build.sh
./scripts/test-core.sh
./scripts/check-certs.sh
cargo deny check
```

Pure logic (IP validation, RTC saved-IP encoding/decoding, credential and
config parsing) lives in `crates/core` so it can be unit-tested on the host
with `./scripts/test-core.sh`.

The build deliberately rejects placeholder credentials, so pass non-placeholder
test values through the environment as shown above.

## Pull requests

- Keep credentials, tokens, and personal chat IDs out of commits, logs, and
  screenshots. CI runs gitleaks on every push/PR and weekly; run
  `gitleaks git . --redact` locally before committing if unsure.
- Pin third-party GitHub Actions to full commit SHAs with a version comment so
  Dependabot can update them without allowing mutable tags to change code.
- Describe hardware testing performed (board, microSD card presence, boot/sleep
  behavior) when changing networking, TLS, SD, or deep-sleep code.
- Update `README.md` and `RELEASE_CHECKLIST.md` when behavior or release steps
  change.
- When changing a pinned root certificate, update `certs/pins.tsv` and the
  table/procedure in `SECURITY.md`, then run `./scripts/check-certs.sh --live`.
- Rotate a pinned root before the 90-day expiry warning or when the weekly
  live-chain check fails; the firmware does not check certificate dates at
  runtime, but a changed server chain can still cause TLS verification to fail.

## Dependency maintenance

- `vendor/reqwless` is based on reqwless 0.14.1 at rev
  `b761705cc654e6f31bc064183e219aa09b33968a`, with the embedded-tls certificate
  buffer increased to 8 KiB for Telegram's chain. To update it, replace the
  vendor tree with the desired upstream revision, reapply that buffer change in
  `vendor/reqwless/src/client.rs` and `src/telegram.rs`, and run the full checks.
- `embedded-fatfs`, `embedded-partitions`, and the `block-device-*` patches are
  pinned to rev `518528cc111fcf65c48abbdeb80735a38eada112` in `Cargo.toml`.
  Update the revision consistently and verify microSD read/write on hardware.
- `Cargo.lock` is committed for reproducible builds.

## License

By contributing, you agree that your contributions are licensed under the
project's MIT + No Capture License (MITNC-1.1); see `LICENSE`. Do not add
third-party code unless its license is compatible and its notice is added to
`THIRD_PARTY_NOTICES.md`.
