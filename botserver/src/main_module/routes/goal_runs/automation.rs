//! #3228 — conversational AutoTask authoring over HTTP: draft, then approve.
//!
//! Two doors (chat and the Goals › Runs wizard) share one pipeline. `POST
//! /api/goals/automation/draft` renders the BASIC program the conversation
//! described and returns the exact code plus its hash — **nothing is written**.
//! `POST /api/goals/automation/approve` re-derives the draft from the code the
//! consent card showed, refuses any revision the card did not show, commits it
//! through the bot's git-owned `.gbdialog` (#3224) and binds a run to the key
//! result.
//!
//! The client never sends names, paths or hashes it could forge: the tool name
//! comes from the key result, the header from the objective titles, and the
//! hash is recomputed server-side. `approved_hash` is only the evidence that
//! the user saw this revision (the card's own fingerprint).
//!
//! Refusals are typed (`draft_not_approved`, `program_repo_required`,
//! `program_write_failed`, `kr_not_found`) and the message is localized; the
//! machine code is what the UI and the run ledger read.

use std::sync::Arc;

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use botautotask::program::authoring::{
    self, approve as approve_draft, bind, AuthoringError, AuthoringRequest, KeyResultLookup,
    ProgramDraft, REASON_DRAFT_NOT_APPROVED, REASON_KR_LOOKUP_FAILED, REASON_KR_NOT_FOUND,
};
use botautotask::program::write::SourceOpsWriter;
use botautotask::program::{REASON_PROGRAM_REPO_REQUIRED, REASON_PROGRAM_WRITE_FAILED};
use botcore::i18n::Locale;
use botcore::shared::state::AppState;
use diesel::prelude::*;
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use super::create_rules::ensure_no_active_run;
use super::types::{api_error, api_error_db, user_from_headers, ApiError};

/// First checkpoint of an automation whose conversation named no cadence. The
/// same default the Runs API uses; #3225 refines it with cron.
const DEFAULT_INTERVAL_SECS: u64 = 60;

/// The bot + titles a draft is authored against, read from the goals rows.
struct DraftScope {
    bot_id: Uuid,
    objective_title: String,
    key_result_id: Option<Uuid>,
    key_result_title: Option<String>,
    owner_id: Uuid,
}

#[derive(Debug, diesel::QueryableByName)]
struct ScopeRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    bot_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    objective_title: String,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    objective_owner: Uuid,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    key_result_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    key_result_title: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    key_result_owner: Option<Uuid>,
}

/// Key results of one bot, so a draft can never be bound across tenants.
struct ScopedKeyResults {
    pool: botcore::shared::utils::DbPool,
    bot_id: Uuid,
}

impl KeyResultLookup for ScopedKeyResults {
    fn key_result_exists(&self, key_result_id: Uuid) -> Result<bool, String> {
        #[derive(Debug, diesel::QueryableByName)]
        struct FoundRow {
            #[diesel(sql_type = diesel::sql_types::Bool)]
            found: bool,
        }
        let mut conn = self.pool.get().map_err(|error| error.to_string())?;
        diesel::sql_query(
            "SELECT EXISTS(SELECT 1 FROM okr_key_results \
              WHERE id = $1::uuid AND bot_id = $2::uuid) AS found",
        )
        .bind::<diesel::sql_types::Uuid, _>(key_result_id)
        .bind::<diesel::sql_types::Uuid, _>(self.bot_id)
        .get_result::<FoundRow>(&mut conn)
        .map(|row| row.found)
        .map_err(|error| format!("key result scope read failed: {error}"))
    }
}

#[derive(Debug, Deserialize)]
pub(super) struct DraftBody {
    pub(super) objective_id: Uuid,
    #[serde(default)]
    pub(super) key_result_id: Option<Uuid>,
    /// What the conversation asked for; kept on the card as the audit trail.
    pub(super) description: String,
    /// BASIC body produced by the chat compiler (without the generated header).
    pub(super) program: String,
}

#[derive(Debug, Deserialize)]
pub(super) struct ApproveBody {
    pub(super) objective_id: Uuid,
    #[serde(default)]
    pub(super) key_result_id: Option<Uuid>,
    pub(super) description: String,
    /// Exactly the code the consent card rendered.
    pub(super) code: String,
    /// The hash the card showed; a different revision is refused.
    pub(super) approved_hash: String,
    #[serde(default)]
    pub(super) interval_seconds: Option<u64>,
    #[serde(default)]
    pub(super) auto_check_in: Option<bool>,
}

/// Renders a draft for the consent card. Writes nothing.
pub(super) async fn draft(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<DraftBody>,
) -> Result<Json<Value>, ApiError> {
    let user = user_from_headers(&headers)?;
    let locale = botcore::i18n::locale_from_headers(&headers);
    let scope = load_scope(&state, &locale, body.objective_id, body.key_result_id)?;
    ensure_may_bind(&state, &locale, user, &scope)?;
    let request = AuthoringRequest {
        objective: &scope.objective_title,
        key_result: scope.key_result_title.as_deref(),
        key_result_id: scope.key_result_id,
        description: &body.description,
    };
    let draft =
        authoring::draft(&request, &body.program).map_err(|error| refusal(&locale, &error))?;
    Ok(Json(json!({ "draft": draft_json(&draft) })))
}

/// Commits an approved draft and binds a run to its key result.
pub(super) async fn approve(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<ApproveBody>,
) -> Result<Json<Value>, ApiError> {
    let user = user_from_headers(&headers)?;
    let locale = botcore::i18n::locale_from_headers(&headers);
    let scope = load_scope(&state, &locale, body.objective_id, body.key_result_id)?;
    ensure_may_bind(&state, &locale, user, &scope)?;
    let request = AuthoringRequest {
        objective: &scope.objective_title,
        key_result: scope.key_result_title.as_deref(),
        key_result_id: scope.key_result_id,
        description: &body.description,
    };
    // The card's code is the program: a title or body change makes it stale.
    let draft =
        authoring::restore(&request, &body.code).map_err(|error| refusal(&locale, &error))?;
    // Reject a second binding before writing the approved program.  Besides
    // avoiding a misleading successful consent, this keeps a failed
    // duplicate approval from committing an orphaned program revision.
    if let Some(key_result_id) = draft.key_result_id() {
        let mut conn = state
            .conn
            .get()
            .map_err(|error| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, error))?;
        ensure_no_active_run(&mut conn, Some(key_result_id), &locale)?;
    }
    let key_results = ScopedKeyResults {
        pool: state.conn.clone(),
        bot_id: scope.bot_id,
    };
    let sources = crate::main_module::git_bot_monitor::GitBotSourceOps::new(state.conn.clone());
    let writer = SourceOpsWriter::new(&sources, scope.bot_id);
    let outcome = approve_draft(
        Some(&writer),
        Some(&key_results),
        &draft,
        &body.approved_hash,
    )
    .map_err(|error| refusal(&locale, &error))?;

    let mut run_id = None;
    if let Some(key_result_id) = draft.key_result_id() {
        let binding = bind(&outcome, key_result_id, &key_results)
            .map_err(|error| refusal(&locale, &error))?;
        let mut conn = state
            .conn
            .get()
            .map_err(|error| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, error))?;
        let interval = botanalytics::goals::clamp_interval(
            body.interval_seconds.unwrap_or(DEFAULT_INTERVAL_SECS),
        );
        let run = diesel::sql_query(
            "INSERT INTO goal_runs \
                (objective_id, key_result_id, user_id, interval_seconds, timeout_seconds, mode, \
                 program_ref, program_content_hash, auto_check_in, instruction, next_checkpoint_at, max_failures) \
             VALUES ($1, $2, $3, $4, $5, 'real', $6, $7, $8, \
                     $9, NOW() + ($4 * INTERVAL '1 second'), $10) \
             RETURNING id::text AS id",
        )
        .bind::<diesel::sql_types::Uuid, _>(body.objective_id)
        .bind::<diesel::sql_types::Uuid, _>(binding.key_result_id)
        .bind::<diesel::sql_types::Uuid, _>(user)
        .bind::<diesel::sql_types::Integer, _>(interval as i32)
        .bind::<diesel::sql_types::Integer, _>(
            botanalytics::goals::clamp_timeout(botanalytics::goals::DEFAULT_TIMEOUT_SECS) as i32,
        )
        .bind::<diesel::sql_types::Text, _>(&binding.program_ref)
        .bind::<diesel::sql_types::Text, _>(&binding.content_hash)
        // #3375 — automatic updates need an explicit measurement policy. The
        // consent card sends the owner's choice; an omitted flag means the
        // outcome waits for review.
        .bind::<diesel::sql_types::Bool, _>(body.auto_check_in.unwrap_or(false))
        .bind::<diesel::sql_types::Text, _>(&body.description)
        .bind::<diesel::sql_types::Integer, _>(
            botanalytics::goals::clamp_max_failures(botanalytics::goals::DEFAULT_MAX_FAILURES)
                as i32,
        )
        .get_result::<RunIdRow>(&mut conn)
        .map_err(|error| {
            // A double click (or a replay) can pass the read above and lose the
            // database race: the partial unique index allows one active run per
            // key result, and the loser gets the typed 409 instead of a 500.
            if super::schedule::is_unique_violation(&error) {
                api_error(&locale, StatusCode::CONFLICT, "error-goal-run-already-active")
            } else {
                api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, error)
            }
        })?;
        run_id = Some(run.id);
    }

    Ok(Json(json!({
        "program_ref": outcome.program_ref,
        "relative_path": outcome.relative_path,
        "content_hash": outcome.content_hash,
        "written": outcome.written,
        "key_result_id": outcome.key_result_id,
        "run_id": run_id,
        "draft": draft_json(&draft),
    })))
}

#[derive(Debug, diesel::QueryableByName)]
struct RunIdRow {
    #[diesel(sql_type = diesel::sql_types::Text)]
    id: String,
}

fn load_scope(
    state: &Arc<AppState>,
    locale: &Locale,
    objective_id: Uuid,
    key_result_id: Option<Uuid>,
) -> Result<DraftScope, ApiError> {
    let mut conn = state
        .conn
        .get()
        .map_err(|error| api_error_db(locale, StatusCode::INTERNAL_SERVER_ERROR, error))?;
    let row = diesel::sql_query(
        "SELECT o.bot_id, o.title AS objective_title, o.owner_id AS objective_owner, \
                k.id AS key_result_id, k.title AS key_result_title, \
                k.owner_id AS key_result_owner \
           FROM okr_objectives o \
           LEFT JOIN okr_key_results k ON k.id = $2 AND k.objective_id = o.id \
          WHERE o.id = $1",
    )
    .bind::<diesel::sql_types::Uuid, _>(objective_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(key_result_id)
    .get_result::<ScopeRow>(&mut conn)
    .optional()
    .map_err(|error| api_error_db(locale, StatusCode::INTERNAL_SERVER_ERROR, error))?
    .ok_or_else(|| {
        api_error(
            locale,
            StatusCode::NOT_FOUND,
            "error-goals-automation-objective-not-found",
        )
    })?;
    if key_result_id.is_some() && row.key_result_id.is_none() {
        // The key result id is not part of this objective: authoring it here
        // would bind a program across goals.
        return Err(api_error(
            locale,
            StatusCode::NOT_FOUND,
            "error-goals-automation-kr-not-found",
        ));
    }
    Ok(DraftScope {
        bot_id: row.bot_id,
        objective_title: row.objective_title,
        key_result_id: row.key_result_id,
        key_result_title: row.key_result_title,
        owner_id: row.key_result_owner.unwrap_or(row.objective_owner),
    })
}

/// Pure authorization decision for binding an automation: the owner and a
/// bot admin are allowed; every other role is refused. Kept separate so the
/// owner, admin and viewer cases can be exercised without a database.
fn bind_decision(is_owner: bool, role: Option<&str>) -> bool {
    is_owner
        || matches!(
            role,
            Some(role) if role.eq_ignore_ascii_case(crate::security::user_role::ROLE_ADMIN)
        )
}

/// Only the key result's owner (falling back to the objective owner) or an
/// admin **of this bot's tenant** may author and bind an automation for it
/// (GHSA-x7gf-79ph-f85m: an admin of another tenant is a regular user here).
fn ensure_may_bind(
    state: &Arc<AppState>,
    locale: &Locale,
    user: Uuid,
    scope: &DraftScope,
) -> Result<(), ApiError> {
    if user == scope.owner_id {
        return Ok(());
    }
    let role = crate::security::user_role::resolve_user_role_for_bot(
        &state.conn,
        user,
        scope.bot_id,
        None,
    );
    if bind_decision(false, Some(role.as_str())) {
        return Ok(());
    }
    Err(api_error(
        locale,
        StatusCode::FORBIDDEN,
        "error-goals-automation-forbidden",
    ))
}

fn draft_json(draft: &ProgramDraft) -> Value {
    json!({
        "name": draft.name(),
        "program_ref": draft.program_ref(),
        "relative_path": draft.relative_path(),
        "objective": draft.objective(),
        "key_result": draft.key_result(),
        "key_result_id": draft.key_result_id(),
        "description": draft.description(),
        "code": draft.code(),
        "hash": draft.hash(),
    })
}

/// Typed refusal: the machine `code` stays stable, the message is localized.
fn refusal(locale: &Locale, error: &AuthoringError) -> ApiError {
    let key = match error.code() {
        REASON_DRAFT_NOT_APPROVED => "error-goals-automation-draft-not-approved",
        REASON_PROGRAM_REPO_REQUIRED => "error-goals-automation-repo-required",
        REASON_PROGRAM_WRITE_FAILED => "error-goals-automation-write-failed",
        REASON_KR_NOT_FOUND => "error-goals-automation-kr-not-found",
        REASON_KR_LOOKUP_FAILED => "error-goals-automation-kr-unavailable",
        _ => "error-goals-automation-invalid",
    };
    let status = match error.code() {
        REASON_DRAFT_NOT_APPROVED | REASON_PROGRAM_REPO_REQUIRED => StatusCode::CONFLICT,
        REASON_KR_NOT_FOUND => StatusCode::NOT_FOUND,
        REASON_KR_LOOKUP_FAILED | REASON_PROGRAM_WRITE_FAILED => StatusCode::INTERNAL_SERVER_ERROR,
        _ => StatusCode::BAD_REQUEST,
    };
    let mut body = botcore::i18n::error_body(locale, key);
    if let Some(map) = body.as_object_mut() {
        // `error_body` localizes the key; the contract's code is the machine code.
        map.insert("code".to_string(), json!(error.code()));
    }
    log::warn!("goals automation refused ({}): {error}", error.code());
    (status, Json(body))
}

#[cfg(test)]
mod tests {
    use super::bind_decision;

    #[test]
    fn owner_can_bind_without_a_role_lookup() {
        assert!(bind_decision(true, None));
        assert!(bind_decision(true, Some("viewer")));
    }

    #[test]
    fn bot_admin_can_bind_case_insensitively() {
        assert!(bind_decision(false, Some("admin")));
        assert!(bind_decision(false, Some("ADMIN")));
    }

    #[test]
    fn ordinary_viewer_and_unknown_roles_are_refused() {
        assert!(!bind_decision(false, Some("viewer")));
        assert!(!bind_decision(false, Some("user")));
        assert!(!bind_decision(false, Some("")));
        assert!(!bind_decision(false, None));
    }
}
