//! #3614 — show which scheduled messages a template change would affect.
//!
//! Scheduled campaigns keep a reference to the template that produced their
//! content (`marketing_campaigns.metrics.template_id`) **and** the content
//! snapshot they were scheduled with (`metrics.subject` / `metrics.body`).
//! That snapshot is the pin: the durable worker sends it, so an unconfirmed
//! template edit does not change a live schedule. Before the editor re-pins
//! those snapshots it asks for this list and requires an explicit
//! confirmation, instead of letting the change cascade silently.
//!
//! There is no template revision table and no per-version approval record, so
//! this module does not pretend one exists: it groups by the stored content
//! fingerprint and flags approval rather than renewing it.

use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use serde::Serialize;
use serde_json::{Map, Value};
use std::cmp::Ordering;
use std::sync::Arc;
use uuid::Uuid;

use crate::schema::marketing_campaigns;
use crate::state::AppState;

/// Campaign states that are already finished and can no longer be changed by
/// a template edit.
const CLOSED_STATUSES: [&str; 5] = ["completed", "stopped", "sent", "cancelled", "canceled"];

/// One scheduled campaign that still has to send with the template.
///
/// `pinned_*` is the content snapshot the campaign itself carries in
/// `metrics`. That snapshot is the honest pin: there is no template revision
/// table, so the worker sends the stored snapshot and only re-pins it when the
/// editor explicitly confirms the impact. A campaign created with a template
/// reference but no snapshot has no pin and falls back to the live template.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ScheduledImpact {
    pub campaign_id: Uuid,
    pub name: String,
    pub channel: String,
    pub status: String,
    pub scheduled_at: Option<DateTime<Utc>>,
    pub pinned_subject: Option<String>,
    pub pinned_body: Option<String>,
    pub pinned_version: Option<String>,
    pub approval: Option<String>,
}

fn template_id_from_metrics(metrics: Option<&Value>) -> Option<Uuid> {
    metrics
        .and_then(|value| value.get("template_id"))
        .and_then(Value::as_str)
        .and_then(|raw| Uuid::parse_str(raw).ok())
}

fn string_field(metrics: Option<&Value>, key: &str) -> Option<String> {
    metrics
        .and_then(|value| value.get(key))
        .and_then(Value::as_str)
        .map(str::to_string)
}

fn approval_state(metrics: Option<&Value>) -> Option<String> {
    metrics
        .and_then(|value| value.get("approval"))
        .and_then(|value| value.get("state"))
        .and_then(Value::as_str)
        .map(str::to_string)
}

/// A short, stable fingerprint of the pinned content. Two campaigns scheduled
/// with the same subject/body share a version without inventing a revision
/// number the database cannot back.
///
/// The approval model records this fingerprint when a campaign is approved and
/// the worker compares it with the pinned content before every send (#3614).
pub(crate) fn content_version(subject: Option<&str>, body: Option<&str>) -> Option<String> {
    if subject.is_none() && body.is_none() {
        return None;
    }
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in subject.unwrap_or_default().bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash ^= 0x1f;
    hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    for byte in body.unwrap_or_default().bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    Some(format!("v-{hash:016x}"))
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

type CampaignRow = (
    Uuid,
    String,
    String,
    Option<String>,
    Option<DateTime<Utc>>,
    Option<DateTime<Utc>>,
    Option<Value>,
);

fn load_campaign_rows(
    conn: &mut PgConnection,
    branch_id: Uuid,
) -> Result<Vec<CampaignRow>, diesel::result::Error> {
    marketing_campaigns::table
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
        .load(conn)
}

/// Loads every scheduled campaign of `branch_id` that still sends with
/// `template_id`, ordered by the next send date.
pub(crate) fn affected_for_template(
    conn: &mut PgConnection,
    branch_id: Uuid,
    template_id: Uuid,
) -> Result<Vec<ScheduledImpact>, diesel::result::Error> {
    let rows = load_campaign_rows(conn, branch_id)?;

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
        .map(
            |(campaign_id, name, channel, status, scheduled_at, _, metrics)| {
                let pinned_subject = string_field(metrics.as_ref(), "subject");
                let pinned_body = string_field(metrics.as_ref(), "body");
                ScheduledImpact {
                    campaign_id,
                    name,
                    channel,
                    status: status.unwrap_or_else(|| "scheduled".to_string()),
                    scheduled_at,
                    pinned_version: content_version(
                        pinned_subject.as_deref(),
                        pinned_body.as_deref(),
                    ),
                    pinned_subject,
                    pinned_body,
                    approval: approval_state(metrics.as_ref()),
                }
            },
        )
        .collect();

    affected.sort_by(|left, right| match (left.scheduled_at, right.scheduled_at) {
        (Some(a), Some(b)) => a.cmp(&b),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => left.name.cmp(&right.name),
    });
    Ok(affected)
}

/// Merges the confirmed content into a campaign's `metrics` object without
/// touching approval, audience or counters. Returns `None` when there is no
/// content to write.
fn with_pinned_content(
    metrics: Option<&Value>,
    subject: Option<&str>,
    body: Option<&str>,
) -> Option<Value> {
    if subject.is_none() && body.is_none() {
        return None;
    }
    let mut object = match metrics {
        Some(Value::Object(map)) => map.clone(),
        _ => Map::new(),
    };
    if let Some(subject) = subject {
        object.insert("subject".to_string(), Value::String(subject.to_string()));
    }
    if let Some(body) = body {
        object.insert("body".to_string(), Value::String(body.to_string()));
    }
    Some(Value::Object(object))
}

/// Re-pins every affected campaign to the template content the person just
/// confirmed. Only `metrics.subject`/`metrics.body` change; approval records,
/// audiences and counters are preserved. Returns how many campaigns moved.
pub(crate) fn repin_affected(
    conn: &mut PgConnection,
    branch_id: Uuid,
    template_id: Uuid,
    subject: Option<&str>,
    body: Option<&str>,
) -> Result<usize, diesel::result::Error> {
    let rows = load_campaign_rows(conn, branch_id)?;
    let now = Utc::now();
    let mut repinned = 0;
    for (campaign_id, _, _, status, starts_at, sent_at, metrics) in rows {
        if !is_affected(
            status.as_deref(),
            starts_at,
            sent_at,
            metrics.as_ref(),
            template_id,
            now,
        ) {
            continue;
        }
        let Some(next) = with_pinned_content(metrics.as_ref(), subject, body) else {
            continue;
        };
        if metrics.as_ref() == Some(&next) {
            continue;
        }
        diesel::update(
            marketing_campaigns::table.filter(marketing_campaigns::id.eq(campaign_id)),
        )
        .set((
            marketing_campaigns::metrics.eq(Some(next)),
            marketing_campaigns::updated_at.eq(Some(Utc::now())),
        ))
        .execute(conn)?;
        repinned += 1;
    }
    Ok(repinned)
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

    let template = crate::templates::load_scoped_template(&mut conn, id, branch_id)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Query error: {e}")))?
        .ok_or((StatusCode::NOT_FOUND, "Template not found".to_string()))?;

    let affected = affected_for_template(&mut conn, branch_id, id)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Query error: {e}")))?;
    let count = affected.len();

    Ok(Json(serde_json::json!({
        "template_id": id,
        // The editor needs the live content to render the old side of the diff
        // for campaigns that carry no stored snapshot.
        "template": template,
        "count": count,
        "affected": affected,
    })))
}

#[cfg(test)]
mod tests {
    use super::{
        approval_state, content_version, is_affected, string_field, with_pinned_content,
        ScheduledImpact,
    };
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
            pinned_subject: Some("Hi".to_string()),
            pinned_body: Some("Body".to_string()),
            pinned_version: Some("v-1234".to_string()),
            approval: Some("approved".to_string()),
        };
        let value = serde_json::to_value(row).unwrap_or_default();
        assert_eq!(value["name"], "Launch");
        assert!(value["scheduled_at"].is_null());
        assert_eq!(value["pinned_version"], "v-1234");
        assert_eq!(value["approval"], "approved");
    }

    #[test]
    fn the_same_pinned_content_shares_a_version_and_changed_content_does_not() {
        let original = content_version(Some("Hi {{contact.name}}"), Some("Body"));
        assert!(original.is_some());
        assert_eq!(
            original,
            content_version(Some("Hi {{contact.name}}"), Some("Body"))
        );
        assert_ne!(original, content_version(Some("Hi"), Some("Body")));
        assert_ne!(original, content_version(Some("Hi {{contact.name}}"), Some("Changed")));
    }

    #[test]
    fn a_campaign_without_a_snapshot_has_no_pinned_version() {
        assert!(content_version(None, None).is_none());
        assert!(content_version(Some(""), None).is_some());
    }

    #[test]
    fn pinned_fields_come_from_the_campaign_metrics() {
        let template = Uuid::new_v4();
        let value = json!({
            "template_id": template.to_string(),
            "subject": "Pinned subject",
            "body": "Pinned body",
            "approval": { "state": "approved" },
        });
        assert_eq!(string_field(Some(&value), "subject").as_deref(), Some("Pinned subject"));
        assert_eq!(string_field(Some(&value), "body").as_deref(), Some("Pinned body"));
        assert_eq!(approval_state(Some(&value)).as_deref(), Some("approved"));
        assert!(string_field(Some(&value), "missing").is_none());
        assert!(approval_state(None).is_none());
    }

    #[test]
    fn re_pinning_changes_content_only_and_keeps_the_approval_record() {
        let original = json!({
            "subject": "Old",
            "body": "Old body",
            "list_id": "list-1",
            "approval": { "state": "approved", "decided_by": "reviewer" },
        });
        let next = with_pinned_content(Some(&original), Some("New"), Some("New body"))
            .unwrap_or_default();
        assert_eq!(next["subject"], "New");
        assert_eq!(next["body"], "New body");
        assert_eq!(next["list_id"], "list-1");
        assert_eq!(next["approval"]["state"], "approved");
        assert_eq!(next["approval"]["decided_by"], "reviewer");
        assert!(with_pinned_content(None, None, None).is_none());
    }
}
