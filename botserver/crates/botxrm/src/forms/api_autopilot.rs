//! One-step autopilot runner: claim the next task or advance one task.
//!
//! The runner is deterministic and generic: it scans any task URL, maps the
//! fields with the canonical profile plus learned tricks, and records a form
//! fill run. It never submits a form; a missing fact or CAPTCHA becomes a
//! human task. This is the loop the legacy Python crawler used, without a
//! Python sidecar and without a hidden browser.

use std::collections::HashMap;
use std::sync::Arc;

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    Json,
};
use diesel::prelude::*;
use serde::Deserialize;
use serde_json::Value;
use uuid::Uuid;

use crate::schema::xrm_form_fill_runs;
use crate::CrateState;

use super::api::{bad_request, db_err, not_found, scope};
use super::api_forms::hint_from_row;
use super::handoff::{self, HandoffInput};
use super::map;
use super::profile;
use super::scan;
use super::tasks;
use super::tricks;

#[derive(Debug, Deserialize)]
pub struct StepRequest {
    pub task_id: Uuid,
    pub url: Option<String>,
    pub profile: Option<HashMap<String, Value>>,
    pub requires_human: Option<bool>,
}

fn payload_str<'a>(
    payload: Option<&'a serde_json::Map<String, Value>>,
    key: &str,
) -> Option<&'a str> {
    payload
        .and_then(|payload| payload.get(key))
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
}

fn payload_uuid(payload: Option<&serde_json::Map<String, Value>>, key: &str) -> Option<Uuid> {
    payload_str(payload, key).and_then(|value| Uuid::parse_str(value).ok())
}

fn already_submitted(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    url: &str,
    form_id: Option<Uuid>,
) -> QueryResult<bool> {
    let by_url = xrm_form_fill_runs::table
        .filter(xrm_form_fill_runs::org_id.eq(org_id))
        .filter(xrm_form_fill_runs::branch_id.eq(branch_id))
        .filter(xrm_form_fill_runs::url.eq(url))
        .filter(xrm_form_fill_runs::status.eq("submitted"))
        .select(xrm_form_fill_runs::id)
        .first::<Uuid>(conn)
        .optional()?;
    if by_url.is_some() {
        return Ok(true);
    }
    if let Some(form_id) = form_id {
        let by_form = xrm_form_fill_runs::table
            .filter(xrm_form_fill_runs::org_id.eq(org_id))
            .filter(xrm_form_fill_runs::branch_id.eq(branch_id))
            .filter(xrm_form_fill_runs::programme_form_id.eq(form_id))
            .filter(xrm_form_fill_runs::status.eq("submitted"))
            .select(xrm_form_fill_runs::id)
            .first::<Uuid>(conn)
            .optional()?;
        return Ok(by_form.is_some());
    }
    Ok(false)
}

/// Claim exactly one open task for this branch.
pub(super) async fn tick_task(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
) -> Result<Json<Value>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let (org_id, branch_id) = scope(&headers, &mut conn);
    let task = tasks::xrm_tick(&mut conn, org_id, branch_id).map_err(db_err)?;
    Ok(Json(serde_json::json!({
        "claimed": task.is_some(),
        "task": task,
    })))
}

/// Advance one task: scan its URL, map fields and record a fill run.
pub(super) async fn step_task(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Json(request): Json<StepRequest>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let (org_id, branch_id) = scope(&headers, &mut conn);
    let task =
        tasks::get(&mut conn, org_id, branch_id, request.task_id).map_err(|_| not_found("task"))?;
    let payload = task.payload.as_object();

    let url = request
        .url
        .filter(|value| !value.trim().is_empty())
        .or_else(|| payload_str(payload, "url").map(str::to_string))
        .ok_or_else(|| bad_request("task payload has no url"))?;
    let vendor = payload_str(payload, "vendor")
        .unwrap_or("native")
        .to_string();
    let fingerprint = payload_str(payload, "fingerprint")
        .unwrap_or("")
        .to_string();
    let programme_form_id = payload_uuid(payload, "programme_form_id").or(task.form_id);
    let browser_session_id = task.browser_session_id.clone();

    if already_submitted(&mut conn, org_id, branch_id, &url, programme_form_id).map_err(db_err)? {
        let evidence = serde_json::json!({
            "skipped": "already_submitted",
            "url": url,
            "programme_form_id": programme_form_id,
        });
        let task =
            tasks::done(&mut conn, org_id, branch_id, task.id, Some(evidence)).map_err(db_err)?;
        return Ok(Json(serde_json::json!({
            "task": task,
            "skipped": "already_submitted",
            "url": url,
        })));
    }

    let html = match scan::fetch_html(&url).await {
        Ok(html) => html,
        Err(reason) => {
            let _ = tasks::block(
                &mut conn,
                org_id,
                branch_id,
                task.id,
                &reason,
                Some("autopilot step scan failed"),
            );
            return Err((StatusCode::BAD_GATEWAY, reason));
        }
    };
    let fields = scan::scan_html(&html);
    let rows = tricks::lookup(&mut conn, org_id, branch_id, &vendor, &url, &fingerprint)
        .map_err(db_err)?;
    let hints: Vec<map::TrickHint> = rows.iter().map(hint_from_row).collect();
    let mut facts = profile::load(&mut conn, org_id, branch_id).map_err(db_err)?;
    if let Some(overrides) = request.profile {
        for (key, value) in overrides {
            facts.insert(key, value);
        }
    }
    let mut field_map = map::build(&fields, &facts, &hints);
    let low_confidence = field_map
        .fields
        .iter()
        .any(|field| field.source == "trick" && field.confidence < 0.4);
    field_map.requires_human =
        request.requires_human.unwrap_or(false) || field_map.requires_human || low_confidence;

    let field_map_value = serde_json::to_value(&field_map)
        .map_err(|_| bad_request("could not serialize the field map"))?;
    let input = HandoffInput {
        programme_form_id,
        browser_session_id,
        url: url.clone(),
        vendor: vendor.clone(),
        fingerprint: fingerprint.clone(),
        field_map: field_map_value,
        missing_facts: field_map.missing_facts.clone(),
        reason: Some("autopilot step".to_string()),
        evidence: Some(serde_json::json!({
            "source": "autopilot_step",
            "task_id": task.id,
            "url": url,
        })),
        requires_human: field_map.requires_human,
    };
    let result = handoff::prepare(&mut conn, org_id, branch_id, input).map_err(db_err)?;
    let evidence = serde_json::json!({
        "autopilot_step": true,
        "run_id": result.run_id,
        "review_task_id": result.task_id,
        "url": url,
        "missing_facts": field_map.missing_facts,
    });
    let original =
        tasks::done(&mut conn, org_id, branch_id, task.id, Some(evidence)).map_err(db_err)?;

    Ok(Json(serde_json::json!({
        "task": original,
        "run": result.run,
        "review_task": result.task,
        "browser_url": result.browser_url,
        "field_map": field_map,
    })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_task_payload_targets() {
        let value = json!({
            "url": "https://apply.example.com/form",
            "vendor": "typeform",
            "programme_form_id": "6f1b6f0e-6f1b-4f0e-9f0e-6f1b6f0e6f1b"
        });
        let payload = value.as_object();
        assert_eq!(
            payload_str(payload, "url"),
            Some("https://apply.example.com/form")
        );
        assert_eq!(payload_str(payload, "vendor"), Some("typeform"));
        assert!(payload_uuid(payload, "programme_form_id").is_some());
    }

    #[test]
    fn ignores_empty_payload_values() {
        let value = json!({"url": " ", "programme_form_id": "not-a-uuid"});
        let payload = value.as_object();
        assert_eq!(payload_str(payload, "url"), None);
        assert_eq!(payload_uuid(payload, "programme_form_id"), None);
    }
}
