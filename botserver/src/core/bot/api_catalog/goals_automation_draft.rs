//! #3228 — conversational AutoTask authoring: the draft the card reviews.
//!
//! The draft is the same one `POST /api/goals/automation/draft` renders
//! (`main_module/routes/goal_runs/automation.rs:124`): the BASIC program is
//! `botautotask::program::authoring::draft` over the objective and key result
//! titles read from the goals rows — never from the chat text — plus the body
//! the conversation wrote. It is pure: no repository, no Drive, no run row.
//!
//! The same authorization rule as the HTTP door applies: only the key result's
//! owner (falling back to the objective owner) or an admin **of this bot's
//! tenant** may author for it. A refused session gets a truthful answer with no
//! marker, never a card it cannot approve.
//!
//! Approval stays the only write path: the payload built here is exactly what
//! `chat-goals.js` posts back to `POST /api/goals/automation/approve`.

use super::answer_marker::{marker, KEY as MARKER_KEY};
use super::goals_automation::COMMAND;
use super::*;

use botautotask::program::authoring::{self, AuthoringRequest, ProgramDraft};
use diesel::OptionalExtension;

/// Marker prefix the chat card decodes (`chat-goals.js` `DRAFT_MARKER`).
const DRAFT_MARKER: &str = "GB-AUTOTASK-DRAFT:";

/// First checkpoint of an automation whose conversation named no cadence. The
/// same default the Runs API uses (`automation.rs:43`).
const DEFAULT_INTERVAL_SECS: u64 = 60;

/// A required UUID parameter.
fn uuid_param(obj: &serde_json::Map<String, Value>, key: &str) -> Result<Uuid, String> {
    let raw = obj
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| format!("params.{key} is required"))?;
    Uuid::parse_str(raw).map_err(|_| format!("params.{key} must be a uuid"))
}

/// An optional UUID parameter: an empty string counts as absent.
fn optional_uuid_param(
    obj: &serde_json::Map<String, Value>,
    key: &str,
) -> Result<Option<Uuid>, String> {
    match obj.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(_) => uuid_param(obj, key).map(Some),
    }
}

/// The first non-empty textual parameter among `keys`, trimmed.
fn text_param<'a>(obj: &'a serde_json::Map<String, Value>, keys: &[&str]) -> Option<&'a str> {
    keys.iter().find_map(|key| {
        obj.get(*key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
    })
}

/// The objective titles a draft is authored against, read from the goals rows.
struct DraftScope {
    objective_title: String,
    key_result_id: Option<Uuid>,
    key_result_title: Option<String>,
    owner_id: Uuid,
}

#[derive(Debug, diesel::QueryableByName)]
struct ScopeRow {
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

/// Reads the objective (and the key result it was asked for) **in this bot's
/// scope**: a sibling bot's goal is never authorable, and a key result that
/// belongs to another objective is not silently substituted.
fn load_scope(
    state: &Arc<AppState>,
    bot_uuid: Uuid,
    objective_id: Uuid,
    key_result_id: Option<Uuid>,
) -> Result<Option<DraftScope>, String> {
    let mut conn = state
        .conn
        .get()
        .map_err(|error| format!("DB error: {error}"))?;
    let row = diesel::sql_query(
        "SELECT o.title AS objective_title, o.owner_id AS objective_owner, \
                k.id AS key_result_id, k.title AS key_result_title, \
                k.owner_id AS key_result_owner \
           FROM okr_objectives o \
           LEFT JOIN okr_key_results k ON k.id = $2 AND k.objective_id = o.id \
          WHERE o.id = $1 AND o.bot_id = $3",
    )
    .bind::<diesel::sql_types::Uuid, _>(objective_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(key_result_id)
    .bind::<diesel::sql_types::Uuid, _>(bot_uuid)
    .get_result::<ScopeRow>(&mut conn)
    .optional()
    .map_err(|error| format!("objective lookup failed: {error}"))?;
    let Some(row) = row else {
        return Ok(None);
    };
    if key_result_id.is_some() && row.key_result_id.is_none() {
        // The key result is not part of this objective: authoring here would
        // bind the program across goals.
        return Ok(None);
    }
    Ok(Some(DraftScope {
        objective_title: row.objective_title,
        key_result_id: row.key_result_id,
        key_result_title: row.key_result_title,
        owner_id: row.key_result_owner.unwrap_or(row.objective_owner),
    }))
}

/// Only the key result's owner or an admin **of this bot's tenant** may author
/// an automation for it (GHSA-x7gf-79ph-f85m: an admin of another tenant is a
/// regular user here).
fn may_author(state: &Arc<AppState>, user_id: Uuid, bot_uuid: Uuid, scope: &DraftScope) -> bool {
    if user_id == scope.owner_id {
        return true;
    }
    let role = crate::security::user_role::resolve_user_role_for_bot(
        &state.conn,
        user_id,
        bot_uuid,
        super::command_auth::bot_org(state, bot_uuid),
    );
    role.eq_ignore_ascii_case(crate::security::user_role::ROLE_ADMIN)
}

/// A truthful, marker-free answer: nothing was written and nothing will be.
fn refusal(message: &str) -> Value {
    json!({ "success": false, "draft": Value::Null, "message": message })
}

/// The draft as the model may read it: the code is NOT included, because the
/// card already carries it and a prompt-sized listing would invite the model to
/// paste it back to the user.
fn draft_json(draft: &ProgramDraft) -> Value {
    json!({
        "name": draft.name(),
        "program_ref": draft.program_ref(),
        "relative_path": draft.relative_path(),
        "objective": draft.objective(),
        "key_result": draft.key_result(),
        "key_result_id": draft.key_result_id(),
        "description": draft.description(),
        "code_bytes": draft.code().len(),
        "code_lines": draft.code().lines().count(),
        "hash": draft.hash(),
    })
}

/// The payload the consent card renders and approves (`chat-goals.js` reads
/// exactly these keys, and `POST /api/goals/automation/approve` accepts them).
fn marker_payload(
    draft: &ProgramDraft,
    objective_id: Uuid,
    interval_seconds: u64,
    auto_check_in: bool,
) -> Value {
    json!({
        "objective_id": objective_id.to_string(),
        "key_result_id": draft.key_result_id().map(|id| id.to_string()),
        "objective": draft.objective(),
        "key_result": draft.key_result(),
        "description": draft.description(),
        "name": draft.name(),
        "program_ref": draft.program_ref(),
        "relative_path": draft.relative_path(),
        "code": draft.code(),
        "hash": draft.hash(),
        "interval_seconds": interval_seconds,
        "auto_check_in": auto_check_in,
    })
}

/// Without a program there is nothing to review, so the turn keeps its old
/// behaviour: it opens the Runs tab, where the wizard authors the program.
fn runs_tab_fallback(obj: &serde_json::Map<String, Value>) -> Result<Value, String> {
    let command = command_by_name(COMMAND)
        .ok_or_else(|| format!("command '{COMMAND}' is not in the catalogue"))?;
    crate::apps::commands::navigation_result(command, obj)
}

/// Drafts a program for a key result and answers with the consent-card marker.
pub(super) async fn execute(
    state: &Arc<AppState>,
    bot_uuid: Uuid,
    user_id: Uuid,
    obj: &serde_json::Map<String, Value>,
) -> Result<Value, String> {
    let objective_id = uuid_param(obj, "objective_id")?;
    let key_result_id = optional_uuid_param(obj, "key_result_id")?;
    let Some(program) = text_param(obj, &["program", "code", "body"]) else {
        return runs_tab_fallback(obj);
    };
    let Some(scope) = load_scope(state, bot_uuid, objective_id, key_result_id)? else {
        return Ok(refusal(
            "There is no objective (or key result) with that id in this bot's goals. \
             Nothing was written.",
        ));
    };
    if !may_author(state, user_id, bot_uuid, &scope) {
        return Ok(refusal(
            "Only the owner of that key result or an admin may author an automation for it. \
             Nothing was written.",
        ));
    }
    let description = text_param(obj, &["description", "intent"])
        .map(str::to_string)
        .unwrap_or_else(|| match scope.key_result_title.as_deref() {
            Some(title) => format!("Automation for {title}"),
            None => format!("Automation for {}", scope.objective_title),
        });
    let request = AuthoringRequest {
        objective: &scope.objective_title,
        key_result: scope.key_result_title.as_deref(),
        key_result_id: scope.key_result_id,
        description: &description,
    };
    // A model that echoed the generated header would otherwise render a second
    // one: the file is generated once, from the body only (the same rule the
    // card's Edit applies before re-drafting).
    let body = botautotask::program::header::strip(program);
    let draft = match authoring::draft(&request, &body) {
        Ok(draft) => draft,
        Err(error) => {
            botlog::safe_info!(
                "goals.authorize_automation draft refused for bot {bot_uuid}: {}",
                error.code()
            );
            return Ok(refusal(
                "The objective and key result cannot name a program, or the program body is \
                 empty. Nothing was written.",
            ));
        }
    };
    let interval_seconds = botanalytics::goals::clamp_interval(
        obj.get("interval_seconds")
            .and_then(Value::as_u64)
            .unwrap_or(DEFAULT_INTERVAL_SECS),
    );
    // #3375 — auto-updates are opt-in: a draft without an explicit policy
    // waits for the owner's review after each measured outcome.
    let auto_check_in = obj
        .get("auto_check_in")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let payload = marker_payload(&draft, objective_id, interval_seconds, auto_check_in);
    let goal = match draft.key_result() {
        Some(key_result) => format!("{} › {key_result}", draft.objective()),
        None => draft.objective().to_string(),
    };
    // Built as a map because one key is a constant, not a literal the macro
    // could take.
    let mut answer = serde_json::Map::new();
    answer.insert("draft".to_string(), draft_json(&draft));
    answer.insert(
        "message".to_string(),
        json!(format!(
            "A draft program for {goal} is ready ({lines} lines). Nothing has been written: \
             the user must approve the card to commit it and schedule the first checkpoint.",
            lines = draft.code().lines().count(),
        )),
    );
    answer.insert(
        MARKER_KEY.to_string(),
        json!(marker(DRAFT_MARKER, &payload)),
    );
    Ok(Value::Object(answer))
}

#[cfg(test)]
#[path = "goals_automation_draft_tests.rs"]
mod goals_automation_draft_tests;
