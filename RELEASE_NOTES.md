# telegram-esp32 v1.0.0

First public production release, licensed under the MIT + No Capture License
(MITNC-1.1), a source-available license.

## Highlights

- Hourly deep-sleep wake, public-IP check, and Telegram alert only when the
  public IP changes (or on first boot).
- Public IP is persisted on a FAT-formatted microSD card (optional) with RTC
  memory as fallback; duplicate notifications are suppressed when either store
  already matches the current IP.
- Both the public-IP lookup (`api.ipify.org`) and Telegram Bot API use HTTPS
  with pinned root CAs and hostname verification.
- Bounded retries and timeouts for DHCP, IP lookup, and Telegram; failures end
  in deep sleep instead of staying awake.
- Panic reset, 20-second RTC watchdog, validated IPv4/IPv6 parsing, checksummed
  RTC record, and temp-file-plus-rename microSD writes.
- Compile-time credential guard rejects placeholder credentials.

## Flashing

```sh
source ~/export-esp.sh
export WIFI_SSID="your-wifi"
export WIFI_PASSWORD="your-password"
export TELEGRAM_BOT_TOKEN="123456:ABC..."
export TELEGRAM_CHAT_ID="123456789"
cargo run --release
```

Optional build-time settings: `SD_CARD_ENABLED` (default `true`),
`SD_IP_FILE` (default `PUBLICIP.TXT`), `WAKE_INTERVAL_SECS` (default `3600`).

microSD wiring: ESP32 SDMMC slot 1, 1-bit mode, GPIO14 CLK, GPIO15 CMD,
GPIO2 DATA0. Card must be FAT12/16/32 with FAT 8.3 filenames.

## Known limitations

- No OTA updates or rollback; updates and credential/CA rotation require USB
  serial reflashing.
- Wi-Fi and Telegram credentials are compiled into flash.
- `embedded-tls` does not check certificate expiry dates at runtime because
  there is no wall clock. See `SECURITY.md` for the CA expiry and rotation plan.
- Hardware soak testing (power loss, outages, deep-sleep current) should be
  repeated for your specific board and card before wide deployment.
