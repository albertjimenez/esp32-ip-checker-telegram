# telegram-esp32

ESP32 firmware that wakes hourly, checks whether its public IP changed, and
reports changes to a Telegram chat/channel. It returns to deep sleep between
checks.

## Video

Watch the 94-second explainer:

https://github.com/user-attachments/assets/1e8495c5-6d18-45cd-85b5-dd623064822a

The MP4 is also stored in the repository: [video/out/telegram-esp32-explainer.mp4](video/out/telegram-esp32-explainer.mp4)

## How it works

1. Connects to Wi-Fi as a station and gets an address via DHCP (30-second
   timeout, then deep-sleeps and retries on the next wake).
2. When built with the optional `sd-card` feature, reads the last reported IP
   from the microSD card (`SD_IP_FILE`, default `PUBLICIP.TXT`). If the card
   is missing, unreadable, or the file does not exist — or the feature is not
   enabled — falls back to the IP kept in RTC memory across deep sleep.
3. Fetches the public IP over HTTPS from `https://api.ipify.org`, verifying
   the server against the GlobalSign root CA in
   `certs/globalsign_root_ca.der`.
4. Compares the IP with the saved one. On a cold boot (no saved IP) or when the
   IP changes, sends a Telegram message via the Bot API over HTTPS (TLS 1.3,
   verified against the GoDaddy G2 root CA in `certs/root.der`). If the IP is
   unchanged, no message is sent. The saved IP is validated as a real IPv4/IPv6
   address before use, and the RTC record is checksummed and written
   invalidate-first so a power loss cannot leave a trusted torn value.
5. When the IP is reported (or is unchanged but the microSD file is missing /
   out of date), stores it in RTC memory and, with the `sd-card` feature
   enabled, writes it to the microSD card. The microSD file is created
   automatically if it does not exist.
6. Network failures (Wi-Fi connect, IP fetch, Telegram send) are retried a
   bounded number of times; if they still fail, the device goes back to deep
   sleep and retries on the next hourly wake instead of staying awake.
7. Enters deep sleep and wakes every hour (`WAKE_INTERVAL_SECS`, default
   `3600`, configurable in `.cargo/config.toml` or via an environment variable)
   to check again. The saved IP is only updated after a successful Telegram
   send (or when it already matches the current IP).
8. A panic logs the message and resets the chip. An RTC watchdog is fed every
   5 seconds and resets the chip after 20 seconds if the executor or a driver
   wedges, so the device recovers on its own.
9. If DHCP, the IP lookup, or Telegram fails after bounded retries, the device
   goes back to deep sleep and retries on the next wake instead of staying
   awake.

## microSD card

The card is accessed over the ESP32 SDMMC host (slot 1) in 1-bit mode using
the Freenove ESP32-WROVER microSD wiring: GPIO14 (CLK), GPIO15 (CMD),
GPIO2 (DATA0). The card must be FAT12/FAT16/FAT32 formatted. Only one small
text file, named by `SD_IP_FILE`, is read and written; it contains just the
IP address. The firmware is built without long-filename support, so keep the
name to a FAT 8.3 filename (for example `PUBLICIP.TXT`).

microSD support is opt-in at build time via the `sd-card` Cargo feature. It is
disabled by default, so the SDMMC/FAT dependencies and code are not compiled or
linked into the final binary unless you build with `--features sd-card`. Even
when the feature is enabled, the card is optional: leave the slot empty and
the firmware falls back to RTC memory and keeps working.

## Configuration

Create a bot with **@BotFather**, start a chat with it (or add it to your
channel), and get the chat ID (e.g. via
`curl "https://api.telegram.org/bot<TOKEN>/getUpdates"`).

Set the credentials either by editing the `[env]` section of
`.cargo/config.toml` or by exporting them at build time
(`force = false` lets real environment variables win):

```sh
export WIFI_SSID="your-wifi"
export WIFI_PASSWORD="your-password"
export TELEGRAM_BOT_TOKEN="123456:ABC..."
export TELEGRAM_CHAT_ID="123456789"
export SD_IP_FILE="PUBLICIP.TXT"   # optional, only with `sd-card` feature
export WAKE_INTERVAL_SECS="3600"   # optional, deep-sleep interval in seconds
```

These are compiled into the firmware via `env!` in `src/config.rs`. The build
fails at compile time if any credential is empty, is still a `YOUR_...`
placeholder from `.cargo/config.toml`, or the bot token is missing its
`<id>:<secret>` colon. Credentials are stored in flash, so treat the device as
sensitive and reflash over USB serial to rotate them; see `SECURITY.md`.
`SD_IP_FILE` defaults to `PUBLICIP.TXT` and `WAKE_INTERVAL_SECS` defaults to
`3600` in `.cargo/config.toml`. Build with microSD support using
`cargo run --release --features sd-card`, or omit the feature for an
RTC-only build (default). For a quick test build with a short interval, e.g.
`WAKE_INTERVAL_SECS=60 cargo run --release`.

## Build and flash

```sh
source ~/export-esp.sh   # espup environment (Xtensa toolchain)
cargo run --release                  # RTC-only build (no microSD code)
cargo run --release --features sd-card  # include microSD support
```

If flashing fails, put the board in bootloader mode and check the serial port
(`espflash flash --monitor --chip esp32 -p /dev/cu.usbserial-XXXX target/xtensa-esp32-none-elf/release/telegram-esp32`).

## Security and limitations

- Public-IP lookup and Telegram both use HTTPS with pinned root CAs.
- `embedded-tls` runs without a wall clock, so certificate expiry dates are
  not checked at runtime; root CAs must be rotated by rebuilding and reflashing
  before they expire (see `SECURITY.md`).
- There is no OTA update or rollback path in v1.0.0; updates require USB
  serial flashing.
- Wi-Fi and Telegram credentials are compiled into flash.
- Report vulnerabilities privately as described in `SECURITY.md`.

## Layout

- `src/bin/main.rs` – Wi-Fi/DHCP setup, connection tasks, report and deep-sleep loop.
- `src/telegram.rs` – Telegram Bot API client (`sendMessage`) with TLS buffers.
- `src/public_ip.rs` – public IP lookup via HTTPS `api.ipify.org`.
- `src/sd_ip.rs` – microSD card initialization and IP file read/write (only compiled with the `sd-card` feature).
- `src/config.rs` – compile-time credentials, SD file name, and wake interval from environment variables.
- `crates/core` – pure host-testable logic (IP validation, RTC saved-IP record, config parsing).
- `scripts/` – certificate checks, default-build feature check, and host test runner.
- `certs/root.der` – GoDaddy Root CA G2 (DER), used to verify `api.telegram.org`.
- `certs/globalsign_root_ca.der` – GlobalSign Root CA (DER), used to verify
  `api.ipify.org`.
- `vendor/reqwless` – reqwless pinned copy with the embedded-tls certificate
  buffer raised to 8 KiB (Telegram's certificate chain is larger than 4 KiB).

## License

[![License: MITNC-1.1](https://img.shields.io/badge/License-MITNC--1.1-red.svg)](https://github.com/the-shop/mitnc/blob/v1.1/LICENSE)

This project is licensed under the [MIT + No Capture License (MITNC-1.1)](LICENSE),
a source-available license that grants MIT-style rights to everyone except
Excluded Parties (entities that train on public works while restricting public
research access or VIP-gating frontier models). See `LICENSE` and
`THIRD_PARTY_NOTICES.md`. Third-party components remain under their own
licenses.
