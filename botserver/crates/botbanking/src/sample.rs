//! Deterministic, idempotent sample-tenant fixture for Banking (#4726).
//!
//! Every row is scoped to the dedicated sample branch, uses a deterministic
//! UUID derived from the shared `gb-sample` namespace and is inserted with
//! `ON CONFLICT DO NOTHING`, so fresh sample tenants open with usable accounts,
//! statements, posted/pending transactions, a reconciliation rule and a
//! verified matched/unmatched run, while reruns never duplicate rows.

use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{BigInt, Numeric, Text, Uuid as SqlUuid};
use rust_decimal::Decimal;
use uuid::Uuid;

/// Dedicated sample branch (mirrors `botsampledata::sample::SAMPLE_BRANCH_ID`).
pub const SAMPLE_BRANCH_ID: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0003);

/// Deterministic fixture UUID in the same namespace as botsampledata packs.
pub fn sample_row_id(branch: Uuid, module: &str, key: &str) -> Uuid {
    Uuid::new_v5(
        &Uuid::NAMESPACE_OID,
        format!("gb-sample:{branch}:{module}:{key}").as_bytes(),
    )
}

/// Deterministic cash-flow CSV reused by the browser import flow.
pub const SAMPLE_CASHFLOW_CSV: &str = include_str!(
    "../../../../botui/ui/suite/banking/fixtures/sample-cashflow.csv"
);

fn sample_branch_exists(conn: &mut PgConnection) -> Result<bool, diesel::result::Error> {
    #[derive(diesel::QueryableByName)]
    struct CountRow {
        #[diesel(sql_type = BigInt)]
        n: i64,
    }
    let row: CountRow = sql_query("SELECT COUNT(*) AS n FROM branches WHERE id = $1")
        .bind::<SqlUuid, _>(SAMPLE_BRANCH_ID)
        .get_result(conn)?;
    Ok(row.n > 0)
}

/// Seeds the banking sample fixture when the dedicated sample branch exists.
/// Safe to call on every banking request: it is idempotent and touches only
/// deterministic sample-branch rows.
pub fn ensure_sample_fixture(conn: &mut PgConnection) -> Result<(), diesel::result::Error> {
    if !sample_branch_exists(conn)? {
        return Ok(());
    }
    let branch = SAMPLE_BRANCH_ID;
    let account_id = sample_row_id(branch, "banking", "account-main");
    let bank_posted = sample_row_id(branch, "banking", "tx-bank-posted");
    let platform_posted = sample_row_id(branch, "banking", "tx-platform-posted");
    let bank_unmatched = sample_row_id(branch, "banking", "tx-bank-unmatched");
    let bank_pending = sample_row_id(branch, "banking", "tx-bank-pending");
    let platform_unmatched = sample_row_id(branch, "banking", "tx-platform-unmatched");
    let platform_id = sample_row_id(branch, "banking", "platform-market");
    let statement_id = sample_row_id(branch, "banking", "statement-main");
    let match_id = sample_row_id(branch, "banking", "match-confirmed");
    let run_id = sample_row_id(branch, "banking", "run-verified");

    sql_query(
        "INSERT INTO banking_accounts
            (id, branch_id, bank, agency, account_number, account_type, balance, currency,
             last_sync, status, provider_id, timezone, last_sync_attempt_at,
             last_sync_outcome, last_sync_error, last_verified_sync_at, last_imported_rows)
         VALUES ($1, $2, 'Sample Bank', '0001', '000123-4', 'checking', 1374.68, 'BRL',
                 NULL, 'active', NULL, 'America/Sao_Paulo', NULL,
                 'never_synced', NULL, NULL, 0)
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(account_id)
    .bind::<SqlUuid, _>(branch)
    .execute(conn)?;

    sql_query(
        "INSERT INTO banking_platforms
            (id, name, kind, status, last_sync, branch_id, last_sync_attempt_at,
             last_sync_outcome, last_sync_error, last_verified_sync_at, last_imported_rows)
         VALUES ($1, 'Sample Marketplace', 'sample', 'active', NULL, $2, NULL,
                 'never_synced', NULL, NULL, 0)
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(platform_id)
    .bind::<SqlUuid, _>(branch)
    .execute(conn)?;

    sql_query(
        "INSERT INTO banking_settings
            (branch_id, tolerance_cents, date_window_days, auto_approve_under,
             notify_on_unmatched, webhook, updated_at)
         VALUES ($1, 1, 3, 500, true, '', NOW())
         ON CONFLICT (branch_id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(branch)
    .execute(conn)?;

    let rows: Vec<(Uuid, &str, &str, &str, &str, &str, &str, &str)> = vec![
        (bank_posted, "120.00", "Sample customer receipt (bank)", "posted", "bank", "SAMPLE-REF-001", "Sample Customer", "date_trunc('month', NOW()) + interval '5 days'"),
        (platform_posted, "120.00", "Sample customer receipt (platform)", "posted", "platform", "SAMPLE-REF-001", "Sample Customer", "date_trunc('month', NOW()) + interval '5 days'"),
        (bank_unmatched, "64.68", "Sample bank fee refund", "posted", "bank", "SAMPLE-REF-002", "Sample Supplier", "date_trunc('month', NOW()) + interval '8 days'"),
        (bank_pending, "25.00", "Sample pending card settlement", "pending", "bank", "SAMPLE-REF-003", "Sample Customer", "date_trunc('month', NOW()) + interval '9 days'"),
        (platform_unmatched, "45.00", "Sample marketplace payout", "posted", "platform", "SAMPLE-REF-004", "Sample Marketplace", "date_trunc('month', NOW()) + interval '10 days'"),
    ];
    for (id, amount, description, status, side, reference, counterparty, when) in rows {
        let sql = format!(
            "INSERT INTO banking_transactions
                (id, account_id, kind, amount, currency, description, status, created_at,
                 branch_id, side, external_reference, counterparty, booked_at)
             VALUES ($1, $2, 'credit', $3, 'BRL', $4, $5, NOW(), $6, $7, $8, $9, {when})
             ON CONFLICT (id) DO NOTHING"
        );
        let parsed = match amount.parse::<Decimal>() {
            Ok(value) => value,
            Err(_) => Decimal::ZERO,
        };
        sql_query(sql.as_str())
            .bind::<SqlUuid, _>(id)
            .bind::<SqlUuid, _>(account_id)
            .bind::<Numeric, _>(parsed)
            .bind::<Text, _>(description)
            .bind::<Text, _>(status)
            .bind::<SqlUuid, _>(branch)
            .bind::<Text, _>(side)
            .bind::<Text, _>(reference)
            .bind::<Text, _>(counterparty)
            .execute(conn)?;
    }

    sql_query(
        "INSERT INTO banking_statements
            (id, branch_id, account_label, period, opening, closing, generated_at, format)
         VALUES ($1, $2, 'Sample Bank 000123-4', to_char(NOW(), 'YYYY-MM'),
                 1000.00, 1374.68, NOW(), 'txt')
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(statement_id)
    .bind::<SqlUuid, _>(branch)
    .execute(conn)?;

    sql_query(
        "INSERT INTO banking_reconcile_matches
            (id, bank_id, platform_id, matched_by, created_at, branch_id, currency,
             amount, status, reason)
         VALUES ($1, $2, $3, NULL, NOW(), $4, 'BRL', 120.00, 'confirmed', 'manual_confirmation')
         ON CONFLICT DO NOTHING",
    )
    .bind::<SqlUuid, _>(match_id)
    .bind::<SqlUuid, _>(bank_posted)
    .bind::<SqlUuid, _>(platform_posted)
    .bind::<SqlUuid, _>(branch)
    .execute(conn)?;

    sql_query(
        "INSERT INTO banking_reconcile_results
            (id, period, matched, unmatched, total_amount, status, created_at, branch_id,
             verified, synthetic, run_kind, account_id, currency, window_start, window_end,
             confirmed_amount, suggested_amount, unmatched_amount, error_reason)
         VALUES ($1, to_char(NOW(), 'YYYY-MM'), 1, 2, 349.68, 'completed', NOW(), $2,
                 TRUE, FALSE, 'verified', $3, 'BRL',
                 date_trunc('month', NOW()), date_trunc('month', NOW()) + interval '1 month',
                 120.00, 0, 109.68, NULL)
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(run_id)
    .bind::<SqlUuid, _>(branch)
    .bind::<SqlUuid, _>(account_id)
    .execute(conn)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixture_ids_are_deterministic_and_scoped_to_the_sample_branch() {
        let first = sample_row_id(SAMPLE_BRANCH_ID, "banking", "account-main");
        let again = sample_row_id(SAMPLE_BRANCH_ID, "banking", "account-main");
        assert_eq!(first, again);
        assert_ne!(first, sample_row_id(SAMPLE_BRANCH_ID, "banking", "statement-main"));
        assert_eq!(SAMPLE_BRANCH_ID, Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0003));
    }

    #[test]
    fn cashflow_fixture_is_deterministic_pt_br_csv_without_secrets() {
        let lines: Vec<&str> = SAMPLE_CASHFLOW_CSV.lines().filter(|l| !l.trim().is_empty()).collect();
        assert_eq!(lines.first().copied(), Some("data,historico,valor,tipo"));
        assert_eq!(lines.len(), 7);
        assert!(lines[1].contains("receita"));
        assert!(lines[3].contains("despesa"));
        assert!(!SAMPLE_CASHFLOW_CSV.to_lowercase().contains("password"));
    }

    #[test]
    fn mvp_ui_wiring_and_all_ten_locales_are_present() {
        use std::path::PathBuf;
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
        let read = |rel: &str| std::fs::read_to_string(root.join(rel)).unwrap_or_default();
        let html = read("botui/ui/suite/banking/banking.html");
        assert!(html.contains("type=\"file\""));
        assert!(html.contains("id=\"bankingCsvFile\""));
        assert!(html.contains("id=\"cashflow-import-panel\""));
        assert!(html.contains("id=\"reconcile-status\""));
        let js = read("botui/ui/suite/banking/modules/07_cashflow_import.js");
        assert!(js.contains("/api/banking/imports/cashflow"));
        assert!(js.contains("/api/banking/diagnosis"));
        let records = read("botserver/crates/botbanking/src/records.rs");
        assert!(records.contains("banking_reconcile_results"));
        assert!(records.contains("kind: \"reconciliation\""));
        let source = read("botserver/crates/botbanking/src/sample.rs");
        assert!(source.contains("ON CONFLICT (id) DO NOTHING"));
        assert!(!source.to_lowercase().contains("http://"));
        assert!(!source.to_lowercase().contains("smtp"));
        for locale in ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"] {
            let catalog = read(&format!("botlib/locales/{locale}/banking.ftl"));
            for key in [
                "banking-mvp-import-csv =",
                "banking-mvp-import-success =",
                "banking-mvp-permission-denied =",
                "banking-mvp-reconcile-succeeded =",
                "banking-mvp-report-kind-reconciliation =",
                "banking-mvp-cashflow-empty =",
            ] {
                assert!(catalog.contains(key), "{locale} missing {key}");
            }
            assert!(catalog.contains("{reason}"), "{locale} keeps reason placeholder");
        }
    }
}
