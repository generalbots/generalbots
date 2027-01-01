//! Event, posting and audit queries for reconciliation (#4234).

use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::OptionalExtension;
use serde_json::Value;
use uuid::Uuid;

use super::model::{
    decimal_to_minor, normalize_currency, ReconError, ReconEvent, TargetInvoiceState,
};
use super::records::EVENT_COLS;
pub(crate) use super::records::{
    ensure_schema, AuditRow, EventRow, PostingRow, TargetInvoiceRow,
};
use super::rules::invoice_marker_fields;

pub(crate) fn event_from_row(row: EventRow) -> ReconEvent {
    ReconEvent {
        id: row.id,
        org_id: row.org_id,
        branch_id: row.branch_id,
        processor: row.processor,
        environment: row.environment,
        settlement_account: row.settlement_account,
        event_id: row.event_id,
        event_kind: row.event_kind,
        external_invoice_id: row.external_invoice_id,
        external_payment_id: row.external_payment_id,
        external_refund_id: row.external_refund_id,
        external_subscription_id: row.external_subscription_id,
        external_customer_id: row.external_customer_id,
        subscription_id: row.subscription_id,
        amount_minor: decimal_to_minor(&row.amount),
        currency: row.currency.trim().to_ascii_uppercase(),
        occurred_at: row.occurred_at,
        state: row.state,
        reason_code: row.reason_code,
        reason: row.reason,
        correction_invoice_id: row.correction_invoice_id,
        correction_subscription_id: row.correction_subscription_id,
        corrected_by: row.corrected_by,
        corrected_at: row.corrected_at,
        correction_reason: row.correction_reason,
        test_mode: row.test_mode,
        created_at: row.created_at,
        updated_at: row.updated_at,
    }
}

pub(crate) struct NewEvent<'a> {
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub processor: &'a str,
    pub environment: &'a str,
    pub settlement_account: &'a str,
    pub event_id: &'a str,
    pub event_kind: &'a str,
    pub external_invoice_id: Option<&'a str>,
    pub external_payment_id: Option<&'a str>,
    pub external_refund_id: Option<&'a str>,
    pub external_subscription_id: Option<&'a str>,
    pub external_customer_id: Option<&'a str>,
    pub subscription_id: Option<Uuid>,
    pub amount: bigdecimal::BigDecimal,
    pub currency: &'a str,
    pub occurred_at: DateTime<Utc>,
    pub reason: Option<&'a str>,
    pub test_mode: bool,
}

pub(crate) fn ingest_event(
    conn: &mut PgConnection,
    input: &NewEvent<'_>,
) -> Result<(ReconEvent, bool), ReconError> {
    let id = Uuid::new_v4();
    let inserted = diesel::sql_query(
        "INSERT INTO billing_reconciliation_events \
         (id, org_id, branch_id, processor, environment, settlement_account, event_id, \
          event_kind, external_invoice_id, external_payment_id, external_refund_id, \
          external_subscription_id, external_customer_id, subscription_id, amount, currency, \
          occurred_at, state, reason_code, reason, test_mode, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, \
                 'needs_review', 'missing_verified_mapping', $18, $19, NOW(), NOW()) \
         ON CONFLICT (processor, environment, settlement_account, event_id) DO NOTHING",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Uuid, _>(input.org_id)
    .bind::<diesel::sql_types::Uuid, _>(input.branch_id)
    .bind::<diesel::sql_types::Varchar, _>(input.processor)
    .bind::<diesel::sql_types::Varchar, _>(input.environment)
    .bind::<diesel::sql_types::Varchar, _>(input.settlement_account)
    .bind::<diesel::sql_types::Text, _>(input.event_id)
    .bind::<diesel::sql_types::Varchar, _>(input.event_kind)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(input.external_invoice_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(input.external_payment_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(input.external_refund_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(input.external_subscription_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(input.external_customer_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(input.subscription_id)
    .bind::<diesel::sql_types::Numeric, _>(&input.amount)
    .bind::<diesel::sql_types::Varchar, _>(input.currency)
    .bind::<diesel::sql_types::Timestamptz, _>(input.occurred_at)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(input.reason)
    .bind::<diesel::sql_types::Bool, _>(input.test_mode)
    .execute(conn)?;
    if inserted > 0 {
        let event = load_event(conn, input.branch_id, id)?
            .ok_or_else(|| ReconError::api(axum::http::StatusCode::INTERNAL_SERVER_ERROR, "event missing after insert"))?;
        return Ok((event, true));
    }
    let existing = diesel::sql_query(format!(
        "SELECT {EVENT_COLS} FROM billing_reconciliation_events \
         WHERE processor = $1 AND environment = $2 AND settlement_account = $3 AND event_id = $4"
    ))
    .bind::<diesel::sql_types::Varchar, _>(input.processor)
    .bind::<diesel::sql_types::Varchar, _>(input.environment)
    .bind::<diesel::sql_types::Varchar, _>(input.settlement_account)
    .bind::<diesel::sql_types::Text, _>(input.event_id)
    .get_result::<EventRow>(conn)
    .optional()?
    .map(event_from_row)
    .ok_or_else(|| ReconError::api(axum::http::StatusCode::INTERNAL_SERVER_ERROR, "duplicate event unreadable"))?;
    if existing.branch_id != input.branch_id || existing.org_id != input.org_id {
        return Err(ReconError::conflict(
            "provider event id already belongs to another seller scope",
        ));
    }
    Ok((existing, false))
}

pub(crate) fn load_event(
    conn: &mut PgConnection,
    branch_id: Uuid,
    event_id: Uuid,
) -> Result<Option<ReconEvent>, ReconError> {
    let row = diesel::sql_query(format!(
        "SELECT {EVENT_COLS} FROM billing_reconciliation_events \
         WHERE id = $1 AND branch_id = $2"
    ))
    .bind::<diesel::sql_types::Uuid, _>(event_id)
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .get_result::<EventRow>(conn)
    .optional()?;
    Ok(row.map(event_from_row))
}

pub(crate) fn load_event_for_update(
    conn: &mut PgConnection,
    branch_id: Uuid,
    event_id: Uuid,
) -> Result<Option<ReconEvent>, ReconError> {
    let row = diesel::sql_query(format!(
        "SELECT {EVENT_COLS} FROM billing_reconciliation_events \
         WHERE id = $1 AND branch_id = $2 FOR UPDATE"
    ))
    .bind::<diesel::sql_types::Uuid, _>(event_id)
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .get_result::<EventRow>(conn)
    .optional()?;
    Ok(row.map(event_from_row))
}

pub(crate) fn list_events(
    conn: &mut PgConnection,
    branch_id: Uuid,
    state: Option<&str>,
    currency: Option<&str>,
    limit: i64,
) -> Result<Vec<ReconEvent>, ReconError> {
    let rows = diesel::sql_query(format!(
        "SELECT {EVENT_COLS} FROM billing_reconciliation_events \
         WHERE branch_id = $1 \
           AND ($2::text IS NULL OR state = $2) \
           AND ($3::text IS NULL OR lower(currency) = lower($3)) \
         ORDER BY occurred_at DESC, created_at DESC LIMIT $4"
    ))
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(state)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(currency)
    .bind::<diesel::sql_types::BigInt, _>(limit)
    .load::<EventRow>(conn)?;
    Ok(rows.into_iter().map(event_from_row).collect())
}

pub(crate) fn load_audit(
    conn: &mut PgConnection,
    branch_id: Uuid,
    event_id: Uuid,
) -> Result<Vec<AuditRow>, ReconError> {
    let rows = diesel::sql_query(
        "SELECT id, branch_id, event_id, posting_id, action, actor, reason, before_state, \
                after_state, details::text AS details, idempotency_key, created_at \
         FROM billing_reconciliation_audit \
         WHERE branch_id = $1 AND event_id = $2 ORDER BY created_at ASC, id ASC",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .bind::<diesel::sql_types::Uuid, _>(event_id)
    .load::<AuditRow>(conn)?;
    Ok(rows)
}

pub(crate) fn load_postings(
    conn: &mut PgConnection,
    branch_id: Uuid,
    event_id: Uuid,
) -> Result<Vec<PostingRow>, ReconError> {
    let rows = diesel::sql_query(
        "SELECT id, branch_id, event_id, idempotency_key, effect_key, posting_kind, amount, \
                currency, invoice_id, subscription_id, actor, reason, created_at \
         FROM billing_reconciliation_postings \
         WHERE branch_id = $1 AND event_id = $2 ORDER BY created_at ASC, id ASC",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .bind::<diesel::sql_types::Uuid, _>(event_id)
    .load::<PostingRow>(conn)?;
    Ok(rows)
}

pub(crate) fn load_target_invoice(
    conn: &mut PgConnection,
    branch_id: Uuid,
    invoice_id: Uuid,
) -> Result<Option<TargetInvoiceRow>, ReconError> {
    let row = diesel::sql_query(
        // Migration 6.5.16 stores a branch key in billing_invoices.org_id.
        // Events carry the parent organization. Verify both ownership columns
        // against the authenticated branch before comparing the two records.
        "SELECT i.id, b.org_id, i.branch_id, i.status, i.currency, i.total, \
                i.amount_paid, i.notes, i.updated_at \
         FROM billing_invoices i JOIN branches b ON b.id = i.branch_id \
         WHERE i.id = $1 AND i.branch_id = $2 AND i.org_id IN (b.id, b.org_id) \
         FOR UPDATE OF i",
    )
    .bind::<diesel::sql_types::Uuid, _>(invoice_id)
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .get_result::<TargetInvoiceRow>(conn)
    .optional()?;
    Ok(row)
}

pub(crate) fn insert_audit(
    conn: &mut PgConnection,
    branch_id: Uuid,
    event_id: Option<Uuid>,
    posting_id: Option<Uuid>,
    action: &str,
    actor: &str,
    reason: &str,
    before_state: Option<&str>,
    after_state: Option<&str>,
    details: &Value,
    idempotency_key: Option<&str>,
) -> Result<Uuid, ReconError> {
    let id = Uuid::new_v4();
    let details_text = serde_json::to_string(details)?;
    diesel::sql_query(
        "INSERT INTO billing_reconciliation_audit \
         (id, branch_id, event_id, posting_id, action, actor, reason, before_state, after_state, \
          details, idempotency_key, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10::jsonb, $11, NOW())",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(event_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(posting_id)
    .bind::<diesel::sql_types::Varchar, _>(action)
    .bind::<diesel::sql_types::Text, _>(actor)
    .bind::<diesel::sql_types::Text, _>(reason)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Varchar>, _>(before_state)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Varchar>, _>(after_state)
    .bind::<diesel::sql_types::Text, _>(&details_text)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(idempotency_key)
    .execute(conn)?;
    Ok(id)
}

pub(crate) fn audit_by_idempotency(
    conn: &mut PgConnection,
    branch_id: Uuid,
    idempotency_key: &str,
) -> Result<Option<AuditRow>, ReconError> {
    let row = diesel::sql_query(
        "SELECT id, branch_id, event_id, posting_id, action, actor, reason, before_state, \
                after_state, details::text AS details, idempotency_key, created_at \
         FROM billing_reconciliation_audit \
         WHERE branch_id = $1 AND idempotency_key = $2 LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .bind::<diesel::sql_types::Text, _>(idempotency_key)
    .get_result::<AuditRow>(conn)
    .optional()?;
    Ok(row)
}

pub(crate) fn target_invoice_state(row: &TargetInvoiceRow) -> TargetInvoiceState {
    let (external_invoice_id, external_subscription_id) =
        invoice_marker_fields(row.notes.as_deref());
    TargetInvoiceState {
        id: row.id,
        org_id: row.org_id,
        branch_id: row.branch_id,
        status: row.status.clone(),
        currency: normalize_currency(&row.currency),
        total_minor: decimal_to_minor(&row.total),
        net_paid_minor: decimal_to_minor(&row.amount_paid),
        external_invoice_id,
        external_subscription_id,
        last_provider_event_at: None,
    }
}

#[cfg(test)]
#[test]
#[ignore = "requires RECONCILIATION_TEST_DATABASE_URL, uses temporary tables"]
fn invoice_scope_resolves_parent_without_accepting_sibling_keys() {
    use diesel::connection::SimpleConnection;
    let url = std::env::var("RECONCILIATION_TEST_DATABASE_URL").expect("test database");
    let mut conn = PgConnection::establish(&url).expect("connect");
    conn.batch_execute(
        "CREATE TEMP TABLE branches (id uuid PRIMARY KEY, org_id uuid NOT NULL);
         CREATE TEMP TABLE billing_invoices (
            id uuid PRIMARY KEY, branch_id uuid, org_id uuid, status varchar DEFAULT 'sent',
            currency varchar DEFAULT 'USD', total numeric DEFAULT 10, amount_paid numeric DEFAULT 0,
            notes text, updated_at timestamptz DEFAULT now()
         );",
    ).expect("temporary reconciliation fixtures");
    let [org, branch, sibling, invoice] = [1, 2, 3, 4].map(|n| Uuid::from_bytes([n; 16]));
    diesel::sql_query("INSERT INTO branches VALUES ($1, $2), ($3, $2)")
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .bind::<diesel::sql_types::Uuid, _>(org)
        .bind::<diesel::sql_types::Uuid, _>(sibling)
        .execute(&mut conn).expect("branches");
    for owner in [branch, org, sibling] {
        diesel::sql_query(
            "INSERT INTO billing_invoices (id, branch_id, org_id) VALUES ($1, $2, $3)
             ON CONFLICT (id) DO UPDATE SET org_id = EXCLUDED.org_id",
        )
        .bind::<diesel::sql_types::Uuid, _>(invoice)
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .bind::<diesel::sql_types::Uuid, _>(owner)
        .execute(&mut conn).expect("invoice");
        let row = load_target_invoice(&mut conn, branch, invoice).expect("owner lookup");
        assert_eq!(row.map(|r| r.org_id), (owner != sibling).then_some(org));
        assert!(load_target_invoice(&mut conn, sibling, invoice).expect("sibling lookup").is_none());
    }
}
