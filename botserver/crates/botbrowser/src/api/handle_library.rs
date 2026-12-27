//! HTTP surface for browser bookmarks, session history and the sample fixture (#4728).

use super::*;
use crate::library;

#[derive(Deserialize)]
pub struct LibraryEntryRequest {
    pub url: String,
    #[serde(default)]
    pub title: Option<String>,
}

pub async fn list_bookmarks(
    caller: SessionCaller,
) -> Json<serde_json::Value> {
    let bookmarks = library::list_bookmarks_for(&caller.owner);
    let total = bookmarks.len();
    Json(serde_json::json!({ "bookmarks": bookmarks, "total": total }))
}

pub async fn add_bookmark(
    caller: SessionCaller,
    Json(payload): Json<LibraryEntryRequest>,
) -> Result<Json<serde_json::Value>, (axum::http::StatusCode, String)> {
    match library::add_bookmark_for(
        &caller.owner,
        &payload.url,
        payload.title.as_deref(),
        chrono::Utc::now(),
    ) {
        Ok((bookmark, created)) => Ok(Json(serde_json::json!({
            "bookmark": bookmark,
            "created": created
        }))),
        Err(_) => Err((
            axum::http::StatusCode::BAD_REQUEST,
            "Invalid bookmark".to_string(),
        )),
    }
}

pub async fn remove_bookmark(
    caller: SessionCaller,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, (axum::http::StatusCode, String)> {
    let id = uuid::Uuid::parse_str(&id).map_err(|_| {
        (
            axum::http::StatusCode::BAD_REQUEST,
            "Invalid bookmark id".to_string(),
        )
    })?;
    if !library::remove_bookmark_for(&caller.owner, id) {
        return Err((
            axum::http::StatusCode::NOT_FOUND,
            "Bookmark not found".to_string(),
        ));
    }
    Ok(Json(serde_json::json!({ "status": "removed", "id": id })))
}

pub async fn list_history(
    caller: SessionCaller,
) -> Json<serde_json::Value> {
    let history = library::list_history_for(&caller.owner);
    let total = history.len();
    Json(serde_json::json!({ "history": history, "total": total }))
}

pub async fn record_visit(
    caller: SessionCaller,
    Json(payload): Json<LibraryEntryRequest>,
) -> Result<Json<serde_json::Value>, (axum::http::StatusCode, String)> {
    match library::record_visit_for(
        &caller.owner,
        &payload.url,
        payload.title.as_deref(),
        chrono::Utc::now(),
    ) {
        Ok((entry, created)) => Ok(Json(serde_json::json!({
            "entry": entry,
            "created": created
        }))),
        Err(_) => Err((
            axum::http::StatusCode::BAD_REQUEST,
            "Invalid history entry".to_string(),
        )),
    }
}

pub async fn remove_history_entry(
    caller: SessionCaller,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, (axum::http::StatusCode, String)> {
    let id = uuid::Uuid::parse_str(&id).map_err(|_| {
        (
            axum::http::StatusCode::BAD_REQUEST,
            "Invalid history id".to_string(),
        )
    })?;
    if !library::remove_history_for(&caller.owner, id) {
        return Err((
            axum::http::StatusCode::NOT_FOUND,
            "History entry not found".to_string(),
        ));
    }
    Ok(Json(serde_json::json!({ "status": "removed", "id": id })))
}

pub async fn clear_history(
    caller: SessionCaller,
) -> Json<serde_json::Value> {
    let removed = library::clear_history_for(&caller.owner);
    Json(serde_json::json!({ "status": "cleared", "removed": removed }))
}

pub async fn seed_fixture(
    caller: SessionCaller,
) -> Json<serde_json::Value> {
    let (report, bookmarks, history) = library::seed_fixture_for(&caller.owner);
    Json(serde_json::json!({
        "fixture": report.fixture,
        "branch_id": report.branch_id,
        "bookmarks_inserted": report.bookmarks_inserted,
        "history_inserted": report.history_inserted,
        "bookmarks": bookmarks,
        "history": history
    }))
}
