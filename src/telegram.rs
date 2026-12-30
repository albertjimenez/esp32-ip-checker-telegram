//! Minimal Telegram Bot API client (HTTPS via embedded-tls).

use alloc::format;
use embassy_net::{
    Stack,
    dns::DnsSocket,
    tcp::client::{TcpClient, TcpClientState},
};
use embassy_time::{Duration, with_timeout};
use log::{error, info};
use reqwless::{
    client::{HttpClient, TlsConfig, TlsVerify},
    headers::ContentType,
    request::{Method, RequestBuilder},
};
use static_cell::ConstStaticCell;

use crate::config;

/// GoDaddy Root Certificate Authority - G2 (DER), the root CA for
/// `api.telegram.org`. Valid until 2037-12-31.
const ROOT_CERT: &[u8] = include_bytes!("../certs/root.der");

const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);

type TcpState = TcpClientState<1, 1500, 1500>;

pub const TLS_RX_LEN: usize = 16_640;
pub const TLS_TX_LEN: usize = 4096;
pub const HTTP_RX_LEN: usize = 4096;

// Global static storage keeps the large buffers off both the task stack and
// the Rust task future. ConstStaticCell puts them in .bss without a stack copy.
static TLS_RX: ConstStaticCell<[u8; TLS_RX_LEN]> = ConstStaticCell::new([0; TLS_RX_LEN]);
static TLS_TX: ConstStaticCell<[u8; TLS_TX_LEN]> = ConstStaticCell::new([0; TLS_TX_LEN]);
static HTTP_RX: ConstStaticCell<[u8; HTTP_RX_LEN]> = ConstStaticCell::new([0; HTTP_RX_LEN]);
static TCP_STATE: ConstStaticCell<TcpState> = ConstStaticCell::new(TcpClientState::new());

/// Shared TLS/HTTP buffers reused sequentially by the public-IP lookup and
/// Telegram client so only one set of large buffers lives in `.bss`.
pub struct TlsBuffers {
    pub tls_rx: &'static mut [u8; TLS_RX_LEN],
    pub tls_tx: &'static mut [u8; TLS_TX_LEN],
    pub http_rx: &'static mut [u8; HTTP_RX_LEN],
}

impl TlsBuffers {
    /// Take the global buffers. Call once per boot/task; panics if reused.
    pub fn take() -> Self {
        Self {
            tls_rx: TLS_RX.take(),
            tls_tx: TLS_TX.take(),
            http_rx: HTTP_RX.take(),
        }
    }
}

pub enum TelegramError {
    Http(reqwless::Error),
    Status(u16),
    Timeout,
}

/// Map reqwless errors to fixed labels so formatting/logging an error can
/// never include request URLs, headers, or the bot token.
fn http_error_kind(e: &reqwless::Error) -> &'static str {
    match e {
        reqwless::Error::Dns => "dns",
        reqwless::Error::Network(_) => "network",
        reqwless::Error::Codec => "codec",
        reqwless::Error::InvalidUrl(_) => "invalid-url",
        reqwless::Error::Tls(_) => "tls",
        reqwless::Error::BufferTooSmall => "buffer-too-small",
        reqwless::Error::AlreadySent => "already-sent",
        reqwless::Error::IncorrectBodyWritten => "incorrect-body-written",
        reqwless::Error::ConnectionAborted => "connection-aborted",
    }
}

impl core::fmt::Debug for TelegramError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Http(e) => f.debug_tuple("Http").field(&http_error_kind(e)).finish(),
            Self::Status(status) => f.debug_tuple("Status").field(status).finish(),
            Self::Timeout => f.write_str("Timeout"),
        }
    }
}

impl From<reqwless::Error> for TelegramError {
    fn from(e: reqwless::Error) -> Self {
        TelegramError::Http(e)
    }
}

pub struct TelegramClient {
    stack: Stack<'static>,
    tcp_state: &'static TcpState,
    buffers: TlsBuffers,
}

impl TelegramClient {
    pub fn new(stack: Stack<'static>, buffers: TlsBuffers) -> Self {
        Self {
            stack,
            tcp_state: TCP_STATE.take(),
            buffers,
        }
    }

    /// Send a plain-text message to the configured chat/channel.
    pub async fn send_message(&mut self, text: &str) -> Result<(), TelegramError> {
        match with_timeout(REQUEST_TIMEOUT, self.send_inner(text)).await {
            Ok(result) => {
                match &result {
                    Ok(()) => info!("Telegram message sent"),
                    Err(e) => error!("Telegram request failed: {e:?}"),
                }
                result
            }
            Err(_) => {
                error!("Telegram request timed out");
                Err(TelegramError::Timeout)
            }
        }
    }

    async fn send_inner(&mut self, text: &str) -> Result<(), TelegramError> {
        let mut seed_bytes = [0u8; 8];
        esp_hal::rng::Rng::new().read(&mut seed_bytes);
        let tls_seed = u64::from_le_bytes(seed_bytes);

        let TlsBuffers {
            tls_rx,
            tls_tx,
            http_rx,
        } = &mut self.buffers;
        let tls_config = TlsConfig::new(
            tls_seed,
            &mut tls_rx[..],
            &mut tls_tx[..],
            TlsVerify::Certificate {
                ca: ROOT_CERT,
                cert: None,
                key: None,
            },
        );

        let tcp_client = TcpClient::new(self.stack, self.tcp_state);
        let dns_client = DnsSocket::new(self.stack);
        let mut client = HttpClient::new_with_tls(&tcp_client, &dns_client, tls_config);

        let url = format!(
            "https://api.telegram.org/bot{}/sendMessage",
            *config::TELEGRAM_BOT_TOKEN.expose()
        );
        // The message only contains an IP address, so no JSON escaping is needed.
        let body = format!(
            r#"{{"chat_id":"{}","text":"{}"}}"#,
            config::TELEGRAM_CHAT_ID,
            text
        );

        let mut request = client
            .request(Method::POST, &url)
            .await?
            .body(body.as_bytes())
            .content_type(ContentType::ApplicationJson);

        let response = request.send(&mut http_rx[..]).await?;
        let status = response.status.0;
        let resp_body = response.body().read_to_end().await?;

        if status != 200 {
            // Avoid logging the response body: keep logs small and safe to share.
            error!(
                "Telegram API returned HTTP {status} ({} byte response)",
                resp_body.len()
            );
            return Err(TelegramError::Status(status));
        }

        info!("Telegram message accepted (HTTP {status})");
        Ok(())
    }
}
