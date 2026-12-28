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

const TLS_RX_LEN: usize = 16_640;
const TLS_TX_LEN: usize = 4096;
const HTTP_RX_LEN: usize = 4096;

// Global static storage keeps the large buffers off both the task stack and
// the Rust task future. ConstStaticCell puts them in .bss without a stack copy.
static TLS_RX: ConstStaticCell<[u8; TLS_RX_LEN]> = ConstStaticCell::new([0; TLS_RX_LEN]);
static TLS_TX: ConstStaticCell<[u8; TLS_TX_LEN]> = ConstStaticCell::new([0; TLS_TX_LEN]);
static HTTP_RX: ConstStaticCell<[u8; HTTP_RX_LEN]> = ConstStaticCell::new([0; HTTP_RX_LEN]);
static TCP_STATE: ConstStaticCell<TcpState> = ConstStaticCell::new(TcpClientState::new());

#[derive(Debug)]
pub enum TelegramError {
    Http(reqwless::Error),
    Status(u16),
    Timeout,
}

impl From<reqwless::Error> for TelegramError {
    fn from(e: reqwless::Error) -> Self {
        TelegramError::Http(e)
    }
}

pub struct TelegramClient {
    stack: Stack<'static>,
    tcp_state: &'static TcpState,
    // References to global buffers; keep the struct itself tiny.
    tls_rx: &'static mut [u8; TLS_RX_LEN],
    tls_tx: &'static mut [u8; TLS_TX_LEN],
    http_rx: &'static mut [u8; HTTP_RX_LEN],
}

impl TelegramClient {
    pub fn new(stack: Stack<'static>) -> Self {
        Self {
            stack,
            tcp_state: TCP_STATE.take(),
            tls_rx: TLS_RX.take(),
            tls_tx: TLS_TX.take(),
            http_rx: HTTP_RX.take(),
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

        let tls_config = TlsConfig::new(
            tls_seed,
            &mut self.tls_rx[..],
            &mut self.tls_tx[..],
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
            config::TELEGRAM_BOT_TOKEN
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

        let response = request.send(&mut self.http_rx[..]).await?;
        let status = response.status.0;
        let resp_body = response.body().read_to_end().await?;
        let resp_text = core::str::from_utf8(resp_body).unwrap_or("<invalid UTF-8>");

        if status != 200 {
            error!("Telegram API error body: {resp_text}");
            return Err(TelegramError::Status(status));
        }

        info!("Telegram response: {resp_text}");
        Ok(())
    }
}
