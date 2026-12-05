//! Snapshot loading for the goals import (#3214).
//!
//! Before planning, the import needs to know what already exists: objectives in
//! the imported periods (or with a previously imported external id), their key
//! results, and the `users` row behind each owner reference. Read-only, so it
//! runs unchanged for a dry run.

use super::import_model::{CheckInMatch, KeyResultMatch, ObjectiveMatch};
use super::*;
use diesel::sql_types::{Array, Nullable, Text, Uuid as SqlUuid};
use std::collections::HashMap;

#[derive(Debug, Clone, Default)]
pub(crate) struct ExistingGoals {
    pub objectives: Vec<ObjectiveMatch>,
}

#[derive(Debug, QueryableByName)]
struct ImportedEntityRow {
    #[diesel(sql_type = SqlUuid)]
    entity_id: Uuid,
    #[diesel(sql_type = Nullable<Text>)]
    external_id: Option<String>,
}

#[derive(Debug, QueryableByName)]
struct UserIdentityRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = Nullable<Text>)]
    email: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    username: Option<String>,
}

fn number(value: &BigDecimal) -> f64 {
    value.to_f64().unwrap_or(0.0)
}

fn imported_external_ids(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    entity_column: &str,
) -> Result<HashMap<Uuid, String>, GoalsError> {
    let sql = format!(
        "SELECT {entity_column} AS entity_id, metadata->>'external_id' AS external_id \
         FROM okr_activity_log \
         WHERE org_id = $1 AND branch_id = $2 AND {entity_column} IS NOT NULL \
           AND metadata ? 'import_batch' AND metadata->>'external_id' IS NOT NULL"
    );
    let rows = diesel::sql_query(sql)
        .bind::<SqlUuid, _>(org_id)
        .bind::<SqlUuid, _>(branch_id)
        .load::<ImportedEntityRow>(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))?;
    Ok(rows
        .into_iter()
        .filter_map(|row| {
            row.external_id
                .map(|external_id| (row.entity_id, external_id))
        })
        .collect())
}

/// Load every stored objective that could match the document: same org/branch
/// and either one of the imported periods or a previously imported external id.
pub(crate) fn load_existing(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    periods: &[String],
) -> Result<ExistingGoals, GoalsError> {
    let objective_externals = imported_external_ids(conn, org_id, branch_id, "objective_id")?;
    let external_ids: Vec<Uuid> = objective_externals.keys().copied().collect();

    let mut query = okr_objectives::table
        .filter(okr_objectives::org_id.eq(org_id))
        .filter(okr_objectives::branch_id.eq(branch_id))
        .into_boxed();
    if !periods.is_empty() && !external_ids.is_empty() {
        query = query.filter(
            okr_objectives::period
                .eq_any(periods.to_vec())
                .or(okr_objectives::id.eq_any(external_ids)),
        );
    } else if !periods.is_empty() {
        query = query.filter(okr_objectives::period.eq_any(periods.to_vec()));
    } else if !external_ids.is_empty() {
        query = query.filter(okr_objectives::id.eq_any(external_ids));
    }
    let records = query
        .load::<ObjectiveRecord>(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))?;
    let objective_ids: Vec<Uuid> = records.iter().map(|record| record.id).collect();

    let key_result_externals = imported_external_ids(conn, org_id, branch_id, "key_result_id")?;
    let key_result_records = if objective_ids.is_empty() {
        Vec::new()
    } else {
        okr_key_results::table
            .filter(okr_key_results::org_id.eq(org_id))
            .filter(okr_key_results::branch_id.eq(branch_id))
            .filter(okr_key_results::objective_id.eq_any(&objective_ids))
            .load::<KeyResultRecord>(conn)
            .map_err(|error| GoalsError::Database(error.to_string()))?
    };
    let mut key_results: HashMap<Uuid, Vec<KeyResultMatch>> = HashMap::new();
    // #3255 — one query for every stored check-in of the page, so history
    // import can tell an already-applied row from a new one.
    let key_result_ids: Vec<Uuid> = key_result_records.iter().map(|record| record.id).collect();
    let mut check_ins: HashMap<Uuid, Vec<CheckInMatch>> = HashMap::new();
    if !key_result_ids.is_empty() {
        let rows = okr_checkins::table
            .filter(okr_checkins::org_id.eq(org_id))
            .filter(okr_checkins::branch_id.eq(branch_id))
            .filter(okr_checkins::key_result_id.eq_any(&key_result_ids))
            .select((
                okr_checkins::key_result_id,
                okr_checkins::new_value,
                okr_checkins::created_at,
            ))
            .load::<(Uuid, BigDecimal, DateTime<Utc>)>(conn)
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        for (key_result_id, new_value, created_at) in rows {
            check_ins
                .entry(key_result_id)
                .or_default()
                .push(CheckInMatch {
                    new_value: number(&new_value),
                    created_at,
                });
        }
    }
    for record in key_result_records {
        key_results
            .entry(record.objective_id)
            .or_default()
            .push(KeyResultMatch {
                external_id: key_result_externals.get(&record.id).cloned(),
                check_ins: check_ins.remove(&record.id).unwrap_or_default(),
                id: record.id,
                title: record.title,
                description: record.description,
                metric_type: record.metric_type,
                start_value: number(&record.start_value),
                target_value: number(&record.target_value),
                current_value: number(&record.current_value),
                unit: record.unit,
                weight: number(&record.weight),
                due_date: record.due_date,
                status: record.status,
                scoring_type: record.scoring_type,
            });
    }

    // #3255 — the stored manual grading decision, so re-importing the same
    // export does not plan the same override again.
    let grades = load_grades(conn, org_id, branch_id, &objective_ids)?;

    let objectives = records
        .into_iter()
        .map(|record| {
            let grade = grades.get(&(record.id, record.period.clone()));
            ObjectiveMatch {
                external_id: objective_externals.get(&record.id).cloned(),
                id: record.id,
                title: record.title,
                description: record.description,
                period: record.period,
                owner_id: record.owner_id,
                parent_id: record.parent_id,
                visibility: record.visibility,
                weight: number(&record.weight),
                score_override: grade.and_then(GradeRecord::score_override),
                status_override: grade.and_then(|grade| grade.status_override.clone()),
                key_results: key_results.remove(&record.id).unwrap_or_default(),
            }
        })
        .collect();
    Ok(ExistingGoals { objectives })
}

/// Resolve every owner reference (email or username) to a `users` id. Names
/// that do not resolve are simply absent from the map, which the planner turns
/// into a per-row error.
pub(crate) fn resolve_owners(
    conn: &mut PgConnection,
    requested: &[String],
) -> Result<HashMap<String, Uuid>, GoalsError> {
    if requested.is_empty() {
        return Ok(HashMap::new());
    }
    let names: Vec<String> = requested
        .iter()
        .map(|name| super::import_parse::normalise_key_text(name))
        .collect();
    let rows = diesel::sql_query(
        "SELECT id, lower(email) AS email, lower(username) AS username FROM users \
         WHERE lower(email) = ANY($1) OR lower(username) = ANY($1)",
    )
    .bind::<Array<Text>, _>(names)
    .load::<UserIdentityRow>(conn)
    .map_err(|error| GoalsError::Database(error.to_string()))?;
    let mut owners = HashMap::new();
    for row in rows {
        if let Some(email) = row.email.filter(|email| !email.is_empty()) {
            owners.insert(email, row.id);
        }
        if let Some(username) = row.username.filter(|username| !username.is_empty()) {
            owners.insert(username, row.id);
        }
    }
    Ok(owners)
}
