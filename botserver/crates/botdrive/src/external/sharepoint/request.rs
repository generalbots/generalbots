//! The network half of the SharePoint surface (#3144).
//!
//! Everything here is one rule: a Graph call is bounded. Three attempts at
//! most, a backoff capped at [`MAX_BACKOFF_SECS`] and a `Retry-After` header
//! that is honoured but never allowed to park a request for an hour. Anything
//! the caller can fix (a bad id, a missing grant) is returned at once instead of
//! being retried into a slower failure.
//!
//! Provider text never leaves this module: it is kept in
//! [`SurfaceError::with_detail`](crate::external::surface::SurfaceError) for the
//! server log.

use super::parse::{
    parse_columns, parse_libraries, parse_library_items, parse_lists, parse_rows, parse_sites,
};
use super::graph::{
    build_columns_url, build_create_item_url, build_item_fields_url, build_items_url,
    build_libraries_url, build_library_url, build_lists_url, build_sites_url,
};
use super::types::{
    ColumnInfo, GraphPage, Library, LibraryItem, ListInfo, ListRow, PageQuery, Site,
};
use crate::external::surface::{SurfaceCode, SurfaceError};
use serde_json::{json, Value};
use std::time::Duration;

/// Attempts one Graph call may take, including the first.
pub const MAX_ATTEMPTS: u32 = 3;
/// Longest a single backoff may wait, whatever the provider asks.
pub const MAX_BACKOFF_SECS: u64 = 30;

/// Backoff before the next attempt, or `None` when this failure is final or
/// the attempts are exhausted. Pure, so the policy is asserted without sleeping.
pub fn retry_delay(attempt: u32, retry_after: Option<u64>) -> Option<Duration> {
    if attempt + 1 >= MAX_ATTEMPTS {
        return None;
    }
    let exponential = 1u64 << attempt.min(5);
    let secs = retry_after
        .unwrap_or(exponential)
        .clamp(1, MAX_BACKOFF_SECS);
    Some(Duration::from_secs(secs))
}

/// Classify a Graph answer into the surface vocabulary.
///
/// A `403` is deliberately *not* `reconnect_required`: the grant is valid, it
/// just does not cover this site or list, and asking the user to reconnect would
/// send them in a loop. A `401` is the token problem that only consent fixes.
pub fn classify(status: u16, retry_after: Option<u64>, body: &str) -> SurfaceError {
    match status {
        401 => SurfaceError::with_detail(SurfaceCode::ReconnectRequired, truncate(body)),
        403 => SurfaceError::with_detail(SurfaceCode::ProviderDenied, truncate(body)),
        404 => SurfaceError::with_detail(SurfaceCode::NotFound, truncate(body)),
        409 | 412 => SurfaceError::with_detail(SurfaceCode::Conflict, truncate(body)),
        413 => SurfaceError::with_detail(SurfaceCode::TooLarge, truncate(body)),
        429 => SurfaceError::with_detail(
            SurfaceCode::RateLimited,
            format!("retry_after={retry_after:?} {}", truncate(body)),
        ),
        400 | 422 => SurfaceError::with_detail(SurfaceCode::InvalidRequest, truncate(body)),
        _ => SurfaceError::with_detail(SurfaceCode::ProviderError, truncate(body)),
    }
}

fn truncate(body: &str) -> String {
    body.chars().take(500).collect()
}

fn retryable(error: &SurfaceError) -> bool {
    matches!(
        error.code(),
        SurfaceCode::RateLimited | SurfaceCode::ProviderError
    )
}

fn retry_after_of(response: &reqwest::Response) -> Option<u64> {
    response
        .headers()
        .get(reqwest::header::RETRY_AFTER)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.trim().parse::<u64>().ok())
}

async fn read_body(response: reqwest::Response) -> String {
    match response.text().await {
        Ok(text) => text,
        Err(error) => {
            log::warn!("SharePoint response body unreadable: {error}");
            String::new()
        }
    }
}

async fn get_json(http: &reqwest::Client, token: &str, url: &str) -> Result<Value, SurfaceError> {
    let mut attempt = 0;
    loop {
        let response = http
            .get(url)
            .bearer_auth(token)
            .send()
            .await
            .map_err(|e| SurfaceError::with_detail(SurfaceCode::ProviderError, e.to_string()))?;
        let status = response.status();
        let retry_after = retry_after_of(&response);
        let body = read_body(response).await;
        if status.is_success() {
            return serde_json::from_str(&body).map_err(|e| {
                SurfaceError::with_detail(
                    SurfaceCode::ProviderError,
                    format!("graph response unreadable: {e}"),
                )
            });
        }
        let error = classify(status.as_u16(), retry_after, &body);
        let Some(delay) = retry_delay(attempt, retry_after).filter(|_| retryable(&error)) else {
            return Err(error);
        };
        log::warn!(
            "SharePoint GET answered {}; retrying in {:?}",
            status.as_u16(),
            delay
        );
        tokio::time::sleep(delay).await;
        attempt += 1;
    }
}

/// Send a JSON body. `if_match` is the conflict guard an update carries.
async fn send_json(
    http: &reqwest::Client,
    token: &str,
    method: reqwest::Method,
    url: &str,
    body: &Value,
    if_match: Option<&str>,
) -> Result<Value, SurfaceError> {
    let mut attempt = 0;
    loop {
        let mut request = http
            .request(method.clone(), url)
            .bearer_auth(token)
            .json(body);
        if let Some(version) = if_match.filter(|value| !value.trim().is_empty()) {
            request = request.header(reqwest::header::IF_MATCH, version);
        }
        let response = request
            .send()
            .await
            .map_err(|e| SurfaceError::with_detail(SurfaceCode::ProviderError, e.to_string()))?;
        let status = response.status();
        let retry_after = retry_after_of(&response);
        let raw = read_body(response).await;
        if status.is_success() {
            if raw.trim().is_empty() {
                return Ok(Value::Null);
            }
            return serde_json::from_str(&raw).map_err(|e| {
                SurfaceError::with_detail(
                    SurfaceCode::ProviderError,
                    format!("graph response unreadable: {e}"),
                )
            });
        }
        let error = classify(status.as_u16(), retry_after, &raw);
        let Some(delay) = retry_delay(attempt, retry_after).filter(|_| retryable(&error)) else {
            return Err(error);
        };
        log::warn!(
            "SharePoint write answered {}; retrying in {:?}",
            status.as_u16(),
            delay
        );
        tokio::time::sleep(delay).await;
        attempt += 1;
    }
}

/// One page of sites, or a search across them.
pub async fn fetch_sites(
    http: &reqwest::Client,
    token: &str,
    query: &PageQuery,
    search: Option<&str>,
) -> Result<GraphPage<Site>, SurfaceError> {
    let json = get_json(http, token, &build_sites_url(query, search)).await?;
    Ok(parse_sites(&json))
}

/// One page of a site's lists.
pub async fn fetch_lists(
    http: &reqwest::Client,
    token: &str,
    site_id: &str,
    query: &PageQuery,
) -> Result<GraphPage<ListInfo>, SurfaceError> {
    let url = build_lists_url(site_id, query)
        .ok_or_else(|| SurfaceError::new(SurfaceCode::InvalidRequest))?;
    let json = get_json(http, token, &url).await?;
    Ok(parse_lists(&json))
}

/// One page of a site's document libraries.
pub async fn fetch_libraries(
    http: &reqwest::Client,
    token: &str,
    site_id: &str,
    query: &PageQuery,
) -> Result<GraphPage<Library>, SurfaceError> {
    let url = build_libraries_url(site_id, query)
        .ok_or_else(|| SurfaceError::new(SurfaceCode::InvalidRequest))?;
    let json = get_json(http, token, &url).await?;
    Ok(parse_libraries(&json))
}

/// One page of a library folder.
pub async fn fetch_library_items(
    http: &reqwest::Client,
    token: &str,
    drive_id: &str,
    folder_id: Option<&str>,
    query: &PageQuery,
) -> Result<GraphPage<LibraryItem>, SurfaceError> {
    let url = build_library_url(drive_id, folder_id, query)
        .ok_or_else(|| SurfaceError::new(SurfaceCode::InvalidRequest))?;
    let json = get_json(http, token, &url).await?;
    Ok(parse_library_items(&json))
}

/// Every column of a list. A list has at most a few hundred columns, so this is
/// not paged; the cap is enforced while parsing.
pub async fn fetch_columns(
    http: &reqwest::Client,
    token: &str,
    site_id: &str,
    list_id: &str,
) -> Result<Vec<ColumnInfo>, SurfaceError> {
    let url = build_columns_url(site_id, list_id)
        .ok_or_else(|| SurfaceError::new(SurfaceCode::InvalidRequest))?;
    let json = get_json(http, token, &url).await?;
    Ok(parse_columns(&json))
}

/// One page of list items with their column values.
pub async fn fetch_rows(
    http: &reqwest::Client,
    token: &str,
    site_id: &str,
    list_id: &str,
    query: &PageQuery,
) -> Result<GraphPage<ListRow>, SurfaceError> {
    let url = build_items_url(site_id, list_id, query)
        .ok_or_else(|| SurfaceError::new(SurfaceCode::InvalidRequest))?;
    let json = get_json(http, token, &url).await?;
    Ok(parse_rows(&json))
}

/// Create one list item. Returns its id and version.
pub async fn create_row(
    http: &reqwest::Client,
    token: &str,
    site_id: &str,
    list_id: &str,
    fields: &serde_json::Map<String, Value>,
) -> Result<(String, Option<String>), SurfaceError> {
    let url = build_create_item_url(site_id, list_id)
        .ok_or_else(|| SurfaceError::new(SurfaceCode::InvalidRequest))?;
    let body = json!({ "fields": Value::Object(fields.clone()) });
    let answer = send_json(http, token, reqwest::Method::POST, &url, &body, None).await?;
    let id = answer
        .get("id")
        .and_then(Value::as_str)
        .map(String::from)
        .ok_or_else(|| {
            SurfaceError::with_detail(
                SurfaceCode::ProviderError,
                "the list did not return an id for the created row",
            )
        })?;
    Ok((id, answer.get("eTag").and_then(Value::as_str).map(String::from)))
}

/// Update the fields of one list item, optionally guarded by its `eTag`.
pub async fn update_row_fields(
    http: &reqwest::Client,
    token: &str,
    site_id: &str,
    list_id: &str,
    item_id: &str,
    fields: &serde_json::Map<String, Value>,
    if_match: Option<&str>,
) -> Result<Option<String>, SurfaceError> {
    let url = build_item_fields_url(site_id, list_id, item_id)
        .ok_or_else(|| SurfaceError::new(SurfaceCode::InvalidRequest))?;
    let body = Value::Object(fields.clone());
    let answer = send_json(
        http,
        token,
        reqwest::Method::PATCH,
        &url,
        &body,
        if_match,
    )
    .await?;
    Ok(answer.get("eTag").and_then(Value::as_str).map(String::from))
}
