use super::*;
use botsecurity_core::validation::{fetch_user_url, FetchPolicy};
use std::time::Duration;

/// Body ceiling for one proxied page. The shared fetch helper caps the body
/// while streaming it, so a hostile page cannot exhaust server memory even on
/// a fast link (#2779).
const PROXY_MAX_BYTES: usize = 2 * 1024 * 1024;

/// Proxies an external URL for the in-app browser (srcdoc iframe). Fetches
/// server-side to avoid CORS, strips dangerous response headers and rewrites
/// absolute links to stay in the proxy. Private/internal destinations are
/// rejected (no SSRF via the browser app) and every redirect hop is validated.
pub(super) async fn handle_proxy(
    Query(params): Query<ProxyParams>,
) -> Result<Json<serde_json::Value>, (axum::http::StatusCode, String)> {
    let target = &params.url;
    // Keep the BAD_REQUEST mapping for malformed/private URLs. The shared
    // fetch re-validates every hop (#2131) and, unlike the raw reqwest path
    // used here before, caps both body bytes and wall time (#2779).
    //
    // #3179 — `SsrfError::Display` is a constant, user-facing message by design
    // (the host/address lives in `detail()`, log-only); the body is rebuilt
    // from `kind()` so no error value is ever formatted into a response.
    botsecurity_core::validation::validate_url_ssrf_strict(target).map_err(|e| {
        log::warn!("browser proxy: target rejected ({})", e.kind().as_str());
        (
            axum::http::StatusCode::BAD_REQUEST,
            format!(
                "the requested URL cannot be fetched ({})",
                e.kind().as_str()
            ),
        )
    })?;

    let policy = FetchPolicy::default()
        .with_timeout(Duration::from_secs(15))
        .with_max_bytes(PROXY_MAX_BYTES)
        .with_user_agent("GeneralBots-BrowserProxy/1.0");
    let response = match fetch_user_url(target, &policy).await {
        Ok(response) => response,
        Err(err) => {
            log::warn!(
                "browser proxy: refused or failed page fetch ({}): {}",
                err.kind().as_str(),
                err.detail()
            );
            return Err(log_and_sanitize_tuple(
                &err,
                "botbrowser::api::handle_proxy",
                axum::http::StatusCode::BAD_GATEWAY,
            ));
        }
    };

    // Read the body first: `text()` borrows the response, while taking
    // `final_url` / `content_type` below moves fields out.
    let body = response.text();
    let status = response.status;
    let final_url = response.final_url;
    let content_type = response
        .content_type
        .as_deref()
        .unwrap_or("application/octet-stream")
        .to_string();
    let html = if content_type.to_lowercase().contains("html") {
        rewrite_html(&body, &final_url)
    } else {
        body
    };
    let embed = embed_kind(&content_type);
    Ok(Json(serde_json::json!({
        "url": final_url,
        "title": extract_title(&html),
        "content": html,
        "status": status,
        "content_type": content_type,
        // #3497 — the Browser renders HTML and text itself; other media keeps
        // its own viewer. The category is a safe constant, never a URL.
        "embed_kind": embed,
    })))
}

/// Safe category for the Browser embed policy.
///
/// `html` is rendered as a document, `text` is escaped into a preformatted
/// document, and anything else is offered through the user-initiated external
/// open action instead of being forced into the sandboxed iframe.
pub(super) fn embed_kind(content_type: &str) -> &'static str {
    let content_type = content_type.to_ascii_lowercase();
    if content_type.contains("html") {
        "html"
    } else if content_type.starts_with("text/")
        || content_type.contains("json")
        || content_type.contains("xml")
    {
        "text"
    } else {
        "unsupported"
    }
}

/// Injects one `<base href="{final_url}">` into the document head.
///
/// The Browser app renders the proxied markup through `iframe.srcdoc`, whose
/// relative URLs resolve against the embedding suite page, not the fetched
/// page. A single base tag makes relative stylesheets, images and fonts load
/// from the original host (#3348). Any pre-existing base tag is removed first
/// so the final URL wins.
pub(super) fn rewrite_html(html: &str, base_url: &str) -> String {
    let cleaned = strip_base_tags(html);
    let base = format!(r#"<base href="{}">"#, escape_attribute(base_url));
    if let Some(head_start) = find_ascii_case_insensitive(&cleaned, "<head") {
        if let Some(offset) = cleaned[head_start..].find('>') {
            let insert_at = head_start + offset + 1;
            let mut out = String::with_capacity(cleaned.len() + base.len());
            out.push_str(&cleaned[..insert_at]);
            out.push_str(&base);
            out.push_str(&cleaned[insert_at..]);
            return out;
        }
    }
    format!("{base}{cleaned}")
}

fn escape_attribute(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn find_ascii_case_insensitive(haystack: &str, needle: &str) -> Option<usize> {
    let lower = haystack.to_ascii_lowercase();
    lower.find(needle)
}

fn strip_base_tags(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    loop {
        let Some(start) = find_ascii_case_insensitive(rest, "<base") else {
            out.push_str(rest);
            return out;
        };
        out.push_str(&rest[..start]);
        let Some(end) = rest[start..].find('>') else {
            out.push_str(&rest[start..]);
            return out;
        };
        rest = &rest[start + end + 1..];
    }
}
pub(super) fn extract_title(html: &str) -> String {
    let lower = html.to_lowercase();
    let start = lower.find("<title>").map(|i| i + 7);
    let end = start.and_then(|s| lower[s..].find("</title>").map(|e| s + e));
    match (start, end) {
        (Some(s), Some(e)) => html[s..e].trim().to_string(),
        _ => String::new(),
    }
}

#[cfg(test)]
mod rewrite_tests {
    use super::*;

    #[test]
    fn relative_and_root_relative_stylesheets_keep_the_final_base() {
        let html = r#"<html><head><link href="css/site.css"><link href="/assets/site.css"></head><body>x</body></html>"#;
        let out = rewrite_html(html, "https://vendor.example/contact?q=1");

        assert_eq!(out.matches("<base ").count(), 1);
        assert!(out.contains(r#"<base href="https://vendor.example/contact?q=1">"#));
        assert!(out.contains(r#"href="css/site.css""#));
        assert!(out.contains(r#"href="/assets/site.css""#));
    }

    #[test]
    fn an_existing_base_is_replaced_and_the_value_is_escaped() {
        let html = r#"<HEAD><base href="https://old.example/"><title>T</title></HEAD>"#;
        let out = rewrite_html(html, r#"https://vendor.example/a?x=1&y="2"#);

        assert_eq!(out.matches("<base ").count(), 1);
        assert!(!out.contains("old.example"));
        assert!(out.contains("x=1&amp;y=&quot;2&quot;"));
        assert_eq!(extract_title(&out), "T");
    }

    #[test]
    fn a_document_without_head_gets_the_base_prepended() {
        let out = rewrite_html("<p>hi</p>", "https://vendor.example/");
        assert!(out.starts_with(r#"<base href="https://vendor.example/">"#));
    }

    #[test]
    fn the_embed_policy_separates_documents_text_and_files() {
        assert_eq!(embed_kind("text/html; charset=utf-8"), "html");
        assert_eq!(embed_kind("application/xhtml+xml"), "html");
        assert_eq!(embed_kind("text/plain"), "text");
        assert_eq!(embed_kind("application/json"), "text");
        assert_eq!(embed_kind("application/pdf"), "unsupported");
        assert_eq!(embed_kind("image/png"), "unsupported");
        assert_eq!(embed_kind("application/octet-stream"), "unsupported");
    }
}
