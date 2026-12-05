//! The existing-goals summary the prompt receives (#3252).
//!
//! Suggestions are only useful if they do not repeat what the workspace
//! already tracks, so the endpoint reads a bounded slice of the caller's own
//! branch — never another tenant — and the prompt builder turns it into a few
//! lines. The reads are capped (`MAX_CONTEXT_OBJECTIVES`,
//! `MAX_CONTEXT_KEY_RESULTS`) because the summary is part of a token budget,
//! not a report.

use super::*;

/// Objectives and key results of the caller's branch that shape the prompt.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ExistingGoals {
    pub objectives: Vec<ExistingObjective>,
    pub key_results: Vec<ExistingKeyResult>,
}

/// One live objective, as the prompt sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExistingObjective {
    pub title: String,
    pub period: String,
    pub status: String,
}

/// One live key result, as the prompt sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct ExistingKeyResult {
    pub title: String,
    pub target: f64,
    pub unit: Option<String>,
}

/// Upper bound of objectives in the prompt.
pub(crate) const MAX_CONTEXT_OBJECTIVES: i64 = 40;
/// Upper bound of key results in the prompt.
pub(crate) const MAX_CONTEXT_KEY_RESULTS: i64 = 60;

/// Loads the branch-scoped summary. Archived rows are excluded: they are not
/// part of the live set, so suggesting their duplicate is legitimate.
pub(crate) fn load_existing(
    conn: &mut diesel::PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
) -> Result<ExistingGoals, GoalsError> {
    let objectives: Vec<ExistingObjective> = okr_objectives::table
        .filter(okr_objectives::org_id.eq(org_id))
        .filter(okr_objectives::branch_id.eq(branch_id))
        .filter(okr_objectives::archived_at.is_null())
        .order(okr_objectives::updated_at.desc())
        .limit(MAX_CONTEXT_OBJECTIVES)
        .select((
            okr_objectives::title,
            okr_objectives::period,
            okr_objectives::status,
        ))
        .load::<(String, String, String)>(conn)?
        .into_iter()
        .map(|(title, period, status)| ExistingObjective {
            title,
            period,
            status,
        })
        .collect();

    let key_results: Vec<ExistingKeyResult> = okr_key_results::table
        .filter(okr_key_results::org_id.eq(org_id))
        .filter(okr_key_results::branch_id.eq(branch_id))
        .order(okr_key_results::updated_at.desc())
        .limit(MAX_CONTEXT_KEY_RESULTS)
        .select((
            okr_key_results::title,
            okr_key_results::target_value,
            okr_key_results::unit,
        ))
        .load::<(String, BigDecimal, Option<String>)>(conn)?
        .into_iter()
        .map(|(title, target, unit)| ExistingKeyResult {
            title,
            target: target.to_f64().unwrap_or(0.0),
            unit,
        })
        .collect();

    Ok(ExistingGoals {
        objectives,
        key_results,
    })
}
