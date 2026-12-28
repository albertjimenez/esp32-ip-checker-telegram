# telegram-esp32

ESP32 firmware that wakes hourly, checks whether its public IP changed, and
reports changes to a Telegram chat/channel. It returns to deep sleep between
checks.

## How it works

1. Connects to Wi-Fi as a station and gets an address via DHCP (30-second
   timeout, then deep-sleeps and retries on the next wake).
2. Fetches the public IP over HTTP from `http://api.ipify.org`.
3. Compares the IP with the last one reported, stored in RTC memory that
   survives deep sleep.
4. On a cold boot or when the IP changes, sends a Telegram message via the Bot
   API over HTTPS (TLS 1.3, verified against the GoDaddy G2 root CA in
   `certs/root.der`). If the IP is unchanged, no message is sent.
5. Network failures (Wi-Fi connect, IP fetch, Telegram send) are retried a
   bounded number of times; if they still fail, the device goes back to deep
   sleep and retries on the next hourly wake instead of staying awake.
6. Enters deep sleep and wakes every hour (`WAKE_INTERVAL` in
   `src/bin/main.rs`) to check again. The saved IP is only updated after a
   successful Telegram send.
7. A panic logs the message and resets the chip so the device recovers on its
   own.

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
```

These are compiled into the firmware via `env!` in `src/config.rs`.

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
- `src/config.rs` – compile-time credentials from environment variables.
- `certs/root.der` – GoDaddy Root CA G2 (DER), used to verify `api.telegram.org`.
- `vendor/reqwless` – reqwless pinned copy with the embedded-tls certificate
  buffer raised to 8 KiB (Telegram's certificate chain is larger than 4 KiB).
