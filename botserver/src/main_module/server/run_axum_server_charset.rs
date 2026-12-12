//! #3087 — declare UTF-8 on the suite assets served from disk.
//!
//! `ServeDir` derives the MIME type from the extension and answers `text/html`
//! with no charset, so the browser decoded `/suite/settings/index.html` and
//! every script it loaded as windows-1252: a UTF-8 middle dot arrived as
//! mojibake (`CPU only A-circumflex middot no dedicated VRAM`). The bytes are
//! already UTF-8, so this only adds the fact to the header.

/// Declares UTF-8 on a text response that did not state a charset.
///
/// `ServeDir` derives the MIME type from the extension and returns
/// `text/html` with no charset, so `/suite/settings/index.html` and every
/// script it loaded were decoded as windows-1252 by the browser: a UTF-8 middle
/// dot rendered as mojibake (#3087). The served bytes are already UTF-8, so this
/// only adds the fact to the header and never touches the body.
pub(super) async fn with_utf8_charset(
    mut response: axum::response::Response,
) -> axum::response::Response {
    use axum::http::header::CONTENT_TYPE;

    let declared = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    if let Some(mime) = declared {
        if mime.starts_with("text/") && !mime.contains("charset") {
            if let Ok(value) = axum::http::HeaderValue::from_str(&format!("{mime}; charset=utf-8"))
            {
                response.headers_mut().insert(CONTENT_TYPE, value);
            }
        }
    }
    response
}
