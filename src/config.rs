//! Build-time configuration.
//!
//! Values come from environment variables (with defaults in
//! `.cargo/config.toml`). Override them at build time, e.g.:
//!
//! ```sh
//! WIFI_SSID=my-wifi WIFI_PASSWORD=secret \
//! TELEGRAM_BOT_TOKEN=123:abc TELEGRAM_CHAT_ID=456 \
//! SD_IP_FILE=PUBLICIP.TXT WAKE_INTERVAL_SECS=3600 \
//! cargo run --release
//! ```

pub const WIFI_SSID: &str = env!("WIFI_SSID");
pub const WIFI_PASSWORD: &str = env!("WIFI_PASSWORD");
pub const TELEGRAM_BOT_TOKEN: &str = env!("TELEGRAM_BOT_TOKEN");
pub const TELEGRAM_CHAT_ID: &str = env!("TELEGRAM_CHAT_ID");

/// Name of the file on the microSD card that holds the last reported IP.
/// Must be a FAT 8.3 filename (the filesystem is built without LFN support).
pub const SD_IP_FILE: &str = env!("SD_IP_FILE");

/// Deep-sleep interval between public IP checks, in seconds. Defaults to one
/// hour and can be overridden at build time with `WAKE_INTERVAL_SECS`.
pub const WAKE_INTERVAL_SECS: u64 = parse_u64(env!("WAKE_INTERVAL_SECS"));

/// Parse a decimal `u64` at compile time so an invalid value fails the build.
const fn parse_u64(text: &str) -> u64 {
    let bytes = text.as_bytes();
    let mut value = 0u64;
    let mut i = 0;
    let mut seen_digit = false;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'_' {
            i += 1;
            continue;
        }
        assert!(b >= b'0' && b <= b'9', "expected a decimal integer");
        value = value * 10 + (b - b'0') as u64;
        seen_digit = true;
        i += 1;
    }
    assert!(seen_digit, "expected a decimal integer");
    value
}
