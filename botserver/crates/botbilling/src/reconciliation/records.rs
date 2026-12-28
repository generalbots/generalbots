//! Runtime persistence for reconciliation queue, postings and audit trail.
//!
//! Tables are created defensively like `receipt_trace::ensure_schema` so a
//! server starting before a versioned migration can still expose an empty,
//! honest queue. No write path here mutates `billing_payments`.

use chrono::{DateTime, Utc};
use diesel::prelude::*;
use uuid::Uuid;

#[derive(diesel::QueryableByName)]
pub(crate) struct EventRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub org_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub branch_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Varchar)]
    pub processor: String,
    #[diesel(sql_type = diesel::sql_types::Varchar)]
    pub environment: String,
    #[diesel(sql_type = diesel::sql_types::Varchar)]
    pub settlement_account: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub event_id: String,
    #[diesel(sql_type = diesel::sql_types::Varchar)]
    pub event_kind: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub external_invoice_id: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub external_payment_id: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub external_refund_id: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub external_subscription_id: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub external_customer_id: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    pub subscription_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Numeric)]
    pub amount: bigdecimal::BigDecimal,
    #[diesel(sql_type = diesel::sql_types::Varchar)]
    pub currency: String,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    pub occurred_at: DateTime<Utc>,
    #[diesel(sql_type = diesel::sql_types::Varchar)]
    pub state: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub reason_code: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub reason: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    pub correction_invoice_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    pub correction_subscription_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub corrected_by: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
    pub corrected_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub correction_reason: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    pub test_mode: bool,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    pub created_at: DateTime<Utc>,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    pub updated_at: DateTime<Utc>,
}

#[derive(diesel::QueryableByName)]
pub(crate) struct AuditRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub branch_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    pub event_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    pub posting_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Varchar)]
    pub action: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub actor: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub reason: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Varchar>)]
    pub before_state: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Varchar>)]
    pub after_state: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub details: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub idempotency_key: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    pub created_at: DateTime<Utc>,
}

#[derive(diesel::QueryableByName)]
pub(crate) struct PostingRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub branch_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub event_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub idempotency_key: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub effect_key: String,
    #[diesel(sql_type = diesel::sql_types::Varchar)]
    pub posting_kind: String,
    #[diesel(sql_type = diesel::sql_types::Numeric)]
    pub amount: bigdecimal::BigDecimal,
    #[diesel(sql_type = diesel::sql_types::Varchar)]
    pub currency: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    pub invoice_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    pub subscription_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub actor: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub reason: String,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    pub created_at: DateTime<Utc>,
}

#[derive(diesel::QueryableByName)]
pub(crate) struct TargetInvoiceRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub org_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub branch_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Varchar)]
    pub status: String,
    #[diesel(sql_type = diesel::sql_types::Varchar)]
    pub currency: String,
    #[diesel(sql_type = diesel::sql_types::Numeric)]
    pub total: bigdecimal::BigDecimal,
    #[diesel(sql_type = diesel::sql_types::Numeric)]
    pub amount_paid: bigdecimal::BigDecimal,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub notes: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    pub updated_at: DateTime<Utc>,
}

pub(crate) const EVENT_COLS: &str = "id, org_id, branch_id, processor, environment, \
    settlement_account, event_id, event_kind, external_invoice_id, external_payment_id, \
    external_refund_id, external_subscription_id, external_customer_id, subscription_id, \
    amount, currency, occurred_at, state, reason_code, reason, correction_invoice_id, \
    correction_subscription_id, corrected_by, corrected_at, correction_reason, test_mode, \
    created_at, updated_at";

pub(crate) fn ensure_schema(conn: &mut PgConnection) -> Result<(), diesel::result::Error> {
    // Summary and queue are loaded independently by the billing page and can
    // initialize the runtime tables at the same time on a fresh tenant.  Keep
    // the CREATE TABLE IF NOT EXISTS sequence in one transaction: PostgreSQL
    // can otherwise race while registering the same relation type and return
    // pg_type_typname_nsp_index, which surfaced as a summary-only HTTP 500.
    conn.transaction(|conn| {
        diesel::sql_query("SELECT pg_advisory_xact_lock(hashtext($1))")
            .bind::<diesel::sql_types::Text, _>("botbilling.reconciliation.schema")
            .execute(conn)?;

        for statement in [
        "CREATE TABLE IF NOT EXISTS billing_reconciliation_events (
            id UUID PRIMARY KEY,
            org_id UUID NOT NULL,
            branch_id UUID NOT NULL,
            processor VARCHAR(40) NOT NULL,
            environment VARCHAR(40) NOT NULL,
            settlement_account VARCHAR(120) NOT NULL,
            event_id TEXT NOT NULL,
            event_kind VARCHAR(40) NOT NULL,
            external_invoice_id TEXT,
            external_payment_id TEXT,
            external_refund_id TEXT,
            external_subscription_id TEXT,
            external_customer_id TEXT,
            subscription_id UUID,
            amount NUMERIC(15,2) NOT NULL DEFAULT 0,
            currency VARCHAR(3) NOT NULL,
            occurred_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            state VARCHAR(20) NOT NULL DEFAULT 'needs_review',
            reason_code TEXT,
            reason TEXT,
            correction_invoice_id UUID,
            correction_subscription_id UUID,
            corrected_by TEXT,
            corrected_at TIMESTAMPTZ,
            correction_reason TEXT,
            test_mode BOOLEAN NOT NULL DEFAULT FALSE,
            metadata JSONB NOT NULL DEFAULT '{}'::jsonb,
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )",
        "CREATE UNIQUE INDEX IF NOT EXISTS uq_billing_reconciliation_inbox
            ON billing_reconciliation_events (processor, environment, settlement_account, event_id)",
        "CREATE INDEX IF NOT EXISTS idx_billing_reconciliation_events_scope
            ON billing_reconciliation_events (branch_id, state, occurred_at)",
        "CREATE TABLE IF NOT EXISTS billing_reconciliation_postings (
            id UUID PRIMARY KEY,
            branch_id UUID NOT NULL,
            event_id UUID NOT NULL,
            idempotency_key TEXT NOT NULL,
            effect_key TEXT NOT NULL,
            posting_kind VARCHAR(40) NOT NULL,
            amount NUMERIC(15,2) NOT NULL DEFAULT 0,
            currency VARCHAR(3) NOT NULL,
            invoice_id UUID,
            subscription_id UUID,
            actor TEXT NOT NULL,
            reason TEXT NOT NULL,
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )",
        "CREATE UNIQUE INDEX IF NOT EXISTS uq_billing_reconciliation_postings_idem
            ON billing_reconciliation_postings (branch_id, idempotency_key)",
        "CREATE UNIQUE INDEX IF NOT EXISTS uq_billing_reconciliation_postings_effect
            ON billing_reconciliation_postings (branch_id, effect_key)",
        "CREATE TABLE IF NOT EXISTS billing_reconciliation_audit (
            id UUID PRIMARY KEY,
            branch_id UUID NOT NULL,
            event_id UUID,
            posting_id UUID,
            action VARCHAR(40) NOT NULL,
            actor TEXT NOT NULL,
            reason TEXT NOT NULL,
            before_state VARCHAR(20),
            after_state VARCHAR(20),
            details JSONB NOT NULL DEFAULT '{}'::jsonb,
            idempotency_key TEXT,
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )",
        "CREATE INDEX IF NOT EXISTS idx_billing_reconciliation_audit_event
            ON billing_reconciliation_audit (branch_id, event_id, created_at)",
        "CREATE UNIQUE INDEX IF NOT EXISTS uq_billing_reconciliation_audit_idem
            ON billing_reconciliation_audit (branch_id, idempotency_key)
            WHERE idempotency_key IS NOT NULL",
        ] {
            diesel::sql_query(statement).execute(conn)?;
        }
        Ok(())
    })
}

