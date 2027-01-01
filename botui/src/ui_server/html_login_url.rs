//! #3312 — `window.GB_LOGIN_URL` on every HTML page the suite serves.
//!
//! When the suite token expires the page sends the person to the platform
//! login using `window.GB_LOGIN_URL`. `/default` (through `serve_suite_impl`),
//! the cloud pages and the login pages already carried the global; the
//! standalone suite pages served by the static layer — `/suite/settings/`
//! `index.html`, `/suite/desktop.html` and every other app page — did not, so
//! the expiry fallback resolved the relative `/login` against the bot host,
//! which answers `404 Bot not found` (#3312).
//!
//! This module owns that one injection: the value comes from the same
//! `LOGIN_URL` environment variable and the same default as `/default`, it is
//! escaped by the shared [`js_window_script`] helper, and only `text/html`
//! bodies are touched — JS, CSS, JSON and image responses pass through
//! untouched.

use axum::response::{IntoResponse, Response};
use axum::{
    extract::Request,
    http::{header::CONTENT_TYPE, HeaderValue},
    middleware::Next,
};
#[cfg(not(feature = "embed-ui"))]
use tower::Service;

use crate::ui_server::js_escape::js_window_script;

/// Upper bound on an HTML body this server is willing to buffer in order to
/// inject the script. Suite pages are a few hundred KB at most.
pub const MAX_HTML_INJECTION_BYTES: usize = 32 * 1024 * 1024;

/// Login origin read by the suite: `LOGIN_URL`, defaulting to the local
/// development login server exactly like `/default` and the cloud pages.
pub fn login_url() -> String {
    std::env::var("LOGIN_URL").unwrap_or_else(|_| "http://localhost:5000".to_string())
}

/// Inline `<script>window.GB_LOGIN_URL = "…"</script>` for a given origin.
pub fn build_login_url_script(login_url: &str) -> String {
    js_window_script(&[("GB_LOGIN_URL", login_url)])
}

/// The script for the current environment.
pub fn login_url_script() -> String {
    build_login_url_script(&login_url())
}

/// True when `value` names an HTML page (`text/html`, with or without a
/// charset parameter). Case-insensitive, like the browser's comparison.
pub fn is_html_content_type(value: &str) -> bool {
    value
        .split(';')
        .next()
        .map(str::trim)
        .is_some_and(|mime| mime.eq_ignore_ascii_case("text/html"))
}

/// Inject the login global before `</head>`, or at the start of an HTML
/// fragment that has no head element.
///
/// A body that is not UTF-8 or already carries `GB_LOGIN_URL` is returned
/// unchanged, so a page injected twice keeps a single copy of the script.
pub fn inject_login_url(bytes: Vec<u8>) -> Vec<u8> {
    match String::from_utf8(bytes) {
        Ok(html) => inject_into_html_string(html).into_bytes(),
        // Not text: the caller mis-detected the MIME type; never rewrite bytes.
        Err(error) => error.into_bytes(),
    }
}

fn inject_into_html_string(mut html: String) -> String {
    // HTMX 1 selects the table parsing context from the first tag. A leading
    // script makes the browser discard row and cell tags. The host page has
    // already installed the login URL for these fragments.
    let first_tag = html.trim_start().strip_prefix('<')
        .and_then(|rest| rest.split(['>', '/', ' ', '\t', '\r', '\n']).next());
    if first_tag.is_some_and(|tag| {
        ["tr", "td", "th", "thead", "tbody", "tfoot", "col", "colgroup", "caption"]
            .iter()
            .any(|name| tag.eq_ignore_ascii_case(name))
    }) || html.contains("GB_LOGIN_URL") {
        return html;
    }
    let script = login_url_script();
    if let Some(head_end) = html.find("</head>") {
        html.insert_str(head_end, &script);
    } else {
        html.insert_str(0, &script);
    }
    html
}

/// Body helper for the static handlers: HTML gets the script, every other
/// MIME type (JS, CSS, images, JSON) is passed through untouched.
pub fn inject_for_content_type(content_type: &str, bytes: Vec<u8>) -> Vec<u8> {
    if is_html_content_type(content_type) {
        inject_login_url(bytes)
    } else {
        bytes
    }
}

/// Response helper: injects only into a `text/html` response and keeps the
/// `Content-Length` in step with the new body.
pub async fn inject_into_response(response: Response) -> Response {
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
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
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
    Response::from_parts(parts, axum::body::Body::from(injected))
}

/// Apply the same injection to fallback-served HTML as to `ServeDir` pages.
///
/// Some suite paths are resolved by the catch-all index handler rather than a
/// directory service. Keeping this middleware at the finished suite router
/// makes the contract independent of which route produced the HTML.
pub(crate) async fn inject_login_url_middleware(request: Request, next: Next) -> Response {
    let inject = request.method() == axum::http::Method::GET;
    let response = next.run(request).await;
    if inject {
        inject_into_response(response).await
    } else {
        response
    }
}

/// Wrapper that runs a static-file service (`ServeDir`/`ServeFile`) and adds
/// the login global to the HTML it serves. `ServeDir` is used when the UI is
/// served from disk, which is the layout the suite port runs in development.
///
/// Hand-written rather than `tower::service_fn`: botui depends on tower 0.4
/// without its `util` feature, and only the `Service` trait itself is needed.
#[cfg(not(feature = "embed-ui"))]
#[derive(Clone)]
pub(crate) struct LoginUrlHtml<S> {
    inner: S,
}

#[cfg(not(feature = "embed-ui"))]
impl<S> Service<axum::extract::Request> for LoginUrlHtml<S>
where
    S: Service<axum::extract::Request, Error = std::convert::Infallible> + Clone + Send + 'static,
    S::Response: IntoResponse,
    S::Future: Send + 'static,
{
    type Response = Response;
    type Error = std::convert::Infallible;
    type Future = futures_util::future::BoxFuture<'static, Result<Response, Self::Error>>;

    fn poll_ready(
        &mut self,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, request: axum::extract::Request) -> Self::Future {
        let mut inner = self.inner.clone();
        // Only GET carries the page body: `ServeDir` answers HEAD with the
        // headers and no body, so injecting there would rewrite the real
        // `Content-Length` to 0.
        let inject = request.method() == axum::http::Method::GET;
        Box::pin(async move {
            let response = match inner.call(request).await {
                Ok(response) => response.into_response(),
                // `ServeDir` is infallible; the arm exists to keep the bound.
                Err(never) => match never {},
            };
            if inject {
                Ok(inject_into_response(response).await)
            } else {
                Ok(response)
            }
        })
    }
}

/// Wrap a static-file service so every HTML page it serves carries
/// `window.GB_LOGIN_URL`.
#[cfg(not(feature = "embed-ui"))]
pub(crate) fn with_login_url<S>(inner: S) -> LoginUrlHtml<S> {
    LoginUrlHtml { inner }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::{header::CONTENT_TYPE, StatusCode};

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
        // #3312 — the standalone settings page and the desktop shell are served
        // by the static layer, so this is the response the browser sees.
        let page = html_response(
            "text/html; charset=utf-8",
            "<!doctype html><html><head><title>Settings</title></head><body></body></html>",
        );
        let injected = inject_into_response(page).await;
        let declared = injected
            .headers()
            .get(axum::http::header::CONTENT_LENGTH)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);
        let html = body_string(injected).await;

        assert_eq!(html.matches("window.GB_LOGIN_URL").count(), 1, "{html}");
        let script = html.find("window.GB_LOGIN_URL").expect("injected");
        let head_end = html.find("</head>").expect("head");
        assert!(script < head_end, "script must sit inside <head>: {html}");
        assert_eq!(
            declared,
            Some(html.len().to_string()),
            "Content-Length must match the injected body"
        );
    }

    #[tokio::test]
    async fn javascript_response_is_not_touched() {
        let source = "const closing = '</head>'; export default closing;";
        let response = html_response("application/javascript; charset=utf-8", source);
        let out = inject_into_response(response).await;
        let body = body_string(out).await;

        assert_eq!(body, source);
        assert!(!body.contains("GB_LOGIN_URL"));
    }

    #[test]
    fn only_html_content_types_are_injected_into() {
        assert!(is_html_content_type("text/html"));
        assert!(is_html_content_type("text/html; charset=utf-8"));
        assert!(is_html_content_type("TEXT/HTML;charset=UTF-8"));
        for other in [
            "application/javascript",
            "text/javascript; charset=utf-8",
            "text/css",
            "application/json",
            "image/svg+xml",
            "",
        ] {
            assert!(!is_html_content_type(other), "must not inject: {other}");
            let body = b"<html><head></head></html>".to_vec();
            assert_eq!(inject_for_content_type(other, body.clone()), body);
        }
    }

    #[test]
    fn injection_is_idempotent() {
        // A page that already carries the global (desktop.html is also served
        // by `serve_suite_impl`) must never get a second copy.
        let page = b"<html><head></head><body></body></html>".to_vec();
        let once = inject_login_url(page);
        let twice = inject_login_url(once.clone());
        assert_eq!(once, twice);
    }

    #[test]
    fn hostile_login_urls_cannot_break_out_of_the_script() {
        // LOGIN_URL is environment-controlled and reaches an inline <script>.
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
        let script = build_login_url_script("</script>");
        assert!(script.contains("\\u003c/script\\u003e"), "{script}");
    }

    #[test]
    fn htmx_table_fragments_keep_their_parsing_context() {
        for row in [
            "<tr class='xrm-row'><td>Opportunity</td></tr>",
            "  \n<TR><TD>Deal</TD></TR>",
            "<tbody><tr><th>Stage</th></tr></tbody>",
            "<td>25%</td>",
        ] {
            assert_eq!(inject_login_url(row.as_bytes().to_vec()), row.as_bytes());
        }
    }

    #[test]
    fn fragments_without_a_head_receive_the_login_global() {
        let fragment = b"<div class=\"bot-message\">hi</div>".to_vec();
        let injected = inject_login_url(fragment);
        let html = String::from_utf8(injected).expect("injected fragment is utf-8");
        assert_eq!(html.matches("window.GB_LOGIN_URL").count(), 1);
        assert!(html.ends_with("<div class=\"bot-message\">hi</div>"));
    }

    #[test]
    fn non_utf8_bodies_are_returned_unchanged() {
        let bytes = vec![0xff, 0xfe, b'<', b'/', b'h', b'e', b'a', b'd', b'>'];
        assert_eq!(inject_login_url(bytes.clone()), bytes);
    }

    /// The port-3000 layout serves the suite from disk, so the injection has to
    /// survive the `ServeDir` wrapper: HTML gets the script, JS does not.
    #[cfg(not(feature = "embed-ui"))]
    #[tokio::test]
    async fn static_file_service_injects_only_html() {
        use axum::http::Request;

        let dir = std::env::temp_dir().join(format!("gb3312-suite-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        let page = "<!doctype html><html><head></head><body>settings</body></html>";
        let script = "const closing = '</head>'; export default closing;";
        std::fs::write(dir.join("index.html"), page).expect("write page");
        std::fs::write(dir.join("settings.js"), script).expect("write script");

        let service = with_login_url(tower_http::services::ServeDir::new(&dir));

        let mut html_service = service.clone();
        let html = html_service
            .call(
                Request::builder()
                    .uri("/index.html")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("infallible");
        let html_body = body_string(html).await;
        assert_eq!(
            html_body.matches("window.GB_LOGIN_URL").count(),
            1,
            "{html_body}"
        );

        let mut js_service = service;
        let js = js_service
            .call(
                Request::builder()
                    .uri("/settings.js")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("infallible");
        let js_body = body_string(js).await;
        assert!(!js_body.contains("GB_LOGIN_URL"), "{js_body}");
        assert_eq!(js_body, script);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
