//! Undo of a committed goals import (#3214).
//!
//! The batch entry in `okr_activity_log` is the undo token: its metadata lists
//! the objectives and key results the batch created. Undo deletes exactly those
//! objectives (key results and check-ins cascade) and records what it removed,
//! so an old token can never touch an objective it did not create.

use super::activity::{insert_activity, ActivityContext, ActivityDraft, OkrActivityType};
use super::import_plan::undo_targets;
use super::import_types::UndoReport;
use super::*;
use crate::schema::okr_activity_log;

fn recorded_ids(metadata: &serde_json::Value, key: &str) -> Vec<Uuid> {
    metadata
        .get(key)
        .and_then(|value| value.as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().and_then(|raw| Uuid::parse_str(raw).ok()))
                .collect()
        })
        .unwrap_or_default()
}

/// Delete only the objectives this batch created (key results and check-ins
/// cascade). A row edited by hand after the import is not in the batch's
/// created list, so it survives; a batch may also be undone twice, which
/// simply reports every id as missing.
pub(crate) fn undo_batch(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    undo_token: Uuid,
    caller_id: Uuid,
    is_admin: bool,
) -> Result<UndoReport, GoalsError> {
    // The undo token is the batch id written into the activity metadata, not
    // the activity row's own primary key: `apply_plan` mints a separate row id
    // (`build_activity_record`) so the commit response can carry a stable
    // token that is independent of the audit row. Query the metadata field
    // instead of `find(id)`, which always missed.
    let record = okr_activity_log::table
        .filter(okr_activity_log::org_id.eq(org_id))
        .filter(okr_activity_log::branch_id.eq(branch_id))
        .filter(okr_activity_log::activity_type.eq(OkrActivityType::GoalsImported.as_str()))
        .filter(
            diesel::dsl::sql::<diesel::sql_types::Nullable<diesel::sql_types::Text>>(
                "metadata ->> 'batch_id'",
            )
            .eq(undo_token.to_string()),
        )
        .first::<super::activity::ActivityRecord>(conn)
        .optional()?
        .ok_or_else(|| GoalsError::NotFound("Import batch not found".to_string()))?;
    if record.activity_type != OkrActivityType::GoalsImported.as_str() {
        return Err(GoalsError::Validation(
            "the undo token does not belong to a committed import".to_string(),
        ));
    }
    if !is_admin && record.user_id != caller_id {
        return Err(GoalsError::Forbidden(
            "only the importer or an admin can undo an import".to_string(),
        ));
    }
    let created = recorded_ids(&record.metadata, "created_objectives");
    let present: Vec<Uuid> = if created.is_empty() {
        Vec::new()
    } else {
        okr_objectives::table
            .filter(okr_objectives::org_id.eq(org_id))
            .filter(okr_objectives::branch_id.eq(branch_id))
            .filter(okr_objectives::id.eq_any(&created))
            .select(okr_objectives::id)
            .load::<Uuid>(conn)?
    };
    let targets = undo_targets(&created, &present);
    let key_result_ids: Vec<Uuid> = if targets.is_empty() {
        Vec::new()
    } else {
        okr_key_results::table
            .filter(okr_key_results::org_id.eq(org_id))
            .filter(okr_key_results::branch_id.eq(branch_id))
            .filter(okr_key_results::objective_id.eq_any(&targets))
            .select(okr_key_results::id)
            .load::<Uuid>(conn)?
    };
    // A batch may also add key results to an objective that already existed;
    // those are recorded separately and removed here, because no objective
    // delete cascades into them.
    let recorded_key_results = recorded_ids(&record.metadata, "created_key_results");
    let detached: Vec<Uuid> = if recorded_key_results.is_empty() {
        Vec::new()
    } else {
        okr_key_results::table
            .filter(okr_key_results::org_id.eq(org_id))
            .filter(okr_key_results::branch_id.eq(branch_id))
            .filter(okr_key_results::id.eq_any(&recorded_key_results))
            .filter(okr_key_results::objective_id.ne_all(targets.clone()))
            .select(okr_key_results::id)
            .load::<Uuid>(conn)?
    };
    let mut counted_key_results = key_result_ids.clone();
    counted_key_results.extend(detached.iter().copied());
    let check_in_count: i64 = if counted_key_results.is_empty() {
        0
    } else {
        okr_checkins::table
            .filter(okr_checkins::org_id.eq(org_id))
            .filter(okr_checkins::branch_id.eq(branch_id))
            .filter(okr_checkins::key_result_id.eq_any(&counted_key_results))
            .count()
            .get_result(conn)?
    };
    let deleted_objectives = if targets.is_empty() {
        0
    } else {
        diesel::delete(
            okr_objectives::table
                .filter(okr_objectives::org_id.eq(org_id))
                .filter(okr_objectives::branch_id.eq(branch_id))
                .filter(okr_objectives::id.eq_any(&targets)),
        )
        .execute(conn)?
    };
    let deleted_detached = if detached.is_empty() {
        0
    } else {
        diesel::delete(
            okr_key_results::table
                .filter(okr_key_results::org_id.eq(org_id))
                .filter(okr_key_results::branch_id.eq(branch_id))
                .filter(okr_key_results::id.eq_any(&detached)),
        )
        .execute(conn)?
    };
    let deleted_key_results = key_result_ids.len() + deleted_detached;
    let missing_objectives: Vec<Uuid> = created
        .iter()
        .copied()
        .filter(|id| !present.contains(id))
        .collect();
    let context = ActivityContext::new(
        record.org_id,
        record.bot_id,
        branch_id,
        caller_id,
    );
    insert_activity(
        conn,
        ActivityDraft::new(context, OkrActivityType::GoalsImportUndone).metadata(
            serde_json::json!({
                "batch_id": undo_token,
                "deleted_objectives": deleted_objectives,
                "deleted_key_results": deleted_key_results,
                "deleted_check_ins": check_in_count,
                "missing_objectives": missing_objectives,
            }),
        ),
    )?;
    Ok(UndoReport {
        batch_id: undo_token,
        deleted_objectives,
        deleted_key_results,
        deleted_check_ins: check_in_count as usize,
        missing_objectives,
    })
}
