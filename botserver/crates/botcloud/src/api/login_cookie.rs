//! Domain-scoped `gb-access-token` cookie for a successful cloud login.
//!
//! # Why the login response sets the suite cookie
//!
//! `/api/auth/suite-sso` already sets `gb-access-token` `HttpOnly`, but without
//! a `Domain`, so the cookie is host-only: signing in at `login.generalbots.org`
//! left `pragmatismo.generalbots.org` anonymous and the frontend had to carry
//! the JWT in the URL. A successful login therefore also sets the same cookie
//! scoped to the configured platform domain, so every sibling host is
//! authenticated by the cookie alone and no token ever needs to travel in a
//! URL.
//!
//! # Trust rule
//!
//! The `Domain` value is never derived from the request: it is the configured
//! parent (`GB_SSO_COOKIE_DOMAIN`, default `generalbots.org`) and is only used
//! when the request host is that parent or a true subdomain of it, checked with
//! a strict label-boundary suffix match. `evilgeneralbots.org` and
//! `generalbots.org.evil.example` therefore stay host-only, and a host outside
//! the platform gets the previous host-only behaviour.
//!
//! The request host arrives as `x-forwarded-host`: botui proxies `/api/*` to
//! botserver and replaces the `Host` header with the backend address, keeping
//! the browser's value in `x-forwarded-host` (`ui_server/proxy.rs`). `Host` is
//! the fallback for direct (non-proxied) deployments.

use axum::{
    http::{header, HeaderMap, HeaderValue},
    response::{IntoResponse, Response},
    Json,
};
use botsecurity_auth::sso_cookie::{request_host, sso_cookie_domain_for_host};

/// Name of the credential cookie shared by every host under the platform domain.
const SSO_COOKIE_NAME: &str = botsecurity_auth::sso_cookie::ACCESS_TOKEN_COOKIE;
/// The login JWT lives for seven days; the cookie must not outlive it.
pub(super) const LOGIN_TOKEN_TTL_SECS: u64 = 86400 * 7;

/// Build the `Set-Cookie` value for a successful login.
///
/// The cookie is always `HttpOnly`/`Secure`/`SameSite=Lax`; `Domain` is added
/// only for a verified host under the configured parent, so a foreign host
/// keeps a host-only cookie instead of broadcasting it domain-wide. The scope
/// rule lives in `botsecurity_auth::sso_cookie` so login and logout cannot
/// disagree about which cookie they mean.
fn login_session_cookie(token: &str, host: Option<&str>) -> Option<HeaderValue> {
    let mut value = format!(
        "{SSO_COOKIE_NAME}={token}; Path=/; Max-Age={LOGIN_TOKEN_TTL_SECS}; HttpOnly; Secure; SameSite=Lax"
    );
    if let Some(domain) = sso_cookie_domain_for_host(host) {
        value.push_str(&format!("; Domain={domain}"));
    }
    HeaderValue::from_str(&value).ok()
}

/// Successful login response: the session token, the profile and the caller's
/// workspace landing URL, plus the domain-scoped session cookie.
pub(super) fn login_success_response(
    token: &str,
    host: Option<&str>,
    claim_email: &str,
    user_name: &str,
    is_new: bool,
    workspace_url: Option<&str>,
) -> Response {
    let cookie_scoped = sso_cookie_domain_for_host(host).is_some();
    let mut body = serde_json::json!({
        "status": "ok",
        "email": claim_email,
        "name": user_name,
        "is_new": is_new,
        "workspace_url": workspace_url,
    });
    // The body is JavaScript-readable. On a cookie-domain host the HttpOnly
    // `Set-Cookie` is the credential; echoing the same JWT here would hand a
    // copy back to the page and defeat the cookie-only contract. Hosts outside
    // the domain keep the token for the legacy fragment hand-off.
    if !cookie_scoped {
        body["token"] = serde_json::Value::String(token.to_string());
    }
    match login_session_cookie(token, host) {
        Some(cookie) => ([(header::SET_COOKIE, cookie)], Json(body)).into_response(),
        None => Json(body).into_response(),
    }
}

/// The request host used for cookie scoping, if the request carries one.
pub(super) fn scoping_host(headers: &HeaderMap) -> Option<String> {
    request_host(headers)
}

#[cfg(test)]
mod sso_cookie_tests {
    use super::*;

    #[test]
    fn cookie_is_httponly_secure_and_domain_scoped() {
        let cookie = login_session_cookie("TOKEN", Some("login.generalbots.org"))
            .expect("cookie value")
            .to_str()
            .expect("ascii")
            .to_string();
        assert!(cookie.starts_with("gb-access-token=TOKEN; Path=/;"));
        assert!(cookie.contains("HttpOnly"));
        assert!(cookie.contains("Secure"));
        assert!(cookie.contains("SameSite=Lax"));
        assert!(cookie.contains("Domain=.generalbots.org"));
        assert!(cookie.contains("Max-Age=604800"));

        let host_only = login_session_cookie("TOKEN", Some("localhost:5000"))
            .expect("cookie value")
            .to_str()
            .expect("ascii")
            .to_string();
        assert!(!host_only.contains("Domain="), "{host_only}");
    }

    #[test]
    fn scoping_host_reads_the_browser_facing_name() {
        let mut headers = HeaderMap::new();
        headers.insert(
            "x-forwarded-host",
            HeaderValue::from_static("pragmatismo.generalbots.org, proxy.internal"),
        );
        assert_eq!(
            scoping_host(&headers).as_deref(),
            Some("pragmatismo.generalbots.org")
        );
    }

    #[tokio::test]
    async fn cookie_scoped_login_does_not_echo_the_token_to_javascript() {
        let response = login_success_response(
            "TOKEN",
            Some("login.generalbots.org"),
            "person@example.test",
            "Person",
            false,
            Some("https://pragmatismo.generalbots.org"),
        );
        let body = axum::body::to_bytes(response.into_body(), 64 * 1024)
            .await
            .expect("response body");
        let text = String::from_utf8(body.to_vec()).expect("utf8");
        assert!(!text.contains("TOKEN"), "{text}");
        assert!(text.contains("workspace_url"), "{text}");
    }

    #[tokio::test]
    async fn host_outside_the_cookie_domain_keeps_the_token_fallback() {
        let response = login_success_response(
            "TOKEN",
            Some("localhost"),
            "person@example.test",
            "Person",
            false,
            None,
        );
        let body = axum::body::to_bytes(response.into_body(), 64 * 1024)
            .await
            .expect("response body");
        let text = String::from_utf8(body.to_vec()).expect("utf8");
        assert!(text.contains("\"token\":\"TOKEN\""), "{text}");
    }
}
