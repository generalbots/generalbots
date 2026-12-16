//! Browser-origin policy for the `/api/auth/suite-sso` hop.
//!
//! GHSA-4632-79jh-vx6g — both branches of the hop answer with the credential
//! `Set-Cookie`, so a request that a foreign page made the victim's browser
//! issue would fixate the session on the caller's credential. The decision is
//! taken from `Sec-Fetch-Site`, which the browser sets and a page cannot
//! override, with `Referer` as the fallback for clients that omit it.
//!
//! The opaque `gb_*` branch carries a live browser session and is the stricter
//! of the two: only a navigation this host started may exchange it. The JWT
//! branch is the documented cloud→tenant redirect, which is cross-*origin* but
//! `same-site`, so it keeps accepting `same-site` and only refuses the hostile
//! `cross-site` page with an external `Referer`.

use axum::http::{header, HeaderMap};
use botsecurity_auth::sso_cookie::request_host;

/// The normalized `Sec-Fetch-Site` value, or `None` when absent/empty.
///
/// Values are trimmed and lower-cased; an empty header (some proxies blank it)
/// is treated as absent so the `Referer` fallback still applies.
fn fetch_site(headers: &HeaderMap) -> Option<String> {
    headers
        .get("sec-fetch-site")
        .and_then(|value| value.to_str().ok())
        .map(|value| value.trim().to_ascii_lowercase())
        .filter(|value| !value.is_empty())
}

/// Where the `Referer` says the navigation came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RefererScope {
    /// No usable `Referer` header.
    Absent,
    /// The `Referer` names this same host (any scheme or port).
    SameHost,
    /// Another host, or a value that cannot be parsed as a URL.
    Foreign,
}

/// Compares the `Referer` host with [`request_host`].
///
/// A hostless request cannot be judged, so a `Referer` is reported as foreign
/// there; an unparseable or non-URL `Referer` is foreign by definition.
fn referer_scope(headers: &HeaderMap) -> RefererScope {
    let Some(raw) = headers
        .get(header::REFERER)
        .and_then(|value| value.to_str().ok())
    else {
        return RefererScope::Absent;
    };
    let raw = raw.trim();
    if raw.is_empty() {
        return RefererScope::Absent;
    }
    match (url::Url::parse(raw).ok(), request_host(headers)) {
        (Some(parsed), Some(request)) if parsed.host_str() == Some(request.as_str()) => {
            RefererScope::SameHost
        }
        _ => RefererScope::Foreign,
    }
}

/// Whether the opaque `gb_*` hop may receive the credential `Set-Cookie`.
///
/// `same-origin` and `none` (address bar, bookmark, mail client) qualify.
/// `same-site` qualifies only when the `Referer` is this exact host: a sibling
/// subdomain under the platform cookie domain is a different tenant and must
/// not be able to hand its opaque session to this one. `cross-site` and unknown
/// values are refused; without the header the `Referer` must name this host.
pub(super) fn same_origin_navigation(headers: &HeaderMap) -> bool {
    match fetch_site(headers).as_deref() {
        None => referer_scope(headers) == RefererScope::SameHost,
        Some("same-origin" | "none") => true,
        Some("same-site") => referer_scope(headers) == RefererScope::SameHost,
        _ => false,
    }
}

/// Whether the JWT hop may receive the credential `Set-Cookie`.
///
/// The documented cloud→tenant hop is a top-level navigation between two hosts
/// under the same platform domain, so `same-site` must stay usable; an
/// address-bar load reports `none` and a same-host hop `same-origin`. The one
/// hostile shape is a page on another site driving the victim's browser here —
/// `cross-site` plus a `Referer` that is not this host — which would log the
/// victim into the token's account. A missing header keeps the browser-gated
/// redirect usable, but an external `Referer` is refused there too.
pub(super) fn browser_top_level_navigation(headers: &HeaderMap) -> bool {
    match fetch_site(headers).as_deref() {
        // The cloud→tenant hop shares the platform site, so a genuinely
        // cross-site navigation is never legitimate. Reject it even when the
        // attacker suppressed Referer (rel=noreferrer).
        Some("cross-site") => false,
        // No header: a foreign Referer still proves the hop was hostile.
        None => referer_scope(headers) != RefererScope::Foreign,
        _ => true,
    }
}

#[cfg(test)]
mod navigation_tests {
    use super::{browser_top_level_navigation, same_origin_navigation};
    use axum::http::{header, HeaderMap, HeaderValue};

    const HOST: &str = "app.example.test";

    fn headers(fetch_site: Option<&'static str>, referer: Option<&'static str>) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert("x-forwarded-host", HeaderValue::from_static(HOST));
        if let Some(value) = fetch_site {
            headers.insert("sec-fetch-site", HeaderValue::from_static(value));
        }
        if let Some(value) = referer {
            headers.insert(header::REFERER, HeaderValue::from_static(value));
        }
        headers
    }

    #[test]
    fn opaque_hop_requires_a_navigation_this_host_started() {
        let cases = [
            (Some("same-origin"), None, true),
            (Some("same-origin"), Some("https://evil.example/"), true),
            (Some("none"), None, true),
            (Some(" SAME-ORIGIN "), None, true),
            // GHSA-4632-79jh-vx6g — a sibling tenant is not this host.
            (Some("same-site"), None, false),
            (
                Some("same-site"),
                Some("https://cloud.example.test/"),
                false,
            ),
            (
                Some("same-site"),
                Some("https://app.example.test/drive"),
                true,
            ),
            (
                Some("same-site"),
                Some("https://app.example.test:3000/drive"),
                true,
            ),
            (Some("cross-site"), None, false),
            (Some("cross-site"), Some("https://app.example.test/"), false),
            (Some("other"), None, false),
            (Some(""), Some("https://app.example.test/"), true),
            (None, Some("https://app.example.test:3000/drive"), true),
            (None, Some("https://APP.example.test/"), true),
            (None, Some("https://evil.example/drive"), false),
            (None, Some("https://app.example.test.evil.example/"), false),
            (None, Some("not a url"), false),
            (None, Some(""), false),
            (None, None, false),
        ];
        for (fetch_site, referer, expected) in cases {
            assert_eq!(
                same_origin_navigation(&headers(fetch_site, referer)),
                expected,
                "{fetch_site:?} {referer:?}"
            );
        }
        // No Host/x-forwarded-host: the Referer fallback cannot be judged.
        let mut hostless = headers(None, Some("https://app.example.test/"));
        hostless.remove("x-forwarded-host");
        assert!(!same_origin_navigation(&hostless));
        // Host is the fallback when no proxy header is present.
        let mut direct = headers(None, Some("https://app.example.test/drive"));
        direct.remove("x-forwarded-host");
        direct.insert(header::HOST, HeaderValue::from_static(HOST));
        assert!(same_origin_navigation(&direct));
    }

    #[test]
    fn jwt_hop_keeps_the_cloud_tenant_redirect_and_refuses_foreign_pages() {
        let cases = [
            // Documented cloud→tenant hop: cross-origin, same-site.
            (Some("same-site"), None, true),
            (Some("same-site"), Some("https://cloud.example.test/"), true),
            (
                Some(" SAME-SITE "),
                Some("https://cloud.example.test/"),
                true,
            ),
            (Some("same-origin"), None, true),
            (Some("none"), None, true),
            // Address-bar load / redirect without any browser hint.
            (None, None, true),
            (None, Some("https://app.example.test/"), true),
            (None, Some(""), true),
            // A foreign page driving the victim's browser is the hostile shape.
            (
                Some("cross-site"),
                Some("https://evil.example/steal"),
                false,
            ),
            (None, Some("https://evil.example/steal"), false),
            (Some("cross-site"), Some("not a url"), false),
            // GHSA-4632-79jh-vx6g: the header wins — a genuinely cross-site
            // navigation is refused even when `Referer` is suppressed or forged.
            (Some("cross-site"), None, false),
            (Some("cross-site"), Some("https://app.example.test/"), false),
            (Some(" CROSS-SITE "), None, false),
            // Unknown values stay on the documented permissive arm.
            (Some("other"), Some("https://evil.example/"), true),
        ];
        for (fetch_site, referer, expected) in cases {
            assert_eq!(
                browser_top_level_navigation(&headers(fetch_site, referer)),
                expected,
                "{fetch_site:?} {referer:?}"
            );
        }
        let mut hostless = headers(Some("cross-site"), Some("https://evil.example/"));
        hostless.remove("x-forwarded-host");
        assert!(!browser_top_level_navigation(&hostless));
        // Without a host the `Referer` fallback cannot be judged as this host.
        let mut hostless_fallback = headers(None, Some("https://app.example.test/"));
        hostless_fallback.remove("x-forwarded-host");
        assert!(!browser_top_level_navigation(&hostless_fallback));
    }

    /// GHSA-4632-79jh-vx6g — every shape that lets a foreign page drive the
    /// top-level hop is refused, and `Sec-Fetch-Site` always wins over a
    /// `Referer` the page can forge.
    #[test]
    fn browser_top_level_navigation_truth_table() {
        // (1) cross-site + no Referer (`rel=noreferrer`): still refused.
        assert!(!browser_top_level_navigation(&headers(
            Some("cross-site"),
            None
        )));
        // (2) cross-site + same-origin Referer: the header wins, refused.
        assert!(!browser_top_level_navigation(&headers(
            Some("cross-site"),
            Some("https://app.example.test/drive"),
        )));
        // (3) no Sec-Fetch-Site + foreign Referer: refused.
        assert!(!browser_top_level_navigation(&headers(
            None,
            Some("https://evil.example/drive"),
        )));
        // (4) no Sec-Fetch-Site + same-origin Referer: accepted.
        assert!(browser_top_level_navigation(&headers(
            None,
            Some("https://app.example.test/drive"),
        )));
        // (5) same-origin / none fetch-site: accepted.
        assert!(browser_top_level_navigation(&headers(
            Some("same-origin"),
            None
        )));
        assert!(browser_top_level_navigation(&headers(Some("none"), None)));
        // (6) An unreadable header is not a bypass: `fetch_site` treats it as
        // absent, the `Referer` check still decides, and a foreign or
        // unparseable source is refused (fail-closed).
        let opaque = HeaderValue::from_bytes(b"cross\xffsite").expect("opaque header bytes");
        assert!(
            opaque.to_str().is_err(),
            "opaque bytes are not visible ASCII"
        );
        let mut unreadable_foreign = headers(None, Some("https://evil.example/drive"));
        unreadable_foreign.insert("sec-fetch-site", opaque.clone());
        assert!(!browser_top_level_navigation(&unreadable_foreign));
        let mut unreadable_garbage = headers(None, Some("not a url"));
        unreadable_garbage.insert("sec-fetch-site", opaque);
        assert!(!browser_top_level_navigation(&unreadable_garbage));
    }
}
