//! Persistence of live metric sources (#3216).
//!
//! The goals schema has no `source_config` column, so the descriptor and the
//! sync history live in `okr_activity_log.metadata` — the same mechanism the
//! import uses for `external_id` (`import_apply.rs`). Two activity types are
//! involved (`key_result_source_configured`, `key_result_source_synced`), and
//! the newest row of each wins. Nothing here runs a source; that is
//! `metric_source_run.rs`.

use super::activity::{insert_activity, ActivityContext, ActivityDraft, OkrActivityType};
use super::metric_source::{
    value_after_attempt, MetricSource, SourceError, SyncAttempt, SYNC_HISTORY_LIMIT,
};
use super::metric_source_run::validate_source_relations;
use super::*;
use diesel::sql_types::{Jsonb, Text, Timestamptz, Uuid as SqlUuid};

#[derive(Debug, QueryableByName)]
struct StoredMetadataRow {
    #[diesel(sql_type = Jsonb)]
    metadata: serde_json::Value,
}

#[derive(Debug, QueryableByName)]
struct StoredSyncRow {
    #[diesel(sql_type = Jsonb)]
    metadata: serde_json::Value,
    #[diesel(sql_type = Timestamptz)]
    created_at: DateTime<Utc>,
}

fn latest_metadata(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    key_result_id: Uuid,
    activity_type: &str,
) -> Result<Option<serde_json::Value>, GoalsError> {
    const SQL: &str = "SELECT metadata FROM okr_activity_log \
         WHERE org_id = $1 AND branch_id = $2 AND key_result_id = $3 AND activity_type = $4 \
         ORDER BY created_at DESC, id DESC LIMIT 1";
    diesel::sql_query(SQL)
        .bind::<SqlUuid, _>(org_id)
        .bind::<SqlUuid, _>(branch_id)
        .bind::<SqlUuid, _>(key_result_id)
        .bind::<Text, _>(activity_type)
        .get_result::<StoredMetadataRow>(conn)
        .optional()
        .map(|row| row.map(|row| row.metadata))
        .map_err(|error| GoalsError::Database(error.to_string()))
}

/// The descriptor currently attached to a key result, if any.
pub(crate) fn load_metric_source(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    key_result_id: Uuid,
) -> Result<Option<MetricSource>, GoalsError> {
    let metadata = latest_metadata(
        conn,
        org_id,
        branch_id,
        key_result_id,
        OkrActivityType::KeyResultSourceConfigured.as_str(),
    )?;
    let Some(metadata) = metadata else {
        return Ok(None);
    };
    match serde_json::from_value::<MetricSource>(metadata["source"].clone()) {
        Ok(source) => Ok(Some(source)),
        Err(error) => {
            log::warn!("key result {key_result_id} has an unreadable metric source: {error}");
            Ok(None)
        }
    }
}

/// Sync attempts, newest first, bounded by [`SYNC_HISTORY_LIMIT`].
pub(crate) fn load_sync_attempts(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    key_result_id: Uuid,
) -> Result<Vec<SyncAttempt>, GoalsError> {
    let sql = format!(
        "SELECT metadata, created_at FROM okr_activity_log \
         WHERE org_id = $1 AND branch_id = $2 AND key_result_id = $3 AND activity_type = $4 \
         ORDER BY created_at DESC, id DESC LIMIT {SYNC_HISTORY_LIMIT}"
    );
    let rows = diesel::sql_query(sql)
        .bind::<SqlUuid, _>(org_id)
        .bind::<SqlUuid, _>(branch_id)
        .bind::<SqlUuid, _>(key_result_id)
        .bind::<Text, _>(OkrActivityType::KeyResultSourceSynced.as_str())
        .load::<StoredSyncRow>(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))?;
    Ok(rows
        .into_iter()
        .map(|row| SyncAttempt {
            at: row.created_at,
            success: row.metadata["source_success"].as_bool().unwrap_or(false),
            value: row.metadata["source_value"].as_f64(),
            error: row.metadata["source_error"].as_str().map(str::to_string),
        })
        .collect())
}

/// Persist a descriptor change. Called inside the caller's transaction.
pub(crate) fn save_metric_source(
    conn: &mut PgConnection,
    context: ActivityContext,
    objective_id: Uuid,
    key_result_id: Uuid,
    source: &MetricSource,
) -> Result<(), GoalsError> {
    // Every relation the expression reads must exist and pass `sql_guard`
    // before the descriptor can be stored.
    validate_source_relations(conn, source)
        .map_err(|error| GoalsError::Validation(error.as_str().to_string()))?;
    insert_activity(
        conn,
        ActivityDraft::new(context, OkrActivityType::KeyResultSourceConfigured)
            .objective(objective_id)
            .key_result(key_result_id)
            .metadata(serde_json::json!({ "source": source })),
    )
}

/// Persist one sync attempt and move `current_value` only when it succeeded.
pub(crate) fn store_attempt(
    conn: &mut PgConnection,
    context: ActivityContext,
    key_result: &KeyResultRecord,
    result: &Result<f64, SourceError>,
) -> Result<(), GoalsError> {
    let previous = key_result.current_value.to_f64().unwrap_or(0.0);
    if let Ok(value) = result {
        let decimal = BigDecimal::try_from(*value).map_err(|error| {
            log::warn!("metric source value cannot be stored: {error}");
            GoalsError::Validation(SourceError::OutOfRange.as_str().to_string())
        })?;
        let input = KeyResultScoreInput::new(
            ScoringType::from_label(&key_result.scoring_type),
            key_result.start_value.to_f64().unwrap_or(0.0),
            key_result.target_value.to_f64().unwrap_or(0.0),
            *value,
            key_result.weight.to_f64().unwrap_or(1.0),
        );
        let status = key_result_status_for_input(&input).to_str().to_string();
        diesel::update(okr_key_results::table.find(key_result.id))
            .set((
                okr_key_results::current_value.eq(decimal),
                okr_key_results::status.eq(status),
                okr_key_results::updated_at.eq(Utc::now()),
            ))
            .execute(conn)
            .map_err(|error| GoalsError::Database(error.to_string()))?;
    }
    insert_activity(
        conn,
        ActivityDraft::new(context, OkrActivityType::KeyResultSourceSynced)
            .objective(key_result.objective_id)
            .key_result(key_result.id)
            .old_value(serde_json::json!({ "value": previous }))
            .new_value(serde_json::json!({ "value": value_after_attempt(previous, result) }))
            .metadata(serde_json::json!({
                "source_success": result.is_ok(),
                "source_value": result.as_ref().ok().copied(),
                "source_error": result.as_ref().err().map(|error| error.as_str()),
            })),
    )?;
    // #3248 — a successful sync is a value change like a check-in: recompute
    // the objective score/progress inside the same transaction.
    if result.is_ok() {
        let _ = super::recompute_objective(
            conn,
            &super::GradeContext {
                org_id: context.org_id,
                branch_id: context.branch_id,
                user_id: context.user_id,
                today: Utc::now().date_naive(),
            },
            key_result.objective_id,
        )?;
    }
    Ok(())
}
