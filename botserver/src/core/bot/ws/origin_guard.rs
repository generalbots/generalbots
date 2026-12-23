//! #2704 — WebSockets carry ambient browser cookies. Check every supplied
//! Origin before upgrading. Clients without an Origin (including the native
//! desktop sidecar) use the normal session and bot authorization checks.

use axum::http::{header, uri::Authority, HeaderMap};
use botsecurity::cors::{resolve_origin_policy, OriginPolicy};

pub(crate) fn upgrade_allowed(headers: &HeaderMap) -> bool {
    let mut origins = headers.get_all(header::ORIGIN).iter();
    let Some(value) = origins.next() else {
        return true;
    };
    let Ok(origin) = value.to_str() else {
        return false;
    };
    if origins.next().is_some() || headers.get_all(header::HOST).iter().count() > 1 {
        return false;
    }
    let host = headers.get(header::HOST).and_then(|value| value.to_str().ok());
    origin_allowed(Some(origin), host, &botsecurity::cors::get_cors_allowed_origins())
}

fn authority(value: &str) -> Option<Authority> {
    if value.is_empty() || value.contains('@') || value.contains("..") || value.ends_with(':') {
        return None;
    }
    let parsed = value.parse::<Authority>().ok()?;
    let suffix = value.strip_prefix(parsed.host())?;
    if parsed.host().is_empty() || (!suffix.is_empty() && parsed.port_u16().is_none()) {
        return None;
    }
    Some(parsed)
}

fn origin_allowed(origin: Option<&str>, host: Option<&str>, configured: &[String]) -> bool {
    let Some(origin) = origin else { return true };
    let (raw, default_port) = if let Some(rest) = origin.strip_prefix("https://") {
        (rest, 443)
    } else if let Some(rest) = origin.strip_prefix("http://") {
        (rest, 80)
    } else {
        return false;
    };
    let Some(source) = authority(raw) else { return false };
    if let Some(target) = host.and_then(authority) {
        if source.host().eq_ignore_ascii_case(target.host())
            && source.port_u16().unwrap_or(default_port) == target.port_u16().unwrap_or(default_port)
        {
            return true;
        }
        // The desktop UI and local stack can run on distinct loopback ports.
        if is_loopback_host(source.host()) && is_loopback_host(target.host()) {
            return true;
        }
    }
    match resolve_origin_policy(configured) {
        OriginPolicy::Allowlist(allowed) => allowed.iter().any(|entry| entry == origin),
        // The HTTP development wildcard explicitly excludes credentials.
        OriginPolicy::Deny | OriginPolicy::AnyNoCredentials => false,
    }
}

fn is_loopback_host(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost") || matches!(host, "127.0.0.1" | "[::1]" | "::1")
}

#[cfg(test)]
mod tests {
    use super::{header, origin_allowed, upgrade_allowed, HeaderMap};

    #[test]
    fn hostile_origin_is_rejected() {
        let configured = vec!["https://suite.example.org".to_string()];
        assert!(!origin_allowed(
            Some("https://evil.example"),
            Some("chat.example.com"),
            &configured
        ));
    }

    #[test]
    fn same_origin_is_allowed() {
        assert!(origin_allowed(
            Some("https://chat.example.com"),
            Some("chat.example.com"),
            &[]
        ));
    }

    #[test]
    fn loopback_desktop_origin_is_allowed() {
        assert!(origin_allowed(
            Some("http://localhost:3000"),
            Some("localhost:8080"),
            &[]
        ));
        assert!(origin_allowed(
            Some("http://127.0.0.1:3000"),
            Some("127.0.0.1:8080"),
            &[]
        ));
    }

    #[test]
    fn configured_origin_is_allowed() {
        let configured = vec![" https://suite.example.org ".to_string()];
        assert!(origin_allowed(
            Some("https://suite.example.org"),
            Some("api.example.org"),
            &configured
        ));
    }

    #[test]
    fn missing_origin_is_allowed() {
        assert!(origin_allowed(None, Some("chat.example.com"), &[]));
        assert!(!origin_allowed(Some(""), Some("chat.example.com"), &[]));
    }

    #[test]
    fn browser_origin_requires_a_matching_authority_or_exact_allowlist_entry() {
        let host = Some("chat.example.com");
        assert!(origin_allowed(Some("https://chat.example.com:443"), host, &[]));
        assert!(!origin_allowed(Some("https://chat.example.com:8443"), host, &[]));
        assert!(!origin_allowed(Some("http://localhost:3000"), host, &[]));
        assert!(origin_allowed(Some("http://[::1]:3000"), Some("[::1]:8080"), &[]));
        assert!(!origin_allowed(Some("https://chat.example.com/path"), host, &[]));
        assert!(!origin_allowed(Some("https://chat.example.com:invalid"), host, &[]));
    }

    #[test]
    fn ambiguous_origin_headers_are_never_treated_as_native_clients() {
        let mut headers = HeaderMap::new();
        headers.insert(header::HOST, axum::http::HeaderValue::from_static("chat.example.com"));
        headers.insert(header::COOKIE, axum::http::HeaderValue::from_static("session=fixture"));
        headers.append(header::ORIGIN, axum::http::HeaderValue::from_static("https://chat.example.com"));
        headers.append(header::ORIGIN, axum::http::HeaderValue::from_static("https://other.example.com"));
        assert!(!upgrade_allowed(&headers));
    }

    #[test]
    fn malformed_origin_is_rejected() {
        let configured = vec!["https://suite.example.org".to_string()];
        for hostile in [
            "javascript:alert(1)",
            "https://user@evil.example",
            "null",
            "https://evil.example/../chat",
            "data:text/html,<script>alert(1)</script>",
        ] {
            assert!(
                !origin_allowed(Some(hostile), Some("chat.example.com"), &configured),
                "origin must be rejected: {hostile}"
            );
        }
    }

    #[test]
    fn host_header_is_required_for_same_origin_when_not_loopback() {
        assert!(!origin_allowed(Some("https://chat.example.com"), None, &[]));
    }
}
