//! The one outbound request used by every HTTP-shaped BASIC keyword (#3176).
//!
//! `POST`, `PUT`, `PATCH`, `DELETE HTTP`, `GRAPHQL` and `SOAP` all build their
//! request here. A keyword added later must not create its own
//! `reqwest::Client`: the whole guarantee (public http(s) only, no redirects,
//! capped body) lives in this module so a new keyword cannot skip it.
//!
//! The gates are the ones behind `botsecurity::validation::fetch_user_url`
//! (#2131), applied in the same order. `fetch_user_url` itself is GET-only, so
//! it cannot carry a POST/PUT/SOAP payload — this module reproduces its policy
//! with the same primitives instead of bypassing it:
//!
//! 1. [`validate_url_ssrf_strict`] — scheme, userinfo, host and control-plane
//!    ports, plus literal or encoded non-global addresses;
//! 2. [`resolve_checked`] — **every** DNS answer must be global;
//! 3. `redirect::Policy::none()` — a redirect is refused, never followed, so no
//!    hop can reach an internal address;
//! 4. the peer address is checked after connecting, which closes the DNS
//!    rebinding window between step 2 and the TCP connection;
//! 5. the body is capped while reading and capped again before it is rendered
//!    back into the chat.
//!
//! Rejections are typed ([`SsrfError`]) and only ever render the generic
//! `Display` text; [`SsrfError::detail`] is for `log::warn!` only.

use super::*;
use botsecurity::validation::{
    is_blocked_address, resolve_checked, validate_url_ssrf_strict, FetchPolicy, SsrfError,
    SsrfErrorKind,
};

/// Ceiling for the bytes kept from one response body.
pub(crate) const MAX_BODY_BYTES: usize = 256 * 1024;

/// Ceiling for the bytes rendered back into the BASIC result / chat.
pub(crate) const MAX_RETURNED_BYTES: usize = 16 * 1024;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(60);

/// A response that passed the outbound policy.
pub(crate) struct OutboundResponse {
    pub status: u16,
    pub headers: HashMap<String, String>,
    pub body: Vec<u8>,
    /// True when [`MAX_BODY_BYTES`] cut the body while it was being read.
    pub truncated: bool,
}

fn is_redirect(status: u16) -> bool {
    matches!(status, 301 | 302 | 303 | 307 | 308)
}

/// Appends what fits and reports whether anything was discarded.
fn append_capped(body: &mut Vec<u8>, chunk: &[u8], max_bytes: usize) -> bool {
    if body.len().saturating_add(chunk.len()) > max_bytes {
        let remaining = max_bytes.saturating_sub(body.len());
        body.extend_from_slice(&chunk[..remaining]);
        true
    } else {
        body.extend_from_slice(chunk);
        false
    }
}

async fn read_capped(
    mut response: reqwest::Response,
    max_bytes: usize,
) -> Result<(Vec<u8>, bool), SsrfError> {
    let mut body: Vec<u8> = Vec::with_capacity(max_bytes.min(64 * 1024));
    let mut truncated = false;
    loop {
        let chunk = response
            .chunk()
            .await
            .map_err(|e| SsrfError::new(SsrfErrorKind::Transport, format!("body read: {e}")))?;
        let Some(chunk) = chunk else { break };
        if append_capped(&mut body, &chunk, max_bytes) {
            truncated = true;
            break;
        }
    }
    Ok((body, truncated))
}

fn response_headers(response: &reqwest::Response) -> HashMap<String, String> {
    response
        .headers()
        .iter()
        .map(|(name, value)| {
            (
                name.to_string(),
                value.to_str().unwrap_or_default().to_string(),
            )
        })
        .collect()
}

/// Sends one request to a caller-supplied URL after the full SSRF policy.
///
/// Every HTTP-shaped keyword in this crate must call this function (directly
/// or through [`super::execute_http_request`]). The URL is validated before a
/// client is built, so a refused target never opens a socket.
pub(crate) async fn send_user_request(
    method: Method,
    url: &str,
    headers: HeaderMap,
    body: Option<Vec<u8>>,
) -> Result<OutboundResponse, SsrfError> {
    let parsed = validate_url_ssrf_strict(url)?;
    resolve_checked(&parsed).await?;

    let policy = FetchPolicy::default()
        .with_timeout(REQUEST_TIMEOUT)
        .with_max_bytes(MAX_BODY_BYTES);

    let client = Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(policy.timeout)
        .connect_timeout(CONNECT_TIMEOUT)
        .user_agent(policy.user_agent.clone())
        .build()
        .map_err(|e| SsrfError::new(SsrfErrorKind::Transport, format!("http client: {e}")))?;

    let mut request = client.request(method.clone(), parsed).headers(headers);
    if let Some(bytes) = body {
        request = request.body(bytes);
    }

    let response = request.send().await.map_err(|e| {
        SsrfError::new(
            SsrfErrorKind::Transport,
            format!("{method} request failed: {e}"),
        )
    })?;

    if let Some(peer) = response
        .remote_addr()
        .filter(|peer| is_blocked_address(peer.ip()))
    {
        return Err(SsrfError::new(
            SsrfErrorKind::DnsRebinding,
            format!("connected peer {peer} is non-global"),
        ));
    }

    let status = response.status().as_u16();
    if is_redirect(status) {
        // `Policy::none()` already means no hop is followed; refusing the
        // response outright makes that guarantee observable to the caller.
        return Err(SsrfError::new(
            SsrfErrorKind::InvalidRedirect,
            format!("HTTP {status} redirect is not followed"),
        ));
    }

    let headers = response_headers(&response);
    let (body, truncated) = read_capped(response, policy.max_bytes).await?;
    Ok(OutboundResponse {
        status,
        headers,
        body,
        truncated,
    })
}

/// UTF-8 text of a response body, capped at [`MAX_RETURNED_BYTES`].
///
/// Returns the text and whether anything was dropped, so the keyword can flag
/// it in the result instead of silently echoing an unbounded body into the
/// chat. The cut is moved back to a character boundary, so the returned text
/// never starts with a replacement character caused by this truncation.
pub(crate) fn bounded_text(body: &[u8], truncated_upstream: bool) -> (String, bool) {
    let cut = body.len().min(MAX_RETURNED_BYTES);
    let mut boundary = cut;
    while boundary > 0 && boundary < body.len() && body[boundary] & 0xC0 == 0x80 {
        boundary -= 1;
    }
    let text = String::from_utf8_lossy(&body[..boundary]).to_string();
    (text, truncated_upstream || cut < body.len())
}
