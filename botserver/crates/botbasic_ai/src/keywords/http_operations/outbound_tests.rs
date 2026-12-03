//! Outbound-policy tests for the HTTP-shaped keywords (#3176).
//!
//! Every case is offline: a blocked target is refused by
//! [`validate_url_ssrf_strict`] before a client exists, so no test leaves the
//! host and no DNS lookup is required.

use super::*;
use botsecurity::validation::SsrfErrorKind;

/// `None` when the request went out; the typed rejection otherwise.
async fn rejection(url: &str) -> Option<SsrfErrorKind> {
    let body = b"{}".to_vec();
    match send_user_request(Method::POST, url, HeaderMap::new(), Some(body)).await {
        Ok(_) => None,
        Err(error) => Some(error.kind()),
    }
}

async fn rejection_text(url: &str) -> String {
    match send_user_request(Method::POST, url, HeaderMap::new(), None).await {
        Ok(_) => String::new(),
        Err(error) => error.to_string(),
    }
}

#[tokio::test]
async fn loopback_is_refused_with_a_typed_error() {
    for url in [
        "http://127.0.0.1/",
        "http://127.0.0.1:8080/api/product",
        "http://[::1]/",
        "http://[::1]:5858/health",
        "http://[::ffff:127.0.0.1]/",
    ] {
        assert_eq!(
            rejection(url).await,
            Some(SsrfErrorKind::BlockedAddress),
            "{url} must be refused"
        );
    }
}

#[tokio::test]
async fn private_ranges_are_refused_with_a_typed_error() {
    for url in [
        "http://10.0.0.1/",
        "http://10.255.255.254/vault",
        "http://172.16.0.10/",
        "http://192.168.1.10:5432/",
    ] {
        assert_eq!(
            rejection(url).await,
            Some(SsrfErrorKind::BlockedAddress),
            "{url} must be refused"
        );
    }
}

#[tokio::test]
async fn cloud_metadata_is_refused_with_a_typed_error() {
    for url in [
        "http://169.254.169.254/latest/meta-data/iam/security-credentials/",
        "http://metadata.google.internal/computeMetadata/v1/",
        "http://[fe80::1]/",
    ] {
        let kind = rejection(url).await;
        assert!(
            matches!(
                kind,
                Some(SsrfErrorKind::BlockedAddress) | Some(SsrfErrorKind::BlockedHost)
            ),
            "{url} refused as {kind:?}"
        );
    }
}

#[tokio::test]
async fn a_control_plane_port_is_refused() {
    assert_eq!(
        rejection("http://example.com:5432/").await,
        Some(SsrfErrorKind::BlockedPort)
    );
}

#[tokio::test]
async fn a_refused_target_never_opens_a_connection() {
    // The listener is the only address the test could reach: if the guard
    // worked by connecting and then rejecting, the SYN would already be here.
    let listener = match std::net::TcpListener::bind("127.0.0.1:0") {
        Ok(listener) => listener,
        Err(e) => {
            log::warn!("skipping socket assertion: cannot bind loopback: {e}");
            return;
        }
    };
    assert!(
        listener.set_nonblocking(true).is_ok(),
        "non-blocking accept"
    );
    let port = match listener.local_addr() {
        Ok(addr) => addr.port(),
        Err(e) => {
            log::warn!("skipping socket assertion: no local address: {e}");
            return;
        }
    };

    let url = format!("http://127.0.0.1:{port}/internal");
    assert_eq!(
        rejection(&url).await,
        Some(SsrfErrorKind::BlockedAddress),
        "loopback must be refused"
    );
    assert!(
        listener.accept().is_err(),
        "no connection may reach a refused target"
    );
}

#[tokio::test]
async fn the_rejection_text_is_generic() {
    // `Display` is what the keyword returns to the chat: it must not echo the
    // target, only the policy reason.
    let message = rejection_text("http://169.254.169.254/latest/meta-data/").await;
    assert!(message.contains("cannot be fetched"), "{message}");
    assert!(!message.contains("169.254"), "{message}");
}

#[test]
fn a_normal_json_body_is_returned_unchanged() {
    let body = br#"{"ok":true,"id":7}"#;
    let (text, truncated) = bounded_text(body, false);
    assert_eq!(text, r#"{"ok":true,"id":7}"#);
    assert!(!truncated);
}

#[test]
fn an_oversized_body_is_capped_and_flagged() {
    let body = vec![b'a'; MAX_RETURNED_BYTES + 1];
    let (text, truncated) = bounded_text(&body, false);
    assert!(truncated);
    assert_eq!(text.len(), MAX_RETURNED_BYTES);
}

#[test]
fn the_cap_does_not_split_a_multibyte_character() {
    let mut body = vec![b'a'; MAX_RETURNED_BYTES - 1];
    body.extend_from_slice("é".as_bytes());
    let (text, truncated) = bounded_text(&body, false);
    assert!(truncated);
    assert_eq!(text.len(), MAX_RETURNED_BYTES - 1);
    assert!(text.chars().all(|c| c == 'a'), "no broken character");
}

#[test]
fn an_upstream_truncation_is_propagated() {
    let (text, truncated) = bounded_text(b"partial", true);
    assert_eq!(text, "partial");
    assert!(truncated);
}
