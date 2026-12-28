//! #3059 — read a deck through a share link, without a session.
//!
//! A `resource_links` row minted by `/api/collab/links` names the deck and the
//! owner whose Drive prefix holds it. This handler resolves the token alone —
//! the URL never carries a deck id a reader could swap — and answers the same
//! `Presentation` JSON the authenticated loader returns, so the read-only viewer
//! renders the owner's copy.
//!
//! Fail-closed: an unknown token, a revoked link, an expired link, a link for
//! another resource type or an unresolvable owner is a plain `404`; no deck
//! bytes are read before every check passes.

use std::net::SocketAddr;
use std::sync::Arc;

use axum::extract::{ConnectInfo, Path, State};
use axum::http::StatusCode;
use axum::Json;
use diesel::prelude::*;
use diesel::sql_types::{Nullable, Text, Timestamptz};

use crate::storage::{load_presentation_from_drive, DriveOps};
use crate::types::Presentation;
use crate::SlidesState;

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

/// The historical "share link not found" answer — never leaks whether the token
/// existed, expired or names a different resource type.
fn not_found() -> (StatusCode, Json<serde_json::Value>) {
    (
        StatusCode::NOT_FOUND,
        Json(serde_json::json!({ "error": "Link not found" })),
    )
}

/// `GET /api/slides/shared/:token` — the deck behind a share link.
///
/// #4853 — only a link that actually resolved to a loaded deck records a
/// verified view in `collab_activity`; the token and deck body never enter the
/// audit payload, and the address comes from the socket, never the request.
pub async fn handle_shared_presentation<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    Path(token): Path<String>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
) -> Result<Json<Presentation>, (StatusCode, Json<serde_json::Value>)> {
    // Capability tokens are minted as lowercase hex; canonicalize the URL copy
    // so redemption does not fail on a link that was upper-cased in transit
    // (#3371).
    let token = token.trim().to_ascii_lowercase();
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

        // A link minted before `owner_id` existed still has to name a deck
        // owner; read it from the owner grant instead of guessing a namespace.
        // Both the legacy `users` row and the canonical `user_email_accounts`
        // mapping are candidate namespaces, selected by probing the deck path
        // (#3055/#3371).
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
    let owner_id = crate::access::resolve_owner_namespace(
        Some(drive),
        &resource_id,
        &candidates,
    )
    .await
    .unwrap_or_else(|| owner_grantee.trim().to_ascii_lowercase());

    let presentation =
        load_presentation_from_drive(drive, &owner_id, &Some(resource_id)).await;
    match presentation {
        Ok(deck) => {
            let ip = addr.ip().to_string();
            crate::access::record_shared_link_view(&state, &deck.id, Some(ip.as_str()));
            Ok(Json(audience_deck(deck)))
        }
        Err(e) => {
            log::warn!("slides shared link: deck load failed: {e}");
            Err(not_found())
        }
    }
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
}
