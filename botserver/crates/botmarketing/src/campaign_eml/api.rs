//! Retrieval, historical rendering and snapshot listing endpoints (#4659).
//!
//! `GET /api/xrm/campaigns/:id/eml` keeps the original download contract and
//! accepts optional `recipient_id`, `contact_id`, `email`, `message_id` and
//! `run_id` filters. `.../eml/snapshots` lists correlated metadata (no EML
//! bodies) and `.../eml/render` returns archived HTML with inline assets
//! rewritten to `data:` URIs for the Campaign Studio viewer.

use axum::{
    body::Body,
    extract::{Path, Query, State},
    http::{header, HeaderMap, HeaderName, HeaderValue, StatusCode},
    response::Response,
    Json,
};
use diesel::prelude::*;
use diesel::PgConnection;
use serde::Deserialize;
use sha2::Digest;
use std::sync::Arc;
use uuid::Uuid;

use crate::campaign_eml::mime::render_archived_html;
use crate::campaign_eml::snapshot::{CampaignEmailSnapshot, SnapshotSummary};
use crate::campaign_eml::store::{
    find_snapshot, load_campaign_snapshots, purge_expired_snapshots, SnapshotFilter,
};
use crate::campaigns::{authorize_campaign, XrmCampaign};
use crate::schema::marketing_campaigns;
use crate::state::AppState;

#[derive(Debug, Default, Deserialize)]
pub struct EmlQuery {
    pub recipient_id: Option<Uuid>,
    pub contact_id: Option<Uuid>,
    pub email: Option<String>,
    pub message_id: Option<String>,
    pub run_id: Option<String>,
}

impl EmlQuery {
    fn filter(&self) -> SnapshotFilter {
        SnapshotFilter {
            recipient_id: self.recipient_id,
            contact_id: self.contact_id,
            email: self.email.clone(),
            message_id: self.message_id.clone(),
            run_id: self.run_id.clone(),
        }
    }
}

struct ResolvedEml {
    eml: String,
    snapshot: Option<CampaignEmailSnapshot>,
}

fn load_authorized_campaign(
    conn: &mut PgConnection,
    headers: &HeaderMap,
    id: Uuid,
) -> Result<XrmCampaign, (StatusCode, String)> {
    let campaign: XrmCampaign = marketing_campaigns::table
        .filter(marketing_campaigns::id.eq(id))
        .first(conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "Campaign not found".to_string()))?;
    authorize_campaign(&campaign, conn, headers)?;
    Ok(campaign)
}

fn purge_expired_best_effort(
    conn: &mut PgConnection,
    campaign_id: Uuid,
) {
    if let Err(error) = purge_expired_snapshots(conn, campaign_id, chrono::Utc::now()) {
        log::warn!("campaign {campaign_id} expired EML purge failed: {error}");
    }
}

fn select_campaign_level_eml(
    stored_level: Option<&str>,
    snapshot: Option<CampaignEmailSnapshot>,
) -> Option<ResolvedEml> {
    // Always prefer the exact latest stored snapshot bytes: the legacy
    // `email_eml` mirror may have lost trailing CRLF or other exact bytes.
    if let Some(snapshot) = snapshot {
        let eml = snapshot.eml.clone();
        return Some(ResolvedEml {
            eml,
            snapshot: Some(snapshot),
        });
    }
    stored_level
        .filter(|value| !value.trim().is_empty())
        .map(|eml| ResolvedEml {
            eml: eml.to_string(),
            snapshot: None,
        })
}

fn resolve_eml(
    conn: &mut PgConnection,
    campaign: &XrmCampaign,
    query: &EmlQuery,
) -> Result<Option<ResolvedEml>, (StatusCode, String)> {
    purge_expired_best_effort(conn, campaign.id);
    let filter = query.filter();
    let stored_level = campaign.email_eml.as_deref();
    if filter.is_empty() {
        let snapshot = find_snapshot(conn, campaign.id, &filter)
            .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error))?;
        return Ok(select_campaign_level_eml(stored_level, snapshot));
    }
    let snapshot = find_snapshot(conn, campaign.id, &filter)
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error))?;
    Ok(snapshot.map(|snapshot| {
        let eml = snapshot.eml.clone();
        ResolvedEml {
            eml,
            snapshot: Some(snapshot),
        }
    }))
}

/// `GET /api/xrm/campaigns/:id/eml` — download an archived `.eml` snapshot.
pub async fn get_campaign_eml(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Query(query): Query<EmlQuery>,
) -> Result<Response, (StatusCode, String)> {
    let mut conn = state
        .conn
        .get()
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {error}")))?;
    let campaign = load_authorized_campaign(&mut conn, &headers, id)?;
    let Some(resolved) = resolve_eml(&mut conn, &campaign, &query)? else {
        return Err((
            StatusCode::NOT_FOUND,
            "No EML snapshot is stored for this campaign".to_string(),
        ));
    };

    let disposition = format!("attachment; filename=\"campaign-{id}.eml\"");
    let disposition = HeaderValue::from_str(&disposition)
        .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "Invalid filename".to_string()))?;

    let mut response = Response::new(Body::from(resolved.eml));
    let headers_mut = response.headers_mut();
    headers_mut.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("message/rfc822; charset=utf-8"),
    );
    headers_mut.insert(header::CONTENT_DISPOSITION, disposition);
    headers_mut.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers_mut.insert(
        HeaderName::from_static("x-content-type-options"),
        HeaderValue::from_static("nosniff"),
    );
    let eml_sha256 = resolved
        .snapshot
        .as_ref()
        .map(|snapshot| snapshot.eml_sha256.clone())
        .unwrap_or_else(|| hex::encode(sha2::Sha256::digest(resolved.eml.as_bytes())));
    if let Ok(value) = HeaderValue::from_str(&eml_sha256) {
        headers_mut.insert(HeaderName::from_static("x-campaign-eml-sha256"), value);
    }
    Ok(response)
}

/// `GET /api/xrm/campaigns/:id/eml/snapshots` — list correlated metadata.
pub async fn list_campaign_eml_snapshots(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Query(query): Query<EmlQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = state
        .conn
        .get()
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {error}")))?;
    let campaign = load_authorized_campaign(&mut conn, &headers, id)?;
    purge_expired_best_effort(&mut conn, id);
    let snapshots = load_campaign_snapshots(&mut conn, id)
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error))?;
    let filter = query.filter();
    let summaries: Vec<SnapshotSummary> = snapshots
        .iter()
        .filter(|snapshot| filter.matches(snapshot))
        .map(CampaignEmailSnapshot::summary)
        .collect();
    let has_campaign_level = campaign
        .email_eml
        .as_deref()
        .map(str::trim)
        .is_some_and(|value| !value.is_empty());
    Ok(Json(serde_json::json!({
        "campaign_id": id,
        "count": summaries.len(),
        "snapshots": summaries,
        "has_campaign_level_snapshot": has_campaign_level,
    })))
}

/// `GET /api/xrm/campaigns/:id/eml/render` — archived HTML preview.
pub async fn render_campaign_eml(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Query(query): Query<EmlQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = state
        .conn
        .get()
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {error}")))?;
    let campaign = load_authorized_campaign(&mut conn, &headers, id)?;
    let Some(resolved) = resolve_eml(&mut conn, &campaign, &query)? else {
        return Err((
            StatusCode::NOT_FOUND,
            "No EML snapshot is stored for this campaign".to_string(),
        ));
    };
    let rendered = render_archived_html(&resolved.eml);
    let summary = resolved.snapshot.map(|snapshot| snapshot.summary());
    Ok(Json(serde_json::json!({
        "campaign_id": id,
        "snapshot": summary,
        "html": rendered.html,
        "text": rendered.text,
        "download_url": format!("/api/xrm/campaigns/{id}/eml"),
    })))
}

#[cfg(test)]
mod tests {
    use super::select_campaign_level_eml;
    use crate::campaign_eml::fixture::sample_snapshot;
    use uuid::Uuid;

    #[test]
    fn campaign_level_fallback_prefers_exact_latest_snapshot_bytes() {
        let snapshot = sample_snapshot(
            Uuid::from_u128(0x4659_1001),
            None,
            None,
            None,
            None,
            Uuid::from_u128(0x4659_1002),
            Some(Uuid::from_u128(0x4659_1003)),
            "ada@example.test",
            "Ada",
            0,
        );
        let trimmed = snapshot.eml.trim().to_string();
        let resolved = match select_campaign_level_eml(Some(&trimmed), Some(snapshot.clone())) {
            Some(value) => value,
            None => {
                assert!(false, "snapshot selection returned nothing");
                return;
            }
        };
        assert_eq!(resolved.eml, snapshot.eml);
        assert_eq!(resolved.eml.len(), snapshot.eml_size_bytes);
        assert_eq!(
            resolved.snapshot.map(|item| item.eml_sha256),
            Some(snapshot.eml_sha256.clone())
        );
        let fallback = match select_campaign_level_eml(Some(&snapshot.eml), None) {
            Some(value) => value,
            None => {
                assert!(false, "stored fallback returned nothing");
                return;
            }
        };
        assert_eq!(fallback.eml, snapshot.eml);
        assert!(fallback.snapshot.is_none());
    }
}
