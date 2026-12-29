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
- **Rotation plan:** monitor the expiry dates above and the server certificate
  chains. Before a root expires or a chain changes, fetch the new root from the
  provider's official repository, replace the corresponding DER file, rebuild,
  and reflash over USB serial. Keep this procedure in release notes; a future
  firmware version may add an RTC/SNTP clock and OTA updates.

## OTA and rollback

v1.0.0 does not implement OTA updates or rollback. Firmware changes are
installed with `espflash` over USB serial. This keeps the attack surface and
flash layout simple; any future OTA design must address signed images,
partition rollback, and credential/CA rotation.

## Data handled

The firmware sends only the device's public IP address (and the previous IP on
change) to the configured Telegram chat. It fetches the public IP over HTTPS
from `api.ipify.org`.
