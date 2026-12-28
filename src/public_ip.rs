//! Fetch the router's public IPv4 address from an HTTP service.

use alloc::string::String;
use embassy_net::{
    Stack,
    dns::DnsSocket,
    tcp::client::{TcpClient, TcpClientState},
};
use embassy_time::{Duration, with_timeout};
use reqwless::{
    client::HttpClient,
    request::{Method, RequestBuilder},
};

/// Plain-HTTP endpoint that echoes the caller's public IP as text.
const IP_URL: &str = "http://api.ipify.org";
const IP_HOST: &str = "api.ipify.org";

pub type TcpState = TcpClientState<1, 1500, 1500>;

#[derive(Debug)]
pub enum PublicIpError {
    Http(reqwless::Error),
    Timeout,
    Empty,
    Invalid,
}

/// Perform an HTTP GET to `api.ipify.org` and return the trimmed IP string.
pub async fn fetch(
    stack: Stack<'static>,
    tcp_state: &'static TcpState,
) -> Result<String, PublicIpError> {
    with_timeout(Duration::from_secs(15), fetch_inner(stack, tcp_state))
        .await
        .map_err(|_| PublicIpError::Timeout)?
}

async fn fetch_inner(
    stack: Stack<'static>,
    tcp_state: &'static TcpState,
) -> Result<String, PublicIpError> {
    let tcp_client = TcpClient::new(stack, tcp_state);
    let dns_socket = DnsSocket::new(stack);
    let mut client = HttpClient::new(&tcp_client, &dns_socket);

    // Shared header/body receive buffer (response body is small, e.g. "1.2.3.4").
    let mut rx_buf = [0u8; 512];

    let request = client
        .request(Method::GET, IP_URL)
        .await
        .map_err(PublicIpError::Http)?;
    let mut request = request.headers(&[("Host", IP_HOST), ("Connection", "close")]);

    let response = request
        .send(&mut rx_buf)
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

/// Guard against HTML error pages or other unexpected content. Accepts the
/// textual forms of IPv4 and IPv6 addresses (length-limited).
pub fn is_valid_ip(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 64
        && text
            .bytes()
            .all(|b| b.is_ascii_hexdigit() || b == b'.' || b == b':')
}
