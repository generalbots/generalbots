//! HTTP surface of the learning loop (#3090).
//!
//! Three endpoints, all scoped to one bot so a learned skill never crosses
//! tenants:
//!
//! * `POST /api/sources/skills/proposals` — derives a proposal from a finished
//!   run. Nothing is written: the proposal and its diff come back for review.
//! * `POST /api/sources/skills/proposals/accept` — stores a reviewed proposal
//!   as a new agent-authored, versioned skill.
//! * `GET /api/sources/skills/learned` — the agent-authored skills of one bot,
//!   with their version and provenance.
//!
//! Editing, disabling and deleting reuse the package endpoints
//! (`POST /api/sources/skills/:id`, `.../:id/enable`, `.../:id/disable`,
//! `DELETE /api/sources/skills/:id`): a learned skill is stored exactly like an
//! imported one, so no separate edit path can drift.

use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::Json;
use diesel::prelude::*;
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;

use crate::handlers::sources_handlers::{bot_uuid, db_error, SkillQuery};
use crate::skills_learning::candidate::{check_acceptance, learn_from_run, LearnOutcome};
use crate::skills_learning::learned_skill::{
    content_hash, parse_markdown, LearnedSkill, LEARNED_AUTHOR,
};
use crate::skills_learning::run_trace::{
    skill_id_from_task, LearnError, RunTrace, SkillProposal, MIN_LEARNED_STEPS,
};
use crate::state::AppState;

/// Body of a proposal request: the finished run, plus the bot it belongs to.
#[derive(Debug, Deserialize)]
pub struct ProposalRequest {
    #[serde(default)]
    pub bot_id: Option<String>,
    pub run: RunTrace,
}

/// Body of an accept request: a reviewed proposal.
#[derive(Debug, Deserialize)]
pub struct AcceptProposalRequest {
    #[serde(default)]
    pub bot_id: Option<String>,
    pub proposal: SkillProposal,
}

/// One stored row, enough to rebuild the skill it holds.
#[derive(QueryableByName)]
struct StoredSkillRow {
    #[diesel(sql_type = diesel::sql_types::Text)]
    skill_id: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    name: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    description: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Text)]
    content: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    version: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    enabled: bool,
}

fn stored_skill(row: &StoredSkillRow) -> Option<LearnedSkill> {
    let mut skill = parse_markdown(&row.content)?;
    // The store keys on (bot_id, skill_id); trust the key over the document so
    // a renamed body cannot address a different skill.
    skill.skill_id = row.skill_id.clone();
    skill.name = row.name.clone();
    if skill.description.trim().is_empty() {
        skill.description = row.description.clone().unwrap_or_else(Default::default);
    }
    if let Ok(column) = row
        .version
        .clone()
        .unwrap_or_else(Default::default)
        .parse::<u32>()
    {
        skill.version = skill.version.max(column);
    }
    Some(skill)
}

fn load_stored_skill(
    conn: &mut diesel::PgConnection,
    bot_id: uuid::Uuid,
    skill_id: &str,
) -> Result<Option<LearnedSkill>, String> {
    let rows: Vec<StoredSkillRow> = diesel::sql_query(
        "SELECT skill_id, name, description, COALESCE(content, '') AS content, version, enabled
           FROM bot_skills WHERE bot_id = $1 AND skill_id = $2",
    )
    .bind::<diesel::sql_types::Uuid, _>(bot_id)
    .bind::<diesel::sql_types::Text, _>(skill_id)
    .load(conn)
    .map_err(|error| error.to_string())?;
    Ok(rows.first().and_then(stored_skill))
}

/// `POST /api/sources/skills/proposals` — derives a skill from a finished run.
pub async fn propose_skill(
    State(state): State<Arc<AppState>>,
    Query(query): Query<SkillQuery>,
    Json(payload): Json<ProposalRequest>,
) -> (StatusCode, Json<Value>) {
    let bot_ref = query
        .bot_id
        .or(payload.bot_id)
        .unwrap_or_else(|| "default".to_string());
    let mut conn = match state.conn.get() {
        Ok(conn) => conn,
        Err(error) => return db_error("pool error", error.to_string()),
    };
    let bot_id = match bot_uuid(&mut conn, &bot_ref) {
        Ok(bot_id) => bot_id,
        Err(error) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "ok": false, "error": error })),
            )
        }
    };
    let skill_hint = skill_id_from_task(&payload.run.task);
    let existing = match load_stored_skill(&mut conn, bot_id, &skill_hint) {
        Ok(existing) => existing,
        Err(error) => return db_error("existing skill read", error),
    };
    let (proposal, score) = match learn_from_run(&payload.run, existing.as_ref()) {
        LearnOutcome::Nothing { reason } => {
            return (
                StatusCode::OK,
                Json(json!({
                    "ok": true,
                    "learned": false,
                    "bot_id": bot_id,
                    "reason": {
                        "code": reason.code(),
                        "message": reason.to_string(),
                    },
                    "note": "this run teaches nothing reusable; nothing was stored",
                })),
            )
        }
        LearnOutcome::Candidate { proposal, score } => (*proposal, score),
    };
    let mut value = match serde_json::to_value(&proposal) {
        Ok(value) => value,
        Err(error) => return db_error("proposal serialize", error.to_string()),
    };
    if let Some(object) = value.as_object_mut() {
        object.insert("diff_text".into(), json!(proposal.diff.render()));
        object.insert("score".into(), json!(score));
    }
    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "learned": true,
            "bot_id": bot_id,
            "score": score,
            "proposal": value,
            "note": "nothing is stored yet: review the diff, then accept or discard it",
        })),
    )
}

/// `POST /api/sources/skills/proposals/accept` — stores a reviewed proposal.
pub async fn accept_proposal(
    State(state): State<Arc<AppState>>,
    Query(query): Query<SkillQuery>,
    Json(payload): Json<AcceptProposalRequest>,
) -> (StatusCode, Json<Value>) {
    let bot_ref = query
        .bot_id
        .or(payload.bot_id)
        .unwrap_or_else(|| "default".to_string());
    let proposal = &payload.proposal;
    if let Err(error) = validate_proposal(proposal) {
        return proposal_error(&error);
    }
    let mut conn = match state.conn.get() {
        Ok(conn) => conn,
        Err(error) => return db_error("pool error", error.to_string()),
    };
    let bot_id = match bot_uuid(&mut conn, &bot_ref) {
        Ok(bot_id) => bot_id,
        Err(error) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "ok": false, "error": error })),
            )
        }
    };
    let stored = match load_stored_skill(&mut conn, bot_id, &proposal.skill_id) {
        Ok(stored) => stored,
        Err(error) => return db_error("stored skill read", error),
    };
    // A duplicate, a stale rewrite or a first proposal for an existing skill
    // never reaches the store.
    let score = match check_acceptance(proposal, stored.as_ref()) {
        Ok(score) => score,
        Err(error) => return proposal_error(&error),
    };
    let result = diesel::sql_query(
        "INSERT INTO bot_skills (bot_id, skill_id, name, description, content, content_hash, version, enabled, installed_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, TRUE, NOW())
         ON CONFLICT (bot_id, skill_id) DO UPDATE SET
           name = EXCLUDED.name,
           description = EXCLUDED.description,
           content = EXCLUDED.content,
           content_hash = EXCLUDED.content_hash,
           version = EXCLUDED.version,
           enabled = bot_skills.enabled,
           installed_at = NOW()",
    )
    .bind::<diesel::sql_types::Uuid, _>(bot_id)
    .bind::<diesel::sql_types::Text, _>(&proposal.skill_id)
    .bind::<diesel::sql_types::Text, _>(&proposal.name)
    .bind::<diesel::sql_types::Text, _>(&proposal.description)
    .bind::<diesel::sql_types::Text, _>(&proposal.markdown)
    .bind::<diesel::sql_types::Text, _>(&content_hash(&proposal.markdown))
    .bind::<diesel::sql_types::Text, _>(&proposal.version.to_string())
    .execute(&mut conn);
    if let Err(error) = result {
        return db_error("store learned skill", error.to_string());
    }
    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "bot_id": bot_id,
            "score": score,
            "skill": {
                "id": proposal.skill_id,
                "name": proposal.name,
                "description": proposal.description,
                "version": proposal.version,
                "previous_version": proposal.previous_version,
                "author": proposal.author,
                "run_id": proposal.run_id,
                "edited_steps": proposal.edited_steps,
                "diff_added": proposal.diff.added,
                "diff_removed": proposal.diff.removed,
                "agent_authored": true,
            },
        })),
    )
}

/// `GET /api/sources/skills/learned` — agent-authored skills of one bot.
pub async fn list_learned_skills(
    State(state): State<Arc<AppState>>,
    Query(query): Query<SkillQuery>,
) -> (StatusCode, Json<Value>) {
    let bot_ref = query.bot_id.unwrap_or_else(|| "default".to_string());
    let mut conn = match state.conn.get() {
        Ok(conn) => conn,
        Err(error) => return db_error("pool error", error.to_string()),
    };
    let bot_id = match bot_uuid(&mut conn, &bot_ref) {
        Ok(bot_id) => bot_id,
        Err(error) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "ok": false, "error": error })),
            )
        }
    };
    let rows: Vec<StoredSkillRow> = match diesel::sql_query(
        "SELECT skill_id, name, description, COALESCE(content, '') AS content, version, enabled
           FROM bot_skills WHERE bot_id = $1 ORDER BY name ASC",
    )
    .bind::<diesel::sql_types::Uuid, _>(bot_id)
    .load(&mut conn)
    {
        Ok(rows) => rows,
        Err(error) => return db_error("learned list", error.to_string()),
    };
    let skills: Vec<Value> = rows
        .iter()
        .filter_map(|row| stored_skill(row).map(|skill| (row.enabled, skill)))
        .map(|(enabled, skill)| {
            json!({
                "id": skill.skill_id,
                "name": skill.name,
                "description": skill.description,
                "version": skill.version,
                "author": skill.author,
                "learned_from": skill.run_id,
                "enabled": enabled,
                "hash": content_hash(&skill.markdown),
                "agent_authored": true,
                "markdown": skill.markdown,
            })
        })
        .collect();
    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "bot_id": bot_id,
            "total": skills.len(),
            "skills": skills,
            "note": "learned skills are agent-authored; review, edit, disable or delete them from the skills list",
        })),
    )
}

/// Checks a proposal before it is allowed to reach the store.
fn validate_proposal(proposal: &SkillProposal) -> Result<(), LearnError> {
    if !proposal.is_agent_authored() {
        return Err(LearnError::NotAgentAuthored);
    }
    if proposal.step_count < MIN_LEARNED_STEPS {
        return Err(LearnError::TooFewSteps {
            min: MIN_LEARNED_STEPS,
            found: proposal.step_count,
        });
    }
    let parsed = parse_markdown(&proposal.markdown).ok_or(LearnError::UnreadableMarkdown)?;
    if parsed.skill_id != proposal.skill_id || parsed.version != proposal.version {
        return Err(LearnError::UnreadableMarkdown);
    }
    if parsed.author != LEARNED_AUTHOR {
        return Err(LearnError::NotAgentAuthored);
    }
    Ok(())
}

fn proposal_error(error: &LearnError) -> (StatusCode, Json<Value>) {
    log::warn!("Skills proposal rejected: {error}");
    (
        StatusCode::BAD_REQUEST,
        Json(json!({ "ok": false, "error": error.to_string() })),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skills_learning::run_trace::{derive_proposal, ExecutedStep, StepOutcome};

    fn trace(step_count: u32) -> RunTrace {
        let steps = (1..=step_count)
            .map(|order| ExecutedStep {
                order,
                tool: format!("tool.{order}"),
                summary: format!("do thing {order}"),
                edited: false,
                outcome: StepOutcome::Succeeded,
            })
            .collect();
        RunTrace {
            run_id: "run-1".into(),
            task: "close the monthly books".into(),
            steps,
        }
    }

    fn row(content: &str) -> StoredSkillRow {
        StoredSkillRow {
            skill_id: "close-monthly-books".into(),
            name: "close-monthly-books".into(),
            description: Some("Close the monthly books.".into()),
            content: content.into(),
            version: Some("1".into()),
            enabled: true,
        }
    }

    #[test]
    fn a_derived_proposal_is_accepted() {
        let proposal = derive_proposal(&trace(3), None).expect("proposal");
        assert!(validate_proposal(&proposal).is_ok());
    }

    #[test]
    fn a_hand_authored_proposal_is_refused() {
        let mut proposal = derive_proposal(&trace(3), None).expect("proposal");
        proposal.author = "human".into();
        let error = validate_proposal(&proposal).expect_err("a human proposal is not learned");
        assert!(matches!(error, LearnError::NotAgentAuthored));
    }

    #[test]
    fn a_proposal_whose_markdown_was_edited_away_is_refused() {
        let mut proposal = derive_proposal(&trace(3), None).expect("proposal");
        proposal.markdown = "---\nname: other\nauthor: agent\nversion: 9\n---\n\nx\n".into();
        let error = validate_proposal(&proposal).expect_err("the document no longer matches");
        assert!(matches!(error, LearnError::UnreadableMarkdown));
    }

    #[test]
    fn an_imported_package_row_is_not_a_learned_skill() {
        let package = "---\nname: docx\ndescription: Office files\nversion: 1.0.0\n---\n\nBody.\n";
        assert!(stored_skill(&row(package)).is_none());
    }

    #[test]
    fn a_stored_learned_row_is_rebuilt_with_its_provenance() {
        let proposal = derive_proposal(&trace(3), None).expect("proposal");
        let stored = stored_skill(&row(&proposal.markdown)).expect("the row is a learned skill");
        assert_eq!(stored.skill_id, "close-monthly-books");
        assert_eq!(stored.version, 1);
        assert_eq!(stored.run_id, "run-1");
        assert_eq!(stored.author, LEARNED_AUTHOR);
    }
}
