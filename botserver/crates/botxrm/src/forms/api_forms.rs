//! Form scan/map/handoff/confirm handlers.

use std::collections::HashMap;
use std::sync::Arc;

use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use bigdecimal::ToPrimitive;
use diesel::prelude::*;
use serde::Deserialize;
use serde_json::Value;
use uuid::Uuid;

use crate::schema::xrm_form_fill_runs;
use crate::CrateState;

use super::api::{bad_request, db_err, not_found, scope};
use super::handoff::{self, HandoffInput};
use super::map::{self, TrickHint};
use super::scan::{self, Field};
use super::tasks;
use super::tricks::{self, TrickInput, TrickRow};
use super::{classify, gates};

#[derive(Debug, Deserialize)]
pub struct ScanRequest {
    pub html: Option<String>,
    pub url: Option<String>,
    pub programme_form_id: Option<Uuid>,
    pub browser_session_id: Option<String>,
    pub profile: Option<HashMap<String, Value>>,
}

pub(super) async fn scan_form(
    Json(request): Json<ScanRequest>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let (html, url) = match (request.html, request.url) {
        (Some(html), url) => (html, url.unwrap_or_default()),
        (None, Some(url)) => {
            let html = scan::fetch_html(&url)
                .await
                .map_err(|reason| (StatusCode::BAD_GATEWAY, reason))?;
            (html, url)
        }
        (None, None) => return Err(bad_request("html or url is required")),
    };
    let fields = scan::scan_html(&html);
    let profile = request.profile.unwrap_or_default();
    let missing_facts = gates::missing_facts_for(&fields, &profile);
    Ok(Json(serde_json::json!({
        "fields": fields,
        "vendor": classify::vendor(&html, &url),
        "fingerprint": classify::page_fingerprint(&html),
        "page_kind": classify::page_kind(&html, &url),
        "requires_human": classify::requires_human(&html, &url),
        "missing_facts": missing_facts,
        "submit_selector": scan::submit_selector(&html),
        "programme_form_id": request.programme_form_id,
        "browser_session_id": request.browser_session_id,
    })))
}

#[derive(Debug, Deserialize)]
pub struct MapRequest {
    pub fields: Vec<Field>,
    #[serde(default)]
    pub profile: HashMap<String, Value>,
    pub vendor: Option<String>,
    pub url: Option<String>,
    pub fingerprint: Option<String>,
    pub requires_human: Option<bool>,
    pub llm_response: Option<Value>,
}

pub(super) async fn map_form(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Json(request): Json<MapRequest>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let (org_id, branch_id) = scope(&headers, &mut conn);
    let vendor = request.vendor.unwrap_or_else(|| "native".to_string());
    let url = request.url.unwrap_or_default();
    let fingerprint = request.fingerprint.unwrap_or_default();
    let rows = tricks::lookup(&mut conn, org_id, branch_id, &vendor, &url, &fingerprint)
        .map_err(db_err)?;
    let hints: Vec<TrickHint> = rows.iter().map(hint_from_row).collect();
    let mut field_map = map::build(&request.fields, &request.profile, &hints);
    if map::llm_assist_enabled() {
        if let Some(response) = request.llm_response.as_ref() {
            map::apply_llm_response(&mut field_map, response);
        }
    }
    let unmapped_required = request
        .fields
        .iter()
        .zip(field_map.fields.iter())
        .any(|(field, mapped)| field.required && mapped.canonical_key.is_none());
    let low_confidence = field_map
        .fields
        .iter()
        .any(|field| field.source == "trick" && field.confidence < 0.4);
    let requires_human = request.requires_human.unwrap_or(false)
        || !field_map.missing_facts.is_empty()
        || unmapped_required
        || low_confidence;
    field_map.requires_human = requires_human;
    Ok(Json(serde_json::json!({
        "field_map": field_map,
        "vendor": vendor,
        "fingerprint": fingerprint,
        "trick_matches": hints,
        "requires_human": requires_human,
    })))
}

pub(super) fn hint_from_row(row: &TrickRow) -> TrickHint {
    TrickHint {
        field_selector: row.field_selector.clone(),
        canonical_key: row.canonical_key.clone(),
        action: row.action.clone(),
        confidence: row.confidence.to_f64().unwrap_or(0.5),
        source: row.source.clone(),
    }
}

#[derive(Debug, Deserialize)]
pub struct HandoffRequest {
    pub url: String,
    pub vendor: Option<String>,
    pub fingerprint: Option<String>,
    pub field_map: Option<Value>,
    pub missing_facts: Option<Vec<String>>,
    pub browser_session_id: Option<String>,
    pub programme_form_id: Option<Uuid>,
    pub reason: Option<String>,
    pub requires_human: Option<bool>,
    pub evidence: Option<Value>,
}

pub(super) async fn handoff_form(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Json(request): Json<HandoffRequest>,
) -> Result<Json<Value>, (StatusCode, String)> {
    if request.url.trim().is_empty() {
        return Err(bad_request("url is required"));
    }
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let (org_id, branch_id) = scope(&headers, &mut conn);
    let missing_facts = request.missing_facts.unwrap_or_default();
    let input = HandoffInput {
        programme_form_id: request.programme_form_id,
        browser_session_id: request.browser_session_id,
        url: request.url,
        vendor: request.vendor.unwrap_or_else(|| "native".to_string()),
        fingerprint: request.fingerprint.unwrap_or_default(),
        field_map: request.field_map.unwrap_or_else(|| serde_json::json!({})),
        missing_facts,
        reason: request.reason,
        evidence: request.evidence,
        requires_human: request.requires_human.unwrap_or(false),
    };
    let result = handoff::prepare(&mut conn, org_id, branch_id, input).map_err(db_err)?;
    Ok(Json(serde_json::json!({
        "task_id": result.task_id,
        "run_id": result.run_id,
        "browser_url": result.browser_url,
        "status": result.status,
        "task": result.task,
        "run": result.run,
    })))
}

#[derive(Debug, Deserialize)]
pub struct ConfirmRequest {
    pub submitted: bool,
    pub field_map: Value,
    pub evidence: Option<Value>,
}

fn mapping_seeds(value: &Value) -> Vec<TrickInputSeed> {
    let mut seeds = Vec::new();
    let items = value
        .as_array()
        .or_else(|| value.get("fields").and_then(Value::as_array));
    if let Some(items) = items {
        for item in items {
            let selector = item
                .get("selector")
                .or_else(|| item.get("field_selector"))
                .and_then(Value::as_str)
                .unwrap_or("");
            if selector.trim().is_empty() {
                continue;
            }
            seeds.push(TrickInputSeed {
                selector: selector.to_string(),
                label: item
                    .get("label")
                    .or_else(|| item.get("field_label"))
                    .and_then(Value::as_str)
                    .map(str::to_string),
                canonical_key: item
                    .get("canonical_key")
                    .or_else(|| item.get("key"))
                    .and_then(Value::as_str)
                    .map(str::to_string),
                action: item
                    .get("action")
                    .and_then(Value::as_str)
                    .unwrap_or("fill")
                    .to_string(),
            });
        }
        return seeds;
    }
    if let Value::Object(map) = value {
        for (selector, target) in map {
            let canonical_key = target.as_str().map(str::to_string).or_else(|| {
                target
                    .get("canonical_key")
                    .and_then(Value::as_str)
                    .map(str::to_string)
            });
            seeds.push(TrickInputSeed {
                selector: selector.clone(),
                label: target
                    .get("label")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                canonical_key,
                action: target
                    .get("action")
                    .and_then(Value::as_str)
                    .unwrap_or("fill")
                    .to_string(),
            });
        }
    }
    seeds
}

struct TrickInputSeed {
    selector: String,
    label: Option<String>,
    canonical_key: Option<String>,
    action: String,
}

pub(super) async fn confirm_run(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(request): Json<ConfirmRequest>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let (org_id, branch_id) = scope(&headers, &mut conn);
    let run = xrm_form_fill_runs::table
        .filter(xrm_form_fill_runs::id.eq(id))
        .filter(xrm_form_fill_runs::org_id.eq(org_id))
        .filter(xrm_form_fill_runs::branch_id.eq(branch_id))
        .first::<handoff::XrmFormFillRun>(&mut conn)
        .map_err(|_| not_found("run"))?;

    let mut evidence = match (run.evidence.clone(), request.evidence.clone()) {
        (Value::Object(mut base), Some(Value::Object(extra))) => {
            for (key, value) in extra {
                base.insert(key, value);
            }
            Value::Object(base)
        }
        (_, Some(extra)) => extra,
        (base, None) => base,
    };
    if let Value::Object(map) = &mut evidence {
        map.insert("submitted".to_string(), Value::Bool(request.submitted));
        map.insert(
            "confirmed_at".to_string(),
            Value::String(chrono::Utc::now().to_rfc3339()),
        );
    }
    let status = if request.submitted {
        "submitted"
    } else {
        "failed"
    };
    let screenshot_url = evidence
        .get("screenshot_url")
        .and_then(Value::as_str)
        .map(str::to_string);
    let browser_session_id = evidence
        .get("browser_session_id")
        .and_then(Value::as_str)
        .map(str::to_string)
        .or_else(|| run.browser_session_id.clone());
    diesel::update(xrm_form_fill_runs::table.filter(xrm_form_fill_runs::id.eq(id)))
        .set((
            xrm_form_fill_runs::status.eq(status),
            xrm_form_fill_runs::field_map.eq(request.field_map.clone()),
            xrm_form_fill_runs::evidence.eq(evidence.clone()),
            xrm_form_fill_runs::screenshot_url.eq(screenshot_url),
            xrm_form_fill_runs::browser_session_id.eq(browser_session_id),
        ))
        .execute(&mut conn)
        .map_err(db_err)?;

    let vendor = evidence
        .get("vendor")
        .and_then(Value::as_str)
        .unwrap_or("native");
    let fingerprint = evidence
        .get("fingerprint")
        .and_then(Value::as_str)
        .unwrap_or("");
    for seed in mapping_seeds(&request.field_map) {
        let input = TrickInput {
            vendor,
            url: &run.url,
            page_fingerprint: fingerprint,
            field_selector: &seed.selector,
            field_label: seed.label.as_deref(),
            canonical_key: seed.canonical_key.as_deref(),
            action: &seed.action,
            source: "human",
        };
        let result = if request.submitted {
            tricks::record_success(&mut conn, org_id, branch_id, &input)
        } else {
            tricks::record_failure(&mut conn, org_id, branch_id, &input)
        };
        if let Err(error) = result {
            log::warn!("XRM form trick write failed: {error}");
        }
    }

    if let Some(task_id) = run.task_id {
        let result = if request.submitted {
            tasks::done(
                &mut conn,
                org_id,
                branch_id,
                task_id,
                Some(evidence.clone()),
            )
        } else {
            tasks::block(
                &mut conn,
                org_id,
                branch_id,
                task_id,
                "manual submit reported as failed",
                Some("human handoff failed"),
            )
        };
        if let Err(error) = result {
            log::warn!("XRM form task update failed: {error}");
        }
    }

    Ok(Json(serde_json::json!({
        "run_id": id,
        "status": status,
        "task_id": run.task_id,
        "submitted": request.submitted,
    })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn mapping_seeds_reads_a_field_map_wrapper() {
        let value = json!({
            "fields": [
                {"selector": "#email", "canonical_key": "email", "action": "fill"},
                {"selector": "#country", "canonical_key": "country", "action": "select"}
            ],
            "missing_facts": []
        });
        let seeds = mapping_seeds(&value);
        assert_eq!(seeds.len(), 2);
        assert_eq!(seeds[0].selector, "#email");
        assert_eq!(seeds[1].action, "select");
    }

    #[test]
    fn mapping_seeds_reads_a_plain_selector_map() {
        let seeds = mapping_seeds(&json!({"#email": "email"}));
        assert_eq!(seeds.len(), 1);
        assert_eq!(seeds[0].canonical_key.as_deref(), Some("email"));
    }
}
