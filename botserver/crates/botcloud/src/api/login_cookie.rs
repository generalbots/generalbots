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

/// Name of the credential cookie shared by every host under the platform domain.
const SSO_COOKIE_NAME: &str = "gb-access-token";
/// Env var naming the parent domain the SSO cookie is scoped to.
const SSO_COOKIE_DOMAIN_ENV: &str = "GB_SSO_COOKIE_DOMAIN";
/// Parent domain used when the env var is absent or empty.
const DEFAULT_SSO_COOKIE_DOMAIN: &str = "generalbots.org";
/// The login JWT lives for seven days; the cookie must not outlive it.
pub(super) const LOGIN_TOKEN_TTL_SECS: u64 = 86400 * 7;

/// Normalizes a cookie domain: no leading/trailing dot, lower case.
fn normalize_cookie_domain(raw: &str) -> String {
    raw.trim()
        .trim_start_matches('.')
        .trim_end_matches('.')
        .to_ascii_lowercase()
}

fn configured_sso_cookie_domain() -> String {
    std::env::var(SSO_COOKIE_DOMAIN_ENV)
        .ok()
        .map(|value| normalize_cookie_domain(&value))
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| DEFAULT_SSO_COOKIE_DOMAIN.to_string())
}

/// The request's host without port, scheme or userinfo.
///
/// The value is only used for the strict suffix check below, never copied into
/// a header verbatim.
fn request_host(headers: &HeaderMap) -> Option<String> {
    let raw = headers
        .get("x-forwarded-host")
        .or_else(|| headers.get(header::HOST))
        .and_then(|value| value.to_str().ok())?;
    // Proxies may append additional entries; the first is the browser-facing one.
    let first = raw.split(',').next()?.trim();
    if first.is_empty() {
        return None;
    }
    let after_scheme = first.rsplit_once("://").map_or(first, |(_, host)| host);
    let after_userinfo = after_scheme
        .rsplit_once('@')
        .map_or(after_scheme, |(_, host)| host);
    let without_port = if after_userinfo.starts_with('[') {
        // IPv6 literal: keep the address between the brackets.
        after_userinfo
            .split_once(']')
            .map(|(host, _)| host.trim_start_matches('['))
            .unwrap_or(after_userinfo)
    } else {
        after_userinfo.split(':').next().unwrap_or(after_userinfo)
    };
    let host = without_port.trim_end_matches('.').to_ascii_lowercase();
    (!host.is_empty()).then_some(host)
}

/// Cookie `Domain` value for a request host, or `None` for host-only scoping.
///
/// Only an exact match with the configured parent or a true subdomain of it
/// qualifies (`evilgeneralbots.org` and `generalbots.org.evil.example` do not).
fn cookie_domain_for_host(host: Option<&str>, parent: &str) -> Option<String> {
    let parent = normalize_cookie_domain(parent);
    if parent.is_empty() {
        return None;
    }
    let host = normalize_cookie_domain(host?);
    if host == parent || host.ends_with(&format!(".{parent}")) {
        Some(format!(".{parent}"))
    } else {
        None
    }
}

fn sso_cookie_domain_for_host(host: Option<&str>) -> Option<String> {
    cookie_domain_for_host(host, &configured_sso_cookie_domain())
}

/// Build the `Set-Cookie` value for a successful login.
///
/// The cookie is always `HttpOnly`/`Secure`/`SameSite=Lax`; `Domain` is added
/// only for a verified host under the configured parent, so a foreign host
/// keeps a host-only cookie instead of broadcasting it domain-wide.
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
    let body = serde_json::json!({
        "status": "ok",
        "token": token,
        "email": claim_email,
        "name": user_name,
        "is_new": is_new,
        "workspace_url": workspace_url,
    });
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
    fn parent_and_subdomains_are_scoped() {
        for host in [
            "generalbots.org",
            "login.generalbots.org",
            "pragmatismo.generalbots.org",
            "PRAGMATISMO.GENERALBOTS.ORG.",
        ] {
            assert_eq!(
                cookie_domain_for_host(Some(host), ".generalbots.org").as_deref(),
                Some(".generalbots.org"),
                "host: {host}"
            );
        }
    }

    #[test]
    fn lookalike_and_foreign_hosts_stay_host_only() {
        for host in [
            "evilgeneralbots.org",
            "generalbots.org.evil.example",
            "notgeneralbots.org",
            "localhost",
            "127.0.0.1",
        ] {
            assert_eq!(
                cookie_domain_for_host(Some(host), "generalbots.org"),
                None,
                "host: {host}"
            );
        }
        assert_eq!(cookie_domain_for_host(None, "generalbots.org"), None);
    }

    #[test]
    fn configured_parent_is_honoured() {
        assert_eq!(
            cookie_domain_for_host(Some("app.example.test"), ".Example.Test.").as_deref(),
            Some(".example.test")
        );
        assert_eq!(cookie_domain_for_host(Some("app.example.test"), ""), None);
    }

    #[test]
    fn host_header_is_reduced_to_its_name() {
        let mut headers = HeaderMap::new();
        headers.insert(
            header::HOST,
            HeaderValue::from_static("Login.GeneralBots.org:5000"),
        );
        assert_eq!(
            request_host(&headers).as_deref(),
            Some("login.generalbots.org")
        );

        headers.insert(
            "x-forwarded-host",
            HeaderValue::from_static("pragmatismo.generalbots.org, proxy.internal"),
        );
        assert_eq!(
            request_host(&headers).as_deref(),
            Some("pragmatismo.generalbots.org")
        );
    }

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
}
