//! HTML handoff pages used by the SSO hops.
//!
//! The token never appears in a redirect query string: the page stores it in
//! `localStorage` and then rewrites the URL client-side.

use axum::{
    http::{header, HeaderValue},
    response::{Html, IntoResponse, Response},
};
use botcoreoauth::RedirectPolicy;

/// Token handoff page shared by the JWT and opaque-session paths.
///
/// `store_token` is true only for a destination outside the platform cookie
/// domain (local/embedded legacy hosts). On a cookie-domain destination the
/// `Set-Cookie` on this same response is the credential; copying it into
/// `localStorage` would defeat the HttpOnly guarantee for no benefit.
pub(super) fn sso_html(token: &str, redirect: &str, store_token: bool) -> String {
    let redirect_js = js_string_literal(redirect);
    let store = if store_token {
        let token_js = js_string_literal(token);
        format!("  localStorage.setItem('gb-access-token',{token_js});\n")
    } else {
        String::new()
    };
    format!(
        r##"<!DOCTYPE html>
<html>
<head>
<meta name="referrer" content="no-referrer">
<script>
try {{
{store}  window.history.replaceState({{}},'',{redirect_js});
  window.location.replace({redirect_js});
}} catch(e) {{
  console.error('suite-sso:',e);
}}
</script>
</head>
<body></body>
</html>"##
    )
}

/// Invalid or expired SSO hops show a readable page and hand off to sign-in
/// client-side. A 3xx here would be followed by the botui proxy into a plain
/// 401 JSON, which is what produced the blank error screen (#1660).
pub(super) fn redirect_to_login(reason: &str) -> Response {
    let login = std::env::var("GB_LOGIN_URL")
        .ok()
        .filter(|value| value.starts_with("http"))
        .unwrap_or_else(|| "/login".to_string());
    let target = format!("{}/login?error={}", login.trim_end_matches('/'), reason);
    let target_js = js_string_literal(&target);
    Html(format!(
        r##"<!DOCTYPE html>
<html><head><meta name="referrer" content="no-referrer"><title>Sign in again</title></head>
<body style="font:15px system-ui;padding:40px;color:#334155">
<p>Your session expired or is invalid.</p>
<p><a href="{target}">Continue to sign in</a></p>
<script>setTimeout(function(){{ window.location.replace({target_js}); }}, 800);</script>
</body></html>"##,
        target = target
    ))
    .into_response()
}

pub(super) fn session_cookie(token: String, html: Html<String>) -> Response {
    match HeaderValue::from_str(&format!(
        "gb-access-token={token}; Path=/; Max-Age=86400; SameSite=Lax; HttpOnly; Secure"
    )) {
        Ok(value) => {
            let mut response = html.into_response();
            response.headers_mut().append(header::SET_COOKIE, value);
            if let Some(marker) = botsecurity_auth::sso_cookie::ui_auth_marker_cookie(None, 86400) {
                response.headers_mut().append(header::SET_COOKIE, marker);
            }
            response
        }
        Err(e) => {
            log::warn!("suite-sso: refusing to set an unusable session cookie: {e}");
            html.into_response()
        }
    }
}

/// Whether the hand-off page must copy the token into JavaScript storage.
///
/// A destination under the configured SSO cookie domain is authenticated by the
/// `Set-Cookie` on the same response, so the token stays HttpOnly-only. A
/// relative redirect inherits the request host; an absolute one names its own
/// host (already vetted by `sanitize_redirect`).
pub(super) fn redirect_needs_js_token(redirect: &str, request_host: Option<&str>) -> bool {
    let redirect_host = url::Url::parse(redirect)
        .ok()
        .and_then(|parsed| parsed.host_str().map(str::to_string));
    // #3622 — a host-only `Set-Cookie` on the hop's own host already
    // authenticates a redirect to that same host (ports do not scope cookies),
    // so localhost must not copy the JWT into localStorage either. A relative
    // redirect inherits the request host and is therefore always same-host.
    let target_host = redirect_host.as_deref().or(request_host);
    if let (Some(target), Some(request)) = (target_host, request_host) {
        if target.eq_ignore_ascii_case(request) {
            return false;
        }
    }
    let host = redirect_host.or_else(|| request_host.map(str::to_string));
    botsecurity_auth::sso_cookie::sso_cookie_domain_for_host(host.as_deref()).is_none()
}

pub(super) fn sanitize_redirect(url: &str) -> String {
    // #2813 — the old code accepted any parseable absolute http(s) URL, so a
    // foreign host passed despite the "same-origin" comment. Delegate to the
    // shared RedirectPolicy: it rejects `//host` protocol-relative inputs,
    // control characters and any absolute URL whose host is not the deployment
    // host (GB_LOGIN_URL) or an explicitly configured allowlist entry.
    let policy = match std::env::var("GB_LOGIN_URL") {
        Ok(base) if !base.trim().is_empty() => {
            RedirectPolicy::from_base_url(&base).with_env_allowlist()
        }
        _ => RedirectPolicy::default().with_env_allowlist(),
    };
    policy.sanitize(Some(url))
}

#[cfg(test)]
mod redirect_tests {
    use super::{redirect_needs_js_token, sanitize_redirect, sso_html};

    #[test]
    fn foreign_absolute_and_protocol_relative_redirects_are_rejected() {
        // No GB_LOGIN_URL / allowlist in the test env: only relative paths pass.
        for hostile in [
            "https://evil.example/steal",
            "http://evil.example:8080/x",
            "//evil.example/x",
            "///evil.example/x",
            "/\\evil.example",
            "javascript:alert(1)",
        ] {
            assert_eq!(sanitize_redirect(hostile), "/", "hostile: {hostile}");
        }
        assert_eq!(sanitize_redirect("/drive"), "/drive");
    }

    #[test]
    fn cookie_domain_destination_never_copies_the_token_into_javascript_storage() {
        let html = sso_html("TOKEN-VALUE", "/default", false);
        assert!(!html.contains("localStorage.setItem"), "{html}");
        assert!(!html.contains("TOKEN-VALUE"), "{html}");
        assert!(
            html.contains("window.location.replace(\"/default\")"),
            "{html}"
        );
    }

    #[test]
    fn legacy_host_destination_keeps_the_token_handoff() {
        let html = sso_html("TOKEN-VALUE", "http://localhost:3000/default", true);
        assert!(
            html.contains("localStorage.setItem('gb-access-token',\"TOKEN-VALUE\")"),
            "{html}"
        );
    }

    #[test]
    fn only_hosts_outside_the_cookie_domain_need_the_js_handoff() {
        assert!(!redirect_needs_js_token(
            "https://pragmatismo.generalbots.org/default",
            Some("pragmatismo.generalbots.org")
        ));
        assert!(!redirect_needs_js_token(
            "/default",
            Some("login.generalbots.org")
        ));
        // #3622 — the hop's host-only cookie covers the same host on another
        // port, so a localhost/desktop login no longer copies the JWT.
        assert!(!redirect_needs_js_token(
            "http://localhost:3000/default",
            Some("localhost")
        ));
        assert!(!redirect_needs_js_token("/default", Some("localhost")));
        // A different host still needs the legacy hand-off: a host-only cookie
        // on `localhost` is not sent to `127.0.0.1`.
        assert!(redirect_needs_js_token(
            "http://127.0.0.1:3000/default",
            Some("localhost")
        ));
    }
}

/// A JavaScript string literal that cannot terminate the enclosing
/// `<script>` element (#1533).
///
/// `serde_json` quotes and escapes the value, but leaves `<`, `>` and `&`
/// intact, so a value containing `</script>` would still close the element in
/// an HTML parser. The line separators U+2028/U+2029 also end a JS string
/// literal. Escaping all five as `\uXXXX` keeps the value identical while
/// making it inert in both contexts.
///
/// `pub(crate)` so the suite's `GB_LOGIN_URL` injection (#3312) escapes its
/// environment-controlled value with this same implementation.
pub(crate) fn js_string_literal(value: &str) -> String {
    let json = serde_json::to_string(value).unwrap_or_else(|_| "\"\"".to_string());
    let mut out = String::with_capacity(json.len() + 8);
    for ch in json.chars() {
        match ch {
            '<' => out.push_str("\\u003c"),
            '>' => out.push_str("\\u003e"),
            '&' => out.push_str("\\u0026"),
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            other => out.push(other),
        }
    }
    out
}

#[cfg(test)]
mod script_literal_tests {
    use super::js_string_literal;

    #[test]
    fn closes_no_script_element() {
        let literal = js_string_literal("/?next=</script><script>alert(1)</script>");
        assert!(
            !literal.contains('<'),
            "raw '<' must not survive: {literal}"
        );
        assert!(
            !literal.contains('>'),
            "raw '>' must not survive: {literal}"
        );
        assert!(literal.starts_with('"') && literal.ends_with('"'));
    }

    #[test]
    fn escapes_line_separators_and_ampersand() {
        let literal = js_string_literal("a\u{2028}b\u{2029}c&d");
        assert!(literal.contains("\\u2028"));
        assert!(literal.contains("\\u2029"));
        assert!(literal.contains("\\u0026"));
    }

    #[test]
    fn round_trips_through_json() {
        // The escaping must not change the value the browser evaluates.
        let original = "https://example.test/path?q=1&r=<2>";
        let literal = js_string_literal(original);
        let decoded: String = serde_json::from_str(&literal).expect("valid JSON string");
        assert_eq!(decoded, original);
    }
}
