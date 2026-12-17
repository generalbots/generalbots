//! Append-only receipt trace and audit helpers (#4390).
//!
//! A bank deposit, an allocated receipt and earned revenue are different
//! facts. This module defines the stable references carried by a receipt
//! trace and the idempotent append-only persistence used by Billing, ERP
//! reporting and connection history. No synthetic ERP entry is created here.

use std::collections::BTreeSet;
use std::fmt;

use bigdecimal::BigDecimal;
use chrono::{DateTime, NaiveDate, Utc};
use diesel::prelude::*;
use diesel::OptionalExtension;
use serde::{Deserialize, Serialize};
use uuid::Uuid;
/// Stable references connecting one receipt across systems.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReceiptReferences {
    pub org_id: String,
    pub branch_id: String,
    pub bot_id: Option<String>,
    pub consent_connection_id: Option<String>,
    pub import_run_id: Option<String>,
    pub source_transaction_id: Option<String>,
    pub reviewer_id: Option<String>,
    pub reviewer_decision: Option<String>,
    pub payment_id: Option<String>,
    pub invoice_id: Option<String>,
    pub erp_entry_id: Option<String>,
}

/// One append-only trace event with actor, event time, source, operation id,
/// reason and before/after amounts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReceiptAuditEvent {
    pub operation_id: String,
    pub event_type: String,
    pub actor: String,
    pub event_time: String,
    pub source: String,
    pub reason: Option<String>,
    pub references: ReceiptReferences,
    pub amount_minor: i64,
    pub currency: String,
    pub before_amount_minor: Option<i64>,
    pub after_amount_minor: Option<i64>,
    pub booking_date: Option<String>,
    pub payment_date: Option<String>,
    pub invoice_date: Option<String>,
    pub reversal_of_payment_id: Option<String>,
}

/// In-memory append-only trail used for deterministic deduplication checks.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ReceiptAuditTrail {
    events: Vec<ReceiptAuditEvent>,
    operation_ids: BTreeSet<String>,
}

impl ReceiptAuditTrail {
    pub fn append(&mut self, mut event: ReceiptAuditEvent) -> bool {
        event.reason = sanitize_reason(event.reason.as_deref());
        if !self.operation_ids.insert(event.operation_id.clone()) {
            return false;
        }
        self.events.push(event);
        true
    }

    pub fn events(&self) -> &[ReceiptAuditEvent] {
        &self.events
    }

    pub fn received_minor(&self) -> i64 {
        self.events
            .iter()
            .filter(|event| event.event_type == "receipt.confirmed" || event.event_type == "receipt.recorded")
            .map(|event| event.amount_minor)
            .sum()
    }

    pub fn reversed_minor(&self) -> i64 {
        self.events
            .iter()
            .filter(|event| event.event_type == "receipt.reversed")
            .map(|event| event.amount_minor.abs())
            .sum()
    }

    pub fn applied_minor(&self) -> i64 {
        self.received_minor() - self.reversed_minor()
    }

    pub fn reversal_links(&self) -> Vec<(String, String)> {
        self.events
            .iter()
            .filter_map(|event| {
                event
                    .reversal_of_payment_id
                    .as_ref()
                    .map(|original| (event.operation_id.clone(), original.clone()))
            })
            .collect()
    }
}

/// Amount words used consistently across Billing, Analytics and ERP.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReceiptAmountState {
    Received,
    Applied,
    Outstanding,
    Unresolved,
    Reversed,
}

impl ReceiptAmountState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Received => "received",
            Self::Applied => "applied",
            Self::Outstanding => "outstanding",
            Self::Unresolved => "unresolved",
            Self::Reversed => "reversed",
        }
    }
}

impl fmt::Display for ReceiptAmountState {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

const SENSITIVE_MARKERS: &[&str] = &[
    "token",
    "bearer",
    "authorization",
    "password",
    "secret",
    "api_key",
    "apikey",
    "cookie",
    "account_number",
    "routing",
    "cvv",
    "ssn",
    "cpf",
    "cnpj",
];

fn mask_digit_runs(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut run = String::new();
    let flush = |run: &mut String, output: &mut String| {
        if run.len() >= 8 && run.chars().all(|character| character.is_ascii_digit()) {
            let tail: String = run.chars().skip(run.len().saturating_sub(2)).collect();
            output.push_str("••••");
            output.push_str(&tail);
        } else {
            output.push_str(run);
        }
        run.clear();
    };
    for character in text.chars() {
        if character.is_ascii_digit() {
            run.push(character);
        } else {
            flush(&mut run, &mut output);
            output.push(character);
        }
    }
    flush(&mut run, &mut output);
    output
}

/// Removes tokens, credential-like markers, raw digit runs and excess text
/// before a reason reaches the append-only audit trail or API output.
pub fn sanitize_reason(input: Option<&str>) -> Option<String> {
    let raw = input?.trim();
    if raw.is_empty() {
        return None;
    }
    let lower = raw.to_ascii_lowercase();
    if SENSITIVE_MARKERS
        .iter()
        .any(|marker| lower.contains(marker))
    {
        return Some("[redacted]".to_string());
    }
    let masked = mask_digit_runs(&raw.replace('\r', " ").replace('\n', " "));
    Some(masked.chars().take(240).collect())
}

fn sanitize_short(input: Option<&str>, max: usize) -> Option<String> {
    input
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| value.chars().take(max).collect())
}

/// Ensures the append-only trace table exists for environments where the
/// server starts before the versioned migration is applied.
pub fn ensure_schema(conn: &mut PgConnection) -> Result<(), diesel::result::Error> {
    diesel::sql_query(
        "CREATE TABLE IF NOT EXISTS billing_receipt_traces (
            id UUID PRIMARY KEY,
            org_id UUID NOT NULL,
            branch_id UUID NOT NULL,
            bot_id UUID,
            operation_id TEXT NOT NULL,
            event_type VARCHAR(60) NOT NULL,
            actor TEXT NOT NULL DEFAULT 'system',
            event_time TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            source VARCHAR(60) NOT NULL DEFAULT 'billing',
            reason TEXT,
            receipt_id UUID NOT NULL,
            payment_id UUID,
            invoice_id UUID,
            source_transaction_id UUID,
            import_run_id TEXT,
            consent_connection_id UUID,
            account_masked TEXT,
            reviewer_id TEXT,
            reviewer_decision VARCHAR(40),
            reviewed_at TIMESTAMPTZ,
            amount NUMERIC(15,2) NOT NULL DEFAULT 0,
            currency VARCHAR(3) NOT NULL,
            before_amount NUMERIC(15,2),
            after_amount NUMERIC(15,2),
            booking_date DATE,
            payment_date DATE,
            invoice_date DATE,
            reversal_of_payment_id UUID,
            erp_entry_id UUID,
            erp_account_code TEXT,
            erp_journal_id TEXT,
            erp_posting_path TEXT,
            metadata JSONB NOT NULL DEFAULT '{}'::jsonb,
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )",
    )
    .execute(conn)?;
    for statement in [
        "CREATE UNIQUE INDEX IF NOT EXISTS uq_billing_receipt_traces_operation ON billing_receipt_traces (branch_id, operation_id)",
        "CREATE INDEX IF NOT EXISTS idx_billing_receipt_traces_scope ON billing_receipt_traces (org_id, branch_id, currency, event_time)",
        "CREATE INDEX IF NOT EXISTS idx_billing_receipt_traces_payment ON billing_receipt_traces (branch_id, payment_id)",
        "CREATE INDEX IF NOT EXISTS idx_billing_receipt_traces_invoice ON billing_receipt_traces (branch_id, invoice_id, event_time)",
        "CREATE INDEX IF NOT EXISTS idx_billing_receipt_traces_source ON billing_receipt_traces (branch_id, source_transaction_id)",
    ] {
        diesel::sql_query(statement).execute(conn)?;
    }
    Ok(())
}

/// Input for one idempotent trace append. `operation_id` is unique per branch
/// so a replayed confirmation or webhook cannot append a second effect.
pub struct ReceiptTraceInput<'a> {
    pub id: Uuid,
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub bot_id: Option<Uuid>,
    pub operation_id: &'a str,
    pub event_type: &'a str,
    pub actor: &'a str,
    pub source: &'a str,
    pub reason: Option<&'a str>,
    pub receipt_id: Uuid,
    pub payment_id: Option<Uuid>,
    pub invoice_id: Option<Uuid>,
    pub source_transaction_id: Option<Uuid>,
    pub import_run_id: Option<&'a str>,
    pub consent_connection_id: Option<Uuid>,
    pub account_masked: Option<&'a str>,
    pub reviewer_id: Option<&'a str>,
    pub reviewer_decision: Option<&'a str>,
    pub reviewed_at: Option<DateTime<Utc>>,
    pub amount: &'a BigDecimal,
    pub currency: &'a str,
    pub before_amount: Option<&'a BigDecimal>,
    pub after_amount: Option<&'a BigDecimal>,
    pub booking_date: Option<NaiveDate>,
    pub payment_date: Option<NaiveDate>,
    pub invoice_date: Option<NaiveDate>,
    pub reversal_of_payment_id: Option<Uuid>,
    pub erp_entry_id: Option<Uuid>,
    pub erp_account_code: Option<&'a str>,
    pub erp_journal_id: Option<&'a str>,
    pub erp_posting_path: Option<&'a str>,
    pub metadata: &'a serde_json::Value,
}

/// Appends one sanitized trace row. Duplicate operation ids are ignored and
/// return zero rows affected, never a second financial effect.
pub fn append_trace(
    conn: &mut PgConnection,
    input: &ReceiptTraceInput<'_>,
) -> Result<usize, diesel::result::Error> {
    ensure_schema(conn)?;
    let actor = sanitize_short(Some(input.actor), 160).unwrap_or_else(|| "system".to_string());
    let source = sanitize_short(Some(input.source), 60).unwrap_or_else(|| "billing".to_string());
    let event_type =
        sanitize_short(Some(input.event_type), 60).unwrap_or_else(|| "receipt.recorded".to_string());
    let reason = sanitize_reason(input.reason);
    let account_masked = sanitize_short(input.account_masked, 120);
    let reviewer_id = sanitize_short(input.reviewer_id, 160);
    let reviewer_decision = sanitize_short(input.reviewer_decision, 40);
    let import_run_id = sanitize_short(input.import_run_id, 120);
    let erp_account_code = sanitize_short(input.erp_account_code, 80);
    let erp_journal_id = sanitize_short(input.erp_journal_id, 120);
    let erp_posting_path = sanitize_short(input.erp_posting_path, 160);
    let currency = input.currency.trim().to_ascii_uppercase();
    diesel::sql_query(
        "INSERT INTO billing_receipt_traces \
         (id, org_id, branch_id, bot_id, operation_id, event_type, actor, event_time, source, reason, \
          receipt_id, payment_id, invoice_id, source_transaction_id, import_run_id, \
          consent_connection_id, account_masked, reviewer_id, reviewer_decision, reviewed_at, \
          amount, currency, before_amount, after_amount, booking_date, payment_date, invoice_date, \
          reversal_of_payment_id, erp_entry_id, erp_account_code, erp_journal_id, erp_posting_path, \
          metadata, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, NOW(), $8, $9, $10, $11, $12, $13, $14, $15, $16, \
                 $17, $18, $19, $20, $21, $22, $23, $24, $25, $26, $27, $28, $29, $30, $31, $32::jsonb, NOW()) \
         ON CONFLICT (branch_id, operation_id) DO NOTHING",
    )
    .bind::<diesel::sql_types::Uuid, _>(input.id)
    .bind::<diesel::sql_types::Uuid, _>(input.org_id)
    .bind::<diesel::sql_types::Uuid, _>(input.branch_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(input.bot_id)
    .bind::<diesel::sql_types::Text, _>(input.operation_id)
    .bind::<diesel::sql_types::Text, _>(&event_type)
    .bind::<diesel::sql_types::Text, _>(&actor)
    .bind::<diesel::sql_types::Text, _>(&source)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(reason.as_deref())
    .bind::<diesel::sql_types::Uuid, _>(input.receipt_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(input.payment_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(input.invoice_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(input.source_transaction_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(import_run_id.as_deref())
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(input.consent_connection_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(account_masked.as_deref())
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(reviewer_id.as_deref())
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(reviewer_decision.as_deref())
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>, _>(input.reviewed_at)
    .bind::<diesel::sql_types::Numeric, _>(input.amount)
    .bind::<diesel::sql_types::Text, _>(&currency)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Numeric>, _>(input.before_amount.cloned())
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Numeric>, _>(input.after_amount.cloned())
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Date>, _>(input.booking_date)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Date>, _>(input.payment_date)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Date>, _>(input.invoice_date)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(input.reversal_of_payment_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(input.erp_entry_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(erp_account_code.as_deref())
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(erp_journal_id.as_deref())
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(erp_posting_path.as_deref())
    .bind::<diesel::sql_types::Jsonb, _>(input.metadata)
    .execute(conn)
}

#[derive(Debug, QueryableByName)]
pub struct ReceiptTraceRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub operation_id: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub event_type: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub actor: String,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    pub event_time: DateTime<Utc>,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub source: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub reason: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub receipt_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    pub payment_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    pub invoice_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    pub source_transaction_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub currency: String,
    #[diesel(sql_type = diesel::sql_types::Numeric)]
    pub amount: BigDecimal,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Numeric>)]
    pub before_amount: Option<BigDecimal>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Numeric>)]
    pub after_amount: Option<BigDecimal>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    pub reversal_of_payment_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    pub erp_entry_id: Option<Uuid>,
}

/// Loads the append-only trace for one payment inside the verified branch.
pub fn load_trace_for_payment(
    conn: &mut PgConnection,
    branch_id: Uuid,
    payment_id: Uuid,
) -> Result<Vec<ReceiptTraceRow>, diesel::result::Error> {
    ensure_schema(conn)?;
    let sql = "SELECT id, operation_id, event_type, actor, event_time, source, reason, receipt_id, \
               payment_id, invoice_id, source_transaction_id, currency, amount, before_amount, \
               after_amount, reversal_of_payment_id, erp_entry_id \
               FROM billing_receipt_traces \
               WHERE branch_id = $1 AND (payment_id = $2 OR reversal_of_payment_id = $2) \
               ORDER BY event_time ASC, id ASC LIMIT 200";
    diesel::sql_query(sql)
        .bind::<diesel::sql_types::Uuid, _>(branch_id)
        .bind::<diesel::sql_types::Uuid, _>(payment_id)
        .load::<ReceiptTraceRow>(conn)
}

/// Returns the latest explicit ERP projection state for a payment. There is no
/// supported automatic posting path for imported receipts in this slice, so
/// a trace without an ERP entry stays explicitly unposted.
pub fn projection_state_for_payment(
    conn: &mut PgConnection,
    branch_id: Uuid,
    payment_id: Uuid,
) -> Result<String, diesel::result::Error> {
    ensure_schema(conn)?;
    #[derive(QueryableByName)]
    struct ProjectionRow {
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
        erp_entry_id: Option<Uuid>,
    }
    let row: Option<ProjectionRow> = diesel::sql_query(
        "SELECT erp_entry_id FROM billing_receipt_traces \
         WHERE branch_id = $1 AND payment_id = $2 \
         ORDER BY event_time DESC, id DESC LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .bind::<diesel::sql_types::Uuid, _>(payment_id)
    .get_result(conn)
    .optional()?;
    Ok(match row {
        Some(ProjectionRow {
            erp_entry_id: Some(_),
        }) => "already_posted",
        _ => "unposted_unmapped",
    }
    .to_string())
}
