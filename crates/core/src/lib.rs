//! Pure, host-testable logic shared with the firmware.
//!
//! Keep this crate free of embedded dependencies so its unit tests can run on
//! the host while the firmware builds for `xtensa-esp32-none-elf`.

#![no_std]

use core::net::IpAddr;

/// Wrapper for sensitive values whose `Debug` output is always redacted.
///
/// There is intentionally no `Display` implementation, so a secret cannot be
/// formatted with `{}` by accident. Callers must explicitly call [`expose`].
///
/// [`expose`]: Secret::expose
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Secret<T>(T);

impl<T> Secret<T> {
    pub const fn new(value: T) -> Self {
        Self(value)
    }

    /// Borrow the underlying secret. Only call this where the value is needed
    /// for its actual purpose (for example building the Telegram API URL).
    pub const fn expose(&self) -> &T {
        &self.0
    }
}

impl<T> core::fmt::Debug for Secret<T> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("<redacted>")
    }
}

/// Validate that `text` is a syntactically valid IPv4 or IPv6 address.
pub fn is_valid_ip(text: &str) -> bool {
    text.parse::<IpAddr>().is_ok()
}

/// Persistent RTC record layout:
/// `[magic, len, crc8, data; SAVED_IP_LEN]`.
pub const SAVED_IP_LEN: usize = 64;
pub const SAVED_IP_MAGIC: u8 = 0xA5;
pub const SAVED_IP_MAGIC_IDX: usize = 0;
pub const SAVED_IP_LEN_IDX: usize = 1;
pub const SAVED_IP_CRC_IDX: usize = 2;
pub const SAVED_IP_DATA_IDX: usize = 3;
pub const SAVED_IP_RECORD_LEN: usize = SAVED_IP_DATA_IDX + SAVED_IP_LEN;

/// Errors returned when encoding or decoding the RTC saved-IP record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SavedIpError {
    BadHeader,
    BadLength,
    BadChecksum,
    InvalidUtf8,
    InvalidIp,
    TooLong,
}

/// CRC-8/SMBUS (polynomial `0x07`, init `0`).
pub fn crc8(bytes: &[u8]) -> u8 {
    let mut crc = 0u8;
    for &byte in bytes {
        crc ^= byte;
        for _ in 0..8 {
            crc = if crc & 0x80 != 0 {
                (crc << 1) ^ 0x07
            } else {
                crc << 1
            };
        }
    }
    crc
}

/// Encode `ip` into a complete RTC record. Rejects invalid or overlong values.
///
/// Firmware persistence should still clear the magic first and write the magic
/// last so a power loss cannot leave a trusted torn record.
pub fn encode_saved_ip(
    ip: &str,
    record: &mut [u8; SAVED_IP_RECORD_LEN],
) -> Result<(), SavedIpError> {
    let bytes = ip.as_bytes();
    if bytes.len() >= SAVED_IP_LEN {
        return Err(SavedIpError::TooLong);
    }
    if !is_valid_ip(ip) {
        return Err(SavedIpError::InvalidIp);
    }

    record.fill(0);
    record[SAVED_IP_DATA_IDX..SAVED_IP_DATA_IDX + bytes.len()].copy_from_slice(bytes);
    record[SAVED_IP_LEN_IDX] = bytes.len() as u8;
    record[SAVED_IP_CRC_IDX] = crc8(bytes);
    record[SAVED_IP_MAGIC_IDX] = SAVED_IP_MAGIC;
    Ok(())
}

/// Decode and validate an RTC record, copying the IP text into `buf` and
/// returning it as a string. `buf` is only meaningful on success.
pub fn decode_saved_ip<'a>(
    record: &[u8; SAVED_IP_RECORD_LEN],
    buf: &'a mut [u8; SAVED_IP_LEN],
) -> Result<&'a str, SavedIpError> {
    if record[SAVED_IP_MAGIC_IDX] != SAVED_IP_MAGIC {
        return Err(SavedIpError::BadHeader);
    }

    let len = record[SAVED_IP_LEN_IDX] as usize;
    if len == 0 || len >= SAVED_IP_LEN {
        return Err(SavedIpError::BadLength);
    }

    buf[..len].copy_from_slice(&record[SAVED_IP_DATA_IDX..SAVED_IP_DATA_IDX + len]);
    if crc8(&buf[..len]) != record[SAVED_IP_CRC_IDX] {
        return Err(SavedIpError::BadChecksum);
    }

    let text = core::str::from_utf8(&buf[..len]).map_err(|_| SavedIpError::InvalidUtf8)?;
    if !is_valid_ip(text) {
        return Err(SavedIpError::InvalidIp);
    }
    Ok(text)
}

/// Reject empty values and the placeholder defaults shipped in
/// `.cargo/config.toml` so a release build cannot silently produce firmware
/// with dummy credentials.
pub const fn is_placeholder(value: &str) -> bool {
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

/// Whether `value` contains a colon (needed for Telegram `<id>:<secret>`).
pub const fn contains_colon(value: &str) -> bool {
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

/// Validate a Telegram bot token shape (`<id>:<secret>`, not a placeholder).
pub const fn is_valid_bot_token(value: &str) -> bool {
    !is_placeholder(value) && contains_colon(value)
}

/// Parse a decimal `u64` at compile time so an invalid value fails the build.
pub const fn parse_u64(text: &str) -> u64 {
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

#[cfg(test)]
mod tests {
    extern crate std;

    use super::*;
    use std::format;

    #[test]
    fn secret_debug_never_prints_value() {
        let token = Secret::new("123456:super-secret-token");
        let rendered = format!("{token:?}");
        assert_eq!(rendered, "<redacted>");
        assert!(!rendered.contains("super-secret-token"));
        assert!(!rendered.contains("123456"));
        assert_eq!(*token.expose(), "123456:super-secret-token");
    }

    #[test]
    fn ip_validation_accepts_v4_and_v6() {
        assert!(is_valid_ip("1.2.3.4"));
        assert!(is_valid_ip("255.255.255.255"));
        assert!(is_valid_ip("::1"));
        assert!(is_valid_ip("2001:db8::1"));
        assert!(is_valid_ip("::ffff:192.0.2.1"));
    }

    #[test]
    fn ip_validation_rejects_bad_values() {
        for bad in [
            "",
            " ",
            "1.2.3",
            "1.2.3.4.5",
            "256.1.1.1",
            "01.2.3.4",
            "1.2.3.4 ",
            "not-an-ip",
            "12345::",
        ] {
            assert!(!is_valid_ip(bad), "should reject {bad:?}");
        }
    }

    #[test]
    fn crc8_matches_smbus_check_value() {
        assert_eq!(crc8(b"123456789"), 0xF4);
        assert_eq!(crc8(b""), 0);
    }

    #[test]
    fn saved_ip_roundtrips_ipv4_and_ipv6() {
        for ip in ["192.168.1.10", "2001:db8::1"] {
            let mut record = [0u8; SAVED_IP_RECORD_LEN];
            encode_saved_ip(ip, &mut record).unwrap();
            assert_eq!(record[SAVED_IP_MAGIC_IDX], SAVED_IP_MAGIC);
            assert_eq!(record[SAVED_IP_LEN_IDX] as usize, ip.len());
            assert_eq!(record[SAVED_IP_CRC_IDX], crc8(ip.as_bytes()));

            let mut buf = [0u8; SAVED_IP_LEN];
            let decoded = decode_saved_ip(&record, &mut buf).unwrap();
            assert_eq!(decoded, ip);
        }
    }

    #[test]
    fn encode_rejects_too_long_and_invalid_ips() {
        let mut record = [0u8; SAVED_IP_RECORD_LEN];
        let too_long = "1".repeat(SAVED_IP_LEN);
        assert_eq!(
            encode_saved_ip(&too_long, &mut record),
            Err(SavedIpError::TooLong)
        );
        assert_eq!(
            encode_saved_ip("", &mut record),
            Err(SavedIpError::InvalidIp)
        );
        assert_eq!(
            encode_saved_ip("nope", &mut record),
            Err(SavedIpError::InvalidIp)
        );
    }

    #[test]
    fn decode_rejects_corrupt_records() {
        let mut buf = [0u8; SAVED_IP_LEN];
        let mut record = [0u8; SAVED_IP_RECORD_LEN];
        encode_saved_ip("10.0.0.1", &mut record).unwrap();

        let mut bad = record;
        bad[SAVED_IP_MAGIC_IDX] = 0;
        assert_eq!(
            decode_saved_ip(&bad, &mut buf),
            Err(SavedIpError::BadHeader)
        );

        let mut bad = record;
        bad[SAVED_IP_LEN_IDX] = 0;
        assert_eq!(
            decode_saved_ip(&bad, &mut buf),
            Err(SavedIpError::BadLength)
        );

        let mut bad = record;
        bad[SAVED_IP_LEN_IDX] = SAVED_IP_LEN as u8;
        assert_eq!(
            decode_saved_ip(&bad, &mut buf),
            Err(SavedIpError::BadLength)
        );

        let mut bad = record;
        bad[SAVED_IP_CRC_IDX] ^= 0xFF;
        assert_eq!(
            decode_saved_ip(&bad, &mut buf),
            Err(SavedIpError::BadChecksum)
        );

        let mut bad = record;
        bad[SAVED_IP_DATA_IDX] = 0xFF;
        assert_eq!(
            decode_saved_ip(&bad, &mut buf),
            Err(SavedIpError::BadChecksum)
        );

        // Correct checksum over non-UTF-8 bytes.
        let mut bad = [0u8; SAVED_IP_RECORD_LEN];
        bad[SAVED_IP_MAGIC_IDX] = SAVED_IP_MAGIC;
        bad[SAVED_IP_LEN_IDX] = 1;
        bad[SAVED_IP_DATA_IDX] = 0xFF;
        bad[SAVED_IP_CRC_IDX] = crc8(&[0xFF]);
        assert_eq!(
            decode_saved_ip(&bad, &mut buf),
            Err(SavedIpError::InvalidUtf8)
        );

        // Correct checksum over UTF-8 that is not an IP.
        let mut bad = [0u8; SAVED_IP_RECORD_LEN];
        bad[SAVED_IP_MAGIC_IDX] = SAVED_IP_MAGIC;
        bad[SAVED_IP_LEN_IDX] = 4;
        bad[SAVED_IP_DATA_IDX..SAVED_IP_DATA_IDX + 4].copy_from_slice(b"nope");
        bad[SAVED_IP_CRC_IDX] = crc8(b"nope");
        assert_eq!(
            decode_saved_ip(&bad, &mut buf),
            Err(SavedIpError::InvalidIp)
        );
    }

    #[test]
    fn placeholders_are_detected_case_insensitively() {
        for value in [
            "",
            "YOUR_WIFI_SSID",
            "YOUR_",
            "changeme",
            "CHANGEME",
            "Placeholder",
            "password",
            "PASSWORD",
        ] {
            assert!(is_placeholder(value), "should reject {value:?}");
        }
        for value in ["my-wifi", "Password123", "secure-secret", "YOURWIFI"] {
            assert!(!is_placeholder(value), "should accept {value:?}");
        }
    }

    #[test]
    fn bot_token_needs_non_placeholder_and_colon() {
        assert!(is_valid_bot_token("123456:ABC-def"));
        assert!(!is_valid_bot_token("123456ABC"));
        assert!(!is_valid_bot_token("YOUR_BOT_TOKEN:abc"));
        assert!(!is_valid_bot_token(""));
        assert!(!is_valid_bot_token("password"));
    }

    #[test]
    fn parse_u64_accepts_decimal_and_underscores() {
        assert_eq!(parse_u64("0"), 0);
        assert_eq!(parse_u64("3600"), 3600);
        assert_eq!(parse_u64("1_000_000"), 1_000_000);
    }

    #[test]
    #[should_panic = "expected a decimal integer"]
    fn parse_u64_rejects_non_digits() {
        let _ = parse_u64("12a");
    }

    #[test]
    #[should_panic = "expected a decimal integer"]
    fn parse_u64_rejects_empty_or_only_underscores() {
        let _ = parse_u64("__");
    }
}
