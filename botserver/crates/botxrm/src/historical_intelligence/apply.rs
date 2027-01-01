//! Database application path for the #4541 historical importer.

use chrono::{DateTime, Utc};
use diesel::{
    prelude::*,
    result::Error as DieselError,
    sql_types::{BigInt, Text, Uuid as SqlUuid},
};
use uuid::Uuid;

use super::builders::{
    build_account, build_activity, build_attachment, build_deal, build_link,
    AttachmentInsert,
};
use super::{
    ApplyOutcome, ImportedRecord, Plan, ScopeContext,
};
use crate::schema::{xrm_accounts, xrm_activities, xrm_deals, xrm_links};

#[derive(QueryableByName)]
struct ExistingRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
}

fn existing_deal(
    conn: &mut PgConnection,
    branch_id: Uuid,
    key: &str,
) -> Result<Option<Uuid>, DieselError> {
    diesel::sql_query(
        "SELECT id FROM xrm_deals \
         WHERE branch_id = $1 AND custom_fields ->> 'historical_import_key' = $2 \
         LIMIT 1",
    )
    .bind::<SqlUuid, _>(branch_id)
    .bind::<Text, _>(key)
    .get_result::<ExistingRow>(conn)
    .optional()
    .map(|row| row.map(|value| value.id))
}

fn account_for(
    conn: &mut PgConnection,
    ctx: ScopeContext,
    name: &str,
    now: DateTime<Utc>,
) -> Result<Uuid, DieselError> {
    let found = diesel::sql_query(
        "SELECT id FROM xrm_accounts \
         WHERE branch_id = $1 AND lower(name) = lower($2) LIMIT 1",
    )
    .bind::<SqlUuid, _>(ctx.branch_id)
    .bind::<Text, _>(name)
    .get_result::<ExistingRow>(conn)
    .optional()?;
    if let Some(row) = found {
        return Ok(row.id);
    }
    let account = build_account(ctx, name, now);
    let id = account.id;
    diesel::insert_into(xrm_accounts::table)
        .values(&account)
        .on_conflict_do_nothing()
        .execute(conn)?;
    Ok(id)
}

fn insert_attachment(
    conn: &mut PgConnection,
    attachment: &AttachmentInsert,
) -> Result<usize, DieselError> {
    diesel::sql_query(
        "INSERT INTO xrm_attachments \
            (id, opportunity_id, branch_id, name, bucket, object_key, mime, size, uploaded_by) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(attachment.id)
    .bind::<SqlUuid, _>(attachment.opportunity_id)
    .bind::<SqlUuid, _>(attachment.branch_id)
    .bind::<Text, _>(&attachment.name)
    .bind::<Text, _>(&attachment.bucket)
    .bind::<Text, _>(&attachment.object_key)
    .bind::<Text, _>(&attachment.mime)
    .bind::<BigInt, _>(attachment.size)
    .bind::<Text, _>(&attachment.uploaded_by)
    .execute(conn)
}

pub(super) fn apply_plan(
    conn: &mut PgConnection,
    ctx: ScopeContext,
    plan: &Plan,
    bucket: &str,
    now: DateTime<Utc>,
) -> Result<ApplyOutcome, DieselError> {
    if existing_deal(conn, ctx.branch_id, &plan.key)?.is_some() {
        return Ok(ApplyOutcome::AlreadyImported);
    }
    let account_id = account_for(conn, ctx, &plan.account, now)?;
    let deal = build_deal(ctx, plan, account_id, bucket, now);
    let inserted = diesel::insert_into(xrm_deals::table)
        .values(&deal)
        .on_conflict_do_nothing()
        .execute(conn)?;
    if inserted == 0 {
        return Ok(ApplyOutcome::AlreadyImported);
    }
    let attachment = build_attachment(ctx.branch_id, deal.id, plan, bucket);
    insert_attachment(conn, &attachment)?;
    let link = build_link(ctx, plan, deal.id, attachment.id, now);
    diesel::insert_into(xrm_links::table)
        .values(&link)
        .on_conflict_do_nothing()
        .execute(conn)?;
    let activity = build_activity(ctx, plan, account_id, deal.id, bucket, now);
    let mut timeline = build_link(ctx, plan, deal.id, activity.id, now);
    timeline.id = super::deterministic_uuid(&format!(
        "historical-timeline:{}:{}", ctx.branch_id, plan.key
    ));
    timeline.to_type = "activity".to_string();
    timeline.relation = "historical_timeline".to_string();
    diesel::insert_into(xrm_activities::table)
        .values(&activity)
        .on_conflict_do_nothing()
        .execute(conn)?;
    diesel::insert_into(xrm_links::table)
        .values(&timeline)
        .on_conflict_do_nothing()
        .execute(conn)?;
    Ok(ApplyOutcome::Applied(ImportedRecord {
        path: plan.path.clone(),
        account_id,
        deal_id: deal.id,
        attachment_id: attachment.id,
        confidential: plan.confidential,
    }))
}

pub(super) fn db_error(error: impl std::fmt::Display) -> (axum::http::StatusCode, String) {
    log::error!("historical import failed: {error}");
    (
        axum::http::StatusCode::INTERNAL_SERVER_ERROR,
        "historical import failed".to_string(),
    )
}
