//! #3059 / #4853 — read a deck through a share link, without a session.
//!
//! Only a live link that actually resolves to a loaded deck can record an
//! aggregate open event. Recording is conditional on workspace policy and
//! explicit deck measurement enablement; disabled, expired and revoked links
//! record nothing. No IP address is read, stored or returned.

use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use diesel::prelude::*;
use diesel::sql_types::{Nullable, Text, Timestamptz};
use serde::Serialize;

use crate::analytics::config::{
    generate_session_id, measurement_config_for_state, valid_opaque_id, MeasurementConfig,
};
use crate::analytics::store::{
    fallback_event_id, record_event, EventRecord, RecordOutcome, SharedEventKind,
};
use crate::storage::{load_presentation_from_drive, DriveOps};
use crate::types::Presentation;
use crate::SlidesState;

pub const SESSION_HEADER: &str = "x-slides-session";
pub const SESSION_COOKIE: &str = "gb-slides-session";
pub const SESSION_COOKIE_MAX_AGE: i64 = 1800;

pub(crate) fn audience_deck(mut deck: Presentation) -> Presentation {
    for slide in &mut deck.slides {
        slide.notes = None;
    }
    deck
}

/// One live link joined to the deck it names.
#[derive(QueryableByName)]
struct LinkRow {
    #[diesel(sql_type = Text)]
    resource_type: String,
    #[diesel(sql_type = Text)]
    resource_id: String,
    #[diesel(sql_type = Nullable<Text>)]
    owner_id: Option<String>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    expires_at: Option<chrono::DateTime<chrono::Utc>>,
}

pub(crate) struct ResolvedShare {
    pub deck: Presentation,
    pub owner_id: String,
}

/// The historical "share link not found" answer — never leaks whether the token
/// existed, expired or names a different resource type.
pub(crate) fn not_found() -> (StatusCode, Json<serde_json::Value>) {
    (
        StatusCode::NOT_FOUND,
        Json(serde_json::json!({ "error": "Link not found" })),
    )
}

pub(crate) async fn resolve_share_link<D: DriveOps>(
    state: &Arc<SlidesState<D>>,
    raw_token: &str,
) -> Result<ResolvedShare, (StatusCode, Json<serde_json::Value>)> {
    let token = raw_token.trim().to_ascii_lowercase();
    if token.is_empty() || token.len() > 64 || !token.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err(not_found());
    }
    let (resource_id, owner_grantee, candidates) = {
        let mut conn = state.conn.get().map_err(|e| {
            log::warn!("slides shared link: connection unavailable: {e}");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(serde_json::json!({ "error": "Storage unavailable" })),
            )
        })?;
        let link = diesel::sql_query(
            "SELECT resource_type, resource_id, owner_id, expires_at \
             FROM resource_links WHERE token = $1",
        )
        .bind::<Text, _>(token)
        .get_result::<LinkRow>(&mut conn)
        .optional()
        .map_err(|e| {
            log::warn!("slides shared link: lookup failed: {e}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": "Link unavailable" })),
            )
        })?
        .ok_or_else(not_found)?;
        if !link.resource_type.eq_ignore_ascii_case("slides") {
            return Err(not_found());
        }
        if link.expires_at.is_some_and(|d| d <= chrono::Utc::now()) {
            return Err(not_found());
        }
        let (owner_grantee, candidates) = match link.owner_id {
            Some(owner) if !owner.trim().is_empty() => {
                let mut candidates =
                    crate::access::owner_namespace_candidates(&mut conn, &owner);
                if candidates.is_empty() {
                    candidates.push(owner.trim().to_ascii_lowercase());
                }
                (owner, candidates)
            }
            _ => {
                #[derive(QueryableByName)]
                struct OwnerRow {
                    #[diesel(sql_type = Text)]
                    grantee_id: String,
                }
                let grant = diesel::sql_query(
                    "SELECT grantee_id FROM resource_permissions \
                     WHERE resource_type = 'slides' AND resource_id = $1 \
                       AND lower(btrim(role)) = 'owner' \
                     LIMIT 1",
                )
                .bind::<Text, _>(&link.resource_id)
                .get_result::<OwnerRow>(&mut conn)
                .optional()
                .map_err(|e| {
                    log::warn!("slides shared link: owner lookup failed: {e}");
                    (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        Json(serde_json::json!({ "error": "Link unavailable" })),
                    )
                })?
                .ok_or_else(not_found)?;
                let candidates =
                    crate::access::owner_namespace_candidates(&mut conn, &grant.grantee_id);
                if candidates.is_empty() {
                    return Err(not_found());
                }
                (grant.grantee_id, candidates)
            }
        };
        (link.resource_id, owner_grantee, candidates)
    };
    let drive = state.drive.as_ref().ok_or_else(|| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({ "error": "Drive not configured" })),
        )
    })?;
    let owner_id = crate::access::resolve_owner_namespace(Some(drive), &resource_id, &candidates)
        .await
        .unwrap_or_else(|| owner_grantee.trim().to_ascii_lowercase());
    match load_presentation_from_drive(drive, &owner_id, &Some(resource_id)).await {
        Ok(deck) => Ok(ResolvedShare { deck, owner_id }),
        Err(e) => {
            log::warn!("slides shared link: deck load failed: {e}");
            Err(not_found())
        }
    }
}

pub(crate) fn session_from_headers(headers: &HeaderMap) -> Option<String> {
    if let Some(value) = headers
        .get(SESSION_HEADER)
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| valid_opaque_id(value))
    {
        return Some(value.to_string());
    }
    let cookies = headers
        .get(header::COOKIE)
        .and_then(|value| value.to_str().ok())?;
    for part in cookies.split(';') {
        let Some((name, value)) = part.trim().split_once('=') else {
            continue;
        };
        if name.trim() == SESSION_COOKIE && valid_opaque_id(value) {
            return Some(value.trim().to_string());
        }
    }
    None
}

pub(crate) fn session_cookie(session_id: &str) -> Option<HeaderValue> {
    let value = format!(
        "{SESSION_COOKIE}={session_id}; Path=/api/slides/shared; Max-Age={SESSION_COOKIE_MAX_AGE}; SameSite=Lax"
    );
    HeaderValue::from_str(&value).ok()
}

#[derive(Debug, Serialize)]
struct SharedDeckResponse {
    #[serde(flatten)]
    deck: Presentation,
    measurement: MeasurementConfig,
}

/// `GET /api/slides/shared/:token` — the deck behind a share link.
pub async fn handle_shared_presentation<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    Path(token): Path<String>,
    headers: HeaderMap,
) -> Result<Response, (StatusCode, Json<serde_json::Value>)> {
    let resolved = resolve_share_link(&state, &token).await?;
    let config = measurement_config_for_state(&state, &resolved.deck.id, &resolved.owner_id);
    let mut response_headers = HeaderMap::new();
    if config.enabled {
        let session_id = session_from_headers(&headers).unwrap_or_else(generate_session_id);
        if let Some(cookie) = session_cookie(&session_id) {
            response_headers.append(header::SET_COOKIE, cookie);
        }
        let event_id = fallback_event_id(SharedEventKind::Open, &session_id, None);
        if let Ok(mut conn) = state.conn.get() {
            let record = EventRecord {
                kind: SharedEventKind::Open,
                session_id: &session_id,
                event_id: &event_id,
                slide_id: None,
                slide_index: None,
            };
            match record_event(&mut conn, &resolved.deck.id, &resolved.owner_id, &[], &record) {
                Ok(RecordOutcome::Recorded | RecordOutcome::Duplicate) => {}
                Ok(other) => log::debug!("slides shared open not recorded: {other:?}"),
                Err(error) => log::warn!("slides shared open recording failed: {error}"),
            }
        }
    }
    let body = SharedDeckResponse {
        deck: audience_deck(resolved.deck),
        measurement: config,
    };
    Ok((response_headers, Json(body)).into_response())
}

#[cfg(test)]
mod audience_tests {
    #[test]
    fn shared_audience_never_receives_private_speaker_notes() {
        let mut deck = crate::storage::create_new_presentation("synthetic-owner");
        assert!(!deck.slides.is_empty());
        deck.slides[0].notes = Some("PRIVATE SYNTHETIC NOTES".into());
        let slide_count = deck.slides.len();
        let audience = super::audience_deck(deck);
        assert_eq!(audience.slides.len(), slide_count);
        assert!(audience.slides.iter().all(|slide| slide.notes.is_none()));
        assert!(!serde_json::to_string(&audience)
            .unwrap()
            .contains("PRIVATE SYNTHETIC NOTES"));
    }

    #[test]
    fn session_cookie_is_short_lived_and_opaque() {
        let value = super::session_cookie("s-abc123").expect("cookie value");
        let text = value.to_str().expect("cookie text");
        assert!(text.contains("Max-Age=1800"));
        assert!(text.contains("SameSite=Lax"));
    }
}
