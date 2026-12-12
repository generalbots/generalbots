//! Hunt dry-run/apply and active-prompt handlers.

use std::sync::Arc;

use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use diesel::prelude::*;
use serde::Deserialize;
use serde_json::Value;

use crate::CrateState;

use super::api::{bad_request, bot_for_branch, db_err, not_found, scope};
use super::hunt;
use super::prompts;
use super::scan;

#[derive(Debug, Deserialize)]
pub struct HuntRequest {
    pub url: String,
    pub html: Option<String>,
    #[serde(default)]
    pub confirm: bool,
    pub lane: Option<String>,
    pub expected_proposal: Option<Value>,
}

async fn hunt_html(request: &HuntRequest) -> Result<String, (StatusCode, String)> {
    if let Some(html) = request.html.as_ref() {
        return Ok(html.clone());
    }
    scan::fetch_html(&request.url)
        .await
        .map_err(|reason| (StatusCode::BAD_GATEWAY, reason))
}

pub(super) async fn hunt_dry_run(
    Json(request): Json<HuntRequest>,
) -> Result<Json<Value>, (StatusCode, String)> {
    if request.url.trim().is_empty() {
        return Err(bad_request("url is required"));
    }
    let html = hunt_html(&request).await?;
    let proposal = hunt::analyze(&request.url, &html);
    Ok(Json(serde_json::json!({
        "dry_run": true,
        "written": false,
        "proposal": proposal,
    })))
}

// A rotating page nonce changes the raw HTML hash and derived task key,
// even when every reviewed contact, field and routing choice is identical.
fn reviewed_fields(mut proposal: Value) -> Value {
    if let Some(object) = proposal.as_object_mut() {
        object.remove("fingerprint");
        if let Some(task) = object.get_mut("task").and_then(Value::as_object_mut) {
            task.remove("task_key");
        }
    }
    proposal
}

pub(super) async fn hunt_apply(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Json(request): Json<HuntRequest>,
) -> Result<Json<Value>, (StatusCode, String)> {
    if !request.confirm {
        return Err(bad_request(
            "confirm=true is required to write the hunt result",
        ));
    }
    if request.url.trim().is_empty() {
        return Err(bad_request("url is required"));
    }
    let html = hunt_html(&request).await?;
    let mut proposal = hunt::analyze(&request.url, &html);
    if let Some(expected) = request.expected_proposal {
        let fresh = serde_json::to_value(&proposal).map_err(db_err)?;
        if reviewed_fields(expected) != reviewed_fields(fresh) {
            return Err((StatusCode::CONFLICT, "page changed since preview".to_string()));
        }
    }
    if let Some(lane) = request.lane.filter(|value| !value.trim().is_empty()) {
        proposal.lane = lane.clone();
        proposal.programme_form.lane = lane.clone();
        proposal.task.lane = lane;
        proposal.task.priority = hunt::lane_priority(&proposal.task.lane);
    }
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let (org_id, branch_id) = scope(&headers, &mut conn);
    let bot_id = bot_for_branch(&mut conn, branch_id);
    let result = conn
        .transaction(|db| hunt::apply(db, org_id, branch_id, bot_id, &proposal))
        .map_err(db_err)?;
    Ok(Json(serde_json::json!({
        "dry_run": false,
        "written": true,
        "programme_form_id": result.programme_form_id,
        "contact_id": result.contact_id,
        "task_id": result.task_id,
        "evidence": result.evidence,
        "proposal": proposal,
    })))
}

fn check_slug(slug: &str) -> Result<(), (StatusCode, String)> {
    // Never let a caller supply a branch-qualified storage key.
    if matches!(slug, "hunt" | "system" | "form") {
        Ok(())
    } else {
        Err(not_found("prompt"))
    }
}

fn prompt_json(slug: &str, prompt: prompts::XrmPrompt, can_edit: bool) -> Json<Value> {
    Json(serde_json::json!({
        "slug": slug,
        "version": prompt.version,
        "body": prompt.body,
        "metadata": prompt.metadata,
        "can_edit": can_edit,
    }))
}

pub(super) async fn active_prompt(
    State(state): State<Arc<CrateState>>,
    Path(slug): Path<String>,
    headers: HeaderMap,
) -> Result<Json<Value>, (StatusCode, String)> {
    check_slug(&slug)?;
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch = crate::scope::branch_from_jwt(&headers, &mut conn);
    if let Some(id) = branch {
        let key = format!("{id}:{slug}");
        let can_edit = crate::authz::caller_visibility(&mut conn, &headers).is_admin;
        if let Some(prompt) = prompts::load_active(&mut conn, &key).map_err(db_err)? {
            return Ok(prompt_json(&slug, prompt, can_edit));
        }
        let seed = prompts::load_active(&mut conn, &slug).map_err(db_err)?;
        return seed
            .map(|p| prompt_json(&slug, p, can_edit))
            .ok_or_else(|| not_found("prompt"));
    }
    prompts::load_active(&mut conn, &slug)
        .map_err(db_err)?
        .map(|p| prompt_json(&slug, p, false))
        .ok_or_else(|| not_found("prompt"))
}

#[derive(Deserialize)]
pub(super) struct PromptEdit {
    version: i32,
    body: String,
}

pub(super) async fn save_prompt(
    State(state): State<Arc<CrateState>>,
    Path(slug): Path<String>,
    headers: HeaderMap,
    Json(edit): Json<PromptEdit>,
) -> Result<Json<Value>, (StatusCode, String)> {
    use crate::schema::xrm_prompts as p;
    check_slug(&slug)?;
    if edit.body.trim().is_empty() || edit.body.chars().count() > 16000 {
        return Err(bad_request("expected 1 to 16000 characters"));
    }
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let forbidden = || (StatusCode::FORBIDDEN, "branch admin required".to_string());
    let branch = crate::scope::branch_from_jwt(&headers, &mut conn).ok_or_else(forbidden)?;
    let viewer = crate::authz::caller_visibility(&mut conn, &headers);
    if !viewer.is_admin {
        return Err(forbidden());
    }
    let key = format!("{branch}:{slug}");
    let result = conn.transaction::<_, diesel::result::Error, _>(|db| {
        // The seed exists even for the first edit. Lock it before reading
        // the current branch version so two simultaneous editors cannot win.
        let seed = p::table
            .filter(p::slug.eq(&slug))
            .filter(p::is_active.eq(true))
            .for_update()
            .first::<prompts::XrmPrompt>(db)?;
        let current = prompts::load_active(db, &key)?.unwrap_or(seed);
        if current.version != edit.version {
            return Ok(None);
        }
        diesel::update(p::table.filter(p::slug.eq(&key)).filter(p::is_active.eq(true)))
            .set(p::is_active.eq(false))
            .execute(db)?;
        let saved = diesel::insert_into(p::table)
            .values((
                p::slug.eq(&key),
                p::version.eq(current.version + 1),
                p::body.eq(&edit.body),
                p::is_active.eq(true),
                p::metadata.eq(serde_json::json!({"edited_by": viewer.user_id})),
            ))
            .get_result::<prompts::XrmPrompt>(db)?;
        Ok(Some(saved))
    });
    result
        .map_err(db_err)?
        .map(|p| prompt_json(&slug, p, true))
        .ok_or_else(|| (StatusCode::CONFLICT, "prompt version changed".to_string()))
}

#[cfg(test)]
mod tests {
    #[test]
    fn review_rejects_changed_contacts_but_ignores_raw_page_hash() {
        let original = serde_json::json!({"emails": ["one"], "fingerprint": "v1", "task": {"task_key": "a"}});
        let refreshed = serde_json::json!({"emails": ["one"], "fingerprint": "v2", "task": {"task_key": "b"}});
        let changed = serde_json::json!({"emails": ["two"], "fingerprint": "v1", "task": {"task_key": "a"}});
        let reviewed = super::reviewed_fields(original);
        assert_eq!(reviewed, super::reviewed_fields(refreshed));
        assert_ne!(reviewed, super::reviewed_fields(changed));
    }

    #[test]
    fn only_public_prompt_names_are_addressable() {
        assert!(super::check_slug("hunt").is_ok());
        assert!(super::check_slug("other-branch:hunt").is_err());
        assert!(super::check_slug("").is_err());
    }
}
