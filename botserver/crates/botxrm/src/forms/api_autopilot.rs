//! One-step autopilot runner plus the bounded autopilot loop.
//!
//! The runner is deterministic and generic: it scans any task URL, maps the
//! fields with the canonical profile plus learned tricks, and records a form
//! fill run. It never submits a form; a missing fact or CAPTCHA becomes a
//! human task. This is the loop the legacy Python crawler used, without a
//! Python sidecar and without a hidden browser.
//!
//! `POST /api/xrm/autopilot/loop` runs the claim→advance cycle a bounded number
//! of times. Every claimed task ends `done` or `blocked`; the loop stops when
//! the queue is empty or the cap is reached, so a failing page can never spin.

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

pub const DEFAULT_LOOP_STEPS: u32 = 5;
pub const MAX_LOOP_STEPS: u32 = 25;

#[derive(Debug, Deserialize)]
pub struct StepRequest {
    pub task_id: Uuid,
    pub url: Option<String>,
    pub profile: Option<HashMap<String, Value>>,
    pub requires_human: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct LoopRequest {
    pub max_steps: Option<u32>,
    pub requires_human: Option<bool>,
}

/// Clamp a caller-supplied loop length. Zero/absent means the small default;
/// an oversized request is capped instead of being rejected, so the caller
/// still gets progress without an unbounded run.
pub fn loop_steps(requested: Option<u32>) -> u32 {
    match requested {
        Some(value) if value > 0 => value.min(MAX_LOOP_STEPS),
        _ => DEFAULT_LOOP_STEPS,
    }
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

/// Advance one already-claimed task with HTML already in hand. Shared by the
/// single-step route and the bounded loop so both record identical evidence.
fn advance_task(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    task: tasks::XrmTask,
    url: String,
    html: &str,
    profile_overrides: Option<HashMap<String, Value>>,
    requires_human: bool,
) -> Result<Value, (StatusCode, String)> {
    let payload = task.payload.as_object();
    let vendor = payload_str(payload, "vendor")
        .unwrap_or("native")
        .to_string();
    let fingerprint = payload_str(payload, "fingerprint")
        .unwrap_or("")
        .to_string();
    let programme_form_id = payload_uuid(payload, "programme_form_id").or(task.form_id);
    let browser_session_id = task.browser_session_id.clone();

    if already_submitted(conn, org_id, branch_id, &url, programme_form_id).map_err(db_err)? {
        let evidence = serde_json::json!({
            "skipped": "already_submitted",
            "url": url,
            "programme_form_id": programme_form_id,
        });
        let task = tasks::done(conn, org_id, branch_id, task.id, Some(evidence)).map_err(db_err)?;
        return Ok(serde_json::json!({
            "task": task,
            "skipped": "already_submitted",
            "url": url,
        }));
    }

    let fields = scan::scan_html(html);
    let rows =
        tricks::lookup(conn, org_id, branch_id, &vendor, &url, &fingerprint).map_err(db_err)?;
    let hints: Vec<map::TrickHint> = rows.iter().map(hint_from_row).collect();
    let mut facts = profile::load(conn, org_id, branch_id).map_err(db_err)?;
    if let Some(overrides) = profile_overrides {
        for (key, value) in overrides {
            facts.insert(key, value);
        }
    }
    let mut field_map = map::build(&fields, &facts, &hints);
    field_map.submit_selector = scan::submit_selector(html);
    let low_confidence = field_map
        .fields
        .iter()
        .any(|field| field.source == "trick" && field.confidence < 0.4);
    field_map.requires_human = requires_human || field_map.requires_human || low_confidence;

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
    let result = handoff::prepare(conn, org_id, branch_id, input).map_err(db_err)?;
    let evidence = serde_json::json!({
        "autopilot_step": true,
        "run_id": result.run_id,
        "review_task_id": result.task_id,
        "url": url,
        "missing_facts": field_map.missing_facts,
    });
    let original = tasks::done(conn, org_id, branch_id, task.id, Some(evidence)).map_err(db_err)?;

    Ok(serde_json::json!({
        "task": original,
        "run": result.run,
        "review_task": result.task,
        "browser_url": result.browser_url,
        "field_map": field_map,
    }))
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
    let url = match request.url.filter(|value| !value.trim().is_empty()) {
        Some(url) => url,
        None => match payload_str(task.payload.as_object(), "url") {
            Some(url) => url.to_string(),
            None => return Err(bad_request("task payload has no url")),
        },
    };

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
    let value = advance_task(
        &mut conn,
        org_id,
        branch_id,
        task,
        url,
        &html,
        request.profile,
        request.requires_human.unwrap_or(false),
    )?;
    Ok(Json(value))
}

/// Run the claim→advance cycle a bounded number of times. A missing URL or a
/// failed fetch blocks that task and continues; the loop never retries it in
/// the same run and never exceeds `loop_steps(max_steps)` iterations.
pub(super) async fn loop_tasks(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Json(request): Json<LoopRequest>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let limit = loop_steps(request.max_steps);
    let requires_human = request.requires_human.unwrap_or(false);
    let mut entries: Vec<Value> = Vec::new();
    let mut steps = 0u32;
    let mut advanced = 0u32;
    let mut blocked = 0u32;
    let mut stopped = "max_steps";

    for _ in 0..limit {
        let mut conn = state.db_pool.get().map_err(db_err)?;
        let (org_id, branch_id) = scope(&headers, &mut conn);
        let Some(task) = tasks::xrm_tick(&mut conn, org_id, branch_id).map_err(db_err)? else {
            stopped = "queue_empty";
            break;
        };
        steps += 1;
        let task_id = task.id;
        let url = payload_str(task.payload.as_object(), "url").map(str::to_string);
        let Some(url) = url else {
            let _ = tasks::block(
                &mut conn,
                org_id,
                branch_id,
                task_id,
                "task payload has no url",
                Some("autopilot loop"),
            );
            blocked += 1;
            entries.push(serde_json::json!({
                "task_id": task_id,
                "outcome": "blocked",
                "reason": "missing_url",
            }));
            continue;
        };

        drop(conn);
        match scan::fetch_html(&url).await {
            Ok(html) => {
                let mut conn = state.db_pool.get().map_err(db_err)?;
                match advance_task(
                    &mut conn,
                    org_id,
                    branch_id,
                    task,
                    url,
                    &html,
                    None,
                    requires_human,
                ) {
                    Ok(value) => {
                        advanced += 1;
                        entries.push(serde_json::json!({
                            "task_id": task_id,
                            "outcome": "advanced",
                            "result": value,
                        }));
                    }
                    Err((_, reason)) => {
                        let _ = tasks::block(
                            &mut conn,
                            org_id,
                            branch_id,
                            task_id,
                            &reason,
                            Some("autopilot loop advance failed"),
                        );
                        blocked += 1;
                        entries.push(serde_json::json!({
                            "task_id": task_id,
                            "outcome": "blocked",
                            "reason": reason,
                        }));
                    }
                }
            }
            Err(reason) => {
                let mut conn = state.db_pool.get().map_err(db_err)?;
                let _ = tasks::block(
                    &mut conn,
                    org_id,
                    branch_id,
                    task_id,
                    &reason,
                    Some("autopilot loop scan failed"),
                );
                blocked += 1;
                entries.push(serde_json::json!({
                    "task_id": task_id,
                    "outcome": "blocked",
                    "reason": reason,
                }));
            }
        }
    }

    Ok(Json(serde_json::json!({
        "steps": steps,
        "advanced": advanced,
        "blocked": blocked,
        "stopped": stopped,
        "entries": entries,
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

    #[test]
    fn loop_length_is_bounded() {
        assert_eq!(loop_steps(None), DEFAULT_LOOP_STEPS);
        assert_eq!(loop_steps(Some(0)), DEFAULT_LOOP_STEPS);
        assert_eq!(loop_steps(Some(3)), 3);
        assert_eq!(loop_steps(Some(MAX_LOOP_STEPS)), MAX_LOOP_STEPS);
        assert_eq!(loop_steps(Some(u32::MAX)), MAX_LOOP_STEPS);
    }
}
