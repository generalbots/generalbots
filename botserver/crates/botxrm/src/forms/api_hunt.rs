//! Hunt dry-run/apply and active-prompt handlers.

use std::sync::Arc;

use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use diesel::prelude::*;
use serde::Deserialize;
use serde_json::Value;
use uuid::Uuid;

use crate::CrateState;

use super::api::{bad_request, bot_for_branch, db_err, not_found, org_for_branch, scope};
use super::harvest_runs;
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

// A rotating page nonce changes the raw HTML fingerprint even when every
// reviewed contact, field and routing choice is identical. The reviewed fields
// exclude the fingerprint; the task key is derived from the URL, not the HTML.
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
    let expected = request.expected_proposal.clone().ok_or_else(|| {
        bad_request("preview the page first; expected_proposal is required to apply")
    })?;
    let html = hunt_html(&request).await?;
    let mut proposal = hunt::analyze(&request.url, &html);
    let fresh = serde_json::to_value(&proposal).map_err(db_err)?;
    if reviewed_fields(expected) != reviewed_fields(fresh) {
        return Err((StatusCode::CONFLICT, "page changed since preview".to_string()));
    }
    if let Some(raw) = request.lane.filter(|value| !value.trim().is_empty()) {
        let lane = hunt::normalize_lane(&raw)
            .ok_or_else(|| bad_request("unknown lane"))?
            .to_string();
        proposal.lane = lane.clone();
        proposal.programme_form.lane = lane.clone();
        proposal.task.lane = lane;
        proposal.task.priority = hunt::lane_priority(&proposal.task.lane);
    }
    let actor = crate::scope::email_from_jwt(&headers)
        .or_else(|| crate::scope::email_from_session(&headers));
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let (org_id, branch_id) = scope(&headers, &mut conn);
    let bot_id = bot_for_branch(&mut conn, branch_id);
    let result = conn
        .transaction(|db| hunt::apply(db, org_id, branch_id, bot_id, &proposal, actor.as_deref()))
        .map_err(db_err)?;
    Ok(Json(serde_json::json!({
        "dry_run": false,
        "written": true,
        "run_id": result.run_id,
        "status": super::harvest_runs::RUN_APPLIED,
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

fn prompt_json(
    slug: &str,
    prompt: prompts::XrmPrompt,
    can_edit: bool,
    source: &str,
) -> Json<Value> {
    Json(serde_json::json!({
        "id": prompt.id,
        "slug": slug,
        "version": prompt.version,
        "body": prompt.body,
        "is_active": prompt.is_active,
        "metadata": prompt.metadata,
        "source": source,
        "published_at": prompt.created_at,
        "can_edit": can_edit,
    }))
}

fn authenticated_branch(
    headers: &HeaderMap,
    conn: &mut PgConnection,
) -> Result<Uuid, (StatusCode, String)> {
    crate::scope::branch_from_jwt(headers, conn)
        .ok_or((StatusCode::UNAUTHORIZED, "authentication required".to_string()))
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
            return Ok(prompt_json(&slug, prompt, can_edit, "branch"));
        }
        let seed = prompts::load_active(&mut conn, &slug).map_err(db_err)?;
        return seed
            .map(|p| prompt_json(&slug, p, can_edit, "seed"))
            .ok_or_else(|| not_found("prompt"));
    }
    prompts::load_active(&mut conn, &slug)
        .map_err(db_err)?
        .map(|p| prompt_json(&slug, p, false, "seed"))
        .ok_or_else(|| not_found("prompt"))
}

/// `GET /api/xrm/prompts/:slug/versions` — the immutable version history an
/// administrator can use to verify what was published and when.
pub(super) async fn prompt_versions(
    State(state): State<Arc<CrateState>>,
    Path(slug): Path<String>,
    headers: HeaderMap,
) -> Result<Json<Value>, (StatusCode, String)> {
    check_slug(&slug)?;
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch = authenticated_branch(&headers, &mut conn)?;
    let viewer = crate::authz::caller_visibility(&mut conn, &headers);
    if !viewer.is_admin {
        return Err((StatusCode::FORBIDDEN, "branch admin required".to_string()));
    }
    let key = format!("{branch}:{slug}");
    let mut versions = prompts::list_versions(&mut conn, &key).map_err(db_err)?;
    let mut source = "branch";
    if versions.is_empty() {
        versions = prompts::list_versions(&mut conn, &slug).map_err(db_err)?;
        source = "seed";
    }
    let items: Vec<Value> = versions
        .into_iter()
        .map(|prompt| {
            serde_json::json!({
                "id": prompt.id,
                "version": prompt.version,
                "body": prompt.body,
                "is_active": prompt.is_active,
                "metadata": prompt.metadata,
                "published_at": prompt.created_at,
            })
        })
        .collect();
    Ok(Json(serde_json::json!({
        "slug": slug,
        "source": source,
        "can_edit": true,
        "versions": items,
    })))
}

#[derive(Debug, Deserialize)]
pub(super) struct RunQuery {
    #[serde(default)]
    pub limit: Option<i64>,
}

/// `GET /api/xrm/harvest/runs` — newest first, authenticated branch only.
pub(super) async fn list_harvest_runs(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Query(query): Query<RunQuery>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = authenticated_branch(&headers, &mut conn)?;
    let org_id = org_for_branch(&mut conn, branch_id);
    let runs = harvest_runs::list(
        &mut conn,
        org_id,
        branch_id,
        query.limit.unwrap_or(harvest_runs::DEFAULT_LIST_LIMIT),
    )
    .map_err(db_err)?;
    Ok(Json(serde_json::json!({
        "branch_id": branch_id,
        "runs": runs,
    })))
}

/// `GET /api/xrm/harvest/runs/:id` — verify one applied harvest.
pub(super) async fn get_harvest_run(
    State(state): State<Arc<CrateState>>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<Value>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = authenticated_branch(&headers, &mut conn)?;
    let org_id = org_for_branch(&mut conn, branch_id);
    harvest_runs::get(&mut conn, org_id, branch_id, id)
        .map_err(db_err)?
        .map(|run| Json(serde_json::json!({ "run": run })))
        .ok_or_else(|| not_found("harvest run"))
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
        // The seed exists even for the first edit. Lock the newest active seed
        // before reading the current branch version so two simultaneous
        // editors cannot win, and so a branch override always advances past
        // the newest global seed version instead of silently rolling back.
        let seed = p::table
            .filter(p::slug.eq(&slug))
            .filter(p::is_active.eq(true))
            .order(p::version.desc())
            .for_update()
            .first::<prompts::XrmPrompt>(db)
            .optional()?;
        let Some(seed) = seed else {
            return Ok(None);
        };
        let current = prompts::load_active(db, &key)?.unwrap_or_else(|| seed.clone());
        if current.version != edit.version {
            return Ok(None);
        }
        // Advance past both the reviewed branch version and the newest global
        // seed, so publishing never reuses an existing (slug, version) pair.
        let next = current
            .version
            .max(seed.version)
            .checked_add(1)
            .ok_or(diesel::result::Error::RollbackTransaction)?;
        diesel::update(p::table.filter(p::slug.eq(&key)).filter(p::is_active.eq(true)))
            .set(p::is_active.eq(false))
            .execute(db)?;
        let saved = diesel::insert_into(p::table)
            .values((
                p::slug.eq(&key),
                p::version.eq(next),
                p::body.eq(&edit.body),
                p::is_active.eq(true),
                p::metadata.eq(serde_json::json!({
                    "edited_by": viewer.user_id,
                    "previous_version": current.version
                })),
            ))
            .get_result::<prompts::XrmPrompt>(db)?;
        Ok(Some(saved))
    });
    result
        .map_err(db_err)?
        .map(|p| prompt_json(&slug, p, true, "branch"))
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
