//! Database half of the goals import (#3214): write the planned rows in one
//! transaction and record the batch entry whose id is the undo token.
//!
//! `external_id` is not a column: the goals schema has none, and adding one
//! would be a migration plus a `botschema` change (Diesel ownership rule). The
//! import records the mapping in each `okr_activity_log` row it writes
//! (`metadata.external_id`); `import_state.rs` learns it back.

use super::activity::{
    insert_activity, key_result_activity_value, objective_activity_value, ActivityContext,
    ActivityDraft, OkrActivityType,
};
use super::import_model::{
    ImportWrite, ResolvedCheckIn, ResolvedGrade, ResolvedKeyResult, ResolvedObjective,
};
use super::import_plan::ImportPlan;
use super::*;

/// What a committed import produced. The batch id doubles as the undo token.
#[derive(Debug, Clone)]
pub(crate) struct AppliedBatch {
    pub batch_id: Uuid,
    pub created_objectives: Vec<Uuid>,
    pub created_key_results: Vec<Uuid>,
    pub created_check_ins: Vec<Uuid>,
    pub updated_objectives: Vec<Uuid>,
    pub updated_key_results: Vec<Uuid>,
}

fn decimal(value: f64) -> BigDecimal {
    BigDecimal::try_from(value).unwrap_or_else(|_| BigDecimal::from(0))
}

fn insert_objective(
    conn: &mut PgConnection,
    objective: &ResolvedObjective,
    context: ActivityContext,
    batch_id: Uuid,
    parent_id: Option<Uuid>,
    now: DateTime<Utc>,
) -> Result<(), GoalsError> {
    let record = ObjectiveRecord {
        id: objective.id,
        org_id: context.org_id,
        bot_id: context.bot_id,
        owner_id: objective.owner_id,
        parent_id,
        title: objective.title.clone(),
        description: objective.description.clone(),
        period: objective.period.clone(),
        period_start: objective.period_start,
        period_end: objective.period_end,
        status: objective.status.clone(),
        progress: BigDecimal::from(0),
        visibility: objective.visibility.clone(),
        weight: decimal(objective.weight),
        tags: Vec::new(),
        created_at: now,
        updated_at: now,
        branch_id: context.branch_id,
        // An imported objective is always live; an existing archived row is
        // updated by explicit columns below and keeps its archive timestamp.
        archived_at: None,
        // #3251 — a CSV row carries no hierarchy, so it lands at the same
        // owner-based level every pre-hierarchy objective had.
        level: "individual".to_string(),
        department_id: None,
        team_id: None,
    };
    diesel::insert_into(okr_objectives::table)
        .values(&record)
        .execute(conn)?;
    insert_activity(
        conn,
        ActivityDraft::new(context, OkrActivityType::ObjectiveCreated)
            .objective(record.id)
            .new_value(objective_activity_value(&record))
            .metadata(serde_json::json!({
                "title": record.title,
                "external_id": objective.external_id,
                "import_batch": batch_id,
            })),
    )
}

fn update_objective(
    conn: &mut PgConnection,
    objective: &ResolvedObjective,
    context: ActivityContext,
    batch_id: Uuid,
) -> Result<(), GoalsError> {
    let before = okr_objectives::table
        .find(objective.id)
        .filter(okr_objectives::org_id.eq(context.org_id))
        .filter(okr_objectives::branch_id.eq(context.branch_id))
        .first::<ObjectiveRecord>(conn)
        .optional()?
        .ok_or_else(|| GoalsError::NotFound("Objective not found".to_string()))?;
    diesel::update(okr_objectives::table.find(objective.id))
        .set((
            okr_objectives::title.eq(&objective.title),
            okr_objectives::description.eq(objective.description.clone()),
            okr_objectives::period.eq(&objective.period),
            okr_objectives::period_start.eq(objective.period_start),
            okr_objectives::period_end.eq(objective.period_end),
            okr_objectives::owner_id.eq(objective.owner_id),
            okr_objectives::parent_id.eq(objective.parent_id),
            okr_objectives::status.eq(&objective.status),
            okr_objectives::visibility.eq(&objective.visibility),
            okr_objectives::weight.eq(decimal(objective.weight)),
            okr_objectives::updated_at.eq(Utc::now()),
        ))
        .execute(conn)?;
    insert_activity(
        conn,
        ActivityDraft::new(context, OkrActivityType::ObjectiveUpdated)
            .objective(objective.id)
            .old_value(objective_activity_value(&before))
            .metadata(serde_json::json!({
                "title": objective.title,
                "external_id": objective.external_id,
                "import_batch": batch_id,
            })),
    )
}

fn insert_key_result(
    conn: &mut PgConnection,
    key_result: &ResolvedKeyResult,
    context: ActivityContext,
    batch_id: Uuid,
    now: DateTime<Utc>,
) -> Result<(), GoalsError> {
    let record = KeyResultRecord {
        id: key_result.id,
        org_id: context.org_id,
        bot_id: context.bot_id,
        objective_id: key_result.objective_id,
        owner_id: context.user_id,
        title: key_result.title.clone(),
        description: key_result.description.clone(),
        metric_type: key_result.metric_type.clone(),
        start_value: decimal(key_result.start_value),
        target_value: decimal(key_result.target_value),
        current_value: decimal(key_result.current_value),
        unit: key_result.unit.clone(),
        weight: decimal(key_result.weight),
        status: key_result.status.clone(),
        due_date: key_result.due_date,
        scoring_type: key_result.scoring_type.clone(),
        created_at: now,
        updated_at: now,
        branch_id: context.branch_id,
    };
    diesel::insert_into(okr_key_results::table)
        .values(&record)
        .execute(conn)?;
    insert_activity(
        conn,
        ActivityDraft::new(context, OkrActivityType::KeyResultCreated)
            .objective(record.objective_id)
            .key_result(record.id)
            .new_value(key_result_activity_value(&record))
            .metadata(serde_json::json!({
                "title": record.title,
                "external_id": key_result.external_id,
                "import_batch": batch_id,
            })),
    )
}

fn update_key_result(
    conn: &mut PgConnection,
    key_result: &ResolvedKeyResult,
    context: ActivityContext,
    batch_id: Uuid,
) -> Result<(), GoalsError> {
    let before = okr_key_results::table
        .find(key_result.id)
        .filter(okr_key_results::org_id.eq(context.org_id))
        .filter(okr_key_results::branch_id.eq(context.branch_id))
        .first::<KeyResultRecord>(conn)
        .optional()?
        .ok_or_else(|| GoalsError::NotFound("Key result not found".to_string()))?;
    diesel::update(okr_key_results::table.find(key_result.id))
        .set((
            okr_key_results::title.eq(&key_result.title),
            okr_key_results::description.eq(key_result.description.clone()),
            okr_key_results::metric_type.eq(&key_result.metric_type),
            okr_key_results::start_value.eq(decimal(key_result.start_value)),
            okr_key_results::target_value.eq(decimal(key_result.target_value)),
            okr_key_results::current_value.eq(decimal(key_result.current_value)),
            okr_key_results::unit.eq(key_result.unit.clone()),
            okr_key_results::weight.eq(decimal(key_result.weight)),
            okr_key_results::status.eq(&key_result.status),
            okr_key_results::scoring_type.eq(&key_result.scoring_type),
            okr_key_results::due_date.eq(key_result.due_date),
            okr_key_results::updated_at.eq(Utc::now()),
        ))
        .execute(conn)?;
    insert_activity(
        conn,
        ActivityDraft::new(context, OkrActivityType::KeyResultUpdated)
            .objective(before.objective_id)
            .key_result(key_result.id)
            .old_value(key_result_activity_value(&before))
            .metadata(serde_json::json!({
                "title": key_result.title,
                "external_id": key_result.external_id,
                "import_batch": batch_id,
            })),
    )
}

fn insert_check_in(
    conn: &mut PgConnection,
    check_in: &ResolvedCheckIn,
    context: ActivityContext,
    batch_id: Uuid,
) -> Result<(), GoalsError> {
    let record = CheckInRecord {
        id: check_in.id,
        org_id: context.org_id,
        bot_id: context.bot_id,
        key_result_id: check_in.key_result_id,
        user_id: context.user_id,
        previous_value: check_in.previous_value.map(decimal),
        new_value: decimal(check_in.new_value),
        note: check_in.note.clone(),
        confidence: check_in.confidence.clone(),
        blockers: check_in.blockers.clone(),
        source: check_in.source.clone(),
        created_at: check_in.created_at,
        branch_id: context.branch_id,
        commitment_revision: 0,
    };
    diesel::insert_into(okr_checkins::table)
        .values(&record)
        .execute(conn)?;
    insert_activity(
        conn,
        ActivityDraft::new(context, OkrActivityType::CheckInRecorded)
            .objective(check_in.objective_id)
            .key_result(check_in.key_result_id)
            .new_value(serde_json::json!({ "value": check_in.new_value.to_string() }))
            .metadata(serde_json::json!({ "import_batch": batch_id })),
    )
}

/// Restore a manual grading decision carried by an export (#3255). The row is
/// upserted, so re-importing the same file changes nothing.
fn insert_grade(
    conn: &mut PgConnection,
    grade: &ResolvedGrade,
    context: ActivityContext,
    now: DateTime<Utc>,
) -> Result<(), GoalsError> {
    let record = GradeRecord {
        objective_id: grade.objective_id,
        period: grade.period.clone(),
        org_id: context.org_id,
        bot_id: context.bot_id,
        branch_id: context.branch_id,
        score_override: grade.score_override.map(decimal),
        override_reason: Some("imported".to_string()),
        override_by: Some(context.user_id),
        override_at: Some(now),
        status_override: grade.status_override.clone(),
        status_reason: Some("imported".to_string()),
        status_by: Some(context.user_id),
        status_at: Some(now),
        pinned_grade: None,
        pinned_at: None,
        created_at: now,
        updated_at: now,
    };
    save_grade(conn, &record)
}

/// Write the plan in one transaction: objectives first (without parents, so a
/// parent that comes later in the file still resolves), then alignment edges,
/// then key results and their initial check-ins, then the batch entry whose id
/// is the undo token.
pub(crate) fn apply_plan(
    conn: &mut PgConnection,
    plan: &ImportPlan,
    context: ActivityContext,
) -> Result<AppliedBatch, GoalsError> {
    let batch_id = Uuid::new_v4();
    let now = Utc::now();
    let mut batch = AppliedBatch {
        batch_id,
        created_objectives: Vec::new(),
        created_key_results: Vec::new(),
        created_check_ins: Vec::new(),
        updated_objectives: Vec::new(),
        updated_key_results: Vec::new(),
    };

    for write in &plan.writes {
        if let ImportWrite::CreateObjective(objective) = write {
            insert_objective(conn, objective, context, batch_id, None, now)?;
            batch.created_objectives.push(objective.id);
        }
    }
    for write in &plan.writes {
        if let ImportWrite::CreateObjective(objective) = write {
            if let Some(parent_id) = objective.parent_id {
                diesel::update(okr_objectives::table.find(objective.id))
                    .set(okr_objectives::parent_id.eq(Some(parent_id)))
                    .execute(conn)?;
            }
        }
    }
    for write in &plan.writes {
        match write {
            ImportWrite::UpdateObjective(objective) => {
                update_objective(conn, objective, context, batch_id)?;
                batch.updated_objectives.push(objective.id);
            }
            ImportWrite::CreateKeyResult(key_result) => {
                insert_key_result(conn, key_result, context, batch_id, now)?;
                batch.created_key_results.push(key_result.id);
            }
            ImportWrite::UpdateKeyResult(key_result) => {
                update_key_result(conn, key_result, context, batch_id)?;
                batch.updated_key_results.push(key_result.id);
            }
            ImportWrite::CreateCheckIn(check_in) => {
                insert_check_in(conn, check_in, context, batch_id)?;
                // Imported history carries the key result's own current value;
                // only the legacy single check-in advances it.
                if check_in.advance_current {
                    diesel::update(okr_key_results::table.find(check_in.key_result_id))
                        .set((
                            okr_key_results::current_value.eq(decimal(check_in.new_value)),
                            okr_key_results::updated_at.eq(Utc::now()),
                        ))
                        .execute(conn)?;
                }
                batch.created_check_ins.push(check_in.id);
            }
            ImportWrite::SaveGrade(grade) => {
                insert_grade(conn, grade, context, now)?;
            }
            ImportWrite::CreateObjective(_) => {}
        }
    }

    insert_activity(
        conn,
        ActivityDraft::new(context, OkrActivityType::GoalsImported).metadata(serde_json::json!({
            "batch_id": batch_id,
            "created_objectives": batch.created_objectives.clone(),
            "created_key_results": batch.created_key_results.clone(),
            "created_check_ins": batch.created_check_ins.clone(),
            "updated_objectives": batch.updated_objectives.clone(),
            "updated_key_results": batch.updated_key_results.clone(),
            "rows": plan.rows.len(),
            "created": plan.summary.created,
            "updated": plan.summary.updated,
            "unchanged": plan.summary.unchanged,
            "errors": plan.summary.errors,
        })),
    )?;
    Ok(batch)
}
