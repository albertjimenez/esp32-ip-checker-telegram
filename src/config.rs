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

pub const WIFI_SSID: &str = env!("WIFI_SSID");
pub const WIFI_PASSWORD: &str = env!("WIFI_PASSWORD");
pub const TELEGRAM_BOT_TOKEN: &str = env!("TELEGRAM_BOT_TOKEN");
pub const TELEGRAM_CHAT_ID: &str = env!("TELEGRAM_CHAT_ID");

/// Reject empty values and the placeholder defaults shipped in
/// `.cargo/config.toml` so a release build cannot silently produce firmware
/// with dummy credentials.
const fn ascii_lower(b: u8) -> u8 {
    if b >= b'A' && b <= b'Z' { b + 32 } else { b }
}

const fn equals_ignore_case(bytes: &[u8], needle: &[u8]) -> bool {
    if bytes.len() != needle.len() {
        return false;
    }
    let mut i = 0;
    while i < needle.len() {
        if ascii_lower(bytes[i]) != needle[i] {
            return false;
        }
        i += 1;
    }
    true
}

const fn is_placeholder(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.is_empty() {
        return true;
    }
    // Any value starting with `YOUR_` (for example `YOUR_WIFI_SSID`) is a
    // placeholder. Also reject a few common placeholder words.
    if bytes.len() >= 5
        && bytes[0] == b'Y'
        && bytes[1] == b'O'
        && bytes[2] == b'U'
        && bytes[3] == b'R'
        && bytes[4] == b'_'
    {
        return true;
    }
    equals_ignore_case(bytes, b"changeme")
        || equals_ignore_case(bytes, b"placeholder")
        || equals_ignore_case(bytes, b"password")
}

const fn contains_colon(value: &str) -> bool {
    let bytes = value.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b':' {
            return true;
        }
        i += 1;
    }
    false
}

const _: () = assert!(
    !is_placeholder(WIFI_SSID),
    "WIFI_SSID is empty or still a placeholder; set it via the environment or .cargo/config.toml"
);
const _: () = assert!(
    !is_placeholder(WIFI_PASSWORD),
    "WIFI_PASSWORD is empty or still a placeholder; set it via the environment or .cargo/config.toml"
);
const _: () = assert!(
    !is_placeholder(TELEGRAM_BOT_TOKEN) && contains_colon(TELEGRAM_BOT_TOKEN),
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
