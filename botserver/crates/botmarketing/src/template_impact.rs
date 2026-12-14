//! #3614 — show which scheduled messages a template change would affect.
//!
//! Scheduled campaigns keep a reference to the template that produced their
//! content (`marketing_campaigns.metrics.template_id`). The durable worker
//! resolves that template when it sends, so editing the template changes what
//! those campaigns still have to deliver. Before the editor applies such an
//! edit it asks for this list and requires an explicit confirmation, instead
//! of letting the change cascade silently.

use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use serde::Serialize;
use serde_json::Value;
use std::cmp::Ordering;
use std::sync::Arc;
use uuid::Uuid;

use crate::schema::marketing_campaigns;
use crate::state::AppState;

/// Campaign states that are already finished and can no longer be changed by
/// a template edit.
const CLOSED_STATUSES: [&str; 5] = ["completed", "stopped", "sent", "cancelled", "canceled"];

/// One scheduled campaign that still has to send with the template.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ScheduledImpact {
    pub campaign_id: Uuid,
    pub name: String,
    pub channel: String,
    pub status: String,
    pub scheduled_at: Option<DateTime<Utc>>,
}

fn template_id_from_metrics(metrics: Option<&Value>) -> Option<Uuid> {
    metrics
        .and_then(|value| value.get("template_id"))
        .and_then(Value::as_str)
        .and_then(|raw| Uuid::parse_str(raw).ok())
}

/// Pure predicate behind the impact list: a campaign is affected when it
/// references the template, has not been sent yet and is either scheduled /
/// running or has a future send date.
pub(crate) fn is_affected(
    status: Option<&str>,
    starts_at: Option<DateTime<Utc>>,
    sent_at: Option<DateTime<Utc>>,
    metrics: Option<&Value>,
    template_id: Uuid,
    now: DateTime<Utc>,
) -> bool {
    if sent_at.is_some() || template_id_from_metrics(metrics) != Some(template_id) {
        return false;
    }
    let status = status.unwrap_or_default().to_ascii_lowercase();
    if CLOSED_STATUSES.contains(&status.as_str()) {
        return false;
    }
    let scheduled = matches!(status.as_str(), "scheduled" | "running");
    let upcoming = starts_at.is_some_and(|at| at > now);
    scheduled || upcoming
}

/// Loads every scheduled campaign of `branch_id` that still sends with
/// `template_id`, ordered by the next send date.
pub(crate) fn affected_for_template(
    conn: &mut PgConnection,
    branch_id: Uuid,
    template_id: Uuid,
) -> Result<Vec<ScheduledImpact>, diesel::result::Error> {
    type CampaignRow = (
        Uuid,
        String,
        String,
        Option<String>,
        Option<DateTime<Utc>>,
        Option<DateTime<Utc>>,
        Option<Value>,
    );

    let rows: Vec<CampaignRow> = marketing_campaigns::table
        .filter(marketing_campaigns::branch_id.eq(branch_id))
        .select((
            marketing_campaigns::id,
            marketing_campaigns::name,
            marketing_campaigns::campaign_type,
            marketing_campaigns::status,
            marketing_campaigns::starts_at,
            marketing_campaigns::sent_at,
            marketing_campaigns::metrics,
        ))
        .load(conn)?;

    let now = Utc::now();
    let mut affected: Vec<ScheduledImpact> = rows
        .into_iter()
        .filter(|(_, _, _, status, starts_at, sent_at, metrics)| {
            is_affected(
                status.as_deref(),
                *starts_at,
                *sent_at,
                metrics.as_ref(),
                template_id,
                now,
            )
        })
        .map(|(campaign_id, name, channel, status, scheduled_at, _, _)| ScheduledImpact {
            campaign_id,
            name,
            channel,
            status: status.unwrap_or_else(|| "scheduled".to_string()),
            scheduled_at,
        })
        .collect();

    affected.sort_by(|left, right| match (left.scheduled_at, right.scheduled_at) {
        (Some(a), Some(b)) => a.cmp(&b),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => left.name.cmp(&right.name),
    });
    Ok(affected)
}

/// `GET /api/xrm/templates/:id/impact` — scheduled messages still using the
/// template. The editor renders this list and asks for confirmation before it
/// saves a content change.
pub async fn template_impact(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let mut conn = state
        .conn
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}")))?;
    let branch_id = crate::templates::caller_branch(&state, &headers, &mut conn);

    crate::templates::load_scoped_template(&mut conn, id, branch_id)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Query error: {e}")))?
        .ok_or((StatusCode::NOT_FOUND, "Template not found".to_string()))?;

    let affected = affected_for_template(&mut conn, branch_id, id)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Query error: {e}")))?;

    Ok(Json(serde_json::json!({
        "template_id": id,
        "count": affected.len(),
        "affected": affected,
    })))
}

#[cfg(test)]
mod tests {
    use super::{is_affected, ScheduledImpact};
    use chrono::{Duration, Utc};
    use serde_json::json;
    use uuid::Uuid;

    fn metrics(template_id: Uuid) -> serde_json::Value {
        json!({ "template_id": template_id.to_string() })
    }

    #[test]
    fn a_scheduled_campaign_with_the_template_is_affected() {
        let template = Uuid::new_v4();
        let value = metrics(template);
        assert!(is_affected(
            Some("scheduled"),
            None,
            None,
            Some(&value),
            template,
            Utc::now()
        ));
    }

    #[test]
    fn a_running_campaign_is_still_affected_for_its_remaining_messages() {
        let template = Uuid::new_v4();
        let value = metrics(template);
        assert!(is_affected(
            Some("running"),
            None,
            None,
            Some(&value),
            template,
            Utc::now()
        ));
    }

    #[test]
    fn a_draft_with_a_future_send_date_is_affected() {
        let template = Uuid::new_v4();
        let value = metrics(template);
        assert!(is_affected(
            Some("draft"),
            Some(Utc::now() + Duration::hours(2)),
            None,
            Some(&value),
            template,
            Utc::now()
        ));
    }

    #[test]
    fn drafts_without_a_schedule_and_finished_campaigns_are_not_affected() {
        let template = Uuid::new_v4();
        let value = metrics(template);
        let now = Utc::now();
        assert!(!is_affected(Some("draft"), None, None, Some(&value), template, now));
        assert!(!is_affected(
            Some("completed"),
            Some(now + Duration::hours(2)),
            None,
            Some(&value),
            template,
            now
        ));
        assert!(!is_affected(
            Some("scheduled"),
            None,
            Some(now),
            Some(&value),
            template,
            now
        ));
    }

    #[test]
    fn a_campaign_using_another_template_is_not_affected() {
        let template = Uuid::new_v4();
        let other = metrics(Uuid::new_v4());
        assert!(!is_affected(
            Some("scheduled"),
            None,
            None,
            Some(&other),
            template,
            Utc::now()
        ));
    }

    #[test]
    fn impact_rows_serialize_with_an_optional_send_date() {
        let row = ScheduledImpact {
            campaign_id: Uuid::new_v4(),
            name: "Launch".to_string(),
            channel: "email".to_string(),
            status: "scheduled".to_string(),
            scheduled_at: None,
        };
        let value = serde_json::to_value(row).unwrap_or_default();
        assert_eq!(value["name"], "Launch");
        assert!(value["scheduled_at"].is_null());
    }
}
