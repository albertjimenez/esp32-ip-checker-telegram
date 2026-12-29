//! Fetch the router's public IP address from an HTTPS service.

use alloc::string::String;
use core::net::IpAddr;
use embassy_net::{
    Stack,
    dns::DnsSocket,
    tcp::client::{TcpClient, TcpClientState},
};
use embassy_time::{Duration, with_timeout};
use reqwless::{
    client::{HttpClient, TlsConfig, TlsVerify},
    request::{Method, RequestBuilder},
};

use crate::telegram::TlsBuffers;

/// HTTPS endpoint that echoes the caller's public IP as text.
const IP_URL: &str = "https://api.ipify.org";
const IP_HOST: &str = "api.ipify.org";

/// GlobalSign Root CA (DER), the trust anchor for `api.ipify.org`.
/// Valid until 2028-01-28; see `SECURITY.md` for the CA rotation procedure.
const ROOT_CERT: &[u8] = include_bytes!("../certs/globalsign_root_ca.der");

pub type TcpState = TcpClientState<1, 1500, 1500>;

#[derive(Debug)]
pub enum PublicIpError {
    Http(reqwless::Error),
    Timeout,
    Empty,
    Invalid,
}

/// Perform an HTTPS GET to `api.ipify.org` and return the trimmed IP string.
pub async fn fetch(
    stack: Stack<'static>,
    tcp_state: &'static TcpState,
    buffers: &mut TlsBuffers,
) -> Result<String, PublicIpError> {
    with_timeout(
        Duration::from_secs(15),
        fetch_inner(stack, tcp_state, buffers),
    )
    .await
    .map_err(|_| PublicIpError::Timeout)?
}

async fn fetch_inner(
    stack: Stack<'static>,
    tcp_state: &'static TcpState,
    buffers: &mut TlsBuffers,
) -> Result<String, PublicIpError> {
    let mut seed_bytes = [0u8; 8];
    esp_hal::rng::Rng::new().read(&mut seed_bytes);
    let tls_seed = u64::from_le_bytes(seed_bytes);

    let TlsBuffers {
        tls_rx,
        tls_tx,
        http_rx,
    } = buffers;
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

    let tcp_client = TcpClient::new(stack, tcp_state);
    let dns_socket = DnsSocket::new(stack);
    let mut client = HttpClient::new_with_tls(&tcp_client, &dns_socket, tls_config);

    let request = client
        .request(Method::GET, IP_URL)
        .await
        .map_err(PublicIpError::Http)?;
    let mut request = request.headers(&[("Host", IP_HOST), ("Connection", "close")]);

    let response = request
        .send(&mut http_rx[..])
        .await
        .map_err(PublicIpError::Http)?;
    if response.status.0 != 200 {
        return Err(PublicIpError::Invalid);
    }

    let body = response
        .body()
        .read_to_end()
        .await
        .map_err(PublicIpError::Http)?;
    let text = core::str::from_utf8(body)
        .map_err(|_| PublicIpError::Invalid)?
        .trim();

    if text.is_empty() {
        return Err(PublicIpError::Empty);
    }
    if !is_valid_ip(text) {
        return Err(PublicIpError::Invalid);
    }

    Ok(String::from(text))
}

/// Validate that `text` is a syntactically valid IPv4 or IPv6 address.
pub fn is_valid_ip(text: &str) -> bool {
    text.parse::<IpAddr>().is_ok()
}
