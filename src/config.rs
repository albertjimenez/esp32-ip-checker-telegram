//! Build-time configuration.
//!
//! Values come from environment variables (with defaults in
//! `.cargo/config.toml`). Override them at build time, e.g.:
//!
//! ```sh
//! WIFI_SSID=my-wifi WIFI_PASSWORD=secret \
//! TELEGRAM_BOT_TOKEN=123:abc TELEGRAM_CHAT_ID=456 \
//! WAKE_INTERVAL_SECS=3600 cargo run --release
//! ```
//!
//! microSD support is a Cargo feature (`sd-card`), disabled by default:
//! `SD_IP_FILE` is only read when building with `--features sd-card`.

use telegram_esp32_core::{Secret, is_placeholder, is_valid_bot_token, parse_u64};

pub const WIFI_SSID: &str = env!("WIFI_SSID");
pub const WIFI_PASSWORD: &str = env!("WIFI_PASSWORD");
/// Wrapped so accidental `{:?}` logging can never reveal the token.
pub const TELEGRAM_BOT_TOKEN: Secret<&'static str> = Secret::new(env!("TELEGRAM_BOT_TOKEN"));
pub const TELEGRAM_CHAT_ID: &str = env!("TELEGRAM_CHAT_ID");

const _: () = assert!(
    !is_placeholder(WIFI_SSID),
    "WIFI_SSID is empty or still a placeholder; set it via the environment or .cargo/config.toml"
);
const _: () = assert!(
    !is_placeholder(WIFI_PASSWORD),
    "WIFI_PASSWORD is empty or still a placeholder; set it via the environment or .cargo/config.toml"
);
const _: () = assert!(
    is_valid_bot_token(TELEGRAM_BOT_TOKEN.expose()),
    "TELEGRAM_BOT_TOKEN is empty/placeholder or malformed (expected `<id>:<secret>`)"
);
const _: () = assert!(
    !is_placeholder(TELEGRAM_CHAT_ID),
    "TELEGRAM_CHAT_ID is empty or still a placeholder; set it via the environment or .cargo/config.toml"
);

/// Name of the file on the microSD card that holds the last reported IP.
/// Must be a FAT 8.3 filename (the filesystem is built without LFN support).
/// Only used when the `sd-card` Cargo feature is enabled.
#[cfg(feature = "sd-card")]
pub const SD_IP_FILE: &str = env!("SD_IP_FILE");

/// Deep-sleep interval between public IP checks, in seconds. Defaults to one
/// hour and can be overridden at build time with `WAKE_INTERVAL_SECS`.
pub const WAKE_INTERVAL_SECS: u64 = parse_u64(env!("WAKE_INTERVAL_SECS"));
