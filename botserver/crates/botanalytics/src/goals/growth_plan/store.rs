//! Durable growth-plan records in `okr_activity_log` (#4297).
//!
//! The goals schema has no growth-plan table; like metric sources and imports,
//! each draft revision, publication record and consent decision is an
//! append-only activity row whose `metadata` carries the typed JSON document.
//! Reads are always scoped by `(org_id, branch_id)`.

use super::activity::{ActivityContext, ActivityRecord};
use super::types::*;
use super::*;
use crate::schema::okr_activity_log;
use diesel::sql_types::{Jsonb, Text, Uuid as SqlUuid};

#[derive(Debug, QueryableByName)]
struct MetadataRow {
    #[diesel(sql_type = Jsonb)]
    metadata: serde_json::Value,
}

#[derive(Debug, QueryableByName)]
struct ObjectiveRefRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = Text)]
    title: String,
    #[diesel(sql_type = Text)]
    period: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<SqlUuid>)]
    department_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Nullable<SqlUuid>)]
    team_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Nullable<SqlUuid>)]
    parent_id: Option<Uuid>,
}

pub(crate) fn write_record(
    conn: &mut PgConnection,
    context: ActivityContext,
    activity_type: &str,
    metadata: serde_json::Value,
) -> Result<Uuid, GoalsError> {
    let record = ActivityRecord {
        id: Uuid::new_v4(),
        org_id: context.org_id,
        bot_id: context.bot_id,
        objective_id: None,
        key_result_id: None,
        user_id: context.user_id,
        activity_type: activity_type.to_string(),
        description: None,
        old_value: None,
        new_value: None,
        metadata,
        created_at: Utc::now(),
        branch_id: context.branch_id,
    };
    diesel::insert_into(okr_activity_log::table)
        .values(&record)
        .execute(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))?;
    Ok(record.id)
}

pub(crate) fn save_draft(
    conn: &mut PgConnection,
    context: ActivityContext,
    draft: &GrowthPlanDraft,
) -> Result<(), GoalsError> {
    write_record(
        conn,
        context,
        GROWTH_PLAN_DRAFT_ACTIVITY,
        serde_json::json!({
            "draft_id": draft.draft_id,
            "revision": draft.revision,
            "org_id": draft.org_id,
            "branch_id": draft.branch_id,
            "branch_key": draft.branch_key,
            "period": draft.period,
            "status": draft.status,
            "plan": draft,
        }),
    )?;
    Ok(())
}

fn latest_metadata(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    draft_id: Uuid,
    activity_type: &str,
) -> Result<Option<serde_json::Value>, GoalsError> {
    let sql = "SELECT metadata FROM okr_activity_log \
         WHERE org_id = $1 AND branch_id = $2 AND activity_type = $3 \
           AND metadata->>'draft_id' = $4 \
         ORDER BY created_at DESC, id DESC LIMIT 1";
    diesel::sql_query(sql)
        .bind::<SqlUuid, _>(org_id)
        .bind::<SqlUuid, _>(branch_id)
        .bind::<Text, _>(activity_type)
        .bind::<Text, _>(draft_id.to_string())
        .get_result::<MetadataRow>(conn)
        .optional()
        .map(|row| row.map(|row| row.metadata))
        .map_err(|error| GoalsError::Database(error.to_string()))
}

pub(crate) fn load_draft(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    draft_id: Uuid,
) -> Result<Option<GrowthPlanDraft>, GoalsError> {
    let metadata = latest_metadata(
        conn,
        org_id,
        branch_id,
        draft_id,
        GROWTH_PLAN_DRAFT_ACTIVITY,
    )?;
    let Some(metadata) = metadata else {
        return Ok(None);
    };
    match serde_json::from_value::<GrowthPlanDraft>(metadata["plan"].clone()) {
        Ok(draft) => Ok(Some(draft)),
        Err(error) => {
            log::warn!("growth plan draft {draft_id} metadata is unreadable: {error}");
            Ok(None)
        }
    }
}

pub(crate) fn find_draft_by_intent(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    intent_key: &str,
) -> Result<Option<Uuid>, GoalsError> {
    let sql = "SELECT metadata FROM okr_activity_log \
         WHERE org_id = $1 AND branch_id = $2 AND activity_type = $3 \
           AND metadata->>'intent_key' = $4 \
         ORDER BY created_at DESC, id DESC LIMIT 1";
    diesel::sql_query(sql)
        .bind::<SqlUuid, _>(org_id)
        .bind::<SqlUuid, _>(branch_id)
        .bind::<Text, _>(GROWTH_PLAN_DRAFT_ACTIVITY)
        .bind::<Text, _>(intent_key)
        .get_result::<MetadataRow>(conn)
        .optional()
        .map(|row| {
            row.and_then(|row| {
                row.metadata["draft_id"]
                    .as_str()
                    .and_then(|value| value.parse::<Uuid>().ok())
            })
        })
        .map_err(|error| GoalsError::Database(error.to_string()))
}

pub(crate) fn save_publication(
    conn: &mut PgConnection,
    context: ActivityContext,
    publication: &PublicationRecord,
) -> Result<(), GoalsError> {
    write_record(
        conn,
        context,
        GROWTH_PLAN_PUBLICATION_ACTIVITY,
        serde_json::json!({
            "draft_id": publication.draft_id,
            "publication_id": publication.publication_id,
            "revision": publication.revision,
            "idempotency_key": publication.idempotency_key,
            "publication": publication,
        }),
    )?;
    Ok(())
}

pub(crate) fn load_publication(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    draft_id: Uuid,
) -> Result<Option<PublicationRecord>, GoalsError> {
    let metadata = latest_metadata(
        conn,
        org_id,
        branch_id,
        draft_id,
        GROWTH_PLAN_PUBLICATION_ACTIVITY,
    )?;
    let Some(metadata) = metadata else {
        return Ok(None);
    };
    match serde_json::from_value::<PublicationRecord>(metadata["publication"].clone()) {
        Ok(record) => Ok(Some(record)),
        Err(error) => {
            log::warn!("growth plan publication {draft_id} metadata is unreadable: {error}");
            Ok(None)
        }
    }
}

pub(crate) fn load_publication_by_key(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    idempotency_key: &str,
) -> Result<Option<PublicationRecord>, GoalsError> {
    let sql = "SELECT metadata FROM okr_activity_log \
         WHERE org_id = $1 AND branch_id = $2 AND activity_type = $3 \
           AND metadata->>'idempotency_key' = $4 \
         ORDER BY created_at DESC, id DESC LIMIT 1";
    let metadata = diesel::sql_query(sql)
        .bind::<SqlUuid, _>(org_id)
        .bind::<SqlUuid, _>(branch_id)
        .bind::<Text, _>(GROWTH_PLAN_PUBLICATION_ACTIVITY)
        .bind::<Text, _>(idempotency_key)
        .get_result::<MetadataRow>(conn)
        .optional()
        .map_err(|error| GoalsError::Database(error.to_string()))?
        .map(|row| row.metadata);
    let Some(metadata) = metadata else {
        return Ok(None);
    };
    Ok(serde_json::from_value::<PublicationRecord>(
        metadata["publication"].clone(),
    )
    .ok())
}

pub(crate) fn save_consent(
    conn: &mut PgConnection,
    context: ActivityContext,
    draft_id: Uuid,
    record: &ConsentRecord,
) -> Result<(), GoalsError> {
    write_record(
        conn,
        context,
        GROWTH_PLAN_CONSENT_ACTIVITY,
        serde_json::json!({
            "draft_id": draft_id,
            "consent_id": record.id,
            "kind": record.kind,
            "revision": record.revision,
            "record": record,
        }),
    )?;
    Ok(())
}

pub(crate) fn load_existing_objectives(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
) -> Result<Vec<ExistingObjectiveRef>, GoalsError> {
    let sql = "SELECT id, title, period, department_id, team_id, parent_id \
         FROM okr_objectives \
         WHERE org_id = $1 AND branch_id = $2 AND archived_at IS NULL \
         ORDER BY updated_at DESC LIMIT 200";
    let rows = diesel::sql_query(sql)
        .bind::<SqlUuid, _>(org_id)
        .bind::<SqlUuid, _>(branch_id)
        .load::<ObjectiveRefRow>(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))?;
    Ok(rows
        .into_iter()
        .map(|row| ExistingObjectiveRef {
            id: row.id,
            title: row.title,
            period: row.period,
            unit_id: row.team_id.or(row.department_id),
            parent_id: row.parent_id,
        })
        .collect())
}
