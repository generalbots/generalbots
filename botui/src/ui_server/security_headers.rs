//! BotUI-only refinement of the shared IMP-09 header layer (#2376).
//!
//! `harden()` in `mod.rs` applies `with_security_headers()` — the exact layer
//! botserver uses — to the suite (:3000), cloud (:4000) and login (:5000)
//! routers. This module keeps the two BotUI rollout rules that a shared,
//! transport-agnostic layer cannot express:
//!
//! * CSP is delivered as `Content-Security-Policy-Report-Only`. The suite still
//!   ships roughly a thousand inline `on*=` handlers (tracked by the
//!   `check-suite-assets inline-handlers` ratchet), so enforcing
//!   `script-src 'self'` today would blank the app. Report-only gives us the
//!   violations without breaking chat, Drive or the desktop shell.
//!   A handler-scoped policy that carries `sandbox` (a published WebA document
//!   proxied through `/render`) is the one exception: downgrading it would drop
//!   the sandbox and hand user-authored HTML the suite origin (#3078).
//! * HSTS is emitted only when the request arrived over TLS. BotUI listens on
//!   plain HTTP behind a TLS-terminating proxy, so the proxy's
//!   `X-Forwarded-Proto: https` is the signal; plain-HTTP local dev must never
//!   pin the host to HTTPS.

use axum::{
    extract::Request,
    http::{header, HeaderMap, HeaderName, HeaderValue},
    middleware::Next,
    response::Response,
};
use botsecurity_core::headers::SecurityHeadersConfig;

static X_FORWARDED_PROTO: HeaderName = HeaderName::from_static("x-forwarded-proto");

/// Frame protection stays effective while `frame-ancestors` lives only in a
/// report-only CSP: `DENY` would also break same-origin previews.
const FRAME_OPTIONS: &str = "SAMEORIGIN";

/// Builds the browser-facing profile consumed by the shared header layer.
///
/// The shared permissions policy deliberately delegates the browser features
/// used by the suite to `(self)`: Weather needs geolocation, while chat voice,
/// camera capture and Meet use `getUserMedia` (`suite/chat/modules/76_voice.js`,
/// `77_camera.js` and `suite/meet/`). Other sensors remain disabled.
pub fn ui_security_headers_config() -> SecurityHeadersConfig {
    SecurityHeadersConfig::from_env()
        .with_frame_options(FRAME_OPTIONS)
        .with_permissions_policy(
            "accelerometer=(), camera=(self), geolocation=(self), gyroscope=(), \
             magnetometer=(), microphone=(self), payment=(), usb=()",
        )
}

/// Rewrites the shared layer's output after the response has been produced, so
/// every status — 200, static 404, proxy error and fallback — is covered.
pub async fn ui_header_policy(request: Request, next: Next) -> Response {
    let tls = request.uri().scheme_str() == Some("https")
        || forwarded_proto_is_https(request.headers().get(&X_FORWARDED_PROTO));
    let mut response = next.run(request).await;
    let headers = response.headers_mut();

    // The suite pages keep their report-only rollout; a proxied published
    // document (`/render/*`) ships a handler-scoped `sandbox` policy that is
    // the only thing keeping its user-authored HTML off the suite origin.
    if !has_enforcing_sandbox(headers) {
        if let Some(csp) = headers.remove(header::CONTENT_SECURITY_POLICY) {
            // Relative endpoints keep reports on the current origin even
            // behind TLS termination. Never interpolate a client Host header.
            let csp = csp
                .to_str()
                .ok()
                .and_then(|policy| {
                    HeaderValue::from_str(&format!(
                        "{}; report-uri /csp-report; report-to gb-csp",
                        policy.trim_end_matches(';')
                    ))
                    .ok()
                })
                .unwrap_or(csp);
            headers.append(
                HeaderName::from_static("reporting-endpoints"),
                HeaderValue::from_static("gb-csp=\"/csp-report\""),
            );
            headers.insert(
                HeaderName::from_static("content-security-policy-report-only"),
                csp,
            );
        }
    }

    if !tls {
        headers.remove(header::STRICT_TRANSPORT_SECURITY);
    }

    response
}

/// Each field can carry an independent policy. An intermediary can also
/// combine the fields with commas. Preserve all enforcing policies as a set
/// when any of them isolates the document.
fn has_enforcing_sandbox(headers: &HeaderMap) -> bool {
    headers
        .get_all(header::CONTENT_SECURITY_POLICY)
        .iter()
        .any(policy_carries_sandbox)
}

fn policy_carries_sandbox(value: &HeaderValue) -> bool {
    value
        .as_bytes()
        .split(|&byte| matches!(byte, b';' | b','))
        .any(|directive| {
            directive
                .split(u8::is_ascii_whitespace)
                .find(|part| !part.is_empty())
                .is_some_and(|name| name.eq_ignore_ascii_case(b"sandbox"))
        })
}

/// Proxies may set a chain such as `https, http`; any hop over HTTPS is enough.
fn forwarded_proto_is_https(value: Option<&HeaderValue>) -> bool {
    value.and_then(|raw| raw.to_str().ok()).is_some_and(|raw| {
        raw.split(',')
            .any(|hop| hop.trim().eq_ignore_ascii_case("https"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forwarded_proto_accepts_https_and_chains() {
        assert!(forwarded_proto_is_https(Some(&HeaderValue::from_static(
            "https"
        ))));
        assert!(forwarded_proto_is_https(Some(&HeaderValue::from_static(
            "https, http"
        ))));
        assert!(!forwarded_proto_is_https(Some(&HeaderValue::from_static(
            "http"
        ))));
        assert!(!forwarded_proto_is_https(None));
    }

    #[test]
    fn ui_profile_pins_the_issue_headers() {
        let config = ui_security_headers_config();
        assert_eq!(config.x_frame_options.as_deref(), Some(FRAME_OPTIONS));
        assert!(config.content_security_policy.is_some());
        let policy = config.permissions_policy.as_deref().unwrap_or_default();
        assert!(policy.contains("geolocation=(self)"));
        assert!(policy.contains("camera=(self)"));
        assert!(policy.contains("microphone=(self)"));
    }

    #[test]
    fn sandbox_is_preserved_across_distinct_and_combined_policy_fields() {
        let mut headers = HeaderMap::new();
        headers.append(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static("default-src 'self'"),
        );
        assert!(!has_enforcing_sandbox(&headers));
        headers.append(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static("SaNdBoX allow-scripts"),
        );
        assert!(has_enforcing_sandbox(&headers));
        headers.insert(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static("default-src 'self',  sandbox allow-forms"),
        );
        assert!(has_enforcing_sandbox(&headers));
        headers.insert(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static("report-uri /sandbox, script-src 'self'"),
        );
        assert!(!has_enforcing_sandbox(&headers));
    }

    #[test]
    fn published_documents_keep_their_enforcing_sandbox() {
        // Exactly what botweba serves for `/render/{slug}`.
        let published = HeaderValue::from_static(
            "sandbox allow-scripts allow-forms; default-src 'none'; \
             style-src 'self' 'unsafe-inline'; form-action 'self'",
        );
        assert!(policy_carries_sandbox(&published));

        let suite = HeaderValue::from_static("default-src 'self'; script-src 'self'");
        assert!(!policy_carries_sandbox(&suite));
        // No prefix matching: only the directive name counts.
        let lookalike = HeaderValue::from_static("default-src 'none'; sandboxed-thing 'self'");
        assert!(!policy_carries_sandbox(&lookalike));
        assert!(!policy_carries_sandbox(&HeaderValue::from_static("")));
    }
}
