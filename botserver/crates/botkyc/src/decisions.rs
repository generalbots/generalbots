//! Append-only trail of KYC decisions.
//!
//! A review approval used to exist only in the process log: nothing was
//! persisted, so a restart erased who approved what, and the customer's owner
//! had no way to read the outcome. Every terminal transition now writes one row
//! here (actor from the verified JWT, server clock, reason, risk score), and
//! readers are always constrained to the caller's branch.

use chrono::{DateTime, Utc};
use diesel::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use uuid::Uuid;

use crate::actor;

/// One recorded decision on a KYC case.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KycDecision {
    pub id: Uuid,
    pub case_id: Uuid,
    /// Verified principal that made the decision (`system` when unknown).
    pub actor: String,
    /// Display label (e-mail or username) of `actor` inside the caller branch.
    /// `None` when the subject cannot be resolved — the UI shows a neutral
    /// label instead of the raw UUID (#3080).
    #[serde(default)]
    pub actor_name: Option<String>,
    pub from_status: String,
    pub to_status: String,
    /// Why the reviewer decided this (required for a rejection).
    pub reason: Option<String>,
    /// Risk score the reviewer saw when deciding.
    pub risk_score: Option<i32>,
    pub decided_at: DateTime<Utc>,
}

#[derive(diesel::QueryableByName)]
struct DecisionRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    case_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    actor: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    from_status: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    to_status: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    reason: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Integer>)]
    risk_score: Option<i32>,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    decided_at: DateTime<Utc>,
}

impl From<DecisionRow> for KycDecision {
    fn from(row: DecisionRow) -> Self {
        Self {
            id: row.id,
            case_id: row.case_id,
            actor: row.actor,
            actor_name: None,
            from_status: row.from_status,
            to_status: row.to_status,
            reason: row.reason,
            risk_score: row.risk_score,
            decided_at: row.decided_at,
        }
    }
}

const SELECT_COLUMNS: &str = "id, case_id, actor, from_status, to_status, reason, risk_score, decided_at";

/// Appends one decision for `case_id` inside `branch`.
pub fn insert(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    case_id: Uuid,
    actor: &str,
    from_status: &str,
    to_status: &str,
    reason: Option<&str>,
    risk_score: Option<i32>,
) -> QueryResult<KycDecision> {
    let decision = KycDecision {
        id: Uuid::new_v4(),
        case_id,
        actor: actor.to_string(),
        actor_name: None,
        from_status: from_status.to_string(),
        to_status: to_status.to_string(),
        reason: reason.map(str::to_string),
        risk_score,
        decided_at: Utc::now(),
    };
    diesel::sql_query(
        "INSERT INTO identity_kyc_decisions \
         (id, case_id, branch_id, actor, from_status, to_status, reason, risk_score, decided_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind::<diesel::sql_types::Uuid, _>(decision.id)
    .bind::<diesel::sql_types::Uuid, _>(case_id)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Text, _>(&decision.actor)
    .bind::<diesel::sql_types::Text, _>(&decision.from_status)
    .bind::<diesel::sql_types::Text, _>(&decision.to_status)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(decision.reason.clone())
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Integer>, _>(decision.risk_score)
    .bind::<diesel::sql_types::Timestamptz, _>(decision.decided_at)
    .execute(conn)?;
    Ok(decision)
}

/// Decisions of one case, newest first. `branch` is the tenant filter.
///
/// Each `actor` subject is resolved to a display label of the same branch
/// (#3080); an unresolvable subject keeps `actor_name = None` and the UI shows
/// a neutral label.
pub fn list(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    case_id: Uuid,
) -> QueryResult<Vec<KycDecision>> {
    let rows: Vec<DecisionRow> = diesel::sql_query(format!(
        "SELECT {SELECT_COLUMNS} FROM identity_kyc_decisions \
         WHERE branch_id = $1 AND case_id = $2 ORDER BY decided_at ASC"
    ))
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Uuid, _>(case_id)
    .load(conn)?;
    let mut decisions: Vec<KycDecision> = rows.into_iter().map(KycDecision::from).collect();
    let mut cache: HashMap<String, Option<String>> = HashMap::new();
    for decision in decisions.iter_mut() {
        let raw = decision.actor.clone();
        let label = if let Some(cached) = cache.get(&raw).cloned() {
            cached
        } else {
            let resolved = actor::display_name(conn, branch, Some(&raw));
            cache.insert(raw, resolved.clone());
            resolved
        };
        decision.actor_name = label;
    }
    Ok(decisions)
}
