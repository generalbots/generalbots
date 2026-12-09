//! #3312 — `window.GB_LOGIN_URL` on every HTML page the bot server serves.
//!
//! The suite reads `window.GB_LOGIN_URL` when the session expires and sends
//! the person to the platform login. `/default` (through botui's
//! `serve_suite_impl`) and the cloud/login pages already carried the global;
//! the standalone suite pages — `/suite/settings/index.html`,
//! `/suite/desktop.html`, the desktop shell answered for unmatched app routes
//! and the embedded UI tree — did not, so the expiry fallback resolved the
//! relative `/login` against the bot host and the person landed on
//! `404 Bot not found` (#3312).
//!
//! One middleware does the work for every UI route: the value comes from
//! `LOGIN_URL` with the same default as the rest of the platform, it is escaped
//! by the SSO hand-off helper that already keeps values inert inside an inline
//! `<script>`, and only `text/html` responses are rewritten — JSON, XML, CSS,
//! JS and image bodies pass through untouched.

use axum::{
    body::Body,
    extract::Request,
    http::{header::CONTENT_TYPE, HeaderValue, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
};

/// Upper bound on an HTML body buffered to inject the script.
pub(super) const MAX_HTML_INJECTION_BYTES: usize = 32 * 1024 * 1024;

/// Login origin injected into every served page: `LOGIN_URL`, defaulting to the
/// local login server, exactly like `/default` and the cloud pages.
pub(super) fn login_url() -> String {
    std::env::var("LOGIN_URL").unwrap_or_else(|_| "http://localhost:5000".to_string())
}

/// Inline `<script>window.GB_LOGIN_URL = "…"</script>` for a given origin.
///
/// The value goes through `js_string_literal`, the SSO pages' escaper, so a
/// hostile `LOGIN_URL` cannot close the `<script>` element or a JS literal.
pub(super) fn build_login_url_script(login_url: &str) -> String {
    format!(
        "<script>window.GB_LOGIN_URL = {};</script>",
        crate::main_module::routes::cloud_sso_handler::js_string_literal(login_url)
    )
}

/// The script for the current environment.
pub(super) fn login_url_script() -> String {
    build_login_url_script(&login_url())
}

/// True when `value` names an HTML page (`text/html`, any charset).
pub(super) fn is_html_content_type(value: &str) -> bool {
    value
        .split(';')
        .next()
        .map(str::trim)
        .is_some_and(|mime| mime.eq_ignore_ascii_case("text/html"))
}

/// Inject the login global before `</head>` of an HTML body.
///
/// A body that is not UTF-8, has no `</head>` or already carries
/// `GB_LOGIN_URL` is returned unchanged, so a page is never injected twice.
pub(super) fn inject_login_url(bytes: Vec<u8>) -> Vec<u8> {
    match String::from_utf8(bytes) {
        Ok(html) => inject_into_html_string(html).into_bytes(),
        // Not text: the caller mis-detected the MIME type; never rewrite bytes.
        Err(error) => error.into_bytes(),
    }
}

fn inject_into_html_string(mut html: String) -> String {
    if html.contains("GB_LOGIN_URL") {
        return html;
    }
    let Some(head_end) = html.find("</head>") else {
        return html;
    };
    html.insert_str(head_end, &login_url_script());
    html
}

/// Inject into a `text/html` response, keeping `Content-Length` in step.
pub(super) async fn inject_into_response(response: Response) -> Response {
    let is_html = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(is_html_content_type);
    if !is_html {
        return response;
    }

    let (mut parts, body) = response.into_parts();
    let bytes = match axum::body::to_bytes(body, MAX_HTML_INJECTION_BYTES).await {
        Ok(bytes) => bytes,
        Err(error) => {
            log::warn!("#3312: could not read the served HTML body: {error}");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                [(CONTENT_TYPE, "text/plain; charset=utf-8")],
                "The page could not be served",
            )
                .into_response();
        }
    };

    let injected = inject_login_url(bytes.to_vec());
    parts.headers.remove(axum::http::header::CONTENT_LENGTH);
    if let Ok(length) = HeaderValue::from_str(&injected.len().to_string()) {
        parts
            .headers
            .insert(axum::http::header::CONTENT_LENGTH, length);
    }
    Response::from_parts(parts, Body::from(injected))
}

/// Middleware for the UI routes: the emitted page carries `GB_LOGIN_URL`.
///
/// Only GET is rewritten — a HEAD response has the headers of the page but no
/// body, so injecting there would report a `Content-Length` of 0.
pub(super) async fn inject_login_url_middleware(request: Request, next: Next) -> Response {
    let inject = request.method() == axum::http::Method::GET;
    let response = next.run(request).await;
    if inject {
        inject_into_response(response).await
    } else {
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn html_response(content_type: &str, body: &str) -> Response {
        Response::builder()
            .status(StatusCode::OK)
            .header(CONTENT_TYPE, content_type)
            .body(Body::from(body.to_string()))
            .expect("test response")
    }

    async fn body_string(response: Response) -> String {
        let bytes = axum::body::to_bytes(response.into_body(), MAX_HTML_INJECTION_BYTES)
            .await
            .expect("read body");
        String::from_utf8(bytes.to_vec()).expect("utf-8 body")
    }

    #[tokio::test]
    async fn html_response_carries_the_login_url_once() {
        let page = html_response(
            "text/html; charset=utf-8",
            "<!doctype html><html><head><title>x</title></head><body></body></html>",
        );
        let injected = inject_into_response(page).await;
        let declared = injected
            .headers()
            .get(axum::http::header::CONTENT_LENGTH)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);
        let html = body_string(injected).await;

        assert_eq!(html.matches("window.GB_LOGIN_URL").count(), 1, "{html}");
        assert!(
            html.find("window.GB_LOGIN_URL").expect("injected")
                < html.find("</head>").expect("head"),
            "script must sit inside <head>: {html}"
        );
        assert_eq!(declared, Some(html.len().to_string()));
    }

    #[tokio::test]
    async fn javascript_response_is_not_touched() {
        let source = "const closing = '</head>'; export default closing;";
        let response = html_response("application/javascript; charset=utf-8", source);
        let body = body_string(inject_into_response(response).await).await;
        assert_eq!(body, source);
        assert!(!body.contains("GB_LOGIN_URL"));
    }

    #[test]
    fn injection_is_idempotent() {
        let page = b"<html><head></head><body></body></html>".to_vec();
        let once = inject_login_url(page);
        assert_eq!(once, inject_login_url(once.clone()));
        assert_eq!(
            String::from_utf8_lossy(&once)
                .matches("GB_LOGIN_URL")
                .count(),
            1
        );
    }

    #[test]
    fn hostile_login_urls_cannot_break_out_of_the_script() {
        for hostile in [
            "\";alert(1);//",
            "</script><img src=x onerror=alert(1)>",
            "a\u{2028}b\u{2029}c",
            "&<>",
        ] {
            let script = build_login_url_script(hostile);
            assert_eq!(script.matches("</script>").count(), 1, "{script}");
            assert!(!script.contains("<img"), "{script}");
            assert!(!script.contains('\u{2028}'), "{script}");
            assert!(!script.contains('\u{2029}'), "{script}");
        }
        assert!(
            build_login_url_script("</script>").contains("\\u003c/script\\u003e"),
            "closing tag must be escaped"
        );
    }

    #[tokio::test]
    async fn middleware_injects_into_the_shell_response() {
        // The desktop shell is what an unmatched app route and the embedded UI
        // answer with; simulate the inner route's response.
        async fn shell() -> Response {
            html_response(
                "text/html; charset=utf-8",
                "<html><head></head><body>desktop</body></html>",
            )
        }
        let router = axum::Router::new()
            .route("/", axum::routing::get(shell))
            .layer(axum::middleware::from_fn(inject_login_url_middleware));

        let request = Request::builder()
            .uri("/")
            .body(Body::empty())
            .expect("request");
        let response = tower::ServiceExt::oneshot(router, request)
            .await
            .expect("infallible response");
        let html = body_string(response).await;
        assert_eq!(html.matches("window.GB_LOGIN_URL").count(), 1, "{html}");
    }
}
