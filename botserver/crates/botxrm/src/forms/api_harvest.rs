//! #3330 — HTTP surface for the standalone public-contact harvest.
//!
//! Read-only by design: the route never writes a programme form, contact or
//! task. `POST /api/xrm/hunt/apply` remains the only write path, and it still
//! requires the reviewed proposal plus `confirm=true`.

use axum::{http::StatusCode, Json};
use serde::Deserialize;
use serde_json::Value;

use super::api::bad_request;
use super::harvest;
use super::scan;

#[derive(Debug, Deserialize)]
pub struct HarvestRequest {
    pub url: Option<String>,
    pub html: Option<String>,
}

/// Split a request into `(url, inline_html)`. The URL is always required for
/// provenance; empty inline HTML is rejected instead of silently fetching.
fn request_input(
    request: HarvestRequest,
) -> Result<(String, Option<String>), (StatusCode, String)> {
    let url = request.url.unwrap_or_default().trim().to_string();
    if url.is_empty() {
        return Err(bad_request("url is required"));
    }
    match request.html {
        Some(html) if html.trim().is_empty() => Err(bad_request("html is empty")),
        Some(html) => Ok((url, Some(html))),
        None => Ok((url, None)),
    }
}

pub(super) async fn harvest_page(
    Json(request): Json<HarvestRequest>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let (url, inline_html) = request_input(request)?;
    let html = match inline_html {
        Some(html) => html,
        None => scan::fetch_html(&url)
            .await
            .map_err(|reason| (StatusCode::BAD_GATEWAY, reason))?,
    };

    let harvested = harvest::harvest(&url, &html);
    let reason = harvest::discard_reason(&harvested);
    Ok(Json(serde_json::json!({
        "dry_run": true,
        "written": false,
        "discarded": reason,
        "harvest": harvested,
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn harvest_requires_a_url() {
        let request = HarvestRequest {
            url: Some("   ".to_string()),
            html: Some("<html></html>".to_string()),
        };
        assert!(request_input(request).is_err());
    }

    #[test]
    fn harvest_rejects_empty_inline_html() {
        let request = HarvestRequest {
            url: Some("https://acme.org/".to_string()),
            html: Some("   ".to_string()),
        };
        assert!(request_input(request).is_err());
    }

    #[test]
    fn harvest_accepts_a_url_without_inline_html() {
        let request = HarvestRequest {
            url: Some(" https://acme.org/ ".to_string()),
            html: None,
        };
        let (url, html) = request_input(request).expect("valid harvest request");
        assert_eq!(url, "https://acme.org/");
        assert!(html.is_none());
    }

    #[test]
    fn harvest_keeps_inline_html_for_offline_runs() {
        let request = HarvestRequest {
            url: Some("https://acme.org/grants".to_string()),
            html: Some(r#"<a href="mailto:grants@acme.org">Grants</a>"#.to_string()),
        };
        let (_, html) = request_input(request).expect("valid harvest request");
        assert!(html.is_some_and(|html| html.contains("grants@acme.org")));
    }
}
