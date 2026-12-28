//! Build-time configuration.
//!
//! Values come from environment variables (with defaults in
//! `.cargo/config.toml`). Override them at build time, e.g.:
//!
//! ```sh
//! WIFI_SSID=my-wifi WIFI_PASSWORD=secret \
//! TELEGRAM_BOT_TOKEN=123:abc TELEGRAM_CHAT_ID=456 \
//! SD_IP_FILE=PUBLICIP.TXT \
//! cargo run --release
//! ```

pub const WIFI_SSID: &str = env!("WIFI_SSID");
pub const WIFI_PASSWORD: &str = env!("WIFI_PASSWORD");
pub const TELEGRAM_BOT_TOKEN: &str = env!("TELEGRAM_BOT_TOKEN");
pub const TELEGRAM_CHAT_ID: &str = env!("TELEGRAM_CHAT_ID");

/// Name of the file on the microSD card that holds the last reported IP.
/// Must be a FAT 8.3 filename (the filesystem is built without LFN support).
pub const SD_IP_FILE: &str = env!("SD_IP_FILE");
