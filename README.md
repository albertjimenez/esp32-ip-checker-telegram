# telegram-esp32

ESP32 firmware that wakes hourly, checks whether its public IP changed, and
reports changes to a Telegram chat/channel. It returns to deep sleep between
checks.

## How it works

1. Connects to Wi-Fi as a station and gets an address via DHCP (30-second
   timeout, then deep-sleeps and retries on the next wake).
2. Reads the last reported IP from the microSD card (`SD_IP_FILE`, default
   `PUBLICIP.TXT`). If the card is missing, unreadable, or the file does not
   exist, falls back to the IP kept in RTC memory across deep sleep.
3. Fetches the public IP over HTTP from `http://api.ipify.org`.
4. Compares the IP with the saved one. On a cold boot (no saved IP) or when the
   IP changes, sends a Telegram message via the Bot API over HTTPS (TLS 1.3,
   verified against the GoDaddy G2 root CA in `certs/root.der`). If the IP is
   unchanged, no message is sent.
5. When the IP is reported (or is unchanged but the microSD file is missing /
   out of date), stores it in RTC memory and writes it to the microSD card.
   The microSD file is created automatically if it does not exist.
6. Network failures (Wi-Fi connect, IP fetch, Telegram send) are retried a
   bounded number of times; if they still fail, the device goes back to deep
   sleep and retries on the next hourly wake instead of staying awake.
7. Enters deep sleep and wakes every hour (`WAKE_INTERVAL_SECS`, default
   `3600`, configurable in `.cargo/config.toml` or via an environment variable)
   to check again. The saved IP is only updated after a successful Telegram
   send (or when it already matches the current IP).
8. A panic logs the message and resets the chip so the device recovers on its
   own.

## microSD card

The card is accessed over the ESP32 SDMMC host (slot 1) in 1-bit mode using
the Freenove ESP32-WROVER microSD wiring: GPIO14 (CLK), GPIO15 (CMD),
GPIO2 (DATA0). The card must be FAT12/FAT16/FAT32 formatted. Only one small
text file, named by `SD_IP_FILE`, is read and written; it contains just the
IP address. The firmware is built without long-filename support, so keep the
name to a FAT 8.3 filename (for example `PUBLICIP.TXT`). The microSD card is
entirely optional: set `SD_CARD_ENABLED=false` to skip SD access, or simply
leave the slot empty — if the card or file cannot be read, the firmware falls
back to RTC memory and keeps working.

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
export SD_CARD_ENABLED="false"     # optional, skip microSD entirely
export SD_IP_FILE="PUBLICIP.TXT"   # optional, FAT 8.3 name
export WAKE_INTERVAL_SECS="3600"   # optional, deep-sleep interval in seconds
```

These are compiled into the firmware via `env!` in `src/config.rs`.
`SD_CARD_ENABLED` defaults to `true` (missing/failed cards are ignored and the
firmware falls back to RTC memory), `SD_IP_FILE` defaults to `PUBLICIP.TXT`,
and `WAKE_INTERVAL_SECS` defaults to `3600` in `.cargo/config.toml`. Build
without a card using `SD_CARD_ENABLED=false cargo run --release`, or for a
quick test build with a short interval, e.g.
`WAKE_INTERVAL_SECS=60 cargo run --release`.

## Build and flash

```sh
source ~/export-esp.sh   # espup environment (Xtensa toolchain)
cargo run --release      # builds, flashes and opens the serial monitor
```

If flashing fails, put the board in bootloader mode and check the serial port
(`espflash flash --monitor --chip esp32 -p /dev/cu.usbserial-XXXX target/xtensa-esp32-none-elf/release/telegram-esp32`).

## Layout

- `src/bin/main.rs` – Wi-Fi/DHCP setup, connection tasks, report and deep-sleep loop.
- `src/telegram.rs` – Telegram Bot API client (`sendMessage`) with TLS buffers.
- `src/public_ip.rs` – public IP lookup via `api.ipify.org`.
- `src/sd_ip.rs` – microSD card initialization and IP file read/write.
- `src/config.rs` – compile-time credentials, SD file name, and wake interval from environment variables.
- `certs/root.der` – GoDaddy Root CA G2 (DER), used to verify `api.telegram.org`.
- `vendor/reqwless` – reqwless pinned copy with the embedded-tls certificate
  buffer raised to 8 KiB (Telegram's certificate chain is larger than 4 KiB).
