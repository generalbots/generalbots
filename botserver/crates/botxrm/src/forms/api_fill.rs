//! Build a concrete fill plan and the human-confirmed submit contract for a run.
//!
//! The plan contains selector/value pairs for fields the canonical profile can
//! answer. Checkboxes are never auto-checked (consent stays human). The Browser
//! app applies the plan; submission is an explicit human action, gated by
//! [`super::policy::submit_decision`] and never performed by the autopilot.

use std::sync::Arc;

use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use diesel::prelude::*;
use serde_json::Value;
use uuid::Uuid;

use crate::schema::xrm_form_fill_runs;
use crate::CrateState;

use super::api::{db_err, not_found, scope};
use super::handoff::XrmFormFillRun;
use super::{policy, profile};

fn load_run(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    id: Uuid,
) -> Result<XrmFormFillRun, (StatusCode, String)> {
    xrm_form_fill_runs::table
        .filter(xrm_form_fill_runs::id.eq(id))
        .filter(xrm_form_fill_runs::org_id.eq(org_id))
        .filter(xrm_form_fill_runs::branch_id.eq(branch_id))
        .first::<XrmFormFillRun>(conn)
        .map_err(|_| not_found("run"))
}

fn missing_facts(run: &XrmFormFillRun) -> Vec<String> {
    run.missing_facts
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn requires_human(run: &XrmFormFillRun) -> bool {
    run.field_map
        .get("requires_human")
        .and_then(Value::as_bool)
        .unwrap_or(false)
        || run.status == "blocked"
}

fn submit_selector(run: &XrmFormFillRun) -> Option<String> {
    run.field_map
        .get("submit_selector")
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .map(str::to_string)
}

fn plan_json(run: &XrmFormFillRun, fields: Vec<Value>) -> Value {
    let decision = policy::submit_decision(&run.status, &missing_facts(run), requires_human(run));
    let requires_confirmation = decision.requires_confirmation;
    let steps: Vec<Value> = fields
        .iter()
        .map(|field| {
            serde_json::json!({
                "op": "fill",
                "selector": field.get("selector").cloned().unwrap_or(Value::Null),
                "text": field.get("text").cloned().unwrap_or(Value::Null),
            })
        })
        .collect();
    serde_json::json!({
        "run_id": run.id,
        "url": run.url,
        "status": run.status,
        "fields": fields,
        "steps": steps,
        "auto_submit": policy::auto_submit_enabled(),
        "requires_confirmation": requires_confirmation,
        "submit": decision,
        "submit_selector": submit_selector(run),
    })
}

pub(super) async fn fill_plan(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let (org_id, branch_id) = scope(&headers, &mut conn);
    let run = load_run(&mut conn, org_id, branch_id, id)?;
    let facts = profile::load(&mut conn, org_id, branch_id).map_err(db_err)?;
    Ok(Json(plan_json(&run, build_plan(&run.field_map, &facts))))
}

/// Return the full execution contract for the visible Browser tab. The client
/// fills `steps`, then — only after an explicit confirmation — clicks
/// `submit_selector` when `submit.allowed` is true. The server never submits.
pub(super) async fn execute_run(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let (org_id, branch_id) = scope(&headers, &mut conn);
    let run = load_run(&mut conn, org_id, branch_id, id)?;
    let facts = profile::load(&mut conn, org_id, branch_id).map_err(db_err)?;
    Ok(Json(plan_json(&run, build_plan(&run.field_map, &facts))))
}

fn build_plan(field_map: &Value, facts: &std::collections::HashMap<String, Value>) -> Vec<Value> {
    let mut fields = Vec::new();
    let Some(items) = field_map.get("fields").and_then(Value::as_array) else {
        return fields;
    };
    for item in items {
        let action = item.get("action").and_then(Value::as_str).unwrap_or("fill");
        if action == "check" || action == "click" {
            continue;
        }
        let Some(key) = item.get("canonical_key").and_then(Value::as_str) else {
            continue;
        };
        let Some(selector) = item.get("selector").and_then(Value::as_str) else {
            continue;
        };
        let Some(text) = facts.get(key).and_then(profile::value_text) else {
            continue;
        };
        fields.push(serde_json::json!({
            "selector": selector,
            "text": text,
            "action": action,
        }));
    }
    fields
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn run_with(field_map: Value, missing: Value, status: &str) -> XrmFormFillRun {
        XrmFormFillRun {
            id: Uuid::nil(),
            org_id: Uuid::nil(),
            branch_id: Uuid::nil(),
            task_id: None,
            programme_form_id: None,
            browser_session_id: Some("session-1".to_string()),
            url: "https://example.org/apply".to_string(),
            status: status.to_string(),
            handoff_reason: None,
            field_map,
            missing_facts: missing,
            evidence: json!({}),
            screenshot: None,
            screenshot_url: None,
            created_at: chrono::Utc::now(),
        }
    }

    #[test]
    fn plan_fills_known_facts_and_never_checks_consent() {
        let field_map = json!({"fields": [
            {"selector": "#email", "canonical_key": "email", "action": "fill"},
            {"selector": "#privacy", "canonical_key": "consent", "action": "check"},
            {"selector": "#unknown", "canonical_key": "not_in_profile", "action": "fill"}
        ]});
        let mut facts = std::collections::HashMap::new();
        facts.insert("email".to_string(), json!("user@example.com"));
        let plan = build_plan(&field_map, &facts);
        assert_eq!(plan.len(), 1);
        assert_eq!(plan[0]["selector"], "#email");
        assert_eq!(plan[0]["text"], "user@example.com");
    }

    #[test]
    fn executor_is_never_automatic_and_forwards_the_submit_selector() {
        let run = run_with(
            json!({
                "fields": [{"selector": "#email", "canonical_key": "email", "action": "fill"}],
                "requires_human": false,
                "submit_selector": "#send"
            }),
            json!([]),
            "handoff",
        );
        let mut facts = std::collections::HashMap::new();
        facts.insert("email".to_string(), json!("user@example.com"));
        let plan = plan_json(&run, build_plan(&run.field_map, &facts));
        assert_eq!(plan["auto_submit"], json!(false));
        assert_eq!(plan["submit"]["allowed"], json!(true));
        assert_eq!(plan["submit"]["requires_confirmation"], json!(true));
        assert_eq!(plan["submit_selector"], json!("#send"));
        assert_eq!(plan["steps"].as_array().map(|steps| steps.len()), Some(1));
    }

    #[test]
    fn blocked_run_refuses_submission() {
        let run = run_with(
            json!({"fields": [], "requires_human": true}),
            json!(["missing required fact: tax_id"]),
            "blocked",
        );
        let plan = plan_json(&run, Vec::new());
        assert_eq!(plan["submit"]["allowed"], json!(false));
        let reasons = plan["submit"]["reasons"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        assert!(reasons
            .iter()
            .any(|reason| reason.as_str().unwrap_or("").contains("tax_id")));
    }
}
