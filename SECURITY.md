# Security Policy

## Reporting a vulnerability

Please report security issues privately (for example through GitHub's
"Report a vulnerability" feature) rather than opening a public issue. Include
the affected version/commit, reproduction details, and any relevant logs.
Do not include real Wi-Fi passwords or Telegram bot tokens in reports or logs.

## Credentials

Wi-Fi and Telegram credentials are compiled into the firmware image from
build-time environment variables (`WIFI_SSID`, `WIFI_PASSWORD`,
`TELEGRAM_BOT_TOKEN`, `TELEGRAM_CHAT_ID`). The defaults in `.cargo/config.toml`
are placeholders; the build intentionally fails at compile time if they are
left unchanged. Real credentials belong in your local shell environment or IDE
run configuration, never in tracked files.

The Telegram bot token is wrapped in a `Secret` type whose `Debug` output is
always `<redacted>` and which intentionally has no `Display` implementation.
Telegram request errors are reduced to fixed error kinds before logging, and
request URLs/bodies are never logged, so the bot token cannot appear in serial
logs. CI runs gitleaks over the repository history to catch committed secrets.

Because the credentials live in flash, anyone with physical access to the
device can extract them. There is no OTA update path in v1.0.0: rotating
credentials or updating the firmware requires reflashing over USB serial. If a
device is lost or credentials are exposed, revoke the Telegram token with
BotFather and change the Wi-Fi password, then rebuild and reflash.

## TLS certificate trust and rotation

- `api.telegram.org` is verified against the GoDaddy Root CA - G2
  (`certs/root.der`), valid until 2037-12-31.
- `api.ipify.org` is verified against the GlobalSign Root CA
  (`certs/globalsign_root_ca.der`), valid until 2028-01-28, which signs the
  cross-signed GTS Root R4 intermediate currently sent by ipify.
- `embedded-tls` is used without a wall clock, so certificate validity dates
  are not checked at runtime (the firmware has no RTC/SNTP time source). The
  pinned root CAs still authenticate the server chain and hostname.

Pinned fingerprints and hosts are recorded in `certs/pins.tsv`:

| File | Subject | SHA-256 fingerprint | Host |
| --- | --- | --- | --- |
| `certs/root.der` | Go Daddy Root Certificate Authority - G2 | `45:14:0B:32:47:EB:9C:C8:C5:B4:F0:D7:B5:30:91:F7:32:92:08:9E:6E:5A:63:E2:74:9D:D3:AC:A9:19:8E:DA` | `api.telegram.org` |
| `certs/globalsign_root_ca.der` | GlobalSign Root CA | `EB:D4:10:40:E4:BB:3E:C7:42:C9:E3:81:D3:1E:F2:A4:1A:48:B6:68:5C:96:E7:CE:F3:C1:DF:6C:D4:33:1C:99` | `api.ipify.org` |

### Verification and monitoring

Run `./scripts/check-certs.sh` locally or in CI to verify that each DER file
parses, matches its pinned subject and fingerprint, and does not expire within
90 days. Add `--live` to also verify the live `api.ipify.org` and
`api.telegram.org` chains against the pinned roots. CI runs the local check on
every PR, and `.github/workflows/cert_expiry.yml` runs the live check weekly.

### Root rotation procedure

Do this before a pinned root expires, or as soon as `check-certs.sh --live`
reports that a server chain no longer verifies:

1. Fetch the replacement root from the provider's official repository
   (GlobalSign for `api.ipify.org`/GTS, GoDaddy for `api.telegram.org`).
2. Convert it to DER and verify the subject and SHA-256 fingerprint out of
   band against the provider's published root certificate page:
   `openssl x509 -in new-root.pem -outform DER -out certs/<name>.der` then
   `openssl x509 -inform DER -in certs/<name>.der -noout -subject -fingerprint -sha256`.
3. Replace the DER file and update the expected fingerprint/subject in
   `certs/pins.tsv` and this table.
4. Run `./scripts/check-certs.sh --live`.
5. Rebuild (`cargo build --release`, adding `--features sd-card` if using SD)
   and reflash over USB serial; there is no OTA path in v1.0.0.
6. Note the rotation in `RELEASE_NOTES.md`.

## OTA and rollback

v1.0.0 does not implement OTA updates or rollback. Firmware changes are
installed with `espflash` over USB serial. This keeps the attack surface and
flash layout simple; any future OTA design must address signed images,
partition rollback, and credential/CA rotation.

## Data handled

The firmware sends only the device's public IP address (and the previous IP on
change) to the configured Telegram chat. It fetches the public IP over HTTPS
from `api.ipify.org`.
