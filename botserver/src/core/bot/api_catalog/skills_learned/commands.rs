//! The five learned-skill commands `execute_command` answers in process
//! (#3099).
//!
//! Reading is a bounded query of the session's `bot_skills` rows; deriving and
//! accepting call the exact handlers the REST routes use, so chat and the suite
//! can never drift on validation. The toggle only flips `enabled`: the row and
//! its provenance stay, so disabling never loses what the agent learned.

use super::super::*;

use super::SkillRefusal;

use serde_json::Map;

use botsources::skills_learning::learned_skill::{parse_markdown, LearnedSkill, LEARNED_AUTHOR};
use botsources::skills_learning::{RunTrace, SkillProposal};

/// Upper bound for learned skills listed in one chat answer.
pub(super) const MAX_LEARNED_LIST: usize = 20;

/// True when this module answers `name`, so `execute_command` grows one arm
/// instead of five.
pub(crate) fn handles(name: &str) -> bool {
    matches!(
        name,
        "skills.learned.list"
            | "skills.proposals.create"
            | "skills.proposals.accept"
            | "skills.enable"
            | "skills.disable"
    )
}

/// Dispatches the five learned-skill commands. The admin gate already ran in
/// `execute_command`, before this function is reached.
pub(crate) async fn execute(
    state: &Arc<AppState>,
    bot_uuid: Uuid,
    name: &str,
    params: &Map<String, Value>,
) -> Result<Value, String> {
    match name {
        "skills.learned.list" => list_learned(state, bot_uuid),
        "skills.proposals.create" => propose_learned(state, bot_uuid, params).await,
        "skills.proposals.accept" => accept_learned(state, bot_uuid, params).await,
        "skills.enable" => set_skill_enabled(state, bot_uuid, params, true),
        "skills.disable" => set_skill_enabled(state, bot_uuid, params, false),
        other => {
            log::warn!("skills_learned dispatched an unhandled command '{other}'");
            Err(SkillRefusal::Refused.into())
        }
    }
}

/// One stored row, read for its document and its enabled flag.
#[derive(diesel::QueryableByName)]
struct LearnedRow {
    #[diesel(sql_type = diesel::sql_types::Text)]
    content: String,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    enabled: bool,
}

/// `skills.learned.list` — the agent-authored skills of the session's bot.
///
/// Provenance without the package body: one line per skill inside the turn
/// budget, and `skills.find` still pulls the full document on demand.
pub(super) fn list_learned(state: &Arc<AppState>, bot_uuid: Uuid) -> Result<Value, String> {
    let mut conn = state.conn.get().map_err(|error| {
        log::warn!("learned skills pool error: {error}");
        SkillRefusal::StorageUnavailable
    })?;
    let rows: Vec<LearnedRow> = diesel::sql_query(
        "SELECT COALESCE(content, '') AS content, enabled
           FROM bot_skills WHERE bot_id = $1 ORDER BY name ASC",
    )
    .bind::<diesel::sql_types::Uuid, _>(bot_uuid)
    .load(&mut conn)
    .map_err(|error| {
        log::warn!("learned skills list failed: {error}");
        SkillRefusal::StorageUnavailable
    })?;
    let learned: Vec<(bool, LearnedSkill)> = rows
        .iter()
        .filter_map(|row| {
            let skill = parse_markdown(&row.content)?;
            (skill.author == LEARNED_AUTHOR).then_some((row.enabled, skill))
        })
        .collect();
    Ok(learned_listing(learned))
}

/// Renders the learned list, capped and with the counts a turn can quote.
/// Split from the query so the shape and the cap are testable without a
/// database.
pub(super) fn learned_listing(learned: Vec<(bool, LearnedSkill)>) -> Value {
    let total = learned.len();
    let disabled = learned.iter().filter(|(enabled, _)| !*enabled).count();
    let skills: Vec<Value> = learned
        .iter()
        .take(MAX_LEARNED_LIST)
        .map(|(enabled, skill)| {
            json!({
                "id": skill.skill_id,
                "name": skill.name,
                "version": skill.version,
                "run_id": skill.run_id,
                "enabled": enabled,
                "agent_authored": true,
            })
        })
        .collect();
    let listed = skills.len();
    json!({
        "total": total,
        "listed": listed,
        "disabled": disabled,
        "truncated": total > listed,
        "skills": skills,
        "hint": "read one body with skills.find {query}; a correction runs through skills.proposals.create then skills.proposals.accept (admin)",
        "toggle": "skills.disable / skills.enable with skill_id (admin); the row and its provenance stay",
    })
}

/// `skills.proposals.create` — derive a proposal and its diff. Nothing is
/// stored: the handler is the same one the REST route uses, called in process.
pub(super) async fn propose_learned(
    state: &Arc<AppState>,
    bot_uuid: Uuid,
    params: &Map<String, Value>,
) -> Result<Value, String> {
    let run: RunTrace = params
        .get("run")
        .ok_or(SkillRefusal::MissingRun)
        .and_then(|value| {
            serde_json::from_value(value.clone()).map_err(|_| SkillRefusal::InvalidRun)
        })?;
    let (status, axum::Json(body)) = botsources::skills_learning::handlers::propose_skill(
        axum::extract::State(crate::sources::make_sources_state(state.conn.clone())),
        axum::extract::Query(botsources::handlers::SkillQuery {
            bot_id: Some(bot_uuid.to_string()),
        }),
        axum::Json(botsources::skills_learning::handlers::ProposalRequest { bot_id: None, run }),
    )
    .await;
    handler_result(status, body)
}

/// `skills.proposals.accept` — store a reviewed proposal. Admin-only in the
/// catalog; the version match and the agent-authored marker are enforced by
/// the same handler the REST route uses.
pub(super) async fn accept_learned(
    state: &Arc<AppState>,
    bot_uuid: Uuid,
    params: &Map<String, Value>,
) -> Result<Value, String> {
    let proposal: SkillProposal = params
        .get("proposal")
        .ok_or(SkillRefusal::MissingProposal)
        .and_then(|value| {
            serde_json::from_value(value.clone()).map_err(|_| SkillRefusal::InvalidProposal)
        })?;
    let (status, axum::Json(body)) = botsources::skills_learning::handlers::accept_proposal(
        axum::extract::State(crate::sources::make_sources_state(state.conn.clone())),
        axum::extract::Query(botsources::handlers::SkillQuery {
            bot_id: Some(bot_uuid.to_string()),
        }),
        axum::Json(
            botsources::skills_learning::handlers::AcceptProposalRequest {
                bot_id: None,
                proposal,
            },
        ),
    )
    .await;
    handler_result(status, body)
}

/// A handler answers 200 with the value, or a typed reason with 400/500. The
/// reason is already sanitized there, so it is safe to show the model.
pub(super) fn handler_result(status: axum::http::StatusCode, body: Value) -> Result<Value, String> {
    if status.is_success() {
        return Ok(body);
    }
    let reason = body
        .get("error")
        .and_then(Value::as_str)
        .map(str::to_string);
    Err(reason.unwrap_or_else(|| SkillRefusal::Refused.into()))
}

/// `skills.enable` / `skills.disable` — toggle a stored skill of the session's
/// bot. The row (and a learned skill's provenance) stays; only the prompt block
/// changes.
pub(super) fn set_skill_enabled(
    state: &Arc<AppState>,
    bot_uuid: Uuid,
    params: &Map<String, Value>,
    enabled: bool,
) -> Result<Value, String> {
    let skill_id = params
        .get("skill_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or(SkillRefusal::MissingSkillId)?;
    let mut conn = state.conn.get().map_err(|error| {
        log::warn!("skills toggle pool error: {error}");
        SkillRefusal::StorageUnavailable
    })?;
    let changed =
        diesel::sql_query("UPDATE bot_skills SET enabled = $1 WHERE bot_id = $2 AND skill_id = $3")
            .bind::<diesel::sql_types::Bool, _>(enabled)
            .bind::<diesel::sql_types::Uuid, _>(bot_uuid)
            .bind::<diesel::sql_types::Text, _>(skill_id)
            .execute(&mut conn)
            .map_err(|error| {
                log::warn!("skills toggle failed: {error}");
                SkillRefusal::StorageUnavailable
            })?;
    if changed == 0 {
        return Err(SkillRefusal::SkillNotInstalled.into());
    }
    Ok(json!({
        "skill_id": skill_id,
        "enabled": enabled,
        "note": if enabled {
            "the skill is advertised in the prompt block again; its row and provenance did not change"
        } else {
            "the skill is no longer advertised; its row and provenance stay, and skills.enable restores it"
        },
    }))
}
