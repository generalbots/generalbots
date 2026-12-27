//! FK-safe deletion of provisional signup rows for #4649.

use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::sql_types::{Nullable, Text as SqlText, Timestamptz, Uuid as SqlUuid};
use diesel::RunQueryDsl;
use uuid::Uuid;

use super::model::SignupStatus;
use super::store::AttemptRow;

pub(super) fn insert_audit(
    conn: &mut PgConnection,
    attempt_id: Uuid,
    resource_type: &str,
    resource_id: Option<Uuid>,
    resource_ref: Option<&str>,
    action: &str,
    reason: &str,
    now: DateTime<Utc>,
) -> Result<(), String> {
    diesel::sql_query(
        "INSERT INTO signup_provisional_cleanup_audit \
         (id, attempt_id, resource_type, resource_id, resource_ref, action, reason, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind::<SqlUuid, _>(Uuid::new_v4())
    .bind::<SqlUuid, _>(attempt_id)
    .bind::<SqlText, _>(resource_type)
    .bind::<Nullable<SqlUuid>, _>(resource_id)
    .bind::<Nullable<SqlText>, _>(resource_ref)
    .bind::<SqlText, _>(action)
    .bind::<SqlText, _>(reason)
    .bind::<Timestamptz, _>(now)
    .execute(conn)
    .map_err(|e| format!("signup cleanup audit: {e}"))?;
    Ok(())
}

fn audit_deleted(
    conn: &mut PgConnection,
    attempt_id: Uuid,
    resource_type: &str,
    resource_id: Option<Uuid>,
    affected: usize,
    reason: &str,
    now: DateTime<Utc>,
) -> Result<(), String> {
    if affected == 0 {
        return Ok(());
    }
    let reference = format!("deleted={affected}");
    insert_audit(
        conn,
        attempt_id,
        resource_type,
        resource_id,
        Some(reference.as_str()),
        "delete",
        reason,
        now,
    )
}

/// Deletes every durable row a legacy pre-verification allocation created.
/// Ordering follows FK rules: seller bindings before organizations, manual
/// NO ACTION dependents before bots, bots before branches, branches before
/// the organization.
pub(super) fn delete_provisional_rows(
    conn: &mut PgConnection,
    attempt: &AttemptRow,
    reason: &str,
    now: DateTime<Utc>,
) -> Result<(), String> {
    let attempt_id = attempt.id;
    let org_id = attempt.org_id;
    let branch_id = attempt.branch_id;
    let bot_id = attempt.bot_id;
    let contact_id = attempt.contact_id;
    let subscription_id = attempt.subscription_id;
    let invoice_id = attempt.invoice_id;
    let workspace_id = attempt.workspace_id;
    let customer_account_id = attempt.customer_account_id;

    let affected = diesel::sql_query(
        "DELETE FROM saas_commercial_record_links \
         WHERE (customer_account_id IS NOT NULL AND customer_account_id = $1) \
            OR (historic_owner_org_id IS NOT NULL AND historic_owner_org_id = $2) \
            OR (record_id IS NOT NULL AND record_id IN ($3, $4, $5))",
    )
    .bind::<Nullable<SqlUuid>, _>(customer_account_id)
    .bind::<Nullable<SqlUuid>, _>(org_id)
    .bind::<Nullable<SqlUuid>, _>(contact_id)
    .bind::<Nullable<SqlUuid>, _>(subscription_id)
    .bind::<Nullable<SqlUuid>, _>(invoice_id)
    .execute(conn)
    .map_err(|e| format!("signup cleanup commercial links: {e}"))?;
    audit_deleted(
        conn,
        attempt_id,
        "saas_commercial_record_links",
        customer_account_id,
        affected,
        reason,
        now,
    )?;

    let affected = diesel::sql_query(
        "DELETE FROM saas_customer_service_bindings \
         WHERE (customer_account_id IS NOT NULL AND customer_account_id = $1) \
            OR (customer_org_id IS NOT NULL AND customer_org_id = $2) \
            OR (customer_branch_id IS NOT NULL AND customer_branch_id = $3)",
    )
    .bind::<Nullable<SqlUuid>, _>(customer_account_id)
    .bind::<Nullable<SqlUuid>, _>(org_id)
    .bind::<Nullable<SqlUuid>, _>(branch_id)
    .execute(conn)
    .map_err(|e| format!("signup cleanup service bindings: {e}"))?;
    audit_deleted(
        conn,
        attempt_id,
        "saas_customer_service_bindings",
        customer_account_id,
        affected,
        reason,
        now,
    )?;

    let affected = diesel::sql_query(
        "DELETE FROM saas_customer_accounts \
         WHERE (id IS NOT NULL AND id = $1) \
            OR (customer_org_id IS NOT NULL AND customer_org_id = $2)",
    )
    .bind::<Nullable<SqlUuid>, _>(customer_account_id)
    .bind::<Nullable<SqlUuid>, _>(org_id)
    .execute(conn)
    .map_err(|e| format!("signup cleanup customer accounts: {e}"))?;
    audit_deleted(
        conn,
        attempt_id,
        "saas_customer_accounts",
        customer_account_id,
        affected,
        reason,
        now,
    )?;

    let affected = diesel::sql_query(
        "DELETE FROM bot_shared_memory \
         WHERE (source_bot_id IS NOT NULL AND source_bot_id = $1) \
            OR (target_bot_id IS NOT NULL AND target_bot_id = $1)",
    )
    .bind::<Nullable<SqlUuid>, _>(bot_id)
    .execute(conn)
    .map_err(|e| format!("signup cleanup shared memory: {e}"))?;
    audit_deleted(
        conn,
        attempt_id,
        "bot_shared_memory",
        bot_id,
        affected,
        reason,
        now,
    )?;

    let affected = diesel::sql_query(
        "DELETE FROM workflow_executions WHERE bot_id IS NOT NULL AND bot_id = $1",
    )
    .bind::<Nullable<SqlUuid>, _>(bot_id)
    .execute(conn)
    .map_err(|e| format!("signup cleanup workflow executions: {e}"))?;
    audit_deleted(
        conn,
        attempt_id,
        "workflow_executions",
        bot_id,
        affected,
        reason,
        now,
    )?;

    let affected = diesel::sql_query(
        "DELETE FROM xrm_deals \
         WHERE (contact_id IS NOT NULL AND contact_id = $1) \
            OR (branch_id IS NOT NULL AND branch_id = $2) \
            OR (org_id IS NOT NULL AND org_id = $2)",
    )
    .bind::<Nullable<SqlUuid>, _>(contact_id)
    .bind::<Nullable<SqlUuid>, _>(branch_id)
    .execute(conn)
    .map_err(|e| format!("signup cleanup xrm deals: {e}"))?;
    audit_deleted(conn, attempt_id, "xrm_deals", contact_id, affected, reason, now)?;

    let affected = diesel::sql_query(
        "DELETE FROM bot_domains \
         WHERE (bot_id IS NOT NULL AND bot_id = $1) \
            OR (branch_id IS NOT NULL AND branch_id = $2) \
            OR (org_id IS NOT NULL AND org_id = $3)",
    )
    .bind::<Nullable<SqlUuid>, _>(bot_id)
    .bind::<Nullable<SqlUuid>, _>(branch_id)
    .bind::<Nullable<SqlUuid>, _>(org_id)
    .execute(conn)
    .map_err(|e| format!("signup cleanup domains: {e}"))?;
    audit_deleted(conn, attempt_id, "bot_domains", bot_id, affected, reason, now)?;

    let affected = diesel::sql_query(
        "DELETE FROM billing_invoice_items WHERE invoice_id IS NOT NULL AND invoice_id = $1",
    )
    .bind::<Nullable<SqlUuid>, _>(invoice_id)
    .execute(conn)
    .map_err(|e| format!("signup cleanup invoice items: {e}"))?;
    audit_deleted(
        conn,
        attempt_id,
        "billing_invoice_items",
        invoice_id,
        affected,
        reason,
        now,
    )?;

    let affected = diesel::sql_query(
        "DELETE FROM billing_invoices \
         WHERE (id IS NOT NULL AND id = $1) \
            OR (branch_id IS NOT NULL AND branch_id = $2) \
            OR (org_id IS NOT NULL AND org_id = $2)",
    )
    .bind::<Nullable<SqlUuid>, _>(invoice_id)
    .bind::<Nullable<SqlUuid>, _>(branch_id)
    .execute(conn)
    .map_err(|e| format!("signup cleanup invoices: {e}"))?;
    audit_deleted(
        conn,
        attempt_id,
        "billing_invoices",
        invoice_id,
        affected,
        reason,
        now,
    )?;

    let affected = diesel::sql_query(
        "DELETE FROM billing_recurring \
         WHERE (id IS NOT NULL AND id = $1) \
            OR (branch_id IS NOT NULL AND branch_id = $2) \
            OR (org_id IS NOT NULL AND org_id = $2)",
    )
    .bind::<Nullable<SqlUuid>, _>(subscription_id)
    .bind::<Nullable<SqlUuid>, _>(branch_id)
    .execute(conn)
    .map_err(|e| format!("signup cleanup subscriptions: {e}"))?;
    audit_deleted(
        conn,
        attempt_id,
        "billing_recurring",
        subscription_id,
        affected,
        reason,
        now,
    )?;

    let affected = diesel::sql_query(
        "DELETE FROM cloud_workspaces \
         WHERE (id IS NOT NULL AND id = $1) \
            OR (branch_id IS NOT NULL AND branch_id = $2) \
            OR (org_id IS NOT NULL AND org_id = $2)",
    )
    .bind::<Nullable<SqlUuid>, _>(workspace_id)
    .bind::<Nullable<SqlUuid>, _>(branch_id)
    .execute(conn)
    .map_err(|e| format!("signup cleanup workspaces: {e}"))?;
    audit_deleted(
        conn,
        attempt_id,
        "cloud_workspaces",
        workspace_id,
        affected,
        reason,
        now,
    )?;

    let affected = diesel::sql_query(
        "DELETE FROM xrm_contacts \
         WHERE (id IS NOT NULL AND id = $1) \
            OR (branch_id IS NOT NULL AND branch_id = $2) \
            OR (org_id IS NOT NULL AND org_id = $2)",
    )
    .bind::<Nullable<SqlUuid>, _>(contact_id)
    .bind::<Nullable<SqlUuid>, _>(branch_id)
    .execute(conn)
    .map_err(|e| format!("signup cleanup contacts: {e}"))?;
    audit_deleted(
        conn,
        attempt_id,
        "xrm_contacts",
        contact_id,
        affected,
        reason,
        now,
    )?;

    let affected = diesel::sql_query(
        "DELETE FROM bots \
         WHERE (id IS NOT NULL AND id = $1) \
            OR (branch_id IS NOT NULL AND branch_id = $2) \
            OR (org_id IS NOT NULL AND org_id = $3)",
    )
    .bind::<Nullable<SqlUuid>, _>(bot_id)
    .bind::<Nullable<SqlUuid>, _>(branch_id)
    .bind::<Nullable<SqlUuid>, _>(org_id)
    .execute(conn)
    .map_err(|e| format!("signup cleanup bots: {e}"))?;
    audit_deleted(conn, attempt_id, "bots", bot_id, affected, reason, now)?;

    let affected = diesel::sql_query(
        "DELETE FROM branches \
         WHERE (id IS NOT NULL AND id = $1) \
            OR (org_id IS NOT NULL AND org_id = $2)",
    )
    .bind::<Nullable<SqlUuid>, _>(branch_id)
    .bind::<Nullable<SqlUuid>, _>(org_id)
    .execute(conn)
    .map_err(|e| format!("signup cleanup branches: {e}"))?;
    audit_deleted(conn, attempt_id, "branches", branch_id, affected, reason, now)?;

    let affected = diesel::sql_query("DELETE FROM organizations WHERE org_id = $1")
        .bind::<Nullable<SqlUuid>, _>(org_id)
        .execute(conn)
        .map_err(|e| format!("signup cleanup organizations: {e}"))?;
    audit_deleted(conn, attempt_id, "organizations", org_id, affected, reason, now)?;

    let final_status = match attempt.parsed_status() {
        SignupStatus::Cancelled => SignupStatus::Cancelled.as_str(),
        SignupStatus::Failed => SignupStatus::Failed.as_str(),
        _ => SignupStatus::Expired.as_str(),
    };
    diesel::sql_query(
        "UPDATE signup_attempts SET status = $2, tenant_id = NULL, org_id = NULL, \
         branch_id = NULL, bot_id = NULL, contact_id = NULL, subscription_id = NULL, \
         invoice_id = NULL, workspace_id = NULL, org_slug = NULL, bucket = NULL, \
         provider_id = NULL, provider_slug = NULL, customer_account_id = NULL, \
         cleanup_state = 'cleaned', cleanup_attempted_at = $3, cleanup_error = NULL, \
         updated_at = $3 WHERE id = $1",
    )
    .bind::<SqlUuid, _>(attempt_id)
    .bind::<SqlText, _>(final_status)
    .bind::<Timestamptz, _>(now)
    .execute(conn)
    .map_err(|e| format!("signup cleanup clear owners: {e}"))?;
    insert_audit(
        conn,
        attempt_id,
        "signup_attempt",
        Some(attempt_id),
        Some("owners_cleared"),
        "clear",
        reason,
        now,
    )
}
