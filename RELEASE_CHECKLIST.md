# Public Release Checklist

Status as of the `feat/sd-card` merge to `main`.

## Git and repository hygiene

- [x] `feat/sd-card` merged into `main`.
- [x] Working tree clean before publishing.
- [x] `.idea/`, `target/`, and `opencode.jsonc` are ignored.
- [ ] Add the GitHub remote (`git remote add origin ...`) and push `main`.
- [ ] Review open branches (`feat/sd-card`, `feat/deep-sleep-slim`) and delete or archive them after release.
- [ ] Decide whether to keep or remove `PRODUCTION_REVIEW.md`; it is now partly stale.
- [ ] Rewrite/squash only if you want a cleaner public history. Do **not** rewrite after publishing tags.

## Secrets and credentials

- [x] No real credentials are tracked in the current tree (`WIFI_*` / `TELEGRAM_*` are placeholders).
- [x] No current local credential values were found in git history.
- [ ] Rotate the Telegram bot token and Wi-Fi password that were stored in the local (ignored) `.idea/workspace.xml`.
- [ ] Run a secret scanner over all history before the first public push, for example `gitleaks detect --source .` or `trufflehog git file://.`.
- [ ] Keep real credentials in `.cargo/config.toml` locally (or environment/CI secrets), never in tracked files.
- [ ] Add a build-time guard so placeholder credentials fail the release build.
- [ ] Document that credentials are compiled into flash and require OTA/serial reflashing to rotate.

## Licensing and repository metadata

- [ ] Add a top-level `LICENSE` for the project.
- [ ] Keep the vendored `reqwless` `LICENSE` and add third-party notices for vendored code and the pinned `embedded-fatfs`/`sdio` dependencies.
- [ ] Add a short LICENSE section and project description to `README.md`.
- [ ] Confirm the GitHub repository description, topics, and visibility settings.
- [ ] Add `CONTRIBUTING.md` / issue template if outside contributions are expected.

## Build and CI

- [x] `cargo build --release` passes locally.
- [x] `cargo fmt --all -- --check` passes locally.
- [x] `cargo clippy --all-features --workspace -- -D warnings` passes locally.
- [ ] Confirm the GitHub Actions workflow passes on `main` after pushing.
- [ ] Protect `main` (require CI checks and review before merge).
- [ ] Pin/record the toolchain and dependency versions for reproducible releases (`Cargo.lock` is tracked).
- [ ] Decide how to track updates for the vendored `reqwless` patch and the pinned `embedded-fatfs` git dependency.

## Security and reliability follow-ups

From `PRODUCTION_REVIEW.md`; complete or explicitly accept each risk before calling the firmware production-grade:

- [ ] Validate IP addresses with `core::net::IpAddr` instead of the permissive hex/dot/colon check.
- [ ] Move public-IP lookup from `http://` to `https://` or explicitly accept the spoofing risk.
- [ ] Add a compile-time guard against placeholder Wi-Fi/Telegram credentials.
- [ ] Define TLS certificate-expiry and CA-rotation handling (RTC/SNTP clock or documented reflash plan).
- [ ] Add a hardware watchdog and verify panic reset recovery.
- [ ] Validate loaded RTC/SD IP values and make the persisted IP write integrity-safe.
- [ ] Review Telegram logging (avoid logging full response bodies at `info`).
- [ ] Decide on an OTA update and rollback path.

## Hardware verification before tagging

- [ ] Fresh flash from a clean clone with real credentials supplied via environment variables.
- [ ] Cold boot reports the public IP once.
- [ ] Subsequent deep-sleep wakes with unchanged IP send no Telegram message.
- [ ] Public IP change sends exactly one changed-IP message.
- [ ] microSD card present: `PUBLICIP.TXT` is created/read correctly after deep sleep and cold boot.
- [ ] microSD card absent, unreadable, full, or non-FAT: firmware falls back to RTC and keeps working.
- [ ] SD-disabled build (`SD_CARD_ENABLED=false`) works with RTC only.
- [ ] Wi-Fi/DHCP timeout, IP-service outage, and Telegram outage do not hang the device indefinitely.
- [ ] Power loss during a report/write recovers safely.
- [ ] Measure deep-sleep current and confirm the configured `WAKE_INTERVAL_SECS`.

## Release artifact and publication

- [ ] Update the version in `Cargo.toml` (currently `0.1.0`).
- [ ] Update `README.md` with final behavior, pinout, SD card requirements, and configuration defaults.
- [ ] Create a signed/annotated tag, e.g. `git tag -a v0.1.0 -m "v0.1.0"`.
- [ ] Attach the release firmware binary and SHA-256 checksum to the GitHub Release.
- [ ] Include flashing instructions and known limitations in the release notes.
- [ ] Publish the repository/release and verify CI status and README rendering on GitHub.
- [ ] Enable GitHub security features (Dependabot alerts, private vulnerability reporting, branch protection).
