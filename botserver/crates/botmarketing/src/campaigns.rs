use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use uuid::Uuid;

use crate::campaign_audience::{conflict, db_error, targeted};
use crate::schema::marketing_campaigns;
use crate::state::AppState;

#[derive(Debug, Clone, Serialize, Deserialize, Queryable, Insertable, AsChangeset)]
#[diesel(table_name = marketing_campaigns)]
pub struct XrmCampaign {
    pub id: Uuid,
    pub org_id: Option<Uuid>,
    pub bot_id: Option<Uuid>,
    pub name: String,
    pub status: Option<String>,
    pub campaign_type: String,
    pub content_template: Option<serde_json::Value>,
    pub starts_at: Option<DateTime<Utc>>,
    pub sent_at: Option<DateTime<Utc>>,
    pub ends_at: Option<DateTime<Utc>>,
    pub metrics: Option<serde_json::Value>,
    pub budget: Option<bigdecimal::BigDecimal>,
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,
    pub deal_id: Option<Uuid>,
    pub branch_id: Uuid,
    pub run_offset: Option<i32>,
    pub pause_requested: Option<bool>,
    pub stop_requested: Option<bool>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
    /// Complete RFC 5322/MIME EML snapshot (open IETF format, images embedded).
    /// Excluded from JSON list/detail responses so campaign APIs stay small; it
    /// is served as a downloadable `.eml` by `GET /api/xrm/campaigns/:id/eml`.
    #[serde(default, skip_serializing)]
    pub email_eml: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateCampaignRequest {
    pub name: String,
    /// `channel` is accepted as an alias: the XRM modal used to post the select
    /// under that name, so a cached/older client must still persist the channel
    /// it chose instead of silently creating an e-mail campaign (#3078).
    #[serde(default, alias = "channel")]
    pub campaign_type: Option<String>,
    pub scheduled_at: Option<String>,
    pub budget: Option<f64>,
    pub metrics: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateCampaignRequest {
    pub name: Option<String>,
    pub status: Option<String>,
    pub expected_update: Option<DateTime<Utc>>,
    #[serde(default, alias = "channel")]
    pub campaign_type: Option<String>,
    pub scheduled_at: Option<String>,
    pub budget: Option<f64>,
    pub metrics: Option<serde_json::Value>,
}

/// Storage spelling of a campaign channel (`campaign_type`).
///
/// Publish and the campaign worker compare this string case-sensitively
/// (`"whatsapp"`, `"multi"`), so `"WhatsApp"` must not be stored verbatim: it
/// would pass the API round-trip and then fan out as e-mail. Empty and
/// oversized values are rejected so a UI default can never overwrite a stored
/// channel (#3078).
fn normalize_campaign_type(raw: &str) -> Option<String> {
    let value = raw.trim().to_ascii_lowercase();
    if value.is_empty() || value.len() > 32 {
        return None;
    }
    Some(value)
}

/// Parses the two schedule shapes the suite sends: full RFC3339 from Campaign
/// Studio and the bare `datetime-local` value (`YYYY-MM-DDTHH:MM[:SS]`) from
/// the XRM modal. The latter used to be dropped by `parse_from_rfc3339` and,
/// on update, silently cleared an existing `starts_at` (#3078).
fn parse_scheduled_at(raw: &str) -> Option<DateTime<Utc>> {
    let value = raw.trim();
    if value.is_empty() {
        return None;
    }
    if let Ok(parsed) = DateTime::parse_from_rfc3339(value) {
        return Some(parsed.with_timezone(&Utc));
    }
    [
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%dT%H:%M",
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%d %H:%M",
    ]
    .iter()
    .find_map(|format| chrono::NaiveDateTime::parse_from_str(value, format).ok())
    .map(|naive| naive.and_utc())
}

pub async fn list_campaigns(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<Vec<XrmCampaign>>, (StatusCode, String)> {
    let mut conn = state.conn.get().map_err(|e| {
        (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}"))
    })?;

    let (_, default_branch_id, _) = state.get_scope();
    let resolved = crate::scope::branch_from_jwt(&headers, &mut conn);
    let branch_id = resolved.unwrap_or(default_branch_id);
    if let Err(error) = crate::campaign::fixture::ensure_sample_fixture_for_branch(&mut conn, branch_id) {
        log::warn!("Campaign sample fixture was not seeded: {error}");
    }

    let mut campaigns: Vec<XrmCampaign> = marketing_campaigns::table
        .filter(marketing_campaigns::branch_id.eq(branch_id))
        .order(marketing_campaigns::created_at.desc())
        .load(&mut conn)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Query error: {e}")))?;

    if resolved.is_none() {
        campaigns.retain(|campaign| !targeted(campaign));
    }
    // #4640 — delivery counters are derived from the recipient queue so the
    // monitor shows live queued/pending/suppressed/failed totals (including
    // dead_letter failures) before and after a reload.
    let campaign_ids: Vec<Uuid> = campaigns.iter().map(|campaign| campaign.id).collect();
    let summaries = crate::campaign_recipients::campaign_recipient_summaries(&mut conn, &campaign_ids)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Recipient summary error: {e}")))?;
    let engagement = crate::campaign_activity::engagement_by_campaign(&mut conn, &campaign_ids)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Engagement query error: {e}")))?;
    for campaign in &mut campaigns {
        let summary = summaries.get(&campaign.id).cloned().unwrap_or_default();
        let mut merged = crate::campaign_recipients::metrics_with_summary(
            campaign.metrics.as_ref(),
            &summary,
        );
        if let (Some((opened, clicked)), Some(map)) =
            (engagement.get(&campaign.id), merged.as_object_mut())
        {
            map.insert("opened".to_string(), serde_json::json!(*opened));
            map.insert("clicked".to_string(), serde_json::json!(*clicked));
        }
        campaign.metrics = Some(merged);
    }
    Ok(Json(campaigns))
}

pub async fn get_campaign(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<XrmCampaign>, (StatusCode, String)> {
    let mut conn = state.conn.get().map_err(|e| {
        (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}"))
    })?;

    let campaign: XrmCampaign = marketing_campaigns::table
        .filter(marketing_campaigns::id.eq(id))
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "Campaign not found".to_string()))?;
    authorize_campaign(&campaign, &mut conn, &headers)?;
    let mut campaign = campaign;
    let engagement = crate::campaign_activity::engagement_by_campaign(&mut conn, &[campaign.id])
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Engagement query error: {e}")))?;
    if let Some((opened, clicked)) = engagement.get(&campaign.id) {
        if let Some(map) = campaign.metrics.as_mut().and_then(|value| value.as_object_mut()) {
            map.insert("opened".to_string(), serde_json::json!(*opened));
            map.insert("clicked".to_string(), serde_json::json!(*clicked));
        }
    }

    Ok(Json(campaign))
}

/// `GET /api/xrm/campaigns/:id/eml` — compatibility re-export; the handler lives
/// in the snapshot-specific `campaign_eml::api` module (#4659).
pub use crate::campaign_eml::api::get_campaign_eml;

/// Refuses a campaign that belongs to another tenant.
///
/// The campaign routes are mounted on the authenticated API, so a caller from
/// one org must not read, mutate, publish or send another org's campaign by
/// guessing its UUID. Mirrors `campaign_approval::load_campaign` (#3078).
pub(crate) fn authorize_campaign(
    campaign: &XrmCampaign,
    conn: &mut diesel::PgConnection,
    headers: &HeaderMap,
) -> Result<(), (StatusCode, String)> {
    let resolved = crate::scope::branch_from_jwt(headers, conn);
    if resolved.is_some_and(|branch| campaign.branch_id != branch)
        || (targeted(campaign) && resolved.is_none())
    {
        return Err((StatusCode::NOT_FOUND, "Campaign not found".to_string()));
    }
    Ok(())
}

pub async fn create_campaign(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<CreateCampaignRequest>,
) -> Result<Json<XrmCampaign>, (StatusCode, String)> {
    let mut conn = state.conn.get().map_err(|e| {
        (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}"))
    })?;

    let (_, default_branch_id, _) = state.get_scope();
    let resolved = crate::scope::branch_from_jwt(&headers, &mut conn);
    let branch_id = resolved.unwrap_or(default_branch_id);
    let id = Uuid::new_v4();
    let now = Utc::now();

    let starts_at = req.scheduled_at.as_deref().and_then(parse_scheduled_at);
    let campaign_type = req
        .campaign_type
        .as_deref()
        .and_then(normalize_campaign_type)
        .unwrap_or_else(|| "email".to_string());

    // Campaign content (subject/body) and counters live in the metrics
    // jsonb payload (Campaign Studio WYSIWYG editor persists content here).
    let mut metrics = serde_json::json!({
        "sent": 0,
        "delivered": 0,
        "failed": 0,
        "opened": 0,
        "clicked": 0,
        "replied": 0
    });
    if let Some(extra) = req.metrics {
        if let (Some(base), Some(extra_obj)) = (metrics.as_object_mut(), extra.as_object()) {
            for (k, v) in extra_obj {
                base.insert(k.clone(), v.clone());
            }
        }
    }

    if let Some(data) = metrics.as_object_mut() {
        data.remove("approval");
        if data.contains_key("xrm_category") && resolved.is_none() {
            return Err((StatusCode::FORBIDDEN, "Missing campaign branch".into()));
        }
    }

    if metrics.get("xrm_category").is_some() {
        crate::campaign_audience::validate(&metrics, &campaign_type)?;
    }
    let campaign = XrmCampaign {
        id,
        branch_id,
        deal_id: None,
        name: req.name,
        status: Some("draft".to_string()),
        content_template: Some(serde_json::json!({})),
        sent_at: None,
        campaign_type,
        starts_at,
        ends_at: None,
        budget: req.budget.map(|b| bigdecimal::BigDecimal::try_from(b).unwrap_or_else(|_| bigdecimal::BigDecimal::from(0))),
        metrics: Some(metrics),
        run_offset: Some(0),
        pause_requested: Some(false),
        stop_requested: Some(false),
        started_at: None,
        completed_at: None,
        email_eml: None,
        created_at: Some(now),
        updated_at: Some(now),
        org_id: None,
        bot_id: None,
    };

    diesel::insert_into(marketing_campaigns::table)
        .values(&campaign)
        .execute(&mut conn)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Insert error: {e}")))?;

    Ok(Json(campaign))
}

pub async fn update_campaign(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateCampaignRequest>,
) -> Result<Json<XrmCampaign>, (StatusCode, String)> {
    let mut conn = state.conn.get().map_err(|e| {
        (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}"))
    })?;

    let now = Utc::now();
    let existing: XrmCampaign = marketing_campaigns::table
        .filter(marketing_campaigns::id.eq(id))
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "Campaign not found".to_string()))?;
    authorize_campaign(&existing, &mut conn, &headers)?;

    let category_campaign = targeted(&existing);
    if category_campaign && (existing.status.as_deref() != Some("draft")
        || existing.sent_at.is_some() || req.expected_update != existing.updated_at
        || req.status.is_some()) {
        return Err(conflict());
    }
    let mut stored = existing.metrics.clone().unwrap_or_else(|| serde_json::json!({}));
    if let Some(extra) = req.metrics.as_ref().and_then(|m| m.as_object()) {
        if !category_campaign && extra.contains_key("xrm_category") {
            return Err(conflict());
        }
        if let Some(base) = stored.as_object_mut() {
            for (key, value) in extra {
                if key != "approval" {
                    base.insert(key.clone(), value.clone());
                }
            }
        }
    }
    let channel = req.campaign_type.as_deref().and_then(normalize_campaign_type);
    // Approval is bound to the reviewed content, not to the campaign row. Any
    // edit that changes the channel, message or audience must put the campaign
    // back into review — for relationship drafts and Campaign Studio drafts
    // alike. Counters and schedule changes keep the decision.
    let content_changed = channel
        .as_deref()
        .is_some_and(|value| value != existing.campaign_type.as_str())
        || req
            .metrics
            .as_ref()
            .and_then(|m| m.as_object())
            .is_some_and(|extra| {
                ["subject", "body", "images", "segment"]
                    .iter()
                    .any(|key| {
                        extra.get(*key).is_some_and(|value| {
                            existing.metrics.as_ref().and_then(|m| m.get(*key)) != Some(value)
                        })
                    })
            });
    if category_campaign || content_changed {
        stored["approval"] = serde_json::json!({"state": "none"});
        if content_changed {
            // #4640 — mid-run content edits create a new revision awaiting a
            // fresh review; sent recipients stay terminal and unsent queued
            // rows send the newly approved snapshot on the next pass.
            let next_revision = existing
                .metrics
                .as_ref()
                .and_then(|m| m.get("content_revision"))
                .and_then(|v| v.as_u64())
                .unwrap_or(0)
                + 1;
            let version = crate::template_impact::content_version(
                stored.get("subject").and_then(|v| v.as_str()),
                stored.get("body").and_then(|v| v.as_str()),
            );
            let version_subject = stored.get("subject").cloned().unwrap_or(serde_json::Value::Null);
            let version_body = stored.get("body").cloned().unwrap_or(serde_json::Value::Null);
            if let Some(map) = stored.as_object_mut() {
                map.insert("content_revision".to_string(), serde_json::json!(next_revision));
                let versions = map
                    .entry("content_versions".to_string())
                    .or_insert_with(|| serde_json::json!([]));
                if let Some(list) = versions.as_array_mut() {
                    list.push(serde_json::json!({
                        "revision": next_revision,
                        "content_version": version,
                        "subject": version_subject,
                        "body": version_body,
                        "updated_at": now.to_rfc3339(),
                        "approval": "pending",
                    }));
                }
            }
        }
    }
    if category_campaign {
        crate::campaign_audience::validate(&stored, channel.as_deref().unwrap_or(&existing.campaign_type))?;
    }
    let schedule = match req.scheduled_at.as_deref() {
        Some("") if category_campaign => Some(None),
        Some(value) => parse_scheduled_at(value).map(Some),
        None => None,
    };
    // A concurrent approval or send must win over a stale form submission.
    diesel::update(marketing_campaigns::table
        .filter(marketing_campaigns::id.eq(id))
        .filter(marketing_campaigns::updated_at.is_not_distinct_from(existing.updated_at)))
        .set((
            req.name.map(|v| marketing_campaigns::name.eq(v)),
            req.status.map(|v| marketing_campaigns::status.eq(v)),
            channel.map(|v| marketing_campaigns::campaign_type.eq(v)),
            schedule.map(|v| marketing_campaigns::starts_at.eq(v)),
            req.budget.and_then(|b| bigdecimal::BigDecimal::try_from(b).ok()).map(|v| marketing_campaigns::budget.eq(v)),
            marketing_campaigns::metrics.eq(stored),
            marketing_campaigns::updated_at.eq(now),
        ))
        .get_result::<XrmCampaign>(&mut conn)
        .optional().map_err(db_error)?.map(Json).ok_or_else(conflict)
}

pub async fn delete_campaign(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = state.conn.get().map_err(|e| {
        (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}"))
    })?;

    let existing: XrmCampaign = marketing_campaigns::table
        .filter(marketing_campaigns::id.eq(id))
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "Campaign not found".to_string()))?;
    authorize_campaign(&existing, &mut conn, &headers)?;

    if targeted(&existing) && existing.status.as_deref() != Some("draft") { return Err(conflict()); }
    // #4659 — archived emails follow legal hold and retention rules: a legal
    // hold blocks campaign deletion; otherwise deleting the campaign purges its
    // `.eml` snapshots and asset manifests (recipients cascade as well).
    if crate::campaign_eml::archive_blocks_deletion(existing.metrics.as_ref()) {
        return Err((
            StatusCode::CONFLICT,
            "campaign is under legal hold; archived emails cannot be deleted".to_string(),
        ));
    }
    let removed = diesel::delete(marketing_campaigns::table.filter(marketing_campaigns::id.eq(id))
        .filter(marketing_campaigns::updated_at.is_not_distinct_from(existing.updated_at)))
        .execute(&mut conn)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Delete error: {e}")))?;
    if removed == 0 {
        return Err((StatusCode::NOT_FOUND, "Campaign not found".to_string()));
    }
    crate::campaign_eml::store::purge_campaign_archive(&mut conn, id)
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error))?;

    Ok(Json(serde_json::json!({ "status": "deleted" })))
}

pub use crate::campaign_send::send_campaign;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_the_channel_to_its_storage_spelling() {
        assert_eq!(normalize_campaign_type(" WhatsApp ").as_deref(), Some("whatsapp"));
        assert_eq!(normalize_campaign_type("MULTI").as_deref(), Some("multi"));
        // A UI default must never overwrite a stored channel with nothing.
        assert_eq!(normalize_campaign_type("   "), None);
        assert_eq!(normalize_campaign_type(&"x".repeat(33)), None);
    }

    #[test]
    fn accepts_both_schedule_shapes_the_suite_sends() {
        let local = parse_scheduled_at("2026-12-24T18:30").expect("datetime-local parses");
        assert_eq!(local.to_rfc3339(), "2026-12-24T18:30:00+00:00");
        assert_eq!(
            parse_scheduled_at("2026-12-24T18:30:15").map(|value| value.to_rfc3339()),
            Some("2026-12-24T18:30:15+00:00".to_string())
        );
        assert_eq!(
            parse_scheduled_at("2026-12-24T18:30:00Z").map(|value| value.to_rfc3339()),
            Some("2026-12-24T18:30:00+00:00".to_string())
        );
        assert_eq!(parse_scheduled_at("  "), None);
        assert_eq!(parse_scheduled_at("next tuesday"), None);
    }

    /// The two request structs are what the browser actually posts; an older
    /// modal sent `channel`, and it must land in `campaign_type` (#3078).
    #[test]
    fn accepts_channel_as_an_alias_for_campaign_type() {
        let created: CreateCampaignRequest =
            serde_json::from_str(r#"{"name":"Promo","channel":"WHATSAPP"}"#)
                .expect("request deserializes");
        assert_eq!(created.campaign_type.as_deref(), Some("WHATSAPP"));
        let updated: UpdateCampaignRequest =
            serde_json::from_str(r#"{"channel":"instagram"}"#).expect("request deserializes");
        assert_eq!(updated.campaign_type.as_deref(), Some("instagram"));
    }
}
