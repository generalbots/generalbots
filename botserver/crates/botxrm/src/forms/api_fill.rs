//! Build a concrete fill plan for a form run.
//!
//! The plan contains selector/value pairs for fields the canonical profile can
//! answer. Checkboxes are never auto-checked (consent stays human). The Browser
//! app applies the plan; submission remains an explicit human action.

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
use super::profile;

pub(super) async fn fill_plan(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let (org_id, branch_id) = scope(&headers, &mut conn);
    let run: XrmFormFillRun = xrm_form_fill_runs::table
        .filter(xrm_form_fill_runs::id.eq(id))
        .filter(xrm_form_fill_runs::org_id.eq(org_id))
        .filter(xrm_form_fill_runs::branch_id.eq(branch_id))
        .first(&mut conn)
        .map_err(|_| not_found("run"))?;
    let facts = profile::load(&mut conn, org_id, branch_id).map_err(db_err)?;
    Ok(Json(serde_json::json!({
        "run_id": run.id,
        "url": run.url,
        "fields": build_plan(&run.field_map, &facts),
    })))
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
}
