//! Seller/merchant/currency ledger report built from existing billing rows,
//! applied reconciliation postings and the unmatched queue (#4234).

use chrono::{DateTime, Utc};
use diesel::prelude::*;
use serde::Serialize;
use uuid::Uuid;

use super::model::{
    decimal_to_minor, normalize_currency, same_currency, ReconError, SellerCurrencySummary,
    SellerLedgerEntry, SellerLedgerKind,
};
use super::rules::{opening_balance_minor, summarize_seller_currency};
use super::store::list_events;

#[derive(diesel::QueryableByName)]
struct InvoiceLedgerRow {
    #[diesel(sql_type = diesel::sql_types::Varchar)]
    invoice_number: String,
    #[diesel(sql_type = diesel::sql_types::Varchar)]
    status: String,
    #[diesel(sql_type = diesel::sql_types::Varchar)]
    currency: String,
    #[diesel(sql_type = diesel::sql_types::Numeric)]
    total: bigdecimal::BigDecimal,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    created_at: DateTime<Utc>,
}

#[derive(diesel::QueryableByName)]
struct PaymentLedgerRow {
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Varchar>)]
    payment_reference: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Varchar)]
    status: String,
    #[diesel(sql_type = diesel::sql_types::Varchar)]
    currency: String,
    #[diesel(sql_type = diesel::sql_types::Numeric)]
    amount: bigdecimal::BigDecimal,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Numeric>)]
    refund_amount: Option<bigdecimal::BigDecimal>,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    paid_at: DateTime<Utc>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
    refunded_at: Option<DateTime<Utc>>,
}

#[derive(diesel::QueryableByName)]
struct PostingLedgerRow {
    #[diesel(sql_type = diesel::sql_types::Text)]
    effect_key: String,
    #[diesel(sql_type = diesel::sql_types::Varchar)]
    posting_kind: String,
    #[diesel(sql_type = diesel::sql_types::Varchar)]
    currency: String,
    #[diesel(sql_type = diesel::sql_types::Numeric)]
    amount: bigdecimal::BigDecimal,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct QueueCounts {
    pub received: usize,
    pub applied: usize,
    pub retryable: usize,
    pub needs_review: usize,
}

#[derive(Debug, Clone)]
pub struct ReconciliationReport {
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub from: Option<DateTime<Utc>>,
    pub to: Option<DateTime<Utc>>,
    pub currency_filter: Option<String>,
    pub currencies: Vec<SellerCurrencySummary>,
    pub entries: Vec<SellerLedgerEntry>,
    pub queue_counts: QueueCounts,
    pub generated_at: DateTime<Utc>,
}

fn normalized_status(raw: &str) -> String {
    raw.trim().to_ascii_lowercase()
}

fn is_refund_reference(reference: Option<&str>) -> bool {
    reference
        .map(|value| value.trim().to_ascii_lowercase().starts_with("refund:"))
        .unwrap_or(false)
}

fn load_invoice_entries(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
) -> Result<Vec<SellerLedgerEntry>, ReconError> {
    let rows = diesel::sql_query(
        "SELECT invoice_number, status, currency, total, created_at \
         FROM billing_invoices WHERE branch_id = $1 ORDER BY created_at ASC LIMIT 5000",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .load::<InvoiceLedgerRow>(conn)?;
    let mut entries = Vec::new();
    for row in rows {
        let status = normalized_status(&row.status);
        if matches!(status.as_str(), "void" | "voided" | "cancelled" | "canceled") {
            continue;
        }
        let currency = normalize_currency(&row.currency);
        let total = decimal_to_minor(&row.total);
        if total > 0 {
            entries.push(SellerLedgerEntry {
                org_id,
                branch_id,
                currency,
                kind: SellerLedgerKind::Invoice,
                amount_minor: total,
                matched: true,
                occurred_at: row.created_at,
                reference: row.invoice_number,
            });
        }
    }
    Ok(entries)
}

fn load_payment_entries(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
) -> Result<Vec<SellerLedgerEntry>, ReconError> {
    let rows = diesel::sql_query(
        "SELECT payment_reference, status, currency, amount, refund_amount, paid_at, refunded_at \
         FROM billing_payments WHERE branch_id = $1 ORDER BY paid_at ASC LIMIT 5000",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .load::<PaymentLedgerRow>(conn)?;
    let mut entries = Vec::new();
    for row in rows {
        let status = normalized_status(&row.status);
        if matches!(
            status.as_str(),
            "failed" | "pending" | "draft" | "void" | "voided" | "cancelled" | "canceled"
        ) {
            continue;
        }
        let currency = normalize_currency(&row.currency);
        let amount = decimal_to_minor(&row.amount);
        let reference = row
            .payment_reference
            .clone()
            .unwrap_or_else(|| format!("payment:{}", row.paid_at.timestamp()));
        let refund = row
            .refund_amount
            .as_ref()
            .map(decimal_to_minor)
            .unwrap_or(amount);
        if status == "refunded" && is_refund_reference(row.payment_reference.as_deref()) {
            if refund > 0 {
                entries.push(SellerLedgerEntry {
                    org_id,
                    branch_id,
                    currency,
                    kind: SellerLedgerKind::ReturnedPayment,
                    amount_minor: refund,
                    matched: true,
                    occurred_at: row.refunded_at.unwrap_or(row.paid_at),
                    reference,
                });
            }
            continue;
        }
        if amount > 0 {
            entries.push(SellerLedgerEntry {
                org_id,
                branch_id,
                currency: currency.clone(),
                kind: SellerLedgerKind::Payment,
                amount_minor: amount,
                matched: true,
                occurred_at: row.paid_at,
                reference: reference.clone(),
            });
        }
        let returned = !matches!(status.as_str(), "paid" | "completed" | "succeeded" | "settled")
            || row.refunded_at.is_some();
        if returned && refund > 0 {
            entries.push(SellerLedgerEntry {
                org_id,
                branch_id,
                currency,
                kind: SellerLedgerKind::ReturnedPayment,
                amount_minor: refund,
                matched: true,
                occurred_at: row.refunded_at.unwrap_or(row.paid_at),
                reference: format!("returned:{reference}"),
            });
        }
    }
    Ok(entries)
}

fn load_posting_entries(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
) -> Result<Vec<SellerLedgerEntry>, ReconError> {
    let rows = diesel::sql_query(
        "SELECT p.effect_key, p.posting_kind, p.currency, p.amount, p.created_at \
         FROM billing_reconciliation_postings p \
         JOIN billing_reconciliation_events e ON e.id = p.event_id AND e.branch_id = p.branch_id \
         WHERE p.branch_id = $1 AND NOT e.test_mode \
         ORDER BY p.created_at ASC LIMIT 5000",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .load::<PostingLedgerRow>(conn)?;
    let mut entries = Vec::new();
    for row in rows {
        let kind = match normalized_status(&row.posting_kind).as_str() {
            "payment" => SellerLedgerKind::Payment,
            "refund" => SellerLedgerKind::ReturnedPayment,
            "credit" => SellerLedgerKind::Credit,
            "renewal_invoice" => SellerLedgerKind::Invoice,
            _ => continue,
        };
        let amount = decimal_to_minor(&row.amount);
        if amount <= 0 {
            continue;
        }
        entries.push(SellerLedgerEntry {
            org_id,
            branch_id,
            currency: normalize_currency(&row.currency),
            kind,
            amount_minor: amount,
            matched: true,
            occurred_at: row.created_at,
            reference: format!("posting:{}", row.effect_key),
        });
    }
    Ok(entries)
}

fn load_queue_events(
    conn: &mut PgConnection,
    branch_id: Uuid,
) -> Result<Vec<super::model::ReconEvent>, ReconError> {
    list_events(conn, branch_id, None, None, 1000)
}

pub(crate) fn build_report(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    from: Option<DateTime<Utc>>,
    to: Option<DateTime<Utc>>,
    currency_filter: Option<&str>,
) -> Result<ReconciliationReport, ReconError> {
    let filter = currency_filter
        .map(normalize_currency)
        .filter(|value| !value.is_empty());
    let events = load_queue_events(conn, branch_id)?;
    let mut queue_counts = QueueCounts::default();
    let mut entries = load_invoice_entries(conn, org_id, branch_id)?;
    entries.extend(load_payment_entries(conn, org_id, branch_id)?);
    entries.extend(load_posting_entries(conn, org_id, branch_id)?);
    for event in &events {
        if filter
            .as_deref()
            .map(|wanted| !same_currency(&event.currency, wanted))
            .unwrap_or(false)
        {
            continue;
        }
        match normalized_status(&event.state).as_str() {
            "applied" => queue_counts.applied += 1,
            "retryable" => queue_counts.retryable += 1,
            "received" => queue_counts.received += 1,
            _ => queue_counts.needs_review += 1,
        }
        // The review queue retains test history, but test events never enter
        // the financial ledger or its unmatched amounts and exports.
        if !event.test_mode && !event.state.eq_ignore_ascii_case("applied") {
            entries.push(SellerLedgerEntry {
                org_id,
                branch_id,
                currency: normalize_currency(&event.currency),
                kind: SellerLedgerKind::Payment,
                amount_minor: event.amount_minor.abs(),
                matched: false,
                occurred_at: event.occurred_at,
                reference: format!("event:{}:{}", event.processor, event.event_id),
            });
        }
    }
    let mut currency_set: Vec<String> = entries
        .iter()
        .filter(|entry| {
            filter
                .as_deref()
                .map(|wanted| same_currency(&wanted, &entry.currency))
                .unwrap_or(true)
        })
        .map(|entry| normalize_currency(&entry.currency))
        .filter(|value| !value.is_empty())
        .collect();
    if let Some(wanted) = filter.clone() {
        currency_set.push(wanted);
    }
    currency_set.sort();
    currency_set.dedup();
    let mut currencies = Vec::new();
    for currency in currency_set {
        let opening = from
            .map(|start| opening_balance_minor(org_id, branch_id, &currency, start, &entries))
            .unwrap_or(0);
        currencies.push(summarize_seller_currency(
            org_id,
            branch_id,
            &currency,
            opening,
            from,
            to,
            &entries,
        ));
    }
    Ok(ReconciliationReport {
        org_id,
        branch_id,
        from,
        to,
        currency_filter: filter,
        currencies,
        entries,
        queue_counts,
        generated_at: Utc::now(),
    })
}


#[cfg(test)]
#[test]
#[ignore = "requires RECONCILIATION_TEST_DATABASE_URL, uses temporary tables"]
fn test_postings_never_reduce_live_invoice_balances() {
    use diesel::connection::SimpleConnection;
    let url = std::env::var("RECONCILIATION_TEST_DATABASE_URL").expect("test database");
    let mut conn = PgConnection::establish(&url).expect("connect");
    conn.batch_execute(
        "CREATE TEMP TABLE billing_reconciliation_events (
            id integer PRIMARY KEY, branch_id uuid, test_mode boolean
         );
         CREATE TEMP TABLE billing_reconciliation_postings (
            event_id integer, branch_id uuid, effect_key text, posting_kind varchar,
            currency varchar, amount numeric, created_at timestamptz DEFAULT now()
         );",
    ).expect("temporary reconciliation fixtures");
    let [org, branch, other] = [1, 2, 3].map(|n| Uuid::from_bytes([n; 16]));
    diesel::sql_query(
        "INSERT INTO billing_reconciliation_events VALUES
         (1, $1, true), (2, $1, false), (3, $2, false)",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Uuid, _>(other)
    .execute(&mut conn).expect("event fixtures");
    diesel::sql_query(
        "INSERT INTO billing_reconciliation_postings
         (event_id, branch_id, effect_key, posting_kind, currency, amount)
         SELECT id, $1, 'fixture-' || id, 'payment', 'USD', 10.25
         FROM pg_temp.billing_reconciliation_events",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(&mut conn).expect("posting fixtures");
    let rows = load_posting_entries(&mut conn, org, branch).expect("seller ledger");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].reference, "posting:fixture-2");
    assert_eq!(rows[0].amount_minor, 1025);
}
