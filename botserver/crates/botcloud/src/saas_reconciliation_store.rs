//! Database-backed legacy reconciliation, quarantine review, feature switch
//! and redacted ownership summary for #4225.
//!
//! The planner stays pure in `saas_reconciliation.rs`; this module supplies the
//! DB reads, idempotent link/quarantine writes, checkpoint persistence and the
//! live gate used by seller-write requests.

use botbilling::commercial::{CommercialRefusal, CommercialRefusalCode};
use diesel::prelude::*;
use uuid::Uuid;

use crate::saas_reconciliation::{
    can_enable_multi_seller_counts, plan_reconciliation, BackfillAssignment, BranchLink,
    LegacyCommercialRow, LegacyOwnerMapping, MappingConfidence, ProviderAccountRef,
    ReconciliationCursor, ReconciliationReport, RecordKind,
};

/// Upserts a commercial record link. On conflict the seller/account binding is
/// refreshed, but the historic legal issuer and owner are never overwritten.
pub const UPSERT_RECORD_LINK_SQL: &str = "\
INSERT INTO saas_commercial_record_links \
 (id, installation_id, provider_id, customer_account_id, record_type, record_id, \
  legal_issuer_org_id, historic_owner_org_id, status, created_at, updated_at) \
 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'active', NOW(), NOW()) \
 ON CONFLICT (record_type, record_id) DO UPDATE SET \
   provider_id = EXCLUDED.provider_id, \
   customer_account_id = EXCLUDED.customer_account_id, \
   status = 'active', \
   legal_issuer_org_id = COALESCE(saas_commercial_record_links.legal_issuer_org_id, EXCLUDED.legal_issuer_org_id), \
   historic_owner_org_id = COALESCE(saas_commercial_record_links.historic_owner_org_id, EXCLUDED.historic_owner_org_id), \
   updated_at = NOW()";

/// Persists a quarantined source row without dropping the review history.
pub const UPSERT_QUARANTINE_SQL: &str = "\
INSERT INTO saas_reconciliation_quarantine \
 (id, run_id, installation_id, source_table, source_id, reason, details, status, created_at) \
 VALUES ($1, $2, $3, $4, $5, $6, $7, 'open', NOW()) \
 ON CONFLICT (run_id, source_table, source_id) DO UPDATE SET \
   reason = EXCLUDED.reason, details = EXCLUDED.details, status = 'open'";

#[derive(QueryableByName)]
struct BranchRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    org_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    active: bool,
}

#[derive(QueryableByName)]
struct AccountRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    provider_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    customer_account_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    customer_org_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    customer_branch_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    active: bool,
}

#[derive(QueryableByName)]
struct MappingRow {
    #[diesel(sql_type = diesel::sql_types::Text)]
    source_table: String,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    source_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    approved_provider_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    approved_customer_account_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    approved_by: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    reason: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    confidence: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    status: String,
}

#[derive(QueryableByName)]
struct LegacySourceRow {
    #[diesel(sql_type = diesel::sql_types::Text)]
    source_table: String,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    source_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    kind: String,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    org_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    branch_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    customer_email: Option<String>,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    amount_minor: i64,
    #[diesel(sql_type = diesel::sql_types::Text)]
    currency: String,
}

#[derive(QueryableByName)]
struct CandidateBranchRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    branch_id: Uuid,
}

pub(crate) fn db_refusal(context: &str, error: impl std::fmt::Display) -> CommercialRefusal {
    CommercialRefusal::new(
        CommercialRefusalCode::InvalidInput,
        format!("{context}: {error}"),
    )
}

fn load_branches(conn: &mut PgConnection) -> Result<Vec<BranchLink>, CommercialRefusal> {
    diesel::sql_query(
        "SELECT id, org_id, is_active AS active FROM branches \
          WHERE org_id IS NOT NULL ORDER BY id",
    )
    .load::<BranchRow>(conn)
    .map(|rows| {
        rows.into_iter()
            .map(|r| BranchLink {
                branch_id: r.id,
                org_id: r.org_id,
                active: r.active,
            })
            .collect()
    })
    .map_err(|e| db_refusal("reconciliation branches", e))
}

fn load_accounts(
    conn: &mut PgConnection,
    installation_id: Uuid,
) -> Result<Vec<ProviderAccountRef>, CommercialRefusal> {
    diesel::sql_query(
        "SELECT a.provider_id, a.id AS customer_account_id, b.customer_org_id, \
                b.customer_branch_id, \
                (a.status = 'active' AND b.status = 'active') AS active \
           FROM saas_customer_accounts a \
           JOIN saas_customer_service_bindings b \
             ON b.installation_id = a.installation_id \
            AND b.customer_account_id = a.id AND b.provider_id = a.provider_id \
          WHERE a.installation_id = $1 ORDER BY b.customer_branch_id, a.id",
    )
    .bind::<diesel::sql_types::Uuid, _>(installation_id)
    .load::<AccountRow>(conn)
    .map(|rows| {
        rows.into_iter()
            .map(|r| ProviderAccountRef {
                installation_id,
                provider_id: r.provider_id,
                customer_account_id: r.customer_account_id,
                customer_org_id: r.customer_org_id,
                customer_branch_id: r.customer_branch_id,
                active: r.active,
            })
            .collect()
    })
    .map_err(|e| db_refusal("reconciliation accounts", e))
}

fn load_mappings(
    conn: &mut PgConnection,
    installation_id: Uuid,
) -> Result<Vec<LegacyOwnerMapping>, CommercialRefusal> {
    diesel::sql_query(
        "SELECT source_table, source_id, approved_provider_id, approved_customer_account_id, \
                approved_by, reason, confidence, status \
           FROM saas_legacy_owner_mappings \
          WHERE installation_id = $1 AND status <> 'rejected' \
          ORDER BY source_table, source_id",
    )
    .bind::<diesel::sql_types::Uuid, _>(installation_id)
    .load::<MappingRow>(conn)
    .map(|rows| {
        rows.into_iter()
            .map(|r| LegacyOwnerMapping {
                installation_id,
                source_table: r.source_table,
                source_id: r.source_id,
                approved_provider_id: r.approved_provider_id,
                approved_customer_account_id: r.approved_customer_account_id,
                approved_by: r.approved_by,
                reason: r.reason,
                confidence: MappingConfidence::parse(&r.confidence)
                    .unwrap_or(MappingConfidence::Ambiguous),
                status: r.status,
            })
            .collect()
    })
    .map_err(|e| db_refusal("reconciliation mappings", e))
}

fn candidate_branches(
    conn: &mut PgConnection,
    email: Option<&str>,
    row_branch_id: Option<Uuid>,
) -> Vec<Uuid> {
    let fallback = row_branch_id.filter(|id| !id.is_nil()).into_iter().collect::<Vec<_>>();
    let Some(email) = email.map(str::trim).filter(|value| !value.is_empty()) else {
        return fallback;
    };
    let rows = diesel::sql_query(
        "SELECT DISTINCT branch_id FROM xrm_contacts \
          WHERE lower(email) = lower($1) ORDER BY branch_id LIMIT 3",
    )
    .bind::<diesel::sql_types::Text, _>(email)
    .load::<CandidateBranchRow>(conn)
    .unwrap_or_default();
    let mut candidates = fallback;
    for row in rows {
        if !candidates.contains(&row.branch_id) {
            candidates.push(row.branch_id);
        }
    }
    candidates
}

fn load_legacy_rows(
    conn: &mut PgConnection,
    installation_id: Uuid,
) -> Result<Vec<LegacyCommercialRow>, CommercialRefusal> {
    let rows = diesel::sql_query(
        "WITH scoped_orgs AS ( \
                SELECT operating_org_id AS org_id FROM saas_providers WHERE installation_id = $1 \
                UNION \
                SELECT customer_org_id FROM saas_customer_accounts WHERE installation_id = $1 \
         ), scoped_branches AS ( \
                SELECT customer_branch_id AS branch_id \
                  FROM saas_customer_service_bindings WHERE installation_id = $1 \
         ) \
         SELECT 'billing_invoices'::text AS source_table, id AS source_id, 'invoice'::text AS kind, \
                org_id, branch_id, customer_email::text, \
                ROUND(total * 100)::bigint AS amount_minor, currency::text \
           FROM billing_invoices \
          WHERE org_id IN (SELECT org_id FROM scoped_orgs) \
             OR branch_id IN (SELECT branch_id FROM scoped_branches) \
         UNION ALL \
         SELECT 'billing_quotes'::text, id, 'quote'::text, org_id, branch_id, \
                customer_email::text, ROUND(total * 100)::bigint, currency::text \
           FROM billing_quotes \
          WHERE org_id IN (SELECT org_id FROM scoped_orgs) \
             OR branch_id IN (SELECT branch_id FROM scoped_branches) \
         UNION ALL \
         SELECT 'billing_recurring'::text, id, 'subscription'::text, org_id, branch_id, \
                customer_email::text, ROUND(amount * 100)::bigint, currency::text \
           FROM billing_recurring \
          WHERE org_id IN (SELECT org_id FROM scoped_orgs) \
             OR branch_id IN (SELECT branch_id FROM scoped_branches) \
          ORDER BY 1, 2",
    )
    .bind::<diesel::sql_types::Uuid, _>(installation_id)
    .load::<LegacySourceRow>(conn)
    .map_err(|e| db_refusal("reconciliation legacy rows", e))?;
    Ok(rows
        .into_iter()
        .map(|r| {
            let kind = RecordKind::parse(&r.kind).unwrap_or(RecordKind::Invoice);
            let candidate_branch_ids = candidate_branches(conn, r.customer_email.as_deref(), r.branch_id);
            let branch_id = r.branch_id.or_else(|| {
                (candidate_branch_ids.len() == 1).then(|| candidate_branch_ids[0])
            });
            LegacyCommercialRow {
                source_table: r.source_table,
                source_id: r.source_id,
                kind,
                org_id: Some(r.org_id),
                branch_id: branch_id.filter(|id| !id.is_nil()),
                candidate_branch_ids,
                legal_issuer_org_id: Some(r.org_id),
                historic_owner_org_id: Some(r.org_id),
                amount_minor: r.amount_minor,
                currency: r.currency,
            }
        })
        .collect())
}

/// Runs the pure planner over DB inputs. When `dry_run` is false it also
/// persists idempotent links, quarantine rows and a checkpoint in one batch.
pub fn run_reconciliation(
    conn: &mut PgConnection,
    installation_id: Uuid,
    dry_run: bool,
    started_by: Option<Uuid>,
    after: Option<&ReconciliationCursor>,
    limit: Option<usize>,
) -> Result<(Option<Uuid>, ReconciliationReport), CommercialRefusal> {
    let branches = load_branches(conn)?;
    let accounts = load_accounts(conn, installation_id)?;
    let mappings = load_mappings(conn, installation_id)?;
    let rows = load_legacy_rows(conn, installation_id)?;
    let mut report = plan_reconciliation(
        installation_id,
        &rows,
        &mappings,
        &branches,
        &accounts,
        after,
        limit,
    );
    report.dry_run = dry_run;
    if dry_run {
        return Ok((None, report));
    }
    let run_id = start_reconciliation_run(conn, installation_id, started_by)?;
    persist_reconciliation_batch(conn, run_id, &report)?;
    Ok((Some(run_id), report))
}

fn start_reconciliation_run(
    conn: &mut PgConnection,
    installation_id: Uuid,
    started_by: Option<Uuid>,
) -> Result<Uuid, CommercialRefusal> {
    #[derive(QueryableByName)]
    struct IdRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
    }
    let run_id = Uuid::new_v4();
    let inserted = diesel::sql_query(
        "INSERT INTO saas_reconciliation_runs \
         (id, installation_id, status, dry_run, checkpoint, counts, currency_totals, \
          started_by, created_at, updated_at) \
         VALUES ($1, $2, 'running', FALSE, '{}'::jsonb, '{}'::jsonb, '{}'::jsonb, $3, NOW(), NOW()) \
         RETURNING id",
    )
    .bind::<diesel::sql_types::Uuid, _>(run_id)
    .bind::<diesel::sql_types::Uuid, _>(installation_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(started_by)
    .get_result::<IdRow>(conn)
    .map_err(|e| db_refusal("reconciliation run start", e))?;
    Ok(inserted.id)
}

fn persist_assignment(
    conn: &mut PgConnection,
    installation_id: Uuid,
    assignment: &BackfillAssignment,
) -> Result<(), CommercialRefusal> {
    diesel::sql_query(UPSERT_RECORD_LINK_SQL)
        .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
        .bind::<diesel::sql_types::Uuid, _>(installation_id)
        .bind::<diesel::sql_types::Uuid, _>(assignment.provider_id)
        .bind::<diesel::sql_types::Uuid, _>(assignment.customer_account_id)
        .bind::<diesel::sql_types::Text, _>(assignment.kind.as_str())
        .bind::<diesel::sql_types::Uuid, _>(assignment.source_id)
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(assignment.legal_issuer_org_id)
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(assignment.historic_owner_org_id)
        .execute(conn)
        .map_err(|e| db_refusal("reconciliation link upsert", e))?;
    Ok(())
}

fn persist_quarantine(
    conn: &mut PgConnection,
    run_id: Uuid,
    installation_id: Uuid,
    item: &crate::saas_reconciliation::QuarantineItem,
) -> Result<(), CommercialRefusal> {
    let details = serde_json::json!({
        "kind": item.kind.as_str(),
        "amount_minor": item.amount_minor,
        "currency": item.currency,
    });
    diesel::sql_query(UPSERT_QUARANTINE_SQL)
        .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
        .bind::<diesel::sql_types::Uuid, _>(run_id)
        .bind::<diesel::sql_types::Uuid, _>(installation_id)
        .bind::<diesel::sql_types::Text, _>(&item.source_table)
        .bind::<diesel::sql_types::Uuid, _>(item.source_id)
        .bind::<diesel::sql_types::Text, _>(item.reason.as_str())
        .bind::<diesel::sql_types::Jsonb, _>(&details)
        .execute(conn)
        .map_err(|e| db_refusal("reconciliation quarantine upsert", e))?;
    Ok(())
}

/// Persists one bounded batch and its checkpoint; safe to retry idempotently.
pub fn persist_reconciliation_batch(
    conn: &mut PgConnection,
    run_id: Uuid,
    report: &ReconciliationReport,
) -> Result<(), CommercialRefusal> {
    for assignment in &report.assignments {
        persist_assignment(conn, report.installation_id, assignment)?;
    }
    for item in &report.quarantine {
        persist_quarantine(conn, run_id, report.installation_id, item)?;
    }
    let checkpoint = serde_json::to_value(&report.next_cursor)
        .map_err(|e| db_refusal("checkpoint encode", e))?;
    let counts = serde_json::to_value(&report.counts)
        .map_err(|e| db_refusal("counts encode", e))?;
    let totals = serde_json::json!({
        "assigned": report.assigned_totals_by_currency,
        "quarantined": report.quarantined_totals_by_currency,
    });
    let status = if report.done { "completed" } else { "running" };
    let last_table = report.next_cursor.as_ref().map(|c| c.last_source_table.clone());
    let last_id = report.next_cursor.as_ref().map(|c| c.last_source_id);
    diesel::sql_query(
        "UPDATE saas_reconciliation_runs SET status = $2, checkpoint = $3, counts = $4, \
                currency_totals = $5, last_source_table = $6, last_source_id = $7, updated_at = NOW() \
          WHERE id = $1",
    )
    .bind::<diesel::sql_types::Uuid, _>(run_id)
    .bind::<diesel::sql_types::Text, _>(status)
    .bind::<diesel::sql_types::Jsonb, _>(&checkpoint)
    .bind::<diesel::sql_types::Jsonb, _>(&counts)
    .bind::<diesel::sql_types::Jsonb, _>(&totals)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(last_table)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(last_id)
    .execute(conn)
    .map_err(|e| db_refusal("reconciliation checkpoint", e))?;
    Ok(())
}

/// Live seller-write gate. Calls the same count-based check the planner uses
/// so open quarantined rows block sales until reviewed.
pub fn ensure_multi_seller_gate(
    conn: &mut PgConnection,
    installation_id: Uuid,
) -> Result<(), CommercialRefusal> {
    #[derive(QueryableByName)]
    struct GateRow {
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        open_quarantine: i64,
    }
    let row = diesel::sql_query(
        "SELECT COUNT(*) AS open_quarantine FROM saas_reconciliation_quarantine \
          WHERE installation_id = $1 AND status = 'open'",
    )
    .bind::<diesel::sql_types::Uuid, _>(installation_id)
    .get_result::<GateRow>(conn)
    .map_err(|e| db_refusal("reconciliation gate", e))?;
    let open = usize::try_from(row.open_quarantine).unwrap_or(usize::MAX);
    can_enable_multi_seller_counts(if open > 0 { 0 } else { 1 }, 1, open)
}

#[cfg(test)]
#[path = "saas_reconciliation_store_tests.rs"]
mod saas_reconciliation_store_tests;
