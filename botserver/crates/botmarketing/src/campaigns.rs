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
    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or(default_branch_id);

    let campaigns: Vec<XrmCampaign> = marketing_campaigns::table
        .filter(marketing_campaigns::branch_id.eq(branch_id))
        .order(marketing_campaigns::created_at.desc())
        .load(&mut conn)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Query error: {e}")))?;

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

    Ok(Json(campaign))
}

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
    if let Some(branch) = crate::scope::branch_from_jwt(headers, conn) {
        if campaign.branch_id != branch {
            return Err((StatusCode::NOT_FOUND, "Campaign not found".to_string()));
        }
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
    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or(default_branch_id);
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

    diesel::update(marketing_campaigns::table.filter(marketing_campaigns::id.eq(id)))
        .set(marketing_campaigns::updated_at.eq(now))
        .execute(&mut conn)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Update error: {e}")))?;

    if let Some(name) = req.name {
        diesel::update(marketing_campaigns::table.filter(marketing_campaigns::id.eq(id)))
            .set(marketing_campaigns::name.eq(name))
            .execute(&mut conn)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Update error: {e}")))?;
    }
    if let Some(status) = req.status {
        diesel::update(marketing_campaigns::table.filter(marketing_campaigns::id.eq(id)))
            .set(marketing_campaigns::status.eq(Some(status)))
            .execute(&mut conn)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Update error: {e}")))?;
    }
    if let Some(campaign_type) = req.campaign_type.as_deref().and_then(normalize_campaign_type) {
        diesel::update(marketing_campaigns::table.filter(marketing_campaigns::id.eq(id)))
            .set(marketing_campaigns::campaign_type.eq(campaign_type))
            .execute(&mut conn)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Update error: {e}")))?;
    }
    if let Some(scheduled) = req.scheduled_at.as_deref() {
        // A value the server cannot parse must not wipe the stored schedule:
        // keep `starts_at` and say so, instead of writing NULL (#3078).
        match parse_scheduled_at(scheduled) {
            Some(starts_at) => {
                diesel::update(marketing_campaigns::table.filter(marketing_campaigns::id.eq(id)))
                    .set(marketing_campaigns::starts_at.eq(Some(starts_at)))
                    .execute(&mut conn)
                    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Update error: {e}")))?;
            }
            None => log::warn!(
                "Campaign {id}: ignoring unparseable scheduled_at {scheduled:?}; keeping the stored value"
            ),
        }
    }
    if let Some(budget) = req.budget {
        diesel::update(marketing_campaigns::table.filter(marketing_campaigns::id.eq(id)))
            .set(marketing_campaigns::budget.eq(bigdecimal::BigDecimal::try_from(budget).unwrap_or_else(|_| bigdecimal::BigDecimal::from(0))))
            .execute(&mut conn)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Update error: {e}")))?;
    }
    if let Some(metrics) = req.metrics {
        let mut stored: serde_json::Value = marketing_campaigns::table
            .filter(marketing_campaigns::id.eq(id))
            .select(marketing_campaigns::metrics)
            .first(&mut conn)
            .optional()
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Query error: {e}")))?
            .flatten()
            .unwrap_or_else(|| serde_json::json!({}));
        if let (Some(base), Some(extra_obj)) = (stored.as_object_mut(), metrics.as_object()) {
            for (k, v) in extra_obj {
                base.insert(k.clone(), v.clone());
            }
        }
        diesel::update(marketing_campaigns::table.filter(marketing_campaigns::id.eq(id)))
            .set(marketing_campaigns::metrics.eq(Some(stored)))
            .execute(&mut conn)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Update error: {e}")))?;
    }

    get_campaign(State(state), headers, Path(id)).await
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

    let removed = diesel::delete(marketing_campaigns::table.filter(marketing_campaigns::id.eq(id)))
        .execute(&mut conn)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Delete error: {e}")))?;
    if removed == 0 {
        return Err((StatusCode::NOT_FOUND, "Campaign not found".to_string()));
    }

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
