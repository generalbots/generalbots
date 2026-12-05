//! Storage of the period registry, the carry flags and the rollover links
//! (#3250).
//!
//! The three tables are additive (`6.9.26-okr-periods`) and are read/written
//! with raw SQL so this feature owns its storage without adding a `table!`
//! outside `botschema` (#1497). The typed Diesel DSL is used everywhere the
//! existing `okr_*` tables are involved.

use chrono::NaiveDate;
use diesel::sql_types::{Array, Date, Nullable, Text, Uuid as SqlUuid};
use std::collections::HashMap;

use super::*;

const PERIOD_COLUMNS: &str = "period_key::text AS period_key, label::text AS label, \
     source::text AS source, rule::text AS rule, start_date, end_date, \
     timezone::text AS timezone";

/// One `okr_periods` row, resolved.
#[derive(Debug, Clone, QueryableByName)]
pub(crate) struct PeriodRow {
    #[diesel(sql_type = Text)]
    pub(crate) period_key: String,
    #[diesel(sql_type = Text)]
    pub(crate) label: String,
    #[diesel(sql_type = Text)]
    pub(crate) source: String,
    #[diesel(sql_type = Nullable<Text>)]
    pub(crate) rule: Option<String>,
    #[diesel(sql_type = Date)]
    pub(crate) start_date: NaiveDate,
    #[diesel(sql_type = Date)]
    pub(crate) end_date: NaiveDate,
    #[diesel(sql_type = Text)]
    pub(crate) timezone: String,
}

/// A validated row to insert.
#[derive(Debug, Clone)]
pub(crate) struct NewPeriod {
    pub(crate) key: String,
    pub(crate) label: String,
    pub(crate) source: String,
    pub(crate) rule: Option<String>,
    pub(crate) start_date: NaiveDate,
    pub(crate) end_date: NaiveDate,
    pub(crate) timezone: String,
}

/// Every registered period of one workspace.
pub(crate) fn load_periods(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
) -> Result<Vec<PeriodRow>, GoalsError> {
    diesel::sql_query(format!(
        "SELECT {PERIOD_COLUMNS} FROM okr_periods \
          WHERE org_id = $1 AND branch_id = $2 \
          ORDER BY start_date ASC, period_key ASC"
    ))
    .bind::<SqlUuid, _>(org_id)
    .bind::<SqlUuid, _>(branch_id)
    .load::<PeriodRow>(conn)
    .map_err(|error| GoalsError::Database(error.to_string()))
}

/// One registered period by key (case-insensitive, matching the resolver).
pub(crate) fn period_by_key(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    key: &str,
) -> Result<Option<PeriodRow>, GoalsError> {
    diesel::sql_query(format!(
        "SELECT {PERIOD_COLUMNS} FROM okr_periods \
          WHERE org_id = $1 AND branch_id = $2 AND lower(period_key) = lower($3)"
    ))
    .bind::<SqlUuid, _>(org_id)
    .bind::<SqlUuid, _>(branch_id)
    .bind::<Text, _>(key.trim())
    .get_result::<PeriodRow>(conn)
    .optional()
    .map_err(|error| GoalsError::Database(error.to_string()))
}

/// Insert a registry row. The caller already validated it; the unique
/// constraint is the second line for a concurrent define.
pub(crate) fn insert_period(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    row: &NewPeriod,
    created_by: Option<Uuid>,
) -> Result<(), GoalsError> {
    diesel::sql_query(
        "INSERT INTO okr_periods \
            (id, org_id, branch_id, period_key, label, source, rule, \
             start_date, end_date, timezone, created_by) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
    )
    .bind::<SqlUuid, _>(Uuid::new_v4())
    .bind::<SqlUuid, _>(org_id)
    .bind::<SqlUuid, _>(branch_id)
    .bind::<Text, _>(row.key.clone())
    .bind::<Text, _>(row.label.clone())
    .bind::<Text, _>(row.source.clone())
    .bind::<Nullable<Text>, _>(row.rule.clone())
    .bind::<Date, _>(row.start_date)
    .bind::<Date, _>(row.end_date)
    .bind::<Text, _>(row.timezone.clone())
    .bind::<Nullable<SqlUuid>, _>(created_by)
    .execute(conn)
    .map(|_| ())
    .map_err(|error| GoalsError::Database(error.to_string()))
}

/// Edit the mutable fields of a registered period. `period_key` is never in the
/// statement, which is the storage half of key immutability.
pub(crate) fn update_period(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    key: &str,
    label: &str,
    start_date: NaiveDate,
    end_date: NaiveDate,
    timezone: &str,
) -> Result<usize, GoalsError> {
    diesel::sql_query(
        "UPDATE okr_periods \
            SET label = $4, start_date = $5, end_date = $6, timezone = $7, \
                updated_at = NOW() \
          WHERE org_id = $1 AND branch_id = $2 AND lower(period_key) = lower($3)",
    )
    .bind::<SqlUuid, _>(org_id)
    .bind::<SqlUuid, _>(branch_id)
    .bind::<Text, _>(key)
    .bind::<Text, _>(label)
    .bind::<Date, _>(start_date)
    .bind::<Date, _>(end_date)
    .bind::<Text, _>(timezone)
    .execute(conn)
    .map_err(|error| GoalsError::Database(error.to_string()))
}

/// Every registered period that could collide with `[start, end]`, excluding
/// the row being edited.
pub(crate) fn overlapping_keys(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    start: NaiveDate,
    end: NaiveDate,
    exclude: Option<&str>,
) -> Result<Vec<(String, NaiveDate, NaiveDate)>, GoalsError> {
    let rows = diesel::sql_query(
        "SELECT period_key::text AS period_key, start_date, end_date FROM okr_periods \
          WHERE org_id = $1 AND branch_id = $2 \
            AND start_date <= $4 AND end_date >= $3 \
            AND ($5::text IS NULL OR lower(period_key) <> lower($5))",
    )
    .bind::<SqlUuid, _>(org_id)
    .bind::<SqlUuid, _>(branch_id)
    .bind::<Date, _>(start)
    .bind::<Date, _>(end)
    .bind::<Nullable<Text>, _>(exclude)
    .load::<OverlapRow>(conn)
    .map_err(|error| GoalsError::Database(error.to_string()))?;
    Ok(rows
        .into_iter()
        .map(|row| (row.period_key, row.start_date, row.end_date))
        .collect())
}

#[derive(Debug, QueryableByName)]
struct OverlapRow {
    #[diesel(sql_type = Text)]
    period_key: String,
    #[diesel(sql_type = Date)]
    start_date: NaiveDate,
    #[diesel(sql_type = Date)]
    end_date: NaiveDate,
}

/// Carry flag of every objective in `objective_ids` (absent row means `false`).
pub(crate) fn carry_flags(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    objective_ids: &[Uuid],
) -> Result<HashMap<Uuid, bool>, GoalsError> {
    if objective_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows = diesel::sql_query(
        "SELECT objective_id, carry_over FROM okr_objective_carry \
          WHERE org_id = $1 AND branch_id = $2 AND objective_id = ANY($3)",
    )
    .bind::<SqlUuid, _>(org_id)
    .bind::<SqlUuid, _>(branch_id)
    .bind::<Array<SqlUuid>, _>(objective_ids.to_vec())
    .load::<CarryRow>(conn)
    .map_err(|error| GoalsError::Database(error.to_string()))?;
    Ok(rows
        .into_iter()
        .map(|row| (row.objective_id, row.carry_over))
        .collect())
}

#[derive(Debug, QueryableByName)]
struct CarryRow {
    #[diesel(sql_type = SqlUuid)]
    objective_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    carry_over: bool,
}

/// A one-column projection: `carry_over` is filtered in SQL, so the row type
/// must not require it (Diesel maps by the columns the query returned).
#[derive(Debug, QueryableByName)]
struct CarriedIdRow {
    #[diesel(sql_type = SqlUuid)]
    objective_id: Uuid,
}

/// Every objective of the workspace that opted into a rollover.
pub(crate) fn carried_objective_ids(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
) -> Result<Vec<Uuid>, GoalsError> {
    let rows = diesel::sql_query(
        "SELECT objective_id FROM okr_objective_carry \
          WHERE org_id = $1 AND branch_id = $2 AND carry_over = TRUE \
          ORDER BY objective_id ASC",
    )
    .bind::<SqlUuid, _>(org_id)
    .bind::<SqlUuid, _>(branch_id)
    .load::<CarriedIdRow>(conn)
    .map_err(|error| GoalsError::Database(error.to_string()))?;
    Ok(rows.into_iter().map(|row| row.objective_id).collect())
}

/// Set the opt-in flag of the given objectives. Returns the number of rows the
/// statement touched (only objectives that exist in the workspace).
pub(crate) fn set_carry(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    objective_ids: &[Uuid],
    carry_over: bool,
    actor: Option<Uuid>,
) -> Result<usize, GoalsError> {
    if objective_ids.is_empty() {
        return Ok(0);
    }
    diesel::sql_query(
        "INSERT INTO okr_objective_carry \
            (objective_id, org_id, branch_id, carry_over, updated_by, updated_at) \
         SELECT id, $1, $2, $4, $5, NOW() FROM okr_objectives \
          WHERE id = ANY($3) AND org_id = $1 AND branch_id = $2 \
         ON CONFLICT (objective_id) DO UPDATE \
            SET carry_over = EXCLUDED.carry_over, \
                updated_by = EXCLUDED.updated_by, \
                updated_at = NOW()",
    )
    .bind::<SqlUuid, _>(org_id)
    .bind::<SqlUuid, _>(branch_id)
    .bind::<Array<SqlUuid>, _>(objective_ids.to_vec())
    .bind::<diesel::sql_types::Bool, _>(carry_over)
    .bind::<Nullable<SqlUuid>, _>(actor)
    .execute(conn)
    .map_err(|error| GoalsError::Database(error.to_string()))
}

#[derive(Debug, QueryableByName)]
struct RollLinkRow {
    #[diesel(sql_type = SqlUuid)]
    source_objective_id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    target_objective_id: Uuid,
}

/// The links already written for one target period.
pub(crate) fn existing_roll_links(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    to_period: &str,
) -> Result<HashMap<Uuid, Uuid>, GoalsError> {
    let rows = diesel::sql_query(
        "SELECT source_objective_id, target_objective_id FROM okr_period_rolls \
          WHERE org_id = $1 AND branch_id = $2 AND to_period = $3",
    )
    .bind::<SqlUuid, _>(org_id)
    .bind::<SqlUuid, _>(branch_id)
    .bind::<Text, _>(to_period)
    .load::<RollLinkRow>(conn)
    .map_err(|error| GoalsError::Database(error.to_string()))?;
    Ok(rows
        .into_iter()
        .map(|row| (row.source_objective_id, row.target_objective_id))
        .collect())
}

/// Record one carried objective. `false` means the link already existed (the
/// concurrent/idempotent case) and nothing was written.
pub(crate) fn insert_roll_link(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    source_objective_id: Uuid,
    target_objective_id: Uuid,
    from_period: &str,
    to_period: &str,
    actor: Option<Uuid>,
) -> Result<bool, GoalsError> {
    diesel::sql_query(
        "INSERT INTO okr_period_rolls \
            (id, org_id, branch_id, source_objective_id, target_objective_id, \
             from_period, to_period, rolled_by) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8) \
         ON CONFLICT (source_objective_id, to_period) DO NOTHING",
    )
    .bind::<SqlUuid, _>(Uuid::new_v4())
    .bind::<SqlUuid, _>(org_id)
    .bind::<SqlUuid, _>(branch_id)
    .bind::<SqlUuid, _>(source_objective_id)
    .bind::<SqlUuid, _>(target_objective_id)
    .bind::<Text, _>(from_period)
    .bind::<Text, _>(to_period)
    .bind::<Nullable<SqlUuid>, _>(actor)
    .execute(conn)
    .map(|affected| affected > 0)
    .map_err(|error| GoalsError::Database(error.to_string()))
}
