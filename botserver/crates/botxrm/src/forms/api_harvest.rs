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

pub(super) async fn harvest_page(
    Json(request): Json<HarvestRequest>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let url = request.url.unwrap_or_default().trim().to_string();
    if url.is_empty() {
        return Err(bad_request("url is required"));
    }
    let html = match request.html {
        Some(html) => html,
        None => scan::fetch_html(&url)
            .await
            .map_err(|reason| (StatusCode::BAD_GATEWAY, reason))?,
    };
    if html.trim().is_empty() {
        return Err(bad_request("html is empty"));
    }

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

    #[tokio::test]
    async fn harvest_requires_a_url() {
        let request = HarvestRequest {
            url: Some("   ".to_string()),
            html: Some("<html></html>".to_string()),
        };
        let error = harvest_page(Json(request)).await;
        assert!(error.is_err());
    }

    #[tokio::test]
    async fn harvest_rejects_empty_html() {
        let request = HarvestRequest {
            url: Some("https://acme.org/".to_string()),
            html: Some("   ".to_string()),
        };
        let error = harvest_page(Json(request)).await;
        assert!(error.is_err());
    }

    #[tokio::test]
    async fn harvest_returns_a_write_free_proposal() {
        let request = HarvestRequest {
            url: Some("https://acme.org/grants".to_string()),
            html: Some(r#"<a href="mailto:grants@acme.org">Grants</a>"#.to_string()),
        };
        let Ok(Json(value)) = harvest_page(Json(request)).await else {
            panic!("harvest should succeed for inline html");
        };
        assert_eq!(value.get("written"), Some(&Value::Bool(false)));
        assert_eq!(value.get("dry_run"), Some(&Value::Bool(true)));
        assert_eq!(value.get("discarded"), Some(&Value::Null));
    }
}
