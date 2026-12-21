//! `gb-access-token` cookie scope, shared by the SSO login and logout hops.
//!
//! The login hop sets the credential cookie `HttpOnly`, so page JavaScript can
//! neither read it nor expire it. Only a `Set-Cookie` on the logout response can
//! remove it; if the clearing header omits the `Domain` the login used, the
//! browser keeps the original cookie and a "signed-out" page still authenticates
//! every `/api/*` call (the anonymous-but-files split brain).
//!
//! The `Domain` value is never derived from the request: it is the configured
//! parent (`GB_SSO_COOKIE_DOMAIN`, default `generalbots.org`) and is only used
//! when the request host is that parent or a true subdomain of it, checked with
//! a strict label-boundary suffix match. `evilgeneralbots.org` and
//! `generalbots.org.evil.example` therefore stay host-only.

use axum::http::{header, HeaderMap, HeaderValue};

/// Name of the credential cookie shared by every host under the platform domain.
pub const ACCESS_TOKEN_COOKIE: &str = "gb-access-token";
/// Non-secret, script-readable session marker so cookie-authenticated UI pages
/// can distinguish an anonymous visitor from an HttpOnly cookie session.
pub const UI_AUTH_COOKIE: &str = "gb-auth";
/// Env var naming the parent domain the SSO cookie is scoped to.
const SSO_COOKIE_DOMAIN_ENV: &str = "GB_SSO_COOKIE_DOMAIN";
/// Parent domain used when the env var is absent or empty.
const DEFAULT_SSO_COOKIE_DOMAIN: &str = "generalbots.org";

/// Normalizes a cookie domain: no leading/trailing dot, lower case.
pub fn normalize_cookie_domain(raw: &str) -> String {
    raw.trim()
        .trim_start_matches('.')
        .trim_end_matches('.')
        .to_ascii_lowercase()
}

/// The configured parent domain for the SSO cookie.
pub fn configured_sso_cookie_domain() -> String {
    std::env::var(SSO_COOKIE_DOMAIN_ENV)
        .ok()
        .map(|value| normalize_cookie_domain(&value))
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| DEFAULT_SSO_COOKIE_DOMAIN.to_string())
}

/// The request's host without port, scheme or userinfo.
///
/// The value is only used for the strict suffix check below, never copied into
/// a header verbatim. BotUI proxies `/api/*` and replaces `Host` with the
/// backend address, keeping the browser's value in `x-forwarded-host`; `Host`
/// is the fallback for direct deployments.
pub fn request_host(headers: &HeaderMap) -> Option<String> {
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
pub fn cookie_domain_for_host(host: Option<&str>, parent: &str) -> Option<String> {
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

/// The parent-domain scope for this request, if the host qualifies.
pub fn sso_cookie_domain_for_host(host: Option<&str>) -> Option<String> {
    cookie_domain_for_host(host, &configured_sso_cookie_domain())
}

/// `Set-Cookie` values that expire the SSO cookie in every scope this
/// deployment can have set it.
///
/// The `Domain`-less value clears the legacy host-only cookie; the scoped value
/// clears the parent-domain cookie the SSO login hop set. Both are emitted so a
/// browser upgraded from the old layout cannot keep a stale credential, and a
/// foreign host (no valid parent scope) still gets its host-only cookie cleared.
pub fn clearing_set_cookies(headers: &HeaderMap) -> Vec<HeaderValue> {
    clearing_set_cookie_values(
        request_host(headers).as_deref(),
        &configured_sso_cookie_domain(),
    )
}

/// Pure form of [`clearing_set_cookies`] for tests and callers that already
/// resolved the host and parent domain.
pub fn clearing_set_cookie_values(host: Option<&str>, parent: &str) -> Vec<HeaderValue> {
    let host_only =
        format!("{ACCESS_TOKEN_COOKIE}=; Path=/; Max-Age=0; HttpOnly; Secure; SameSite=Lax");
    let marker = format!("{UI_AUTH_COOKIE}=; Path=/; Max-Age=0; SameSite=Lax; Secure");
    let mut values: Vec<HeaderValue> = Vec::new();
    if let Ok(value) = HeaderValue::from_str(&host_only) { values.push(value); }
    if let Ok(value) = HeaderValue::from_str(&marker) { values.push(value); }
    if let Some(domain) = cookie_domain_for_host(host, parent) {
        for raw in [
            format!("{host_only}; Domain={domain}"),
            format!("{marker}; Domain={domain}"),
        ] {
            if let Ok(value) = HeaderValue::from_str(&raw) {
                values.push(value);
            }
        }
    }
    values
}

/// Non-secret UI session marker for a successful login. It carries no
/// credential; the HttpOnly `gb-access-token` cookie remains the only secret.
pub fn ui_auth_marker_cookie(host: Option<&str>, max_age: u64) -> Option<HeaderValue> {
    let mut value = format!(
        "{UI_AUTH_COOKIE}=1; Path=/; Max-Age={max_age}; SameSite=Lax; Secure"
    );
    if let Some(domain) = sso_cookie_domain_for_host(host) {
        value.push_str(&format!("; Domain={domain}"));
    }
    HeaderValue::from_str(&value).ok()
}

#[cfg(test)]
mod sso_cookie_tests {
    use super::*;

    fn headers_with_host(host: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(
            "x-forwarded-host",
            HeaderValue::from_str(host).expect("ascii host"),
        );
        headers
    }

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
    fn clearing_cookies_cover_host_only_and_domain_scope() {
        let values: Vec<String> = clearing_set_cookie_values(
            Some("pragmatismo.generalbots.org"),
            "generalbots.org",
        )
        .iter()
        .map(|value| value.to_str().expect("ascii").to_string())
        .collect();
        assert_eq!(values.len(), 4, "{values:?}");
        assert_eq!(
            values[0],
            "gb-access-token=; Path=/; Max-Age=0; HttpOnly; Secure; SameSite=Lax"
        );
        assert_eq!(
            values[1],
            "gb-auth=; Path=/; Max-Age=0; SameSite=Lax; Secure"
        );
        assert_eq!(
            values[2],
            "gb-access-token=; Path=/; Max-Age=0; HttpOnly; Secure; SameSite=Lax; Domain=.generalbots.org"
        );
        assert_eq!(
            values[3],
            "gb-auth=; Path=/; Max-Age=0; SameSite=Lax; Secure; Domain=.generalbots.org"
        );
    }

    #[test]
    fn local_requests_only_clear_the_host_only_cookie() {
        let cookies = clearing_set_cookies(&headers_with_host("localhost:3000"));
        // The default parent never matches localhost, so only the host-only
        // clear is emitted; a Domain it cannot set would be a silent no-op.
        let values: Vec<String> = cookies
            .iter()
            .map(|value| value.to_str().expect("ascii").to_string())
            .collect();
        assert_eq!(values.len(), 2, "{values:?}");
        assert!(values.iter().all(|value| !value.contains("Domain=")));
    }
}
