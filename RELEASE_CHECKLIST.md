# Public Release Checklist

Status for `prereleasem` (v1.0.0). Items marked pending require GitHub access,
real credentials, or physical hardware and must be completed before publishing.

## Git and repository hygiene

- [x] `feat/sd-card` merged into `main`.
- [x] Merged feature branches (`feat/sd-card`, `feat/deep-sleep-slim`) deleted.
- [x] `.idea/`, `target/`, and `opencode.jsonc` are ignored.
- [x] `PRODUCTION_REVIEW.md` removed after addressing its findings.
- [ ] Add the GitHub remote (`git remote add origin ...`) and push `main`.
- [ ] Rewrite/squash only if you want a cleaner public history. Do **not** rewrite after publishing tags.

## Secrets and credentials

- [x] No real credentials are tracked in the current tree (`WIFI_*` / `TELEGRAM_*` are placeholders).
- [x] No current local credential values were found in git history.
- [x] Decision on local `.idea/workspace.xml` credentials: leave them untouched; `.idea/` is ignored and never committed. (Owner explicitly accepted them; do not rotate.)
- [x] Secret scanner (`gitleaks 8.28.0 detect --source . --redact`) run over all history: no leaks found.
- [x] Real credentials stay in local environment / IDE run configuration, never tracked files.
- [x] Build-time guard rejects empty/`YOUR_...`/common-placeholder credentials and malformed bot tokens (`src/config.rs`).
- [x] README and `SECURITY.md` document that credentials are compiled into flash and require reflashing to rotate.

## Licensing and repository metadata

- [x] Top-level MITNC-1.1 `LICENSE` added (source-available; excludes defined Excluded Parties).
- [x] Vendored `reqwless` `LICENSE` kept; `THIRD_PARTY_NOTICES.md` added covering vendored and pinned dependencies.
- [x] LICENSE section (MITNC-1.1) and project description added to `README.md`.
- [ ] Confirm the GitHub repository description, topics, and visibility settings.
- [x] `CONTRIBUTING.md` and `.github/ISSUE_TEMPLATE/bug_report.md` added.
- [x] Dependency maintenance procedure documented in `CONTRIBUTING.md`.

## Build and CI

- [x] `cargo build --release` passes locally.
- [x] `cargo fmt --all -- --check` passes locally.
- [x] `cargo clippy --all-features --workspace -- -D warnings` passes locally.
- [x] GitHub Actions workflow supplies non-placeholder CI test credentials.
- [ ] Confirm the GitHub Actions workflow passes on `main` after pushing.
- [ ] Protect `main` (require CI checks and review before merge).
- [x] Toolchain and dependency versions pinned/recorded (`rust-toolchain.toml`, `Cargo.lock`, pinned git revs).
- [x] Vendored `reqwless` patch and pinned `embedded-fatfs` dependencies documented for updates.

## Security and reliability follow-ups

- [x] IP addresses validated with `core::net::IpAddr` instead of the permissive hex/dot/colon check.
- [x] Public-IP lookup moved from `http://` to `https://` with pinned root CA (`certs/globalsign_root_ca.der`).
- [x] Compile-time guard against placeholder Wi-Fi/Telegram credentials.
- [x] TLS certificate-expiry and CA-rotation handling documented in `SECURITY.md` (reflash plan; expiry dates recorded).
- [x] RTC watchdog (20 s timeout, fed every 5 s) and panic-reset recovery added.
- [x] RTC saved IP validated, checksummed, written invalidate-first; microSD IP validated and written via temp file + rename.
- [x] Telegram logging no longer logs full response bodies at `info` (success logs HTTP accepted; errors log status/byte count only).
- [x] OTA decision documented: no OTA/rollback in v1.0.0; updates via USB serial reflash (`SECURITY.md`, `RELEASE_NOTES.md`).
- [x] Bounded retries/timeouts fall back to deep sleep instead of staying awake.

## Hardware verification before tagging

- [ ] Fresh flash from a clean clone with real credentials supplied via environment variables.
- [ ] Cold boot reports the public IP once.
- [ ] Subsequent deep-sleep wakes with unchanged IP send no Telegram message.
- [ ] Public IP change sends exactly one changed-IP message.
- [ ] microSD card present: `PUBLICIP.TXT` is created/read correctly after deep sleep and cold boot.
- [ ] microSD card absent, unreadable, full, or non-FAT: firmware falls back to RTC and keeps working.
- [ ] Default build (without `--features sd-card`) works with RTC only and contains no SD code/dependencies.
- [ ] Wi-Fi/DHCP timeout, IP-service outage, and Telegram outage do not hang the device indefinitely.
- [ ] Power loss during a report/write recovers safely.
- [ ] Measure deep-sleep current and confirm the configured `WAKE_INTERVAL_SECS`.
- [ ] Confirm watchdog reset recovery and panic reset on hardware.

## Release artifact and publication

- [x] Version updated in `Cargo.toml` to `1.0.0`.
- [x] `README.md` updated with HTTPS lookup, watchdog, credentials guard, security notes, pinout, SD requirements, and defaults.
- [x] Release notes added (`RELEASE_NOTES.md`) with flashing instructions and known limitations.
- [x] Annotated tag `v1.0.0` created on `prereleasem` after final checks.
- [ ] Build the production binary with real credentials and attach it plus SHA-256 checksum to the GitHub Release.
- [ ] Publish repository/release and verify CI status and README rendering on GitHub.
- [ ] Enable GitHub security features (Dependabot alerts via `.github/dependabot.yml`, private vulnerability reporting, branch protection).
